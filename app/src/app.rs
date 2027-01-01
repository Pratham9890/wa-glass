//! WA Glass, the "Pools" design: every chat is a drop of glass. Opened, it
//! spreads into a pool with the conversation inside, up to three side by side.
//!
//! This file holds what is open and what clicks do, `src/app/` how it moves
//! and looks. `src/app/world.rs` brings in the real chats. With `--made-up`,
//! and in the tests, the people are made up and nothing is connected.

use std::collections::{HashMap, HashSet};

use glass_kit::prelude::*;

mod about;
pub mod accounts;
pub mod call;
mod board;
mod calls;
mod change;
mod chat;
mod chosen;
mod clips;
mod emoji;
mod find;
mod flow;
mod form;
mod gear;
mod life;
mod list;
mod lock;
pub mod login;
mod make;
pub mod media;
mod mention;
mod options;
pub mod paint;
pub mod panel;
pub mod hand;
mod hold;
pub mod parcel;
pub mod people;
mod photo;
pub mod pick;
mod piece;
mod pins;
pub mod pond;
pub mod react;
pub mod renew;
mod ring;
pub mod round;
pub mod sheets;
mod side;
pub mod sure;
pub mod talk;
mod tell;
mod sounds;
mod theme;
mod trade;
mod updates;
mod viewer;
mod voice;
mod water;
mod world;
mod you;

use flow::{Blob, Flow, Shown};
use find::Find;
use life::{Fresh, Plan};
use talk::Chat;

use crate::model::*;

/// Photos in chats: the chat, and the number of the message in it.
type Place = (usize, usize);

pub struct Pools {
    /// Places in this list never change, new chats come at the end.
    pub chats: Vec<Chat>,
    pub people: HashMap<PersonId, Person>,
    /// Pictures of people.
    images: HashMap<PersonId, ImageId>,
    /// Pictures in made-up messages, by the id of the message.
    pub pictures: HashMap<String, ImageId>,
    pub made_up: bool,
    pub office: world::Office,
    pub login: login::LoginPage,
    accounts_page: accounts::AccountsPage,
    pub pick: pick::PickPage,
    pick_rows: Vec<pick::Row>,
    /// The message that is being forwarded, while somebody is picked.
    pass: Vec<Message>,
    /// The messages that are ticked.
    pub choice: chosen::Choice,
    pub lookup: Lookup,
    looked_up: String,
    /// Chats whose older messages were asked for on the phone.
    asked_phone: HashSet<usize>,
    pub emoji: emoji::Emoji,
    /// The message with an open menu.
    menu: Option<chat::Menu>,
    /// How much a drop has the color of something new.
    lit: Vec<f32>,
    /// How much of a face can be seen: it fades below a chat it passes.
    veil: Vec<f32>,
    /// The number on a drop, which stays while it goes away.
    count: Vec<u32>,
    /// The messages of a chat fade while its lines are broken anew.
    turn: Vec<Spring>,
    /// How much the bars at the bottom are there.
    pub bars: Spring,
    /// How large messages are written.
    pub size: f32,
    rows: Vec<chat::Measured>,
    /// How many more lines the writing field has than one.
    tall: Vec<Spring>,
    /// The state your last message had before, and how far the new one is in.
    word: Vec<(Status, Spring)>,

    pub shown: Shown,
    pub flow: Flow,
    group: Vec<bool>,
    /// How wide the text of a chat was, also while it closes.
    kept: Vec<f32>,
    scenes: Vec<ImageId>,
    /// The sheet as it was when everything was arranged.
    body: Rect,
    dirty: bool,

    /// The photo that is lifted out of its chat.
    pub photo: Option<Place>,
    /// Its place in the chat stays empty until it is back.
    away: Option<Place>,
    /// From one lifted photo to the next.
    slide: Option<photo::Slide>,
    pub big: bool,
    sheet: Blob,
    thumbs: HashMap<Place, Rect>,

    drag: Option<Drag>,
    /// Escape was pressed, and nobody writes.
    leaves: bool,
    /// How far the mouse is over each drop, from 0 to 1.
    near: Vec<f32>,
    /// How far each chat is scrolled up, and a spring that follows it.
    scroll: Vec<(f32, Spring)>,
    /// New messages come up from below.
    rise: Vec<Spring>,
    /// The chat whose text field gets the keyboard next.
    write: Option<usize>,
    /// The chat that is being typed in.
    typing: Option<usize>,

    pub react: react::React,
    /// A message in each chat that is higher or lower than before, and how
    /// far the ones above it still are from their new place.
    changed: Vec<Option<usize>>,
    gaps: Vec<Gap>,
    /// The message that got a star just now, and how many got one so far.
    /// Its frame is filled in by the next one.
    starred: (String, u32, u64),

    /// Messages on their way to their place.
    fresh: Vec<Fresh>,
    /// How many messages each chat had when it was drawn last, and how high
    /// they were together.
    counted: Vec<(usize, f32)>,
    /// Where the text in the writing field starts.
    field_at: Vec<Vec2>,
    /// The three dots of somebody typing, from 0 to 1.
    dots: Vec<Spring>,
    /// How much larger a drop is just now, 1 for normal.
    swell: Vec<f32>,
    /// Swings when something new came.
    bump: Vec<Spring>,
    /// Who should come forward, and since when.
    forward: Vec<(usize, f64)>,
    /// When everybody wrote last, as a running number.
    said: Vec<usize>,
    said_count: usize,
    quotes: Vec<Quote>,
    pub find: Find,

