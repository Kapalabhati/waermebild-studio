//! Comparison with a reference thermometer at several temperatures.
//!
//! Each point says: where the program shows `shown` (after emissivity, air and offset), the true
//! temperature is `real`. Between two points the deviation changes in a straight line; below the
//! lowest and above the highest point the deviation of that point stays. One point alone thus
//! works like an offset. Raw values are never touched.

/// Most points of one calibration.
pub const MAX_POINTS: usize = 12;
/// Points have to be this far apart (in K).
pub const MIN_GAP: f32 = 1.0;
/// Between two points the true temperature may rise at most this much faster or slower than the
/// one shown. Beyond it one of the numbers is wrong.
const MAX_SLOPE: f64 = 5.0;

#[derive(Clone, Copy, PartialEq)]
pub struct Calibration {
    n: usize,
    /// (shown, real) in °C, rising; unused ones are zero
    points: [(f32, f32); MAX_POINTS],
}

/// Why a point cannot be added.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CalError {
    Full,
    /// not a temperature
    Range,
    /// nearly the same shown temperature as this point
    Same(f32, f32),
    /// the true temperature does not rise together with the one shown
    Reversed(f32, f32),
    /// far from the course the other point gives
    Steep(f32, f32),
}

impl Default for Calibration {
    fn default() -> Self {
        Self::NONE
    }
}

/// Also part of the keys that notice changed settings: only the points that count.
impl std::fmt::Debug for Calibration {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.to_text())
    }
}

impl Calibration {
    pub const NONE: Self = Self { n: 0, points: [(0.0, 0.0); MAX_POINTS] };

    pub fn points(&self) -> &[(f32, f32)] {
        &self.points[..self.n]
    }

    pub fn is_empty(&self) -> bool {
        self.n == 0
    }

    /// With one more point, or the reason why it does not fit.
    pub fn with(&self, shown: f32, real: f32) -> Result<Self, CalError> {
        let ok = |t: f32| (-273.0..=5000.0).contains(&t);
        if !ok(shown) || !ok(real) {
            return Err(CalError::Range);
        }
        let at = self.points().partition_point(|p| p.0 < shown);
        // both neighbours; nearly the same temperature is the more helpful message
        let near = || self.points()[at.saturating_sub(1)..(at + 1).min(self.n)].iter().copied();
        if let Some((s, r)) = near().find(|p| (p.0 - shown).abs() < MIN_GAP) {
            return Err(CalError::Same(s, r));
        }
        for (s, r) in near() {
            let slope = (real as f64 - r as f64) / (shown as f64 - s as f64);
            if slope <= 0.0 {
                return Err(CalError::Reversed(s, r));
            }
            if !(1.0 / MAX_SLOPE..=MAX_SLOPE).contains(&slope) {
                return Err(CalError::Steep(s, r));
            }
        }
        if self.n == MAX_POINTS {
            return Err(CalError::Full);
        }
        let mut c = *self;
        c.points.copy_within(at..self.n, at + 1);
        c.points[at] = (shown, real);
        c.n += 1;
        Ok(c)
    }

    pub fn without(&self, i: usize) -> Self {
        let mut c = Self::NONE;
        for p in self.points().iter().enumerate().filter(|p| p.0 != i).map(|p| *p.1) {
            c.points[c.n] = p;
            c.n += 1;
        }
        c
    }

    /// True temperature for a shown one.
    #[inline]
    pub fn apply(&self, shown: f32) -> f32 {
        self.map(shown, |p| p)
    }

    /// The other way round: what was shown at a true temperature.
    pub fn invert(&self, real: f32) -> f32 {
        self.map(real, |p| (p.1, p.0))
    }

    fn map(&self, x: f32, from_to: impl Fn((f32, f32)) -> (f32, f32)) -> f32 {
        let p = self.points();
        if p.is_empty() {
            return x;
        }
        let k = p.partition_point(|p| from_to(*p).0 <= x);
        if k == 0 || k == p.len() {
            let (a, b) = from_to(p[k.saturating_sub(1)]);
            return (x as f64 + (b as f64 - a as f64)) as f32;
        }
        let ((a0, b0), (a1, b1)) = (from_to(p[k - 1]), from_to(p[k]));
        let f = (x as f64 - a0 as f64) / (a1 as f64 - a0 as f64);
        ((b0 as f64 + f * (b1 as f64 - b0 as f64)) as f32).min(b1)
    }

    /// For the settings and the file beside a recording: `20.4>20 98.1>100`.
    pub fn to_text(self) -> String {
        self.points().iter().map(|(s, r)| format!("{s}>{r}")).collect::<Vec<_>>().join(" ")
    }

