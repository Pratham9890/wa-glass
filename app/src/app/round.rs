//! A round video of yourself, a minute at most: look, record, look at it
//! again, send.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use glass_kit::film::{Film, Picture, Writer};
use glass_kit::image::{self, RgbaImage};
use glass_kit::live::{self, Camera};
use glass_kit::prelude::*;
use glass_kit::sound::Mic;

use super::panel::Panel;
use super::people::{INK, MILK};
use super::{Pools, clips, people, talk, tap};
use crate::model::{Ask, Kind, Media, Message, More};

const SIDE: u32 = 480;
const LONGEST: f32 = 60.0;
/// Shorter ones were a mistake.
const LEAST: f32 = 0.8;
const RATE: u32 = 48_000;
const RED: Color = Color::hex(0xff5b4d);

enum Piece {
    Picture(Picture, f64),
    Sound(Vec<i16>),
}

#[derive(Default)]
struct Taken {
    /// What the camera saw last, like in a mirror.
    newest: Option<Picture>,
    out: Option<(Sender<Piece>, Instant)>,
    /// The microphone was heard since the start.
    heard: bool,
    problem: Option<String>,
}

pub struct Made {
    file: PathBuf,
    size: u64,
    long: f32,
    small: Vec<u8>,
}

enum State {
    /// Nothing is kept yet.
    Look,
    Takes(f64),
    /// The last pieces are written.
    Waits,
    Shown(Made),
}

pub struct Round {
    pub panel: Panel,
    who: usize,
    taken: Arc<Mutex<Taken>>,
    camera: Option<Camera>,
    mic: Option<Mic>,
    image: Option<(ImageId, (u32, u32))>,
    state: State,
    film: Option<Film>,
    /// Which attempt this is: what comes from an older one is thrown away.
    turn: u32,
    says: String,
    jobs: Jobs<(u32, Result<Made, String>)>,
}

impl Round {
    pub fn new(ctx: &Context) -> Self {
        Self { panel: Panel::default(), who: 0, taken: Default::default(), camera: None, mic: None, image: None, state: State::Look, film: None, turn: 0, says: String::new(), jobs: Jobs::new(ctx) }
    }
    /// Camera and microphone go off.
    pub(super) fn off(&mut self) {
        self.camera = None;
        self.mic = None;
        self.film = None;
        self.turn += 1;
        *self.taken.lock().unwrap() = Taken::default();
        self.state = State::Look;
    }
}

/// Somebody who is not there, for made-up people.
/// What the camera in the film sees: a picture from `FILM_VIEW`, held by hand.
fn held_view(t: f32) -> Option<Picture> {
    static VIEW: std::sync::OnceLock<Option<image::RgbaImage>> = std::sync::OnceLock::new();
    if !glass_kit::reel::on() {
        return None;
    }
    let view = VIEW.get_or_init(|| Some(image::open(std::env::var_os("FILM_VIEW")?).ok()?.to_rgba8())).as_ref()?;
    let (w, h) = (960u32, 720u32);
    let room = vec2(view.width() as f32 - w as f32 - 2.0, view.height() as f32 - h as f32 - 2.0).max(Vec2::ZERO);
    let at = vec2(0.5 + 0.28 * (t * 0.31).sin() + 0.03 * (t * 1.7).sin(), 0.5 + 0.2 * (t * 0.43).cos() + 0.04 * (t * 1.3).sin());
    let (x, y) = ((room.x * at.x).max(0.0), (room.y * at.y).max(0.0));
    let (fx, fy) = (x.fract(), y.fract());
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for j in 0..h {
        for i in 0..w {
            let p = |a: u32, b: u32| view.get_pixel((x as u32 + i + a).min(view.width() - 1), (y as u32 + j + b).min(view.height() - 1)).0;
            let (a, b, c, d) = (p(0, 0), p(1, 0), p(0, 1), p(1, 1));
            for n in 0..4 {
                let up = a[n] as f32 * (1.0 - fx) + b[n] as f32 * fx;
                let low = c[n] as f32 * (1.0 - fx) + d[n] as f32 * fx;
                rgba.push((up * (1.0 - fy) + low * fy) as u8);
            }
        }
    }
    Some(Picture { width: w, height: h, rgba })
}

pub fn made_face(t: f32, side: u32) -> Picture {
    if let Some(p) = held_view(t) {
        return p;
    }
    let s = side as f32;
    let c = vec2(s * (0.5 + 0.04 * (t * 1.3).sin()), s * 0.42);
    let rgba = (0..side * side)
        .flat_map(|i| {
            let p = vec2((i % side) as f32, (i / side) as f32);
            let head = (p - c).length() < s * 0.17;
            let body = vec2((p.x - c.x) / 1.25, p.y - s * 1.02).length() < s * 0.34;
            let y = p.y / s;
            if head {
                [255, 214, 180, 255]
            } else if body {
                [70, 92, 160, 255]
            } else {
                [(90.0 + 70.0 * y) as u8, (150.0 + 40.0 * y) as u8, (160.0 - 30.0 * y) as u8, 255]
            }
        })
        .collect();
    Picture { width: side, height: side, rgba }
}

