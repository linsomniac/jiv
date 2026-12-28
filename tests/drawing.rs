mod common;
use common::*;
use jiv::{
    geometry::PxRect,
    recipe::Recipe,
    render::{render, render_region},
    save::{SaveOptions, save},
    shapes::{Kind, Shape, hit},
    source::Source,
};
use std::sync::Arc;

const RED: [u8; 4] = [255, 0, 0, 255];
const WHITE: [u8; 4] = [255; 4];

fn white(w: u32, h: u32) -> Source {
    Source::from_rgba8(w, h, vec![WHITE; (w * h) as usize])
}

fn shape(r: &Recipe, kind: Kind, points: &[(f64, f64)]) -> Shape {
    Shape {
        kind,
        points: points.to_vec(),
        color: [255, 0, 0],
        width: 4.0,
        opacity: 1.0,
        fill: false,
        text: String::new(),
        drawn_on: r.geometry,
    }
}

fn with(src: &Source, f: impl FnOnce(&mut Recipe)) -> Recipe {
    let mut r = Recipe::new(src.size());
    f(&mut r);
    r
}

/// Average difference per channel; antialiasing may differ a little between two ways to draw.
fn mean_diff(a: &[[u8; 4]], b: &[[u8; 4]]) -> f64 {
    assert_eq!(a.len(), b.len());
    let sum: u64 =
        a.iter().zip(b).flat_map(|(a, b)| (0..4).map(move |i| u64::from(a[i].abs_diff(b[i])))).sum();
    sum as f64 / (a.len() * 4) as f64
}

/// One of everything, off center so that every rotation looks different.
fn one_of_each(r: &mut Recipe) {
    let far = [(20.0, 15.0), (90.0, 40.0)];
    let kinds = [Kind::Freehand, Kind::Line, Kind::Arrow, Kind::Rect, Kind::Ellipse, Kind::Highlight];
    for (i, kind) in kinds.into_iter().enumerate() {
        let points = far.map(|(x, y)| (x, y + i as f64 * 9.0));
        r.shapes.push(Arc::new(shape(r, kind, &points)));
    }
    let text = Shape { text: "Fig".into(), width: 3.0, ..shape(r, Kind::Text, &[(120.0, 60.0)]) };
    r.shapes.push(Arc::new(text));
}

#[test]
fn a_filled_rectangle_covers_exactly_its_pixels() {
    let src = white(20, 10);
    let r = with(&src, |r| {
        r.shapes.push(Arc::new(Shape { fill: true, ..shape(r, Kind::Rect, &[(12.0, 7.0), (5.0, 2.0)]) }));
    });
    let out = render(&src, &r).to_rgba8();
    for (i, px) in out.iter().enumerate() {
        let (x, y) = (i % 20, i / 20);
        let inside = (5..12).contains(&x) && (2..7).contains(&y);
        assert_eq!(*px, if inside { RED } else { WHITE }, "{x},{y}");
    }
}

#[test]
fn a_shape_drawn_on_a_shrunken_picture_is_sharp_after_enlarging() {
    let src = white(400, 300);
    let small = with(&src, |r| {
        r.geometry.resize(40, 30);
        r.shapes.push(Arc::new(shape(r, Kind::Line, &[(10.0, 5.0), (30.0, 25.0)])));
        r.geometry.resize(400, 300);
    });
    let direct = with(&src, |r| {
        let line = shape(r, Kind::Line, &[(100.0, 50.0), (300.0, 250.0)]);
        r.shapes.push(Arc::new(Shape { width: 40.0, ..line }));
    });
    let (small, direct) = (render(&src, &small).to_rgba8(), render(&src, &direct).to_rgba8());
    assert!(mean_diff(&small, &direct) < 0.01);
}

