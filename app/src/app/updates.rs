//! Updates: what people post for a day, and channels. The posts themselves
//! are messages in a chat that has no drop.

use std::path::{Path, PathBuf};

use glass_kit::prelude::*;
use glass_kit::{image, win};

use super::form::{self, End, Pic};
use super::list::What;
use super::people::MILK;
use super::sheets::{Chosen, Go, Page};
use super::talk::{self, Have};
use super::{Pools, tap};
use crate::model::*;

/// A post is gone after this many milliseconds.
const DAY: i64 = 24 * 3_600_000;
/// WhatsApp takes no longer films as a status.
const LONGEST: f32 = 90.0;
/// And no longer words.
const LETTERS: usize = 700;

/// A photo or film that was chosen for a post.
pub struct Picked {
    pub path: PathBuf,
    pub film: bool,
    pub long: f32,
    pub media: Media,
    /// How it looks, until it is an image.
    pub rgba: ((u32, u32), Vec<u8>),
    pub image: Option<(ImageId, f32)>,
}

/// Everything somebody posted that is still there, the oldest first.
pub struct Poster {
    pub who: PersonId,
    pub posts: Vec<usize>,
    /// Which of them is the first you have not seen.
    pub new: Option<usize>,
    pub last: i64,
}

/// "12 min ago"
pub fn ago(time: i64) -> String {
    match (talk::now() - time).max(0) / 60_000 {
        0 => "Just now".into(),
        n @ 1..=59 => format!("{n} min ago"),
        n if n < 24 * 60 => format!("{} h ago", n / 60),
        _ => Day::of_time(talk::moment(time)).words(),
    }
}

fn read(path: &Path) -> Result<Picked, String> {
    let end = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let photo = ["jpg", "jpeg", "png", "webp", "bmp"].contains(&end.as_str());
    let small = |p: &image::RgbaImage| {
        let mut out = std::io::Cursor::new(Vec::new());
        let _ = image::DynamicImage::ImageRgba8(p.clone()).thumbnail(100, 100).to_rgb8().write_to(&mut out, image::ImageFormat::Jpeg);
        out.into_inner()
    };
    if photo {
        let (path, whole) = super::parcel::ready_photo(path, super::parcel::HD).ok_or("This picture can't be opened")?;
        let (width, height) = (whole.width(), whole.height());
        let p = whole.thumbnail(1100, 1100).to_rgba8();
        let media = Media { mime: "image/jpeg".into(), width, height, preview: small(&p), file: Some(path.clone()), ..Default::default() };
        return Ok(Picked { path, film: false, long: 0.0, media, rgba: (p.dimensions(), p.into_raw()), image: None });
    }
    let s = glass_kit::film::still(path, 1100).map_err(|_| "Only photos and videos can be posted".to_string())?;
    if s.seconds > LONGEST + 1.0 {
        return Err(format!("Status videos can be up to {LONGEST} seconds long. This one is longer."));
    }
    let path = if end == "mp4" || end == "m4v" {
        path.to_path_buf()
    } else {
        let to = super::parcel::outbox(&format!("Status {}.mp4", talk::now()));
        glass_kit::film::convert(path, &to, 1280, |_| true)?;
        to
    };
    let size = std::fs::metadata(&path).map_or(0, |m| m.len());
    let p = image::RgbaImage::from_raw(s.picture.width, s.picture.height, s.picture.rgba).ok_or("This video can't be opened")?;
    let media = Media { mime: "video/mp4".into(), size, width: s.width, height: s.height, preview: small(&p), file: Some(path.clone()) };
    Ok(Picked { path, film: true, long: s.seconds, media, rgba: (p.dimensions(), p.into_raw()), image: None })
}

fn follow(n: impl TryInto<u64>) -> String {
    let n = n.try_into().unwrap_or(0);
    if n == 1 { "1 follower".into() } else { format!("{} followers", many(n as _)) }
}

impl Pools {
    /// Everybody's posts are read from the disk.
    pub(super) fn status_load(&mut self) {
        let k = self.chat_or_new(STATUS);
        if self.chats[k].have == Have::Nothing && !self.made_up {
            self.chats[k].have = Have::Soon;
            self.load_messages(k, false);
        }
    }

