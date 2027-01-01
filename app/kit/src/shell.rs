//! The glass window itself: one sheet of glass over the live desktop, with
//! everything a window needs. An app only draws what is on it.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rust_glass::animation::SpringRect;
use rust_glass::context::{Cursor, HostCommand, WindowPlace, WindowShape};
use rust_glass::input::Key;
use rust_glass::prelude::*;
use rust_glass::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::capture::Capture;
use crate::look::{Tune, small_button, value_row};
use crate::motion::{COME, GO};
use crate::place;
use crate::shots::Shots;
use crate::store::Settings;
use crate::win;

/// Space around the sheet, for its shadow and for the mouse at its edge.
pub const MARGIN: f32 = 22.0;
/// How round the sheet is.
pub const RADIUS: f32 = 34.0;
/// From the edge of the sheet to the bars.
pub const EDGE: f32 = 18.0;
/// Space the content keeps free at the top for one row of bars.
pub const TOP: f32 = 78.0;
/// The same for two rows.
pub const TOP_TWO: f32 = 124.0;
/// Space the content keeps free at the bottom for the tabs.
pub const BOTTOM: f32 = 112.0;
/// How far from the edge of the sheet the mouse can resize it.
const GRIP: f32 = 9.0;
/// Width of the buttons at the top right.
const BUTTONS: f32 = 220.0;

/// An app on glass. Everything it shows is drawn anew in every frame.
pub trait GlassApp: Sized + 'static {
    /// Shown in the taskbar, and the name of the folder with its data.
    const NAME: &'static str;
    const VERSION: &'static str = "unknown";
    /// Size of the window at the first start, and the smallest one.
    const SIZE: (f32, f32) = (1240.0, 820.0);
    const LEAST: (f32, f32) = (900.0, 600.0);

    /// The app is about to open, and no other copy of it uses its data. With
    /// `false` it ends without a window.
    fn opening(_folder: &Path) -> bool {
        true
    }

    /// Runs once, before the first frame. Start slow things in a
    /// [`Job`](crate::jobs::Jobs) here.
    fn new(ctx: &mut Context, shell: &mut Shell) -> Self;

    /// Draws everything. Up to 240 times a second while something moves, and
    /// not at all while nothing does.
    fn frame(&mut self, ctx: &mut Context, shell: &mut Shell);

    /// WA Glass: the app shows its settings itself. The button only sets
    /// [`Shell::settings_open`].
    const OWN_SETTINGS: bool = false;

    /// The first page of the settings window.
    fn settings(&mut self, _ui: &mut Ui, _shell: &mut Shell) {}

    /// The user wants to close the window. Return `false` to stay open, such
    /// as to ask first.
    fn may_close(&mut self, _ctx: &mut Context, _shell: &mut Shell) -> bool {
        true
    }

    /// A file or folder was dropped on the window.
    fn dropped(&mut self, _ctx: &mut Context, _shell: &mut Shell, _path: &Path) {}

    /// A picture was pasted: its size, and its pixels as RGBA.
    fn pasted(&mut self, _ctx: &mut Context, _shell: &mut Shell, _size: (u32, u32), _pixels: Vec<u8>) {}

    /// Something woke the app, also while the window is minimized and `frame`
    /// does not run.
    fn woken(&mut self, _shell: &mut Shell) {}
}

/// Where a bar floats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    TopLeft,
    /// Beside the buttons of the window.
    TopRight,
    /// The second row, which needs [`TOP_TWO`].
    LeftBelow,
    RightBelow,
    BottomLeft,
    BottomRight,
    /// Above the tabs.
    BottomCenter,
}

struct Desktop {
    image: ImageId,
    w: u32,
    h: u32,
    at: (i32, i32),
}

/// WA Glass: the window covers the desktop and is see-through. The sheet
/// moves over it as one piece of glass, to where the app wants it.
struct Aside {
    shape: SpringRect,
    round: Spring,
    /// It goes back to be a window.
    back: bool,
    asked: bool,
}

struct Note {
    text: String,
    undo: bool,
    since: f64,
}

/// The window, as the app sees it.
pub struct Shell {
    /// The sheet of glass. Draw inside of this. In side mode the part of the
    /// desktop the app chose with [`Shell::side_goal`].
    pub body: Rect,
    /// WA Glass: where the sheet really is. The same as `body` in a window.
    pub sheet_at: Rect,
    aside: Option<Aside>,
    /// WA Glass: in side mode, where the sheet goes, how round it is, and
    /// which part of the desktop is the body.
    pub side_goal: Option<(Rect, f32, Rect)>,
    /// WA Glass: everything on the screen has other places in this frame, by
    /// this much. Take it.
    pub shifted: Option<Vec2>,
    last_pos: (i32, i32),
    pub settings: Settings,
    /// For the data of the app.
    pub folder: PathBuf,
    pub tune: Tune,
    /// Always true: this app has no light look.
    pub dark: bool,
    pub settings_open: bool,
    /// A text field had the keyboard in the last frame.
    pub typing: bool,
    /// The handle for functions in [`win`](crate::win). 0 in tests.
    pub window: isize,
    /// The timings of the last frame.
    pub info: FrameInfo,
    /// Runs without a window, to make pictures.
    pub testing: bool,
    /// WA Glass: how fast time goes for everything that moves. 1 is normal.
    pub pace: f32,
    /// WA Glass: where the water is being pulled, and for how many seconds.
    pulls: Vec<(Vec2, f32)>,
    desktop: Option<Desktop>,
    capture: Option<Capture>,
    freeze: bool,
    place: Option<WindowPlace>,
    sizes: Option<(i8, i8)>,
    page: usize,
    note: Option<Note>,
    /// Short messages come at the top, because something else is at the bottom.
    pub note_high: bool,
    said: Option<(String, bool)>,
    undone: bool,
    tabs: Option<Rect>,
}

/// Over how many points a drop runs into the edge of the screen.
pub const RIM: f32 = 46.0;

/// The same for the notch of side mode: flat in front, curved at its ends.
const FLARE: f32 = 20.0;

