use crate::wav;
use std::f64::consts::PI;
use std::path::{Path, PathBuf};

pub const RATE: u32 = 48_000;
pub const SYNC_SECS: f32 = 0.5;
pub const SYNC_BURST_SAMPLES: usize = 14_400;
pub const SYNC_SPACING_SAMPLES: usize = 62_400;
pub const SYNC_BURST_DB: f32 = -15.0;
pub const GATE_SILENCE_SECS: f32 = 1.5;
pub const GATE_BURST_SECS: f32 = 0.2;
pub const STEP_LEVELS_DB: [f32; 5] = [-55.0, -45.0, -35.0, -25.0, -15.0];
pub const SNR_LEVELS_DB: [f32; 3] = [20.0, 10.0, 0.0];
pub const NOISE_LEAD_SECS: f32 = 2.0;
pub const SPEECH_RMS_DB: f32 = -30.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layout {
    pub sections: Vec<Section>,
}

impl Layout {
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for s in &self.sections {
            out.push_str(&format!("{}\t{}\t{}\n", s.name, s.start, s.end));
        }
        out
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let mut sections = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() != 3 {
                return Err(format!("layout line {}: expected 3 fields", n + 1));
            }
            let start = parts[1]
                .parse::<usize>()
                .map_err(|e| format!("layout line {}: {e}", n + 1))?;
            let end = parts[2]
                .parse::<usize>()
                .map_err(|e| format!("layout line {}: {e}", n + 1))?;
            if end < start {
                return Err(format!("layout line {}: end before start", n + 1));
            }
            sections.push(Section {
                name: parts[0].to_string(),
                start,
                end,
            });
        }
        Ok(Self { sections })
    }

    pub fn read(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("read {}: {e}", path.display()))?;
        Self::parse(&text)
    }

    pub fn get(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.name == name)
    }

    pub fn with_prefix(&self, prefix: &str) -> Vec<&Section> {
        self.sections
            .iter()
            .filter(|s| s.name.starts_with(prefix))
            .collect()
    }
}

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub fn uniform(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
    }
}

pub fn db_to_lin(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}

pub fn lin_to_db(x: f32) -> f32 {
    if x > 1e-12 { 20.0 * x.log10() } else { -240.0 }
}

pub fn rms(x: &[f32]) -> f32 {
    if x.is_empty() {
        return 0.0;
    }
    let s: f64 = x.iter().map(|&v| f64::from(v) * f64::from(v)).sum();
    (s / x.len() as f64).sqrt() as f32
}

pub fn sync_chirp() -> Vec<f32> {
    let n = (SYNC_SECS * RATE as f32) as usize;
    let t_total = f64::from(SYNC_SECS);
    let (f0, f1) = (200.0_f64, 8000.0_f64);
    let amp = db_to_lin(-12.0);
    let fade = (0.002 * f64::from(RATE)) as usize;
    (0..n)
        .map(|i| {
            let t = i as f64 / f64::from(RATE);
            let phase = 2.0 * PI * (f0 * t + (f1 - f0) * t * t / (2.0 * t_total));
            let mut v = amp * phase.sin() as f32;
            if i < fade {
                v *= i as f32 / fade as f32;
            } else if i + fade > n {
                v *= (n - i) as f32 / fade as f32;
            }
            v
        })
        .collect()
}

pub fn sync_burst(speech: &[f32]) -> Vec<f32> {
    let frame = 480;
    let n = SYNC_BURST_SAMPLES.min(speech.len());
    if n == 0 {
        return Vec::new();
    }
    let dbs = frame_rms_db(speech, frame);
    let start = if dbs.is_empty() {
        0
    } else {
        let thr = percentile(&dbs, 0.95) - 6.0;
        dbs.iter().position(|&d| d >= thr).unwrap_or(0) * frame
    };
    let start = start.min(speech.len() - n);
    let mut burst = speech[start..start + n].to_vec();
    let level = rms(&burst).max(1e-9);
    let mut gain = db_to_lin(SYNC_BURST_DB) / level;
    let peak = burst.iter().fold(0.0_f32, |m, v| m.max(v.abs())).max(1e-9);
    if peak * gain > 0.9 {
        gain = 0.9 / peak;
    }
    let fade = 240.min(n / 2);
    for (i, v) in burst.iter_mut().enumerate() {
        *v *= gain;
        if i < fade {
            *v *= i as f32 / fade as f32;
        } else if i + fade >= n {
            *v *= (n - 1 - i) as f32 / fade as f32;
        }
    }
    burst
}

