//! What can be done with a whole chat: a right click on its drop or its name.

use glass_kit::prelude::*;

use super::sheets::Page;
use super::sure::Sure;
use super::{Pools, flow, talk};
use crate::model::{Ask, is_channel, is_chat};

const HOUR: i64 = 3_600_000;
/// How long new messages stay, in seconds.
const TIMERS: [(u32, &str); 4] = [(0, "Off"), (86_400, "24 hours"), (604_800, "7 days"), (7_776_000, "90 days")];

/// How long a chat can be muted, in hours. 0: always.
const MUTES: [(i64, &str); 3] = [(8, "For 8 hours"), (168, "For 1 week"), (0, "Always")];

impl Pools {
    pub(super) fn options_open(&mut self, k: usize, r: &Response) {
        (self.timers, self.mutes) = (false, false);
        self.options = Some((k, Response { id: Id::new("options menu"), ..r.clone() }));
        // It is no drag.
        self.drag = None;
    }

    pub(super) fn options_menu(&mut self, ctx: &mut Context, shell: &mut Shell) {
        let Some((k, on)) = self.options.clone() else { return };
        let Some(c) = self.chats.get(k) else { return };
        let id = c.row.id.clone();
        let muted = c.row.muted > talk::now();
        let blocked = self.blocked.contains(&id);
        let mut items = vec![(Icon::Pin, if c.row.pinned { "Unpin" } else { "Pin chat" })];
        if c.row.unread > 0 || c.row.marked {
            items.push((Icon::Check, "Mark as read"));
        } else {
            items.push((Icon::Mail, "Mark as unread"));
        }
        if muted {
            items.push((Icon::Bell, "Unmute"));
        } else {
            items.push((Icon::BellOff, "Mute notifications"));
        }
        items.push((Icon::Search, "Search in this chat"));
        items.push((Icon::Folder, if c.row.archived { "Unarchive" } else { "Archive" }));
        if !c.group() {
            items.insert(0, (Icon::User, if self.people.get(&id).is_some_and(|p| !p.name.is_empty()) { "Edit contact name" } else { "Add to contacts" }));
            items.push((Icon::Close, if blocked { "Unblock" } else { "Block" }));
        }
        if c.own {
            // Nobody blocks, reports or renames themselves.
            items.retain(|i| !matches!(i.1, "Block" | "Unblock" | "Edit contact name" | "Add to contacts"));
        }
        items.push((Icon::Drop, "Chat theme"));
        items.insert(items.len().min(4), (Icon::Clock, "Disappearing messages"));
        items.insert(0, (Icon::Info, if c.group() { "Group info" } else { "Contact info" }));
        if !c.own {
            items.push((Icon::Warning, "Report"));
        }
        items.push((Icon::Trash, "Clear chat"));
        items.push(if c.group() { (Icon::Leave, "Leave group") } else { (Icon::Trash, "Delete chat") });
        if is_channel(&id) {
            items = vec![(Icon::Search, "Search in this chat")];
        }
        let timer = c.row.timer;
        if self.timers {
            items = TIMERS.iter().map(|(s, name)| (if *s == timer { Icon::Check } else { Icon::Clock }, *name)).collect();
        }
        if self.mutes {
            items = MUTES.iter().map(|m| (Icon::BellOff, m.1)).collect();
        }
        let mut act = "";
        let until = if muted { talk::muted_word(c.row.muted) } else { String::new() };
        let deeper = self.timers || self.mutes;
        context_menu(ctx, &on, 240.0, |ui| {
            // The times come from the right, where the row leads to.
            super::trade::trade(ui, Id::new("chat menu"), deeper, vec2(26.0, 0.0));
            for (icon, name) in items {
                if ui.add(MenuItem::new(name).icon(icon).shortcut(if name == "Unmute" { &until } else { "" })).clicked {
                    act = name;
                }
            }
        });
        if let Some(o) = &mut self.options {
            o.1.secondary_clicked = false;
        }
        if act.is_empty() {
            return;
        }
        if matches!(act, "Disappearing messages" | "Mute notifications") {
            (self.timers, self.mutes) = (act == "Disappearing messages", act == "Mute notifications");
            ctx.request_repaint();
            return;
        }
        ctx.set_popup(on.id.with("ctx"), false);
        ctx.request_repaint();
        let name = self.chats[k].name.clone();
        let row = &mut self.chats[k].row;
        if let Some((seconds, name)) = TIMERS.iter().find(|t| t.1 == act) {
            row.timer = *seconds;
            self.ask(Ask::Timer { chat: id, seconds: *seconds });
            shell.say(if *seconds == 0 { "Disappearing messages are off".to_string() } else { format!("New messages disappear after {}", name.to_lowercase()) });
            return;
        }
        if let Some((hours, _)) = MUTES.iter().find(|m| m.1 == act) {
            let until = if *hours == 0 { i64::MAX } else { talk::now() + hours * HOUR };
            row.muted = until;
            self.ask(Ask::Mute { chat: id, until });
            shell.say(if *hours == 0 { format!("{name} is muted") } else { format!("{name} is muted {}", talk::muted_word(until)) });
            return;
        }
        match act {
            "Contact info" | "Group info" => {
                let home = Rect::from_center_size(self.flow.blobs[k].head(), Vec2::splat(44.0));
                self.page_open(if self.group[k] { Page::Group(id) } else { Page::Person(id) }, home);
            }
            "Chat theme" => {
                let home = Rect::from_center_size(self.flow.blobs[k].head(), Vec2::splat(44.0));
                self.page_open(Page::Look(id), home);
            }
            "Leave group" => self.ask_sure(k, Sure::Leave(id)),
            "Edit contact name" | "Add to contacts" => {
                let home = Rect::from_center_size(self.flow.blobs[k].head(), Vec2::splat(44.0));
                self.name_open(k, home);
            }
            "Report" => self.ask_sure(k, Sure::Report(id)),
            "Clear chat" => self.ask_sure(k, Sure::Clear(id)),
            "Delete chat" => self.ask_sure(k, Sure::Delete(id)),
            "Block" => self.ask_sure(k, Sure::Block(id)),
            "Pin chat" | "Unpin" => {
                row.pinned = !row.pinned;
                let on = row.pinned;
                self.ask(Ask::Pin { chat: id, on });
                if on {
                    self.said_count += 1;
                    self.said[k] = self.said_count;
                    self.flow.bring_forward(k, &self.said);
                    self.dirty = true;
                }
            }
            "Mark as read" => {
                let was = std::mem::take(&mut row.marked);
                let new = std::mem::take(&mut row.unread) > 0;
                if was {
                    self.ask(Ask::Mark { chat: id.clone(), on: false });
                }
                if new {
                    self.told_enough(&id);
                    self.ask(Ask::Read(id));
                }
            }
            "Mark as unread" => {
                row.marked = true;
                self.ask(Ask::Mark { chat: id, on: true });
            }
            "Unmute" => {
                row.muted = 0;
                self.ask(Ask::Mute { chat: id, until: 0 });
                shell.say(format!("{name} unmuted"));
            }
            "Search in this chat" => {
                self.find_close();
                let home = Rect::from_center_size(self.flow.blobs[k].head(), Vec2::splat(44.0));
                self.chat_list_open(id, home);
            }
            "Archive" | "Unarchive" => {
                row.archived = !row.archived;
                let on = row.archived;
                self.ask(Ask::Archive { chat: id, on });
                if on {
                    self.close(k);
                    shell.say(format!("{name} archived. You can still find it with search."));
                } else {
                    self.flow.make_visible(k, &self.shown.open);
                }
                self.hide_some();
                self.dirty = true;
            }
            _ => self.block(shell, &id, false),
        }
    }

