//! Skin slap sound on every thrust.
//!
//! The game has no usable slap in its sound banks (the only sound path the mod knows is
//! `PlaySoundFrontend`, with no volume control), so the mod plays its own: a small `waveOut`
//! mixer on a background thread (44.1 kHz stereo), so slaps can overlap and be as loud as asked.
//!
//! * **Trigger:** `skeleton::detect_slap`, each time his pelvis bottoms out against hers on a
//!   vaginal/anal stage ([`trigger`]); it runs whatever the butt-physics setting is.
//! * **Sounds:** `slap*.wav` files in `mods\intimacy\sounds\` (any rate, 8/16/24/32-bit PCM or
//!   float, mono/stereo), picked at random. Stereo files keep their left/right image; mono files
//!   play centred. Without any, four built-in (centred) slaps are synthesized.
//! * **Loudness:** `[sound] slap_volume` in Mod Settings (`extra_switches.rs`) (0 = off; above 1.0 is louder
//!   still, soft-clipped). The stream sits in the game's own Windows mixer entry.
//!
//! The device is opened on the first slap and closed after a few seconds of silence.
// PengVIn (Linux) has no audio output yet, so the mixer is unused there.
#![cfg_attr(not(windows), allow(dead_code, unused_imports))]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

const RATE: u32 = 44_100;
/// Stereo frames per device buffer (~12 ms), and how many are queued (~46 ms of latency).
const BUF_SAMPLES: usize = 512;
const BUF_COUNT: usize = 4;
/// Close the device after this much silence.
const IDLE_CLOSE: Duration = Duration::from_secs(4);
/// Voices playing at once (extra slaps are dropped).
const MAX_VOICES: usize = 8;

struct Voice {
    clip: usize,
    pos: usize,
    gain: f32,
}

static VOICES: Mutex<Vec<Voice>> = Mutex::new(Vec::new());
static WAKE: Condvar = Condvar::new();
static THREAD_STARTED: AtomicBool = AtomicBool::new(false);
static LAST_CLIP: AtomicU32 = AtomicU32::new(u32::MAX);
static RNG: AtomicU32 = AtomicU32::new(0x9E37_79B9);
static CLIPS: OnceLock<Vec<Clip>> = OnceLock::new();

/// One stereo sample pair: `[left, right]`.
type Frame = [f32; 2];
/// A decoded slap at [`RATE`], as stereo frames.
type Clip = Vec<Frame>;
static PLAYED: AtomicU32 = AtomicU32::new(0);

/// Plays one slap. `strength` (0..1) is how hard the hips met; it shades the volume a little.
pub fn trigger(strength: f32) {
    let volume = crate::extra_switches::get().slap_volume;
    if volume <= 0.0 {
        return;
    }
    if !THREAD_STARTED.swap(true, Ordering::AcqRel)
        && let Err(e) = std::thread::Builder::new().name("visf-slap".into()).spawn(audio_thread)
    {
        tracing::warn!("intimacy[slap]: could not start the audio thread: {e}");
        return;
    }
    let r = next_rand();
    let clip_count = CLIPS.get().map_or(SYNTH_VARIANTS, Vec::len).max(1) as u32;
    let mut clip = r % clip_count;
    if clip_count > 1 && clip == LAST_CLIP.load(Ordering::Relaxed) {
        clip = (clip + 1) % clip_count;
    }
    LAST_CLIP.store(clip, Ordering::Relaxed);
    let gain = volume * (0.8 + 0.2 * strength.clamp(0.0, 1.0)) * (0.93 + 0.07 * ((r >> 8) & 0xFF) as f32 / 255.0);
    if let Ok(mut v) = VOICES.lock()
        && v.len() < MAX_VOICES
    {
        v.push(Voice { clip: clip as usize, pos: 0, gain });
    }
    WAKE.notify_one();
    let n = PLAYED.fetch_add(1, Ordering::Relaxed);
    if n == 0 || n.is_multiple_of(200) {
        tracing::info!("intimacy[slap]: slap #{} (volume {volume:.2}, strength {strength:.2})", n + 1);
    }
}

