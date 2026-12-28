//! Writing the result to a file.

pub use crate::metadata::KeepMeta;
use crate::{
    jpeg as jpeg_file, metadata,
    recipe::Recipe,
    render::{Buf, render},
    source::Source,
};
use image::{
    DynamicImage, ImageEncoder, ImageError, ImageFormat,
    codecs::{bmp, gif, ico, jpeg, png, pnm, qoi, tga, tiff, webp},
};
use std::{
    fs,
    io::{BufWriter, Seek, Write},
    path::{Path, PathBuf},
};

pub const QUALITY: u8 = 95;

#[derive(Clone, Debug)]
pub struct SaveOptions {
    pub path: PathBuf,
    /// JPEG quality. None for the best there is: an unchanged JPEG is not compressed again.
    pub quality: Option<u8>,
    /// Where the source came from.
    pub original: Option<PathBuf>,
    /// Render at this size instead of the recipe's own ("Match screen resolution").
    pub size: Option<(u32, u32)>,
    pub meta: KeepMeta,
}

impl SaveOptions {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into(), quality: None, original: None, size: None, meta: KeepMeta::Strip }
    }
}

/// The format a path's extension asks for, if it is one we can write.
pub fn format_of(path: &Path) -> Option<ImageFormat> {
    let ext = path.extension()?;
    // The library would put a color file under these names.
    if ["pbm", "pam"].iter().any(|e| ext.eq_ignore_ascii_case(e)) {
        return None;
    }
    let f = ImageFormat::from_extension(ext)?;
    use ImageFormat::*;
    matches!(f, Png | Jpeg | Bmp | Tiff | WebP | Gif | Pnm | Ico | Qoi | Tga).then_some(f)
}

/// Add `.png` to names without an extension we know, so the name never lies about the contents.
pub fn resolve_path(path: &Path) -> PathBuf {
    if format_of(path).is_some() {
        return path.to_owned();
    }
    let mut name = path.as_os_str().to_owned();
    name.push(".png");
    name.into()
}

/// Render and write. Returns remarks worth telling the user.
pub fn save(src: &Source, recipe: &Recipe, opts: &SaveOptions) -> Result<Vec<String>, String> {
    let mut recipe = recipe.clone();
    if let Some((w, h)) = opts.size {
        recipe.geometry.resize(w, h);
    }
    let path = resolve_path(&opts.path);
    let format = format_of(&path).ok_or("unknown format")?;
    if format == ImageFormat::Jpeg
        && let Some(file) = copy_jpeg(src, &recipe, opts)
    {
        write_atomically(&path, |w| Ok(w.write_all(&file)?))?;
        return Ok(Vec::new());
    }
    let img = to_image(render(src, &recipe), src, format, &path);
    let exif = metadata::for_saving(src.exif.as_deref(), &recipe.meta, opts.meta, false);
    let space: &[u8] = if img.color().has_color() { b"RGB " } else { b"GRAY" };
    // A profile for another kind of pixels (say, a CMYK JPEG's) would garble the colors.
    let icc = src.icc.clone().filter(|p| p.get(16..20) == Some(space));
    let mut extras = Extras { icc, exif, notes: Vec::new() };
    write_atomically(&path, |w| encode(w, &img, format, opts.quality.unwrap_or(QUALITY), &mut extras))?;
    Ok(extras.notes)
}

/// The original file with other metadata, if its picture can stay exactly as it is.
fn copy_jpeg(src: &Source, recipe: &Recipe, opts: &SaveOptions) -> Option<Vec<u8>> {
    if opts.quality.is_some() || !recipe.leaves_pixels_alone(src.size()) {
        return None;
    }
    let file = fs::read(opts.original.as_ref()?).ok()?;
    let exif = metadata::for_saving(src.exif.as_deref(), &recipe.meta, opts.meta, true);
    let copy = jpeg_file::with_exif(&file, exif.as_deref())?;
    // Proves that the file did not change since it was opened, and that the copy is sound.
    let back = Source::from_bytes(&copy).ok()?;
    (back.size() == src.size() && back.pixels == src.pixels).then_some(copy)
}

/// Whether files of this format can carry metadata.
pub fn holds_metadata(format: ImageFormat) -> bool {
    matches!(format, ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP)
}

