//! Color and sharpness controls.

use crate::{
    grade::{Grade, Grading},
    histogram::Histogram,
    light::{
        Table, decode, decode_exactly, encode, encode_exactly, from_oklab, luminance, to_oklab, toward_gray,
    },
    tone::{ALL, Levels, Spline, Tone},
};

/// All color settings. The default changes nothing. Unless noted, controls go from -100 to 100.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Adjust {
    /// Stops: each doubles the light.
    pub exposure: f32,
    pub warmth: f32,
    pub tint: f32,
    pub contrast: f32,
    pub highlights: f32,
    pub shadows: f32,
    pub vibrance: f32,
    pub saturation: f32,
    /// Degrees.
    pub hue: f32,
    /// The Color tab.
    pub grade: Grade,
    /// Strength; the radius is one pixel of the *result*.
    pub sharpen: f32,
    /// AIDEV-NOTE: Radius in *source* pixels, so a blurred picture looks the same after a resize
    /// and in a zoomed-out view.
    pub blur: f32,
    pub tone: Tone,
}

impl Adjust {
    pub fn is_identity(&self) -> bool {
        *self == Self::default()
    }

    pub fn prepare(&self) -> Colors {
        let tone = &self.tone;
        let levels =
            std::array::from_fn(|i| (tone.levels[i] != Default::default()).then_some(tone.levels[i]));
        let curves =
            std::array::from_fn(|i| (tone.curves[i] != Default::default()).then(|| tone.curves[i].spline()));
        Colors { basic: Basic::new(self), grading: Grading::new(&self.grade), levels, curves }
    }
}

/// The steps a color goes through, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    /// The controls of the Basic tab.
    Basic,
    /// Those of the Color tab.
    Grade,
    /// Levels for all channels, then for each.
    Levels,
    ChannelLevels,
    /// Curves for all channels, then for each.
    Curves,
    ChannelCurves,
    Done,
}

/// `Adjust` prepared for use on many pixels: everything except blur and sharpen.
pub struct Colors {
    /// None where nothing changes, here and below.
    basic: Option<Basic>,
    grading: Option<Grading>,
    levels: [Option<Levels>; 4],
    curves: [Option<Spline>; 4],
}

impl Colors {
    /// For one sRGB-encoded 0..1 color.
    pub fn apply(&self, c: [f32; 3]) -> [f32; 3] {
        self.before(Stage::Done, c).map(|v| v.clamp(0.0, 1.0))
    }

    /// The color as it enters `stage`, which is what the histograms behind the controls show. It
    /// can be brighter than white or darker than black.
    pub fn before(&self, stage: Stage, mut c: [f32; 3]) -> [f32; 3] {
        let basic = self.basic.as_ref().filter(|_| stage > Stage::Basic);
        let grading = self.grading.as_ref().filter(|_| stage > Stage::Grade);
        if basic.is_some() || grading.is_some() {
            c = c.map(decode);
            c = basic.map_or(c, |b| b.apply(c));
            c = grading.map_or(c, |g| g.apply(c));
            c = c.map(encode);
        }
        if let (true, Some(l)) = (stage > Stage::Levels, &self.levels[ALL]) {
            c = c.map(|v| l.apply(v));
        }
        if stage > Stage::ChannelLevels {
            c = std::array::from_fn(|i| self.levels[i + 1].map_or(c[i], |l| l.apply(c[i])));
        }
        if let (true, Some(s)) = (stage > Stage::Curves, &self.curves[ALL]) {
            c = c.map(|v| s.at(v));
        }
        if stage > Stage::ChannelCurves {
            c = std::array::from_fn(|i| self.curves[i + 1].as_ref().map_or(c[i], |s| s.at(c[i])));
        }
        c
    }
}

/// Contrast, highlights and shadows as one curve over the brightness of a pixel, a stored value.
struct Tones {
    /// How bright the brightest a file can hold has become, at least 1.
    white: f32,
    /// -1..1
    contrast: f32,
    highlights: f32,
    shadows: f32,
}

