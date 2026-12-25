#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod collector;
mod history;
mod model;
mod platform;
mod rules;
mod theme;
mod ui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Argus Replica — Task Manager")
            .with_inner_size([1180.0, 740.0])
            .with_min_inner_size([860.0, 520.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };

    eframe::run_native(
        "Argus Replica",
        options,
        Box::new(|cc| Ok(Box::new(ui::ArgusReplicaApp::new(cc)))),
    )
}