/// The water behind the edge of the screen that a drop grows out of. It is
/// just outside, so only what runs together with the drop is seen.
pub fn rim(screen: Rect, at: Vec2, size: f32) -> GlassShape {
    let half = vec2(60.0, size * 0.5 + 34.0);
    let x = if at.x > screen.center().x { screen.max.x + half.x + 2.0 } else { screen.min.x - half.x - 2.0 };
    GlassShape::new(Rect::from_center_size(vec2(x, at.y), half * 2.0), Corner::Radius(20.0))
}

/// The same at the upper edge of `area`, for something `wide` that hangs there.
pub fn brim(area: Rect, x: f32, wide: f32) -> GlassShape {
    GlassShape::new(Rect { min: vec2(x - wide * 0.5 - 14.0, area.min.y - 62.0), max: vec2(x + wide * 0.5 + 14.0, area.min.y - 2.0) }, Corner::Radius(12.0))
}

impl Shell {
    fn new(folder: PathBuf, testing: bool) -> Self {
        let settings = Settings::open(&folder);
        Self {
            body: Rect::default(),
            sheet_at: Rect::default(),
            aside: None,
            side_goal: None,
            shifted: None,
            last_pos: (0, 0),
            tune: settings.get("glass").map(Tune::read).unwrap_or_default(),
            dark: true,
            place: settings.get("window").and_then(read_place),
            settings,
            folder,
            settings_open: false,
            typing: false,
            window: 0,
            info: FrameInfo::default(),
            testing,
            pace: 1.0,
            pulls: Vec::new(),
            desktop: None,
            capture: None,
            freeze: false,
            sizes: None,
            page: 0,
            note: None,
            note_high: false,
            said: None,
            undone: false,
            tabs: None,
        }
    }

    /// The whole sheet for content that scrolls below the bars. Pass
    /// [`TOP`] and [`BOTTOM`] as insets to the `ScrollArea`.
    pub fn page(&self) -> Rect {
        self.body.shrink2(vec2(6.0, 1.0))
    }

    /// The part of the sheet that no bar covers, for content that does not
    /// scroll.
    pub fn inside(&self) -> Rect {
        Rect { min: self.body.min + vec2(28.0, TOP), max: self.body.max - vec2(28.0, BOTTOM - 22.0) }
    }

    /// WA Glass: the sheet is sucked in at this place and swings back, as if
    /// something was lifted out of water.
    pub fn pull(&mut self, ctx: &mut Context, at: Vec2) {
        if !ctx.theme.reduce_motion {
            self.pulls.insert(0, (at, 0.0));
            self.pulls.truncate(3);
            ctx.request_repaint();
        }
    }

    /// WA Glass: whether the app floats beside the edge of the desktop.
    pub fn side(&self) -> bool {
        self.aside.as_ref().is_some_and(|a| !a.back)
    }
    /// The same, also while it goes back to be a window.
    pub fn side_there(&self) -> bool {
        self.aside.is_some()
    }
    /// WA Glass: whether what belongs to a window can be shown: it is one, or
    /// the sheet is nearly as wide again. To wait until the sheet lies still
    /// would take most of a second.
    pub fn windowed(&self, ctx: &Context) -> bool {
        self.aside.as_ref().is_none_or(|a| a.back && self.sheet_at.width() > self.home(ctx).width() * 0.7)
    }
    /// Where glass may be: the sheet, or anywhere in side mode.
    pub fn area(&self, ctx: &Context) -> Rect {
        if self.side_there() { ctx.screen } else { self.body.expand(1.0) }
    }
    /// The part of the desktop where panels and menus have to stay.
    pub fn room(&self, ctx: &Context) -> Rect {
        if self.side() { ctx.screen.shrink(10.0) } else { self.body }
    }

    /// Whether there is a picture of the desktop to cut glass out of.
    pub fn sees(&self) -> bool {
        self.desktop.is_some() && !self.freeze
    }

    /// Leaves the window. Returns whether that is possible: without a picture
    /// of the desktop nothing can be cut out.
    pub fn go_aside(&mut self, ctx: &mut Context) -> bool {
        if !self.sees() || self.side_there() {
            return false;
        }
        self.settings_open = false;
        ctx.host_commands.push(HostCommand::Side(true));
        ctx.request_repaint();
        true
    }
    /// Back to be a window, where that was.
    pub fn come_back(&mut self, ctx: &mut Context) {
        if let Some(a) = &mut self.aside {
            a.back = true;
            ctx.request_repaint();
        }
    }

    /// Where the sheet is as a window, seen from the whole desktop.
    pub fn home(&self, ctx: &Context) -> Rect {
        let Some(p) = ctx.window_place else { return ctx.screen.shrink(MARGIN) };
        let r = match p.zoomed {
            true => ctx.screen.expand(12.0),
            false => Rect::from_min_size(vec2(p.at.0, p.at.1), vec2(p.size.0, p.size.1)),
        };
        r.shrink(MARGIN)
    }

    /// Finds the body, and moves the sheet if it is not a window now.
    fn settle(&mut self, ctx: &mut Context) {
        let ppp = ctx.pixels_per_point;
        let was = std::mem::replace(&mut self.last_pos, ctx.window_pos);
        if ctx.window_side != self.aside.is_some() {
            let off = vec2((was.0 - ctx.window_pos.0) as f32, (was.1 - ctx.window_pos.1) as f32) * (1.0 / ppp);
            self.shifted = Some(off);
            self.aside = ctx.window_side.then(|| Aside { shape: SpringRect::new(self.sheet_at.translate(off)), round: Spring::new(RADIUS), back: false, asked: false });
            // A photo of the shape before would be far off.
            self.pulls.clear();
        }
        let home = self.home(ctx);
        let Some(a) = &mut self.aside else {
            self.body = ctx.screen.shrink(MARGIN);
            self.sheet_at = self.body;
            return;
        };
        let (goal, round, body) = match self.side_goal {
            Some(g) if !a.back => g,
            _ => (home, RADIUS, home),
        };
        self.body = body;
        let (go, grow) = if a.back { (Tuning::new(0.42, 0.9), Tuning::new(0.46, 0.92)) } else { (Tuning::new(0.40, 0.84), Tuning::new(0.44, 0.82)) };
        let dt = ctx.dt * self.pace;
        // On the way back it is a window again as soon as it looks still. The
        // last part of a point would take a third of a second more.
        let rest = if a.back { 1.0 } else { 0.05 };
        let mut moving = a.shape.step_within(goal, ctx.tuning(go), ctx.tuning(grow), dt, rest);
        moving |= a.round.step_within(round, ctx.tuning(Tuning::new(0.34, 1.0)), dt, rest);
        self.sheet_at = a.shape.rect();
        if moving {
            ctx.request_repaint();
        } else if a.back && !std::mem::replace(&mut a.asked, true) {
            self.sheet_at = home;
            a.shape = SpringRect::new(home);
            ctx.host_commands.push(HostCommand::Side(false));
            ctx.request_repaint();
        }
    }

