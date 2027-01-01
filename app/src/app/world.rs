//! The accounts: opening them, hearing from their connections, and bringing
//! chats from the disk into the window. Nothing here waits, everything slow
//! runs beside the window and comes back later.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use glass_kit::prelude::*;
use glass_kit::{image, win};

use super::talk::{Chat, Have, Line, Older};
use super::{Pools, people};
use crate::link::{self, Link};
use crate::model::*;
use crate::store::Store;

/// So many messages are read at once.
const PAGE: usize = 60;
/// Who types without a sign of life for so long has stopped.
const TYPES_FOR: f64 = 25.0;

/// One account and its connection.
pub struct Acc {
    pub info: Account,
    /// Your own id.
    pub me: PersonId,
    pub(super) store: Option<Store>,
    link: Option<Link>,
}

impl Acc {
    pub fn made_up(info: Account) -> Self {
        Self { info, me: people::ME.into(), store: None, link: None }
    }
}

/// What comes back from the disk.
pub enum Back {
    World { key: String, chats: Vec<ChatRow>, people: Vec<Person> },
    /// Who wrote last in each group.
    Senders { key: String, all: Vec<(PersonId, Vec<PersonId>)> },
    Messages { key: String, chat: PersonId, list: Vec<Message>, older: bool, pins: Vec<Message> },
    Unread { key: String, count: u32 },
    Face { key: String, id: PersonId, size: (u32, u32), rgba: Vec<u8>, small: Vec<Vec<u8>> },
    /// Messages for the panel at the side.
    Hits { key: String, what: super::list::What, list: Vec<Message> },
    Stickers { key: String, list: Vec<Message> },
    Calls { key: String, list: Vec<Call> },
    Rooms { key: String, list: Vec<Room> },
    Large { key: String, chat: PersonId, list: Vec<Message> },
    Problem(String),
}

/// Incremental badge delta while the window is asleep. A read receipt
/// only clears pending messages in that account, even for a shared chat.
#[derive(Default)]
struct Pending {
    by_account: HashMap<String, HashMap<PersonId, u32>>,
    total: u32,
}

impl Pending {
    fn record(&mut self, key: &str, news: &News) {
        match news {
            News::Message(m) if !m.own && !m.edited && is_chat(&m.chat) => {
                let chats = self.by_account.entry(key.to_owned()).or_default();
                *chats.entry(m.chat.clone()).or_default() += 1;
                self.total += 1;
            }
            News::Read { chat } => {
                if let Some(n) = self.by_account.get_mut(key).and_then(|chats| chats.remove(chat)) {
                    self.total -= n;
                }
            }
            _ => {}
        }
    }
}

/// Progress is replaceable until a completion or failure for that transfer.
/// Keep durable events in arrival order, even when a file is retried.
#[derive(Default)]
struct Inbox {
    events: Vec<(String, News)>,
    progress: HashMap<(String, PersonId, String), usize>,
}

impl Inbox {
    fn push(&mut self, key: String, news: News) {
        match &news {
            News::Part { chat, id, .. } => {
                let slot = self.progress.entry((key.clone(), chat.clone(), id.clone())).or_insert(self.events.len());
                if let Some(event) = self.events.get_mut(*slot) {
                    event.1 = news;
                    return;
                }
            }
            News::File { chat, id, .. } => {
                self.progress.remove(&(key.clone(), chat.clone(), id.clone()));
            }
            News::Status { chat, ids, status: Status::Failed } => {
                for id in ids {
                    self.progress.remove(&(key.clone(), chat.clone(), id.clone()));
                }
            }
            _ => {}
        }
        self.events.push((key, news));
    }
}

pub struct Office {
    pub all: Vec<Acc>,
    /// The account that is shown.
    pub now: usize,
    news: Jobs<(String, News)>,
    back: Jobs<Back>,
    /// Going to this account since this time.
    pub going: Option<(String, f64)>,
    /// The chats of this account were shown already.
    shown: bool,
    front: bool,
    /// Where you are typing, and since when nothing was typed.
    pub(super) writing: Option<(usize, f64)>,
    typing_since: HashMap<usize, f64>,
    /// Came while the window was hidden.
    held: Inbox,
    /// Came before that, and goes into the chats a few at a time.
    due: VecDeque<(String, News)>,
    /// Pictures of people that wait for the next frame.
    faces: VecDeque<Back>,
    pending: Pending,
}

/// So long a frame may take in what came.
const AT_ONCE: Duration = Duration::from_millis(4);

impl Office {
    pub fn new(ctx: &Context) -> Self {
        Self {
            all: Vec::new(),
            now: 0,
            news: Jobs::new(ctx),
            back: Jobs::new(ctx),
            going: None,
            shown: false,
            front: false,
            writing: None,
            typing_since: HashMap::new(),
            held: Inbox::default(),
            due: VecDeque::new(),
            faces: VecDeque::new(),
            pending: Pending::default(),
        }
    }
    pub fn acc(&self) -> Option<&Acc> {
        self.all.get(self.now)
    }
    fn hold(&mut self, key: String, news: News) {
        self.pending.record(&key, &news);
        self.held.push(key, news);
    }
    pub fn key(&self) -> String {
        self.acc().map_or(String::new(), |a| a.info.key.clone())
    }
}

fn accounts(shell: &Shell) -> PathBuf {
    shell.folder.join("accounts")
}

type Opened = Vec<(String, Result<Store, String>)>;

/// The accounts that are being opened while the window is made.
static EARLY: Mutex<Option<JoinHandle<Opened>>> = Mutex::new(None);

/// Starts to open all accounts. The window takes some time of its own to come,
/// and so nobody waits for the disk after it.
pub fn open_early(folder: &std::path::Path) {
    let folder = folder.join("accounts");
    *EARLY.lock().unwrap() = Some(std::thread::spawn(move || open_all(&folder)));
}

