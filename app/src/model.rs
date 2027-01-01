//! What the window, the database and the connection talk about. Nothing here
//! does anything, and nothing here knows the library behind the connection.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use async_channel::{Receiver, Sender};

use serde::{Deserialize, Serialize};

use crate::quality::{Aim, Numbers};

/// Names a person or a group, such as `4915…@s.whatsapp.net`, `…@lid` or
/// `…@g.us`. Never shown to anybody.
pub type PersonId = String;

/// How far one of your own messages has come. The order matters: a message
/// never goes back to an earlier one.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub enum Status {
    Failed,
    /// Not at the server yet.
    #[default]
    Waiting,
    Sent,
    Delivered,
    Read,
}

/// What a message is. What this app can't show yet is only named.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Kind {
    #[default]
    Text,
    Photo,
    Video,
    Voice,
    File,
    Sticker,
    Contact,
    Place,
    Poll,
    /// Something that takes place at a certain time.
    Event,
    /// Can only be opened once, on the phone.
    Once,
    /// Its sender deleted it.
    Deleted,
    /// Not a message of anybody: "Maya left", a missed call.
    Note,
    /// Something this app does not know.
    Other,
}

/// What a message answers.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Quoted {
    /// Of the message that is answered.
    pub id: String,
    pub sender: PersonId,
    /// One line that says what it was.
    pub text: String,
}

/// The file of a photo, document, video, voice message or sticker.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Media {
    pub mime: String,
    /// In bytes, 0 if that is not known.
    pub size: u64,
    /// Of a picture or video, in pixels, 0 if that is not known.
    pub width: u32,
    pub height: u32,
    /// A tiny JPEG that came with the message, may be empty.
    pub preview: Vec<u8>,
    /// Where it is on this PC, once it was fetched.
    pub file: Option<PathBuf>,
}

/// Somebody named in a message: the text says "@Maya".
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Mention {
    pub who: PersonId,
    /// As it stands in the text, without the "@".
    pub name: String,
}

/// Stands for everybody in a group, in [`Mention::who`].
pub const ALL: &str = "all";

/// One emoji somebody put on a message. Everybody has one at most.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Reaction {
    /// Empty in a channel, where nobody is named.
    pub who: PersonId,
    pub emoji: String,
    pub time: i64,
    /// So many people in a channel, 0 for one person with a name.
    pub count: u32,
}

/// The chat all status posts are in.
pub const STATUS: &str = "status@broadcast";
/// How a post was made: white words on this color.
pub const PAINTS: [u32; 6] = [0xff1f5f6b, 0xff7a4b8c, 0xff8c5a2b, 0xff2f6b45, 0xff8a3b52, 0xff3a4a86];

pub fn is_channel(id: &str) -> bool {
    id.ends_with("@newsletter")
}

/// Status posts and channels are no chats with people.
pub fn is_chat(id: &str) -> bool {
    id != STATUS && !is_channel(id)
}

/// Somebody in a group.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Member {
    pub who: PersonId,
    pub admin: bool,
    /// Made the group. Nobody can take them out.
    pub owner: bool,
    /// What they say about themselves in this group.
    pub label: String,
}

/// Everything about a group that is not said in it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct GroupInfo {
    pub chat: PersonId,
    pub name: String,
    pub about: String,
    /// Milliseconds since 1970, 0 if that is not known.
    pub made: i64,
    pub members: Vec<Member>,
    /// Only admins change its name, picture and description.
    pub locked: bool,
    /// Only admins write in it.
    pub quiet: bool,
    /// Everybody can add people, not only admins.
    pub adds: bool,
    /// Admins say yes before somebody can join.
    pub approval: bool,
    /// New people get what was said lately.
    pub shares: bool,
    /// The address to join, empty if you may not see it.
    pub link: String,
    /// They want to join.
    pub asking: Vec<PersonId>,
}

/// What can be changed about a group.
#[derive(Clone, PartialEq, Debug)]
pub enum GroupChange {
    Name(String),
    About(String),
    /// A JPEG. Nothing: no picture.
    Photo(Option<PathBuf>),
    Locked(bool),
    Quiet(bool),
    Adds(bool),
    Approval(bool),
    Shares(bool),
    /// The old address to join stops working.
    NewLink,
    /// What you say about yourself in this group.
    Label(String),
    Add(Vec<PersonId>),
    Remove(PersonId),
    Admin(PersonId, bool),
    /// Whether somebody who asked may join.
    Answer(PersonId, bool),
    Leave,
}

