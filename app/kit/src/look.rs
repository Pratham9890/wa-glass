//! How the glass looks, and the small pieces every screen uses.

use std::rc::Rc;

use rust_glass::accessibility::Role;
use rust_glass::context::Cursor;
use rust_glass::prelude::*;
use rust_glass::text::TextLayout;

/// The glass as set with the sliders in the settings. The defaults are the
/// result of many rounds of trying: bend a lot, blur little.
#[derive(Clone, PartialEq)]
pub struct Tune {
    /// How far the window bends the desktop at its edge, in points.
    pub bend: f32,
    /// How wide that edge is.
    pub edge: f32,
    pub blur: f32,
    /// How much the desktop is dimmed (or brightened) so text can be read.
    pub dim: f32,
    pub control_bend: f32,
    pub control_edge: f32,
    pub control_blur: f32,
    /// Colors split at the edges, like in a prism.
    pub split: f32,
    pub rim: f32,
    pub shadow: f32,
}

impl Default for Tune {
    fn default() -> Self {
        Self {
            bend: 110.0,
            edge: 56.0,
            blur: 3.5,
            dim: 0.4,
            control_bend: 32.0,
            control_edge: 20.0,
            control_blur: 1.4,
            split: 0.16,
            rim: 0.9,
            shadow: 0.3,
        }
    }
}

impl Tune {
    fn values(&mut self) -> [&mut f32; 10] {
        [
            &mut self.bend,
            &mut self.edge,
            &mut self.blur,
            &mut self.dim,
            &mut self.control_bend,
            &mut self.control_edge,
            &mut self.control_blur,
            &mut self.split,
            &mut self.rim,
            &mut self.shadow,
        ]
    }

    pub fn write(&self) -> String {
        self.clone().values().map(|v| v.to_string()).join(" ")
    }

    pub fn read(text: &str) -> Self {
        let mut t = Self::default();
        for (v, n) in t.values().into_iter().zip(text.split(' ').filter_map(|n| n.parse().ok())) {
            *v = n;
        }
        t
    }

    /// The window: one sheet of glass over the desktop.
    pub fn sheet(&self) -> Material {
        Material {
            refraction: self.bend,
            depth: self.edge,
            outer_refraction: 5.0,
            outer_depth: 5.0,
            dispersion: self.split * 0.6,
            blur: self.blur,
            light_range: (0.15 + 0.6 * self.dim, 1.0),
            dark_range: (0.02, 1.0 - 0.72 * self.dim),
            saturation: 1.35,
            rim: self.rim,
            rim_width: 1.0,
            // Its shadow falls on the real desktop, see `WindowShape`.
            shadow: 0.0,
            glass_tint_response: 0.0,
            ..Material::REGULAR
        }
    }

    /// Bars and buttons that float above the content. Clear, so what scrolls
    /// under them can be seen bending.
    pub fn control(&self) -> Material {
        Material {
            refraction: self.control_bend,
            depth: self.control_edge,
            outer_refraction: 4.0,
            outer_depth: 4.0,
            dispersion: self.split,
            blur: self.control_blur,
            light_range: (0.38, 1.0),
            dark_range: (0.03, 0.66),
            saturation: 1.3,
            rim: self.rim,
            rim_width: 0.9,
            shadow: self.shadow * 0.8,
            shadow_radius: 18.0,
            ..Material::REGULAR
        }
    }

    /// Menus, bubbles and panels. Frosted, as they carry a lot of text.
    pub fn thick(&self) -> Material {
        Material {
            blur: 9.0 + self.control_blur * 2.5,
            dark_range: (0.05, 0.30),
            dispersion: self.split * 0.7,
            rim: self.rim,
            shadow: self.shadow,
            ..Material::THICK
        }
    }

