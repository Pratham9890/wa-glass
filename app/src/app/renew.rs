//! Newer versions of the app, as the window shows them. The work is done in
//! `src/update.rs`.
//!
//! With "Update automatically" on, an update always gets in: by the button, or
//! when the app quits, or the next time it starts. With it off nothing is
//! looked for and nothing put in place unless a button is pressed.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use super::*;
use crate::update::{self, Found};

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Idle,
    Looking,
    Newest,
    Fetching(String),
    Ready(String),
    /// An older version is here, and is put in place at once.
    Back(String),
    Failed(String),
}

impl Stage {
    fn says(&self, auto: bool) -> String {
        match self {
            Stage::Idle => String::new(),
            Stage::Looking => "Looking for an update…".into(),
            Stage::Newest => "You have the newest version".into(),
            Stage::Fetching(v) => format!("Downloading version {v}…"),
            Stage::Ready(v) if auto => format!("Version {v} is ready. It installs when you quit, or right away with the button."),
            Stage::Ready(v) => format!("Version {v} is ready. It installs when you press the button."),
            Stage::Back(v) => format!("Going back to version {v}…"),
            Stage::Failed(why) => why.clone(),
        }
    }
}

pub struct Renew {
    pub stage: Stage,
    auto: Arc<AtomicBool>,
    jobs: Jobs<Stage>,
    /// One search at a time.
    busy: Arc<Mutex<()>>,
    folder: PathBuf,
    /// The helper waits for the app to end, or nothing is to be done then.
    pub settled: bool,
    frames: u8,
}

/// One search, from the question to the file on the disk.
fn search(folder: &std::path::Path, busy: &Mutex<()>, by_hand: bool, tell: &glass_kit::jobs::Tell<Stage>) -> bool {
    let Ok(_one) = busy.try_lock() else { return true };
    if by_hand {
        tell.send(Stage::Looking);
    }
    let found = update::look(folder, by_hand, |v| drop(tell.send(Stage::Fetching(v.into()))));
    let fine = found.is_ok();
    tell.send(match found {
        Ok(Found::Ready(v)) => Stage::Ready(v),
        Ok(Found::Nothing) => Stage::Newest,
        Err(why) => Stage::Failed(why),
    });
    fine
}

impl Renew {
    pub fn new(ctx: &Context, shell: &Shell) -> Self {
        let auto = Arc::new(AtomicBool::new(update::wanted(&shell.settings)));
        let me = Self { stage: Stage::Idle, auto, jobs: Jobs::new(ctx), busy: Arc::default(), folder: shell.folder.clone(), settled: shell.testing || !update::on(), frames: 0 };
        if !me.settled {
            let (auto, busy, folder, tell) = (me.auto.clone(), me.busy.clone(), me.folder.clone(), me.jobs.tell());
            let day = Duration::from_secs(24 * 3600);
            let pause = Duration::from_secs(if update::TRYING { 1 } else { 20 });
            let _ = std::thread::Builder::new().name("updates".into()).spawn(move || {
                let mut next = SystemTime::now();
                loop {
                    // Short naps: the PC may sleep for days in between.
                    std::thread::sleep(pause);
                    if auto.load(SeqCst) && SystemTime::now() >= next {
                        // Without a connection it tries again soon.
                        next = SystemTime::now() + if search(&folder, &busy, false, &tell) { day } else { day / 24 };
                    }
                }
            });
        }
        me
    }

    pub fn auto(&self) -> bool {
        self.auto.load(SeqCst)
    }

    /// Looks now, because somebody asked.
    pub fn look(&mut self) {
        if self.settled {
            return;
        }
        let (busy, folder) = (self.busy.clone(), self.folder.clone());
        self.jobs.run_with(move |tell| {
            search(&folder, &busy, true, tell);
        });
    }

    /// Fetches an older version, and goes back to it once it is here.
    fn look_back(&mut self, version: String) {
        let (busy, folder) = (self.busy.clone(), self.folder.clone());
        self.jobs.run_with(move |tell| {
            let Ok(_one) = busy.try_lock() else { return drop(tell.send(Stage::Failed("Another download is running. Try again in a moment.".into()))) };
            let found = update::look_back(&folder, &version, |v| drop(tell.send(Stage::Fetching(v.into()))));
            tell.send(match found {
                Ok(()) => Stage::Back(version),
                Err(why) => Stage::Failed(why),
            });
        });
    }

    /// What is new, for the page in the settings.
    pub fn log(&self) -> Vec<update::Release> {
        update::log(&self.folder)
    }

    /// The app ends now. An update may have come since the last frame.
    pub fn quits(&mut self) {
        if !std::mem::replace(&mut self.settled, true) && self.auto() && (matches!(self.stage, Stage::Ready(_)) || update::ready(&self.folder)) {
            let _ = update::install(&self.folder, false, false);
        }
    }
}

