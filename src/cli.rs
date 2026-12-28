//! The command line.

use std::{ffi::OsString, path::PathBuf, time::Duration};

pub const USAGE: &str = "\
Usage: jiv [OPTIONS] [FILE or FOLDER]...

A keyboard-driven image viewer and editor. Press ? inside for the keys.

      --slideshow[=SECONDS]  Go through the pictures by itself, 4 seconds each
      --fullscreen           Start in full screen
  -h, --help                 Show this text
  -V, --version              Show the version";

pub const SLIDESHOW_INTERVAL: Duration = Duration::from_secs(4);
pub const SHORTEST_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Debug, Default, PartialEq)]
pub struct Args {
    pub paths: Vec<PathBuf>,
    pub slideshow: Option<Duration>,
    pub fullscreen: bool,
    pub help: bool,
    pub version: bool,
}

/// The arguments after the program's own name.
pub fn parse(args: impl Iterator<Item = OsString>) -> Result<Args, String> {
    let mut found = Args::default();
    let mut options = true;
    for arg in args {
        match arg.to_str() {
            Some("--") if options => options = false,
            Some("-h" | "--help") if options => found.help = true,
            Some("-V" | "--version") if options => found.version = true,
            Some("--fullscreen") if options => found.fullscreen = true,
            Some("--slideshow") if options => found.slideshow = Some(SLIDESHOW_INTERVAL),
            Some(a) if options && a.starts_with('-') && a.len() > 1 => {
                let seconds = a.strip_prefix("--slideshow=").ok_or(format!("unknown option {a}"))?;
                let time = seconds.parse().ok().and_then(|s| Duration::try_from_secs_f64(s).ok());
                let time = time.ok_or(format!("{seconds} is not a number of seconds"))?;
                found.slideshow = Some(time.max(SHORTEST_INTERVAL));
            }
            _ => found.paths.push(arg.into()),
        }
    }
    Ok(found)
}
