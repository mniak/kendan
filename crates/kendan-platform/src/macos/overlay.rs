use objc2::MainThreadMarker;
use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSScreen, NSView, NSWindow,
    NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowStyleMask, NSWindowTabbingMode,
};
use objc2_core_foundation::CGRect;
use objc2_core_graphics::{CGDisplayBounds, CGMainDisplayID};
use objc2_foundation::{NSNumber, ns_string};
use raw_window_handle::{RawWindowHandle, WindowHandle};

use crate::OverlayGeometry;

const OVERLAY_LEVEL: isize = 26;

/// Configures a hidden eframe window on the main thread without showing or activating it.
/// The borrowed handle keeps its NSView valid for this call; no native handle is stored.
pub fn configure_capture_overlay(handle: WindowHandle<'_>, display_id: u32) -> Result<(), String> {
    let mtm = main_thread()?;
    autoreleasepool(|_| {
        let window = native_window(handle, mtm)?;
        if window.isVisible() {
            return Err("Configure the capture overlay before showing its window".into());
        }
        if window.styleMask().contains(NSWindowStyleMask::FullScreen) {
            return Err("The capture overlay must not be created in a fullscreen Space".into());
        }
        let screen = screen_for_display(display_id, mtm)?;
        checked_geometry(&screen, display_id, mtm)?;
        let frame = screen.frame();

        window.setStyleMask(NSWindowStyleMask::Borderless);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::Transient
                | NSWindowCollectionBehavior::IgnoresCycle
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::FullScreenDisallowsTiling
                | NSWindowCollectionBehavior::MoveToActiveSpace,
        );
        window.setTabbingMode(NSWindowTabbingMode::Disallowed);
        window.setAnimationBehavior(NSWindowAnimationBehavior::None);
        window.setHasShadow(false);
        window.setMovable(false);
        window.setMovableByWindowBackground(false);
        window.setExcludedFromWindowsMenu(true);
        window.setHidesOnDeactivate(false);
        window.setIgnoresMouseEvents(false);
        window.setAcceptsMouseMovedEvents(true);
        window.setLevel(OVERLAY_LEVEL);
        window.setMinSize(frame.size);
        window.setMaxSize(frame.size);
        window.setFrame_display(frame, false);

        NSApplication::sharedApplication(mtm)
            .setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        Ok(())
    })
}

/// Returns top-left global logical coordinates and the matched screen's backing scale.
/// Call on the main thread; this only reads display geometry and never captures a screen.
pub fn overlay_geometry(display_id: u32) -> Result<OverlayGeometry, String> {
    let mtm = main_thread()?;
    autoreleasepool(|_| {
        let screen = screen_for_display(display_id, mtm)?;
        checked_geometry(&screen, display_id, mtm)
    })
}

/// Lowers the overlay to normal level for a native dialog, or restores level 26 afterward.
/// Call on the main thread with a live borrowed handle; no native handle is stored.
pub fn set_capture_overlay_level(handle: WindowHandle<'_>, elevated: bool) -> Result<(), String> {
    let mtm = main_thread()?;
    autoreleasepool(|_| {
        native_window(handle, mtm)?.setLevel(if elevated { OVERLAY_LEVEL } else { 0 });
        Ok(())
    })
}

fn main_thread() -> Result<MainThreadMarker, String> {
    MainThreadMarker::new().ok_or_else(|| "Capture overlay APIs require the main thread".into())
}

fn native_window(
    handle: WindowHandle<'_>,
    _mtm: MainThreadMarker,
) -> Result<Retained<NSWindow>, String> {
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return Err("The capture overlay requires an AppKit window handle".into());
    };
    // SAFETY: WindowHandle guarantees a live NSView throughout the borrow. The marker
    // proves main-thread access, and the view reference never escapes this call.
    let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    view.window()
        .ok_or_else(|| "The capture overlay NSView is not attached to an NSWindow".into())
}

fn screen_for_display(
    display_id: u32,
    mtm: MainThreadMarker,
) -> Result<Retained<NSScreen>, String> {
    if display_id == 0 {
        return Err("The capture has no native display ID".into());
    }
    for screen in NSScreen::screens(mtm) {
        let description = screen.deviceDescription();
        let Some(number) = description.objectForKey(ns_string!("NSScreenNumber")) else {
            continue;
        };
        if number
            .downcast_ref::<NSNumber>()
            .is_some_and(|number| number.unsignedIntValue() == display_id)
        {
            return Ok(screen);
        }
    }
    Err(format!(
        "Captured display {display_id} is no longer available; capture again"
    ))
}

