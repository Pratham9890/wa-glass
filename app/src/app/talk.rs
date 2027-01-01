//! Chats and messages as the window shows them: with names, faces and
//! formatted text, ready to be drawn.

use std::collections::HashMap;
use std::ops::Deref;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use glass_kit::dates::clock_of;
use glass_kit::prelude::*;

use crate::format::Rich;
use crate::model::{ChatRow, Kind, Message, Person, PersonId};

/// The colors people get, always the same one for the same person.
pub const COLORS: [Color; 6] =
    [Color::hex(0xffb36b), Color::hex(0x62d6d1), Color::hex(0xafa2ff), Color::hex(0xff93ab), Color::hex(0xe6e070), Color::hex(0x86c4ff)];

pub fn color_of(id: &str) -> Color {
    let sum = id.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    COLORS[(sum >> 3) as usize % COLORS.len()]
}

/// One picture of a drop: a photo, or the first letter of the name.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub letter: String,
    pub color: Color,
    pub image: Option<ImageId>,
}

impl Face {
    pub fn new(id: &str, name: &str, image: Option<ImageId>) -> Self {
        let letter = match name.chars().find(|c| c.is_alphabetic()) {
            Some(c) => c.to_uppercase().collect(),
            // A number without a name shows its end.
            None => {
                let digits: Vec<char> = name.chars().filter(char::is_ascii_digit).collect();
                digits[digits.len().saturating_sub(2)..].iter().collect()
            }
        };
        Self { letter, color: color_of(id), image }
    }
}

/// A message with its text ready to be laid out.
#[derive(Clone, Debug)]
pub struct Line {
    pub m: Message,
    pub rich: Rich,
}

impl Line {
    pub fn new(m: Message) -> Self {
        let names: Vec<String> = m.mentions.iter().map(|n| n.name.clone()).collect();
        let rich = Rich::naming(if m.kind == Kind::Deleted { "" } else { &m.text }, &names);
        Self { m, rich }
    }
}

impl Deref for Line {
    type Target = Message;
    fn deref(&self) -> &Message {
        &self.m
    }
}

/// How many of the messages of a chat are in the window.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Have {
    #[default]
    Nothing,
    /// They are being read from the disk.
    Soon,
    Newest,
}

/// Getting older messages than the ones that are here.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Older {
    #[default]
    Maybe,
    /// From this PC.
    Reading,
    /// From the phone.
    Asked,
    /// The phone did not answer at this time.
    Silent(f64),
    None,
}

#[derive(Clone, Debug, Default)]
pub struct Chat {
    pub row: ChatRow,
    pub name: String,
    /// What the name is on a drop.
    pub short: String,
    pub faces: Vec<Face>,
    /// The picture a group has of its own.
    pub photo: Option<ImageId>,
    /// How many of `faces` are people, and not only letters.
    pub known: usize,
    /// Who wrote last in a group, before its messages are read.
    pub senders: Vec<PersonId>,
    pub messages: Vec<Line>,
    pub have: Have,
    pub older: Older,
    /// Everybody in a group, once that is known.
    pub members: Vec<PersonId>,
    /// Pinned messages, the newest first, and which one is shown.
    pub pins: Vec<Message>,
    pub pin_at: usize,
    /// Who is typing in it.
    pub typing: Vec<PersonId>,
    /// They are there now, or when they were there last.
    pub here: bool,
    pub last_seen: Option<i64>,
    /// This id is gone, the person is known by another one.
    pub gone: bool,
    /// Counts up whenever messages change, to measure them again.
    pub version: u32,
    /// Not all of its faces are known yet.
    pub unknown: bool,
    /// The chat with yourself.
    pub own: bool,
}

impl Chat {
    pub fn new(row: ChatRow, people: &HashMap<PersonId, Person>, faces: &HashMap<PersonId, ImageId>, me: &str) -> Self {
        let mut c = Self { row, ..Default::default() };
        c.refresh(people, faces, me);
        c
    }

