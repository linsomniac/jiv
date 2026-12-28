//! Drives the real application with real input events, without a window.
use egui::{Event, Key, Modifiers, ViewportCommand, ViewportId};
use egui_kittest::{Harness, kittest::Queryable};
mod common;
use jiv::{
    app::Jiv,
    commands::bindings,
    geometry::PxRect,
    metadata::{Field, Info},
    shapes::Kind,
    tone::Curve,
};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tempfile::TempDir;

type H = Harness<'static, Jiv>;

fn picture(d: &TempDir, name: &str, w: u32, h: u32) -> PathBuf {
    let p = d.path().join(name);
    image::RgbImage::from_fn(w, h, |x, y| image::Rgb([x as u8, y as u8, (x ^ y) as u8])).save(&p).unwrap();
    p
}

fn start(files: &[PathBuf]) -> H {
    let files = files.to_vec();
    let mut h = Harness::builder()
        .with_step_dt(1.0 / 60.0)
        .with_size([800.0, 600.0])
        .build_eframe(move |cc| Jiv::new(&cc.egui_ctx, files));
    settle(&mut h);
    h
}

/// Run until loading and saving are finished.
fn settle(h: &mut H) {
    for _ in 0..2000 {
        h.step();
        h.step();
        if !h.state().is_busy() {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("still busy");
}

fn text(h: &mut H, s: &str) {
    h.event(Event::Text(s.into()));
    settle(h);
}
fn keys(h: &mut H, s: &str) {
    for c in s.chars() {
        text(h, &c.to_string());
    }
}
fn key(h: &mut H, k: Key) {
    h.key_press(k);
    settle(h);
}
fn ctrl(h: &mut H, k: Key) {
    h.key_press_modifiers(Modifiers::COMMAND, k);
    settle(h);
}
fn out(h: &H) -> (u32, u32) {
    h.state().recipe().unwrap().geometry.out
}
fn name(h: &H) -> String {
    h.state().shown_path().unwrap().file_name().unwrap().to_str().unwrap().into()
}
fn size(p: &Path) -> (u32, u32) {
    image::image_dimensions(p).unwrap()
}
fn closing(h: &H) -> bool {
    h.output()
        .viewport_output
        .get(&ViewportId::ROOT)
        .is_some_and(|v| v.commands.contains(&ViewportCommand::Close))
}

#[test]
fn a_4k_picture_on_a_small_screen_saves_as_4k() {
    let d = TempDir::new().unwrap();
    let mut h = start(&[picture(&d, "a.png", 3840, 2160)]);
    assert_eq!(h.state().layout().unwrap().size, (800, 450));
    keys(&mut h, "<,");
    ctrl(&mut h, Key::S);
    text(&mut h, "copy");
    key(&mut h, Key::Enter);
    assert_eq!(size(&d.path().join("copy.png")), (3840, 2160));
}

#[test]
fn match_screen_resolution_saves_what_is_displayed() {
    let d = TempDir::new().unwrap();
    let mut h = start(&[picture(&d, "a.png", 3840, 2160)]);
    ctrl(&mut h, Key::S);
    text(&mut h, "copy");
    ctrl(&mut h, Key::M);
    key(&mut h, Key::Enter);
    assert_eq!(size(&d.path().join("copy.png")), (800, 450));
}

#[test]
fn resizing_by_typing_and_undoing_it() {
    let d = TempDir::new().unwrap();
    let mut h = start(&[picture(&d, "a.png", 400, 300)]);
    for (typed, expect) in [("10%", (40, 30)), ("200%", (80, 60))] {
        text(&mut h, "r");
        text(&mut h, typed);
        key(&mut h, Key::Enter);
        assert_eq!(out(&h), expect);
    }
    keys(&mut h, "uu");
    assert_eq!(out(&h), (400, 300));
    ctrl(&mut h, Key::Y);
    assert_eq!(out(&h), (40, 30));
}

#[test]
fn zoom_keys_change_the_view_and_nothing_else() {
    let d = TempDir::new().unwrap();
    let mut h = start(&[picture(&d, "a.png", 400, 300)]);
    let before = h.state().recipe();
    let mut scale = |k: &str| {
        keys(&mut h, k);
        (h.state().layout().unwrap().scale, h.state().recipe() == before)
    };
    assert_eq!(scale(">"), (2.0, true));
    assert_eq!(scale("n"), (1.0, true));
    assert_eq!(scale("<"), (0.5, true));
    assert_eq!(scale("M"), (2.0, true));
    let (s, same) = scale("n.");
    assert!((s - 1.1).abs() < 1e-9 && same);
}

#[test]
fn edits_are_remembered_while_moving_between_pictures() {
    let d = TempDir::new().unwrap();
    let mut h = start(&[picture(&d, "a.png", 40, 30), picture(&d, "b.png", 50, 20)]);
    keys(&mut h, "t");
    key(&mut h, Key::Space);
    assert_eq!((name(&h).as_str(), out(&h)), ("b.png", (50, 20)));
    key(&mut h, Key::ArrowRight);
    assert_eq!((name(&h).as_str(), out(&h)), ("a.png", (30, 40)));
    key(&mut h, Key::Backspace);
    assert_eq!(name(&h), "b.png");
}

#[test]
fn a_damaged_file_does_not_block_the_way() {
    let d = TempDir::new().unwrap();
    let bad = d.path().join("b.png");
    std::fs::write(&bad, "junk").unwrap();
    let mut h = start(&[picture(&d, "a.png", 40, 30), bad, picture(&d, "c.png", 50, 20)]);
    key(&mut h, Key::Space);
    assert_eq!(h.state().shown_path(), None);
    key(&mut h, Key::Space);
    assert_eq!(name(&h), "c.png");
}

#[test]
fn overwriting_asks_first_and_then_the_file_is_the_new_original() {
    let d = TempDir::new().unwrap();
    let a = picture(&d, "a.png", 40, 30);
    let mut h = start(std::slice::from_ref(&a));
    keys(&mut h, "t");
    ctrl(&mut h, Key::S);
    key(&mut h, Key::Enter);
    assert_eq!(size(&a), (40, 30), "one Enter must not overwrite");
    key(&mut h, Key::Enter);
    assert_eq!(size(&a), (30, 40));
    assert_eq!(h.state().recipe().unwrap(), jiv::recipe::Recipe::new((30, 40)));
    keys(&mut h, "u");
    assert_eq!(out(&h), (30, 40));
}

#[test]
fn quitting_with_unsaved_edits_takes_a_second_q() {
    let d = TempDir::new().unwrap();
    let mut h = start(&[picture(&d, "a.png", 40, 30)]);
    keys(&mut h, "t");
    h.event(Event::Text("q".into()));
    h.step();
    assert!(!closing(&h));
    h.event(Event::Text("q".into()));
    h.step();
    assert!(closing(&h));

    let mut h = start(&[picture(&d, "a.png", 40, 30)]);
    h.event(Event::Text("q".into()));
    h.step();
    assert!(closing(&h), "nothing to lose, so no question");
}

#[test]
fn cropping_with_the_keyboard_alone() {
    let d = TempDir::new().unwrap();
    let mut h = start(&[picture(&d, "a.png", 400, 300)]);
    keys(&mut h, "S");
    assert_eq!(h.state().selection(), Some(PxRect::new(40, 30, 320, 240)));
    key(&mut h, Key::ArrowRight);
    h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowUp);
    settle(&mut h);
    ctrl(&mut h, Key::ArrowUp);
    assert_eq!(h.state().selection(), Some(PxRect::new(41, 20, 320, 239)));
    keys(&mut h, "c");
    assert_eq!((out(&h), h.state().selection()), ((320, 239), None));
}

#[test]
fn dragging_selects_in_picture_pixels() {
    let d = TempDir::new().unwrap();
    // Shown at 800x450, so 2 picture pixels per screen pixel, starting 75 down.
    let mut h = start(&[picture(&d, "a.png", 1600, 900)]);
    h.drag_at(egui::pos2(100.0, 175.0));
    h.step();
    h.hover_at(egui::pos2(200.0, 200.0));
    h.step();
    h.drop_at(egui::pos2(300.0, 275.0));
    settle(&mut h);
    assert_eq!(h.state().selection(), Some(PxRect::new(200, 200, 400, 200)));
    key(&mut h, Key::Escape);
    assert_eq!(h.state().selection(), None);
}

#[test]
fn keys_typed_into_a_prompt_are_not_commands() {
    let d = TempDir::new().unwrap();
    let mut h = start(&[picture(&d, "a.png", 40, 30)]);
    let before = h.state().recipe();
    keys(&mut h, "rtTh");
    key(&mut h, Key::Escape);
    assert_eq!(h.state().recipe(), before);
    keys(&mut h, "t");
    assert_eq!(out(&h), (30, 40), "commands work again after Escape");
}

#[test]
fn a_pasted_image_can_be_edited_and_saved() {
    let d = TempDir::new().unwrap();
    let mut h = start(&[]);
    h.event(Event::PasteImage(std::sync::Arc::new(egui::ColorImage::filled([20, 10], egui::Color32::RED))));
    settle(&mut h);
    keys(&mut h, "t");
    ctrl(&mut h, Key::S);
    let target = d.path().join("pasted.png");
    ctrl(&mut h, Key::A);
    text(&mut h, target.to_str().unwrap());
    key(&mut h, Key::Enter);
    assert_eq!(size(&target), (10, 20));
}

#[test]
fn the_browser_opens_the_chosen_picture() {
    let d = TempDir::new().unwrap();
    let mut h = start(&[picture(&d, "a.png", 40, 30), picture(&d, "b.png", 50, 20)]);
    keys(&mut h, "V");
    key(&mut h, Key::ArrowRight);
    key(&mut h, Key::Enter);
    assert_eq!(name(&h), "b.png");
    keys(&mut h, "t");
    assert_eq!(out(&h), (20, 50), "back in the picture view");
}

#[test]
fn every_panel_can_be_shown() {
    let d = TempDir::new().unwrap();
    let mut h = start(&[picture(&d, "a.png", 40, 30)]);
    for k in ["?", "e", "i", "b", "V"] {
        keys(&mut h, k);
        key(&mut h, Key::Escape);
    }
    assert_eq!(name(&h), "a.png");
}

#[test]
fn no_key_is_bound_twice() {
    let all: Vec<_> = bindings().flat_map(|b| b.keys).collect();
    assert!(all.len() > 20);
    for (i, k) in all.iter().enumerate() {
        assert!(!all[..i].contains(k), "{k:?}");
    }
}

#[test]
fn escape_closes_the_context_menu_before_anything_else() {
    let d = TempDir::new().unwrap();
    let mut h = start(&[picture(&d, "a.png", 400, 300)]);
    keys(&mut h, "S");
    let pos = egui::pos2(400.0, 300.0);
    h.hover_at(pos);
    for pressed in [true, false] {
        let (button, modifiers) = (egui::PointerButton::Secondary, Modifiers::NONE);
        h.event(Event::PointerButton { pos, button, pressed, modifiers });
        h.step();
    }
    h.step();
    assert!(h.ctx.any_popup_open());
    key(&mut h, Key::Escape);
    assert!(!h.ctx.any_popup_open(), "menu closed");
    assert!(h.state().selection().is_some(), "selection untouched");
}

/// Let `time` pass, drawing frames as a real window would.
fn wait(h: &mut H, time: Duration) {
    let end = std::time::Instant::now() + time;
    while std::time::Instant::now() < end {
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    settle(h);
}

#[test]
fn b_opens_the_browser_as_in_pxv() {
    let d = TempDir::new().unwrap();
    let mut h = start(&[picture(&d, "a.png", 40, 30), picture(&d, "b.png", 50, 20)]);
    keys(&mut h, "b");
    key(&mut h, Key::ArrowRight);
    key(&mut h, Key::Enter);
    assert_eq!(name(&h), "b.png");
}

#[test]
fn the_slideshow_moves_on_by_itself_until_escape() {
    let d = TempDir::new().unwrap();
    let mut h = start(&[picture(&d, "a.png", 40, 30), picture(&d, "b.png", 50, 20)]);
    h.state_mut().set_slideshow_interval(Duration::from_millis(300));
    keys(&mut h, "s");
    assert!(h.state().slideshow_running());
    assert_eq!(name(&h), "a.png", "the first picture gets its full time");
    wait(&mut h, Duration::from_millis(400));
    assert_eq!(name(&h), "b.png");
    key(&mut h, Key::Escape);
    assert!(!h.state().slideshow_running());
    let stopped_at = name(&h);
    wait(&mut h, Duration::from_millis(500));
    assert_eq!(name(&h), stopped_at);
}

#[test]
fn a_prompt_holds_the_slideshow() {
    let d = TempDir::new().unwrap();
    let mut h = start(&[picture(&d, "a.png", 40, 30), picture(&d, "b.png", 50, 20)]);
    h.state_mut().set_slideshow_interval(Duration::from_millis(200));
    keys(&mut h, "sr");
    wait(&mut h, Duration::from_millis(400));
    assert_eq!(name(&h), "a.png");
}

#[test]
fn plus_and_minus_change_the_slideshow_interval_down_to_a_second() {
    let d = TempDir::new().unwrap();
    let mut h = start(&[picture(&d, "a.png", 40, 30), picture(&d, "b.png", 50, 20)]);
    let seconds = |h: &H| h.state().slideshow_interval().as_secs();
    assert_eq!(seconds(&h), 4);
    keys(&mut h, "+");
    assert_eq!(seconds(&h), 5);
    keys(&mut h, "------");
    assert_eq!(seconds(&h), 1);
}

#[test]
fn a_slideshow_of_one_picture_does_not_start() {
    let d = TempDir::new().unwrap();
    let mut h = start(&[picture(&d, "a.png", 40, 30)]);
    keys(&mut h, "s");
    assert!(!h.state().slideshow_running());
}

fn press(h: &mut H, label: &str) {
    h.get_by_label(label).click();
    settle(h);
}
fn click_at(h: &mut H, pos: egui::Pos2) {
    h.hover_at(pos);
    for pressed in [true, false] {
        let (button, modifiers) = (egui::PointerButton::Primary, Modifiers::NONE);
        h.event(Event::PointerButton { pos, button, pressed, modifiers });
        h.step();
    }
    settle(h);
}
fn hold(h: &mut H, pos: egui::Pos2, pressed: bool) {
    h.hover_at(pos);
    h.step();
    let (button, modifiers) = (egui::PointerButton::Primary, Modifiers::NONE);
    h.event(Event::PointerButton { pos, button, pressed, modifiers });
    h.step();
    h.step();
}

/// A dull, reddish picture with the color window open on one of its tabs.
fn tone_tab(d: &TempDir, tab: &str) -> H {
    let p = d.path().join("dull.png");
    let color = |x: u32, _| image::Rgb([90 + (x / 16) as u8, 60 + (x / 16) as u8, 60 + (x / 16) as u8]);
    image::RgbImage::from_fn(1600, 1200, color).save(&p).unwrap();
    let mut h = start(&[p]);
    keys(&mut h, "e");
    press(&mut h, tab);
    h
}

#[test]
fn auto_levels_are_one_undo_step() {
    let d = TempDir::new().unwrap();
    let mut h = tone_tab(&d, "Levels");
    press(&mut h, "Auto");
    let levels = h.state().recipe().unwrap().adjust.tone.levels;
    assert!((85..95).contains(&levels[1].in_black) && (185..192).contains(&levels[1].in_white), "{levels:?}");
    assert!((55..65).contains(&levels[2].in_black), "{levels:?}");
    keys(&mut h, "u");
    assert!(h.state().recipe().unwrap().adjust.is_identity());
}

#[test]
fn the_gray_eyedropper_takes_one_click_on_the_picture() {
    let d = TempDir::new().unwrap();
    let mut h = tone_tab(&d, "Levels");
    press(&mut h, "Gray");
    let on_picture = egui::pos2(790.0, 590.0);
    click_at(&mut h, on_picture);
    let gamma = h.state().recipe().unwrap().adjust.tone.levels.map(|l| l.gamma);
    assert!(gamma[1] < 1.0 && gamma[2] > 1.0, "{gamma:?}");
    keys(&mut h, "S");
    click_at(&mut h, on_picture);
    assert_eq!(h.state().selection(), None, "the next click is an ordinary one again");
    assert_eq!(h.state().recipe().unwrap().adjust.tone.levels.map(|l| l.gamma), gamma);
}

#[test]
fn auto_light_is_one_undo_step_and_keeps_the_colors() {
    let d = TempDir::new().unwrap();
    let mut h = tone_tab(&d, "Basic");
    press(&mut h, "Auto");
    let a = h.state().recipe().unwrap().adjust;
    assert!(!a.is_identity() && (a.warmth, a.saturation) == (0.0, 0.0), "{a:?}");
    keys(&mut h, "u");
    assert!(h.state().recipe().unwrap().adjust.is_identity());
}

#[test]
fn white_balance_is_picked_from_the_picture() {
    let d = TempDir::new().unwrap();
    let mut h = tone_tab(&d, "Basic");
    press(&mut h, "Pick a neutral spot");
    click_at(&mut h, egui::pos2(790.0, 590.0));
    let a = h.state().recipe().unwrap().adjust;
    assert!(a.warmth < -5.0 && a.tone == Default::default(), "the picture is too red: {a:?}");
    keys(&mut h, "u");
    assert!(h.state().recipe().unwrap().adjust.is_identity());
}

#[test]
fn a_double_click_on_its_name_resets_a_slider() {
    let d = TempDir::new().unwrap();
    let mut h = tone_tab(&d, "Basic");
    let warmth = |h: &H| h.state().recipe().unwrap().adjust.warmth;
    let label = h.get_by_label("Warmth").rect().center();
    // The slider is right of its name.
    click_at(&mut h, label + egui::vec2(200.0, 0.0));
    assert!(warmth(&h) != 0.0);
    // Long enough not to count as part of the double click.
    h.run_steps(30);
    click_at(&mut h, label);
    click_at(&mut h, label);
    assert_eq!(warmth(&h), 0.0);
}

#[test]
fn holding_compare_shows_the_original_colors_without_changing_anything() {
    let d = TempDir::new().unwrap();
    let mut h = tone_tab(&d, "Curves");
    press(&mut h, "Invert");
    let recipe = h.state().recipe().unwrap();
    assert_eq!(recipe.adjust.tone.curves[0], Curve::inverted());
    let button = h.get_by_label("Hold to compare").rect().center();
    hold(&mut h, button, true);
    assert!(h.state().recipe_on_screen().unwrap().adjust.is_identity());
    assert_eq!(h.state().recipe().unwrap(), recipe);
    hold(&mut h, button, false);
    assert_eq!(h.state().recipe_on_screen().unwrap(), recipe);
}

#[test]
fn curve_points_are_made_with_the_mouse_and_moved_with_the_keyboard() {
    let d = TempDir::new().unwrap();
    let mut h = tone_tab(&d, "Curves");
    let points = |h: &H| h.state().recipe().unwrap().adjust.tone.curves[0].points().to_vec();
    let area = h.get_by_label("Curve").rect();
    click_at(&mut h, area.lerp_inside(egui::vec2(0.5, 0.25)));
    let [_, (x, y), _] = points(&h)[..] else { panic!("{:?}", points(&h)) };
    assert!(x.abs_diff(128) < 3 && y.abs_diff(191) < 3, "{x} {y}");
    key(&mut h, Key::ArrowUp);
    h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowLeft);
    settle(&mut h);
    assert_eq!(points(&h)[1], (x - 10, y + 1));
    key(&mut h, Key::Delete);
    assert_eq!(points(&h).len(), 2);
    assert_eq!(name(&h), "dull.png");
}

/// Press, move there in steps, release.
fn drag(h: &mut H, from: egui::Pos2, to: egui::Pos2) {
    hold(h, from, true);
    for i in 1..=4 {
        h.hover_at(from.lerp(to, i as f32 / 4.0));
        h.step();
    }
    hold(h, to, false);
    settle(h);
}

#[test]
fn a_wheel_is_dragged_as_one_undo_step_and_moved_with_the_keyboard() {
    let d = TempDir::new().unwrap();
    let mut h = tone_tab(&d, "Color");
    let tint = |h: &H| h.state().recipe().unwrap().adjust.grade.wheels[0].tint;
    let wheel = h.get_by_label("Shadows wheel").rect();
    drag(&mut h, wheel.center(), wheel.lerp_inside(egui::vec2(0.75, 0.5)));
    let [x, y] = tint(&h);
    assert!((0.4..0.65).contains(&x) && y.abs() < 0.03, "{x} {y}");
    key(&mut h, Key::ArrowUp);
    assert!((tint(&h)[1] - y - 0.01).abs() < 1e-4);
    assert_eq!(name(&h), "dull.png");
    keys(&mut h, "uu");
    assert!(h.state().recipe().unwrap().adjust.is_identity());
    // Beyond the rim it stays on the rim.
    drag(&mut h, wheel.center(), wheel.left_top() - egui::vec2(20.0, 20.0));
    let [x, y] = tint(&h);
    assert!((x.hypot(y) - 1.0).abs() < 1e-3 && x < -0.6 && y > 0.6, "{x} {y}");
}

#[test]
fn a_double_click_on_its_name_resets_a_wheel() {
    let d = TempDir::new().unwrap();
    let mut h = tone_tab(&d, "Color");
    let wheel = h.get_by_label("Highlights wheel").rect();
    click_at(&mut h, wheel.lerp_inside(egui::vec2(0.3, 0.3)));
    let slider = h.get_by_label("Highlights brightness").rect();
    click_at(&mut h, slider.lerp_inside(egui::vec2(0.8, 0.5)));
    let is = |h: &H| h.state().recipe().unwrap().adjust.grade.wheels[2];
    assert!(is(&h).brightness > 30.0 && is(&h).tint != [0.0; 2], "{:?}", is(&h));
    h.run_steps(30);
    let label = h.get_by_label("Highlights").rect().center();
    click_at(&mut h, label);
    click_at(&mut h, label);
    assert!(h.state().recipe().unwrap().adjust.is_identity());
}

#[test]
fn one_of_eight_colors_is_chosen_by_its_button_or_in_the_picture() {
    let d = TempDir::new().unwrap();
    let mut h = tone_tab(&d, "Color");
    let changed = |h: &H| {
        let colors = h.state().recipe().unwrap().adjust.grade.colors;
        (0..8).filter(|&i| colors[i] != Default::default()).collect::<Vec<_>>()
    };
    let more = |h: &mut H| {
        let label = h.get_by_label("Saturation").rect().center();
        click_at(h, label + egui::vec2(220.0, 0.0));
    };
    press(&mut h, "Blue");
    more(&mut h);
    assert_eq!(changed(&h), [5]);
    keys(&mut h, "u");
    // The picture is reddish all over.
    press(&mut h, "Pick from the picture");
    click_at(&mut h, egui::pos2(790.0, 590.0));
    assert_eq!(changed(&h), [], "picking alone changes nothing");
    more(&mut h);
    assert_eq!(changed(&h), [0]);
}

#[test]
fn level_markers_are_dragged_as_one_undo_step() {
    let d = TempDir::new().unwrap();
    let mut h = tone_tab(&d, "Levels");
    let levels = |h: &H| h.state().recipe().unwrap().adjust.tone.levels[0];
    let mut slide = |name: &str, from: f32, to: f32| {
        let strip = h.get_by_label(name).rect();
        let at = |v: f32| strip.lerp_inside(egui::vec2(v / 255.0, 0.9));
        drag(&mut h, at(from), at(to));
        levels(&h)
    };
    assert_eq!(slide("Input levels", 2.0, 60.0).in_black, 60);
    assert_eq!(slide("Input levels", 253.0, 180.0).in_white, 180);
    let l = slide("Input levels", 120.0, 90.0);
    assert!((l.mid() - 90.0).abs() < 1.0 && l.gamma > 1.0, "{l:?}");
    assert_eq!(slide("Output levels", 254.0, 200.0).out_white, 200);
    keys(&mut h, "uuuu");
    assert!(h.state().recipe().unwrap().adjust.is_identity());
}

fn adjust(h: &H) -> jiv::adjust::Adjust {
    h.state().recipe().unwrap().adjust
}

#[test]
fn colors_are_copied_from_one_picture_to_another() {
    let d = TempDir::new().unwrap();
    let mut h = start(&[picture(&d, "a.png", 40, 30), picture(&d, "b.png", 50, 20)]);
    keys(&mut h, "Y");
    keys(&mut h, "P");
    assert!(adjust(&h).is_identity(), "there was nothing to copy");
    keys(&mut h, "e");
    press(&mut h, "Basic");
    press(&mut h, "Auto");
    let a = adjust(&h);
    assert!(!a.is_identity());
    keys(&mut h, "Yt");
    key(&mut h, Key::Space);
    assert!(name(&h) == "b.png" && adjust(&h).is_identity());
    keys(&mut h, "P");
    assert_eq!(adjust(&h), a);
    assert_eq!(out(&h), (50, 20), "only the colors, not the rotation");
    // A picture without changes does not take the place of what was copied.
    keys(&mut h, "uYP");
    assert_eq!(adjust(&h), a);
    keys(&mut h, "u");
    assert!(adjust(&h).is_identity());
}

/// The Looks tab, with looks kept in a folder of the test's own.
fn looks_tab(d: &TempDir) -> (H, PathBuf) {
    let mut h = tone_tab(d, "Basic");
    let folder = d.path().join("config/looks");
    h.state_mut().set_looks_folder(folder.clone());
    press(&mut h, "Auto");
    press(&mut h, "Looks");
    (h, folder)
}

#[test]
fn a_look_is_saved_under_a_name_and_used_again() {
    let d = TempDir::new().unwrap();
    let (mut h, folder) = looks_tab(&d);
    let a = adjust(&h);
    press(&mut h, "Name of the look");
    text(&mut h, "Evening sun");
    key(&mut h, Key::Enter);
    assert!(folder.join("Evening sun.look").is_file());
    press(&mut h, "Reset colors");
    press(&mut h, "Evening sun");
    assert_eq!(adjust(&h), a);
    keys(&mut h, "u");
    assert!(adjust(&h).is_identity(), "using a look is one step");
    // Still there the next time.
    keys(&mut h, "ee");
    press(&mut h, "Looks");
    press(&mut h, "Evening sun");
    assert_eq!(adjust(&h), a);
}

#[test]
fn a_look_is_not_replaced_by_accident() {
    let d = TempDir::new().unwrap();
    let (mut h, folder) = looks_tab(&d);
    let first = jiv::adjust::Adjust { warmth: 12.0, ..Default::default() };
    jiv::looks::save(&folder, "Mine", &first).unwrap();
    press(&mut h, "Basic");
    press(&mut h, "Looks");
    let saved = |f: &Path| jiv::looks::load(f).0;
    press(&mut h, "Name of the look");
    text(&mut h, "mine");
    key(&mut h, Key::Enter);
    assert_eq!(saved(&folder)[0].adjust, first, "Enter is not enough");
    press(&mut h, "Replace");
    let now = saved(&folder);
    assert_eq!((now.len(), &*now[0].name, &now[0].adjust), (1, "Mine", &adjust(&h)));
}

#[test]
fn a_look_is_deleted_from_its_menu() {
    let d = TempDir::new().unwrap();
    let (mut h, folder) = looks_tab(&d);
    for name in ["Keep", "Lose"] {
        jiv::looks::save(&folder, name, &adjust(&h)).unwrap();
    }
    press(&mut h, "Basic");
    press(&mut h, "Looks");
    h.get_by_label("Lose").click_secondary();
    settle(&mut h);
    press(&mut h, "Delete \u{201c}Lose\u{201d}");
    assert!(folder.join("Keep.look").exists() && !folder.join("Lose.look").exists());
    assert!(h.query_by_label("Lose").is_none());
}

/// Press at one point, move, and release at another.
fn stroke(h: &mut H, from: (f32, f32), to: (f32, f32)) {
    h.drag_at(from.into());
    h.step();
    h.hover_at(egui::pos2((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0));
    h.step();
    h.hover_at(to.into());
    h.step();
    h.drop_at(to.into());
    settle(h);
}
fn kinds(h: &H) -> Vec<Kind> {
    h.state().recipe().unwrap().shapes.iter().map(|s| s.kind).collect()
}

/// Shown at half size, starting 75 down. The tools float over the left part here.
fn canvas(d: &TempDir) -> H {
    start(&[picture(d, "a.png", 1600, 900), picture(d, "b.png", 50, 20)])
}

#[test]
fn drawing_an_arrow_and_undoing_it() {
    let d = TempDir::new().unwrap();
    let mut h = canvas(&d);
    keys(&mut h, "4");
    stroke(&mut h, (500.0, 175.0), (700.0, 275.0));
    let shapes = h.state().recipe().unwrap().shapes;
    assert_eq!(
        (shapes[0].kind, &shapes[0].points[..]),
        (Kind::Arrow, &[(1000.0, 200.0), (1400.0, 400.0)][..])
    );
    assert_eq!(h.state().selection(), None);
    stroke(&mut h, (500.0, 400.0), (700.0, 400.0));
    keys(&mut h, "u");
    assert_eq!(kinds(&h), [Kind::Arrow]);
    ctrl(&mut h, Key::S);
    text(&mut h, "copy");
    key(&mut h, Key::Enter);
    let saved = image::open(d.path().join("copy.png")).unwrap().to_rgb8();
    assert_eq!(saved.get_pixel(1200, 300).0, [255, 0, 0]);
}

#[test]
fn every_tool_draws_its_own_kind() {
    let d = TempDir::new().unwrap();
    let mut h = canvas(&d);
    keys(&mut h, "d");
    for (i, tool) in ["2", "3", "4", "5", "6", "7"].iter().enumerate() {
        keys(&mut h, tool);
        let y = 120.0 + 30.0 * i as f32;
        stroke(&mut h, (460.0, y), (560.0, y + 20.0));
    }
    use Kind::*;
    assert_eq!(kinds(&h), [Freehand, Line, Arrow, Rect, Ellipse, Highlight]);
}

#[test]
fn a_label_is_typed_after_a_click_and_changed_after_a_double_click() {
    let d = TempDir::new().unwrap();
    let mut h = canvas(&d);
    let label = |h: &H| h.state().recipe().unwrap().shapes.first().map(|s| s.text.clone());
    keys(&mut h, "8");
    click_at(&mut h, egui::pos2(500.0, 175.0));
    text(&mut h, "Quack");
    key(&mut h, Key::Enter);
    assert_eq!(label(&h).as_deref(), Some("Quack"));
    keys(&mut h, "1");
    // Long enough not to count as part of the double click.
    h.run_steps(30);
    let on_text = egui::pos2(510.0, 185.0);
    click_at(&mut h, on_text);
    click_at(&mut h, on_text);
    text(&mut h, "Moo");
    key(&mut h, Key::Enter);
    assert_eq!(label(&h).as_deref(), Some("Moo"));
    keys(&mut h, "8");
    click_at(&mut h, egui::pos2(500.0, 300.0));
    key(&mut h, Key::Enter);
    assert_eq!(kinds(&h).len(), 1, "nothing typed, nothing drawn");
}

#[test]
fn a_shape_is_moved_with_the_mouse_and_the_keyboard_and_deleted() {
    let d = TempDir::new().unwrap();
    let mut h = canvas(&d);
    keys(&mut h, "3");
    stroke(&mut h, (500.0, 175.0), (700.0, 175.0));
    let start = |h: &H| {
        let (x, y) = h.state().recipe().unwrap().shapes[0].points[0];
        (x.round(), y.round())
    };
    assert_eq!(start(&h), (1000.0, 200.0));
    keys(&mut h, "1");
    stroke(&mut h, (600.0, 176.0), (650.0, 226.0));
    assert_eq!(start(&h), (1100.0, 300.0));
    key(&mut h, Key::ArrowRight);
    ctrl(&mut h, Key::ArrowDown);
    assert_eq!(start(&h), (1101.0, 310.0));
    key(&mut h, Key::Delete);
    assert_eq!(kinds(&h), []);
    keys(&mut h, "u");
    assert_eq!(start(&h), (1101.0, 310.0));
    keys(&mut h, "uuu");
    assert_eq!(start(&h), (1000.0, 200.0), "a whole drag is one undo step");
    assert_eq!(name(&h), "a.png");
}

#[test]
fn the_controls_restyle_the_selected_shape_as_well() {
    let d = TempDir::new().unwrap();
    let mut h = canvas(&d);
    keys(&mut h, "5");
    stroke(&mut h, (430.0, 400.0), (500.0, 480.0));
    keys(&mut h, "1");
    click_at(&mut h, egui::pos2(465.0, 400.0));
    let first = h.state().recipe().unwrap().shapes[0].clone();
    press(&mut h, "Thick");
    press(&mut h, "Filled");
    let now = h.state().recipe().unwrap().shapes[0].clone();
    assert_eq!((now.width, now.fill), (first.width * 2.0, true));
    keys(&mut h, "5");
    stroke(&mut h, (430.0, 100.0), (500.0, 180.0));
    let second = h.state().recipe().unwrap().shapes[1].clone();
    assert_eq!((second.width, second.fill), (now.width, true), "and apply to the next one");
}

#[test]
fn escape_leaves_drawing_step_by_step() {
    let d = TempDir::new().unwrap();
    let mut h = canvas(&d);
    keys(&mut h, "3");
    // In the middle of a line: it is dropped, and the rest of the drag draws nothing.
    h.drag_at(egui::pos2(500.0, 175.0));
    h.step();
    h.hover_at(egui::pos2(600.0, 175.0));
    h.step();
    key(&mut h, Key::Escape);
    h.hover_at(egui::pos2(650.0, 175.0));
    h.step();
    h.drop_at(egui::pos2(700.0, 175.0));
    settle(&mut h);
    assert_eq!(kinds(&h), []);
    assert!(h.state().is_drawing());
    key(&mut h, Key::Escape);
    assert!(!h.state().is_drawing());
    stroke(&mut h, (500.0, 175.0), (700.0, 275.0));
    assert!(h.state().selection().is_some() && kinds(&h).is_empty(), "dragging selects again");
}

#[test]
fn drawings_stay_with_their_picture() {
    let d = TempDir::new().unwrap();
    let mut h = canvas(&d);
    keys(&mut h, "3");
    stroke(&mut h, (500.0, 175.0), (700.0, 275.0));
    key(&mut h, Key::Space);
    assert_eq!((name(&h).as_str(), kinds(&h).len()), ("b.png", 0));
    key(&mut h, Key::Space);
    assert_eq!((name(&h).as_str(), kinds(&h).len()), ("a.png", 1));
    keys(&mut h, "tq");
    assert_eq!(out(&h), (900, 1600), "other commands work while drawing");
    assert!(!closing(&h), "a drawing is an unsaved edit");
}

#[test]
fn turning_the_picture_in_the_middle_of_a_stroke_drops_the_stroke() {
    let d = TempDir::new().unwrap();
    let mut h = canvas(&d);
    keys(&mut h, "3");
    h.drag_at(egui::pos2(500.0, 175.0));
    h.step();
    h.hover_at(egui::pos2(600.0, 175.0));
    h.step();
    keys(&mut h, "t");
    h.hover_at(egui::pos2(650.0, 275.0));
    h.step();
    h.drop_at(egui::pos2(700.0, 275.0));
    settle(&mut h);
    assert_eq!((out(&h), kinds(&h).len()), ((900, 1600), 0));
}

#[test]
fn a_label_that_vanished_while_its_text_was_being_changed_is_left_alone() {
    let d = TempDir::new().unwrap();
    let mut h = canvas(&d);
    keys(&mut h, "8");
    click_at(&mut h, egui::pos2(500.0, 175.0));
    text(&mut h, "Quack");
    key(&mut h, Key::Enter);
    keys(&mut h, "1");
    h.run_steps(30);
    // Overwrite the file, and open the label for changing before that is finished.
    ctrl(&mut h, Key::S);
    key(&mut h, Key::Enter);
    h.key_press(Key::Enter);
    for _ in 0..2 {
        for pressed in [true, false] {
            let (button, modifiers) = (egui::PointerButton::Primary, Modifiers::NONE);
            h.event(Event::PointerButton { pos: egui::pos2(510.0, 185.0), button, pressed, modifiers });
            h.step();
        }
    }
    settle(&mut h);
    assert_eq!(kinds(&h), [], "the label is now part of the picture");
    text(&mut h, "Moo");
    key(&mut h, Key::Enter);
    assert_eq!(kinds(&h), []);
}

fn meta(h: &H, field: Field) -> Option<String> {
    h.state().recipe().unwrap().meta.get(field).map(str::to_owned)
}
fn info_of(p: &Path, field: Field) -> String {
    Info::new(common::exif_of(p).as_deref()).value(field)
}
fn photo(d: &TempDir) -> PathBuf {
    let p = d.path().join("photo.jpg");
    common::jpeg_with_exif(&p);
    p
}

#[test]
fn a_caption_is_typed_undone_and_saved_without_asking_for_metadata() {
    let d = TempDir::new().unwrap();
    let p = photo(&d);
    let mut h = start(std::slice::from_ref(&p));
    keys(&mut h, "I");
    keys(&mut h, "quit");
    assert_eq!(meta(&h, Field::Caption).as_deref(), Some("quit"), "typed, not commands");
    key(&mut h, Key::Enter);
    keys(&mut h, "u");
    assert_eq!(meta(&h, Field::Caption), None, "one undo step");
    ctrl(&mut h, Key::Y);
    assert_eq!(meta(&h, Field::Caption).as_deref(), Some("quit"));
    ctrl(&mut h, Key::S);
    key(&mut h, Key::Enter);
    key(&mut h, Key::Enter);
    assert_eq!(info_of(&p, Field::Caption), "quit");
    assert_eq!(info_of(&p, Field::Model), "TestCam");
    assert_eq!(info_of(&p, Field::Location), "", "the location is only kept on request");
    assert_eq!(meta(&h, Field::Caption), None, "the file is the new original");
}

#[test]
fn anonymizing_is_one_undo_step_and_survives_saving() {
    let d = TempDir::new().unwrap();
    let p = photo(&d);
    let mut h = start(std::slice::from_ref(&p));
    keys(&mut h, "i");
    press(&mut h, "Anonymize");
    assert_eq!(meta(&h, Field::Taken).as_deref(), Some(""));
    assert_eq!(meta(&h, Field::Location).as_deref(), Some(""));
    assert!(h.query_by_label_contains("Left out when you save").is_some(), "says what happens");
    keys(&mut h, "u");
    assert_eq!(meta(&h, Field::Taken), None);
    assert!(h.query_by_label_contains("Left out when you save").is_none());
    ctrl(&mut h, Key::Y);
    ctrl(&mut h, Key::S);
    // Nothing would be lost by removing the rest as well.
    press(&mut h, "remove");
    assert!(h.query_by_label_contains("will not be saved").is_none());
    press(&mut h, "keep");
    key(&mut h, Key::Enter);
    key(&mut h, Key::Enter);
    assert_eq!(info_of(&p, Field::Model), "TestCam");
    assert_eq!((info_of(&p, Field::Taken), info_of(&p, Field::Location)), Default::default());
}

#[test]
fn metadata_is_still_removed_when_none_of_it_was_changed() {
    let d = TempDir::new().unwrap();
    let mut h = start(&[photo(&d)]);
    ctrl(&mut h, Key::S);
    text(&mut h, "copy");
    key(&mut h, Key::Enter);
    let copy = d.path().join("copy.jpg");
    assert_eq!((info_of(&copy, Field::Model), size(&copy)), (String::new(), (20, 10)));
    assert_eq!(jiv::source::Source::peek_size(&copy), Some((10, 20)), "still upright");
}

#[test]
fn escape_leaves_a_text_field_before_anything_else() {
    let d = TempDir::new().unwrap();
    let mut h = start(&[photo(&d)]);
    keys(&mut h, "SI");
    keys(&mut h, "x");
    key(&mut h, Key::Escape);
    assert!(h.query_by_label("Caption").is_some(), "the window is still open");
    assert!(h.state().selection().is_some());
    assert_eq!(meta(&h, Field::Caption).as_deref(), Some("x"));
    keys(&mut h, "t");
    assert_eq!(out(&h), (20, 10), "keys are commands again");
}

#[test]
fn a_half_typed_date_changes_nothing() {
    let d = TempDir::new().unwrap();
    let mut h = start(&[photo(&d)]);
    keys(&mut h, "I");
    for _ in 0..3 {
        key(&mut h, Key::Tab);
    }
    ctrl(&mut h, Key::A);
    keys(&mut h, "1999-1");
    assert_eq!(meta(&h, Field::Taken), None);
    assert!(h.query_by_label_contains("1999-12-31").is_some(), "says what is expected");
    keys(&mut h, "2-31");
    assert_eq!(meta(&h, Field::Taken).as_deref(), Some("1999-12-31 00:00:00"));
}

#[test]
fn typed_metadata_belongs_to_one_picture() {
    let d = TempDir::new().unwrap();
    let mut h = start(&[photo(&d), picture(&d, "b.png", 40, 30)]);
    keys(&mut h, "I");
    keys(&mut h, "mine");
    key(&mut h, Key::Enter);
    key(&mut h, Key::Space);
    assert_eq!((name(&h).as_str(), meta(&h, Field::Caption)), ("b.png", None));
    key(&mut h, Key::Backspace);
    assert_eq!(meta(&h, Field::Caption).as_deref(), Some("mine"));
}

#[test]
fn the_help_lists_every_command_and_keys_work_while_it_is_open() {
    let d = TempDir::new().unwrap();
    let mut h = start(&[picture(&d, "a.png", 40, 30)]);
    keys(&mut h, "?");
    for b in bindings() {
        assert!(h.query_all_by_label(b.text).next().is_some(), "{}", b.text);
    }
    keys(&mut h, "St");
    assert_eq!(out(&h), (30, 40));
    keys(&mut h, "S");
    key(&mut h, Key::Escape);
    assert!(h.query_all_by_label("Rotate right").next().is_none(), "closed");
    assert!(h.state().selection().is_some(), "and nothing else");
}
