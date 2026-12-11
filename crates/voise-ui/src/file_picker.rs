use std::io::Write;
use std::path::PathBuf;

pub const PICK_FILES_FLAG: &str = "--pick-files";

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickKind {
    Sounds,
    Image,
}

impl PickKind {
    pub fn arg(self) -> &'static str {
        match self {
            Self::Sounds => "sounds",
            Self::Image => "image",
        }
    }

    pub fn from_arg(arg: &str) -> Option<Self> {
        match arg {
            "sounds" => Some(Self::Sounds),
            "image" => Some(Self::Image),
            _ => None,
        }
    }
}

pub fn pick_sounds() -> Vec<PathBuf> {
    pick(PickKind::Sounds)
}

pub fn pick_image() -> Option<PathBuf> {
    pick(PickKind::Image).into_iter().next()
}

pub fn pick(kind: PickKind) -> Vec<PathBuf> {
    pick_dispatch(kind)
}

pub fn run_picker_process(kind_arg: &str) -> i32 {
    let Some(kind) = PickKind::from_arg(kind_arg) else {
        return 1;
    };
    let text = format_paths(&pick_in_process(kind));
    let mut stdout = std::io::stdout().lock();
    match stdout.write_all(text.as_bytes()).and_then(|()| stdout.flush()) {
        Ok(()) => 0,
        Err(_) => 1,
    }
}

fn format_paths(paths: &[PathBuf]) -> String {
    let mut text = String::new();
    for path in paths {
        text.push_str(&path.to_string_lossy());
        text.push('\n');
    }
    text
}

#[cfg(any(target_os = "windows", test))]
fn parse_paths(text: &str) -> Vec<PathBuf> {
    text.lines()
        .map(|line| line.trim_end_matches('\r'))
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
        .collect()
}

#[cfg(target_os = "windows")]
fn pick_dispatch(kind: PickKind) -> Vec<PathBuf> {
    pick_in_child(kind).unwrap_or_else(|| pick_in_process(kind))
}

#[cfg(not(target_os = "windows"))]
fn pick_dispatch(kind: PickKind) -> Vec<PathBuf> {
    pick_in_process(kind)
}

#[cfg(target_os = "windows")]
fn pick_in_child(kind: PickKind) -> Option<Vec<PathBuf>> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    let exe = std::env::current_exe().ok()?;
    let output = Command::new(exe)
        .arg(PICK_FILES_FLAG)
        .arg(kind.arg())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(parse_paths(&String::from_utf8_lossy(&output.stdout)))
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
fn pick_in_process(kind: PickKind) -> Vec<PathBuf> {
    use voise_core::soundboard::{IMAGE_EXTENSIONS, SOUND_EXTENSIONS};

    match kind {
        PickKind::Sounds => rfd::FileDialog::new()
            .set_title("Add sounds")
            .add_filter("Audio", &SOUND_EXTENSIONS)
            .pick_files()
            .unwrap_or_default(),
        PickKind::Image => rfd::FileDialog::new()
            .set_title("Choose an image")
            .add_filter("Image", &IMAGE_EXTENSIONS)
            .pick_file()
            .into_iter()
            .collect(),
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn pick_in_process(kind: PickKind) -> Vec<PathBuf> {
    let _ = kind;
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_arguments_round_trip() {
        for kind in [PickKind::Sounds, PickKind::Image] {
            assert_eq!(PickKind::from_arg(kind.arg()), Some(kind));
        }
        assert_eq!(PickKind::from_arg("other"), None);
        assert_eq!(PickKind::from_arg(""), None);
    }

    #[test]
    fn paths_round_trip_one_per_line() {
        let paths = vec![
            PathBuf::from("C:\\Music\\Air Horn.mp3"),
            PathBuf::from("D:\\sounds\\\u{00e9}\u{00e8} \u{3042}.ogg"),
        ];
        let text = format_paths(&paths);
        assert_eq!(text.lines().count(), 2);
        assert_eq!(parse_paths(&text), paths);
    }

    #[test]
    fn empty_output_means_cancelled() {
        assert!(format_paths(&[]).is_empty());
        assert!(parse_paths("").is_empty());
        assert!(parse_paths("\r\n\n").is_empty());
    }

    #[test]
    fn crlf_line_endings_are_tolerated() {
        let parsed = parse_paths("C:\\a.wav\r\nC:\\b.wav\r\n");
        assert_eq!(
            parsed,
            vec![PathBuf::from("C:\\a.wav"), PathBuf::from("C:\\b.wav")]
        );
    }

    #[test]
    fn unknown_kind_exits_with_an_error_code() {
        assert_eq!(run_picker_process("bogus"), 1);
    }
}
