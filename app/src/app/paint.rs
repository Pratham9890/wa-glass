//! Changing a photo before it is sent: cut, turn, draw and write on it. All
//! of it is kept beside the photo, so it can be changed again.

use std::path::{Path, PathBuf};

use glass_kit::image::{self, DynamicImage, RgbImage, RgbaImage};
use glass_kit::prelude::*;
use glass_kit::rust_glass::{self, App, FrameInfo, text::TextLayout};

use super::people::{INK, MILK};
use super::tap;

/// What to draw and write with.
pub const PAINTS: [(Color, &str); 7] = [
    (Color::hex(0xffffff), "White"),
    (Color::hex(0x16181d), "Black"),
    (Color::hex(0xff5b4d), "Red"),
    (Color::hex(0xffc53d), "Yellow"),
    (Color::hex(0x35d08a), "Green"),
    (Color::hex(0x3d9dff), "Blue"),
    (Color::hex(0xb58cff), "Violet"),
];
/// Three sizes, as a part of the longer side of the photo.
const WIDE: [f32; 3] = [0.005, 0.011, 0.024];
const LETTER: [f32; 3] = [0.040, 0.066, 0.11];
const SIZES: [&str; 3] = ["Small", "Medium", "Large"];
/// The longer side of what is made. Phones show no more.
const LARGEST: u32 = 2560;
pub const WHOLE: Rect = Rect { min: vec2(0.0, 0.0), max: vec2(1.0, 1.0) };
/// The smallest part that can be cut out.
const LEAST: f32 = 0.08;
/// Letters are laid out once at this size and scaled.
const BASE: f32 = 40.0;

#[derive(Clone, PartialEq, Debug)]
pub enum Mark {
    Line { points: Vec<Vec2>, paint: usize, size: usize },
    Words { at: Vec2, text: String, paint: usize, size: usize },
}

/// Places go from 0 to 1 over the whole turned photo.
#[derive(Clone, PartialEq, Debug)]
pub struct Edits {
    /// Quarter turns with the clock.
    pub turn: u8,
    pub crop: Rect,
    pub marks: Vec<Mark>,
}

impl Default for Edits {
    fn default() -> Self {
        Self { turn: 0, crop: WHOLE, marks: Vec::new() }
    }
}

fn turned(p: Vec2) -> Vec2 {
    vec2(1.0 - p.y, p.x)
}

impl Edits {
    fn quarter(&mut self) {
        self.turn = (self.turn + 1) % 4;
        let (a, b) = (turned(self.crop.min), turned(self.crop.max));
        self.crop = Rect { min: vec2(a.x.min(b.x), a.y.min(b.y)), max: vec2(a.x.max(b.x), a.y.max(b.y)) };
        for m in &mut self.marks {
            match m {
                Mark::Line { points, .. } => points.iter_mut().for_each(|p| *p = turned(*p)),
                Mark::Words { at, .. } => *at = turned(*at),
            }
        }
    }
    /// Words without a letter say nothing.
    fn tidy(&mut self) {
        self.marks.retain(|m| !matches!(m, Mark::Words { text, .. } if text.trim().is_empty()));
    }
}

fn turn(i: &RgbaImage, quarters: u8) -> RgbaImage {
    match quarters % 4 {
        0 => i.clone(),
        1 => image::imageops::rotate90(i),
        2 => image::imageops::rotate180(i),
        _ => image::imageops::rotate270(i),
    }
}

/// Where the photo is drawn: this part of it is seen in `r`.
#[derive(Clone, Copy)]
struct Place {
    r: Rect,
    part: Rect,
}

impl Place {
    /// The whole photo, also what lies outside of `r`.
    fn whole(&self) -> Vec2 {
        vec2(self.r.width() / self.part.width(), self.r.height() / self.part.height())
    }
    fn on(&self, p: Vec2) -> Vec2 {
        let (w, d) = (self.whole(), p - self.part.min);
        self.r.min + vec2(d.x * w.x, d.y * w.y)
    }
    fn back(&self, p: Vec2) -> Vec2 {
        let (w, d) = (self.whole(), p - self.r.min);
        self.part.min + vec2(d.x / w.x, d.y / w.y)
    }
    fn long(&self) -> f32 {
        self.whole().x.max(self.whole().y)
    }
}

