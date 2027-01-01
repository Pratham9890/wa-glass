//! The settings as water. The people drift aside, your own drop comes to the
//! middle, and four drops stand around it, each a small picture of how it is
//! set. One of them opens into a pool, where things are moved by hand instead
//! of ticked in a list. Five smaller ones below hold what is needed rarely.
//!
//! Places are in the units of the design, 712 by 440, and scaled to the window
//! by [`Map`]. What is in the pools is in `src/app/pond/`.

use glass_kit::prelude::*;
use glass_kit::rust_glass::paint::Feather;

use super::people::{INK, MILK};
use super::water::DARK;
use super::{Pools, tap};
use crate::model::Ask;

mod keep;
mod look;
mod see;
mod small;
mod tell;

/// The design.
const W: f32 = 712.0;
const H: f32 = 440.0;
/// The pool in it. In a real window it stands a little lower, below the
/// buttons of the window.
const POOL: Rect = Rect { min: vec2(40.0, 18.0), max: vec2(672.0, 354.0) };
const CORNER: f32 = 34.0;

/// The colors of the beads.
const LAGOON: Color = Color::hex(0x62d6d1);
const APRICOT: Color = Color::hex(0xffb36b);
const IRIS: Color = Color::hex(0xafa2ff);
const SKY: Color = Color::hex(0x86c4ff);
const CITRON: Color = Color::hex(0xe6e070);
const ROSE: Color = Color::hex(0xff93ab);
const LEAF: Color = Color::hex(0xb9d98a);
const SHELL: Color = Color::hex(0xf0c8ea);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Place {
    See,
    Tell,
    Look,
    Keep,
    You,
    Sound,
    Lock,
    Glass,
    Keys,
}

const ALL: [Place; 9] = [Place::See, Place::Tell, Place::Look, Place::Keep, Place::You, Place::Sound, Place::Lock, Place::Glass, Place::Keys];

impl Place {
    pub fn name(self) -> &'static str {
        match self {
            Place::See => "Who sees you",
            Place::Tell => "What reaches you",
            Place::Look => "How chats look",
            Place::Keep => "What this PC keeps",
            Place::You => "Your profile",
            Place::Sound => "Audio devices and camera",
            Place::Lock => "Password",
            Place::Glass => "The glass",
            Place::Keys => "Keys and updates",
        }
    }
    /// One of the four around you.
    fn large(self) -> bool {
        (self as usize) < 4
    }
    /// Its place around you.
    fn home(self) -> Vec2 {
        match self {
            Place::See => vec2(176.0, 128.0),
            Place::Tell => vec2(536.0, 128.0),
            Place::Look => vec2(176.0, 293.0),
            Place::Keep => vec2(536.0, 293.0),
            small => vec2(156.0 + 100.0 * (small as usize - 4) as f32, 402.0),
        }
    }
    fn icon(self) -> Icon {
        match self {
            Place::You => Icon::Pencil,
            Place::Sound => Icon::Mic,
            Place::Lock => Icon::Lock,
            Place::Glass => Icon::Drop,
            _ => Icon::Keyboard,
        }
    }
    /// What it is about, until something was moved.
    fn hint(self) -> &'static str {
        match self {
            Place::See => "Closer to you, fewer see it",
            Place::Tell => "What floats reaches you",
            Place::Look => "Pull the corner, drop in a color",
            Place::Keep => "",
            Place::You => "People you message can see this",
            Place::Sound => "Press one to test it. Nothing is recorded.",
            Place::Lock => "Lock the app and single chats",
            Place::Glass => "Drag a drop up or down",
            Place::Keys => "",
        }
    }
}

/// A number on its way somewhere.
#[derive(Clone, Copy)]
pub struct Glide {
    s: Spring,
    to: f32,
    t: Tuning,
}

impl Glide {
    const fn tuned(v: Spring, to: f32, response: f32, damping: f32) -> Self {
        Self { s: v, to, t: Tuning::new(response, damping) }
    }
    fn new(v: f32, response: f32, damping: f32) -> Self {
        Self::tuned(Spring::new(v), v, response, damping)
    }
    fn now(&self) -> f32 {
        self.s.value
    }
    /// It is there at once.
    fn set(&mut self, v: f32) {
        (self.s, self.to) = (Spring::new(v), v);
    }
    fn step(&mut self, ctx: &Context, dt: f32) -> bool {
        self.s.step_within(self.to, ctx.tuning(self.t), dt, 0.004)
    }
}

/// Something round: its middle, half its size, and how much it is pointed at.
#[derive(Clone, Copy)]
struct Bead {
    x: Glide,
    y: Glide,
    r: Glide,
    lit: Glide,
}

impl Bead {
    fn new(at: Vec2, response: f32, damping: f32) -> Self {
        Self { x: Glide::new(at.x, response, damping), y: Glide::new(at.y, response, damping), r: Glide::new(0.0, 0.42, 0.66), lit: Glide::new(0.0, 0.2, 1.0) }
    }
    fn at(&self) -> Vec2 {
        vec2(self.x.now(), self.y.now())
    }
    fn to(&mut self, p: Vec2) {
        (self.x.to, self.y.to) = (p.x, p.y);
    }
    fn put(&mut self, p: Vec2) {
        self.x.set(p.x);
        self.y.set(p.y);
    }
    fn step(&mut self, ctx: &Context, dt: f32) -> bool {
        self.x.step(ctx, dt) | self.y.step(ctx, dt) | self.r.step(ctx, dt) | self.lit.step(ctx, dt)
    }
}

