//! Films, with the decoders and coders that come with Windows: reading them
//! picture by picture, their sound, and writing them.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex, Once};
use std::time::{Duration, Instant};

use windows::Win32::Media::MediaFoundation::*;
use windows::core::{GUID, HSTRING, PROPVARIANT};

use crate::sound::{Com, Sound, Speaker};

pub(crate) const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
const ANY: u32 = MF_SOURCE_READER_ANY_STREAM.0 as u32;
const WHOLE: u32 = MF_SOURCE_READER_MEDIASOURCE.0 as u32;
const END: u32 = MF_SOURCE_READERF_ENDOFSTREAM.0 as u32;
const CHANGED: u32 = MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32;
/// The sound of a film always comes like this.
const RATE: u32 = 48_000;
/// Media Foundation counts time in this many parts of a second.
pub(crate) const TICKS: f64 = 10_000_000.0;

pub(crate) type Win<T> = windows::core::Result<T>;

/// Makes Media Foundation ready, once for the whole program.
pub(crate) fn ready() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let _ = MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET);
    });
}

pub(crate) fn pair(a: u32, b: u32) -> u64 {
    (a as u64) << 32 | b as u64
}

/// One picture of a film, four bytes a pixel: red, green, blue, 255.
#[derive(Clone, Default)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// How far a form of a camera is from what is wanted, the smallest is taken.
fn off(w: u32, h: u32, fast: f32, wide: u32) -> (u32, u32) {
    // Slow ones look bad, too large ones only cost time.
    let far = w.abs_diff(wide) + if fast < 20.0 { 4000 } else { 0 } + if w < wide { 300 } else { 0 } + (fast - 30.0).abs().min(60.0) as u32;
    // Of those for HD that are equally good the one with the wide shape,
    // others are cut down to fewer pixels.
    (far, if wide >= 1280 { (w * 9).abs_diff(h * 16) } else { 0 })
}

pub(crate) struct Reader {
    reader: IMFSourceReader,
    /// How the pictures come out, and how they have to be turned.
    size: (u32, u32),
    stride: i32,
    turn: u32,
    has: (bool, bool),
    long: f64,
}