/// What can be changed about yourself.
#[derive(Clone, PartialEq, Debug)]
pub enum Yourself {
    Name(String),
    About(String),
    Photo(Option<PathBuf>),
}

/// A channel, followed or only looked at.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Channel {
    pub id: PersonId,
    pub name: String,
    pub about: String,
    pub followers: u64,
    pub muted: bool,
    pub follows: bool,
    /// WhatsApp has checked who they are.
    pub verified: bool,
}

/// "1.2K"
pub fn many(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1_000..=999_999 => format!("{:.1}K", n as f64 / 1e3).replace(".0K", "K"),
        _ => format!("{:.1}M", n as f64 / 1e6).replace(".0M", "M"),
    }
}

/// How a call ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Ended {
    #[default]
    Missed,
    Talked,
    /// One of the two said no, or gave up before it was taken.
    Refused,
    /// Taken on another device of yours.
    Elsewhere,
    Failed,
}

/// A call as the list of calls shows it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Call {
    pub id: String,
    /// The other one, or the group.
    pub who: PersonId,
    /// You called them.
    pub own: bool,
    pub video: bool,
    pub group: bool,
    /// Milliseconds since 1970.
    pub time: i64,
    /// Seconds.
    pub long: u32,
    pub ended: Ended,
}

/// Where the sound and the pictures of a call go in and out. The window has the
/// other ends, so the connection knows nothing about microphones and screens.
#[derive(Clone)]
pub struct Wires {
    /// Your voice: always [`VOICE`] samples, 16 000 a second.
    pub mic: Receiver<Vec<i16>>,
    /// All the others together, in the same form.
    pub ear: Sender<Vec<i16>>,
    /// Your pictures as H.264, with the second each one is from.
    pub camera: Receiver<(Vec<u8>, f64)>,
    pub eyes: Sender<Sight>,
    /// The next picture of yours has to be a whole one.
    pub whole: Arc<AtomicBool>,
    /// A picture of theirs was lost, so a whole one is needed. Room for one
    /// word, so it is said at once and never piles up.
    pub lost: (Sender<()>, Receiver<()>),
    /// How your pictures are coded, and what was measured.
    pub aim: Arc<Aim>,
}

impl std::fmt::Debug for Wires {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Wires")
    }
}

/// So many samples are one piece of a voice, 60 thousandths of a second.
pub const VOICE: usize = 960;

/// A picture of somebody in a call, as H.264.
pub struct Sight {
    /// Empty in a call with one person.
    pub who: PersonId,
    pub code: Vec<u8>,
    /// Quarters to turn it with the clock.
    pub turn: u8,
    /// In seconds.
    pub at: f64,
    /// Some of theirs before this one got lost here.
    pub gap: bool,
}

/// Whom to call.
#[derive(Clone, PartialEq, Debug)]
pub enum Dial {
    People(Vec<PersonId>),
    Group(PersonId),
    /// Somebody who calls, by the id of their call.
    Answer(String),
    /// The address of a call.
    Address(String),
}

/// What to do in the call that is on.
#[derive(Clone, PartialEq, Debug)]
pub enum CallDo {
    Mute(bool),
    Camera(bool),
    Hand(bool),
    /// An emoji for everybody. Empty takes the last one back.
    Cheer(String),
    Invite(PersonId),
    /// Somebody waits outside: let them in or not.
    Let(PersonId, bool),
    /// Whether people wait outside until you let them in.
    Door(bool),
    End,
}

/// How a call was over.
#[derive(Clone, PartialEq, Debug)]
pub enum How {
    /// The others ended it after you talked.
    Talked,
    /// The connection broke while you talked.
    Lost,
    /// You ended it before anybody was there.
    You,
    Refused,
    Busy,
    Nobody,
    Failed(String),
}

