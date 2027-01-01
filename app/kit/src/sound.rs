//! Speakers and microphones of this PC, and a player for sounds in memory.
//!
//! A [`Speaker`] or [`Mic`] runs on a thread of its own until it is dropped.
//! Windows changes the rate by itself, so any rate can be asked for.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::{HSTRING, Interface};

/// A speaker or a microphone.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Device {
    pub id: String,
    pub name: String,
}

/// COM on this thread, until this is dropped.
pub(crate) struct Com;
impl Com {
    pub fn new() -> Self {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        Self
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

fn all(flow: EDataFlow) -> windows::core::Result<Vec<Device>> {
    unsafe {
        let list: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let found = list.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        let mut out = Vec::new();
        for n in 0..found.GetCount()? {
            let d = found.Item(n)?;
            let id = d.GetId()?;
            let name = d.OpenPropertyStore(STGM_READ).and_then(|s| s.GetValue(&PKEY_Device_FriendlyName)).map(|v| v.to_string()).unwrap_or_default();
            out.push(Device { id: id.to_string().unwrap_or_default(), name });
            CoTaskMemFree(Some(id.0 as *const _));
        }
        Ok(out)
    }
}

/// Every speaker. Takes a moment, not for `frame`.
pub fn speakers() -> Vec<Device> {
    let _com = Com::new();
    all(eRender).unwrap_or_default()
}

/// Every microphone. Takes a moment, not for `frame`.
pub fn mics() -> Vec<Device> {
    let _com = Com::new();
    all(eCapture).unwrap_or_default()
}

/// Opens the device with this id, or the one Windows uses for calls or music.
fn open(flow: EDataFlow, id: &str, call: bool, rate: u32, channels: u16) -> windows::core::Result<(IAudioClient, windows::Win32::Foundation::HANDLE)> {
    unsafe {
        let list: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let usual = || list.GetDefaultAudioEndpoint(flow, if call { eCommunications } else { eConsole });
        // One that was chosen may have been pulled out since.
        let device = if id.is_empty() { usual()? } else { list.GetDevice(&HSTRING::from(id)).or_else(|_| usual())? };
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        // With this Windows takes the echo of the speaker out of the
        // microphone, where the PC can do that.
        if call && let Ok(two) = client.cast::<IAudioClient2>() {
            let p = AudioClientProperties { cbSize: size_of::<AudioClientProperties>() as u32, bIsOffload: false.into(), eCategory: AudioCategory_Communications, Options: AUDCLNT_STREAMOPTIONS_NONE };
            let _ = two.SetClientProperties(&p);
        }
        let block = channels * 2;
        let format = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: channels, nSamplesPerSec: rate, nAvgBytesPerSec: rate * block as u32, nBlockAlign: block, wBitsPerSample: 16, cbSize: 0 };
        let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 600_000, 0, &format, None)?;
        let event = CreateEventW(None, false, false, None)?;
        client.SetEventHandle(event)?;
        Ok((client, event))
    }
}

fn why(e: windows::core::Error, what: &str) -> String {
    match e.code().0 as u32 {
        0x8007_0005 => format!("Windows is blocking the {what} for this app. Allow it in Windows Settings, Privacy & security."),
        0x8007_0490 | 0x8889_0004 => format!("No {what} found"),
        _ => format!("The {what} can't be used right now"),
    }
}

/// Runs until it is dropped, or until `fill` says that nothing more comes.
pub struct Speaker {
    stop: Arc<AtomicBool>,
}

impl Speaker {
    /// `fill` puts samples into a piece of memory, channel after channel, and
    /// returns `false` when that was all. `failed` hears what went wrong.
    pub fn start(id: &str, call: bool, rate: u32, channels: u16, fill: impl FnMut(&mut [i16]) -> bool + Send + 'static, failed: impl FnOnce(String) + Send + 'static) -> Self {
        Self::stream(id, call, rate, channels, None, fill, failed)
    }

    /// Keep only a short queue ahead of the current position for interactive effects.
    pub fn effects(fill: impl FnMut(&mut [i16]) -> bool + Send + 'static, failed: impl FnOnce(String) + Send + 'static) -> Self {
        Self::stream("", false, 48_000, 2, Some(720), fill, failed)
    }

