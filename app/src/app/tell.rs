//! What Windows shows: messages beside the clock, the number on the button in
//! the taskbar, and the icon while the window is closed or in side mode.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{Sender, channel};
use std::sync::Arc;

use glass_kit::prelude::*;
use glass_kit::{tray, win};

use super::{Pools, talk};
use crate::model::{Kind, Message, PersonId, STATUS, is_channel};
use super::sheets::Page;
use crate::notify::{self, Rules};

/// Older ones came while this PC was off. They are not told one by one.
const NEW: i64 = 10 * 60_000;

/// A duplicate can only trigger an alert while its message is still new.
/// Sweep in batches so a burst doesn't scan the whole cache per message.
#[derive(Default)]
struct Recent {
    ids: HashMap<(String, String), i64>,
    sweep: i64,
}

impl Recent {
    fn first(&mut self, account: &str, id: &str, now: i64) -> bool {
        if now >= self.sweep {
            self.ids.retain(|_, seen| now - *seen <= NEW);
            self.sweep = now + 60_000;
        }
        self.ids.insert((account.to_owned(), id.to_owned()), now).is_none()
    }
}

/// What was done with a message of Windows: the account, the chat, and what.
type Done = (String, PersonId, tray::Heard);

type Job = Box<dyn FnOnce() + Send + 'static>;

/// Keep toast updates and withdrawals in order so a late update cannot
/// restore an alert after its chat has been read.
#[derive(Default)]
struct ToastQueue {
    tx: Option<Sender<Job>>,
}

impl ToastQueue {
    fn later(&mut self, job: impl FnOnce() + Send + 'static) {
        let mut job: Job = Box::new(job);
        if let Some(tx) = &self.tx {
            match tx.send(job) {
                Ok(()) => return,
                Err(err) => job = err.0,
            }
        }
        // Start on demand or replace a disconnected worker. Dropping the
        // last sender lets the worker finish after it drains the queue.
        let (tx, rx) = channel::<Job>();
        let worker = std::thread::Builder::new().name("tray messages".into()).spawn(move || {
            for job in rx { job(); }
        });
        if worker.is_ok() && tx.send(job).is_ok() {
            self.tx = Some(tx);
        }
    }
}

pub struct Teller {
    pub rules: Rules,
    pub sounds: super::sounds::Sounds,
    /// Closing the window only hides it.
    pub stay: bool,
    jobs: Jobs<Done>,
    toasts: ToastQueue,
    told: Recent,
    pub(super) current_unread: u32,
    pub(super) total_unread: u32,
    /// What came in one chat and was not read is one message of Windows.
    burst: notify::Burst,
    badge: u32,
    ready: bool,
    quit: Arc<AtomicBool>,
    left: bool,
    hidden: bool,
    /// Side mode: neither in the taskbar nor in Alt+Tab, but beside the clock.
    pub off_taskbar: bool,
    pub tray: bool,
    /// The icon beside the clock was clicked.
    called: Arc<AtomicBool>,
    waker: Option<glass_kit::rust_glass::context::Waker>,
    /// Clicked in a message of Windows: the account and the chat.
    go: Option<(String, PersonId)>,
}

impl Teller {
    pub fn new(ctx: &Context, shell: &Shell) -> Self {
        let read = |name: &str| shell.settings.read(&format!("tell {name}")).unwrap_or(true);
        let rules = Rules { messages: read("messages"), groups: read("groups"), preview: read("preview"), sound: read("sound"), reactions: read("reactions"), status: shell.settings.read("tell status").unwrap_or(false), calls: read("calls") };
        Self {
            rules,
            sounds: super::sounds::Sounds::new(shell, rules.sound),
            stay: read("stay"),
            jobs: Jobs::new(ctx),
            toasts: ToastQueue::default(),
            told: Recent::default(),
            current_unread: 0,
            total_unread: 0,
            burst: notify::Burst::new(),
            badge: 0,
            ready: false,
            quit: Arc::default(),
            left: false,
            hidden: false,
            off_taskbar: false,
            tray: false,
            called: Arc::default(),
            waker: ctx.waker(),
            go: None,
        }
    }

