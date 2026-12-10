use super::stream::{StreamThread, watch_core_errors};
use super::{INTERNAL_RATE, StreamKind, VIRTUAL_NODE_NAME, audio_format_pod, is_virtual_output};
use crate::error::AudioError;
use crossbeam_channel::Sender;
use pipewire as pw;
use pw::properties::properties;
use pw::spa;
use pw::stream::{StreamFlags, StreamState};
use std::rc::Rc;
use std::sync::Arc;
use voise_core::{AtomicTelemetry, VOISE_MICROPHONE_NAME};

pub type RenderStream = StreamThread;

const RENDER_CUSHION_MS: usize = 30;
const RENDER_HIGH_MS: usize = 150;
const FADE_FRAMES: usize = 48;
const FALLBACK_FRAMES: usize = 480;
const MAX_RENDER_CHANNELS: usize = 2;

pub fn render_cushion_samples(rate: usize, channels: usize) -> usize {
    (rate * RENDER_CUSHION_MS / 1000).max(1) * channels.max(1)
}

pub fn next_primed(
    primed: bool,
    queued_samples: usize,
    target_samples: usize,
    underrun: bool,
) -> bool {
    if underrun {
        false
    } else if primed {
        true
    } else {
        queued_samples >= target_samples
    }
}

pub struct RenderState {
    consumer: rtrb::Consumer<f32>,
    telemetry: Arc<AtomicTelemetry>,
    channels: usize,
    primed: bool,
    target_samples: usize,
    high_samples: usize,
    fade_in_pos: usize,
    last_frame: [f32; MAX_RENDER_CHANNELS],
}

impl RenderState {
    pub fn new(
        consumer: rtrb::Consumer<f32>,
        telemetry: Arc<AtomicTelemetry>,
        channels: usize,
    ) -> Self {
        let channels = channels.clamp(1, MAX_RENDER_CHANNELS);
        let rate = INTERNAL_RATE as usize;
        Self {
            consumer,
            telemetry,
            channels,
            primed: false,
            target_samples: render_cushion_samples(rate, channels),
            high_samples: (rate * RENDER_HIGH_MS / 1000) * channels,
            fade_in_pos: 0,
            last_frame: [0.0; MAX_RENDER_CHANNELS],
        }
    }

    fn write_sample(out: &mut [u8], index: usize, value: f32) {
        let start = index * 4;
        out[start..start + 4].copy_from_slice(&value.to_le_bytes());
    }

    pub fn fill(&mut self, out: &mut [u8]) {
        let ch = self.channels;
        let needed_samples = (out.len() / 4 / ch) * ch;

        if !self.primed && next_primed(false, self.consumer.slots(), self.target_samples, false) {
            self.primed = true;
            self.fade_in_pos = 0;
        }
        if !self.primed {
            out.fill(0);
            return;
        }

        let queued = (self.consumer.slots() / ch) * ch;
        if queued > self.high_samples {
            let drop_samples = queued - self.target_samples;
            if let Ok(chunk) = self.consumer.read_chunk(drop_samples) {
                chunk.commit_all();
            }
        }

        let avail = (self.consumer.slots() / ch) * ch;
        let read_samples = avail.min(needed_samples);
        let fade_in_frames = FADE_FRAMES;
        if read_samples > 0
            && let Ok(chunk) = self.consumer.read_chunk(read_samples)
        {
            let (first, second) = chunk.as_slices();
            for (i, &s) in first.iter().chain(second.iter()).enumerate() {
                let frame = i / ch;
                let gain = if self.fade_in_pos + frame < fade_in_frames {
                    (self.fade_in_pos + frame + 1) as f32 / fade_in_frames as f32
                } else {
                    1.0
                };
                Self::write_sample(out, i, s * gain);
                if i + ch >= read_samples {
                    self.last_frame[i % ch] = s;
                }
            }
            chunk.commit_all();
            self.fade_in_pos = (self.fade_in_pos + read_samples / ch).min(fade_in_frames);
        }

        if read_samples < needed_samples {
            self.telemetry.inc_xruns();
            self.primed = next_primed(self.primed, 0, self.target_samples, true);
            self.fade_in_pos = 0;
            let missing_frames = (needed_samples - read_samples) / ch;
            let fade_count = missing_frames.min(FADE_FRAMES);
            for f in 0..fade_count {
                let gain = 1.0 - ((f + 1) as f32 / fade_count as f32);
                for (c, last) in self.last_frame.iter().take(ch).enumerate() {
                    Self::write_sample(out, read_samples + f * ch + c, last * gain);
                }
            }
            let silence_start = (read_samples + fade_count * ch) * 4;
            if silence_start < out.len() {
                out[silence_start..].fill(0);
            }
            self.last_frame = [0.0; MAX_RENDER_CHANNELS];
        }
    }
}

