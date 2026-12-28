mod common;
use common::*;
use jiv::{
    metadata::{Changes, Field, Info, KeepMeta, for_saving, tidy},
    recipe::Recipe,
    save::{SaveOptions, save},
    source::{Pixels, Source},
};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tempfile::TempDir;

/// What a file would say after these changes.
fn written(raw: Option<&[u8]>, changes: &[(Field, &str)], keep: KeepMeta) -> Option<Vec<u8>> {
    let mut c = Changes::default();
    let info = Info::new(raw);
    for (field, text) in changes {
        c.set(*field, tidy(*field, text).unwrap(), &info);
    }
    for_saving(raw, &c, keep, false)
}

fn has(raw: &[u8], tag: exif::Tag) -> bool {
    exif::Reader::new().read_raw(raw.to_vec()).unwrap().get_field(tag, exif::In::PRIMARY).is_some()
}

#[test]
fn every_field_can_be_written_into_a_picture_that_had_none() {
    let all = [
        (Field::Caption, "Älgen på vägen – 鹿"),
        (Field::Artist, "Åsa"),
        (Field::Copyright, "© 2026 Åsa"),
        (Field::Taken, "1987-06-05 04:03:02"),
        (Field::Maker, "Nikon"),
        (Field::Model, "FM2"),
        (Field::Lens, "50 mm f/1.8"),
        (Field::Location, "-33.856784, 151.215297"),
    ];
    assert_eq!(all.map(|(f, _)| f), Field::ALL);
    let raw = written(None, &all, KeepMeta::All).unwrap();
    let info = Info::new(Some(&raw));
    for (field, text) in all {
        assert_eq!(info.value(field), text);
    }
}

#[test]
fn what_was_not_changed_stays() {
    let raw = sample_exif();
    let new = written(Some(&raw), &[(Field::Caption, "Home")], KeepMeta::All).unwrap();
    let info = Info::new(Some(&new));
    assert_eq!(info.value(Field::Caption), "Home");
    assert_eq!(info.value(Field::Model), "TestCam");
    assert_eq!(info.value(Field::Taken), "2024-08-12 14:33:02");
    assert_eq!(info.value(Field::Location), "40.5, -105.25");
    assert!(has(&new, exif::Tag::GPSAltitude));
    assert!(has(&new, exif::Tag::SubSecTimeOriginal));
}

#[test]
fn a_changed_date_leaves_no_contradiction_and_a_removed_one_no_trace() {
    use exif::Tag;
    let raw = sample_exif();
    let new = written(Some(&raw), &[(Field::Taken, "2024-08-12 15:33")], KeepMeta::All).unwrap();
    assert_eq!(Info::new(Some(&new)).value(Field::Taken), "2024-08-12 15:33:00");
    assert!(!has(&new, Tag::DateTime), "repeated the date that was wrong");
    assert!(!has(&new, Tag::SubSecTimeOriginal));
    assert!(has(&new, Tag::DateTimeDigitized), "a different fact, such as when it was scanned");

    let new = written(Some(&raw), &[(Field::Taken, "")], KeepMeta::All).unwrap();
    for tag in [Tag::DateTime, Tag::DateTimeOriginal, Tag::DateTimeDigitized, Tag::SubSecTimeOriginal] {
        assert!(!has(&new, tag), "{tag}");
    }
}

#[test]
fn a_changed_location_takes_the_old_altitude_with_it() {
    let raw = sample_exif();
    let new = written(Some(&raw), &[(Field::Location, "1.5 S 2.25 E")], KeepMeta::All).unwrap();
    assert_eq!(Info::new(Some(&new)).value(Field::Location), "-1.5, 2.25");
    assert!(!has(&new, exif::Tag::GPSAltitude));
    let none = written(Some(&raw), &[(Field::Location, "")], KeepMeta::All).unwrap();
    assert!(!has(&none, exif::Tag::GPSLatitude) && !has(&none, exif::Tag::GPSAltitude));
    let without = written(Some(&raw), &[(Field::Location, "1, 2")], KeepMeta::WithoutLocation).unwrap();
    assert!(!has(&without, exif::Tag::GPSLatitude));
}

