//! EXIF: what a picture says about itself, changes to that, and what of it belongs in a saved file.
//!
//! AIDEV-NOTE: `Changes` is part of the recipe, so undo, "unsaved" marks and memory per picture
//! work as for any other edit. Values are kept in the form `tidy` gives them, the same form in
//! which `Info::value` reads them from a file; that is what makes comparing them meaningful.

use exif::{Context, Exif, Field as Entry, In, Rational, Reader, Tag, Value, experimental::Writer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeepMeta {
    Strip,
    WithoutLocation,
    All,
}

/// What can be changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Caption,
    Artist,
    Copyright,
    /// `2024-08-12 14:33:02`
    Taken,
    Maker,
    Model,
    Lens,
    /// Latitude and longitude in degrees: `40.5, -105.25`
    Location,
}

impl Field {
    pub const ALL: [Self; 8] = [
        Self::Caption,
        Self::Artist,
        Self::Copyright,
        Self::Taken,
        Self::Maker,
        Self::Model,
        Self::Lens,
        Self::Location,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Caption => "Caption",
            Self::Artist => "Artist",
            Self::Copyright => "Copyright",
            Self::Taken => "Taken",
            Self::Maker => "Camera maker",
            Self::Model => "Camera",
            Self::Lens => "Lens",
            Self::Location => "Location",
        }
    }

    /// None for the location, which takes several.
    fn tag(self) -> Option<Tag> {
        match self {
            Self::Caption => Some(Tag::ImageDescription),
            Self::Artist => Some(Tag::Artist),
            Self::Copyright => Some(Tag::Copyright),
            Self::Taken => Some(Tag::DateTimeOriginal),
            Self::Maker => Some(Tag::Make),
            Self::Model => Some(Tag::Model),
            Self::Lens => Some(Tag::LensModel),
            Self::Location => None,
        }
    }
}

/// The metadata of a file.
pub struct Info(Option<Exif>);

impl Info {
    pub fn new(raw: Option<&[u8]>) -> Self {
        Self(raw.and_then(|raw| {
            Reader::new()
                .continue_on_error(true)
                .read_raw(raw.to_vec())
                .or_else(|e| e.distill_partial_result(|_| ()))
                .ok()
        }))
    }

    fn get(&self, tag: Tag) -> Option<&Value> {
        Some(&self.0.as_ref()?.get_field(tag, In::PRIMARY)?.value)
    }

    fn text(&self, tag: Tag) -> String {
        // Officially this is ASCII, but UTF-8 is what everybody writes.
        let Some(Value::Ascii(parts)) = self.get(tag) else { return String::new() };
        let parts = parts.iter().map(|p| one_line(&String::from_utf8_lossy(p)));
        parts.filter(|p| !p.is_empty()).collect::<Vec<_>>().join("; ")
    }

    /// Empty if the file does not say.
    pub fn value(&self, field: Field) -> String {
        match field.tag() {
            Some(tag) => {
                let text = self.text(tag);
                // A date nobody can make sense of is still shown as it is.
                tidy(field, &text).unwrap_or(text)
            }
            None => self.location().unwrap_or_default(),
        }
    }

    fn location(&self) -> Option<String> {
        let degrees = |tag, reference, negative: &str| {
            let Value::Rational(parts) = self.get(tag)? else { return None };
            let units = [1.0, 60.0, 3600.0];
            let sum: f64 = parts.iter().zip(units).map(|(r, unit)| r.to_f64() / unit).sum();
            let sign = if self.text(reference).eq_ignore_ascii_case(negative) { -1.0 } else { 1.0 };
            (!parts.is_empty() && sum.is_finite()).then_some(sum * sign)
        };
        let latitude = degrees(Tag::GPSLatitude, Tag::GPSLatitudeRef, "S")?;
        let longitude = degrees(Tag::GPSLongitude, Tag::GPSLongitudeRef, "W")?;
        Some(show_location(latitude, longitude))
    }

