//! Looking at what people posted: one after the other, on a sheet of its own.

use glass_kit::film::Film;
use glass_kit::prelude::*;

use super::panel::Panel;
use super::people::{self, INK, MILK};
use super::{Pools, form, talk, tap, updates};
use crate::model::*;

/// A photo or words are shown for so many seconds.
const SHOWN: f32 = 6.0;

#[derive(Default)]
pub struct Look {
    pub panel: Panel,
    /// Whose posts, the first one first.
    row: Vec<PersonId>,
    at: usize,
    /// The post that is shown.
    id: String,
    /// How far it is, from 0 to 1.
    part: f32,
    rests: bool,
    film: Option<Film>,
    image: Option<(ImageId, (u32, u32))>,
    pub text: String,
    /// The answer is being written, or should be next.
    writes: bool,
    pub focus: bool,
    /// Who looked at yours, and whether the list is open.
    pub seen: Vec<PersonId>,
    list: bool,
    /// The next one comes in from this side.
    way: Spring,
}

/// One part for each post: those before are full, the one that is shown fills
/// while its time runs.
pub fn parts(p: &mut Painter, at: Vec2, width: f32, count: usize, n: usize, part: f32) {
    const TALL: f32 = 3.5;
    let count = count.max(1);
    let gap = (width / count as f32 * 0.3).min(5.0);
    let w = (width - gap * (count - 1) as f32) / count as f32;
    for i in 0..count {
        let r = Rect::from_min_size(at + vec2((w + gap) * i as f32, 0.0), vec2(w, TALL));
        let part = if i < n { 1.0 } else if i == n { part.clamp(0.0, 1.0) } else { 0.0 };
        p.fill(r, TALL * 0.5, Color::white(0.32));
        if part > 0.0 {
            p.fill(Rect::from_min_size(r.min, vec2((w * part).max(TALL.min(w)), TALL)), TALL * 0.5, MILK);
        }
    }
}

/// How long ago it was posted, and what is left of a video.
pub fn when(m: &Message, left: Option<String>) -> String {
    let ago = updates::ago(m.time);
    match left {
        Some(left) => format!("{ago} · {left}"),
        None => ago,
    }
}

impl Look {
    fn stop(&mut self) -> Option<ImageId> {
        self.film = None;
        self.image.take().map(|i| i.0)
    }
    /// The post that plays, how far it is, and how far the next one still has to come.
    pub fn shown(&self) -> &str {
        &self.id
    }
    pub fn so_far(&self) -> f32 {
        self.part.clamp(0.0, 1.0)
    }
    /// What is left of a video, such as 0:12.
    pub fn left(&self) -> Option<String> {
        let f = self.film.as_ref()?;
        let s = (f.long() - f.at()).max(0.0).ceil() as u32;
        (f.long() > 0.0).then(|| format!("{}:{:02}", s / 60, s % 60))
    }
    pub fn comes(&self) -> f32 {
        self.way.value.clamp(0.0, 1.0)
    }
    pub fn hold(&mut self, on: bool) {
        self.rests = on;
    }
    pub fn film_now(&self) -> Option<(ImageId, f32)> {
        self.image.map(|(i, s)| (i, s.0 as f32 / s.1.max(1) as f32))
    }
    pub fn writing(&self) -> bool {
        self.writes
    }
    /// The list of who looked is open.
    pub fn listed(&self) -> bool {
        self.list
    }
    /// Closes it. Returns whether it was open.
    pub fn unlist(&mut self) -> bool {
        std::mem::take(&mut self.list)
    }
}

impl Pools {
    pub(super) fn look(&mut self, ctx: &mut Context, row: Vec<PersonId>, home: Rect) {
        self.voice.stop();
        let l = &mut self.look;
        (l.row, l.at) = (row, 0);
        l.id.clear();
        l.text.clear();
        l.panel.open(home);
        self.look_start(ctx, None);
    }

    /// The posts of the one that is looked at: their places, and where it is.
    fn look_row(&self) -> Option<(usize, Vec<usize>, usize)> {
        let k = self.chat_of(STATUS)?;
        let who = self.look.row.get(self.look.at)?;
        let p = self.posters().into_iter().find(|p| p.who == *who)?;
        let n = p.posts.iter().position(|i| self.chats[k].messages[*i].id == self.look.id);
        Some((k, p.posts.clone(), n.unwrap_or(p.new.unwrap_or(0))))
    }

