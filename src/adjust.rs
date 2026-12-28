//! Color and sharpness controls.

use crate::tone::{ALL, Levels, Spline, Tone};

/// All color settings. The default changes nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct Adjust {
    pub brightness: f32,
    pub contrast: f32,
    pub gamma: f32,
    pub saturation: f32,
    /// Degrees.
    pub hue: f32,
    pub red: f32,
    pub green: f32,
    pub blue: f32,
    /// Strength; the radius is one pixel of the *result*.
    pub sharpen: f32,
    /// AIDEV-NOTE: Radius in *source* pixels, so a blurred picture looks the same after a resize
    /// and in a zoomed-out view.
    pub blur: f32,
    pub tone: Tone,
}

impl Default for Adjust {
    fn default() -> Self {
        Self {
            brightness: 1.0,
            contrast: 1.0,
            gamma: 1.0,
            saturation: 1.0,
            hue: 0.0,
            red: 1.0,
            green: 1.0,
            blue: 1.0,
            sharpen: 0.0,
            blur: 0.0,
            tone: Tone::default(),
        }
    }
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
        Colors { sliders: self.clone(), levels, curves }
    }
}

/// The steps a color goes through, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Sliders,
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
    sliders: Adjust,
    /// None where nothing changes.
    levels: [Option<Levels>; 4],
    curves: [Option<Spline>; 4],
}

impl Colors {
    /// For one sRGB-encoded 0..1 color.
    pub fn apply(&self, c: [f32; 3]) -> [f32; 3] {
        self.before(Stage::Done, c)
    }

    /// The color as it enters `stage`, which is what the histograms behind the controls show.
    pub fn before(&self, stage: Stage, mut c: [f32; 3]) -> [f32; 3] {
        if stage > Stage::Sliders {
            c = self.sliders.sliders(c);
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

impl Adjust {
    /// AIDEV-NOTE: The order (contrast, saturation, hue, gamma, brightness, balance) is pxv's.
    /// Contrast pivots on mid-gray, not on the picture's average as in pxv, because the average
    /// would change with a crop or with the part being viewed.
    fn sliders(&self, mut c: [f32; 3]) -> [f32; 3] {
        if self.contrast != 1.0 {
            c = c.map(|v| (v - 0.5) * self.contrast + 0.5);
        }
        if self.saturation != 1.0 {
            let gray = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
            c = c.map(|v| gray + (v - gray) * self.saturation);
        }
        c = c.map(|v| v.clamp(0.0, 1.0));
        if self.hue != 0.0 {
            c = rotate_hue(c, self.hue);
        }
        if self.gamma != 1.0 {
            c = c.map(|v| v.powf(1.0 / self.gamma));
        }
        let balance = [self.red, self.green, self.blue];
        std::array::from_fn(|i| (c[i] * self.brightness * balance[i]).clamp(0.0, 1.0))
    }
}

fn rotate_hue([r, g, b]: [f32; 3], degrees: f32) -> [f32; 3] {
    let max = r.max(g).max(b);
    let chroma = max - r.min(g).min(b);
    if chroma <= 0.0 {
        return [r, g, b];
    }
    let sextant = if max == r {
        (g - b) / chroma
    } else if max == g {
        (b - r) / chroma + 2.0
    } else {
        (r - g) / chroma + 4.0
    };
    let h = sextant + degrees / 60.0;
    [5.0, 3.0, 1.0].map(|n| {
        let k = (n + h).rem_euclid(6.0);
        max - chroma * k.min(4.0 - k).clamp(0.0, 1.0)
    })
}
