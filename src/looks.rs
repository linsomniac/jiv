//! Colors kept under a name, each in a small text file that can be read, shared and changed by hand.

use crate::{
    adjust::Adjust,
    grade::{COLORS, RANGES},
    tone::{Curve, Levels},
};
use std::{
    io::Write,
    ops::RangeInclusive,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub name: String,
    pub adjust: Adjust,
}

const EXTENSION: &str = "look";
const LONGEST_NAME: usize = 60;
const CHANNELS: [&str; 4] = ["all", "red", "green", "blue"];
const HEADER: &str = "# A look for jiv. What is not listed here is left as it was in the original.\n";

/// The settings that are a single number: name, value, and what the controls allow.
///
/// AIDEV-NOTE: A new control has to be added here, or looks lose it. Names are never changed, as
/// they are in people's files.
fn numbers(a: &mut Adjust) -> Vec<(String, &mut f32, RangeInclusive<f32>)> {
    let full = -100.0..=100.0;
    let mut all = vec![
        ("exposure".into(), &mut a.exposure, -4.0..=4.0),
        ("contrast".into(), &mut a.contrast, full.clone()),
        ("highlights".into(), &mut a.highlights, full.clone()),
        ("shadows".into(), &mut a.shadows, full.clone()),
        ("warmth".into(), &mut a.warmth, full.clone()),
        ("tint".into(), &mut a.tint, full.clone()),
        ("vibrance".into(), &mut a.vibrance, full.clone()),
        ("saturation".into(), &mut a.saturation, full.clone()),
        ("hue".into(), &mut a.hue, -180.0..=180.0),
        ("sharpen".into(), &mut a.sharpen, 0.0..=3.0),
        // In source pixels, which can be many more than the slider's.
        ("blur".into(), &mut a.blur, 0.0..=1000.0),
    ];
    for (name, wheel) in RANGES.iter().zip(&mut a.grade.wheels) {
        let name = |what| format!("wheel.{}.{what}", name.to_lowercase());
        let [right, up] = &mut wheel.tint;
        all.push((name("right"), right, -1.0..=1.0));
        all.push((name("up"), up, -1.0..=1.0));
        all.push((name("brightness"), &mut wheel.brightness, full.clone()));
    }
    for ((name, _), shift) in COLORS.iter().zip(&mut a.grade.colors) {
        let name = |what| format!("color.{}.{what}", name.to_lowercase());
        all.push((name("hue"), &mut shift.hue, full.clone()));
        all.push((name("saturation"), &mut shift.saturation, full.clone()));
        all.push((name("brightness"), &mut shift.brightness, full.clone()));
    }
    all
}

pub fn to_text(a: &Adjust) -> String {
    let mut text = String::from(HEADER);
    let (mut a, mut default) = (a.clone(), Adjust::default());
    for ((name, value, _), (_, usual, _)) in numbers(&mut a).into_iter().zip(numbers(&mut default)) {
        if value != usual {
            text += &format!("{name} = {value}\n");
        }
    }
    for (name, l) in CHANNELS.iter().zip(&a.tone.levels) {
        if *l != Levels::default() {
            let Levels { in_black, in_white, gamma, out_black, out_white } = l;
            text += &format!("levels.{name} = {in_black} {in_white} {gamma} {out_black} {out_white}\n");
        }
    }
    for (name, c) in CHANNELS.iter().zip(&a.tone.curves) {
        if *c != Curve::default() {
            let points: Vec<_> = c.points().iter().map(|(x, y)| format!("{x},{y}")).collect();
            text += &format!("curve.{name} = {}\n", points.join(" "));
        }
    }
    text
}

/// Fails on anything unknown: a look that is only half understood is a different look.
pub fn from_text(text: &str) -> Result<Adjust, String> {
    let mut a = Adjust::default();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (name, value) = line.split_once('=').ok_or(format!("{line} has no value"))?;
        let (name, value) = (name.trim(), value.trim());
        let wrong = || format!("{name} cannot be {value}");
        let channel = |prefix: &str| {
            let channel = name.strip_prefix(prefix)?;
            CHANNELS.iter().position(|c| *c == channel)
        };
        if let Some(i) = channel("levels.") {
            a.tone.levels[i] = levels(value).ok_or_else(wrong)?;
        } else if let Some(i) = channel("curve.") {
            a.tone.curves[i] = curve(value).ok_or_else(wrong)?;
        } else {
            let known = numbers(&mut a).into_iter().find(|n| n.0 == name);
            let (_, number, range) = known.ok_or(format!("{name} is unknown to this version of jiv"))?;
            let value: f32 = value.parse().ok().filter(|v: &f32| v.is_finite()).ok_or_else(wrong)?;
            *number = value.clamp(*range.start(), *range.end());
        }
    }
    for wheel in &mut a.grade.wheels {
        let length = wheel.tint[0].hypot(wheel.tint[1]);
        if length > 1.0 {
            wheel.tint = wheel.tint.map(|v| v / length);
        }
    }
    Ok(a)
}

