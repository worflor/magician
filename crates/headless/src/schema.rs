//! The game's own description of its classes, read from `server.dll`.
//!
//! Every class the game networks or saves is described in static tables: its name, size, bases, and each field's name,
//! type and offset. The offsets move with nearly every game update, so nothing here or above holds one: a field is
//! asked for by name and found in the tables of the build that is running. A name that is gone is an answer too.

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

impl Schema {
    /// Read every class record in `data` (a DLL's writable data: address, length). `image` is the whole DLL, where all
    /// the names and tables of its records are.
    pub fn scan(mem: &dyn Memory, image: (usize, usize), data: (usize, usize)) -> Schema {
        let mut s = Schema::default();
        let mut block = vec![0; data.1];
        if !mem.read(data.0, &mut block) {
            return s;
        }
        let inside = |p: usize| p.checked_sub(image.0).is_some_and(|from| from < image.1);
        let word = |o: usize| u64::from_le_bytes(block[o..o + 8].try_into().unwrap_or_default()) as usize;
        let short = |o: usize| usize::from(u16::from_le_bytes([block[o], block[o + 1]]));
        for o in (0..block.len().saturating_sub(RECORD)).step_by(8) {
            let (name, module, fields, bases) = (word(o + 0x08), word(o + 0x10), word(o + 0x30), word(o + 0x38));
            let size = word(o + 0x20) & 0xFFFF_FFFF;
            let (count, base_count) = (short(o + 0x24), usize::from(block[o + 0x29]));
            let plausible = inside(name) && inside(module) && (1..1 << 24).contains(&size) && count < 4096 && base_count < 8 && (inside(fields) || (fields == 0 && count == 0)) && (inside(bases) || (bases == 0 && base_count == 0));
            if !plausible {
                continue;
            }
            let Some(name) = mem.text(name, 160).filter(|n| is_name(n)) else { continue };
            if let Some(c) = read_class(mem, size, (fields, count), (bases, base_count)) {
                // a record can be met twice (a copy the engine registered); the fuller one is the class
                let have = s.classes.entry(name).or_default();
                if c.fields.len() >= have.fields.len() {
                    *have = c;
                }
            }
        }
        s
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

fn read_class(mem: &dyn Memory, size: usize, (fields, count): (usize, usize), (bases, base_count): (usize, usize)) -> Option<Class> {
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
        let name = mem.text(mem.ptr(mem.ptr(at.checked_add(8)?)?.checked_add(8)?)?, 160).filter(|n| is_name(n))?;
        c.bases.push((name, mem.u32(at)? as usize));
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
            assert_eq!(read_class(&mem, 16, (at, 1), (0, 0)), None);
            assert_eq!(read_class(&mem, 16, (0, 0), (at, 1)), None);
        }
        // a record that is plausible only if the image's end wraps round
        mem.put_u64(top + 0x108, top + 0x200);
        mem.put_u64(top + 0x110, top + 0x200);
        mem.put_u32(top + 0x120, 16);
        let s = Schema::scan(&mem, (usize::MAX - 10, 20), (top + 0x100, 0x80));
        assert!(s.classes.is_empty());
    }
}