/// Writes what comes until nobody sends any more.
fn write(from: std::sync::mpsc::Receiver<Piece>) -> Result<Made, String> {
    let file = super::parcel::outbox(&format!("Round {}.mp4", talk::now()));
    let mut w = Writer::new(&file, SIDE, SIDE, 1_400_000, Some(RATE))?;
    let (mut small, mut last, mut heard) = (Vec::new(), 0.0f64, 0.0f64);
    let silence = |w: &mut Writer, long: f64| w.sound(&vec![0; (long.max(0.0) * RATE as f64) as usize]);
    for p in from {
        match p {
            Piece::Picture(p, at) => {
                if small.is_empty() {
                    let mut out = std::io::Cursor::new(Vec::new());
                    if let Some(i) = RgbaImage::from_raw(p.width, p.height, p.rgba.clone()) {
                        let _ = image::DynamicImage::ImageRgba8(i).thumbnail(100, 100).to_rgb8().write_to(&mut out, image::ImageFormat::Jpeg);
                    }
                    small = out.into_inner();
                }
                w.picture(&p.rgba, if last == 0.0 { 0.0 } else { at }, 1.0 / 30.0)?;
                last = at.max(0.001);
            }
            Piece::Sound(s) => {
                // It may start later than the picture.
                let long = s.len() as f64 / RATE as f64;
                if heard == 0.0 && last - long > 0.02 {
                    silence(&mut w, last - long)?;
                    heard += last - long;
                }
                w.sound(&s)?;
                heard += long;
            }
        }
    }
    if last == 0.0 {
        return Err("The camera isn't working".into());
    }
    if heard < last {
        silence(&mut w, last - heard)?;
    }
    w.end()?;
    let size = std::fs::metadata(&file).map_or(0, |m| m.len());
    Ok(Made { file, size, long: last as f32, small })
}

impl Pools {
    pub(super) fn round_open(&mut self, ctx: &mut Context, k: usize, home: Rect) {
        self.voice.stop();
        self.film_quiet();
        self.round.off();
        self.round.who = k;
        self.round.says.clear();
        self.round.panel.open(home);
        self.camera_on();
        ctx.request_repaint();
    }

    fn camera_on(&mut self) {
        if self.made_up {
            return;
        }
        let (sees, fails) = (self.round.taken.clone(), self.round.taken.clone());
        self.round.camera = Some(Camera::start(
            &self.voice.camera,
            960,
            move |p| {
                let real = live::fill(&p, SIDE, SIDE, false);
                let mirror = live::fill(&real, SIDE, SIDE, true);
                let mut t = sees.lock().unwrap();
                t.newest = Some(mirror);
                if let Some((out, since)) = t.out.as_ref() {
                    let _ = out.send(Piece::Picture(real, since.elapsed().as_secs_f64()));
                }
            },
            move |e| fails.lock().unwrap().problem = Some(e),
        ));
    }

    fn round_take(&mut self, ctx: &Context) {
        let r = &mut self.round;
        r.turn += 1;
        r.state = State::Takes(ctx.time);
        self.teller.sounds.play(super::sounds::Cue::RecordingStarted);
        if self.made_up {
            return;
        }
        let (out, from) = channel();
        {
            let mut t = r.taken.lock().unwrap();
            (t.out, t.heard) = (Some((out, Instant::now())), false);
        }
        let turn = r.turn;
        r.jobs.run(move || (turn, write(from)));
        let (hears, fails) = (r.taken.clone(), r.taken.clone());
        r.mic = Some(Mic::start(
            &self.voice.mic,
            false,
            RATE,
            move |s| {
                let mut t = hears.lock().unwrap();
                t.heard = true;
                if let Some((out, _)) = &t.out {
                    let _ = out.send(Piece::Sound(s.to_vec()));
                }
            },
            // It is still a video, without sound.
            move |e| fails.lock().unwrap().problem = Some(e),
        ));
    }

    fn round_stop(&mut self, ctx: &mut Context, long: f32) {
        let r = &mut self.round;
        r.mic = None;
        r.taken.lock().unwrap().out = None;
        self.teller.sounds.play(super::sounds::Cue::RecordingStopped);
        r.state = if self.made_up { State::Shown(Made { file: PathBuf::new(), size: 0, long, small: Vec::new() }) } else { State::Waits };
        if long < LEAST {
            r.turn += 1;
            r.state = State::Look;
            r.says = "Too short".into();
        } else if !self.made_up {
            r.camera = None;
        }
        ctx.request_repaint();
    }

