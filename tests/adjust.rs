mod common;
use common::*;
use jiv::{
    adjust::{Adjust, Stage},
    geometry::PxRect,
    histogram::Histogram,
    light::{decode, luminance, to_oklab},
    recipe::Recipe,
    render::{render, render_region},
    source::Source,
    tone::Levels,
};

fn one(px: [u8; 4], f: impl FnOnce(&mut Adjust)) -> [u8; 4] {
    let mut r = Recipe::new((1, 1));
    f(&mut r.adjust);
    render(&Source::from_rgba8(1, 1, vec![px]), &r).to_rgba8()[0]
}

#[test]
fn defaults_change_nothing() {
    assert!(Adjust::default().is_identity());
    assert_eq!(one([1, 2, 3, 4], |_| ()), [1, 2, 3, 4]);
}

/// The result for a gray value of 0..1, not limited to what a file can hold any more than it has to.
fn gray(a: &Adjust, v: f32) -> f32 {
    let [r, g, b] = a.prepare().apply([v; 3]);
    assert!(r == g && g == b, "gray stays gray: {r} {g} {b}");
    r
}

/// Oklab lightness, colorfulness and hue in degrees.
fn perceived(c: [f32; 3]) -> (f32, f32, f32) {
    let [l, a, b] = to_oklab(c.map(decode));
    (l, a.hypot(b), b.atan2(a).to_degrees())
}

const COLORS: [[f32; 3]; 6] = [
    [0.6, 0.4, 0.3],
    [0.3, 0.5, 0.7],
    [0.4, 0.6, 0.35],
    [0.7, 0.65, 0.4],
    [0.5, 0.3, 0.55],
    [0.2, 0.25, 0.22],
];

#[test]
fn a_stop_of_exposure_doubles_the_light() {
    let a = Adjust { exposure: 1.0, ..Default::default() };
    for c in COLORS {
        let out = a.prepare().apply(c.map(|v| v * 0.8));
        for i in 0..3 {
            assert!((decode(out[i]) - 2.0 * decode(c[i] * 0.8)).abs() < 1e-3);
        }
    }
    let back = Adjust { exposure: -1.0, ..Default::default() };
    assert!((gray(&back, gray(&a, 0.5)) - 0.5).abs() < 1e-4);
}

#[test]
fn white_balance_tints_without_changing_the_brightness() {
    let light = |a: Adjust| a.prepare().apply([0.5; 3]).map(decode);
    let warm = light(Adjust { warmth: 50.0, ..Default::default() });
    let cold = light(Adjust { warmth: -50.0, ..Default::default() });
    let magenta = light(Adjust { tint: 50.0, ..Default::default() });
    assert!(warm[0] > warm[1] && warm[1] > warm[2], "{warm:?}");
    assert!(cold[0] < cold[1] && cold[1] < cold[2], "{cold:?}");
    assert!(magenta[0] > magenta[1] && magenta[2] > magenta[1], "{magenta:?}");
    for c in [warm, cold, magenta] {
        assert!((luminance(c) - decode(0.5)).abs() < 1e-3);
    }
}

#[test]
fn picking_something_gray_removes_its_tint() {
    for tinted in [[0.6, 0.5, 0.4], [0.4, 0.45, 0.5], [0.45, 0.55, 0.45]] {
        // Whatever was set before does not matter.
        let mut a = Adjust { warmth: -80.0, exposure: 0.5, ..Default::default() };
        assert!(a.balance(tinted));
        assert_eq!(a.exposure, 0.5);
        let [r, g, b] = a.prepare().apply(tinted);
        assert!((r - g).abs() < 0.004 && (g - b).abs() < 0.004, "{r} {g} {b}");
    }
    let mut a = Adjust::default();
    assert!(!a.balance([0.0, 0.1, 0.1]), "nothing can be told from this");
    assert!(a.is_identity());
}

#[test]
fn contrast_keeps_black_middle_and_white() {
    for contrast in [-100.0, -30.0, 30.0, 100.0] {
        let a = Adjust { contrast, ..Default::default() };
        for v in [0.0, 0.5, 1.0] {
            assert!((gray(&a, v) - v).abs() < 1e-3, "{contrast}: {v} {}", gray(&a, v));
        }
        assert_eq!(gray(&a, 0.25) < 0.25, contrast > 0.0);
        assert_eq!(gray(&a, 0.75) > 0.75, contrast > 0.0);
    }
}

#[test]
fn highlights_and_shadows_stay_in_their_own_half() {
    for by in [-100.0, 100.0f32] {
        let h = Adjust { highlights: by, ..Default::default() };
        let s = Adjust { shadows: by, ..Default::default() };
        for v in [0.0, 1.0] {
            assert!((gray(&h, v) - v).abs() < 1e-3 && (gray(&s, v) - v).abs() < 1e-3);
        }
        assert!((gray(&h, 0.2) - 0.2).abs() < 0.01 && (gray(&s, 0.8) - 0.8).abs() < 0.01);
        assert!((gray(&h, 0.7) - 0.7) * by.signum() > 0.08);
        assert!((gray(&s, 0.2) - 0.2) * by.signum() > 0.05);
    }
}

