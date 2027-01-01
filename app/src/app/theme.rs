//! What a chat looks like: the color of your words and the picture behind.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use glass_kit::prelude::*;
use glass_kit::win;

use super::people::MILK;
use super::sheets::Chosen;
use super::{Pools, form, tap};
use crate::model::Ask;

/// The tints for the glass of your messages, white words can be read on all.
pub const PAINTS: [(&str, Color); 8] = [
    ("Milk", MILK),
    ("Butter", Color::hex(0xf6e3a1)),
    ("Peach", Color::hex(0xf8c9ab)),
    ("Rose", Color::hex(0xf5bfca)),
    ("Lilac", Color::hex(0xd8c7f5)),
    ("Sky", Color::hex(0xb5dbf7)),
    ("Mint", Color::hex(0xb5e8cf)),
    ("Lime", Color::hex(0xd6eca4)),
];

pub fn paint(n: u8) -> Color {
    PAINTS.get(n as usize).map_or(MILK, |p| p.1)
}

/// Milk for one chat, while all others look different.
const PLAIN: u8 = PAINTS.len() as u8;

type Pixels = (u32, u32, Vec<u8>);

/// The pictures behind the chats that are open.
pub struct Walls {
    have: HashMap<String, (ImageId, f32)>,
    /// Asked for, or can't be read.
    asked: HashSet<String>,
    jobs: Jobs<(String, Option<Pixels>)>,
}

impl Walls {
    pub fn new(ctx: &Context) -> Self {
        Self { have: HashMap::new(), asked: HashSet::new(), jobs: Jobs::new(ctx) }
    }

    pub fn of(&self, file: &str) -> Option<(ImageId, f32)> {
        self.have.get(file).copied()
    }

    pub fn clear(&mut self) -> Vec<ImageId> {
        self.asked.clear();
        self.have.drain().map(|w| w.1.0).collect()
    }
}

/// The picture behind all chats. It is always a copy in the folder with the
/// data, and that of a portable app may have moved since it was chosen.
pub fn usual_file(shell: &Shell) -> String {
    let file = shell.settings.get("wall").unwrap_or_default();
    if glass_kit::place::portable() { moved_wall(&shell.folder, file) } else { file.to_string() }
}

fn moved_wall(folder: &std::path::Path, file: &str) -> String {
    let name = std::path::Path::new(file).file_name();
    name.map_or(String::new(), |n| folder.join(n).to_string_lossy().into_owned())
}

impl Pools {
    /// The color of your words in this chat.
    pub(super) fn paint_of(&self, k: usize) -> Color {
        let own = self.chats[k].row.paint;
        paint(if own == 0 { self.usual.0 } else { own })
    }

    /// The picture behind this chat, empty without one.
    pub(super) fn wall_of(&self, k: usize) -> &str {
        let own = &self.chats[k].row.wall;
        if own.is_empty() { &self.usual.1 } else { own }
    }

    /// Another picture behind all chats. The old copy is not needed any more.
    pub(super) fn usual_wall(&mut self, shell: &mut Shell, file: String) {
        let old = std::mem::replace(&mut self.usual.1, file);
        if !old.is_empty() && old != self.usual.1 {
            let _ = std::fs::remove_file(old);
        }
        shell.settings.set("wall", &self.usual.1);
    }

