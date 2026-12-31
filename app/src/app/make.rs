//! What can be sent besides words and files: polls, contacts, places, and
//! words that go out later. Also who voted for what, the names of contacts,
//! and what is behind an address before it is sent.

use glass_kit::prelude::*;

use super::form::{self, At, End, Form, Pic};
use super::talk;
use super::{Pools, tap};
use crate::model::{Ask, Card, Kind, Lookup, Message, More, Person, Status, Vote, many};

/// WhatsApp takes no more options.
const OPTIONS: usize = 12;
/// An address is looked at once it rests for so long.
const RESTS: f64 = 0.6;
pub const PEEK: f32 = 52.0;

#[derive(Clone, Copy, PartialEq, Default)]
enum What {
    #[default]
    Poll,
    Place,
    Later,
    Votes,
    Name,
}

pub enum Got {
    Here(Result<(f64, f64), String>),
}

pub struct Make {
    form: Form,
    what: What,
    who: usize,
    focus: bool,
    /// The question, or the name of a place or of a contact.
    title: String,
    options: Vec<String>,
    many: bool,
    quiz: bool,
    right: usize,
    /// Where a place is, as it was typed.
    spot: String,
    asks: bool,
    day: Day,
    time: String,
    /// The poll whose votes are shown.
    poll: Option<Message>,
    wrong: String,
    jobs: Jobs<Got>,
    /// The menu of the button beside the field.
    pub(super) menu: Option<(usize, Response)>,
    /// A contact is picked for this chat.
    pub card_for: Option<usize>,
    pub peek: Peek,
}

/// What is behind the address in the field.
pub struct Peek {
    who: usize,
    url: String,
    since: f64,
    asked: bool,
    found: Option<More>,
    image: Option<(ImageId, f32)>,
    /// It is not wanted for this address.
    not: String,
    pub open: Spring,
    /// Whether to look at all.
    pub on: bool,
}

impl Make {
    pub fn new(ctx: &Context, shell: &Shell) -> Self {
        Self {
            form: Form::default(),
            what: What::Poll,
            who: 0,
            focus: false,
            title: String::new(),
            options: Vec::new(),
            many: false,
            quiz: false,
            right: 0,
            spot: String::new(),
            asks: false,
            day: Day::today(),
            time: String::new(),
            poll: None,
            wrong: String::new(),
            jobs: Jobs::new(ctx),
            menu: None,
            card_for: None,
            peek: Peek {
                who: 0,
                url: String::new(),
                since: 0.0,
                asked: false,
                found: None,
                image: None,
                not: String::new(),
                open: Spring::new(0.0),
                on: shell.settings.read("look at links").unwrap_or(true),
            },
        }
    }

    pub fn clear(&mut self) {
        self.form.panel.close();
        (self.menu, self.card_for, self.poll) = (None, None, None);
        self.peek.url.clear();
        self.peek.found = None;
        self.peek.open.set(0.0);
    }
}

/// Where a place is, from "52.5, 13.4" or the address of a map.
pub fn spot(text: &str) -> Option<(f64, f64)> {
    let both = |a: &str, b: &str| {
        let (a, b) = (a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?);
        (a.abs() <= 90.0 && b.abs() <= 180.0).then_some((a, b))
    };
    let number = |t: &str| t.chars().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | '-')).collect::<String>();
    let after = |key: &str| text.split_once(key).map(|t| number(t.1));
    let text = text.trim();
    if let (Some(a), Some(b)) = (after("mlat="), after("mlon=")) {
        return both(&a, &b);
    }
    for key in ["@", "q=", "ll=", "query=", "geo:"] {
        for (at, _) in text.match_indices(key) {
            let rest = text[at + key.len()..].replace("%2C", ",");
            if let Some((a, b)) = rest.split_once(',')
                && let Some(p) = both(a, &number(b.trim()))
            {
                return Some(p);
            }
        }
    }
    if text.contains("://") {
        return None;
    }
    // "52,5 13,4", "52.5 N 13.4 E" and "52.5, 13.4"
    let split: Vec<&str> = if text.contains(", ") || text.matches(',').count() == 1 && text.contains('.') { text.split(',').collect() } else { text.split_whitespace().collect() };
    let [a, b] = split.as_slice() else { return None };
    both(&a.replace(',', "."), &b.replace(',', "."))
}

