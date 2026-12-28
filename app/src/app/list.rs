//! Messages in a panel at the side: the ones that say what was searched, the
//! starred ones, or what one chat has: its photos and files, its links, its
//! stars, or the messages that say some words. A click goes to where the
//! message was said.

use glass_kit::prelude::*;
use glass_kit::rust_glass::widgets::scroll::set_scroll_offset;

use super::panel::Panel;
use super::people::{INK, MILK};
use super::talk::{self, Have, Older};
use super::{Pools, tap};
use crate::model::{Kind, Message, PersonId};

#[derive(Clone, PartialEq, Debug)]
pub enum What {
    Text(String),
    Starred,
    /// Of this chat.
    Files(PersonId),
    /// Of this chat, the messages that have a link in their words.
    Links(PersonId),
    /// Of this chat, what is starred.
    StarredIn(PersonId),
    /// These words, in this chat only.
    In(PersonId, String),
}

/// More than that nobody reads through.
const MOST: usize = 80;
const LINE: f32 = 62.0;
const LIST: &str = "message rows";

#[derive(Default)]
pub struct List {
    pub panel: Panel,
    what: Option<What>,
    hits: Vec<Message>,
    /// They are being read.
    waits: bool,
    /// Back to the top.
    anew: bool,
    home: Rect,
    /// The message to go to: its chat and its id.
    goal: Option<(PersonId, String)>,
    /// It is lit for a moment, so it is seen.
    lit: Option<(String, Spring)>,
    /// The words in the field of a chat. While there are some, no pill is lit.
    text: String,
    /// Which of the three things of a chat is looked at while the field is empty.
    pick: usize,
    /// The field wants the keyboard, once.
    focus: bool,
    /// The question the rows that are there are the answer to.
    done: Option<What>,
}

impl List {
    pub fn on(&self) -> bool {
        self.panel.on
    }
    pub fn close(&mut self) {
        self.panel.close();
        // `done` stays: on its way out the panel keeps what it had.
        self.what = None;
    }
    /// Whether one of the messages that were found is from this chat.
    pub fn has(&self, chat: &str) -> bool {
        self.panel.on && matches!(self.what, Some(What::Text(_))) && self.hits.iter().any(|m| m.chat == chat)
    }
    /// How much this message is lit because it was looked for.
    pub fn glow(&self, id: &str) -> f32 {
        self.lit.as_ref().filter(|l| l.0 == id).map_or(0.0, |l| l.1.value.clamp(0.0, 1.0))
    }
    /// What was asked for is here, unless something else is wanted by now.
    pub fn came(&mut self, what: What, list: Vec<Message>) {
        if self.what.as_ref() != Some(&what) {
            return;
        }
        self.waits = false;
        // While somebody types, a panel with nothing in it is only in the way.
        if let What::Text(_) = what {
            if list.is_empty() {
                self.panel.close();
                return;
            } else if !self.panel.on {
                self.panel.open(self.home);
            }
        }
        // Back to the top only when the question is another one.
        self.anew = self.done.as_ref() != Some(&what);
        self.done = Some(what);
        self.hits = list;
    }
}

/// Whether the words have a link in them.
fn has_link(text: &str) -> bool {
    let low = text.to_lowercase();
    low.contains("http://") || low.contains("https://") || low.contains("www.")
}

