//! Handing a file over from the edge of the screen. A file held over the drop
//! brings out the people you talk to most. Let go on somebody, or picked in
//! the list, they become beads on a low pool that grows out of the edge, with
//! what is to be sent. Nothing leaves before Send is clicked.

use glass_kit::prelude::*;
use glass_kit::rust_glass::accessibility::Role;
use glass_kit::rust_glass::animation::SpringRect;
use glass_kit::shell::{RIM, rim};

use super::people::{INK, MILK};
use super::side::within;
use super::water::DARK;
use super::{Pools, media, tap};
use crate::model::{PersonId, is_chat};

/// The pool, as far as it is on the screen.
const POOL: Vec2 = vec2(396.0, 206.0);
const FACE: f32 = 74.0;
/// How far from the edge the people stand, and at which angles.
const ARCS: [(f32, &[f32]); 3] = [(138.0, &[0.0, -60.0, 60.0]), (262.0, &[0.0, -31.0, 31.0, -62.0, 62.0]), (386.0, &[-10.5, 10.5, -31.5, 31.5, -52.5, 52.5])];
/// The third arc needs a tall screen.
const TALL: f32 = 860.0;
/// A file that left comes back in this time, or everybody goes in again.
const WAITS: f64 = 0.9;
/// What was done stands there for so long.
const BYE: f64 = 2.2;
/// So many faces are on the rim, the others are a number.
const RIMS: usize = 3;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Step {
    #[default]
    Off,
    /// Who gets it: the people around the edge.
    Choose,
    /// The list of everybody is open.
    List,
    Pool,
}

/// A drop on its way: its middle and its size.
struct Bob {
    who: Option<usize>,
    at: SpringRect,
}

pub struct Hand {
    pub step: Step,
    /// Who gets it.
    pub to: Vec<usize>,
    /// The people that came out, the first ones nearest to the edge.
    near: Vec<usize>,
    bobs: Vec<Bob>,
    pool: SpringRect,
    /// How much of the pool there is.
    t: Spring,
    /// The drop of the app swells under a file.
    pub swell: Spring,
    /// Since when a file is over the drop, and when it was seen last.
    over: Option<f64>,
    seen: f64,
    /// Nothing was let go yet, it is only held there.
    held: bool,
    /// What was done, and when.
    bye: Option<(String, f64)>,
    /// The glass of the edge drop makes room.
    pub hides: bool,
}

impl Default for Hand {
    fn default() -> Self {
        Self { step: Step::Off, to: Vec::new(), near: Vec::new(), bobs: Vec::new(), pool: SpringRect::new(Rect::ZERO), t: Spring::new(0.0), swell: Spring::new(0.0), over: None, seen: 0.0, held: false, bye: None, hides: false }
    }
}

impl Hand {
    pub fn on(&self) -> bool {
        self.step != Step::Off
    }
}

/// Where the people stand around `hub`, the first place is for the search.
fn places(hub: Vec2, right: bool, tall: bool) -> Vec<Vec2> {
    let way = if right { -1.0 } else { 1.0 };
    ARCS.iter()
        .take(if tall { 3 } else { 2 })
        .flat_map(|(r, all)| all.iter().map(move |a| (r, a.to_radians())))
        .map(|(r, a)| hub + vec2(a.cos() * r * way, a.sin() * r))
        .collect()
}

impl Pools {
    /// A file was let go somewhere. Returns whether that was handled here.
    pub(super) fn hand_drop(&mut self, ctx: &mut Context, shell: &mut Shell, path: &std::path::Path) -> bool {
        let Some(p) = ctx.files_over.filter(|_| shell.side() && !self.parcel.panel.on) else { return false };
        if self.hand.on() && !self.hand.held {
            self.hand_add(ctx, shell, path);
            return true;
        }
        if !self.hand.on()
            && let Some(&k) = self.shown.open.iter().find(|k| self.flow.blobs[**k].card().contains(p))
        {
            // On a chat that floats: it goes there as always.
            self.shown.focus = Some(k);
            return false;
        }
        let who = self.hand_under(p);
        self.hand_begin(ctx);
        self.hand.held = false;
        self.parcel.text.clear();
        if let Some(k) = who {
            self.hand.to = vec![k];
            self.hand.step = Step::Pool;
            self.parcel.focus = true;
        }
        self.hand_add(ctx, shell, path);
        if self.parcel.items.is_empty() {
            self.hand_off();
        }
        true
    }

