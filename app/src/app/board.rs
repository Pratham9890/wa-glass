//! The page with what people posted. Everybody is a drop that is filled with
//! their picture, their face is a small drop at its side. A click opens it as a
//! pool, up to three side by side, and the others wait in a row below.

use glass_kit::prelude::*;
use glass_kit::rust_glass::accessibility::Role;
use glass_kit::rust_glass::context::Cursor;
use glass_kit::rust_glass::paint::Feather;

use super::flow::{self, Value};
use super::people::{INK, MILK};
use super::sheets::Page;
use super::updates::{self, Poster};
use super::water::DARK;
use super::{Pools, form, tap};
use crate::model::*;

/// The size of the design. Places are scaled from it to the real window.
const DESIGN: Vec2 = vec2(1200.0, 752.0);
/// Middle and size of the first ones, the newest is the largest.
const PLACES: [[f32; 3]; 8] = [
    [290.0, 250.0, 250.0],
    [585.0, 215.0, 206.0],
    [845.0, 275.0, 176.0],
    [1050.0, 225.0, 138.0],
    [520.0, 500.0, 150.0],
    [190.0, 515.0, 108.0],
    [735.0, 530.0, 104.0],
    [930.0, 500.0, 92.0],
];
/// So many of the others are in one line.
const ACROSS: usize = 5;
/// The face of whom an open pool belongs to, with its ring.
const HEAD: f32 = 88.0;
/// The bars at the bottom need so much.
const LOW: f32 = 92.0;
/// From the upper left corner of the pool to its middle.
const HEAD_AT: f32 = 62.0;
/// Every post fills the time around a head.
const TOP: f32 = -std::f32::consts::FRAC_PI_2;

const GO: Tuning = Tuning::new(0.42, 0.80);
const DOWN: Tuning = Tuning::new(0.47, 0.82);
const GROW: Tuning = Tuning::new(0.42, 0.82);
const EASE: Tuning = Tuning::new(0.34, 1.0);

/// One person: the glass with the picture, and the drop with the face.
#[derive(Default)]
struct Drop {
    who: PersonId,
    /// The post it shows.
    id: String,
    x: Value,
    y: Value,
    w: Value,
    h: Value,
    /// How round its corners are.
    r: Value,
    /// The face, from the middle of the picture, and its size.
    fx: Value,
    fy: Value,
    fs: Value,
    /// 1 for a pool.
    open: Value,
    /// Whether the picture shows, and not only the face.
    pic: Value,
    name: Value,
    /// How much of the scrolling it takes part in: on the page, and in the row.
    page: Value,
    row: Value,
    /// Seen already.
    dim: Value,
}

impl Drop {
    fn all(&mut self) -> [(&mut Value, Tuning); 14] {
        let d = self;
        [
            (&mut d.x, GO),
            (&mut d.y, DOWN),
            (&mut d.w, GROW),
            (&mut d.h, GROW),
            (&mut d.r, EASE),
            (&mut d.fx, GROW),
            (&mut d.fy, GROW),
            (&mut d.fs, GROW),
            (&mut d.open, EASE),
            (&mut d.pic, EASE),
            (&mut d.name, EASE),
            (&mut d.page, EASE),
            (&mut d.row, EASE),
            (&mut d.dim, EASE),
        ]
    }
    fn to(&mut self, goals: [f32; 14], wait: f32) {
        for ((v, _), g) in self.all().into_iter().zip(goals) {
            v.to(g, wait);
        }
    }
    fn snap(&mut self) {
        self.all().into_iter().for_each(|(v, _)| v.set(v.goal));
    }
    fn at_home(&mut self, home: Vec2, wait: f32) {
        let dim = self.dim.goal;
        self.to([home.x, home.y, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, dim], wait);
    }
    /// A drop with its picture.
    fn on_page(&mut self, at: Vec2, s: f32, seen: bool, wait: f32) {
        self.to([at.x, at.y, s, s, s * 0.5, -0.475 * s, 0.405 * s, s * 0.33, 0.0, 1.0, 1.0, 1.0, 0.0, seen as u8 as f32], wait);
    }
    /// Only the face, in the row.
    fn in_row(&mut self, at: Vec2, s: f32, seen: bool) {
        self.to([at.x, at.y, s, s, s * 0.5, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, 1.0, seen as u8 as f32], 0.0);
    }
    fn pool(&mut self, r: Rect) {
        let (c, s) = (r.center(), r.size());
        self.to([c.x, c.y, s.x, s.y, 32.0, HEAD_AT - s.x * 0.5, -s.y * 0.5, HEAD, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0], 0.0);
    }
    fn opened(&self) -> f32 {
        self.open.now().clamp(0.0, 1.0)
    }
}

#[derive(Default)]
pub struct Board {
    pub on: bool,
    /// How much of the page is there.
    pub t: Spring,
    all: Vec<Drop>,
    /// Everybody, in the order they are shown in. It stays while pools are open.
    order: Vec<PersonId>,
    /// The pools from left to right.
    pub open: Vec<PersonId>,
    /// The one that plays.
    pub focus: Option<PersonId>,
    /// For the pictures of the scenes: time stands still.
    pub still: bool,
    /// Pools that were played to the end. They stay as they are.
    done: Vec<PersonId>,
    /// How far the page and the row are scrolled, and springs that follow.
    page: (f32, Spring),
    row: (f32, Spring),
    /// The button it came out of.
    home: Vec2,
    body: Rect,
    moved: f64,
}