    /// Covers the whole window behind a viewer, so only the picture counts.
    pub fn veil(&self) -> Material {
        Material {
            refraction: 0.0,
            outer_refraction: 0.0,
            dispersion: 0.0,
            blur: 34.0,
            light_range: (0.62, 0.96),
            dark_range: (0.02, 0.20),
            shadow: 0.0,
            rim: self.rim * 0.7,
            ..Material::THICK
        }
    }
}

/// White text on this red can be read on any glass. Red text can not.
pub const WARN: Color = Color::hex(0xd8342c);
pub const PINK: Color = Color::hex(0xff4d6d);

/// Lays text out on one line, cut with dots if it is wider than `width`.
pub fn fit(ui: &mut Ui, text: &str, style: &TextStyle, width: f32) -> Rc<TextLayout> {
    let full = ui.layout_text(text, style);
    if full.size.x <= width {
        return full;
    }
    let ends: Vec<usize> = text.char_indices().map(|c| c.0).collect();
    let (mut low, mut high) = (0, ends.len());
    while low + 1 < high {
        let mid = (low + high) / 2;
        let l = ui.layout_text(&format!("{}...", text[..ends[mid]].trim_end()), style);
        if l.size.x <= width { low = mid } else { high = mid }
    }
    let cut = ends.get(low).copied().unwrap_or(0);
    ui.layout_text(&format!("{}...", text[..cut].trim_end()), style)
}

/// Draws one line of text at `at` (its top left), cut to `width`, and returns
/// where it ended. The usual way to write on a card.
pub fn text_line(ui: &mut Ui, at: Vec2, text: &str, style: &TextStyle, color: Color, width: f32) -> Rect {
    let l = fit(ui, text, style, width);
    let r = Rect::from_min_size(at, l.size);
    ui.painter().text(at, &l, color);
    if let Some(n) = ui.access(Id::new((text, at.x as i32, at.y as i32)), Role::Label, r) {
        n.label(text);
    }
    r
}

/// Draws text over several lines inside `at`, cut with dots where it is full.
pub fn text_block(ui: &mut Ui, at: Rect, text: &str, style: &TextStyle, color: Color) {
    let style = style.wrap(at.width());
    let mut l = ui.layout_text(text, &style);
    if l.size.y > at.height() + 1.0 {
        // More than this never fits, and long texts take long to lay out.
        let most = (at.width() * at.height() / (style.size * style.size * 0.2)) as usize;
        let ends: Vec<usize> = text.char_indices().map(|c| c.0).take(most).collect();
        let (mut low, mut high) = (0, ends.len());
        while low + 1 < high {
            let mid = (low + high) / 2;
            l = ui.layout_text(&format!("{}...", text[..ends[mid]].trim_end()), &style);
            if l.size.y <= at.height() + 1.0 { low = mid } else { high = mid }
        }
        let cut = ends.get(low).copied().unwrap_or(0);
        l = ui.layout_text(&format!("{}...", text[..cut].trim_end()), &style);
    }
    ui.painter().text(at.min, &l, color);
}

/// Says on an empty page what goes there and how, in the middle of `ui`.
pub fn empty(ui: &mut Ui, title: &str, text: &str) {
    let (color, dim) = (ui.surface.text_color(), ui.surface.secondary_color());
    let (large, small) = (TextStyle::new(18.0).weight(Weight::Semibold), TextStyle::new(14.0));
    let (c, room) = (ui.max_rect.center(), ui.max_rect.width());
    for (words, style, color, y) in [(title, large, color, -28.0), (text, small, dim, 4.0)] {
        let w = fit(ui, words, &style, room).size.x;
        text_line(ui, vec2(c.x - w * 0.5, c.y + y), words, &style, color, room);
    }
}

/// Places things of different widths in lines, like words.
pub struct Flow {
    area: Rect,
    at: Vec2,
    line: f32,
    gap: f32,
}

impl Flow {
    pub fn new(ui: &Ui, gap: f32) -> Self {
        let area = Rect { min: ui.next_pos(), max: vec2(ui.max_rect.max.x, 1.0e5) };
        Self { area, at: area.min, line: 0.0, gap }
    }

