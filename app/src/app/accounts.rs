//! The button with your letter at the top right, and the panel with all
//! accounts.

use glass_kit::prelude::*;
use glass_kit::rust_glass::accessibility::Role;
use glass_kit::rust_glass::context::Cursor;

use super::panel::Panel;
use super::people::INK;
use crate::model::{Account, Login};

/// What was clicked.
#[derive(Clone, PartialEq, Debug)]
pub enum AccountAct {
    /// The key of an account.
    Switch(String),
    Add,
    /// Your profile and the settings.
    You,
    /// The key of an account.
    LogOut(String),
}

/// What is said beside the main words.
const SOFT: Color = Color::white(0.74);
/// Every account gets one of these, so they can be told apart.
const TINTS: [u32; 6] = [0xffb36b, 0x62d6d1, 0xafa2ff, 0xff93ab, 0xe6e070, 0x86c4ff];
/// Height of a row without the question, and with it.
const ROW: f32 = 64.0;
const ASKING: f32 = 98.0;
/// Room for five rows, then the list scrolls.
const MOST: f32 = 5.0 * ROW + 4.0 * 8.0;

#[derive(Default)]
pub struct AccountsPage {
    pub panel: Panel,
    /// 1 while the bar is away: the button goes with it.
    pub hidden: f32,
    /// The account whose log out is being asked about.
    ask: Option<String>,
}

/// Where the button is: the first one in the bar at the bottom left.
pub fn button(body: Rect) -> Rect {
    Rect::from_center_size(vec2(body.min.x + 43.0, body.max.y - 52.0), Vec2::splat(34.0))
}

impl AccountsPage {
    pub fn show(&mut self, ctx: &mut Context, shell: &mut Shell, all: &[Account], current: &str) -> Option<AccountAct> {
        let body = shell.body;
        // A full screen chat takes the button with it.
        if self.hidden > 0.5 && self.panel.on {
            self.panel.close();
        }
        if self.hidden > 0.98 && !self.panel.there() {
            return None;
        }
        let now = all.iter().find(|a| a.key == current);
        let other: u32 = all.iter().filter(|a| a.key != current).map(|a| a.unread).sum();
        let button = button(shell.sheet_at);
        let at = button.center();
        // The letter and the color come from the name, so they stay the same
        // for every account.
        let name = now.map(label_of).unwrap_or_else(|| "?".to_string());
        let letter = letter_of_name(&name);
        let tint = color_of(&name);

        // The button lies in a layer of its own, above everything else.
        let layer = ctx.layer(Id::new("accounts button"), Order::Bar);
        let mut ui = Ui::new(ctx, layer, Id::new("accounts button"), body);
        ui.opacity = 1.0 - self.hidden;
        ui.enabled = self.hidden < 0.5;
        let id = Id::new("accounts button");
        let r = ui.interact(id, button, Sense::Click);
        ui.ctx.focusable(id);
        if let Some(node) = ui.access(id, Role::Button, button) {
            node.label("Accounts");
        }
        if r.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        let over = ui.ctx.animate_bool(id.with("over"), r.hovered, Tuning::SNAP);
        let down = ui.ctx.animate_bool(id.with("down"), r.held, Tuning::PRESS);
        let focus = ui.ctx.shows_focus(id);
        let face = ui.layout_text(&letter, &TextStyle::new(17.0).weight(Weight::Semibold));
        let count = ui.layout_text(&other.to_string(), &TextStyle::new(11.5).weight(Weight::Semibold));
        let shape = Rect::from_center_size(at, Vec2::splat(button.width() * (1.0 - 0.06 * down)));
        let mut p = ui.painter();
        p.fill(shape, Corner::Capsule, tint);
        p.fill(shape, Corner::Capsule, Color::white(0.18 * over));
        p.text_centered(shape, &face, INK, 1.0);
        if other > 0 {
            let wide = (count.size.x + 12.0).max(20.0);
            let dot = Rect::from_min_size(vec2(button.max.x - wide * 0.5 + 1.0, button.min.y - 5.0), vec2(wide, 19.0));
            p.fill(dot, Corner::Capsule, Color::white(0.92));
            p.text_centered(dot, &count, INK, 1.0);
        }
        if focus {
            p.stroke(button.expand(2.0), Corner::Capsule, 2.0, Color::WHITE);
        }
        if r.clicked {
            if self.panel.on {
                self.panel.close();
            } else {
                self.panel.open(button);
            }
        }

        // The list stands above the button.
        let mut rows = 0.0;
        for (i, a) in all.iter().enumerate() {
            if i > 0 {
                rows += 8.0;
            }
            rows += height_of(self.ask.as_deref() == Some(a.key.as_str()));
        }
        let low = body.max.y - 92.0;
        let room = (low - body.min.y - 24.0 - 90.0).max(70.0);
        let list = rows.min(MOST).min(room - 42.0);
        let width = 360.0_f32.min(body.width() - 48.0);
        let left = body.min.x + 18.0;
        let target = Rect { min: vec2(left, low - list - 132.0), max: vec2(left + width, low) };

        let AccountsPage { panel, ask, .. } = self;
        let mut act = None;
        panel.show(ctx, shell, "accounts", target, false, |ui, _shell| {
            let inner = ui.max_rect;
            ScrollArea::new().id("accounts rows").height(list).show(ui, |ui| {
                ui.spacing = 8.0;
                for a in all {
                    row(ui, a, current, ask, &mut act);
                }
            });
            // No account is under the last one: a new one goes here.
            let plus = Rect::from_min_size(vec2(inner.min.x, inner.max.y - 34.0), vec2(inner.width(), 34.0));
            if quiet_row(ui, plus.translate(vec2(0.0, -42.0)), Icon::User, "Profile and settings") {
                act = Some(AccountAct::You);
            }
            if quiet_row(ui, plus, Icon::Plus, "Add account") {
                act = Some(AccountAct::Add);
            }
        });
        // After these two the panel is gone.
        if matches!(act, Some(AccountAct::Switch(_)) | Some(AccountAct::Add)) {
            panel.close();
            ctx.request_repaint();
        }
        act
    }
}