    /// Who posted something that is still there, the newest first.
    pub(super) fn posters(&self) -> Vec<Poster> {
        let Some(k) = self.chat_of(STATUS) else { return Vec::new() };
        let now = talk::now();
        let mut out: Vec<Poster> = Vec::new();
        for (i, m) in self.chats[k].messages.iter().enumerate() {
            if m.time + DAY < now || matches!(m.kind, Kind::Deleted | Kind::Note) {
                continue;
            }
            let p = match out.iter().position(|p| p.who == m.sender) {
                Some(n) => &mut out[n],
                None => {
                    out.push(Poster { who: m.sender.clone(), posts: Vec::new(), new: None, last: 0 });
                    out.last_mut().expect("pushed just now")
                }
            };
            if !m.own && !m.heard && p.new.is_none() {
                p.new = Some(p.posts.len());
            }
            p.posts.push(i);
            p.last = p.last.max(m.time);
        }
        out.sort_by_key(|p| std::cmp::Reverse(p.last));
        out
    }

    /// Whether anybody posted something you want and have not seen.
    pub(super) fn updates_new(&self) -> bool {
        let Some(k) = self.chat_of(STATUS) else { return false };
        let now = talk::now();
        self.chats[k].messages.iter().any(|m| !m.own && !m.heard && m.time + DAY > now && m.kind != Kind::Deleted && !self.sheets.hushed.contains(&m.sender))
    }

    /// A line for somebody's posts, with a ring that has a part for each.
    fn poster_row(&self, ui: &mut Ui, p: &Poster) -> Response {
        let words = match p.posts.len() {
            1 => ago(p.last),
            n => format!("{n} posts, {}", ago(p.last).to_lowercase()),
        };
        let r = self.face_row(ui, Id::new(("poster", &p.who)), &p.who, &words, End::No);
        let c = vec2(r.rect.min.x + 19.0, r.rect.center().y);
        let n = p.posts.len().min(24);
        let part = std::f32::consts::TAU / n as f32;
        let gap = if n > 1 { 0.16f32.min(part * 0.3) } else { 0.0 };
        for i in 0..n {
            let seen = p.new.is_none_or(|new| i < new);
            let ink = if seen { Color::white(0.32) } else { MILK };
            ui.painter().arc(c, 23.5, if seen { 1.6 } else { 2.4 }, -std::f32::consts::FRAC_PI_2 + part * i as f32 + gap * 0.5, part - gap, ink, ink);
        }
        r
    }

    pub(super) fn updates_page(&mut self, ui: &mut Ui, shell: &mut Shell) {
        let me = self.me();
        let (mine, others): (Vec<Poster>, Vec<Poster>) = self.posters().into_iter().partition(|p| p.who == me);
        let mut look = None;
        // Room for the ring at the left.
        ui.space(2.0);
        let r = match mine.first() {
            Some(p) => {
                let r = self.poster_row(ui, p);
                if r.clicked {
                    look = Some((me.clone(), r.rect));
                }
                r
            }
            None => {
                let r = self.face_row(ui, Id::new("your status"), &me, "Add a status for 24 hours", End::No);
                if r.clicked {
                    self.sheets.go = Some(Go::To(Page::Post));
                }
                r
            }
        };
        if form::beside(ui, Id::new("new post"), r.rect, 0, Icon::Plus, "Add a status") {
            self.sheets.go = Some(Go::To(Page::Post));
            look = None;
        }
        let (quiet, others): (Vec<Poster>, Vec<Poster>) = others.into_iter().partition(|p| self.sheets.hushed.contains(&p.who));
        let (new, seen): (Vec<Poster>, Vec<Poster>) = others.into_iter().partition(|p| p.new.is_some());
        let mut hush = None;
        // Whoever moves to another group of these glides there.
        let order: Vec<&str> = new.iter().chain(&seen).chain(&quiet).map(|p| p.who.as_str()).collect();
        let t = super::trade::turned(ui.ctx, Id::new("posters"), order);
        for (what, list) in [("New", &new), ("Seen", &seen), ("Muted", &quiet)] {
            if list.is_empty() {
                continue;
            }
            form::head(ui, what);
            for p in list {
                // Where this line grew out of, and what it came with. `face_row`
                // takes its place from the layout, so the layout moves instead.
                let place = Rect::from_min_size(ui.next_pos(), vec2(ui.available_width(), 52.0));
                let (at, came) = super::trade::row(ui.ctx, Id::new(("poster", &p.who)), place, ui.max_rect.min, t);
                let by = at.min - place.min;
                let all = ui.opacity;
                ui.opacity *= came;
                ui.cursor += by;
                let r = self.poster_row(ui, p);
                ui.cursor -= by;
                ui.opacity = all;
                if r.clicked {
                    look = Some((p.who.clone(), r.rect));
                }
                if r.secondary_clicked {
                    hush = Some(p.who.clone());
                }
            }
        }
        if new.is_empty() && seen.is_empty() {
            form::words(ui, "No status updates today.");
        }
        form::head(ui, "Channels");
        self.channels_page(ui, shell);
        if let Some(who) = hush {
            self.hush(shell, &who);
        }
        if let Some((who, home)) = look {
            // The one that was clicked, then everybody else of its kind.
            let row = if who == me { vec![who.clone()] } else { new.iter().chain(&seen).chain(&quiet).map(|p| p.who.clone()).collect::<Vec<_>>() };
            let at = row.iter().position(|w| *w == who).unwrap_or(0);
            let c = vec2(home.min.x + 19.0, home.center().y);
            self.look(ui.ctx, row[at..].to_vec(), Rect::from_center_size(c, Vec2::splat(44.0)));
        }
    }

