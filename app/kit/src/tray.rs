//! An icon beside the clock while the app works without a window, the count of
//! what waits on the button in the taskbar, messages of Windows, and starting
//! with Windows.
//!
//! For an app that goes on in the background: in
//! [`GlassApp::may_close`](crate::shell::GlassApp::may_close) hide the window
//! with [`win::hide`](crate::win::hide), call [`show`] and return `false`.
//! A click on the icon calls [`win::show`](crate::win::show) and [`hide`];
//! a right click opens the [`menu`].

use std::mem::ManuallyDrop;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::{IPropertyValue, TypedEventHandler};
use windows::UI::Notifications::{NotificationSetting, ToastActivatedEventArgs, ToastNotification, ToastNotificationManager};
use windows::Win32::Foundation::{BOOL, COLORREF, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS, CreateBitmap, CreateCompatibleDC,
    CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CENTER, DT_SINGLELINE, DT_VCENTER, DeleteDC,
    DeleteObject, DrawTextW, FF_DONTCARE, FW_BOLD, HBITMAP, OUT_TT_PRECIS, SelectObject, SetBkMode, SetTextColor,
    TRANSPARENT, VARIABLE_PITCH,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegCloseKey, RegDeleteValueW,
    RegGetValueW, RegOpenKeyExW, RegSetKeyValueW, RegSetValueExW,
};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, IInspectable, Interface, PCWSTR, w};

type Hear = Box<dyn Fn() + Send + Sync>;

/// What a click with the left button on the icon does. There is one icon in an app.
static CLICKED: OnceLock<Hear> = OnceLock::new();
/// The hidden window that hears about clicks, once there is one.
static WINDOW: AtomicIsize = AtomicIsize::new(0);
/// The picture of the icon, once it is taken from the exe.
static PICTURE: AtomicIsize = AtomicIsize::new(0);
/// The words under the pointer, so the icon can come back after Explorer restarts.
static TIP: Mutex<String> = Mutex::new(String::new());
/// What a click with the right button offers, and what each line does.
static MENU: Mutex<Menu> = Mutex::new(Menu { items: Vec::new(), chosen: None });
/// The name of the app Windows shows under a message, and the icon beside it.
static APP: Mutex<Option<(String, Option<PathBuf>)>> = Mutex::new(None);
/// The toasts that can still be heard, one for each chat.
static LIVE: Mutex<Vec<(String, Keep)>> = Mutex::new(Vec::new());

const HEARD: u32 = WM_APP + 1;
/// Explorer takes every icon away when it starts again, and says so with this.
static TASKBAR: OnceLock<u32> = OnceLock::new();

struct Menu {
    items: Vec<(u32, String)>,
    chosen: Option<Arc<dyn Fn(u32) + Send + Sync>>,
}

/// A toast kept here so that a click on it still arrives in this program.
struct Keep(#[allow(dead_code)] ToastNotification);
// SAFETY: Windows Runtime objects may be used from any thread. This one is only
// kept and let go, never called, from a thread other than the one that showed it.
unsafe impl Send for Keep {}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn taskbar_message() -> u32 {
    *TASKBAR.get_or_init(|| {
        // SAFETY: a plain call with a text that never changes.
        unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }
    })
}

unsafe extern "system" fn hear(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == taskbar_message() {
        let words = lock(&TIP).clone();
        // SAFETY: the icon data outlives the call, and Windows copies it.
        unsafe {
            let mut d = icon(h, &words);
            d.hIcon = picture();
            let _ = Shell_NotifyIconW(NIM_ADD, &d);
        }
        return LRESULT(0);
    }
    if msg == HEARD {
        match l.0 as u32 {
            WM_LBUTTONUP => {
                if let Some(f) = CLICKED.get() {
                    f();
                }
            }
            WM_RBUTTONUP => open(h),
            _ => {}
        }
        return LRESULT(0);
    }
    // SAFETY: passes on what Windows sent.
    unsafe { DefWindowProcW(h, msg, w, l) }
}

