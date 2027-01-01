//! A sheet with a title and things below each other: fields, switches, people
//! and buttons. It is as high as what is on it, and scrolls beyond that.

use glass_kit::prelude::*;

use super::panel::Panel;
use super::people::{INK, MILK};
use super::{hold, tap};

/// Where it stands.
#[derive(Clone, Copy)]
pub enum At {
    /// Low at the right, where contacts and lists are, too.
    Right,
    /// Low at the left, above the bar with the pages.
    Left,
    Middle,
    /// With its lower end here, as far as there is room.
    Above(Vec2),
    /// Exactly here, with a drop in its corner.
    Pool(Rect),
}

#[derive(Default)]
pub struct Form {
    pub panel: Panel,
    /// How high its content was in the last frame.
    tall: f32,
    /// It leads back to another page: with an arrow instead of a cross.
    pub back: bool,
    /// Another page takes the place of this one: how much of it is there, and
    /// how far beside its place it is. Both 0 at rest.
    pub away: f32,
    pub shift: f32,
    /// Buttons that stay below the list, and which one was clicked.
    pub feet: &'static [(Icon, &'static str)],
    pub foot: Option<usize>,
}

const BODY: &str = "form";

impl Form {
    pub fn open(&mut self, home: Rect) {
        self.panel.open(home);
    }

    /// Draws it. `f` lays its content out from top to bottom. Returns whether
    /// the arrow back was clicked.
    #[allow(clippy::too_many_arguments)]
    pub fn show(&mut self, ctx: &mut Context, shell: &mut Shell, name: &str, title: &str, width: f32, at: At, stays: bool, f: impl FnOnce(&mut Ui, &mut Shell)) -> bool {
        if !self.panel.there() {
            return false;
        }
        let room = shell.room(ctx).shrink(16.0);
        let head = if title.is_empty() { 0.0 } else { 46.0 };
        let low = matches!(at, At::Right | At::Left) as u8 as f32 * 74.0;
        let w = width.min(room.width());
        let h = (44.0 + head + self.tall.max(60.0)).min(room.height() - low);
        let size = vec2(w, h);
        let min = match at {
            At::Right => vec2(room.max.x - w, room.max.y - low - h),
            At::Left => vec2(room.min.x, room.max.y - low - h),
            At::Middle => room.center() - size * 0.5,
            At::Above(p) => vec2(p.x - w * 0.5, p.y - h),
            At::Pool(r) => r.min,
        };
        let min = vec2(min.x.clamp(room.min.x, room.max.x - w), min.y.clamp(room.min.y, room.max.y - h));
        let target = if let At::Pool(r) = at { r } else { Rect::from_min_size(min, size) };
        let beside = if self.panel.head.is_some() { 78.0 } else { 0.0 };
        let Form { panel, tall, back, away, shift, feet, foot } = self;
        *foot = None;
        let (seen, shift) = (1.0 - *away, *shift);
        let (mut close, mut went) = (false, false);
        panel.show(ctx, shell, name, target, stays, |ui, shell| {
            let area = ui.max_rect;
            if !title.is_empty() {
                let from = beside + if *back { 36.0 } else { 0.0 };
                let all = ui.opacity;
                ui.opacity *= seen;
                let l = fit(ui, title, &TextStyle::new(20.0).weight(Weight::Semibold), area.width() - 44.0 - from);
                if let Some(n) = ui.access(Id::new((name, "title")), Role::Label, Rect::from_min_size(area.min + vec2(from, 0.0), l.size)) {
                    n.label(title);
                }
                ui.painter().text(area.min + vec2(from + shift, 1.0), &l, Color::WHITE);
                if *back {
                    went = tap(ui, Id::new((name, "back")), vec2(area.min.x + beside + 12.0, area.min.y + 14.0), 32.0, Icon::ChevronLeft, "Back", Color::TRANSPARENT, Color::white(0.85));
                }
                ui.opacity = all;
                close = tap(ui, Id::new((name, "close")), vec2(area.max.x - 14.0, area.min.y + 14.0), 32.0, Icon::Close, "Close", Color::TRANSPARENT, Color::white(0.85));
                ui.space(head);
            }
            let area_of = area;
            let low = if feet.is_empty() { 0.0 } else { 50.0 };
            let body = (area.max.y - area.min.y - head - low).max(10.0);
            let mut x = area.min.x;
            for (n, (icon, name)) in feet.iter().enumerate() {
                let r = Rect::from_min_size(vec2(x, area.max.y - 40.0), vec2(pill_width(ui, name), 40.0));
                x = r.max.x + 8.0;
                let all = ui.opacity;
                ui.opacity *= seen;
                let (plate, ink) = if n == 0 { (MILK, INK) } else { (Color::white(0.14), Color::WHITE) };
                if pill(ui, Id::new(("foot", *name)), r, *icon, name, plate, ink) {
                    *foot = Some(n);
                }
                ui.opacity = all;
            }
            // Rings around fields and rows need a little room at the sides.
            ui.spacing = 0.0;
            let fits = *tall <= body + 1.0;
            let area = ScrollArea::new().id(BODY).height(body);
            let area = if fits { area } else { area.fade(12.0, 14.0).bar_inset(-9.0) };
            *tall = area.show(ui, |ui| {
                ui.spacing = 8.0;
                ui.max_rect = ui.max_rect.translate(vec2(shift, 0.0));
                ui.cursor.x += shift;
                ui.opacity *= seen;
                f(ui, shell);
                ui.used().height()
            });
            // It melts away, and the next one sets out of the same water.
            let below = Rect { min: area_of.min + vec2(-9.0, head - 4.0), max: area_of.max + vec2(9.0, 9.0) };
            ui.painter().blur(below, 12.0, 7.0 * *away);
        });
        if went {
            ctx.request_repaint();
        }
        if close {
            self.panel.close();
            ctx.request_repaint();
        }
        went
    }
}