pub fn log_sweep(secs: f32, f0: f32, f1: f32, peak_db: f32) -> Vec<f32> {
    let n = (secs * RATE as f32) as usize;
    let (f0, f1, t_total) = (f64::from(f0), f64::from(f1), f64::from(secs));
    let k = (f1 / f0).ln();
    let amp = db_to_lin(peak_db);
    let fade = (0.01 * f64::from(RATE)) as usize;
    (0..n)
        .map(|i| {
            let t = i as f64 / f64::from(RATE);
            let phase = 2.0 * PI * f0 * t_total / k * ((t / t_total * k).exp() - 1.0);
            let mut v = amp * phase.sin() as f32;
            if i < fade {
                v *= i as f32 / fade as f32;
            } else if i + fade > n {
                v *= (n - i) as f32 / fade as f32;
            }
            v
        })
        .collect()
}

pub fn fan_noise(n: usize, rng: &mut Rng) -> Vec<f32> {
    let mut brown = vec![0.0_f32; n];
    let mut pink = vec![0.0_f32; n];
    let mut b = 0.0_f32;
    let (mut b0, mut b1, mut b2, mut b3, mut b4, mut b5, mut b6) =
        (0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32);
    for (br, pk) in brown.iter_mut().zip(pink.iter_mut()) {
        let w = rng.uniform();
        b = b * 0.998 + w * 0.05;
        *br = b;
        let w = rng.uniform();
        b0 = 0.99886 * b0 + w * 0.0555179;
        b1 = 0.99332 * b1 + w * 0.0750759;
        b2 = 0.96900 * b2 + w * 0.153_852;
        b3 = 0.86650 * b3 + w * 0.3104856;
        b4 = 0.55000 * b4 + w * 0.5329522;
        b5 = -0.7616 * b5 - w * 0.016_898;
        *pk = b0 + b1 + b2 + b3 + b4 + b5 + b6 + w * 0.5362;
        b6 = w * 0.115926;
    }
    let rb = rms(&brown).max(1e-9);
    let rp = rms(&pink).max(1e-9);
    let mut mix: Vec<f32> = brown
        .iter()
        .zip(pink.iter())
        .map(|(&a, &p)| 0.7 * a / rb + 0.3 * p / rp)
        .collect();
    let rm = rms(&mix).max(1e-9);
    for v in mix.iter_mut() {
        *v /= rm;
    }
    mix
}

fn frame_rms_db(x: &[f32], frame: usize) -> Vec<f32> {
    x.chunks_exact(frame)
        .map(|c| lin_to_db(rms(c)))
        .collect()
}

fn percentile(values: &[f32], p: f32) -> f32 {
    if values.is_empty() {
        return -240.0;
    }
    let mut v = values.to_vec();
    v.sort_by(|a, b| a.total_cmp(b));
    v[((p * v.len() as f32) as usize).min(v.len() - 1)]
}

pub fn prepare_speech(raw: &[f32], max_secs: f32) -> Result<Vec<f32>, String> {
    let frame = 480;
    let dbs = frame_rms_db(raw, frame);
    if dbs.is_empty() {
        return Err("speech file too short".to_string());
    }
    let thr = percentile(&dbs, 0.95) - 30.0;
    let first = dbs.iter().position(|&d| d >= thr).ok_or("no speech found")?;
    let last = dbs.iter().rposition(|&d| d >= thr).ok_or("no speech found")?;
    let max_frames = (max_secs * 100.0) as usize;
    let last = last.min(first + max_frames.saturating_sub(1));
    let trimmed = &raw[first * frame..(last + 1) * frame];
    let active_thr = percentile(&dbs, 0.95) - 25.0;
    let mut sum = 0.0_f64;
    let mut count = 0usize;
    for c in trimmed.chunks_exact(frame) {
        if lin_to_db(rms(c)) >= active_thr {
            sum += c.iter().map(|&v| f64::from(v) * f64::from(v)).sum::<f64>();
            count += frame;
        }
    }
    if count == 0 {
        return Err("no active speech frames".to_string());
    }
    let active_rms = (sum / count as f64).sqrt() as f32;
    let gain = db_to_lin(SPEECH_RMS_DB) / active_rms.max(1e-9);
    let mut out: Vec<f32> = trimmed.iter().map(|&v| v * gain).collect();
    let fade = 480.min(out.len() / 2);
    let n = out.len();
    for i in 0..fade {
        let g = i as f32 / fade as f32;
        out[i] *= g;
        out[n - 1 - i] *= g;
    }
    Ok(out)
}

