use std::f32::consts::TAU;
use voise_core::{INTERNAL_FRAME_SAMPLES, INTERNAL_SAMPLE_RATE, VoiceId, VoiceParams};

const FRAME: usize = INTERNAL_FRAME_SAMPLES;
const SR: f32 = INTERNAL_SAMPLE_RATE as f32;
const CROSSFADE_SAMPLES: usize = 960;

const PITCH_BUF: usize = 4096;
const PITCH_MASK: usize = PITCH_BUF - 1;
const PITCH_WINDOW: f32 = 1600.0;
const PITCH_MIX_STEP: f32 = 1.0 / 480.0;

const ROBOT_CARRIER_HZ: f32 = 150.0;
const ROBOT_COMB_LEN: usize = 256;
const ROBOT_COMB_DELAY: usize = 240;

const ALIEN_BUF: usize = 2048;
const ALIEN_CENTER_DELAY: f32 = 402.0;
const ALIEN_MAX_DEPTH: f32 = 400.0;
const ALIEN_RING_HZ: f32 = 70.0;
const ALIEN_RING_MIX: f32 = 0.25;

const RADIO_VAD_THRESHOLD: f32 = 0.01;
const RADIO_HOLD_SAMPLES: u32 = 12_000;
const RADIO_MIN_SPOKEN_SAMPLES: u32 = 4_800;
const RADIO_BEEP_HALF: u32 = 2_880;
const RADIO_BEEP_RAMP: u32 = 120;
const RADIO_BEEP_LEVEL: f32 = 0.22;
const RADIO_STATIC_LEVEL: f32 = 0.02;

const COMB_LENGTHS: [usize; 8] = [1215, 1293, 1390, 1476, 1548, 1623, 1695, 1760];
const ALLPASS_LENGTHS: [usize; 4] = [605, 480, 371, 245];
const COMB_DAMPING: f32 = 0.25;

const ECHO_BUF: usize = 65_536;
const ECHO_MASK: usize = ECHO_BUF - 1;

#[inline]
fn guard(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    let a = x.abs();
    if a <= 0.8 {
        x
    } else {
        let y = 0.8 + 0.6 * ((a - 0.8) / 0.6).tanh();
        if x < 0.0 { -y } else { y }
    }
}

#[derive(Debug, Clone, Copy)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn from_coeffs(b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) -> Self {
        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn lowpass(freq_hz: f32, q: f32) -> Self {
        let w0 = TAU * freq_hz / SR;
        let cos_w = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        Self::from_coeffs(
            (1.0 - cos_w) * 0.5,
            1.0 - cos_w,
            (1.0 - cos_w) * 0.5,
            1.0 + alpha,
            -2.0 * cos_w,
            1.0 - alpha,
        )
    }

    fn highpass(freq_hz: f32, q: f32) -> Self {
        let w0 = TAU * freq_hz / SR;
        let cos_w = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        Self::from_coeffs(
            (1.0 + cos_w) * 0.5,
            -(1.0 + cos_w),
            (1.0 + cos_w) * 0.5,
            1.0 + alpha,
            -2.0 * cos_w,
            1.0 - alpha,
        )
    }

    fn high_shelf(freq_hz: f32, gain_db: f32) -> Self {
        if gain_db.abs() < 0.01 {
            return Self::identity();
        }
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = TAU * freq_hz / SR;
        let cos_w = w0.cos();
        let alpha = w0.sin() * 0.5 * std::f32::consts::SQRT_2;
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
        Self::from_coeffs(
            a * ((a + 1.0) + (a - 1.0) * cos_w + two_sqrt_a_alpha),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w),
            a * ((a + 1.0) + (a - 1.0) * cos_w - two_sqrt_a_alpha),
            (a + 1.0) - (a - 1.0) * cos_w + two_sqrt_a_alpha,
            2.0 * ((a - 1.0) - (a + 1.0) * cos_w),
            (a + 1.0) - (a - 1.0) * cos_w - two_sqrt_a_alpha,
        )
    }

    fn assign(&mut self, other: Biquad) {
        self.b0 = other.b0;
        self.b1 = other.b1;
        self.b2 = other.b2;
        self.a1 = other.a1;
        self.a2 = other.a2;
    }

    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

#[derive(Debug, Clone, Copy)]
struct BandPass {
    hp: [Biquad; 2],
    lp: [Biquad; 2],
}

impl BandPass {
    fn new(low_hz: f32, high_hz: f32) -> Self {
        Self {
            hp: [Biquad::highpass(low_hz, 0.707); 2],
            lp: [Biquad::lowpass(high_hz, 0.707); 2],
        }
    }

