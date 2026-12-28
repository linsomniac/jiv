//! The Color tab: wheels for three ranges of brightness, and a mixer for eight colors.
use jiv::{
    adjust::{Adjust, Stage},
    grade::{COLORS, Grade, Shift, Wheel, nearest},
    light::{decode, encode, from_oklab, to_oklab},
};

const SHADOWS: usize = 0;
const MIDTONES: usize = 1;
const HIGHLIGHTS: usize = 2;

fn graded(f: impl FnOnce(&mut Grade)) -> Adjust {
    let mut a = Adjust::default();
    f(&mut a.grade);
    a
}

/// A stored color of this Oklab lightness, colorfulness and hue in degrees.
fn color(l: f32, chroma: f32, hue: f32) -> [f32; 3] {
    let (sin, cos) = hue.to_radians().sin_cos();
    from_oklab([l, chroma * cos, chroma * sin]).map(encode)
}

/// The reverse of `color`.
fn perceived(c: [f32; 3]) -> (f32, f32, f32) {
    let [l, a, b] = to_oklab(c.map(decode));
    (l, a.hypot(b), b.atan2(a).to_degrees())
}

/// From -180 to 180.
fn turn(from: f32, to: f32) -> f32 {
    (to - from + 540.0).rem_euclid(360.0) - 180.0
}

/// As the next step sees it, before anything is cut off.
fn raw(a: &Adjust, c: [f32; 3]) -> [f32; 3] {
    a.prepare().before(Stage::Levels, c)
}

/// What a 16-bit file would hold.
fn stored(a: &Adjust, c: [f32; 3]) -> [u16; 3] {
    a.prepare().apply(c).map(|v| (v * 65535.0).round() as u16)
}

#[test]
fn a_color_that_is_not_meant_does_not_change_at_all() {
    let red = graded(|g| g.colors[0] = Shift { hue: 50.0, saturation: 80.0, brightness: -60.0 });
    for (i, (_, hue)) in COLORS.iter().enumerate().skip(1) {
        let c = color(0.6, 0.08, *hue);
        assert_eq!(stored(&red, c), stored(&Adjust::default(), c), "{i}");
    }
    let bright = graded(|g| g.wheels[HIGHLIGHTS] = Wheel { tint: [0.5, 0.5], brightness: 50.0 });
    let dark = [0.1, 0.12, 0.09];
    assert_eq!(stored(&bright, dark), stored(&Adjust::default(), dark));
}

#[test]
fn each_of_the_eight_colors_can_be_taken_out_on_its_own() {
    for (i, (name, hue)) in COLORS.iter().enumerate() {
        let a = graded(|g| g.colors[i].saturation = -100.0);
        let c = color(0.65, 0.09, *hue);
        let (l, chroma, _) = perceived(raw(&a, c));
        assert!(chroma < 0.002 && (l - 0.65).abs() < 0.003, "{name}: {l} {chroma}");
        let opposite = color(0.65, 0.09, hue + 180.0);
        assert!((perceived(raw(&a, opposite)).1 - 0.09).abs() < 0.002, "{name}");
    }
}

#[test]
fn full_hue_reaches_the_next_color_and_keeps_the_brightness() {
    for (i, (name, hue)) in COLORS.iter().enumerate() {
        for (by, to) in [(100.0, COLORS[(i + 1) % 8].1), (-100.0, COLORS[(i + 7) % 8].1)] {
            let a = graded(|g| g.colors[i].hue = by);
            let (l, chroma, h) = perceived(raw(&a, color(0.65, 0.08, *hue)));
            assert!(turn(to, h).abs() < 1.0, "{name} {by}: {h} instead of {to}");
            assert!((l - 0.65).abs() < 0.003 && (chroma - 0.08).abs() < 0.003, "{name} {by}");
        }
    }
}

#[test]
fn brightness_of_a_color_changes_its_light_and_not_its_hue() {
    let sky = color(0.6, 0.08, 255.0);
    for by in [-100.0, -40.0, 50.0] {
        let a = graded(|g| g.colors[5].brightness = by);
        let out = raw(&a, sky);
        let factors: [f32; 3] = std::array::from_fn(|i| decode(out[i]) / decode(sky[i]));
        let wanted = (1.5 * by / 100.0).exp2();
        assert!(factors.iter().all(|f| (f / wanted - 1.0).abs() < 0.01), "{by}: {factors:?}");
    }
}

