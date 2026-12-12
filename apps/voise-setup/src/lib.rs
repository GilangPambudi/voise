pub mod archive;

#[cfg(windows)]
pub mod gui;
#[cfg(windows)]
pub mod sys;

use std::path::{Path, PathBuf};

pub const APP: &str = "Voise";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const PUBLISHER: &str = "Gilang Pambudi";
pub const EXE: &str = "voise.exe";
pub const UNINSTALLER: &str = "voise-uninstall.exe";
pub const UNINSTALL_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Voise";
pub const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
pub const RUN_VALUE: &str = "Voise";
pub const CABLE_PAGE: &str = "https://vb-audio.com/Cable/";
pub const CABLE_HOST: &str = "download.vb-audio.com";
pub const CABLE_PATH: &str = "/Download_CABLE/VBCABLE_Driver_Pack45.zip";
pub const CABLE_ZIP: &str = "VBCABLE_Driver_Pack45.zip";
pub const CABLE_MAX_BYTES: u64 = 32 * 1024 * 1024;
pub const DATA_ORGANIZATION: &str = "pambudi";

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Options {
    pub silent: bool,
    pub dir: Option<PathBuf>,
    pub desktop: Option<bool>,
    pub vbcable: Option<bool>,
    pub no_launch: bool,
    pub elevated: bool,
    pub auto: bool,
    pub yes: bool,
    pub delete_data: bool,
    pub remove: Option<PathBuf>,
}

impl Options {
    pub fn from_args() -> Self {
        Self::parse(std::env::args().skip(1))
    }

    pub fn parse<I: IntoIterator<Item = String>>(args: I) -> Self {
        let mut o = Self::default();
        let mut args = args.into_iter();
        while let Some(a) = args.next() {
            match a.to_ascii_lowercase().as_str() {
                "/s" | "-s" | "--silent" => o.silent = true,
                "--dir" => o.dir = args.next().map(|d| normalize_dir(Path::new(&d))),
                "--desktop" => o.desktop = Some(true),
                "--no-desktop" => o.desktop = Some(false),
                "--vbcable" => o.vbcable = Some(true),
                "--no-vbcable" => o.vbcable = Some(false),
                "--no-launch" => o.no_launch = true,
                "--elevated" => o.elevated = true,
                "--auto" => o.auto = true,
                "--yes" => o.yes = true,
                "--delete-data" => o.delete_data = true,
                "--remove" => o.remove = args.next().map(PathBuf::from),
                _ => {}
            }
        }
        o
    }
}

pub fn absolute(p: &Path) -> PathBuf {
    std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf())
}

pub fn normalize_dir(p: &Path) -> PathBuf {
    let abs = absolute(p);
    let text = abs.to_string_lossy();
    let trimmed = text.trim_end_matches(['\\', '/']);
    if trimmed.is_empty() || trimmed.ends_with(':') {
        abs
    } else {
        PathBuf::from(trimmed)
    }
}

pub fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        absolute(p)
            .to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .to_lowercase()
    };
    norm(a) == norm(b)
}

pub fn older(a: &str, b: &str) -> bool {
    let parts = |v: &str| {
        v.split('.')
            .map(|p| p.trim().parse::<u64>().unwrap_or(0))
            .collect::<Vec<_>>()
    };
    let (mut a, mut b) = (parts(a), parts(b));
    let len = a.len().max(b.len());
    a.resize(len, 0);
    b.resize(len, 0);
    a < b
}

pub fn quote_arg(s: &str) -> String {
    let trailing = s.len() - s.trim_end_matches('\\').len();
    let body = s.replace('"', "\\\"");
    format!("\"{body}{}\"", "\\".repeat(trailing))
}

pub fn is_vbcable_render_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("cable input") || lower.contains("vb-audio virtual cable")
}

pub fn cable_setup_name(arch: &str) -> &'static str {
    let arch = arch.to_ascii_lowercase();
    if arch.contains("arm64") || arch.contains("aarch64") {
        "VBCABLE_Setup_ARM64.exe"
    } else if arch == "x86" || arch == "i686" || arch == "i386" {
        "VBCABLE_Setup.exe"
    } else {
        "VBCABLE_Setup_x64.exe"
    }
}

pub fn native_arch() -> String {
    let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    var("PROCESSOR_ARCHITEW6432")
        .or_else(|| var("PROCESSOR_ARCHITECTURE"))
        .unwrap_or_else(|| std::env::consts::ARCH.to_string())
}

pub fn user_data_dirs() -> Vec<PathBuf> {
    ["APPDATA", "LOCALAPPDATA"]
        .iter()
        .filter_map(|var| std::env::var_os(var).map(PathBuf::from))
        .filter(|p| p.is_absolute())
        .map(|p| p.join(DATA_ORGANIZATION).join(APP))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Options {
        Options::parse(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn versions_are_compared_numerically() {
        assert!(older("0.9.2", "0.10"));
        assert!(older("3.0.0", "4.0.0"));
        assert!(!older("4.0.0", "4.0"));
        assert!(!older("4.1", "4.0.9"));
    }

    #[test]
    fn options_are_read_from_the_command_line() {
        let o = parse(&[
            "/S",
            "--dir",
            "C:\\Apps\\Voise\\",
            "--no-desktop",
            "--vbcable",
            "--elevated",
            "--auto",
        ]);
        assert!(o.silent && o.elevated && o.auto);
        assert_eq!(o.desktop, Some(false));
        assert_eq!(o.vbcable, Some(true));
        assert!(o.dir.is_some());
        assert_eq!(parse(&[]), Options::default());
        assert_eq!(
            parse(&["--remove", "x", "--delete-data"]).remove,
            Some(PathBuf::from("x"))
        );
    }

    #[test]
    fn arguments_are_quoted_for_a_command_line() {
        assert_eq!(quote_arg("C:\\Program Files\\Voise"), "\"C:\\Program Files\\Voise\"");
        assert_eq!(quote_arg("C:\\Voise\\"), "\"C:\\Voise\\\\\"");
        assert_eq!(quote_arg("a\"b"), "\"a\\\"b\"");
    }

    #[test]
    fn vb_cable_is_found_by_the_render_endpoint_names() {
        assert!(is_vbcable_render_name("CABLE Input (VB-Audio Virtual Cable)"));
        assert!(is_vbcable_render_name("cable input"));
        assert!(is_vbcable_render_name("CABLE In 16ch (VB-Audio Virtual Cable)"));
        assert!(!is_vbcable_render_name("Speakers (Realtek(R) Audio)"));
        assert!(!is_vbcable_render_name("Voise Microphone"));
    }

    #[test]
    fn the_vb_cable_setup_matches_the_architecture() {
        assert_eq!(cable_setup_name("AMD64"), "VBCABLE_Setup_x64.exe");
        assert_eq!(cable_setup_name("x86_64"), "VBCABLE_Setup_x64.exe");
        assert_eq!(cable_setup_name("ARM64"), "VBCABLE_Setup_ARM64.exe");
        assert_eq!(cable_setup_name("aarch64"), "VBCABLE_Setup_ARM64.exe");
        assert_eq!(cable_setup_name("x86"), "VBCABLE_Setup.exe");
    }

    #[test]
    fn paths_are_compared_without_case_or_trailing_separators() {
        assert!(same_path(Path::new("C:\\Voise\\"), Path::new("c:\\voise")));
        assert!(!same_path(Path::new("C:\\Voise"), Path::new("C:\\Voise2")));
    }
}
