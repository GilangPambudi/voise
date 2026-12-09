use voise_core::{INTERNAL_FRAME_SAMPLES, INTERNAL_SAMPLE_RATE, MixerGains};

const PARAM_SMOOTH_MS: f32 = 7.0;
const MUTE_RAMP_MS: f32 = 5.0;

#[derive(Debug, Clone, Copy)]
struct SmoothedParam {
    current: f32,
    target: f32,
    coeff: f32,
}

impl SmoothedParam {
    fn new(initial: f32, time_ms: f32) -> Self {
        let coeff = (-1.0 / (time_ms * 0.001 * INTERNAL_SAMPLE_RATE as f32)).exp();
        Self {
            current: initial,
            target: initial,
            coeff,
        }
    }

    fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    fn snap(&mut self, value: f32) {
        self.current = value;
        self.target = value;
    }

    #[inline]
    fn next_sample(&mut self) -> f32 {
        self.current = self.coeff * self.current + (1.0 - self.coeff) * self.target;
        if (self.current - self.target).abs() < 1e-6 {
            self.current = self.target;
        }
        self.current
    }
}

#[derive(Debug, Clone)]
pub struct MixerGraph {
    hear_myself: bool,
    gains: MixerGains,
    voice_virtual: SmoothedParam,
    voice_monitor: SmoothedParam,
    sfx_virtual: SmoothedParam,
    sfx_monitor: SmoothedParam,
    master_virtual: SmoothedParam,
    master_monitor: SmoothedParam,
    mute_ramp: SmoothedParam,
}

impl MixerGraph {
    pub fn new(gains: MixerGains, hear_myself: bool, muted: bool) -> Self {
        let clamped = gains.clamped();
        let vv = MixerGains::slider_to_linear(clamped.voice_virtual);
        let vm = if hear_myself {
            MixerGains::slider_to_linear(clamped.voice_monitor)
        } else {
            0.0
        };
        let sv = MixerGains::slider_to_linear(clamped.sfx_virtual);
        let sm = MixerGains::slider_to_linear(clamped.sfx_monitor);
        let mv = MixerGains::slider_to_linear(clamped.master_virtual);
        let mm = MixerGains::slider_to_linear(clamped.master_monitor);
        let mute_val = if muted { 0.0 } else { 1.0 };

        Self {
            hear_myself,
            gains: clamped,
            voice_virtual: SmoothedParam::new(vv, PARAM_SMOOTH_MS),
            voice_monitor: SmoothedParam::new(vm, PARAM_SMOOTH_MS),
            sfx_virtual: SmoothedParam::new(sv, PARAM_SMOOTH_MS),
            sfx_monitor: SmoothedParam::new(sm, PARAM_SMOOTH_MS),
            master_virtual: SmoothedParam::new(mv, PARAM_SMOOTH_MS),
            master_monitor: SmoothedParam::new(mm, PARAM_SMOOTH_MS),
            mute_ramp: SmoothedParam::new(mute_val, MUTE_RAMP_MS),
        }
    }

    pub fn set_gains(&mut self, gains: MixerGains) {
        let clamped = gains.clamped();
        self.gains = clamped;
        self.voice_virtual
            .set_target(MixerGains::slider_to_linear(clamped.voice_virtual));
        self.voice_monitor.set_target(if self.hear_myself {
            MixerGains::slider_to_linear(clamped.voice_monitor)
        } else {
            0.0
        });
        self.sfx_virtual
            .set_target(MixerGains::slider_to_linear(clamped.sfx_virtual));
        self.sfx_monitor
            .set_target(MixerGains::slider_to_linear(clamped.sfx_monitor));
        self.master_virtual
            .set_target(MixerGains::slider_to_linear(clamped.master_virtual));
        self.master_monitor
            .set_target(MixerGains::slider_to_linear(clamped.master_monitor));
    }

    pub fn set_hear_myself(&mut self, hear_myself: bool) {
        self.hear_myself = hear_myself;
        self.voice_monitor.set_target(if hear_myself {
            MixerGains::slider_to_linear(self.gains.voice_monitor)
        } else {
            0.0
        });
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.mute_ramp.set_target(if muted { 0.0 } else { 1.0 });
    }