/// What happens in the call that is on.
#[derive(Clone, PartialEq, Debug)]
pub enum CallNews {
    /// The others hear it ring.
    Rings,
    /// Somebody is there.
    Talks,
    /// Everybody but you, and whether they are there.
    People(Vec<(PersonId, bool)>),
    Muted(PersonId, bool),
    Hand(PersonId, bool),
    Cheer(PersonId, String),
    /// Their camera goes on or off, in a call with one person.
    Picture(bool),
    /// Your camera did not work out.
    NoCamera,
    /// You wait outside until somebody lets you in.
    Outside,
    /// These wait outside. Whether you may let them in, and whether everybody
    /// has to wait.
    Door { who: Vec<PersonId>, lead: bool, shut: bool },
    /// How good the pictures are just now.
    Numbers(Numbers),
    Over(How),
}

/// How much room the files of a chat take on this PC.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Room {
    pub chat: PersonId,
    pub bytes: u64,
    pub files: u32,
}

/// Bytes in the database, as letters.
mod letters {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(bytes: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&bytes.iter().map(|b| format!("{b:02x}")).collect::<String>())
    }
    pub fn deserialize<'d, D: Deserializer<'d>>(d: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(d)?;
        Ok(text.as_bytes().chunks_exact(2).filter_map(|p| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok()).collect())
    }
}

/// Somebody whose name and numbers were sent.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Card {
    pub name: String,
    /// Only digits, may be more than one.
    pub phones: Vec<String>,
}

/// What some kinds of messages say besides their text.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub enum More {
    #[default]
    None,
    /// How loud it is over its length, each from 0 to 100. `song`: a sound
    /// file, not something that was spoken here.
    Voice {
        #[serde(with = "letters")]
        wave: Vec<u8>,
        song: bool,
    },
    /// `round`: a video message. `gif`: short, without sound, again and again.
    Video { round: bool, gif: bool },
    /// Moves. `lottie`: a drawing this app only shows the first picture of.
    Sticker { moves: bool, lottie: bool },
    /// Several stickers to keep.
    Pack { count: u32, by: String },
    Poll {
        options: Vec<String>,
        /// How many can be chosen, 0: as many as there are.
        most: u32,
        /// Which one is right, for a quiz.
        right: Option<usize>,
        /// Its creator as WhatsApp named them, which a vote needs.
        by: String,
    },
    Cards(Vec<Card>),
    Place {
        lat: f64,
        long: f64,
        name: String,
        address: String,
        /// It moves with its sender, which only the phone can show.
        live: bool,
        #[serde(with = "letters")]
        picture: Vec<u8>,
    },
    /// In seconds since 1970, 0 if that is not said.
    Event { start: i64, end: i64, about: String, place: String, link: String, off: bool },
    /// A status post in words: on this color.
    Paint { color: u32 },
    /// What is behind an address in the text.
    Link {
        url: String,
        title: String,
        about: String,
        #[serde(with = "letters")]
        picture: Vec<u8>,
    },
}

/// What somebody chose in a poll: the numbers of the options. In a channel
/// nobody is named: `who` is empty and `time` is how many it were.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Vote {
    pub who: PersonId,
    pub picks: Vec<usize>,
    pub time: i64,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Message {
    pub id: String,
    pub chat: PersonId,
    /// Who wrote it, also for your own.
    pub sender: PersonId,
    pub own: bool,
    /// Milliseconds since 1970.
    pub time: i64,
    pub kind: Kind,
    /// The text, or what is written below a photo.
    pub text: String,
    /// The name of a file, the length of a voice message ("0:23").
    pub detail: String,
    pub quote: Option<Quoted>,
    pub forwarded: bool,
    /// Only counts for your own.
    pub status: Status,
    /// The whole message as it came, to forward or answer it. The database
    /// keeps it and leaves it empty when it reads messages for the window.
    pub raw: Vec<u8>,
    /// Its text was changed after it was sent.
    pub edited: bool,
    pub starred: bool,
    pub media: Option<Media>,
    /// The oldest one first.
    pub reactions: Vec<Reaction>,
    pub mentions: Vec<Mention>,
    /// Pinned at the top of its chat until then, in milliseconds since 1970.
    /// 0: not pinned.
    pub pinned: i64,
    /// It disappears then, in milliseconds since 1970. 0: never. Below 0:
    /// somebody kept it, it would have gone at that time without the minus.
    pub expires: i64,
    pub more: More,
    /// Everybody has one at most.
    pub votes: Vec<Vote>,
    /// A status post that was looked at, or a voice message that was listened to: yours by them, theirs by you.
    pub heard: bool,
    /// It goes out then, in milliseconds since 1970. 0: it is out.
    pub due: i64,
}

