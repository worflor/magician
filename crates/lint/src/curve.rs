//! A number put through a curve, as an effect file stores it (`m_Curve`): points, each with the slope the curve comes
//! into it at and the one it leaves at. Between two points the curve is the cubic that has those slopes, so it can go
//! past both: of 94 curves in three released skins' effects, 59 do, by up to a fifth of their range (0 to 1000 is
//! really -35 to 1036). The slopes are stored whatever kind of tangent the editor made them from.

use resource::kv3::Value;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
    /// The slope the curve comes into the point at, and the one it leaves at.
    pub into: f64,
    pub out: f64,
}

/// The points in the order they are met. One with none says nothing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Curve(pub Vec<Point>);

impl Curve {
    /// The curve of a float input, or none when the file holds no points or one that is not a number (to the game, which
    /// keeps them in 32 bits: a larger one is none).
    pub fn of(v: &Value) -> Curve {
        let points = v.at("m_Curve.m_spline").map(Value::as_array).unwrap_or(&[]);
        let read = |p: &Value| {
            let f = |k: &str| p.get(k).and_then(Value::as_f64);
            Some((f("x")?, f("y")?, f("m_flSlopeIncoming"), f("m_flSlopeOutgoing")))
        };
        let Some(mut read) = points.iter().map(read).collect::<Option<Vec<_>>>() else { return Curve::default() };
        read.sort_by(|a, b| a.0.total_cmp(&b.0));
        // a point that states no slope is met in a straight line
        let mut c = Curve::straight(read.iter().map(|p| (p.0, p.1)));
        for (p, r) in c.0.iter_mut().zip(&read) {
            (p.into, p.out) = (r.2.unwrap_or(p.into), r.3.unwrap_or(p.out));
        }
        c.within(f64::from(f32::MAX))
    }

    /// The curve, or none when a number of it is past `most`. What is worked out of two of them has to be a number too: a
    /// square of a product of theirs is the most there is.
    fn within(self, most: f64) -> Curve {
        if self.0.iter().all(|p| [p.x, p.y, p.into, p.out].iter().all(|n| n.abs() <= most)) { self } else { Curve::default() }
    }

    /// Straight lines through points in the order they are met.
    pub fn straight(points: impl IntoIterator<Item = (f64, f64)>) -> Curve {
        let mut c: Vec<Point> = points.into_iter().map(|(x, y)| Point { x, y, into: 0.0, out: 0.0 }).collect();
        for i in 1..c.len() {
            let (a, b) = (c[i - 1], c[i]);
            let slope = if b.x > a.x { (b.y - a.y) / (b.x - a.x) } else { 0.0 };
            (c[i - 1].out, c[i].into) = (slope, slope);
        }
        Curve(c)
    }

    /// The value at `x`. Before its first point a curve holds that point's value, and after its last that one's.
    pub fn at(&self, x: f64) -> Option<f64> {
        let (first, last) = (self.0.first()?, self.0.last()?);
        if x <= first.x {
            return Some(first.y);
        }
        Some(self.0.windows(2).find(|w| x <= w[1].x).map_or(last.y, |w| Piece::between(w).at((x - w[0].x) / (w[1].x - w[0].x))))
    }

    /// Where it turns between its points.
    pub fn turns(&self) -> impl Iterator<Item = f64> + '_ {
        self.0.windows(2).flat_map(|w| Piece::between(w).turns().map(|s| w[0].x + s * (w[1].x - w[0].x)))
    }

    /// The least and the most it comes to.
    pub fn span(&self) -> Option<(f64, f64)> {
        let between = self.0.windows(2).flat_map(|w| {
            let p = Piece::between(w);
            p.turns().map(move |s| p.at(s))
        });
        self.0.iter().map(|p| p.y).chain(between).map(|y| (y, y)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    }

    /// The same curve over `(x - from) / wide`, or none where that leaves no numbers to work with.
    pub fn over(&self, from: f64, wide: f64) -> Curve {
        Curve(self.0.iter().map(|p| Point { x: (p.x - from) / wide, y: p.y, into: p.into * wide, out: p.out * wide }).collect()).within(1e75)
    }
}

/// The curve between two points, by how far from one to the other: a straight line, and how much steeper than the line
/// it leaves the first (`out`) and comes into the second (`into`).
#[derive(Clone, Copy)]
struct Piece {
    from: f64,
    rise: f64,
    out: f64,
    into: f64,
}

impl Piece {
    fn between(w: &[Point]) -> Piece {
        let (a, b) = (w[0], w[1]);
        let (wide, rise) = (b.x - a.x, b.y - a.y);
        Piece { from: a.y, rise, out: wide * a.out - rise, into: wide * b.into - rise }
    }

    /// (Two points at one place have nothing between them: it is the second's value there.)
    fn at(&self, s: f64) -> f64 {
        if s.is_nan() { self.from + self.rise } else { self.from + self.rise * s + s * (1.0 - s) * ((1.0 - s) * self.out - s * self.into) }
    }

