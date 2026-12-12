use flate2::Crc;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const LOCAL: u32 = 0x0403_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const END: u32 = 0x0605_4b50;
const DEFLATE: u16 = 8;
const STORED: u16 = 0;
const DOS_DATE: u16 = (1 << 5) | 1;
const END_SEARCH: u64 = 256 * 1024;

pub fn append(out: &mut Vec<u8>, files: &[(&str, &[u8])]) -> io::Result<()> {
    let too_big = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "too large for a ZIP without ZIP64",
        )
    };
    let offset = |n: usize| u32::try_from(n).map_err(|_| too_big());
    let mut central = Vec::new();
    for (name, data) in files {
        let mut crc = Crc::new();
        crc.update(data);
        let mut deflate =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        deflate.write_all(data)?;
        let packed = deflate.finish()?;
        let (size, packed_size, at) = (
            offset(data.len())?,
            offset(packed.len())?,
            offset(out.len())?,
        );
        let name_len = u16::try_from(name.len()).map_err(|_| too_big())?;
        out.extend_from_slice(&LOCAL.to_le_bytes());
        for v in [20u16, 0, DEFLATE, 0, DOS_DATE] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for v in [crc.sum(), packed_size, size] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&packed);
        central.extend_from_slice(&CENTRAL.to_le_bytes());
        for v in [20u16, 20, 0, DEFLATE, 0, DOS_DATE] {
            central.extend_from_slice(&v.to_le_bytes());
        }
        for v in [crc.sum(), packed_size, size] {
            central.extend_from_slice(&v.to_le_bytes());
        }
        for v in [name_len, 0, 0, 0, 0] {
            central.extend_from_slice(&v.to_le_bytes());
        }
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&at.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let count = u16::try_from(files.len()).map_err(|_| too_big())?;
    let (central_at, central_len) = (offset(out.len())?, offset(central.len())?);
    out.extend_from_slice(&central);
    out.extend_from_slice(&END.to_le_bytes());
    for v in [0u16, 0, count, count] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&central_len.to_le_bytes());
    out.extend_from_slice(&central_at.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    Ok(())
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub size: u64,
    packed_size: u64,
    crc: u32,
    method: u16,
    header_at: u64,
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

fn damaged() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "the archive is damaged")
}

pub fn entries(path: &Path) -> io::Result<Vec<Entry>> {
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    let tail_len = len.min(END_SEARCH);
    let mut tail = vec![0u8; tail_len as usize];
    file.seek(SeekFrom::Start(len - tail_len))?;
    file.read_exact(&mut tail)?;
    let end = (0..tail.len().saturating_sub(21)).rev().find_map(|i| {
        if u32_at(&tail, i)? != END {
            return None;
        }
        let (count, dir_len, dir_at) = (
            u16_at(&tail, i + 10)?,
            u32_at(&tail, i + 12)? as u64,
            u32_at(&tail, i + 16)? as u64,
        );
        let end_at = len - tail_len + i as u64;
        (dir_at + dir_len == end_at).then_some((count, dir_len, dir_at))
    });
    let Some((count, dir_len, dir_at)) = end else {
        return Ok(Vec::new());
    };
    let mut dir = vec![0u8; dir_len as usize];
    file.seek(SeekFrom::Start(dir_at))?;
    file.read_exact(&mut dir)?;
    let mut out = Vec::new();
    let mut i = 0;
    for _ in 0..count {
        let read = || -> Option<(Entry, usize)> {
            if u32_at(&dir, i)? != CENTRAL {
                return None;
            }
            let (name_len, extra_len, comment_len) = (
                u16_at(&dir, i + 28)? as usize,
                u16_at(&dir, i + 30)? as usize,
                u16_at(&dir, i + 32)? as usize,
            );
            let name = String::from_utf8(dir.get(i + 46..i + 46 + name_len)?.to_vec()).ok()?;
            let entry = Entry {
                name,
                method: u16_at(&dir, i + 10)?,
                crc: u32_at(&dir, i + 16)?,
                packed_size: u32_at(&dir, i + 20)? as u64,
                size: u32_at(&dir, i + 24)? as u64,
                header_at: u32_at(&dir, i + 42)? as u64,
            };
            (entry.header_at + entry.packed_size <= dir_at)
                .then_some((entry, 46 + name_len + extra_len + comment_len))
        };
        let (entry, step) = read().ok_or_else(damaged)?;
        out.push(entry);
        i += step;
    }
    Ok(out)
}

pub struct Reader {
    inner: Box<dyn Read>,
    crc: Crc,
    left: u64,
    expected_crc: u32,
}

impl Reader {
    pub fn open(path: &Path, entry: &Entry) -> io::Result<Self> {
        let mut file = File::open(path)?;
        file.seek(SeekFrom::Start(entry.header_at))?;
        let mut header = [0u8; 30];
        file.read_exact(&mut header)?;
        if u32_at(&header, 0) != Some(LOCAL) {
            return Err(damaged());
        }
        let skip = u16_at(&header, 26).unwrap_or(0) as u64 + u16_at(&header, 28).unwrap_or(0) as u64;
        file.seek(SeekFrom::Current(skip as i64))?;
        let data = file.take(entry.packed_size);
        let inner: Box<dyn Read> = match entry.method {
            DEFLATE => Box::new(flate2::read::DeflateDecoder::new(io::BufReader::new(data))),
            STORED => Box::new(io::BufReader::new(data)),
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "the archive uses an unknown compression",
                ));
            }
        };
        Ok(Self {
            inner,
            crc: Crc::new(),
            left: entry.size,
            expected_crc: entry.crc,
        })
    }
}

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let want = buf.len().min(usize::try_from(self.left).unwrap_or(usize::MAX));
        let n = if want == 0 {
            0
        } else {
            self.inner.read(&mut buf[..want])?
        };
        self.crc.update(&buf[..n]);
        self.left -= n as u64;
        if n == 0 && (self.left != 0 || self.crc.sum() != self.expected_crc) {
            return Err(damaged());
        }
        Ok(n)
    }
}

