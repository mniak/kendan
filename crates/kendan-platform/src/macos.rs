use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyClass;
use objc2::{AnyThread, sel};
use objc2_app_kit::{NSEvent, NSScreen};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBlendMode, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo,
    CGImageByteOrderInfo, CGInterpolationQuality, CGPreflightScreenCaptureAccess,
    CGRequestScreenCaptureAccess, kCGColorSpaceSRGB,
};
use objc2_foundation::{NSArray, NSError, NSOperatingSystemVersion, NSProcessInfo};
use objc2_foundation::{NSNumber, ns_string};
use objc2_screen_capture_kit::{
    SCContentFilter, SCDisplay, SCScreenshotManager, SCShareableContent, SCStreamConfiguration,
    SCStreamErrorCode, SCStreamErrorDomain, SCWindow,
};

use crate::pixels::{layout, physical_dimension, unpremultiply};
use crate::{Capture, Monitor};

pub(crate) mod overlay;

pub fn monitor_at_cursor() -> Result<usize, String> {
    let mtm = objc2::MainThreadMarker::new()
        .ok_or_else(|| "Cursor monitor lookup requires the main thread".to_string())?;
    autoreleasepool(|_| {
        let cursor = NSEvent::mouseLocation();
        let display_id = NSScreen::screens(mtm)
            .iter()
            .find(|screen| {
                let frame = screen.frame();
                cursor.x >= frame.origin.x
                    && cursor.x <= frame.origin.x + frame.size.width
                    && cursor.y >= frame.origin.y
                    && cursor.y <= frame.origin.y + frame.size.height
            })
            .and_then(|screen| {
                screen
                    .deviceDescription()
                    .objectForKey(ns_string!("NSScreenNumber"))
            })
            .and_then(|value| {
                value
                    .downcast_ref::<NSNumber>()
                    .map(|value| value.unsignedIntValue())
            })
            .ok_or_else(|| "The cursor is outside every available display".to_string())?;
        with_content(move |content, sender| {
            let result = sorted_displays(content)
                .iter()
                // SAFETY: the display is retained by the shareable-content snapshot for this call.
                .position(|display| unsafe { display.displayID() } == display_id)
                .ok_or_else(|| "The cursor display changed while resolving it".to_string());
            let _ = sender.send(result);
        })
    })
}

const TIMEOUT: Duration = Duration::from_secs(15);
const PERMISSION_HELP: &str = "Screen Recording access is required. With cargo run, macOS may list the terminal host rather than Kendan. For a separate app identity, build with python3 scripts/bundle-macos.py and launch Kendan.app using open --args request-permission. Enable it in System Settings > Privacy & Security > Screen & System Audio Recording, then reopen the app.";

/// Checks screen-recording access without showing a system prompt.
pub fn screen_recording_allowed() -> Result<bool, String> {
    availability().map(|()| CGPreflightScreenCaptureAccess())
}

/// Explicitly asks macOS for screen-recording access, potentially showing a system prompt.
/// Call only in response to a permission command; capture itself never requests permission.
pub fn request_permission() -> Result<bool, String> {
    autoreleasepool(|_| {
        availability()?;
        Ok(CGRequestScreenCaptureAccess())
    })
}

/// Lists displays in ascending display-ID order, with physical-pixel dimensions.
pub fn monitors() -> Result<Vec<Monitor>, String> {
    with_content(|content, sender| {
        let result = sorted_displays(content)
            .iter()
            .map(|display| {
                let filter = display_filter(display);
                monitor_info(display, &filter)
            })
            .collect();
        let _ = sender.send(result);
    })
}

