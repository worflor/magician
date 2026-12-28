//! What a camera sees at one moment: how much of a target shows, what hides the rest, and what stands in the way.
//!
//! Everything is asked with rays against the game's own triangles, the map's and the cast's, so each answer has a name
//! on it: not "62% visible" but "62%, the rest behind TargetDummy#5". A back that the game doesn't draw hides nothing
//! here either.

use crate::body::{Body, Mark};
use crate::lens::Eye;
use crate::stage::Stage;
use geom::bvh::Bvh;
use geom::v3::{add, dot, norm, scale, sub, tri_area, tri_normal, Aabb, V3};

/// One of the cast at a moment.
#[derive(Clone, Copy)]
pub struct Actor<'a> {
    pub name: &'a str,
    pub body: &'a Body,
    pub mark: Mark,
}

/// The world at one moment of a shot. The first of the cast is the subject, whose part (or all) the target is.
#[derive(Clone)]
pub struct Moment<'a> {
    pub stage: &'a Stage,
    pub cast: Vec<Actor<'a>>,
}

/// What a shot is of: some or all of the subject's surface.
#[derive(Clone)]
pub struct Target {
    pub name: String,
    /// Which of the body's triangles.
    pub of: Vec<bool>,
    /// The body's number of each of `own`'s, when they are seen through; none when they are solid.
    pub glass: Vec<u32>,
    /// Those triangles alone.
    pub own: Bvh,
    /// Points spread evenly over them: (place, outward, drawn from behind too).
    pub points: Vec<(V3, V3, bool)>,
    /// What each point is on: which of the body's triangles, and where in it. A point of air is on none.
    on: Vec<(u32, f64, f64)>,
    /// The middle of its box.
    pub middle: V3,
    /// Its box, in the body's own space.
    pub bounds: Aabb,
    pub area: f64,
    /// A piece of air rather than a surface: what flies through it must be seen, and nothing of it hides anything.
    pub air: bool,
}

/// Points taken on a target: enough that one hand's width of cover on a hero moves the answer by a point or two.
const POINTS: usize = 400;

impl Target {
    /// The triangles `keep` names: the solid ones, or where none of those is meant, the ones seen through (a glass hand
    /// is worth a picture, and the glow round a hero isn't part of every one).
    pub fn new(name: &str, body: &Body, keep: &dyn Fn(usize) -> bool) -> Option<Target> {
        let solid = body.mesh.tris.len();
        Target::among(name, body, 0..solid, keep).or_else(|| Target::among(name, body, solid..body.count(), keep))
    }

    fn among(name: &str, body: &Body, range: std::ops::Range<usize>, keep: &dyn Fn(usize) -> bool) -> Option<Target> {
        let mut of = vec![false; body.count()];
        range.clone().for_each(|i| of[i] = keep(i));
        let tris: Vec<[V3; 3]> = range.clone().filter(|&i| of[i]).filter_map(|i| body.tri(i).copied()).collect();
        let area: f64 = tris.iter().map(|t| tri_area(t[0], t[1], t[2])).sum();
        if tris.is_empty() || area <= 0.0 {
            return None;
        }
        let sides: Vec<bool> = body.surface.iter().zip(&of).filter(|(_, k)| **k).map(|(s, _)| body.surfaces.get(*s as usize).is_some_and(|s| s.two_sided)).collect();
        // a point every `step` of area, at a place in its triangle that a low-discrepancy sequence picks: the same
        // points every time, and no clumps
        let step = area / POINTS as f64;
        let (mut points, mut on, mut due, mut n) = (Vec::with_capacity(POINTS), Vec::with_capacity(POINTS), step * 0.5, 0u32);
        for ((t, two), i) in tris.iter().zip(sides).zip(range.clone().filter(|&i| of[i])) {
            let a = tri_area(t[0], t[1], t[2]);
            while due < a {
                n += 1;
                let (mut u, mut v) = ((0.5 + f64::from(n) * 0.754_877_666_246_692_7).fract(), (0.5 + f64::from(n) * 0.569_840_290_998_053_3).fract());
                if u + v > 1.0 {
                    (u, v) = (1.0 - u, 1.0 - v);
                }
                let p = add(t[0], add(scale(sub(t[1], t[0]), u), scale(sub(t[2], t[0]), v)));
                points.push((p, norm(tri_normal(t[0], t[1], t[2])), two));
                on.push((i as u32, u, v));
                due += step;
            }
            due -= a;
        }
        let own = Bvh::new(tris);
        let bounds = own.bounds();
        let glass = if range.start > 0 { range.filter(|&i| of[i]).map(|i| i as u32).collect() } else { Vec::new() };
        Some(Target { name: name.into(), of, glass, own, points, on, middle: bounds.center(), bounds, area, air: false })
    }

