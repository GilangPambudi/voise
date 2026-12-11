use crate::error::AudioError;
use crossbeam_channel::Sender;
use std::collections::VecDeque;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use voise_core::{
    AtomicTelemetry, AudioDeviceInfo, DeviceInventory, EngineCommand, EngineEvent, VoiseConfig,
};

const DF_OVERLOAD_AVG_US: u64 = 7000;
const DF_WINDOW_FRAMES: u32 = 150;
const PANIC_LIMIT: usize = 3;
const PANIC_WINDOW: Duration = Duration::from_secs(10);

#[derive(Debug, Clone)]
pub struct PiDriftController {
    target_fill: f64,
    kp: f64,
    ki: f64,
    integral: f64,
    min_ratio: f64,
    max_ratio: f64,
}

impl Default for PiDriftController {
    fn default() -> Self {
        Self::new(960.0)
    }
}

impl PiDriftController {
    pub fn new(target_fill: f64) -> Self {
        Self {
            target_fill,
            kp: 0.000_002_5,
            ki: 0.000_000_15,
            integral: 0.0,
            min_ratio: 0.995,
            max_ratio: 1.005,
        }
    }

    pub fn update(&mut self, current_fill_frames: usize) -> f64 {
        let error = self.target_fill - current_fill_frames as f64;
        self.integral = (self.integral + error).clamp(-20_000.0, 20_000.0);
        let ratio = 1.0 + self.kp * error + self.ki * self.integral;
        ratio.clamp(self.min_ratio, self.max_ratio)
    }

    pub fn reset(&mut self) {
        self.integral = 0.0;
    }
}

pub fn clamp_capture_overrun(
    consumer: &mut rtrb::Consumer<f32>,
    channels: usize,
    max_frames: usize,
) -> usize {
    let ch = channels.max(1);
    let max_samples = max_frames * ch;
    let avail = consumer.slots();
    if avail <= max_samples {
        return 0;
    }
    let excess_frames = (avail - max_samples) / ch;
    let drop_samples = excess_frames * ch;
    if drop_samples > 0
        && let Ok(chunk) = consumer.read_chunk(drop_samples)
    {
        chunk.commit_all();
    }
    drop_samples
}

pub fn is_loopback_blocked(
    inventory: &DeviceInventory,
    capture_id: Option<&str>,
    virtual_render_id: Option<&str>,
) -> bool {
    match (capture_id, virtual_render_id) {
        (Some(cap), Some(virt)) => inventory.is_loopback_conflict(cap, virt),
        _ => false,
    }
}

fn record_command(replay: &mut Vec<EngineCommand>, cmd: &EngineCommand) {
    let disc = std::mem::discriminant(cmd);
    replay.retain(|c| std::mem::discriminant(c) != disc);
    replay.push(cmd.clone());
}

fn format_changed(old: Option<&AudioDeviceInfo>, new: Option<&AudioDeviceInfo>) -> bool {
    match (old, new) {
        (Some(a), Some(b)) => a.sample_rate != b.sample_rate || a.channels != b.channels,
        _ => false,
    }
}

#[derive(Debug, Default)]
struct OverloadMeter {
    sum_us: u64,
    frames: u32,
}

impl OverloadMeter {
    fn record(&mut self, frame_us: u32) -> Option<u64> {
        self.sum_us += u64::from(frame_us);
        self.frames += 1;
        if self.frames < DF_WINDOW_FRAMES {
            return None;
        }
        let avg = self.sum_us / u64::from(self.frames);
        self.reset();
        Some(avg)
    }

    fn reset(&mut self) {
        self.sum_us = 0;
        self.frames = 0;
    }

    fn is_overloaded(avg_us: u64) -> bool {
        avg_us > DF_OVERLOAD_AVG_US
    }
}

#[derive(Debug, Default)]
struct PanicGuard {
    times: VecDeque<Instant>,
}

impl PanicGuard {
    fn record(&mut self, now: Instant) -> bool {
        self.times.push_back(now);
        while let Some(&oldest) = self.times.front()
            && now.duration_since(oldest) > PANIC_WINDOW
        {
            self.times.pop_front();
        }
        self.times.len() >= PANIC_LIMIT
    }
}

pub struct AudioEngineHandle {
    cmd_tx: Sender<EngineCommand>,
    worker: Option<JoinHandle<()>>,
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    hotplug: Option<crate::platform::hotplug::HotplugWatcher>,
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    sessions: Option<crate::platform::sessions::SessionWatcher>,
    #[cfg(target_os = "windows")]
    output_guard: Option<crate::platform::output_guard::OutputGuard>,
}

impl AudioEngineHandle {
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    pub fn start(
        initial_config: VoiseConfig,
        telemetry: Arc<AtomicTelemetry>,
        event_tx: Sender<EngineEvent>,
    ) -> Result<Self, AudioError> {
        platform_runner::start_engine(initial_config, telemetry, event_tx)
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    pub fn start(
        _initial_config: VoiseConfig,
        _telemetry: Arc<AtomicTelemetry>,
        _event_tx: Sender<EngineEvent>,
    ) -> Result<Self, AudioError> {
        Err(AudioError::StreamInit(
            "Voise audio engine supports Windows and Linux only".to_string(),
        ))
    }

    pub fn send(&self, cmd: EngineCommand) {
        let _ = self.cmd_tx.try_send(cmd);
    }

    pub fn shutdown(mut self) {
        self.shutdown_inner();
    }

    fn shutdown_inner(&mut self) {
        let _ = self.cmd_tx.try_send(EngineCommand::Shutdown);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        if let Some(hotplug) = self.hotplug.take() {
            hotplug.stop();
        }
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        if let Some(sessions) = self.sessions.take() {
            sessions.stop();
        }
        #[cfg(target_os = "windows")]
        if let Some(output_guard) = self.output_guard.take() {
            output_guard.stop();
        }
    }
}

impl Drop for AudioEngineHandle {
    fn drop(&mut self) {
        self.shutdown_inner();
    }
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
mod platform_runner {
    use super::*;
    use crate::cues::{MuteCues, cue_target, prepare_playback};
    use crate::diagnostic::{DiagnosticSession, StreamInfo};
    use crate::platform::capture::{CaptureStream, start_capture, start_capture_with};
    use crate::platform::hotplug::HotplugWatcher;
    use crate::platform::render::{RenderStream, start_render};
    use crate::platform::sessions::SessionWatcher;
    use crate::platform::{ComGuard, MmcssGuard, StreamKind, enumerate_devices};
    use crate::sounds::SoundEngine;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, OnceLock};
    use std::thread;
    use voise_core::{
        DenoiserEngine, INTERNAL_FRAME_SAMPLES, MixerGains, ModelLoadState, RouteStatus,
    };
    use voise_dsp::{InputResampler, SinkResampler, VoicePipeline};