    pub media: media::Media,
    clips: clips::Clips,
    make: make::Make,
    pub voice: voice::Voice,
    /// The small pictures of places and pages, and their shapes.
    small: HashMap<String, (ImageId, f32)>,
    pub parcel: parcel::Parcel,
    pub hand: hand::Hand,
    round: round::Round,
    pub teller: tell::Teller,
    pub renew: renew::Renew,
    /// Deleted here, but it can still be undone.
    deleted: Option<change::Deleted>,
    /// The same for whole chats.
    wiped: Option<change::Wiped>,
    mention: mention::Picker,
    /// The menu of a right click on a drop.
    options: Option<(usize, Response)>,
    /// That menu shows how long messages stay.
    timers: bool,
    /// It shows how long to mute the chat.
    mutes: bool,
    /// Messages in a panel: found, starred, or the files of a chat.
    pub list: list::List,
    ring: ring::Ring,
    pub sheets: sheets::Sheets,
    pub look: viewer::Look,
    pub lock: lock::Lock,
    /// The settings.
    pub pond: pond::Pond,
    /// Opened or locked after everything else was drawn.
    pond_later: Option<pond::Place>,
    lock_later: bool,
    /// Waits for a moment, so it can be undone.
    held: Option<about::Held>,
    /// Opened after everything else was drawn.
    page_later: Option<sheets::Page>,
    /// How long messages stay in new chats, in seconds.
    new_timer: u32,
    keep_archived: bool,
    /// Enter sends, with Shift it starts a new line. Otherwise the other way.
    enter_sends: bool,
    /// What was confirmed by holding a button can still be undone for a moment.
    pub undoes: bool,
    /// Color and picture of chats that have none of their own.
    pub usual: (u8, String),
    pub side: side::Side,
    blocked: HashSet<PersonId>,
    /// Pictures of an account that is not shown any more.
    trash: Vec<ImageId>,
    pub line: call::OnCall,
    /// The buttons at whom the mouse is at on the page with the calls: how far
    /// they are out, and whether they are at the left.
    calls_at: HashMap<usize, (Spring, bool)>,
    calls_now: Option<usize>,
    /// The page with what people posted.
    pub board: board::Board,
    pub walls: theme::Walls,

    /// The made-up people write by themselves and answer.
    pub alive: bool,
    plans: Vec<Plan>,
    news: usize,
    count_new: usize,
    next_news: f64,

    slow: bool,
    /// Shows everything by itself: seconds since the start, and the next step.
    pub show: Option<(f32, usize)>,
}

/// The message that is being answered, above the writing field.
#[derive(Clone, Default)]
pub struct Quote {
    /// It may be from another chat.
    pub m: Message,
    pub on: bool,
    /// It is being changed, not answered.
    edit: bool,
    /// What was in the field before that.
    before: String,
    /// How much room it has, from 0 to 1.
    open: Spring,
    /// How far the copy of the message has come.
    way: Spring,
    from: Vec2,
}

/// All messages of a chat up to this one are not where they belong yet.
struct Gap {
    who: usize,
    upto: usize,
    by: Spring,
    /// How much larger the body of this one got, and how far it is on its way.
    more: Vec2,
    way: Spring,
}

impl Gap {
    /// What its body still lacks.
    fn lacks(&self) -> Vec2 {
        self.more * (1.0 - self.way.value)
    }
}

#[derive(Clone)]
struct Drag {
    who: usize,
    from: Vec2,
    /// From the mouse to the middle of the drop.
    off: Vec2,
    moved: bool,
}

/// The messages of a chat were not drawn yet.
const UNKNOWN: usize = usize::MAX / 2;

/// What the show does, and when.
const SHOW: [(f32, Act); 13] = [
    (0.6, Act::Open(0)),
    (2.2, Act::Open(1)),
    (3.6, Act::Open(2)),
    (5.4, Act::Photo(0)),
    (7.4, Act::Unphoto),
    (8.8, Act::Full(0)),
    (10.6, Act::Full(0)),
    (12.0, Act::Close(1)),
    (13.4, Act::Open(5)),
    (14.8, Act::Close(0)),
    (16.0, Act::Close(5)),
    (17.2, Act::Close(2)),
    (19.0, Act::Again),
];

#[derive(Clone, Copy)]
enum Act {
    Open(usize),
    Close(usize),
    Full(usize),
    Photo(usize),
    Unphoto,
    Again,
}