    /// The channels you follow.
    pub(super) fn channels_page(&mut self, ui: &mut Ui, shell: &mut Shell) {
        let mut all: Vec<Channel> = self.sheets.channels.clone().unwrap_or_default();
        all.sort_by_key(|c| std::cmp::Reverse(self.chat_of(&c.id).map_or(0, |k| self.chats[k].row.last)));
        for c in all {
            let k = self.chat_of(&c.id);
            let last = k.and_then(|k| self.chats[k].messages.last().map(|m| m.brief())).filter(|t| !t.is_empty());
            let about = last.unwrap_or_else(|| follow(c.followers));
            let unread = k.map_or(0, |k| self.chats[k].row.unread).to_string();
            // Room at the right end for the button that tells about it.
            let word = format!("{unread}                    ");
            let end = if unread != "0" && !c.muted { End::Word(&word) } else { End::Word("                    ") };
            let r = self.face_row(ui, Id::new(("channel", &c.id)), &c.id, &about, end);
            let name = self.title_of(&c.id);
            if form::beside(ui, Id::new(("about channel", &c.id)), r.rect, 0, Icon::Info, &format!("About {name}")) {
                self.sheets.go = Some(Go::To(Page::Channel(c.id.clone())));
            } else if r.clicked {
                self.talk_to(ui.ctx, shell, &c.id);
            }
        }
        if form::row(ui, Id::new("follow"), Pic::Icon(Icon::Plus), "Follow a channel", "", End::Go).clicked {
            self.sheets.go = Some(Go::To(Page::Follow));
        }
    }

    /// This file is what you post next.
    pub(super) fn post_file(&mut self, shell: &mut Shell, path: &Path) {
        let here = Rect::from_center_size(shell.body.center(), Vec2::splat(60.0));
        self.page_open(Page::Post, here);
        let path = path.to_path_buf();
        self.sheets.jobs.run(move || Chosen::Post(read(&path)));
    }

    /// Posts of this person are not wanted, or are again.
    pub(super) fn hush(&mut self, shell: &mut Shell, who: &str) {
        let on = !self.sheets.hushed.remove(who);
        if on {
            self.sheets.hushed.insert(who.into());
        }
        self.ask(Ask::Hush { who: who.into(), on });
        let name = self.title_of(who);
        shell.say(if on { format!("{name}'s status muted") } else { format!("{name}'s status unmuted") });
    }

    pub(super) fn follow_page(&mut self, ui: &mut Ui, shell: &mut Shell) {
        form::words(ui, "Paste the channel link. You find it on its page, under \"Share\".");
        let mut focus = std::mem::take(&mut self.sheets.focus);
        form::line(ui, "channel", &mut self.sheets.text, "https://whatsapp.com/channel/…", &mut focus);
        match self.sheets.found.clone() {
            Some(Ok(c)) => {
                ui.space(4.0);
                let (color, letter, image) = self.look_of(&c.id);
                form::portrait(ui, Id::new("channel face"), color, &letter, image, "");
                form::title(ui, &c.name);
                form::middle(ui, &format!("{}{}", follow(c.followers), if c.verified { ", verified" } else { "" }));
                if !c.about.is_empty() {
                    ui.styled_text(&c.about, TextStyle::new(13.5).wrap(ui.available_width()), Color::white(0.9));
                }
                if c.follows {
                    if form::main(ui, "Open it", true) {
                        self.talk_to(ui.ctx, shell, &c.id);
                    }
                } else if form::main(ui, "Follow", true) {
                    self.ask(Ask::Follow { chat: c.id.clone(), on: true });
                    let id = c.id.clone();
                    self.sheets.channels.get_or_insert_default().push(Channel { follows: true, ..c });
                    self.talk_to(ui.ctx, shell, &id);
                }
            }
            other => {
                if let Some(Err(why)) = other {
                    form::words(ui, &why);
                }
                if form::main(ui, "View", !self.sheets.text.trim().is_empty()) {
                    match super::about::code_in(&self.sheets.text, "whatsapp.com/channel/") {
                        Some(code) => {
                            self.sheets.found = None;
                            self.ask(Ask::FindChannel(code));
                        }
                        None => self.sheets.wrong = "That isn't a channel link".into(),
                    }
                }
            }
        }
    }

