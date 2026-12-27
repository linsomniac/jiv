//! Reading EXIF for display, and cleaning it up for saving.

use exif::{Context, Exif, Field, In, Reader, Tag, Value, experimental::Writer};

fn parse(raw: &[u8]) -> Option<Exif> {
    Reader::new()
        .continue_on_error(true)
        .read_raw(raw.to_vec())
        .or_else(|e| e.distill_partial_result(|_| ()))
        .ok()
}

fn is_location(f: &Field) -> bool {
    f.tag.context() == Context::Gps
}

pub fn has_location(raw: &[u8]) -> bool {
    parse(raw).is_some_and(|e| e.fields().any(is_location))
}

/// The facts worth showing, as label and value.
pub fn describe(raw: &[u8]) -> Vec<(String, String)> {
    let Some(exif) = parse(raw) else { return Vec::new() };
    let get = |tags: &[Tag]| {
        let parts: Vec<String> = tags
            .iter()
            .filter_map(|&t| exif.get_field(t, In::PRIMARY))
            .map(|f| f.display_value().with_unit(&exif).to_string().replace('"', "").trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        parts.join(" ")
    };
    [
        ("Camera", get(&[Tag::Make, Tag::Model])),
        ("Lens", get(&[Tag::LensModel])),
        ("Taken", get(&[Tag::DateTimeOriginal])),
        ("Exposure", get(&[Tag::ExposureTime])),
        ("Aperture", get(&[Tag::FNumber])),
        ("ISO", get(&[Tag::PhotographicSensitivity])),
        ("Focal length", get(&[Tag::FocalLength])),
        ("Location", get(&[Tag::GPSLatitude, Tag::GPSLongitude])),
        ("Description", get(&[Tag::ImageDescription])),
        ("Artist", get(&[Tag::Artist])),
        ("Copyright", get(&[Tag::Copyright])),
        ("Software", get(&[Tag::Software])),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty())
    .map(|(k, v)| (k.to_owned(), v))
    .collect()
}

/// EXIF that is still true of an edited picture. None if nothing is left or it cannot be written.
/// AIDEV-NOTE: Orientation is already applied to the pixels, so keeping the tag would make other
/// programs rotate the file a second time. The sizes and the thumbnail (the second directory)
/// describe the unedited picture; a stale thumbnail can even reveal what was cropped away.
pub fn for_saving(raw: &[u8], keep_location: bool) -> Option<Vec<u8>> {
    const STALE: [Tag; 5] =
        [Tag::Orientation, Tag::PixelXDimension, Tag::PixelYDimension, Tag::ImageWidth, Tag::ImageLength];
    let exif = parse(raw)?;
    let fields: Vec<&Field> = exif
        .fields()
        .filter(|f| f.ifd_num == In::PRIMARY && !STALE.contains(&f.tag))
        .filter(|f| keep_location || !is_location(f))
        .filter(|f| !matches!(f.value, Value::Unknown(..)))
        .collect();
    if fields.is_empty() {
        return None;
    }
    let mut writer = Writer::new();
    fields.iter().for_each(|f| writer.push_field(f));
    let mut out = std::io::Cursor::new(Vec::new());
    writer.write(&mut out, exif.little_endian()).ok()?;
    Some(out.into_inner())
}
