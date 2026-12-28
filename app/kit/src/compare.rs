//! Two pictures on top of each other with a line to drag between them, or
//! side by side. Both zoom and move together.

use rust_glass::animation::{Spring2d, SpringRect};
use rust_glass::context::Cursor;
use rust_glass::geometry::lerp;
use rust_glass::input::Key;
use rust_glass::prelude::*;

use crate::look::{contain, cover, quiet};
use crate::motion::{CLOSE, OPEN};
use crate::pics::Pics;
use crate::shell::{RADIUS, Shell};

/// Space between the two.
const GAP: f32 = 12.0;

pub struct Compare {
    pub keys: [u64; 2],
    open: bool,
    t: Spring,
    hero: [SpringRect; 2],
    zoom: Spring,
    want: f32,
    pan: Spring2d,
    want_pan: Vec2,
    /// On top of each other, with a line to drag between them.
    pub slider: bool,
    over: Spring,
    /// Where the line is, from 0 to 1.
    line: f32,
    /// The line is being dragged, not the pictures.
    held: bool,
}

impl Compare {
    /// `from` is where the two cards are.
    pub fn new(keys: [u64; 2], from: [Option<Rect>; 2], shell: &Shell) -> Self {
        let small = Rect::from_center_size(shell.body.center(), shell.body.size() * 0.4);
        Self {
            keys,
            open: true,
            t: Spring::new(0.0),
            hero: from.map(|r| SpringRect::new(r.unwrap_or(small))),
            zoom: Spring::new(1.0),
            want: 1.0,
            pan: Spring2d::new(Vec2::ZERO),
            want_pan: Vec2::ZERO,
            slider: true,
            over: Spring::new(1.0),
            line: 0.5,
            held: false,
        }
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// Draws it. `home` is where the two cards are now. Returns `false` once
    /// it has closed.
    pub fn show(&mut self, ctx: &mut Context, shell: &Shell, pics: &Pics, home: [Option<Rect>; 2]) -> bool {
        let body = shell.body;
        let tuning = if self.open { Tuning::new(0.36, 1.0) } else { Tuning::new(0.26, 1.0) };
        let moving = self.t.step(self.open as u32 as f32, ctx.tuning(tuning), ctx.dt);
        let t = self.t.value.clamp(0.0, 1.0);
        if moving {
            ctx.request_repaint();
        }
        if !self.open && (t < 0.004 || !moving) {
            return false;
        }
        let base = Id::new("compare");
        let layer = ctx.layer(base, Order::Window);
        ctx.interact(base.with("block"), body, Rect::EVERYTHING, layer, Sense::Click);
        let mut g = Glass::new(body, RADIUS, shell.tune.veil()).presence(t);
        let surface = ctx.prepare_glass(base, &mut g, false).surface();
        ctx.painter(layer, Rect::EVERYTHING).glass(&g);

        let stage = Rect { min: body.min + vec2(24.0, 70.0), max: body.max - vec2(24.0, 24.0) };
        let half = vec2((stage.width() - GAP) * 0.5, stage.height());
        let slider = self.slider && self.open;
        let frames = [0.0, 1.0].map(|n| match slider {
            true => stage,
            false => Rect::from_min_size(stage.min + vec2(n * (half.x + GAP), 0.0), half),
        });
        let small = self.keys.map(|k| pics.small(k));
        let big = self.keys.map(|k| pics.full(k));
        let shapes = [0, 1].map(|n| big[n].or(small[n]).map_or(1.0, |p| p.aspect));
        if self.over.step(slider as u32 as f32, ctx.tuning(Tuning::new(0.38, 0.95)), ctx.dt) {
            ctx.request_repaint();
        }
        let over = self.over.value.clamp(0.0, 1.0);
        // Where the line goes from end to end.
        let track = contain(shapes[0], stage).union(contain(shapes[1], stage));
        let line = track.min.x + track.width() * self.line;

        let r = ctx.interact(base.with("stage"), stage, Rect::EVERYTHING, layer, Sense::Drag);
        let wheel = ctx.scroll_area(base.with("wheel"), stage, layer).y;
        let pointer = r.pointer.unwrap_or(stage.center());
        let under = frames[(pointer.x > stage.center().x) as usize];
        let zoom_to = |me: &mut Self, z: f32| {
            let z = z.clamp(1.0, 12.0);
            let z = if z < 1.02 { 1.0 } else { z };
            let from = pointer - under.center() - me.want_pan;
            me.want_pan = if z == 1.0 { Vec2::ZERO } else { me.want_pan + from - from * (z / me.want) };
            me.want = z;
        };
        if self.open && wheel != 0.0 {
            zoom_to(self, self.want * (wheel * 0.0034).exp());
        }
        if self.open && r.double_clicked {
            zoom_to(self, if self.want > 1.01 { 1.0 } else { 2.5 });
        }
        let near = (pointer.x - line).abs() < 18.0;
        if r.pressed {
            self.held = slider && (near || self.want == 1.0 && track.contains(pointer));
        }
        if r.held && self.held {
            self.line = ((pointer.x - track.min.x) / track.width().max(1.0)).clamp(0.0, 1.0);
        }
        if self.want > 1.0 {
            if r.held && !r.pressed && !self.held {
                self.want_pan += r.delta;
                self.pan.set(self.pan.value() + r.delta);
            }
            let room = under.size() * (self.want * 0.5);
            self.want_pan = self.want_pan.max(-room).min(room);
        }
        if r.hovered || r.held {
            if slider && (near || self.held) {
                ctx.cursor = Cursor::ResizeHorizontal;
            } else if self.want > 1.0 {
                ctx.cursor = Cursor::Grab;
            }
        }
        let quick = ctx.tuning(Tuning::new(0.18, 1.0));
        if self.zoom.step(self.want, quick, ctx.dt) | self.pan.step(self.want_pan, quick, ctx.dt) {
            ctx.request_repaint();
        }
        let z = self.zoom.value;
        for n in 0..2 {
            let fitted = contain(shapes[n], frames[n]);
            let away = Rect::from_center_size(fitted.center(), fitted.size() * 0.86);
            let to = if self.open { fitted } else { home[n].unwrap_or(away) };
            let (a, b) = if self.open { OPEN } else { (CLOSE, CLOSE) };
            if self.hero[n].step(to, ctx.tuning(a), ctx.tuning(b), ctx.dt) {
                ctx.request_repaint();
            }
            let hero = self.hero[n].rect();
            let mid = frames[n].center() + (hero.center() - frames[n].center()) * z + self.pan.value();
            let at = Rect::from_center_size(mid, hero.size() * z);
            let k = if self.open || home[n].is_some() { 1.0 } else { t };
            let now = ctx.time;
            let mut p = ctx.painter(layer, body);
            // A large one stays on its side, and with the slider each one
            // ends at the line.
            if self.open && (z > 1.001 || over > 0.001) {
                let edge = |side: f32| lerp(stage.center().x + side * GAP * 0.5, line, over);
                let mut clip = stage;
                if n == 0 { clip.max.x = edge(-1.0) } else { clip.min.x = edge(1.0) }
                let mask = p.add_mask(clip, 14.0 * (1.0 - over), false, Default::default());
                p.mask = mask;
            } else {
                p.shadow(at, 14.0, 22.0, Color::black(0.4 * t * k));
            }
            let sharp = big[n].map_or(0.0, |b| ((now - b.since) / 0.12).clamp(0.0, 1.0) as f32);
            if sharp < 1.0 && let Some(s) = small[n] {
                p.image(at, 14.0, s.image, cover(s.aspect, at), Color::WHITE.fade(k));
            }
            if let Some(b) = big[n] {
                p.image(at, 14.0, b.image, cover(b.aspect, at), Color::WHITE.fade(sharp * k));
            }
            p.stroke(at, 14.0, 0.8, Color::white(0.14 * k));
            if big[n].is_some() && sharp < 1.0 {
                ctx.request_repaint();
            }
        }
        if over > 0.01 && self.open {
            let on = ctx.animate_bool(base.with("near"), r.hovered && near || self.held && r.held, Tuning::SNAP);
            let y = if z > 1.001 { (stage.min.y, stage.max.y) } else { (track.min.y, track.max.y) };
            let mut p = ctx.painter(layer, body);
            p.opacity = over * t;
            let bar = Rect { min: vec2(line - 1.0, y.0), max: vec2(line + 1.0, y.1) };
            p.shadow(bar, 1.0, 8.0, Color::black(0.5));
            p.fill(bar, 1.0, Color::WHITE);
            let knob = Rect::from_center_size(vec2(line, stage.center().y), Vec2::splat(38.0 + 4.0 * on));
            p.shadow(knob, Corner::Capsule, 10.0, Color::black(0.4));
            p.fill(knob, Corner::Capsule, Color::WHITE);
            for (icon, side) in [(Icon::ChevronLeft, -1.0), (Icon::ChevronRight, 1.0)] {
                p.icon(knob.center() + vec2(side * 7.0, 0.0), 15.0, icon, Color::gray(0.2));
            }
        }
        let still = (pointer - ctx.input.press_origin).length() < 5.0;
        let beside = (0..2).all(|n| !contain(shapes[n], frames[n]).contains(pointer));
        if r.clicked && still && self.want == 1.0 && beside {
            self.open = false;
        }

        let mut ui = Ui::new(ctx, layer, base.with("ui"), body);
        ui.clip = body;
        ui.opacity = t;
        ui.surface = surface;
        ui.enabled = self.open;
        let mut way = self.slider as usize;
        let place = Rect::from_center_size(vec2(stage.center().x, body.min.y + 38.0), vec2(230.0, 34.0));
        ui.in_rect("way", place, |ui| ui.add(Segmented::new(&mut way, &["Side by side", "Slider"]).width(230.0)));
        if (way == 1) != self.slider {
            self.slider = way == 1;
            (self.want, self.want_pan, self.line) = (1.0, Vec2::ZERO, 0.5);
            ui.ctx.request_repaint();
        }
        let x = Rect::from_min_size(vec2(body.max.x - 60.0, body.min.y + 23.0), Vec2::splat(30.0));
        if quiet(&mut ui, base.with("close"), x, Icon::Close, "Close").clicked {
            self.open = false;
        }
        if self.open && ctx.input.take_key(Key::Escape) {
            self.open = false;
            ctx.request_repaint();
        }
        true
    }
}
