//! Live picture of the desktop behind the window.
//!
//! The window hides itself from capture, so what Windows hands over is the
//! desktop without it. The whole monitor is kept, which lets the window move
//! without waiting for a new picture. Only the parts that changed are sent on.
//!
//! Windows hands over what lies in front of the window as well. That is not
//! behind the glass, so those parts stay as they were before it came.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rust_glass::context::Waker;
use windows::Win32::Foundation::{HMODULE, HWND, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    GW_HWNDPREV, GetClassNameW, GetForegroundWindow, GetShellWindow, GetWindow, GetWindowLongW, GWL_STYLE, WS_CAPTION, GetWindowRect, GWL_EXSTYLE, IsIconic, IsWindowVisible,
    WS_EX_LAYERED, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
};
use windows::core::{Interface, Result};

/// A picture of the whole monitor, in RGBA order.
pub struct Full {
    pub w: u32,
    pub h: u32,
    /// Top left of the monitor on the desktop, in pixels.
    pub at: (i32, i32),
    pub rgba: Vec<u8>,
}

/// New pixels for one part of it.
pub struct Patch {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

#[derive(Default)]
pub struct Inbox {
    /// Visible glass and sampling margin, in desktop pixels, when stationary.
    pub region: Option<RECT>,
    pub full: Option<Full>,
    pub patches: Vec<Patch>,
    pub status: String,
    /// Desktop changes received so far.
    pub updates: u64,
}

pub struct Capture {
    pub inbox: Arc<Mutex<Inbox>>,
    paused: Arc<AtomicBool>,
    hwnd: isize,
}

impl Capture {
    pub fn follow(&self, ctx: &rust_glass::context::Context, parts: &[[i32; 4]]) {
        let region = if ctx.window_side && !ctx.wants_repaint() {
            let (x, y) = ctx.window_pos;
            let pad = (128.0 * ctx.pixels_per_point).ceil() as i32;
            parts.iter().copied().map(|[l, t, w, h]| RECT {
                left: x + l - pad, top: y + t - pad, right: x + l + w + pad, bottom: y + t + h + pad,
            }).reduce(|a, b| RECT {
                left: a.left.min(b.left), top: a.top.min(b.top),
                right: a.right.max(b.right), bottom: a.bottom.max(b.bottom),
            })
        } else {
            None
        };
        self.inbox.lock().unwrap().region = region;
    }

    pub fn start(hwnd: isize, waker: Option<Waker>) -> Self {
        let inbox = Arc::new(Mutex::new(Inbox { status: "starting".into(), ..Default::default() }));
        let paused = Arc::new(AtomicBool::new(false));
        let me = Self { inbox: inbox.clone(), paused: paused.clone(), hwnd };
        if !me.hide_from_capture(true) {
            inbox.lock().unwrap().status = "this Windows version cannot hide the window from capture".into();
            return me;
        }
        std::thread::spawn(move || {
            let mut last = Last::default();
            loop {
                // Keep tracking fullscreen changes even with a frozen background.
                if obscured(HWND(hwnd as _)) || paused.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(100));
                    continue;
                }
                if let Err(e) = session(HWND(hwnd as _), &inbox, &paused, waker.as_ref(), &mut last) {
                    inbox.lock().unwrap().status = format!("waiting for the desktop: {}", e.message());
                    if let Some(w) = &waker {
                        w.wake();
                    }
                    std::thread::sleep(Duration::from_millis(400));
                }
            }
        });
        me
    }

    /// Holds the last picture and lets screenshots see the window, or goes
    /// back to live.
    pub fn freeze(&self, on: bool) {
        if on {
            self.paused.store(true, Ordering::Relaxed);
            // The thread gives up its session within one wait.
            std::thread::sleep(Duration::from_millis(70));
            self.hide_from_capture(false);
        } else {
            self.hide_from_capture(true);
            std::thread::sleep(Duration::from_millis(50));
            self.paused.store(false, Ordering::Relaxed);
        }
    }

    fn hide_from_capture(&self, on: bool) -> bool {
        let how = if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
        // SAFETY: the window belongs to this process and lives as long as it.
        unsafe { SetWindowDisplayAffinity(HWND(self.hwnd as _), how) }.is_ok()
    }
}

