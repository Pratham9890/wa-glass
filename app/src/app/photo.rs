//! A photo lifted out of its chat. It grows from its place in the messages,
//! rises above everything, and goes back there.

use glass_kit::prelude::*;
use glass_kit::look::fit;
use glass_kit::rust_glass::accessibility::Role;
use glass_kit::rust_glass::context::Cursor;

use super::{Pools, tap};
use crate::model::Kind;

/// The photo that leaves sideways while the next one comes.
pub struct Slide {
    id: String,
    shape: f32,
    /// 1: the next one, from the right. -1: the one before.
    way: f32,
    t: Spring,
}

/// Between two photos on their way.
const GAP: f32 = 18.0;

impl Pools {
    /// Moves the photo. Returns whether it still moves.
    pub(super) fn move_photo(&mut self, ctx: &Context, shell: &Shell, dt: f32) -> bool {
        let Some(away) = self.away else { return false };
        let b = shell.body;
        if self.photo.is_some() {
            let r = if self.big {
                Rect { min: b.min + vec2(14.0, 14.0), max: b.max - vec2(14.0, 14.0) }
            } else {
                b.shrink2(vec2(b.width() * 0.125, b.height() * 0.0825))
            };
            // What a message says about its video may be wrong, such as for one
            // that was filmed upright. The video itself knows.
            let m = &self.chats[away.0].messages[away.1];
            let shape = self.film_image(&m.id).map_or_else(|| self.aspect(m), |f| f.1.clamp(0.2, 5.0));
            let side = shell.side();
            let r = if side && self.big { ctx.screen.shrink(20.0) } else { r };
            let w = r.width().min(r.height() * shape);
            let r = Rect::from_center_size(r.center(), vec2(w, w / shape));
            let r = if side && !self.big { self.photo_beside(ctx.screen, away.0, shape) } else { r };
            self.sheet.sheet_to(r, if self.big { 26.0 } else { 34.0 }, true);
        } else if self.flow.wide[away.0] > 0.0
            && let Some(&t) = self.thumbs.get(&away)
        {
            // The chat may be on its way too, so its place is followed.
            self.sheet.sheet_to(t, super::chat::PHOTO, false);
        } else {
            // Its chat was closed: it goes into the drop.
            let c = self.flow.blobs[away.0].head();
            self.sheet.sheet_to(Rect::from_center_size(c, Vec2::splat(20.0)), 10.0, false);
        }
        if ctx.theme.reduce_motion {
            self.sheet.snap();
        }
        let moving = self.sheet.step(dt);
        if self.photo.is_none() && (!moving || self.sheet.opened() < 0.003) {
            self.away = None;
            return true;
        }
        moving
    }

    /// The photo or video before (-1) or after (1) the lifted one, in the same
    /// chat.
    fn photo_by(&self, by: i32) -> Option<usize> {
        let (k, i) = self.photo?;
        let all = &self.chats[k].messages;
        let fits = |n: &usize| matches!(all[*n].kind, Kind::Photo | Kind::Video) && self.pic(&all[*n]);
        if by < 0 { (0..i).rev().find(fits) } else { (i + 1..all.len()).find(fits) }
    }

    pub(super) fn photo_step(&mut self, ctx: &mut Context, by: i32) {
        let (Some((k, i)), Some(to)) = (self.photo, self.photo_by(by)) else { return };
        let m = &self.chats[k].messages[i];
        self.slide = Some(Slide { id: m.id.clone(), shape: self.shape(m), way: by.signum() as f32, t: Spring::new(0.0) });
        (self.photo, self.away) = (Some((k, to)), Some((k, to)));
        self.dirty = true;
        ctx.request_repaint();
    }

