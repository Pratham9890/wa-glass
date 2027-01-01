//! What can't be done by accident: a button has to be held until it is full of
//! water, and runs empty when it is let go.

use glass_kit::prelude::*;
use glass_kit::rust_glass::paint::Feather;

/// So many seconds.
const LONG: f32 = 1.5;
const RED: Color = Color::hex(0xff8f80);
pub const WORDS: Color = Color::hex(0xffe3de);

/// How full it is after this frame, and whether it just got full. Without a
/// response it can't be pressed and is empty.
pub fn fill(ctx: &mut Context, id: Id, q: Option<&Response>) -> (f32, bool) {
    // How full it is, and it was full: it has to be let go first.
    let (mut t, mut over) = ctx.get::<(f32, bool)>(id);
    let was = t;
    if let Some(q) = q {
        let focus = ctx.shows_focus(id);
        // With the keyboard it is pressed several times.
        let key = focus && (ctx.input.key(Key::Enter) || ctx.input.key(Key::Space));
        over &= q.held;
        if key || (q.clicked && !q.released) {
            t += 0.3;
        } else if q.held && q.hovered && !over {
            // A frame that took long does not count for more.
            t += ctx.dt.min(0.05) / LONG;
        } else {
            t -= ctx.dt / if focus { 4.0 } else { 0.5 };
        }
    } else {
        t = 0.0;
    }
    t = t.clamp(0.0, 1.0);
    let full = t >= 1.0;
    if full {
        (t, over) = (0.0, true);
    }
    ctx.set(id, (t, over));
    if t != was || t > 0.0 {
        ctx.request_repaint();
    }
    (t, full)
}

/// Its plate and the water in it. `lit`: the mouse is over it.
pub fn paint(p: &mut Painter, r: Rect, corner: Corner, t: f32, lit: f32, time: f32) {
    p.fill(r, corner, RED.alpha(0.14 + 0.08 * lit));
    if t > 0.0 {
        let mask = p.add_mask(r, corner, false, Feather::default());
        p.with_mask(mask, |p| {
            // The front of the water leans and swings a little.
            let x = lerp(r.min.x - 8.0, r.max.x + 8.0, t);
            let rows = 12;
            for n in 0..rows {
                let (a, b) = (n as f32 / rows as f32, (n + 1) as f32 / rows as f32);
                let by = 5.0 * (a * 4.0 + time * 7.0).sin();
                let y = |t: f32| lerp(r.min.y, r.max.y, t).round();
                p.fill(Rect { min: vec2(r.min.x, y(a)), max: vec2(x + by, y(b)) }, 0.0, RED.alpha(0.62));
            }
        });
    }
    p.stroke(r, corner, 1.2, RED.alpha(0.6));
}