/// The messages of every account on this PC, in the order of their names.
fn open_all(folder: &std::path::Path) -> Opened {
    let _ = std::fs::create_dir_all(folder);
    link::clean(folder);
    let mut keys: Vec<String> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        // Otherwise only a code was shown and nobody scanned it.
        .filter(|key| folder.join(key).join("messages.db").exists() || folder.join(key).join("session.db").exists())
        .collect();
    keys.sort();
    keys.into_iter()
        .map(|key| {
            let store = open_store(&folder.join(&key));
            (key, store)
        })
        .collect()
}

fn open_store(folder: &std::path::Path) -> Result<Store, String> {
    let store = Store::open(folder)?;
    if glass_kit::place::portable() {
        // The folder of the app may be somewhere else since the last time.
        store.settle(folder)?;
    }
    Ok(store)
}

impl Pools {
    // ----- accounts -----

    /// Opens all accounts of this PC and connects them.
    pub(super) fn start_real(&mut self, ctx: &mut Context, shell: &mut Shell) {
        let folder = accounts(shell);
        let early = EARLY.lock().unwrap().take().and_then(|t| t.join().ok());
        for (key, store) in early.unwrap_or_else(|| open_all(&folder)) {
            self.open_account(shell, key, Some(store));
        }
        if self.office.all.is_empty() {
            self.add_account(ctx, shell);
            return;
        }
        let last = shell.settings.get("account").unwrap_or_default().to_string();
        self.office.now = self.office.all.iter().position(|a| a.info.key == last).unwrap_or(0);
        self.load_world();
        for n in 0..self.office.all.len() {
            self.count_unread(n);
        }
    }

    /// `early`: its messages, if they were opened before the window.
    fn open_account(&mut self, shell: &mut Shell, key: String, early: Option<Result<Store, String>>) {
        let folder = accounts(shell).join(&key);
        let store = match early.unwrap_or_else(|| open_store(&folder)) {
            Ok(s) => s,
            Err(e) => {
                shell.say(e);
                return;
            }
        };
        let read = |what: &str| shell.settings.get(&format!("{what} {key}")).unwrap_or_default().to_string();
        let info = Account { name: read("name"), phone: read("phone"), key: key.clone(), ..Default::default() };
        let tell = self.office.news.tell();
        let link = Link::start(&folder, store.clone(), Arc::new(move |n| tell.send((key.clone(), n))));
        let me = if info.phone.is_empty() { String::new() } else { format!("{}@s.whatsapp.net", info.phone) };
        self.office.all.push(Acc { info, me, store: Some(store), link: Some(link) });
    }

    pub(super) fn add_account(&mut self, ctx: &mut Context, shell: &mut Shell) {
        if self.made_up {
            shell.say("These people are made up, there is nothing to link");
            return;
        }
        // One that waits for its phone already is enough.
        if let Some(a) = self.office.all.iter().find(|a| a.me.is_empty()) {
            let key = a.info.key.clone();
            return self.switch(ctx, shell, &key);
        }
        let key = format!("account-{}", super::talk::now() / 1000);
        self.open_account(shell, key.clone(), None);
        if self.office.all.len() == 1 {
            self.office.now = 0;
            self.load_world();
            self.login.panel.open(Rect::from_center_size(shell.body.center(), Vec2::splat(44.0)));
        } else {
            self.switch(ctx, shell, &key);
        }
    }

    /// All drops go into the button with the account, then the people of the
    /// other one come out of it.
    pub(super) fn switch(&mut self, ctx: &mut Context, shell: &mut Shell, key: &str) {
        if self.office.key() == key && self.office.going.is_none() {
            self.login_if_needed(shell);
            return;
        }
        self.delete_now();
        self.photo = None;
        self.big = false;
        self.shown = Default::default();
        self.find_close();
        self.pick.panel.close();
        self.login.panel.close();
        self.office.going = Some((key.into(), ctx.time));
        self.flow.drain = Some(super::accounts::button(shell.body).center());
        self.dirty = true;
        ctx.request_repaint();
    }

    fn arrive(&mut self, shell: &mut Shell, key: &str) {
        let Some(n) = self.office.all.iter().position(|a| a.info.key == key) else { return };
        self.save_drafts();
        self.office.now = n;
        self.office.shown = false;
        self.office.typing_since.clear();
        self.office.writing = None;
        if self.made_up {
            let world = if n == 0 { people::world(&self.scenes, super::talk::now()) } else { people::other_world(&self.scenes, super::talk::now()) };
            self.set_world(world.chats, world.people, world.pictures);
            self.sheets_made_up();
            self.flow_out(shell);
            return;
        }
        shell.settings.set("account", key);
        self.set_world(Vec::new(), HashMap::new(), HashMap::new());
        self.load_world();
        self.login_if_needed(shell);
    }

    /// Everybody comes out of the button with the account.
    fn flow_out(&mut self, shell: &Shell) {
        let from = super::accounts::button(shell.body).center();
        for b in &mut self.flow.blobs {
            b.hide_at(from);
        }
        self.flow.drain = None;
        self.dirty = true;
        self.office.shown = true;
    }

    pub(super) fn log_out(&mut self, ctx: &mut Context, shell: &mut Shell, key: &str) {
        let Some(n) = self.office.all.iter().position(|a| a.info.key == key) else { return };
        if self.made_up {
            shell.say("These people are made up, there is nothing to log out");
            return;
        }
        let here = n == self.office.now;
        if here {
            // What can still be undone belongs to these people.
            self.delete_now();
        }
        self.call_without(ctx, n);
        self.ring_without(n);
        let gone = self.office.all.remove(n);
        if let Some(l) = &gone.link {
            // This also removes its folder.
            l.ask(Ask::LogOut);
        }
        for what in ["name", "phone"] {
            shell.settings.remove(&format!("{what} {key}"));
        }
        if n < self.office.now {
            self.office.now -= 1;
        }
        if !here {
            return;
        }
        self.reset();
        self.office.now = 0;
        self.set_world(Vec::new(), HashMap::new(), HashMap::new());
        match self.office.all.first().map(|a| a.info.key.clone()) {
            Some(next) => {
                self.office.going = Some((next, ctx.time - 1.0));
                ctx.request_repaint();
            }
            None => self.add_account(ctx, shell),
        }
    }

