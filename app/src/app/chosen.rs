//! Several messages at once: they are ticked in the chat, and the writing
//! field turns into what can be done with all of them. Also the page that says
//! who has one of your messages.

use glass_kit::prelude::*;

use super::people::{INK, MILK};
use super::sheets::Page;
use super::{Pools, form, tap, talk};
use crate::model::{Ask, Kind, Message, PersonId, Reader, Status, is_channel};

/// WhatsApp takes no more at once.
const MOST: usize = 100;

#[derive(Default)]
pub struct Choice {
    /// The chat they are in.
    chat: Option<PersonId>,
    pub ids: Vec<String>,
    /// It asks for whom they are deleted.
    asks: bool,
}

impl Choice {
    pub fn on(&self) -> bool {
        self.chat.is_some()
    }
    pub fn is_in(&self, chat: &str) -> bool {
        self.chat.as_deref() == Some(chat)
    }
    pub fn has(&self, id: &str) -> bool {
        self.ids.iter().any(|i| i == id)
    }
}

/// Whether a copy of this can go to another chat.
pub fn can_pass(m: &Message) -> bool {
    let there = !m.own || m.media.is_none() || !matches!(m.status, Status::Waiting | Status::Failed);
    !matches!(m.kind, Kind::Once | Kind::Deleted | Kind::Note) && m.due == 0 && there
}

/// Whether it can be ticked at all.
pub fn can_choose(m: &Message) -> bool {
    !matches!(m.kind, Kind::Deleted | Kind::Note) && m.due == 0
}

/// "Seen today at 9:41", or nothing when nobody knows when.
fn when(time: i64) -> String {
    if time == 0 {
        return String::new();
    }
    let t = talk::moment(time);
    format!("{}, {}", Day::of_time(t).words(), talk::clock(t))
}

impl Pools {
    /// Ticks this message, or takes the tick off it. The first one turns the
    /// writing field into the bar.
    pub(super) fn choose(&mut self, shell: &mut Shell, k: usize, id: &str) {
        let chat = self.chats[k].row.id.clone();
        if !self.choice.is_in(&chat) {
            if self.voice.rec.is_some() {
                return shell.say("Finish the voice message first");
            }
            self.choice = Choice { chat: Some(chat), ..Default::default() };
            self.quote_off(k);
        }
        self.choice.asks = false;
        if let Some(n) = self.choice.ids.iter().position(|i| i == id) {
            self.choice.ids.remove(n);
            self.teller.sounds.play(crate::app::sounds::Cue::Deselect);
            if self.choice.ids.is_empty() {
                self.choice_off(k);
            }
        } else if self.choice.ids.len() >= MOST {
            shell.say(format!("You can choose up to {MOST} at once"));
        } else {
            self.choice.ids.push(id.into());
            self.teller.sounds.play(crate::app::sounds::Cue::Select);
        }
    }

    pub(super) fn choice_off(&mut self, k: usize) {
        self.choice = Choice::default();
        self.write = Some(k);
    }

    /// The ticked ones as they are in the chat, the oldest first.
    fn chosen(&self, k: usize) -> Vec<Message> {
        self.chats[k].messages.iter().filter(|m| self.choice.has(&m.id)).map(|m| m.m.clone()).collect()
    }

