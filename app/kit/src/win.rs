//! The few things only Windows itself can do. `h` is always
//! [`Shell::window`](crate::shell::Shell::window). In tests without a window
//! nothing in here does anything.

use std::mem::ManuallyDrop;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HWND, WAIT_OBJECT_0};
use windows::Win32::System::Com::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::Threading::{CreateMutexW, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::HSTRING;

/// The app runs without a window, to make pictures.
static TESTING: AtomicBool = AtomicBool::new(false);

pub(crate) fn test() {
    TESTING.store(true, Ordering::Relaxed);
}
pub(crate) fn testing() -> bool {
    TESTING.load(Ordering::Relaxed)
}

// The app owns one native window. Register on its UI thread so Windows
// delivers only this combination, including while the window is hidden.
const SHORTCUT_ID: usize = 0x4700;
static SHORTCUT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
static SHORTCUT_WAKE: std::sync::OnceLock<rust_glass::context::Waker> = std::sync::OnceLock::new();

unsafe extern "system" fn shortcut_proc(
    h: HWND, msg: u32, w: windows::Win32::Foundation::WPARAM, l: windows::Win32::Foundation::LPARAM,
    id: usize, _data: usize,
) -> windows::Win32::Foundation::LRESULT {
    // SAFETY: this subclass lives on the window thread and retains no pointer.
    unsafe {
        if msg == WM_HOTKEY && w.0 == id {
            let restore = IsIconic(h).as_bool() || !IsWindowVisible(h).as_bool();
            SHORTCUT.store(if restore { 2 } else { 1 }, Ordering::Release);
            if restore { show(h.0 as isize); }
            if let Some(waker) = SHORTCUT_WAKE.get() { waker.wake(); }
            return windows::Win32::Foundation::LRESULT(0);
        }
        if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(h, Some(shortcut_proc), id);
        }
        DefSubclassProc(h, msg, w, l)
    }
}

/// True means the window was restored and the shortcut should always open.
pub fn take_shortcut() -> Option<bool> {
    match SHORTCUT.swap(0, Ordering::AcqRel) { 1 => Some(false), 2 => Some(true), _ => None }
}

/// Replace Ctrl+Alt+letter, retaining the previous binding on conflict.
pub fn shortcut(h: isize, old: Option<char>, new: Option<char>, wake: Option<rust_glass::context::Waker>) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT};
    if testing() || old == new { return true; }
    if let Some(w) = wake { let _ = SHORTCUT_WAKE.set(w); }
    let hwnd = window(h);
    // SAFETY: caller owns this window and runs on its message thread.
    unsafe {
        if let Some(key) = new {
            let id = SHORTCUT_ID + key as usize;
            if !key.is_ascii_uppercase() || RegisterHotKey(hwnd, id as i32, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, key as u32).is_err() {
                return false;
            }
            if !SetWindowSubclass(hwnd, Some(shortcut_proc), id, 0).as_bool() {
                let _ = UnregisterHotKey(hwnd, id as i32);
                return false;
            }
        }
        if let Some(key) = old {
            let id = SHORTCUT_ID + key as usize;
            let _ = UnregisterHotKey(hwnd, id as i32);
            let _ = RemoveWindowSubclass(hwnd, Some(shortcut_proc), id);
        }
    }
    true
}

// Side mode is no window to switch to. winit writes its own styles whenever
// something about the window changes, so ours are put in on the way.
const STYLE_ID: usize = 0x4600;
static OFF_TASKBAR: AtomicBool = AtomicBool::new(false);
static NEW_BUTTON: AtomicBool = AtomicBool::new(false);
static BUTTON_WAKE: std::sync::OnceLock<rust_glass::context::Waker> = std::sync::OnceLock::new();

/// The styles that keep a window out of the taskbar and Alt+Tab.
fn without_button(style: u32) -> u32 {
    (style | WS_EX_TOOLWINDOW.0) & !WS_EX_APPWINDOW.0
}
fn with_button(style: u32) -> u32 {
    (style | WS_EX_APPWINDOW.0) & !WS_EX_TOOLWINDOW.0
}

fn button_message() -> u32 {
    static MESSAGE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    // SAFETY: a plain call with a text that never changes.
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(windows::core::w!("TaskbarButtonCreated")) })
}