#[test]
fn removing_everything_leaves_no_metadata() {
    assert_eq!(written(None, &[], KeepMeta::All), None);
    assert_eq!(written(None, &[(Field::Caption, "x")], KeepMeta::Strip), None);
    assert_eq!(written(Some(&sample_exif()), &[], KeepMeta::Strip), None);
    assert_eq!(written(Some(b"junk"), &[], KeepMeta::All), None);
    assert!(written(Some(b"junk"), &[(Field::Caption, "x")], KeepMeta::All).is_some());
}

/// A picture whose file says who took it, with which very camera, where and when.
fn telling_exif() -> Vec<u8> {
    use exif::{Field, In, Rational, Tag, Value, experimental::Writer};
    let info = exif::Reader::new().read_raw(sample_exif()).unwrap();
    let field = |tag, value| Field { tag, ifd_num: In::PRIMARY, value };
    let secret = |tag| field(tag, Value::Ascii(vec![b"SECRET".to_vec()]));
    let mut fields: Vec<Field> = info.fields().cloned().collect();
    fields.extend(
        [
            Tag::ImageDescription,
            Tag::Artist,
            Tag::Copyright,
            Tag::Software,
            Tag::CameraOwnerName,
            Tag::BodySerialNumber,
            Tag::LensSerialNumber,
            Tag::ImageUniqueID,
            Tag::RelatedSoundFile,
            Tag::OffsetTimeOriginal,
            Tag::GPSDateStamp,
            Tag::GPSAreaInformation,
            // HostComputer, which often is a name, and one nobody has heard of.
            Tag(exif::Context::Tiff, 0x13c),
            Tag(exif::Context::Exif, 0xfde8),
        ]
        .map(secret),
    );
    fields.push(field(Tag::MakerNote, Value::Undefined(b"SECRET".to_vec(), 0)));
    fields.push(field(Tag::UserComment, Value::Undefined(b"ASCII\0\0\0SECRET".to_vec(), 0)));
    fields.push(field(Tag::LensModel, Value::Ascii(vec![b"50 mm".to_vec()])));
    fields.push(field(Tag::FNumber, Value::Rational(vec![Rational { num: 28, denom: 10 }])));
    let mut w = Writer::new();
    fields.iter().for_each(|f| w.push_field(f));
    let mut out = std::io::Cursor::new(Vec::new());
    w.write(&mut out, false).unwrap();
    out.into_inner()
}

fn contains(raw: &[u8], text: &str) -> bool {
    raw.windows(text.len()).any(|w| w == text.as_bytes())
}

#[test]
fn anonymizing_leaves_only_how_the_picture_was_taken() {
    let raw = telling_exif();
    assert!(contains(&raw, "SECRET"));
    let mut c = Changes::default();
    c.anonymize(&Info::new(Some(&raw)));
    // Safe whichever way it is saved.
    for (keep, untouched) in
        [(KeepMeta::All, false), (KeepMeta::All, true), (KeepMeta::WithoutLocation, false)]
    {
        let new = for_saving(Some(&raw), &c, keep, untouched).unwrap();
        assert!(!contains(&new, "SECRET"));
        assert!(!contains(&new, "2024") && !contains(&new, "2025"), "no date");
        let exif = exif::Reader::new().read_raw(new.clone()).unwrap();
        assert!(exif.fields().all(|f| f.tag.context() != exif::Context::Gps));
        let info = Info::new(Some(&new));
        let left = Field::ALL.map(|f| info.value(f)).into_iter().filter(|v| !v.is_empty());
        assert_eq!(left.collect::<Vec<_>>(), ["Testo", "TestCam", "50 mm"]);
        assert_eq!(info.exposure(), [("Aperture", "f/2.8".to_owned())]);
        assert_eq!(has(&new, exif::Tag::Orientation), untouched);
    }
}