/// One account, or the question whether to log it out.
fn row(ui: &mut Ui, a: &Account, current: &str, ask: &mut Option<String>, act: &mut Option<AccountAct>) {
    let asking = ask.as_deref() == Some(a.key.as_str());
    let r = ui.allocate(vec2(ui.available_width(), height_of(asking)));
    let id = Id::new(("account", &a.key));
    let click = ui.interact(id, r, Sense::Click);
    let now = a.key == current;
    let name = label_of(a);
    if click.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let over = ui.ctx.animate_bool(id.with("over"), click.hovered, Tuning::SNAP);
    let plate = if now { 0.17 } else { 0.08 + 0.05 * over };
    ui.painter().fill(r, 16.0, Color::white(plate));
    if ui.ctx.shows_focus(id) {
        ui.painter().stroke(r.shrink(1.0), 16.0, 2.0, Color::WHITE);
    }

    // Asking first, as the messages on this PC go with it. It stands in the
    // place of the row, so the question is not mixed up with a name.
    if asking {
        let asks = "Log out here? Your messages on this PC are deleted.";
        let l = ui.layout_text(asks, &TextStyle::new(13.5).wrap(r.width() - 40.0));
        ui.painter().text(vec2(r.min.x + 18.0, r.min.y + 14.0), &l, Color::WHITE);
        if let Some(node) = ui.access(Id::new(("asks", &a.key)), Role::Label, Rect::from_min_size(vec2(r.min.x + 18.0, r.min.y + 14.0), l.size)) {
            node.label(asks);
        }
        let out = Id::new(("log out now", &a.key));
        let keep = Id::new(("keep", &a.key));
        let buttons_at = vec2(r.min.x + 18.0, r.min.y + 52.0);
        match text_buttons(ui, buttons_at, r.width() - 36.0, &[("Log out", out), ("Cancel", keep)]) {
            Some(hit) if hit == out => {
                *act = Some(AccountAct::LogOut(a.key.clone()));
                // The question is answered, the row goes back to normal.
                *ask = None;
            }
            Some(_) => *ask = None,
            None => {}
        }
        return;
    }

    // The letter, then the name and how the account is doing.
    let dot = Rect::from_center_size(vec2(r.min.x + 26.0, r.min.y + 32.0), Vec2::splat(34.0));
    let face = ui.layout_text(&letter_of_name(&name), &TextStyle::new(15.0).weight(Weight::Semibold));
    let left = r.min.x + 52.0;
    let unread = a.unread.to_string();
    let badge = ui.layout_text(&unread, &TextStyle::new(11.5).weight(Weight::Semibold));
    let badge_wide = (badge.size.x + 12.0).max(22.0);
    let narrow = r.max.x - left - 8.0 - 30.0 - 12.0 - badge_wide - 8.0;
    let words = fit(ui, &name, &TextStyle::new(14.0).weight(Weight::Semibold), narrow.max(40.0));
    let state = ui.layout_text(state_of(&a.login), &TextStyle::new(12.5));

    ui.painter().fill(dot, Corner::Capsule, color_of(&name));
    ui.painter().text_centered(dot, &face, INK, 1.0);
    ui.painter().text(vec2(left, r.min.y + 14.0), &words, Color::WHITE);
    ui.painter().text(vec2(left, r.min.y + 35.0), &state, SOFT);
    if let Some(node) = ui.access(id, Role::Button, r) {
        node.label(&format!("{name}, {}", state_of(&a.login)));
    }
    if a.unread > 0 {
        let capsule = Rect::from_center_size(vec2(r.max.x - 8.0 - 30.0 - 12.0 - badge_wide * 0.5, r.min.y + 32.0), vec2(badge_wide, 20.0));
        ui.painter().fill(capsule, Corner::Capsule, Color::white(0.92));
        ui.painter().text_centered(capsule, &badge, INK, 1.0);
    }

    // The way out of an account, out of the way of the row itself.
    let out_at = Rect::from_center_size(vec2(r.max.x - 8.0 - 15.0, r.min.y + 32.0), Vec2::splat(30.0));
    let out_id = id.with("log out");
    let click_out = quiet(ui, out_id, out_at, Icon::Leave, &format!("Log out {name}"));
    ui.ctx.focusable(out_id);
    if ui.ctx.shows_focus(out_id) {
        ui.painter().stroke(out_at.expand(1.0), Corner::Capsule, 2.0, Color::WHITE);
    }
    if click_out.clicked {
        *ask = Some(a.key.clone());
        ui.ctx.request_repaint();
    } else if click.clicked {
        *act = Some(AccountAct::Switch(a.key.clone()));
    }
}

