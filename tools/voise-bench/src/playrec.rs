use std::path::Path;
use voise_audio::windows::bench_io::{PlayRecordReport, play_and_record};
use voise_audio::windows::enumerate_devices;
use voise_core::AudioDeviceInfo;

const REQUIRED_RATE: u32 = 48_000;

struct WavData {
    rate: u32,
    mono: Vec<f32>,
}

fn le_u16(bytes: &[u8], at: usize) -> Option<u16> {
    let raw = bytes.get(at..at + 2)?;
    Some(u16::from_le_bytes([raw[0], raw[1]]))
}

fn le_u32(bytes: &[u8], at: usize) -> Option<u32> {
    let raw = bytes.get(at..at + 4)?;
    Some(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
}

fn parse_wav(bytes: &[u8]) -> Result<WavData, String> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a RIFF/WAVE file".to_string());
    }
    let mut pos = 12usize;
    let mut format: Option<(u16, u16, u32, u16)> = None;
    let mut data: Option<&[u8]> = None;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = le_u32(bytes, pos + 4).ok_or("truncated chunk header")? as usize;
        let body_start = pos + 8;
        let body_end = body_start.saturating_add(size).min(bytes.len());
        let body = &bytes[body_start..body_end];
        if id == b"fmt " {
            if body.len() < 16 {
                return Err("fmt chunk too short".to_string());
            }
            let mut tag = le_u16(body, 0).ok_or("bad fmt")?;
            let channels = le_u16(body, 2).ok_or("bad fmt")?;
            let rate = le_u32(body, 4).ok_or("bad fmt")?;
            let bits = le_u16(body, 14).ok_or("bad fmt")?;
            if tag == 0xFFFE {
                if body.len() < 26 {
                    return Err("extensible fmt chunk too short".to_string());
                }
                tag = le_u16(body, 24).ok_or("bad fmt")?;
            }
            format = Some((tag, channels, rate, bits));
        } else if id == b"data" {
            data = Some(body);
            break;
        }
        pos = body_start.saturating_add(size).saturating_add(size & 1);
    }
    let (tag, channels, rate, bits) = format.ok_or("missing fmt chunk")?;
    let data = data.ok_or("missing data chunk")?;
    if channels == 0 || channels > 2 {
        return Err(format!("unsupported channel count {channels}, need 1 or 2"));
    }
    let ch = channels as usize;
    let mono = match (tag, bits) {
        (1, 16) => {
            let frame = 2 * ch;
            data.chunks_exact(frame)
                .map(|c| {
                    let sum: f32 = (0..ch)
                        .map(|i| i16::from_le_bytes([c[i * 2], c[i * 2 + 1]]) as f32 / 32768.0)
                        .sum();
                    sum / ch as f32
                })
                .collect()
        }
        (3, 32) => {
            let frame = 4 * ch;
            data.chunks_exact(frame)
                .map(|c| {
                    let sum: f32 = (0..ch)
                        .map(|i| {
                            f32::from_le_bytes([c[i * 4], c[i * 4 + 1], c[i * 4 + 2], c[i * 4 + 3]])
                        })
                        .sum();
                    sum / ch as f32
                })
                .collect()
        }
        _ => {
            return Err(format!(
                "unsupported WAV format tag {tag} with {bits} bits, need 16-bit PCM or 32-bit float"
            ));
        }
    };
    Ok(WavData { rate, mono })
}

fn encode_wav_mono_f32(samples: &[f32], rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 4) as u32;
    let mut out = Vec::with_capacity(44 + samples.len() * 4);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&3u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

fn pick_endpoint<'a>(devices: &'a [AudioDeviceInfo], needle: &str) -> Option<&'a AudioDeviceInfo> {
    let needle = needle.trim().to_lowercase();
    if needle.is_empty() {
        return None;
    }
    let mut best: Option<&AudioDeviceInfo> = None;
    for device in devices {
        let name = device.name.to_lowercase();
        if name == needle {
            return Some(device);
        }
        if name.contains(&needle) && best.is_none_or(|b| device.name.len() < b.name.len()) {
            best = Some(device);
        }
    }
    best
}

fn describe_list(devices: &[AudioDeviceInfo]) -> String {
    if devices.is_empty() {
        return "  (none)".to_string();
    }
    devices
        .iter()
        .map(|d| format!("  {} [{} Hz, {} ch]", d.name, d.sample_rate, d.channels))
        .collect::<Vec<_>>()
        .join("\n")
}

fn print_report(report: &PlayRecordReport, in_rate: u32) {
    let secs = |frames: usize| frames as f64 / in_rate as f64;
    println!("samples played: {} ({:.3} s)", report.frames_played, secs(report.frames_played));
    println!(
        "samples captured: {} ({:.3} s)",
        report.frames_captured,
        secs(report.frames_captured)
    );
    println!(
        "glitches: capture discontinuity packets {}, timestamp error packets {}, silent packets {}, render underruns {}",
        report.capture_discontinuities,
        report.capture_timestamp_errors,
        report.capture_silent_packets,
        report.render_underruns
    );
    println!(
        "start offset: render started {:.1} ms after capture started (capture had {} samples = {:.1} ms)",
        report.render_start_offset_ms,
        report.capture_frames_at_render_start,
        secs(report.capture_frames_at_render_start) * 1000.0
    );
    if report.capture_channels >= 2 {
        if report.channels_identical {
            println!("capture channels: L and R identical");
        } else {
            println!(
                "capture channels: L and R differ (max abs diff {:.6}), recorded channel 0",
                report.max_channel_diff
            );
        }
    } else {
        println!("capture channels: mono");
    }
}