    /// A channel you follow: who it is, what it is about, and what can be done.
    pub(super) fn channel_page(&mut self, ui: &mut Ui, shell: &mut Shell, chat: &PersonId) {
        let Some(c) = self.sheets.channels.as_ref().and_then(|all| all.iter().find(|c| c.id == *chat)).cloned() else {
            form::words(ui, "Loading info");
            return;
        };
        let (color, letter, image) = self.look_of(chat);
        form::portrait(ui, Id::new(("channel about face", chat)), color, &letter, image, "");
        form::title(ui, &c.name);
        form::middle(ui, &format!("{}{}", follow(c.followers), if c.verified { ", verified" } else { "" }));
        if !c.about.is_empty() {
            ui.space(4.0);
            ui.styled_text(&c.about, TextStyle::new(13.5).wrap(ui.available_width()), Color::white(0.9));
        }
        ui.space(4.0);
        let mut on = c.muted;
        if form::switch(ui, &mut on, "Mute notifications", "") {
            if let Some(all) = self.sheets.channels.as_mut()
                && let Some(c) = all.iter_mut().find(|c| c.id == *chat)
            {
                c.muted = on;
            }
            if let Some(k) = self.chat_of(chat) {
                self.chats[k].row.muted = if on { i64::MAX } else { 0 };
            }
            self.ask(Ask::HushChannel { chat: chat.clone(), on });
            shell.say(if on { "Channel muted" } else { "Channel unmuted" });
        }
        if form::row(ui, Id::new(("channel about files", chat)), Pic::Icon(Icon::Photo), "Photos and files", "", End::Go).clicked {
            let home = Rect::from_center_size(ui.max_rect.center(), Vec2::splat(44.0));
            self.sheets.go = Some(Go::Close);
            self.list_open(What::Files(chat.clone()), home);
        }
        ui.space(6.0);
        if form::bad(ui, "Unfollow") {
            let says = format!("Unfollowed {}", c.name);
            if let Some(k) = self.chat_of(chat) {
                self.close(k);
                self.chats[k].gone = true;
                self.hide_some();
            }
            self.hold(ui.ctx, shell, Ask::Follow { chat: chat.clone(), on: false }, None, Some(chat.clone()), says);
            self.sheets.go = Some(Go::Close);
            self.dirty = true;
        }
    }

    // ----- your own -----