    fn hand_add(&mut self, ctx: &mut Context, shell: &mut Shell, path: &std::path::Path) {
        self.parcel.hd = shell.settings.read("hd photos").unwrap_or(false);
        self.parcel.once = false;
        self.add_item(shell, path);
        // The keys belong to it now.
        glass_kit::win::show(shell.window);
        ctx.request_repaint();
    }

    /// Who is there, in the arcs, in the strip or in the edge.
    fn hand_under(&self, p: Vec2) -> Option<usize> {
        if self.hand.on() {
            return self.hand.bobs.iter().find(|b| b.who.is_some() && (b.at.rect().center() - p).length() < FACE * 0.62).and_then(|b| b.who);
        }
        (0..self.chats.len()).find(|&k| {
            let b = &self.flow.blobs[k];
            b.size() > 30.0 && is_chat(&self.chats[k].row.id) && (b.head() - p).length() < b.size() * 0.55
        })
    }

    fn hand_begin(&mut self, ctx: &mut Context) {
        if self.side.open || self.side.down {
            self.strip_open(false);
        }
        self.unpack();
        let mut near: Vec<usize> = (0..self.chats.len())
            .filter(|&k| {
                let c = &self.chats[k];
                !c.gone && !c.row.locked && !c.row.archived && is_chat(&c.row.id)
            })
            .collect();
        near.sort_by_key(|k| std::cmp::Reverse((self.chats[*k].row.pinned, self.chats[*k].row.last)));
        near.truncate(ARCS.iter().map(|a| a.1.len()).sum::<usize>() - 1);
        self.hand.near = near;
        self.hand.to.clear();
        (self.hand.step, self.hand.held, self.hand.bye) = (Step::Choose, true, None);
        self.dirty = true;
        ctx.request_repaint();
    }

    /// Nothing is sent. The files stay where they are on this PC.
    pub(super) fn hand_off(&mut self) {
        if !self.hand.on() {
            return;
        }
        (self.hand.step, self.hand.over) = (Step::Off, None);
        self.parcel.text.clear();
        self.unpack();
        self.dirty = true;
    }

    /// The list with everybody. Who gets it already is ticked, at the top.
    fn hand_list(&mut self, ctx: &mut Context, from: Rect) {
        self.pick_open(from, Vec::new());
        self.pick.several = true;
        self.pick.ticks = self.hand.to.iter().map(|k| self.chats[*k].row.id.clone()).collect();
        let first = self.pick.ticks.clone();
        self.pick_rows.sort_by_key(|r| !first.contains(&r.id));
        self.hand.step = Step::List;
        ctx.request_repaint();
    }

    /// They were ticked in the list.
    pub(super) fn hand_to(&mut self, ctx: &mut Context, to: Vec<PersonId>) {
        self.hand.to = to.iter().map(|id| self.chat_or_new(id)).collect();
        self.hand.step = if self.hand.to.is_empty() { Step::Choose } else { Step::Pool };
        self.parcel.focus = true;
        ctx.request_repaint();
    }