    /// Shows this post of the one that is looked at, or the first new one.
    fn look_start(&mut self, ctx: &mut Context, n: Option<usize>) {
        self.look.id.clear();
        let Some((k, posts, first)) = self.look_row() else {
            self.look.panel.close();
            return;
        };
        let i = posts[n.unwrap_or(first).min(posts.len() - 1)];
        let m = self.chats[k].messages[i].m.clone();
        let old = self.look.stop();
        self.trash.extend(old);
        let l = &mut self.look;
        l.id = m.id.clone();
        (l.part, l.rests, l.writes, l.list) = (0.0, false, false, false);
        l.seen.clear();
        l.way = Spring::new(1.0);
        if m.own {
            self.ask(Ask::Viewers(m.id));
        } else if !m.heard {
            self.chats[k].messages[i].m.heard = true;
            self.ask(Ask::Looked { id: m.id });
        }
        ctx.request_repaint();
    }

    /// One further, or one back. After the last one it closes.
    fn look_on(&mut self, ctx: &mut Context, by: i32) {
        let Some((_, posts, n)) = self.look_row() else { return self.look.panel.close() };
        let to = n as i32 + by;
        if to >= 0 && (to as usize) < posts.len() {
            return self.look_start(ctx, Some(to as usize));
        }
        let at = self.look.at as i32 + by;
        if at < 0 {
            self.look_start(ctx, Some(0));
        } else if at as usize >= self.look.row.len() {
            self.look.panel.close();
        } else {
            self.look.at = at as usize;
            self.look_start(ctx, None);
        }
    }

    /// These posts play now.
    pub(super) fn look_at_whom(&self, who: &str) -> bool {
        self.look.row.first().is_some_and(|w| w == who) && self.look.row.len() == 1 && !self.look.panel.on
    }
    pub(super) fn look_whom(&mut self, ctx: &mut Context, who: &str, n: Option<usize>) {
        self.voice.stop();
        (self.look.row, self.look.at) = (vec![who.into()], 0);
        self.look.text.clear();
        self.look_start(ctx, n);
    }
    /// Nothing plays any more.
    pub(super) fn look_ends(&mut self) {
        if !self.look.panel.on && !self.look.row.is_empty() {
            self.look.row.clear();
            self.look.id.clear();
            self.look.unlist();
        }
        let old = self.look.stop();
        self.trash.extend(old);
    }
    /// Whether the same person posted something after this.
    pub(super) fn look_next(&self) -> bool {
        self.look_row().is_some_and(|(_, posts, n)| n + 1 < posts.len())
    }
    /// To another post of the same person. Returns whether there is one.
    pub(super) fn look_within(&mut self, ctx: &mut Context, by: i32) -> bool {
        let Some((_, posts, n)) = self.look_row() else { return false };
        let to = n as i32 + by;
        if to as usize >= posts.len() && by > 0 {
            return false;
        }
        self.look_start(ctx, Some(to.max(0) as usize));
        true
    }

    /// Time goes on for what is shown. Returns whether it is over.
    pub(super) fn look_play(&mut self, ctx: &mut Context, shell: &mut Shell, on: bool) -> bool {
        let there = self.look_row().and_then(|(k, _, _)| Some((k, self.chats[k].find(&self.look.id)?)));
        let Some((k, i)) = there else { return true };
        let m = self.chats[k].messages[i].m.clone();
        self.look_at(&m, true, ctx.time);
        let film = m.kind == Kind::Video;
        let file = m.media.as_ref().and_then(|p| p.file.clone());
        if film && file.is_none() {
            self.fetch(&m);
        }
        if let Some(f) = file.filter(|_| film && self.look.film.is_none() && on) {
            self.look.film = Some(Film::open(&f, 1100, &self.voice.speaker, !shell.testing, false));
        }

        // Time goes on, unless you hold it, write, or read who was here.
        let l = &mut self.look;
        let waits = l.rests || l.writes || l.list || !on;
        let ready = !(film || m.kind == Kind::Photo) || self.pictures.contains_key(&m.id) || l.image.is_some();
        if let Some(f) = &mut l.film {
            match (waits, f.on()) {
                (true, true) => f.pause(),
                (false, false) if !f.over() => f.go_on(),
                _ => {}
            }
            if let Some(p) = f.picture() {
                super::clips::put(ctx, &mut l.image, p);
            }
            l.part = (f.at() / f.long().max(0.1)).clamp(0.0, 1.0);
            if f.over() || f.problem().is_some() {
                l.part = 1.0;
            }
        } else if ready && !waits && !film {
            l.part += ctx.dt * shell.pace / SHOWN;
        }
        if !waits {
            ctx.request_repaint();
        }
        if l.way.step(0.0, ctx.tuning(Tuning::new(0.3, 1.0)), ctx.dt * shell.pace) {
            ctx.request_repaint();
        }
        l.part >= 1.0 && !waits
    }

