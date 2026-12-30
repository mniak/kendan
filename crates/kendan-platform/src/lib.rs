/// Top-to-bottom, tightly packed, straight-alpha sRGB RGBA in physical pixels.
/// Native captures are limited to 256 MiB per pixel buffer, not per process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capture {
    pub display_id: u32,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[cfg(any(target_os = "macos", test))]
mod pixels;

mod clipboard;
pub use clipboard::copy_image;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monitor {
    pub id: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverlayGeometry {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub scale: f64,
}

#[cfg(target_os = "macos")]
mod macos;

#[cfg(target_os = "macos")]
pub use macos::{
    capture_monitor, monitor_at_cursor, monitors, request_permission, screen_recording_allowed,
};

#[cfg(target_os = "macos")]
pub use macos::overlay::{configure_capture_overlay, overlay_geometry, set_capture_overlay_level};

#[cfg(not(target_os = "macos"))]
pub fn configure_capture_overlay(
    _handle: raw_window_handle::WindowHandle<'_>,
    _display_id: u32,
) -> Result<(), String> {
    Err("Native capture overlays are currently supported only on macOS".into())
}

#[cfg(not(target_os = "macos"))]
pub fn overlay_geometry(_display_id: u32) -> Result<OverlayGeometry, String> {
    Err("Native capture overlays are currently supported only on macOS".into())
}

#[cfg(not(target_os = "macos"))]
pub fn set_capture_overlay_level(
    _handle: raw_window_handle::WindowHandle<'_>,
    _elevated: bool,
) -> Result<(), String> {
    Err("Native capture overlays are currently supported only on macOS".into())
}

#[cfg(not(target_os = "macos"))]
pub fn monitors() -> Result<Vec<Monitor>, String> {
    Err("Screen capture is currently supported only on macOS 14.0 or later".into())
}

#[cfg(not(target_os = "macos"))]
pub fn capture_monitor(_index: usize) -> Result<Capture, String> {
    Err("Screen capture is currently supported only on macOS 14.0 or later".into())
}

#[cfg(not(target_os = "macos"))]
pub fn screen_recording_allowed() -> Result<bool, String> {
    Err("Screen capture is currently supported only on macOS 14.0 or later".into())
}

#[cfg(not(target_os = "macos"))]
pub fn request_permission() -> Result<bool, String> {
    Err("Screen capture is currently supported only on macOS 14.0 or later".into())
}