pub fn start_render(
    device_id: &str,
    consumer: rtrb::Consumer<f32>,
    telemetry: Arc<AtomicTelemetry>,
    kind: StreamKind,
    error_tx: Sender<StreamKind>,
) -> Result<(RenderStream, u32, u16), AudioError> {
    let target = device_id.to_string();
    let virtual_mic = is_virtual_output(device_id);
    let channels: u32 = if virtual_mic { 1 } else { 2 };
    StreamThread::spawn("voise-render", move |ctx| {
        let props = if virtual_mic {
            properties! {
                *pw::keys::MEDIA_TYPE => "Audio",
                *pw::keys::MEDIA_CLASS => "Audio/Source",
                *pw::keys::MEDIA_ROLE => "Communication",
                *pw::keys::APP_NAME => "Voise",
                *pw::keys::NODE_NAME => VIRTUAL_NODE_NAME,
                *pw::keys::NODE_DESCRIPTION => VOISE_MICROPHONE_NAME,
                *pw::keys::NODE_NICK => VOISE_MICROPHONE_NAME,
                *pw::keys::NODE_LATENCY => "480/48000",
                "device.icon-name" => "audio-input-microphone",
                "priority.session" => "1",
            }
        } else {
            properties! {
                *pw::keys::MEDIA_TYPE => "Audio",
                *pw::keys::MEDIA_CATEGORY => "Playback",
                *pw::keys::MEDIA_ROLE => "Communication",
                *pw::keys::APP_NAME => "Voise",
                *pw::keys::NODE_NAME => "voise_hear_myself",
                *pw::keys::NODE_DESCRIPTION => "Voise Hear Myself",
                *pw::keys::NODE_LATENCY => "480/48000",
                *pw::keys::TARGET_OBJECT => target.as_str(),
                "node.dont-reconnect" => "true",
            }
        };
        let stream = pw::stream::StreamRc::new(ctx.core.clone(), "Voise output", props)
            .map_err(|e| AudioError::StreamInit(format!("pipewire render stream: {e}")))?;

        let fail = Rc::new(ctx.fail_once(move || {
            let _ = error_tx.try_send(kind);
        }));
        let core_listener = watch_core_errors(ctx, Rc::clone(&fail));
        let state = RenderState::new(consumer, telemetry, channels as usize);
        let listener = stream
            .add_local_listener_with_user_data(state)
            .state_changed(move |_, _, _old, new| {
                if matches!(new, StreamState::Error(_) | StreamState::Unconnected) {
                    fail();
                }
            })
            .process(|stream, state| {
                let Some(mut buffer) = stream.dequeue_buffer() else {
                    return;
                };
                let requested = buffer.requested() as usize;
                let Some(data) = buffer.datas_mut().first_mut() else {
                    return;
                };
                let stride = 4 * state.channels;
                let frames = match data.data() {
                    Some(bytes) => {
                        let max_frames = bytes.len() / stride;
                        let frames = if requested > 0 {
                            requested.min(max_frames)
                        } else {
                            FALLBACK_FRAMES.min(max_frames)
                        };
                        state.fill(&mut bytes[..frames * stride]);
                        frames
                    }
                    None => 0,
                };
                let chunk = data.chunk_mut();
                *chunk.offset_mut() = 0;
                *chunk.stride_mut() = stride as i32;
                *chunk.size_mut() = (frames * stride) as u32;
            })
            .register()
            .map_err(|e| AudioError::StreamInit(format!("pipewire render listener: {e}")))?;

        let format = audio_format_pod(INTERNAL_RATE, channels)?;
        let pod = spa::pod::Pod::from_bytes(&format)
            .ok_or_else(|| AudioError::StreamInit("invalid render format pod".to_string()))?;
        let mut flags = StreamFlags::MAP_BUFFERS | StreamFlags::RT_PROCESS;
        if !virtual_mic {
            flags |= StreamFlags::AUTOCONNECT;
        }
        stream
            .connect(spa::utils::Direction::Output, None, flags, &mut [pod])
            .map_err(|e| AudioError::StreamInit(format!("pipewire render connect: {e}")))?;

        Ok((
            Box::new((listener, stream, core_listener)) as Box<dyn std::any::Any>,
            INTERNAL_RATE,
            channels as u16,
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_f32(bytes: &[u8]) -> Vec<f32> {
        let (frames, _) = bytes.as_chunks::<4>();
        frames.iter().map(|b| f32::from_le_bytes(*b)).collect()
    }

    fn push(prod: &mut rtrb::Producer<f32>, n: usize, value: f32) {
        for _ in 0..n {
            prod.push(value).expect("room");
        }
    }

    #[test]
    fn stays_silent_until_the_cushion_is_filled() {
        let (mut prod, cons) = rtrb::RingBuffer::new(48_000);
        let telemetry = Arc::new(AtomicTelemetry::default());
        let mut state = RenderState::new(cons, Arc::clone(&telemetry), 1);
        push(&mut prod, 100, 0.5);
        let mut out = vec![0xAAu8; 480 * 4];
        state.fill(&mut out);
        assert!(read_f32(&out).iter().all(|&s| s == 0.0));
        assert_eq!(telemetry.snapshot().xrun_count, 0);
    }

    #[test]
    fn plays_after_priming_and_fades_in() {
        let (mut prod, cons) = rtrb::RingBuffer::new(48_000);
        let telemetry = Arc::new(AtomicTelemetry::default());
        let mut state = RenderState::new(cons, telemetry, 1);
        push(&mut prod, 480 * 4, 0.5);
        let mut out = vec![0u8; 480 * 4];
        state.fill(&mut out);
        let samples = read_f32(&out);
        assert!(samples[0] > 0.0 && samples[0] < 0.5);
        assert!((samples[479] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn drops_stale_audio_down_to_the_cushion() {
        let (mut prod, cons) = rtrb::RingBuffer::new(48_000);
        let telemetry = Arc::new(AtomicTelemetry::default());
        let mut state = RenderState::new(cons, telemetry, 1);
        push(&mut prod, 24_000, 0.25);
        let mut out = vec![0u8; 480 * 4];
        state.fill(&mut out);
        let cushion = render_cushion_samples(48_000, 1);
        assert_eq!(prod.slots(), 48_000 - (cushion - 480));
    }

    #[test]
    fn underrun_counts_xrun_and_reprimes() {
        let (mut prod, cons) = rtrb::RingBuffer::new(48_000);
        let telemetry = Arc::new(AtomicTelemetry::default());
        let mut state = RenderState::new(cons, Arc::clone(&telemetry), 2);
        push(&mut prod, render_cushion_samples(48_000, 2), 0.5);
        let mut out = vec![0u8; 2000 * 2 * 4];
        state.fill(&mut out);
        assert_eq!(telemetry.snapshot().xrun_count, 1);
        let samples = read_f32(&out);
        assert!(samples.last().is_some_and(|&s| s == 0.0));
        push(&mut prod, 480, 0.5);
        let mut next = vec![0u8; 480 * 2 * 4];
        state.fill(&mut next);
        assert!(read_f32(&next).iter().all(|&s| s == 0.0));
    }
}