/// This hour of this day here, in milliseconds since 1970.
pub fn moment_of(day: Day, hour: u32, minute: u32) -> i64 {
    let want = (day.0 as i64 * 1440 + hour as i64 * 60 + minute as i64) * 60;
    let shown = |t: i64| {
        let m = talk::moment(t * 1000);
        let (h, min, _) = glass_kit::dates::clock_of(m);
        (Day::of_time(m).0 as i64 * 1440 + h as i64 * 60 + min as i64) * 60
    };
    // Twice, for days on which the clocks are changed.
    let t = want - (shown(want) - want);
    (t + want - shown(t)) * 1000
}

/// "18:30", "7.05" or "9".
fn hour(text: &str) -> Option<(u32, u32)> {
    let text = text.trim();
    let (h, m) = text.split_once([':', '.']).unwrap_or((text, "0"));
    let (h, m) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
    (h < 24 && m < 60).then_some((h, m))
}

/// Times that are easy to say.
fn soon(now: i64) -> Vec<(String, i64)> {
    let t = talk::moment(now);
    let (day, (h, _, _)) = (Day::of_time(t), glass_kit::dates::clock_of(t));
    let mut out = vec![(format!("In an hour, {}", talk::clock(talk::moment(now + 3_600_000))), now + 3_600_000)];
    if h < 18 {
        out.push(("This evening, 20:00".into(), moment_of(day, 20, 0)));
    }
    out.push(("Tomorrow, 8:00".into(), moment_of(day + 1, 8, 0)));
    let monday = (1..=7).map(|n| day + n).find(|d| WEEKDAYS[d.weekday()] == "Monday").unwrap_or(day + 7);
    if monday != day + 1 {
        out.push(("Monday, 8:00".into(), moment_of(monday, 8, 0)));
    }
    out
}

/// "Goes out tomorrow, 8:00"
pub fn due_word(due: i64) -> String {
    let t = talk::moment(due);
    let day = Day::of_time(t).words();
    let day = if day == "Today" || day == "Tomorrow" { day.to_lowercase() } else { day };
    format!("Scheduled for {day}, {}", talk::clock(t))
}

impl Pools {
    // ----- the menu beside the field -----

    pub(super) fn attach_open(&mut self, k: usize, r: Response) {
        self.make.menu = Some((k, Response { id: Id::new("attach menu"), secondary_clicked: true, ..r }));
    }

    pub(super) fn attach_menu(&mut self, ctx: &mut Context, shell: &mut Shell) {
        let Some((k, on)) = self.make.menu.clone() else { return };
        let mut items = vec![(Icon::Photo, "Photo, video or file"), (Icon::Camera, "Video message"), (Icon::Chart, "Poll"), (Icon::User, "Contact"), (Icon::Pin, "Location")];
        if self.chats.get(k).is_some_and(|c| !c.row.draft.trim().is_empty()) {
            items.push((Icon::Clock, "Send this later"));
        }
        let mut act = "";
        context_menu(ctx, &on, 220.0, |ui| {
            for (icon, name) in items {
                if ui.add(MenuItem::new(name).icon(icon)).clicked {
                    act = name;
                }
            }
        });
        if let Some(m) = &mut self.make.menu {
            m.1.secondary_clicked = false;
        }
        if act.is_empty() || k >= self.chats.len() {
            return;
        }
        ctx.set_popup(on.id.with("ctx"), false);
        ctx.request_repaint();
        let home = on.rect;
        match act {
            "Photo, video or file" => self.attach(shell, k),
            "Video message" => self.round_open(ctx, k, home),
            "Contact" => {
                self.pick_open(home, Vec::new());
                self.pick_rows.retain(|r| !r.id.ends_with("@g.us") && !self.chats.iter().any(|c| c.group() && c.row.id == r.id));
                self.make.card_for = Some(k);
            }
            "Poll" => {
                self.make_open(What::Poll, k, home);
                // The answers of the poll before are not there at once again.
                for n in 2..OPTIONS {
                    ctx.set(Id::new(("poll answer", n)), Spring::new(0.0));
                }
            }
            "Location" => self.make_open(What::Place, k, home),
            _ => self.make_open(What::Later, k, home),
        }
    }

