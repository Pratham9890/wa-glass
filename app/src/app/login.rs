//! Linking an account: the QR code, a code for the phone number, the chats
//! arriving, and what to do when it did not work.

use glass_kit::prelude::*;
use glass_kit::rust_glass::accessibility::Role;
use glass_kit::rust_glass::context::Cursor;

use super::panel::Panel;
use super::people::{INK, MILK};
use crate::model::Login;

/// What was clicked.
#[derive(Clone, PartialEq, Debug)]
pub enum LoginAct {
    /// Only digits.
    Phone(String),
    Again,
    /// Stop adding this account.
    Leave,
}

/// What is said beside the main words.
const SOFT: Color = Color::white(0.74);
/// Said at the bottom of every state.
const UNOFFICIAL: &str = "Unofficial app. Your messages stay on this PC.";

const STEPS_QR: [&str; 3] = [
    "Open WhatsApp on your phone",
    "Tap Settings, then Linked devices",
    "Tap Link a device and scan this code",
];

const STEPS_CODE: [&str; 3] = [
    "Open WhatsApp on your phone",
    "Tap Linked devices, Link a device, Link with phone number",
    "Type this code",
];

#[derive(Default)]
pub struct LoginPage {
    pub panel: Panel,
    /// The number as typed. Digits only.
    phone: String,
    /// A number is asked for instead of the code.
    ask_phone: bool,
    /// What is wrong with the number, in plain words.
    wrong: Option<String>,
    /// The modules of the code that is shown.
    code: Qr,
}

/// The parts of the page that keep something while it moves.
struct Parts<'a> {
    phone: &'a mut String,
    ask_phone: &'a mut bool,
    wrong: &'a mut Option<String>,
    code: &'a mut Qr,
}

/// The modules of a QR code, worked out again only when the text changes.
#[derive(Default)]
struct Qr {
    text: String,
    /// How many modules there are on one side.
    side: usize,
    /// Row after row, `true` for a dark module.
    dark: Vec<bool>,
    /// The code before this one, while the new one fades in.
    was: Option<(usize, Vec<bool>)>,
    /// From the old code to the new one, 0 to 1.
    fade: Spring,
}

impl Qr {
    fn set(&mut self, text: &str) {
        if self.text == text {
            return;
        }
        self.text = text.to_string();
        let (side, dark) = match qrcode::QrCode::new(text.as_bytes()) {
            Ok(code) => (code.width(), code.to_colors().into_iter().map(|c| c != qrcode::Color::Light).collect()),
            // Not a code at all: nothing to show.
            Err(_) => (0, Vec::new()),
        };
        let was = if self.dark.is_empty() { None } else { Some((self.side, std::mem::take(&mut self.dark))) };
        self.was = was;
        self.side = side;
        self.dark = dark;
        // Nothing to cross-fade from the first time.
        self.fade.set(if self.was.is_some() { 0.0 } else { 1.0 });
    }

    /// How far the new code is in, from 0 to 1.
    fn step(&mut self, ctx: &mut Context, dt: f32) -> f32 {
        if self.fade.step(1.0, ctx.tuning(Tuning::SMOOTH), dt) {
            ctx.request_repaint();
        } else {
            self.was = None;
        }
        self.fade.value.clamp(0.0, 1.0)
    }

    /// The light plate and the modules on it, the old code fading out.
    fn draw(&self, ui: &mut Ui, plate: Rect, t: f32) {
        ui.painter().fill(plate, 18.0, MILK);
        if let Some((side, dark)) = &self.was {
            modules(ui, plate, *side, dark, 1.0 - t);
        }
        modules(ui, plate, self.side, &self.dark, t);
    }
}

/// One rectangle for every run of dark modules in a row, on a plate with four
/// modules of quiet zone around it.
fn modules(ui: &mut Ui, plate: Rect, side: usize, dark: &[bool], alpha: f32) {
    if side == 0 || alpha <= 0.01 {
        return;
    }
    let cell = plate.width() / (side + 8) as f32;
    let ink = INK.alpha(alpha);
    let mut p = ui.painter();
    for y in 0..side {
        let row = y * side;
        let mut x = 0;
        while x < side {
            if !dark[row + x] {
                x += 1;
                continue;
            }
            let start = x;
            while x < side && dark[row + x] {
                x += 1;
            }
            let at = vec2(plate.min.x + (4 + start) as f32 * cell, plate.min.y + (4 + y) as f32 * cell);
            p.fill(Rect::from_min_size(at, vec2(cell * (x - start) as f32, cell)), 0.0, ink);
        }
    }
}