/// The plate below words, and by how much its letters are scaled.
fn plate(ctx: &mut Context, at: &Place, mark: &Mark) -> Option<(Rect, std::rc::Rc<TextLayout>, f32)> {
    let Mark::Words { at: c, text, size, .. } = mark else { return None };
    let scale = LETTER[*size] * at.long() / BASE;
    let text = if text.is_empty() { "Write" } else { text };
    // Three quarters of the photo are wide enough.
    let l = ctx.text.layout(text, &TextStyle::new(BASE).weight(Weight::Semibold).align(TextAlign::Center).wrap((at.whole().x * 0.76 / scale).max(60.0)));
    let around = vec2(LETTER[*size] * 0.26, LETTER[*size] * 0.2) * (2.0 * at.long());
    Some((Rect::from_center_size(at.on(*c), l.size * scale + around), l, scale))
}

fn draw(ctx: &mut Context, layer: usize, clip: Rect, seen: f32, at: &Place, marks: &[Mark]) {
    for m in marks {
        match m {
            Mark::Line { points, paint, size } => {
                let mut p = ctx.painter(layer, clip);
                p.opacity = seen;
                let wide = WIDE[*size] * at.long();
                let color = PAINTS[*paint].0;
                if let [one] = points[..] {
                    let c = at.on(one);
                    p.fill(Rect::from_center_size(c, Vec2::splat(wide)), Corner::Capsule, color);
                }
                for w in points.windows(2) {
                    p.line(at.on(w[0]), at.on(w[1]), wide, color);
                }
            }
            Mark::Words { paint, text, .. } => {
                let Some((r, l, scale)) = plate(ctx, at, m) else { continue };
                let mut p = ctx.painter(layer, clip);
                p.opacity = seen;
                p.fill(r, (r.height() * 0.5).min(LETTER[1] * at.long() * 0.42), PAINTS[*paint].0);
                let ink = if *paint == 1 { Color::WHITE } else { INK };
                p.text_centered(r, &l, ink.alpha(if text.is_empty() { 0.45 } else { 1.0 }), scale);
            }
        }
    }
}

/// What is left of the photo, with its marks.
struct Sheet {
    image: Option<RgbaImage>,
    id: Option<ImageId>,
    edits: Edits,
}

impl App for Sheet {
    fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
        if let Some(i) = self.image.take() {
            let (w, h) = i.dimensions();
            self.id = Some(ctx.add_image(w, h, i.into_raw()));
        }
        let layer = ctx.layer(Id::new("photo"), Order::Background);
        let r = ctx.screen;
        let part = self.edits.crop;
        if let Some(i) = self.id {
            ctx.painter(layer, r).image(r, 0.0, i, WHOLE, Color::WHITE);
        }
        draw(ctx, layer, r, 1.0, &Place { r, part }, &self.edits.marks);
    }
}

/// The photo with everything that was done to it.
pub fn make(photo: DynamicImage, e: &Edits) -> Option<RgbaImage> {
    // Large enough for the part that is left.
    let whole = turn(&photo.to_rgba8(), e.turn);
    let (w, h) = (whole.width() as f32, whole.height() as f32);
    let (cw, ch) = (w * e.crop.width(), h * e.crop.height());
    let scale = (LARGEST as f32 / cw.max(ch)).min(1.0);
    let whole = DynamicImage::ImageRgba8(whole);
    let small = |i: DynamicImage, w: f32, h: f32| if scale < 1.0 { i.resize_exact(w as u32, h as u32, image::imageops::FilterType::Triangle) } else { i };
    let cut = whole.crop_imm((e.crop.min.x * w).round() as u32, (e.crop.min.y * h).round() as u32, (cw.round() as u32).max(1), (ch.round() as u32).max(1));
    let (ow, oh) = ((cw * scale).round().max(1.0), (ch * scale).round().max(1.0));
    let cut = small(cut, ow, oh).to_rgba8();
    if e.marks.is_empty() {
        return Some(cut);
    }
    // Drawn by the same code as in the window, so both look the same.
    let (ow, oh) = cut.dimensions();
    let mut host = rust_glass::headless::Headless::new(ow, oh, 1.0).ok()?;
    let mut sheet = Sheet { image: Some(cut), id: None, edits: e.clone() };
    host.step(&mut sheet, 0.016, &[]);
    host.step(&mut sheet, 0.016, &[]);
    RgbaImage::from_raw(ow, oh, host.pixels())
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Cut,
    Draw,
    Write,
}

