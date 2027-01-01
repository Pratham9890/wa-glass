//! One person or one group: who they are, who is in it, what they may do.
//! New groups, too.

use glass_kit::prelude::*;

use super::change::Wipe;
use super::form::{self, End, Pic};
use super::list::What;
use super::sheets::{Go, MOST, Page};
use super::{Pools, talk};
use crate::model::*;

/// WhatsApp takes no longer names of groups.
const NAME: usize = 100;

/// Changes that can be undone for a moment, before anybody hears of them.
pub struct Held {
    ask: Ask,
    until: f64,
    /// The group as it was.
    group: Option<GroupInfo>,
    /// This chat was left.
    chat: Option<PersonId>,
}

impl Pools {
    /// Does something with others only when it was not undone.
    pub(super) fn hold(&mut self, ctx: &mut Context, shell: &mut Shell, ask: Ask, group: Option<GroupInfo>, chat: Option<PersonId>, says: String) {
        self.delete_now();
        self.held = Some(Held { ask, until: ctx.time + super::change::UNDO_FOR, group, chat });
        shell.say_undo(says);
        ctx.request_repaint();
    }

    /// It is too late to undo it.
    pub(super) fn held_now(&mut self) {
        if let Some(h) = self.held.take() {
            self.emoji.dropped = None;
            if let Ask::Free { chat, ids } = &h.ask {
                self.files_freed(chat, ids.as_deref());
            }
            self.ask(h.ask);
        }
    }

    /// The files that go when nobody undoes it: of which chat, and which, or
    /// all of them.
    pub(super) fn freeing(&self) -> Option<(&str, Option<&[String]>)> {
        match &self.held.as_ref()?.ask {
            Ask::Free { chat, ids } => Some((chat, ids.as_deref())),
            _ => None,
        }
    }

    /// In every frame. Returns whether something waits.
    pub(super) fn held_on(&mut self, ctx: &mut Context, undone: bool) -> bool {
        let Some(h) = &self.held else { return false };
        let left = h.until - ctx.time;
        if undone {
            let h = self.held.take().expect("looked at just now");
            if let Some(g) = h.group {
                self.sheets.groups.insert(g.chat.clone(), g);
            }
            if let Some(k) = h.chat.and_then(|c| self.chats.iter().position(|o| o.row.id == c)) {
                self.chats[k].gone = false;
                self.hide_some();
                self.flow.make_visible(k, &self.shown.open);
                self.dirty = true;
            }
            self.sheets.taken.clear();
            if let Some((n, p)) = self.emoji.dropped.take() {
                let n = n.min(self.emoji.packs.len());
                self.emoji.packs.insert(n, p);
            }
            ctx.request_repaint();
        } else if left <= 0.0 {
            self.held_now();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        }
        true
    }

    /// Changes something about a group, here at once and for everybody.
    fn change(&mut self, chat: &str, what: GroupChange, here: impl FnOnce(&mut GroupInfo)) {
        if let Some(g) = self.sheets.groups.get_mut(chat) {
            here(g);
        }
        self.ask(Ask::GroupChange { chat: chat.into(), what });
    }

    fn you_lead(&self, chat: &str) -> bool {
        let me = self.me();
        self.sheets.groups.get(chat).is_some_and(|g| g.members.iter().any(|m| m.who == me && m.admin))
    }

