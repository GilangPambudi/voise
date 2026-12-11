use crossbeam_channel::{Receiver, Sender, TrySendError};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::thread;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CODEC_TYPE_NULL, Decoder, DecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use thiserror::Error;
use voise_core::{
    AtomicTelemetry, EngineEvent, INTERNAL_FRAME_SAMPLES, INTERNAL_SAMPLE_RATE, MAX_SOUND_SECONDS,
    MAX_SOUND_VOICES, PlayMode, SoundDef, sound_id_hash,
};
use voise_dsp::{InputResampler, SoundMixer, TriggerOutcome};

use crate::clip_budget::{ClipUse, pick_evictions};

const JOB_QUEUE: usize = 256;
const RESULT_QUEUE: usize = 64;
const CLIP_BUDGET_BYTES: usize = 64 * 1024 * 1024;
const PRESIZE_PADDING_SAMPLES: usize = 4096;

static TRIM_HOOK: OnceLock<fn()> = OnceLock::new();

pub fn set_trim_hook(hook: fn()) {
    let _ = TRIM_HOOK.set(hook);
}

fn trim_memory() {
    if let Some(hook) = TRIM_HOOK.get() {
        hook();
    }
}

fn f32_to_i16(sample: f32) -> i16 {
    (sample * 32768.0).round().clamp(-32768.0, 32767.0) as i16
}

#[derive(Debug, Error)]
pub enum SoundError {
    #[error("could not open the file: {0}")]
    Open(String),
    #[error("unsupported or unreadable audio file: {0}")]
    Format(String),
    #[error("the file contains no audio")]
    Empty,
    #[error("the clip is longer than {0} seconds")]
    TooLong(u32),
}

struct OpenedStream {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    n_frames: Option<u64>,
    sample_rate: Option<u32>,
}

impl OpenedStream {
    fn too_long(&self) -> bool {
        match (self.n_frames, self.sample_rate) {
            (Some(frames), Some(rate)) if rate > 0 => {
                frames > u64::from(rate) * u64::from(MAX_SOUND_SECONDS)
            }
            _ => false,
        }
    }

    fn estimated_output_samples(&self, max_samples: usize) -> usize {
        match (self.n_frames, self.sample_rate) {
            (Some(frames), Some(rate)) if rate > 0 => {
                let scaled = u128::from(frames) * u128::from(INTERNAL_SAMPLE_RATE)
                    / u128::from(rate);
                usize::try_from(scaled)
                    .unwrap_or(max_samples)
                    .saturating_add(PRESIZE_PADDING_SAMPLES)
                    .min(max_samples + PRESIZE_PADDING_SAMPLES)
            }
            _ => 0,
        }
    }
}

fn open_stream(
    source: Box<dyn MediaSource>,
    extension: Option<&str>,
) -> Result<OpenedStream, SoundError> {
    let stream = MediaSourceStream::new(source, Default::default());
    let mut hint = Hint::new();
    if let Some(extension) = extension {
        hint.with_extension(extension);
    }
    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            stream,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|err| SoundError::Format(err.to_string()))?;
    let format = probed.format;

    let track = format
        .tracks()
        .iter()
        .find(|track| track.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| SoundError::Format("no audio track".to_owned()))?;
    let track_id = track.id;
    let n_frames = track.codec_params.n_frames;
    let sample_rate = track.codec_params.sample_rate;
    let decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|err| SoundError::Format(err.to_string()))?;

    Ok(OpenedStream {
        format,
        decoder,
        track_id,
        n_frames,
        sample_rate,
    })
}

fn open_file(path: &Path) -> Result<OpenedStream, SoundError> {
    let file = File::open(path).map_err(|err| SoundError::Open(err.to_string()))?;
    let extension = path
        .extension()
        .map(|ext| ext.to_string_lossy().into_owned());
    open_stream(Box::new(file), extension.as_deref())
}

pub fn probe_file(path: &Path) -> Result<(), SoundError> {
    let opened = open_file(path)?;
    if opened.too_long() {
        return Err(SoundError::TooLong(MAX_SOUND_SECONDS));
    }
    Ok(())
}