    pub(super) fn look_page(&mut self, ctx: &mut Context, shell: &mut Shell) {
        if !self.look.panel.there() {
            // On the page with the status it plays in a pool.
            if self.board.on {
                return;
            }
            if let Some(i) = self.look.stop() {
                self.trash.push(i);
            }
            return;
        }
        // The one that was shown may be gone by now.
        let there = self.look_row().filter(|(k, _, _)| self.chats[*k].find(&self.look.id).is_some());
        let Some((k, posts, n)) = there else {
            if self.look.panel.on {
                self.look_on(ctx, 1);
            }
            return;
        };
        let i = posts[n];
        let m = self.chats[k].messages[i].m.clone();
        if self.look_play(ctx, shell, self.look.panel.on) {
            return self.look_on(ctx, 1);
        }

        let room = shell.room(ctx).shrink(18.0);
        let h = room.height().min(700.0);
        let size = vec2((h * 0.64).min(room.width()), h);
        // Beside the updates, if there is room.
        let mut target = Rect::from_center_size(room.center(), size);
        let free = room.min.x + self.flow.left;
        if self.flow.left > 0.0 && target.min.x < free && free + size.x <= room.max.x {
            target = target.translate(vec2(free - target.min.x, 0.0));
        }
        let mut panel = std::mem::take(&mut self.look.panel);
        let mut step = 0;
        let mut does = "";
        panel.show(ctx, shell, "status", target, false, |ui, shell| (step, does) = self.look_draw(ui, shell, &m, posts.len(), n));
        self.look.panel = panel;
        if step != 0 {
            self.look_on(ctx, step);
        }
        match does {
            "close" => self.look.panel.close(),
            "hush" => {
                self.hush(shell, &m.sender);
                self.look.panel.close();
            }
            "delete" => {
                self.delete(ctx, shell, k, &m.id, true);
                self.look_on(ctx, 1);
            }
            "send" => self.look_answer(ctx, shell, &m),
            _ => {}
        }
    }