pub struct Editor {
    pub path: PathBuf,
    pub now: Edits,
    was: Edits,
    /// What the photo was before each step.
    steps: Vec<Edits>,
    /// Shown small and turned, as it is now.
    base: RgbaImage,
    image: Option<ImageId>,
    tool: Tool,
    paint: usize,
    size: usize,
    /// 1 while the whole photo is seen, to cut it.
    wide: Spring,
    /// Which sides of the frame are being pulled, all four move it.
    grip: Option<[bool; 4]>,
    /// The words that are being written.
    words: Option<usize>,
    focus: bool,
    /// It is being made.
    pub busy: bool,
}

/// What was clicked.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Done {
    No,
    Save,
    Leave,
}

impl Editor {
    pub fn new(path: PathBuf, base: RgbaImage, edits: Edits) -> Self {
        Self {
            path,
            was: edits.clone(),
            now: edits,
            steps: Vec::new(),
            base,
            image: None,
            tool: Tool::Draw,
            paint: 2,
            size: 1,
            wide: Spring::new(0.0),
            grip: None,
            words: None,
            focus: false,
            busy: false,
        }
    }
    pub fn end(&mut self) -> Option<ImageId> {
        self.image.take()
    }
    fn step(&mut self) {
        if self.steps.last() != Some(&self.now) {
            self.steps.push(self.now.clone());
        }
    }
    fn let_go(&mut self) {
        self.words = None;
        self.now.tidy();
    }