/// The output that shows `monitor`, with the graphics card it is plugged into.
fn find_output(monitor: HMONITOR) -> Result<(IDXGIAdapter1, IDXGIOutput1, RECT)> {
    // SAFETY: plain COM calls, every interface is owned here.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        let mut a = 0;
        while let Ok(adapter) = factory.EnumAdapters1(a) {
            let mut o = 0;
            while let Ok(output) = adapter.EnumOutputs(o) {
                let desc = output.GetDesc()?;
                if desc.Monitor == monitor {
                    return Ok((adapter, output.cast()?, desc.DesktopCoordinates));
                }
                o += 1;
            }
            a += 1;
        }
    }
    Err(DXGI_ERROR_NOT_FOUND.into())
}

// The existing desktop capture thread samples the foreground window. There is
// no polling timer on the UI thread and no enumeration of running programs.
static AUTO: AtomicBool = AtomicBool::new(false);
static FULLSCREEN: AtomicBool = AtomicBool::new(false);

pub fn automatic_game_mode(on: bool) {
    AUTO.store(on, Ordering::Relaxed);
}

pub fn gaming() -> bool {
    AUTO.load(Ordering::Relaxed) && FULLSCREEN.load(Ordering::Relaxed)
}

// Only suspend the desktop feed. The connection, tray and call handlers
// must still be able to wake the application.
fn obscured(hwnd: HWND) -> bool {
    // SAFETY: Windows validates both handles. Failed queries keep capture on.
    unsafe {
        let hidden = IsIconic(hwnd).as_bool() || !IsWindowVisible(hwnd).as_bool();
        let overlay = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
        // Keep the previous foreground app while typing in the overlay. The
        // capture worker rechecks its bounds and visibility on each sample.
        thread_local! { static PREVIOUS: std::cell::Cell<HWND> = const { std::cell::Cell::new(HWND(std::ptr::null_mut())) }; }
        let mut front = GetForegroundWindow();
        if front != hwnd {
            PREVIOUS.set(front);
        } else if overlay && AUTO.load(Ordering::Relaxed) {
            front = PREVIOUS.get();
        }
        if front == hwnd || front.0.is_null() || front == GetShellWindow()
            || GetWindowLongW(front, GWL_EXSTYLE) as u32 & (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) != 0
            || !IsWindowVisible(front).as_bool() || IsIconic(front).as_bool()
        {
            FULLSCREEN.store(false, Ordering::Relaxed);
            return hidden;
        }
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut r = RECT::default();
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let covers_screen = GetMonitorInfoW(monitor, &mut info).as_bool() && GetWindowRect(front, &mut r).is_ok()
            && covers(r, info.rcMonitor);
        // Maximized windows can extend past the work area with taskbar auto-hide.
        let full = covers_screen && GetWindowLongW(front, GWL_STYLE) as u32 & WS_CAPTION.0 != WS_CAPTION.0;
        FULLSCREEN.store(full, Ordering::Relaxed);
        hidden || (!overlay && covers_screen)
    }
}

fn covers(r: RECT, screen: RECT) -> bool {
    r.left <= screen.left && r.top <= screen.top && r.right >= screen.right && r.bottom >= screen.bottom
}

fn clipped(r: RECT, limit: RECT) -> Option<RECT> {
    let part = RECT {
        left: r.left.max(limit.left), top: r.top.max(limit.top),
        right: r.right.min(limit.right), bottom: r.bottom.min(limit.bottom),
    };
    (part.left < part.right && part.top < part.bottom).then_some(part)
}

/// The shadow of a window reaches about this far, in pixels.
const SHADOW: i32 = 24;