/// The Basic tab prepared for many pixels. Takes and returns light, not stored values.
///
/// AIDEV-NOTE: Nothing here limits a color to what a file can hold: what gets too bright in one
/// step can still be brought back by a later one, up to the last curve. `Colors::apply` limits the
/// final result, and only that.
struct Basic {
    /// White balance and exposure.
    gain: [f32; 3],
    /// None if there is nothing to do. The factor by which to change the light of a pixel, by the
    /// square root of its luminance.
    tones: Option<Table>,
    /// How much of what got too bright is brought back, 0..1.
    recovery: f32,
    /// -1..1
    vibrance: f32,
    saturation: f32,
    /// Sine and cosine.
    hue: (f32, f32),
}

/// Stops by which full warmth makes red brighter and blue darker.
const WARM_STOPS: f32 = 1.0;
/// Stops by which full tint makes red and blue brighter, and green darker by twice that.
const TINT_STOPS: f32 = 0.5;
/// Oklab chroma from which on vibrance does nothing.
const VIVID: f32 = 0.2;

impl Basic {
    /// None if the controls are all at 0.
    fn new(a: &Adjust) -> Option<Self> {
        let others = (Grade::default(), Tone::default());
        let used = Adjust { sharpen: 0.0, blur: 0.0, grade: others.0, tone: others.1, ..a.clone() };
        if used.is_identity() {
            return None;
        }
        let (w, t) = (a.warmth / 100.0 * WARM_STOPS, a.tint / 100.0 * TINT_STOPS);
        let balance = [w + t, -2.0 * t, t - w].map(f32::exp2);
        let exposure = a.exposure.exp2();
        let same_brightness = 1.0 / luminance(balance);
        let tones = Tones {
            white: encode(exposure.max(1.0)),
            contrast: a.contrast / 100.0,
            highlights: a.highlights / 100.0,
            shadows: a.shadows / 100.0,
        };
        let any = tones.contrast != 0.0 || tones.highlights != 0.0 || tones.shadows != 0.0;
        Some(Self {
            tones: any.then(|| Table::new(2048, |root| tones.factor(root * root))),
            recovery: tones.recovery(),
            gain: balance.map(|v| v * same_brightness * exposure),
            vibrance: a.vibrance / 100.0,
            saturation: a.saturation / 100.0,
            hue: a.hue.to_radians().sin_cos(),
        })
    }

    fn apply(&self, c: [f32; 3]) -> [f32; 3] {
        let mut c = std::array::from_fn(|i| c[i] * self.gain[i]);
        if let Some(tones) = &self.tones {
            c = self.relight(c, tones);
        }
        if self.vibrance != 0.0 || self.saturation != 0.0 || self.hue.0 != 0.0 || self.hue.1 != 1.0 {
            c = self.colors(c);
        }
        c
    }

    /// Makes the whole pixel lighter or darker by its brightness, which keeps its color.
    fn relight(&self, c: [f32; 3], tones: &Table) -> [f32; 3] {
        let y = luminance(c);
        let factor = tones.at(y.max(0.0).sqrt()).unwrap_or_else(|| tones.last());
        let c = c.map(|v| v * factor);
        if self.recovery == 0.0 {
            return c;
        }
        // Bright colors are recovered too, by giving up some of the color.
        let fits = toward_gray(c, y * factor, 1.0);
        std::array::from_fn(|i| c[i] + (fits[i] - c[i]) * self.recovery)
    }

    /// Vibrance, saturation and hue, in Oklab.
    fn colors(&self, c: [f32; 3]) -> [f32; 3] {
        if c[0] == c[1] && c[1] == c[2] {
            return c;
        }
        let [l, a, b] = to_oklab(c);
        let dull = (1.0 - a.hypot(b) / VIVID).max(0.0);
        let strength = (1.0 + self.saturation) * (1.0 + self.vibrance * dull);
        let gray = l * l * l;
        if strength <= 0.0 {
            return [gray; 3];
        }
        let (sin, cos) = self.hue;
        let new = from_oklab([l, (a * cos - b * sin) * strength, (a * sin + b * cos) * strength]);
        // Colors too strong to exist would turn into others when cut off.
        toward_gray(new, gray, c[0].max(c[1]).max(c[2]).max(1.0))
    }
}

impl Tones {
    /// Half of the way down is enough to bring back everything; the other half only makes the
    /// highlights darker.
    fn recovery(&self) -> f32 {
        (-2.0 * self.highlights).clamp(0.0, 1.0)
    }