    /// Mute, and how long new messages stay. Both change the chat at once.
    fn quiet_rows(&mut self, ui: &mut Ui, shell: &mut Shell, k: usize) {
        let id = self.chats[k].row.id.clone();
        let name = self.chats[k].name.clone();
        let mut on = self.chats[k].row.muted > talk::now();
        let until = if on { format!("Muted {}", talk::muted_word(self.chats[k].row.muted)) } else { String::new() };
        if form::switch(ui, &mut on, "Mute notifications", &until) {
            let until = if on { i64::MAX } else { 0 };
            self.chats[k].row.muted = until;
            self.ask(Ask::Mute { chat: id.clone(), until });
            shell.say(if on { format!("{name} muted") } else { format!("{name} unmuted") });
        }
        // In a group, only those who may change it see how long messages stay.
        let lead = self.you_lead(&id);
        let may = self.sheets.groups.get(&id).is_some_and(|g| lead || !g.locked);
        if self.chats[k].group() && !may {
            return;
        }
        form::head(ui, "Disappearing messages");
        // A time that is not one of these shows nothing chosen.
        let now = super::you::STAY.iter().position(|s| s.0 == self.chats[k].row.timer).unwrap_or(usize::MAX);
        if let Some(n) = form::choose(ui, "chat timer", &super::you::STAY.map(|s| s.1), now) {
            let seconds = super::you::STAY[n].0;
            self.chats[k].row.timer = seconds;
            self.ask(Ask::Timer { chat: id, seconds });
            shell.say(if seconds == 0 { "Disappearing messages are off".to_string() } else { format!("New messages disappear after {}", super::you::STAY[n].1) });
        }
    }

    // ----- a group -----

    pub(super) fn group_page(&mut self, ui: &mut Ui, shell: &mut Shell, chat: &PersonId) {
        let g = self.sheets.groups.get(chat).cloned();
        let k = self.chat_of(chat);
        let lead = self.you_lead(chat);
        let may = g.as_ref().is_some_and(|g| lead || !g.locked);
        let (color, letter, image) = self.look_of(chat);
        if form::portrait(ui, Id::new(("group face", chat)), color, &letter, image, if may { "Change picture" } else { "" }) {
            self.choose_face(shell);
        }
        form::title(ui, &self.title_of(chat));
        let Some(g) = g else {
            form::middle(ui, "Loading info");
            return;
        };
        let made = if g.made > 0 { format!(", made {}", Day::of_time(talk::moment(g.made)).words()) } else { String::new() };
        form::middle(ui, &format!("{} people{made}", g.members.len()));
        if !g.about.is_empty() {
            ui.space(4.0);
            ui.styled_text(&g.about, TextStyle::new(14.0).wrap(ui.available_width()), Color::WHITE);
        }
        ui.space(4.0);
        let id = |what: &str| Id::new(("group row", what));
        let mut to = None;
        if !g.asking.is_empty() {
            let says = if g.asking.len() == 1 { "1 person wants to join".to_string() } else { format!("{} people want to join", g.asking.len()) };
            if form::row(ui, id("asking"), Pic::Icon(Icon::User), &says, "", End::Go).clicked {
                to = Some(Page::Asking(chat.clone()));
            }
        }
        if may && form::row(ui, id("edit"), Pic::Icon(Icon::Pencil), "Name and description", "", End::Go).clicked {
            to = Some(Page::Edit(chat.clone()));
        }
        if lead && form::row(ui, id("rules"), Pic::Icon(Icon::Sliders), "Group permissions", "", End::Go).clicked {
            to = Some(Page::Rules(chat.clone()));
        }
        if (lead || g.adds) && form::row(ui, id("add"), Pic::Icon(Icon::Plus), "Add people", "", End::Go).clicked {
            to = Some(Page::Add(chat.clone()));
        }
        if !g.link.is_empty() {
            let r = form::row(ui, id("link"), Pic::Icon(Icon::Link), "Copy invite link", "Anyone with the link can join", End::No);
            if r.clicked {
                ui.ctx.copy_text(g.link.clone());
                shell.say("Link copied");
            }
        }
        if form::row(ui, id("look"), Pic::Icon(Icon::Drop), "Chat theme", "", End::Go).clicked {
            to = Some(Page::Look(chat.clone()));
        }
        if let Some(k) = k {
            self.quiet_rows(ui, shell, k);
        }
        if form::row(ui, id("files"), Pic::Icon(Icon::Photo), "Photos and files", "", End::Go).clicked {
            let home = Rect::from_center_size(ui.max_rect.center(), Vec2::splat(44.0));
            self.sheets.go = Some(Go::Close);
            self.list_open(What::Files(chat.clone()), home);
        }
        self.lock_row(ui, shell, chat, k);
        let me = self.me();
        let mine = g.members.iter().find(|m| m.who == me).map(|m| m.label.clone()).unwrap_or_default();
        let r = form::row(ui, id("label"), Pic::Icon(Icon::Info), "Your role in this group", if mine.is_empty() { "Shown next to your name" } else { &mine }, End::Go);
        if r.clicked {
            to = Some(Page::Label(chat.clone()));
        }

        form::head(ui, &format!("{} people", g.members.len()));
        if g.members.len() > 12 {
            form::line(ui, "seek", &mut self.sheets.seek, "Search in this group", &mut false);
        }
        let want = self.sheets.seek.trim().to_lowercase();
        let mut all: Vec<(&Member, String)> = g.members.iter().map(|m| (m, self.name_of(&m.who))).filter(|m| want.is_empty() || m.1.to_lowercase().contains(&want)).collect();
        all.sort_by_key(|(m, n)| (m.who != me, !m.owner, !m.admin, n.starts_with('+'), n.to_lowercase()));
        let rest = all.len().saturating_sub(MOST);
        for (m, _) in all.into_iter().take(MOST) {
            let end = if m.admin { End::Word("Admin") } else { End::No };
            if self.face_row(ui, Id::new(("member", &m.who)), &m.who, &m.label, end).clicked && m.who != me {
                to = Some(Page::Member(chat.clone(), m.who.clone()));
            }
        }
        if rest > 0 {
            form::words(ui, &format!("{rest} more. Search to find them."));
        }
        ui.space(6.0);
        if form::bad(ui, "Leave group") {
            self.sheets.go = Some(Go::Close);
            self.leave_group(ui.ctx, shell, chat);
        }
        if let Some(p) = to {
            self.sheets.go = Some(Go::To(p));
        }
    }