#[test]
fn brighter_never_comes_out_darker() {
    let steps = [-100.0, -50.0, 0.0, 50.0, 100.0];
    for exposure in [-2.0, 0.0, 1.0, 3.0] {
        for contrast in steps {
            for highlights in steps {
                for shadows in steps {
                    let a = Adjust { exposure, contrast, highlights, shadows, ..Default::default() };
                    let ready = a.prepare();
                    let mut last = 0.0;
                    for i in 0..=255 {
                        // As the next step sees it, before anything is cut off.
                        let v = ready.before(Stage::Levels, [i as f32 / 255.0; 3])[0];
                        assert!(v >= last - 1e-5, "{a:?} at {i}");
                        last = v;
                    }
                }
            }
        }
    }
}

#[test]
fn what_got_too_bright_can_be_brought_back_by_a_later_step() {
    let steps =
        |a: &Adjust| (225..=255).map(|v| (gray(a, v as f32 / 255.0) * 255.0) as u8).collect::<Vec<_>>();
    let distinct = |a: &Adjust| steps(a).into_iter().collect::<std::collections::HashSet<_>>().len();
    let bright = Adjust { exposure: 1.0, ..Default::default() };
    assert_eq!(distinct(&bright), 1, "all white");

    let recovered = Adjust { highlights: -100.0, ..bright.clone() };
    assert!(distinct(&recovered) > 10, "{:?}", steps(&recovered));

    // Even at the very end of the slider.
    let most = Adjust { exposure: 4.0, highlights: -50.0, ..Default::default() };
    let white = most.prepare().before(Stage::Levels, [1.0; 3])[0];
    assert!((white - 1.0).abs() < 0.01, "{white}");

    let mut curve = bright.clone();
    curve.tone.curves[0].set(1, 255, 170);
    assert!(distinct(&curve) > 15, "{:?}", steps(&curve));

    let mut levels = bright;
    levels.tone.levels[0].gamma = 0.8;
    levels.tone.curves[0].set(1, 255, 170);
    assert!(distinct(&levels) > 15, "{:?}", steps(&levels));
}

#[test]
fn a_limit_set_in_levels_holds_whatever_came_before() {
    let mut a = Adjust { exposure: 2.0, ..Default::default() };
    a.tone.levels[0] = Levels { out_white: 200, out_black: 40, in_black: 30, ..Default::default() };
    let (white, black) = (gray(&a, 1.0) * 255.0, gray(&a, 0.0) * 255.0);
    assert!((white - 200.0).abs() < 0.1 && (black - 40.0).abs() < 0.1, "{white} {black}");
}

#[test]
fn saturation_and_hue_leave_the_brightness_alone() {
    for c in COLORS {
        let (l, chroma, hue) = perceived(c);
        for saturation in [-100.0, -50.0, 40.0] {
            let out = perceived(Adjust { saturation, ..Default::default() }.prepare().apply(c));
            assert!((out.0 - l).abs() < 0.003, "{c:?} {saturation}");
            assert!((out.1 - chroma * (1.0 + saturation / 100.0)).abs() < 0.003, "{c:?} {saturation}");
        }
        let turned =
            perceived(Adjust { hue: 40.0, saturation: -50.0, ..Default::default() }.prepare().apply(c));
        assert!((turned.0 - l).abs() < 0.003);
        assert!(((turned.2 - hue - 40.0 + 540.0).rem_euclid(360.0) - 180.0).abs() < 1.0, "{c:?}");
    }
}

#[test]
fn too_much_saturation_does_not_turn_into_another_color() {
    for c in COLORS {
        let (l, _, hue) = perceived(c);
        let out = perceived(Adjust { saturation: 100.0, ..Default::default() }.prepare().apply(c));
        let turned = ((out.2 - hue + 540.0).rem_euclid(360.0) - 180.0).abs();
        assert!((out.0 - l).abs() < 0.03 && turned < 8.0, "{c:?} {} {turned}", out.0 - l);
    }
}

#[test]
fn vibrance_favors_dull_colors() {
    let gain = |c: [f32; 3], vibrance| {
        let out = Adjust { vibrance, ..Default::default() }.prepare().apply(c);
        perceived(out).1 / perceived(c).1
    };
    let (dull, vivid) = ([0.5, 0.47, 0.45], [0.8, 0.3, 0.2]);
    assert!(gain(dull, 60.0) > 1.3 && gain(vivid, 60.0) < 1.15);
    assert!(gain(dull, -60.0) < 0.7 && gain(vivid, -60.0) > 0.85);
}

