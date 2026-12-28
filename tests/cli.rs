use jiv::cli::{Args, parse};
use std::{path::PathBuf, time::Duration};

fn args(a: &[&str]) -> Args {
    parse(a.iter().map(Into::into)).unwrap()
}

#[test]
fn slideshow_and_fullscreen_options() {
    assert_eq!(args(&["a.png"]), Args { paths: vec!["a.png".into()], ..Default::default() });
    let a = args(&["--fullscreen", "--slideshow", "dir"]);
    assert_eq!((a.fullscreen, a.slideshow), (true, Some(Duration::from_secs(4))));
    assert_eq!(a.paths, [PathBuf::from("dir")], "a file name is not taken for the seconds");
    assert_eq!(args(&["--slideshow=2.5"]).slideshow, Some(Duration::from_millis(2500)));
    assert_eq!(args(&["--slideshow=0"]).slideshow, Some(Duration::from_secs(1)), "a second at least");
}

#[test]
fn help_version_and_mistakes() {
    assert!(args(&["-h"]).help && args(&["--help"]).help);
    assert!(args(&["-V"]).version && args(&["--version"]).version);
    for bad in ["--nonsense", "--slideshow=soon", "--slideshow=-1", "--slideshow=inf", "--slideshow=NaN"] {
        assert!(parse([bad.into()].into_iter()).is_err(), "{bad}");
    }
    assert_eq!(args(&["--", "-h"]).paths, [PathBuf::from("-h")]);
}
