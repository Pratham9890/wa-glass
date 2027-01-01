//! How good your picture in a call is: when a picture is due, how many bits
//! and which size it gets, and what is measured on the way. Only arithmetic:
//! nothing here knows Windows or the library behind the connection.
//!
//! The connection hears how the others get your picture and sets an [`Aim`],
//! `gear.rs` codes the pictures like that. Several people at once always get
//! what they always got: [`BITS`] at [`USUAL`].

use std::sync::atomic::Ordering::SeqCst;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64};

/// So many of your pictures go out a second.
pub const PICTURES: u32 = 20;
/// Bits a second as long as nobody says how they arrive.
pub const BITS: u32 = 1_100_000;
/// Never fewer, and never more at the usual size and in HD.
const LEAST: f32 = 150_000.0;
const MOST: f32 = 1_500_000.0;
const MOST_HD: f32 = 2_000_000.0;

/// Your picture fits into one of these.
pub const STEPS: [(u32, u32); 4] = [(480, 360), (640, 480), (960, 720), (1280, 720)];
pub const USUAL: usize = 2;
pub const HD: usize = 3;
/// Below so many bits it gets smaller, from so many on larger again. The gap
/// between the two keeps it from going back and forth.
const DOWN: [f32; 4] = [0.0, 220_000.0, 450_000.0, 1_000_000.0];
const UP: [f32; 4] = [0.0, 320_000.0, 700_000.0, 1_400_000.0];

/// How large your picture is sent: like the camera, never larger than it, both
/// sides a multiple of 16.
pub fn size(w: u32, h: u32, step: usize) -> (u32, u32) {
    let (wide, high) = STEPS[step.min(HD)];
    let k = (wide as f32 / w.max(1) as f32).min(high as f32 / h.max(1) as f32).min(1.0);
    let f = |v: u32| (((v as f32 * k) / 16.0).round() as u32 * 16).max(64);
    (f(w), f(h))
}

/// A small picture has no use for all the bits of a large one.
pub fn fair(bits: u32, (w, h): (u32, u32)) -> u32 {
    bits.min((w * h * 3).max(BITS))
}

// ----- one picture after the other -----

/// Picks [`PICTURES`] a second out of those of a camera, whatever its speed.
/// Every one has a time when it is due, so what comes a little late does not
/// make all that follow late.
#[derive(Default)]
pub struct Pace {
    due: Option<f64>,
}

impl Pace {
    pub fn takes(&mut self, at: f64) -> bool {
        let gap = 1.0 / PICTURES as f64;
        let due = self.due.unwrap_or(at);
        // Cameras tremble by some thousandths.
        if at < due - gap * 0.1 {
            return false;
        }
        // After a pause it starts anew instead of catching up. A single late
        // one is no pause, or a trembling camera would be left out half the time.
        self.due = Some(if at - due > gap * 2.0 { at + gap } else { due + gap });
        true
    }
}

/// What has to happen with the next picture of yours.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Next {
    /// It would build on one that nobody got.
    Skip,
    Whole,
    Plain,
}

/// Every picture builds on the one before it, up to a whole one.
pub struct Chain {
    broken: bool,
    whole: f64,
}

impl Default for Chain {
    fn default() -> Self {
        Self { broken: false, whole: f64::NEG_INFINITY }
    }
}

impl Chain {
    /// Whole pictures are large, so they don't follow each other faster.
    const GAP: f64 = 0.3;

    /// `asked`: somebody needs a whole one. Those who still see something go
    /// on seeing it until then.
    pub fn next(&self, at: f64, asked: bool) -> Next {
        match (at - self.whole >= Self::GAP, self.broken) {
            (true, broken) if broken || asked => Next::Whole,
            (false, true) => Next::Skip,
            _ => Next::Plain,
        }
    }
    /// Whether this one may go out: after a gap only a whole one does.
    pub fn fits(&self, whole: bool) -> bool {
        whole || !self.broken
    }
    pub fn went(&mut self, at: f64, whole: bool) {
        if whole {
            (self.broken, self.whole) = (false, at);
        }
    }
    pub fn lost(&mut self) {
        self.broken = true;
    }
}

