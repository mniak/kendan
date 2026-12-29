use tiny_skia::PixmapMut;

use crate::{
    Annotation, Image, Tool, buffer, crop, image_size, render, validate_annotation, validate_image,
};

#[derive(Clone, Copy)]
struct Bounds {
    left: u32,
    top: u32,
    right: u32,
    bottom: u32,
}

impl Bounds {
    fn region(annotation: &Annotation, width: u32, height: u32) -> Option<Self> {
        let a = annotation.points[0];
        let b = annotation.points[1];
        if a.x == b.x || a.y == b.y {
            return None;
        }
        let bounds = Self {
            left: a.x.min(b.x).floor().clamp(0.0, width as f32) as u32,
            top: a.y.min(b.y).floor().clamp(0.0, height as f32) as u32,
            right: a.x.max(b.x).ceil().clamp(0.0, width as f32) as u32,
            bottom: a.y.max(b.y).ceil().clamp(0.0, height as f32) as u32,
        };
        (bounds.left < bounds.right && bounds.top < bounds.bottom).then_some(bounds)
    }

    fn expanded(self, radius: u32, width: u32, height: u32) -> Self {
        Self {
            left: self.left.saturating_sub(radius),
            top: self.top.saturating_sub(radius),
            right: self.right.saturating_add(radius).min(width),
            bottom: self.bottom.saturating_add(radius).min(height),
        }
    }

    fn intersection(self, other: Self) -> Option<Self> {
        let result = Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        };
        (result.left < result.right && result.top < result.bottom).then_some(result)
    }

    fn union(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

fn radius(annotation: &Annotation) -> u32 {
    annotation.thickness.clamp(1.0, 30.0).ceil() as u32
}

pub fn blur_patch(
    base: &Image,
    annotations_before: &[Annotation],
    blur: &Annotation,
) -> Result<(Image, u32, u32), String> {
    validate_image(base)?;
    validate_annotation(blur)?;
    if blur.tool != Tool::Blur {
        return Err("Blur patch requires a blur annotation".into());
    }
    for annotation in annotations_before {
        validate_annotation(annotation)?;
    }
    let target = Bounds::region(blur, base.width, base.height)
        .ok_or("Blur region does not intersect the image")?;
    let mut needed = target.expanded(radius(blur), base.width, base.height);
    for annotation in annotations_before.iter().rev() {
        if annotation.tool == Tool::Blur
            && let Some(region) = Bounds::region(annotation, base.width, base.height)
            && let Some(overlap) = needed.intersection(region)
        {
            needed = needed.union(overlap.expanded(radius(annotation), base.width, base.height));
        }
    }
    let cropped = crop(
        base,
        needed.left,
        needed.top,
        needed.right - needed.left,
        needed.bottom - needed.top,
    )?;
    let shifted: Vec<_> = annotations_before
        .iter()
        .chain(std::iter::once(blur))
        .map(|annotation| {
            let mut annotation = annotation.clone();
            for point in &mut annotation.points {
                point.x -= needed.left as f32;
                point.y -= needed.top as f32;
            }
            annotation
        })
        .collect();
    let composite = render(&cropped, &shifted)?;
    let patch = crop(
        &composite,
        target.left - needed.left,
        target.top - needed.top,
        target.right - target.left,
        target.bottom - target.top,
    )?;
    Ok((patch, target.left, target.top))
}

pub(super) fn draw_blur(pixmap: &mut PixmapMut<'_>, annotation: &Annotation) -> Result<(), String> {
    let width = pixmap.width();
    let height = pixmap.height();
    let Some(region) = Bounds::region(annotation, width, height) else {
        return Ok(());
    };
    let radius = radius(annotation);
    let sigma = (annotation.thickness.clamp(1.0, 30.0) / 3.0).max(0.5);
    let kernel: Vec<f32> = (-(radius as i32)..=radius as i32)
        .map(|distance| (-(distance as f32).powi(2) / (2.0 * sigma * sigma)).exp())
        .collect();
    let weight: f32 = kernel.iter().sum();
    let padded = region.expanded(radius, width, height);
    let patch_width = region.right - region.left;
    let mut horizontal = buffer(image_size(patch_width, padded.bottom - padded.top)?)?;
    let source = pixmap.data_mut();
    for y in padded.top..padded.bottom {
        for x in region.left..region.right {
            let mut channels = [0.0; 4];
            for (index, value) in kernel.iter().enumerate() {
                let sample_x =
                    (x as i64 + index as i64 - radius as i64).clamp(0, width as i64 - 1) as usize;
                let offset = (y as usize * width as usize + sample_x) * 4;
                for channel in 0..4 {
                    channels[channel] += source[offset + channel] as f32 * value;
                }
            }
            let offset = (((y - padded.top) * patch_width + x - region.left) * 4) as usize;
            for channel in 0..4 {
                horizontal[offset + channel] = (channels[channel] / weight).round() as u8;
            }
        }
    }
    let target = pixmap.data_mut();
    for y in region.top..region.bottom {
        for x in region.left..region.right {
            let mut channels = [0.0; 4];
            for (index, value) in kernel.iter().enumerate() {
                let sample_y =
                    (y as i64 + index as i64 - radius as i64).clamp(0, height as i64 - 1) as u32;
                let offset =
                    (((sample_y - padded.top) * patch_width + x - region.left) * 4) as usize;
                for channel in 0..4 {
                    channels[channel] += horizontal[offset + channel] as f32 * value;
                }
            }
            let offset = ((y * width + x) * 4) as usize;
            for channel in 0..4 {
                target[offset + channel] = (channels[channel] / weight).round() as u8;
            }
        }
    }
    Ok(())
}
