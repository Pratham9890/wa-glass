//! Reactions. A strip of emoji pours out of the smile beside a message. The
//! one that is picked takes the glass with it, as a drop that lands on the
//! corner of the message. Everything can be sent elsewhere on its way.

use std::collections::{HashMap, HashSet};

use glass_kit::prelude::*;
use glass_kit::rust_glass::animation::SpringRect;

use super::water::DARK;
use super::{Pools, talk};
use crate::model::{Ask, Message, Reaction, many};

const EMOJI: [&str; 6] = ["👍", "❤️", "😂", "😮", "😢", "🙏"];
/// The six and the plus.
const SLOTS: usize = EMOJI.len() + 1;
const SLOT: f32 = 40.0;
const STRIP: Vec2 = vec2(SLOTS as f32 * SLOT + 14.0, 50.0);
/// A single reaction on a message.
const MARK: Vec2 = vec2(30.0, 27.0);
/// What reactions need below a message without a time.
pub const ROOM: f32 = 27.0;

/// The strip while it is open, and while it goes back.
pub struct Strip {
    m: Message,
    on: bool,
    /// The smile it came from.
    home: Vec2,
    shape: SpringRect,
    each: [Spring; SLOTS],
    /// How large each one is because the mouse is near.
    near: [Spring; SLOTS],
    since: f32,
    young: bool,
}

/// A reaction on its way to its message.
struct Drop {
    m: Message,
    emoji: String,
    x: Spring,
    y: Spring,
    size: Spring2,
    /// From the middle of the glass to the emoji.
    off: Spring2,
    large: Spring,
    /// The ones that were not picked sink away: which, from where, how large.
    others: Vec<(usize, f32, Spring)>,
    since: f32,
}

#[derive(Clone, Copy)]
struct Spring2(Spring, Spring);

impl Spring2 {
    fn new(v: Vec2) -> Self {
        Self(Spring::new(v.x), Spring::new(v.y))
    }
    fn step(&mut self, to: Vec2, t: Tuning, dt: f32) {
        self.0.step(to.x, t, dt);
        self.1.step(to.y, t, dt);
    }
    fn now(&self) -> Vec2 {
        vec2(self.0.value, self.1.value)
    }
}

/// The reactions on one message as they are drawn.
#[derive(Clone, Default)]
struct Marks {
    /// Each emoji once: how large it is, and whether it goes.
    items: Vec<(String, Spring, bool)>,
    count: usize,
    wide: Spring,
    tall: Spring,
    number: Spring,
    /// The message gives way when something lands on it.
    dip: Spring,
    glow: Spring,
    moving: bool,
}

impl Marks {
    fn width(&self) -> f32 {
        let n = self.items.iter().filter(|i| !i.2).count();
        if n == 0 { 0.0 } else { n as f32 * 21.0 + 9.0 + self.room() }
    }
    /// What the number needs.
    fn room(&self) -> f32 {
        if self.count > 1 { 5.0 + 8.0 * many(self.count as u64).len().max(1) as f32 } else { 0.0 }
    }
    fn goals(&self) -> [f32; 3] {
        let some = self.items.iter().any(|i| !i.2);
        [self.width(), if some { MARK.y } else { 0.0 }, (self.count > 1) as u8 as f32]
    }
    fn resting(all: &[Reaction]) -> Self {
        let mut m = Self::default();
        m.set(all);
        m.items.iter_mut().for_each(|i| i.1 = Spring::new(1.0));
        let [w, h, n] = m.goals();
        (m.wide, m.tall, m.number, m.dip, m.glow) = (Spring::new(w), Spring::new(h), Spring::new(n), Spring::new(0.0), Spring::new(0.0));
        m
    }
    fn set(&mut self, all: &[Reaction]) {
        for i in &mut self.items {
            i.2 = !all.iter().any(|r| r.emoji == i.0);
        }
        for r in all {
            if !self.items.iter().any(|i| i.0 == r.emoji) {
                self.items.push((r.emoji.clone(), Spring::new(0.0), false));
            }
        }
        if !all.is_empty() {
            let counted: usize = all.iter().map(|r| r.count as usize).sum();
            self.count = counted.max(all.len());
        }
        self.moving = true;
    }
    fn step(&mut self, dt: f32) -> bool {
        let [w, h, n] = self.goals();
        let grow = if h > 0.0 { Tuning::new(0.30, 0.68) } else { Tuning::new(0.22, 1.0) };
        let mut moving = self.wide.step_within(w, grow, dt, 0.02) | self.tall.step_within(h, grow, dt, 0.02);
        moving |= self.number.step(n, Tuning::new(0.28, 0.9), dt);
        moving |= self.dip.step_within(0.0, Tuning::new(0.34, 0.45), dt, 0.02);
        moving |= self.glow.step(0.0, Tuning::new(0.55, 1.0), dt);
        for i in &mut self.items {
            let t = if i.2 { Tuning::new(0.20, 1.0) } else { Tuning::new(0.32, 0.55) };
            moving |= i.1.step(!i.2 as u8 as f32, t, dt);
        }
        self.items.retain(|i| !i.2 || i.1.value > 0.02);
        self.moving = moving;
        moving
    }
}

