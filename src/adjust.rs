//! Color and sharpness controls.

/// All slider values. The default changes nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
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
        }
    }
}

impl Adjust {
    pub fn is_identity(&self) -> bool {
        *self == Self::default()
    }

    /// Everything except blur and sharpen, for one sRGB-encoded 0..1 color.
    /// AIDEV-NOTE: The order (contrast, saturation, hue, gamma, brightness, balance) is pxv's.
    /// Contrast pivots on mid-gray, not on the picture's average as in pxv, because the average
    /// would change with a crop or with the part being viewed.
    pub fn color(&self, mut c: [f32; 3]) -> [f32; 3] {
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
