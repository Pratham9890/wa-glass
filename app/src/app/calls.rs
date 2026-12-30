//! The calls that were.

use glass_kit::prelude::*;

use glass_kit::rust_glass::accessibility::Role;
use glass_kit::rust_glass::context::Cursor;

use super::form;
use super::people::INK;
use super::sheets::Page;
use super::{Pools, talk};
use crate::model::*;

/// Missed calls, everywhere.
pub const RED: Color = Color::rgb(1.0, 0.52, 0.48);

/// Which way it went, and what became of it.
fn what(c: &Call) -> (Icon, String) {
    let long = match c.long {
        n if n < 60 => format!("{} sec", n.max(1)),
        n if n < 3600 => format!("{} min", n.div_ceil(60)),
        n => format!("{} h {} min", n / 3600, n % 3600 / 60),
    };
    let video = if c.video { " video" } else { "" };
    match (c.ended, c.own) {
        (Ended::Talked, true) => (Icon::CallOut, format!("Outgoing{video}, {long}")),
        (Ended::Talked, false) => (Icon::CallIn, format!("Incoming{video}, {long}")),
        (Ended::Missed, false) => (Icon::CallMissed, format!("Missed{video}")),
        (Ended::Missed | Ended::Refused, true) => (Icon::CallOut, "No answer".into()),
        (Ended::Refused, false) => (Icon::Close, "Declined".into()),
        (Ended::Elsewhere, _) => (Icon::CallIn, "Answered on your phone".into()),
        (Ended::Failed, own) => (if own { Icon::CallOut } else { Icon::CallIn }, "Didn't connect".into()),
    }
}

fn missed(c: &Call) -> bool {
    c.ended == Ended::Missed && !c.own
}

/// "Today" within a line.
fn small(day: String) -> String {
    if day == "Today" || day == "Yesterday" { day.to_lowercase() } else { day }
}

/// "Today, 7:30"
fn when(c: &Call) -> String {
    let t = talk::moment(c.time);
    format!("{}, {}", Day::of_time(t).words(), talk::clock(t))
}

fn small_when(c: &Call) -> String {
    let t = talk::moment(c.time);
    format!("{}, {}", small(Day::of_time(t).words()), talk::clock(t))
}

impl Pools {
    /// The page with the calls is open, as a pool beside the people.
    pub fn calls_on(&self) -> bool {
        self.flow.side.is_none() && self.sheets.left.on() && self.sheets.left.first() == Some(&Page::Calls)
    }

    /// At how many drops the two buttons are out.
    pub fn calls_out(&self) -> usize {
        self.calls_at.len()
    }

    /// Where that pool is.
    pub(super) fn calls_pool(body: Rect) -> Rect {
        let w = (body.width() * 0.515).clamp(380.0, 720.0);
        Rect { min: vec2(body.max.x - 22.0 - w, body.min.y + 74.0), max: body.max - vec2(22.0, 118.0) }
    }

    /// The last call with somebody in words, and whether you missed it.
    pub(super) fn last_call(&self, k: usize) -> Option<(String, bool)> {
        let c = self.sheets.calls.iter().find(|c| c.who == self.chats[k].row.id)?;
        let (t, (_, long)) = (talk::moment(c.time), what(c));
        let time = long.split_once(", ").map_or("", |l| l.1);
        let says = match (c.ended, c.video, c.own) {
            (Ended::Talked, true, _) => format!("Video, {time}"),
            (Ended::Talked, _, true) => format!("You called, {time}"),
            (Ended::Talked, ..) => format!("Called you, {time}"),
            _ => long,
        };
        let day = Day::of_time(t);
        let day = if day == Day::today() { talk::clock(t) } else { small(day.words()) };
        Some((format!("{says}, {day}"), missed(c)))
    }

    /// The middles of the two buttons at a drop, and their size. `t` is how far
    /// they are out.
    fn beads_at(at: Vec2, s: f32, t: f32, left: bool) -> ([Vec2; 2], f32) {
        let size = (s * 0.35).clamp(40.0, 66.0);
        let (y, far) = (size * 0.5 + 8.0, s * 0.5 + size * 0.68);
        let x = (far * far - y * y).max(0.0).sqrt() * if left { -1.0 } else { 1.0 };
        ([-1.0, 1.0].map(|up| at + vec2(x, y * up) * lerp(0.45, 1.0, t)), size)
    }
    pub(super) fn beads(&self, k: usize) -> ([Vec2; 2], f32) {
        let (b, (t, left)) = (&self.flow.blobs[k], self.calls_at.get(&k).map_or((0.0, false), |b| (b.0.value, b.1)));
        Self::beads_at(b.head(), b.size(), t, left)
    }