    fn reset(&mut self) {
        for b in self.hp.iter_mut().chain(self.lp.iter_mut()) {
            b.reset();
        }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let mut y = x;
        for b in self.hp.iter_mut().chain(self.lp.iter_mut()) {
            y = b.process(y);
        }
        y
    }
}

#[derive(Debug)]
struct PitchShifter {
    buf: Vec<f32>,
    write: usize,
    phase: f32,
    ratio: f32,
    mix: f32,
    target_mix: f32,
}

impl PitchShifter {
    fn new(semitones: f32) -> Self {
        let mut s = Self {
            buf: vec![0.0; PITCH_BUF],
            write: 0,
            phase: 0.5,
            ratio: 1.0,
            mix: 0.0,
            target_mix: 0.0,
        };
        s.set_semitones(semitones);
        s.mix = s.target_mix;
        s
    }

    fn set_semitones(&mut self, semitones: f32) {
        if semitones.abs() < 0.01 {
            self.ratio = 1.0;
            self.target_mix = 0.0;
        } else {
            self.ratio = 2.0_f32.powf(semitones / 12.0);
            self.target_mix = 1.0;
        }
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.write = 0;
        self.phase = 0.5;
        self.mix = self.target_mix;
    }

    fn latency_samples(&self) -> usize {
        if self.target_mix > 0.0 {
            (PITCH_WINDOW * 0.5) as usize
        } else {
            0
        }
    }

    #[inline]
    fn read(&self, delay: f32) -> f32 {
        let whole = delay.floor();
        let frac = delay - whole;
        let d = whole as usize;
        let i0 = (self.write + PITCH_BUF - d) & PITCH_MASK;
        let i1 = (i0 + PITCH_BUF - 1) & PITCH_MASK;
        self.buf[i0] * (1.0 - frac) + self.buf[i1] * frac
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        self.buf[self.write] = x;
        let out = if self.mix > 0.0 || self.target_mix > 0.0 {
            let delay_a = self.phase * PITCH_WINDOW + 1.0;
            let phase_b = (self.phase + 0.5).fract();
            let delay_b = phase_b * PITCH_WINDOW + 1.0;
            let weight_a = 0.5 - 0.5 * (TAU * self.phase).cos();
            let wet = self.read(delay_a) * weight_a + self.read(delay_b) * (1.0 - weight_a);
            self.phase = (self.phase + (1.0 - self.ratio) / PITCH_WINDOW).rem_euclid(1.0);
            x * (1.0 - self.mix) + wet * self.mix
        } else {
            x
        };
        if self.mix < self.target_mix {
            self.mix = (self.mix + PITCH_MIX_STEP).min(self.target_mix);
        } else if self.mix > self.target_mix {
            self.mix = (self.mix - PITCH_MIX_STEP).max(self.target_mix);
        }
        self.write = (self.write + 1) & PITCH_MASK;
        out
    }
}

#[derive(Debug)]
struct PitchVoice {
    pitch: PitchShifter,
    tilt: Biquad,
}

impl PitchVoice {
    fn new(pitch_st: f32, formant: f32) -> Self {
        Self {
            pitch: PitchShifter::new(pitch_st),
            tilt: Biquad::high_shelf(2500.0, formant / 50.0 * 6.0),
        }
    }

    fn set(&mut self, pitch_st: f32, formant: f32) {
        self.pitch.set_semitones(pitch_st);
        self.tilt
            .assign(Biquad::high_shelf(2500.0, formant / 50.0 * 6.0));
    }

    fn reset(&mut self) {
        self.pitch.reset();
        self.tilt.reset();
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        self.tilt.process(self.pitch.process(x))
    }
}

#[derive(Debug)]
struct Robot {
    pitch: PitchShifter,
    comb: Vec<f32>,
    comb_pos: usize,
    carrier_phase: f32,
    wet: f32,
    feedback: f32,
    norm: f32,
}

impl Robot {
    fn new(pitch_st: f32, metal: f32) -> Self {
        let mut r = Self {
            pitch: PitchShifter::new(pitch_st),
            comb: vec![0.0; ROBOT_COMB_LEN],
            comb_pos: 0,
            carrier_phase: 0.0,
            wet: 0.0,
            feedback: 0.0,
            norm: 1.0,
        };
        r.set(pitch_st, metal);
        r
    }

    fn set(&mut self, pitch_st: f32, metal: f32) {
        let m = metal / 100.0;
        self.pitch.set_semitones(pitch_st);
        self.wet = m * 0.9;
        self.feedback = m * 0.5;
        self.norm = 1.0 / (1.0 + 0.5 * self.feedback);
    }