    /// Only beside the clock, without a window.
    pub(super) fn hidden(&self) -> bool {
        self.hidden
    }

    /// The app ends with the next frame.
    pub(super) fn quit(&self) {
        self.quit.store(true, SeqCst);
    }
}

impl Pools {
    /// Once, when the window is there.
    fn tray_ready(&mut self, ctx: &Context, shell: &mut Shell) {
        if std::mem::replace(&mut self.teller.ready, true) {
            return;
        }
        let key = shell.settings.read::<char>("sidebar shortcut").unwrap_or('W');
        self.bind_sidebar(ctx, shell, key.is_ascii_uppercase().then_some(key));
        if shell.testing { return; }
        let (window, quit, called, waker) = (shell.window, self.teller.quit.clone(), self.teller.called.clone(), self.teller.waker.clone());
        tray::menu(&[(1, "Open WA Glass"), (0, ""), (2, "Quit")], move |n| {
            let flag = if n == 2 { &quit } else { &called };
            flag.store(true, SeqCst);
            win::show(window);
            if let Some(w) = &waker {
                w.wake();
            }
        });
        if self.made_up { return; }
        let icon = shell.folder.join("icon.png");
        std::thread::spawn(move || {
            let _ = std::fs::write(&icon, include_bytes!("../../art/icon.png"));
            // Windows keeps one name and icon for each, so a portable one does
            // not change what belongs to the one that is installed.
            let name = if glass_kit::place::portable() { "WA Glass Portable" } else { "WA Glass" };
            let _ = tray::register(name, Some(&icon));
        });
        if std::env::args().any(|a| a == "--hidden") {
            self.go_into_tray(shell);
        }
    }

    fn go_into_tray(&mut self, shell: &Shell) {
        let window = shell.window;
        self.teller.hidden = true;
        win::hide(window);
        self.tray_on(shell);
    }

    fn tray_on(&mut self, shell: &Shell) {
        self.teller.tray = true;
        let (window, called, waker) = (shell.window, self.teller.called.clone(), self.teller.waker.clone());
        tray::show("WA Glass", move || {
            called.store(true, SeqCst);
            win::show(window);
            if let Some(w) = &waker {
                w.wake();
            }
        });
    }

    /// Every frame: `aside` takes the window out of the taskbar and Alt+Tab.
    /// The icon beside the clock is there before the button goes.
    pub(super) fn reachable(&mut self, ctx: &Context, shell: &Shell, aside: bool) {
        let wanted = (aside || self.teller.hidden) && !self.teller.quit.load(SeqCst);
        if wanted && !self.teller.tray {
            self.tray_on(shell);
        }
        if std::mem::replace(&mut self.teller.off_taskbar, aside) != aside {
            win::on_taskbar(shell.window, !aside, ctx.waker());
        }
        if !wanted && std::mem::take(&mut self.teller.tray) {
            tray::hide();
        }
    }

    /// The window is being closed. Returns whether the app ends.
    pub(super) fn ends(&mut self, shell: &mut Shell) -> bool {
        if shell.testing || self.made_up || !self.teller.stay || self.teller.quit.load(SeqCst) || self.office.all.is_empty() {
            self.teller.tray = false;
            tray::hide();
            return true;
        }
        self.delete_now();
        self.go_into_tray(shell);
        if shell.settings.read::<bool>("said tray") != Some(true) {
            shell.settings.set("said tray", true);
            let window = shell.window;
            let note = tray::Note { title: "WA Glass is still running".into(), text: "You still get messages. To quit when you close the window, turn off “Stay in tray when closed” in Settings, What reaches you.".into(), group: "app".into(), silent: true, ..Default::default() };
            std::thread::spawn(move || {
                let _ = tray::notify(&note, move |_| win::show(window));
            });
        }
        false
    }

