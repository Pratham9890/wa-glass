//! What this PC keeps. Every chat is as large as its files here. Nothing goes
//! by accident: pulling only stretches a drop, and a click only opens it. In
//! it the files are chosen one by one, and then a button has to be held until
//! it is full. After that it can still be undone.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use super::*;
use crate::app::media::size_word;
use crate::model::{Kind, Message, PersonId, Room, STATUS};

/// Where the drops of the chats float, and those of the files of one chat.
const SEA: Rect = Rect { min: vec2(58.0, 90.0), max: vec2(654.0, 316.0) };
const FILES: Rect = Rect { min: vec2(236.0, 92.0), max: vec2(654.0, 308.0) };
/// The chat whose files are shown.
const CHOSEN: Vec2 = vec2(142.0, 186.0);
/// So many are shown at once. Smaller ones could not be told apart.
const CHATS: usize = 10;
const MOST: usize = 26;
/// From this size on the name of a drop is in it, not below.
const INSIDE: f32 = 36.0;

pub type Laid = Vec<(String, Vec2, f32)>;

#[derive(Default)]
pub struct Keep {
    chats: HashMap<String, Bead>,
    files: HashMap<String, Bead>,
    /// Where they go, and for which list that was worked out.
    pub laid: (u64, Laid),
    laid_files: (u64, Laid),
    /// The chat whose files are shown.
    open: Option<PersonId>,
    /// All files of it are chosen, also the ones that are not shown.
    all: bool,
    /// Chats before this one were seen already.
    first: usize,
    total: Option<Glide>,
}

impl Keep {
    pub fn come(&mut self) {
        self.leave();
        self.first = 0;
        self.chats.clear();
        self.files.clear();
    }
    pub fn inside(&self) -> bool {
        self.open.is_some()
    }
    /// Back to all chats.
    pub fn leave(&mut self) {
        (self.open, self.all) = (None, false);
    }
}

/// Lays drops of these weights side by side into `area`, the heaviest in the
/// middle, as large as they fit. `named` ones that are small have their name
/// below them. Always the same for the same weights.
fn pack(weights: &[f32], area: Rect, least: f32, most: f32, named: bool) -> Vec<(Vec2, f32)> {
    let sum: f32 = weights.iter().sum::<f32>().max(1.0);
    let mut scale = (area.width() * area.height() * 0.5 / (std::f32::consts::PI * sum)).sqrt();
    let label = |p: Vec2, r: f32| (named && r < INSIDE).then(|| Rect::from_center_size(p + vec2(0.0, r + 11.0), vec2(104.0, 16.0)));
    let hits = |l: Option<Rect>, p: Vec2, r: f32| l.is_some_and(|l| (vec2(p.x.clamp(l.min.x, l.max.x), p.y.clamp(l.min.y, l.max.y)) - p).length() < r + 2.0);
    let wide = area.width() / area.height();
    let mut out: Vec<(Vec2, f32)> = Vec::new();
    for _ in 0..40 {
        out.clear();
        for w in weights {
            let r = (w.sqrt() * scale).clamp(least, most);
            let place = (0..1400).map(|n| {
                // A sunflower: evenly over everything, from the middle outwards.
                let (a, d) = (n as f32 * 2.399_963, 3.2 * (n as f32).sqrt());
                area.center() + vec2(a.cos() * d * wide, a.sin() * d)
            });
            let free = |p: &Vec2| {
                let low = label(*p, r);
                let r_in = p.x - r >= area.min.x && p.x + r <= area.max.x && p.y - r >= area.min.y && p.y + r <= area.max.y;
                let l_in = low.is_none_or(|l| l.min.x >= area.min.x - 4.0 && l.max.x <= area.max.x + 4.0 && l.max.y <= area.max.y + 4.0);
                r_in && l_in && out.iter().all(|(o, q)| {
                    let other = label(*o, *q);
                    (*o - *p).length() > r + q + 6.0 && !hits(low, *o, *q) && !hits(other, *p, r) && !low.is_some_and(|l| other.is_some_and(|m| l.intersects(&m)))
                })
            };
            let Some(p) = place.into_iter().find(free) else { break };
            out.push((p, r));
        }
        if out.len() == weights.len() {
            break;
        }
        scale *= 0.92;
    }
    out
}

