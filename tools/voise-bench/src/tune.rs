use crate::analyze::{self, Inputs, Metric};
use crate::generate::Layout;
use crate::offline::{self, DenoiserChoice, OfflineConfig};
use deep_filter_rt::tract::DfTract;
use std::path::{Path, PathBuf};
use std::time::Instant;

const WORKER_STACK_BYTES: usize = 64 * 1024 * 1024;
const FAILED_SCORE: f64 = 1.0e9;
const MIN_STEP_FRACTION: f64 = 0.02;
const OFFLINE_ALIGN_MAX_LAG_MS: f32 = 400.0;

pub struct Field {
    pub name: &'static str,
    pub get: fn(&OfflineConfig) -> f32,
    pub set: fn(&mut OfflineConfig, f32),
    pub min: f32,
    pub max: f32,
    pub df3_only: bool,
}

macro_rules! dyn_field {
    ($f:ident, $min:expr, $max:expr) => {
        Field {
            name: stringify!($f),
            get: |c| c.tuning.$f,
            set: |c, v| c.tuning.$f = v,
            min: $min,
            max: $max,
            df3_only: false,
        }
    };
}

pub fn fields() -> Vec<Field> {
    vec![
        dyn_field!(level_target_db, -30.0, -3.0),
        dyn_field!(max_gain_db, 0.0, 24.0),
        dyn_field!(speech_threshold_db, -70.0, -25.0),
        dyn_field!(gain_attack_ms, 1.0, 200.0),
        dyn_field!(gain_rise_ms, 50.0, 2000.0),
        dyn_field!(pause_decay_ms, 50.0, 3000.0),
        dyn_field!(vad_decay_ms, 50.0, 2000.0),
        dyn_field!(gain_hold_ms, 0.0, 6000.0),
        dyn_field!(gain_rise_prob, 0.2, 0.9),
        dyn_field!(energy_onset_db, 0.0, 20.0),
        dyn_field!(energy_onset_crest_max, 2.0, 20.0),
        dyn_field!(energy_onset_min_prob, 0.0, 1.0),
        dyn_field!(onset_guard_ms, 0.0, 300.0),
        dyn_field!(rise_cap_db_per_frame, 0.1, 6.0),
        dyn_field!(boost_open_scale_db, -18.0, 0.0),
        dyn_field!(transient_crest_min, 2.0, 20.0),
        dyn_field!(transient_jump_db, 3.0, 30.0),
        dyn_field!(transient_speech_prob, 0.3, 1.0),
        dyn_field!(transient_max_boost_db, -12.0, 12.0),
        dyn_field!(transient_hold_ms, 0.0, 200.0),
        dyn_field!(comp_threshold_db, -40.0, -3.0),
        dyn_field!(comp_ratio, 1.0, 8.0),
        dyn_field!(comp_attack_ms, 1.0, 50.0),
        dyn_field!(comp_release_ms, 20.0, 800.0),
        dyn_field!(expander_floor_db, -40.0, 0.0),
        dyn_field!(expander_start_prob, 0.0, 0.6),
        dyn_field!(expander_open_prob, 0.1, 0.9),
        dyn_field!(expander_attack_ms, 1.0, 20.0),
        dyn_field!(expander_hold_ms, 20.0, 500.0),
        dyn_field!(expander_release_ms, 30.0, 800.0),
        dyn_field!(air_gain_db, -3.0, 9.0),
        dyn_field!(air_freq_hz, 3000.0, 14_000.0),
        Field {
            name: "eq_bass",
            get: |c| c.bass,
            set: |c, v| c.bass = v,
            min: 0.0,
            max: 100.0,
            df3_only: false,
        },
        Field {
            name: "eq_mid",
            get: |c| c.mid,
            set: |c, v| c.mid = v,
            min: 0.0,
            max: 100.0,
            df3_only: false,
        },
        Field {
            name: "eq_treble",
            get: |c| c.treble,
            set: |c, v| c.treble = v,
            min: 0.0,
            max: 100.0,
            df3_only: false,
        },
        Field {
            name: "df3_atten_lim_db",
            get: |c| c.df3_atten_lim_db,
            set: |c, v| c.df3_atten_lim_db = v,
            min: 6.0,
            max: 60.0,
            df3_only: true,
        },
    ]
}

