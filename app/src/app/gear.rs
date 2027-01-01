//! What a call needs from this PC: microphone, speaker, camera, and the
//! pictures of everybody. Runs on its own threads, the window only looks.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use async_channel::bounded;
use glass_kit::film::Picture;
use glass_kit::jobs::Tell;
use glass_kit::live::{self, Camera, Coder, Seer};
use glass_kit::sound::{Mic, Sound, Speaker};

use crate::model::{PersonId, Sight, VOICE, Wires};
use crate::quality::{Aim, Chain, HD, Next, PICTURES, Pace, STEPS, USUAL, fair, size};

/// Samples a second in a call.
const RATE: u32 = 16_000;
/// So many samples wait before the first is heard, and never more than that.
const AHEAD: usize = VOICE * 2;
const MOST: usize = VOICE * 7;

#[derive(Default)]
struct Shared {
    muted: AtomicBool,
    /// How loud you and they are, as bits of a number from 0 to 1.
    mine: AtomicU32,
    theirs: AtomicU32,
    seen: Mutex<HashMap<PersonId, Picture>>,
    /// Your own picture, like in a mirror.
    me: Mutex<Option<Picture>>,
    problem: Mutex<Option<String>>,
}

pub struct Gear {
    shared: Arc<Shared>,
    _mic: Mic,
    _speaker: Speaker,
    camera: Option<Camera>,
    /// Where the pictures of the camera go to be coded.
    code: Option<SyncSender<Shot>>,
    out: async_channel::Sender<(Vec<u8>, f64)>,
    whole: Arc<AtomicBool>,
    aim: Arc<Aim>,
    /// The clock of your pictures. It goes on when the camera changes.
    start: Instant,
    tell: Tell<()>,
}

/// How loud a piece is, from 0 to 1, as an ear hears it.
fn loud(s: &[i16]) -> f32 {
    if s.is_empty() {
        return 0.0;
    }
    let mean = s.iter().map(|v| (*v as f32 / 32768.0).powi(2)).sum::<f32>() / s.len() as f32;
    // Quieter than 50 dB below the loudest is nothing.
    ((10.0 * mean.max(1e-9).log10() + 50.0) / 40.0).clamp(0.0, 1.0)
}

/// Cuts what the microphone hears into the pieces of a call.
#[derive(Default)]
struct Pieces {
    left: Vec<i16>,
}

impl Pieces {
    fn add(&mut self, s: &[i16], muted: bool, mut out: impl FnMut(Vec<i16>)) {
        if muted {
            self.left.resize(self.left.len() + s.len(), 0);
        } else {
            self.left.extend_from_slice(s);
        }
        while self.left.len() >= VOICE {
            let rest = self.left.split_off(VOICE);
            out(std::mem::replace(&mut self.left, rest));
        }
    }
}

/// Evens out what comes too early or too late.
#[derive(Default)]
struct Ear {
    wait: VecDeque<i16>,
    /// Enough has gathered to begin.
    runs: bool,
}

impl Ear {
    fn add(&mut self, s: Vec<i16>) {
        self.wait.extend(s);
        // Whoever is far behind catches up at once.
        if self.wait.len() > MOST {
            self.wait.drain(..self.wait.len() - AHEAD);
        }
    }
    fn give(&mut self, to: &mut [i16]) {
        self.runs |= self.wait.len() >= AHEAD;
        for s in to.iter_mut() {
            *s = if self.runs { self.wait.pop_front().unwrap_or(0) } else { 0 };
        }
        if self.wait.is_empty() {
            self.runs = false;
        }
    }
}

/// A picture of the camera, and when it was taken.
struct Shot {
    picture: Picture,
    at: f64,
}