    const RINGBUF_CAPACITY: usize = 4800 * 4;
    const MAX_CAPTURE_FRAMES: usize = 2400;
    const TARGET_RENDER_FILL_FRAMES: f64 = 1440.0;
    const MAX_FRAMES_PER_ITER: usize = 8;
    const MAX_FIFO_SAMPLES: usize = INTERNAL_FRAME_SAMPLES * 10;
    const KEEP_FIFO_SAMPLES: usize = INTERNAL_FRAME_SAMPLES * 3;
    const RETRY_FAST: Duration = Duration::from_secs(1);
    const RETRY_SLOW: Duration = Duration::from_secs(3);
    const MAX_FLAP_SHIFT: u32 = 4;
    const STABLE_STREAM: Duration = Duration::from_secs(10);
    const STARVE_LIMIT: Duration = Duration::from_millis(50);
    const STARVE_SLEEP: Duration = Duration::from_millis(5);
    const FAST_ATTEMPTS: u32 = 5;
    const AUDIO_STALL: Duration = Duration::from_secs(2);
    const LOOP_GAP: Duration = Duration::from_secs(5);
    const CUE_QUEUE_MS: usize = 100;
    const CUE_POLL: Duration = Duration::from_millis(5);
    const CUE_DEVICE_FLUSH: Duration = Duration::from_millis(150);
    const CUE_DEADLINE_SLACK: Duration = Duration::from_secs(3);
    const SOUND_MONITOR_GRACE: Duration = Duration::from_secs(10);
    const SOUND_MONITOR_FORCE_REBUILD: Duration = Duration::from_secs(20);

    struct ActiveCapture {
        _stream: CaptureStream,
        consumer: rtrb::Consumer<f32>,
        resampler: InputResampler,
        channels: usize,
        sample_rate: u32,
        device_id: String,
    }

    struct ActiveRender {
        _stream: RenderStream,
        producer: rtrb::Producer<f32>,
        resampler: SinkResampler,
        drift: PiDriftController,
        channels: usize,
        device_id: String,
    }

    struct Persist {
        config: VoiseConfig,
        hear_myself: bool,
        muted: bool,
        engine: DenoiserEngine,
        replay: Vec<EngineCommand>,
    }

    struct ReferenceCapture {
        _stream: CaptureStream,
        consumer: rtrb::Consumer<f32>,
        channels: usize,
        scratch: Vec<f32>,
    }

    impl ReferenceCapture {
        fn drain_into(&mut self, session: &mut DiagnosticSession) {
            let ch = self.channels.max(1);
            let avail = (self.consumer.slots() / ch) * ch;
            let n = avail.min(self.scratch.len() / ch * ch);
            if n == 0 {
                return;
            }
            if let Ok(chunk) = self.consumer.read_chunk(n) {
                let (first, second) = chunk.as_slices();
                let n1 = first.len();
                self.scratch[..n1].copy_from_slice(first);
                self.scratch[n1..n].copy_from_slice(second);
                chunk.commit_all();
                session.push_reference(&self.scratch[..n]);
            }
        }
    }

    struct ActiveDiagnostic {
        session: DiagnosticSession,
        reference: Option<ReferenceCapture>,
    }

    fn begin_diagnostic(
        dir: &str,
        cap: &ActiveCapture,
        inventory: &DeviceInventory,
    ) -> ActiveDiagnostic {
        let started = Instant::now();
        let raw_name = inventory
            .find_capture(&cap.device_id)
            .map_or_else(|| cap.device_id.clone(), |d| d.name.clone());
        let raw_info = StreamInfo::new(
            "raw mic capture (diag_raw.wav)",
            raw_name,
            cap.device_id.clone(),
            cap.sample_rate,
            cap.channels as u16,
            0,
        );

        let voicemod = inventory
            .capture
            .iter()
            .find(|d| d.name.to_lowercase().contains("voicemod"));
        let mut reference = None;
        let mut reference_info = None;
        let mut note = String::new();
        match voicemod {
            None => {
                note.push_str(
                    "No capture endpoint with \"Voicemod\" in its name was found; reference recording skipped.",
                );
            }
            Some(dev) => {
                let (prod, cons) = rtrb::RingBuffer::new(RINGBUF_CAPACITY);
                let (ref_event_tx, _ref_event_rx) = crossbeam_channel::bounded::<EngineEvent>(4);
                let (ref_err_tx, _ref_err_rx) = crossbeam_channel::bounded::<StreamKind>(4);
                match start_capture_with(&dev.id, false, false, prod, ref_event_tx, ref_err_tx) {
                    Ok((stream, rate, ch)) => {
                        reference_info = Some(StreamInfo::new(
                            "voicemod reference capture (diag_ref_voicemod.wav)",
                            dev.name.clone(),
                            dev.id.clone(),
                            rate,
                            ch,
                            started.elapsed().as_millis(),
                        ));
                        reference = Some(ReferenceCapture {
                            _stream: stream,
                            consumer: cons,
                            channels: usize::from(ch),
                            scratch: vec![0.0_f32; 8192],
                        });
                    }
                    Err(err) => {
                        note.push_str(&format!(
                            "Voicemod endpoint \"{}\" could not be opened: {err}",
                            dev.name
                        ));
                    }
                }
            }
        }

        ActiveDiagnostic {
            session: DiagnosticSession::new(
                std::path::PathBuf::from(dir),
                started,
                raw_info,
                reference_info,
                note,
            ),
            reference,
        }
    }

    fn diagnostic_header(
        persist: &Persist,
        telemetry: &AtomicTelemetry,
        pipeline: &VoicePipeline,
    ) -> String {
        let snap = telemetry.snapshot();
        let mut text = String::new();
        text.push_str(&format!(
            "denoiser engine (selected): {}\ndeep filter loaded: {}\nxrun count: {}\nactive capture sample rate: {}\nactive latency ms: {}\n\n",
            persist.engine.display_name(),
            pipeline.has_deep_filter(),
            snap.xrun_count,
            snap.active_sample_rate,
            snap.active_latency_ms,
        ));
        text.push_str(&format!("config at engine start:\n{:#?}\n\n", persist.config));
        text.push_str("runtime commands (latest of each kind, includes sliders):\n");
        for cmd in &persist.replay {
            text.push_str(&format!("{cmd:?}\n"));
        }
        text
    }

