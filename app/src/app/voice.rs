//! Voice messages: listening to them, one after the other, and speaking them.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use glass_kit::film::Picture;
use glass_kit::live::{self, Camera};
use glass_kit::ogg;
use glass_kit::prelude::*;
use glass_kit::sound::{Device, Mic, Player, Sound};

use super::people::{INK, MILK};
use super::{Pools, piece, talk, tap};
use crate::model::{Ask, Kind, Media, Message, More, Status};

const SPEEDS: [f32; 3] = [1.0, 1.5, 2.0];
/// Bars in a voice message, as WhatsApp sends them.
const BARS: usize = 64;
/// One bar of what is being recorded is so many samples.
const PIECE: usize = ogg::MIC_RATE as usize / 12;
/// Shorter ones were a slip of the finger.
const LEAST: f32 = 0.5;

/// How far the one that plays is.
#[derive(Clone, Copy)]
pub struct Now {
    pub on: bool,
    pub at: f32,
    pub long: f32,
    pub speed: f32,
}

pub enum Got {
    Sound(String, Result<Arc<Sound>, String>, Vec<u8>),
    Made(usize, Result<(PathBuf, u64), String>, Vec<u8>, f32),
    Devices([Vec<Device>; 3]),
}

/// What the microphone has heard so far.
#[derive(Default)]
struct Taken {
    writer: Option<ogg::Writer>,
    on: bool,
    count: usize,
    /// How loud it was, from 0 to 1.
    bars: Vec<f32>,
    /// The bar that is being filled: the sum of its squares, and how many.
    sum: (f64, usize),
    problem: Option<String>,
}

impl Taken {
    fn hear(&mut self, samples: &[i16]) {
        if !self.on {
            return;
        }
        if let Some(w) = &mut self.writer
            && let Err(e) = w.add(samples)
        {
            (self.on, self.problem) = (false, Some(e));
            return;
        }
        self.count += samples.len();
        for s in samples {
            self.sum.0 += (*s as f64).powi(2);
            self.sum.1 += 1;
            if self.sum.1 == PIECE {
                let loud = (self.sum.0 / PIECE as f64).sqrt() as f32;
                self.bars.push((loud / 5000.0).powf(0.6).min(1.0));
                self.sum = (0.0, 0);
            }
        }
    }
    fn long(&self) -> f32 {
        self.count as f32 / ogg::MIC_RATE as f32
    }
}

pub struct Record {
    pub who: usize,
    /// Dropped, it stops listening.
    mic: Option<Mic>,
    taken: Arc<Mutex<Taken>>,
    /// Made-up: nobody speaks.
    since: Option<f64>,
}

fn listen(name: &str, taken: &Arc<Mutex<Taken>>) -> Mic {
    let (hears, fails) = (taken.clone(), taken.clone());
    Mic::start(name, false, ogg::MIC_RATE, move |s| hears.lock().unwrap().hear(s), move |e| fails.lock().unwrap().problem = Some(e))
}

/// The newest picture of the camera, and why there is none.
type Seen = (Option<Picture>, Option<String>);

/// The camera is tried out.
struct Mirror {
    /// Dropped, it goes off.
    _camera: Option<Camera>,
    seen: Arc<Mutex<Seen>>,
    image: Option<(ImageId, (u32, u32))>,
    /// When it was last on screen.
    frame: u64,
}

pub struct Voice {
    jobs: Jobs<Got>,
    who: usize,
    pub id: String,
    player: Option<Player>,
    /// Made-up ones only count the time: where it is, and whether it runs.
    clock: Option<(f32, f32, bool)>,
    speed: f32,
    waves: HashMap<String, Vec<u8>>,
    pub rec: Option<Record>,
    pub thrown: Option<Record>,
    /// The microphone and speaker that were chosen, empty for the ones of
    /// Windows.
    pub mic: String,
    pub speaker: String,
    pub camera: String,
    /// All there are, asked for when the settings open.
    pub devices: Option<[Vec<Device>; 3]>,
    /// The microphone is tried out: what it heard, and the frame in which
    /// this was last on screen.
    trial: Option<(Option<Mic>, Arc<Mutex<Taken>>, u64)>,
    /// The speaker is tried out.
    drops: Option<Player>,
    mirror: Option<Mirror>,
}