    /// Takes the whole sheet.
    pub fn show(&mut self, ui: &mut Ui, trash: &mut Vec<ImageId>) -> Done {
        let mut done = Done::No;
        let area = ui.max_rect;
        let title = ui.layout_text("Edit photo", &TextStyle::new(17.0).weight(Weight::Semibold));
        ui.painter().text(vec2(area.min.x + 4.0, area.min.y + 4.0), &title, Color::WHITE);
        if tap(ui, Id::new("paint close"), vec2(area.max.x - 14.0, area.min.y + 14.0), 36.0, Icon::Close, "Discard changes", Color::TRANSPARENT, Color::WHITE) {
            done = Done::Leave;
        }
        let image = *self.image.get_or_insert_with(|| {
            let i = turn(&self.base, self.now.turn);
            ui.ctx.add_image(i.width(), i.height(), i.into_raw())
        });
        let (bw, bh) = if self.now.turn % 2 == 0 { self.base.dimensions() } else { (self.base.height(), self.base.width()) };

        // The tools.
        let y = area.max.y - 23.0;
        let mut x = area.min.x + 23.0;
        for (tool, icon, name) in [(Tool::Cut, Icon::Crop, "Crop"), (Tool::Draw, Icon::Pencil, "Draw"), (Tool::Write, Icon::Letters, "Add text")] {
            let on = self.tool == tool;
            if tap(ui, Id::new(name), vec2(x, y), 42.0, icon, name, Color::white(if on { 0.24 } else { 0.08 }), Color::WHITE) && !on {
                self.let_go();
                self.tool = tool;
            }
            x += 48.0;
        }
        if tap(ui, Id::new("paint turn"), vec2(x, y), 42.0, Icon::Turn, "Rotate", Color::white(0.08), Color::WHITE) {
            self.let_go();
            self.step();
            self.now.quarter();
            trash.extend(self.image.take());
        }
        x += 48.0;
        if !self.steps.is_empty() && tap(ui, Id::new("paint undo"), vec2(x, y), 42.0, Icon::Undo, "Undo", Color::TRANSPARENT, Color::WHITE) {
            self.words = None;
            if let Some(e) = self.steps.pop() {
                if e.turn != self.now.turn {
                    trash.extend(self.image.take());
                }
                self.now = e;
            }
        }
        if tap(ui, Id::new("paint done"), vec2(area.max.x - 23.0, y), 44.0, Icon::Check, "Done", MILK, INK) && !self.busy {
            self.let_go();
            done = if self.now == self.was { Done::Leave } else { Done::Save };
        }

        // Colors and sizes, or how to cut.
        let row = Rect { min: vec2(area.min.x, y - 72.0), max: vec2(area.max.x, y - 32.0) };
        self.choices(ui, row);
        let writes = ui.ctx.animate_bool(Id::new("paint words"), self.words.is_some(), Tuning::SMOOTH).max(0.0);
        let view = Rect { min: area.min + vec2(0.0, 44.0), max: vec2(area.max.x, row.min.y - 12.0 - 50.0 * writes) };
        if let Some(Mark::Words { text, .. }) = self.words.and_then(|n| self.now.marks.get_mut(n)) {
            let field = Rect { min: vec2(area.min.x, row.min.y - 50.0), max: vec2(area.max.x, row.min.y - 8.0) };
            ui.painter().fill(field, 21.0, Color::white(0.13));
            let inner = Rect { min: field.min + vec2(16.0, 3.0), max: field.max - vec2(14.0, 3.0) };
            let (held, enter) = (ui.ctx.focused(), ui.ctx.input.key(Key::Enter));
            let e = ui.in_rect("paint text", inner, |ui| ui.add(TextEdit::new(text).hint("Write on the photo").bare().width(inner.width())));
            if std::mem::take(&mut self.focus) {
                ui.ctx.set_focus(Some(e.id));
                ui.ctx.request_repaint();
            }
            if enter && held == Some(e.id) {
                self.let_go();
            }
        }

        // The photo: all of it to cut, what is left of it otherwise.
        let dt = ui.ctx.dt;
        if self.wide.step((self.tool == Tool::Cut) as u8 as f32, ui.ctx.tuning(Tuning::new(0.34, 1.0)), dt) {
            ui.ctx.request_repaint();
        }
        let (t, c) = (self.wide.value.clamp(0.0, 1.0), self.now.crop);
        // Around the frame there is room for its corners.
        let part = Rect { min: c.min * (1.0 - t), max: c.max + (vec2(1.0, 1.0) - c.max) * t };
        let shape = part.width() * bw as f32 / (part.height() * bh as f32);
        let free = view.shrink(8.0 * t);
        let w = free.width().min(free.height() * shape);
        let at = Place { r: Rect::from_center_size(free.center(), vec2(w, w / shape)), part };
        ui.painter().image(at.r, 14.0 * (1.0 - t), image, part, Color::WHITE);
        let (layer, seen) = (ui.layer, ui.opacity);
        let clip = ui.clip.intersect(at.r);
        draw(ui.ctx, layer, clip, seen, &at, &self.now.marks);
        let id = Id::new("paint photo");
        if let Some(n) = ui.access(id, Role::Label, at.r) {
            n.label("The photo");
        }
        if self.busy {
            return done;
        }
        match self.tool {
            Tool::Cut => self.cut(ui, id, &at, t),
            Tool::Draw => {
                let r = ui.interact(id.with("draw"), at.r, Sense::Drag);
                if r.hovered || r.held {
                    ui.ctx.cursor = Cursor::Pointer;
                }
                if let Some(p) = r.pointer.filter(|_| r.pressed || r.held) {
                    let p = at.back(vec2(p.x.clamp(at.r.min.x, at.r.max.x), p.y.clamp(at.r.min.y, at.r.max.y)));
                    if r.pressed {
                        self.step();
                        self.now.marks.push(Mark::Line { points: vec![p], paint: self.paint, size: self.size });
                    } else if let Some(Mark::Line { points, .. }) = self.now.marks.last_mut()
                        && points.last().is_some_and(|l| (at.on(*l) - at.on(p)).length() > 1.5)
                    {
                        points.push(p);
                    }
                    ui.ctx.request_repaint();
                }
            }
            Tool::Write => self.write(ui, id, &at),
        }
        done
    }