#[derive(Default)]
pub struct React {
    pub strip: Option<Strip>,
    flying: Vec<Drop>,
    marks: HashMap<String, Marks>,
    /// Where the reactions of a message are in the window.
    at: HashMap<String, Vec2>,
    /// What came while your own one was still on its way.
    news: HashMap<String, Vec<Reaction>>,
    /// Shown on the drop of a closed chat for a moment: which, what, until.
    cheer: Vec<(usize, String, Spring, f64)>,
    /// The message the emoji panel is open for.
    pub panel_for: Option<Message>,
}

impl React {
    /// Reactions seen for the first time are there at once.
    pub(super) fn know(&mut self, id: &str, all: &[Reaction]) {
        if !self.marks.contains_key(id) {
            self.marks.insert(id.to_string(), Marks::resting(all));
        }
    }

    /// Where the reactions of a message are now, and how large. `r` is its body.
    pub(super) fn bud(&self, id: &str, r: Rect, own: bool) -> Option<Rect> {
        let m = self.marks.get(id)?;
        let size = vec2(m.wide.value.max(m.tall.value), m.tall.value);
        // It grows away from the corner, over the message.
        let mid = corner(r, own) + vec2(if own { 1.0 } else { -1.0 } * (size.x - MARK.x).max(0.0) * 0.5, 0.0);
        (size.y >= 1.0).then(|| Rect::from_center_size(mid, size))
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub(super) fn rows_moving(&self) -> bool {
        self.marks.values().any(|m| m.dip.value != 0.0)
    }

    /// How far a message is pushed down just now, and how much it is lit.
    pub fn dip(&self, id: &str) -> (f32, f32) {
        self.marks.get(id).map_or((0.0, 0.0), |m| (m.dip.value, m.glow.value))
    }
}

/// Where the reactions of a message are: at the corner that is not below its time.
pub fn corner(r: Rect, own: bool) -> Vec2 {
    if own { vec2((r.min.x + 22.0).min(r.max.x - 128.0).max(r.min.x + 15.0), r.max.y + 8.0) } else { vec2((r.max.x - 22.0).max(r.min.x + 66.0), r.max.y + 8.0) }
}

/// Everybody has one reaction at most, an empty one takes it back.
pub fn with(all: &[Reaction], who: &str, emoji: &str, time: i64) -> Vec<Reaction> {
    let mut out: Vec<Reaction> = all.iter().filter(|r| r.who != who).cloned().collect();
    if !emoji.is_empty() {
        out.push(Reaction { who: who.into(), emoji: emoji.into(), time, count: 0 });
    }
    out
}

/// Laid out once and scaled, so an emoji that grows never trembles.
fn emoji(ctx: &mut Context, p: impl FnOnce(&mut Context) -> (usize, Rect), e: &str, at: Vec2, size: f32, seen: f32) {
    if size < 1.0 || seen <= 0.01 {
        return;
    }
    let l = ctx.text.layout(e, &TextStyle::new(40.0));
    let (layer, clip) = p(ctx);
    let mut p = ctx.painter(layer, clip);
    p.text_centered(Rect::from_center_size(at, Vec2::splat(size)), &l, Color::white(seen.min(1.0)), size / 40.0);
}

impl Pools {
    fn my_reaction(&self, m: &Message) -> Option<String> {
        let me = self.me();
        let k = self.chat_of(&m.chat)?;
        let i = self.chats[k].find(&m.id)?;
        self.chats[k].messages[i].reactions.iter().find(|r| r.who == me).map(|r| r.emoji.clone())
    }