/// Where everybody is on the page, and how high all of it is.
fn places(count: usize, body: Rect) -> (Vec<(Vec2, f32)>, f32) {
    let scale = vec2(body.width() / DESIGN.x, body.height() / DESIGN.y);
    let q = scale.x.min(scale.y).clamp(0.6, 1.35);
    let mut all: Vec<[f32; 3]> = (0..count)
        .map(|n| match PLACES.get(n) {
            Some(p) => *p,
            None => {
                let (x, y) = ((n - PLACES.len()) % ACROSS, (n - PLACES.len()) / ACROSS);
                // Every other one is a little lower, like the ones above.
                [160.0 + 220.0 * x as f32, 682.0 + 172.0 * y as f32 + if (x + y) % 2 == 1 { 16.0 } else { 0.0 }, 104.0]
            }
        })
        .collect();
    // A few stand in the middle.
    if count < PLACES.len() {
        let side = |f: fn(f32, f32) -> f32, by: f32, from: f32| all.iter().map(|p| p[0] + by * p[2] * 0.5).fold(from, f);
        let by = 600.0 - (side(f32::min, -1.0, f32::MAX) + side(f32::max, 1.0, f32::MIN)) * 0.5;
        let low = if count < 5 { 90.0 } else { 0.0 };
        all.iter_mut().for_each(|p| (p[0], p[1]) = (p[0] + by, p[1] + low));
    }
    // In a low window the lines keep room for the names between them.
    let more = (104.0 * q + 66.0 - 172.0 * scale.y).max(0.0);
    let line = |n: usize| if n < PLACES.len() { 0.0 } else { ((n - PLACES.len()) / ACROSS) as f32 + 0.3 };
    let out: Vec<(Vec2, f32)> = all.iter().enumerate().map(|(n, [x, y, s])| (body.min + vec2(x * scale.x, y * scale.y + more * line(n)), s * q)).collect();
    let end = out.iter().map(|(p, s)| p.y + s * 0.5 + 50.0).fold(body.min.y, f32::max);
    (out, end)
}

/// Words on a color, and a post whose shape is not known yet, stand upright.
const UPRIGHT: f32 = 0.72;

/// The pools in the order they are open in, each in the shape of what it
/// shows. The one that is used has the most room.
fn frames(shapes: &[f32], focus: usize, room: Rect) -> Vec<Rect> {
    const GAP: f32 = 14.0;
    let shares: &[f32] = match shapes.len() {
        0 | 1 => &[1.0],
        2 => &[0.5605, 0.4395],
        _ => &[0.3972, 0.3067, 0.2961],
    };
    let wide = room.width() - GAP * shapes.len().saturating_sub(1) as f32;
    let mut next = 0;
    let sizes: Vec<Vec2> = shapes
        .iter()
        .enumerate()
        .map(|(n, shape)| {
            let share = if n == focus || shares.len() == 1 {
                shares[0]
            } else {
                next = (next + 1).min(shares.len() - 1);
                shares[next]
            };
            let most = vec2(wide * share, room.height());
            let s = contain(*shape, Rect::from_min_size(Vec2::ZERO, most)).size();
            // The name and the buttons need some room, whatever the shape is.
            vec2(s.x.max(most.x.min(240.0)).round(), s.y.max(most.y.min(190.0)).round())
        })
        .collect();
    let all = sizes.iter().map(|s| s.x).sum::<f32>() + GAP * shapes.len().saturating_sub(1) as f32;
    let mut x = room.center().x - all * 0.5;
    sizes
        .into_iter()
        .map(|s| {
            let r = Rect::from_min_size(vec2(x, room.center().y - s.y * 0.5), s);
            x += s.x + GAP;
            r
        })
        .collect()
}

/// The part of a picture that fills a place, and how much of it that is.
fn cover(shape: f32, r: Rect) -> (Rect, f32) {
    let place = r.width() / r.height().max(1.0);
    let part = (place / shape.max(0.01)).min(shape / place.max(0.01)).clamp(0.01, 1.0);
    let rest = (1.0 - part) * 0.5;
    (if shape > place { rect(rest, 0.0, part, 1.0) } else { rect(0.0, rest, 1.0, part) }, part)
}

impl Pools {
    pub fn board_open(&mut self, home: Rect) {
        self.pond_close();
        for s in [&mut self.sheets.left, &mut self.sheets.right] {
            s.close();
        }
        self.pick.panel.close();
        self.list.close();
        self.accounts_page.panel.close();
        self.find_close();
        self.photo = None;
        self.shown.full = None;
        self.ask(Ask::Channels);
        self.status_load();
        let b = &mut self.board;
        if !b.on {
            (b.on, b.home) = (true, home.center());
            (b.page, b.row) = Default::default();
        }
        self.dirty = true;
    }

    pub fn board_close(&mut self) {
        if std::mem::take(&mut self.board.on) {
            self.board.open.clear();
            self.board.done.clear();
            self.board.focus = None;
            self.look.text.clear();
            self.dirty = true;
        }
    }

    /// Escape: the list of who looked, then a pool, then the page.
    pub(super) fn board_back(&mut self) {
        if self.look.unlist() {
            return;
        }
        match self.board.focus.clone() {
            Some(who) => self.pool_close(&who),
            None => self.board_close(),
        }
    }

    pub(super) fn pool_open(&mut self, body: Rect, who: &str) {
        let most = super::room_for(body);
        let b = &mut self.board;
        if !b.open.iter().any(|w| w == who) {
            while b.open.len() >= most {
                let old = b.open.iter().position(|w| Some(w) != b.focus.as_ref()).unwrap_or(0);
                b.open.remove(old);
            }
            b.open.push(who.into());
        }
        b.focus = Some(who.into());
        b.done.retain(|w| w != who);
    }

    fn pool_close(&mut self, who: &str) {
        let b = &mut self.board;
        b.open.retain(|w| w != who);
        b.done.retain(|w| w != who);
        if b.focus.as_deref() == Some(who) {
            b.focus = b.open.first().cloned();
        }
    }

    /// The one that plays is over. The next pool goes on, all of them stay to
    /// be looked at. A single one makes room for whoever has something new.
    fn board_over(&mut self, ctx: &mut Context, all: &[Poster]) {
        if self.board.open.len() < 2 || self.look_next() {
            return self.board_step(ctx, all, 1);
        }
        let b = &mut self.board;
        b.done.extend(b.focus.clone());
        if let Some(next) = b.open.iter().find(|w| !b.done.contains(w)) {
            b.focus = Some(next.clone());
        }
    }