unsafe extern "system" fn style_proc(
    h: HWND, msg: u32, w: windows::Win32::Foundation::WPARAM, l: windows::Win32::Foundation::LPARAM,
    id: usize, _data: usize,
) -> windows::Win32::Foundation::LRESULT {
    // SAFETY: this subclass lives on the window thread and retains no pointer.
    // Windows hands a valid STYLESTRUCT to WM_STYLECHANGING.
    unsafe {
        if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(h, Some(style_proc), id);
        }
        let done = DefSubclassProc(h, msg, w, l);
        if msg == WM_STYLECHANGING && w.0 as i32 == GWL_EXSTYLE.0 && l.0 != 0 && OFF_TASKBAR.load(Ordering::Acquire) {
            let s = &mut *(l.0 as *mut STYLESTRUCT);
            s.styleNew = without_button(s.styleNew);
        } else if msg == button_message() {
            NEW_BUTTON.store(true, Ordering::Release);
            if let Some(w) = BUTTON_WAKE.get() { w.wake(); }
        }
        done
    }
}

/// Whether the window got another button in the taskbar since the last time:
/// what stood on the old one is gone.
pub fn new_button() -> bool {
    NEW_BUTTON.swap(false, Ordering::AcqRel)
}

/// Takes the window out of the taskbar and Alt+Tab, or puts it back, without
/// hiding it in between. Call it on the thread of the window.
pub fn on_taskbar(h: isize, on: bool, wake: Option<rust_glass::context::Waker>) {
    if testing() {
        return;
    }
    if let Some(w) = wake { let _ = BUTTON_WAKE.set(w); }
    let hwnd = window(h);
    // SAFETY: caller owns this window and runs on its message thread.
    unsafe {
        // Once is enough: the same procedure and number only replace it.
        let _ = SetWindowSubclass(hwnd, Some(style_proc), STYLE_ID, 0);
        OFF_TASKBAR.store(!on, Ordering::Release);
        let old = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let new = if on { with_button(old) } else { without_button(old) };
        SetWindowLongW(hwnd, GWL_EXSTYLE, new as i32);
        let _ = SetWindowPos(hwnd, HWND::default(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        // Windows looks at the styles only when a window is shown.
        if IsWindowVisible(hwnd).as_bool()
            && let Ok(list) = CoCreateInstance::<_, ITaskbarList>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
            && list.HrInit().is_ok()
        {
            let _ = if on { list.AddTab(hwnd) } else { list.DeleteTab(hwnd) };
        }
    }
}

/// Asks for a folder. It waits for the answer, so call it in a
/// [`Job`](crate::jobs::Jobs), never in `frame`.
pub fn choose_folder(h: isize, title: &str) -> Option<PathBuf> {
    choose(h, title, None)
}

/// Asks for a file. `kinds` is like `"*.png;*.jpg"`. Call it in a job too.
pub fn choose_file(h: isize, title: &str, kinds: &str) -> Option<PathBuf> {
    choose(h, title, Some(kinds))
}

fn choose(h: isize, title: &str, kinds: Option<&str>) -> Option<PathBuf> {
    if testing() {
        return None;
    }
    // SAFETY: plain COM calls on this thread, with values that outlive them.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let kinds = kinds.map(HSTRING::from);
        let options = d.GetOptions().ok()? | FOS_FORCEFILESYSTEM;
        d.SetOptions(if kinds.is_some() { options } else { options | FOS_PICKFOLDERS }).ok()?;
        if let Some(k) = &kinds {
            let spec = COMDLG_FILTERSPEC { pszName: windows::core::PCWSTR(k.as_ptr()), pszSpec: windows::core::PCWSTR(k.as_ptr()) };
            let _ = d.SetFileTypes(&[spec]);
        }
        let _ = d.SetTitle(&HSTRING::from(title));
        d.Show(window(h)).ok()?;
        let name = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = name.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(name.0 as *const _));
        path
    }
}

/// Opens the folder of a file with the file selected.
pub fn show_file(path: &Path) {
    if testing() {
        return;
    }
    // Explorer wants the quotes exactly here.
    let arg = format!("/select,\"{}\"", path.display().to_string().replace('/', "\\"));
    let _ = std::process::Command::new("explorer").raw_arg(arg).spawn();
}

/// Returns `false`, and brings the other window to the front, if the app
/// `name` runs already.
pub fn only_one(name: &str) -> bool {
    // SAFETY: the mutex is meant to live until the app ends.
    unsafe {
        let m = CreateMutexW(None, false, &HSTRING::from(format!("glass-kit {name}")));
        if m.is_err() || GetLastError() != ERROR_ALREADY_EXISTS {
            return true;
        }
        bring(name);
        false
    }
}

