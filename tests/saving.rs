mod common;
use common::*;
use image::{DynamicImage, ImageDecoder, ImageEncoder, ImageReader};
use jiv::{
    metadata,
    recipe::Recipe,
    save::{KeepMeta, SaveOptions, resolve_path, save},
    source::{Pixels, Source},
};
use std::{fs, path::Path};

fn px8(s: &Source) -> &Vec<[u8; 4]> {
    match &s.pixels {
        Pixels::U8(p) => p,
        _ => panic!("expected 8-bit"),
    }
}

#[test]
fn lossless_formats_round_trip_exactly() {
    let d = tempfile::tempdir().unwrap();
    let src = detailed(40, 30);
    for ext in ["png", "bmp", "tiff", "webp", "ppm", "tga", "qoi"] {
        let p = d.path().join(format!("x.{ext}"));
        save(&src, &Recipe::new((40, 30)), &SaveOptions::new(&p)).unwrap();
        assert_eq!(px8(&Source::load(&p).unwrap()), px8(&src), "{ext}");
    }
}

#[test]
fn saved_size_is_the_edited_size_unless_matching_the_screen() {
    let d = tempfile::tempdir().unwrap();
    let src = detailed(384, 216);
    let p = d.path().join("x.png");
    let mut o = SaveOptions::new(&p);
    save(&src, &Recipe::new((384, 216)), &o).unwrap();
    assert_eq!(image::image_dimensions(&p).unwrap(), (384, 216));
    o.size = Some((192, 108));
    save(&src, &Recipe::new((384, 216)), &o).unwrap();
    assert_eq!(image::image_dimensions(&p).unwrap(), (192, 108));
}

#[test]
fn adjustments_reach_transparent_saves() {
    // pxv dropped applied enhancements when saving an image with transparency.
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("x.png");
    let src = Source::from_rgba8(1, 1, vec![[50, 50, 50, 128]]);
    let mut r = Recipe::new((1, 1));
    r.adjust.brightness = 2.0;
    save(&src, &r, &SaveOptions::new(&p)).unwrap();
    assert_eq!(px8(&Source::load(&p).unwrap())[0], [100, 100, 100, 128]);
}

#[test]
fn formats_without_transparency_flatten_onto_white() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("x.bmp");
    save(&Source::from_rgba8(1, 1, vec![[0, 0, 0, 0]]), &Recipe::new((1, 1)), &SaveOptions::new(&p)).unwrap();
    assert_eq!(px8(&Source::load(&p).unwrap())[0], [255; 4]);
}

#[test]
fn gif_keeps_fully_transparent_pixels() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("x.gif");
    let src = Source::from_rgba8(2, 1, vec![[255, 0, 0, 255], [0, 0, 0, 0]]);
    save(&src, &Recipe::new((2, 1)), &SaveOptions::new(&p)).unwrap();
    let back = Source::load(&p).unwrap();
    assert_eq!((px8(&back)[0][3], px8(&back)[1][3]), (255, 0));
}

#[test]
fn sixteen_bit_and_gray_files_stay_that_way() {
    let d = tempfile::tempdir().unwrap();
    let (a, b) = (d.path().join("a.png"), d.path().join("b.png"));
    let img = image::ImageBuffer::from_fn(8, 8, |x, y| image::Luma([(x * 1000 + y * 7) as u16]));
    DynamicImage::ImageLuma16(img.clone()).save(&a).unwrap();
    let src = Source::load(&a).unwrap();
    save(&src, &Recipe::new((8, 8)), &SaveOptions::new(&b)).unwrap();
    assert_eq!(image::open(&b).unwrap(), DynamicImage::ImageLuma16(img));
}

#[test]
fn unknown_extensions_become_png() {
    assert_eq!(resolve_path(Path::new("/x/a.JPG")), Path::new("/x/a.JPG"));
    assert_eq!(resolve_path(Path::new("/x/a")), Path::new("/x/a.png"));
    assert_eq!(resolve_path(Path::new("/x/photo.v2")), Path::new("/x/photo.v2.png"));
}

#[test]
fn pbm_is_read_only_because_it_holds_no_gray_or_color() {
    assert_eq!(resolve_path(Path::new("/x/scan.pbm")), Path::new("/x/scan.pbm.png"));
    assert_eq!(resolve_path(Path::new("/x/scan.PBM")), Path::new("/x/scan.PBM.png"));
    assert_eq!(resolve_path(Path::new("/x/scan.ppm")), Path::new("/x/scan.ppm"));
}

#[test]
fn a_failed_save_leaves_the_existing_file_alone() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("x.ico");
    fs::write(&p, "precious").unwrap();
    // ICO cannot hold anything over 256 pixels.
    assert!(save(&detailed(300, 300), &Recipe::new((300, 300)), &SaveOptions::new(&p)).is_err());
    assert_eq!(fs::read(&p).unwrap(), b"precious");
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1, "no temporary file left behind");
}

