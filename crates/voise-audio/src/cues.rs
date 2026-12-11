use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use voise_core::{DeviceInventory, VOISE_VIRTUAL_OUTPUT_ID, VoiseConfig};

pub const CUE_RATE: u32 = 48_000;
pub const TAIL_MS: usize = 200;

const MAX_WAV_BYTES: u64 = 8 * 1024 * 1024;
const MAX_CUE_SECONDS: usize = 5;
const TONE_MS: usize = 80;
const FADE_MS: usize = 10;
const TONE_LEVEL_DBFS: f32 = -18.0;
const HIGH_HZ: f64 = 880.0;
const LOW_HZ: f64 = 660.0;
const MUTED_FILE: &str = "mic_muted.wav";
const ACTIVATED_FILE: &str = "mic_activated.wav";
const WAVE_FORMAT_PCM: u16 = 1;
const WAVE_FORMAT_FLOAT: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WavError {
    NotRiff,
    MissingFormat,
    MissingData,
    Unsupported,
    Empty,
}

#[derive(Debug, Clone)]
pub struct MuteCues {
    muted: Arc<[f32]>,
    activated: Arc<[f32]>,
}

impl MuteCues {
    pub fn synthesized() -> Self {
        Self {
            muted: synthesize_cue(HIGH_HZ, LOW_HZ).into(),
            activated: synthesize_cue(LOW_HZ, HIGH_HZ).into(),
        }
    }

    pub fn load_from_dir(dir: Option<&Path>) -> Self {
        let fallback = Self::synthesized();
        let Some(dir) = dir else {
            return fallback;
        };
        let load = |name: &str| load_wav_file(&dir.join(name)).ok().map(Arc::<[f32]>::from);
        Self {
            muted: load(MUTED_FILE).unwrap_or(fallback.muted),
            activated: load(ACTIVATED_FILE).unwrap_or(fallback.activated),
        }
    }

    pub fn load() -> Self {
        Self::load_from_dir(teamspeak_sound_dir().as_deref())
    }

    pub fn select(&self, muted: bool) -> Arc<[f32]> {
        if muted {
            Arc::clone(&self.muted)
        } else {
            Arc::clone(&self.activated)
        }
    }
}

pub fn teamspeak_sound_dir() -> Option<PathBuf> {
    if !cfg!(target_os = "windows") {
        return None;
    }
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(
        PathBuf::from(base)
            .join("TeamSpeak 3 Client")
            .join("sound")
            .join("default"),
    )
}

pub fn cue_target(inventory: &DeviceInventory, config: &VoiseConfig) -> Option<String> {
    let monitor = inventory.resolve_monitor(config.monitor_device_id.as_deref())?;
    if monitor.id == VOISE_VIRTUAL_OUTPUT_ID
        || DeviceInventory::is_virtual_cable_render_name(&monitor.name)
    {
        return None;
    }
    let virtual_sink = inventory.resolve_virtual_sink(
        config.virtual_device_id.as_deref(),
        config.virtual_sink_explicit,
    );
    if virtual_sink.is_some_and(|sink| sink.id == monitor.id) {
        return None;
    }
    Some(monitor.id.clone())
}

pub fn synthesize_cue(first_hz: f64, second_hz: f64) -> Vec<f32> {
    let amplitude = 10.0_f32.powf(TONE_LEVEL_DBFS / 20.0);
    let rate = CUE_RATE as usize;
    let tone_len = rate * TONE_MS / 1000;
    let fade = (rate * FADE_MS / 1000).max(1);
    let mut out = Vec::with_capacity(tone_len * 2);
    for hz in [first_hz, second_hz] {
        for n in 0..tone_len {
            let fade_in = n as f32 / fade as f32;
            let fade_out = (tone_len - 1 - n) as f32 / fade as f32;
            let envelope = fade_in.min(fade_out).min(1.0);
            let phase = 2.0 * std::f64::consts::PI * hz * n as f64 / f64::from(CUE_RATE);
            out.push(phase.sin() as f32 * amplitude * envelope);
        }
    }
    out
}

pub fn resample_linear(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if input.is_empty() || from == 0 || to == 0 {
        return Vec::new();
    }
    if from == to {
        return input.to_vec();
    }
    let out_len =
        ((input.len() as u64 * u64::from(to) + u64::from(from) / 2) / u64::from(from)) as usize;
    let step = f64::from(from) / f64::from(to);
    let last = input.len() - 1;
    (0..out_len)
        .map(|i| {
            let pos = i as f64 * step;
            let idx = pos as usize;
            let frac = (pos - idx as f64) as f32;
            let a = input[idx.min(last)];
            let b = input[(idx + 1).min(last)];
            a + (b - a) * frac
        })
        .collect()
}

