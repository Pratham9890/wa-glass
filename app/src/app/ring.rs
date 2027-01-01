//! Somebody calls: who it is, and whether to answer, with or without your
//! picture.

use glass_kit::prelude::*;

use super::water::DARK;
use super::{Pools, tap};
use crate::model::{Ask, Dial, PersonId};

const SIZE: Vec2 = vec2(404.0, 68.0);
const GREEN: Color = Color::hex(0x2fae6d);
/// Nobody rings longer than this, even if the end is never heard.
const LONGEST: f64 = 70.0;

#[derive(Clone)]
struct Rings {
    /// The account.
    n: usize,
    /// The one who calls, or the group.
    who: PersonId,
    by: PersonId,
    id: String,
    video: bool,
}

#[derive(Default)]
pub struct Ring {
    call: Option<Rings>,
    on: bool,
    since: Option<f64>,
    t: Spring,
}

impl Ring {
    /// Somebody calls right now.
    pub fn rings(&self) -> bool {
        self.on && self.call.is_some()
    }
}

impl Pools {
    #[allow(clippy::too_many_arguments)]
    pub fn rings(&mut self, shell: &mut Shell, n: usize, who: PersonId, by: PersonId, id: String, video: bool, on: bool) {
        if on {
            self.ring.call = Some(Rings { n, who, by, id, video });
            (self.ring.on, self.ring.since) = (true, None);
        } else if self.ring.call.as_ref().is_some_and(|c| c.id == id) {
            self.ring.on = false;
        }
        let _ = shell;
    }

    /// This account goes, and the others move up.
    pub(super) fn ring_without(&mut self, gone: usize) {
        match &mut self.ring.call {
            Some(c) if c.n == gone => self.ring = Ring::default(),
            Some(c) if c.n > gone => c.n -= 1,
            _ => {}
        }
    }

    pub(super) fn ring_on(&self) -> bool {
        self.ring.on
    }

    pub(super) fn ringing(&mut self, ctx: &mut Context, shell: &mut Shell) {
        let Some(Rings { n, who, by, id: call, video }) = self.ring.call.clone() else { return };
        let since = *self.ring.since.get_or_insert(ctx.time);
        if ctx.time - since > LONGEST {
            self.ring.on = false;
        } else if self.ring.on {
            ctx.request_repaint_after(std::time::Duration::from_secs(2));
        }
        // It comes down from the edge as a drop and gets wide.
        let tuning = if self.ring.on { Tuning::new(0.44, 0.82) } else { Tuning::new(0.26, 1.0) };
        let moving = self.ring.t.step(self.ring.on as u8 as f32, ctx.tuning(tuning), ctx.dt * shell.pace);
        let t = self.ring.t.value;
        if moving {
            ctx.request_repaint();
        } else if !self.ring.on {
            self.ring = Ring::default();
            return;
        }
        let b = shell.room(ctx);
        let full = SIZE.x + if video { 48.0 } else { 0.0 };
        // Below the call you are in.
        let low = ctx.animate(Id::new("ring low"), if self.line.now.is_some() { 72.0 } else { 0.0 }, Tuning::SMOOTH);
        let wide = lerp(SIZE.y, full, smoothstep(0.25, 1.0, t) + (t - 1.0).max(0.0));
        let r = Rect::from_center_size(vec2(b.center().x, b.min.y + lerp(-40.0, 50.0 + low, t)), vec2(wide, SIZE.y));
        let id = Id::new("someone calls");
        let layer = ctx.layer(id, Order::Window);
        ctx.interact(id.with("block"), r, Rect::EVERYTHING, layer, Sense::Click);
        let mut m = shell.tune.control();
        m.blur += 5.0;
        let mut g = Glass::new(r, Corner::Capsule, m).presence(smoothstep(0.0, 0.3, t));
        g.shapes[0].tint = Some(DARK.alpha(0.72));
        ctx.prepare_glass(id, &mut g, false);
        ctx.painter(layer, Rect::EVERYTHING).glass(&g);
        let here = n == self.office.now && !self.lock.on;
        let name = if here { self.title_of(&who) } else { "Someone".into() };
        let color = if here { self.look_of(&who).0 } else { super::people::MILK };
        let image = self.look_of(&who).2;
        let image = image.filter(|_| here);
        let mut ui = Ui::new(ctx, layer, id.with("ui"), r);
        ui.surface = Surface::Glass { dark: 1.0 };
        ui.clip = r.shrink(1.0);
        ui.enabled = self.ring.on;
        let face = Rect::from_center_size(vec2(r.min.x + 34.0, r.center().y), Vec2::splat(46.0));
        let letter = ui.layout_text(&name.chars().next().unwrap_or('?').to_uppercase().to_string(), &TextStyle::new(19.0).weight(Weight::Semibold));
        let mut p = ui.painter();
        match image {
            Some(i) => p.image(face, Corner::Capsule, i, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE),
            None => {
                p.fill(face, Corner::Capsule, color);
                p.text_centered(face, &letter, super::people::INK, 1.0);
            }
        }
        ui.opacity = smoothstep(0.55, 1.0, t);
        let group = by != who;
        let room = r.width() - 70.0 - 22.0 - if video { 192.0 } else { 144.0 };
        let what = match (group, video) {
            (true, _) => format!("{} calls", if here { self.title_of(&by) } else { "Someone".into() }),
            (_, true) => "Video call".into(),
            _ => "Voice call".to_string(),
        };
        let a = fit(&mut ui, &name, &TextStyle::new(15.0).weight(Weight::Semibold), room);
        let l = fit(&mut ui, &what, &TextStyle::new(12.5), room);
        let mut p = ui.painter();
        p.text(vec2(face.max.x + 13.0, r.center().y - 19.0), &a, Color::WHITE);
        p.text(vec2(face.max.x + 13.0, r.center().y + 2.0), &l, Color::white(0.78));
        if let Some(n) = ui.access(id.with("who"), Role::Label, r) {
            n.label(format!("{name} is calling"));
        }
        // From the right: answer, with your picture, no, and later.
        let mut at = vec2(r.max.x - 34.0, r.center().y);
        let mut answer = None;
        if tap(&mut ui, id.with("yes"), at, 42.0, Icon::Phone, if video { "Answer without video" } else { "Answer" }, GREEN, Color::WHITE) {
            answer = Some(false);
        }
        at.x -= 48.0;
        if video {
            if tap(&mut ui, id.with("video"), at, 42.0, Icon::Video, "Answer with video", GREEN, Color::WHITE) {
                answer = Some(true);
            }
            at.x -= 48.0;
        }
        let no = tap(&mut ui, id.with("no"), at, 42.0, Icon::Hang, "Decline the call", Color::hex(0xe0564a), Color::WHITE);
        at.x -= 44.0;
        if tap(&mut ui, id.with("hide"), at, 38.0, Icon::ChevronUp, "Hide this call", Color::TRANSPARENT, Color::WHITE) {
            self.ring.on = false;
        }
        if no {
            self.ring.on = false;
            self.ask_of(n, Ask::Refuse { who: by, id: call });
        } else if let Some(camera) = answer {
            self.ring.on = false;
            let guests = if group { Vec::new() } else { vec![who.clone()] };
            self.call_begin(ctx, shell, n, Dial::Answer(call), who, group, guests, camera, r);
            if let Some(c) = &mut self.line.now {
                c.sees = video;
            }
        }
    }
}