/// Makes H.264 out of the pictures until nobody sends any more.
fn code(from: Receiver<Shot>, out: &async_channel::Sender<(Vec<u8>, f64)>, whole: &AtomicBool, aim: &Aim, shared: &Shared) {
    let gap = 1.0 / PICTURES as f64;
    let mut coder: Option<Coder> = None;
    let mut chain = Chain::default();
    // The bits it was told and since when it is there, a size it could not do,
    // and whether it takes no other number of bits.
    let (mut told, mut born, mut refused, mut fixed) = (0, 0.0, None, false);
    // How long one picture takes.
    let (mut takes, mut count) = (0.0f64, 0);
    for Shot { picture, at } in from {
        let next = chain.next(at, whole.load(SeqCst));
        if next == Next::Skip {
            continue;
        }
        let begun = Instant::now();
        let (bits, step) = aim.get();
        let to = size(picture.width, picture.height, step);
        let other = refused != Some(to) && coder.as_ref().is_none_or(|c| c.size() != to);
        let bits = fair(bits, to);
        // A new one costs a whole picture, so not for every small change.
        let late = fixed && bits.abs_diff(told) * 4 >= told && at - born >= 5.0;
        if other || late || coder.is_none() {
            born = at;
            match Coder::new(to.0, to.1, PICTURES, bits) {
                Ok(c) => (coder, told, fixed, takes, count) = (Some(c), bits, false, 0.0, 0),
                // What worked goes on.
                Err(_) if coder.is_some() || step > USUAL => {
                    refused = Some(to);
                    aim.slow.store(true, SeqCst);
                }
                Err(e) => {
                    *shared.problem.lock().unwrap() = Some(e);
                    return;
                }
            }
        }
        let Some(c) = coder.as_mut() else { continue };
        if !fixed && bits.abs_diff(told) * 20 >= told {
            match c.bits(bits) {
                Ok(()) => told = bits,
                Err(_) => fixed = true,
            }
        }
        if next == Next::Whole {
            c.whole();
        }
        let to = c.size();
        // One that has the right size already is taken as it is.
        let p = if (picture.width, picture.height) == to { picture } else { live::fill(&picture, to.0, to.1, false) };
        match c.code(&p, at - born, gap) {
            Ok(bytes) if !bytes.is_empty() => {
                let all = live::parts(&bytes).iter().any(|p| p.0 == 5);
                let len = bytes.len();
                if !chain.fits(all) {
                    // It did not listen, the next one is asked again.
                } else if out.try_send((bytes, at)).is_ok() {
                    chain.went(at, all);
                    if all {
                        // Whoever asked meanwhile has it now.
                        whole.store(false, SeqCst);
                    }
                    aim.sent.bytes(len);
                    aim.sent.picture(to.0, to.1);
                } else {
                    // The line is full: nothing that builds on this one helps.
                    chain.lost();
                    aim.stuck.fetch_add(1, SeqCst);
                }
            }
            Ok(_) => {}
            Err(_) => {
                chain.lost();
                coder = None;
                if step > USUAL {
                    aim.slow.store(true, SeqCst);
                }
            }
        }
        takes += (begun.elapsed().as_secs_f64() - takes) * 0.1;
        count += 1;
        // A PC that is busy with it all the time sends fewer pictures, not
        // better ones.
        if step > USUAL && count > 40 && takes > gap * 0.8 {
            aim.slow.store(true, SeqCst);
        }
    }
}

/// Whether this can be seen. What follows a gap builds on something that never
/// came, until the next whole picture.
fn follows(ready: &mut bool, s: &Sight) -> bool {
    *ready &= !s.gap;
    *ready |= live::parts(&s.code).iter().any(|p| p.0 == 5);
    *ready
}

/// Makes pictures out of the H.264 of one person.
fn see(who: PersonId, from: Receiver<Sight>, lost: &async_channel::Sender<()>, aim: &Aim, shared: &Shared, tell: &Tell<()>) {
    // Said once is enough until it was heard.
    let ask = || {
        let _ = lost.try_send(());
    };
    let mut seer: Option<Seer> = None;
    // Nothing can be seen before the first whole picture.
    let mut ready = false;
    for s in from {
        if !follows(&mut ready, &s) {
            ask();
            continue;
        }
        if seer.is_none() {
            seer = Seer::new().ok();
        }
        match seer.as_mut().map(|e| e.see(&s.code, s.at)) {
            Some(Ok(all)) => {
                if let Some(p) = all.into_iter().next_back() {
                    if who.is_empty() {
                        aim.seen.picture(p.width, p.height);
                    }
                    // Turning takes a while: nobody waits for it at the lock.
                    let p = live::turned(p, s.turn);
                    shared.seen.lock().unwrap().insert(who.clone(), p);
                    tell.send(());
                }
            }
            _ => {
                (seer, ready) = (None, false);
                ask();
            }
        }
    }
}

