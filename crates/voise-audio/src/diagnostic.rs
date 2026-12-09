use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const DIAG_SECONDS: usize = 10;
const INTERNAL_RATE: u32 = 48_000;
const INTERNAL_SAMPLES: usize = INTERNAL_RATE as usize * DIAG_SECONDS;
const SESSION_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone)]
pub struct StreamInfo {
    pub label: &'static str,
    pub name: String,
    pub id: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub opened_offset_ms: u128,
    pub first_sample_offset_ms: Option<u128>,
}

impl StreamInfo {
    pub fn new(
        label: &'static str,
        name: String,
        id: String,
        sample_rate: u32,
        channels: u16,
        opened_offset_ms: u128,
    ) -> Self {
        Self {
            label,
            name,
            id,
            sample_rate,
            channels,
            opened_offset_ms,
            first_sample_offset_ms: None,
        }
    }
}

pub struct DiagnosticSession {
    dir: PathBuf,
    started: Instant,
    started_unix_ms: u128,
    raw: Vec<f32>,
    raw_cap: usize,
    in48: Vec<f32>,
    out: Vec<f32>,
    reference: Vec<f32>,
    reference_cap: usize,
    raw_info: StreamInfo,
    reference_info: Option<StreamInfo>,
    reference_note: String,
    in48_first_ms: Option<u128>,
    out_first_ms: Option<u128>,
    proc_sum_us: u64,
    proc_frames: u64,
}

fn push_capped(buf: &mut Vec<f32>, cap: usize, src: &[f32]) -> usize {
    let room = cap.saturating_sub(buf.len());
    let n = room.min(src.len());
    buf.extend_from_slice(&src[..n]);
    n
}

fn unix_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}

impl DiagnosticSession {
    pub fn new(
        dir: PathBuf,
        started: Instant,
        raw_info: StreamInfo,
        reference_info: Option<StreamInfo>,
        reference_note: String,
    ) -> Self {
        let raw_cap = raw_info.sample_rate as usize * usize::from(raw_info.channels) * DIAG_SECONDS;
        let reference_cap = reference_info.as_ref().map_or(0, |info| {
            info.sample_rate as usize * usize::from(info.channels) * DIAG_SECONDS
        });
        Self {
            dir,
            started,
            started_unix_ms: unix_ms().saturating_sub(started.elapsed().as_millis()),
            raw: Vec::with_capacity(raw_cap),
            raw_cap,
            in48: Vec::with_capacity(INTERNAL_SAMPLES),
            out: Vec::with_capacity(INTERNAL_SAMPLES),
            reference: Vec::with_capacity(reference_cap),
            reference_cap,
            raw_info,
            reference_info,
            reference_note,
            in48_first_ms: None,
            out_first_ms: None,
            proc_sum_us: 0,
            proc_frames: 0,
        }
    }

    pub fn elapsed_ms(&self) -> u128 {
        self.started.elapsed().as_millis()
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn push_raw(&mut self, interleaved: &[f32]) {
        let offset = self.elapsed_ms();
        if push_capped(&mut self.raw, self.raw_cap, interleaved) > 0
            && self.raw_info.first_sample_offset_ms.is_none()
        {
            self.raw_info.first_sample_offset_ms = Some(offset);
        }
    }

    pub fn push_in48(&mut self, frame: &[f32]) {
        let offset = self.elapsed_ms();
        if push_capped(&mut self.in48, INTERNAL_SAMPLES, frame) > 0 && self.in48_first_ms.is_none()
        {
            self.in48_first_ms = Some(offset);
        }
    }

    pub fn push_out(&mut self, frame: &[f32], process_us: u32) {
        let offset = self.elapsed_ms();
        if push_capped(&mut self.out, INTERNAL_SAMPLES, frame) > 0 && self.out_first_ms.is_none() {
            self.out_first_ms = Some(offset);
        }
        self.proc_sum_us += u64::from(process_us);
        self.proc_frames += 1;
    }

    pub fn push_reference(&mut self, interleaved: &[f32]) {
        let offset = self.elapsed_ms();
        if push_capped(&mut self.reference, self.reference_cap, interleaved) > 0
            && let Some(info) = self.reference_info.as_mut()
            && info.first_sample_offset_ms.is_none()
        {
            info.first_sample_offset_ms = Some(offset);
        }
    }

    pub fn has_reference(&self) -> bool {
        self.reference_info.is_some()
    }

    pub fn is_complete(&self) -> bool {
        self.in48.len() >= INTERNAL_SAMPLES && self.out.len() >= INTERNAL_SAMPLES
    }

    pub fn is_done(&self) -> bool {
        self.is_complete() || self.started.elapsed() > SESSION_TIMEOUT
    }

    fn average_process_us(&self) -> u64 {
        self.proc_sum_us.checked_div(self.proc_frames).unwrap_or(0)
    }

    fn stream_text(&self, out: &mut String, info: &StreamInfo, samples: usize) {
        let _ = writeln!(out, "[{}]", info.label);
        let _ = writeln!(out, "device name: {}", info.name);
        let _ = writeln!(out, "device id: {}", info.id);
        let _ = writeln!(
            out,
            "format: 32-bit float, {} Hz, {} ch (WASAPI shared mode, autoconvert)",
            info.sample_rate, info.channels
        );
        let _ = writeln!(out, "stream opened at +{} ms", info.opened_offset_ms);
        match info.first_sample_offset_ms {
            Some(ms) => {
                let _ = writeln!(
                    out,
                    "first sample at +{} ms (unix ms {})",
                    ms,
                    self.started_unix_ms + ms
                );
            }
            None => {
                let _ = writeln!(out, "first sample: none received");
            }
        }
        let frames = samples / usize::from(info.channels.max(1));
        let _ = writeln!(
            out,
            "recorded frames: {} ({:.2} s)",
            frames,
            frames as f64 / f64::from(info.sample_rate.max(1))
        );
        let _ = writeln!(out);
    }

    pub fn info_text(&self, header: &str) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "Voise diagnostic capture");
        let _ = writeln!(out, "command received at unix ms {}", self.started_unix_ms);
        let _ = writeln!(out, "all offsets are ms after the command");
        let _ = writeln!(out);
        self.stream_text(&mut out, &self.raw_info, self.raw.len());