pub fn safe_relative(name: &str) -> Option<PathBuf> {
    let name = name.replace('\\', "/");
    let mut out = PathBuf::new();
    for part in name.split('/') {
        match part {
            "" | "." => {}
            ".." => return None,
            p if p.contains(':') => return None,
            p => out.push(p),
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

pub fn extract_all(zip: &Path, dest: &Path) -> io::Result<Vec<PathBuf>> {
    let list = entries(zip)?;
    if list.is_empty() {
        return Err(damaged());
    }
    std::fs::create_dir_all(dest)?;
    let mut written = Vec::new();
    for entry in &list {
        let Some(relative) = safe_relative(&entry.name) else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the archive holds an unsafe file name",
            ));
        };
        let target = dest.join(relative);
        if entry.name.ends_with('/') || entry.name.ends_with('\\') {
            std::fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut reader = Reader::open(zip, entry)?;
        let mut file = File::create(&target)?;
        io::copy(&mut reader, &mut file)?;
        file.flush()?;
        written.push(target);
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str, bytes: &[u8]) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "voise-archive-test-{}-{name}",
            std::process::id()
        ));
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn read_all(path: &Path, entry: &Entry) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        Reader::open(path, entry)?.read_to_end(&mut out)?;
        Ok(out)
    }

    #[test]
    fn programs_appended_to_the_installer_come_back_out() {
        let program: Vec<u8> = (0..300_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let small = b"uninstaller".to_vec();
        let mut setup = b"MZ the installer program itself".to_vec();
        append(
            &mut setup,
            &[("voise.exe", &program), ("voise-uninstall.exe", &small)],
        )
        .unwrap();
        let path = temp_file("ok.exe", &setup);
        let list = entries(&path).unwrap();
        assert_eq!(
            list.iter()
                .map(|e| (e.name.as_str(), e.size))
                .collect::<Vec<_>>(),
            [("voise.exe", 300_000), ("voise-uninstall.exe", 11)]
        );
        assert_eq!(read_all(&path, &list[0]).unwrap(), program);
        assert_eq!(read_all(&path, &list[1]).unwrap(), small);

        let mut signed = setup.clone();
        signed.extend_from_slice(&[0u8; 9000]);
        let signed_path = temp_file("signed.exe", &signed);
        assert_eq!(entries(&signed_path).unwrap().len(), 2);
        let _ = std::fs::remove_file(signed_path);

        let mut broken = setup.clone();
        let at = list[0].header_at as usize + 30 + "voise.exe".len() + 100;
        broken[at] ^= 0x40;
        let broken_path = temp_file("broken.exe", &broken);
        assert!(read_all(&broken_path, &list[0]).is_err());
        let _ = std::fs::remove_file(broken_path);
        let cut_path = temp_file("cut.exe", &setup[..setup.len() / 2]);
        assert!(entries(&cut_path).unwrap().is_empty());
        let _ = std::fs::remove_file(cut_path);
        let _ = std::fs::remove_file(path);

        let bare = temp_file("bare.exe", b"MZ just the program");
        assert!(entries(&bare).unwrap().is_empty());
        let _ = std::fs::remove_file(bare);
    }

    #[test]
    fn a_plain_zip_is_extracted_with_every_file() {
        let first: Vec<u8> = (0..70_000u32).map(|i| (i % 13) as u8).collect();
        let second = b"driver".to_vec();
        let mut zip = Vec::new();
        append(
            &mut zip,
            &[("setup_x64.exe", &first), ("inner/readme.txt", &second)],
        )
        .unwrap();
        let path = temp_file("plain.zip", &zip);
        let dest = std::env::temp_dir().join(format!("voise-extract-test-{}", std::process::id()));
        let written = extract_all(&path, &dest).unwrap();
        assert_eq!(written.len(), 2);
        assert_eq!(std::fs::read(dest.join("setup_x64.exe")).unwrap(), first);
        assert_eq!(
            std::fs::read(dest.join("inner").join("readme.txt")).unwrap(),
            second
        );
        let _ = std::fs::remove_dir_all(&dest);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn unsafe_names_are_refused() {
        assert_eq!(safe_relative("a/b.txt"), Some(PathBuf::from("a").join("b.txt")));
        assert_eq!(safe_relative("dir\\file.exe"), Some(PathBuf::from("dir").join("file.exe")));
        assert_eq!(safe_relative("../evil.exe"), None);
        assert_eq!(safe_relative("a/../../evil.exe"), None);
        assert_eq!(safe_relative("C:/evil.exe"), None);
        assert_eq!(safe_relative(""), None);
        let mut zip = Vec::new();
        append(&mut zip, &[("../evil.exe", b"x")]).unwrap();
        let path = temp_file("evil.zip", &zip);
        let dest = std::env::temp_dir().join(format!("voise-evil-test-{}", std::process::id()));
        assert!(extract_all(&path, &dest).is_err());
        let _ = std::fs::remove_dir_all(&dest);
        let _ = std::fs::remove_file(path);
    }
}