    /// Every frame: what was done with messages of Windows, and the number.
    pub(super) fn tell_on(&mut self, ctx: &mut Context, shell: &mut Shell) {
        self.tray_ready(ctx, shell);
        if self.teller.quit.load(SeqCst) {
            // This way out asks nobody, so what closing the window does is done here.
            if !std::mem::replace(&mut self.teller.left, true) {
                self.leave();
            }
            ctx.host_commands.push(HostCommand::Close);
            return;
        }
        if self.teller.hidden && win::visible(shell.window) {
            self.teller.hidden = false;
        }
        if self.teller.called.swap(false, SeqCst) {
            if self.side.up.is_some() {
                self.pick_up(ctx, shell);
            } else if shell.side() && !self.lock.on {
                self.strip_open(true);
                ctx.request_repaint();
            }
        }
        if let Some((key, chat)) = self.teller.go.clone()
            && self.office.going.is_none()
        {
            if std::mem::take(&mut self.side.down) {
                self.dirty = true;
            }
            if key != self.office.key() {
                if self.office.all.iter().any(|a| a.info.key == key) {
                    self.switch(ctx, shell, &key);
                } else {
                    self.teller.go = None;
                }
            } else if chat == STATUS {
                self.teller.go = None;
                self.page_open(Page::Updates, super::accounts::button(shell.sheet_at));
                ctx.request_repaint();
            } else if self.chat_of(&chat).is_some_and(|k| self.secret(k)) {
                // Only the password leads to a locked one.
                self.teller.go = None;
                self.page_open(Page::Locked, super::accounts::button(shell.sheet_at));
                ctx.request_repaint();
            } else if let Some(k) = self.chat_of(&chat) {
                self.teller.go = None;
                self.open(ctx, shell, k);
                self.write = Some(k);
                ctx.request_repaint();
            } else if !self.chats.is_empty() {
                self.teller.go = None;
            }
        }
        // Once after the queue has drained. The account list, notch and
        // taskbar all use this same snapshot for the rest of the frame.
        self.teller.current_unread = self.chats.iter()
            .filter(|c| c.row.unread > 0 && !c.gone && !c.row.locked && crate::model::is_chat(&c.row.id))
            .map(|c| c.row.unread).sum();
        self.teller.total_unread = self.office.all.iter().enumerate().map(|(n, a)| {
            if n == self.office.now { self.teller.current_unread } else { a.info.unread }
        }).sum();
        self.count_badge(shell);
    }

    /// What was done with messages of Windows. Also runs while the window is
    /// hidden.
    pub(super) fn tell_done(&mut self, shell: &mut Shell) {
        for (key, chat, what) in self.teller.jobs.done() {
            match what {
                tray::Heard::Opened => {
                    win::show(shell.window);
                    self.teller.go = Some((key, chat)).filter(|g| !g.1.is_empty());
                }
                tray::Heard::Reply(text) => self.answer_from_outside(&key, &chat, &text),
            }
        }
        self.count_badge(shell);
    }

    /// Somebody calls in one of the accounts, or stopped.
    pub(super) fn tell_call(&mut self, shell: &Shell, n: usize, who: &str, video: bool, on: bool) {
        if shell.testing || self.made_up || !self.teller.rules.calls {
            return;
        }
        if !on {
            std::thread::spawn(|| tray::withdraw("a call"));
            return;
        }
        let name = if n == self.office.now { self.title_of(who) } else { "Someone".into() };
        let title = format!("{name} {}", if video { "calls with video" } else { "is calling" });
        // Behind the password nobody sees who it is.
        let title = if self.lock.on { "Someone is calling".to_string() } else { title };
        let text = "Open WA Glass to see the call";
        let note = tray::Note { title, text: text.into(), group: "a call".into(), silent: !self.teller.rules.sound, ..Default::default() };
        let (tell, key) = (self.teller.jobs.tell(), self.office.all[n].info.key.clone());
        std::thread::spawn(move || {
            let _ = tray::notify(&note, move |what| {
                tell.send((key.clone(), String::new(), what));
            });
        });
    }

