//! Side mode: the window drains into a drop at the edge of the screen. A
//! click pours it out into a strip with the people, chats float over the
//! other apps, and one that is dragged to an edge stays there as half a drop.

use std::collections::HashMap;

use glass_kit::prelude::*;
use glass_kit::rust_glass::accessibility::Role;

use super::people::MILK;
use super::{Drag, Pools, flow, tap};

/// The notch at the edge: how far it stands out, how tall it is, how round its
/// corners are, and how much of it is beyond the edge.
const OUT: f32 = 46.0;
const TALL: f32 = 96.0;
const ROUND: f32 = 17.0;
const BEYOND: f32 = 30.0;
/// In your hand it is a drop.
const DROP: f32 = 78.0;
const STRIP: f32 = 236.0;
/// The row of buttons at the top of the strip.
pub const TOP: f32 = 62.0;
const CELL: Vec2 = vec2(106.0, 112.0);
const FACE: f32 = 74.0;
/// A chat that floats, with the part of its drop that stands out.
const CHAT: Vec2 = vec2(384.0, 580.0);
const TUCKED: f32 = 74.0;
/// So near to an edge a chat is tucked into it.
const NEAR: f32 = 34.0;

pub struct Side {
    /// At which edge, and how far down from 0 to 1.
    pub right: bool,
    y: f32,
    /// The strip is there, not only the drop.
    pub open: bool,
    pub shortcut: Option<char>,
    pub choosing_key: bool,
    summon: bool,
    /// How much of the strip is there.
    t: Spring,
    /// Dragged: where it started, from the mouse to its middle, and moved.
    hold: Option<(Vec2, Vec2, bool)>,
    pub at: Vec2,
    /// The middle of chats that float.
    spots: HashMap<usize, Vec2>,
    /// Pairs joined by dragging. A middle chat may have a neighbour on each side.
    pub(crate) joined: Vec<(usize, usize)>,
    /// Chats that already stood in reach of the one in your hand when it was
    /// picked up. They only catch it if it is pushed towards them.
    pub(super) near: Option<Vec<usize>>,
    /// Chats in an edge: at the right one, and how far down.
    pub tucked: HashMap<usize, (bool, f32)>,
    /// Shows itself, to measure how fast it is: the next step.
    pub show: Option<usize>,
    /// Minimized while you are in a call: only that is left, at the top of
    /// the screen. Whether it was in side mode before.
    pub up: Option<bool>,
    /// Minimized in side mode: only the notch is left. The strip goes in, and
    /// the chats that float keep their places and are only not drawn.
    pub down: bool,
    /// How far everything else has gone for that.
    pub hush: Spring,
    /// What was hidden in the last frame is seen again.
    was_hushed: bool,
    /// The screen was too small to lay anything out.
    tiny: bool,
    /// Another window has the keyboard since.
    gave: bool,
}

impl Side {
    pub fn new(shell: &Shell) -> Self {
        let right = shell.settings.get("side").is_none_or(|s| s.starts_with('r'));
        let y = shell.settings.read("side height").filter(|y: &f32| y.is_finite()).map_or(0.5, |y| y.clamp(0.05, 0.95));
        let rest = Spring::new(0.0);
        Self { right, y, open: false, shortcut: None, choosing_key: false, summon: false, t: rest, hold: None, at: Vec2::ZERO, spots: HashMap::new(), joined: Vec::new(), near: None, tucked: HashMap::new(), show: None, up: None, down: false, hush: rest, was_hushed: false, tiny: false, gave: false }
    }
    pub fn clear(&mut self) {
        self.spots.clear();
        self.joined.clear();
        self.near = None;
        self.tucked.clear();
    }
}

/// `v` between two bounds. While a window is minimized or a screen changes
/// they can be the wrong way round, where `clamp` panics: then the middle.
pub(super) fn within(v: f32, low: f32, high: f32) -> f32 {
    if low <= high && v.is_finite() { v.clamp(low, high) } else { (low + high) * 0.5 }
}

/// Whether there is room for the strip or the notch at all. A minimized
/// window is only as large as a title bar.
fn fits(area: Rect) -> bool {
    area.width() >= STRIP + 24.0 && area.height() >= TALL + 24.0
}

/// The strip in this area, `down` from 0 to 1.
fn strip_in(area: Rect, right: bool, down: f32) -> Rect {
    let h = (area.height() - 32.0).min(TOP + CELL.y * 5.0 + 22.0).max(1.0);
    let mid = within(area.min.y + down * area.height(), area.min.y + h * 0.5 + 16.0, area.max.y - h * 0.5 - 16.0);
    let x = if right { area.max.x - 12.0 - STRIP } else { area.min.x + 12.0 };
    Rect::from_min_size(vec2(x, mid - h * 0.5), vec2(STRIP, h))
}

