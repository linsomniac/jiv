mod common;
use common::*;
use jiv::{
    adjust::{Adjust, Stage},
    geometry::{Geometry, PxRect},
    histogram::{Histogram, sample},
    recipe::Recipe,
    render::render,
    source::{Pixels, Source},
    tone::{Curve, Levels, Pick, Tone},
};

const ALL: usize = 0;
const RED: usize = 1;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1.5 / 255.0
}
fn at(v: u8) -> f32 {
    f32::from(v) / 255.0
}
fn hist(px: &[[u8; 3]], a: &Adjust, stage: Stage) -> Histogram {
    let px: Vec<[f32; 3]> = px.iter().map(|p| p.map(at)).collect();
    Histogram::new(&px, &a.prepare(), stage)
}

#[test]
fn default_levels_and_curves_change_nothing_at_all() {
    let src = detailed(40, 30);
    let mut r = Recipe::new(src.size());
    r.adjust.tone = Tone::default();
    let Pixels::U8(original) = &src.pixels else { panic!() };
    assert_eq!(&render(&src, &r).to_rgba8(), original);
    for i in 0..=1000 {
        let v = i as f32 / 1000.0;
        assert!((Levels::default().apply(v) - v).abs() < 1e-6);
        assert!((Curve::default().spline().at(v) - v).abs() < 1e-6);
    }
}

#[test]
fn levels_stretch_the_input_and_limit_the_output() {
    let l = Levels { in_black: 50, in_white: 200, out_black: 20, out_white: 220, gamma: 1.0 };
    for (v, expect) in [(0, 20), (50, 20), (125, 120), (200, 220), (255, 220)] {
        assert!(close(l.apply(at(v)), at(expect)), "{v}");
    }
    // Swapped outputs make a negative.
    let negative = Levels { out_black: 255, out_white: 0, ..Levels::default() };
    assert!(close(negative.apply(at(40)), at(215)));
}

#[test]
fn the_middle_marker_is_what_becomes_half() {
    for x in [60.0, 100.0, 180.0] {
        let mut l = Levels { in_black: 20, in_white: 220, ..Levels::default() };
        l.set_mid(x);
        assert!((l.mid() - x).abs() < 0.01);
        assert!((l.apply(x / 255.0) - 0.5).abs() < 0.001);
    }
    let mut l = Levels::default();
    l.set_mid(-50.0);
    assert!((0.1..=10.0).contains(&l.gamma));
}

#[test]
fn a_curve_goes_through_its_points_without_wiggles() {
    let mut c = Curve::default();
    c.add(100, 200).unwrap();
    c.add(110, 201).unwrap();
    let s = c.spline();
    for &(x, y) in c.points() {
        assert!(close(s.at(at(x)), at(y)));
    }
    let mut last = 0.0;
    for i in 0..=2550 {
        let y = s.at(i as f32 / 2550.0);
        assert!(y >= last - 1e-6, "rising points give a rising curve");
        last = y;
    }
}

#[test]
fn curve_points_stay_in_order_and_the_ends_stay_put() {
    let mut c = Curve::default();
    let i = c.add(128, 60).unwrap();
    assert_eq!(c.add(129, 80), None, "too close to another point");
    c.set(i, 255, 90);
    assert_eq!(c.points()[i], (254, 90));
    c.set(0, 40, 30);
    assert_eq!(c.points()[0], (0, 30));
    assert!(!c.remove(0) && c.remove(i));
    assert_eq!(c.points(), [(0, 30), (255, 255)]);
    for x in (10..=240).step_by(10) {
        c.add(x, 5);
    }
    assert_eq!(c.points().len(), 16);
}

#[test]
fn sixteen_bit_pictures_keep_their_fine_steps_through_levels_and_curves() {
    // 1000 steps within what are only 4 steps of an 8-bit picture.
    let px = (0..1000).map(|i| [25_700 + i, 25_700 + i, 25_700 + i, 65_535]).collect();
    let src = Source { pixels: Pixels::U16(px), ..Source::from_rgba8(1000, 1, vec![[0, 0, 0, 255]; 1000]) };
    let mut r = Recipe::new(src.size());
    r.adjust.tone.levels[ALL] = Levels { in_black: 100, in_white: 104, ..Levels::default() };
    r.adjust.tone.curves[ALL].add(128, 140).unwrap();
    let out: std::collections::HashSet<u16> = render(&src, &r).to_rgba16().iter().map(|p| p[0]).collect();
    assert!(out.len() > 900, "{}", out.len());
}