#[test]
fn every_result_fits_into_a_file() {
    let ends = [-1.0, 1.0];
    let levels = [0.0, 0.003, 0.2, 0.7, 1.0];
    for n in 0..256u32 {
        let s = |bit: u32| ends[(n >> bit & 1) as usize];
        let a = Adjust {
            exposure: 5.0 * s(0),
            warmth: 100.0 * s(1),
            tint: 100.0 * s(2),
            contrast: 100.0 * s(3),
            highlights: 100.0 * s(4),
            shadows: 100.0 * s(5),
            vibrance: 100.0 * s(6),
            saturation: 100.0 * s(7),
            hue: 77.0,
            ..Default::default()
        };
        let ready = a.prepare();
        for r in levels {
            for g in levels {
                for b in levels {
                    let out = ready.apply([r, g, b]);
                    assert!(out.iter().all(|v| (0.0..=1.0).contains(v)), "{a:?} {:?} {out:?}", [r, g, b]);
                }
            }
        }
    }
}

#[test]
fn sixteen_bit_pictures_keep_their_fine_steps_through_the_basic_controls() {
    let a = Adjust { exposure: 0.5, contrast: 40.0, shadows: 30.0, saturation: 20.0, ..Default::default() };
    let ready = a.prepare();
    let out = (0..1000).map(|i| (ready.apply([(20_000 + i) as f32 / 65535.0; 3])[0] * 65535.0) as u32);
    assert!(out.collect::<std::collections::HashSet<_>>().len() > 950);
}

/// What Auto makes of a picture with these gray values, and its middle and brightest before and after.
fn auto(px: impl Iterator<Item = f32>) -> (Adjust, [f32; 2], [f32; 2]) {
    let mut px: Vec<[f32; 3]> = px.map(|v| [v; 3]).collect();
    px.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut a = Adjust { warmth: 10.0, ..Default::default() };
    let histogram = |a: &Adjust| Histogram::new(&px, &a.prepare(), Stage::Basic);
    a.auto(&histogram(&a));
    let once = a.clone();
    a.auto(&histogram(&a));
    assert_eq!(a, once, "pressing it again changes nothing");
    assert_eq!(a.warmth, 10.0);
    a.warmth = 0.0;
    let ends = [px[px.len() / 2][0], px[px.len() - 1][0]];
    let after = ends.map(|v| gray(&a, v));
    (a, ends, after)
}

#[test]
fn auto_helps_a_dark_picture_and_leaves_a_good_one_nearly_alone() {
    let (a, before, after) = auto((0..1000).map(|i| (i as f32 / 1000.0).powi(2) * 0.5));
    assert!(a.exposure > 0.5 && after[0] > before[0] + 0.1 && after[1] < 1.0, "{a:?} {after:?}");
    // Dark, but with bright spots: these must not be lost.
    let (a, before, after) = auto((0..1000).map(|i| if i < 950 { 0.2 } else { 0.5 + i as f32 / 2000.0 }));
    assert!(after[0] > before[0] && after[1] < 1.0 && a.highlights < 0.0, "{a:?} {after:?}");
    let (a, before, after) = auto((0..1000).map(|i| i as f32 / 1000.0));
    assert!((before[0] - after[0]).abs() < 0.08 && a.contrast.abs() < 10.0, "{a:?}");
    let (a, ..) = auto((0..1000).map(|_| 0.0));
    assert!(a.is_identity(), "{a:?}");
}

#[test]
fn adjustments_leave_transparency_alone() {
    assert_eq!(one([100, 100, 100, 128], |a| a.exposure = 9.0), [255, 255, 255, 128]);
}

#[test]
fn darkening_to_black_then_back_loses_nothing() {
    let src = detailed(20, 20);
    let mut r = Recipe::new((20, 20));
    r.adjust.exposure = -20.0;
    r.adjust.exposure = 0.0;
    assert_eq!(render(&src, &r).to_rgba8(), render(&src, &Recipe::new((20, 20))).to_rgba8());
}

#[test]
fn blur_spreads_and_sharpen_steepens_an_edge() {
    let src = Source::from_rgba8(
        40,
        1,
        (0..40).map(|x| if x < 20 { [80, 80, 80, 255] } else { [160, 160, 160, 255] }).collect(),
    );
    let mut r = Recipe::new((40, 1));
    r.adjust.blur = 3.0;
    let b = render(&src, &r).to_rgba8();
    assert!(b[17][0] > 85 && b[22][0] < 155 && b[0][0] == 80);
    r.adjust.blur = 0.0;
    r.adjust.sharpen = 1.0;
    let s = render(&src, &r).to_rgba8();
    assert!(s[19][0] < 75 && s[20][0] > 165 && s[5][0] == 80);
}

#[test]
fn blur_covers_the_same_part_of_the_picture_at_any_size() {
    // Blurring at full size then shrinking, and viewing zoomed out, must look the same.
    let src = Source::from_rgba8(
        400,
        4,
        (0..1600).map(|i| if i % 400 < 200 { [0, 0, 0, 255] } else { [255; 4] }).collect(),
    );
    let mut r = Recipe::new((400, 4));
    r.adjust.blur = 40.0;
    let full = render(&src, &r).to_rgba8();
    let small = render_region(&src, &r, (100, 1), PxRect::new(0, 0, 100, 1)).to_rgba8();
    for x in [30, 45, 55, 70] {
        assert!(small[x][0].abs_diff(full[x * 4 + 2][0]) <= 6, "{x}: {:?} {:?}", small[x], full[x * 4 + 2]);
    }
}
