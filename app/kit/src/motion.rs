//! What makes things move well. Everything is a spring: it can be redirected
//! at any time without a jump, because it keeps its speed.
//!
//! `Tuning::new(response, damping)`: `response` is about how many seconds it
//! takes, `damping` is 1.0 for no overshoot, and less for a bounce.
//! Every function here asks for the next frame while something moves and
//! follows the "reduce motion" setting by itself.

use rust_glass::animation::{Spring2d, SpringRect};
use rust_glass::geometry::{lerp, smoothstep};
use rust_glass::input::Key;
use rust_glass::prelude::*;

/// Things that move to a new place: cards after a sort, a filter or a drop.
pub const GLIDE: Tuning = Tuning::new(0.44, 0.82);
/// A small thing that turns on: a heart, a check.
pub const POP: Tuning = Tuning::new(0.34, 0.55);
/// Bars that appear, and pages that slide in.
pub const COME: Tuning = Tuning::new(0.3, 1.0);
/// Bars that leave. Always faster than coming.
pub const GO: Tuning = Tuning::new(0.2, 1.0);
/// A card that opens into something large: its middle, then its size.
pub const OPEN: (Tuning, Tuning) = (Tuning::new(0.38, 0.86), Tuning::new(0.38, 0.92));
pub const CLOSE: Tuning = Tuning::new(0.30, 1.0);

/// Seconds until something new has grown to its size.
pub(crate) const GROW: f64 = 0.24;
/// Seconds until something is gone.
pub(crate) const LEAVE: f64 = 0.2;
/// How far a page moves sideways when another one comes.
const SIDE: f32 = 40.0;

/// Fast first, slow at the end, for the few things that run on a clock.
pub fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// Moves something smoothly to `rect` whenever that changes, and to its size.
/// Returns where to draw it now.
///
/// `origin` is the top left of the content it scrolls with (`ui.max_rect.min`
/// in a scroll area), so that scrolling itself is not smoothed. `id` has to
/// belong to the thing, not to its position in a list. What was not on screen
/// a moment ago starts in its place.
pub fn glide(ctx: &mut Context, id: Id, rect: Rect, origin: Vec2) -> Rect {
    glide_with(ctx, id, rect, origin, false, Vec2::ZERO, false)
}

/// [`glide`] with everything it can do. `jump` puts it there at once. `shift`
/// is how far the content jumped in this frame, such as after
/// `set_scroll_offset`. With `follow` its place itself moves, as while the
/// window is resized, and it goes along.
pub fn glide_with(ctx: &mut Context, id: Id, rect: Rect, origin: Vec2, jump: bool, shift: Vec2, follow: bool) -> Rect {
    let key = id.with("glide");
    let (target, size) = (rect.min - origin, rect.size());
    let old = ctx.try_get::<([Spring2d; 2], [Vec2; 2], u64)>(key);
    let old = old.filter(|o| !jump && o.2 + 1 >= ctx.frame);
    let [mut at, mut large] = old.map_or([Spring2d::new(target), Spring2d::new(size)], |o| o.0);
    if let Some((_, was, _)) = old {
        (at.x.value, at.y.value) = (at.x.value + shift.x, at.y.value + shift.y);
        if follow {
            let (by, more) = (target - was[0], size - was[1]);
            (at.x.value, at.y.value) = (at.x.value + by.x, at.y.value + by.y);
            (large.x.value, large.y.value) = (large.x.value + more.x, large.y.value + more.y);
        }
    }
    let tune = ctx.tuning(GLIDE);
    if at.step(target, tune, ctx.dt) | large.step(size, tune, ctx.dt) {
        ctx.request_repaint();
    }
    ctx.set(key, ([at, large], [target, size], ctx.frame));
    Rect::from_min_size(origin + at.value(), large.value())
}

/// Turns on and off with a bounce, from 0 to 1. `known` says whether the thing
/// was on screen a moment ago: what just scrolled into view does not bounce.
pub fn pop(ctx: &mut Context, id: Id, on: bool, known: bool, tuning: Tuning) -> f32 {
    if !known {
        ctx.set(id, Spring::new(on as u32 as f32));
    }
    ctx.animate_bool(id, on, tuning)
}

/// Pages that slide sideways when another tab is chosen.
///
/// ```no_run
/// # use glass_kit::prelude::*;
/// # fn f(ctx: &mut Context, pages: &mut Pages, tab: usize, area: Rect) {
/// pages.show(ctx, tab, area, |ctx, page, area| match page {
///     0 => region(ctx, "home", area, |ui| drop(ui.label("Home"))),
///     _ => region(ctx, "more", area, |ui| drop(ui.label("More"))),
/// });
/// # }
/// ```
///
/// While they change, `draw` runs twice in a frame: for the page that leaves,
/// which does not react any more, and for the new one. So draw what the
/// number `page` says, not what your own field says.
#[derive(Default)]
pub struct Pages {
    at: Option<usize>,
    old: Option<usize>,
    since: f64,
    way: f32,
    slide: Spring,
}