    /// Returns by how many to go on, and what else was clicked.
    fn look_draw(&mut self, ui: &mut Ui, shell: &mut Shell, m: &Message, count: usize, n: usize) -> (i32, &'static str) {
        let (mut step, mut does) = (0, "");
        let area = ui.max_rect.expand(6.0);
        parts(&mut ui.painter(), area.min, area.width(), count, n, self.look.so_far());
        let head = Rect { min: area.min + vec2(0.0, 14.0), max: vec2(area.max.x, area.min.y + 54.0) };
        let (color, letter, image) = self.look_of(&m.sender);
        let name = if m.own { "You".to_string() } else { self.title_of(&m.sender) };
        let face = Rect::from_center_size(vec2(head.min.x + 18.0, head.center().y), Vec2::splat(36.0));
        let l = ui.layout_text(&letter, &TextStyle::new(15.0).weight(Weight::Semibold));
        let a = fit(ui, &name, &TextStyle::new(15.0).weight(Weight::Semibold), head.width() - 150.0);
        let b = ui.layout_text(&when(m, self.look.left()), &TextStyle::new(12.5));
        let mut p = ui.painter();
        p.fill(face, Corner::Capsule, color);
        match image {
            Some(i) => p.image(face, 18.0, i, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE),
            None => p.text_centered(face, &l, INK, 1.0),
        }
        p.text(vec2(face.max.x + 10.0, head.center().y - 18.0), &a, Color::WHITE);
        p.text(vec2(face.max.x + 10.0, head.center().y + 1.0), &b, Color::white(0.74));
        let clear = Color::TRANSPARENT;
        let mut x = head.max.x - 16.0;
        if tap(ui, Id::new("look close"), vec2(x, head.center().y), 34.0, Icon::Close, "Close", clear, Color::WHITE) {
            does = "close";
        }
        x -= 36.0;
        if m.own {
            if tap(ui, Id::new("look delete"), vec2(x, head.center().y), 34.0, Icon::Trash, "Delete this post", clear, Color::WHITE) {
                does = "delete";
            }
        } else {
            let off = self.sheets.hushed.contains(&m.sender);
            let what = if off { format!("Unmute {name}'s status") } else { format!("Mute {name}'s status") };
            if tap(ui, Id::new("look hush"), vec2(x, head.center().y), 34.0, if off { Icon::Bell } else { Icon::BellOff }, &what, clear, Color::WHITE) {
                does = "hush";
            }
        }

        let foot = Rect { min: vec2(area.min.x, area.max.y - 46.0), max: area.max };
        let body = Rect { min: vec2(area.min.x, head.max.y + 12.0), max: vec2(area.max.x, foot.min.y - 12.0) };
        let words = Some(m.text.trim()).filter(|t| !t.is_empty() && !matches!(m.kind, Kind::Text)).map(|t| ui.layout_text(t, &TextStyle::new(14.5).wrap(body.width() - 12.0)));
        let low = words.as_ref().map_or(0.0, |l| l.size.y.min(120.0) + 12.0);
        let view = Rect { min: body.min, max: vec2(body.max.x, body.max.y - low) };
        let come = self.look.way.value.clamp(0.0, 1.0);
        let seen = 1.0 - come;
        // Hold it to stop, a click on the left goes back.
        let id = Id::new("look view");
        let hit = ui.interact(id, view, Sense::Click);
        if let Some(n) = ui.access(id, Role::Button, view) {
            n.label(format!("The next post, after: {}", m.brief()));
        }
        self.look.rests = hit.held;
        if hit.clicked && !self.look.list {
            let left = hit.pointer.is_some_and(|p| p.x < view.min.x + view.width() * 0.3);
            step = if left { -1 } else { 1 };
        }
        let r = view.translate(vec2(18.0 * come, 0.0));
        ui.opacity *= seen;
        if m.kind == Kind::Text {
            let color = if let More::Paint { color } = m.more { color } else { PAINTS[0] };
            updates::paint_card(ui, r, 22.0, Color::hex(color & 0xff_ffff), &m.text, 1.0, 32.0);
        } else {
            let film = self.look.image.map(|(i, s)| (i, s.0 as f32 / s.1.max(1) as f32));
            let shape = self.shape(m);
            match film.or(self.pictures.get(&m.id).map(|i| (*i, shape))) {
                Some((i, shape)) => {
                    let at = contain(shape, r);
                    ui.painter().image(at, 18.0, i, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
                }
                None => {
                    let what = match m.kind {
                        Kind::Photo | Kind::Video if self.media.lost(&m.id) => "No longer available".into(),
                        Kind::Photo | Kind::Video => "Loading".into(),
                        _ => format!("{}. View it on your phone.", m.brief()),
                    };
                    let l = ui.layout_text(&what, &TextStyle::new(14.0).wrap(r.width() - 60.0).align(TextAlign::Center));
                    ui.painter().fill(r, 22.0, Color::white(0.06));
                    ui.painter().text_centered(r, &l, Color::white(0.8), 1.0);
                }
            }
        }
        if let Some(l) = &words {
            let clip = ui.clip;
            ui.clip = clip.intersect(Rect { min: vec2(body.min.x, view.max.y), max: body.max });
            ui.painter().text(vec2(body.min.x + 6.0, view.max.y + 12.0), l, Color::WHITE);
            ui.clip = clip;
        }
        ui.opacity /= seen.max(0.001);

        if m.own {
            self.look_seen(ui, foot);
            self.look_list(ui, view);
            return (step, does);
        }
        if self.look_field(ui, foot, &name) {
            does = "send";
        }
        if !self.look.writes {
            if shell.key(ui.ctx, Key::Right) {
                step = 1;
            } else if shell.key(ui.ctx, Key::Left) {
                step = -1;
            }
        }
        (step, does)
    }

    /// Below what plays on the page with the status: a field for an answer, or
    /// how many looked at yours.
    pub(super) fn look_reply(&mut self, ui: &mut Ui, shell: &mut Shell, r: Rect, on: bool) {
        let Some((k, posts, n)) = self.look_row() else { return };
        let m = self.chats[k].messages[posts[n]].m.clone();
        ui.enabled = on;
        if m.own {
            self.look.writes = false;
            return self.look_seen(ui, r);
        }
        let name = self.title_of(&m.sender);
        if self.look_field(ui, r, &name) && on {
            self.look_answer(ui.ctx, shell, &m);
        }
        if self.look.text.trim().is_empty() && tap(ui, Id::new("look emoji"), vec2(r.max.x - 23.0, r.center().y), 36.0, Icon::Smile, "Emoji", Color::TRANSPARENT, Color::WHITE) && on {
            self.emoji.open(super::emoji::STATUS, Rect::from_center_size(vec2(r.max.x - 23.0, r.center().y), Vec2::splat(36.0)), r.min.y);
        }
    }

    /// How many looked at yours. A click opens the list.
    fn look_seen(&mut self, ui: &mut Ui, foot: Rect) {
        let count = self.look.seen.len();
        let says = match count {
            0 => "No views yet".to_string(),
            1 => "Seen by 1 person".into(),
            n => format!("Seen by {n} people"),
        };
        let id = Id::new("look seen");
        let r = ui.interact(id, foot, Sense::Click);
        if let Some(n) = ui.access(id, Role::Button, foot) {
            n.label(&says);
        }
        if r.hovered && count > 0 {
            ui.ctx.cursor = Cursor::Pointer;
        }
        if r.clicked && count > 0 {
            self.look.list = !self.look.list;
        }
        let l = ui.layout_text(&says, &TextStyle::new(14.0).weight(Weight::Medium));
        let mut p = ui.painter();
        if self.look.panel.on {
            p.fill(foot, 23.0, Color::white(0.12));
        }
        p.icon(vec2(foot.min.x + 24.0, foot.center().y), 19.0, Icon::Eye, Color::WHITE);
        p.text(vec2(foot.min.x + 46.0, foot.center().y - l.size.y * 0.5), &l, Color::WHITE);
    }

    /// Who looked at yours, over the picture in `view`.
    pub(super) fn look_list(&mut self, ui: &mut Ui, view: Rect) {
        // The list rises from the lower edge of the picture.
        let up = ui.ctx.animate_bool(Id::new("seen by"), self.look.list, if self.look.list { Tuning::new(0.3, 1.0) } else { Tuning::new(0.2, 1.0) }).clamp(0.0, 1.0);
        if up > 0.02 {
            let all = self.look.seen.clone();
            let at = view.translate(vec2(0.0, 24.0 * (1.0 - up)));
            let clip = ui.clip;
            let whole = ui.opacity;
            ui.clip = clip.intersect(view);
            ui.opacity *= up;
            ui.painter().fill(at, 22.0, super::water::DARK.alpha(0.92));
            ui.in_rect("look list", at.shrink(18.0), |ui| {
                ScrollArea::new().id("look seen by").height(view.height() - 36.0).show(ui, |ui| {
                    for w in &all {
                        self.face_row(ui, Id::new(("seen by", w)), w, "", form::End::No);
                    }
                });
            });
            ui.opacity = whole;
            ui.clip = clip;
        }
    }

    /// An answer goes into the chat with them. Returns whether to send it.
    fn look_field(&mut self, ui: &mut Ui, foot: Rect, name: &str) -> bool {
        if self.look.panel.on {
            ui.painter().fill(foot, 23.0, Color::white(0.13));
        }
        let inner = Rect { min: foot.min + vec2(18.0, 4.0), max: foot.max - vec2(54.0, 4.0) };
        // The field lets go of the keyboard at Enter, so look before it does.
        let (held, enter) = (ui.ctx.focused(), ui.ctx.input.key(Key::Enter));
        let e = ui.in_rect("look answer", inner, |ui| ui.add(TextEdit::new(&mut self.look.text).hint(&format!("Reply to {name}")).bare().width(inner.width())));
        self.look.writes = e.focused;
        let enter = enter && held == Some(e.id);
        let typed = self.look.panel.on || !self.look.text.trim().is_empty();
        if std::mem::take(&mut self.look.focus) {
            ui.ctx.set_focus(Some(e.id));
            ui.ctx.request_repaint();
        }
        (typed && tap(ui, Id::new("look send"), vec2(foot.max.x - 23.0, foot.center().y), 36.0, Icon::Send, "Send reply", MILK, INK) || enter) && !self.look.text.trim().is_empty()
    }

    fn look_answer(&mut self, ctx: &mut Context, shell: &mut Shell, m: &Message) {
        let text = std::mem::take(&mut self.look.text).trim().to_string();
        let k = self.chat_or_new(&m.sender);
        let out = Message { text, quote: Some(people::quote(m)), ..self.mine(k) };
        self.ask(Ask::Send { message: out.clone(), answers: Some((STATUS.into(), m.id.clone())) });
        self.came(ctx, out);
        self.look.writes = false;
        ctx.set_focus(None);
        shell.say(format!("Reply sent to {}", talk::name_of(&m.sender, &self.people)));
    }
}