    /// Before the drop at the edge finds its place.
    pub(super) fn hand_on(&mut self, ctx: &mut Context, shell: &mut Shell) {
        if !shell.side() || self.side.up.is_some() {
            if !shell.side() {
                self.hand_off();
            }
            return;
        }
        let h = &mut self.hand;
        let near = ctx.files_over.is_some_and(|p| shell.sheet_at.expand(16.0).contains(p)) && !self.side.open;
        let hot = near && !h.on();
        if h.swell.step(hot as u8 as f32, ctx.tuning(Tuning::new(0.34, 0.62)), ctx.dt * shell.pace) {
            ctx.request_repaint();
        }
        if ctx.files_over.is_some() {
            h.seen = ctx.time;
            ctx.request_repaint();
        }
        if !hot {
            h.over = None;
        } else if ctx.time - *h.over.get_or_insert(ctx.time) > 0.22 {
            self.hand_begin(ctx);
        }
        let h = &mut self.hand;
        if h.on() && h.held {
            if ctx.time - h.seen > WAITS {
                self.hand_off();
            } else {
                ctx.request_repaint();
            }
        }
        let h = &mut self.hand;
        if h.bye.as_ref().is_some_and(|b| ctx.time - b.1 > BYE) {
            h.bye = None;
        }
        // Also when the list is just closed, who is ticked counts. Without
        // anybody it is asked again, and the files wait.
        if h.step == Step::List && !self.pick.panel.on {
            let to = std::mem::take(&mut self.pick.ticked);
            self.hand_to(ctx, to);
        }
        let h = &mut self.hand;
        h.hides = matches!(h.step, Step::Pool | Step::List) || h.bye.is_some();
    }

