// No console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use jiv::{app, cli, files, icon::icon, source::Source};

fn main() -> eframe::Result {
    let args = cli::parse(std::env::args_os().skip(1)).unwrap_or_else(|e| {
        eprintln!("jiv: {e}\n{}", cli::USAGE);
        std::process::exit(2);
    });
    if args.help {
        println!("{}", cli::USAGE);
        return Ok(());
    }
    if args.version {
        println!("jiv {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let (files, missing) = files::expand(&args.paths);
    for path in &missing {
        eprintln!("jiv: {} does not exist", path.display());
    }

    // Opening at about the right size keeps the window from jumping; it is limited to the screen.
    let size = files.first().and_then(|p| Source::peek_size(p));
    let size = size.map_or(egui::vec2(800.0, 600.0), |(w, h)| egui::vec2(w as f32, h as f32));

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("jiv")
            .with_app_id("jiv")
            .with_icon(icon())
            .with_inner_size(size.max(app::MIN_WINDOW))
            .with_min_inner_size(app::MIN_WINDOW)
            .with_fullscreen(args.fullscreen),
        ..Default::default()
    };
    eframe::run_native(
        "jiv",
        options,
        Box::new(move |cc| {
            let mut app = app::Jiv::new(&cc.egui_ctx, files);
            if args.paths.is_empty() {
                app.open_dialog();
            }
            if let Some(interval) = args.slideshow {
                app.set_slideshow_interval(interval);
                app.start_slideshow();
            }
            Ok(Box::new(app))
        }),
    )
}
