//! Is it a good picture. Never whether it can be seen (`see`): a lovely view of the back of a dummy is not a shot, and
//! a clear view from the ankle is not a portrait. The two are reported side by side.
//!
//! The first number is measured, not felt: Secord, Lu, Finkelstein, Singh and Nealen (Perceptual Models of Viewpoint
//! Preference, ACM TOG 30(5), 2011) had people choose between pairs of views and fitted a straight line to their
//! choices. Its best model has five terms and these weights, and the difference of two views' sums goes through a
//! logistic to say how many people would choose one over the other. It was fitted on whole objects on a plain ground, so
//! for a hero in a street it says which way round and how high, and nothing about the street. The rest is the
//! film-maker's common rules, each its own number.

use crate::lens::Eye;
use crate::see::{Moment, Picture, Target, Thing};
use geom::v3::{dot, len, scale, sub, V3};

/// Secord et al.'s Linear-5b: surface visibility, above preference, silhouette length, projected area, eyes.
const PEOPLE: [f64; 5] = [15.0, 2.6, 0.42, 13.0, 670.0];

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Taste {
    /// Linear-5b's sum: only a difference of two means anything (`would_pick`).
    pub people: f64,
    /// How squarely its face is to the lens and in sight, 0 to 1. A study of objects has no opinion on a hero's back.
    pub face: f64,
    /// How much of the subject's outline stands clear of what is behind it, 0 to 1: its readable silhouette.
    pub outline: f64,
    /// The subject's head is in the picture with air above it, 0 to 1.
    pub headroom: f64,
    /// More room in front of the way the subject faces than behind, 0 to 1 (a face to camera needs none).
    pub lead: f64,
    /// The picture is the subject's: nobody else's body, shoulder or gun is in it, 0 to 1.
    pub alone: f64,
    /// The lens is near the subject's own height, 0 to 1. A thing on a table is best seen from above; a hero looked down
    /// on is a chess piece.
    pub level: f64,
    /// The subject's height as a share of the picture's.
    pub tall: f64,
}

/// The share of people who would pick the first view over the second, by the study's own logistic.
pub fn would_pick(a: f64, b: f64) -> f64 {
    1.0 / (1.0 + (b - a).exp())
}

impl Taste {
    /// One number to rank places by, 0 to 1. The study's sum is taken against `among`, the average of the places it is
    /// compared with; the rules pull it down by what they miss.
    pub fn lovely(&self, among: f64) -> f64 {
        would_pick(self.people, among) * (0.25 + 0.35 * self.face + 0.2 * self.outline + 0.1 * self.headroom + 0.1 * self.lead) * (0.4 + 0.6 * self.alone) * (0.4 + 0.6 * self.level)
    }
}

/// How far behind an edge the next thing has to be for the edge to read.
const CLEAR: f64 = 40.0;

/// This much of the picture taken by somebody else, or by the set in between, and it is no longer the subject's picture.
const STRAY: f64 = 0.15;

/// Degrees up from level, lens to subject, that a hero is looked at from; 25 beyond it is a bird's or a mouse's view.
const LEVEL: (f64, f64) = (-10.0, 18.0);

/// The parts of a subject a picture of it is judged by. The face and the eyes are looked for on the head, and a thing
/// without one has neither.
pub struct Parts<'a> {
    pub body: &'a Target,
    pub face: Option<&'a Target>,
    pub eyes: Option<&'a Target>,
}