/// Where other windows lie in front of this one, on the desktop.
fn in_front(hwnd: HWND) -> Vec<RECT> {
    let mut all = Vec::new();
    // SAFETY: Windows validates the handles. A window that is gone meanwhile
    // only ends the walk or has no place.
    unsafe {
        let mut own = RECT::default();
        if GetWindowRect(hwnd, &mut own).is_err() {
            return all;
        }
        let mut next = GetWindow(hwnd, GW_HWNDPREV);
        // The order can change on the way, so it does not walk forever.
        for _ in 0..2_000 {
            let Ok(w) = next else { break };
            if w.0.is_null() {
                break;
            }
            next = GetWindow(w, GW_HWNDPREV);
            if !IsWindowVisible(w).as_bool() || IsIconic(w).as_bool() || GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0 {
                continue;
            }
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(w, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, size_of::<u32>() as u32);
            if cloaked != 0 {
                continue;
            }
            // Without the invisible border that is there to be pulled at.
            let mut r = RECT::default();
            if DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut _, size_of::<RECT>() as u32).is_err() && GetWindowRect(w, &mut r).is_err() {
                continue;
            }
            // Overlays of games and recorders lie over everything and are clear.
            let clear = GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_LAYERED.0 != 0 && covers(r, own);
            if r.right - r.left < 2 || r.bottom - r.top < 2 || clear || taskbar(w) {
                continue;
            }
            all.push(RECT { left: r.left - SHADOW, top: r.top - SHADOW, right: r.right + SHADOW, bottom: r.bottom + SHADOW });
        }
    }
    all
}

