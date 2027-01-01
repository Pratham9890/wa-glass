//! Sending photos and files: a sheet of glass with what is to be sent, a line
//! to write below it, and one button.

use std::path::{Path, PathBuf};

use glass_kit::prelude::*;
use glass_kit::{image, win};

use super::panel::Panel;
use super::people::{INK, MILK};
use super::paint::{self, Done, Edits, Editor};
use super::{Pools, media, people, talk, tap};
use crate::model::{Ask, Kind, Media, Message, More, Status};

/// Sent as a photo that is shown in the chat. Everything else goes as a file.
const PHOTOS: [&str; 5] = ["jpg", "jpeg", "png", "webp", "bmp"];
/// Films that play in the chat. WhatsApp only takes the first two kinds, the
/// others are made anew.
const FILMS: [&str; 8] = ["mp4", "m4v", "mov", "webm", "mkv", "avi", "wmv", "3gp"];
const SOUNDS: [&str; 6] = ["mp3", "m4a", "ogg", "opus", "aac", "amr"];
/// More would be a mistake.
const MOST: usize = 30;
/// WhatsApp takes files up to 2 GB.
const LARGEST: u64 = 2_000_000_000;
/// The longer side of a photo. Larger ones are made smaller. The first is
/// what WhatsApp sends usually, the second is for "HD".
pub const USUAL: u32 = 1600;
pub const HD: u32 = 4096;

pub struct Item {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub photo: bool,
    /// Its size, its length and a tiny JPEG of it.
    film: Option<((u32, u32), f32, Vec<u8>)>,
    /// A film is being made anew: how far that is.
    pub part: Option<f32>,
    /// What is really sent, if it is another file.
    made: Option<PathBuf>,
    pub picture: Option<(ImageId, f32)>,
    /// The first page of a PDF, only to look at.
    pub page: Option<(ImageId, f32)>,
    /// A photo as it was, small, and what was done to it.
    base: Option<image::RgbaImage>,
    edits: Edits,
}

impl Item {
    /// Shown in the chat, not as a file.
    fn seen(&self) -> bool {
        (self.photo || self.film.is_some()) && self.picture.is_some()
    }
}

/// What comes back from other threads.
pub enum Packed {
    Chosen(PathBuf),
    Picture(PathBuf, (u32, u32), Vec<u8>),
    Page(PathBuf, image::RgbaImage),
    Film(PathBuf, (u32, u32), f32, Vec<u8>),
    Part(PathBuf, f32),
    Made(PathBuf, Result<PathBuf, String>),
    /// A photo as it was, in the size it is shown.
    Base(PathBuf, image::RgbaImage),
    /// A photo was changed: the new file, and how it looks.
    Painted(PathBuf, Edits, Option<(PathBuf, image::RgbaImage)>),
    /// A photo in another size: whether that is HD, the file, and its size.
    Sized(PathBuf, bool, Option<PathBuf>),
}

pub struct Parcel {
    pub panel: Panel,
    who: usize,
    pub items: Vec<Item>,
    /// Which one is shown large.
    pub at: usize,
    pub text: String,
    pub focus: bool,
    /// It can be opened once.
    pub once: bool,
    /// Photos go as large as they are.
    pub hd: bool,
    /// A photo is being changed.
    pub editor: Option<Editor>,
    pub jobs: Jobs<Packed>,
}

impl Parcel {
    pub fn new(ctx: &Context) -> Self {
        Self { panel: Panel::default(), who: 0, items: Vec::new(), at: 0, text: String::new(), focus: false, once: false, hd: false, editor: None, jobs: Jobs::new(ctx) }
    }
}

/// It can go as it is.
fn is_mp4(end: &str) -> bool {
    end == "mp4" || end == "m4v"
}

fn end_of(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase()
}

fn mime(end: &str) -> &'static str {
    match end {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "gif" => "image/gif",
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        "csv" => "text/csv",
        "zip" => "application/zip",
        "mp4" => "video/mp4",
        "mp3" => "audio/mpeg",
        "doc" => "application/msword",
        "xls" => "application/vnd.ms-excel",
        "ppt" => "application/vnd.ms-powerpoint",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => "application/octet-stream",
    }
}