pub fn prepare_playback(cue: &[f32], rate: u32, channels: usize, gain: f32) -> Vec<f32> {
    let ch = channels.max(1);
    let gain = if gain.is_finite() {
        gain.clamp(0.0, 4.0)
    } else {
        0.0
    };
    let resampled = resample_linear(cue, CUE_RATE, rate);
    let tail_frames = rate as usize * TAIL_MS / 1000;
    let mut out = Vec::with_capacity((resampled.len() + tail_frames) * ch);
    for &sample in &resampled {
        let value = sample * gain;
        for _ in 0..ch {
            out.push(value);
        }
    }
    out.resize(out.len() + tail_frames * ch, 0.0);
    out
}

pub fn load_wav_file(path: &Path) -> Result<Vec<f32>, WavError> {
    let meta = fs::metadata(path).map_err(|_| WavError::NotRiff)?;
    if meta.len() > MAX_WAV_BYTES {
        return Err(WavError::Unsupported);
    }
    let bytes = fs::read(path).map_err(|_| WavError::NotRiff)?;
    parse_wav(&bytes)
}

struct WavFormat {
    tag: u16,
    channels: usize,
    rate: u32,
    bits: u16,
}

fn read_u16(bytes: &[u8], at: usize) -> Option<u16> {
    let slice = bytes.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32(bytes: &[u8], at: usize) -> Option<u32> {
    let slice = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn parse_format(body: &[u8]) -> Result<WavFormat, WavError> {
    let mut tag = read_u16(body, 0).ok_or(WavError::MissingFormat)?;
    let channels = usize::from(read_u16(body, 2).ok_or(WavError::MissingFormat)?);
    let rate = read_u32(body, 4).ok_or(WavError::MissingFormat)?;
    let bits = read_u16(body, 14).ok_or(WavError::MissingFormat)?;
    if tag == WAVE_FORMAT_EXTENSIBLE
        && let Some(sub) = read_u16(body, 24)
    {
        tag = sub;
    }
    if channels == 0 || rate == 0 {
        return Err(WavError::MissingFormat);
    }
    Ok(WavFormat {
        tag,
        channels,
        rate,
        bits,
    })
}

fn decode_sample(tag: u16, bytes: &[u8]) -> f32 {
    match (tag, bytes.len()) {
        (WAVE_FORMAT_PCM, 2) => f32::from(i16::from_le_bytes([bytes[0], bytes[1]])) / 32768.0,
        (WAVE_FORMAT_FLOAT, 4) => {
            let value = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            if value.is_finite() { value } else { 0.0 }
        }
        _ => 0.0,
    }
}

pub fn parse_wav(bytes: &[u8]) -> Result<Vec<f32>, WavError> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(WavError::NotRiff);
    }
    let mut pos = 12_usize;
    let mut format: Option<WavFormat> = None;
    let mut data: Option<&[u8]> = None;
    while bytes.len().saturating_sub(pos) >= 8 {
        let id = &bytes[pos..pos + 4];
        let size = read_u32(bytes, pos + 4).ok_or(WavError::NotRiff)? as usize;
        let start = pos + 8;
        let end = start.saturating_add(size).min(bytes.len());
        let body = &bytes[start..end];
        if id == b"fmt " {
            format = Some(parse_format(body)?);
        } else if id == b"data" {
            data = Some(body);
        }
        if format.is_some() && data.is_some() {
            break;
        }
        pos = start.saturating_add(size).saturating_add(size & 1);
    }
    let format = format.ok_or(WavError::MissingFormat)?;
    let data = data.ok_or(WavError::MissingData)?;

    let supported = matches!(
        (format.tag, format.bits),
        (WAVE_FORMAT_PCM, 16) | (WAVE_FORMAT_FLOAT, 32)
    );
    if !supported {
        return Err(WavError::Unsupported);
    }
    let bytes_per_sample = usize::from(format.bits / 8);
    let frame_bytes = bytes_per_sample * format.channels;
    let mut mono: Vec<f32> = data
        .chunks_exact(frame_bytes)
        .map(|frame| {
            let sum: f32 = frame
                .chunks_exact(bytes_per_sample)
                .map(|sample| decode_sample(format.tag, sample))
                .sum();
            (sum / format.channels as f32).clamp(-1.0, 1.0)
        })
        .collect();
    if mono.is_empty() {
        return Err(WavError::Empty);
    }
    mono = resample_linear(&mono, format.rate, CUE_RATE);
    mono.truncate(MAX_CUE_SECONDS * CUE_RATE as usize);
    if mono.is_empty() {
        return Err(WavError::Empty);
    }
    Ok(mono)
}

