//! What can be done to a message that is there: edit, delete, star.

use glass_kit::prelude::*;

use super::talk::{self, Line};
use super::{Pools, UNKNOWN};
use crate::model::{Ask, Kind, Media, Message, PersonId};

/// Your own messages can be edited for this long.
const EDIT_FOR: i64 = 15 * 60_000;
/// A deleted message can be brought back for this many seconds.
pub const UNDO_FOR: f64 = 6.0;

/// A message that was deleted here, but not for others yet.
pub struct Deleted {
    /// Each with its place. They were taken out from the last to the first.
    all: Vec<(Message, usize)>,
    chat: PersonId,
    everyone: bool,
    until: f64,
}

/// A whole chat that was emptied, deleted or reported here, but WhatsApp does
/// not know of it yet.
pub struct Wiped {
    chat: PersonId,
    what: Wipe,
    /// Everything up to this time.
    upto: i64,
    /// What was in the window.
    lines: Vec<Line>,
    until: f64,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Wipe {
    Clear,
    Delete,
    Report,
}

/// Your own messages can be deleted for everyone for about two days.
const REVOKE_FOR: i64 = 60 * 3_600_000;

/// Whether the text of this message can still be changed.
pub fn editable(m: &Message, now: i64) -> bool {
    m.own && !m.text.is_empty() && matches!(m.kind, Kind::Text | Kind::Photo | Kind::File) && now - m.time < EDIT_FOR
}

impl Pools {
    /// The text of the message goes into the writing field.
    pub(super) fn edit_start(&mut self, k: usize, m: Message, from: Vec2) {
        // What was being written is not lost.
        let q = &self.quotes[k];
        let before = if q.on && q.edit { q.before.clone() } else { self.chats[k].row.draft.clone() };
        self.quotes[k].edit = false;
        let text = m.text.clone();
        self.reply(k, m, from);
        self.chats[k].row.draft = text;
        (self.quotes[k].edit, self.quotes[k].before) = (true, before);
    }

    /// Nothing is answered or edited any more.
    pub(super) fn quote_off(&mut self, k: usize) {
        let q = &mut self.quotes[k];
        if q.on && q.edit {
            self.chats[k].row.draft = std::mem::take(&mut q.before);
        }
        q.on = false;
    }

    /// Enter was pressed while a message is edited. Returns whether that is
    /// what was going on.
    pub(super) fn edit_done(&mut self, k: usize) -> bool {
        if !(self.quotes[k].on && self.quotes[k].edit) {
            return false;
        }
        let (old, text) = (self.quotes[k].m.clone(), self.chats[k].row.draft.trim().to_string());
        self.quote_off(k);
        self.write = Some(k);
        if text.is_empty() || text == old.text {
            return true;
        }
        if let Some(i) = self.chats[k].find(&old.id) {
            let mentions = self.mentions(k, &text);
            let m = Message { text: text.clone(), edited: true, mentions, ..self.chats[k].messages[i].m.clone() };
            self.put_changed(k, i, m);
        }
        let mentions = self.mentions(k, &text);
        self.ask(Ask::Edit { chat: old.chat, id: old.id, text, mentions });
        true
    }

    /// The message at this place is this one now. The ones above it make room.
    pub(super) fn put_changed(&mut self, k: usize, i: usize, m: Message) {
        self.chats[k].messages[i] = Line::new(m);
        self.chats[k].version = self.chats[k].version.wrapping_add(1);
        self.changed[k] = Some(i);
    }

    pub(super) fn star(&mut self, k: usize, m: &Message) {
        let on = !m.starred;
        if let Some(i) = self.chats[k].find(&m.id) {
            self.chats[k].messages[i].m.starred = on;
            // Below it there has to be a line for the star.
            self.chats[k].version = self.chats[k].version.wrapping_add(1);
            self.changed[k] = Some(i);
            self.starred = (m.id.clone(), self.starred.1 + 1, u64::MAX);
        }
        self.ask(Ask::Star { chat: m.chat.clone(), id: m.id.clone(), on });
    }

    /// Takes it out of the window. Others hear of it when it was not undone.
    pub fn delete(&mut self, ctx: &mut Context, shell: &mut Shell, k: usize, id: &str, everyone: bool) {
        self.delete_all(ctx, shell, k, &[id.to_string()], everyone);
    }

