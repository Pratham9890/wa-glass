//! How chats look. A message of yours stands in the pool: pull the bead at its
//! corner and the words get larger, drop a color into it and it spreads from
//! where it fell.

use super::*;
use crate::app::theme::{PAINTS, paint};

/// The smallest and the largest words.
const SIZES: (f32, f32) = (12.0, 20.0);
const PAINT_Y: f32 = 291.0;
/// Where your message ends, and its middle.
const OWN: Vec2 = vec2(596.0, 204.0);
const THEIRS: Vec2 = vec2(96.0, 124.0);

fn home(n: usize) -> Vec2 {
    vec2(84.0 + 54.0 * n as f32, PAINT_Y)
}

pub struct Look {
    beads: [Bead; PAINTS.len()],
    /// The words follow the bead with a little swing.
    size: Glide,
    from: f32,
    /// The color before, how far the new one has spread, and from where, as a
    /// share of the message.
    old: Color,
    spread: Glide,
    drop: Vec2,
    /// Something fell onto the message, and it gives way.
    dip: Glide,
}

impl Default for Look {
    fn default() -> Self {
        let beads = std::array::from_fn(|n| {
            let mut b = Bead::new(home(n), 0.38, 0.72);
            b.r = Glide::new(0.0, 0.4, 0.62);
            b
        });
        Self { beads, size: Glide::new(14.0, 0.24, 0.72), from: 14.0, old: MILK, spread: Glide::new(1.0, 0.7, 1.0), drop: Vec2::ZERO, dip: Glide::new(0.0, 0.4, 0.4) }
    }
}

impl Look {
    /// The beads roll to their places from the middle.
    pub fn come(&mut self, size: f32) {
        for (n, b) in self.beads.iter_mut().enumerate() {
            b.put(POOL.center().lerp(home(n), 0.4));
            b.r.set(0.0);
        }
        self.size.set(size);
        self.spread.set(1.0);
        self.dip.set(0.0);
    }
}