#[test]
fn there_is_no_step_between_neighbouring_colors() {
    let a = graded(|g| {
        for (i, c) in g.colors.iter_mut().enumerate() {
            let by = if i % 2 == 0 { 100.0 } else { -100.0 };
            *c = Shift { hue: by / 2.0, saturation: by, brightness: -by };
        }
    });
    let at = |tenth: i32| to_oklab(raw(&a, color(0.6, 0.08, tenth as f32 / 10.0)).map(decode));
    for tenth in 0..3600 {
        let (x, y) = (at(tenth), at(tenth + 1));
        assert!(x.iter().zip(y).all(|(x, y)| (x - y).abs() < 0.005), "at {tenth}: {x:?} {y:?}");
    }
    // Nor between gray and color.
    for hue in [0.0, 100.0, 200.0, 300.0] {
        let at = |i: i32| to_oklab(raw(&a, color(0.6, i as f32 * 1e-4, hue)).map(decode));
        for i in 0..1000 {
            let (x, y) = (at(i), at(i + 1));
            assert!(x.iter().zip(y).all(|(x, y)| (x - y).abs() < 0.005), "{hue} at {i}: {x:?} {y:?}");
        }
    }
}

#[test]
fn gray_stays_gray_unless_a_wheel_tints_it() {
    let a = graded(|g| {
        g.colors = [Shift { hue: 70.0, saturation: 100.0, brightness: 100.0 }; 8];
        for (w, brightness) in g.wheels.iter_mut().zip([80.0, -60.0, 40.0]) {
            w.brightness = brightness;
        }
    });
    let mixer = graded(|g| g.colors = a.grade.colors);
    for i in 0..=255 {
        let v = i as f32 / 255.0;
        let [r, g, b] = raw(&a, [v; 3]);
        assert!(r == g && g == b, "{v}: {r} {g} {b}");
        assert_eq!(stored(&mixer, [v; 3]), stored(&Adjust::default(), [v; 3]));
    }
}

#[test]
fn a_wheel_tints_its_own_range_towards_where_it_points() {
    let wheels = [(SHADOWS, 0.3), (MIDTONES, 0.55), (HIGHLIGHTS, 0.85)];
    for (wheel, own) in wheels {
        for hue in [30.0f32, 110.0, 250.0] {
            let (sin, cos) = hue.to_radians().sin_cos();
            let a = graded(|g| g.wheels[wheel].tint = [0.4 * cos, 0.4 * sin]);
            let chroma = wheels.map(|(_, l)| perceived(raw(&a, color(l, 0.0, 0.0))).1);
            let (l, tinted, h) = perceived(raw(&a, color(own, 0.0, 0.0)));
            assert!((l - own).abs() < 0.01 && tinted > 0.01, "{wheel}: {l} {tinted}");
            assert!(turn(hue, h).abs() < 3.0, "{wheel}: {h} instead of {hue}");
            assert!(chroma.iter().enumerate().all(|(i, c)| i == wheel || *c < 0.6 * tinted), "{chroma:?}");
        }
    }
    // The ends have no room for a color.
    let all = graded(|g| g.wheels = [Wheel { tint: [0.6, -0.6], brightness: 0.0 }; 3]);
    for v in [0.0, 1.0] {
        assert!(raw(&all, [v; 3]).iter().all(|c| (c - v).abs() < 1e-3));
    }
}

#[test]
fn brightness_of_a_wheel_moves_black_white_or_neither() {
    let ends = |wheel: usize, brightness| {
        let a = graded(|g| g.wheels[wheel].brightness = brightness);
        [0.0, 0.42, 1.0].map(|v: f32| raw(&a, [v; 3])[0] - v)
    };
    let [black, _, white] = ends(SHADOWS, 100.0);
    assert!((0.05..0.15).contains(&black) && white.abs() < 1e-4, "{black} {white}");
    let [black, _, white] = ends(HIGHLIGHTS, -100.0);
    assert!(black.abs() < 1e-4 && (-0.3..-0.1).contains(&white), "{black} {white}");
    let [black, middle, white] = ends(MIDTONES, 100.0);
    assert!(black.abs() < 1e-4 && white.abs() < 1e-4 && middle > 0.08, "{black} {middle} {white}");
}

