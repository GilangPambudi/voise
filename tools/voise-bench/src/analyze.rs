use crate::generate::{Layout, RATE, Section, lin_to_db, rms, sync_chirp};
use crate::wav;
use std::f64::consts::PI;
use std::fmt::Write as _;
use std::path::Path;

pub const BANDS: [(f64, f64); 9] = [
    (63.0, 125.0),
    (125.0, 250.0),
    (250.0, 500.0),
    (500.0, 1000.0),
    (1000.0, 2000.0),
    (2000.0, 4000.0),
    (4000.0, 8000.0),
    (8000.0, 16000.0),
    (16000.0, 24000.0),
];

pub const DEFAULT_MAX_LAG_MS: f32 = 1500.0;
const FFT_N: usize = 2048;
const FRAME: usize = 480;
const POWER_FLOOR: f64 = 1e-10;
const GATE_CAP_MS: f64 = 1375.0;
const SCORE_TERM_CAP: f64 = 16.0;

pub const SCORE_DESCRIPTION: &str = "score = sum(w * min((d / scale)^2, 16)) / sum(w) over metrics with w > 0, d = Voise - Voicemod; lower is better. Weights (scale): speech RMS 3 (1.5 dB), speech peak 1 (2 dB), speech bands 1.5 each (2 dB), level steps gain 2 each (2 dB), noise-only level 1.5 each (3 dB), noise band reduction 0.4 each (4 dB), speech-in-noise level 1.5 each (2 dB), clicks mean change 2 (3 dB), clicks max change 1 (4 dB), gate open 1 (5 ms), gate release 1 (50 ms), gate chatter 1 (2 transitions/s), onset ramp 2 each (1.5 dB), long-pause onset ramp 2 each (1.5 dB); sweep bands not scored (Voicemod removes pure tones) and latency not scored";
const SYNC_MIN_CONFIDENCE: f64 = 0.2;
const SYNC_CHECK_TOLERANCE_MS: f64 = 2.0;
const SYNC_CHECK_SEARCH: usize = 480;
const CHATTER_MAX_FRAMES: usize = 12;
const CHATTER_DROP_DB: f64 = 20.0;
const ONSET_BELOW_DB: f64 = 15.0;
const ONSET_QUIET_FRAMES: usize = 25;
const ONSET_MIN_PHRASE_FRAMES: usize = 100;
const ONSET_WINDOWS: [(usize, usize); 3] = [(0, 2400), (2400, 7200), (7200, 19_200)];
const ONSET_STEADY: (usize, usize) = (19_200, 48_000);
const ONSET_LONG_STEADY: (usize, usize) = (48_000, 96_000);
const ONSET_LONG_STEADY_FRAMES: usize = 200;
const ONSET_LONG_QUIET_FRAMES: usize = 80;
const ONSET_PRE_CAP_FRAMES: usize = 200;

#[derive(Debug, Clone)]
pub struct Metric {
    pub group: &'static str,
    pub key: String,
    pub unit: &'static str,
    pub value: f64,
    pub weight: f64,
    pub scale: f64,
}

struct Sink(Vec<Metric>);

impl Sink {
    fn add(
        &mut self,
        group: &'static str,
        key: impl Into<String>,
        unit: &'static str,
        value: f64,
        weight: f64,
        scale: f64,
    ) {
        self.0.push(Metric {
            group,
            key: key.into(),
            unit,
            value,
            weight,
            scale,
        });
    }
}

fn fft_in_place(re: &mut [f64], im: &mut [f64], inverse: bool) {
    let n = re.len();
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = 2.0 * PI / len as f64 * if inverse { 1.0 } else { -1.0 };
        let (wr, wi) = (ang.cos(), ang.sin());
        let mut start = 0;
        while start < n {
            let (mut cr, mut ci) = (1.0_f64, 0.0_f64);
            for k in 0..len / 2 {
                let a = start + k;
                let b = a + len / 2;
                let tr = re[b] * cr - im[b] * ci;
                let ti = re[b] * ci + im[b] * cr;
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let ncr = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = ncr;
            }
            start += len;
        }
        len <<= 1;
    }
    if inverse {
        let scale = 1.0 / n as f64;
        for v in re.iter_mut() {
            *v *= scale;
        }
        for v in im.iter_mut() {
            *v *= scale;
        }
    }
}

pub fn band_power_db(x: &[f32], starts: &[usize]) -> Option<[f64; 9]> {
    let window: Vec<f64> = (0..FFT_N)
        .map(|i| 0.5 - 0.5 * (2.0 * PI * i as f64 / (FFT_N - 1) as f64).cos())
        .collect();
    let mut acc = [0.0_f64; 9];
    let mut count = 0usize;
    let mut re = vec![0.0_f64; FFT_N];
    let mut im = vec![0.0_f64; FFT_N];
    for &s in starts {
        if s + FFT_N > x.len() {
            continue;
        }
        for i in 0..FFT_N {
            re[i] = f64::from(x[s + i]) * window[i];
            im[i] = 0.0;
        }
        fft_in_place(&mut re, &mut im, false);
        for (bi, &(lo, hi)) in BANDS.iter().enumerate() {
            let k0 = (lo * FFT_N as f64 / f64::from(RATE)) as usize;
            let k1 = ((hi * FFT_N as f64 / f64::from(RATE)) as usize).min(FFT_N / 2);
            let p: f64 = re[k0..k1]
                .iter()
                .zip(im[k0..k1].iter())
                .map(|(r, i)| r * r + i * i)
                .sum();
            acc[bi] += p;
        }
        count += 1;
    }
    if count == 0 {
        return None;
    }
    let mut out = [0.0_f64; 9];
    for (o, a) in out.iter_mut().zip(acc.iter()) {
        *o = 10.0 * (a / count as f64).max(POWER_FLOOR).log10();
    }
    Some(out)
}

fn percentile(values: &[f64], p: f64) -> f64 {
    let mut v = values.to_vec();
    v.sort_by(|a, b| a.total_cmp(b));
    v[((p * v.len() as f64) as usize).min(v.len() - 1)]
}

fn frame_db(x: &[f32], start: usize) -> f64 {
    f64::from(lin_to_db(rms(&x[start..start + FRAME])))
}

