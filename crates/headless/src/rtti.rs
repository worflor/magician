//! Finding a C++ class's function table by its name, in a loaded DLL.
//!
//! The compiler puts a type's name (`.?AVCNavPhysicsInterface@@`) in the DLL so that it can tell types apart at run
//! time, and before every function table a pointer to a record that leads back to that name. Following the chain the
//! other way, from the name to the table, needs no address and no byte pattern: a table that moved in an update is found
//! where it went, and a class that is gone is an answer too. `schema::class_of` reads the same chain from an object.

use crate::mem::Memory;

/// What a page is read by, so that one that can't be read costs itself and not the whole image.
const PAGE: usize = 4096;

/// The image as one block, with what can't be read left zero.
fn image_of(mem: &dyn Memory, (base, size): (usize, usize)) -> Vec<u8> {
    let mut b = vec![0; size];
    for (i, page) in b.chunks_mut(PAGE).enumerate() {
        if !base.checked_add(i * PAGE).is_some_and(|at| mem.read(at, page)) {
            page.fill(0);
        }
    }
    b
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// The address of the function table of `class` (its first function), or why it has none.
///
/// A class with more than one base has a table for each; this is the one of the class itself (`offset` 0).
pub fn table(mem: &dyn Memory, image: (usize, usize), class: &str) -> Result<usize, String> {
    let b = image_of(mem, image);
    let name = format!(".?AV{class}@@\0");
    let at = find(&b, name.as_bytes(), 0).ok_or_else(|| format!("server.dll has no class {class}"))?;
    // the type's record begins two pointers before its name, and everything refers to it by its place in the image
    let kind = at.checked_sub(16).ok_or("a type name at the start of the image")?;
    let kind = u32::try_from(kind).map_err(|_| "an image too large")?;
    let mut locators = Vec::new();
    for l in (0..b.len().saturating_sub(24)).step_by(4) {
        if u32_at(&b, l) == Some(1) && u32_at(&b, l + 4) == Some(0) && u32_at(&b, l + 12) == Some(kind) && u32_at(&b, l + 20) == u32::try_from(l).ok() {
            locators.extend(image.0.checked_add(l));
        }
    }
    let [locator] = locators.as_slice() else { return Err(format!("{class} has {} type records, not one", locators.len())) };
    let want = (*locator as u64).to_le_bytes();
    let mut tables = (0..b.len().saturating_sub(16)).step_by(8).filter(|p| b[*p..*p + 8] == want).filter_map(|p| image.0.checked_add(p + 8));
    match (tables.next(), tables.next()) {
        (Some(t), None) => Ok(t),
        (None, _) => Err(format!("{class} has no function table")),
        _ => Err(format!("{class} has more than one function table of its own")),
    }
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    let first = *needle.first()?;
    let mut i = from;
    while let Some(p) = hay.get(i..)?.iter().position(|c| *c == first) {
        i += p;
        if hay.get(i..i + needle.len()) == Some(needle) {
            return Some(i);
        }
        i += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::tests::{Dll, BASE_AT};

    #[test]
    fn a_table_is_found_by_its_class() {
        let mut d = Dll::start();
        let t = d.table("CNavPhysicsInterface");
        let _other = d.table("CSomethingElse");
        assert_eq!(table(&d.mem, (BASE_AT, 0x20000), "CNavPhysicsInterface"), Ok(t));
        assert!(table(&d.mem, (BASE_AT, 0x20000), "CGone").unwrap_err().contains("no class CGone"));
        assert!(table(&d.mem, (usize::MAX - 100, 8192), "CGone").is_err(), "an image that runs off the top of memory");
    }
}