impl LoginPage {
    /// `leave` tells whether there is another account to go back to.
    pub fn show(&mut self, ctx: &mut Context, shell: &mut Shell, state: &Login, leave: bool) -> Option<LoginAct> {
        // Smaller on a small window, and always inside the glass. On a low
        // sheet it also stays below the buttons of the window.
        let body = shell.body;
        let high = 470.0_f32.min(body.height() - 48.0).min((body.height() - 150.0).max(360.0));
        let size = vec2(760.0_f32.min(body.width() - 48.0), high);
        let target = Rect::from_center_size(body.center(), size);
        if let Login::Qr(text) = state {
            self.code.set(text);
        } else {
            self.ask_phone = false;
            self.wrong = None;
        }
        let LoginPage { panel, phone, ask_phone, wrong, code } = self;
        let mut parts = Parts { phone, ask_phone, wrong, code };
        let mut act = None;
        let was = panel.on;
        panel.show(ctx, shell, "login", target, true, |ui, shell| {
            act = page(ui, shell, state, leave, &mut parts);
        });
        // The panel closes with Escape by itself. With only this one account
        // it stays, otherwise that is a click on Close. One that was closing
        // before, as the account is linked now, goes on closing.
        if was && !panel.on {
            if leave {
                return Some(LoginAct::Leave);
            }
            panel.on = true;
            ctx.request_repaint();
        }
        act
    }
}

/// Everything on the panel. The caller opened it already.
fn page(ui: &mut Ui, shell: &Shell, state: &Login, leave: bool, p: &mut Parts) -> Option<LoginAct> {
    let inner = ui.max_rect;
    let x = inner.min.x;
    let mut act = None;

    // The small print at the bottom left.
    let foot = ui.layout_text(UNOFFICIAL, &TextStyle::new(11.5));
    let foot_at = vec2(x, inner.max.y - foot.size.y);
    if let Some(node) = ui.access(Id::new("unofficial"), Role::Label, Rect::from_min_size(foot_at, foot.size)) {
        node.label(UNOFFICIAL);
    }
    ui.painter().text(foot_at, &foot, Color::white(0.5));

    // Where the words of this state end.
    let bottom = foot_at.y - 16.0;
    if leave && tap(ui, Id::new("login close"), vec2(inner.max.x - 17.0, inner.min.y + 17.0), 34.0, Icon::Close, "Close", Color::TRANSPARENT, Color::WHITE) {
        act = Some(LoginAct::Leave);
    }
    // The button in the corner takes the top right of every state.
    let room = Rect { min: inner.min, max: vec2(inner.max.x - if leave { 52.0 } else { 0.0 }, bottom) };
    let wide = room.width();

    match state {
        Login::Starting => waiting(ui, room, "Connecting to WhatsApp", None),
        Login::Qr(_) => {
            let found = qr(ui, shell, room, p);
            act = act.or(found);
        }
        Login::Code(text) => {
            let found = code(ui, room, text);
            act = act.or(found);
        }
        Login::Linking => waiting(ui, room, "Phone found, linking", None),
        Login::Syncing(part) => {
            let (title, note) = ("Getting your chats from your phone", "Keep WhatsApp open on your phone. This can take a few minutes.");
            let block = tall(ui, wide, title, &title_style()) + 18.0 + 8.0 + 16.0 + tall(ui, wide, note, &body_style());
            let mut y = start(room, block);
            y += para(ui, vec2(x, y), wide, title, &title_style(), Color::WHITE) + 18.0;
            let bar = Rect::from_min_size(vec2(x, y), vec2(wide.min(360.0), 8.0));
            ui.in_rect("syncing", bar, |ui| {
                ui.add(ProgressBar::new(*part as f32 / 100.0).height(8.0));
            });
            y += 8.0 + 16.0;
            para(ui, vec2(x, y), wide, note, &body_style(), SOFT);
        }
        Login::Online => {
            let y = start(room, tall(ui, wide, "Linked", &title_style()));
            para(ui, vec2(x, y), wide, "Linked", &title_style(), Color::WHITE);
        }
        Login::Offline => {
            let (title, note) = ("No connection", "Trying again automatically");
            let block = tall(ui, wide, title, &title_style()) + 8.0 + tall(ui, wide, note, &body_style());
            let mut y = start(room, block);
            y += para(ui, vec2(x, y), wide, title, &title_style(), Color::WHITE) + 8.0;
            para(ui, vec2(x, y), wide, note, &body_style(), SOFT);
        }
        Login::RanOut => {
            if telling(ui, room, "The code expired", "", "Show a new code", "show a new code") {
                act = Some(LoginAct::Again);
            }
        }
        Login::LoggedOut => {
            let words = "Your chats stay on this PC. Link it again to go on.";
            if telling(ui, room, "This PC was unlinked", words, "Link again", "link again") {
                act = Some(LoginAct::Again);
            }
        }
        Login::Failed(why) => {
            if telling(ui, room, "That did not work", why, "Try again", "try again") {
                act = Some(LoginAct::Again);
            }
        }
    }
    act
}