    /// Whether this account has to be linked before anything can be done.
    fn login_if_needed(&mut self, shell: &Shell) {
        let Some(a) = self.office.acc() else { return };
        let on = match a.info.login {
            Login::Qr(_) | Login::Code(_) | Login::Linking | Login::RanOut | Login::LoggedOut | Login::Failed(_) => true,
            Login::Starting | Login::Syncing(_) => a.me.is_empty() || (self.chats.is_empty() && self.login.panel.on),
            Login::Online | Login::Offline => false,
        };
        if on && !self.login.panel.on {
            self.login.panel.open(Rect::from_center_size(shell.body.center(), Vec2::splat(44.0)));
        } else if !on && self.login.panel.on {
            self.login.panel.close();
        }
    }

    pub(super) fn leave_login(&mut self, ctx: &mut Context, shell: &mut Shell) {
        self.login.panel.close();
        let empty = self.office.acc().is_some_and(|a| a.me.is_empty());
        if empty && self.office.all.len() > 1 {
            let key = self.office.key();
            self.log_out(ctx, shell, &key);
        }
    }

    pub(super) fn accounts(&self) -> Vec<Account> {
        self.office
            .all
            .iter()
            .enumerate()
            .map(|(n, a)| {
                let mut i = a.info.clone();
                if n == self.office.now {
                    i.unread = self.teller.current_unread;
                }
                i
            })
            .collect()
    }

    pub(super) fn ask(&self, what: Ask) {
        if let Some(l) = self.office.acc().and_then(|a| a.link.as_ref()) {
            use super::sounds::Cue;
            match &what {
                Ask::Send { .. } | Ask::SendFile { .. } | Ask::Forward { .. } => self.teller.sounds.play(Cue::Send),
                Ask::Pin { on, .. } | Ask::PinMessage { on, .. } => self.teller.sounds.play(if *on { Cue::Pin } else { Cue::Unpin }),
                Ask::Archive { on, .. } => self.teller.sounds.play(if *on { Cue::Archive } else { Cue::Undo }),
                Ask::Star { on, .. } => self.teller.sounds.play(if *on { Cue::Saved } else { Cue::Deselect }),
                Ask::Mute { until, .. } => self.teller.sounds.play(if *until == 0 { Cue::SwitchOff } else { Cue::SwitchOn }),
                Ask::Post { .. } => self.teller.sounds.play(Cue::StatusPosted),
                Ask::Edit { .. } => self.teller.sounds.play(Cue::Saved),
                Ask::React { emoji, .. } if !emoji.is_empty() => self.teller.sounds.play(Cue::Reaction),
                _ => {}
            }
            l.ask(what);
        }
    }

    pub fn me(&self) -> PersonId {
        if self.made_up { people::ME.into() } else { self.office.acc().map_or(String::new(), |a| a.me.clone()) }
    }

    // ----- from the disk -----

    fn load_world(&mut self) {
        let Some(a) = self.office.acc() else { return };
        let (Some(store), key) = (a.store.clone(), a.info.key.clone()) else { return };
        self.office.back.run_with(move |tell| {
            let (chats, people) = match (store.chats(), store.people()) {
                (Ok(c), Ok(p)) => (c, p),
                (Err(e), _) | (_, Err(e)) => {
                    tell.send(Back::Problem(format!("The chats can't be read: {e}")));
                    return;
                }
            };
            let faces: Vec<(PersonId, PathBuf)> = people.iter().filter_map(|p| Some((p.id.clone(), p.face.clone()?))).collect();
            let groups: Vec<PersonId> = chats.iter().filter(|c| c.group).map(|c| c.id.clone()).collect();
            tell.send(Back::World { key: key.clone(), chats, people });
            let all = groups.into_iter().filter_map(|g| store.recent_senders(&g, 3).ok().map(|who| (g, who))).collect();
            tell.send(Back::Senders { key: key.clone(), all });
            // A few at a time, so they are there sooner.
            let (next, faces, key) = (&AtomicUsize::new(0), &faces, &key);
            std::thread::scope(|s| {
                for _ in 0..std::thread::available_parallelism().map_or(1, |n| n.get() / 2).clamp(1, 4) {
                    let tell = tell.clone();
                    s.spawn(move || {
                        while let Some((id, file)) = faces.get(next.fetch_add(1, Relaxed)) {
                            if !read_face(&tell, key, id.clone(), file) {
                                return;
                            }
                        }
                    });
                }
            });
        });
    }

    fn count_unread(&self, n: usize) {
        let a = &self.office.all[n];
        let (Some(store), key) = (a.store.clone(), a.info.key.clone()) else { return };
        self.office.back.run(move || Back::Unread { key, count: store.unread_total().unwrap_or(0) });
    }

    pub(super) fn load_messages(&mut self, k: usize, older: bool) {
        let Some(a) = self.office.acc() else { return };
        let (Some(store), key) = (a.store.clone(), a.info.key.clone()) else { return };
        let chat = self.chats[k].row.id.clone();
        let before = if older { self.chats[k].messages.first().map(|m| (m.time, m.id.clone())) } else { None };
        self.office.back.run(move || match store.messages(&chat, before, if chat == STATUS { 600 } else { PAGE }) {
            Ok(list) => Back::Messages { pins: if older { Vec::new() } else { store.pins(&chat, super::talk::now()).unwrap_or_default() }, key, chat, list, older },
            Err(e) => Back::Problem(format!("The messages can't be read: {e}")),
        });
    }

    /// A chat was opened: its messages, and whether that person is here.
    pub(super) fn visit(&mut self, k: usize) {
        if self.chats[k].have == Have::Nothing {
            self.chats[k].have = Have::Soon;
            self.load_messages(k, false);
        }
        let id = self.chats[k].row.id.clone();
        self.ask(Ask::Watch(id));
        self.seen(k);
    }

