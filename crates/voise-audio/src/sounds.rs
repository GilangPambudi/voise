use crossbeam_channel::{Receiver, Sender, TrySendError};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CODEC_TYPE_NULL, DecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use thiserror::Error;
use voise_core::{
    AtomicTelemetry, EngineEvent, INTERNAL_FRAME_SAMPLES, INTERNAL_SAMPLE_RATE, MAX_SOUND_SECONDS,
    MAX_SOUND_VOICES, PlayMode, SoundDef, sound_id_hash,
};
use voise_dsp::{InputResampler, SoundMixer, TriggerOutcome};

const JOB_QUEUE: usize = 256;
const RESULT_QUEUE: usize = 64;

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

pub fn decode_file(path: &Path) -> Result<Arc<[f32]>, SoundError> {
    let file = File::open(path).map_err(|err| SoundError::Open(err.to_string()))?;
    let extension = path
        .extension()
        .map(|ext| ext.to_string_lossy().into_owned());
    decode_source(Box::new(file), extension.as_deref())
}

pub fn decode_source(
    source: Box<dyn MediaSource>,
    extension: Option<&str>,
) -> Result<Arc<[f32]>, SoundError> {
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
    let mut format = probed.format;

    let track = format
        .tracks()
        .iter()
        .find(|track| track.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| SoundError::Format("no audio track".to_owned()))?;
    let track_id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|err| SoundError::Format(err.to_string()))?;

    let max_samples = MAX_SOUND_SECONDS as usize * INTERNAL_SAMPLE_RATE as usize;
    let mut out: Vec<f32> = Vec::new();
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
        active.push_interleaved(buffer.samples(), channels, &mut out);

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
    Drop(Arc<[f32]>),
}

struct LoadResult {
    id: String,
    path: String,
    outcome: Result<Arc<[f32]>, String>,
}

fn run_loader(jobs: Receiver<Job>, results: Sender<LoadResult>) {
    while let Ok(job) = jobs.recv() {
        match job {
            Job::Load { id, path } => {
                let outcome = decode_file(Path::new(&path)).map_err(|err| err.to_string());
                if results.send(LoadResult { id, path, outcome }).is_err() {
                    return;
                }
            }
            Job::Drop(data) => drop(data),
        }
    }
}

struct Entry {
    key: u64,
    path: String,
    mode: PlayMode,
    volume: f32,
    data: Option<Arc<[f32]>>,
    loading: bool,
    pending_play: bool,
}

pub struct SoundEngine {
    mixer: SoundMixer,
    entries: HashMap<String, Entry>,
    jobs: Sender<Job>,
    results: Receiver<LoadResult>,
    events: Sender<EngineEvent>,
}

impl SoundEngine {
    pub fn start(events: Sender<EngineEvent>) -> Self {
        let (jobs_tx, jobs_rx) = crossbeam_channel::bounded::<Job>(JOB_QUEUE);
        let (results_tx, results_rx) = crossbeam_channel::bounded::<LoadResult>(RESULT_QUEUE);
        let _ = thread::Builder::new()
            .name("voise-sound-loader".to_owned())
            .spawn(move || run_loader(jobs_rx, results_tx));
        Self {
            mixer: SoundMixer::new(),
            entries: HashMap::new(),
            jobs: jobs_tx,
            results: results_rx,
            events,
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
        if let Some(entry) = self.entries.get_mut(id)
            && entry.data.is_none()
        {
            Self::request_load(&self.jobs, &self.events, id, entry);
        }
    }

    pub fn play(&mut self, id: &str) -> Option<TriggerOutcome> {
        let entry = self.entries.get_mut(id)?;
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

    fn discard(jobs: &Sender<Job>, outcome: Result<Arc<[f32]>, String>) {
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

    fn decode_wav(bytes: Vec<u8>) -> Result<Arc<[f32]>, SoundError> {
        decode_source(Box::new(Cursor::new(bytes)), Some("wav"))
    }

    #[test]
    fn mono_48k_wav_decodes_without_resampling() {
        let samples = vec![8192_i16; 4800];
        let decoded = decode_wav(wav_bytes(48_000, 1, &samples)).expect("decode");
        assert_eq!(decoded.len(), 4800);
        assert!((decoded[0] - 0.25).abs() < 1e-4);
        assert!((decoded[4799] - 0.25).abs() < 1e-4);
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
        assert!((decoded[24_000] - 0.25).abs() < 0.01, "got {}", decoded[24_000]);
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
        engine.preload("a");
        let telemetry = AtomicTelemetry::new();
        let key = sound_id_hash("a");

        wait_until(&mut engine, |e| e.entries.get("a").is_some_and(|x| x.data.is_some()));
        assert_eq!(engine.play("a"), Some(TriggerOutcome::Started));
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
}
