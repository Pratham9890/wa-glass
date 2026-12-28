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

/// Samples a second in a call.
const RATE: u32 = 16_000;
/// Your picture is at most so large, and there are so many of them a second.
const WIDE: u32 = 960;
const HIGH: u32 = 720;
const PICTURES: u32 = 20;
const BITS: u32 = 1_100_000;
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
    code: Option<SyncSender<Picture>>,
    out: async_channel::Sender<(Vec<u8>, f64)>,
    whole: Arc<AtomicBool>,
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

/// How large your picture is sent: like the camera, at most this large, both
/// sides a multiple of 16.
fn size(w: u32, h: u32) -> (u32, u32) {
    let k = (WIDE as f32 / w as f32).min(HIGH as f32 / h as f32).min(1.0);
    let f = |v: u32| (((v as f32 * k) / 16.0).round() as u32 * 16).max(64);
    (f(w), f(h))
}

/// Makes H.264 out of the pictures until nobody sends any more.
fn code(from: Receiver<Picture>, out: &async_channel::Sender<(Vec<u8>, f64)>, whole: &AtomicBool, shared: &Shared) {
    let (mut coder, mut last): (Option<Coder>, f64) = (None, -1.0);
    let start = Instant::now();
    let gap = 1.0 / PICTURES as f64;
    for p in from {
        let at = start.elapsed().as_secs_f64();
        if at - last < gap * 0.8 {
            continue;
        }
        let to = size(p.width, p.height);
        let p = live::fill(&p, to.0, to.1, false);
        if coder.as_ref().is_none_or(|c| c.size() != to) {
            coder = match Coder::new(to.0, to.1, PICTURES, BITS) {
                Ok(c) => Some(c),
                Err(e) => {
                    *shared.problem.lock().unwrap() = Some(e);
                    return;
                }
            };
        }
        let c = coder.as_mut().expect("just made");
        if whole.swap(false, SeqCst) {
            c.whole();
        }
        match c.code(&p, at, gap) {
            // If the line is full, all that follows needs a whole picture.
            Ok(bytes) if !bytes.is_empty() => {
                if out.try_send((bytes, at)).is_err() {
                    whole.store(true, SeqCst);
                }
            }
            Ok(_) => {}
            Err(_) => coder = None,
        }
        last = at;
    }
}

/// Makes pictures out of the H.264 of one person.
fn see(who: PersonId, from: Receiver<Sight>, lost: &AtomicBool, shared: &Shared, tell: &Tell<()>) {
    let mut seer: Option<Seer> = None;
    // Nothing can be seen before the first whole picture.
    let mut ready = false;
    for s in from {
        ready |= live::parts(&s.code).iter().any(|p| p.0 == 5);
        if !ready {
            lost.store(true, SeqCst);
            continue;
        }
        if seer.is_none() {
            seer = Seer::new().ok();
        }
        match seer.as_mut().map(|e| e.see(&s.code, s.at)) {
            Some(Ok(all)) => {
                if let Some(p) = all.into_iter().next_back() {
                    shared.seen.lock().unwrap().insert(who.clone(), live::turned(p, s.turn));
                    tell.send(());
                }
            }
            _ => {
                (seer, ready) = (None, false);
                lost.store(true, SeqCst);
            }
        }
    }
}

/// Gives the pictures of everybody to a thread for each of them.
fn share_out(from: async_channel::Receiver<Sight>, lost: Arc<AtomicBool>, shared: Arc<Shared>, tell: Tell<()>) {
    let mut all: HashMap<PersonId, SyncSender<Sight>> = HashMap::new();
    while let Ok(s) = from.recv_blocking() {
        let to = all.entry(s.who.clone()).or_insert_with(|| {
            let (to, from) = sync_channel(24);
            let (who, lost, shared, tell) = (s.who.clone(), lost.clone(), shared.clone(), tell.clone());
            std::thread::spawn(move || see(who, from, &lost, &shared, &tell));
            to
        });
        // One that can't keep up starts again at a whole picture.
        if to.try_send(s).is_err() {
            lost.store(true, SeqCst);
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
        let (whole, lost) = (Arc::new(AtomicBool::new(true)), Arc::new(AtomicBool::new(false)));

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
        let (l, s, t) = (lost.clone(), shared.clone(), tell.clone());
        std::thread::spawn(move || share_out(sights, l, s, t));
        let wires = Wires { mic: mic_out, ear: ear_in, camera: camera_out, eyes, whole: whole.clone(), lost };
        (Self { shared, _mic: mic, _speaker: speaker, camera: None, code: None, out, whole, tell }, wires)
    }

    pub fn mute(&self, on: bool) {
        self.shared.muted.store(on, SeqCst);
    }

    /// Turns the camera with this name on, or whichever is on off.
    pub fn camera(&mut self, id: Option<&str>) {
        (self.camera, self.code) = (None, None);
        *self.shared.me.lock().unwrap() = None;
        let Some(id) = id else { return };
        let (to, from) = sync_channel(1);
        let (out, whole, s) = (self.out.clone(), self.whole.clone(), self.shared.clone());
        std::thread::spawn(move || code(from, &out, &whole, &s));
        let (s, fails, tell, send) = (self.shared.clone(), self.shared.clone(), self.tell.clone(), to.clone());
        self.camera = Some(Camera::start(
            id,
            WIDE,
            move |p| {
                *s.me.lock().unwrap() = Some(live::fit(&p, 480, 480 * p.height / p.width.max(1), true));
                tell.send(());
                // One that is still being coded is left out.
                let _ = send.try_send(p);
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
    fn loudness_and_sizes() {
        assert_eq!(loud(&[0; 100]), 0.0);
        assert!(loud(&[12_000; 100]) > 0.9 && (0.05..0.7).contains(&loud(&[600; 100])));
        assert_eq!(size(1920, 1080), (960, 544));
        assert_eq!(size(640, 480), (640, 480));
        assert_eq!(size(1080, 1920), (400, 720));
    }

    /// Your pictures through the whole way and back, without any device.
    #[test]
    fn pictures_go_out_and_come_back() {
        let shared = Arc::new(Shared::default());
        let (out, camera) = bounded(64);
        let (whole, lost) = (AtomicBool::new(true), Arc::new(AtomicBool::new(false)));
        let (to, from) = sync_channel(1);
        let s = shared.clone();
        let coding = std::thread::spawn(move || code(from, &out, &whole, &s));
        for n in 0..14 {
            to.send(super::super::round::made_face(n as f32 * 0.05, 320)).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        drop(to);
        coding.join().unwrap();
        let (eyes, sights) = bounded(64);
        let (tell, _heard) = Tell::alone();
        let (l, s) = (lost.clone(), shared.clone());
        let looks = std::thread::spawn(move || share_out(sights, l, s, tell));
        // Somebody who joins in the middle asks for a whole picture first.
        let mut all = Vec::new();
        while let Ok(p) = camera.try_recv() {
            all.push(p);
        }
        assert!(all.len() > 6, "{}", all.len());
        for (who, from) in [("a", 0), ("late", 2)] {
            for (code, at) in &all[from..] {
                eyes.send_blocking(Sight { who: who.into(), code: code.clone(), turn: 1, at: *at }).unwrap();
            }
        }
        drop(eyes);
        looks.join().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(700));
        let seen = shared.seen.lock().unwrap();
        assert_eq!((seen["a"].width, seen["a"].height), (320, 320));
        assert!(!seen.contains_key("late") && lost.load(SeqCst));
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
