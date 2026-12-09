use crate::error::AudioError;
use crate::windows::{
    ComGuard, MAX_PACKETS_PER_WAKE, MmcssGuard, STREAM_INIT_TIMEOUT, STREAM_WATCHDOG_MS,
    StreamKind, WAIT_ERROR_SLEEP,
};
use crossbeam_channel::Sender;
use std::mem::size_of;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Instant;
use voise_core::EngineEvent;
use wasapi::{AudioClient, DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};
use windows::Win32::Foundation::FALSE;
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_STREAMOPTIONS_RAW, AudioCategory_Communications,
    AudioClientProperties, IAudioCaptureClient, IAudioClient2,
};
use windows_core::Interface;

pub struct CaptureStream {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl CaptureStream {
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

impl Drop for CaptureStream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

pub fn start_capture(
    device_id: &str,
    bypass_windows_fx: bool,
    producer: rtrb::Producer<f32>,
    event_tx: Sender<EngineEvent>,
    error_tx: Sender<StreamKind>,
) -> Result<(CaptureStream, u32, u16), AudioError> {
    start_capture_with(device_id, bypass_windows_fx, true, producer, event_tx, error_tx)
}

pub fn start_capture_with(
    device_id: &str,
    bypass_windows_fx: bool,
    realtime: bool,
    mut producer: rtrb::Producer<f32>,
    event_tx: Sender<EngineEvent>,
    error_tx: Sender<StreamKind>,
) -> Result<(CaptureStream, u32, u16), AudioError> {
    let device_id = device_id.to_string();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = Arc::clone(&stop);
    let (init_tx, init_rx) = crossbeam_channel::bounded::<Result<(u32, u16), AudioError>>(1);

    let handle = thread::Builder::new()
        .name("voise-capture".to_string())
        .spawn(move || {
            let _com = ComGuard::new_mta();
            let _mmcss = if realtime {
                MmcssGuard::pro_audio()
            } else {
                MmcssGuard::audio_normal()
            };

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

                if bypass_windows_fx {
                    let raw_ok = try_enable_raw_mode(&client).is_ok()
                        && client
                            .initialize_client(&wave_fmt, Direction::Capture, mode, None)
                            .is_ok();
                    if !raw_ok {
                        let _ = event_tx.try_send(EngineEvent::RawModeFallbackNotice(
                            "Hardware or driver rejected WASAPI Raw mode; using standard shared capture."
                                .to_string(),
                        ));
                        client = device
                            .get_iaudioclient()
                            .map_err(|e| AudioError::StreamInit(e.to_string()))?;
                        client
                            .initialize_client(&wave_fmt, Direction::Capture, mode, None)
                            .map_err(|e| AudioError::StreamInit(e.to_string()))?;
                    }
                } else {
                    client
                        .initialize_client(&wave_fmt, Direction::Capture, mode, None)
                        .map_err(|e| AudioError::StreamInit(e.to_string()))?;
                }

                let event_handle = client
                    .set_get_eventhandle()
                    .map_err(|e| AudioError::StreamInit(e.to_string()))?;
                let capture_com: IAudioCaptureClient = unsafe {
                    client
                        .as_iaudioclient()
                        .GetService()
                        .map_err(|e| AudioError::StreamInit(e.to_string()))?
                };

                client
                    .start_stream()
                    .map_err(|e| AudioError::StreamInit(e.to_string()))?;

                Ok((client, event_handle, capture_com, sample_rate, channels))
            })();

            let (client, event_handle, capture_com, sample_rate, channels) = match init_result {
                Ok(state) => {
                    let _ = init_tx.send(Ok((state.3, state.4)));
                    state
                }
                Err(err) => {
                    let _ = init_tx.send(Err(err));
                    return;
                }
            };

            let _ = sample_rate;
            let ch = channels as usize;

            let mut last_event = Instant::now();

            while !stop_flag.load(Ordering::Acquire) {
                if event_handle.wait_for_event(200).is_err() {
                    if last_event.elapsed().as_millis() > STREAM_WATCHDOG_MS {
                        let _ = error_tx.try_send(StreamKind::Capture);
                        let _ = client.stop_stream();
                        return;
                    }
                    thread::sleep(WAIT_ERROR_SLEEP);
                    continue;
                }
                last_event = Instant::now();
                if stop_flag.load(Ordering::Acquire) {
                    break;
                }
                for _ in 0..MAX_PACKETS_PER_WAKE {
                    let packet_frames = match unsafe { capture_com.GetNextPacketSize() } {
                        Ok(n) => n,
                        Err(_) => {
                            let _ = error_tx.try_send(StreamKind::Capture);
                            return;
                        }
                    };
                    if packet_frames == 0 {
                        break;
                    }
                    let mut data_ptr = std::ptr::null_mut();
                    let mut num_frames = 0u32;
                    let mut flags = 0u32;
                    if unsafe {
                        capture_com.GetBuffer(
                            &mut data_ptr,
                            &mut num_frames,
                            &mut flags,
                            None,
                            None,
                        )
                    }
                    .is_err()
                    {
                        let _ = error_tx.try_send(StreamKind::Capture);
                        return;
                    }

                    let total_samples = num_frames as usize * ch;
                    if total_samples > 0 {
                        let silent = (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0
                            || data_ptr.is_null();
                        let writable = producer.slots().min(total_samples) / ch * ch;
                        if writable > 0
                            && let Ok(mut chunk) = producer.write_chunk(writable)
                        {
                            let (first, second) = chunk.as_mut_slices();
                            if silent {
                                first.fill(0.0);
                                second.fill(0.0);
                            } else {
                                let src = unsafe {
                                    std::slice::from_raw_parts(
                                        data_ptr as *const f32,
                                        writable,
                                    )
                                };
                                let n1 = first.len();
                                first.copy_from_slice(&src[..n1]);
                                second.copy_from_slice(&src[n1..]);
                            }
                            chunk.commit_all();
                        }
                    }

                    if unsafe { capture_com.ReleaseBuffer(num_frames) }.is_err() {
                        let _ = error_tx.try_send(StreamKind::Capture);
                        return;
                    }
                }
            }

            let _ = client.stop_stream();
        })?;

    match init_rx.recv_timeout(STREAM_INIT_TIMEOUT) {
        Ok(Ok((sample_rate, channels))) => Ok((
            CaptureStream {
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
                "capture initialization timed out".to_string(),
            ))
        }
        Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {
            let _ = handle.join();
            Err(AudioError::StreamInit(
                "capture thread exited before initialization".to_string(),
            ))
        }
    }
}

fn try_enable_raw_mode(client: &AudioClient) -> Result<(), AudioError> {
    let client2: IAudioClient2 = client
        .as_iaudioclient()
        .cast()
        .map_err(|e| AudioError::StreamInit(e.to_string()))?;
    let props = AudioClientProperties {
        cbSize: size_of::<AudioClientProperties>() as u32,
        bIsOffload: FALSE,
        eCategory: AudioCategory_Communications,
        Options: AUDCLNT_STREAMOPTIONS_RAW,
    };
    unsafe { client2.SetClientProperties(&props) }
        .map_err(|e| AudioError::StreamInit(e.to_string()))
}
