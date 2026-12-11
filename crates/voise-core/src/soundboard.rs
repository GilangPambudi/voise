use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;

pub const MAX_SOUND_SECONDS: u32 = 60;
pub const MAX_SOUND_VOICES: usize = 16;
pub const MAX_SOUNDS: usize = 512;
pub const DEFAULT_SOUND_VOLUME: f32 = 100.0;
pub const SOUND_EXTENSIONS: [&str; 4] = ["wav", "mp3", "ogg", "flac"];
pub const IMAGE_EXTENSIONS: [&str; 3] = ["png", "jpg", "jpeg"];

const MAX_STEM_CHARS: usize = 80;
const FALLBACK_STEM: &str = "sound";
const FALLBACK_NAME: &str = "Sound";
const ID_PREFIX: &str = "snd-";
const RESERVED_NAMES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayMode {
    #[default]
    Overlap,
    StopOthers,
    Toggle,
}

impl PlayMode {
    pub const ALL: [PlayMode; 3] = [Self::Overlap, Self::StopOthers, Self::Toggle];

    pub fn display_label(self) -> &'static str {
        match self {
            Self::Overlap => "Overlap",
            Self::StopOthers => "Stop others",
            Self::Toggle => "Press again to stop",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundEntry {
    pub id: String,
    pub name: String,
    pub file: String,
    pub image: Option<String>,
    pub play_mode: PlayMode,
    pub volume: f32,
}

impl Default for SoundEntry {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            file: String::new(),
            image: None,
            play_mode: PlayMode::Overlap,
            volume: DEFAULT_SOUND_VOLUME,
        }
    }
}

impl SoundEntry {
    pub fn sanitized(mut self) -> Self {
        self.volume = if self.volume.is_finite() {
            self.volume.clamp(0.0, 100.0)
        } else {
            DEFAULT_SOUND_VOLUME
        };
        self.name = self.name.trim().to_owned();
        if self.name.is_empty() {
            self.name = sound_name_from_path(Path::new(&self.file));
        }
        self.image = self.image.filter(|image| !image.trim().is_empty());
        self
    }

    pub fn key(&self) -> u64 {
        sound_id_hash(&self.id)
    }