pub fn decode_file(path: &Path) -> Result<Arc<[i16]>, SoundError> {
    let file = File::open(path).map_err(|err| SoundError::Open(err.to_string()))?;
    let extension = path
        .extension()
        .map(|ext| ext.to_string_lossy().into_owned());
    decode_source(Box::new(file), extension.as_deref())
}

pub fn decode_source(
    source: Box<dyn MediaSource>,
    extension: Option<&str>,
) -> Result<Arc<[i16]>, SoundError> {
    let opened = open_stream(source, extension)?;
    if opened.too_long() {
        return Err(SoundError::TooLong(MAX_SOUND_SECONDS));
    }
    let max_samples = MAX_SOUND_SECONDS as usize * INTERNAL_SAMPLE_RATE as usize;
    let mut out: Vec<i16> = Vec::with_capacity(opened.estimated_output_samples(max_samples));
    let OpenedStream {
        mut format,
        mut decoder,
        track_id,
        ..
    } = opened;
    let mut scratch: Vec<f32> = Vec::new();
    let mut sample_buf: Option<SampleBuffer<f32>> = None;
    let mut resampler: Option<(u32, InputResampler)> = None;
    let mut last_error: Option<String> = None;

    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(SymphoniaError::IoError(err)) if err.kind() == io::ErrorKind::UnexpectedEof => {
                break;
            }
            Err(SymphoniaError::ResetRequired) => break,
            Err(err) => {
                last_error = Some(err.to_string());
                break;
            }
        };
        if packet.track_id() != track_id {
            continue;
        }

        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            Err(SymphoniaError::DecodeError(_) | SymphoniaError::IoError(_)) => continue,
            Err(err) => {
                last_error = Some(err.to_string());
                break;
            }
        };

        let spec = *decoded.spec();
        let frames = decoded.frames();
        let channels = spec.channels.count();
        if frames == 0 || channels == 0 {
            continue;
        }

        let buffer_too_small = sample_buf
            .as_ref()
            .is_none_or(|buf| buf.capacity() < frames * channels);
        if buffer_too_small {
            sample_buf = Some(SampleBuffer::<f32>::new(decoded.capacity() as u64, spec));
        }
        let Some(buffer) = sample_buf.as_mut() else {
            continue;
        };
        buffer.copy_interleaved_ref(decoded);

        let needs_resampler = resampler
            .as_ref()
            .is_none_or(|(rate, _)| *rate != spec.rate);
        if needs_resampler {
            let fresh = InputResampler::new(spec.rate)
                .map_err(|err| SoundError::Format(err.to_string()))?;
            resampler = Some((spec.rate, fresh));
        }
        let Some((_, active)) = resampler.as_mut() else {
            continue;
        };
        scratch.clear();
        active.push_interleaved(buffer.samples(), channels, &mut scratch);
        out.extend(scratch.iter().map(|&sample| f32_to_i16(sample)));

        if out.len() > max_samples {
            return Err(SoundError::TooLong(MAX_SOUND_SECONDS));
        }
    }

    if out.is_empty() {
        return Err(match last_error {
            Some(message) => SoundError::Format(message),
            None => SoundError::Empty,
        });
    }
    Ok(out.into())
}

enum Job {
    Load { id: String, path: String },
    Probe { id: String, path: String },
    Drop(Arc<[i16]>),
}

struct LoadResult {
    id: String,
    path: String,
    outcome: Result<Arc<[i16]>, String>,
}

fn run_loader(jobs: Receiver<Job>, results: Sender<LoadResult>, events: Sender<EngineEvent>) {
    while let Ok(job) = jobs.recv() {
        match job {
            Job::Load { id, path } => {
                let outcome = decode_file(Path::new(&path)).map_err(|err| err.to_string());
                if jobs.is_empty() {
                    trim_memory();
                }
                if results.send(LoadResult { id, path, outcome }).is_err() {
                    return;
                }
            }
            Job::Probe { id, path } => {
                if let Err(err) = probe_file(Path::new(&path)) {
                    let _ = events.try_send(EngineEvent::SoundError {
                        id,
                        message: err.to_string(),
                    });
                }
            }
            Job::Drop(data) => {
                drop(data);
                if jobs.is_empty() {
                    trim_memory();
                }
            }
        }
    }
}