    fn choices(&mut self, ui: &mut Ui, row: Rect) {
        let y = row.center().y;
        if self.tool == Tool::Cut {
            let mut x = row.min.x;
            for (name, square) in [("Original", false), ("Square", true)] {
                let l = ui.layout_text(name, &TextStyle::new(13.0).weight(Weight::Medium));
                let r = Rect::from_min_size(vec2(x, y - 16.0), vec2(l.size.x + 28.0, 32.0));
                x = r.max.x + 8.0;
                let id = Id::new(("cut", name));
                let p = ui.interact(id, r, Sense::Click);
                ui.ctx.focusable(id);
                if let Some(n) = ui.access(id, Role::Button, r) {
                    n.label(name);
                }
                if p.hovered {
                    ui.ctx.cursor = Cursor::Pointer;
                }
                ui.painter().fill(r, Corner::Capsule, Color::white(if p.hovered { 0.22 } else { 0.12 }));
                ui.painter().text_centered(r, &l, Color::WHITE, 1.0);
                if p.clicked {
                    self.step();
                    self.now.crop = if square { self.square() } else { WHOLE };
                }
            }
            return;
        }
        let of = |e: &Self| match e.words.and_then(|n| e.now.marks.get(n)) {
            Some(Mark::Words { paint, size, .. }) => (*paint, *size),
            _ => (e.paint, e.size),
        };
        let (mut paint, mut size) = of(self);
        let mut x = row.min.x + 16.0;
        for (n, (color, name)) in PAINTS.iter().enumerate() {
            let id = Id::new(("paint", *name));
            let r = Rect::from_center_size(vec2(x, y), Vec2::splat(30.0));
            let p = ui.interact(id, r, Sense::Click);
            ui.ctx.focusable(id);
            if let Some(a) = ui.access(id, Role::Button, r) {
                a.label(*name);
            }
            if p.hovered {
                ui.ctx.cursor = Cursor::Pointer;
            }
            if p.clicked {
                paint = n;
            }
            let on = ui.ctx.animate_bool(id.with("on"), n == paint, Tuning::SNAP);
            let mut a = ui.painter();
            a.fill(Rect::from_center_size(vec2(x, y), Vec2::splat(22.0 - 3.0 * on)), Corner::Capsule, *color);
            // Black would be lost on the dark sheet.
            a.stroke(Rect::from_center_size(vec2(x, y), Vec2::splat(23.0 + 3.0 * on)), Corner::Capsule, 1.5 + 0.7 * on, Color::white(0.22 + 0.7 * on));
            x += 34.0;
        }
        x += 14.0;
        for (n, name) in SIZES.iter().enumerate() {
            let id = Id::new(("paint size", n));
            let r = Rect::from_center_size(vec2(x, y), Vec2::splat(32.0));
            let p = ui.interact(id, r, Sense::Click);
            ui.ctx.focusable(id);
            if let Some(a) = ui.access(id, Role::Button, r) {
                a.label(*name);
            }
            if p.hovered {
                ui.ctx.cursor = Cursor::Pointer;
            }
            if p.clicked {
                size = n;
            }
            let on = ui.ctx.animate_bool(id.with("on"), n == size, Tuning::SNAP);
            let mut a = ui.painter();
            a.fill(r, Corner::Capsule, Color::white(0.24 * on.max(if p.hovered { 0.4 } else { 0.0 })));
            a.fill(Rect::from_center_size(vec2(x, y), Vec2::splat(5.0 + 5.0 * n as f32)), Corner::Capsule, Color::WHITE);
            x += 36.0;
        }
        if (paint, size) != of(self) {
            (self.paint, self.size) = (paint, size);
            if let Some(Mark::Words { paint: a, size: b, .. }) = self.words.and_then(|n| self.now.marks.get_mut(n)) {
                (*a, *b) = (paint, size);
            }
        }
    }

    /// The largest square in the middle of what is left.
    fn square(&self) -> Rect {
        let (w, h) = if self.now.turn % 2 == 0 { self.base.dimensions() } else { (self.base.height(), self.base.width()) };
        let c = self.now.crop;
        let side = (c.width() * w as f32).min(c.height() * h as f32);
        Rect::from_center_size(c.center(), vec2(side / w as f32, side / h as f32))
    }