impl Reader {
    fn open(file: &Path, most: u32, sound: bool, picture: bool) -> Win<Self> {
        ready();
        unsafe {
            let mut a = None;
            MFCreateAttributes(&mut a, 2)?;
            let a = a.expect("attributes");
            a.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
            let reader = MFCreateSourceReaderFromURL(&HSTRING::from(file.as_os_str()), &a)?;
            let long = reader.GetPresentationAttribute(WHOLE, &MF_PD_DURATION).ok().and_then(|v| u64::try_from(&v).ok()).unwrap_or(0) as f64 / TICKS;
            let mut r = Self { reader, size: (0, 0), stride: 0, turn: 0, has: (false, false), long };
            let _ = r.reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false);
            if picture && let Ok(native) = r.reader.GetNativeMediaType(VIDEO, 0) {
                let size = native.GetUINT64(&MF_MT_FRAME_SIZE)?;
                let (w, h) = ((size >> 32) as u32, size as u32);
                r.turn = native.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0);
                // What is seen may be smaller than what is stored.
                let scale = (most as f32 / w.max(h) as f32).min(1.0);
                let even = |v: u32| (((v as f32 * scale) / 2.0).round() as u32 * 2).max(2);
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
                t.SetUINT64(&MF_MT_FRAME_SIZE, pair(even(w), even(h)))?;
                r.reader.SetCurrentMediaType(VIDEO, None, &t)?;
                r.reader.SetStreamSelection(VIDEO, true)?;
                r.has.0 = true;
                r.shape()?;
            }
            if sound && r.reader.GetNativeMediaType(AUDIO, 0).is_ok() {
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                t.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
                t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE)?;
                if r.reader.SetCurrentMediaType(AUDIO, None, &t).is_ok() {
                    r.reader.SetStreamSelection(AUDIO, true)?;
                    r.has.1 = true;
                }
            }
            Ok(r)
        }
    }

    /// A camera, in the form that is closest to this width.
    pub(crate) fn source(from: &IMFMediaSource, wide: u32) -> Win<Self> {
        ready();
        unsafe {
            let mut a = None;
            MFCreateAttributes(&mut a, 2)?;
            let a = a.expect("attributes");
            a.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
            a.SetUINT32(&MF_LOW_LATENCY, 1)?;
            let reader = MFCreateSourceReaderFromMediaSource(from, &a)?;
            let mut best: Option<((u32, u32), IMFMediaType)> = None;
            let mut n = 0;
            while let Ok(t) = reader.GetNativeMediaType(VIDEO, n) {
                n += 1;
                let (Ok(size), rate) = (t.GetUINT64(&MF_MT_FRAME_SIZE), t.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or(0)) else { continue };
                let fast = (rate >> 32) as f32 / (rate as u32).max(1) as f32;
                let off = off((size >> 32) as u32, size as u32, fast, wide);
                if best.as_ref().is_none_or(|b| off < b.0) {
                    best = Some((off, t));
                }
            }
            let (_, native) = best.ok_or_else(windows::core::Error::empty)?;
            reader.SetCurrentMediaType(VIDEO, None, &native)?;
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            t.SetUINT64(&MF_MT_FRAME_SIZE, native.GetUINT64(&MF_MT_FRAME_SIZE)?)?;
            reader.SetCurrentMediaType(VIDEO, None, &t)?;
            reader.SetStreamSelection(VIDEO, true)?;
            let mut r = Self { reader, size: (0, 0), stride: 0, turn: native.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0), has: (true, false), long: 0.0 };
            r.shape()?;
            Ok(r)
        }
    }
    /// Waits for the next picture of a camera.
    pub(crate) fn seen_now(&mut self) -> Win<Option<Picture>> {
        match self.next()? {
            Piece::Picture(_, p) => Ok(Some(p)),
            Piece::End => Err(windows::core::Error::empty()),
            Piece::Sound(..) => Ok(None),
        }
    }

    fn shape(&mut self) -> Win<()> {
        unsafe {
            let t = self.reader.GetCurrentMediaType(VIDEO)?;
            let size = t.GetUINT64(&MF_MT_FRAME_SIZE)?;
            self.size = ((size >> 32) as u32, size as u32);
            self.stride = t.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(self.size.0 as i32 * 4, |s| s as i32);
            Ok(())
        }
    }

    /// The size a picture has once it is turned the right way.
    fn seen(&self) -> (u32, u32) {
        if self.turn == 90 || self.turn == 270 { (self.size.1, self.size.0) } else { self.size }
    }

    fn picture(&self, data: &[u8]) -> Picture {
        let (w, h) = (self.size.0 as usize, self.size.1 as usize);
        let step = (data.len() / h.max(1)).max(self.stride.unsigned_abs() as usize).min(data.len() / h.max(1));
        let (sw, sh) = self.seen();
        let mut out = vec![255u8; sw as usize * sh as usize * 4];
        for y in 0..h {
            let from = if self.stride < 0 { h - 1 - y } else { y } * step;
            let Some(line) = data.get(from..from + w * 4) else { break };
            if self.turn == 0 {
                for (o, p) in out[y * w * 4..(y + 1) * w * 4].chunks_exact_mut(4).zip(line.chunks_exact(4)) {
                    (o[0], o[1], o[2]) = (p[2], p[1], p[0]);
                }
                continue;
            }
            for (x, p) in line.chunks_exact(4).enumerate() {
                // How far the picture has to be turned against the clock.
                let (tx, ty) = match self.turn {
                    90 => (y, w - 1 - x),
                    180 => (w - 1 - x, h - 1 - y),
                    _ => (h - 1 - y, x),
                };
                let o = (ty * sw as usize + tx) * 4;
                (out[o], out[o + 1], out[o + 2]) = (p[2], p[1], p[0]);
            }
        }
        Picture { width: sw, height: sh, rgba: out }
    }

    /// The next piece of picture or sound, and when it is due.
    fn next(&mut self) -> Win<Piece> {
        unsafe {
            loop {
                let (mut stream, mut flags, mut time, mut sample) = (0, 0, 0, None);
                self.reader.ReadSample(ANY, 0, Some(&mut stream), Some(&mut flags), Some(&mut time), Some(&mut sample))?;
                let video = self.reader.GetCurrentMediaType(stream).and_then(|t| t.GetGUID(&MF_MT_MAJOR_TYPE)).is_ok_and(|k| k == MFMediaType_Video);
                if flags & CHANGED != 0 && video {
                    self.shape()?;
                }
                if let Some(s) = sample {
                    let b = s.ConvertToContiguousBuffer()?;
                    let (mut p, mut len) = (std::ptr::null_mut(), 0);
                    b.Lock(&mut p, None, Some(&mut len))?;
                    let data = std::slice::from_raw_parts(p, len as usize);
                    let t = time as f64 / TICKS;
                    let piece = if video { Piece::Picture(t, self.picture(data)) } else { Piece::Sound(t, data.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect()) };
                    b.Unlock()?;
                    return Ok(piece);
                }
                if flags & END != 0 {
                    // One of the two may be longer than the other.
                    if video { self.has.0 = false } else { self.has.1 = false }
                    let _ = self.reader.SetStreamSelection(stream, false);
                    if self.has == (false, false) {
                        return Ok(Piece::End);
                    }
                }
            }
        }
    }

    fn seek(&mut self, to: f64) -> Win<()> {
        unsafe {
            for (n, stream) in [VIDEO, AUDIO].into_iter().enumerate() {
                if self.reader.GetCurrentMediaType(stream).is_ok() {
                    let used = if n == 0 { self.size.0 > 0 } else { true };
                    if used && self.reader.SetStreamSelection(stream, true).is_ok() {
                        if n == 0 { self.has.0 = true } else { self.has.1 = true }
                    }
                }
            }
            self.reader.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from((to * TICKS) as i64))
        }
    }
}

