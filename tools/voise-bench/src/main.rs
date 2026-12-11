#![forbid(unsafe_code)]

mod analyze;
mod generate;
mod offline;
#[cfg(windows)]
mod playrec;
mod tune;
mod wav;

use offline::{DenoiserChoice, OfflineConfig};
use std::path::PathBuf;
use voise_core::PresetId;

const MAIN_STACK_BYTES: usize = 256 * 1024 * 1024;

const USAGE: &str = "voise-bench commands:
  gen      --speech <wav> [--clicks <wav>...] --out <dir> [--max-speech <secs, default 12>]
  offline  --in <wav> --out <wav> [--denoiser rnnoise|df3|off] [--tuning <file>] [--preset clean|flat]
           [--bass N --mid N --treble N] [--mic-input N] [--atten-lim <dB>]
  analyze  --input <bench_input.wav> --layout <bench_layout.txt> --voise <wav> --voicemod <wav> --out <report.md>
           [--max-lag-ms N, default 1500]
  tune     --input <wav> --layout <txt> --voicemod <wav> --denoiser rnnoise|df3 [--iters N, default 4]
           [--threads 1|2] [--tuning <start file>] [--max-lag-ms N] --out <best.toml>
  playrec  --in <wav> --out <wav> [--render <name, default CABLE Input>] [--capture <name, default Microphone (Voicemod)>]
           [--tail <secs, default 2>]";

struct Args(Vec<String>);

impl Args {
    fn index(&self, name: &str) -> Option<usize> {
        self.0.iter().position(|a| a == name)
    }

    fn value(&self, name: &str) -> Option<&str> {
        let i = self.index(name)?;
        self.0
            .get(i + 1)
            .filter(|v| !v.starts_with("--"))
            .map(String::as_str)
    }

    fn values(&self, name: &str) -> Vec<&str> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < self.0.len() {
            if self.0[i] == name {
                let mut j = i + 1;
                while j < self.0.len() && !self.0[j].starts_with("--") {
                    out.push(self.0[j].as_str());
                    j += 1;
                }
                i = j;
            } else {
                i += 1;
            }
        }
        out
    }

    fn required(&self, name: &str) -> Result<&str, String> {
        self.value(name)
            .ok_or_else(|| format!("missing required option {name}"))
    }

    fn path(&self, name: &str) -> Result<PathBuf, String> {
        self.required(name).map(PathBuf::from)
    }

    fn number<T: std::str::FromStr>(&self, name: &str) -> Result<Option<T>, String> {
        match self.value(name) {
            None => Ok(None),
            Some(text) => text
                .parse::<T>()
                .map(Some)
                .map_err(|_| format!("option {name}: '{text}' is not a valid number")),
        }
    }
}

fn base_config(args: &Args, default_denoiser: DenoiserChoice) -> Result<OfflineConfig, String> {
    let mut cfg = OfflineConfig {
        denoiser: default_denoiser,
        ..OfflineConfig::default()
    };
    if let Some(path) = args.value("--tuning") {
        tune::read_tuning_file(&PathBuf::from(path), &mut cfg)?;
    }
    if let Some(text) = args.value("--denoiser") {
        cfg.denoiser = DenoiserChoice::parse(text)?;
    }
    if let Some(text) = args.value("--preset") {
        cfg.preset = match text {
            "clean" => PresetId::CleanMic,
            "flat" => PresetId::Flat,
            other => return Err(format!("unknown preset '{other}', use clean|flat")),
        };
    }
    if let Some(v) = args.number::<f32>("--bass")? {
        cfg.bass = v;
    }
    if let Some(v) = args.number::<f32>("--mid")? {
        cfg.mid = v;
    }
    if let Some(v) = args.number::<f32>("--treble")? {
        cfg.treble = v;
    }
    if let Some(v) = args.number::<f32>("--mic-input")? {
        cfg.mic_input = v;
    }
    if let Some(v) = args.number::<f32>("--atten-lim")? {
        cfg.df3_atten_lim_db = v;
    }
    Ok(cfg)
}