    pub fn place(&mut self, size: Vec2) -> Rect {
        if self.at.x > self.area.min.x && self.at.x + size.x > self.area.max.x + 0.5 {
            self.at = vec2(self.area.min.x, self.at.y + self.line + self.gap);
            self.line = 0.0;
        }
        let r = Rect::from_min_size(self.at, size);
        self.at.x += size.x + self.gap;
        self.line = self.line.max(size.y);
        r
    }

    /// Takes the space that was used from `ui`.
    pub fn end(self, ui: &mut Ui) {
        let size = vec2(self.area.width(), self.at.y + self.line - self.area.min.y);
        ui.allocate(size);
    }
}

/// A small capsule with text, for tags and filters.
pub struct Chip<'a> {
    pub text: &'a str,
    pub on: bool,
    /// Shows after the text, such as a cross.
    pub mark: Option<Icon>,
    /// Color of the text and the fill, to tell kinds apart.
    pub tint: Option<Color>,
    /// The text is cut beyond this.
    pub width: f32,
}

impl<'a> Chip<'a> {
    pub fn new(text: &'a str) -> Self {
        Self { text, on: false, mark: None, tint: None, width: 260.0 }
    }
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }
    pub fn mark(mut self, icon: Icon) -> Self {
        self.mark = Some(icon);
        self
    }
    pub fn tint(mut self, color: Color) -> Self {
        self.tint = Some(color);
        self
    }

    pub fn size(&self, ui: &mut Ui) -> Vec2 {
        let l = fit(ui, self.text, &CHIP, self.width);
        vec2(l.size.x + 20.0 + if self.mark.is_some() { 14.0 } else { 0.0 }, 26.0)
    }

    /// Shows it at `at`, usually a place from [`Flow`].
    pub fn show(self, ui: &mut Ui, id: Id, at: Rect) -> Response {
        let r = ui.interact(id, at, Sense::Click);
        if r.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        if let Some(n) = ui.access(id, Role::Button, at) {
            n.label(self.text);
        }
        let h = ui.ctx.animate_bool(id, r.hovered, Tuning::SNAP);
        let on = ui.ctx.animate_bool(id.with("on"), self.on, Tuning::SNAP);
        let l = fit(ui, self.text, &CHIP, self.width);
        let (accent, dark) = (ui.ctx.theme.accent, ui.surface.darkness());
        let (fill, text) = (ui.surface.fill_color(), ui.surface.text_color());
        let fill = self.tint.map_or(fill, |t| t.alpha(0.22)).lerp(accent, on);
        let text = self.tint.map_or(text, |t| t.lerp(Color::BLACK.lerp(Color::WHITE, dark), 0.55));
        let text = text.lerp(Color::WHITE, on);
        let mut p = ui.painter();
        p.fill(at, Corner::Capsule, fill.fade(1.0 + 0.7 * h));
        let x = if self.mark.is_some() { at.min.x + 10.0 } else { at.center().x - l.size.x * 0.5 };
        p.text(vec2(x, at.center().y - l.size.y * 0.5), &l, text);
        if let Some(i) = self.mark {
            p.icon(vec2(at.max.x - 13.0, at.center().y), 11.0, i, text.fade(0.75));
        }
        r
    }
}

const CHIP: TextStyle =
    TextStyle { size: 12.5, weight: Weight::Medium, mono: false, wrap: None, align: TextAlign::Left };

/// A square of space in a row, for [`quiet`].
pub fn cell(ui: &mut Ui, size: f32) -> Rect {
    ui.allocate(Vec2::splat(size))
}