enum Piece {
    Picture(f64, Picture),
    Sound(f64, Vec<i16>),
    End,
}

/// The first picture of a film that shows something, its size and length.
pub struct Still {
    pub picture: Picture,
    pub width: u32,
    pub height: u32,
    pub seconds: f32,
}

/// Looks into a film. Not for `frame`.
pub fn still(file: &Path, most: u32) -> Result<Still, String> {
    let _com = Com::new();
    let look = || -> Win<Still> {
        let mut r = Reader::open(file, most, false, true)?;
        let real = unsafe { r.reader.GetNativeMediaType(VIDEO, 0)?.GetUINT64(&MF_MT_FRAME_SIZE)? };
        let (w, h) = ((real >> 32) as u32, real as u32);
        let (width, height) = if r.turn == 90 || r.turn == 270 { (h, w) } else { (w, h) };
        let mut found: Option<Picture> = None;
        for _ in 0..40 {
            let Piece::Picture(_, p) = r.next()? else { break };
            // Many films start in black.
            let light = p.rgba.iter().step_by(397).map(|b| *b as u64).sum::<u64>() / (p.rgba.len() as u64 / 397).max(1);
            let dark = light < 80;
            if found.is_none() || !dark {
                found = Some(p);
            }
            if !dark {
                break;
            }
        }
        let picture = found.ok_or_else(windows::core::Error::empty)?;
        Ok(Still { picture, width, height, seconds: r.long as f32 })
    };
    look().map_err(|_| "Windows can't play this video".into())
}

/// The sound of any file Windows can play. Not for `frame`.
pub(crate) fn sound_of(file: &Path) -> Result<Sound, String> {
    let _com = Com::new();
    let read = || -> Win<Vec<i16>> {
        let mut r = Reader::open(file, 0, true, false)?;
        let mut out = Vec::new();
        // Two hours at most, or a long file would fill the memory.
        while r.has.1 && out.len() < RATE as usize * 2 * 7200 {
            match r.next()? {
                Piece::Sound(_, s) => out.extend(s),
                Piece::End => break,
                Piece::Picture(..) => {}
            }
        }
        Ok(out)
    };
    match read() {
        Ok(samples) if !samples.is_empty() => Ok(Sound { rate: RATE, channels: 2, samples }),
        _ => Err("Windows can't play this sound".into()),
    }
}

// ----- a film that runs -----

#[derive(Default)]
struct Reel {
    pictures: VecDeque<(f64, Picture)>,
    sound: VecDeque<i16>,
    /// Where the next sample of `sound` belongs.
    heard: f64,
    /// Whether that is known since the last jump.
    sound_there: bool,
    has_sound: bool,
    /// Only counts without sound: the time when `since` was now.
    base: f64,
    since: Option<Instant>,
    /// Its first picture since the start or the last jump is there. Before
    /// that its clock waits.
    ready: bool,
    jump: Option<f64>,
    /// Everything was read.
    end: bool,
    long: f64,
    size: (u32, u32),
    problem: Option<String>,
}