    fn make_open(&mut self, what: What, k: usize, home: Rect) {
        let m = &mut self.make;
        (m.what, m.who, m.focus) = (what, k, true);
        m.title.clear();
        m.wrong.clear();
        m.spot.clear();
        m.options = vec![String::new(); 2];
        (m.many, m.quiz, m.right, m.asks) = (false, false, 0, false);
        m.day = Day::today() + 1;
        m.time = "9:00".into();
        m.form.open(home);
        self.dirty = true;
    }

    pub(super) fn later_open(&mut self, k: usize, home: Rect) {
        self.make_open(What::Later, k, home);
    }

    pub(super) fn name_open(&mut self, k: usize, home: Rect) {
        self.make_open(What::Name, k, home);
        let id = self.chats[k].row.id.clone();
        if let Some(p) = self.people.get(&id) {
            self.make.title = if p.name.is_empty() { p.push.clone() } else { p.name.clone() };
        }
    }

    pub(super) fn votes_open(&mut self, ctx: &Context, k: usize, m: Message) {
        let at = ctx.input.pointer.unwrap_or(self.flow.blobs[k].head());
        self.make_open(What::Votes, k, Rect::from_center_size(at, Vec2::splat(30.0)));
        self.make.poll = Some(m);
    }

    pub(super) fn make_page(&mut self, ctx: &mut Context, shell: &mut Shell) {
        for Got::Here(r) in self.make.jobs.done() {
            self.make.asks = false;
            match r {
                Ok((a, b)) => {
                    self.make.spot = format!("{a:.5}, {b:.5}");
                    self.make.wrong.clear();
                }
                Err(e) => self.make.wrong = e,
            }
            ctx.request_repaint();
        }
        if !self.make.form.panel.there() || self.make.who >= self.chats.len() {
            return;
        }
        let k = self.make.who;
        let mut form = std::mem::take(&mut self.make.form);
        let at = match self.make.what {
            What::Votes | What::Name => At::Middle,
            _ => At::Above(vec2(self.flow.blobs[k].card().center().x, self.flow.blobs[k].card().max.y - 70.0)),
        };
        let (title, wide) = match self.make.what {
            What::Poll => ("Poll", 400.0),
            What::Place => ("Location", 380.0),
            What::Later => ("Send later", 340.0),
            What::Votes => ("Votes", 380.0),
            What::Name => ("Contact", 360.0),
        };
        let mut done = false;
        let what = self.make.what;
        form.show(ctx, shell, "make", title, wide, at, what == What::Poll, |ui, shell| {
            done = match what {
                What::Poll => self.poll_form(ui, k),
                What::Place => self.place_form(ui, k),
                What::Later => self.later_form(ui, shell, k),
                What::Votes => self.votes_form(ui),
                What::Name => self.name_form(ui, shell, k),
            };
        });
        if done {
            form.panel.close();
            self.write = Some(k);
            ctx.request_repaint();
        }
        self.make.form = form;
    }

    fn wrong(&self, ui: &mut Ui) {
        if !self.make.wrong.is_empty() {
            ui.styled_text(&self.make.wrong, TextStyle::new(13.0).wrap(ui.available_width()), Color::hex(0xffb3a8));
        }
    }

    // ----- polls -----