/// The notch at the edge of this area, larger with a file over it, or beyond
/// the edge.
fn notch_in(area: Rect, right: bool, down: f32, swell: f32, hides: bool) -> Rect {
    let size = vec2(OUT + BEYOND, TALL) + vec2(12.0, 26.0) * swell;
    let half = size.y * 0.5;
    let y = within(area.min.y + down * area.height(), area.min.y + half + 12.0, area.max.y - half - 12.0);
    let inside = size.x * 0.5 - BEYOND;
    let x = match (hides, right) {
        (false, true) => area.max.x - inside,
        (false, false) => area.min.x + inside,
        (true, true) => area.max.x + size.x,
        (true, false) => area.min.x - size.x,
    };
    Rect::from_center_size(vec2(x, y), size)
}

fn overlap(a: Rect, b: Rect) -> bool {
    let i = a.intersect(b);
    i.width() > 1.0 && i.height() > 1.0
}

// Only catch near an aligned side. The wider release zone lets the neck
// stretch without repeatedly reconnecting at the same pointer position.
fn magnet(mid: Vec2, other: Vec2, width: f32, joined: bool) -> Option<Vec2> {
    let dx = mid.x - other.x;
    let gap = dx.abs() - width;
    let dy = (mid.y - other.y).abs();
    if gap < -32.0 || gap > if joined { 96.0 } else { 44.0 }
        || dy > if joined { 80.0 } else { 52.0 }
    {
        return None;
    }
    let aligned = beside(mid, other, width);
    let pull = smoothstep(30.0, 82.0, gap.max(dy));
    Some(aligned.lerp(mid, pull))
}

/// Right beside the other one, on the side where it is.
fn beside(mid: Vec2, other: Vec2, width: f32) -> Vec2 {
    other + vec2((mid.x - other.x).signum() * (width + 12.0), 0.0)
}

/// Picked up within reach of its neighbour: whether it was pushed towards it
/// since, and not pulled away.
fn pushed(mid: Vec2, start: Vec2, other: Vec2) -> bool {
    (start.x - other.x).abs() - (mid.x - other.x).abs() >= 8.0
}

/// Moves chats apart, sideways if there is room. `first` stays where it is.
fn apart(area: Rect, size: Vec2, first: usize, all: &mut [(usize, Vec2)]) {
    let gap = size + Vec2::splat(12.0);
    let fit = |p: Vec2| {
        let half = size * 0.5;
        let c = area.center();
        vec2(
            if area.width() > size.x { p.x.clamp(area.min.x + half.x, area.max.x - half.x) } else { c.x },
            if area.height() > size.y { p.y.clamp(area.min.y + half.y, area.max.y - half.y) } else { c.y },
        )
    };
    all.iter_mut().for_each(|a| a.1 = fit(a.1));
    all.sort_by_key(|a| a.0 != first);
    let clear = |a: Vec2, b: Vec2| (a.x - b.x).abs() > gap.x - 1.0 || (a.y - b.y).abs() > gap.y - 1.0;
    // Zero displacement is optimal. Most pointer moves need no search.
    if all.iter().enumerate().all(|(i, a)| all[..i].iter().all(|b| clear(a.1, b.1))) {
        return;
    }
    // Where each could go: where it is, next to the first one, or along the
    // edges. The first one only moves if there is no other way.
    let next: Vec<f32> = (0..3).flat_map(|n| [area.min.x + size.x * 0.5 + n as f32 * gap.x, area.max.x - size.x * 0.5 - n as f32 * gap.x]).collect();
    let ways: Vec<Vec<Vec2>> = all
        .iter()
        .map(|&(_, p)| {
            let beside = [-2.0, -1.0, 1.0, 2.0].map(|n| all[0].1.x + n * gap.x);
            let mut out = vec![p];
            out.extend(next.iter().chain(&beside).map(|x| fit(vec2(*x, p.y))));
            out.extend([-1.0, 1.0].map(|n| fit(vec2(p.x, all[0].1.y + n * gap.y))));
            out
        })
        .collect();
    // Reuse a single path instead of allocating one for every combination.
    // Visit candidates in the original order so ties settle the same way.
    fn search(
        all: &[(usize, Vec2)], ways: &[Vec<Vec2>], clear: &impl Fn(Vec2, Vec2) -> bool,
        path: &mut Vec<Vec2>, cost: f32, best: &mut (f32, Vec<Vec2>),
    ) {
        let n = path.len();
        if n == all.len() {
            best.0 = cost;
            best.1.clone_from(path);
            return;
        }
        let weight = if n == 0 { 20.0 } else { 1.0 };
        for &p in &ways[n] {
            let next = cost + (p - all[n].1).length() * weight;
            if next >= best.0 || !path.iter().all(|&other| clear(other, p)) { continue; }
            path.push(p);
            search(all, ways, clear, path, next, best);
            path.pop();
        }
    }
    let mut best = (f32::INFINITY, Vec::new());
    search(all, &ways, &clear, &mut Vec::with_capacity(all.len()), 0.0, &mut best);
    all.iter_mut().zip(best.1).for_each(|(a, p)| a.1 = p);
}