/// When the others are asked for a whole picture: at once, and then less and
/// less often while it doesn't come.
pub struct Asks {
    last: f64,
    gap: f64,
}

impl Default for Asks {
    fn default() -> Self {
        Self { last: f64::NEG_INFINITY, gap: 0.0 }
    }
}

impl Asks {
    pub fn now(&mut self, now: f64) -> bool {
        let since = now - self.last;
        if since < self.gap {
            return false;
        }
        self.gap = if since > 3.0 { 0.25 } else { (self.gap * 2.0).min(1.0) };
        self.last = now;
        true
    }
}

// ----- how many bits -----

/// Finds out how much the way to the other one carries, in a call with one
/// person. All times are seconds on one clock.
///
/// It counts what goes over the line, the repairs that the library adds
/// included, and leaves the coder what remains.
pub struct Rate {
    total: f32,
    /// Repairs as a part of the pictures. Unknown until it was measured.
    repair: Option<f32>,
    /// The pictures use what they may. If not, more is no proof of anything.
    full: bool,
    step: usize,
    began: f64,
    /// When something was lost last, when it went down and when up.
    bad: f64,
    cut: f64,
    rose: f64,
    /// So long nothing may be lost before it goes up.
    calm: f64,
    /// The last word of the other one: when, up to which packet, how much of
    /// it was lost.
    heard: Option<f64>,
    seq: Option<u32>,
    loss: f32,
    /// The size that seems better, and since when.
    want: Option<(usize, f64)>,
    turned: f64,
    /// So long everything has to be good before HD. Grows when it failed.
    trust: f64,
}

/// One packet for repair for every eight, as the library does it.
const REPAIR: f32 = 0.125;
const CALM: f64 = 6.0;
/// What was said longer ago counts for nothing.
const OLD: f64 = 8.0;
/// Lost parts below this are normal, above that it is too much.
const FEW: f32 = 0.02;
const MANY: f32 = 0.10;
/// Things that are left out while the camera starts mean nothing.
const START: f64 = 3.0;

impl Default for Rate {
    fn default() -> Self {
        let never = f64::NEG_INFINITY;
        Self { total: BITS as f32 * (1.0 + REPAIR), repair: None, full: false, step: USUAL, began: 0.0, bad: 0.0, cut: never, rose: never, calm: CALM, heard: None, seq: None, loss: 0.0, want: None, turned: 0.0, trust: 10.0 }
    }
}

impl Rate {
    /// Your camera goes on.
    pub fn begins(&mut self, now: f64) {
        (self.began, self.bad, self.heard, self.seq, self.want) = (now, now, None, None, None);
    }

    /// The other one says how much of your picture was lost, in 256ths, and
    /// the newest packet they saw.
    pub fn report(&mut self, now: f64, lost: u8, seq: u32) {
        let ahead = self.seq.map(|s| seq.wrapping_sub(s) as i32);
        match ahead {
            // Said twice, or nothing came since: no news about the line.
            Some(0) => return,
            // An older one that came later.
            Some(-1000..=-1) => return,
            _ => self.seq = Some(seq),
        }
        let loss = lost as f32 / 256.0;
        (self.heard, self.loss) = (Some(now), loss);
        if loss >= FEW {
            self.bad = now;
        }
        if loss > MANY {
            self.less(now, 1.0 - loss * 0.5);
        } else if loss >= FEW && now - self.rose <= 4.0 {
            // The last step up was one too many. It takes longer until the next.
            self.less(now, 0.92);
            (self.rose, self.calm) = (f64::NEG_INFINITY, (self.calm * 2.0).min(48.0));
        }
    }

    /// Pictures of yours did not even get out of this PC.
    pub fn dropped(&mut self, now: f64) {
        if now - self.began < START {
            return;
        }
        self.bad = now;
        self.less(now, 0.8);
    }

    fn less(&mut self, now: f64, by: f32) {
        // One jam is told several times.
        if now - self.cut >= 1.0 {
            self.total *= by;
            self.cut = now;
        }
    }

    /// What really went out, in bits a second: the pictures, and the repairs.
    pub fn flows(&mut self, video: f32, repair: f32) {
        self.full = video >= self.bits() * 0.5;
        if video > 20_000.0 {
            let now = (repair / video).clamp(0.0, 0.5);
            self.repair = Some(self.repair.map_or(now, |r| r + (now - r) * 0.3));
        }
    }