/// The photo to send, and the photo itself. Phones only take some kinds of
/// files and don't turn them, so others are written anew.
pub fn ready_photo(path: &Path, most: u32) -> Option<(PathBuf, image::DynamicImage)> {
    let data = std::fs::read(path).ok()?;
    let (photo, turned) = glass_kit::pics::upright(&data)?;
    let jpeg = data.starts_with(&[0xff, 0xd8]);
    if jpeg && !turned && photo.width().max(photo.height()) <= most {
        return Some((path.into(), photo));
    }
    let photo = if photo.width().max(photo.height()) > most { photo.resize(most, most, image::imageops::FilterType::Triangle) } else { photo };
    let to = outbox(&format!("Photo {}.jpg", crate::link::new_id()));
    paint::save(&photo.to_rgba8(), &to).then_some((to, photo))
}

/// Where something made here waits until it is sent, under this name.
pub fn outbox(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join("WA Glass pasted");
    let _ = std::fs::create_dir_all(&dir);
    // Ones from days ago were sent long since.
    for old in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let age = old.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if age.is_some_and(|a| a.as_secs() > 3 * 86_400) {
            let _ = std::fs::remove_file(old.path());
        }
    }
    dir.join(name)
}

impl Pools {
    /// Asks Windows for a file to send in this chat.
    pub(super) fn attach(&mut self, shell: &Shell, k: usize) {
        self.shown.focus = Some(k);
        let window = shell.window;
        self.parcel.jobs.run_with(move |tell| {
            if let Some(p) = win::choose_file(window, "Send photos, videos or files", "*.*") {
                tell.send(Packed::Chosen(p));
            }
        });
    }

    /// Another file for the ones that are handed over.
    pub(super) fn hand_more(&mut self, shell: &Shell) {
        let window = shell.window;
        self.parcel.jobs.run_with(move |tell| {
            if let Some(p) = win::choose_file(window, "Add another file", "*.*") {
                tell.send(Packed::Chosen(p));
            }
        });
    }

    /// A copied picture becomes a file, which is sent like any other.
    pub fn paste(&mut self, shell: &mut Shell, size: (u32, u32), pixels: Vec<u8>) {
        if self.shown.focus.is_none_or(|k| self.flow.wide[k] == 0.0) {
            return shell.say("Open a chat first, then paste the picture");
        }
        self.parcel.jobs.run_with(move |tell| {
            let path = outbox(&format!("Picture {}.png", super::talk::now()));
            let made = glass_kit::image::RgbaImage::from_raw(size.0, size.1, pixels).map(|p| glass_kit::image::DynamicImage::ImageRgba8(p).to_rgb8());
            if made.is_some_and(|p| p.save(&path).is_ok()) {
                tell.send(Packed::Chosen(path));
            }
        });
    }

    /// A file was dropped on the window, or chosen: it goes to the chat that
    /// is being used.
    pub fn pack(&mut self, ctx: &mut Context, shell: &mut Shell, path: &Path) {
        if self.parcel.panel.on || self.hand.on() {
            self.add_item(shell, path);
        } else {
            let Some(k) = self.shown.focus.filter(|k| self.flow.wide[*k] > 0.0) else {
                shell.say("Open a chat first, then drop the file on it");
                return;
            };
            self.parcel.who = k;
            self.unpack();
            (self.parcel.at, self.parcel.focus, self.parcel.once) = (0, true, false);
            self.parcel.hd = shell.settings.read("hd photos").unwrap_or(false);
            self.parcel.text = std::mem::take(&mut self.chats[k].row.draft);
            self.add_item(shell, path);
            if self.parcel.items.is_empty() {
                self.chats[k].row.draft = std::mem::take(&mut self.parcel.text);
                return;
            }
            let field = self.field_at[k];
            let home = Rect::from_center_size(field - vec2(24.0, 0.0), Vec2::splat(36.0));
            self.parcel.panel.open(home);
        }
        ctx.request_repaint();
    }

