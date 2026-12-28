//! Pictures large. The picture grows out of its card and goes back there.
//! Wheel to zoom at the pointer, drag to move, double click for real size,
//! arrows or the strip for the next one, Escape or a click beside it to close.

use rust_glass::animation::{Spring2d, SpringRect};
use rust_glass::context::Cursor;
use rust_glass::input::Key;
use rust_glass::paint::Feather;
use rust_glass::Painter;
use rust_glass::prelude::*;

use crate::look::{contain, cover, quiet};
use crate::motion::{CLOSE, OPEN};
use crate::pics::Pics;
use crate::shell::{RADIUS, Shell};

const STRIP: f32 = 66.0;

pub struct Viewer {
    list: Vec<u64>,
    at: usize,
    open: bool,
    /// How far it is open.
    t: Spring,
    /// Where the picture is while it grows out of its card.
    hero: SpringRect,
    /// 1 fits the picture in the window.
    zoom: Spring,
    want: f32,
    pan: Spring2d,
    want_pan: Vec2,
    strip: Spring,
    /// The picture shown before, which fades out while an arrow key is held.
    before: Option<(u64, f64)>,
    /// The picture shown before, which slides out from where it was.
    out: Option<(u64, Rect)>,
    /// Slides the new picture in from 1 to 0, over `far` points.
    slide: Spring,
    far: f32,
    place: Rect,
    room: f32,
    went: f64,
    turned: bool,
}

impl Viewer {
    /// Opens `key`. `list` is everything the arrows go through, such as
    /// `cards.order()`, and `from` is `cards.place(key)`.
    pub fn new(list: &[u64], key: u64, from: Option<Rect>, shell: &Shell) -> Self {
        let from = from.unwrap_or(Rect::from_center_size(shell.body.center(), shell.body.size() * 0.5));
        let list = if list.contains(&key) { list.to_vec() } else { vec![key] };
        let at = list.iter().position(|i| *i == key).unwrap_or(0);
        Self {
            list,
            at,
            open: true,
            t: Spring::new(0.0),
            hero: SpringRect::new(from),
            zoom: Spring::new(1.0),
            want: 1.0,
            pan: Spring2d::new(Vec2::ZERO),
            want_pan: Vec2::ZERO,
            strip: Spring::new(at as f32),
            before: None,
            out: None,
            slide: Spring::new(0.0),
            far: 0.0,
            place: from,
            room: shell.body.width(),
            went: 0.0,
            turned: false,
        }
    }