    fn count_badge(&mut self, shell: &Shell) {
        let count = self.teller.total_unread.saturating_add(self.held_new());
        // A new button in the taskbar has no number yet.
        let anew = win::new_button();
        if (count != self.teller.badge || anew) && !shell.testing && !self.made_up {
            self.teller.badge = count;
            tray::badge(shell.window, count);
        }
    }

    /// A message came in for one of the accounts.
    pub(super) fn tell(&mut self, shell: &Shell, n: usize, m: &Message) {
        let now = talk::now();
        if shell.testing || self.made_up || m.own || m.edited || matches!(m.kind, Kind::Deleted | Kind::Note) || now - m.time > NEW
            || !self.teller.told.first(&self.office.all[n].info.key, &m.id, now) {
            return;
        }
        if m.chat == STATUS {
            return self.tell_status(shell, n, m);
        }
        let here = n == self.office.now;
        let several = self.office.all.len() > 1;
        let a = &self.office.all[n];
        let account = if a.info.name.is_empty() { "other account" } else { &a.info.name };
        let k = if here { self.chat_of(&m.chat) } else { None };
        let front = !self.hushed() && win::visible(shell.window) && win::in_front(shell.window);
        let name = match k {
            Some(k) => self.chats[k].name.clone(),
            None if here => talk::name_of(&m.chat, &self.people),
            // Its names are not in the window.
            None => "New message".into(),
        };
        let from = if here { talk::name_of(&m.sender, &self.people) } else { String::new() };
        let text = m.brief();
        let heard = notify::Heard {
            chat: &m.chat,
            group: m.chat.ends_with("@g.us"),
            name: &name,
            from: &from,
            text: &text,
            account: several.then_some(account),
            muted_until: k.map_or(0, |k| self.chats[k].row.muted),
            now,
            reading: front && k.is_some_and(|k| self.flow.wide[k] > 0.0),
        };
        let Some((mut title, mut text)) = notify::words(&self.teller.rules, &heard) else { return };
        // Behind the password nobody reads along.
        let hidden = self.lock.on || k.is_some_and(|k| self.secret(k));
        if hidden {
            (title, text) = ("WA Glass".into(), "New message".into());
        } else if here && self.teller.rules.preview {
            // Windows shows one message for each chat: the last few lines are on
            // it, not only the newest one.
            let key = format!("{} {}", a.info.key, m.chat);
            self.teller.burst.add(&key, &text);
            text = self.teller.burst.lines(&key).join("\n");
            let more = self.teller.burst.more(&key);
            if more > 0 {
                title = format!("{title}, {} new", self.teller.burst.lines(&key).len() as u32 + more);
            }
        }
        // What is known of a chat of another account is only on the disk.
        let store = if here { None } else { a.store.clone() };
        let image = if heard.group || hidden { None } else { self.people.get(&m.chat).filter(|_| here).and_then(|p| p.face.clone()) };
        let note = tray::Note { title, text, group: format!("{} {}", a.info.key, m.chat), image, reply: (!hidden && !is_channel(&m.chat)).then(|| "Reply".into()), silent: true };
        let sounds = self.teller.sounds.clone();
        let (tell, key, chat) = (self.teller.jobs.tell(), a.info.key.clone(), m.chat.clone());
        self.teller.toasts.later(move || {
            let mut note = note;
            if let Some(row) = store.and_then(|s| s.chat(&chat).ok().flatten()) {
                if row.muted > now {
                    return;
                }
                if row.locked {
                    (note.title, note.text, note.image, note.reply) = ("WA Glass".into(), "New message".into(), None, None);
                }
            }
            let shown = tray::notify(&note, move |what| {
                tell.send((key.clone(), chat.clone(), what));
            });
            if shown.is_ok() && tray::alerts_allowed() {
                sounds.play(super::sounds::Cue::Receive);
            }
        });
    }

    fn tell_status(&mut self, shell: &Shell, n: usize, m: &Message) {
        let here = n == self.office.now;
        if here && self.sheets.hushed.contains(&m.sender) {
            return;
        }
        let name = if here && !self.lock.on { talk::name_of(&m.sender, &self.people) } else { "Someone".into() };
        let brief = if self.lock.on { String::new() } else { m.brief() };
        if let Some((title, text)) = notify::status(&self.teller.rules, &name, &brief) {
            self.tell_note(shell, n, STATUS, title, text);
        }
    }