    /// Drawn last on the layer of the chats. On a layer of its own a click on
    /// a chat could raise that chat above the photo.
    pub(super) fn photo(&mut self, ctx: &mut Context, shell: &mut Shell, layer: usize) {
        let Some((k, i)) = self.away else { return };
        let on = self.photo.is_some();
        let t = self.sheet.opened();
        let r = self.sheet.card();
        let r = r.shrink(if self.big { 0.0 } else { 8.0 * t });
        let corner = (self.sheet.r.now() - 8.0 * t).max(8.0);
        let (m, name) = (&self.chats[k].messages[i], self.chats[k].name.clone());
        let film = m.kind == Kind::Video;
        let (mut picture, title) = (self.pictures.get(&m.id).copied(), m.text.clone());
        let (m, mut shape) = (m.m.clone(), self.shape(m));
        if let Some((i, s)) = self.film_image(&m.id) {
            (picture, shape) = (Some(i), s);
        }
        if on {
            self.look_at(&m, true, ctx.time);
        }
        // The ones beside it are made ready, so they can come at once.
        let beside = [-1, 1].map(|by| self.photo_by(by));
        for i in beside.into_iter().flatten() {
            let m = self.chats[k].messages[i].m.clone();
            self.look_at(&m, true, ctx.time);
        }
        if let Some(s) = &mut self.slide {
            if s.t.step(1.0, ctx.tuning(Tuning::new(0.36, 1.0)), ctx.dt * shell.pace) {
                ctx.request_repaint();
            } else {
                self.slide = None;
            }
        }
        let came = self.slide.as_ref().map_or(1.0, |s| s.t.value.clamp(0.0, 1.0));

        let old = ctx.ghost;
        ctx.ghost |= !on;
        let side = shell.side_there();
        if side {
            // There is no window to lie on, so it brings its own glass.
            let mut m = shell.tune.control();
            m.blur += 5.0;
            let mut g = Glass::new(self.sheet.card().expand(2.0 * t), corner + 9.0, m).presence(smoothstep(0.0, 0.3, t));
            g.shapes[0].tint = Some(super::water::DARK.alpha(0.5));
            ctx.prepare_glass(Id::new("below photo"), &mut g, false);
            ctx.painter(layer, Rect::EVERYTHING).glass(&g);
        }
        let around = shell.room(ctx);
        let mut close = ctx.interact(Id::new("around photo"), around, Rect::EVERYTHING, layer, Sense::Click).clicked;
        let id = Id::new("photo sheet");
        let (mut forward, mut step) = (None, 0);
        let hit = ctx.interact(id, r, Rect::EVERYTHING, layer, Sense::Click);
        if hit.hovered {
            ctx.cursor = Cursor::Pointer;
        }
        if hit.clicked && film {
            self.film_toggle();
            ctx.request_repaint();
        } else if hit.clicked {
            self.big = !self.big;
            ctx.request_repaint();
        }
        let mut p = ctx.painter(layer, Rect::EVERYTHING);
        if !side {
            p.fill(shell.body, glass_kit::shell::RADIUS, Color::rgb(0.03, 0.055, 0.07).alpha(lerp(0.55, 0.8, self.big as u8 as f32) * t));
        }
        p.shadow(r.translate(vec2(0.0, 22.0)), corner, 30.0, Color::black(0.5 * t));
        if came < 1.0 || picture.is_none() {
            // Behind both, and until there is something to see.
            p.fill(r, corner, Color::rgb(0.06, 0.09, 0.11));
        }
        match &self.slide {
            Some(s) => {
                let far = (r.width() + GAP) * s.way;
                let mask = p.add_mask(r, corner, false, Default::default());
                let old = self.pictures.get(&s.id).copied();
                p.with_mask(mask, |p| {
                    for (image, shape, x) in [(old, s.shape, -far * came), (picture, shape, far * (1.0 - came))] {
                        if let Some(i) = image {
                            p.image(r.translate(vec2(x, 0.0)), 0.0, i, cover(shape, r), Color::WHITE);
                        }
                    }
                });
            }
            None => {
                if let Some(i) = picture {
                    p.image(r, corner, i, cover(shape, r), Color::WHITE);
                }
            }
        }
        p.stroke(r.expand(0.5), corner, 1.5, Color::white(0.45 * t));

        // The words come once there is room for them.
        let words = ((t - 0.6) * 3.0).clamp(0.0, 1.0) * ((r.width() - 330.0) / 90.0).clamp(0.0, 1.0);
        if words > 0.0 {
            let mut ui = Ui::new(ctx, layer, id, r);
            ui.opacity = words;
            ui.clip = r;
            let foot = Rect { min: vec2(r.min.x, r.max.y - if film { 170.0 } else { 130.0 }), max: r.max };
            let mask = ui.painter().add_mask(r, corner, false, Default::default());
            ui.painter().with_mask(mask, |p| {
                let ink = Color::rgb(0.04, 0.07, 0.085);
                p.gradient(foot, 0.0, ink.alpha(0.0), ink.alpha(0.74), vec2(0.0, 1.0));
            });
            for (by, icon, what) in [(-1, Icon::ChevronLeft, "Previous photo"), (1, Icon::ChevronRight, "Next photo")] {
                let x = if by < 0 { r.min.x + 34.0 } else { r.max.x - 34.0 };
                if beside[(by > 0) as usize].is_some() && tap(&mut ui, id.with(what), vec2(x, r.center().y), 40.0, icon, what, Color::rgb(0.04, 0.07, 0.085).alpha(0.42), Color::WHITE) {
                    step = by;
                }
            }
            let y = r.max.y - 36.0;
            let plate = Color::white(0.2);
            let mut x = r.max.x - 36.0;
            let grow = if self.big { (Icon::Shrink, "Exit full screen") } else { (Icon::Grow, "Full screen") };
            let items = [(Icon::Close, "Close photo"), grow, (Icon::Star, if m.starred { "Unstar" } else { "Star" }), (Icon::Pass, "Forward"), (Icon::Download, "Save")];
            for (n, (icon, what)) in items.into_iter().enumerate() {
                if tap(&mut ui, id.with(n), vec2(x, y), 38.0, icon, what, if n == 2 && m.starred { Color::white(0.42) } else { plate }, Color::WHITE) {
                    match n {
                        0 => close = true,
                        1 => self.big = !self.big,
                        2 => self.star(k, &m),
                        3 => forward = Some(vec2(x, y)),
                        _ => self.save_file(shell, &m),
                    }
                    ui.ctx.request_repaint();
                }
                x -= 46.0;
            }
            if film {
                self.film_line(&mut ui, Rect { min: vec2(r.min.x + 20.0, y - 66.0), max: vec2(r.max.x - 22.0, y - 32.0) });
            }
            let room = x - r.min.x - 10.0;
            let a = fit(&mut ui, &title, &TextStyle::new(17.0).weight(Weight::Semibold), room);
            let b = fit(&mut ui, &name, &TextStyle::new(12.5), room);
            let mut p = ui.painter();
            p.text(vec2(r.min.x + 24.0, y - 21.0), &a, Color::WHITE.fade(came));
            p.text(vec2(r.min.x + 24.0, y + 3.0), &b, Color::white(0.9));
        }
        if let Some(n) = ctx.access_node(id, Role::Image, r, layer) {
            n.label(title);
        }
        ctx.ghost = old;
        if step != 0 {
            self.photo_step(ctx, step);
        }
        if let Some(at) = forward {
            self.unphoto();
            self.pick_open(Rect::from_center_size(at, Vec2::splat(38.0)), vec![m]);
            ctx.request_repaint();
        }
        if close {
            self.unphoto();
            ctx.request_repaint();
        }
    }
}
