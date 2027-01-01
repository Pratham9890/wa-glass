//! The connection of one account to WhatsApp. It has its own threads, writes
//! everything into the database of the account first and then tells the
//! window. The window only sees `News` and sends `Ask`.
//!
//! Nothing about people or messages is ever printed or logged here.

#[path = "link/read.rs"]
mod read;
#[path = "link/files.rs"]
mod files;
#[path = "link/packs.rs"]
pub mod packs;
#[path = "link/pass.rs"]
pub mod pass;
#[path = "link/talk.rs"]
mod talk;
#[path = "link/theme.rs"]
mod theme;
#[path = "link/extra.rs"]
pub mod extra;
#[path = "link/manage.rs"]
pub mod manage;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use tokio::runtime::Runtime;
use tokio::sync::Semaphore;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use whatsapp_rust::download::{DownloadLimits, DownloadParams, MediaType};
use whatsapp_rust::media::{DocumentOptions, ImageOptions};
use whatsapp_rust::pair_code::PairCodeOptions;
use whatsapp_rust::prelude::*;
use whatsapp_rust::wacore_binary::JidExt as _;
use whatsapp_rust::{InboundDurabilityHook, MediaRetryResult, MediaReuploadRequest, MessageRef, ProfilePictureRequest, ProfilePictureTarget, ProfilePictureType};

use crate::model::{ALL, Ask, STATUS, is_channel, Kind, Login, Lookup, Media, Mention, Message, More, News, Person, PersonId, Status};
use crate::store::{ChatChange, PersonChange, Store};
use read::{Came, Said};
pub use extra::seconds as long_of;
pub use read::length;

/// Tells the window. Returns whether it still listens.
pub type Teller = Arc<dyn Fn(News) -> bool + Send + Sync>;

/// Pictures of people are fetched for this many chats, one after the other.
const FACES: usize = 40;
/// Older messages are asked for in this many.
const OLDER: i32 = 50;
/// Files are fetched in this many at a time, beside the rest.
const FETCHING: usize = 3;
/// How long a message of your own can still be changed, in milliseconds.
const CHANGEABLE: i64 = 15 * 60 * 1000;
/// The most people of the phone's block list that are read.
const BLOCKED: usize = 500;
/// How often what has disappeared is looked for.
const SWEEP: Duration = Duration::from_secs(20);

/// One set of threads for all accounts.
fn threads() -> &'static Runtime {
    static ALL: OnceLock<Runtime> = OnceLock::new();
    ALL.get_or_init(|| tokio::runtime::Builder::new_multi_thread().worker_threads(3).thread_name("connection").enable_all().build().expect("threads"))
}

/// Said when WhatsApp no longer talks to this version.
pub const OUTDATED: &str = "WhatsApp needs a newer version of WA Glass. Look for it in Settings, Keys and updates.";

/// The window's end of one connection.
pub struct Link {
    ask: UnboundedSender<Ask>,
}

impl Link {
    /// Connects the account in this folder, or shows a code to link it.
    pub fn start(folder: &Path, store: Store, tell: Teller) -> Self {
        let (ask, asked) = unbounded_channel();
        let inner = Arc::new(Inner {
            folder: folder.into(),
            store,
            tell,
            client: Mutex::new(None),
            alias: Mutex::default(),
            fresh: AtomicBool::new(false),
            dead: AtomicBool::new(false),
            by_phone: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            leaving: AtomicBool::new(false),
            sync: Mutex::default(),
            older: Mutex::default(),
            faces: Mutex::default(),
            fetching: Mutex::default(),
            fetch_slots: Semaphore::new(FETCHING),
            before: Mutex::default(),
            by_lid: Mutex::default(),
            lines: Mutex::default(),
            turns: files::Turns::default(),
            later: tokio::sync::Mutex::default(),
            send_slots: Semaphore::new(FETCHING),
        });
        files::sweep_halves(folder);
        threads().spawn(sweep(inner.clone()));
        threads().spawn(async move {
            run(inner.clone(), asked).await;
            inner.closed.store(true, SeqCst);
            if inner.leaving.load(SeqCst) {
                remove(inner.folder.clone());
            }
        });
        Self { ask }
    }
    pub fn ask(&self, what: Ask) {
        let _ = self.ask.send(what);
    }
}

/// A new id for a message, in the form WhatsApp's own apps use.
pub fn new_id() -> String {
    use std::hash::{BuildHasher, Hasher, RandomState};
    let part = || {
        let mut h = RandomState::new().build_hasher();
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
        h.finish()
    };
    format!("3EB0{:016X}{:02X}", part(), part() & 0xff)
}

/// Removes an account that was logged out. A file that is still open is
/// removed at the next start, see [`clean`].
fn remove(folder: PathBuf) {
    let _ = std::fs::write(folder.join("remove"), "");
    std::thread::spawn(move || {
        for _ in 0..20 {
            if std::fs::remove_dir_all(&folder).is_ok() || !folder.exists() {
                return;
            }
            // The mark may have gone with the first files.
            let _ = std::fs::write(folder.join("remove"), "");
            std::thread::sleep(Duration::from_millis(300));
        }
    });
}

/// Removes what [`remove`] could not remove the last time.
pub fn clean(accounts: &Path) {
    for e in std::fs::read_dir(accounts).into_iter().flatten().flatten() {
        if e.path().join("remove").exists() {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// Long numbers could be phone numbers, so they are never shown in an error.
fn hide_numbers(text: &str) -> String {
    let mut out = String::new();
    let mut run = String::new();
    for c in text.chars().chain(std::iter::once('\0')) {
        if c.is_ascii_digit() {
            run.push(c);
            continue;
        }
        out.push_str(if run.len() > 5 { "…" } else { &run });
        run.clear();
        if c != '\0' {
            out.push(c);
        }
    }
    out
}

// ----- the files of an account -----

/// Where the files of this account are kept.
fn media_folder(folder: &Path) -> PathBuf {
    folder.join("media")
}

/// The end of a file, from what it is, never from a name somebody sent.
pub fn safe_ext(mime: &str) -> &'static str {
    let kind = mime.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    match kind.as_str() {
        "image/jpeg" | "image/jpg" => "jpg",
        "image/png" => "png",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/heic" | "image/heif" => "heic",
        "video/mp4" => "mp4",
        "video/3gpp" => "3gp",
        "video/quicktime" => "mov",
        "video/webm" => "webm",
        "audio/ogg" | "audio/opus" => "ogg",
        "audio/mpeg" | "audio/mp3" => "mp3",
        "audio/mp4" | "audio/m4a" | "audio/aac" => "m4a",
        "audio/amr" => "amr",
        "audio/wav" | "audio/x-wav" => "wav",
        "application/pdf" => "pdf",
        "application/zip" => "zip",
        "application/json" => "json",
        "application/rtf" => "rtf",
        "application/msword" => "doc",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => "docx",
        "application/vnd.ms-excel" => "xls",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "xlsx",
        "application/vnd.ms-powerpoint" => "ppt",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => "pptx",
        "text/plain" => "txt",
        "text/csv" => "csv",
        "text/html" => "html",
        "text/vcard" | "text/x-vcard" => "vcf",
        "application/vnd.android.package-archive" => "apk",
        _ => "bin",
    }
}

/// What a file of this PC probably is, from its end.
pub fn mime_of(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "mp4" | "m4v" => "video/mp4",
        "3gp" => "video/3gpp",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "ogg" | "opus" => "audio/ogg",
        "mp3" => "audio/mpeg",
        "m4a" | "aac" => "audio/mp4",
        "wav" => "audio/wav",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "json" => "application/json",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "txt" => "text/plain",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "vcf" => "text/vcard",
        _ => "application/octet-stream",
    }
}

/// The name a file has on this PC: the message it belongs to and its end,
/// never the name its sender gave it.
pub fn media_name(id: &str, mime: &str) -> String {
    let mut clean: String = id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(64).collect();
    if clean.is_empty() {
        clean.push_str("message");
    }
    format!("{clean}.{}", safe_ext(mime))
}

/// A small JPEG for a picture, and the size of the picture it came from.
pub fn preview(bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let picture = glass_kit::pics::upright(bytes)?.0;
    let (width, height) = (picture.width(), picture.height());
    let small = if width > 64 || height > 64 { picture.thumbnail(64, 64) } else { picture };
    let mut jpeg = Vec::new();
    let mut sink = std::io::Cursor::new(&mut jpeg);
    glass_kit::image::codecs::jpeg::JpegEncoder::new_with_quality(&mut sink, 70).encode_image(&small).ok()?;
    (!jpeg.is_empty()).then_some((jpeg, width, height))
}

/// Only the latest initial-history timeout on a live connection may
/// announce Online. A disconnect leaves the history unfinished for retry.
#[derive(Default)]
struct SyncClock {
    connected: bool,
    generation: u64,
}

impl SyncClock {
    fn connection(&mut self, up: bool) {
        self.connected = up;
        self.generation += 1;
    }

    fn arm(&mut self) -> Option<u64> {
        if !self.connected { return None; }
        self.generation += 1;
        Some(self.generation)
    }

    fn current(&self, ticket: u64) -> bool {
        self.connected && self.generation == ticket
    }
}

struct Inner {
    folder: PathBuf,
    store: Store,
    tell: Teller,
    client: Mutex<Option<Arc<Client>>>,
    /// The two ids of the same person: `…@lid` to `…@s.whatsapp.net`.
    alias: Mutex<HashMap<PersonId, PersonId>>,
    /// Linked just now, so the chats are still coming.
    fresh: AtomicBool,
    /// The session was ended, its keys are worth nothing.
    dead: AtomicBool,
    by_phone: AtomicBool,
    /// This connection is over for good.
    closed: AtomicBool,
    /// Everything of this account goes, too.
    leaving: AtomicBool,
    sync: Mutex<SyncClock>,
    /// Chats whose older messages were asked for.
    older: Mutex<HashSet<PersonId>>,
    /// Whose picture was asked for since the start.
    faces: Mutex<HashSet<PersonId>>,
    /// Files that are on their way, so the same one is never asked for twice.
    fetching: Mutex<HashSet<(PersonId, String)>>,
    /// A few files at a time, beside the rest.
    fetch_slots: Semaphore,
    /// What your own reaction was before you changed it, to put it back.
    before: Mutex<HashMap<(PersonId, String), String>>,
    /// Groups that name their people by `…@lid`.
    by_lid: Mutex<HashSet<PersonId>>,
    lines: Mutex<talk::Lines>,
    turns: files::Turns,
    /// Changes that wait for a connection go up one after the other, in the
    /// order they were made.
    later: tokio::sync::Mutex<()>,
    /// So many files go up at a time.
    send_slots: Semaphore,
}

/// Takes out messages whose time is over, as long as this connection is there.
async fn sweep(me: Arc<Inner>) {
    while !me.closed.load(SeqCst) {
        if let Ok((gone, files)) = me.store.expire(now()) {
            me.drop_files(files);
            for (chat, id) in gone {
                me.say(News::Gone { chat, id });
            }
        }
        tokio::time::sleep(SWEEP).await;
    }
}

/// The text with "@77" in place of "@Maya", and who that is. `who` holds the
/// ids as the chat wants them.
fn with_ids(text: &str, mentions: &[Mention], who: &[String]) -> (String, Vec<String>, bool) {
    let mut pairs: Vec<(&Mention, &String)> = mentions.iter().zip(who).collect();
    // "@Maya Lind" before "@Maya".
    pairs.sort_by_key(|p| std::cmp::Reverse(p.0.name.len()));
    let (mut out, mut ids, mut all) = (String::new(), Vec::new(), false);
    let mut rest = text;
    while let Some(at) = rest.find('@') {
        out.push_str(&rest[..=at]);
        rest = &rest[at + 1..];
        let Some((m, id)) = pairs.iter().find(|p| !p.0.name.is_empty() && rest.starts_with(&p.0.name)) else { continue };
        rest = &rest[m.name.len()..];
        if m.who == ALL {
            all = true;
            out.push_str(&m.name);
        } else {
            out.push_str(id.split(['@', ':']).next().unwrap_or_default());
            if !ids.contains(*id) {
                ids.push((*id).clone());
            }
        }
    }
    out.push_str(rest);
    (out, ids, all)
}

/// What waits its turn, in the order it was asked.
enum Line {
    Ask(Ask),
    /// A file that is up there already, only to be sent.
    Ready { message: Message, out: wa::Message },
}

/// Where a message of ours goes: the chat and the sender, both kept alive so
/// a [`MessageRef`] can point at them.
struct Place {
    chat: Jid,
    sender: Jid,
}

impl Place {
    fn new(chat: &str, message: &Message) -> Option<Self> {
        Some(Self { chat: Jid::from_str(chat).ok()?, sender: Jid::from_str(&message.sender).ok()? })
    }
    fn target<'a>(&'a self, id: &str, message: &Message) -> Option<MessageRef<'a>> {
        let id = MessageId::new(id).ok()?;
        let sender = (!message.sender.is_empty()).then_some(&self.sender);
        MessageRef::new(&self.chat, id, sender, message.own).ok()
    }
}

/// Stores what arrives before WhatsApp is told that it did, so nothing is
/// lost if the PC goes off in between.
struct Keeper(Arc<Inner>);

#[async_trait::async_trait]
impl InboundDurabilityHook for Keeper {
    async fn on_messages(&self, client: Arc<Client>, batch: &[InboundMessage]) -> whatsapp_rust::HookResult<()> {
        self.0.arrived(&client, batch).await.map_err(|e| std::io::Error::other(e).into())
    }
}

