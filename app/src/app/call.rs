//! The call that is on: a sheet of glass of its own with the face or the
//! picture of the others, or small at the top while you do something else.

use std::f32::consts::TAU;
use std::time::Duration;

use glass_kit::prelude::*;
use glass_kit::rust_glass::paint::Feather;
use glass_kit::sound::Player;
use glass_kit::win;

use super::gear::{self, Gear};
use super::panel::Panel;
use super::people::{self, INK, MILK};
use super::sheets::{Go, Page};
use super::water::DARK;
use super::{Pools, clips, form, tap};
use crate::model::*;
use crate::quality::Numbers;

/// Nobody calls more people at once.
pub const MOST: usize = 31;
/// The end is said for so long.
const BYE: f64 = 2.5;
/// So long the picture takes to go dark when it is over.
const DUSK: f64 = 0.35;
/// An emoji floats for so long.
const FLOATS: f64 = 3.0;
const RED: Color = Color::hex(0xe0564a);
const CHEERS: [&str; 6] = ["👍", "❤️", "😂", "😮", "👏", "🎉"];
const SMALL: Vec2 = vec2(312.0, 62.0);
/// The notch the small call hides in, and how much of it is beyond the edge.
const NOTCH: Vec2 = vec2(146.0, 30.0);
const HIDDEN: f32 = 18.0;
/// It stays out so long after the mouse left, and after something happened.
const STAY: f64 = 0.45;
const LINGER: f64 = 2.6;

/// What brings the small call out of its notch.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Notch {
    Point,
    Click,
}

type Film = Option<(ImageId, (u32, u32))>;

#[derive(Clone, PartialEq)]
pub enum Stage {
    Dials,
    Rings,
    /// Somebody has to let you in.
    Outside,
    Talks,
    Over(String),
}

#[derive(Default)]
pub struct Guest {
    pub who: PersonId,
    pub here: bool,
    pub muted: bool,
    pub hand: bool,
    pub cheer: Option<(String, f64)>,
    film: Film,
}

pub struct Now {
    turn: u32,
    /// The account it belongs to.
    n: usize,
    /// The person or the group. Empty if it is a call at an address.
    pub who: PersonId,
    name: String,
    pub group: bool,
    pub stage: Stage,
    /// When this stage began, and when the talking did.
    since: f64,
    talks: Option<f64>,
    /// How long you talked, in words, once it is over.
    long: String,
    pub guests: Vec<Guest>,
    pub muted: bool,
    pub camera: bool,
    /// The other one shows a picture, in a call with one person.
    pub sees: bool,
    pub hand: bool,
    cheer: Option<(String, f64)>,
    pub waiting: Vec<PersonId>,
    pub lead: bool,
    pub shut: bool,
    pub address: String,
    me: Film,
    /// How good the pictures are, as it was measured last.
    numbers: Option<Numbers>,
    gear: Option<Gear>,
    /// How loud you and they were just now, evened out.
    breath: [f32; 2],
}

pub struct OnCall {
    panel: Panel,
    pub now: Option<Now>,
    turn: u32,
    pub small: bool,
    pub full: bool,
    /// How far the small one has come out.
    t: Spring,
    /// How far it has come out of its notch, until when it stays, and whether
    /// a click brought it.
    out: Spring,
    /// Its place, which it glides to when the window goes from under it.
    place: Option<(Spring, Spring)>,
    until: f64,
    asked: bool,
    pub notch: Notch,
    /// Your picture may be larger than usual, and the numbers are shown.
    pub hd: bool,
    pub details: bool,
    moved: Vec2,
    /// Where its middle was while it is carried by hand.
    held: Option<Vec2>,
    cheers: bool,
    jobs: Jobs<()>,
    /// The sound that runs, and whether somebody calls you.
    bell: Option<(Player, bool)>,
    /// What the address that is being made is for.
    pub wants: Option<bool>,
}

impl OnCall {
    pub fn new(ctx: &Context, notch: Notch, hd: bool, details: bool) -> Self {
        Self { hd, details, place: None, out: Spring::new(1.0), until: 0.0, asked: false, notch, panel: Panel::default(), now: None, turn: 0, small: false, full: false, t: Spring::new(0.0), moved: Vec2::ZERO, held: None, cheers: false, jobs: Jobs::new(ctx), bell: None, wants: None }
    }
    /// Whether any of it can be seen.
    pub fn there(&self) -> bool {
        self.now.is_some()
    }
    pub fn shift(&mut self, off: Vec2) {
        if let Some((x, y)) = &mut self.place {
            (x.value, y.value) = (x.value + off.x, y.value + off.y);
        }
    }
    pub fn on(&self) -> bool {
        self.now.as_ref().is_some_and(|n| !matches!(n.stage, Stage::Over(_)))
    }
}

impl Now {
    fn says(&self, time: f64) -> String {
        match &self.stage {
            Stage::Dials => "Calling".into(),
            Stage::Rings => "Ringing".into(),
            Stage::Outside => "Waiting for approval".into(),
            Stage::Talks => crate::link::length((time - self.talks.unwrap_or(time)) as u32),
            Stage::Over(why) if self.long.is_empty() => why.clone(),
            Stage::Over(why) => format!("{why}, {}", self.long),
        }
    }
    /// How far it has gone dark since it was over, from 0 to 1. Without a
    /// word why it just goes.
    fn dusk(&self, time: f64) -> f32 {
        match &self.stage {
            Stage::Over(why) if !why.is_empty() => smoothstep(0.0, 1.0, ((time - self.since) / DUSK) as f32),
            _ => 0.0,
        }
    }
    /// What was measured, in words. What nobody knows is not made up.
    fn details(&self) -> Vec<String> {
        let Some(n) = &self.numbers else { return vec!["Measuring the video".into()] };
        let words = |f: Option<crate::quality::Flow>| f.map_or("no video".into(), |f| f.words());
        let theirs = if self.group { "not measured in group calls".into() } else { words(n.receiving) };
        vec![format!("Sending {}", words(n.sending)), format!("Receiving {theirs}")]
    }
    fn guest(&mut self, who: &str) -> &mut Guest {
        // A call with one person has only one who can be meant.
        let at = if self.group { self.guests.iter().position(|g| g.who == who) } else { Some(0).filter(|_| !self.guests.is_empty()) };
        let at = at.unwrap_or_else(|| {
            self.guests.push(Guest { who: who.into(), here: true, ..Default::default() });
            self.guests.len() - 1
        });
        &mut self.guests[at]
    }
    fn films(&mut self) -> Vec<ImageId> {
        self.guests.iter_mut().filter_map(|g| g.film.take()).chain(self.me.take()).map(|f| f.0).collect()
    }
}

/// The shape of a tile without a picture.
const TILE: f32 = 1.25;

fn shape_of((_, (w, h)): (ImageId, (u32, u32))) -> f32 {
    (w as f32 / h.max(1) as f32).clamp(0.2, 5.0)
}

/// A tile for everybody in `area`, each in the shape of its picture and all
/// together as large as they get. Those in one row are equally high.
fn grid(shapes: &[f32], area: Rect) -> Vec<Rect> {
    let gap = 10.0;
    let rows = |c: usize| {
        let count = shapes.len().div_ceil(c);
        let most = (area.height() - gap * (count - 1) as f32) / count as f32;
        let high: Vec<f32> = shapes.chunks(c).map(|row| most.min((area.width() - gap * (row.len() - 1) as f32) / row.iter().sum::<f32>())).collect();
        let worth: f32 = shapes.chunks(c).zip(&high).map(|(row, h)| row.iter().map(|s| (s * h * h).sqrt()).sum::<f32>()).sum();
        (high, worth)
    };
    let Some(c) = (1..=shapes.len()).max_by(|a, b| rows(*a).1.total_cmp(&rows(*b).1)) else { return Vec::new() };
    let high = rows(c).0;
    let mut y = area.center().y - (high.iter().sum::<f32>() + gap * (high.len() - 1) as f32) * 0.5;
    let mut all = Vec::with_capacity(shapes.len());
    for (row, h) in shapes.chunks(c).zip(high) {
        let mut x = area.center().x - (row.iter().sum::<f32>() * h + gap * (row.len() - 1) as f32) * 0.5;
        for s in row {
            all.push(Rect::from_min_size(vec2(x, y), vec2(s * h, h)));
            x += s * h + gap;
        }
        y += h + gap;
    }
    all
}