fn next_rand() -> u32 {
    let mut x = RNG.load(Ordering::Relaxed);
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    RNG.store(x, Ordering::Relaxed);
    x
}

// ---------------------------------------------------------------------------------------------
// Clips

const SYNTH_VARIANTS: usize = 4;

fn sounds_dir() -> Option<PathBuf> {
    Some(crate::pack::packs_dir()?.parent()?.join("sounds"))
}

fn load_clips() -> Vec<Clip> {
    let mut clips = Vec::new();
    if let Some(dir) = sounds_dir() {
        if let Ok(rd) = std::fs::read_dir(&dir) {
            let mut paths: Vec<PathBuf> = rd
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
                    name.starts_with("slap") && name.ends_with(".wav")
                })
                .collect();
            paths.sort();
            for p in paths {
                match load_wav(&p) {
                    Ok(c) if !c.is_empty() => clips.push(c),
                    Ok(_) => tracing::warn!("intimacy[slap]: {} is empty", p.display()),
                    Err(e) => tracing::warn!("intimacy[slap]: {}: {e}", p.display()),
                }
            }
        }
        if !clips.is_empty() {
            tracing::info!("intimacy[slap]: {} slap sound(s) from {}", clips.len(), dir.display());
            return clips;
        }
    }
    tracing::info!("intimacy[slap]: no slap*.wav in mods\\intimacy\\sounds; using the built-in slaps");
    (0..SYNTH_VARIANTS).map(synth_variant).collect()
}

fn synth_variant(i: usize) -> Clip {
    // (seed, body thump Hz, crack decay ms, wet tail level)
    const V: [(u32, f32, f32, f32); SYNTH_VARIANTS] =
        [(0x1234_5677, 135.0, 16.0, 0.20), (0x0BAD_F00D, 160.0, 12.0, 0.26), (0x2545_F491, 118.0, 20.0, 0.16), (0x7F4A_7C15, 150.0, 14.0, 0.30)];
    let (seed, hz, crack, wet) = V[i % SYNTH_VARIANTS];
    synth_slap(seed, hz, crack, wet)
}

/// A skin slap: a band-passed noise crack, a short wet tail and a low body thump (centred).
fn synth_slap(seed: u32, thump_hz: f32, crack_ms: f32, wet: f32) -> Clip {
    let rate = RATE as f32;
    let n = (rate * 0.18) as usize;
    let lp_a = 1.0 - (-2.0 * std::f32::consts::PI * 5_200.0 / rate).exp();
    let rc = 1.0 / (2.0 * std::f32::consts::PI * 650.0);
    let hp_a = rc / (rc + 1.0 / rate);
    let (mut rng, mut lp, mut hp, mut hp_in) = (seed | 1, 0.0f32, 0.0f32, 0.0f32);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / rate;
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        let noise = (rng as f32 / u32::MAX as f32) * 2.0 - 1.0;
        lp += lp_a * (noise - lp);
        hp = hp_a * (hp + lp - hp_in);
        hp_in = lp;
        let attack = (t / 0.0008).min(1.0);
        let crack = hp * (-t * 1000.0 / crack_ms).exp() * attack;
        let tail = hp * wet * (-t / 0.055).exp();
        let thump = (2.0 * std::f32::consts::PI * thump_hz * t).sin() * (-t / 0.024).exp() * 0.5 * attack;
        let s = crack + tail + thump;
        out.push([s, s]);
    }
    normalize(&mut out);
    out
}

/// Largest absolute sample over both channels.
fn peak(c: &[Frame]) -> f32 {
    c.iter().fold(0.0f32, |m, f| m.max(f[0].abs()).max(f[1].abs()))
}

/// Scales a clip so its louder channel peaks just under full scale (every clip equally loud;
/// both channels share one gain so the stereo balance is kept).
fn normalize(c: &mut [Frame]) {
    let peak = peak(c);
    if peak > 1e-6 {
        let k = 0.95 / peak;
        c.iter_mut().flatten().for_each(|x| *x *= k);
    }
}

/// Reads a WAV (PCM 8/16/24/32-bit or 32-bit float, any rate) as stereo frames at [`RATE`].
/// Mono is copied to both sides; stereo keeps left/right; with more channels the first two
/// (front left/right) are used.
fn load_wav(path: &Path) -> Result<Clip, String> {
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    let mut c = decode_wav(&b)?;
    normalize(&mut c);
    Ok(c)
}