/// Gives the pictures of everybody to a thread for each of them.
fn share_out(from: async_channel::Receiver<Sight>, lost: async_channel::Sender<()>, aim: Arc<Aim>, shared: Arc<Shared>, tell: Tell<()>) {
    // With each of them whether one of theirs did not fit.
    let mut all: HashMap<PersonId, (SyncSender<Sight>, bool)> = HashMap::new();
    while let Ok(mut s) = from.recv_blocking() {
        // In a call with one person nobody has a name.
        if s.who.is_empty() {
            aim.seen.bytes(s.code.len());
        }
        let (to, gap) = all.entry(s.who.clone()).or_insert_with(|| {
            let (to, from) = sync_channel(24);
            let (who, lost, aim, shared, tell) = (s.who.clone(), lost.clone(), aim.clone(), shared.clone(), tell.clone());
            std::thread::spawn(move || see(who, from, &lost, &aim, &shared, &tell));
            (to, false)
        });
        // One that can't keep up starts again at a whole picture.
        s.gap |= *gap;
        *gap = to.try_send(s).is_err();
        if *gap {
            let _ = lost.try_send(());
        }
    }
}

impl Gear {
    /// Listens and plays at once, with the devices of these names. The camera
    /// stays off.
    pub fn start(mic: &str, speaker: &str, tell: Tell<()>) -> (Self, Wires) {
        let shared = Arc::new(Shared::default());
        let (voice, mic_out) = bounded(6);
        let (ear_in, heard) = bounded::<Vec<i16>>(32);
        let (out, camera_out) = bounded(6);
        let (eyes, sights) = bounded(64);
        let (whole, lost, aim) = (Arc::new(AtomicBool::new(true)), bounded(1), Arc::new(Aim::default()));

        let (s, fails, mut pieces) = (shared.clone(), shared.clone(), Pieces::default());
        let mic = Mic::start(
            mic,
            true,
            RATE,
            move |new| {
                let muted = s.muted.load(SeqCst);
                s.mine.store(if muted { 0.0 } else { loud(new) }.to_bits(), SeqCst);
                pieces.add(new, muted, |p| {
                    let _ = voice.try_send(p);
                });
            },
            move |e| *fails.problem.lock().unwrap() = Some(e),
        );
        let (s, fails, mut ear) = (shared.clone(), shared.clone(), Ear::default());
        let speaker = Speaker::start(
            speaker,
            true,
            RATE,
            1,
            move |to| {
                while let Ok(p) = heard.try_recv() {
                    ear.add(p);
                }
                ear.give(to);
                s.theirs.store(loud(to).to_bits(), SeqCst);
                true
            },
            move |e| *fails.problem.lock().unwrap() = Some(e),
        );
        let (l, a, s, t) = (lost.0.clone(), aim.clone(), shared.clone(), tell.clone());
        std::thread::spawn(move || share_out(sights, l, a, s, t));
        let wires = Wires { mic: mic_out, ear: ear_in, camera: camera_out, eyes, whole: whole.clone(), lost, aim: aim.clone() };
        (Self { shared, _mic: mic, _speaker: speaker, camera: None, code: None, out, whole, aim, start: Instant::now(), tell }, wires)
    }

    pub fn mute(&self, on: bool) {
        self.shared.muted.store(on, SeqCst);
    }