fn sign(of: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    h.finish()
}

fn files_word(n: usize) -> String {
    if n == 1 { "1 file".into() } else { format!("{n} files") }
}

fn icon_of(m: &Message) -> Icon {
    match m.kind {
        Kind::Photo | Kind::Once => Icon::Photo,
        Kind::Video => Icon::Video,
        Kind::Voice => Icon::Mic,
        Kind::Sticker => Icon::Smile,
        _ => Icon::File,
    }
}

impl Pools {
    /// The chats with files here, without what is going just now, and without
    /// what is behind the password.
    fn rooms_now(&self) -> Option<Vec<Room>> {
        let mut all: Vec<Room> = self.sheets.rooms.as_ref()?.iter().filter(|r| self.chat_of(&r.chat).is_none_or(|k| !self.secret(k))).cloned().collect();
        if let Some((chat, ids)) = self.freeing() {
            let (bytes, files) = self.sheets.freeing;
            for r in all.iter_mut().filter(|r| r.chat == chat) {
                (r.bytes, r.files) = if ids.is_none() { (0, 0) } else { (r.bytes.saturating_sub(bytes), r.files.saturating_sub(files)) };
            }
            all.retain(|r| r.files > 0);
        }
        all.sort_by_key(|r| std::cmp::Reverse(r.bytes));
        Some(all)
    }

    /// The largest files of the chat that is open, without what is going.
    fn files_now(&self, chat: &str) -> Option<Vec<Message>> {
        let (_, all) = self.sheets.large.as_ref().filter(|l| l.0 == chat)?;
        let going = self.freeing().filter(|g| g.0 == chat).map(|g| g.1);
        Some(all.iter().filter(|m| going.is_none_or(|ids| ids.is_some_and(|ids| !ids.contains(&m.id)))).cloned().collect())
    }

    /// It is too late to undo it: the lists say so at once.
    pub fn files_freed(&mut self, chat: &str, ids: Option<&[String]>) {
        let (bytes, files) = std::mem::take(&mut self.sheets.freeing);
        if let Some(rooms) = &mut self.sheets.rooms {
            for r in rooms.iter_mut().filter(|r| r.chat == chat) {
                (r.bytes, r.files) = if ids.is_none() { (0, 0) } else { (r.bytes.saturating_sub(bytes), r.files.saturating_sub(files)) };
            }
            rooms.retain(|r| r.files > 0);
        }
        if let Some((_, all)) = self.sheets.large.as_mut().filter(|l| l.0 == chat) {
            all.retain(|m| ids.is_some_and(|ids| !ids.contains(&m.id)));
        }
    }

    fn room_name(&self, chat: &str) -> String {
        if chat == STATUS { "Status posts".to_string() } else { self.title_of(chat) }
    }

    pub(super) fn keep_title(&self, pond: &Pond) -> String {
        match &pond.keep.open {
            Some(chat) => self.room_name(chat),
            None => Place::Keep.name().into(),
        }
    }

    /// Finds a place for every drop, when there are other ones.
    pub(super) fn keep_lay(&self, keep: &mut Keep) {
        let Some(rooms) = self.rooms_now() else { return };
        if keep.first >= rooms.len() {
            keep.first = 0;
        }
        let shown: Vec<&Room> = rooms.iter().skip(keep.first).take(CHATS).collect();
        let key = sign(shown.iter().map(|r| (&r.chat, r.bytes)).collect::<Vec<_>>());
        if keep.laid.0 != key {
            let at = pack(&shown.iter().map(|r| r.bytes as f32).collect::<Vec<_>>(), SEA, 13.0, 78.0, true);
            keep.laid = (key, shown.iter().zip(at).map(|(r, (p, s))| (r.chat.clone(), p, s)).collect());
        }
    }