    fn stream(id: &str, call: bool, rate: u32, channels: u16, ahead: Option<u32>, mut fill: impl FnMut(&mut [i16]) -> bool + Send + 'static, failed: impl FnOnce(String) + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let (over, id) = (stop.clone(), id.to_string());
        let mut run = move || -> windows::core::Result<()> {
            let _com = Com::new();
            unsafe {
                let (mut client, mut event) = open(eRender, &id, call, rate, channels)?;
                let (mut size, mut out) = (client.GetBufferSize()?, client.GetService::<IAudioRenderClient>()?);
                let mut more = true;
                let mut started = false;
                while !over.load(SeqCst) {
                    let left = client.GetCurrentPadding();
                    let Ok(left) = left else {
                        // It was pulled out: on with the one Windows uses now.
                        let _ = CloseHandle(event);
                        std::thread::sleep(Duration::from_millis(300));
                        (client, event) = open(eRender, "", call, rate, channels)?;
                        (size, out) = (client.GetBufferSize()?, client.GetService::<IAudioRenderClient>()?);
                        started = false;
                        continue;
                    };
                    let room = ahead.unwrap_or(size).min(size).saturating_sub(left);
                    if more && room > 0 {
                        let to = out.GetBuffer(room)?;
                        let part = std::slice::from_raw_parts_mut(to as *mut i16, room as usize * channels as usize);
                        part.fill(0);
                        more = fill(part);
                        out.ReleaseBuffer(room, 0)?;
                    } else if !more && left == 0 {
                        break;
                    }
                    if !started {
                        client.Start()?;
                        started = true;
                    }
                    WaitForSingleObject(event, 100);
                }
                let _ = client.Stop();
                let _ = CloseHandle(event);
            }
            Ok(())
        };
        let _ = std::thread::Builder::new().name("speaker".into()).spawn(move || {
            if let Err(e) = run() {
                failed(why(e, "speaker"));
            }
        });
        Self { stop }
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
    }
}

/// Listens until it is dropped.
pub struct Mic {
    stop: Arc<AtomicBool>,
}

impl Mic {
    /// `got` hears every piece as it comes, one channel.
    pub fn start(id: &str, call: bool, rate: u32, mut got: impl FnMut(&[i16]) + Send + 'static, failed: impl FnOnce(String) + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let (over, id) = (stop.clone(), id.to_string());
        let mut run = move || -> windows::core::Result<()> {
            let _com = Com::new();
            unsafe {
                let (client, event) = open(eCapture, &id, call, rate, 1)?;
                let from = client.GetService::<IAudioCaptureClient>()?;
                client.Start()?;
                let mut silent = Vec::new();
                while !over.load(SeqCst) {
                    if WaitForSingleObject(event, 200) != WAIT_OBJECT_0 {
                        continue;
                    }
                    while from.GetNextPacketSize()? > 0 {
                        let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                        from.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                        if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                            silent.resize(frames as usize, 0);
                            got(&silent);
                        } else {
                            got(std::slice::from_raw_parts(data as *const i16, frames as usize));
                        }
                        from.ReleaseBuffer(frames)?;
                    }
                }
                let _ = client.Stop();
                let _ = CloseHandle(event);
            }
            Ok(())
        };
        let _ = std::thread::Builder::new().name("microphone".into()).spawn(move || {
            if let Err(e) = run() {
                failed(why(e, "microphone"));
            }
        });
        Self { stop }
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
    }
}

// ----- sounds in memory -----

/// A whole sound, channel after channel.
pub struct Sound {
    pub rate: u32,
    pub channels: u16,
    pub samples: Vec<i16>,
}

