use jiv::{
    geometry::PxRect,
    view::{View, Zoom},
};

fn view(zoom: Zoom) -> View {
    View { zoom, center: (0.5, 0.5) }
}

#[test]
fn fit_shrinks_but_never_enlarges_and_fill_does_both() {
    assert_eq!(view(Zoom::Fit).layout((4000, 3000), (800, 700)).size, (800, 600));
    assert_eq!(view(Zoom::Fit).layout((40, 30), (800, 700)).size, (40, 30));
    assert_eq!(view(Zoom::Fill).layout((40, 30), (800, 700)).size, (800, 600));
    assert_eq!(view(Zoom::Fixed(2.0)).layout((40, 30), (800, 700)).size, (80, 60));
}

#[test]
fn small_pictures_are_centered_on_whole_pixels() {
    assert_eq!(view(Zoom::Fit).layout((41, 30), (100, 100)).origin, (29.0, 35.0));
}

#[test]
fn panning_stops_at_the_edges() {
    let (out, area) = ((1000, 1000), (100, 100));
    let mut v = view(Zoom::Fixed(1.0));
    assert_eq!(v.layout(out, area).origin, (-450.0, -450.0));
    v.pan((10.0, 0.0), out, area);
    assert_eq!(v.layout(out, area).origin, (-440.0, -450.0));
    v.pan((9999.0, -9999.0), out, area);
    assert_eq!(v.layout(out, area).origin, (0.0, -900.0));
    v.pan((-1.0, 1.0), out, area);
    assert_eq!(v.layout(out, area).origin, (-1.0, -899.0), "no dead zone after hitting an edge");
}

#[test]
fn screen_and_image_coordinates_convert_both_ways() {
    let l = view(Zoom::Fixed(0.5)).layout((1000, 800), (100, 100));
    let p = l.to_image((25.0, 75.0));
    assert_eq!(p, (450.0, 450.0));
    assert_eq!(l.to_screen(p), (25.0, 75.0));
}

#[test]
fn zooming_about_the_pointer_keeps_what_is_under_it() {
    let (out, area) = ((1000, 1000), (200, 200));
    let mut v = view(Zoom::Fixed(1.0));
    let before = v.layout(out, area).to_image((50.0, 150.0));
    v.zoom_about(2.0, (50.0, 150.0), out, area);
    let after = v.layout(out, area).to_image((50.0, 150.0));
    assert!((before.0 - after.0).abs() < 1.0 && (before.1 - after.1).abs() < 1.0);
}

#[test]
fn only_the_visible_part_is_rendered() {
    let v = view(Zoom::Fixed(0.5)).layout((8000, 8000), (100, 60)).visible((100, 60));
    assert_eq!((v.size, v.region), ((4000, 4000), PxRect::new(1950, 1970, 100, 60)));
    assert_eq!((v.min, v.max), ((0.0, 0.0), (100.0, 60.0)));
    // Enlarged, whole result pixels are rendered once and magnified.
    let v = view(Zoom::Fixed(8.0)).layout((100, 100), (80, 80)).visible((80, 80));
    assert_eq!((v.size, v.region), ((100, 100), PxRect::new(45, 45, 10, 10)));
}

#[test]
fn side_windows_open_beside_the_picture_but_never_off_the_screen() {
    use egui::{Rect, pos2, vec2};
    let screen = Some(vec2(1920.0, 1080.0));
    let place = |x0: f32, x1: f32, screen| {
        jiv::view::beside(Rect::from_min_max(pos2(x0, 50.0), pos2(x1, 500.0)), screen, 330.0).x
    };
    assert_eq!(place(100.0, 800.0, screen), 810.0);
    assert_eq!(place(20.0, 1900.0, screen), 1580.0, "moved in from the edge");
    assert_eq!(place(1940.0, 3800.0, screen), 3500.0, "the same on a second monitor");
    assert_eq!(place(100.0, 800.0, None), 810.0);
}

#[test]
fn a_growing_window_is_moved_back_onto_its_screen() {
    use egui::{Rect, pos2, vec2};
    let screen = vec2(1920.0, 1080.0);
    let at = |x: f32, y: f32, size| {
        let old = Rect::from_min_size(pos2(x, y), vec2(400.0, 300.0));
        jiv::view::keep_on_screen(old, size, screen)
    };
    assert_eq!(at(100.0, 100.0, vec2(800.0, 600.0)), pos2(100.0, 100.0));
    assert_eq!(at(1400.0, 700.0, vec2(800.0, 600.0)), pos2(1120.0, 480.0));
    assert_eq!(at(3000.0, 50.0, vec2(1900.0, 1000.0)), pos2(1940.0, 50.0), "second monitor");
    assert_eq!(at(10.0, 10.0, vec2(1920.0, 1080.0)), pos2(0.0, 0.0));
}