/// How many chats have room beside the strip.
pub fn room_for(area: Rect) -> usize {
    (((area.width() - STRIP - 24.0) / (CHAT.x + 12.0)) as usize).clamp(1, 3)
}

impl Pools {
    /// The strip, as it is when it does not move.
    fn strip(&self, area: Rect) -> Rect {
        strip_in(area, self.side.right, self.side.y)
    }
    fn edge_drop(&self, area: Rect) -> Rect {
        // Beyond the edge while the pool with files stands there.
        notch_in(area, self.side.right, self.side.y, self.hand.swell.value, self.hand.hides && !self.side.down)
    }
    /// Minimized: chats, panels and pictures are there, but nobody sees them.
    pub(super) fn hushed(&self) -> bool {
        self.side.up.is_some() || self.side.down
    }

    pub(super) fn bind_sidebar(&mut self, ctx: &Context, shell: &mut Shell, key: Option<char>) -> bool {
        if !self.made_up && !shell.testing && !glass_kit::win::shortcut(shell.window, self.side.shortcut, key, ctx.waker()) {
            shell.say("Shortcut unavailable. Choose another letter in Keys and updates.");
            return false;
        }
        self.side.shortcut = key;
        true
    }

    pub fn sidebar_shortcut(&mut self, ctx: &mut Context, shell: &mut Shell, restore: bool) {
        if self.lock.on || self.login.panel.on || self.side.up.is_some() {
            glass_kit::win::show(shell.window);
            return;
        }
        if shell.side() && self.side.open && !restore {
            self.strip_open(false);
            glass_kit::win::give_way(shell.window);
        } else {
            self.pond_close();
            self.board_close();
            glass_kit::win::show(shell.window);
            if shell.side() {
                self.strip_open(true);
            } else if shell.go_aside(ctx) {
                self.side.summon = true;
            } else if !shell.side_there() {
                shell.say("The sidebar needs to see the desktop, and Windows doesn't allow that right now");
            }
        }
        ctx.request_repaint();
    }

    pub(super) fn aside_ends(&mut self, ctx: &mut Context, shell: &mut Shell) {
        self.side.open = false;
        self.side.down = false;
        self.find_close();
        shell.come_back(ctx);
        self.dirty = true;
        ctx.request_repaint();
    }

    pub(super) fn strip_open(&mut self, on: bool) {
        // Files that wait in their pool come back alone, without the strip.
        let on = on && !(self.side.down && self.hand.on());
        self.side.down = false;
        self.side.open = on;
        if !on {
            self.find_close();
            self.pick.panel.close();
            self.pass.clear();
        }
        self.dirty = true;
    }

    /// Minimized in side mode: into the notch, and out of it as it was.
    fn tuck_in(&mut self, ctx: &mut Context) {
        self.strip_open(false);
        self.side.down = true;
        (self.drag, self.side.hold) = (None, None);
        ctx.set_focus(None);
        ctx.request_repaint();
    }

    /// Minimized while you are in a call: the window pours up into the call at
    /// the top of the screen, and comes back out of it. Without a call side
    /// mode goes into its notch. A real minimized window would have no button
    /// in the taskbar to come back from.
    fn put_down(&mut self, ctx: &mut Context, shell: &mut Shell) {
        let asked = std::mem::take(&mut ctx.put_down);
        let calls = self.line.on() && shell.sees();
        let mut stays = true;
        match self.side.up {
            None if asked && calls => {
                let was = shell.side_there();
                if !was {
                    shell.go_aside(ctx);
                }
                (self.side.up, self.side.gave) = (Some(was), false);
                self.call_shrinks(ctx);
                self.drag = None;
                ctx.set_focus(None);
            }
            // Locked, the notch could not be opened again.
            None if asked && shell.side() && !self.lock.on => self.tuck_in(ctx),
            None => {}
            Some(true) if !self.called() && !self.line.there() => {
                self.side.up = None;
                self.tuck_in(ctx);
            }
            Some(_) if !self.called() && !self.line.there() => {
                // Hung up: now it is minimized like any other window.
                self.side.up = None;
                ctx.host_commands.push(HostCommand::Minimize);
                ctx.host_commands.push(HostCommand::Side(false));
                stays = false;
            }
            // Its button in the taskbar was clicked, which only a window has,
            // or it was called back from the tray.
            Some(was) if (asked && !was) || (self.side.gave && ctx.input.focused && !ctx.input.pointer.is_some_and(|p| p.y < ctx.screen.min.y + 130.0 && (p.x - ctx.screen.center().x).abs() < 220.0)) => self.pick_up(ctx, shell),
            Some(_) => {
                if !self.side.gave && self.side.hush.value > 0.98 {
                    glass_kit::win::give_way(shell.window);
                    self.side.gave = true;
                    ctx.input.focused = false;
                }
            }
        }
        ctx.stays_up = stays && (calls || shell.side());
        // In the call that is left of a window its button stays.
        self.reachable(ctx, shell, shell.side() && self.side.up != Some(false));
        let up = self.hushed();
        if std::mem::replace(&mut self.side.was_hushed, up) && !up {
            for k in self.shown.open.clone() {
                self.seen(k);
            }
        }
        let tuning = if up { Tuning::new(0.12, 1.0) } else { Tuning::new(0.36, 1.0) };
        if self.side.hush.step(up as u8 as f32, ctx.tuning(tuning), ctx.dt * shell.pace) {
            ctx.request_repaint();
        }
    }