    pub fn reset(&mut self, muted: bool) {
        self.voice_virtual
            .snap(MixerGains::slider_to_linear(self.gains.voice_virtual));
        self.voice_monitor.snap(if self.hear_myself {
            MixerGains::slider_to_linear(self.gains.voice_monitor)
        } else {
            0.0
        });
        self.sfx_virtual
            .snap(MixerGains::slider_to_linear(self.gains.sfx_virtual));
        self.sfx_monitor
            .snap(MixerGains::slider_to_linear(self.gains.sfx_monitor));
        self.master_virtual
            .snap(MixerGains::slider_to_linear(self.gains.master_virtual));
        self.master_monitor
            .snap(MixerGains::slider_to_linear(self.gains.master_monitor));
        self.mute_ramp.snap(if muted { 0.0 } else { 1.0 });
    }

    pub fn process_frame(
        &mut self,
        voice_48k_mono: &[f32; INTERNAL_FRAME_SAMPLES],
        sfx_48k_mono: Option<&[f32; INTERNAL_FRAME_SAMPLES]>,
        out_virtual: &mut [f32; INTERNAL_FRAME_SAMPLES],
        out_monitor: &mut [f32; INTERNAL_FRAME_SAMPLES],
    ) {
        for i in 0..INTERNAL_FRAME_SAMPLES {
            let mute_g = self.mute_ramp.next_sample();
            let voice = voice_48k_mono[i] * mute_g;
            let sfx = sfx_48k_mono
                .map_or(0.0, |buf| buf[i])
                .clamp(-4.0, 4.0);
            let sfx = if sfx.is_finite() { sfx } else { 0.0 };

            let vv = self.voice_virtual.next_sample();
            let vm = self.voice_monitor.next_sample();
            let sv = self.sfx_virtual.next_sample();
            let sm = self.sfx_monitor.next_sample();
            let mv = self.master_virtual.next_sample();
            let mm = self.master_monitor.next_sample();

            out_virtual[i] = (voice * vv + sfx * sv) * mv;
            out_monitor[i] = (voice * vm + sfx * sm) * mm;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixer_isolates_virtual_and_monitor_buses() {
        let mut mixer = MixerGraph::new(MixerGains::default(), false, false);
        let voice = [0.5_f32; INTERNAL_FRAME_SAMPLES];
        let mut out_virtual = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        let mut out_monitor = [0.0_f32; INTERNAL_FRAME_SAMPLES];

        mixer.process_frame(&voice, None, &mut out_virtual, &mut out_monitor);
        assert!((out_virtual[0] - 0.5).abs() < 1e-6);
        assert!((out_monitor[0] - 0.0).abs() < 1e-6);

        let sfx = [0.4_f32; INTERNAL_FRAME_SAMPLES];
        mixer.process_frame(&voice, Some(&sfx), &mut out_virtual, &mut out_monitor);
        assert!((out_virtual[0] - 0.6).abs() < 1e-6);
        assert!((out_monitor[0] - 0.1).abs() < 1e-6);
    }

    #[test]
    fn mute_ramp_fades_to_zero_without_step() {
        let mut mixer = MixerGraph::new(MixerGains::default(), true, false);
        let voice = [0.8_f32; INTERNAL_FRAME_SAMPLES];
        let mut out_virtual = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        let mut out_monitor = [0.0_f32; INTERNAL_FRAME_SAMPLES];

        mixer.set_muted(true);
        mixer.process_frame(&voice, None, &mut out_virtual, &mut out_monitor);
        assert!(out_virtual[0] > 0.7);
        assert!(out_virtual[INTERNAL_FRAME_SAMPLES - 1] < 0.15);

        for _ in 0..7 {
            mixer.process_frame(&voice, None, &mut out_virtual, &mut out_monitor);
        }
        assert!(out_virtual[INTERNAL_FRAME_SAMPLES - 1].abs() < 1e-5);
        assert!(out_monitor[INTERNAL_FRAME_SAMPLES - 1].abs() < 1e-5);
    }
}
