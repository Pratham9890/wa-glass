//! A window that floats inside a larger one. The real window covers the
//! desktop, is see-through and never moves, so what the app draws moves in
//! the same frame as everything else it shows. Only the part around it takes
//! the mouse; the rest belongs to the windows below.

use std::time::Instant;

use winit::window::Window;

use crate::context::{WindowPlace, WindowShape};
use crate::gpu::Place;

pub(crate) struct Float {
    /// Top left of what the app draws, in the real window. All in pixels.
    pub at: (i32, i32),
    pub size: (u32, u32),
    pub window: (u32, u32),
    /// How the pointer holds it while it is dragged.
    grab: Option<Grab>,
    /// Where it belongs when it does not fill the desktop.
    home: Spot,
    /// It fills the desktop.
    pub zoomed: bool,
    /// Where it comes from while it grows or shrinks, and since when.
    from: Option<(Spot, Instant)>,
    least: (i32, i32),
    ppp: f32,
    /// The part of the real window that is in use, as set last.
    region: Option<Region>,
    /// It covers the desktop and is see-through where nothing is drawn.
    pub side: bool,
    /// Where something was drawn in the last frames of side mode.
    lately: std::collections::VecDeque<Vec<Spot>>,
}

/// Left, top, width and height.
type Spot = [i32; 4];

#[derive(Clone, Copy)]
enum Grab {
    /// Where the pointer is in it.
    Move(f32, f32),
    /// The sides that move, where the pointer was, and what it was like then.
    Edge((i8, i8), (f32, f32), Spot),
}

#[derive(Clone, PartialEq)]
enum Region {
    All((u32, u32)),
    Parts(Vec<Spot>),
    Part { at: (i32, i32), size: (u32, u32) },
}

/// Seconds it takes to fill the desktop.
const GROW: f32 = 0.26;
/// How far it may go beyond the desktop, in points. Only its shadow is there.
const OVER: f32 = 12.0;

impl Float {
    /// Where it was the last time, or in the middle.
    pub fn new(place: Option<WindowPlace>, size: (f32, f32), window: (u32, u32), ppp: f32) -> Self {
        let px = |v: f32| (v * ppp).round() as i32;
        let (w, h) = (window.0 as i32, window.1 as i32);
        let over = px(OVER);
        let home = match place {
            Some(p) => {
                let size = (px(p.size.0).min(w), px(p.size.1).min(h));
                let fit = |v: f32, most: i32| px(v).clamp(-over, (most + over).max(-over));
                [fit(p.at.0, w - size.0), fit(p.at.1, h - size.1), size.0, size.1]
            }
            None => {
                let size = (px(size.0).min(w), px(size.1).min(h));
                [(w - size.0) / 2, (h - size.1) / 2, size.0, size.1]
            }
        };
        let zoomed = place.is_some_and(|p| p.zoomed);
        let (at, size) = ((0, 0), window);
        Self { at, size, window, grab: None, home, zoomed, from: None, least: (1, 1), ppp, region: None, side: false, lately: Default::default() }
    }

    /// Where it belongs, in points.
    pub fn told(&self) -> WindowPlace {
        let [x, y, w, h] = self.home.map(|v| v as f32 / self.ppp);
        WindowPlace { at: (x, y), size: (w, h), zoomed: self.zoomed }
    }

    /// Takes hold of it at `p`, a place in what the app draws.
    pub fn hold(&mut self, p: (f32, f32)) {
        self.grab = Some(Grab::Move(p.0, p.1));
    }

    /// Takes hold of a side or corner.
    pub fn hold_edge(&mut self, p: (f32, f32), sides: (i8, i8)) {
        let p = (p.0 + self.at.0 as f32, p.1 + self.at.1 as f32);
        self.grab = Some(Grab::Edge(sides, p, self.now()));
    }

    pub fn let_go(&mut self) {
        self.grab = None;
    }

    /// Fills the desktop, or goes back.
    pub fn zoom(&mut self) {
        self.from = Some((self.now(), Instant::now()));
        self.zoomed = !self.zoomed;
        self.grab = None;
    }

    /// The width it has when it stops growing, in points.
    pub fn goal(&self) -> f32 {
        self.goes()[2] as f32 / self.ppp
    }

    fn goes(&self) -> Spot {
        let (w, h) = (self.window.0 as i32, self.window.1 as i32);
        let over = (OVER * self.ppp) as i32;
        if self.side {
            return [0, 0, w, h];
        }
        match self.zoomed {
            true => [-over, -over, w + 2 * over, h + 2 * over],
            false => {
                let [x, y, wide, high] = self.home;
                [x, y, wide.min(w + 2 * over), high.min(h + 2 * over)]
            }
        }
    }

    fn now(&self) -> Spot {
        [self.at.0, self.at.1, self.size.0 as i32, self.size.1 as i32]
    }