    /// Everything in this chat was seen.
    pub(super) fn seen(&mut self, k: usize) {
        // Nobody reads what is behind the notch.
        if self.hushed() || (!self.made_up && !self.office.front) {
            return;
        }
        let id = self.chats[k].row.id.clone();
        if std::mem::take(&mut self.chats[k].row.marked) {
            self.ask(Ask::Mark { chat: id.clone(), on: false });
        }
        if self.chats[k].row.unread > 0 {
            self.chats[k].row.unread = 0;
            self.told_enough(&id);
            self.ask(Ask::Read(id));
        }
    }

    /// The first message is near: get older ones.
    pub(super) fn want_older(&mut self, k: usize, now: f64) {
        let c = &mut self.chats[k];
        if c.have != Have::Newest {
            return;
        }
        match c.older {
            Older::Maybe => {}
            Older::Silent(t) if now - t > 60.0 => {}
            _ => return,
        }
        c.older = Older::Reading;
        self.load_messages(k, true);
    }

    fn got_messages(&mut self, k: usize, list: Vec<Message>, older: bool, now: f64) {
        if !older {
            // Some may have come while these were being read.
            let c = &mut self.chats[k];
            let came: Vec<Message> = std::mem::take(&mut c.messages).into_iter().map(|l| l.m).collect();
            c.messages = list.into_iter().map(Line::new).collect();
            for m in came {
                c.put(m);
            }
            c.version = c.version.wrapping_add(1);
            c.have = Have::Newest;
            self.fresh.retain(|f| f.who != k);
            self.counted[k].0 = super::UNKNOWN;
            self.refresh(k);
            return;
        }
        let have: std::collections::HashSet<&str> = self.chats[k].messages.iter().map(|m| m.id.as_str()).collect();
        let mut new: Vec<Line> = list.into_iter().filter(|m| !have.contains(m.id.as_str())).map(Line::new).collect();
        let count = new.len();
        if count == 0 {
            let c = &mut self.chats[k];
            c.older = if c.row.complete {
                Older::None
            } else if self.asked_phone.remove(&k) {
                Older::Silent(now)
            } else {
                self.asked_phone.insert(k);
                let id = c.row.id.clone();
                c.older = Older::Asked;
                self.ask(Ask::Older(id));
                return;
            };
            return;
        }
        self.asked_phone.remove(&k);
        let c = &mut self.chats[k];
        new.append(&mut c.messages);
        c.messages = new;
        c.version = c.version.wrapping_add(1);
        c.older = Older::Maybe;
        self.moved_by(k, count);
        self.refresh(k);
    }

    /// Everything that knows a message by its place, after `count` older ones
    /// came before them.
    fn moved_by(&mut self, k: usize, count: usize) {
        for f in self.fresh.iter_mut().filter(|f| f.who == k) {
            f.i += count;
        }
        self.lifted_by(k, 0, count);
        self.counted[k].0 = super::UNKNOWN;
    }

    /// The photo that is lifted out stays the same one when `count` messages
    /// come in at this place.
    pub(super) fn lifted_by(&mut self, k: usize, at: usize, count: usize) {
        for p in [&mut self.photo, &mut self.away].into_iter().flatten() {
            if p.0 == k && p.1 >= at {
                p.1 += count;
            }
        }
        self.thumbs.retain(|p, _| p.0 != k);
    }

    pub(super) fn refresh(&mut self, k: usize) {
        if !self.made_up {
            let me = self.me();
            self.chats[k].refresh(&self.people, &self.images, &me);
            self.group[k] = self.chats[k].group();
        }
    }

    pub fn chat_of(&self, id: &str) -> Option<usize> {
        self.chats.iter().position(|c| c.row.id == id && !c.gone)
    }

    /// The chat with this person or group, made if there is none yet.
    pub fn chat_or_new(&mut self, id: &str) -> usize {
        if let Some(k) = self.chat_of(id) {
            return k;
        }
        let timer = if is_chat(id) && !id.ends_with("@g.us") { self.new_timer } else { 0 };
        let row = ChatRow { id: id.into(), group: id.ends_with("@g.us"), timer, ..Default::default() };
        self.add_chat(row)
    }

    fn add_chat(&mut self, row: ChatRow) -> usize {
        let me = self.me();
        let own = row.id == me;
        let mut c = Chat::new(row, &self.people, &self.images, &me);
        if own {
            c.own = true;
            c.refresh(&self.people, &self.images, &me);
        }
        self.group.push(c.group());
        self.chats.push(c);
        self.grow();
        self.hide_some();
        self.dirty = true;
        self.chats.len() - 1
    }

    fn got_world(&mut self, shell: &mut Shell, chats: Vec<ChatRow>, people: Vec<Person>) {
        self.people = people.into_iter().map(|p| (p.id.clone(), p)).collect();
        let (first, me) = (self.chats.is_empty(), self.me());
        let ids: std::collections::HashSet<&str> = chats.iter().map(|c| c.id.as_str()).collect();
        for c in &mut self.chats {
            c.gone = c.row.id != STATUS && !ids.contains(c.row.id.as_str()) && !c.messages.is_empty() && c.row.last > 0;
        }
        let known: HashMap<String, usize> = self.chats.iter().enumerate().map(|(k, c)| (c.row.id.clone(), k)).collect();
        for row in chats {
            match known.get(&row.id) {
                Some(&k) => {
                    let c = &mut self.chats[k];
                    let (draft, unread) = (c.row.draft.clone(), row.unread);
                    c.row = ChatRow { draft, ..row };
                    c.gone = false;
                    // Older ones may have come with the history.
                    if c.have == Have::Newest && c.older != Older::Asked {
                        c.older = Older::Maybe;
                    }
                    if c.have == Have::Newest && c.messages.is_empty() {
                        c.have = Have::Nothing;
                    }
                    c.row.unread = unread;
                }
                None => {
                    let c = Chat::new(row, &self.people, &self.images, &me);
                    self.group.push(c.group());
                    self.chats.push(c);
                }
            }
        }
        self.grow();
        for k in 0..self.chats.len() {
            self.chats[k].own = self.chats[k].row.id == me;
            self.refresh(k);
        }
        // Who said something last is in front. Not while something is open,
        // then everybody would move for no reason.
        if self.shown.open.is_empty() {
            let mut by: Vec<usize> = (0..self.chats.len()).collect();
            by.sort_by_key(|k| {
                let c = &self.chats[*k];
                (c.gone, c.row.archived, !c.row.pinned, std::cmp::Reverse(c.row.last))
            });
            self.said_count = by.len();
            for (slot, k) in by.into_iter().enumerate() {
                self.flow.slot[k] = slot;
                self.said[k] = self.said_count - slot;
            }
        } else {
            for k in (0..self.chats.len()).filter(|k| self.chats[*k].gone) {
                self.flow.to_the_end(k);
            }
        }
        for k in self.shown.open.clone() {
            if self.chats[k].gone {
                // It goes on under the other id.
                self.close(k);
            } else if self.chats[k].have == Have::Nothing {
                self.visit(k);
            }
        }
        if (first || !self.office.shown) && !self.chats.is_empty() {
            self.flow_out(shell);
        }
        self.flow.drain = None;
        self.hide_some();
        self.dirty = true;
        self.login_if_needed(shell);
        if first {
            self.status_load();
        }
    }

