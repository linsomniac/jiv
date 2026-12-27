mod common;
use common::*;
use jiv::{
    adjust::Adjust,
    geometry::PxRect,
    recipe::Recipe,
    render::{render, render_region},
    source::Source,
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

#[test]
fn each_color_control_does_its_job() {
    assert_eq!(one([100, 50, 200, 255], |a| a.brightness = 1.5), [150, 75, 255, 255]);
    assert_eq!(one([64, 128, 192, 255], |a| a.contrast = 0.0), [128, 128, 128, 255]);
    assert_eq!(one([64, 64, 64, 255], |a| a.gamma = 2.0), [128, 128, 128, 255]);
    assert_eq!(one([255, 0, 0, 255], |a| a.saturation = 0.0), [76, 76, 76, 255]);
    assert_eq!(one([255, 0, 0, 255], |a| a.hue = 120.0), [0, 255, 0, 255]);
    assert_eq!(one([255, 0, 0, 255], |a| a.hue = 240.0), [0, 0, 255, 255]);
    assert_eq!(
        one([100, 100, 100, 255], |a| {
            a.red = 0.5;
            a.green = 2.0;
            a.blue = 0.0
        }),
        [50, 200, 0, 255]
    );
}

#[test]
fn adjustments_leave_transparency_alone() {
    assert_eq!(one([100, 100, 100, 128], |a| a.brightness = 2.0), [200, 200, 200, 128]);
}

#[test]
fn darkening_to_black_then_back_loses_nothing() {
    let src = detailed(20, 20);
    let mut r = Recipe::new((20, 20));
    r.adjust.brightness = 0.0;
    r.adjust.brightness = 1.0;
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
