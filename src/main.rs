#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod calib;
mod can;
mod camera;
mod chart;
mod lang;
#[cfg(test)]
mod lang_tests;
mod overlay;
mod pack;
mod record;
mod recovery;
mod settings;
mod sim;
mod stream;
mod theme;
mod thermal;
mod usbcam;

use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut screenshot: Option<PathBuf> = None;
    let mut look = app::Look::default();
    let (mut size, mut least) = ([1440.0f32, 900.0], [980.0f32, 600.0]);
    // WBS_ZOOM=0.7: smaller drawing, for screenshots of windows larger than the screen
    let zoom = std::env::var("WBS_ZOOM").ok().and_then(|z| z.parse::<f32>().ok()).filter(|z| (0.3..=1.0).contains(z)).unwrap_or(1.0);
    let mut i = 1;
    while i < args.len() {
        // `--name value` or `--name=value`
        let (name, value) = match args[i].split_once('=') {
            Some((n, v)) => (n, Some(v.to_string())),
            None => (args[i].as_str(), args.get(i + 1).cloned()),
        };
        let known = match (name, value) {
            ("--screenshot", Some(p)) => {
                screenshot = Some(PathBuf::from(p));
                true
            }
            // only for this run and, like --screenshot, for tests: auto, de, en / system, hell, dunkel
            ("--lang", Some(v)) => {
                look.lang = lang::LangChoice::from_key(&v);
                true
            }
            ("--theme", Some(v)) => {
                look.design = theme::Design::from_key(&v);
                true
            }
            // size of the window, for screenshots: 1024x768
            ("--size", Some(v)) => {
                if let Some((w, h)) = v.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))) {
                    let (w, h): (f32, f32) = (w, h);
                    size = [w * zoom, h * zoom];
                    least = size;
                }
                true
            }
            _ => false,
        };
        i += 1 + (known && !args[i].contains('=')) as usize;
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Wärmebild-Studio")
            .with_inner_size(size)
            .with_min_inner_size(least)
            // a screenshot may be larger than the screen
            .with_clamp_size_to_monitor_size(screenshot.is_none()),
        ..Default::default()
    };
    eframe::run_native(
        "Wärmebild-Studio",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_zoom_factor(zoom);
            Ok(Box::new(app::ThermoApp::new(cc, screenshot, look)))
        }),
    )
}
