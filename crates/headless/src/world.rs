//! The server's entities, read by name.
//!
//! The entity system is found by its type, starting from an interface the engine exports, and its lists are accepted
//! only when an entity in them points back at its own place. Fields are read along a path of names
//! (`m_CBodyComponent.m_skeletonInstance.m_modelState.m_ModelName`), through pointers, handles and lists alike.

use crate::mem::Memory;
use crate::schema::{class_of, Schema};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Num(f32),
    Vector([f32; 3]),
    Text(String),
    /// An entity's index, or none.
    Entity(Option<usize>),
    /// The length of a list.
    Count(u32),
    /// Every bone of a body as its animation left it, against its parent: its place, its size, and how it is turned (x y z w).
    Bones(Vec<[f32; 8]>),
}

impl Value {
    pub fn json(&self) -> String {
        // JSON has no NaN; three decimals are finer than anything the game networks, but a time needs its ticks
        let n = |v: f32| if v.is_finite() { format!("{}", (f64::from(v) * 10000.0).round() / 10000.0) } else { "null".into() };
        match self {
            Value::Bool(b) => b.to_string(),
            Value::Int(i) => i.to_string(),
            Value::Num(v) => n(*v),
            Value::Vector(v) => format!("[{},{},{}]", n(v[0]), n(v[1]), n(v[2])),
            Value::Text(t) => quote(t),
            Value::Entity(e) => e.map_or("null".into(), |i| i.to_string()),
            Value::Count(c) => c.to_string(),
            // together they put a hand within a thirtieth of a unit of where the engine has it
            Value::Bones(b) => {
                let at = |v: f32, places: i32| n((f64::from(v) * 10f64.powi(places)).round() as f32 / 10f32.powi(places));
                format!("[{}]", b.iter().flat_map(|b| b.iter().enumerate().map(|(i, v)| at(*v, if i < 3 { 2 } else { 4 }))).collect::<Vec<_>>().join(","))
            }
        }
    }
    /// As a number, for a script to compare. Text and vectors have none.
    pub fn number(&self) -> Option<f64> {
        match self {
            Value::Bool(b) => Some(f64::from(u8::from(*b))),
            Value::Int(i) => Some(*i as f64),
            Value::Num(v) => Some(f64::from(*v)),
            Value::Count(c) => Some(f64::from(*c)),
            Value::Entity(e) => Some(e.map_or(-1.0, |i| i as f64)),
            Value::Text(_) | Value::Vector(_) | Value::Bones(_) => None,
        }
    }
}