pub fn speech_frames(x: &[f32], sec: &Section) -> Vec<usize> {
    let end = sec.end.min(x.len());
    let mut starts = Vec::new();
    let mut s = sec.start;
    while s + FRAME <= end {
        starts.push(s);
        s += FRAME;
    }
    if starts.is_empty() {
        return starts;
    }
    let dbs: Vec<f64> = starts.iter().map(|&s| frame_db(x, s)).collect();
    let thr = percentile(&dbs, 0.95) - 20.0;
    starts
        .into_iter()
        .zip(dbs)
        .filter(|&(_, d)| d >= thr)
        .map(|(s, _)| s)
        .collect()
}

fn rms_db_over(x: &[f32], starts: &[usize]) -> f64 {
    let mut sum = 0.0_f64;
    let mut n = 0usize;
    for &s in starts {
        if s + FRAME > x.len() {
            continue;
        }
        sum += x[s..s + FRAME]
            .iter()
            .map(|&v| f64::from(v) * f64::from(v))
            .sum::<f64>();
        n += FRAME;
    }
    if n == 0 {
        return f64::NAN;
    }
    f64::from(lin_to_db((sum / n as f64).sqrt() as f32))
}

fn rms_db_range(x: &[f32], start: usize, end: usize) -> f64 {
    let end = end.min(x.len());
    if start >= end {
        return f64::NAN;
    }
    f64::from(lin_to_db(rms(&x[start..end])))
}

fn peak_range(x: &[f32], start: usize, end: usize) -> f32 {
    let end = end.min(x.len());
    if start >= end {
        return 0.0;
    }
    x[start..end].iter().fold(0.0_f32, |m, v| m.max(v.abs()))
}

fn strided(starts: &[usize]) -> Vec<usize> {
    starts.iter().copied().step_by(2).collect()
}

fn envelope_db(x: &[f32], start: usize, end: usize) -> Vec<(usize, f64)> {
    let win = 96usize;
    let hop = 48usize;
    let end = end.min(x.len());
    let mut out = Vec::new();
    let mut s = start;
    while s + win <= end {
        out.push((s + win / 2, f64::from(lin_to_db(rms(&x[s..s + win])))));
        s += hop;
    }
    out
}

fn click_events_from_signal(x: &[f32], sec: &Section) -> Vec<(usize, usize)> {
    let end = sec.end.min(x.len());
    let mut events: Vec<(usize, usize)> = Vec::new();
    let mut s = sec.start;
    while s + FRAME <= end {
        if peak_range(x, s, s + FRAME) > 1e-6 {
            let extend = events.last().is_some_and(|l| s <= l.1 + 2 * FRAME);
            if extend {
                if let Some(last) = events.last_mut() {
                    last.1 = s + FRAME;
                }
            } else {
                events.push((s, s + FRAME));
            }
        }
        s += FRAME;
    }
    events
}

fn click_stats(
    input: &[f32],
    out: &[f32],
    events: &[(usize, usize)],
) -> Option<(f64, f64)> {
    let mut changes = Vec::new();
    for &(s, e) in events {
        let pin = peak_range(input, s, e);
        let pout = peak_range(out, s.saturating_sub(FRAME), e + FRAME);
        if pin > 1e-6 {
            changes.push(f64::from(lin_to_db(pout)) - f64::from(lin_to_db(pin)));
        }
    }
    if changes.is_empty() {
        return None;
    }
    let mean = changes.iter().sum::<f64>() / changes.len() as f64;
    let max = changes.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Some((mean, max))
}

fn gate_stats(x: &[f32], burst: &Section) -> Option<(f64, f64)> {
    let pre = 4800usize;
    let post = 66_000usize;
    let from = burst.start.saturating_sub(pre);
    let env = envelope_db(x, from, burst.end + post);
    let level = env
        .iter()
        .filter(|&&(t, _)| t >= burst.start && t <= burst.end + 2400)
        .map(|&(_, d)| d)
        .fold(f64::NEG_INFINITY, f64::max);
    if !level.is_finite() || level < -100.0 {
        return None;
    }
    let open = env
        .iter()
        .find(|&&(t, d)| t >= burst.start.saturating_sub(pre) && t <= burst.end && d >= level - 6.0)
        .map(|&(t, _)| (t as f64 - burst.start as f64) / 48.0)?;
    let release = env
        .iter()
        .find(|&&(t, d)| t >= burst.end && d <= level - 20.0)
        .map(|&(t, _)| (t as f64 - burst.end as f64) / 48.0)
        .unwrap_or(GATE_CAP_MS);
    Some((open, release))
}

fn chatter_events(dbs: &[f64], threshold: f64, max_frames: usize) -> usize {
    let mut events = 0usize;
    let mut down_at: Option<usize> = None;
    let mut above = dbs.first().is_some_and(|&d| d >= threshold);
    for (i, &d) in dbs.iter().enumerate() {
        let now_above = d >= threshold;
        if above && !now_above {
            down_at = Some(i);
        } else if !above
            && now_above
            && let Some(at) = down_at.take()
            && i - at <= max_frames
        {
            events += 1;
        }
        above = now_above;
    }
    events
}

fn chatter_rate(x: &[f32], layout: &Layout) -> Option<f64> {
    let mut events = 0usize;
    let mut frames_total = 0usize;
    for sec in layout.with_prefix("speech") {
        let end = sec.end.min(x.len());
        let mut dbs = Vec::new();
        let mut s = sec.start;
        while s + FRAME <= end {
            dbs.push(frame_db(x, s));
            s += FRAME;
        }
        if dbs.len() < 10 {
            continue;
        }
        let level = percentile(&dbs, 0.9);
        events += chatter_events(&dbs, level - CHATTER_DROP_DB, CHATTER_MAX_FRAMES);
        frames_total += dbs.len();
    }
    if frames_total == 0 {
        return None;
    }
    Some(events as f64 / (frames_total as f64 * FRAME as f64 / f64::from(RATE)))
}

struct Onset {
    pos: usize,
    short: bool,
    long: bool,
    phrase_frames: usize,
}

