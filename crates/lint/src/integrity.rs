//! M190 and M191: is there a usable file behind a compiled resource's header? [`resource::check`] reads the blocks and
//! the streams after them; a model's meshes are read here with the mesh crate's decoders.

use resource::check::Issue;

/// What is wrong with the compiled file at `path`, or cannot be checked. Empty for a file whose header does not read
/// (M021 says that).
pub fn issues(path: &str, data: &[u8]) -> Vec<Issue> {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let Ok(r) = resource::parse(data) else { return Vec::new() };
    let mut out = resource::check::check(&ext, data, &r);
    // a model with meshes of its own says where their buffers are in CTRL: a block that fails above is said once
    let sound_blocks = !out.iter().any(|i| matches!(i, Issue::Broken(_)));
    if ext == "vmdl_c" && r.block(b"CTRL").is_some() && sound_blocks {
        match mesh::model::parse(data) {
            Err(e) => out.push(Issue::Broken(format!("its meshes can't be read ({e})"))),
            Ok(m) => {
                let buffers = m.meshes.iter().flat_map(|x| {
                    let v = x.vbs.iter().filter_map(|b| b.data.as_ref().err().map(|e| ("vertex", b.block, e)));
                    v.chain(x.ibs.iter().filter_map(|b| b.data.as_ref().err().map(|e| ("index", b.block, e))))
                });
                for (kind, block, e) in buffers {
                    out.push(match e.contains("not decoded") {
                        true => Issue::Unchecked(format!("its {kind} buffer in block {block}: {e}")),
                        false => Issue::Broken(format!("its {kind} buffer in block {block} does not decode ({e})")),
                    });
                }
                out.extend(m.notes.iter().filter(|n| n.contains("can't be read")).map(|n| Issue::Broken(n.clone())));
            }
        }
    }
    out
}
