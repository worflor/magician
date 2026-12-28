//! The game's own description of its classes, read from `server.dll`.
//!
//! Every class the game networks or saves is described in static tables: its name, size, bases, and each field's name,
//! type and offset. The offsets move with nearly every game update, so nothing here or above holds one: a field is
//! asked for by name and found in the tables of the build that is running. A name that is gone is an answer too.
//!
//! The tables are in the DLL's file as they are in memory, so they can be read with nothing running (`of_file`), the
//! client's as well as the server's. Only what one DLL has to ask another for is filled in as the game starts: a
//! field's type, and a base class that lives elsewhere.

use crate::mem::Memory;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: String,
    pub kind: String,
    pub offset: usize,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Class {
    pub size: usize,
    pub fields: Vec<Field>,
    /// Base classes and where each sits in this one.
    pub bases: Vec<(String, usize)>,
}

#[derive(Debug, Default)]
pub struct Schema {
    pub classes: HashMap<String, Class>,
}

/// A class record: name at +8, size at +20, field and base counts, then pointers to the fields and the bases.
const RECORD: usize = 0x40;
const FIELD: usize = 0x20;
const BASE: usize = 0x10;

fn is_name(s: &str) -> bool {
    s.len() >= 2 && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b':') && !s.as_bytes()[0].is_ascii_digit()
}

/// A DLL's file laid out in memory as its own header asks, before any of it has run.
struct Image {
    base: usize,
    data: Vec<u8>,
    /// Its writable parts: where, how long.
    writable: Vec<(usize, usize)>,
}

impl Memory for Image {
    fn read(&self, at: usize, buf: &mut [u8]) -> bool {
        let Some(from) = at.checked_sub(self.base) else { return false };
        let Some(s) = from.checked_add(buf.len()).and_then(|end| self.data.get(from..end)) else { return false };
        buf.copy_from_slice(s);
        true
    }
}

impl Image {
    fn of(file: &[u8]) -> Option<Image> {
        let u16_at = |o: usize| Some(usize::from(u16::from_le_bytes(file.get(o..o.checked_add(2)?)?.try_into().ok()?)));
        let u32_at = |o: usize| Some(u32::from_le_bytes(file.get(o..o.checked_add(4)?)?.try_into().ok()?) as usize);
        let pe = u32_at(0x3C)?;
        let optional = pe.checked_add(24)?;
        // 64-bit only: the base is eight bytes there
        if file.get(..2)? != b"MZ" || file.get(pe..pe.checked_add(4)?)? != b"PE\0\0" || u16_at(optional)? != 0x20B {
            return None;
        }
        let base = u32_at(optional + 24)? | u32_at(optional + 28)? << 32;
        let size = u32_at(optional + 56)?;
        if size > 1 << 30 {
            return None;
        }
        let mut im = Image { base, data: vec![0; size], writable: Vec::new() };
        for i in 0..u16_at(pe + 6)? {
            let s = optional + u16_at(pe + 20)? + 40 * i;
            let (len, at, raw, from, flags) = (u32_at(s + 8)?, u32_at(s + 12)?, u32_at(s + 16)?, u32_at(s + 20)?, u32_at(s + 36)?);
            let n = raw.min(if len == 0 { raw } else { len });
            im.data.get_mut(at..at.checked_add(n)?)?.copy_from_slice(file.get(from..from.checked_add(n)?)?);
            if flags & 0x8000_0000 != 0 {
                im.writable.push((base.checked_add(at)?, len.min(size - at)));
            }
        }
        Some(im)
    }
}

impl Schema {
    /// The classes a DLL describes, read from its file. A field's type is empty and a base from another DLL is left
    /// out: those are filled in as the game starts.
    pub fn of_file(file: &[u8]) -> Result<Schema, String> {
        let im = Image::of(file).ok_or("not a 64-bit Windows library this can read")?;
        let mut s = Schema::default();
        for data in &im.writable {
            s.read(&im, (im.base, im.data.len()), *data, false);
        }
        Ok(s)
    }

    /// Read every class record in `data` (a DLL's writable data: address, length). `image` is the whole DLL, where all
    /// the names and tables of its records are.
    pub fn scan(mem: &dyn Memory, image: (usize, usize), data: (usize, usize)) -> Schema {
        let mut s = Schema::default();
        s.read(mem, image, data, true);
        s
    }