    // ----- every frame -----

    /// Everything that came since the last frame.
    pub(super) fn hear(&mut self, ctx: &mut Context, shell: &mut Shell) {
        for i in self.trash.drain(..) {
            ctx.remove_image(i);
        }
        if let Some((key, since)) = self.office.going.clone() {
            if ctx.time - since > 0.36 || ctx.theme.reduce_motion {
                self.office.going = None;
                self.arrive(shell, &key);
            }
            ctx.request_repaint();
        }
        if self.made_up {
            return;
        }
        let backs = self.office.back.done();
        // What is read from the disk may have these in it: they go first.
        if backs.iter().any(|b| matches!(b, Back::World { .. } | Back::Messages { .. } | Back::Unread { .. })) {
            self.take_held(ctx, shell, None);
        }
        let (faces, backs): (Vec<_>, Vec<_>) = backs.into_iter().partition(|b| matches!(b, Back::Face { .. }));
        self.office.faces.extend(faces);
        for back in backs {
            let here = self.office.key();
            match back {
                Back::World { key, chats, people } if key == here => self.got_world(shell, chats, people),
                Back::Senders { key, all } if key == here => {
                    for (chat, who) in all {
                        if let Some(k) = self.chat_of(&chat) {
                            self.chats[k].senders = who;
                            self.refresh(k);
                        }
                    }
                }
                Back::Messages { key, chat, list, older, pins } if key == here => {
                    if let Some(k) = self.chat_of(&chat) {
                        if !older {
                            (self.chats[k].pins, self.chats[k].pin_at) = (pins, 0);
                        }
                        self.got_messages(k, list, older, ctx.time);
                    }
                }
                Back::Unread { key, count } => {
                    if let Some(a) = self.office.all.iter_mut().find(|a| a.info.key == key) {
                        a.info.unread = count;
                    }
                }
                Back::Stickers { key, list } if key == here => self.emoji.all = list,
                Back::Calls { key, list } if key == here => self.sheets.calls = list,
                Back::Rooms { key, list } if key == here => self.sheets.rooms = Some(list),
                Back::Large { key, chat, list } if key == here => self.sheets.large = Some((chat, list)),
                Back::Hits { key, what, mut list } if key == here => {
                    list.retain(|m| self.chat_of(&m.chat).is_none_or(|k| !self.secret(k)));
                    self.list.came(what, list);
                    self.dirty = true;
                }
                Back::Problem(why) => shell.say(why),
                _ => {}
            }
            ctx.request_repaint();
        }
        // One face is drawn into many places: only a few in every frame.
        let start = Instant::now();
        while start.elapsed() < AT_ONCE && let Some(Back::Face { key, id, size, rgba, small }) = self.office.faces.pop_front() {
            ctx.request_repaint();
            if key != self.office.key() {
                continue;
            }
            let image = ctx.add_image_with(size.0, size.1, rgba, small);
            if let Some(old) = self.images.insert(id.clone(), image) {
                ctx.remove_image(old);
            }
            self.refresh_all(&id);
        }
        self.listen(shell);
        self.office.pending = Pending::default();
        let held = std::mem::take(&mut self.office.held);
        self.office.due.extend(held.events);
        // Another account is coming: what belongs to this one is not for it.
        let most = self.office.going.is_none().then_some(AT_ONCE);
        self.take_held(ctx, shell, most);

        // Whether you are here yourself.
        let front = !shell.testing && win::in_front(shell.window);
        if front != self.office.front {
            self.office.front = front;
            for a in &self.office.all {
                if let Some(l) = &a.link {
                    l.ask(Ask::Here(front));
                }
            }
            for k in self.shown.open.clone() {
                self.seen(k);
            }
        }
        let now = ctx.time;
        let silent: Vec<usize> = self.office.typing_since.iter().filter(|t| now - *t.1 > TYPES_FOR).map(|t| *t.0).collect();
        for k in silent {
            self.office.typing_since.remove(&k);
            self.chats[k].typing.clear();
        }
        if let Some((k, since)) = self.office.writing {
            if now - since > 4.0 {
                self.wrote(k, false, now);
            } else {
                ctx.request_repaint_after(Duration::from_secs_f64((4.05 - (now - since)).max(0.01)));
            }
        }
    }

    /// What came goes into the chats, in its order. After a long time behind
    /// the notch that can be a lot: then the rest waits for the next frame, so
    /// that the window keeps moving.
    fn take_held(&mut self, ctx: &mut Context, shell: &mut Shell, most: Option<Duration>) {
        let start = Instant::now();
        while let Some((key, news)) = self.office.due.pop_front() {
            if let Some(n) = self.office.all.iter().position(|a| a.info.key == key) {
                self.heard(ctx, shell, n, news);
            }
            ctx.request_repaint();
            if most.is_some_and(|m| start.elapsed() > m) {
                break;
            }
        }
    }

    fn refresh_all(&mut self, id: &str) {
        for k in 0..self.chats.len() {
            let c = &self.chats[k];
            if c.row.id == id || (c.group() && (c.messages.iter().any(|m| m.sender == id) || c.senders.iter().chain(&c.members).any(|w| w == id))) {
                self.refresh(k);
            }
        }
    }