/// From the design to the window.
#[derive(Clone, Copy, PartialEq)]
pub struct Map {
    s: f32,
    origin: Vec2,
    /// So much lower everything in the pool is.
    down: f32,
}

impl Map {
    fn new(body: Rect) -> Self {
        // An open pool goes from below the buttons down to the row of drops.
        let low = (body.height() - 72.0 - 34.0) / (POOL.height() + 28.0 + 19.0);
        let s = (body.width() / W).min(body.height() / H).min(low).min(2.0);
        let origin = body.center() - vec2(W, H) * 0.5 * s;
        Self { s, origin, down: ((body.min.y + 72.0 - origin.y) / s - POOL.min.y).max(0.0) }
    }
    fn at(&self, p: Vec2) -> Vec2 {
        self.origin + p * self.s
    }
    fn back(&self, p: Vec2) -> Vec2 {
        (p - self.origin) * (1.0 / self.s)
    }
    /// The row of drops below an open pool.
    fn row(&self) -> f32 {
        POOL.max.y + self.down + 28.0
    }
}

pub struct Pond {
    pub on: bool,
    pub page: Option<Place>,
    /// The page whose pool closes.
    last: Place,
    me: Bead,
    drops: [Bead; 9],
    /// Middle and size of the open pool.
    pool: [Glide; 4],
    /// How much of what is in it can be seen.
    seen: Glide,
    map: Option<Map>,
    /// What was set just now, in plain words.
    say: String,
    grab: Option<Grab>,
    see: see::See,
    tell: tell::Tell,
    look: look::Look,
    pub keep: keep::Keep,
    /// What is new in every version, and which one is looked at.
    news: Option<(Vec<crate::update::Release>, usize)>,
}

/// What is in your hand.
#[derive(Clone, Copy)]
struct Grab {
    id: Id,
    /// From the mouse to its middle.
    off: Vec2,
    from: Vec2,
    far: f32,
}

impl Default for Pond {
    fn default() -> Self {
        let mut me = Bead::new(Vec2::ZERO, 0.5, 0.76);
        me.r = Glide::new(0.0, 0.42, 0.7);
        let mut drop = Bead::new(Vec2::ZERO, 0.5, 0.78);
        drop.r = Glide::new(0.0, 0.42, 0.7);
        Self {
            on: false,
            page: None,
            last: Place::See,
            me,
            drops: [drop; 9],
            pool: [Glide::new(0.0, 0.42, 0.84), Glide::new(0.0, 0.42, 0.84), Glide::new(0.0, 0.46, 0.84), Glide::new(0.0, 0.5, 0.82)],
            seen: Glide::new(0.0, 0.24, 1.0),
            map: None,
            say: String::new(),
            grab: None,
            see: Default::default(),
            tell: Default::default(),
            look: Default::default(),
            keep: Default::default(),
            news: None,
        }
    }
}

impl Pond {
    /// Whether any of it can be seen.
    pub fn there(&self) -> bool {
        self.on || self.me.r.now() > 0.4 || self.pool[2].now() > 1.0 || self.drops.iter().any(|d| d.r.now() > 0.4)
    }

    /// Sends everything to where it belongs. `gear` is the button it comes
    /// from, in units of the design.
    fn aim(&mut self, map: Map, gear: Vec2) {
        let down = vec2(0.0, map.down);
        if !self.on {
            self.me.to(gear);
            self.me.r.to = 0.0;
            for d in &mut self.drops {
                d.to(gear);
                d.r.to = 0.0;
            }
        } else if let Some(page) = self.page {
            let see = page == Place::See;
            self.me.to(if see { see::MIDDLE + down } else { vec2(356.0, map.row()) });
            self.me.r.to = if see { 27.0 } else { 19.0 };
            let xs: &[f32] = match page {
                Place::See => &[196.0, 356.0, 516.0],
                p if p.large() => &[116.0, 236.0, 486.0],
                _ => &[96.0, 226.0, 486.0, 616.0],
            };
            let mut n = 0;
            for (p, d) in ALL.into_iter().zip(&mut self.drops) {
                if p == page {
                    // It is the pool now.
                    d.to(POOL.center() + down);
                    d.r.to = 0.0;
                } else if p.large() {
                    d.to(vec2(xs[n], map.row()));
                    d.r.to = 19.0;
                    n += 1;
                } else {
                    d.r.to = 0.0;
                }
            }
        } else {
            self.me.to(vec2(356.0, 216.0));
            self.me.r.to = 50.0;
            for (p, d) in ALL.into_iter().zip(&mut self.drops) {
                d.to(p.home());
                d.r.to = if p.large() { 56.0 } else { 17.0 };
            }
        }
        let goal = if self.on && self.page.is_some() {
            let c = POOL.center() + down;
            [c.x, c.y, POOL.width(), POOL.height()]
        } else if self.on {
            let (c, r) = (self.last.home(), self.drops[self.last as usize].r.to * 2.0);
            [c.x, c.y, r, r]
        } else {
            [gear.x, gear.y, 0.0, 0.0]
        };
        for (v, g) in self.pool.iter_mut().zip(goal) {
            v.to = g;
        }
        self.seen.to = (self.on && self.page.is_some()) as u8 as f32;
    }