impl Message {
    /// How many chose this option of a poll.
    pub fn chose(&self, option: usize) -> usize {
        let some = self.votes.iter().filter(|v| v.picks.contains(&option));
        if self.votes.iter().any(|v| v.who.is_empty()) {
            // Yours is one of the ones that were counted.
            return some.filter(|v| v.who.is_empty()).map(|v| v.time.max(0) as usize).sum();
        }
        some.count()
    }
    /// How many people voted.
    pub fn voters(&self) -> usize {
        match &self.more {
            // Only the number of each option is known. Who may choose several is in
            // several of them: at least as many as the largest one were there.
            More::Poll { options, most, .. } if self.votes.iter().any(|v| v.who.is_empty()) => {
                let each = (0..options.len()).map(|n| self.chose(n));
                if *most == 1 { each.sum() } else { each.max().unwrap_or(0) }
            }
            _ => self.votes.len(),
        }
    }

    /// What kind of picture it is.
    pub fn kind_word(&self) -> &'static str {
        match self.kind {
            Kind::Video => "Video",
            Kind::Sticker => "Sticker",
            _ => "Photo",
        }
    }

    /// One line that says what it is.
    pub fn brief(&self) -> String {
        if !self.text.is_empty() {
            return self.text.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        let word = match self.kind {
            Kind::Text => "",
            Kind::Photo => "Photo",
            Kind::Video => "Video",
            Kind::Voice if self.detail.is_empty() => "Voice message",
            Kind::Voice => return format!("Voice message, {}", self.detail),
            Kind::File if self.detail.is_empty() => "File",
            Kind::File => return self.detail.clone(),
            Kind::Sticker => "Sticker",
            Kind::Contact if !self.detail.is_empty() => return format!("Contact: {}", self.detail),
            Kind::Contact => "Contact",
            Kind::Place => "Location",
            Kind::Poll if !self.detail.is_empty() => return format!("Poll: {}", self.detail),
            Kind::Poll => "Poll",
            Kind::Event => return format!("Event: {}", self.detail),
            Kind::Once => "View once, open it on your phone",
            Kind::Deleted => "Deleted message",
            Kind::Note => "",
            Kind::Other if matches!(self.more, More::Pack { .. }) => return format!("Sticker pack: {}", self.detail),
            Kind::Other => "Open this message on your phone",
        };
        word.into()
    }
}

/// Somebody who has one of your messages.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Reader {
    pub who: PersonId,
    /// They looked at it.
    pub read: bool,
    /// When they got it and when they looked, 0 if that is not known.
    pub got: i64,
    pub seen: i64,
}

/// The newest first, whoever has seen it above whoever only has it.
pub fn sorted(mut all: Vec<Reader>) -> Vec<Reader> {
    all.sort_by_key(|r| (r.seen == 0 && !r.read, std::cmp::Reverse(r.seen.max(r.got)), r.who.clone()));
    all
}

/// WhatsApp lets a message go to so many chats at once, and one that was
/// handed on again and again only to one.
pub const CHATS: usize = 5;

/// Stickers that belong together, as messages that can be shown and sent.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Pack {
    pub id: String,
    pub name: String,
    pub by: String,
    pub stickers: Vec<Message>,
}

/// A chat as the database keeps it, without its messages.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct ChatRow {
    pub id: PersonId,
    pub group: bool,
    /// The name of a group. A person's name is in [`Person`].
    pub name: String,
    pub unread: u32,
    pub draft: String,
    /// When something was said last, in milliseconds since 1970.
    pub last: i64,
    /// People in a group, 0 if that is not known yet.
    pub members: u32,
    pub archived: bool,
    /// The phone has no older messages than the ones that are here.
    pub complete: bool,
    pub pinned: bool,
    /// No notifications until then, in milliseconds since 1970. 0: not muted,
    /// `i64::MAX`: always.
    pub muted: i64,
    /// Marked as unread by hand.
    pub marked: bool,
    /// One of the favorites on the phone.
    pub favorite: bool,
    /// New messages disappear after so many seconds, 0: never.
    pub timer: u32,
    /// Hidden until the password of this app is typed.
    pub locked: bool,
    /// The color of your own words, 0 for the usual one.
    pub paint: u8,
    /// The picture behind the messages, a file on this PC. Empty: none.
    pub wall: String,
}