/// The subject as a picture has it.
pub fn judge(m: &Moment, s: &Parts, eye: &Eye, p: &Picture) -> Taste {
    let body = s.body;
    let mut out = Taste::default();
    let Some(me) = m.cast.first() else { return out };
    // a point's share of the picture: its area, turned to the lens, over the picture's area at that distance
    let (visible, area) = shown(m, body, eye);
    let eyes = s.eyes.map_or(0.0, |e| shown(m, e, eye).1);
    out.face = s.face.map_or(0.0, |f| faced(m, f, eye));
    let middle = me.mark.to_world(body.middle);
    let v = sub(eye.pos, middle);
    let from_top = (v[2] / len(v).max(1e-9)).clamp(-1.0, 1.0).acos();
    use std::f64::consts::PI;
    let up = 90.0 - from_top.to_degrees();
    out.level = (1.0 - (up - LEVEL.1).max(LEVEL.0 - up).max(0.0) / 25.0).max(0.0);
    let above = (-((from_top - 3.0 * PI / 8.0) / (PI / 4.0)).powi(2) / 2.0).exp();
    let mine = |i: usize| p.is(i, 0);
    let (mut edge, mut clear) = (0usize, 0usize);
    let (mut top, mut low, mut left, mut right) = (usize::MAX, 0, usize::MAX, 0);
    for i in 0..p.cells.len() {
        if !mine(i) {
            continue;
        }
        let (x, y) = (i % p.w, i / p.w);
        (top, low, left, right) = (top.min(y), low.max(y), left.min(x), right.max(x));
        let far = p.cells[i].map_or(0.0, |c| c.1);
        for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
            let (a, b) = (x as i64 + dx, y as i64 + dy);
            if a < 0 || b < 0 || a >= p.w as i64 || b >= p.h as i64 {
                continue;
            }
            let n = b as usize * p.w + a as usize;
            if !mine(n) {
                edge += 1;
                clear += usize::from(p.cells[n].is_none_or(|c| c.1 > far + CLEAR));
            }
        }
    }
    // cells' sides overstate a slanted line's length by 4/pi on average
    let outline = edge as f64 * PI / 4.0 / ((p.w + p.h) as f64 / 2.0);
    out.people = PEOPLE[0] * visible + PEOPLE[1] * above + PEOPLE[2] * outline + PEOPLE[3] * area + PEOPLE[4] * eyes;
    // somebody else counts wherever they stand; the set only where it comes in between
    let cast = p.cells.iter().filter(|c| matches!(c, Some((Thing::Cast(k, _), _)) if *k > 0)).count() as f64 / p.cells.len().max(1) as f64;
    let set: f64 = p.in_front(m, eye).iter().filter(|f| m.cast.iter().all(|a| a.name != f.0)).map(|f| f.1).sum();
    out.alone = 1.0 - ((cast + set) / STRAY).min(1.0);
    if edge == 0 {
        return out;
    }
    out.outline = clear as f64 / edge as f64;
    out.tall = (low + 1 - top) as f64 / p.h as f64;
    let head = me.mark.to_world([body.middle[0], body.middle[1], me.body.height]);
    out.headroom = match eye.project(head) {
        // the crown between the top edge and a third of the way down
        Some((_, y, _)) if y > 1.0 => (1.0 - (y - 1.0) * 4.0).max(0.0) * 0.5,
        Some((_, y, _)) => (1.0 - ((y - 0.72).abs() - 0.2).max(0.0) * 1.5).clamp(0.0, 1.0),
        None => 0.0,
    };
    // the way the subject faces, across the picture
    let ahead = sub(me.mark.to_world([1.0, 0.0, 0.0]), me.mark.feet);
    let across = dot(ahead, eye.right);
    let middle = (left + right + 1) as f64 / p.w as f64 - 1.0;
    out.lead = (1.0 - (middle * across.signum() + 0.15 * across.abs()).max(0.0) * 1.6 * across.abs()).clamp(0.0, 1.0);
    out
}

/// Subject- and PBR-aware wrapper over [`judge`]: relaxes humanoid eye-level/headroom constraints for
/// weapons and props, and rewards oblique grazing elevation when the target carries metallic, sheen,
/// glass, or glossy normal/roughness PBR channels.
pub fn judge_subject(
    m: &Moment,
    s: &Parts,
    eye: &Eye,
    p: &Picture,
    kind: crate::body::SubjectKind,
    pbr: Option<resource::material::PbrProfile>,
) -> Taste {
    let Some(me) = m.cast.first() else { return Taste::default() };
    let middle = me.mark.to_world(s.body.middle);
    if !eye.pos.iter().all(|x| x.is_finite()) || !middle.iter().all(|x| x.is_finite()) {
        return Taste::default();
    }
    let mut out = judge(m, s, eye, p);
    let v = sub(eye.pos, middle);
    let from_top = (v[2] / len(v).max(1e-9)).clamp(-1.0, 1.0).acos();
    let up = 90.0 - from_top.to_degrees();

    if !up.is_finite() {
        return out;
    }
    if matches!(kind, crate::body::SubjectKind::WeaponProp | crate::body::SubjectKind::StaticProp) {
        // Weapons and props read well across a wider showcase elevation band (-25..55 deg)
        out.level = (1.0 - (up - 55.0).max(-25.0 - up).max(0.0) / 30.0).max(0.0);
        let visible_in_frame = p.cells.iter().any(|c| matches!(c, Some((Thing::Cast(0, _), _))));
        if visible_in_frame {
            if let Some((x, y, _)) = eye.project(middle) {
                if x.abs() <= 1.0 && y.abs() <= 0.75 {
                    out.headroom = out.headroom.max(0.85);
                }
            }
        }
    }

    if let Some(prof) = pbr {
        if prof.wants_grazing_angle() {
            // Reward oblique elevation around ~32 deg where specular/normal/sheen highlights separate from base albedo
            let grazing = (1.0 - ((up - 32.0).abs() / 35.0)).clamp(0.0, 1.0);
            if out.people.is_finite() { out.people += 0.65 * grazing; }
        }
    }
    out
}