    /// Turns the camera with this name on, or whichever is on off. `hd`: the
    /// picture may get larger than usual, if everything else allows it.
    pub fn camera(&mut self, id: Option<&str>, hd: bool) {
        (self.camera, self.code) = (None, None);
        *self.shared.me.lock().unwrap() = None;
        let Some(id) = id else { return };
        let (to, from) = sync_channel(1);
        self.aim.hd.store(hd, SeqCst);
        let (out, whole, aim, s) = (self.out.clone(), self.whole.clone(), self.aim.clone(), self.shared.clone());
        std::thread::spawn(move || code(from, &out, &whole, &aim, &s));
        let (start, mut pace) = (self.start, Pace::default());
        let (s, fails, tell, send) = (self.shared.clone(), self.shared.clone(), self.tell.clone(), to.clone());
        self.camera = Some(Camera::start(
            id,
            STEPS[if hd { HD } else { USUAL }].0,
            move |p| {
                // Its time is when it came, not when somebody gets to it.
                let at = start.elapsed().as_secs_f64();
                *s.me.lock().unwrap() = Some(live::fit(&p, 480, 480 * p.height / p.width.max(1), true));
                tell.send(());
                // One that is still being coded is left out.
                if pace.takes(at) {
                    let _ = send.try_send(Shot { picture: p, at });
                }
            },
            move |e| *fails.problem.lock().unwrap() = Some(e),
        ));
        self.code = Some(to);
    }

    /// How loud you are, and how loud they are.
    pub fn loud(&self) -> (f32, f32) {
        let f = |a: &AtomicU32| f32::from_bits(a.load(SeqCst));
        (f(&self.shared.mine), f(&self.shared.theirs))
    }
    /// The pictures that came since the last time.
    pub fn seen(&self) -> Vec<(PersonId, Picture)> {
        self.shared.seen.lock().unwrap().drain().collect()
    }
    pub fn me(&self) -> Option<Picture> {
        self.shared.me.lock().unwrap().take()
    }
    pub fn problem(&self) -> Option<String> {
        self.shared.problem.lock().unwrap().take()
    }
}

