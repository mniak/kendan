use objc2_core_foundation::{CFData, CFRetained};
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGDataProvider, kCGColorSpaceLinearSRGB,
};

use super::*;

fn image(
    dimensions: (usize, usize),
    bits_per_pixel: usize,
    stride: usize,
    space: &CGColorSpace,
    format: u32,
    bytes: &[u8],
) -> CFRetained<CGImage> {
    assert!(bytes.len() >= stride * dimensions.1);
    let data = CFData::from_bytes(bytes);
    let provider = CGDataProvider::with_cf_data(Some(&data)).unwrap();
    // SAFETY: the provider owns a copy of sufficient bytes for the stated image layout.
    // No decode array is supplied; CoreGraphics retains the provider and color space.
    unsafe {
        CGImage::new(
            dimensions.0,
            dimensions.1,
            8,
            bits_per_pixel,
            stride,
            Some(space),
            CGBitmapInfo(format),
            Some(&provider),
            std::ptr::null(),
            false,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
        .unwrap()
    }
}

#[test]
fn converts_bgra_padded_rows_without_flipping_or_swapping_channels() {
    // SAFETY: this immutable CoreGraphics constant is available on all supported macOS versions.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB })).unwrap();
    let input = image(
        (2, 2),
        32,
        12,
        &space,
        CGImageByteOrderInfo::Order32Little.0 | CGImageAlphaInfo::PremultipliedFirst.0,
        &[
            0, 0, 255, 255, 0, 255, 0, 255, 77, 88, 99, 11, 255, 0, 0, 255, 128, 32, 64, 128, 66,
            55, 44, 22,
        ],
    );
    let capture = image_to_capture(&input).unwrap();
    assert_eq!((capture.width, capture.height), (2, 2));
    assert_eq!(
        capture.rgba,
        [
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 128, 64, 255, 128
        ]
    );
}

#[test]
fn converts_grayscale_to_opaque_rgba() {
    let space = CGColorSpace::new_device_gray().unwrap();
    let input = image(
        (2, 1),
        8,
        4,
        &space,
        CGImageAlphaInfo::None.0,
        &[0, 255, 73, 91],
    );
    let capture = image_to_capture(&input).unwrap();
    assert_eq!(capture.rgba, [0, 0, 0, 255, 255, 255, 255, 255]);
}

#[test]
fn color_manages_linear_rgb_to_srgb() {
    // SAFETY: the linear-sRGB constant predates the backend's macOS 14 minimum.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceLinearSRGB })).unwrap();
    let input = image(
        (1, 1),
        32,
        4,
        &space,
        CGImageByteOrderInfo::Order32Big.0 | CGImageAlphaInfo::PremultipliedLast.0,
        &[128, 128, 128, 255],
    );
    let capture = image_to_capture(&input).unwrap();
    for channel in &capture.rgba[..3] {
        assert!(
            (186..=190).contains(channel),
            "linear half intensity should encode near sRGB 188: {channel}"
        );
    }
    assert_eq!(capture.rgba[3], 255);
}