impl GlassApp for Pools {
    const NAME: &'static str = "WA Glass";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    fn opening(folder: &std::path::Path) -> bool {
        let opens = crate::update::opening(folder);
        // With made-up people the real ones are not touched.
        if opens && !std::env::args().skip(1).any(|a| ["--play", "--aside", "--long", "--made-up"].contains(&a.as_str())) {
            world::open_early(folder);
        }
        opens
    }

    const OWN_SETTINGS: bool = true;

    fn new(ctx: &mut Context, shell: &mut Shell) -> Self {
        ctx.text.add_font(include_bytes!("../art/font/InstrumentSans.ttf").to_vec());
        ctx.text.sans = "Instrument Sans".into();
        let testing = shell.testing;
        let asked = |flag: &str| !testing && std::env::args().any(|a| a == flag);
        if asked("--full") {
            ctx.host_commands.push(HostCommand::ZoomWindow);
        }
        // `--play` starts the show at once, to measure how fast it runs, and
        // `--long` does that with a long chat.
        let play = asked("--play");
        let made_up = shell.testing || play || asked("--aside") || asked("--long") || asked("--made-up");
        // Only the made-up chats show these pictures.
        let pictures: [&[u8]; 4] = [
            include_bytes!("../art/demo/scene1.png"),
            include_bytes!("../art/demo/scene2.png"),
            include_bytes!("../art/demo/scene3.png"),
            include_bytes!("../art/demo/scene4.png"),
        ];
        let scenes: Vec<ImageId> = pictures.iter().filter(|_| made_up).map(|p| {
            let i = glass_kit::image::load_from_memory(p).expect("a picture of the app").to_rgba8();
            ctx.add_image(i.width(), i.height(), i.into_raw())
        }).collect();
        let mut app = Self {
            chats: Vec::new(),
            people: HashMap::new(),
            images: HashMap::new(),
            pictures: HashMap::new(),
            made_up,
            office: world::Office::new(ctx),
            login: Default::default(),
            accounts_page: Default::default(),
            pick: Default::default(),
            pick_rows: Vec::new(),
            pass: Vec::new(),
            choice: Default::default(),
            lookup: Lookup::Nothing,
            looked_up: String::new(),
            asked_phone: HashSet::new(),
            emoji: Default::default(),
            menu: None,
            size: shell.settings.read("text size").unwrap_or(14.0),
            rows: Vec::new(),
            tall: Vec::new(),
            word: Vec::new(),
            group: Vec::new(),
            shown: Shown::default(),
            flow: Flow::new(0),
            kept: Vec::new(),
            scenes,
            body: Rect::default(),
            dirty: true,
            photo: None,
            away: None,
            slide: None,
            big: false,
            sheet: Blob::default(),
            thumbs: HashMap::new(),
            drag: None,
            leaves: false,
            near: Vec::new(),
            scroll: Vec::new(),
            rise: Vec::new(),
            write: None,
            typing: None,
            react: Default::default(),
            changed: Vec::new(),
            gaps: Vec::new(),
            starred: Default::default(),
            fresh: Vec::new(),
            counted: Vec::new(),
            field_at: Vec::new(),
            dots: Vec::new(),
            swell: Vec::new(),
            bump: Vec::new(),
            lit: Vec::new(),
            veil: Vec::new(),
            count: Vec::new(),
            turn: Vec::new(),
            bars: Spring::new(1.0),
            forward: Vec::new(),
            said: Vec::new(),
            said_count: 0,
            quotes: Vec::new(),
            find: Find { wide: Spring::new(0.0), ..Default::default() },
            media: media::Media::new(ctx, shell),
            clips: clips::Clips::new(ctx),
            make: make::Make::new(ctx, shell),
            voice: voice::Voice::new(ctx, shell),
            small: HashMap::new(),
            parcel: parcel::Parcel::new(ctx),
            hand: Default::default(),
            round: round::Round::new(ctx),
            teller: tell::Teller::new(ctx, shell),
            renew: renew::Renew::new(ctx, shell),
            deleted: None,
            wiped: None,
            mention: Default::default(),
            options: None,
            timers: false,
            mutes: false,
            list: Default::default(),
            ring: Default::default(),
            sheets: sheets::Sheets::new(ctx),
            look: Default::default(),
            lock: lock::Lock::new(shell, made_up),
            pond: Default::default(),
            pond_later: None,
            lock_later: false,
            held: None,
            page_later: None,
            new_timer: shell.settings.read("new timer").unwrap_or(0),
            keep_archived: shell.settings.read("keep archived").unwrap_or(true),
            enter_sends: shell.settings.read("enter sends").unwrap_or(true),
            undoes: shell.settings.read("undo").unwrap_or(true),
            usual: (shell.settings.read("paint").unwrap_or(0), theme::usual_file(shell)),
            side: side::Side::new(shell),
            blocked: HashSet::new(),
            trash: Vec::new(),
            line: call::OnCall::new(ctx, if shell.settings.get("call notch").is_some_and(|s| s == "click") { call::Notch::Click } else { call::Notch::Point }, shell.settings.read("call hd").unwrap_or(false), shell.settings.read("call details").unwrap_or(false)),
            calls_at: HashMap::new(),
            calls_now: None,
            board: Default::default(),
            walls: theme::Walls::new(ctx),
            alive: made_up && !shell.testing && !play,
            plans: Vec::new(),
            news: 0,
            count_new: 0,
            next_news: 0.0,
            slow: false,
            show: play.then_some((0.0, 0)),
        };
        // A password that is asked for at the start can be typed at once.
        app.sheets.focus = app.lock.on;
        if made_up {
            let world = people::world(&app.scenes, talk::now());
            app.set_world(world.chats, world.people, world.pictures);
            app.sheets_made_up();
            for (key, name, unread) in [("made-up", "Alex Winter", 0), ("other", "Workshop", 1)] {
                let info = Account { key: key.into(), name: name.into(), phone: "491510000099".into(), unread, login: Login::Online };
                app.office.all.push(world::Acc::made_up(info));
            }
            if asked("--aside") {
                app.side.show = Some(0);
            }
            // `--call`: you talk to somebody, to try what Windows does with it.
            if asked("--call") {
                let who = app.chats[0].row.id.clone();
                app.call_out(ctx, shell, &who, false);
            }
            if asked("--long") {
                people::fill(&mut app.chats[0], 600);
            }
        } else {
            app.start_real(ctx, shell);
        }
        app
    }

    fn frame(&mut self, ctx: &mut Context, shell: &mut Shell) {
        use sounds::Cue;
        if ctx.input.pressed { self.teller.sounds.warm(); }
        let menus = |a: &Pools| a.menu.is_some() || a.options.is_some() || a.make.menu.is_some() || a.emoji.panel.on;
        let pages = |a: &Pools| a.pond.on || a.board.on || a.sheets.left.on() || a.sheets.right.on();
        let (menu, page, photo, strip) = (menus(self), pages(self), self.photo, self.side.open);
        shell.pace = if self.slow { 0.2 } else { 1.0 };
        if self.starred.2 == u64::MAX {
            self.starred.2 = ctx.frame;
        }
        self.hear(ctx, shell);
        self.tell_on(ctx, shell);
        self.renew_on(ctx, shell);
        self.media_came(ctx, shell);
        self.parcel_came(ctx, shell);
        self.undo(ctx, shell);
        self.voice_on(ctx, shell);
        self.clips_on(ctx, shell);
        self.peek_on(ctx);
        self.play(ctx, shell);
        self.people_act(ctx);
        if !self.hushed() {
            self.keys(ctx, shell);
        }
        self.side_on(ctx, shell);
        self.move_on(ctx, shell);
        self.walls_come(ctx);
        let set = std::mem::take(&mut shell.settings_open);
        // Minimized with a call or into the notch: that is all there is.
        let hush = self.side.hush.value.clamp(0.0, 1.0);
        if hush > 0.98 {
            if self.side.down && self.side.up.is_none() {
                self.lock_waits(ctx, shell);
                let layer = ctx.layer(Id::new("water"), Order::Content);
                self.side_face(ctx, shell, layer);
            }
            self.calling(ctx, shell);
            self.ringing(ctx, shell);
            return;
        }
        ctx.fade = 1.0 - hush;
        // On the way back everything reacts as soon as it can be seen well,
        // and not only when the last bit of the movement is over.
        let dead = if self.hushed() { hush > 0.0 } else { hush > 0.5 };
        ctx.ghost = dead;
        if self.locked(ctx, shell) {
            // A call can still be heard, answered and ended, without names.
            (ctx.fade, ctx.ghost) = (1.0, false);
            self.calling(ctx, shell);
            self.ringing(ctx, shell);
            return;
        }

        let layer = ctx.layer(Id::new("water"), Order::Content);
        // Below a photo nothing reacts.
        ctx.ghost |= self.photo.is_some();
        // The notch stays while everything goes into it.
        let old = (ctx.fade, ctx.ghost);
        if self.side.up.is_none() {
            ctx.fade = 1.0;
            ctx.ghost = self.photo.is_some() && !self.side.down;
        }
        self.side_face(ctx, shell, layer);
        (ctx.fade, ctx.ghost) = old;
        self.glass(ctx, shell, layer);
        for k in 0..self.chats.len() {
            self.chat(ctx, shell, layer, k);
        }
        self.drops(ctx, shell, layer);
        self.cheers(ctx, layer);
        self.bars(ctx, shell, layer);
        self.renew_button(ctx, shell);
        if set || (ctx.input.modifiers.command && ctx.input.key(Key::Char(',')) && self.photo.is_none() && !shell.side_there()) {
            if self.pond.on { self.pond_close() } else { self.pond_open(None) }
            ctx.request_repaint();
        }
        self.board(ctx, shell);
        shell.note_high = self.pond.on;
        self.pond(ctx, shell);
        self.quiet_words(ctx, shell, layer);
        ctx.ghost = dead;
        self.photo(ctx, shell, layer);
        self.message_menu(ctx, shell);
        self.options_menu(ctx, shell);
        self.attach_menu(ctx, shell);
        self.reactions(ctx, shell);
        self.panels(ctx, shell);
        self.look_page(ctx, shell);
        (ctx.fade, ctx.ghost) = (1.0, false);
        self.calling(ctx, shell);
        self.ringing(ctx, shell);
        self.escape(ctx, shell);
        let cue = if strip != self.side.open {
            if strip { Cue::SidebarCollapse } else { Cue::SidebarExpand }
        } else if menu != menus(self) {
            if menu { Cue::MenuClose } else { Cue::MenuOpen }
        } else if photo != self.photo || page != pages(self) {
            if photo.is_some() && self.photo.is_none() || page && !pages(self) { Cue::Dismiss } else { Cue::PageTurn }
        } else { return };
        self.teller.sounds.play(cue);
    }

    fn may_close(&mut self, _ctx: &mut Context, shell: &mut Shell) -> bool {
        if !self.ends(shell) {
            return false;
        }
        self.leave();
        true
    }

    fn dropped(&mut self, ctx: &mut Context, shell: &mut Shell, path: &std::path::Path) {
        if self.side.up.is_some() {
            return;
        }
        if self.lock.on {
            return shell.say("Unlock WA Glass first");
        }
        if self.board.on {
            self.post_file(shell, path);
        } else if !self.hand_drop(ctx, shell, path) {
            self.pack(ctx, shell, path);
        }
    }

    fn pasted(&mut self, _ctx: &mut Context, shell: &mut Shell, size: (u32, u32), pixels: Vec<u8>) {
        self.paste(shell, size, pixels);
    }

    fn woken(&mut self, shell: &mut Shell) {
        self.listen(shell);
    }
}