/// The QR code at the right, the steps and the buttons at the left.
fn qr(ui: &mut Ui, shell: &Shell, room: Rect, p: &mut Parts) -> Option<LoginAct> {
    let mut act = None;
    let x = room.min.x;
    let side = 300.0_f32.min(room.height()).min(room.width() * 0.45).max(120.0);
    let plate = Rect::from_min_size(vec2(room.max.x - side, room.min.y + (room.height() - side) * 0.5), Vec2::splat(side));
    let left = (room.width() - side - 28.0).max(140.0);
    // Measured first, so the words and the steps lie in the middle.
    let mut block = tall(ui, left, "Link your phone", &title_style()) + 16.0;
    for step in STEPS_QR {
        block += tall(ui, left - 34.0, step, &body_style()).max(22.0) + 9.0;
    }
    let mut y = start(room, block + 10.0 + 30.0);
    y += para(ui, vec2(x, y), left, "Link your phone", &title_style(), Color::WHITE) + 16.0;
    for (i, step) in STEPS_QR.iter().enumerate() {
        y += numbered(ui, vec2(x, y), left, i + 1, step) + 9.0;
    }
    y += 10.0;
    let id = Id::new(if *p.ask_phone { "use the code" } else { "use a number" });
    let words = if *p.ask_phone { "Use the QR code instead" } else { "Use a phone number instead" };
    if buttons(ui, vec2(x, y), left, &[(words, id)]).is_some() {
        if *p.ask_phone {
            *p.ask_phone = false;
            *p.wrong = None;
            act = Some(LoginAct::Again);
        } else {
            *p.ask_phone = true;
            *p.wrong = None;
        }
    }
    if *p.ask_phone {
        act = number(ui, plate, p).or(act);
    } else {
        let dt = ui.ctx.dt * shell.pace;
        let t = p.code.step(ui.ctx, dt);
        p.code.draw(ui, plate, t);
    }
    act
}

/// The field for the number and the button that asks for a code.
fn number(ui: &mut Ui, plate: Rect, p: &mut Parts) -> Option<LoginAct> {
    let mut act = None;
    let (x, w) = (plate.min.x, plate.width());
    let field = Rect::from_min_size(vec2(x, plate.min.y + plate.height() * 0.34), vec2(w, 44.0));
    ui.painter().fill(field, 16.0, Color::white(0.12));

    let high = ui.ctx.theme.control_height;
    let mid = field.center().y;
    let at = Rect { min: vec2(field.min.x + 14.0, mid - high * 0.5), max: vec2(field.max.x - 14.0, mid + high * 0.5) };
    let mut text = Ui::new(ui.ctx, ui.layer, Id::new("phone"), at);
    (text.surface, text.opacity, text.clip) = (ui.surface, ui.opacity, field);
    let before = p.phone.clone();
    let e = text.add(TextEdit::new(&mut *p.phone).bare().width(w - 28.0));
    if let Some(node) = text.access(Id::new("phone label"), Role::Label, e.rect) {
        node.label("Phone number");
    }
    if before != *p.phone {
        // Digits only, as the phone keeps them.
        let digits: String = p.phone.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits != *p.phone {
            *p.phone = digits;
        }
        *p.wrong = None;
        ui.ctx.request_repaint();
    }
    if p.phone.is_empty() {
        let hint = ui.layout_text("+49 151 23456789", &body_style());
        ui.painter().text(vec2(field.min.x + 15.0, mid - hint.size.y * 0.5), &hint, SOFT);
    }

    let mut y = field.max.y + 12.0;
    if let Some(wrong) = p.wrong.as_deref() {
        y += para(ui, vec2(x, y), w, wrong, &body_style(), SOFT) + 10.0;
    }
    if buttons(ui, vec2(x, y), w, &[("Get code", Id::new("get code"))]).is_some() {
        let digits = p.phone.chars().filter(|c| c.is_ascii_digit()).count();
        *p.wrong = match digits {
            0 => Some("Type your number with the country code first.".to_string()),
            1..=7 => Some("That is too short. A phone number has at least 8 digits.".to_string()),
            8..=15 => None,
            _ => Some("That is too long. A phone number has at most 15 digits.".to_string()),
        };
        if p.wrong.is_none() {
            act = Some(LoginAct::Phone(p.phone.clone()));
        }
        ui.ctx.request_repaint();
    }
    act
}

