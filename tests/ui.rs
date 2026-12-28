//! Drives the real application with real input events, without a window.
use egui::{Event, Key, Modifiers, ViewportCommand, ViewportId};
use egui_kittest::Harness;
use jiv::{app::Jiv, commands::BINDINGS, geometry::PxRect};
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
    let mut h =
        Harness::builder().with_size([800.0, 600.0]).build_eframe(move |cc| Jiv::new(&cc.egui_ctx, files));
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
    let all: Vec<_> = BINDINGS.iter().flat_map(|b| b.keys).collect();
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
