//! The Color tab: a wheel for each of three ranges of brightness, and a mixer for eight colors.

use crate::light::{decode, from_oklab, to_oklab, toward_gray};
use std::f32::consts::TAU;

/// Tint and brightness for the shadows, the midtones or the highlights.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wheel {
    /// From the middle of the wheel, right and up, within a circle of 1. The direction is a hue as
    /// in `COLORS`.
    pub tint: [f32; 2],
    /// -100..100
    pub brightness: f32,
}

/// Changes to one of the eight colors, each -100..100.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shift {
    /// All the way is the next color.
    pub hue: f32,
    pub saturation: f32,
    pub brightness: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grade {
    /// In the order of `RANGES`.
    pub wheels: [Wheel; 3],
    /// In the order of `COLORS`.
    pub colors: [Shift; 8],
}

pub const RANGES: [&str; 3] = ["Shadows", "Midtones", "Highlights"];

/// Names and Oklab hues in degrees, ascending. Skin is orange; leaves are between yellow and green.
pub const COLORS: [(&str, f32); 8] = [
    ("Red", 27.0),
    ("Orange", 58.0),
    ("Yellow", 105.0),
    ("Green", 142.0),
    ("Aqua", 195.0),
    ("Blue", 255.0),
    ("Purple", 300.0),
    ("Magenta", 342.0),
];

/// Stops by which full brightness changes the light of a color.
const COLOR_STOPS: f32 = 1.5;
/// How much full brightness of each wheel adds to the Oklab lightness.
///
/// AIDEV-NOTE: These are nearly as large as they can be: with two wheels pulling in opposite
/// directions, something brighter would otherwise come out darker. A test tries them all.
const WHEEL_LIGHTNESS: [f32; 3] = [0.2, 0.1, 0.15];
/// Oklab chroma that a full tint of each wheel adds.
const WHEEL_CHROMA: [f32; 3] = [0.16, 0.11, 0.09];
/// Where the shadows end and the highlights begin, in Oklab lightness. The midtones are in between
/// and overlap both.
const MIDDLE: f32 = 0.55;

/// From 0 to 1 with a soft start and end.
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How much a color counts as one. Nearly gray ones do not, whose hue is little more than noise.
/// Chroma by lightness, so that a color counts the same in any light.
fn colorfulness(lightness: f32, chroma: f32) -> f32 {
    if lightness > 0.0 { smooth((chroma / lightness - 0.01) / 0.06) } else { 0.0 }
}

/// The one of `COLORS` that a stored color belongs to. None if it is gray.
pub fn nearest(c: [f32; 3]) -> Option<usize> {
    let [l, a, b] = to_oklab(c.map(decode));
    if colorfulness(l, a.hypot(b)) == 0.0 {
        return None;
    }
    let hue = b.atan2(a).to_degrees();
    let away = |i: &usize| ((COLORS[*i].1 - hue + 540.0).rem_euclid(360.0) - 180.0).abs();
    (0..COLORS.len()).min_by(|i, j| away(i).total_cmp(&away(j)))
}

/// `Grade` prepared for many pixels. Takes and returns light.
///
/// AIDEV-NOTE: Works in Oklab and limits nothing to what a file can hold, like the Basic tab.
pub struct Grading {
    /// The eight colors by angle, with the first repeated at the end. None if all are at 0.
    mixer: Option<[Mixed; 9]>,
    /// None if all are at 0.
    wheels: Option<[Wheel; 3]>,
}

/// One color of the mixer. Angles in radians.
#[derive(Clone, Copy)]
struct Mixed {
    at: f32,
    turn: f32,
    saturation: f32,
    /// Stops.
    light: f32,
}