    pub(super) fn leave_group(&mut self, ctx: &mut Context, shell: &mut Shell, chat: &str) {
        let says = format!("You left {}", self.title_of(chat));
        self.hold(ctx, shell, Ask::GroupChange { chat: chat.into(), what: GroupChange::Leave }, None, Some(chat.into()), says);
        if let Some(k) = self.chat_of(chat) {
            self.close(k);
            self.chats[k].gone = true;
            self.hide_some();
        }
        self.dirty = true;
    }

    /// Whether this chat is hidden behind the password.
    fn lock_row(&mut self, ui: &mut Ui, shell: &mut Shell, chat: &str, k: Option<usize>) {
        let Some(k) = k else { return };
        let mut on = self.chats[k].row.locked;
        if !form::switch(ui, &mut on, "Lock chat", "Hidden until you enter your password") {
            return;
        }
        if on && !self.lock.is_set() {
            shell.say("Set a password first");
            self.pond_later = Some(super::pond::Place::Lock);
            self.sheets.go = Some(Go::Close);
            return;
        }
        self.chats[k].row.locked = on;
        self.ask(Ask::Lock { chat: chat.into(), on });
        if on {
            self.close(k);
            self.sheets.go = Some(Go::Close);
            shell.say("Chat locked. Find it in Settings, under Password.");
        } else {
            self.flow.make_visible(k, &self.shown.open);
        }
        self.hide_some();
        self.dirty = true;
    }