    /// One post further or back, and after the last one to somebody else.
    fn board_step(&mut self, ctx: &mut Context, all: &[Poster], by: i32) {
        let Some(who) = self.board.focus.clone() else { return };
        if self.look_within(ctx, by) {
            self.board.done.retain(|w| *w != who);
            return;
        }
        if self.board.open.len() == 1 {
            let at = self.board.order.iter().position(|w| *w == who).map_or(0, |n| n + 1);
            let next = self.board.order[at..].iter().find(|w| all.iter().any(|p| p.who == **w && p.new.is_some()) && !self.sheets.hushed.contains(*w)).cloned();
            if let Some(next) = next {
                self.board.open = vec![next.clone()];
                self.board.focus = Some(next);
                return;
            }
        }
        self.pool_close(&who);
    }

    /// Where the bars at the bottom are: the field for an answer, the channels,
    /// and your status.
    fn board_bars(body: Rect) -> [Rect; 3] {
        let [tabs, ..] = flow::bars(body);
        let y = |x: f32, w: f32| Rect::from_min_size(vec2(x, tabs.min.y), vec2(w, tabs.height()));
        let yours = y(body.max.x - 18.0 - 156.0, 156.0);
        [y(tabs.max.x + 12.0, (body.width() * 0.225).clamp(190.0, 300.0)), y(yours.min.x - 10.0 - 134.0, 134.0), yours]
    }

    /// Sends everybody to their places.
    fn board_places(&mut self, body: Rect, all: &[Poster], snap: bool) {
        // What is open has the shape of what it shows, and changes with it.
        let shapes: Vec<(PersonId, f32)> = self.board.open.iter().map(|w| (w.clone(), self.pool_shape(w))).collect();
        let me = self.me();
        let known = |b: &Board, w: &PersonId| b.order.contains(w);
        // New ones first, then yours, then what was seen, then the muted ones.
        let sort = |p: &Poster| if p.who == me { 1 } else if self.sheets.hushed.contains(&p.who) { 3 } else if p.new.is_some() { 0 } else { 2 };
        let b = &mut self.board;
        b.open.retain(|w| all.iter().any(|p| p.who == *w));
        if b.focus.as_ref().is_some_and(|w| !b.open.contains(w)) {
            b.focus = b.open.first().cloned();
        }
        if b.open.is_empty() {
            let mut order: Vec<&Poster> = all.iter().collect();
            order.sort_by_key(|p| sort(p));
            b.order = order.into_iter().map(|p| p.who.clone()).collect();
        } else {
            let more: Vec<PersonId> = all.iter().filter(|p| !known(b, &p.who)).map(|p| p.who.clone()).collect();
            b.order.retain(|w| all.iter().any(|p| p.who == *w));
            b.order.extend(more);
        }
        for w in &b.order {
            if !b.all.iter().any(|d| d.who == *w) {
                let mut d = Drop { who: w.clone(), ..Default::default() };
                d.at_home(b.home, 0.0);
                d.snap();
                b.all.push(d);
            }
        }
        let seen = |w: &str| all.iter().find(|p| p.who == w).is_none_or(|p| p.new.is_none() && p.who != me);
        let (spots, end) = places(b.order.len(), body);
        let [reply, _, yours] = Self::board_bars(body);
        let (on, some) = (b.on, !b.open.is_empty());
        let room = Rect { min: vec2(body.min.x + 22.0, body.min.y + 74.0), max: vec2(body.max.x - 22.0, body.max.y - 118.0) };
        let form: Vec<f32> = b.open.iter().map(|w| shapes.iter().find(|s| s.0 == *w).map_or(UPRIGHT, |s| s.1)).collect();
        let focus = b.open.iter().position(|w| b.focus.as_ref() == Some(w)).unwrap_or(0);
        let pools: Vec<(PersonId, Rect)> = b.open.iter().cloned().zip(frames(&form, focus, room)).collect();
        let row: Vec<PersonId> = b.order.iter().filter(|w| !b.open.contains(w)).cloned().collect();
        let (from, y) = (reply.max.x + 18.0, reply.center().y);
        let mut line = from;
        let mut spot: Vec<(PersonId, Vec2, f32)> = Vec::new();
        for (n, w) in row.iter().enumerate() {
            let s = (60.0 - 5.0 * n as f32).max(44.0);
            spot.push((w.clone(), vec2(line + s * 0.5, y), s));
            line += s + 14.0;
        }
        // No further than there is something.
        let far = (end - (body.max.y - LOW)).max(0.0);
        b.page.0 = b.page.0.clamp(0.0, if on { far } else { 0.0 });
        b.row.0 = b.row.0.clamp(0.0, (line - 14.0 - (yours.min.x - 16.0)).max(0.0));
        for d in &mut b.all {
            let n = b.order.iter().position(|w| *w == d.who);
            let wait = (n.unwrap_or(0).min(12) as f32) * 0.014;
            match n {
                Some(n) if on => {
                    if let Some((_, r)) = pools.iter().find(|p| p.0 == d.who) {
                        d.pool(*r);
                    } else if some {
                        let (_, at, s) = spot.iter().find(|s| s.0 == d.who).expect("everybody else is in the row");
                        d.in_row(*at, *s, seen(&d.who));
                    } else {
                        let (at, s) = spots[n];
                        let old = seen(&d.who);
                        d.on_page(at, if old || d.who == me { s.min(150.0) } else { s }, old, wait);
                    }
                }
                _ => d.at_home(b.home, wait * 0.5),
            }
            if snap {
                d.snap();
            }
        }
    }

    /// Width to height of the post that somebody's pool shows now.
    fn pool_shape(&self, who: &str) -> f32 {
        let plays = self.board.focus.as_deref() == Some(who) && self.look_at_whom(who);
        if let Some((_, shape)) = self.look.film_now().filter(|_| plays) {
            return shape;
        }
        let post = self.board.all.iter().find(|d| d.who == who).and_then(|d| {
            let k = self.chat_of(STATUS)?;
            Some(&self.chats[k].messages[self.chats[k].find(&d.id)?].m)
        });
        post.filter(|m| matches!(m.kind, Kind::Photo | Kind::Video)).map_or(UPRIGHT, |m| self.shape(m))
    }

