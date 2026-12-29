use eframe::egui::{ViewportBuilder, WindowLevel};

pub(crate) fn native_options(geometry: &kendan_platform::OverlayGeometry) -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_position([geometry.x as f32, geometry.y as f32])
            .with_inner_size([geometry.width as f32, geometry.height as f32])
            .with_decorations(false)
            .with_resizable(false)
            .with_fullscreen(false)
            .with_maximized(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_active(true)
            .with_clamp_size_to_monitor_size(false)
            .with_visible(false),
        centered: false,
        persist_window: false,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    #[test]
    fn overlay_keeps_negative_display_origin_and_retina_logical_bounds() {
        let options = native_options(&kendan_platform::OverlayGeometry {
            x: -1920.0,
            y: -180.0,
            width: 1920.0,
            height: 1080.0,
            scale: 2.0,
        });
        assert_eq!(options.viewport.position, Some(pos2(-1920.0, -180.0)));
        assert_eq!(options.viewport.inner_size, Some(vec2(1920.0, 1080.0)));
        assert_eq!(options.viewport.min_inner_size, None);
        assert_eq!(options.viewport.decorations, Some(false));
        assert_eq!(options.viewport.resizable, Some(false));
        assert_eq!(options.viewport.fullscreen, Some(false));
        assert_eq!(options.viewport.visible, Some(false));
        assert_eq!(options.viewport.active, Some(true));
        assert_eq!(options.viewport.clamp_size_to_monitor_size, Some(false));
        assert_eq!(
            options.viewport.window_level,
            Some(WindowLevel::AlwaysOnTop)
        );
        assert!(!options.centered);
        assert!(!options.persist_window);
    }
}