pub fn extract_clicks(raw: &[f32], max_events: usize) -> Vec<Vec<f32>> {
    let frame = 480;
    let half = 720;
    let dbs = frame_rms_db(raw, frame);
    if dbs.is_empty() {
        return Vec::new();
    }
    let speech_thr_db = percentile(&dbs, 0.6);
    let abs_floor = db_to_lin(-60.0);
    let mut found: Vec<(usize, f32)> = Vec::new();
    for (fi, chunk) in raw.chunks_exact(frame).enumerate() {
        let r = rms(chunk);
        if lin_to_db(r) >= speech_thr_db {
            continue;
        }
        let (pos, peak) = chunk
            .iter()
            .enumerate()
            .fold((0usize, 0.0_f32), |acc, (i, &v)| {
                if v.abs() > acc.1 { (i, v.abs()) } else { acc }
            });
        if peak > 6.0 * (r + 1e-9) && peak > abs_floor {
            found.push((fi * frame + pos, peak));
        }
    }
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut chosen: Vec<(usize, f32)> = Vec::new();
    for cand in found {
        if chosen.iter().all(|c| c.0.abs_diff(cand.0) >= 2 * half) {
            chosen.push(cand);
        }
        if chosen.len() >= max_events {
            break;
        }
    }
    chosen.sort_by_key(|c| c.0);
    chosen
        .into_iter()
        .filter(|&(p, _)| p >= half && p + half <= raw.len())
        .map(|(p, _)| {
            let mut seg = raw[p - half..p + half].to_vec();
            let fade = 144;
            let n = seg.len();
            for i in 0..fade {
                let g = 0.5 - 0.5 * (PI as f32 * i as f32 / fade as f32).cos();
                seg[i] *= g;
                seg[n - 1 - i] *= g;
            }
            seg
        })
        .collect()
}

pub fn speech_gaps(speech: &[f32], min_spacing: usize) -> Vec<usize> {
    let frame = 480;
    let quiet = db_to_lin(-48.0);
    let mut centers = Vec::new();
    let mut run_start: Option<usize> = None;
    let frames = speech.len() / frame;
    let mut last_pick: Option<usize> = None;
    for fi in 0..=frames {
        let is_quiet = fi < frames && rms(&speech[fi * frame..(fi + 1) * frame]) < quiet;
        match (is_quiet, run_start) {
            (true, None) => run_start = Some(fi),
            (false, Some(s)) => {
                if fi - s >= 6 {
                    let center = (s + fi) * frame / 2;
                    if last_pick.is_none_or(|l| center >= l + min_spacing) {
                        centers.push(center);
                        last_pick = Some(center);
                    }
                }
                run_start = None;
            }
            _ => {}
        }
    }
    centers
}

struct Builder {
    samples: Vec<f32>,
    layout: Layout,
}

impl Builder {
    fn new() -> Self {
        Self {
            samples: Vec::new(),
            layout: Layout::default(),
        }
    }

    fn silence(&mut self, secs: f32) {
        let n = (secs * RATE as f32) as usize;
        self.samples.resize(self.samples.len() + n, 0.0);
    }

    fn add(&mut self, name: &str, data: &[f32]) {
        let start = self.samples.len();
        self.samples.extend_from_slice(data);
        self.layout.sections.push(Section {
            name: name.to_string(),
            start,
            end: self.samples.len(),
        });
    }

    fn mark(&mut self, name: &str, start: usize, end: usize) {
        self.layout.sections.push(Section {
            name: name.to_string(),
            start,
            end,
        });
    }

    fn gap(&mut self) {
        self.silence(1.0);
    }
}

pub struct GenOptions {
    pub speech: PathBuf,
    pub clicks: Vec<PathBuf>,
    pub out_dir: PathBuf,
    pub max_speech_secs: f32,
}