impl Voice {
    /// Whether somebody speaks into this chat.
    pub fn records(&self, k: usize) -> bool {
        self.rec.as_ref().is_some_and(|r| r.who == k)
    }
    pub fn new(ctx: &Context, shell: &Shell) -> Self {
        let read = |name: &str| shell.settings.get(name).unwrap_or("").to_string();
        Self {
            jobs: Jobs::new(ctx),
            who: 0,
            id: String::new(),
            player: None,
            clock: None,
            speed: shell.settings.read("voice speed").unwrap_or(1.0),
            waves: HashMap::new(),
            rec: None,
            thrown: None,
            mic: read("microphone"),
            speaker: read("speaker"),
            camera: read("camera"),
            devices: None,
            trial: None,
            drops: None,
            mirror: None,
        }
    }

    pub fn now(&self, id: &str) -> Option<Now> {
        if self.id != id {
            return None;
        }
        if let Some((at, long, on)) = self.clock {
            return Some(Now { on, at, long, speed: self.speed });
        }
        let p = self.player.as_ref()?;
        Some(Now { on: p.on(), at: p.at(), long: p.long(), speed: self.speed })
    }

    /// How loud one is that did not say it itself.
    pub fn wave_of(&self, id: &str) -> Vec<u8> {
        self.waves.get(id).cloned().unwrap_or_default()
    }

    /// Microphone or camera are being tried out.
    pub fn tries(&self) -> bool {
        self.trial.is_some() || self.mirror.is_some()
    }

    pub fn stop(&mut self) {
        (self.player, self.clock) = (None, None);
        self.id.clear();
    }

    pub fn clear(&mut self) {
        self.stop();
        (self.rec, self.thrown) = (None, None);
    }
}

impl Pools {
    /// Its button was clicked.
    pub(super) fn voice_play(&mut self, ctx: &mut Context, shell: &mut Shell, k: usize, m: &Message) {
        ctx.request_repaint();
        if self.voice.id == m.id {
            if let Some(c) = &mut self.voice.clock {
                c.2 = !c.2;
            } else if let Some(p) = &mut self.voice.player {
                if p.on() { p.pause() } else { p.go_on() }
            }
            return;
        }
        self.voice.stop();
        self.film_quiet();
        if !m.own && !m.heard {
            if let Some(i) = self.chats[k].find(&m.id) {
                self.chats[k].messages[i].m.heard = true;
            }
            self.ask(Ask::Heard { chat: m.chat.clone(), id: m.id.clone() });
        }
        (self.voice.who, self.voice.id) = (k, m.id.clone());
        let Some(file) = m.media.as_ref().and_then(|p| p.file.clone()) else {
            if self.made_up {
                self.voice.clock = Some((0.0, crate::link::long_of(&m.detail).max(1) as f32, true));
            } else {
                // Goes on once it is here.
                self.voice.id.clear();
                self.open_file(shell, m);
            }
            return;
        };
        let id = m.id.clone();
        self.voice.jobs.run(move || {
            let sound = Sound::read(&file).map(Arc::new);
            let wave = sound.as_ref().map_or(Vec::new(), |s| ogg::wave(&s.mono(), BARS));
            Got::Sound(id, sound, wave)
        });
    }

    pub(super) fn voice_seek(&mut self, to: f32) {
        if let Some(c) = &mut self.voice.clock {
            c.0 = c.1 * to;
        } else if let Some(p) = &mut self.voice.player {
            let at = p.long() * to;
            p.seek(at);
        }
    }

    pub(super) fn voice_speed(&mut self, shell: &mut Shell) {
        let n = SPEEDS.iter().position(|s| *s == self.voice.speed).unwrap_or(0);
        self.voice.speed = SPEEDS[(n + 1) % SPEEDS.len()];
        shell.settings.set("voice speed", self.voice.speed);
        if let Some(p) = &mut self.voice.player {
            p.speed(self.voice.speed);
        }
    }