fn quiet_frames_before(x: &[f32], start: usize, thr: f64) -> usize {
    let mut count = 0usize;
    let mut e = start.min(x.len());
    while count < ONSET_PRE_CAP_FRAMES && e >= FRAME && frame_db(x, e - FRAME) < thr {
        count += 1;
        e -= FRAME;
    }
    count
}

fn onset_positions(x: &[f32], sec: &Section) -> Vec<Onset> {
    let end = sec.end.min(x.len());
    let mut dbs = Vec::new();
    let mut s = sec.start;
    while s + FRAME <= end {
        dbs.push(frame_db(x, s));
        s += FRAME;
    }
    let n = dbs.len();
    if n < ONSET_MIN_PHRASE_FRAMES {
        return Vec::new();
    }
    let thr = percentile(&dbs, 0.95) - ONSET_BELOW_DB;
    let pre_quiet = quiet_frames_before(x, sec.start, thr);
    let mut positions = Vec::new();
    let mut quiet_run = 0usize;
    for (i, &db) in dbs.iter().enumerate() {
        if db < thr {
            quiet_run += 1;
            continue;
        }
        let total_quiet = quiet_run + if quiet_run == i { pre_quiet } else { 0 };
        let short = quiet_run >= ONSET_QUIET_FRAMES;
        let long = total_quiet >= ONSET_LONG_QUIET_FRAMES;
        if short || long {
            let mut phrase_end = n;
            let mut run = 0usize;
            for (k, &d) in dbs.iter().enumerate().skip(i + 1) {
                if d < thr {
                    run += 1;
                    if run >= ONSET_QUIET_FRAMES {
                        phrase_end = k + 1 - run;
                        break;
                    }
                } else {
                    run = 0;
                }
            }
            if phrase_end - i >= ONSET_MIN_PHRASE_FRAMES {
                positions.push(Onset {
                    pos: sec.start + i * FRAME,
                    short,
                    long,
                    phrase_frames: phrase_end - i,
                });
            }
        }
        quiet_run = 0;
    }
    positions
}

fn all_onsets(input: &[f32], layout: &Layout) -> Vec<Onset> {
    let mut positions = Vec::new();
    for sec in &layout.sections {
        if sec.name.starts_with("speech")
            || sec.name.starts_with("step_")
            || sec.name.starts_with("clicks_speech")
        {
            positions.extend(onset_positions(input, sec));
        }
    }
    positions
}

fn onset_ratio_db(input: &[f32], out: &[f32], p: usize, (a, b): (usize, usize)) -> f64 {
    rms_db_range(out, p + a, p + b) - rms_db_range(input, p + a, p + b)
}

fn mean_finite(sums: &[f64], counts: &[usize]) -> Vec<f64> {
    sums.iter()
        .zip(counts.iter())
        .map(|(&s, &c)| if c > 0 { s / c as f64 } else { f64::NAN })
        .collect()
}

fn onset_ramp(input: &[f32], out: &[f32], layout: &Layout) -> Option<(usize, [f64; 3])> {
    let positions: Vec<Onset> = all_onsets(input, layout)
        .into_iter()
        .filter(|o| o.short)
        .collect();
    if positions.is_empty() {
        return None;
    }
    let mut sums = [0.0_f64; 3];
    let mut used = 0usize;
    for o in &positions {
        let steady = onset_ratio_db(input, out, o.pos, ONSET_STEADY);
        let rel: Vec<f64> = ONSET_WINDOWS
            .iter()
            .map(|&w| onset_ratio_db(input, out, o.pos, w) - steady)
            .collect();
        if rel.iter().all(|v| v.is_finite()) {
            for (s, v) in sums.iter_mut().zip(rel.iter()) {
                *s += v;
            }
            used += 1;
        }
    }
    let mean = if used > 0 {
        sums.map(|s| s / used as f64)
    } else {
        [f64::NAN; 3]
    };
    Some((positions.len(), mean))
}

fn onset_long_ramp(input: &[f32], out: &[f32], layout: &Layout) -> Option<(usize, [f64; 4])> {
    let positions: Vec<Onset> = all_onsets(input, layout)
        .into_iter()
        .filter(|o| o.long)
        .collect();
    if positions.is_empty() {
        return None;
    }
    let mut sums = [0.0_f64; 4];
    let mut counts = [0usize; 4];
    for o in &positions {
        let steady = onset_ratio_db(input, out, o.pos, ONSET_STEADY);
        let mut values = [f64::NAN; 4];
        for (v, &w) in values.iter_mut().zip(ONSET_WINDOWS.iter()) {
            *v = onset_ratio_db(input, out, o.pos, w) - steady;
        }
        if o.phrase_frames >= ONSET_LONG_STEADY_FRAMES {
            values[3] = steady - onset_ratio_db(input, out, o.pos, ONSET_LONG_STEADY);
        }
        for ((sum, count), value) in sums.iter_mut().zip(counts.iter_mut()).zip(values.iter()) {
            if value.is_finite() {
                *sum += value;
                *count += 1;
            }
        }
    }
    let mean = mean_finite(&sums, &counts);
    Some((positions.len(), [mean[0], mean[1], mean[2], mean[3]]))
}

fn third_octave_centers() -> Vec<f64> {
    (-13..=12)
        .map(|k| 1000.0 * 2.0_f64.powf(f64::from(k) / 3.0))
        .filter(|&f| (50.0..=16_000.0).contains(&f))
        .collect()
}

fn sweep_response(input: &[f32], out: &[f32], sec: &Section) -> Vec<(f64, f64)> {
    let total = (sec.end - sec.start) as f64 / f64::from(RATE);
    let (f0, f1) = (50.0_f64, 16_000.0_f64);
    let k = (f1 / f0).ln();
    let time_of = |f: f64| total * (f / f0).ln() / k;
    let mut result = Vec::new();
    for fc in third_octave_centers() {
        let lo = fc / 2.0_f64.powf(1.0 / 6.0);
        let hi = fc * 2.0_f64.powf(1.0 / 6.0);
        let t0 = time_of(lo.max(f0));
        let t1 = time_of(hi.min(f1));
        if t1 <= t0 {
            continue;
        }
        let s = sec.start + (t0 * f64::from(RATE)) as usize;
        let e = sec.start + (t1 * f64::from(RATE)) as usize;
        let rin = rms_db_range(input, s, e);
        let rout = rms_db_range(out, s, e);
        if rin.is_finite() && rout.is_finite() {
            result.push((fc, rout - rin));
        }
    }
    result
}