pub fn apply_key(cfg: &mut OfflineConfig, key: &str, value: f32) -> Result<(), String> {
    let all = fields();
    let field = all
        .iter()
        .find(|f| f.name == key)
        .ok_or_else(|| format!("unknown tuning key '{key}'"))?;
    (field.set)(cfg, value);
    Ok(())
}

pub fn parse_tuning(text: &str, cfg: &mut OfflineConfig) -> Result<(), String> {
    for (n, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| format!("tuning line {}: expected key=value", n + 1))?;
        let value: f32 = value
            .trim()
            .parse()
            .map_err(|e| format!("tuning line {}: {e}", n + 1))?;
        if !value.is_finite() {
            return Err(format!("tuning line {}: value is not finite", n + 1));
        }
        apply_key(cfg, key.trim(), value)?;
    }
    Ok(())
}

pub fn format_tuning(cfg: &OfflineConfig) -> String {
    let mut out = String::new();
    for f in fields() {
        out.push_str(&format!("{} = {}\n", f.name, (f.get)(cfg)));
    }
    out
}

pub fn tuning_value(text: &str, key: &str) -> Option<f32> {
    let mut found = None;
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if let Some((k, v)) = line.split_once('=')
            && k.trim() == key
            && let Ok(value) = v.trim().parse::<f32>()
        {
            found = Some(value);
        }
    }
    found
}

pub fn read_tuning_file(path: &Path, cfg: &mut OfflineConfig) -> Result<String, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("read {}: {e}", path.display()))?;
    parse_tuning(&text, cfg)?;
    Ok(text)
}

pub fn clamp_to_bounds(cfg: &mut OfflineConfig) -> Vec<String> {
    let mut changed = Vec::new();
    for f in fields() {
        let v = (f.get)(cfg);
        let clamped = v.clamp(f.min, f.max);
        if (clamped - v).abs() > 1e-9 {
            (f.set)(cfg, clamped);
            changed.push(format!("{} {} -> {}", f.name, v, clamped));
        }
    }
    changed
}

struct Evaluator<'a> {
    input: &'a [f32],
    layout: &'a Layout,
    reference: Vec<Metric>,
}

impl Evaluator<'_> {
    fn eval(&self, cfg: &OfflineConfig, df3: Option<Box<DfTract>>) -> Result<f64, String> {
        let out = offline::process(self.input, cfg, df3)?;
        let alignment = analyze::align(
            self.input,
            self.layout,
            &out.samples,
            OFFLINE_ALIGN_MAX_LAG_MS,
        );
        let aligned =
            analyze::shift_to_input(&out.samples, alignment.lag_samples, self.input.len());
        let metrics = analyze::measure(self.input, self.layout, &aligned);
        let score = analyze::distance(&metrics, &self.reference);
        if score.is_finite() {
            Ok(score)
        } else {
            Err("score is not finite".to_string())
        }
    }
}

fn evaluate_all(
    ev: &Evaluator,
    template: Option<&DfTract>,
    cands: &[OfflineConfig],
    threads: usize,
) -> Vec<f64> {
    let jobs: Vec<(OfflineConfig, Option<Box<DfTract>>)> = cands
        .iter()
        .map(|c| {
            (
                *c,
                template.map(|t| offline::instantiate_df3(t, c.df3_atten_lim_db)),
            )
        })
        .collect();
    let results: Vec<Result<f64, String>> = std::thread::scope(|scope| {
        if threads <= 1 {
            let mut out = Vec::new();
            for (c, df) in jobs {
                let handle = std::thread::Builder::new()
                    .stack_size(WORKER_STACK_BYTES)
                    .spawn_scoped(scope, move || ev.eval(&c, df));
                out.push(match handle {
                    Ok(h) => h.join().unwrap_or_else(|_| Err("worker panicked".to_string())),
                    Err(e) => Err(format!("spawn failed: {e}")),
                });
            }
            out
        } else {
            let handles: Vec<_> = jobs
                .into_iter()
                .map(|(c, df)| {
                    std::thread::Builder::new()
                        .stack_size(WORKER_STACK_BYTES)
                        .spawn_scoped(scope, move || ev.eval(&c, df))
                })
                .collect();
            handles
                .into_iter()
                .map(|h| match h {
                    Ok(h) => h.join().unwrap_or_else(|_| Err("worker panicked".to_string())),
                    Err(e) => Err(format!("spawn failed: {e}")),
                })
                .collect()
        }
    });
    results
        .into_iter()
        .map(|r| match r {
            Ok(v) => v,
            Err(e) => {
                eprintln!("evaluation failed: {e}");
                FAILED_SCORE
            }
        })
        .collect()
}