/// The three things of one chat, side by side. Returns the one that was clicked.
fn pills(ui: &mut Ui, r: Rect, lit: Option<usize>) -> Option<usize> {
    const NAMES: [&str; 3] = ["Photos and files", "Links", "Starred"];
    let mut hit = None;
    let mut x = r.min.x;
    for (n, name) in NAMES.iter().enumerate() {
        let l = ui.layout_text(name, &TextStyle::new(13.0).weight(Weight::Medium));
        let p = Rect { min: vec2(x, r.min.y), max: vec2(x + l.size.x + 24.0, r.max.y) };
        x = p.max.x + 7.0;
        let id = Id::new(("messages pill", n));
        let press = ui.interact(id, p, Sense::Click);
        ui.ctx.focusable(id);
        if let Some(a) = ui.access(id, Role::Button, p) {
            a.label(*name);
            a.toggled(lit == Some(n));
        }
        if press.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        let on = ui.ctx.animate_bool(id.with("on"), lit == Some(n), Tuning::SNAP).clamp(0.0, 1.0);
        let over = ui.ctx.animate_bool(id.with("over"), press.hovered || ui.ctx.shows_focus(id), Tuning::SNAP);
        let mut q = ui.painter();
        q.fill(p, Corner::Capsule, Color::white(0.13 + 0.09 * over).lerp(MILK, on));
        q.text_centered(p, &l, Color::WHITE.lerp(INK, on), 1.0);
        if press.clicked {
            hit = Some(n);
        }
    }
    hit
}

/// The question of one pill: the photos and files of a chat, its links, or
/// what is starred in it.
fn pill_what(n: usize, chat: &PersonId) -> What {
    match n {
        1 => What::Links(chat.clone()),
        2 => What::StarredIn(chat.clone()),
        _ => What::Files(chat.clone()),
    }
}

/// The part of a long text that starts shortly before what was searched.
fn snippet(text: &str, needle: &str) -> String {
    let low: Vec<char> = text.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect();
    let want: Vec<char> = needle.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect();
    let at = if want.is_empty() { None } else { low.windows(want.len()).position(|w| w == want) };
    match at {
        Some(at) if at > 26 => {
            // Begins with a whole word.
            let from = (at - 18..at).find(|i| low[*i] == ' ').map_or(at, |i| i + 1);
            format!("…{}", text.chars().skip(from).collect::<String>())
        }
        _ => text.to_string(),
    }
}

/// "9:05" for today, "Yesterday", or the date.
fn when(ms: i64) -> String {
    let t = talk::moment(ms);
    let day = Day::of_time(t);
    if day == Day::today() { talk::clock(t) } else { day.words() }
}

impl Pools {
    pub(super) fn list_open(&mut self, what: What, home: Rect) {
        let typed = matches!(what, What::Text(_));
        self.list.home = home;
        self.list.panel.free = !matches!(what, What::Files(_));
        self.list.what = Some(what.clone());
        self.list.waits = true;
        // The field and the pills of a chat begin anew.
        self.list.focus = false;
        self.list.text = match &what {
            What::In(_, t) => t.clone(),
            _ => String::new(),
        };
        self.list.pick = match &what {
            What::Links(_) => 1,
            What::StarredIn(_) => 2,
            _ => 0,
        };
        if !typed {
            self.list.hits.clear();
            self.list.done = None;
            self.list.panel.open(home);
        }
        if self.made_up {
            let hits = self.in_window(&what);
            self.list.came(what, hits);
        } else {
            self.look_up(what);
        }
        self.dirty = true;
    }

    /// The panel of one chat, its field ready to be typed in.
    pub(super) fn chat_list_open(&mut self, chat: PersonId, home: Rect) {
        self.list_open(What::Files(chat), home);
        self.list.focus = true;
    }

    /// Another question about the same chat: the panel keeps its place and its
    /// rows until the new ones come.
    pub(super) fn list_ask(&mut self, what: What) {
        if self.list.what.as_ref() == Some(&what) {
            return;
        }
        self.list.what = Some(what.clone());
        self.list.waits = true;
        if self.made_up {
            let hits = self.in_window(&what);
            self.list.came(what, hits);
        } else {
            self.look_up(what);
        }
        self.dirty = true;
    }

