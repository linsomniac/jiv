mod common;
use common::*;
use jiv::{
    geometry::PxRect,
    recipe::Recipe,
    render::{render, render_region},
    source::{Pixels, Source},
};

fn edited(src: &Source, f: impl FnOnce(&mut Recipe)) -> Vec<[u8; 4]> {
    let mut r = Recipe::new((src.width, src.height));
    f(&mut r);
    render(src, &r).to_rgba8()
}

#[test]
fn shrinking_to_10_percent_then_doubling_equals_a_direct_20_percent() {
    let src = detailed(400, 300);
    let twice = edited(&src, |r| {
        r.geometry.resize(40, 30);
        r.geometry.resize(80, 60);
    });
    let direct = edited(&src, |r| r.geometry.resize(80, 60));
    assert_eq!(twice, direct);
}

#[test]
fn shrinking_to_one_pixel_and_back_restores_every_original_pixel() {
    let src = detailed(64, 48);
    let out = edited(&src, |r| {
        r.geometry.resize(1, 1);
        r.geometry.resize(64, 48);
    });
    let Pixels::U8(original) = &src.pixels else { panic!() };
    assert_eq!(&out, original);
}

#[test]
fn crop_made_while_small_regains_detail_when_enlarged() {
    let src = detailed(400, 300);
    let out = edited(&src, |r| {
        r.geometry.resize(40, 30);
        r.geometry.crop(PxRect::new(10, 5, 20, 10));
        r.geometry.resize(200, 100);
    });
    assert_eq!(out, edited(&src, |r| r.geometry.crop(PxRect::new(100, 50, 200, 100))));
}

#[test]
fn rotation_and_flips() {
    // 0 1 2
    // 3 4 5
    let src = numbered(3, 2);
    let n = |f: fn(&mut Recipe)| numbers(&edited(&src, f));
    assert_eq!(n(|r| r.geometry.rotate_cw()), [3, 0, 4, 1, 5, 2]);
    assert_eq!(n(|r| r.geometry.rotate_ccw()), [2, 5, 1, 4, 0, 3]);
    assert_eq!(n(|r| r.geometry.flip_h()), [2, 1, 0, 5, 4, 3]);
    assert_eq!(n(|r| r.geometry.flip_v()), [3, 4, 5, 0, 1, 2]);
    assert_eq!(
        n(|r| {
            r.geometry.rotate_cw();
            r.geometry.flip_h()
        }),
        [0, 3, 1, 4, 2, 5]
    );
    assert_eq!(
        n(|r| {
            r.geometry.flip_h();
            r.geometry.rotate_cw()
        }),
        [5, 2, 4, 1, 3, 0]
    );
}

#[test]
fn rotation_swaps_output_size_and_four_turns_are_nothing() {
    let mut r = Recipe::new((30, 20));
    let start = r.clone();
    r.geometry.rotate_cw();
    assert_eq!(r.geometry.out, (20, 30));
    for _ in 0..3 {
        r.geometry.rotate_cw();
    }
    assert_eq!(r, start);
}

#[test]
fn crop_selects_what_is_on_screen_whatever_the_orientation() {
    let src = numbered(4, 3);
    for ops in 0..16u32 {
        let setup = |r: &mut Recipe| {
            for _ in 0..ops % 4 {
                r.geometry.rotate_cw();
            }
            if ops & 4 != 0 {
                r.geometry.flip_h();
            }
            if ops & 8 != 0 {
                r.geometry.flip_v();
            }
        };
        let mut before = Recipe::new((4, 3));
        setup(&mut before);
        let w = before.geometry.out.0;
        let full = numbers(&render(&src, &before).to_rgba8());
        let cropped = numbers(&edited(&src, |r| {
            setup(r);
            r.geometry.crop(PxRect::new(1, 0, 2, 3));
        }));
        let expect: Vec<u8> =
            (0..3).flat_map(|y| (1..3).map(move |x| (y * w + x) as usize)).map(|i| full[i]).collect();
        assert_eq!(cropped, expect, "ops {ops}");
    }
}

#[test]
fn uncrop_brings_back_the_whole_picture_but_keeps_other_edits() {
    let mut r = Recipe::new((400, 300));
    r.geometry.crop(PxRect::new(100, 100, 200, 100));
    r.geometry.resize(100, 50);
    r.geometry.rotate_cw();
    assert!(r.geometry.uncrop((400, 300)));
    assert_eq!(r.geometry.out, (150, 200));
    assert!(!r.geometry.uncrop((400, 300)), "nothing left to uncrop");
}

#[test]
fn cropped_away_pixels_never_bleed_into_a_resized_edge() {
    let src = Source::from_rgba8(
        100,
        100,
        (0..10_000).map(|i| if i % 100 < 50 { [0, 0, 0, 255] } else { [255; 4] }).collect(),
    );
    let out = edited(&src, |r| {
        r.geometry.crop(PxRect::new(50, 0, 50, 100));
        r.geometry.resize(13, 26);
    });
    assert!(out.iter().all(|p| *p == [255; 4]));
}

#[test]
fn downscaling_averages_light_not_code_values() {
    // A fine black/white checkerboard reflects half the light, which is sRGB 188 and not 128.
    let src = Source::from_rgba8(
        64,
        64,
        (0..64 * 64).map(|i| if (i % 64 + i / 64) % 2 == 0 { [0, 0, 0, 255] } else { [255; 4] }).collect(),
    );
    let out = edited(&src, |r| r.geometry.resize(8, 8));
    assert!(out[4 * 8 + 4][0].abs_diff(188) <= 2, "{:?}", out[36]);
}

#[test]
fn transparent_pixels_do_not_tint_their_neighbours() {
    let src = Source::from_rgba8(
        40,
        40,
        (0..1600).map(|i| if i % 40 < 21 { [255, 0, 0, 255] } else { [0, 255, 0, 0] }).collect(),
    );
    for p in edited(&src, |r| r.geometry.resize(10, 10)) {
        assert!(p[3] == 0 || (p[0] >= 254 && p[1] <= 1), "{p:?}");
    }
}

#[test]
fn a_visible_region_matches_the_same_part_of_the_full_render() {
    let src = detailed(300, 200);
    let mut r = Recipe::new((300, 200));
    r.geometry.rotate_cw();
    r.geometry.resize(150, 210);
    r.adjust.blur = 4.0;
    r.adjust.sharpen = 1.0;
    r.adjust.contrast = 30.0;
    let full = render(&src, &r).to_rgba8();
    let part = render_region(&src, &r, (150, 210), PxRect::new(30, 40, 50, 60)).to_rgba8();
    let expect: Vec<_> =
        (40..100).flat_map(|y| (30..80).map(move |x| y * 150 + x)).map(|i| full[i]).collect();
    assert!(max_diff(&part, &expect) <= 1);
}

#[test]
fn sixteen_bit_sources_keep_their_precision() {
    let px: Vec<[u16; 4]> = (0..256u16).map(|i| [i * 255 + 3, i, 65535 - i, 65535]).collect();
    let mut src = Source::from_rgba8(16, 16, vec![[0; 4]; 256]);
    src.pixels = Pixels::U16(px.clone());
    assert_eq!(render(&src, &Recipe::new((16, 16))).to_rgba16(), px);
}
