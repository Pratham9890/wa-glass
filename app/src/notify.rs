//! What is told about a message that came in, and what is not.
//!
//! Nothing in here talks to Windows: it takes what the app knows and gives the
//! words of a message of Windows, or nothing at all. [`Rules`] is what the user
//! chose in the settings, [`Heard`] one message that came in, and [`words`] says
//! whether it is told and with what words. [`Burst`] keeps a few messages of one
//! chat together, so that four of them do not make four messages of Windows.

use std::collections::HashMap;

/// How many letters of a message are told at most.
pub const MOST: usize = 200;

/// How many lines of one chat wait in a [`Burst`].
pub const LINES: usize = 4;

/// What the user chose about messages of Windows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    /// Messages in a chat with one person.
    pub messages: bool,
    /// Messages in a group.
    pub groups: bool,
    /// The text of the message itself. Without it, only "New message" is told.
    pub preview: bool,
    /// A sound with the message.
    pub sound: bool,
    /// A reaction to a message of the user.
    pub reactions: bool,
    /// Somebody posted a status.
    pub status: bool,
    /// A call that comes in.
    pub calls: bool,
}

impl Default for Rules {
    /// Everything is told, with a sound.
    fn default() -> Self {
        Self { messages: true, groups: true, preview: true, sound: true, reactions: true, status: true, calls: true }
    }
}

impl Rules {
    /// Nothing is told.
    pub fn quiet() -> Self {
        Self { messages: false, groups: false, preview: false, sound: false, reactions: false, status: false, calls: false }
    }
}

/// One message that came in, as the app knows it.
#[derive(Clone, Copy, Debug)]
pub struct Heard<'a> {
    /// The id of the chat.
    pub chat: &'a str,
    /// The chat has several people in it.
    pub group: bool,
    /// What the chat is called. Empty takes the id of the chat.
    pub name: &'a str,
    /// Who wrote it.
    pub from: &'a str,
    /// What they wrote.
    pub text: &'a str,
    /// The account it came in, only given when there are several.
    pub account: Option<&'a str>,
    /// Silent until this moment, in milliseconds since 1970, or 0.
    pub muted_until: i64,
    /// Now, in milliseconds since 1970.
    pub now: i64,
    /// The window is in front and shows this chat, so there is nothing to tell.
    pub reading: bool,
}

/// The title and the text of a message of Windows, or nothing when this one is
/// not told: the app is reading it, the chat is muted, or the user asked for no
/// such messages.
pub fn words(rules: &Rules, m: &Heard) -> Option<(String, String)> {
    if !rules.messages || (m.group && !rules.groups) {
        return None;
    }
    // Always muted is a moment that never comes (`muted_until` in `model.rs`), 0 is not muted.
    if m.reading || (m.muted_until > 0 && m.muted_until > m.now) {
        return None;
    }
    let name = if m.name.is_empty() { m.chat } else { m.name };
    let title = match m.account.filter(|a| !a.is_empty()) {
        Some(account) => format!("{name} ({account})"),
        None => name.to_string(),
    };
    let said = if rules.preview && !m.text.trim().is_empty() {
        cut(m.text, MOST)
    } else {
        "New message".to_string()
    };
    // The name of who wrote it, in a group of people.
    let text = if m.group && !m.from.trim().is_empty() { format!("{}: {said}", m.from.trim()) } else { said };
    Some((title, text))
}

/// The title and the text for an emoji somebody put on a message of the user.
pub fn reaction(rules: &Rules, m: &Heard, emoji: &str) -> Option<(String, String)> {
    if !rules.reactions {
        return None;
    }
    let all = Rules { messages: true, groups: true, ..*rules };
    let (title, _) = words(&all, m)?;
    let said = if rules.preview && !m.text.trim().is_empty() { format!("{emoji} on: {}", cut(m.text, MOST)) } else { format!("{emoji} on your message") };
    Some((title, if m.group && !m.from.trim().is_empty() { format!("{}: {said}", m.from.trim()) } else { said }))
}

/// The title and the text for a status somebody posted.
pub fn status(rules: &Rules, name: &str, text: &str) -> Option<(String, String)> {
    let said = if rules.preview && !text.trim().is_empty() { cut(text, MOST) } else { "New status".into() };
    rules.status.then(|| (format!("{name} posted a status"), said))
}

/// A letter that belongs to the one before it and is never on its own.
fn attached(c: char) -> bool {
    matches!(c,
        // A joiner, the way a face and its family are written.
        '\u{200d}' | '\u{fe0e}' | '\u{fe0f}' | '\u{20e3}'
        // The colour of a hand.
        | '\u{1f3fb}'..='\u{1f3ff}'
        // Accents over a letter.
        | '\u{0300}'..='\u{036f}' | '\u{1ab0}'..='\u{1aff}' | '\u{20d0}'..='\u{20f0}'
    )
}