    fn reset(&mut self) {
        self.pitch.reset();
        self.comb.fill(0.0);
        self.comb_pos = 0;
        self.carrier_phase = 0.0;
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let p = self.pitch.process(x);
        let carrier = (TAU * self.carrier_phase).sin();
        self.carrier_phase = (self.carrier_phase + ROBOT_CARRIER_HZ / SR).fract();
        let mixed = p * (1.0 - self.wet) + p * carrier * self.wet;
        let read = (self.comb_pos + ROBOT_COMB_LEN - ROBOT_COMB_DELAY) % ROBOT_COMB_LEN;
        let y = mixed + self.feedback * self.comb[read];
        self.comb[self.comb_pos] = y;
        self.comb_pos = (self.comb_pos + 1) % ROBOT_COMB_LEN;
        y * self.norm
    }
}

#[derive(Debug)]
struct Alien {
    pitch: PitchShifter,
    buf: Vec<f32>,
    write: usize,
    lfo_phase: f32,
    lfo_inc: f32,
    depth: f32,
    depth_target: f32,
    ring_phase: f32,
}

impl Alien {
    fn new(pitch_st: f32, wobble_hz: f32) -> Self {
        let mut a = Self {
            pitch: PitchShifter::new(pitch_st),
            buf: vec![0.0; ALIEN_BUF],
            write: 0,
            lfo_phase: 0.0,
            lfo_inc: 0.0,
            depth: 0.0,
            depth_target: 0.0,
            ring_phase: 0.0,
        };
        a.set(pitch_st, wobble_hz);
        a.depth = a.depth_target;
        a
    }

    fn set(&mut self, pitch_st: f32, wobble_hz: f32) {
        self.pitch.set_semitones(pitch_st);
        self.lfo_inc = wobble_hz / SR;
        self.depth_target = (917.0 / wobble_hz).min(ALIEN_MAX_DEPTH);
    }

    fn reset(&mut self) {
        self.pitch.reset();
        self.buf.fill(0.0);
        self.write = 0;
        self.lfo_phase = 0.0;
        self.ring_phase = 0.0;
        self.depth = self.depth_target;
    }

    fn latency_samples(&self) -> usize {
        self.pitch.latency_samples() + ALIEN_CENTER_DELAY as usize
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let p = self.pitch.process(x);
        self.buf[self.write] = p;
        self.depth += (self.depth_target - self.depth) * 0.001;
        let delay = ALIEN_CENTER_DELAY + self.depth * (TAU * self.lfo_phase).sin();
        self.lfo_phase = (self.lfo_phase + self.lfo_inc).fract();
        let whole = delay.floor();
        let frac = delay - whole;
        let d = whole as usize;
        let i0 = (self.write + ALIEN_BUF - d) % ALIEN_BUF;
        let i1 = (i0 + ALIEN_BUF - 1) % ALIEN_BUF;
        let y = self.buf[i0] * (1.0 - frac) + self.buf[i1] * frac;
        self.write = (self.write + 1) % ALIEN_BUF;
        let ring = y * (TAU * self.ring_phase).sin();
        self.ring_phase = (self.ring_phase + ALIEN_RING_HZ / SR).fract();
        y * (1.0 - ALIEN_RING_MIX) + ring * ALIEN_RING_MIX
    }
}

#[derive(Debug)]
struct Radio {
    pitch: PitchShifter,
    band: BandPass,
    rng: u32,
    noise_lp: f32,
    static_gain: f32,
    static_on: bool,
    beep_on: bool,
    env: f32,
    env_attack: f32,
    env_release: f32,
    hold: u32,
    spoken: u32,
    beep_pos: u32,
}

impl Radio {
    fn new(pitch_st: f32, static_on: bool, beep_on: bool) -> Self {
        let mut r = Self {
            pitch: PitchShifter::new(pitch_st),
            band: BandPass::new(300.0, 3000.0),
            rng: 0x1234_5678,
            noise_lp: 0.0,
            static_gain: 0.0,
            static_on,
            beep_on,
            env: 0.0,
            env_attack: 1.0 - (-1.0 / (0.005 * SR)).exp(),
            env_release: 1.0 - (-1.0 / (0.05 * SR)).exp(),
            hold: 0,
            spoken: 0,
            beep_pos: 0,
        };
        r.set(pitch_st, static_on, beep_on);
        r
    }

    fn set(&mut self, pitch_st: f32, static_on: bool, beep_on: bool) {
        self.pitch.set_semitones(pitch_st);
        self.static_on = static_on;
        self.beep_on = beep_on;
    }

    fn reset(&mut self) {
        self.pitch.reset();
        self.band.reset();
        self.noise_lp = 0.0;
        self.static_gain = 0.0;
        self.env = 0.0;
        self.hold = 0;
        self.spoken = 0;
        self.beep_pos = 0;
    }