fn band_key(i: usize) -> String {
    let (lo, hi) = BANDS[i];
    format!("{}_{}", lo as u32, hi as u32)
}

pub fn measure(input: &[f32], layout: &Layout, out: &[f32]) -> Vec<Metric> {
    let mut m = Sink(Vec::new());

    if let Some(sec) = layout.get("speech") {
        let frames = speech_frames(input, sec);
        m.add(
            "speech",
            "speech_rms",
            "dBFS",
            rms_db_over(out, &frames),
            3.0,
            1.5,
        );
        m.add(
            "speech",
            "speech_peak",
            "dBFS",
            f64::from(lin_to_db(peak_range(out, sec.start, sec.end))),
            1.0,
            2.0,
        );
        let sub = strided(&frames);
        if let (Some(bi), Some(bo)) = (band_power_db(input, &sub), band_power_db(out, &sub)) {
            for i in 0..BANDS.len() {
                m.add(
                    "bands",
                    format!("band_{}", band_key(i)),
                    "dB",
                    bo[i] - bi[i],
                    1.5,
                    2.0,
                );
            }
        }
    }

    for sec in layout.with_prefix("step_") {
        let frames = speech_frames(input, sec);
        let level_in = rms_db_over(input, &frames);
        let level_out = rms_db_over(out, &frames);
        m.add(
            "steps",
            format!("{}_out", sec.name),
            "dBFS",
            level_out,
            0.0,
            1.0,
        );
        m.add(
            "steps",
            format!("{}_gain", sec.name),
            "dB",
            level_out - level_in,
            2.0,
            2.0,
        );
    }

    for sec in layout.with_prefix("noise_snr") {
        let tag = &sec.name["noise_snr".len()..];
        let w1 = sec.end;
        let w0 = sec.end.saturating_sub(RATE as usize).max(sec.start);
        let level_in = rms_db_range(input, w0, w1);
        let level_out = rms_db_range(out, w0, w1);
        m.add(
            "noise",
            format!("snr{tag}_noise_out"),
            "dBFS",
            level_out,
            1.5,
            3.0,
        );
        m.add(
            "noise",
            format!("snr{tag}_noise_reduction"),
            "dB",
            level_out - level_in,
            0.0,
            1.0,
        );
        let starts: Vec<usize> = (w0..w1.saturating_sub(FFT_N)).step_by(960).collect();
        if let (Some(bi), Some(bo)) = (band_power_db(input, &starts), band_power_db(out, &starts))
        {
            for i in 0..BANDS.len() {
                m.add(
                    "noise",
                    format!("snr{tag}_band_{}", band_key(i)),
                    "dB",
                    bo[i] - bi[i],
                    0.4,
                    4.0,
                );
            }
        }
    }

    if let Some(clean) = layout.get("speech") {
        let clean_frames = speech_frames(input, clean);
        for sec in layout.with_prefix("speech_snr") {
            let tag = &sec.name["speech_snr".len()..];
            let starts: Vec<usize> = clean_frames
                .iter()
                .map(|&s| s - clean.start + sec.start)
                .filter(|&s| s + FRAME <= sec.end)
                .collect();
            m.add(
                "noise",
                format!("snr{tag}_speech_out"),
                "dBFS",
                rms_db_over(out, &starts),
                1.5,
                2.0,
            );
        }
    }

    if let Some(sec) = layout.get("clicks_alone") {
        let events = click_events_from_signal(input, sec);
        if let Some((mean, max)) = click_stats(input, out, &events) {
            m.add("clicks", "alone_mean_change", "dB", mean, 2.0, 3.0);
            m.add("clicks", "alone_max_change", "dB", max, 1.0, 4.0);
        }
    }
    let speech_clicks: Vec<(usize, usize)> = layout
        .with_prefix("click_")
        .iter()
        .map(|s| (s.start, s.end))
        .collect();
    if let Some((mean, max)) = click_stats(input, out, &speech_clicks) {
        m.add("clicks", "speech_mean_change", "dB", mean, 2.0, 3.0);
        m.add("clicks", "speech_max_change", "dB", max, 1.0, 4.0);
    }

    let stats: Vec<(f64, f64)> = layout
        .with_prefix("gate_burst_")
        .iter()
        .filter_map(|b| gate_stats(out, b))
        .collect();
    if !stats.is_empty() {
        let n = stats.len() as f64;
        m.add(
            "gate",
            "gate_open_delay",
            "ms",
            stats.iter().map(|s| s.0).sum::<f64>() / n,
            1.0,
            5.0,
        );
        m.add(
            "gate",
            "gate_release_20db",
            "ms",
            stats.iter().map(|s| s.1).sum::<f64>() / n,
            1.0,
            50.0,
        );
    }

    if let Some(rate) = chatter_rate(out, layout) {
        m.add("gate", "gate_chatter", "per s", rate, 1.0, 2.0);
    }

    if let Some((count, ramp)) = onset_ramp(input, out, layout) {
        for (key, value) in ["onset_0_50", "onset_50_150", "onset_150_400"]
            .into_iter()
            .zip(ramp)
        {
            m.add("onset", key, "dB", value, 2.0, 1.5);
        }
        m.add("onset", "onset_count", "count", count as f64, 0.0, 1.0);
    }

    if let Some((count, ramp)) = onset_long_ramp(input, out, layout) {
        for (key, value) in [
            "onset_long_0_50",
            "onset_long_50_150",
            "onset_long_150_400",
            "onset_long_400_1000_vs_1000_2000",
        ]
        .into_iter()
        .zip(ramp)
        {
            m.add("onset_long", key, "dB", value, 2.0, 1.5);
        }
        m.add("onset_long", "onset_long_count", "count", count as f64, 0.0, 1.0);
    }

    if let Some(sec) = layout.get("sweep") {
        for (fc, db) in sweep_response(input, out, sec) {
            m.add(
                "sweep",
                format!("sweep_{}Hz", fc.round() as u32),
                "dB",
                db,
                0.0,
                3.0,
            );
        }
    }
    m.0
}