/// It is always in front, and part of the desktop.
fn taskbar(w: HWND) -> bool {
    let mut name = [0u16; 32];
    // SAFETY: the buffer lives through the call.
    let n = unsafe { GetClassNameW(w, &mut name) }.max(0) as usize;
    matches!(String::from_utf16_lossy(&name[..n]).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

/// What is left of some parts without the others.
fn without(parts: Vec<RECT>, holes: &[RECT]) -> Vec<RECT> {
    holes.iter().fold(parts, |parts, h| {
        let mut out = Vec::with_capacity(parts.len() + 3);
        for r in parts {
            let Some(c) = clipped(r, *h) else {
                out.push(r);
                continue;
            };
            let around = [
                RECT { bottom: c.top, ..r },
                RECT { top: c.bottom, ..r },
                RECT { top: c.top, bottom: c.bottom, right: c.left, ..r },
                RECT { top: c.top, bottom: c.bottom, left: c.right, ..r },
            ];
            out.extend(around.into_iter().filter(|r| r.left < r.right && r.top < r.bottom));
        }
        out
    })
}

/// Nobody knows what is behind a window that was there first. The row goes on
/// from both sides until they meet.
fn guess(rgba: &mut [u8], w: usize, hole: &RECT) {
    let (x0, x1) = (hole.left as usize, hole.right as usize);
    for y in hole.top as usize..hole.bottom as usize {
        let row = &mut rgba[y * w * 4..(y + 1) * w * 4];
        let pixel = |row: &[u8], x: usize| [row[x * 4], row[x * 4 + 1], row[x * 4 + 2], row[x * 4 + 3]];
        let left = x0.checked_sub(1).map(|x| pixel(row, x));
        let right = (x1 < w).then(|| pixel(row, x1));
        let (Some(a), Some(b)) = (left.or(right), right.or(left)) else { continue };
        let mid = (x0 + x1) / 2;
        for x in x0..x1 {
            row[x * 4..x * 4 + 4].copy_from_slice(if x < mid { &a } else { &b });
        }
    }
}

/// The last picture of a monitor, for the next time it is looked at.
#[derive(Default)]
struct Last {
    at: (i32, i32),
    size: (u32, u32),
    pixels: Vec<u8>,
}

/// Captures one monitor until the window moves to another, capture is paused
/// or Windows ends it, for example at a resolution change.
fn session(hwnd: HWND, inbox: &Mutex<Inbox>, paused: &AtomicBool, waker: Option<&Waker>, last: &mut Last) -> Result<()> {
    // SAFETY: COM calls on interfaces owned by this function. The mapped
    // memory is read only between Map and Unmap and within its row pitch.
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let (adapter, output, area) = find_output(monitor)?;
        let mut device: Option<ID3D11Device> = None;
        let mut context: Option<ID3D11DeviceContext> = None;
        D3D11CreateDevice(
            &adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
        let (Some(device), Some(context)) = (device, context) else {
            return Err(DXGI_ERROR_NOT_FOUND.into());
        };
        let dup = output.DuplicateOutput(&device)?;
        let (w, h) = ((area.right - area.left) as u32, (area.bottom - area.top) as u32);
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut staging: Option<ID3D11Texture2D> = None;
        device.CreateTexture2D(&desc, None, Some(&mut staging))?;
        let Some(staging) = staging else { return Err(DXGI_ERROR_NOT_FOUND.into()) };

        // The last picture, to drop changes that are none. Windows reports the
        // area of this window as changed each time it draws.
        // It outlives this session, for what is behind other windows.
        let known = last.at == (area.left, area.top) && last.size == (w, h);
        if !known {
            // It only counts once there is a picture.
            *last = Last { at: (area.left, area.top), size: (0, 0), pixels: vec![0u8; (w * h * 4) as usize] };
        }
        let shown = &mut last.pixels;
        // What was in front at the last picture, and what was left out of it.
        let (mut before, mut left_out) = (Vec::new(), Vec::new());
        let mut first = true;
        let mut previous = full_rect(w, h);
        let mut wait = Duration::ZERO;
        loop {
            std::thread::sleep(wait);
            if paused.load(Ordering::Relaxed) || obscured(hwnd)
                || MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) != monitor
            {
                return Ok(());
            }
            let (busy, region) = {
                let i = inbox.lock().unwrap();
                (i.full.is_some() || !i.patches.is_empty(), i.region)
            };
            if busy {
                // Windows keeps adding up what changed in the meantime.
                std::thread::sleep(Duration::from_millis(4));
                continue;
            }
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut resource: Option<IDXGIResource> = None;
            match dup.AcquireNextFrame(50, &mut info, &mut resource) {
                Ok(()) => {}
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => continue,
                Err(e) => return Err(e),
            }
            // Only the pointer moved.
            if info.LastPresentTime == 0 {
                dup.ReleaseFrame()?;
                continue;
            }
            // A game may change every pixel, even when only the notch is
            // visible. Clip before GPU readback. Refresh newly exposed areas
            // even if Windows has no new damage there.
            let screen = full_rect(w, h);
            let limit = if first { screen } else {
                region.and_then(|r| clipped(r, area)).map_or(screen, |r| RECT {
                    left: r.left - area.left, top: r.top - area.top,
                    right: r.right - area.left, bottom: r.bottom - area.top,
                })
            };
            // A window that moves may be drawn at its last place or at its new one.
            let here = |r: RECT| clipped(RECT { left: r.left - area.left, top: r.top - area.top, right: r.right - area.left, bottom: r.bottom - area.top }, screen);
            let now: Vec<RECT> = in_front(hwnd).into_iter().filter_map(here).collect();
            let mut front = now.clone();
            front.extend(before.iter().filter(|r| !now.contains(r)));
            before = now;
            let mut rects = if first || !covers(previous, limit) {
                vec![limit]
            } else {
                let mut changes = changed_rects(&dup, &info, w, h);
                changes.retain_mut(|r| {
                    let Some(part) = clipped(*r, limit) else { return false };
                    *r = part;
                    true
                });
                changes
            };
            previous = limit;
            if !first {
                // Where one went away the desktop is looked at again.
                if left_out != front {
                    rects.extend(left_out.iter().filter_map(|r| clipped(*r, limit)));
                }
                rects = without(rects, &front);
            }
            left_out = front;
            if let Some(res) = &resource {
                let tex: ID3D11Texture2D = res.cast()?;
                for r in &rects {
                    let from = D3D11_BOX {
                        left: r.left as u32,
                        top: r.top as u32,
                        front: 0,
                        right: r.right as u32,
                        bottom: r.bottom as u32,
                        back: 1,
                    };
                    context.CopySubresourceRegion(
                        &staging,
                        0,
                        r.left as u32,
                        r.top as u32,
                        0,
                        &tex,
                        0,
                        Some(&from),
                    );
                }
            }
            drop(resource);
            dup.ReleaseFrame()?;
            if rects.is_empty() {
                continue;
            }

            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            let pitch = map.RowPitch as usize;
            let pixels = std::slice::from_raw_parts(map.pData as *const u8, pitch * h as usize);
            let mut full = None;
            let mut patches = Vec::new();
            if first {
                let row = w as usize * 4;
                for part in without(vec![screen], if known { &left_out } else { &[] }) {
                    let (x0, x1) = (part.left as usize * 4, part.right as usize * 4);
                    for y in part.top as usize..part.bottom as usize {
                        shown[y * row + x0..y * row + x1].copy_from_slice(&pixels[y * pitch + x0..y * pitch + x1]);
                    }
                }
                if !known {
                    left_out.iter().for_each(|r| guess(shown, w as usize, r));
                }
                last.size = (w, h);
                let mut rgba = vec![0u8; shown.len()];
                to_rgba(shown, &mut rgba);
                full = Some(Full { w, h, at: (area.left, area.top), rgba });
            } else {
                for r in &rects {
                    patches.extend(changed_part(pixels, pitch, shown, w as usize, r));
                }
            }
            context.Unmap(&staging, 0);

            // Windows also reports a change each time this window draws. Look
            // less often while that is all there is.
            let changed = full.is_some() || !patches.is_empty();
            wait = Duration::from_millis(if gaming() { 64 } else if changed { 4 } else { 14 });
            if changed {
                let mut i = inbox.lock().unwrap();
                if first {
                    i.status = format!("live, {w} x {h}");
                }
                i.full = full;
                i.patches = patches;
                i.updates += 1;
                drop(i);
                first = false;
                if let Some(w) = waker {
                    w.wake();
                }
            }
        }
    }
}

fn full_rect(w: u32, h: u32) -> RECT {
    RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fullscreen_quiet_follows_the_setting_and_resets_on_exit() {
        FULLSCREEN.store(true, Ordering::Relaxed);
        automatic_game_mode(false);
        assert!(!gaming());
        automatic_game_mode(true);
        assert!(gaming());
        FULLSCREEN.store(false, Ordering::Relaxed);
        assert!(!gaming());
        automatic_game_mode(false);
    }

    #[test]
    fn what_lies_in_front_is_left_out() {
        let screen = full_rect(100, 80);
        let size = |all: &[RECT]| all.iter().map(|r| (r.right - r.left) * (r.bottom - r.top)).sum::<i32>();
        let hole = RECT { left: 20, top: 10, right: 60, bottom: 30 };
        let rest = without(vec![screen], &[hole]);
        assert_eq!(size(&rest), 100 * 80 - 40 * 20);
        assert!(rest.iter().all(|r| clipped(*r, hole).is_none()));
        // Two that overlap are not counted twice, and one beside changes nothing.
        let other = RECT { left: 50, top: 20, right: 120, bottom: 40 };
        let rest = without(vec![screen], &[hole, other]);
        assert_eq!(size(&rest), 100 * 80 - 40 * 20 - 50 * 20 + 10 * 10);
        assert!(without(vec![hole], &[screen]).is_empty());
        assert_eq!(without(vec![hole], &[RECT { left: 60, top: 0, right: 90, bottom: 80 }]), [hole]);
    }

    #[test]
    fn behind_an_unknown_window_the_desktop_goes_on() {
        // One row: red, three hidden, blue.
        let mut row = [[255, 0, 0, 255], [9; 4], [9; 4], [9; 4], [0, 0, 255, 255]].concat();
        guess(&mut row, 5, &RECT { left: 1, top: 0, right: 4, bottom: 1 });
        assert_eq!(row[4..8], [255, 0, 0, 255]);
        assert_eq!(row[12..16], [0, 0, 255, 255]);
        // Up to the edge of the screen there is only one side.
        guess(&mut row, 5, &RECT { left: 3, top: 0, right: 5, bottom: 1 });
        assert_eq!(row[16..20], row[8..12]);
    }

    #[test]
    fn notch_limits_readback_and_expanding_refreshes_the_desktop() {
        let screen = full_rect(2560, 1440);
        let notch = RECT { left: 2300, top: 400, right: 2760, bottom: 900 };
        let part = clipped(screen, notch).unwrap();
        assert_eq!((part.left, part.right), (2300, 2560));
        assert!(clipped(full_rect(2300, 1440), notch).is_none());
        assert!(covers(screen, part));
        assert!(!covers(part, screen));
        let other = RECT { left: -1920, top: 0, right: 0, bottom: 1080 };
        assert!(!covers(screen, other));
        assert!(clipped(other, screen).is_none());
    }
}

/// Where the desktop changed since the last frame, clipped to the monitor.
unsafe fn changed_rects(
    dup: &IDXGIOutputDuplication,
    info: &DXGI_OUTDUPL_FRAME_INFO,
    w: u32,
    h: u32,
) -> Vec<RECT> {
    let bytes = info.TotalMetadataBufferSize;
    if bytes == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut used = 0u32;
    // SAFETY: both buffers hold at least the number of bytes passed along.
    unsafe {
        let mut moves =
            vec![DXGI_OUTDUPL_MOVE_RECT::default(); bytes as usize / size_of::<DXGI_OUTDUPL_MOVE_RECT>() + 1];
        let mut dirty = vec![RECT::default(); bytes as usize / size_of::<RECT>() + 1];
        if dup.GetFrameMoveRects(bytes, moves.as_mut_ptr(), &mut used).is_err() {
            return vec![full_rect(w, h)];
        }
        let n = used as usize / size_of::<DXGI_OUTDUPL_MOVE_RECT>();
        out.extend(moves[..n].iter().map(|m| m.DestinationRect));
        if dup.GetFrameDirtyRects(bytes, dirty.as_mut_ptr(), &mut used).is_err() {
            return vec![full_rect(w, h)];
        }
        out.extend_from_slice(&dirty[..used as usize / size_of::<RECT>()]);
    }
    for r in &mut out {
        r.left = r.left.clamp(0, w as i32);
        r.right = r.right.clamp(0, w as i32);
        r.top = r.top.clamp(0, h as i32);
        r.bottom = r.bottom.clamp(0, h as i32);
    }
    out.retain(|r| r.right > r.left && r.bottom > r.top);
    if out.len() > 24 {
        let all = out.iter().skip(1).fold(out[0], |a, r| RECT {
            left: a.left.min(r.left),
            top: a.top.min(r.top),
            right: a.right.max(r.right),
            bottom: a.bottom.max(r.bottom),
        });
        out = vec![all];
    }
    out
}

/// The rows of `r` that really differ from the last picture.
fn changed_part(pixels: &[u8], pitch: usize, shown: &mut [u8], w: usize, r: &RECT) -> Option<Patch> {
    let (x0, x1) = (r.left as usize * 4, r.right as usize * 4);
    let row = w * 4;
    let differs = |y: usize, shown: &[u8]| {
        pixels[y * pitch + x0..y * pitch + x1] != shown[y * row + x0..y * row + x1]
    };
    let rows = r.top as usize..r.bottom as usize;
    let top = rows.clone().find(|&y| differs(y, shown))?;
    let bottom = rows.rev().find(|&y| differs(y, shown))? + 1;
    let mut rgba = vec![0u8; (x1 - x0) * (bottom - top)];
    for (y, out) in (top..bottom).zip(rgba.chunks_exact_mut(x1 - x0)) {
        let line = &pixels[y * pitch + x0..y * pitch + x1];
        shown[y * row + x0..y * row + x1].copy_from_slice(line);
        to_rgba(line, out);
    }
    Some(Patch {
        x: r.left as u32,
        y: top as u32,
        w: (r.right - r.left) as u32,
        h: (bottom - top) as u32,
        rgba,
    })
}

fn to_rgba(bgra: &[u8], out: &mut [u8]) {
    for (s, d) in bgra.chunks_exact(4).zip(out.chunks_exact_mut(4)) {
        d.copy_from_slice(&[s[2], s[1], s[0], 255]);
    }
}
