//! RoMulti — мультиаккаунт-клиент для Roblox (Windows).
//!
//! Нативный GUI на egui (не WebView): темы, анимации, звуки, минимализм.
//! Мульти-инстанс через мьютексы ROBLOX_singleton*, auth-ticket на каждый запуск,
//! DPAPI-шифрование кук.

mod core;
mod ui;

use ui::app::RomultiApp;

fn main() -> eframe::Result<()> {
    core::logger::init();
    core::logger::info("RoMulti v1.0.0 — старт");

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([1024.0, 640.0]),
        ..Default::default()
    };

    eframe::run_native(
        "RoMulti",
        options,
        Box::new(|_cc| Ok(Box::new(RomultiApp::new()))),
    )
}
