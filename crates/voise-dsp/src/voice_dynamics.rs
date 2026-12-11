use std::f32::consts::PI;
use crate::eq::Biquad;
use voise_core::{INTERNAL_FRAME_SAMPLES, INTERNAL_SAMPLE_RATE};

const SAMPLE_RATE: f32 = INTERNAL_SAMPLE_RATE as f32;

const HIGH_PASS_HZ: f32 = 100.0;
const DENORMAL_GUARD: f32 = 1e-24;

const AIR_SHELF_HZ: f32 = 9000.0;
const AIR_SHELF_SLOPE: f32 = 0.707;
const AIR_SHELF_GAIN_DB: f32 = 9.0;

const TARGET_RMS_DB: f32 = -13.0;
const MAX_GAIN_DB: f32 = 12.0;
const SPEECH_THRESHOLD_DB: f32 = -45.0;
const PAUSE_GAIN_CAP_DB: f32 = 4.0;
const LEVEL_WINDOW_MS: f32 = 50.0;
const GAIN_ATTACK_MS: f32 = 10.0;
const GAIN_RISE_MS: f32 = 350.0;
const PAUSE_DECAY_MS: f32 = 600.0;

const SPEECH_PROB_THRESHOLD: f32 = 0.2;
const SPEECH_HOLD_MS: f32 = 150.0;
const VAD_DECAY_MS: f32 = 2000.0;
const GAIN_HOLD_MS: f32 = 3000.0;
const GAIN_ONSET_GUARD_MS: f32 = 100.0;
const GAIN_MAX_RISE_DB_PER_FRAME: f32 = 1.0;
const FAST_RELEASE_MS: f32 = 5.0;
const TRANSIENT_POWER_RATIO: f32 = 16.0;
const TRANSIENT_BLOCK_MS: f32 = 10.0;

const TRANSIENT_CREST_MIN: f32 = 6.0;
const TRANSIENT_JUMP_DB: f32 = 12.0;
const TRANSIENT_SPEECH_PROB: f32 = 0.9;
const TRANSIENT_MAX_BOOST_DB: f32 = 0.0;
const TRANSIENT_HOLD_MS: f32 = 40.0;
const TRANSIENT_HIGH_PROB_MS: f32 = 30.0;
const TRANSIENT_RAMP_OUT_MS: f32 = 10.0;
const TRANSIENT_DECAY_RATIO: f32 = 0.1;
const TRANSIENT_RELEASE_PROB: f32 = 0.5;
const TRANSIENT_MIN_PEAK_POWER: f32 = 1e-7;
const CREST_BLOCK_MS: f32 = 2.5;
const CREST_BLOCKS: usize = 4;
const CREST_BLOCK_SAMPLES: usize = INTERNAL_FRAME_SAMPLES / CREST_BLOCKS;

const EXPANDER_FLOOR_DB: f32 = -18.0;
const EXPANDER_ATTACK_MS: f32 = 2.0;
const EXPANDER_HOLD_MS: f32 = 30.0;
const EXPANDER_RELEASE_MS: f32 = 40.0;
const EXPANDER_OPEN_PROB: f32 = 0.6;
const EXPANDER_START_PROB: f32 = 0.3;
const ENERGY_ONSET_DB: f32 = 0.0;
const ENERGY_ONSET_MIN_DB: f32 = 1.0;
const EXPANDER_ONSET_MAX_CREST: f32 = 8.0;
const ENERGY_ONSET_MIN_PROB: f32 = 0.3;
const BOOST_OPEN_SCALE_DB: f32 = -5.0;
const EXPANDER_NOISE_MIN: f32 = 1e-10;
const EXPANDER_NOISE_FALL: f32 = 0.5;
const EXPANDER_NOISE_RISE: f32 = 0.02;

const COMP_THRESHOLD_DB: f32 = -17.0;
const COMP_RATIO: f32 = 2.5;
const COMP_KNEE_DB: f32 = 6.0;
const COMP_ATTACK_MS: f32 = 24.6;
const COMP_RELEASE_MS: f32 = 120.0;
const COMP_POWER_FLOOR: f32 = 1e-12;

fn db_to_linear(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}

fn time_coeff(ms: f32) -> f32 {
    1.0 - (-1.0 / (ms * 0.001 * SAMPLE_RATE)).exp()
}

fn ms_to_samples(ms: f32) -> u32 {
    (ms * 0.001 * SAMPLE_RATE) as u32
}

fn mean_power(powers: &[f32; CREST_BLOCKS], from: usize) -> f32 {
    let tail = &powers[from..];
    tail.iter().sum::<f32>() / tail.len() as f32
}

