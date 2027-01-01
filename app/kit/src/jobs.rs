//! Slow work beside the window. The window draws up to 240 times a second, so
//! nothing that reads a file, asks the internet or thinks for longer than a
//! millisecond may run in `frame`.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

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
    line: Arc<Mutex<Line>>,
}

/// Work that waits for its turn, and how many threads are at it.
#[derive(Default)]
struct Line {
    wait: VecDeque<Box<dyn FnOnce() + Send>>,
    busy: usize,
}

/// Does what waits, the newest first: that is what somebody looks at now.
fn work_off(line: &Mutex<Line>) {
    loop {
        let next = {
            let mut l = line.lock().unwrap();
            let next = l.wait.pop_back();
            if next.is_none() {
                l.busy -= 1;
            }
            next
        };
        let Some(next) = next else { return };
        // One that fails does not stop the others.
        let _ = catch_unwind(AssertUnwindSafe(next));
    }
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
        Self { tx: Tell { tx, waker: ctx.waker() }, rx, line: Arc::default() }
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

    /// The same for work that keeps the processor busy and can be a lot at once,
    /// such as the pictures of a chat. Only a few of these run at a time.
    pub fn run_in_line(&self, work: impl FnOnce() -> T + Send + 'static) {
        let tell = self.tx.clone();
        let most = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(2, 6);
        let mut l = self.line.lock().unwrap();
        l.wait.push_back(Box::new(move || drop(tell.send(work()))));
        if l.busy < most {
            let line = self.line.clone();
            l.busy += std::thread::Builder::new().name("job".into()).spawn(move || work_off(&line)).is_ok() as usize;
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_line_is_done_by_a_few() {
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        let (tx, rx) = channel();
        let mut jobs: Jobs<usize> = Jobs { tx: Tell { tx, waker: None }, rx, line: Arc::default() };
        let now = Arc::new((AtomicUsize::new(0), AtomicUsize::new(0)));
        for n in 0..60 {
            let now = now.clone();
            jobs.run_in_line(move || {
                now.1.fetch_max(now.0.fetch_add(1, SeqCst) + 1, SeqCst);
                std::thread::sleep(std::time::Duration::from_millis(3));
                now.0.fetch_sub(1, SeqCst);
                if n == 7 {
                    std::panic::resume_unwind(Box::new("this one fails"));
                }
                n
            });
        }
        let mut all = Vec::new();
        for _ in 0..500 {
            all.extend(jobs.done());
            if all.len() == 59 && jobs.line.lock().unwrap().busy == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        all.sort_unstable();
        assert_eq!(all, (0..60).filter(|n| *n != 7).collect::<Vec<_>>());
        assert!((1..=6).contains(&now.1.load(SeqCst)));
        // And the next one gets a thread again.
        jobs.run_in_line(|| 100);
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert_eq!(jobs.done(), [100]);
    }
}