    fn cut(&mut self, ui: &mut Ui, id: Id, at: &Place, t: f32) {
        let f = Rect { min: at.on(self.now.crop.min), max: at.on(self.now.crop.max) };
        let mut p = ui.painter();
        let shade = INK.alpha(0.62 * t);
        for r in [
            Rect { min: at.r.min, max: vec2(at.r.max.x, f.min.y) },
            Rect { min: vec2(at.r.min.x, f.max.y), max: at.r.max },
            Rect { min: vec2(at.r.min.x, f.min.y), max: vec2(f.min.x, f.max.y) },
            Rect { min: vec2(f.max.x, f.min.y), max: vec2(at.r.max.x, f.max.y) },
        ] {
            if r.is_positive() {
                p.fill(r, 0.0, shade);
            }
        }
        p.stroke(f, 0.0, 1.5, Color::white(0.9 * t));
        for (x, sx) in [(f.min.x, 1.0), (f.max.x, -1.0)] {
            for (y, sy) in [(f.min.y, 1.0), (f.max.y, -1.0)] {
                let c = vec2(x, y);
                p.line(c, c + vec2(16.0 * sx, 0.0), 4.0, Color::white(t));
                p.line(c, c + vec2(0.0, 16.0 * sy), 4.0, Color::white(t));
            }
        }
        if t < 0.9 {
            return;
        }
        let r = ui.interact(id.with("cut"), at.r.expand(10.0), Sense::Drag);
        let near = |q: Vec2| {
            let close = |a: f32, b: f32| (a - b).abs() < 18.0;
            let side = [close(q.x, f.min.x), close(q.y, f.min.y), close(q.x, f.max.x) && !close(q.x, f.min.x), close(q.y, f.max.y) && !close(q.y, f.min.y)];
            let inside = f.expand(18.0).contains(q);
            if !inside {
                None
            } else if side == [false; 4] {
                Some([true; 4])
            } else {
                Some(side)
            }
        };
        if let Some(g) = r.pointer.filter(|_| r.hovered || r.held).and_then(|q| self.grip.or_else(|| near(q))) {
            ui.ctx.cursor = match g {
                [true, true, true, true] => Cursor::Grab,
                [true, _, _, true] | [_, true, true, _] => Cursor::ResizeUp,
                [true, true, _, _] | [_, _, true, true] => Cursor::ResizeDown,
                [true, ..] | [_, _, true, _] => Cursor::ResizeHorizontal,
                _ => Cursor::ResizeVertical,
            };
        }
        if r.pressed {
            self.grip = r.pointer.and_then(near);
            if self.grip.is_some() {
                self.step();
            }
        }
        if !r.held {
            self.grip = None;
        }
        let Some(g) = self.grip.filter(|_| r.delta != Vec2::ZERO) else { return };
        let w = at.whole();
        let d = vec2(r.delta.x / w.x, r.delta.y / w.y);
        let c = &mut self.now.crop;
        if g == [true; 4] {
            let d = vec2(d.x.clamp(-c.min.x, 1.0 - c.max.x), d.y.clamp(-c.min.y, 1.0 - c.max.y));
            *c = c.translate(d);
        } else {
            if g[0] {
                c.min.x = (c.min.x + d.x).clamp(0.0, c.max.x - LEAST);
            }
            if g[1] {
                c.min.y = (c.min.y + d.y).clamp(0.0, c.max.y - LEAST);
            }
            if g[2] {
                c.max.x = (c.max.x + d.x).clamp(c.min.x + LEAST, 1.0);
            }
            if g[3] {
                c.max.y = (c.max.y + d.y).clamp(c.min.y + LEAST, 1.0);
            }
        }
        ui.ctx.request_repaint();
    }