impl Reel {
    fn now(&self) -> f64 {
        if self.has_sound && self.sound_there && !(self.end && self.sound.is_empty()) {
            // What Windows was given is heard a little later.
            return (self.heard - 0.04).max(0.0);
        }
        self.base + self.since.filter(|_| self.ready).map_or(0.0, |s| s.elapsed().as_secs_f64())
    }
}

type Shared = Arc<(Mutex<Reel>, Condvar)>;

/// A film that is playing. [`Film::picture`] says what is to be seen now.
pub struct Film {
    reel: Shared,
    stop: Arc<AtomicBool>,
    speaker: Option<Speaker>,
    device: String,
    on: bool,
    loud: bool,
    again: bool,
}

impl Film {
    /// Opens a film and starts it. No picture is longer than `most` pixels.
    /// `loud`: with its sound. `again`: starts over at its end.
    pub fn open(file: &Path, most: u32, device: &str, loud: bool, again: bool) -> Self {
        let reel: Shared = Default::default();
        let stop = Arc::new(AtomicBool::new(false));
        let (r, s, file) = (reel.clone(), stop.clone(), file.to_path_buf());
        let _ = std::thread::Builder::new().name("film".into()).spawn(move || {
            let _com = Com::new();
            if read_on(&file, most, loud, again, &r, &s).is_err() {
                let mut reel = r.0.lock().unwrap();
                (reel.end, reel.problem) = (true, Some("Windows can't play this video".into()));
            }
        });
        let mut f = Self { reel, stop, speaker: None, device: device.into(), on: false, loud, again };
        f.go_on();
        f
    }

    pub fn go_on(&mut self) {
        if self.over() {
            self.seek(0.0);
        }
        self.on = true;
        self.reel.0.lock().unwrap().since = Some(Instant::now());
        if self.loud && self.speaker.is_none() {
            let reel = self.reel.clone();
            let fill = move |out: &mut [i16]| {
                let mut r = reel.0.lock().unwrap();
                let n = out.len().min(r.sound.len());
                for (o, s) in out.iter_mut().zip(r.sound.drain(..n)) {
                    *o = s;
                }
                r.heard += n as f64 / 2.0 / RATE as f64;
                if r.end && r.sound.is_empty() && n > 0 {
                    // From here on the clock of the PC counts.
                    (r.base, r.since) = (r.heard, Some(Instant::now()));
                }
                drop(r);
                reel.1.notify_all();
                true
            };
            self.speaker = Some(Speaker::start(&self.device, false, RATE, 2, fill, |_| {}));
        }
    }

    pub fn pause(&mut self) {
        self.on = false;
        self.speaker = None;
        let mut r = self.reel.0.lock().unwrap();
        (r.base, r.since) = (r.now(), None);
    }

    pub fn seek(&mut self, to: f32) {
        let mut r = self.reel.0.lock().unwrap();
        let to = (to as f64).clamp(0.0, r.long);
        r.pictures.clear();
        r.sound.clear();
        (r.jump, r.end, r.base, r.heard, r.sound_there, r.ready) = (Some(to), false, to, to, false, false);
        r.since = r.since.map(|_| Instant::now());
        drop(r);
        self.reel.1.notify_all();
    }

    /// The picture that is due now, if it is another one than the last time.
    pub fn picture(&mut self) -> Option<Picture> {
        let mut r = self.reel.0.lock().unwrap();
        let now = r.now();
        let mut out = None;
        while r.pictures.front().is_some_and(|p| p.0 <= now + 0.004) {
            out = r.pictures.pop_front().map(|p| p.1);
        }
        // The first one also while it rests.
        if out.is_none() && !self.on && r.jump.is_none() {
            out = r.pictures.front().filter(|p| p.0 <= now + 0.1).map(|p| p.1.clone());
            if out.is_some() {
                r.pictures.pop_front();
            }
        }
        drop(r);
        if out.is_some() {
            self.reel.1.notify_all();
        }
        out
    }

    pub fn on(&self) -> bool {
        self.on && !self.over()
    }
    pub fn at(&self) -> f32 {
        let r = self.reel.0.lock().unwrap();
        r.now().min(r.long) as f32
    }
    pub fn long(&self) -> f32 {
        self.reel.0.lock().unwrap().long as f32
    }
    /// How large its pictures are, once that is known.
    pub fn size(&self) -> Option<(u32, u32)> {
        Some(self.reel.0.lock().unwrap().size).filter(|s| s.0 > 0)
    }
    pub fn over(&self) -> bool {
        let r = self.reel.0.lock().unwrap();
        !self.again && r.end && r.pictures.is_empty() && r.sound.is_empty()
    }
    /// What went wrong, once.
    pub fn problem(&self) -> Option<String> {
        self.reel.0.lock().unwrap().problem.take()
    }
}