    fn heard(&mut self, ctx: &mut Context, shell: &mut Shell, n: usize, news: News) {
        let here = n == self.office.now && self.office.going.is_none();
        match news {
            News::Login(l) => {
                let online = l == Login::Online;
                if here {
                    use super::sounds::Cue;
                    match (&self.office.all[n].info.login, &l) {
                        (Login::Online, Login::Offline) => self.teller.sounds.play(Cue::ConnectionLost),
                        (Login::Offline, Login::Online) => self.teller.sounds.play(Cue::Reconnected),
                        _ => {}
                    }
                }
                if self.renew.auto() && matches!(&l, Login::Failed(why) if why == crate::link::OUTDATED) {
                    self.renew.look();
                }
                self.office.all[n].info.login = l;
                if online && let Some(link) = &self.office.all[n].link {
                    link.ask(Ask::Here(self.office.front));
                    for k in self.shown.open.iter().filter(|_| here) {
                        link.ask(Ask::Watch(self.chats[*k].row.id.clone()));
                    }
                }
                if here {
                    self.login_if_needed(shell);
                }
            }
            News::Me { id, name, phone } => {
                let a = &mut self.office.all[n];
                shell.settings.set(&format!("phone {}", a.info.key), &phone);
                if !name.is_empty() {
                    shell.settings.set(&format!("name {}", a.info.key), &name);
                    a.info.name = name;
                }
                (a.me, a.info.phone) = (id, phone);
            }
            News::Everything if here => self.load_world(),
            News::Message(m) if here => self.came(ctx, m),
            News::Status { chat, ids, status } if here => {
                // A file that did not make it is not on its way any more.
                if status == Status::Failed {
                    ids.iter().for_each(|id| _ = self.media.part.remove(id));
                }
                if let Some(k) = self.chat_of(&chat) {
                    self.set_status(k, &ids, status);
                }
            }
            News::Typing { chat, who, on } if here => {
                if let Some(k) = self.chat_of(&chat) {
                    self.types(ctx, k, &who, on);
                }
            }
            News::Here { who, now, last } if here => {
                if let Some(k) = self.chat_of(&who) {
                    self.chats[k].here = now;
                    self.chats[k].last_seen = last.or(self.chats[k].last_seen);
                }
            }
            News::Read { chat } if here => {
                if let Some(k) = self.chat_of(&chat) {
                    self.chats[k].row.unread = 0;
                    self.chats[k].row.marked = false;
                    self.told_enough(&chat);
                }
            }
            News::Reactions { chat, id, reactions } if here => self.reactions_came(ctx, &chat, &id, reactions),
            News::Part { id, part, .. } if here => {
                if part < 1.0 {
                    self.media.part.insert(id, part);
                } else {
                    self.media.part.remove(&id);
                }
            }
            News::File { chat, id, file } if here => self.file_came(ctx, shell, &chat, &id, file),
            News::Gone { chat, id } if here => {
                if let Some(k) = self.chat_of(&chat)
                    && let Some(i) = self.chats[k].find(&id)
                {
                    self.take_out(k, i);
                }
            }
            News::Members { chat, who } if here => {
                if let Some(k) = self.chat_of(&chat) {
                    self.chats[k].row.members = who.len() as u32;
                    self.chats[k].members = who;
                    self.refresh(k);
                }
            }
            News::Pins { chat, list } if here => {
                if let Some(k) = self.chat_of(&chat) {
                    self.pins_came(k, list);
                }
            }
            News::Cleared { chat, upto, starred, whole } if here => {
                if upto == 0 {
                    // Nothing was: it all comes back from the disk.
                    if let Some(c) = self.chats.iter_mut().find(|c| c.row.id == chat) {
                        c.have = Have::Nothing;
                    }
                    self.load_world();
                } else if let Some(k) = self.chat_of(&chat) {
                    self.cleared(k, upto, starred, whole);
                }
            }
            News::Ringing { who, by, id, video, on } => self.rings(shell, n, who, by, id, video, on),
            News::OnCall { turn, what } => self.call_news(ctx, shell, turn, what),
            News::CallAddress(made) => self.call_address(ctx, shell, made),
            News::Blocked { who, on } if here => {
                if on {
                    self.blocked.insert(who);
                } else {
                    self.blocked.remove(&who);
                }
            }
            News::Older { chat, end } if here => {
                if let Some(k) = self.chat_of(&chat) {
                    self.chats[k].row.complete |= end;
                    self.chats[k].older = Older::Reading;
                    self.load_messages(k, true);
                }
            }
            News::Person(p) if here => {
                let id = p.id.clone();
                if let Some(file) = p.face.clone() {
                    let (key, id) = (self.office.key(), id.clone());
                    self.office.back.run_with(move |tell| {
                        read_face(tell, &key, id, &file);
                    });
                }
                self.people.insert(id.clone(), p);
                self.refresh_all(&id);
            }
            News::Chat(row) if here => match self.chat_of(&row.id) {
                Some(k) => {
                    let c = &mut self.chats[k];
                    c.row = ChatRow { draft: c.row.draft.clone(), unread: c.row.unread, last: c.row.last.max(row.last), ..row };
                    self.refresh(k);
                    self.hide_some();
                }
                None => {
                    self.add_chat(row);
                }
            },
            News::Votes { chat, id, votes } if here => {
                if let Some(k) = self.chat_of(&chat)
                    && let Some(i) = self.chats[k].find(&id)
                {
                    self.chats[k].messages[i].m.votes = votes;
                    ctx.request_repaint();
                }
            }
            News::Heard { chat, ids } if here => {
                if let Some(k) = self.chat_of(&chat) {
                    for id in ids {
                        if let Some(i) = self.chats[k].find(&id) {
                            self.chats[k].messages[i].m.heard = true;
                        }
                    }
                }
            }
            News::NotLater { chat, text, why } if here => {
                if let Some(k) = self.chat_of(&chat)
                    && self.chats[k].row.draft.is_empty()
                {
                    self.chats[k].row.draft = text;
                    self.save_draft(k);
                }
                shell.say(why);
            }
            News::Group(g) if here => {
                if let Some(k) = self.chat_of(&g.chat) {
                    // Also when WhatsApp did not take a new name: then it is the
                    // old one again.
                    if !g.name.is_empty() {
                        self.chats[k].row.name = g.name.clone();
                    }
                    self.chats[k].row.members = g.members.len() as u32;
                    self.chats[k].members = g.members.iter().map(|m| m.who.clone()).collect();
                    self.refresh(k);
                }
                self.sheets.groups.insert(g.chat.clone(), g);
            }
            News::Made(chat) if here => {
                let k = self.chat_or_new(&chat);
                self.open(ctx, shell, k);
                self.write = Some(k);
            }
            News::About { who, about, user } if here => _ = self.sheets.abouts.insert(who, (about, user)),
            News::Code { who, code } if here => _ = self.sheets.codes.insert(who, code),
            News::Channels(all) if here => self.sheets.channels = Some(all),
            News::Channel(found) if here => self.sheets.found = Some(found),
            News::Viewers { who, .. } if here => self.look.seen = who,
            News::Readers { id, who, .. } if here => self.readers_came(id, who),
            News::Packs(all) if here => self.packs_came(ctx, all),
            News::PackCame(done) if here => self.pack_came(ctx, shell, done),
            News::Hushed(all) if here => self.sheets.hushed = all.into_iter().collect(),
            News::Call(c) if here => self.call_came(c),
            News::Privacy(all) if here => self.sheets.privacy = all,
            News::Peeked { url, found } if here => self.peeked(&url, found),
            News::Lookup { phone, found } if here => {
                if self.looked_up == phone {
                    self.lookup = found;
                }
            }
            News::Problem(why) => shell.say(why),
            // Another account: only its number of new messages is shown.
            News::Everything | News::Message(_) | News::Read { .. } => self.count_unread(n),
            _ => {}
        }
    }