    /// The people beside them make room for the two buttons.
    pub(super) fn calls_room(&mut self, body: Rect) {
        let Some(k) = self.calls_now.filter(|_| self.calls_on()) else { return };
        let (at, s) = self.flow.goal(k);
        let (beads, size) = Self::beads_at(at, s, 1.0, self.calls_at.get(&k).is_some_and(|b| b.1));
        let room = Rect { min: body.min + vec2(14.0, 14.0), max: vec2(Self::calls_pool(body).min.x - 14.0, body.max.y - 100.0) };
        self.flow.give_way(k, &beads, size, room);
    }

    /// Who is pointed at on this page can be called at once. `over` is the drop
    /// the mouse or the keyboard is at.
    pub(super) fn call_from_drop(&mut self, ctx: &mut Context, shell: &mut Shell, layer: usize, over: Option<usize>) {
        let on = self.calls_on() && self.drag.is_none();
        let now = self.calls_now.filter(|k| *k < self.chats.len());
        // On the way from the drop to a button it stays.
        let stays = now.filter(|&k| {
            let ((at, size), b) = (self.beads(k), &self.flow.blobs[k]);
            let near = ctx.input.pointer.is_some_and(|p| (p - b.head()).length() < b.size() * 0.5 + 4.0 || Rect { min: at[0].min(at[1]), max: at[0].max(at[1]) }.expand(size * 0.5 + 8.0).contains(p));
            near || (0..2).any(|n| ctx.shows_focus(Id::new(("bead", k, n))))
        });
        let me = self.me();
        let want = stays.or(over).filter(|&k| on && self.flow.blobs[k].size() > 24.0 && self.chats[k].row.id != me && is_chat(&self.chats[k].row.id));
        if want != now {
            self.calls_now = want;
            if let Some(k) = want {
                let (b, edge) = (&self.flow.blobs[k], Self::calls_pool(shell.body).min.x);
                let left = b.head().x + b.size() * 0.5 + 78.0 > edge && b.head().x - b.size() * 0.5 - 78.0 > shell.body.min.x;
                let bead = self.calls_at.entry(k).or_insert((Spring::new(0.0), left));
                if bead.0.value < 0.05 {
                    bead.1 = left;
                }
            }
            self.dirty = true;
            ctx.request_repaint();
        }
        let (dt, up, down) = (ctx.dt * shell.pace, ctx.tuning(Tuning::new(0.34, 0.74)), ctx.tuning(Tuning::new(0.18, 1.0)));
        let mut moving = false;
        self.calls_at.retain(|k, b| {
            let on = want == Some(*k);
            moving |= b.0.step(on as u8 as f32, if on { up } else { down }, dt);
            on || b.0.value > 0.01
        });
        if moving {
            ctx.request_repaint();
        }
        let all: Vec<(usize, f32)> = self.calls_at.iter().map(|(k, b)| (*k, b.0.value.clamp(0.0, 1.0))).collect();
        for (k, t) in all {
            let (at, size) = self.beads(k);
            let (name, who) = (self.chats[k].name.clone(), self.chats[k].row.id.clone());
            // On a bright drop they are dark, like its letter.
            let ink = if self.chats[k].group() { Color::WHITE } else { Color::WHITE.lerp(INK, self.lit[k]) };
            for (n, (icon, says)) in [(Icon::Phone, "Call"), (Icon::Video, "Video call")].into_iter().enumerate() {
                let mut ui = Ui::new(ctx, layer, Id::new("beads"), Rect::from_center_size(at[n], Vec2::splat(size)));
                (ui.opacity, ui.enabled) = (((t - 0.4) / 0.6).clamp(0.0, 1.0), want == Some(k));
                if ui.enabled && super::tap(&mut ui, Id::new(("bead", k, n)), at[n], size, icon, &format!("{says} {name}"), Color::TRANSPARENT, ink) {
                    self.call_out(ui.ctx, shell, &who, icon == Icon::Video);
                } else if !ui.enabled {
                    ui.painter().icon(at[n], 20.0, icon, ink);
                }
            }
        }
    }

