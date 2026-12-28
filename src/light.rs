//! Conversions between stored values, light, and how colors are perceived.
//!
//! All of them work beyond 0..1 too, because colors are only limited after the last step.

use std::sync::LazyLock;

/// A function of 0..4 looked up instead of computed, with straight lines between the entries. It
/// goes beyond 1 because much of a brightened picture is beyond white for a while.
pub struct Table {
    values: Vec<f32>,
    /// Entries for each 1.0.
    steps: f32,
}

impl Table {
    const REACH: f32 = 4.0;

    pub fn new(steps: u16, f: impl Fn(f64) -> f64) -> Self {
        let count = usize::from(steps) * Self::REACH as usize;
        let values = (0..=count).map(|i| f(i as f64 / f64::from(steps)) as f32).collect();
        Self { values, steps: steps.into() }
    }

    pub fn last(&self) -> f32 {
        self.values[self.values.len() - 1]
    }

    /// None beyond the end.
    pub fn at(&self, v: f32) -> Option<f32> {
        let at = v * self.steps;
        let i = at as usize;
        let (a, b) = (self.values.get(i)?, self.values.get(i + 1)?);
        Some(a + (b - a) * (at - i as f32))
    }
}

// Fine enough for the error to stay far below one 16-bit step.
static DECODE: LazyLock<Table> = LazyLock::new(|| Table::new(8192, decode_exactly));
/// By the square root of the light, because the curve is steep near black.
static ENCODE: LazyLock<Table> = LazyLock::new(|| Table::new(8192, |root| encode_exactly(root * root)));

pub fn decode_exactly(v: f64) -> f64 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

pub fn encode_exactly(v: f64) -> f64 {
    if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

/// Stored (sRGB-encoded) to an amount of light.
pub fn decode(v: f32) -> f32 {
    let a = v.abs();
    DECODE.at(a).unwrap_or_else(|| decode_exactly(a.into()) as f32).copysign(v)
}

/// An amount of light to what is stored.
pub fn encode(v: f32) -> f32 {
    let a = v.abs();
    ENCODE.at(a.sqrt()).unwrap_or_else(|| encode_exactly(a.into()) as f32).copysign(v)
}

/// Brightness of a color given as light. The weights add up to one.
pub fn luminance([r, g, b]: [f32; 3]) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Light to Oklab: lightness, and two axes of color that are independent of it.
/// Matrices by Björn Ottosson, https://bottosson.github.io/posts/oklab/ (public domain).
pub fn to_oklab([r, g, b]: [f32; 3]) -> [f32; 3] {
    let l = (0.412_221_47 * r + 0.536_332_54 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_84 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

pub fn from_oklab([l, a, b]: [f32; 3]) -> [f32; 3] {
    let cube = |v: f32| v * v * v;
    let r = cube(l + 0.396_337_78 * a + 0.215_803_76 * b);
    let m = cube(l - 0.105_561_346 * a - 0.063_854_17 * b);
    let s = cube(l - 0.089_484_18 * a - 1.291_485_5 * b);
    [
        4.076_741_7 * r - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * r + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086_3 * r - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
}

/// Mix in as much of a gray as it takes for the color to stay within 0..`most`.
pub fn toward_gray(c: [f32; 3], gray: f32, most: f32) -> [f32; 3] {
    let gray = gray.min(most);
    let keep = c.iter().fold(1.0f32, |keep, &v| {
        if v > most {
            keep.min((most - gray) / (v - gray))
        } else if v < 0.0 {
            keep.min(gray / (gray - v))
        } else {
            keep
        }
    });
    if keep < 1.0 { c.map(|v| gray + (v - gray) * keep) } else { c }
}