    fn all(&mut self) -> impl Iterator<Item = &mut Glide> {
        let beads = std::iter::once(&mut self.me).chain(&mut self.drops).flat_map(|b| [&mut b.x, &mut b.y, &mut b.r, &mut b.lit]);
        beads.chain(&mut self.pool).chain(std::iter::once(&mut self.seen))
    }
}

/// What a hand did to something.
#[derive(Default)]
struct Touch {
    over: bool,
    /// Where it is while it is pulled, in points of the window.
    at: Option<Vec2>,
    /// Let go: `true` for a click that moved nothing.
    done: Option<bool>,
}

/// What the pools draw on.
struct Board<'a> {
    sounds: super::sounds::Sounds,
    ctx: &'a mut Context,
    layer: usize,
    map: Map,
    clip: Rect,
    seen: f32,
    /// It can be used.
    live: bool,
    grab: &'a mut Option<Grab>,
    /// What the next chips belong to, where several have the same name.
    key: &'static str,
}

impl Board<'_> {
    /// A place in the pool.
    fn at(&self, x: f32, y: f32) -> Vec2 {
        self.map.at(vec2(x, y + self.map.down))
    }
    fn back(&self, p: Vec2) -> Vec2 {
        self.map.back(p) - vec2(0.0, self.map.down)
    }
    fn px(&self, v: f32) -> f32 {
        v * self.map.s
    }
    /// Words grow less than drops do.
    fn size(&self, v: f32) -> f32 {
        v * (1.0 + (self.map.s - 1.0) * 0.32)
    }
    fn paint(&mut self) -> Painter<'_> {
        let mut p = self.ctx.painter(self.layer, self.clip);
        p.opacity = self.seen;
        p
    }
    /// A filled circle, in points.
    fn dot(&mut self, at: Vec2, r: f32, color: Color) {
        if r > 0.3 {
            self.paint().fill(round(at, r), Corner::Circular(r), color);
        }
    }
    /// An oval line, or an oval surface with `line` 0.
    fn oval(&mut self, at: Vec2, half: Vec2, line: f32, color: Color) {
        let r = Rect::from_center_size(at, half * 2.0);
        let corner = Corner::Stretched { base: Vec2::splat(100.0), power: 2.0 };
        if line > 0.0 {
            self.paint().stroke(r, corner, line, color);
        } else {
            self.paint().fill(r, corner, color);
        }
    }
    /// A small clear bead.
    fn bead(&mut self, at: Vec2, r: f32, color: Color, lit: f32) {
        if r < 0.4 {
            return;
        }
        let c = Corner::Circular(r);
        let mut p = self.paint();
        p.fill(round(at, r), c, color);
        p.gradient(round(at, r), c, Color::white(0.12 * color.a), Color::black(0.1 * color.a), vec2(0.35, 1.0));
        // The light falls on it from the upper left.
        p.shadow(round(at - vec2(0.3, 0.38) * r, r * 0.2), Corner::Circular(r * 0.2), r * 0.42, Color::white(0.42 * color.a));
        if lit > 0.01 {
            p.stroke(round(at, r + 4.0 * lit), Corner::Circular(r + 4.0 * lit), 1.6, Color::white(0.9 * lit));
        }
    }
    fn icon(&mut self, at: Vec2, size: f32, icon: Icon, color: Color) {
        self.paint().icon(at, size, icon, color);
    }
    /// `side` is 0 for words that start at `at`, 0.5 around it, 1 before it.
    fn words(&mut self, text: &str, at: Vec2, size: f32, weight: Weight, color: Color, side: f32) -> f32 {
        let l = self.ctx.text.layout(text, &TextStyle::new(size).weight(weight));
        self.paint().text(at - vec2(l.size.x * side, l.size.y * 0.5), &l, color);
        l.size.x
    }
    /// The name of a bead.
    fn name(&mut self, text: &str, at: Vec2, color: Color, side: f32) {
        let size = self.size(12.0);
        self.words(text, at, size, Weight::Semibold, color, side);
    }

    /// Something round that is pulled or clicked.
    fn touch(&mut self, id: Id, at: Vec2, r: f32, role: Role, name: &str, value: &str) -> Touch {
        let (ctx, rect) = (&mut *self.ctx, round(at, r + 4.0));
        if !self.live {
            return Touch::default();
        }
        let q = ctx.interact(id, rect, Rect::EVERYTHING, self.layer, Sense::Drag);
        ctx.focusable(id);
        if let Some(n) = ctx.access_node(id, role, rect, self.layer) {
            n.label(name);
            if !value.is_empty() {
                n.value(value.to_string());
            }
        }
        let mut t = Touch { over: q.hovered || q.held, ..Default::default() };
        if t.over {
            ctx.cursor = Cursor::Pointer;
        }
        if let Some(p) = q.pointer.filter(|_| q.pressed) {
            *self.grab = Some(Grab { id, off: at - p, from: p, far: 0.0 });
        }
        if let Some(g) = self.grab.as_mut().filter(|g| g.id == id) {
            if let Some(p) = q.pointer {
                g.far = g.far.max((p - g.from).length());
                t.at = (g.far > 4.0).then_some(p + g.off);
            }
            let tap = g.far <= 4.0;
            if q.released || !(q.held || q.pressed) {
                t.done = Some(tap && q.released);
                *self.grab = None;
            }
            ctx.request_repaint();
        }
        let key = ctx.shows_focus(id) && (ctx.input.key(Key::Enter) || ctx.input.key(Key::Space));
        if key || (q.clicked && !q.released) {
            t.done = Some(true);
            ctx.request_repaint();
        }
        if ctx.shows_focus(id) {
            self.paint().stroke(round(at, r + 5.0), Corner::Circular(r + 5.0), 2.0, Color::WHITE);
        }
        t
    }

    /// Something small that is on or off: a hollow bead that fills. Returns
    /// whether it was clicked. `x` is its left end, or its right one with
    /// `side` 1.
    fn chip(&mut self, name: &str, x: f32, y: f32, side: f32, on: bool) -> bool {
        self.chip_at(name, self.at(x, y), side, Some(on)).0
    }
    /// The same at a place of the window. Without `on` it is only something to
    /// press. Also returns how wide it is.
    fn chip_at(&mut self, name: &str, at: Vec2, side: f32, on: Option<bool>) -> (bool, f32) {
        self.chip_id(Id::new(("pond chip", self.key, name)), name, at, side, on)
    }
    fn chip_id(&mut self, id: Id, name: &str, at: Vec2, side: f32, on: Option<bool>) -> (bool, f32) {
        let size = self.size(12.5);
        let l = self.ctx.text.layout(name, &TextStyle::new(size).weight(Weight::Medium));
        let ball = if on.is_some() { size + 9.0 } else { 0.0 };
        let wide = ball + l.size.x;
        let r = Rect::from_min_size(at - vec2(wide * side, 13.0), vec2(wide, 26.0));
        let mut hit = false;
        if self.live {
            let q = self.ctx.interact(id, r.expand2(vec2(7.0, 2.0)), self.clip, self.layer, Sense::Click);
            self.ctx.focusable(id);
            if let Some(n) = self.ctx.access_node(id, if on.is_some() { Role::Switch } else { Role::Button }, r, self.layer) {
                n.label(name);
                if let Some(on) = on {
                    n.toggled(on);
                }
            }
            if q.hovered {
                self.ctx.cursor = Cursor::Pointer;
            }
            let over = self.ctx.animate_bool(id.with("over"), q.hovered || self.ctx.shows_focus(id), Tuning::SNAP);
            let plate = Color::white(if on.is_some() { 0.10 * over } else { 0.13 + 0.10 * over });
            self.paint().fill(r.expand2(vec2(if on.is_some() { 7.0 } else { 12.0 }, 1.0)), Corner::Capsule, plate);
            hit = q.clicked;
            if hit {
                use super::sounds::Cue;
                self.sounds.play(match on {
                    Some(false) => Cue::SwitchOn,
                    Some(true) => Cue::SwitchOff,
                    None => Cue::Tap,
                });
            }
        }
        if let Some(on) = on {
            let t = self.ctx.animate_bool(id.with("on"), on, Tuning::new(0.34, 0.62)).max(0.0);
            let c = vec2(r.min.x + size * 0.5, r.center().y);
            self.paint().stroke(round(c, size * 0.5), Corner::Circular(size * 0.5), 1.4, Color::white(0.62));
            self.bead(c, size * 0.5 * t, MILK, 0.0);
        }
        self.paint().text(vec2(r.min.x + ball, r.center().y - l.size.y * 0.5), &l, Color::white(if on == Some(false) { 0.72 } else { 0.95 }));
        (hit, wide)
    }

    /// Something that can't be done by accident: it has to be held until it
    /// is full of water, and runs empty when it is let go. Returns `true` once,
    /// when it is full.
    fn held(&mut self, key: &str, r: Rect, text: &str) -> bool {
        let id = Id::new(("pond held", key));
        // How full it is, and it was full: it has to be let go first.
        let (mut t, mut over) = self.ctx.get::<(f32, bool)>(id);
        let (was, mut hover) = (t, false);
        if self.live {
            let q = self.ctx.interact(id, r, Rect::EVERYTHING, self.layer, Sense::Click);
            self.ctx.focusable(id);
            if let Some(n) = self.ctx.access_node(id, Role::Button, r, self.layer) {
                n.label(text);
            }
            hover = q.hovered;
            if hover {
                self.ctx.cursor = Cursor::Pointer;
            }
            // With the keyboard it is pressed several times.
            let key = self.ctx.shows_focus(id) && (self.ctx.input.key(Key::Enter) || self.ctx.input.key(Key::Space));
            let push = key || (q.clicked && !q.released);
            over &= q.held;
            if push {
                t += 0.3;
            } else if q.held && q.hovered && !over {
                // A frame that took long does not count for more.
                t += self.ctx.dt.min(0.05) / HOLD;
            } else {
                t -= self.ctx.dt / if self.ctx.shows_focus(id) { 4.0 } else { 0.5 };
            }
        } else {
            t = 0.0;
        }
        t = t.clamp(0.0, 1.0);
        let full = t >= 1.0;
        if full {
            (t, over) = (0.0, true);
        }
        self.ctx.set(id, (t, over));
        if t != was || t > 0.0 {
            self.ctx.request_repaint();
        }
        let lit = self.ctx.animate_bool(id.with("over"), hover, Tuning::SNAP);
        let l = self.ctx.text.layout(text, &TextStyle::new(self.size(13.0)).weight(Weight::Semibold));
        let focus = self.ctx.shows_focus(id);
        let (red, time) = (Color::hex(0xff8f80), self.ctx.time as f32);
        let mut p = self.paint();
        p.fill(r, Corner::Capsule, red.alpha(0.14 + 0.08 * lit));
        if t > 0.0 {
            let mask = p.add_mask(r, Corner::Capsule, false, Feather::default());
            p.with_mask(mask, |p| {
                // The front of the water leans and swings a little.
                let x = lerp(r.min.x - 8.0, r.max.x + 8.0, t);
                let rows = 12;
                for n in 0..rows {
                    let (a, b) = (n as f32 / rows as f32, (n + 1) as f32 / rows as f32);
                    let by = 5.0 * (a * 4.0 + time * 7.0).sin();
                    let y = |t: f32| lerp(r.min.y, r.max.y, t).round();
                    p.fill(Rect { min: vec2(r.min.x, y(a)), max: vec2(x + by, y(b)) }, 0.0, red.alpha(0.62));
                }
            });
        }
        p.stroke(r, Corner::Capsule, 1.2, red.alpha(0.6));
        p.text_centered(r, &l, Color::hex(0xffe3de), 1.0);
        if focus {
            p.stroke(r.expand(3.0), Corner::Capsule, 2.0, Color::WHITE);
        }
        full
    }

    /// Lays widgets out in a part of the pool.
    fn ui<R>(&mut self, key: &str, r: Rect, f: impl FnOnce(&mut Ui) -> R) -> R {
        let mut ui = Ui::new(self.ctx, self.layer, Id::new(("pond", key)), r);
        ui.opacity = self.seen;
        ui.clip = self.clip;
        ui.surface = Surface::Glass { dark: 1.0 };
        ui.enabled = self.live;
        f(&mut ui)
    }
}

