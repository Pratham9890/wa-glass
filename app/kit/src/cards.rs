//! A grid or list of cards that moves well by itself. Cards glide to their
//! new places when the data, the filter, the order or the window changes. New
//! ones grow in, gone ones shrink away. They can be selected, zoomed and
//! dragged into another order. Only what is on screen is drawn, so 100,000
//! cards are as fast as 100.
//!
//! The app keeps its data as it likes. Every frame it says what to show, and
//! draws single cards. It does not move, fade or remember anything.

use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

use rust_glass::accessibility::Role;
use rust_glass::animation::SpringRect;
use rust_glass::context::Cursor;
use rust_glass::prelude::*;
use rust_glass::widgets::scroll::{scroll_offset, scroll_to};

use crate::look::{fit, text_line};
use crate::motion::{GROW, LEAVE, Roll, ease, glide_with, pop};

/// Something a card can stand for. `Clone` is used to go on drawing a card
/// for a moment after it was deleted, so keep large data in an `Rc`.
pub trait Item: Clone + 'static {
    /// A number that belongs to this item and never changes, such as its id in
    /// a database. Never its position in the list.
    fn key(&self) -> u64;

    /// What a screen reader says, and what `Shots::click_on` finds it by.
    fn name(&self) -> String {
        format!("card {}", self.key())
    }
}

/// Cards with a title above them. A page without titles has one section.
pub struct Section<'a, T> {
    pub title: String,
    /// Shows after the title in a quieter color.
    pub note: String,
    pub items: Vec<&'a T>,
}

impl<'a, T> Section<'a, T> {
    pub fn new(items: impl IntoIterator<Item = &'a T>) -> Self {
        Self { title: String::new(), note: String::new(), items: items.into_iter().collect() }
    }
    pub fn titled(title: impl Into<String>, note: impl Into<String>, items: impl IntoIterator<Item = &'a T>) -> Self {
        Self { title: title.into(), note: note.into(), ..Self::new(items) }
    }
}

/// What dragging a card does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drag {
    /// Nothing. With `select` it selects every card it passes.
    None,
    /// It can be dropped elsewhere: use `ctx.take_drop::<Carry>(rect)` there.
    Carry,
    /// The same, and the other cards make room for it here.
    Reorder,
}

/// How the cards are laid out and what can be done with them.
#[derive(Clone, Debug)]
pub struct CardStyle {
    /// About how wide a card is. The cards of a row share the whole width, and
    /// a wider window shows more of them. 0 for one card per row.
    pub width: f32,
    pub height: f32,
    /// The height changes together with the width, for pictures.
    pub shape: bool,
    pub gap: f32,
    pub corner: f32,
    pub drag: Drag,
    /// A click selects, a double click opens. Otherwise a click opens.
    pub select: bool,
    /// Ctrl and the wheel make the cards larger and smaller.
    pub zoom: bool,
    /// Space for the bars, see [`TOP`](crate::shell::TOP).
    pub top: f32,
    pub bottom: f32,
    /// Space at the left and right.
    pub side: f32,
}

impl CardStyle {
    fn new(width: f32, height: f32) -> Self {
        Self {
            width,
            height,
            shape: false,
            gap: 12.0,
            corner: 16.0,
            drag: Drag::None,
            select: false,
            zoom: false,
            top: crate::shell::TOP,
            bottom: crate::shell::BOTTOM,
            side: 28.0,
        }
    }
    /// Pictures of about this width. `aspect` is height divided by width.
    pub fn pictures(width: f32, aspect: f32) -> Self {
        Self { shape: true, gap: 8.0, corner: 12.0, select: true, zoom: true, ..Self::new(width, width * aspect) }
    }
    /// Cards with text, of a fixed height.
    pub fn tiles(width: f32, height: f32) -> Self {
        Self::new(width, height)
    }
    /// One below the other, over the whole width.
    pub fn list(height: f32) -> Self {
        Self { gap: 8.0, ..Self::new(0.0, height) }
    }
    pub fn drag(mut self, drag: Drag) -> Self {
        self.drag = drag;
        self
    }
    /// Cards can be dragged into another order.
    pub fn reorder(self) -> Self {
        self.drag(Drag::Reorder)
    }
    pub fn select(mut self, on: bool) -> Self {
        self.select = on;
        self
    }
    pub fn insets(mut self, top: f32, bottom: f32) -> Self {
        (self.top, self.bottom) = (top, bottom);
        self
    }

    fn columns(&self, room: f32, zoom: i32) -> usize {
        if self.width <= 0.0 {
            return 1;
        }
        let fits = ((room + self.gap) / (self.width + self.gap)).round() as i32;
        (fits - zoom).max(1) as usize
    }
}

/// How one card looks right now.
#[derive(Clone, Copy, Debug)]
pub struct State {
    /// For buttons on the card: `s.id.with("delete")`.
    pub id: Id,
    /// From 0 to 1, how much the pointer is over it.
    pub hover: f32,
    pub selected: bool,
    /// It is being dragged.
    pub lifted: bool,
    pub corner: f32,
}

impl State {
    /// A quiet plate for cards with text. Pictures need none. It is no glass,
    /// only a little smoke, so the text can be read over any desktop.
    pub fn plate(&self, ui: &mut Ui, at: Rect) {
        let fill = ui.surface.fill_color();
        let smoke = if ui.surface.darkness() > 0.5 { Color::BLACK.alpha(0.26) } else { Color::white(0.3) };
        let mut p = ui.painter();
        p.fill(at, self.corner, smoke);
        p.fill(at, self.corner, fill.fade(0.6 + 0.7 * self.hover));
        p.stroke(at, self.corner, 0.8, Color::white(0.08 + 0.08 * self.hover));
    }
}