/// One of the two halves a flag is written with.
fn half_of_flag(c: char) -> bool {
    matches!(c, '\u{1f1e6}'..='\u{1f1ff}')
}

/// Where every letter ends, as a place in the bytes of the text. A letter is a
/// base and everything attached to it: an accent, a colour, a joined face, both
/// halves of a flag.
fn ends_of_letters(text: &str) -> Vec<usize> {
    let mut ends: Vec<usize> = Vec::new();
    let mut joined = false;
    let mut flag = false;
    for (i, c) in text.char_indices() {
        let end = i + c.len_utf8();
        let same = joined || attached(c) || (flag && half_of_flag(c));
        match ends.last_mut() {
            Some(last) if same => *last = end,
            _ => ends.push(end),
        }
        joined = c == '\u{200d}';
        flag = !same && half_of_flag(c);
    }
    ends
}

/// The text, cut at `most` letters with three dots at the end, never in the
/// middle of an emoji or an accent.
pub fn cut(text: &str, most: usize) -> String {
    if most == 0 {
        return String::new();
    }
    let ends = ends_of_letters(text);
    if ends.len() <= most {
        return text.to_string();
    }
    format!("{}…", text[..ends[most - 1]].trim_end())
}

/// What came in of one chat while nobody looked.
#[derive(Clone, Debug, Default)]
struct Waits {
    lines: Vec<String>,
    more: u32,
}

/// Messages of one chat kept together, so that a burst of them makes one message
/// of Windows with up to [`LINES`] lines, until the chat is read.
#[derive(Clone, Debug, Default)]
pub struct Burst {
    chats: HashMap<String, Waits>,
}

impl Burst {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a line for one chat. It says whether this is the first line of a new
    /// burst, which is when the message of Windows should take the place of an
    /// older one.
    pub fn add(&mut self, chat: &str, line: &str) -> bool {
        let first = !self.chats.contains_key(chat);
        let waits = self.chats.entry(chat.to_string()).or_default();
        waits.lines.push(line.to_string());
        if waits.lines.len() > LINES {
            // The newest ones are shown, the others only counted.
            waits.lines.remove(0);
            waits.more += 1;
        }
        first
    }

    /// The lines waiting for one chat, the oldest first.
    pub fn lines(&self, chat: &str) -> &[String] {
        self.chats.get(chat).map_or(&[], |w| w.lines.as_slice())
    }

    /// How many messages came more than the lines show.
    pub fn more(&self, chat: &str) -> u32 {
        self.chats.get(chat).map_or(0, |w| w.more)
    }

    /// The chat was read: what waited there is forgotten, and the next message
    /// begins a new burst.
    pub fn read(&mut self, chat: &str) {
        self.chats.remove(chat);
    }