pub fn build(
    speech: &[f32],
    click_events: &[Vec<f32>],
    notes: &mut Vec<String>,
) -> (Vec<f32>, Layout) {
    let mut rng = Rng::new(0x5EED_1234_ABCD_0001);
    let mut b = Builder::new();
    let burst = sync_burst(speech);
    let sync_start = b.samples.len();
    b.add("sync_a", &burst);
    let pad = SYNC_SPACING_SAMPLES.saturating_sub(burst.len());
    let silent_end = b.samples.len() + pad;
    b.samples.resize(silent_end, 0.0);
    b.add("sync_b", &burst);
    let sync_end = b.samples.len();
    b.mark("sync", sync_start, sync_end);
    b.gap();
    b.add("silence", &vec![0.0; 3 * RATE as usize]);
    b.gap();
    b.add("speech", speech);
    b.gap();
    for level in STEP_LEVELS_DB {
        let gain = db_to_lin(level - SPEECH_RMS_DB);
        let scaled: Vec<f32> = speech.iter().map(|&v| v * gain).collect();
        b.add(&format!("step_{}", level as i32), &scaled);
        b.gap();
    }

    let lead = (NOISE_LEAD_SECS * RATE as f32) as usize;
    let bed = fan_noise(lead + speech.len(), &mut rng);
    for snr in SNR_LEVELS_DB {
        let noise_gain = db_to_lin(SPEECH_RMS_DB - snr);
        let start = b.samples.len();
        let mut section: Vec<f32> = bed.iter().map(|&v| v * noise_gain).collect();
        for (i, &s) in speech.iter().enumerate() {
            section[lead + i] += s;
        }
        b.samples.extend_from_slice(&section);
        b.mark(&format!("noise_snr{}", snr as i32), start, start + lead);
        b.mark(
            &format!("speech_snr{}", snr as i32),
            start + lead,
            start + section.len(),
        );
        b.gap();
    }

    if click_events.is_empty() {
        notes.push("no click events found, click sections skipped".to_string());
    } else {
        let spacing = (0.3 * RATE as f32) as usize;
        let alone_len = 4 * RATE as usize;
        let mut alone = vec![0.0_f32; alone_len];
        let mut pos = spacing / 2;
        let mut k = 0usize;
        while pos + 1440 <= alone_len {
            let ev = &click_events[k % click_events.len()];
            for (i, &v) in ev.iter().enumerate() {
                alone[pos + i] += v;
            }
            pos += spacing;
            k += 1;
        }
        b.add("clicks_alone", &alone);
        b.gap();

        let mut mixed = speech.to_vec();
        let gaps = speech_gaps(speech, (0.25 * RATE as f32) as usize);
        let mut placed: Vec<(usize, usize)> = Vec::new();
        for (k, &center) in gaps.iter().enumerate() {
            let ev = &click_events[k % click_events.len()];
            let start = center.saturating_sub(ev.len() / 2);
            if start + ev.len() > mixed.len() {
                continue;
            }
            for (i, &v) in ev.iter().enumerate() {
                mixed[start + i] += v;
            }
            placed.push((start, ev.len()));
        }
        if placed.is_empty() {
            notes.push("no word gaps found in speech, clicks_speech has no clicks".to_string());
        }
        let base = b.samples.len();
        b.add("clicks_speech", &mixed);
        for (k, &(start, len)) in placed.iter().enumerate() {
            b.mark(&format!("click_{k}"), base + start, base + start + len);
        }
        b.gap();
    }

    let burst_n = (GATE_BURST_SECS * RATE as f32) as usize;
    let mut windows: Vec<(usize, f32)> = Vec::new();
    let hop = 480;
    let mut i = 0;
    while i + burst_n <= speech.len() {
        windows.push((i, rms(&speech[i..i + burst_n])));
        i += hop;
    }
    windows.sort_by(|a, c| c.1.total_cmp(&a.1));
    let mut picks: Vec<usize> = Vec::new();
    for (s, _) in windows {
        if picks.iter().all(|&p| p.abs_diff(s) >= burst_n) {
            picks.push(s);
        }
        if picks.len() == 5 {
            break;
        }
    }
    picks.sort_unstable();
    if picks.is_empty() {
        notes.push("speech too short for gate bursts".to_string());
    } else {
        let gate_start = b.samples.len();
        for (k, &p) in picks.iter().enumerate() {
            b.silence(GATE_SILENCE_SECS);
            let start = b.samples.len();
            let mut burst = speech[p..p + burst_n].to_vec();
            let fade = 240.min(burst_n / 2);
            for j in 0..fade {
                let g = j as f32 / fade as f32;
                burst[j] *= g;
                burst[burst_n - 1 - j] *= g;
            }
            b.samples.extend_from_slice(&burst);
            b.mark(&format!("gate_burst_{}", k + 1), start, start + burst_n);
        }
        b.silence(GATE_SILENCE_SECS);
        let end = b.samples.len();
        b.mark("gate", gate_start, end);
        b.gap();
    }

    b.add("sweep", &log_sweep(8.0, 50.0, 16_000.0, -30.0));
    b.gap();
    (b.samples, b.layout)
}