    /// Shows a short message above the tabs.
    pub fn say(&mut self, text: impl Into<String>) {
        self.said = Some((text.into(), false));
    }

    /// Shows a message with an Undo button. Better than asking before. When
    /// it was clicked, [`Shell::undone`] returns `true` once.
    pub fn say_undo(&mut self, text: impl Into<String>) {
        self.said = Some((text.into(), true));
    }

    pub fn undone(&mut self) -> bool {
        std::mem::take(&mut self.undone)
    }

    /// The key was pressed and is not meant for a text field.
    pub fn key(&self, ctx: &Context, key: Key) -> bool {
        !self.typing && ctx.focused().is_none() && ctx.input.key(key)
    }

    /// The key was pressed together with Ctrl.
    pub fn ctrl(&self, ctx: &Context, key: char) -> bool {
        !self.typing && ctx.input.modifiers.command && ctx.input.key(Key::Char(key))
    }

    /// The main tabs, floating at the bottom. Returns `true` when another one
    /// was chosen.
    pub fn tabs(&mut self, ctx: &mut Context, tab: &mut usize, tabs: &[(Icon, &str)]) -> bool {
        let at = vec2(self.body.center().x, self.body.max.y - EDGE - 31.0);
        let extra = widest(ctx, tabs.iter().map(|t| t.1), 11.0, 60.0);
        let width = (77.0 + extra) * (tabs.len().max(1) - 1) as f32 + 94.0 + extra;
        self.tabs = Some(Rect::from_center_size(at, vec2(width, 62.0)));
        TabBar::new(tab, tabs).wider(extra).show_at(ctx, Id::new("tabs"), at)
    }

    /// A choice at the top left, such as how things are sorted. It belongs to
    /// a page: pass whether that is shown now, and it comes and goes with it.
    pub fn views(&mut self, ctx: &mut Context, id: &str, on: bool, view: &mut usize, names: &[&str]) -> bool {
        let id = Id::new(("views", id));
        let Some(t) = come(ctx, id, on) else { return false };
        let extra = widest(ctx, names.iter().copied(), 13.0, 54.0);
        let width = (74.0 + extra) * (names.len().max(1) - 1) as f32 + 88.0 + extra;
        let at = self.body.min + vec2(EDGE + width * 0.5, EDGE + 22.0 - 16.0 * (1.0 - t));
        let names: Vec<(Icon, &str)> = names.iter().map(|n| (Icon::Check, *n)).collect();
        let old = begin_fade(ctx, t, on);
        let changed = TabBar::new(view, &names).slim().wider(extra).show_at(ctx, id, at);
        (ctx.fade, ctx.ghost) = old;
        changed && on
    }

    /// A floating glass bar with whatever `f` puts in it, side by side. It is
    /// as wide as its content, comes in from the edge when `on` turns true and
    /// goes back there. Everything in one bar has to be flat: use
    /// `small_button`, `quiet`, `ui.strong`, no glass on glass.
    pub fn bar(&mut self, ctx: &mut Context, id: &str, at: Place, on: bool, f: impl FnOnce(&mut Ui)) {
        let id = Id::new(("bar", id));
        let Some(t) = come(ctx, id, on) else { return };
        let top = matches!(at, Place::TopLeft | Place::TopRight | Place::LeftBelow | Place::RightBelow);
        let height = if top { 44.0 } else { 52.0 };
        // The width of the content is known after the first pass.
        let known = ctx.try_get::<f32>(id.with("need"));
        let width = match known {
            Some(w) => ctx.animate(id.with("width"), w, Tuning::SMOOTH).max(height),
            None => 120.0,
        };
        let need = known.unwrap_or(width);
        let b = self.body;
        let x = match at {
            Place::TopLeft | Place::LeftBelow | Place::BottomLeft => b.min.x + EDGE,
            Place::TopRight => b.max.x - EDGE - BUTTONS - 12.0 - width,
            Place::RightBelow | Place::BottomRight => b.max.x - EDGE - width,
            Place::BottomCenter => b.center().x - width * 0.5,
        };
        let y = match at {
            Place::TopLeft | Place::TopRight => b.min.y + EDGE,
            Place::LeftBelow | Place::RightBelow => b.min.y + EDGE + 52.0,
            Place::BottomLeft | Place::BottomRight => b.max.y - EDGE - 57.0,
            Place::BottomCenter => b.max.y - EDGE - 62.0 - 12.0 - height,
        };
        let mut rect = Rect::from_min_size(vec2(x, y), vec2(width, height));
        // In a small window it does not fit beside the tabs.
        let wide = Rect::from_min_size(rect.min, vec2(need, height)).expand2(vec2(12.0, 0.0));
        let crowded = !top && at != Place::BottomCenter && self.tabs.is_some_and(|t| t.intersects(&wide));
        let up = ctx.animate_bool(id.with("up"), crowded, Tuning::SMOOTH);
        rect = rect.translate(vec2(0.0, -64.0 * up + if top { -16.0 } else { 16.0 } * (1.0 - t)));

        let old = begin_fade(ctx, t, on);
        let layer = ctx.layer(id, Order::Bar);
        ctx.interact(id.with("block"), rect, Rect::EVERYTHING, layer, Sense::Hover);
        let mut g = Glass::new(rect, Corner::Capsule, ctx.theme.regular);
        let surface = ctx.prepare_glass(id, &mut g, true).surface();
        ctx.painter(layer, Rect::EVERYTHING).glass(&g);
        let mut ui = Ui::new(ctx, layer, id, rect);
        ui.surface = surface;
        ui.clip = rect.shrink(1.0);
        ui.enabled = on;
        let inner = Rect { min: rect.min + vec2(16.0, 0.0), max: vec2(1.0e5, rect.max.y) };
        let used = ui.row_in_rect("row", inner, |ui| {
            ui.spacing = 8.0;
            f(ui);
            ui.used().width()
        });
        (ctx.fade, ctx.ghost) = old;
        // While it leaves it keeps the size it had.
        if known.is_none() {
            ctx.set(id.with("need"), used + 26.0);
            ctx.request_relayout();
        } else if on && (used + 26.0 - need).abs() > 0.5 {
            ctx.set(id.with("need"), used + 26.0);
            ctx.request_repaint();
        }
    }