    fn finish_diagnostic(
        diag: ActiveDiagnostic,
        header: String,
        event_tx: &Sender<EngineEvent>,
    ) {
        let ActiveDiagnostic { session, reference } = diag;
        drop(reference);
        let events = event_tx.clone();
        let spawned = thread::Builder::new()
            .name("voise-diag-writer".to_string())
            .spawn(move || {
                let message = match session.write_all(&header) {
                    Ok(()) => format!("Saved test recording to {}", session.dir().display()),
                    Err(err) => format!("Test recording failed: {err}"),
                };
                let _ = events.try_send(EngineEvent::DiagnosticFinished(message));
            });
        if spawned.is_err() {
            let _ = event_tx.try_send(EngineEvent::DiagnosticFinished(
                "Test recording failed: could not start writer thread".to_string(),
            ));
        }
    }

    fn update_virtual_capture_watch(
        inventory: &DeviceInventory,
        id_handle: &Arc<Mutex<Option<String>>>,
    ) {
        let virt_cap = inventory
            .find_virtual_loopback_capture()
            .map(|d| d.id.clone());
        if let Ok(mut guard) = id_handle.lock() {
            *guard = virt_cap;
        }
    }

    fn build_capture(
        device_id: &str,
        bypass_windows_fx: bool,
        telemetry: &Arc<AtomicTelemetry>,
        event_tx: &Sender<EngineEvent>,
        err_tx: &Sender<StreamKind>,
    ) -> Option<ActiveCapture> {
        let (prod, cons) = rtrb::RingBuffer::new(RINGBUF_CAPACITY);
        let (stream, rate, ch) = start_capture(
            device_id,
            bypass_windows_fx,
            prod,
            event_tx.clone(),
            err_tx.clone(),
        )
        .ok()?;
        match InputResampler::new(rate) {
            Ok(resampler) => {
                telemetry.set_active_sample_rate(rate);
                Some(ActiveCapture {
                    _stream: stream,
                    consumer: cons,
                    resampler,
                    channels: ch as usize,
                    sample_rate: rate,
                    device_id: device_id.to_string(),
                })
            }
            Err(_) => {
                stream.stop();
                None
            }
        }
    }

    fn build_render(
        device_id: &str,
        kind: StreamKind,
        telemetry: &Arc<AtomicTelemetry>,
        err_tx: &Sender<StreamKind>,
    ) -> Option<ActiveRender> {
        let (prod, cons) = rtrb::RingBuffer::new(RINGBUF_CAPACITY);
        let (stream, rate, ch) =
            start_render(device_id, cons, Arc::clone(telemetry), kind, err_tx.clone()).ok()?;
        match SinkResampler::new(rate) {
            Ok(resampler) => Some(ActiveRender {
                _stream: stream,
                producer: prod,
                resampler,
                drift: PiDriftController::new(TARGET_RENDER_FILL_FRAMES),
                channels: ch as usize,
                device_id: device_id.to_string(),
            }),
            Err(_) => {
                stream.stop();
                None
            }
        }
    }

    fn play_cue(device_id: String, cue: Arc<[f32]>, gain: f32, stop: Arc<AtomicBool>) {
        let (mut producer, consumer) = rtrb::RingBuffer::new(RINGBUF_CAPACITY);
        let (err_tx, _err_rx) = crossbeam_channel::bounded::<StreamKind>(1);
        let Ok((stream, rate, channels)) = start_render(
            &device_id,
            consumer,
            Arc::new(AtomicTelemetry::default()),
            StreamKind::Monitor,
            err_tx,
        ) else {
            return;
        };
        let ch = usize::from(channels).max(1);
        let samples = prepare_playback(&cue, rate, ch, gain);
        let max_queued =
            ((rate as usize * CUE_QUEUE_MS / 1000).max(1) * ch).min(RINGBUF_CAPACITY / 2);
        let frames = (samples.len() / ch) as u64;
        let deadline = Instant::now()
            + Duration::from_millis(frames * 1000 / u64::from(rate.max(1)))
            + CUE_DEADLINE_SLACK;
        let live = || {
            !stop.load(Ordering::Acquire) && !stream.is_finished() && Instant::now() < deadline
        };

        let mut written = 0;
        while written < samples.len() && live() {
            let queued = RINGBUF_CAPACITY - producer.slots();
            let room = max_queued.saturating_sub(queued) / ch * ch;
            let n = room.min(samples.len() - written);
            for &sample in &samples[written..written + n] {
                let _ = producer.push(sample);
            }
            written += n;
            thread::sleep(CUE_POLL);
        }
        while producer.slots() < RINGBUF_CAPACITY && live() {
            thread::sleep(CUE_POLL);
        }
        if !stop.load(Ordering::Acquire) {
            thread::sleep(CUE_DEVICE_FLUSH);
        }
    }

    fn trigger_mute_cue(
        muted: bool,
        persist: &Persist,
        inventory: &DeviceInventory,
        cues: &OnceLock<MuteCues>,
        cancel: &mut Option<Arc<AtomicBool>>,
    ) {
        let Some(device_id) = cue_target(inventory, &persist.config) else {
            return;
        };
        if let Some(previous) = cancel.take() {
            previous.store(true, Ordering::Release);
        }
        let cue = cues
            .get()
            .map_or_else(|| MuteCues::synthesized().select(muted), |c| c.select(muted));
        let gain = MixerGains::slider_to_linear(persist.config.mixer.master_monitor);
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let spawned = thread::Builder::new()
            .name("voise-cue".to_string())
            .spawn(move || play_cue(device_id, cue, gain, thread_stop));
        if spawned.is_ok() {
            *cancel = Some(stop);
        }
    }

