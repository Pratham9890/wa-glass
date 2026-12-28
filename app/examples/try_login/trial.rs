//! A window with made-up accounts and every state of the login page, and a
//! script that looks at each of them.

use glass_kit::prelude::*;

use crate::app::accounts::{AccountAct, AccountsPage};
use crate::app::login::{LoginAct, LoginPage};
use crate::model::{Account, Login};

/// The code the test shows instead of a real one.
pub const QR: &str = "made-up-code-0123456789-made-up-code-0123456789-made-up-code-0123456789";

pub struct Trial {
    pub login: LoginPage,
    pub accounts: AccountsPage,
    /// What the login page shows now.
    pub state: Login,
    /// Whether the login page is on the screen.
    pub on: bool,
    pub all: Vec<Account>,
    pub current: String,
    /// What came back last, so the script can look at it.
    pub last_login: Option<LoginAct>,
    pub last_account: Option<AccountAct>,
}

impl Trial {
    fn pick(&mut self) {
        if let Some(act) = self.last_account.clone() {
            match act {
                AccountAct::Switch(key) => self.current = key,
                AccountAct::Add | AccountAct::You | AccountAct::LogOut(_) => {}
            }
        }
    }
}

impl GlassApp for Trial {
    const NAME: &'static str = "WA Glass trial";

    fn new(ctx: &mut Context, _shell: &mut Shell) -> Self {
        ctx.text.add_font(include_bytes!("../../art/font/InstrumentSans.ttf").to_vec());
        ctx.text.sans = "Instrument Sans".into();
        Self {
            login: LoginPage::default(),
            accounts: AccountsPage::default(),
            state: Login::Starting,
            on: false,
            all: made_up(),
            current: "private".into(),
            last_login: None,
            last_account: None,
        }
    }

    fn frame(&mut self, ctx: &mut Context, shell: &mut Shell) {
        // The login page opens itself in the middle of the glass.
        if self.on || self.login.panel.there() {
            if !self.login.panel.there() {
                let home = Rect::from_center_size(shell.body.center(), Vec2::splat(40.0));
                self.login.panel.open(home);
            }
            if let Some(act) = self.login.show(ctx, shell, &self.state, true) {
                // The caller closes the panel, also when Close was clicked.
                if act == LoginAct::Leave {
                    self.on = false;
                    self.login.panel.close();
                }
                self.last_login = Some(act);
            }
        }
        if let Some(act) = self.accounts.show(ctx, shell, &self.all, &self.current) {
            self.last_account = Some(act);
            self.pick();
        }
    }
}

/// The accounts the test shows instead of real ones.
fn made_up() -> Vec<Account> {
    vec![
        Account { key: "private".into(), name: "Private".into(), phone: "4915112345678".into(), unread: 0, login: Login::Online },
        Account { key: "clinic".into(), name: "Clinic".into(), phone: "49305550123".into(), unread: 3, login: Login::Syncing(62) },
        Account { key: "old".into(), name: "Old number".into(), phone: "491709876543".into(), unread: 0, login: Login::LoggedOut },
    ]
}

/// More than fit, to see the list scroll. One of them has no name.
fn many() -> Vec<Account> {
    let mut all = made_up();
    all.push(Account { key: "work".into(), name: "Work".into(), phone: "4915199999999".into(), unread: 2, login: Login::Offline });
    all.push(Account { key: "number".into(), name: String::new(), phone: "491701234567".into(), unread: 12, login: Login::Online });
    all.push(Account { key: "family".into(), name: "Family".into(), phone: "49302223344".into(), unread: 0, login: Login::Failed("The code was not accepted.".into()) });
    all
}