    /// The made-up people are on no disk.
    fn in_window(&self, what: &What) -> Vec<Message> {
        let all = self.chats.iter().flat_map(|c| &c.messages).filter(|m| m.kind != Kind::Deleted);
        let mut out: Vec<Message> = all
            .filter(|m| match what {
                What::Text(t) => m.text.to_lowercase().contains(&t.to_lowercase()) || m.detail.to_lowercase().contains(&t.to_lowercase()),
                What::Starred => m.starred,
                What::Files(chat) => m.chat == *chat && matches!(m.kind, Kind::Photo | Kind::Video | Kind::File),
                What::Links(chat) => m.chat == *chat && has_link(&m.text),
                What::StarredIn(chat) => m.chat == *chat && m.starred,
                What::In(chat, t) => m.chat == *chat && (m.text.to_lowercase().contains(&t.to_lowercase()) || m.detail.to_lowercase().contains(&t.to_lowercase())),
            })
            .map(|m| m.m.clone())
            .collect();
        out.sort_by_key(|m| std::cmp::Reverse(m.time));
        out.truncate(MOST);
        out
    }

    /// The message that is looked for, if it is in this chat and here by now.
    pub(super) fn goal_in(&mut self, k: usize) -> Option<usize> {
        let (chat, id) = self.list.goal.as_ref()?;
        if *chat != self.chats[k].row.id {
            return None;
        }
        let i = self.chats[k].find(id)?;
        let (_, id) = self.list.goal.take()?;
        self.list.lit = Some((id, Spring::new(1.6)));
        Some(i)
    }

    pub fn go_to(&mut self, ctx: &mut Context, shell: &mut Shell, chat: &str, id: &str) {
        let k = self.chat_or_new(chat);
        self.list.goal = Some((chat.into(), id.into()));
        self.open(ctx, shell, k);
        self.find_close();
        ctx.request_repaint();
    }

