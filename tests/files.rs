use jiv::{
    autocrop,
    files::{FileList, expand},
    geometry::PxRect,
    sizespec::parse,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn list(names: &[&str]) -> FileList {
    FileList::new(names.iter().map(PathBuf::from).collect())
}

#[test]
fn stepping_wraps_both_ways() {
    let mut l = list(&["a", "b", "c"]);
    l.step(-1);
    assert_eq!(l.current(), Some(Path::new("c")));
    assert_eq!(l.peek(1), Some(Path::new("a")));
    l.step(1);
    assert_eq!(l.index(), 0);
    let mut empty = list(&[]);
    empty.step(1);
    assert_eq!(empty.current(), None);
}

#[test]
fn adding_a_listed_file_selects_it_instead() {
    let mut l = list(&["a", "b"]);
    l.add("a".into());
    assert_eq!((l.paths().len(), l.index()), (2, 0));
    l.add("z".into());
    assert_eq!((l.paths().len(), l.index()), (3, 2));
}

#[test]
fn directories_expand_to_their_images_in_name_order() {
    let d = tempfile::tempdir().unwrap();
    for n in ["b.PNG", "A.jpg", "notes.txt", "c.webp"] {
        fs::write(d.path().join(n), "").unwrap();
    }
    let odd = d.path().join("notes.txt");
    let (found, missing) =
        expand(&[d.path().to_path_buf(), d.path().join("A.jpg"), odd, d.path().join("nope.png")]);
    let names: Vec<_> = found.iter().map(|p| p.file_name().unwrap().to_str().unwrap()).collect();
    assert_eq!(names, ["A.jpg", "b.PNG", "c.webp", "notes.txt"], "files named explicitly are always kept");
    assert_eq!(missing, [d.path().join("nope.png")]);
}

#[test]
fn size_text_forms() {
    let p = |s| parse(s, (1600, 900));
    assert_eq!(p("50%"), Ok((800, 450)));
    assert_eq!(p(" 12.5 % "), Ok((200, 113)));
    assert_eq!(p("800"), Ok((800, 450)));
    assert_eq!(p("x450"), Ok((800, 450)));
    assert_eq!(p("640x480"), Ok((640, 480)));
    assert_eq!(p("640 X 480"), Ok((640, 480)));
    assert_eq!(p("0.01%"), Ok((1, 1)));
    for bad in ["", "abc", "0", "-5", "0%", "10x", "9999999", "NaN%", "inf%"] {
        assert!(p(bad).is_err(), "{bad}");
    }
}

fn bordered(noise: bool) -> Vec<[u8; 4]> {
    (0..50 * 40)
        .map(|i| {
            let (x, y) = (i % 50, i / 40 * 40 / 50);
            let y = {
                let _ = y;
                i / 50
            };
            if (10..30).contains(&x) && (5..25).contains(&y) {
                [200, 30, 30, 255]
            } else if noise && (x * 7 + y) % 3 == 0 {
                [235, 240, 250, 255]
            } else {
                [255; 4]
            }
        })
        .collect()
}

#[test]
fn autocrop_trims_plain_and_noisy_borders() {
    assert_eq!(autocrop::find(&bordered(false), 50, 40, false), Some(PxRect::new(10, 5, 20, 20)));
    assert_eq!(autocrop::find(&bordered(true), 50, 40, false), Some(PxRect::new(10, 5, 20, 20)));
}

#[test]
fn autocrop_leaves_blank_or_tight_images_alone() {
    assert_eq!(autocrop::find(&vec![[9, 9, 9, 255]; 100], 10, 10, false), None);
    let tight: Vec<_> = (0..100).map(|i| if i % 2 == 0 { [0, 0, 0, 255] } else { [255; 4] }).collect();
    assert_eq!(autocrop::find(&tight, 10, 10, false), None);
}

#[test]
fn autocrop_uses_alpha_when_there_is_any() {
    let px: Vec<_> =
        (0..100)
            .map(|i| {
                if (3..7).contains(&(i % 10)) && (2..5).contains(&(i / 10)) { [0, 0, 0, 255] } else { [0; 4] }
            })
            .collect();
    assert_eq!(autocrop::find(&px, 10, 10, true), Some(PxRect::new(3, 2, 4, 3)));
}