// ----- what clicks do -----

impl Pools {
    /// Other chats: everything that belonged to the old ones goes.
    fn set_world(&mut self, chats: Vec<Chat>, people: HashMap<PersonId, Person>, pictures: HashMap<String, ImageId>) {
        self.calls_at.clear();
        self.calls_now = None;
        self.board = Default::default();
        self.group = chats.iter().map(Chat::group).collect();
        let (drain, aside, left) = (self.flow.drain, self.flow.aside, self.flow.left);
        self.flow = Flow::new(chats.len());
        (self.flow.drain, self.flow.aside, self.flow.left) = (drain, aside, left);
        // The made-up pictures are used again.
        if !self.made_up {
            self.trash.extend(self.pictures.values().chain(self.images.values()));
        }
        self.images.clear();
        (self.chats, self.people, self.pictures) = (chats, people, pictures);
        self.media.clear();
        self.voice.clear();
        self.trash.extend(self.walls.clear());
        self.make.clear();
        let moving = self.clips.clear();
        self.trash.extend(moving.into_iter().chain(self.small.drain().map(|s| s.1.0)));
        self.options = None;
        self.mention.close();
        self.side.clear();
        self.sheets.clear();
        (self.emoji.packs, self.emoji.dropped) = (Vec::new(), None);
        self.look.panel.close();
        self.list.close();
        self.hand_off();
        self.parcel.panel.close();
        self.round.panel.close();
        self.round.off();
        self.shown = Shown::default();
        (self.photo, self.away, self.big, self.drag, self.write, self.typing, self.menu) = (None, None, false, None, None, None, None);
        self.pass.clear();
        self.choice = Default::default();
        self.thumbs.clear();
        self.react.clear();
        self.changed.clear();
        self.gaps.clear();
        self.fresh.clear();
        self.forward.clear();
        self.plans.clear();
        self.asked_phone.clear();
        for v in [&mut self.kept, &mut self.near, &mut self.swell] {
            v.clear();
        }
        for v in [&mut self.rise, &mut self.dots, &mut self.tall] {
            v.clear();
        }
        self.scroll.clear();
        self.counted.clear();
        self.field_at.clear();
        self.bump.clear();
        self.lit.clear();
        self.veil.clear();
        self.count.clear();
        self.turn.clear();
        self.said.clear();
        self.quotes.clear();
        self.rows.clear();
        self.word.clear();
        self.grow();
        self.hide_some();
        self.office.writing = None;
        self.dirty = true;
    }

    /// Everything that is kept for each chat, for the ones that are new.
    fn grow(&mut self) {
        let n = self.chats.len();
        let rest = Spring::new(0.0);
        self.flow.grow(n);
        self.kept.resize(n, 0.0);
        self.near.resize(n, 0.0);
        self.swell.resize(n, 1.0);
        self.rise.resize(n, rest);
        self.dots.resize(n, rest);
        self.tall.resize(n, rest);
        self.scroll.resize(n, (0.0, rest));
        self.counted.resize(n, (UNKNOWN, 0.0));
        self.field_at.resize(n, Vec2::ZERO);
        self.bump.resize(n, rest);
        self.changed.resize(n, None);
        self.lit.resize(n, 0.0);
        self.veil.resize(n, 1.0);
        self.count.resize(n, 0);
        self.turn.resize(n, Spring::new(1.0));
        self.said.resize(n, 0);
        self.quotes.resize(n, Quote { open: rest, ..Default::default() });
        self.rows.resize_with(n, Default::default);
        self.word.resize(n, (Status::Read, Spring::new(1.0)));
    }