    pub(super) fn react_open(&mut self, m: Message, home: Vec2, own: bool, body: Rect) {
        let x = if own { home.x + 24.0 - STRIP.x * 0.5 + 40.0 } else { home.x - 24.0 - STRIP.x * 0.5 + 40.0 };
        let half = STRIP * 0.5 + Vec2::splat(12.0);
        let to = vec2(x.clamp(body.min.x + half.x, body.max.x - half.x), (home.y - 46.0).clamp(body.min.y + half.y, body.max.y - half.y));
        let mut shape = SpringRect::new(Rect::from_center_size(home, Vec2::splat(30.0)));
        // Opened for another message, it goes there from where it is.
        if let Some(s) = self.react.strip.as_ref() {
            shape = s.shape;
        }
        self.react.strip = Some(Strip {
            m,
            on: true,
            home: to,
            shape,
            each: [Spring::new(0.0); SLOTS],
            near: [Spring::new(0.0); SLOTS],
            since: 0.0,
            young: true,
        });
        if let Some(s) = &mut self.react.strip {
            // The strip goes to `home` while it is on, and back to the smile.
            (s.home, s.near[0].velocity) = (to, 0.0);
        }
        self.react.at.insert("smile".into(), home);
    }

    /// Puts your reaction on a message, or takes it back if it is the same.
    fn react_pick(&mut self, m: &Message, e: &str, from: Option<usize>) {
        let same = self.my_reaction(m).as_deref() == Some(e);
        let ask = |emoji: &str| Ask::React { chat: m.chat.clone(), id: m.id.clone(), emoji: emoji.into() };
        if same {
            self.ask(ask(""));
            let now = self.reactions_with_mine(m, "");
            self.set_reactions(&m.chat, &m.id, now, false);
            if let Some(s) = &mut self.react.strip {
                s.on = false;
            }
            return;
        }
        self.ask(ask(e));
        let to = self.react.at.get(&m.id).copied();
        let strip = self.react.strip.take();
        let (Some(at), Some(s), Some(n)) = (to, strip, from) else {
            let now = self.reactions_with_mine(m, e);
            self.set_reactions(&m.chat, &m.id, now, true);
            return;
        };
        let (r, mid) = (s.shape.rect(), s.shape.center.value());
        let x = |n: usize| (n as f32 + 0.5 - SLOTS as f32 * 0.5) * SLOT;
        let _ = at;
        self.react.flying.push(Drop {
            m: m.clone(),
            emoji: e.into(),
            x: Spring::new(mid.x),
            y: Spring::new(mid.y),
            size: Spring2::new(r.size()),
            off: Spring2::new(vec2(x(n), -9.0 * s.near[n].value)),
            large: Spring::new(25.0 * (1.0 + 0.36 * s.near[n].value)),
            others: (0..EMOJI.len()).filter(|o| *o != n).map(|o| (o, x(o), s.each[o])).collect(),
            since: 0.0,
        });
    }