    /// In every frame.
    pub(super) fn voice_on(&mut self, ctx: &mut Context, shell: &mut Shell) {
        // Nobody listens once the settings are closed.
        if self.voice.trial.as_ref().is_some_and(|t| t.2 + 2 < ctx.frame) {
            self.voice.trial = None;
        }
        if self.voice.mirror.as_ref().is_some_and(|m| m.frame + 2 < ctx.frame) {
            self.trash.extend(self.voice.mirror.take().and_then(|m| m.image).map(|i| i.0));
        }
        for got in self.voice.jobs.done() {
            ctx.request_repaint();
            match got {
                Got::Sound(id, sound, wave) => {
                    if self.voice.id != id {
                        continue;
                    }
                    match sound {
                        Ok(s) => {
                            self.voice.waves.insert(id, wave);
                            self.voice.player = Some(Player::new(s, &self.voice.speaker, 0.0, self.voice.speed, shell.testing));
                        }
                        Err(e) => {
                            self.voice.stop();
                            shell.say(e);
                        }
                    }
                }
                Got::Made(k, Ok((path, size)), wave, long) => self.voice_out(ctx, k, path, size, wave, long),
                Got::Made(_, Err(e), ..) => shell.say(e),
                Got::Devices(all) => self.voice.devices = Some(all),
            }
        }
        let mut over = false;
        if let Some((at, long, true)) = &mut self.voice.clock {
            *at += ctx.dt * shell.pace * self.voice.speed;
            over = *at >= *long;
            ctx.request_repaint();
        }
        if let Some(p) = &self.voice.player {
            over = p.over();
            if let Some(e) = p.problem() {
                self.voice.stop();
                shell.say(e);
            } else if p.on() {
                ctx.request_repaint_after(Duration::from_millis(30));
            }
        }
        if over {
            // The next one that was spoken right after it follows by itself.
            let (k, id) = (self.voice.who, self.voice.id.clone());
            self.voice.stop();
            let all = self.chats.get(k).map(|c| (c, c.find(&id)));
            let next = all.and_then(|(c, i)| Some((c.messages.get(i?)?, c.messages.get(i? + 1)?))).filter(|(a, b)| b.kind == Kind::Voice && !b.own && a.own == b.own);
            if let Some(m) = next.map(|n| n.1.m.clone()) {
                self.voice_play(ctx, shell, k, &m);
            }
            ctx.request_repaint();
        }
        let gone = self.voice.rec.as_ref().is_some_and(|r| r.who >= self.chats.len());
        if gone {
            self.voice.rec = None;
        }
        if let Some(r) = &mut self.voice.rec {
            // Whoever closes the chat does not speak any more, and Windows shows
            // no microphone in use.
            if self.flow.wide[r.who] == 0.0 {
                r.taken.lock().unwrap().on = false;
                r.mic = None;
            }
            let mut t = r.taken.lock().unwrap();
            if let Some(since) = r.since.filter(|_| t.on) {
                let want = ((ctx.time - since) * ogg::MIC_RATE as f64) as usize;
                while t.count + PIECE <= want {
                    let f = t.bars.len() as f32;
                    t.bars.push(0.25 + 0.6 * ((f * 0.9).sin() * (f * 0.23).cos()).abs());
                    t.count += PIECE;
                }
            }
            if t.on {
                ctx.request_repaint_after(Duration::from_millis(30));
            }
            if let Some(e) = t.problem.take() {
                t.on = false;
                let nothing = t.count == 0;
                drop(t);
                shell.say(e);
                if nothing {
                    self.voice.rec = None;
                }
            }
        }
    }

    /// Starts to listen to you.
    pub(super) fn record(&mut self, ctx: &mut Context, k: usize) {
        self.voice.stop();
        self.film_quiet();
        let writer = match ogg::Writer::new() {
            Ok(w) => w,
            Err(_) => return,
        };
        let taken = Arc::new(Mutex::new(Taken { writer: Some(writer), on: true, ..Default::default() }));
        let mic = (!self.made_up).then(|| listen(&self.voice.mic, &taken));
        self.voice.rec = Some(Record { who: k, mic, taken, since: self.made_up.then_some(ctx.time) });
        self.teller.sounds.play(crate::app::sounds::Cue::RecordingStarted);
        ctx.request_repaint();
    }

