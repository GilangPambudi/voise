use crate::error::AudioError;
use crate::windows::ComGuard;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use wasapi::{
    AudioClient, DeviceEnumerator, Direction, Handle, SampleType, StreamMode, WaveFormat,
};

const NO_PROGRESS_LIMIT: Duration = Duration::from_secs(2);
const WAIT_MS: u32 = 100;
const POLL_SLEEP: Duration = Duration::from_millis(5);
const INIT_TIMEOUT: Duration = Duration::from_secs(8);
const CAPTURE_HEAD_START: Duration = Duration::from_millis(300);
const MAX_PACKETS_PER_WAKE: usize = 64;

#[derive(Debug, Clone, Default)]
pub struct PlayRecordReport {
    pub frames_played: usize,
    pub frames_captured: usize,
    pub capture_rate: u32,
    pub capture_channels: u16,
    pub render_rate: u32,
    pub render_channels: u16,
    pub capture_discontinuities: u32,
    pub capture_timestamp_errors: u32,
    pub capture_silent_packets: u32,
    pub render_underruns: u32,
    pub render_start_offset_ms: f64,
    pub capture_frames_at_render_start: usize,
    pub channels_identical: bool,
    pub max_channel_diff: f32,
}

#[derive(Debug, Clone)]
pub struct PlayRecordResult {
    pub report: PlayRecordReport,
    pub capture_ch0: Vec<f32>,
}

struct CaptureOut {
    samples: Vec<f32>,
    rate: u32,
    channels: u16,
    discontinuities: u32,
    timestamp_errors: u32,
    silent_packets: u32,
    max_channel_diff: f32,
}

struct CaptureReady {
    rate: u32,
    channels: u16,
    started: Instant,
}

struct RenderReady {
    rate: u32,
    channels: u16,
}

struct RenderOut {
    frames_played: usize,
    underruns: u32,
    started: Instant,
    capture_frames_at_start: usize,
}

fn stream_error(message: impl ToString) -> AudioError {
    AudioError::StreamInit(message.to_string())
}

fn open_client(
    device_id: &str,
    direction: Direction,
) -> Result<(AudioClient, Handle, u32, u16), AudioError> {
    let enumerator = DeviceEnumerator::new().map_err(|e| AudioError::ComError(e.to_string()))?;
    let device = enumerator
        .get_device(device_id)
        .map_err(|_| AudioError::DeviceNotFound(device_id.to_string()))?;
    let mut client = device.get_iaudioclient().map_err(stream_error)?;
    let mix = client.get_mixformat().map_err(stream_error)?;
    let rate = mix.get_samplespersec();
    let channels = mix.get_nchannels().max(1);
    let format = WaveFormat::new(
        32,
        32,
        SampleType::Float,
        rate as usize,
        channels as usize,
        None,
    );
    let mode = StreamMode::EventsShared {
        autoconvert: true,
        buffer_duration_hns: 0,
    };
    client
        .initialize_client(&format, direction, mode, None)
        .map_err(stream_error)?;
    let event = client.set_get_eventhandle().map_err(stream_error)?;
    Ok((client, event, rate, channels))
}

fn capture_worker(
    device_id: String,
    stop: Arc<AtomicBool>,
    captured_frames: Arc<AtomicUsize>,
    ready_tx: mpsc::Sender<Result<CaptureReady, AudioError>>,
    capacity_frames: usize,
) -> Result<CaptureOut, AudioError> {
    let _com = ComGuard::new_mta();
    capture_inner(
        &device_id,
        &stop,
        &captured_frames,
        &ready_tx,
        capacity_frames,
    )
}