    fn reactions_with_mine(&self, m: &Message, e: &str) -> Vec<Reaction> {
        let all = self.chat_of(&m.chat).and_then(|k| Some(&self.chats[k].messages[self.chats[k].find(&m.id)?].reactions));
        with(all.map_or(&[], |a| a.as_slice()), &self.me(), e, talk::now())
    }

    /// The connection says what is on a message now.
    pub(super) fn reactions_came(&mut self, ctx: &Context, chat: &str, id: &str, all: Vec<Reaction>) {
        // Your own one is still on its way and brings this along.
        if self.react.flying.iter().any(|d| d.m.id == id) {
            self.react.news.insert(id.into(), all);
            return;
        }
        let Some(k) = self.chat_of(chat) else { return };
        let me = self.me();
        if self.flow.wide[k] == 0.0
            && let Some(new) = all.iter().max_by_key(|r| r.time).filter(|r| r.who != me)
        {
            let known = self.chats[k].find(id).is_some_and(|i| self.chats[k].messages[i].reactions.contains(new));
            if !known {
                self.bump[k].velocity += 2.0;
                self.react.cheer.retain(|c| c.0 != k);
                self.react.cheer.push((k, new.emoji.clone(), Spring::new(0.0), ctx.time + 2.6));
            }
        }
        self.set_reactions(chat, id, all, true);
    }

    /// `land`: something new comes down on the message.
    pub fn set_reactions(&mut self, chat: &str, id: &str, all: Vec<Reaction>, land: bool) {
        let Some(k) = self.chat_of(chat) else { return };
        let Some(i) = self.chats[k].find(id) else { return };
        let old = std::mem::replace(&mut self.chats[k].messages[i].m.reactions, all.clone());
        if old == all {
            return;
        }
        if old.is_empty() != all.is_empty() {
            self.chats[k].version = self.chats[k].version.wrapping_add(1);
            self.changed[k] = Some(i);
        }
        let marks = self.react.marks.entry(id.into()).or_insert_with(|| Marks::resting(&old));
        marks.set(&all);
        let more = land && all.iter().any(|r| !old.contains(r));
        marks.dip.velocity += if more { 62.0 } else { -24.0 };
        if more {
            marks.glow = Spring::new(1.0);
        }
    }

