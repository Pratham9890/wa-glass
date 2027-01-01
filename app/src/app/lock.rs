//! The password of this app: what is behind it is only drawn once it was
//! typed. It keeps curious people out, not somebody who reads the disk.

use std::time::Instant;

use glass_kit::prelude::*;
use glass_kit::win;

use super::form::{self, End};
use super::panel::Panel;
use super::pond::Place;
use super::Pools;

/// After so many minutes without you, 0: only when it starts.
pub const AFTER: [(u32, &str); 5] = [(0, "Only at start"), (1, "1 minute"), (5, "5 minutes"), (30, "30 minutes"), (120, "2 hours")];
/// Shorter ones are guessed.
const LEAST: usize = 4;

#[derive(Clone, Copy, PartialEq, Hash, Debug, Default)]
pub enum How {
    #[default]
    Shut,
    /// The password was typed: locked chats can be seen.
    Open,
}

pub struct Lock {
    /// What the password is compared with: salt and result, as letters.
    set: Option<String>,
    /// The whole app is locked now.
    pub on: bool,
    pub how: How,
    pub after: u32,
    used: Instant,
    panel: Panel,
    text: String,
    again: String,
    /// So many wrong ones, and no new try before this time.
    wrong: u32,
    /// Asked once whether everything may go because it was forgotten.
    sure: bool,
    until: f64,
    says: String,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(t: &str) -> Vec<u8> {
    t.as_bytes().chunks_exact(2).filter_map(|p| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok()).collect()
}

/// What is kept instead of the password.
pub fn seal(password: &str) -> Option<String> {
    let salt = win::random::<16>()?;
    Some(format!("{}:{}", hex(&salt), hex(&win::stretch(password, &salt)?)))
}

pub fn fits(sealed: &str, password: &str) -> bool {
    let Some((salt, want)) = sealed.split_once(':') else { return false };
    let Some(got) = win::stretch(password, &unhex(salt)) else { return false };
    let want = unhex(want);
    // Every byte is compared, so the time says nothing.
    want.len() == got.len() && want.iter().zip(&got).fold(0, |d, (a, b)| d | (a ^ b)) == 0
}

impl Lock {
    pub fn new(shell: &Shell, made_up: bool) -> Self {
        let set = shell.settings.get("lock").map(String::from).filter(|t| t.contains(':') && !made_up);
        let mut panel = Panel::default();
        if set.is_some() {
            panel.open(Rect::from_center_size(shell.body.center(), Vec2::splat(60.0)));
        }
        Self {
            on: set.is_some(),
            set,
            how: How::Shut,
            after: shell.settings.read("lock after").unwrap_or(0),
            used: Instant::now(),
            panel,
            text: String::new(),
            again: String::new(),
            wrong: 0,
            sure: false,
            until: 0.0,
            says: String::new(),
        }
    }
    pub fn is_set(&self) -> bool {
        self.set.is_some()
    }
    /// Locked chats are hidden again.
    pub fn forget(&mut self) {
        self.how = How::Shut;
        self.text.clear();
        self.again.clear();
        self.says.clear();
    }
    /// Whether what was typed is the password. After some wrong ones it
    /// takes longer and longer.
    fn try_it(&mut self, now: f64) -> bool {
        if now < self.until {
            self.says = format!("Try again in {:.0} seconds", (self.until - now).ceil());
            return false;
        }
        let text = std::mem::take(&mut self.text);
        if self.set.as_ref().is_some_and(|s| fits(s, &text)) {
            (self.wrong, self.sure, self.says) = (0, false, String::new());
            return true;
        }
        self.wrong += 1;
        self.says = "Wrong password".into();
        if self.wrong >= 5 {
            self.until = now + 10.0 * (self.wrong - 4) as f64;
        }
        false
    }
}

/// A field that shows dots. Returns whether Enter was pressed in it.
fn secret(ui: &mut Ui, key: &'static str, text: &mut String, hint: &str, focus: &mut bool) -> bool {
    let w = ui.available_width();
    let plate = ui.allocate(vec2(w, 42.0));
    ui.painter().fill(plate, 14.0, Color::white(0.12));
    let inner = Rect { min: plate.min + vec2(14.0, 3.0), max: plate.max - vec2(12.0, 3.0) };
    let empty = text.is_empty();
    // The field lets go of the keyboard at Enter, so look before it does.
    let (held, enter) = (ui.ctx.focused(), ui.ctx.input.key(Key::Enter));
    let r = ui.in_rect(("secret", key), inner, |ui| ui.add(TextEdit::new(text).password().bare().width(inner.width())));
    if empty {
        let l = fit(ui, hint, &TextStyle::new(ui.ctx.theme.body_size), inner.width() - 8.0);
        ui.painter().text(vec2(inner.min.x + 1.0, inner.center().y - l.size.y * 0.5), &l, Color::white(0.7));
    }
    if let Some(n) = ui.access(Id::new(("secret label", key)), Role::Label, plate) {
        n.label(hint);
    }
    if std::mem::take(focus) {
        ui.ctx.set_focus(Some(r.id));
        ui.ctx.request_repaint();
    }
    enter && held == Some(r.id)
}

impl Pools {
    pub(super) fn lock_now(&mut self, ctx: &mut Context, shell: &mut Shell) {
        if !self.lock.is_set() || self.lock.on {
            return;
        }
        if shell.side_there() {
            self.aside_ends(ctx, shell);
        }
        self.delete_now();
        self.reset();
        self.sheets.left.close();
        self.sheets.right.close();
        self.pond_close();
        self.board_close();
        self.look.panel.close();
        self.pick.panel.close();
        self.list.close();
        self.accounts_page.panel.close();
        self.voice.stop();
        self.lock.forget();
        self.lock.on = true;
        self.teller.sounds.play(crate::app::sounds::Cue::Locked);
        self.lock.panel.open(Rect::from_center_size(shell.body.center(), Vec2::splat(60.0)));
        self.sheets.focus = true;
        ctx.request_repaint();
    }