#[test]
fn anonymizing_also_drops_what_was_typed_before_but_not_after() {
    let raw = telling_exif();
    let info = Info::new(Some(&raw));
    let mut c = Changes::default();
    c.set(Field::Caption, "My house".into(), &info);
    c.set(Field::Model, "FM2".into(), &info);
    c.anonymize(&info);
    assert_eq!((c.get(Field::Caption), c.get(Field::Model)), (Some(""), Some("FM2")));
    // Even if it is what the file said all along.
    c.set(Field::Artist, "SECRET".into(), &info);
    let new = for_saving(Some(&raw), &c, KeepMeta::All, false).unwrap();
    assert_eq!(Info::new(Some(&new)).value(Field::Artist), "SECRET");
    assert_eq!(Info::new(Some(&new)).value(Field::Caption), "");
}

#[test]
fn a_picture_without_metadata_can_be_anonymized() {
    // The file may hold things jiv does not show, such as XMP, which saving gets rid of.
    let mut c = Changes::default();
    c.anonymize(&Info::new(None));
    assert!(!c.is_empty());
    assert_eq!(for_saving(None, &c, KeepMeta::All, false), None);
}

#[test]
fn typing_the_old_value_again_is_no_change() {
    let raw = sample_exif();
    let info = Info::new(Some(&raw));
    let mut c = Changes::default();
    c.set(Field::Model, "Other".into(), &info);
    assert_eq!(c.get(Field::Model), Some("Other"));
    c.set(Field::Model, "TestCam".into(), &info);
    assert_eq!(c, Changes::default());
}

#[test]
fn dates_and_places_can_be_typed_in_several_ways() {
    for (typed, tidied) in [
        ("2024-08-12 14:33:02", "2024-08-12 14:33:02"),
        ("2024:08:12 14:33:02", "2024-08-12 14:33:02"),
        ("2024-08-12T14:33", "2024-08-12 14:33:00"),
        (" 2024/8/2 ", "2024-08-02 00:00:00"),
        ("2024-02-29", "2024-02-29 00:00:00"),
        ("", ""),
    ] {
        assert_eq!(tidy(Field::Taken, typed).as_deref(), Ok(tidied), "{typed}");
    }
    for bad in
        ["2023-02-29", "2024-13-01", "24-08-12", "2024-08", "yesterday", "2024-08-12 25:00", "2024-08-12 14"]
    {
        assert!(tidy(Field::Taken, bad).is_err(), "{bad}");
    }
    for (typed, tidied) in [
        ("40.5, -105.25", "40.5, -105.25"),
        ("40.5 -105.25", "40.5, -105.25"),
        ("40.5° N, 105.25° W", "40.5, -105.25"),
        ("40°30'0\"N 105°15'0\"W", "40.5, -105.25"),
        ("40°30′ N 105°15′ W", "40.5, -105.25"),
        ("0, 0", "0, 0"),
        ("", ""),
    ] {
        assert_eq!(tidy(Field::Location, typed).as_deref(), Ok(tidied), "{typed}");
    }
    for bad in ["91, 0", "0, 181", "40.5", "40,5, 105,2", "Denver", "40 N 105 N", "105 W 40 N", "-40 S 3 E"] {
        assert!(tidy(Field::Location, bad).is_err(), "{bad}");
    }
}

#[test]
fn text_is_kept_on_one_line() {
    assert_eq!(tidy(Field::Caption, "  a\nb\0c ").as_deref(), Ok("a b c"));
}

fn pixels(p: &Path) -> Vec<[u8; 4]> {
    match Source::load(p).unwrap().pixels {
        Pixels::U8(px) => px,
        Pixels::U16(_) => panic!("expected 8-bit"),
    }
}

/// A JPEG, its source, and options for saving a copy of it.
fn jpeg(d: &TempDir) -> (PathBuf, Source, SaveOptions) {
    let a = d.path().join("a.jpg");
    jpeg_with_exif(&a);
    let src = Source::load(&a).unwrap();
    let opts = SaveOptions { original: Some(a.clone()), ..SaveOptions::new(d.path().join("b.jpg")) };
    (a, src, opts)
}