/// Somebody you know, or who is in a group with you.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Person {
    pub id: PersonId,
    /// The name in the address book of the phone, may be empty.
    pub name: String,
    /// The name they gave themselves, may be empty.
    pub push: String,
    /// Only digits, may be empty.
    pub phone: String,
    /// Their picture, already on this PC.
    pub face: Option<PathBuf>,
}

impl Person {
    /// The best name there is.
    pub fn title(&self) -> String {
        match (self.name.is_empty(), self.push.is_empty(), self.phone.is_empty()) {
            (false, _, _) => self.name.clone(),
            (_, false, _) => self.push.clone(),
            (_, _, false) => format!("+{}", self.phone),
            _ => "Unknown".into(),
        }
    }
}

/// Where the connection of one account is.
#[derive(Clone, PartialEq, Debug, Default)]
pub enum Login {
    /// Reaching the server for the first time.
    #[default]
    Starting,
    /// Shown as a QR code to be scanned with the phone.
    Qr(String),
    /// Eight letters and digits to be typed on the phone.
    Code(String),
    /// The phone said yes, the keys are being exchanged.
    Linking,
    /// Chats are coming from the phone, 0 to 100.
    Syncing(u32),
    Online,
    /// The connection was lost and is tried again by itself.
    Offline,
    /// Nobody scanned the codes in time.
    RanOut,
    /// The phone or WhatsApp ended the session.
    LoggedOut,
    /// In plain words.
    Failed(String),
}

/// One account in the list of accounts.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Account {
    /// The name of its folder, never shown.
    pub key: String,
    pub name: String,
    pub phone: String,
    pub unread: u32,
    pub login: Login,
}

/// What the answer to "is this number there?" is.
#[derive(Clone, PartialEq, Debug, Default)]
pub enum Lookup {
    #[default]
    Nothing,
    Asking,
    Found(PersonId),
    /// That number has no account.
    Nobody,
    Failed(String),
}

/// What the connection tells the window.
#[derive(Clone, Debug)]
pub enum News {
    Login(Login),
    /// Your own name and number.
    Me { id: PersonId, name: String, phone: String },
    /// Much has changed, everything has to be read again.
    Everything,
    /// New, or changed. It is in the database already.
    Message(Message),
    Status { chat: PersonId, ids: Vec<String>, status: Status },
    Typing { chat: PersonId, who: PersonId, on: bool },
    /// Seconds since 1970, if they let you know.
    Here { who: PersonId, now: bool, last: Option<i64> },
    /// Read on another device.
    Read { chat: PersonId },
    /// Older messages of this chat are in the database now.
    Older { chat: PersonId, end: bool },
    Person(Person),
    Chat(ChatRow),
    Lookup { phone: String, found: Lookup },
    /// The reactions on a message are these now. It is in the database already.
    Reactions { chat: PersonId, id: String, reactions: Vec<Reaction> },
    /// How much of a file has come or gone, from 0 to 1.
    Part { chat: PersonId, id: String, part: f32 },
    /// The file of a message is on this PC now, or it can't be had.
    File { chat: PersonId, id: String, file: Result<PathBuf, String> },
    /// Who is in this group.
    Members { chat: PersonId, who: Vec<PersonId> },
    /// The messages that are pinned in this chat, the newest first.
    Pins { chat: PersonId, list: Vec<Message> },
    /// Everything in this chat up to this time is gone, or the whole chat.
    /// With 0 nothing was, and it has to be read again.
    Cleared { chat: PersonId, upto: i64, starred: bool, whole: bool },
    /// What people chose in a poll. It is in the database already.
    Votes { chat: PersonId, id: String, votes: Vec<Vote> },
    /// Voice messages that were listened to.
    Heard { chat: PersonId, ids: Vec<String> },
    /// A message can't go out later, what it said comes back.
    NotLater { chat: PersonId, text: String, why: String },
    /// What is behind an address, or that there is nothing to show.
    Peeked { url: String, found: Option<More> },
    /// The message is gone from this PC.
    Gone { chat: PersonId, id: String },
    /// Somebody calls. This app can only say no in stage 2.
    /// `who` is the group if it is a call of a group, `by` the one who calls.
    Ringing { who: PersonId, by: PersonId, id: String, video: bool, on: bool },
    /// Something happened in the call with this number.
    OnCall { turn: u32, what: CallNews },
    /// The address of a new call, or what went wrong.
    CallAddress(Result<String, String>),
    Blocked { who: PersonId, on: bool },
    Group(GroupInfo),
    /// This chat is there now, and wants to be opened.
    Made(PersonId),
    /// What somebody says about themselves, and their name behind the "@".
    About { who: PersonId, about: String, user: String },
    /// 60 digits that are the same on both sides, or why there are none.
    Code { who: PersonId, code: Result<String, String> },
    /// All channels you follow, or one that was looked up.
    Channels(Vec<Channel>),
    Channel(Result<Channel, String>),
    /// Who looked at your status post.
    Viewers { id: String, who: Vec<PersonId> },
    /// Who has one of your messages.
    Readers { chat: PersonId, id: String, who: Vec<Reader> },
    /// Somebody put an emoji on one of your messages, which says `to`.
    Reacted { chat: PersonId, who: PersonId, emoji: String, to: String, time: i64 },
    /// All sticker packs on this PC.
    Packs(Vec<Pack>),
    /// A pack was fetched: its name, or why not.
    PackCame(Result<String, String>),
    /// Whose status posts are not wanted.
    Hushed(Vec<PersonId>),
    Call(Call),
    /// Who may see and do what: pairs of WhatsApp's own words.
    Privacy(Vec<(String, String)>),
    /// Something you did went wrong, in plain words.
    Problem(String),
}