    /// `started`: the DLL has been loaded and has filled in what it asks others for.
    fn read(&mut self, mem: &dyn Memory, image: (usize, usize), data: (usize, usize), started: bool) {
        let mut block = vec![0; data.1];
        if !mem.read(data.0, &mut block) {
            return;
        }
        let inside = |p: usize| p.checked_sub(image.0).is_some_and(|from| from < image.1);
        let word = |o: usize| u64::from_le_bytes(block[o..o + 8].try_into().unwrap_or_default()) as usize;
        let short = |o: usize| usize::from(u16::from_le_bytes([block[o], block[o + 1]]));
        for o in (0..block.len().saturating_sub(RECORD)).step_by(8) {
            let (name, module, fields, bases) = (word(o + 0x08), word(o + 0x10), word(o + 0x30), word(o + 0x38));
            let size = word(o + 0x20) & 0xFFFF_FFFF;
            let (count, base_count) = (short(o + 0x24), usize::from(block[o + 0x29]));
            let plausible = inside(name) && (if started { inside(module) } else { module == 0 }) && (1..1 << 24).contains(&size) && count < 4096 && base_count < 8 && (inside(fields) || (fields == 0 && count == 0)) && (inside(bases) || (bases == 0 && base_count == 0));
            if !plausible {
                continue;
            }
            let Some(name) = mem.text(name, 160).filter(|n| is_name(n)) else { continue };
            if let Some(c) = read_class(mem, size, (fields, count), (bases, base_count), started) {
                // a record can be met twice (a copy the engine registered); the fuller one is the class
                let have = self.classes.entry(name).or_default();
                if c.fields.len() >= have.fields.len() {
                    *have = c;
                }
            }
        }
    }

    /// A field of a class or of any of its bases.
    pub fn field(&self, class: &str, name: &str) -> Option<Field> {
        self.find(class, name, 0)
    }
    fn find(&self, class: &str, name: &str, depth: usize) -> Option<Field> {
        let c = self.classes.get(class).filter(|_| depth < 32)?;
        if let Some(f) = c.fields.iter().find(|f| f.name == name) {
            return Some(f.clone());
        }
        c.bases.iter().find_map(|(b, at)| self.find(b, name, depth + 1).map(|f| Field { offset: f.offset + at, ..f }))
    }
    pub fn offset(&self, class: &str, name: &str) -> Option<usize> {
        self.field(class, name).map(|f| f.offset)
    }
    /// Is `class` that class, or one made from it?
    pub fn is_a(&self, class: &str, base: &str) -> bool {
        let (mut todo, mut seen) = (vec![class.to_string()], 0);
        while let Some(c) = todo.pop() {
            if c == base {
                return true;
            }
            seen += 1;
            if seen > 64 {
                return false;
            }
            if let Some(c) = self.classes.get(&c) {
                todo.extend(c.bases.iter().map(|(b, _)| b.clone()));
            }
        }
        false
    }
}

fn read_class(mem: &dyn Memory, size: usize, (fields, count): (usize, usize), (bases, base_count): (usize, usize), started: bool) -> Option<Class> {
    let mut c = Class { size, ..Class::default() };
    for i in 0..count {
        let at = fields.checked_add(i * FIELD)?;
        let name = mem.text(mem.ptr(at)?, 160).filter(|n| is_name(n))?;
        let offset = mem.u32(at.checked_add(0x10)?)? as usize;
        if offset > size {
            return None;
        }
        let kind = at.checked_add(8).and_then(|t| mem.ptr(mem.ptr(t)?.checked_add(8)?)).and_then(|n| mem.text(n, 200)).unwrap_or_default();
        c.fields.push(Field { name, kind, offset });
    }
    for i in 0..base_count {
        let at = bases.checked_add(i * BASE)?;
        let name = mem.ptr(at.checked_add(8)?).and_then(|r| mem.ptr(r.checked_add(8)?)).and_then(|n| mem.text(n, 160)).filter(|n| is_name(n));
        match name {
            Some(name) => c.bases.push((name, mem.u32(at)? as usize)),
            None if started => return None,
            None => {}
        }
    }
    Some(c)
}