/// Cards that are being dragged, for `ctx.take_drop::<Carry>(rect)`.
#[derive(Clone, Debug)]
pub struct Carry {
    /// The name of the [`Cards`] they come from.
    pub from: &'static str,
    pub keys: Rc<[u64]>,
}

/// Cards that were dragged to another place. Apply it at once.
#[derive(Clone, Debug, PartialEq)]
pub struct Move {
    pub keys: Vec<u64>,
    /// The section they go to.
    pub section: usize,
    /// Their place in it, counted without themselves.
    pub at: usize,
}

impl Move {
    /// Moves the items in the lists behind the sections. The lists have to be
    /// what was shown, in the same order.
    pub fn apply<T: Item>(&self, lists: &mut [&mut Vec<T>]) {
        let mut moved: Vec<T> = Vec::new();
        for l in lists.iter_mut() {
            moved.extend(l.extract_if(.., |i| self.keys.contains(&i.key())));
        }
        moved.sort_by_key(|i| self.keys.iter().position(|k| *k == i.key()));
        if let Some(l) = lists.get_mut(self.section) {
            let at = self.at.min(l.len());
            l.splice(at..at, moved);
        }
    }
}

/// What the user did with the cards in this frame.
#[derive(Clone, Debug, Default)]
pub struct Events {
    pub opened: Option<u64>,
    /// A right click on this card. Open a `popup` at the rectangle.
    pub menu: Option<(u64, Rect)>,
    pub moved: Option<Move>,
    /// The cards were let go after a [`Move`]. A good time to save.
    pub dropped: bool,
    /// The user made the cards larger or smaller.
    pub zoomed: bool,
}

#[derive(Clone)]
enum What<T> {
    Card(T),
    Head(String),
}

/// Something as it was drawn.
struct Drawn<T> {
    id: Id,
    key: u64,
    what: What<T>,
    rect: Rect,
    alpha: f32,
}

struct Ghost<T> {
    what: What<T>,
    from: Rect,
    to: Rect,
    since: f64,
    alpha: f32,
}

/// A card under the pointer, or on its way back to its place.
struct Fly<T> {
    item: T,
    shape: SpringRect,
    /// Its place in the stack. The one that is held is 0.
    at: usize,
    alpha: Spring,
    lift: Spring,
    speed: Vec2,
    /// Where it belongs, if that is on screen.
    home: Option<Rect>,
}

struct Sweep {
    from: u64,
    was: HashSet<u64>,
    out: bool,
    moved: bool,
}

struct Block<'a, T> {
    n: usize,
    items: &'a [&'a T],
    y: f32,
    head: f32,
    height: f32,
}

/// The cards of one page. Keep it in the app, one for every page.
pub struct Cards<T: Item> {
    name: &'static str,
    /// The keys of the selected cards.
    pub selected: HashSet<u64>,
    /// This card is not drawn, as it is open in a viewer.
    pub hidden: Option<u64>,
    /// How many columns fewer than usual. Save it if it should last.
    pub zoom: i32,
    places: HashMap<u64, Rect>,
    order: Vec<u64>,
    last: Option<u64>,
    frame: u64,
    looks: u64,
    size: Vec2,
    sizing: bool,
    origin: Vec2,
    wheel: f32,
    /// A card, its height on screen, and the pointer when it was chosen. It
    /// stays there while the cards change their size.
    pin: Option<(u64, f32, Vec2)>,
    drawn: Vec<Drawn<T>>,
    before: Vec<Drawn<T>>,
    known: HashSet<Id>,
    ghosts: Vec<Ghost<T>>,
    fresh: HashMap<Id, f64>,
    flying: HashMap<u64, Fly<T>>,
    carried: Option<Rc<[u64]>>,
    moved: bool,
    sweep: Option<Sweep>,
    roll: Roll,
    reveal: Option<u64>,
    found: Option<(u64, f64)>,
}

/// Space above a title and between sections.
const SLOT: f32 = 20.0;
const HEAD: f32 = 40.0;