/// So many seconds.
const HOLD: f32 = 1.5;

fn round(at: Vec2, r: f32) -> Rect {
    Rect::from_center_size(at, Vec2::splat(r * 2.0))
}

/// Water in `r` below the surface `y`, which has the height `wave` says for a
/// share of the width. Drawn in columns that end on whole pixels.
fn water(p: &mut Painter, r: Rect, y: f32, still: bool, wave: impl Fn(f32) -> f32, top: Color, low: Color) {
    let down = vec2(0.0, 1.0);
    if still {
        p.gradient(Rect { min: vec2(r.min.x, y), max: r.max }, 0.0, top, low, down);
        return;
    }
    let step = 3.0;
    let count = (r.width() / step).ceil() as usize;
    for n in 0..count {
        let x = r.min.x.floor() + n as f32 * step;
        let high = y + wave(((x + step * 0.5 - r.min.x) / r.width()).clamp(0.0, 1.0));
        p.gradient(Rect { min: vec2(x, high), max: vec2(x + step, r.max.y) }, 0.0, top, low, down);
    }
}

impl Pools {
    /// As if there were a version to go back to, for the pictures.
    pub fn pond_news_sample(&mut self) {
        let one = |version: &str, now: bool| crate::update::Release { version: version.into(), date: "March 2027".into(), news: vec!["Something that was made up to see how it looks, and long enough to need a second line in this place.".into(), "And one more.".into()], now, older: !now };
        self.pond.news = Some((vec![one("1.2.0", true), one("1.1.0", false)], 1));
    }