    pub(super) fn edit_page(&mut self, ui: &mut Ui, chat: &PersonId) {
        form::head(ui, "Name");
        form::line(ui, "group name", &mut self.sheets.text, "Name", &mut false);
        form::head(ui, "Description");
        form::field(ui, "group about", &mut self.sheets.more, "What it is about", 5, &mut false);
        if !form::main(ui, "Save", true) {
            return;
        }
        let (name, about) = (self.sheets.text.trim().to_string(), self.sheets.more.trim().to_string());
        if name.is_empty() || name.chars().count() > NAME {
            self.sheets.wrong = format!("The name needs 1 to {NAME} characters");
            return;
        }
        let Some(old) = self.sheets.groups.get(chat).cloned() else { return };
        if name != old.name {
            self.change(chat, GroupChange::Name(name.clone()), |g| g.name = name.clone());
            if let Some(k) = self.chat_of(chat) {
                self.chats[k].row.name = name.clone();
                self.chats[k].name = name;
            }
        }
        if about != old.about {
            self.change(chat, GroupChange::About(about.clone()), |g| g.about = about);
        }
        self.sheets.go = Some(Go::Back);
    }

    pub(super) fn rules_page(&mut self, ui: &mut Ui, shell: &mut Shell, chat: &PersonId) {
        let Some(mut g) = self.sheets.groups.get(chat).cloned() else { return };
        let mut what = None;
        let mut everybody = !g.quiet;
        if form::switch(ui, &mut everybody, "Everyone can send messages", "When off, only admins can") {
            g.quiet = !everybody;
            what = Some(GroupChange::Quiet(g.quiet));
        }
        let mut everybody = !g.locked;
        if form::switch(ui, &mut everybody, "Everyone can edit group info", "Its name, picture and description") {
            g.locked = !everybody;
            what = Some(GroupChange::Locked(g.locked));
        }
        if form::switch(ui, &mut g.adds, "Everyone can add people", "When off, only admins can") {
            what = Some(GroupChange::Adds(g.adds));
        }
        if form::switch(ui, &mut g.approval, "Approve new members", "An admin has to accept each request") {
            what = Some(GroupChange::Approval(g.approval));
        }
        if form::switch(ui, &mut g.shares, "New members see recent messages", "They get the latest chat history") {
            what = Some(GroupChange::Shares(g.shares));
        }
        if let Some(w) = what {
            self.change(chat, w, |o| *o = g.clone());
        }
        if !g.link.is_empty() {
            form::head(ui, "Invite link");
            form::words(ui, "If too many people have the link, reset it. The old link stops working right away.");
            if form::other(ui, "Reset link") {
                self.hold(ui.ctx, shell, Ask::GroupChange { chat: chat.clone(), what: GroupChange::NewLink }, None, None, "Creating a new link".into());
            }
        }
    }

    pub(super) fn label_page(&mut self, ui: &mut Ui, chat: &PersonId) {
        form::words(ui, "For example your job or what you do here. Everyone in the group sees it next to your name.");
        let mut focus = std::mem::take(&mut self.sheets.focus);
        form::line(ui, "label", &mut self.sheets.text, "Treasurer, Lena's mother, goalkeeper", &mut focus);
        if form::main(ui, "Save", true) {
            let label: String = self.sheets.text.trim().chars().take(30).collect();
            let me = self.me();
            self.change(chat, GroupChange::Label(label.clone()), |g| {
                if let Some(m) = g.members.iter_mut().find(|m| m.who == me) {
                    m.label = label;
                }
            });
            self.sheets.go = Some(Go::Back);
        }
    }

    pub(super) fn asking_page(&mut self, ui: &mut Ui, chat: &PersonId) {
        let asking = self.sheets.groups.get(chat).map(|g| g.asking.clone()).unwrap_or_default();
        if asking.is_empty() {
            form::words(ui, "No pending requests");
        }
        for who in asking {
            let r = self.face_row(ui, Id::new(("asks", &who)), &who, "Wants to join", End::Word("                       ")).rect;
            let yes = form::beside(ui, Id::new(("yes", &who)), r, 1, Icon::Check, &format!("Approve {}", self.title_of(&who)));
            let no = form::beside(ui, Id::new(("no", &who)), r, 0, Icon::Close, &format!("Decline {}", self.title_of(&who)));
            if yes || no {
                self.change(chat, GroupChange::Answer(who.clone(), yes), |g| {
                    g.asking.retain(|a| *a != who);
                    if yes {
                        g.members.push(Member { who, ..Default::default() });
                    }
                });
            }
        }
    }