    fn record_send(&mut self, ctx: &mut Context) {
        let Some(r) = self.voice.rec.take() else { return };
        self.teller.sounds.play(crate::app::sounds::Cue::RecordingStopped);
        let (k, made_up) = (r.who, self.made_up);
        let mut t = std::mem::take(&mut *r.taken.lock().unwrap());
        let long = t.long();
        if long < LEAST {
            return;
        }
        let most = t.bars.iter().copied().fold(0.2, f32::max);
        let small: Vec<u8> = t.bars.iter().map(|b| (b / most * 100.0) as u8).collect();
        let wave: Vec<u8> = piece::bars(&small, BARS).into_iter().map(|b| (b * 100.0) as u8).collect();
        if made_up {
            return self.voice_out(ctx, k, PathBuf::new(), 0, wave, long);
        }
        let Some(w) = t.writer.take() else { return };
        self.voice.jobs.run(move || {
            let file = super::parcel::outbox(&format!("Voice {}.ogg", talk::now()));
            let made = w.end().and_then(|d| std::fs::write(&file, &d).map(|_| (file, d.len() as u64)).map_err(|e| format!("It can't be saved: {e}")));
            Got::Made(k, made, wave, long)
        });
    }

    fn voice_out(&mut self, ctx: &mut Context, k: usize, path: PathBuf, size: u64, wave: Vec<u8>, long: f32) {
        let q = &mut self.quotes[k];
        let to = (q.on && !q.edit).then(|| q.m.clone());
        if to.is_some() {
            self.quote_off(k);
        }
        let media = (!self.made_up).then(|| Media { mime: "audio/ogg; codecs=opus".into(), size, file: Some(path.clone()), ..Default::default() });
        let m = Message {
            kind: Kind::Voice,
            detail: crate::link::length(long.round().max(1.0) as u32),
            quote: to.as_ref().map(super::people::quote),
            more: More::Voice { wave, song: false },
            media,
            ..self.mine(k)
        };
        self.ask(Ask::SendFile { message: m.clone(), path, album: None, answers: to.map(|t| (t.chat, t.id)), once: false });
        self.came(ctx, m);
        self.scroll[k].0 = 0.0;
        self.write = Some(k);
        self.answer_later(ctx, k);
        ctx.request_repaint();
    }

    /// An empty message of yours in this chat, just now.
    pub(super) fn mine(&self, k: usize) -> Message {
        Message {
            id: crate::link::new_id(),
            chat: self.chats[k].row.id.clone(),
            sender: self.me(),
            own: true,
            time: talk::now(),
            status: if self.made_up { Status::Sent } else { Status::Waiting },
            expires: self.expires(k),
            ..Default::default()
        }
    }

