//! Things that take the place of other things without a jump: another page on
//! the same sheet, rows that sort themselves anew, numbers that count on.
//! Everything goes by an id of the place and remembers what was there.

use std::hash::{DefaultHasher, Hash, Hasher};

use glass_kit::prelude::*;

/// What comes to a place that already had something else.
const COME: Tuning = Tuning { response: 0.30, damping: 1.0 };

/// From 0 to 1 after `what` at this place became something else. What is there
/// for the first time, or was away for a moment, is there at once: then the
/// panel around it moves already.
pub fn turned(ctx: &mut Context, id: Id, what: impl Hash) -> f32 {
    let id = id.with("trade");
    let mut h = DefaultHasher::new();
    what.hash(&mut h);
    let what = h.finish();
    let old = ctx.try_get::<(u64, Spring, u64)>(id).filter(|o| o.2 + 2 >= ctx.frame);
    let mut t = match old {
        Some((was, t, _)) if was == what => t,
        Some(_) => Spring::new(0.0),
        None => Spring::new(1.0),
    };
    if t.step(1.0, ctx.tuning(COME), ctx.dt) {
        ctx.request_repaint();
    }
    ctx.set(id, (what, t, ctx.frame));
    t.value.clamp(0.0, 1.0)
}

/// Everything drawn on `ui` from here on comes from this far away, `t` from 0
/// to 1 as [`turned`] says it.
pub fn come(ui: &mut Ui, t: f32, from: Vec2) {
    let by = from * (1.0 - t);
    ui.max_rect = ui.max_rect.translate(by);
    ui.cursor += by;
    ui.opacity *= smoothstep(0.0, 0.85, t);
}

/// Both at once.
pub fn trade(ui: &mut Ui, id: Id, what: impl Hash, from: Vec2) -> f32 {
    let t = turned(ui.ctx, id, what);
    come(ui, t, from);
    t
}

/// A row of a list that was sorted, sifted or filled anew: it glides from where
/// it was, and one that was not there comes in with `t`, which is [`turned`] of
/// the whole list. Returns where it is and how much of it can be seen. Rows
/// that only scroll into view are simply there. `origin` is the upper left of
/// what scrolls.
pub fn row(ctx: &mut Context, id: Id, place: Rect, origin: Vec2, t: f32) -> (Rect, f32) {
    let key = id.with("born");
    let old = ctx.try_get::<(bool, u64)>(key).filter(|o| o.1 + 1 >= ctx.frame);
    let born = t < 1.0 && old.is_none_or(|o| o.0);
    ctx.set(key, (born, ctx.frame));
    let at = glide(ctx, id, place, origin);
    if born { (at.translate(vec2(0.0, 10.0 * (1.0 - t))), smoothstep(0.1, 1.0, t)) } else { (at, 1.0) }
}

/// Words that stand somewhere by themselves: they fade in, and out again when
/// there is nothing to say, instead of being gone at once. Returns what to say
/// and how much of it can be seen.
pub fn said(ctx: &mut Context, id: Id, now: Option<String>) -> Option<(String, f32)> {
    let id = id.with("said");
    let t = ctx.animate_bool(id.with("t"), now.is_some(), if now.is_some() { COME } else { Tuning::new(0.18, 1.0) }).clamp(0.0, 1.0);
    if let Some(now) = now {
        ctx.set(id, now);
    }
    if t < 0.01 { None } else { Some((ctx.get::<String>(id), t)) }
}

/// What a number or a word at this place was before, and from 0 to 1 how far
/// the new one has taken over.
pub fn words(ctx: &mut Context, id: Id, now: &str) -> (Option<String>, f32) {
    let key = id.with("words");
    let old = ctx.try_get::<(String, String, u64)>(key).filter(|o| o.2 + 2 >= ctx.frame);
    let (shown, was) = match old {
        Some((shown, was, _)) if shown == now => (shown, was),
        Some((shown, ..)) => (now.to_string(), shown),
        None => (now.to_string(), now.to_string()),
    };
    let t = turned(ctx, id, now);
    ctx.set(key, (shown, was.clone(), ctx.frame));
    ((t < 1.0 && was != now).then_some(was), t)
}

/// Draws a number in the middle of `r`: a new one comes from below while the
/// old one leaves upwards.
pub fn count(ctx: &mut Context, layer: usize, id: Id, r: Rect, now: &str, style: &TextStyle, color: Color, scale: f32) {
    let (was, t) = words(ctx, id, now);
    let far = r.height() * 0.55;
    if let Some(was) = was {
        let l = ctx.text.layout(&was, style);
        ctx.painter(layer, r).text_centered(r.translate(vec2(0.0, -far * t)), &l, color.fade(1.0 - smoothstep(0.0, 0.6, t)), scale);
    }
    let l = ctx.text.layout(now, style);
    ctx.painter(layer, r).text_centered(r.translate(vec2(0.0, far * (1.0 - t))), &l, color.fade(smoothstep(0.25, 1.0, t)), scale);
}
