//! The UI shares one short-lived output stream. Calls and media have their own.
use glass_kit::{prelude::Shell, sound::Speaker};
use std::{sync::{Arc, Mutex, Weak}, time::{Duration, Instant}};

macro_rules! cues {
    ($($cue:ident => $name:literal, $file:literal;)+) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Cue { $($cue,)+ }
        pub const CUES: &[(Cue, &str, &[u8])] = &[
            $((Cue::$cue, $name, include_bytes!(concat!("../../art/sounds/", $file, ".wav"))),)+
        ];
    }
}
cues! {
    Send => "Send", "Liquid-Glass";
    Receive => "Receive", "Receive";
    Open => "Open chat", "Open";
    Close => "Close chat", "Close";
    Snap => "Snap", "Snap";
    Unsnap => "Unsnap", "Unsnap";
    Reaction => "Reaction", "Reaction";
    Tap => "Tap", "Tap";
    SwitchOn => "Switch on", "SwitchOn";
    SwitchOff => "Switch off", "SwitchOff";
    Select => "Select", "Select";
    Deselect => "Deselect", "Deselect";
    Pin => "Pin", "Pin";
    Unpin => "Unpin", "Unpin";
    MicOn => "Mic on", "MicOn";
    MicOff => "Mic off", "MicOff";
    MenuOpen => "Menu open", "MenuOpen";
    MenuClose => "Menu close", "MenuClose";
    SidebarExpand => "Sidebar expand", "SidebarExpand";
    SidebarCollapse => "Sidebar collapse", "SidebarCollapse";
    Lift => "Lift", "Lift";
    Drop => "Drop", "Drop";
    Attach => "Attach", "Attach";
    PageTurn => "Page turn", "PageTurn";
    Undo => "Undo", "Undo";
    Saved => "Saved", "Saved";
    DownloadComplete => "Download complete", "DownloadComplete";
    CallConnected => "Call connected", "CallConnected";
    ParticipantJoined => "Participant joined", "ParticipantJoined";
    RecordingStarted => "Recording started", "RecordingStarted";
    RecordingStopped => "Recording stopped", "RecordingStopped";
    Unlocked => "Unlocked", "Unlocked";
    Reconnected => "Reconnected", "Reconnected";
    StatusPosted => "Status posted", "StatusPosted";
    Dismiss => "Dismiss", "Dismiss";
    Delete => "Delete", "Delete";
    Archive => "Archive", "Archive";
    Locked => "Locked", "Locked";
    Warning => "Warning", "Warning";
    Error => "Error", "Error";
    ParticipantLeft => "Participant left", "ParticipantLeft";
    CallEnded => "Call ended", "CallEnded";
    ConnectionLost => "Connection lost", "ConnectionLost";
}
use Cue::*;
const COUNT: usize = CUES.len();

#[derive(Clone, Copy)]
pub struct Level {
    pub on: bool,
    pub volume: u8,
}

impl Level {
    fn gain(self, cue: Cue, master: bool, gaming: bool, preview: bool) -> Option<f32> {
        let audible = preview || (self.on && (!gaming || cue == Receive));
        (master && audible && self.volume > 0).then_some(self.volume.min(100) as f32 / 100.0)
    }
}

#[derive(Clone)]
pub struct Sounds(Arc<Mutex<State>>);
struct State {
    enabled: bool,
    gaming: bool,
    levels: [Level; COUNT],
    last: [Option<Instant>; COUNT],
    voices: [Option<Voice>; 2],
    tail: Option<Voice>,
    stream: Option<(Speaker, Weak<()>)>,
    active: Instant,
}

struct Voice {
    cue: Cue,
    offset: usize,
    gain: f32,
}

impl Voice {
    fn mix(&mut self, out: &mut [i16]) -> bool {
        let data = &CUES[self.cue as usize].2[44..];
        for (sample, bytes) in out.iter_mut().zip(data[self.offset..].chunks_exact(2)) {
            let value = i16::from_le_bytes([bytes[0], bytes[1]]);
            *sample = sample.saturating_add((value as f32 * self.gain) as i16);
            self.offset += 2;
        }
        self.offset < data.len()
    }
}