    /// The name and faces again, after a person changed. `me` is not shown
    /// among the people of a group.
    pub fn refresh(&mut self, people: &HashMap<PersonId, Person>, images: &HashMap<PersonId, ImageId>, me: &str) {
        let id = &self.row.id;
        self.name = if self.group() {
            if self.row.name.is_empty() { "Group".into() } else { self.row.name.clone() }
        } else if self.own {
            "You".into()
        } else {
            name_of(id, people)
        };
        self.short = if self.name.chars().count() > 19 {
            format!("{}…", self.name.chars().take(18).collect::<String>().trim_end())
        } else {
            self.name.clone()
        };
        self.photo = images.get(id).copied().filter(|_| self.group());
        if self.group() {
            // The last three who wrote, or others who are in it. Who is not
            // known yet leaves a letter, so the drop has three parts.
            let mut who: Vec<&str> = Vec::new();
            for m in self.messages.iter().rev().filter(|m| !m.own) {
                if !who.contains(&m.sender.as_str()) {
                    who.push(&m.sender);
                }
                if who.len() == 3 {
                    break;
                }
            }
            if who.is_empty() && !self.faces.is_empty() && !self.unknown {
                return;
            }
            for m in self.senders.iter().chain(&self.members) {
                if who.len() < 3 && m != me && !who.contains(&m.as_str()) {
                    who.push(m);
                }
            }
            self.unknown = who.len() < 3;
            self.known = who.len();
            // Always in the same order, so faces don't change places.
            who.sort();
            self.faces = who.iter().map(|w| Face::new(w, &name_of(w, people), images.get(*w).copied())).collect();
            for n in self.faces.len()..3 {
                let mut f = Face::new(id, &self.name, None);
                f.color = COLORS[(n * 2 + id.len()) % COLORS.len()];
                self.faces.push(f);
            }
        } else {
            self.faces = vec![Face::new(id, &self.name, images.get(id).copied())];
        }
    }

    pub fn group(&self) -> bool {
        self.row.group
    }
    /// How many people are on the drop of a group, and how many more are in
    /// it without you. Beside a picture there are three, or all if there are
    /// fewer, and otherwise nobody: one alone would say nothing.
    pub fn crowd(&self) -> (usize, usize) {
        let others = self.row.members.saturating_sub(1) as usize;
        let known = self.known.min(3);
        let people = match self.photo {
            None => 3,
            Some(_) if known == 3 || known == others => known,
            Some(_) => 0,
        };
        (people, others.saturating_sub(known.min(people)))
    }
    pub fn color(&self) -> Color {
        self.faces.first().map_or(COLORS[0], |f| f.color)
    }
    pub fn id(&self) -> &str {
        &self.row.id
    }

    /// The line below the name.
    pub fn about(&self, people: &HashMap<PersonId, Person>) -> String {
        if let Some(who) = self.typing.first() {
            return if self.group() { format!("{} is typing…", name_of(who, people)) } else { "typing…".into() };
        }
        if self.group() {
            return match self.row.members {
                0 => "Group".into(),
                1 => "Only you".into(),
                n => format!("{n} people"),
            };
        }
        if self.here {
            return "Online".into();
        }
        if let Some(t) = self.last_seen {
            let t = UNIX_EPOCH + Duration::from_secs(t.max(0) as u64);
            let day = Day::of_time(t);
            return if day == Day::today() { format!("Last seen at {}", clock(t)) } else { format!("Last seen {}, {}", day.words().to_lowercase(), clock(t)) };
        }
        match people.get(self.id()) {
            Some(p) if !p.phone.is_empty() && !self.name.starts_with('+') => format!("+{}", p.phone),
            _ => String::new(),
        }
    }

    /// Where a message is, by its id.
    pub fn find(&self, id: &str) -> Option<usize> {
        self.messages.iter().rposition(|m| m.id == id)
    }