/// A normal Windows menu at the pointer, with the lines the app gave.
fn open(h: HWND) {
    let (items, chosen) = {
        let m = lock(&MENU);
        (m.items.clone(), m.chosen.clone())
    };
    let Some(chosen) = chosen else { return };
    if items.is_empty() {
        return;
    }
    // SAFETY: the menu and its texts are made here and given back here. The
    // lines get numbers of their own, because Windows keeps only 16 bits of
    // them, and the numbers of the app can be larger.
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let mut numbers = Vec::new();
        for (n, (id, label)) in items.iter().enumerate() {
            if label.is_empty() {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            } else {
                let wide: Vec<u16> = label.encode_utf16().chain([0]).collect();
                let _ = AppendMenuW(menu, MF_STRING, n + 1, PCWSTR(wide.as_ptr()));
                numbers.push((n + 1, *id));
            }
        }
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        // A menu that is not in front stays open when the user clicks elsewhere.
        let _ = SetForegroundWindow(h);
        let picked = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_LEFTALIGN, at.x, at.y, 0, h, None);
        let _ = PostMessageW(h, WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        let picked = (picked.0 & 0xFFFF) as usize;
        if let Some((_, id)) = numbers.iter().find(|(n, _)| *n == picked) {
            chosen(*id);
        }
    }
}

/// The picture of the icon. Taken from the exe once, and kept while the app runs.
fn picture() -> HICON {
    let held = PICTURE.load(Ordering::Acquire);
    if held != 0 {
        return HICON(held as *mut _);
    }
    // SAFETY: the text outlives the call, and Windows copies the picture.
    unsafe {
        let exe: Vec<u16> = std::env::current_exe().unwrap_or_default().to_string_lossy().encode_utf16().chain([0]).collect();
        let mut small = HICON::default();
        ExtractIconExW(PCWSTR(exe.as_ptr()), 0, None, Some(&mut small), 1);
        let h = if small.is_invalid() { LoadIconW(None, IDI_APPLICATION).unwrap_or_default() } else { small };
        PICTURE.store(h.0 as isize, Ordering::Release);
        h
    }
}

/// The icon as Windows wants to hear about it.
fn icon(h: HWND, text: &str) -> NOTIFYICONDATAW {
    let mut d = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: h,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: HEARD,
        ..Default::default()
    };
    // The last place stays 0, which ends the text.
    for (to, c) in d.szTip.iter_mut().take(127).zip(text.encode_utf16()) {
        *to = c;
    }
    d
}

/// Shows the icon of the exe, or changes the text it has under the pointer.
/// `clicked` runs on another thread and is the one given first.
pub fn show(text: &str, clicked: impl Fn() + Send + Sync + 'static) {
    if crate::win::testing() {
        return;
    }
    let _ = CLICKED.set(Box::new(clicked));
    *lock(&TIP) = text.to_string();
    let h = WINDOW.load(Ordering::Acquire);
    if h != 0 {
        // SAFETY: the data outlives the call.
        unsafe {
            let mut d = icon(HWND(h as *mut _), text);
            d.uFlags = NIF_TIP;
            let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
        }
        return;
    }
    let text = text.to_string();
    let _ = std::thread::Builder::new().name("tray".into()).spawn(move || {
        // SAFETY: a window that lives on this thread until the app takes the
        // icon away, with strings that never change.
        unsafe {
            let class = WNDCLASSW { lpfnWndProc: Some(hear), lpszClassName: w!("glass-kit tray"), ..Default::default() };
            RegisterClassW(&class);
            let (style, name) = (WINDOW_STYLE::default(), w!("glass-kit tray"));
            let Ok(h) = CreateWindowExW(Default::default(), name, name, style, 0, 0, 0, 0, None, None, None, None) else { return };
            let mut d = icon(h, &text);
            d.hIcon = picture();
            let _ = Shell_NotifyIconW(NIM_ADD, &d);
            WINDOW.store(h.0 as isize, Ordering::Release);
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
        }
    });
}

/// What a click with the right button on the icon offers: a line for every pair
/// of a number and its words, and `chosen` runs on another thread with the
/// number of the line the user picked. A line with no words is a line between.
/// Call it again to change the lines; the last `chosen` counts.
pub fn menu(items: &[(u32, &str)], chosen: impl Fn(u32) + Send + Sync + 'static) {
    let mut m = lock(&MENU);
    m.items = items.iter().map(|(id, words)| (*id, (*words).to_string())).collect();
    m.chosen = Some(Arc::new(chosen));
}