    /// A search field: one glass capsule, which Ctrl+F puts the keyboard in.
    /// Returns `true` when the text changed.
    #[allow(clippy::too_many_arguments)]
    pub fn search(&mut self, ctx: &mut Context, id: &str, at: Place, on: bool, width: f32, hint: &str, text: &mut String) -> bool {
        let key = Id::new(("search", id));
        if on
            && self.ctrl(ctx, 'f')
            && let Some(field) = ctx.try_get::<Id>(key)
        {
            ctx.set_focus(Some(field));
        }
        let mut changed = false;
        self.bar(ctx, id, at, on, |ui| {
            let r = ui.add(TextEdit::new(text).hint(hint).search().bare().width(width));
            changed = r.changed;
            ui.ctx.set(key, r.id);
            let t = ui.ctx.animate_bool(key.with("on"), r.focused, Tuning::SMOOTH).clamp(0.0, 1.0);
            let (accent, whole) = (ui.ctx.theme.accent, ui.clip.shrink(0.5));
            ui.painter().stroke(whole, Corner::Capsule, 2.0, accent.alpha(0.6 * t));
        });
        changed
    }

    /// Holds the last picture of the desktop, and lets screenshots see the
    /// window, which is hidden from them otherwise.
    pub fn freeze(&mut self, on: bool) {
        if self.freeze != on {
            self.freeze = on;
            if let Some(c) = &self.capture {
                c.freeze(on);
            }
        }
    }

    // ----- what the window does by itself -----

    /// Takes new parts of the desktop.
    fn receive(&mut self, ctx: &mut Context) {
        let Some(c) = &self.capture else { return };
        let (full, patches) = {
            let mut i = c.inbox.lock().unwrap();
            (i.full.take(), std::mem::take(&mut i.patches))
        };
        if let Some(f) = full {
            match &mut self.desktop {
                Some(d) if (d.w, d.h) == (f.w, f.h) => {
                    d.at = f.at;
                    ctx.update_image(d.image, 0, 0, f.w, f.h, f.rgba);
                }
                old => {
                    if let Some(d) = old.take() {
                        ctx.remove_image(d.image);
                    }
                    let image = ctx.add_live_image(f.w, f.h, f.rgba);
                    *old = Some(Desktop { image, w: f.w, h: f.h, at: f.at });
                }
            }
        }
        if let Some(d) = &self.desktop {
            for p in patches {
                ctx.update_image(d.image, p.x, p.y, p.w, p.h, p.rgba);
            }
        }
    }

    /// The desktop, and the sheet of glass over it.
    fn sheet(&mut self, ctx: &mut Context) {
        let body = self.sheet_at;
        ctx.window_desk = None;
        // Larger than the window, as glass also bends what is just outside.
        let area = ctx.screen.expand(64.0);
        match &self.desktop {
            Some(d) => {
                let ppp = ctx.pixels_per_point;
                let at = vec2((ctx.window_pos.0 - d.at.0) as f32, (ctx.window_pos.1 - d.at.1) as f32);
                let size = vec2(d.w as f32, d.h as f32);
                let uv = |p: Vec2| vec2((at.x + p.x * ppp) / size.x, (at.y + p.y * ppp) / size.y);
                let uv = Rect { min: uv(area.min), max: uv(area.max) };
                let image = d.image;
                ctx.window_desk = Some((image, [at.x, at.y]));
                ctx.background().image(area, 0.0, image, uv, Color::WHITE);
            }
            None => {
                let (a, b) = (Color::hex(0x28324a), Color::hex(0x6a4a5e));
                ctx.background().gradient(area, 0.0, a, b, vec2(0.6, 0.8));
            }
        }
        let id = Id::new("sheet");
        let mut m = self.tune.sheet();
        let mut round = RADIUS;
        if let Some(a) = &self.aside {
            // Small, it bends less, and its shadow is drawn like everything.
            let small = (body.width().min(body.height()) / 420.0).clamp(0.12, 1.0);
            (m.refraction, m.depth) = (m.refraction * small, m.depth * small.max(0.3));
            (m.shadow, m.shadow_radius, m.shadow_y) = (self.tune.shadow, 16.0, 4.0);
            round = a.round.value.clamp(1.0, (body.width().min(body.height()) * 0.5).max(1.0));
        }
        let mut sheet = Glass::new(body, round, m);
        if self.aside.is_some() {
            // Darker the smaller it is: names have to be read on any page.
            let less = (1.0 - body.width() / 900.0).clamp(0.0, 1.0);
            sheet.shapes[0].tint = Some(Color::rgb(0.05, 0.085, 0.10).alpha(0.46 * less));
        }
        // Gone through the upper edge, as when a call stays there.
        let above = self.aside.is_some() && body.max.y <= ctx.screen.min.y + 1.0;
        let beside = (body.center().x - ctx.screen.center().x).abs() > ctx.screen.width() * 0.25;
        if self.aside.is_some() && body.width() < 160.0 && beside {
            // At the edge of the screen it grows out of it.
            let tint = sheet.shapes[0].tint;
            sheet.shapes.push(rim(ctx.screen, body.center(), body.height() - 40.0).tint(tint).join((FLARE * ((160.0 - body.width()) / 70.0).clamp(0.0, 1.0)).max(0.01)));
            sheet.each = true;
        }
        ctx.prepare_glass(id, &mut sheet, false);
        for p in &mut self.pulls {
            p.1 += ctx.dt * self.pace;
        }
        self.pulls.retain(|p| p.1 < 1.6);
        if !self.pulls.is_empty() {
            ctx.request_repaint();
        }
        let swing = |t: f32| 34.0 * (-3.4 * t).exp() * (10.0 * t).sin();
        sheet.pulls = self.pulls.iter().map(|&(at, t)| Pull { at, amount: swing(t), reach: 300.0 }).collect();
        let gone = self.aside.is_some() && !body.intersects(&ctx.screen);
        if !above && !gone {
            ctx.background().glass(&sheet);
        }
        ctx.window_shape = Some(WindowShape {
            rect: if self.aside.is_some() { ctx.screen } else { body },
            corner: RADIUS.into(),
            shadow: self.tune.shadow,
            shadow_radius: 16.0,
            shadow_y: 4.0,
        });

        if self.aside.is_some() {
            return;
        }
        // Any empty spot moves the window, and its edge makes it larger.
        let layer = ctx.layer(Id::new("background"), Order::Background);
        let r = ctx.interact(id.with("move"), body.expand(GRIP), Rect::EVERYTHING, layer, Sense::Drag);
        if !r.held {
            self.sizes = r.pointer.filter(|_| r.hovered).and_then(|p| edge(body, p));
        }
        if let Some((x, y)) = self.sizes {
            ctx.cursor = match (x, y) {
                (_, 0) => Cursor::ResizeHorizontal,
                (0, _) => Cursor::ResizeVertical,
                _ if x == y => Cursor::ResizeDown,
                _ => Cursor::ResizeUp,
            };
            if r.pressed {
                ctx.host_commands.push(HostCommand::ResizeWindow(x, y));
            }
        } else if r.double_clicked {
            ctx.host_commands.push(HostCommand::ZoomWindow);
        } else if r.pressed && body.contains(ctx.input.press_origin) {
            ctx.host_commands.push(HostCommand::DragWindow);
        }
        if let Some(p) = ctx.window_place.filter(|p| !ctx.input.down && self.place != Some(*p)) {
            self.place = Some(p);
            let ((x, y), (w, h)) = (p.at, p.size);
            self.settings.set("window", format!("{x} {y} {w} {h} {}", p.zoomed as u8));
        }
    }

