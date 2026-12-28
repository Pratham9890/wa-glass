//! Everything that moves in a chat: videos, GIFs, round video messages and
//! stickers. Short ones run where they are, videos in the lifted picture.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use glass_kit::film::{Film, Picture};
use glass_kit::image::{self, AnimationDecoder};
use glass_kit::prelude::*;

use super::{Pools, tap};
use crate::model::{Kind, Message, More};

/// So many run in the chats at once.
const MOST: usize = 8;
/// A sticker moves so often, then it rests until the mouse is over it.
const TIMES: f64 = 3.0;
/// No side of a sticker is longer on the screen.
pub const STICKER: f32 = 150.0;
pub const ROUND: f32 = 200.0;
/// A film in the window is read at this size at most.
const LARGE: u32 = 1600;

/// The pictures of a sticker, and when each of them ends.
type Frames = Vec<(f64, Vec<u8>)>;

pub enum Got {
    Frames(String, (u32, u32), Frames),
}

struct Clip {
    film: Option<Film>,
    frames: Frames,
    size: (u32, u32),
    image: Option<ImageId>,
    shown: usize,
    since: f64,
    /// It was in view then.
    seen: f64,
}

/// The film in the picture that is lifted.
struct Large {
    id: String,
    film: Film,
    image: Option<(ImageId, (u32, u32))>,
    /// It ran before its line was dragged.
    ran: bool,
}

pub struct Clips {
    jobs: Jobs<Got>,
    small: HashMap<String, Clip>,
    large: Option<Large>,
    /// To be lifted once it is here.
    pub next: Option<(usize, String)>,
}

/// It runs where it is.
pub fn runs(m: &Message) -> bool {
    matches!(m.more, More::Video { round: true, .. } | More::Video { gif: true, .. } | More::Sticker { moves: true, lottie: false })
}

/// Fetched without asking. `auto`: whether that is so for photos, videos and
/// files. Small things that are nothing without it always are.
pub fn at_once(m: &Message, auto: [bool; 3]) -> bool {
    match m.kind {
        Kind::Photo => auto[0],
        Kind::Video if !runs(m) => auto[1],
        Kind::File => auto[2],
        Kind::Voice => matches!(m.more, More::Voice { song: false, .. }) || auto[2],
        _ => m.kind == Kind::Sticker || runs(m),
    }
}

pub fn round(m: &Message) -> bool {
    matches!(m.more, More::Video { round: true, .. })
}

impl Clips {
    pub fn new(ctx: &Context) -> Self {
        Self { jobs: Jobs::new(ctx), small: HashMap::new(), large: None, next: None }
    }
    /// What is to be seen of it just now.
    pub fn image(&self, id: &str) -> Option<ImageId> {
        self.small.get(id).and_then(|c| c.image)
    }
    pub fn clear(&mut self) -> Vec<ImageId> {
        self.next = None;
        let large = self.large.take().and_then(|l| l.image).map(|i| i.0);
        self.small.drain().filter_map(|(_, c)| c.image).chain(large).collect()
    }
}

/// All pictures of a sticker that moves, small enough to keep them.
fn frames(file: &PathBuf) -> Option<((u32, u32), Frames)> {
    let data = std::fs::read(file).ok()?;
    let all = image::codecs::webp::WebPDecoder::new(std::io::Cursor::new(&data)).ok()?.into_frames();
    let (mut out, mut end, mut size) = (Vec::new(), 0.0, (0, 0));
    for f in all.take(150) {
        let f = f.ok()?;
        let (n, of) = f.delay().numer_denom_ms();
        end += (n as f64 / of.max(1) as f64 / 1000.0).max(0.02);
        let p = f.into_buffer();
        let most = p.width().max(p.height()).max(1);
        let to = |v: u32| (v * 256 / most.max(256)).max(1);
        let p = if most > 256 { image::imageops::thumbnail(&p, to(p.width()), to(p.height())) } else { p };
        size = p.dimensions();
        out.push((end, p.into_raw()));
    }
    (out.len() > 1).then_some((size, out))
}

/// The next picture of a film goes into its image.
pub fn put(ctx: &mut Context, image: &mut Option<(ImageId, (u32, u32))>, p: Picture) {
    let size = (p.width, p.height);
    match image {
        Some((i, s)) if *s == size => ctx.update_image(*i, 0, 0, size.0, size.1, p.rgba),
        _ => {
            if let Some((old, _)) = image.take() {
                ctx.remove_image(old);
            }
            *image = Some((ctx.add_live_image(size.0, size.1, p.rgba), size));
        }
    }
}