fn capture_inner(
    device_id: &str,
    stop: &AtomicBool,
    captured_frames: &AtomicUsize,
    ready_tx: &mpsc::Sender<Result<CaptureReady, AudioError>>,
    capacity_frames: usize,
) -> Result<CaptureOut, AudioError> {
    let opened = (|| -> Result<_, AudioError> {
        let (client, event, rate, channels) = open_client(device_id, Direction::Capture)?;
        let capture = client.get_audiocaptureclient().map_err(stream_error)?;
        Ok((client, event, capture, rate, channels))
    })();
    let (client, event, capture, rate, channels) = match opened {
        Ok(state) => state,
        Err(err) => {
            let _ = ready_tx.send(Err(AudioError::StreamInit(err.to_string())));
            return Err(err);
        }
    };
    if let Err(err) = client.start_stream() {
        let err = stream_error(err);
        let _ = ready_tx.send(Err(AudioError::StreamInit(err.to_string())));
        return Err(err);
    }
    let started = Instant::now();
    let _ = ready_tx.send(Ok(CaptureReady {
        rate,
        channels,
        started,
    }));

    let ch = channels as usize;
    let bytes_per_frame = ch * 4;
    let mut out = CaptureOut {
        samples: Vec::with_capacity(capacity_frames),
        rate,
        channels,
        discontinuities: 0,
        timestamp_errors: 0,
        silent_packets: 0,
        max_channel_diff: 0.0,
    };
    let mut scratch: Vec<u8> = Vec::new();
    let mut last_progress = Instant::now();
    let mut failure: Option<AudioError> = None;

    'outer: while !stop.load(Ordering::Acquire) {
        if event.wait_for_event(WAIT_MS).is_err() {
            if last_progress.elapsed() > NO_PROGRESS_LIMIT {
                failure = Some(stream_error(
                    "capture device produced no buffers for 2 s",
                ));
                break;
            }
            thread::sleep(POLL_SLEEP);
            continue;
        }
        last_progress = Instant::now();
        for _ in 0..MAX_PACKETS_PER_WAKE {
            let frames = match capture.get_next_packet_size() {
                Ok(Some(n)) => n as usize,
                Ok(None) => 0,
                Err(err) => {
                    failure = Some(stream_error(err));
                    break 'outer;
                }
            };
            if frames == 0 {
                break;
            }
            scratch.resize(frames * bytes_per_frame, 0);
            let (read, info) = match capture.read_from_device(&mut scratch) {
                Ok(v) => v,
                Err(err) => {
                    failure = Some(stream_error(err));
                    break 'outer;
                }
            };
            if info.flags.data_discontinuity {
                out.discontinuities += 1;
            }
            if info.flags.timestamp_error {
                out.timestamp_errors += 1;
            }
            if info.flags.silent {
                out.silent_packets += 1;
            }
            let read = read as usize;
            for f in 0..read {
                let base = f * bytes_per_frame;
                let left = f32::from_le_bytes([
                    scratch[base],
                    scratch[base + 1],
                    scratch[base + 2],
                    scratch[base + 3],
                ]);
                out.samples.push(left);
                if ch >= 2 {
                    let right = f32::from_le_bytes([
                        scratch[base + 4],
                        scratch[base + 5],
                        scratch[base + 6],
                        scratch[base + 7],
                    ]);
                    let diff = (left - right).abs();
                    if diff > out.max_channel_diff {
                        out.max_channel_diff = diff;
                    }
                }
            }
            captured_frames.store(out.samples.len(), Ordering::Release);
        }
    }

    let _ = client.stop_stream();
    match failure {
        Some(err) => Err(err),
        None => Ok(out),
    }
}

fn render_worker(
    device_id: String,
    samples: Arc<Vec<f32>>,
    abort: Arc<AtomicBool>,
    captured_frames: Arc<AtomicUsize>,
    ready_tx: mpsc::Sender<Result<RenderReady, AudioError>>,
    go_rx: mpsc::Receiver<()>,
) -> Result<RenderOut, AudioError> {
    let _com = ComGuard::new_mta();
    render_inner(
        &device_id,
        &samples,
        &abort,
        &captured_frames,
        &ready_tx,
        &go_rx,
    )
}

fn fill_bytes(
    bytes: &mut Vec<u8>,
    samples: &[f32],
    start: usize,
    frames: usize,
    channels: usize,
) {
    bytes.clear();
    for &s in &samples[start..start + frames] {
        let raw = s.to_le_bytes();
        for _ in 0..channels {
            bytes.extend_from_slice(&raw);
        }
    }
}