    /// Draws the page.
    pub(super) fn board(&mut self, ctx: &mut Context, shell: &mut Shell) {
        let (dt, body) = (ctx.dt * shell.pace, shell.body);
        if !self.board.on && self.board.t.value < 0.004 && self.board.all.is_empty() {
            return;
        }
        if shell.side_there() {
            self.board_close();
        }
        let all = self.posters();
        let snap = self.board.body != body || ctx.theme.reduce_motion;
        if self.board.body != body {
            self.board.home += body.min - self.board.body.min;
        }
        self.board.body = body;
        self.board_places(body, &all, snap && self.board.t.value > 0.5);
        self.board_plays(ctx, shell, &all);

        let b = &mut self.board;
        let mut moving = b.t.step(b.on as u8 as f32, ctx.tuning(Tuning::new(0.28, 1.0)), dt);
        for d in &mut b.all {
            for (v, tuning) in d.all() {
                moving |= v.step(tuning, dt);
            }
        }
        for s in [&mut b.page, &mut b.row] {
            moving |= s.1.step_within(s.0, ctx.tuning(Tuning::new(0.17, 1.0)), dt, 0.1);
        }
        if b.on {
            let order = &b.order;
            b.all.retain(|d| order.contains(&d.who) || d.w.now() > 1.0);
        } else {
            b.all.retain(|d| d.w.now() > 1.0);
        }
        if moving {
            ctx.request_repaint();
        }

        let layer = ctx.layer(Id::new("board"), Order::Content);
        let on = self.board.on && !self.sheets.left.on() && !self.sheets.right.on();
        // What was scrolled away melts into the lower edge of the page.
        let page = Rect { min: body.min, max: vec2(body.max.x, body.max.y - 80.0) };
        let [reply, _, yours] = Self::board_bars(body);
        let line = Rect { min: vec2(reply.max.x + 8.0, body.max.y - 92.0), max: vec2(yours.min.x - 8.0, body.max.y - 8.0) };
        let wheel = if !on {
            Vec2::ZERO
        } else if self.board.open.is_empty() {
            ctx.scroll_area_axes(Id::new("board page"), page, layer, false, true)
        } else {
            let w = ctx.scroll_area_axes(Id::new("board row"), line, layer, true, true);
            vec2(if w.x != 0.0 { w.x } else { w.y }, 0.0)
        };
        if wheel != Vec2::ZERO {
            self.board.page.0 -= wheel.y;
            self.board.row.0 -= wheel.x;
            self.board.moved = ctx.time;
            ctx.request_repaint();
        }
        let up = self.board.page.1.value;
        let (page_mask, row_mask) = {
            let mut p = ctx.painter(layer, Rect::EVERYTHING);
            let top = (up / 40.0).clamp(0.0, 1.0) * 60.0;
            let over = (self.board.row.1.value / 20.0).clamp(0.0, 1.0) * 24.0;
            let below = ((places(self.board.order.len(), body).1 - (body.max.y - LOW) - up) / 24.0).clamp(0.0, 1.0) * 54.0;
            (p.add_mask(page, 0.0, false, Feather { top, bottom: below, ..Default::default() }), p.add_mask(line, 0.0, false, Feather { left: over, right: 24.0, ..Default::default() }))
        };

        let mut drops = std::mem::take(&mut self.board.all);
        // Pools are above, the one that opens last.
        drops.sort_by(|a, b| a.open.now().total_cmp(&b.open.now()));
        let side = self.board.row.1.value;
        let place = |d: &Drop| {
            let at = vec2(d.x.now() - side * d.row.now(), d.y.now() - up * d.page.now());
            Rect::from_center_size(at, vec2(d.w.now(), d.h.now()).max(Vec2::ZERO))
        };
        let mask_of = |d: &Drop| if d.page.now() > 0.97 { page_mask } else if d.row.now() > 0.97 { row_mask } else { 0 };
        for mask in [page_mask, row_mask, 0] {
            let mut shapes = Vec::new();
            for d in drops.iter().filter(|d| mask_of(d) == mask) {
                let r = place(d);
                if r.width() < 2.0 || !r.expand(80.0).intersects(&body) {
                    continue;
                }
                let u = d.opened();
                let near = 1.0 + 0.03 * ctx.get::<f32>(Id::new(("post near", &d.who)));
                let r = r.scale_from_center(lerp(near, 1.0, u), lerp(near, 1.0, u));
                let (color, ..) = self.look_of(&d.who);
                let tint = Some(color.lerp(DARK, u).alpha(lerp(0.34, 0.6, u)));
                shapes.push(GlassShape::new(r, Corner::Circular(d.r.now().min(r.width() * 0.5).min(r.height() * 0.5))).tint(tint));
                let face = r.center() + vec2(d.fx.now(), d.fy.now());
                let s = d.fs.now();
                if s > 2.0 {
                    let melt = 0.17 * r.width() * (1.0 - smoothstep(0.0, 0.5, u)) * d.pic.now();
                    let c = Rect::from_center_size(face, Vec2::splat(s));
                    shapes.push(GlassShape::new(c, Corner::Circular(s * 0.5)).tint(tint).join(melt.max(0.01)));
                }
            }
            if shapes.is_empty() {
                continue;
            }
            let mut m = shell.tune.control();
            m.blur += 2.2;
            let mut g = Glass::group(shapes, m);
            g.each = true;
            ctx.prepare_glass(Id::new(("board glass", mask)), &mut g, false);
            let mut p = ctx.painter(layer, shell.body);
            p.mask = mask;
            p.glass(&g);
        }
        let mut does = None;
        for d in &mut drops {
            let (r, mask) = (place(d), mask_of(d));
            let clip = if mask == page_mask { page } else if mask == row_mask { line } else { body };
            if r.width() < 6.0 || !r.expand(80.0).intersects(&clip) {
                continue;
            }
            let Some(p) = all.iter().find(|p| p.who == d.who) else { continue };
            let mut ui = Ui::new(ctx, layer, Id::new(("board of", &d.who)), r);
            (ui.clip, ui.mask, ui.surface) = (body, mask, Surface::Glass { dark: 1.0 });
            let got = self.board_drop(&mut ui, shell, d, p, r, clip, on);
            does = got.or(does);
        }
        self.board.all = drops;
        match does {
            Some(Does::Open(who)) => self.pool_open(body, &who),
            Some(Does::Close(who)) => self.pool_close(&who),
            Some(Does::Hush(who)) => self.hush(shell, &who),
            Some(Does::Step(by)) => self.board_step(ctx, &all, by),
            Some(Does::Delete(id)) => {
                if let Some(k) = self.chat_of(STATUS) {
                    self.delete(ctx, shell, k, &id, true);
                }
            }
            None => {}
        }
        self.board_below(ctx, shell, layer, on);
        // How far it is scrolled.
        let (_, end) = places(self.board.order.len(), body);
        let far = end - (body.max.y - LOW);
        let bar = ctx.animate_bool(Id::new("board bar"), on && far > 1.0 && self.board.open.is_empty() && ctx.time - self.board.moved < 1.2, Tuning::SMOOTH);
        if bar > 0.02 {
            let (top, tall) = (body.min.y + 84.0, page.height() - 110.0);
            let len = (tall * tall / (tall + far)).max(30.0);
            let y = top + (tall - len) * (up / far).clamp(0.0, 1.0);
            ctx.painter(layer, body).fill(Rect::from_min_size(vec2(body.max.x - 13.0, y), vec2(4.0, len)), 2.0, Color::white(0.7 * bar));
        }
        if self.board.on && ctx.time - self.board.moved < 1.4 {
            ctx.request_repaint();
        }
        if self.board.on && all.is_empty() {
            let l = ctx.text.layout("No status updates today", &TextStyle::new(17.0).weight(Weight::Semibold));
            let mut p = ctx.painter(layer, body);
            p.opacity = self.board.t.value.clamp(0.0, 1.0);
            p.text(body.center() - l.size * 0.5, &l, Color::WHITE);
        }
    }