/// A large round picture in the middle. Returns whether it was clicked.
pub fn portrait(ui: &mut Ui, id: Id, color: Color, letter: &str, image: Option<ImageId>, says: &str) -> bool {
    let w = ui.available_width();
    let r = ui.allocate(vec2(w, 100.0));
    let f = Rect::from_center_size(vec2(r.center().x, r.min.y + 48.0), Vec2::splat(92.0));
    let l = ui.layout_text(letter, &TextStyle::new(36.0).weight(Weight::Semibold));
    let over = if says.is_empty() {
        0.0
    } else {
        let p = ui.interact(id, f, Sense::Click);
        ui.ctx.focusable(id);
        if let Some(n) = ui.access(id, Role::Button, f) {
            n.label(says);
        }
        if p.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        let over = ui.ctx.animate_bool(id.with("over"), p.hovered || ui.ctx.shows_focus(id), Tuning::SNAP);
        if p.clicked {
            ui.ctx.set(id.with("hit"), true);
        }
        over
    };
    let mut q = ui.painter();
    q.fill(f, Corner::Capsule, color);
    match image {
        Some(i) => q.image(f, 46.0, i, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE),
        None => q.text_centered(f, &l, INK, 1.0),
    }
    if !says.is_empty() {
        q.fill(f, Corner::Capsule, Color::black(0.45 * over));
        q.icon(f.center(), 24.0, Icon::Camera, Color::white(over));
        let c = Rect::from_center_size(f.max - Vec2::splat(13.0), Vec2::splat(28.0));
        q.fill(c, Corner::Capsule, MILK.fade(1.0 - over));
        q.icon(c.center(), 16.0, Icon::Camera, INK.alpha(1.0 - over));
    }
    ui.ctx.get::<bool>(id.with("hit")) && {
        ui.ctx.set(id.with("hit"), false);
        true
    }
}

/// Words in the middle: a name below a portrait.
pub fn title(ui: &mut Ui, text: &str) {
    let w = ui.available_width();
    let l = ui.layout_text(text, &TextStyle::new(20.0).weight(Weight::Semibold).wrap(w).align(TextAlign::Center));
    let r = ui.allocate(vec2(w, l.size.y));
    ui.painter().text(vec2(r.center().x - l.size.x * 0.5, r.min.y), &l, Color::WHITE);
    if let Some(n) = ui.access(Id::new(("form title", text)), Role::Label, r) {
        n.label(text);
    }
}

pub fn middle(ui: &mut Ui, text: &str) {
    let w = ui.available_width();
    let l = ui.layout_text(text, &TextStyle::new(13.0).wrap(w).align(TextAlign::Center));
    let r = ui.allocate(vec2(w, l.size.y));
    ui.painter().text(vec2(r.center().x - l.size.x * 0.5, r.min.y), &l, Color::white(0.78));
}

/// How wide a [`pill`] with this name is.
pub fn pill_width(ui: &mut Ui, name: &str) -> f32 {
    ui.layout_text(name, &TextStyle::new(14.0).weight(Weight::Semibold)).size.x + 54.0
}

