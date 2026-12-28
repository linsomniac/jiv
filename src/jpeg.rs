//! Exchanging the metadata of a JPEG file without touching its compressed picture, because
//! compressing it again would cost quality.

/// The same picture with only this EXIF. None if the file is damaged or the EXIF does not fit.
///
/// AIDEV-NOTE: Copies what decoding needs and nothing else: comments, XMP, previews, and whatever
/// follows the end of the picture (more pictures, a video) may tell what the user wants removed.
pub fn with_exif(file: &[u8], exif: Option<&[u8]>) -> Option<Vec<u8>> {
    const APP0: u8 = 0xE0;
    let exif = match exif {
        Some(e) => Some(segment(0xE1, &[b"Exif\0\0", e].concat())?),
        None => None,
    };
    let mut exif = exif.as_deref();
    let mut out = file.strip_prefix(&[0xFF, 0xD8]).map(|_| vec![0xFF, 0xD8])?;
    let mut at = 2;
    loop {
        if *file.get(at)? != 0xFF {
            return None;
        }
        let marker = *file.get(at + 1)?;
        if marker == 0xFF {
            // Padding.
            at += 1;
            continue;
        }
        // The JFIF header has to come first.
        if marker != APP0 {
            out.extend(exif.take().unwrap_or_default());
        }
        if marker == 0xD9 {
            out.extend([0xFF, 0xD9]);
            return Some(out);
        }
        let size = usize::from(u16::from_be_bytes([*file.get(at + 2)?, *file.get(at + 3)?]));
        let mut end = at + 2 + size;
        let content = file.get(at + 4..end)?;
        let needed = match marker {
            APP0 => content.starts_with(b"JFIF\0"),
            0xE2 => content.starts_with(b"ICC_PROFILE\0"),
            0xEE => content.starts_with(b"Adobe"),
            0xE1..=0xEF | 0xFE => false,
            _ => true,
        };
        if marker == 0xDA {
            // The compressed data runs up to the next marker other than a restart.
            while !matches!(file.get(end..end + 2)?, [0xFF, m] if !matches!(m, 0 | 0xD0..=0xD7)) {
                end += 1;
            }
        }
        if needed {
            out.extend(&file[at..end]);
        }
        at = end;
    }
}

fn segment(marker: u8, content: &[u8]) -> Option<Vec<u8>> {
    let size = u16::try_from(content.len() + 2).ok()?.to_be_bytes();
    Some([&[0xFF, marker], &size[..], content].concat())
}