    /// Loads the pictures of open chats, and lets the others go.
    pub(super) fn walls_come(&mut self, ctx: &mut Context) {
        for (file, got) in self.walls.jobs.done() {
            // Another account may be open by now.
            if let Some((w, h, rgba)) = got.filter(|_| self.walls.asked.contains(&file)) {
                let image = ctx.add_image(w, h, rgba);
                self.trash.extend(self.walls.have.insert(file, (image, w as f32 / h.max(1) as f32)).map(|o| o.0));
            }
            ctx.request_repaint();
        }
        let open = |s: &Self, k: usize| s.shown.open.contains(&k) || s.flow.blobs[k].opened() > 0.02;
        let page = if let Some(super::sheets::Page::Look(c)) = self.sheets.right.page() { Some(c.clone()) } else { None };
        let mut want: HashSet<String> = (0..self.chats.len())
            .filter(|k| !self.wall_of(*k).is_empty() && (open(self, *k) || page.as_ref() == Some(&self.chats[*k].row.id)))
            .map(|k| self.wall_of(k).to_string())
            .collect();
        // The settings show the one of all chats.
        if self.pond.there() && !self.usual.1.is_empty() {
            want.insert(self.usual.1.clone());
        }
        for file in &want {
            if self.walls.asked.insert(file.clone()) {
                let file = file.clone();
                self.walls.jobs.run(move || {
                    let p = std::fs::read(&file).ok().and_then(|d| glass_kit::pics::upright(&d)).map(|p| p.0.thumbnail(1920, 1920).to_rgba8());
                    let p = p.map(|p| (p.width(), p.height(), p.into_raw()));
                    (file, p)
                });
            }
        }
        if self.walls.asked.len() > want.len() {
            self.walls.asked.retain(|f| want.contains(f));
            let gone: Vec<String> = self.walls.have.keys().filter(|f| !want.contains(*f)).cloned().collect();
            for f in gone {
                self.trash.extend(self.walls.have.remove(&f).map(|w| w.0));
            }
        }
    }

    pub fn wall_chosen(&mut self, shell: &mut Shell, chat: &str, path: PathBuf) {
        if chat.is_empty() {
            self.usual_wall(shell, path.to_string_lossy().into_owned());
            return;
        }
        let Some(k) = self.chat_of(chat) else { return };
        // The account keeps a copy, and says where once it is there.
        self.chats[k].row.wall = path.to_string_lossy().into_owned();
        self.ask(Ask::Look { chat: chat.into(), paint: None, wall: Some(path) });
    }