    pub(super) fn add_item(&mut self, shell: &mut Shell, path: &Path) {
        let p = &mut self.parcel;
        if p.items.iter().any(|i| i.path == path) {
            return;
        }
        if p.items.len() >= MOST {
            shell.say(format!("You can choose up to {MOST} at once"));
            return;
        }
        let size = match std::fs::metadata(path) {
            Ok(m) if m.is_file() => m.len(),
            Ok(_) => return shell.say("Folders can't be sent. Zip it first."),
            Err(_) => return shell.say("This file can't be opened"),
        };
        if size > LARGEST {
            return shell.say("Files can be 2 GB at most");
        }
        if size == 0 {
            return shell.say("This file is empty");
        }
        let photo = PHOTOS.contains(&end_of(path).as_str());
        let name = path.file_name().map_or_else(|| "File".into(), |n| n.to_string_lossy().into_owned());
        p.items.push(Item { path: path.into(), name, size, photo, film: None, part: None, made: None, picture: None, page: None, base: None, edits: Edits::default() });
        p.at = p.items.len() - 1;
        self.teller.sounds.play(crate::app::sounds::Cue::Attach);
        let end = end_of(path);
        if end == "pdf" {
            let path = path.to_path_buf();
            p.jobs.run_with(move |tell| {
                if let Some(page) = glass_kit::page::first(&path, 360) {
                    tell.send(Packed::Page(path, page));
                }
            });
        }
        if FILMS.contains(&end.as_str()) {
            let path = path.to_path_buf();
            let mp4 = is_mp4(&end);
            // Before it was looked at it can only go as a file.
            p.items[p.at].part = Some(0.0);
            p.jobs.run_with(move |tell| {
                let Ok(s) = glass_kit::film::still(&path, 1100) else {
                    // Windows does not know it: then it goes as a file.
                    tell.send(Packed::Made(path.clone(), Ok(path)));
                    return;
                };
                let small = image::RgbaImage::from_raw(s.picture.width, s.picture.height, s.picture.rgba.clone()).map(|i| image::DynamicImage::ImageRgba8(i).thumbnail(100, 100).to_rgb8());
                let mut jpeg = std::io::Cursor::new(Vec::new());
                if let Some(i) = small {
                    let _ = i.write_to(&mut jpeg, image::ImageFormat::Jpeg);
                }
                tell.send(Packed::Picture(path.clone(), (s.picture.width, s.picture.height), s.picture.rgba));
                tell.send(Packed::Film(path.clone(), (s.width, s.height), s.seconds, jpeg.into_inner()));
                if !mp4 {
                    let to = outbox(&format!("Video {}.mp4", talk::now()));
                    let mut told = 0.0;
                    let done = glass_kit::film::convert(&path, &to, 1280, |part| {
                        if part - told < 0.01 {
                            return true;
                        }
                        told = part;
                        tell.send(Packed::Part(path.clone(), part))
                    });
                    tell.send(Packed::Made(path, done.map(|_| to)));
                }
            });
        }
        if photo {
            let (path, most) = (path.to_path_buf(), if p.hd { HD } else { USUAL });
            p.items[p.at].part = Some(0.0);
            p.jobs.run_with(move |tell| {
                let Some((file, whole)) = ready_photo(&path, most) else {
                    // Nobody here can read it: then it goes as a file.
                    tell.send(Packed::Made(path.clone(), Ok(path)));
                    return;
                };
                let i = whole.thumbnail(1100, 1100).to_rgba8();
                tell.send(Packed::Base(path.clone(), i.clone()));
                tell.send(Packed::Picture(path.clone(), i.dimensions(), i.into_raw()));
                tell.send(Packed::Made(path, Ok(file)));
            });
        }
    }