    /// The same target on the same body in another pose: the same triangles, and the same points of them wherever they
    /// went. A piece of air stays where it is in front of the body.
    pub fn moved(&self, body: &Body) -> Target {
        let mut t = self.clone();
        if self.air || self.of.len() != body.count() {
            return t;
        }
        let of = |i: usize| body.tri(i).copied().unwrap_or_default();
        let tris: Vec<[V3; 3]> = if self.glass.is_empty() { (0..self.of.len()).filter(|&i| self.of[i]).map(of).collect() } else { self.glass.iter().map(|&i| of(i as usize)).collect() };
        for (p, &(i, u, v)) in t.points.iter_mut().zip(&self.on) {
            let q = of(i as usize);
            p.0 = add(q[0], add(scale(sub(q[1], q[0]), u), scale(sub(q[2], q[0]), v)));
            p.1 = norm(tri_normal(q[0], q[1], q[2]));
        }
        t.area = tris.iter().map(|t| tri_area(t[0], t[1], t[2])).sum();
        t.own = Bvh::new(tris);
        t.bounds = t.own.bounds();
        t.middle = t.bounds.center();
        t
    }

    /// A box of air held against the body: where shots, cards or smoke will fly.
    pub fn air(name: &str, lo: V3, hi: V3) -> Option<Target> {
        if (0..3).any(|k| !(hi[k] - lo[k]).is_finite() || hi[k] <= lo[k]) {
            return None;
        }
        // the same low-discrepancy sequence, one dimension up
        let points = (1..=POINTS / 2)
            .map(|n| {
                let q = [0.819_172_513_396_164_4, 0.671_043_606_703_789_2, 0.549_700_477_901_970_4].map(|a: f64| (0.5 + n as f64 * a).fract());
                ([0, 1, 2].map(|k| lo[k] + (hi[k] - lo[k]) * q[k]), [0.0; 3], true)
            })
            .collect();
        let bounds = Aabb { min: lo, max: hi };
        Some(Target { name: name.into(), of: Vec::new(), glass: Vec::new(), own: Bvh::new(Vec::new()), points, on: Vec::new(), middle: bounds.center(), bounds, area: 0.0, air: true })
    }

    /// Horizontal disk / ring volume in air (ground AoE, `RingWave`, projected decals).
    pub fn disk(name: &str, center: V3, radius: f64, thickness: f64) -> Option<Target> {
        if !center.iter().all(|v| v.is_finite() && v.abs() <= 1e7)
            || !radius.is_finite()
            || radius <= 0.0
            || radius > 1e6
            || !(0.0..=1e6).contains(&thickness)
        {
            return None;
        }
        let half_h = (thickness * 0.5).max(0.5);
        let n_pts = POINTS / 2;
        let mut points = Vec::with_capacity(n_pts);
        for n in 1..=n_pts {
            let u1 = (0.5 + n as f64 * 0.819_172_513_396_164_4).fract();
            let u2 = (0.5 + n as f64 * 0.671_043_606_703_789_2).fract();
            let u3 = (0.5 + n as f64 * 0.549_700_477_901_970_4).fract();
            let r = radius * u1.sqrt();
            let theta = std::f64::consts::TAU * u2;
            let z = center[2] + (u3 * 2.0 - 1.0) * half_h;
            points.push(([center[0] + r * theta.cos(), center[1] + r * theta.sin(), z], [0.0, 0.0, 1.0], true));
        }
        let bounds = Aabb {
            min: [center[0] - radius, center[1] - radius, center[2] - half_h],
            max: [center[0] + radius, center[1] + radius, center[2] + half_h],
        };
        Some(Target { name: name.into(), of: Vec::new(), glass: Vec::new(), own: Bvh::new(Vec::new()), points, on: Vec::new(), middle: center, bounds, area: std::f64::consts::PI * radius * radius, air: true })
    }