/// A long button with an icon and its name, on glass.
pub fn pill(ui: &mut Ui, id: Id, r: Rect, icon: Icon, name: &str, plate: Color, ink: Color) -> bool {
    let p = ui.interact(id, r, Sense::Click);
    ui.ctx.focusable(id);
    if let Some(n) = ui.access(id, Role::Button, r) {
        n.label(name);
    }
    if p.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let over = ui.ctx.animate_bool(id.with("over"), p.hovered || ui.ctx.shows_focus(id), Tuning::SNAP);
    let down = ui.ctx.animate_bool(id.with("down"), p.held, Tuning::PRESS);
    let l = ui.layout_text(name, &TextStyle::new(14.0).weight(Weight::Semibold));
    let s = r.scale_from_center(1.0 - 0.03 * down, 1.0 - 0.03 * down);
    let mut q = ui.painter();
    if plate.a > 0.0 {
        q.fill(s, Corner::Capsule, plate);
    }
    q.fill(s, Corner::Capsule, Color::white(0.12 * over));
    let from = r.center().x - (l.size.x + 24.0) * 0.5;
    q.icon(vec2(from + 8.0, r.center().y), 18.0, icon, ink);
    q.text(vec2(from + 24.0, r.center().y - l.size.y * 0.5), &l, ink);
    p.clicked
}

/// Something small beside the end of the last row that can be clicked.
pub fn beside(ui: &mut Ui, id: Id, row: Rect, n: usize, icon: Icon, name: &str) -> bool {
    tap(ui, id, vec2(row.max.x - 16.0 - 38.0 * n as f32, row.center().y), 34.0, icon, name, Color::white(0.12), Color::WHITE)
}

/// A field on a plate. `focus` gives it the keyboard, once.
pub fn line(ui: &mut Ui, key: &'static str, text: &mut String, hint: &str, focus: &mut bool) -> Response {
    field(ui, key, text, hint, 1, focus)
}

pub fn field(ui: &mut Ui, key: &'static str, text: &mut String, hint: &str, rows: usize, focus: &mut bool) -> Response {
    let w = ui.available_width();
    let tall = 42.0 + (rows - 1) as f32 * 20.0;
    let plate = ui.allocate(vec2(w, tall));
    ui.painter().fill(plate, 14.0, Color::white(0.12));
    let inner = Rect { min: plate.min + vec2(14.0, 3.0), max: plate.max - vec2(12.0, 3.0) };
    let empty = text.is_empty();
    let r = ui.in_rect(("form field", key), inner, |ui| {
        let mut e = TextEdit::new(text).bare().width(inner.width());
        if rows > 1 {
            e = e.rows(rows);
        }
        ui.add(e)
    });
    if empty {
        let l = fit(ui, hint, &TextStyle::new(ui.ctx.theme.body_size), inner.width() - 8.0);
        let y = if rows > 1 { inner.min.y + 9.0 } else { inner.center().y - l.size.y * 0.5 };
        ui.painter().text(vec2(inner.min.x + 1.0, y), &l, Color::white(0.7));
    }
    if let Some(n) = ui.access(Id::new(("form label", key)), Role::Label, plate) {
        n.label(hint);
    }
    if std::mem::take(focus) {
        ui.ctx.set_focus(Some(r.id));
        ui.ctx.request_repaint();
    }
    if r.changed {
        ui.ctx.request_repaint();
    }
    r
}

/// Words in one or more lines.
pub fn words(ui: &mut Ui, text: &str) {
    ui.styled_text(text, TextStyle::new(13.0).wrap(ui.available_width()), Color::white(0.74));
}

/// What the part below it is about.
pub fn head(ui: &mut Ui, text: &str) {
    ui.space(6.0);
    ui.styled_text(text, TextStyle::new(13.0).weight(Weight::Semibold), Color::white(0.74));
}

/// The one button this sheet is for.
pub fn main(ui: &mut Ui, text: &str, on: bool) -> bool {
    ui.space(4.0);
    button(ui, text, MILK.fade(if on { 1.0 } else { 0.35 }), INK) && on
}

/// Another one.
pub fn other(ui: &mut Ui, text: &str) -> bool {
    button(ui, text, Color::white(0.14), Color::WHITE)
}

/// One that takes something away.
pub fn bad(ui: &mut Ui, text: &str) -> bool {
    button(ui, text, Color::hex(0xff8f80).alpha(0.22), Color::hex(0xffd2cb))
}