    /// Opens the settings, or one pool of them.
    pub fn pond_open(&mut self, page: Option<Place>) {
        if !self.pond.on {
            self.pond.on = true;
            self.board_close();
            self.photo = None;
            self.big = false;
            self.options = None;
            self.sheets.left.close();
            self.sheets.right.close();
            self.pick.panel.close();
            self.list.close();
            self.accounts_page.panel.close();
            self.find_close();
            // Its drop shows what is kept before it is opened.
            self.look_up_rooms(None);
        }
        self.pond_go(page);
        self.dirty = true;
    }

    /// Back to the people.
    pub fn pond_close(&mut self) {
        if std::mem::take(&mut self.pond.on) {
            self.pond_go(None);
            self.dirty = true;
        }
    }

    fn pond_go(&mut self, page: Option<Place>) {
        let was = std::mem::replace(&mut self.pond.page, page);
        if was == page {
            self.pond.map = None;
            return;
        }
        self.teller.sounds.play(super::sounds::Cue::PageTurn);
        self.side.choosing_key = false;
        self.sheets.wrong.clear();
        self.sheets.taken.clear();
        self.lock.forget();
        let p = &mut self.pond;
        (p.map, p.grab) = (None, None);
        p.say.clear();
        p.news = None;
        if let Some(to) = page {
            let d = &mut p.drops[to as usize];
            // The pool grows out of its drop.
            if was.is_none() && p.seen.now() < 0.02 {
                for (v, at) in p.pool.iter_mut().zip([d.x.now(), d.y.now(), d.r.now() * 2.0, d.r.now() * 2.0]) {
                    v.set(at);
                }
            }
            d.r.set(0.0);
            p.last = to;
            p.seen.set(0.0);
            self.pond_ready(to);
        } else if let Some(was) = was.filter(|_| p.on) {
            // The drop is already where the pool goes, and grows as it comes.
            p.drops[was as usize].put(was.home());
            p.drops[was as usize].r.set(20.0);
        }
    }