    /// The window comes back from being only a call.
    pub(super) fn pick_up(&mut self, ctx: &mut Context, shell: &mut Shell) {
        if self.side.up.take() == Some(false) {
            shell.come_back(ctx);
        }
        self.side.down = false;
        self.dirty = true;
        ctx.request_repaint();
    }

    /// Before anything moves: whether there is a window, and where the sheet
    /// goes.
    pub(super) fn side_on(&mut self, ctx: &mut Context, shell: &mut Shell) {
        self.put_down(ctx, shell);
        if let Some(restore) = glass_kit::win::take_shortcut() {
            self.sidebar_shortcut(ctx, shell, restore);
        }
        if let Some(n) = self.side.show {
            ctx.request_repaint();
            if ctx.time > 1.0 + n as f64 * 0.6 {
                self.side.show = Some(n + 1);
                match n {
                    0 => _ = shell.go_aside(ctx),
                    1 => self.strip_open(true),
                    2 | 3 => self.open(ctx, shell, n - 2),
                    4 => self.close(1),
                    5 => self.open(ctx, shell, 1),
                    _ => self.side.show = None,
                }
            }
        }
        if let Some(off) = shell.shifted.take() {
            self.flow.shift(off);
            self.line.shift(off);
            self.sheet.shift(off);
            self.thumbs.values_mut().for_each(|r| *r = r.translate(off));
            self.field_at.iter_mut().for_each(|p| *p += off);
            self.body = shell.body;
            self.drag = None;
            self.dirty = true;
            if shell.side_there() && self.side.up.is_none() {
                self.shown.full = None;
                self.unphoto();
                self.side.open = std::mem::take(&mut self.side.summon);
                self.side.clear();
                self.accounts_page.panel.close();
                self.find_close();
            }
        }
        if !shell.side() {
            shell.side_goal = None;
            self.flow.side = None;
            return;
        }
        // Up through the edge, where the call hangs. What was open keeps its
        // place meanwhile, and is only not drawn.
        if self.side.up.is_some() {
            let s = ctx.screen;
            let goal = Rect::from_center_size(vec2(s.center().x, s.min.y - 40.0), vec2(146.0, 48.0));
            let body = if self.side.up == Some(false) { shell.home(ctx) } else { shell.body };
            shell.side_goal = Some((goal, 24.0, body));
            return;
        }
        // Linking a phone needs a window.
        if self.login.panel.on {
            self.aside_ends(ctx, shell);
            return;
        }
        let area = ctx.screen;
        let dt = ctx.dt * shell.pace;
        let moving = self.side.t.step(self.side.open as u8 as f32, ctx.tuning(Tuning::new(0.30, 1.0)), dt);
        if moving {
            ctx.request_repaint();
        }
        self.hand_on(ctx, shell);
        let (strip, drop) = (self.strip(area), self.edge_drop(area));
        let (goal, round) = if self.side.open { (strip, 34.0) } else { (drop, ROUND) };
        let (goal, round) = match self.side.hold {
            Some((_, off, true)) => {
                let (size, round) = if self.side.open { (goal.size(), round) } else { (Vec2::splat(DROP), DROP * 0.5) };
                (Rect::from_center_size(ctx.input.pointer.unwrap_or(self.side.at) + off, size), round)
            }
            _ => (goal, round),
        };
        self.side.at = goal.center();
        // Panels stand beside the strip.
        let wide = (area.width() - STRIP - 36.0).clamp(300.0, 1180.0);
        let x = if self.side.right { strip.min.x - 12.0 - wide } else { strip.max.x + 12.0 };
        let body = Rect { min: vec2(x, area.min.y + 12.0), max: vec2(x + wide, area.max.y - 12.0) };
        shell.side_goal = Some((goal, round, body));
        // Laid out in no space at all, chats would lose their places.
        if !fits(area) {
            self.side.tiny = true;
        } else if self.dirty | std::mem::take(&mut self.side.tiny) {
            self.dirty = true;
            self.lay_out(area, strip, drop);
        }
    }