    pub(super) fn add_page(&mut self, ui: &mut Ui, chat: &PersonId) {
        let have: Vec<PersonId> = self.sheets.groups.get(chat).map(|g| g.members.iter().map(|m| m.who.clone()).collect()).unwrap_or_default();
        let count = self.sheets.picks.len();
        if count > 0 && form::main(ui, &if count == 1 { "Add 1 person".to_string() } else { format!("Add {count} people") }, true) {
            let who = std::mem::take(&mut self.sheets.picks);
            self.change(chat, GroupChange::Add(who.clone()), |g| g.members.extend(who.into_iter().map(|who| Member { who, ..Default::default() })));
            self.sheets.go = Some(Go::Back);
            return;
        }
        self.choose_people(ui, &have);
    }

    // ----- new groups -----

    pub(super) fn new_group_page(&mut self, ui: &mut Ui, shell: &mut Shell) {
        let image = self.sheets.photo.as_ref().and_then(|p| p.1);
        if form::portrait(ui, Id::new("new group face"), super::people::MILK, "+", image, "Choose a picture") {
            self.choose_face(shell);
        }
        let mut focus = std::mem::take(&mut self.sheets.focus);
        form::line(ui, "group name", &mut self.sheets.text, "Group name", &mut focus);
        let count = self.sheets.picks.len();
        let says = match count {
            0 => "Create group".to_string(),
            1 => "Create group with 1 person".into(),
            n => format!("Create group with {n} people"),
        };
        if form::main(ui, &says, count > 0 && !self.sheets.text.trim().is_empty()) {
            let name: String = self.sheets.text.trim().chars().take(NAME).collect();
            let (who, photo) = (std::mem::take(&mut self.sheets.picks), self.sheets.photo.take().map(|p| p.0));
            self.sheets.go = Some(Go::Close);
            if self.made_up {
                let k = self.chat_or_new(&format!("{name}@g.us"));
                (self.chats[k].row.name, self.chats[k].row.members) = (name, who.len() as u32 + 1);
                self.chats[k].members = who;
                let me = self.me();
                let (people, images) = (&self.people, &self.images);
                self.chats[k].refresh(people, images, &me);
                self.chats[k].have = talk::Have::Newest;
                self.open(ui.ctx, shell, k);
            } else {
                shell.say(format!("Creating {name}"));
                self.ask(Ask::NewGroup { name, who, photo });
            }
            return;
        }
        ui.space(2.0);
        self.choose_people(ui, &[]);
    }

    pub(super) fn join_page(&mut self, ui: &mut Ui) {
        form::words(ui, "Paste the invite link you got.");
        let mut focus = std::mem::take(&mut self.sheets.focus);
        form::line(ui, "join", &mut self.sheets.text, "https://chat.whatsapp.com/…", &mut focus);
        if form::main(ui, "Join", !self.sheets.text.trim().is_empty()) {
            match code_in(&self.sheets.text, "chat.whatsapp.com/") {
                Some(code) => {
                    self.ask(Ask::Join(code));
                    self.sheets.go = Some(Go::Close);
                }
                None => self.sheets.wrong = "That isn't a group invite link".into(),
            }
        }
    }

    // ----- a person -----