        let _ = writeln!(out, "[voise 48 kHz mono input (diag_in48.wav)]");
        let _ = writeln!(
            out,
            "after downmix and resample, before input gain; first sample at {}",
            fmt_offset(self.in48_first_ms, self.started_unix_ms)
        );
        let _ = writeln!(out, "recorded samples: {}", self.in48.len());
        let _ = writeln!(out);
        let _ = writeln!(out, "[voise output (diag_out.wav)]");
        let _ = writeln!(
            out,
            "final virtual bus output after limiter, 48 kHz mono; first sample at {}",
            fmt_offset(self.out_first_ms, self.started_unix_ms)
        );
        let _ = writeln!(
            out,
            "output is delayed relative to input by the denoiser algorithmic delay"
        );
        let _ = writeln!(out, "recorded samples: {}", self.out.len());
        let _ = writeln!(out);

        match self.reference_info.as_ref() {
            Some(info) => self.stream_text(&mut out, info, self.reference.len()),
            None => {
                let _ = writeln!(out, "[reference]");
                let _ = writeln!(out, "{}", self.reference_note);
                let _ = writeln!(out);
            }
        }

        let _ = writeln!(
            out,
            "average process_time_us over the recording: {}",
            self.average_process_us()
        );
        let _ = writeln!(out);
        out.push_str(header);
        out
    }

    pub fn write_all(&self, header: &str) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        write_wav_file(
            &self.dir.join("diag_raw.wav"),
            &self.raw,
            self.raw_info.sample_rate,
            self.raw_info.channels,
        )?;
        write_wav_file(&self.dir.join("diag_in48.wav"), &self.in48, INTERNAL_RATE, 1)?;
        write_wav_file(&self.dir.join("diag_out.wav"), &self.out, INTERNAL_RATE, 1)?;
        if let Some(info) = self.reference_info.as_ref() {
            write_wav_file(
                &self.dir.join("diag_ref_voicemod.wav"),
                &self.reference,
                info.sample_rate,
                info.channels,
            )?;
        }
        fs::write(self.dir.join("diag_info.txt"), self.info_text(header))
    }
}

fn fmt_offset(offset: Option<u128>, base_unix_ms: u128) -> String {
    match offset {
        Some(ms) => format!("+{} ms (unix ms {})", ms, base_unix_ms + ms),
        None => "never".to_string(),
    }
}

fn write_wav_file(path: &Path, samples: &[f32], sample_rate: u32, channels: u16) -> io::Result<()> {
    let mut writer = BufWriter::new(File::create(path)?);
    write_wav(&mut writer, samples, sample_rate, channels)?;
    writer.flush()
}