fn cmd_gen(args: &Args) -> Result<(), String> {
    let opts = generate::GenOptions {
        speech: args.path("--speech")?,
        clicks: args.values("--clicks").into_iter().map(PathBuf::from).collect(),
        out_dir: args.path("--out")?,
        max_speech_secs: args.number::<f32>("--max-speech")?.unwrap_or(12.0),
    };
    generate::run(&opts)
}

fn cmd_offline(args: &Args) -> Result<(), String> {
    let cfg = base_config(args, DenoiserChoice::Rnnoise)?;
    offline::run_files(&args.path("--in")?, &args.path("--out")?, &cfg)
}

fn cmd_analyze(args: &Args) -> Result<(), String> {
    let input = args.path("--input")?;
    let layout = args.path("--layout")?;
    let voise = args.path("--voise")?;
    let voicemod = args.path("--voicemod")?;
    let out = args.path("--out")?;
    analyze::run(&analyze::AnalyzeArgs {
        input: &input,
        layout: &layout,
        voise: &voise,
        voicemod: &voicemod,
        out: &out,
        max_lag_ms: args
            .number::<f32>("--max-lag-ms")?
            .unwrap_or(analyze::DEFAULT_MAX_LAG_MS),
    })
}

fn cmd_tune(args: &Args) -> Result<(), String> {
    let base = base_config(args, DenoiserChoice::Rnnoise)?;
    if base.denoiser == DenoiserChoice::Off {
        return Err("tune needs --denoiser rnnoise or df3".to_string());
    }
    tune::run(&tune::TuneArgs {
        input: args.path("--input")?,
        layout: args.path("--layout")?,
        voicemod: args.path("--voicemod")?,
        out: args.path("--out")?,
        iters: args.number::<usize>("--iters")?.unwrap_or(4),
        max_lag_ms: args
            .number::<f32>("--max-lag-ms")?
            .unwrap_or(analyze::DEFAULT_MAX_LAG_MS),
        threads: args.number::<usize>("--threads")?.unwrap_or(1).clamp(1, 2),
        base,
    })
}

#[cfg(windows)]
fn cmd_playrec(args: &Args) -> Result<(), String> {
    let input = args.path("--in")?;
    let output = args.path("--out")?;
    playrec::run(
        &input,
        &output,
        args.value("--render").unwrap_or("CABLE Input"),
        args.value("--capture").unwrap_or("Microphone (Voicemod)"),
        args.number::<f32>("--tail")?.unwrap_or(2.0),
    )
}

#[cfg(not(windows))]
fn cmd_playrec(_args: &Args) -> Result<(), String> {
    Err("playrec is only available on Windows".to_string())
}

fn real_main() -> Result<(), String> {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = raw.first().cloned() else {
        println!("{USAGE}");
        return Ok(());
    };
    let args = Args(raw[1..].to_vec());
    match command.as_str() {
        "gen" => cmd_gen(&args),
        "offline" => cmd_offline(&args),
        "analyze" => cmd_analyze(&args),
        "tune" => cmd_tune(&args),
        "playrec" => cmd_playrec(&args),
        "help" | "--help" | "-h" => {
            println!("{USAGE}");
            Ok(())
        }
        other => Err(format!("unknown command '{other}'\n{USAGE}")),
    }
}

fn main() {
    let worker = std::thread::Builder::new()
        .stack_size(MAIN_STACK_BYTES)
        .spawn(real_main);
    let result = match worker {
        Ok(handle) => handle
            .join()
            .unwrap_or_else(|_| Err("voise-bench panicked".to_string())),
        Err(e) => Err(format!("failed to start worker thread: {e}")),
    };
    if let Err(message) = result {
        eprintln!("error: {message}");
        std::process::exit(1);
    }
}