/// The same, but it has to be held until it is full. Returns `true` once.
pub fn held(ui: &mut Ui, text: &str) -> bool {
    let w = ui.available_width();
    let r = ui.allocate(vec2(w, 40.0));
    let id = ui.make_id(("form held", text));
    let p = ui.interact(id, r, Sense::Click);
    ui.ctx.focusable(id);
    if let Some(n) = ui.access(id, Role::Button, r) {
        n.label(text);
    }
    if p.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let live = ui.enabled;
    let (t, full) = hold::fill(ui.ctx, id, live.then_some(&p));
    let lit = ui.ctx.animate_bool(id.with("over"), p.hovered, Tuning::SNAP);
    let l = fit(ui, text, &TextStyle::new(14.0).weight(Weight::Semibold), w - 20.0);
    let (focus, time) = (ui.ctx.shows_focus(id), ui.ctx.time as f32);
    let mut q = ui.painter();
    hold::paint(&mut q, r, Corner::Radius(14.0), t, lit, time);
    q.text_centered(r, &l, hold::WORDS, 1.0);
    if focus {
        q.stroke(r.expand(1.5), 15.0, 2.0, Color::WHITE);
    }
    full
}

fn button(ui: &mut Ui, text: &str, plate: Color, ink: Color) -> bool {
    let w = ui.available_width();
    let r = ui.allocate(vec2(w, 40.0));
    let id = ui.make_id(("form button", text));
    let p = ui.interact(id, r, Sense::Click);
    ui.ctx.focusable(id);
    if let Some(n) = ui.access(id, Role::Button, r) {
        n.label(text);
    }
    if p.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let over = ui.ctx.animate_bool(id.with("over"), p.hovered, Tuning::SNAP);
    let down = ui.ctx.animate_bool(id.with("down"), p.held, Tuning::PRESS);
    let l = fit(ui, text, &TextStyle::new(14.0).weight(Weight::Semibold), w - 20.0);
    let focus = ui.ctx.shows_focus(id);
    let k = 1.0 - 0.02 * down;
    let mut q = ui.painter();
    q.fill(r.scale_from_center(k, k), 14.0, plate);
    q.fill(r.scale_from_center(k, k), 14.0, Color::white(0.10 * over));
    q.text_centered(r, &l, ink, k);
    if focus {
        q.stroke(r.expand(1.5), 15.0, 2.0, Color::WHITE);
    }
    p.clicked
}

/// What stands at the right of a row.
#[derive(Clone, Copy, PartialEq)]
pub enum End<'a> {
    No,
    /// It leads further.
    Go,
    Word(&'a str),
    Check(bool),
    Switch(bool),
}

/// What stands at its left.
#[derive(Clone, Copy)]
pub enum Pic<'a> {
    No,
    Icon(Icon),
    Face(Color, &'a str, Option<ImageId>),
}

