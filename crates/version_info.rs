// What Windows shows for a program in its Properties window: who made it, what it is, which version. Without it the
// program is anonymous there, and to antivirus software. A build script includes this file and calls `version_info`;
// the resource is written here byte by byte, so building needs neither a crate nor Windows's resource compiler.

/// A block of a version resource: its length, its value's length, whether the value is text, its name, the value, and
/// the blocks inside it, each on a four-byte boundary.
fn block(key: &str, value: &[u8], value_len: usize, text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0u8; 2];
    b.extend((value_len as u16).to_le_bytes());
    b.extend(u16::from(text).to_le_bytes());
    b.extend(wide(key));
    b.resize(b.len().next_multiple_of(4), 0);
    b.extend(value);
    for c in children {
        b.resize(b.len().next_multiple_of(4), 0);
        b.extend(c);
    }
    let len = b.len() as u16;
    b[..2].copy_from_slice(&len.to_le_bytes());
    b
}

fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// Gives the program `name`.exe its version resource, when it is built with Microsoft's linker (the only one here that
/// takes a `.res` as it is).
fn version_info(name: &str, description: &str) {
    let var = |k: &str| std::env::var(k).unwrap_or_default();
    if var("CARGO_CFG_TARGET_ENV") != "msvc" {
        return;
    }
    let version = var("CARGO_PKG_VERSION");
    let mut n = version.split(['.', '-', '+']).map(|p| p.parse::<u16>().unwrap_or(0)).chain([0; 3]);
    let (major, minor, patch) = (n.next().unwrap_or(0), n.next().unwrap_or(0), n.next().unwrap_or(0));
    let (high, low) = (u32::from(major) << 16 | u32::from(minor), u32::from(patch) << 16);
    // signature, layout version, file version, product version, flag mask, flags, NT, program, subtype, date
    let fixed: Vec<u8> = [0xfeef_04bd, 0x0001_0000, high, low, high, low, 0x3f, 0, 0x0004_0004, 1, 0, 0, 0u32].into_iter().flat_map(u32::to_le_bytes).collect();
    let file = format!("{name}.exe");
    let strings: Vec<Vec<u8>> = [
        ("CompanyName", "woflo"),
        ("FileDescription", description),
        ("FileVersion", &version),
        ("InternalName", name),
        ("LegalCopyright", "MIT licence, https://github.com/worflor/magician"),
        ("OriginalFilename", &file),
        ("ProductName", "Magician"),
        ("ProductVersion", &version),
    ]
    .iter()
    .map(|(k, v)| block(k, &wide(v), v.encode_utf16().count() + 1, true, &[]))
    .collect();
    let info = block(
        "VS_VERSION_INFO",
        &fixed,
        fixed.len(),
        false,
        &[
            block("StringFileInfo", &[], 0, true, &[block("040904B0", &[], 0, true, &strings)]),
            block("VarFileInfo", &[], 0, true, &[block("Translation", &0x04b0_0409u32.to_le_bytes(), 4, false, &[])]),
        ],
    );
    // a .res opens with an empty entry, then: data and header lengths, type 16 (version), name 1, US English
    let entry = |len: usize, kind: u16, id: u16, flags: u16, lang: u16| {
        let mut h: Vec<u8> = [len as u32, 32].into_iter().flat_map(u32::to_le_bytes).collect();
        h.extend([0xffff, kind, 0xffff, id, 0, 0, flags, lang, 0, 0, 0, 0u16].into_iter().flat_map(u16::to_le_bytes));
        h
    };
    let mut res = entry(0, 0, 0, 0, 0);
    res.extend(entry(info.len(), 16, 1, 0x30, 0x0409));
    res.extend(&info);
    res.resize(res.len().next_multiple_of(4), 0);
    let out = std::path::Path::new(&var("OUT_DIR")).join(format!("{name}.res"));
    std::fs::write(&out, res).expect("the version resource is written to OUT_DIR");
    println!("cargo:rustc-link-arg-bin={name}={}", out.display());
}
