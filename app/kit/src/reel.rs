//! Records the scripted app as one continuous film: every frame of 1/60
//! second goes to ffmpeg, and beside it a log says where the pointer was,
//! what was where, and in which frame the app asked for a sound.
//!
//! Only used by `--shots` with `FILM_PLAN` set, never by the app itself.

use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use rust_glass::geometry::{Rect, Vec2, vec2};

static ON: AtomicBool = AtomicBool::new(false);
static CUES: Mutex<Vec<(String, f32)>> = Mutex::new(Vec::new());

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}
pub(crate) fn begin() {
    ON.store(true, Ordering::Relaxed);
}
/// The app plays a sound in this frame.
pub fn cue(name: &str, gain: f32) {
    if on() {
        CUES.lock().unwrap().push((name.into(), gain));
    }
}
pub(crate) fn cues() -> Vec<(String, f32)> {
    std::mem::take(&mut *CUES.lock().unwrap())
}

/// Two numbers of a variable, such as `1600x900`.
fn pair(name: &str) -> Option<Vec2> {
    let text = std::env::var(name).ok()?;
    let (w, h) = text.split_once('x')?;
    Some(vec2(w.parse().ok()?, h.parse().ok()?))
}
/// Pixels per point.
pub(crate) fn scale() -> Option<f32> {
    std::env::var("FILM_SCALE").ok()?.parse().ok()
}
/// Where the window is on a whole desktop, if that is filmed.
pub(crate) fn stage(screen: Rect) -> Option<Rect> {
    on().then(|| pair("FILM_WINDOW")).flatten().map(|size| Rect::from_center_size(screen.center(), size))
}

pub(crate) struct Reel {
    ffmpeg: Child,
    log: std::io::BufWriter<std::fs::File>,
    pub frame: usize,
}

impl Reel {
    /// `FILM_FFMPEG` is the program, `FILM_CODEC` how it writes the picture.
    pub fn new(dir: &std::path::Path, size: (u32, u32)) -> Result<Self, String> {
        let program = std::env::var("FILM_FFMPEG").map_err(|_| "FILM_FFMPEG is missing")?;
        let codec = std::env::var("FILM_CODEC").unwrap_or("-c:v libx264 -preset veryfast -crf 8".into());
        let ffmpeg = Command::new(program)
            .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb0", "-r", "60", "-s", &format!("{}x{}", size.0, size.1), "-i", "-"])
            .args(codec.split_whitespace())
            .arg(dir.join("master.mkv"))
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("ffmpeg: {e}"))?;
        let log = std::fs::File::create(dir.join("film.jsonl")).map_err(|e| e.to_string())?;
        Ok(Self { ffmpeg, log: std::io::BufWriter::new(log), frame: 0 })
    }
    pub fn add(&mut self, pixels: &[u8], line: &str) -> Result<(), String> {
        self.ffmpeg.stdin.as_mut().ok_or("ffmpeg has ended")?.write_all(pixels).map_err(|e| format!("ffmpeg: {e}"))?;
        writeln!(self.log, "{line}").map_err(|e| e.to_string())?;
        self.frame += 1;
        Ok(())
    }
    pub fn end(mut self) -> Result<(), String> {
        drop(self.ffmpeg.stdin.take());
        self.log.flush().map_err(|e| e.to_string())?;
        let done = self.ffmpeg.wait().map_err(|e| e.to_string())?;
        if done.success() { Ok(()) } else { Err("ffmpeg failed".into()) }
    }
}

/// Text inside of quotes in the log.
pub(crate) fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if (c as u32) < 32 => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
