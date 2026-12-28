//! Levels and curves.
//!
//! AIDEV-NOTE: Settings are in the familiar 0..255, but pixels go through as floating point, never
//! through a table of 256 values: a 16-bit picture must keep its fine steps.

use crate::histogram::Histogram;

/// Index of the setting that applies to all channels; red, green and blue are 1, 2 and 3.
pub const ALL: usize = 0;
const MAX_POINTS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    /// Below `in_white`.
    pub in_black: u8,
    pub in_white: u8,
    pub gamma: f32,
    /// The outputs may be swapped, which makes a negative.
    pub out_black: u8,
    pub out_white: u8,
}

impl Default for Levels {
    fn default() -> Self {
        Self { in_black: 0, in_white: 255, gamma: 1.0, out_black: 0, out_white: 255 }
    }
}

impl Levels {
    fn span(&self) -> f32 {
        f32::from(self.in_white.saturating_sub(self.in_black).max(1))
    }

    /// Position between the black point, 0, and the white point, 1.
    fn between(&self, v: f32) -> f32 {
        (v * 255.0 - f32::from(self.in_black)) / self.span()
    }

    /// AIDEV-NOTE: What lies beyond the white or black point goes on beyond 1 or 0, where a later
    /// curve can bring it back. A changed output, however, is a limit somebody asked for.
    pub fn apply(&self, v: f32) -> f32 {
        let (from, to) = (f32::from(self.out_black), f32::from(self.out_white));
        let mut t = self.between(v);
        if self.out_black != 0 {
            t = t.max(0.0);
        }
        if self.out_white != 255 {
            t = t.min(1.0);
        }
        if t > 0.0 {
            t = t.powf(1.0 / self.gamma);
        }
        (from + t * (to - from)) / 255.0
    }

    /// The input, 0..255, that comes out halfway. This is how gamma is shown and dragged.
    pub fn mid(&self) -> f32 {
        f32::from(self.in_black) + self.span() * 0.5f32.powf(self.gamma)
    }

    pub fn set_mid(&mut self, x: f32) {
        let t = (x - f32::from(self.in_black)) / self.span();
        self.gamma = (t.clamp(0.0005, 0.9995).ln() / 0.5f32.ln()).clamp(0.1, 10.0);
    }
}

/// Points joined by a smooth line. The first is always at 0 and the last at 255.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    points: Vec<(u8, u8)>,
}

impl Default for Curve {
    fn default() -> Self {
        Self { points: vec![(0, 0), (255, 255)] }
    }
}

impl Curve {
    pub fn inverted() -> Self {
        Self { points: vec![(0, 255), (255, 0)] }
    }

    /// None if they are not in order, or do not reach from 0 to 255.
    pub fn from_points(points: Vec<(u8, u8)>) -> Option<Self> {
        let ends = points.first()?.0 == 0 && points.last()?.0 == 255;
        let ascending = points.windows(2).all(|p| p[0].0 < p[1].0);
        (ends && ascending && points.len() <= MAX_POINTS).then_some(Self { points })
    }

    pub fn points(&self) -> &[(u8, u8)] {
        &self.points
    }

    /// Add a point and return its index, or None if there is no room for one.
    pub fn add(&mut self, x: u8, y: u8) -> Option<usize> {
        if self.points.len() >= MAX_POINTS || self.points.iter().any(|p| p.0.abs_diff(x) <= 2) {
            return None;
        }
        let i = self.points.partition_point(|p| p.0 < x);
        self.points.insert(i, (x, y));
        Some(i)
    }

    /// Move a point, staying between its neighbours. The ends only move up and down.
    pub fn set(&mut self, i: usize, x: u8, y: u8) {
        let last = self.points.len() - 1;
        let x = match i {
            0 => 0,
            _ if i == last => 255,
            _ => x.clamp(self.points[i - 1].0 + 1, self.points[i + 1].0 - 1),
        };
        self.points[i] = (x, y);
    }

    /// False for the ends, which have to stay.
    pub fn remove(&mut self, i: usize) -> bool {
        let inner = i > 0 && i + 1 < self.points.len();
        if inner {
            self.points.remove(i);
        }
        inner
    }

