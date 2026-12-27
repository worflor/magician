//! Taking the paks out of a download: a mod site's `.zip`, `.7z` or `.rar` holds one or more VPKs and, often, a readme
//! or a preview image. `magician init <archive>` uses this to put the VPKs, and nothing else, into the mod's folder.
//!
//! A zip is read here (stored and deflated members, each checked against its CRC). Any other archive goes through
//! `bsdtar` (libarchive), which Windows 10 and later ship as `tar.exe` and Linux has as `bsdtar` (`libarchive-tools`);
//! when there is none, the message says so and how to unpack it by hand. Nothing in an archive is ever run. Only a
//! member's file name is used, and only when it is one plain file name, so a path in an archive can't write outside the
//! folder; a file is made new, never written over one; and what comes out is bounded, whatever the archive says.

use std::path::{Path, PathBuf};

/// What came out of an archive: the VPKs written (in member order) and every other member, left in the archive.
#[derive(Debug, Default, PartialEq)]
pub struct Unpacked {
    pub vpks: Vec<PathBuf>,
    pub left: Vec<String>,
    /// What a maker or a manager should know about the archive itself: an entry that leads outside its folder, a link,
    /// a program, an archive in the archive, a gameinfo.gi. None of them is ever taken out.
    pub notes: Vec<String>,
}

/// The largest member taken out: a VPK past this is not a mod, and a member that claims more is refused before it is read.
const MAX_MEMBER: u64 = 4 << 30;
/// The most taken out of one archive, all members together.
const MAX_TOTAL: u64 = 8 << 30;
/// The longest a tar may take over one member, in seconds.
const TAR_SECONDS: u64 = 600;

const ENDINGS: [&str; 8] = [".zip", ".7z", ".rar", ".tar", ".tar.gz", ".tgz", ".tar.xz", ".tar.bz2"];

/// Whether `p` is an archive `init` can take paks out of, by its extension.
pub fn is_archive(p: &Path) -> bool {
    let n = p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    ENDINGS.iter().any(|e| n.ends_with(e))
}

/// An archive's name without its ending: `x_1.0.6.tar.gz` is `x_1.0.6`.
pub fn stem(name: &str) -> &str {
    let lower = name.to_ascii_lowercase();
    ENDINGS.iter().filter(|e| lower.ends_with(*e)).max_by_key(|e| e.len()).map_or(name, |e| &name[..name.len() - e.len()])
}