    /// WA Glass: where the buttons of the window are, settings first.
    pub fn buttons_at(&self) -> Rect {
        let b = self.sheet_at;
        Rect::from_min_size(vec2(b.max.x - EDGE - BUTTONS, b.min.y + EDGE + 2.0), vec2(BUTTONS, 44.0))
    }

    /// Settings, minimize, full size and close. Returns `true` for close.
    fn buttons(&mut self, ctx: &mut Context) -> bool {
        let at = self.buttons_at();
        let at = Rect { min: at.min, max: at.max + vec2(8.0, 0.0) };
        // On a layer of its own, so content never covers it.
        let id = Id::new("window buttons");
        let on = self.windowed(ctx);
        let t = ctx.animate_bool(id.with("on"), on, if on { COME } else { Tuning::new(0.12, 1.0) }).clamp(0.0, 1.0);
        if t < 0.01 {
            return false;
        }
        let old = begin_fade(ctx, t, on);
        let layer = ctx.layer(id, Order::Bar);
        let mut ui = Ui::new(ctx, layer, id, at);
        let zoomed = ui.ctx.window_place.is_some_and(|p| p.zoomed);
        let size = if zoomed { (Icon::Copy, "Make smaller") } else { (Icon::Maximize, "Fill the screen") };
        let items = [(Icon::Gear, "Settings"), (Icon::Aside, "Move to the side of the screen"), (Icon::Minus, "Minimize"), size, (Icon::Close, "Close")];
        let hit = ButtonGroup::new(&items).show(&mut ui);
        (ctx.fade, ctx.ghost) = old;
        // Until it is a window again there is nothing to minimize or to enlarge.
        match hit.filter(|&n| !self.side_there() || matches!(n, 0 | 4)) {
            Some(0) => {
                self.settings_open = !self.settings_open;
                ctx.request_repaint();
            }
            Some(1) => {
                if !self.go_aside(ctx) {
                    self.say("The sidebar needs to see the desktop, and Windows doesn't allow that right now");
                }
            }
            // The app keeps something on the screen, and takes care of it.
            Some(2) if ctx.stays_up => {
                ctx.put_down = true;
                ctx.request_repaint();
            }
            Some(2) => ctx.host_commands.push(HostCommand::Minimize),
            Some(3) => ctx.host_commands.push(HostCommand::ZoomWindow),
            Some(4) => return true,
            _ => {}
        }
        false
    }

    /// How the glass looks, to choose.
    pub fn glass_settings(&mut self, ui: &mut Ui) {
        let before = self.tune.clone();
        let mut freeze = self.freeze;
        let tune = &mut self.tune;
        ui.spacing = 3.0;
        ui.space(6.0);
        ui.strong("Window");
        value_row(ui, "Bend", &mut tune.bend, 0.0..=240.0);
        value_row(ui, "Edge width", &mut tune.edge, 4.0..=120.0);
        value_row(ui, "Blur", &mut tune.blur, 0.0..=30.0);
        value_row(ui, "Dimming", &mut tune.dim, 0.0..=1.0);
        ui.space(6.0);
        ui.strong("Buttons and bars");
        value_row(ui, "Bend", &mut tune.control_bend, 0.0..=80.0);
        value_row(ui, "Edge width", &mut tune.control_edge, 4.0..=40.0);
        value_row(ui, "Blur", &mut tune.control_blur, 0.0..=14.0);
        ui.space(6.0);
        ui.strong("Both");
        value_row(ui, "Color split", &mut tune.split, 0.0..=0.8);
        value_row(ui, "Bright rim", &mut tune.rim, 0.0..=2.0);
        value_row(ui, "Shadow", &mut tune.shadow, 0.0..=0.8);
        ui.space(6.0);
        ui.spacing = 8.0;
        ui.toggle(&mut freeze, "Freeze for a screenshot");
        if small_button(ui, Id::new("reset glass"), "Reset", false).clicked {
            *tune = Tune::default();
        }
        let info = &self.info;
        let rate = if info.interval_ms > 0.0 { 1000.0 / info.interval_ms } else { 0.0 };
        let gpu = info.gpu.gpu_ms.map_or("not measured".into(), |ms| format!("{ms:.1} ms"));
        ui.caption(&format!("{rate:.0} frames a second, graphics card {gpu}"));
        if self.tune != before {
            self.settings.set("glass", self.tune.write());
        }
        self.freeze(freeze);
    }