/// How much of a face a picture has, against the most any picture could: its points in sight, each by how squarely it is
/// met, over the same with the lens straight in front.
fn faced(m: &Moment, t: &Target, eye: &Eye) -> f64 {
    let Some(me) = m.cast.first() else { return 0.0 };
    let (mut got, mut most) = (0.0, 0.0);
    for (p, out, _) in t.points.iter().step_by(4) {
        most += out[0].max(0.0);
        let p = me.mark.to_world(*p);
        let to = sub(p, eye.pos);
        let far = len(to);
        let d = scale(to, 1.0 / far.max(1e-9));
        let facing = -dot(sub(me.mark.to_world(*out), me.mark.feet), d);
        if facing > 0.0 && out[0] > 0.0 && eye.project(p).is_some_and(|(x, y, _)| x.abs() <= 1.0 && y.abs() <= 1.0) && m.first(eye.pos, d, far - 0.4).is_none() {
            got += facing * out[0].min(1.0);
        }
    }
    (got / f64::max(most, 1e-9)).min(1.0)
}

/// (the share of a surface that shows, the share of the picture it covers), by its points.
fn shown(m: &Moment, t: &Target, eye: &Eye) -> (f64, f64) {
    let Some(me) = m.cast.first() else { return (0.0, 0.0) };
    let each = t.area / t.points.len().max(1) as f64;
    let (mut seen, mut area, mut n) = (0usize, 0.0, 0usize);
    for (p, out, two) in t.points.iter().step_by(2) {
        n += 1;
        let p = me.mark.to_world(*p);
        let out: V3 = sub(me.mark.to_world(*out), me.mark.feet);
        let Some((x, y, z)) = eye.project(p) else { continue };
        let to = sub(p, eye.pos);
        let far = len(to);
        let d = scale(to, 1.0 / far.max(1e-9));
        let facing = if *two { dot(out, d).abs() } else { -dot(out, d) };
        if facing <= 0.0 || x.abs() > 1.0 || y.abs() > 1.0 || m.first(eye.pos, d, far - 0.4).is_some() {
            continue;
        }
        seen += 1;
        // the solid angle, spread over the picture's plane
        let slant = far / z;
        area += each * facing / (far * far) * slant.powi(3) / (4.0 * eye.half.0 * eye.half.1);
    }
    let n = n.max(1) as f64;
    (seen as f64 / n, area * t.points.len() as f64 / n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::{block, Body, Mark, Surface};
    use crate::lens::Camera;
    use crate::see::Actor;
    use crate::stage::Stage;

    fn slab() -> Body {
        // broad across y, thin along x: its front shows more than its side
        Body::of(block([-4.0, -16.0, 0.0], [4.0, 16.0, 72.0]), vec![0; 12], vec![Surface { mesh: "body".into(), material: "cloth".into(), two_sided: false }])
    }
    fn look(b: &Body, s: &Stage, from: V3, at: V3) -> Taste {
        let m = Moment { stage: s, cast: vec![Actor { name: "Hero", body: b, mark: Mark { feet: [0.0; 3], yaw: 0.0 } }] };
        let eye = Camera::looking_at(from, at).eye(16.0 / 9.0);
        judge(&m, &Parts { body: &Target::whole("Hero", b).unwrap(), face: None, eyes: None }, &eye, &Picture::take(&m, &eye, 96, 54))
    }

    #[test]
    fn people_prefer_the_view_that_shows_more_from_a_little_above() {
        let (b, s) = (slab(), Stage::bare(0.0));
        let front = look(&b, &s, [140.0, 60.0, 80.0], [0.0, 0.0, 40.0]);
        let edge_on = look(&b, &s, [0.0, 150.0, 40.0], [0.0, 0.0, 40.0]);
        let below = look(&b, &s, [140.0, 60.0, 4.0], [0.0, 0.0, 40.0]);
        assert!(would_pick(front.people, edge_on.people) > 0.9, "{} {}", front.people, edge_on.people);
        assert!(front.people > below.people);
        assert!((would_pick(1.0, 1.0) - 0.5).abs() < 1e-12);
    }

    #[test]
    fn the_covered_share_is_the_pictures() {
        // a wall that fills the middle quarter: 1 unit away at 100, half the width and height
        let (w, h) = (100.0 * 0.75 * 16.0 / 9.0, 75.0);
        let b = Body::of(block([-1.0, -w / 2.0, 0.0], [0.0, w / 2.0, h]), vec![0; 12], vec![Surface { mesh: "b".into(), material: "b".into(), two_sided: false }]);
        let s = Stage::of(Vec::new(), Vec::new());
        let m = Moment { stage: &s, cast: vec![Actor { name: "wall", body: &b, mark: Mark { feet: [0.0; 3], yaw: 0.0 } }] };
        let eye = Camera::new([100.0, 0.0, h / 2.0], 0.0, 180.0).eye(16.0 / 9.0);
        let (_, area) = shown(&m, &Target::whole("wall", &b).unwrap(), &eye);
        assert!((area - 0.25).abs() < 0.03, "{area}");
    }

    #[test]
    fn an_outline_against_a_wall_does_not_read_and_a_cut_head_is_marked_down() {
        let b = slab();
        let open = look(&b, &Stage::bare(0.0), [160.0, 0.0, 40.0], [0.0, 0.0, 40.0]);
        let wall = vec![[[-10.0, -400.0, -200.0], [-10.0, 400.0, -200.0], [-10.0, 400.0, 400.0]], [[-10.0, -400.0, -200.0], [-10.0, 400.0, 400.0], [-10.0, -400.0, 400.0]]];
        let against = look(&b, &Stage::of(wall, Vec::new()), [160.0, 0.0, 40.0], [0.0, 0.0, 40.0]);
        assert!(open.outline > 0.7 && against.outline < 0.1, "{} {}", open.outline, against.outline);
        let cut = look(&b, &Stage::bare(0.0), [60.0, 0.0, 20.0], [0.0, 0.0, 10.0]);
        assert!(open.headroom > 0.5 && cut.headroom < 0.2, "{} {}", open.headroom, cut.headroom);
    }

    #[test]
    fn a_face_beats_a_back() {
        let (b, s) = (slab(), Stage::bare(0.0));
        let face = Target::new("face", &b, &|i| b.middle(i)[0] > 3.0).unwrap();
        let from = |x: f64| {
            let m = Moment { stage: &s, cast: vec![Actor { name: "Hero", body: &b, mark: Mark { feet: [0.0; 3], yaw: 0.0 } }] };
            let eye = Camera::looking_at([x, 0.0, 50.0], [0.0, 0.0, 40.0]).eye(16.0 / 9.0);
            judge(&m, &Parts { body: &Target::whole("Hero", &b).unwrap(), face: Some(&face), eyes: None }, &eye, &Picture::take(&m, &eye, 96, 54))
        };
        let (front, back) = (from(150.0), from(-150.0));
        assert!(front.face > 0.8 && back.face == 0.0, "{} {}", front.face, back.face);
        // the study alone can't tell the two sides of a slab apart
        assert!((front.people - back.people).abs() < 0.2 && front.lovely(front.people) > 1.3 * back.lovely(front.people));
    }

    #[test]
    fn a_hero_is_looked_at_from_near_their_own_height() {
        let (b, s) = (slab(), Stage::bare(0.0));
        let eye_level = look(&b, &s, [180.0, 0.0, 60.0], [0.0, 0.0, 40.0]);
        let bird = look(&b, &s, [130.0, 0.0, 170.0], [0.0, 0.0, 40.0]);
        assert!(eye_level.level > 0.999 && bird.level < 0.1, "{} {}", eye_level.level, bird.level);
        assert!(eye_level.lovely(0.0) > 1.3 * bird.lovely(0.0));
    }

    #[test]
    fn a_picture_shared_with_somebody_big_is_not_the_subjects() {
        let (b, s) = (slab(), Stage::bare(0.0));
        let eye = Camera::looking_at([200.0, 0.0, 50.0], [0.0, 0.0, 40.0]).eye(16.0 / 9.0);
        let with = |feet: V3| {
            let m = Moment { stage: &s, cast: vec![Actor { name: "Hero", body: &b, mark: Mark { feet: [0.0; 3], yaw: 0.0 } }, Actor { name: "Other", body: &b, mark: Mark { feet, yaw: 0.0 } }] };
            judge(&m, &Parts { body: &Target::whole("Hero", &b).unwrap(), face: None, eyes: None }, &eye, &Picture::take(&m, &eye, 96, 54))
        };
        let (gone, beside, far) = (with([400.0, 0.0, 0.0]), with([130.0, 40.0, 0.0]), with([-600.0, 200.0, 0.0]));
        assert!(gone.alone > 0.999 && beside.alone < 0.2 && far.alone > 0.8, "{} {} {}", gone.alone, beside.alone, far.alone);
        // the same view of the hero, and less lovely for it
        assert!(beside.lovely(gone.people) < 0.6 * gone.lovely(gone.people));
    }
}