pub fn distance(a: &[Metric], b: &[Metric]) -> f64 {
    let mut total = 0.0;
    let mut weights = 0.0;
    for (x, y) in a.iter().zip(b.iter()) {
        if x.weight <= 0.0 || !x.value.is_finite() || !y.value.is_finite() {
            continue;
        }
        let d = (x.value - y.value) / x.scale;
        total += x.weight * (d * d).min(SCORE_TERM_CAP);
        weights += x.weight;
    }
    if weights > 0.0 { total / weights } else { f64::NAN }
}

pub fn shift_to_input(out: &[f32], lag: usize, len: usize) -> Vec<f32> {
    (0..len)
        .map(|i| out.get(i + lag).copied().unwrap_or(0.0))
        .collect()
}

#[derive(Debug, Clone, Copy)]
pub struct Alignment {
    pub lag_samples: usize,
    pub confidence: f64,
    pub method: &'static str,
    pub marker_error_ms: Option<f64>,
}

impl Alignment {
    pub fn lag_ms(&self) -> f64 {
        self.lag_samples as f64 * 1000.0 / f64::from(RATE)
    }
}

fn template_search(
    out: &[f32],
    template: &[f32],
    lo: usize,
    hi: usize,
) -> Option<(usize, f64)> {
    let t_len = template.len();
    let seg_start = lo.min(out.len());
    let seg_end = hi.saturating_add(t_len).min(out.len());
    if t_len == 0 || seg_end <= seg_start {
        return None;
    }
    let out = &out[seg_start..seg_end];
    let seg_len = out.len();
    if seg_len < t_len + 1 {
        return None;
    }
    let n = seg_len.next_power_of_two();
    let mut xr = vec![0.0_f64; n];
    let mut xi = vec![0.0_f64; n];
    for (i, &v) in out.iter().enumerate() {
        xr[i] = f64::from(v);
    }
    let mut tr = vec![0.0_f64; n];
    let mut ti = vec![0.0_f64; n];
    for (i, &v) in template.iter().enumerate() {
        tr[i] = f64::from(v);
    }
    fft_in_place(&mut xr, &mut xi, false);
    fft_in_place(&mut tr, &mut ti, false);
    for (((xre, xim), tre), tim) in xr
        .iter_mut()
        .zip(xi.iter_mut())
        .zip(tr.iter())
        .zip(ti.iter())
    {
        let (a, b, c, d) = (*xre, *xim, *tre, -*tim);
        *xre = a * c - b * d;
        *xim = a * d + b * c;
    }
    fft_in_place(&mut xr, &mut xi, true);

    let t_energy: f64 = template.iter().map(|&v| f64::from(v) * f64::from(v)).sum();
    let mut prefix = vec![0.0_f64; seg_len + 1];
    for (i, &v) in out[..seg_len].iter().enumerate() {
        prefix[i + 1] = prefix[i] + f64::from(v) * f64::from(v);
    }
    let mut best = (0usize, f64::NEG_INFINITY);
    let last = seg_len - t_len;
    for lag in 0..=last {
        let e = prefix[lag + t_len] - prefix[lag];
        let denom = (e * t_energy).sqrt();
        if denom < 1e-12 {
            continue;
        }
        let ncc = xr[lag] / denom;
        if ncc > best.1 {
            best = (lag, ncc);
        }
    }
    best.1.is_finite().then_some((seg_start + best.0, best.1))
}

fn speech_sync_align(
    input: &[f32],
    marker_a: &Section,
    marker_b: Option<&Section>,
    out: &[f32],
    max_lag: usize,
) -> Option<Alignment> {
    let template = input.get(marker_a.start..marker_a.end)?;
    if template.len() < FRAME {
        return None;
    }
    let (p1, confidence) = template_search(
        out,
        template,
        marker_a.start,
        marker_a.start.saturating_add(max_lag),
    )?;
    if confidence < SYNC_MIN_CONFIDENCE {
        return None;
    }
    let mut marker_error_ms = None;
    let mut method = "speech sync";
    if let Some(b) = marker_b {
        let spacing = b.start.checked_sub(marker_a.start)?;
        let expected = p1 + spacing;
        let (p2, c2) = template_search(
            out,
            template,
            expected.saturating_sub(SYNC_CHECK_SEARCH),
            expected + SYNC_CHECK_SEARCH,
        )?;
        let err_ms = (p2 as f64 - expected as f64) * 1000.0 / f64::from(RATE);
        if c2 < SYNC_MIN_CONFIDENCE || err_ms.abs() > SYNC_CHECK_TOLERANCE_MS {
            return None;
        }
        marker_error_ms = Some(err_ms);
        method = "speech sync, second marker verified";
    }
    Some(Alignment {
        lag_samples: p1 - marker_a.start,
        confidence,
        method,
        marker_error_ms,
    })
}

fn envelope_peaks(x: &[f32], limit: usize) -> Vec<f64> {
    x[..x.len().min(limit)]
        .chunks(48)
        .map(|c| f64::from(c.iter().fold(0.0_f32, |m, v| m.max(v.abs()))))
        .collect()
}

fn envelope_align(input: &[f32], out: &[f32], max_lag: usize) -> (usize, f64) {
    let limit = 60 * RATE as usize;
    let ei = envelope_peaks(input, limit);
    let eo = envelope_peaks(out, limit + max_lag);
    let m = ei.len();
    if m == 0 || eo.is_empty() {
        return (0, 0.0);
    }
    let mi = ei.iter().sum::<f64>() / m as f64;
    let norm_i = ei.iter().map(|v| (v - mi) * (v - mi)).sum::<f64>().sqrt();
    let mut best = (0usize, f64::NEG_INFINITY);
    for lag in 0..=(max_lag / 48) {
        let n = m.min(eo.len().saturating_sub(lag));
        if n < m / 2 {
            break;
        }
        let seg = &eo[lag..lag + n];
        let mo = seg.iter().sum::<f64>() / n as f64;
        let mut dot = 0.0;
        let mut norm_o = 0.0;
        for (&a, &b) in ei.iter().zip(seg.iter()) {
            dot += (a - mi) * (b - mo);
            norm_o += (b - mo) * (b - mo);
        }
        let denom = norm_i * norm_o.sqrt();
        if denom > 1e-12 && dot / denom > best.1 {
            best = (lag, dot / denom);
        }
    }
    if best.1.is_finite() {
        (best.0 * 48, best.1)
    } else {
        (0, 0.0)
    }
}