    /// How the picture was taken, as label and value.
    pub fn exposure(&self) -> Vec<(&'static str, String)> {
        let Some(exif) = &self.0 else { return Vec::new() };
        [
            ("Exposure", Tag::ExposureTime),
            ("Aperture", Tag::FNumber),
            ("ISO", Tag::PhotographicSensitivity),
            ("Focal length", Tag::FocalLength),
        ]
        .into_iter()
        .filter_map(|(label, tag)| Some((label, exif.get_field(tag, In::PRIMARY)?)))
        .map(|(label, f)| (label, f.display_value().with_unit(exif).to_string()))
        .collect()
    }

    /// Everything in the file, as name and value.
    pub fn everything(&self) -> Vec<(String, String)> {
        let entries = self.0.iter().flat_map(|e| e.fields().map(move |f| (e, f)));
        entries
            .map(|(exif, f)| {
                let value = match f.value {
                    Value::Ascii(_) => self.text(f.tag),
                    _ => f.display_value().with_unit(exif).to_string(),
                };
                let short: String = value.chars().take(120).collect();
                let more = if short.len() < value.len() { "…" } else { "" };
                (f.tag.to_string(), short + more)
            })
            .collect()
    }
}

/// AIDEV-NOTE: All that stays of a file that is made anonymous. This lists what is harmless and not
/// what is telling, so that anything unknown goes. Nothing here may identify a person, a place, a
/// moment or one particular camera; keep out serial numbers, dates and free text.
const HARMLESS: [Tag; 30] = [
    Tag::Make,
    Tag::Model,
    Tag::LensMake,
    Tag::LensModel,
    Tag::LensSpecification,
    Tag::ExposureTime,
    Tag::ShutterSpeedValue,
    Tag::FNumber,
    Tag::ApertureValue,
    Tag::MaxApertureValue,
    Tag::PhotographicSensitivity,
    Tag::SensitivityType,
    Tag::ExposureProgram,
    Tag::ExposureMode,
    Tag::ExposureBiasValue,
    Tag::BrightnessValue,
    Tag::MeteringMode,
    Tag::LightSource,
    Tag::WhiteBalance,
    Tag::Flash,
    Tag::FocalLength,
    Tag::FocalLengthIn35mmFilm,
    Tag::DigitalZoomRatio,
    Tag::SceneCaptureType,
    Tag::ExifVersion,
    Tag::ColorSpace,
    Tag::Gamma,
    Tag::XResolution,
    Tag::YResolution,
    Tag::ResolutionUnit,
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changes {
    /// Changed fields, by position in `Field::ALL`. An empty text removes what the file has.
    fields: [Option<String>; Field::ALL.len()],
    /// Of the rest of the file, only what is `HARMLESS` stays.
    anonymous: bool,
}

impl Changes {
    pub fn get(&self, field: Field) -> Option<&str> {
        self.fields[field as usize].as_deref()
    }

    /// Takes a value from `tidy`. Going back to what the file says is not a change, unless that
    /// would not stay by itself.
    pub fn set(&mut self, field: Field, value: String, original: &Info) {
        let changed = self.anonymous || value != original.value(field);
        self.fields[field as usize] = changed.then_some(value);
    }

    /// Remove who, where, when and which very camera. What is typed afterwards is there on purpose.
    pub fn anonymize(&mut self, original: &Info) {
        for field in Field::ALL {
            if field.tag().is_none_or(|tag| !HARMLESS.contains(&tag)) {
                self.set(field, String::new(), original);
            }
        }
        self.anonymous = true;
    }

    pub fn is_anonymous(&self) -> bool {
        self.anonymous
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Something was typed that is lost if the file does not get it.
    pub fn adds_text(&self) -> bool {
        self.fields.iter().flatten().any(|v| !v.is_empty())
    }

    /// What to suggest when saving: whoever changes metadata wants it in the file, but a location
    /// nobody mentioned should not slip through.
    pub fn suggest(&self) -> KeepMeta {
        match self.get(Field::Location) {
            _ if self.is_empty() => KeepMeta::Strip,
            // Any location still there was typed later.
            _ if self.anonymous => KeepMeta::All,
            None | Some("") => KeepMeta::WithoutLocation,
            Some(_) => KeepMeta::All,
        }
    }
}

fn one_line(text: &str) -> String {
    text.split(|c: char| c.is_control() || c.is_whitespace())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Bring what was typed into the form it is kept in, or say what is expected.
pub fn tidy(field: Field, typed: &str) -> Result<String, &'static str> {
    let text = one_line(typed);
    match field {
        _ if text.is_empty() => Ok(text),
        Field::Taken => tidy_date(&text).ok_or("Type a date like 1999-12-31 23:59"),
        Field::Location => {
            let (latitude, longitude) = parse_location(&text).ok_or("Type a place like 40.5, -105.25")?;
            Ok(show_location(latitude, longitude))
        }
        _ => Ok(text),
    }
}

fn tidy_date(text: &str) -> Option<String> {
    let parts: Vec<&str> = text.split(['-', ':', '/', '.', ' ', 'T']).collect();
    let numbers: Vec<u32> = parts.iter().map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let (y, month, d, h, min, s) = match numbers[..] {
        [y, month, d] => (y, month, d, 0, 0, 0),
        [y, month, d, h, min] => (y, month, d, h, min, 0),
        [y, month, d, h, min, s] => (y, month, d, h, min, s),
        _ => return None,
    };
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    let valid = parts[0].len() == 4 && (1..=days).contains(&d) && h < 24 && min < 60 && s < 60;
    valid.then(|| format!("{y:04}-{month:02}-{d:02} {h:02}:{min:02}:{s:02}"))
}

/// Two numbers, or degrees with optional minutes and seconds followed by N or S and E or W.
fn parse_location(text: &str) -> Option<(f64, f64)> {
    let mut numbers: Vec<f64> = Vec::new();
    let mut found: Vec<f64> = Vec::new();
    let mut letters = String::new();
    let spaced: String = text
        .chars()
        .map(|c| match c {
            'n' | 's' | 'e' | 'w' | 'N' | 'S' | 'E' | 'W' => format!(" {} ", c.to_ascii_uppercase()),
            ',' | ';' | '°' | '\'' | '"' | '′' | '″' | '’' | '”' => " ".into(),
            c => c.into(),
        })
        .collect();
    for word in spaced.split_whitespace() {
        if let "N" | "S" | "E" | "W" = word {
            if !(1..=3).contains(&numbers.len()) || numbers.iter().any(|n| *n < 0.0) {
                return None;
            }
            let sum: f64 = numbers.drain(..).zip([1.0, 60.0, 3600.0]).map(|(n, unit)| n / unit).sum();
            found.push(if matches!(word, "S" | "W") { -sum } else { sum });
            letters += word;
        } else {
            numbers.push(word.parse().ok()?);
        }
    }
    let (latitude, longitude) = match (letters.as_str(), &numbers[..], &found[..]) {
        ("", &[a, b], _) => (a, b),
        ("NE" | "NW" | "SE" | "SW", [], &[a, b]) => (a, b),
        _ => return None,
    };
    (latitude.abs() <= 90.0 && longitude.abs() <= 180.0).then_some((latitude, longitude))
}

/// Six decimals are about ten centimeters.
fn show_location(latitude: f64, longitude: f64) -> String {
    // Adding zero turns -0 into 0.
    let show = |v: f64| ((v * 1e6).round() / 1e6 + 0.0).to_string();
    format!("{}, {}", show(latitude), show(longitude))
}

fn entry(tag: Tag, value: Value) -> Entry {
    Entry { tag, ifd_num: In::PRIMARY, value }
}

fn ascii(tag: Tag, text: &str) -> Entry {
    entry(tag, Value::Ascii(vec![text.as_bytes().to_vec()]))
}

fn location_entries(latitude: f64, longitude: f64) -> [Entry; 5] {
    let degrees = |v: f64| {
        // Counted in whole units of 1/10000 second, so that rounding cannot give 60 seconds.
        let units = (v.abs() * 36e6).round() as u64;
        let part = |num: u64, denom| Rational { num: num as u32, denom };
        Value::Rational(vec![
            part(units / 36_000_000, 1),
            part(units / 600_000 % 60, 1),
            part(units % 600_000, 10_000),
        ])
    };
    [
        entry(Tag::GPSVersionID, Value::Byte(vec![2, 3, 0, 0])),
        ascii(Tag::GPSLatitudeRef, if latitude < 0.0 { "S" } else { "N" }),
        entry(Tag::GPSLatitude, degrees(latitude)),
        ascii(Tag::GPSLongitudeRef, if longitude < 0.0 { "W" } else { "E" }),
        entry(Tag::GPSLongitude, degrees(longitude)),
    ]
}

/// EXIF that is true of the saved picture. None if nothing is left or it cannot be written.
///
/// AIDEV-NOTE: `untouched` means the file keeps its compressed pixels, which are turned only when
/// shown. Then the orientation has to stay, even when all metadata is to be removed. Otherwise it
/// is already applied to the pixels, and keeping the tag would make other programs rotate the file
/// a second time. The sizes and the thumbnail (the second directory) describe the unedited
/// picture; a stale thumbnail can even reveal what was cropped away.
pub fn for_saving(raw: Option<&[u8]>, changes: &Changes, keep: KeepMeta, untouched: bool) -> Option<Vec<u8>> {
    use Tag as T;
    const STALE: [Tag; 5] =
        [T::Orientation, T::PixelXDimension, T::PixelYDimension, T::ImageWidth, T::ImageLength];
    const DATES: [Tag; 3] = [T::DateTime, T::DateTimeOriginal, T::DateTimeDigitized];
    const DATE_DETAILS: [Tag; 6] = [
        T::SubSecTime,
        T::SubSecTimeOriginal,
        T::SubSecTimeDigitized,
        T::OffsetTime,
        T::OffsetTimeOriginal,
        T::OffsetTimeDigitized,
    ];
    let info = Info::new(raw);
    let taken = info.text(T::DateTimeOriginal);
    let stays = |f: &&Entry| {
        let tag = f.tag;
        if f.ifd_num != In::PRIMARY || matches!(f.value, Value::Unknown(..)) {
            return false;
        }
        if STALE.contains(&tag) {
            return untouched && (keep != KeepMeta::Strip || tag == T::Orientation);
        }
        if keep == KeepMeta::Strip
            || Field::ALL.iter().any(|f| f.tag() == Some(tag) && changes.get(*f).is_some())
        {
            return false;
        }
        // Everything about the place describes the old one, such as its altitude.
        if tag.context() == Context::Gps
            && (keep == KeepMeta::WithoutLocation || changes.get(Field::Location).is_some())
        {
            return false;
        }
        if changes.anonymous && !HARMLESS.contains(&tag) {
            return false;
        }
        match changes.get(Field::Taken) {
            Some("") => {
                ![&DATES[..], &DATE_DETAILS, &[T::GPSDateStamp, T::GPSTimeStamp]].concat().contains(&tag)
            }
            // Other dates go if they only repeated the one that was wrong.
            Some(_) => !DATE_DETAILS.contains(&tag) && !(DATES.contains(&tag) && info.text(tag) == taken),
            None => true,
        }
    };

    let mut added = Vec::new();
    for field in Field::ALL {
        let Some(value) = changes.get(field).filter(|v| !v.is_empty() && keep != KeepMeta::Strip) else {
            continue;
        };
        match (field, field.tag()) {
            (Field::Taken, Some(tag)) => added.push(ascii(tag, &value.replace('-', ":"))),
            (_, Some(tag)) => added.push(ascii(tag, value)),
            (_, None) if keep == KeepMeta::All => {
                let (latitude, longitude) = parse_location(value)?;
                added.extend(location_entries(latitude, longitude));
            }
            _ => {}
        }
    }

    let kept = info.0.iter().flat_map(Exif::fields).filter(stays);
    let entries: Vec<&Entry> = kept.chain(&added).collect();
    if entries.is_empty() {
        return None;
    }
    let mut writer = Writer::new();
    entries.iter().for_each(|f| writer.push_field(f));
    let mut out = std::io::Cursor::new(Vec::new());
    writer.write(&mut out, info.0.as_ref().is_some_and(Exif::little_endian)).ok()?;
    Some(out.into_inner())
}