    // Moving an open chat affects only the other floating chats. The strip,
    // search results and tucked contacts keep their existing targets.
    fn floating(&mut self, area: Rect, strip: Rect) -> (Vec<(usize, Rect)>, Option<usize>) {
        let size = vec2(CHAT.x.min(area.width() - 24.0), CHAT.y.min(area.height() - 24.0));
        // The strip needs its place while it is open.
        let mut free = area.shrink(10.0);
        if self.side.open {
            if self.side.right {
                free.max.x = strip.min.x - 12.0;
            } else {
                free.min.x = strip.max.x + 12.0;
            }
        }
        let y = within(strip.center().y, area.min.y + size.y * 0.5, area.max.y - size.y * 0.5);
        for &k in &self.shown.open {
            if self.side.spots.contains_key(&k) {
                continue;
            }
            // The first place beside the strip nobody has.
            let place = |n: usize| {
                let far = 12.0 + size.x * 0.5 + n as f32 * (size.x + 12.0);
                vec2(if self.side.right { strip.min.x - far } else { strip.max.x + far }, y)
            };
            let taken = |p: Vec2| self.shown.open.iter().filter_map(|o| self.side.spots.get(o)).any(|s| overlap(Rect::from_center_size(*s, size), Rect::from_center_size(p, size)));
            let p = (0..3).map(place).find(|p| !taken(*p)).unwrap_or(place(0));
            self.side.spots.insert(k, p);
        }
        self.side.spots.retain(|k, _| self.shown.open.contains(k));
        self.side.joined.retain(|(a, b)| self.shown.open.contains(a) && self.shown.open.contains(b));
        let mut all: Vec<(usize, Vec2)> = self.shown.open.iter().map(|k| (*k, self.side.spots[k])).collect();
        let held = self.drag.as_ref().filter(|d| d.moved && self.shown.open.contains(&d.who)).map(|d| d.who);
        apart(free, size, held.or(self.shown.focus).unwrap_or(0), &mut all);
        let mut chats: Vec<(usize, Rect)> = Vec::new();
        for (k, p) in all {
            // In your hand it goes where you want.
            let p = if held == Some(k) { self.side.spots[&k] } else { p };
            chats.push((k, Rect::from_center_size(p, size)));
        }
        (chats, held)
    }

    /// Where the people, the floating chats and the tucked ones go.
    fn lay_out(&mut self, area: Rect, strip: Rect, drop: Rect) {
        self.shown.full = None;
        self.shown.trim(room_for(area));
        self.side.tucked.retain(|k, _| !self.shown.open.contains(k));
        let (chats, held) = self.floating(area, strip);

        let half = TUCKED * 0.5;
        let mut tucked: Vec<(usize, Vec2)> = Vec::new();
        for right in [false, true] {
            let mut here: Vec<(usize, f32)> = self.side.tucked.iter().filter(|(_, t)| t.0 == right).map(|(k, t)| (*k, t.1)).collect();
            here.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
            let mine = right == self.side.right;
            let inside = half - 22.0;
            let x = match (right, mine && self.side.open) {
                (true, false) => area.max.x - inside,
                (true, true) => strip.min.x - 8.0 - half,
                (false, false) => area.min.x + inside,
                (false, true) => strip.max.x + 8.0 + half,
            };
            let mut last = f32::MIN;
            for (k, y) in here {
                let mut y = y.max(last + TUCKED + 10.0).clamp(area.min.y + half + 10.0, f32::MAX);
                // Not on the drop of the app.
                if mine && !self.side.open && (y - drop.center().y).abs() < (TALL + TUCKED) * 0.5 + 8.0 {
                    let far = (TALL + TUCKED) * 0.5 + 8.0;
                    y = if y < drop.center().y && drop.center().y - far > last + TUCKED + 10.0 { drop.center().y - far } else { drop.center().y + far };
                }
                last = y;
                tucked.push((k, vec2(x, y.min(area.max.y - half - 10.0))));
            }
        }
        let cells = if self.side.open {
            let rows = ((strip.height() - TOP - 14.0) / CELL.y).floor().max(1.0) as usize;
            let start = vec2(strip.center().x - CELL.x * 0.5, strip.min.y + TOP + FACE * 0.5 + 6.0);
            (0..rows * 2).map(|n| start + vec2((n % 2) as f32 * CELL.x, (n / 2) as f32 * CELL.y)).collect()
        } else {
            Vec::new()
        };
        self.flow.side = Some(flow::Side { chats, width: CHAT.x.min(area.width() - 24.0), tucked, cells, face: FACE, tucked_size: TUCKED, drop: if self.side.open { strip.center() } else { drop.center() }, held });
    }