    /// The color of somebody.
    fn color(&self, id: &str) -> Color {
        if self.made_up { people::color(id) } else { talk::color_of(id) }
    }

    fn reset(&mut self) {
        self.photo = None;
        self.big = false;
        self.shown = Shown::default();
        self.find_close();
        self.dirty = true;
    }

    /// Water is pulled where the drop of this chat is.
    fn pull(&self, ctx: &mut Context, shell: &mut Shell, k: usize) {
        shell.pull(ctx, self.flow.blobs[k].head());
    }

    pub fn open(&mut self, ctx: &mut Context, shell: &mut Shell, k: usize) {
        if std::mem::take(&mut self.side.down) {
            self.dirty = true;
            ctx.request_repaint();
        }
        self.pond_close();
        self.board_close();
        if self.calls_on() {
            self.sheets.left.close();
        }
        if self.shown.focus == Some(k) && self.flow.wide[k] > 0.0 {
            return;
        }
        // Going to a chat that is already there moves no water.
        if self.flow.wide[k] == 0.0 {
            self.pull(ctx, shell, k);
        }
        self.photo = None;
        self.big = false;
        self.find_close();
        // Who had no place gets one, to go to when the chat closes.
        self.flow.make_visible(k, &self.shown.open);
        if self.flow.wide[k] == 0.0 {
            self.counted[k].0 = UNKNOWN;
        }
        let most = if shell.side() { side::room_for(ctx.screen) } else { room_for(shell.body) };
        if !self.shown.open.contains(&k) {
            self.teller.sounds.play(sounds::Cue::Open);
        }
        self.shown.open(k, most);
        self.visit(k);
        self.dirty = true;
    }

    pub fn close(&mut self, k: usize) {
        if self.photo.is_some_and(|p| p.0 == k) {
            self.photo = None;
            self.big = false;
        }
        if self.shown.open.contains(&k) {
            self.teller.sounds.play(sounds::Cue::Close);
        }
        self.shown.close(k);
        self.scroll[k].0 = 0.0;
        if self.typing == Some(k) {
            self.wrote(k, false, 0.0);
        }
        self.dirty = true;
    }

    pub fn full(&mut self, ctx: &mut Context, shell: &mut Shell, k: usize) {
        if shell.side() {
            return;
        }
        self.pull(ctx, shell, k);
        self.photo = None;
        self.big = false;
        self.shown.toggle_full(k);
        self.dirty = true;
    }

    /// Lifts a photo out of its chat. It starts exactly where it was.
    pub fn lift(&mut self, ctx: &mut Context, shell: &mut Shell, p: Place) {
        let Some(&from) = self.thumbs.get(&p) else { return };
        shell.pull(ctx, from.center());
        let returning = self.away == Some(p);
        self.slide = None;
        self.photo = Some(p);
        self.away = Some(p);
        self.big = false;
        self.shown.focus = Some(p.0);
        // Opened again on its way back, it turns around where it is.
        if !returning {
            self.sheet = Blob::default();
            self.sheet.sheet_to(from, chat::PHOTO, false);
            self.sheet.snap();
        }
        self.dirty = true;
    }

    fn unphoto(&mut self) {
        self.photo = None;
        self.big = false;
    }

    fn send(&mut self, ctx: &mut Context, k: usize) {
        if self.edit_done(k) {
            return;
        }
        self.send_at(ctx, k, 0);
        self.write = Some(k);
    }

    /// When a new message of this chat disappears.
    fn expires(&self, k: usize) -> i64 {
        match self.chats[k].row.timer {
            0 => 0,
            t => talk::now() + t as i64 * 1000,
        }
    }

    /// Sends a message that failed once more.
    fn again(&mut self, shell: &mut Shell, k: usize, i: usize) {
        if self.chats[k].messages[i].kind == Kind::Once {
            return shell.say("The file is no longer on this PC. Choose it again.");
        }
        self.chats[k].messages[i].m.status = Status::Waiting;
        self.chats[k].version += 1;
        let message = self.chats[k].messages[i].m.clone();
        let answers = message.quote.as_ref().map(|q| (message.chat.clone(), q.id.clone()));
        let file = message.media.as_ref().and_then(|m| m.file.clone());
        self.ask(match file {
            Some(path) => Ask::SendFile { message, path, answers, album: None, once: false },
            None => Ask::Send { message, answers },
        });
    }

    // ----- panels -----

    /// Somebody is picked for a new chat, or to forward a message to.
    fn pick_open(&mut self, home: Rect, pass: Vec<Message>) {
        self.pond_close();
        self.board_close();
        self.pick.several = !pass.is_empty();
        self.pick.ticks.clear();
        // Another list: the files wait without one.
        if self.hand.step == hand::Step::List {
            self.hand_off();
        }
        self.pass = pass;
        self.make.card_for = None;
        self.pick_rows = self.pickable();
        self.lookup = Lookup::Nothing;
        self.pick.panel.open(home);
        self.find_close();
        self.dirty = true;
    }