fn render_inner(
    device_id: &str,
    samples: &[f32],
    abort: &AtomicBool,
    captured_frames: &AtomicUsize,
    ready_tx: &mpsc::Sender<Result<RenderReady, AudioError>>,
    go_rx: &mpsc::Receiver<()>,
) -> Result<RenderOut, AudioError> {
    let opened = (|| -> Result<_, AudioError> {
        let (client, event, rate, channels) = open_client(device_id, Direction::Render)?;
        let render = client.get_audiorenderclient().map_err(stream_error)?;
        let buffer_size = client.get_buffer_size().map_err(stream_error)? as usize;
        Ok((client, event, render, buffer_size, rate, channels))
    })();
    let (client, event, render, buffer_size, rate, channels) = match opened {
        Ok(state) => state,
        Err(err) => {
            let _ = ready_tx.send(Err(AudioError::StreamInit(err.to_string())));
            return Err(err);
        }
    };
    let ch = channels as usize;
    let mut bytes: Vec<u8> = Vec::with_capacity(buffer_size * ch * 4);

    let mut written = 0usize;
    let first = buffer_size.min(samples.len());
    if first > 0 {
        fill_bytes(&mut bytes, samples, 0, first, ch);
        if let Err(err) = render.write_to_device(&bytes, None) {
            let err = stream_error(err);
            let _ = ready_tx.send(Err(AudioError::StreamInit(err.to_string())));
            return Err(err);
        }
        written = first;
    }
    let _ = ready_tx.send(Ok(RenderReady { rate, channels }));

    loop {
        match go_rx.recv_timeout(Duration::from_millis(20)) {
            Ok(()) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if abort.load(Ordering::Acquire) {
                    return Err(stream_error("aborted before render start"));
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(stream_error("render start signal lost"));
            }
        }
    }

    let capture_frames_at_start = captured_frames.load(Ordering::Acquire);
    let started = Instant::now();
    client.start_stream().map_err(stream_error)?;

    let mut underruns = 0u32;
    let mut last_progress = Instant::now();
    let mut result: Result<(), AudioError> = Ok(());

    while written < samples.len() {
        if abort.load(Ordering::Acquire) {
            result = Err(stream_error("aborted"));
            break;
        }
        if event.wait_for_event(WAIT_MS).is_err() {
            if last_progress.elapsed() > NO_PROGRESS_LIMIT {
                result = Err(stream_error("render device consumed no buffers for 2 s"));
                break;
            }
            thread::sleep(POLL_SLEEP);
            continue;
        }
        last_progress = Instant::now();
        let padding = match client.get_current_padding() {
            Ok(p) => p as usize,
            Err(err) => {
                result = Err(stream_error(err));
                break;
            }
        };
        if padding == 0 {
            underruns += 1;
        }
        let free = buffer_size.saturating_sub(padding);
        let frames = free.min(samples.len() - written);
        if frames == 0 {
            thread::sleep(POLL_SLEEP);
            continue;
        }
        fill_bytes(&mut bytes, samples, written, frames, ch);
        if let Err(err) = render.write_to_device(&bytes, None) {
            result = Err(stream_error(err));
            break;
        }
        written += frames;
    }

    if result.is_ok() {
        let drain_start = Instant::now();
        let mut last_padding = usize::MAX;
        let mut last_change = Instant::now();
        while !abort.load(Ordering::Acquire) {
            let padding = match client.get_current_padding() {
                Ok(p) => p as usize,
                Err(_) => break,
            };
            if padding == 0 {
                break;
            }
            if padding != last_padding {
                last_padding = padding;
                last_change = Instant::now();
            } else if last_change.elapsed() > NO_PROGRESS_LIMIT {
                result = Err(stream_error("render buffer stopped draining for 2 s"));
                break;
            }
            if drain_start.elapsed() > Duration::from_secs(5) {
                break;
            }
            thread::sleep(POLL_SLEEP);
        }
    }

    let _ = client.stop_stream();
    result.map(|()| RenderOut {
        frames_played: written,
        underruns,
        started,
        capture_frames_at_start,
    })
}

fn join_capture(handle: JoinHandle<Result<CaptureOut, AudioError>>) -> Result<CaptureOut, AudioError> {
    handle
        .join()
        .unwrap_or_else(|_| Err(stream_error("capture thread panicked")))
}