/// Captures synchronously; call before creating or showing the capture UI.
/// Indices use the same display-ID ordering as `monitors`, for an unchanged display topology.
pub fn capture_monitor(index: usize) -> Result<Capture, String> {
    with_content(move |content, sender| {
        let displays = sorted_displays(content);
        let Some(display) = displays.get(index) else {
            let _ = sender.send(Err(format!(
                "Monitor index {index} is out of range ({} available); list monitors again",
                displays.len()
            )));
            return;
        };
        let filter = display_filter(display);
        let monitor = match monitor_info(display, &filter) {
            Ok(monitor) => monitor,
            Err(error) => {
                let _ = sender.send(Err(error));
                return;
            }
        };
        // SAFETY: with_content checks macOS 14 availability before invoking this operation.
        // These setters predate macOS 14; the CFString is an immortal framework constant.
        let config = unsafe {
            let config = SCStreamConfiguration::new();
            config.setWidth(monitor.width as usize);
            config.setHeight(monitor.height as usize);
            config.setShowsCursor(false);
            config.setPixelFormat(u32::from_be_bytes(*b"BGRA"));
            config.setColorSpaceName(kCGColorSpaceSRGB);
            config
        };
        let completion = RcBlock::new(move |image: *mut CGImage, error: *mut NSError| {
            autoreleasepool(|_| {
                // SAFETY: ScreenCaptureKit owns these nullable callback arguments for this invocation.
                // The image is fully converted here; no borrowed native pointer crosses the channel.
                let result = unsafe {
                    if let Some(error) = error.as_ref() {
                        Err(native_error(error))
                    } else if let Some(image) = image.as_ref() {
                        image_to_capture(image).and_then(|mut capture| {
                            if capture.width == monitor.width && capture.height == monitor.height {
                                capture.display_id = monitor.id;
                                Ok(capture)
                            } else {
                                Err("Display dimensions changed during capture; list monitors and retry".into())
                            }
                        })
                    } else {
                        Err("ScreenCaptureKit completed without an image or an error".into())
                    }
                };
                let _ = sender.send(result);
            });
        });
        // SAFETY: macOS 14 and the screenshot selector are checked before this call. The API
        // retains its filter/configuration and copies the heap block for asynchronous completion.
        // The block owns all Rust state, including its sender, even if the receiver times out.
        unsafe {
            SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
                &filter,
                &config,
                Some(&completion),
            );
        }
    })
}

fn availability() -> Result<(), String> {
    let version = NSOperatingSystemVersion {
        majorVersion: 14,
        minorVersion: 0,
        patchVersion: 0,
    };
    if !NSProcessInfo::processInfo().isOperatingSystemAtLeastVersion(version) {
        return Err("Native screen capture requires macOS 14.0 (Sonoma) or later".into());
    }
    let class = AnyClass::get(c"SCScreenshotManager")
        .ok_or("ScreenCaptureKit screenshot API is unavailable; macOS 14.0 or later is required")?;
    if class
        .class_method(sel!(captureImageWithFilter:configuration:completionHandler:))
        .is_none()
    {
        return Err("ScreenCaptureKit screenshot API is unavailable on this system".into());
    }
    Ok(())
}

fn with_content<T: Send + 'static>(
    operation: impl Fn(&SCShareableContent, Sender<Result<T, String>>) + Send + Sync + 'static,
) -> Result<T, String> {
    let (sender, receiver) = mpsc::channel();
    let deadline = Instant::now() + TIMEOUT;
    std::thread::Builder::new().name("fs-screen-capture".into()).spawn(move || {
        autoreleasepool(|_| {
            if let Err(error) = availability() {
                let _ = sender.send(Err(error));
                return;
            }
            if !CGPreflightScreenCaptureAccess() {
                let _ = sender.send(Err(PERMISSION_HELP.into()));
                return;
            }
            let completion = RcBlock::new(move |content: *mut SCShareableContent, error: *mut NSError| {
                autoreleasepool(|_| {
                    if Instant::now() >= deadline { return; }
                    // SAFETY: callback arguments are nullable framework-owned objects, valid
                    // until this invocation returns. The operation never exports their pointers.
                    unsafe {
                        if let Some(error) = error.as_ref() {
                            let _ = sender.send(Err(native_error(error)));
                        } else if let Some(content) = content.as_ref() {
                            operation(content, sender.clone());
                        } else {
                            let _ = sender.send(Err("ScreenCaptureKit returned no shareable content".into()));
                        }
                    }
                });
            });
            // SAFETY: availability was checked above. The asynchronous API copies the block;
            // all captures are owned, Send + Sync Rust values, independent of this worker's stack.
            unsafe {
                SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(
                    false, true, &completion,
                );
            }
        });
    }).map_err(|error| format!("Could not start capture worker: {error}"))?;
    receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())).map_err(|error| -> String { match error {
        mpsc::RecvTimeoutError::Timeout => "ScreenCaptureKit did not complete within 15 seconds. Check screen recording permission and retry. The pending native request cannot be cancelled.".into(),
        mpsc::RecvTimeoutError::Disconnected => "ScreenCaptureKit ended without returning a result".into(),
    } })?
}