    #[inline]
    fn next_noise(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / 8_388_608.0 - 1.0
    }

    #[inline]
    fn beep_sample(&mut self) -> f32 {
        if self.beep_pos == 0 {
            return 0.0;
        }
        let t = self.beep_pos - 1;
        let total = RADIO_BEEP_HALF * 2;
        if t >= total {
            self.beep_pos = 0;
            return 0.0;
        }
        self.beep_pos += 1;
        let (freq, local) = if t < RADIO_BEEP_HALF {
            (1200.0, t)
        } else {
            (900.0, t - RADIO_BEEP_HALF)
        };
        let edge = local.min(RADIO_BEEP_HALF - local).min(RADIO_BEEP_RAMP);
        let ramp = edge as f32 / RADIO_BEEP_RAMP as f32;
        (TAU * freq * t as f32 / SR).sin() * RADIO_BEEP_LEVEL * ramp
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let a = x.abs();
        let coeff = if a > self.env {
            self.env_attack
        } else {
            self.env_release
        };
        self.env += (a - self.env) * coeff;
        if self.env > RADIO_VAD_THRESHOLD {
            self.hold = RADIO_HOLD_SAMPLES;
            self.spoken = self.spoken.saturating_add(1);
        } else if self.hold > 0 {
            self.hold -= 1;
            if self.hold == 0 {
                if self.beep_on && self.spoken >= RADIO_MIN_SPOKEN_SAMPLES {
                    self.beep_pos = 1;
                }
                self.spoken = 0;
            }
        }
        let speaking = self.hold > 0;
        let static_target = if self.static_on && speaking { 1.0 } else { 0.0 };
        self.static_gain += (static_target - self.static_gain) * 0.002;

        let raw = self.next_noise();
        self.noise_lp += (raw - self.noise_lp) * 0.5;

        let p = self.pitch.process(x) + self.noise_lp * RADIO_STATIC_LEVEL * self.static_gain;
        let filtered = self.band.process(p);
        let clipped = (filtered * 1.5).tanh() * 0.75;
        clipped + self.beep_sample()
    }
}

#[derive(Debug)]
struct Telephone {
    band: BandPass,
    levels: f32,
    hold_len: u32,
    hold_count: u32,
    held: f32,
}

impl Telephone {
    fn new(line_quality: f32) -> Self {
        let mut t = Self {
            band: BandPass::new(300.0, 3400.0),
            levels: 128.0,
            hold_len: 1,
            hold_count: 0,
            held: 0.0,
        };
        t.set(line_quality);
        t
    }

    fn set(&mut self, line_quality: f32) {
        let q = line_quality / 100.0;
        let bits = 4.0 + q * 8.0;
        self.levels = 2.0_f32.powf(bits - 1.0);
        self.hold_len = 1 + ((1.0 - q) * 7.0).round() as u32;
    }

    fn reset(&mut self) {
        self.band.reset();
        self.hold_count = 0;
        self.held = 0.0;
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let filtered = self.band.process(x) * 1.3;
        if self.hold_count == 0 {
            self.held = (filtered * self.levels).round() / self.levels;
        }
        self.hold_count += 1;
        if self.hold_count >= self.hold_len {
            self.hold_count = 0;
        }
        self.held
    }
}

#[derive(Debug)]
struct Comb {
    buf: Vec<f32>,
    pos: usize,
    store: f32,
}

impl Comb {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len],
            pos: 0,
            store: 0.0,
        }
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.pos = 0;
        self.store = 0.0;
    }

    #[inline]
    fn process(&mut self, input: f32, feedback: f32) -> f32 {
        let out = self.buf[self.pos];
        self.store = out * (1.0 - COMB_DAMPING) + self.store * COMB_DAMPING;
        self.buf[self.pos] = input + self.store * feedback;
        self.pos += 1;
        if self.pos >= self.buf.len() {
            self.pos = 0;
        }
        out
    }
}

#[derive(Debug)]
struct Allpass {
    buf: Vec<f32>,
    pos: usize,
}

impl Allpass {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len],
            pos: 0,
        }
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.pos = 0;
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let delayed = self.buf[self.pos];
        self.buf[self.pos] = input + delayed * 0.5;
        self.pos += 1;
        if self.pos >= self.buf.len() {
            self.pos = 0;
        }
        delayed - input
    }
}

#[derive(Debug)]
struct Cave {
    combs: [Comb; 8],
    allpasses: [Allpass; 4],
    feedback: f32,
    input_gain: f32,
    wet: f32,
}