    /// Somebody put an emoji on one of your messages.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn tell_reaction(&mut self, shell: &Shell, n: usize, chat: &str, who: &str, emoji: &str, to: &str, time: i64) {
        let now = talk::now();
        if shell.testing || self.made_up || now - time > NEW {
            return;
        }
        let here = n == self.office.now;
        let k = if here { self.chat_of(chat) } else { None };
        let hidden = self.lock.on || k.is_some_and(|k| self.secret(k));
        let front = !self.hushed() && win::visible(shell.window) && win::in_front(shell.window);
        let name = if here && !hidden { self.title_of(chat) } else { "New reaction".into() };
        let from = if here && !hidden { talk::name_of(who, &self.people) } else { String::new() };
        let heard = notify::Heard {
            chat,
            group: chat.ends_with("@g.us"),
            name: &name,
            from: &from,
            text: if hidden { "" } else { to },
            account: None,
            muted_until: k.map_or(0, |k| self.chats[k].row.muted),
            now,
            reading: front && k.is_some_and(|k| self.flow.wide[k] > 0.0),
        };
        if let Some((title, text)) = notify::reaction(&self.teller.rules, &heard, emoji) {
            self.tell_note(shell, n, chat, title, text);
        }
    }

    /// Without a field for an answer.
    fn tell_note(&mut self, _shell: &Shell, n: usize, chat: &str, title: String, text: String) {
        let key = self.office.all[n].info.key.clone();
        let note = tray::Note { title, text, group: format!("{key} {chat}"), silent: !self.teller.rules.sound, ..Default::default() };
        let (tell, chat) = (self.teller.jobs.tell(), chat.to_string());
        // What is known of a chat of another account is only on the disk.
        let store = if n == self.office.now { None } else { self.office.all[n].store.clone() };
        self.teller.toasts.later(move || {
            let mut note = note;
            if let Some(row) = store.and_then(|s| s.chat(&chat).ok().flatten()) {
                if row.muted > talk::now() {
                    return;
                }
                if row.locked {
                    (note.title, note.text) = ("WA Glass".into(), "New reaction".into());
                }
            }
            let _ = tray::notify(&note, move |what| {
                tell.send((key.clone(), chat.clone(), what));
            });
        });
    }

    /// The messages of this chat were read: Windows shows them no more.
    pub(super) fn told_enough(&mut self, chat: &str) {
        if !self.made_up {
            let group = format!("{} {chat}", self.office.key());
            self.teller.burst.read(&group);
            // After every message of this chat that was asked before, so none
            // of them is shown again once the reading took it away.
            self.teller.toasts.later(move || tray::withdraw(&group));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicates_are_scoped_to_the_account_and_expire() {
        let mut recent = Recent::default();
        assert!(recent.first("a", "shared", 0));
        assert!(recent.first("b", "shared", 0));
        assert!(!recent.first("a", "shared", NEW));
        assert!(recent.first("b", "fresh", NEW + 60_000));
        assert_eq!(recent.ids.len(), 2);
        assert!(!recent.first("a", "shared", NEW + 60_000));
    }

    #[test]
    fn a_burst_is_shown_before_the_chat_is_read() {
        use std::time::Duration;
        let mut queue = ToastQueue::default();
        let (release, gate) = channel();
        let (tx, events) = channel();
        let first = tx.clone();
        queue.later(move || {
            gate.recv_timeout(Duration::from_secs(5)).unwrap();
            first.send(("burst", std::thread::current().id())).unwrap();
        });
        queue.later(move || tx.send(("read", std::thread::current().id())).unwrap());
        assert!(events.try_recv().is_err());
        release.send(()).unwrap();
        drop(queue);
        let (event, worker) = events.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(event, "burst");
        assert_ne!(worker, std::thread::current().id());
        assert_eq!(events.recv_timeout(Duration::from_secs(5)).unwrap(), ("read", worker));
    }
}