impl Sound {
    /// Reads a voice message or any sound file Windows knows. Not for `frame`.
    pub fn read(file: &Path) -> Result<Self, String> {
        let start = std::fs::File::open(file)
            .and_then(|mut f| {
                let mut b = [0u8; 4];
                std::io::Read::read_exact(&mut f, &mut b).map(|_| b)
            })
            .map_err(|_| "This sound can't be read".to_string())?;
        if &start == b"OggS" {
            return Ok(Self { rate: crate::ogg::RATE, channels: 1, samples: crate::ogg::read_file(file)? });
        }
        crate::film::sound_of(file)
    }
    pub fn frames(&self) -> usize {
        self.samples.len() / self.channels.max(1) as usize
    }
    /// In seconds.
    pub fn long(&self) -> f32 {
        self.frames() as f32 / self.rate.max(1) as f32
    }
    /// All channels in one.
    pub fn mono(&self) -> Vec<i16> {
        if self.channels == 1 { self.samples.clone() } else { self.samples.chunks_exact(self.channels as usize).map(|c| (c.iter().map(|s| *s as i32).sum::<i32>() / c.len() as i32) as i16).collect() }
    }
}

/// Plays faster or slower without another pitch: short pieces are laid over
/// each other where they fit best.
struct Stretch {
    /// Where in the sound the next piece starts, in frames.
    at: f64,
    /// The end of the piece before, which fades into the next one.
    tail: Vec<f32>,
    ready: Vec<i16>,
    given: usize,
}

impl Stretch {
    fn new(at: f64) -> Self {
        Self { at, tail: Vec::new(), ready: Vec::new(), given: 0 }
    }

    /// Fills `out`, returns how many samples it had.
    fn fill(&mut self, s: &Sound, speed: f32, out: &mut [i16]) -> usize {
        let ch = s.channels as usize;
        let mut done = 0;
        while done < out.len() {
            if self.given < self.ready.len() {
                let n = (out.len() - done).min(self.ready.len() - self.given);
                out[done..done + n].copy_from_slice(&self.ready[self.given..self.given + n]);
                (done, self.given) = (done + n, self.given + n);
                continue;
            }
            if self.at as usize >= s.frames() {
                break;
            }
            self.piece(s, speed, ch);
        }
        done
    }

    fn piece(&mut self, s: &Sound, speed: f32, ch: usize) {
        self.given = 0;
        self.ready.clear();
        let at = self.at as usize;
        if (speed - 1.0).abs() < 0.01 {
            // As it is, and the end of a stretched piece first.
            let n = (s.rate as usize / 50).min(s.frames() - at);
            let part = &s.samples[at * ch..(at + n) * ch];
            let fade = (self.tail.len() / ch).min(n);
            self.ready.extend(part.iter().enumerate().map(|(i, v)| if i < fade * ch { mix(self.tail[i], *v as f32, (i / ch) as f32 / fade as f32) } else { *v }));
            self.tail.clear();
            self.at += n as f64;
            return;
        }
        let (long, over, look) = (s.rate as usize * 40 / 1000, s.rate as usize * 12 / 1000, s.rate as usize * 9 / 1000);
        let mut from = at;
        if !self.tail.is_empty() {
            // Where the new piece looks most like the end of the last one.
            let mut best = f32::MIN;
            for try_at in (at.saturating_sub(look)..=at + look).step_by(4) {
                if (try_at + over) * ch > s.samples.len() {
                    break;
                }
                let (mut same, mut power) = (0.0f32, 1.0f32);
                for i in (0..over).step_by(4) {
                    let v = s.samples[(try_at + i) * ch] as f32;
                    same += v * self.tail[i * ch];
                    power += v * v;
                }
                let score = same / power.sqrt();
                if score > best {
                    (best, from) = (score, try_at);
                }
            }
        }
        let get = |i: usize| s.samples.get((from) * ch + i).copied().unwrap_or(0) as f32;
        for i in 0..(long - over) * ch {
            let v = get(i);
            let v = if i < self.tail.len() { mix(self.tail[i], v, (i / ch) as f32 / over as f32) } else { v as i16 };
            self.ready.push(v);
        }
        self.tail = ((long - over) * ch..long * ch).map(get).collect();
        self.at += (long - over) as f64 * speed as f64;
    }
}

fn mix(a: f32, b: f32, t: f32) -> i16 {
    (a + (b - a) * t).clamp(-32768.0, 32767.0) as i16
}

struct Playing {
    stretch: Stretch,
    speed: f32,
    /// Heard up to here, in seconds.
    at: f32,
    over: bool,
}

/// Plays one sound in memory. Dropped, it stops.
pub struct Player {
    sound: Arc<Sound>,
    state: Arc<Mutex<Playing>>,
    speaker: Option<Speaker>,
    device: String,
    problem: Arc<Mutex<Option<String>>>,
    /// Counts the time without a speaker, for tests.
    quiet: bool,
}