struct Entry {
    key: u64,
    path: String,
    mode: PlayMode,
    volume: f32,
    data: Option<Arc<[i16]>>,
    loading: bool,
    pending_play: bool,
    last_used: u64,
}

pub struct SoundEngine {
    mixer: SoundMixer,
    entries: HashMap<String, Entry>,
    jobs: Sender<Job>,
    results: Receiver<LoadResult>,
    events: Sender<EngineEvent>,
    clock: u64,
    budget_bytes: usize,
}

impl SoundEngine {
    pub fn start(events: Sender<EngineEvent>) -> Self {
        Self::start_with_budget(events, CLIP_BUDGET_BYTES)
    }

    fn start_with_budget(events: Sender<EngineEvent>, budget_bytes: usize) -> Self {
        let (jobs_tx, jobs_rx) = crossbeam_channel::bounded::<Job>(JOB_QUEUE);
        let (results_tx, results_rx) = crossbeam_channel::bounded::<LoadResult>(RESULT_QUEUE);
        let loader_events = events.clone();
        let _ = thread::Builder::new()
            .name("voise-sound-loader".to_owned())
            .spawn(move || run_loader(jobs_rx, results_tx, loader_events));
        Self {
            mixer: SoundMixer::new(),
            entries: HashMap::new(),
            jobs: jobs_tx,
            results: results_rx,
            events,
            clock: 0,
            budget_bytes,
        }
    }

    pub fn apply_defs(&mut self, defs: Vec<SoundDef>) {
        let wanted: HashSet<&str> = defs.iter().map(|def| def.id.as_str()).collect();
        let removed: Vec<String> = self
            .entries
            .keys()
            .filter(|id| !wanted.contains(id.as_str()))
            .cloned()
            .collect();
        for id in removed {
            self.retire(&id);
        }

        for def in defs {
            let unchanged = self
                .entries
                .get(&def.id)
                .is_some_and(|entry| entry.path == def.path);
            if unchanged {
                if let Some(entry) = self.entries.get_mut(&def.id) {
                    entry.mode = def.play_mode;
                    entry.volume = def.volume;
                }
                continue;
            }
            if self.entries.contains_key(&def.id) {
                self.retire(&def.id);
            }
            self.entries.insert(
                def.id.clone(),
                Entry {
                    key: sound_id_hash(&def.id),
                    path: def.path,
                    mode: def.play_mode,
                    volume: def.volume,
                    data: None,
                    loading: false,
                    pending_play: false,
                    last_used: 0,
                },
            );
        }
    }

    fn retire(&mut self, id: &str) {
        let Some(entry) = self.entries.remove(id) else {
            return;
        };
        self.mixer.stop_key(entry.key);
        if let Some(data) = entry.data {
            let _ = self.jobs.try_send(Job::Drop(data));
        }
    }

    fn request_load(
        jobs: &Sender<Job>,
        events: &Sender<EngineEvent>,
        id: &str,
        entry: &mut Entry,
    ) {
        if entry.loading {
            return;
        }
        let job = Job::Load {
            id: id.to_owned(),
            path: entry.path.clone(),
        };
        match jobs.try_send(job) {
            Ok(()) => entry.loading = true,
            Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => {
                entry.pending_play = false;
                let _ = events.try_send(EngineEvent::SoundError {
                    id: id.to_owned(),
                    message: "The sound loader is busy, try again".to_owned(),
                });
            }
        }
    }

    pub fn preload(&mut self, id: &str) {
        let Some(entry) = self.entries.get(id) else {
            return;
        };
        if entry.data.is_some() || entry.loading {
            return;
        }
        let _ = self.jobs.try_send(Job::Probe {
            id: id.to_owned(),
            path: entry.path.clone(),
        });
    }