pub struct TuneArgs {
    pub input: PathBuf,
    pub layout: PathBuf,
    pub voicemod: PathBuf,
    pub out: PathBuf,
    pub iters: usize,
    pub max_lag_ms: f32,
    pub threads: usize,
    pub base: OfflineConfig,
}

pub fn run(args: &TuneArgs) -> Result<(), String> {
    let input = analyze::load_48k_mono(&args.input)?;
    let layout = Layout::read(&args.layout)?;
    let voicemod = analyze::load_48k_mono(&args.voicemod)?;
    let vm_align = analyze::align(&input, &layout, &voicemod, args.max_lag_ms);
    println!(
        "voicemod aligned: lag {:.1} ms, confidence {:.2} ({})",
        vm_align.lag_ms(),
        vm_align.confidence,
        vm_align.method
    );
    if let Some(e) = vm_align.marker_error_ms {
        println!("voicemod second marker error {e:+.2} ms");
    }
    let vm_aligned = analyze::shift_to_input(&voicemod, vm_align.lag_samples, input.len());
    let ev = Evaluator {
        input: &input,
        layout: &layout,
        reference: analyze::measure(&input, &layout, &vm_aligned),
    };

    let template = if args.base.denoiser == DenoiserChoice::Df3 {
        println!("loading DeepFilterNet3 model once...");
        Some(offline::load_df3_template()?)
    } else {
        None
    };
    let template_ref = template.as_deref();

    let all_fields = fields();
    let active: Vec<&Field> = all_fields
        .iter()
        .filter(|f| !f.df3_only || args.base.denoiser == DenoiserChoice::Df3)
        .collect();

    let started = Instant::now();
    let mut best = args.base;
    for change in clamp_to_bounds(&mut best) {
        println!("start value clamped to bounds: {change}");
    }
    println!(
        "start: mic input {}, eq bass {} mid {} treble {}",
        best.mic_input, best.bass, best.mid, best.treble
    );
    let mut best_score = evaluate_all(&ev, template_ref, &[best], 1)[0];
    println!(
        "start score {best_score:.4} ({:.1} s per run)",
        started.elapsed().as_secs_f32()
    );

    let mut step_fraction = 0.2_f64;
    for sweep in 0..args.iters {
        let mut improved = false;
        for field in &active {
            let current = (field.get)(&best);
            let delta = (f64::from(field.max - field.min) * step_fraction) as f32;
            let mut cands: Vec<(f32, OfflineConfig)> = Vec::new();
            for dir in [1.0_f32, -1.0_f32] {
                let v = (current + dir * delta).clamp(field.min, field.max);
                if (v - current).abs() > 1e-6 {
                    let mut c = best;
                    (field.set)(&mut c, v);
                    cands.push((v, c));
                }
            }
            if cands.is_empty() {
                continue;
            }
            let configs: Vec<OfflineConfig> = cands.iter().map(|c| c.1).collect();
            let scores = evaluate_all(&ev, template_ref, &configs, args.threads);
            let mut pick: Option<(usize, f64)> = None;
            for (i, &s) in scores.iter().enumerate() {
                if s < best_score - 1e-9 && pick.is_none_or(|p| s < p.1) {
                    pick = Some((i, s));
                }
            }
            if let Some((i, s)) = pick {
                println!(
                    "sweep {} {:<20} {:>10.3} -> {:>10.3}  score {:.4} -> {:.4}",
                    sweep + 1,
                    field.name,
                    current,
                    cands[i].0,
                    best_score,
                    s
                );
                best = cands[i].1;
                best_score = s;
                improved = true;
            }
        }
        println!(
            "sweep {} done: score {:.4}, step {:.3}, elapsed {:.0} s",
            sweep + 1,
            best_score,
            step_fraction,
            started.elapsed().as_secs_f32()
        );
        if !improved {
            step_fraction *= 0.5;
            if step_fraction < MIN_STEP_FRACTION {
                println!("converged");
                break;
            }
        }
    }

    if let Some(parent) = args.out.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| format!("mkdir: {e}"))?;
    }
    std::fs::write(&args.out, format_tuning(&best))
        .map_err(|e| format!("write {}: {e}", args.out.display()))?;
    println!("wrote {} (score {:.4})", args.out.display(), best_score);

    let df3 = template_ref.map(|t| offline::instantiate_df3(t, best.df3_atten_lim_db));
    let final_out = offline::process(&input, &best, df3)?;
    let report = analyze::build_report(&Inputs {
        input: &input,
        layout: &layout,
        voise: &final_out.samples,
        voicemod: &voicemod,
        max_lag_ms: args.max_lag_ms,
    });
    let report_path = args.out.with_extension("report.md");
    std::fs::write(&report_path, &report.markdown)
        .map_err(|e| format!("write {}: {e}", report_path.display()))?;
    println!("wrote {}", report_path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tuning_text_round_trips() {
        let mut cfg = OfflineConfig::default();
        cfg.tuning.max_gain_db = 17.5;
        cfg.mid = 66.0;
        cfg.df3_atten_lim_db = 22.0;
        let text = format_tuning(&cfg);
        let mut parsed = OfflineConfig::default();
        parse_tuning(&text, &mut parsed).expect("parse");
        assert_eq!(parsed.tuning, cfg.tuning);
        assert_eq!(parsed.mid, 66.0);
        assert_eq!(parsed.df3_atten_lim_db, 22.0);
    }

    #[test]
    fn unknown_keys_and_bad_values_are_rejected() {
        let mut cfg = OfflineConfig::default();
        assert!(parse_tuning("nope = 1", &mut cfg).is_err());
        assert!(parse_tuning("max_gain_db = abc", &mut cfg).is_err());
        assert!(parse_tuning("max_gain_db 5", &mut cfg).is_err());
        assert!(parse_tuning("# only a note\n\nmax_gain_db = 5 # trailing\n", &mut cfg).is_ok());
        assert_eq!(cfg.tuning.max_gain_db, 5.0);
    }

    #[test]
    fn anti_chatter_floors_are_enforced() {
        let all = fields();
        let min_of = |name: &str| all.iter().find(|f| f.name == name).expect(name).min;
        assert!(min_of("expander_hold_ms") >= 20.0);
        assert!(min_of("expander_release_ms") >= 30.0);
        assert!(min_of("expander_attack_ms") >= 1.0);
        assert!(min_of("gain_rise_ms") >= 50.0);
        let mut cfg = OfflineConfig::default();
        cfg.tuning.expander_hold_ms = 0.0;
        cfg.tuning.expander_release_ms = 20.0;
        let changed = clamp_to_bounds(&mut cfg);
        assert_eq!(changed.len(), 2);
        assert_eq!(cfg.tuning.expander_hold_ms, 20.0);
        assert_eq!(cfg.tuning.expander_release_ms, 30.0);
    }

    #[test]
    fn tuning_value_reads_the_last_matching_key() {
        let text = "eq_bass = 40 # note\nmax_gain_db = 9\neq_bass = 45\n";
        assert_eq!(tuning_value(text, "eq_bass"), Some(45.0));
        assert_eq!(tuning_value(text, "eq_mid"), None);
    }

    #[test]
    fn field_bounds_contain_the_defaults_and_are_sane() {
        let cfg = OfflineConfig::default();
        for f in fields() {
            let v = (f.get)(&cfg);
            assert!(f.min < f.max, "{}", f.name);
            assert!(v >= f.min && v <= f.max, "{} default {v}", f.name);
        }
    }
}