/// Keeps one account connected until it is stopped.
async fn run(me: Arc<Inner>, mut asked: UnboundedReceiver<Ask>) {
    // After an update it only connects once the new version has shown that it
    // works: a login that went on can't be taken back to an older copy.
    while glass_kit::place::trial() {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let (out, waiting) = unbounded_channel();
    // What was not sent the last time goes first.
    let old = me.store.waiting().unwrap_or_default();
    threads().spawn(send_all(me.clone(), old, out.clone(), waiting));
    let mut phone: Option<String> = None;
    loop {
        me.say(News::Login(Login::Starting));
        let bot = match build(&me, phone.take()).await {
            Ok(b) => b,
            Err(e) => {
                me.say(News::Login(Login::Failed(e)));
                match again(&me, &mut asked).await {
                    Some(p) => phone = p,
                    None => return,
                }
                continue;
            }
        };
        *me.client.lock().unwrap() = Some(bot.client());
        let handle = bot.spawn();
        let next = loop {
            let Some(ask) = asked.recv().await else { break None };
            match ask {
                Ask::Again => break Some(None),
                Ask::Phone(p) => break Some(Some(p)),
                Ask::Stop => break None,
                Ask::LogOut => {
                    me.leaving.store(true, SeqCst);
                    let client = me.client.lock().unwrap().clone();
                    if let Some(c) = client {
                        // Without a connection the phone still lists this PC.
                        let _ = tokio::time::timeout(Duration::from_secs(12), c.logout()).await;
                    }
                    break None;
                }
                Ask::Send { message, answers } => {
                    // On the disk first: it may wait long for a connection.
                    let _ = me.store.add(vec![message.clone()]);
                    let _ = out.send(Line::Ask(Ask::Send { message, answers }));
                }
                // A file is sent once it is up there, so a big one holds no
                // words of other chats up.
                Ask::SendFile { ref message, .. } => {
                    // Taken here, in the order the window asked.
                    let turn = me.turns.take(&message.chat);
                    let (me, out) = (me.clone(), out.clone());
                    threads().spawn(async move { me.put_file(ask, out, turn).await });
                }
                // Fetching runs beside the rest, a few at a time.
                Ask::Fetch { .. } => {
                    let me = me.clone();
                    threads().spawn(async move { me.fetch(ask).await });
                }
                // Your own reaction shows at once, and waits for the rest after.
                Ask::React { chat, id, emoji } => {
                    let ask = me.react_first(chat, id, emoji);
                    let _ = out.send(Line::Ask(ask));
                }
                // The internet is slow, and this needs no connection.
                Ask::Peek(url) => {
                    let me = me.clone();
                    threads().spawn_blocking(move || {
                        let found = extra::peek(&url);
                        me.say(News::Peeked { url, found });
                    });
                }
                // What is on the disk needs no connection.
                Ask::Readers { chat, id } => {
                    let me = me.clone();
                    threads().spawn_blocking(move || me.readers(chat, id));
                }
                Ask::Packs => {
                    let me = me.clone();
                    threads().spawn_blocking(move || me.packs());
                }
                Ask::DropPack(id) => {
                    let me = me.clone();
                    threads().spawn_blocking(move || me.drop_pack(&id));
                }
                Ask::PackFrom { chat, id } => {
                    let me = me.clone();
                    threads().spawn(async move { me.pack_from(chat, id).await });
                }
                Ask::PackAt(id) => {
                    let me = me.clone();
                    threads().spawn(async move { me.pack_at(id).await });
                }
                Ask::Look { chat, paint, wall } => {
                    let me = me.clone();
                    threads().spawn_blocking(move || me.look(&chat, paint, wall));
                }
                Ask::Dial { turn, to, video, wires } => {
                    let todo = me.lines.lock().unwrap().start(turn);
                    let me = me.clone();
                    threads().spawn(async move { me.talk(turn, to, video, wires, todo).await });
                }
                Ask::InCall { turn, what } => me.lines.lock().unwrap().tell(turn, what),
                // This neither.
                Ask::Free { chat, ids } => {
                    let me = me.clone();
                    threads().spawn_blocking(move || me.free(chat, ids));
                }
                // In their order, one after the other.
                Ask::Post { .. } | Ask::Vote { .. } | Ask::NotLater { .. } | Ask::Forward { .. } | Ask::Read(_) | Ask::Edit { .. } | Ask::Delete { .. } | Ask::Album { .. } => {
                    let _ = out.send(Line::Ask(ask));
                }
                other => {
                    let me = me.clone();
                    threads().spawn(async move { me.small(other).await });
                }
            }
        };
        // Whoever is in a call hears that it is over.
        if me.lines.lock().unwrap().stop() {
            tokio::time::sleep(Duration::from_millis(700)).await;
        }
        *me.client.lock().unwrap() = None;
        let _ = tokio::time::timeout(Duration::from_secs(8), handle.shutdown()).await;
        match next {
            Some(p) => phone = p,
            None => return,
        }
        if me.dead.swap(false, SeqCst) {
            for end in ["", "-wal", "-shm"] {
                let _ = std::fs::remove_file(me.folder.join(format!("session.db{end}")));
            }
        }
    }
}

/// Waits until it should be tried again. Nothing means stop.
async fn again(me: &Inner, asked: &mut UnboundedReceiver<Ask>) -> Option<Option<String>> {
    loop {
        match asked.recv().await? {
            Ask::Again => return Some(None),
            Ask::Phone(p) => return Some(Some(p)),
            Ask::Stop => return None,
            Ask::LogOut => {
                me.leaving.store(true, SeqCst);
                return None;
            }
            // It stays, and can be sent again from its message.
            Ask::Send { message, .. } | Ask::SendFile { message, .. } => {
                let _ = me.store.add(vec![message.clone()]);
                me.gave_up(&message, "There is no login to send it with");
            }
            _ => {}
        }
    }
}

/// What can wait until there is a connection again: the window shows it as
/// done already, and it means the same later.
fn can_wait(ask: &Ask) -> bool {
    matches!(
        ask,
        Ask::Pin { .. }
            | Ask::Mute { .. }
            | Ask::Archive { .. }
            | Ask::Mark { .. }
            | Ask::Lock { .. }
            | Ask::Star { .. }
            | Ask::Keep { .. }
            | Ask::PinMessage { .. }
            | Ask::Timer { .. }
            | Ask::Block { .. }
            | Ask::Hush { .. }
            | Ask::HushChannel { .. }
            | Ask::Follow { .. }
            | Ask::Contact { .. }
            | Ask::Heard { .. }
            | Ask::NewTimer(_)
            | Ask::KeepArchived(_)
    )
}

/// How whatsapp-rust keeps the login. Raised by one when a newer version of it
/// changes its tables, because it can't take that back: nobody can then go
/// back to an older WA Glass without linking again.
pub const LOGIN: u32 = 1;
#[cfg(test)]
const LOGIN_OF: &str = "0.9.0";

/// Brings the login of an account to what this version needs, without a
/// connection.
pub fn bring(folder: &Path) -> Result<(), String> {
    let file = folder.join("session.db");
    if !file.exists() {
        return Ok(());
    }
    let file = file.to_str().ok_or("The folder of this account has a strange name")?.to_string();
    threads().block_on(async move { SqliteStore::open(&file).await.map(drop).map_err(|e| format!("The login can't be opened: {}", hide_numbers(&e.to_string()))) })
}

async fn build(me: &Arc<Inner>, phone: Option<String>) -> Result<Bot, String> {
    let plain = |e: String| format!("The login can't be opened: {}", hide_numbers(&e));
    std::fs::create_dir_all(&me.folder).map_err(|e| plain(e.to_string()))?;
    let file = me.folder.join("session.db");
    let session = SqliteStore::open(file.to_str().ok_or("The folder of this account has a strange name")?).await.map_err(|e| plain(e.to_string()))?;
    me.by_phone.store(phone.is_some(), SeqCst);
    let events = me.clone();
    let mut b = Bot::builder()
        .with_backend(session)
        .with_presence_policy(whatsapp_rust::PresencePolicy::Manual)
        .with_event_delivery(EventDelivery::Ordered { capacity: 20_000 })
        .with_inbound_durability_hook(Keeper(me.clone()))
        .with_device_props(
            whatsapp_rust::wacore::store::DevicePropsOverride::new().with_os("WA Glass").with_platform_type(wa::device_props::PlatformType::DESKTOP),
        )
        .on_event(move |event, client| {
            let me = events.clone();
            async move { me.event(&event, &client).await }
        });
    if let Some(phone_number) = phone {
        b = b.with_pair_code(PairCodeOptions { phone_number, ..Default::default() });
    }
    b.build().await.map_err(|e| plain(e.to_string()))
}

/// Sends messages in the order they were written, also the ones that were
/// written without a connection.
async fn send_all(me: Arc<Inner>, old: Vec<Message>, out: UnboundedSender<Line>, mut waiting: UnboundedReceiver<Line>) {
    for message in old {
        // A status from yesterday is not one for today.
        if message.chat == STATUS {
            me.failed(&message);
            continue;
        }
        // The server has this one, it only waits for its time.
        if message.due > 0 && !message.raw.is_empty() {
            continue;
        }
        let answers = message.quote.as_ref().map(|q| (message.chat.clone(), q.id.clone()));
        if message.raw.is_empty() && (message.media.is_some() || message.kind == Kind::Once) {
            // A copy of a file is kept until it is up there. What can be opened
            // once is not, so it has to be chosen again.
            match message.media.as_ref().and_then(|m| m.file.clone()).filter(|f| f.exists()) {
                Some(path) => {
                    let turn = me.turns.take(&message.chat);
                    let (me, out) = (me.clone(), out.clone());
                    let ask = Ask::SendFile { message, path, answers, album: None, once: false };
                    threads().spawn(async move { me.put_file(ask, out, turn).await });
                }
                None => me.failed(&message),
            }
            continue;
        }
        me.send_one(Ask::Send { message, answers }).await;
    }
    while let Some(line) = waiting.recv().await {
        match line {
            Line::Ask(ask) => me.send_one(ask).await,
            Line::Ready { message, out } => {
                if let Some(client) = me.ready().await {
                    me.deliver(&client, message, out).await;
                }
            }
        }
    }
}

impl Inner {
    fn say(&self, news: News) {
        if matches!(news, News::Login(_)) {
            // Serialize delivery with the fallback timer. A later offline,
            // failed or logged-out state must always win.
            let mut clock = self.sync.lock().unwrap();
            clock.connection(false);
            (self.tell)(news);
            return;
        }
        (self.tell)(news);
    }

    fn client(&self) -> Option<Arc<Client>> {
        self.client.lock().unwrap().clone()
    }

    /// Waits for a working connection, however long that takes.
    async fn ready(&self) -> Option<Arc<Client>> {
        loop {
            if self.closed.load(SeqCst) {
                return None;
            }
            if let Some(c) = self.client()
                && c.wait_for_session_ready(Duration::from_secs(20)).await.is_ok()
            {
                return Some(c);
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }

    /// Your own id, as the database knows you.
    fn me(&self, client: &Client) -> PersonId {
        client.pn().map(|p| p.to_non_ad_string()).or_else(|| client.lid().map(|l| l.to_non_ad_string())).unwrap_or_default()
    }

    /// The one name we use for a person: the number if it is known.
    async fn name(&self, client: &Client, jid: &Jid) -> PersonId {
        let plain = jid.to_non_ad_string();
        if !jid.is_lid() {
            return plain;
        }
        if let Some(a) = self.alias.lock().unwrap().get(&plain) {
            return a.clone();
        }
        match client.get_lid_pn_entry(jid).await {
            Ok(Some(e)) => {
                let number = Jid::pn(e.phone_number.as_ref()).to_non_ad_string();
                self.same(&plain, &number);
                number
            }
            _ => plain,
        }
    }

    /// The same for an id in a message, which may be broken.
    async fn name_of(&self, client: &Client, id: &str) -> PersonId {
        match Jid::from_str(id) {
            Ok(j) => self.name(client, &j).await,
            Err(_) => id.into(),
        }
    }

    /// Remembers that two ids are one person.
    fn same(&self, lid: &str, number: &str) {
        if self.alias.lock().unwrap().insert(lid.into(), number.into()).is_none() {
            // Chats from before the number was known move over.
            let there = self.store.chat(lid).is_ok_and(|c| c.is_some()) || self.store.person(lid).is_ok_and(|p| p.is_some());
            if there && self.store.merge(lid, number).is_ok() {
                self.say(News::Everything);
            }
        }
    }

    /// The file of a message that is about to go.
    fn file_of(&self, chat: &str, id: &str) -> Vec<PathBuf> {
        self.store.message(chat, id).ok().flatten().and_then(|m| m.media).and_then(|m| m.file).into_iter().collect()
    }

    /// Files of messages that are gone. Only the ones this app put there, and
    /// not one that a copy handed on to another chat still shows.
    fn drop_files(&self, files: Vec<PathBuf>) {
        let folder = media_folder(&self.folder);
        for f in files.iter().filter(|f| f.parent() == Some(folder.as_path())) {
            if !self.store.shows(f).unwrap_or(true) {
                let _ = std::fs::remove_file(f);
            }
        }
    }

    /// The window hears what is pinned in this chat now.
    fn pins(&self, chat: &str) {
        if let Ok(list) = self.store.pins(chat, now()) {
            self.say(News::Pins { chat: chat.into(), list });
        }
    }

    /// Takes everything up to this time out of a chat.
    fn clear_here(&self, chat: PersonId, upto: i64, starred: bool, whole: bool) {
        if let Ok(files) = self.store.clear(&chat, upto, starred, whole) {
            self.drop_files(files);
            self.say(News::Cleared { chat, upto, starred, whole });
        }
    }

    /// How long new messages stay in this chat, 0 for ever.
    fn timer(&self, chat: &str) -> u32 {
        self.store.chat(chat).ok().flatten().map_or(0, |c| c.timer)
    }

    fn person(&self, change: PersonChange) {
        let id = change.id.clone();
        let before = self.store.person(&id).ok().flatten();
        if self.store.change_people(vec![change]).is_ok()
            && let Ok(Some(p)) = self.store.person(&id)
            && before.as_ref() != Some(&p)
        {
            self.say(News::Person(p));
        }
    }

    /// A chat as it is in the database now, and the window hears of it.
    fn chat_row(&self, chat: &str, group: bool, change: ChatChange) {
        if let Ok(row) = self.store.change_chat(chat, group, change) {
            self.say(News::Chat(row));
        }
    }

    /// A message as it is in the database now, without its `raw`.
    fn message_row(&self, chat: &str, id: &str) {
        if let Ok(Some(mut m)) = self.store.message(chat, id) {
            m.raw.clear();
            self.say(News::Message(m));
        }
    }

    // ----- what arrives -----

    async fn arrived(self: &Arc<Self>, client: &Arc<Client>, batch: &[InboundMessage]) -> Result<(), String> {
        for m in batch {
            let from = &m.info.source;
            if !shown(&from.chat) {
                continue;
            }
            if let Some(other) = &from.sender_alt {
                let (a, b) = (from.sender.to_non_ad(), other.to_non_ad());
                match (a.is_lid(), b.is_lid()) {
                    (true, false) => self.same(&a.to_string(), &b.to_string()),
                    (false, true) => self.same(&b.to_string(), &a.to_string()),
                    _ => {}
                }
            }
            let chat = self.name(client, &from.chat).await;
            let sender = self.name(client, &from.sender).await;
            if !m.info.push_name.is_empty() && !from.is_from_me {
                self.person(PersonChange { id: sender.clone(), push: Some(m.info.push_name.to_string()), phone: digits(&sender), ..Default::default() });
            }
            // Posts of a channel are known by their number.
            let id = m.info.newsletter_server_id.filter(|_| from.chat.is_newsletter()).map_or_else(|| m.info.id.to_string(), |n| n.to_string());
            let message = Message {
                id,
                expires: if chat == STATUS { m.info.timestamp.as_millis() + manage::DAY } else { 0 },
                chat,
                sender,
                own: from.is_from_me,
                time: m.info.timestamp.as_millis(),
                status: Status::Sent,
                // Only on its way to `keep`, for polls.
                detail: from.sender.to_non_ad_string(),
                ..Default::default()
            };
            self.keep(client, message, &m.message, true).await?;
        }
        Ok(())
    }

    /// Writes a message into the database. With `news` the window hears of it.
    async fn keep(&self, client: &Client, mut message: Message, raw: &wa::Message, news: bool) -> Result<(), String> {
        // A reaction that was sealed with the secret of the message it is for.
        // Without that secret, or without the library being able to open it,
        // nothing at all is said about it.
        if raw.enc_reaction_message.is_set() {
            if let Some((id, emoji)) = self.open_reaction(&message.chat, &message.sender, raw).await {
                self.reaction(&message.chat, &id, &message.sender, &emoji, message.time, news);
            }
            return Ok(());
        }
        if self.vote_came(client, &message, raw, news).await || self.sealed(&message, raw) {
            return Ok(());
        }
        match read::read(raw) {
            Came::Nothing => return Ok(()),
            // A reaction is never a message of its own and never counts as unread.
            Came::Reacted { id, emoji } => {
                self.reaction(&message.chat, &id, &message.sender, &emoji, message.time, news);
                return Ok(());
            }
            Came::Said(s) => {
                let timer = s.timer;
                let as_named = std::mem::take(&mut message.detail);
                self.fill(client, &mut message, s).await;
                if let More::Poll { by, .. } = &mut message.more {
                    *by = as_named;
                }
                message.raw = raw.encode_to_vec();
                if message.chat == STATUS
                    && message.more == More::None
                    && let Some(color) = manage::status_color(raw)
                {
                    message.more = More::Paint { color };
                }
                // Somebody turned it on before this PC was linked.
                if news && timer > 0 && message.chat.ends_with("@s.whatsapp.net") && self.timer(&message.chat) == 0 {
                    self.chat_row(&message.chat, false, ChatChange { timer: Some(timer), ..Default::default() });
                }
            }
            Came::Pinned { id, seconds, on } => {
                let until = if on { message.time + seconds as i64 * 1000 } else { 0 };
                self.store.pin(&message.chat, &id, until)?;
                if news {
                    self.pins(&message.chat);
                }
                return Ok(());
            }
            Came::Kept { id, on } => {
                self.store.keep(&message.chat, &id, on)?;
                if news {
                    self.message_row(&message.chat, &id);
                }
                return Ok(());
            }
            Came::Timer(seconds) => {
                self.chat_row(&message.chat, message.chat.ends_with("@g.us"), ChatChange { timer: Some(seconds), ..Default::default() });
                return Ok(());
            }
            Came::Changed(id, s) => {
                // Only what is there can change.
                let Some(old) = self.store.message(&message.chat, &id)?.filter(|o| o.own == message.own) else { return Ok(()) };
                let quote = old.quote.clone();
                message = old;
                self.fill(client, &mut message, s).await;
                message.quote = message.quote.or(quote);
                message.edited = true;
                // Whoever answers it or hands it on means the new words.
                if message.kind == Kind::Text {
                    message.raw = wa::Message::text(message.text.clone()).encode_to_vec();
                }
            }
            Came::Deleted(id) => {
                let Some(old) = self.store.message(&message.chat, &id)? else { return Ok(()) };
                message = Message { kind: Kind::Deleted, text: String::new(), detail: String::new(), quote: None, raw: Vec::new(), media: None, ..old };
                let files = self.file_of(&message.chat, &message.id);
                self.store.forget(&message.chat, &message.id)?;
                self.drop_files(files);
            }
        }
        let new = self.store.add(vec![message.clone()])? > 0;
        if new && !message.own && news && message.chat != STATUS {
            self.store.add_unread(&message.chat, 1)?;
        }
        if news {
            if message.media.is_some() {
                // From the database, so a file that is here stays with it.
                self.message_row(&message.chat, &message.id);
            } else {
                message.raw.clear();
                self.say(News::Message(message));
            }
        }
        Ok(())
    }

    /// Puts an emoji of somebody on a message, or takes theirs back.
    fn reaction(&self, chat: &str, id: &str, who: &str, emoji: &str, time: i64, news: bool) {
        if let Ok(all) = self.store.react(chat, id, who, emoji, time)
            && news
        {
            self.say(News::Reactions { chat: chat.into(), id: id.into(), reactions: all });
            self.reacted(chat, id, who, emoji, time);
        }
    }

    /// Opens a reaction that was sealed with the secret of the message it is
    /// for. The library can do that, but it needs that secret, and that is only
    /// on this PC for the messages we kept the whole of.
    async fn open_reaction(&self, chat: &str, who: &str, raw: &wa::Message) -> Option<(String, String)> {
        use whatsapp_rust::features::SecretEncKind;
        let sealed = whatsapp_rust::features::message_edit::extract_secret_encrypted(raw)?;
        if sealed.kind != SecretEncKind::EncReaction {
            return None;
        }
        let id = sealed.target_id()?.to_string();
        let parent = self.store.message(chat, &id).ok().flatten()?;
        let whole = wa::Message::decode_from_slice(&parent.raw).ok()?;
        let secret = whole.message_context_info.as_option()?.message_secret.clone()?;
        let author = Jid::from_str(&parent.sender).ok()?;
        let react = Jid::from_str(who).ok()?;
        let inner = whatsapp_rust::features::message_edit::decrypt_secret_encrypted(
            sealed.enc_payload,
            sealed.enc_iv,
            &secret,
            SecretEncKind::EncReaction,
            &id,
            &author,
            &react,
        )
        .ok()?;
        let text = inner.reaction_message.as_option()?.text.clone().unwrap_or_default();
        Some((id, text))
    }

    async fn fill(&self, client: &Client, m: &mut Message, s: Said) {
        (m.kind, m.text, m.detail, m.quote, m.forwarded, m.more) = (s.kind, s.text, s.detail, s.quote, s.forwarded, s.more);
        // A file that is already here stays where it is.
        m.media = s.media.or_else(|| m.media.take());
        m.edited = m.edited || s.edited;
        if s.timer > 0 && m.expires == 0 {
            m.expires = m.time + s.timer as i64 * 1000;
        }
        m.mentions.clear();
        for id in s.named {
            let user = format!("@{}", id.split(['@', ':']).next().unwrap_or_default());
            if user.len() < 2 || !m.text.contains(&user) {
                continue;
            }
            let who = self.name_of(client, &id).await;
            let own = who == self.me(client);
            let name = if own { client.push_name() } else { String::new() };
            let name = if name.is_empty() { self.store.person(&who).ok().flatten().unwrap_or_else(|| person_of(&who)).title() } else { name };
            m.text = m.text.replace(&user, &format!("@{name}"));
            m.mentions.push(Mention { who, name });
        }
        if s.all {
            m.mentions.push(Mention { who: ALL.into(), name: "all".into() });
        }
        if let Some(q) = &mut m.quote {
            q.sender = self.name_of(client, &q.sender).await;
        }
    }

    async fn event(self: &Arc<Self>, event: &Event, client: &Arc<Client>) {
        match event {
            Event::PairingQrCode(q) if !self.by_phone.load(SeqCst) => self.say(News::Login(Login::Qr(q.code.to_string()))),
            Event::PairingCode(c) => self.say(News::Login(Login::Code(c.code.to_string()))),
            Event::PairingCodeError(_) => self.say(News::Login(Login::Failed("WhatsApp won't send a code for this number right now. Check the number, or use the QR code.".into()))),
            Event::PairingQrCodesExhausted(_) => self.say(News::Login(Login::RanOut)),
            Event::PairSuccess(_) => {
                self.fresh.store(true, SeqCst);
                self.say(News::Login(Login::Linking));
            }
            Event::PairError(e) => self.say(News::Login(Login::Failed(hide_numbers(&e.error)))),
            Event::Connected(_) => self.connected(client).await,
            Event::Disconnected(_) => {
                if !self.dead.load(SeqCst) && client.pn().is_some() {
                    self.say(News::Login(Login::Offline));
                }
            }
            Event::LoggedOut(_) => {
                self.dead.store(true, SeqCst);
                self.say(News::Login(Login::LoggedOut));
            }
            Event::TemporaryBan(b) => {
                let hours = b.expire.as_secs().div_ceil(3600);
                self.say(News::Login(Login::Failed(format!("WhatsApp has blocked this account for {hours} hours. Don't try again before that."))));
            }
            Event::ClientOutdated(_) => self.say(News::Login(Login::Failed(OUTDATED.into()))),
            Event::StreamReplaced(_) => self.say(News::Login(Login::Failed("This account was opened by another copy of this app.".into()))),
            Event::HistorySync(h) => self.history(h, client).await,
            Event::Receipt(r) => self.receipt(r, client).await,
            Event::UndecryptableMessage(u) => {
                let from = &u.info.source;
                if !shown(&from.chat) || from.is_from_me {
                    return;
                }
                let once = matches!(u.unavailable_type, whatsapp_rust::types::events::UnavailableType::ViewOnce);
                let m = Message {
                    id: u.info.id.to_string(),
                    chat: self.name(client, &from.chat).await,
                    sender: self.name(client, &from.sender).await,
                    time: u.info.timestamp.as_millis(),
                    kind: if once { Kind::Once } else { Kind::Other },
                    ..Default::default()
                };
                // If it can be read later, it comes again and takes this place.
                if self.store.message(&m.chat, &m.id).is_ok_and(|o| o.is_none()) && self.store.add(vec![m.clone()]).is_ok() {
                    let _ = self.store.add_unread(&m.chat, 1);
                    self.say(News::Message(m));
                }
            }
            Event::ChatPresence(p) => {
                use whatsapp_rust::types::presence::ChatActivity;
                let (chat, who) = (self.name(client, &p.source.chat).await, self.name(client, &p.source.sender).await);
                self.say(News::Typing { chat, who, on: !matches!(p.state, ChatActivity::Idle) });
            }
            Event::Presence(p) => {
                use whatsapp_rust::types::presence::PresenceStatus;
                let who = self.name(client, &p.from).await;
                self.say(News::Here { who, now: matches!(p.status, PresenceStatus::Available), last: p.last_seen.map(|t| t.as_secs()) });
            }
            Event::ScheduledMessagePosted(p) => self.is_out(&p.reveal_key_id, p.was_posted()),
            Event::ScheduledMessageRevealed(r) => self.unsealed(client, &r.reveal_key_id, &r.reveal_key).await,
            Event::ContactUpdate(c) => {
                let a = &c.action;
                let mut id = c.jid.clone();
                if let Some(pn) = a.pn_jid.as_ref().and_then(|p| Jid::from_str(p).ok()) {
                    if id.is_lid() {
                        self.same(&id.to_non_ad_string(), &pn.to_non_ad_string());
                    }
                    id = pn;
                } else if let Some(lid) = &a.lid_jid
                    && id.is_pn()
                {
                    self.same(lid, &id.to_non_ad_string());
                }
                let id = self.name(client, &id).await;
                let name = a.full_name.clone().or(a.first_name.clone());
                self.person(PersonChange { phone: digits(&id), id, name, ..Default::default() });
            }
            Event::PictureUpdate(p) => {
                let id = self.name(client, &p.jid).await;
                self.faces.lock().unwrap().remove(&id);
                if !p.removed {
                    let (me, client) = (self.clone(), client.clone());
                    threads().spawn(async move { me.face(&client, &id, true).await });
                }
            }
            Event::GroupUpdate(g) => {
                let (me, client, id) = (self.clone(), client.clone(), g.group_jid.clone());
                threads().spawn(async move { me.group(&client, &id).await });
            }
            Event::MarkChatAsReadUpdate(u) => {
                let chat = self.name(client, &u.jid).await;
                match u.action.read {
                    Some(true) => {
                        self.read_elsewhere(chat.clone());
                        self.chat_row(&chat, u.jid.is_group(), ChatChange { marked: Some(false), ..Default::default() });
                    }
                    Some(false) => self.chat_row(&chat, u.jid.is_group(), ChatChange { marked: Some(true), ..Default::default() }),
                    None => {}
                }
            }
            Event::ArchiveUpdate(u) => {
                let chat = self.name(client, &u.jid).await;
                self.chat_row(&chat, u.jid.is_group(), ChatChange { archived: u.action.archived, ..Default::default() });
            }
            Event::PinUpdate(u) => {
                let chat = self.name(client, &u.jid).await;
                self.chat_row(&chat, u.jid.is_group(), ChatChange { pinned: u.action.pinned, ..Default::default() });
            }
            Event::MuteUpdate(u) => {
                let chat = self.name(client, &u.jid).await;
                let until = crate::model::muted_until(u.action.muted.unwrap_or(false), u.action.mute_end_timestamp);
                self.chat_row(&chat, u.jid.is_group(), ChatChange { muted: Some(until), ..Default::default() });
            }
            Event::StarUpdate(u) => {
                let chat = self.name(client, &u.chat_jid).await;
                if self.store.star(&chat, &u.message_id, u.action.starred.unwrap_or(false)).is_ok() {
                    self.message_row(&chat, &u.message_id);
                }
            }
            // Without a range, everything up to when it was done is meant.
            Event::ClearChatUpdate(u) => {
                let chat = self.name(client, &u.jid).await;
                let range = u.action.message_range.as_option().and_then(|r| r.last_message_timestamp).filter(|t| *t > 0);
                self.clear_here(chat, range.map_or(u.timestamp.as_millis(), millis), u.delete_starred, false);
            }
            Event::DeleteChatUpdate(u) => {
                let chat = self.name(client, &u.jid).await;
                let range = u.action.message_range.as_option().and_then(|r| r.last_message_timestamp).filter(|t| *t > 0);
                self.clear_here(chat, range.map_or(u.timestamp.as_millis(), millis), true, true);
            }
            Event::FavoritesUpdate(f) => {
                let mut ids = Vec::new();
                for id in f.action.favorites.iter().filter_map(|f| f.id.as_ref()) {
                    ids.push(self.name_of(client, id).await);
                }
                if self.store.favorites(ids).is_ok() {
                    self.say(News::Everything);
                }
            }
            Event::DeleteMessageForMeUpdate(u) => {
                let chat = self.name(client, &u.chat_jid).await;
                let files = self.file_of(&chat, &u.message_id);
                if self.store.remove(&chat, &u.message_id).is_ok() {
                    self.drop_files(files);
                    self.say(News::Gone { chat, id: u.message_id.clone() });
                }
            }
            Event::LockChatUpdate(u) => {
                let chat = self.name(client, &u.jid).await;
                self.chat_row(&chat, u.jid.is_group(), ChatChange { locked: Some(u.action.locked.unwrap_or(false)), ..Default::default() });
            }
            Event::ChatThemeUpdate(u) => {
                let (chat, theme) = (self.name(client, &u.chat).await, u.theme.clone());
                let me = self.clone();
                let client = client.clone();
                // A picture may take a while, and nothing waits for it.
                threads().spawn(async move { me.dressed(&client, &chat, theme).await });
            }
            Event::UserStatusMuteUpdate(u) => {
                let who = self.name(client, &u.jid).await;
                if self.store.mark("hush", &who, u.muted).is_ok() {
                    self.hushed();
                }
            }
            Event::NewsletterLiveUpdate(u) => {
                let chat = u.newsletter_jid.to_non_ad_string();
                for m in &u.messages {
                    let reactions = m.reactions.iter().map(|r| (r.code.to_string(), r.count as u32)).collect();
                    self.counted(&chat, &m.server_id.to_string(), reactions, m.votes.iter().map(|v| (v.option_hash.to_vec(), v.count as u64)).collect());
                }
            }
            Event::CallLogHistory(l) => {
                if let Some(own) = l.from_me {
                    self.call_was(client, None, own, l.call_creator_jid.as_ref(), &l.record, false).await;
                }
            }
            Event::IncomingCall(c) => self.rings(client, c).await,
            Event::MissedCall(c) => {
                self.rings_no_more(&c.call_id);
            }
            // Another device of yours took it, so it stops ringing here.
            Event::CallEndedElsewhere(c) => {
                self.rings_no_more(&c.call_id);
            }
            Event::CallLogSync(l) => {
                self.call_was(client, Some(l.call_id.clone()), l.from_me, Some(&l.call_creator_jid), &l.record, true).await;
                if l.from_me {
                    return;
                }
                self.rings_no_more(&l.call_id);
            }
            _ => {}
        }
    }

    fn read_elsewhere(&self, chat: PersonId) {
        if self.store.chat(&chat).is_ok_and(|c| c.is_some_and(|c| c.unread > 0)) {
            self.store.read_later(&chat);
            self.say(News::Read { chat });
        }
    }

    async fn connected(self: &Arc<Self>, client: &Arc<Client>) {
        if let Some(pn) = client.pn() {
            let id = pn.to_non_ad_string();
            if let Some(lid) = client.lid() {
                self.same(&lid.to_non_ad_string(), &id);
            }
            self.say(News::Me { phone: digits(&id).unwrap_or_default(), id, name: client.push_name() });
        }
        self.sync_progress(0, Duration::from_secs(45), true);
        let (me, client) = (self.clone(), client.clone());
        threads().spawn(async move { me.look_around(&client).await });
    }

    /// The history says how far it is, but not always that it is over.
    fn sync_progress(self: &Arc<Self>, progress: u32, pause: Duration, connected: bool) {
        let mut clock = self.sync.lock().unwrap();
        if connected {
            clock.connection(true);
            if !self.fresh.load(SeqCst) {
                (self.tell)(News::Login(Login::Online));
                return;
            }
        }
        if !self.fresh.load(SeqCst) { return; }
        let Some(ticket) = clock.arm() else { return };
        (self.tell)(News::Login(Login::Syncing(progress)));
        let weak = Arc::downgrade(self);
        threads().spawn(async move {
            tokio::time::sleep(pause).await;
            let Some(me) = weak.upgrade() else { return };
            let clock = me.sync.lock().unwrap();
            if clock.current(ticket) && !me.closed.load(SeqCst) && me.fresh.swap(false, SeqCst) {
                (me.tell)(News::Login(Login::Online));
            }
        });
    }

    /// Names of groups, and pictures of the people you talk to.
    async fn look_around(self: &Arc<Self>, client: &Arc<Client>) {
        if client.wait_for_session_ready(Duration::from_secs(30)).await.is_err() {
            return;
        }
        if let Ok(all) = client.groups().list_participating().await {
            for g in all.into_iter().filter(|g| !g.is_parent_group()) {
                let change = ChatChange { name: g.subject.clone(), members: g.participant_count, ..Default::default() };
                let _ = self.store.change_chat(&g.id.to_non_ad_string(), true, change);
            }
            self.say(News::Everything);
        }
        self.look_again();
        let chats = self.store.chats().unwrap_or_default();
        if !self.fresh.load(SeqCst) && chats.iter().all(|c| self.store.newest_of_others(&c.id, 1).is_ok_and(|m| m.is_empty())) {
            // Linked before this app kept messages: the phone sends them again.
            let _ = client.request_full_history_sync(None, Some(365)).await;
        }
        if !self.fresh.load(SeqCst) && self.store.people().is_ok_and(|p| p.iter().all(|p| p.name.is_empty())) {
            // The address book, for the same reason.
            use whatsapp_rust::{AppStateResyncMode, WAPatchName};
            let _ = client.resync_app_state([WAPatchName::CriticalUnblockLow, WAPatchName::RegularLow], AppStateResyncMode::Snapshot).await;
        }
        // Who is blocked can change on the phone without a word from the
        // server, so the list is read once for every connection.
        if let Ok(all) = client.blocking().get_blocklist().await {
            for e in all.iter().take(BLOCKED) {
                let who = self.name(client, &e.jid).await;
                self.say(News::Blocked { who, on: true });
            }
        }
        self.hushed();
        for c in chats.iter().filter(|c| !is_channel(&c.id)).take(FACES) {
            let mut who = vec![c.id.clone()];
            if c.group {
                who.extend(self.store.recent_senders(&c.id, 3).unwrap_or_default());
            }
            for id in who {
                if self.face(client, &id, false).await {
                    // Not all at once, nobody is in a hurry.
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
            }
        }
    }

    async fn group(&self, client: &Client, id: &Jid) {
        if let Ok(g) = client.groups().fetch_metadata(id).await {
            let timer = g.ephemeral.as_ref().and_then(|e| e.expiration).unwrap_or(0);
            let change = ChatChange { name: g.subject.clone(), members: Some(g.participants.len() as u32), timer: Some(timer), ..Default::default() };
            let chat = id.to_non_ad_string();
            self.chat_row(&chat, true, change);
            let lids = g.participants.first().is_some_and(|p| p.jid.is_lid());
            if lids {
                self.by_lid.lock().unwrap().insert(chat.clone());
            } else {
                self.by_lid.lock().unwrap().remove(&chat);
            }
            let mut who = Vec::with_capacity(g.participants.len());
            for p in &g.participants {
                let known = p.phone_number.as_ref().filter(|n| n.is_pn()).or(p.lid.as_ref().filter(|_| p.jid.is_pn()));
                if let Some(other) = known {
                    let (a, b) = (p.jid.to_non_ad_string(), other.to_non_ad_string());
                    if p.jid.is_lid() { self.same(&a, &b) } else { self.same(&b, &a) }
                }
                who.push(self.name(client, &p.jid).await);
            }
            self.say(News::Members { chat, who });
        }
    }

    /// Gets the small picture of somebody. Returns whether WhatsApp was asked.
    async fn face(&self, client: &Client, id: &str, new: bool) -> bool {
        let file = self.folder.join("faces").join(format!("{}.jpg", id.replace(|c: char| !c.is_ascii_alphanumeric(), "_")));
        if !self.faces.lock().unwrap().insert(id.into()) || (!new && file.exists()) {
            return false;
        }
        let Ok(jid) = Jid::from_str(id) else { return false };
        let target = if jid.is_group() { ProfilePictureTarget::Group(&jid) } else { ProfilePictureTarget::Contact(&jid) };
        let found = client.pictures().lookup(ProfilePictureRequest::new(target, ProfilePictureType::Preview)).await;
        let Some(picture) = found.ok().and_then(|p| p.found().cloned()) else { return true };
        if let Ok(r) = client.http_client().execute(whatsapp_rust::http::HttpRequest::get(picture.url)).await
            && r.status_code == 200
            && std::fs::create_dir_all(self.folder.join("faces")).is_ok()
            && std::fs::write(&file, &r.body).is_ok()
        {
            self.person(PersonChange { id: id.into(), face: Some(file.clone()), ..Default::default() });
            // The file may have the same name as the old picture.
            if new && let Ok(Some(p)) = self.store.person(id) {
                self.say(News::Person(p));
            }
        }
        true
    }

    async fn receipt(&self, r: &whatsapp_rust::types::events::Receipt, client: &Client) {
        use whatsapp_rust::types::presence::ReceiptType;
        let status = match r.r#type {
            ReceiptType::Delivered => Status::Delivered,
            ReceiptType::Read | ReceiptType::Played => Status::Read,
            ReceiptType::ReadSelf => {
                let chat = self.name(client, &r.source.chat).await;
                return self.read_elsewhere(chat);
            }
            _ => return,
        };
        // Another device of your own is not somebody who has it.
        if r.source.is_from_me {
            return;
        }
        let chat = self.name(client, &r.source.chat).await;
        if chat == STATUS {
            let who = self.name(client, &r.source.sender).await;
            for id in &r.message_ids {
                if self.store.receipt(STATUS, vec![id.to_string()], &who, status, 0, r.timestamp.as_millis()).is_ok() && status == Status::Read {
                    self.viewers(id.to_string());
                }
            }
            return;
        }
        let mut ids: Vec<String> = r.message_ids.iter().map(|i| i.to_string()).collect();
        if r.source.chat.is_group() {
            // Only when everybody has it.
            let who = self.name(client, &r.source.sender).await;
            let others = self.store.chat(&chat).ok().flatten().map_or(0, |c| c.members.saturating_sub(1));
            ids = self.store.receipt(&chat, ids, &who, status, others, r.timestamp.as_millis()).unwrap_or_default();
        } else {
            // When they got it and when they looked is kept, too.
            let _ = self.store.receipt(&chat, ids.clone(), &chat, status, 1, r.timestamp.as_millis());
        }
        // A page that shows who has it may be open.
        if r.message_ids.len() <= 5 {
            for id in &r.message_ids {
                self.readers(chat.clone(), id.to_string());
            }
        }
        if ids.is_empty() {
            return;
        }
        if r.r#type == ReceiptType::Played && self.store.hear(&chat, ids.clone()).is_ok() {
            self.say(News::Heard { chat: chat.clone(), ids: ids.clone() });
        }
        if let Ok(ids) = self.store.set_status(&chat, ids, status)
            && !ids.is_empty()
        {
            self.say(News::Status { chat, ids, status });
        }
    }

    async fn history(self: &Arc<Self>, h: &whatsapp_rust::types::events::LazyHistorySync, client: &Arc<Client>) {
        const ON_DEMAND: i32 = 6;
        let data = h.get();
        let Some(data) = data else { return };
        for p in &data.phone_number_to_lid_mappings {
            if let (Some(pn), Some(lid)) = (&p.pn_jid, &p.lid_jid) {
                self.same(lid, pn);
            }
        }
        let mine = client.pn().map(|p| p.to_non_ad_string()).unwrap_or_default();
        let mut people = Vec::new();
        for p in &data.pushnames {
            if let (Some(id), Some(push)) = (&p.id, &p.pushname)
                && push != "-"
            {
                let id = self.name_of(client, id).await;
                people.push(PersonChange { phone: digits(&id), id, push: Some(push.clone()), ..Default::default() });
            }
        }
        self.old_posts(client, &data.status_v3_messages, &mine).await;
        for c in &data.conversations {
            let Ok(jid) = Jid::from_str(&c.id) else { continue };
            if !shown(&jid) || jid.is_status_broadcast() || jid.is_newsletter() {
                continue;
            }
            if let (Some(pn), Some(lid)) = (c.pn_jid.as_ref().or(jid.is_pn().then_some(&c.id)), c.lid_jid.as_ref().or(jid.is_lid().then_some(&c.id))) {
                self.same(lid, pn);
            }
            let chat = self.name(client, &jid).await;
            let (mut all, mut pinned, mut votes) = (Vec::with_capacity(c.messages.len()), Vec::new(), Vec::new());
            for m in c.messages.iter().filter_map(|m| m.message.as_option()) {
                let Some(key) = m.key.as_option() else { continue };
                let (Some(id), Some(raw)) = (&key.id, m.message.as_option()) else { continue };
                let own = key.from_me.unwrap_or(false);
                let who = m.participant.as_ref().or(key.participant.as_ref());
                let sender = match who {
                    _ if own => mine.clone(),
                    Some(p) => self.name_of(client, p).await,
                    None => chat.clone(),
                };
                // The emoji the phone kept on this message.
                for r in &m.reactions {
                    let at = r.key.as_option();
                    let by = match at.and_then(|k| k.participant.clone()).filter(|p| !p.is_empty()) {
                        Some(p) => self.name_of(client, &p).await,
                        None if at.and_then(|k| k.from_me).unwrap_or(false) => mine.clone(),
                        None => chat.clone(),
                    };
                    let _ = self.store.react(&chat, id, &by, r.text.as_deref().unwrap_or_default(), r.sender_timestamp_ms.unwrap_or(0));
                }
                if let Some(push) = m.push_name.as_ref().filter(|p| !own && !p.is_empty()) {
                    people.push(PersonChange { phone: digits(&sender), id: sender.clone(), push: Some(push.clone()), ..Default::default() });
                }
                let said = match read::read(raw) {
                    Came::Said(said) => said,
                    // A reaction the phone kept as a message of its own.
                    Came::Reacted { id: target, emoji } => {
                        let time = m.message_timestamp.unwrap_or(0) as i64 * 1000;
                        let _ = self.store.react(&chat, &target, &sender, &emoji, time);
                        continue;
                    }
                    _ => continue,
                };
                use wa::web_message_info::Status as Old;
                let status = match m.status {
                    Some(Old::READ | Old::PLAYED) => Status::Read,
                    Some(Old::DELIVERY_ACK) => Status::Delivered,
                    _ => Status::Sent,
                };
                let mut message = Message {
                    id: id.clone(),
                    chat: chat.clone(),
                    sender,
                    own,
                    time: m.message_timestamp.unwrap_or(0) as i64 * 1000,
                    status,
                    raw: raw.encode_to_vec(),
                    ..Default::default()
                };
                self.fill(client, &mut message, said).await;
                if let More::Poll { by, .. } = &mut message.more {
                    *by = who.filter(|_| !own).or((!own).then_some(&c.id)).cloned().unwrap_or_default();
                    for u in &m.poll_updates {
                        let at = u.poll_update_message_key.as_option();
                        let by = match at.and_then(|k| k.participant.clone()).filter(|p| !p.is_empty()) {
                            _ if at.and_then(|k| k.from_me).unwrap_or(false) => mine.clone(),
                            Some(p) => self.name_of(client, &p).await,
                            None => chat.clone(),
                        };
                        if let Some(v) = u.vote.as_option() {
                            votes.push((id.clone(), by, v.selected_options.clone(), u.sender_timestamp_ms.unwrap_or(message.time)));
                        }
                    }
                }
                if m.keep_in_chat.as_option().is_some_and(|k| k.keep_type == Some(wa::KeepType::KEEP_FOR_ALL)) {
                    message.expires = -message.expires.abs();
                }
                if let Some(p) = m.pin_in_chat.as_option().filter(|p| p.r#type == Some(wa::pin_in_chat::Type::PIN_FOR_ALL)) {
                    let long = p.message_add_on_context_info.as_option().and_then(|c| c.message_add_on_duration_in_secs).unwrap_or(read::WEEK);
                    let since = p.server_timestamp_ms.or(p.sender_timestamp_ms).unwrap_or(message.time);
                    pinned.push((id.clone(), since + long as i64 * 1000));
                }
                all.push(message);
            }
            let new = self.store.add(all).unwrap_or(0);
            for (id, who, picks, time) in votes {
                if let Ok(Some(poll)) = self.store.message(&chat, &id) {
                    self.vote_is(&poll, &who, &picks.iter().map(|p| p.to_vec()).collect::<Vec<_>>(), time, false);
                }
            }
            for (id, until) in pinned {
                let _ = self.store.pin(&chat, &id, until);
            }
            let end = c.end_of_history_transfer_type.is_some_and(|t| t as i32 == 1);
            let name = c.name.clone().or(c.display_name.clone()).filter(|n| !n.is_empty());
            let mut change = ChatChange { complete: end.then_some(true), ..Default::default() };
            if h.sync_type() != ON_DEMAND {
                change.unread = c.unread_count;
                change.archived = c.archived;
                change.locked = c.locked;
                change.timer = c.ephemeral_expiration;
                change.last = c.conversation_timestamp.or(c.last_msg_timestamp).map(|t| t as i64 * 1000);
            }
            if jid.is_group() {
                change.name = name;
            } else if let Some(name) = name {
                // For a person this is the name in the phone's address book.
                people.push(PersonChange { phone: digits(&chat), id: chat.clone(), name: Some(name), ..Default::default() });
            }
            let _ = self.store.change_chat(&chat, jid.is_group(), change);
            if self.older.lock().unwrap().remove(&chat) {
                self.say(News::Older { chat, end: end || new == 0 });
            }
        }
        let _ = self.store.change_people(people);
        if h.sync_type() != ON_DEMAND {
            self.say(News::Everything);
            let progress = h.progress().unwrap_or(0).min(100);
            self.sync_progress(progress, Duration::from_secs(if progress == 100 { 2 } else { 25 }), false);
        }
    }

    // ----- what the window wants -----

    async fn send_one(self: &Arc<Self>, ask: Ask) {
        let Some(client) = self.ready().await else { return };
        match ask {
            Ask::Send { message, answers } => {
                let context = self.answer(answers, &message.chat).await;
                let (text, context) = self.named(&client, &message.chat, &message.text, &message.mentions, context).await;
                // Bare words can't say that they disappear.
                let context = context.or((self.timer(&message.chat) > 0).then(wa::ContextInfo::default));
                let mut message = message;
                let out = match extra::build(&message, context.clone()) {
                    Some(o) => o,
                    // Without its file only the words below it would arrive.
                    None if message.raw.is_empty() && matches!(message.kind, Kind::Photo | Kind::Video | Kind::Voice | Kind::Sticker | Kind::File | Kind::Once) => {
                        return self.gave_up(&message, "The file of this message is no longer on this PC. Choose it again.");
                    }
                    None => {
                        let mut out = match context {
                            Some(context) => wa::Message::text_with_context(text, context),
                            None => wa::Message::text(text),
                        };
                        extra::with_link(&mut out, &message.more);
                        out
                    }
                };
                if let More::Poll { by, .. } = &mut message.more {
                    let lid = self.by_lid.lock().unwrap().contains(&message.chat);
                    *by = client.lid().filter(|_| lid).or(client.pn()).map(|j| j.to_non_ad_string()).unwrap_or_default();
                }
                self.deliver(&client, message, out).await;
            }
            Ask::Forward { from, ids, to } => self.pass_on(&client, from, ids, to).await,
            Ask::Edit { chat, id, text, mentions } => self.edit(&client, chat, id, text, mentions).await,
            // The photos that belong to it say so themselves.
            Ask::Album { chat, id, photos } => {
                let (Ok(to), Ok(id)) = (Jid::from_str(&chat), MessageId::new(id.as_str())) else { return };
                let mut out = wa::Message::default();
                let mut album = wa::message::AlbumMessage::default();
                album.expected_image_count = Some(photos);
                out.album_message = MessageField::some(album);
                let _ = client.send(SendRequest::new(&to, out).with_options(self.how(&chat, id))).await;
            }
            // A film takes long to go up, and nothing else waits for it.
            Ask::Post { message, path } => {
                let me = self.clone();
                threads().spawn(async move { me.post(&client, message, path).await });
            }
            Ask::Vote { chat, id, picks } if is_channel(&chat) => self.vote_in_channel(&client, chat, id, picks).await,
            Ask::Vote { chat, id, picks } => self.vote(&client, chat, id, picks).await,
            Ask::NotLater { chat, id } => self.not_later(&client, chat, id).await,
            Ask::Delete { chat, id, .. } if chat == STATUS => self.unpost(&client, id).await,
            Ask::Delete { chat, id, everyone } => self.delete(&client, chat, id, everyone).await,
            Ask::React { chat, id, emoji } => self.react(&client, chat, id, emoji).await,
            Ask::Read(chat) => {
                let Ok(Some(row)) = self.store.chat(&chat) else { return };
                if row.unread == 0 {
                    return;
                }
                let new = self.store.newest_of_others(&chat, row.unread as usize).unwrap_or_default();
                self.store.read_later(&chat);
                let Ok(jid) = Jid::from_str(&chat) else { return };
                if is_channel(&chat) {
                    return;
                }
                let mut by: HashMap<PersonId, Vec<String>> = HashMap::new();
                for (id, sender) in new {
                    by.entry(sender).or_default().push(id);
                }
                for (sender, ids) in by {
                    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
                    let who = Jid::from_str(&sender).ok().filter(|_| row.group);
                    let _ = client.mark_as_read(&jid, who.as_ref(), &ids).await;
                }
            }
            _ => {}
        }
    }

    /// What a message answers, as WhatsApp wants it.
    async fn answer(&self, answers: Option<(PersonId, String)>, chat: &str) -> Option<wa::ContextInfo> {
        let (from, id) = answers?;
        let old = self.store.message(&from, &id).ok().flatten()?;
        let sender = Jid::from_str(&old.sender).ok()?;
        let there = Jid::from_str(&from).ok()?;
        let to = Jid::from_str(chat).ok()?;
        let raw = wa::Message::decode_from_slice(&old.raw).unwrap_or_else(|_| wa::Message::text(old.brief()));
        Some(whatsapp_rust::proto_helpers::build_quote_context_with_info(id, &sender, &there, &to, &raw))
    }

    /// With this id, and for as long as messages stay in this chat.
    fn how(&self, chat: &str, id: MessageId) -> SendOptions {
        let options = SendOptions::default().with_message_id(id);
        match self.timer(chat) {
            0 => options,
            t => options.with_ephemeral_expiration(t),
        }
    }

    /// The text as WhatsApp wants it when somebody is named in it.
    async fn named(&self, client: &Client, chat: &str, text: &str, mentions: &[Mention], context: Option<wa::ContextInfo>) -> (String, Option<wa::ContextInfo>) {
        if mentions.is_empty() {
            return (text.into(), context);
        }
        let by_lid = self.by_lid.lock().unwrap().contains(chat);
        let mut who = Vec::with_capacity(mentions.len());
        for m in mentions {
            let mut id = m.who.clone();
            if by_lid
                && let Ok(j) = Jid::from_str(&id)
                && j.is_pn()
                && let Ok(Some(e)) = client.get_lid_pn_entry(&j).await
            {
                id = Jid::lid(e.lid.as_ref()).to_non_ad_string();
            }
            who.push(id);
        }
        let (text, ids, all) = with_ids(text, mentions, &who);
        if ids.is_empty() && !all {
            return (text, context);
        }
        let mut context = context.unwrap_or_default();
        context.mentioned_jid = ids;
        context.non_jid_mentions = all.then_some(1);
        (text, Some(context))
    }

    async fn deliver(&self, client: &Client, mut message: Message, out: wa::Message) {
        if message.due > 0 {
            return self.later(client, message, out).await;
        }
        let Ok(to) = Jid::from_str(&message.chat) else { return };
        let Ok(id) = MessageId::new(message.id.as_str()) else { return };
        message.raw = out.encode_to_vec();
        let timer = self.timer(&message.chat);
        if timer > 0 && message.expires == 0 {
            message.expires = message.time + timer as i64 * 1000;
        }
        let _ = self.store.add(vec![message.clone()]);
        let sent = client.send(SendRequest::new(&to, out).with_options(self.how(&message.chat, id))).await;
        let status = if sent.is_ok() { Status::Sent } else { Status::Failed };
        let ids = self.store.set_status(&message.chat, vec![message.id.clone()], status).unwrap_or_default();
        if !ids.is_empty() {
            self.say(News::Status { chat: message.chat, ids, status });
        }
    }

    /// Changes what one of your own messages says. Only in the first 15 minutes.
    async fn edit(&self, client: &Client, chat: PersonId, id: String, text: String, mentions: Vec<Mention>) {
        let Some(old) = self.store.message(&chat, &id).ok().flatten() else {
            return self.say(News::Problem("That message no longer exists".into()));
        };
        if !old.own {
            return self.say(News::Problem("You can only edit your own messages".into()));
        }
        if now().saturating_sub(old.time) > CHANGEABLE {
            return self.say(News::Problem("Messages can only be edited for 15 minutes".into()));
        }
        let Some(place) = Place::new(&chat, &old) else {
            return self.say(News::Problem("That message can't be edited".into()));
        };
        let Some(target) = place.target(&id, &old) else {
            return self.say(News::Problem("That message can't be edited".into()));
        };
        let (says, context) = self.named(client, &chat, &text, &mentions, None).await;
        // A photo stays a photo, only its words are other ones.
        let shown = old.media.as_ref().and_then(|_| pass::with_words(&old.raw, &says));
        if old.media.is_some() && shown.is_none() {
            return self.say(News::Problem("This caption can't be edited".into()));
        }
        let kept = shown.as_ref().map(|m| m.encode_to_vec()).unwrap_or_default();
        let new = match (shown, context) {
            (Some(m), _) => m,
            (None, Some(c)) => wa::Message::text_with_context(says, c),
            (None, None) => wa::Message::text(says),
        };
        let kept = if old.media.is_none() { new.encode_to_vec() } else { kept };
        if client.edit_message(EditRequest::new(target, new)).await.is_err() {
            return self.say(News::Problem("WhatsApp didn't accept the edit".into()));
        }
        let mut changed = old;
        changed.text = text;
        changed.mentions = mentions;
        changed.edited = true;
        changed.raw = kept;
        let _ = self.store.add(vec![changed.clone()]);
        self.say(News::Message(changed));
    }

    /// Deletes a message for everybody, or only here.
    async fn delete(&self, client: &Client, chat: PersonId, id: String, everyone: bool) {
        let Some(old) = self.store.message(&chat, &id).ok().flatten() else {
            return self.say(News::Problem("That message no longer exists".into()));
        };
        let Some(place) = Place::new(&chat, &old) else {
            return self.say(News::Problem("That message can't be deleted".into()));
        };
        let Some(target) = place.target(&id, &old) else {
            return self.say(News::Problem("That message can't be deleted".into()));
        };
        let files = old.media.as_ref().and_then(|m| m.file.clone()).into_iter().collect();
        if everyone {
            if client.revoke_message(&target).await.is_err() {
                return self.say(News::Problem("WhatsApp couldn't delete the message".into()));
            }
            let _ = self.store.forget(&chat, &id);
            self.drop_files(files);
            self.message_row(&chat, &id);
        } else {
            if client.chat_actions().delete_message_for_me(&target, true, Some(old.time)).await.is_err() {
                return self.say(News::Problem("That message couldn't be deleted on this PC".into()));
            }
            if self.store.remove(&chat, &id).is_ok() {
                self.drop_files(files);
                self.say(News::Gone { chat, id });
            }
        }
    }

    /// Your own emoji, for the phone. What the window shows is in the database
    /// already, and goes back the way it was when WhatsApp says no.
    async fn react(&self, client: &Client, chat: PersonId, id: String, emoji: String) {
        let Some(old) = self.store.message(&chat, &id).ok().flatten() else { return };
        let Some(place) = Place::new(&chat, &old) else { return };
        let done = if is_channel(&chat) {
            self.in_channel(client, &chat, &id, &emoji).await
        } else {
            let Some(target) = place.target(&id, &old) else { return };
            client.send_reaction(&target, &emoji).await.is_ok()
        };
        if done {
            self.before.lock().unwrap().remove(&(chat, id));
            return;
        }
        let was = self.before.lock().unwrap().remove(&(chat.clone(), id.clone())).unwrap_or_default();
        let who = self.me(client);
        if let Ok(all) = self.store.react(&chat, &id, &who, &was, now()) {
            self.say(News::Reactions { chat: chat.clone(), id: id.clone(), reactions: all });
        }
        self.say(News::Problem("WhatsApp didn't accept the reaction".into()));
    }

    /// Your own reaction goes into the database at once, so the window shows
    /// it before the phone has heard of it.
    fn react_first(&self, chat: PersonId, id: String, emoji: String) -> Ask {
        let who = self.client().map(|c| self.me(&c)).unwrap_or_default();
        let was = self
            .store
            .message(&chat, &id)
            .ok()
            .flatten()
            .and_then(|m| m.reactions.into_iter().find(|r| r.who == who).map(|r| r.emoji))
            .unwrap_or_default();
        {
            let mut before = self.before.lock().unwrap();
            if before.len() > 500 {
                before.clear();
            }
            before.insert((chat.clone(), id.clone()), was);
        }
        match self.store.react(&chat, &id, &who, &emoji, now()) {
            Ok(all) => self.say(News::Reactions { chat: chat.clone(), id: id.clone(), reactions: all }),
            Err(_) => self.say(News::Problem("The reaction couldn't be saved".into())),
        }
        Ask::React { chat, id, emoji }
    }

    // ----- the files of a message -----

    /// Copies a file into the media folder, then sends it. The upload is not in
    /// the queue of the words, so a big one holds nothing up.
    async fn put_file(self: &Arc<Self>, ask: Ask, out: UnboundedSender<Line>, mut turn: files::Turn) {
        let Ask::SendFile { message, path, answers, album, once } = ask else { return };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let Ok(size) = std::fs::File::open(&path).and_then(|f| f.metadata()).map(|m| m.len()) else {
            return self.gave_up(&message, "That file can't be read");
        };
        let mut mime = mime_of(&name).to_string();
        if message.kind == Kind::Photo && !mime.starts_with("image/") {
            mime = "image/jpeg".into();
        }
        // The window has looked at a film already.
        let known = message.media.clone().unwrap_or_default();
        let (small, width, height) = if message.kind == Kind::Photo { std::fs::read(&path).ok().and_then(|b| preview(&b)).unwrap_or_default() } else { (known.preview, known.width, known.height) };
        if message.kind == Kind::Voice && matches!(message.more, More::Voice { song: false, .. }) {
            mime = "audio/ogg".into();
        }
        let folder = media_folder(&self.folder);
        if std::fs::create_dir_all(&folder).is_err() {
            return self.gave_up(&message, "The folder for files can't be made");
        }
        let file = folder.join(media_name(&message.id, &mime));
        if path != file && !once && !files::copy(&path, &file).await {
            return self.gave_up(&message, "The file can't be put in its place");
        }
        let mut message = message;
        if message.detail.is_empty() {
            message.detail = name.clone();
        }
        message.media = Some(Media { mime: mime.clone(), size, width, height, preview: small.clone(), file: Some(file.clone()) });
        // What can be opened once is not kept here either.
        let shown = if once { Message { kind: Kind::Once, media: None, more: More::None, detail: String::new(), ..message.clone() } } else { message.clone() };
        // On the disk and on the screen first, then up there.
        let _ = self.store.add(vec![shown.clone()]);
        if !once {
            let _ = self.store.set_file(&message.chat, &message.id, &file);
        }
        self.say(News::Part { chat: message.chat.clone(), id: message.id.clone(), part: 0.0 });
        self.say(News::Message(shown.clone()));
        // Only now, with the picture already on the screen, is it worth waiting
        // for a connection.
        let Some(client) = self.ready().await else { return };
        let kind = match (&message.more, message.kind) {
            (_, Kind::Photo) => MediaType::Image,
            (_, Kind::Video) => MediaType::Video,
            (More::Voice { song: false, .. }, Kind::Voice) => MediaType::Ptt,
            (_, Kind::Voice) => MediaType::Audio,
            (_, Kind::Sticker) => MediaType::Sticker,
            _ => MediaType::Document,
        };
        // The copy, because the one it came from may change meanwhile.
        let from = if once { &path } else { &file };
        let Some(up) = self.send_up(&client, &message.chat, &message.id, from, kind).await else {
            return self.gave_up(&message, "WhatsApp didn't accept the file");
        };
        let context = self.answer(answers, &message.chat).await;
        let (caption, context) = self.named(&client, &message.chat, &message.text, &message.mentions, context).await;
        let context = context.map(Box::new);
        let mut out_message = if message.kind == Kind::Photo {
            let mut options = ImageOptions::default().with_mimetype(mime);
            if !message.text.is_empty() {
                options = options.with_caption(caption);
            }
            if !small.is_empty() {
                options = options.with_jpeg_thumbnail(small);
            }
            if let Some(context) = context {
                options = options.with_context_info(context);
            }
            let mut picture = whatsapp_rust::media::image_message(up, options);
            if let Some(image) = picture.image_message.as_option_mut() {
                image.width = Some(width);
                image.height = Some(height);
            }
            picture
        } else if matches!(message.kind, Kind::Video | Kind::Voice | Kind::Sticker) {
            extra::sound_or_film(&message, mime, caption, context, up)
        } else {
            let mut options = DocumentOptions::default().with_mimetype(mime).with_file_name(name.clone());
            if !message.text.is_empty() {
                options = options.with_caption(caption);
            }
            if let Some(context) = context {
                options = options.with_context_info(context);
            }
            whatsapp_rust::media::document_message(up, options)
        };
        if let Some(album) = album {
            let mut key = wa::MessageKey::default();
            (key.id, key.remote_jid, key.from_me) = (Some(album), Some(message.chat.clone()), Some(true));
            out_message = whatsapp_rust::proto_helpers::wrap_as_album_child(out_message, key);
        }
        if once {
            out_message = extra::once(out_message);
        }
        self.say(News::Part { chat: message.chat.clone(), id: message.id.clone(), part: 1.0 });
        // Several files arrive in the order they were chosen.
        turn.come().await;
        let _ = out.send(Line::Ready { message: shown, out: out_message });
    }

    /// A message did not go out, and the window shows it.
    fn failed(&self, message: &Message) {
        if let Ok(ids) = self.store.set_status(&message.chat, vec![message.id.clone()], Status::Failed)
            && !ids.is_empty()
        {
            self.say(News::Status { chat: message.chat.clone(), ids, status: Status::Failed });
        }
    }

    /// A file that could not be sent says so, and can be tried again with the
    /// same id.
    fn gave_up(&self, message: &Message, why: &str) {
        self.failed(message);
        self.say(News::Problem(why.into()));
    }

    /// Fetches the file of a message, three at a time at most, and never the
    /// same one twice at once.
    async fn fetch(self: &Arc<Self>, ask: Ask) {
        let Ask::Fetch { chat, id } = ask else { return };
        if !self.fetching.lock().unwrap().insert((chat.clone(), id.clone())) {
            return;
        }
        let slot = self.fetch_slots.acquire().await.ok();
        let done = self.get_file(&chat, &id).await;
        drop(slot);
        self.fetching.lock().unwrap().remove(&(chat.clone(), id.clone()));
        if let Err(why) = done {
            self.say(News::File { chat, id, file: Err(why) });
        }
    }

    async fn get_file(&self, chat: &str, id: &str) -> Result<PathBuf, String> {
        let Ok(Some(client)) = tokio::time::timeout(Duration::from_secs(30), self.ready()).await else {
            return Err("There is no connection right now".into());
        };
        let Some(message) = self.store.message(chat, id).ok().flatten() else { return Err("That message is no longer on this PC".into()) };
        if message.raw.is_empty() {
            return Err("There is nothing to download for this message".into());
        }
        let whole = wa::Message::decode_from_slice(&message.raw).map_err(|_| "That message can't be read".to_string())?;
        let mime = message.media.as_ref().map(|m| m.mime.clone()).unwrap_or_default();
        let name = media_name(id, &mime);
        let folder = media_folder(&self.folder);
        std::fs::create_dir_all(&folder).map_err(|_| "The folder for files can't be made".to_string())?;
        let file = folder.join(&name);
        self.say(News::Part { chat: chat.into(), id: id.into(), part: 0.0 });
        self.download(&client, chat, id, &message, extra::inside(&whole), &file).await?;
        let _ = self.store.set_file(chat, id, &file);
        self.say(News::Part { chat: chat.into(), id: id.into(), part: 1.0 });
        self.say(News::File { chat: chat.into(), id: id.into(), file: Ok(file.clone()) });
        Ok(file)
    }

    async fn download(&self, client: &Client, chat: &str, id: &str, message: &Message, base: &wa::Message, file: &Path) -> Result<(), String> {
        let what: &dyn whatsapp_rust::download::Downloadable = if let Some(i) = base.image_message.as_option() {
            i
        } else if let Some(v) = base.video_message.as_option().or(base.ptv_message.as_option()) {
            v
        } else if let Some(a) = base.audio_message.as_option() {
            a
        } else if let Some(d) = base.document_message.as_option() {
            d
        } else if let Some(s) = base.sticker_message.as_option() {
            s
        } else {
            return Err("This message has no file".into());
        };
        let size = message.media.as_ref().map_or(0, |m| m.size);
        match self.fetch_down(client, chat, id, what, size, file).await {
            Ok(()) => Ok(()),
            // The server may have dropped it: ask the phone for it, once.
            Err(()) => self.again(client, chat, id, message, base, file).await,
        }
    }

    /// Asks the phone for a file the server no longer has, then fetches it.
    async fn again(&self, client: &Client, chat: &str, id: &str, message: &Message, base: &wa::Message, file: &Path) -> Result<(), String> {
        let gone = || "WhatsApp no longer has this file. Ask the sender to send it again.".to_string();
        let (key, kind, sha, len) = media_of(base).ok_or_else(gone)?;
        let chat_jid = Jid::from_str(chat).map_err(|_| gone())?;
        let message_id = MessageId::new(id).map_err(|_| gone())?;
        let sender = Jid::from_str(&message.sender).ok().filter(|_| !message.sender.is_empty());
        let target = MessageRef::new(&chat_jid, message_id, sender.as_ref(), message.own).map_err(|_| gone())?;
        let asked = client.media_reupload().request(&MediaReuploadRequest { target, media_key: &key }).await;
        let Ok(MediaRetryResult::Success { direct_path, .. }) = asked else { return Err(gone()) };
        let params = DownloadParams::reupload(direct_path, &key, &sha, len, kind).map_err(|_| gone())?;
        self.fetch_down(client, chat, id, &params, len, file).await.map_err(|()| gone())
    }

    /// Everything that needs no order and may fail quietly.
    async fn small(self: &Arc<Self>, ask: Ask) {
        let Some(mut client) = self.client() else { return };
        let mut _turn = None;
        let offline = client.wait_for_session_ready(Duration::from_secs(15)).await.is_err();
        if can_wait(&ask) {
            // Also with a connection: an older one may be about to go.
            _turn = Some(self.later.lock().await);
            match self.ready().await {
                Some(c) => client = c,
                None => return,
            }
        } else if offline {
            if let Ask::Lookup(phone) = ask {
                self.say(News::Lookup { phone, found: Lookup::Failed("There is no connection right now".into()) });
            } else if let Ask::Older(chat) = ask {
                self.say(News::Older { chat, end: false });
            } else if let Ask::Clear { chat, .. } = ask {
                self.say(News::Problem("There is no connection right now, so nothing was deleted".into()));
                self.say(News::Cleared { chat, upto: 0, starred: false, whole: false });
            } else if let Ask::Report { .. } = ask {
                self.say(News::Problem("There is no connection right now, so the report wasn't sent".into()));
            } else if matches!(ask, Ask::GroupChange { .. } | Ask::NewGroup { .. } | Ask::Join(_) | Ask::SetPrivacy { .. } | Ask::Yourself(_) | Ask::ShareWall(_) | Ask::CallAddress { .. } | Ask::Refuse { .. }) {
                self.say(News::Problem("There is no connection right now, so nothing was changed".into()));
            }
            return;
        }
        match ask {
            Ask::Typing { chat, on } => {
                if let Ok(j) = Jid::from_str(&chat) {
                    let _ = if on { client.chatstate().send_composing(&j).await } else { client.chatstate().send_paused(&j).await };
                }
            }
            Ask::Here(on) => {
                let _ = if on { client.presence().set_available().await } else { client.presence().set_unavailable().await };
            }
            Ask::Watch(chat) if is_channel(&chat) => self.watch_channel(&client, chat).await,
            Ask::Older(chat) if is_channel(&chat) => self.older_posts(&client, chat).await,
            Ask::Group(chat) => self.group_info(&client, chat).await,
            Ask::GroupChange { chat, what } => self.group_change(&client, chat, what).await,
            Ask::NewGroup { name, who, photo } => self.new_group(&client, name, who, photo).await,
            Ask::Join(code) => self.join(&client, code).await,
            Ask::About(who) => self.about(&client, who).await,
            Ask::Code(who) => self.code(&client, who).await,
            Ask::Yourself(what) => self.yourself(&client, what).await,
            Ask::Looked { id } => self.looked(&client, id).await,
            Ask::Viewers(id) => self.viewers(id),
            Ask::Channels => self.channels(&client).await,
            Ask::FindChannel(code) => self.find_channel(&client, code).await,
            Ask::Follow { chat, on } => self.follow(&client, chat, on).await,
            Ask::HushChannel { chat, on } => self.hush_channel(&client, chat, on).await,
            Ask::Privacy => self.privacy(&client).await,
            Ask::SetPrivacy { what, value } => self.set_privacy(&client, what, value).await,
            Ask::Hush { who, on } => {
                let Ok(jid) = Jid::from_str(&who) else { return };
                if client.chat_actions().set_user_status_mute(&jid, on).await.is_err() {
                    self.say(News::Problem("WhatsApp didn't accept that".into()));
                } else {
                    let _ = self.store.mark("hush", &who, on);
                }
                self.hushed();
            }
            Ask::NewTimer(seconds) => {
                if client.set_default_disappearing_mode(seconds).await.is_err() {
                    self.say(News::Problem("WhatsApp didn't accept that".into()));
                }
            }
            Ask::KeepArchived(on) => {
                if client.app_state_settings().set_keep_chats_archived(on).await.is_err() {
                    self.say(News::Problem("WhatsApp didn't accept that".into()));
                }
            }
            Ask::ShareWall(chat) => self.share_wall(&client, &chat).await,
            Ask::Lock { chat, on } => {
                let Ok(jid) = Jid::from_str(&chat) else { return };
                let done = if on { client.chat_actions().lock_chat(&jid).await } else { client.chat_actions().unlock_chat(&jid).await };
                if done.is_err() {
                    self.say(News::Problem("WhatsApp didn't accept that. The chat is locked on this PC only.".into()));
                }
                self.chat_row(&chat, jid.is_group(), ChatChange { locked: Some(on), ..Default::default() });
            }
            Ask::Watch(chat) => {
                let Ok(j) = Jid::from_str(&chat) else { return };
                if j.is_group() {
                    self.group(&client, &j).await;
                    for id in self.store.recent_senders(&chat, 3).unwrap_or_default() {
                        self.face(&client, &id, false).await;
                    }
                } else {
                    let _ = client.presence().subscribe(j).await;
                    self.face(&client, &chat, false).await;
                }
            }
            Ask::Older(chat) => {
                let oldest = self.store.oldest(&chat).ok().flatten();
                let Some((m, j)) = oldest.zip(Jid::from_str(&chat).ok()) else {
                    return self.say(News::Older { chat, end: true });
                };
                self.older.lock().unwrap().insert(chat.clone());
                if client.fetch_message_history(&j, &m.id, m.own, m.time, OLDER).await.is_err() {
                    self.older.lock().unwrap().remove(&chat);
                    return self.say(News::Older { chat, end: false });
                }
                // The phone may be off.
                tokio::time::sleep(Duration::from_secs(25)).await;
                if self.older.lock().unwrap().remove(&chat) {
                    self.say(News::Older { chat, end: false });
                }
            }
            Ask::Lookup(name) if name.starts_with('@') => {
                use whatsapp_rust::wacore::iq::usync::UsernameLookup;
                let mut parts = name.split_whitespace();
                let (user, key) = (parts.next().unwrap_or_default(), parts.next());
                let found = match client.contacts().find_by_username(user, key).await {
                    Ok(UsernameLookup::Found(u)) => {
                        let lid = u.jid.to_non_ad_string();
                        let id = u.pn_jid.as_ref().map_or(lid.clone(), |p| p.to_non_ad_string());
                        if u.jid.is_lid() && id != lid {
                            self.same(&lid, &id);
                        }
                        let id = self.name_of(&client, &id).await;
                        let nameless = self.store.person(&id).ok().flatten().is_none_or(|p| p.name.is_empty() && p.push.is_empty());
                        self.person(PersonChange { phone: digits(&id), push: nameless.then(|| user.to_string()), id: id.clone(), ..Default::default() });
                        Lookup::Found(id)
                    }
                    Ok(UsernameLookup::NotFound) => Lookup::Nobody,
                    Ok(_) if key.is_some() => Lookup::Failed("That username key is wrong".into()),
                    Ok(_) => Lookup::Failed("This username needs a key. Type it after the name.".into()),
                    Err(_) => Lookup::Failed("WhatsApp didn't answer. Try again in a moment.".into()),
                };
                self.say(News::Lookup { phone: name, found });
            }
            Ask::Lookup(phone) => {
                let found = match client.contacts().is_on_whatsapp(&[Jid::pn(phone.as_str())]).await {
                    Ok(all) => match all.into_iter().find(|r| r.is_registered) {
                        Some(r) => {
                            let number = if r.jid.is_lid() { r.pn_jid.clone().unwrap_or(r.jid.clone()) } else { r.jid.clone() };
                            let id = number.to_non_ad_string();
                            if let Some(lid) = &r.lid {
                                self.same(&lid.to_non_ad_string(), &id);
                            }
                            self.person(PersonChange { phone: digits(&id), id: id.clone(), ..Default::default() });
                            Lookup::Found(id)
                        }
                        None => Lookup::Nobody,
                    },
                    Err(_) => Lookup::Failed("WhatsApp didn't answer. Try again in a moment.".into()),
                };
                self.say(News::Lookup { phone, found });
            }
            Ask::Star { chat, id, on } => {
                let Some(message) = self.store.message(&chat, &id).ok().flatten() else { return };
                let Some(place) = Place::new(&chat, &message) else {
                    return self.say(News::Problem("That message can't be marked".into()));
                };
                let Some(target) = place.target(&id, &message) else {
                    return self.say(News::Problem("That message can't be marked".into()));
                };
                // Only for you, on all your devices.
                let done = if on { client.chat_actions().star_message(&target).await } else { client.chat_actions().unstar_message(&target).await };
                if done.is_err() {
                    return self.say(News::Problem("WhatsApp couldn't mark the message".into()));
                }
                if self.store.star(&chat, &id, on).is_ok() {
                    self.message_row(&chat, &id);
                }
            }
            Ask::PinMessage { chat, id, on } => {
                let Some(message) = self.store.message(&chat, &id).ok().flatten() else { return };
                let place = Place::new(&chat, &message);
                let done = match place.as_ref().and_then(|p| p.target(&id, &message)) {
                    Some(t) if on => client.pin_message(&t, Default::default()).await.is_ok(),
                    Some(t) => client.unpin_message(&t).await.is_ok(),
                    None => false,
                };
                if done {
                    let _ = self.store.pin(&chat, &id, if on { now() + read::WEEK as i64 * 1000 } else { 0 });
                } else {
                    self.say(News::Problem("WhatsApp didn't accept that. In some groups only admins can pin.".into()));
                }
                // As it is now, also when it did not work.
                self.pins(&chat);
            }
            Ask::Keep { chat, id, on } => {
                let Some(message) = self.store.message(&chat, &id).ok().flatten() else { return };
                let place = Place::new(&chat, &message);
                let done = match place.as_ref().and_then(|p| p.target(&id, &message)) {
                    Some(t) => client.keep_message(&t, on).await.is_ok(),
                    None => false,
                };
                if !done {
                    self.say(News::Problem("WhatsApp didn't accept that".into()));
                } else if self.store.keep(&chat, &id, on).is_ok() {
                    self.message_row(&chat, &id);
                }
            }
            Ask::Timer { chat, seconds } => {
                let Ok(jid) = Jid::from_str(&chat) else { return };
                let done = if jid.is_group() {
                    client.groups().set_ephemeral(jid.clone(), seconds).await.is_ok()
                } else {
                    client.set_chat_disappearing_timer(jid.clone(), seconds).await.is_ok()
                };
                if !done {
                    self.say(News::Problem("WhatsApp didn't accept that. In some groups only admins can change it.".into()));
                }
                // Also when it did not work: the window goes back to how it is.
                self.chat_row(&chat, jid.is_group(), ChatChange { timer: done.then_some(seconds), ..Default::default() });
            }
            Ask::Clear { chat, upto, whole } => {
                let Ok(jid) = Jid::from_str(&chat) else { return };
                use whatsapp_rust::{ClearChatOptions, MediaDeletion};
                let mut range = wa::sync_action_value::SyncActionMessageRange::default();
                range.last_message_timestamp = Some(upto / 1000);
                let done = if whole {
                    client.chat_actions().delete_chat(&jid, true, Some(range)).await
                } else {
                    client.chat_actions().clear_chat_with_options(&jid, ClearChatOptions::default().with_media(MediaDeletion::Delete), Some(range)).await
                };
                if done.is_err() {
                    self.say(News::Problem("WhatsApp didn't accept that. The messages are still here.".into()));
                    return self.say(News::Cleared { chat, upto: 0, starred: false, whole: false });
                }
                self.clear_here(chat, upto, whole, whole);
            }
            Ask::Report { chat } => {
                let Ok(jid) = Jid::from_str(&chat) else { return };
                let last = self.store.newest_of_others(&chat, 1).unwrap_or_default().pop();
                let Some(m) = last.and_then(|l| self.store.message(&chat, &l.0).ok().flatten()) else {
                    return self.say(News::Problem("There is no message from them to report yet".into()));
                };
                let group = jid.is_group();
                let mut r = whatsapp_rust::SpamReportRequest::default();
                r.message_id = m.id.clone();
                r.message_timestamp = (m.time / 1000).max(0) as u64;
                r.participant_jid = Jid::from_str(&m.sender).ok().filter(|_| group);
                r.group_jid = group.then(|| jid.clone());
                r.group_subject = self.store.chat(&chat).ok().flatten().map(|c| c.name).filter(|_| group);
                r.spam_flow = if group { whatsapp_rust::SpamFlow::GroupInfoReport } else { whatsapp_rust::SpamFlow::ContactInfo };
                r.raw_message = (!m.raw.is_empty()).then_some(m.raw);
                r.from_jid = Some(jid);
                if client.send_spam_report(r).await.is_err() {
                    self.say(News::Problem("WhatsApp didn't accept the report".into()));
                }
            }
            Ask::Pin { chat, on } => {
                let Ok(jid) = Jid::from_str(&chat) else { return };
                let done = if on { client.chat_actions().pin_chat(&jid).await } else { client.chat_actions().unpin_chat(&jid).await };
                if done.is_err() {
                    return self.say(News::Problem("WhatsApp didn't accept that".into()));
                }
                self.chat_row(&chat, jid.is_group(), ChatChange { pinned: Some(on), ..Default::default() });
            }
            Ask::Mute { chat, until } => {
                let Ok(jid) = Jid::from_str(&chat) else { return };
                let off = until == 0 || (until != i64::MAX && until <= now());
                let actions = client.chat_actions();
                let done = if off {
                    actions.unmute_chat(&jid).await
                } else if until == i64::MAX {
                    actions.mute_chat(&jid).await
                } else {
                    actions.mute_chat_until(&jid, until).await
                };
                if done.is_err() {
                    return self.say(News::Problem("WhatsApp didn't accept that".into()));
                }
                self.chat_row(&chat, jid.is_group(), ChatChange { muted: Some(if off { 0 } else { until }), ..Default::default() });
            }
            Ask::Archive { chat, on } => {
                let Ok(jid) = Jid::from_str(&chat) else { return };
                let done = if on { client.chat_actions().archive_chat(&jid, None).await } else { client.chat_actions().unarchive_chat(&jid, None).await };
                if done.is_err() {
                    return self.say(News::Problem("WhatsApp didn't accept that".into()));
                }
                self.chat_row(&chat, jid.is_group(), ChatChange { archived: Some(on), ..Default::default() });
            }
            Ask::Mark { chat, on } => {
                let Ok(jid) = Jid::from_str(&chat) else { return };
                // Marked by hand means unread, also on the other devices.
                if client.chat_actions().mark_chat_as_read(&jid, !on, None).await.is_err() {
                    return self.say(News::Problem("WhatsApp didn't accept that".into()));
                }
                self.chat_row(&chat, jid.is_group(), ChatChange { marked: Some(on), ..Default::default() });
            }
            Ask::Heard { chat, id } => self.heard(&client, chat, id).await,
            Ask::Contact { who, name } => self.contact(&client, who, name).await,
            Ask::Block { who, on } => {
                let Ok(jid) = Jid::from_str(&who) else { return };
                let done = if on { client.blocking().block(&jid).await } else { client.blocking().unblock(&jid).await };
                if done.is_err() {
                    return self.say(News::Problem("WhatsApp didn't accept that".into()));
                }
                self.say(News::Blocked { who, on });
            }
            Ask::Refuse { who, id } => self.refuse(&client, &who, &id).await,
            Ask::CallAddress { video } => {
                use whatsapp_rust::voip::CallLinkMedia::{Audio, Video};
                let made = client.voip().create_call_link(if video { Video } else { Audio }).await;
                self.say(News::CallAddress(made.map(|l| l.url()).map_err(|_| "Couldn't create a call link".into())));
            }
            _ => {}
        }
    }
}

/// A time of WhatsApp in milliseconds. Some of its times are in seconds.
fn millis(t: i64) -> i64 {
    // The last moment of that second, as messages have no part of one.
    if t < 100_000_000_000 { t * 1000 + 999 } else { t }
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// What the file of a message is, to ask the phone for it once more.
fn media_of(base: &wa::Message) -> Option<([u8; 32], MediaType, Vec<u8>, u64)> {
    let (key, sha, len, kind) = if let Some(i) = base.image_message.as_option() {
        (&i.media_key, &i.file_sha256, i.file_length, MediaType::Image)
    } else if let Some(v) = base.video_message.as_option().or(base.ptv_message.as_option()) {
        (&v.media_key, &v.file_sha256, v.file_length, MediaType::Video)
    } else if let Some(a) = base.audio_message.as_option() {
        (&a.media_key, &a.file_sha256, a.file_length, MediaType::Audio)
    } else if let Some(d) = base.document_message.as_option() {
        (&d.media_key, &d.file_sha256, d.file_length, MediaType::Document)
    } else {
        let s = base.sticker_message.as_option()?;
        (&s.media_key, &s.file_sha256, s.file_length, MediaType::Sticker)
    };
    let key: [u8; 32] = key.clone()?.try_into().ok()?;
    Some((key, kind, sha.clone()?, len.unwrap_or(0)))
}

/// Lists of receivers and robots are not for this app.
fn shown(chat: &Jid) -> bool {
    chat.is_status_broadcast() || !(chat.is_broadcast_list() || chat.is_bot())
}

/// The phone number in an id.
fn digits(id: &str) -> Option<String> {
    id.strip_suffix("@s.whatsapp.net").map(|d| d.to_string())
}

/// Used by the tests of the window, too.
pub fn person_of(id: &str) -> Person {
    Person { id: id.into(), phone: digits(id).unwrap_or_default(), ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn somebody_looked_at_how_the_login_is_kept() {
        let asked = format!("whatsapp-rust = {{ version = \"={LOGIN_OF}\"");
        assert!(include_str!("../Cargo.toml").contains(&asked), "Does this version of whatsapp-rust change the tables of the login? Then raise LOGIN. Set LOGIN_OF in any case.");
    }

    #[test]
    fn only_the_latest_live_sync_can_finish_login() {
        let mut clock = SyncClock::default();
        clock.connection(true);
        let initial = clock.arm().unwrap();
        let latest = clock.arm().unwrap();
        assert!(!clock.current(initial));
        assert!(clock.current(latest));
        clock.connection(false);
        assert!(clock.arm().is_none());
        assert!(!clock.current(latest));
        clock.connection(true);
        assert!(!clock.current(latest));
        let retry = clock.arm().unwrap();
        assert!(clock.current(retry));
    }

    #[test]
    fn ids_are_new_and_look_right() {
        let all: HashSet<String> = (0..1000).map(|_| new_id()).collect();
        assert_eq!(all.len(), 1000);
        assert!(all.iter().all(|i| i.len() == 22 && i.starts_with("3EB0") && i.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase())));
        assert!(all.iter().all(|i| MessageId::new(i.as_str()).is_ok()));
    }

    #[test]
    fn names_in_a_text_become_ids() {
        let named = |who: &str, name: &str| Mention { who: who.into(), name: name.into() };
        let all = [named("1@s.whatsapp.net", "Maya"), named("2@s.whatsapp.net", "Maya Lind"), named(ALL, "all")];
        let who: Vec<String> = ["11@lid", "22@lid", ALL].map(String::from).into();
        let (text, ids, everybody) = with_ids("Hi @Maya Lind and @Maya, mail a@b.c", &all, &who);
        assert_eq!(text, "Hi @22 and @11, mail a@b.c");
        assert_eq!(ids, ["22@lid", "11@lid"]);
        assert!(!everybody);
        assert_eq!(with_ids("@all look", &all, &who), ("@all look".into(), vec![], true));
        // Times in seconds and in milliseconds.
        assert_eq!((millis(1_700_000_000), millis(1_700_000_000_123)), (1_700_000_000_999, 1_700_000_000_123));
    }

    #[test]
    fn numbers_are_hidden() {
        assert_eq!(hide_numbers("error 404 for 4915112345678@x"), "error 404 for …@x");
        assert_eq!(digits("49151@s.whatsapp.net").as_deref(), Some("49151"));
        assert_eq!(digits("77@lid"), None);
    }

    #[test]
    fn only_chats_are_shown() {
        for (id, is) in [("49151@s.whatsapp.net", true), ("1@lid", true), ("12-34@g.us", true), ("status@broadcast", true), ("1@newsletter", true), ("99@broadcast", false)] {
            assert_eq!(shown(&Jid::from_str(id).unwrap()), is, "{id}");
        }
    }

    #[test]
    fn an_end_comes_from_what_a_file_is() {
        assert_eq!(safe_ext("image/jpeg"), "jpg");
        // WhatsApp writes the codecs beside the kind.
        assert_eq!(safe_ext("audio/ogg; codecs=opus"), "ogg");
        assert_eq!(safe_ext("  APPLICATION/PDF "), "pdf");
        assert_eq!(safe_ext("text/vcard"), "vcf");
        // What this app does not know gets an end that says nothing.
        assert_eq!(safe_ext("application/x-made-up"), "bin");
        assert_eq!(safe_ext(""), "bin");
        // Nothing anybody sends can put a path in it.
        assert!(!safe_ext("../../evil").contains('/'));
        assert!(!safe_ext("a.b/c").contains('.'));
    }

    #[test]
    fn a_file_is_named_after_its_message() {
        assert_eq!(media_name("3EB0A1B2C3D4E5F6", "image/jpeg"), "3EB0A1B2C3D4E5F6.jpg");
        assert_eq!(media_name("3EB0A1", "application/pdf"), "3EB0A1.pdf");
        // Nor does anything that could walk out of the folder.
        assert_eq!(media_name("../../etc/passwd", "image/png"), "etcpasswd.png");
        assert_eq!(media_name("C:\\Users\\me\\x", "text/plain"), "CUsersmex.txt");
        assert_eq!(media_name("///", "audio/ogg"), "message.ogg");
        assert_eq!(media_name("", "image/webp"), "message.webp");
        // Ids are short, so names stay short.
        assert!(media_name(&"a".repeat(500), "image/png").len() <= 68);
    }

    #[test]
    fn what_a_file_of_this_pc_is() {
        assert_eq!(mime_of("holiday.JPG"), "image/jpeg");
        assert_eq!(mime_of("notes.pdf"), "application/pdf");
        assert_eq!(mime_of("no end"), "application/octet-stream");
        assert_eq!(mime_of("x.unknown"), "application/octet-stream");
        // Both ways agree on the ends this app makes itself.
        for mime in ["image/jpeg", "video/mp4", "audio/ogg", "application/pdf", "text/plain"] {
            assert_eq!(mime_of(&format!("a.{}", safe_ext(mime))), mime, "{mime}");
        }
    }

    #[test]
    fn a_preview_is_small_and_a_jpeg() {
        use glass_kit::image::ImageEncoder as _;
        // A picture made up here, never read from anywhere.
        let picture = glass_kit::image::RgbImage::from_fn(200, 100, |x, y| glass_kit::image::Rgb([x as u8, y as u8, 128]));
        let mut png = Vec::new();
        let mut sink = std::io::Cursor::new(&mut png);
        glass_kit::image::codecs::png::PngEncoder::new(&mut sink)
            .write_image(picture.as_raw(), 200, 100, glass_kit::image::ExtendedColorType::Rgb8)
            .unwrap();
        let (small, width, height) = preview(&png).unwrap();
        assert_eq!((width, height), (200, 100));
        assert!(small.starts_with(&[0xff, 0xd8]), "a JPEG starts with FFD8");
        let again = glass_kit::image::load_from_memory(&small).unwrap();
        assert!(again.width() <= 64 && again.height() <= 64);

        // What is no picture has no preview.
        assert!(preview(b"not a picture at all").is_none());
        assert!(preview(&[]).is_none());
    }

    #[test]
    fn the_file_of_a_message_is_what_the_phone_needs() {
        let mut picture = wa::message::ImageMessage::default();
        picture.media_key = Some(vec![7; 32]);
        picture.file_sha256 = Some(vec![9; 32]);
        picture.file_length = Some(1234);
        let mut whole = wa::Message::default();
        whole.image_message = MessageField::some(picture);
        let (key, kind, sha, len) = media_of(&whole).unwrap();
        assert_eq!((key, kind, sha, len), ([7u8; 32], MediaType::Image, vec![9u8; 32], 1234));

        // Nothing to ask for when there is no file, or no key.
        assert!(media_of(&wa::Message::text("hi")).is_none());
        let mut empty = wa::message::DocumentMessage::default();
        empty.file_sha256 = Some(vec![1; 32]);
        let mut whole = wa::Message::default();
        whole.document_message = MessageField::some(empty);
        assert!(media_of(&whole).is_none());
    }
}