    /// Moves everything here on. Returns whether it still moves.
    pub(super) fn step_reactions(&mut self, ctx: &Context, dt: f32) -> bool {
        let calm = ctx.theme.reduce_motion;
        let mut moving = false;
        for m in self.react.marks.values_mut().filter(|m| m.moving) {
            moving |= m.step(if calm { 9.0 } else { dt });
        }
        let mut landed = Vec::new();
        for d in &mut self.react.flying {
            moving = true;
            d.since += dt;
            let at = self.react.at.get(&d.m.id).copied().unwrap_or(vec2(d.x.value, d.y.value));
            // Sideways it is quicker than down, so it falls in a bend.
            d.x.step(at.x, Tuning::new(0.32, 0.95), dt);
            d.y.step(at.y, Tuning::new(0.42, 0.88), dt);
            d.size.step(MARK, Tuning::new(0.24, 1.0), dt);
            d.off.step(Vec2::ZERO, Tuning::new(0.20, 1.0), dt);
            d.large.step(17.0, Tuning::new(0.30, 0.85), dt);
            for o in &mut d.others {
                o.2.step(0.0, Tuning::new(0.14, 1.0), dt);
            }
            let there = (d.x.value - at.x).abs() < 3.0 && (d.y.value - at.y).abs() < 3.0 && d.size.now().x < MARK.x + 8.0;
            if calm || there || d.since > 1.2 {
                landed.push((d.m.clone(), d.emoji.clone(), d.size.now()));
            }
        }
        let ids: HashSet<String> = landed.iter().map(|l| l.0.id.clone()).collect();
        self.react.flying.retain(|d| !ids.contains(&d.m.id));
        for (m, e, size) in landed {
            let all = self.react.news.remove(&m.id).unwrap_or_else(|| self.reactions_with_mine(&m, &e));
            let first = self.my_reaction(&m).is_none() && all.len() == 1;
            self.set_reactions(&m.chat, &m.id, all, true);
            // The glass that came is the glass that stays.
            if let Some(k) = self.react.marks.get_mut(&m.id) {
                if first {
                    (k.wide.value, k.tall.value) = (size.x, size.y);
                    k.tall.velocity = -60.0;
                    k.wide.velocity = 80.0;
                }
                if let Some(i) = k.items.iter_mut().find(|i| i.0 == e) {
                    i.1 = Spring::new(1.0);
                    i.1.velocity = -3.0;
                }
            }
        }
        if let Some(s) = &mut self.react.strip {
            s.since += dt;
            let smile = self.react.at.get("smile").copied().unwrap_or(s.home);
            let (to, go, grow) = if s.on {
                (Rect::from_center_size(s.home, STRIP), Tuning::new(0.33, 0.84), Tuning::new(0.36, 0.82))
            } else {
                (Rect::from_center_size(smile, Vec2::splat(20.0)), Tuning::new(0.24, 1.0), Tuning::new(0.22, 1.0))
            };
            moving |= s.shape.step_within(to, ctx.tuning(go), ctx.tuning(grow), dt, 0.05);
            for (n, e) in s.each.iter_mut().enumerate() {
                // In a quick wave, once there is room.
                let on = s.on && s.since > 0.05 + n as f32 * 0.022;
                moving |= e.step(on as u8 as f32, ctx.tuning(if s.on { Tuning::new(0.34, 0.62) } else { Tuning::new(0.14, 1.0) }), dt) || (s.on && !on);
            }
            if !s.on && s.shape.size.x.value < 30.0 {
                self.react.strip = None;
                moving = true;
            }
        }
        let now = ctx.time;
        self.react.cheer.retain_mut(|c| {
            let on = now < c.3;
            moving |= c.2.step(on as u8 as f32, if on { Tuning::new(0.36, 0.6) } else { Tuning::new(0.24, 1.0) }, dt) || on;
            on || c.2.value > 0.02
        });
        moving
    }

    /// The smile beside a message. Returns whether it was clicked.
    pub(super) fn smile(&mut self, ui: &mut Ui, m: &Message, r: Rect, list: Rect, live: bool) -> Option<Vec2> {
        let id = Id::new(("smile", &m.id));
        let at = vec2(if m.own { r.min.x - 24.0 } else { r.max.x + 24.0 }.clamp(list.min.x + 18.0, list.max.x - 18.0), r.min.y.max(list.min.y) * 0.5 + r.max.y.min(list.max.y) * 0.5);
        let zone = Rect { min: vec2(r.min.x.min(at.x - 20.0), r.min.y - 2.0), max: vec2(r.max.x.max(at.x + 20.0), r.max.y + 2.0) };
        let over = live && ui.ctx.input.pointer.is_some_and(|p| zone.intersect(list).contains(p));
        let busy = self.react.strip.as_ref().is_some_and(|s| s.on);
        let t = ui.ctx.animate_bool(id.with("there"), over && !busy, Tuning::new(0.24, 0.9)).clamp(0.0, 1.0);
        if t < 0.02 {
            return None;
        }
        let hit = Rect::from_center_size(at, Vec2::splat(34.0));
        let press = ui.interact(id, hit, Sense::Click);
        if press.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        if let Some(n) = ui.access(id, Role::Button, hit) {
            n.label(format!("React to {}", m.brief()));
        }
        let lit = ui.ctx.animate_bool(id.with("lit"), press.hovered, Tuning::SNAP);
        let size = 30.0 * (0.7 + 0.3 * t) * if press.held { 0.9 } else { 1.0 };
        let mut p = ui.painter();
        p.fill(Rect::from_center_size(at, Vec2::splat(size)), Corner::Capsule, DARK.alpha(0.5 * t));
        p.fill(Rect::from_center_size(at, Vec2::splat(size)), Corner::Capsule, Color::white((0.13 + 0.12 * lit) * t));
        p.icon(at, 18.0 * (0.7 + 0.3 * t), Icon::Smile, Color::white(t));
        press.clicked.then_some(at)
    }