    pub fn to_def(&self, sounds_dir: &Path) -> SoundDef {
        SoundDef {
            id: self.id.clone(),
            path: sounds_dir.join(&self.file).to_string_lossy().into_owned(),
            play_mode: self.play_mode,
            volume: self.volume,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SoundDef {
    pub id: String,
    pub path: String,
    pub play_mode: PlayMode,
    pub volume: f32,
}

pub fn sanitize_sounds(entries: Vec<SoundEntry>) -> Vec<SoundEntry> {
    let mut seen: HashSet<String> = HashSet::new();
    entries
        .into_iter()
        .filter(|entry| !entry.id.trim().is_empty() && !entry.file.trim().is_empty())
        .map(SoundEntry::sanitized)
        .filter(|entry| seen.insert(entry.id.clone()))
        .take(MAX_SOUNDS)
        .collect()
}

pub fn sound_id_hash(id: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in id.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    if hash == 0 { 1 } else { hash }
}

pub fn next_sound_id(entries: &[SoundEntry]) -> String {
    let highest = entries
        .iter()
        .filter_map(|entry| entry.id.strip_prefix(ID_PREFIX))
        .filter_map(|suffix| suffix.parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    format!("{ID_PREFIX}{}", highest + 1)
}

pub fn sound_name_from_path(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().trim().to_owned())
        .filter(|stem| !stem.is_empty())
        .unwrap_or_else(|| FALLBACK_NAME.to_owned())
}

fn extension_lower(path: &Path) -> Option<String> {
    path.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
}

pub fn is_supported_sound(path: &Path) -> bool {
    extension_lower(path).is_some_and(|ext| SOUND_EXTENSIONS.contains(&ext.as_str()))
}

pub fn is_supported_image(path: &Path) -> bool {
    extension_lower(path).is_some_and(|ext| IMAGE_EXTENSIONS.contains(&ext.as_str()))
}

fn sanitize_file_stem(stem: &str) -> String {
    let cleaned: String = stem
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .take(MAX_STEM_CHARS)
        .collect();
    let trimmed = cleaned.trim().to_owned();
    if trimmed.is_empty() {
        return FALLBACK_STEM.to_owned();
    }
    if RESERVED_NAMES.contains(&trimmed.to_ascii_uppercase().as_str()) {
        return format!("{trimmed}_");
    }
    trimmed
}

fn compose_file_name(stem: &str, ext: &str, suffix: u32) -> String {
    let numbered = if suffix <= 1 {
        stem.to_owned()
    } else {
        format!("{stem}-{suffix}")
    };
    if ext.is_empty() {
        numbered
    } else {
        format!("{numbered}.{ext}")
    }
}

pub fn unique_file_name(stem: &str, ext: &str, exists: impl Fn(&str) -> bool) -> String {
    let base = sanitize_file_stem(stem);
    let ext = ext.trim_start_matches('.').to_ascii_lowercase();
    let mut suffix = 1u32;
    loop {
        let candidate = compose_file_name(&base, &ext, suffix);
        if !exists(&candidate) {
            return candidate;
        }
        suffix += 1;
    }
}

pub fn import_file(src: &Path, dir: &Path) -> io::Result<String> {
    fs::create_dir_all(dir)?;
    let stem = src
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = src
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = unique_file_name(&stem, &ext, |candidate| dir.join(candidate).exists());
    fs::copy(src, dir.join(&name))?;
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn entry(id: &str, file: &str) -> SoundEntry {
        SoundEntry {
            id: id.to_owned(),
            name: String::new(),
            file: file.to_owned(),
            ..SoundEntry::default()
        }
    }

    #[test]
    fn sound_name_is_file_name_without_extension() {
        assert_eq!(sound_name_from_path(Path::new("/music/Air Horn.mp3")), "Air Horn");
        assert_eq!(sound_name_from_path(Path::new("clip.final.OGG")), "clip.final");
        assert_eq!(sound_name_from_path(Path::new("  spaced  .wav")), "spaced");
        assert_eq!(sound_name_from_path(Path::new("")), "Sound");
    }

    #[test]
    fn unique_file_name_numbers_collisions_and_sanitizes() {
        let taken = ["boom.wav".to_owned(), "boom-2.wav".to_owned()];
        let exists = |name: &str| taken.iter().any(|t| t == name);
        assert_eq!(unique_file_name("boom", "WAV", exists), "boom-3.wav");
        assert_eq!(unique_file_name("fresh", ".mp3", exists), "fresh.mp3");
        assert_eq!(unique_file_name("a/b:c*d", "ogg", |_| false), "a_b_c_d.ogg");
        assert_eq!(unique_file_name("   ", "ogg", |_| false), "sound.ogg");
        assert_eq!(unique_file_name("con", "wav", |_| false), "con_.wav");
        assert_eq!(unique_file_name("noext", "", |_| false), "noext");
    }

    #[test]
    fn unique_file_name_is_deterministic_for_repeated_imports() {
        let mut taken: Vec<String> = Vec::new();
        for _ in 0..4 {
            let name = unique_file_name("same", "wav", |c| taken.iter().any(|t| t == c));
            taken.push(name);
        }
        assert_eq!(taken, ["same.wav", "same-2.wav", "same-3.wav", "same-4.wav"]);
    }

    #[test]
    fn import_file_copies_into_unique_names() {
        let root = std::env::temp_dir().join(format!("voise_sb_import_{}", std::process::id()));
        let src_dir = root.join("src");
        let dest_dir = root.join("sounds");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&src_dir).expect("mkdir");
        let src: PathBuf = src_dir.join("Honk.MP3");
        fs::write(&src, b"abc").expect("write");

        let first = import_file(&src, &dest_dir).expect("first import");
        let second = import_file(&src, &dest_dir).expect("second import");
        assert_eq!(first, "Honk.mp3");
        assert_eq!(second, "Honk-2.mp3");
        assert_eq!(fs::read(dest_dir.join(&second)).expect("read"), b"abc");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn extension_checks_ignore_case() {
        assert!(is_supported_sound(Path::new("a.WAV")));
        assert!(is_supported_sound(Path::new("a.flac")));
        assert!(!is_supported_sound(Path::new("a.txt")));
        assert!(!is_supported_sound(Path::new("a")));
        assert!(is_supported_image(Path::new("a.JPG")));
        assert!(!is_supported_image(Path::new("a.gif")));
    }

    #[test]
    fn next_sound_id_follows_highest_numeric_suffix() {
        assert_eq!(next_sound_id(&[]), "snd-1");
        let list = [entry("snd-3", "a.wav"), entry("custom", "b.wav"), entry("snd-1", "c.wav")];
        assert_eq!(next_sound_id(&list), "snd-4");
    }

    #[test]
    fn sound_id_hash_is_stable_and_nonzero() {
        assert_eq!(sound_id_hash("snd-1"), sound_id_hash("snd-1"));
        assert_ne!(sound_id_hash("snd-1"), sound_id_hash("snd-2"));
        assert_ne!(sound_id_hash(""), 0);
    }

    #[test]
    fn sanitize_sounds_drops_invalid_and_duplicate_entries() {
        let bad_volume = SoundEntry {
            volume: f32::NAN,
            ..entry("snd-2", "b.wav")
        };
        let loud = SoundEntry {
            volume: 900.0,
            name: "  Loud  ".to_owned(),
            ..entry("snd-3", "c.wav")
        };
        let list = sanitize_sounds(vec![
            entry("snd-1", "a.wav"),
            entry("snd-1", "dup.wav"),
            entry("", "no-id.wav"),
            entry("snd-9", ""),
            bad_volume,
            loud,
        ]);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].name, "a");
        assert_eq!(list[1].volume, DEFAULT_SOUND_VOLUME);
        assert_eq!(list[2].volume, 100.0);
        assert_eq!(list[2].name, "Loud");
    }

    #[test]
    fn to_def_joins_sounds_dir() {
        let e = entry("snd-1", "a.wav");
        let def = e.to_def(Path::new("sounds"));
        assert_eq!(def.id, "snd-1");
        assert_eq!(Path::new(&def.path), Path::new("sounds").join("a.wav"));
    }
}