    pub(super) fn post_page(&mut self, ui: &mut Ui, shell: &mut Shell) {
        let w = ui.available_width();
        let paint = Color::hex(PAINTS[self.sheets.paint % PAINTS.len()] & 0xff_ffff);
        let card = ui.allocate(vec2(w, 210.0));
        match self.sheets.post.as_ref().and_then(|p| p.image) {
            Some((image, shape)) => {
                ui.painter().fill(card, 20.0, Color::black(0.35));
                ui.painter().image(contain(shape, card), 14.0, image, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
                if tap(ui, Id::new("no picture"), vec2(card.max.x - 22.0, card.min.y + 22.0), 32.0, Icon::Close, "Remove picture", Color::black(0.5), Color::WHITE) {
                    self.sheets.post = None;
                }
            }
            None => {
                let text = self.sheets.text.trim();
                let says = if text.is_empty() { "Your messages" } else { text };
                paint_card(ui, card, 20.0, paint, says, if text.is_empty() { 0.5 } else { 1.0 }, 24.0);
            }
        }
        if self.sheets.post.is_none() {
            let y = ui.next_pos().y;
            let line = ui.allocate(vec2(w, 32.0));
            for (n, c) in PAINTS.iter().enumerate() {
                let at = vec2(line.min.x + 16.0 + 40.0 * n as f32, y + 16.0);
                let id = Id::new(("paint", n));
                let c = Color::hex(c & 0xff_ffff);
                if tap(ui, id, at, 28.0, Icon::Drop, &format!("Color {}", n + 1), c, c) {
                    self.sheets.paint = n;
                }
                let on = ui.ctx.animate_bool(id.with("on"), n == self.sheets.paint, Tuning::SNAP);
                ui.painter().stroke(Rect::from_center_size(at, Vec2::splat(28.0 + 7.0 * on)), Corner::Capsule, 2.0, MILK.alpha(on));
            }
            if tap(ui, Id::new("status picture"), vec2(line.max.x - 18.0, y + 16.0), 34.0, Icon::Photo, "Photo or video", Color::white(0.12), Color::WHITE) {
                let window = shell.window;
                self.sheets.jobs.run_with(move |tell| {
                    if let Some(p) = win::choose_file(window, "Post a photo or video", "*.jpg;*.jpeg;*.png;*.webp;*.bmp;*.mp4;*.m4v;*.mov;*.webm;*.mkv;*.avi;*.wmv") {
                        tell.send(Chosen::Post(read(&p)));
                    }
                });
            }
        }
        let mut focus = std::mem::take(&mut self.sheets.focus);
        let hint = if self.sheets.post.is_some() { "Add a caption" } else { "Type a status" };
        form::field(ui, "status text", &mut self.sheets.text, hint, 3, &mut focus);
        form::words(ui, "Your contacts can see it for 24 hours. Choose who sees it on your phone.");
        let ready = self.sheets.post.is_some() || !self.sheets.text.trim().is_empty();
        let over = self.sheets.text.trim().chars().count().saturating_sub(LETTERS);
        if over > 0 {
            form::words(ui, &if over == 1 { "1 character too many".to_string() } else { format!("{over} characters too many") });
        }
        if form::main(ui, "Post", ready && over == 0) {
            let text = self.sheets.text.trim().to_string();
            let time = talk::now();
            let m = Message {
                id: crate::link::new_id(),
                chat: STATUS.into(),
                sender: self.me(),
                own: true,
                time,
                expires: time + DAY,
                text,
                status: if self.made_up { Status::Sent } else { Status::Waiting },
                ..Default::default()
            };
            let (m, path) = match self.sheets.post.take() {
                Some(p) => {
                    let (kind, detail, more) = if p.film { (Kind::Video, crate::link::length(p.long.round() as u32), More::Video { round: false, gif: false }) } else { (Kind::Photo, String::new(), More::None) };
                    if let Some((i, shape)) = p.image {
                        self.pictures.insert(m.id.clone(), i);
                        self.media.aspect.insert(m.id.clone(), shape);
                        self.media.have(&m.id);
                    }
                    (Message { kind, detail, more, media: Some(p.media), ..m }, Some(p.path))
                }
                None => (Message { more: More::Paint { color: PAINTS[self.sheets.paint % PAINTS.len()] }, ..m }, None),
            };
            self.ask(Ask::Post { message: m.clone(), path });
            self.came(ui.ctx, m);
            self.sheets.go = Some(Go::Back);
            shell.say("Status posted for 24 hours");
        }
    }
}

/// Words in the middle of a painted card, smaller the more there are.
pub fn paint_card(ui: &mut Ui, r: Rect, corner: f32, paint: Color, text: &str, seen: f32, largest: f32) {
    let mut size = largest;
    let mut l = ui.layout_text(text, &TextStyle::new(size).weight(Weight::Semibold).wrap(r.width() - 48.0).align(TextAlign::Center));
    while l.size.y > r.height() - 32.0 && size > 12.0 {
        size -= 2.0;
        l = ui.layout_text(text, &TextStyle::new(size).weight(Weight::Semibold).wrap(r.width() - 48.0).align(TextAlign::Center));
    }
    let mut p = ui.painter();
    // A little light from above, so it is not flat.
    p.gradient(r, corner, paint.lerp(Color::WHITE, 0.10), paint.lerp(Color::BLACK, 0.12), vec2(0.0, 1.0));
    p.text(vec2(r.center().x - l.size.x * 0.5, r.center().y - l.size.y * 0.5), &l, Color::white(seen));
}
