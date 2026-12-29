const MAX_IMAGE_BYTES: usize = 256 * 1024 * 1024;

pub(crate) fn layout(width: usize, height: usize) -> Result<(usize, usize), String> {
    if width == 0 || height == 0 || width > u32::MAX as usize || height > u32::MAX as usize {
        return Err("Screen image has invalid dimensions".into());
    }
    let stride = width.checked_mul(4).ok_or("Screen row size overflow")?;
    let length = stride
        .checked_mul(height)
        .ok_or("Screen image size overflow")?;
    if length > MAX_IMAGE_BYTES {
        return Err("Screen image exceeds the 256 MiB per-buffer capture limit".into());
    }
    Ok((stride, length))
}

pub(crate) fn physical_dimension(points: f64, scale: f64) -> Result<u32, String> {
    let pixels = (points * scale).round();
    if !points.is_finite()
        || points <= 0.0
        || !scale.is_finite()
        || scale <= 0.0
        || !pixels.is_finite()
        || pixels < 1.0
        || pixels > u32::MAX as f64
    {
        return Err("ScreenCaptureKit returned invalid display dimensions or pixel scale".into());
    }
    Ok(pixels as u32)
}

pub(crate) fn unpremultiply(rgba: &mut [u8]) {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        if alpha == 0 {
            pixel[..3].fill(0);
        } else if alpha != 255 {
            for channel in &mut pixel[..3] {
                *channel = ((u32::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_alpha_handles_transparency_rounding_and_saturation() {
        let mut pixels = [10, 20, 30, 0, 64, 32, 128, 128, 255, 17, 2, 255, 2, 1, 0, 1];
        unpremultiply(&mut pixels);
        assert_eq!(
            pixels,
            [
                0, 0, 0, 0, 128, 64, 255, 128, 255, 17, 2, 255, 255, 255, 0, 1
            ]
        );
    }

    #[test]
    fn dimensions_are_physical_pixels() {
        assert_eq!(physical_dimension(1512.0, 2.0).unwrap(), 3024);
        assert_eq!(physical_dimension(1920.0, 1.0).unwrap(), 1920);
        for (points, scale) in [
            (0.0, 2.0),
            (-1.0, 1.0),
            (1.0, 0.0),
            (f64::NAN, 1.0),
            (1.0, f64::INFINITY),
            (u32::MAX as f64, 2.0),
        ] {
            assert!(physical_dimension(points, scale).is_err());
        }
    }

    #[test]
    fn layout_rejects_empty_overflowing_and_excessive_images() {
        assert_eq!(layout(3, 2).unwrap(), (12, 24));
        assert_eq!(layout(8192, 8192).unwrap(), (32768, 256 * 1024 * 1024));
        assert!(layout(8192, 8193).is_err());
        assert!(layout(0, 2).is_err());
        assert!(layout(2, 0).is_err());
        assert!(layout(usize::MAX, 2).is_err());
        assert!(layout(u32::MAX as usize, u32::MAX as usize).is_err());
        assert!(layout(20_000, 20_000).is_err());
    }
}
