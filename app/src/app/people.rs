//! Made-up people and messages, for trying the design and for the pictures of
//! the tests. Real chats never go through here.

use std::collections::HashMap;

use glass_kit::prelude::*;

use super::talk::{Chat, Face, Have, Line, Older};
use crate::model::{ChatRow, Kind, Message, Person, PersonId, Quoted, Status};

pub const MILK: Color = Color::hex(0xf3f6f4);
pub const INK: Color = Color::hex(0x12191c);
const APRICOT: Color = Color::hex(0xffb36b);
const LAGOON: Color = Color::hex(0x62d6d1);
const IRIS: Color = Color::hex(0xafa2ff);
const ROSE: Color = Color::hex(0xff93ab);
const CITRON: Color = Color::hex(0xe6e070);
const SKY: Color = Color::hex(0x86c4ff);

/// Yourself, in the made-up chats.
pub const ME: &str = "me";

/// Color, and which of the scenes is the picture.
fn look(name: &str) -> (Color, Option<usize>) {
    match name {
        "Maya" => (APRICOT, Some(0)),
        "Arjun" => (LAGOON, None),
        "Noor" => (IRIS, None),
        "Dad" => (SKY, Some(2)),
        "Ines" => (ROSE, None),
        "Tomás" => (CITRON, Some(1)),
        "June" => (LAGOON, None),
        "Ravi" => (APRICOT, None),
        "Sofia" => (IRIS, Some(3)),
        "Ben" => (SKY, None),
        "Leila" => (CITRON, None),
        _ => (ROSE, None),
    }
}

/// The made-up people have ids that are their names.
pub fn color(id: &str) -> Color {
    look(id).0
}

fn face(name: &str, scenes: &[ImageId]) -> Face {
    let (color, scene) = look(name);
    Face { letter: name.chars().take(1).collect(), color, image: scene.map(|s| scenes[s]) }
}

struct Maker {
    chats: Vec<Chat>,
    count: usize,
    now: i64,
    /// The pictures in messages, by the id of the message.
    pictures: HashMap<String, ImageId>,
    scenes: Vec<ImageId>,
}

/// One made-up message: who (nobody for yourself) and what.
type Said<'a> = (&'a str, &'a str, Extra);