impl Pools {
    /// Something that moves is in view.
    pub(super) fn clip_look(&mut self, ctx: &Context, m: &Message, over: bool) {
        if !runs(m) || ctx.theme.reduce_motion {
            return;
        }
        if let Some(c) = self.clips.small.get_mut(&m.id) {
            c.seen = ctx.time;
            if over && !c.frames.is_empty() && ctx.time - c.since > c.frames.last().map_or(0.0, |f| f.0) * TIMES {
                c.since = ctx.time;
            }
            return;
        }
        let Some(file) = m.media.as_ref().and_then(|p| p.file.clone()) else { return };
        if self.clips.small.len() >= MOST {
            return;
        }
        let mut c = Clip { film: None, frames: Vec::new(), size: (0, 0), image: None, shown: usize::MAX, since: ctx.time, seen: ctx.time };
        if m.kind == Kind::Sticker {
            let id = m.id.clone();
            self.clips.jobs.run(move || match frames(&file) {
                Some((size, f)) => Got::Frames(id, size, f),
                None => Got::Frames(id, (0, 0), Vec::new()),
            });
        } else {
            c.film = Some(Film::open(&file, 480, "", false, true));
        }
        self.clips.small.insert(m.id.clone(), c);
    }

    /// Nothing else is heard now.
    pub(super) fn film_quiet(&mut self) {
        if let Some(l) = &mut self.clips.large {
            l.film.pause();
        }
    }

    /// In every frame: the next pictures.
    pub(super) fn clips_on(&mut self, ctx: &mut Context, shell: &mut Shell) {
        for got in self.clips.jobs.done() {
            let Got::Frames(id, size, frames) = got;
            if let Some(c) = self.clips.small.get_mut(&id) {
                (c.size, c.frames, c.since) = (size, frames, ctx.time);
            }
            ctx.request_repaint();
        }
        let mut gone = Vec::new();
        let mut soon: Option<f64> = None;
        for (id, c) in &mut self.clips.small {
            // It is out of view.
            if ctx.time - c.seen > 0.6 {
                gone.push(id.clone());
                continue;
            }
            if let Some(f) = &mut c.film {
                if let Some(p) = f.picture() {
                    let mut i = c.image.map(|i| (i, c.size));
                    put(ctx, &mut i, p);
                    (c.image, c.size) = i.map_or((None, (0, 0)), |i| (Some(i.0), i.1));
                }
                soon = Some(0.03);
            } else if let Some(long) = c.frames.last().map(|f| f.0) {
                let t = ctx.time - c.since;
                let rests = t > long * TIMES;
                let n = if rests { 0 } else { c.frames.iter().position(|f| f.0 > t % long).unwrap_or(0) };
                if n != c.shown {
                    c.shown = n;
                    let data = c.frames[n].1.clone();
                    match c.image {
                        Some(i) => ctx.update_image(i, 0, 0, c.size.0, c.size.1, data),
                        None => c.image = Some(ctx.add_live_image(c.size.0, c.size.1, data)),
                    }
                }
                if !rests {
                    soon = Some(soon.unwrap_or(1.0).min((c.frames[n].0 - t % long).max(0.01)));
                }
            }
        }
        for id in gone {
            if let Some(i) = self.clips.small.remove(&id).and_then(|c| c.image) {
                ctx.remove_image(i);
            }
        }
        if let Some((k, id)) = self.clips.next.take()
            && let Some(i) = self.chats.get(k).and_then(|c| c.find(&id))
            && self.flow.wide[k] > 0.0
        {
            self.lift(ctx, shell, (k, i));
        }
        self.film_large(ctx, shell);
        if self.clips.large.as_ref().is_some_and(|l| l.film.on()) {
            soon = Some(0.012);
        }
        if let Some(s) = soon {
            ctx.request_repaint_after(Duration::from_secs_f64(s));
        }
    }

    /// The film in the lifted picture starts, stops and goes.
    fn film_large(&mut self, ctx: &mut Context, shell: &mut Shell) {
        let lifted = self.away.and_then(|(k, i)| self.chats.get(k)?.messages.get(i)).filter(|m| m.kind == Kind::Video);
        let want = lifted.and_then(|m| Some((m.id.clone(), m.media.as_ref()?.file.clone()?, matches!(m.more, More::Video { gif: true, .. }))));
        if self.clips.large.as_ref().is_some_and(|l| want.as_ref().is_none_or(|w| w.0 != l.id)) {
            if let Some((i, _)) = self.clips.large.take().and_then(|l| l.image) {
                ctx.remove_image(i);
            }
        }
        let on = self.photo.is_some();
        if let Some((id, file, gif)) = want
            && self.clips.large.is_none()
            && on
        {
            self.voice.stop();
            let film = Film::open(&file, LARGE, &self.voice.speaker, !gif && !shell.testing, gif);
            self.clips.large = Some(Large { id, film, image: None, ran: true });
        }
        let Some(l) = &mut self.clips.large else { return };
        if !on && l.film.on() {
            l.film.pause();
        }
        if let Some(p) = l.film.picture() {
            put(ctx, &mut l.image, p);
            ctx.request_repaint();
        }
        if let Some(e) = l.film.problem() {
            shell.say(e);
        }
    }