    /// Nothing waits anywhere.
    pub fn clear(&mut self) {
        self.chats.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard<'a>(text: &'a str) -> Heard<'a> {
        Heard {
            chat: "c1",
            group: false,
            name: "Ann",
            from: "Ann",
            text,
            account: None,
            muted_until: 0,
            now: 1_000,
            reading: false,
        }
    }

    #[test]
    fn everything_is_told_by_default() {
        let rules = Rules::default();
        assert!(rules.messages && rules.groups && rules.preview && rules.sound && rules.reactions && rules.calls);
        assert_eq!(words(&rules, &heard("See you at six")), Some(("Ann".into(), "See you at six".into())));
        assert_eq!(Rules::quiet().messages, false);
    }

    #[test]
    fn nothing_is_told_when_it_should_not_be() {
        let rules = Rules::default();
        assert_eq!(words(&Rules { messages: false, ..rules }, &heard("hi")), None);
        assert_eq!(words(&rules, &Heard { reading: true, ..heard("hi") }), None);
        assert_eq!(words(&rules, &Heard { muted_until: 2_000, ..heard("hi") }), None);
        // A moment that has gone by is no muting.
        assert!(words(&rules, &Heard { muted_until: 500, ..heard("hi") }).is_some());
        // Group messages can be switched off on their own.
        let group = Heard { group: true, ..heard("hi") };
        assert_eq!(words(&Rules { groups: false, ..rules }, &group), None);
        assert!(words(&rules, &group).is_some());
    }

    #[test]
    fn a_group_says_who_wrote() {
        let rules = Rules::default();
        let m = Heard { group: true, from: "Bo", name: "The two of them", ..heard("Hello all") };
        assert_eq!(words(&rules, &m), Some(("The two of them".into(), "Bo: Hello all".into())));
        // Without the text of messages, the name is all that is told.
        assert_eq!(words(&Rules { preview: false, ..rules }, &m), Some(("The two of them".into(), "Bo: New message".into())));
        let plain = heard("secret");
        assert_eq!(words(&Rules { preview: false, ..rules }, &plain).unwrap().1, "New message");
        // A message with nothing written is told as a new message.
        assert_eq!(words(&rules, &heard("   ")), Some(("Ann".into(), "New message".into())));
    }

    #[test]
    fn the_account_is_added_to_the_title() {
        let rules = Rules::default();
        let m = Heard { account: Some("Work"), ..heard("hi") };
        assert_eq!(words(&rules, &m).unwrap().0, "Ann (Work)");
        // Only when there are several, and never as empty brackets.
        assert_eq!(words(&rules, &Heard { account: Some(""), ..heard("hi") }).unwrap().0, "Ann");
        // A chat with no name of its own is called by its id.
        assert_eq!(words(&rules, &Heard { name: "", ..heard("hi") }).unwrap().0, "c1");
    }

    #[test]
    fn long_texts_are_cut_at_a_letter() {
        let long: String = "a".repeat(300);
        let cut_text = cut(&long, MOST);
        assert_eq!(cut_text.chars().count(), MOST + 1);
        assert!(cut_text.ends_with('…'));
        // Short text is left alone.
        assert_eq!(cut(&long[..MOST], MOST), long[..MOST]);
        assert_eq!(cut("", MOST), "");
        assert_eq!(cut("anything", 0), "");
    }

    #[test]
    fn a_cut_never_lands_in_the_middle_of_an_emoji() {
        // One face is one letter, however many parts it is written with.
        assert_eq!(ends_of_letters("👨‍👩‍👧").len(), 1);
        assert_eq!(ends_of_letters("👍🏽").len(), 1);
        assert_eq!(ends_of_letters("🇩🇪").len(), 1);
        assert_eq!(ends_of_letters("é").len(), 1);
        assert_eq!(ends_of_letters("abc").len(), 3);
        // Ten faces, cut at five, gives five whole faces.
        let faces = "👨‍👩‍👧".repeat(10);
        let cut_faces = cut(&faces, 5);
        assert_eq!(cut_faces.chars().count(), 5 * "👨‍👩‍👧".chars().count() + 1);
        assert!(cut_faces.ends_with('…'));
        // A flag is never cut in half.
        let flags = "🇩🇪🇫🇷".to_string();
        assert_eq!(cut(&flags, 1), "🇩🇪…");
    }

    #[test]
    fn a_burst_keeps_four_lines_until_the_chat_is_read() {
        let mut burst = Burst::new();
        assert!(burst.add("c1", "one"));
        assert!(!burst.add("c1", "two"));
        assert!(!burst.add("c1", "three"));
        assert!(!burst.add("c1", "four"));
        assert!(!burst.add("c1", "five"));
        assert_eq!(burst.lines("c1"), ["two", "three", "four", "five"]);
        assert_eq!(burst.more("c1"), 1);
        // Another chat is kept apart.
        assert!(burst.add("c2", "other"));
        assert_eq!(burst.lines("c2"), ["other"]);
        assert_eq!(burst.more("c2"), 0);
        // Reading the chat begins again.
        burst.read("c1");
        assert!(burst.lines("c1").is_empty());
        assert_eq!(burst.more("c1"), 0);
        assert!(burst.add("c1", "six"));
        assert_eq!(burst.lines("c1"), ["six"]);
        burst.clear();
        assert!(burst.lines("c2").is_empty());
        // A chat nobody wrote in is empty, not wrong.
        assert!(burst.lines("nope").is_empty());
        assert_eq!(burst.more("nope"), 0);
    }

    #[test]
    fn emoji_and_status_have_their_own_switch() {
        let m = Heard { chat: "a", group: true, name: "Climbers", from: "Maya", text: "Nine at the pier", account: None, muted_until: 0, now: 10, reading: false };
        let only = Rules { reactions: true, preview: true, ..Rules::quiet() };
        assert_eq!(reaction(&only, &m, "\u{1f44d}"), Some(("Climbers".into(), "Maya: \u{1f44d} on: Nine at the pier".into())));
        assert_eq!(reaction(&Rules { reactions: false, ..Rules::default() }, &m, "x"), None);
        assert_eq!(reaction(&only, &Heard { muted_until: 20, ..m }, "x"), None);
        assert_eq!(status(&Rules::default(), "Maya", "").unwrap().1, "New status");
        assert_eq!(status(&only, "Maya", "Hi"), None);
    }
}