    fn poll_form(&mut self, ui: &mut Ui, k: usize) -> bool {
        let m = &mut self.make;
        form::field(ui, "question", &mut m.title, "Question", 2, &mut m.focus);
        ui.space(2.0);
        let hints = ["First answer", "Second answer", "Add an answer"];
        let keys = ["o0", "o1", "o2", "o3", "o4", "o5", "o6", "o7", "o8", "o9", "o10", "o11"];
        let last = m.options.len() - 1;
        for n in 0..m.options.len() {
            let y = ui.next_pos().y;
            let w = ui.available_width();
            let quiz = m.quiz;
            let left = if quiz { 36.0 } else { 0.0 };
            let line = Rect::from_min_size(vec2(ui.next_pos().x + left, y), vec2(w - left, 42.0));
            // Another answer fades in when it comes; the first two are simply there.
            let id = Id::new(("poll answer", n));
            if n > 1 && ui.ctx.try_get::<Spring>(id).is_none() {
                ui.ctx.set(id, Spring::new(0.0));
            }
            let seen = ui.ctx.animate_bool(id, true, Tuning::SMOOTH).clamp(0.0, 1.0);
            let all = ui.opacity;
            ui.opacity *= seen;
            let text = &mut m.options[n];
            ui.in_rect(("option", n), line, |ui| form::line(ui, keys[n], text, hints[n.min(2)], &mut false));
            if quiz {
                let at = vec2(line.min.x - 22.0, y + 21.0);
                let on = m.right == n;
                if tap(ui, Id::new(("right one", n)), at, 28.0, if on { Icon::Check } else { Icon::Ring }, &format!("Answer {} is right", n + 1), Color::white(if on { 0.3 } else { 0.0 }), Color::white(if on { 1.0 } else { 0.5 })) {
                    m.right = n;
                }
            }
            ui.allocate(vec2(w, 42.0));
            ui.opacity = all;
        }
        // There is always an empty one left.
        if !m.options[last].trim().is_empty() && m.options.len() < OPTIONS {
            m.options.push(String::new());
        }
        ui.space(2.0);
        let quiz = m.quiz;
        if !quiz {
            form::switch(ui, &mut m.many, "Allow several answers", "");
        }
        form::switch(ui, &mut m.quiz, "Quiz", "One answer is right. People see it after they vote.");
        self.wrong(ui);
        if !form::main(ui, "Send the poll", true) {
            return false;
        }
        let m = &mut self.make;
        let right = m.options.get(m.right).filter(|_| m.quiz).map(|o| o.trim().to_string());
        let mut options: Vec<String> = m.options.iter().map(|o| o.trim().to_string()).filter(|o| !o.is_empty()).collect();
        let mut seen = std::collections::HashSet::new();
        options.retain(|o| seen.insert(o.clone()));
        if m.title.trim().is_empty() {
            m.wrong = "Write a question first".into();
        } else if options.len() < 2 {
            m.wrong = "Add at least two different answers".into();
        } else if right.as_ref().is_some_and(|r| r.is_empty()) {
            m.wrong = "Choose the right answer".into();
        } else {
            let right = right.and_then(|r| options.iter().position(|o| *o == r));
            let most = if m.many && !m.quiz { 0 } else { 1 };
            let detail = m.title.trim().to_string();
            let by = self.me();
            self.send_piece(ui.ctx, k, Kind::Poll, detail, More::Poll { options, most, right, by });
            return true;
        }
        false
    }

    /// A message without words and without a file.
    fn send_piece(&mut self, ctx: &mut Context, k: usize, kind: Kind, detail: String, more: More) {
        let q = &self.quotes[k];
        let to = (q.on && !q.edit).then(|| q.m.clone());
        if to.is_some() {
            self.quote_off(k);
        }
        let m = Message { kind, detail, more, quote: to.as_ref().map(super::people::quote), ..self.mine(k) };
        self.ask(Ask::Send { message: m.clone(), answers: to.map(|t| (t.chat, t.id)) });
        self.came(ctx, m);
        self.scroll[k].0 = 0.0;
        self.answer_later(ctx, k);
    }