/// The last component of a member's name, whichever separator the archive used.
fn base(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

fn is_vpk(name: &str) -> bool {
    base(name).to_ascii_lowercase().ends_with(".vpk")
}

/// What macOS puts beside a file in a zip: `__MACOSX/._pak01_dir.vpk` has a pak's name and holds the Finder's notes.
fn is_mac_note(name: &str) -> bool {
    base(name).starts_with("._") && !is_vpk(name)
}

/// Whether these bytes are what a Mac writes beside a file (AppleDouble). A pak is told from one by this and never by its
/// name: a mod manager gives any `.vpk` a slot, whatever it was called.
fn is_apple_double(first: &[u8]) -> bool {
    first.starts_with(&[0x00, 0x05, 0x16, 0x07])
}

/// `is_apple_double` of a file on disk.
pub fn is_mac_file(p: &Path) -> bool {
    let mut first = [0u8; 4];
    std::fs::File::open(p).and_then(|mut f| std::io::Read::read_exact(&mut f, &mut first)).is_ok() && is_apple_double(&first)
}

/// Whether a file beside a pak is only something to read or look at (a readme, a preview, a licence, what an operating
/// system leaves behind), by its name. The game takes nothing from one, so it needs nobody's judgement. Text under `cfg/`
/// or `scripts/` is the game's settings whatever it is called.
pub fn is_document(name: &str) -> bool {
    const DOCUMENTS: [&str; 24] = [
        "txt", "md", "rst", "rtf", "pdf", "docx", "odt", "nfo", "html", "htm", "png", "jpg", "jpeg", "webp", "gif", "avif", "bmp", "svg", "mp4", "webm", "json", "toml", "csv", "sha256",
    ];
    let lower = name.to_ascii_lowercase().replace('\\', "/");
    if is_mac_note(name) {
        return true;
    }
    if lower.split('/').rev().skip(1).any(|dir| matches!(dir, "cfg" | "scripts")) {
        return false;
    }
    let file = base(&lower);
    match file.rsplit_once('.') {
        Some((_, ext)) => DOCUMENTS.contains(&ext) || matches!(file, ".ds_store" | "thumbs.db" | "desktop.ini"),
        None => matches!(file, "license" | "licence" | "readme" | "credits" | "changelog" | "notice" | "copying"),
    }
}

/// What to say of an entry that is not a pak, by its name.
fn note(name: &str) -> Option<String> {
    let lower = base(name).to_ascii_lowercase();
    let ends = |list: &[&str]| list.iter().any(|e| lower.ends_with(e));
    let outside = name.starts_with(['/', '\\']) || name.get(1..2) == Some(":") || name.split(['/', '\\']).any(|p| p == "..");
    let why = match () {
        _ if outside => "leads outside the folder it is unpacked into: no tool writes such a name by accident",
        _ if is_mac_note(name) => return None,
        _ if ends(&[".zip", ".7z", ".rar"]) => "is an archive of its own: unpack it and give init that one, if the paks are in it",
        _ if ends(&[".exe", ".bat", ".cmd", ".ps1", ".msi", ".scr", ".vbs", ".dll"]) => "is a program: a mod has no use for one",
        _ if lower == "gameinfo.gi" => "is a file of the game's, which its updates change: an old copy can stop it from starting",
        _ => return None,
    };
    Some(format!("{name} {why}"))
}

/// What a file that is not a zip is, by its first bytes.
fn not_a_zip(d: &[u8]) -> String {
    match d {
        [0x34, 0x12, 0xAA, 0x55, ..] => "not a zip: it is a pak with the wrong extension, so rename it to pakNN_dir.vpk".into(),
        [b'P', b'K', 3, 4, ..] => "not a whole zip: its list of files, which comes last, is missing, so the download stopped early".into(),
        [b'7', b'z', 0xBC, 0xAF, ..] => "not a zip: it is a 7z with the wrong extension, so rename it to .7z".into(),
        [b'R', b'a', b'r', b'!', ..] => "not a zip: it is a RAR with the wrong extension, so rename it to .rar".into(),
        _ => "not a zip (no end of central directory)".into(),
    }
}

/// Members of one name in two places would be written over each other: say which, and stop.
fn one_of_each(names: &[String]) -> Result<(), String> {
    let mut seen: std::collections::BTreeMap<String, &str> = Default::default();
    for n in names.iter().filter(|n| is_vpk(n)) {
        if let Some(first) = seen.insert(base(n).to_ascii_lowercase(), n) {
            return Err(format!("two paks named {} in the archive ({first} and {n}): unpack it yourself and give each its own folder", base(n)));
        }
    }
    Ok(())
}

/// The file name a member is written under: its last component, when that is one plain name on every system.
pub(crate) fn plain_name(member: &str) -> Result<&str, String> {
    let name = base(member);
    let stem = name.split('.').next().unwrap_or("").trim_end_matches(' ').to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || ["COM", "LPT"].iter().any(|d| stem.strip_prefix(d).is_some_and(|n| n.chars().count() == 1 && "0123456789\u{b9}\u{b2}\u{b3}".contains(n)));
    let plain = !matches!(name, "" | "." | "..") && !name.ends_with(['.', ' ']) && !name.chars().any(|c| c.is_control() || ":<>\"|?*".contains(c));
    match plain && !device {
        true => Ok(name),
        false => Err(format!("{member:?} is no plain file name (a drive or stream colon, a device's name, a trailing dot or space), so nothing is taken out")),
    }
}

/// Where the paks of an archive go.
#[derive(Clone, Copy, PartialEq)]
enum Layout {
    /// All into the folder, so two of one name are refused.
    OneFolder,
    /// The nth pak of a name into the folder `n`: variants of a skin, each with its own parts.
    Numbered,
}

/// Take every VPK out of `archive` into `into` (which must exist), by its file name only.
pub fn unpack_vpks(archive: &Path, into: &Path) -> Result<Unpacked, String> {
    unpack(archive, into, Layout::OneFolder)
}

/// `unpack_vpks`, for an archive that may hold two paks of one name (a skin's variants): each goes into a numbered
/// folder of its own.
pub fn unpack_each(archive: &Path, into: &Path) -> Result<Unpacked, String> {
    unpack(archive, into, Layout::Numbered)
}

/// Where each of `members` (the paks to take out) goes. Says why when one of them can't go anywhere.
fn places(members: &[&str], into: &Path, layout: Layout) -> Result<Vec<PathBuf>, String> {
    if layout == Layout::OneFolder {
        one_of_each(&members.iter().map(|m| m.to_string()).collect::<Vec<_>>())?;
    }
    let mut taken: std::collections::BTreeMap<String, usize> = Default::default();
    members
        .iter()
        .map(|m| {
            let name = plain_name(m)?;
            Ok(match layout {
                Layout::OneFolder => into.join(name),
                Layout::Numbered => {
                    let n = taken.entry(name.to_ascii_lowercase()).or_default();
                    *n += 1;
                    into.join(n.to_string()).join(name)
                }
            })
        })
        .collect()
}

/// A new file at `dest`, in a folder made for it when the layout numbers them: never one that is there already.
fn create(dest: &Path) -> Result<std::fs::File, String> {
    if let Some(d) = dest.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    std::fs::OpenOptions::new().write(true).create_new(true).open(dest).map_err(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => format!("{} is there already, and nothing is written over", dest.display()),
        _ => format!("{}: {e}", dest.display()),
    })
}