/// A row at the bottom of the panel.
fn quiet_row(ui: &mut Ui, at: Rect, icon: Icon, name: &str) -> bool {
    let id = Id::new(("accounts row", name));
    let r = ui.interact(id, at, Sense::Click);
    ui.ctx.focusable(id);
    if let Some(node) = ui.access(id, Role::Button, at) {
        node.label(name);
    }
    if r.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let over = ui.ctx.animate_bool(id.with("over"), r.hovered, Tuning::SNAP);
    let focus = ui.ctx.shows_focus(id);
    let words = ui.layout_text(name, &TextStyle::new(13.5).weight(Weight::Semibold));
    let mut p = ui.painter();
    p.fill(at, 14.0, Color::white(0.08 + 0.06 * over));
    p.icon(vec2(at.min.x + 24.0, at.center().y), 17.0, icon, Color::WHITE);
    p.text(vec2(at.min.x + 46.0, at.center().y - words.size.y * 0.5), &words, Color::WHITE);
    if focus {
        p.stroke(at.shrink(1.0), 14.0, 2.0, Color::WHITE);
    }
    r.clicked
}

/// Flat buttons side by side. Returns the id of the one that was clicked.
fn text_buttons(ui: &mut Ui, at: Vec2, width: f32, list: &[(&str, Id)]) -> Option<Id> {
    let area = Rect::from_min_size(at, vec2(width, 38.0));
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

/// How high the row of this account is.
fn height_of(asking: bool) -> f32 {
    if asking { ASKING } else { ROW }
}

/// What the account is called: a phone number has no name.
fn label_of(a: &Account) -> String {
    if !a.name.is_empty() {
        return a.name.clone();
    }
    if !a.phone.is_empty() {
        return format!("+{}", a.phone);
    }
    "Account".to_string()
}

/// The first letter of a name, as it is written in the circle.
fn letter_of_name(name: &str) -> String {
    name.chars().find(|c| c.is_alphanumeric()).map_or_else(|| "?".to_string(), |c| c.to_uppercase().collect())
}

/// A color of its own for every account, from its name.
fn color_of(name: &str) -> Color {
    let mut n: u32 = 0;
    for b in name.bytes() {
        n = n.wrapping_mul(31).wrapping_add(b as u32);
    }
    Color::hex(TINTS[n as usize % TINTS.len()])
}

/// How the account is doing, in plain words.
pub fn state_of(login: &Login) -> &'static str {
    match login {
        Login::Online => "Connected",
        Login::Offline => "No connection",
        Login::Syncing(_) => "Loading chats",
        Login::LoggedOut => "Unlinked. Click to link again.",
        Login::Starting | Login::Qr(_) | Login::Code(_) | Login::Linking | Login::RanOut | Login::Failed(_) => "Not linked yet",
    }
}