    /// Oriented capsule volume along segment `[a, b]` (beams, ropes, cables, projectile trails).
    /// Degrades cleanly to a sphere around `a` when `a == b`.
    pub fn capsule(name: &str, a: V3, b: V3, radius: f64) -> Option<Target> {
        if !a.iter().all(|v| v.is_finite() && v.abs() <= 1e7)
            || !b.iter().all(|v| v.is_finite() && v.abs() <= 1e7)
            || !radius.is_finite()
            || radius <= 0.0
            || radius > 1e6
        {
            return None;
        }
        let seg = sub(b, a);
        let len = dot(seg, seg).sqrt();
        if !len.is_finite() {
            return None;
        }
        if len <= 1e-6 {
            return Self::burst(name, a, 0.0, radius);
        }
        let axis = scale(seg, 1.0 / len);
        let ref_up = if axis[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
        let u_ax = norm([
            axis[1] * ref_up[2] - axis[2] * ref_up[1],
            axis[2] * ref_up[0] - axis[0] * ref_up[2],
            axis[0] * ref_up[1] - axis[1] * ref_up[0],
        ]);
        let v_ax = [
            axis[1] * u_ax[2] - axis[2] * u_ax[1],
            axis[2] * u_ax[0] - axis[0] * u_ax[2],
            axis[0] * u_ax[1] - axis[1] * u_ax[0],
        ];
        let n_pts = POINTS / 2;
        let mut points = Vec::with_capacity(n_pts);
        for n in 1..=n_pts {
            let t = (0.5 + n as f64 * 0.819_172_513_396_164_4).fract();
            let u1 = (0.5 + n as f64 * 0.671_043_606_703_789_2).fract();
            let u2 = (0.5 + n as f64 * 0.549_700_477_901_970_4).fract();
            let base = add(a, scale(seg, t));
            let r = radius * u1.sqrt();
            let theta = std::f64::consts::TAU * u2;
            let off = add(scale(u_ax, r * theta.cos()), scale(v_ax, r * theta.sin()));
            points.push((add(base, off), [0.0; 3], true));
        }
        let lo = [0, 1, 2].map(|k| a[k].min(b[k]) - radius);
        let hi = [0, 1, 2].map(|k| a[k].max(b[k]) + radius);
        let bounds = Aabb { min: lo, max: hi };
        Some(Target { name: name.into(), of: Vec::new(), glass: Vec::new(), own: Bvh::new(Vec::new()), points, on: Vec::new(), middle: bounds.center(), bounds, area: 0.0, air: true })
    }

    /// Spherical shell / burst volume in air (muzzle flashes, impact bursts, lingering smoke/sparks).
    pub fn burst(name: &str, center: V3, inner: f64, outer: f64) -> Option<Target> {
        if !center.iter().all(|v| v.is_finite() && v.abs() <= 1e7)
            || !inner.is_finite()
            || !outer.is_finite()
            || inner < 0.0
            || outer <= 0.0
            || outer > 1e6
            || inner > outer
        {
            return None;
        }
        let n_pts = POINTS / 2;
        let mut points = Vec::with_capacity(n_pts);
        let r0_3 = inner * inner * inner;
        let r1_3 = outer * outer * outer;
        for n in 1..=n_pts {
            let u1 = (0.5 + n as f64 * 0.819_172_513_396_164_4).fract();
            let u2 = (0.5 + n as f64 * 0.671_043_606_703_789_2).fract();
            let u3 = (0.5 + n as f64 * 0.549_700_477_901_970_4).fract();
            let r = (r0_3 + (r1_3 - r0_3) * u1).cbrt();
            let z = 2.0 * u2 - 1.0;
            let xy = (1.0 - z * z).max(0.0).sqrt();
            let phi = std::f64::consts::TAU * u3;
            let p = [center[0] + r * xy * phi.cos(), center[1] + r * xy * phi.sin(), center[2] + r * z];
            points.push((p, [0.0; 3], true));
        }
        let bounds = Aabb {
            min: [center[0] - outer, center[1] - outer, center[2] - outer],
            max: [center[0] + outer, center[1] + outer, center[2] + outer],
        };
        Some(Target { name: name.into(), of: Vec::new(), glass: Vec::new(), own: Bvh::new(Vec::new()), points, on: Vec::new(), middle: center, bounds, area: 0.0, air: true })
    }

    /// All of a body.
    pub fn whole(name: &str, body: &Body) -> Option<Target> {
        Target::new(name, body, &|_| true)
    }
}

/// The first thing along a line of sight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Thing {
    Set(u32),
    /// Which of the cast, and which of its triangles.
    Cast(usize, u32),
}

impl Moment<'_> {
    /// The first drawn surface along a ray, and how far.
    pub fn first(&self, o: V3, d: V3, far: f64) -> Option<(Thing, f64)> {
        let s = self.stage;
        let front = |t: &[V3; 3]| dot(tri_normal(t[0], t[1], t[2]), d) < 0.0;
        let drawn = |i: u32| {
            let two = s.material.get(i as usize).and_then(|&m| s.two_sided.get(m as usize)).copied().unwrap_or(true);
            two || front(&s.seen.tris[i as usize])
        };
        let mut best = s.seen.ray(o, d, 1e-3, far, &drawn).map(|h| (Thing::Set(h.tri), h.t));
        for (k, a) in self.cast.iter().enumerate() {
            let far = best.map_or(far, |b| b.1);
            if let Some((tri, t)) = meet(a, o, d, far) {
                best = Some((Thing::Cast(k, tri), t));
            }
        }
        best
    }

    /// What a picture of `target` shows along a ray: the first drawn surface, or the target itself in front of it where the
    /// target is seen through.
    pub fn shows(&self, target: &Target, o: V3, d: V3, far: f64) -> Option<(Thing, f64)> {
        let first = self.first(o, d, far);
        let me = self.cast.first().filter(|_| !target.glass.is_empty());
        let glass = me.and_then(|me| me.mark.ray(&target.own, o, d, first.map_or(far, |f| f.1), &|_| true));
        glass.and_then(|h| Some((Thing::Cast(0, *target.glass.get(h.tri as usize)?), h.t))).or(first)
    }

    /// What a thing is called.
    pub fn name(&self, t: Thing) -> String {
        match t {
            Thing::Set(i) => self.stage.name_of(i).to_string(),
            Thing::Cast(k, _) => self.cast.get(k).map_or_else(String::new, |a| a.name.to_string()),
        }
    }
}

