//! Rays through the game's own physics.
//!
//! The server answers "what is along this line" for everything in it: the map, props, and each hero's hitboxes posed as
//! they are on that tick. The engine's own function is asked (`host`, through the table `rtti` finds), so no skeleton,
//! clip or blend has to be worked out here. It isn't the game's bullet code, which has a radius, penetration and lag
//! compensation of its own: it is the question of what lies along a line.
//!
//! This module is the part that is bytes: what the question is made of and what comes back. The layouts are those of
//! [Deadworks](https://github.com/Deadworks-net/deadworks) and [modlock](https://github.com/hideouthq/modlock), both
//! MIT, rewritten here; no code of theirs is copied.

/// What a ray is for. Bits of the engine's interaction layers.
pub const SOLID: u64 = 1;
pub const HITBOX: u64 = 1 << 1;
/// Triggers and the volumes that tint the screen: there, but nothing anyone stands on or is stopped by.
pub const UNSEEN_VOLUMES: u64 = 1 << 2 | 1 << 24;

/// The sets of objects a query looks in. A hero's collision hull is a keyframed body, and it encloses its hitboxes:
/// a ray that is to reach those leaves keyframed bodies out.
pub const EVERY_SET: u8 = 0x0F;
pub const KEYFRAMED: u8 = 0x02;
/// The map: a ray stops at a floor or a wall whatever entity it was cast for, and looks at nothing beyond.
pub const STATIC: u8 = 0x01;

/// The size of the engine's ray (a line is all zeroes: no offset, no radius, shape 0).
pub const RAY: usize = 48;
/// The size of the engine's answer.
pub const RESULT: usize = 0xC0;

/// What the engine is told to collide with and how.
#[derive(Debug, Clone, Copy)]
pub struct Query {
    pub from: [f32; 3],
    pub to: [f32; 3],
    /// Layers to hit, and layers to pass through.
    pub with: u64,
    pub without: u64,
    /// Only this object, or everything.
    pub only: Option<usize>,
    /// Which sets of objects to look in.
    pub objects: u8,
}

/// The first thing along a ray.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    /// How far along, from 0 at its start to 1 at its end.
    pub fraction: f32,
    pub point: [f32; 3],
    pub normal: [f32; 3],
    /// The object hit, and the hitbox if it was one (a `CHitBox`), with its bone.
    pub entity: usize,
    pub hitbox: usize,
    pub bone: i16,
    /// The ray began inside it.
    pub inside: bool,
}

/// Something that casts rays. The server's physics, or a test's.
pub trait Tracer {
    /// `Ok(None)` is a ray that hit nothing. `Err` is an answer that makes no sense, which is what a layout an update
    /// moved would give.
    fn trace(&self, q: &Query) -> Result<Option<Hit>, String>;
}

/// The attributes of a query, at offset 8 of the filter: what to hit, what to leave out, and the defaults the engine's
/// own queries have (hit solid things, ignore disabled pairs).
pub fn attributes(with: u64, without: u64, objects: u8) -> [u8; 56] {
    let mut a = [0u8; 56];
    a[0..8].copy_from_slice(&with.to_le_bytes());
    a[8..16].copy_from_slice(&without.to_le_bytes());
    // two entities and two owners to leave out: none
    a[24..40].fill(0xFF);
    a[44..46].copy_from_slice(&u16::MAX.to_le_bytes()); // every detail layer
    a[47] = objects; // static 1, keyframed 2, dynamic 4, locatable 8
    a[49] = 0x49; // hit solid, ignore disabled pairs, and the engine's own default bit
    a
}

/// An empty answer: nothing hit, and no triangle, bone or second triangle.
pub fn empty_result() -> [u8; RESULT] {
    let mut r = [0u8; RESULT];
    r[0x3C..0x40].copy_from_slice(&1f32.to_le_bytes()); // the body transform's rotation, w
    r[0xAC..0xB0].copy_from_slice(&1f32.to_le_bytes());
    r[0xB0..0xB8].fill(0xFF);
    r[0xB8..0xBA].fill(0xFF);
    r
}