/// The eight characters in two groups of four, and the steps to type them.
fn code(ui: &mut Ui, room: Rect, text: &str) -> Option<LoginAct> {
    let mut act = None;
    let x = room.min.x;
    let wide = room.width();
    let letters: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).take(8).collect();
    // Measured first, so the plates and the steps lie in the middle.
    let mut block = tall(ui, wide, "Type this code on your phone", &title_style()) + 18.0 + 72.0 + 22.0;
    for step in STEPS_CODE {
        block += tall(ui, wide - 34.0, step, &body_style()).max(22.0) + 9.0;
    }
    let mut y = start(room, block + 10.0 + 30.0);
    y += para(ui, vec2(x, y), wide, "Type this code on your phone", &title_style(), Color::WHITE) + 18.0;

    let side = ((wide - 12.0) * 0.5).min(170.0);
    for (i, group) in letters.chunks(4).enumerate() {
        let plate = Rect::from_min_size(vec2(x + i as f32 * (side + 12.0), y), vec2(side, 72.0));
        let words: String = group.iter().collect();
        let l = ui.layout_text(&words, &TextStyle::new(30.0).mono().weight(Weight::Semibold));
        ui.painter().fill(plate, 16.0, Color::white(0.13));
        ui.painter().text_centered(plate, &l, Color::WHITE, 1.0);
        if let Some(node) = ui.access(Id::new(("code part", i)), Role::Label, plate) {
            node.label(&words);
        }
    }
    y += 72.0 + 22.0;
    for (i, step) in STEPS_CODE.iter().enumerate() {
        y += numbered(ui, vec2(x, y), wide, i + 1, step) + 9.0;
    }
    y += 10.0;
    let buttons_at = vec2(x, y);
    let copy = Id::new("copy code");
    let again = Id::new("use the code");
    if let Some(hit) = buttons(ui, buttons_at, wide, &[("Copy code", copy), ("Use the QR code instead", again)]) {
        if hit == copy {
            let letters: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            ui.ctx.copy_text(letters);
        } else {
            act = Some(LoginAct::Again);
        }
    }
    act
}

/// A title, some words and one flat button under them. Returns whether the
/// button was clicked.
fn telling(ui: &mut Ui, room: Rect, title: &str, words: &str, button: &str, id: &str) -> bool {
    let (x, wide) = (room.min.x, room.width());
    let more = if words.is_empty() { 0.0 } else { tall(ui, wide, words, &body_style()) + 14.0 };
    let mut y = start(room, tall(ui, wide, title, &title_style()) + more + 10.0 + 30.0);
    y += para(ui, vec2(x, y), wide, title, &title_style(), Color::WHITE) + 10.0;
    if !words.is_empty() {
        y += para(ui, vec2(x, y), wide, words, &body_style(), SOFT) + 14.0;
    }
    buttons(ui, vec2(x, y), wide, &[(button, Id::new(id))]).is_some()
}

/// A spinner, the title beside it, and words under it.
fn waiting(ui: &mut Ui, room: Rect, title: &str, note: Option<&str>) {
    let (x, wide) = (room.min.x, room.width());
    let title_h = tall(ui, (wide - 42.0).max(60.0), title, &title_style()).max(30.0);
    let note_h = note.map_or(0.0, |n| tall(ui, wide, n, &body_style()) + 12.0);
    let y = start(room, title_h + note_h);
    let at = Rect::from_min_size(vec2(x, y + 2.0), vec2(32.0, 32.0));
    ui.in_rect(("spinner", title), at, |ui| {
        ui.add(Spinner::new().size(24.0));
    });
    para(ui, vec2(x + 42.0, y + 4.0), (wide - 42.0).max(60.0), title, &title_style(), Color::WHITE);
    if let Some(note) = note {
        para(ui, vec2(x, y + title_h + 12.0), wide, note, &body_style(), SOFT);
    }
}