    pub(super) fn list(&mut self, ctx: &mut Context, shell: &mut Shell) {
        // Older messages are read until the one that is looked for is there.
        if let Some((chat, id)) = self.list.goal.clone() {
            match self.chat_of(&chat) {
                Some(k) if self.chats[k].have == Have::Newest && self.chats[k].find(&id).is_none() => match self.chats[k].older {
                    Older::Maybe => self.want_older(k, ctx.time),
                    Older::Reading => {}
                    _ => {
                        self.list.goal = None;
                        shell.say("This message is no longer on this PC");
                    }
                },
                Some(_) => {}
                None => self.list.goal = None,
            }
        }
        if let Some((_, s)) = &mut self.list.lit {
            if s.step(0.0, Tuning::new(1.5, 1.0), ctx.dt) {
                ctx.request_repaint();
            } else {
                self.list.lit = None;
            }
        }
        if !self.list.panel.there() {
            return;
        }
        let b = shell.body;
        let tall = (b.height() - 74.0 - 92.0).clamp(240.0, 600.0);
        let target = Rect { min: vec2(b.max.x - 420.0, b.max.y - 92.0 - tall), max: vec2(b.max.x - 20.0, b.max.y - 92.0) };
        let asked = self.list.what.clone().or(self.list.done.clone());
        // The rows are the answer to the question before until the new ones come.
        let answered = self.list.done.clone().or(asked.clone());
        // The chat these are of, if they are of one chat.
        let chat = match &asked {
            Some(What::Files(c) | What::Links(c) | What::StarredIn(c) | What::In(c, _)) => Some(c.clone()),
            _ => None,
        };
        let named = chat.as_ref().map_or(String::new(), |c| self.title_of(c));
        // Everything the lines say, before the panel is borrowed.
        let (title, needle, nothing) = match &asked {
            Some(What::Text(t)) => ("Messages".to_string(), t.clone(), "No messages found".to_string()),
            Some(What::Starred) => ("Starred messages".into(), String::new(), "No starred messages yet. Right-click a message to star it.".to_string()),
            Some(What::Files(_)) => (named.clone(), String::new(), "No photos or files here yet".to_string()),
            Some(What::Links(_)) => (named.clone(), String::new(), "No links here yet".to_string()),
            Some(What::StarredIn(_)) => (named.clone(), String::new(), "No starred messages in this chat yet".to_string()),
            Some(What::In(_, t)) => (named.clone(), t.clone(), "No messages found in this chat".to_string()),
            None => (String::new(), String::new(), String::new()),
        };
        let files = matches!(answered, Some(What::Files(_)));
        // One chat looks for who said it; everywhere else the chat is the head.
        let in_chat = matches!(answered, Some(What::In(..) | What::Links(_) | What::StarredIn(_)));
        let mut panel = std::mem::take(&mut self.list.panel);
        let hits = std::mem::take(&mut self.list.hits);
        let (waits, anew) = (self.list.waits, std::mem::take(&mut self.list.anew));
        let mut text = std::mem::take(&mut self.list.text);
        let pick = self.list.pick;
        let mut focus = std::mem::take(&mut self.list.focus);
        let mut picked = None;
        let mut close = false;
        let (mut typed, mut pill) = (false, None);
        panel.show(ctx, shell, "messages", target, false, |ui, _| {
            let area = ui.max_rect;
            let l = fit(ui, &title, &TextStyle::new(22.0).weight(Weight::Semibold), area.width() - 50.0);
            ui.painter().text(area.min, &l, Color::WHITE);
            if tap(ui, Id::new("messages close"), vec2(area.max.x - 15.0, area.min.y + 15.0), 30.0, Icon::Close, "Close the list", Color::TRANSPARENT, Color::white(0.85)) {
                close = true;
            }
            let mut top = area.min.y + 46.0;
            if chat.is_some() {
                // The field, on a plate of its own, and the three below it.
                let plate = Rect { min: vec2(area.min.x, top), max: vec2(area.max.x, top + 40.0) };
                ui.painter().fill(plate, 14.0, Color::white(0.12));
                let inner = Rect { min: plate.min + vec2(16.0, 2.0), max: plate.max - vec2(16.0, 2.0) };
                let wide = inner.width();
                let e = ui.in_rect("messages field", inner, |ui| ui.add(TextEdit::new(&mut text).bare().hint("Search in this chat").width(wide)));
                if std::mem::take(&mut focus) {
                    ui.ctx.set_focus(Some(e.id));
                    ui.ctx.request_repaint();
                }
                if e.changed {
                    typed = true;
                    ui.ctx.request_repaint();
                }
                let row = Rect { min: vec2(area.min.x, plate.max.y + 8.0), max: vec2(area.max.x, plate.max.y + 42.0) };
                // No pill is lit while the field says something.
                pill = pills(ui, row, text.is_empty().then_some(pick));
                top = row.max.y + 12.0;
            }
            if hits.is_empty() && !waits {
                let l = ui.layout_text(&nothing, &TextStyle::new(15.0).wrap(area.width() - 60.0).align(TextAlign::Center));
                ui.painter().text(vec2(area.center().x - l.size.x * 0.5, area.center().y - l.size.y * 0.5), &l, Color::white(0.74));
                return;
            }
            if anew {
                set_scroll_offset(ui, LIST, Vec2::ZERO);
            }
            ui.space(top - area.min.y);
            ui.spacing = 0.0;
            // Another letter: the lines that stay glide to their new place.
            let t = super::trade::turned(ui.ctx, Id::new("message rows"), hits.iter().map(|m| m.id.as_str()).collect::<Vec<_>>());
            ScrollArea::new().id(LIST).height((area.max.y - top).max(0.0)).bar_inset(8.0).fade(16.0, 12.0).show_rows(ui, LINE, hits.len(), |ui, range| {
                for m in &hits[range] {
                    let r = ui.allocate(vec2(ui.max_rect.width(), LINE));
                    let (r, seen) = super::trade::row(ui.ctx, Id::new(("hit", &m.chat, &m.id)), r, ui.max_rect.min, t);
                    let all = ui.opacity;
                    ui.opacity *= seen;
                    if self.hit(ui, r, m, &needle, files, in_chat) {
                        picked = Some((m.chat.clone(), m.id.clone()));
                    }
                    ui.opacity = all;
                }
            });
        });
        (self.list.panel, self.list.hits) = (panel, hits);
        self.list.text = text;
        if let Some(n) = pill {
            // A pill of its own takes the field back to nothing.
            self.list.pick = n;
            self.list.text.clear();
            if let Some(c) = &chat {
                self.list_ask(pill_what(n, c));
            }
        } else if typed
            && let Some(c) = &chat
        {
            // Words in the field, or the pill that was chosen when it is empty.
            let words = self.list.text.trim().to_string();
            let what = if words.is_empty() { pill_what(self.list.pick, c) } else { What::In(c.clone(), words) };
            self.list_ask(what);
        }
        if let Some((chat, id)) = picked {
            self.list.close();
            self.go_to(ctx, shell, &chat, &id);
        } else if close {
            self.list.close();
            ctx.request_repaint();
        }
    }