    pub(super) fn vote(&mut self, k: usize, i: usize, picks: Vec<usize>) {
        let me = self.me();
        let m = &mut self.chats[k].messages[i].m;
        m.votes.retain(|v| v.who != me);
        if !picks.is_empty() {
            m.votes.push(Vote { who: me, picks: picks.clone(), time: talk::now() });
        }
        let (chat, id) = (m.chat.clone(), m.id.clone());
        self.ask(Ask::Vote { chat, id, picks });
    }

    fn votes_form(&mut self, ui: &mut Ui) -> bool {
        let Some(m) = &self.make.poll else { return true };
        // As it is now, not as it was when this opened.
        let m = self.chat_of(&m.chat).and_then(|k| self.chats[k].find(&m.id).map(|i| self.chats[k].messages[i].m.clone())).unwrap_or(m.clone());
        let More::Poll { options, right, .. } = &m.more else { return true };
        ui.styled_text(&m.detail, TextStyle::new(15.0).weight(Weight::Semibold).wrap(ui.available_width()), Color::WHITE);
        for (n, o) in options.iter().enumerate() {
            let who: Vec<&Vote> = m.votes.iter().filter(|v| v.picks.contains(&n)).collect();
            let right = if *right == Some(n) { ", right" } else { "" };
            form::head(ui, &format!("{o}: {}{right}", many(m.chose(n) as u64)));
            // In a channel nobody is named.
            for v in who.into_iter().filter(|v| !v.who.is_empty()) {
                let (name, time) = (self.name_of(&v.who), talk::moment(v.time));
                let letter: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
                let when = format!("{}, {}", Day::of_time(time).words(), talk::clock(time));
                form::row(ui, Id::new(("voter", n, &v.who)), Pic::Face(self.color(&v.who), &letter, self.images.get(&v.who).copied()), &name, &when, End::No);
            }
        }
        false
    }

    // ----- places -----

    fn place_form(&mut self, ui: &mut Ui, k: usize) -> bool {
        let m = &mut self.make;
        form::words(ui, "Paste a map link, or coordinates such as 52.5163, 13.3777.");
        let r = form::line(ui, "spot", &mut m.spot, "Map link or coordinates", &mut m.focus);
        if r.changed {
            m.wrong.clear();
        }
        form::line(ui, "place name", &mut m.title, "Name of the place (optional)", &mut false);
        let here = if m.asks { "Finding your location…" } else { "Your location" };
        if form::other(ui, here) && !m.asks {
            m.wrong.clear();
            if self.made_up {
                m.spot = "47.42310, 9.37420".into();
            } else {
                m.asks = true;
                m.jobs.run(|| Got::Here(glass_kit::win::where_am_i()));
            }
        }
        self.wrong(ui);
        let found = spot(&self.make.spot);
        if form::main(ui, "Send the location", found.is_some()) {
            let (lat, long) = found.expect("looked at just now");
            let name = self.make.title.trim().to_string();
            self.send_piece(ui.ctx, k, Kind::Place, String::new(), More::Place { lat, long, name, address: String::new(), live: false, picture: Vec::new() });
            return true;
        }
        false
    }

    // ----- contacts -----

    /// Somebody was picked, to send who they are.
    pub(super) fn send_card(&mut self, ctx: &mut Context, shell: &mut Shell, k: usize, who: &str) {
        let Some(p) = self.people.get(who).filter(|p| !p.phone.is_empty()) else {
            return shell.say("This contact has no phone number");
        };
        let card = Card { name: p.title(), phones: vec![p.phone.clone()] };
        self.send_piece(ctx, k, Kind::Contact, card.name.clone(), More::Cards(vec![card]));
    }