    fn panels(&mut self, ctx: &mut Context, shell: &mut Shell) {
        // The people move aside for it.
        let aside = if self.pick.panel.on || self.list.on() || self.sheets.right.on() { 416.0 } else { 0.0 };
        let calls = self.calls_on();
        let aside = if calls { shell.body.max.x - Self::calls_pool(shell.body).min.x + 14.0 } else { aside };
        let left = if self.sheets.left.on() && aside == 0.0 { 392.0 } else { 0.0 };
        let apart = self.pond.on || self.board.on;
        if (self.flow.aside, self.flow.left, self.flow.apart) != (aside, left, apart) {
            (self.flow.aside, self.flow.left, self.flow.apart) = (aside, left, apart);
            self.dirty = true;
            ctx.request_repaint();
        }
        if self.pick.panel.there() {
            let hand = self.hand.step == hand::Step::List;
            let title = if hand {
                "Send to"
            } else if !self.pass.is_empty() {
                "Forward to"
            } else if self.make.card_for.is_some() {
                "Send a contact"
            } else {
                "New chat"
            };
            let more = title == "New chat";
            match self.pick.show(ctx, shell, title, &self.pick_rows, &self.lookup, more) {
                Some(pick::PickAct::Picked(id, ..)) if self.make.card_for.is_some() => {
                    self.pick.panel.close();
                    if let Some(k) = self.make.card_for.take() {
                        self.send_card(ctx, shell, k, &id);
                        self.write = Some(k);
                    }
                }
                Some(pick::PickAct::Picked(id, at, size)) => {
                    self.pick.panel.close();
                    let k = self.chat_or_new(&id);
                    // Who had no place comes out of the list.
                    if self.flow.blobs[k].size() < 8.0 {
                        self.flow.blobs[k].start_at(at, size);
                    }
                    self.open(ctx, shell, k);
                    self.write = Some(k);
                    ctx.request_repaint();
                }
                Some(pick::PickAct::Lookup(phone)) => {
                    self.lookup = if self.made_up { Lookup::Nobody } else { Lookup::Asking };
                    self.looked_up = phone.clone();
                    self.ask(Ask::Lookup(phone));
                    ctx.request_repaint();
                }
                Some(pick::PickAct::Send(to)) if hand => {
                    self.pick.panel.close();
                    self.hand_to(ctx, to);
                }
                Some(pick::PickAct::Send(to)) => {
                    self.pick.panel.close();
                    self.pass_on(ctx, shell, to);
                }
                Some(pick::PickAct::Full) => shell.say(format!("You can choose up to {} chats at once", crate::model::CHATS)),
                Some(pick::PickAct::NewGroup) => self.page_later = Some(sheets::Page::NewGroup),
                Some(pick::PickAct::Join) => self.page_later = Some(sheets::Page::Join),
                None => {}
            }
        }
        self.emoji(ctx, shell);
        self.mention_list(ctx, shell);
        self.list(ctx, shell);
        self.parcel_page(ctx, shell);
        self.hand_page(ctx, shell);
        self.make_page(ctx, shell);
        self.round_page(ctx, shell);
        self.sheets(ctx, shell);
        if let Some(p) = self.page_later.take() {
            let home = Rect::from_center_size(flow::bars(shell.sheet_at)[1].center(), Vec2::splat(44.0));
            self.page_open(p, home);
        }
        if let Some(p) = self.pond_later.take() {
            self.pond_open(Some(p));
        }
        if std::mem::take(&mut self.lock_later) {
            self.lock_now(ctx, shell);
        }
        if std::mem::take(&mut self.sheets.leave) {
            self.pond_close();
            let key = self.office.key();
            self.log_out(ctx, shell, &key);
        }

        self.accounts_page.hidden = 1.0 - self.bars.value.clamp(0.0, 1.0);
        let action = if self.accounts_page.hidden <= 0.98 || self.accounts_page.panel.there() {
            let all = self.accounts();
            let now = self.office.acc().map_or("", |a| a.info.key.as_str());
            self.accounts_page.show(ctx, shell, &all, now)
        } else {
            None
        };
        match action {
            Some(accounts::AccountAct::Switch(key)) => {
                self.accounts_page.panel.close();
                self.switch(ctx, shell, &key);
            }
            Some(accounts::AccountAct::You) => {
                self.accounts_page.panel.close();
                self.pond_open(None);
            }
            Some(accounts::AccountAct::Add) => {
                self.accounts_page.panel.close();
                self.add_account(ctx, shell);
            }
            Some(accounts::AccountAct::LogOut(key)) => {
                self.accounts_page.panel.close();
                self.log_out(ctx, shell, &key);
            }
            None => {}
        }
        if self.login.panel.there() {
            let state = self.office.acc().map_or(Login::Starting, |a| a.info.login.clone());
            match self.login.show(ctx, shell, &state, self.office.all.len() > 1) {
                Some(login::LoginAct::Phone(p)) => self.ask(Ask::Phone(p)),
                Some(login::LoginAct::Again) => self.ask(Ask::Again),
                Some(login::LoginAct::Leave) => self.leave_login(ctx, shell),
                None => {}
            }
        }
    }

    fn keys(&mut self, ctx: &mut Context, shell: &mut Shell) {
        // First nothing is ticked any more.
        if self.choice.on() && !self.pick.panel.on && !self.sheets.right.on() && ctx.input.take_key(Key::Escape) {
            let k = self.shown.focus.unwrap_or(0);
            self.choice_off(k);
            ctx.request_repaint();
        }
        if shell.ctrl(ctx, 'f') && self.photo.is_none() && self.shown.full.is_none() {
            self.find_open();
        }
        // These also work while something is being written.
        if ctx.input.modifiers.command && self.photo.is_none() {
            let shift = ctx.input.modifiers.shift;
            if ctx.input.key(Key::Char('n')) && self.shown.full.is_none() && (!shell.side() || self.side.open) {
                let home = if shell.side() { Rect::from_center_size(shell.sheet_at.min + vec2(91.0, 34.0), Vec2::splat(40.0)) } else { flow::bars(shell.sheet_at)[1] };
                self.pick_open(home, Vec::new());
            } else if ctx.input.key(Key::Char('w')) && self.board.on {
                self.board_back();
            } else if ctx.input.key(Key::Char('w')) && self.calls_on() {
                self.sheets.left.close();
                self.dirty = true;
            } else if ctx.input.key(Key::Char('w')) && let Some(k) = self.shown.focus {
                self.close(k);
            } else if ctx.input.key(Key::Char('d')) {
                // There and back with the same keys.
                if !shell.side_there() {
                    shell.go_aside(ctx);
                } else if shell.side() && self.side.up.is_none() {
                    self.aside_ends(ctx, shell);
                }
            } else if ctx.input.take_key(Key::Tab) && self.shown.open.len() > 1 {
                // The next chat that is open, or the one before.
                let n = self.shown.open.len();
                let at = self.shown.open.iter().position(|k| Some(*k) == self.shown.focus).unwrap_or(0);
                let k = self.shown.open[(at + if shift { n - 1 } else { 1 }) % n];
                self.open(ctx, shell, k);
                self.write = Some(k);
            }
        }
        self.film_keys(ctx, shell);
        // In a film these go back and forth in time.
        if self.photo.is_some() && !self.film_there() {
            for (key, by) in [(Key::Left, -1), (Key::Right, 1)] {
                if shell.key(ctx, key) {
                    self.photo_step(ctx, by);
                }
            }
        }
        // Let go where it could not be seen, such as outside of the window.
        if !ctx.input.down && !ctx.input.released {
            self.drag = None;
        }
        self.leaves = shell.key(ctx, Key::Escape);
    }