    /// Lies over a message while some are ticked. Returns whether it was
    /// clicked.
    pub(super) fn tick(&self, ui: &mut Ui, m: &Message, r: Rect, list: Rect) -> bool {
        let id = Id::new(("tick", &m.id));
        let whole = Rect { min: vec2(list.min.x + 6.0, r.min.y - 4.0), max: vec2(list.max.x - 6.0, r.max.y + 4.0) };
        let hit = whole.intersect(ui.clip);
        if !hit.is_positive() {
            return false;
        }
        let on = self.choice.has(&m.id);
        let p = ui.interact(id, hit, Sense::Click);
        ui.ctx.focusable(id);
        if let Some(n) = ui.access(id, Role::Button, whole) {
            n.label(format!("Choose {}", m.brief()));
            n.toggled(on);
        }
        if p.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        let t = ui.ctx.animate_bool(id.with("on"), on, Tuning::SNAP).clamp(0.0, 1.1);
        let over = ui.ctx.animate_bool(id.with("over"), p.hovered || ui.ctx.shows_focus(id), Tuning::SNAP);
        // At the side where the message is not.
        let at = vec2(if m.own { list.min.x + 24.0 } else { list.max.x - 24.0 }, r.center().y);
        let c = Rect::from_center_size(at, Vec2::splat(24.0));
        let mut q = ui.painter();
        q.fill(whole, 16.0, Color::white(0.10 * t.min(1.0) + 0.05 * over));
        q.fill(c, Corner::Capsule, Color::black(0.35));
        q.stroke(c, Corner::Capsule, 1.8, Color::white(0.75));
        q.fill(c.scale_from_center(t, t), Corner::Capsule, MILK.fade(t.min(1.0)));
        q.icon(at, 15.0 * t, Icon::Check, INK.fade(t.min(1.0)));
        p.clicked
    }

    /// Stands where the writing field was.
    pub(super) fn choice_bar(&mut self, ui: &mut Ui, shell: &mut Shell, r: Rect, k: usize, t: f32) {
        let r = Rect { min: vec2(r.min.x, r.max.y - 46.0), max: r.max };
        ui.painter().fill(r, 23.0, Color::white(0.17));
        // Its words and buttons rise into it.
        ui.opacity *= smoothstep(0.0, 0.8, t);
        let y = r.center().y + 10.0 * (1.0 - t);
        let (clear, white) = (Color::TRANSPARENT, Color::WHITE);
        let all = self.chosen(k);
        let n = all.len();
        if tap(ui, Id::new("choice off"), vec2(r.min.x + 23.0, y), 36.0, Icon::Close, "Cancel selection", clear, white) {
            self.choice_off(k);
            ui.ctx.request_repaint();
            return;
        }
        if self.choice.asks {
            return self.choice_asks(ui, shell, r, k, &all);
        }
        let words = all.iter().any(|m| !m.text.is_empty());
        let stars = all.iter().any(|m| !m.starred);
        let channel = is_channel(&self.chats[k].row.id);
        let mut can = vec![(Icon::Pass, "Forward selected", all.iter().any(can_pass))];
        can.push((Icon::Copy, "Copy selected", words));
        if !channel {
            can.push((Icon::Star, if stars { "Star selected" } else { "Unstar selected" }, true));
            can.push((Icon::Trash, "Delete selected", true));
        }
        let mut x = r.max.x - 23.0;
        let mut act = "";
        for (icon, name, on) in can.into_iter().rev() {
            if tap(ui, Id::new(("choice", name)), vec2(x, y), 36.0, icon, name, clear, Color::white(if on { 1.0 } else { 0.35 })) && on {
                act = name;
            }
            x -= 40.0;
        }
        let l = fit(ui, &format!("{n} chosen"), &TextStyle::new(14.0).weight(Weight::Semibold), x - r.min.x - 40.0);
        ui.painter().text(vec2(r.min.x + 46.0, y - l.size.y * 0.5), &l, white);
        if let Some(a) = ui.access(Id::new("choice count"), Role::Label, r) {
            a.label(format!("{n} chosen"));
        }
        match act {
            "Forward selected" => {
                let good: Vec<Message> = all.iter().filter(|m| can_pass(m)).cloned().collect();
                if good.len() < n {
                    shell.say(if n - good.len() == 1 { "One of them can't be forwarded".to_string() } else { format!("{} of them can't be forwarded", n - good.len()) });
                }
                self.pick_open(Rect::from_center_size(vec2(r.max.x - 23.0, y), Vec2::splat(40.0)), good);
            }
            "Copy selected" => {
                ui.ctx.copy_text(self.as_words(&all));
                shell.say("Copied");
                self.choice_off(k);
            }
            "Star selected" | "Unstar selected" => {
                for m in all.iter().filter(|m| m.starred != stars) {
                    self.star(k, m);
                }
                shell.say(if stars { "Starred" } else { "Unstarred" });
                self.choice_off(k);
            }
            "Delete selected" => self.choice.asks = true,
            _ => return,
        }
        ui.ctx.request_repaint();
    }