    pub(super) fn types(&mut self, ctx: &Context, k: usize, who: &str, on: bool) {
        let c = &mut self.chats[k];
        c.typing.retain(|w| w != who);
        if on {
            c.typing.push(who.into());
            self.office.typing_since.insert(k, ctx.time);
        }
    }

    /// You typed something, or stopped.
    pub(super) fn wrote(&mut self, k: usize, on: bool, now: f64) {
        let was = self.office.writing;
        self.office.writing = on.then_some((k, now));
        if let Some((o, _)) = was
            && (!on || o != k)
        {
            let id = self.chats[o].row.id.clone();
            self.ask(Ask::Typing { chat: id, on: false });
        }
        if on && was.is_none_or(|w| w.0 != k) {
            let id = self.chats[k].row.id.clone();
            self.ask(Ask::Typing { chat: id, on: true });
        }
        if !on {
            self.save_draft(k);
        }
    }

    pub(super) fn save_draft(&self, k: usize) {
        // A message that is being changed is not a draft.
        if self.quotes[k].on && self.quotes[k].edit {
            return;
        }
        if let Some(s) = self.office.acc().and_then(|a| a.store.as_ref()) {
            s.draft_later(&self.chats[k].row.id, &self.chats[k].row.draft);
        }
    }

    fn save_drafts(&self) {
        // Before the account changes: what was typed in the last seconds.
        if let Some((k, _)) = self.office.writing {
            self.save_draft(k);
        }
    }

    /// Who can be picked for a new chat or to forward something to.
    pub(super) fn pickable(&self) -> Vec<super::pick::Row> {
        let color = |id: &str| self.color(id);
        let mut out = Vec::new();
        let mut order: Vec<usize> = (0..self.chats.len()).filter(|k| !self.chats[*k].gone && !self.chats[*k].row.locked && is_chat(&self.chats[*k].row.id)).collect();
        order.sort_by_key(|k| std::cmp::Reverse(self.chats[*k].row.last));
        for k in order {
            let c = &self.chats[k];
            let about = if c.group() {
                match c.row.members {
                    0 => "Group".into(),
                    n => format!("Group, {n} people"),
                }
            } else {
                self.people.get(c.id()).filter(|p| !p.phone.is_empty()).map_or(String::new(), |p| format!("+{}", p.phone))
            };
            out.push(super::pick::Row {
                id: c.row.id.clone(),
                name: c.name.clone(),
                about,
                color: color(c.id()),
                face: if c.group() { c.photo } else { c.faces.first().and_then(|f| f.image) },
                known: true,
            });
        }
        // The others only with a name from the address book: people from
        // groups are not your contacts.
        let mut rest: Vec<&Person> = self.people.values().filter(|p| !p.name.is_empty() && is_chat(&p.id) && self.chat_of(&p.id).is_none()).collect();
        rest.sort_by_key(|p| p.name.to_lowercase());
        for p in rest {
            let about = if p.phone.is_empty() { String::new() } else { format!("+{}", p.phone) };
            out.push(super::pick::Row { id: p.id.clone(), name: p.title(), about, color: color(&p.id), face: self.images.get(&p.id).copied(), known: false });
        }
        out
    }

    /// What the connections said. Also runs while the window is hidden, then
    /// only Windows is told, and the rest waits.
    pub(super) fn listen(&mut self, shell: &mut Shell) {
        for (key, news) in self.office.news.done() {
            if let Some(n) = self.office.all.iter().position(|a| a.info.key == key) {
                match &news {
                    News::Message(m) => self.tell(shell, n, m),
                    // A reaction alert has no rendering work. Deliver it on wake,
                    // before the alert expires, and never replay it on restore.
                    News::Reacted { chat, who, emoji, to, time } => {
                        self.tell_reaction(shell, n, chat, who, emoji, to, *time);
                        continue;
                    }
                    News::Ringing { who, video, on, .. } => self.tell_call(shell, n, who, *video, *on),
                    _ => {}
                }
            }
            self.office.hold(key, news);
        }
        self.tell_done(shell);
    }