    /// `None` if a single point is unusable: half a calibration would be a wrong one.
    pub fn parse(text: &str) -> Option<Self> {
        text.split_whitespace().try_fold(Self::NONE, |c, p| {
            let (s, r) = p.split_once('>')?;
            c.with(s.parse().ok()?, r.parse().ok()?).ok()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cal(p: &[(f32, f32)]) -> Calibration {
        p.iter().fold(Calibration::NONE, |c, p| c.with(p.0, p.1).unwrap())
    }

    #[test]
    fn between_and_beyond_the_points() {
        // entered in any order
        let c = cal(&[(60.0, 58.0), (20.0, 21.0), (100.0, 100.0)]);
        assert_eq!(c.points(), [(20.0, 21.0), (60.0, 58.0), (100.0, 100.0)]);
        for (shown, real) in [
            (20.0, 21.0), (60.0, 58.0), (100.0, 100.0), // exactly at the points
            (40.0, 39.5), (80.0, 79.0), (30.0, 30.25), // straight line between them
            (0.0, 1.0), (-40.0, -39.0), (100.5, 100.5), (400.0, 400.0f32), // deviation of the last one
        ] {
            assert!((c.apply(shown) - real).abs() < 1e-4, "{shown}: {} statt {real}", c.apply(shown));
            assert!((c.invert(real) - shown).abs() < 1e-3, "{real} zurück: {}", c.invert(real));
        }
        // one point is an offset, none changes not a single bit
        assert_eq!((cal(&[(50.0, 48.5)]).apply(300.0), cal(&[(50.0, 48.5)]).apply(-20.0)), (298.5, -21.5));
        for x in [-272.123_45f32, 0.0, 36.6, 1e4] {
            assert_eq!(Calibration::NONE.apply(x).to_bits(), x.to_bits());
        }
    }

    #[test]
    fn hotter_never_becomes_colder() {
        let c = cal(&[(0.0, 0.1), (37.3, 36.9), (61.7, 64.2), (99.9, 101.3), (150.1, 148.8)]);
        let v: Vec<f32> = (-20_000..200_000).map(|i| c.apply(i as f32 / 1000.0)).collect();
        assert!(v.windows(2).all(|w| w[1] >= w[0]));
    }

    #[test]
    fn contradictions_are_refused() {
        let c = cal(&[(20.0, 21.0), (60.0, 58.0)]);
        assert_eq!(c.with(60.0, 58.0), Err(CalError::Same(60.0, 58.0)));
        assert_eq!(c.with(60.5, 70.0), Err(CalError::Same(60.0, 58.0)));
        assert_eq!(c.with(20.9, 21.5), Err(CalError::Same(20.0, 21.0)));
        // the same or a lower true temperature although more is shown
        assert_eq!(c.with(80.0, 58.0), Err(CalError::Reversed(60.0, 58.0)));
        assert_eq!(c.with(80.0, 50.0), Err(CalError::Reversed(60.0, 58.0)));
        assert_eq!(c.with(10.0, 25.0), Err(CalError::Reversed(20.0, 21.0)));
        assert_eq!(c.with(40.0, 58.0), Err(CalError::Reversed(60.0, 58.0)));
        // a slip of the finger
        assert_eq!(c.with(80.0, 780.0), Err(CalError::Steep(60.0, 58.0)));
        assert_eq!(c.with(80.0, 58.1), Err(CalError::Steep(60.0, 58.0)));
        for bad in [f32::NAN, f32::INFINITY, -300.0, 9000.0] {
            assert_eq!((c.with(bad, 80.0), c.with(80.0, bad)), (Err(CalError::Range), Err(CalError::Range)));
        }
        let full = (0..MAX_POINTS).fold(Calibration::NONE, |c, i| c.with(i as f32 * 10.0, i as f32 * 10.0).unwrap());
        assert_eq!(full.with(500.0, 500.0), Err(CalError::Full));
        // removing gives exactly what it was before
        assert_eq!(c.with(80.0, 79.0).unwrap().without(2), c);
        assert_eq!(c.without(0).without(0), Calibration::NONE);
    }

    #[test]
    fn text_there_and_back() {
        let c = cal(&[(20.1, 0.1 + 20.2), (1.0 / 3.0, 0.7), (99.99, 101.0)]);
        assert_eq!(Calibration::parse(&c.to_text()), Some(c));
        assert_eq!(Calibration::parse(""), Some(Calibration::NONE));
        for bad in ["20>21 60", "20>x", "20>21 20>25", "60>58 80>20", "NaN>1", "20;21", ">"] {
            assert_eq!(Calibration::parse(bad), None, "{bad}");
        }
        let many: String = (0..40).map(|i| format!("{0}>{0} ", i * 10)).collect();
        assert_eq!(Calibration::parse(&many), None);
    }
}