/// Waits until the program with this number has ended. `false` if it still runs
/// after `most`.
pub fn ended(pid: u32, most: std::time::Duration) -> bool {
    // SAFETY: the handle is closed here, once.
    unsafe {
        // One that can't be found has ended.
        let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else { return true };
        let done = WaitForSingleObject(h, most.as_millis() as u32) == WAIT_OBJECT_0;
        let _ = CloseHandle(h);
        done
    }
}

/// Shows the window with this title, if there is one.
pub(crate) fn bring(title: &str) -> bool {
    // SAFETY: the text outlives the call.
    let found = unsafe { FindWindowW(None, &HSTRING::from(title)) };
    if let Ok(h) = found {
        show(h.0 as isize);
    }
    found.is_ok()
}

fn window(h: isize) -> HWND {
    HWND(h as *mut _)
}

pub fn visible(h: isize) -> bool {
    // SAFETY: Windows checks the handle, here and below.
    unsafe { IsWindowVisible(window(h)).as_bool() }
}

/// The user works in this window right now.
pub fn in_front(h: isize) -> bool {
    unsafe { GetForegroundWindow() == window(h) }
}

pub fn hide(h: isize) {
    if testing() {
        return;
    }
    unsafe {
        let _ = ShowWindow(window(h), SW_HIDE);
    }
}

/// Brings the window back, from wherever it is.
pub fn show(h: isize) {
    if testing() {
        return;
    }
    unsafe {
        let _ = ShowWindow(window(h), SW_SHOW);
        if IsIconic(window(h)).as_bool() {
            let _ = ShowWindow(window(h), SW_RESTORE);
        }
        let _ = SetForegroundWindow(window(h));
    }
}

/// Hands the keyboard to the window behind this one, which stays where it is.
pub fn give_way(h: isize) {
    if testing() || !in_front(h) {
        return;
    }
    // SAFETY: only looks at windows, Windows checks the handles.
    unsafe {
        let mut next = GetWindow(window(h), GW_HWNDNEXT);
        while let Ok(w) = next {
            let tool = GetWindowLongW(w, GWL_EXSTYLE) as u32 & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0;
            if IsWindowVisible(w).as_bool() && !IsIconic(w).as_bool() && !tool && GetWindowTextLengthW(w) > 0 {
                let _ = SetForegroundWindow(w);
                return;
            }
            next = GetWindow(w, GW_HWNDNEXT);
        }
    }
}

/// What the button in the taskbar shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bar {
    Off,
    /// How much is done, of 1000.
    Runs(u32),
    Waits(u32),
    /// Something needs a look.
    Wrong,
}

/// Shows progress on the button in the taskbar. Call it from `frame`, when it
/// changes.
pub fn taskbar(h: isize, bar: Bar) {
    if testing() {
        return;
    }
    thread_local! {
        // Never given back: when the app ends, Windows has taken COM down
        // before this would run, and the app would hang.
        static LIST: ManuallyDrop<Option<ITaskbarList3>> =
            // SAFETY: a plain COM call. The window's thread uses COM already.
            ManuallyDrop::new(unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER).ok() });
    }
    let (state, value) = match bar {
        Bar::Off => (TBPF_NOPROGRESS, 0),
        Bar::Runs(n) => (TBPF_NORMAL, n),
        Bar::Waits(n) => (TBPF_PAUSED, n),
        Bar::Wrong => (TBPF_ERROR, 1000),
    };
    LIST.with(|l| {
        if let Some(l) = &**l {
            // SAFETY: Windows checks the handle.
            unsafe {
                let _ = l.SetProgressState(window(h), state);
                if value > 0 {
                    let _ = l.SetProgressValue(window(h), value as u64, 1000);
                }
            }
        }
    });
}

/// Lets the button in the taskbar light up until the user looks.
pub fn call(h: isize) {
    if testing() {
        return;
    }
    let info = FLASHWINFO {
        cbSize: size_of::<FLASHWINFO>() as u32,
        hwnd: window(h),
        dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG,
        uCount: 3,
        dwTimeout: 0,
    };
    // SAFETY: the data outlives the call.
    unsafe {
        let _ = FlashWindowEx(&info);
    }
}

