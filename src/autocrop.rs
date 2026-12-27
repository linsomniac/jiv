//! Find the border-free part of a picture, the way xv does.

use crate::geometry::PxRect;

/// Largest difference from the background that still counts as background.
const TOLERANCE: u8 = 39;
/// Percentage of stray pixels a row or column may have and still be border.
const MISS_PERCENT: u32 = 6;

/// None if there is nothing to trim, or nothing but background.
pub fn find(px: &[[u8; 4]], w: u32, h: u32, alpha: bool) -> Option<PxRect> {
    let at = |x: u32, y: u32| px[y as usize * w as usize + x as usize];
    let corners = [at(0, 0), at(w - 1, 0), at(0, h - 1), at(w - 1, h - 1)];
    let bg: [u8; 3] =
        std::array::from_fn(|c| (corners.iter().map(|p| u32::from(p[c])).sum::<u32>() / 4) as u8);
    let is_content = |p: [u8; 4]| {
        if alpha { p[3] > 0 } else { (0..3).any(|c| p[c].abs_diff(bg[c]) > TOLERANCE) }
    };
    let row_busy =
        |y: &u32| (0..w).filter(|&x| is_content(at(x, *y))).count() as u32 > w * MISS_PERCENT / 100;
    let col_busy =
        |x: &u32| (0..h).filter(|&y| is_content(at(*x, y))).count() as u32 > h * MISS_PERCENT / 100;
    let top = (0..h).find(row_busy)?;
    let bottom = (top..h).rev().find(row_busy)?;
    let left = (0..w).find(col_busy)?;
    let right = (left..w).rev().find(col_busy)?;
    let r = PxRect::new(left, top, right - left + 1, bottom - top + 1);
    (r != PxRect::new(0, 0, w, h)).then_some(r)
}
