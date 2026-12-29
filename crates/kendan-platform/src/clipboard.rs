const MAX_IMAGE_BYTES: usize = 256 * 1024 * 1024;

/// Copies top-to-bottom, tightly packed, straight-alpha RGBA pixels to the clipboard.
///
/// Dimensions must be nonzero, and `rgba` must contain exactly `width * height * 4`
/// bytes, at most 256 MiB. Validation finishes before accessing the clipboard.
///
/// On macOS, arboard 3.7 writes an `NSImage` synchronously with
/// `NSPasteboard::writeObjects`. The system pasteboard owns the written data, so
/// it remains available after this function drops its clipboard handle and the
/// application exits, until another clipboard write replaces it.
/// Other platforms currently return an unsupported-platform error.
///
/// # Errors
/// Returns an error for invalid input, unsupported platforms, or clipboard failures.
pub fn copy_image(width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    validate_image(width, height, rgba.len())?;
    write_image(width, height, rgba)
}

fn validate_image(width: u32, height: u32, length: usize) -> Result<(), String> {
    if width == 0 || height == 0 {
        return Err("Clipboard image dimensions must be nonzero".into());
    }
    let expected = usize::try_from(width)
        .ok()
        .zip(usize::try_from(height).ok())
        .and_then(|(width, height)| width.checked_mul(height))
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or("Clipboard image size overflow")?;
    if expected > MAX_IMAGE_BYTES {
        return Err("Clipboard image exceeds the 256 MiB per-buffer limit".into());
    }
    if length != expected {
        return Err(format!(
            "Clipboard RGBA buffer length mismatch: expected {expected} bytes, got {length}"
        ));
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn write_image(width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    let mut clipboard =
        arboard::Clipboard::new().map_err(|error| format!("Cannot open clipboard: {error}"))?;
    clipboard
        .set_image(arboard::ImageData {
            width: width as usize,
            height: height as usize,
            bytes: std::borrow::Cow::Borrowed(rgba),
        })
        .map_err(|error| format!("Cannot copy image to clipboard: {error}"))
}

#[cfg(not(target_os = "macos"))]
fn write_image(_width: u32, _height: u32, _rgba: &[u8]) -> Result<(), String> {
    Err("Image clipboard is currently supported only on macOS".into())
}

#[cfg(test)]
mod tests {
    use super::{MAX_IMAGE_BYTES, validate_image};

    #[test]
    fn accepts_exact_rgba_lengths() {
        assert_eq!(validate_image(1, 1, 4), Ok(()));
        assert_eq!(validate_image(3, 2, 24), Ok(()));
    }

    #[test]
    fn rejects_zero_dimensions() {
        for (width, height) in [(0, 0), (0, 1), (1, 0)] {
            assert!(validate_image(width, height, 0).is_err());
        }
    }

    #[test]
    fn rejects_missing_truncated_and_trailing_bytes() {
        for length in [0, 1, 23, 25, usize::MAX] {
            assert!(validate_image(3, 2, length).is_err());
        }
    }

    #[test]
    fn enforces_limit_without_allocating_image_buffers() {
        assert_eq!(validate_image(8192, 8192, MAX_IMAGE_BYTES), Ok(()));
        assert_eq!(validate_image(67_108_864, 1, MAX_IMAGE_BYTES), Ok(()));
        assert!(validate_image(67_108_865, 1, MAX_IMAGE_BYTES + 4).is_err());
        assert!(validate_image(8192, 8193, MAX_IMAGE_BYTES + 32768).is_err());
    }

    #[test]
    fn rejects_overflowing_dimensions() {
        assert!(validate_image(u32::MAX, u32::MAX, 0).is_err());
        assert!(validate_image(u32::MAX, u32::MAX, usize::MAX).is_err());
        assert!(validate_image(u32::MAX, 1, 4).is_err());
    }
}