    /// Where between the two its slope is nothing: the roots of a square.
    fn turns(&self) -> impl Iterator<Item = f64> + use<> {
        let (a, b, c) = (3.0 * (self.out + self.into), -(4.0 * self.out + 2.0 * self.into), self.rise + self.out);
        // the larger of the two by size, and the other from it: neither is the difference of two near numbers
        let q = -0.5 * (b + b.signum() * (b * b - 4.0 * a * c).sqrt());
        [q / a, c / q].into_iter().filter(|s| *s > 0.0 && *s < 1.0)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a test that cannot unwrap has failed
mod tests {
    use super::*;

    fn read(points: &str) -> Curve {
        Curve::of(&resource::kv3::parse_text(&format!("{{ m_Curve = {{ m_spline = [ {points} ] }} }}")).unwrap())
    }

    fn point(x: f64, y: f64, slope: f64) -> String {
        format!("{{ x = {x:?} y = {y:?} m_flSlopeIncoming = {slope:?} m_flSlopeOutgoing = {slope:?} }}, ")
    }

    #[test]
    fn a_curve_goes_past_its_points() {
        // a released skin's: 1 to 8 by its points
        let c = read(&[point(0.0, 1.0, 38.985054), point(0.179556, 8.0, 8.744328), point(0.800519, 8.0, -8.531966), point(1.0, 1.0, -35.09106)].concat());
        let (least, most) = c.span().unwrap();
        assert!(least == 1.0 && (most - 9.341).abs() < 0.001, "{least} {most}");
        // the span is every value it takes, and it takes both ends of it
        let seen: Vec<f64> = (0..=10_000).map(|i| c.at(f64::from(i) / 1e4).unwrap()).collect();
        assert!(seen.iter().all(|y| *y >= least - 1e-9 && *y <= most + 1e-9));
        assert!((seen.iter().cloned().fold(0.0, f64::max) - most).abs() < 1e-5);
        assert!(c.turns().any(|x| (c.at(x).unwrap() - most).abs() < 1e-9));
        // and it meets every point it is given
        assert!(c.0.iter().all(|p| (c.at(p.x).unwrap() - p.y).abs() < 1e-9));
    }

    #[test]
    fn one_that_states_no_slopes_is_straight() {
        let c = read("{ x = 0 y = 2 }, { x = 4 y = 10 }");
        assert_eq!((c.at(1.0), c.at(-1.0), c.at(9.0), c.span()), (Some(4.0), Some(2.0), Some(10.0), Some((2.0, 10.0))));
        assert_eq!(c.over(2.0, 2.0).at(0.0), Some(6.0));
        // level with level ends, a step in one place, and one point alone
        assert_eq!(read(&[point(0.0, 1.0, 0.0), point(1.0, 1.0, 0.0)].concat()).span(), Some((1.0, 1.0)));
        let step = Curve::straight([(0.0, 0.0), (0.0, 1.0)]);
        assert_eq!((step.at(0.0), step.at(0.1), step.span()), (Some(0.0), Some(1.0), Some((0.0, 1.0))));
        assert_eq!(read("{ x = 0.5 y = 3 }").span(), Some((3.0, 3.0)));
    }

    #[test]
    fn one_that_is_not_numbers_says_nothing() {
        for bad in ["", "{ x = 0 }", "{ x = 0 y = 1 }, { x = nan y = 1 }"] {
            let c = resource::kv3::parse_text(&format!("{{ m_Curve = {{ m_spline = [ {bad} ] }} }}")).map(|v| Curve::of(&v)).unwrap_or_default();
            assert_eq!((c.span(), c.at(0.5)), (None, None), "{bad}");
        }
        // numbers, and what is worked out of them is not: they are infinite to the game
        for far in ["{ x = -1e308 y = 0 }, { x = 1e308 y = 1 }", "{ x = 0 y = 0 m_flSlopeOutgoing = 1e308 }, { x = 10 y = 1 }"] {
            assert_eq!(read(far), Curve::default(), "{far}");
        }
        let hill = read("{ x = 0 y = 0 m_flSlopeOutgoing = 4 }, { x = 1 y = 0 m_flSlopeIncoming = -4 }");
        assert_eq!((hill.span(), hill.over(0.0, 1e308)), (Some((0.0, 1.0)), Curve::default()));
        assert!(hill.over(0.0, 1e30).span().is_some_and(|(a, b)| a == 0.0 && (b - 1.0).abs() < 1e-9));
        let steep = read("{ x = -3e38 y = -3e38 m_flSlopeOutgoing = 3e38 }, { x = 3e38 y = 3e38 m_flSlopeIncoming = -3e38 }");
        assert!(steep.span().is_some_and(|(a, b)| a.is_finite() && b.is_finite() && b > 1e76) && steep.at(0.0).is_some_and(f64::is_finite));
        let nan = Value::Object(vec![("m_Curve".into(), Value::Object(vec![("m_spline".into(), Value::Array(vec![Value::Object(vec![("x".into(), Value::Double(0.0)), ("y".into(), Value::Double(f64::NAN))])]))]))]);
        assert_eq!(Curve::of(&nan), Curve::default());
    }
}