fn decode_wav(b: &[u8]) -> Result<Clip, String> {
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err("not a WAV file".into());
    }
    let u16_at = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
    let u32_at = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let (mut fmt, mut data) = (None, None);
    let mut o = 12;
    while o + 8 <= b.len() {
        let id = &b[o..o + 4];
        let len = u32_at(o + 4) as usize;
        let body = o + 8;
        let end = body.saturating_add(len).min(b.len());
        if id == b"fmt " && len >= 16 && body + 16 <= b.len() {
            let mut tag = u16_at(body);
            if tag == 0xFFFE && len >= 26 {
                tag = u16_at(body + 24); // WAVE_FORMAT_EXTENSIBLE: sub-format's first two bytes
            }
            fmt = Some((tag, u16_at(body + 2), u32_at(body + 4), u16_at(body + 14)));
        } else if id == b"data" {
            data = Some(&b[body..end]);
        }
        o = body + len + (len & 1);
    }
    let (tag, channels, rate, bits) = fmt.ok_or("no fmt chunk")?;
    let data = data.ok_or("no data chunk")?;
    if channels == 0 || rate == 0 {
        return Err("bad format".into());
    }
    let bytes = usize::from(bits / 8);
    let frame = bytes * usize::from(channels);
    if frame == 0 {
        return Err(format!("{bits}-bit samples are not supported"));
    }
    let sample = |s: &[u8]| -> Option<f32> {
        Some(match (tag, bits) {
            (1, 8) => (f32::from(s[0]) - 128.0) / 128.0,
            (1, 16) => f32::from(i16::from_le_bytes([s[0], s[1]])) / 32_768.0,
            (1, 24) => (i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 8) as f32 / 8_388_608.0,
            (1, 32) => i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32 / 2_147_483_648.0,
            (3, 32) => f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
            _ => return None,
        })
    };
    let unsupported = || format!("format {tag} / {bits}-bit is not supported (use 16-bit PCM)");
    let mut frames = Vec::with_capacity(data.len() / frame);
    for f in data.chunks_exact(frame) {
        let left = sample(&f[..bytes]).ok_or_else(unsupported)?;
        let right = if channels >= 2 { sample(&f[bytes..2 * bytes]).ok_or_else(unsupported)? } else { left };
        frames.push([left, right]);
    }
    Ok(resample(&frames, rate))
}

/// Linear resample to [`RATE`], both channels together (slaps are short; this is plenty).
fn resample(src: &[Frame], from: u32) -> Clip {
    if from == RATE || src.len() < 2 {
        return src.to_vec();
    }
    let step = from as f64 / f64::from(RATE);
    let n = ((src.len() - 1) as f64 / step) as usize + 1;
    (0..n)
        .map(|i| {
            let x = i as f64 * step;
            let j = x as usize;
            let fr = (x - j as f64) as f32;
            let a = src[j];
            let b = src[(j + 1).min(src.len() - 1)];
            [a[0] + (b[0] - a[0]) * fr, a[1] + (b[1] - a[1]) * fr]
        })
        .collect()
}

/// Above 0.8 the signal bends smoothly toward 1.0 instead of clipping hard.
fn soft_clip(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.8 { x } else { x.signum() * (0.8 + 0.2 * ((a - 0.8) / 0.2).tanh()) }
}