/// Write the paks one by one with `write`, which puts member `i` into the file at its place. A failure removes what
/// this call made, and nothing else.
fn take_out(places: &[PathBuf], mut write: impl FnMut(usize, std::fs::File, &Path) -> Result<(), String>) -> Result<(), String> {
    for (i, dest) in places.iter().enumerate() {
        let made = create(dest).and_then(|f| write(i, f, dest).inspect_err(|_| drop(std::fs::remove_file(dest))));
        if let Err(e) = made {
            places[..i].iter().for_each(|p| drop(std::fs::remove_file(p)));
            return Err(e);
        }
    }
    Ok(())
}

fn unpack(archive: &Path, into: &Path, layout: Layout) -> Result<Unpacked, String> {
    if !archive.to_string_lossy().to_ascii_lowercase().ends_with(".zip") {
        return with_bsdtar(archive, into, layout);
    }
    let said = |e: String| format!("{}: {e}", archive.display());
    let data = std::fs::read(archive).map_err(|e| said(e.to_string()))?;
    let members = zip_members(&data).map_err(said)?;
    let mut out = Unpacked::default();
    let mut wanted = Vec::new();
    for m in &members {
        if m.link {
            out.notes.push(format!("{} is a link, and a mod has no use for one", m.name));
            continue;
        }
        out.notes.extend(note(&m.name));
        if m.name.ends_with('/') {
            continue;
        }
        // the notes of a Mac are a few hundred bytes; one that doesn't unpack is taken for a pak, and said there
        let notes = base(&m.name).starts_with("._") && m.size < 1 << 20 && zip_read(&data, m).is_ok_and(|b| is_apple_double(&b));
        match is_vpk(&m.name) && !notes {
            true => wanted.push(m),
            false if notes => {}
            false => out.left.push(m.name.clone()),
        }
    }
    within_total(wanted.iter().map(|m| m.size)).map_err(said)?;
    out.vpks = places(&wanted.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), into, layout).map_err(said)?;
    take_out(&out.vpks, |i, mut file, dest| {
        let bytes = zip_read(&data, wanted[i]).map_err(|e| said(format!("{}: {e}", wanted[i].name)))?;
        std::io::Write::write_all(&mut file, &bytes).map_err(|e| format!("{}: {e}", dest.display()))
    })?;
    Ok(out)
}

/// Refuse an archive whose members say they hold more than [`MAX_TOTAL`] together.
fn within_total(sizes: impl Iterator<Item = u64>) -> Result<(), String> {
    let total = sizes.fold(0u64, u64::saturating_add);
    match total <= MAX_TOTAL {
        true => Ok(()),
        false => Err(format!("its members hold {total} bytes together: larger than any mod")),
    }
}

// ---------------------------------------------------------------------------------------------------------- zip

#[derive(Debug)]
pub(crate) struct Member {
    name: String,
    method: u16,
    crc: u32,
    packed: u64,
    size: u64,
    local: u64,
    /// Made on Unix, with the mode of a symbolic link.
    link: bool,
}

fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    d.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}
fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The central directory: every member's name, method, CRC, sizes and where its local header is.
pub(crate) fn zip_members(d: &[u8]) -> Result<Vec<Member>, String> {
    // The end record is in the last 64 KiB + 22 bytes (its comment is at most 64 KiB).
    let lo = d.len().saturating_sub(0xFFFF + 22);
    let ends: Vec<usize> = (lo..d.len().saturating_sub(21)).filter(|&i| u32_at(d, i) == Some(0x0605_4b50) && u16_at(d, i + 20).is_some_and(|n| i + 22 + n as usize == d.len())).collect();
    let eocd = *ends.last().ok_or_else(|| not_a_zip(d))?;
    if ends.len() > 1 {
        return Err("it has two lists of files, and which one a program reads is anyone's guess".into());
    }
    let count = u16_at(d, eocd + 10).ok_or("truncated end record")? as usize;
    let mut at = u32_at(d, eocd + 16).ok_or("truncated end record")? as usize;
    if count == 0xFFFF || at == 0xFFFF_FFFF {
        return Err("a zip64 archive (over 4 GB or 65535 members): unpack it yourself".into());
    }
    let mut out = Vec::with_capacity(count.min(4096));
    for _ in 0..count {
        if u32_at(d, at) != Some(0x0201_4b50) {
            return Err("a damaged central directory".into());
        }
        let field = |o: usize| u16_at(d, at + o).ok_or("truncated central directory");
        let word = |o: usize| u32_at(d, at + o).ok_or("truncated central directory");
        let (flags, method) = (field(8)?, field(10)?);
        let (crc, packed, size) = (word(16)?, word(20)? as u64, word(24)? as u64);
        let (name_len, extra_len, comment_len) = (field(28)? as usize, field(30)? as usize, field(32)? as usize);
        let local = word(42)? as u64;
        let raw = d.get(at + 46..at + 46 + name_len).ok_or("truncated member name")?;
        // bit 11: the name is UTF-8; otherwise it is code page 437, which is ASCII for every name a mod has
        let name = if flags & 0x800 != 0 { String::from_utf8_lossy(raw).into_owned() } else { raw.iter().map(|&b| if b < 0x80 { b as char } else { '_' }).collect() };
        if flags & 1 != 0 && is_vpk(&name) {
            return Err(format!("{name} is encrypted: unpack it yourself"));
        }
        let link = field(4)? >> 8 == 3 && word(38)? >> 28 == 0o12;
        // some programs go by the name beside the file, not the one in the list
        let there = usize::try_from(local).ok().filter(|&l| u32_at(d, l) == Some(0x0403_4b50)).and_then(|l| d.get(l + 30..l + 30 + u16_at(d, l + 26)? as usize));
        if there.is_some_and(|n| n != raw) {
            return Err(format!("{name} goes by another name inside the archive than in its list"));
        }
        out.push(Member { name, method, crc, packed, size, local, link });
        at += 46 + name_len + extra_len + comment_len;
    }
    // The list ends where the end record begins, and says of every file in the archive that it is there.
    if at != eocd {
        return Err(match u32_at(d, at) {
            Some(0x0201_4b50) => format!("its end record counts {count} file(s), and its list goes on after them: another program would find more"),
            _ => "there is something between its list of files and its end that this doesn't read: unpack it yourself".into(),
        });
    }
    if let Some(at) = unlisted(d, &out, u32_at(d, eocd + 16).unwrap_or(0) as usize) {
        return Err(format!("it holds a file that its list leaves out (at byte {at})"));
    }
    Ok(out)
}

/// Where a file begins that none of `members` is, in the part of the archive before its list.
fn unlisted(d: &[u8], members: &[Member], list: usize) -> Option<usize> {
    let mut spans: Vec<(usize, usize)> = members
        .iter()
        .filter_map(|m| {
            let at = usize::try_from(m.local).ok()?;
            Some((at, at + 30 + u16_at(d, at + 26)? as usize + u16_at(d, at + 28)? as usize + usize::try_from(m.packed).ok()?))
        })
        .collect();
    spans.sort();
    spans.push((list, list));
    let mut from = 0;
    for (at, end) in spans {
        if let Some(i) = d.get(from..at).and_then(|gap| gap.windows(4).position(|w| w == b"PK\x03\x04")) {
            return Some(from + i);
        }
        from = from.max(end);
    }
    None
}

/// Every file of a zip with its bytes, in the zip's order. Folders are left out; a link or an encrypted pak is an error.
pub(crate) fn zip_files(d: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let members = zip_members(d)?;
    if let Some(l) = members.iter().find(|m| m.link) {
        return Err(format!("{} is a link", l.name));
    }
    within_total(members.iter().map(|m| m.size))?;
    members.iter().filter(|m| !m.name.ends_with('/')).map(|m| Ok((m.name.clone(), zip_read(d, m).map_err(|e| format!("{}: {e}", m.name))?))).collect()
}