    pub(super) fn keep_pool(&mut self, b: &mut Board, shell: &mut Shell, pond: &mut Pond, dt: f32) -> bool {
        let Some(rooms) = self.rooms_now() else {
            let at = b.at(64.0, 70.0);
            b.words("Loading", at, b.size(13.5), Weight::Regular, Color::white(0.8), 0.0);
            return false;
        };
        if pond.keep.open.as_ref().is_some_and(|c| !rooms.iter().any(|r| r.chat == *c)) {
            pond.keep.leave();
        }
        let sum = rooms.iter().map(|r| r.bytes).sum::<u64>() as f32;
        let total = pond.keep.total.get_or_insert_with(|| Glide::new(sum, 0.6, 1.0));
        total.to = sum;
        let mut moving = total.s.step_within(sum, b.ctx.tuning(total.t), dt, (sum * 0.0005).max(1000.0));
        let total = total.now();

        let mut line = None;
        moving |= self.keep_chats(b, pond, &rooms, dt, &mut line);
        moving |= self.keep_files(b, shell, pond, &rooms, dt, &mut line);

        let said = line.unwrap_or_else(|| match &pond.keep.open {
            Some(_) => "Choose files to delete. Your messages stay.".into(),
            None if !pond.say.is_empty() => pond.say.clone(),
            None if rooms.is_empty() => "No photos, videos or files are on this PC".into(),
            None => format!("{} in photos, videos and files", size_word(total.max(1.0) as u64)),
        });
        let at = b.at(64.0, 70.0);
        b.words(&said, at, b.size(13.5), Weight::Regular, Color::white(0.8), 0.0);
        if let Some(n) = b.ctx.access_node(Id::new("keep says"), Role::Label, Rect::from_min_size(at - vec2(0.0, 9.0), vec2(300.0, 18.0)), b.layer) {
            n.label(&said);
        }
        if pond.keep.open.is_some() {
            return moving;
        }

        // What is fetched by itself.
        let mut at = b.at(64.0, 335.0);
        at.x += b.words("Auto-download", at, b.size(12.5), Weight::Medium, Color::white(0.7), 0.0) + b.px(14.0);
        for (n, key, name) in [(0, "photos", "Photos"), (1, "videos", "Videos"), (2, "files", "Files")] {
            let (hit, wide) = b.chip_at(name, at, 0.0, Some(self.media.auto[n]));
            at.x += wide + b.px(15.0);
            if hit {
                self.media.auto[n] = !self.media.auto[n];
                shell.settings.set(&format!("fetch {key}"), self.media.auto[n]);
                pond.say = format!("{name} {}", if self.media.auto[n] { "download automatically" } else { "download only when you click them" });
            }
        }
        if rooms.len() > CHATS {
            let at = b.at(640.0, 335.0);
            let left = rooms.len().saturating_sub(pond.keep.first + CHATS);
            let words = if left > 0 { format!("{left} smaller chats") } else { "The largest chats".into() };
            if b.chip_at(&words, at, 1.0, None).0 {
                pond.keep.first = if left > 0 { pond.keep.first + CHATS } else { 0 };
            }
        }
        moving
    }

