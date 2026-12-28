//! Live picture of the desktop behind the window.
//!
//! The window hides itself from capture, so what Windows hands over is the
//! desktop without it. The whole monitor is kept, which lets the window move
//! without waiting for a new picture. Only the parts that changed are sent on.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rust_glass::context::Waker;
use windows::Win32::Foundation::{HMODULE, HWND, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{HMONITOR, MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::Win32::UI::WindowsAndMessaging::{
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
    pub fn start(hwnd: isize, waker: Option<Waker>) -> Self {
        let inbox = Arc::new(Mutex::new(Inbox { status: "starting".into(), ..Default::default() }));
        let paused = Arc::new(AtomicBool::new(false));
        let me = Self { inbox: inbox.clone(), paused: paused.clone(), hwnd };
        if !me.hide_from_capture(true) {
            inbox.lock().unwrap().status = "this Windows version cannot hide the window from capture".into();
            return me;
        }
        std::thread::spawn(move || {
            loop {
                if paused.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(40));
                    continue;
                }
                if let Err(e) = session(HWND(hwnd as _), &inbox, &paused, waker.as_ref()) {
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

/// Captures one monitor until the window moves to another, capture is paused
/// or Windows ends it, for example at a resolution change.
fn session(hwnd: HWND, inbox: &Mutex<Inbox>, paused: &AtomicBool, waker: Option<&Waker>) -> Result<()> {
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
        let mut shown = vec![0u8; (w * h * 4) as usize];
        let mut first = true;
        let mut wait = Duration::ZERO;
        loop {
            std::thread::sleep(wait);
            if paused.load(Ordering::Relaxed)
                || MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) != monitor
            {
                return Ok(());
            }
            let busy = {
                let i = inbox.lock().unwrap();
                i.full.is_some() || !i.patches.is_empty()
            };
            if busy {
                // Windows keeps adding up what changed in the meantime.
                std::thread::sleep(Duration::from_millis(1));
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
            let rects = if first { vec![full_rect(w, h)] } else { changed_rects(&dup, &info, w, h) };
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
                let mut rgba = vec![0u8; shown.len()];
                let row = w as usize * 4;
                for y in 0..h as usize {
                    let line = &pixels[y * pitch..y * pitch + row];
                    shown[y * row..(y + 1) * row].copy_from_slice(line);
                    to_rgba(line, &mut rgba[y * row..(y + 1) * row]);
                }
                full = Some(Full { w, h, at: (area.left, area.top), rgba });
            } else {
                for r in &rects {
                    patches.extend(changed_part(pixels, pitch, &mut shown, w as usize, r));
                }
            }
            context.Unmap(&staging, 0);

            // Windows also reports a change each time this window draws. Look
            // less often while that is all there is.
            let changed = full.is_some() || !patches.is_empty();
            wait = Duration::from_millis(if changed { 4 } else { 14 });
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