/// Takes the icon away.
pub fn hide() {
    let h = WINDOW.swap(0, Ordering::AcqRel);
    if h != 0 {
        // SAFETY: the window ends its thread when it hears this.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &icon(HWND(h as *mut _), ""));
            let _ = PostMessageW(HWND(h as *mut _), WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}

/// The dark teal of the round badge, and the white of its number.
const TEAL: (u8, u8, u8) = (11, 74, 71);

/// What the badge says: nothing at 0, one letter up to 9, and "9+" above that.
fn label(count: u32) -> String {
    match count {
        0 => String::new(),
        1..=9 => count.to_string(),
        _ => "9+".to_string(),
    }
}

/// Puts a small round overlay with the number of what waits on the button in the
/// taskbar, white on dark teal. Nothing at 0. Call it from `frame`, when the
/// number changes.
pub fn badge(window: isize, count: u32) {
    if crate::win::testing() {
        return;
    }
    let drawn = if count == 0 { Some(HICON::default()) } else { draw(count) };
    let Some(icon) = drawn else { return };
    let said = if count == 0 { String::new() } else { format!("{count} waiting") };
    let mut said: Vec<u16> = said.encode_utf16().chain([0]).collect();
    let hint = if count == 0 { PCWSTR::null() } else { PCWSTR(said.as_mut_ptr()) };
    with_list(|l| {
        // SAFETY: Windows checks the handle, and copies the picture of the icon.
        let _ = unsafe { l.SetOverlayIcon(HWND(window as *mut _), icon, hint) };
    });
    if !icon.is_invalid() {
        // SAFETY: the button in the taskbar has its own copy by now.
        unsafe {
            let _ = DestroyIcon(icon);
        }
    }
}

/// The button in the taskbar, once for every thread that shows one. Never given
/// back: when the app ends, Windows has taken COM down before that would run.
fn with_list(f: impl FnOnce(&ITaskbarList3)) {
    thread_local! {
        static LIST: ManuallyDrop<Option<ITaskbarList3>> = ManuallyDrop::new(
            // SAFETY: plain COM calls on this thread, which shows a window already.
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER).ok()
            },
        );
    }
    LIST.with(|l| {
        if let Some(l) = &**l {
            f(l);
        }
    });
}

/// A picture in memory, `size` by `size`, 32 bits to the pixel, reachable.
fn dib(size: i32) -> Option<(HBITMAP, *mut u8)> {
    let mut info = BITMAPINFO::default();
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: size,
        // Below zero: the first row in memory is the one on top.
        biHeight: -size,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    // SAFETY: Windows fills in the pointer to pixels that are as big as said.
    let picture = unsafe { CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) }.ok()?;
    if bits.is_null() {
        // SAFETY: the picture is ours and nobody else has it.
        unsafe {
            let _ = DeleteObject(picture);
        }
        return None;
    }
    Some((picture, bits.cast()))
}

/// The pixels of the badge, `size` of them each way, as Windows reads a
/// picture: blue, green, red and then how much of it shows.
fn painted(count: u32) -> Option<(i32, Vec<u8>)> {
    let words = label(count);
    if words.is_empty() {
        return None;
    }
    // SAFETY: the picture and the font made here are given back before this
    // ends, and Windows copies the letters into it.
    unsafe {
        let size = GetSystemMetrics(SM_CXSMICON).max(16);
        let (paper, glyph) = dib(size)?;
        // White paper under black letters: how dark a pixel is, is how much of
        // the letter is there.
        let all = (size * size * 4) as usize;
        std::ptr::write_bytes(glyph, 0xff, all);
        let mut wide: Vec<u16> = words.encode_utf16().collect();
        let dc = CreateCompatibleDC(None);
        let font = CreateFontW(
            -(size as f32 * if wide.len() > 1 { 0.62 } else { 0.80 }) as i32,
            0,
            0,
            0,
            FW_BOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_TT_PRECIS.0 as u32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            ANTIALIASED_QUALITY.0 as u32,
            (FF_DONTCARE.0 | VARIABLE_PITCH.0) as u32,
            w!("Segoe UI"),
        );
        let held_paper = SelectObject(dc, paper);
        let held_font = SelectObject(dc, font);
        let _ = SetBkMode(dc, TRANSPARENT);
        let _ = SetTextColor(dc, COLORREF(0));
        let mut at = RECT { left: 0, top: 0, right: size, bottom: size };
        DrawTextW(dc, &mut wide, &mut at, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        SelectObject(dc, held_font);
        SelectObject(dc, held_paper);
        let _ = DeleteObject(font);
        let _ = DeleteDC(dc);
        let drawn = std::slice::from_raw_parts(glyph, all);
        // Windows places letters by their font, which leaves them a little off
        // the middle of a round badge. They are moved by what was really drawn.
        let moved = square(drawn, size, middle_of_ink(drawn, size));
        let picture = compose(size, &moved);
        let _ = DeleteObject(paper);
        Some((size, picture))
    }
}

/// The badge in memory. Every picture, font and icon made here is given back
/// before this ends, so nothing is left behind.
fn draw(count: u32) -> Option<HICON> {
    let (size, pixels) = painted(count)?;
    // SAFETY: one picture and one icon are made and given back below. Windows
    // copies the picture into the icon before it is given back.
    unsafe {
        let (colour, bits) = dib(size)?;
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits, pixels.len());
        // The mask says which pixels are there at all; with 32 bits each, the
        // letters' own alpha says the rest.
        let clear = vec![0u8; (((size + 15) / 16) * 2 * size) as usize];
        let mask = CreateBitmap(size, size, 1, 1, Some(clear.as_ptr().cast()));
        if mask.is_invalid() {
            let _ = DeleteObject(colour);
            return None;
        }
        let info = ICONINFO { fIcon: BOOL(1), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: colour };
        let icon = CreateIconIndirect(&info).ok();
        let _ = DeleteObject(mask);
        let _ = DeleteObject(colour);
        icon
    }
}

