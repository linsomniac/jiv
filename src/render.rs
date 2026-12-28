//! Source + recipe -> pixels. The same code draws the screen and writes files.

use crate::{
    adjust::Adjust,
    geometry::{Geometry, PxRect},
    recipe::Recipe,
    shapes,
    source::{Pixels, Source},
};
use rayon::prelude::*;
use std::sync::LazyLock;

/// Gaussian radius of the sharpening mask, in result pixels.
const SHARPEN_SIGMA: f64 = 1.0;
/// Rows resampled together; large enough that rows shared by two blocks cost little.
const BLOCK_ROWS: usize = 64;

/// Straight-alpha RGBA in 0..1, sRGB-encoded.
#[derive(Clone, Debug)]
pub struct Buf {
    pub w: u32,
    pub h: u32,
    pub px: Vec<[f32; 4]>,
}

impl Buf {
    pub fn to_rgba8(&self) -> Vec<[u8; 4]> {
        self.px.par_iter().map(|p| p.map(|v| (v * 255.0 + 0.5) as u8)).collect()
    }

    pub fn to_rgba16(&self) -> Vec<[u16; 4]> {
        self.px.par_iter().map(|p| p.map(|v| (v * 65535.0 + 0.5) as u16)).collect()
    }

    /// Put an opaque background behind the picture.
    pub fn flatten(&mut self, bg: [u8; 3]) {
        let bg = bg.map(|v| f32::from(v) / 255.0);
        self.px.par_iter_mut().for_each(|p| {
            let a = p[3];
            if a < 1.0 {
                *p = [0, 1, 2, 3].map(|i| if i == 3 { 1.0 } else { bg[i] + (p[i] - bg[i]) * a });
            }
        });
    }
}

/// Render everything at the recipe's own size.
pub fn render(src: &Source, recipe: &Recipe) -> Buf {
    let size = recipe.geometry.out;
    render_region(src, recipe, size, PxRect::new(0, 0, size.0, size.1))
}

/// Render `region` of the picture as it looks scaled to `size`.
pub fn render_region(src: &Source, recipe: &Recipe, size: (u32, u32), region: PxRect) -> Buf {
    let radii = Radii::new(recipe, size);
    let padded = radii.pad(region, size);
    let buf = resample(src, &recipe.geometry, size, padded);
    let mut buf = crop_buf(apply_adjust(buf, &recipe.adjust, radii), padded, region);
    shapes::draw(&mut buf, &recipe.shapes, &recipe.geometry, size, region);
    buf
}

/// Filter sizes in pixels of the picture being rendered.
#[derive(Clone, Copy, Debug)]
pub struct Radii {
    blur: f64,
    sharpen: f64,
}

impl Radii {
    pub fn new(recipe: &Recipe, size: (u32, u32)) -> Self {
        let g = &recipe.geometry;
        let zoom = g.scale_at(size) / g.scale_at(g.out);
        let sharpen = if recipe.adjust.sharpen > 0.0 { SHARPEN_SIGMA * zoom } else { 0.0 };
        Self { blur: f64::from(recipe.adjust.blur) * g.scale_at(size), sharpen }
    }

    /// Grow a region by what the filters reach, so its edges come out right.
    pub fn pad(&self, r: PxRect, size: (u32, u32)) -> PxRect {
        let m = (reach(self.blur) + reach(self.sharpen)) as u32;
        let (x, y) = (r.x.saturating_sub(m), r.y.saturating_sub(m));
        let (x1, y1) = ((r.x + r.w + m).min(size.0), (r.y + r.h + m).min(size.1));
        PxRect::new(x, y, x1 - x, y1 - y)
    }
}

pub fn crop_buf(buf: Buf, from: PxRect, to: PxRect) -> Buf {
    if from == to {
        return buf;
    }
    let (dx, dy) = ((to.x - from.x) as usize, (to.y - from.y) as usize);
    let px = buf
        .px
        .chunks(from.w as usize)
        .skip(dy)
        .take(to.h as usize)
        .flat_map(|row| &row[dx..dx + to.w as usize])
        .copied()
        .collect();
    Buf { w: to.w, h: to.h, px }
}

// ---------------------------------------------------------------------------------------------
// Resampling

static LINEAR8: LazyLock<Vec<f32>> = LazyLock::new(|| linear_table(256));
static LINEAR16: LazyLock<Vec<f32>> = LazyLock::new(|| linear_table(65536));

fn linear_table(n: usize) -> Vec<f32> {
    let decode = |v: f64| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    (0..n).map(|i| decode(i as f64 / (n - 1) as f64) as f32).collect()
}

fn encode_srgb(v: f32) -> f32 {
    if v <= 0.003_130_8 { v.max(0.0) * 12.92 } else { 1.055 * v.min(1.0).powf(1.0 / 2.4) - 0.055 }
}

/// Which source pixels make up each output pixel along one axis.
struct Axis {
    taps: Vec<(usize, Vec<f32>)>,
}