    pub fn delete_all(&mut self, ctx: &mut Context, shell: &mut Shell, k: usize, ids: &[String], everyone: bool) {
        self.delete_now();
        let mut places: Vec<usize> = ids.iter().filter_map(|id| self.chats[k].find(id)).collect();
        places.sort_unstable();
        let Some(last) = places.last().copied() else { return };
        self.teller.sounds.play(crate::app::sounds::Cue::Delete);
        let chat = self.chats[k].row.id.clone();
        let all: Vec<(Message, usize)> = places.into_iter().rev().map(|i| (self.delete_at(k, i, everyone), i)).collect();
        // Everything above the lowest one moves.
        if all.len() > 1 {
            self.changed[k] = if everyone { Some(last) } else { (last + 1).checked_sub(all.len() + 1) };
        }
        let what = if all.len() > 1 { format!("{} messages deleted", all.len()) } else { "Deleted".into() };
        self.deleted = Some(Deleted { all, chat, everyone, until: ctx.time + UNDO_FOR });
        shell.say_undo(format!("{what} {}", if everyone { "for everyone" } else { "for you" }));
        ctx.request_repaint();
    }

    fn delete_at(&mut self, k: usize, i: usize, everyone: bool) -> Message {
        let m = self.chats[k].messages[i].m.clone();
        if self.quotes[k].on && self.quotes[k].m.id == m.id {
            self.quote_off(k);
        }
        if everyone {
            let gone = Message { kind: Kind::Deleted, text: String::new(), detail: String::new(), quote: None, media: None::<Media>, reactions: Vec::new(), ..m.clone() };
            self.put_changed(k, i, gone);
        } else {
            self.take_out(k, i);
        }
        m
    }

    /// The message goes and the ones above it come down.
    pub(super) fn take_out(&mut self, k: usize, i: usize) {
        self.chats[k].messages.remove(i);
        self.chats[k].version = self.chats[k].version.wrapping_add(1);
        self.fresh.retain(|f| f.who != k || f.i != i);
        for f in self.fresh.iter_mut().filter(|f| f.who == k && f.i > i) {
            f.i -= 1;
        }
        if self.away.is_some_and(|a| a.0 == k) {
            (self.photo, self.away, self.big) = (None, None, false);
        }
        self.thumbs.retain(|p, _| p.0 != k);
        if self.counted[k].0 != UNKNOWN {
            self.counted[k].0 -= 1;
            self.changed[k] = i.checked_sub(1);
        }
    }

    /// It is too late to undo it.
    pub(super) fn delete_now(&mut self) {
        self.voice.thrown = None;
        self.held_now();
        if let Some(d) = self.deleted.take() {
            for (m, _) in d.all.into_iter().rev() {
                self.ask(Ask::Delete { chat: m.chat, id: m.id, everyone: d.everyone });
            }
        }
        if let Some(w) = self.wiped.take() {
            self.ask(match w.what {
                Wipe::Report => Ask::Report { chat: w.chat },
                what => Ask::Clear { chat: w.chat, upto: w.upto, whole: what == Wipe::Delete },
            });
        }
    }

    /// Empties, deletes or reports a whole chat, unless it is undone.
    pub(super) fn wipe(&mut self, ctx: &mut Context, shell: &mut Shell, k: usize, what: Wipe) {
        self.delete_now();
        let (chat, name) = (self.chats[k].row.id.clone(), self.chats[k].name.clone());
        let upto = talk::now();
        let lines = if what == Wipe::Report { Vec::new() } else { self.chats[k].messages.clone() };
        if what != Wipe::Report {
            self.cleared(k, upto, what == Wipe::Delete, what == Wipe::Delete);
        }
        self.wiped = Some(Wiped { chat, what, upto, lines, until: ctx.time + UNDO_FOR });
        self.teller.sounds.play(crate::app::sounds::Cue::Delete);
        let says = match what {
            Wipe::Clear => format!("{name} cleared. Starred messages were kept."),
            Wipe::Delete => format!("{name} deleted"),
            Wipe::Report => format!("{name} reported to WhatsApp"),
        };
        shell.say_undo(says.clone());
        self.for_good(shell, says);
        ctx.request_repaint();
    }

    /// Everything in a chat up to this time is gone, and maybe the chat itself.
    pub(super) fn cleared(&mut self, k: usize, upto: i64, starred: bool, whole: bool) {
        if whole {
            self.close(k);
        }
        let c = &mut self.chats[k];
        c.messages.retain(|m| m.time > upto || m.starred && !starred);
        c.pins.retain(|m| m.time > upto || m.starred && !starred);
        c.version = c.version.wrapping_add(1);
        c.row.unread = 0;
        if whole && c.messages.is_empty() {
            c.gone = true;
            self.hide_some();
        }
        self.quote_off(k);
        if self.choice.is_in(&self.chats[k].row.id) {
            self.choice_off(k);
        }
        self.lines_changed(k);
        self.dirty = true;
    }