impl Cave {
    fn new(room_size: f32, wet: f32) -> Self {
        let mut c = Self {
            combs: COMB_LENGTHS.map(Comb::new),
            allpasses: ALLPASS_LENGTHS.map(Allpass::new),
            feedback: 0.0,
            input_gain: 0.0,
            wet: 0.0,
        };
        c.set(room_size, wet);
        c
    }

    fn set(&mut self, room_size: f32, wet: f32) {
        self.feedback = 0.7 + 0.26 * (room_size / 100.0);
        self.input_gain = (1.0 - self.feedback * self.feedback).sqrt() * 0.35;
        self.wet = wet / 100.0;
    }

    fn reset(&mut self) {
        for c in self.combs.iter_mut() {
            c.reset();
        }
        for a in self.allpasses.iter_mut() {
            a.reset();
        }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let input = x * self.input_gain;
        let mut sum = 0.0;
        for c in self.combs.iter_mut() {
            sum += c.process(input, self.feedback);
        }
        for a in self.allpasses.iter_mut() {
            sum = a.process(sum);
        }
        x * (1.0 - 0.5 * self.wet) + sum * self.wet * 1.6
    }
}

#[derive(Debug)]
struct Echo {
    buf: Vec<f32>,
    write: usize,
    delay: f32,
    delay_target: f32,
    feedback: f32,
    lp: f32,
}

impl Echo {
    fn new(delay_ms: f32, repeats: f32) -> Self {
        let mut e = Self {
            buf: vec![0.0; ECHO_BUF],
            write: 0,
            delay: 0.0,
            delay_target: 0.0,
            feedback: 0.0,
            lp: 0.0,
        };
        e.set(delay_ms, repeats);
        e.delay = e.delay_target;
        e
    }

    fn set(&mut self, delay_ms: f32, repeats: f32) {
        self.delay_target = (delay_ms * 0.001 * SR).clamp(2.0, (ECHO_BUF - 4) as f32);
        self.feedback = repeats / 100.0;
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.write = 0;
        self.lp = 0.0;
        self.delay = self.delay_target;
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        self.delay += (self.delay_target - self.delay) * 0.0002;
        let whole = self.delay.floor();
        let frac = self.delay - whole;
        let d = whole as usize;
        let i0 = (self.write + ECHO_BUF - d) & ECHO_MASK;
        let i1 = (i0 + ECHO_BUF - 1) & ECHO_MASK;
        let tap = self.buf[i0] * (1.0 - frac) + self.buf[i1] * frac;
        self.lp += (tap - self.lp) * 0.5;
        self.buf[self.write] = x * 0.7 + self.lp * self.feedback;
        self.write = (self.write + 1) & ECHO_MASK;
        x + self.lp
    }
}

#[derive(Debug)]
struct EffectBank {
    deep: PitchVoice,
    chipmunk: PitchVoice,
    robot: Robot,
    alien: Alien,
    radio: Radio,
    telephone: Telephone,
    cave: Cave,
    echo: Echo,
}

impl EffectBank {
    fn new(p: &VoiceParams) -> Self {
        Self {
            deep: PitchVoice::new(p.deep.pitch_st, p.deep.formant),
            chipmunk: PitchVoice::new(p.chipmunk.pitch_st, p.chipmunk.formant),
            robot: Robot::new(p.robot.pitch_st, p.robot.metal),
            alien: Alien::new(p.alien.pitch_st, p.alien.wobble_hz),
            radio: Radio::new(p.radio.pitch_st, p.radio.static_noise, p.radio.end_beep),
            telephone: Telephone::new(p.telephone.line_quality),
            cave: Cave::new(p.cave.room_size, p.cave.wet),
            echo: Echo::new(p.echo.delay_ms, p.echo.repeats),
        }
    }

    fn set_params(&mut self, p: &VoiceParams) {
        self.deep.set(p.deep.pitch_st, p.deep.formant);
        self.chipmunk.set(p.chipmunk.pitch_st, p.chipmunk.formant);
        self.robot.set(p.robot.pitch_st, p.robot.metal);
        self.alien.set(p.alien.pitch_st, p.alien.wobble_hz);
        self.radio
            .set(p.radio.pitch_st, p.radio.static_noise, p.radio.end_beep);
        self.telephone.set(p.telephone.line_quality);
        self.cave.set(p.cave.room_size, p.cave.wet);
        self.echo.set(p.echo.delay_ms, p.echo.repeats);
    }

    fn reset(&mut self, voice: VoiceId) {
        match voice {
            VoiceId::Clean => {}
            VoiceId::Deep => self.deep.reset(),
            VoiceId::Chipmunk => self.chipmunk.reset(),
            VoiceId::Robot => self.robot.reset(),
            VoiceId::Alien => self.alien.reset(),
            VoiceId::Radio => self.radio.reset(),
            VoiceId::Telephone => self.telephone.reset(),
            VoiceId::Cave => self.cave.reset(),
            VoiceId::Echo => self.echo.reset(),
        }
    }