    /// Escape, once no menu and no page wanted it: one press closes one thing.
    fn escape(&mut self, ctx: &mut Context, shell: &mut Shell) {
        if !std::mem::take(&mut self.leaves) || !ctx.input.take_key(Key::Escape) {
            return;
        }
        if self.big {
            self.big = false;
        } else if self.photo.is_some() {
            self.unphoto();
        } else if self.board.on {
            self.board_back();
            ctx.request_repaint();
        } else if self.calls_on() {
            self.sheets.left.close();
            self.dirty = true;
            ctx.request_repaint();
        } else if let Some(k) = self.shown.full {
            self.full(ctx, shell, k);
        }
    }

    fn play(&mut self, ctx: &mut Context, shell: &mut Shell) {
        let Some((t, n)) = &mut self.show else { return };
        *t += ctx.dt * shell.pace;
        let (when, act) = SHOW[*n];
        ctx.request_repaint();
        if *t < when {
            return;
        }
        *n += 1;
        match act {
            Act::Open(k) => self.open(ctx, shell, k),
            Act::Close(k) => self.close(k),
            Act::Full(k) => self.full(ctx, shell, k),
            Act::Photo(k) => {
                let i = self.chats[k].messages.iter().position(|m| self.pictures.contains_key(&m.id));
                self.lift(ctx, shell, (k, i.unwrap_or(0)));
            }
            Act::Unphoto => self.unphoto(),
            Act::Again => {
                self.reset();
                self.show = Some((0.0, 0));
            }
        }
    }

    /// Finds the new places if something changed, and moves towards them.
    fn move_on(&mut self, ctx: &mut Context, shell: &mut Shell) {
        // While the window is being resized everything stays where it belongs.
        let resized = self.body != shell.body && !shell.side_there();
        let sent = std::mem::take(&mut self.dirty) || resized;
        // Slowly only if nothing else moves things.
        let drift = self.come_forward(ctx) && !sent;
        if sent || drift {
            self.flow.found = self.found();
            self.flow.finding = self.find.on;
            self.body = shell.body;
            if !shell.side() {
                self.shown.trim(room_for(shell.body));
            }
            // Beside the calls everybody is a drop. The open chats come back after.
            let nobody = flow::Shown::default();
            let shown = if self.calls_on() { &nobody } else { &self.shown };
            self.flow.calls = self.calls_on();
            self.flow.arrange(shown, shell.body, &self.group, resized || ctx.theme.reduce_motion);
            self.calls_room(shell.body);
            for b in &mut self.flow.blobs {
                b.drift = drift;
            }
            if resized || ctx.theme.reduce_motion {
                for (kept, wide) in self.kept.iter_mut().zip(&self.flow.wide).filter(|(_, w)| **w > 0.0) {
                    *kept = *wide;
                }
            }
        }
        if let Some(d) = &self.drag
            && d.moved
            && !(shell.side() && self.flow.wide[d.who] > 0.0)
            && let Some(p) = ctx.input.pointer
        {
            self.flow.drag(d.who, p + d.off);
        }
        let dt = ctx.dt * shell.pace;
        let mut moving = self.flow.step(dt);
        for (s, r) in self.scroll.iter_mut().zip(&mut self.rise) {
            moving |= s.1.step_within(s.0, ctx.tuning(Tuning::new(0.2, 1.0)), dt, 0.1);
            moving |= r.step(0.0, ctx.tuning(life::NEW), dt);
        }
        moving |= self.live(ctx, dt);
        moving |= self.step_reactions(ctx, dt);
        self.gaps.retain_mut(|g| g.by.step_within(0.0, ctx.tuning(life::NEW), dt, 0.05) | g.way.step(1.0, ctx.tuning(life::NEW), dt));
        moving |= !self.gaps.is_empty();
        // A chat that gets another width breaks its lines anew. Its words
        // fade out before and in after, so none of them jumps.
        for (k, turn) in self.turn.iter_mut().enumerate() {
            let (wide, kept) = (self.flow.wide[k], &mut self.kept[k]);
            let anew = wide > 0.0 && *kept != wide;
            if anew && (*kept == 0.0 || self.flow.blobs[k].opened() < 0.45 || turn.value < 0.05) {
                *kept = wide;
            }
            moving |= if anew { turn.step(0.0, Tuning::new(0.12, 1.0), dt) } else { turn.step(1.0, Tuning::new(0.26, 1.0), dt) } || anew;
        }
        moving |= self.bars.step((self.shown.full.is_none() && !self.pond.on && shell.windowed(ctx)) as u8 as f32, ctx.tuning(Tuning::new(0.26, 0.9)), dt);
        for w in &mut self.word {
            moving |= w.1.step(1.0, ctx.tuning(Tuning::new(0.32, 1.0)), dt);
        }
        let speed = if self.find.on { Tuning::new(0.40, 0.84) } else { Tuning::new(0.28, 1.0) };
        moving |= self.find.wide.step(self.find.on as u8 as f32, ctx.tuning(speed), dt);
        moving |= self.move_photo(ctx, shell, dt);
        if moving {
            ctx.request_repaint();
        }
    }

    // ----- input -----

    /// Where a drop is covered by a chat it does not show, as it passes below.
    /// `open` are the chats that can cover one.
    fn covered(&self, k: usize, open: &[(usize, Rect)]) -> bool {
        let b = &self.flow.blobs[k];
        // The one in your hand is always on top.
        self.drag.as_ref().is_none_or(|d| d.who != k)
            // One that just closed keeps its face on the way home.
            && !b.gather
            && b.opened() < 0.4
            && open.iter().any(|(o, card)| *o != k && card.contains(b.head()))
    }