/// Mixes the stereo voices into an interleaved stereo `out` (L R L R ...) and drops the finished
/// voices. Returns whether any played.
fn mix(clips: &[Clip], voices: &mut Vec<Voice>, out: &mut [i16]) -> bool {
    let mut acc = [[0.0f32; 2]; BUF_SAMPLES];
    let n = (out.len() / 2).min(BUF_SAMPLES);
    let any = !voices.is_empty();
    for v in voices.iter_mut() {
        if clips.is_empty() {
            break;
        }
        // The clip was picked before the clips were loaded (their count can differ).
        v.clip %= clips.len();
        let clip = &clips[v.clip];
        let remaining = clip.len().saturating_sub(v.pos).min(n);
        for (a, s) in acc[..remaining].iter_mut().zip(&clip[v.pos..v.pos + remaining]) {
            a[0] += s[0] * v.gain;
            a[1] += s[1] * v.gain;
        }
        v.pos = v.pos.saturating_add(remaining);
    }
    voices.retain(|v| clips.get(v.clip).is_some_and(|c| v.pos < c.len()));
    for (frame, a) in out[..n * 2].as_chunks_mut::<2>().0.iter_mut().zip(acc.iter()) {
        frame[0] = (soft_clip(a[0]) * 32_767.0) as i16; // left
        frame[1] = (soft_clip(a[1]) * 32_767.0) as i16; // right
    }
    any
}

// ---------------------------------------------------------------------------------------------
// Device

#[cfg(windows)]
fn audio_thread() {
    use windows_sys::Win32::Media::Audio::{
        CALLBACK_NULL, HWAVEOUT, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR, WHDR_DONE, waveOutClose,
        waveOutOpen, waveOutPrepareHeader, waveOutReset, waveOutUnprepareHeader, waveOutWrite,
    };

    #[repr(C, align(16))]
    struct Hdr(WAVEHDR);

    let clips = CLIPS.get_or_init(load_clips);
    let hdr_size = std::mem::size_of::<WAVEHDR>() as u32;
    loop {
        // Sleep until a slap is queued.
        {
            let Ok(mut v) = VOICES.lock() else { return };
            while v.is_empty() {
                v = match WAKE.wait(v) {
                    Ok(g) => g,
                    Err(_) => return,
                };
            }
        }

        // 16-bit stereo PCM: one frame = 2 channels x 2 bytes.
        let fmt = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 2,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * 4,
            nBlockAlign: 4,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut dev: HWAVEOUT = std::ptr::null_mut();
        let rc = unsafe { waveOutOpen(&mut dev, WAVE_MAPPER, &fmt, 0, 0, CALLBACK_NULL) };
        if rc != 0 {
            tracing::warn!("intimacy[slap]: waveOutOpen failed (MMRESULT {rc}); slaps dropped, retrying on the next one");
            if let Ok(mut v) = VOICES.lock() {
                v.clear();
            }
            std::thread::sleep(Duration::from_secs(1));
            continue;
        }

        // Each buffer holds BUF_SAMPLES stereo frames (interleaved L/R).
        let mut bufs: Vec<Box<[i16; BUF_SAMPLES * 2]>> =
            (0..BUF_COUNT).map(|_| Box::new([0i16; BUF_SAMPLES * 2])).collect();
        let mut hdrs: Vec<Box<Hdr>> = bufs
            .iter_mut()
            .map(|b| {
                let mut h = Box::new(Hdr(WAVEHDR::default()));
                h.0.lpData = b.as_mut_ptr().cast();
                h.0.dwBufferLength = (BUF_SAMPLES * 2 * std::mem::size_of::<i16>()) as u32;
                unsafe { waveOutPrepareHeader(dev, &mut h.0, hdr_size) };
                h
            })
            .collect();
        let mut queued = [false; BUF_COUNT];
        let mut last_sound = Instant::now();

        loop {
            let mut wrote = false;
            for i in 0..BUF_COUNT {
                let flags = unsafe { std::ptr::read_volatile(std::ptr::addr_of!(hdrs[i].0.dwFlags)) };
                if queued[i] && flags & WHDR_DONE == 0 {
                    continue;
                }
                let played = match VOICES.lock() {
                    Ok(mut v) => mix(clips, &mut v, &mut bufs[i][..]),
                    Err(_) => false,
                };
                if played {
                    last_sound = Instant::now();
                }
                let rc = unsafe { waveOutWrite(dev, &mut hdrs[i].0, hdr_size) };
                queued[i] = rc == 0;
                wrote = true;
            }
            if last_sound.elapsed() >= IDLE_CLOSE && VOICES.lock().is_ok_and(|v| v.is_empty()) {
                break;
            }
            if !wrote {
                std::thread::sleep(Duration::from_millis(2));
            }
        }

        unsafe {
            waveOutReset(dev);
            for h in &mut hdrs {
                waveOutUnprepareHeader(dev, &mut h.0, hdr_size);
            }
            waveOutClose(dev);
        }
        drop(hdrs);
        drop(bufs);
    }
}