#[derive(Clone, Copy, PartialEq)]
enum Extra {
    No,
    Photo(usize),
    Voice(&'static str),
    File(&'static str),
}
use Extra::{File, No, Photo, Voice};

impl Maker {
    /// `ago`: how many minutes ago the last message was.
    fn chat(&mut self, name: &str, about: &str, who: &[&str], unread: u32, ago: i64, all: &[Said]) {
        let row = ChatRow {
            id: name.into(),
            group: who.len() > 1,
            name: name.into(),
            unread,
            last: self.now - ago * 60_000,
            members: about.parse().unwrap_or(0),
            complete: true,
            ..Default::default()
        };
        let mut c = Chat {
            row,
            name: name.into(),
            short: name.into(),
            faces: who.iter().map(|w| face(w, &self.scenes)).collect(),
            have: Have::Newest,
            older: Older::None,
            here: about == "here",
            members: if who.len() > 1 { who.iter().map(|w| w.to_string()).chain([ME.into()]).collect() } else { Vec::new() },
            ..Default::default()
        };
        let filmed = std::env::var_os("FILM_PLAN").is_some();
        for (n, (from, text, extra)) in all.iter().enumerate() {
            self.count += 1;
            let id = format!("made-up {}", self.count);
            let (kind, detail) = match extra {
                No => (Kind::Text, ""),
                Photo(s) => {
                    self.pictures.insert(id.clone(), self.scenes[*s]);
                    (Kind::Photo, "")
                }
                Voice(long) => (Kind::Voice, *long),
                File(name) => (Kind::File, *name),
            };
            let time = self.now - (ago + (all.len() - 1 - n) as i64 * 4) * 60_000;
            let m = Message {
                id,
                chat: name.into(),
                sender: if from.is_empty() { ME.into() } else { from.to_string() },
                own: from.is_empty(),
                time,
                kind,
                text: text.to_string(),
                detail: detail.into(),
                // In the film they are on this PC.
                more: match extra {
                    Voice(_) if filmed => crate::model::More::Voice { wave: (0..64).map(|n| (22.0 + 68.0 * ((n as f32 * 0.37).sin() * (n as f32 * 0.21).cos()).abs()) as u8).collect(), song: false },
                    _ => Default::default(),
                },
                media: matches!(extra, File(_)).then(|| crate::model::Media { size: 184_000, file: Some("Cabin booking.pdf".into()), ..Default::default() }).filter(|_| filmed),
                status: if n + 1 < all.len() { Status::Read } else { Status::Delivered },
                ..Default::default()
            };
            c.messages.push(Line::new(m));
        }
        self.chats.push(c);
    }
}

/// Puts `count` older messages before the ones that are there.
pub fn fill(chat: &mut Chat, count: usize) {
    let words = "The lake was so quiet this morning that we could hear the ferry long before we saw it come around the point";
    let first = chat.messages.first().map_or(0, |m| m.time);
    let (id, other) = (chat.row.id.clone(), chat.row.id.clone());
    let old = (0..count).map(|n| {
        let text: Vec<&str> = words.split(' ').take(3 + n * 7 % 18).collect();
        let own = n % 3 == 0;
        Line::new(Message {
            id: format!("older {id} {n}"),
            chat: id.clone(),
            sender: if own { ME.into() } else { other.clone() },
            own,
            time: first - (count - n) as i64 * 11 * 60_000,
            text: format!("{}: {}", n + 1, text.join(" ")),
            status: Status::Read,
            ..Default::default()
        })
    });
    chat.messages = old.chain(std::mem::take(&mut chat.messages)).collect();
    chat.version += 1;
}

/// Another made-up message of somebody, just now.
pub fn message(chat: &Chat, from: &str, text: &str, n: usize) -> Message {
    Message { id: format!("new {n}"), chat: chat.row.id.clone(), sender: from.into(), time: super::talk::now(), text: text.into(), ..Default::default() }
}

/// What a made-up chat says about itself besides messages.
pub fn quote(m: &Message) -> Quoted {
    Quoted { id: m.id.clone(), sender: m.sender.clone(), text: m.brief() }
}

pub struct World {
    /// In this order they get their places.
    pub chats: Vec<Chat>,
    pub people: HashMap<PersonId, Person>,
    pub pictures: HashMap<String, ImageId>,
}

pub fn world(scenes: &[ImageId], now: i64) -> World {
    let mut m = Maker { chats: Vec::new(), count: 0, now, pictures: HashMap::new(), scenes: scenes.to_vec() };
    m.chat(
        "Maya",
        "here",
        &["Maya"],
        3,
        2,
        &[
            ("Maya", "The *7:40* ferry is cancelled. Next one is 9:15.", No),
            ("Maya", "Fog over the whole lake", Photo(0)),
            ("", "Then breakfast first. I’ll move the car booking.", No),
            ("Maya", "", Voice("0:23")),
            ("", "", File("Cabin booking.pdf")),
            ("Maya", "Got it. Bring the blue jacket, it’s colder up there 🧥", No),
            ("", "Packed. See you at the pier at nine", No),
        ],
    );
    m.chat(
        "Sunday climbers",
        "5",
        &["Arjun", "Ines", "Tomás"],
        4,
        11,
        &[
            ("Tomás", "Hall is booked, ten to one", No),
            ("Tomás", "I have both ropes. Topo: example.com/wall", No),
            ("Arjun", "Can someone pick me up at the station?", No),
            ("", "I can. 9:30 at the east exit", No),
            ("Ines", "First time on lead, be nice", No),
            ("Arjun", "You’ll be fine. We’ll start on the easy wall", No),
        ],
    );
    m.chat(
        "Dad",
        "",
        &["Dad"],
        0,
        60 * 26,
        &[("Dad", "Did you get the tickets?", No), ("", "Yes, both. Seats together", No), ("Dad", "The roof this morning", Photo(2)), ("Dad", "Call when you land", No)],
    );
    m.chat("Noor", "", &["Noor"], 1, 14, &[("Noor", "Are you still up for Thursday?", No), ("", "Yes! What time?", No), ("Noor", "", Voice("0:41"))]);
    m.chat(
        "Sofia",
        "",
        &["Sofia"],
        0,
        90,
        &[("Sofia", "Last wall is hung", Photo(3)), ("", "It looks wonderful", No), ("Sofia", "See you at the opening then", No)],
    );
    m.chat("Tomás", "", &["Tomás"], 2, 95, &[("Tomás", "Which rope did you buy?", No), ("", "60 m, 9.8 mm", No)]);
    m.chat("Arjun", "", &["Arjun"], 0, 120, &[("", "Lab report is the 12th, right?", No), ("Arjun", "The _9th_, not the 12th", No)]);
    m.chat("Flat 4B", "4", &["June", "Ravi", "Ben"], 0, 150, &[("Ravi", "Is it cold for everyone?", No), ("June", "Heating is back on", No)]);
    m.chat("Ines", "", &["Ines"], 0, 180, &[("", "Your shoes are in my car", No), ("Ines", "Thank you!!", No)]);
    m.chat("June", "", &["June"], 0, 200, &[("June", "I’m at the studio until six", No)]);
    m.chat("Ben", "", &["Ben"], 0, 210, &[("Ben", "Found your charger", No)]);
    m.chat("Leila", "", &["Leila"], 0, 60 * 30, &[("Leila", "Happy birthday!", No), ("", "🎉", No)]);
    m.chat("Oskar", "", &["Oskar"], 0, 60 * 50, &[("", "Thanks for the lift", No)]);
    // Two more than there are places: they are found, but not seen.
    m.chat("Mirela", "", &["Mirela"], 0, 60 * 24 * 9, &[("Mirela", "The keys are with the neighbour", No)]);
    m.chat("Book club", "8", &["June", "Leila", "Noor"], 0, 60 * 24 * 12, &[("June", "Chapter four for next week", No)]);
    let people = m
        .chats
        .iter()
        .filter(|c| !c.group())
        .map(|c| c.name.clone())
        .chain(["Ravi".into(), "Yuki".into(), "Zoë".into(), "Carla Montenegro-Vasquez".into()])
        .enumerate()
        .map(|(n, name)| (name.clone(), Person { id: name.clone(), name, phone: format!("4477009000{n:02}"), ..Default::default() }))
        .collect();
    World { chats: m.chats, people, pictures: m.pictures }
}

/// The chats of a second made-up account, to try switching.
pub fn other_world(scenes: &[ImageId], now: i64) -> World {
    let mut m = Maker { chats: Vec::new(), count: 1000, now, pictures: HashMap::new(), scenes: scenes.to_vec() };
    m.chat("Rosa", "here", &["Rosa"], 1, 5, &[("", "Is the room free at ten?", No), ("Rosa", "From half past ten", No)]);
    m.chat("Workshop", "6", &["Karl", "Lena", "Omar"], 0, 40, &[("Karl", "Delivery comes at noon", No), ("Lena", "I’ll be there", No)]);
    for (n, name) in ["Karl", "Lena", "Omar", "Yuki"].into_iter().enumerate() {
        m.chat(name, "", &[name], 0, 60 + n as i64 * 50, &[(name, "See you tomorrow", No)]);
    }
    let people = m.chats.iter().map(|c| (c.name.clone(), Person { id: c.name.clone(), name: c.name.clone(), ..Default::default() })).collect();
    World { chats: m.chats, people, pictures: m.pictures }
}

// ----- made-up files -----

/// A film of two seconds: a light that wanders over water.
pub fn film_file(file: &std::path::Path, w: u32, h: u32) -> Result<(), String> {
    let mut out = glass_kit::film::Writer::new(file, w, h, 1_500_000, Some(48_000))?;
    let mut p = vec![255u8; (w * h * 4) as usize];
    for n in 0..60 {
        let t = n as f32 / 60.0;
        for y in 0..h {
            for x in 0..w {
                let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
                let d = ((fx - 0.2 - 0.6 * t).powi(2) + (fy - 0.4).powi(2)).sqrt();
                let light = (1.0 - d * 3.0).max(0.0);
                let wave = (fy * 40.0 + (fx * 9.0 + t * 12.0).sin() * 2.0).sin() * 0.06 * fy;
                let o = ((y * w + x) * 4) as usize;
                p[o] = ((0.10 + 0.8 * light + wave) * 255.0).clamp(0.0, 255.0) as u8;
                p[o + 1] = ((0.28 + 0.3 * (1.0 - fy) + 0.45 * light + wave) * 255.0).clamp(0.0, 255.0) as u8;
                p[o + 2] = ((0.36 + 0.3 * (1.0 - fy) + 0.1 * light + wave) * 255.0).clamp(0.0, 255.0) as u8;
            }
        }
        out.picture(&p, n as f64 / 30.0, 1.0 / 30.0)?;
        out.sound(&(0..1600).map(|i| (((n * 1600 + i) as f32 * 0.03).sin() * 5000.0) as i16).collect::<Vec<_>>())?;
    }
    out.end()
}

/// A sticker of `count` pictures: a moon that breathes. One picture rests.
pub fn sticker_file(count: u32) -> Vec<u8> {
    use glass_kit::image;
    let size = 160u32;
    let one = |n: u32| {
        let r = 52.0 + 14.0 * (n as f32 / count as f32 * std::f32::consts::TAU).sin();
        let p = image::RgbaImage::from_fn(size, size, |x, y| {
            let at = |cx: f32, cy: f32, r: f32| (r - ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt()).clamp(0.0, 1.0);
            let on = at(80.0, 80.0, r) * (1.0 - at(104.0, 66.0, r * 0.82));
            image::Rgba([255, 214, 120, (on * 255.0) as u8])
        });
        let mut out = std::io::Cursor::new(Vec::new());
        let _ = p.write_to(&mut out, image::ImageFormat::WebP);
        out.into_inner()
    };
    if count < 2 {
        return one(0);
    }
    let chunk = |name: &[u8; 4], data: &[u8]| {
        let mut c = name.to_vec();
        c.extend((data.len() as u32).to_le_bytes());
        c.extend(data);
        c.extend(vec![0; data.len() % 2]);
        c
    };
    let three = |v: u32| v.to_le_bytes()[..3].to_vec();
    let mut body = b"WEBP".to_vec();
    body.extend(chunk(b"VP8X", &[vec![0x12, 0, 0, 0], three(size - 1), three(size - 1)].concat()));
    body.extend(chunk(b"ANIM", &[0; 6]));
    for n in 0..count {
        let frame = one(n);
        // What comes after "RIFF", its length and "WEBP" is the picture.
        let head = [three(0), three(0), three(size - 1), three(size - 1), three(80), vec![2]].concat();
        body.extend(chunk(b"ANMF", &[head, frame[12..].to_vec()].concat()));
    }
    chunk(b"RIFF", &body)
}

impl super::Pools {
    /// Posts, channels, calls and a group for the made-up account.
    pub(super) fn sheets_made_up(&mut self) {
        use crate::model::*;
        if self.chat_of("Sunday climbers").is_none() {
            return;
        }
        let now = super::talk::now();
        let hour = 3_600_000;
        let post = |n: usize, who: &str, ago: i64, m: Message| Message { id: format!("post {n}"), chat: STATUS.into(), sender: who.into(), own: who == ME, time: now - ago, status: Status::Sent, ..m };
        let words = |t: &str, paint: usize| Message { text: t.into(), more: More::Paint { color: PAINTS[paint] }, ..Default::default() };
        let photo = |t: &str| Message { kind: Kind::Photo, text: t.into(), ..Default::default() };
        let posts = [
            post(0, "Sofia", 9 * hour, photo("Before the doors open")),
            post(1, "Dad", 7 * hour, words("The apples are ripe. Come and get some.", 3)),
            post(2, "Maya", 3 * hour, photo("Fog over the whole lake")),
            post(3, "Maya", 2 * hour, words("The ferry goes again!", 0)),
            post(4, "Tomás", hour, words("Has anybody seen a green rope? It was in the hall on Sunday and someone must have taken it by mistake.", 4)),
            post(5, ME, hour * 5, photo("Packed")),
            post(6, "Maya", hour / 2, photo("")),
        ];
        let k = self.chat_or_new(STATUS);
        for (n, mut m) in posts.into_iter().enumerate() {
            m.heard = m.sender == "Dad";
            if m.kind == Kind::Photo {
                self.pictures.insert(m.id.clone(), self.scenes[n % self.scenes.len()]);
            }
            self.chats[k].put(m);
        }
        self.chats[k].messages.sort_by_key(|m| m.time);
        self.chats[k].have = Have::Newest;

        for (id, name, about, followers) in [("lake@newsletter", "Lake and weather", "Water, wind and ferries, every morning at seven.", 18_400), ("wall@newsletter", "The climbing wall", "New routes and when the hall is open.", 912)] {
            self.people.insert(id.into(), Person { id: id.into(), push: name.into(), ..Default::default() });
            let k = self.chat_or_new(id);
            (self.chats[k].have, self.chats[k].older) = (Have::Newest, Older::None);
            self.chats[k].row.complete = true;
            self.sheets.channels.get_or_insert_default().push(Channel { id: id.into(), name: name.into(), about: about.into(), followers, follows: true, ..Default::default() });
        }
        let k = self.chat_or_new("lake@newsletter");
        let said = [("Good morning. 9 degrees, fog until ten, then sun.", 26, 412), ("The 7:40 ferry does not run today. The next one is at 9:15.", 3, 1_250)];
        for (n, (t, ago, count)) in said.into_iter().enumerate() {
            let reactions = vec![Reaction { emoji: "👍".into(), count, ..Default::default() }, Reaction { emoji: "🙏".into(), count: count / 7, ..Default::default() }];
            self.chats[k].put(Message { id: format!("news {n}"), chat: "lake@newsletter".into(), sender: "lake@newsletter".into(), text: t.into(), time: now - ago * hour, reactions, ..Default::default() });
        }
        let which = More::Poll { options: vec!["Later in the evening".into(), "Earlier in the morning".into()], most: 1, right: None, by: String::new() };
        let vote = |n, count| Vote { who: String::new(), picks: vec![n], time: count };
        self.chats[k].put(Message { id: "news 2".into(), chat: "lake@newsletter".into(), sender: "lake@newsletter".into(), kind: Kind::Poll, detail: "When should the ferry run more often?".into(), more: which, votes: vec![vote(0, 2_310), vote(1, 1_044)], time: now - hour, ..Default::default() });
        self.chats[k].row.unread = 2;

        let call = |n: usize, who: &str, own, video, group, ago: i64, long, ended| Call { id: format!("call {n}"), who: who.into(), own, video, group, time: now - ago, long, ended };
        self.sheets.calls = vec![
            call(0, "Dad", false, false, false, hour * 2, 0, Ended::Missed),
            call(1, "Maya", true, true, false, hour * 6, 1_260, Ended::Talked),
            call(2, "Sunday climbers", false, false, true, hour * 27, 640, Ended::Talked),
            call(3, "Noor", true, false, false, hour * 50, 0, Ended::Refused),
            call(4, "Sofia", false, false, false, hour * 75, 90, Ended::Elsewhere),
            call(5, "Maya", false, true, false, hour * 76, 2_880, Ended::Talked),
            call(6, "Tomás", true, false, false, hour * 98, 340, Ended::Talked),
            call(7, "Ines", false, false, false, hour * 99, 0, Ended::Refused),
            call(8, "Maya", false, true, false, hour * 123, 0, Ended::Missed),
            call(9, "Dad", true, false, false, hour * 146, 1_510, Ended::Talked),
        ];
        let member = |who: &str, admin, label: &str| Member { who: who.into(), admin, owner: false, label: label.into() };
        self.sheets.groups.insert(
            "Sunday climbers".into(),
            GroupInfo {
                chat: "Sunday climbers".into(),
                name: "Sunday climbers".into(),
                about: "Every Sunday, ten to one, in hall 2. New people are welcome, we have shoes and ropes.".into(),
                made: now - 400 * 24 * hour,
                members: vec![member(ME, true, ""), member("Ines", false, "First time on lead"), member("Tomás", true, "Brings the ropes"), member("Arjun", false, ""), member("Zoë", false, "")],
                adds: true,
                approval: true,
                shares: true,
                link: "https://chat.whatsapp.com/MadeUpMadeUp12".into(),
                asking: vec!["Ravi".into()],
                ..Default::default()
            },
        );
        for (who, about, user) in [("Ines", "Learning to fall", "ines.climbs"), ("Maya", "On the water", ""), (ME, "Usually outside", "alex.winter")] {
            self.sheets.abouts.insert(who.into(), (about.into(), user.into()));
        }
        self.sheets.codes.insert("Maya".into(), Ok((0..60).map(|n| char::from(b'0' + ((n * 7 + n / 3) % 10) as u8)).collect()));
        self.sheets.privacy = [("last", "contacts"), ("online", "match_last_seen"), ("profile", "all"), ("status", "contacts"), ("groupadd", "contacts"), ("calladd", "known"), ("readreceipts", "all"), ("defense", "off")].map(|(a, b)| (a.to_string(), b.to_string())).to_vec();
        let kept = [("Sunday climbers", 412_000_000, 184), ("Dad", 154_000_000, 63), ("Maya", 96_500_000, 41), ("Noor", 61_000_000, 30), ("Ines", 27_400_000, 12), (STATUS, 18_200_000, 9)];
        self.sheets.rooms = Some(kept.map(|(chat, bytes, files)| Room { chat: chat.into(), bytes, files }).to_vec());
        self.hide_some();
    }
}

/// Files of a chat that add up to so much, for the settings.
pub fn files(chat: &str, bytes: u64, count: u32) -> Vec<Message> {
    let kinds = [(Kind::Video, "video/mp4"), (Kind::Photo, "image/jpeg"), (Kind::File, "application/pdf"), (Kind::Photo, "image/jpeg"), (Kind::Voice, "audio/ogg")];
    let count = count.min(super::sheets::MOST as u32);
    // Each one a bit smaller than the one before.
    let share = |n: u32| 1.0 / (n as f64 + 1.6).powf(1.3);
    let sum: f64 = (0..count).map(share).sum();
    (0..count)
        .map(|n| {
            let (kind, mime) = kinds[(n as usize * 3 + n as usize / 4) % kinds.len()];
            let size = (bytes as f64 * share(n) / sum) as u64;
            let detail = if kind == Kind::File { format!("Route {n}.pdf") } else { String::new() };
            Message { id: format!("{chat} file {n}"), chat: chat.into(), sender: chat.into(), kind, detail, media: Some(crate::model::Media { mime: mime.into(), size, ..Default::default() }), time: 1_700_000_000_000, ..Default::default() }
        })
        .collect()
}