    /// What plays: the time of the pool that is used goes on.
    fn board_plays(&mut self, ctx: &mut Context, shell: &mut Shell, all: &[Poster]) {
        let Some(who) = self.board.focus.clone() else {
            self.look_ends();
            return;
        };
        let Some(p) = all.iter().find(|p| p.who == who) else { return };
        let k = self.chat_of(STATUS).unwrap_or(0);
        if !self.look_at_whom(&who) {
            // It goes on where it was, if it was open before.
            let was = self.board.all.iter().find(|d| d.who == who).filter(|d| d.open.goal == 1.0 && d.open.now() > 0.9).map(|d| d.id.clone());
            let n = was.and_then(|id| p.posts.iter().position(|i| self.chats[k].messages[*i].id == id));
            self.look_whom(ctx, &who, n);
        }
        if !self.board.done.contains(&who) && self.look_play(ctx, shell, !self.board.still && !self.sheets.left.on()) {
            self.board_over(ctx, all);
        }
        let id = self.look.shown().to_string();
        if self.look_at_whom(&who)
            && let Some(d) = self.board.all.iter_mut().find(|d| d.who == who)
            && !id.is_empty()
        {
            d.id = id;
        }
    }

    /// One drop or pool. Returns what was clicked.
    #[allow(clippy::too_many_arguments)]
    fn board_drop(&mut self, ui: &mut Ui, shell: &mut Shell, d: &mut Drop, p: &Poster, r: Rect, clip: Rect, on: bool) -> Option<Does> {
        let mut does = None;
        let k = self.chat_of(STATUS)?;
        let first = self.chats[k].messages[p.posts[p.new.unwrap_or(p.posts.len() - 1)]].id.clone();
        let gone = !p.posts.iter().any(|i| self.chats[k].messages[*i].id == d.id);
        if gone || (d.open.goal == 0.0 && p.new.is_some() && d.open.now() < 0.02) {
            d.id = first;
        }
        let n = p.posts.iter().position(|i| self.chats[k].messages[*i].id == d.id).unwrap_or(0);
        let m = self.chats[k].messages[p.posts[n]].m.clone();
        let (u, pic, dim) = (d.opened(), d.pic.now().clamp(0.0, 1.0), d.dim.now().clamp(0.0, 1.0));
        let open = d.open.goal == 1.0;
        let focus = open && self.board.focus.as_ref() == Some(&d.who);
        let mine = p.who == self.me();
        let name = if mine { "You".to_string() } else { self.title_of(&p.who) };

        // The whole drop, or the picture of a pool.
        let id = Id::new(("post of", &d.who));
        let touch = if on && !(focus && self.look.listed()) { Some(ui.ctx.interact(id, r, clip, ui.layer, Sense::Click)) } else { None };
        if on {
            ui.ctx.focusable(id);
            if let Some(a) = ui.ctx.access_node(id, Role::Button, r, ui.layer) {
                a.label(if open { format!("The next post, after: {}", m.brief()) } else { name.clone() });
                if !open {
                    a.value(if dim > 0.5 { "Seen".into() } else { updates::ago(p.last) });
                }
            }
        }
        let over = touch.as_ref().is_some_and(|t| t.hovered);
        if over {
            ui.ctx.cursor = Cursor::Pointer;
        }
        let key = ui.ctx.shows_focus(id);
        let hand = Id::new(("post near", &d.who));
        let near = ui.ctx.animate_bool(hand.with("over"), (over || key) && !open, Tuning::new(0.30, 0.66));
        ui.ctx.set(hand, near);
        let grown = 1.0 + 0.03 * near * (1.0 - u);
        let r = r.scale_from_center(grown, grown);
        if let Some(t) = &touch {
            let enter = key && (ui.ctx.input.key(Key::Enter) || ui.ctx.input.key(Key::Space));
            if focus {
                self.look.hold(t.held);
            }
            if t.secondary_clicked && !mine {
                does = Some(Does::Hush(p.who.clone()));
            } else if t.clicked || enter {
                let left = t.pointer.is_some_and(|c| c.x < r.min.x + r.width() * 0.3);
                does = Some(if !focus {
                    Does::Open(p.who.clone())
                } else if left && !enter {
                    Does::Step(-1)
                } else {
                    Does::Step(1)
                });
            }
        }

        // The picture lies in the glass, a little smaller. A pool is all picture.
        let s = r.width().min(r.height());
        let inside = r.shrink(lerp((s * 0.038).max(3.0), 0.0, smoothstep(0.0, 0.7, u)));
        let corner = d.r.now().min(inside.width() * 0.5).min(inside.height() * 0.5).max(0.0);
        if pic > 0.01 {
            self.look_at(&m, open, ui.ctx.time);
            let whole = ui.opacity;
            ui.opacity *= pic * lerp(1.0, 0.55, dim * (1.0 - u));
            self.post_picture(ui, &m, inside, corner, u, focus, open, vec2(d.w.goal, d.h.goal));
            ui.opacity = whole;
        }
        let (count, done) = (p.posts.len(), if open { n } else { p.new.unwrap_or(p.posts.len()) });
        if u < 0.99 {
            // On the page unseen ones are bright, seen ones are not.
            let (radius, width) = (s * 0.5 - (s * 0.014).max(1.6), (s * 0.016).clamp(1.8, 4.0));
            let mut q = ui.painter();
            let seen = (1.0 - smoothstep(0.0, 0.22, u)) * if pic > 0.5 { 1.0 } else { 0.9 };
            ring(&mut q, r.center(), radius, width, count, if !open && mine { 0 } else { done }, seen);
        }
        if key {
            ui.painter().stroke(r.expand(4.0), Corner::Circular(corner + 4.0), 2.5, Color::WHITE);
        }

        if u > 0.3 {
            let part = if self.board.done.contains(&p.who) { 1.0 } else if focus { self.look.so_far() } else { 0.0 };
            does = self.pool_words(ui, shell, d, &m, &name, (count, done, part), r, corner, smoothstep(0.55, 1.0, u), on).or(does);
        }

        // The face.
        let at = r.center() + vec2(d.fx.now(), d.fy.now());
        let fs = d.fs.now();
        if fs > 6.0 {
            let (color, letter, image) = self.look_of(&p.who);
            let f = Rect::from_center_size(at, Vec2::splat(fs * lerp(lerp(0.80, 0.88, pic), 0.92, u)));
            let l = ui.layout_text(&letter, &TextStyle::new(40.0).weight(Weight::Semibold));
            let mut q = ui.painter();
            q.opacity *= lerp(1.0, 0.7, dim * (1.0 - u));
            q.fill(Rect::from_center_size(at, Vec2::splat(fs - 2.0)), Corner::Capsule, color.alpha(0.55 * u));
            match image {
                Some(i) => q.image(f, Corner::Circular(f.width() * 0.5), i, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE),
                None => {
                    q.fill(f, Corner::Capsule, color);
                    q.text_centered(f, &l, INK, fs * 0.40 / 40.0);
                }
            }
        }

        // Its name, and how long ago.
        let shows = d.name.now().clamp(0.0, 1.0) * (1.0 - smoothstep(130.0, 520.0, vec2(d.x.speed(), d.y.speed()).length()));
        if shows > 0.01 {
            let hushed = self.sheets.hushed.contains(&p.who);
            let when = if hushed { "Muted".into() } else if d.dim.goal > 0.5 { "Seen".into() } else { updates::ago(p.last) };
            let a = fit(ui, &name, &TextStyle::new(14.5).weight(Weight::Semibold), (r.width() + 40.0).max(120.0));
            let b = ui.layout_text(&when, &TextStyle::new(13.0));
            let mut q = ui.painter();
            q.opacity *= shows;
            let mut y = r.max.y + 9.0;
            for (l, ink) in [(a, Color::WHITE), (b, Color::white(0.8))] {
                let t = Rect::from_min_size(vec2(r.center().x - l.size.x * 0.5, y), l.size);
                q.shadow(t.expand2(vec2(3.0, -2.0)), Corner::Capsule, 7.0, Color::black(0.42));
                q.text(t.min, &l, ink);
                y = t.max.y + 1.0;
            }
        }
        does
    }