impl Axis {
    /// Lanczos-3 weights for outputs `from..from + count` of `n` spread over source `a..b`.
    /// AIDEV-NOTE: Taps are confined to `a..b`, so what was cropped away cannot bleed back in.
    fn new(a: f64, b: f64, n: u32, from: u32, count: u32) -> Self {
        let step = (b - a) / f64::from(n);
        let stretch = step.max(1.0);
        let (lo, hi) = ((a + 1e-6).floor() as i64, (b - 1e-6).ceil() as i64);
        let taps = (from..from + count)
            .map(|i| {
                let center = a + (f64::from(i) + 0.5) * step;
                let first = ((center - 3.0 * stretch - 0.5).ceil() as i64).max(lo);
                let last = ((center + 3.0 * stretch - 0.5).floor() as i64).min(hi - 1);
                let w: Vec<f64> =
                    (first..=last).map(|j| lanczos3((j as f64 + 0.5 - center) / stretch)).collect();
                let sum: f64 = w.iter().sum();
                let keep = |v: &f64| (v / sum).abs() > 1e-6;
                let start = w.iter().position(keep).unwrap_or(0);
                let end = w.iter().rposition(keep).unwrap_or(0);
                let w = w[start..=end].iter().map(|v| (v / sum) as f32).collect();
                (first as usize + start, w)
            })
            .collect();
        Self { taps }
    }

    /// Every output pixel is exactly one source pixel.
    fn is_copy(&self) -> bool {
        self.taps.iter().all(|(_, w)| w.len() == 1)
    }
}

fn lanczos3(x: f64) -> f64 {
    if x.abs() < 1e-9 {
        return 1.0;
    }
    if x.abs() >= 3.0 {
        return 0.0;
    }
    let p = std::f64::consts::PI * x;
    3.0 * p.sin() * (p / 3.0).sin() / (p * p)
}

/// Crop, scale and orient; no color work. `region` is in pixels of a result of size `size`.
pub fn resample(src: &Source, g: &Geometry, size: (u32, u32), region: PxRect) -> Buf {
    let native = g.native_rect(region, size);
    let (nw, nh) = g.native_size(size);
    let [x0, y0, x1, y1] = g.src;
    let ax = Axis::new(x0, x1, nw, native.x, native.w);
    let ay = Axis::new(y0, y1, nh, native.y, native.h);
    let stride = src.width as usize;
    // AIDEV-NOTE: Shrinking averages light, so it must happen in linear light; done on encoded
    // values, fine bright detail goes dark. Enlarging interpolates encoded values instead, where
    // Lanczos ringing is far less visible.
    let linear = g.scale_at(size) < 1.0;
    let px = match &src.pixels {
        Pixels::U8(p) => {
            let fetch = |i: usize| p[i].map(|v| f32::from(v) / 255.0);
            let color = |i: usize| p[i].map(|v| LINEAR8[usize::from(v)]);
            scale(&ax, &ay, stride, linear, src.has_alpha, fetch, color)
        }
        Pixels::U16(p) => {
            let fetch = |i: usize| p[i].map(|v| f32::from(v) / 65535.0);
            let color = |i: usize| p[i].map(|v| LINEAR16[usize::from(v)]);
            scale(&ax, &ay, stride, linear, src.has_alpha, fetch, color)
        }
    };
    orient(Buf { w: native.w, h: native.h, px }, g)
}

fn scale(
    ax: &Axis,
    ay: &Axis,
    stride: usize,
    linear: bool,
    alpha: bool,
    encoded: impl Fn(usize) -> [f32; 4] + Sync,
    light: impl Fn(usize) -> [f32; 4] + Sync,
) -> Vec<[f32; 4]> {
    let w = ax.taps.len();
    let mut out = vec![[0.0f32; 4]; w * ay.taps.len()];
    if ax.is_copy() && ay.is_copy() {
        out.par_chunks_mut(w).zip(&ay.taps).for_each(|(row, (y, _))| {
            for (o, (x, _)) in row.iter_mut().zip(&ax.taps) {
                *o = encoded(y * stride + x);
            }
        });
        return out;
    }

    // Colors are weighted by alpha, so invisible pixels contribute no color.
    let fetch = |i: usize| -> [f32; 4] {
        let e = encoded(i);
        let mut p = if linear { light(i) } else { e };
        p[3] = e[3];
        if alpha {
            for c in 0..3 {
                p[c] *= p[3];
            }
        }
        p
    };
    out.par_chunks_mut(w * BLOCK_ROWS).zip(ay.taps.par_chunks(BLOCK_ROWS)).for_each(|(rows, taps)| {
        let first = taps.iter().map(|t| t.0).min().unwrap_or(0);
        let last = taps.iter().map(|t| t.0 + t.1.len()).max().unwrap_or(0);
        let mut line = Vec::new();
        let (x_first, x_last) = (
            ax.taps.iter().map(|t| t.0).min().unwrap_or(0),
            ax.taps.iter().map(|t| t.0 + t.1.len()).max().unwrap_or(0),
        );
        let mut wide = Vec::with_capacity((last - first) * w);
        for y in first..last {
            line.clear();
            line.extend((x_first..x_last).map(|x| fetch(y * stride + x)));
            wide.extend(ax.taps.iter().map(|(x, ws)| weigh(&line[x - x_first..], ws)));
        }
        for (row, (y, ws)) in rows.chunks_mut(w).zip(taps) {
            for (k, &weight) in ws.iter().enumerate() {
                let from = &wide[(y - first + k) * w..][..w];
                for (o, p) in row.iter_mut().zip(from) {
                    for c in 0..4 {
                        o[c] += p[c] * weight;
                    }
                }
            }
            for o in row {
                let a = if alpha { o[3].clamp(0.0, 1.0) } else { 1.0 };
                let un = if a > 1e-5 { 1.0 / a } else { 0.0 };
                *o = [0, 1, 2, 3].map(|c| match c {
                    3 => a,
                    _ if linear => encode_srgb(o[c] * un),
                    _ => (o[c] * un).clamp(0.0, 1.0),
                });
            }
        }
    });
    out
}

