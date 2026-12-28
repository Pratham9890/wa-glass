//! Slow work beside the window. The window draws up to 240 times a second, so
//! nothing that reads a file, asks the internet or thinks for longer than a
//! millisecond may run in `frame`.

use std::sync::mpsc::{Receiver, Sender, channel};

use rust_glass::{Context, Waker};

/// Work on other threads whose results come back to the window.
///
/// ```no_run
/// # use glass_kit::prelude::*;
/// enum News { Opened(String), Failed(String) }
///
/// // Once, in `new`:
/// # fn a(ctx: &mut Context) -> Jobs<News> {
/// let jobs = Jobs::new(ctx);
/// # jobs }
///
/// // Anywhere, returns at once:
/// # fn b(jobs: &Jobs<News>) {
/// jobs.run(|| match std::fs::read_to_string("notes.txt") {
///     Ok(text) => News::Opened(text),
///     Err(e) => News::Failed(e.to_string()),
/// });
/// # }
///
/// // Every frame:
/// # fn c(jobs: &mut Jobs<News>) {
/// for news in jobs.done() {
///     match news {
///         News::Opened(text) => println!("{text}"),
///         News::Failed(why) => println!("{why}"),
///     }
/// }
/// # }
/// ```
pub struct Jobs<T> {
    tx: Tell<T>,
    rx: Receiver<T>,
}

/// Sends results to the window from another thread, as often as needed. Use
/// it for work that reports progress.
pub struct Tell<T> {
    tx: Sender<T>,
    waker: Option<Waker>,
}

impl<T> Clone for Tell<T> {
    fn clone(&self) -> Self {
        Self { tx: self.tx.clone(), waker: self.waker.clone() }
    }
}

impl<T> Tell<T> {
    /// One without a window, for tests.
    pub fn alone() -> (Self, Receiver<T>) {
        let (tx, rx) = channel();
        (Self { tx, waker: None }, rx)
    }

    /// Returns `false` once nobody listens any more.
    pub fn send(&self, news: T) -> bool {
        let there = self.tx.send(news).is_ok();
        // A window that rests draws no frames, so it has to be woken.
        if let Some(w) = &self.waker {
            w.wake();
        }
        there
    }
}

impl<T: Send + 'static> Jobs<T> {
    pub fn new(ctx: &Context) -> Self {
        let (tx, rx) = channel();
        Self { tx: Tell { tx, waker: ctx.waker() }, rx }
    }

    /// Runs `work` on a new thread. Its result is in [`Jobs::done`] later.
    pub fn run(&self, work: impl FnOnce() -> T + Send + 'static) {
        self.run_with(move |tell| {
            tell.send(work());
        });
    }

    /// Runs `work`, which can send several results on the way.
    pub fn run_with(&self, work: impl FnOnce(&Tell<T>) + Send + 'static) {
        let tell = self.tx.clone();
        let _ = std::thread::Builder::new().name("job".into()).spawn(move || work(&tell));
    }

    /// To send results from threads you start yourself.
    pub fn tell(&self) -> Tell<T> {
        self.tx.clone()
    }

    /// What has arrived since the last frame.
    pub fn done(&mut self) -> Vec<T> {
        self.rx.try_iter().collect()
    }
}