/// Where the middle of what was drawn is, and where it has to be: by how many
/// pixels the letters have to move to sit in the middle of the paper.
fn middle_of_ink(paper: &[u8], size: i32) -> (i32, i32) {
    let (mut left, mut right, mut top, mut bottom) = (size, -1, size, -1);
    for y in 0..size {
        for x in 0..size {
            if paper[((y * size + x) * 4) as usize] < 0x80 {
                (left, right) = (left.min(x), right.max(x));
                (top, bottom) = (top.min(y), bottom.max(y));
            }
        }
    }
    if right < left {
        // Nothing was drawn.
        return (0, 0);
    }
    let middle = (size - 1) / 2;
    (middle - (left + right) / 2, middle - (top + bottom) / 2)
}

/// The paper, with what is on it moved by a few pixels.
fn square(paper: &[u8], size: i32, (dx, dy): (i32, i32)) -> Vec<u8> {
    if dx == 0 && dy == 0 {
        return paper.to_vec();
    }
    let mut moved = vec![0xffu8; paper.len()];
    for y in 0..size {
        for x in 0..size {
            let (was_x, was_y) = (x - dx, y - dy);
            if was_x < 0 || was_y < 0 || was_x >= size || was_y >= size {
                continue;
            }
            let to = ((y * size + x) * 4) as usize;
            let was = ((was_y * size + was_x) * 4) as usize;
            moved[to..to + 4].copy_from_slice(&paper[was..was + 4]);
        }
    }
    moved
}

/// White letters on a dark teal circle, with soft edges, out of the dark paper
/// the letters were drawn on.
fn compose(size: i32, paper: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    let round = size as f32 / 2.0;
    for y in 0..size {
        for x in 0..size {
            let i = ((y * size + x) * 4) as usize;
            let (dx, dy) = (x as f32 + 0.5 - round, y as f32 + 0.5 - round);
            let edge = (round - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
            let letter = 255 - paper[i] as u16;
            let over = |base: u8| ((base as u16 * (255 - letter) + 255 * letter) / 255) as u8;
            out[i] = over(TEAL.2);
            out[i + 1] = over(TEAL.1);
            out[i + 2] = over(TEAL.0);
            out[i + 3] = (edge * 255.0) as u8;
        }
    }
    out
}

/// A message of Windows, with a picture and a button that opens a web page.
#[derive(Clone, Default)]
pub struct Message {
    pub title: String,
    pub text: String,
    /// A PNG or JPEG file shown large on top.
    pub picture: Option<PathBuf>,
    /// A button with its label, and the `https` page it opens.
    pub page: Option<(String, String)>,
}

/// What the user did with a message of one chat.
#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    /// They clicked it, or pressed its Send button with nothing written.
    Opened,
    /// They wrote an answer and pressed its Send button.
    Reply(String),
}

/// A message of Windows about one chat.
#[derive(Clone, Default)]
pub struct Note {
    /// The name of the chat, and the name of the account if there are several.
    pub title: String,
    pub text: String,
    /// One for every chat: a new message of the same chat takes the place of
    /// the old one.
    pub group: String,
    /// A face, shown as a round picture.
    pub image: Option<PathBuf>,
    /// The hint in an answer field, with a Send button beside it.
    pub reply: Option<String>,
    /// No sound.
    pub silent: bool,
}

/// Says Windows the name of this app and the icon beside its messages. Call it
/// once before the first [`notify`], in a [`Job`](crate::jobs::Jobs): it takes a
/// moment. Without it, the name of the exe is used.
pub fn register(app: &str, icon: Option<&Path>) -> Result<(), String> {
    set_app(app, icon).map_err(|e| format!("Windows does not take the name “{app}” for this app: {}", e.message()))?;
    *lock(&APP) = Some((app.to_string(), icon.map(Path::to_path_buf)));
    Ok(())
}

/// The name Windows shows for this app, in its settings and under a message.
fn app_id() -> String {
    if let Some((app, _)) = lock(&APP).as_ref() {
        return app.clone();
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "glass-app".into())
}