    fn factor(&self, light: f64) -> f64 {
        // At black itself, the factor just above it.
        let light = light.max(1e-8);
        decode_exactly(self.apply(encode_exactly(light) as f32).into()) / light
    }

    /// AIDEV-NOTE: The strengths are as large as they can be without making something brighter come
    /// out darker than something darker, whatever the combination; a test tries them all.
    fn apply(&self, mut y: f32) -> f32 {
        if self.highlights != 0.0 {
            y += (shoulder(y, self.white) - y) * self.recovery();
            // A hump between 0.3 and white, both of which stay.
            let t = ((y - 0.3) / 0.7).clamp(0.0, 1.0);
            y *= 1.0 + 0.22 * self.highlights * (std::f32::consts::PI * t).sin().powi(2);
        }
        if self.shadows != 0.0 {
            // Strongest near black, which itself stays.
            let t = (y / 0.6).min(1.0);
            let weight = 1.0 - t * t * (3.0 - 2.0 * t);
            y *= 1.0 + if self.shadows > 0.0 { 0.8 } else { 0.6 } * self.shadows * weight;
        }
        if self.contrast != 0.0 { s_curve(y, self.contrast) } else { y }
    }
}

/// Bend what is brighter than the middle so that `white` just fits. Straight if it is 1.
fn shoulder(y: f32, white: f32) -> f32 {
    if y <= 0.5 {
        return y;
    }
    let (t, full) = ((y - 0.5) * 2.0, (white - 0.5) * 2.0);
    0.5 + 0.5 * t * (1.0 + t / (full * full)) / (1.0 + t)
}

/// More or less contrast around the middle, by a curve that keeps black, middle and white.
fn s_curve(y: f32, by: f32) -> f32 {
    let k = 1.6 * by.abs();
    let end = k.tanh();
    let x = 2.0 * y - 1.0;
    // Beyond white the curve goes on straight, so that nothing is lost there.
    let inside = x.min(1.0);
    let (bent, slope) = if by > 0.0 {
        ((k * inside).tanh() / end, k * (1.0 - end * end) / end)
    } else {
        ((inside * end).atanh() / k, end / (k * (1.0 - end * end)))
    };
    0.5 + 0.5 * (bent + (x - inside) * slope)
}

impl Adjust {
    /// Set warmth and tint so that `sample`, a color of the source, loses its tint. False if it is
    /// too dark to tell.
    pub fn balance(&mut self, sample: [f32; 3]) -> bool {
        if sample.iter().any(|v| *v < 0.02) {
            return false;
        }
        let [r, g, b] = sample.map(|v| decode(v).log2());
        let warm = (b - r) / 2.0;
        let tint = (g - r - warm) / 3.0;
        self.warmth = (warm / WARM_STOPS * 100.0).clamp(-100.0, 100.0);
        self.tint = (tint / TINT_STOPS * 100.0).clamp(-100.0, 100.0);
        true
    }

    /// Set exposure, contrast, highlights and shadows to suit a picture. Takes what enters them.
    /// Meant as a good start, so it corrects only part of the way.
    pub fn auto(&mut self, h: &Histogram) {
        let [dark, middle, top] = [0.05, 0.5, 0.995].map(|part| h.below(part));
        if dark >= top {
            return;
        }
        let stops = |v: f32| decode(v.max(0.01)).log2();
        let wanted = 0.6 * (stops(0.45) - stops(middle));
        // The highlights can take a little more than there is room for.
        let room = -stops(top) + 0.7;
        self.exposure = (wanted.clamp(-1.0, 2.0).min(room) * 20.0).round() / 20.0;
        let after = |v: f32| encode(decode(v) * self.exposure.exp2());
        let white = encode(self.exposure.exp2().max(1.0));
        let (brightest, bent) = (after(top), shoulder(after(top), white));
        self.highlights = if brightest > 0.99 && brightest > bent {
            // Just enough for the brightest to fit.
            -(50.0 * (brightest - 0.99) / (brightest - bent)).ceil().min(50.0)
        } else {
            0.0
        };
        let too_dark = (0.12 - after(dark)).max(0.0) * if self.exposure > 0.0 { 1.0 } else { 0.5 };
        let too_flat = (0.6 - (brightest.min(1.0) - after(dark))).max(0.0);
        self.shadows = (too_dark * 250.0).round();
        self.contrast = (too_flat * 80.0).round();
    }
}