    pub fn start_engine(
        config: VoiseConfig,
        telemetry: Arc<AtomicTelemetry>,
        event_tx: Sender<EngineEvent>,
    ) -> Result<AudioEngineHandle, AudioError> {
        let (cmd_tx, cmd_rx) = crossbeam_channel::bounded::<EngineCommand>(256);
        let (hotplug_tx, hotplug_rx) = crossbeam_channel::bounded::<()>(8);
        let (stream_err_tx, stream_err_rx) = crossbeam_channel::bounded::<StreamKind>(16);

        let hotplug = HotplugWatcher::start(hotplug_tx)?;
        let sessions = SessionWatcher::start(event_tx.clone())?;
        let session_id_handle = sessions.id_handle();

        #[cfg(target_os = "windows")]
        let output_guard = crate::platform::output_guard::OutputGuard::start(
            config.guard_default_output,
            config.monitor_device_id.clone(),
            config.virtual_device_id.clone(),
        );
        #[cfg(target_os = "windows")]
        let guard_shared = output_guard.shared();

        let (df_tx, df_rx) = crossbeam_channel::bounded(1);
        let (drop_tx, drop_rx) = crossbeam_channel::unbounded();

        let spawn_loader = {
            let loader_events = event_tx.clone();
            move || {
                let df_tx = df_tx.clone();
                let loader_events = loader_events.clone();
                let _ = thread::Builder::new()
                    .name("voise-df-loader".to_string())
                    .spawn(move || {
                        let _ = loader_events.try_send(EngineEvent::DeepFilterLoadState(
                            ModelLoadState::Loading,
                        ));
                        match voise_dsp::load_deep_filter_model() {
                            Ok(model) => {
                                let _ = df_tx.try_send(model);
                                let _ = loader_events.try_send(EngineEvent::DeepFilterLoadState(
                                    ModelLoadState::Ready,
                                ));
                            }
                            Err(err) => {
                                let _ = loader_events.try_send(EngineEvent::DeepFilterLoadState(
                                    ModelLoadState::Failed(err.to_string()),
                                ));
                            }
                        }
                    });
            }
        };
        spawn_loader();

        let _ = thread::Builder::new()
            .name("voise-dropper".to_string())
            .spawn(move || {
                while let Ok(old_obj) = drop_rx.recv() {
                    drop(old_obj);
                }
            });

        let cues: Arc<OnceLock<MuteCues>> = Arc::new(OnceLock::new());
        {
            let cues = Arc::clone(&cues);
            let _ = thread::Builder::new()
                .name("voise-cue-loader".to_string())
                .spawn(move || {
                    let _ = cues.set(MuteCues::load());
                });
        }

        let worker = thread::Builder::new()
            .name("voise-dsp".to_string())
            .spawn(move || {
                let _com = ComGuard::new_mta();
                let _mmcss = MmcssGuard::audio_normal();

                let mut persist = Persist {
                    engine: config.denoiser_engine,
                    hear_myself: false,
                    muted: false,
                    replay: Vec::with_capacity(32),
                    config,
                };
                let mut panic_guard = PanicGuard::default();
                let mut sounds = SoundEngine::start(event_tx.clone());
                if let Some(dir) = VoiseConfig::sounds_dir() {
                    sounds.apply_defs(
                        persist
                            .config
                            .soundboard
                            .iter()
                            .map(|entry| entry.to_def(&dir))
                            .collect(),
                    );
                }

                loop {
                    let outcome = catch_unwind(AssertUnwindSafe(|| {
                        let mut pipeline = VoicePipeline::new(&persist.config);
                        for cmd in &persist.replay {
                            pipeline.apply_command(cmd);
                        }
                        let mut inventory = enumerate_devices().unwrap_or_default();
                        update_virtual_capture_watch(&inventory, &session_id_handle);
                        let _ = event_tx.try_send(EngineEvent::DevicesUpdated(inventory.clone()));

                        let mut capture: Option<ActiveCapture> = None;
                        let mut virtual_render: Option<ActiveRender> = None;
                        let mut monitor_render: Option<ActiveRender> = None;
                        let mut route_status = RouteStatus::Reconnecting;
                        let mut status_delivered = false;
                        let mut needs_rebuild = true;
                        let mut failed_attempts: u32 = 0;
                        let mut flap: u32 = 0;
                        let mut busy_since = Instant::now();
                        let mut monitor_resolvable = false;
                        let mut voice_monitor_blocked = false;
                        let mut last_reconnect_attempt = Instant::now() - Duration::from_secs(5);
                        let mut last_audio = Instant::now();
                        let mut last_tick = Instant::now();
                        let mut overload = OverloadMeter::default();
                        let mut diag: Option<ActiveDiagnostic> = None;
                        let mut cue_cancel: Option<Arc<AtomicBool>> = None;
                        let mut sound_monitor_until = Instant::now();
                        let mut sfx_480 = [0.0_f32; INTERNAL_FRAME_SAMPLES];

                        let mut cap_interleaved = vec![0.0_f32; 4096];
                        let mut mono_48k = Vec::with_capacity(4096);
                        let mut frame_fifo: VecDeque<f32> = VecDeque::with_capacity(8192);
                        let mut in_480 = [0.0_f32; INTERNAL_FRAME_SAMPLES];
                        let mut out_virt_480 = [0.0_f32; INTERNAL_FRAME_SAMPLES];
                        let mut out_mon_480 = [0.0_f32; INTERNAL_FRAME_SAMPLES];
                        let mut virt_interleaved = Vec::with_capacity(4096);
                        let mut mon_interleaved = Vec::with_capacity(4096);

                        loop {
                            while let Ok(cmd) = cmd_rx.try_recv() {
                                match cmd {
                                    EngineCommand::Shutdown => {
                                        return;
                                    }
                                    EngineCommand::SetInputDevice(id) => {
                                        persist.config.input_device_id = id;
                                        capture = None;
                                        frame_fifo.clear();
                                        needs_rebuild = true;
                                        failed_attempts = 0;
                                        flap = 0;
                                    }
                                    EngineCommand::SetVirtualOutputDevice(id) => {
                                        persist.config.virtual_sink_explicit = id.is_some();
                                        persist.config.virtual_device_id = id;
                                        virtual_render = None;
                                        needs_rebuild = true;
                                        failed_attempts = 0;
                                        flap = 0;
                                    }
                                    EngineCommand::SetMonitorOutputDevice(id) => {
                                        #[cfg(target_os = "windows")]
                                        guard_shared.set_preferred_output(id.clone());
                                        persist.config.monitor_device_id = id;
                                        monitor_render = None;
                                        needs_rebuild = true;
                                        failed_attempts = 0;
                                        flap = 0;
                                    }
                                    EngineCommand::SetBypassWindowsFx(bypass) => {
                                        if persist.config.bypass_windows_fx != bypass {
                                            persist.config.bypass_windows_fx = bypass;
                                            capture = None;
                                            frame_fifo.clear();
                                            needs_rebuild = true;
                                        }
                                    }
                                    EngineCommand::SetHearMyself(enabled) => {
                                        if persist.hear_myself != enabled {
                                            persist.hear_myself = enabled;
                                            if enabled || !sounds.is_idle() {
                                                needs_rebuild = true;
                                            } else {
                                                monitor_render = None;
                                            }
                                        }
                                        pipeline.apply_command(&EngineCommand::SetHearMyself(
                                            enabled && !voice_monitor_blocked,
                                        ));
                                        record_command(&mut persist.replay, &cmd);
                                    }
                                    EngineCommand::SetDenoiserEngine(engine) => {
                                        persist.engine = engine;
                                        persist.config.denoiser_engine = engine;
                                        overload.reset();
                                        pipeline.apply_command(&cmd);
                                        record_command(&mut persist.replay, &cmd);
                                    }
                                    EngineCommand::RefreshDevices => {
                                        if let Ok(inv) = enumerate_devices() {
                                            inventory = inv;
                                            update_virtual_capture_watch(
                                                &inventory,
                                                &session_id_handle,
                                            );
                                            let _ = event_tx.try_send(EngineEvent::DevicesUpdated(
                                                inventory.clone(),
                                            ));
                                            needs_rebuild = true;
                                            failed_attempts = 0;
                                        }
                                    }
                                    EngineCommand::StartDiagnosticCapture { dir } => {
                                        if diag.is_some() {
                                            let _ = event_tx.try_send(
                                                EngineEvent::DiagnosticFinished(
                                                    "A test recording is already running."
                                                        .to_string(),
                                                ),
                                            );
                                        } else if let Some(cap) = capture.as_ref() {
                                            diag = Some(begin_diagnostic(&dir, cap, &inventory));
                                        } else {
                                            let _ = event_tx.try_send(
                                                EngineEvent::DiagnosticFinished(
                                                    "Test recording needs an active microphone."
                                                        .to_string(),
                                                ),
                                            );
                                        }
                                    }
                                    EngineCommand::SetMuted(muted) => {
                                        let changed = persist.muted != muted;
                                        persist.muted = muted;
                                        pipeline.apply_command(&cmd);
                                        record_command(&mut persist.replay, &cmd);
                                        if changed && persist.config.mute_sound_cues {
                                            trigger_mute_cue(
                                                muted,
                                                &persist,
                                                &inventory,
                                                &cues,
                                                &mut cue_cancel,
                                            );
                                        }
                                    }
                                    EngineCommand::SetMuteSoundCues(enabled) => {
                                        persist.config.mute_sound_cues = enabled;
                                    }
                                    EngineCommand::SetGuardDefaultOutput(enabled) => {
                                        persist.config.guard_default_output = enabled;
                                        #[cfg(target_os = "windows")]
                                        guard_shared.set_enabled(enabled);
                                    }
                                    EngineCommand::SetMixerGains(gains) => {
                                        persist.config.mixer = gains.clamped();
                                        pipeline.apply_command(&cmd);
                                        record_command(&mut persist.replay, &cmd);
                                    }
                                    EngineCommand::SetSounds(defs) => {
                                        sounds.apply_defs(defs);
                                        sounds.publish(&telemetry);
                                    }
                                    EngineCommand::PreloadSound(id) => {
                                        sounds.preload(&id);
                                    }
                                    EngineCommand::PlaySound(id) => {
                                        if monitor_render.is_none() {
                                            last_reconnect_attempt =
                                                Instant::now() - SOUND_MONITOR_FORCE_REBUILD;
                                        }
                                        sound_monitor_until = Instant::now() + SOUND_MONITOR_GRACE;
                                        sounds.play(&id);
                                        sounds.publish(&telemetry);
                                    }
                                    EngineCommand::StopAllSounds => {
                                        sounds.stop_all();
                                        sounds.publish(&telemetry);
                                    }
                                    other => {
                                        pipeline.apply_command(&other);
                                        record_command(&mut persist.replay, &other);
                                    }
                                }
                            }

                            sounds.poll();
                            let sounds_busy = !sounds.is_idle() || sounds.has_pending_play();
                            if sounds_busy {
                                sound_monitor_until = Instant::now() + SOUND_MONITOR_GRACE;
                            }
                            let want_monitor =
                                persist.hear_myself || Instant::now() < sound_monitor_until;
                            if !want_monitor && monitor_render.is_some() {
                                monitor_render = None;
                            }

                            if let Ok(df) = df_rx.try_recv()
                                && let Some(old) = pipeline.install_deep_filter(df)
                            {
                                let _ = drop_tx.try_send(old);
                            }

                            let mut hotplug_fired = false;
                            while hotplug_rx.try_recv().is_ok() {
                                hotplug_fired = true;
                            }
                            if hotplug_fired {
                                failed_attempts = 0;
                                if let Ok(inv) = enumerate_devices() {
                                    if let Some(cap) = capture.as_ref()
                                        && format_changed(
                                            inventory.find_capture(&cap.device_id),
                                            inv.find_capture(&cap.device_id),
                                        )
                                    {
                                        capture = None;
                                        frame_fifo.clear();
                                    }
                                    if let Some(virt) = virtual_render.as_ref()
                                        && format_changed(
                                            inventory.find_render(&virt.device_id),
                                            inv.find_render(&virt.device_id),
                                        )
                                    {
                                        virtual_render = None;
                                    }
                                    if let Some(mon) = monitor_render.as_ref()
                                        && format_changed(
                                            inventory.find_render(&mon.device_id),
                                            inv.find_render(&mon.device_id),
                                        )
                                    {
                                        monitor_render = None;
                                    }
                                    inventory = inv;
                                    update_virtual_capture_watch(&inventory, &session_id_handle);
                                    let _ = event_tx
                                        .try_send(EngineEvent::DevicesUpdated(inventory.clone()));
                                }
                                needs_rebuild = true;
                            }

                            let mut stream_failed = false;
                            while let Ok(kind) = stream_err_rx.try_recv() {
                                match kind {
                                    StreamKind::Capture => {
                                        capture = None;
                                        frame_fifo.clear();
                                    }
                                    StreamKind::Virtual => virtual_render = None,
                                    StreamKind::Monitor => monitor_render = None,
                                }
                                stream_failed = true;
                            }
                            if capture.as_ref().is_some_and(|c| c._stream.is_finished()) {
                                capture = None;
                                frame_fifo.clear();
                                stream_failed = true;
                            }
                            if virtual_render
                                .as_ref()
                                .is_some_and(|r| r._stream.is_finished())
                            {
                                virtual_render = None;
                                stream_failed = true;
                            }
                            if monitor_render
                                .as_ref()
                                .is_some_and(|r| r._stream.is_finished())
                            {
                                monitor_render = None;
                                stream_failed = true;
                            }
                            if stream_failed {
                                needs_rebuild = true;
                                failed_attempts = 0;
                                flap = if last_reconnect_attempt.elapsed() < STABLE_STREAM {
                                    (flap + 1).min(MAX_FLAP_SHIFT)
                                } else {
                                    0
                                };
                            }

                            let now = Instant::now();
                            if now.duration_since(last_tick) > LOOP_GAP
                                || (capture.is_some()
                                    && now.duration_since(last_audio) > AUDIO_STALL)
                            {
                                capture = None;
                                virtual_render = None;
                                monitor_render = None;
                                frame_fifo.clear();
                                needs_rebuild = true;
                                failed_attempts = 0;
                                last_audio = now;
                                flap = if last_reconnect_attempt.elapsed() < STABLE_STREAM {
                                    (flap + 1).min(MAX_FLAP_SHIFT)
                                } else {
                                    0
                                };
                            }
                            last_tick = now;

                            let monitor_retry = want_monitor
                                && monitor_resolvable
                                && monitor_render.is_none();
                            let retry_base = if needs_rebuild || failed_attempts <= FAST_ATTEMPTS {
                                RETRY_FAST
                            } else {
                                RETRY_SLOW
                            };
                            let retry_interval =
                                (retry_base * (1u32 << flap)).min(Duration::from_secs(16));

                            if (needs_rebuild
                                || capture.is_none()
                                || virtual_render.is_none()
                                || monitor_retry)
                                && last_reconnect_attempt.elapsed() >= retry_interval
                            {
                                last_reconnect_attempt = Instant::now();
                                needs_rebuild = false;

                                if (capture.is_none() || virtual_render.is_none())
                                    && let Ok(fresh) = enumerate_devices()
                                    && fresh != inventory
                                {
                                    inventory = fresh;
                                    update_virtual_capture_watch(&inventory, &session_id_handle);
                                    let _ = event_tx
                                        .try_send(EngineEvent::DevicesUpdated(inventory.clone()));
                                }

                                let resolved_cap = inventory
                                    .resolve_capture(persist.config.input_device_id.as_deref())
                                    .map(|d| d.id.clone());
                                let mic_missing = persist.config.input_device_id.is_some()
                                    && resolved_cap.is_none();

                                let resolved_virt = inventory
                                    .resolve_virtual_sink(
                                        persist.config.virtual_device_id.as_deref(),
                                        persist.config.virtual_sink_explicit,
                                    )
                                    .map(|d| d.id.clone());
                                #[cfg(target_os = "windows")]
                                guard_shared.set_voise_sink(resolved_virt.clone());

                                let resolved_mon = inventory
                                    .resolve_monitor(persist.config.monitor_device_id.as_deref())
                                    .map(|d| d.id.clone());
                                monitor_resolvable = resolved_mon.is_some();
                                let blocked = resolved_mon
                                    .as_deref()
                                    .and_then(|id| inventory.find_render(id))
                                    .is_some_and(|d| {
                                        !DeviceInventory::voice_monitor_allowed(
                                            &d.name,
                                            persist.config.monitor_device_id.is_some(),
                                        )
                                    });
                                if blocked != voice_monitor_blocked {
                                    voice_monitor_blocked = blocked;
                                    pipeline.apply_command(&EngineCommand::SetHearMyself(
                                        persist.hear_myself && !blocked,
                                    ));
                                }

                                let new_status = if is_loopback_blocked(
                                    &inventory,
                                    resolved_cap.as_deref(),
                                    resolved_virt.as_deref(),
                                ) {
                                    capture = None;
                                    virtual_render = None;
                                    RouteStatus::LoopbackBlocked
                                } else if resolved_virt.is_none() {
                                    virtual_render = None;
                                    RouteStatus::VirtualCableMissing
                                } else {
                                    if capture.as_ref().map(|c| c.device_id.as_str())
                                        != resolved_cap.as_deref()
                                    {
                                        capture = None;
                                        frame_fifo.clear();
                                        if let Some(cap_id) = resolved_cap.as_deref() {
                                            capture = build_capture(
                                                cap_id,
                                                persist.config.bypass_windows_fx,
                                                &telemetry,
                                                &event_tx,
                                                &stream_err_tx,
                                            );
                                            if capture.is_some() {
                                                last_audio = Instant::now();
                                            }
                                        }
                                    }

                                    if virtual_render.as_ref().map(|r| r.device_id.as_str())
                                        != resolved_virt.as_deref()
                                    {
                                        virtual_render = None;
                                        if let Some(virt_id) = resolved_virt.as_deref() {
                                            virtual_render = build_render(
                                                virt_id,
                                                StreamKind::Virtual,
                                                &telemetry,
                                                &stream_err_tx,
                                            );
                                        }
                                    }

                                    if want_monitor {
                                        if monitor_render.as_ref().map(|r| r.device_id.as_str())
                                            != resolved_mon.as_deref()
                                        {
                                            monitor_render = None;
                                            if let Some(mon_id) = resolved_mon.as_deref() {
                                                monitor_render = build_render(
                                                    mon_id,
                                                    StreamKind::Monitor,
                                                    &telemetry,
                                                    &stream_err_tx,
                                                );
                                            }
                                        }
                                    } else {
                                        monitor_render = None;
                                    }

                                    if capture.is_some() && virtual_render.is_some() {
                                        RouteStatus::Active
                                    } else if mic_missing {
                                        RouteStatus::DeviceError(
                                            "Microphone disconnected".to_string(),
                                        )
                                    } else {
                                        RouteStatus::Reconnecting
                                    }
                                };

                                if capture.is_some() && virtual_render.is_some() {
                                    failed_attempts = 0;
                                } else {
                                    failed_attempts = failed_attempts.saturating_add(1);
                                }

                                if new_status != route_status {
                                    route_status = new_status;
                                    status_delivered = false;
                                }
                            }

                            if !status_delivered
                                && event_tx
                                    .try_send(EngineEvent::RouteStatusChanged(
                                        route_status.clone(),
                                    ))
                                    .is_ok()
                            {
                                status_delivered = true;
                            }

                            let mut processed_any = false;
                            let mut backlog = false;
                            if let Some(active) = diag.as_mut()
                                && let Some(reference) = active.reference.as_mut()
                            {
                                reference.drain_into(&mut active.session);
                            }

                            if let Some(cap) = capture.as_mut() {
                                let _ = clamp_capture_overrun(
                                    &mut cap.consumer,
                                    cap.channels,
                                    MAX_CAPTURE_FRAMES,
                                );
                                let avail_samples =
                                    (cap.consumer.slots() / cap.channels) * cap.channels;
                                let to_read = avail_samples
                                    .min(cap_interleaved.len() / cap.channels * cap.channels);
                                if to_read > 0 {
                                    if let Ok(chunk) = cap.consumer.read_chunk(to_read) {
                                        let (first, second) = chunk.as_slices();
                                        let n1 = first.len();
                                        cap_interleaved[..n1].copy_from_slice(first);
                                        cap_interleaved[n1..to_read].copy_from_slice(second);
                                        chunk.commit_all();
                                    }
                                    if let Some(active) = diag.as_mut() {
                                        active.session.push_raw(&cap_interleaved[..to_read]);
                                    }
                                    mono_48k.clear();
                                    cap.resampler.push_interleaved(
                                        &cap_interleaved[..to_read],
                                        cap.channels,
                                        &mut mono_48k,
                                    );
                                    for &s in &mono_48k {
                                        frame_fifo.push_back(s);
                                    }
                                    telemetry.set_active_sample_rate(cap.sample_rate);
                                }

                                if frame_fifo.len() > MAX_FIFO_SAMPLES {
                                    for _ in 0..(frame_fifo.len() - KEEP_FIFO_SAMPLES) {
                                        frame_fifo.pop_front();
                                    }
                                }

                                let mut frames_done = 0;
                                while frame_fifo.len() >= INTERNAL_FRAME_SAMPLES
                                    && frames_done < MAX_FRAMES_PER_ITER
                                {
                                    frames_done += 1;
                                    processed_any = true;
                                    for slot in &mut in_480 {
                                        *slot = frame_fifo.pop_front().unwrap_or(0.0);
                                    }

                                    if let Some(active) = diag.as_mut() {
                                        active.session.push_in48(&in_480);
                                    }
                                    let sfx_active = sounds.render(&mut sfx_480);
                                    let start = Instant::now();
                                    pipeline.process_frame(
                                        &in_480,
                                        if sfx_active { Some(&sfx_480) } else { None },
                                        &mut out_virt_480,
                                        &mut out_mon_480,
                                        &telemetry,
                                    );
                                    let elapsed_us = start.elapsed().as_micros() as u32;
                                    if let Some(active) = diag.as_mut() {
                                        active.session.push_out(&out_virt_480, elapsed_us);
                                    }
                                    telemetry.set_process_time_us(elapsed_us);
                                    telemetry.set_active_latency_ms(
                                        pipeline.active_algorithmic_latency_ms() + 15,
                                    );

                                    if persist.engine == DenoiserEngine::DeepFilterNet3
                                        && pipeline.has_deep_filter()
                                    {
                                        if let Some(avg_us) = overload.record(elapsed_us)
                                            && OverloadMeter::is_overloaded(avg_us)
                                        {
                                            persist.engine = DenoiserEngine::Rnnoise;
                                            persist.config.denoiser_engine =
                                                DenoiserEngine::Rnnoise;
                                            let switch = EngineCommand::SetDenoiserEngine(
                                                DenoiserEngine::Rnnoise,
                                            );
                                            pipeline.apply_command(&switch);
                                            record_command(&mut persist.replay, &switch);
                                            let _ = event_tx.try_send(
                                                EngineEvent::DenoiserFallback {
                                                    from: DenoiserEngine::DeepFilterNet3,
                                                    to: DenoiserEngine::Rnnoise,
                                                    reason: format!(
                                                        "average {avg_us} us per 10 ms frame"
                                                    ),
                                                },
                                            );
                                        }
                                    } else {
                                        overload.reset();
                                    }

                                    if let Some(virt) = virtual_render.as_mut() {
                                        push_to_render(virt, &out_virt_480, &mut virt_interleaved);
                                    }
                                    if let Some(mon) = monitor_render.as_mut() {
                                        push_to_render(mon, &out_mon_480, &mut mon_interleaved);
                                    }
                                }
                                sounds.publish(&telemetry);
                                backlog = frame_fifo.len() >= INTERNAL_FRAME_SAMPLES;
                            }

                            if processed_any {
                                last_audio = Instant::now();
                            }

                            if let Some(done) = diag.take_if(|d| d.session.is_done()) {
                                let header = diagnostic_header(&persist, &telemetry, &pipeline);
                                finish_diagnostic(done, header, &event_tx);
                            }

                            if backlog && busy_since.elapsed() < STARVE_LIMIT {
                                continue;
                            }
                            thread::sleep(if backlog {
                                STARVE_SLEEP
                            } else {
                                Duration::from_millis(2)
                            });
                            busy_since = Instant::now();
                        }
                    }));

                    match outcome {
                        Ok(()) => return,
                        Err(_) => {
                            if panic_guard.record(Instant::now()) {
                                let _ = event_tx.try_send(EngineEvent::RouteStatusChanged(
                                    RouteStatus::DeviceError(
                                        "Audio engine stopped after repeated internal errors"
                                            .to_string(),
                                    ),
                                ));
                                while let Ok(cmd) = cmd_rx.recv() {
                                    if matches!(cmd, EngineCommand::Shutdown) {
                                        break;
                                    }
                                }
                                return;
                            }
                            let _ = event_tx.try_send(EngineEvent::RouteStatusChanged(
                                RouteStatus::DeviceError(
                                    "Audio engine restarted after an internal error".to_string(),
                                ),
                            ));
                            spawn_loader();
                            while stream_err_rx.try_recv().is_ok() {}
                            thread::sleep(Duration::from_millis(250));
                        }
                    }
                }
            })?;

        Ok(AudioEngineHandle {
            cmd_tx,
            worker: Some(worker),
            hotplug: Some(hotplug),
            sessions: Some(sessions),
            #[cfg(target_os = "windows")]
            output_guard: Some(output_guard),
        })
    }