/// Keeps Windows from going to sleep while the calling thread works. Turn it
/// off again on the same thread.
pub fn keep_awake(on: bool) {
    if testing() {
        return;
    }
    // SAFETY: a plain call without pointers.
    unsafe {
        SetThreadExecutionState(if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS });
    }
}

/// Says why the app can't start. Use a toast for everything after that.
pub fn error(name: &str, text: &str) {
    // SAFETY: both strings outlive the call.
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(name), MB_ICONERROR) };
}

/// The picture that was copied last, as its size and RGBA pixels.
pub fn copied_picture() -> Option<((u32, u32), Vec<u8>)> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    if testing() {
        return None;
    }
    /// CF_DIB
    const DIB: u32 = 8;
    // SAFETY: the memory belongs to the clipboard, which stays open while it
    // is copied, and `GlobalSize` says how much there is.
    let data = unsafe {
        OpenClipboard(None).ok()?;
        let copy = GetClipboardData(DIB).ok().and_then(|h| {
            let h = HGLOBAL(h.0);
            let p = GlobalLock(h) as *const u8;
            let data = (!p.is_null()).then(|| std::slice::from_raw_parts(p, GlobalSize(h)).to_vec());
            let _ = GlobalUnlock(h);
            data
        });
        let _ = CloseClipboard();
        copy?
    };
    dib(&data)
}

/// Reads a bitmap with 24 or 32 bits a pixel, as programs copy them.
fn dib(d: &[u8]) -> Option<((u32, u32), Vec<u8>)> {
    let long = |at: usize| Some(i32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?));
    let (head, w, h, packed) = (long(0)? as usize, long(4)?, long(8)?, long(16)?);
    let bits = u16::from_le_bytes(d.get(14..16)?.try_into().ok()?) as usize;
    // 0 is plain, 3 comes with masks, which are the usual ones for 32 bits.
    if head < 40 || !matches!((bits, packed), (24, 0) | (32, 0) | (32, 3)) || !(1..=20_000).contains(&w) || !(1..=20_000).contains(&h.abs()) {
        return None;
    }
    let start = head + if packed == 3 && head == 40 { 12 } else { 0 };
    let (w, high) = (w as usize, h.unsigned_abs() as usize);
    let row = (w * bits).div_ceil(32) * 4;
    let rows = d.get(start..start + row * high)?;
    let mut out = Vec::with_capacity(w * high * 4);
    for y in 0..high {
        // The last row comes first, unless the height is negative.
        let y = if h > 0 { high - 1 - y } else { y };
        for p in rows[y * row..].chunks_exact(bits / 8).take(w) {
            out.extend([p[2], p[1], p[0], 255]);
        }
    }
    Some(((w as u32, high as u32), out))
}

/// Where this PC is, latitude and longitude. Windows asks the user first if
/// that is allowed. Not for `frame`.
pub fn where_am_i() -> Result<(f64, f64), String> {
    use windows::Devices::Geolocation::{GeolocationAccessStatus, Geolocator};
    let ask = || -> windows::core::Result<Option<(f64, f64)>> {
        if Geolocator::RequestAccessAsync()?.get()? != GeolocationAccessStatus::Allowed {
            return Ok(None);
        }
        let p = Geolocator::new()?.GetGeopositionAsync()?.get()?.Coordinate()?.Point()?.Position()?;
        Ok(Some((p.Latitude, p.Longitude)))
    };
    match ask() {
        Ok(Some(p)) => Ok(p),
        Ok(None) => Err("Windows does not say where this PC is. That is a switch in the privacy settings of Windows.".into()),
        Err(_) => Err("Windows does not know where this PC is".into()),
    }
}