    /// How many messages wait that the window does not know yet.
    pub(super) fn held_new(&self) -> u32 {
        self.office.pending.total
    }

    /// An answer written in a message of Windows.
    pub(super) fn answer_from_outside(&mut self, key: &str, chat: &str, text: &str) {
        let Some(a) = self.office.all.iter().find(|a| a.info.key == key) else { return };
        let Some(link) = &a.link else { return };
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let message = Message { id: link::new_id(), chat: chat.into(), sender: a.me.clone(), own: true, time: super::talk::now(), text: text.into(), ..Default::default() };
        link.ask(Ask::Read(chat.into()));
        link.ask(Ask::Send { message: message.clone(), answers: None });
        self.teller.sounds.play(super::sounds::Cue::Send);
        self.office.hold(key.into(), News::Message(message));
        self.office.hold(key.into(), News::Read { chat: chat.into() });
    }

    pub(super) fn ask_of(&self, n: usize, what: Ask) {
        if let Some(l) = self.office.all.get(n).and_then(|a| a.link.as_ref()) {
            l.ask(what);
        }
    }

    /// The stickers for the panel of emoji.
    pub(super) fn look_up_stickers(&self) {
        let Some(a) = self.office.acc() else { return };
        let (Some(store), key) = (a.store.clone(), a.info.key.clone()) else { return };
        self.office.back.run(move || Back::Stickers { key, list: store.stickers(80).unwrap_or_default() });
    }

    pub(super) fn look_up_calls(&self) {
        let Some(a) = self.office.acc() else { return };
        let (Some(store), key) = (a.store.clone(), a.info.key.clone()) else { return };
        self.office.back.run(move || Back::Calls { key, list: store.calls(120).unwrap_or_default() });
    }

    /// What takes room on this PC: all chats, or the largest files of one.
    pub(super) fn look_up_rooms(&self, chat: Option<PersonId>) {
        let Some(a) = self.office.acc() else { return };
        let (Some(store), key) = (a.store.clone(), a.info.key.clone()) else { return };
        self.office.back.run(move || match chat {
            None => Back::Rooms { key, list: store.rooms().unwrap_or_default() },
            Some(chat) => Back::Large { list: store.largest(&chat, super::sheets::MOST).unwrap_or_default(), key, chat },
        });
    }

    /// Reads messages for the panel at the side, beside the window.
    pub(super) fn look_up(&self, what: super::list::What) {
        use super::list::What;
        let Some(a) = self.office.acc() else { return };
        let (Some(store), key) = (a.store.clone(), a.info.key.clone()) else { return };
        self.office.back.run(move || {
            let list = match &what {
                What::Text(t) => store.search(t, None, 80),
                What::Starred => store.starred(200),
                What::Files(chat) => store.files(chat, 200),
                What::Links(chat) => store.links(chat, 200),
                What::StarredIn(chat) => store.starred_in(chat, 200),
                What::In(chat, t) => store.search(t, Some(chat), 80),
            };
            match list {
                Ok(list) => Back::Hits { key, what, list },
                Err(e) => Back::Problem(format!("The messages can't be read: {e}")),
            }
        });
    }

    /// The window closes.
    pub(super) fn leave(&mut self) {
        // Microphone and camera go off at once.
        self.line.now = None;
        self.delete_now();
        self.save_drafts();
        for l in self.office.all.iter().filter_map(|a| a.link.as_ref()) {
            l.ask(Ask::Stop);
        }
        self.renew.quits();
    }
}

/// Reads a picture of somebody. Returns whether the window still listens.
fn read_face(tell: &glass_kit::jobs::Tell<Back>, key: &str, id: PersonId, file: &std::path::Path) -> bool {
    let Ok(data) = std::fs::read(file) else { return true };
    let Ok(i) = image::load_from_memory(&data) else { return true };
    let i = i.thumbnail_exact(192, 192).to_rgba8();
    tell.send(Back::Face { key: key.into(), id, size: (i.width(), i.height()), small: glass_kit::rust_glass::halves(i.width(), i.height(), &i), rgba: i.into_raw() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_is_bounded_per_transfer_and_retries_keep_their_place() {
        let mut inbox = Inbox::default();
        let part = |chat: &str, part| News::Part { chat: chat.into(), id: "file".into(), part };
        for i in 0..10_000 {
            inbox.push("a".into(), part("chat", i as f32 / 10_000.0));
        }
        inbox.push("b".into(), part("chat", 0.4));
        inbox.push("a".into(), part("other", 0.2));
        assert_eq!(inbox.events.len(), 3);
        assert!(matches!(inbox.events[0].1, News::Part { part, .. } if part > 0.99));
        inbox.push("a".into(), News::Status { chat: "chat".into(), ids: vec!["file".into()], status: Status::Failed });
        inbox.push("a".into(), part("chat", 0.0));
        inbox.push("a".into(), News::File { chat: "chat".into(), id: "file".into(), file: Err("offline".into()) });
        inbox.push("a".into(), part("chat", 0.1));
        assert_eq!(inbox.events.len(), 7);
        assert!(matches!(inbox.events[4].1, News::Part { part: 0.0, .. }));
        assert!(matches!(inbox.events[6].1, News::Part { part: 0.1, .. }));
    }

    #[test]
    fn hidden_reads_only_clear_the_matching_chat_and_account() {
        let mut pending = Pending::default();
        let incoming = News::Message(Message { chat: "chat".into(), ..Default::default() });
        for _ in 0..1000 { pending.record("a", &incoming); }
        pending.record("b", &incoming);
        pending.record("a", &News::Message(Message { chat: "other".into(), ..Default::default() }));
        pending.record("a", &News::Message(Message { chat: "other".into(), own: true, ..Default::default() }));
        pending.record("a", &News::Message(Message { chat: STATUS.into(), ..Default::default() }));
        assert_eq!(pending.total, 1002);
        for _ in 0..2 { pending.record("a", &News::Read { chat: "chat".into() }); }
        assert_eq!(pending.total, 2);
        pending.record("b", &News::Read { chat: "chat".into() });
        assert_eq!(pending.total, 1);
    }
}