    /// Messages are at other places than before, without anything moving.
    fn lines_changed(&mut self, k: usize) {
        if self.away.is_some_and(|a| a.0 == k) {
            (self.photo, self.away, self.big) = (None, None, false);
        }
        self.thumbs.retain(|p, _| p.0 != k);
        self.fresh.retain(|f| f.who != k);
        self.gaps.retain(|g| g.who != k);
        self.changed[k] = None;
        self.counted[k].0 = UNKNOWN;
        self.scroll[k].0 = 0.0;
    }

    /// Something new came into a chat that was just deleted: that is too late
    /// to undo.
    pub(super) fn wiped_wakes(&mut self, chat: &str) {
        if self.wiped.as_ref().is_some_and(|w| w.chat == chat && w.what == Wipe::Delete) {
            self.delete_now();
        }
    }

    fn unwipe(&mut self, w: Wiped) {
        if w.what == Wipe::Report {
            return;
        }
        let Some(k) = self.chats.iter().position(|c| c.row.id == w.chat) else { return };
        let c = &mut self.chats[k];
        c.gone = false;
        let new = std::mem::replace(&mut c.messages, w.lines);
        for l in new {
            if c.find(&l.id).is_none() {
                c.messages.push(l);
            }
        }
        c.version = c.version.wrapping_add(1);
        self.lines_changed(k);
        self.hide_some();
        self.flow.make_visible(k, &self.shown.open);
        self.dirty = true;
    }

    /// In every frame: brings a deleted message back, or lets it go.
    pub(super) fn undo(&mut self, ctx: &mut Context, shell: &mut Shell) {
        let mut undone = shell.undone();
        if undone { self.teller.sounds.play(crate::app::sounds::Cue::Undo); }
        if undone
            && let Some(r) = self.voice.thrown.take()
            && r.who < self.chats.len()
        {
            self.voice.rec = Some(r);
            undone = false;
            ctx.request_repaint();
        }
        if self.held_on(ctx, undone) {
            return;
        }
        if let Some(w) = &self.wiped {
            let left = w.until - ctx.time;
            if undone {
                let w = self.wiped.take().expect("looked at just now");
                self.unwipe(w);
                ctx.request_repaint();
            } else if left <= 0.0 {
                self.delete_now();
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
            }
            return;
        }
        let Some(d) = &self.deleted else {
            if undone {
                shell.say("Too late to undo");
            }
            return;
        };
        if !undone {
            let left = d.until - ctx.time;
            if left <= 0.0 {
                self.delete_now();
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
            }
            return;
        }
        let d = self.deleted.take().expect("looked at just now");
        let Some(k) = self.chat_of(&d.chat) else { return };
        for (m, at) in d.all.into_iter().rev() {
            self.put_back(k, m, at);
        }
        ctx.request_repaint();
    }

    fn put_back(&mut self, k: usize, m: Message, at: usize) {
        if let Some(i) = self.chats[k].find(&m.id) {
            self.put_changed(k, i, m);
        } else {
            let at = at.min(self.chats[k].messages.len());
            self.chats[k].messages.insert(at, Line::new(m));
            self.chats[k].version = self.chats[k].version.wrapping_add(1);
            for f in self.fresh.iter_mut().filter(|f| f.who == k && f.i >= at) {
                f.i += 1;
            }
            self.thumbs.retain(|p, _| p.0 != k);
            if self.counted[k].0 != UNKNOWN {
                self.counted[k].0 += 1;
                self.changed[k] = Some(at);
            }
        }
    }

    pub(super) fn can_delete(&self, m: &Message) -> bool {
        m.own && m.status >= crate::model::Status::Sent && talk::now() - m.time < REVOKE_FOR
    }

    pub(super) fn can_edit(&self, m: &Message) -> bool {
        editable(m, talk::now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_your_new_ones_can_be_edited() {
        let m = Message { own: true, text: "Hi".into(), time: 1000, ..Default::default() };
        assert!(editable(&m, 2000));
        assert!(!editable(&m, 1000 + EDIT_FOR));
        assert!(!editable(&Message { own: false, ..m.clone() }, 2000));
        assert!(!editable(&Message { kind: Kind::Deleted, ..m }, 2000));
    }
}