/// Bytes nobody can guess.
pub fn random<const N: usize>() -> Option<[u8; N]> {
    use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
    let mut out = [0; N];
    // SAFETY: Windows fills exactly this buffer.
    unsafe { BCryptGenRandom(None, &mut out, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_ok().then_some(out)
}

/// 32 bytes made out of a password so slowly that trying many takes ages.
/// Takes about a tenth of a second.
pub fn stretch(password: &str, salt: &[u8]) -> Option<[u8; 32]> {
    use windows::Win32::Security::Cryptography::{BCRYPT_HMAC_SHA256_ALG_HANDLE, BCryptDeriveKeyPBKDF2};
    let mut out = [0; 32];
    // SAFETY: all buffers outlive the call.
    unsafe { BCryptDeriveKeyPBKDF2(BCRYPT_HMAC_SHA256_ALG_HANDLE, Some(password.as_bytes()), Some(salt), 300_000, &mut out, 0) }.is_ok().then_some(out)
}

#[cfg(test)]
mod tests {
    use super::dib;

    /// Side mode has no button, whatever else changes the styles meanwhile,
    /// and a window has one again.
    #[test]
    fn side_mode_leaves_the_taskbar_and_comes_back() {
        use windows::Win32::UI::WindowsAndMessaging::*;
        use windows::core::w;
        // SAFETY: a hidden window of this thread, destroyed at the end.
        unsafe {
            let h = CreateWindowExW(WS_EX_APPWINDOW | WS_EX_ACCEPTFILES, w!("STATIC"), w!(""), WS_POPUP,
                0, 0, 10, 10, None, None, None, None).unwrap();
            let style = || GetWindowLongW(h, GWL_EXSTYLE) as u32;
            let tool = || (style() & WS_EX_TOOLWINDOW.0 != 0, style() & WS_EX_APPWINDOW.0 != 0);
            assert_eq!(tool(), (false, true));
            for _ in 0..2 {
                super::on_taskbar(h.0 as isize, false, None);
                assert_eq!(tool(), (true, false));
                // As winit does when the window is laid above all others.
                SetWindowLongW(h, GWL_EXSTYLE, (WS_EX_APPWINDOW | WS_EX_ACCEPTFILES).0 as i32);
                assert_eq!(tool(), (true, false));
                super::on_taskbar(h.0 as isize, true, None);
                assert_eq!(tool(), (false, true));
                assert!(style() & WS_EX_ACCEPTFILES.0 != 0, "other styles stay");
                SetWindowLongW(h, GWL_EXSTYLE, WS_EX_APPWINDOW.0 as i32);
                assert_eq!(tool(), (false, true));
            }
            DestroyWindow(h).unwrap();
        }
    }

    #[test]
    fn shortcut_conflict_keeps_previous_binding_and_off_releases_it() {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::*;
        use windows::core::w;
        // Only message windows, no simulated input to the user's desktop.
        unsafe {
            let make = || CreateWindowExW(Default::default(), w!("STATIC"), w!(""), Default::default(),
                0, 0, 0, 0, HWND_MESSAGE, None, None, None).unwrap();
            let (a, b) = (make(), make());
            let bind = |h: windows::Win32::Foundation::HWND, old, new| super::shortcut(h.0 as isize, old, new, None);
            let mut letters = ('A'..='Z').rev();
            let first = letters.find(|&c| bind(a, None, Some(c))).unwrap();
            let taken = letters.find(|&c| bind(b, None, Some(c))).unwrap();
            assert!(!bind(a, Some(first), Some(taken)));
            let press = || SendMessageW(a, WM_HOTKEY, WPARAM(super::SHORTCUT_ID + first as usize), LPARAM(0));
            press();
            assert!(super::take_shortcut().is_some());
            assert!(bind(a, Some(first), None));
            press();
            assert_eq!(super::take_shortcut(), None);
            assert!(bind(b, Some(taken), Some(first)));
            assert!(bind(b, Some(first), None));
            DestroyWindow(a).unwrap();
            DestroyWindow(b).unwrap();
        }
    }

    #[test]
    fn reads_copied_pictures() {
        let make = |w: i32, h: i32, bits: u16, packed: i32, rest: &[u8]| {
            let mut d = Vec::new();
            d.extend(40i32.to_le_bytes());
            d.extend(w.to_le_bytes());
            d.extend(h.to_le_bytes());
            d.extend(1u16.to_le_bytes());
            d.extend(bits.to_le_bytes());
            d.extend(packed.to_le_bytes());
            d.extend([0; 20]);
            d.extend(rest);
            d
        };
        // One pixel wide, two high: rows are filled up to four bytes.
        let two = make(1, 2, 24, 0, &[1, 2, 3, 0, 4, 5, 6, 0]);
        assert_eq!(dib(&two), Some(((1, 2), vec![6, 5, 4, 255, 3, 2, 1, 255])));
        let mut masks = vec![0; 12];
        masks.extend([1, 2, 3, 0, 4, 5, 6, 0]);
        assert_eq!(dib(&make(1, -2, 32, 3, &masks)), Some(((1, 2), vec![3, 2, 1, 255, 6, 5, 4, 255])));
        assert_eq!(dib(&make(9, 9, 32, 0, &[0; 8])), None);
        assert_eq!(dib(&[]), None);
    }
}