    /// One call: who, which way it went, when, and a button to call again.
    fn call_row(&mut self, ui: &mut Ui, shell: &mut Shell, c: &Call) {
        let (icon, says) = what(c);
        let (red, wide) = (missed(c), ui.available_width() > 400.0);
        let id = Id::new(("call", &c.id));
        let r = ui.allocate(vec2(ui.available_width(), 52.0));
        let p = ui.interact(id, r, Sense::Click);
        ui.ctx.focusable(id);
        let name = self.title_of(&c.who);
        if let Some(n) = ui.access(id, Role::Button, r) {
            n.label(&name);
            n.value(format!("{says}, {}", when(c)));
        }
        if p.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        let over = ui.ctx.animate_bool(id.with("over"), p.hovered || ui.ctx.shows_focus(id), Tuning::SNAP);
        let (color, letter, image) = self.look_of(&c.who);
        let f = Rect::from_center_size(vec2(r.min.x + 20.0, r.center().y), Vec2::splat(40.0));
        let l = ui.layout_text(&letter, &TextStyle::new(15.0).weight(Weight::Semibold));
        let soft = if red { RED } else { Color::white(0.76) };
        let time = ui.layout_text(&when(c), &TextStyle::new(12.5));
        let x = f.max.x + 12.0;
        let right = r.max.x - 44.0 - if wide { time.size.x + 14.0 } else { 0.0 };
        let a = fit(ui, &name, &TextStyle::new(14.5).weight(Weight::Semibold), right - x);
        let says = if wide { says } else { format!("{says}, {}", small_when(c)) };
        let b = fit(ui, &says, &TextStyle::new(12.5), right - x - 20.0);
        let y = r.center().y;
        let mut q = ui.painter();
        q.fill(r.expand2(vec2(8.0, 0.0)), 14.0, Color::white(0.10 * over));
        q.fill(f, Corner::Capsule, color);
        match image {
            Some(i) => q.image(f, 20.0, i, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE),
            None => q.text_centered(f, &l, INK, 1.0),
        }
        q.text(vec2(x, y - 19.0), &a, if red { RED } else { Color::WHITE });
        q.icon(vec2(x + 7.0, y + 1.0 + b.size.y * 0.5), 15.0, icon, soft);
        q.text(vec2(x + 20.0, y + 1.0), &b, soft);
        if wide {
            q.text(vec2(r.max.x - 44.0 - time.size.x, y - time.size.y * 0.5), &time, soft);
        }
        let (icon, what) = if c.video { (Icon::Video, "Video call") } else { (Icon::Phone, "Call") };
        if super::tap(ui, id.with("again"), vec2(r.max.x - 16.0, y), 36.0, icon, &format!("{what} {name}"), Color::TRANSPARENT, Color::WHITE) {
            self.call_out(ui.ctx, shell, &c.who, c.video);
        } else if p.clicked {
            self.talk_to(ui.ctx, shell, &c.who);
        }
    }

    pub(super) fn calls_page(&mut self, ui: &mut Ui, shell: &mut Shell) {
        let all: Vec<Call> = self.sheets.calls.iter().filter(|c| self.chat_of(&c.who).is_none_or(|k| !self.secret(k))).cloned().collect();
        if shell.side() && form::row(ui, Id::new("new call"), form::Pic::Icon(Icon::Phone), "New call", "People or a call link", form::End::Go).clicked {
            self.sheets.go = Some(super::sheets::Go::To(Page::Dial));
        }
        let me = self.me();
        let friends: Vec<PersonId> = self
            .chats
            .iter()
            .filter(|c| c.row.favorite && is_chat(&c.row.id) && !c.gone && !c.row.locked && c.row.id != me)
            .map(|c| c.row.id.clone())
            .take(8)
            .collect();
        if !friends.is_empty() {
            form::head(ui, "Favorites");
            for id in &friends {
                let name = self.title_of(id);
                // Room at the right end for the two buttons.
                let r = self.face_row(ui, Id::new(("friend", id)), id, "", form::End::Word("                        "));
                if form::beside(ui, Id::new(("call friend", id)), r.rect, 1, Icon::Phone, &format!("Call {name}")) {
                    self.call_out(ui.ctx, shell, id, false);
                } else if form::beside(ui, Id::new(("video friend", id)), r.rect, 0, Icon::Video, &format!("Video call {name}")) {
                    self.call_out(ui.ctx, shell, id, true);
                } else if r.clicked {
                    self.talk_to(ui.ctx, shell, id);
                }
            }
        }
        if !friends.is_empty() && !all.is_empty() {
            form::head(ui, "Recent");
        }
        if all.is_empty() {
            form::words(ui, "No calls yet. Calls from your phone show up here too.");
        }
        for c in all.iter().take(120) {
            self.call_row(ui, shell, c);
        }
    }

    pub(super) fn call_came(&mut self, c: Call) {
        self.sheets.calls.retain(|o| o.id != c.id);
        let at = self.sheets.calls.iter().position(|o| o.time < c.time).unwrap_or(self.sheets.calls.len());
        self.sheets.calls.insert(at, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_in_words() {
        let c = Call { time: talk::now() - 60_000, long: 61, ended: Ended::Talked, own: true, ..Default::default() };
        assert_eq!(what(&c), (Icon::CallOut, "Outgoing, 2 min".into()));
        assert_eq!(what(&Call { own: false, video: true, long: 4_800, ..c.clone() }), (Icon::CallIn, "Incoming video, 1 h 20 min".into()));
        let lost = Call { own: false, ended: Ended::Missed, ..c.clone() };
        assert!(missed(&lost) && what(&lost).1 == "Missed");
        // Nobody took yours: that is not one you missed.
        assert!(!missed(&Call { ended: Ended::Missed, ..c.clone() }));
        assert_eq!(what(&Call { own: false, ended: Ended::Refused, ..c }).1, "Declined");
    }
}