impl Player {
    /// Starts at once, `at` seconds after its beginning.
    pub fn new(sound: Arc<Sound>, device: &str, at: f32, speed: f32, quiet: bool) -> Self {
        let from = at.clamp(0.0, sound.long()) as f64 * sound.rate as f64;
        let state = Arc::new(Mutex::new(Playing { stretch: Stretch::new(from), speed, at, over: false }));
        let mut p = Self { sound, state, speaker: None, device: device.into(), problem: Default::default(), quiet };
        p.go_on();
        p
    }
    pub fn pause(&mut self) {
        self.speaker = None;
    }
    pub fn go_on(&mut self) {
        if self.quiet || self.speaker.is_some() {
            return;
        }
        let (sound, state) = (self.sound.clone(), self.state.clone());
        let fill = move |out: &mut [i16]| {
            let mut s = state.lock().unwrap();
            let speed = s.speed;
            let n = s.stretch.fill(&sound, speed, out);
            s.at = (s.stretch.at / sound.rate as f64) as f32;
            s.over = n < out.len();
            !s.over
        };
        let problem = self.problem.clone();
        self.speaker = Some(Speaker::start(&self.device, false, self.sound.rate, self.sound.channels, fill, move |e| *problem.lock().unwrap() = Some(e)));
    }
    pub fn on(&self) -> bool {
        self.speaker.is_some() && !self.over()
    }
    /// In seconds from its beginning.
    pub fn at(&self) -> f32 {
        self.state.lock().unwrap().at.min(self.sound.long())
    }
    pub fn long(&self) -> f32 {
        self.sound.long()
    }
    pub fn over(&self) -> bool {
        self.state.lock().unwrap().over
    }
    pub fn seek(&mut self, at: f32) {
        let mut s = self.state.lock().unwrap();
        let at = at.clamp(0.0, self.sound.long());
        (s.stretch, s.at, s.over) = (Stretch::new(at as f64 * self.sound.rate as f64), at, false);
    }
    pub fn speed(&mut self, speed: f32) {
        self.state.lock().unwrap().speed = speed;
    }
    /// What went wrong, once.
    pub fn problem(&self) -> Option<String> {
        self.problem.lock().unwrap().take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, channels: u16, seconds: f32) -> Sound {
        let frames = (rate as f32 * seconds) as usize;
        let samples = (0..frames).flat_map(|i| std::iter::repeat_n(((i as f32 * 300.0 * std::f32::consts::TAU / rate as f32).sin() * 9000.0) as i16, channels as usize)).collect();
        Sound { rate, channels, samples }
    }

    #[test]
    fn faster_is_shorter_with_the_same_pitch() {
        for (channels, speed) in [(1, 1.0), (1, 1.5), (1, 2.0), (2, 1.5), (1, 0.75)] {
            let s = tone(24_000, channels, 3.0);
            let mut st = Stretch::new(0.0);
            let mut out = vec![0i16; s.samples.len() * 2];
            let n = st.fill(&s, speed, &mut out);
            let long = n as f32 / channels as f32 / 24_000.0;
            assert!((long - 3.0 / speed).abs() < 0.08, "{speed}: {long}");
            let one: Vec<i16> = out[..n].iter().step_by(channels as usize).copied().collect();
            let mid = &one[24_000 / 2..24_000];
            let turns = mid.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count();
            assert!((146..=154).contains(&turns), "{speed}: {turns} instead of 150");
            // No clicks: neighbours of a tone this low are never far apart.
            let jump = mid.windows(2).map(|w| (w[1] as i32 - w[0] as i32).abs()).max().unwrap();
            assert!(jump < 1600, "{speed}: {jump}");
        }
    }

    #[test]
    fn a_player_without_a_speaker_keeps_its_place() {
        let mut p = Player::new(Arc::new(tone(24_000, 1, 4.0)), "", 1.0, 1.0, true);
        assert!(!p.on());
        assert_eq!((p.at(), p.long()), (1.0, 4.0));
        p.seek(9.0);
        assert_eq!(p.at(), 4.0);
    }
}
