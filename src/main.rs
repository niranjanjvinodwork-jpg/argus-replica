#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod collector;
mod hardware;
mod history;
mod model;
mod platform;
mod rules;
mod theme;
mod ui;
mod win_icons;
mod win_mica;

fn load_app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/logo.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Argus — Task Manager")
        .with_inner_size([1220.0, 760.0])
        .with_min_inner_size([900.0, 540.0])
        .with_transparent(true)
        .with_drag_and_drop(true);

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Argus",
        options,
        Box::new(|cc| Ok(Box::new(ui::ArgusReplicaApp::new(cc)))),
    )
}