    fn fresh(&self, now: f64) -> bool {
        self.heard.is_some_and(|h| now - h <= OLD)
    }

    /// How much of your picture is lost, if somebody says so.
    pub fn lost(&self, now: f64) -> Option<f32> {
        self.fresh(now).then_some(self.loss)
    }

    fn bits(&self) -> f32 {
        self.total / (1.0 + self.repair.filter(|_| self.heard.is_some()).unwrap_or(REPAIR))
    }

    /// Bits for the coder and the step of [`STEPS`], asked for all the time.
    pub fn step(&mut self, now: f64, hd: bool) -> (u32, usize) {
        let fresh = self.fresh(now);
        if !fresh {
            // Nothing is known: back to what always was.
            (self.heard, self.seq) = (None, None);
        }
        let over = self.total / self.bits();
        let most = if !fresh {
            BITS as f32
        } else if self.step == HD {
            MOST_HD
        } else {
            MOST
        };
        // More only if it was good for a while. Above the usual only with a
        // new word since the last time, and if the pictures need it.
        let wait = if fresh { 2.0 } else { 5.0 };
        let proven = self.bits() < BITS as f32 || (self.full && self.heard.is_some_and(|h| h > self.rose));
        if now - self.bad >= self.calm && now - self.rose >= wait && proven {
            if self.rose > self.bad {
                self.calm = CALM;
            }
            self.total *= if fresh { 1.08 } else { 1.05 };
            self.rose = now;
        }
        self.total = self.total.clamp(LEAST * over, most * over);
        self.turn(now, hd && fresh, hd);
        (self.bits() as u32, self.step)
    }

    fn turn(&mut self, now: f64, may: bool, hd: bool) {
        if self.step == HD && !may {
            // Switched off, or nobody confirms any more that it works.
            if hd {
                self.trust = (self.trust * 2.0).min(120.0);
            }
            (self.step, self.want, self.turned) = (USUAL, None, now);
            return;
        }
        let bits = self.bits();
        let top = if may { HD } else { USUAL };
        let to = if self.step > 0 && bits < DOWN[self.step] {
            self.step - 1
        } else if self.step < top && bits >= UP[self.step + 1] {
            self.step + 1
        } else {
            self.want = None;
            return;
        };
        let since = match self.want {
            Some((w, since)) if w == to => since,
            _ => {
                self.want = Some((to, now));
                now
            }
        };
        let good = now - self.bad;
        let go = if to < self.step {
            now - since >= 2.0
        } else {
            let calm = if to == HD { self.trust } else { 8.0 };
            now - since >= calm && good >= calm && now - self.turned >= 10.0
        };
        if go {
            if self.step == HD {
                self.trust = (self.trust * 2.0).min(120.0);
            }
            (self.step, self.want, self.turned) = (to, None, now);
        }
    }
}

// ----- between the window and the connection -----

/// How your pictures are to be coded, and what is measured on the way.
pub struct Aim {
    bits: AtomicU32,
    step: AtomicU32,
    /// You allow HD.
    pub hd: AtomicBool,
    /// This PC can't code HD, or not fast enough.
    pub slow: AtomicBool,
    /// Coded pictures there was no room for.
    pub stuck: AtomicU32,
    /// Your pictures that went out, and those of the other one in a call with
    /// one person.
    pub sent: Meter,
    pub seen: Meter,
}

impl Default for Aim {
    fn default() -> Self {
        Self { bits: BITS.into(), step: (USUAL as u32).into(), hd: false.into(), slow: false.into(), stuck: 0.into(), sent: Meter::default(), seen: Meter::default() }
    }
}

impl Aim {
    pub fn set(&self, bits: u32, step: usize) {
        self.bits.store(bits, SeqCst);
        self.step.store(step as u32, SeqCst);
    }
    pub fn get(&self) -> (u32, usize) {
        (self.bits.load(SeqCst), self.step.load(SeqCst) as usize)
    }
}

/// Counts pictures and their bytes. Only ever grows.
#[derive(Default)]
pub struct Meter {
    pictures: AtomicU32,
    bytes: AtomicU64,
    size: AtomicU64,
}