fn set_app(app: &str, icon: Option<&Path>) -> windows::core::Result<()> {
    // Windows shows messages only for apps it knows the name and icon of.
    let key = HSTRING::from(format!("Software\\Classes\\AppUserModelId\\{app}"));
    let badly = |s: &Path| s.to_string_lossy().replace('/', "\\");
    let mut pairs = vec![(w!("DisplayName"), app.to_string())];
    pairs.extend(icon.map(|i| (w!("IconUri"), badly(i))));
    for (name, value) in pairs {
        let value: Vec<u16> = value.encode_utf16().chain([0]).collect();
        // SAFETY: the text is as long as said, and outlives the call.
        unsafe {
            RegSetKeyValueW(HKEY_CURRENT_USER, &key, name, REG_SZ.0, Some(value.as_ptr().cast()), value.len() as u32 * 2).ok()?;
        }
    }
    Ok(())
}

/// `<`, `>`, `&` and `"` mean something to XML, so they are written differently.
/// Signs nobody can see make the whole message unreadable for Windows.
fn safe(t: &str) -> String {
    let t: String = t.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).filter(|c| !matches!(c, '\u{fffe}' | '\u{ffff}')).collect();
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Windows keeps a tag and a group of no more than 64 letters, and a chat can be
/// called anything: a short number stands for it.
fn names(group: &str) -> (String, String) {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in group.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    let name = format!("w{hash:016x}");
    (name.clone(), name)
}

/// A file as a message of Windows reads it.
fn file_uri(path: &Path) -> String {
    let shown = path.to_string_lossy().replace('\\', "/");
    if shown.starts_with("file:///") { shown } else { format!("file:///{}", shown.trim_start_matches('/')) }
}

fn toast(note: &Note) -> String {
    let mut xml = String::from("<toast launch=\"open\"><visual><binding template=\"ToastGeneric\"><text>");
    xml.push_str(&safe(&note.title));
    xml.push_str("</text><text>");
    xml.push_str(&safe(&note.text));
    xml.push_str("</text>");
    if let Some(image) = &note.image {
        xml.push_str(&format!("<image placement=\"appLogoOverride\" hint-crop=\"circle\" src=\"{}\"/>", safe(&file_uri(image))));
    }
    xml.push_str("</binding></visual>");
    if let Some(hint) = &note.reply {
        xml.push_str("<actions><input id=\"reply\" type=\"text\" placeHolderContent=\"");
        xml.push_str(&safe(hint));
        xml.push_str("\"/><action content=\"Send\" activationType=\"foreground\" arguments=\"reply\" hint-inputId=\"reply\"/></actions>");
    }
    if note.silent {
        xml.push_str("<audio silent=\"true\"/>");
    }
    xml.push_str("</toast>");
    xml
}

/// What was written in the answer field, if the Send button was pressed.
fn answered(args: &Option<IInspectable>) -> Option<String> {
    let args = args.as_ref()?.cast::<ToastActivatedEventArgs>().ok()?;
    if args.Arguments().ok()?.to_string() != "reply" {
        return None;
    }
    let input = args.UserInput().ok()?;
    let value = input.Lookup(&HSTRING::from("reply")).ok()?;
    let text = value.cast::<IPropertyValue>().ok()?.GetString().ok()?.to_string();
    if text.trim().is_empty() {
        // Nothing written: a click that brings the window forward is what they want.
        return None;
    }
    Some(text)
}

/// Called on the COM-initialized notification thread after submitting a toast.
pub fn alerts_allowed() -> bool {
    use windows::UI::Notifications::ToastNotificationMode;
    use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_ACCEPTS_NOTIFICATIONS};
    let mode = ToastNotificationManager::GetDefault().and_then(|manager| manager.NotificationMode());
    // Older Windows versions only expose the shell notification state.
    mode.map_or(true, |m| m == ToastNotificationMode::Unrestricted) &&
        unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_ACCEPTS_NOTIFICATIONS)
}

fn check_setting(setting: windows::core::Result<NotificationSetting>) -> Result<(), String> {
    match setting {
        Ok(NotificationSetting::Enabled) => Ok(()),
        Ok(_) => Err("Notifications are off for this app. Turn them on in Windows Settings, System, Notifications.".into()),
        // On first use Windows may create the app's settings only after Show.
        // Let Windows apply its defaults to that first notification.
        Err(e) if e.code() == windows::Win32::Foundation::ERROR_NOT_FOUND.to_hresult() => Ok(()),
        Err(e) => Err(format!("Windows doesn't say whether notifications are on: {}", e.message())),
    }
}