fn levels(text: &str) -> Option<Levels> {
    let [in_black, in_white, gamma, out_black, out_white] =
        text.split_whitespace().collect::<Vec<_>>().try_into().ok()?;
    let gamma: f32 = gamma.parse().ok()?;
    let l = Levels {
        in_black: in_black.parse().ok()?,
        in_white: in_white.parse().ok()?,
        gamma: gamma.clamp(0.1, 10.0),
        out_black: out_black.parse().ok()?,
        out_white: out_white.parse().ok()?,
    };
    (l.in_black < l.in_white && gamma.is_finite()).then_some(l)
}

fn curve(text: &str) -> Option<Curve> {
    let point = |p: &str| {
        let (x, y) = p.split_once(',')?;
        Some((x.parse().ok()?, y.parse().ok()?))
    };
    Curve::from_points(text.split_whitespace().map(point).collect::<Option<_>>()?)
}

/// Where looks are kept on this system.
pub fn folder() -> Option<PathBuf> {
    let set = |name| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let config = if cfg!(windows) {
        set("APPDATA")
    } else if cfg!(target_os = "macos") {
        std::env::home_dir().map(|h| h.join("Library/Application Support"))
    } else {
        set("XDG_CONFIG_HOME").or_else(|| std::env::home_dir().map(|h| h.join(".config")))
    };
    Some(config?.join("jiv/looks"))
}

/// The name without spaces around it, if it can be a file name on every system, so that looks can
/// be passed on.
pub fn check_name(name: &str) -> Result<&str, &'static str> {
    let name = name.trim();
    let device = name.split('.').next().unwrap_or("").trim_end().to_uppercase();
    let numbered = |d: &str| {
        let number = device.strip_prefix(d);
        number.is_some_and(|n| n.len() == 1 && n.chars().all(|c| c.is_ascii_digit()))
    };
    if name.is_empty() {
        Err("Type a name")
    } else if name.chars().count() > LONGEST_NAME {
        Err("This name is too long")
    } else if name.contains(|c: char| c.is_control() || r#"/\:*?"<>|"#.contains(c)) {
        Err(r#"A name cannot have any of / \ : * ? " < > |"#)
    } else if name.starts_with('.') || name.ends_with('.') {
        Err("A name cannot start or end with a dot")
    } else if ["CON", "PRN", "AUX", "NUL"].contains(&&*device) || numbered("COM") || numbered("LPT") {
        Err("Windows does not allow this name")
    } else {
        Ok(name)
    }
}

fn path(folder: &Path, name: &str) -> Result<PathBuf, String> {
    Ok(folder.join(format!("{}.{EXTENSION}", check_name(name)?)))
}

/// All looks by name, and what is wrong with the files that could not be read.
pub fn load(folder: &Path) -> (Vec<Look>, Vec<String>) {
    let (mut looks, mut problems) = (Vec::new(), Vec::new());
    for path in std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()) {
        if path.extension().is_none_or(|e| e != EXTENSION) {
            continue;
        }
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string());
        match text.and_then(|t| from_text(&t)) {
            Ok(adjust) => looks.push(Look { name, adjust }),
            Err(e) => problems.push(format!("{name}: {e}")),
        }
    }
    looks.sort_by_key(|l| (l.name.to_lowercase(), l.name.clone()));
    problems.sort();
    (looks, problems)
}

/// Replaces a look of the same name.
pub fn save(folder: &Path, name: &str, adjust: &Adjust) -> Result<(), String> {
    let path = path(folder, name)?;
    let write = || -> std::io::Result<()> {
        std::fs::create_dir_all(folder)?;
        // Written completely before it takes the place of an older one.
        let mut file = tempfile::NamedTempFile::new_in(folder)?;
        file.write_all(to_text(adjust).as_bytes())?;
        file.persist(&path)?;
        Ok(())
    };
    write().map_err(|e| e.to_string())
}

pub fn delete(folder: &Path, name: &str) -> Result<(), String> {
    std::fs::remove_file(path(folder, name)?).map_err(|e| e.to_string())
}
