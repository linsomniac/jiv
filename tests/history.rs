use jiv::{geometry::PxRect, recipe::History};

#[test]
fn undo_and_redo_walk_every_step() {
    let mut h = History::new((100, 100));
    h.edit("crop", |r| r.geometry.crop(PxRect::new(0, 0, 50, 50)));
    h.edit("rotate", |r| r.geometry.rotate_cw());
    h.edit("resize", |r| r.geometry.resize(10, 20));
    assert_eq!(h.undo().as_deref(), Some("resize"));
    assert_eq!(h.current().geometry.out, (50, 50));
    assert_eq!(h.undo().as_deref(), Some("rotate"));
    assert_eq!(h.undo().as_deref(), Some("crop"));
    assert_eq!(h.current().geometry.out, (100, 100));
    assert_eq!(h.undo(), None);
    for _ in 0..3 {
        assert!(h.redo().is_some());
    }
    assert_eq!(h.redo(), None);
    assert_eq!(h.current().geometry.out, (10, 20));
}

#[test]
fn a_new_edit_discards_the_redo_branch() {
    let mut h = History::new((100, 100));
    h.edit("resize", |r| r.geometry.resize(10, 10));
    h.undo();
    h.edit("resize", |r| r.geometry.resize(20, 20));
    assert_eq!(h.redo(), None);
    assert_eq!(h.current().geometry.out, (20, 20));
}

#[test]
fn an_edit_that_changes_nothing_is_not_a_step() {
    let mut h = History::new((100, 100));
    assert!(!h.edit("resize", |r| r.geometry.resize(100, 100)));
    assert_eq!(h.undo(), None);
}

#[test]
fn one_slider_drag_is_one_undo_step() {
    let mut h = History::new((9, 9));
    for i in 1..=20 {
        h.edit_merged("contrast", |r| r.adjust.contrast = i as f32);
    }
    h.end_merge();
    h.edit_merged("contrast", |r| r.adjust.contrast = -5.0);
    h.edit_merged("blur", |r| r.adjust.blur = 1.0);
    h.undo();
    h.undo();
    assert_eq!(h.current().adjust.contrast, 20.0);
    h.undo();
    assert_eq!(h.current().adjust.contrast, 0.0);
}

#[test]
fn dirty_means_different_from_what_was_saved() {
    let mut h = History::new((100, 100));
    assert!(!h.is_dirty());
    h.edit("rotate", |r| r.geometry.rotate_cw());
    assert!(h.is_dirty());
    let saved = h.current().clone();
    h.mark_saved(saved);
    assert!(!h.is_dirty());
    h.undo();
    assert!(h.is_dirty());
    h.redo();
    assert!(!h.is_dirty());
}