    pub(super) fn parcel_came(&mut self, ctx: &mut Context, shell: &mut Shell) {
        for got in self.parcel.jobs.done() {
            match got {
                Packed::Chosen(path) => self.pack(ctx, shell, &path),
                Packed::Picture(path, size, rgba) => {
                    if let Some(i) = self.parcel.items.iter_mut().find(|i| i.path == path) {
                        i.picture = Some((ctx.add_image(size.0, size.1, rgba), size.0 as f32 / size.1.max(1) as f32));
                    }
                }
                Packed::Page(path, page) => {
                    if let Some(i) = self.parcel.items.iter_mut().find(|i| i.path == path) {
                        let (w, h) = page.dimensions();
                        i.page = Some((ctx.add_image(w, h, page.into_raw()), w as f32 / h.max(1) as f32));
                    }
                }
                Packed::Film(path, size, long, small) => {
                    if let Some(i) = self.parcel.items.iter_mut().find(|i| i.path == path) {
                        i.film = Some((size, long, small));
                        if is_mp4(&end_of(&i.path)) {
                            i.part = None;
                        }
                    }
                }
                Packed::Base(path, base) => {
                    if let Some(i) = self.parcel.items.iter_mut().find(|i| i.path == path) {
                        i.base = Some(base);
                    }
                }
                Packed::Painted(path, edits, made) => {
                    let ours = self.parcel.editor.as_ref().is_some_and(|e| e.path == path);
                    if ours && let Some(mut e) = self.parcel.editor.take() {
                        self.trash.extend(e.end());
                    }
                    let Some((file, small)) = made else {
                        shell.say("This photo can't be edited");
                        continue;
                    };
                    if let Some(i) = self.parcel.items.iter_mut().find(|i| i.path == path) {
                        i.size = std::fs::metadata(&file).map_or(i.size, |m| m.len());
                        (i.made, i.edits) = (Some(file), edits);
                        let (w, h) = small.dimensions();
                        let new = (ctx.add_image(w, h, small.into_raw()), w as f32 / h.max(1) as f32);
                        self.trash.extend(i.picture.replace(new).map(|p| p.0));
                    }
                }
                Packed::Sized(path, hd, file) => {
                    if hd == self.parcel.hd
                        && let Some(i) = self.parcel.items.iter_mut().find(|i| i.path == path)
                    {
                        i.part = None;
                        if let Some(f) = file {
                            i.size = std::fs::metadata(&f).map_or(i.size, |m| m.len());
                            i.made = Some(f).filter(|f| *f != path);
                        }
                    }
                }
                Packed::Part(path, part) => {
                    if let Some(i) = self.parcel.items.iter_mut().find(|i| i.path == path) {
                        i.part = Some(part);
                    }
                }
                Packed::Made(path, made) => {
                    if let Some(i) = self.parcel.items.iter_mut().find(|i| i.path == path) {
                        i.part = None;
                        match made {
                            Ok(new) if new != path => {
                                i.size = std::fs::metadata(&new).map_or(i.size, |m| m.len());
                                i.made = Some(new);
                            }
                            // It goes as it is, as a file.
                            _ => i.film = None,
                        }
                    }
                }
            }
            ctx.request_repaint();
        }
    }

