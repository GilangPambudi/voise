use super::stream::{StreamThread, watch_core_errors};
use super::{INTERNAL_RATE, StreamKind, audio_format_pod};
use crate::error::AudioError;
use crossbeam_channel::Sender;
use pipewire as pw;
use pw::properties::properties;
use pw::spa;
use pw::stream::{StreamFlags, StreamState};
use std::rc::Rc;
use voise_core::EngineEvent;

pub type CaptureStream = StreamThread;

const CAPTURE_CHANNELS: u32 = 1;

pub fn start_capture(
    device_id: &str,
    bypass_windows_fx: bool,
    producer: rtrb::Producer<f32>,
    event_tx: Sender<EngineEvent>,
    error_tx: Sender<StreamKind>,
) -> Result<(CaptureStream, u32, u16), AudioError> {
    start_capture_with(
        device_id,
        bypass_windows_fx,
        true,
        producer,
        event_tx,
        error_tx,
    )
}

pub fn copy_le_f32(bytes: &[u8], producer: &mut rtrb::Producer<f32>) -> usize {
    let samples = bytes.len() / 4;
    let writable = producer.slots().min(samples);
    if writable == 0 {
        return 0;
    }
    match producer.write_chunk_uninit(writable) {
        Ok(chunk) => chunk.fill_from_iter(
            bytes
                .chunks_exact(4)
                .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        ),
        Err(_) => 0,
    }
}

pub fn start_capture_with(
    device_id: &str,
    _bypass_windows_fx: bool,
    realtime: bool,
    producer: rtrb::Producer<f32>,
    _event_tx: Sender<EngineEvent>,
    error_tx: Sender<StreamKind>,
) -> Result<(CaptureStream, u32, u16), AudioError> {
    let target = device_id.to_string();
    StreamThread::spawn("voise-capture", move |ctx| {
        let stream = pw::stream::StreamRc::new(
            ctx.core.clone(),
            "Voise capture",
            properties! {
                *pw::keys::MEDIA_TYPE => "Audio",
                *pw::keys::MEDIA_CATEGORY => "Capture",
                *pw::keys::MEDIA_ROLE => "Communication",
                *pw::keys::APP_NAME => "Voise",
                *pw::keys::NODE_NAME => "voise_capture",
                *pw::keys::NODE_LATENCY => "480/48000",
                *pw::keys::TARGET_OBJECT => target.as_str(),
                "node.dont-reconnect" => "true",
            },
        )
        .map_err(|e| AudioError::StreamInit(format!("pipewire capture stream: {e}")))?;

        let fail = Rc::new(ctx.fail_once(move || {
            let _ = error_tx.try_send(StreamKind::Capture);
        }));
        let core_listener = watch_core_errors(ctx, Rc::clone(&fail));
        let listener = stream
            .add_local_listener_with_user_data(producer)
            .state_changed(move |_, _, _old, new| {
                if matches!(new, StreamState::Error(_) | StreamState::Unconnected) {
                    fail();
                }
            })
            .process(|stream, producer| {
                let Some(mut buffer) = stream.dequeue_buffer() else {
                    return;
                };
                let Some(data) = buffer.datas_mut().first_mut() else {
                    return;
                };
                let offset = data.chunk().offset() as usize;
                let size = data.chunk().size() as usize;
                if let Some(bytes) = data.data() {
                    let end = offset.saturating_add(size).min(bytes.len());
                    let start = offset.min(end);
                    copy_le_f32(&bytes[start..end], producer);
                }
            })
            .register()
            .map_err(|e| AudioError::StreamInit(format!("pipewire capture listener: {e}")))?;

        let format = audio_format_pod(INTERNAL_RATE, CAPTURE_CHANNELS)?;
        let pod = spa::pod::Pod::from_bytes(&format)
            .ok_or_else(|| AudioError::StreamInit("invalid capture format pod".to_string()))?;
        let mut flags = StreamFlags::AUTOCONNECT | StreamFlags::MAP_BUFFERS;
        if realtime {
            flags |= StreamFlags::RT_PROCESS;
        }
        stream
            .connect(spa::utils::Direction::Input, None, flags, &mut [pod])
            .map_err(|e| AudioError::StreamInit(format!("pipewire capture connect: {e}")))?;

        Ok((
            Box::new((listener, stream, core_listener)) as Box<dyn std::any::Any>,
            INTERNAL_RATE,
            CAPTURE_CHANNELS as u16,
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_little_endian_floats_into_the_ring() {
        let (mut prod, mut cons) = rtrb::RingBuffer::new(4);
        let mut bytes = Vec::new();
        for v in [0.5_f32, -0.25, 1.0, 0.0, 0.75] {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        assert_eq!(copy_le_f32(&bytes, &mut prod), 4);
        let chunk = cons.read_chunk(4).expect("four samples");
        let (a, b) = chunk.as_slices();
        let got: Vec<f32> = a.iter().chain(b.iter()).copied().collect();
        assert_eq!(got, vec![0.5, -0.25, 1.0, 0.0]);
        chunk.commit_all();
        assert_eq!(copy_le_f32(&bytes[..3], &mut prod), 0);
    }
}