/// Where a ray meets one of the cast's drawn faces.
fn meet(a: &Actor, o: V3, d: V3, far: f64) -> Option<(u32, f64)> {
    let b = a.body;
    let within = a.mark.to_body(add(o, d));
    let from = a.mark.to_body(o);
    let way = sub(within, from);
    let drawn = |i: u32| {
        let t = &b.mesh.tris[i as usize];
        b.surface.get(i as usize).and_then(|&s| b.surfaces.get(s as usize)).is_some_and(|s| s.two_sided) || dot(tri_normal(t[0], t[1], t[2]), way) < 0.0
    };
    b.mesh.ray(from, way, 1e-3, far, &drawn).map(|h| (h.tri, h.t))
}

/// What a camera gets of the target at a moment.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Glance {
    /// Of what the target would show from here with nothing in the way and no edge to the picture, the share that does.
    pub seen: f64,
    /// The share of it inside the picture.
    pub framed: f64,
    /// The share of the picture it would cover.
    pub size: f64,
    /// Who hides it and how much of it, the most first.
    pub hidden_by: Vec<(String, f64)>,
}

/// A quick look: the target's points, each weighed by how much picture it is worth. For trying many places.
/// `every`: 1 looks at all of the points, 9 at one in nine.
pub fn glimpse(m: &Moment, target: &Target, eye: &Eye, every: usize) -> (f64, f64) {
    let Some(me) = m.cast.first() else { return (0.0, 0.0) };
    let (mut all, mut inside, mut seen) = (0.0, 0.0, 0.0);
    for (p, n, two) in target.points.iter().step_by(every.max(1)) {
        let (p, n) = (me.mark.to_world(*p), sub(me.mark.to_world(*n), me.mark.feet));
        let to = sub(p, eye.pos);
        let far = geom::v3::len(to);
        let d = scale(to, 1.0 / far.max(1e-9));
        let facing = -dot(n, d);
        let worth = if target.air { 1.0 } else if *two { facing.abs() } else { facing.max(0.0) } / (far * far).max(1.0);
        if worth <= 0.0 {
            continue;
        }
        // hidden by the target itself: not a part this side shows
        if me.mark.ray(&target.own, eye.pos, d, far - 0.5, &|_| true).is_some() {
            continue;
        }
        all += worth;
        if eye.project(p).is_some_and(|(x, y, _)| x.abs() <= 1.0 && y.abs() <= 1.0) {
            inside += worth;
            if m.first(eye.pos, d, far - 0.5).is_none() {
                seen += worth;
            }
        }
    }
    if all > 0.0 {
        (seen / all, inside / all)
    } else {
        (0.0, 0.0)
    }
}

/// How well a camera shows each of the target's points: nothing of one that is hidden, turned away or out of the
/// picture, all of one whose surface is within 70 degrees of facing it, and less the more it is seen from the side.
pub fn shown(m: &Moment, target: &Target, eye: &Eye) -> Vec<f64> {
    let Some(me) = m.cast.first() else { return vec![0.0; target.points.len()] };
    let one = |(p, n, two): &(V3, V3, bool)| {
        let (p, n) = (me.mark.to_world(*p), sub(me.mark.to_world(*n), me.mark.feet));
        if eye.project(p).is_none_or(|(x, y, _)| x.abs() > 1.0 || y.abs() > 1.0) {
            return 0.0;
        }
        let to = sub(p, eye.pos);
        let far = geom::v3::len(to);
        let d = scale(to, 1.0 / far.max(1e-9));
        let facing = if target.air { 1.0 } else if *two { dot(n, d).abs() } else { -dot(n, d) };
        // seen flatter than 12 degrees it is a line, not a surface
        if facing < 0.2 || me.mark.ray(&target.own, eye.pos, d, far - 0.5, &|_| true).is_some() || m.first(eye.pos, d, far - 0.5).is_some() {
            return 0.0;
        }
        (facing / 0.35).min(1.0)
    };
    target.points.iter().map(one).collect()
}

/// Cells across a target's box when it is looked at closely.
const FINE: usize = 72;