    fn latency_samples(&self, voice: VoiceId) -> usize {
        match voice {
            VoiceId::Clean | VoiceId::Telephone | VoiceId::Cave | VoiceId::Echo => 0,
            VoiceId::Deep => self.deep.pitch.latency_samples(),
            VoiceId::Chipmunk => self.chipmunk.pitch.latency_samples(),
            VoiceId::Robot => self.robot.pitch.latency_samples(),
            VoiceId::Alien => self.alien.latency_samples(),
            VoiceId::Radio => self.radio.pitch.latency_samples(),
        }
    }

    fn run(&mut self, voice: VoiceId, input: &[f32; FRAME], out: &mut [f32; FRAME]) {
        match voice {
            VoiceId::Clean => out.copy_from_slice(input),
            VoiceId::Deep => {
                for (o, &x) in out.iter_mut().zip(input.iter()) {
                    *o = guard(self.deep.process(x));
                }
            }
            VoiceId::Chipmunk => {
                for (o, &x) in out.iter_mut().zip(input.iter()) {
                    *o = guard(self.chipmunk.process(x));
                }
            }
            VoiceId::Robot => {
                for (o, &x) in out.iter_mut().zip(input.iter()) {
                    *o = guard(self.robot.process(x));
                }
            }
            VoiceId::Alien => {
                for (o, &x) in out.iter_mut().zip(input.iter()) {
                    *o = guard(self.alien.process(x));
                }
            }
            VoiceId::Radio => {
                for (o, &x) in out.iter_mut().zip(input.iter()) {
                    *o = guard(self.radio.process(x));
                }
            }
            VoiceId::Telephone => {
                for (o, &x) in out.iter_mut().zip(input.iter()) {
                    *o = guard(self.telephone.process(x));
                }
            }
            VoiceId::Cave => {
                for (o, &x) in out.iter_mut().zip(input.iter()) {
                    *o = guard(self.cave.process(x));
                }
            }
            VoiceId::Echo => {
                for (o, &x) in out.iter_mut().zip(input.iter()) {
                    *o = guard(self.echo.process(x));
                }
            }
        }
    }
}

#[derive(Debug)]
pub struct VoiceChanger {
    voice: VoiceId,
    prev_voice: VoiceId,
    fade_pos: usize,
    params: VoiceParams,
    bank: EffectBank,
    gain: f32,
    gain_target: f32,
    prev_gain: f32,
    prev_buf: [f32; FRAME],
    new_buf: [f32; FRAME],
}

impl VoiceChanger {
    pub fn new(voice: VoiceId, params: &VoiceParams) -> Self {
        let params = params.clamped();
        let gain = params.volume_gain(voice);
        Self {
            voice,
            prev_voice: VoiceId::Clean,
            fade_pos: CROSSFADE_SAMPLES,
            params,
            bank: EffectBank::new(&params),
            gain,
            gain_target: gain,
            prev_gain: 1.0,
            prev_buf: [0.0; FRAME],
            new_buf: [0.0; FRAME],
        }
    }

    pub fn voice(&self) -> VoiceId {
        self.voice
    }

    pub fn is_clean(&self) -> bool {
        self.voice.is_clean() && self.fade_pos >= CROSSFADE_SAMPLES
    }

    pub fn algorithmic_delay_samples(&self) -> usize {
        self.bank.latency_samples(self.voice)
    }

    pub fn set_voice(&mut self, voice: VoiceId) {
        if voice == self.voice {
            return;
        }
        self.prev_voice = self.voice;
        self.prev_gain = self.gain;
        self.voice = voice;
        self.bank.reset(voice);
        self.gain_target = self.params.volume_gain(voice);
        self.gain = self.gain_target;
        self.fade_pos = 0;
    }

    pub fn set_params(&mut self, params: &VoiceParams) {
        self.params = params.clamped();
        self.bank.set_params(&self.params);
        self.gain_target = self.params.volume_gain(self.voice);
    }

    pub fn reset(&mut self) {
        self.bank.reset(self.voice);
        self.fade_pos = CROSSFADE_SAMPLES;
    }