#[test]
fn brighter_never_comes_out_darker() {
    let ends = [-100.0, 0.0, 100.0f32];
    let lightness = |a: &Adjust, c: [f32; 3]| to_oklab(raw(a, c).map(decode))[0];
    for s in ends {
        for m in ends {
            for h in ends {
                for tint in [0.0, 0.7] {
                    let a = graded(|g| {
                        for (w, brightness) in g.wheels.iter_mut().zip([s, m, h]) {
                            *w = Wheel { tint: [-tint, tint * h.signum()], brightness };
                        }
                    });
                    let mut last = f32::MIN;
                    for i in 0..=255 {
                        let l = lightness(&a, [i as f32 / 255.0; 3]);
                        assert!(l >= last - 1e-3, "{:?} at {i}: {l} after {last}", a.grade);
                        last = l;
                    }
                }
            }
        }
    }
    // The same color in more light.
    for by in ends {
        let a = graded(|g| g.colors = [Shift { hue: 30.0, saturation: by, brightness: by }; 8]);
        for c in [[0.9, 0.5, 0.3], [0.86, 0.85, 0.8], [0.3, 0.5, 0.9]].map(|c| c.map(decode)) {
            let mut last = f32::MIN;
            for i in 0..=255 {
                let l = lightness(&a, c.map(|v| encode(v * i as f32 / 255.0)));
                assert!(l >= last - 1e-3, "{by} {c:?} at {i}: {l} after {last}");
                last = l;
            }
        }
    }
}

#[test]
fn every_result_fits_into_a_file() {
    let ends = [-1.0, 1.0];
    for n in 0..128u32 {
        let s = |bit: u32| ends[(n >> bit & 1) as usize];
        let mut a = graded(|g| {
            g.colors = [Shift { hue: 100.0 * s(0), saturation: 100.0 * s(1), brightness: 100.0 * s(2) }; 8];
            g.wheels = [3, 4, 5].map(|i| Wheel { tint: [0.7 * s(i), 0.7 * s(6)], brightness: 100.0 * s(i) });
        });
        a.exposure = 2.0 * s(6);
        let ready = a.prepare();
        for i in 0..125 {
            let c = [i % 5, i / 5 % 5, i / 25].map(|i| [0.0, 0.003, 0.2, 0.7, 1.0][i]);
            let out = ready.apply(c);
            assert!(out.iter().all(|v| (0.0..=1.0).contains(v)), "{a:?} {c:?} {out:?}");
        }
    }
}

#[test]
fn what_became_too_bright_can_still_be_brought_back() {
    let mut a = graded(|g| g.wheels[HIGHLIGHTS].brightness = 100.0);
    assert_eq!(a.prepare().apply([0.95; 3]), [1.0; 3]);
    a.tone.curves[0].set(1, 255, 170);
    assert!(a.prepare().apply([0.95; 3])[0] < a.prepare().apply([1.0; 3])[0] - 0.01);
}

#[test]
fn a_picked_color_is_named() {
    for (i, (_, hue)) in COLORS.iter().enumerate() {
        assert_eq!(nearest(color(0.6, 0.08, hue + 5.0)), Some(i));
    }
    assert_eq!(COLORS[nearest([0.85, 0.65, 0.53]).unwrap()].0, "Orange", "skin");
    assert_eq!(COLORS[nearest([0.35, 0.55, 0.8]).unwrap()].0, "Blue", "sky");
    assert_eq!(nearest([0.5; 3]), None);
    assert_eq!(nearest([0.5, 0.501, 0.5]), None);
    assert_eq!(nearest([0.0; 3]), None);
}

#[test]
fn a_moderate_tint_does_not_use_up_a_channel_in_the_dark() {
    for hue in (0..360).step_by(15) {
        let (sin, cos) = (hue as f32).to_radians().sin_cos();
        let a = graded(|g| g.wheels[SHADOWS].tint = [0.5 * cos, 0.5 * sin]);
        for v in [10, 20, 40, 80] {
            let v = v as f32 / 255.0;
            let lowest = raw(&a, [v; 3]).into_iter().fold(1.0, f32::min);
            assert!(lowest > 0.2 * v, "{hue} at {v}: {lowest}");
        }
    }
}