/// Read the answer the engine wrote.
pub fn answer(r: &[u8; RESULT]) -> Result<Option<Hit>, String> {
    let u64_at = |o: usize| u64::from_le_bytes(r[o..o + 8].try_into().unwrap_or_default()) as usize;
    let f32_at = |o: usize| f32::from_le_bytes([r[o], r[o + 1], r[o + 2], r[o + 3]]);
    let vector = |o: usize| [f32_at(o), f32_at(o + 4), f32_at(o + 8)];
    let (fraction, inside) = (f32_at(0xAC), r[0xBB] != 0);
    if !(0.0..=1.0).contains(&fraction) || r[0xBB] > 1 {
        return Err(format!("the engine's answer to a ray makes no sense (fraction {fraction}): its layout has moved"));
    }
    if fraction >= 1.0 && !inside {
        return Ok(None);
    }
    let hit = Hit { fraction, point: vector(0x9C), normal: vector(0x90), entity: u64_at(0x08), hitbox: u64_at(0x10), bone: i16::from_le_bytes([r[0xB8], r[0xB9]]), inside };
    if hit.point.iter().chain(&hit.normal).any(|v| !v.is_finite()) {
        return Err("the engine's answer to a ray has a point that is no number: its layout has moved".into());
    }
    Ok(Some(hit))
}

/// Does an answer agree with itself and with what was asked? It says how far along the ray the hit is and also where it
/// is, and those are one place. An update that moved a field makes them two, however sensible each looks by itself.
pub fn agrees(q: &Query, h: &Hit) -> Result<(), String> {
    if h.inside {
        return Ok(());
    }
    let off = (0..3).map(|k| (q.from[k] + (q.to[k] - q.from[k]) * h.fraction - h.point[k]).powi(2)).sum::<f32>().sqrt();
    if off > AGREES {
        return Err(format!("the engine's answer to a ray contradicts itself (what it hit is {off:.1} units from the ray's own length along it): its layout has moved"));
    }
    Ok(())
}

/// How far (in units) a hit's place may be from the same place worked out from how far along the ray it is.
const AGREES: f32 = 1.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_read_where_the_engine_writes_it() {
        assert_eq!(answer(&empty_result()), Ok(None));
        let mut r = empty_result();
        r[0x08..0x10].copy_from_slice(&0x1234u64.to_le_bytes());
        r[0x10..0x18].copy_from_slice(&0x5678u64.to_le_bytes());
        for (i, v) in [1.0f32, 2.0, 3.0].iter().enumerate() {
            r[0x9C + 4 * i..0xA0 + 4 * i].copy_from_slice(&v.to_le_bytes());
        }
        r[0xAC..0xB0].copy_from_slice(&0.5f32.to_le_bytes());
        r[0xB8..0xBA].copy_from_slice(&7i16.to_le_bytes());
        let h = answer(&r).unwrap().unwrap();
        assert_eq!((h.fraction, h.point, h.entity, h.hitbox, h.bone, h.inside), (0.5, [1.0, 2.0, 3.0], 0x1234, 0x5678, 7, false));
        r[0xAC..0xB0].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(answer(&r).unwrap_err().contains("layout"));
    }

    #[test]
    fn an_answer_that_contradicts_itself_is_a_layout_that_moved() {
        let q = Query { from: [0.0, 0.0, 100.0], to: [0.0, 0.0, -100.0], with: SOLID, without: 0, only: None, objects: EVERY_SET };
        let h = Hit { fraction: 0.5, point: [0.0, 0.0, 0.1], normal: [0.0, 0.0, 1.0], entity: 1, hitbox: 0, bone: -1, inside: false };
        assert_eq!(agrees(&q, &h), Ok(()));
        assert!(agrees(&q, &Hit { fraction: 0.25, ..h }).unwrap_err().contains("layout has moved"));
        assert!(agrees(&q, &Hit { point: h.normal, normal: h.point, fraction: 0.4, ..h }).is_err());
        assert!(agrees(&q, &Hit { fraction: 0.0, inside: true, ..h }).is_ok(), "a ray that began inside has no place it met");
    }

    #[test]
    fn a_query_says_its_layers_and_skips_nobody() {
        let a = attributes(HITBOX, 0, EVERY_SET);
        assert_eq!(a[0], 2);
        assert!(a[24..40].iter().all(|b| *b == 0xFF));
        assert_eq!((a[44], a[45], a[47], a[49]), (0xFF, 0xFF, 0x0F, 0x49));
    }
}