impl Drop for Film {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        self.reel.1.notify_all();
    }
}

fn read_on(file: &Path, most: u32, loud: bool, again: bool, reel: &Shared, stop: &AtomicBool) -> Win<()> {
    let mut reader = Reader::open(file, most, loud, true)?;
    {
        let mut r = reel.0.lock().unwrap();
        (r.long, r.has_sound, r.size, r.since) = (reader.long, reader.has.1, reader.seen(), r.since.map(|_| Instant::now()));
    }
    // Later parts of a film that starts over.
    let mut round = 0.0;
    let mut last = 0.0f64;
    while !stop.load(SeqCst) {
        let jump = {
            let mut r = reel.0.lock().unwrap();
            loop {
                let full = r.pictures.len() >= 5 && (!r.has_sound || r.sound.len() > RATE as usize / 2) || r.pictures.len() >= 40;
                if stop.load(SeqCst) {
                    return Ok(());
                }
                if r.jump.is_some() || !(full || r.end) {
                    break;
                }
                r = reel.1.wait_timeout(r, Duration::from_millis(200)).unwrap().0;
            }
            r.jump.take()
        };
        if let Some(to) = jump {
            reader.seek(to)?;
            round = 0.0;
        }
        let piece = reader.next()?;
        let mut r = reel.0.lock().unwrap();
        if r.jump.is_some() {
            continue;
        }
        match piece {
            Piece::Picture(t, p) => {
                last = last.max(t + 0.04);
                let due = t + 0.02 >= r.base || round > 0.0;
                if due && !r.ready {
                    (r.ready, r.since) = (true, r.since.map(|_| Instant::now()));
                }
                // Jumps go to the last whole picture before the place.
                if t + 0.02 >= r.base || r.has_sound || round > 0.0 || r.pictures.is_empty() {
                    r.pictures.push_back((t + round, p));
                }
            }
            Piece::Sound(t, s) => {
                if !r.sound_there {
                    (r.heard, r.sound_there) = (t + round, true);
                }
                r.sound.extend(s);
            }
            Piece::End if again => {
                drop(r);
                round += last.max(0.1);
                last = 0.0;
                reader.seek(0.0)?;
            }
            Piece::End => {
                (r.end, r.ready) = (true, true);
                // Without this the clock would stand still at the last sound.
                if !r.has_sound {
                    continue;
                }
                if r.sound.is_empty() {
                    (r.base, r.since) = (r.heard, r.since.map(|_| Instant::now()));
                }
            }
        }
    }
    Ok(())
}

// ----- making a film -----

/// Writes a film as every phone can play it: H.264 and AAC in an MP4 file.
pub struct Writer {
    writer: IMFSinkWriter,
    video: u32,
    audio: Option<u32>,
    size: (u32, u32),
    rate: u32,
    heard: u64,
    _com: Com,
}