    /// Moves it with the pointer, given in the real window.
    pub fn drag_to(&mut self, p: (f32, f32)) {
        let (w, h) = (self.window.0 as i32, self.window.1 as i32);
        match self.grab {
            None => {}
            Some(Grab::Move(x, y)) => {
                let (mut x, mut y) = (x, y);
                if self.zoomed {
                    let far = (p.0 - x - self.at.0 as f32).hypot(p.1 - y - self.at.1 as f32);
                    if far < 6.0 * self.ppp {
                        return;
                    }
                    // It gets its own size back, under the pointer.
                    self.zoom();
                    x *= self.home[2] as f32 / self.size.0 as f32;
                    y *= self.home[3] as f32 / self.size.1 as f32;
                    self.grab = Some(Grab::Move(x, y));
                }
                // A part always stays in reach.
                let keep = 160;
                let at = ((p.0 - x).round() as i32, (p.1 - y).round() as i32);
                self.home[0] = at.0.clamp(keep - self.home[2], w - keep);
                self.home[1] = at.1.clamp(-40, h - keep);
            }
            Some(Grab::Edge(sides, start, was)) => {
                let over = (OVER * self.ppp) as i32;
                let side = |side: i8, d: f32, at: i32, size: i32, least: i32, most: i32| {
                    let d = d.round() as i32;
                    match side {
                        0 => (at, size),
                        1.. => (at, (size + d).min(most + over - at).max(least)),
                        _ => {
                            let to = (at + d).max(-over).min(at + size - least);
                            (to, at + size - to)
                        }
                    }
                };
                let (x, w) = side(sides.0, p.0 - start.0, was[0], was[2], self.least.0, w);
                let (y, h) = side(sides.1, p.1 - start.1, was[1], was[3], self.least.1, h);
                (self.home, self.zoomed, self.from) = ([x, y, w, h], false, None);
            }
        }
    }

    /// Moves it to where the pointer is right now, which is later than the
    /// last event, and works out where it is in this frame. `origin` is the
    /// real window on the desktop. Returns `true` while it moves by itself.
    pub fn follow(&mut self, origin: (i32, i32), window: (u32, u32), least: (f32, f32), ppp: f32) -> bool {
        if ppp != self.ppp {
            self.home = self.home.map(|v| (v as f32 * ppp / self.ppp).round() as i32);
            self.ppp = ppp;
        }
        self.window = window;
        self.least = ((least.0 * ppp) as i32, (least.1 * ppp) as i32);
        if self.grab.is_some()
            && let Some(p) = pointer()
        {
            self.drag_to(((p.0 - origin.0) as f32, (p.1 - origin.1) as f32));
        }
        let mut to = self.goes();
        let mut moves = false;
        if let Some((from, since)) = self.from {
            let t = since.elapsed().as_secs_f32() / GROW;
            moves = t < 1.0;
            if moves {
                let k = 1.0 - (1.0 - t).powi(3);
                to = std::array::from_fn(|i| (from[i] as f32 + (to[i] - from[i]) as f32 * k).round() as i32);
            } else {
                self.from = None;
            }
        }
        (self.at, self.size) = ((to[0], to[1]), (to[2].max(1) as u32, to[3].max(1) as u32));
        moves
    }

    pub fn place(&self, shape: &WindowShape, ppp: f32) -> Option<Place> {
        let r = shape.rect;
        let (radius, power) = shape.corner.resolve(r.size());
        Some(Place {
            window: [self.window.0 as f32, self.window.1 as f32],
            at: [self.at.0 as f32, self.at.1 as f32],
            size: [self.size.0 as f32, self.size.1 as f32],
            radius: [radius.x * ppp, radius.y * ppp],
            body: [r.min.x * ppp, r.min.y * ppp, r.max.x * ppp, r.max.y * ppp],
            power,
            shadow: shape.shadow,
            soft: shape.shadow_radius * ppp,
            drop: shape.shadow_y * ppp,
            desk: [0.0; 4],
        })
    }

    /// It covers the desktop now, or is a window again. At once: what is
    /// drawn stays where it is.
    pub fn set_side(&mut self, on: bool) {
        (self.side, self.grab, self.from) = (on, None, None);
        self.lately.clear();
    }