    /// Writes to somebody whose number was sent.
    pub(super) fn card_talk(&mut self, ctx: &mut Context, shell: &mut Shell, card: Card, phone: String) {
        let known = self.people.values().find(|p| p.phone == phone).map(|p| p.id.clone());
        if let Some(id) = known {
            let k = self.chat_or_new(&id);
            self.open(ctx, shell, k);
            self.write = Some(k);
            return;
        }
        let at = ctx.input.pointer.unwrap_or(shell.body.center());
        self.pick_open(Rect::from_center_size(at, Vec2::splat(34.0)), Vec::new());
        self.pick.look_for(&phone);
        self.lookup = if self.made_up { Lookup::Nobody } else { Lookup::Asking };
        self.looked_up = phone.clone();
        self.ask(Ask::Lookup(phone));
        let _ = card;
    }

    fn name_form(&mut self, ui: &mut Ui, shell: &mut Shell, k: usize) -> bool {
        let id = self.chats[k].row.id.clone();
        let known = self.people.get(&id).is_some_and(|p| !p.name.is_empty());
        let m = &mut self.make;
        form::line(ui, "contact name", &mut m.title, "Name", &mut m.focus);
        form::words(ui, "Also saved to your WhatsApp contacts on your phone.");
        let enter = ui.ctx.input.key(Key::Enter);
        let name = self.make.title.trim().to_string();
        if (form::main(ui, if known { "Save" } else { "Add to contacts" }, !name.is_empty()) || enter) && !name.is_empty() {
            self.rename(shell, &id, Some(name));
            return true;
        }
        if known && form::bad(ui, "Remove from contacts") {
            self.rename(shell, &id, None);
            return true;
        }
        false
    }

    fn rename(&mut self, shell: &mut Shell, id: &str, name: Option<String>) {
        let p = self.people.entry(id.into()).or_insert_with(|| Person { id: id.into(), ..Default::default() });
        p.name = name.clone().unwrap_or_default();
        shell.say(if name.is_some() { "Saved" } else { "Removed from your contacts" });
        self.ask(Ask::Contact { who: id.into(), name });
        for k in 0..self.chats.len() {
            self.refresh(k);
        }
    }

    // ----- later -----

    fn later_form(&mut self, ui: &mut Ui, shell: &mut Shell, k: usize) -> bool {
        let mut due = None;
        let says = self.chats[k].row.draft.trim().to_string();
        if says.is_empty() {
            form::words(ui, "Write something first.");
            return false;
        }
        for (name, t) in soon(talk::now()) {
            if form::row(ui, Id::new(("soon", &name)), Pic::Icon(Icon::Clock), &name, "", End::No).clicked {
                due = Some(t);
            }
        }
        form::head(ui, "Another time");
        let at = ui.next_pos();
        let w = ui.available_width();
        let r = ui.allocate(vec2(w, 42.0));
        let m = &mut self.make;
        let today = Day::today();
        if tap(ui, Id::new("day before"), vec2(at.x + 15.0, r.center().y), 30.0, Icon::ChevronLeft, "The day before", Color::white(0.12), Color::WHITE) && m.day > today {
            m.day = m.day - 1;
        }
        if tap(ui, Id::new("day after"), vec2(at.x + 185.0, r.center().y), 30.0, Icon::ChevronRight, "The day after", Color::white(0.12), Color::WHITE) {
            m.day = m.day + 1;
        }
        let l = fit(ui, &m.day.words(), &TextStyle::new(14.0), 130.0);
        ui.painter().text(vec2(at.x + 100.0 - l.size.x * 0.5, r.center().y - l.size.y * 0.5), &l, Color::WHITE);
        let place = Rect { min: vec2(at.x + 212.0, r.min.y), max: r.max };
        let mut no = false;
        ui.in_rect("later time", place, |ui| form::line(ui, "later time", &mut m.time, "9:00", &mut no));
        self.wrong(ui);
        if form::main(ui, "Schedule", true) {
            match hour(&self.make.time) {
                Some((h, min)) => due = Some(moment_of(self.make.day, h, min)),
                None => self.make.wrong = "Enter the time like 18:30".into(),
            }
        }
        let Some(due) = due else { return false };
        if due < talk::now() + 60_000 {
            self.make.wrong = "That time is already over".into();
            return false;
        }
        self.send_at(ui.ctx, k, due);
        shell.say(due_word(due));
        true
    }