    pub(super) fn round_page(&mut self, ctx: &mut Context, shell: &mut Shell) {
        for (turn, made) in self.round.jobs.done() {
            let r = &mut self.round;
            if turn != r.turn || !r.panel.on {
                if let Ok(m) = made {
                    let _ = std::fs::remove_file(m.file);
                }
                continue;
            }
            match made {
                Ok(m) => {
                    r.film = Some(Film::open(&m.file, SIDE, &self.voice.speaker, true, true));
                    r.state = State::Shown(m);
                }
                Err(e) => {
                    r.says = e;
                    r.state = State::Look;
                    self.camera_on();
                }
            }
            ctx.request_repaint();
        }
        if !self.round.panel.there() {
            return;
        }
        if self.round.who >= self.chats.len() {
            self.round.panel.close();
            self.round.off();
        }
        // The newest picture, from the camera or from what was recorded.
        let next = if self.made_up {
            Some(made_face(ctx.time as f32, 240))
        } else if let Some(f) = &mut self.round.film {
            f.picture()
        } else {
            self.round.taken.lock().unwrap().newest.take()
        };
        if let Some(p) = next.filter(|_| self.round.panel.on) {
            clips::put(ctx, &mut self.round.image, p);
        }
        if self.round.panel.on {
            ctx.request_repaint();
        }
        if let Some(e) = self.round.taken.lock().unwrap().problem.take() {
            self.round.says = e;
        }
        let long = if let State::Takes(since) = self.round.state { (ctx.time - since) as f32 } else { 0.0 };

        let b = shell.room(ctx);
        let size = vec2(340.0, 464.0f32.min(b.height() - 30.0));
        let x = if self.round.who < self.chats.len() { self.flow.blobs[self.round.who].card().center().x } else { b.center().x };
        let half = size * 0.5 + Vec2::splat(12.0);
        let target = Rect::from_center_size(vec2(x.clamp(b.min.x + half.x, b.max.x - half.x), b.center().y), size);
        let mut act = "";
        let r = &mut self.round;
        let was = r.panel.on;
        let (image, says) = (r.image, r.says.clone());
        let state = &r.state;
        r.panel.show(ctx, shell, "round", target, true, |ui, _| {
            let area = ui.max_rect;
            let title = ui.layout_text("Video message", &TextStyle::new(17.0).weight(Weight::Semibold));
            ui.painter().text(vec2(area.min.x + 4.0, area.min.y + 4.0), &title, Color::WHITE);
            if tap(ui, Id::new("round close"), vec2(area.max.x - 14.0, area.min.y + 14.0), 36.0, Icon::Close, "Cancel", Color::TRANSPARENT, Color::WHITE) {
                act = "close";
            }
            let foot = area.max.y - 30.0;
            let room = foot - 62.0 - (area.min.y + 40.0);
            let c = vec2(area.center().x, area.min.y + 40.0 + room * 0.5);
            let d = (room - 14.0).min(area.width() - 14.0);
            let face = Rect::from_center_size(c, Vec2::splat(d));
            ui.painter().fill(face, Corner::Capsule, Color::white(0.08));
            match image {
                Some((i, _)) => ui.painter().image(face, Corner::Capsule, i, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE),
                None => {
                    let l = ui.layout_text(if says.is_empty() { "The camera is starting" } else { &says }, &TextStyle::new(14.0).wrap(d - 60.0).align(TextAlign::Center));
                    ui.painter().text_centered(face, &l, Color::white(0.8), 1.0);
                }
            }
            let line = |at: f32| format!("{} of 1:00", crate::link::length(at as u32));
            let word = match state {
                State::Look if image.is_some() && !says.is_empty() => says.clone(),
                State::Look if image.is_some() => "Up to 1 minute".into(),
                State::Look => String::new(),
                State::Takes(_) => line(long),
                State::Waits => "One moment".into(),
                State::Shown(m) => crate::link::length(m.long.round() as u32),
            };
            let l = ui.layout_text(&word, &TextStyle::new(13.0).wrap(area.width()).align(TextAlign::Center));
            ui.painter().text(vec2(area.center().x - l.size.x * 0.5, foot - 54.0), &l, Color::white(0.8));
            match state {
                State::Look | State::Takes(_) => {
                    let takes = matches!(state, State::Takes(_));
                    let id = Id::new("round take");
                    let r = Rect::from_center_size(vec2(area.center().x, foot), Vec2::splat(56.0));
                    let p = ui.interact(id, r, Sense::Click);
                    ui.ctx.focusable(id);
                    if let Some(n) = ui.access(id, Role::Button, r) {
                        n.label(if takes { "Stop" } else { "Record" });
                    }
                    if p.hovered {
                        ui.ctx.cursor = Cursor::Pointer;
                    }
                    // The dot becomes a square while it records.
                    let t = ui.ctx.animate_bool(id.with("takes"), takes, Tuning::SMOOTH);
                    let down = ui.ctx.animate_bool(id.with("down"), p.held, Tuning::PRESS);
                    let ready = image.is_some();
                    let mut a = ui.painter();
                    a.stroke(r.shrink(1.0 + down), Corner::Capsule, 3.0, Color::white(if ready { 0.9 } else { 0.35 }));
                    let s = lerp(43.0, 22.0, t) - 3.0 * down;
                    a.fill(Rect::from_center_size(r.center(), Vec2::splat(s)), lerp(s * 0.5, 6.0, t), RED.alpha(if ready { 1.0 } else { 0.35 }));
                    if takes {
                        let part = (long / LONGEST).clamp(0.0, 1.0);
                        a.arc(c, d * 0.5 + 5.0, 4.0, -FRAC_PI_2, TAU * part, RED, RED);
                    }
                    if p.clicked && ready {
                        act = if takes { "stop" } else { "take" };
                    }
                }
                State::Waits => {}
                State::Shown(_) => {
                    if tap(ui, Id::new("round again"), vec2(area.center().x - 36.0, foot), 46.0, Icon::Refresh, "Record it again", Color::white(0.12), Color::WHITE) {
                        act = "again";
                    }
                    if tap(ui, Id::new("round send"), vec2(area.center().x + 36.0, foot), 46.0, Icon::Send, "Send it", MILK, INK) || (ui.ctx.focused().is_none() && ui.ctx.input.take_key(Key::Enter)) {
                        act = "send";
                    }
                }
            }
        });
        if long >= LONGEST {
            act = "stop";
        }
        match act {
            "take" => {
                self.round.says.clear();
                self.round_take(ctx);
            }
            "stop" => self.round_stop(ctx, long),
            "again" => {
                if let State::Shown(m) = &self.round.state {
                    let _ = std::fs::remove_file(&m.file);
                }
                self.round.off();
                self.camera_on();
            }
            "send" => self.round_send(ctx),
            "close" => self.round.panel.close(),
            _ => {}
        }
        if was && !self.round.panel.on {
            if let State::Shown(m) = &self.round.state {
                let _ = std::fs::remove_file(&m.file);
            }
            self.round.off();
            self.trash.extend(self.round.image.take().map(|i| i.0));
        }
    }