/// What the window asks the connection to do.
#[derive(Clone, Debug)]
pub enum Ask {
    /// Get a code for this number instead of a QR code. Digits only.
    Phone(String),
    /// Start over after the codes ran out or something failed.
    Again,
    Send { message: Message, answers: Option<(PersonId, String)> },
    /// Copies of these messages go to these chats.
    Forward { from: PersonId, ids: Vec<String>, to: Vec<PersonId> },
    /// Who has one of your messages, answered with `News::Readers`.
    Readers { chat: PersonId, id: String },
    /// The sticker packs that are here, answered with `News::Packs`.
    Packs,
    /// Fetches the sticker pack in a message.
    PackFrom { chat: PersonId, id: String },
    /// Fetches the one with this name at the end of its address.
    PackAt(String),
    DropPack(String),
    /// Sends the file at `path`. The message says what it is: `kind` and
    /// `more`, `text` is what is written below it, `detail` its name or how
    /// long it is. `once`: it can be opened once.
    SendFile { message: Message, path: PathBuf, answers: Option<(PersonId, String)>, album: Option<String>, once: bool },
    /// Your choice in a poll.
    Vote { chat: PersonId, id: String, picks: Vec<usize> },
    /// You listened to a voice message.
    Heard { chat: PersonId, id: String },
    /// Takes a message back that would go out later.
    NotLater { chat: PersonId, id: String },
    /// How somebody is called in your contacts. Nothing: not there any more.
    Contact { who: PersonId, name: Option<String> },
    /// What is behind an address?
    Peek(String),
    /// Fetches the file of a message, answered with `News::File`.
    Fetch { chat: PersonId, id: String },
    /// Your reaction on a message. An empty one takes it back.
    React { chat: PersonId, id: String, emoji: String },
    Edit { chat: PersonId, id: String, text: String, mentions: Vec<Mention> },
    /// For everyone, or only for you on all your devices.
    Delete { chat: PersonId, id: String, everyone: bool },
    Star { chat: PersonId, id: String, on: bool },
    /// Pins a message for everybody in its chat, for a week.
    PinMessage { chat: PersonId, id: String, on: bool },
    /// A message that would disappear stays, for everybody in its chat.
    Keep { chat: PersonId, id: String, on: bool },
    /// New messages of this chat disappear after so many seconds, 0: never.
    Timer { chat: PersonId, seconds: u32 },
    /// Everything that was said up to this time goes, except what is starred.
    /// With `whole` that goes, too, and the chat itself.
    Clear { chat: PersonId, upto: i64, whole: bool },
    /// Tells WhatsApp that this person or group is a problem.
    Report { chat: PersonId },
    /// The photos after this belong together. `id` is its own.
    Album { chat: PersonId, id: String, photos: u32 },
    Pin { chat: PersonId, on: bool },
    /// Until when, as in [`ChatRow::muted`].
    Mute { chat: PersonId, until: i64 },
    Archive { chat: PersonId, on: bool },
    /// Marked as unread by hand, or not any more.
    Mark { chat: PersonId, on: bool },
    Block { who: PersonId, on: bool },
    /// Everything about a group, answered with `News::Group`.
    Group(PersonId),
    GroupChange { chat: PersonId, what: GroupChange },
    NewGroup { name: String, who: Vec<PersonId>, photo: Option<PathBuf> },
    /// The letters at the end of an address to join a group.
    Join(String),
    About(PersonId),
    Code(PersonId),
    /// Posts a status. With a `path` it is a photo or a video.
    Post { message: Message, path: Option<PathBuf> },
    /// You looked at this post.
    Looked { id: String },
    /// Who looked at yours?
    Viewers(String),
    /// Posts of this person are not wanted, or are again.
    Hush { who: PersonId, on: bool },
    Channels,
    /// The letters at the end of the address of a channel.
    FindChannel(String),
    Follow { chat: PersonId, on: bool },
    HushChannel { chat: PersonId, on: bool },
    Privacy,
    SetPrivacy { what: String, value: String },
    /// How long messages stay in chats that are new, in seconds.
    NewTimer(u32),
    KeepArchived(bool),
    Yourself(Yourself),
    /// The colors of a chat. `wall`: the picture behind it, an empty path for
    /// none. What is `None` stays.
    Look { chat: PersonId, paint: Option<u8>, wall: Option<PathBuf> },
    /// Everybody in the chat gets the picture that is behind it here.
    ShareWall(PersonId),
    /// Hides a chat on all devices, or shows it again.
    Lock { chat: PersonId, on: bool },
    /// Takes the files of these messages off this PC, or all of a chat.
    Free { chat: PersonId, ids: Option<Vec<String>> },
    /// Calls, answers or joins. `turn` is the number of this call from now on.
    Dial { turn: u32, to: Dial, video: bool, wires: Wires },
    InCall { turn: u32, what: CallDo },
    /// Makes an address where everybody can join a call.
    CallAddress { video: bool },
    /// Says no to a call.
    Refuse { who: PersonId, id: String },
    Typing { chat: PersonId, on: bool },
    /// A chat was opened: say whether that person is here, get its picture.
    Watch(PersonId),
    /// Everything in it was seen.
    Read(PersonId),
    /// Get older messages from the phone.
    Older(PersonId),
    /// A phone number, only digits, or "@name", maybe with a key behind it.
    Lookup(String),
    /// Whether you are here yourself.
    Here(bool),
    LogOut,
    Stop,
}