    /// Locks after a while without you. Also while only the notch is there.
    pub(super) fn lock_waits(&mut self, ctx: &mut Context, shell: &mut Shell) {
        let used = !ctx.input.keys.is_empty() || ctx.input.delta != Vec2::ZERO || self.called();
        if used {
            self.lock.used = Instant::now();
        }
        if self.lock.is_set() && !self.lock.on && self.lock.after > 0 {
            let left = self.lock.after as f64 * 60.0 - self.lock.used.elapsed().as_secs_f64();
            if left <= 0.0 {
                self.lock_now(ctx, shell);
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left + 0.1));
            }
        }
    }

    /// In every frame: whether nothing else may be drawn. Also locks after a
    /// while without you.
    pub(super) fn locked(&mut self, ctx: &mut Context, shell: &mut Shell) -> bool {
        self.lock_waits(ctx, shell);
        if !self.lock.on && !self.lock.panel.there() {
            return false;
        }
        let room = shell.room(ctx);
        // Nobody may stay locked out for ever: after some wrong ones it can
        // start anew, without what is on this PC.
        let lost = self.lock.wrong >= 5;
        let size = vec2(330.0f32.min(room.width() - 20.0), if lost { 352.0 } else { 236.0 });
        let target = Rect::from_center_size(room.center(), size);
        let mut panel = std::mem::take(&mut self.lock.panel);
        let (mut try_it, mut anew) = (false, false);
        // It has nothing to go back to.
        ctx.input.take_key(Key::Escape);
        panel.show(ctx, shell, "locked", target, true, |ui, _| {
            let c = ui.max_rect.center().x;
            let y = ui.max_rect.min.y;
            ui.painter().fill(Rect::from_center_size(vec2(c, y + 24.0), Vec2::splat(48.0)), Corner::Capsule, Color::white(0.14));
            ui.painter().icon(vec2(c, y + 24.0), 24.0, Icon::Lock, Color::WHITE);
            ui.space(56.0);
            form::title(ui, "WA Glass is locked");
            ui.space(4.0);
            let mut focus = std::mem::take(&mut self.sheets.focus);
            try_it |= secret(ui, "unlock", &mut self.lock.text, "Password", &mut focus);
            ui.space(2.0);
            try_it |= form::main(ui, if self.lock.says.is_empty() { "Unlock" } else { &self.lock.says }, true);
            if lost {
                // The way out comes when it is needed.
                let again = ui.ctx.animate_bool(Id::new("lost"), lost, Tuning::SMOOTH).clamp(0.0, 1.0);
                if again > 0.02 {
                    let all = ui.opacity;
                    ui.opacity *= again;
                    ui.space(4.0);
                    form::words(ui, if self.lock.sure { "This logs out all accounts and deletes their messages from this PC. Your phone keeps them." } else { "Forgot your password?" });
                    if form::bad(ui, if self.lock.sure { "Yes, reset" } else { "Reset and link again" }) {
                        anew = std::mem::replace(&mut self.lock.sure, true);
                    }
                    ui.opacity = all;
                }
            }
        });
        self.lock.panel = panel;
        if anew && self.lock.on {
            // The one that is shown goes last, so no other opens for a moment.
            let mut keys: Vec<String> = self.office.all.iter().map(|a| a.info.key.clone()).collect();
            let now = self.office.key();
            keys.sort_by_key(|k| *k == now);
            for key in keys {
                self.log_out(ctx, shell, &key);
            }
            shell.settings.remove("lock");
            (self.lock.set, self.lock.on, self.lock.wrong, self.lock.sure) = (None, false, 0, false);
            self.lock.forget();
            self.lock.panel.close();
            self.dirty = true;
            ctx.request_repaint();
            return false;
        }
        if try_it && self.lock.on {
            if self.lock.try_it(ctx.time) {
                self.lock.on = false;
                self.teller.sounds.play(crate::app::sounds::Cue::Unlocked);
                self.lock.used = Instant::now();
                self.lock.panel.close();
                self.dirty = true;
            } else {
                self.teller.sounds.play(crate::app::sounds::Cue::Warning);
                self.sheets.focus = true;
            }
            ctx.request_repaint();
        }
        self.lock.on
    }

    /// The fields beside the ring, see `pond/small.rs`.
    pub(super) fn lock_page(&mut self, ui: &mut Ui, shell: &mut Shell) {
        // The question for the password makes way for the page, and back.
        super::trade::trade(ui, Id::new("lock page"), self.lock.how, vec2(0.0, 12.0));
        let set = self.lock.is_set();
        if set && self.lock.how == How::Shut {
            self.ask_password(ui);
            return;
        }
        if set {
            form::head(ui, "Change password");
        } else {
            form::words(ui, "Lock the app with a password, and hide single chats. If you forget it, you have to link this PC to your phone again.");
        }
        let mut no = false;
        secret(ui, "new", &mut self.lock.text, "New password", &mut no);
        let enter = secret(ui, "again", &mut self.lock.again, "Repeat the password", &mut no);
        if form::main(ui, "Set password", true) || enter {
            let l = &mut self.lock;
            if l.text.chars().count() < LEAST {
                self.sheets.wrong = format!("Use at least {LEAST} characters");
            } else if l.text != l.again {
                self.sheets.wrong = "The passwords don't match".into();
            } else if let Some(s) = seal(&l.text) {
                shell.settings.set("lock", &s);
                l.set = Some(s);
                l.forget();
                l.how = How::Open;
                self.sheets.wrong.clear();
                shell.say("Password set");
            } else {
                self.sheets.wrong = "Windows couldn't save it".into();
            }
        }
        if set {
            ui.space(4.0);
            if form::bad(ui, "Remove password") {
                if self.chats.iter().any(|c| c.row.locked) {
                    self.sheets.wrong = "Unlock your locked chats first.".into();
                } else {
                    shell.settings.remove("lock");
                    self.lock.set = None;
                    shell.say("Password removed");
                }
            }
        }
    }

    fn ask_password(&mut self, ui: &mut Ui) {
        let mut focus = std::mem::take(&mut self.sheets.focus);
        let enter = secret(ui, "ask", &mut self.lock.text, "Your password", &mut focus);
        if !self.lock.says.is_empty() {
            form::words(ui, &self.lock.says);
        }
        if form::main(ui, "Continue", true) || enter {
            if self.lock.try_it(ui.ctx.time) {
                self.lock.how = How::Open;
            } else {
                self.sheets.focus = true;
            }
            ui.ctx.request_repaint();
        }
    }

    pub(super) fn locked_page(&mut self, ui: &mut Ui, shell: &mut Shell) {
        // The question for the password makes way for the page, and back.
        super::trade::trade(ui, Id::new("lock page"), self.lock.how, vec2(0.0, 12.0));
        if !self.lock.is_set() {
            form::words(ui, "Set a password first. Then you can lock chats from their info page and find them here.");
            if form::main(ui, "Set a password", true) {
                self.pond_later = Some(Place::Lock);
            }
            return;
        }
        if self.lock.how == How::Shut {
            self.ask_password(ui);
            return;
        }
        let all: Vec<String> = self.chats.iter().filter(|c| c.row.locked && !c.gone).map(|c| c.row.id.clone()).collect();
        if all.is_empty() {
            form::words(ui, "No locked chats. Right-click a chat, open its info and choose Lock chat.");
        }
        for id in all {
            let new = self.chat_of(&id).map_or(0, |k| self.chats[k].row.unread).to_string();
            let end = if new == "0" { End::Go } else { End::Word(&new) };
            if self.face_row(ui, Id::new(("locked", &id)), &id, "", end).clicked {
                self.talk_to(ui.ctx, shell, &id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_right_password_fits() {
        let s = seal("moss and stone").unwrap();
        assert!(!s.contains("moss") && s.len() == 32 + 1 + 64);
        assert!(fits(&s, "moss and stone"));
        assert!(!fits(&s, "moss and stones") && !fits(&s, "") && !fits("", "") && !fits(":", ""));
        // The same password looks different every time.
        assert_ne!(s, seal("moss and stone").unwrap());
    }
}
