//! How often each brightness occurs.

use crate::{
    adjust::{Colors, Stage},
    geometry::Geometry,
    source::{Pixels, Source},
};
use rayon::prelude::*;

/// Pixels looked at along each side of the picture.
const SAMPLES: u32 = 512;

/// Source pixels spread evenly over the part that is not cropped away.
///
/// AIDEV-NOTE: Single pixels, not averages: a shrunken picture would hide clipped highlights and
/// noise. Blur and sharpening mix neighbours and are therefore not reflected in histograms.
pub fn sample(src: &Source, g: &Geometry) -> Vec<[f32; 3]> {
    let [x0, y0, x1, y1] = g.src;
    let spread = |a: f64, b: f64, size: u32| -> Vec<usize> {
        let n = f64::from(SAMPLES).min((b - a).ceil());
        let at = |i: f64| (a + (i + 0.5) / n * (b - a)) as usize;
        (0..n as u32).map(|i| at(i.into()).min(size as usize - 1)).collect()
    };
    let (xs, ys) = (spread(x0, x1, src.width), spread(y0, y1, src.height));
    let get = |i: usize| match &src.pixels {
        Pixels::U8(p) => p[i].map(|v| f32::from(v) / 255.0),
        Pixels::U16(p) => p[i].map(|v| f32::from(v) / 65535.0),
    };
    let rows = ys.iter().flat_map(|y| xs.iter().map(move |x| get(y * src.width as usize + x)));
    rows.filter(|p| p[3] > 0.0).map(|[r, g, b, _]| [r, g, b]).collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Histogram {
    pub lum: [u32; 256],
    pub rgb: [[u32; 256]; 3],
    /// Pixels with any channel at the very bottom or top.
    low: u32,
    high: u32,
}

impl Histogram {
    /// Of the samples as they enter `stage`.
    pub fn new(samples: &[[f32; 3]], colors: &Colors, stage: Stage) -> Self {
        let empty = || Self { lum: [0; 256], rgb: [[0; 256]; 3], low: 0, high: 0 };
        let count = |mut h: Self, px: &[f32; 3]| {
            let c = colors.before(stage, *px).map(|v| v.clamp(0.0, 1.0));
            let bins = c.map(|v| (v * 255.0 + 0.5) as usize);
            let lum = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
            h.lum[(lum * 255.0 + 0.5) as usize] += 1;
            for (channel, bin) in h.rgb.iter_mut().zip(bins) {
                channel[bin] += 1;
            }
            h.low += u32::from(bins.contains(&0));
            h.high += u32::from(bins.contains(&255));
            h
        };
        samples.par_iter().with_min_len(4096).fold(empty, count).reduce(empty, |mut a, b| {
            let add = |a: &mut [u32; 256], b: &[u32; 256]| a.iter_mut().zip(b).for_each(|(a, b)| *a += b);
            add(&mut a.lum, &b.lum);
            a.rgb.iter_mut().zip(&b.rgb).for_each(|(a, b)| add(a, b));
            a.low += b.low;
            a.high += b.high;
            a
        })
    }

    pub fn total(&self) -> u32 {
        self.lum.iter().sum()
    }

    /// The brightness that this part of the pixels stays below or at.
    pub fn below(&self, part: f32) -> f32 {
        let wanted = part * self.total() as f32;
        let mut sum = 0;
        let bin = self.lum.iter().position(|n| {
            sum += n;
            sum as f32 >= wanted
        });
        bin.unwrap_or(0) as f32 / 255.0
    }

    /// Percent of the pixels that lost detail in the shadows and in the highlights.
    pub fn clipped(&self) -> (f32, f32) {
        let percent = |n: u32| 100.0 * n as f32 / self.total().max(1) as f32;
        (percent(self.low), percent(self.high))
    }
}