    /// Stands in the place of the writing field while you speak.
    pub(super) fn recorder(&mut self, ui: &mut Ui, shell: &mut Shell, r: Rect, k: usize, t: f32) -> bool {
        let Some(rec) = self.voice.rec.as_ref().filter(|v| v.who == k) else { return false };
        let id = Id::new(("recorder", k));
        let (on, long, bars) = {
            let t = rec.taken.lock().unwrap();
            (t.on, t.long(), t.bars.clone())
        };
        let (clear, white, y) = (Color::TRANSPARENT, Color::WHITE, r.max.y - 23.0);
        let come = smoothstep(0.1, 0.9, t);
        let all = std::mem::replace(&mut ui.opacity, 0.0);
        ui.opacity = all * come;
        let away = tap(ui, id.with("away"), vec2(r.min.x + 23.0, y), 36.0, Icon::Trash, "Discard", clear, white) || ui.ctx.input.take_key(Key::Escape);
        let send = tap(ui, id.with("send"), vec2(r.max.x - 23.0, y), 36.0, Icon::Send, "Send", MILK, INK) || ui.ctx.input.take_key(Key::Enter);
        let (icon, what) = if on { (Icon::Pause, "Pause") } else { (Icon::Mic, "Resume") };
        let hold = tap(ui, id.with("hold"), vec2(r.max.x - 63.0, y), 36.0, icon, what, clear, white);
        // A dot that breathes while it listens.
        let beat = if on { 0.65 + 0.35 * (ui.ctx.time * 4.0).cos() as f32 } else { 0.3 };
        // It is the button that was pressed: it shrinks to a dot, wanders to the
        // left, and leaves the line of the voice behind it.
        ui.opacity = all;
        let x = lerp(r.max.x - 63.0, r.min.x + 54.0, t);
        ui.painter().fill(Rect::from_center_size(vec2(x, y), Vec2::splat(lerp(30.0, 9.0, smoothstep(0.0, 0.7, t)))), Corner::Capsule, Color::hex(0xff8f80).alpha(beat));
        let l = ui.layout_text(&crate::link::length(long as u32), &TextStyle::new(14.0));
        ui.painter().text(vec2(x + 12.0, y - l.size.y * 0.5), &l, white.fade(smoothstep(0.5, 1.0, t)));
        // The newest is at the right, older ones wander off.
        let line = Rect { min: vec2(x + 60.0, r.min.y), max: vec2((r.max.x - 88.0).max(x + 60.0), r.max.y) };
        let step = 4.6;
        let count = (line.width() / step).max(0.0) as usize;
        let part = (long * 12.0).fract() * step * on as u8 as f32;
        let old = ui.clip;
        ui.clip = old.intersect(line);
        for (n, b) in bars.iter().rev().take(count + 1).enumerate() {
            let x = line.max.x - 2.0 - part - n as f32 * step;
            let far = ((x - line.min.x) / 40.0).clamp(0.0, 1.0);
            ui.painter().fill(Rect::from_center_size(vec2(x, y), vec2(2.8, 3.0 + 23.0 * b)), 1.4, Color::white(far * if on { 0.9 } else { 0.5 }));
        }
        ui.clip = old;
        if hold && let Some(rec) = &mut self.voice.rec {
            if !on && rec.mic.is_none() && !self.made_up {
                rec.mic = Some(listen(&self.voice.mic, &rec.taken));
            }
            let mut t = rec.taken.lock().unwrap();
            t.on = !t.on;
            use super::sounds::Cue;
            self.teller.sounds.play(if t.on { Cue::RecordingStarted } else { Cue::RecordingStopped });
            if let Some(s) = &mut rec.since {
                *s = ui.ctx.time - t.count as f64 / ogg::MIC_RATE as f64;
            }
        }
        if away {
            self.record_away(shell, long);
        } else if send {
            if long < LEAST {
                shell.say("Too short. Speak first, then send.");
                self.voice.rec = None;
            } else {
                self.record_send(ui.ctx);
            }
        }
        if away || send || hold {
            ui.ctx.request_repaint();
        }
        true
    }

    fn record_away(&mut self, shell: &mut Shell, long: f32) {
        let Some(r) = self.voice.rec.take() else { return };
        self.teller.sounds.play(crate::app::sounds::Cue::RecordingStopped);
        r.taken.lock().unwrap().on = false;
        self.write = Some(r.who);
        if long > 2.0 {
            self.delete_now();
            // Nobody listens any more. Going on starts it again.
            self.voice.thrown = Some(Record { mic: None, ..r });
            shell.say_undo("Recording discarded");
        }
    }

    /// Which microphones, speakers and cameras there are, asked for once.
    pub(super) fn devices_come(&mut self) {
        if self.voice.devices.is_some() {
            return;
        }
        self.voice.devices = Some(Default::default());
        if self.made_up {
            let made = |names: [&str; 2]| names.map(|n| Device { id: n.into(), name: n.into() }).to_vec();
            self.voice.devices = Some([made(["Desk microphone", "Headset"]), made(["Speakers", "Headphones"]), made(["Camera of the screen", "Desk camera"])]);
        } else {
            self.voice.jobs.run(|| Got::Devices([glass_kit::sound::mics(), glass_kit::sound::speakers(), glass_kit::live::cameras()]));
        }
    }

    /// Another microphone, speaker or camera. Empty for the one of Windows.
    pub(super) fn device_set(&mut self, shell: &mut Shell, n: usize, id: String) {
        let key = ["microphone", "speaker", "camera"][n];
        if id.is_empty() {
            shell.settings.remove(key);
        } else {
            shell.settings.set(key, &id);
        }
        // The one that was tried is not the one that is meant now.
        match n {
            0 => (self.voice.mic, self.voice.trial) = (id, None),
            1 => (self.voice.speaker, self.voice.drops) = (id, None),
            _ => {
                self.voice.camera = id;
                self.mirror_off();
            }
        }
    }