    /// One line. Returns whether it was clicked.
    fn hit(&self, ui: &mut Ui, r: Rect, m: &Message, needle: &str, files: bool, in_chat: bool) -> bool {
        let id = Id::new(("hit", &m.chat, &m.id));
        let press = ui.interact(id, r, Sense::Click);
        ui.ctx.focusable(id);
        let k = self.chat_of(&m.chat);
        let chat = k.map_or_else(|| talk::name_of(&m.chat, &self.people), |k| self.chats[k].name.clone());
        let group = k.is_some_and(|k| self.group[k]);
        let who = if m.own { "You".to_string() } else { talk::name_of(&m.sender, &self.people) };
        let words = m.brief();
        let (head, line) = if files {
            (if m.detail.is_empty() { words } else { m.detail.clone() }, who)
        } else if in_chat {
            // Who said it, and what.
            (who, snippet(&crate::format::Rich::new(&words).text, needle))
        } else {
            let said = snippet(&crate::format::Rich::new(&words).text, needle);
            (chat, if m.own || group { format!("{who}: {said}") } else { said })
        };
        if let Some(n) = ui.access(id, Role::Button, r) {
            n.label(format!("{head}: {line}"));
        }
        if press.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        let over = ui.ctx.animate_bool(id.with("over"), press.hovered || ui.ctx.shows_focus(id), Tuning::SNAP);
        let time = ui.layout_text(&when(m.time), &TextStyle::new(12.0));
        let left = r.min.x + if files { 58.0 } else { 10.0 };
        let a = fit(ui, &head, &TextStyle::new(15.0).weight(Weight::Semibold), r.max.x - left - time.size.x - 24.0);
        let b = fit(ui, &line, &TextStyle::new(13.0), r.max.x - left - 12.0);
        let mut p = ui.painter();
        p.fill(r.shrink2(vec2(0.0, 1.0)), 16.0, Color::white(0.10 * over));
        if files {
            let t = Rect::from_center_size(vec2(r.min.x + 28.0, r.center().y), Vec2::splat(42.0));
            match self.pictures.get(&m.id) {
                Some(i) => p.image(t, 10.0, *i, cover(self.shape(m), t), Color::WHITE),
                None => {
                    p.fill(t, 10.0, Color::white(0.12));
                    p.icon(t.center(), 20.0, if m.kind == Kind::Photo { Icon::Photo } else if m.kind == Kind::Video { Icon::Video } else { Icon::File }, Color::WHITE);
                }
            }
        }
        let y = r.center().y - 19.0;
        p.text(vec2(left, y), &a, Color::WHITE);
        p.text(vec2(r.max.x - 10.0 - time.size.x, y + 2.0), &time, Color::white(0.7));
        p.text(vec2(left, y + 21.0), &b, Color::white(0.78));
        press.clicked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_starts_near_the_word() {
        assert_eq!(snippet("Short one", "one"), "Short one");
        let long = "We could take the early boat and then walk up to the old lighthouse";
        let s = snippet(long, "LIGHT");
        assert!(s.starts_with('…') && s.contains("lighthouse") && s.len() < 40, "{s}");
        assert_eq!(snippet("ÄÖÜ ß", "xyz"), "ÄÖÜ ß");
    }
}