#[cfg(test)]
mod tests {
    use super::*;
    use voise_core::{AudioDeviceInfo, DeviceKind};

    fn wav_bytes(tag: u16, channels: u16, rate: u32, bits: u16, data: &[u8]) -> Vec<u8> {
        let block = channels * bits / 8;
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16_u32.to_le_bytes());
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&(rate * u32::from(block)).to_le_bytes());
        out.extend_from_slice(&block.to_le_bytes());
        out.extend_from_slice(&bits.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        out
    }

    fn pcm16_stereo(frames: usize, left: i16, right: i16) -> Vec<u8> {
        let mut data = Vec::with_capacity(frames * 4);
        for _ in 0..frames {
            data.extend_from_slice(&left.to_le_bytes());
            data.extend_from_slice(&right.to_le_bytes());
        }
        data
    }

    fn device(id: &str, name: &str, is_default: bool) -> AudioDeviceInfo {
        AudioDeviceInfo {
            id: id.into(),
            name: name.into(),
            kind: DeviceKind::Render,
            sample_rate: 48_000,
            channels: 2,
            is_default,
        }
    }

    fn inventory() -> DeviceInventory {
        DeviceInventory {
            capture: Vec::new(),
            render: vec![
                device("headphones", "Headphones (Realtek(R) Audio)", true),
                device("cable-in", "CABLE Input (VB-Audio Virtual Cable)", false),
            ],
        }
    }

    fn zero_crossings(samples: &[f32]) -> usize {
        samples
            .windows(2)
            .filter(|pair| (pair[0] < 0.0) != (pair[1] < 0.0))
            .count()
    }

    #[test]
    fn pcm16_stereo_44100_becomes_48k_mono_with_level_preserved() {
        let bytes = wav_bytes(1, 2, 44_100, 16, &pcm16_stereo(44_100, 16_384, 16_384));
        let mono = parse_wav(&bytes).expect("parse");
        assert_eq!(mono.len(), 48_000);
        assert!(mono.iter().all(|s| (s - 0.5).abs() < 1e-4));

        let bytes = wav_bytes(1, 2, 44_100, 16, &pcm16_stereo(4_410, 16_384, 0));
        let mono = parse_wav(&bytes).expect("parse");
        assert_eq!(mono.len(), 4_800);
        assert!(mono.iter().all(|s| (s - 0.25).abs() < 1e-4));
    }

    #[test]
    fn float32_mono_48k_passes_through_unchanged() {
        let mut data = Vec::new();
        for n in 0..100 {
            data.extend_from_slice(&(n as f32 / 200.0).to_le_bytes());
        }
        let bytes = wav_bytes(3, 1, 48_000, 32, &data);
        let mono = parse_wav(&bytes).expect("parse");
        assert_eq!(mono.len(), 100);
        assert!((mono[40] - 0.2).abs() < 1e-6);
    }

    #[test]
    fn odd_sized_chunks_before_data_are_skipped_with_padding() {
        let plain = wav_bytes(1, 1, 48_000, 16, &[0x00, 0x40, 0x00, 0x40]);
        let mut bytes = plain[..12].to_vec();
        bytes.extend_from_slice(b"LIST");
        bytes.extend_from_slice(&3_u32.to_le_bytes());
        bytes.extend_from_slice(&[1, 2, 3, 0]);
        bytes.extend_from_slice(&plain[12..]);
        let mono = parse_wav(&bytes).expect("parse");
        assert_eq!(mono.len(), 2);
        assert!((mono[0] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn invalid_or_unsupported_files_are_rejected() {
        assert_eq!(parse_wav(b"not a wav file at all"), Err(WavError::NotRiff));
        let eight_bit = wav_bytes(1, 1, 48_000, 8, &[128; 16]);
        assert_eq!(parse_wav(&eight_bit), Err(WavError::Unsupported));
        let empty = wav_bytes(1, 1, 48_000, 16, &[]);
        assert_eq!(parse_wav(&empty), Err(WavError::Empty));
        let mut no_data = wav_bytes(1, 1, 48_000, 16, &[0, 0]);
        no_data.truncate(36);
        assert_eq!(parse_wav(&no_data), Err(WavError::MissingData));
    }

    #[test]
    fn synthesized_cues_have_expected_length_level_and_direction() {
        let cues = MuteCues::synthesized();
        let muted = cues.select(true);
        let activated = cues.select(false);
        assert_eq!(muted.len(), 7_680);
        assert_eq!(activated.len(), 7_680);

        let target = 10.0_f32.powf(-18.0 / 20.0);
        let peak = muted.iter().fold(0.0_f32, |m, s| m.max(s.abs()));
        assert!(peak <= target * 1.001);
        assert!(peak >= target * 0.95);
        assert!(muted[0].abs() < 0.01 * target);
        assert!(muted[7_679].abs() < 0.05 * target);

        let half = 3_840;
        assert!(zero_crossings(&muted[..half]) > zero_crossings(&activated[..half]));
        assert!(zero_crossings(&muted[half..]) < zero_crossings(&activated[half..]));
    }

    #[test]
    fn missing_or_broken_files_fall_back_to_synthesized_cues() {
        let none = MuteCues::load_from_dir(None);
        assert_eq!(none.select(true).len(), 7_680);

        let dir = std::env::temp_dir().join(format!("voise_cues_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        let good = wav_bytes(1, 1, 48_000, 16, &16_384_i16.to_le_bytes().repeat(100));
        fs::write(dir.join(MUTED_FILE), good).expect("write muted");
        fs::write(dir.join(ACTIVATED_FILE), b"garbage").expect("write activated");

        let cues = MuteCues::load_from_dir(Some(&dir));
        let muted = cues.select(true);
        assert_eq!(muted.len(), 100);
        assert!((muted[0] - 0.5).abs() < 1e-6);
        assert_eq!(cues.select(false).len(), 7_680);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn playback_contains_the_cue_exactly_once_followed_by_silence() {
        let cue = MuteCues::synthesized().select(true);
        let out = prepare_playback(&cue, 48_000, 2, 1.0);
        let tail_frames = 48_000 * TAIL_MS / 1000;
        assert_eq!(out.len(), (cue.len() + tail_frames) * 2);
        for (frame, sample) in cue.iter().enumerate() {
            assert_eq!(out[frame * 2], *sample);
            assert_eq!(out[frame * 2 + 1], *sample);
        }
        assert!(out[cue.len() * 2..].iter().all(|s| *s == 0.0));
        let cue_energy: f32 = cue.iter().map(|s| s * s).sum();
        let out_energy: f32 = out.iter().map(|s| s * s).sum();
        assert!((out_energy - 2.0 * cue_energy).abs() <= 1e-4 * cue_energy.max(1.0));
    }

    #[test]
    fn playback_follows_device_rate_channels_and_volume() {
        let cue = MuteCues::synthesized().select(false);
        let full = prepare_playback(&cue, 44_100, 2, 1.0);
        let half = prepare_playback(&cue, 44_100, 2, 0.5);
        let silent = prepare_playback(&cue, 44_100, 2, 0.0);
        assert_eq!(full.len(), half.len());
        let expected_frames = (cue.len() as u64 * 44_100 + 24_000) / 48_000;
        let tail_frames = 44_100 * TAIL_MS as u64 / 1000;
        assert_eq!(full.len() as u64, (expected_frames + tail_frames) * 2);
        let peak = |buf: &[f32]| buf.iter().fold(0.0_f32, |m, s| m.max(s.abs()));
        assert!((peak(&half) - peak(&full) * 0.5).abs() < 1e-6);
        assert_eq!(peak(&silent), 0.0);
        let nan_gain = prepare_playback(&cue, 48_000, 1, f32::NAN);
        assert_eq!(peak(&nan_gain), 0.0);
    }

    #[test]
    fn cue_target_is_the_headphones_and_never_the_virtual_mic() {
        let inv = inventory();
        let mut config = VoiseConfig::default();
        assert_eq!(cue_target(&inv, &config).as_deref(), Some("headphones"));

        config.virtual_device_id = Some("cable-in".into());
        config.virtual_sink_explicit = true;
        assert_eq!(cue_target(&inv, &config).as_deref(), Some("headphones"));

        config.monitor_device_id = Some("cable-in".into());
        assert_eq!(cue_target(&inv, &config), None);

        config.monitor_device_id = Some("missing".into());
        assert_eq!(cue_target(&inv, &config), None);

        let linux_like = DeviceInventory {
            capture: Vec::new(),
            render: vec![device(VOISE_VIRTUAL_OUTPUT_ID, "Speakers", true)],
        };
        let config = VoiseConfig {
            monitor_device_id: Some(VOISE_VIRTUAL_OUTPUT_ID.into()),
            ..VoiseConfig::default()
        };
        assert_eq!(cue_target(&linux_like, &config), None);
    }
}