impl Pools {
    pub(super) fn look_pool(&mut self, b: &mut Board, shell: &mut Shell, pond: &mut Pond, dt: f32) -> bool {
        let look = &mut pond.look;
        // The picture behind all chats, dimmed as it is there.
        let wall = self.usual.1.clone();
        if let Some((image, shape)) = self.walls.of(&wall) {
            let r = Rect { min: b.at(60.0, 86.0), max: b.at(652.0, 252.0) };
            let mut p = b.paint();
            p.image(r, 24.0, image, cover(shape, r), Color::WHITE);
            p.fill(r, 24.0, Color::black(0.56));
        }

        // What somebody else says.
        let size = (look.size.now() * 4.0).round() / 4.0;
        let style = TextStyle::new(size);
        let l = b.ctx.text.layout("Did you find the blue jacket?", &style);
        let min = b.at(THEIRS.x, THEIRS.y) - vec2(0.0, l.size.y * 0.5 + size * 0.62);
        let r = Rect::from_min_size(min, l.size + vec2(size * 1.9, size * 1.24));
        let mut p = b.paint();
        p.liquid(&[r], &crate::app::chat::clear(0.0, 1.0));
        p.text(r.min + vec2(size * 0.95, size * 0.62), &l, Color::WHITE);

        // What you say, in your color.
        let l = b.ctx.text.layout("Packed. See you at the pier at nine", &style);
        let room = l.size + vec2(size * 1.9, size * 1.24);
        let end = b.at(OWN.x, OWN.y);
        let own = Rect::from_min_size(vec2(end.x - room.x, end.y - room.y * 0.5 + look.dip.now() * b.map.s), room);
        let now = paint(self.usual.0);
        let spread = look.spread.now();
        let glass = |c: Color| crate::app::chat::own_glass(c, 0.0, 1.0);
        let mut p = b.paint();
        if spread < 0.995 {
            // The new tint spreads from where it was dropped, the old one makes room.
            let at = own.min + vec2(own.width() * look.drop.x, own.height() * look.drop.y);
            let far = spread * own.width() * 1.12;
            for (color, out) in [(look.old, true), (now, false)] {
                let mask = p.add_mask(round(at, far), Corner::Circular(far), out, Feather::default());
                p.with_mask(mask, |p| p.liquid(&[own], &glass(color)));
            }
        } else {
            p.liquid(&[own], &glass(now));
        }
        p.text(own.min + vec2(size * 0.95, size * 0.62), &l, Color::WHITE);

        // The bead at its corner.
        let corner = vec2(own.min.x, own.max.y) + vec2(-b.px(6.0), b.px(6.0));
        let id = Id::new("look size");
        let q = b.touch(id, corner, b.px(12.0), Role::Slider, "Text size", &format!("{}", self.size));
        let mut to = self.size;
        if let Some(g) = b.grab.filter(|g| g.id == id) {
            if g.far == 0.0 {
                look.from = self.size;
            }
            if let Some(p) = q.at {
                // Away from the message, down and to the left, they grow.
                let by = p - (g.from + g.off);
                to = (look.from + (by.y - by.x) / b.map.s * 0.075).round();
            }
        }
        if b.ctx.shows_focus(id) {
            to += (b.ctx.input.key(Key::Up) as i32 - b.ctx.input.key(Key::Down) as i32) as f32;
        }
        if q.done == Some(true) {
            to = if self.size >= SIZES.1 { SIZES.0 } else { self.size + 1.0 };
        }
        let to = to.clamp(SIZES.0, SIZES.1);
        if to != self.size {
            self.size = to;
            shell.settings.set("text size", to);
            pond.say = format!("Text size {to}");
        }
        look.size.to = self.size;
        let on = b.ctx.animate_bool(id.with("over"), q.over, Tuning::SNAP).clamp(0.0, 1.0);
        let (near, r) = (vec2(own.min.x + 9.0, own.max.y - 6.0), b.px(8.0 + 2.5 * on));
        b.paint().line(corner, near, 1.4, Color::white(0.6));
        b.bead(corner, r, Color::WHITE, on * 0.8);

        // The colors.
        let mut poured = None;
        for (n, (name, color)) in PAINTS.iter().enumerate() {
            let bead = &mut look.beads[n];
            let q = b.touch(Id::new(("look paint", n)), b.at(bead.x.now(), bead.y.now()), b.px(16.0), Role::RadioButton, name, if self.usual.0 as usize == n { "Chosen" } else { "" });
            bead.lit.to = q.over as u8 as f32;
            bead.r.to = 16.0;
            match q.at {
                Some(p) => bead.put(b.back(p)),
                None => bead.to(home(n)),
            }
            if let Some(tap) = q.done {
                let at = b.at(bead.x.now(), bead.y.now());
                if tap {
                    poured = Some((n, vec2(at.x.clamp(own.min.x + 20.0, own.max.x - 20.0), own.max.y)));
                } else if own.expand(b.px(14.0)).contains(at) {
                    poured = Some((n, at));
                }
            }
            moving_name(b, name, *color, bead, self.usual.0 as usize == n);
        }
        if let Some((n, at)) = poured {
            look.old = now;
            look.drop = vec2(((at.x - own.min.x) / own.width()).clamp(0.0, 1.0), ((at.y - own.min.y) / own.height()).clamp(0.0, 1.0));
            look.spread.set(0.0);
            look.spread.to = 1.0;
            look.dip.s.velocity += 90.0;
            // It fell in, and a new one comes up where it was.
            look.beads[n].put(home(n) + vec2(0.0, 24.0));
            look.beads[n].r.set(0.0);
            self.usual.0 = n as u8;
            shell.settings.set("paint", n);
            pond.say = format!("{} for your messages", PAINTS[n].0);
        }

        self.look_wall(b, shell, &wall);

        // Four smaller things below.
        let look = &mut pond.look;
        let mut at = b.at(66.0, 334.0);
        let mut chip = |b: &mut Board, name: &str, on: bool| {
            let (hit, wide) = b.chip_at(name, at, 0.0, Some(on));
            at.x += wide + b.px(18.0);
            hit
        };
        if chip(b, "Enter sends", self.enter_sends) {
            self.enter_sends = !self.enter_sends;
            shell.settings.set("enter sends", self.enter_sends);
            pond.say = if self.enter_sends { "Enter sends, Shift Enter adds a line" } else { "Enter adds a line, Ctrl Enter sends" }.into();
        }
        if chip(b, "Link previews", self.make.peek.on) {
            self.make.peek.on = !self.make.peek.on;
            shell.settings.set("look at links", self.make.peek.on);
            pond.say = if self.make.peek.on { "This PC opens links you type to build the preview" } else { "Links are sent without a preview" }.into();
        }
        if chip(b, "Keep chats archived", self.keep_archived) {
            self.keep_archived = !self.keep_archived;
            shell.settings.set("keep archived", self.keep_archived);
            self.ask(Ask::KeepArchived(self.keep_archived));
            pond.say = if self.keep_archived { "Archived chats stay archived when a message comes" } else { "Archived chats come back when a message comes" }.into();
        }
        if chip(b, "Undo for 6 seconds", self.undoes) {
            self.undoes = !self.undoes;
            shell.settings.set("undo", self.undoes);
            pond.say = if self.undoes { "Leaving, deleting and reporting can be undone for 6 seconds" } else { "Leaving, deleting and reporting happen at once after you hold the button" }.into();
        }
        look.beads.iter_mut().fold(false, |m, d| d.step(b.ctx, dt) | m) | look.size.step(b.ctx, dt) | look.spread.step(b.ctx, dt) | look.dip.step(b.ctx, dt)
    }