    /// A drop, or the name in a chat, that can be clicked and dragged.
    fn handle(&mut self, ctx: &mut Context, shell: &mut Shell, r: Response, k: usize) {
        if r.hovered && self.drag.is_none() {
            ctx.cursor = Cursor::Pointer;
        }
        if r.pressed
            && let Some(p) = r.pointer
        {
            self.drag = Some(Drag { who: k, from: p, off: self.flow.blobs[k].head() - p, moved: false });
            self.side.near = None;
        }
        if r.double_clicked && self.flow.wide[k] > 0.0 {
            self.drag = None;
            self.full(ctx, shell, k);
            return;
        }
        if let Some(d) = &mut self.drag
            && d.who == k
        {
            if let Some(p) = r.pointer.filter(|p| r.held && (*p - d.from).length() > 7.0) {
                if !d.moved { self.teller.sounds.play(sounds::Cue::Lift); }
                d.moved = true;
            }
            let held = d.clone();
            if !r.released && let Some(p) = r.pointer {
                self.side_drag(ctx, shell, &held, p, false);
            }
            if r.released {
                let moved = held.moved;
                if moved { self.teller.sounds.play(sounds::Cue::Drop); }
                let far = r.pointer.map_or(0.0, |p| (p - held.from).length());
                let low = r.pointer.is_some_and(|p| p.y > shell.body.max.y - 96.0);
                self.drag = None;
                self.dirty = true;
                if self.side_drag(ctx, shell, &held, r.pointer.unwrap_or(held.from), true) {
                    ctx.request_repaint();
                    return;
                }
                let open = self.flow.wide[k] > 0.0;
                match (moved, open) {
                    (false, _) => self.open(ctx, shell, k),
                    // Down into the row it is a drop again.
                    (true, true) if low => self.close(k),
                    (true, false) if far > 110.0 => self.open(ctx, shell, k),
                    _ => {}
                }
            }
            ctx.request_repaint();
            return;
        }
        let key = ctx.shows_focus(r.id) && (ctx.input.key(Key::Enter) || ctx.input.key(Key::Space));
        if key || (r.clicked && !r.released) {
            self.open(ctx, shell, k);
        }
    }

    fn drops(&mut self, ctx: &mut Context, shell: &mut Shell, layer: usize) {
        let mut at = None;
        let open: Vec<(usize, Rect)> = self.flow.blobs.iter().enumerate().filter(|(_, c)| c.opened() > 0.4).map(|(o, c)| (o, c.card().shrink(6.0))).collect();
        for k in 0..self.chats.len() {
            let b = self.flow.blobs[k];
            let size = b.size();
            let covered = self.covered(k, &open);
            if size < 2.0 {
                self.veil[k] = 1.0 - covered as u8 as f32;
                ctx.set(Id::new(("veil", k)), Spring::new(self.veil[k]));
                continue;
            }
            self.veil[k] = ctx.animate_bool(Id::new(("veil", k)), !covered, Tuning::new(0.18, 1.0));
            if self.veil[k] > 0.01 {
                self.face(ctx, layer, k);
            }
            if covered || size < 8.0 {
                continue;
            }
            let rect = Rect::from_center_size(b.head(), Vec2::splat(size));
            let id = Id::new(("drop", k));
            let r = ctx.interact(id, rect, Rect::EVERYTHING, layer, Sense::Drag);
            ctx.focusable(id);
            let unread = self.chats[k].row.unread;
            if let Some(n) = ctx.access_node(id, Role::Button, rect, layer) {
                n.label(&self.chats[k].name);
                if unread > 0 {
                    n.value(format!("{unread} new"));
                }
            }
            if ctx.shows_focus(id) {
                ctx.painter(layer, Rect::EVERYTHING).stroke(rect.expand(4.0), Corner::Capsule, 2.5, Color::WHITE);
            }
            let over = r.hovered && self.drag.is_none() && self.flow.wide[k] == 0.0;
            if over || ctx.shows_focus(id) {
                at = Some(k);
            }
            // It gives way below the finger and comes back.
            let goal = if r.held && self.drag.as_ref().is_none_or(|d| !d.moved) { -0.8 } else { over as u8 as f32 };
            self.near[k] = ctx.animate(id.with("near"), goal, Tuning::new(0.30, 0.66));
            if r.secondary_clicked {
                self.options_open(k, &r);
            }
            self.handle(ctx, shell, r, k);
        }
        self.call_from_drop(ctx, shell, layer, at);
    }
}

/// How many chats fit side by side, so that their names can be read.
fn room_for(body: Rect) -> usize {
    if body.width() < 980.0 { 2 } else { 3 }
}

/// A flat round button on glass. Glass never lies on glass.
#[allow(clippy::too_many_arguments)]
fn tap(ui: &mut Ui, id: Id, at: Vec2, size: f32, icon: Icon, name: &str, plate: Color, ink: Color) -> bool {
    let rect = Rect::from_center_size(at, Vec2::splat(size));
    let r = ui.interact(id, rect, Sense::Click);
    ui.ctx.focusable(id);
    if let Some(n) = ui.access(id, Role::Button, rect) {
        n.label(name);
    }
    if r.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let over = ui.ctx.animate_bool(id.with("over"), r.hovered, Tuning::SNAP);
    let down = ui.ctx.animate_bool(id.with("down"), r.held, Tuning::PRESS);
    let focus = ui.ctx.shows_focus(id);
    let mut p = ui.painter();
    let shape = Rect::from_center_size(at, Vec2::splat(size * (1.0 - 0.08 * down)));
    if plate.a > 0.0 {
        p.fill(shape, Corner::Capsule, plate);
    }
    p.fill(shape, Corner::Capsule, Color::white(0.16 * over));
    p.icon(at, 20.0 * (1.0 - 0.08 * down), icon, ink);
    if focus {
        p.stroke(rect.expand(1.0), Corner::Capsule, 2.0, Color::WHITE);
    }
    r.clicked
}