fn valid_probability(p: Option<f32>) -> Option<f32> {
    p.filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DynamicsTuning {
    pub level_target_db: f32,
    pub max_gain_db: f32,
    pub speech_threshold_db: f32,
    pub gain_attack_ms: f32,
    pub gain_rise_ms: f32,
    pub pause_decay_ms: f32,
    pub vad_decay_ms: f32,
    pub gain_hold_ms: f32,
    pub gain_rise_prob: f32,
    pub comp_threshold_db: f32,
    pub comp_ratio: f32,
    pub comp_attack_ms: f32,
    pub comp_release_ms: f32,
    pub expander_floor_db: f32,
    pub expander_start_prob: f32,
    pub expander_open_prob: f32,
    pub expander_attack_ms: f32,
    pub expander_hold_ms: f32,
    pub expander_release_ms: f32,
    pub air_gain_db: f32,
    pub air_freq_hz: f32,
    pub energy_onset_db: f32,
    pub energy_onset_crest_max: f32,
    pub energy_onset_min_prob: f32,
    pub onset_guard_ms: f32,
    pub rise_cap_db_per_frame: f32,
    pub boost_open_scale_db: f32,
    pub transient_crest_min: f32,
    pub transient_jump_db: f32,
    pub transient_speech_prob: f32,
    pub transient_max_boost_db: f32,
    pub transient_hold_ms: f32,
}

impl Default for DynamicsTuning {
    fn default() -> Self {
        Self {
            level_target_db: TARGET_RMS_DB,
            max_gain_db: MAX_GAIN_DB,
            speech_threshold_db: SPEECH_THRESHOLD_DB,
            gain_attack_ms: GAIN_ATTACK_MS,
            gain_rise_ms: GAIN_RISE_MS,
            pause_decay_ms: PAUSE_DECAY_MS,
            vad_decay_ms: VAD_DECAY_MS,
            gain_hold_ms: GAIN_HOLD_MS,
            gain_rise_prob: SPEECH_PROB_THRESHOLD,
            comp_threshold_db: COMP_THRESHOLD_DB,
            comp_ratio: COMP_RATIO,
            comp_attack_ms: COMP_ATTACK_MS,
            comp_release_ms: COMP_RELEASE_MS,
            expander_floor_db: EXPANDER_FLOOR_DB,
            expander_start_prob: EXPANDER_START_PROB,
            expander_open_prob: EXPANDER_OPEN_PROB,
            expander_attack_ms: EXPANDER_ATTACK_MS,
            expander_hold_ms: EXPANDER_HOLD_MS,
            expander_release_ms: EXPANDER_RELEASE_MS,
            air_gain_db: AIR_SHELF_GAIN_DB,
            air_freq_hz: AIR_SHELF_HZ,
            energy_onset_db: ENERGY_ONSET_DB,
            energy_onset_crest_max: EXPANDER_ONSET_MAX_CREST,
            energy_onset_min_prob: ENERGY_ONSET_MIN_PROB,
            onset_guard_ms: GAIN_ONSET_GUARD_MS,
            rise_cap_db_per_frame: GAIN_MAX_RISE_DB_PER_FRAME,
            boost_open_scale_db: BOOST_OPEN_SCALE_DB,
            transient_crest_min: TRANSIENT_CREST_MIN,
            transient_jump_db: TRANSIENT_JUMP_DB,
            transient_speech_prob: TRANSIENT_SPEECH_PROB,
            transient_max_boost_db: TRANSIENT_MAX_BOOST_DB,
            transient_hold_ms: TRANSIENT_HOLD_MS,
        }
    }
}

fn finite_or(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

impl DynamicsTuning {
    pub fn sanitized(self) -> Self {
        let d = Self::default();
        let start_prob = finite_or(self.expander_start_prob, 0.0, 0.95, d.expander_start_prob);
        let open_prob = finite_or(self.expander_open_prob, 0.0, 1.0, d.expander_open_prob)
            .clamp(start_prob + 0.01, 1.0);
        Self {
            level_target_db: finite_or(self.level_target_db, -40.0, 0.0, d.level_target_db),
            max_gain_db: finite_or(self.max_gain_db, 0.0, 36.0, d.max_gain_db),
            speech_threshold_db: finite_or(
                self.speech_threshold_db,
                -80.0,
                -10.0,
                d.speech_threshold_db,
            ),
            gain_attack_ms: finite_or(self.gain_attack_ms, 0.5, 5000.0, d.gain_attack_ms),
            gain_rise_ms: finite_or(self.gain_rise_ms, 0.5, 5000.0, d.gain_rise_ms),
            pause_decay_ms: finite_or(self.pause_decay_ms, 0.5, 10_000.0, d.pause_decay_ms),
            vad_decay_ms: finite_or(self.vad_decay_ms, 0.5, 10_000.0, d.vad_decay_ms),
            gain_hold_ms: finite_or(self.gain_hold_ms, 0.0, 30_000.0, d.gain_hold_ms),
            gain_rise_prob: finite_or(self.gain_rise_prob, 0.0, 1.0, d.gain_rise_prob),
            comp_threshold_db: finite_or(self.comp_threshold_db, -60.0, 0.0, d.comp_threshold_db),
            comp_ratio: finite_or(self.comp_ratio, 1.0, 20.0, d.comp_ratio),
            comp_attack_ms: finite_or(self.comp_attack_ms, 0.1, 1000.0, d.comp_attack_ms),
            comp_release_ms: finite_or(self.comp_release_ms, 0.1, 5000.0, d.comp_release_ms),
            expander_floor_db: finite_or(self.expander_floor_db, -80.0, 0.0, d.expander_floor_db),
            expander_start_prob: start_prob,
            expander_open_prob: open_prob,
            expander_attack_ms: finite_or(self.expander_attack_ms, 0.1, 1000.0, d.expander_attack_ms),
            expander_hold_ms: finite_or(self.expander_hold_ms, 0.0, 2000.0, d.expander_hold_ms),
            expander_release_ms: finite_or(
                self.expander_release_ms,
                0.1,
                5000.0,
                d.expander_release_ms,
            ),
            air_gain_db: finite_or(self.air_gain_db, -12.0, 12.0, d.air_gain_db),
            air_freq_hz: finite_or(self.air_freq_hz, 1000.0, 20_000.0, d.air_freq_hz),
            energy_onset_db: finite_or(self.energy_onset_db, 0.0, 20.0, d.energy_onset_db),
            energy_onset_crest_max: finite_or(
                self.energy_onset_crest_max,
                1.0,
                100.0,
                d.energy_onset_crest_max,
            ),
            energy_onset_min_prob: finite_or(
                self.energy_onset_min_prob,
                0.0,
                1.0,
                d.energy_onset_min_prob,
            ),
            onset_guard_ms: finite_or(self.onset_guard_ms, 0.0, 1000.0, d.onset_guard_ms),
            rise_cap_db_per_frame: finite_or(
                self.rise_cap_db_per_frame,
                0.05,
                24.0,
                d.rise_cap_db_per_frame,
            ),
            boost_open_scale_db: finite_or(
                self.boost_open_scale_db,
                -40.0,
                0.0,
                d.boost_open_scale_db,
            ),
            transient_crest_min: finite_or(
                self.transient_crest_min,
                1.0,
                100.0,
                d.transient_crest_min,
            ),
            transient_jump_db: finite_or(self.transient_jump_db, 1.0, 60.0, d.transient_jump_db),
            transient_speech_prob: finite_or(
                self.transient_speech_prob,
                0.0,
                1.0,
                d.transient_speech_prob,
            ),
            transient_max_boost_db: finite_or(
                self.transient_max_boost_db,
                -24.0,
                24.0,
                d.transient_max_boost_db,
            ),
            transient_hold_ms: finite_or(self.transient_hold_ms, 0.0, 1000.0, d.transient_hold_ms),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DownwardExpander {
    gain: f32,
    floor: f32,
    target: f32,
    hold_remaining: u32,
    hold_total: u32,
    attack_coeff: f32,
    release_coeff: f32,
    open_prob: f32,
    start_prob: f32,
    noise_power: f32,
    open_scale_inv: f32,
    onset_ratio: f32,
    onset_crest: f32,
    onset_min_prob: f32,
}

impl Default for DownwardExpander {
    fn default() -> Self {
        Self::with_tuning(&DynamicsTuning::default())
    }
}

impl DownwardExpander {
    pub fn with_tuning(tuning: &DynamicsTuning) -> Self {
        let floor = db_to_linear(tuning.expander_floor_db);
        let full = db_to_linear(tuning.boost_open_scale_db);
        let open_scale_inv = if tuning.boost_open_scale_db > -0.05 || full <= floor + 1e-4 {
            0.0
        } else {
            1.0 / (full - floor)
        };
        let onset_ratio = if tuning.energy_onset_db >= ENERGY_ONSET_MIN_DB {
            10.0_f32.powf(tuning.energy_onset_db / 10.0)
        } else {
            0.0
        };
        Self {
            gain: floor,
            floor,
            target: 1.0,
            hold_remaining: 0,
            hold_total: ms_to_samples(tuning.expander_hold_ms),
            attack_coeff: time_coeff(tuning.expander_attack_ms),
            release_coeff: time_coeff(tuning.expander_release_ms),
            open_prob: tuning.expander_open_prob,
            start_prob: tuning.expander_start_prob,
            noise_power: EXPANDER_NOISE_MIN,
            open_scale_inv,
            onset_ratio,
            onset_crest: tuning.energy_onset_crest_max,
            onset_min_prob: tuning.energy_onset_min_prob,
        }
    }

    pub fn reset(&mut self) {
        self.gain = self.floor;
        self.target = 1.0;
        self.hold_remaining = 0;
        self.noise_power = EXPANDER_NOISE_MIN;
    }

    pub fn current_gain(&self) -> f32 {
        self.gain
    }

    pub fn level_scale(&self) -> f32 {
        if self.open_scale_inv == 0.0 {
            1.0
        } else {
            ((self.gain - self.floor) * self.open_scale_inv).clamp(0.0, 1.0)
        }
    }

    pub fn set_speech_probability(&mut self, probability: Option<f32>) {
        self.apply_probability(probability, false);
    }

    pub fn set_frame_probability(
        &mut self,
        probability: Option<f32>,
        frame: &[f32; INTERNAL_FRAME_SAMPLES],
    ) {
        let mut sum = 0.0_f32;
        let mut peak = 0.0_f32;
        for &s in frame.iter() {
            let s = if s.is_finite() { s } else { 0.0 };
            let power = s * s;
            sum += power;
            if power > peak {
                peak = power;
            }
        }
        let power = sum / INTERNAL_FRAME_SAMPLES as f32;
        let valid = valid_probability(probability);
        let confident = matches!(valid, Some(p) if p >= self.onset_min_prob);
        let onset = self.onset_ratio > 0.0
            && confident
            && peak <= self.onset_crest * power
            && power > self.noise_power * self.onset_ratio;
        self.apply_probability(probability, onset);
        let tracking_noise = !onset
            && self.hold_remaining == 0
            && matches!(valid, Some(p) if p < self.open_prob);
        if tracking_noise {
            let rate = if power < self.noise_power {
                EXPANDER_NOISE_FALL
            } else {
                EXPANDER_NOISE_RISE
            };
            self.noise_power =
                (self.noise_power + rate * (power - self.noise_power)).max(EXPANDER_NOISE_MIN);
        }
    }

    fn apply_probability(&mut self, probability: Option<f32>, onset: bool) {
        let Some(p) = valid_probability(probability) else {
            self.target = 1.0;
            self.hold_remaining = 0;
            return;
        };
        if p >= self.open_prob || onset {
            self.hold_remaining = self.hold_total;
            self.target = 1.0;
        } else if self.hold_remaining > 0 {
            self.hold_remaining = self
                .hold_remaining
                .saturating_sub(INTERNAL_FRAME_SAMPLES as u32);
            self.target = 1.0;
        } else {
            let t = ((p - self.start_prob) / (self.open_prob - self.start_prob)).clamp(0.0, 1.0);
            let open = t * t * (3.0 - 2.0 * t);
            self.target = self.floor + (1.0 - self.floor) * open;
        }
    }

    #[inline]
    pub fn process_sample(&mut self, x: f32) -> f32 {
        let x = if x.is_finite() { x } else { 0.0 };
        let coeff = if self.target > self.gain {
            self.attack_coeff
        } else {
            self.release_coeff
        };
        self.gain += coeff * (self.target - self.gain);
        if !self.gain.is_finite() {
            self.gain = self.floor;
        }
        x * self.gain
    }
}

#[derive(Debug, Clone, Copy)]
pub struct HighPass {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Default for HighPass {
    fn default() -> Self {
        Self::new(HIGH_PASS_HZ)
    }
}

impl HighPass {
    pub fn new(freq_hz: f32) -> Self {
        let w0 = 2.0 * PI * freq_hz / SAMPLE_RATE;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * std::f32::consts::FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        let inv_a0 = 1.0 / a0;
        Self {
            b0: (1.0 + cos_w0) * 0.5 * inv_a0,
            b1: -(1.0 + cos_w0) * inv_a0,
            b2: (1.0 + cos_w0) * 0.5 * inv_a0,
            a1: -2.0 * cos_w0 * inv_a0,
            a2: (1.0 - alpha) * inv_a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    #[inline]
    pub fn process_sample(&mut self, x: f32) -> f32 {
        let x = if x.is_finite() { x } else { 0.0 };
        let y = self.b0 * x + self.z1;
        let mut z1 = self.b1 * x - self.a1 * y + self.z2;
        let mut z2 = self.b2 * x - self.a2 * y;
        if !z1.is_finite() || z1.abs() < DENORMAL_GUARD {
            z1 = 0.0;
        }
        if !z2.is_finite() || z2.abs() < DENORMAL_GUARD {
            z2 = 0.0;
        }
        self.z1 = z1;
        self.z2 = z2;
        if y.is_finite() { y } else { 0.0 }
    }

    pub fn process_frame(
        &mut self,
        input: &[f32; INTERNAL_FRAME_SAMPLES],
        output: &mut [f32; INTERNAL_FRAME_SAMPLES],
    ) {
        for (dst, &src) in output.iter_mut().zip(input.iter()) {
            *dst = self.process_sample(src);
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct LevelGain {
    mean_square: f32,
    gain: f32,
    target_ms: f32,
    speech_ms: f32,
    max_gain: f32,
    pause_cap: f32,
    level_coeff: f32,
    attack_coeff: f32,
    rise_coeff: f32,
    pause_coeff: f32,
    vad_active: bool,
    frame_low: bool,
    speech_hold: u32,
    speech_hold_total: u32,
    vad_decay_coeff: f32,
    fast_env: f32,
    fast_release: f32,
    transient_block: u32,
    transient_block_total: u32,
    rise_prob: f32,
    gain_hold_total: u32,
    idle_samples: u32,
    onset_guard: u32,
    onset_guard_total: u32,
    rise_step: f32,
    open_scale: f32,
    transient_crest: f32,
    transient_jump_ratio: f32,
    transient_speech_prob: f32,
    transient_max_boost: f32,
    transient_hold_total: u32,
    transient_high_total: u32,
    ref_coeff: f32,
    ref_power: f32,
    high_prob_run: u32,
    trans_delay: u32,
    trans_hold: u32,
    limit_amt: f32,
    limit_out_coeff: f32,
    transient_ref: f32,
    transient_pending: bool,
}

impl Default for LevelGain {
    fn default() -> Self {
        Self::with_tuning(&DynamicsTuning::default())
    }
}

impl LevelGain {
    pub fn with_tuning(tuning: &DynamicsTuning) -> Self {
        let target = db_to_linear(tuning.level_target_db);
        let speech = db_to_linear(tuning.speech_threshold_db);
        Self {
            mean_square: 0.0,
            gain: 1.0,
            target_ms: target * target,
            speech_ms: speech * speech,
            max_gain: db_to_linear(tuning.max_gain_db),
            pause_cap: db_to_linear(PAUSE_GAIN_CAP_DB),
            level_coeff: time_coeff(LEVEL_WINDOW_MS),
            attack_coeff: time_coeff(tuning.gain_attack_ms),
            rise_coeff: time_coeff(tuning.gain_rise_ms),
            pause_coeff: time_coeff(tuning.pause_decay_ms),
            vad_active: false,
            frame_low: false,
            speech_hold: 0,
            speech_hold_total: ms_to_samples(SPEECH_HOLD_MS),
            vad_decay_coeff: time_coeff(tuning.vad_decay_ms),
            fast_env: 0.0,
            fast_release: (-1.0 / (FAST_RELEASE_MS * 0.001 * SAMPLE_RATE)).exp(),
            transient_block: 0,
            transient_block_total: ms_to_samples(TRANSIENT_BLOCK_MS),
            rise_prob: tuning.gain_rise_prob,
            gain_hold_total: ms_to_samples(tuning.gain_hold_ms),
            idle_samples: 0,
            onset_guard: 0,
            onset_guard_total: ms_to_samples(tuning.onset_guard_ms),
            rise_step: db_to_linear(tuning.rise_cap_db_per_frame / INTERNAL_FRAME_SAMPLES as f32)
                - 1.0,
            open_scale: 1.0,
            transient_crest: tuning.transient_crest_min,
            transient_jump_ratio: 10.0_f32.powf(tuning.transient_jump_db / 10.0),
            transient_speech_prob: tuning.transient_speech_prob,
            transient_max_boost: db_to_linear(tuning.transient_max_boost_db),
            transient_hold_total: ms_to_samples(tuning.transient_hold_ms),
            transient_high_total: ms_to_samples(TRANSIENT_HIGH_PROB_MS),
            ref_coeff: 1.0 - (-CREST_BLOCK_MS / LEVEL_WINDOW_MS).exp(),
            ref_power: 0.0,
            high_prob_run: 0,
            trans_delay: 0,
            trans_hold: 0,
            limit_amt: 0.0,
            limit_out_coeff: time_coeff(TRANSIENT_RAMP_OUT_MS),
            transient_ref: 0.0,
            transient_pending: false,
        }
    }

    pub fn reset(&mut self) {
        self.mean_square = 0.0;
        self.gain = 1.0;
        self.speech_hold = 0;
        self.fast_env = 0.0;
        self.transient_block = 0;
        self.idle_samples = 0;
        self.onset_guard = 0;
        self.open_scale = 1.0;
        self.ref_power = 0.0;
        self.high_prob_run = 0;
        self.trans_delay = 0;
        self.trans_hold = 0;
        self.limit_amt = 0.0;
        self.transient_ref = 0.0;
        self.transient_pending = false;
    }

    pub fn set_open_scale(&mut self, scale: f32) {
        self.open_scale = scale;
    }

    pub fn set_speech_probability(&mut self, probability: Option<f32>) {
        match valid_probability(probability) {
            Some(p) => {
                self.vad_active = true;
                self.frame_low = p <= self.rise_prob;
                if p > self.rise_prob {
                    if self.speech_hold == 0 {
                        self.onset_guard = self.onset_guard_total;
                    }
                    self.speech_hold = self.speech_hold_total;
                } else {
                    self.speech_hold = self
                        .speech_hold
                        .saturating_sub(INTERNAL_FRAME_SAMPLES as u32);
                }
            }
            None => {
                self.vad_active = false;
                self.frame_low = false;
                self.speech_hold = 0;
            }
        }
    }

    pub fn current_gain(&self) -> f32 {
        self.gain
    }

    #[inline]
    pub fn process_sample(&mut self, x: f32) -> f32 {
        let x = if x.is_finite() { x } else { 0.0 };
        self.mean_square += self.level_coeff * (x * x - self.mean_square);
        if !self.mean_square.is_finite() {
            self.mean_square = 0.0;
        }

        if self.vad_active {
            let ax = x.abs();
            self.fast_env = if ax > self.fast_env {
                ax
            } else {
                self.fast_env * self.fast_release
            };
            let fast_power = self.fast_env * self.fast_env;
            if self.frame_low
                && fast_power > self.speech_ms
                && fast_power > TRANSIENT_POWER_RATIO * self.mean_square
            {
                self.transient_block = self.transient_block_total;
            } else if self.transient_block > 0 {
                self.transient_block -= 1;
            }

            if self.speech_hold > 0 {
                self.idle_samples = 0;
            } else {
                self.idle_samples = self.idle_samples.saturating_add(1);
            }
            self.onset_guard = self.onset_guard.saturating_sub(1);

            let rising_allowed = self.speech_hold > 0
                && self.transient_block == 0
                && self.mean_square >= self.speech_ms;
            if rising_allowed {
                let desired = (self.target_ms / self.mean_square)
                    .sqrt()
                    .clamp(1.0, self.max_gain);
                if desired < self.gain {
                    self.gain += self.attack_coeff * (desired - self.gain);
                } else if self.onset_guard == 0 {
                    let step = (self.attack_coeff * (desired - self.gain))
                        .min(self.gain * self.rise_step);
                    self.gain += step;
                }
            } else if self.idle_samples > self.gain_hold_total && self.gain > 1.0 {
                self.gain += self.vad_decay_coeff * (1.0 - self.gain);
            }
        } else if self.mean_square >= self.speech_ms {
            let desired = (self.target_ms / self.mean_square)
                .sqrt()
                .clamp(1.0, self.max_gain);
            let coeff = if desired < self.gain {
                self.attack_coeff
            } else {
                self.rise_coeff
            };
            self.gain += coeff * (desired - self.gain);
        } else if self.gain > self.pause_cap {
            self.gain += self.pause_coeff * (self.pause_cap - self.gain);
        }

        let limiting = if self.trans_delay > 0 {
            self.trans_delay -= 1;
            false
        } else if self.trans_hold > 0 {
            self.trans_hold -= 1;
            true
        } else {
            false
        };
        if limiting {
            self.limit_amt = 1.0;
        } else {
            self.limit_amt -= self.limit_out_coeff * self.limit_amt;
            if self.limit_amt < 1e-4 {
                self.limit_amt = 0.0;
            }
        }

        let boost = 1.0 + (self.gain - 1.0) * self.open_scale;
        let boost = if self.limit_amt > 0.0 && boost > self.transient_max_boost {
            boost + self.limit_amt * (self.transient_max_boost - boost)
        } else {
            boost
        };
        x * boost
    }

    pub fn analyze_frame(
        &mut self,
        frame: &[f32; INTERNAL_FRAME_SAMPLES],
        probability: Option<f32>,
    ) {
        let Some(prob) = valid_probability(probability) else {
            self.high_prob_run = 0;
            self.transient_pending = false;
            return;
        };
        let high = prob >= self.transient_speech_prob;
        self.high_prob_run = if high {
            self.high_prob_run.saturating_add(INTERNAL_FRAME_SAMPLES as u32)
        } else {
            0
        };
        let prob_low = !high;
        let prob_short = high && self.high_prob_run < self.transient_high_total;

        let mut powers = [0.0_f32; CREST_BLOCKS];
        let mut candidates = [false; CREST_BLOCKS];
        for (block, slot) in powers.iter_mut().enumerate() {
            let start = block * CREST_BLOCK_SAMPLES;
            let mut sum = 0.0_f32;
            let mut peak_power = 0.0_f32;
            for &s in &frame[start..start + CREST_BLOCK_SAMPLES] {
                let s = if s.is_finite() { s } else { 0.0 };
                let power = s * s;
                sum += power;
                if power > peak_power {
                    peak_power = power;
                }
            }
            let power = sum / CREST_BLOCK_SAMPLES as f32;
            let crest = if power > 0.0 { peak_power / power } else { 0.0 };
            let audible = peak_power > TRANSIENT_MIN_PEAK_POWER;
            let peaky = audible && crest > self.transient_crest;
            let jumped = audible
                && power > self.ref_power * self.transient_jump_ratio
                && crest > 0.5 * self.transient_crest;
            *slot = power;
            candidates[block] = (prob_low && (peaky || jumped)) || (prob_short && peaky);
            self.ref_power += self.ref_coeff * (power - self.ref_power);
            if !self.ref_power.is_finite() {
                self.ref_power = 0.0;
            }
        }

        let mut accepted: Option<(usize, f32, bool)> = None;
        for (block, &is_candidate) in candidates.iter().enumerate() {
            if !is_candidate {
                continue;
            }
            let reference = powers[block..].iter().fold(0.0_f32, |m, &p| m.max(p));
            let decayed = if block + 1 < CREST_BLOCKS {
                let tail = mean_power(&powers, (block + 1).max(CREST_BLOCKS - 2));
                Some(tail < TRANSIENT_DECAY_RATIO * reference)
            } else {
                None
            };
            let sustained_speech = prob >= TRANSIENT_RELEASE_PROB && decayed == Some(false);
            if !sustained_speech {
                accepted = Some((block, reference, decayed != Some(true)));
                break;
            }
        }

        match accepted {
            Some((block, reference, pending)) => {
                self.transient_ref = reference;
                self.transient_pending = pending;
                let frame_len = INTERNAL_FRAME_SAMPLES as u32;
                if self.trans_hold > 0 {
                    self.trans_hold = self.trans_hold.max(frame_len + self.transient_hold_total);
                } else {
                    let delay = (block * CREST_BLOCK_SAMPLES) as u32;
                    self.trans_delay = delay;
                    self.trans_hold = frame_len - delay + self.transient_hold_total;
                }
            }
            None if self.transient_pending => {
                let tail = mean_power(&powers, CREST_BLOCKS - 2);
                if self.trans_hold == 0 || tail < TRANSIENT_DECAY_RATIO * self.transient_ref {
                    self.transient_pending = false;
                } else if prob >= TRANSIENT_RELEASE_PROB {
                    self.transient_pending = false;
                    self.trans_hold = 0;
                    self.trans_delay = 0;
                }
            }
            None => {}
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SoftKneeCompressor {
    mean_square: f32,
    attack_coeff: f32,
    release_coeff: f32,
    slope: f32,
    threshold_db: f32,
}

impl Default for SoftKneeCompressor {
    fn default() -> Self {
        Self::with_tuning(&DynamicsTuning::default())
    }
}

impl SoftKneeCompressor {
    pub fn with_tuning(tuning: &DynamicsTuning) -> Self {
        Self {
            mean_square: 0.0,
            attack_coeff: time_coeff(tuning.comp_attack_ms),
            release_coeff: time_coeff(tuning.comp_release_ms),
            slope: 1.0 / tuning.comp_ratio - 1.0,
            threshold_db: tuning.comp_threshold_db,
        }
    }

    pub fn reset(&mut self) {
        self.mean_square = 0.0;
    }

    #[inline]
    pub fn process_sample(&mut self, x: f32) -> f32 {
        let x = if x.is_finite() { x } else { 0.0 };
        let power = x * x;
        let coeff = if power > self.mean_square {
            self.attack_coeff
        } else {
            self.release_coeff
        };
        self.mean_square += coeff * (power - self.mean_square);
        if !self.mean_square.is_finite() {
            self.mean_square = 0.0;
        }

        let level_db = 10.0 * self.mean_square.max(COMP_POWER_FLOOR).log10();
        let over = level_db - self.threshold_db;
        let reduction_db = if 2.0 * over < -COMP_KNEE_DB {
            0.0
        } else if 2.0 * over.abs() <= COMP_KNEE_DB {
            let t = over + COMP_KNEE_DB * 0.5;
            self.slope * t * t / (2.0 * COMP_KNEE_DB)
        } else {
            self.slope * over
        };
        x * db_to_linear(reduction_db)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct VoiceDynamics {
    air: Biquad,
    expander: DownwardExpander,
    level_gain: LevelGain,
    compressor: SoftKneeCompressor,
}

impl Default for VoiceDynamics {
    fn default() -> Self {
        Self::with_tuning(DynamicsTuning::default())
    }
}

impl VoiceDynamics {
    pub fn with_tuning(tuning: DynamicsTuning) -> Self {
        let tuning = tuning.sanitized();
        let mut air = Biquad::default();
        air.set_high_shelf(tuning.air_freq_hz, AIR_SHELF_SLOPE, tuning.air_gain_db);
        Self {
            air,
            expander: DownwardExpander::with_tuning(&tuning),
            level_gain: LevelGain::with_tuning(&tuning),
            compressor: SoftKneeCompressor::with_tuning(&tuning),
        }
    }

    pub fn set_tuning(&mut self, tuning: DynamicsTuning) {
        *self = Self::with_tuning(tuning);
    }

    pub fn reset(&mut self) {
        self.air.reset();
        self.expander.reset();
        self.level_gain.reset();
        self.compressor.reset();
    }

    #[inline]
    pub fn process_sample(&mut self, x: f32) -> f32 {
        let x = if x.is_finite() { x } else { 0.0 };
        let shaped = self.air.process_sample(x);
        let expanded = self.expander.process_sample(shaped);
        self.level_gain.set_open_scale(self.expander.level_scale());
        let leveled = self.level_gain.process_sample(expanded);
        self.compressor.process_sample(leveled)
    }

    pub fn process_frame(&mut self, samples: &mut [f32; INTERNAL_FRAME_SAMPLES]) {
        self.process_frame_with_probability(samples, None);
    }

    pub fn process_frame_with_probability(
        &mut self,
        samples: &mut [f32; INTERNAL_FRAME_SAMPLES],
        speech_probability: Option<f32>,
    ) {
        self.expander
            .set_frame_probability(speech_probability, samples);
        self.level_gain.analyze_frame(samples, speech_probability);
        self.level_gain.set_speech_probability(speech_probability);
        for sample in samples.iter_mut() {
            *sample = self.process_sample(*sample);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limiter::SoftLimiter;

    const SECOND: usize = INTERNAL_SAMPLE_RATE as usize;

    fn sine(rms_db: f32, hz: f32, n: usize) -> Vec<f32> {
        let amp = db_to_linear(rms_db) * std::f32::consts::SQRT_2;
        (0..n)
            .map(|i| amp * (2.0 * PI * hz * i as f32 / SAMPLE_RATE).sin())
            .collect()
    }

    fn noise(rms_db: f32, n: usize) -> Vec<f32> {
        let amp = db_to_linear(rms_db) * 3.0_f32.sqrt();
        let mut rng: u32 = 0x1357_9bdf;
        (0..n)
            .map(|_| {
                rng ^= rng << 13;
                rng ^= rng >> 17;
                rng ^= rng << 5;
                ((rng as f32 / u32::MAX as f32) * 2.0 - 1.0) * amp
            })
            .collect()
    }

    fn rms_db(samples: &[f32]) -> f32 {
        let ms = samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32;
        10.0 * ms.max(1e-20).log10()
    }

    fn tail(samples: &[f32]) -> &[f32] {
        &samples[samples.len() - SECOND / 2..]
    }

    #[test]
    fn quiet_speech_level_sine_gets_maximum_gain() {
        let input = sine(-30.0, 300.0, 4 * SECOND);
        let mut gain = LevelGain::default();
        let output: Vec<f32> = input.iter().map(|&x| gain.process_sample(x)).collect();
        let lift = rms_db(tail(&output)) - rms_db(tail(&input));
        assert!((lift - MAX_GAIN_DB).abs() < 1.0, "lift {lift}");
    }

    #[test]
    fn target_level_sine_is_left_near_unity() {
        let input = sine(TARGET_RMS_DB, 300.0, 3 * SECOND);
        let mut gain = LevelGain::default();
        let output: Vec<f32> = input.iter().map(|&x| gain.process_sample(x)).collect();
        let lift = rms_db(tail(&output)) - rms_db(tail(&input));
        assert!(lift.abs() < 1.0, "lift {lift}");
    }

    #[test]
    fn loud_sine_is_never_amplified() {
        let input = sine(-9.0, 300.0, 2 * SECOND);
        let mut gain = LevelGain::default();
        for &x in &input {
            gain.process_sample(x);
        }
        assert!((gain.current_gain() - 1.0).abs() < 1e-3);
    }

    #[test]
    fn pause_level_noise_gains_at_most_four_db() {
        let input = noise(-55.0, 5 * SECOND);
        let mut gain = LevelGain::default();
        let output: Vec<f32> = input.iter().map(|&x| gain.process_sample(x)).collect();
        let lift = rms_db(&output) - rms_db(&input);
        assert!(lift <= PAUSE_GAIN_CAP_DB + 0.5, "lift {lift}");
    }

    #[test]
    fn gain_decays_to_pause_cap_after_speech_ends() {
        let mut gain = LevelGain::default();
        for x in sine(-30.0, 300.0, 3 * SECOND) {
            gain.process_sample(x);
        }
        assert!(gain.current_gain() > db_to_linear(11.0));
        for x in noise(-55.0, 8 * SECOND) {
            gain.process_sample(x);
        }
        let final_db = 20.0 * gain.current_gain().log10();
        assert!(final_db <= PAUSE_GAIN_CAP_DB + 0.5, "gain {final_db}");
        assert!(final_db >= 0.0);
    }

    #[test]
    fn loud_sine_is_compressed_and_stays_under_limiter_ceiling() {
        let input = sine(-3.0, 300.0, 2 * SECOND);
        let mut dynamics = VoiceDynamics::default();
        let limiter = SoftLimiter::default();
        let output: Vec<f32> = input
            .iter()
            .map(|&x| limiter.process_sample(dynamics.process_sample(x)))
            .collect();
        let peak_in = tail(&input).iter().fold(0.0_f32, |m, s| m.max(s.abs()));
        let peak_out = tail(&output).iter().fold(0.0_f32, |m, s| m.max(s.abs()));
        assert!(peak_out < peak_in * 0.6, "in {peak_in} out {peak_out}");
        let ceiling = db_to_linear(-0.5);
        assert!(output.iter().all(|s| s.abs() <= ceiling + 1e-6));
    }

    #[test]
    fn compressor_leaves_quiet_signal_untouched() {
        let input = sine(-40.0, 300.0, SECOND);
        let mut comp = SoftKneeCompressor::default();
        let output: Vec<f32> = input.iter().map(|&x| comp.process_sample(x)).collect();
        let diff = rms_db(tail(&output)) - rms_db(tail(&input));
        assert!(diff.abs() < 0.1, "diff {diff}");
    }

    #[test]
    fn high_pass_attenuates_low_rumble_and_passes_voice_band() {
        let mut hp = HighPass::default();
        let low = sine(-20.0, 30.0, 2 * SECOND);
        let low_out: Vec<f32> = low.iter().map(|&x| hp.process_sample(x)).collect();
        let attenuation = rms_db(tail(&low)) - rms_db(tail(&low_out));
        assert!(attenuation > 12.0, "attenuation {attenuation}");

        hp.reset();
        let voice = sine(-20.0, 1000.0, SECOND);
        let voice_out: Vec<f32> = voice.iter().map(|&x| hp.process_sample(x)).collect();
        let diff = rms_db(tail(&voice_out)) - rms_db(tail(&voice));
        assert!(diff.abs() < 0.2, "diff {diff}");
    }

    fn air_gain_db(hz: f32) -> f32 {
        let mut air = Biquad::default();
        air.set_high_shelf(AIR_SHELF_HZ, AIR_SHELF_SLOPE, AIR_SHELF_GAIN_DB);
        let input = sine(-30.0, hz, SECOND);
        let output: Vec<f32> = input.iter().map(|&x| air.process_sample(x)).collect();
        rms_db(tail(&output)) - rms_db(tail(&input))
    }

    #[test]
    fn air_shelf_lifts_highs_and_leaves_midrange_alone() {
        let high = air_gain_db(20_000.0);
        assert!((high - AIR_SHELF_GAIN_DB).abs() < 0.5, "high {high}");
        let mid = air_gain_db(1000.0);
        assert!(mid.abs() < 0.2, "mid {mid}");
    }

    #[test]
    fn loud_peak_with_boosted_mid_stays_under_limiter_ceiling() {
        use crate::eq::VocalEq;
        use voise_core::{EqParams, PresetId};

        let mut eq = VocalEq::with_preset(EqParams::clean_mic(), PresetId::CleanMic);
        let mut dynamics = VoiceDynamics::default();
        let limiter = SoftLimiter::default();
        let ceiling = db_to_linear(-0.5);
        let peak_db = -6.0_f32;
        for hz in [300.0_f32, 1800.0, 3000.0] {
            eq.reset();
            dynamics.reset();
            let amp = db_to_linear(peak_db);
            let mut worst = 0.0_f32;
            let mut frame = [0.0_f32; INTERNAL_FRAME_SAMPLES];
            for f in 0..(2 * SECOND / INTERNAL_FRAME_SAMPLES) {
                for (i, s) in frame.iter_mut().enumerate() {
                    let n = (f * INTERNAL_FRAME_SAMPLES + i) as f32;
                    *s = amp * (2.0 * PI * hz * n / SAMPLE_RATE).sin();
                }
                eq.process_frame(&mut frame);
                dynamics.process_frame(&mut frame);
                for s in frame.iter() {
                    worst = worst.max(limiter.process_sample(*s).abs());
                }
            }
            assert!(worst <= ceiling + 1e-6, "hz {hz} worst {worst}");
        }
    }

    fn run_dynamics(input: &[f32], probability: Option<f32>) -> Vec<f32> {
        let mut dynamics = VoiceDynamics::default();
        let mut output = Vec::with_capacity(input.len());
        let mut frame = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        for chunk in input.chunks(INTERNAL_FRAME_SAMPLES) {
            frame.fill(0.0);
            frame[..chunk.len()].copy_from_slice(chunk);
            dynamics.process_frame_with_probability(&mut frame, probability);
            output.extend_from_slice(&frame[..chunk.len()]);
        }
        output
    }

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0_f32, |m, s| m.max(s.abs()))
    }

    #[test]
    fn loud_click_in_silence_is_attenuated_and_never_amplified() {
        let amp = db_to_linear(-20.0);
        let burst = 5 * SECOND / 1000;
        let mut input = vec![0.0_f32; 2 * SECOND];
        for i in 0..burst {
            input[SECOND + i] = amp * (2.0 * PI * 1000.0 * i as f32 / SAMPLE_RATE).sin();
        }
        let output = run_dynamics(&input, Some(0.0));
        let in_peak = peak(&input);
        let out_peak = peak(&output);
        assert!(out_peak <= in_peak, "in {in_peak} out {out_peak}");
        let attenuation = 20.0 * (in_peak / out_peak.max(1e-9)).log10();
        assert!(attenuation >= 12.0, "attenuation {attenuation}");
    }

    #[test]
    fn click_during_speech_hold_does_not_raise_level_gain() {
        let mut gain = LevelGain::default();
        let speech = sine(-40.0, 300.0, 2 * SECOND);
        for chunk in speech.chunks(INTERNAL_FRAME_SAMPLES) {
            gain.set_speech_probability(Some(1.0));
            for &x in chunk {
                gain.process_sample(x);
            }
        }
        let before = gain.current_gain();
        assert!(before > db_to_linear(10.0));
        let amp = db_to_linear(-20.0);
        gain.set_speech_probability(Some(0.0));
        for i in 0..(5 * SECOND / 1000) {
            let y = gain.process_sample(amp * (2.0 * PI * 1000.0 * i as f32 / SAMPLE_RATE).sin());
            assert!(y.abs() <= amp * before * 1.001);
        }
        assert!(gain.current_gain() <= before + 1e-6);
    }

    #[test]
    fn low_probability_never_lifts_gain_and_decays_it_to_unity() {
        let mut gain = LevelGain::default();
        let quiet = sine(-30.0, 300.0, 3 * SECOND);
        for chunk in quiet.chunks(INTERNAL_FRAME_SAMPLES) {
            gain.set_speech_probability(Some(0.0));
            for &x in chunk {
                gain.process_sample(x);
            }
            assert!(gain.current_gain() <= 1.0 + 1e-6);
        }
        let mut gain = LevelGain::default();
        for chunk in sine(-30.0, 300.0, 3 * SECOND).chunks(INTERNAL_FRAME_SAMPLES) {
            gain.set_speech_probability(Some(1.0));
            for &x in chunk {
                gain.process_sample(x);
            }
        }
        assert!(gain.current_gain() > db_to_linear(11.0));
        for chunk in noise(-55.0, 12 * SECOND).chunks(INTERNAL_FRAME_SAMPLES) {
            gain.set_speech_probability(Some(0.0));
            for &x in chunk {
                gain.process_sample(x);
            }
        }
        assert!(gain.current_gain() < db_to_linear(0.5));
    }

    #[test]
    fn sustained_speech_level_matches_legacy_behaviour_within_one_db() {
        let input = sine(-22.0, 300.0, 4 * SECOND);
        let with_probability = run_dynamics(&input, Some(1.0));
        let legacy = run_dynamics(&input, None);
        let diff = rms_db(tail(&with_probability)) - rms_db(tail(&legacy));
        assert!(diff.abs() < 1.0, "diff {diff}");

        let quiet = sine(-32.0, 300.0, 4 * SECOND);
        let with_probability = run_dynamics(&quiet, Some(0.9));
        let legacy = run_dynamics(&quiet, None);
        let diff = rms_db(tail(&with_probability)) - rms_db(tail(&legacy));
        assert!(diff.abs() < 1.0, "diff {diff}");
    }

    #[test]
    fn expander_opens_within_three_ms_of_a_speech_onset() {
        let mut expander = DownwardExpander::default();
        for _ in 0..(SECOND / INTERNAL_FRAME_SAMPLES) {
            expander.set_speech_probability(Some(0.0));
            for _ in 0..INTERNAL_FRAME_SAMPLES {
                expander.process_sample(1.0);
            }
        }
        assert!((expander.current_gain() - db_to_linear(EXPANDER_FLOOR_DB)).abs() < 1e-3);
        expander.set_speech_probability(Some(1.0));
        let onset = 3 * SECOND / 1000;
        let mut last = 0.0;
        for _ in 0..onset {
            last = expander.process_sample(1.0);
        }
        assert!(last >= 0.7, "gain after 3 ms {last}");
    }

    #[test]
    fn expander_holds_open_after_speech_then_closes_without_chatter() {
        let mut expander = DownwardExpander::default();
        expander.set_speech_probability(Some(1.0));
        for _ in 0..INTERNAL_FRAME_SAMPLES {
            expander.process_sample(1.0);
        }
        let hold_frames = (EXPANDER_HOLD_MS / 10.0) as usize - 1;
        for _ in 0..hold_frames {
            expander.set_speech_probability(Some(0.0));
            for _ in 0..INTERNAL_FRAME_SAMPLES {
                expander.process_sample(1.0);
            }
            assert!(expander.current_gain() > 0.95);
        }
        let mut prev = expander.current_gain();
        for _ in 0..(SECOND / INTERNAL_FRAME_SAMPLES) {
            expander.set_speech_probability(Some(0.0));
            for _ in 0..INTERNAL_FRAME_SAMPLES {
                expander.process_sample(1.0);
                let now = expander.current_gain();
                assert!(now <= prev + 1e-6);
                prev = now;
            }
        }
        assert!((prev - db_to_linear(EXPANDER_FLOOR_DB)).abs() < 5e-3);
    }

    fn run_dynamics_by_frame(input: &[f32], probability: impl Fn(usize) -> f32) -> Vec<f32> {
        run_tuned_by_frame(input, DynamicsTuning::default(), probability)
    }

    fn run_tuned_by_frame(
        input: &[f32],
        tuning: DynamicsTuning,
        probability: impl Fn(usize) -> f32,
    ) -> Vec<f32> {
        let mut dynamics = VoiceDynamics::with_tuning(tuning);
        let mut output = Vec::with_capacity(input.len());
        let mut frame = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        for (index, chunk) in input.chunks(INTERNAL_FRAME_SAMPLES).enumerate() {
            frame.fill(0.0);
            frame[..chunk.len()].copy_from_slice(chunk);
            dynamics.process_frame_with_probability(&mut frame, Some(probability(index)));
            output.extend_from_slice(&frame[..chunk.len()]);
        }
        output
    }

    fn phrase_pause_phrase() -> Vec<f32> {
        let mut input = sine(-40.0, 300.0, 2 * SECOND);
        input.extend(vec![0.0_f32; SECOND]);
        input.extend(sine(-40.0, 300.0, 2 * SECOND));
        input
    }

    fn feed_level(gain: &mut LevelGain, samples: &[f32], probability: f32) {
        for chunk in samples.chunks(INTERNAL_FRAME_SAMPLES) {
            gain.set_speech_probability(Some(probability));
            for &x in chunk {
                gain.process_sample(x);
            }
        }
    }

    #[test]
    fn second_phrase_after_a_pause_starts_at_full_level() {
        let input = phrase_pause_phrase();
        let output = run_dynamics_by_frame(&input, |frame| {
            if (200..300).contains(&frame) { 0.0 } else { 1.0 }
        });
        let steady = rms_db(&output[3 * SECOND / 2..2 * SECOND]);
        let onset = rms_db(&output[3 * SECOND..3 * SECOND + SECOND / 20]);
        assert!((onset - steady).abs() < 1.5, "steady {steady} onset {onset}");
    }

    #[test]
    fn second_phrase_with_a_probability_ramp_starts_close_to_full_level() {
        let input = phrase_pause_phrase();
        let output = run_dynamics_by_frame(&input, |frame| {
            if frame < 200 {
                1.0
            } else if frame < 300 {
                0.0
            } else {
                ((frame - 300 + 1) as f32 / 4.0).min(1.0)
            }
        });
        let steady = rms_db(&output[3 * SECOND / 2..2 * SECOND]);
        let onset = rms_db(&output[3 * SECOND..3 * SECOND + SECOND / 20]);
        assert!((onset - steady).abs() < 3.0, "steady {steady} onset {onset}");
    }

    #[test]
    fn click_after_a_held_boost_is_still_attenuated_and_never_amplified() {
        let amp = db_to_linear(-20.0);
        let burst = 5 * SECOND / 1000;
        let mut input = sine(-40.0, 300.0, 2 * SECOND);
        input.extend(vec![0.0_f32; SECOND]);
        input.extend((0..burst).map(|i| amp * (2.0 * PI * 1000.0 * i as f32 / SAMPLE_RATE).sin()));
        input.extend(vec![0.0_f32; SECOND / 2]);
        let output = run_dynamics_by_frame(&input, |frame| if frame < 200 { 1.0 } else { 0.0 });
        let lift = rms_db(&output[3 * SECOND / 2..2 * SECOND]) - rms_db(&input[3 * SECOND / 2..2 * SECOND]);
        assert!(lift > 11.0, "held boost {lift}");
        let click_in = peak(&input[3 * SECOND..]);
        let click_out = peak(&output[3 * SECOND..]);
        assert!(click_out <= click_in, "in {click_in} out {click_out}");
        let attenuation = 20.0 * (click_in / click_out.max(1e-9)).log10();
        assert!(attenuation >= 12.0, "attenuation {attenuation}");
    }

    #[test]
    fn false_positive_click_without_energy_onset_stays_attenuated_after_a_held_boost() {
        let tuning = DynamicsTuning {
            energy_onset_db: 0.0,
            expander_start_prob: 0.45,
            expander_open_prob: 0.8,
            ..DynamicsTuning::default()
        };
        let amp = db_to_linear(-20.0);
        let burst = 5 * SECOND / 1000;
        let mut input = sine(-40.0, 300.0, 2 * SECOND);
        input.extend(vec![0.0_f32; SECOND]);
        input.extend((0..burst).map(|i| amp * (2.0 * PI * 1000.0 * i as f32 / SAMPLE_RATE).sin()));
        input.extend(vec![0.0_f32; SECOND / 2]);
        let click_frame = 3 * SECOND / INTERNAL_FRAME_SAMPLES;
        let output = run_tuned_by_frame(&input, tuning, |frame| {
            if frame < 200 {
                1.0
            } else if frame == click_frame {
                0.4
            } else {
                0.0
            }
        });
        let lift = rms_db(&output[3 * SECOND / 2..2 * SECOND])
            - rms_db(&input[3 * SECOND / 2..2 * SECOND]);
        assert!(lift > 11.0, "held boost {lift}");
        let click_in = peak(&input[3 * SECOND..]);
        let click_out = peak(&output[3 * SECOND..]);
        assert!(click_out <= click_in, "in {click_in} out {click_out}");
        let attenuation = 20.0 * (click_in / click_out.max(1e-9)).log10();
        assert!(attenuation >= 10.0, "attenuation {attenuation}");
    }

    #[test]
    fn disabling_the_open_scale_and_guard_knobs_changes_behaviour() {
        let tuning = DynamicsTuning {
            boost_open_scale_db: 0.0,
            onset_guard_ms: 0.0,
            rise_cap_db_per_frame: 24.0,
            ..DynamicsTuning::default()
        };
        assert_eq!(tuning.sanitized(), tuning);
        let mut expander = DownwardExpander::with_tuning(&tuning);
        expander.set_speech_probability(Some(0.0));
        assert_eq!(expander.level_scale(), 1.0);
        let mut default_expander = DownwardExpander::default();
        default_expander.set_speech_probability(Some(0.0));
        assert_eq!(default_expander.level_scale(), 0.0);
    }

    #[test]
    fn level_gain_is_held_through_a_pause_then_decays_after_long_silence() {
        let mut gain = LevelGain::default();
        feed_level(&mut gain, &sine(-30.0, 300.0, 3 * SECOND), 1.0);
        assert!(gain.current_gain() > db_to_linear(11.0));
        feed_level(&mut gain, &noise(-55.0, 5 * SECOND / 2), 0.0);
        assert!(gain.current_gain() > db_to_linear(11.0));
        feed_level(&mut gain, &noise(-55.0, 15 * SECOND / 2), 0.0);
        assert!(gain.current_gain() < db_to_linear(1.5));
        assert!(gain.current_gain() >= 1.0);
    }

    #[test]
    fn expander_energy_onset_opens_for_speech_but_not_for_a_click() {
        let silence = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        let mut speech = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        for (i, s) in speech.iter_mut().enumerate() {
            *s = 0.01 * (2.0 * PI * 300.0 * i as f32 / SAMPLE_RATE).sin();
        }
        let mut click = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        click[..20].fill(0.5);

        let tuning = DynamicsTuning {
            energy_onset_db: 9.0,
            ..DynamicsTuning::default()
        };

        let mut expander = DownwardExpander::with_tuning(&tuning);
        for _ in 0..50 {
            expander.set_frame_probability(Some(0.0), &silence);
        }
        expander.set_frame_probability(Some(0.4), &speech);
        assert_eq!(expander.target, 1.0);

        let mut disabled = DownwardExpander::default();
        for _ in 0..50 {
            disabled.set_frame_probability(Some(0.0), &silence);
        }
        disabled.set_frame_probability(Some(0.4), &speech);
        assert!(disabled.target < 1.0, "target {}", disabled.target);

        let mut expander = DownwardExpander::with_tuning(&tuning);
        for _ in 0..50 {
            expander.set_frame_probability(Some(0.0), &silence);
        }
        expander.set_frame_probability(Some(0.4), &click);
        assert!(expander.target < 0.5, "target {}", expander.target);

        let mut expander = DownwardExpander::with_tuning(&tuning);
        for _ in 0..50 {
            expander.set_frame_probability(Some(0.0), &silence);
        }
        expander.set_frame_probability(Some(0.0), &speech);
        assert!(expander.target < 0.2, "target {}", expander.target);
    }

    #[test]
    fn invalid_probability_falls_back_to_legacy_and_stays_finite() {
        let input = sine(-22.0, 300.0, 3 * SECOND);
        let legacy = run_dynamics(&input, None);
        let nan = run_dynamics(&input, Some(f32::NAN));
        assert!(nan.iter().all(|s| s.is_finite()));
        assert_eq!(legacy, nan);

        let mut dynamics = VoiceDynamics::default();
        let mut frame = [0.1_f32; INTERNAL_FRAME_SAMPLES];
        frame[3] = f32::NAN;
        frame[4] = f32::INFINITY;
        dynamics.process_frame_with_probability(&mut frame, Some(0.2));
        assert!(frame.iter().all(|s| s.is_finite()));
        let mut frame = [0.1_f32; INTERNAL_FRAME_SAMPLES];
        dynamics.process_frame_with_probability(&mut frame, Some(f32::INFINITY));
        assert!(frame.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn default_tuning_equals_the_measured_voicemod_match() {
        let t = DynamicsTuning::default();
        assert_eq!(t.level_target_db, -13.0);
        assert_eq!(t.max_gain_db, 12.0);
        assert_eq!(t.speech_threshold_db, -45.0);
        assert_eq!(t.gain_attack_ms, 10.0);
        assert_eq!(t.gain_rise_ms, 350.0);
        assert_eq!(t.pause_decay_ms, 600.0);
        assert_eq!(t.vad_decay_ms, 2000.0);
        assert_eq!(t.gain_hold_ms, 3000.0);
        assert_eq!(t.gain_rise_prob, 0.2);
        assert_eq!(t.comp_threshold_db, -17.0);
        assert_eq!(t.comp_ratio, 2.5);
        assert_eq!(t.comp_attack_ms, 24.6);
        assert_eq!(t.comp_release_ms, 120.0);
        assert_eq!(t.expander_floor_db, -18.0);
        assert_eq!(t.expander_start_prob, 0.3);
        assert_eq!(t.expander_open_prob, 0.6);
        assert_eq!(t.expander_attack_ms, 2.0);
        assert_eq!(t.expander_hold_ms, 30.0);
        assert_eq!(t.expander_release_ms, 40.0);
        assert_eq!(t.air_gain_db, 9.0);
        assert_eq!(t.air_freq_hz, 9000.0);
        assert_eq!(t.energy_onset_db, 0.0);
        assert_eq!(t.energy_onset_crest_max, 8.0);
        assert_eq!(t.energy_onset_min_prob, 0.3);
        assert_eq!(t.onset_guard_ms, 100.0);
        assert_eq!(t.rise_cap_db_per_frame, 1.0);
        assert_eq!(t.boost_open_scale_db, -5.0);
        assert_eq!(t.transient_crest_min, 6.0);
        assert_eq!(t.transient_jump_db, 12.0);
        assert_eq!(t.transient_speech_prob, 0.9);
        assert_eq!(t.transient_max_boost_db, 0.0);
        assert_eq!(t.transient_hold_ms, 40.0);
        assert_eq!(t.sanitized(), t);
    }

    fn decaying_click(amp: f32, n: usize) -> Vec<f32> {
        noise(0.0, n)
            .iter()
            .enumerate()
            .map(|(i, s)| s * amp * (-(i as f32) / 40.0).exp())
            .collect()
    }

    fn voiced(rms_db: f32, n: usize, attack_ms: f32) -> Vec<f32> {
        let harmonics = 6;
        let norm = (0..harmonics)
            .map(|k| 1.0 / ((k + 1) * (k + 1)) as f32)
            .sum::<f32>();
        let norm = (norm * 0.5).sqrt();
        let amp = db_to_linear(rms_db) / norm;
        let attack = attack_ms * 0.001 * SAMPLE_RATE;
        (0..n)
            .map(|i| {
                let t = i as f32 / SAMPLE_RATE;
                let body: f32 = (0..harmonics)
                    .map(|k| {
                        let h = (k + 1) as f32;
                        (2.0 * PI * 150.0 * h * t).sin() / h
                    })
                    .sum();
                amp * body * (i as f32 / attack).min(1.0)
            })
            .collect()
    }

    fn air_shelved(input: &[f32]) -> Vec<f32> {
        let mut air = Biquad::default();
        air.set_high_shelf(AIR_SHELF_HZ, AIR_SHELF_SLOPE, AIR_SHELF_GAIN_DB);
        input.iter().map(|&x| air.process_sample(x)).collect()
    }

    fn held_boost_then(tail_signal: Vec<f32>) -> Vec<f32> {
        let mut input = sine(-40.0, 300.0, 2 * SECOND);
        input.extend(vec![0.0_f32; SECOND]);
        input.extend(tail_signal);
        input.extend(vec![0.0_f32; SECOND / 2]);
        input
    }

    #[test]
    fn click_with_a_mid_probability_after_a_held_boost_is_never_louder_than_the_input() {
        let click = decaying_click(db_to_linear(-20.0), 5 * SECOND / 1000);
        let input = held_boost_then(click);
        let click_frame = 3 * SECOND / INTERNAL_FRAME_SAMPLES;
        let output = run_dynamics_by_frame(&input, |frame| {
            if frame < 200 {
                1.0
            } else if frame == click_frame || frame == click_frame + 1 {
                0.6
            } else {
                0.0
            }
        });
        let lift = rms_db(&output[3 * SECOND / 2..2 * SECOND])
            - rms_db(&input[3 * SECOND / 2..2 * SECOND]);
        assert!(lift > 11.0, "held boost {lift}");
        let click_in = peak(&input[3 * SECOND..]);
        let click_out = peak(&output[3 * SECOND..]);
        assert!(click_out <= click_in, "in {click_in} out {click_out}");
    }

    #[test]
    fn voiced_onset_after_a_held_boost_reaches_full_level_within_fifty_ms() {
        let phrase = voiced(-40.0, 2 * SECOND, 5.0);
        let mut input = sine(-40.0, 300.0, 2 * SECOND);
        input.extend(vec![0.0_f32; SECOND]);
        input.extend(phrase);
        let output = run_dynamics_by_frame(&input, |frame| {
            if (200..300).contains(&frame) { 0.0 } else { 1.0 }
        });
        let steady = rms_db(&output[7 * SECOND / 2..4 * SECOND]);
        let onset = rms_db(&output[3 * SECOND + SECOND * 3 / 100..3 * SECOND + SECOND / 20]);
        assert!((onset - steady).abs() < 1.5, "steady {steady} onset {onset}");
    }

    #[test]
    fn lone_click_with_zero_probability_after_a_held_boost_is_attenuated_by_twelve_db() {
        let click = decaying_click(db_to_linear(-20.0), 5 * SECOND / 1000);
        let input = held_boost_then(click);
        let output = run_dynamics_by_frame(&input, |frame| if frame < 200 { 1.0 } else { 0.0 });
        let click_in = peak(&input[3 * SECOND..]);
        let click_out = peak(&output[3 * SECOND..]);
        let raw = 20.0 * (click_in / click_out.max(1e-9)).log10();
        assert!(raw >= 6.0, "raw attenuation {raw}");
        let shelved_in = peak(&air_shelved(&input)[3 * SECOND..]);
        let attenuation = 20.0 * (shelved_in / click_out.max(1e-9)).log10();
        assert!(attenuation >= 12.0, "attenuation {attenuation}");
    }

    #[test]
    fn click_inside_a_frame_never_exceeds_the_air_shelved_input_after_a_held_boost() {
        for offset in [0_usize, 60, 120, 240, 360, 420] {
            for probability in [0.6_f32, 0.97] {
                let mut click = vec![0.0_f32; offset];
                click.extend(decaying_click(db_to_linear(-20.0), 5 * SECOND / 1000));
                let input = held_boost_then(click);
                let click_frame = 3 * SECOND / INTERNAL_FRAME_SAMPLES;
                let output = run_dynamics_by_frame(&input, |frame| {
                    if frame < 200 {
                        1.0
                    } else if frame == click_frame || frame == click_frame + 1 {
                        probability
                    } else {
                        0.0
                    }
                });
                let shelved_in = peak(&air_shelved(&input)[3 * SECOND..]);
                let click_out = peak(&output[3 * SECOND..]);
                assert!(
                    click_out <= shelved_in,
                    "offset {offset} prob {probability} shelved {shelved_in} out {click_out}"
                );
            }
        }
    }

    #[test]
    fn voiced_onset_with_a_rising_probability_gets_the_held_boost_within_fifty_ms() {
        for ramp in [[0.2_f32, 0.5, 0.8], [0.1, 0.3, 0.6]] {
            let mut input = sine(-40.0, 300.0, 2 * SECOND);
            input.extend(vec![0.0_f32; SECOND]);
            input.extend(voiced(-40.0, 2 * SECOND, 5.0));
            let output = run_dynamics_by_frame(&input, |frame| {
                if frame < 200 {
                    1.0
                } else if frame < 300 {
                    0.0
                } else {
                    ramp.get(frame - 300).copied().unwrap_or(1.0)
                }
            });
            let steady = rms_db(&output[7 * SECOND / 2..4 * SECOND]);
            let onset = rms_db(&output[3 * SECOND + SECOND * 3 / 100..3 * SECOND + SECOND / 20]);
            assert!(
                (onset - steady).abs() < 2.0,
                "ramp {ramp:?} steady {steady} onset {onset}"
            );
        }
    }

    #[test]
    fn custom_tuning_changes_max_gain() {
        let tuning = DynamicsTuning {
            max_gain_db: 6.0,
            ..DynamicsTuning::default()
        };
        let mut gain = LevelGain::with_tuning(&tuning);
        for x in sine(-30.0, 300.0, 4 * SECOND) {
            gain.process_sample(x);
        }
        let db = 20.0 * gain.current_gain().log10();
        assert!((db - 6.0).abs() < 0.5, "gain {db}");
    }

    #[test]
    fn non_finite_input_yields_finite_output() {
        let mut dynamics = VoiceDynamics::default();
        let mut hp = HighPass::default();
        let mut frame = [0.1_f32; INTERNAL_FRAME_SAMPLES];
        frame[5] = f32::NAN;
        frame[6] = f32::INFINITY;
        let mut filtered = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        hp.process_frame(&frame, &mut filtered);
        dynamics.process_frame(&mut frame);
        assert!(frame.iter().all(|s| s.is_finite()));
        assert!(filtered.iter().all(|s| s.is_finite()));
    }
}