pub fn run(opts: &GenOptions) -> Result<(), String> {
    let (rate, raw) = wav::read_mono(&opts.speech)?;
    let raw = wav::resample_linear(&raw, rate, RATE);
    let speech = prepare_speech(&raw, opts.max_speech_secs)?;
    let mut events: Vec<Vec<f32>> = Vec::new();
    for path in &opts.clicks {
        let (r, x) = wav::read_mono(path)?;
        let x = wav::resample_linear(&x, r, RATE);
        let found = extract_clicks(&x, 16);
        println!("clicks {}: {} events", path.display(), found.len());
        events.extend(found);
    }
    let mut notes = Vec::new();
    let (samples, layout) = build(&speech, &events, &mut notes);
    std::fs::create_dir_all(&opts.out_dir)
        .map_err(|e| format!("mkdir {}: {e}", opts.out_dir.display()))?;
    wav::write_mono_f32(&opts.out_dir.join("bench_input.wav"), &samples, RATE)?;
    std::fs::write(opts.out_dir.join("bench_layout.txt"), layout.to_text())
        .map_err(|e| format!("write layout: {e}"))?;
    println!(
        "speech: {:.2} s trimmed to loud part, active RMS {:.1} dBFS",
        speech.len() as f32 / RATE as f32,
        SPEECH_RMS_DB
    );
    for s in &layout.sections {
        if s.name.starts_with("click_") || s.name.starts_with("gate_burst_") {
            continue;
        }
        println!(
            "  {:<16} {:>9} .. {:>9}  ({:.2} s)",
            s.name,
            s.start,
            s.end,
            (s.end - s.start) as f32 / RATE as f32
        );
    }
    println!(
        "total: {:.1} s ({} samples)",
        samples.len() as f32 / RATE as f32,
        samples.len()
    );
    println!("note: the sweep is a pure tone, denoisers may suppress it (reported but not scored)");
    for n in notes {
        println!("note: {n}");
    }
    println!("wrote {}", opts.out_dir.join("bench_input.wav").display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_text_round_trip() {
        let layout = Layout {
            sections: vec![
                Section {
                    name: "sync".to_string(),
                    start: 0,
                    end: 24_000,
                },
                Section {
                    name: "step_-55".to_string(),
                    start: 100,
                    end: 9_999,
                },
            ],
        };
        let parsed = Layout::parse(&layout.to_text()).expect("parse");
        assert_eq!(parsed, layout);
        assert_eq!(parsed.get("sync").map(|s| s.end), Some(24_000));
        assert_eq!(parsed.with_prefix("step_").len(), 1);
    }

    #[test]
    fn layout_rejects_bad_lines() {
        assert!(Layout::parse("a 1").is_err());
        assert!(Layout::parse("a 5 2").is_err());
        assert!(Layout::parse("a x 2").is_err());
    }

    #[test]
    fn rng_is_deterministic_and_bounded() {
        let mut a = Rng::new(7);
        let mut b = Rng::new(7);
        for _ in 0..1000 {
            let x = a.uniform();
            assert_eq!(x, b.uniform());
            assert!((-1.0..=1.0).contains(&x));
        }
    }

    #[test]
    fn built_layout_is_ordered_and_inside_the_signal() {
        let mut rng = Rng::new(3);
        let speech: Vec<f32> = fan_noise(2 * RATE as usize, &mut rng)
            .iter()
            .map(|&v| v * db_to_lin(SPEECH_RMS_DB))
            .collect();
        let mut notes = Vec::new();
        let (samples, layout) = build(&speech, &[], &mut notes);
        assert!(layout.get("sync").is_some());
        let a = layout.get("sync_a").expect("sync_a");
        let b = layout.get("sync_b").expect("sync_b");
        assert_eq!(b.start - a.start, SYNC_SPACING_SAMPLES);
        assert_eq!(layout.get("sync").map(|s| (s.start, s.end)), Some((a.start, b.end)));
        assert!(layout.get("sweep").is_some());
        assert_eq!(layout.with_prefix("step_").len(), 5);
        assert_eq!(layout.with_prefix("speech_snr").len(), 3);
        for s in &layout.sections {
            assert!(s.end <= samples.len());
            assert!(s.start <= s.end);
        }
        let again = build(&speech, &[], &mut Vec::new());
        assert_eq!(again.0, samples);
    }

    #[test]
    fn speech_is_normalised_to_target_rms() {
        let mut rng = Rng::new(11);
        let raw: Vec<f32> = fan_noise(3 * RATE as usize, &mut rng)
            .iter()
            .map(|&v| v * 0.05)
            .collect();
        let speech = prepare_speech(&raw, 12.0).expect("speech");
        let db = lin_to_db(rms(&speech));
        assert!((db - SPEECH_RMS_DB).abs() < 1.0, "rms {db}");
    }
}