/// Shows a message of Windows about one chat, in place of the last one of that
/// chat. `heard` runs on another thread with what the user did. It takes a
/// moment, so call it in a [`Job`](crate::jobs::Jobs).
pub fn notify(note: &Note, heard: impl Fn(Heard) + Send + Sync + 'static) -> Result<(), String> {
    if crate::win::testing() {
        return Ok(());
    }
    let named = lock(&APP).is_some();
    let app = app_id();
    if !named {
        // Windows shows messages only for an app it knows the name of, and a
        // name of its own is better than none.
        let _ = set_app(&app, None);
    }
    let (tag, group) = names(&note.group);
    let heard = Arc::new(heard);
    // SAFETY: a plain call, and this thread uses COM for nothing else.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(&app))
        .map_err(|e| format!("Windows knows no app called “{app}”: {}", e.message()))?;
    check_setting(notifier.Setting())?;
    let xml = XmlDocument::new().map_err(|e| format!("Windows can't create the notification: {}", e.message()))?;
    xml.LoadXml(&HSTRING::from(toast(note)))
        .map_err(|e| format!("Windows can't read the notification text: {}", e.message()))?;
    let shown = ToastNotification::CreateToastNotification(&xml)
        .map_err(|e| format!("Windows didn't accept the notification: {}", e.message()))?;
    let _ = shown.SetTag(&HSTRING::from(&tag));
    let _ = shown.SetGroup(&HSTRING::from(&group));
    shown
        .Activated(&TypedEventHandler::new(move |_, args: &Option<IInspectable>| {
            heard(answered(args).map_or(Heard::Opened, Heard::Reply));
            Ok(())
        }))
        .map_err(|e| format!("Windows can't report clicks on the notification: {}", e.message()))?;
    notifier.Show(&shown).map_err(|e| format!("Windows didn't show the notification: {}", e.message()))?;
    // The old one of this chat is taken out of Windows' hands, and this one is
    // kept, because a click on it is heard through this object.
    let mut live = lock(&LIVE);
    live.retain(|(shown, _)| shown != &tag);
    // A chat that is never read again must not keep its message for ever.
    if live.len() > 64 {
        live.remove(0);
    }
    live.push((tag, Keep(shown)));
    Ok(())
}

/// Takes the message of one chat out of the place Windows keeps messages.
pub fn withdraw(group: &str) {
    if crate::win::testing() {
        return;
    }
    let (tag, _) = names(group);
    lock(&LIVE).retain(|(shown, _)| shown != &tag);
    // SAFETY: a plain COM call, and this thread uses COM for nothing else.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let Ok(history) = ToastNotificationManager::History() else { return };
    let app = HSTRING::from(app_id());
    let tag = HSTRING::from(&tag);
    let _ = history.RemoveGroupedTagWithId(&tag, &tag, &app).or_else(|_| history.RemoveGroup(&tag));
}

/// The key of the programs that start with the user, and the name of this one.
const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
/// A portable one has another name and leaves the one that is installed alone.
fn named() -> PCWSTR {
    if crate::place::portable() { w!("WA Glass Portable") } else { w!("WA Glass") }
}

/// Says what Windows starts for this app, with the quoted path of this exe and
/// `--hidden`. With `None` it only reads: `true` when it is on and starts this
/// very exe.
pub fn autostart(on: Option<bool>) -> bool {
    if crate::win::testing() {
        return false;
    }
    let Ok(me) = std::env::current_exe() else { return false };
    let order = format!("\"{}\" --hidden", me.display());
    // SAFETY: the buffers are as long as said, and the keys are closed here.
    unsafe {
        match on {
            None => started() == Some(order),
            Some(true) => {
                let mut key = HKEY::default();
                if RegOpenKeyExW(HKEY_CURRENT_USER, RUN, 0, KEY_SET_VALUE, &mut key).0 != ERROR_SUCCESS.0 {
                    return false;
                }
                let value: Vec<u8> = order.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
                let done = RegSetValueExW(key, named(), 0, REG_SZ, Some(&value)).0 == ERROR_SUCCESS.0;
                let _ = RegCloseKey(key);
                done
            }
            Some(false) => {
                let mut key = HKEY::default();
                if RegOpenKeyExW(HKEY_CURRENT_USER, RUN, 0, KEY_SET_VALUE, &mut key).0 != ERROR_SUCCESS.0 {
                    return false;
                }
                let gone = RegDeleteValueW(key, named());
                let _ = RegCloseKey(key);
                // Nothing there is as good as taken away.
                gone.0 == ERROR_SUCCESS.0 || gone == ERROR_FILE_NOT_FOUND
            }
        }
    }
}