impl Pages {
    pub fn show(&mut self, ctx: &mut Context, page: usize, area: Rect, mut draw: impl FnMut(&mut Context, usize, Rect)) {
        if let Some(at) = self.at.filter(|a| *a != page) {
            self.old = Some(at);
            self.way = if page > at { 1.0 } else { -1.0 };
            self.since = ctx.time;
            self.slide.set(1.0);
        }
        self.at = Some(page);
        if self.slide.step(0.0, ctx.tuning(COME), ctx.dt) {
            ctx.request_repaint();
        }
        let (fade, ghost) = (ctx.fade, ctx.ghost);
        if let Some(old) = self.old {
            let t = ((ctx.time - self.since) / LEAVE) as f32;
            if t < 1.0 {
                ctx.fade = fade * (1.0 - t) * (1.0 - t);
                ctx.ghost = true;
                draw(ctx, old, area.translate(vec2(-self.way * SIDE * ease(t), 0.0)));
                (ctx.fade, ctx.ghost) = (fade, ghost);
                ctx.request_repaint();
            } else {
                self.old = None;
            }
        }
        let s = self.slide.value.clamp(0.0, 1.0);
        ctx.fade = fade * (1.0 - s);
        draw(ctx, page, area.translate(vec2(self.way * SIDE * s, 0.0)));
        ctx.fade = fade;
    }

    /// The pages are on their way right now.
    pub fn moving(&self) -> bool {
        self.old.is_some() || self.slide.value.abs() > 0.01
    }
}

/// Scrolls to a place by itself. From far away it starts closer, so it never
/// takes long, and the wheel or a click takes over at once.
#[derive(Default)]
pub struct Roll(Option<(Spring, f32)>);

impl Roll {
    /// `near` is the most it travels, a bit more than the height of the view.
    pub fn start(&mut self, from: f32, to: f32, near: f32) {
        self.0 = Some((Spring::new(from.clamp(to - near, to + near)), to));
    }

    /// Where the page is now, for `set_scroll_offset`, while it scrolls.
    pub fn step(&mut self, ctx: &mut Context) -> Option<f32> {
        let (s, to) = self.0.as_mut()?;
        if ctx.input.scroll.y != 0.0 || ctx.input.pressed {
            self.0 = None;
            return None;
        }
        let at = if s.step(*to, ctx.tuning(Tuning::new(0.5, 1.0)), ctx.dt) {
            ctx.request_repaint();
            s.value
        } else {
            let to = *to;
            self.0 = None;
            to
        };
        Some(at)
    }
}

/// Something that grows out of a card, or of a button, into a large panel and
/// flows back when it closes. For details, an editor or a player.
///
/// ```no_run
/// # use glass_kit::prelude::*;
/// # fn f(ctx: &mut Context, shell: &Shell, open: &mut Option<Unfold>, home: Rect, clicked: bool) {
/// if clicked {
///     *open = Some(Unfold::new(home));
/// }
/// if let Some(u) = open {
///     let large = Rect::from_center_size(shell.body.center(), vec2(560.0, 420.0));
///     if !u.show(ctx, shell.body, Id::new("details"), large, Some(home), |ui, _t| {
///         ui.heading("Details");
///     }) {
///         *open = None;
///     }
/// }
/// # }
/// ```
pub struct Unfold {
    shape: SpringRect,
    t: Spring,
    open: bool,
    young: bool,
}

impl Unfold {
    pub fn new(from: Rect) -> Self {
        Self { shape: SpringRect::new(from), t: Spring::new(0.0), open: true, young: true }
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Draws it, with `f` for the content, laid out in `target` with 24 points
    /// of padding. `home` is where the card is now, to go back there. Closes
    /// with Escape and with a click beside it. Returns `false` once it is gone.
    pub fn show(
        &mut self,
        ctx: &mut Context,
        body: Rect,
        id: Id,
        target: Rect,
        home: Option<Rect>,
        f: impl FnOnce(&mut Ui, f32),
    ) -> bool {
        let tune = if self.open { Tuning::new(0.36, 1.0) } else { CLOSE };
        let moving = self.t.step(self.open as u32 as f32, ctx.tuning(tune), ctx.dt);
        let t = self.t.value.clamp(0.0, 1.0);
        if moving {
            ctx.request_repaint();
        }
        if !self.open && (t < 0.004 || !moving) {
            return false;
        }
        let small = target.scale_from_center(0.9, 0.9);
        let (to, a, b) = if self.open { (target, OPEN.0, OPEN.1) } else { (home.unwrap_or(small), CLOSE, CLOSE) };
        if self.shape.step(to, ctx.tuning(a), ctx.tuning(b), ctx.dt) {
            ctx.request_repaint();
        }
        let shape = self.shape.rect();
        let layer = ctx.layer(id, Order::Window);
        let beside = ctx.interact(id.with("beside"), body, Rect::EVERYTHING, layer, Sense::Click);
        ctx.interact(id.with("block"), shape, Rect::EVERYTHING, layer, Sense::Click);
        let corner = lerp(14.0, 28.0, t).min(shape.height() * 0.5);
        let mut g = Glass::new(shape, corner, ctx.theme.thick).presence(smoothstep(0.0, 0.3, t));
        let surface = ctx.prepare_glass(id, &mut g, false).surface();
        let mut p = ctx.painter(layer, Rect::EVERYTHING);
        // Only the sheet gets darker, not the desktop beside it.
        p.fill(body, crate::shell::RADIUS, Color::black(0.3 * t));
        p.glass(&g);
        // The content is laid out at its full size and comes into view.
        let offset = (shape.center() - target.center()) * 0.6;
        let mut ui = Ui::new(ctx, layer, id.with("ui"), target.translate(offset).shrink(24.0));
        ui.clip = shape.shrink(1.0);
        ui.opacity = smoothstep(0.35, 0.95, t);
        ui.surface = surface;
        ui.enabled = self.open;
        f(&mut ui, t);
        if self.open && !self.young && (beside.clicked || ctx.input.take_key(Key::Escape)) {
            self.open = false;
            ctx.request_repaint();
        }
        self.young = false;
        true
    }
}