    /// The drop at the edge, or the buttons of the strip. Below everything
    /// else on that layer.
    pub(super) fn side_face(&mut self, ctx: &mut Context, shell: &mut Shell, layer: usize) {
        if !shell.side() {
            return;
        }
        let r = shell.sheet_at;
        let id = Id::new("side");
        let hit = ctx.interact(id, r, Rect::EVERYTHING, layer, Sense::Drag);
        let t = self.side.t.value.clamp(0.0, 1.0);
        let small = !self.side.open;
        if small {
            ctx.focusable(id);
            if hit.hovered {
                ctx.cursor = Cursor::Pointer;
            }
        }
        if hit.pressed && let Some(p) = hit.pointer {
            self.side.hold = Some((p, r.center() - p, false));
        }
        if let Some((from, off, moved)) = self.side.hold {
            ctx.request_repaint();
            if let Some(p) = hit.pointer.filter(|p| (*p - from).length() > 7.0 && !moved) {
                let _ = p;
                self.side.hold = Some((from, off, true));
            }
            if hit.released || !hit.held {
                self.side.hold = None;
                if moved && let Some(p) = hit.pointer.or(Some(self.side.at)) {
                    let area = ctx.screen;
                    self.side.right = p.x > area.center().x;
                    self.side.y = ((p.y + off.y - area.min.y) / area.height().max(1.0)).clamp(0.05, 0.95);
                    shell.settings.set("side", if self.side.right { "right" } else { "left" });
                    shell.settings.set("side height", self.side.y);
                    self.dirty = true;
                } else if small && hit.released && (self.side.down || !self.hand.on()) {
                    self.strip_open(true);
                }
            }
        }
        if small && ctx.shows_focus(id) && (ctx.input.key(Key::Enter) || ctx.input.key(Key::Space)) {
            self.strip_open(true);
        }

        let gone = (1.0 - t * 2.5).clamp(0.0, 1.0) * (1.0 - smoothstep(TALL * 1.1, TALL * 1.8, r.width().max(r.height()) - 40.0 * self.hand.swell.value));
        if small && let Some(n) = ctx.access_node(id, Role::Button, r, layer) {
            n.label("Open WA Glass");
        }
        if gone > 0.01 {
            // The mark stays centered as messages arrive and the dot changes to a count.
            let c = r.intersect(ctx.screen).center();
            let new = self.teller.total_unread;
            let reveal = small && (hit.hovered || ctx.shows_focus(id)) && self.side.hold.is_none() && !self.hand.on();
            let mut p = ctx.painter(layer, Rect::EVERYTHING);
            p.opacity = gone;
            p.icon(c, 24.0, Icon::Chat, Color::WHITE);
            if new > 0 {
                let at = c - vec2(0.0, 23.0);
                if reveal {
                    let text = if new > 999 { "999+".into() } else { new.to_string() };
                    let l = ctx.text.layout(&text, &TextStyle::new(12.0).weight(Weight::Semibold));
                    let mut p = ctx.painter(layer, Rect::EVERYTHING);
                    p.opacity = gone;
                    p.text_centered(Rect::from_center_size(at, l.size), &l, MILK, 1.0);
                } else {
                    p.fill(Rect::from_center_size(at, Vec2::splat(5.0)), Corner::Capsule, MILK);
                }
            }
        }

        // The strip: its words come once it is nearly there.
        let strip = self.strip(ctx.screen);
        let near = 1.0 - ((r.center() - strip.center()).length() + (r.height() - strip.height()).abs()) / 160.0;
        let seen = if self.side.hold.is_some_and(|h| h.2) { 0.0 } else { ((t - 0.5) * 2.0).clamp(0.0, 1.0) * near.clamp(0.0, 1.0) };
        if seen < 0.01 {
            return;
        }
        let finding = (1.0 - self.find.wide.value * 1.6).clamp(0.0, 1.0);
        let field = self.find_at(strip, self.find.wide.value.max(0.0));
        self.find_bar(ctx, shell, layer, field, seen);
        if finding < 0.05 {
            return;
        }
        let mut ui = Ui::new(ctx, layer, id.with("ui"), r);
        ui.opacity = seen * finding;
        ui.enabled = self.side.open && !self.find.on;
        let clear = Color::TRANSPARENT;
        let at = |n: f32| vec2(strip.min.x + 38.0 + n * 53.0, strip.min.y + 34.0);
        let (away, back) = (if self.side.right { Icon::ChevronRight } else { Icon::ChevronLeft }, Icon::Grow);
        if tap(&mut ui, id.with("back"), at(0.0), 40.0, back, "Back to the window", clear, Color::WHITE) {
            self.aside_ends(ui.ctx, shell);
        }
        if tap(&mut ui, id.with("new"), at(1.0), 40.0, Icon::Plus, "New chat", clear, Color::WHITE) {
            self.pick_open(Rect::from_center_size(at(1.0), Vec2::splat(40.0)), Vec::new());
        }
        if tap(&mut ui, id.with("less"), at(3.0), 40.0, away, "Collapse", clear, Color::WHITE) {
            self.strip_open(false);
        }
        if self.dirty {
            ctx.request_repaint();
        }
    }

    /// The search button of the strip, or the field over its whole width.
    fn find_at(&self, s: Rect, w: f32) -> Rect {
        let (y, x) = (s.min.y + 34.0, s.min.x + 38.0 + 2.0 * 53.0);
        Rect { min: vec2(lerp(x - 21.0, s.min.x + 12.0, w), y - 21.0), max: vec2(lerp(x + 21.0, s.max.x - 12.0, w), y + 21.0) }
    }

