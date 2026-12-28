//! Colors kept under a name.
use jiv::{
    adjust::Adjust,
    grade::{Shift, Wheel},
    looks::{check_name, delete, from_text, load, save, to_text},
    tone::{Curve, Levels},
};
use tempfile::TempDir;

/// Every setting changed, to values that are easily damaged by rounding.
fn everything() -> Adjust {
    // All of them by name, so that a new control cannot be forgotten here.
    let mut a = Adjust {
        exposure: 0.35,
        warmth: -12.345_679,
        tint: 1.0 / 3.0,
        contrast: 10.0,
        highlights: -55.0,
        shadows: 20.0,
        vibrance: 1e-3,
        saturation: -100.0,
        hue: 179.0,
        sharpen: 0.55,
        blur: 12.5,
        grade: Default::default(),
        tone: Default::default(),
    };
    a.grade.wheels = [1.0, 2.0, 3.0].map(|v| Wheel { tint: [v / 7.0, -v / 9.0], brightness: v * 11.1 });
    a.grade.colors =
        std::array::from_fn(|i| Shift { hue: i as f32 + 0.1, saturation: -7.7, brightness: i as f32 / 3.0 });
    a.tone.levels[0] = Levels { in_black: 3, in_white: 250, gamma: 1.27, out_black: 9, out_white: 240 };
    a.tone.levels[3].gamma = 0.77;
    a.tone.curves[0] = Curve::inverted();
    a.tone.curves[1].add(100, 120).unwrap();
    a
}

#[test]
fn a_look_comes_back_exactly_as_it_was() {
    for a in [Adjust::default(), everything()] {
        assert_eq!(from_text(&to_text(&a)).unwrap(), a, "{}", to_text(&a));
    }
}

#[test]
fn only_what_was_changed_is_written() {
    let a = Adjust { exposure: 0.5, ..Default::default() };
    let text = to_text(&a);
    let lines: Vec<_> = text.lines().filter(|l| !l.starts_with('#')).collect();
    assert_eq!(lines, ["exposure = 0.5"]);
}

#[test]
fn a_file_changed_by_hand_cannot_do_harm() {
    // Limited to what the controls allow.
    let a = from_text("exposure = 99\n\n# a note\n  contrast=-1000  \r\n").unwrap();
    assert_eq!((a.exposure, a.contrast), (4.0, -100.0));
    let a = from_text("wheel.shadows.right = 1\nwheel.shadows.up = -1").unwrap();
    let [x, y] = a.grade.wheels[0].tint;
    assert!((x.hypot(y) - 1.0).abs() < 1e-5);
    for bad in [
        "exposure = NaN",
        "exposure = lots",
        "exposure",
        "sparkle = 3",
        "levels.all = 200 100 1 0 255",
        "levels.all = 100 100 1 0 255",
        "levels.all = 0 300 1 0 255",
        "levels.all = 0 255 NaN 0 255",
        "levels.all = 0 255 1",
        "curve.red = 0,0",
        "curve.red = 5,0 255,255",
        "curve.red = 0,0 90,3 90,4 255,255",
        "curve.red = 0,0 90,3 80,4 255,255",
        "curve.pink = 0,0 255,255",
    ] {
        let e = from_text(bad).expect_err(bad);
        assert!(e.contains(bad.split(' ').next().unwrap()), "{bad}: {e}");
    }
}

#[test]
fn names_work_on_every_system() {
    for good in ["Evening sun", "Été 2024", "夕日", "b&w (soft)", "v1.2"] {
        assert_eq!(check_name(&format!("  {good} ")), Ok(good));
    }
    let long = "x".repeat(61);
    for bad in [
        "", "  ", "a/b", "..", ".hidden", "a\\b", "what?", "C:", "con", "NUL", "nul.txt", "end.", "a\nb",
        &long,
    ] {
        assert!(check_name(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn looks_are_kept_as_files_in_a_folder() {
    let d = TempDir::new().unwrap();
    let folder = d.path().join("not/yet/there");
    assert!(load(&folder).0.is_empty() && load(&folder).1.is_empty());
    save(&folder, "warm", &everything()).unwrap();
    save(&folder, "Blue", &Adjust { warmth: -40.0, ..Default::default() }).unwrap();
    save(&folder, "warm", &Adjust { warmth: 40.0, ..Default::default() }).unwrap();
    std::fs::write(folder.join("broken.look"), "sparkle = 3").unwrap();
    std::fs::write(folder.join("notes.txt"), "not a look").unwrap();
    let (looks, problems) = load(&folder);
    let found: Vec<_> = looks.iter().map(|l| (&*l.name, l.adjust.warmth)).collect();
    assert_eq!(found, [("Blue", -40.0), ("warm", 40.0)]);
    assert!(problems.len() == 1 && problems[0].contains("broken") && problems[0].contains("sparkle"));
    delete(&folder, "warm").unwrap();
    assert_eq!(load(&folder).0.len(), 1);
    assert!(delete(&folder, "warm").is_err());
    assert!(save(&folder, "../outside", &Adjust::default()).is_err());
    assert!(delete(&folder, "../outside").is_err());
}
