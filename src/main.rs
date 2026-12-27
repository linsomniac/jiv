// No console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use jiv::{app, files, source::Source};
use std::path::PathBuf;

const USAGE: &str = "\
Usage: jiv [FILE or FOLDER]...

A keyboard-driven image viewer and editor. Press ? inside for the keys.

  -h, --help     Show this text
  -V, --version  Show the version";

fn main() -> eframe::Result {
    let mut args: Vec<PathBuf> = Vec::new();
    let mut options = true;
    for arg in std::env::args_os().skip(1) {
        match arg.to_str() {
            Some("--") if options => options = false,
            Some("-h" | "--help") if options => {
                println!("{USAGE}");
                return Ok(());
            }
            Some("-V" | "--version") if options => {
                println!("jiv {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            Some(a) if options && a.starts_with('-') && a.len() > 1 => {
                eprintln!("jiv: unknown option {a}\n{USAGE}");
                std::process::exit(2);
            }
            _ => args.push(arg.into()),
        }
    }
    let (files, missing) = files::expand(&args);
    for path in &missing {
        eprintln!("jiv: {} does not exist", path.display());
    }
    let ask = args.is_empty();

    // Opening at about the right size keeps the window from jumping; it is limited to the screen.
    let size = files.first().and_then(|p| Source::peek_size(p));
    let size = size.map_or(egui::vec2(800.0, 600.0), |(w, h)| egui::vec2(w as f32, h as f32));

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("jiv")
            .with_app_id("jiv")
            .with_icon(icon())
            .with_inner_size(size.max(app::MIN_WINDOW))
            .with_min_inner_size(app::MIN_WINDOW),
        ..Default::default()
    };
    eframe::run_native(
        "jiv",
        options,
        Box::new(move |cc| {
            let mut app = app::Jiv::new(&cc.egui_ctx, files);
            if ask {
                app.open_dialog();
            }
            Ok(Box::new(app))
        }),
    )
}

/// A sun over a hill in a frame, drawn here so there is no file to ship.
fn icon() -> egui::IconData {
    const N: u32 = 64;
    let rgba = (0..N * N)
        .flat_map(|i| {
            let (x, y) = ((i % N) as f32, (i / N) as f32);
            let inside = |m: f32| x >= m && y >= m && x < N as f32 - m && y < N as f32 - m;
            let hill = y > 46.0 - 14.0 * ((x - 14.0) / 14.0).sin();
            let sun = (x - 44.0).powi(2) + (y - 20.0).powi(2) < 49.0;
            match () {
                () if !inside(3.0) => [0, 0, 0, 0],
                () if !inside(8.0) => [240, 240, 235, 255],
                () if hill => [58, 125, 68, 255],
                () if sun => [255, 205, 60, 255],
                () => [90, 160, 220, 255],
            }
        })
        .collect();
    egui::IconData { rgba, width: N, height: N }
}