#[test]
fn shapes_turn_and_flip_with_the_picture() {
    let src = white(200, 100);
    let plain = render(&src, &with(&src, one_of_each)).to_rgba8();
    let at = |x: usize, y: usize| plain[y * 200 + x];
    let flipped = with(&src, |r| {
        one_of_each(r);
        r.geometry.flip_h();
    });
    let expect: Vec<_> = (0..200 * 100).map(|i| at(199 - i % 200, i / 200)).collect();
    assert!(mean_diff(&render(&src, &flipped).to_rgba8(), &expect) < 0.3);
    let turned = with(&src, |r| {
        one_of_each(r);
        r.geometry.rotate_cw();
    });
    let expect: Vec<_> = (0..200 * 100).map(|i| at(i / 100, 99 - i % 100)).collect();
    assert!(mean_diff(&render(&src, &turned).to_rgba8(), &expect) < 0.3);
}

#[test]
fn text_is_upright_on_the_view_it_was_typed_on() {
    let src = white(100, 200);
    let direct = with(&white(200, 100), one_of_each);
    let on_turned = with(&src, |r| {
        r.geometry.rotate_cw();
        one_of_each(r);
    });
    let expect = render(&white(200, 100), &direct).to_rgba8();
    assert!(mean_diff(&render(&src, &on_turned).to_rgba8(), &expect) < 0.05);
}

#[test]
fn cropping_and_showing_a_part_agree_with_the_whole() {
    let src = detailed(200, 100);
    let whole = with(&src, one_of_each);
    let all = render(&src, &whole).to_rgba8();
    let part = PxRect::new(30, 20, 120, 70);
    let expect: Vec<_> = (0..120 * 70).map(|i| all[(20 + i / 120) * 200 + 30 + i % 120]).collect();
    let region = render_region(&src, &whole, (200, 100), part);
    // Curved edges are cut into pieces a little differently, in a few pixels.
    let same = |a: &[[u8; 4]]| max_diff(a, &expect) <= 20 && mean_diff(a, &expect) < 0.01;
    assert!(same(&region.to_rgba8()));
    let cropped = with(&src, |r| {
        one_of_each(r);
        r.geometry.crop(part);
    });
    assert!(same(&render(&src, &cropped).to_rgba8()));
}

#[test]
fn drawings_lie_over_the_color_adjustments() {
    let src = white(20, 20);
    let r = with(&src, |r| {
        r.adjust.exposure = -40.0;
        let half = Shape { fill: true, opacity: 0.5, ..shape(r, Kind::Rect, &[(0.0, 0.0), (10.0, 20.0)]) };
        r.shapes.push(Arc::new(half));
    });
    let out = render(&src, &r).to_rgba8();
    assert_eq!((out[5], out[15]), ([128, 0, 0, 255], [0, 0, 0, 255]));
}

#[test]
fn drawing_on_transparency() {
    let src = Source::from_rgba8(20, 20, vec![[0, 0, 0, 0]; 400]);
    let r = with(&src, |r| {
        let half = Shape { fill: true, opacity: 0.5, ..shape(r, Kind::Rect, &[(0.0, 0.0), (10.0, 20.0)]) };
        r.shapes.push(Arc::new(half));
    });
    let out = render(&src, &r).to_rgba8();
    assert_eq!((out[5], out[15]), ([255, 0, 0, 128], [0, 0, 0, 0]));
}

#[test]
fn a_highlighter_stroke_lets_the_picture_through_evenly() {
    let src = white(100, 100);
    // Crosses itself: the crossing must not be darker.
    let cross = [(10.0, 50.0), (90.0, 50.0), (50.0, 10.0), (50.0, 90.0)];
    let r = with(&src, |r| r.shapes.push(Arc::new(shape(r, Kind::Highlight, &cross))));
    let out = render(&src, &r).to_rgba8();
    let (once, twice) = (out[50 * 100 + 25], out[50 * 100 + 50]);
    assert_eq!(once, twice);
    assert!(once[0] == 255 && (100..220).contains(&once[1]), "{once:?}");
}

