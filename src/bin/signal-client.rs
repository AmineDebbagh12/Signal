#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[path = "client/model.rs"]
mod model;
#[path = "client/network.rs"]
mod network;
#[path = "client/ui.rs"]
mod ui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([880.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "SIGnal · Client de bureau",
        options,
        Box::new(|cc| Ok(Box::new(ui::App::new(cc)))),
    )
}