    /// Takes a message back that would go out later. What it says comes back.
    pub(super) fn not_later(&mut self, k: usize, m: &Message) {
        if self.chats[k].row.draft.trim().is_empty() {
            self.chats[k].row.draft = m.text.clone();
            self.write = Some(k);
        }
        if let Some(i) = self.chats[k].find(&m.id) {
            self.take_out(k, i);
        }
        self.ask(Ask::NotLater { chat: m.chat.clone(), id: m.id.clone() });
    }

    // ----- addresses -----

    /// How much room what is behind an address takes above the field.
    pub(super) fn peek_room(&self, k: usize) -> f32 {
        if self.make.peek.who == k { PEEK * self.make.peek.open.value.max(0.0) } else { 0.0 }
    }

    /// In every frame.
    pub(super) fn peek_on(&mut self, ctx: &mut Context) {
        let p = &self.make.peek;
        let k = if p.open.value > 0.01 && p.found.is_some() { Some(p.who) } else { None };
        let k = self.typing.or(k).filter(|k| *k < self.chats.len());
        let url = k.filter(|k| self.make.peek.on && !(self.quotes[*k].on && self.quotes[*k].edit)).and_then(|k| crate::link::extra::address(&self.chats[k].row.draft)).map(String::from).unwrap_or_default();
        let p = &mut self.make.peek;
        if let Some(k) = k
            && (p.url != url || p.who != k)
        {
            if p.who != k {
                p.open.set(0.0);
            }
            (p.who, p.url, p.since, p.asked) = (k, url, ctx.time, false);
            if p.url.is_empty() {
                // It stays while it goes away.
                p.asked = true;
            } else {
                p.found = None;
            }
        }
        let wants = !p.url.is_empty() && p.url != p.not;
        let mut ask = None;
        if wants && !p.asked {
            let left = p.since + RESTS - ctx.time;
            if left > 0.0 {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
            } else {
                p.asked = true;
                ask = Some(p.url.clone());
            }
        }
        let there = wants && p.found.is_some();
        if p.open.step(there as u8 as f32, ctx.tuning(Tuning::new(0.3, 0.9)), ctx.dt) {
            ctx.request_repaint();
        }
        if p.image.is_none()
            && let Some(More::Link { picture, .. }) = &p.found
            && let Ok(i) = glass_kit::image::load_from_memory(picture)
        {
            let i = i.thumbnail(200, 200).to_rgba8();
            p.image = Some((ctx.add_image(i.width(), i.height(), i.as_raw().clone()), i.width() as f32 / i.height().max(1) as f32));
        }
        if let Some(url) = ask {
            if self.made_up {
                let found = url.contains("example.com").then(|| More::Link { url: url.clone(), title: "The north wall".into(), about: "Fourteen routes, sun until four".into(), picture: Vec::new() });
                self.peeked(&url, found);
                ctx.request_repaint();
            } else {
                self.ask(Ask::Peek(url));
            }
        }
    }

    pub(super) fn peeked(&mut self, url: &str, found: Option<More>) {
        let p = &mut self.make.peek;
        if p.url == url {
            (p.found, self.trash) = (found, std::mem::take(&mut self.trash).into_iter().chain(p.image.take().map(|i| i.0)).collect());
        }
    }

    /// What goes along with a message that has this text.
    pub(super) fn peek_take(&mut self, k: usize, text: &str) -> More {
        let p = &mut self.make.peek;
        let fits = p.who == k && p.on && p.url != p.not && crate::link::extra::address(text) == Some(p.url.as_str());
        p.not.clear();
        if fits { p.found.clone().unwrap_or_default() } else { More::None }
    }