/// One line with a name and something below it. Returns the answer to a click.
pub fn row(ui: &mut Ui, id: Id, pic: Pic, name: &str, about: &str, end: End) -> Response {
    let w = ui.available_width();
    let r = ui.allocate(vec2(w, if about.is_empty() && !matches!(pic, Pic::Face(..)) { 42.0 } else { 52.0 }));
    let p = ui.interact(id, r, Sense::Click);
    ui.ctx.focusable(id);
    if let Some(n) = ui.access(id, if matches!(end, End::Switch(_)) { Role::Switch } else { Role::Button }, r) {
        n.label(name);
        if let End::Word(v) = end {
            n.value(v.to_string());
        }
        if let End::Switch(on) | End::Check(on) = end {
            n.toggled(on);
        }
    }
    if p.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let over = ui.ctx.animate_bool(id.with("over"), p.hovered || ui.ctx.shows_focus(id), Tuning::SNAP);
    ui.painter().fill(r.expand2(vec2(8.0, 0.0)), 14.0, Color::white(0.10 * over));
    let mut x = r.min.x;
    match pic {
        Pic::No => {}
        Pic::Icon(i) => {
            ui.painter().icon(vec2(x + 12.0, r.center().y), 21.0, i, Color::WHITE);
            x += 36.0;
        }
        Pic::Face(color, letter, image) => {
            let f = Rect::from_center_size(vec2(x + 19.0, r.center().y), Vec2::splat(38.0));
            let l = ui.layout_text(letter, &TextStyle::new(15.0).weight(Weight::Semibold));
            let mut q = ui.painter();
            q.fill(f, Corner::Capsule, color);
            match image {
                Some(i) => q.image(f, 19.0, i, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE),
                None => q.text_centered(f, &l, INK, 1.0),
            }
            x += 50.0;
        }
    }
    let mut right = r.max.x;
    match end {
        End::No => {}
        End::Go => {
            ui.painter().icon(vec2(right - 8.0, r.center().y), 16.0, Icon::ChevronRight, Color::white(0.6));
            right -= 24.0;
        }
        End::Word(v) => {
            let l = fit(ui, v, &TextStyle::new(13.0), w * 0.5);
            ui.painter().text(vec2(right - l.size.x, r.center().y - l.size.y * 0.5), &l, Color::white(0.74));
            right -= l.size.x + 12.0;
        }
        End::Check(on) => {
            let t = ui.ctx.animate_bool(id.with("check"), on, Tuning::new(0.26, 0.8));
            let c = Rect::from_center_size(vec2(right - 11.0, r.center().y), Vec2::splat(20.0));
            let mut q = ui.painter();
            q.stroke(c, 10.0, 1.5, Color::white(0.5));
            q.fill(c.scale_from_center(t, t), 10.0, MILK);
            q.icon(c.center(), 14.0 * t.clamp(0.0, 1.0), Icon::Check, INK);
            right -= 32.0;
        }
        End::Switch(on) => {
            let t = ui.ctx.animate_bool(id.with("switch"), on, Tuning::new(0.26, 0.85));
            let c = Rect::from_center_size(vec2(right - 20.0, r.center().y), vec2(40.0, 24.0));
            let mut q = ui.painter();
            q.fill(c, Corner::Capsule, Color::white(0.16).lerp(MILK, t.clamp(0.0, 1.0)));
            let knob = vec2(lerp(c.min.x + 12.0, c.max.x - 12.0, t), c.center().y);
            q.fill(Rect::from_center_size(knob, Vec2::splat(18.0)), Corner::Capsule, Color::WHITE.lerp(INK, t.clamp(0.0, 1.0)));
            right -= 52.0;
        }
    }
    let a = fit(ui, name, &TextStyle::new(14.5).weight(Weight::Medium), (right - x).max(20.0));
    let b = fit(ui, about, &TextStyle::new(12.5), (right - x).max(20.0));
    let y = r.center().y;
    let mut q = ui.painter();
    if about.is_empty() {
        q.text(vec2(x, y - a.size.y * 0.5), &a, Color::WHITE);
    } else {
        q.text(vec2(x, y - 18.0), &a, Color::WHITE);
        q.text(vec2(x, y + 1.0), &b, Color::white(0.74));
    }
    p
}

/// A switch with its words. Returns whether it was moved.
pub fn switch(ui: &mut Ui, on: &mut bool, name: &str, about: &str) -> bool {
    let id = ui.make_id(("form switch", name));
    let c = row(ui, id, Pic::No, name, about, End::Switch(*on)).clicked;
    if c {
        *on = !*on;
        ui.ctx.request_repaint();
    }
    c
}

/// Several things of which one is chosen, side by side. They break into
/// lines. Returns the one that was clicked.
pub fn choose(ui: &mut Ui, key: &str, names: &[&str], now: usize) -> Option<usize> {
    let mut hit = None;
    let mut flow = Flow::new(ui, 7.0);
    for (n, name) in names.iter().enumerate() {
        let l = ui.layout_text(name, &TextStyle::new(13.0).weight(Weight::Medium));
        let r = flow.place(l.size + vec2(24.0, 13.0));
        let id = Id::new(("choose", key, n));
        let p = ui.interact(id, r, Sense::Click);
        ui.ctx.focusable(id);
        if let Some(a) = ui.access(id, Role::Button, r) {
            a.label(*name);
            a.toggled(n == now);
        }
        if p.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        let on = ui.ctx.animate_bool(id.with("on"), n == now, Tuning::SNAP).clamp(0.0, 1.0);
        let over = ui.ctx.animate_bool(id.with("over"), p.hovered || ui.ctx.shows_focus(id), Tuning::SNAP);
        let mut q = ui.painter();
        q.fill(r, Corner::Capsule, Color::white(0.13 + 0.09 * over).lerp(MILK, on));
        q.text_centered(r, &l, Color::WHITE.lerp(INK, on), 1.0);
        if p.clicked {
            hit = Some(n);
        }
    }
    flow.end(ui);
    hit
}