fn captioned(size: (u32, u32)) -> Recipe {
    let mut r = Recipe::new(size);
    r.meta.set(Field::Caption, "Home".into(), &Info::new(None));
    r
}

#[test]
fn changing_only_the_metadata_does_not_compress_a_jpeg_again() {
    let d = tempfile::tempdir().unwrap();
    let (a, src, mut opts) = jpeg(&d);
    for keep in [KeepMeta::All, KeepMeta::WithoutLocation, KeepMeta::Strip] {
        opts.meta = keep;
        save(&src, &captioned(src.size()), &opts).unwrap();
        assert_eq!(Source::load(&opts.path).unwrap().size(), (10, 20), "still upright");
        assert!(pixels(&opts.path) == pixels(&a), "{keep:?}");
        let raw = exif_of(&opts.path);
        let info = Info::new(raw.as_deref());
        assert_eq!(info.value(Field::Caption), if keep == KeepMeta::Strip { "" } else { "Home" });
        assert_eq!(info.value(Field::Location).is_empty(), keep != KeepMeta::All);
        assert_eq!(info.value(Field::Model).is_empty(), keep == KeepMeta::Strip);
    }
}

#[test]
fn an_edited_jpeg_or_a_chosen_quality_is_compressed_as_usual() {
    let d = tempfile::tempdir().unwrap();
    let (a, src, mut opts) = jpeg(&d);
    opts.quality = Some(5);
    save(&src, &Recipe::new(src.size()), &opts).unwrap();
    assert!(pixels(&opts.path) != pixels(&a));
    opts.quality = None;
    let mut r = Recipe::new(src.size());
    r.geometry.flip_h();
    save(&src, &r, &opts).unwrap();
    assert!(pixels(&opts.path) != pixels(&a));
}

#[test]
fn a_file_that_changed_since_it_was_opened_is_not_copied() {
    let d = tempfile::tempdir().unwrap();
    let (a, src, opts) = jpeg(&d);
    image::RgbImage::new(10, 20).save(&a).unwrap();
    save(&src, &captioned(src.size()), &opts).unwrap();
    assert!(pixels(&opts.path) != pixels(&a), "must hold the picture that was on screen");
    fs::remove_file(&a).unwrap();
    save(&src, &captioned(src.size()), &opts).unwrap();
}

#[test]
fn copying_a_jpeg_leaves_out_everything_that_is_not_the_picture() {
    let d = tempfile::tempdir().unwrap();
    let (a, src, opts) = jpeg(&d);
    let plain = fs::read(&a).unwrap();
    // A comment, XMP and a Photoshop block up front; a second picture or a video after the end.
    let mut full = plain[..2].to_vec();
    for (marker, text) in
        [(0xFE, "SECRET comment"), (0xE1, "http://ns.adobe.com/xap/1.0/\0SECRET"), (0xED, "SECRET")]
    {
        full.extend([0xFF, marker, 0, text.len() as u8 + 2]);
        full.extend(text.bytes());
    }
    full.extend(&plain[2..]);
    full.extend(b"SECRET video");
    fs::write(&a, full).unwrap();
    save(&src, &Recipe::new(src.size()), &opts).unwrap();
    let copy = fs::read(&opts.path).unwrap();
    assert!(!copy.windows(6).any(|w| w == b"SECRET"));
    assert!(copy.ends_with(&[0xFF, 0xD9]));
    assert!(pixels(&opts.path) == pixels(&a));
}

#[test]
fn a_damaged_jpeg_is_still_saved() {
    let d = tempfile::tempdir().unwrap();
    let (a, _, opts) = jpeg(&d);
    let whole = fs::read(&a).unwrap();
    for cut in (2..whole.len()).step_by(7) {
        fs::write(&a, &whole[..cut]).unwrap();
        // Whatever could be opened can be saved.
        if let Ok(src) = Source::load(&a) {
            save(&src, &captioned(src.size()), &opts).unwrap();
            assert!(Source::load(&opts.path).is_ok(), "{cut}");
        }
    }
}