    /// What a pool shows is asked for.
    fn pond_ready(&mut self, page: Place) {
        let me = self.me();
        match page {
            Place::See => {
                self.pond.see.come();
                self.ask(Ask::Privacy);
            }
            Place::Tell => self.pond.tell.come(&self.teller.rules),
            Place::Look => self.pond.look.come(self.size),
            Place::Keep => {
                self.pond.keep.come();
                self.look_up_rooms(None);
            }
            Place::You => {
                self.sheets.photo = None;
                self.sheets.text = self.your_name();
                self.sheets.more = self.sheets.abouts.get(&me).map(|a| a.0.clone()).unwrap_or_default();
                if !me.is_empty() {
                    self.ask(Ask::About(me));
                }
            }
            // One may have been plugged in since.
            Place::Sound => self.voice.devices = None,
            Place::Lock => self.sheets.focus = self.lock.is_set(),
            _ => {}
        }
    }

    /// Draws all of it, in every frame.
    pub(super) fn pond(&mut self, ctx: &mut Context, shell: &mut Shell) {
        if self.pond.on && shell.side_there() {
            self.pond_close();
        }
        if !self.pond.there() {
            self.pond.map = None;
            return;
        }
        let map = Map::new(shell.body);
        let gear = shell.buttons_at();
        let gear = map.back(gear.min + Vec2::splat(gear.height() * 0.5));
        let mut pond = std::mem::take(&mut self.pond);
        let resized = pond.map != Some(map);
        if resized {
            // It was closed before: everything sets out from the button.
            if pond.on && pond.me.r.now() < 0.4 && pond.pool[2].now() < 1.0 {
                pond.me.put(gear);
                pond.drops.iter_mut().for_each(|d| d.put(gear));
            }
            pond.map = Some(map);
        }
        pond.aim(map, gear);
        // While the window is being resized nothing swings after it.
        if ctx.input.down && self.body != shell.body {
            pond.all().for_each(|g| g.set(g.to));
        }
        let dt = ctx.dt * shell.pace;
        let mut moving = pond.all().fold(false, |m, g| g.step(ctx, dt) | m);
        let layer = ctx.layer(Id::new("pond"), Order::Content);
        self.keep_lay(&mut pond.keep);
        self.pond_glass(ctx, shell, layer, map, &pond);
        let go = self.pond_drops(ctx, layer, map, &mut pond);

        let [x, y, w, h] = pond.pool.map(|g| g.now());
        let pool = Rect::from_center_size(map.at(vec2(x, y)), vec2(w, h) * map.s);
        let open = pond.page.is_some();
        let page = pond.page.unwrap_or(pond.last);
        let seen = smoothstep(0.45, 1.0, w / POOL.width()) * pond.seen.now();
        let mut close = false;
        if seen > 0.004 {
            let clip = if w / POOL.width() > 0.985 { Rect::EVERYTHING } else { pool };
            let mut grab = pond.grab.take();
            // Nothing below the pool is clicked through it.
            ctx.interact(Id::new("pond pool"), pool, Rect::EVERYTHING, layer, Sense::Drag);
            let mut b = Board { sounds: self.teller.sounds.clone(), ctx, layer, map, clip, seen, live: open && pond.on && seen > 0.5, grab: &mut grab, key: "" };
            let title = b.size(20.0);
            let head = match page {
                Place::Keep => self.keep_title(&pond),
                Place::Tell if pond.tell.effects => "App sounds".into(),
                Place::Keys if pond.news.is_some() => "What's new".into(),
                _ => page.name().to_string(),
            };
            let from = b.at(64.0, 46.0);
            b.words(&head, from, title, Weight::Semibold, Color::WHITE, 0.0);
            if let Some(n) = b.ctx.access_node(Id::new("pond title"), Role::Label, Rect::from_min_size(from - vec2(0.0, 12.0), vec2(200.0, 24.0)), layer) {
                n.label(&head);
            }
            moving |= match page {
                Place::See => self.see_pool(&mut b, shell, &mut pond, pool, dt),
                Place::Tell => self.tell_pool(&mut b, shell, &mut pond, pool, dt),
                Place::Look => self.look_pool(&mut b, shell, &mut pond, dt),
                Place::Keep => self.keep_pool(&mut b, shell, &mut pond, dt),
                Place::You => self.you_pool(&mut b, shell, &mut pond),
                Place::Sound => self.sound_pool(&mut b, shell, &mut pond),
                Place::Lock => self.lock_pool(&mut b, shell, &mut pond),
                Place::Glass => self.glass_pool(&mut b, shell, &mut pond),
                Place::Keys => self.keys_pool(&mut b, shell, &mut pond),
            };
            // What was set, or what went wrong.
            let said = if !self.sheets.wrong.is_empty() { self.sheets.wrong.clone() } else if pond.say.is_empty() { page.hint().to_string() } else { pond.say.clone() };
            if page != Place::Keep && !said.is_empty() {
                let t = super::trade::turned(b.ctx, Id::new("pond says"), &said);
                let ink = if self.sheets.wrong.is_empty() { Color::white(0.8) } else { Color::hex(0xffc9c0) };
                let size = b.size(13.5);
                let at = b.at(64.0, 70.0);
                b.words(&said, at + vec2(0.0, 6.0 * (1.0 - t)), size, Weight::Regular, ink.fade(t), 0.0);
                if let Some(n) = b.ctx.access_node(Id::new("pond says"), Role::Label, Rect::from_min_size(at - vec2(0.0, 9.0), vec2(300.0, 18.0)), layer) {
                    n.label(&said);
                }
            }
            let (cross, live) = (b.at(644.0, 46.0), b.live);
            let mut ui = Ui::new(ctx, layer, Id::new("pond close"), pool);
            (ui.opacity, ui.enabled) = (seen, live);
            close = tap(&mut ui, Id::new("pond close"), cross, 36.0, Icon::Close, "Close this", Color::TRANSPARENT, Color::white(0.9)) && live;
            pond.grab = grab.filter(|_| ctx.input.down);
        }
        if moving {
            ctx.request_repaint();
        }
        self.pond = pond;
        // One Escape is one step back.
        if self.pond.on && !self.login.panel.on && !self.look.panel.on && ctx.input.take_key(Key::Escape) {
            if self.pond.page.is_some() && self.pond.news.is_some() {
                self.pond.news = None;
                self.pond.say.clear();
            } else if self.pond.page == Some(Place::Keep) && self.pond.keep.inside() {
                self.pond.keep.leave();
                self.sheets.taken.clear();
            } else if self.pond.page.is_some() {
                self.pond_go(None);
            } else {
                self.pond_close();
            }
            ctx.request_repaint();
        }
        if close {
            self.pond_go(None);
            ctx.request_repaint();
        }
        match go {
            Some(Next::People) if self.pond.page.is_some() => self.pond_go(None),
            Some(Next::People) => self.pond_close(),
            Some(Next::To(p)) => self.pond_go(Some(p)),
            None => return,
        }
        ctx.request_repaint();
    }

