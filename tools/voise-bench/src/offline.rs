use deep_filter_rt::tract::DfTract;
use std::path::Path;
use voise_core::{
    AtomicTelemetry, DenoiserEngine, EqParams, INTERNAL_FRAME_SAMPLES, INTERNAL_SAMPLE_RATE,
    MixerGains, PresetId, VoiseConfig,
};
use voise_dsp::{DynamicsTuning, VoicePipeline, load_deep_filter_model};

use crate::wav;

const WARMUP_FRAMES: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DenoiserChoice {
    Rnnoise,
    Df3,
    Off,
}

impl DenoiserChoice {
    pub fn parse(text: &str) -> Result<Self, String> {
        match text {
            "rnnoise" => Ok(Self::Rnnoise),
            "df3" => Ok(Self::Df3),
            "off" => Ok(Self::Off),
            other => Err(format!("unknown denoiser '{other}', use rnnoise|df3|off")),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Rnnoise => "rnnoise",
            Self::Df3 => "df3",
            Self::Off => "off",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct OfflineConfig {
    pub denoiser: DenoiserChoice,
    pub preset: PresetId,
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
    pub voice_volume: f32,
    pub mic_input: f32,
    pub tuning: DynamicsTuning,
    pub df3_atten_lim_db: f32,
}

impl Default for OfflineConfig {
    fn default() -> Self {
        Self {
            denoiser: DenoiserChoice::Rnnoise,
            preset: PresetId::CleanMic,
            bass: 50.0,
            mid: 80.0,
            treble: 50.0,
            voice_volume: 100.0,
            mic_input: MixerGains::default().mic_input,
            tuning: DynamicsTuning::default(),
            df3_atten_lim_db: 30.0,
        }
    }
}

pub struct OfflineOutput {
    pub samples: Vec<f32>,
    pub delay_samples: usize,
}

pub fn load_df3_template() -> Result<Box<DfTract>, String> {
    load_deep_filter_model().map_err(|e| e.to_string())
}

fn build_config(cfg: &OfflineConfig) -> VoiseConfig {
    let eq = EqParams {
        voice_volume: cfg.voice_volume,
        bass: cfg.bass,
        mid: cfg.mid,
        treble: cfg.treble,
    };
    VoiseConfig {
        engine_power: true,
        noise_reduction_enabled: cfg.denoiser != DenoiserChoice::Off,
        denoiser_engine: match cfg.denoiser {
            DenoiserChoice::Df3 => DenoiserEngine::DeepFilterNet3,
            _ => DenoiserEngine::Rnnoise,
        },
        active_preset: cfg.preset,
        clean_mic_eq: eq,
        flat_eq: eq,
        mixer: MixerGains {
            mic_input: cfg.mic_input,
            ..MixerGains::default()
        },
        ..VoiseConfig::default()
    }
}

pub fn instantiate_df3(template: &DfTract, atten_lim_db: f32) -> Box<DfTract> {
    let mut df = Box::new(template.clone());
    df.set_atten_lim(atten_lim_db);
    df
}

pub fn process(
    input: &[f32],
    cfg: &OfflineConfig,
    df3: Option<Box<DfTract>>,
) -> Result<OfflineOutput, String> {
    let mut pipeline = VoicePipeline::new(&build_config(cfg));
    pipeline.set_dynamics_tuning(cfg.tuning);
    if cfg.denoiser == DenoiserChoice::Df3 {
        let df = df3.ok_or("df3 selected but no model instance given")?;
        pipeline.install_deep_filter(df);
        if !pipeline.has_deep_filter() {
            return Err("deep filter was not installed".to_string());
        }
    }

    let telemetry = AtomicTelemetry::new();
    let mut frame_in = [0.0_f32; INTERNAL_FRAME_SAMPLES];
    let mut out_v = [0.0_f32; INTERNAL_FRAME_SAMPLES];
    let mut out_m = [0.0_f32; INTERNAL_FRAME_SAMPLES];

    for _ in 0..WARMUP_FRAMES {
        pipeline.process_frame(&frame_in, None, &mut out_v, &mut out_m, &telemetry);
    }

    let mut samples = Vec::with_capacity(input.len() + INTERNAL_FRAME_SAMPLES);
    for chunk in input.chunks(INTERNAL_FRAME_SAMPLES) {
        frame_in.fill(0.0);
        frame_in[..chunk.len()].copy_from_slice(chunk);
        pipeline.process_frame(&frame_in, None, &mut out_v, &mut out_m, &telemetry);
        samples.extend_from_slice(&out_v);
    }
    samples.truncate(input.len());
    Ok(OfflineOutput {
        samples,
        delay_samples: pipeline.algorithmic_delay_samples(),
    })
}

pub fn run_files(
    input: &Path,
    output: &Path,
    cfg: &OfflineConfig,
) -> Result<(), String> {
    let (rate, samples) = wav::read_mono(input)?;
    if rate != INTERNAL_SAMPLE_RATE {
        return Err(format!("input is {rate} Hz, expected {INTERNAL_SAMPLE_RATE}"));
    }
    let template = if cfg.denoiser == DenoiserChoice::Df3 {
        println!("loading DeepFilterNet3 model (synchronously)...");
        Some(load_df3_template()?)
    } else {
        None
    };
    let df3 = template
        .as_deref()
        .map(|t| instantiate_df3(t, cfg.df3_atten_lim_db));
    let result = process(&samples, cfg, df3)?;
    println!(
        "denoiser {} algorithmic delay: {} samples ({:.1} ms)",
        cfg.denoiser.name(),
        result.delay_samples,
        result.delay_samples as f32 * 1000.0 / INTERNAL_SAMPLE_RATE as f32
    );
    wav::write_mono_f32(output, &result.samples, INTERNAL_SAMPLE_RATE)?;
    println!(
        "wrote {} ({} samples, preset {:?}, bass {} mid {} treble {}, mic input {})",
        output.display(),
        result.samples.len(),
        cfg.preset,
        cfg.bass,
        cfg.mid,
        cfg.treble,
        cfg.mic_input
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rnnoise_offline_run_keeps_length_and_is_finite() {
        let input: Vec<f32> = (0..4800)
            .map(|i| 0.1 * (i as f32 * 0.05).sin())
            .collect();
        let out = process(&input, &OfflineConfig::default(), None).expect("process");
        assert_eq!(out.samples.len(), input.len());
        assert!(out.samples.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn df3_without_template_is_an_error() {
        let cfg = OfflineConfig {
            denoiser: DenoiserChoice::Df3,
            ..OfflineConfig::default()
        };
        assert!(process(&[0.0; 480], &cfg, None).is_err());
    }

    #[test]
    fn denoiser_names_round_trip() {
        for c in [DenoiserChoice::Rnnoise, DenoiserChoice::Df3, DenoiserChoice::Off] {
            assert_eq!(DenoiserChoice::parse(c.name()), Ok(c));
        }
        assert!(DenoiserChoice::parse("x").is_err());
    }
}