impl<T: Item> Cards<T> {
    /// `name` has to be different for every `Cards` in the app.
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            selected: HashSet::new(),
            hidden: None,
            zoom: 0,
            places: HashMap::new(),
            order: Vec::new(),
            last: None,
            frame: 0,
            looks: 0,
            size: Vec2::ZERO,
            sizing: false,
            origin: Vec2::ZERO,
            wheel: 0.0,
            pin: None,
            drawn: Vec::new(),
            before: Vec::new(),
            known: HashSet::new(),
            ghosts: Vec::new(),
            fresh: HashMap::new(),
            flying: HashMap::new(),
            carried: None,
            moved: false,
            sweep: None,
            roll: Roll::default(),
            reveal: None,
            found: None,
        }
    }

    /// The selected cards in the order they are shown.
    pub fn picked(&self) -> Vec<u64> {
        self.order.iter().copied().filter(|k| self.selected.contains(k)).collect()
    }

    /// Where a card is on screen, to let a viewer grow out of it.
    pub fn place(&self, key: u64) -> Option<Rect> {
        self.places.get(&key).copied()
    }

    /// All keys in the order they are shown.
    pub fn order(&self) -> &[u64] {
        &self.order
    }

    /// Scrolls to a card and lets it light up.
    pub fn reveal(&mut self, key: u64) {
        self.reveal = Some(key);
    }

    pub fn select_all(&mut self) {
        self.selected.extend(self.order.iter().copied());
    }

    fn card_id(&self, key: u64) -> Id {
        Id::new((self.name, "card", key))
    }

    fn click(&mut self, key: u64, range: bool) {
        let find = |k: u64| self.order.iter().position(|o| *o == k);
        match (self.last.and_then(find), find(key)) {
            (Some(a), Some(b)) if range => self.selected.extend(&self.order[a.min(b)..=a.max(b)]),
            _ if self.selected.remove(&key) => {}
            _ => drop(self.selected.insert(key)),
        }
        self.last = Some(key);
    }

    /// Selects from the card where the pointer went down to this one.
    fn sweep_to(&mut self, key: u64) {
        let find = |k: u64| self.order.iter().position(|o| *o == k);
        let Some(s) = &self.sweep else { return };
        let (Some(a), Some(b)) = (find(s.from), find(key)) else { return };
        let mut now = s.was.clone();
        for k in &self.order[a.min(b)..=a.max(b)] {
            if s.out { now.remove(k) } else { now.insert(*k) };
        }
        self.selected = now;
        self.last = Some(key);
    }

    fn begin(&mut self, ctx: &mut Context) -> bool {
        // It was not on screen a moment ago, so nothing moves from anywhere.
        let back = self.frame + 1 < ctx.frame;
        self.frame = ctx.frame;
        std::mem::swap(&mut self.before, &mut self.drawn);
        self.drawn.clear();
        if back {
            self.before.clear();
            self.ghosts.clear();
            self.fresh.clear();
            self.flying.clear();
            self.sweep = None;
        }
        self.known.clear();
        self.known.extend(self.before.iter().map(|d| d.id));
        let now = ctx.time;
        self.ghosts.retain(|g| now - g.since < LEAVE);
        self.fresh.retain(|_, since| now - *since < GROW);
        if !self.ghosts.is_empty() || !self.fresh.is_empty() {
            ctx.request_repaint();
        }
        if self.sweep.is_some() && !ctx.input.down && !ctx.input.released {
            self.sweep = None;
        }
        back
    }

    /// Ctrl and the wheel change how large the cards are.
    fn resize(&mut self, ctx: &mut Context, area: Rect, style: &CardStyle, room: f32) -> bool {
        let over = ctx.input.pointer.is_some_and(|p| area.contains(p));
        if !style.zoom || ctx.ghost || !ctx.input.modifiers.command || !over || ctx.input.scroll.y == 0.0 {
            return false;
        }
        self.wheel += std::mem::take(&mut ctx.input.scroll).y;
        if self.wheel.abs() < 40.0 {
            return false;
        }
        let zoom = self.zoom + if self.wheel > 0.0 { 1 } else { -1 };
        self.wheel = 0.0;
        let columns = style.columns(room, zoom);
        if columns == style.columns(room, self.zoom) || columns < 2 || columns > 40 {
            return false;
        }
        // What is under the pointer stays there.
        let p = ctx.input.pointer.unwrap_or(area.center());
        if self.pin.is_none_or(|k| (k.2 - p).length() > 6.0) {
            let far = |r: &Rect| (r.center() - p).length();
            let near = self.places.iter().min_by(|a, b| far(a.1).total_cmp(&far(b.1)));
            self.pin = near.map(|(k, r)| (*k, r.center().y, p));
        }
        self.zoom = zoom;
        true
    }

    /// Draws the cards in `area`, usually `shell.page()`. `draw` draws one
    /// card at the rectangle it gets, and nothing outside of it.
    ///
    /// Buttons on a card work: call `quiet` or `ui.interact` inside `draw`
    /// with ids made from `state.id`.
    pub fn show(
        &mut self,
        ctx: &mut Context,
        area: Rect,
        style: &CardStyle,
        sections: &[Section<T>],
        mut draw: impl FnMut(&mut Ui, &T, Rect, &State),
    ) -> Events {
        let mut events = Events::default();
        let back = self.begin(ctx);
        // While the window grows by itself this is what it will be.
        let side = style.side * 2.0;
        let room = ctx.window_goal.unwrap_or(ctx.screen.width()) - ctx.screen.width() + area.width() - side;
        let zoomed = self.resize(ctx, area, style, room);
        events.zoomed = zoomed;
        // While the window changes its size the cards go along at once, and
        // the one at the top stays there.
        let sized = self.size != Vec2::ZERO && self.size != area.size() && !back;
        if sized && !self.sizing {
            let shown = self.places.iter().filter(|p| p.1.max.y > area.min.y + style.top + 20.0);
            let first = shown.min_by(|a, b| (a.1.min.y, a.1.min.x).partial_cmp(&(b.1.min.y, b.1.min.x)).unwrap());
            self.pin = first.map(|(k, r)| (*k, r.center().y, Vec2::splat(-1e6)));
        }
        (self.size, self.sizing) = (area.size(), sized);
        self.places.clear();

        let columns = style.columns(room, self.zoom);
        let width = area.width() - side;
        let one = ((width - style.gap * (columns as f32 - 1.0)) / columns as f32).floor();
        let cell = vec2(one, if style.shape { (one * style.height / style.width).floor() } else { style.height });
        let mut y = 0.0;
        let mut blocks: Vec<Block<T>> = Vec::new();
        for (n, s) in sections.iter().enumerate() {
            let head = if s.title.is_empty() { 0.0 } else { HEAD };
            let rows = s.items.len().div_ceil(columns) as f32;
            let height = head + (rows * (cell.y + style.gap) - style.gap).max(0.0);
            blocks.push(Block { n, items: &s.items, y, head, height });
            y += height + SLOT;
        }
        let total = (y - SLOT).max(0.0);
        self.order.clear();
        self.order.extend(blocks.iter().flat_map(|b| b.items).map(|i| i.key()));
        if !self.selected.is_empty() {
            let shown: HashSet<u64> = self.order.iter().copied().collect();
            self.selected.retain(|k| shown.contains(k));
        }
        // Whether anything is at another place than in the last frame.
        let mut looks = columns as u64;
        for s in sections {
            looks = mix(looks, s.items.len() as u64);
            looks = s.title.bytes().fold(looks, |a, b| mix(a, b as u64));
        }
        looks = self.order.iter().fold(looks, |a, k| mix(a, *k));
        let changed = std::mem::replace(&mut self.looks, looks) != looks;
        let follow = sized && !changed;
        self.fly(ctx, &mut events);

        let name = self.name;
        region(ctx, ("cards", name), area, |ui| {
            ui.clip = area;
            let tall = total + style.top + style.bottom;
            let most = (tall - area.height()).max(0.0);
            let find = |key: u64| {
                let at = |b: &Block<T>| b.items.iter().position(|i| i.key() == key).map(|at| (b.y + b.head, at));
                let (top, at) = blocks.iter().find_map(at)?;
                Some(top + (at / columns) as f32 * (cell.y + style.gap) + cell.y * 0.5)
            };
            if (zoomed || sized && scroll_offset(ui, name).y > 1.0)
                && let Some((key, y, _)) = self.pin
                && let Some(mid) = find(key)
            {
                scroll_to(ui, name, (area.min.y + style.top + mid - y).clamp(0.0, most), tall);
            }
            if let Some(key) = self.reveal.take()
                && let Some(mid) = find(key)
            {
                let to = style.top + mid - (style.top + area.height() - style.bottom) * 0.5;
                let from = scroll_offset(ui, name).y;
                self.roll.start(from, to.clamp(0.0, most), area.height() * 1.4);
                self.found = Some((key, ui.ctx.time));
            }
            if let Some(y) = self.roll.step(ui.ctx) {
                scroll_to(ui, name, y.clamp(0.0, most), tall);
            }
            // Near the top or bottom the page moves along.
            let pulls = self.carried.is_some() || self.sweep.as_ref().is_some_and(|s| s.moved);
            if pulls && let Some(p) = ui.ctx.input.pointer {
                let near = |d: f32| ((90.0 - d) / 90.0).clamp(0.0, 1.0);
                let push = near(area.max.y - 40.0 - p.y) - near(p.y - area.min.y - 40.0);
                if push != 0.0 {
                    let o = scroll_offset(ui, name).y + push * push.abs() * 1500.0 * ui.ctx.dt;
                    scroll_to(ui, name, o.clamp(0.0, most), tall);
                    ui.ctx.request_repaint();
                }
            }
            let scroll = ScrollArea::new().id(name).content_width(width);
            scroll.insets(style.top, style.bottom).fade(26.0, 26.0).show(ui, |ui| {
                ui.spacing = 0.0;
                let origin = ui.max_rect.min;
                let view = Rect { min: area.min - vec2(0.0, 20.0), max: area.max + vec2(0.0, 20.0) };
                // Only the rows on screen.
                let rows = |b: &Block<T>| -> Range<usize> {
                    let top = origin.y + b.y + b.head;
                    let row = |y: f32| ((y - top) / (cell.y + style.gap)).max(0.0) as usize * columns;
                    let end = (row(view.max.y) + columns).min(b.items.len());
                    row(view.min.y).min(end)..end
                };
                let place = |b: &Block<T>, at: usize| {
                    let step = cell + Vec2::splat(style.gap);
                    let to = vec2((at % columns) as f32 * step.x, (at / columns) as f32 * step.y);
                    Rect::from_min_size(vec2(origin.x, origin.y + b.y + b.head) + to, cell)
                };
                let on_screen = |b: &Block<T>| {
                    let top = origin.y + b.y;
                    top < view.max.y && top + b.height > view.min.y
                };
                let head_id = |b: &Block<T>| Id::new((name, "head", &sections[b.n].title));
                let mut shift = Vec2::ZERO;
                if changed && !back {
                    shift = vec2(0.0, self.origin.y - origin.y);
                    let mut seen: Vec<(Id, Rect)> = Vec::new();
                    let mut there: HashSet<u64> = HashSet::new();
                    for b in blocks.iter().filter(|b| on_screen(b)) {
                        if b.head > 0.0 {
                            let at = Rect::from_min_size(vec2(origin.x, origin.y + b.y), vec2(width, b.head));
                            seen.push((head_id(b), at));
                        }
                        for at in rows(b).filter(|at| place(b, *at).intersects(&view)) {
                            let key = b.items[at].key();
                            seen.push((self.card_id(key), place(b, at)));
                            there.insert(key);
                        }
                    }
                    // Cards that are still there, but not on screen any more.
                    let mut away: HashMap<u64, Rect> = HashMap::new();
                    let lost: HashSet<u64> =
                        self.before.iter().filter(|d| matches!(d.what, What::Card(_)) && !there.contains(&d.key)).map(|d| d.key).collect();
                    if !lost.is_empty() {
                        for b in &blocks {
                            let some = b.items.iter().enumerate().filter(|i| lost.contains(&i.1.key()));
                            away.extend(some.map(|(at, i)| (i.key(), place(b, at))));
                        }
                    }
                    if zoomed || sized {
                        self.split(&seen, cell.x * 1.6);
                    }
                    self.change(ui.ctx, &seen, &away, area);
                }
                self.origin = origin;
                self.sweep(ui.ctx, &blocks, origin, cell, style.gap, columns);
                if style.drag == Drag::Reorder {
                    events.moved = self.make_room(ui.ctx, &blocks, origin, cell, style.gap, columns);
                }
                self.draw_ghosts(ui, style, &mut draw);
                for b in blocks.iter().filter(|b| on_screen(b)) {
                    if b.head > 0.0 {
                        let at = Rect::from_min_size(vec2(origin.x, origin.y + b.y), vec2(width, b.head));
                        let id = head_id(b);
                        let at = glide_with(ui.ctx, id, at, origin, back, shift, follow);
                        // Text can't be read through the glass of the bars.
                        let clear = |d: f32| (d / 18.0).clamp(0.0, 1.0);
                        let old = ui.opacity;
                        ui.opacity *= self.grown(ui.ctx.time, id).1;
                        ui.opacity *= clear(at.min.y - area.min.y - (style.top - 22.0)) * clear(area.max.y - 100.0 - at.min.y);
                        let s = &sections[b.n];
                        self.head(ui, id, at, s, style.select);
                        ui.opacity = old;
                        let what = What::Head(s.title.clone());
                        self.drawn.push(Drawn { id, key: 0, what, rect: at, alpha: 1.0 });
                    }
                    for at in rows(b) {
                        let to = place(b, at);
                        if to.intersects(&view) {
                            self.card(ui, b.items[at], to, origin, [back, follow], shift, style, &mut draw, &mut events);
                        }
                    }
                }
                ui.reserve(vec2(width, total));
            });
        });
        self.draw_flying(ctx, style, &mut draw);
        events
    }

    #[allow(clippy::too_many_arguments)]
    fn card(
        &mut self,
        ui: &mut Ui,
        item: &T,
        to: Rect,
        origin: Vec2,
        [back, follow]: [bool; 2],
        shift: Vec2,
        style: &CardStyle,
        draw: &mut impl FnMut(&mut Ui, &T, Rect, &State),
        events: &mut Events,
    ) {
        let key = item.key();
        let id = self.card_id(key);
        let flies = self.flying.contains_key(&key);
        if let Some(f) = self.flying.get_mut(&key) {
            f.home = Some(to);
        }
        let known = self.known.contains(&id);
        let at = glide_with(ui.ctx, id, to, origin, back || flies || !known, shift, follow);
        let sense = if style.drag != Drag::None || style.select { Sense::Drag } else { Sense::Click };
        // Before the content, so that buttons on the card come first.
        let r = ui.interact(id, at, sense);
        if r.hovered && ui.ctx.dragged_id().is_none() {
            ui.ctx.cursor = Cursor::Pointer;
        }
        if let Some(n) = ui.access(id, Role::ListItem, at) {
            n.label(item.name()).selected(self.selected.contains(&key));
        }
        let on = self.selected.contains(&key);
        let hover = ui.ctx.animate_bool(id.with("hover"), r.hovered && !flies, Tuning::SNAP);
        let press = ui.ctx.animate_bool(id.with("press"), r.held && !flies, Tuning::SNAP);
        let ring = pop(ui.ctx, id.with("ring"), on, known, Tuning::new(0.2, 0.8));
        let (grown, clear) = self.grown(ui.ctx.time, id);
        let k = grown * (1.0 - 0.02 * press);
        let shown = if k < 1.0 { at.scale_from_center(k, k) } else { at };
        self.places.insert(key, at);
        let old = ui.opacity;
        if flies {
            // The place it came from, or goes to.
            let fill = ui.surface.fill_color();
            ui.painter().fill(at, style.corner, fill.fade(0.5));
        } else if self.hidden != Some(key) {
            ui.opacity *= clear;
            let state = State { id, hover, selected: on, lifted: false, corner: style.corner };
            draw(ui, item, shown, &state);
            mark(ui, shown, style.corner, ring);
        }
        let alpha = if flies || self.hidden == Some(key) { 0.0 } else { clear * old };
        ui.opacity = old;
        self.drawn.push(Drawn { id, key, what: What::Card(item.clone()), rect: shown, alpha });
        if let Some((_, since)) = self.found.filter(|f| f.0 == key) {
            let k = 1.0 - ((ui.ctx.time - since - 0.9) / 0.7).clamp(0.0, 1.0) as f32;
            let accent = ui.ctx.theme.accent;
            ui.painter().stroke(at.expand(3.0), style.corner + 3.0, 2.5, accent.alpha(0.9 * k));
            if k > 0.0 { ui.ctx.request_repaint() } else { self.found = None }
        }

        let far = r.pointer.map_or(0.0, |p| (p - ui.ctx.input.press_origin).length());
        let keys = ui.ctx.input.modifiers;
        if r.held && far > 5.0 && style.drag != Drag::None && ui.ctx.dragged_id().is_none() {
            let keys: Rc<[u64]> = if on { self.picked().into() } else { [key].into() };
            let grab = ui.ctx.input.press_origin - at.min;
            let carry: Box<dyn Any> = Box::new(Carry { from: self.name, keys: keys.clone() });
            ui.ctx.start_drag(id, carry, grab, at.size());
            self.pick_up(key, item, at, &keys);
        }
        if r.pressed && !r.double_clicked && style.select && style.drag == Drag::None && !keys.shift {
            self.sweep = Some(Sweep { from: key, was: self.selected.clone(), out: on, moved: false });
        }
        let still = far < 6.0 && self.sweep.as_ref().is_none_or(|s| !s.moved);
        if r.double_clicked && style.select {
            // The first click selected it, which was not meant.
            self.click(key, false);
            events.opened = Some(key);
            self.last = None;
            ui.ctx.set(id.with("opened"), ui.ctx.time);
        } else if r.clicked && still && !flies {
            // The second click of a double click is let go now.
            let late = ui.ctx.time - ui.ctx.try_get::<f64>(id.with("opened")).unwrap_or(-9.0);
            if !style.select {
                events.opened = Some(key);
            } else if late > 0.5 {
                self.click(key, keys.shift);
            }
        }
        if r.secondary_clicked {
            let p = ui.ctx.pointer_or(at.center());
            events.menu = Some((key, Rect::from_center_size(p, Vec2::splat(18.0))));
        }
    }

    fn head(&mut self, ui: &mut Ui, id: Id, at: Rect, s: &Section<T>, select: bool) {
        let bold = TextStyle::new(17.0).weight(Weight::Semibold);
        let (color, dim) = (ui.surface.text_color(), ui.surface.secondary_color());
        let title = fit(ui, &s.title, &bold, at.width() - 200.0);
        let note = ui.layout_text(&s.note, &TextStyle::new(13.0));
        let mid = at.min.y + 14.0;
        let next = vec2(at.min.x + title.size.x + 10.0, mid - note.size.y * 0.5 + 1.5);
        let end = if s.note.is_empty() { at.min.x + title.size.x } else { next.x + note.size.x };
        if select {
            // A click on the title selects everything below it.
            let whole = Rect { min: vec2(at.min.x - 9.0, mid - 16.0), max: vec2(end + 34.0, mid + 16.0) };
            let r = ui.interact(id, whole, Sense::Click);
            if r.hovered {
                ui.ctx.cursor = Cursor::Pointer;
            }
            let all = !s.items.is_empty() && s.items.iter().all(|i| self.selected.contains(&i.key()));
            if r.clicked {
                for k in s.items.iter().map(|i| i.key()) {
                    if all { self.selected.remove(&k) } else { self.selected.insert(k) };
                }
            }
            let hover = ui.ctx.animate_bool(id.with("hover"), r.hovered, Tuning::SNAP);
            let on = ui.ctx.animate_bool(id.with("on"), all, Tuning::SNAP);
            let (fill, accent) = (ui.surface.fill_color(), ui.ctx.theme.accent);
            let dot = Rect::from_center_size(vec2(end + 18.0, mid), Vec2::splat(18.0));
            let mut p = ui.painter();
            p.fill(whole, 12.0, fill.fade(hover));
            p.stroke(dot.shrink(1.0), Corner::Capsule, 1.6, dim.fade(hover * (1.0 - on)));
            p.fill(dot, Corner::Capsule, accent.fade(on));
            p.icon(dot.center(), 11.0, Icon::Check, Color::WHITE.fade(on));
        }
        text_line(ui, vec2(at.min.x, mid - title.size.y * 0.5), &s.title, &bold, color, at.width() - 200.0);
        ui.painter().text(next, &note, dim);
    }

    // ----- cards that come and go -----

    /// How large and how clear something new is by now.
    fn grown(&self, now: f64, id: Id) -> (f32, f32) {
        match self.fresh.get(&id) {
            Some(since) => {
                let t = ease(((now - since) / GROW) as f32);
                (0.84 + 0.16 * t, t)
            }
            None => (1.0, 1.0),
        }
    }

    /// What would have to move further than `far` fades out and in again, so
    /// that cards do not fly across each other.
    fn split(&mut self, seen: &[(Id, Rect)], far: f32) {
        let old: HashMap<Id, Vec2> = self.before.iter().map(|d| (d.id, d.rect.center())).collect();
        for (id, to) in seen {
            if old.get(id).is_some_and(|c| (*c - to.center()).length() > far) {
                self.known.remove(id);
            }
        }
    }

    /// Lets new things grow and keeps what is gone for a moment.
    fn change(&mut self, ctx: &mut Context, seen: &[(Id, Rect)], away: &HashMap<u64, Rect>, area: Rect) {
        let now = ctx.time;
        for (id, at) in seen {
            if !self.known.contains(id) {
                // From top to bottom, one after the other.
                let late = ((at.min.y - area.min.y) / area.height().max(1.0)).clamp(0.0, 1.0) as f64 * 0.07;
                self.fresh.entry(*id).or_insert(now + late);
            }
        }
        let there: HashSet<Id> = seen.iter().map(|s| s.0).collect();
        let most = area.height() * 0.6;
        for d in self.before.drain(..) {
            let stays = there.contains(&d.id) && self.known.contains(&d.id);
            if stays || d.alpha < 0.02 || self.flying.contains_key(&d.key) {
                continue;
            }
            let to = match (&d.what, away.get(&d.key)) {
                (What::Card(_), Some(r)) => {
                    // It is further up or down now, and goes that way.
                    let by = r.min.y - d.rect.min.y;
                    r.translate(vec2(0.0, by.clamp(-most, most) - by))
                }
                (What::Card(_), None) => d.rect.scale_from_center(0.78, 0.78),
                _ => d.rect,
            };
            self.ghosts.push(Ghost { what: d.what, from: d.rect, to, since: now, alpha: d.alpha });
        }
        self.fresh.retain(|id, _| there.contains(id));
        ctx.request_repaint();
    }

    fn draw_ghosts(&mut self, ui: &mut Ui, style: &CardStyle, draw: &mut impl FnMut(&mut Ui, &T, Rect, &State)) {
        let ghosts = std::mem::take(&mut self.ghosts);
        let (old, ghost) = (ui.opacity, std::mem::replace(&mut ui.ctx.ghost, true));
        for (n, g) in ghosts.iter().enumerate() {
            let t = ((ui.ctx.time - g.since) / LEAVE).clamp(0.0, 1.0) as f32;
            ui.opacity = old * g.alpha * (1.0 - t) * (1.0 - t);
            let at = g.from.lerp(&g.to, ease(t));
            match &g.what {
                What::Card(item) => {
                    let id = Id::new((self.name, "ghost", n));
                    draw(ui, item, at, &State { id, hover: 0.0, selected: false, lifted: false, corner: style.corner });
                }
                What::Head(title) => {
                    let color = ui.surface.text_color();
                    let l = ui.layout_text(title, &TextStyle::new(17.0).weight(Weight::Semibold));
                    ui.painter().text(vec2(at.min.x, at.min.y + 14.0 - l.size.y * 0.5), &l, color);
                }
            }
        }
        (ui.opacity, ui.ctx.ghost) = (old, ghost);
        self.ghosts = ghosts;
    }

    // ----- cards under the pointer -----

    fn pick_up(&mut self, held: u64, item: &T, at: Rect, keys: &Rc<[u64]>) {
        self.carried = Some(keys.clone());
        self.moved = false;
        let fly = |item: &T, at: Rect, n: usize| Fly {
            item: item.clone(),
            shape: SpringRect::new(at),
            at: n,
            alpha: Spring::new(1.0),
            lift: Spring::new(0.0),
            speed: Vec2::ZERO,
            home: None,
        };
        self.flying.insert(held, fly(item, at, 0));
        let mut n = 0;
        for d in self.before.iter().chain(&self.drawn).filter(|d| d.key != held && keys.contains(&d.key)) {
            if let What::Card(i) = &d.what
                && !self.flying.contains_key(&d.key)
            {
                n += 1;
                self.flying.insert(d.key, fly(i, d.rect, n));
            }
        }
    }

    /// Moves the cards in the air. What has landed is drawn by the grid again.
    fn fly(&mut self, ctx: &mut Context, events: &mut Events) {
        let mine = ctx.dragged::<Carry>().is_some_and(|c| c.from == self.name) && !ctx.input.released;
        if self.carried.is_some() && !mine {
            self.carried = None;
            events.dropped = std::mem::take(&mut self.moved);
            for f in self.flying.values_mut().filter(|f| f.at == 0) {
                // It goes on with the speed it had.
                let v = f.speed.length();
                let v = if v > 2600.0 { f.speed * (2600.0 / v) } else { f.speed };
                (f.shape.center.x.velocity, f.shape.center.y.velocity) = (v.x, v.y);
            }
        }
        let under = ctx.drag_rect().filter(|_| self.carried.is_some());
        let (dt, calm, mut moving) = (ctx.dt, ctx.theme.reduce_motion, false);
        self.flying.retain(|_, f| {
            let home = f.home.take();
            let lifted = f.lift.step(under.is_some() as u32 as f32, Tuning::new(0.22, 0.74), dt);
            let (to, clear, tune) = match (under, home) {
                (Some(r), _) if f.at == 0 => {
                    let v = (r.center() - f.shape.rect().center()) / dt.max(0.001);
                    f.speed = f.speed.lerp(v, 0.35);
                    f.shape = SpringRect::new(r);
                    (r, true, Tuning::SNAP)
                }
                (Some(r), _) => {
                    // Three are enough to see that there are more.
                    let n = f.at.min(3) as f32;
                    let at = Rect::from_center_size(r.center() + vec2(16.0 * n, 7.0 * n), r.size() * (1.0 - 0.06 * n));
                    (at, f.at <= 3, Tuning::new(0.26 + 0.03 * n, 0.84))
                }
                (None, Some(r)) => (r, true, Tuning::new(0.34 + 0.012 * f.at.min(10) as f32, 0.86)),
                (None, None) => (f.shape.rect(), false, Tuning::SNAP),
            };
            let tune = if calm { Tuning::new(0.2, 1.0) } else { tune };
            let moves = f.shape.step_within(to, tune, tune, dt, 0.3);
            let fades = f.alpha.step(clear as u32 as f32, Tuning::new(0.24, 1.0), dt);
            moving |= moves | fades | lifted;
            under.is_some() || (clear && (moves || lifted)) || (!clear && f.alpha.value > 0.02)
        });
        if moving {
            ctx.request_repaint();
        }
    }

    fn draw_flying(&mut self, ctx: &mut Context, style: &CardStyle, draw: &mut impl FnMut(&mut Ui, &T, Rect, &State)) {
        if self.flying.is_empty() {
            return;
        }
        let layer = ctx.layer(Id::new((self.name, "flying")), Order::Popup);
        let mut ui = Ui::new(ctx, layer, Id::new((self.name, "in the air")), Rect::EVERYTHING);
        let ghost = std::mem::replace(&mut ui.ctx.ghost, true);
        let mut all: Vec<_> = self.flying.iter().collect();
        all.sort_by_key(|f| std::cmp::Reverse(f.1.at));
        for (key, f) in all {
            let up = f.lift.value.clamp(0.0, 1.2);
            let at = f.shape.rect().scale_from_center(1.0 + 0.04 * up, 1.0 + 0.04 * up);
            ui.opacity = f.alpha.value.clamp(0.0, 1.0);
            ui.painter().shadow(at, style.corner, 14.0, Color::black(0.35 * up));
            if !style.shape {
                // A card with text needs something behind it in the air.
                let mut g = Glass::new(at, style.corner, ui.ctx.theme.thick).presence(up.min(1.0) * ui.opacity);
                g.material.shadow = 0.0;
                let dark = ui.ctx.theme.dark as u32 as f32;
                ui.surface = Surface::Glass { dark };
                g.darkness = dark;
                ui.painter().glass(&g);
            }
            let id = Id::new((self.name, "fly", *key));
            let on = self.selected.contains(key);
            draw(&mut ui, &f.item, at, &State { id, hover: 0.0, selected: on, lifted: true, corner: style.corner });
            mark(&mut ui, at, style.corner, on as u32 as f32);
            let count = self.carried.as_ref().map_or(1, |c| c.len());
            if f.at == 0 && count > 1 {
                let text = ui.layout_text(&count.to_string(), &TextStyle::new(12.0).weight(Weight::Bold));
                let dot = Rect::from_center_size(at.min + vec2(4.0, 4.0), vec2((text.size.x + 14.0).max(26.0), 26.0));
                let mut p = ui.painter();
                p.fill(dot, Corner::Capsule, Color::RED.fade(up.min(1.0)));
                p.text_centered(dot, &text, Color::WHITE.fade(up.min(1.0)), 1.0);
            }
        }
        ui.ctx.ghost = ghost;
    }

    /// Where the dragged cards would go, if that is not where they are.
    fn make_room(&mut self, ctx: &Context, blocks: &[Block<T>], origin: Vec2, cell: Vec2, gap: f32, columns: usize) -> Option<Move> {
        let keys = self.carried.clone()?;
        let p = ctx.input.pointer.filter(|_| !ctx.input.pressed)?;
        let (b, at) = nearest(blocks, p, origin, cell, gap, columns)?;
        let mine = |i: &&T| keys.contains(&i.key());
        let is_mine: Vec<bool> = b.items.iter().map(mine).collect();
        // Under the pointer are the dragged cards themselves.
        if is_mine.get(at) == Some(&true) {
            return None;
        }
        let first = is_mine.iter().position(|m| *m);
        let others = |to: usize| is_mine[..to.min(is_mine.len())].iter().filter(|m| !**m).count();
        let to = match first {
            // What is in the way goes where they come from.
            Some(f) if f < at => others(at + 1),
            _ => others(at),
        };
        let now: Vec<u64> = b.items.iter().map(|i| i.key()).collect();
        let mut then: Vec<u64> = now.iter().copied().filter(|k| !keys.contains(k)).collect();
        then.splice(to..to, keys.iter().copied());
        (then != now).then(|| {
            self.moved = true;
            Move { keys: keys.to_vec(), section: b.n, at: to }
        })
    }

    /// Selects while the pointer is down and moves over cards.
    fn sweep(&mut self, ctx: &Context, blocks: &[Block<T>], origin: Vec2, cell: Vec2, gap: f32, columns: usize) {
        let (Some(s), Some(p)) = (&mut self.sweep, ctx.input.pointer) else { return };
        s.moved |= (p - ctx.input.press_origin).length() > 8.0;
        if s.moved
            && ctx.input.down
            && let Some((b, at)) = nearest(blocks, p, origin, cell, gap, columns)
            && let Some(last) = b.items.len().checked_sub(1)
        {
            self.sweep_to(b.items[at.min(last)].key());
        }
    }
}