    /// The glass of the drops and of the open pool, in one piece.
    fn pond_glass(&self, ctx: &mut Context, shell: &Shell, layer: usize, map: Map, pond: &Pond) {
        let dark = Some(DARK.alpha(0.7));
        let mut shapes = Vec::with_capacity(12);
        let [x, y, w, h] = pond.pool.map(|g| g.now().max(0.0));
        let share = w / POOL.width();
        // Closed, its drop takes over.
        if w > 4.0 && (pond.page.is_some() || share > 0.2) {
            let size = vec2(w, h) * map.s;
            shapes.push(GlassShape::new(Rect::from_center_size(map.at(vec2(x, y)), size), CORNER.min(size.x * 0.5).min(size.y * 0.5)).tint(dark));
        }
        for d in &pond.drops {
            let r = (d.r.now() + 3.0 * d.lit.now()) * map.s;
            if d.r.now() > 0.6 {
                shapes.push(GlassShape::new(round(map.at(d.at()), r), Corner::Circular(r)).tint(dark));
            }
        }
        if pond.me.r.now() > 0.6 && pond.page != Some(Place::See) {
            let r = (pond.me.r.now() + 3.0 * pond.me.lit.now()) * map.s;
            shapes.push(GlassShape::new(round(map.at(pond.me.at()), r), Corner::Circular(r)).tint(Some(self.own_color().alpha(0.9))));
        }
        if shapes.is_empty() {
            return;
        }
        let mut m = shell.tune.control();
        m.blur += 4.0;
        let mut g = Glass::group(shapes, m).fuse(12.0);
        g.each = true;
        ctx.prepare_glass(Id::new("pond glass"), &mut g, false);
        ctx.painter(layer, Rect::EVERYTHING).glass(&g);
    }

    fn own_color(&self) -> Color {
        if self.made_up { ROSE } else { self.color(&self.me()) }
    }

