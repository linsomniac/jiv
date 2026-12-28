//! Crop, resize, rotate and flip, reduced to a single mapping from the source.

/// A rectangle in whole output pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PxRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl PxRect {
    pub fn new(x: u32, y: u32, w: u32, h: u32) -> Self {
        Self { x, y, w, h }
    }
}

/// How output coordinates turn into source ("native") ones: flip, then swap the axes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Orient {
    pub swap: bool,
    pub flip_x: bool,
    pub flip_y: bool,
}

/// AIDEV-NOTE: However many operations are applied, this stays one source rectangle, one
/// orientation and one output size. That is what makes edits lossless: resizing to 10% and then
/// doubling only ever rewrites `out`, and the picture is resampled once, from the source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub orient: Orient,
    /// Part of the source shown: x0, y0, x1, y1 in source pixels. May be fractional, after a crop
    /// made on a shrunken picture.
    pub src: [f64; 4],
    /// Size of the result, after orientation.
    pub out: (u32, u32),
}

impl Geometry {
    pub fn new(w: u32, h: u32) -> Self {
        Self { orient: Orient::default(), src: [0.0, 0.0, w.into(), h.into()], out: (w, h) }
    }

    /// Swap a width/height pair between output and native axis order.
    pub fn native_size(&self, (w, h): (u32, u32)) -> (u32, u32) {
        if self.orient.swap { (h, w) } else { (w, h) }
    }

    /// Where a rectangle of an output of size `size` lies before orientation is applied.
    pub fn native_rect(&self, r: PxRect, size: (u32, u32)) -> PxRect {
        let x = if self.orient.flip_x { size.0 - r.x - r.w } else { r.x };
        let y = if self.orient.flip_y { size.1 - r.y - r.h } else { r.y };
        if self.orient.swap { PxRect::new(y, x, r.h, r.w) } else { PxRect::new(x, y, r.w, r.h) }
    }

    /// The point of the source at a point of the output.
    pub fn to_source(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let (w, h) = (f64::from(self.out.0), f64::from(self.out.1));
        let x = if self.orient.flip_x { w - x } else { x };
        let y = if self.orient.flip_y { h - y } else { y };
        // From here on as fractions, which do not depend on the axis order.
        let (x, y) = if self.orient.swap { (y / h, x / w) } else { (x / w, y / h) };
        let [x0, y0, x1, y1] = self.src;
        (x0 + x * (x1 - x0), y0 + y * (y1 - y0))
    }

    /// The reverse of `to_source`.
    pub fn from_source(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let [x0, y0, x1, y1] = self.src;
        let (x, y) = ((x - x0) / (x1 - x0), (y - y0) / (y1 - y0));
        let (x, y) = if self.orient.swap { (y, x) } else { (x, y) };
        let (w, h) = (f64::from(self.out.0), f64::from(self.out.1));
        let x = if self.orient.flip_x { w - x * w } else { x * w };
        (x, if self.orient.flip_y { h - y * h } else { y * h })
    }

    /// Output pixels per source pixel, for a result rendered at `size`.
    pub fn scale_at(&self, size: (u32, u32)) -> f64 {
        let (w, h) = self.native_size(size);
        let [x0, y0, x1, y1] = self.src;
        ((f64::from(w) / (x1 - x0)) * (f64::from(h) / (y1 - y0))).sqrt()
    }

    pub fn crop(&mut self, r: PxRect) {
        let n = self.native_rect(r, self.out);
        let (w, h) = self.native_size(self.out);
        let [x0, y0, x1, y1] = self.src;
        let (sx, sy) = ((x1 - x0) / f64::from(w), (y1 - y0) / f64::from(h));
        self.src = [
            snap(x0 + f64::from(n.x) * sx),
            snap(y0 + f64::from(n.y) * sy),
            snap(x0 + f64::from(n.x + n.w) * sx),
            snap(y0 + f64::from(n.y + n.h) * sy),
        ];
        self.out = (r.w, r.h);
    }

    /// Show the whole source again at the current scale. False if it already was.
    pub fn uncrop(&mut self, source: (u32, u32)) -> bool {
        let full = [0.0, 0.0, source.0.into(), source.1.into()];
        if self.src == full {
            return false;
        }
        let (w, h) = self.native_size(self.out);
        let [x0, y0, x1, y1] = self.src;
        let grow = |out: u32, part: f64, whole: u32| {
            ((f64::from(out) / part * f64::from(whole)).round() as u32).max(1)
        };
        self.out = self.native_size((grow(w, x1 - x0, source.0), grow(h, y1 - y0, source.1)));
        self.src = full;
        true
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        self.out = (w.max(1), h.max(1));
    }

    pub fn rotate_cw(&mut self) {
        let o = self.orient;
        self.orient = Orient { swap: !o.swap, flip_x: !o.flip_y, flip_y: o.flip_x };
        self.out = (self.out.1, self.out.0);
    }

    pub fn rotate_ccw(&mut self) {
        for _ in 0..3 {
            self.rotate_cw();
        }
    }

    pub fn flip_h(&mut self) {
        self.orient.flip_x ^= true;
    }

    pub fn flip_v(&mut self) {
        self.orient.flip_y ^= true;
    }
}

/// Remove floating point dust, so a crop on a pixel boundary stays exactly on it.
fn snap(v: f64) -> f64 {
    if (v - v.round()).abs() < 1e-6 { v.round() } else { v }
}