    /// A chat, or somebody of the strip, in your hand or let go. Returns
    /// whether side mode took care of it.
    pub(super) fn side_drag(&mut self, ctx: &mut Context, shell: &mut Shell, d: &Drag, p: Vec2, done: bool) -> bool {
        if !shell.side() {
            return false;
        }
        let k = d.who;
        let open = self.shown.open.contains(&k);
        let area = ctx.screen;
        let size = vec2(CHAT.x.min(area.width() - 24.0), CHAT.y.min(area.height() - 24.0));
        // From its drop to its middle.
        let mut mid = p + d.off + size * 0.5 - vec2(flow::INSET, flow::RISE);
        let edge = if p.x < area.min.x + NEAR { Some(false) } else if p.x > area.max.x - NEAR { Some(true) } else { None };
        if open && d.moved {
            let raw = mid;
            let start = raw - p + d.from;
            let mut near = self.side.near.take().unwrap_or_else(|| {
                // Others may have been pushed since they got their places.
                if let Some(s) = &self.flow.side {
                    self.side.spots.extend(s.chats.iter().map(|(o, r)| (*o, r.center())));
                }
                self.shown.open.iter().copied().filter(|o| *o != k && self.side.spots.get(o).is_some_and(|a| magnet(start, *a, size.x, false).is_some())).collect()
            });
            let mut best = f32::INFINITY;
            for &other in &self.shown.open {
                if k == other { continue; }
                let Some(&anchor) = self.side.spots.get(&other) else { continue };
                let pair = (k.min(other), k.max(other));
                let joined = self.side.joined.contains(&pair);
                let mut target = magnet(raw, anchor, size.x, joined).filter(|_| edge.is_none());
                if !joined && near.contains(&other) {
                    if target.is_none() || pushed(raw, start, anchor) {
                        near.retain(|o| *o != other);
                    } else {
                        target = None;
                    }
                }
                if let Some(target) = target {
                    if !joined {
                        self.side.joined.push(pair);
                        self.teller.sounds.play(super::sounds::Cue::Snap);
                    }
                    let distance = (raw - target).length();
                    if distance < best {
                        // Let go while the glass is stretched, it pulls back.
                        mid = if done { beside(raw, anchor, size.x) } else { target };
                        best = distance;
                    }
                } else if joined {
                    self.side.joined.retain(|&j| j != pair);
                    self.teller.sounds.play(super::sounds::Cue::Unsnap);
                }
            }
            self.side.near = Some(near);
        }
        if !done {
            if open && d.moved && self.side.spots.get(&k) != Some(&mid) {
                self.side.spots.insert(k, mid);
                if !self.dirty && self.flow.side.is_some() && self.flow.drain.is_none() {
                    let (chats, held) = self.floating(area, self.strip(area));
                    self.flow.move_floating(chats, held, ctx.theme.reduce_motion);
                } else {
                    self.dirty = true;
                }
            }
            return open;
        }
        self.dirty = true;
        match (d.moved, edge) {
            (false, _) => self.open(ctx, shell, k),
            (true, Some(right)) => {
                self.close(k);
                self.side.tucked.insert(k, (right, p.y));
            }
            (true, None) if open => {
                // The others keep the places they were pushed to.
                self.side.spots.insert(k, mid);
                self.shown.focus = Some(k);
                if let Some(s) = &self.flow.side {
                    for (o, r) in s.chats.iter().filter(|c| c.0 != k) {
                        self.side.spots.insert(*o, r.center());
                    }
                }
            }
            (true, None) => {
                let strip = self.strip(area);
                if !self.side.open || !strip.contains(p) {
                    self.open(ctx, shell, k);
                    self.side.spots.insert(k, mid);
                }
            }
        }
        true
    }

