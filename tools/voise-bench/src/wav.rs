use std::fs;
use std::path::Path;

pub struct Wav {
    pub sample_rate: u32,
    pub channels: Vec<Vec<f32>>,
}

fn le_u16(b: &[u8], at: usize) -> Result<u16, String> {
    b.get(at..at + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .ok_or_else(|| "truncated wav".to_string())
}

fn le_u32(b: &[u8], at: usize) -> Result<u32, String> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| "truncated wav".to_string())
}

pub fn parse(bytes: &[u8]) -> Result<Wav, String> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a RIFF/WAVE file".to_string());
    }
    let mut pos = 12;
    let mut format: Option<(u16, u16, u32, u16)> = None;
    let mut data: Option<&[u8]> = None;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = le_u32(bytes, pos + 4)? as usize;
        let body_start = pos + 8;
        let body_end = body_start.saturating_add(size).min(bytes.len());
        let body = &bytes[body_start..body_end];
        if id == b"fmt " {
            let mut tag = le_u16(body, 0)?;
            let channels = le_u16(body, 2)?;
            let rate = le_u32(body, 4)?;
            let bits = le_u16(body, 14)?;
            if tag == 0xFFFE {
                tag = le_u16(body, 24)?;
            }
            format = Some((tag, channels, rate, bits));
        } else if id == b"data" {
            data = Some(body);
        }
        pos = body_start.saturating_add(size).saturating_add(size & 1);
    }
    let (tag, channels, rate, bits) = format.ok_or("missing fmt chunk")?;
    let data = data.ok_or("missing data chunk")?;
    if channels == 0 {
        return Err("zero channels".to_string());
    }
    let channels = channels as usize;
    let interleaved: Vec<f32> = match (tag, bits) {
        (3, 32) => data
            .chunks(4)
            .filter(|c| c.len() == 4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect(),
        (1, 16) => data
            .chunks(2)
            .filter(|c| c.len() == 2)
            .map(|c| f32::from(i16::from_le_bytes([c[0], c[1]])) / 32768.0)
            .collect(),
        (1, 24) => data
            .chunks(3)
            .filter(|c| c.len() == 3)
            .map(|c| {
                let v = i32::from_le_bytes([0, c[0], c[1], c[2]]) >> 8;
                v as f32 / 8_388_608.0
            })
            .collect(),
        (1, 32) => data
            .chunks(4)
            .filter(|c| c.len() == 4)
            .map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f32 / 2_147_483_648.0)
            .collect(),
        _ => return Err(format!("unsupported wav format tag {tag} with {bits} bits")),
    };
    let frames = interleaved.len() / channels;
    let mut out = vec![Vec::with_capacity(frames); channels];
    for frame in interleaved.chunks_exact(channels) {
        for (ch, &v) in frame.iter().enumerate() {
            out[ch].push(v);
        }
    }
    Ok(Wav {
        sample_rate: rate,
        channels: out,
    })
}