pub(crate) fn zip_read(d: &[u8], m: &Member) -> Result<Vec<u8>, String> {
    if m.size > MAX_MEMBER || m.packed > MAX_MEMBER {
        return Err(format!("{} bytes: larger than any mod", m.size.max(m.packed)));
    }
    let at = usize::try_from(m.local).map_err(|_| "member out of range")?;
    if u32_at(d, at) != Some(0x0403_4b50) {
        return Err("no local header where the directory says".into());
    }
    let start = at + 30 + u16_at(d, at + 26).ok_or("truncated local header")? as usize + u16_at(d, at + 28).ok_or("truncated local header")? as usize;
    let packed = d.get(start..start + m.packed as usize).ok_or("the member runs past the end of the archive")?;
    let bytes = match m.method {
        0 => packed.to_vec(),
        8 => mark::zlib::inflate_max(packed, m.size as usize)?,
        n => return Err(format!("compression method {n} is not one this reads (stored or deflate): unpack it yourself")),
    };
    if bytes.len() as u64 != m.size {
        return Err(format!("{} bytes, the directory says {}", bytes.len(), m.size));
    }
    if vpk::crc32(&bytes) != m.crc {
        return Err("its CRC does not match: a damaged download".into());
    }
    Ok(bytes)
}

// ------------------------------------------------------------------------------------------------------- bsdtar

/// A tar that reads `archive`: `bsdtar` where it is on PATH, else Windows' own `tar.exe` (which is bsdtar), else, for
/// a tar archive only, the system's `tar`. `None` when there is none: GNU tar reads no .7z or .rar.
fn bsdtar(archive: &Path) -> Option<PathBuf> {
    if crate::updateapply::run(std::process::Command::new("bsdtar").arg("--version"), Some(10)).is_ok_and(|r| r.ok) {
        return Some(PathBuf::from("bsdtar"));
    }
    let tar = crate::update::system_tool("tar");
    let n = archive.to_string_lossy().to_ascii_lowercase();
    (tar.is_absolute() || [".tar", ".tar.gz", ".tgz", ".tar.xz", ".tar.bz2"].iter().any(|e| n.ends_with(e))).then_some(tar)
}

fn with_bsdtar(archive: &Path, into: &Path, layout: Layout) -> Result<Unpacked, String> {
    let how = "a .7z or .rar needs bsdtar (Windows 10 and later have it as tar.exe; on Linux install libarchive-tools), or unpack it yourself and give init the .vpk";
    let tar = bsdtar(archive).ok_or_else(|| format!("{}: no bsdtar on this machine to read it: {how}", archive.display()))?;
    // GNU tar takes a member's name as it is and lists an odd one in quotes; bsdtar takes a pattern and lists it as it is
    let gnu = crate::updateapply::run(std::process::Command::new(&tar).arg("--version"), Some(10)).is_ok_and(|r| r.out.contains("GNU tar"));
    let mut list = std::process::Command::new(&tar);
    if gnu {
        list.arg("--quoting-style=literal");
    }
    let listed = crate::updateapply::run(list.arg("-tf").arg(archive), Some(120)).map_err(|e| format!("{} did not run ({e}): {how}", tar.display()))?;
    if !listed.ok {
        return Err(format!("{} could not read {}: {}; {how}", tar.display(), archive.display(), listed.err.trim()));
    }
    let names: Vec<String> = listed.out.lines().map(str::to_string).filter(|n| !n.is_empty()).collect();
    let mut out = Unpacked { left: names.iter().filter(|n| !n.ends_with('/') && !is_vpk(n)).cloned().collect(), notes: names.iter().filter_map(|n| note(n)).collect(), ..Default::default() };
    let wanted: Vec<&str> = names.iter().map(String::as_str).filter(|n| is_vpk(n) && !n.ends_with('/')).collect();
    out.vpks = places(&wanted, into, layout).map_err(|e| format!("{}: {e}", archive.display()))?;
    // one path twice would come out of the tar as one file after the other
    if let Some(twice) = wanted.iter().enumerate().find(|(i, n)| wanted[..*i].contains(n)) {
        return Err(format!("{}: {} is listed twice", archive.display(), twice.1));
    }
    let mut left = MAX_TOTAL;
    take_out(&out.vpks, |i, file, dest| {
        let most = left.min(MAX_MEMBER);
        left -= member_out((&tar, gnu), archive, wanted[i], file, dest, most)?;
        Ok(())
    })?;
    out.vpks.retain(|p| !(is_mac_file(p) && std::fs::remove_file(p).is_ok()));
    Ok(out)
}