/// The class of a C++ object, from the type description the compiler puts before its function table: the table's
/// slot -1 points to a locator, which names the type as `.?AVCGameEntitySystem@@` and gives the DLL's base.
pub fn class_of(mem: &dyn Memory, object: usize) -> Option<String> {
    let table = mem.ptr(object)?;
    let locator = mem.ptr(table.checked_sub(8)?)?;
    // the locator holds its own offset from the DLL's base, so the base follows from it
    let (signature, kind, own) = (mem.u32(locator)?, mem.u32(locator.checked_add(12)?)?, mem.u32(locator.checked_add(20)?)?);
    let base = locator.checked_sub(own as usize).filter(|b| signature == 1 && b % 0x1000 == 0)?;
    let name = mem.text(base.checked_add(kind as usize + 16)?, 300)?;
    Some(name.strip_prefix(".?AV").or_else(|| name.strip_prefix(".?AU"))?.strip_suffix("@@")?.to_string())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::mem::Block;

    /// Lays out strings, class records and objects the way the DLL does.
    pub struct Dll {
        pub mem: Block,
        at: usize,
        module: usize,
        records: HashMap<String, usize>,
        next_record: usize,
    }
    pub const BASE_AT: usize = 0x10000;
    pub const DATA: usize = 0x4000;

    impl Dll {
        pub fn start() -> Dll {
            let mut d = Dll { mem: Block::new(BASE_AT, 0x20000), at: BASE_AT + DATA, module: 0, records: HashMap::new(), next_record: BASE_AT + 0x100 };
            d.module = d.string("server");
            d
        }
        pub fn alloc(&mut self, n: usize) -> usize {
            let a = self.at;
            self.at += n.next_multiple_of(16);
            a
        }
        pub fn string(&mut self, s: &str) -> usize {
            let a = self.alloc(s.len() + 1);
            self.mem.put(a, s.as_bytes());
            a
        }
        pub fn class(&mut self, name: &str, size: u32, base: Option<&str>, fields: &[(&str, &str, u32)]) {
            let r = self.next_record;
            self.next_record += RECORD;
            let n = self.string(name);
            let list = self.alloc(FIELD * fields.len());
            for (i, (f, kind, at)) in fields.iter().enumerate() {
                let (f, k) = (self.string(f), self.string(kind));
                let t = self.alloc(16);
                self.mem.put_u64(t + 8, k);
                self.mem.put_u64(list + i * FIELD, f);
                self.mem.put_u64(list + i * FIELD + 8, t);
                self.mem.put_u32(list + i * FIELD + 16, *at);
            }
            self.mem.put_u64(r + 8, n);
            self.mem.put_u64(r + 0x10, self.module);
            self.mem.put_u32(r + 0x20, size);
            self.mem.put(r + 0x24, &(fields.len() as u16).to_le_bytes());
            self.mem.put_u64(r + 0x30, if fields.is_empty() { 0 } else { list });
            if let Some(b) = base {
                let t = self.alloc(BASE);
                self.mem.put_u64(t + 8, self.records[b]);
                self.mem.put(r + 0x29, &[1]);
                self.mem.put_u64(r + 0x38, t);
            }
            self.records.insert(name.into(), r);
        }
        /// A function table whose type is `name`.
        pub fn table(&mut self, name: &str) -> usize {
            let kind = self.alloc(16 + name.len() + 8);
            self.mem.put(kind + 16, format!(".?AV{name}@@\0").as_bytes());
            let l = self.alloc(24);
            self.mem.put_u32(l, 1);
            self.mem.put_u32(l + 12, (kind - BASE_AT) as u32);
            self.mem.put_u32(l + 20, (l - BASE_AT) as u32);
            let t = self.alloc(32);
            self.mem.put_u64(t, l);
            t + 8
        }
        pub fn schema(&self) -> Schema {
            Schema::scan(&self.mem, (BASE_AT, 0x20000), (BASE_AT + 0x100, 0x1000))
        }
    }

    #[test]
    fn fields_are_found_by_name_through_the_bases() {
        let mut d = Dll::start();
        d.class("CEntityInstance", 0x30, None, &[("m_pEntity", "CEntityIdentity*", 0x10)]);
        d.class("CBaseEntity", 0x400, Some("CEntityInstance"), &[("m_iHealth", "int32", 0x2D0)]);
        d.class("CPawn", 0x800, Some("CBaseEntity"), &[]);
        let s = d.schema();
        assert_eq!(s.classes.len(), 3);
        assert_eq!(s.field("CPawn", "m_iHealth"), Some(Field { name: "m_iHealth".into(), kind: "int32".into(), offset: 0x2D0 }));
        assert_eq!(s.offset("CPawn", "m_pEntity"), Some(0x10));
        assert_eq!((s.offset("CPawn", "m_gone"), s.offset("CNope", "m_iHealth")), (None, None));
        assert!(s.is_a("CPawn", "CBaseEntity") && s.is_a("CPawn", "CPawn") && !s.is_a("CBaseEntity", "CPawn"));
    }

    /// A made-up memory as the DLL file it would be loaded from: one writable section, in the file at 0x400.
    fn as_file(d: &Dll) -> Vec<u8> {
        let mut f = vec![0u8; 0x400];
        let mut put = |at: usize, b: &[u8]| f[at..at + b.len()].copy_from_slice(b);
        put(0, b"MZ");
        put(0x3C, &0x80u32.to_le_bytes());
        put(0x80, b"PE\0\0");
        put(0x86, &1u16.to_le_bytes());
        put(0x94, &0xF0u16.to_le_bytes());
        put(0x98, &0x20Bu16.to_le_bytes());
        // the block begins a page into the image
        put(0x98 + 24, &(BASE_AT as u64 - 0x1000).to_le_bytes());
        put(0x98 + 56, &0x21000u32.to_le_bytes());
        for (at, v) in [(8, 0x20000u32), (12, 0x1000), (16, 0x20000), (20, 0x400), (36, 0xC000_0040)] {
            put(0x98 + 0xF0 + at, &v.to_le_bytes());
        }
        f.extend(&d.mem.data);
        f
    }

    #[test]
    fn a_dlls_file_says_the_same_as_the_dll_once_loaded() {
        let mut d = Dll::start();
        d.class("CEntityInstance", 0x30, None, &[("m_pEntity", "CEntityIdentity*", 0x10)]);
        d.class("CBaseEntity", 0x400, Some("CEntityInstance"), &[("m_iHealth", "int32", 0x2D0)]);
        // on the disk nothing says whose a class is, and what looks like one and does is a list of names
        d.class("Curve", 8, None, &[]);
        for i in 0..2 {
            d.mem.put_u64(BASE_AT + 0x100 + i * RECORD + 0x10, 0);
        }
        let s = Schema::of_file(&as_file(&d)).unwrap();
        assert_eq!((s.classes.len(), s.offset("CBaseEntity", "m_pEntity")), (2, Some(0x10)));
        assert!(d.schema().classes.contains_key("Curve") && d.schema().classes.len() == 1);
        // a base from another DLL isn't there yet either
        let (types, base) = (d.mem.data.clone(), d.records["CEntityInstance"]);
        for (i, w) in types.chunks_exact(8).enumerate() {
            if u64::from_le_bytes(w.try_into().unwrap()) as usize == base {
                d.mem.put_u64(BASE_AT + i * 8, 0xF000_0000_0000_000A);
            }
        }
        let s = Schema::of_file(&as_file(&d)).unwrap();
        assert_eq!((s.classes.len(), s.offset("CBaseEntity", "m_iHealth"), s.classes["CBaseEntity"].bases.len()), (2, Some(0x2D0), 0));
        // half a file, somebody else's file, none
        let f = as_file(&d);
        assert!([&f[..0x500], b"MZ", b"", &f[2..]].iter().all(|f| Schema::of_file(f).is_err()));
    }

    #[test]
    fn an_objects_class_is_the_one_its_function_table_names() {
        let mut d = Dll::start();
        let t = d.table("CGameEntitySystem");
        let o = d.alloc(16);
        d.mem.put_u64(o, t);
        assert_eq!(class_of(&d.mem, o).as_deref(), Some("CGameEntitySystem"));
        let junk = d.alloc(16);
        d.mem.put_u64(junk, o);
        assert_eq!(class_of(&d.mem, junk), None);
        assert_eq!(class_of(&d.mem, 0x10), None);
    }

    #[test]
    fn addresses_at_the_top_of_memory_are_failed_reads_not_overflows() {
        let top = usize::MAX - 0xFFF;
        let mut mem = Block::new(top, 0xFFF);
        // an object whose function table's locator is eight bytes short of the end
        let (object, table, locator) = (top, top + 0x20, usize::MAX - 8);
        mem.put_u64(object, table);
        mem.put_u64(table - 8, locator);
        mem.put_u32(locator, 1);
        assert_eq!(class_of(&mem, object), None);
        for at in [usize::MAX - 4, usize::MAX - 20] {
            assert_eq!(read_class(&mem, 16, (at, 1), (0, 0), true), None);
            assert_eq!(read_class(&mem, 16, (0, 0), (at, 1), true), None);
        }
        // a record that is plausible only if the image's end wraps round
        mem.put_u64(top + 0x108, top + 0x200);
        mem.put_u64(top + 0x110, top + 0x200);
        mem.put_u32(top + 0x120, 16);
        let s = Schema::scan(&mem, (usize::MAX - 10, 20), (top + 0x100, 0x80));
        assert!(s.classes.is_empty());
    }
}