    pub fn play(&mut self, id: &str) -> Option<TriggerOutcome> {
        let entry = self.entries.get_mut(id)?;
        self.clock += 1;
        entry.last_used = self.clock;
        if let Some(data) = entry.data.as_ref() {
            return Some(
                self.mixer
                    .trigger(entry.key, data, entry.mode, entry.volume),
            );
        }
        entry.pending_play = true;
        Self::request_load(&self.jobs, &self.events, id, entry);
        None
    }

    pub fn stop_all(&mut self) {
        self.mixer.stop_all();
        for entry in self.entries.values_mut() {
            entry.pending_play = false;
        }
    }

    pub fn poll(&mut self) {
        while let Ok(result) = self.results.try_recv() {
            let LoadResult { id, path, outcome } = result;
            let Some(entry) = self.entries.get_mut(&id) else {
                Self::discard(&self.jobs, outcome);
                continue;
            };
            if entry.path != path {
                Self::discard(&self.jobs, outcome);
                continue;
            }
            entry.loading = false;
            match outcome {
                Ok(data) => {
                    let play_now = std::mem::take(&mut entry.pending_play);
                    if play_now {
                        self.mixer
                            .trigger(entry.key, &data, entry.mode, entry.volume);
                    }
                    entry.data = Some(data);
                    self.enforce_budget(&id);
                }
                Err(message) => {
                    entry.pending_play = false;
                    let _ = self
                        .events
                        .try_send(EngineEvent::SoundError { id, message });
                }
            }
        }
    }

    fn enforce_budget(&mut self, keep: &str) {
        let clips: Vec<ClipUse<String>> = self
            .entries
            .iter()
            .filter_map(|(id, entry)| {
                entry.data.as_ref().map(|data| ClipUse {
                    key: id.clone(),
                    bytes: data.len() * size_of::<i16>(),
                    last_used: entry.last_used,
                    protected: id == keep || self.mixer.is_playing(entry.key),
                })
            })
            .collect();
        for id in pick_evictions(self.budget_bytes, &clips) {
            if let Some(entry) = self.entries.get_mut(&id)
                && let Some(data) = entry.data.take()
            {
                let _ = self.jobs.try_send(Job::Drop(data));
            }
        }
    }

    fn discard(jobs: &Sender<Job>, outcome: Result<Arc<[i16]>, String>) {
        if let Ok(data) = outcome {
            let _ = jobs.try_send(Job::Drop(data));
        }
    }

    pub fn render(&mut self, out: &mut [f32; INTERNAL_FRAME_SAMPLES]) -> bool {
        self.mixer.render(out)
    }

    pub fn is_idle(&self) -> bool {
        self.mixer.is_idle()
    }

    pub fn has_pending_play(&self) -> bool {
        self.entries.values().any(|entry| entry.pending_play)
    }

    pub fn publish(&mut self, telemetry: &AtomicTelemetry) {
        if self.mixer.take_changed() {
            let mut keys = [0_u64; MAX_SOUND_VOICES];
            let count = self.mixer.playing_keys(&mut keys);
            telemetry.set_playing_sounds(&keys[..count]);
        }
    }