/// A close look: the target's own part of the picture cell by cell, at the same fineness whatever its size on screen.
pub fn glance(m: &Moment, target: &Target, eye: &Eye) -> Glance {
    let mut out = Glance::default();
    let Some(me) = m.cast.first() else { return out };
    if target.air {
        return through(m, target, eye);
    }
    let b = target.bounds;
    let (mut lo, mut hi, mut behind) = ([f64::MAX; 2], [f64::MIN; 2], 0usize);
    for i in 0..8 {
        let p = [if i & 1 == 0 { b.min[0] } else { b.max[0] }, if i & 2 == 0 { b.min[1] } else { b.max[1] }, if i & 4 == 0 { b.min[2] } else { b.max[2] }];
        match eye.project(me.mark.to_world(p)) {
            Some((x, y, _)) => {
                lo = [lo[0].min(x), lo[1].min(y)];
                hi = [hi[0].max(x), hi[1].max(y)];
            }
            None => behind += 1,
        }
    }
    if behind == 8 {
        return out;
    }
    // a box that reaches behind the lens has no edge on screen: the picture and as much again round it stands for it
    if behind > 0 {
        (lo, hi) = ([-3.0; 2], [3.0; 2]);
    }
    let (lo, hi) = (lo.map(|v| v.max(-3.0)), hi.map(|v| v.min(3.0)));
    if lo[0] >= hi[0] || lo[1] >= hi[1] {
        return out;
    }
    let (mut would, mut inside, mut shows) = (0usize, 0usize, 0usize);
    let mut hiders: Vec<(Thing, usize)> = Vec::new();
    for j in 0..FINE {
        for i in 0..FINE {
            let x = lo[0] + (hi[0] - lo[0]) * (i as f64 + 0.5) / FINE as f64;
            let y = lo[1] + (hi[1] - lo[1]) * (j as f64 + 0.5) / FINE as f64;
            let d = eye.through(x, y);
            let Some(h) = me.mark.ray(&target.own, eye.pos, d, 1e6, &|_| true) else { continue };
            would += 1;
            if x.abs() > 1.0 || y.abs() > 1.0 {
                continue;
            }
            inside += 1;
            match m.first(eye.pos, d, h.t - 0.2) {
                None => shows += 1,
                Some((t, _)) => {
                    let same = |a: &Thing| match (a, &t) {
                        (Thing::Cast(a, _), Thing::Cast(b, _)) => a == b,
                        (Thing::Set(a), Thing::Set(b)) => m.stage.name_of(*a) == m.stage.name_of(*b),
                        _ => false,
                    };
                    match hiders.iter_mut().find(|(a, _)| same(a)) {
                        Some(h) => h.1 += 1,
                        None => hiders.push((t, 1)),
                    }
                }
            }
        }
    }
    if would == 0 {
        return out;
    }
    let share = |n: usize| n as f64 / would as f64;
    let cell = (hi[0] - lo[0]) * (hi[1] - lo[1]) / (FINE * FINE) as f64 / 4.0;
    out.seen = share(shows);
    out.framed = share(inside);
    out.size = inside as f64 * cell;
    hiders.sort_by_key(|h| std::cmp::Reverse(h.1));
    out.hidden_by = hiders.into_iter().map(|(t, n)| (m.name(t), share(n))).collect();
    out
}

/// A close look at air: its points one by one.
fn through(m: &Moment, target: &Target, eye: &Eye) -> Glance {
    let mut out = Glance::default();
    let Some(me) = m.cast.first() else { return out };
    let one = 1.0 / target.points.len().max(1) as f64;
    let (mut lo, mut hi) = ([1.0f64; 2], [-1.0f64; 2]);
    for (p, ..) in &target.points {
        let p = me.mark.to_world(*p);
        let Some((x, y, _)) = eye.project(p).filter(|(x, y, _)| x.abs() <= 1.0 && y.abs() <= 1.0) else { continue };
        out.framed += one;
        lo = [lo[0].min(x), lo[1].min(y)];
        hi = [hi[0].max(x), hi[1].max(y)];
        let to = sub(p, eye.pos);
        let far = geom::v3::len(to);
        match m.first(eye.pos, scale(to, 1.0 / far.max(1e-9)), far - 0.5) {
            None => out.seen += one,
            Some((t, _)) => {
                let name = m.name(t);
                match out.hidden_by.iter_mut().find(|h| h.0 == name) {
                    Some(h) => h.1 += one,
                    None => out.hidden_by.push((name, one)),
                }
            }
        }
    }
    out.size = (hi[0] - lo[0]).max(0.0) * (hi[1] - lo[1]).max(0.0) / 4.0;
    out.hidden_by.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    out
}

/// A cell of a picture: what is there and how far.
pub type Cell = Option<(Thing, f64)>;

/// The whole picture, cell by cell.
pub struct Picture {
    pub w: usize,
    pub h: usize,
    pub cells: Vec<Cell>,
}

impl Picture {
    pub fn take(m: &Moment, eye: &Eye, w: usize, h: usize) -> Picture {
        Picture::with(eye, w, h, &|d| m.first(eye.pos, d, 1e5))
    }

    /// The same, with a target that is seen through in it.
    pub fn of(m: &Moment, target: &Target, eye: &Eye, w: usize, h: usize) -> Picture {
        Picture::with(eye, w, h, &|d| m.shows(target, eye.pos, d, 1e5))
    }

    fn with(eye: &Eye, w: usize, h: usize, look: &dyn Fn(V3) -> Cell) -> Picture {
        let mut cells = Vec::with_capacity(w * h);
        for j in 0..h {
            for i in 0..w {
                cells.push(look(eye.through((i as f64 + 0.5) / w as f64 * 2.0 - 1.0, 1.0 - (j as f64 + 0.5) / h as f64 * 2.0)));
            }
        }
        Picture { w, h, cells }
    }

    pub fn is(&self, i: usize, who: usize) -> bool {
        matches!(self.cells.get(i), Some(Some((Thing::Cast(k, _), _))) if *k == who)
    }