    fn keep_chats(&mut self, b: &mut Board, pond: &mut Pond, rooms: &[Room], dt: f32, line: &mut Option<String>) -> bool {
        let keep = &mut pond.keep;
        let mut moving = false;
        for (chat, p, r) in &keep.laid.1 {
            let bead = keep.chats.entry(chat.clone()).or_insert_with(|| {
                let mut b = Bead::new(POOL.center().lerp(*p, 0.4), 0.42, 0.74);
                b.r = Glide::new(0.0, 0.45, 0.68);
                b
            });
            match &keep.open {
                Some(o) if o == chat => {
                    bead.to(CHOSEN);
                    bead.r.to = 58.0;
                }
                // The others make room: outwards, and gone.
                Some(_) => {
                    bead.to(*p + (*p - SEA.center()) * 0.3);
                    bead.r.to = 0.0;
                }
                None => {
                    bead.to(*p);
                    bead.r.to = *r;
                }
            }
        }
        for (chat, bead) in &mut keep.chats {
            if !keep.laid.1.iter().any(|l| l.0 == *chat) {
                bead.r.to = 0.0;
            }
        }
        // The large ones below the small ones, always in the same order.
        let mut order: Vec<String> = keep.chats.keys().cloned().collect();
        order.sort_by(|a, b| keep.chats[b].r.to.total_cmp(&keep.chats[a].r.to).then(a.cmp(b)));
        for chat in order {
            let Some(room) = rooms.iter().find(|r| r.chat == chat) else {
                // Its files are going.
                let bead = keep.chats.get_mut(&chat).expect("it was in the list");
                moving |= bead.step(b.ctx, dt);
                let (at, r) = (b.at(bead.x.now(), bead.y.now()), b.px(bead.r.now()));
                b.bead(at, r, self.keep_color(&chat), 0.0);
                continue;
            };
            let chosen = keep.open.as_ref() == Some(&chat);
            let (name, size) = (self.room_name(&chat), size_word(room.bytes));
            let bead = keep.chats.get_mut(&chat).expect("it was in the list");
            let at = b.at(bead.x.now(), bead.y.now());
            let r = b.px(bead.r.now());
            if bead.r.to > 0.0 {
                let says = if chosen { "Back to all chats".to_string() } else { name.clone() };
                let q = b.touch(Id::new(("keep chat", &chat)), at, r, Role::Button, &says, &size);
                bead.lit.to = q.over as u8 as f32;
                if q.over && !chosen {
                    *line = Some(format!("{name}: {}, {size}", files_word(room.files as usize)));
                }
                if let Some(p) = q.at.filter(|_| !chosen) {
                    // It stretches after the hand, but does not leave.
                    let home = vec2(bead.x.to, bead.y.to);
                    let pull = b.back(p) - home;
                    let far = pull.length().max(1.0);
                    bead.to(home + pull * (34.0 * (1.0 - (-far / 90.0).exp()) / far));
                    *line = Some("Pulling deletes nothing. Click to choose files.".into());
                }
                if q.done == Some(true) {
                    self.sheets.taken.clear();
                    (keep.open, keep.all) = if chosen { (None, false) } else { (Some(chat.clone()), false) };
                    pond.say.clear();
                    if !chosen {
                        self.sheets.large = None;
                        self.look_up_rooms(Some(chat.clone()));
                        if self.made_up {
                            self.sheets.large = Some((chat.clone(), crate::app::people::files(&chat, room.bytes, room.files)));
                        }
                    }
                }
            } else {
                bead.lit.to = 0.0;
            }
            moving |= bead.step(b.ctx, dt);
            let (color, lit) = (self.keep_color(&chat), bead.lit.now());
            b.bead(at, r, color, lit);
            let seen = if bead.r.to > 0.0 { (bead.r.now() / bead.r.to).clamp(0.0, 1.0) } else { 0.0 };
            if seen < 0.05 {
                continue;
            }
            let white = Color::white(seen);
            if bead.r.to >= INSIDE {
                let wide = bead.r.now() * 1.7 * b.map.s;
                let big = if bead.r.to > 60.0 { 15.0 } else { 13.0 };
                let l = b.ctx.text.layout(&name, &TextStyle::new(b.size(big)).weight(Weight::Semibold));
                let k = (wide / l.size.x.max(1.0)).min(1.0);
                let place = Rect::from_center_size(at - vec2(0.0, b.size(8.5)), l.size);
                b.paint().text_centered(place, &l, INK.alpha(seen), k);
                b.words(&size, at + vec2(0.0, b.size(9.5)), b.size(12.5), Weight::Regular, INK.alpha(seen), 0.5);
            } else {
                let style = TextStyle::new(b.size(11.5)).weight(Weight::Semibold);
                let l = b.ctx.text.layout(&format!("{name}, {size}"), &style);
                let k = (b.px(104.0) / l.size.x.max(1.0)).min(1.0);
                let place = Rect::from_center_size(at + vec2(0.0, r + b.px(11.0)), l.size);
                b.paint().text_centered(place, &l, white, k);
            }
            if chosen {
                let low = at + vec2(b.size(6.0), r + b.px(14.0));
                b.name("All chats", low, Color::white(0.9 * seen), 0.5);
                b.icon(low - vec2(b.size(38.0), 0.0), b.size(13.0), Icon::ChevronLeft, Color::white(0.9 * seen));
            }
        }
        keep.chats.retain(|_, d| d.r.to > 0.0 || d.r.now() > 0.4);
        moving
    }