    pub(super) fn parcel_page(&mut self, ctx: &mut Context, shell: &mut Shell) {
        if !self.parcel.panel.there() || self.parcel.who >= self.chats.len() {
            if !self.hand.on() {
                self.unpack();
            }
            return;
        }
        let k = self.parcel.who;
        let name = self.chats[k].name.clone();
        let b = shell.room(ctx);
        let paints = self.parcel.editor.is_some();
        // Changing a photo needs more room.
        let size = if paints { vec2((b.width() - 60.0).min(700.0), (b.height() - 50.0).min(760.0)) } else { vec2((b.width() - 60.0).min(460.0), (b.height() - 120.0).min(540.0)) };
        // It stands above the field it came from.
        let x = self.flow.blobs[k].card().center().x - size.x * 0.5;
        let min = vec2(x.clamp(b.min.x + 20.0, b.max.x - 20.0 - size.x), b.center().y - size.y * 0.5);
        let target = Rect::from_min_size(min, size);
        // Going back from the photo, not from sending it.
        let mut painted = if paints && self.parcel.panel.on && ctx.input.take_key(Key::Escape) { Done::Leave } else { Done::No };
        let mut paint = false;
        let trash = &mut self.trash;
        let Parcel { panel, items, at, text, focus, once, hd, editor, .. } = &mut self.parcel;
        let ready = items.iter().all(|i| i.part.is_none());
        let can_once = !items.is_empty() && items.iter().all(Item::seen);
        *once &= can_once;
        let (mut send, mut close, mut less) = (false, false, None);
        let (photos, mut other_size) = (items.iter().any(|i| i.photo && i.base.is_some()), false);
        let was = panel.on;
        let mut said = None;
        panel.show(ctx, shell, "parcel", target, true, |ui, _| {
            // Changing the photo takes the place of what is in the parcel, and gives it back.
            super::trade::trade(ui, Id::new("parcel"), editor.is_some(), vec2(0.0, 14.0));
            if let Some(e) = editor {
                let d = e.show(ui, trash);
                if d != Done::No {
                    painted = d;
                }
                return;
            }
            let area = ui.max_rect;
            let title = fit(ui, &format!("Send to {name}"), &TextStyle::new(17.0).weight(Weight::Semibold), area.width() - 50.0);
            ui.painter().text(vec2(area.min.x + 4.0, area.min.y + 4.0), &title, Color::WHITE);
            if tap(ui, Id::new("parcel close"), vec2(area.max.x - 14.0, area.min.y + 14.0), 36.0, Icon::Close, "Cancel", Color::TRANSPARENT, Color::WHITE) {
                close = true;
            }
            let field = Rect { min: vec2(area.min.x, area.max.y - 46.0), max: vec2(area.max.x - 56.0, area.max.y) };
            // The small ones make room when a second one comes, and give it back.
            let strip = ui.ctx.animate_bool(Id::new("parcel strip"), items.len() > 1, Tuning::SMOOTH).clamp(0.0, 1.0);
            let row = 66.0 * strip;
            let view = Rect { min: area.min + vec2(0.0, 44.0), max: vec2(area.max.x, field.min.y - 14.0 - row) };
            *at = (*at).min(items.len().saturating_sub(1));
            if let Some(i) = items.get(*at) {
                // The buttons lie in the corners of the picture. A slim one
                // has no room for them, they stand beside it then.
                let mut on = view;
                match i.picture {
                    Some((picture, shape)) => {
                        let w = view.width().min(view.height() * shape);
                        let r = Rect::from_center_size(view.center(), vec2(w, w / shape));
                        on = Rect::from_center_size(r.center(), vec2(r.width().max(150.0).min(view.width()), r.height().max(44.0).min(view.height())));
                        on = Rect { min: on.min + Vec2::splat(4.0), max: on.max - Vec2::splat(4.0) };
                        // It comes up out of the sheet when it changes.
                        let t = ui.ctx.animate(Id::new(("parcel picture", &i.path)), 1.0, Tuning::SMOOTH);
                        ui.painter().image(r.scale_from_center(t, t), 18.0, picture, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
                        if let Some((_, long, _)) = &i.film {
                            let says = match i.part {
                                Some(p) => format!("Preparing, {:.0} %", p * 100.0),
                                None => crate::link::length(long.round() as u32),
                            };
                            let l = ui.layout_text(&says, &TextStyle::new(12.5).weight(Weight::Medium));
                            let c = Rect::from_min_size(vec2(r.min.x + 12.0, r.max.y - 38.0), l.size + vec2(38.0, 9.0));
                            let mut p = ui.painter();
                            p.fill(c, Corner::Capsule, INK.alpha(0.75));
                            p.icon(vec2(c.min.x + 15.0, c.center().y), 15.0, Icon::Video, Color::WHITE);
                            p.text(vec2(c.min.x + 27.0, c.center().y - l.size.y * 0.5), &l, Color::WHITE);
                        }
                    }
                    None => {
                        let mid = view.center() - vec2(0.0, 16.0);
                        let a = fit(ui, &i.name, &TextStyle::new(15.0).weight(Weight::Semibold), view.width() - 40.0);
                        let l = ui.layout_text(&media::size_word(i.size), &TextStyle::new(13.0));
                        let mut p = ui.painter();
                        p.fill(view, 20.0, Color::white(0.06));
                        p.icon(mid - vec2(0.0, 22.0), 44.0, if i.photo { Icon::Photo } else { Icon::File }, Color::WHITE);
                        p.text(vec2(mid.x - a.size.x * 0.5, mid.y + 18.0), &a, Color::WHITE);
                        p.text(vec2(mid.x - l.size.x * 0.5, mid.y + 40.0), &l, Color::white(0.74));
                    }
                }
                if i.base.is_some() && i.part.is_none() && tap(ui, Id::new("parcel paint"), vec2(on.min.x + 20.0, on.min.y + 20.0), 36.0, Icon::Pencil, "Edit photo", INK.alpha(0.6), Color::WHITE) {
                    paint = true;
                }
                if photos {
                    let r = Rect::from_min_size(vec2(on.min.x + 44.0, on.min.y + 2.0), vec2(48.0, 36.0));
                    let id = Id::new("parcel hd");
                    let p = ui.interact(id, r, Sense::Click);
                    ui.ctx.focusable(id);
                    if let Some(n) = ui.access(id, Role::Button, r) {
                        n.label(if *hd { "Send in standard quality" } else { "Send in HD" });
                        n.toggled(*hd);
                    }
                    if p.hovered {
                        ui.ctx.cursor = Cursor::Pointer;
                    }
                    let on = ui.ctx.animate_bool(id.with("on"), *hd, Tuning::SNAP).clamp(0.0, 1.0);
                    let over = ui.ctx.animate_bool(id.with("over"), p.hovered || ui.ctx.shows_focus(id), Tuning::SNAP);
                    let l = ui.layout_text("HD", &TextStyle::new(13.5).weight(Weight::Bold));
                    let mut q = ui.painter();
                    q.fill(r, Corner::Capsule, INK.alpha(0.6).lerp(MILK, on));
                    q.fill(r, Corner::Capsule, Color::white(0.12 * over));
                    q.text_centered(r, &l, Color::WHITE.lerp(INK, on), 1.0);
                    if p.clicked {
                        *hd = !*hd;
                        other_size = true;
                        said = Some(if *hd { "Photos will be sent in HD" } else { "Photos will be sent in standard quality" });
                    }
                }
                let out = vec2(on.max.x - 20.0, on.min.y + 20.0);
                if items.len() > 1 && tap(ui, Id::new("parcel less"), out, 32.0, Icon::Trash, "Remove this one", INK.alpha(0.6), Color::WHITE) {
                    less = Some(*at);
                }
            }
            // All of them small, when there are several.
            if strip > 0.02 {
                let all = ui.opacity;
                ui.opacity *= strip;
                let step = ((view.width() + 8.0) / items.len() as f32).min(60.0);
                for (n, i) in items.iter().enumerate() {
                    let r = Rect::from_min_size(vec2(view.min.x + step * n as f32, view.max.y + 12.0), vec2((step - 8.0).max(6.0), 52.0));
                    let id = Id::new(("parcel item", &i.path));
                    let press = ui.interact(id, r, Sense::Click);
                    ui.ctx.focusable(id);
                    if let Some(a) = ui.access(id, Role::Button, r) {
                        a.label(&i.name);
                    }
                    if press.hovered {
                        ui.ctx.cursor = Cursor::Pointer;
                    }
                    if press.clicked {
                        *at = n;
                    }
                    let on = ui.ctx.animate_bool(id.with("on"), n == *at, Tuning::SNAP);
                    let mut p = ui.painter();
                    p.fill(r, 12.0, Color::white(0.1));
                    match i.picture {
                        Some((picture, shape)) => p.image(r, 12.0, picture, cover(shape, r), Color::WHITE),
                        None => p.icon(r.center(), 20.0, if i.photo { Icon::Photo } else { Icon::File }, Color::WHITE),
                    }
                    p.stroke(r.expand(1.5), 13.0, 2.0, MILK.alpha(on));
                }
                ui.opacity = all;
            }
            ui.painter().fill(field, 23.0, Color::white(0.13));
            let tall = ui.ctx.theme.control_height;
            let y = field.center().y;
            let end = if can_once { field.max.x - 40.0 } else { field.max.x };
            if can_once {
                let at = vec2(field.max.x - 23.0, y);
                let what = if *once { "View once is on" } else { "View once" };
                if tap(ui, Id::new("parcel once"), at, 34.0, Icon::Eye, what, if *once { MILK } else { Color::TRANSPARENT }, if *once { INK } else { Color::WHITE }) {
                    *once = !*once;
                    said = Some(if *once { "They can open it once, then it's gone" } else { "It stays in the chat as usual" });
                }
            }
            let place = Rect { min: vec2(field.min.x + 16.0, y - tall * 0.5), max: vec2(end - 12.0, y + tall * 0.5) };
            let enter = ui.ctx.input.key(Key::Enter);
            let e = ui.in_rect("parcel text", place, |ui| ui.add(TextEdit::new(text).bare().width(place.width() - 4.0)));
            if text.is_empty() {
                let l = ui.layout_text("Add a caption", &TextStyle::new(ui.ctx.theme.body_size));
                ui.painter().text(vec2(place.min.x + 1.0, y - l.size.y * 0.5), &l, Color::white(0.74));
            }
            if std::mem::take(focus) {
                ui.ctx.set_focus(Some(e.id));
            }
            let what = if items.len() > 1 { format!("Send {}", items.len()) } else { "Send it".to_string() };
            send = tap(ui, Id::new("parcel send"), vec2(area.max.x - 23.0, y), 44.0, Icon::Send, &what, MILK, INK) || enter;
        });
        if let Some(s) = said {
            shell.say(s);
        }
        if other_size {
            shell.settings.set("hd photos", self.parcel.hd);
            self.photos_again();
            return ctx.request_repaint();
        }
        self.painting(ctx, paint, painted);
        if send && !ready {
            shell.say("Still preparing it");
            return;
        }
        if let Some(n) = less {
            let i = self.parcel.items.remove(n);
            self.trash.extend(i.picture.into_iter().chain(i.page).map(|p| p.0));
            ctx.request_repaint();
        }
        if send && was {
            self.send_parcel(ctx, &[k], false);
        } else if close || (was && !self.parcel.panel.on) {
            self.parcel.panel.close();
            // What was written is not lost.
            self.chats[k].row.draft = std::mem::take(&mut self.parcel.text);
            self.write = Some(k);
            ctx.request_repaint();
        }
    }

    /// Its pictures go, once nobody sees them any more.
    pub(super) fn unpack(&mut self) {
        let old = std::mem::take(&mut self.parcel.items);
        self.trash.extend(old.into_iter().flat_map(|i| i.picture.into_iter().chain(i.page)).map(|p| p.0));
        if let Some(mut e) = self.parcel.editor.take() {
            self.trash.extend(e.end());
        }
    }

    /// Every photo is made ready in the size that was chosen now.
    fn photos_again(&mut self) {
        let p = &mut self.parcel;
        let hd = p.hd;
        for i in p.items.iter_mut().filter(|i| i.photo && i.base.is_some()) {
            i.part = Some(0.0);
            let (path, edits) = (i.path.clone(), i.edits.clone());
            p.jobs.run_with(move |tell| {
                let most = if hd { HD } else { USUAL };
                let made = || {
                    let (file, photo) = ready_photo(&path, most)?;
                    if edits == Edits::default() {
                        return Some(file);
                    }
                    let to = outbox(&format!("Photo {}.jpg", crate::link::new_id()));
                    paint::save(&paint::make(photo, &edits)?, &to).then_some(to)
                };
                let file = made();
                tell.send(Packed::Sized(path, hd, file));
            });
        }
    }

    /// The photo that is shown large is changed, or that is over.
    fn painting(&mut self, ctx: &mut Context, start: bool, done: Done) {
        let p = &mut self.parcel;
        if start && let Some(i) = p.items.get(p.at) && let Some(base) = &i.base {
            p.editor = Some(Editor::new(i.path.clone(), base.clone(), i.edits.clone()));
            ctx.set_focus(None);
            ctx.request_repaint();
        }
        let Some(e) = &mut p.editor else { return };
        match done {
            Done::Leave => {
                self.trash.extend(e.end());
                p.editor = None;
                p.focus = true;
            }
            Done::Save => {
                e.busy = true;
                let (path, edits) = (e.path.clone(), e.now.clone());
                p.focus = true;
                let most = if p.hd { HD } else { USUAL };
                p.jobs.run_with(move |tell| {
                    let done = || {
                        let (_, photo) = ready_photo(&path, most)?;
                        let out = paint::make(photo, &edits)?;
                        let to = outbox(&format!("Photo {}.jpg", crate::link::new_id()));
                        paint::save(&out, &to).then_some(())?;
                        Some((to, image::DynamicImage::ImageRgba8(out).thumbnail(1100, 1100).to_rgba8()))
                    };
                    let made = done();
                    tell.send(Packed::Painted(path, edits, made));
                });
            }
            Done::No => return,
        }
        ctx.request_repaint();
    }

    /// Sends it to these chats. `hand`: from the edge, so nothing that is
    /// begun in the chat has to do with it.
    pub(super) fn send_parcel(&mut self, ctx: &mut Context, to: &[usize], hand: bool) {
        self.parcel.panel.close();
        let text = std::mem::take(&mut self.parcel.text).trim().to_string();
        let items = std::mem::take(&mut self.parcel.items);
        for (n, k) in to.iter().enumerate() {
            self.send_items(ctx, *k, &items, text.clone(), n == 0, hand);
        }
        self.trash.extend(items.into_iter().flat_map(|i| i.page.into_iter().chain(i.picture.filter(|_| !i.seen()))).map(|p| p.0));
    }

    /// `first`: the pictures go to this chat, the others make their own.
    fn send_items(&mut self, ctx: &mut Context, k: usize, items: &[Item], mut text: String, first: bool, hand: bool) {
        let q = &self.quotes[k];
        let mut to = (!hand && q.on && !q.edit).then(|| q.m.clone());
        if !hand {
            self.quote_off(k);
        }
        // Photos that go together are shown together.
        let photos = items.iter().filter(|i| i.photo).count() as u32;
        let once = self.parcel.once;
        let album = (photos > 1 && !once).then(crate::link::new_id);
        if let Some(id) = &album {
            self.ask(Ask::Album { chat: self.chats[k].row.id.clone(), id: id.clone(), photos });
        }
        for (n, i) in items.iter().enumerate() {
            let shape = i.picture.map_or(1.0, |p| p.1);
            let answers = to.take();
            let end = end_of(&i.path);
            let sound = SOUNDS.contains(&end.as_str());
            let (kind, more, detail) = match &i.film {
                _ if i.photo && i.picture.is_some() => (Kind::Photo, More::None, i.name.clone()),
                Some((_, long, _)) if i.picture.is_some() => (Kind::Video, More::Video { round: false, gif: false }, crate::link::length(long.round() as u32)),
                _ if sound => (Kind::Voice, More::Voice { wave: Vec::new(), song: true }, String::new()),
                _ => (Kind::File, More::None, i.name.clone()),
            };
            let ((width, height), preview) = i.film.as_ref().map_or(((0, 0), Vec::new()), |f| (f.0, f.2.clone()));
            let path = i.made.clone().unwrap_or(i.path.clone());
            let m = Message {
                id: crate::link::new_id(),
                chat: self.chats[k].row.id.clone(),
                sender: self.me(),
                own: true,
                time: talk::now() + n as i64,
                kind,
                more,
                mentions: self.mentions(k, &text),
                expires: self.expires(k),
                text: std::mem::take(&mut text),
                detail,
                quote: answers.as_ref().map(people::quote),
                status: if self.made_up { Status::Sent } else { Status::Waiting },
                media: Some(Media { mime: mime(&end_of(&path)).into(), size: i.size, width, height, preview, file: Some(path.clone()) }),
                ..Default::default()
            };
            if let (Some((picture, _)), Kind::Photo | Kind::Video) = (i.picture.filter(|_| first), m.kind) {
                self.pictures.insert(m.id.clone(), picture);
                self.media.aspect.insert(m.id.clone(), shape);
                self.media.have(&m.id);
            }
            if !self.made_up {
                self.media.part.insert(m.id.clone(), 0.0);
            }
            let album = album.clone().filter(|_| i.photo);
            self.ask(Ask::SendFile { message: m.clone(), path, album, answers: answers.map(|t| (t.chat, t.id)), once });
            // What can be opened once is not kept here either.
            self.came(ctx, if once { Message { kind: Kind::Once, media: None, more: More::None, detail: String::new(), ..m } } else { m });
        }
        if hand {
            return ctx.request_repaint();
        }
        self.scroll[k].0 = 0.0;
        self.write = Some(k);
        ctx.request_repaint();
    }
}