    /// Your own face, `r` points large.
    fn own_face(&self, b: &mut Board, at: Vec2, r: f32, plate: bool) {
        let (_, letter, image) = self.look_of(&self.me());
        if plate {
            b.bead(at, r, self.own_color(), 0.0);
        }
        if let Some(i) = image {
            b.paint().image(round(at, r), Corner::Circular(r), i, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
            return;
        }
        let l = b.ctx.text.layout(&letter, &TextStyle::new(40.0).weight(Weight::Semibold));
        b.paint().text_centered(round(at, r), &l, INK, r * 0.85 / 40.0);
    }

    /// What is on the drops, and which one was clicked.
    fn pond_drops(&self, ctx: &mut Context, layer: usize, map: Map, pond: &mut Pond) -> Option<Next> {
        let (mut go, page, on) = (None, pond.page, pond.on);
        let kept = pond.keep.laid.1.clone();
        let mut grab = pond.grab.take();
        let mut b = Board { sounds: self.teller.sounds.clone(), ctx, layer, map, clip: Rect::EVERYTHING, seen: 1.0, live: on, grab: &mut grab, key: "" };
        for (p, d) in ALL.into_iter().zip(&mut pond.drops) {
            let r = d.r.now();
            if r < 3.0 || page == Some(p) {
                d.lit.to = 0.0;
                continue;
            }
            let at = map.at(d.at());
            let real = map.s * (r + 3.0 * d.lit.now());
            b.live = on && d.r.to > 0.0;
            b.seen = 1.0;
            let t = b.touch(Id::new(("pond drop", p)), at, real - 4.0, Role::Button, p.name(), "");
            d.lit.to = t.over as u8 as f32;
            if t.done.is_some_and(|tap| tap) {
                go = Some(Next::To(p));
            }
            self.pond_mini(&mut b, p, &kept, at, real);
            // The name, readable on whatever is behind the window.
            b.seen = (r / 17.0).clamp(0.0, 1.0);
            let big = smoothstep(30.0, 52.0, r);
            let caption = if p == Place::Sound { "Devices" } else { p.name() };
            label(&mut b, caption, at + vec2(0.0, real + 13.0 * map.s.min(1.4)), lerp(11.5, 13.5, big));
        }
        let r = pond.me.r.now();
        if r > 1.0 && page != Some(Place::See) {
            let at = map.at(pond.me.at());
            let real = map.s * (r + 3.0 * pond.me.lit.now());
            (b.live, b.seen) = (on, 1.0);
            let t = b.touch(Id::new("pond me"), at, real - 4.0, Role::Button, if page.is_some() { "Back to the settings" } else { "Back to your people" }, "");
            pond.me.lit.to = t.over as u8 as f32;
            if t.done.is_some_and(|tap| tap) {
                go = Some(Next::People);
            }
            self.own_face(&mut b, at, real, false);
            b.seen = (r / 19.0).clamp(0.0, 1.0);
            let small = 1.0 - smoothstep(24.0, 40.0, r);
            let name = if page.is_some() || small > 0.5 { "Back".to_string() } else { self.your_name() };
            label(&mut b, &name, at + vec2(0.0, real + 13.0 * map.s.min(1.4)), lerp(13.5, 11.5, small));
        }
        pond.grab = grab;
        go
    }

    /// A small picture of how it is set, inside its drop.
    fn pond_mini(&self, b: &mut Board, p: Place, kept: &keep::Laid, at: Vec2, r: f32) {
        let k = r / 56.0;
        match p {
            Place::See => self.see_mini(b, at, r),
            Place::Tell => self.tell_mini(b, at, r),
            Place::Look => {
                let c = Rect::from_center_size(at, vec2(62.0, 38.0) * k);
                b.paint().liquid(&[c], &super::chat::own_glass(super::theme::paint(self.usual.0), 0.5, 1.0));
                let l = b.ctx.text.layout("Aa", &TextStyle::new(30.0).weight(Weight::Semibold));
                b.paint().text_centered(c, &l, Color::WHITE, (self.size + 6.0) * k / 30.0);
            }
            Place::Keep => self.keep_mini(b, kept, at, r),
            Place::Lock if !self.lock.is_set() => {
                b.icon(at, r * 0.95, Icon::Lock, Color::white(0.55));
            }
            _ => b.icon(at, r * 0.95, p.icon(), Color::WHITE),
        }
    }
}

/// Where a click in the settings leads.
pub enum Next {
    /// One step back, or away from the settings.
    People,
    To(Place),
}

/// Words on the bare sheet.
fn label(b: &mut Board, text: &str, at: Vec2, size: f32) {
    let l = b.ctx.text.layout(text, &TextStyle::new(b.size(size)).weight(Weight::Semibold));
    let r = Rect::from_center_size(at, l.size);
    let mut p = b.paint();
    p.shadow(r.expand2(vec2(3.0, -2.0)), Corner::Capsule, 7.0, Color::black(0.42));
    p.text(r.min, &l, Color::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In every window the pool is below the buttons, and what stands below
    /// it is still on the sheet.
    #[test]
    fn it_fits_into_every_window() {
        for (w, h) in [(900.0, 600.0), (1240.0, 820.0), (1920.0, 1040.0), (2560.0, 1400.0), (900.0, 1300.0), (1900.0, 620.0)] {
            let body = rect(22.0, 22.0, w - 44.0, h - 44.0);
            let m = Map::new(body);
            let top = m.at(POOL.min + vec2(0.0, m.down));
            assert!(top.y >= body.min.y + 71.9 && top.x > body.min.x, "{w}x{h}");
            let low = m.at(vec2(356.0, m.row() + 19.0)).y + 13.0 * m.s.min(1.4) + 9.0;
            assert!(low <= body.max.y, "{w}x{h}: {low} of {}", body.max.y);
            let last = m.at(vec2(0.0, Place::Keys.home().y + 17.0)).y + 13.0 * m.s.min(1.4) + 9.0;
            assert!(last <= body.max.y, "{w}x{h}: {last} of {}", body.max.y);
        }
    }
}