pub fn write_wav<W: io::Write>(
    writer: &mut W,
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
) -> io::Result<()> {
    let channels = channels.max(1);
    let data_len = (samples.len() as u32).saturating_mul(4);
    let block_align = channels.saturating_mul(4);
    let byte_rate = sample_rate.saturating_mul(u32::from(block_align));
    writer.write_all(b"RIFF")?;
    writer.write_all(&data_len.saturating_add(36).to_le_bytes())?;
    writer.write_all(b"WAVE")?;
    writer.write_all(b"fmt ")?;
    writer.write_all(&16_u32.to_le_bytes())?;
    writer.write_all(&3_u16.to_le_bytes())?;
    writer.write_all(&channels.to_le_bytes())?;
    writer.write_all(&sample_rate.to_le_bytes())?;
    writer.write_all(&byte_rate.to_le_bytes())?;
    writer.write_all(&block_align.to_le_bytes())?;
    writer.write_all(&32_u16.to_le_bytes())?;
    writer.write_all(b"data")?;
    writer.write_all(&data_len.to_le_bytes())?;
    for &sample in samples {
        let value = if sample.is_finite() { sample } else { 0.0 };
        writer.write_all(&value.to_le_bytes())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(label: &'static str, rate: u32, channels: u16) -> StreamInfo {
        StreamInfo::new(label, "Mic".to_string(), "id-1".to_string(), rate, channels, 3)
    }

    #[test]
    fn wav_header_and_samples_are_correct() {
        let mut bytes = Vec::new();
        write_wav(&mut bytes, &[0.5, f32::NAN, -1.0], 44_100, 2).expect("write");
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(u16::from_le_bytes([bytes[20], bytes[21]]), 3);
        assert_eq!(u16::from_le_bytes([bytes[22], bytes[23]]), 2);
        assert_eq!(
            u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]),
            44_100
        );
        assert_eq!(
            u32::from_le_bytes([bytes[28], bytes[29], bytes[30], bytes[31]]),
            44_100 * 8
        );
        assert_eq!(u16::from_le_bytes([bytes[32], bytes[33]]), 8);
        assert_eq!(u16::from_le_bytes([bytes[34], bytes[35]]), 32);
        assert_eq!(&bytes[36..40], b"data");
        assert_eq!(
            u32::from_le_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]),
            12
        );
        assert_eq!(bytes.len(), 44 + 12);
        assert_eq!(f32::from_le_bytes([bytes[44], bytes[45], bytes[46], bytes[47]]), 0.5);
        assert_eq!(f32::from_le_bytes([bytes[48], bytes[49], bytes[50], bytes[51]]), 0.0);
        assert_eq!(f32::from_le_bytes([bytes[52], bytes[53], bytes[54], bytes[55]]), -1.0);
    }

    #[test]
    fn pushes_are_capped_without_reallocating() {
        let mut session = DiagnosticSession::new(
            PathBuf::from("unused"),
            Instant::now(),
            info("raw", 48_000, 2),
            None,
            "none".to_string(),
        );
        let raw_capacity = session.raw.capacity();
        let chunk = vec![0.1_f32; 96_000];
        for _ in 0..12 {
            session.push_raw(&chunk);
        }
        assert_eq!(session.raw.len(), 48_000 * 2 * DIAG_SECONDS);
        assert_eq!(session.raw.capacity(), raw_capacity);
        assert!(session.raw_info.first_sample_offset_ms.is_some());
    }

    #[test]
    fn completes_after_ten_seconds_of_frames() {
        let mut session = DiagnosticSession::new(
            PathBuf::from("unused"),
            Instant::now(),
            info("raw", 48_000, 1),
            None,
            "none".to_string(),
        );
        let frame = [0.0_f32; 480];
        for i in 0..(DIAG_SECONDS * 100) {
            assert!(!session.is_complete(), "complete too early at {i}");
            session.push_in48(&frame);
            session.push_out(&frame, 2000);
        }
        assert!(session.is_complete());
        assert!(session.is_done());
        assert_eq!(session.average_process_us(), 2000);
    }

    #[test]
    fn info_text_notes_missing_reference_and_includes_header() {
        let session = DiagnosticSession::new(
            PathBuf::from("unused"),
            Instant::now(),
            info("raw", 48_000, 2),
            None,
            "No Voicemod capture endpoint found.".to_string(),
        );
        let text = session.info_text("sliders: demo");
        assert!(text.contains("No Voicemod capture endpoint found."));
        assert!(text.contains("sliders: demo"));
        assert!(text.contains("device id: id-1"));
        assert!(!session.has_reference());
    }

    #[test]
    fn reference_stream_is_recorded_and_reported() {
        let mut session = DiagnosticSession::new(
            PathBuf::from("unused"),
            Instant::now(),
            info("raw", 48_000, 2),
            Some(info("reference", 44_100, 1)),
            String::new(),
        );
        session.push_reference(&[0.2; 441]);
        assert_eq!(session.reference.len(), 441);
        let text = session.info_text("");
        assert!(text.contains("[reference]"));
        assert!(text.contains("44100 Hz, 1 ch"));
    }
}
