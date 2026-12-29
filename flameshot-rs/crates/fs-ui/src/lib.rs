#![forbid(unsafe_code)]

mod document;
mod effects;
mod image_editor;
mod live_blur;
mod overlay;
mod preview;
mod toolbar;

pub fn run_capture_overlay(
    image: fs_render::Image,
    config: fs_config::EditorConfig,
    display_id: u32,
) -> eframe::Result {
    use raw_window_handle::HasWindowHandle;

    let geometry = fs_platform::overlay_geometry(display_id)
        .map_err(|error| eframe::Error::AppCreation(error.into()))?;
    eframe::run_native(
        "Flameshot capture",
        overlay::native_options(&geometry),
        Box::new(move |cc| {
            fs_platform::configure_capture_overlay(cc.window_handle()?, display_id)?;
            cc.egui_ctx.set_zoom_factor(1.0);
            cc.egui_ctx
                .options_mut(|options| options.zoom_with_keyboard = false);
            egui_extras::install_image_loaders(&cc.egui_ctx);
            let editor = preview::Preview::capture_overlay(image, config, display_id)?;
            Ok(Box::new(editor))
        }),
    )
}

pub fn run_editor(image: fs_render::Image, config: fs_config::EditorConfig) -> eframe::Result {
    eframe::run_native(
        "Flameshot Rust — Image editor",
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
            Ok(Box::new(preview::Preview::with_image(image, config)))
        }),
    )
}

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