    /// The face of a person or the three of a group.
    fn hand_face(&self, ui: &mut Ui, at: Vec2, size: f32, k: usize) {
        let c = &self.chats[k];
        let letter = TextStyle::new(40.0).weight(Weight::Semibold);
        let mut one = |f: &super::talk::Face, at: Vec2, size: f32| {
            let r = Rect::from_center_size(at, Vec2::splat(size));
            if let Some(i) = f.image {
                return ui.painter().image(r, Corner::Capsule, i, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
            }
            let l = ui.layout_text(&f.letter, &letter);
            let mut p = ui.painter();
            p.fill(r, Corner::Capsule, f.color);
            p.text_centered(r, &l, INK, size * 0.42 / 40.0);
        };
        if c.group() && c.faces.len() > 1 {
            for (f, o) in c.faces.iter().zip([vec2(-0.21, -0.18), vec2(0.21, -0.15), vec2(-0.03, 0.22)]) {
                one(f, at + o * size, size * 0.42);
            }
        } else if let Some(f) = c.faces.first() {
            one(f, at, size);
        }
    }

    pub(super) fn hand_page(&mut self, ctx: &mut Context, shell: &mut Shell) {
        if !shell.side() {
            return;
        }
        let dt = ctx.dt * shell.pace;
        let (screen, right) = (ctx.screen, self.side.right);
        let tall = screen.height() > TALL;
        let edge = if right { screen.max.x } else { screen.min.x };
        let way = if right { -1.0 } else { 1.0 };
        let y = self.side.at.y;
        let step = self.hand.step;
        let bye = self.hand.bye.clone().map(|b| b.0);

        // Where everything goes.
        let half = (if tall { 306.0 } else { 232.0 }) + FACE * 0.5 + 26.0;
        let hub = vec2(edge, if screen.height() > half * 2.0 { y.clamp(screen.min.y + half - 14.0, screen.max.y - half) } else { screen.center().y - 8.0 });
        let word = bye.as_ref().map(|b| ctx.text.layout(b, &TextStyle::new(14.5).weight(Weight::Semibold)));
        let size = match &word {
            Some(l) => vec2(l.size.x + 52.0, 48.0),
            None => POOL,
        };
        let mid = if word.is_some() { y } else { within(y, screen.min.y + POOL.y * 0.5 + 16.0, screen.max.y - POOL.y * 0.5 - 40.0) };
        // The pool goes on beyond the edge, so it has no corners there.
        let long = size + vec2(60.0, 0.0);
        let there = step == Step::Pool || word.is_some();
        let rest = Rect::from_center_size(vec2(edge - way * 40.0, y), vec2(50.0, 60.0));
        let goal = if there { Rect::from_center_size(vec2(edge + way * (size.x - 30.0 - size.x * 0.5), mid), long) } else { rest };
        let h = &mut self.hand;
        if h.t.value < 0.004 && there {
            h.pool = SpringRect::new(rest);
        }
        let form = if there { Tuning::new(0.30, 1.0) } else { Tuning::new(0.24, 1.0) };
        let mut moving = h.t.step(there as u8 as f32, ctx.tuning(form), dt);
        moving |= h.pool.step_within(goal, ctx.tuning(Tuning::new(0.40, 0.84)), ctx.tuning(Tuning::new(0.44, 0.82)), dt, 0.05);
        let pool = h.pool.rect();
        let t = h.t.value.clamp(0.0, 1.0);

        // Everybody has a drop: in the arcs, on the rim, or in the edge.
        let mut want: Vec<(Option<usize>, Vec2, f32)> = Vec::new();
        match step {
            Step::Choose => {
                let all = places(hub, right, tall);
                want.push((None, all[0], 58.0));
                want.extend(h.near.iter().zip(&all[1..]).map(|(k, p)| (Some(*k), *p, FACE)));
            }
            Step::Pool => {
                let n = h.to.len().min(RIMS);
                let (d, gap) = if n > 1 { (58.0, 60.0) } else { (76.0, 0.0) };
                let x = if right { pool.min.x } else { pool.max.x };
                want.extend(h.to.iter().take(n).enumerate().map(|(i, k)| (Some(*k), vec2(x, pool.center().y + gap * (i as f32 - (n as f32 - 1.0) * 0.5)), d)));
            }
            _ => {}
        }
        for (who, _, _) in &want {
            if !h.bobs.iter().any(|b| b.who == *who) {
                h.bobs.push(Bob { who: *who, at: SpringRect::new(Rect::from_center_size(vec2(edge - way * 20.0, y), Vec2::splat(4.0))) });
            }
        }
        let aim = ctx.files_over.or(ctx.input.pointer);
        for b in &mut h.bobs {
            let to = want.iter().find(|w| w.0 == b.who).map(|w| (w.1, w.2));
            let (p, s) = to.unwrap_or((vec2(edge - way * 30.0, y), 2.0));
            let near = to.is_some() && step == Step::Choose && aim.is_some_and(|a| (a - p).length() < s * 0.62);
            let s = s * if near { 1.12 } else { 1.0 };
            let go = if step == Step::Pool { Tuning::new(0.38, 0.86) } else { Tuning::new(0.42, 0.78) };
            moving |= b.at.step_within(Rect::from_center_size(p, Vec2::splat(s)), ctx.tuning(go), ctx.tuning(go), dt, 0.05);
        }
        h.bobs.retain(|b| want.iter().any(|w| w.0 == b.who) || b.at.rect().width() > 6.0);
        if moving {
            ctx.request_repaint();
        }
        if t < 0.004 && h.bobs.is_empty() {
            return;
        }

        // One piece of glass: what touches runs together.
        let id = Id::new("hand");
        let layer = ctx.layer(id, Order::Window);
        let tint = Some(DARK.alpha(0.70));
        let mut shapes = Vec::new();
        let column = edge + way * 38.0;
        let bead = vec2(column, pool.max.y + 2.0);
        if t > 0.004 {
            let r = 40.0f32.min(pool.height() * 0.5);
            shapes.push(GlassShape::new(pool, Corner::Radius(r)).tint(tint));
            shapes.push(rim(screen, vec2(edge, pool.center().y), pool.height() - 40.0).tint(tint).join(RIM));
            if word.is_none() && step == Step::Pool {
                shapes.push(GlassShape::new(Rect::from_center_size(bead, Vec2::splat(58.0 * t)), Corner::Capsule).tint(tint).join(22.0));
            }
        }
        for b in &h.bobs {
            let r = b.at.rect();
            let on_rim = step == Step::Pool && b.who.is_some_and(|k| h.to.contains(&k)) && t > 0.3;
            let c = GlassShape::new(r.expand(if on_rim { 3.0 } else { 0.0 }), Corner::Capsule).tint(tint);
            // On the rim it belongs to the pool, elsewhere it is on its own.
            if on_rim { shapes.insert(1, c.join(24.0)) } else { shapes.push(c.join(0.0)) }
        }
        let mut m = shell.tune.control();
        m.blur += 5.0;
        let mut g = Glass::group(shapes, m).fuse(14.0);
        g.each = true;
        ctx.prepare_glass(id, &mut g, false);
        ctx.painter(layer, screen).glass(&g);
        if there {
            ctx.interact(id.with("block"), pool.intersect(screen), Rect::EVERYTHING, layer, Sense::Click);
        }

        let mut ui = Ui::new(ctx, layer, id.with("ui"), screen);
        ui.surface = Surface::Glass { dark: 1.0 };
        let (mut picked, mut search, mut edit) = (None, false, false);
        let more = self.hand.to.len().saturating_sub(RIMS);
        for (n, b) in self.hand.bobs.iter().enumerate() {
            let r = b.at.rect();
            let (c, s) = (r.center(), r.width());
            if s < 8.0 {
                continue;
            }
            let bid = id.with(("bob", b.who));
            let live = matches!(step, Step::Choose | Step::Pool) && want.iter().any(|w| w.0 == b.who);
            ui.enabled = live;
            let hit = ui.interact(bid, r, Sense::Click);
            if live {
                ui.ctx.focusable(bid);
            }
            let name = b.who.map_or("Search", |k| &self.chats[k].name);
            let says = match (step, b.who) {
                (Step::Pool, _) => format!("Change who to send to: {name}"),
                (_, None) => "Search all chats".into(),
                _ => format!("Send to {name}"),
            };
            if live && let Some(a) = ui.access(bid, Role::Button, r) {
                a.label(&says);
            }
            if hit.hovered {
                ui.ctx.cursor = Cursor::Pointer;
            }
            match b.who {
                Some(k) => self.hand_face(&mut ui, c, s * 0.9, k),
                None => ui.painter().icon(c, 23.0 * s / 58.0, Icon::Search, Color::WHITE),
            }
            let file = step == Step::Choose && ui.ctx.files_over.is_some_and(|p| (p - c).length() < FACE * 0.62);
            let ring = ui.ctx.animate_bool(bid.with("ring"), live && (hit.hovered || file || ui.ctx.shows_focus(bid)), Tuning::SNAP).clamp(0.0, 1.0);
            ui.painter().stroke(r.shrink(1.0), Corner::Capsule, 2.5, MILK.alpha(ring));
            let named = ui.ctx.animate_bool(bid.with("name"), step == Step::Choose && live, Tuning::SMOOTH).clamp(0.0, 1.0);
            if named > 0.02 {
                let short = b.who.map_or("Search", |k| &self.chats[k].short);
                let l = fit(&mut ui, short, &TextStyle::new(13.5).weight(Weight::Semibold), 116.0);
                let at = Rect::from_min_size(vec2(c.x - l.size.x * 0.5, r.max.y + 4.0), l.size);
                let mut p = ui.painter();
                p.shadow(at.expand2(vec2(3.0, -2.0)), Corner::Capsule, 7.0, Color::black(0.42 * named));
                p.text(at.min, &l, Color::white(named));
            }
            if step == Step::Pool && more > 0 && b.who == self.hand.to.get(RIMS - 1).copied() {
                let l = ui.layout_text(&format!("+{more}"), &TextStyle::new(12.0).weight(Weight::Semibold));
                let r = Rect::from_center_size(c + vec2(0.0, s * 0.5 + 3.0), vec2(l.size.x + 14.0, 21.0));
                ui.painter().fill(r, Corner::Capsule, MILK);
                ui.painter().text_centered(r, &l, INK, 1.0);
            }
            if hit.clicked {
                match (step, b.who) {
                    (Step::Pool, _) => edit = true,
                    (_, None) => search = true,
                    _ => picked = Some(n),
                }
            }
        }
        ui.enabled = true;

        if let Some(l) = &word {
            ui.opacity = smoothstep(0.75, 1.0, 1.0 - (pool.width() - long.x).abs() / 120.0);
            let x = edge + way * (size.x * 0.5 - 3.0);
            ui.painter().text(vec2(x - l.size.x * 0.5, pool.center().y - l.size.y * 0.5), l, Color::WHITE);
            return;
        }
        let shown = smoothstep(0.55, 0.98, t) * (1.0 - ((pool.width() - long.x).abs() / 90.0).clamp(0.0, 1.0));
        let (mut send, mut close, mut plus, mut less) = (false, false, false, None);
        if step == Step::Pool && shown > 0.01 {
            ui.opacity = shown;
            // Between the faces on the rim and the buttons at the edge.
            let (x0, x1) = if right { (pool.min.x + 54.0, column - 34.0) } else { (column + 34.0, pool.max.x - 54.0) };
            let inner = Rect { min: vec2(x0, pool.min.y + 20.0), max: vec2(x1, pool.max.y - 18.0) };
            let names = match &self.hand.to[..] {
                [k] => format!("To {}", self.chats[*k].name),
                [a, b] => format!("To {} and {}", self.chats[*a].short, self.chats[*b].short),
                all => format!("To {} and {} more", self.chats[all[0]].short, all.len() - 1),
            };
            let parcel = &mut self.parcel;
            parcel.at = parcel.at.min(parcel.items.len().saturating_sub(1));
            let several = parcel.items.len() > 1;
            let view = Rect::from_min_size(inner.min, vec2(92.0, 116.0));
            let x = view.max.x + 14.0;
            let wide = inner.max.x - x;
            if let Some(i) = parcel.items.get(parcel.at) {
                let grow = ui.ctx.animate(id.with(("view", &i.path)), 1.0, Tuning::SMOOTH);
                let r = view.scale_from_center(grow, grow);
                match i.picture.or(i.page) {
                    Some((picture, shape)) => ui.painter().image(r, 14.0, picture, cover(shape, r), Color::WHITE),
                    None => {
                        ui.painter().fill(r, 14.0, Color::white(0.12));
                        ui.painter().icon(r.center(), 34.0, if i.photo { Icon::Photo } else { Icon::File }, Color::WHITE);
                    }
                }
                if several && tap(&mut ui, id.with("less"), view.max - Vec2::splat(18.0), 28.0, Icon::Trash, "Remove this one", INK.alpha(0.7), Color::WHITE) {
                    less = Some(parcel.at);
                }
                let a = fit(&mut ui, &names, &TextStyle::new(13.0).weight(Weight::Medium), wide);
                let b = fit(&mut ui, &i.name, &TextStyle::new(15.0).weight(Weight::Semibold), wide);
                let about = match i.part {
                    Some(p) if p > 0.0 => format!("Preparing, {:.0} %", p * 100.0),
                    _ => media::size_word(i.size),
                };
                let c = ui.layout_text(&about, &TextStyle::new(13.0));
                let mut p = ui.painter();
                p.text(vec2(x, inner.min.y), &a, Color::white(0.80));
                p.text(vec2(x, inner.min.y + 21.0), &b, Color::WHITE);
                p.text(vec2(x, inner.min.y + 42.0), &c, Color::white(0.78));
            }
            if several {
                let step = ((wide + 8.0) / parcel.items.len() as f32).min(44.0);
                for (n, i) in parcel.items.iter().enumerate() {
                    let r = Rect::from_min_size(vec2(x + step * n as f32, view.max.y - 44.0), vec2((step - 8.0).max(5.0), 44.0));
                    let tid = id.with(("item", &i.path));
                    let press = ui.interact(tid, r, Sense::Click);
                    ui.ctx.focusable(tid);
                    if let Some(a) = ui.access(tid, Role::Button, r) {
                        a.label(&i.name);
                    }
                    if press.hovered {
                        ui.ctx.cursor = Cursor::Pointer;
                    }
                    if press.clicked {
                        parcel.at = n;
                    }
                    let on = ui.ctx.animate_bool(tid.with("on"), n == parcel.at, Tuning::SNAP);
                    let mut p = ui.painter();
                    p.fill(r, 9.0, Color::white(0.12));
                    match i.picture.or(i.page) {
                        Some((picture, shape)) => p.image(r, 9.0, picture, cover(shape, r), Color::WHITE),
                        None => p.icon(r.center(), 17.0, Icon::File, Color::WHITE),
                    }
                    p.stroke(r.expand(1.5), 10.0, 2.0, MILK.alpha(on));
                }
            }
            // A line to write on, as wide as there is room.
            let high = ui.ctx.theme.control_height;
            let place = Rect { min: vec2(inner.min.x + 2.0, inner.max.y - high + 4.0), max: vec2(inner.max.x, inner.max.y + 4.0) };
            let enter = ui.ctx.input.key(Key::Enter);
            let e = ui.in_rect("hand text", place, |ui| ui.add(TextEdit::new(&mut parcel.text).bare().width(place.width() - 4.0)));
            if parcel.text.is_empty() {
                let l = ui.layout_text("Add a caption", &TextStyle::new(ui.ctx.theme.body_size));
                ui.painter().text(vec2(place.min.x + 1.0, place.center().y - l.size.y * 0.5), &l, Color::white(0.74));
            }
            if std::mem::take(&mut parcel.focus) {
                ui.ctx.set_focus(Some(e.id));
            }
            close = tap(&mut ui, id.with("close"), vec2(column, pool.min.y + 34.0), 38.0, Icon::Close, "Cancel", Color::TRANSPARENT, Color::WHITE);
            plus = tap(&mut ui, id.with("plus"), vec2(column, pool.center().y), 42.0, Icon::Plus, "Add another file", Color::white(0.15), Color::WHITE);
            let what = if self.hand.to.len() > 1 { format!("Send to {} chats", self.hand.to.len()) } else { "Send".into() };
            send = tap(&mut ui, id.with("send"), bead, 44.0, Icon::Send, &what, MILK, INK) || (enter && e.focused);
        }

        // What was clicked.
        if search || edit {
            let from = Rect::from_center_size(if edit { vec2(if right { pool.min.x } else { pool.max.x }, pool.center().y) } else { hub }, Vec2::splat(50.0));
            return self.hand_list(ctx, from);
        }
        if let Some(k) = picked.and_then(|n| self.hand.bobs[n].who) {
            self.hand.to = vec![k];
            self.hand.step = Step::Pool;
            self.parcel.focus = true;
            ctx.request_repaint();
        }
        if plus {
            self.hand_more(shell);
        }
        if let Some(n) = less {
            let i = self.parcel.items.remove(n);
            self.trash.extend(i.picture.into_iter().chain(i.page).map(|p| p.0));
            ctx.request_repaint();
        }
        if send && !self.parcel.items.iter().all(|i| i.part.is_none()) {
            shell.say("Still preparing it");
        } else if send && !self.parcel.items.is_empty() {
            let to = self.hand.to.clone();
            self.send_parcel(ctx, &to, true);
            let who = if let [k] = to[..] { self.chats[k].short.clone() } else { format!("{} chats", to.len()) };
            self.hand_off();
            self.hand.bye = Some((format!("Sending to {who}"), ctx.time));
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(BYE + 0.02));
        } else if close || (matches!(step, Step::Choose | Step::Pool) && !self.pick.panel.there() && ctx.input.take_key(Key::Escape)) {
            self.hand_off();
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nobody stands on somebody else, and the names have room.
    #[test]
    fn people_around_the_edge_have_room() {
        for right in [true, false] {
            let all = places(vec2(1000.0, 500.0), right, true);
            assert_eq!(all.len(), 14);
            for (n, a) in all.iter().enumerate() {
                assert!((a.x < 1000.0 - 40.0) == right);
                for b in &all[n + 1..] {
                    let d = *a - *b;
                    assert!(d.length() > FACE + 20.0, "{a:?} {b:?}");
                    assert!(d.x.abs() > 60.0 || d.y.abs() > FACE + 22.0, "{a:?} {b:?}");
                }
            }
        }
    }
}