impl Grading {
    /// None if the controls are all at 0.
    pub fn new(g: &Grade) -> Option<Self> {
        let count = COLORS.len();
        let hue = |i: usize| (COLORS[i % count].1 + if i < count { 0.0 } else { 360.0 }).to_radians();
        let mixed = |i: usize| {
            // Which color it is; the last is the first again.
            let own = i % count;
            let shift = g.colors[own];
            let gap = match (shift.hue > 0.0, own) {
                (true, _) => hue(own + 1) - hue(own),
                (false, 0) => hue(count) - hue(count - 1),
                (false, _) => hue(own) - hue(own - 1),
            };
            Mixed {
                at: hue(i),
                turn: gap * shift.hue / 100.0,
                saturation: shift.saturation / 100.0,
                light: COLOR_STOPS * shift.brightness / 100.0,
            }
        };
        let default = Grade::default();
        let wheels = std::array::from_fn(|i| Wheel {
            tint: g.wheels[i].tint.map(|v| v * WHEEL_CHROMA[i]),
            brightness: g.wheels[i].brightness / 100.0 * WHEEL_LIGHTNESS[i],
        });
        let new = Self {
            mixer: (g.colors != default.colors).then(|| std::array::from_fn(mixed)),
            wheels: (g.wheels != default.wheels).then_some(wheels),
        };
        (*g != default).then_some(new)
    }

    pub fn apply(&self, c: [f32; 3]) -> [f32; 3] {
        let mut before = to_oklab(c);
        if c[0] == c[1] && c[1] == c[2] {
            // Not even a trace of color from rounding.
            (before[1], before[2]) = (0.0, 0.0);
        }
        let mut lab = before;
        if let Some(mixer) = &self.mixer {
            lab = mix(mixer, lab);
        }
        if let Some(wheels) = &self.wheels {
            lab = tint(wheels, lab);
        }
        if lab == before {
            return c;
        }
        let [l, a, b] = lab;
        let gray = l * l * l;
        if a == 0.0 && b == 0.0 {
            return [gray; 3];
        }
        // Colors too strong to exist would turn into others when cut off. What was made brighter
        // may go beyond white, though.
        let brighter = if before[0] > 0.0 { (l / before[0]).powi(3).max(1.0) } else { 1.0 };
        let most = c[0].max(c[1]).max(c[2]) * brighter;
        toward_gray(from_oklab(lab), gray, most.max(gray).max(1.0))
    }
}

fn mix(mixer: &[Mixed; 9], [l, a, b]: [f32; 3]) -> [f32; 3] {
    let part = colorfulness(l, a.hypot(b));
    if part == 0.0 {
        return [l, a, b];
    }
    let mut hue = b.atan2(a);
    if hue < mixer[0].at {
        hue += TAU;
    }
    let next = mixer.partition_point(|m| m.at <= hue).clamp(1, 8);
    let (from, to) = (mixer[next - 1], mixer[next]);
    let t = (hue - from.at) / (to.at - from.at);
    // AIDEV-NOTE: Hues are mixed in a straight line. A smooth one is steeper in the middle, where
    // it would turn the order of the hues around.
    let turn = part * (from.turn + (to.turn - from.turn) * t);
    let soft = smooth(t);
    let between = |a: f32, b: f32| part * (a + (b - a) * soft);
    // Lightness is the cube root of light.
    let light = (between(from.light, to.light) / 3.0).exp2();
    let strength = light * (1.0 + between(from.saturation, to.saturation));
    let (sin, cos) = turn.sin_cos();
    [l * light, (a * cos - b * sin) * strength, (a * sin + b * cos) * strength]
}

fn tint(wheels: &[Wheel; 3], [l, a, b]: [f32; 3]) -> [f32; 3] {
    let shadows = 1.0 - smooth(l / MIDDLE);
    let highlights = smooth((l - MIDDLE) / (1.0 - MIDDLE));
    let weights = [shadows, 1.0 - shadows - highlights, highlights];
    let sum = |f: &dyn Fn(usize) -> f32| (0..3).map(|i| weights[i] * f(i)).sum::<f32>();
    let new = l + sum(&|i| wheels[i].brightness);
    let new = if l >= 0.0 { new.max(0.0) } else { new };
    // AIDEV-NOTE: Near black in proportion to the lightness, which is a color of the same strength
    // everywhere. More would leave dark pixels with a channel at zero, and their detail lost.
    let light = new.max(0.0);
    let room = 1.8 * light / (1.0 + 0.8 * light);
    [new, a + room * sum(&|i| wheels[i].tint[0]), b + room * sum(&|i| wheels[i].tint[1])]
}