    fn toast(&mut self, ctx: &mut Context) {
        if let Some((text, undo)) = self.said.take() {
            self.note = Some(Note { text, undo, since: ctx.time });
            ctx.request_repaint();
        }
        let id = Id::new("note");
        let Some(n) = &self.note else { return };
        let over = ctx.get::<bool>(id.with("over"));
        let on = ctx.time - n.since < if n.undo { 6.0 } else { 4.5 } || over;
        // Each message is a new one, so it comes in anew.
        let key = id.with(n.since.to_bits());
        if ctx.try_get::<bool>(key.with("seen")).is_none() {
            ctx.set(key.with("seen"), true);
            ctx.set(key, Spring::new(0.0));
        }
        let t = ctx.animate_bool(key, on, Tuning::new(0.36, 0.78));
        if !on && t < 0.01 {
            self.note = None;
            return;
        }
        if on {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        let l = ctx.text.layout(&n.text, &TextStyle::new(13.5).weight(Weight::Medium));
        let size = vec2(l.size.x + 40.0 + if n.undo { 66.0 } else { 0.0 }, 42.0);
        let mut at = vec2(self.body.center().x, self.body.max.y - EDGE - 62.0 - 34.0 + 24.0 * (1.0 - t));
        if self.note_high {
            // Beside the window buttons, or to the left of them.
            at = vec2(at.x.min(self.body.max.x - 250.0 - size.x * 0.5).max(self.body.min.x + 14.0 + size.x * 0.5), self.body.min.y + 38.0 - 24.0 * (1.0 - t));
        }
        let r = Rect::from_center_size(at, size);
        let layer = ctx.layer(id, Order::Toast);
        // One without a button lets clicks through to what is below it.
        let block = if n.undo { r } else { Rect::from_min_size(r.min, Vec2::ZERO) };
        let h = ctx.interact(id.with("block"), block, Rect::EVERYTHING, layer, Sense::Hover);
        let mut g = Glass::new(r, Corner::Capsule, ctx.theme.thick).presence(t.clamp(0.0, 1.0));
        let surface = ctx.prepare_glass(id, &mut g, false).surface();
        let mut p = ctx.painter(layer, Rect::EVERYTHING);
        p.glass(&g);
        p.opacity = t.clamp(0.0, 1.0);
        p.text(vec2(r.min.x + 20.0, r.center().y - l.size.y * 0.5), &l, surface.text_color());
        if let Some(a) = ctx.access_node(id, rust_glass::accessibility::Role::Label, r, layer) {
            a.label(&n.text);
        }
        let mut inside = h.hovered;
        if n.undo {
            let mut ui = Ui::new(ctx, layer, id, r);
            (ui.surface, ui.opacity) = (surface, t.clamp(0.0, 1.0));
            let at = Rect::from_min_size(vec2(r.max.x - 72.0, r.min.y), vec2(64.0, r.height()));
            let b = ui.row_in_rect("undo", at, |ui| small_button(ui, id.with("undo"), "Undo", false));
            inside |= b.hovered;
            if b.clicked {
                self.undone = true;
                self.note = None;
                ctx.request_repaint();
            }
        }
        ctx.set(id.with("over"), inside);
    }
}

/// How much wider than usual tabs have to be for the longest name.
fn widest<'a>(ctx: &mut Context, names: impl Iterator<Item = &'a str>, size: f32, room: f32) -> f32 {
    names.map(|n| ctx.measure(n, size, Weight::Semibold).x).fold(0.0, |a: f32, w| a.max(w - room)).max(0.0).ceil()
}

/// How far a bar has come, or `None` while it is not there.
fn come(ctx: &mut Context, id: Id, on: bool) -> Option<f32> {
    let t = ctx.animate_bool(id.with("on"), on, if on { COME } else { GO }).clamp(0.0, 1.0);
    (on || t > 0.01).then_some(t)
}

/// What fades out does not react any more.
fn begin_fade(ctx: &mut Context, t: f32, on: bool) -> (f32, bool) {
    let old = (ctx.fade, ctx.ghost);
    ctx.fade *= t;
    ctx.ghost |= !on;
    old
}

/// Which edge of the round window the pointer is at: -1, 0 or 1 for x and y.
fn edge(body: Rect, p: Vec2) -> Option<(i8, i8)> {
    let c = body.center();
    let from = |p: f32, c: f32, half: f32| ((p - c).abs() - half, if p < c { -1 } else { 1 });
    let (dx, x) = from(p.x, c.x, body.width() * 0.5);
    let (dy, y) = from(p.y, c.y, body.height() * 0.5);
    // Beyond the middle of the round corner it counts from there.
    let (cx, cy) = (dx + RADIUS, dy + RADIUS);
    let corner = cx > 0.0 && cy > 0.0;
    let d = if corner { cx.hypot(cy) - RADIUS } else { dx.max(dy) };
    (-3.0..GRIP).contains(&d).then_some(match corner {
        true => (x, y),
        false if dx > dy => (x, 0),
        false => (0, y),
    })
}

fn read_place(t: &str) -> Option<WindowPlace> {
    let n: Vec<f32> = t.split(' ').filter_map(|n| n.parse().ok()).collect();
    let [x, y, w, h, zoomed] = n[..] else { return None };
    Some(WindowPlace { at: (x, y), size: (w, h), zoomed: zoomed == 1.0 })
}