    pub fn process_frame(&mut self, frame: &mut [f32; FRAME]) {
        let fading = self.fade_pos < CROSSFADE_SAMPLES;
        if self.voice.is_clean() && !fading {
            return;
        }

        for s in frame.iter_mut() {
            if !s.is_finite() {
                *s = 0.0;
            }
        }

        self.bank.run(self.voice, frame, &mut self.new_buf);
        if fading {
            self.bank.run(self.prev_voice, frame, &mut self.prev_buf);
        }

        let mut pos = self.fade_pos;
        let mut gain = self.gain;
        let target = self.gain_target;
        let prev_gain = self.prev_gain;
        for ((out, &new), &old) in frame
            .iter_mut()
            .zip(self.new_buf.iter())
            .zip(self.prev_buf.iter())
        {
            gain += (target - gain) * 0.002;
            let new_scaled = new * gain;
            *out = if pos < CROSSFADE_SAMPLES {
                pos += 1;
                let t = pos as f32 / CROSSFADE_SAMPLES as f32;
                old * prev_gain * (1.0 - t) + new_scaled * t
            } else {
                new_scaled
            };
        }
        self.fade_pos = pos;
        self.gain = if (gain - target).abs() < 1e-5 {
            target
        } else {
            gain
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use voise_core::{ChipmunkParams, RadioParams, RobotParams};

    fn voiced_frames(count: usize, amplitude: f32) -> Vec<[f32; FRAME]> {
        let mut frames = Vec::with_capacity(count);
        let mut n = 0usize;
        for _ in 0..count {
            let mut f = [0.0_f32; FRAME];
            for s in f.iter_mut() {
                let t = n as f32 / SR;
                let mut v = 0.0;
                for k in 1..=5 {
                    v += (TAU * 150.0 * k as f32 * t).sin() / k as f32;
                }
                *s = v * amplitude * 0.5;
                n += 1;
            }
            frames.push(f);
        }
        frames
    }

    fn sine_frames(count: usize, freq: f32, amplitude: f32) -> Vec<[f32; FRAME]> {
        let mut frames = Vec::with_capacity(count);
        let mut n = 0usize;
        for _ in 0..count {
            let mut f = [0.0_f32; FRAME];
            for s in f.iter_mut() {
                *s = amplitude * (TAU * freq * n as f32 / SR).sin();
                n += 1;
            }
            frames.push(f);
        }
        frames
    }

    fn run(changer: &mut VoiceChanger, frames: &[[f32; FRAME]]) -> Vec<f32> {
        let mut out = Vec::with_capacity(frames.len() * FRAME);
        for f in frames {
            let mut buf = *f;
            changer.process_frame(&mut buf);
            out.extend_from_slice(&buf);
        }
        out
    }

    fn positive_crossings(samples: &[f32]) -> usize {
        samples
            .windows(2)
            .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
            .count()
    }

    #[test]
    fn clean_is_bit_exact_passthrough() {
        let mut changer = VoiceChanger::new(VoiceId::Clean, &VoiceParams::default());
        let frames = voiced_frames(50, 0.6);
        let out = run(&mut changer, &frames);
        let input: Vec<f32> = frames.iter().flatten().copied().collect();
        assert_eq!(out, input);
        assert!(changer.is_clean());
    }

    #[test]
    fn every_effect_is_finite_and_bounded_on_voiced_signal() {
        let frames = voiced_frames(100, 0.6);
        for voice in VoiceId::ALL {
            let mut changer = VoiceChanger::new(voice, &VoiceParams::default());
            let out = run(&mut changer, &frames);
            assert!(out.iter().all(|s| s.is_finite()), "{voice:?} not finite");
            let peak = out.iter().fold(0.0_f32, |m, s| m.max(s.abs()));
            assert!(peak <= 1.5, "{voice:?} peak {peak}");
        }
    }

    #[test]
    fn every_effect_survives_extreme_parameters() {
        let params = VoiceParams {
            deep: voise_core::DeepParams {
                volume: 150.0,
                pitch_st: -12.0,
                formant: -50.0,
            },
            chipmunk: ChipmunkParams {
                volume: 150.0,
                pitch_st: 12.0,
                formant: 50.0,
            },
            robot: RobotParams {
                volume: 150.0,
                pitch_st: 12.0,
                metal: 100.0,
            },
            alien: voise_core::AlienParams {
                volume: 150.0,
                pitch_st: -12.0,
                wobble_hz: 1.0,
            },
            radio: RadioParams {
                volume: 150.0,
                pitch_st: 12.0,
                static_noise: true,
                end_beep: true,
            },
            telephone: voise_core::TelephoneParams {
                volume: 150.0,
                line_quality: 0.0,
            },
            cave: voise_core::CaveParams {
                volume: 150.0,
                room_size: 100.0,
                wet: 100.0,
            },
            echo: voise_core::EchoParams {
                volume: 150.0,
                delay_ms: 800.0,
                repeats: 90.0,
            },
        };
        let frames = voiced_frames(100, 0.6);
        for voice in VoiceId::ALL {
            let mut changer = VoiceChanger::new(voice, &params);
            let out = run(&mut changer, &frames);
            assert!(out.iter().all(|s| s.is_finite()), "{voice:?} not finite");
            let limit = 1.5 * 1.5 + 0.01;
            let peak = out.iter().fold(0.0_f32, |m, s| m.max(s.abs()));
            assert!(peak <= limit, "{voice:?} peak {peak}");
        }
    }

    #[test]
    fn pitch_up_an_octave_roughly_doubles_frequency() {
        let params = VoiceParams {
            chipmunk: ChipmunkParams {
                volume: 100.0,
                pitch_st: 12.0,
                formant: 0.0,
            },
            ..VoiceParams::default()
        };
        let mut changer = VoiceChanger::new(VoiceId::Chipmunk, &params);
        let frames = sine_frames(100, 200.0, 0.4);
        let out = run(&mut changer, &frames);
        let input: Vec<f32> = frames.iter().flatten().copied().collect();
        let skip = 14_400;
        let in_count = positive_crossings(&input[skip..]) as f32;
        let out_count = positive_crossings(&out[skip..]) as f32;
        let ratio = out_count / in_count;
        assert!((1.7..=2.3).contains(&ratio), "ratio {ratio}");
    }

    #[test]
    fn voice_switch_has_no_large_sample_jump() {
        let frames = sine_frames(60, 200.0, 0.4);
        let sequence = [
            (VoiceId::Clean, VoiceId::Deep),
            (VoiceId::Deep, VoiceId::Chipmunk),
            (VoiceId::Chipmunk, VoiceId::Clean),
            (VoiceId::Clean, VoiceId::Radio),
            (VoiceId::Radio, VoiceId::Echo),
        ];
        for (from, to) in sequence {
            let mut changer = VoiceChanger::new(from, &VoiceParams::default());
            let mut out = run(&mut changer, &frames[..30]);
            changer.set_voice(to);
            out.extend(run(&mut changer, &frames[30..]));
            let max_jump = out
                .windows(2)
                .skip(FRAME * 30 - 2)
                .take(FRAME * 4)
                .map(|w| (w[1] - w[0]).abs())
                .fold(0.0_f32, f32::max);
            assert!(max_jump <= 0.2, "{from:?}->{to:?} jump {max_jump}");
        }
    }

    #[test]
    fn echo_produces_energy_after_input_stops() {
        let mut changer = VoiceChanger::new(VoiceId::Echo, &VoiceParams::default());
        let mut frames = sine_frames(20, 300.0, 0.4);
        frames.extend(std::iter::repeat_n([0.0_f32; FRAME], 80));
        let out = run(&mut changer, &frames);
        let energy: f32 = out[FRAME * 30..].iter().map(|s| s * s).sum();
        assert!(energy > 1.0, "energy {energy}");
    }

    #[test]
    fn radio_beeps_only_when_enabled() {
        let speech = sine_frames(50, 400.0, 0.3);
        let silence = [[0.0_f32; FRAME]; 100];
        let mut frames = speech;
        frames.extend_from_slice(&silence);

        let beep_on = VoiceParams::default();
        let mut changer = VoiceChanger::new(VoiceId::Radio, &beep_on);
        let out = run(&mut changer, &frames);
        let tail_peak = out[FRAME * 50 + 4_800..].iter().fold(0.0_f32, |m, s| m.max(s.abs()));
        assert!(tail_peak > 0.1, "beep peak {tail_peak}");

        let beep_off = VoiceParams {
            radio: RadioParams {
                end_beep: false,
                ..RadioParams::default()
            },
            ..VoiceParams::default()
        };
        let mut changer = VoiceChanger::new(VoiceId::Radio, &beep_off);
        let out = run(&mut changer, &frames);
        let late_peak = out[FRAME * 50 + 33_600..]
            .iter()
            .fold(0.0_f32, |m, s| m.max(s.abs()));
        assert!(late_peak < 1e-3, "late peak {late_peak}");
    }

    #[test]
    fn params_update_and_non_finite_input_do_not_break_output() {
        let mut changer = VoiceChanger::new(VoiceId::Cave, &VoiceParams::default());
        let mut frame = [0.2_f32; FRAME];
        frame[3] = f32::NAN;
        changer.process_frame(&mut frame);
        assert!(frame.iter().all(|s| s.is_finite()));
        let louder = VoiceParams {
            cave: voise_core::CaveParams {
                volume: 150.0,
                ..voise_core::CaveParams::default()
            },
            ..VoiceParams::default()
        };
        changer.set_params(&louder);
        let mut frame = [0.2_f32; FRAME];
        changer.process_frame(&mut frame);
        assert!(frame.iter().all(|s| s.is_finite()));
    }
}