    pub(super) fn person_page(&mut self, ui: &mut Ui, shell: &mut Shell, who: &PersonId, group: Option<&PersonId>) {
        let (color, letter, image) = self.look_of(who);
        form::portrait(ui, Id::new(("person face", who)), color, &letter, image, "");
        let name = self.title_of(who);
        form::title(ui, &name);
        let (about, user) = self.sheets.abouts.get(who).cloned().unwrap_or_default();
        let phone = self.people.get(who).map(|p| p.phone.clone()).filter(|p| !p.is_empty() && !name.starts_with('+')).map(|p| format!("+{p}"));
        let small: Vec<String> = phone.into_iter().chain((!user.is_empty()).then(|| format!("@{user}"))).collect();
        if !small.is_empty() {
            form::middle(ui, &small.join(",  "));
        }
        if !about.is_empty() {
            form::middle(ui, &about);
        }
        ui.space(4.0);
        let k = self.chat_of(who);
        let id = |what: &str| Id::new(("person row", what));
        if group.is_some() && form::row(ui, id("write"), Pic::Icon(Icon::Chat), &format!("Message {name}"), "", End::Go).clicked {
            self.talk_to(ui.ctx, shell, who);
            return;
        }
        let known = self.people.get(who).is_some_and(|p| !p.name.is_empty());
        if form::row(ui, id("name"), Pic::Icon(Icon::User), if known { "Edit contact name" } else { "Add to contacts" }, "", End::Go).clicked {
            let home = Rect::from_center_size(ui.max_rect.center(), Vec2::splat(44.0));
            let k = self.chat_or_new(who);
            self.sheets.go = Some(Go::Close);
            self.name_open(k, home);
            return;
        }
        if k.is_some() && form::row(ui, id("look"), Pic::Icon(Icon::Drop), "Chat theme", "", End::Go).clicked {
            self.sheets.go = Some(Go::To(Page::Look(who.clone())));
        }
        if let Some(k) = k.filter(|_| group.is_none()) {
            self.quiet_rows(ui, shell, k);
        }
        if k.is_some() && form::row(ui, id("files"), Pic::Icon(Icon::Photo), "Photos and files", "", End::Go).clicked {
            let home = Rect::from_center_size(ui.max_rect.center(), Vec2::splat(44.0));
            self.sheets.go = Some(Go::Close);
            self.list_open(What::Files(who.clone()), home);
        }
        if form::row(ui, id("code"), Pic::Icon(Icon::Lock), "Security code", "Check that your messages are private", End::Go).clicked {
            self.sheets.go = Some(Go::To(Page::Code(who.clone())));
        }
        if group.is_none() {
            self.lock_row(ui, shell, who, k);
            let both: Vec<PersonId> = self.chats.iter().filter(|c| c.group() && !c.gone && !c.row.locked && c.members.contains(who)).map(|c| c.row.id.clone()).collect();
            if !both.is_empty() {
                form::head(ui, "Groups in common");
                for g in both {
                    if self.face_row(ui, Id::new(("both", &g)), &g, "", End::Go).clicked {
                        self.talk_to(ui.ctx, shell, &g);
                    }
                }
            }
        }
        if let Some(chat) = group
            && self.you_lead(chat)
            && let Some(m) = self.sheets.groups.get(chat).and_then(|g| g.members.iter().find(|m| m.who == *who)).cloned()
        {
            form::head(ui, "As an admin of this group");
            let mut on = m.admin;
            if !m.owner && form::switch(ui, &mut on, "Admin", "Can edit the group and its members") {
                self.change(chat, GroupChange::Admin(who.clone(), on), |g| {
                    if let Some(m) = g.members.iter_mut().find(|m| m.who == *who) {
                        m.admin = on;
                    }
                });
            }
            if !m.owner && form::bad(ui, &format!("Remove {name} from the group")) {
                let old = self.sheets.groups.get(chat).cloned();
                self.hold(ui.ctx, shell, Ask::GroupChange { chat: chat.clone(), what: GroupChange::Remove(who.clone()) }, old, None, format!("{name} is not in the group any more"));
                if let Some(g) = self.sheets.groups.get_mut(chat) {
                    g.members.retain(|m| m.who != *who);
                }
                self.sheets.go = Some(Go::Back);
            }
        }
        if group.is_none() && *who != self.me() {
            ui.space(6.0);
            let blocked = self.blocked.contains(who);
            if form::bad(ui, if blocked { "Unblock" } else { "Block" }) {
                self.block(shell, who, !blocked);
            }
            if let Some(k) = k
                && form::bad(ui, "Report to WhatsApp")
            {
                self.sheets.go = Some(Go::Close);
                self.wipe(ui.ctx, shell, k, Wipe::Report);
            }
        }
    }