/// What Windows would start for this app, if anything.
fn started() -> Option<String> {
    let mut value = [0u16; 1024];
    let mut size = (value.len() * 2) as u32;
    let mut kind = REG_VALUE_TYPE::default();
    // SAFETY: the buffer is as long as said, and Windows writes no more.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            named(),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            Some(&mut kind),
            Some(value.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if read.0 != ERROR_SUCCESS.0 {
        return None;
    }
    let letters = (size as usize / 2).saturating_sub(1).min(value.len());
    Some(String::from_utf16_lossy(&value[..letters]))
}

/// Shows a message with a picture and a button that opens a web page, in place
/// of the last one. `app` is the name of the app and `icon` a PNG file. It takes
/// a moment, so call it in a [`Job`](crate::jobs::Jobs). `clicked` runs on
/// another thread.
pub fn announce(app: &str, icon: &Path, m: &Message, clicked: impl Fn() + Send + 'static) -> Result<(), String> {
    if crate::win::testing() {
        return Ok(());
    }
    set_app(app, Some(icon)).map_err(|e| e.message())?;
    try_announce(app, m, clicked).map_err(|e| e.message())
}

fn layout(m: &Message) -> String {
    let image = m.picture.as_ref().map(|p| safe(&p.to_string_lossy())).unwrap_or_default();
    let image = if image.is_empty() { image } else { format!("<image placement=\"hero\" src=\"{image}\"/>") };
    let page = m.page.as_ref().filter(|p| p.1.starts_with("https://"));
    let button = page.map_or(String::new(), |(label, page)| {
        let (label, page) = (safe(label), safe(page));
        format!("<actions><action content=\"{label}\" activationType=\"protocol\" arguments=\"{page}\"/></actions>")
    });
    format!(
        "<toast launch=\"show\"><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text>{image}</binding></visual>{button}</toast>",
        safe(&m.title),
        safe(&m.text)
    )
}

fn try_announce(app: &str, m: &Message, clicked: impl Fn() + Send + 'static) -> windows::core::Result<()> {
    // SAFETY: a plain call, and this thread uses COM for nothing else.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(layout(m)))?;
    let toast = ToastNotification::CreateToastNotification(&xml)?;
    toast.SetTag(&HSTRING::from("news"))?;
    toast.Activated(&TypedEventHandler::new(move |_, args: &Option<IInspectable>| {
        // The button opens the browser, not this window.
        let what = args.as_ref().and_then(|a| a.cast::<ToastActivatedEventArgs>().ok()).and_then(|a| a.Arguments().ok());
        if what.is_none_or(|w| !w.to_string().starts_with("https://")) {
            clicked();
        }
        Ok(())
    }))?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app))?.Show(&toast)?;
    // Clicks are heard as long as it is there.
    std::mem::forget(toast);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_notification_can_create_settings_but_cannot_override_them() {
        use windows::Win32::Foundation::{ERROR_NOT_FOUND, E_ACCESSDENIED};
        use windows::core::Error;
        assert!(check_setting(Err(Error::from_hresult(ERROR_NOT_FOUND.to_hresult()))).is_ok());
        assert!(check_setting(Ok(NotificationSetting::Enabled)).is_ok());
        assert!(check_setting(Ok(NotificationSetting::DisabledForApplication)).is_err());
        assert!(check_setting(Ok(NotificationSetting::DisabledForUser)).is_err());
        assert!(check_setting(Err(Error::from_hresult(E_ACCESSDENIED))).is_err());
    }

    #[test]
    fn messages_are_safe_text() {
        let page = Some(("Open & see".to_string(), "https://example.com/a?b=1&c=2".to_string()));
        let m = Message { title: "A & B".into(), text: "<1>".into(), page, ..Default::default() };
        let x = layout(&m);
        assert!(x.contains("<text>A &amp; B</text><text>&lt;1&gt;</text>"));
        assert!(x.contains("content=\"Open &amp; see\"") && x.contains("b=1&amp;c=2"));
        // Nothing but a web page is ever opened.
        let bad = Message { page: Some(("x".into(), "file:///C:/x.exe".into())), ..m };
        assert!(!layout(&bad).contains("action"));
    }

    #[test]
    fn the_badge_says_up_to_nine() {
        assert_eq!(label(0), "");
        assert_eq!(label(7), "7");
        assert_eq!(label(9), "9");
        assert_eq!(label(10), "9+");
        assert_eq!(label(1000), "9+");
    }

    #[test]
    fn a_note_is_safe_text() {
        let note = Note {
            title: "Ann & Bo".into(),
            text: "\"<hi>\"".into(),
            group: "chat 1".into(),
            image: Some(PathBuf::from("C:\\faces\\a b.png")),
            reply: Some("Write <here>".into()),
            silent: true,
        };
        let x = toast(&note);
        assert!(x.contains("<text>Ann &amp; Bo</text><text>&quot;&lt;hi&gt;&quot;</text>"));
        assert!(x.contains("hint-crop=\"circle\"") && x.contains("file:///C:/faces/a b.png"));
        assert!(x.contains("placeHolderContent=\"Write &lt;here&gt;\""));
        assert!(x.contains("arguments=\"reply\"") && x.contains("<audio silent=\"true\"/>"));
        // Without an answer field and with sound, neither is there.
        let plain = Note { reply: None, image: None, silent: false, ..note };
        let x = toast(&plain);
        assert!(!x.contains("actions") && !x.contains("silent") && !x.contains("image"));
    }

    #[test]
    fn tags_are_short_and_of_their_own() {
        for chat in ["", "a", "chat-1", "very long chat name that goes on and on and on and on and on"] {
            let (tag, group) = names(chat);
            assert!(!tag.is_empty() && tag.len() <= 64 && tag == group);
            assert!(tag.chars().all(|c| c.is_ascii_alphanumeric()));
        }
        assert_ne!(names("a").0, names("b").0);
        assert_eq!(names("a").0, names("a").0);
    }

    #[test]
    fn the_badge_is_drawn_without_leaving_anything() {
        let icon = draw(12).expect("a badge");
        assert!(!icon.is_invalid());
        // SAFETY: the icon is ours, and nothing else uses it.
        unsafe {
            let _ = DestroyIcon(icon);
        }
        // Nothing to say at 0, so no picture is drawn.
        assert!(draw(0).is_none());
    }

    #[test]
    fn the_badge_is_white_on_teal_and_round() {
        let size = 16;
        let at = |x: i32, y: i32| ((y * size + x) * 4) as usize;
        // Paper with no letters on it, so only the circle is left.
        let out = compose(size, &vec![0xffu8; (size * size * 4) as usize]);
        let middle = at(size / 2, size / 2);
        assert_eq!(&out[middle..middle + 3], &[TEAL.2, TEAL.1, TEAL.0]);
        assert_eq!(out[middle + 3], 255);
        // A corner is outside the circle, so nothing is there.
        assert_eq!(out[at(0, 0) + 3], 0);
        assert_eq!(out[at(size - 1, size - 1) + 3], 0);
        // Where a letter was drawn, the dark teal goes white.
        let mut inked = vec![0xffu8; (size * size * 4) as usize];
        inked[middle] = 0;
        let out = compose(size, &inked);
        assert_eq!(&out[middle..middle + 3], &[255, 255, 255]);
        assert_eq!(out[middle + 3], 255);
    }

    #[test]
    fn what_was_drawn_is_moved_to_the_middle() {
        let size = 16;
        // A dot near the top left corner of white paper.
        let mut paper = vec![0xffu8; (size * size * 4) as usize];
        let at = |x: i32, y: i32| ((y * size + x) * 4) as usize;
        paper[at(2, 3)] = 0;
        assert_eq!(middle_of_ink(&paper, size), (5, 4));
        let moved = square(&paper, size, (5, 4));
        assert_eq!(moved[at(7, 7)], 0);
        assert_eq!(moved[at(2, 3)], 0xff);
        // Paper with nothing on it stays where it is.
        assert_eq!(middle_of_ink(&vec![0xffu8; (size * size * 4) as usize], size), (0, 0));
        // Moving by nothing gives the same picture, and what falls off is gone.
        assert_eq!(square(&paper, size, (0, 0)), paper);
        assert_eq!(square(&paper, size, (-4, -4))[at(0, 0)], 0xff);
    }

    #[test]
    fn the_number_is_drawn_inside_the_circle() {
        let (size, pixels) = painted(8).expect("a badge");
        let mut pale = 0;
        for y in size / 4..size * 3 / 4 {
            for x in size / 4..size * 3 / 4 {
                let i = ((y * size + x) * 4) as usize;
                if pixels[i] > 200 && pixels[i + 1] > 200 && pixels[i + 2] > 200 {
                    pale += 1;
                }
            }
        }
        assert!(pale >= 6, "the number was not drawn: {pale} white pixels");
        // Two letters are still inside the circle.
        let (_, many) = painted(30).expect("a badge with 9+");
        assert_eq!(many.len(), pixels.len());
        assert!(draw(30).is_some());
    }
}