    /// What stands between the lens and the subject and how much of the picture it takes, the most first: the rest of
    /// the cast, and what of the set is under half way there and is not ground (a wall that runs along the
    /// side of a picture to the subject frames it).
    pub fn in_front(&self, m: &Moment, eye: &Eye) -> Vec<(String, f64)> {
        let Some(me) = m.cast.first() else { return Vec::new() };
        let from = eye.pos;
        let r = me.mark.feet;
        let near = geom::v3::len([r[0] - from[0], r[1] - from[1], 0.0]) - 24.0;
        let mut out: Vec<(String, f64)> = Vec::new();
        for (i, c) in self.cells.iter().enumerate() {
            let Some((t, far)) = c else { continue };
            let (x, y) = (((i % self.w) as f64 + 0.5) / self.w as f64 * 2.0 - 1.0, 1.0 - ((i / self.w) as f64 + 0.5) / self.h as f64 * 2.0);
            let d = eye.through(x, y);
            let flat = far * d[0].hypot(d[1]);
            let counts = match t {
                Thing::Cast(0, _) => false,
                Thing::Cast(..) => flat < near,
                Thing::Set(k) => {
                    let q = &m.stage.seen.tris[*k as usize];
                    flat < near * 0.4 && norm(tri_normal(q[0], q[1], q[2]))[2].abs() < 0.7
                }
            };
            if counts {
                let name = m.name(*t);
                match out.iter_mut().find(|o| o.0 == name) {
                    Some(o) => o.1 += 1.0,
                    None => out.push((name, 1.0)),
                }
            }
        }
        out.iter_mut().for_each(|o| o.1 /= self.cells.len() as f64);
        out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        out
    }

    /// The picture as clay: the subject light, its target gold, others red where they stand in front, the set grey.
    pub fn clay(&self, m: &Moment, target: &Target, eye: &Eye) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.cells.len() * 4);
        for (i, c) in self.cells.iter().enumerate() {
            let (x, y) = (((i % self.w) as f64 + 0.5) / self.w as f64 * 2.0 - 1.0, 1.0 - ((i / self.w) as f64 + 0.5) / self.h as f64 * 2.0);
            let d = eye.through(x, y);
            let rgb = match c {
                None => [26.0, 30.0, 44.0],
                Some((t, far)) => {
                    let n = match t {
                        Thing::Set(k) => {
                            let q = &m.stage.seen.tris[*k as usize];
                            norm(tri_normal(q[0], q[1], q[2]))
                        }
                        Thing::Cast(a, k) => {
                            let a = &m.cast[*a];
                            let q = a.body.tri(*k as usize).copied().unwrap_or_default();
                            norm(sub(a.mark.to_world(tri_normal(q[0], q[1], q[2])), a.mark.feet))
                        }
                    };
                    let light = 0.35 + 0.45 * dot(n, d).abs() + 0.2 * n[2].max(0.0);
                    let base = match t {
                        Thing::Set(_) => [118.0, 124.0, 138.0],
                        Thing::Cast(0, k) if target.of.get(*k as usize).copied().unwrap_or(false) => [244.0, 190.0, 66.0],
                        Thing::Cast(0, _) => [226.0, 222.0, 214.0],
                        Thing::Cast(..) => [214.0, 92.0, 84.0],
                    };
                    let air = (-far / 2600.0).exp();
                    [0, 1, 2].map(|k| base[k] * light * air + [26.0, 30.0, 44.0][k] * (1.0 - air))
                }
            };
            out.extend(rgb.map(|v| v.clamp(0.0, 255.0) as u8));
            out.push(255);
        }
        out
    }
}

/// The wall within `room` of a place, as its nearest point and how far that is. A floor may be nearer: a camera can lie low.
pub fn near_wall(s: &Stage, p: V3, room: f64) -> Option<(V3, f64)> {
    let (tri, at, d) = s.walls.nearest(p, room, &|_| true)?;
    let t = &s.walls.tris[tri as usize];
    let floor = norm(tri_normal(t[0], t[1], t[2]))[2] > 0.7 && d > room * 0.4;
    (!floor).then_some((at, d))
}

/// Why a camera can't stand at a place of the set, `None` when it can: too near a wall or in one, or outside the part of
/// the map that was read.
pub fn walled(s: &Stage, p: V3, room: f64) -> Option<String> {
    if !s.bounds.iter().any(|b| (0..3).all(|k| p[k] >= b.min[k] && p[k] <= b.max[k])) {
        return Some("it is outside the part of the map that was read".into());
    }
    if let Some((_, d)) = near_wall(s, p, room) {
        return Some(format!("it is {d:.0} units from a wall"));
    }
    // inside a solid, the first thing met in most directions is the back of a wall
    let ways = [[1.0, 0.1, 0.05], [-1.0, 0.13, 0.02], [0.07, 1.0, 0.03], [0.11, -1.0, 0.09], [0.6, 0.6, 0.5], [-0.6, -0.5, 0.6], [0.05, 0.02, 1.0]];
    let backs = ways.iter().filter(|w| s.walls.ray(p, norm(**w), 1e-3, 4000.0, &|_| true).is_some_and(|h| h.facing < 0.0)).count();
    (backs * 2 > ways.len()).then(|| "it is inside a wall".into())
}