impl State {
    fn ensure_stream(&mut self, owner: &Arc<Mutex<Self>>) {
        if self.stream.as_ref().is_some_and(|(_, alive)| alive.strong_count() > 0) { return; }
        // Failed device startups must not replay stale clicks when the device returns.
        if self.stream.is_some() {
            self.voices = [None, None];
            self.tail = None;
        }
        let weak = Arc::downgrade(owner);
        let token = Arc::new(());
        let alive = Arc::downgrade(&token);
        let speaker = Speaker::effects(move |out| {
            let Some(owner) = weak.upgrade() else { return false };
            let mut state = owner.lock().unwrap();
            // A stale callback must never consume audio from a replacement stream.
            if !state.stream.as_ref().is_some_and(|(_, id)| id.as_ptr() == Arc::as_ptr(&token)) {
                return false;
            }
            if !state.render(out) {
                state.stream = None;
                return false;
            }
            true
        }, |_| {});
        self.stream = Some((speaker, alive));
    }

    fn queue(&mut self, cue: Cue, gain: f32, preview: bool) -> bool {
        let i = cue as usize;
        let gap = match cue { Receive => 650, Send | Attach | Reaction => 110, _ => 45 };
        if !preview && self.last[i].is_some_and(|at| at.elapsed() < Duration::from_millis(gap)) { return false; }
        // A notification and a UI cue can coexist. Incidental feedback yields to a specific action.
        let slot = usize::from(cue == Receive);
        if !preview && slot == 0
            && let Some(current) = &self.voices[0]
            && self.last[current.cue as usize].is_some_and(|at| at.elapsed() < Duration::from_millis(45))
            && priority(current.cue) >= priority(cue) { return false; }
        let now = Instant::now();
        self.last[i] = Some(now);
        self.active = now;
        if let Some(old) = self.voices[slot].take().filter(|v| v.offset > 0) {
            self.tail = Some(old);
        }
        self.voices[slot] = Some(Voice { cue, offset: 0, gain });
        true
    }

    fn render(&mut self, out: &mut [i16]) -> bool {
        // Fade the outgoing cue for up to 3 ms to avoid a click on interruption.
        if let Some(mut tail) = self.tail.take() {
            let n = out.len().min(288);
            tail.mix(&mut out[..n]);
            for (i, frame) in out[..n].chunks_exact_mut(2).enumerate() {
                let gain = 1.0 - (2 * i + 2) as f32 / n as f32;
                for sample in frame { *sample = (*sample as f32 * gain) as i16; }
            }
        }
        if self.voices.iter().all(Option::is_none) {
            return self.active.elapsed() < Duration::from_millis(1500);
        }
        for voice in &mut self.voices {
            if let Some(v) = voice && !v.mix(out) { *voice = None; }
        }
        true
    }
}

impl Sounds {
    pub fn new(shell: &Shell, master: bool) -> Self {
        glass_kit::capture::automatic_game_mode(!shell.testing && shell.settings.read("auto gaming").unwrap_or(true));
        let levels = std::array::from_fn(|i| {
            let name = CUES[i].1;
            Level {
                on: shell.settings.read(&format!("effect {name}")).unwrap_or(true),
                volume: shell.settings.read(&format!("volume {name}")).unwrap_or(100u8).min(100),
            }
        });
        Self(Arc::new(Mutex::new(State {
            enabled: master && !shell.testing,
            gaming: shell.settings.read("gaming mode").unwrap_or(false),
            levels, last: [None; COUNT], voices: [None, None], tail: None, stream: None, active: Instant::now(),
        })))
    }

    pub fn master(&self, shell: &Shell, on: bool) {
        let mut s = self.0.lock().unwrap();
        s.enabled = on && !shell.testing;
        if !s.enabled { s.voices = [None, None]; s.tail = None; s.stream = None; s.last.fill(None); }
    }

    pub fn gaming(&self) -> bool { self.0.lock().unwrap().gaming }
    pub fn set_gaming(&self, shell: &mut Shell, on: bool) {
        self.0.lock().unwrap().gaming = on;
        shell.settings.set("gaming mode", on);
    }