/// Reduce to the pixel layout the format and the picture call for.
fn to_image(mut buf: Buf, src: &Source, format: ImageFormat, path: &Path) -> DynamicImage {
    use ImageFormat::*;
    let (w, h) = (buf.w, buf.h);
    let alpha = src.has_alpha && !matches!(format, Jpeg | Bmp | Pnm);
    if src.has_alpha && !alpha {
        buf.flatten([255; 3]);
    }
    let deep = src.bits() == 16 && matches!(format, Png | Tiff);
    let img = if deep {
        let raw = buf.to_rgba16().into_flattened();
        DynamicImage::ImageRgba16(image::ImageBuffer::from_raw(w, h, raw).expect("size matches"))
    } else {
        let raw = buf.to_rgba8().into_flattened();
        DynamicImage::ImageRgba8(image::ImageBuffer::from_raw(w, h, raw).expect("size matches"))
    };
    let pgm = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pgm"));
    let still_gray = src.is_gray && buf.px.iter().all(|p| p[0] == p[1] && p[1] == p[2]);
    let gray = pgm || (still_gray && matches!(format, Png | Jpeg | Tiff | WebP));
    match (gray, alpha, deep) {
        // These encoders want RGBA whatever the picture holds.
        _ if matches!(format, Gif | Ico) => img,
        (true, true, true) => DynamicImage::ImageLumaA16(img.into_luma_alpha16()),
        (true, true, false) => DynamicImage::ImageLumaA8(img.into_luma_alpha8()),
        (true, false, true) => DynamicImage::ImageLuma16(img.into_luma16()),
        (true, false, false) => DynamicImage::ImageLuma8(img.into_luma8()),
        (false, false, true) => DynamicImage::ImageRgb16(img.into_rgb16()),
        (false, false, false) => DynamicImage::ImageRgb8(img.into_rgb8()),
        (false, true, _) => img,
    }
}

/// What goes into the file besides pixels.
struct Extras {
    icc: Option<Vec<u8>>,
    exif: Option<Vec<u8>>,
    notes: Vec<String>,
}

fn encode<W: Write + Seek>(
    mut w: W,
    img: &DynamicImage,
    format: ImageFormat,
    quality: u8,
    extras: &mut Extras,
) -> Result<(), ImageError> {
    match format {
        ImageFormat::Png => {
            let (level, filter) = (png::CompressionType::Default, png::FilterType::Adaptive);
            write_with(png::PngEncoder::new_with_quality(w, level, filter), img, extras)
        }
        ImageFormat::Jpeg => write_with(jpeg::JpegEncoder::new_with_quality(w, quality), img, extras),
        ImageFormat::Tiff => write_with(tiff::TiffEncoder::new(w), img, extras),
        ImageFormat::WebP => write_with(webp::WebPEncoder::new_lossless(w), img, extras),
        ImageFormat::Bmp => write_with(bmp::BmpEncoder::new(&mut w), img, extras),
        ImageFormat::Pnm => write_with(pnm::PnmEncoder::new(w), img, extras),
        ImageFormat::Ico => write_with(ico::IcoEncoder::new(w), img, extras),
        ImageFormat::Qoi => write_with(qoi::QoiEncoder::new(w), img, extras),
        ImageFormat::Tga => write_with(tga::TgaEncoder::new(w), img, extras),
        _ => gif::GifEncoder::new(w).encode(img.as_bytes(), img.width(), img.height(), img.color().into()),
    }
}

fn write_with(
    mut encoder: impl ImageEncoder,
    img: &DynamicImage,
    extras: &mut Extras,
) -> Result<(), ImageError> {
    if extras.icc.take().is_some_and(|v| encoder.set_icc_profile(v).is_err()) {
        extras.notes.push("this format cannot hold the color profile".into());
    }
    if extras.exif.take().is_some_and(|v| encoder.set_exif_metadata(v).is_err()) {
        extras.notes.push("this format cannot hold the metadata".into());
    }
    encoder.write_image(img.as_bytes(), img.width(), img.height(), img.color().into())
}

/// Write beside the target and move into place, so a failure never damages an existing file.
fn write_atomically(
    path: &Path,
    write: impl FnOnce(&mut BufWriter<&mut fs::File>) -> Result<(), ImageError>,
) -> Result<(), String> {
    // Replace what a symlink points at, not the link.
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let existing = fs::metadata(&path).ok().map(|m| m.permissions());
    if existing.as_ref().is_some_and(fs::Permissions::readonly) {
        return Err("the file is read-only".into());
    }
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut builder = tempfile::Builder::new();
    builder.prefix(".jiv-");
    #[cfg(unix)]
    {
        // Ask for what a plain create would; the default is private to the user.
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o666));
    }
    let mut tmp = builder.tempfile_in(dir).map_err(|e| e.to_string())?;
    let mut w = BufWriter::new(tmp.as_file_mut());
    write(&mut w).map_err(|e| e.to_string())?;
    w.flush().map_err(|e| e.to_string())?;
    drop(w);
    if let Some(p) = existing {
        tmp.as_file().set_permissions(p).map_err(|e| e.to_string())?;
    }
    tmp.persist(&path).map_err(|e| e.error.to_string())?;
    Ok(())
}
