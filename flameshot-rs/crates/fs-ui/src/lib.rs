#![forbid(unsafe_code)]

mod document;
mod preview;
mod toolbar;

pub fn run_preview() -> eframe::Result {
    run_preview_with_config(fs_config::Config::default().editor().clone())
}

pub fn run_preview_with_config(config: fs_config::EditorConfig) -> eframe::Result {
    eframe::run_native(
        "Flameshot Rust — Synthetic editor preview",
        eframe::NativeOptions {
            viewport: eframe::egui::ViewportBuilder::default()
                .with_inner_size([1120.0, 820.0])
                .with_min_inner_size([720.0, 560.0])
                .with_decorations(true)
                .with_fullscreen(false),
            ..Default::default()
        },
        Box::new(move |cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            Ok(Box::new(preview::Preview::new(config)))
        }),
    )
}