impl Pools {
    /// Every frame.
    pub(super) fn renew_on(&mut self, ctx: &mut Context, shell: &mut Shell) {
        for stage in self.renew.jobs.done() {
            let back = matches!(stage, Stage::Back(_));
            self.renew.stage = stage;
            ctx.request_repaint();
            if back {
                self.renew_now(ctx, shell);
            }
        }
        let asked = |flag: &str| std::env::args().any(|a| a == flag);
        if update::TRYING && asked("--update-now") && matches!(self.renew.stage, Stage::Ready(_)) && !self.renew.settled {
            self.renew_now(ctx, shell);
        }
        if update::TRYING && self.renew.frames == 1 && let Some(v) = std::env::args().find_map(|a| a.strip_prefix("--update-back=").map(String::from)) {
            self.renew_back(shell, v);
        }
        // The second frame: the first one was really drawn. Hidden it draws
        // none, and has come as far as it will.
        if self.renew.frames < 2 {
            self.renew.frames += 1;
            if glass_kit::place::trial() {
                ctx.request_repaint();
                if self.renew.frames == 2 || self.teller.hidden() {
                    self.renew.frames = 2;
                    update::works(&self.renew.folder);
                    shell.say(concat!("WA Glass is now version ", env!("CARGO_PKG_VERSION")));
                }
            } else if self.renew.frames == 1 && !shell.testing && asked("--update-failed") {
                shell.say("That didn't work, so the version you had is back. Your chats are as they were.");
            }
        }
    }

    /// What must not be cut off.
    fn renew_waits(&self) -> Option<&'static str> {
        if self.line.now.is_some() || self.ring.rings() {
            Some("Finish the call first")
        } else if self.voice.rec.is_some() || self.round.panel.on {
            Some("Finish the recording first")
        } else if self.parcel.panel.on {
            Some("Send or close the files first")
        } else if self.chats.iter().any(|c| c.messages.iter().any(|m| m.m.own && m.m.status == Status::Waiting && self.media.part.contains_key(&m.id))) {
            Some("Wait until your files are sent")
        } else {
            None
        }
    }

    /// Ends the app, puts the update in place and opens it again.
    pub(super) fn renew_now(&mut self, ctx: &mut Context, shell: &mut Shell) {
        if let Some(why) = self.renew_waits() {
            return shell.say(why);
        }
        if shell.testing || self.renew.settled {
            return;
        }
        let older = matches!(self.renew.stage, Stage::Back(_));
        match update::install(&self.renew.folder, true, older) {
            Ok(()) => {
                self.renew.settled = true;
                self.teller.quit();
                ctx.request_repaint();
            }
            Err(why) => {
                self.renew.stage = Stage::Idle;
                shell.say(why);
            }
        }
    }

    /// Back to an older version. It would be replaced again at once, so from
    /// then on updates wait for the button.
    pub(super) fn renew_back(&mut self, shell: &mut Shell, version: String) {
        if let Some(why) = self.renew_waits() {
            return shell.say(why);
        }
        self.renew.auto.store(false, SeqCst);
        shell.settings.set("auto update", false);
        if !self.renew.settled {
            self.renew.look_back(version);
        }
    }

    /// Left of the buttons of the window, once an update is here.
    pub(super) fn renew_button(&mut self, ctx: &mut Context, shell: &mut Shell) {
        let free = !self.pond.on && !self.board.on && self.photo.is_none() && self.shown.full.is_none() && !shell.side_there() && !self.login.panel.on;
        let on = free && matches!(self.renew.stage, Stage::Ready(_));
        let id = Id::new("update ready");
        let t = ctx.animate_bool(id.with("on"), on, Tuning::SMOOTH).clamp(0.0, 1.0);
        if t < 0.01 {
            return;
        }
        // Open chats need the room for their faces.
        let short = !self.shown.open.is_empty();
        let end = shell.buttons_at();
        let wide = if short { 48.0 } else { 148.0 };
        let r = Rect::from_min_size(vec2(end.min.x - 10.0 - wide, end.min.y + if short { 0.0 } else { 2.0 }), vec2(wide + 8.0, end.height()));
        let old = ctx.fade;
        ctx.fade *= t;
        let layer = ctx.layer(id, Order::Bar);
        let mut ui = Ui::new(ctx, layer, id, r);
        ui.enabled = on;
        let hit = if short {
            ButtonGroup::new(&[(Icon::Download, "Restart to update")]).show(&mut ui).is_some()
        } else {
            ui.add(Button::new("Update ready").icon(Icon::Download).width(wide).id(id.with("button"))).clicked
        };
        ctx.fade = old;
        if hit && on {
            self.renew_now(ctx, shell);
        }
    }

    /// The choice and the button in the settings. Returns what to say.
    pub(super) fn renew_says(&self) -> String {
        self.renew.stage.says(self.renew.auto())
    }

    pub(super) fn renew_choose(&mut self, shell: &mut Shell, on: bool) -> String {
        self.renew.auto.store(on, SeqCst);
        shell.settings.set("auto update", on);
        if on {
            self.renew.look();
            "Updates install by themselves".into()
        } else {
            "Updates install only when you press the button".into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_when_it_installs() {
        let ready = Stage::Ready("1.1.0".into());
        assert!(ready.says(true).contains("when you quit"));
        assert!(!ready.says(false).contains("quit"));
        assert!(Stage::Idle.says(true).is_empty());
    }
}
