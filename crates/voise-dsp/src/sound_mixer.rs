use std::sync::Arc;
use voise_core::{INTERNAL_FRAME_SAMPLES, MAX_SOUND_VOICES, MixerGains, PlayMode};

const I16_TO_F32: f32 = 1.0 / 32768.0;

struct Voice {
    key: u64,
    data: Arc<[i16]>,
    position: usize,
    gain: f32,
    serial: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerOutcome {
    Started,
    Stopped,
}

pub struct SoundMixer {
    voices: [Option<Voice>; MAX_SOUND_VOICES],
    next_serial: u64,
    changed: bool,
}

impl Default for SoundMixer {
    fn default() -> Self {
        Self::new()
    }
}

impl SoundMixer {
    pub fn new() -> Self {
        Self {
            voices: std::array::from_fn(|_| None),
            next_serial: 0,
            changed: false,
        }
    }

    pub fn trigger(
        &mut self,
        key: u64,
        data: &Arc<[i16]>,
        mode: PlayMode,
        volume_percent: f32,
    ) -> TriggerOutcome {
        match mode {
            PlayMode::Toggle if self.is_playing(key) => {
                self.stop_key(key);
                return TriggerOutcome::Stopped;
            }
            PlayMode::StopOthers => self.stop_all(),
            PlayMode::Overlap | PlayMode::Toggle => {}
        }
        if data.is_empty() {
            return TriggerOutcome::Stopped;
        }

        let slot = self.claim_slot();
        self.next_serial += 1;
        self.voices[slot] = Some(Voice {
            key,
            data: Arc::clone(data),
            position: 0,
            gain: MixerGains::slider_to_linear(volume_percent),
            serial: self.next_serial,
        });
        self.changed = true;
        TriggerOutcome::Started
    }

    fn claim_slot(&self) -> usize {
        if let Some(free) = self.voices.iter().position(Option::is_none) {
            return free;
        }
        self.voices
            .iter()
            .enumerate()
            .filter_map(|(index, voice)| voice.as_ref().map(|v| (index, v.serial)))
            .min_by_key(|&(_, serial)| serial)
            .map_or(0, |(index, _)| index)
    }

    pub fn is_playing(&self, key: u64) -> bool {
        self.voices
            .iter()
            .flatten()
            .any(|voice| voice.key == key)
    }

    pub fn stop_key(&mut self, key: u64) {
        for slot in &mut self.voices {
            if slot.as_ref().is_some_and(|voice| voice.key == key) {
                *slot = None;
                self.changed = true;
            }
        }
    }

    pub fn stop_all(&mut self) {
        for slot in &mut self.voices {
            if slot.take().is_some() {
                self.changed = true;
            }
        }
    }

    pub fn active_voices(&self) -> usize {
        self.voices.iter().flatten().count()
    }

    pub fn is_idle(&self) -> bool {
        self.voices.iter().all(Option::is_none)
    }

    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    pub fn playing_keys(&self, out: &mut [u64; MAX_SOUND_VOICES]) -> usize {
        let mut count = 0;
        for voice in self.voices.iter().flatten() {
            if !out[..count].contains(&voice.key) {
                out[count] = voice.key;
                count += 1;
            }
        }
        count
    }