    pub fn is_playing(&self, id: &str) -> bool {
        self.entries
            .get(id)
            .is_some_and(|entry| self.mixer.is_playing(entry.key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::time::{Duration, Instant};

    fn wav_bytes(sample_rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
        let data_len = (samples.len() * 2) as u32;
        let block_align = channels * 2;
        let mut bytes = Vec::with_capacity(44 + samples.len() * 2);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVE");
        bytes.extend_from_slice(b"fmt ");
        bytes.extend_from_slice(&16_u32.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&channels.to_le_bytes());
        bytes.extend_from_slice(&sample_rate.to_le_bytes());
        bytes.extend_from_slice(&(sample_rate * u32::from(block_align)).to_le_bytes());
        bytes.extend_from_slice(&block_align.to_le_bytes());
        bytes.extend_from_slice(&16_u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        for sample in samples {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        bytes
    }

    fn decode_wav(bytes: Vec<u8>) -> Result<Arc<[i16]>, SoundError> {
        decode_source(Box::new(Cursor::new(bytes)), Some("wav"))
    }

    fn near(sample: i16, expected: i32, tolerance: i32) -> bool {
        (i32::from(sample) - expected).abs() <= tolerance
    }

    #[test]
    fn mono_48k_wav_decodes_without_resampling() {
        let samples = vec![8192_i16; 4800];
        let decoded = decode_wav(wav_bytes(48_000, 1, &samples)).expect("decode");
        assert_eq!(decoded.len(), 4800);
        assert!(near(decoded[0], 8192, 2), "got {}", decoded[0]);
        assert!(near(decoded[4799], 8192, 2), "got {}", decoded[4799]);
    }

    #[test]
    fn f32_samples_convert_to_i16_with_rounding_and_clamping() {
        assert_eq!(f32_to_i16(0.0), 0);
        assert_eq!(f32_to_i16(0.25), 8192);
        assert_eq!(f32_to_i16(-0.5), -16384);
        assert_eq!(f32_to_i16(1.0), i16::MAX);
        assert_eq!(f32_to_i16(-1.0), i16::MIN);
        assert_eq!(f32_to_i16(5.0), i16::MAX);
        assert_eq!(f32_to_i16(-5.0), i16::MIN);
        assert_eq!(f32_to_i16(f32::NAN), 0);
    }

    #[test]
    fn output_is_presized_from_the_known_frame_count() {
        let samples = vec![100_i16; 22_050];
        let opened = open_stream(
            Box::new(Cursor::new(wav_bytes(22_050, 1, &samples))),
            Some("wav"),
        )
        .expect("open");
        let max_samples = MAX_SOUND_SECONDS as usize * INTERNAL_SAMPLE_RATE as usize;
        let estimate = opened.estimated_output_samples(max_samples);
        assert!(estimate >= 48_000, "estimate {estimate}");
        assert!(estimate <= 48_000 + PRESIZE_PADDING_SAMPLES, "estimate {estimate}");
    }

    #[test]
    fn stereo_44k_wav_is_downmixed_and_resampled_to_48k() {
        let frames = 44_100;
        let mut samples = Vec::with_capacity(frames * 2);
        for _ in 0..frames {
            samples.push(16384_i16);
            samples.push(0_i16);
        }
        let decoded = decode_wav(wav_bytes(44_100, 2, &samples)).expect("decode");
        let length_error = (decoded.len() as i64 - 48_000).abs();
        assert!(length_error <= 32, "unexpected length {}", decoded.len());
        assert!(near(decoded[24_000], 8192, 328), "got {}", decoded[24_000]);
    }

    #[test]
    fn probe_accepts_valid_files_and_rejects_bad_ones_without_decoding() {
        let dir = std::env::temp_dir().join(format!("voise_sound_probe_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");

        let good = dir.join("good.wav");
        std::fs::write(&good, wav_bytes(48_000, 1, &vec![500_i16; 4800])).expect("write");
        assert!(probe_file(&good).is_ok());

        let long = dir.join("long.wav");
        let long_samples = vec![0_i16; 8_000 * (MAX_SOUND_SECONDS as usize + 1)];
        std::fs::write(&long, wav_bytes(8_000, 1, &long_samples)).expect("write");
        assert!(matches!(
            probe_file(&long),
            Err(SoundError::TooLong(MAX_SOUND_SECONDS))
        ));

        let garbage = dir.join("garbage.mp3");
        std::fs::write(&garbage, vec![7_u8; 4096]).expect("write");
        assert!(matches!(probe_file(&garbage), Err(SoundError::Format(_))));

        assert!(matches!(
            probe_file(&dir.join("missing.wav")),
            Err(SoundError::Open(_))
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clips_over_the_cap_are_rejected_with_a_clear_error() {
        let samples = vec![0_i16; 8_000 * (MAX_SOUND_SECONDS as usize + 1)];
        let err = decode_wav(wav_bytes(8_000, 1, &samples)).expect_err("too long");
        assert!(matches!(err, SoundError::TooLong(MAX_SOUND_SECONDS)));
        assert!(err.to_string().contains("60"));
    }

    #[test]
    fn garbage_is_reported_as_a_format_error() {
        let err = decode_source(Box::new(Cursor::new(vec![7_u8; 4096])), Some("mp3"))
            .expect_err("garbage");
        assert!(matches!(err, SoundError::Format(_)));
    }

    #[test]
    fn missing_file_is_reported_as_open_error() {
        let err = decode_file(Path::new("definitely-missing-voise-sound.wav"))
            .expect_err("missing");
        assert!(matches!(err, SoundError::Open(_)));
    }

    fn def(id: &str, path: &Path, mode: PlayMode, volume: f32) -> SoundDef {
        SoundDef {
            id: id.to_owned(),
            path: path.to_string_lossy().into_owned(),
            play_mode: mode,
            volume,
        }
    }

    fn wait_until(engine: &mut SoundEngine, mut done: impl FnMut(&SoundEngine) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            engine.poll();
            if done(engine) {
                return;
            }
            thread::sleep(Duration::from_millis(5));
        }
        panic!("timed out waiting for the sound engine");
    }

    #[test]
    fn engine_decodes_lazily_plays_and_applies_modes() {
        let dir = std::env::temp_dir().join(format!("voise_sound_engine_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let clip = dir.join("clip.wav");
        std::fs::write(&clip, wav_bytes(48_000, 1, &vec![16384_i16; 48_000])).expect("write");
        let broken = dir.join("broken.wav");
        std::fs::write(&broken, b"not audio at all").expect("write");

        let (events_tx, events_rx) = crossbeam_channel::bounded(8);
        let mut engine = SoundEngine::start(events_tx);
        engine.apply_defs(vec![
            def("a", &clip, PlayMode::Toggle, 100.0),
            def("b", &broken, PlayMode::Overlap, 100.0),
        ]);

        assert!(engine.play("a").is_none());
        assert!(engine.has_pending_play());
        wait_until(&mut engine, |e| e.is_playing("a"));
        assert!(!engine.has_pending_play());

        let mut frame = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        assert!(engine.render(&mut frame));
        assert!((frame[0] - 0.5).abs() < 1e-3);

        assert_eq!(engine.play("a"), Some(TriggerOutcome::Stopped));
        assert!(!engine.is_playing("a"));
        assert_eq!(engine.play("a"), Some(TriggerOutcome::Started));
        engine.stop_all();
        assert!(!engine.is_playing("a"));

        assert!(engine.play("b").is_none());
        wait_until(&mut engine, |_| !events_rx.is_empty());
        let Ok(EngineEvent::SoundError { id, .. }) = events_rx.try_recv() else {
            panic!("expected a sound error event");
        };
        assert_eq!(id, "b");
        assert!(!engine.has_pending_play());

        engine.apply_defs(Vec::new());
        assert!(engine.play("a").is_none());
        assert!(!engine.has_pending_play());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn publish_reports_playing_sounds_to_telemetry() {
        let dir = std::env::temp_dir().join(format!("voise_sound_publish_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let clip = dir.join("clip.wav");
        std::fs::write(&clip, wav_bytes(48_000, 1, &vec![1000_i16; 4800])).expect("write");

        let (events_tx, _events_rx) = crossbeam_channel::bounded(8);
        let mut engine = SoundEngine::start(events_tx);
        engine.apply_defs(vec![def("a", &clip, PlayMode::Overlap, 100.0)]);
        let telemetry = AtomicTelemetry::new();
        let key = sound_id_hash("a");

        assert!(engine.play("a").is_none());
        wait_until(&mut engine, |e| e.is_playing("a"));
        engine.publish(&telemetry);
        assert!(telemetry.is_sound_playing(key));

        let mut frame = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        for _ in 0..10 {
            engine.render(&mut frame);
        }
        engine.publish(&telemetry);
        assert!(!telemetry.is_sound_playing(key));
        assert!(engine.is_idle());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn preload_only_validates_and_never_decodes() {
        let dir = std::env::temp_dir().join(format!("voise_sound_preload_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let good = dir.join("good.wav");
        std::fs::write(&good, wav_bytes(48_000, 1, &vec![500_i16; 4800])).expect("write");
        let bad = dir.join("bad.wav");
        std::fs::write(&bad, b"not audio at all").expect("write");

        let (events_tx, events_rx) = crossbeam_channel::bounded(8);
        let mut engine = SoundEngine::start(events_tx);
        engine.apply_defs(vec![
            def("good", &good, PlayMode::Overlap, 100.0),
            def("bad", &bad, PlayMode::Overlap, 100.0),
        ]);
        engine.preload("good");
        engine.preload("bad");

        wait_until(&mut engine, |_| !events_rx.is_empty());
        let Ok(EngineEvent::SoundError { id, .. }) = events_rx.try_recv() else {
            panic!("expected a sound error event");
        };
        assert_eq!(id, "bad");
        assert!(engine.entries.values().all(|entry| entry.data.is_none()));
        assert!(!engine.has_pending_play());

        let _ = std::fs::remove_dir_all(&dir);
    }

    type Fixture = (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf);

    fn budget_fixture(name: &str, samples: usize) -> Fixture {
        let dir =
            std::env::temp_dir().join(format!("voise_sound_budget_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let a = dir.join("a.wav");
        let b = dir.join("b.wav");
        std::fs::write(&a, wav_bytes(48_000, 1, &vec![1000_i16; samples])).expect("write");
        std::fs::write(&b, wav_bytes(48_000, 1, &vec![2000_i16; samples])).expect("write");
        (dir, a, b)
    }

    fn has_data(engine: &SoundEngine, id: &str) -> bool {
        engine.entries.get(id).is_some_and(|entry| entry.data.is_some())
    }

    #[test]
    fn idle_clips_are_evicted_least_recently_played_first_and_decode_again_on_demand() {
        let (dir, a, b) = budget_fixture("lru", 4800);
        let (events_tx, _events_rx) = crossbeam_channel::bounded(8);
        let mut engine = SoundEngine::start_with_budget(events_tx, 15_000);
        engine.apply_defs(vec![
            def("a", &a, PlayMode::Overlap, 100.0),
            def("b", &b, PlayMode::Overlap, 100.0),
        ]);
        let mut frame = [0.0_f32; INTERNAL_FRAME_SAMPLES];

        assert!(engine.play("a").is_none());
        wait_until(&mut engine, |e| e.is_playing("a"));
        for _ in 0..10 {
            engine.render(&mut frame);
        }
        assert!(engine.is_idle());
        assert!(has_data(&engine, "a"));

        assert!(engine.play("b").is_none());
        wait_until(&mut engine, |e| e.is_playing("b"));
        assert!(has_data(&engine, "b"));
        assert!(!has_data(&engine, "a"));
        for _ in 0..10 {
            engine.render(&mut frame);
        }

        assert!(engine.play("a").is_none());
        wait_until(&mut engine, |e| e.is_playing("a"));
        assert!(has_data(&engine, "a"));
        assert!(!has_data(&engine, "b"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn playing_clips_are_never_evicted_even_over_budget() {
        let (dir, a, b) = budget_fixture("playing", 48_000);
        let (events_tx, _events_rx) = crossbeam_channel::bounded(8);
        let mut engine = SoundEngine::start_with_budget(events_tx, 100_000);
        engine.apply_defs(vec![
            def("a", &a, PlayMode::Overlap, 100.0),
            def("b", &b, PlayMode::Overlap, 100.0),
        ]);

        assert!(engine.play("a").is_none());
        wait_until(&mut engine, |e| e.is_playing("a"));
        assert!(engine.play("b").is_none());
        wait_until(&mut engine, |e| e.is_playing("b"));

        assert!(has_data(&engine, "a"));
        assert!(has_data(&engine, "b"));
        assert!(engine.is_playing("a"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
