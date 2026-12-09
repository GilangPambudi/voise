use crate::error::AudioError;
use crate::windows::{
    ComGuard, MmcssGuard, STREAM_INIT_TIMEOUT, STREAM_WATCHDOG_MS, StreamKind, WAIT_ERROR_SLEEP,
};
use crossbeam_channel::Sender;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Instant;
use voise_core::AtomicTelemetry;
use wasapi::{DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};
use windows::Win32::Media::Audio::IAudioRenderClient;

pub struct RenderStream {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl RenderStream {
    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }

    pub fn is_finished(&self) -> bool {
        self.handle.as_ref().is_none_or(JoinHandle::is_finished)
    }
}

impl Drop for RenderStream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

const RENDER_CUSHION_MS: usize = 30;

pub fn render_cushion_samples(rate: usize, channels: usize) -> usize {
    (rate * RENDER_CUSHION_MS / 1000).max(1) * channels.max(1)
}

pub fn next_primed(primed: bool, queued_samples: usize, target_samples: usize, underrun: bool) -> bool {
    if underrun {
        false
    } else if primed {
        true
    } else {
        queued_samples >= target_samples
    }
}

pub fn start_render(
    device_id: &str,
    mut consumer: rtrb::Consumer<f32>,
    telemetry: Arc<AtomicTelemetry>,
    kind: StreamKind,
    error_tx: Sender<StreamKind>,
) -> Result<(RenderStream, u32, u16), AudioError> {
    let device_id = device_id.to_string();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = Arc::clone(&stop);
    let (init_tx, init_rx) = crossbeam_channel::bounded::<Result<(u32, u16), AudioError>>(1);

    let handle = thread::Builder::new()
        .name("voise-render".to_string())
        .spawn(move || {
            let _com = ComGuard::new_mta();
            let _mmcss = MmcssGuard::pro_audio();

            let init_result = (|| -> Result<_, AudioError> {
                let enumerator =
                    DeviceEnumerator::new().map_err(|e| AudioError::ComError(e.to_string()))?;
                let device = enumerator
                    .get_device(&device_id)
                    .map_err(|_| AudioError::DeviceNotFound(device_id.clone()))?;

                let mut client = device
                    .get_iaudioclient()
                    .map_err(|e| AudioError::StreamInit(e.to_string()))?;
                let mix_fmt = client
                    .get_mixformat()
                    .map_err(|e| AudioError::StreamInit(e.to_string()))?;

                let sample_rate = mix_fmt.get_samplespersec();
                let channels = mix_fmt.get_nchannels().max(1);
                let wave_fmt = WaveFormat::new(
                    32,
                    32,
                    SampleType::Float,
                    sample_rate as usize,
                    channels as usize,
                    None,
                );

                let mode = StreamMode::EventsShared {
                    autoconvert: true,
                    buffer_duration_hns: 0,
                };

                client
                    .initialize_client(&wave_fmt, Direction::Render, mode, None)
                    .map_err(|e| AudioError::StreamInit(e.to_string()))?;

                let buffer_size = client
                    .get_buffer_size()
                    .map_err(|e| AudioError::StreamInit(e.to_string()))?;
                let event_handle = client
                    .set_get_eventhandle()
                    .map_err(|e| AudioError::StreamInit(e.to_string()))?;
                let render_com: IAudioRenderClient = unsafe {
                    client
                        .as_iaudioclient()
                        .GetService()
                        .map_err(|e| AudioError::StreamInit(e.to_string()))?
                };

                let ch = channels as usize;
                if buffer_size > 0 {
                    let ptr = unsafe { render_com.GetBuffer(buffer_size) }
                        .map_err(|e| AudioError::StreamInit(e.to_string()))?;
                    let slice = unsafe {
                        std::slice::from_raw_parts_mut(ptr as *mut f32, buffer_size as usize * ch)
                    };
                    slice.fill(0.0);
                    unsafe { render_com.ReleaseBuffer(buffer_size, 0) }
                        .map_err(|e| AudioError::StreamInit(e.to_string()))?;
                }

                client
                    .start_stream()
                    .map_err(|e| AudioError::StreamInit(e.to_string()))?;

                Ok((
                    client,
                    event_handle,
                    render_com,
                    buffer_size,
                    sample_rate,
                    channels,
                ))
            })();

            let (client, event_handle, render_com, buffer_size, sample_rate, channels) =
                match init_result {
                    Ok(state) => {
                        let _ = init_tx.send(Ok((state.4, state.5)));
                        state
                    }
                    Err(err) => {
                        let _ = init_tx.send(Err(err));
                        return;
                    }
                };

            let ch = channels as usize;
            let rate = sample_rate as usize;
            let fade_frames = ((rate * 2) / 1000).max(1);
            let fade_in_frames = ((rate * 5) / 1000).max(1);
            let target_samples = render_cushion_samples(rate, ch);
            let high_samples = ((rate * 150) / 1000).max(1) * ch;
            let mut last_frame = vec![0.0_f32; ch];
            let mut primed = false;
            let mut fade_in_pos = fade_in_frames;
            let mut high_since: Option<Instant> = None;
            let mut last_event = Instant::now();

            while !stop_flag.load(Ordering::Acquire) {
                if event_handle.wait_for_event(200).is_err() {
                    if last_event.elapsed().as_millis() > STREAM_WATCHDOG_MS {
                        let _ = error_tx.try_send(kind);
                        break;
                    }
                    thread::sleep(WAIT_ERROR_SLEEP);
                    continue;
                }
                last_event = Instant::now();
                if stop_flag.load(Ordering::Acquire) {
                    break;
                }

                let padding = match client.get_current_padding() {
                    Ok(p) => p,
                    Err(_) => {
                        let _ = error_tx.try_send(kind);
                        break;
                    }
                };
                let available_frames = buffer_size.saturating_sub(padding);
                if available_frames == 0 {
                    thread::sleep(WAIT_ERROR_SLEEP);
                    continue;
                }

                let data_ptr = match unsafe { render_com.GetBuffer(available_frames) } {
                    Ok(p) => p,
                    Err(_) => {
                        let _ = error_tx.try_send(kind);
                        break;
                    }
                };

                let needed_frames = available_frames as usize;
                let needed_samples = needed_frames * ch;
                let out_slice = unsafe {
                    std::slice::from_raw_parts_mut(data_ptr as *mut f32, needed_samples)
                };

                if !primed && next_primed(primed, consumer.slots(), target_samples, false) {
                    primed = true;
                    fade_in_pos = 0;
                }

                if !primed {
                    out_slice.fill(0.0);
                } else {
                    let queued = (consumer.slots() / ch) * ch;
                    if queued > high_samples {
                        let since = *high_since.get_or_insert_with(Instant::now);
                        if since.elapsed().as_millis() > 1000 {
                            let drop_samples = queued - target_samples;
                            if let Ok(chunk) = consumer.read_chunk(drop_samples) {
                                chunk.commit_all();
                            }
                            high_since = None;
                        }
                    } else {
                        high_since = None;
                    }

                    let avail_samples = (consumer.slots() / ch) * ch;
                    let read_samples = avail_samples.min(needed_samples);

                    if read_samples > 0
                        && let Ok(chunk) = consumer.read_chunk(read_samples)
                    {
                        let (first, second) = chunk.as_slices();
                        let n1 = first.len();
                        out_slice[..n1].copy_from_slice(first);
                        out_slice[n1..read_samples].copy_from_slice(second);
                        chunk.commit_all();

                        let mut f = 0;
                        while fade_in_pos < fade_in_frames && f * ch < read_samples {
                            let gain = (fade_in_pos + 1) as f32 / fade_in_frames as f32;
                            for c in 0..ch {
                                out_slice[f * ch + c] *= gain;
                            }
                            fade_in_pos += 1;
                            f += 1;
                        }

                        let tail_start = read_samples - ch;
                        last_frame.copy_from_slice(&out_slice[tail_start..read_samples]);
                    }

                    if read_samples < needed_samples {
                        telemetry.inc_xruns();
                        primed = next_primed(primed, 0, target_samples, true);
                        fade_in_pos = 0;
                        let missing_frames = (needed_samples - read_samples) / ch;
                        let fade_count = missing_frames.min(fade_frames);
                        for f in 0..fade_count {
                            let gain = 1.0 - ((f + 1) as f32 / fade_count as f32);
                            let base = read_samples + f * ch;
                            for c in 0..ch {
                                out_slice[base + c] = last_frame[c] * gain;
                            }
                        }
                        let silence_start = read_samples + fade_count * ch;
                        if silence_start < needed_samples {
                            out_slice[silence_start..needed_samples].fill(0.0);
                        }
                        last_frame.fill(0.0);
                    }
                }

                if unsafe { render_com.ReleaseBuffer(available_frames, 0) }.is_err() {
                    let _ = error_tx.try_send(kind);
                    break;
                }
            }

            let _ = client.stop_stream();
        })?;

    match init_rx.recv_timeout(STREAM_INIT_TIMEOUT) {
        Ok(Ok((sample_rate, channels))) => Ok((
            RenderStream {
                stop,
                handle: Some(handle),
            },
            sample_rate,
            channels,
        )),
        Ok(Err(err)) => {
            let _ = handle.join();
            Err(err)
        }
        Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
            stop.store(true, Ordering::Release);
            Err(AudioError::StreamInit(
                "render initialization timed out".to_string(),
            ))
        }
        Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {
            let _ = handle.join();
            Err(AudioError::StreamInit(
                "render thread exited before initialization".to_string(),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cushion_is_thirty_milliseconds_of_interleaved_samples() {
        assert_eq!(render_cushion_samples(48_000, 2), 2880);
        assert_eq!(render_cushion_samples(44_100, 1), 1323);
    }

    #[test]
    fn underrun_drops_priming_until_the_cushion_is_rebuilt() {
        let target = render_cushion_samples(48_000, 2);
        assert!(!next_primed(false, target - 1, target, false));
        assert!(next_primed(false, target, target, false));
        assert!(next_primed(true, 0, target, false));
        assert!(!next_primed(true, target, target, true));
        let mut primed = true;
        primed = next_primed(primed, 0, target, true);
        assert!(!primed);
        primed = next_primed(primed, 480 * 2, target, false);
        assert!(!primed);
        primed = next_primed(primed, target, target, false);
        assert!(primed);
    }
}