    /// Only for you, or for everybody.
    fn choice_asks(&mut self, ui: &mut Ui, shell: &mut Shell, r: Rect, k: usize, all: &[Message]) {
        let everyone = !all.is_empty() && all.iter().all(|m| self.can_delete(m));
        let mut x = r.max.x - 6.0;
        let mut act = None;
        for (name, for_all) in [("Delete for everyone", true), ("Delete for me", false)] {
            if for_all && !everyone {
                continue;
            }
            let id = Id::new(("choice delete", for_all));
            let l = ui.layout_text(name, &TextStyle::new(13.0).weight(Weight::Semibold));
            let b = Rect { min: vec2(x - l.size.x - 24.0, r.min.y + 6.0), max: vec2(x, r.max.y - 6.0) };
            let p = ui.interact(id, b, Sense::Click);
            ui.ctx.focusable(id);
            if let Some(a) = ui.access(id, Role::Button, b) {
                a.label(name);
            }
            if p.hovered {
                ui.ctx.cursor = Cursor::Pointer;
            }
            let over = ui.ctx.animate_bool(id.with("over"), p.hovered || ui.ctx.shows_focus(id), Tuning::SNAP);
            let mut q = ui.painter();
            q.fill(b, Corner::Capsule, Color::hex(0xff8f80).alpha(0.26 + 0.14 * over));
            q.text_centered(b, &l, Color::hex(0xffd2cb), 1.0);
            if p.clicked {
                act = Some(for_all);
            }
            x = b.min.x - 6.0;
        }
        if let Some(for_all) = act {
            let ids = self.choice.ids.clone();
            self.choice_off(k);
            self.delete_all(ui.ctx, shell, k, &ids, for_all);
        }
    }

    /// What was said, with names when several people did.
    fn as_words(&self, all: &[Message]) -> String {
        let one = all.iter().all(|m| m.sender == all[0].sender);
        let said = all.iter().filter(|m| !m.text.is_empty());
        said.map(|m| if one { m.text.clone() } else { format!("{}: {}", self.name_of(&m.sender), m.text) }).collect::<Vec<_>>().join("\n")
    }

    /// Copies of the messages that wait go to these chats.
    pub(super) fn pass_on(&mut self, ctx: &mut Context, shell: &mut Shell, to: Vec<PersonId>) {
        let all = std::mem::take(&mut self.pass);
        let Some(from) = all.first().map(|m| m.chat.clone()) else { return };
        if let Some(k) = self.chat_of(&from).filter(|_| self.choice.is_in(&from)) {
            self.choice_off(k);
        }
        let ks: Vec<usize> = to.iter().map(|id| self.chat_or_new(id)).collect();
        if self.made_up {
            for k in &ks {
                for m in &all {
                    let m = Message { id: crate::link::new_id(), chat: self.chats[*k].row.id.clone(), sender: self.me(), own: true, forwarded: true, edited: false, starred: false, quote: None, reactions: Vec::new(), time: talk::now(), status: Status::Sent, ..m.clone() };
                    self.came(ctx, m);
                }
            }
        } else {
            self.ask(Ask::Forward { from, ids: all.iter().map(|m| m.id.clone()).collect(), to });
        }
        match ks[..] {
            [k] => {
                self.open(ctx, shell, k);
                self.write = Some(k);
            }
            _ => shell.say(format!("Forwarded to {} chats", ks.len())),
        }
        ctx.request_repaint();
    }

    // ----- who has it -----

    /// Whether that is known about this message.
    pub(super) fn has_readers(&self, m: &Message) -> bool {
        m.own && m.due == 0 && m.kind != Kind::Deleted && !is_channel(&m.chat) && !matches!(m.status, Status::Waiting | Status::Failed)
    }