fn checked_geometry(
    screen: &NSScreen,
    display_id: u32,
    mtm: MainThreadMarker,
) -> Result<OverlayGeometry, String> {
    let primary = screen_for_display(CGMainDisplayID(), mtm)?;
    geometry_from_frames(
        CGDisplayBounds(display_id),
        screen.frame(),
        primary.frame(),
        screen.backingScaleFactor(),
    )
}

fn geometry_from_frames(
    bounds: CGRect,
    frame: CGRect,
    primary: CGRect,
    scale: f64,
) -> Result<OverlayGeometry, String> {
    let rects = [bounds, frame, primary];
    if !scale.is_finite()
        || scale <= 0.0
        || rects.iter().any(|rect| {
            !rect.origin.x.is_finite()
                || !rect.origin.y.is_finite()
                || !rect.size.width.is_finite()
                || !rect.size.height.is_finite()
                || rect.size.width <= 0.0
                || rect.size.height <= 0.0
        })
    {
        return Err("The captured display returned invalid native geometry".into());
    }
    let expected_x = frame.origin.x - primary.origin.x;
    let expected_y = primary.origin.y + primary.size.height - frame.origin.y - frame.size.height;
    if [
        bounds.origin.x - expected_x,
        bounds.origin.y - expected_y,
        bounds.size.width - frame.size.width,
        bounds.size.height - frame.size.height,
    ]
    .iter()
    .any(|difference| !difference.is_finite() || difference.abs() > 1.0)
    {
        return Err(
            "Display geometry changed or its native screen mapping disagrees; capture again".into(),
        );
    }
    Ok(OverlayGeometry {
        x: bounds.origin.x,
        y: bounds.origin.y,
        width: bounds.size.width,
        height: bounds.size.height,
        scale,
    })
}

#[cfg(test)]
mod tests {
    use objc2_core_foundation::{CGPoint, CGSize};

    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> CGRect {
        CGRect::new(CGPoint::new(x, y), CGSize::new(width, height))
    }

    #[test]
    fn retina_geometry_keeps_logical_full_screen_dimensions() {
        let frame = rect(0.0, 0.0, 1512.0, 982.0);
        assert_eq!(
            geometry_from_frames(frame, frame, frame, 2.0).unwrap(),
            OverlayGeometry {
                x: 0.0,
                y: 0.0,
                width: 1512.0,
                height: 982.0,
                scale: 2.0,
            }
        );
    }

    #[test]
    fn maps_displays_left_above_and_below_primary_without_scaling_origins() {
        let primary = rect(0.0, 0.0, 1512.0, 982.0);
        for (bounds, frame, scale) in [
            (
                rect(-1920.0, 0.0, 1920.0, 1080.0),
                rect(-1920.0, -98.0, 1920.0, 1080.0),
                1.0,
            ),
            (
                rect(100.0, -900.0, 1440.0, 900.0),
                rect(100.0, 982.0, 1440.0, 900.0),
                2.0,
            ),
            (
                rect(1512.0, 982.0, 1920.0, 1080.0),
                rect(1512.0, -1080.0, 1920.0, 1080.0),
                1.0,
            ),
        ] {
            let geometry = geometry_from_frames(bounds, frame, primary, scale).unwrap();
            assert_eq!((geometry.x, geometry.y), (bounds.origin.x, bounds.origin.y));
            assert_eq!(
                (geometry.width, geometry.height),
                (frame.size.width, frame.size.height)
            );
            assert_eq!(geometry.scale, scale);
        }
    }

    #[test]
    fn rejects_stale_mismatched_and_invalid_geometry() {
        let frame = rect(0.0, 0.0, 1512.0, 982.0);
        for bounds in [
            rect(1920.0, 0.0, 1512.0, 982.0),
            rect(0.0, 0.0, 3024.0, 1964.0),
            rect(0.0, 25.0, 1512.0, 957.0),
            rect(0.0, 0.0, 0.0, 982.0),
            rect(f64::NAN, 0.0, 1512.0, 982.0),
        ] {
            assert!(geometry_from_frames(bounds, frame, frame, 2.0).is_err());
        }
        for scale in [0.0, -1.0, f64::INFINITY, f64::NAN] {
            assert!(geometry_from_frames(frame, frame, frame, scale).is_err());
        }
    }
}