    /// Asks Windows for a picture for behind this chat, or behind all without
    /// a name.
    pub(super) fn choose_wall(&mut self, shell: &Shell, chat: &str) {
        let (window, chat, folder) = (shell.window, chat.to_string(), shell.folder.clone());
        self.sheets.jobs.run_with(move |tell| {
            if let Some(p) = win::choose_file(window, "Choose a picture", "*.jpg;*.jpeg;*.png;*.webp;*.bmp") {
                if !chat.is_empty() {
                    tell.send(Chosen::Wall(chat, p));
                    return;
                }
                // A copy, so it stays when the file is moved.
                let end = p.extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase());
                let copy = folder.join(format!("behind {}.{end}", super::talk::now()));
                tell.send(match std::fs::copy(&p, &copy) {
                    Ok(_) => Chosen::Wall(chat, copy),
                    Err(_) => Chosen::Wrong("This picture can't be copied".into()),
                });
            }
        });
    }

    pub(super) fn colors_page(&mut self, ui: &mut Ui, shell: &mut Shell, chat: &str) {
        let Some(k) = self.chat_of(chat) else { return };
        let w = ui.available_width();
        let (now, mine, wall, tint) = (self.chats[k].row.paint, self.chats[k].row.wall.clone(), self.wall_of(k).to_string(), self.paint_of(k));

        // A small chat that shows how it will be.
        let card = ui.allocate(vec2(w, 172.0));
        let mut p = ui.painter();
        match self.walls.of(&wall) {
            Some((image, shape)) => {
                p.image(card, 20.0, image, cover(shape, card), Color::WHITE);
                p.fill(card, 20.0, Color::black(0.56));
            }
            None => p.fill(card, 20.0, Color::black(0.3)),
        }
        let style = TextStyle::new(self.size);
        let l = ui.layout_text("Like this?", &style);
        let theirs = |ui: &mut Ui, at: Vec2, l: &std::rc::Rc<glass_kit::rust_glass::text::TextLayout>| {
            let mut p = ui.painter();
            p.liquid(&[Rect::from_min_size(at, l.size + vec2(26.0, 18.0))], &super::chat::clear(0.0, 1.0));
            p.text(at + vec2(13.0, 9.0), l, Color::WHITE);
        };
        theirs(ui, card.min + vec2(14.0, 16.0), &l);
        let l = ui.layout_text("Yes, that looks good", &style);
        let size = l.size + vec2(26.0, 18.0);
        let own = Rect::from_min_size(vec2(card.max.x - 14.0 - size.x, card.min.y + 62.0), size);
        let mut p = ui.painter();
        p.liquid(&[own], &super::chat::own_glass(tint, 0.0, 1.0));
        p.text(own.min + vec2(13.0, 9.0), &l, Color::WHITE);
        let l = ui.layout_text("Then it stays", &style);
        theirs(ui, vec2(card.min.x + 14.0, card.max.y - 16.0 - l.size.y - 18.0), &l);

        form::head(ui, "Your messages");
        let line = ui.allocate(vec2(w, 40.0));
        // In one chat the first is what all others have, and milk goes last.
        let mut paints: Vec<(&str, Color)> = PAINTS.to_vec();
        if self.usual.0 != 0 {
            paints[0] = ("Default", paint(self.usual.0));
            paints.push(PAINTS[0]);
        }
        let now = if now == PLAIN && paints.len() == PAINTS.len() { 0 } else { now };
        let step = (w - 32.0) / (paints.len() - 1) as f32;
        for (n, (name, c)) in paints.iter().enumerate() {
            let at = vec2(line.min.x + 16.0 + step * n as f32, line.center().y);
            let id = Id::new(("chat paint", n));
            if tap(ui, id, at, 27.0, Icon::Drop, name, *c, *c) && n as u8 != now {
                self.chats[k].row.paint = n as u8;
                self.ask(Ask::Look { chat: chat.into(), paint: Some(n as u8), wall: None });
            }
            let on = ui.ctx.animate_bool(id.with("on"), n as u8 == now, Tuning::SNAP);
            ui.painter().stroke(Rect::from_center_size(at, Vec2::splat(27.0 + 7.0 * on)), Corner::Capsule, 2.0, MILK.alpha(on));
        }

        form::head(ui, "Wallpaper");
        if form::other(ui, if wall.is_empty() { "Choose a picture" } else { "Change wallpaper" }) {
            self.choose_wall(shell, chat);
        }
        if wall.is_empty() {
            form::words(ui, "Only you see the color and wallpaper.");
            return;
        }
        if mine.is_empty() {
            form::words(ui, "This is the wallpaper of all chats. Only you see it.");
            return;
        }
        if form::other(ui, if self.usual.1.is_empty() { "No wallpaper" } else { "Use the default wallpaper" }) {
            self.chats[k].row.wall.clear();
            self.ask(Ask::Look { chat: chat.into(), paint: None, wall: Some(PathBuf::new()) });
        }
        if form::other(ui, "Share it with everyone in this chat") {
            let name = self.title_of(chat);
            self.hold(ui.ctx, shell, Ask::ShareWall(chat.into()), None, None, format!("Everyone in {name} gets this wallpaper"));
        }
        form::words(ui, "Only you see it until you share it.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_paint_can_be_read() {
        // By the rules for contrast 4.5 is enough for small words.
        let light = |c: Color| {
            let f = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
            0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
        };
        for (name, c) in PAINTS {
            // White words on that glass, over the dark sheet of a chat.
            let (glass, sheet) = (super::super::chat::own_glass(c, 0.0, 1.0).color, Color::hex(0x24272d));
            let ratio = 1.05 / (light(sheet.lerp(c, glass.a)) + 0.05);
            assert!(ratio > 4.5, "{name}: {ratio}");
        }
    }

    #[test]
    fn the_wallpaper_moves_with_the_app() {
        let here = std::path::Path::new(r"F:\WA Glass\Data");
        assert_eq!(moved_wall(here, r"E:\old\Data\behind 5.jpg"), r"F:\WA Glass\Data\behind 5.jpg");
        assert_eq!(moved_wall(here, ""), "");
    }

    #[test]
    fn names_of_colors() {
        assert_eq!(crate::model::paint_named("SkyBlue"), Some(5));
        assert_eq!(crate::model::paint_named("theme_forest_3"), Some(7));
        assert_eq!(crate::model::paint_named("default"), None);
    }
}