#[test]
fn channels_are_adjusted_on_their_own_after_the_common_step() {
    let mut a = Adjust::default();
    a.tone.levels[ALL] = Levels { out_white: 100, ..Levels::default() };
    a.tone.levels[RED] = Levels { in_white: 100, ..Levels::default() };
    let c = a.prepare().apply([1.0, 1.0, 1.0]);
    assert!(close(c[0], 1.0) && close(c[1], at(100)) && close(c[2], at(100)), "{c:?}");
}

#[test]
fn auto_levels_use_the_whole_range_but_ignore_a_few_stray_pixels() {
    let mut px = vec![[60, 80, 100]; 500];
    px.extend(vec![[160, 180, 200]; 500]);
    px.extend([[0, 0, 0], [255, 255, 255]]);
    let mut a = Adjust::default();
    a.tone.auto_levels(&hist(&px, &a, Stage::ChannelLevels));
    let [_, r, g, b] = a.tone.levels;
    assert_eq!((r.in_black, r.in_white), (60, 160));
    assert_eq!((g.in_black, g.in_white, b.in_black, b.in_white), (80, 180, 100, 200));

    let mut plain = Tone::default();
    plain.auto_levels(&hist(&[[90, 90, 90]; 10], &Adjust::default(), Stage::ChannelLevels));
    assert_eq!(plain, Tone::default(), "one color has no range to stretch");
}

#[test]
fn equalizing_spreads_crowded_tones() {
    let px: Vec<[u8; 3]> = (0..1000).map(|i| [100 + (i % 32) as u8; 3]).collect();
    let mut a = Adjust::default();
    a.tone.equalize(&hist(&px, &a, Stage::Curves));
    let ready = a.prepare();
    let range = ready.apply([at(131); 3])[0] - ready.apply([at(100); 3])[0];
    assert!(range > 0.8, "{range}");
}

#[test]
fn picking_a_gray_point_removes_the_tint() {
    let sample = [at(150), at(120), at(90)];
    let mut a = Adjust::default();
    // Also with levels already set, which pxv ignored.
    a.tone.levels[RED].in_white = 200;
    a.tone.pick(Pick::Gray, sample);
    let c = a.prepare().apply(sample);
    assert!((c[0] - c[1]).abs() < 0.002 && (c[1] - c[2]).abs() < 0.002, "{c:?}");
}

#[test]
fn picking_black_and_white_points() {
    let mut a = Adjust::default();
    a.tone.pick(Pick::Black, [at(20), at(30), at(40)]);
    a.tone.pick(Pick::White, [at(220), at(230), at(240)]);
    let ready = a.prepare();
    assert_eq!(ready.apply([at(20), at(30), at(40)]), [0.0; 3]);
    assert_eq!(ready.apply([at(220), at(230), at(240)]), [1.0; 3]);
}

#[test]
fn the_histogram_shows_what_enters_each_step() {
    let mut a = Adjust { brightness: 0.5, ..Adjust::default() };
    a.tone.levels[ALL] = Levels { out_black: 200, out_white: 200, ..Levels::default() };
    let px = [[100, 100, 100]; 7];
    let top = |s: Stage| hist(&px, &a, s).rgb[0].iter().position(|&n| n == 7);
    assert_eq!(top(Stage::Levels), Some(50));
    assert_eq!(top(Stage::ChannelLevels), Some(200));
    assert_eq!(top(Stage::Done), Some(200));
}

#[test]
fn clipping_counts_pixels_with_any_channel_at_the_end() {
    let px = [[0, 90, 90], [90, 0, 90], [255, 90, 90], [90, 90, 90]];
    let h = hist(&px, &Adjust::default(), Stage::Done);
    assert_eq!(h.clipped(), (50.0, 25.0));
}

#[test]
fn the_histogram_is_of_the_visible_part_only() {
    // Left half black, right half white; a corner of the white is transparent red.
    let px = (0..100 * 100u32).map(|i| match (i % 100, i / 100) {
        (90.., 90..) => [255, 0, 0, 0],
        (0..50, _) => [0, 0, 0, 255],
        _ => [255, 255, 255, 255],
    });
    let src = Source::from_rgba8(100, 100, px.collect());
    let mut g = Geometry::new(100, 100);
    let count = |g: &Geometry| Histogram::new(&sample(&src, g), &Adjust::default().prepare(), Stage::Done);
    let h = count(&g);
    assert_eq!((h.lum[0], h.lum[255], h.rgb[1][0]), (5000, 4900, 5000));
    g.crop(PxRect::new(50, 0, 50, 50));
    assert_eq!((count(&g).lum[0], count(&g).lum[255]), (0, 2500));
}