/// Flat buttons side by side. Returns the id of the one that was clicked.
fn buttons(ui: &mut Ui, at: Vec2, width: f32, list: &[(&str, Id)]) -> Option<Id> {
    let area = Rect::from_min_size(at, vec2(width, 40.0));
    let mut hit = None;
    ui.row_in_rect("buttons", area, |ui| {
        ui.spacing = 10.0;
        for (words, id) in list {
            let r = small_button(ui, *id, words, false);
            ui.ctx.focusable(*id);
            if ui.ctx.shows_focus(*id) {
                ui.painter().stroke(r.rect.expand(1.0), Corner::Capsule, 2.0, Color::WHITE);
            }
            if r.clicked {
                hit = Some(*id);
            }
        }
    });
    hit
}

/// One step, its number in a small plate, and how high it is.
fn numbered(ui: &mut Ui, at: Vec2, width: f32, n: usize, text: &str) -> f32 {
    let l = ui.layout_text(text, &TextStyle::new(14.0).wrap((width - 34.0).max(40.0)));
    let dot = Rect::from_center_size(vec2(at.x + 11.0, at.y + 11.0), Vec2::splat(22.0));
    let number = ui.layout_text(&n.to_string(), &TextStyle::new(12.5).weight(Weight::Semibold));
    if let Some(node) = ui.access(Id::new(("login step", text)), Role::Label, Rect::from_min_size(vec2(at.x + 34.0, at.y), l.size)) {
        node.label(text);
    }
    let mut p = ui.painter();
    p.fill(dot, Corner::Capsule, Color::white(0.13));
    p.text_centered(dot, &number, Color::WHITE, 1.0);
    p.text(vec2(at.x + 34.0, at.y), &l, Color::WHITE);
    l.size.y.max(22.0)
}

/// Writes `text` below each other in `width` from `at`, and returns the height.
fn para(ui: &mut Ui, at: Vec2, width: f32, text: &str, style: &TextStyle, color: Color) -> f32 {
    let l = ui.layout_text(text, &style.wrap(width.max(40.0)));
    if let Some(node) = ui.access(Id::new(("login words", text)), Role::Label, Rect::from_min_size(at, l.size)) {
        node.label(text);
    }
    ui.painter().text(at, &l, color);
    l.size.y
}

/// Where something of this height starts, so it lies in the middle of `room`.
fn start(room: Rect, high: f32) -> f32 {
    room.min.y + ((room.height() - high) * 0.5).max(0.0)
}

/// How high `text` is when it is broken at `width`.
fn tall(ui: &mut Ui, width: f32, text: &str, style: &TextStyle) -> f32 {
    ui.layout_text(text, &style.wrap(width.max(40.0))).size.y
}

fn title_style() -> TextStyle {
    TextStyle::new(22.0).weight(Weight::Semibold)
}

fn body_style() -> TextStyle {
    TextStyle::new(14.0)
}

/// A flat round button on glass. Glass never lies on glass.
#[allow(clippy::too_many_arguments)]
fn tap(ui: &mut Ui, id: Id, at: Vec2, size: f32, icon: Icon, name: &str, plate: Color, ink: Color) -> bool {
    let rect = Rect::from_center_size(at, Vec2::splat(size));
    let r = ui.interact(id, rect, Sense::Click);
    ui.ctx.focusable(id);
    if let Some(n) = ui.access(id, Role::Button, rect) {
        n.label(name);
    }
    if r.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let over = ui.ctx.animate_bool(id.with("over"), r.hovered, Tuning::SNAP);
    let down = ui.ctx.animate_bool(id.with("down"), r.held, Tuning::PRESS);
    let focus = ui.ctx.shows_focus(id);
    let mut p = ui.painter();
    let shape = Rect::from_center_size(at, Vec2::splat(size * (1.0 - 0.08 * down)));
    if plate.a > 0.0 {
        p.fill(shape, Corner::Capsule, plate);
    }
    p.fill(shape, Corner::Capsule, Color::white(0.16 * over));
    p.icon(at, 20.0 * (1.0 - 0.08 * down), icon, ink);
    if focus {
        p.stroke(rect.expand(1.0), Corner::Capsule, 2.0, Color::WHITE);
    }
    r.clicked
}