    fn push_to_render(
        render: &mut ActiveRender,
        mono_480: &[f32; INTERNAL_FRAME_SAMPLES],
        scratch: &mut Vec<f32>,
    ) {
        let capacity = RINGBUF_CAPACITY;
        let used_samples = capacity.saturating_sub(render.producer.slots());
        let used_frames = used_samples / render.channels.max(1);
        let ratio = render.drift.update(used_frames);
        render.resampler.set_drift_ratio(ratio);

        scratch.clear();
        render.resampler.process_mono_to_interleaved(
            mono_480,
            render.channels,
            scratch,
        );

        let writable = render.producer.slots().min(scratch.len());
        if writable > 0
            && let Ok(mut chunk) = render.producer.write_chunk(writable)
        {
            let (first, second) = chunk.as_mut_slices();
            let n1 = first.len();
            first.copy_from_slice(&scratch[..n1]);
            second.copy_from_slice(&scratch[n1..writable]);
            chunk.commit_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use voise_core::{DeviceKind, EqParams, MixerGains};

    fn dev(id: &str, rate: u32, channels: u16) -> AudioDeviceInfo {
        AudioDeviceInfo {
            id: id.into(),
            name: id.into(),
            kind: DeviceKind::Render,
            sample_rate: rate,
            channels,
            is_default: false,
        }
    }

    #[test]
    fn pi_drift_controller_tracks_direction_and_clamps() {
        let mut pi = PiDriftController::new(960.0);
        let high_fill_ratio = pi.update(1920);
        assert!(high_fill_ratio < 1.0);
        assert!(high_fill_ratio >= 0.995);

        pi.reset();
        let low_fill_ratio = pi.update(0);
        assert!(low_fill_ratio > 1.0);
        assert!(low_fill_ratio <= 1.005);

        for _ in 0..5000 {
            let r = pi.update(0);
            assert!((0.995..=1.005).contains(&r));
        }
    }

    #[test]
    fn overrun_clamping_drops_excess_samples() {
        let (mut prod, mut cons) = rtrb::RingBuffer::new(8192);
        let input = vec![0.25_f32; 6000];
        let mut chunk = prod.write_chunk(input.len()).expect("write");
        chunk.as_mut_slices().0.copy_from_slice(&input);
        chunk.commit_all();

        let dropped = clamp_capture_overrun(&mut cons, 2, 2400);
        assert_eq!(dropped, 1200);
        assert_eq!(cons.slots(), 4800);
    }

    #[test]
    fn loopback_conflict_blocks_cable_output_to_cable_input() {
        let inv = DeviceInventory {
            capture: vec![
                AudioDeviceInfo {
                    id: "mic".into(),
                    name: "Microphone (KiiP M9)".into(),
                    kind: DeviceKind::Capture,
                    sample_rate: 48_000,
                    channels: 2,
                    is_default: true,
                },
                AudioDeviceInfo {
                    id: "cable-out".into(),
                    name: "CABLE Output (VB-Audio Virtual Cable)".into(),
                    kind: DeviceKind::Capture,
                    sample_rate: 48_000,
                    channels: 2,
                    is_default: false,
                },
            ],
            render: vec![AudioDeviceInfo {
                id: "cable-in".into(),
                name: "CABLE Input (VB-Audio Virtual Cable)".into(),
                kind: DeviceKind::Render,
                sample_rate: 48_000,
                channels: 2,
                is_default: false,
            }],
        };

        assert!(is_loopback_blocked(&inv, Some("cable-out"), Some("cable-in")));
        assert!(!is_loopback_blocked(&inv, Some("mic"), Some("cable-in")));
    }

    #[test]
    fn record_command_keeps_only_latest_per_variant() {
        let mut replay = Vec::new();
        record_command(&mut replay, &EngineCommand::SetMuted(true));
        record_command(&mut replay, &EngineCommand::SetEnginePower(false));
        record_command(&mut replay, &EngineCommand::SetMuted(false));
        record_command(&mut replay, &EngineCommand::SetEq(EqParams::flat()));
        record_command(
            &mut replay,
            &EngineCommand::SetMixerGains(MixerGains::default()),
        );
        record_command(&mut replay, &EngineCommand::SetEq(EqParams::clean_mic()));
        assert_eq!(replay.len(), 4);
        assert!(replay.contains(&EngineCommand::SetMuted(false)));
        assert!(!replay.contains(&EngineCommand::SetMuted(true)));
        assert!(replay.contains(&EngineCommand::SetEq(EqParams::clean_mic())));
    }

    #[test]
    fn format_change_detection_ignores_missing_and_default_flag() {
        let a = dev("x", 48_000, 2);
        let mut a_default = a.clone();
        a_default.is_default = true;
        assert!(!format_changed(Some(&a), Some(&a_default)));
        assert!(format_changed(Some(&a), Some(&dev("x", 44_100, 2))));
        assert!(format_changed(Some(&a), Some(&dev("x", 48_000, 1))));
        assert!(!format_changed(Some(&a), None));
        assert!(!format_changed(None, Some(&a)));
    }

    #[test]
    fn overload_meter_reports_average_per_window() {
        let mut meter = OverloadMeter::default();
        for _ in 0..(DF_WINDOW_FRAMES - 1) {
            assert!(meter.record(9000).is_none());
        }
        let avg = meter.record(9000).expect("window complete");
        assert_eq!(avg, 9000);
        assert!(OverloadMeter::is_overloaded(avg));

        for _ in 0..(DF_WINDOW_FRAMES - 1) {
            assert!(meter.record(3000).is_none());
        }
        let avg = meter.record(3000).expect("second window");
        assert_eq!(avg, 3000);
        assert!(!OverloadMeter::is_overloaded(avg));
        assert!(!OverloadMeter::is_overloaded(7000));
        assert!(OverloadMeter::is_overloaded(7001));
    }

    #[test]
    fn panic_guard_gives_up_after_three_within_window() {
        let mut guard = PanicGuard::default();
        let t0 = Instant::now();
        assert!(!guard.record(t0));
        assert!(!guard.record(t0 + Duration::from_secs(2)));
        assert!(guard.record(t0 + Duration::from_secs(4)));

        let mut spaced = PanicGuard::default();
        assert!(!spaced.record(t0));
        assert!(!spaced.record(t0 + Duration::from_secs(11)));
        assert!(!spaced.record(t0 + Duration::from_secs(22)));
    }
}