/// A JSON string. The text the engine gives is printable ASCII (`Memory::text`); a script's own words may not be.
pub fn quote(t: &str) -> String {
    let mut o = String::from("\"");
    for c in t.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if c < ' ' => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entity {
    pub index: usize,
    pub object: usize,
    pub class: String,
    /// The name it is spawned by (`player`, `npc_trooper`), and the name a map gave it.
    pub kind: String,
    pub name: String,
}

impl Entity {
    /// A script names entities by index (`#206`), class, kind or name. `*` is every one.
    pub fn is(&self, who: &str) -> bool {
        match who.strip_prefix('#') {
            Some(i) => i.parse() == Ok(self.index),
            None => who == "*" || [&self.class, &self.kind, &self.name].iter().any(|n| !n.is_empty() && n.eq_ignore_ascii_case(who)),
        }
    }
}

/// One move along a path.
#[derive(Debug, Clone, PartialEq)]
enum Step {
    Add(usize),
    Follow,
    /// The entity a handle names.
    Handle,
    /// Item n of a list of items this size.
    Item(usize, usize),
}

#[derive(Debug, Clone, PartialEq)]
struct Route {
    steps: Vec<Step>,
    kind: String,
}

/// The fields the server is read by, each with the class that has it. One that is gone after an update is a scan or a
/// check that can't be done, and the game's files say so before a server is started.
pub const READS: [(&str, &str); 25] = [
    ("CEntityInstance", "m_pEntity"),
    ("CEntityIdentity", "m_designerName"),
    ("CEntityIdentity", "m_name"),
    ("CBaseEntity", "m_CBodyComponent"),
    ("CBaseEntity", "m_pCollision"),
    ("CBaseEntity", "m_lifeState"),
    ("CBaseEntity", "m_iTeamNum"),
    ("CBaseEntity", "m_vecAbsVelocity"),
    ("CBodyComponentSkeletonInstance", "m_skeletonInstance"),
    ("CGameSceneNode", "m_vecAbsOrigin"),
    ("CGameSceneNode", "m_angAbsRotation"),
    ("CSkeletonInstance", "m_modelState"),
    ("CModelState", "m_hModel"),
    ("CModelState", "m_ModelName"),
    ("CCollisionProperty", "m_vecSurroundingMins"),
    ("CCollisionProperty", "m_vecSurroundingMaxs"),
    ("CHitBox", "m_name"),
    ("CHitBox", "m_sBoneName"),
    ("CHitBox", "m_nGroupId"),
    ("CCitadel_Ability_PrimaryWeapon", "m_iClip"),
    ("CCitadel_Ability_PrimaryWeapon", "m_bInReload"),
    ("CCitadelBaseAbility", "m_bInCastDelay"),
    ("CCitadelBaseAbility", "m_bChanneling"),
    ("CCitadelBaseAbility", "m_flCastCompletedTime"),
    ("CCitadelBaseAbility", "m_flCooldownEnd"),
];

/// Entities to a chunk of the list, and the bits of a handle that are an index.
const CHUNK: usize = 512;
const CHUNKS: usize = 64;
const INDEX: u32 = 0x7FFF;
/// The largest entry of the list believed (the game's is 0x70 bytes): a chunk of them is read at once.
const LARGEST_ENTRY: usize = 0x1000;

pub struct World {
    pub schema: Schema,
    system: usize,
    /// Where the list is, once there is an entity to know it by.
    chunks_at: usize,
    back: usize,
    identity: usize,
    kind_at: usize,
    name_at: usize,
    known: HashMap<usize, (Entity, [usize; 2])>,
    routes: HashMap<(String, String), Result<Route, String>>,
}

impl World {
    /// Find the entity list from an object that holds the entity system somewhere among its first fields.
    pub fn find(mem: &dyn Memory, schema: Schema, holder: usize) -> Result<World, String> {
        let need = |c: &str, f: &str| schema.offset(c, f).ok_or(format!("server.dll no longer describes {c}.{f}"));
        let back = need("CEntityInstance", "m_pEntity")?;
        let (kind_at, name_at) = (need("CEntityIdentity", "m_designerName")?, need("CEntityIdentity", "m_name")?);
        let identity = schema.classes["CEntityIdentity"].size;
        // an entry begins with its object's address and holds its two names: all three have to be inside it
        if identity > LARGEST_ENTRY || [0, kind_at, name_at].iter().any(|o| o.checked_add(8).is_none_or(|end| end > identity)) {
            return Err(format!("server.dll describes CEntityIdentity as {identity} bytes with its names at {kind_at} and {name_at}: its tables have a new shape"));
        }
        let system = (0..0x100).find_map(|i| mem.ptr(holder.checked_add(8 * i)?).filter(|p| class_of(mem, *p).as_deref() == Some("CGameEntitySystem"))).ok_or("the engine's resource service no longer holds a CGameEntitySystem")?;
        Ok(World { schema, system, chunks_at: 0, back, identity, kind_at, name_at, known: HashMap::new(), routes: HashMap::new() })
    }

    /// Is there an entity yet? Until a map is up there is none, and the list can't be told from the fields beside it: it
    /// is right when its first entity points back at its place in it.
    pub fn is_up(&mut self, mem: &dyn Memory) -> bool {
        if self.chunks_at == 0 {
            let holds = |at: &usize| mem.ptr(*at).is_some_and(|c| mem.ptr(c).and_then(|e| e.checked_add(self.back)).is_some_and(|b| mem.ptr(b) == Some(c)));
            self.chunks_at = (1..0x40).filter_map(|i| self.system.checked_add(8 * i)).find(holds).unwrap_or(0);
        }
        self.chunks_at != 0
    }

    /// Every entity there is now, by index.
    pub fn entities(&mut self, mem: &dyn Memory) -> Vec<Entity> {
        let mut out = Vec::new();
        if !self.is_up(mem) {
            return out;
        }
        let mut block = vec![0; CHUNK * self.identity];
        for c in 0..CHUNKS {
            let Some(chunk) = self.chunks_at.checked_add(8 * c).and_then(|at| mem.ptr(at)) else { break };
            if !mem.read(chunk, &mut block) {
                break;
            }
            for i in 0..CHUNK {
                let at = i * self.identity;
                let object = u64::from_le_bytes(block[at..at + 8].try_into().unwrap_or_default()) as usize;
                let index = c * CHUNK + i;
                if object == 0 {
                    self.known.remove(&index);
                    continue;
                }
                // An index and an address are used again, and a pawn is named after its hero only once it has one: it is
                // the same entity while its two names are the same strings, which the game keeps one copy of.
                let word = |o: usize| u64::from_le_bytes(block[at + o..at + o + 8].try_into().unwrap_or_default()) as usize;
                let names = [word(self.kind_at), word(self.name_at)];
                let e = match self.known.get(&index).filter(|(e, n)| e.object == object && *n == names) {
                    Some((e, _)) => e.clone(),
                    None => {
                        let text = |p: usize| (p != 0).then(|| mem.text(p, 128)).flatten().unwrap_or_default();
                        let e = Entity { index, object, class: class_of(mem, object).unwrap_or_default(), kind: text(names[0]), name: text(names[1]) };
                        self.known.insert(index, (e.clone(), names));
                        e
                    }
                };
                out.push(e);
            }
        }
        out
    }

    /// The object a handle names, if it is still there.
    fn entity_at(&self, mem: &dyn Memory, handle: u32) -> Option<usize> {
        let i = (handle != u32::MAX).then_some((handle & INDEX) as usize)?;
        let chunk = mem.ptr(self.chunks_at.checked_add(8 * (i / CHUNK))?)?;
        mem.ptr(chunk.checked_add((i % CHUNK) * self.identity)?)
    }

    /// A field of an object that is no entity, such as a hitbox.
    fn field_of(&self, mem: &dyn Memory, class: &str, object: usize, field: &str) -> Option<Value> {
        let f = self.schema.field(class, field)?;
        decode(mem, object.checked_add(f.offset)?, &f.kind)
    }
    pub fn text_of(&self, mem: &dyn Memory, class: &str, object: usize, field: &str) -> Option<String> {
        match self.field_of(mem, class, object, field)? {
            Value::Text(t) => Some(t),
            _ => None,
        }
    }
    pub fn number_of(&self, mem: &dyn Memory, class: &str, object: usize, field: &str) -> Option<f64> {
        self.field_of(mem, class, object, field)?.number()
    }

    /// What an entity's animation graph is playing: the recipe the server would send to a client, which holds the shape
    /// of the blend, its clips by number, how far each is and how much it weighs. The same text is the same pose; what the
    /// numbers in it mean is the engine's own. There is one only while something is there to send it to (SourceTV).
    fn pose(&mut self, mem: &dyn Memory, e: &Entity) -> Result<Option<Value>, String> {
        const AT: &str = "m_CBodyComponent.m_animationController.m_";
        let Some(Value::Int(slot)) = self.read(mem, e, &format!("{AT}nSerializePoseRecipeAG2ActiveSlot"))? else { return Ok(None) };
        let shape = self.read(mem, e, &format!("{AT}SerializePoseRecipeAG2Slots[{slot}].m_topology"))?;
        let now = self.read(mem, e, &format!("{AT}SerializePoseRecipeAG2Dynamic"))?;
        Ok(match (shape, now) {
            // it opens with the tick it was made at, which is no part of the pose
            (Some(Value::Text(s)), Some(Value::Text(n))) if n.len() > 8 => Some(Value::Text(format!("{s}:{}", n[8..].trim_end_matches('0')))),
            _ => None,
        })
    }

    /// How the animation holds every bone of an entity against its parent, in the order of its model's skeleton.
    fn bones(&mut self, mem: &dyn Memory, e: &Entity) -> Result<Option<Value>, String> {
        const NODE: &str = "m_CBodyComponent.m_skeletonInstance";
        let Some(Value::Vector(origin)) = self.read(mem, e, &format!("{NODE}.m_vecAbsOrigin"))? else { return Ok(None) };
        let Some(r) = self.route(mem, e, &format!("{NODE}.m_modelState"))? else { return Ok(None) };
        let size = self.schema.classes.get("CModelState").map(|c| c.size).ok_or("CModelState has no size on this build")?;
        Ok(self.walk(mem, e.object, &r.steps).and_then(|at| skeleton(mem, at, size, origin)).map(Value::Bones))
    }

    /// Read a field of an entity, its `pose` or its `bones`. `Err` says which name of the path isn't there; `Ok(None)` is a path that leads
    /// nowhere at the moment (a null pointer, an empty list).
    pub fn read(&mut self, mem: &dyn Memory, e: &Entity, path: &str) -> Result<Option<Value>, String> {
        if path == "pose" {
            return self.pose(mem, e);
        }
        if path == "bones" {
            return self.bones(mem, e);
        }
        let key = (e.class.clone(), path.to_string());
        let route = match self.routes.get(&key) {
            Some(r) => r.clone()?,
            None => match self.route(mem, e, path) {
                // it can't be told yet what lies behind a null pointer: ask again next time
                Ok(None) => return Ok(None),
                Ok(Some(r)) => {
                    self.routes.insert(key, Ok(r.clone()));
                    r
                }
                Err(why) => {
                    self.routes.insert(key, Err(why.clone()));
                    return Err(why);
                }
            },
        };
        Ok(self.walk(mem, e.object, &route.steps).and_then(|at| decode(mem, at, &route.kind)))
    }

    fn walk(&self, mem: &dyn Memory, from: usize, steps: &[Step]) -> Option<usize> {
        steps.iter().try_fold(from, |at, s| match s {
            Step::Add(n) => at.checked_add(*n),
            Step::Follow => mem.ptr(at),
            Step::Handle => self.entity_at(mem, mem.u32(at)?),
            Step::Item(i, size) => {
                let n = mem.u32(at)? as usize;
                if *i >= n {
                    return None;
                }
                mem.ptr(at.checked_add(8)?)?.checked_add(i.checked_mul(*size)?)
            }
        })
    }

    fn route(&self, mem: &dyn Memory, e: &Entity, path: &str) -> Result<Option<Route>, String> {
        let mut r = Route { steps: Vec::new(), kind: String::new() };
        let mut class = e.class.clone();
        let mut parts = path.split('.').peekable();
        while let Some(part) = parts.next() {
            let (name, item) = match part.split_once('[') {
                Some((n, i)) => (n, Some(i.trim_end_matches(']').parse::<usize>().map_err(|_| format!("{part}: not an index"))?)),
                None => (part, None),
            };
            let f = self.schema.field(&class, name).ok_or_else(|| format!("{class} has no {name} on this build"))?;
            r.steps.push(Step::Add(f.offset));
            r.kind = f.kind;
            if let Some(i) = item {
                let inner = between(&r.kind, "Vector", "<", ">").ok_or_else(|| format!("{name} is a {}, not a list", r.kind))?;
                let size = if inner.contains("Handle") { 4 } else if inner.ends_with('*') { 8 } else { self.schema.classes.get(&inner).map(|c| c.size).ok_or_else(|| format!("{name} is a list of {inner}, whose size isn't known"))? };
                r.steps.push(Step::Item(i, size));
                r.kind = inner;
            }
            if parts.peek().is_none() {
                break;
            }
            let how = if r.kind.contains("Handle") { Some(Step::Handle) } else if r.kind.ends_with('*') { Some(Step::Follow) } else { None };
            class = r.kind.trim_end_matches('*').trim().to_string();
            if let Some(s) = how {
                r.steps.push(s);
                // what is behind it may be more than its declared type: ask the object
                let Some(at) = self.walk(mem, e.object, &r.steps) else { return Ok(None) };
                class = class_of(mem, at).filter(|c| self.schema.classes.contains_key(c)).unwrap_or(class);
            }
        }
        Ok(Some(r))
    }
}

/// The most bones a model is believed to have.
const MOST_BONES: usize = 2048;

/// The bones a model state holds, each against its parent. The engine doesn't describe the fields, so they are known by what
/// is in them: a pointer to places that are each a point, a size and a turn of length 1, then another pointer and two
/// numbers, the second of them how many there are. The list that begins where the entity itself is has each bone in the world,
/// but the server only works out the ones its hitboxes hang on and leaves the rest where they were; what it is good for is how many
/// bones there are. The list of as many that begins at nought is what the animation made of every one, fingers and all.
fn skeleton(mem: &dyn Memory, state: usize, size: usize, origin: [f32; 3]) -> Option<Vec<[f32; 8]>> {
    let bone = |list: usize, i: usize| {
        let mut b = [0u8; 32];
        mem.read(list.checked_add(32 * i)?, &mut b).then_some(())?;
        let f: [f32; 8] = std::array::from_fn(|k| f32::from_le_bytes([b[4 * k], b[4 * k + 1], b[4 * k + 2], b[4 * k + 3]]));
        let turned = f[4..].iter().map(|v| v * v).sum::<f32>();
        ((turned - 1.0).abs() < 0.01 && (0.0..100.0).contains(&f[3]) && f[..3].iter().all(|v| v.is_finite() && v.abs() < 1e6)).then_some(f)
    };
    let listed = |from: [f32; 3], of: Option<usize>| (0..(size / 8).min(512)).find_map(|w| {
        let at = state.checked_add(8 * w)?;
        let list = mem.ptr(at)?;
        bone(list, 0).filter(|b| (0..3).all(|k| (b[k] - from[k]).abs() < 0.1))?;
        let held = mem.u32(at.checked_add(20)?)? as usize;
        ((2..=MOST_BONES).contains(&held) && of.is_none_or(|n| n == held)).then(|| (0..held).map(|i| bone(list, i)).collect::<Option<Vec<_>>>())?
    });
    let there = listed(origin, None)?.len();
    listed([0.0; 3], Some(there))
}

/// The text between two marks after a word: the item type of `CNetworkUtlVectorBase< CHandle< CBaseEntity > >`.
fn between(s: &str, word: &str, open: &str, close: &str) -> Option<String> {
    let s = &s[s.find(word)?..];
    // `get`: the closing mark of a malformed name can stand before the opening one
    Some(s.get(s.find(open)? + open.len()..s.rfind(close)?)?.trim().to_string())
}

/// Read a value by its declared type. A type not known here is no value, not a guess.
fn decode(mem: &dyn Memory, at: usize, kind: &str) -> Option<Value> {
    let int = |v: i64| Some(Value::Int(v));
    match kind {
        "bool" => mem.u8(at).map(|b| Value::Bool(b != 0)),
        "int8" | "char" => int(i64::from(mem.u8(at)? as i8)),
        "uint8" => int(i64::from(mem.u8(at)?)),
        "int16" => int(i64::from(mem.u16(at)? as i16)),
        "uint16" => int(i64::from(mem.u16(at)?)),
        "int32" | "GameTick_t" => int(i64::from(mem.u32(at)? as i32)),
        "uint32" | "Color" | "CUtlStringToken" | "HeroID_t" => int(i64::from(mem.u32(at)?)),
        "int64" | "uint64" => int(mem.u64(at)? as i64),
        "float32" | "GameTime_t" | "CNetworkedQuantizedFloat" => mem.f32(at).map(Value::Num),
        "Vector" | "QAngle" | "VectorWS" | "CNetworkVelocityVector" | "CNetworkOriginCellCoordQuantizedVector" => Some(Value::Vector([mem.f32(at)?, mem.f32(at.checked_add(4)?)?, mem.f32(at.checked_add(8)?)?])),
        "CUtlSymbolLarge" | "CUtlString" | "CGlobalSymbol" => Some(Value::Text(mem.ptr(at).map_or(Some(String::new()), |p| mem.text(p, 300))?)),
        "ResourceId_t" => Some(Value::Text(format!("{:016x}", mem.u64(at)?))),
        // a loaded file, by its name: the handle's entry, the name's entry, the name
        k if k.starts_with("CStrongHandle") => Some(Value::Text(mem.ptr(at).map_or(Some(String::new()), |entry| mem.text(mem.ptr(mem.ptr(entry.checked_add(8)?)?)?, 300))?)),
        // bytes, as the digits of each
        k if k == "CUtlBinaryBlock" || (k.contains("Vector") && k.contains("< uint8 >")) => {
            let mut b = vec![0; mem.u32(at).filter(|n| *n < 1 << 16)? as usize];
            (b.is_empty() || mem.read(mem.ptr(at.checked_add(8)?)?, &mut b)).then(|| Value::Text(b.iter().map(|b| format!("{b:02x}")).collect()))
        }
        k if k.starts_with("CHandle") => mem.u32(at).map(|h| Value::Entity((h != u32::MAX).then_some((h & INDEX) as usize))),
        k if k.contains("Vector") && k.contains('<') => mem.u32(at).filter(|n| *n < 1 << 20).map(Value::Count),
        _ => None,
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::schema::tests::Dll;

    /// A little world: entity 0 is the world, entity 3 a pawn with a component and two abilities (4 and 5).
    pub fn world() -> (Dll, World) {
        let mut d = Dll::start();
        d.class("CEntityIdentity", 0x70, None, &[("m_name", "CUtlSymbolLarge", 0x18), ("m_designerName", "CUtlSymbolLarge", 0x20)]);
        d.class("CEntityInstance", 0x30, None, &[("m_pEntity", "CEntityIdentity*", 0x10)]);
        d.class("CBody", 0x40, None, &[]);
        d.class("CBodyGraph", 0x80, Some("CBody"), &[("m_model", "CUtlSymbolLarge", 0x48), ("m_animationController", "CController", 0x50)]);
        d.class("CController", 0x30, None, &[("m_nSerializePoseRecipeAG2ActiveSlot", "uint32", 0), ("m_SerializePoseRecipeAG2Slots", "CUtlVectorEmbeddedNetworkVar< Slot_t >", 8), ("m_SerializePoseRecipeAG2Dynamic", "CNetworkUtlVectorBase< uint8 >", 0x18)]);
        d.class("Slot_t", 0x18, None, &[("m_topology", "CUtlBinaryBlock", 8)]);
        d.class("CAbility", 0x60, Some("CEntityInstance"), &[("m_flCooldownEnd", "GameTime_t", 0x30), ("m_flSimulationTime", "float32", 0x38)]);
        d.class("CPawn", 0x100, Some("CEntityInstance"), &[("m_iHealth", "int32", 0x30), ("m_pBody", "CBody*", 0x38), ("m_CBodyComponent", "CBody*", 0x68), ("m_vecAbilities", "CNetworkUtlVectorBase< CHandle< CAbility > >", 0x40), ("m_vOrigin", "Vector", 0x58), ("m_eOdd", "EOdd_t", 0x64)]);
        let chunk = d.alloc(CHUNK * 0x70);
        let spawn = |d: &mut Dll, i: usize, class: &str, kind: &str, size: usize| {
            let (t, o, k) = (d.table(class), d.alloc(size), d.string(kind));
            d.mem.put_u64(o, t);
            d.mem.put_u64(o + 0x10, chunk + i * 0x70);
            d.mem.put_u64(chunk + i * 0x70, o);
            d.mem.put_u64(chunk + i * 0x70 + 0x20, k);
            o
        };
        spawn(&mut d, 0, "CWorld", "worldspawn", 0x30);
        let pawn = spawn(&mut d, 3, "CPawn", "player", 0x100);
        spawn(&mut d, 4, "CAbility", "ability_one", 0x60);
        let two = spawn(&mut d, 5, "CAbility", "ability_two", 0x60);
        d.mem.put_u32(two + 0x30, 12.5f32.to_bits());
        d.mem.put_u32(pawn + 0x30, 600);
        let (t, body, model) = (d.table("CBodyGraph"), d.alloc(0x80), d.string("models/a.vmdl"));
        d.mem.put_u64(body, t);
        d.mem.put_u64(body + 0x48, model);
        d.mem.put_u64(pawn + 0x38, body);
        d.mem.put_u64(pawn + 0x68, body);
        // the second of its two poses is the one it is in
        let (slots, shape, times) = (d.alloc(0x30), d.alloc(8), d.alloc(8));
        d.mem.put_u32(body + 0x50, 1);
        d.mem.put_u32(body + 0x58, 2);
        d.mem.put_u64(body + 0x60, slots);
        d.mem.put_u32(slots + 0x18 + 8, 4);
        d.mem.put_u64(slots + 0x18 + 16, shape);
        d.mem.put_u32(shape, 0x0403_0201);
        d.mem.put_u32(body + 0x68, 8);
        d.mem.put_u64(body + 0x70, times);
        d.mem.put_u32(times, 326);
        d.mem.put_u32(times + 4, 0x0000_10ab);
        let list = d.alloc(8);
        d.mem.put_u32(list, 4 | 7 << 15);
        d.mem.put_u32(list + 4, 5 | 9 << 15);
        d.mem.put_u32(pawn + 0x40, 2);
        d.mem.put_u64(pawn + 0x48, list);
        for (i, v) in [1.5f32, -2.0, 0.0].iter().enumerate() {
            d.mem.put_u32(pawn + 0x58 + 4 * i, v.to_bits());
        }
        let (t, system, holder) = (d.table("CGameEntitySystem"), d.alloc(0x400), d.alloc(0x800));
        d.mem.put_u64(system, t);
        d.mem.put_u64(system + 0x10, chunk);
        d.mem.put_u64(holder + 0x58, system);
        let mut w = World::find(&d.mem, d.schema(), holder).unwrap();
        assert!(w.is_up(&d.mem));
        (d, w)
    }

    #[test]
    fn entities_are_listed_by_class_and_kind() {
        let (d, mut w) = world();
        let all = w.entities(&d.mem);
        assert_eq!(all.iter().map(|e| (e.index, e.class.as_str(), e.kind.as_str())).collect::<Vec<_>>(), [(0, "CWorld", "worldspawn"), (3, "CPawn", "player"), (4, "CAbility", "ability_one"), (5, "CAbility", "ability_two")]);
        assert!(all[1].is("#3") && all[1].is("cpawn") && all[1].is("player") && all[1].is("*") && !all[1].is("#4") && !all[1].is(""));
    }

    #[test]
    fn a_path_goes_through_pointers_lists_and_handles() {
        let (d, mut w) = world();
        let pawn = w.entities(&d.mem)[1].clone();
        let mut get = |p: &str| w.read(&d.mem, &pawn, p);
        assert_eq!(get("m_iHealth"), Ok(Some(Value::Int(600))));
        assert_eq!(get("m_pBody.m_model"), Ok(Some(Value::Text("models/a.vmdl".into()))), "the object's own class, not the declared one");
        assert_eq!(get("m_vecAbilities"), Ok(Some(Value::Count(2))));
        assert_eq!(get("m_vecAbilities[1]"), Ok(Some(Value::Entity(Some(5)))));
        assert_eq!(get("m_vecAbilities[1].m_flCooldownEnd"), Ok(Some(Value::Num(12.5))));
        assert_eq!(get("m_vecAbilities[2]"), Ok(None), "past the end");
        assert_eq!(get("m_vOrigin").unwrap().unwrap().json(), "[1.5,-2,0]");
        assert_eq!(get("m_eOdd"), Ok(None), "a type that isn't known is no value");
        assert_eq!(get("m_iMana").unwrap_err(), "CPawn has no m_iMana on this build");
        assert!(get("m_iHealth[0]").is_err());
    }

    #[test]
    fn a_pose_is_the_shape_in_use_and_its_times_without_the_tick_they_were_made_at() {
        let (mut d, mut w) = world();
        let pawn = w.entities(&d.mem)[1].clone();
        assert_eq!(w.read(&d.mem, &pawn, "pose"), Ok(Some(Value::Text("01020304:ab1".into()))));
        let times = d.mem.ptr(d.mem.ptr(pawn.object + 0x68).unwrap() + 0x70).unwrap();
        d.mem.put_u32(times, 327);
        assert_eq!(w.read(&d.mem, &pawn, "pose"), Ok(Some(Value::Text("01020304:ab1".into()))), "a later tick, the same pose");
        d.mem.put_u32(times + 4, 0x0000_10ac);
        assert_ne!(w.read(&d.mem, &pawn, "pose"), Ok(Some(Value::Text("01020304:ab1".into()))));
        let ability = w.entities(&d.mem)[2].clone();
        assert!(w.read(&d.mem, &ability, "pose").is_err(), "it has no body to pose");
    }

    #[test]
    fn bones_are_known_by_where_they_are_and_how_many_there_are() {
        let (mut d, _) = world();
        let state = d.alloc(0x100);
        let list = |d: &mut Dll, n: usize, from: [f32; 3]| {
            let at = d.alloc(32 * n);
            for i in 0..n {
                for (k, v) in [from[0], from[1], from[2] + i as f32, 1.0, 0.0, 0.6, 0.0, 0.8].iter().enumerate() {
                    d.mem.put_u32(at + 32 * i + 4 * k, v.to_bits());
                }
            }
            at
        };
        let (local, placed) = (list(&mut d, 3, [0.0; 3]), list(&mut d, 3, [100.0, -50.0, 8.0]));
        d.mem.put_u64(state + 0x18, local);
        d.mem.put_u32(state + 0x18 + 16, 1);
        d.mem.put_u32(state + 0x18 + 20, 3);
        d.mem.put_u64(state + 0x80, placed);
        d.mem.put_u64(state + 0x88, 7 << 32 | 9);
        d.mem.put_u32(state + 0x90, 5);
        d.mem.put_u32(state + 0x94, 3);
        let here = [100.0, -50.0, 8.0];
        let got = skeleton(&d.mem, state, 0x100, here).unwrap();
        assert_eq!((got.len(), got[2]), (3, [0.0, 0.0, 2.0, 1.0, 0.0, 0.6, 0.0, 0.8]), "each against its parent, not in the world");
        assert!(Value::Bones(got).json().starts_with("[0,0,0,1,0,0.6,0,0.8,0,0,1,1,"));
        assert_eq!(skeleton(&d.mem, state, 0x100, [0.0, 0.0, 500.0]), None, "nothing there is where the entity is");
        assert_eq!(skeleton(&d.mem, state, 0x40, here), None, "past the end of the state");
        d.mem.put_u32(state + 0x18 + 20, 2);
        assert_eq!(skeleton(&d.mem, state, 0x100, here), None, "a list of some other length is another list");
        d.mem.put_u32(state + 0x18 + 20, 3);
        d.mem.put_u32(local + 32 + 16, 3f32.to_bits());
        assert_eq!(skeleton(&d.mem, state, 0x100, here), None, "one of them is no turn: it isn't a list of bones");
    }

    #[test]
    fn a_name_that_comes_late_is_read() {
        let (mut d, mut w) = world();
        assert_eq!(w.entities(&d.mem)[1].name, "");
        let (name, entry) = (d.string("hero_lash"), d.mem.ptr(w.entities(&d.mem)[1].object + 0x10).unwrap());
        d.mem.put_u64(entry + 0x18, name);
        assert_eq!(w.entities(&d.mem)[1].name, "hero_lash");
    }

    #[test]
    fn an_update_that_moved_something_is_said_not_read() {
        let (mut d, w) = world();
        let mut s = d.schema();
        s.classes.remove("CEntityIdentity");
        let empty = d.alloc(0x800);
        assert!(World::find(&d.mem, s, empty).err().unwrap().contains("CEntityIdentity"));
        assert!(World::find(&d.mem, w.schema, empty).err().unwrap().contains("CGameEntitySystem"));
    }

    #[test]
    fn an_entry_too_small_for_what_is_read_in_it_is_refused() {
        let (mut d, _) = world();
        for (size, designer, name, ok) in [(0x70, 0x20, 0x18, true), (0x28, 0x20, 0x18, true), (4, 4, 4, false), (0x70, 0x69, 0x18, false), (0x70, 0x20, 0x70, false), (0x10_0000, 0x20, 0x18, false)] {
            let mut s = d.schema();
            let c = s.classes.get_mut("CEntityIdentity").unwrap();
            c.size = size;
            for (f, at) in [("m_designerName", designer), ("m_name", name)] {
                c.fields.iter_mut().find(|x| x.name == f).unwrap().offset = at;
            }
            let (t, system, holder) = (d.table("CGameEntitySystem"), d.alloc(0x400), d.alloc(0x800));
            d.mem.put_u64(system, t);
            d.mem.put_u64(holder, system);
            assert_eq!(World::find(&d.mem, s, holder).is_ok(), ok, "{size:#x} {designer:#x} {name:#x}");
        }
    }

    #[test]
    fn a_type_name_or_an_address_that_makes_no_sense_is_no_value() {
        assert_eq!(between("Vector><", "Vector", "<", ">"), None);
        let (mut d, mut w) = world();
        let pawn = w.entities(&d.mem)[1].clone();
        // a list whose address is at the top of memory, asked for an item far down it
        d.mem.put_u64(pawn.object + 0x48, usize::MAX - 4);
        d.mem.put_u32(pawn.object + 0x40, u32::MAX);
        assert_eq!(w.read(&d.mem, &pawn, "m_vecAbilities[1000]"), Ok(None));
        assert_eq!(w.read(&d.mem, &pawn, "m_vecAbilities[18446744073709551615]"), Ok(None));
        let top = TopOfMemory;
        for kind in ["Vector", "CStrongHandle< x >", "CUtlBinaryBlock"] {
            assert_eq!(decode(&top, usize::MAX - 2, kind), None, "{kind}");
        }
        assert_eq!(decode(&top, 0x1000, "CStrongHandle< x >"), None);
        // and an entity system there
        (w.system, w.chunks_at) = (usize::MAX - 4, 0);
        assert!(!w.is_up(&d.mem));
        w.chunks_at = usize::MAX - 4;
        assert!(w.entities(&d.mem).is_empty());
        assert_eq!(w.entity_at(&d.mem, 5000), None);
    }

    /// A memory where every read works and every byte is all ones but for a count of one.
    struct TopOfMemory;
    impl Memory for TopOfMemory {
        fn read(&self, _: usize, buf: &mut [u8]) -> bool {
            buf.fill(0xFF);
            if buf.len() == 4 {
                buf.copy_from_slice(&1u32.to_le_bytes());
            }
            true
        }
    }

    #[test]
    fn values_are_json() {
        assert_eq!(Value::Num(f32::NAN).json(), "null");
        assert_eq!(Value::Num(0.1).json(), "0.1");
        assert_eq!(Value::Text("a\"\\b".into()).json(), "\"a\\\"\\\\b\"");
        assert_eq!((Value::Bool(true).number(), Value::Entity(None).number(), Value::Text("x".into()).number()), (Some(1.0), Some(-1.0), None));
    }
}