/// The paint that is nearest to what WhatsApp calls its colors.
pub fn paint_named(scheme: &str) -> Option<u8> {
    let s = scheme.to_lowercase();
    let near: [(&[&str], u8); 7] = [
        (&["yellow", "gold", "sun", "butter"], 1),
        (&["orange", "peach", "coral", "amber", "brown"], 2),
        (&["pink", "rose", "red", "magenta", "berry"], 3),
        (&["purple", "lilac", "lavender", "violet", "plum"], 4),
        (&["blue", "sky", "ocean", "navy", "indigo"], 5),
        (&["mint", "teal", "aqua", "cyan", "emerald"], 6),
        (&["lime", "green", "olive", "forest"], 7),
    ];
    near.iter().find(|(words, _)| words.iter().any(|w| s.contains(w))).map(|n| n.1)
}

/// Until when a chat is muted, from what the phone says. There -1, or no time
/// at all, means always.
pub fn muted_until(muted: bool, end: Option<i64>) -> i64 {
    match end {
        _ if !muted => 0,
        Some(end) if end > 0 => end,
        _ => i64::MAX,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn always_muted_is_muted() {
        assert_eq!(muted_until(true, Some(-1)), i64::MAX);
        assert_eq!(muted_until(true, Some(0)), i64::MAX);
        assert_eq!(muted_until(true, None), i64::MAX);
        assert_eq!(muted_until(true, Some(1_800_000_000_000)), 1_800_000_000_000);
        assert_eq!(muted_until(false, Some(-1)), 0);
    }
}