    pub(super) fn block(&mut self, shell: &mut Shell, who: &str, on: bool) {
        if on {
            self.blocked.insert(who.into());
        } else {
            self.blocked.remove(who);
        }
        self.ask(Ask::Block { who: who.into(), on });
        let name = self.title_of(who);
        shell.say(if on { format!("{name} is blocked") } else { format!("{name} is not blocked any more") });
    }

    pub(super) fn code_page(&mut self, ui: &mut Ui, who: &PersonId) {
        let name = self.title_of(who);
        match self.sheets.codes.get(who).cloned() {
            None => form::words(ui, "Loading"),
            Some(Err(why)) => form::words(ui, &why),
            Some(Ok(code)) => {
                form::words(ui, &format!("Compare these numbers with the ones on {name}'s phone, best in person. If they match, nobody else can read your messages."));
                ui.space(6.0);
                let digits: Vec<char> = code.chars().filter(char::is_ascii_digit).collect();
                let w = ui.available_width();
                let plate = ui.allocate(vec2(w, 132.0));
                ui.painter().fill(plate, 18.0, Color::white(0.10));
                if let Some(n) = ui.access(Id::new("the code"), Role::Label, plate) {
                    n.label(digits.iter().collect::<String>());
                }
                for (n, five) in digits.chunks(5).enumerate() {
                    let l = ui.layout_text(&five.iter().collect::<String>(), &TextStyle::new(18.0).weight(Weight::Semibold));
                    let c = Rect::from_min_size(plate.min + vec2(w / 4.0 * (n % 4) as f32, 12.0 + 36.0 * (n / 4) as f32), vec2(w / 4.0, 36.0));
                    ui.painter().text_centered(c, &l, Color::WHITE, 1.0);
                }
                if form::other(ui, "Copy the numbers") {
                    ui.ctx.copy_text(code);
                }
            }
        }
    }

    /// A picture was chosen for the page that is open.
    pub(super) fn face_chosen(&mut self) {
        let group = |p: &super::sheets::Page| if let Page::Group(c) = p { Some(c.clone()) } else { None };
        let Some((path, image)) = self.sheets.photo.clone() else { return };
        if let Some(chat) = self.sheets.right.page().and_then(group) {
            self.sheets.photo = None;
            if let Some(i) = image {
                self.trash.extend(self.images.insert(chat.clone(), i));
            }
            self.ask(Ask::GroupChange { chat, what: GroupChange::Photo(Some(path)) });
        }
    }
}

/// The letters behind this part of an address.
pub fn code_in(text: &str, after: &str) -> Option<String> {
    let rest = text.trim().split_once(after)?.1;
    let code: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect();
    (code.len() >= 8).then_some(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_have_a_code() {
        assert_eq!(code_in(" https://chat.whatsapp.com/AbCdEf123456?mode=x", "chat.whatsapp.com/").as_deref(), Some("AbCdEf123456"));
        assert_eq!(code_in("https://example.com/AbCdEf123456", "chat.whatsapp.com/"), None);
        assert_eq!(code_in("https://whatsapp.com/channel/0029VaAbCd_x-1/12", "whatsapp.com/channel/").as_deref(), Some("0029VaAbCd_x-1"));
        assert_eq!(code_in("chat.whatsapp.com/", "chat.whatsapp.com/"), None);
    }
}
