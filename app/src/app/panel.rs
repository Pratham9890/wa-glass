//! A sheet of glass of its own above the drops. It grows out of the button
//! that opened it and goes back into it, and never runs together with drops.

use glass_kit::prelude::*;
use glass_kit::rust_glass::animation::SpringRect;

use super::water::DARK;

pub struct Panel {
    pub on: bool,
    /// How far it has formed, and where its glass is meanwhile.
    t: Spring,
    shape: SpringRect,
    /// Where it comes from.
    home: Rect,
    /// It was opened in this frame, that click does not close it.
    young: bool,
    /// The rest of the window can still be used.
    pub free: bool,
    /// Clicks here go through to what is below it.
    pub through: Option<Rect>,
}

impl Default for Panel {
    fn default() -> Self {
        Self { on: false, t: Spring::new(0.0), shape: SpringRect::new(Rect::ZERO), home: Rect::ZERO, young: false, free: false, through: None }
    }
}

impl Panel {
    pub fn open(&mut self, home: Rect) {
        // Opened again on its way back, it turns around where it is.
        if !self.there() {
            self.shape = SpringRect::new(home);
        }
        (self.on, self.home, self.young) = (true, home, true);
    }
    /// It goes there when it closes.
    pub fn toward(&mut self, home: Rect) {
        self.home = home;
    }
    pub fn close(&mut self) {
        self.on = false;
    }
    /// Whether any of it can be seen.
    pub fn there(&self) -> bool {
        self.on || self.t.value > 0.004
    }

    /// Draws it, with `f` for what is on it, laid out in `target` with 22
    /// points of padding. Closes with Escape and, unless `stays`, with a
    /// click beside it. Returns whether it is still there.
    pub fn show(&mut self, ctx: &mut Context, shell: &mut Shell, name: &str, target: Rect, stays: bool, f: impl FnOnce(&mut Ui, &mut Shell)) -> bool {
        // Its middle arrives before its size, so it seems to pour out of the
        // button. Closing takes half as long and does not swing.
        let (dt, back) = (ctx.dt * shell.pace, Tuning::new(0.25, 1.0));
        let (form, go, grow) = if self.on { (Tuning::new(0.32, 1.0), Tuning::new(0.36, 0.88), Tuning::new(0.42, 0.82)) } else { (Tuning::new(0.22, 1.0), back, back) };
        let mut moving = self.t.step(self.on as u8 as f32, ctx.tuning(form), dt);
        moving |= self.shape.step_within(if self.on { target } else { self.home }, ctx.tuning(go), ctx.tuning(grow), dt, 0.05);
        if moving {
            ctx.request_repaint();
        } else if !self.on {
            return false;
        }
        let t = self.t.value.max(0.0);
        if t < 0.004 && !self.on {
            return false;
        }
        let id = Id::new(("panel", name));
        let layer = ctx.layer(id, Order::Window);
        let mut beside = false;
        if !self.free {
            let room = shell.room(ctx);
            // Around the hole, if there is one.
            let hole = self.through.unwrap_or(Rect::from_min_size(room.min, Vec2::ZERO));
            let parts = [
                Rect { min: room.min, max: vec2(room.max.x, hole.min.y) },
                Rect { min: vec2(room.min.x, hole.max.y), max: room.max },
                Rect { min: vec2(room.min.x, hole.min.y), max: vec2(hole.min.x, hole.max.y) },
                Rect { min: vec2(hole.max.x, hole.min.y), max: vec2(room.max.x, hole.max.y) },
            ];
            for (n, part) in parts.into_iter().enumerate() {
                beside |= part.is_positive() && ctx.interact(id.with(("beside", n)), part, Rect::EVERYTHING, layer, Sense::Click).clicked;
            }
        }
        let r = self.shape.rect();
        ctx.interact(id.with("block"), r, Rect::EVERYTHING, layer, Sense::Click);
        let mut m = shell.tune.control();
        m.blur += 5.0;
        let corner = lerp(self.home.height() * 0.5, 30.0, smoothstep(0.0, 0.8, t)).min(r.height() * 0.5);
        let mut g = Glass::new(r, corner, m).presence(smoothstep(0.0, 0.25, t));
        g.shapes[0].tint = Some(DARK.alpha(0.68));
        ctx.prepare_glass(id, &mut g, false);
        ctx.painter(layer, Rect::EVERYTHING).glass(&g);
        // Laid out at its full size, it comes into view as the glass grows.
        let shift = (r.center() - target.center()) * 0.5;
        let mut ui = Ui::new(ctx, layer, id.with("ui"), target.translate(shift).shrink(22.0));
        ui.clip = r.shrink(1.0);
        ui.opacity = smoothstep(0.3, 0.9, t);
        ui.surface = Surface::Glass { dark: 1.0 };
        ui.enabled = self.on;
        f(&mut ui, shell);
        // What is on it comes into focus as it forms.
        ctx.painter(layer, Rect::EVERYTHING).blur(r.shrink(1.0), (corner - 1.0).max(0.0), 9.0 * (1.0 - smoothstep(0.3, 0.95, t)));
        if self.on && !self.young && !self.free && ((beside && !stays) || ctx.input.take_key(Key::Escape)) {
            self.on = false;
            ctx.request_repaint();
        }
        self.young = false;
        true
    }
}