#[cfg(unix)]
#[test]
fn overwriting_keeps_permissions_and_symlinks() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().unwrap();
    let (real, link) = (d.path().join("real.png"), d.path().join("link.png"));
    fs::write(&real, "").unwrap();
    fs::set_permissions(&real, fs::Permissions::from_mode(0o640)).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    save(&detailed(4, 4), &Recipe::new((4, 4)), &SaveOptions::new(&link)).unwrap();
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::metadata(&real).unwrap().permissions().mode() & 0o777, 0o640);
    assert!(fs::metadata(&real).unwrap().len() > 0);
}

fn sample_exif() -> Vec<u8> {
    use exif::{Field, In, Rational, Tag, Value, experimental::Writer};
    let ascii =
        |t, s: &str| Field { tag: t, ifd_num: In::PRIMARY, value: Value::Ascii(vec![s.as_bytes().to_vec()]) };
    let fields = [
        ascii(Tag::Model, "TestCam"),
        ascii(Tag::GPSLatitudeRef, "N"),
        Field {
            tag: Tag::GPSLatitude,
            ifd_num: In::PRIMARY,
            value: Value::Rational(vec![
                Rational { num: 40, denom: 1 },
                Rational { num: 30, denom: 1 },
                Rational { num: 0, denom: 1 },
            ]),
        },
        Field { tag: Tag::Orientation, ifd_num: In::PRIMARY, value: Value::Short(vec![6]) },
        Field { tag: Tag::PixelXDimension, ifd_num: In::PRIMARY, value: Value::Long(vec![9999]) },
    ];
    let mut w = Writer::new();
    fields.iter().for_each(|f| w.push_field(f));
    let mut out = std::io::Cursor::new(Vec::new());
    w.write(&mut out, false).unwrap();
    out.into_inner()
}

fn jpeg_with_exif(p: &Path) {
    let mut e = image::codecs::jpeg::JpegEncoder::new(fs::File::create(p).unwrap());
    e.set_exif_metadata(sample_exif()).unwrap();
    e.write_image(&vec![90; 20 * 10 * 3], 20, 10, image::ExtendedColorType::Rgb8).unwrap();
}

fn exif_of(p: &Path) -> Option<Vec<u8>> {
    ImageReader::open(p).unwrap().into_decoder().unwrap().exif_metadata().unwrap()
}

#[test]
fn metadata_is_stripped_unless_asked_for() {
    let d = tempfile::tempdir().unwrap();
    let (a, b) = (d.path().join("a.jpg"), d.path().join("b.jpg"));
    jpeg_with_exif(&a);
    let src = Source::load(&a).unwrap();
    assert_eq!((src.width, src.height), (10, 20), "EXIF rotation applied on load");
    assert_eq!(Source::peek_size(&a), Some((10, 20)));
    let r = Recipe::new((10, 20));
    let mut o = SaveOptions::new(&b);
    save(&src, &r, &o).unwrap();
    assert!(exif_of(&b).is_none());

    o.meta = KeepMeta::All;
    save(&src, &r, &o).unwrap();
    let kept = exif_of(&b).unwrap();
    assert!(metadata::has_location(&kept));
    assert!(metadata::describe(&kept).iter().any(|(k, v)| k == "Camera" && v.contains("TestCam")));
    assert_eq!(Source::load(&b).unwrap().width, 10, "must not be rotated a second time");

    o.meta = KeepMeta::WithoutLocation;
    save(&src, &r, &o).unwrap();
    let kept = exif_of(&b).unwrap();
    assert!(!metadata::has_location(&kept));
    assert!(metadata::describe(&kept).iter().any(|(k, _)| k == "Camera"));
}

#[test]
fn color_profiles_survive_but_only_when_they_fit_the_pixels() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("x.png");
    let mut icc = vec![0u8; 128];
    icc[16..20].copy_from_slice(b"RGB ");
    let mut src = detailed(4, 4);
    src.icc = Some(icc.clone());
    save(&src, &Recipe::new((4, 4)), &SaveOptions::new(&p)).unwrap();
    assert_eq!(Source::load(&p).unwrap().icc, Some(icc.clone()));
    icc[16..20].copy_from_slice(b"CMYK");
    src.icc = Some(icc);
    save(&src, &Recipe::new((4, 4)), &SaveOptions::new(&p)).unwrap();
    assert_eq!(Source::load(&p).unwrap().icc, None);
}

#[test]
fn unreadable_files_report_an_error() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("x.png");
    fs::write(&p, "not an image").unwrap();
    assert!(Source::load(&p).is_err());
}