    /// The picture, the film or the words of a post. `goal` is how large its
    /// place will be: text is set for that and does not change on the way.
    #[allow(clippy::too_many_arguments)]
    fn post_picture(&mut self, ui: &mut Ui, m: &Message, r: Rect, corner: f32, u: f32, plays: bool, open: bool, goal: Vec2) {
        // The next one comes in from the right.
        let come = if plays { self.look.comes() } else { 0.0 };
        let round = Corner::Circular(corner);
        if m.kind == Kind::Text {
            let c = if let More::Paint { color } = m.more { color } else { PAINTS[0] };
            let c = Color::hex(c & 0xff_ffff);
            ui.painter().gradient(r, round, c.lerp(Color::WHITE, 0.10), c.lerp(Color::BLACK, 0.12), vec2(0.0, 1.0));
            let card = goal.x != goal.y;
            let (wide, tall) = if card { (goal.x - 48.0, goal.y - 170.0) } else { (goal.x * 0.68, goal.y * 0.56) };
            let ready = if card { smoothstep(0.5, 1.0, u) } else { 1.0 - smoothstep(0.0, 0.4, u) } * (1.0 - come);
            if ready > 0.01 && wide > 30.0 {
                let mut size: f32 = if card { 32.0 } else { (goal.x * 0.10).min(20.0) };
                let least = if card { 13.0 } else { 7.0 };
                let style = |size: f32| TextStyle::new(size).weight(Weight::Semibold).wrap(wide).align(TextAlign::Center);
                let mut l = ui.layout_text(&m.text, &style(size));
                while l.size.y > tall && size > least {
                    size = (size - if card { 2.0 } else { 1.0 }).max(least);
                    l = ui.layout_text(&m.text, &style(size));
                }
                let clip = ui.clip;
                ui.clip = clip.intersect(Rect::from_center_size(r.center(), vec2(r.width(), tall + 8.0)));
                ui.painter().text(vec2(r.center().x - l.size.x * 0.5, r.center().y - (l.size.y * 0.5).min(tall * 0.5)), &l, Color::white(ready));
                ui.clip = clip;
            }
            return;
        }
        let film = if plays { self.look.film_now() } else { None };
        match film.or(self.pictures.get(&m.id).map(|i| (*i, self.shape(m)))) {
            Some((i, shape)) => {
                // The glass is on its way to the shape of the picture, which
                // fills it meanwhile. Only what is far too long or too high
                // for a pool lies in it with something left beside it.
                let far = open && cover(shape, Rect::from_min_size(Vec2::ZERO, goal)).1 < 0.97;
                let whole = if far { smoothstep(0.4, 1.0, u) } else { 0.0 };
                ui.painter().image(r, round, i, cover(shape, r).0, Color::white(1.0 - whole));
                if whole > 0.01 {
                    let mut q = ui.painter();
                    q.fill(r, round, DARK.alpha(0.6 * whole));
                    q.image(contain(shape, r), 0.0, i, rect(0.0, 0.0, 1.0, 1.0), Color::white(whole));
                }
                if come > 0.01 {
                    ui.painter().fill(r, round, Color::black(0.35 * come));
                }
            }
            None => {
                ui.painter().fill(r, round, DARK.alpha(0.5));
                if u > 0.5 {
                    let says = match m.kind {
                        Kind::Photo | Kind::Video if self.media.lost(&m.id) => "No longer available".to_string(),
                        Kind::Photo | Kind::Video => "Loading".into(),
                        _ => format!("{}. View it on your phone.", m.brief()),
                    };
                    let l = ui.layout_text(&says, &TextStyle::new(14.0).wrap(r.width() - 60.0).align(TextAlign::Center));
                    ui.painter().text_centered(r, &l, Color::white(0.8), 1.0);
                }
            }
        }
    }