/// Two drops that fall into water, then a rest. `down`: somebody calls you.
/// Otherwise a softer one while you wait for them.
pub fn bell(calls_you: bool) -> Sound {
    const RATE: u32 = 48_000;
    let notes: &[(f32, f32)] = if calls_you { &[(0.0, 659.3), (0.16, 880.0), (0.55, 659.3), (0.71, 987.8)] } else { &[(0.0, 440.0), (0.22, 554.4)] };
    let long = if calls_you { 2.4 } else { 3.2 };
    let mut out = vec![0.0f32; (long * RATE as f32) as usize];
    for (from, high) in notes {
        let from = (from * RATE as f32) as usize;
        let mut turn = 0.0f32;
        for (n, s) in out[from..].iter_mut().enumerate() {
            let t = n as f32 / RATE as f32;
            // A drop starts a little higher and settles.
            turn += high * (1.0 + 0.5 * (-t * 60.0).exp()) / RATE as f32;
            let swell = (t * 400.0).min(1.0) * (-t * if calls_you { 6.0 } else { 7.0 }).exp();
            let wave = (turn * std::f32::consts::TAU).sin() + 0.22 * (turn * 2.0 * std::f32::consts::TAU).sin();
            *s += wave * swell * if calls_you { 0.26 } else { 0.12 };
        }
    }
    Sound { rate: RATE, channels: 1, samples: out.into_iter().map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quality::BITS;

    #[test]
    fn a_voice_is_cut_and_silence_stays_silence() {
        let (mut p, mut all) = (Pieces::default(), Vec::new());
        p.add(&[5; 700], false, |x| all.push(x));
        assert!(all.is_empty());
        p.add(&[7; 1400], true, |x| all.push(x));
        assert_eq!(all.iter().map(Vec::len).collect::<Vec<_>>(), [VOICE, VOICE]);
        // What was said before the click still goes out, nothing after it.
        assert!(all[0][..700].iter().all(|s| *s == 5) && all[0][700..].iter().chain(&all[1]).all(|s| *s == 0));
        assert_eq!(p.left.len(), 700 + 1400 - 2 * VOICE);
    }

    #[test]
    fn the_ear_waits_and_catches_up() {
        let mut e = Ear::default();
        let mut to = vec![1; 160];
        e.add(vec![9; VOICE]);
        e.give(&mut to);
        assert!(to.iter().all(|s| *s == 0), "one piece is not enough");
        e.add(vec![9; VOICE]);
        e.give(&mut to);
        assert!(to.iter().all(|s| *s == 9));
        // Much at once: only the newest is kept.
        e.add(vec![3; VOICE * 12]);
        assert_eq!(e.wait.len(), AHEAD);
        // Empty: silence, and it waits again.
        e.give(&mut vec![0; AHEAD + 10]);
        e.add(vec![4; VOICE]);
        e.give(&mut to);
        assert!(to.iter().all(|s| *s == 0));
    }

    #[test]
    fn loudness() {
        assert_eq!(loud(&[0; 100]), 0.0);
        assert!(loud(&[12_000; 100]) > 0.9 && (0.05..0.7).contains(&loud(&[600; 100])));
    }

    /// Your pictures through the whole way and back, without any device.
    #[test]
    fn pictures_go_out_and_come_back() {
        let shared = Arc::new(Shared::default());
        let (out, camera) = bounded(64);
        let (whole, aim, lost) = (AtomicBool::new(true), Arc::new(Aim::default()), bounded(1));
        let (to, from) = sync_channel(1);
        let (s, a) = (shared.clone(), aim.clone());
        let coding = std::thread::spawn(move || code(from, &out, &whole, &a, &s));
        for n in 0..14 {
            to.send(shot(n, 320)).unwrap();
        }
        drop(to);
        coding.join().unwrap();
        let (eyes, sights) = bounded(64);
        let (tell, _heard) = Tell::alone();
        let (l, a, s) = (lost.0.clone(), aim.clone(), shared.clone());
        let looks = std::thread::spawn(move || share_out(sights, l, a, s, tell));
        // Somebody who joins in the middle asks for a whole picture first.
        let mut all = Vec::new();
        while let Ok(p) = camera.try_recv() {
            all.push(p);
        }
        assert!(all.len() > 6, "{}", all.len());
        for (who, from) in [("a", 0), ("late", 2)] {
            for (code, at) in &all[from..] {
                eyes.send_blocking(Sight { who: who.into(), code: code.clone(), turn: 1, at: *at, gap: false }).unwrap();
            }
        }
        drop(eyes);
        looks.join().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(700));
        let seen = shared.seen.lock().unwrap();
        assert_eq!((seen["a"].width, seen["a"].height), (320, 320));
        assert!(!seen.contains_key("late") && lost.1.try_recv().is_ok());
    }

    fn shot(n: u32, side: u32) -> Shot {
        Shot { picture: super::super::round::made_face(n as f32 * 0.05, side), at: n as f64 * 0.05 }
    }
    fn whole_one(code: &[u8]) -> bool {
        live::parts(code).iter().any(|p| p.0 == 5)
    }

    /// The line is full for a while: what builds on a lost picture is not sent.
    #[test]
    fn a_full_line_goes_on_with_a_whole_picture() {
        let (shared, aim, whole) = (Shared::default(), Aim::default(), AtomicBool::new(true));
        let (out, camera) = bounded(3);
        // Without room between them: it takes the next only when it is ready.
        let (to, from) = sync_channel(0);
        std::thread::scope(|s| {
            let coding = s.spawn(|| code(from, &out, &whole, &aim, &shared));
            let mut all = Vec::new();
            for n in 0..30 {
                // Nobody takes anything until the tenth.
                if n >= 10 {
                    while let Ok(p) = camera.try_recv() {
                        all.push(p);
                    }
                }
                to.send(shot(n, 160)).unwrap();
            }
            drop(to);
            coding.join().unwrap();
            while let Ok(p) = camera.try_recv() {
                all.push(p);
            }
            // Three went out, the fourth found no room.
            let gap = all.windows(2).position(|w| w[1].1 - w[0].1 > 0.051).expect("a gap");
            assert_eq!(gap, 2);
            assert!(whole_one(&all[gap + 1].0), "nothing can be seen after the gap");
            assert!(all.iter().skip(1).filter(|p| whole_one(&p.0)).count() <= 2, "whole ones are rare");
            assert!(aim.stuck.load(SeqCst) >= 1);
        });
    }

    /// Another size and other bits while it runs, seen by the other side.
    #[test]
    fn the_size_changes_in_between() {
        let (shared, aim, whole) = (Shared::default(), Aim::default(), AtomicBool::new(true));
        let (out, camera) = bounded(200);
        let (to, from) = sync_channel(0);
        std::thread::scope(|s| {
            s.spawn(|| code(from, &out, &whole, &aim, &shared));
            for n in 0..30 {
                // What is waiting there was still coded as before.
                match n {
                    10 => aim.set(300_000, 1),
                    20 => aim.set(BITS, USUAL),
                    _ => {}
                }
                to.send(shot(n, 720)).unwrap();
            }
            drop(to);
        });
        let mut seer = Seer::new().unwrap();
        let (mut sizes, mut last, mut before) = (Vec::new(), -1.0, false);
        while let Ok((code, at)) = camera.try_recv() {
            assert!(at > last, "time goes on");
            last = at;
            for p in seer.see(&code, at).unwrap() {
                if sizes.last() != Some(&(p.width, p.height)) {
                    // On a busy PC Windows gives a whole picture together with the next.
                    assert!(whole_one(&code) || before, "a new size begins with a whole picture");
                    sizes.push((p.width, p.height));
                }
            }
            before = whole_one(&code);
        }
        assert_eq!(sizes, [(720, 720), (480, 480), (720, 720)]);
        assert!(shared.problem.lock().unwrap().is_none() && !aim.slow.load(SeqCst));
    }

    /// One picture got lost on the way through this PC.
    #[test]
    fn after_a_gap_nothing_is_shown_until_a_whole_picture() {
        let mut c = Coder::new(160, 160, PICTURES, 300_000).unwrap();
        let mut all = Vec::new();
        for n in 0..12 {
            if n == 8 {
                c.whole();
            }
            all.push(c.code(&shot(n, 160).picture, n as f64 * 0.05, 0.05).unwrap());
        }
        let (lost, asked) = bounded(1);
        let (shared, aim) = (Shared::default(), Aim::default());
        let (tell, heard) = Tell::alone();
        let (to, from) = sync_channel(24);
        let (mut ready, mut good, mut seer, mut seen) = (false, Vec::new(), Seer::new().unwrap(), 0);
        for (n, code) in all.into_iter().enumerate().filter(|(n, _)| *n != 4) {
            let s = Sight { who: String::new(), code, turn: 0, at: n as f64 * 0.05, gap: n == 5 };
            if follows(&mut ready, &s) {
                good.push(n);
                seen += seer.see(&s.code, s.at).unwrap().len();
            }
            to.send(s).unwrap();
        }
        // Nothing that builds on the lost one, and none of the others is missing.
        assert_eq!((good, seen), (vec![0, 1, 2, 3, 8, 9, 10, 11], 8));
        drop(to);
        see(String::new(), from, &lost, &aim, &shared, &tell);
        // Of two that come at once only the newer one is shown, and that can
        // happen after each of the two whole ones.
        let shown = heard.try_iter().count();
        assert!((6..=8).contains(&shown), "{shown}");
        // It asked, and only one word waits.
        assert!(asked.try_recv().is_ok() && asked.try_recv().is_err());
    }

    #[test]
    fn bells_are_soft_and_end_quiet() {
        for calls in [true, false] {
            let b = bell(calls);
            let most = b.samples.iter().map(|s| s.unsigned_abs()).max().unwrap();
            assert!((2_000..24_000).contains(&most), "{most}");
            assert!(b.samples[b.samples.len() - 500..].iter().all(|s| s.unsigned_abs() < 400));
        }
    }
}
