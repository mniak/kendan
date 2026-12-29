#![forbid(unsafe_code)]

mod document;
mod effects;
mod image_editor;
mod live_blur;
mod overlay;
mod pin;
mod preview;
mod toolbar;

pub fn run_pin(image: kendan_render::Image) -> eframe::Result {
    kendan_render::render(&image, &[]).map_err(|error| eframe::Error::AppCreation(error.into()))?;
    eframe::run_native(
        "Kendan pin",
        eframe::NativeOptions {
            viewport: eframe::egui::ViewportBuilder::default()
                .with_visible(false)
                .with_transparent(true),
            ..Default::default()
        },
        Box::new(move |_| {
            let mut pins = pin::Pins::default();
            pins.add(image, 1.0, None);
            Ok(Box::new(pin::PinApp(pins)))
        }),
    )
}

pub fn run_capture_overlay(
    image: kendan_render::Image,
    config: kendan_config::EditorConfig,
    display_id: u32,
) -> eframe::Result {
    use raw_window_handle::HasWindowHandle;

    let geometry = kendan_platform::overlay_geometry(display_id)
        .map_err(|error| eframe::Error::AppCreation(error.into()))?;
    eframe::run_native(
        "Kendan capture",
        overlay::native_options(&geometry),
        Box::new(move |cc| {
            kendan_platform::configure_capture_overlay(cc.window_handle()?, display_id)?;
            cc.egui_ctx.set_zoom_factor(1.0);
            cc.egui_ctx
                .options_mut(|options| options.zoom_with_keyboard = false);
            egui_extras::install_image_loaders(&cc.egui_ctx);
            let editor = preview::Preview::capture_overlay(image, config, display_id)?;
            Ok(Box::new(editor))
        }),
    )
}

pub fn run_editor(
    image: kendan_render::Image,
    config: kendan_config::EditorConfig,
) -> eframe::Result {
    eframe::run_native(
        "Kendan — Image editor",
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
    run_preview_with_config(kendan_config::Config::default().editor().clone())
}

pub fn run_preview_with_config(config: kendan_config::EditorConfig) -> eframe::Result {
    eframe::run_native(
        "Kendan — Synthetic editor preview",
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