#[test]
fn an_arrow_ends_at_its_tip() {
    let src = white(100, 40);
    let r = with(&src, |r| r.shapes.push(Arc::new(shape(r, Kind::Arrow, &[(10.0, 20.0), (80.0, 20.0)]))));
    let out = render(&src, &r).to_rgba8();
    let inked = |x: usize| (0..40).filter(|y| out[y * 100 + x] != WHITE).count();
    assert!(inked(78) > 0 && inked(80) == 0, "the tip is where the drag ended");
    assert!(inked(70) > inked(40) && inked(70) > inked(77), "a head that tapers");
}

#[test]
fn shapes_are_found_where_they_are_seen() {
    let mut r = Recipe::new((200, 200));
    let hollow = shape(&r, Kind::Rect, &[(20.0, 20.0), (100.0, 100.0)]);
    let filled = Shape { fill: true, ..shape(&r, Kind::Ellipse, &[(110.0, 110.0), (190.0, 190.0)]) };
    let text = Shape { text: "Hello".into(), ..shape(&r, Kind::Text, &[(20.0, 120.0)]) };
    r.shapes = vec![Arc::new(hollow), Arc::new(filled), Arc::new(text)];
    let at = |r: &Recipe, x, y| hit(&r.shapes, &r.geometry, (x, y), 5.0);
    assert_eq!(at(&r, 60.0, 23.0), Some(0));
    assert_eq!(at(&r, 60.0, 60.0), None, "inside an outline is not on it");
    assert_eq!(at(&r, 150.0, 150.0), Some(1));
    assert_eq!(at(&r, 112.0, 112.0), None, "the corner of an ellipse is empty");
    assert_eq!(at(&r, 60.0, 140.0), Some(2), "between letters counts too");
    r.geometry.rotate_cw();
    assert_eq!(at(&r, 177.0, 60.0), Some(0));
    r.geometry.resize(400, 400);
    assert_eq!(at(&r, 354.0, 120.0), Some(0));
    r.shapes.push(r.shapes[1].clone());
    assert_eq!(at(&r, 100.0, 300.0), Some(3), "the topmost of two");
}

#[test]
fn a_shape_moves_by_what_is_seen_also_after_turning_and_resizing() {
    let src = white(100, 100);
    let mut r = with(&src, |r| {
        r.shapes.push(Arc::new(Shape { fill: true, ..shape(r, Kind::Rect, &[(10.0, 10.0), (30.0, 20.0)]) }));
        r.geometry.rotate_cw();
        r.geometry.resize(200, 200);
    });
    let left_top = |r: &Recipe| {
        let out = render(&src, r).to_rgba8();
        let i = out.iter().position(|p| *p == RED).unwrap();
        (i % 200, i / 200)
    };
    let (x, y) = left_top(&r);
    r.shapes[0] = Arc::new(r.shapes[0].moved((12.0, 30.0), &r.geometry));
    assert_eq!(left_top(&r), (x + 12, y + 30));
}

#[test]
fn accents_and_other_alphabets_have_letters() {
    let r = Recipe::new((400, 100));
    let ink = |text: &str| {
        let src = white(400, 100);
        let mut r = r.clone();
        r.shapes.push(Arc::new(Shape { text: text.into(), ..shape(&r, Kind::Text, &[(5.0, 5.0)]) }));
        render(&src, &r).to_rgba8()
    };
    assert_ne!(ink("e"), ink("é"));
    assert_ne!(ink("Ж"), ink("Ω"));
    assert_ne!(ink("☎"), ink("♥"));
    assert_eq!(ink(" "), render(&white(400, 100), &r).to_rgba8());
}

#[test]
fn a_red_arrow_on_a_gray_picture_is_saved_in_red() {
    let d = tempfile::TempDir::new().unwrap();
    let mut src = white(100, 40);
    src.is_gray = true;
    let r = with(&src, |r| r.shapes.push(Arc::new(shape(r, Kind::Arrow, &[(10.0, 20.0), (80.0, 20.0)]))));
    for name in ["a.png", "a.tif", "a.webp"] {
        let path = d.path().join(name);
        save(&src, &r, &SaveOptions::new(&path)).unwrap();
        assert_eq!(image::open(&path).unwrap().to_rgba8().get_pixel(40, 20).0, RED, "{name}");
    }
}
