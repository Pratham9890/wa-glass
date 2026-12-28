//! Voice messages as files: Opus in an Ogg file, read and written.

use std::path::Path;

use opus::{Application, Bitrate, Channels, Decoder, Encoder};

/// Voice is kept in memory at this many samples a second.
pub const RATE: u32 = 24_000;
/// What a microphone is asked for when a voice message is made.
pub const MIC_RATE: u32 = 48_000;
/// Samples of one packet at [`MIC_RATE`], 20 milliseconds.
const PACKET: usize = 960;
/// Nobody speaks longer than this in one message.
const LONGEST: usize = RATE as usize * 3600 * 3;

fn crc(data: &[u8]) -> u32 {
    data.iter().fold(0u32, |mut c, b| {
        c ^= (*b as u32) << 24;
        for _ in 0..8 {
            c = if c & 0x8000_0000 != 0 { (c << 1) ^ 0x04c1_1db7 } else { c << 1 };
        }
        c
    })
}

/// Writes a voice message while it is being spoken.
pub struct Writer {
    encoder: Encoder,
    out: Vec<u8>,
    rest: Vec<i16>,
    packets: Vec<Vec<u8>>,
    page: u32,
    serial: u32,
    /// Samples so far, at 48 kHz as Ogg counts them.
    count: u64,
    skip: u64,
}

impl Writer {
    pub fn new() -> Result<Self, String> {
        let mut encoder = Encoder::new(MIC_RATE, Channels::Mono, Application::Voip).map_err(|e| e.to_string())?;
        encoder.set_bitrate(Bitrate::Bits(28_000)).map_err(|e| e.to_string())?;
        let skip = encoder.get_lookahead().unwrap_or(312).max(0) as u64;
        let serial = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.subsec_nanos() ^ d.as_secs() as u32);
        let mut w = Self { encoder, out: Vec::new(), rest: Vec::new(), packets: Vec::new(), page: 0, serial, count: 0, skip };
        let mut head = b"OpusHead\x01\x01".to_vec();
        head.extend((skip as u16).to_le_bytes());
        head.extend(MIC_RATE.to_le_bytes());
        head.extend([0, 0, 0]);
        w.write_page(&[head], 0, 2);
        let mut tags = b"OpusTags".to_vec();
        tags.extend(4u32.to_le_bytes());
        tags.extend(b"opus");
        tags.extend(0u32.to_le_bytes());
        w.write_page(&[tags], 0, 0);
        Ok(w)
    }

    fn write_page(&mut self, packets: &[Vec<u8>], count: u64, kind: u8) {
        let mut page = b"OggS\0".to_vec();
        page.push(kind);
        page.extend(count.to_le_bytes());
        page.extend(self.serial.to_le_bytes());
        page.extend(self.page.to_le_bytes());
        page.extend([0; 4]);
        let laces: Vec<u8> = packets.iter().flat_map(|p| std::iter::repeat_n(255, p.len() / 255).chain([(p.len() % 255) as u8])).collect();
        page.push(laces.len() as u8);
        page.extend(laces);
        packets.iter().for_each(|p| page.extend(p));
        let sum = crc(&page);
        page[22..26].copy_from_slice(&sum.to_le_bytes());
        self.out.extend(page);
        self.page += 1;
    }

    /// More of it, one channel at [`MIC_RATE`].
    pub fn add(&mut self, samples: &[i16]) -> Result<(), String> {
        self.rest.extend(samples);
        while self.rest.len() >= PACKET {
            let part: Vec<i16> = self.rest.drain(..PACKET).collect();
            self.packets.push(self.encoder.encode_vec(&part, 1200).map_err(|e| e.to_string())?);
            self.count += PACKET as u64;
            if self.packets.len() == 50 {
                let all = std::mem::take(&mut self.packets);
                let count = self.count;
                self.write_page(&all, count, 0);
            }
        }
        Ok(())
    }

    /// The whole file.
    pub fn end(mut self) -> Result<Vec<u8>, String> {
        // What is left, and as much silence as the coder is behind.
        let spoken = self.count + self.rest.len() as u64;
        let need = (self.rest.len() + self.skip as usize).next_multiple_of(PACKET) - self.rest.len();
        self.add(&vec![0; need])?;
        let all = std::mem::take(&mut self.packets);
        self.write_page(&all, spoken + self.skip, 4);
        Ok(self.out)
    }
}

