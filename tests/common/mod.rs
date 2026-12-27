#![allow(dead_code)]
use jiv::source::Source;

/// Detailed, asymmetric test picture: every rotation, flip and rescale of it looks different.
pub fn detailed(w: u32, h: u32) -> Source {
    let px = (0..h)
        .flat_map(|y| {
            (0..w).map(move |x| {
                [(x * 7 + y * 3) as u8, ((x / 3 + y / 5) % 2 * 200) as u8, (y * 255 / h) as u8, 255]
            })
        })
        .collect();
    Source::from_rgba8(w, h, px)
}

pub fn numbered(w: u32, h: u32) -> Source {
    Source::from_rgba8(w, h, (0..w * h).map(|i| [i as u8 * 10, 0, 0, 255]).collect())
}

/// Red channel divided by ten, row by row: reads back `numbered` pictures.
pub fn numbers(px: &[[u8; 4]]) -> Vec<u8> {
    px.iter().map(|p| p[0] / 10).collect()
}

pub fn max_diff(a: &[[u8; 4]], b: &[[u8; 4]]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).flat_map(|(a, b)| (0..4).map(move |i| a[i].abs_diff(b[i]))).max().unwrap()
}