    /// The microphone is tried out, or not any more.
    pub(super) fn try_mic(&mut self, ctx: &Context) {
        let v = &mut self.voice;
        v.trial = if v.trial.is_some() {
            None
        } else {
            let taken = Arc::new(Mutex::new(Taken { on: true, ..Default::default() }));
            let mic = (!self.made_up).then(|| listen(&v.mic, &taken));
            Some((mic, taken, ctx.frame))
        };
    }

    pub(super) fn try_speaker(&mut self, shell: &Shell) {
        let v = &mut self.voice;
        v.drops = Some(Player::new(Arc::new(super::gear::bell(false)), &v.speaker, 0.0, 1.0, shell.testing));
    }

    pub(super) fn try_camera(&mut self, ctx: &Context) {
        if self.voice.mirror.is_some() {
            return self.mirror_off();
        }
        let v = &mut self.voice;
        let seen: Arc<Mutex<Seen>> = Default::default();
        let (sees, fails) = (seen.clone(), seen.clone());
        let camera = (!self.made_up).then(|| Camera::start(&v.camera, 640, move |p| sees.lock().unwrap().0 = Some(live::fill(&p, 640, 360, true)), move |e| fails.lock().unwrap().1 = Some(e)));
        v.mirror = Some(Mirror { _camera: camera, seen, image: None, frame: ctx.frame });
    }

    fn mirror_off(&mut self) {
        self.trash.extend(self.voice.mirror.take().and_then(|m| m.image).map(|i| i.0));
    }

    /// What is tried out just now. Has to be asked in every frame, otherwise
    /// microphone and camera go off.
    pub(super) fn voice_tried(&mut self, ctx: &mut Context) -> Tried {
        let mut t = Tried::default();
        let v = &mut self.voice;
        if let Some((_, taken, frame)) = &mut v.trial {
            *frame = ctx.frame;
            let mut heard = taken.lock().unwrap();
            t.loud = Some(heard.bars.last().copied().unwrap_or(if self.made_up { 0.6 } else { 0.0 }));
            // Only the newest piece counts here, nothing is kept.
            let len = heard.bars.len();
            if len > 1 {
                heard.bars.drain(..len - 1);
            }
            t.problem = heard.problem.clone();
        }
        t.problem = t.problem.or_else(|| v.drops.as_ref().and_then(|d| d.problem()));
        if let Some(m) = &mut v.mirror {
            m.frame = ctx.frame;
            t.camera = true;
            let (next, problem) = {
                let mut s = m.seen.lock().unwrap();
                (s.0.take(), s.1.clone())
            };
            let next = if self.made_up && m.image.is_none() { Some(live::fill(&super::round::made_face(0.0, 360), 640, 360, false)) } else { next };
            if let Some(p) = next {
                super::clips::put(ctx, &mut m.image, p);
            }
            t.image = m.image.map(|(i, (w, h))| (i, w as f32 / h.max(1) as f32));
            t.problem = problem.or(t.problem);
        }
        if (t.loud.is_some() || t.camera) && !self.made_up {
            ctx.request_repaint();
        }
        t
    }
}

/// What is tried out in the settings.
#[derive(Default)]
pub struct Tried {
    /// How loud it is, while the microphone listens.
    pub loud: Option<f32>,
    pub camera: bool,
    /// What the camera sees, and its shape.
    pub image: Option<(ImageId, f32)>,
    pub problem: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_heard_is_kept_and_a_pause_is_not() {
        let mut t = Taken { writer: Some(ogg::Writer::new().unwrap()), on: true, ..Default::default() };
        let loud: Vec<i16> = (0..ogg::MIC_RATE).map(|i| ((i as f32 * 0.06).sin() * 9000.0) as i16).collect();
        t.hear(&loud);
        t.on = false;
        t.hear(&loud);
        t.on = true;
        t.hear(&vec![0; ogg::MIC_RATE as usize]);
        assert_eq!(t.long(), 2.0);
        assert_eq!(t.bars.len(), 24);
        assert!(t.bars[3] > 0.8 && t.bars[20] < 0.05, "{:?}", t.bars);
        let back = ogg::read(&t.writer.take().unwrap().end().unwrap()).unwrap();
        assert!((back.len() as f32 / ogg::RATE as f32 - 2.0).abs() < 0.01);
    }
}