/// Runs a [`GlassApp`] in the glass window.
pub(crate) struct Host<A> {
    pub app: Option<A>,
    pub shell: Shell,
    /// A picture that stands in for the desktop.
    pub wall: Option<image::RgbaImage>,
    check: Option<String>,
    /// For how many seconds that measures.
    lasts: f64,
    slowest: f32,
    frames: u32,
}

impl<A: GlassApp> Host<A> {
    pub fn new(folder: PathBuf, wall: Option<image::RgbaImage>, check: Option<String>) -> Self {
        let shell = Shell::new(folder, wall.is_some());
        let args: Vec<String> = std::env::args().collect();
        let lasts = args.iter().position(|a| a == "--seconds").and_then(|i| args.get(i + 1)?.parse().ok()).unwrap_or(6.0);
        Self { app: None, shell, wall, check, lasts, slowest: 0.0, frames: 0 }
    }

    fn settings(&mut self, ctx: &mut Context) {
        if A::OWN_SETTINGS {
            return;
        }
        let (Some(app), shell) = (&mut self.app, &mut self.shell) else { return };
        let mut open = shell.settings_open;
        let at = vec2(shell.body.max.x - 392.0, shell.body.min.y + 76.0);
        let mut page = shell.page;
        Window::new("Settings").pos(at).width(374.0).open(&mut open).show(ctx, |ui| {
            ui.spacing = 8.0;
            let w = ui.available_width();
            ui.add(Segmented::new(&mut page, &["General", "Glass"]).width(w));
            ui.space(8.0);
            // It scrolls if the window is too small for it.
            let room = shell.body.height() - 76.0 - 140.0;
            let height = Id::new(("settings height", page));
            let tall = ui.ctx.get::<f32>(height) > room;
            let mut content = |ui: &mut Ui| {
                let used = ui.scope(|ui| if page == 0 { app.settings(ui, shell) } else { shell.glass_settings(ui) }).1;
                ui.ctx.set(height, used.height());
            };
            if tall {
                ScrollArea::new().id("settings").height(room).fade(10.0, 18.0).show(ui, content);
            } else {
                content(ui);
            }
        });
        shell.page = page;
        shell.settings_open = open;
    }

    /// Writes how fast it runs into a file after some seconds, and ends.
    fn report(&mut self, ctx: &mut Context) {
        let Some(file) = &self.check else { return };
        ctx.request_repaint();
        self.frames += (ctx.time > 2.0) as u32;
        if ctx.time < self.lasts {
            return;
        }
        let s = &self.shell;
        let status = s.capture.as_ref().map(|c| c.inbox.lock().unwrap().status.clone()).unwrap_or_default();
        let text = format!(
            "desktop: {status}\nwindow: {:?} points, {} pixels per point\n\
             frames a second: {:.0}\nframe: ui {:.2} ms, encode {:.2} ms, graphics card {:?} ms\nslowest ui: {:.1} ms\n",
            ctx.screen.size(),
            ctx.pixels_per_point,
            self.frames as f64 / (ctx.time - 2.0),
            s.info.ui_ms,
            s.info.encode_ms,
            s.info.gpu.gpu_ms,
            self.slowest,
        );
        let _ = std::fs::write(file, text);
        self.check = None;
        ctx.host_commands.push(HostCommand::Close);
    }
}

impl<A: GlassApp> App for Host<A> {
    fn glass_region(&mut self, ctx: &Context, parts: &[[i32; 4]]) {
        if let Some(capture) = &self.shell.capture {
            capture.follow(ctx, parts);
        }
    }

    fn window_created(&mut self, window: &rust_glass::winit::window::Window) {
        if let Ok(h) = window.window_handle()
            && let RawWindowHandle::Win32(h) = h.as_raw()
        {
            self.shell.window = h.hwnd.get();
        }
    }

    fn setup(&mut self, ctx: &mut Context) {
        match self.wall.take() {
            Some(p) => {
                let (w, h) = p.dimensions();
                let image = ctx.add_live_image(w, h, p.into_raw());
                self.shell.desktop = Some(Desktop { image, w, h, at: (-230, -130) });
            }
            None if self.check.is_some() && std::env::args().any(|a| a == "--stand-in") => {
                // To measure while the screen is off and has no picture.
                if let Ok(p) = image::load_from_memory(include_bytes!("../art/wall.jpg")) {
                    let p = p.resize_exact(3360, 2100, image::imageops::FilterType::Triangle).to_rgba8();
                    let (w, h) = p.dimensions();
                    let image = ctx.add_live_image(w, h, p.into_raw());
                    self.shell.desktop = Some(Desktop { image, w, h, at: (0, 0) });
                }
            }
            None => self.shell.capture = Some(Capture::start(self.shell.window, ctx.waker())),
        }
        self.app = Some(A::new(ctx, &mut self.shell));
    }

    fn woken(&mut self) {
        if let Some(a) = &mut self.app {
            a.woken(&mut self.shell);
        }
    }

    fn file_dropped(&mut self, ctx: &mut Context, path: &Path) {
        if let Some(a) = &mut self.app {
            a.dropped(ctx, &mut self.shell, path);
            ctx.request_repaint();
        }
    }

    fn pasted_other(&mut self, ctx: &mut Context) {
        if let Some(a) = &mut self.app
            && let Some((size, pixels)) = win::copied_picture()
        {
            a.pasted(ctx, &mut self.shell, size, pixels);
            ctx.request_repaint();
        }
    }

    fn close_requested(&mut self, ctx: &mut Context) -> bool {
        ctx.request_repaint();
        self.app.as_mut().is_none_or(|a| a.may_close(ctx, &mut self.shell))
    }