    /// The picture behind all chats is one more bead, at the right.
    fn look_wall(&mut self, b: &mut Board, shell: &mut Shell, wall: &str) {
        let (at, r) = (b.at(628.0, PAINT_Y), b.px(18.0));
        let q = b.touch(Id::new("look wall"), at, r, Role::Button, "Wallpaper", "");
        let on = b.ctx.animate_bool(Id::new("look wall over"), q.over, Tuning::SNAP).clamp(0.0, 1.0);
        match self.walls.of(wall) {
            Some((image, shape)) => {
                let c = round(at, r);
                b.paint().image(c, Corner::Circular(r), image, cover(shape, c), Color::WHITE);
            }
            None => {
                b.dot(at, r, Color::white(0.14 + 0.08 * on));
                b.icon(at, r * 1.0, Icon::Photo, Color::WHITE);
            }
        }
        b.paint().stroke(round(at, r + 3.0 * on), Corner::Circular(r + 3.0 * on), 1.4, Color::white(0.5 + 0.4 * on));
        let mut left = at.x - r - b.px(8.0);
        if !wall.is_empty() {
            let c = vec2(left - 10.0, at.y);
            let t = b.touch(Id::new("look no wall"), c, 10.0, Role::Button, "Remove wallpaper", "");
            b.dot(c, 10.0, Color::white(if t.over { 0.34 } else { 0.18 }));
            b.icon(c, 12.0, Icon::Close, Color::WHITE);
            left -= 26.0;
            if t.done == Some(true) {
                self.usual_wall(shell, String::new());
            }
        }
        b.name("Wallpaper", vec2(left, at.y), Color::white(0.9), 1.0);
        if q.done == Some(true) {
            self.choose_wall(shell, "");
        }
    }
}

/// One color, and its name while the mouse is over it.
fn moving_name(b: &mut Board, name: &str, color: Color, bead: &Bead, chosen: bool) {
    let (at, r, lit) = (b.at(bead.x.now(), bead.y.now()), b.px(bead.r.now()), bead.lit.now());
    let on = b.ctx.animate_bool(Id::new(("look chosen", name)), chosen, Tuning::SNAP).clamp(0.0, 1.0);
    b.bead(at, r, color, lit.max(on * 0.85));
    if lit > 0.05 {
        let up = r + b.px(4.0) + b.size(8.0);
        b.name(name, at - vec2(0.0, up), Color::white(lit), 0.5);
    }
}