/// One member of a tar-readable archive into `file`, which this made: the tar writes to it and nowhere else, and is
/// stopped when the file passes `most` bytes. Returns its length.
fn member_out((tar, gnu): (&Path, bool), archive: &Path, member: &str, file: std::fs::File, dest: &Path, most: u64) -> Result<u64, String> {
    use std::process::Stdio;
    let pattern: String = if gnu { member.into() } else { member.chars().flat_map(|c| "*?[]\\".contains(c).then_some('\\').into_iter().chain([c])).collect() };
    let mut child = std::process::Command::new(tar)
        .arg("-xOf")
        .arg(archive)
        .arg("--")
        .arg(pattern)
        .stdin(Stdio::null())
        .stdout(file)
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{} did not run ({e})", tar.display()))?;
    let started = std::time::Instant::now();
    let written = || std::fs::metadata(dest).map(|m| m.len()).map_err(|e| format!("{}: {e}", dest.display()));
    let done = loop {
        let done = child.try_wait().map_err(|e| e.to_string())?;
        let over = written()? > most;
        if over || (done.is_none() && started.elapsed().as_secs() > TAR_SECONDS) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(match over {
                true => format!("{}: {member} holds more than {most} bytes: larger than any mod", archive.display()),
                false => format!("{}: {member} took over {TAR_SECONDS} s to unpack", archive.display()),
            });
        }
        match done {
            Some(done) => break done,
            None => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    };
    let n = written()?;
    match done.success() && n > 0 {
        true => Ok(n),
        false => Err(format!("{} could not unpack {member} from {}", tar.display(), archive.display())),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A zip of `(name, data, deflate?)` members, written the way any zip tool writes one.
    pub(crate) fn zip(members: &[(&str, &[u8], bool)]) -> Vec<u8> {
        let (mut body, mut dir) = (Vec::new(), Vec::new());
        for (name, data, deflate) in members {
            let packed = if *deflate { mark::zlib::deflate(data) } else { data.to_vec() };
            let at = body.len() as u32;
            let head = |sig: u32, central: bool| {
                let mut h = sig.to_le_bytes().to_vec();
                if central {
                    h.extend(20u16.to_le_bytes());
                }
                h.extend(20u16.to_le_bytes());
                h.extend(0x800u16.to_le_bytes());
                h.extend((if *deflate { 8u16 } else { 0 }).to_le_bytes());
                h.extend([0u8; 4]);
                h.extend(vpk::crc32(data).to_le_bytes());
                h.extend((packed.len() as u32).to_le_bytes());
                h.extend((data.len() as u32).to_le_bytes());
                h.extend((name.len() as u16).to_le_bytes());
                h.extend(0u16.to_le_bytes());
                h
            };
            body.extend(head(0x0403_4b50, false));
            body.extend(name.as_bytes());
            body.extend(&packed);
            let mut c = head(0x0201_4b50, true);
            c.extend([0u8; 10]);
            c.extend(at.to_le_bytes());
            c.extend(name.as_bytes());
            dir.extend(c);
        }
        let (dir_at, dir_len) = (body.len() as u32, dir.len() as u32);
        body.extend(dir);
        body.extend(0x0605_4b50u32.to_le_bytes());
        body.extend([0u8; 4]);
        body.extend((members.len() as u16).to_le_bytes());
        body.extend((members.len() as u16).to_le_bytes());
        body.extend(dir_len.to_le_bytes());
        body.extend(dir_at.to_le_bytes());
        body.extend(0u16.to_le_bytes());
        body
    }

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("magician-archive-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_zip_gives_up_its_paks_and_nothing_else() {
        let d = scratch("zip");
        let big: Vec<u8> = (0..20000u32).map(|i| (i % 7) as u8).collect();
        let z = d.join("Cool Skin v2.zip");
        std::fs::write(&z, zip(&[("Cool Skin/pak01_dir.vpk", &big, true), ("Cool Skin/readme.txt", b"hi", false), ("extra.vpk", b"vpk", false), ("Cool Skin/", b"", false)])).unwrap();
        let into = d.join("out");
        std::fs::create_dir_all(&into).unwrap();
        let u = unpack_vpks(&z, &into).unwrap();
        assert_eq!(u.vpks, vec![into.join("pak01_dir.vpk"), into.join("extra.vpk")]);
        assert_eq!(u.left, vec!["Cool Skin/readme.txt".to_string()]);
        assert_eq!(std::fs::read(into.join("pak01_dir.vpk")).unwrap(), big);
        assert!(!into.join("readme.txt").exists(), "only paks come out");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_damaged_or_ambiguous_zip_is_refused_with_the_reason() {
        let d = scratch("bad");
        let into = d.join("out");
        std::fs::create_dir_all(&into).unwrap();
        let mut z = zip(&[("pak01_dir.vpk", b"0123456789", false)]);
        let at = z.windows(10).position(|w| w == b"0123456789").unwrap();
        z[at] = b'X';
        std::fs::write(d.join("a.zip"), &z).unwrap();
        assert!(unpack_vpks(&d.join("a.zip"), &into).unwrap_err().contains("CRC does not match"));
        std::fs::write(d.join("b.zip"), zip(&[("a/pak01_dir.vpk", b"1", false), ("b/pak01_dir.vpk", b"2", false)])).unwrap();
        assert!(unpack_vpks(&d.join("b.zip"), &into).unwrap_err().contains("two paks named pak01_dir.vpk"));
        std::fs::write(d.join("c.zip"), b"not a zip at all").unwrap();
        assert!(unpack_vpks(&d.join("c.zip"), &into).unwrap_err().contains("not a zip"));
        // a member path that climbs out is written by its name only, inside the folder
        std::fs::write(d.join("d.zip"), zip(&[("../../escape.vpk", b"x", false)])).unwrap();
        assert_eq!(unpack_vpks(&d.join("d.zip"), &into).unwrap().vpks, vec![into.join("escape.vpk")]);
        assert!(!d.join("escape.vpk").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_name_that_is_no_plain_file_name_takes_nothing_out() {
        let d = scratch("names");
        let into = d.join("out");
        std::fs::create_dir_all(&into).unwrap();
        for bad in ["D:pak01_dir.vpk", "pak01_dir.vpk:x.vpk", "a/NUL.vpk", "com1.vpk", "a/b?.vpk"] {
            let z = d.join("a.zip");
            std::fs::write(&z, zip(&[("fine.vpk", b"1", false), (bad, b"2", false)])).unwrap();
            for unpack in [unpack_vpks, unpack_each] {
                let e = unpack(&z, &into).unwrap_err();
                assert!(e.contains("no plain file name"), "{bad}: {e}");
            }
            assert_eq!(std::fs::read_dir(&into).unwrap().count(), 0, "{bad}");
        }
        for fine in ["console.vpk", "com10.vpk", "My Mod (v2) [final].vpk"] {
            assert_eq!(plain_name(fine), Ok(fine));
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_pak_is_never_written_over_a_file_and_a_failure_leaves_none() {
        let d = scratch("over");
        let into = d.join("out");
        std::fs::create_dir_all(&into).unwrap();
        std::fs::write(into.join("b.vpk"), b"mine").unwrap();
        std::fs::write(d.join("a.zip"), zip(&[("a.vpk", b"1", false), ("b.vpk", b"2", false)])).unwrap();
        assert!(unpack_vpks(&d.join("a.zip"), &into).unwrap_err().contains("nothing is written over"));
        assert_eq!(std::fs::read(into.join("b.vpk")).unwrap(), b"mine");
        assert!(!into.join("a.vpk").exists(), "what was made before the refusal goes again");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_member_is_held_to_the_size_the_directory_says() {
        let d = scratch("bomb");
        let big = vec![0u8; 3 << 20];
        let mut z = zip(&[("pak01_dir.vpk", &big, true)]);
        // the directory says ten bytes
        let at = z.windows(4).rposition(|w| w == 0x0201_4b50u32.to_le_bytes()).unwrap();
        z[at + 24..at + 28].copy_from_slice(&10u32.to_le_bytes());
        std::fs::write(d.join("a.zip"), &z).unwrap();
        let e = unpack_vpks(&d.join("a.zip"), &d).unwrap_err();
        assert!(e.contains("more than the 10 bytes"), "{e}");
        assert!(!d.join("pak01_dir.vpk").exists());
        assert!(within_total([MAX_TOTAL, 1].into_iter()).is_err() && within_total([MAX_TOTAL].into_iter()).is_ok());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn two_paks_of_one_name_go_into_numbered_folders_through_a_tar_too() {
        let d = scratch("tar");
        if bsdtar(&d.join("a.tar")).is_none() {
            return;
        }
        for (dir, body) in [("x [1]", "one"), ("y", "two")] {
            std::fs::create_dir_all(d.join(dir)).unwrap();
            std::fs::write(d.join(dir).join("pak01_dir.vpk"), body).unwrap();
        }
        let tar = bsdtar(&d.join("a.tar")).unwrap();
        let made = std::process::Command::new(&tar).current_dir(&d).args(["-cf", "a.tar", "x [1]/pak01_dir.vpk", "y/pak01_dir.vpk"]).status().unwrap();
        assert!(made.success());
        let into = d.join("out");
        std::fs::create_dir_all(&into).unwrap();
        assert!(unpack_vpks(&d.join("a.tar"), &into).unwrap_err().contains("two paks named"));
        let u = unpack_each(&d.join("a.tar"), &into).unwrap();
        assert_eq!(u.vpks, vec![into.join("1").join("pak01_dir.vpk"), into.join("2").join("pak01_dir.vpk")]);
        assert_eq!([std::fs::read(&u.vpks[0]).unwrap(), std::fs::read(&u.vpks[1]).unwrap()], [b"one".to_vec(), b"two".to_vec()]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn what_a_mac_leaves_beside_a_pak_is_no_pak() {
        let d = scratch("mac");
        let into = d.join("out");
        std::fs::create_dir_all(&into).unwrap();
        std::fs::write(d.join("a.zip"), zip(&[("pak01_dir.vpk", b"1", false), ("__MACOSX/._pak01_dir.vpk", b"\x00\x05\x16\x07notes", false)])).unwrap();
        let u = unpack_vpks(&d.join("a.zip"), &into).unwrap();
        assert_eq!((u.vpks, u.notes), (vec![into.join("pak01_dir.vpk")], vec![]));
        assert_eq!(std::fs::read(into.join("pak01_dir.vpk")).unwrap(), b"1");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_zip_that_two_programs_would_read_differently_is_refused() {
        let two = zip(&[("pak01_dir.vpk", b"1", false), ("pak02_dir.vpk", b"2", false)]);
        assert_eq!(zip_members(&two).unwrap().len(), 2);
        let said = |d: &[u8]| zip_members(d).unwrap_err();
        let end = two.len() - 22;
        // the end record counts one of the two
        let mut short = two.clone();
        short[end + 10] = 1;
        assert!(said(&short).contains("another program would find more"), "{}", said(&short));
        // the list begins at the second, so the first is in the archive and in no list
        let first = u32_at(&two, end + 16).unwrap() as usize;
        let second = (first + 4..two.len()).find(|&i| u32_at(&two, i) == Some(0x0201_4b50)).unwrap();
        let mut skips = short.clone();
        skips[end + 16..end + 20].copy_from_slice(&(second as u32).to_le_bytes());
        assert!(said(&skips).contains("leaves out"), "{}", said(&skips));
        // the file itself goes by another name
        let mut named = two.clone();
        named[30] = b'q';
        assert!(said(&named).contains("another name"), "{}", said(&named));
        // a second end after the first
        let mut twice = two.clone();
        twice[end + 20] = 22;
        twice.extend_from_slice(&two[end..]);
        assert!(said(&twice).contains("two lists"), "{}", said(&twice));
    }

    #[test]
    fn an_odd_entry_is_named_and_an_ordinary_one_is_not() {
        for (name, says) in [("../../x.txt", "outside"), ("/x.txt", "outside"), ("C:/x.txt", "outside"), ("mod.zip", "archive of its own"), ("Install.EXE", "program"), ("citadel/gameinfo.gi", "the game's")] {
            assert!(note(name).is_some_and(|n| n.contains(says)), "{name}: {:?}", note(name));
        }
        for name in ["readme.txt", "My Mod/preview.png", "a..b.txt", "addons/", "gameinfo.txt"] {
            assert_eq!(note(name), None, "{name}");
        }
        assert!(not_a_zip(&[0x34, 0x12, 0xAA, 0x55, 2]).contains("a pak") && not_a_zip(b"PK\x03\x04rest").contains("stopped early"));
    }

    #[test]
    fn archives_are_known_by_their_extension() {
        assert!(is_archive(Path::new("x/Mod.ZIP")) && is_archive(Path::new("m.7z")) && is_archive(Path::new("m.tar.gz")));
        assert!(!is_archive(Path::new("pak01_dir.vpk")) && !is_archive(Path::new("zip")));
    }
}