    fn write(&mut self, ui: &mut Ui, id: Id, at: &Place) {
        let r = ui.interact(id.with("write"), at.r, Sense::Drag);
        let over = |e: &Self, ctx: &mut Context, q: Vec2| (0..e.now.marks.len()).rev().find(|n| plate(ctx, at, &e.now.marks[*n]).is_some_and(|p| p.0.expand(4.0).contains(q)));
        let under = r.pointer.and_then(|q| over(self, ui.ctx, q));
        if r.hovered {
            ui.ctx.cursor = if under.is_some() { Cursor::Grab } else { Cursor::Text };
        }
        if let Some(n) = self.words
            && let Some((b, ..)) = self.now.marks.get(n).and_then(|m| plate(ui.ctx, at, m))
        {
            ui.painter().stroke(b.expand(4.0), 12.0, 1.5, Color::white(0.7));
        }
        if let Some(q) = r.pointer.filter(|_| r.pressed) {
            // Empty ones go, which changes the numbers of the others.
            let was = under.and_then(|n| self.now.marks.get(n).cloned());
            self.let_go();
            self.step();
            self.words = Some(match was.and_then(|m| self.now.marks.iter().position(|o| *o == m)) {
                Some(n) => n,
                None => {
                    self.now.marks.push(Mark::Words { at: at.back(q), text: String::new(), paint: self.paint, size: self.size });
                    self.now.marks.len() - 1
                }
            });
            self.focus = true;
            ui.ctx.request_repaint();
        } else if r.held && r.delta != Vec2::ZERO && let Some(Mark::Words { at: c, .. }) = self.words.and_then(|n| self.now.marks.get_mut(n)) {
            let w = at.whole();
            *c = vec2((c.x + r.delta.x / w.x).clamp(0.0, 1.0), (c.y + r.delta.y / w.y).clamp(0.0, 1.0));
            ui.ctx.request_repaint();
        }
    }
}

/// Writes it as a JPEG, on white where nothing is.
pub fn save(i: &RgbaImage, to: &Path) -> bool {
    let mut out = RgbImage::new(i.width(), i.height());
    for (o, p) in out.pixels_mut().zip(i.pixels()) {
        let a = p[3] as u32;
        for c in 0..3 {
            o[c] = ((p[c] as u32 * a + 255 * (255 - a)) / 255) as u8;
        }
    }
    let Ok(f) = std::fs::File::create(to) else { return false };
    image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(f), 92).encode_image(&out).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo() -> DynamicImage {
        // Red at the left, blue at the right.
        DynamicImage::ImageRgba8(RgbaImage::from_fn(400, 200, |x, _| image::Rgba(if x < 200 { [200, 0, 0, 255] } else { [0, 0, 200, 255] })))
    }

    #[test]
    fn cut_and_turned() {
        let mut e = Edits { crop: Rect { min: vec2(0.0, 0.0), max: vec2(0.5, 1.0) }, ..Default::default() };
        let p = make(photo(), &e).unwrap();
        assert_eq!(p.dimensions(), (200, 200));
        assert!(p.pixels().all(|p| p[0] == 200));
        // The left half is the upper one after a quarter turn.
        e.quarter();
        assert_eq!((e.crop.min, e.crop.max), (vec2(0.0, 0.0), vec2(1.0, 0.5)));
        let p = make(photo(), &e).unwrap();
        assert_eq!(p.dimensions(), (200, 200));
        assert!(p.pixels().all(|p| p[0] == 200));
        (0..3).for_each(|_| e.quarter());
        assert_eq!(e.turn, 0);
        assert!((e.crop.max.x - 0.5).abs() < 1e-5);
    }

    #[test]
    fn a_line_stays_where_it_was_drawn() {
        let line = Mark::Line { points: vec![vec2(0.75, 0.1), vec2(0.75, 0.9)], paint: 4, size: 2 };
        let e = Edits { crop: Rect { min: vec2(0.5, 0.0), max: vec2(1.0, 1.0) }, marks: vec![line], ..Default::default() };
        let p = make(photo(), &e).unwrap();
        assert_eq!(p.dimensions(), (200, 200));
        let (on, off) = (p.get_pixel(100, 100), p.get_pixel(60, 100));
        assert!(on[1] > 180 && on[2] < 180, "{on:?}");
        assert!(off[2] > 180 && off[1] < 30, "{off:?}");
        // As wide as it was on the whole photo.
        let wide = (0..200).filter(|x| p.get_pixel(*x, 100)[1] > 100).count();
        assert!((8..=11).contains(&wide), "{wide}");
    }

    #[test]
    fn empty_words_are_not_kept() {
        let mut e = Edits::default();
        e.marks.push(Mark::Words { at: vec2(0.5, 0.5), text: "  ".into(), paint: 0, size: 1 });
        e.tidy();
        assert_eq!(e, Edits::default());
    }
}