/// Which of the cast a camera would be up against at a moment.
pub fn crowded(m: &Moment, p: V3, room: f64) -> Option<String> {
    m.cast.iter().find_map(|a| {
        let q = a.mark.to_body(p);
        a.body.mesh.nearest(q, room, &|_| true).map(|n| format!("it is {:.0} units from {}", n.2, a.name))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::{block, Surface};
    use crate::lens::Camera;

    fn man() -> Body {
        // a body, and a small thing held out in front of the chest
        let mut t = block([-8.0, -10.0, 0.0], [8.0, 10.0, 72.0]);
        let n = t.len();
        t.extend(block([14.0, -4.0, 44.0], [20.0, 4.0, 52.0]));
        let s = (0..t.len()).map(|i| u32::from(i >= n)).collect();
        Body::of(t, s, vec![Surface { mesh: "body".into(), material: "cloth".into(), two_sided: false }, Surface { mesh: "held".into(), material: "gem".into(), two_sided: false }])
    }
    fn held(b: &Body) -> Target {
        Target::new("gem", b, &|i| b.surfaces[b.surface[i] as usize].named("gem")).unwrap()
    }
    const WIDE: f64 = 16.0 / 9.0;

    #[test]
    fn a_thing_in_front_shows_whole_and_from_behind_its_holder_hides_it() {
        let (b, s) = (man(), Stage::bare(0.0));
        let m = Moment { stage: &s, cast: vec![Actor { name: "Hero", body: &b, mark: Mark { feet: [0.0; 3], yaw: 0.0 } }] };
        let t = held(&b);
        let front = Camera::looking_at([120.0, 0.0, 60.0], [17.0, 0.0, 48.0]).eye(WIDE);
        let g = glance(&m, &t, &front);
        assert!(g.seen > 0.99 && g.framed > 0.99 && g.hidden_by.is_empty(), "{g:?}");
        let back = Camera::looking_at([-120.0, 0.0, 60.0], [17.0, 0.0, 48.0]).eye(WIDE);
        let g = glance(&m, &t, &back);
        assert!(g.seen < 0.01, "{g:?}");
        assert_eq!(g.hidden_by[0].0, "Hero");
        // the quick look agrees with the close one
        assert!(glimpse(&m, &t, &front, 3).0 > 0.99 && glimpse(&m, &t, &back, 3).0 < 0.01);
    }

    #[test]
    fn a_glass_hand_is_aimed_at_and_hides_nothing() {
        let (mut b, s) = (man(), Stage::bare(0.0));
        // the thing held out is glass now, and there is a glow round the whole man
        b.glass = b.mesh.tris[12..].to_vec();
        b.glass.extend(block([-30.0, -30.0, 0.0], [30.0, 30.0, 90.0]));
        b.mesh = Bvh::new(b.mesh.tris[..12].to_vec());
        b.surface.extend([2; 12]);
        b.surfaces.push(Surface { mesh: "aura".into(), material: "glow".into(), two_sided: false });
        assert_eq!(Target::whole("Hero", &b).unwrap().bounds.max[2], 72.0, "a glow is no part of a hero");
        let t = held(&b);
        assert_eq!((t.bounds.min[0], t.bounds.max[0], t.of.iter().filter(|o| **o).count()), (14.0, 20.0, 12));
        let m = Moment { stage: &s, cast: vec![Actor { name: "Hero", body: &b, mark: Mark { feet: [0.0; 3], yaw: 0.0 } }] };
        let front = Camera::looking_at([120.0, 0.0, 60.0], [17.0, 0.0, 48.0]).eye(WIDE);
        let back = Camera::looking_at([-120.0, 0.0, 60.0], [17.0, 0.0, 48.0]).eye(WIDE);
        assert!(glance(&m, &t, &front).seen > 0.99 && glimpse(&m, &t, &front, 3).0 > 0.99);
        assert!(glance(&m, &t, &back).seen < 0.01, "the man himself is in the way");
        // a picture shows it from the front, and the man through it for everybody else
        let ahead = norm(sub([17.0, 0.0, 48.0], front.pos));
        assert!(matches!(m.shows(&t, front.pos, ahead, 1e5), Some((Thing::Cast(0, i), _)) if t.of[i as usize]));
        assert!(matches!(m.first(front.pos, ahead, 1e5), Some((Thing::Cast(0, i), _)) if i < 12));
        assert!(matches!(m.shows(&t, back.pos, norm(sub([17.0, 0.0, 48.0], back.pos)), 1e5), Some((Thing::Cast(0, i), _)) if i < 12));
    }

    #[test]
    fn who_is_in_the_way_is_named_and_measured() {
        let (b, s) = (man(), Stage::bare(0.0));
        let at = |x: f64, y: f64| Mark { feet: [x, y, 0.0], yaw: 180.0 };
        let hero = Actor { name: "Hero", body: &b, mark: Mark { feet: [0.0; 3], yaw: 0.0 } };
        let t = held(&b);
        let eye = Camera::looking_at([150.0, 0.0, 60.0], [17.0, 0.0, 48.0]).eye(WIDE);
        let m = Moment { stage: &s, cast: vec![hero, Actor { name: "Dummy", body: &b, mark: at(110.0, 0.0) }] };
        let g = glance(&m, &t, &eye);
        assert!(g.seen < 0.01 && g.hidden_by[0].0 == "Dummy" && g.hidden_by[0].1 > 0.99, "{g:?}");
        let front = Picture::take(&m, &eye, 64, 36).in_front(&m, &eye);
        assert!(front[0].0 == "Dummy" && front[0].1 > 0.1, "{front:?}");
        // the same dummy behind the hero hides nothing and is not in front
        let m = Moment { stage: &s, cast: vec![hero, Actor { name: "Dummy", body: &b, mark: at(-60.0, 0.0) }] };
        assert!(glance(&m, &t, &eye).seen > 0.99 && Picture::take(&m, &eye, 64, 36).in_front(&m, &eye).is_empty());
    }

    #[test]
    fn a_wall_by_the_lens_is_in_front_and_one_by_the_subject_frames_it() {
        let b = man();
        let panel = |x: f64| vec![[[x, 10.0, -10.0], [x, 200.0, -10.0], [x, 200.0, 300.0]], [[x, 10.0, -10.0], [x, 200.0, 300.0], [x, 10.0, 300.0]]];
        let front = |x: f64| {
            let s = Stage::of(panel(x), Vec::new());
            let m = Moment { stage: &s, cast: vec![Actor { name: "Hero", body: &b, mark: Mark { feet: [0.0; 3], yaw: 0.0 } }] };
            let eye = Camera::looking_at([200.0, 0.0, 50.0], [0.0, 0.0, 40.0]).eye(WIDE);
            Picture::take(&m, &eye, 96, 54).in_front(&m, &eye).iter().map(|f| f.1).sum::<f64>()
        };
        assert!(front(150.0) > 0.2 && front(60.0) == 0.0, "{} {}", front(150.0), front(60.0));
    }

    #[test]
    fn half_out_of_the_picture_is_half_seen() {
        let (b, s) = (man(), Stage::bare(0.0));
        let m = Moment { stage: &s, cast: vec![Actor { name: "Hero", body: &b, mark: Mark { feet: [0.0; 3], yaw: 0.0 } }] };
        let t = held(&b);
        // the gem's middle on the picture's right edge
        let c = crate::lens::placing([120.0, 0.0, 48.0], [20.0, 0.0, 48.0], (1.0, 0.0), WIDE);
        let g = glance(&m, &t, &c.eye(WIDE));
        assert!((0.35..0.65).contains(&g.framed) && (g.seen - g.framed).abs() < 1e-9, "{g:?}");
    }

    #[test]
    fn a_wall_hides_from_its_drawn_side_only() {
        let b = man();
        let wall = vec![[[60.0, -50.0, 0.0], [60.0, 50.0, 0.0], [60.0, 50.0, 100.0]], [[60.0, -50.0, 0.0], [60.0, 50.0, 100.0], [60.0, -50.0, 100.0]]];
        let mut s = Stage::of(wall.clone(), wall);
        s.two_sided = vec![false];
        let hero = |x: f64| Actor { name: "Hero", body: &b, mark: Mark { feet: [x, 0.0, 0.0], yaw: 0.0 } };
        let t = held(&b);
        // the wall faces +x: from +x it hides what is behind it, from -x its back is not drawn
        let look = |m: &Moment, from: f64| glance(m, &t, &Camera::looking_at([from, 0.0, 48.0], [m.cast[0].mark.feet[0] + 17.0, 0.0, 48.0]).eye(WIDE)).seen;
        let m = Moment { stage: &s, cast: vec![hero(0.0)] };
        assert!(look(&m, 160.0) < 0.01);
        s.two_sided = vec![true];
        let m = Moment { stage: &s, cast: vec![Actor { mark: Mark { feet: [100.0, 0.0, 0.0], yaw: 180.0 }, ..hero(0.0) }] };
        let c = Camera::looking_at([-40.0, 0.0, 48.0], [83.0, 0.0, 48.0]).eye(WIDE);
        assert!(glance(&m, &t, &c).seen < 0.01, "drawn from both sides");
        s.two_sided = vec![false];
        let m = Moment { stage: &s, cast: vec![Actor { mark: Mark { feet: [100.0, 0.0, 0.0], yaw: 180.0 }, ..hero(0.0) }] };
        assert!(glance(&m, &t, &c).seen > 0.99, "its back is not drawn");
    }

    #[test]
    fn a_camera_can_t_stand_in_a_wall_or_a_hero() {
        let b = man();
        let s = Stage::of(Vec::new(), block([100.0, -50.0, 0.0], [200.0, 50.0, 100.0]));
        let m = Moment { stage: &s, cast: vec![Actor { name: "Hero", body: &b, mark: Mark { feet: [0.0; 3], yaw: 0.0 } }] };
        let at = |p: V3| walled(&s, p, 12.0).or_else(|| crowded(&m, p, 12.0));
        assert!(at([150.0, 0.0, 50.0]).unwrap().contains("inside a wall"));
        assert!(at([95.0, 0.0, 50.0]).unwrap().contains("from a wall"));
        assert!(at([5.0, 16.0, 50.0]).unwrap().contains("units from Hero"));
        assert_eq!(at([50.0, 40.0, 50.0]), None);
    }
}