pub fn read(path: &Path) -> Result<Wav, String> {
    let bytes = fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    parse(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn read_mono(path: &Path) -> Result<(u32, Vec<f32>), String> {
    let wav = read(path)?;
    let rate = wav.sample_rate;
    let first = wav
        .channels
        .into_iter()
        .next()
        .ok_or_else(|| "no channels".to_string())?;
    Ok((rate, first))
}

fn header(
    out: &mut Vec<u8>,
    tag: u16,
    channels: u16,
    rate: u32,
    bits: u16,
    data_len: u32,
) {
    let block_align = channels * (bits / 8);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&data_len.saturating_add(36).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&tag.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * u32::from(block_align)).to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
}

pub fn encode_f32(interleaved: &[f32], sample_rate: u32, channels: u16) -> Vec<u8> {
    let channels = channels.max(1);
    let mut out = Vec::with_capacity(44 + interleaved.len() * 4);
    header(
        &mut out,
        3,
        channels,
        sample_rate,
        32,
        (interleaved.len() as u32).saturating_mul(4),
    );
    for &s in interleaved {
        let v = if s.is_finite() { s } else { 0.0 };
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

#[cfg(test)]
pub fn encode_i16(interleaved: &[f32], sample_rate: u32, channels: u16) -> Vec<u8> {
    let channels = channels.max(1);
    let mut out = Vec::with_capacity(44 + interleaved.len() * 2);
    header(
        &mut out,
        1,
        channels,
        sample_rate,
        16,
        (interleaved.len() as u32).saturating_mul(2),
    );
    for &s in interleaved {
        let v = if s.is_finite() { s } else { 0.0 };
        let q = (v.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        out.extend_from_slice(&q.to_le_bytes());
    }
    out
}

pub fn write_mono_f32(path: &Path, samples: &[f32], sample_rate: u32) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
    }
    fs::write(path, encode_f32(samples, sample_rate, 1))
        .map_err(|e| format!("write {}: {e}", path.display()))
}

pub fn resample_linear(input: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if from_rate == to_rate || input.is_empty() {
        return input.to_vec();
    }
    let ratio = f64::from(from_rate) / f64::from(to_rate);
    let out_len = (input.len() as f64 / ratio) as usize;
    (0..out_len)
        .map(|i| {
            let pos = i as f64 * ratio;
            let idx = pos as usize;
            let frac = (pos - idx as f64) as f32;
            let a = input[idx.min(input.len() - 1)];
            let b = input[(idx + 1).min(input.len() - 1)];
            a + (b - a) * frac
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(n: usize) -> Vec<f32> {
        (0..n).map(|i| (i as f32 / n as f32) * 1.8 - 0.9).collect()
    }

    #[test]
    fn f32_mono_round_trip_is_exact() {
        let samples = ramp(1000);
        let wav = parse(&encode_f32(&samples, 48_000, 1)).expect("parse");
        assert_eq!(wav.sample_rate, 48_000);
        assert_eq!(wav.channels.len(), 1);
        assert_eq!(wav.channels[0], samples);
    }

    #[test]
    fn f32_stereo_round_trip_keeps_channels_apart() {
        let interleaved: Vec<f32> = (0..200)
            .map(|i| if i % 2 == 0 { 0.25 } else { -0.5 })
            .collect();
        let wav = parse(&encode_f32(&interleaved, 44_100, 2)).expect("parse");
        assert_eq!(wav.sample_rate, 44_100);
        assert_eq!(wav.channels.len(), 2);
        assert!(wav.channels[0].iter().all(|&v| v == 0.25));
        assert!(wav.channels[1].iter().all(|&v| v == -0.5));
        assert_eq!(wav.channels[0].len(), 100);
    }

    #[test]
    fn i16_mono_round_trip_is_within_one_lsb() {
        let samples = ramp(500);
        let wav = parse(&encode_i16(&samples, 48_000, 1)).expect("parse");
        assert_eq!(wav.channels[0].len(), samples.len());
        for (a, b) in samples.iter().zip(wav.channels[0].iter()) {
            assert!((a - b).abs() < 1.0 / 16384.0, "{a} vs {b}");
        }
    }

    #[test]
    fn i16_stereo_round_trip_takes_channel_zero() {
        let interleaved: Vec<f32> = (0..100)
            .map(|i| if i % 2 == 0 { 0.5 } else { -0.25 })
            .collect();
        let wav = parse(&encode_i16(&interleaved, 48_000, 2)).expect("parse");
        assert_eq!(wav.channels.len(), 2);
        assert!((wav.channels[0][3] - 0.5).abs() < 1e-3);
        assert!((wav.channels[1][3] + 0.25).abs() < 1e-3);
    }

    #[test]
    fn garbage_is_rejected() {
        assert!(parse(b"not a wav file at all").is_err());
    }

    #[test]
    fn linear_resample_changes_length_proportionally() {
        let out = resample_linear(&ramp(44_100), 44_100, 48_000);
        assert!((out.len() as i64 - 48_000).abs() <= 1);
    }
}