impl Meter {
    pub fn bytes(&self, n: usize) {
        self.bytes.fetch_add(n as u64, SeqCst);
    }
    pub fn picture(&self, w: u32, h: u32) {
        self.size.store((w as u64) << 32 | h as u64, SeqCst);
        self.pictures.fetch_add(1, SeqCst);
    }
}

/// One direction of a call, as it was measured.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Flow {
    pub size: (u32, u32),
    /// Pictures a second.
    pub pictures: f32,
    /// Bits a second, only the pictures and not what the way adds.
    pub bits: f32,
    /// The part of the packets that was lost, from 0 to 1. `None` if nobody
    /// says so.
    pub lost: Option<f32>,
}

impl Flow {
    pub fn words(&self) -> String {
        let bits = if self.bits >= 999_500.0 { format!("{:.1} Mbps", self.bits / 1e6) } else { format!("{:.0} kbps", self.bits / 1e3) };
        let lost = match self.lost.map(|l| l * 100.0) {
            None => "loss unknown".into(),
            Some(l) if l > 0.0 && l < 1.0 => "<1% lost".into(),
            Some(l) => format!("{l:.0}% lost"),
        };
        format!("{}×{} · {:.0} fps · {bits} · {lost}", self.size.0, self.size.1, self.pictures)
    }
}

/// Both directions. `None` if there is no picture.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Numbers {
    pub sending: Option<Flow>,
    pub receiving: Option<Flow>,
}

/// Makes a speed out of two looks at a [`Meter`].
#[derive(Default)]
pub struct Speed {
    last: Option<(f64, u32, u64)>,
}