pub fn run(
    input_wav: &Path,
    output_wav: &Path,
    render_name: &str,
    capture_name: &str,
    tail_secs: f32,
) -> Result<(), String> {
    if !tail_secs.is_finite() || !(0.0..=60.0).contains(&tail_secs) {
        return Err(format!("tail must be between 0 and 60 seconds, got {tail_secs}"));
    }
    let bytes = std::fs::read(input_wav)
        .map_err(|e| format!("cannot read {}: {e}", input_wav.display()))?;
    let wav = parse_wav(&bytes).map_err(|e| format!("{}: {e}", input_wav.display()))?;
    if wav.rate != REQUIRED_RATE {
        return Err(format!(
            "{} is {} Hz, playrec needs {} Hz",
            input_wav.display(),
            wav.rate,
            REQUIRED_RATE
        ));
    }
    if wav.mono.is_empty() {
        return Err(format!("{} has no samples", input_wav.display()));
    }

    let inventory = enumerate_devices().map_err(|e| format!("cannot list audio devices: {e}"))?;
    let render = pick_endpoint(&inventory.render, render_name).ok_or_else(|| {
        format!(
            "no render endpoint matches \"{render_name}\". Available:\n{}",
            describe_list(&inventory.render)
        )
    })?;
    let capture = pick_endpoint(&inventory.capture, capture_name).ok_or_else(|| {
        format!(
            "no capture endpoint matches \"{capture_name}\". Available:\n{}",
            describe_list(&inventory.capture)
        )
    })?;
    println!(
        "render:  {} [{} Hz, {} ch]",
        render.name, render.sample_rate, render.channels
    );
    println!(
        "capture: {} [{} Hz, {} ch]",
        capture.name, capture.sample_rate, capture.channels
    );
    for (label, device) in [("render", render), ("capture", capture)] {
        if device.sample_rate != REQUIRED_RATE {
            return Err(format!(
                "{label} endpoint \"{}\" runs at {} Hz, need {} Hz (set it in Windows sound settings yourself; this tool never changes device settings)",
                device.name, device.sample_rate, REQUIRED_RATE
            ));
        }
    }

    println!(
        "playing {:.3} s and recording, tail {:.2} s",
        wav.mono.len() as f64 / REQUIRED_RATE as f64,
        tail_secs
    );
    let result = play_and_record(&render.id, &capture.id, &wav.mono, tail_secs)
        .map_err(|e| format!("play/record failed: {e}"))?;
    if result.report.capture_rate != REQUIRED_RATE {
        return Err(format!(
            "capture ran at {} Hz, need {} Hz",
            result.report.capture_rate, REQUIRED_RATE
        ));
    }

    std::fs::write(
        output_wav,
        encode_wav_mono_f32(&result.capture_ch0, REQUIRED_RATE),
    )
    .map_err(|e| format!("cannot write {}: {e}", output_wav.display()))?;
    println!("wrote {}", output_wav.display());
    print_report(&result.report, REQUIRED_RATE);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use voise_core::DeviceKind;

    fn device(name: &str) -> AudioDeviceInfo {
        AudioDeviceInfo {
            id: name.to_string(),
            name: name.to_string(),
            kind: DeviceKind::Render,
            sample_rate: 48_000,
            channels: 2,
            is_default: false,
        }
    }

    #[test]
    fn float_wav_round_trips() {
        let samples: Vec<f32> = (0..1000).map(|i| (i as f32 * 0.01).sin() * 0.5).collect();
        let bytes = encode_wav_mono_f32(&samples, 48_000);
        let parsed = parse_wav(&bytes).expect("parse");
        assert_eq!(parsed.rate, 48_000);
        assert_eq!(parsed.mono, samples);
    }

    #[test]
    fn pcm16_stereo_is_averaged_to_mono() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(b"WAVE");
        bytes.extend_from_slice(b"fmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&48_000u32.to_le_bytes());
        bytes.extend_from_slice(&(48_000u32 * 4).to_le_bytes());
        bytes.extend_from_slice(&4u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&8u32.to_le_bytes());
        for v in [16384i16, 16384, -16384, -16384] {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        let parsed = parse_wav(&bytes).expect("parse");
        assert_eq!(parsed.mono, vec![0.5, -0.5]);
    }

    #[test]
    fn rejects_garbage_and_unsupported_formats() {
        assert!(parse_wav(b"not a wav at all").is_err());
        let mut bytes = encode_wav_mono_f32(&[0.0; 4], 48_000);
        bytes[34] = 24;
        bytes[20] = 1;
        assert!(parse_wav(&bytes).is_err());
    }

    #[test]
    fn cable_input_wins_over_16ch() {
        let devices = vec![
            device("CABLE In 16ch (VB-Audio Virtual Cable)"),
            device("CABLE Input (VB-Audio Virtual Cable)"),
            device("Speakers (Realtek(R) Audio)"),
        ];
        let picked = pick_endpoint(&devices, "CABLE Input").expect("match");
        assert_eq!(picked.name, "CABLE Input (VB-Audio Virtual Cable)");
        assert!(pick_endpoint(&devices, "cable in 16ch").is_some());
        assert!(pick_endpoint(&devices, "nonexistent").is_none());
    }

    #[test]
    fn exact_and_shortest_match_preferred() {
        let devices = vec![
            device("Microphone (Voicemod Virtual Audio Device (WDM))"),
            device("Microphone (Voicemod)"),
        ];
        let picked = pick_endpoint(&devices, "microphone (voicemod)").expect("match");
        assert_eq!(picked.name, "Microphone (Voicemod)");
        let picked = pick_endpoint(&devices, "Voicemod").expect("match");
        assert_eq!(picked.name, "Microphone (Voicemod)");
    }
}