    fn round_send(&mut self, ctx: &mut Context) {
        let k = self.round.who;
        let State::Shown(made) = std::mem::replace(&mut self.round.state, State::Look) else { return };
        let q = &mut self.quotes[k];
        let to = (q.on && !q.edit).then(|| q.m.clone());
        if to.is_some() {
            self.quote_off(k);
        }
        let m = Message {
            kind: Kind::Video,
            detail: crate::link::length(made.long.round().max(1.0) as u32),
            quote: to.as_ref().map(people::quote),
            more: More::Video { round: true, gif: false },
            media: Some(Media { mime: "video/mp4".into(), size: made.size, width: SIDE, height: SIDE, preview: made.small, file: (!self.made_up).then(|| made.file.clone()) }),
            ..self.mine(k)
        };
        if let Some((i, _)) = self.round.image.take() {
            self.pictures.insert(m.id.clone(), i);
            self.media.aspect.insert(m.id.clone(), 1.0);
            self.media.have(&m.id);
        }
        if !self.made_up {
            self.media.part.insert(m.id.clone(), 0.0);
        }
        self.ask(Ask::SendFile { message: m.clone(), path: made.file, album: None, answers: to.map(|t| (t.chat, t.id)), once: false });
        self.came(ctx, m);
        self.round.panel.close();
        self.scroll[k].0 = 0.0;
        self.write = Some(k);
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_and_late_sound_become_a_film() {
        let (out, from) = channel();
        for n in 0..45 {
            out.send(Piece::Picture(made_face(n as f32 / 30.0, SIDE), n as f64 / 30.0)).unwrap();
            // The microphone wakes up after a third of a second.
            if n >= 10 {
                out.send(Piece::Sound(vec![900; RATE as usize / 30])).unwrap();
            }
        }
        drop(out);
        let m = write(from).unwrap();
        assert!((1.4..1.5).contains(&m.long) && m.size > 5_000 && m.small.starts_with(&[0xff, 0xd8]));
        let s = glass_kit::film::still(&m.file, 999).unwrap();
        assert_eq!((s.width, s.height), (SIDE, SIDE));
        assert!((1.3..1.8).contains(&s.seconds), "{}", s.seconds);
        std::fs::remove_file(m.file).unwrap();
        // Nothing at all is no film.
        let (out, from) = channel();
        drop(out);
        assert!(write(from).is_err());
    }
}