/// The section and the place in it that is closest to `p`, also from the gaps.
fn nearest<'b, 'a, T>(
    blocks: &'b [Block<'a, T>],
    p: Vec2,
    origin: Vec2,
    cell: Vec2,
    gap: f32,
    columns: usize,
) -> Option<(&'b Block<'a, T>, usize)> {
    let far = |b: &Block<T>| {
        let top = origin.y + b.y;
        (top - p.y).max(p.y - top - b.height).max(0.0)
    };
    let b = blocks.iter().min_by(|a, b| far(a).total_cmp(&far(b)))?;
    let row = ((p.y - origin.y - b.y - b.head) / (cell.y + gap)).max(0.0) as usize;
    let column = ((p.x - origin.x) / (cell.x + gap)).max(0.0) as usize;
    Some((b, (row * columns + column.min(columns - 1)).min(b.items.len())))
}

/// The ring and the check of a selected card.
fn mark(ui: &mut Ui, at: Rect, corner: f32, on: f32) {
    if on > 0.01 {
        let accent = ui.ctx.theme.accent;
        let mut p = ui.painter();
        p.stroke(at.expand(2.0), corner + 2.0, 3.0, accent.fade(on));
        let dot = Rect::from_center_size(vec2(at.max.x - 15.0, at.min.y + 15.0), Vec2::splat(20.0 * on));
        p.fill(dot, Corner::Capsule, accent.fade(on));
        p.icon(dot.center(), 12.0 * on, Icon::Check, Color::WHITE.fade(on));
    }
}

fn mix(a: u64, b: u64) -> u64 {
    (a.rotate_left(5) ^ b).wrapping_mul(0x517c_c1b7_2722_0a95)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    struct N(u64);
    impl Item for N {
        fn key(&self) -> u64 {
            self.0
        }
    }

    #[test]
    fn moves_items_between_lists() {
        let (mut a, mut b): (Vec<N>, Vec<N>) = ((0..5).map(N).collect(), (10..12).map(N).collect());
        Move { keys: vec![3, 1], section: 0, at: 0 }.apply(&mut [&mut a, &mut b]);
        assert_eq!(a, [3, 1, 0, 2, 4].map(N));
        Move { keys: vec![0, 10], section: 1, at: 9 }.apply(&mut [&mut a, &mut b]);
        assert_eq!((a, b), ([3, 1, 2, 4].map(N).to_vec(), [11, 0, 10].map(N).to_vec()));
    }

    #[test]
    fn a_wider_window_shows_more_cards() {
        let s = CardStyle::pictures(105.0, 1.44);
        assert_eq!((s.columns(1128.0, 0), s.columns(2256.0, 0), s.columns(1128.0, 4)), (10, 20, 6));
        assert_eq!(CardStyle::list(56.0).columns(900.0, 3), 1);
    }
}