    pub fn level(&self, cue: Cue) -> Level { self.0.lock().unwrap().levels[cue as usize] }
    pub fn adjust(&self, shell: &mut Shell, cue: Cue, level: Level) {
        let i = cue as usize;
        let name = CUES[i].1;
        let mut s = self.0.lock().unwrap();
        s.levels[i] = level;
        if !level.on || level.volume == 0 {
            for voice in &mut s.voices {
                if voice.as_ref().is_some_and(|v| v.cue == cue) { *voice = None; }
            }
        }
        drop(s);
        shell.settings.set(&format!("effect {name}"), level.on);
        shell.settings.set(&format!("volume {name}"), level.volume);
    }

    // Pointer down gives the endpoint time to wake before activation on release.
    pub fn warm(&self) {
        let mut s = self.0.lock().unwrap();
        if s.enabled && !s.gaming && !glass_kit::capture::gaming() {
            s.active = Instant::now();
            s.ensure_stream(&self.0);
        }
    }

    pub fn play(&self, cue: Cue) { self.start(cue, false); }
    pub fn preview(&self, cue: Cue) { self.start(cue, true); }

    fn start(&self, cue: Cue, preview: bool) {
        let mut s = self.0.lock().unwrap();
        let i = cue as usize;
        glass_kit::reel::cue(CUES[i].1, s.levels[i].volume as f32 / 100.0);
        let Some(gain) = s.levels[i].gain(cue, s.enabled, s.gaming || glass_kit::capture::gaming(), preview) else { return };
        s.ensure_stream(&self.0);
        s.queue(cue, gain, preview);
    }
}

fn priority(cue: Cue) -> u8 {
    match cue {
        Tap | MenuClose | Dismiss | Drop => 0,
        MenuOpen | PageTurn | Lift | SwitchOn | SwitchOff => 1,
        Send | Snap | Unsnap | Error | CallEnded | CallConnected => 3,
        _ => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn embedded_pcm_matches_speaker() {
        for (i, (cue, _, wav)) in CUES.iter().copied().enumerate() {
            assert_eq!(cue as usize, i);
            assert_eq!(&wav[8..16], b"WAVEfmt ");
            assert_eq!(&wav[20..28], &[1,0,2,0,128,187,0,0]);
            assert_eq!(&wav[32..40], b"\x04\0\x10\0data");
            assert_eq!(wav.len(), 44 + u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize);
            assert_eq!(wav.len() % 4, 0);
        }
    }

    #[test]
    fn output_mixes_alerts_and_retires_when_idle() {
        let mut state = State {
            enabled: true, gaming: false, levels: [Level { on: true, volume: 100 }; COUNT],
            last: [None; COUNT], voices: [None, None], tail: None, stream: None, active: Instant::now(),
        };
        assert!(state.queue(Tap, 1.0, false));
        assert!(state.queue(Snap, 1.0, false));
        assert!(!state.queue(Drop, 1.0, false));
        assert!(state.queue(Receive, 1.0, false));
        assert!(!state.queue(Receive, 1.0, false));
        let mut out = [0; 960];
        assert!(state.render(&mut out));
        assert!(out.iter().any(|&v| v != 0));
        assert!(state.voices.iter().all(|v| v.as_ref().unwrap().offset == 1920));
        for _ in 0..80 { state.render(&mut [0; 960]); }
        assert!(state.voices.iter().all(Option::is_none));
        state.active = Instant::now() - Duration::from_secs(2);
        assert!(!state.render(&mut out));
    }

    #[test]
    fn every_effect_has_an_early_attack() {
        for &(_, name, wav) in CUES {
            let peak = |bytes: &[u8]| bytes.chunks_exact(2)
                .map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs()).max().unwrap();
            let max = peak(&wav[44..]);
            assert!(max > 0 && peak(&wav[44..44 + 480 * 4]) >= max / 10, "{name}");
        }
    }

    #[test]
    fn mute_wins_and_gaming_keeps_incoming_alerts() {
        let mut l = Level { on: true, volume: 50 };
        for &(cue, _, _) in CUES {
            assert_eq!(l.gain(cue, false, false, true), None);
            assert_eq!(l.gain(cue, true, true, false), (cue == Receive).then_some(0.5));
        }
        l.on = false;
        assert_eq!(l.gain(Receive, true, false, false), None);
        assert_eq!(l.gain(Receive, true, true, true), Some(0.5));
        l.volume = 0;
        assert_eq!(l.gain(Receive, true, false, true), None);
    }
}