    pub(super) fn readers_page(&mut self, ui: &mut Ui, chat: &str, id: &str) {
        let Some(k) = self.chat_of(chat) else { return };
        let Some(m) = self.chats[k].find(id).map(|i| self.chats[k].messages[i].m.clone()) else {
            return form::words(ui, "This message no longer exists.");
        };
        let l = fit(ui, &m.brief(), &TextStyle::new(14.0), ui.available_width() - 24.0);
        let b = ui.allocate(vec2(ui.available_width(), 38.0));
        let mut p = ui.painter();
        p.fill(b, 14.0, Color::white(0.10));
        p.text(vec2(b.min.x + 12.0, b.center().y - l.size.y * 0.5), &l, Color::WHITE);
        form::words(ui, &format!("Sent {}", when(m.time)));
        let list: Vec<Reader> = self.sheets.readers.iter().filter(|r| r.0 == id).flat_map(|r| r.1.clone()).collect();
        if !self.group[k] {
            let r = list.first().cloned().unwrap_or_default();
            let read = r.read || m.status == Status::Read;
            let word = |time: i64, on: bool| if time > 0 { when(time) } else if on { "Yes, time unknown".to_string() } else { "Not yet".into() };
            form::row(ui, Id::new("it was seen"), form::Pic::Icon(Icon::Eye), "Seen", &word(r.seen, read), form::End::No);
            form::row(ui, Id::new("it arrived"), form::Pic::Icon(Icon::Check), "Delivered", &word(r.got, read || m.status == Status::Delivered), form::End::No);
            return;
        }
        let (seen, got): (Vec<_>, Vec<_>) = list.into_iter().partition(|r| r.read);
        let me = self.me();
        let not: Vec<PersonId> = self.chats[k].members.iter().filter(|p| **p != me && !seen.iter().chain(&got).any(|r| r.who == **p)).cloned().collect();
        if seen.is_empty() && got.is_empty() {
            form::words(ui, "Not delivered yet, or it was sent before you linked this PC.");
        }
        for (name, some) in [("Seen", &seen), ("Delivered", &got)] {
            if !some.is_empty() {
                form::head(ui, &format!("{name} by {}", some.len()));
            }
            for r in some {
                self.face_row(ui, Id::new(("reader", &r.who)), &r.who, &when(r.seen.max(r.got)), form::End::No);
            }
        }
        if !not.is_empty() {
            form::head(ui, &format!("Not delivered yet to {}", not.len()));
            for who in &not {
                self.face_row(ui, Id::new(("reader", who)), who, "", form::End::No);
            }
        }
    }

    pub(super) fn readers_open(&mut self, m: &Message, from: Vec2) {
        self.page_open(Page::Readers(m.chat.clone(), m.id.clone()), Rect::from_center_size(from, Vec2::splat(40.0)));
        if self.made_up {
            let others: Vec<PersonId> = self.chat_of(&m.chat).map(|k| self.chats[k].members.clone()).unwrap_or_default();
            let me = self.me();
            let mut who: Vec<Reader> = others.into_iter().filter(|p| *p != me).enumerate().map(|(n, who)| Reader { who, read: n < 2, got: m.time + 4_000, seen: if n < 2 { m.time + 60_000 * (n as i64 + 1) } else { 0 } }).collect();
            who.truncate(3);
            if who.is_empty() {
                who.push(Reader { who: m.chat.clone(), read: m.status == Status::Read, got: m.time + 4_000, seen: if m.status == Status::Read { m.time + 90_000 } else { 0 } });
            }
            self.sheets.readers = Some((m.id.clone(), who));
        }
    }

    /// Something was heard about who has a message.
    pub(super) fn readers_came(&mut self, id: String, who: Vec<Reader>) {
        if matches!(self.sheets.right.page(), Some(Page::Readers(_, i)) if *i == id) {
            self.sheets.readers = Some((id, who));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Media;

    #[test]
    fn only_what_is_there_can_be_handed_on() {
        let m = Message { own: true, kind: Kind::Photo, media: Some(Media::default()), status: Status::Sent, ..Default::default() };
        assert!(can_pass(&m));
        assert!(!can_pass(&Message { status: Status::Waiting, ..m.clone() }), "it is not up there yet");
        assert!(!can_pass(&Message { kind: Kind::Once, media: None, ..m.clone() }));
        assert!(!can_pass(&Message { due: 5, ..m.clone() }));
        assert!(can_pass(&Message { own: false, status: Status::Waiting, ..m }));
        assert!(!can_choose(&Message { kind: Kind::Deleted, ..Default::default() }));
    }
}