impl Speed {
    pub fn look(&mut self, now: f64, m: &Meter, lost: Option<f32>) -> Option<Flow> {
        let (pictures, bytes, size) = (m.pictures.load(SeqCst), m.bytes.load(SeqCst), m.size.load(SeqCst));
        let (then, p, b) = self.last.replace((now, pictures, bytes))?;
        let (long, count) = ((now - then) as f32, pictures.wrapping_sub(p));
        (long > 0.0 && count > 0).then(|| Flow { size: ((size >> 32) as u32, size as u32), pictures: count as f32 / long, bits: (bytes - b) as f32 * 8.0 / long, lost })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn taken(fps: f64, seconds: f64, shake: f64) -> usize {
        let mut p = Pace::default();
        (0..(fps * seconds) as usize).filter(|n| p.takes(*n as f64 / fps + if n % 2 == 0 { shake } else { -shake })).count()
    }

    #[test]
    fn a_camera_of_any_speed_gives_twenty_a_second() {
        for (fps, shake) in [(20.0, 0.0), (20.0, 0.004), (24.0, 0.0), (30.0, 0.0), (30.0, 0.006), (29.97, 0.003), (60.0, 0.002)] {
            let n = taken(fps, 10.0, shake);
            assert!((198..=202).contains(&n), "{fps}: {n}");
        }
        // A slow one gives all it has.
        assert_eq!(taken(15.0, 10.0, 0.004), 150);
    }

    #[test]
    fn after_a_pause_nothing_is_caught_up() {
        let mut p = Pace::default();
        assert!(p.takes(0.0) && !p.takes(0.033) && p.takes(0.067));
        assert!(p.takes(5.0) && !p.takes(5.033) && p.takes(5.05));
    }

    #[test]
    fn after_a_lost_picture_only_a_whole_one_goes_out() {
        let mut c = Chain::default();
        assert_eq!(c.next(0.0, true), Next::Whole);
        c.went(0.0, true);
        assert_eq!(c.next(0.05, false), Next::Plain);
        // Somebody asks at once again: they see on, and it comes a bit later.
        assert_eq!((c.next(0.1, true), c.next(0.31, true)), (Next::Plain, Next::Whole));
        c.lost();
        assert_eq!((c.next(0.1, false), c.next(0.31, false)), (Next::Skip, Next::Whole));
        assert!(!c.fits(false) && c.fits(true));
        c.went(0.31, true);
        assert!(c.fits(false) && c.next(0.36, false) == Next::Plain);
    }

    #[test]
    fn asking_is_prompt_and_gets_rare() {
        let mut a = Asks::default();
        // Every picture that can't be seen asks, 30 a second for 10 seconds.
        let at: Vec<f64> = (0..300).map(|n| n as f64 / 30.0).filter(|t| a.now(*t)).collect();
        assert_eq!(at[0], 0.0);
        assert!(at[1] < 0.3 && at[2] < 0.85, "{at:?}");
        assert!((10..=13).contains(&at.len()), "{at:?}");
        assert!(a.now(20.0) && a.now(20.26));
    }

    #[test]
    fn sizes_are_like_the_camera() {
        assert_eq!(size(1920, 1080, USUAL), (960, 544));
        assert_eq!(size(1920, 1080, HD), (1280, 720));
        assert_eq!(size(1280, 720, HD), (1280, 720));
        assert_eq!(size(1280, 960, HD), (960, 720));
        assert_eq!(size(1080, 1920, USUAL), (400, 720));
        assert_eq!(size(1920, 1080, 1), (640, 368));
        assert_eq!(size(1920, 1080, 0), (480, 272));
        // Nothing is blown up.
        for step in 1..=HD {
            assert_eq!(size(640, 480, step), (640, 480));
        }
        assert_eq!((fair(2_000_000, (640, 480)), fair(2_000_000, (1280, 720)), fair(300_000, (640, 480))), (BITS, 2_000_000, 300_000));
    }

    /// A call where the line carries `room` bits a second at each moment.
    /// Whoever sends more loses what is too much. Returns the last answer and
    /// how often the size changed.
    fn call(r: &mut Rate, from: f64, long: f64, hd: bool, room: impl Fn(f64) -> f32) -> ((u32, usize), usize) {
        let (mut last, mut turns, mut seq) = (r.step(from, hd), 0, (from * 1000.0) as u32);
        for n in 1..(long / 0.4) as usize {
            let now = from + n as f64 * 0.4;
            let sent = last.0 as f32;
            if n % 4 == 0 {
                seq += 200;
                let (all, room) = (sent * (1.0 + REPAIR), room(now));
                r.report(now, (((all - room) / all).max(0.0) * 256.0) as u8, seq);
            }
            r.flows(sent, sent * REPAIR);
            let next = r.step(now, hd);
            turns += (next.1 != last.1) as usize;
            last = next;
        }
        (last, turns)
    }

    #[test]
    fn without_a_word_all_stays_as_it_was() {
        let mut r = Rate::default();
        r.begins(0.0);
        for n in 0..1000 {
            r.flows(BITS as f32, BITS as f32 * 0.3);
            let (bits, step) = r.step(n as f64 * 0.4, true);
            assert!(bits.abs_diff(BITS) < 10 && step == USUAL, "{bits}");
        }
        assert_eq!(r.lost(400.0), None);
    }

    #[test]
    fn a_good_line_gets_more_but_never_too_much() {
        let mut r = Rate::default();
        r.begins(0.0);
        let ((bits, step), turns) = call(&mut r, 0.0, 120.0, false, |_| 9e6);
        assert!((1_490_000..=1_500_001).contains(&bits) && step == USUAL && turns == 0, "{bits}");
        // A picture that rests proves nothing.
        let mut r = Rate::default();
        r.begins(0.0);
        for n in 0..300 {
            let now = n as f64 * 0.4;
            r.report(now, 0, n);
            r.flows(100_000.0, 12_000.0);
            assert!(r.step(now, false).0 <= BITS + 20_000);
        }
    }

    #[test]
    fn a_narrow_line_gets_less_and_recovers() {
        let mut r = Rate::default();
        r.begins(0.0);
        let ((bits, step), turns) = call(&mut r, 0.0, 90.0, false, |_| 400_000.0);
        assert!((250_000..480_000).contains(&bits) && step == 1 && turns == 1, "{bits} {step} {turns}");
        let ((bits, step), turns) = call(&mut r, 90.0, 120.0, false, |_| 9e6);
        assert!(bits > 1_400_000 && step == USUAL && turns == 1, "{bits} {step} {turns}");
        // Everything lost: small, but never nothing.
        let ((bits, step), _) = call(&mut r, 210.0, 120.0, false, |_| 1_000.0);
        assert!((149_000..=151_000).contains(&bits) && step == 0, "{bits} {step}");
    }

    #[test]
    fn hd_is_only_for_those_who_want_it_and_can() {
        let mut r = Rate::default();
        r.begins(0.0);
        assert_eq!(call(&mut r, 0.0, 120.0, false, |_| 9e6).0.1, USUAL);
        let ((bits, step), turns) = call(&mut r, 120.0, 60.0, true, |_| 9e6);
        assert!(step == HD && turns == 1 && bits > MOST as u32, "{bits} {step}");
        // The other one says nothing any more: back within some seconds.
        for n in 0..25 {
            r.step(180.0 + n as f64 * 0.4, true);
        }
        let (bits, step) = r.step(190.0, true);
        assert!(step == USUAL && bits <= BITS + 1, "{bits} {step}");
        // It does not go back and forth where it almost fits.
        let mut r = Rate::default();
        r.begins(0.0);
        let (_, turns) = call(&mut r, 0.0, 600.0, true, |_| 1_700_000.0);
        assert!(turns <= 8, "{turns}");
        // Switched off it is over at once.
        let mut r = Rate::default();
        call(&mut r, 0.0, 120.0, true, |_| 9e6);
        assert_eq!(r.step(120.0, false).1, USUAL);
    }

    #[test]
    fn a_jam_in_this_pc_counts_without_any_word() {
        let mut r = Rate::default();
        r.begins(0.0);
        // While it starts, and several times for one jam.
        r.dropped(1.0);
        assert!(r.step(1.0, false).0 >= BITS - 1);
        (0..10).for_each(|n| r.dropped(10.0 + n as f64 * 0.05));
        let bits = r.step(10.5, false).0;
        assert!(bits.abs_diff(880_000) < 10, "{bits}");
        // Slowly back to the usual, not further.
        let last = (0..300).map(|n| r.step(11.0 + n as f64 * 0.4, false).0).last().unwrap();
        assert!(last.abs_diff(BITS) < 10, "{last}");
    }

    #[test]
    fn repairs_come_out_of_the_same_budget() {
        let mut r = Rate::default();
        r.begins(0.0);
        r.report(1.0, 0, 1);
        (0..40).for_each(|_| r.flows(1_000_000.0, 250_000.0));
        let bits = r.step(1.0, false).0 as f32;
        assert!((bits * 1.25 - BITS as f32 * 1.125).abs() < 2_000.0, "{bits}");
    }

    #[test]
    fn old_and_repeated_words_say_nothing() {
        let mut r = Rate::default();
        r.begins(0.0);
        r.report(1.0, 0, 500);
        r.report(2.0, 255, 500);
        r.report(2.0, 255, 400);
        assert_eq!(r.lost(2.0), Some(0.0));
        // The same number again and again is no sign of life.
        (0..20).for_each(|n| r.report(n as f64, 0, 500));
        assert_eq!(r.lost(12.0), None);
        // It may go around.
        r.step(19.0, false);
        r.report(20.0, 64, u32::MAX);
        r.report(21.0, 128, 3);
        assert_eq!(r.lost(21.0), Some(0.5));
    }

    #[test]
    fn numbers_are_what_was_measured() {
        let (m, mut s) = (Meter::default(), Speed::default());
        assert_eq!(s.look(0.0, &m, None), None);
        assert_eq!(s.look(1.0, &m, None), None);
        for _ in 0..40 {
            m.bytes(6_875);
            m.picture(960, 544);
        }
        let f = s.look(3.0, &m, Some(0.021)).unwrap();
        assert_eq!(f.words(), "960×544 · 20 fps · 1.1 Mbps · 2% lost");
        assert_eq!(Flow { bits: 640_000.0, lost: None, ..f }.words(), "960×544 · 20 fps · 640 kbps · loss unknown");
        assert!(Flow { lost: Some(0.004), ..f }.words().ends_with("<1% lost") && Flow { lost: Some(0.0), ..f }.words().ends_with(" 0% lost"));
        // The camera went off.
        assert_eq!(s.look(4.0, &m, Some(0.0)), None);
    }
}