    fn update(&mut self, ctx: &mut Context, info: &FrameInfo) {
        let start = Instant::now();
        let shell = &mut self.shell;
        shell.info = *info;
        shell.receive(ctx);
        ctx.theme.dark = shell.dark;
        ctx.theme.glass_tint = 0.2;
        // Plain glass buttons, tab bars and menus use these too.
        ctx.theme.regular = shell.tune.control();
        ctx.theme.clear = shell.tune.control();
        ctx.theme.thick = shell.tune.thick();
        shell.settle(ctx);
        shell.sheet(ctx);
        shell.tabs = None;
        if let Some(a) = &mut self.app {
            a.frame(ctx, shell);
        }
        (ctx.fade, ctx.ghost) = (1.0, false);
        if self.shell.buttons(ctx) && self.close_requested(ctx) {
            ctx.host_commands.push(HostCommand::Close);
        }
        self.settings(ctx);
        self.shell.toast(ctx);
        self.shell.typing = ctx.ime_area.is_some();
        if ctx.time > 1.5 {
            self.slowest = self.slowest.max(start.elapsed().as_secs_f32() * 1000.0);
        }
        self.report(ctx);
    }
}

/// The last part of `file`, so that no folder of the user ends up in the note
/// left after a panic. Both slash styles count.
fn base_name(file: &str) -> &str {
    file.rsplit(['/', '\\']).next().unwrap_or(file)
}

/// The short note written to `crash.txt` when the app panics: when it stopped
/// and where in the source, but never the payload, so no message of the user
/// and no name of the user is on disk.
fn crash_note(version: &str, at: u64, place: Option<(&str, u32, u32)>) -> String {
    match place {
        Some((file, line, column)) => {
            let file = base_name(file);
            format!("panic version={version} time={at} file={file} line={line} column={column}\n")
        }
        None => format!("panic version={version} time={at} file=unknown line=unknown column=unknown\n"),
    }
}

/// Starts the app. `icon` is a PNG file, `script` makes the pictures for
/// testing.
///
/// The exe understands:
/// - `--shots FOLDER`: runs `script` without a window, see [`crate::shots`].
///   With `--size 900x600` in a window of that size.
/// - `--check FILE`: runs for 6 seconds, or `--seconds 40`, writes how fast it was, and ends.
pub fn start<A: GlassApp>(icon: &[u8], script: fn(&mut Shots<A>) -> Result<(), String>) {
    let args: Vec<String> = std::env::args().collect();
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1).cloned());
    let folder = match place::settle(A::NAME) {
        Ok(f) => f,
        Err(e) => {
            win::error(A::NAME, &e);
            std::process::exit(1);
        }
    };
    if let Some(dir) = value("--shots") {
        let size = value("--size").and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        });
        std::process::exit(crate::shots::run(&dir, size.unwrap_or(A::SIZE), script));
    }
    let _ = std::fs::create_dir_all(&folder);
    let crash = folder.join("crash.txt");
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let place = p.location().map(|l| (l.file(), l.line(), l.column()));
        let _ = std::fs::write(&crash, crash_note(A::VERSION, at, place));
        usual(p);
    }));
    let check = value("--check");
    // A portable app and one that is installed may run side by side, and a
    // second start has to find the window of the right one, not a folder.
    let title = if place::portable() { format!("{} (portable)", A::NAME) } else { A::NAME.to_string() };
    // Kept open until the app ends.
    let mut _held = None;
    if check.is_none() {
        if place::portable() {
            match alone(&folder, &title) {
                Ok(Some(f)) => _held = Some(f),
                Ok(None) => return,
                Err(e) => {
                    win::error(&title, &e);
                    std::process::exit(1);
                }
            }
        } else if !win::only_one(&title) {
            return;
        }
    }
    if !A::opening(&folder) {
        return;
    }
    let icon = image::load_from_memory(icon).ok().map(|i| {
        let i = i.to_rgba8();
        rust_glass::WindowIcon { width: i.width(), height: i.height(), rgba: i.into_raw() }
    });
    let host = Host::<A>::new(folder, None, check);
    let options = Options {
        title: title.clone(),
        size: A::SIZE,
        min_size: A::LEAST,
        place: host.shell.place,
        low_power: false,
        frameless: true,
        icon,
        ..Default::default()
    };
    if let Err(e) = run(options, host) {
        win::error(&title, &e);
        std::process::exit(1);
    }
}

/// Takes the data of a portable app. `None`: it runs already, and its window is
/// shown. That one may still be starting or ending, so this waits a little.
fn alone(data: &Path, title: &str) -> Result<Option<std::fs::File>, String> {
    for _ in 0..20 {
        if let Some(f) = place::take(data)? {
            return Ok(Some(f));
        }
        if win::bring(title) {
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err(format!("Another copy of this app is already using its data in\n{}\n\nClose that copy first. It may be open for another user of this PC.", data.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_of_the_sheet() {
        let b = rect(22.0, 22.0, 1000.0, 600.0);
        assert_eq!(edge(b, vec2(500.0, 300.0)), None);
        assert_eq!(edge(b, vec2(20.0, 300.0)), Some((-1, 0)));
        assert_eq!(edge(b, vec2(500.0, 624.0)), Some((0, 1)));
        // The corner itself lies outside of the round shape.
        assert_eq!(edge(b, vec2(1021.0, 621.0)), None);
        assert_eq!(edge(b, vec2(1013.0, 613.0)), Some((1, 1)));
        assert_eq!(read_place("1 2 3 4 1").unwrap().size, (3.0, 4.0));
        assert!(read_place("nothing").is_none());
    }

    #[test]
    fn the_crash_note_keeps_the_place_and_drops_the_payload() {
        let note = crash_note("1.2.3", 1_700_000_000, Some(("src\\win\\mod.rs", 42, 7)));
        assert_eq!(note, "panic version=1.2.3 time=1700000000 file=mod.rs line=42 column=7\n");
        let note = crash_note("1.2.3", 1_700_000_000, Some(("/home/me/app/src/shell.rs", 7, 1)));
        assert_eq!(note, "panic version=1.2.3 time=1700000000 file=shell.rs line=7 column=1\n");
        // A name with no folder stays as it is.
        let note = crash_note("1.2.3", 0, Some(("shell.rs", 1, 2)));
        assert_eq!(note, "panic version=1.2.3 time=0 file=shell.rs line=1 column=2\n");
        // A panic with no place still says when it happened.
        let note = crash_note("1.2.3", 1_700_000_000, None);
        assert_eq!(note, "panic version=1.2.3 time=1700000000 file=unknown line=unknown column=unknown\n");
    }
}
