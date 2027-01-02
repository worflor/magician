//! A VPK writer that can write a pak wrong in one chosen way. `vpk::write` stays the only writer of a mod that ships:
//! it has no such choices, and nothing outside this crate uses this one.

use std::collections::BTreeMap;

/// One file of a pak, and what is odd about its entry.
#[derive(Clone, Debug)]
pub struct File {
    pub path: String,
    pub data: Vec<u8>,
    /// The checksum the entry states, when it is not the file's own.
    pub crc: Option<u32>,
    /// How many of its first bytes are kept in the directory (Valve's paks do this with small files).
    pub preload: usize,
    /// The numbered part the entry says its bytes are in (`pakNN_000.vpk` for 0): `Pak::part` writes it.
    pub archive: Option<u16>,
}

impl File {
    pub fn new(path: &str, data: Vec<u8>) -> File {
        File { path: path.to_string(), data, crc: None, preload: 0, archive: None }
    }
}

/// A missing part of a path is written as one space.
fn or_space(part: &str) -> &str {
    if part.is_empty() { " " } else { part }
}

/// A pak's files and its shape.
#[derive(Clone, Debug)]
pub struct Pak {
    /// The file name, `pakNN_dir.vpk` unless the name is what is wrong.
    pub name: String,
    pub files: Vec<File>,
    /// 1 or 2.
    pub version: u32,
    /// Keep only this many bytes, as a download that stopped does.
    pub cut: Option<usize>,
    /// The bytes to give, when nothing was done to the pak.
    pub raw: Option<Vec<u8>>,
    /// Its numbered parts did not come with it.
    pub alone: bool,
}

impl Pak {
    pub fn new(name: &str, files: Vec<File>) -> Pak {
        Pak { name: name.to_string(), files, version: 2, cut: None, raw: None, alone: false }
    }

    /// The files as the directory lists them: by extension, then folder, then name.
    fn sorted(&self) -> Vec<&File> {
        let mut files: Vec<&File> = self.files.iter().collect();
        files.sort_by_key(|f| {
            let (dir, file) = f.path.rsplit_once('/').unwrap_or(("", &f.path));
            let (name, ext) = file.rsplit_once('.').unwrap_or((file, ""));
            (or_space(ext).to_string(), or_space(dir).to_string(), or_space(name).to_string())
        });
        files
    }

    /// The numbered parts its entries point into, by file name, with their bytes.
    pub fn parts(&self) -> Vec<(String, Vec<u8>)> {
        let mut parts: BTreeMap<u16, Vec<u8>> = BTreeMap::new();
        for f in self.sorted() {
            if let Some(n) = f.archive {
                parts.entry(n).or_default().extend(&f.data[f.preload.min(f.data.len())..]);
            }
        }
        let stem = self.name.strip_suffix("_dir.vpk").unwrap_or(&self.name);
        parts.into_iter().map(|(n, bytes)| (format!("{stem}_{n:03}.vpk"), bytes)).collect()
    }

    pub fn bytes(&self) -> Vec<u8> {
        if let Some(raw) = &self.raw {
            return raw.clone();
        }
        // extension -> folder -> (name, file), sorted, so the same files are always the same bytes
        let mut tree: BTreeMap<&str, BTreeMap<&str, BTreeMap<&str, &File>>> = BTreeMap::new();
        for f in &self.files {
            let (dir, file) = f.path.rsplit_once('/').unwrap_or(("", &f.path));
            let (name, ext) = file.rsplit_once('.').unwrap_or((file, ""));
            tree.entry(or_space(ext)).or_default().entry(or_space(dir)).or_default().insert(or_space(name), f);
        }
        let (mut dirs, mut data): (Vec<u8>, Vec<u8>) = (Vec::new(), Vec::new());
        let mut in_part: BTreeMap<u16, u32> = BTreeMap::new();
        let text = |out: &mut Vec<u8>, s: &str| {
            out.extend(s.as_bytes());
            out.push(0);
        };
        for (ext, folders) in &tree {
            text(&mut dirs, ext);
            for (dir, names) in folders {
                text(&mut dirs, dir);
                for (name, f) in names {
                    let (early, rest) = f.data.split_at(f.preload.min(f.data.len()));
                    text(&mut dirs, name);
                    dirs.extend(f.crc.unwrap_or_else(|| vpk::crc32(&f.data)).to_le_bytes());
                    dirs.extend((early.len() as u16).to_le_bytes());
                    dirs.extend(f.archive.unwrap_or(vpk::INLINE_ARCHIVE).to_le_bytes());
                    let at = match f.archive {
                        Some(n) => {
                            let end = in_part.entry(n).or_default();
                            *end += rest.len() as u32;
                            *end - rest.len() as u32
                        }
                        None => data.len() as u32,
                    };
                    dirs.extend(at.to_le_bytes());
                    dirs.extend((rest.len() as u32).to_le_bytes());
                    dirs.extend(0xFFFFu16.to_le_bytes());
                    dirs.extend(early);
                    if f.archive.is_none() {
                        data.extend(rest);
                    }
                }
                dirs.push(0);
            }
            dirs.push(0);
        }
        dirs.push(0);
        let mut out = Vec::new();
        out.extend(vpk::SIGNATURE.to_le_bytes());
        out.extend(self.version.to_le_bytes());
        out.extend((dirs.len() as u32).to_le_bytes());
        if self.version == 2 {
            out.extend((data.len() as u32).to_le_bytes());
            out.extend([0u8; 12]); // no MD5 or signature sections
        }
        out.extend(dirs);
        out.extend(data);
        out.truncate(self.cut.unwrap_or(usize::MAX));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_pak_is_the_one_magician_packs() {
        let files = vec![("b/two.vtex_c".to_string(), vec![1, 2, 3]), ("a.txt".to_string(), b"hi".to_vec()), ("a/one.vtex_c".to_string(), vec![9; 40])];
        let out = std::env::temp_dir().join(format!("magician-specimen-pak-{}_dir.vpk", std::process::id()));
        vpk::write(&out, &files).unwrap();
        let ours = Pak::new("pak01_dir.vpk", files.into_iter().map(|(p, d)| File::new(&p, d)).collect()).bytes();
        assert_eq!(ours, std::fs::read(&out).unwrap());
        let _ = std::fs::remove_file(out);
    }

    #[test]
    fn a_pak_in_parts_reads_back_whole_with_its_part_and_not_without_it() {
        let dir = std::env::temp_dir().join(format!("magician-specimen-parts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = Pak::new("pak01_dir.vpk", vec![File::new("b/two.txt", vec![1, 2, 3]), File::new("a/one.txt", vec![9; 40])]);
        p.files.iter_mut().for_each(|f| f.archive = Some(0));
        std::fs::write(dir.join(&p.name), p.bytes()).unwrap();
        let read = || vpk::Vpk::open(dir.join("pak01_dir.vpk")).and_then(|v| v.read(v.entries.iter().find(|e| e.path == "b/two.txt").unwrap()));
        assert!(read().is_err());
        for (name, bytes) in p.parts() {
            assert_eq!(name, "pak01_000.vpk");
            std::fs::write(dir.join(name), bytes).unwrap();
        }
        assert_eq!(read().unwrap(), vec![1, 2, 3]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
