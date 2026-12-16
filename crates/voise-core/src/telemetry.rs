use crate::dsp_params::INTERNAL_SAMPLE_RATE;
use crate::soundboard::MAX_SOUND_VOICES;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TelemetrySnapshot {
    pub input_rms: f32,
    pub input_peak: f32,
    pub output_rms: f32,
    pub process_time_us: u32,
    pub xrun_count: u64,
    pub active_sample_rate: u32,
    pub active_latency_ms: u32,
    pub working_set_mb: f32,
}

#[derive(Debug)]
pub struct AtomicTelemetry {
    input_rms_bits: AtomicU32,
    input_peak_bits: AtomicU32,
    output_rms_bits: AtomicU32,
    process_time_us: AtomicU32,
    xrun_count: AtomicU64,
    active_sample_rate: AtomicU32,
    active_latency_ms: AtomicU32,
    working_set_mb_bits: AtomicU32,
    playing_sounds: [AtomicU64; MAX_SOUND_VOICES],
}

impl Default for AtomicTelemetry {
    fn default() -> Self {
        Self::new()
    }
}

impl AtomicTelemetry {
    pub fn new() -> Self {
        Self {
            input_rms_bits: AtomicU32::new(0.0_f32.to_bits()),
            input_peak_bits: AtomicU32::new(0.0_f32.to_bits()),
            output_rms_bits: AtomicU32::new(0.0_f32.to_bits()),
            process_time_us: AtomicU32::new(0),
            xrun_count: AtomicU64::new(0),
            active_sample_rate: AtomicU32::new(INTERNAL_SAMPLE_RATE),
            active_latency_ms: AtomicU32::new(10),
            working_set_mb_bits: AtomicU32::new(0.0_f32.to_bits()),
            playing_sounds: std::array::from_fn(|_| AtomicU64::new(0)),
        }
    }

    pub fn set_playing_sounds(&self, keys: &[u64]) {
        for (index, slot) in self.playing_sounds.iter().enumerate() {
            slot.store(keys.get(index).copied().unwrap_or(0), Ordering::Relaxed);
        }
    }

    pub fn is_sound_playing(&self, key: u64) -> bool {
        key != 0
            && self
                .playing_sounds
                .iter()
                .any(|slot| slot.load(Ordering::Relaxed) == key)
    }

    pub fn any_sound_playing(&self) -> bool {
        self.playing_sounds
            .iter()
            .any(|slot| slot.load(Ordering::Relaxed) != 0)
    }

    pub fn set_input_levels(&self, rms: f32, peak: f32) {
        self.input_rms_bits.store(rms.to_bits(), Ordering::Relaxed);
        self.input_peak_bits
            .store(peak.to_bits(), Ordering::Relaxed);
    }

    pub fn set_output_rms(&self, rms: f32) {
        self.output_rms_bits.store(rms.to_bits(), Ordering::Relaxed);
    }

    pub fn set_process_time_us(&self, us: u32) {
        self.process_time_us.store(us, Ordering::Relaxed);
    }

    pub fn inc_xruns(&self) {
        self.xrun_count.fetch_add(1, Ordering::Relaxed);
    }

    pub fn set_active_sample_rate(&self, hz: u32) {
        self.active_sample_rate.store(hz, Ordering::Relaxed);
    }

    pub fn set_active_latency_ms(&self, ms: u32) {
        self.active_latency_ms.store(ms, Ordering::Relaxed);
    }

    pub fn set_working_set_mb(&self, mb: f32) {
        self.working_set_mb_bits
            .store(mb.to_bits(), Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> TelemetrySnapshot {
        TelemetrySnapshot {
            input_rms: f32::from_bits(self.input_rms_bits.load(Ordering::Relaxed)),
            input_peak: f32::from_bits(self.input_peak_bits.load(Ordering::Relaxed)),
            output_rms: f32::from_bits(self.output_rms_bits.load(Ordering::Relaxed)),
            process_time_us: self.process_time_us.load(Ordering::Relaxed),
            xrun_count: self.xrun_count.load(Ordering::Relaxed),
            active_sample_rate: self.active_sample_rate.load(Ordering::Relaxed),
            active_latency_ms: self.active_latency_ms.load(Ordering::Relaxed),
            working_set_mb: f32::from_bits(self.working_set_mb_bits.load(Ordering::Relaxed)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_telemetry_round_trip() {
        let tel = AtomicTelemetry::new();
        tel.set_input_levels(0.25, 0.75);
        tel.set_output_rms(0.2);
        tel.set_process_time_us(840);
        tel.inc_xruns();
        tel.inc_xruns();
        tel.set_active_latency_ms(30);
        tel.set_working_set_mb(28.5);

        let snap = tel.snapshot();
        assert!((snap.input_rms - 0.25).abs() < 1e-6);
        assert!((snap.input_peak - 0.75).abs() < 1e-6);
        assert!((snap.output_rms - 0.2).abs() < 1e-6);
        assert_eq!(snap.process_time_us, 840);
        assert_eq!(snap.xrun_count, 2);
        assert_eq!(snap.active_sample_rate, 48_000);
        assert_eq!(snap.active_latency_ms, 30);
        assert!((snap.working_set_mb - 28.5).abs() < 1e-6);
    }

    #[test]
    fn playing_sounds_publish_and_clear() {
        let tel = AtomicTelemetry::new();
        assert!(!tel.is_sound_playing(7));
        assert!(!tel.any_sound_playing());
        tel.set_playing_sounds(&[7, 9]);
        assert!(tel.any_sound_playing());
        assert!(tel.is_sound_playing(7));
        assert!(tel.is_sound_playing(9));
        assert!(!tel.is_sound_playing(0));
        tel.set_playing_sounds(&[9]);
        assert!(!tel.is_sound_playing(7));
        tel.set_playing_sounds(&[]);
        assert!(!tel.is_sound_playing(9));
        assert!(!tel.any_sound_playing());
    }
}