    /// Above the words in the field.
    pub(super) fn peek_bar(&mut self, ui: &mut Ui, r: Rect, k: usize) {
        let p = &mut self.make.peek;
        let t = p.open.value;
        if p.who != k || t < 0.01 {
            return;
        }
        let Some(More::Link { url, title, about, .. }) = &p.found else { return };
        let seen = ((t - 0.4) * 1.7).clamp(0.0, 1.0);
        let old = ui.opacity;
        ui.opacity *= seen;
        let r = Rect { min: r.min + vec2(8.0, 6.0), max: r.max - vec2(8.0, 2.0) };
        ui.painter().fill(r, 13.0, Color::white(0.10));
        let mut x = r.min.x + 12.0;
        if let Some((i, shape)) = p.image {
            let f = Rect::from_min_size(r.min + vec2(5.0, 5.0), Vec2::splat(r.height() - 10.0));
            ui.painter().image(f, 9.0, i, cover(shape, f), Color::WHITE);
            x = f.max.x + 10.0;
        }
        let w = r.max.x - x - 34.0;
        let a = fit(ui, title, &TextStyle::new(13.0).weight(Weight::Semibold), w);
        let b = fit(ui, if about.is_empty() { url } else { about }, &TextStyle::new(12.0), w);
        let mut q = ui.painter();
        q.text(vec2(x, r.center().y - 18.0), &a, Color::WHITE);
        q.text(vec2(x, r.center().y + 1.0), &b, Color::white(0.74));
        if tap(ui, Id::new(("no peek", k)), vec2(r.max.x - 18.0, r.center().y), 26.0, Icon::Close, "Send without preview", Color::TRANSPARENT, Color::WHITE) {
            p.not = p.url.clone();
            ui.ctx.request_repaint();
        }
        ui.opacity = old;
    }

    /// Words that go out now, or at `due`.
    pub(super) fn send_at(&mut self, ctx: &mut Context, k: usize, due: i64) {
        let text = std::mem::take(&mut self.chats[k].row.draft);
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        self.mention.close();
        let more = self.peek_take(k, text);
        let q = &mut self.quotes[k];
        let to = std::mem::take(&mut q.on).then(|| q.m.clone());
        let m = Message {
            text: text.into(),
            quote: to.as_ref().map(super::people::quote),
            mentions: self.mentions(k, text),
            more,
            due,
            status: if self.made_up && due == 0 { Status::Sent } else { Status::Waiting },
            ..self.mine(k)
        };
        self.wrote(k, false, ctx.time);
        self.ask(Ask::Send { message: m.clone(), answers: to.map(|t| (t.chat, t.id)) });
        self.came(ctx, m);
        self.scroll[k].0 = 0.0;
        if due == 0 {
            self.answer_later(ctx, k);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_in_many_forms() {
        for (text, want) in [
            ("52.5163, 13.3777", Some((52.5163, 13.3777))),
            ("52,5163 13,3777", Some((52.5163, 13.3777))),
            ("-33.86,151.2", Some((-33.86, 151.2))),
            ("https://www.google.com/maps/place/X/@48.8584,2.2945,17z/data", Some((48.8584, 2.2945))),
            ("https://maps.google.com/?q=48.8584,2.2945", Some((48.8584, 2.2945))),
            ("https://www.openstreetmap.org/?mlat=47.1&mlon=8.5#map=16/47/8", Some((47.1, 8.5))),
            ("https://example.com/a", None),
            ("91, 10", None),
            ("the old pier", None),
            ("", None),
        ] {
            assert_eq!(spot(text), want, "{text}");
        }
    }

    #[test]
    fn times_here() {
        assert_eq!([hour("18:30"), hour("7.05"), hour("9"), hour("24:00"), hour("x")], [Some((18, 30)), Some((7, 5)), Some((9, 0)), None, None]);
        for n in 0..400 {
            let day = Day::today() + n;
            let t = talk::moment(moment_of(day, 9, 15));
            assert_eq!((Day::of_time(t), talk::clock(t).as_str()), (day, "9:15"));
        }
        let now = talk::now();
        assert!(soon(now).iter().all(|s| s.1 > now));
    }
}
