//! Short UI cues. Only the embedded PCM data stays resident between sounds.
use glass_kit::{prelude::Shell, sound::Speaker};
use std::{sync::{Arc, Mutex}, time::{Duration, Instant}};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cue { Send, Receive, Open, Close, Snap, Unsnap, Reaction }

use Cue::*;
pub const CUES: [(Cue, &str, &[u8]); 7] = [
    (Send, "Send", include_bytes!("../../art/sounds/Liquid-Glass.wav")),
    (Receive, "Receive", include_bytes!("../../art/sounds/Receive.wav")),
    (Open, "Open chat", include_bytes!("../../art/sounds/Open.wav")),
    (Close, "Close chat", include_bytes!("../../art/sounds/Close.wav")),
    (Snap, "Snap", include_bytes!("../../art/sounds/Snap.wav")),
    (Unsnap, "Unsnap", include_bytes!("../../art/sounds/Unsnap.wav")),
    (Reaction, "Reaction", include_bytes!("../../art/sounds/Reaction.wav")),
];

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
    levels: [Level; 7],
    playing: [Option<(Instant, Speaker)>; 7],
}

impl Sounds {
    pub fn new(shell: &Shell, master: bool) -> Self {
        glass_kit::capture::automatic_game_mode(!shell.testing && shell.settings.read("auto gaming").unwrap_or(true));
        let levels = CUES.map(|(_, name, _)| Level {
            on: shell.settings.read(&format!("effect {name}")).unwrap_or(true),
            volume: shell.settings.read(&format!("volume {name}")).unwrap_or(100u8).min(100),
        });
        Self(Arc::new(Mutex::new(State {
            enabled: master && !shell.testing,
            gaming: shell.settings.read("gaming mode").unwrap_or(false),
            levels, playing: Default::default(),
        })))
    }

    pub fn master(&self, shell: &Shell, on: bool) {
        let mut s = self.0.lock().unwrap();
        s.enabled = on && !shell.testing;
        if !s.enabled { s.playing = Default::default(); }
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
        if !level.on || level.volume == 0 { s.playing[i] = None; }
        drop(s);
        shell.settings.set(&format!("effect {name}"), level.on);
        shell.settings.set(&format!("volume {name}"), level.volume);
    }

    pub fn play(&self, cue: Cue) { self.start(cue, false); }
    pub fn preview(&self, cue: Cue) { self.start(cue, true); }

    fn start(&self, cue: Cue, preview: bool) {
        let mut s = self.0.lock().unwrap();
        let i = cue as usize;
        let Some(gain) = s.levels[i].gain(cue, s.enabled, s.gaming || glass_kit::capture::gaming(), preview) else { return };
        // One voice per effect. Albums and grouped deliveries share a cue.
        let gap = if cue == Receive { 650 } else { 110 };
        if !preview && s.playing[i].as_ref().is_some_and(|(at, _)| at.elapsed() < Duration::from_millis(gap)) {
            return;
        }
        let mut data = CUES[i].2[44..].chunks_exact(2);
        let speaker = Speaker::start("", false, 48000, 2, move |out| {
            for sample in out {
                let Some(bytes) = data.next() else { return false };
                *sample = (i16::from_le_bytes([bytes[0], bytes[1]]) as f32 * gain) as i16;
            }
            data.len() > 0
        }, |_| {});
        s.playing[i] = Some((Instant::now(), speaker));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn embedded_pcm_matches_speaker() {
        for (i, (cue, _, wav)) in CUES.into_iter().enumerate() {
            assert_eq!(cue as usize, i);
            assert_eq!(&wav[8..16], b"WAVEfmt ");
            assert_eq!(&wav[20..28], &[1,0,2,0,128,187,0,0]);
            assert_eq!(&wav[32..40], b"\x04\0\x10\0data");
            assert_eq!(wav.len(), 44 + u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize);
            assert_eq!(wav.len() % 4, 0);
        }
    }

    #[test]
    fn mute_wins_and_gaming_keeps_incoming_alerts() {
        let mut l = Level { on: true, volume: 50 };
        for (cue, _, _) in CUES {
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