    /// The name and the words on a pool, and its buttons.
    #[allow(clippy::too_many_arguments)]
    fn pool_words(&mut self, ui: &mut Ui, _shell: &mut Shell, d: &Drop, m: &Message, name: &str, (count, n, part): (usize, usize, f32), r: Rect, corner: f32, seen: f32, on: bool) -> Option<Does> {
        let mut does = None;
        let focus = self.board.focus.as_ref() == Some(&d.who);
        let (old_mask, old_clip, old) = (ui.mask, ui.clip, ui.opacity);
        ui.mask = ui.painter().add_mask(r, Corner::Circular(corner), false, Feather::default());
        ui.opacity *= seen;
        // Whatever the picture is, the words can be read.
        let top = Rect { min: r.min, max: vec2(r.max.x, r.min.y + 120.0) };
        ui.painter().gradient(top, 0.0, Color::black(0.50), Color::black(0.0), vec2(0.0, 1.0));
        let words = Some(m.text.trim()).filter(|t| !t.is_empty() && m.kind != Kind::Text).map(|t| ui.layout_text(t, &TextStyle::new(16.0).weight(Weight::Semibold).wrap(r.width() - 36.0)));
        let tall = words.as_ref().map_or(0.0, |l| l.size.y.min(r.height() * 0.4));
        if tall > 0.0 {
            let low = Rect { min: vec2(r.min.x, r.max.y - tall - 130.0), max: r.max };
            ui.painter().gradient(low, 0.0, Color::black(0.0), Color::black(0.62), vec2(0.0, 1.0));
        }
        // How long each post takes, and how much of it is over.
        // It starts beside the face, which would hide the first ones.
        let x = r.min.x + HEAD_AT + HEAD * 0.5 + 12.0;
        let end = r.max.x - (corner * 0.6).max(16.0);
        super::viewer::parts(&mut ui.painter(), vec2(x, r.min.y + 8.0), (end - x).max(20.0), count, n, part);
        let a = fit(ui, name, &TextStyle::new(15.5).weight(Weight::Semibold), r.max.x - 84.0 - x);
        let b = ui.layout_text(&super::viewer::when(m, if focus { self.look.left() } else { None }), &TextStyle::new(12.5));
        ui.painter().text(vec2(x, r.min.y + 17.0), &a, Color::WHITE);
        ui.painter().text(vec2(x, r.min.y + 38.0), &b, Color::white(0.88));
        if let Some(l) = &words {
            ui.clip = old_clip.intersect(Rect { min: vec2(r.min.x, r.max.y - 34.0 - tall), max: vec2(r.max.x, r.max.y - 30.0) });
            ui.painter().text(vec2(r.min.x + 18.0, r.max.y - 34.0 - tall), l, Color::WHITE);
            ui.clip = old_clip;
        }
        ui.enabled = on;
        let clear = Color::TRANSPARENT;
        if tap(ui, Id::new(("pool close", &d.who)), vec2(r.max.x - 27.0, r.min.y + 32.0), 34.0, Icon::Close, &format!("Close {name}"), clear, Color::WHITE) {
            does = Some(Does::Close(d.who.clone()));
        }
        let at = vec2(r.max.x - 62.0, r.min.y + 32.0);
        if m.own {
            if tap(ui, Id::new(("pool delete", &d.who)), at, 34.0, Icon::Trash, "Delete this post", clear, Color::WHITE) {
                does = Some(Does::Delete(m.id.clone()));
            }
        } else {
            let off = self.sheets.hushed.contains(&d.who);
            let what = if off { format!("Unmute {name}'s status") } else { format!("Mute {name}'s status") };
            if tap(ui, Id::new(("pool hush", &d.who)), at, 34.0, if off { Icon::Bell } else { Icon::BellOff }, &what, clear, Color::WHITE) {
                does = Some(Does::Hush(d.who.clone()));
            }
        }
        ui.enabled = true;
        if focus {
            self.look_list(ui, Rect { min: vec2(r.min.x, r.min.y + 62.0), max: r.max });
        }
        (ui.mask, ui.clip, ui.opacity) = (old_mask, old_clip, old);
        does
    }