/// Where a tile is on its way to `to`.
fn glide(ctx: &mut Context, id: Id, to: Rect) -> Rect {
    let (c, s) = (to.center(), to.size());
    let mut go = |name: &str, v: f32| ctx.animate(id.with(name), v, Tuning::SMOOTH);
    Rect::from_center_size(vec2(go("x", c.x), go("y", c.y)), vec2(go("w", s.x).max(1.0), go("h", s.y).max(1.0)))
}

/// What a click in the call was for.
enum Act {
    No,
    Mute,
    Camera,
    Hand,
    Cheers,
    Cheer(&'static str),
    People,
    Small,
    Full,
    End,
    Let(PersonId, bool),
    Large,
}

/// Dark enough to be read over any picture.
const DOOR: Color = Color::hex(0x23262e);

/// A picture in `r`, which is on its way to the size `goal` and is filled
/// meanwhile. Nothing is cut off one that cannot have its own shape there:
/// what somebody shows on their screen has words up to its edges.
fn whole(p: &mut Painter, r: Rect, goal: Vec2, corner: f32, i: ImageId, shape: f32) {
    let odd = (shape / (goal.x / goal.y.max(1.0)) - 1.0).abs() > 0.03;
    if odd {
        p.fill(r, corner, Color::black(0.5));
        p.image(contain(shape, r), corner.min(12.0), i, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
    } else {
        p.image(r, corner, i, cover(shape, r), Color::WHITE);
    }
}

impl Pools {
    // ----- how it begins and ends -----

    /// Whether you are talking to somebody now.
    pub(super) fn called(&self) -> bool {
        self.line.on()
    }

    /// Calls a person or a group.
    pub(super) fn call_out(&mut self, ctx: &mut Context, shell: &mut Shell, who: &str, video: bool) {
        if who == self.me() {
            return shell.say("You can't call yourself");
        }
        let group = who.ends_with("@g.us") || self.chat_of(who).is_some_and(|k| self.chats[k].group());
        let count = self.chat_of(who).map_or(0, |k| (self.chats[k].row.members as usize).max(self.chats[k].members.len()));
        if group && count > MOST + 1 {
            shell.say(format!("At most {} people can be called at once. Choose them here.", MOST));
            self.page_open(Page::Dial, super::accounts::button(shell.sheet_at));
            return;
        }
        let to = if group { Dial::Group(who.into()) } else { Dial::People(vec![who.into()]) };
        let home = self.chat_of(who).map_or(ctx.screen, |k| Rect::from_center_size(self.flow.blobs[k].head(), Vec2::splat(56.0)));
        let guests = if group { Vec::new() } else { vec![who.to_string()] };
        self.call_begin(ctx, shell, self.office.now, to, who.into(), group, guests, video, home);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn call_begin(&mut self, ctx: &mut Context, shell: &mut Shell, n: usize, to: Dial, who: PersonId, group: bool, guests: Vec<PersonId>, video: bool, home: Rect) {
        if self.line.on() {
            self.line.small = false;
            if !matches!(to, Dial::Answer(_)) {
                shell.say("You're already in a call");
                return;
            }
            self.call_end(ctx);
        }
        self.call_forget();
        // Nothing else sounds meanwhile.
        self.voice.stop();
        self.film_quiet();
        let name = if !who.is_empty() {
            self.title_of(&who)
        } else if guests.is_empty() {
            "Call".into()
        } else {
            let names: Vec<String> = guests.iter().map(|g| self.title_of(g)).collect();
            if names.len() > 3 { format!("{} and {} more", names[..2].join(", "), names.len() - 2) } else { names.join(", ") }
        };
        self.line.turn += 1;
        let turn = self.line.turn;
        let address = if let Dial::Address(a) = &to { a.clone() } else { String::new() };
        let answers = matches!(to, Dial::Answer(_));
        let mut gear = None;
        if !self.made_up {
            let (mut g, wires) = Gear::start(&self.voice.mic, &self.voice.speaker, self.line.jobs.tell());
            if video {
                g.camera(Some(&self.voice.camera), self.line.hd && !group);
            }
            gear = Some(g);
            self.ask_of(n, Ask::Dial { turn, to, video, wires });
            win::keep_awake(true);
        }
        let guests = guests.into_iter().map(|who| Guest { who, ..Default::default() }).collect();
        self.line.now = Some(Now {
            turn,
            n,
            who,
            name,
            group,
            stage: Stage::Dials,
            since: ctx.time,
            talks: None,
            long: String::new(),
            guests,
            muted: false,
            camera: video,
            // Somebody who calls with video shows it at once.
            sees: video && !answers,
            hand: false,
            cheer: None,
            waiting: Vec::new(),
            lead: false,
            shut: false,
            address,
            me: None,
            numbers: None,
            gear,
            breath: [0.0; 2],
        });
        (self.line.small, self.line.full, self.line.cheers, self.line.moved) = (false, false, false, Vec2::ZERO);
        self.line.panel.open(home);
        self.dirty = true;
        ctx.request_repaint();
    }

    /// Hangs up.
    pub(super) fn call_end(&mut self, ctx: &mut Context) {
        if let Some(c) = &self.line.now {
            self.ask_of(c.n, Ask::InCall { turn: c.turn, what: CallDo::End });
        }
        self.call_over(ctx, String::new());
    }

    /// This account goes: so does its call, and the others move up.
    pub(super) fn call_without(&mut self, ctx: &mut Context, n: usize) {
        match self.line.now.as_ref().map(|c| c.n) {
            Some(at) if at == n => {
                self.call_end(ctx);
                self.call_forget();
                self.line.panel.close();
            }
            Some(at) if at > n => self.line.now.as_mut().unwrap().n -= 1,
            _ => {}
        }
    }

    /// It is over. Without a word why it goes at once.
    fn call_over(&mut self, ctx: &mut Context, why: String) {
        self.line.bell = None;
        win::keep_awake(false);
        let Some(c) = &mut self.line.now else { return };
        c.gear = None;
        c.since = if why.is_empty() { ctx.time - BYE } else { ctx.time };
        if !matches!(c.stage, Stage::Over(_)) {
            self.teller.sounds.play(super::sounds::Cue::CallEnded);
        }
        c.stage = Stage::Over(why);
        self.line.cheers = false;
        ctx.request_repaint();
    }

    fn call_forget(&mut self) {
        if let Some(mut c) = self.line.now.take() {
            self.trash.extend(c.films());
        }
    }

    pub(super) fn call_news(&mut self, ctx: &mut Context, shell: &mut Shell, turn: u32, what: CallNews) {
        let time = ctx.time;
        let Some(c) = self.line.now.as_mut().filter(|c| c.turn == turn && !matches!(c.stage, Stage::Over(_))) else { return };
        ctx.request_repaint();
        match what {
            CallNews::Rings if c.stage == Stage::Dials => (c.stage, c.since) = (Stage::Rings, time),
            CallNews::Rings => {}
            CallNews::Talks => {
                if c.talks.is_none() { self.teller.sounds.play(super::sounds::Cue::CallConnected); }
                (c.stage, c.since, c.talks) = (Stage::Talks, time, Some(time));
                if !c.group {
                    c.guests.iter_mut().for_each(|g| g.here = true);
                }
            }
            CallNews::Outside => (c.stage, c.since) = (Stage::Outside, time),
            CallNews::People(all) => {
                // A call with one person gets one of several people.
                c.group = true;
                if c.talks.is_some() {
                    let present = |id: &PersonId| c.guests.iter().any(|g| g.here && g.who == *id);
                    if all.iter().any(|(id, here)| *here && !present(id)) {
                        self.teller.sounds.play(super::sounds::Cue::ParticipantJoined);
                    } else if c.guests.iter().any(|g| g.here && !all.iter().any(|(id, here)| *here && *id == g.who)) {
                        self.teller.sounds.play(super::sounds::Cue::ParticipantLeft);
                    }
                }
                let mut old = std::mem::take(&mut c.guests);
                c.guests = all
                    .into_iter()
                    .map(|(who, here)| match old.iter().position(|g| g.who == who) {
                        Some(k) => Guest { here, ..old.swap_remove(k) },
                        None => Guest { who, here, ..Default::default() },
                    })
                    .collect();
                self.trash.extend(old.into_iter().filter_map(|g| g.film).map(|f| f.0));
            }
            CallNews::Muted(who, on) => c.guest(&who).muted = on,
            CallNews::Hand(who, on) => c.guest(&who).hand = on,
            CallNews::Cheer(who, e) => c.guest(&who).cheer = (!e.is_empty()).then_some((e, time)),
            CallNews::Picture(on) => {
                c.sees = on;
                if !on {
                    self.trash.extend(c.guests.iter_mut().filter_map(|g| g.film.take()).map(|f| f.0));
                }
            }
            CallNews::NoCamera => {
                c.camera = false;
                if let Some(g) = &mut c.gear {
                    g.camera(None, false);
                }
                self.trash.extend(c.me.take().map(|f| f.0));
                shell.say("They answered without video");
            }
            CallNews::Numbers(n) => c.numbers = Some(n),
            CallNews::Door { who, lead, shut } => (c.waiting, c.lead, c.shut) = (who, lead, shut),
            CallNews::Over(how) => {
                // Said before the stage changes, it is the time you talked.
                if matches!(how, How::Talked | How::Lost) && c.talks.is_some() {
                    c.long = c.says(time);
                }
                let (who, alone) = (c.who.clone(), !c.group && !c.who.is_empty());
                let words = match how {
                    How::Talked if alone => format!("{} ended the call", self.call_face(&who).3),
                    How::Talked => "Call ended".into(),
                    How::Lost => "Connection lost".into(),
                    How::You => String::new(),
                    How::Refused => "Declined".into(),
                    How::Busy => "On another call".into(),
                    How::Nobody => "No answer".into(),
                    How::Failed(why) => why,
                };
                self.call_over(ctx, words);
            }
        }
    }

    /// News for the call that is on, for tests.
    pub fn call_test(&mut self, ctx: &mut Context, shell: &mut Shell, what: CallNews) {
        let turn = self.line.turn;
        self.call_news(ctx, shell, turn, what);
    }

    /// Changes something in the call, here and for the others.
    pub(super) fn call_do(&mut self, what: CallDo) {
        let (camera, hd) = (self.voice.camera.clone(), self.line.hd);
        let Some(c) = &mut self.line.now else { return };
        match &what {
            CallDo::Mute(on) => {
                use super::sounds::Cue;
                if c.muted != *on { self.teller.sounds.play(if *on { Cue::MicOff } else { Cue::MicOn }); }
                c.muted = *on;
                if let Some(g) = &c.gear {
                    g.mute(*on);
                }
            }
            CallDo::Camera(on) => {
                use super::sounds::Cue;
                if c.camera != *on { self.teller.sounds.play(if *on { Cue::SwitchOn } else { Cue::SwitchOff }); }
                c.camera = *on;
                if let Some(g) = &mut c.gear {
                    g.camera(on.then_some(&camera), hd && !c.group);
                }
                if !on {
                    self.trash.extend(c.me.take().map(|f| f.0));
                }
            }
            CallDo::Hand(on) => c.hand = *on,
            CallDo::Door(on) => c.shut = *on,
            CallDo::Let(who, _) => c.waiting.retain(|w| w != who),
            _ => {}
        }
        let (n, turn) = (c.n, c.turn);
        self.ask_of(n, Ask::InCall { turn, what });
    }

    /// The window is minimized: the call gets small, and is seen before it
    /// hides in its notch.
    pub(super) fn call_shrinks(&mut self, ctx: &mut Context) {
        (self.line.small, self.line.cheers) = (true, false);
        self.line.until = ctx.time + LINGER;
        ctx.request_repaint();
    }

    // ----- every frame -----

    /// Rings here, or quietly while it rings at the others.
    pub(super) fn bells(&mut self, ctx: &mut Context, shell: &Shell) {
        let rings = self.ring_on() && self.teller.rules.sound && self.teller.rules.calls;
        let waits = self.line.now.as_ref().is_some_and(|c| matches!(c.stage, Stage::Dials | Stage::Rings));
        let want = if shell.testing || self.made_up {
            None
        } else if self.line.on() {
            // Somebody else calls meanwhile: that is only shown.
            waits.then_some(false)
        } else {
            rings.then_some(true)
        };
        match (&mut self.line.bell, want) {
            (Some((p, kind)), Some(w)) if *kind == w => {
                if p.over() {
                    p.seek(0.0);
                    p.go_on();
                }
            }
            (b, Some(w)) => *b = Some((Player::new(std::sync::Arc::new(gear::bell(w)), &self.voice.speaker, 0.0, 1.0, false), w)),
            (b, None) => *b = None,
        }
        // It rings again and again, also while nothing else moves.
        if self.line.bell.is_some() {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }

    /// Made-up people are called with nothing behind it.
    fn call_plays(&mut self, ctx: &mut Context, shell: &mut Shell) {
        let Some(c) = &self.line.now else { return };
        let (turn, t, group) = (c.turn, ctx.time - c.since, c.group);
        match c.stage {
            Stage::Dials if t > 0.9 => self.call_news(ctx, shell, turn, CallNews::Rings),
            Stage::Rings if t > 1.6 => {
                self.call_news(ctx, shell, turn, CallNews::Talks);
                if group {
                    let who = self.line.now.as_ref().map(|c| c.who.clone()).unwrap_or_default();
                    let mut all: Vec<PersonId> = self.chat_of(&who).map(|k| self.chats[k].members.clone()).unwrap_or_default();
                    if all.is_empty() {
                        all = self.line.now.as_ref().map(|c| c.guests.iter().map(|g| g.who.clone()).collect()).unwrap_or_default();
                    }
                    all.retain(|w| w != people::ME);
                    let last = all.len().saturating_sub(1);
                    self.call_news(ctx, shell, turn, CallNews::People(all.into_iter().enumerate().map(|(n, w)| (w, n < last || last == 0)).collect()));
                }
            }
            _ => {}
        }
    }

    /// The newest pictures become images.
    fn call_films(&mut self, ctx: &mut Context) {
        let made_up = self.made_up;
        let Some(c) = &mut self.line.now else { return };
        let mut new = Vec::new();
        let mut me = None;
        if let Some(g) = &c.gear {
            (new, me) = (g.seen(), g.me());
        } else if made_up && c.stage == Stage::Talks {
            // Whoever is first, and one more in a group.
            if c.sees {
                let t = ctx.time as f32;
                let two = if c.group { 2 } else { 1 };
                new.extend(c.guests.iter().take(two).enumerate().map(|(n, g)| (g.who.clone(), super::round::made_face(t + n as f32 * 1.7, 240))));
                ctx.request_repaint();
            }
            me = c.camera.then(|| super::round::made_face(ctx.time as f32 + 4.0, 240));
        } else if made_up && c.camera {
            me = Some(super::round::made_face(ctx.time as f32 + 4.0, 240));
        }
        for (who, p) in new {
            clips::put(ctx, &mut c.guest(&who).film, p);
        }
        if let Some(p) = me.filter(|_| c.camera) {
            clips::put(ctx, &mut c.me, p);
        }
    }

    pub(super) fn calling(&mut self, ctx: &mut Context, shell: &mut Shell) {
        self.line.jobs.done();
        self.bells(ctx, shell);
        if self.made_up {
            self.call_plays(ctx, shell);
        }
        self.call_films(ctx);
        let Some(c) = &mut self.line.now else {
            self.line.panel.on = false;
            return;
        };
        if let Some(e) = c.gear.as_ref().and_then(Gear::problem) {
            shell.say(e);
        }
        // Loud comes at once and goes slowly, like a breath.
        let loud = match &c.gear {
            Some(g) => g.loud(),
            None if c.stage == Stage::Talks => (0.0, (0.45 + 0.4 * (ctx.time as f32 * 5.0).sin()) * (0.5 + 0.5 * (ctx.time as f32 * 0.9).sin())),
            None => (0.0, 0.0),
        };
        for (b, l) in c.breath.iter_mut().zip([loud.0, loud.1]) {
            let speed = if l > *b { 18.0 } else { 5.0 };
            *b += (l - *b) * (1.0 - (-ctx.dt * speed).exp());
        }
        let over = matches!(c.stage, Stage::Over(_));
        if matches!(c.stage, Stage::Dials | Stage::Rings | Stage::Outside) {
            self.line.until = self.line.until.max(ctx.time + 0.8);
        }
        if over && ctx.time - c.since >= BYE {
            self.line.panel.close();
            self.line.small = false;
        } else if over && ctx.time - c.since < DUSK {
            ctx.request_repaint();
        } else if c.breath[0].max(c.breath[1]) > 0.02 {
            ctx.request_repaint();
        } else {
            // The clock goes on.
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        let gone = over && ctx.time - c.since >= BYE;
        // Where something else opens at the right, it gets out of the way.
        let small = (self.lock.on || self.side.up.is_some() || self.line.small || self.sheets.right.on() || self.pick.panel.on || self.list.on()) && !gone;
        let room = shell.room(ctx);
        let spot = Rect::from_center_size(vec2(room.center().x, room.min.y + 47.0), SMALL);
        let mut act = Act::No;
        self.line.panel.free = true;
        if small || gone {
            if self.line.panel.on {
                self.line.panel.toward(spot);
                self.line.panel.close();
            }
        } else if !self.line.panel.on {
            self.line.panel.open(spot);
        }
        let there = self.call_large(ctx, shell, room, &mut act);
        self.call_small(ctx, shell, spot, small, &mut act);
        if gone && !there && self.line.t.value < 0.01 {
            self.call_forget();
            self.dirty = true;
            return;
        }
        let Some(c) = &self.line.now else { return };
        match act {
            Act::No => {}
            Act::Mute => self.call_do(CallDo::Mute(!c.muted)),
            Act::Camera => self.call_do(CallDo::Camera(!c.camera)),
            Act::Hand => self.call_do(CallDo::Hand(!c.hand)),
            Act::Cheers => self.line.cheers = !self.line.cheers,
            Act::Cheer(e) => {
                self.line.cheers = false;
                self.call_do(CallDo::Cheer(e.into()));
                if let Some(c) = &mut self.line.now {
                    c.cheer = Some((e.into(), ctx.time));
                }
            }
            Act::People => {
                self.page_open(Page::Bring, spot);
                ctx.request_repaint();
            }
            Act::Small => {
                self.line.small = true;
                // It is seen before it hides, so everybody knows where it is.
                self.line.until = ctx.time + LINGER;
            }
            Act::Large if self.side.up.is_some() => {
                self.pick_up(ctx, shell);
                self.line.small = self.lock.on;
            }
            Act::Large if self.lock.on => {}
            Act::Large => {
                self.line.small = false;
                // What stands in its place goes.
                self.sheets.right.close();
                self.pick.panel.close();
                self.list.close();
                self.dirty = true;
            }
            Act::Full => self.line.full = !self.line.full,
            Act::End => {
                if self.line.on() {
                    self.call_end(ctx);
                } else if let Some(c) = &mut self.line.now {
                    c.since = ctx.time - BYE;
                }
            }
            Act::Let(who, yes) => self.call_do(CallDo::Let(who, yes)),
        }
    }

    /// The color, letter, picture and name of somebody, also of another
    /// account.
    fn call_face(&self, who: &str) -> (Color, String, Option<ImageId>, String) {
        let c = self.line.now.as_ref();
        if c.is_some_and(|c| c.n == self.office.now) && !who.is_empty() {
            let (color, letter, image) = self.look_of(who);
            return (color, letter, image, self.title_of(who));
        }
        let name = c.map(|c| c.name.clone()).unwrap_or_default();
        (self.color(who), name.chars().next().unwrap_or('?').to_uppercase().to_string(), None, name)
    }

    fn call_large(&mut self, ctx: &mut Context, shell: &mut Shell, room: Rect, act: &mut Act) -> bool {
        let Some(c) = &self.line.now else { return false };
        let time = ctx.time;
        // The sheet takes the shape of what it shows.
        let films = c.guests.iter().filter(|g| g.film.is_some()).count();
        let alone = (!c.group).then(|| c.guests.first().and_then(|g| g.film).or(c.me)).flatten();
        // Keep the expanded call below the window buttons, including after a drag.
        let center = room.center();
        let mut room = room;
        let padding = if shell.side() { 60.0 } else { 24.0 };
        if !shell.side() && (alone.is_some() || c.group || self.line.full) {
            room.min.y += TOP - 12.0;
        }
        let size = if let Some(film) = alone {
            // Also where it fills the window it has the shape of the picture.
            let most = if self.line.full { room.size() - Vec2::splat(24.0) } else { vec2((room.width() - 40.0).min(980.0), (room.height() - padding).min(680.0)) };
            let s = contain(shape_of(film), Rect::from_min_size(Vec2::ZERO, most)).size();
            vec2(s.x.max(290.0), s.y.max(most.y.min(280.0)))
        } else if self.line.full {
            room.size() - Vec2::splat(24.0)
        } else if c.group && (films > 0 || c.me.is_some() || c.guests.len() > 2) {
            if films > 0 { vec2((room.width() - 40.0).min(860.0), (room.height() - padding).min(600.0)) } else { vec2((room.width() - 40.0).min(600.0), (room.height() - padding).min(500.0)) }
        } else {
            vec2(if c.group { 400.0 } else { 330.0 }, 420.0f32.min(room.height() - 30.0))
        };
        let half = size * 0.5 + Vec2::splat(12.0);
        let inside = |p: Vec2| vec2(p.x.clamp(room.min.x + half.x, (room.max.x - half.x).max(room.min.x + half.x)), p.y.clamp(room.min.y + half.y, (room.max.y - half.y).max(room.min.y + half.y)));
        let at = if self.line.full { room.center() } else { inside(center + self.line.moved) };
        self.line.moved = if self.line.full { self.line.moved } else { at - center };
        let target = Rect::from_center_size(at, size);

        let mut panel = std::mem::take(&mut self.line.panel);
        // Under your hand nothing trails behind, neither glass nor picture.
        if let Some(from) = self.line.held.take().filter(|_| !self.line.full) {
            panel.carry(at - from);
        }
        let (mut drag, mut held) = (Vec2::ZERO, false);
        let there = panel.show(ctx, shell, "call", target, true, |ui, _| {
            let Some(c) = &self.line.now else { return };
            let all = ui.max_rect.expand(22.0);
            let grip = ui.interact(Id::new("call grip"), all, Sense::Drag);
            (drag, held) = (grip.delta, grip.held);
            let (_, _, _, name) = self.call_face(&c.who);
            let name = if c.who.is_empty() { c.name.clone() } else { name };
            let over = matches!(c.stage, Stage::Over(_));
            let dusk = c.dusk(time);
            let foot = all.max.y - 48.0;
            let numbers = if self.line.details && !over && (films > 0 || c.me.is_some()) { c.details() } else { Vec::new() };
            if let Some(film) = alone {
                // It fills the glass while that is still on its way.
                self.call_picture(ui, ui.clip.expand(1.0), all.size(), film, if numbers.is_empty() { 84.0 } else { 124.0 });
            } else if c.group && !c.guests.is_empty() {
                self.call_tiles(ui, Rect { min: vec2(all.min.x + 16.0, all.min.y + if numbers.is_empty() { 62.0 } else { 96.0 }), max: vec2(all.max.x - 16.0, foot - 44.0) });
            } else {
                self.call_drop(ui, all, all.min.y + 146.0, &name);
            }
            // The name stands above a picture or many, and below one drop.
            let says = c.says(time);
            let above = alone.is_some() || (c.group && !c.guests.is_empty());
            if above {
                let room = all.width() - 130.0;
                let a = fit(ui, &name, &TextStyle::new(15.0).weight(Weight::Semibold), room);
                let b = fit(ui, &says, &TextStyle::new(12.5), room);
                let mut p = ui.painter();
                p.text(all.min + vec2(20.0, 13.0), &a, Color::white(1.0 - dusk));
                p.text(all.min + vec2(20.0, 33.0), &b, Color::white(0.82 * (1.0 - dusk)));
                // Both directions below it, if somebody wants to know.
                for (k, line) in numbers.iter().enumerate() {
                    let at = all.min + vec2(20.0, 54.0 + 17.0 * k as f32);
                    let l = fit(ui, line, &TextStyle::new(11.5), all.width() - 40.0);
                    ui.painter().text(at, &l, Color::white(0.82));
                    if let Some(n) = ui.access(Id::new(("call numbers", k)), Role::Label, Rect::from_min_size(at, l.size)) {
                        n.label(line.clone());
                    }
                }
            }
            if let Some(n) = ui.access(Id::new("call says"), Role::Label, all) {
                n.label(if c.long.is_empty() { format!("{name}, {says}") } else { says.clone() });
            }
            let (clear, white) = (Color::TRANSPARENT, Color::WHITE);
            let top = all.min.y + 28.0;
            if !over && tap(ui, Id::new("call small"), vec2(all.max.x - 28.0, top), 36.0, Icon::Shrink, "Make the call small", clear, white) {
                *act = Act::Small;
            }
            if above && !over && tap(ui, Id::new("call full"), vec2(all.max.x - 64.0, top), 36.0, Icon::Grow, if self.line.full { "Normal size" } else { "Fill the window" }, clear, white) {
                *act = Act::Full;
            }
            // Your own picture, in the corner above the buttons.
            if let Some((i, (w, h))) = c.me.filter(|_| alone.is_some_and(|a| Some(a.0) != c.me.map(|m| m.0))) {
                let s = vec2(118.0, 118.0 * h as f32 / w.max(1) as f32);
                let r = Rect::from_min_size(vec2(all.max.x - 16.0 - s.x, foot - 40.0 - s.y), s);
                let mut p = ui.painter();
                p.shadow(r, 16.0, 14.0, Color::black(0.35));
                p.image(r, 16.0, i, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
                p.stroke(r, 16.0, 1.5, Color::white(0.55));
            }
            if let Some((e, since)) = &c.cheer {
                floats(ui, e, vec2(all.center().x, foot - 60.0), time - since);
            }
            // The last picture stands still: it goes out of focus and dark, so
            // nobody takes it for a call that hangs.
            if above && dusk > 0.0 {
                let r = all.shrink(1.0);
                ui.painter().blur(r, 29.0, 22.0 * dusk);
                ui.painter().fill(r, 29.0, Color::black(0.5 * dusk));
                let old = ui.opacity;
                ui.opacity *= dusk;
                self.call_drop(ui, all, all.center().y - 38.0, &name);
                ui.opacity = old;
            }
            if !over {
                self.call_door(ui, vec2(all.center().x, foot - 56.0), all.width() - 40.0, act);
                self.call_buttons(ui, vec2(all.center().x, foot), act);
            }
        });
        self.line.panel = panel;
        self.line.held = held.then_some(at);
        if drag != Vec2::ZERO && !self.line.full {
            self.line.moved += drag;
            ctx.request_repaint();
        }
        there
    }

    /// One picture that fills the sheet, darker where words are.
    fn call_picture(&self, ui: &mut Ui, all: Rect, goal: Vec2, film: (ImageId, (u32, u32)), top: f32) {
        let r = all.shrink(1.0);
        let mut p = ui.painter();
        whole(&mut p, r, goal, 29.0, film.0, shape_of(film));
        let up = vec2(0.0, 1.0);
        let (dark, clear) = (Color::black(0.55), Color::black(0.0));
        let m = p.add_mask(r, 29.0, false, Feather::default());
        p.with_mask(m, |p| {
            p.gradient(Rect { min: r.min, max: vec2(r.max.x, r.min.y + top) }, 0.0, dark, clear, up);
            p.gradient(Rect { min: vec2(r.min.x, r.max.y - 120.0), max: r.max }, 0.0, clear, dark, up);
        });
    }

    /// One drop that breathes with the voice, the name below it.
    fn call_drop(&self, ui: &mut Ui, all: Rect, y: f32, name: &str) {
        let Some(c) = &self.line.now else { return };
        let time = ui.ctx.time;
        let mid = vec2(all.center().x, y);
        let faces: Vec<PersonId> = if c.who.is_empty() || c.group { Vec::new() } else { vec![c.who.clone()] };
        let (color, letter, image) = match faces.first() {
            Some(w) => {
                let f = self.call_face(w);
                (f.0, f.1, f.2)
            }
            None if !c.who.is_empty() => {
                let f = self.call_face(&c.who);
                (f.0, f.1, f.2)
            }
            None => (MILK, String::new(), None),
        };
        // Rings on the water while it rings.
        if matches!(c.stage, Stage::Dials | Stage::Rings) {
            for n in 0..3 {
                let t = ((time - c.since) as f32 * 0.42 + n as f32 / 3.0).fract();
                let d = 116.0 + 110.0 * t;
                let ease = (t * 6.0).min(1.0) * (1.0 - t).powi(2);
                ui.painter().stroke(Rect::from_center_size(mid, Vec2::splat(d)), Corner::Capsule, 2.0, Color::white(0.5 * ease));
            }
            ui.ctx.request_repaint();
        }
        halo(ui, mid, 116.0, c.breath[1], color);
        face(ui, Rect::from_center_size(mid, Vec2::splat(116.0)), color, &letter, image, 1.0);
        if c.who.is_empty() {
            ui.painter().icon(mid, 46.0, Icon::Phone, INK);
        }
        let muted = c.guests.first().is_some_and(|g| g.muted) && !c.group;
        if muted {
            let at = mid + vec2(42.0, 42.0);
            let mut p = ui.painter();
            p.fill(Rect::from_center_size(at, Vec2::splat(30.0)), Corner::Capsule, DARK);
            p.icon(at, 17.0, Icon::MicOff, Color::WHITE);
        }
        let w = all.width() - 48.0;
        // After a talk it says who ended it, and below that how long it was.
        let (name, says) = match &c.stage {
            Stage::Over(why) if !c.long.is_empty() => (why.as_str(), c.long.clone()),
            _ if muted && c.stage == Stage::Talks => (name, format!("{}, muted", c.says(time))),
            _ => (name, c.says(time)),
        };
        let a = fit(ui, name, &TextStyle::new(21.0).weight(Weight::Semibold), w);
        let b = ui.layout_text(&says, &TextStyle::new(14.0).wrap(w).align(TextAlign::Center));
        let mut p = ui.painter();
        p.text(vec2(all.center().x - a.size.x * 0.5, mid.y + 82.0), &a, Color::WHITE);
        p.text(vec2(all.center().x - b.size.x * 0.5, mid.y + 113.0), &b, Color::white(0.8));
    }

    /// Everybody in a call of several people, each on a tile.
    fn call_tiles(&self, ui: &mut Ui, area: Rect) {
        let Some(c) = &self.line.now else { return };
        let time = ui.ctx.time;
        let own = c.me.is_some() as usize;
        // Those who are there come first.
        let mut order: Vec<usize> = (0..c.guests.len()).collect();
        order.sort_by_key(|k| (!c.guests[*k].here, c.guests[*k].film.is_none()));
        let shapes: Vec<f32> = order.iter().map(|k| c.guests[*k].film).take(16 - own).chain(c.me.map(Some)).map(|f| f.map_or(TILE, shape_of)).collect();
        let tiles = grid(&shapes, area);
        for (r, k) in tiles.iter().zip(order) {
            let g = &c.guests[k];
            let id = Id::new(("in call", &g.who));
            // They glide to their new places, and into their new shapes.
            let r = glide(ui.ctx, id, *r);
            let (color, letter, image, name) = self.call_face(&g.who);
            let seen = ui.ctx.animate_bool(id.with("here"), g.here, Tuning::SMOOTH) * 0.6 + 0.4;
            self.call_tile(ui, r, &name, color, &letter, image, g.film, seen, if g.here { "" } else { "not joined yet" }, g.muted, g.hand);
            if let Some((e, since)) = &g.cheer {
                floats(ui, e, vec2(r.center().x, r.center().y), time - since);
            }
        }
        if let (Some(film), Some(r)) = (c.me, tiles.get(c.guests.len().min(16 - own))) {
            let r = glide(ui.ctx, Id::new("you in the call"), *r);
            self.call_tile(ui, r, "You", MILK, "", None, Some(film), 1.0, "", c.muted, c.hand);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn call_tile(&self, ui: &mut Ui, r: Rect, name: &str, color: Color, letter: &str, image: Option<ImageId>, film: Film, seen: f32, note: &str, muted: bool, hand: bool) {
        let old = ui.opacity;
        ui.opacity *= seen;
        let text = if note.is_empty() { name.to_string() } else { format!("{name}, {note}") };
        if let Some((i, (w, h))) = film {
            let mut p = ui.painter();
            // The tile has the shape of the picture, or is on its way to it.
            p.image(r, 18.0, i, cover(w as f32 / h.max(1) as f32, r), Color::WHITE);
            let m = p.add_mask(r, 18.0, false, Feather::default());
            p.with_mask(m, |p| p.gradient(Rect { min: vec2(r.min.x, r.max.y - 46.0), max: r.max }, 0.0, Color::black(0.0), Color::black(0.55), vec2(0.0, 1.0)));
            let l = fit(ui, &text, &TextStyle::new(12.5).weight(Weight::Semibold), r.width() - 24.0 - if muted { 22.0 } else { 0.0 });
            ui.painter().text(vec2(r.min.x + 12.0, r.max.y - 25.0), &l, Color::WHITE);
            if muted {
                ui.painter().icon(vec2(r.max.x - 18.0, r.max.y - 17.0), 15.0, Icon::MicOff, Color::WHITE);
            }
        } else {
            let d = (r.width() - 24.0).min(r.height() - 44.0).clamp(28.0, 104.0);
            let at = vec2(r.center().x, r.center().y - 12.0);
            face(ui, Rect::from_center_size(at, Vec2::splat(d)), color, letter, image, 1.0);
            let l = fit(ui, &text, &TextStyle::new(12.5).weight(Weight::Semibold), r.width() - 8.0 - if muted { 20.0 } else { 0.0 });
            let left = r.center().x - (l.size.x + if muted { 18.0 } else { 0.0 }) * 0.5;
            let mut p = ui.painter();
            p.text(vec2(left, at.y + d * 0.5 + 8.0), &l, Color::WHITE);
            if muted {
                p.icon(vec2(left + l.size.x + 11.0, at.y + d * 0.5 + 16.0), 14.0, Icon::MicOff, Color::WHITE);
            }
        }
        let up = ui.ctx.animate_bool(Id::new(("hand up", name)), hand, Tuning::SNAP);
        if up > 0.01 {
            let at = if film.is_some() { r.min + Vec2::splat(22.0) } else { vec2(r.center().x + 34.0, r.center().y - 44.0) };
            let mut p = ui.painter();
            p.fill(Rect::from_center_size(at, Vec2::splat(30.0 * up)), Corner::Capsule, MILK);
            p.icon(at, 17.0 * up, Icon::Hand, INK);
        }
        ui.opacity = old;
        if let Some(n) = ui.access(Id::new(("tile", name)), Role::Label, r) {
            n.label(format!("{text}{}{}", if muted { ", muted" } else { "" }, if hand { ", hand raised" } else { "" }));
        }
    }

    /// Whoever waits outside, one after the other.
    fn call_door(&self, ui: &mut Ui, at: Vec2, room: f32, act: &mut Act) {
        let Some(c) = &self.line.now else { return };
        let Some(who) = c.waiting.first().filter(|_| c.lead) else { return };
        let name = self.title_of(who);
        let r = Rect::from_center_size(at, vec2(room.min(340.0), 44.0));
        ui.painter().fill(r, Corner::Capsule, DOOR);
        let l = fit(ui, &format!("{name} wants to join"), &TextStyle::new(13.0), r.width() - 106.0);
        ui.painter().text(vec2(r.min.x + 18.0, r.center().y - l.size.y * 0.5), &l, Color::WHITE);
        if tap(ui, Id::new("not in"), vec2(r.max.x - 62.0, r.center().y), 34.0, Icon::Close, &format!("Decline {name}"), Color::white(0.16), Color::WHITE) {
            *act = Act::Let(who.clone(), false);
        }
        if tap(ui, Id::new("let in"), vec2(r.max.x - 23.0, r.center().y), 34.0, Icon::Check, &format!("Let {name} join"), MILK, INK) {
            *act = Act::Let(who.clone(), true);
        }
    }

    fn call_buttons(&self, ui: &mut Ui, mid: Vec2, act: &mut Act) {
        let Some(c) = &self.line.now else { return };
        let plate = |on: bool| if on { (MILK, INK) } else { (Color::white(0.18), Color::WHITE) };
        let mut all = vec![
            (if c.muted { Icon::MicOff } else { Icon::Mic }, if c.muted { "Unmute yourself" } else { "Mute yourself" }, plate(c.muted), Act::Mute),
            (if c.camera { Icon::Video } else { Icon::VideoOff }, if c.camera { "Turn camera off" } else { "Turn camera on" }, plate(c.camera), Act::Camera),
        ];
        if c.stage == Stage::Talks {
            if c.group {
                all.push((Icon::Hand, if c.hand { "Lower hand" } else { "Raise hand" }, plate(c.hand), Act::Hand));
                all.push((Icon::Smile, "Send an emoji", plate(self.line.cheers), Act::Cheers));
            }
            all.push((Icon::Plus, "People in this call", plate(false), Act::People));
        }
        all.push((Icon::Hang, "Hang up", (RED, Color::WHITE), Act::End));
        let step = 60.0;
        let left = mid.x - step * (all.len() - 1) as f32 * 0.5;
        for (k, (icon, name, (back, ink), what)) in all.into_iter().enumerate() {
            let id = Id::new(("call", name.len(), k));
            let x = ui.ctx.animate(Id::new(("call at", std::mem::discriminant(&what))), left + step * k as f32 - mid.x, Tuning::SMOOTH);
            if tap(ui, id, vec2(mid.x + x, mid.y), 48.0, icon, name, back, ink) {
                *act = what;
            }
        }
        let t = ui.ctx.animate_bool(Id::new("cheers"), self.line.cheers, Tuning::new(0.3, 0.8));
        if t > 0.01 {
            let r = Rect::from_center_size(vec2(mid.x, mid.y - 56.0), vec2(292.0, 50.0) * (0.7 + 0.3 * t));
            let old = ui.opacity;
            ui.opacity *= t.min(1.0);
            ui.painter().fill(r, Corner::Capsule, Color::black(0.55));
            for (n, e) in CHEERS.into_iter().enumerate() {
                let at = vec2(r.min.x + 28.0 + (r.width() - 56.0) / 5.0 * n as f32, r.center().y);
                let id = Id::new(("cheer", n));
                let hit = Rect::from_center_size(at, Vec2::splat(42.0));
                let p = ui.interact(id, hit, Sense::Click);
                ui.ctx.focusable(id);
                if let Some(a) = ui.access(id, Role::Button, hit) {
                    a.label(format!("Send {e}"));
                }
                if p.hovered {
                    ui.ctx.cursor = Cursor::Pointer;
                }
                let up = ui.ctx.animate_bool(id.with("up"), p.hovered, Tuning::SNAP);
                let l = ui.layout_text(e, &TextStyle::new(40.0));
                ui.painter().text_centered(hit, &l, Color::WHITE, (24.0 + 7.0 * up) / 40.0);
                if p.clicked && self.line.cheers {
                    *act = Act::Cheer(e);
                }
            }
            ui.opacity = old;
        }
    }

    /// Small at the top: who, how long, mute and hang up.
    fn call_small(&mut self, ctx: &mut Context, shell: &mut Shell, spot: Rect, on: bool, act: &mut Act) {
        let tuning = if on { Tuning::new(0.44, 0.82) } else { Tuning::new(0.22, 1.0) };
        if self.line.t.step(on as u8 as f32, ctx.tuning(tuning), ctx.dt * shell.pace) {
            ctx.request_repaint();
        }
        let t = self.line.t.value;
        if t < 0.004 {
            self.line.place = None;
            return;
        }
        let time = ctx.time;
        let edge = if shell.side() { ctx.screen } else { shell.sheet_at };
        // The window went from under it, or is there again: it glides over.
        let c = spot.center();
        let place = self.line.place.get_or_insert((Spring::new(c.x), Spring::new(c.y)));
        let (go, dt) = (ctx.tuning(Tuning::new(0.42, 0.86)), ctx.dt * shell.pace);
        if place.0.step(c.x, go, dt) | place.1.step(c.y, go, dt) {
            ctx.request_repaint();
        }
        let off = vec2(place.0.value, place.1.value) - c;
        let (edge, spot) = (edge.translate(off), spot.translate(off));
        // Out of the way it is a notch in the edge, and drops down to be used.
        let out = self.notch_out(ctx, shell, edge, spot, on);
        let o = self.line.out.value;
        let rest = Rect::from_min_size(vec2(spot.center().x - NOTCH.x * 0.5, edge.min.y - HIDDEN), NOTCH + vec2(0.0, HIDDEN));
        let Some(c) = &self.line.now else { return };
        let come = smoothstep(0.0, 1.0, t) + (t - 1.0).max(0.0);
        let size = vec2(lerp(rest.width(), SMALL.x, o) * lerp(0.4, 1.0, come), lerp(rest.height(), SMALL.y, o));
        let r = Rect::from_center_size(vec2(spot.center().x, lerp(rest.center().y, spot.center().y, o) - (1.0 - t) * 60.0), size);
        let id = Id::new("small call");
        let layer = ctx.layer(id, Order::Window);
        let mut m = shell.tune.control();
        m.blur += 5.0;
        let tint = Some(DARK.alpha(0.72));
        // It hangs on the edge like water, and lets go on its way down.
        let neck = glass_kit::shell::brim(edge, r.center().x, r.width());
        let shapes = vec![GlassShape::new(r, Corner::Radius(lerp(16.0, SMALL.y * 0.5, o).min(r.height() * 0.5))).tint(tint), neck.tint(tint).join(18.0)];
        let mut g = Glass::group(shapes, m).presence(smoothstep(0.0, 0.3, t));
        g.each = true;
        ctx.prepare_glass(id, &mut g, false);
        ctx.painter(layer, edge).glass(&g);
        let mut ui = Ui::new(ctx, layer, id.with("ui"), r);
        ui.surface = Surface::Glass { dark: 1.0 };
        ui.clip = r.shrink(1.0).intersect(edge);
        ui.enabled = on;
        let ready = o > 0.6;
        let hit = ui.interact(id.with("larger"), r, Sense::Click);
        ui.ctx.focusable(id.with("larger"));
        if let Some(n) = ui.access(id.with("larger"), Role::Button, r.intersect(edge)) {
            n.label(if ready { "Make the call large" } else { "Show the call" });
        }
        if hit.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        let over = matches!(c.stage, Stage::Over(_));
        if hit.clicked && !over {
            if ready {
                *act = Act::Large;
            } else {
                self.line.until = time + LINGER;
                self.line.asked = true;
                ui.ctx.request_repaint();
            }
        }
        if out != ready {
            ui.ctx.request_repaint();
        }
        let whole = ui.opacity;
        if o < 0.5 {
            ui.opacity = whole * (1.0 - o * 2.2).clamp(0.0, 1.0) * smoothstep(0.5, 1.0, t);
            self.notch_face(&mut ui, r);
            return;
        }
        let (color, letter, image, name) = self.call_face(&c.who);
        // Nobody is shown while the app is locked.
        let hide = self.lock.on;
        let name = if hide { "Call".into() } else if c.who.is_empty() { c.name.clone() } else { name };
        let f = Rect::from_center_size(vec2(r.min.x + 31.0, r.center().y), Vec2::splat(44.0));
        ui.opacity = whole * ((o - 0.5) * 3.0).clamp(0.0, 1.0);
        halo(&mut ui, f.center(), 44.0, c.breath[1] * 0.6, color);
        match c.guests.iter().find_map(|g| g.film).filter(|_| !hide) {
            Some((i, (w, h))) => ui.painter().image(f, Corner::Capsule, i, cover(w as f32 / h.max(1) as f32, f), Color::WHITE),
            None if hide || c.who.is_empty() => {
                ui.painter().fill(f, Corner::Capsule, MILK);
                ui.painter().icon(f.center(), 20.0, Icon::Phone, INK);
            }
            None => face(&mut ui, f, color, &letter, image, 1.0),
        }
        ui.opacity = smoothstep(0.55, 1.0, t) * ((o - 0.6) * 3.0).clamp(0.0, 1.0);
        ui.enabled = on && ready;
        // Once it is over there is nothing to press, so the words have room.
        let room = SMALL.x - 66.0 - if over { 22.0 } else { 104.0 };
        let (name, says) = match &c.stage {
            Stage::Over(why) if !c.long.is_empty() => (if hide { "Call ended".into() } else { why.clone() }, c.long.clone()),
            _ => (name, c.says(ui.ctx.time)),
        };
        let a = fit(&mut ui, &name, &TextStyle::new(14.5).weight(Weight::Semibold), room);
        let b = fit(&mut ui, &says, &TextStyle::new(12.5), room);
        let mut p = ui.painter();
        p.text(vec2(f.max.x + 12.0, r.center().y - 18.0), &a, Color::WHITE);
        p.text(vec2(f.max.x + 12.0, r.center().y + 2.0), &b, Color::white(0.78));
        if over {
            if let Some(n) = ui.access(id.with("says"), Role::Label, r.intersect(edge)) {
                n.label(format!("{name}, {says}"));
            }
            return;
        }
        let at = vec2(r.max.x - 31.0, r.center().y);
        if tap(&mut ui, id.with("end"), at, 40.0, Icon::Hang, "Hang up", RED, Color::WHITE) {
            *act = Act::End;
        }
        let (back, ink) = if c.muted { (MILK, INK) } else { (Color::white(0.16), Color::WHITE) };
        if tap(&mut ui, id.with("mute"), at - vec2(47.0, 0.0), 40.0, if c.muted { Icon::MicOff } else { Icon::Mic }, if c.muted { "Unmute yourself" } else { "Mute yourself" }, back, ink) {
            *act = Act::Mute;
        }
    }

    /// Whether the small call is out, or only its notch in the edge: it comes
    /// out under the mouse or at a click, and when something happens.
    fn notch_out(&mut self, ctx: &mut Context, shell: &Shell, edge: Rect, spot: Rect, on: bool) -> bool {
        let Some(c) = &self.line.now else { return false };
        let o = self.line.out.value;
        let over = matches!(c.stage, Stage::Over(_));
        // The whole way between the edge and it, so it never flees from the mouse.
        let half = lerp(NOTCH.x, SMALL.x, o.clamp(0.0, 1.0)) * 0.5 + 6.0;
        let low = lerp(edge.min.y + NOTCH.y, spot.max.y, o.clamp(0.0, 1.0)) + 6.0;
        let zone = Rect { min: vec2(spot.center().x - half, edge.min.y), max: vec2(spot.center().x + half, low) };
        let here = on && ctx.input.pointer.is_some_and(|p| zone.contains(p));
        let asks = here && (self.line.asked || self.line.notch == Notch::Point);
        if asks {
            self.line.until = self.line.until.max(ctx.time + STAY);
        } else if ctx.time > self.line.until {
            self.line.asked = false;
        }
        let keys = ctx.shows_focus(Id::new("small call").with("larger"));
        let out = over || keys || ctx.time < self.line.until;
        if on && !over && ctx.time < self.line.until && !here {
            ctx.request_repaint_after(Duration::from_secs_f64(self.line.until - ctx.time + 0.01));
        }
        let tuning = if out { Tuning::new(0.40, 0.74) } else { Tuning::new(0.34, 0.88) };
        if self.line.out.step(out as u8 as f32, ctx.tuning(tuning), ctx.dt * shell.pace) {
            ctx.request_repaint();
        }
        out
    }

    /// What the notch says: who, how long, and whether you are heard.
    fn notch_face(&self, ui: &mut Ui, r: Rect) {
        let Some(c) = &self.line.now else { return };
        let y = r.max.y - NOTCH.y * 0.5;
        let (color, letter, image, _) = self.call_face(&c.who);
        let f = Rect::from_center_size(vec2(r.min.x + 17.0, y), Vec2::splat(20.0));
        if self.lock.on || c.who.is_empty() {
            ui.painter().icon(f.center(), 15.0, Icon::Phone, Color::WHITE);
        } else {
            face(ui, f, color, &letter, image, 1.0);
        }
        let says = c.says(ui.ctx.time);
        let l = fit(ui, &says, &TextStyle::new(12.5).weight(Weight::Semibold), r.width() - 66.0);
        ui.painter().text(vec2(r.center().x - l.size.x * 0.5, y - l.size.y * 0.5), &l, Color::WHITE);
        let at = vec2(r.max.x - 18.0, y);
        if c.muted {
            ui.painter().icon(at, 14.0, Icon::MicOff, Color::hex(0xff9a90));
            return;
        }
        // Three drops of water that rise with the voices.
        let t = ui.ctx.time as f32;
        let loud = c.breath[0].max(c.breath[1]).min(1.0);
        for n in 0..3 {
            let sway = 0.7 + 0.3 * (t * 9.0 + n as f32 * 2.1).sin();
            let h = 3.5 + 9.5 * loud * sway * if n == 1 { 1.0 } else { 0.7 };
            let at = at + vec2((n as f32 - 1.0) * 5.5, 0.0);
            ui.painter().fill(Rect::from_center_size(at, vec2(3.5, h)), Corner::Capsule, Color::white(0.92));
        }
    }

    // ----- pages -----

    /// Whom to call: some people, or everybody at an address.
    pub(super) fn dial_page(&mut self, ui: &mut Ui, shell: &mut Shell) {
        let count = self.sheets.picks.len();
        let home = Rect::from_center_size(ui.max_rect.center(), Vec2::splat(44.0));
        let mut call = None;
        let words = match count {
            0 => "Choose who to call".to_string(),
            1 => "Call".into(),
            n => format!("Call {n} people"),
        };
        if form::main(ui, &words, (1..=MOST).contains(&count)) {
            call = Some(false);
        }
        if (1..=MOST).contains(&count) && form::other(ui, "Call with video") {
            call = Some(true);
        }
        if let Some(video) = call {
            let who = std::mem::take(&mut self.sheets.picks);
            self.sheets.go = Some(Go::Close);
            let one = if who.len() == 1 { who[0].clone() } else { String::new() };
            self.call_begin(ui.ctx, shell, self.office.now, Dial::People(who.clone()), one, who.len() > 1, who, video, home);
            return;
        }
        if count > MOST {
            form::words(ui, &format!("At most {MOST} people can be called at once."));
        }
        self.choose_people(ui, &[]);
        form::head(ui, "Call link");
        for (video, name, about) in [(false, "Create a call link", "Anyone with the link can join"), (true, "Create a video call link", "")] {
            if form::row(ui, Id::new(("address", video)), form::Pic::Icon(if video { Icon::Video } else { Icon::Link }), name, about, form::End::No).clicked {
                self.call_link(ui.ctx, shell, video);
            }
        }
        let mut no = false;
        form::line(ui, "call address", &mut self.sheets.text, "https://call.whatsapp.com/…", &mut no);
        if !self.sheets.text.trim().is_empty() && form::main(ui, "Join this call", true) {
            let text = self.sheets.text.clone();
            match call_in(&text) {
                Some((video, url)) => {
                    self.sheets.go = Some(Go::Close);
                    self.call_begin(ui.ctx, shell, self.office.now, Dial::Address(url), String::new(), true, Vec::new(), video, home);
                }
                None => self.sheets.wrong = "That isn't a call link".into(),
            }
        }
    }

    pub(super) fn call_link(&mut self, ctx: &mut Context, shell: &mut Shell, video: bool) {
        self.line.wants = Some(video);
        if self.made_up {
            self.call_address(ctx, shell, Ok(format!("https://call.whatsapp.com/{}/MadeUpMadeUpMadeUp", if video { "video" } else { "voice" })));
        } else {
            self.ask(Ask::CallAddress { video });
        }
    }

    pub(super) fn call_address(&mut self, ctx: &mut Context, shell: &mut Shell, made: Result<String, String>) {
        let Some(_) = self.line.wants.take() else { return };
        match made {
            Ok(url) => {
                shell.say("Link copied. Send it to the people who should join.");
                self.sheets.text = url.clone();
                ctx.copy_text(url);
            }
            Err(e) => shell.say(e),
        }
    }

    /// Who is in the call, and who else should be.
    pub(super) fn bring_page(&mut self, ui: &mut Ui, shell: &mut Shell) {
        let Some(c) = &self.line.now else {
            self.sheets.go = Some(Go::Close);
            return;
        };
        let (address, lead, mut shut) = (c.address.clone(), c.lead, c.shut);
        let mut in_it: Vec<(PersonId, bool)> = c.guests.iter().map(|g| (g.who.clone(), g.here)).collect();
        in_it.sort_by_key(|g| !g.1);
        if !address.is_empty() && form::row(ui, Id::new("copy call"), form::Pic::Icon(Icon::Link), "Copy link", "Anyone with the link can join", form::End::No).clicked {
            ui.ctx.copy_text(address);
            shell.say("Link copied");
        }
        if lead && form::switch(ui, &mut shut, "Waiting room", "You approve everyone who joins") {
            self.call_do(CallDo::Door(shut));
        }
        let mut again = None;
        for (who, here) in &in_it {
            let r = self.face_row(ui, Id::new(("guest", who)), who, if *here { "In the call" } else { "Not in the call" }, if *here { form::End::No } else { form::End::Word("            ") });
            if !here && form::beside(ui, Id::new(("ring again", who)), r.rect, 0, Icon::Phone, &format!("Ring {} again", self.title_of(who))) {
                again = Some(who.clone());
            }
        }
        if let Some(who) = again {
            shell.say(format!("Ringing {}", self.title_of(&who)));
            self.call_do(CallDo::Invite(who));
        }
        form::head(ui, "Someone else");
        let count = self.sheets.picks.len();
        if form::main(ui, if count > 1 { "Ask them to join" } else { "Ask to join" }, count > 0 && in_it.len() + count <= MOST) {
            for who in std::mem::take(&mut self.sheets.picks) {
                if self.made_up
                    && let Some(c) = &mut self.line.now
                {
                    c.group = true;
                    c.guest(&who).here = false;
                }
                self.call_do(CallDo::Invite(who));
            }
            self.sheets.go = Some(Go::Close);
            return;
        }
        let not: Vec<PersonId> = in_it.into_iter().map(|g| g.0).collect();
        self.choose_people(ui, &not);
    }
}

/// Whether this is the address of a call: with video or not, and the address
/// alone.
pub fn call_in(text: &str) -> Option<(bool, String)> {
    for (part, video) in [("call.whatsapp.com/video/", true), ("call.whatsapp.com/voice/", false), ("call.whatsapp.com/audio/", false)] {
        if let Some(code) = super::about::code_in(text, part) {
            return Some((video, format!("https://{part}{code}")));
        }
    }
    None
}

/// A round face with a letter or a picture.
fn face(ui: &mut Ui, r: Rect, color: Color, letter: &str, image: Option<ImageId>, seen: f32) {
    let l = ui.layout_text(letter, &TextStyle::new(40.0).weight(Weight::Semibold));
    let mut p = ui.painter();
    p.opacity *= seen;
    match image {
        Some(i) => p.image(r, Corner::Capsule, i, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE),
        None => {
            p.fill(r, Corner::Capsule, color);
            p.text_centered(r, &l, INK, r.width() * 0.4 / 40.0);
        }
    }
}

/// What a voice does to the water around a drop.
fn halo(ui: &mut Ui, at: Vec2, d: f32, loud: f32, color: Color) {
    if loud < 0.02 {
        return;
    }
    let t = ui.ctx.time as f32;
    for (grow, seen, turn) in [(0.62, 0.16, 0.0), (0.34, 0.26, 2.0)] {
        // Never quite still, as water.
        let sway = 1.0 + 0.04 * (t * 3.1 + turn).sin();
        let s = d * (1.0 + grow * loud * sway);
        ui.painter().fill(Rect::from_center_size(at, Vec2::splat(s)), Corner::Capsule, color.alpha(seen));
    }
}

/// An emoji that rises and fades.
fn floats(ui: &mut Ui, e: &str, from: Vec2, t: f64) {
    let t = (t / FLOATS) as f32;
    if !(0.0..1.0).contains(&t) {
        return;
    }
    let l = ui.layout_text(e, &TextStyle::new(40.0));
    let up = 1.0 - (1.0 - t).powi(3);
    let at = from + vec2(9.0 * (t * TAU * 1.2).sin(), -70.0 * up);
    let size = 38.0 * smoothstep(0.0, 0.08, t);
    let mut p = ui.painter();
    p.opacity *= 1.0 - smoothstep(0.65, 1.0, t);
    p.text_centered(Rect::from_center_size(at, Vec2::splat(size)), &l, Color::WHITE, size / 40.0);
    ui.ctx.request_repaint();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_fill_the_sheet_and_never_overlap() {
        let area = rect(0.0, 0.0, 560.0, 380.0);
        for n in 1..=16 {
            // A shared screen, a phone held upright, and faces.
            let shapes: Vec<f32> = [1.78, 0.5625, TILE].into_iter().cycle().take(n).collect();
            let all = grid(&shapes, area);
            assert_eq!(all.len(), n);
            for (k, a) in all.iter().enumerate() {
                assert!(area.expand(0.5).contains(a.min) && area.expand(0.5).contains(a.max), "{n}: {a:?}");
                assert!(a.width() > 40.0 && a.height() > 70.0, "{n}: {a:?}");
                assert!((a.width() / a.height() - shapes[k]).abs() < 0.01, "{n}: {a:?}");
                for b in &all[k + 1..] {
                    assert!(a.max.x <= b.min.x + 0.5 || b.max.x <= a.min.x + 0.5 || a.max.y <= b.min.y + 0.5, "{n}");
                }
            }
        }
    }

    #[test]
    fn addresses_of_calls() {
        assert_eq!(call_in(" https://call.whatsapp.com/voice/AbCdEfGh123456?x=1 "), Some((false, "https://call.whatsapp.com/voice/AbCdEfGh123456".into())));
        assert_eq!(call_in("call.whatsapp.com/video/AbCdEfGh123456").map(|c| c.0), Some(true));
        assert_eq!(call_in("https://chat.whatsapp.com/AbCdEfGh123456"), None);
    }
}