fn weigh(px: &[[f32; 4]], weights: &[f32]) -> [f32; 4] {
    let mut sum = [0.0; 4];
    for (p, &w) in px.iter().zip(weights) {
        for c in 0..4 {
            sum[c] += p[c] * w;
        }
    }
    sum
}

fn orient(buf: Buf, g: &Geometry) -> Buf {
    let o = g.orient;
    if o == Default::default() {
        return buf;
    }
    let (w, h) = if o.swap { (buf.h, buf.w) } else { (buf.w, buf.h) };
    let (wu, hu, stride) = (w as usize, h as usize, buf.w as usize);
    let mut px = vec![[0.0; 4]; buf.px.len()];
    px.par_chunks_mut(wu).enumerate().for_each(|(y, row)| {
        let y = if o.flip_y { hu - 1 - y } else { y };
        for (x, p) in row.iter_mut().enumerate() {
            let x = if o.flip_x { wu - 1 - x } else { x };
            *p = buf.px[if o.swap { x * stride + y } else { y * stride + x }];
        }
    });
    Buf { w, h, px }
}

// ---------------------------------------------------------------------------------------------
// Adjustments

pub fn apply_adjust(mut buf: Buf, a: &Adjust, radii: Radii) -> Buf {
    if a.is_identity() {
        return buf;
    }
    let colors_only = Adjust { sharpen: 0.0, blur: 0.0, ..a.clone() };
    if !colors_only.is_identity() {
        let colors = a.prepare();
        buf.px.par_iter_mut().for_each(|p| {
            let [r, g, b] = colors.apply([p[0], p[1], p[2]]);
            *p = [r, g, b, p[3]];
        });
    }
    if radii.blur > 0.0 {
        buf = gaussian(&buf, radii.blur);
    }
    if a.sharpen > 0.0 {
        let soft = gaussian(&buf, radii.sharpen);
        buf.px.par_iter_mut().zip(&soft.px).for_each(|(p, s)| {
            for c in 0..3 {
                p[c] = (p[c] + (p[c] - s[c]) * a.sharpen).clamp(0.0, 1.0);
            }
        });
    }
    buf
}

/// How many pixels away a Gaussian still matters.
fn reach(sigma: f64) -> usize {
    (sigma * 3.0).ceil() as usize
}

fn gaussian(buf: &Buf, sigma: f64) -> Buf {
    let r = reach(sigma);
    let mut k: Vec<f32> =
        (0..=2 * r).map(|i| (-(i as f64 - r as f64).powi(2) / (2.0 * sigma * sigma)).exp() as f32).collect();
    let sum: f32 = k.iter().sum();
    k.iter_mut().for_each(|v| *v /= sum);

    let (w, h) = (buf.w as usize, buf.h as usize);
    let mut across = vec![[0.0f32; 4]; w * h];
    across.par_chunks_mut(w).zip(buf.px.par_chunks(w)).for_each(|(out, row)| {
        // Edge pixels are repeated outwards.
        let mut line = Vec::with_capacity(w + 2 * r);
        for i in 0..w + 2 * r {
            let [cr, cg, cb, a] = row[i.saturating_sub(r).min(w - 1)];
            line.push([cr * a, cg * a, cb * a, a]);
        }
        for (x, o) in out.iter_mut().enumerate() {
            *o = weigh(&line[x..], &k);
        }
    });
    let mut px = vec![[0.0f32; 4]; w * h];
    px.par_chunks_mut(w).enumerate().for_each(|(y, out)| {
        for (i, &weight) in k.iter().enumerate() {
            let from = &across[(y + i).saturating_sub(r).min(h - 1) * w..][..w];
            for (o, p) in out.iter_mut().zip(from) {
                for c in 0..4 {
                    o[c] += p[c] * weight;
                }
            }
        }
        for o in out {
            let un = if o[3] > 1e-5 { 1.0 / o[3] } else { 0.0 };
            *o = [o[0] * un, o[1] * un, o[2] * un, o[3]].map(|v| v.clamp(0.0, 1.0));
        }
    });
    Buf { w: buf.w, h: buf.h, px }
}