    /// Like [`Self::shape_window`], in side mode: only `parts` take the mouse.
    pub fn shape_parts(&mut self, window: &Window, parts: Vec<Spot>, moves: bool) {
        // A new outline may show before the picture that belongs to it, so it
        // is a little larger, and never smaller than some frames ago.
        let (room, grid) = if moves { (48.0, 32) } else { (20.0, 1) };
        let room = (room * self.ppp) as i32;
        if !moves {
            self.lately.clear();
        }
        self.lately.push_front(parts);
        self.lately.truncate(8);
        let (w, h) = (self.window.0 as i32, self.window.1 as i32);
        let mut all: Vec<Spot> = Vec::new();
        for &[x, y, wide, high] in self.lately.iter().flatten() {
            let from = |v: i32| (v - room).max(0) / grid * grid;
            let to = |v: i32, most: i32| (v + room + grid - 1) / grid * grid.min(most).max(1);
            let (x0, y0) = (from(x), from(y));
            let r = [x0, y0, to(x + wide, w).min(w) - x0, to(y + high, h).min(h) - y0];
            if r[2] > 0 && r[3] > 0 && !all.iter().any(|a| a[0] <= r[0] && a[1] <= r[1] && a[0] + a[2] >= r[0] + r[2] && a[1] + a[3] >= r[1] + r[3]) {
                all.push(r);
            }
        }
        all.sort_unstable();
        let want = Region::Parts(all);
        if self.region.as_ref() != Some(&want) {
            if let Region::Parts(all) = &want {
                set_regions(window, all);
            }
            self.region = Some(want);
        }
    }

    /// Lets the mouse through everywhere else. While it moves the whole window
    /// is in use, as Windows may show a new outline before the new picture.
    pub fn shape_window(&mut self, window: &Window) {
        let want = match self.grab.is_some() || self.from.is_some() {
            true => Region::All(self.window),
            false => Region::Part { at: self.at, size: self.size },
        };
        if self.region.as_ref() != Some(&want) {
            self.region = Some(want.clone());
            let (x, y, w, h) = match want {
                Region::Parts(_) => return,
                Region::All((w, h)) => (0, 0, w as i32, h as i32),
                Region::Part { at, size } => (at.0, at.1, size.0 as i32, size.1 as i32),
            };
            set_region(window, x, y, w, h);
        }
    }
}

#[cfg(target_os = "windows")]
mod sys {
    use windows::Win32::Foundation::{BOOL, HWND, POINT};
    use windows::Win32::Graphics::Gdi::{
        CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, GetMonitorInfoW, RGN_OR, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow,
        SetWindowRgn,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, IsIconic, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, ShowWindow,
    };
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use winit::window::Window;

    fn hwnd(window: &Window) -> Option<HWND> {
        match window.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as _)),
            _ => None,
        }
    }

    pub fn pointer() -> Option<(i32, i32)> {
        let mut p = POINT::default();
        // SAFETY: `p` is a valid place for the result.
        unsafe { GetCursorPos(&mut p) }.ok()?;
        Some((p.x, p.y))
    }

    pub fn set_region(window: &Window, x: i32, y: i32, w: i32, h: i32) {
        let Some(hwnd) = hwnd(window) else { return };
        // Rounded a little, also when it is the whole window: programs that
        // stop drawing when covered only look at plain rectangles.
        // SAFETY: the window belongs to this thread and takes over the region.
        unsafe {
            let region = CreateRoundRectRgn(x, y, x + w + 1, y + h + 1, 8, 8);
            SetWindowRgn(hwnd, region, BOOL(0));
        }
    }

    /// Only these parts of the window are there.
    pub fn set_regions(window: &Window, parts: &[[i32; 4]]) {
        let Some(hwnd) = hwnd(window) else { return };
        // SAFETY: the window belongs to this thread and takes over the region,
        // the others are freed here.
        unsafe {
            let all = CreateRectRgn(0, 0, 0, 0);
            for &[x, y, w, h] in parts {
                let one = CreateRectRgn(x, y, x + w, y + h);
                CombineRgn(all, all, one, RGN_OR);
                let _ = DeleteObject(one);
            }
            SetWindowRgn(hwnd, all, BOOL(0));
        }
    }

    /// Minimized no more, but the keyboard stays with the other window.
    pub fn show_quietly(window: &Window) {
        let Some(hwnd) = hwnd(window) else { return };
        // SAFETY: the window belongs to this thread.
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
        }
    }

    /// Lays the window over the desktop, without the taskbar.
    pub fn cover_desktop(window: &Window) {
        let Some(hwnd) = hwnd(window) else { return };
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: the window belongs to this thread and `info` has its size set.
        unsafe {
            if IsIconic(hwnd).as_bool()
                || !GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY), &mut info).as_bool()
            {
                return;
            }
            let r = info.rcWork;
            // One row less, so Windows never takes it for a full screen game.
            let (w, h) = (r.right - r.left, r.bottom - r.top - 1);
            let _ = SetWindowPos(hwnd, HWND::default(), r.left, r.top, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod sys {
    use winit::window::Window;

    pub fn pointer() -> Option<(i32, i32)> {
        None
    }
    pub fn set_region(_: &Window, _: i32, _: i32, _: i32, _: i32) {}
    pub fn set_regions(_: &Window, _: &[[i32; 4]]) {}
    pub fn cover_desktop(_: &Window) {}
    pub fn show_quietly(_: &Window) {}
}

pub(crate) use sys::{cover_desktop, show_quietly};
pub(crate) use sys::pointer;
use sys::{set_region, set_regions};