    fn keep_files(&mut self, b: &mut Board, shell: &mut Shell, pond: &mut Pond, rooms: &[Room], dt: f32, line: &mut Option<String>) -> bool {
        let keep = &mut pond.keep;
        let mut moving = false;
        let files = keep.open.as_ref().and_then(|c| self.files_now(c));
        let shown: &[Message] = files.as_deref().map_or(&[], |f| &f[..f.len().min(MOST)]);
        let weight = |m: &Message| m.media.as_ref().map_or(0, |p| p.size);
        let key = sign(shown.iter().map(|m| (&m.id, weight(m))).collect::<Vec<_>>());
        if keep.laid_files.0 != key {
            let at = pack(&shown.iter().map(|m| weight(m) as f32).collect::<Vec<_>>(), FILES, 11.0, 52.0, false);
            keep.laid_files = (key, shown.iter().zip(at).map(|(m, (p, r))| (m.id.clone(), p, r)).collect());
        }
        for (id, p, r) in &keep.laid_files.1 {
            let bead = keep.files.entry(id.clone()).or_insert_with(|| {
                // They come out of the drop of their chat.
                let mut b = Bead::new(CHOSEN, 0.44, 0.76);
                b.r = Glide::new(0.0, 0.42, 0.7);
                b
            });
            bead.to(*p);
            bead.r.to = *r;
        }
        for (id, bead) in &mut keep.files {
            if !keep.laid_files.1.iter().any(|l| l.0 == *id) {
                // The chat takes them back, or they sink away for good.
                bead.r.to = 0.0;
                if keep.open.is_none() {
                    bead.to(CHOSEN);
                }
            }
        }
        let color = keep.open.as_ref().map_or(MILK, |c| self.keep_color(c));
        for m in shown {
            let Some(bead) = keep.files.get_mut(&m.id) else { continue };
            let on = keep.all || self.sheets.taken.contains(&m.id);
            let (at, r) = (b.at(bead.x.now(), bead.y.now()), b.px(bead.r.now()));
            let name = if matches!(m.kind, Kind::File) && !m.detail.is_empty() { m.detail.clone() } else { m.brief() };
            let size = size_word(weight(m));
            let q = b.touch(Id::new(("keep file", &m.id)), at, r, Role::CheckBox, &format!("{name}, {size}"), if on { "Chosen" } else { "" });
            bead.lit.to = q.over as u8 as f32;
            if q.over {
                *line = Some(format!("{}, {size}", crate::notify::cut(&name, 44)));
            }
            if q.done == Some(true) {
                if keep.all {
                    // One less than all of them.
                    keep.all = false;
                    self.sheets.taken = shown.iter().map(|m| m.id.clone()).collect();
                }
                if !self.sheets.taken.remove(&m.id) {
                    self.sheets.taken.insert(m.id.clone());
                }
            }
            let t = b.ctx.animate_bool(Id::new(("keep on", &m.id)), on, Tuning::new(0.3, 0.8)).clamp(0.0, 1.0);
            b.bead(at, r, color.lerp(MILK, t), bead.lit.now());
            if t > 0.02 {
                b.paint().stroke(round(at, r + 3.0 * t), Corner::Circular(r + 3.0 * t), 2.0, Color::white(t));
            }
            let words = r > b.size(23.0);
            let up = if words { b.size(8.0) } else { 0.0 };
            b.icon(at - vec2(0.0, up), (r * 0.95).min(b.size(20.0)), if on { Icon::Check } else { icon_of(m) }, INK);
            if words {
                b.words(&size, at + vec2(0.0, b.size(10.0)), b.size(11.5), Weight::Medium, INK, 0.5);
            }
        }
        for (id, bead) in &mut keep.files {
            moving |= bead.step(b.ctx, dt);
            if !shown.iter().any(|m| m.id == *id) {
                b.bead(b.at(bead.x.now(), bead.y.now()), b.px(bead.r.now()), color, 0.0);
            }
        }
        keep.files.retain(|_, d| d.r.to > 0.0 || d.r.now() > 0.4);

        let Some(chat) = keep.open.clone() else { return moving };
        let Some(room) = rooms.iter().find(|r| r.chat == chat) else { return moving };
        let Some(files) = &files else {
            let at = b.at(FILES.center().x, FILES.center().y);
            b.name("Loading files", at, Color::white(0.8), 0.5);
            return moving;
        };
        let at = b.at(CHOSEN.x, 292.0);
        let all = format!("All {}", files_word(room.files as usize));
        if b.chip_at(&all, at, 0.5, Some(keep.all)).0 {
            keep.all = !keep.all;
            self.sheets.taken.clear();
        }
        if files.len() > MOST || room.files as usize > files.len() {
            let at = b.at(CHOSEN.x, 316.0);
            b.words(&format!("The {} largest are shown", shown.len()), at, b.size(11.5), Weight::Regular, Color::white(0.66), 0.5);
        }

        // The button is only there once something was chosen.
        let taken = &self.sheets.taken;
        let (count, bytes) = if keep.all { (room.files as usize, room.bytes) } else { (taken.len(), files.iter().filter(|m| taken.contains(&m.id)).map(weight).sum()) };
        let there = b.ctx.animate_bool(Id::new("keep button"), count > 0, Tuning::new(0.28, 0.9)).clamp(0.0, 1.0);
        if there > 0.02 && count > 0 {
            let r = Rect { min: b.at(430.0, 317.0), max: b.at(652.0, 344.0) };
            let (seen, live) = (b.seen, b.live);
            b.seen *= there;
            b.live &= there > 0.9;
            let full = b.held("files", r.translate(vec2(0.0, 8.0 * (1.0 - there))), &format!("Hold to delete {}, {}", files_word(count), size_word(bytes)));
            (b.seen, b.live) = (seen, live);
            if full {
                let ids = (!keep.all).then(|| taken.iter().cloned().collect::<Vec<_>>());
                // What was still waiting to be undone goes first.
                self.delete_now();
                self.sheets.freeing = (bytes, count as u32);
                self.hold(b.ctx, shell, Ask::Free { chat, ids }, None, None, format!("{} deleted from this PC", files_word(count)));
                self.sheets.taken.clear();
                if keep.all {
                    keep.leave();
                }
            }
        }
        moving
    }