/// A flat icon button that only shows its shape under the pointer. `name`
/// says what it does, after the pointer rests on it.
pub fn quiet(ui: &mut Ui, id: Id, at: Rect, icon: Icon, name: &str) -> Response {
    let r = ui.interact(id, at, Sense::Click);
    if r.hovered {
        ui.ctx.cursor = Cursor::Pointer;
        tooltip(ui.ctx, id, at, name);
    }
    if let Some(n) = ui.access(id, Role::Button, at) {
        n.label(name);
    }
    let h = ui.ctx.animate_bool(id, r.hovered, Tuning::SNAP);
    let press = ui.ctx.animate_bool(id.with("press"), r.held, Tuning::SNAP);
    let (fill, text) = (ui.surface.strong_fill_color(), ui.surface.text_color());
    let k = 1.0 - 0.08 * press;
    let mut p = ui.painter();
    p.fill(at.scale_from_center(k, k), Corner::Capsule, fill.fade(h));
    p.icon(at.center(), at.height() * 0.62 * k, icon, text.fade(0.72 + 0.28 * h));
    r
}

/// A flat button with text. `strong` is for the one main action of a bar.
pub fn small_button(ui: &mut Ui, id: Id, text: &str, strong: bool) -> Response {
    let l = ui.layout_text(text, &TextStyle::new(12.5).weight(Weight::Semibold));
    let at = ui.allocate(l.size + vec2(24.0, 11.0));
    let r = ui.interact(id, at, Sense::Click);
    if r.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    if let Some(n) = ui.access(id, Role::Button, at) {
        n.label(text);
    }
    let h = ui.ctx.animate_bool(id, r.hovered, Tuning::SNAP);
    let press = ui.ctx.animate_bool(id.with("press"), r.held, Tuning::SNAP);
    let (fill, color) = if strong {
        (ui.ctx.theme.accent.fade(0.85 + 0.15 * h), Color::WHITE)
    } else {
        (ui.surface.fill_color().fade(1.0 + 0.8 * h), ui.surface.text_color())
    };
    let k = 1.0 - 0.04 * press;
    let mut p = ui.painter();
    p.fill(at.scale_from_center(k, k), Corner::Capsule, fill);
    p.text_centered(at, &l, color, k);
    r
}

/// A named slider with its value, on one line.
pub fn value_row(ui: &mut Ui, name: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>) {
    let w = ui.available_width();
    let r = ui.allocate(vec2(w, 27.0));
    let text = TextStyle::new(12.5);
    let label = ui.layout_text(name, &text);
    let digits = if *range.end() > 2.0 { 0 } else { 2 };
    let number = ui.layout_text(&format!("{value:.digits$}"), &text);
    let (color, dim) = (ui.surface.text_color(), ui.surface.secondary_color());
    let mut p = ui.painter();
    p.text(vec2(r.min.x, r.center().y - label.size.y * 0.5), &label, color);
    p.text(vec2(r.max.x - number.size.x, r.center().y - number.size.y * 0.5), &number, dim);
    let track = Rect { min: vec2(r.min.x + 84.0, r.min.y), max: vec2(r.max.x - 40.0, r.max.y) };
    let from = ui.ctx.access_nodes().len();
    ui.row_in_rect(("slider", name, *range.end() as i32), track, |ui| {
        ui.add(Slider::new(value, range).width(track.width()).scale(0.72));
    });
    ui.ctx.access_label_since(from, name);
}

/// The part of a picture that fills `rect` without stretching it. Pass it as
/// `uv` to `Painter::image`. `aspect` is width divided by height.
pub fn cover(aspect: f32, rect: Rect) -> Rect {
    let cut = aspect / (rect.width() / rect.height().max(1.0)).max(0.01);
    Rect::from_center_size(vec2(0.5, 0.5), vec2((1.0 / cut).min(1.0), cut.min(1.0)))
}

/// The largest rectangle of this shape inside `area`.
pub fn contain(aspect: f32, area: Rect) -> Rect {
    let (w, h) = (area.width().max(1.0), area.height().max(1.0));
    let size = if w / h > aspect { vec2(h * aspect, h) } else { vec2(w, w / aspect) };
    Rect::from_center_size(area.center(), size)
}