    /// The photo beside its chat, on the side with more room.
    pub(super) fn photo_beside(&self, area: Rect, k: usize, shape: f32) -> Rect {
        let b = &self.flow.blobs[k];
        let chat = Rect::from_center_size(vec2(b.cx.goal, b.cy.goal), vec2(b.w.goal, b.h.goal));
        let strip = self.strip(area);
        let (mut from, mut to) = (area.min.x + 16.0, area.max.x - 16.0);
        if self.side.open {
            if self.side.right {
                to = strip.min.x - 12.0;
            } else {
                from = strip.max.x + 12.0;
            }
        }
        let (left, right) = (chat.min.x - 14.0 - from, to - chat.max.x - 14.0);
        let (room, at_left) = if left > right { (left, true) } else { (right, false) };
        let tall = area.height() - 60.0;
        // Without room beside it, it lies over the chat.
        if room < 260.0 {
            let w = (area.width() - 60.0).min(620.0).min(tall * shape);
            return Rect::from_center_size(area.center(), vec2(w, w / shape));
        }
        let w = room.min(680.0).min(tall * shape);
        let h = w / shape;
        let x = if at_left { chat.min.x - 14.0 - w } else { chat.max.x + 14.0 };
        let y = (chat.center().y - h * 0.5).clamp(area.min.y + 20.0, (area.max.y - 20.0 - h).max(area.min.y + 20.0));
        Rect::from_min_size(vec2(x, y), vec2(w, h))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapping_has_room_to_stretch_before_releasing() {
        let at = vec2(650.0, 380.0);
        for sign in [-1.0, 1.0] {
            let near = |gap| at + vec2(sign * (CHAT.x + gap), 15.0);
            assert_eq!(magnet(near(26.0), at, CHAT.x, false), Some(at + vec2(sign * (CHAT.x + 12.0), 0.0)));
            assert!(magnet(near(72.0), at, CHAT.x, true).is_some());
            assert!(magnet(near(72.0), at, CHAT.x, false).is_none());
            assert!(magnet(near(110.0), at, CHAT.x, true).is_none());
            assert!(magnet(at, at, CHAT.x, true).is_none());
        }
    }

    #[test]
    fn a_neighbour_only_catches_what_is_pushed_towards_it() {
        let at = vec2(650.0, 380.0);
        for sign in [-1.0, 1.0] {
            let start = beside(at + vec2(sign * 500.0, 0.0), at, CHAT.x);
            assert_eq!(start, at + vec2(sign * (CHAT.x + 12.0), 0.0));
            let moved = |by: f32| start + vec2(sign * by, 6.0);
            assert!([0.0, 20.0, 31.0, -7.0].iter().all(|by| !pushed(moved(*by), start, at)));
            assert!(pushed(moved(-10.0), start, at) && magnet(moved(-10.0), at, CHAT.x, false).is_some());
        }
    }

    /// A minimized window has 26 points: the bounds were 60 and -34 there, and
    /// `clamp` ended the app.
    #[test]
    fn no_screen_is_too_small() {
        assert_eq!(within(5.0, 60.0, -34.0), 13.0);
        assert_eq!(within(f32::NAN, 0.0, 10.0), 5.0);
        assert_eq!((within(-1.0, 0.0, 10.0), within(4.0, 0.0, 10.0), within(11.0, 0.0, 10.0)), (0.0, 4.0, 10.0));
        for h in [0.0, 1.0, 17.333, 26.0, 119.0, 120.0, 500.5, 653.3333, 1032.0] {
            for w in [0.0, 1.0, 160.0, 1920.0] {
                for at in [vec2(0.0, 0.0), vec2(-32000.0, -32000.0)] {
                    let area = Rect::from_min_size(at, vec2(w, h));
                    for (right, down) in [(true, 0.05), (false, 0.5), (true, 0.95)] {
                        let all = [strip_in(area, right, down), notch_in(area, right, down, 0.0, false), notch_in(area, right, down, 1.2, true)];
                        assert!(all.iter().all(|r| r.center().x.is_finite() && r.center().y.is_finite() && r.height() > 0.0), "{area:?}: {all:?}");
                    }
                }
            }
        }
        assert!(!fits(rect(0.0, 0.0, 160.0, 26.0)) && fits(rect(0.0, 0.0, 900.0, 600.0)));
    }

    /// Where there is room, the notch and the strip stay on the screen.
    #[test]
    fn the_notch_stays_on_the_screen() {
        let area = rect(0.0, 0.0, 1240.0, 820.0);
        for down in [0.0, 0.05, 0.5, 0.95, 1.0] {
            for right in [false, true] {
                for r in [notch_in(area, right, down, 0.0, false), strip_in(area, right, down)] {
                    assert!(r.min.y >= 12.0 && r.max.y <= 808.0 && r.intersects(&area), "{r:?}");
                }
            }
        }
    }

    /// Wherever chats are dropped, they end beside each other on the screen.
    #[test]
    fn chats_push_each_other() {
        // The whole screen, and the one with the strip.
        for area in [rect(10.0, 10.0, 1680.0, 1000.0), rect(10.0, 10.0, 1436.0, 1000.0)] {
        for x in (0..1700).step_by(170) {
            for y in (0..1000).step_by(200) {
                let mut all = vec![(4, vec2(500.0, 400.0)), (2, vec2(900.0, 500.0)), (7, vec2(x as f32, y as f32))];
                apart(area, CHAT, 7, &mut all);
                for (n, a) in all.iter().enumerate() {
                    let r = Rect::from_center_size(a.1, CHAT);
                    assert!(area.expand(1.0).contains(r.min) && area.expand(1.0).contains(r.max), "{all:?}");
                    assert!(all[n + 1..].iter().all(|b| !overlap(r, Rect::from_center_size(b.1, CHAT))), "{x} {y}: {all:?}");
                }
            }
        }
        }
    }
}