    /// The reactions on a message. `r` is its place. Returns whether they
    /// were clicked.
    pub(super) fn marks(&mut self, ui: &mut Ui, m: &Message, r: Rect, plate: bool, live: bool) -> bool {
        let at = corner(r, m.own);
        self.react.at.insert(m.id.clone(), at);
        if m.reactions.is_empty() && !self.react.marks.contains_key(&m.id) {
            return false;
        }
        self.react.know(&m.id, &m.reactions);
        let Some(whole) = self.react.bud(&m.id, r, m.own) else { return false };
        let (marks, mid) = (self.react.marks[&m.id].clone(), whole.center());
        // Those of a message with a body grow out of it, the body paints them.
        if !plate {
            let mut p = ui.painter();
            p.shadow(whole.translate(vec2(0.0, 2.0)), Corner::Capsule, 6.0, Color::black(0.3));
            p.fill(whole, Corner::Capsule, Color::hex(0x2b353b));
            p.stroke(whole, Corner::Capsule, 1.0, Color::white(0.26));
        }
        let ink = Color::WHITE;
        let count = marks.items.iter().filter(|i| !i.2).count().max(1) as f32;
        let mut x = mid.x - (count * 21.0 + marks.room() * marks.number.value) * 0.5 + 10.5;
        let (layer, clip, mask, seen) = (ui.layer, ui.clip, ui.mask, ui.opacity);
        for (e, s, gone) in &marks.items {
            let l = ui.layout_text(e, &TextStyle::new(40.0));
            let mut p = ui.ctx.painter(layer, clip);
            (p.mask, p.opacity) = (mask, seen);
            let s1 = s.value.max(0.0);
            let y = mid.y + if *gone { 6.0 * (1.0 - s1) } else { 0.0 };
            p.text_centered(Rect::from_center_size(vec2(x, y), Vec2::splat(20.0)), &l, Color::white(if *gone { s1.min(1.0) } else { 1.0 }), 17.0 * s1 / 40.0);
            if !gone {
                x += 21.0;
            }
        }
        if marks.number.value > 0.02 {
            let l = ui.layout_text(&many(marks.count as u64), &TextStyle::new(12.0).weight(Weight::Semibold));
            ui.painter().text_centered(Rect::from_center_size(vec2(x - 16.0 + (marks.room() + 13.0) * 0.5, mid.y), Vec2::splat(16.0)), &l, ink.alpha(marks.number.value.clamp(0.0, 1.0)), 1.0);
        }
        let id = Id::new(("marks", &m.id));
        let hit = whole.intersect(clip);
        if !hit.is_positive() || !live || m.reactions.is_empty() {
            return false;
        }
        let press = ui.interact(id, hit, Sense::Click);
        if press.hovered {
            ui.ctx.cursor = Cursor::Pointer;
            let who: Vec<String> = m.reactions.iter().take(12).map(|r| if r.who.is_empty() { format!("{} {}", r.emoji, many(r.count as u64)) } else { format!("{} {}", self.name_of(&r.who), r.emoji) }).collect();
            tooltip(ui.ctx, id.with("who"), whole, &who.join(", "));
        }
        if let Some(n) = ui.access(id, Role::Button, whole) {
            let all: Vec<&str> = m.reactions.iter().map(|r| r.emoji.as_str()).collect();
            n.label(format!("Reactions {}", all.join(" ")));
        }
        press.clicked
    }

