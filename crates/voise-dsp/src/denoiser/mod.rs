pub mod deepfilter;
pub mod rnnoise;

use deep_filter_rt::tract::DfTract;
use deepfilter::DeepFilterDenoiser;
use rnnoise::RnnoiseDenoiser;
use voise_core::{DenoiserEngine, INTERNAL_FRAME_SAMPLES};

pub trait Denoiser: Send {
    fn process_frame(
        &mut self,
        input: &[f32; INTERNAL_FRAME_SAMPLES],
        output: &mut [f32; INTERNAL_FRAME_SAMPLES],
    );
    fn reset(&mut self);
    fn algorithmic_delay_samples(&self) -> usize;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveMode {
    Off,
    Rnnoise,
    DeepFilter,
}

pub struct DualDenoiser {
    enabled: bool,
    selected_engine: DenoiserEngine,
    active_mode: ActiveMode,
    prev_mode: ActiveMode,
    crossfade_pos: usize,
    rnnoise: RnnoiseDenoiser,
    deep_filter: Option<DeepFilterDenoiser>,
    fade_out_buf: [f32; INTERNAL_FRAME_SAMPLES],
    fade_in_buf: [f32; INTERNAL_FRAME_SAMPLES],
}

impl DualDenoiser {
    pub fn new(enabled: bool, engine: DenoiserEngine) -> Self {
        let active_mode = Self::resolve_mode(enabled, engine, false);
        Self {
            enabled,
            selected_engine: engine,
            active_mode,
            prev_mode: active_mode,
            crossfade_pos: INTERNAL_FRAME_SAMPLES,
            rnnoise: RnnoiseDenoiser::new(),
            deep_filter: None,
            fade_out_buf: [0.0; INTERNAL_FRAME_SAMPLES],
            fade_in_buf: [0.0; INTERNAL_FRAME_SAMPLES],
        }
    }

    fn resolve_mode(
        enabled: bool,
        engine: DenoiserEngine,
        has_deep_filter: bool,
    ) -> ActiveMode {
        if !enabled {
            return ActiveMode::Off;
        }
        match engine {
            DenoiserEngine::Rnnoise => ActiveMode::Rnnoise,
            DenoiserEngine::DeepFilterNet3 => {
                if has_deep_filter {
                    ActiveMode::DeepFilter
                } else {
                    ActiveMode::Rnnoise
                }
            }
        }
    }

    fn transition_if_needed(&mut self) {
        let next = Self::resolve_mode(
            self.enabled,
            self.selected_engine,
            self.deep_filter.is_some(),
        );
        if next != self.active_mode {
            self.prev_mode = self.active_mode;
            self.active_mode = next;
            self.crossfade_pos = 0;
            match next {
                ActiveMode::Off => {}
                ActiveMode::Rnnoise => self.rnnoise.reset(),
                ActiveMode::DeepFilter => {
                    if let Some(df) = self.deep_filter.as_mut() {
                        df.reset();
                    }
                }
            }
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        self.transition_if_needed();
    }

    pub fn set_engine(&mut self, engine: DenoiserEngine) {
        self.selected_engine = engine;
        self.transition_if_needed();
    }

    pub fn install_deep_filter(&mut self, df: Box<DfTract>) -> Option<Box<DfTract>> {
        let prev = self.deep_filter.take().map(DeepFilterDenoiser::into_inner);
        self.deep_filter = Some(DeepFilterDenoiser::new(df));
        self.transition_if_needed();
        prev
    }

    pub fn has_deep_filter(&self) -> bool {
        self.deep_filter.is_some()
    }

    pub fn algorithmic_delay_samples(&self) -> usize {
        match self.active_mode {
            ActiveMode::Off => 0,
            ActiveMode::Rnnoise => self.rnnoise.algorithmic_delay_samples(),
            ActiveMode::DeepFilter => self
                .deep_filter
                .as_ref()
                .map_or(0, Denoiser::algorithmic_delay_samples),
        }
    }

    pub fn reset(&mut self) {
        self.rnnoise.reset();
        if let Some(df) = self.deep_filter.as_mut() {
            df.reset();
        }
        self.prev_mode = self.active_mode;
        self.crossfade_pos = INTERNAL_FRAME_SAMPLES;
    }

    fn run_mode(
        mode: ActiveMode,
        rnnoise: &mut RnnoiseDenoiser,
        deep_filter: &mut Option<DeepFilterDenoiser>,
        input: &[f32; INTERNAL_FRAME_SAMPLES],
        output: &mut [f32; INTERNAL_FRAME_SAMPLES],
    ) {
        match mode {
            ActiveMode::Off => output.copy_from_slice(input),
            ActiveMode::Rnnoise => rnnoise.process_frame(input, output),
            ActiveMode::DeepFilter => {
                if let Some(df) = deep_filter.as_mut() {
                    df.process_frame(input, output);
                } else {
                    rnnoise.process_frame(input, output);
                }
            }
        }
    }

    pub fn process_frame(
        &mut self,
        input: &[f32; INTERNAL_FRAME_SAMPLES],
        output: &mut [f32; INTERNAL_FRAME_SAMPLES],
    ) {
        if self.crossfade_pos >= INTERNAL_FRAME_SAMPLES {
            Self::run_mode(
                self.active_mode,
                &mut self.rnnoise,
                &mut self.deep_filter,
                input,
                output,
            );
            return;
        }

        Self::run_mode(
            self.prev_mode,
            &mut self.rnnoise,
            &mut self.deep_filter,
            input,
            &mut self.fade_out_buf,
        );
        Self::run_mode(
            self.active_mode,
            &mut self.rnnoise,
            &mut self.deep_filter,
            input,
            &mut self.fade_in_buf,
        );

        let total = INTERNAL_FRAME_SAMPLES as f32;
        for (i, dst) in output.iter_mut().enumerate() {
            let alpha = (self.crossfade_pos as f32 / total).min(1.0);
            *dst = self.fade_out_buf[i] * (1.0 - alpha) + self.fade_in_buf[i] * alpha;
            self.crossfade_pos = (self.crossfade_pos + 1).min(INTERNAL_FRAME_SAMPLES);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossfade_transitions_smoothly_without_discontinuity() {
        let mut dual = DualDenoiser::new(false, DenoiserEngine::Rnnoise);
        let input = [0.25_f32; INTERNAL_FRAME_SAMPLES];
        let mut out1 = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        dual.process_frame(&input, &mut out1);
        assert!((out1[0] - 0.25).abs() < 1e-6);

        dual.set_enabled(true);
        let mut out2 = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        dual.process_frame(&input, &mut out2);
        assert!((out2[0] - 0.25).abs() < 1e-4);
        assert!(out2.iter().all(|s| s.is_finite()));
    }
}