    /// The question comes out of the chat it is about.
    fn ask_sure(&mut self, k: usize, what: Sure) {
        let home = Rect::from_center_size(self.flow.blobs[k].head(), Vec2::splat(44.0));
        self.page_open(Page::Sure(what), home);
    }

    /// Archived chats and ids that are gone have no drop. The first one
    /// without a place takes theirs, so nobody else moves.
    pub(super) fn hide_some(&mut self) {
        for k in 0..self.chats.len() {
            let row = &self.chats[k].row;
            let hidden = self.chats[k].gone || row.archived || row.locked || !is_chat(&row.id);
            if self.flow.hidden[k] != hidden {
                self.flow.hidden[k] = hidden;
                self.dirty = true;
            }
        }
        for k in 0..self.chats.len() {
            if !self.flow.hidden[k] || self.flow.slot[k] >= flow::PLACES {
                continue;
            }
            let next = (0..self.chats.len()).filter(|o| !self.flow.hidden[*o] && self.flow.slot[*o] >= flow::PLACES).min_by_key(|o| self.flow.slot[*o]);
            if let Some(o) = next {
                // The one with the smallest place gets the free one.
                let last = (0..self.chats.len()).filter(|l| !self.flow.hidden[*l] && self.flow.slot[*l] < flow::PLACES).max_by_key(|l| self.flow.slot[*l]);
                if let Some(l) = last.filter(|l| self.flow.slot[*l] > self.flow.slot[k]) {
                    self.flow.slot.swap(k, l);
                }
                self.flow.slot.swap(k, o);
                self.dirty = true;
            }
        }
    }
}
