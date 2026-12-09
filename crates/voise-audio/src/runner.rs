use crate::error::AudioError;
use crossbeam_channel::Sender;
use std::sync::Arc;
use std::thread::JoinHandle;
use voise_core::{
    AtomicTelemetry, DeviceInventory, EngineCommand, EngineEvent, VoiseConfig,
};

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

pub struct AudioEngineHandle {
    cmd_tx: Sender<EngineCommand>,
    worker: Option<JoinHandle<()>>,
    #[cfg(target_os = "windows")]
    hotplug: Option<crate::windows::hotplug::HotplugWatcher>,
    #[cfg(target_os = "windows")]
    sessions: Option<crate::windows::sessions::SessionWatcher>,
}

impl AudioEngineHandle {
    #[cfg(target_os = "windows")]
    pub fn start(
        initial_config: VoiseConfig,
        telemetry: Arc<AtomicTelemetry>,
        event_tx: Sender<EngineEvent>,
    ) -> Result<Self, AudioError> {
        windows_runner::start_engine(initial_config, telemetry, event_tx)
    }

    #[cfg(not(target_os = "windows"))]
    pub fn start(
        _initial_config: VoiseConfig,
        _telemetry: Arc<AtomicTelemetry>,
        _event_tx: Sender<EngineEvent>,
    ) -> Result<Self, AudioError> {
        Err(AudioError::StreamInit(
            "WASAPI audio engine is only supported on Windows".to_string(),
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
        #[cfg(target_os = "windows")]
        if let Some(hotplug) = self.hotplug.take() {
            hotplug.stop();
        }
        #[cfg(target_os = "windows")]
        if let Some(sessions) = self.sessions.take() {
            sessions.stop();
        }
    }
}

impl Drop for AudioEngineHandle {
    fn drop(&mut self) {
        self.shutdown_inner();
    }
}

#[cfg(target_os = "windows")]
mod windows_runner {
    use super::*;
    use crate::windows::capture::{CaptureStream, start_capture};
    use crate::windows::hotplug::HotplugWatcher;
    use crate::windows::render::{RenderStream, start_render};
    use crate::windows::sessions::SessionWatcher;
    use crate::windows::{ComGuard, MmcssGuard, enumerate_devices};
    use std::collections::VecDeque;
    use std::sync::Mutex;
    use std::thread;
    use std::time::{Duration, Instant};
    use voise_core::{INTERNAL_FRAME_SAMPLES, ModelLoadState, RouteStatus};
    use voise_dsp::{InputResampler, SinkResampler, VoicePipeline};

    const RINGBUF_CAPACITY: usize = 4800 * 4;
    const MAX_CAPTURE_FRAMES: usize = 2400;
    const TARGET_RENDER_FILL_FRAMES: f64 = 960.0;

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

    fn update_virtual_capture_watch(
        inventory: &DeviceInventory,
        id_handle: &Arc<Mutex<Option<String>>>,
    ) {
        let virt_cap = inventory
            .capture
            .iter()
            .find(|d| DeviceInventory::is_virtual_loopback_capture_name(&d.name))
            .map(|d| d.id.clone());
        if let Ok(mut guard) = id_handle.lock() {
            *guard = virt_cap;
        }
    }

    pub fn start_engine(
        mut config: VoiseConfig,
        telemetry: Arc<AtomicTelemetry>,
        event_tx: Sender<EngineEvent>,
    ) -> Result<AudioEngineHandle, AudioError> {
        let (cmd_tx, cmd_rx) = crossbeam_channel::bounded::<EngineCommand>(256);
        let (hotplug_tx, hotplug_rx) = crossbeam_channel::bounded::<()>(8);
        let (stream_err_tx, stream_err_rx) = crossbeam_channel::bounded::<()>(16);

        let hotplug = HotplugWatcher::start(hotplug_tx)?;
        let sessions = SessionWatcher::start(event_tx.clone())?;
        let session_id_handle = sessions.id_handle();

        let (df_tx, df_rx) = crossbeam_channel::bounded(1);
        let (drop_tx, drop_rx) = crossbeam_channel::unbounded();

        let loader_events = event_tx.clone();
        let _ = thread::Builder::new()
            .name("voise-df-loader".to_string())
            .spawn(move || {
                let _ = loader_events.try_send(EngineEvent::DeepFilterLoadState(
                    ModelLoadState::Loading,
                ));
                match voise_dsp::load_deep_filter_model() {
                    Ok(model) => {
                        let _ = df_tx.send(model);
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

        let _ = thread::Builder::new()
            .name("voise-dropper".to_string())
            .spawn(move || {
                while let Ok(old_obj) = drop_rx.recv() {
                    drop(old_obj);
                }
            });

        let worker = thread::Builder::new()
            .name("voise-dsp".to_string())
            .spawn(move || {
                let _com = ComGuard::new_mta();
                let _mmcss = MmcssGuard::pro_audio();

                let mut pipeline = VoicePipeline::new(&config);
                let mut hear_myself = false;
                let mut inventory = enumerate_devices().unwrap_or_default();
                update_virtual_capture_watch(&inventory, &session_id_handle);
                let _ = event_tx.try_send(EngineEvent::DevicesUpdated(inventory.clone()));

                let mut capture: Option<ActiveCapture> = None;
                let mut virtual_render: Option<ActiveRender> = None;
                let mut monitor_render: Option<ActiveRender> = None;
                let mut route_status = RouteStatus::Reconnecting;
                let mut status_delivered = true;
                let mut needs_rebuild = true;
                let mut last_reconnect_attempt = Instant::now() - Duration::from_secs(5);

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
                                drop(capture);
                                drop(virtual_render);
                                drop(monitor_render);
                                return;
                            }
                            EngineCommand::SetInputDevice(id) => {
                                config.input_device_id = id;
                                capture = None;
                                needs_rebuild = true;
                            }
                            EngineCommand::SetVirtualOutputDevice(id) => {
                                config.virtual_device_id = id;
                                virtual_render = None;
                                needs_rebuild = true;
                            }
                            EngineCommand::SetMonitorOutputDevice(id) => {
                                config.monitor_device_id = id;
                                monitor_render = None;
                                needs_rebuild = true;
                            }
                            EngineCommand::SetBypassWindowsFx(bypass) => {
                                if config.bypass_windows_fx != bypass {
                                    config.bypass_windows_fx = bypass;
                                    capture = None;
                                    needs_rebuild = true;
                                }
                            }
                            EngineCommand::SetHearMyself(enabled) => {
                                if hear_myself != enabled {
                                    hear_myself = enabled;
                                    if !hear_myself {
                                        monitor_render = None;
                                    } else {
                                        needs_rebuild = true;
                                    }
                                }
                                pipeline.apply_command(&cmd);
                            }
                            EngineCommand::RefreshDevices => {
                                if let Ok(inv) = enumerate_devices() {
                                    inventory = inv;
                                    update_virtual_capture_watch(&inventory, &session_id_handle);
                                    let _ = event_tx.try_send(EngineEvent::DevicesUpdated(
                                        inventory.clone(),
                                    ));
                                    needs_rebuild = true;
                                }
                            }
                            other => {
                                pipeline.apply_command(&other);
                            }
                        }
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
                        if let Ok(inv) = enumerate_devices() {
                            inventory = inv;
                            update_virtual_capture_watch(&inventory, &session_id_handle);
                            let _ = event_tx
                                .try_send(EngineEvent::DevicesUpdated(inventory.clone()));
                        }
                        needs_rebuild = true;
                    }

                    let mut stream_err_fired = false;
                    while stream_err_rx.try_recv().is_ok() {
                        stream_err_fired = true;
                    }
                    if stream_err_fired {
                        capture = None;
                        virtual_render = None;
                        monitor_render = None;
                        frame_fifo.clear();
                        needs_rebuild = true;
                    }

                    if (needs_rebuild
                        || capture.is_none()
                        || virtual_render.is_none()
                        || (hear_myself && monitor_render.is_none()))
                        && last_reconnect_attempt.elapsed() >= Duration::from_millis(900)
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

                        let resolved_cap = config
                            .input_device_id
                            .as_deref()
                            .and_then(|id| inventory.find_capture(id))
                            .or_else(|| inventory.default_physical_capture())
                            .map(|d| d.id.clone());

                        let resolved_virt = config
                            .virtual_device_id
                            .as_deref()
                            .and_then(|id| inventory.find_render(id))
                            .or_else(|| inventory.detect_virtual_sink())
                            .map(|d| d.id.clone());

                        let resolved_mon = config
                            .monitor_device_id
                            .as_deref()
                            .and_then(|id| inventory.find_render(id))
                            .or_else(|| inventory.default_monitor_render())
                            .map(|d| d.id.clone());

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
                                    let (prod, cons) = rtrb::RingBuffer::new(RINGBUF_CAPACITY);
                                    if let Ok((stream, rate, ch)) = start_capture(
                                        cap_id,
                                        config.bypass_windows_fx,
                                        prod,
                                        event_tx.clone(),
                                        stream_err_tx.clone(),
                                    ) {
                                        if let Ok(resampler) = InputResampler::new(rate) {
                                            telemetry.set_active_sample_rate(rate);
                                            capture = Some(ActiveCapture {
                                                _stream: stream,
                                                consumer: cons,
                                                resampler,
                                                channels: ch as usize,
                                                sample_rate: rate,
                                                device_id: cap_id.to_string(),
                                            });
                                        } else {
                                            stream.stop();
                                        }
                                    }
                                }
                            }

                            if virtual_render.as_ref().map(|r| r.device_id.as_str())
                                != resolved_virt.as_deref()
                            {
                                virtual_render = None;
                                if let Some(virt_id) = resolved_virt.as_deref() {
                                    let (prod, cons) = rtrb::RingBuffer::new(RINGBUF_CAPACITY);
                                    if let Ok((stream, rate, ch)) = start_render(
                                        virt_id,
                                        cons,
                                        Arc::clone(&telemetry),
                                        stream_err_tx.clone(),
                                    ) {
                                        if let Ok(resampler) = SinkResampler::new(rate) {
                                            virtual_render = Some(ActiveRender {
                                                _stream: stream,
                                                producer: prod,
                                                resampler,
                                                drift: PiDriftController::new(
                                                    TARGET_RENDER_FILL_FRAMES,
                                                ),
                                                channels: ch as usize,
                                                device_id: virt_id.to_string(),
                                            });
                                        } else {
                                            stream.stop();
                                        }
                                    }
                                }
                            }

                            if hear_myself {
                                if monitor_render.as_ref().map(|r| r.device_id.as_str())
                                    != resolved_mon.as_deref()
                                {
                                    monitor_render = None;
                                    if let Some(mon_id) = resolved_mon.as_deref() {
                                        let (prod, cons) = rtrb::RingBuffer::new(RINGBUF_CAPACITY);
                                        if let Ok((stream, rate, ch)) = start_render(
                                            mon_id,
                                            cons,
                                            Arc::clone(&telemetry),
                                            stream_err_tx.clone(),
                                        ) {
                                            if let Ok(resampler) = SinkResampler::new(rate) {
                                                monitor_render = Some(ActiveRender {
                                                    _stream: stream,
                                                    producer: prod,
                                                    resampler,
                                                    drift: PiDriftController::new(
                                                        TARGET_RENDER_FILL_FRAMES,
                                                    ),
                                                    channels: ch as usize,
                                                    device_id: mon_id.to_string(),
                                                });
                                            } else {
                                                stream.stop();
                                            }
                                        }
                                    }
                                }
                            } else {
                                monitor_render = None;
                            }

                            if capture.is_some() && virtual_render.is_some() {
                                RouteStatus::Active
                            } else {
                                RouteStatus::Reconnecting
                            }
                        };

                        if new_status != route_status {
                            route_status = new_status;
                            status_delivered = false;
                        }
                    }

                    if !status_delivered
                        && event_tx
                            .try_send(EngineEvent::RouteStatusChanged(route_status.clone()))
                            .is_ok()
                    {
                        status_delivered = true;
                    }

                    let mut processed_any = false;
                    if let Some(cap) = capture.as_mut() {
                        let _ = clamp_capture_overrun(
                            &mut cap.consumer,
                            cap.channels,
                            MAX_CAPTURE_FRAMES,
                        );
                        let avail_samples = (cap.consumer.slots() / cap.channels) * cap.channels;
                        let to_read = avail_samples.min(cap_interleaved.len() / cap.channels * cap.channels);
                        if to_read > 0 {
                            if let Ok(chunk) = cap.consumer.read_chunk(to_read) {
                                let (first, second) = chunk.as_slices();
                                let n1 = first.len();
                                cap_interleaved[..n1].copy_from_slice(first);
                                cap_interleaved[n1..to_read].copy_from_slice(second);
                                chunk.commit_all();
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

                        while frame_fifo.len() >= INTERNAL_FRAME_SAMPLES {
                            processed_any = true;
                            for slot in &mut in_480 {
                                *slot = frame_fifo.pop_front().unwrap_or(0.0);
                            }

                            let start = Instant::now();
                            pipeline.process_frame(
                                &in_480,
                                None,
                                &mut out_virt_480,
                                &mut out_mon_480,
                                &telemetry,
                            );
                            let elapsed_us = start.elapsed().as_micros() as u32;
                            telemetry.set_process_time_us(elapsed_us);
                            telemetry
                                .set_active_latency_ms(pipeline.active_algorithmic_latency_ms() + 15);

                            if let Some(virt) = virtual_render.as_mut() {
                                push_to_render(virt, &out_virt_480, &mut virt_interleaved);
                            }
                            if hear_myself
                                && let Some(mon) = monitor_render.as_mut()
                            {
                                push_to_render(mon, &out_mon_480, &mut mon_interleaved);
                            }
                        }
                    }

                    if !processed_any {
                        thread::sleep(Duration::from_millis(2));
                    }
                }
            })?;

        Ok(AudioEngineHandle {
            cmd_tx,
            worker: Some(worker),
            hotplug: Some(hotplug),
            sessions: Some(sessions),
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
    use voise_core::{AudioDeviceInfo, DeviceKind};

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
}
