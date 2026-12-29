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

struct PixelGrid {
    left: i64,
    top: i64,
    size: i64,
}

impl PixelGrid {
    fn new(annotation: &Annotation) -> Self {
        let a = annotation.points[0];
        let b = annotation.points[1];
        Self {
            left: a.x.min(b.x).floor() as i64,
            top: a.y.min(b.y).floor() as i64,
            size: annotation.thickness.clamp(2.0, 64.0).ceil() as i64,
        }
    }

    fn start(&self, coordinate: u32, origin: i64) -> i64 {
        origin + (i64::from(coordinate) - origin).div_euclid(self.size) * self.size
    }

    fn covering(&self, bounds: Bounds, region: Bounds) -> Bounds {
        Bounds {
            left: self
                .start(bounds.left, self.left)
                .max(i64::from(region.left)) as u32,
            top: self.start(bounds.top, self.top).max(i64::from(region.top)) as u32,
            right: (self.start(bounds.right - 1, self.left) + self.size)
                .min(i64::from(region.right)) as u32,
            bottom: (self.start(bounds.bottom - 1, self.top) + self.size)
                .min(i64::from(region.bottom)) as u32,
        }
    }
}

pub fn blur_patch(
    base: &Image,
    annotations_before: &[Annotation],
    blur: &Annotation,
) -> Result<(Image, u32, u32), String> {
    validate_image(base)?;
    validate_annotation(blur)?;
    if !matches!(blur.tool, Tool::Blur | Tool::Pixelate) {
        return Err("Blur patch requires a blur or pixelate annotation".into());
    }
    for annotation in annotations_before {
        validate_annotation(annotation)?;
    }
    let target = Bounds::region(blur, base.width, base.height)
        .ok_or("Blur region does not intersect the image")?;
    let mut needed = if blur.tool == Tool::Blur {
        target.expanded(radius(blur), base.width, base.height)
    } else {
        target
    };
    for annotation in annotations_before.iter().rev() {
        if matches!(annotation.tool, Tool::Blur | Tool::Pixelate)
            && let Some(region) = Bounds::region(annotation, base.width, base.height)
            && let Some(overlap) = needed.intersection(region)
        {
            let sources = if annotation.tool == Tool::Blur {
                overlap.expanded(radius(annotation), base.width, base.height)
            } else {
                PixelGrid::new(annotation).covering(overlap, region)
            };
            needed = needed.union(sources);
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

pub(super) fn draw_pixelate(
    pixmap: &mut PixmapMut<'_>,
    annotation: &Annotation,
) -> Result<(), String> {
    let width = pixmap.width();
    let Some(region) = Bounds::region(annotation, width, pixmap.height()) else {
        return Ok(());
    };
    let grid = PixelGrid::new(annotation);
    let data = pixmap.data_mut();
    let mut top = region.top;
    while top < region.bottom {
        let bottom = (grid.start(top, grid.top) + grid.size).min(i64::from(region.bottom)) as u32;
        let mut left = region.left;
        while left < region.right {
            let right =
                (grid.start(left, grid.left) + grid.size).min(i64::from(region.right)) as u32;
            let mut channels = [0u32; 4];
            let count = (right - left) * (bottom - top);
            for y in top..bottom {
                let start = ((y * width + left) * 4) as usize;
                let end = ((y * width + right) * 4) as usize;
                for pixel in data[start..end].as_chunks::<4>().0 {
                    for channel in 0..4 {
                        channels[channel] += u32::from(pixel[channel]);
                    }
                }
            }
            let average = channels.map(|sum| ((sum + count / 2) / count) as u8);
            for y in top..bottom {
                let start = ((y * width + left) * 4) as usize;
                let end = ((y * width + right) * 4) as usize;
                for pixel in data[start..end].as_chunks_mut::<4>().0 {
                    *pixel = average;
                }
            }
            left = right;
        }
        top = bottom;
    }
    Ok(())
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
