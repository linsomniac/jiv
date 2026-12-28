//! Decoded, immutable originals.

use image::{DynamicImage, ImageDecoder, ImageReader, Limits};
use std::{
    io::{BufRead, Cursor, Seek},
    path::Path,
};

/// Straight (not premultiplied) RGBA, at the depth the file had.
#[derive(Clone, PartialEq)]
pub enum Pixels {
    U8(Vec<[u8; 4]>),
    U16(Vec<[u16; 4]>),
}

#[derive(Clone)]
pub struct Source {
    pub width: u32,
    pub height: u32,
    pub pixels: Pixels,
    /// Some pixel really is transparent, not merely that there is an alpha channel.
    pub has_alpha: bool,
    pub is_gray: bool,
    pub icc: Option<Vec<u8>>,
    pub exif: Option<Vec<u8>>,
}

impl Source {
    pub fn from_rgba8(width: u32, height: u32, px: Vec<[u8; 4]>) -> Self {
        assert_eq!(px.len(), width as usize * height as usize);
        let has_alpha = px.iter().any(|p| p[3] != 255);
        Self { width, height, pixels: Pixels::U8(px), has_alpha, is_gray: false, icc: None, exif: None }
    }

    /// Size as it will be shown, read from the header only.
    pub fn peek_size(path: &Path) -> Option<(u32, u32)> {
        let reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
        let mut decoder = reader.into_decoder().ok()?;
        let (w, h) = decoder.dimensions();
        let turned = decoder.orientation().is_ok_and(|o| {
            use image::metadata::Orientation::*;
            matches!(o, Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH)
        });
        Some(if turned { (h, w) } else { (w, h) })
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let reader = ImageReader::open(path).map_err(|e| e.to_string())?;
        Self::decode(reader).map_err(|e| e.to_string())
    }

    pub fn from_bytes(file: &[u8]) -> Result<Self, String> {
        Self::decode(ImageReader::new(Cursor::new(file))).map_err(|e| e.to_string())
    }

    fn decode<R: BufRead + Seek>(reader: ImageReader<R>) -> Result<Self, image::ImageError> {
        let mut reader = reader.with_guessed_format()?;
        // The default limit rejects large scans; this still stops a malicious header.
        let mut limits = Limits::default();
        limits.max_alloc = Some(4 << 30);
        reader.limits(limits);
        let mut decoder = reader.into_decoder()?;
        // Damaged metadata must not stop the picture from being shown.
        let icc = decoder.icc_profile().ok().flatten();
        let exif = decoder.exif_metadata().ok().flatten();
        let orientation = decoder.orientation().ok();
        let mut img = DynamicImage::from_decoder(decoder)?;
        if let Some(o) = orientation {
            img.apply_orientation(o);
        }

        let color = img.color();
        let (width, height) = (img.width(), img.height());
        let deep = color.bytes_per_pixel() / color.channel_count() > 1;
        let (pixels, has_alpha) = if deep {
            let px = img.into_rgba16().into_raw().as_chunks::<4>().0.to_vec();
            let a = px.iter().any(|p| p[3] != u16::MAX);
            (Pixels::U16(px), a)
        } else {
            let px = img.into_rgba8().into_raw().as_chunks::<4>().0.to_vec();
            let a = px.iter().any(|p| p[3] != u8::MAX);
            (Pixels::U8(px), a)
        };
        Ok(Self { width, height, pixels, has_alpha, is_gray: !color.has_color(), icc, exif })
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn bits(&self) -> u8 {
        if matches!(self.pixels, Pixels::U8(_)) { 8 } else { 16 }
    }
}