    pub(super) fn keep_mini(&self, b: &mut Board, kept: &Laid, at: Vec2, r: f32) {
        // As in the pool, and as large as there is room for.
        let far = kept.iter().map(|(_, p, size)| (*p - SEA.center()).length() + size).fold(1.0, f32::max);
        let k = (r * 0.84 / far).min(r * 0.0052);
        for (chat, p, size) in kept {
            b.dot(at + (*p - SEA.center()) * k, size * k, self.keep_color(chat));
        }
    }

    fn keep_color(&self, chat: &str) -> Color {
        if chat == STATUS { IRIS } else { self.color(chat) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every drop is in the pool, and none lies on another one or on its name.
    #[test]
    fn everything_kept_has_room() {
        let lists: [&[f32]; 6] = [
            &[412e6],
            &[412e6, 96.5e6, 18.2e6],
            &[3e9, 2.9e9, 2.8e9, 2.7e9, 2.6e9, 2.5e9, 2.4e9, 2.3e9, 2.2e9, 2.1e9],
            &[9e9, 1e6, 1e6, 9e5, 8e5, 7e5, 6e5, 5e4, 4e3, 0.0],
            &[640e6, 310e6, 120e6, 88e6, 45e6, 20e6, 4e6],
            &[1.0; 10],
        ];
        for w in lists {
            for (area, named, least, most) in [(SEA, true, 13.0, 78.0), (FILES, false, 11.0, 52.0)] {
                let at = pack(w, area, least, most, named);
                assert_eq!(at.len(), w.len(), "{w:?}");
                for (n, (p, r)) in at.iter().enumerate() {
                    assert!(area.expand(0.1).contains(*p - Vec2::splat(*r)) && area.expand(0.1).contains(*p + Vec2::splat(*r)));
                    assert!(at.iter().skip(n + 1).all(|(o, q)| (*o - *p).length() > r + q));
                    assert!(n == 0 || *r <= at[n - 1].1 + 0.01);
                }
            }
        }
        // As many files as are ever shown.
        assert_eq!(pack(&[5e6; MOST], FILES, 11.0, 52.0, false).len(), MOST);
    }
}