/// The packets in an Ogg file, and how long it says it is.
fn packets(data: &[u8]) -> Option<(Vec<Vec<u8>>, u64)> {
    let (mut out, mut open, mut count, mut at) = (Vec::new(), Vec::new(), 0u64, 0usize);
    let mut serial = None;
    while let Some(head) = data.get(at..at + 27) {
        if &head[..4] != b"OggS" {
            // Something broken in between: on to the next page.
            match data[at + 1..].windows(4).position(|w| w == b"OggS") {
                Some(n) => at += 1 + n,
                None => break,
            }
            continue;
        }
        let number = u32::from_le_bytes(head[14..18].try_into().ok()?);
        let Some(laces) = data.get(at + 27..at + 27 + head[26] as usize) else { break };
        let mut p = at + 27 + laces.len();
        let mine = *serial.get_or_insert(number) == number;
        for l in laces {
            let Some(part) = data.get(p..p + *l as usize) else { return Some((out, count)) };
            p += *l as usize;
            if mine {
                open.extend_from_slice(part);
                if *l < 255 {
                    out.push(std::mem::take(&mut open));
                }
            }
        }
        let c = u64::from_le_bytes(head[6..14].try_into().ok()?);
        if mine && c != u64::MAX {
            count = c;
        }
        at = p;
    }
    Some((out, count))
}

/// The sound in an Ogg file with Opus: one channel at [`RATE`].
pub fn read(data: &[u8]) -> Result<Vec<i16>, String> {
    let bad = || "This voice message can't be read".to_string();
    let (all, count) = packets(data).ok_or_else(bad)?;
    let head = all.first().filter(|h| h.starts_with(b"OpusHead") && h.len() >= 19).ok_or_else(bad)?;
    let skip = u16::from_le_bytes([head[10], head[11]]) as u64;
    let mut decoder = Decoder::new(RATE, Channels::Mono).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    let mut part = vec![0i16; RATE as usize * 120 / 1000];
    for p in all.iter().skip(2) {
        // A packet that is broken is a short silence.
        let n = decoder.decode(p, &mut part, false).or_else(|_| decoder.decode(&[], &mut part[..RATE as usize / 50], false)).unwrap_or(0);
        out.extend_from_slice(&part[..n]);
        if out.len() > LONGEST {
            break;
        }
    }
    let per = 48_000 / RATE as u64;
    out.drain(..((skip / per) as usize).min(out.len()));
    if count > skip {
        out.truncate(((count - skip) / per) as usize);
    }
    if out.is_empty() { Err(bad()) } else { Ok(out) }
}

pub fn read_file(file: &Path) -> Result<Vec<i16>, String> {
    read(&std::fs::read(file).map_err(|_| "This voice message can't be read".to_string())?)
}

/// How loud a sound is over its length, in `count` steps from 0 to 100.
pub fn wave(samples: &[i16], count: usize) -> Vec<u8> {
    let part = samples.len() as f32 / count as f32;
    let loud: Vec<f32> = (0..count)
        .map(|n| {
            let (a, b) = ((n as f32 * part) as usize, (((n + 1) as f32 * part) as usize).min(samples.len()));
            let s = &samples[a.min(b)..b];
            (s.iter().map(|v| (*v as f32).powi(2)).sum::<f32>() / s.len().max(1) as f32).sqrt()
        })
        .collect();
    let most = loud.iter().copied().fold(400.0, f32::max);
    loud.iter().map(|v| (100.0 * (v / most).powf(0.7)) as u8).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(seconds: f32) -> Vec<i16> {
        (0..(MIC_RATE as f32 * seconds) as usize).map(|i| ((i as f32 * 440.0 * std::f32::consts::TAU / MIC_RATE as f32).sin() * 12_000.0) as i16).collect()
    }

    #[test]
    fn written_and_read_again() {
        for long in [0.013, 0.5, 2.37] {
            let mut w = Writer::new().unwrap();
            for part in tone(long).chunks(777) {
                w.add(part).unwrap();
            }
            let file = w.end().unwrap();
            let back = read(&file).unwrap();
            assert!((back.len() as f32 / RATE as f32 - long).abs() < 0.002, "{long}: {}", back.len());
            if long > 0.1 {
                let mid = &back[back.len() / 3..back.len() / 3 + 2400];
                let turns = mid.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count();
                assert!((42..=46).contains(&turns), "440 Hz in a tenth of a second: {turns}");
            }
        }
    }

    #[test]
    fn broken_files_say_so() {
        assert!(read(b"").is_err());
        assert!(read(b"nothing of this kind at all, only words").is_err());
        let mut w = Writer::new().unwrap();
        w.add(&tone(1.5)).unwrap();
        let file = w.end().unwrap();
        // Cut off, or with rubbish in it, it still says something.
        assert!(read(&file[..file.len() * 2 / 3]).is_ok());
        let mut bad = file.clone();
        bad[400..460].fill(0x55);
        let _ = read(&bad);
    }

    #[test]
    fn a_wave_shows_what_is_loud() {
        let mut s = vec![0i16; 1000];
        s.extend(vec![9000i16; 1000]);
        let w = wave(&s, 10);
        assert_eq!((w.len(), w[0], w[9]), (10, 0, 100));
        assert_eq!(wave(&[], 4), [0; 4]);
    }
}