    /// AIDEV-NOTE: Fritsch-Butland tangents: flat at every turning point, a weighted harmonic mean
    /// elsewhere. This is what keeps the line from overshooting between two points.
    pub fn spline(&self) -> Spline {
        let p: Vec<(f32, f32)> =
            self.points.iter().map(|&(x, y)| (f32::from(x) / 255.0, f32::from(y) / 255.0)).collect();
        let width: Vec<f32> = p.windows(2).map(|w| w[1].0 - w[0].0).collect();
        let slope: Vec<f32> = p.windows(2).zip(&width).map(|(w, h)| (w[1].1 - w[0].1) / h).collect();
        let tangent = |i: usize| {
            if i == 0 {
                return slope[0];
            } else if i == slope.len() {
                return slope[i - 1];
            }
            let (a, b) = (slope[i - 1], slope[i]);
            if a * b <= 0.0 {
                return 0.0;
            }
            let (wa, wb) = (2.0 * width[i] + width[i - 1], width[i] + 2.0 * width[i - 1]);
            (wa + wb) / (wa / a + wb / b)
        };
        Spline { points: p.iter().enumerate().map(|(i, &(x, y))| [x, y, tangent(i)]).collect() }
    }
}

/// A curve prepared for evaluation: x, y and slope of each point, all in 0..1.
pub struct Spline {
    points: Vec<[f32; 3]>,
}

impl Spline {
    /// Beyond its ends the curve goes on straight.
    pub fn at(&self, x: f32) -> f32 {
        let ([x0, y0, m0], [x1, y1, m1]) = (self.points[0], self.points[self.points.len() - 1]);
        if x < x0 {
            return y0 + (x - x0) * m0;
        } else if x > x1 {
            return y1 + (x - x1) * m1;
        }
        let i = self.points.partition_point(|p| p[0] < x).clamp(1, self.points.len() - 1);
        let ([x0, y0, m0], [x1, y1, m1]) = (self.points[i - 1], self.points[i]);
        let h = x1 - x0;
        let t = (x - x0) / h;
        let (t2, t3) = (t * t, t * t * t);
        (2.0 * t3 - 3.0 * t2 + 1.0) * y0
            + (t3 - 2.0 * t2 + t) * h * m0
            + (3.0 * t2 - 2.0 * t3) * y1
            + (t3 - t2) * h * m1
    }
}

/// What a point picked in the picture should become.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Black,
    Gray,
    White,
}

/// Both tools for all channels together (index `ALL`) and for each on its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tone {
    pub levels: [Levels; 4],
    pub curves: [Curve; 4],
}

impl Tone {
    /// Stretch each channel over the whole range, giving up half a percent at either end so that
    /// a few stray pixels do not prevent it. Takes what enters the channels' own levels.
    pub fn auto_levels(&mut self, h: &Histogram) {
        let ignore = h.total() as f32 * 0.005;
        for (levels, bins) in self.levels[1..].iter_mut().zip(&h.rgb) {
            let reached = |sum: &mut u32, n: &u32| {
                *sum += n;
                Some(*sum as f32 > ignore)
            };
            let low = bins.iter().scan(0, reached).position(|r| r);
            let high = bins.iter().rev().scan(0, reached).position(|r| r).map(|i| 255 - i);
            if let (Some(low), Some(high)) = (low, high)
                && low < high
            {
                (levels.in_black, levels.in_white) = (low as u8, high as u8);
            }
        }
    }

    /// Give every range of brightness its share of the scale, as an ordinary curve that can be
    /// changed afterwards. Takes what enters the curves.
    pub fn equalize(&mut self, h: &Histogram) {
        if h.total() == 0 {
            return;
        }
        let up_to = |x: usize| h.lum[..=x].iter().sum::<u32>() as f32 / h.total() as f32;
        let points = (0..=8).map(|i| (i * 255 + 4) / 8);
        let points = points.map(|x| (x as u8, (up_to(x) * 255.0).round() as u8)).collect();
        self.curves[ALL] = Curve { points };
    }

    /// Set the channels' own levels so that `sample`, a color as it enters them, comes out black,
    /// white, or without a tint.
    pub fn pick(&mut self, pick: Pick, sample: [f32; 3]) {
        let level = sample.map(|v| (v * 255.0).round() as u8); // limits to 0..255
        let channels = &mut self.levels[1..];
        match pick {
            Pick::Black => {
                for (l, v) in channels.iter_mut().zip(level) {
                    l.in_black = v.min(l.in_white - 1);
                }
            }
            Pick::White => {
                for (l, v) in channels.iter_mut().zip(level) {
                    l.in_white = v.max(l.in_black + 1);
                }
            }
            Pick::Gray => {
                let t: [f32; 3] = std::array::from_fn(|i| channels[i].between(sample[i]));
                let mean = t.iter().sum::<f32>() / 3.0;
                for (l, t) in channels.iter_mut().zip(t) {
                    // Pure black and white cannot be moved by gamma.
                    if t > 0.0 && t < 1.0 && mean < 1.0 {
                        l.gamma = (t.ln() / mean.ln()).clamp(0.1, 10.0);
                    }
                }
            }
        }
    }
}
