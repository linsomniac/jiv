#![allow(dead_code)]
use image::{ImageDecoder, ImageEncoder, ImageReader};
use jiv::source::Source;
use std::path::Path;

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

/// A picture taken in Colorado with the camera held upright.
pub fn sample_exif() -> Vec<u8> {
    use exif::{Field, In, Rational, Tag, Value, experimental::Writer};
    let field = |tag, value| Field { tag, ifd_num: In::PRIMARY, value };
    let ascii = |t, s: &str| field(t, Value::Ascii(vec![s.as_bytes().to_vec()]));
    let place = |t, d, m| {
        let whole = |num| Rational { num, denom: 1 };
        field(t, Value::Rational(vec![whole(d), whole(m), whole(0)]))
    };
    let fields = [
        ascii(Tag::Make, "Testo"),
        ascii(Tag::Model, "TestCam"),
        ascii(Tag::DateTime, "2024:08:12 14:33:02"),
        ascii(Tag::DateTimeOriginal, "2024:08:12 14:33:02"),
        ascii(Tag::DateTimeDigitized, "2025:01:01 00:00:00"),
        ascii(Tag::SubSecTimeOriginal, "77"),
        ascii(Tag::GPSLatitudeRef, "N"),
        place(Tag::GPSLatitude, 40, 30),
        ascii(Tag::GPSLongitudeRef, "W"),
        place(Tag::GPSLongitude, 105, 15),
        field(Tag::GPSAltitude, Value::Rational(vec![Rational { num: 1600, denom: 1 }])),
        field(Tag::Orientation, Value::Short(vec![6])),
        field(Tag::PixelXDimension, Value::Long(vec![9999])),
    ];
    let mut w = Writer::new();
    fields.iter().for_each(|f| w.push_field(f));
    let mut out = std::io::Cursor::new(Vec::new());
    w.write(&mut out, false).unwrap();
    out.into_inner()
}

/// 20×10 pixels in the file, 10×20 as shown. Of low quality, so that compressing it again shows.
pub fn jpeg_with_exif(p: &Path) {
    let mut e = image::codecs::jpeg::JpegEncoder::new_with_quality(std::fs::File::create(p).unwrap(), 30);
    e.set_exif_metadata(sample_exif()).unwrap();
    let px: Vec<u8> = (0..20 * 10 * 3u32).map(|i| (i * i / 7 % 251) as u8).collect();
    e.write_image(&px, 20, 10, image::ExtendedColorType::Rgb8).unwrap();
}

pub fn exif_of(p: &Path) -> Option<Vec<u8>> {
    ImageReader::open(p).unwrap().into_decoder().unwrap().exif_metadata().unwrap()
}