    /// An emoji beside a drop whose chat is closed.
    pub(super) fn cheers(&self, ctx: &mut Context, layer: usize) {
        for (k, e, s, _) in &self.react.cheer {
            let b = &self.flow.blobs[*k];
            let (size, seen) = (b.size(), self.veil[*k]);
            if size < 20.0 || self.flow.wide[*k] > 0.0 {
                continue;
            }
            let at = b.head() + vec2(size * 0.36, -size * 0.36 - 6.0 * s.value);
            emoji(ctx, |_| (layer, Rect::EVERYTHING), e, at, (size * 0.26).clamp(20.0, 34.0) * s.value.max(0.0), seen * s.value * 3.0);
        }
    }

    /// The strip and what flies, above everything in the chats.
    pub(super) fn reactions(&mut self, ctx: &mut Context, shell: &mut Shell) {
        let mut look = shell.tune.control();
        look.blur += 5.0;
        for n in 0..self.react.flying.len() {
            let d = &self.react.flying[n];
            let (at, size) = (vec2(d.x.value, d.y.value), d.size.now());
            let key = Id::new(("reaction", &d.m.id));
            let layer = ctx.layer(key, Order::Window);
            let r = Rect::from_center_size(at, size);
            let mut g = Glass::new(r, Corner::Radius(size.y.min(size.x) * 0.5), look);
            g.shapes[0].tint = Some(DARK.lerp(Color::hex(0x2b353b), smoothstep(80.0, 34.0, size.x)).alpha(lerp(0.96, 0.72, smoothstep(34.0, 160.0, size.x))));
            ctx.prepare_glass(key, &mut g, false);
            ctx.painter(layer, Rect::EVERYTHING).glass(&g);
            let d = &self.react.flying[n];
            let narrow = (size.x / STRIP.x + 0.2).min(1.0);
            for (o, x, s) in &d.others {
                emoji(ctx, |_| (layer, r), EMOJI[*o], at + vec2(x * narrow, 0.0), 25.0 * s.value, s.value);
            }
            emoji(ctx, |_| (layer, Rect::EVERYTHING), &d.emoji, at + d.off.now(), d.large.value, 1.0);
        }

        let Some(s) = &self.react.strip else { return };
        let (on, r, mid, m) = (s.on, s.shape.rect(), s.shape.center.value(), s.m.clone());
        let mine = self.my_reaction(&m);
        let key = Id::new("reaction strip");
        let layer = ctx.layer(key, Order::Window);
        let beside = ctx.interact(key.with("beside"), shell.room(ctx), Rect::EVERYTHING, layer, Sense::Click);
        ctx.interact(key.with("block"), r, Rect::EVERYTHING, layer, Sense::Click);
        let there = if on { 1.0 } else { smoothstep(20.0, 60.0, r.width()) };
        let mut g = Glass::new(r, Corner::Radius(r.height().min(r.width()) * 0.5), look).presence(there);
        g.shapes[0].tint = Some(DARK.alpha(0.72));
        ctx.prepare_glass(key, &mut g, false);
        ctx.painter(layer, Rect::EVERYTHING).glass(&g);

        // The mouse makes the nearest one larger, and its neighbours a bit.
        let pointer = ctx.input.pointer.filter(|p| on && r.expand(10.0).contains(*p));
        let dt = ctx.dt * shell.pace;
        let spread = (r.width() / STRIP.x).clamp(0.0, 1.1);
        let (mut chosen, mut moving) = (None, false);
        for n in 0..SLOTS {
            let slot = (n as f32 + 0.5 - SLOTS as f32 * 0.5) * SLOT;
            let far = pointer.map_or(9.0, |p| (p.x - mid.x - slot) / SLOT);
            let tuning = ctx.tuning(Tuning::new(0.20, 0.9));
            let Some(s) = &mut self.react.strip else { return };
            moving |= s.near[n].step((-far * far * 1.1).exp(), tuning, dt);
            let (up, size) = (s.near[n].value, s.each[n].value.max(0.0));
            let at = mid + vec2(slot * spread, -9.0 * up);
            let name = EMOJI.get(n).copied();
            let hit = Rect::from_center_size(mid + vec2(slot, 0.0), vec2(SLOT, STRIP.y));
            let id = key.with(n);
            let press = ctx.interact(id, hit, Rect::EVERYTHING, layer, Sense::Click);
            ctx.focusable(id);
            if let Some(a) = ctx.access_node(id, Role::Button, hit, layer) {
                a.label(name.map_or("More emoji".to_string(), |e| format!("React {e}")));
            }
            if press.hovered && on {
                ctx.cursor = Cursor::Pointer;
            }
            if press.clicked && on {
                chosen = Some(n);
            }
            let mut p = ctx.painter(layer, Rect::EVERYTHING);
            if name.is_some() && mine.as_deref() == name {
                p.fill(Rect::from_center_size(mid + vec2(slot * spread, 0.0), Vec2::splat(35.0 * size)), Corner::Capsule, Color::white(0.2 * size.min(1.0)));
            }
            if ctx.shows_focus(id) {
                ctx.painter(layer, Rect::EVERYTHING).stroke(hit.shrink(4.0), 14.0, 2.0, Color::WHITE);
            }
            match name {
                Some(e) => emoji(ctx, |_| (layer, Rect::EVERYTHING), e, at, 25.0 * size * (1.0 + 0.36 * up), size),
                None => {
                    let mut p = ctx.painter(layer, Rect::EVERYTHING);
                    p.fill(Rect::from_center_size(at, Vec2::splat(28.0 * size)), Corner::Capsule, Color::white(0.14 * size.min(1.0)));
                    p.icon(at, 18.0 * size, Icon::Plus, Color::white(size.min(1.0)));
                }
            }
        }
        if moving {
            ctx.request_repaint();
        }
        let young = self.react.strip.as_mut().is_some_and(|s| std::mem::take(&mut s.young));
        if let Some(n) = chosen {
            match EMOJI.get(n) {
                Some(e) => self.react_pick(&m, e, Some(n)),
                None => {
                    // All the others are in the emoji panel.
                    if let Some(s) = &mut self.react.strip {
                        s.on = false;
                    }
                    let home = Rect::from_center_size(mid + vec2(3.0 * SLOT, 0.0), Vec2::splat(30.0));
                    self.react.panel_for = Some(m);
                    self.emoji.open(usize::MAX, home, mid.y - 20.0);
                }
            }
            ctx.request_repaint();
        } else if on && !young && (beside.clicked || ctx.input.take_key(Key::Escape)) {
            if let Some(s) = &mut self.react.strip {
                s.on = false;
            }
            ctx.request_repaint();
        }
    }

    /// Picked in the emoji panel.
    pub(super) fn react_with(&mut self, m: &Message, e: &str) {
        if self.my_reaction(m).as_deref() != Some(e) {
            self.react_pick(m, e, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everybody_has_one() {
        let a = with(&[], "Ines", "👍", 1);
        let b = with(&a, "June", "👍", 2);
        let c = with(&b, "Ines", "😂", 3);
        assert_eq!(c.iter().map(|r| (r.who.as_str(), r.emoji.as_str())).collect::<Vec<_>>(), [("June", "👍"), ("Ines", "😂")]);
        assert_eq!(with(&c, "June", "", 4).len(), 1);
    }

    #[test]
    fn marks_come_and_go() {
        let one = with(&[], "Ines", "👍", 1);
        let mut m = Marks::resting(&one);
        assert_eq!(m.wide.value, MARK.x);
        m.set(&with(&one, "June", "😂", 2));
        while m.step(1.0 / 60.0) {}
        assert_eq!((m.items.len(), m.count, m.wide.value), (2, 2, 64.0));
        m.set(&[]);
        while m.step(1.0 / 60.0) {}
        assert!(m.items.is_empty() && m.tall.value == 0.0);
    }
}