    pub fn render(&mut self, out: &mut [f32; INTERNAL_FRAME_SAMPLES]) -> bool {
        out.fill(0.0);
        let mut any = false;
        for slot in &mut self.voices {
            let Some(voice) = slot.as_mut() else {
                continue;
            };
            any = true;
            let remaining = voice.data.len() - voice.position;
            let count = remaining.min(INTERNAL_FRAME_SAMPLES);
            let source = &voice.data[voice.position..voice.position + count];
            let scale = voice.gain * I16_TO_F32;
            for (dst, &sample) in out.iter_mut().zip(source) {
                *dst += f32::from(sample) * scale;
            }
            voice.position += count;
            if voice.position >= voice.data.len() {
                *slot = None;
                self.changed = true;
            }
        }
        any
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(value: f32, len: usize) -> Arc<[i16]> {
        vec![(value * 32768.0) as i16; len].into()
    }

    fn rendered(mixer: &mut SoundMixer) -> [f32; INTERNAL_FRAME_SAMPLES] {
        let mut out = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        mixer.render(&mut out);
        out
    }

    #[test]
    fn two_clips_sum_and_finished_voices_are_removed() {
        let mut mixer = SoundMixer::new();
        mixer.trigger(1, &clip(0.25, INTERNAL_FRAME_SAMPLES), PlayMode::Overlap, 100.0);
        mixer.trigger(2, &clip(0.125, INTERNAL_FRAME_SAMPLES * 2), PlayMode::Overlap, 100.0);
        assert_eq!(mixer.active_voices(), 2);

        let first = rendered(&mut mixer);
        assert!((first[0] - 0.375).abs() < 1e-6);
        assert_eq!(mixer.active_voices(), 1);
        assert!(!mixer.is_playing(1));
        assert!(mixer.is_playing(2));

        let second = rendered(&mut mixer);
        assert!((second[10] - 0.125).abs() < 1e-6);
        assert!(mixer.is_idle());

        let silent = rendered(&mut mixer);
        assert!(silent.iter().all(|s| *s == 0.0));
    }

    #[test]
    fn partial_last_frame_is_zero_padded() {
        let mut mixer = SoundMixer::new();
        mixer.trigger(1, &clip(0.5, INTERNAL_FRAME_SAMPLES + 10), PlayMode::Overlap, 100.0);
        let _ = rendered(&mut mixer);
        let tail = rendered(&mut mixer);
        assert!((tail[9] - 0.5).abs() < 1e-6);
        assert_eq!(tail[10], 0.0);
        assert!(mixer.is_idle());
    }

    #[test]
    fn per_sound_volume_uses_the_mixer_curve() {
        let mut mixer = SoundMixer::new();
        mixer.trigger(1, &clip(0.75, INTERNAL_FRAME_SAMPLES), PlayMode::Overlap, 50.0);
        let out = rendered(&mut mixer);
        assert!((out[0] - 0.75 * 0.25).abs() < 1e-6);

        mixer.trigger(2, &clip(0.75, INTERNAL_FRAME_SAMPLES), PlayMode::Overlap, 0.0);
        let muted = rendered(&mut mixer);
        assert_eq!(muted[0], 0.0);
    }

    #[test]
    fn overlap_cap_drops_the_oldest_voice() {
        let mut mixer = SoundMixer::new();
        let long = clip(0.01, INTERNAL_FRAME_SAMPLES * 100);
        for key in 1..=MAX_SOUND_VOICES as u64 {
            mixer.trigger(key, &long, PlayMode::Overlap, 100.0);
        }
        assert_eq!(mixer.active_voices(), MAX_SOUND_VOICES);
        assert!(mixer.is_playing(1));

        mixer.trigger(100, &long, PlayMode::Overlap, 100.0);
        assert_eq!(mixer.active_voices(), MAX_SOUND_VOICES);
        assert!(!mixer.is_playing(1));
        assert!(mixer.is_playing(2));
        assert!(mixer.is_playing(100));

        mixer.trigger(101, &long, PlayMode::Overlap, 100.0);
        assert!(!mixer.is_playing(2));
        assert!(mixer.is_playing(3));
    }

    #[test]
    fn same_sound_overlaps_with_itself_in_overlap_mode() {
        let mut mixer = SoundMixer::new();
        let long = clip(0.1, INTERNAL_FRAME_SAMPLES * 4);
        mixer.trigger(5, &long, PlayMode::Overlap, 100.0);
        mixer.trigger(5, &long, PlayMode::Overlap, 100.0);
        assert_eq!(mixer.active_voices(), 2);
        let mut keys = [0_u64; MAX_SOUND_VOICES];
        assert_eq!(mixer.playing_keys(&mut keys), 1);
        assert_eq!(keys[0], 5);
    }

    #[test]
    fn stop_others_silences_everything_else_first() {
        let mut mixer = SoundMixer::new();
        let long = clip(0.1, INTERNAL_FRAME_SAMPLES * 4);
        mixer.trigger(1, &long, PlayMode::Overlap, 100.0);
        mixer.trigger(2, &long, PlayMode::Overlap, 100.0);
        let outcome = mixer.trigger(3, &long, PlayMode::StopOthers, 100.0);
        assert_eq!(outcome, TriggerOutcome::Started);
        assert_eq!(mixer.active_voices(), 1);
        assert!(mixer.is_playing(3));
        assert!(!mixer.is_playing(1));
        assert!(!mixer.is_playing(2));
    }

    #[test]
    fn toggle_stops_when_pressed_again_and_restarts_after() {
        let mut mixer = SoundMixer::new();
        let long = clip(0.1, INTERNAL_FRAME_SAMPLES * 4);
        assert_eq!(
            mixer.trigger(9, &long, PlayMode::Toggle, 100.0),
            TriggerOutcome::Started
        );
        assert!(mixer.is_playing(9));
        assert_eq!(
            mixer.trigger(9, &long, PlayMode::Toggle, 100.0),
            TriggerOutcome::Stopped
        );
        assert!(!mixer.is_playing(9));
        assert_eq!(
            mixer.trigger(9, &long, PlayMode::Toggle, 100.0),
            TriggerOutcome::Started
        );
        assert!(mixer.is_playing(9));
    }

    #[test]
    fn toggle_ignores_other_sounds_playing() {
        let mut mixer = SoundMixer::new();
        let long = clip(0.1, INTERNAL_FRAME_SAMPLES * 4);
        mixer.trigger(1, &long, PlayMode::Overlap, 100.0);
        mixer.trigger(2, &long, PlayMode::Toggle, 100.0);
        assert_eq!(mixer.active_voices(), 2);
    }

    #[test]
    fn stop_all_and_change_flag() {
        let mut mixer = SoundMixer::new();
        let long = clip(0.1, INTERNAL_FRAME_SAMPLES * 4);
        assert!(!mixer.take_changed());
        mixer.trigger(1, &long, PlayMode::Overlap, 100.0);
        assert!(mixer.take_changed());
        assert!(!mixer.take_changed());
        mixer.stop_all();
        assert!(mixer.is_idle());
        assert!(mixer.take_changed());
        mixer.stop_all();
        assert!(!mixer.take_changed());
    }

    #[test]
    fn empty_clip_never_starts() {
        let mut mixer = SoundMixer::new();
        let empty: Arc<[i16]> = Vec::<i16>::new().into();
        assert_eq!(
            mixer.trigger(1, &empty, PlayMode::Overlap, 100.0),
            TriggerOutcome::Stopped
        );
        assert!(mixer.is_idle());
    }

    #[test]
    fn i16_samples_map_to_the_unit_range() {
        let mut mixer = SoundMixer::new();
        let data: Arc<[i16]> = vec![i16::MIN; INTERNAL_FRAME_SAMPLES].into();
        mixer.trigger(1, &data, PlayMode::Overlap, 100.0);
        assert_eq!(rendered(&mut mixer)[0], -1.0);

        let peak: Arc<[i16]> = vec![i16::MAX; INTERNAL_FRAME_SAMPLES].into();
        mixer.trigger(2, &peak, PlayMode::Overlap, 100.0);
        assert!((rendered(&mut mixer)[0] - 32767.0 / 32768.0).abs() < 1e-6);
    }

    #[test]
    fn sfx_bus_gains_apply_to_each_output_through_the_mixer_graph() {
        use crate::mixer::MixerGraph;

        let gains = MixerGains {
            sfx_virtual: 100.0,
            sfx_monitor: 50.0,
            ..MixerGains::default()
        };
        let mut graph = MixerGraph::new(gains, false, false);
        let mut sounds = SoundMixer::new();
        sounds.trigger(1, &clip(0.25, INTERNAL_FRAME_SAMPLES), PlayMode::Overlap, 100.0);
        sounds.trigger(2, &clip(0.25, INTERNAL_FRAME_SAMPLES), PlayMode::Overlap, 100.0);

        let mut sfx = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        assert!(sounds.render(&mut sfx));

        let voice = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        let mut out_virtual = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        let mut out_monitor = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        graph.process_frame(&voice, Some(&sfx), &mut out_virtual, &mut out_monitor);

        assert!((out_virtual[0] - 0.5).abs() < 1e-6);
        assert!((out_monitor[0] - 0.5 * 0.25).abs() < 1e-6);
    }
}