    /// The picture of the film that is lifted, and its shape.
    pub(super) fn film_image(&self, id: &str) -> Option<(ImageId, f32)> {
        let l = self.clips.large.as_ref().filter(|l| l.id == id)?;
        l.image.map(|(i, s)| (i, s.0 as f32 / s.1.max(1) as f32))
    }

    /// Whether this one runs where it is.
    pub fn moves(&self, id: &str) -> bool {
        self.clips.image(id).is_some()
    }

    /// Whether a film is there to be steered.
    pub fn film_there(&self) -> bool {
        self.clips.large.as_ref().is_some_and(|l| l.image.is_some())
    }

    pub fn film_toggle(&mut self) {
        if let Some(l) = &mut self.clips.large {
            if l.film.on() { l.film.pause() } else { l.film.go_on() }
        }
    }

    /// The button and the line of a film, on a dark strip `r`.
    pub(super) fn film_line(&mut self, ui: &mut Ui, r: Rect) {
        let Some(l) = &mut self.clips.large else { return };
        let id = Id::new("film line");
        let (on, at, long) = (l.film.on(), l.film.at(), l.film.long().max(0.1));
        let y = r.center().y;
        let (icon, what) = if on { (Icon::Pause, "Pause") } else { (Icon::Play, "Play") };
        if tap(ui, id.with("play"), vec2(r.min.x + 17.0, y), 34.0, icon, what, Color::white(0.2), Color::WHITE) {
            if on { l.film.pause() } else { l.film.go_on() }
            ui.ctx.request_repaint();
        }
        let words = |t: f32| crate::link::length(t.round() as u32);
        let a = ui.layout_text(&format!("{} of {}", words(at), words(long)), &TextStyle::new(12.0));
        ui.painter().text(vec2(r.max.x - a.size.x, y - a.size.y * 0.5), &a, Color::white(0.9));
        let line = Rect { min: vec2(r.min.x + 46.0, y - 10.0), max: vec2(r.max.x - a.size.x - 14.0, y + 10.0) };
        if line.width() < 20.0 {
            return;
        }
        let p = ui.interact(id.with("line"), line, Sense::Drag);
        if let Some(n) = ui.access(id.with("line"), Role::Slider, line) {
            n.label("Where the video is");
        }
        if p.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        let mut part = (at / long).clamp(0.0, 1.0);
        if p.pressed {
            l.ran = on;
            l.film.pause();
        }
        if let Some(x) = p.pointer.filter(|_| p.held || p.clicked || p.released) {
            part = ((x.x - line.min.x) / line.width()).clamp(0.0, 1.0);
            // Not for every small step: reading from another place takes long.
            if p.released || (part - at / long).abs() * long > 0.25 {
                l.film.seek(part * long);
            }
            ui.ctx.request_repaint();
        }
        if p.released && l.ran {
            l.film.go_on();
        }
        let over = ui.ctx.animate_bool(id.with("over"), p.hovered || p.held, Tuning::SNAP);
        let bar = |w: f32| Rect::from_min_size(vec2(line.min.x, y - 2.0 - over), vec2(w, 4.0 + 2.0 * over));
        let mut painter = ui.painter();
        painter.fill(bar(line.width()), 3.0, Color::white(0.3));
        painter.fill(bar((line.width() * part).max(4.0)), 3.0, Color::WHITE);
        painter.fill(Rect::from_center_size(vec2(line.min.x + line.width() * part, y), Vec2::splat(12.0 * over)), Corner::Capsule, Color::WHITE);
    }

    /// Space, and the arrows to the side.
    pub(super) fn film_keys(&mut self, ctx: &mut Context, shell: &Shell) {
        if self.photo.is_none() || self.clips.large.is_none() {
            return;
        }
        if shell.key(ctx, Key::Space) {
            self.film_toggle();
            ctx.input.take_key(Key::Space);
            ctx.request_repaint();
        }
        for (key, by) in [(Key::Left, -5.0), (Key::Right, 5.0)] {
            if shell.key(ctx, key)
                && let Some(l) = &mut self.clips.large
            {
                let to = l.film.at() + by;
                l.film.seek(to);
                ctx.request_repaint();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sticker_that_moves_is_read() {
        let file = std::env::temp_dir().join(format!("wa-glass-sticker-{}.webp", std::process::id()));
        std::fs::write(&file, super::super::people::sticker_file(6)).unwrap();
        let (size, all) = frames(&file).unwrap();
        assert_eq!((size, all.len()), ((160, 160), 6));
        assert!((all[5].0 - 0.48).abs() < 0.001 && all[0].1 != all[1].1);
        // One that rests needs none of this.
        std::fs::write(&file, super::super::people::sticker_file(1)).unwrap();
        assert!(frames(&file).is_none());
        std::fs::remove_file(&file).unwrap();
    }
}