    /// The picture that is shown. Set `cards.hidden` to it.
    pub fn key(&self) -> u64 {
        self.list[self.at]
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// Leaves out pictures that are gone.
    pub fn keep(&mut self, there: impl Fn(u64) -> bool) {
        let key = self.key();
        self.list.retain(|k| there(*k));
        if self.list.is_empty() {
            self.list = vec![key];
            self.open = false;
        }
        self.at = self.list.iter().position(|k| *k == key).unwrap_or(self.at.min(self.list.len() - 1));
    }

    fn go(&mut self, to: usize, now: f64) {
        if to == self.at || to >= self.list.len() {
            return;
        }
        (self.before, self.out) = (None, None);
        if now - self.went < 0.18 {
            // Too fast to follow.
            self.before = Some((self.key(), now));
            self.slide.set(0.0);
        } else {
            // It goes on from wherever the last one was on its way.
            let way = if to > self.at { 1.0 } else { -1.0 };
            let speed = self.slide.velocity * self.far;
            self.far = way * self.room + self.far * self.slide.value;
            self.slide.set(1.0);
            if self.far.abs() > 1.0 {
                self.slide.velocity = speed / self.far;
            }
            self.out = Some((self.key(), self.place));
        }
        self.went = now;
        self.turned = true;
        self.at = to;
        (self.want, self.want_pan) = (1.0, Vec2::ZERO);
        self.zoom.set(1.0);
        self.pan.set(Vec2::ZERO);
    }

    /// Draws it. `home` is `cards.place(viewer.key())`. `panel` is the width
    /// of the panel at the right, or 0 for none, and `f` draws what is in it.
    /// Returns `false` once it has closed.
    pub fn show(
        &mut self,
        ctx: &mut Context,
        shell: &Shell,
        pics: &Pics,
        home: Option<Rect>,
        panel: f32,
        f: impl FnOnce(&mut Ui, u64),
    ) -> bool {
        let body = shell.body;
        let tuning = if self.open { Tuning::new(0.36, 1.0) } else { CLOSE };
        let moving = self.t.step(self.open as u32 as f32, ctx.tuning(tuning), ctx.dt);
        let t = self.t.value.clamp(0.0, 1.0);
        if moving {
            ctx.request_repaint();
        }
        if !self.open && (t < 0.004 || !moving) {
            return false;
        }
        let key = self.key();
        let base = Id::new("viewer");
        let layer = ctx.layer(base, Order::Window);
        ctx.interact(base.with("block"), body, Rect::EVERYTHING, layer, Sense::Click);
        let mut g = Glass::new(body, RADIUS, shell.tune.veil()).presence(t);
        let surface = ctx.prepare_glass(base, &mut g, false).surface();
        ctx.painter(layer, Rect::EVERYTHING).glass(&g);

        // The full ones: this one first, then those the arrows lead to.
        let big = pics.full(key);
        for n in [self.at.checked_add(1), self.at.checked_sub(1)].into_iter().flatten() {
            if let Some(k) = self.list.get(n) {
                pics.full(*k);
            }
        }
        let shape = |k: u64| pics.small(k).map_or(1.0, |p| p.aspect);
        let strip = if self.list.len() > 1 { STRIP + 40.0 } else { 24.0 };
        let taken = if panel > 0.0 { panel + 16.0 } else { 0.0 };
        let stage = Rect { min: body.min, max: vec2(body.max.x - taken, body.max.y) };
        let frame = Rect { min: stage.min + vec2(24.0, 24.0), max: stage.max - vec2(20.0, strip) };
        let aspect = big.map_or_else(|| shape(key), |b| b.aspect);
        let fitted = contain(aspect, frame);

        // Moving around in the picture.
        let r = ctx.interact(base.with("stage"), stage, Rect::EVERYTHING, layer, Sense::Drag);
        let wheel = ctx.scroll_area(base.with("wheel"), stage, layer).y;
        let zoom_to = |me: &mut Self, z: f32, p: Vec2| {
            let z = z.clamp(1.0, 12.0);
            let z = if z < 1.02 { 1.0 } else { z };
            // What is under the pointer stays there.
            let from = p - frame.center() - me.want_pan;
            me.want_pan = me.want_pan + from - from * (z / me.want);
            me.want = z;
            if z == 1.0 {
                me.want_pan = Vec2::ZERO;
            }
        };
        let pointer = r.pointer.unwrap_or(frame.center());
        if self.open && wheel != 0.0 {
            zoom_to(self, self.want * (wheel * 0.0034).exp(), pointer);
        }
        if self.open && r.double_clicked {
            zoom_to(self, if self.want > 1.01 { 1.0 } else { 2.5 }, pointer);
        }
        if r.held && !r.pressed && self.want > 1.0 {
            self.want_pan += r.delta;
            self.pan.set(self.pan.value() + r.delta);
        }
        if self.want > 1.0 {
            // At least a part of it stays in view.
            let room = (fitted.size() * self.want + frame.size() * 0.2) * 0.5;
            self.want_pan = self.want_pan.max(-room).min(room);
            if r.hovered || r.held {
                ctx.cursor = Cursor::Grab;
            }
        }
        let quick = ctx.tuning(Tuning::new(0.18, 1.0));
        if self.zoom.step(self.want, quick, ctx.dt) | self.pan.step(self.want_pan, quick, ctx.dt) {
            ctx.request_repaint();
        }

        // It grows out of its place in the grid and goes back there.
        let (target, center, size) = if self.open {
            (fitted, OPEN.0, OPEN.1)
        } else {
            let away = Rect::from_center_size(fitted.center(), fitted.size() * 0.8);
            (home.unwrap_or(away), CLOSE, CLOSE)
        };
        if std::mem::take(&mut self.turned) && self.open {
            self.hero = SpringRect::new(fitted);
        }
        if self.slide.step(0.0, ctx.tuning(Tuning::new(0.32, 1.0)), ctx.dt) {
            ctx.request_repaint();
        } else {
            self.out = None;
        }
        if self.hero.step(target, ctx.tuning(center), ctx.tuning(size), ctx.dt) {
            ctx.request_repaint();
        }
        let hero = self.hero.rect();
        let z = self.zoom.value;
        let mid = frame.center() + (hero.center() - frame.center()) * z + self.pan.value();
        let at = Rect::from_center_size(mid + vec2(self.far * self.slide.value, 0.0), hero.size() * z);
        (self.place, self.room) = (at, stage.width());
        let now = ctx.time;
        let fade = |since: f64, over: f64| ((now - since) / over).clamp(0.0, 1.0) as f32;
        let old = self.before.map(|b| (b.0, 1.0 - fade(b.1, 0.14))).filter(|b| b.1 > 0.0);
        let mut busy = old.is_some();
        // Without a place to go back to it just fades.
        let alpha = if !self.open && home.is_none() { t } else { 1.0 };
        let round = 12.0 + 2.0 * t;
        let one = |p: &mut Painter, k: u64, at: Rect, alpha: f32, busy: &mut bool| {
            let big = if k == key { big } else { pics.full(k) };
            let sharp = big.map_or(0.0, |b| fade(b.since, 0.12));
            *busy |= big.is_some() && sharp < 1.0;
            if sharp < 1.0
                && let Some(s) = pics.small(k)
            {
                p.image(at, round, s.image, cover(s.aspect, at), Color::WHITE.fade(alpha));
            }
            if let Some(b) = big {
                p.image(at, round, b.image, cover(b.aspect, at), Color::WHITE.fade(sharp * alpha));
            }
        };
        let s = self.slide.value.clamp(0.0, 1.0);
        let come = if self.out.is_some() { ((1.0 - s) / 0.2).min(1.0) } else { 1.0 };
        {
            let mut p = ctx.painter(layer, body);
            let mask = p.add_mask(body, RADIUS, false, Feather::default());
            p.mask = mask;
            p.shadow(at, 14.0, 22.0, Color::black(0.4 * t * alpha * come));
            one(&mut p, key, at, alpha * come, &mut busy);
            if let Some((k, from)) = self.out {
                // It is gone before it stops, wherever it stops.
                let alpha = alpha * (s / 0.35).min(1.0);
                let at = from.translate(vec2(self.far * (self.slide.value - 1.0), 0.0));
                p.shadow(at, 14.0, 22.0, Color::black(0.4 * t * alpha));
                one(&mut p, k, at, alpha, &mut busy);
            }
            if let Some((k, a)) = old {
                one(&mut p, k, contain(shape(k), frame), a, &mut busy);
            }
            p.stroke(at, 14.0, 0.8, Color::white(0.14 * alpha * come));
        }
        if busy {
            ctx.request_repaint();
        }
        // A click beside the picture closes the viewer.
        let still = (pointer - ctx.input.press_origin).length() < 5.0;
        if r.clicked && still && !at.contains(pointer) {
            self.open = false;
        }

        let mut ui = Ui::new(ctx, layer, base.with("ui"), body);
        ui.clip = body;
        ui.opacity = t;
        ui.surface = surface;
        ui.enabled = self.open;
        if self.list.len() > 1 {
            self.strip(&mut ui, stage, pics);
        }
        if panel > 0.0 {
            // It comes in from the right.
            let by = 40.0 * (1.0 - t);
            let at = Rect { min: vec2(stage.max.x + by, body.min.y + 16.0), max: vec2(body.max.x - 16.0 + by, body.max.y - 16.0) };
            ui.ctx.interact(base.with("panel"), at, Rect::EVERYTHING, ui.layer, Sense::Click);
            let mut g = Glass::new(at, 24.0, ui.ctx.theme.thick).presence(t);
            let surface = ui.ctx.prepare_glass(base.with("panel"), &mut g, false).surface();
            ui.painter().glass(&g);
            ui.surface = surface;
            ui.in_rect("panel", at.shrink(18.0), |ui| f(ui, key));
        }
        let x = Rect::from_min_size(vec2(body.max.x - 60.0, body.min.y + 29.0), Vec2::splat(30.0));
        if quiet(&mut ui, base.with("close"), x, Icon::Close, "Close").clicked {
            self.open = false;
        }
        if self.open && !shell.typing {
            let step = |k: Key, by: i64| if ctx.input.key(k) { by } else { 0 };
            let to = self.at as i64 + step(Key::Right, 1) + step(Key::Left, -1);
            let now = ctx.time;
            if to != self.at as i64 {
                self.go(to.max(0) as usize, now);
                ctx.request_repaint();
            }
            if ctx.input.take_key(Key::Escape) {
                self.open = false;
                ctx.request_repaint();
            }
        }
        true
    }

    /// The pictures before and after, small, along the bottom.
    fn strip(&mut self, ui: &mut Ui, stage: Rect, pics: &Pics) {
        let one = vec2((STRIP / 1.44).floor(), STRIP);
        let step = one.x + 6.0;
        if self.strip.step(self.at as f32, ui.ctx.tuning(Tuning::new(0.32, 0.95)), ui.ctx.dt) {
            ui.ctx.request_repaint();
        }
        let y = stage.max.y - STRIP - 20.0;
        let mid = stage.center().x;
        let half = (stage.width() * 0.5 / step) as i64 + 1;
        let center = self.strip.value;
        let area = Rect { min: vec2(stage.min.x + 24.0, y - 10.0), max: vec2(stage.max.x - 20.0, y + STRIP + 10.0) };
        let feather = Feather { left: 50.0, right: 50.0, ..Default::default() };
        let mask = ui.painter().add_mask(area, 0.0, false, feather);
        let (old, clip) = (ui.mask, ui.clip);
        ui.mask = mask;
        ui.clip = area;
        let mut to = None;
        for n in (center as i64 - half).max(0)..=(center as i64 + half).min(self.list.len() as i64 - 1) {
            let n = n as usize;
            let near = (1.0 - (n as f32 - center).abs()).clamp(0.0, 1.0);
            let x = mid + (n as f32 - center) * step;
            let r = Rect::from_center_size(vec2(x, y + STRIP * 0.5), one * (0.86 + 0.14 * near));
            let id = Id::new(("strip", self.list[n]));
            let res = ui.interact(id, r.expand(3.0), Sense::Click);
            if res.hovered {
                ui.ctx.cursor = Cursor::Pointer;
            }
            let h = ui.ctx.animate_bool(id, res.hovered, Tuning::SNAP);
            let fill = ui.surface.fill_color();
            let mut p = ui.painter();
            let light = 0.5 + 0.5 * near.max(h * 0.7);
            match pics.small(self.list[n]) {
                Some(pic) => p.image(r, 8.0, pic.image, cover(pic.aspect, r), Color::WHITE.fade(light)),
                None => p.fill(r, 8.0, fill),
            }
            p.stroke(r.expand(1.5), 9.0, 2.0, Color::white(0.9 * near));
            if res.clicked {
                to = Some(n);
            }
        }
        (ui.mask, ui.clip) = (old, clip);
        if let Some(n) = to {
            let now = ui.ctx.time;
            self.go(n, now);
            ui.ctx.request_repaint();
        }
    }
}