pub fn align(input: &[f32], layout: &Layout, out: &[f32], max_lag_ms: f32) -> Alignment {
    let max_lag = (max_lag_ms * RATE as f32 / 1000.0) as usize;
    let fallback_method;
    if let Some(marker_a) = layout.get("sync_a") {
        if let Some(found) =
            speech_sync_align(input, marker_a, layout.get("sync_b"), out, max_lag)
        {
            return found;
        }
        fallback_method = "envelope fallback (speech sync not found or failed its check)";
    } else {
        let chirp = sync_chirp();
        if let Some((lag, conf)) = template_search(out, &chirp, 0, max_lag)
            && conf >= SYNC_MIN_CONFIDENCE
        {
            return Alignment {
                lag_samples: lag,
                confidence: conf,
                method: "sync chirp",
                marker_error_ms: None,
            };
        }
        fallback_method = "envelope fallback (chirp not found)";
    }
    let (lag, conf) = envelope_align(input, out, max_lag);
    Alignment {
        lag_samples: lag,
        confidence: conf,
        method: fallback_method,
        marker_error_ms: None,
    }
}

fn fmt_value(v: f64) -> String {
    if v.is_finite() {
        format!("{v:.1}")
    } else {
        "n/a".to_string()
    }
}

fn fmt_diff(v: f64) -> String {
    if v.is_finite() {
        format!("{v:+.1}")
    } else {
        "n/a".to_string()
    }
}

fn group_title(group: &str) -> &'static str {
    match group {
        "speech" => "Speech (clean section)",
        "bands" => "Speech band levels relative to input (dB)",
        "steps" => "Static level curve (level steps, active speech frames)",
        "noise" => "Speech plus fan noise",
        "clicks" => "Clicks (peak change versus input)",
        "gate" => "Gate timing (5 bursts averaged) and chatter (open/close transitions per second in speech sections)",
        "onset" => "Phrase onset ramp (output-to-input level after each onset minus the 400-1000 ms level, dB; negative = fade-in)",
        "onset_long" => "Long-pause onset ramp (phrase after >= 800 ms quiet, including section starts; same windows, last row is the 400-1000 ms level minus the 1000-2000 ms level, negative = slow fade-in)",
        "sweep" => "Sine sweep magnitude response (1/3 octave), not scored: Voicemod removes pure tones",
        _ => "Other",
    }
}

pub struct Inputs<'a> {
    pub input: &'a [f32],
    pub layout: &'a Layout,
    pub voise: &'a [f32],
    pub voicemod: &'a [f32],
    pub max_lag_ms: f32,
}

pub struct Report {
    pub markdown: String,
    pub score: f64,
}

pub fn build_report(inp: &Inputs) -> Report {
    let a_voise = align(inp.input, inp.layout, inp.voise, inp.max_lag_ms);
    let a_vm = align(inp.input, inp.layout, inp.voicemod, inp.max_lag_ms);
    let voise = shift_to_input(inp.voise, a_voise.lag_samples, inp.input.len());
    let vm = shift_to_input(inp.voicemod, a_vm.lag_samples, inp.input.len());

    let m_in = measure(inp.input, inp.layout, inp.input);
    let m_voise = measure(inp.input, inp.layout, &voise);
    let m_vm = measure(inp.input, inp.layout, &vm);
    let score = distance(&m_voise, &m_vm);

    let mut md = String::new();
    let _ = writeln!(md, "# Voise versus Voicemod Clean Mic\n");
    let _ = writeln!(md, "{SCORE_DESCRIPTION}\n");
    let _ = writeln!(md, "Total score: **{}**\n", fmt_value_prec(score));
    let _ = writeln!(md, "## Alignment and latency\n");
    let _ = writeln!(md, "| signal | lag ms | confidence | second marker error ms | method |");
    let _ = writeln!(md, "| --- | --- | --- | --- | --- |");
    for (name, a) in [("Voise", a_voise), ("Voicemod", a_vm)] {
        let marker = a
            .marker_error_ms
            .map_or_else(|| "n/a".to_string(), |e| format!("{e:+.2}"));
        let _ = writeln!(
            md,
            "| {name} | {:.1} | {:.2} | {marker} | {} |",
            a.lag_ms(),
            a.confidence,
            a.method
        );
    }
    let _ = writeln!(
        md,
        "\nVoicemod lag includes the playrec capture start offset and device buffers, so it is not comparable with the offline Voise lag; only the aligned content is compared.\n"
    );

    let mut groups: Vec<&'static str> = Vec::new();
    for m in &m_in {
        if !groups.contains(&m.group) {
            groups.push(m.group);
        }
    }
    for g in groups {
        let _ = writeln!(md, "## {}\n", group_title(g));
        let _ = writeln!(md, "| metric | unit | input | Voise | Voicemod | Voise - Voicemod |");
        let _ = writeln!(md, "| --- | --- | --- | --- | --- | --- |");
        for i in 0..m_in.len() {
            if m_in[i].group != g {
                continue;
            }
            let get = |v: &[Metric]| v.get(i).map_or(f64::NAN, |m| m.value);
            let (a, b, c) = (get(&m_in), get(&m_voise), get(&m_vm));
            let _ = writeln!(
                md,
                "| {} | {} | {} | {} | {} | {} |",
                m_in[i].key,
                m_in[i].unit,
                fmt_value(a),
                fmt_value(b),
                fmt_value(c),
                fmt_diff(b - c)
            );
        }
        let _ = writeln!(md);
    }

    let _ = writeln!(md, "## Distance (Voise minus Voicemod)\n");
    let _ = writeln!(md, "| metric | unit | difference | weight | scale | weighted term |");
    let _ = writeln!(md, "| --- | --- | --- | --- | --- | --- |");
    for (x, y) in m_voise.iter().zip(m_vm.iter()) {
        if x.weight <= 0.0 {
            continue;
        }
        let d = x.value - y.value;
        let term = if d.is_finite() {
            x.weight * ((d / x.scale).powi(2)).min(SCORE_TERM_CAP)
        } else {
            f64::NAN
        };
        let _ = writeln!(
            md,
            "| {} | {} | {} | {:.2} | {:.1} | {} |",
            x.key,
            x.unit,
            fmt_diff(d),
            x.weight,
            x.scale,
            fmt_value_prec(term)
        );
    }
    let _ = writeln!(md, "\n**Total score: {}**", fmt_value_prec(score));
    Report { markdown: md, score }
}

