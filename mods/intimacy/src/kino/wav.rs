//! WAV reading, `<prefix>*.wav` clip sets and a one-voice player for `suck.rs` / `butt_smack.rs`.
//!
//! Files are decoded once to 16-bit PCM (8/16/24/32-bit PCM or 32-bit float, any rate, mono or
//! stereo). Playback is `PlaySoundW(SND_MEMORY | SND_ASYNC)`: one sound at a time, which is what
//! the oral sounds want, and nothing else in the mod uses it (the slaps have their own mixer).
//! The volume is applied to the samples before each play.
#![cfg_attr(not(windows), allow(dead_code))]

use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Clip {
    pub rate: u32,
    pub channels: u16,
    pub samples: Vec<i16>,
}

impl Clip {
    pub fn duration_ms(&self) -> u64 {
        let frames = self.samples.len() as u64 / u64::from(self.channels.max(1));
        frames * 1000 / u64::from(self.rate.max(1))
    }
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

pub(super) fn decode(b: &[u8]) -> Result<Clip, String> {
    if b.get(0..4) != Some(b"RIFF") || b.get(8..12) != Some(b"WAVE") {
        return Err("not a RIFF/WAVE file".into());
    }
    let (mut fmt, mut data) = (None, None);
    let mut at = 12;
    while at + 8 <= b.len() {
        let id = &b[at..at + 4];
        let len = u32_at(b, at + 4).ok_or("bad chunk")? as usize;
        let body = at + 8;
        let end = body.saturating_add(len).min(b.len());
        match id {
            b"fmt " => fmt = Some(&b[body..end]),
            b"data" => data = Some(&b[body..end]),
            _ => {}
        }
        at = body + len + (len & 1);
    }
    let fmt = fmt.ok_or("no fmt chunk")?;
    let data = data.ok_or("no data chunk")?;
    let mut tag = u16_at(fmt, 0).ok_or("short fmt")?;
    let channels = u16_at(fmt, 2).ok_or("short fmt")?;
    let rate = u32_at(fmt, 4).ok_or("short fmt")?;
    let bits = u16_at(fmt, 14).ok_or("short fmt")?;
    if tag == 0xFFFE {
        // WAVE_FORMAT_EXTENSIBLE: the real tag is the first two bytes of the sub-format GUID.
        tag = u16_at(fmt, 24).ok_or("short extensible fmt")?;
    }
    if !(1..=2).contains(&channels) || rate == 0 {
        return Err(format!("{channels} channel(s) at {rate} Hz not supported"));
    }
    let samples: Vec<i16> = match (tag, bits) {
        (1, 8) => data.iter().map(|&v| (i16::from(v) - 128) << 8).collect(),
        (1, 16) => data.as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c)).collect(),
        (1, 24) => data.as_chunks::<3>().0.iter().map(|c| i16::from_le_bytes([c[1], c[2]])).collect(),
        (1, 32) => data.as_chunks::<4>().0.iter().map(|c| i16::from_le_bytes([c[2], c[3]])).collect(),
        (3, 32) => data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| (f32::from_le_bytes(*c).clamp(-1.0, 1.0) * 32767.0) as i16)
            .collect(),
        _ => return Err(format!("format {tag} at {bits} bits not supported")),
    };
    Ok(Clip { rate, channels, samples })
}

/// A complete 16-bit PCM WAV file of `clip` at `volume` (clipped at full scale).
pub(super) fn encode(clip: &Clip, volume: f32) -> Vec<u8> {
    let data_len = clip.samples.len() * 2;
    let block = clip.channels * 2;
    let mut out = Vec::with_capacity(44 + data_len);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&clip.channels.to_le_bytes());
    out.extend_from_slice(&clip.rate.to_le_bytes());
    out.extend_from_slice(&(clip.rate * u32::from(block)).to_le_bytes());
    out.extend_from_slice(&block.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_len as u32).to_le_bytes());
    for &s in &clip.samples {
        let v = (f32::from(s) * volume).clamp(-32768.0, 32767.0) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn sounds_dir() -> Option<PathBuf> {
    Some(crate::pack::packs_dir()?.parent()?.join("sounds"))
}

/// Every `<prefix>*.wav` in `mods\intimacy\sounds\`, A to Z (bad files are logged and skipped).
pub(super) fn load_prefixed(prefix: &str, tag: &str) -> Vec<Clip> {
    let Some(dir) = sounds_dir() else { return Vec::new() };
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
                    n.starts_with(prefix) && n.ends_with(".wav")
                })
                .collect()
        })
        .unwrap_or_default();
    paths.sort();
    let mut clips = Vec::new();
    for p in paths {
        match std::fs::read(&p).map_err(|e| e.to_string()).and_then(|b| decode(&b)) {
            Ok(c) if !c.samples.is_empty() => clips.push(c),
            Ok(_) => tracing::warn!("intimacy[kino {tag}]: {} is empty", p.display()),
            Err(e) => tracing::warn!("intimacy[kino {tag}]: {}: {e}", p.display()),
        }
    }
    tracing::info!("intimacy[kino {tag}]: {} {prefix}*.wav sound(s) from {}", clips.len(), dir.display());
    clips
}

/// A clip set loaded on first use, picked at random with no repeat in a row.
pub(super) struct ClipSet {
    prefix: &'static str,
    tag: &'static str,
    clips: Option<Vec<Clip>>,
    last: usize,
    rng: u32,
}

impl ClipSet {
    pub const fn new(prefix: &'static str, tag: &'static str) -> Self {
        Self { prefix, tag, clips: None, last: usize::MAX, rng: 0x9E37_79B9 }
    }

    pub fn pick(&mut self) -> Option<&Clip> {
        let clips = self.clips.get_or_insert_with(|| load_prefixed(self.prefix, self.tag));
        let count = clips.len();
        if count == 0 {
            return None;
        }
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        let mut i = self.rng as usize % count;
        if count > 1 && i == self.last {
            i = (i + 1) % count;
        }
        self.last = i;
        clips.get(i)
    }
}

/// The bytes being played; kept alive until the next play (PlaySound reads them as it goes).
static PLAYING: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// Starts `clip` at `volume`. The caller waits `clip.duration_ms()` before the next one.
pub(super) fn play(clip: &Clip, volume: f32) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
        let Ok(mut buf) = PLAYING.lock() else { return };
        // Stop the old one before its bytes are replaced (it has ended by now in normal use).
        unsafe { PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0) };
        *buf = encode(clip, volume);
        unsafe { PlaySoundW(buf.as_ptr().cast(), std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
    }
    #[cfg(not(windows))]
    let _ = (clip, volume);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_then_decode_round_trips() {
        let clip = Clip { rate: 22_050, channels: 2, samples: vec![0, 1000, -1000, 32767, -32768, 5] };
        assert_eq!(decode(&encode(&clip, 1.0)).unwrap(), clip);
        let loud = decode(&encode(&clip, 2.0)).unwrap();
        assert_eq!(loud.samples[1], 2000);
        assert_eq!(loud.samples[3], 32767);
    }

    #[test]
    fn duration_counts_frames() {
        let clip = Clip { rate: 1000, channels: 2, samples: vec![0; 3000] };
        assert_eq!(clip.duration_ms(), 1500);
    }

    #[test]
    fn junk_is_refused() {
        assert!(decode(b"not a wav").is_err());
    }
}