/// Uses it without a window: `--shots <folder>`.
pub fn script(s: &mut Shots<Trial>) -> Result<(), String> {
    check_acts(s)?;
    // Every state of the login page. A spinner never stands still, so the
    // frames are counted here instead of waiting until nothing moves.
    let states = [
        ("login starting", Login::Starting),
        ("login qr", Login::Qr(QR.to_string())),
        ("login code", Login::Code("3QK72MPN".into())),
        ("login linking", Login::Linking),
        ("login syncing", Login::Syncing(37)),
        ("login offline", Login::Offline),
        ("login ran out", Login::RanOut),
        ("login logged out", Login::LoggedOut),
        ("login failed", Login::Failed("The code was not accepted.".into())),
        ("login online", Login::Online),
    ];
    s.app().on = true;
    for (name, state) in states {
        s.app().state = state;
        settle(s, 42);
        s.save(name)?;
    }
    phone(s)?;
    // Back to a code, which fades in over the old one.
    s.click_on("Use the QR code instead")?;
    s.app().state = Login::Qr(format!("{QR}-second"));
    settle(s, 42);
    s.save("login new code")?;
    // Escape is the same as a click on Close.
    s.key(Key::Escape);
    settle(s, 30);
    if s.app().last_login != Some(LoginAct::Leave) {
        return Err(format!("Escape did not come back as Leave: {:?}", s.app().last_login));
    }
    if s.app().on {
        return Err("the login page stayed on after Leave".into());
    }
    s.save("login closed")?;
    Ok(())
}

/// The accounts panel, closed, open, and asking whether to log out.
fn check_acts(s: &mut Shots<Trial>) -> Result<(), String> {
    s.save("accounts closed")?;
    s.click_on("Accounts")?;
    s.save("accounts open")?;
    s.click_on("Log out Clinic")?;
    s.save("accounts log out question")?;
    s.click_on("Keep")?;
    s.save("accounts kept")?;
    s.click_on("Log out Clinic")?;
    s.click_on("Log out")?;
    if s.app().last_account != Some(AccountAct::LogOut("clinic".into())) {
        return Err(format!("Log out came back as {:?}", s.app().last_account));
    }
    s.save("accounts logged out")?;
    s.key(Key::Escape);
    s.rest();
    s.click_on("Accounts")?;
    s.click_on("Clinic, Getting chats")?;
    if s.app().current != "clinic" {
        return Err(format!("switching came back as {:?}", s.app().last_account));
    }
    s.save("accounts switched")?;
    // A row that is not the current one, and more than fit into the panel.
    s.app().all = many();
    s.click_on("Accounts")?;
    s.save("accounts many")?;
    s.key(Key::Escape);
    s.rest();
    s.app().all = made_up();
    // The current account lost the connection.
    s.app().current = "private".into();
    s.app().all[0].login = Login::Offline;
    s.click_on("Accounts")?;
    s.save("accounts no connection")?;
    s.click_on("Add account")?;
    if s.app().last_account != Some(AccountAct::Add) {
        return Err(format!("Add came back as {:?}", s.app().last_account));
    }
    s.app().all = made_up();
    s.rest();
    Ok(())
}

/// The field for the number: empty, wrong and right.
fn phone(s: &mut Shots<Trial>) -> Result<(), String> {
    s.app().state = Login::Qr(QR.to_string());
    settle(s, 42);
    s.click_on("Use a phone number instead")?;
    s.save("login phone empty")?;
    s.click_on("Phone number")?;
    s.text("12345");
    s.click_on("Get code")?;
    if s.app().last_login.is_some() {
        return Err(format!("a short number came back as {:?}", s.app().last_login));
    }
    s.save("login phone too short")?;
    s.click_on("Phone number")?;
    s.ctrl('a');
    s.text("+49 151 23456789");
    s.click_on("Get code")?;
    let want = LoginAct::Phone("4915123456789".into());
    if s.app().last_login.as_ref() != Some(&want) {
        return Err(format!("a right number came back as {:?}", s.app().last_login));
    }
    s.save("login phone right")?;
    Ok(())
}

/// Frames without asking whether everything stands still: a spinner never does.
fn settle(s: &mut Shots<Trial>, frames: usize) {
    for _ in 0..frames {
        s.step(&[]);
    }
}
