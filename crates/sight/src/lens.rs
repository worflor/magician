//! The spectator's camera: where a point of the world lands on screen, and which way a point of the screen looks.
//!
//! Angles are the game's (`spec_goto x y z pitch yaw`): yaw counter-clockwise from +x, pitch down positive, no roll.
//! A screen point is (x, y) from the middle, x to the right in half widths and y up in half heights: the picture is
//! -1..1 both ways.

use geom::v3::{add, dot, norm, scale, sub, V3};

/// Half the height of the picture at distance 1. The spectator's lens is 90 degrees across 4:3 whatever the window's
/// shape, so its height is fixed and a wider window sees more at the sides (measured against film: 73.74 degrees up
/// and down, docs/reference/camera.md).
pub const HALF_HEIGHT: f64 = 0.75;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub pos: V3,
    pub pitch: f64,
    pub yaw: f64,
    /// The film kit's digital zoom: 2 keeps the middle half of the picture.
    pub zoom: f64,
}

/// A camera's axes, worked out once for many points.
#[derive(Debug, Clone, Copy)]
pub struct Eye {
    pub pos: V3,
    pub forward: V3,
    pub right: V3,
    pub up: V3,
    /// Half the picture's width and height at distance 1.
    pub half: (f64, f64),
}

impl Camera {
    pub fn new(pos: V3, pitch: f64, yaw: f64) -> Camera {
        Camera { pos, pitch, yaw, zoom: 1.0 }
    }

    /// Standing at `pos` with `target` in the middle of the picture.
    pub fn looking_at(pos: V3, target: V3) -> Camera {
        let d = sub(target, pos);
        Camera::new(pos, -d[2].atan2(d[0].hypot(d[1])).to_degrees(), d[1].atan2(d[0]).to_degrees())
    }

    pub fn eye(&self, aspect: f64) -> Eye {
        let (p, y) = (self.pitch.to_radians(), self.yaw.to_radians());
        let h = HALF_HEIGHT / self.zoom.max(1e-6);
        Eye {
            pos: self.pos,
            forward: [p.cos() * y.cos(), p.cos() * y.sin(), -p.sin()],
            right: [y.sin(), -y.cos(), 0.0],
            up: [p.sin() * y.cos(), p.sin() * y.sin(), p.cos()],
            half: (h * aspect, h),
        }
    }
}

impl Eye {
    /// Where a point lands: (x, y, how far in front). `None` behind the lens.
    pub fn project(&self, p: V3) -> Option<(f64, f64, f64)> {
        let d = sub(p, self.pos);
        let z = dot(d, self.forward);
        (z > 1e-3).then(|| (dot(d, self.right) / (z * self.half.0), dot(d, self.up) / (z * self.half.1), z))
    }

    /// The unit direction through a screen point.
    pub fn through(&self, x: f64, y: f64) -> V3 {
        norm(add(self.forward, add(scale(self.right, x * self.half.0), scale(self.up, y * self.half.1))))
    }
}

/// The camera at `pos` that puts `target` at screen point (x, y), with no roll. Turning to face the target and then
/// correcting by what is left converges in a few steps (Lino and Christie's toric space solves the same two angles for
/// two targets; for one it is this).
pub fn placing(pos: V3, target: V3, at: (f64, f64), aspect: f64) -> Camera {
    let mut c = Camera::looking_at(pos, target);
    for _ in 0..12 {
        let e = c.eye(aspect);
        let Some((x, y, _)) = e.project(target) else { break };
        let turn = |now: f64, want: f64, half: f64| ((now * half).atan() - (want * half).atan()).to_degrees();
        let (dx, dy) = (turn(x, at.0, e.half.0), turn(y, at.1, e.half.1));
        if dx.abs() + dy.abs() < 1e-6 {
            break;
        }
        c.yaw -= dx;
        c.pitch = (c.pitch - dy).clamp(-89.0, 89.0);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_and_its_direction_agree() {
        let e = Camera::new([10.0, -4.0, 60.0], 12.0, 130.0).eye(16.0 / 9.0);
        for (x, y) in [(0.0, 0.0), (0.7, -0.4), (-1.0, 1.0)] {
            let p = add(e.pos, scale(e.through(x, y), 250.0));
            let (a, b, _) = e.project(p).unwrap();
            assert!((a - x).abs() < 1e-9 && (b - y).abs() < 1e-9);
        }
        assert!(e.project(sub(e.pos, e.forward)).is_none(), "behind the lens");
    }

    #[test]
    fn the_axes_are_the_games() {
        // yaw 90 looks along +y with +x on the right; pitch is positive looking down
        let e = Camera::new([0.0; 3], 0.0, 90.0).eye(1.0);
        assert!(dot(e.forward, [0.0, 1.0, 0.0]) > 0.999_999 && dot(e.right, [1.0, 0.0, 0.0]) > 0.999_999);
        assert!(Camera::new([0.0; 3], 30.0, 0.0).eye(1.0).forward[2] < -0.49);
        // 45 degrees off the middle is the edge of a 4:3 picture
        let e = Camera::new([0.0; 3], 0.0, 0.0).eye(4.0 / 3.0);
        assert!((e.project([100.0, -100.0, 0.0]).unwrap().0 - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_target_is_put_where_it_was_asked_for() {
        for at in [(0.0, 0.0), (0.33, 0.3), (-0.6, -0.5)] {
            let c = placing([100.0, 50.0, 90.0], [0.0, 0.0, 40.0], at, 16.0 / 9.0);
            let (x, y, _) = c.eye(16.0 / 9.0).project([0.0, 0.0, 40.0]).unwrap();
            assert!((x - at.0).abs() < 1e-4 && (y - at.1).abs() < 1e-4, "{x} {y} for {at:?}");
        }
    }
}