fn sorted_displays(content: &SCShareableContent) -> Vec<Retained<SCDisplay>> {
    // SAFETY: called only with live framework content after the macOS availability check.
    unsafe {
        let mut displays: Vec<_> = content.displays().iter().collect();
        displays.sort_by_key(|display| display.displayID());
        displays
    }
}

fn display_filter(display: &SCDisplay) -> Retained<SCContentFilter> {
    // SAFETY: the live display and typed empty exclusion array match this macOS 12.3 initializer.
    unsafe {
        SCContentFilter::initWithDisplay_excludingWindows(
            SCContentFilter::alloc(),
            display,
            &NSArray::<SCWindow>::new(),
        )
    }
}

fn monitor_info(display: &SCDisplay, filter: &SCContentFilter) -> Result<Monitor, String> {
    // SAFETY: macOS 14 availability was checked; both objects are live on this callback thread.
    let (id, rect, scale) = unsafe {
        (
            display.displayID(),
            filter.contentRect(),
            filter.pointPixelScale(),
        )
    };
    let width = physical_dimension(rect.size.width, f64::from(scale))?;
    let height = physical_dimension(rect.size.height, f64::from(scale))?;
    layout(width as usize, height as usize)?;
    Ok(Monitor { id, width, height })
}

fn native_error(error: &NSError) -> String {
    let domain = error.domain();
    let code = error.code();
    // SAFETY: this immutable framework constant is accessed only after availability checks.
    let permission_denied =
        unsafe { &*domain == SCStreamErrorDomain && code == SCStreamErrorCode::UserDeclined.0 };
    if permission_denied {
        format!(
            "{PERMISSION_HELP} ({domain}, {code}: {})",
            error.localizedDescription()
        )
    } else {
        format!(
            "ScreenCaptureKit failed ({domain}, {code}): {}",
            error.localizedDescription()
        )
    }
}

fn image_to_capture(image: &CGImage) -> Result<Capture, String> {
    let width = CGImage::width(Some(image));
    let height = CGImage::height(Some(image));
    let (stride, length) = layout(width, height)?;
    let mut rgba = Vec::new();
    rgba.try_reserve_exact(length)
        .map_err(|error| format!("Could not allocate screenshot: {error}"))?;
    rgba.resize(length, 0);
    // SAFETY: kCGColorSpaceSRGB is an immortal CoreGraphics constant available since macOS 10.5.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))
        .ok_or("Could not create the sRGB screenshot color space")?;
    // SAFETY: rgba provides exactly stride * height writable bytes and is not accessed or
    // reallocated until the context is dropped. 32-bit big-endian, alpha-last means RGBA bytes
    // on either CPU endianness. CoreGraphics handles source pitch, format and color conversion.
    let context = unsafe {
        CGBitmapContextCreate(
            rgba.as_mut_ptr().cast(),
            width,
            height,
            8,
            stride,
            Some(&space),
            CGImageByteOrderInfo::Order32Big.0 | CGImageAlphaInfo::PremultipliedLast.0,
        )
    }
    .ok_or("Could not create the screenshot RGBA bitmap context")?;
    CGContext::set_blend_mode(Some(&context), CGBlendMode::Copy);
    CGContext::set_interpolation_quality(Some(&context), CGInterpolationQuality::None);
    CGContext::draw_image(
        Some(&context),
        CGRect::new(
            CGPoint::new(0.0, 0.0),
            CGSize::new(width as f64, height as f64),
        ),
        Some(image),
    );
    CGContext::flush(Some(&context));
    drop(context);
    unpremultiply(&mut rgba);
    Ok(Capture {
        display_id: 0,
        width: width as u32,
        height: height as u32,
        rgba,
    })
}

#[cfg(test)]
mod tests;