impl Writer {
    /// `sound`: how many samples a second the sound has, one channel. It
    /// stays on the thread that made it.
    pub fn new(file: &Path, width: u32, height: u32, bits: u32, sound: Option<u32>) -> Result<Self, String> {
        let com = Com::new();
        ready();
        let make = || -> Win<(IMFSinkWriter, u32, Option<u32>)> {
            unsafe {
                let w = MFCreateSinkWriterFromURL(&HSTRING::from(file.as_os_str()), None, None)?;
                let kind = |sub: &GUID| -> Win<IMFMediaType> {
                    let t = MFCreateMediaType()?;
                    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                    t.SetGUID(&MF_MT_SUBTYPE, sub)?;
                    t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                    t.SetUINT64(&MF_MT_FRAME_SIZE, pair(width, height))?;
                    t.SetUINT64(&MF_MT_FRAME_RATE, pair(30, 1))?;
                    t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
                    Ok(t)
                };
                let out = kind(&MFVideoFormat_H264)?;
                out.SetUINT32(&MF_MT_AVG_BITRATE, bits)?;
                out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Main.0 as u32)?;
                let video = w.AddStream(&out)?;
                let from = kind(&MFVideoFormat_RGB32)?;
                from.SetUINT32(&MF_MT_DEFAULT_STRIDE, width * 4)?;
                w.SetInputMediaType(video, &from, None)?;
                let audio = match sound {
                    None => None,
                    Some(rate) => {
                        let kind = |sub: &GUID| -> Win<IMFMediaType> {
                            let t = MFCreateMediaType()?;
                            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                            t.SetGUID(&MF_MT_SUBTYPE, sub)?;
                            t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                            t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)?;
                            t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 1)?;
                            Ok(t)
                        };
                        let out = kind(&MFAudioFormat_AAC)?;
                        out.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 12_000)?;
                        let audio = w.AddStream(&out)?;
                        let from = kind(&MFAudioFormat_PCM)?;
                        from.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 2)?;
                        from.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, rate * 2)?;
                        w.SetInputMediaType(audio, &from, None)?;
                        Some(audio)
                    }
                };
                w.BeginWriting()?;
                Ok((w, video, audio))
            }
        };
        let (writer, video, audio) = make().map_err(|_| "Windows can't create this video".to_string())?;
        Ok(Self { writer, video, audio, size: (width, height), rate: sound.unwrap_or(1), heard: 0, _com: com })
    }

    fn give(&self, stream: u32, data: &[u8], at: f64, long: f64) -> Result<(), String> {
        let done = || -> Win<()> {
            unsafe {
                let b = MFCreateMemoryBuffer(data.len() as u32)?;
                let mut p = std::ptr::null_mut();
                b.Lock(&mut p, None, None)?;
                std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
                b.Unlock()?;
                b.SetCurrentLength(data.len() as u32)?;
                let s = MFCreateSample()?;
                s.AddBuffer(&b)?;
                s.SetSampleTime((at * TICKS) as i64)?;
                s.SetSampleDuration((long * TICKS) as i64)?;
                self.writer.WriteSample(stream, &s)
            }
        };
        done().map_err(|_| "Windows stopped creating this video".to_string())
    }

    /// A picture of the size that was said, `at` seconds from the start.
    pub fn picture(&mut self, rgba: &[u8], at: f64, long: f64) -> Result<(), String> {
        let (w, h) = self.size;
        if rgba.len() != w as usize * h as usize * 4 {
            return Err("This picture has another size".into());
        }
        let mut bgra = rgba.to_vec();
        bgra.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
        self.give(self.video, &bgra, at, long)
    }

    /// The next piece of sound.
    pub fn sound(&mut self, samples: &[i16]) -> Result<(), String> {
        let Some(audio) = self.audio.filter(|_| !samples.is_empty()) else { return Ok(()) };
        let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let at = self.heard as f64 / self.rate as f64;
        self.heard += samples.len() as u64;
        self.give(audio, &data, at, samples.len() as f64 / self.rate as f64)
    }

    pub fn end(self) -> Result<(), String> {
        unsafe { self.writer.Finalize() }.map_err(|_| "Windows couldn't finish this video".into())
    }
}