    /// Puts a message at its place, or changes the one that is there.
    /// Returns its place and whether it is new.
    pub fn put(&mut self, m: Message) -> (usize, bool) {
        self.version = self.version.wrapping_add(1);
        self.row.last = self.row.last.max(m.time);
        if let Some(i) = self.find(&m.id) {
            let mut m = m;
            m.status = m.status.max(self.messages[i].status);
            m.time = self.messages[i].time;
            self.messages[i] = Line::new(m);
            return (i, false);
        }
        let i = self.messages.iter().rposition(|o| (o.time, &o.id) <= (m.time, &m.id)).map_or(0, |i| i + 1);
        // Clocks differ a little: what just came belongs to the end.
        let near = self.messages.last().is_some_and(|l| l.time - m.time < 120_000);
        let i = if near { self.messages.len() } else { i };
        self.messages.insert(i, Line::new(m));
        (i, true)
    }
}

pub fn name_of(id: &str, people: &HashMap<PersonId, Person>) -> String {
    match people.get(id) {
        Some(p) => p.title(),
        None => crate::link::person_of(id).title(),
    }
}

/// "9:05"
pub fn clock(t: SystemTime) -> String {
    let (h, m, _) = clock_of(t);
    format!("{h}:{m:02}")
}

/// How long a chat is muted, in words.
pub fn muted_word(until: i64) -> String {
    if until == i64::MAX {
        return "always".into();
    }
    let t = moment(until);
    match Day::of_time(t) {
        day if day == Day::today() => format!("until {}", clock(t)),
        day => format!("until {}, {}", day.words().replace("Tomorrow", "tomorrow"), clock(t)),
    }
}

pub fn moment(ms: i64) -> SystemTime {
    UNIX_EPOCH + Duration::from_millis(ms.max(0) as u64)
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(id: &str, time: i64) -> Message {
        Message { id: id.into(), time: time * 60_000, text: id.into(), ..Default::default() }
    }

    #[test]
    fn messages_find_their_place() {
        let mut c = Chat::default();
        for (id, t) in [("a", 10), ("b", 20), ("c", 30), ("d", 40), ("e", 50), ("f", 60)] {
            c.put(m(id, t));
        }
        assert_eq!(c.put(m("late", 15)), (1, true));
        // Nearly at the end is at the end.
        assert_eq!(c.put(m("clock", 59)), (7, true));
        assert_eq!(c.put(Message { text: "new".into(), ..m("b", 99) }), (2, false));
        assert_eq!((c.messages[2].text.as_str(), c.messages[2].time), ("new", 20 * 60_000));
    }

    #[test]
    fn who_is_on_the_drop_of_a_group() {
        let group = |members: u32, known: usize, photo: bool| {
            let mut c = Chat { known, photo: photo.then(|| ImageId::default()), ..Default::default() };
            c.row.members = members;
            c.crowd()
        };
        assert_eq!(group(14, 3, true), (3, 10));
        assert_eq!(group(4, 3, true), (3, 0));
        // All of a small one, and never only some.
        assert_eq!(group(3, 2, true), (2, 0));
        assert_eq!(group(14, 1, true), (0, 13));
        assert_eq!(group(14, 3, false), (3, 10));
        assert_eq!(group(0, 0, false), (3, 0));
    }

    #[test]
    fn you_are_not_among_the_people_of_a_group() {
        let row = ChatRow { id: "g".into(), group: true, members: 4, ..Default::default() };
        let mut c = Chat { row, senders: vec!["a".into()], members: vec!["me".into(), "b".into(), "c".into()], ..Default::default() };
        c.refresh(&HashMap::new(), &HashMap::new(), "me");
        assert_eq!((c.known, c.faces.len(), c.crowd()), (3, 3, (3, 0)));
    }

    #[test]
    fn letters_and_names() {
        assert_eq!(Face::new("x", "maya", None).letter, "M");
        assert_eq!(Face::new("x", "+49 151 77", None).letter, "77");
        assert_eq!(Face::new("x", "", None).letter, "");
        assert_eq!(name_of("49151@s.whatsapp.net", &HashMap::new()), "+49151");
    }
}