#[cfg(not(windows))]
fn audio_thread() {
    tracing::info!("intimacy[slap]: no audio output on this platform");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synth_slaps_are_short_and_full_scale() {
        for i in 0..SYNTH_VARIANTS {
            let c = synth_variant(i);
            assert!(c.len() > 4_000 && c.len() < 10_000);
            assert!((peak(&c) - 0.95).abs() < 1e-3);
            assert!(c.iter().all(|f| f[0] == f[1]), "built-in slaps are centred");
            // Decays: the last 20 ms are far quieter than the peak.
            let tail = peak(&c[c.len() - 880..]);
            assert!(tail < 0.1, "variant {i} tail {tail}");
        }
    }

    /// A 16-bit PCM WAV at [`RATE`] with `channels` interleaved channels.
    fn wav_16(channels: u16, samples: &[i16]) -> Vec<u8> {
        let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let align = 2 * channels;
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&channels.to_le_bytes());
        w.extend_from_slice(&RATE.to_le_bytes());
        w.extend_from_slice(&(RATE * u32::from(align)).to_le_bytes());
        w.extend_from_slice(&align.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(data.len() as u32).to_le_bytes());
        w.extend_from_slice(&data);
        w
    }

    #[test]
    fn wav_16bit_stereo_keeps_left_and_right() {
        let m = decode_wav(&wav_16(2, &[16_384, 16_384, -32_768, 0, 0, 32_767])).unwrap();
        assert_eq!(m.len(), 3);
        assert!((m[0][0] - 0.5).abs() < 1e-4 && (m[0][1] - 0.5).abs() < 1e-4);
        assert!((m[1][0] + 1.0).abs() < 1e-4 && m[1][1].abs() < 1e-4);
        assert!(m[2][0].abs() < 1e-4 && (m[2][1] - 1.0).abs() < 1e-3);
    }

    #[test]
    fn wav_16bit_mono_plays_centred() {
        let m = decode_wav(&wav_16(1, &[16_384, -8_192])).unwrap();
        assert_eq!(m.len(), 2);
        assert!((m[0][0] - 0.5).abs() < 1e-4 && m[0][0] == m[0][1]);
        assert!((m[1][0] + 0.25).abs() < 1e-4 && m[1][0] == m[1][1]);
    }

    #[test]
    fn normalize_keeps_stereo_balance() {
        let mut c = vec![[0.5f32, 0.25], [-0.1, 0.05]];
        normalize(&mut c);
        assert!((c[0][0] - 0.95).abs() < 1e-5);
        assert!((c[0][1] - 0.475).abs() < 1e-5);
    }

    #[test]
    fn resample_halves_length_from_double_rate() {
        let src: Vec<Frame> = (0..1000).map(|i| [i as f32, -(i as f32)]).collect();
        let out = resample(&src, RATE * 2);
        assert_eq!(out.len(), 500);
        assert!((out[10][0] - 20.0).abs() < 1e-3);
        assert!((out[10][1] + 20.0).abs() < 1e-3);
    }

    #[test]
    fn mix_overlaps_voices_and_soft_clips() {
        let clips = vec![vec![[0.6f32, 0.2]; 600]];
        let mut voices = vec![Voice { clip: 0, pos: 0, gain: 1.0 }, Voice { clip: 0, pos: 0, gain: 1.0 }];
        let mut out = [0i16; BUF_SAMPLES * 2];
        assert!(mix(&clips, &mut voices, &mut out));
        // Left: 1.2 summed -> bent under full scale, not wrapped. Right: 0.4, untouched.
        assert!(out[0] > 26_000 && out[0] < 32_767);
        assert_eq!(out[1], (0.4f32 * 32_767.0) as i16);
        assert_eq!(voices.len(), 2);
        assert!(mix(&clips, &mut voices, &mut out));
        assert!(voices.is_empty(), "both voices finished");
        assert_eq!(out[BUF_SAMPLES * 2 - 1], 0);
    }
}