pub fn play_and_record(
    render_id: &str,
    capture_id: &str,
    mono_samples: &[f32],
    tail_secs: f32,
) -> Result<PlayRecordResult, AudioError> {
    if mono_samples.is_empty() {
        return Err(stream_error("no samples to play"));
    }
    let tail = Duration::from_secs_f32(tail_secs.clamp(0.0, 60.0));
    let expected_frames = mono_samples.len() + 48_000 * 2 + (tail.as_secs_f64() * 48_000.0) as usize;

    let stop_capture = Arc::new(AtomicBool::new(false));
    let abort_render = Arc::new(AtomicBool::new(false));
    let captured_frames = Arc::new(AtomicUsize::new(0));

    let (cap_ready_tx, cap_ready_rx) = mpsc::channel();
    let capture_handle = {
        let id = capture_id.to_string();
        let stop = Arc::clone(&stop_capture);
        let counter = Arc::clone(&captured_frames);
        thread::Builder::new()
            .name("voise-bench-capture".to_string())
            .spawn(move || capture_worker(id, stop, counter, cap_ready_tx, expected_frames))?
    };

    let cap_ready = match cap_ready_rx.recv_timeout(INIT_TIMEOUT) {
        Ok(Ok(ready)) => ready,
        Ok(Err(err)) => {
            stop_capture.store(true, Ordering::Release);
            let _ = join_capture(capture_handle);
            return Err(err);
        }
        Err(_) => {
            stop_capture.store(true, Ordering::Release);
            let _ = join_capture(capture_handle);
            return Err(stream_error("capture initialization timed out"));
        }
    };

    let (ren_ready_tx, ren_ready_rx) = mpsc::channel();
    let (go_tx, go_rx) = mpsc::channel();
    let render_handle = {
        let id = render_id.to_string();
        let samples = Arc::new(mono_samples.to_vec());
        let abort = Arc::clone(&abort_render);
        let counter = Arc::clone(&captured_frames);
        thread::Builder::new()
            .name("voise-bench-render".to_string())
            .spawn(move || render_worker(id, samples, abort, counter, ren_ready_tx, go_rx))
    };
    let render_handle = match render_handle {
        Ok(h) => h,
        Err(err) => {
            stop_capture.store(true, Ordering::Release);
            let _ = join_capture(capture_handle);
            return Err(err.into());
        }
    };

    let abort_all = |render: JoinHandle<Result<RenderOut, AudioError>>,
                     capture: JoinHandle<Result<CaptureOut, AudioError>>| {
        abort_render.store(true, Ordering::Release);
        stop_capture.store(true, Ordering::Release);
        let _ = render.join();
        let _ = join_capture(capture);
    };

    let ren_ready = match ren_ready_rx.recv_timeout(INIT_TIMEOUT) {
        Ok(Ok(ready)) => ready,
        Ok(Err(err)) => {
            abort_all(render_handle, capture_handle);
            return Err(err);
        }
        Err(_) => {
            abort_all(render_handle, capture_handle);
            return Err(stream_error("render initialization timed out"));
        }
    };

    if cap_ready.rate != ren_ready.rate {
        abort_all(render_handle, capture_handle);
        return Err(stream_error(format!(
            "render rate {} Hz differs from capture rate {} Hz",
            ren_ready.rate, cap_ready.rate
        )));
    }

    let wait = CAPTURE_HEAD_START.saturating_sub(cap_ready.started.elapsed());
    thread::sleep(wait);
    if go_tx.send(()).is_err() {
        abort_all(render_handle, capture_handle);
        return Err(stream_error("render thread exited before start"));
    }

    let render_out = render_handle
        .join()
        .unwrap_or_else(|_| Err(stream_error("render thread panicked")));
    let render_out = match render_out {
        Ok(out) => out,
        Err(err) => {
            stop_capture.store(true, Ordering::Release);
            let _ = join_capture(capture_handle);
            return Err(err);
        }
    };

    thread::sleep(tail);
    stop_capture.store(true, Ordering::Release);
    let capture_out = join_capture(capture_handle)?;

    let report = PlayRecordReport {
        frames_played: render_out.frames_played,
        frames_captured: capture_out.samples.len(),
        capture_rate: capture_out.rate,
        capture_channels: capture_out.channels,
        render_rate: ren_ready.rate,
        render_channels: ren_ready.channels,
        capture_discontinuities: capture_out.discontinuities,
        capture_timestamp_errors: capture_out.timestamp_errors,
        capture_silent_packets: capture_out.silent_packets,
        render_underruns: render_out.underruns,
        render_start_offset_ms: render_out
            .started
            .saturating_duration_since(cap_ready.started)
            .as_secs_f64()
            * 1000.0,
        capture_frames_at_render_start: render_out.capture_frames_at_start,
        channels_identical: capture_out.max_channel_diff == 0.0,
        max_channel_diff: capture_out.max_channel_diff,
    };
    Ok(PlayRecordResult {
        report,
        capture_ch0: capture_out.samples,
    })
}