fn fmt_value_prec(v: f64) -> String {
    if v.is_finite() {
        format!("{v:.3}")
    } else {
        "n/a".to_string()
    }
}

pub struct AnalyzeArgs<'a> {
    pub input: &'a Path,
    pub layout: &'a Path,
    pub voise: &'a Path,
    pub voicemod: &'a Path,
    pub out: &'a Path,
    pub max_lag_ms: f32,
}

pub fn load_48k_mono(path: &Path) -> Result<Vec<f32>, String> {
    let (rate, x) = wav::read_mono(path)?;
    Ok(wav::resample_linear(&x, rate, RATE))
}

pub fn run(args: &AnalyzeArgs) -> Result<(), String> {
    let input = load_48k_mono(args.input)?;
    let layout = Layout::read(args.layout)?;
    let voise = load_48k_mono(args.voise)?;
    let voicemod = load_48k_mono(args.voicemod)?;
    let report = build_report(&Inputs {
        input: &input,
        layout: &layout,
        voise: &voise,
        voicemod: &voicemod,
        max_lag_ms: args.max_lag_ms,
    });
    if let Some(parent) = args.out.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| format!("mkdir: {e}"))?;
    }
    std::fs::write(args.out, &report.markdown)
        .map_err(|e| format!("write {}: {e}", args.out.display()))?;
    println!("score {}", fmt_value_prec(report.score));
    println!("wrote {}", args.out.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, amp: f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| amp * (2.0 * std::f32::consts::PI * hz * i as f32 / RATE as f32).sin())
            .collect()
    }

    #[test]
    fn band_levels_peak_in_the_tone_band_and_scale_with_amplitude() {
        let x = tone(1500.0, 0.1, 8192);
        let starts = [0usize, 960, 1920];
        let levels = band_power_db(&x, &starts).expect("levels");
        let peak_band = 4;
        for (i, &l) in levels.iter().enumerate() {
            if i != peak_band {
                assert!(levels[peak_band] - l > 40.0, "band {i}: {l}");
            }
        }
        let louder = tone(1500.0, 0.2, 8192);
        let l2 = band_power_db(&louder, &starts).expect("levels");
        assert!((l2[peak_band] - levels[peak_band] - 6.02).abs() < 0.1);
    }

    #[test]
    fn band_levels_without_frames_is_none() {
        assert!(band_power_db(&[0.0; 100], &[0]).is_none());
    }

    #[test]
    fn chirp_alignment_recovers_a_known_lag_within_one_ms() {
        let mut input = sync_chirp();
        input.resize(RATE as usize, 0.0);
        let lag = 7_321usize;
        let mut out = vec![0.0_f32; lag];
        out.extend(input.iter().map(|&v| v * 0.3));
        let a = align(&input, &Layout::default(), &out, 600.0);
        assert_eq!(a.method, "sync chirp");
        let err_ms = (a.lag_samples as f64 - lag as f64).abs() * 1000.0 / f64::from(RATE);
        assert!(err_ms < 1.0, "lag {} expected {lag}", a.lag_samples);
        assert!(a.confidence > 0.9);
    }

    fn noise_speech(secs: usize, seed: u64) -> Vec<f32> {
        let mut rng = crate::generate::Rng::new(seed);
        (0..secs * RATE as usize)
            .map(|_| 0.05 * rng.uniform())
            .collect()
    }

    #[test]
    fn speech_burst_alignment_recovers_a_known_lag_and_verifies_the_second_marker() {
        let speech = noise_speech(2, 21);
        let mut notes = Vec::new();
        let (input, layout) = crate::generate::build(&speech, &[], &mut notes);
        let lag = 14_567usize;
        let mut out = vec![0.0_f32; lag];
        out.extend(input.iter().map(|&v| v * 0.3));
        let a = align(&input, &layout, &out, 600.0);
        assert_eq!(a.method, "speech sync, second marker verified");
        let err_ms = (a.lag_samples as f64 - lag as f64).abs() * 1000.0 / f64::from(RATE);
        assert!(err_ms < 1.0, "lag {} expected {lag}", a.lag_samples);
        assert!(a.confidence > 0.9);
        let marker = a.marker_error_ms.expect("marker error");
        assert!(marker.abs() < 1.0, "marker error {marker}");
    }

    #[test]
    fn speech_burst_alignment_falls_back_when_the_second_marker_is_missing() {
        let speech = noise_speech(2, 22);
        let mut notes = Vec::new();
        let (input, layout) = crate::generate::build(&speech, &[], &mut notes);
        let lag = 9_000usize;
        let mut out = vec![0.0_f32; lag];
        out.extend(input.iter().map(|&v| v * 0.3));
        let b = layout.get("sync_b").expect("sync_b");
        for v in &mut out[lag + b.start..lag + b.end] {
            *v = 0.0;
        }
        let a = align(&input, &layout, &out, 600.0);
        assert!(a.method.starts_with("envelope fallback"), "{}", a.method);
        assert!(a.marker_error_ms.is_none());
    }

    #[test]
    fn chatter_counts_short_dips_but_not_pauses_or_steady_signal() {
        let mut rng = crate::generate::Rng::new(31);
        let period = 14_400usize;
        let loud = 12_000usize;
        let mut x = Vec::new();
        for _ in 0..10 {
            for i in 0..period {
                let a = if i < loud { 0.1 } else { 0.0005 };
                x.push(a * rng.uniform());
            }
        }
        let layout = Layout {
            sections: vec![Section {
                name: "speech".to_string(),
                start: 0,
                end: x.len(),
            }],
        };
        let rate = chatter_rate(&x, &layout).expect("rate");
        assert!((rate - 3.0).abs() < 1e-6, "rate {rate}");

        let steady: Vec<f32> = (0..3 * RATE as usize).map(|_| 0.1 * rng.uniform()).collect();
        assert_eq!(chatter_rate(&steady, &layout).expect("rate"), 0.0);

        let mut paused = Vec::new();
        for _ in 0..4 {
            for i in 0..48_000usize {
                let a = if i < 24_000 { 0.1 } else { 0.0005 };
                paused.push(a * rng.uniform());
            }
        }
        let layout = Layout {
            sections: vec![Section {
                name: "speech".to_string(),
                start: 0,
                end: paused.len(),
            }],
        };
        assert_eq!(chatter_rate(&paused, &layout).expect("rate"), 0.0);
    }

    fn phrases_signal() -> (Vec<f32>, Layout) {
        let mut rng = crate::generate::Rng::new(77);
        let mut x = vec![0.0_f32; 24_000];
        for _ in 0..3 {
            x.extend((0..72_000).map(|_| 0.1 * rng.uniform()));
            x.extend(std::iter::repeat_n(0.0_f32, 24_000));
        }
        let layout = Layout {
            sections: vec![Section {
                name: "speech".to_string(),
                start: 0,
                end: x.len(),
            }],
        };
        (x, layout)
    }

    #[test]
    fn onset_ramp_of_identical_output_is_zero() {
        let (x, layout) = phrases_signal();
        let (count, ramp) = onset_ramp(&x, &x, &layout).expect("onsets");
        assert_eq!(count, 3);
        for v in ramp {
            assert!(v.abs() < 1e-6, "ramp {v}");
        }
    }

    #[test]
    fn onset_ramp_detects_a_fade_in_after_each_pause() {
        let (x, layout) = phrases_signal();
        let mut out = x.clone();
        for p in 0..3 {
            let start = 24_000 + p * 96_000;
            for j in 0..72_000usize {
                let t = (j as f32 / 14_400.0).min(1.0);
                let gain = 10.0_f32.powf(-12.0 * (1.0 - t) / 20.0);
                out[start + j] *= gain;
            }
        }
        let (count, ramp) = onset_ramp(&x, &out, &layout).expect("onsets");
        assert_eq!(count, 3);
        assert!(ramp[0] < -6.0, "0-50 ms {}", ramp[0]);
        assert!(ramp[2] > -2.0, "150-400 ms {}", ramp[2]);
    }

    fn two_sections_with_long_gap() -> (Vec<f32>, Layout) {
        let mut rng = crate::generate::Rng::new(91);
        let len = 3 * RATE as usize;
        let gap = RATE as usize;
        let mut x: Vec<f32> = (0..len).map(|_| 0.1 * rng.uniform()).collect();
        x.extend(std::iter::repeat_n(0.0_f32, gap));
        x.extend((0..len).map(|_| 0.1 * rng.uniform()));
        let layout = Layout {
            sections: vec![
                Section {
                    name: "speech".to_string(),
                    start: 0,
                    end: len,
                },
                Section {
                    name: "speech_b".to_string(),
                    start: len + gap,
                    end: 2 * len + gap,
                },
            ],
        };
        (x, layout)
    }

    #[test]
    fn long_pause_onset_is_found_at_a_section_start_and_not_counted_as_short() {
        let (x, layout) = two_sections_with_long_gap();
        let (count, ramp) = onset_long_ramp(&x, &x, &layout).expect("long onsets");
        assert_eq!(count, 1);
        for v in ramp {
            assert!(v.abs() < 1e-6, "ramp {v}");
        }
        assert!(onset_ramp(&x, &x, &layout).is_none());
        let metrics = measure(&x, &layout, &x);
        assert!(metrics.iter().any(|m| m.key == "onset_long_count" && m.value == 1.0));
        assert!(metrics.iter().any(|m| m.key == "onset_long_0_50" && m.weight == 2.0));
    }

    #[test]
    fn long_pause_ramp_detects_a_fast_and_a_slow_fade_in() {
        let (x, layout) = two_sections_with_long_gap();
        let start = 4 * RATE as usize;
        let mut fast = x.clone();
        let mut slow = x.clone();
        for j in 0..3 * RATE as usize {
            let tf = (j as f32 / 14_400.0).min(1.0);
            fast[start + j] *= 10.0_f32.powf(-12.0 * (1.0 - tf) / 20.0);
            let ts = (j as f32 / 96_000.0).min(1.0);
            slow[start + j] *= 10.0_f32.powf(-12.0 * (1.0 - ts) / 20.0);
        }
        let (_, fast_ramp) = onset_long_ramp(&x, &fast, &layout).expect("long onsets");
        assert!(fast_ramp[0] < -6.0, "0-50 ms {}", fast_ramp[0]);
        assert!(fast_ramp[3].abs() < 1.0, "slow {}", fast_ramp[3]);
        let (_, slow_ramp) = onset_long_ramp(&x, &slow, &layout).expect("long onsets");
        assert!(slow_ramp[3] < -2.0, "slow {}", slow_ramp[3]);
    }

    #[test]
    fn shifting_to_input_restores_the_signal() {
        let input: Vec<f32> = (0..100).map(|i| i as f32).collect();
        let mut out = vec![0.0_f32; 10];
        out.extend_from_slice(&input);
        assert_eq!(shift_to_input(&out, 10, 100), input);
    }

    #[test]
    fn identical_signals_have_zero_distance() {
        let mut rng = crate::generate::Rng::new(5);
        let speech = crate::generate::fan_noise(2 * RATE as usize, &mut rng)
            .iter()
            .map(|&v| v * 0.03)
            .collect::<Vec<f32>>();
        let mut notes = Vec::new();
        let (signal, layout) = crate::generate::build(&speech, &[], &mut notes);
        let a = measure(&signal, &layout, &signal);
        let b = measure(&signal, &layout, &signal);
        assert!(!a.is_empty());
        assert_eq!(distance(&a, &b), 0.0);
        let quieter: Vec<f32> = signal.iter().map(|&v| v * 0.5).collect();
        let c = measure(&signal, &layout, &quieter);
        assert!(distance(&c, &a) > 0.0);
    }
}