/// Makes a film every phone can play out of one that only Windows can.
/// `step` hears how far it is, from 0 to 1, and says whether to go on.
pub fn convert(from: &Path, to: &Path, most: u32, mut step: impl FnMut(f32) -> bool) -> Result<(), String> {
    let _com = Com::new();
    let bad = |_| "Windows can't read this video".to_string();
    let mut r = Reader::open(from, most, true, true).map_err(bad)?;
    let (w, h) = r.seen();
    let bits = (w * h * 4).clamp(800_000, 6_000_000);
    let mut out = Writer::new(to, w, h, bits, r.has.1.then_some(RATE))?;
    let mut before = 0.0;
    let mut count = 0u32;
    loop {
        match r.next().map_err(bad)? {
            Piece::Picture(t, p) => {
                let long = if count == 0 { 1.0 / 30.0 } else { (t - before).clamp(0.005, 1.0) };
                (before, count) = (t, count + 1);
                out.picture(&p.rgba, t, long)?;
                if !step((t / r.long.max(0.1)) as f32) {
                    return Err("Stopped".into());
                }
            }
            Piece::Sound(_, s) => out.sound(&s.chunks_exact(2).map(|c| ((c[0] as i32 + c[1] as i32) / 2) as i16).collect::<Vec<_>>())?,
            Piece::End => break,
        }
    }
    out.end()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Red at the top left, the rest blue, two seconds, with a tone.
    fn made(name: &str, sound: bool) -> std::path::PathBuf {
        let file = std::env::temp_dir().join(format!("glass-kit-{}-{name}.mp4", std::process::id()));
        let mut w = Writer::new(&file, 320, 180, 900_000, sound.then_some(48_000)).unwrap();
        let mut p = vec![0u8; 320 * 180 * 4];
        for (i, px) in p.chunks_exact_mut(4).enumerate() {
            let (x, y) = (i % 320, i / 320);
            px.copy_from_slice(if x < 160 && y < 90 { &[220, 20, 20, 255] } else { &[20, 20, 220, 255] });
        }
        for n in 0..60 {
            w.picture(&p, n as f64 / 30.0, 1.0 / 30.0).unwrap();
            let tone: Vec<i16> = (0..1600).map(|i| (((n * 1600 + i) as f32 * 0.05).sin() * 8000.0) as i16).collect();
            w.sound(&tone).unwrap();
        }
        w.end().unwrap();
        file
    }

    #[test]
    fn a_camera_takes_the_form_that_fits() {
        let best = |wide: u32, all: &[(u32, u32, f32)]| *all.iter().min_by_key(|f| off(f.0, f.1, f.2, wide)).unwrap();
        let all = [(640, 480, 30.0), (1280, 960, 30.0), (1280, 720, 10.0), (1280, 720, 30.0), (960, 540, 30.0), (1920, 1080, 30.0)];
        assert_eq!(best(960, &all), (960, 540, 30.0));
        assert_eq!(best(1280, &all), (1280, 720, 30.0));
        // One that is too slow for HD gives something smaller instead.
        assert_eq!(best(1280, &[(1280, 720, 10.0), (640, 480, 30.0)]), (640, 480, 30.0));
        // For everything else the first of equal ones is taken, as ever.
        assert_eq!(best(640, &[(640, 480, 30.0), (640, 360, 30.0)]), (640, 480, 30.0));
    }

    #[test]
    fn a_film_is_written_and_seen_again() {
        let file = made("a", true);
        let s = still(&file, 200).unwrap();
        assert_eq!((s.width, s.height), (320, 180));
        assert!((s.seconds - 2.0).abs() < 0.15, "{}", s.seconds);
        let p = &s.picture;
        assert!(p.width <= 200 && p.rgba.len() == (p.width * p.height * 4) as usize);
        let at = |x: u32, y: u32| &p.rgba[((y * p.width + x) * 4) as usize..][..3];
        let (red, blue) = (at(p.width / 8, p.height / 8), at(p.width * 7 / 8, p.height * 7 / 8));
        assert!(red[0] > 150 && red[2] < 90, "{red:?}");
        assert!(blue[2] > 150 && blue[0] < 90, "{blue:?}");
        let sound = sound_of(&file).unwrap();
        assert!((sound.long() - 2.0).abs() < 0.15, "{}", sound.long());
        let small = file.with_extension("small.mp4");
        convert(&file, &small, 160, |_| true).unwrap();
        assert_eq!((still(&small, 999).unwrap().width, still(&small, 999).unwrap().height), (160, 90));
        std::fs::remove_file(small).unwrap();
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn a_film_runs_and_ends() {
        let file = made("b", false);
        let mut f = Film::open(&file, 400, "", false, false);
        // Windows may need long for its first film.
        let (mut start, mut seen) = (Instant::now(), 0);
        while !f.over() && start.elapsed().as_secs_f32() < 20.0 {
            if f.picture().is_some() {
                if seen == 0 {
                    start = Instant::now();
                }
                seen += 1;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let took = start.elapsed().as_secs_f32();
        assert!((1.6..3.2).contains(&took), "{took}");
        assert!(seen > 30, "{seen}");
        assert_eq!(f.size(), Some((320, 180)));
        // From the middle on.
        f.seek(1.0);
        // Seeking is asynchronous. A decoder can return an earlier keyframe
        // before it reaches the requested position, especially on a busy runner.
        let start = Instant::now();
        loop {
            if let Some(problem) = f.problem() {
                panic!("seek failed: {problem}");
            }
            let ready = f.reel.0.lock().unwrap().pictures.front().is_some_and(|(t, _)| *t >= 0.98);
            if f.picture().is_some() && ready && f.at() >= 1.0 {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(20),
                "no frame after seek: at={}, ready={ready}, over={}", f.at(), f.over());
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(f);
        std::thread::sleep(Duration::from_millis(400));
        std::fs::remove_file(file).unwrap();
        assert!(still(Path::new("C:/there/is/no.mp4"), 100).is_err());
    }
}