    /// The bars below: an answer to what plays, your status, the channels.
    fn board_below(&mut self, ctx: &mut Context, shell: &mut Shell, layer: usize, on: bool) {
        let t = self.board.t.value.clamp(0.0, 1.0);
        let some = ctx.animate_bool(Id::new("board some"), !self.board.open.is_empty(), Tuning::new(0.32, 0.9)).clamp(0.0, 1.0);
        let [reply, channels, yours] = Self::board_bars(shell.body);
        let mut m = shell.tune.control();
        m.blur += 2.2;
        let parts = [(reply, some * t, DARK.alpha(0.3)), (channels, (1.0 - some) * t, DARK.alpha(0.3)), (yours, t, Color::white(0.16))];
        let shapes: Vec<GlassShape> = parts.iter().filter(|p| p.1 > 0.05).map(|(r, t, tint)| GlassShape::new(r.scale_from_center(*t, *t), Corner::Capsule).tint(Some(*tint))).collect();
        if !shapes.is_empty() {
            let mut g = Glass::group(shapes, m);
            g.each = true;
            ctx.prepare_glass(Id::new("board bars"), &mut g, false);
            ctx.painter(layer, shell.body).glass(&g);
        }
        let mut ui = Ui::new(ctx, layer, Id::new("board below"), shell.body);
        ui.surface = Surface::Glass { dark: 1.0 };
        let shown = |t: f32| ((t - 0.5) * 2.0).clamp(0.0, 1.0);
        let mut go = None;
        if t > 0.5 {
            ui.opacity = shown(t);
            if form::pill(&mut ui, Id::new("your status"), yours, Icon::Plus, "Your status", Color::TRANSPARENT, Color::WHITE) && on {
                go = Some((Page::Post, yours));
            }
        }
        if some < 0.5 && t > 0.5 {
            ui.opacity = shown((1.0 - some) * t);
            if form::pill(&mut ui, Id::new("board channels"), channels, Icon::Bell, "Channels", Color::TRANSPARENT, Color::WHITE) && on {
                go = Some((Page::Channels, channels));
            }
        }
        if some > 0.5 && self.board.focus.is_some() {
            ui.opacity = shown(some * t);
            self.look_reply(&mut ui, shell, reply, on);
        }
        // Back and forth with the keys, unless something is being written.
        if on && !self.board.open.is_empty() && ctx.focused().is_none_or(|_| !self.look.writing()) {
            for (key, by) in [(Key::Right, 1), (Key::Left, -1)] {
                if shell.key(ctx, key) {
                    let all = self.posters();
                    self.board_step(ctx, &all, by);
                    ctx.request_repaint();
                }
            }
        }
        if let Some((page, home)) = go {
            self.page_open(page, home);
        }
    }
}

/// A part of a ring for each post: the ones that were seen dull, and the new
/// ones, from `new` on, bright.
fn ring(p: &mut Painter, at: Vec2, radius: f32, width: f32, count: usize, new: usize, seen: f32) {
    let n = count.min(24);
    if seen < 0.01 || n == 0 || radius < 4.0 {
        return;
    }
    let step = std::f32::consts::TAU / n as f32;
    let gap = if n > 1 { ((width * 2.0 + 3.0) / radius).min(step * 0.4) } else { 0.0 };
    for i in 0..n {
        let ink = if i < new { Color::white(0.34 * seen) } else { MILK.fade(seen) };
        p.arc(at, radius, width, TOP + step * i as f32 + gap * 0.5, step - gap, ink, ink);
    }
}

/// What was clicked.
enum Does {
    Open(PersonId),
    Close(PersonId),
    Hush(PersonId),
    Delete(String),
    Step(i32),
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nobody lies on somebody else, however many there are, in every window.
    #[test]
    fn everybody_has_room() {
        for (w, h) in [(900.0, 600.0), (1240.0, 820.0), (1920.0, 1040.0), (2560.0, 1400.0)] {
            let body = rect(22.0, 22.0, w - 44.0, h - 44.0);
            for count in [1, 2, 3, 5, 7, 8, 9, 30] {
                let (all, end) = places(count, body);
                assert_eq!(all.len(), count);
                for (n, (p, s)) in all.iter().enumerate() {
                    assert!(p.x - s * 0.64 > body.min.x && p.x + s * 0.5 < body.max.x, "{n} of {count} is beside the window {w}");
                    assert!(p.y - s * 0.5 > body.min.y && p.y + s * 0.5 < end, "{n} of {count} is above or below");
                    for (o, (q, z)) in all.iter().enumerate().skip(n + 1) {
                        assert!((*p - *q).length() > (s + z) * 0.5 + 6.0, "{n} and {o} of {count} touch in {w}");
                    }
                }
            }
        }
    }

    #[test]
    fn pools_have_the_shape_of_what_they_show() {
        for (w, h) in [(856.0, 408.0), (1196.0, 628.0), (1876.0, 850.0)] {
            let room = rect(22.0, 74.0, w, h);
            for shapes in [&[1.78][..], &[0.5625], &[1.0], &[1.78, 0.5625], &[0.72, 1.78, 1.0]] {
                let all = frames(shapes, 0, room);
                for (n, (r, shape)) in all.iter().zip(shapes).enumerate() {
                    assert!(r.min.x >= room.min.x - 1.0 && r.max.x <= room.max.x + 1.0 && r.min.y >= room.min.y - 1.0 && r.max.y <= room.max.y + 1.0, "{r:?}");
                    assert!(n == 0 || r.min.x >= all[n - 1].max.x + 13.0, "{all:?}");
                    let is = r.width() / r.height();
                    assert!((is / shape - 1.0).abs() < 0.03 || r.width() <= 240.0 || r.height() <= 190.0, "{shape}: {r:?}");
                }
            }
        }
    }

    #[test]
    fn pictures_fill_their_place() {
        let tall = rect(0.0, 0.0, 300.0, 600.0);
        assert_eq!(cover(0.5, tall), (rect(0.0, 0.0, 1.0, 1.0), 1.0));
        assert_eq!(cover(1.0, tall), (rect(0.25, 0.0, 0.5, 1.0), 0.5));
        assert_eq!(cover(0.25, tall).0, rect(0.0, 0.25, 1.0, 0.5));
    }
}
