#![windows_subsystem = "windows"]

use cheburnet::app::CheburNetApp;
use cheburnet::core::system::{is_admin, relaunch_as_admin};
use eframe::egui;

fn main() -> eframe::Result<()> {
    let is_screenshot = std::env::var("CHEBURNET_SCREENSHOT").is_ok();
    let tried_elevate = std::env::args().any(|a| a == "--elevate-attempted");
    if !is_screenshot && !tried_elevate && !is_admin() && relaunch_as_admin() {
        return Ok(());
    }
    let _instance = if is_screenshot {
        None
    } else {
        match cheburnet::core::system::SingleInstance::acquire() {
            Ok(Some(instance)) => Some(instance),
            Ok(None) => return Ok(()),
            Err(error) => return Err(eframe::Error::AppCreation(Box::new(error))),
        }
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([560.0, 760.0])
        .with_min_inner_size([470.0, 600.0])
        .with_title("CheburNet")
        .with_decorations(true);

    let icon_bytes = include_bytes!("../assets/cheburnet.png");
    if let Ok(img) = image::load_from_memory(icon_bytes) {
        let rgba = img.to_rgba8();
        let (width, height) = rgba.dimensions();
        let icon_data = egui::IconData {
            rgba: rgba.into_raw(),
            width,
            height,
        };
        viewport = viewport.with_icon(icon_data);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "CheburNet",
        options,
        Box::new(|cc| Ok(Box::new(CheburNetApp::new(&cc.egui_ctx)))),
    )
}
