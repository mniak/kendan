use tiny_skia::{
    BlendMode, FillRule, LineCap, Paint, PathBuilder, PixmapMut, Rect, Stroke, Transform,
};

use crate::{
    Annotation, Image, Tool, blur_patch, crop, render, stroke_path, validate_annotation,
    validate_image,
};

pub(super) fn region(
    annotation: &Annotation,
    width: u32,
    height: u32,
) -> Option<(u32, u32, u32, u32)> {
    let a = annotation.points[0];
    let b = annotation.points[1];
    if a.x == b.x || a.y == b.y {
        return None;
    }
    clipped(
        a.x.min(b.x),
        a.y.min(b.y),
        a.x.max(b.x),
        a.y.max(b.y),
        width,
        height,
    )
}

fn clipped(
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    width: u32,
    height: u32,
) -> Option<(u32, u32, u32, u32)> {
    let left = left.floor().clamp(0.0, width as f32) as u32;
    let top = top.floor().clamp(0.0, height as f32) as u32;
    let right = right.ceil().clamp(0.0, width as f32) as u32;
    let bottom = bottom.ceil().clamp(0.0, height as f32) as u32;
    (left < right && top < bottom).then_some((left, top, right, bottom))
}

pub(super) fn invert(image: &mut Image, annotation: &Annotation) {
    let Some((left, top, right, bottom)) = region(annotation, image.width, image.height) else {
        return;
    };
    for y in top..bottom {
        let start = ((y * image.width + left) * 4) as usize;
        let end = ((y * image.width + right) * 4) as usize;
        for pixel in image.rgba[start..end].as_chunks_mut::<4>().0 {
            for channel in &mut pixel[..3] {
                *channel = 255 - *channel;
            }
        }
    }
}

pub(super) fn draw_marker(
    pixmap: &mut PixmapMut<'_>,
    annotation: &Annotation,
) -> Result<(), String> {
    let mut paint = Paint {
        anti_alias: true,
        blend_mode: BlendMode::Multiply,
        ..Paint::default()
    };
    let [r, g, b, a] = annotation.color;
    paint.set_color(
        tiny_skia::Color::from_rgba(
            r as f32 / 255.0,
            g as f32 / 255.0,
            b as f32 / 255.0,
            a as f32 / 255.0 * 0.35,
        )
        .unwrap(),
    );
    let size = annotation.thickness + 14.0;
    let a = annotation.points[0];
    let b = annotation.points[1];
    if a == b {
        let rect = Rect::from_xywh(a.x - size / 2.0, a.y - size / 2.0, size, size)
            .ok_or("Cannot construct marker bounds")?;
        pixmap.fill_rect(rect, &paint, Transform::identity(), None);
        return Ok(());
    }
    let mut path = PathBuilder::new();
    path.move_to(a.x, a.y);
    path.line_to(b.x, b.y);
    stroke_path(
        pixmap,
        path,
        &paint,
        &Stroke {
            width: size,
            line_cap: LineCap::Square,
            ..Stroke::default()
        },
    )
}

pub(super) fn draw_filled_rectangle(
    pixmap: &mut PixmapMut<'_>,
    annotation: &Annotation,
) -> Result<(), String> {
    let size = annotation.thickness;
    let offset = if size == 0.0 {
        0.0
    } else {
        (size / 2.0).floor() + 1.0
    };
    let a = annotation.points[0];
    let b = annotation.points[1];
    let left = a.x.min(b.x) - offset;
    let top = a.y.min(b.y) - offset;
    let right = a.x.max(b.x) + offset;
    let bottom = a.y.max(b.y) + offset;
    if left == right || top == bottom {
        return Ok(());
    }
    let rx = size.min((right - left) / 2.0);
    let ry = size.min((bottom - top) / 2.0);
    let k = 0.552_284_8;
    let mut path = PathBuilder::new();
    path.move_to(left + rx, top);
    path.line_to(right - rx, top);
    path.cubic_to(
        right - rx + rx * k,
        top,
        right,
        top + ry - ry * k,
        right,
        top + ry,
    );
    path.line_to(right, bottom - ry);
    path.cubic_to(
        right,
        bottom - ry + ry * k,
        right - rx + rx * k,
        bottom,
        right - rx,
        bottom,
    );
    path.line_to(left + rx, bottom);
    path.cubic_to(
        left + rx - rx * k,
        bottom,
        left,
        bottom - ry + ry * k,
        left,
        bottom - ry,
    );
    path.line_to(left, top + ry);
    path.cubic_to(
        left,
        top + ry - ry * k,
        left + rx - rx * k,
        top,
        left + rx,
        top,
    );
    path.close();
    let path = path.finish().ok_or("Cannot construct filled rectangle")?;
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    let [r, g, b, a] = annotation.color;
    paint.set_color_rgba8(r, g, b, a);
    pixmap.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );
    Ok(())
}

pub fn effect_patch(
    base: &Image,
    before: &[Annotation],
    annotation: &Annotation,
) -> Result<(Image, u32, u32), String> {
    validate_image(base)?;
    validate_annotation(annotation)?;
    for previous in before {
        validate_annotation(previous)?;
    }
    if matches!(annotation.tool, Tool::Blur | Tool::Pixelate) {
        return blur_patch(base, before, annotation);
    }
    let bounds = match annotation.tool {
        Tool::Invert => region(annotation, base.width, base.height),
        Tool::Number(_) | Tool::NumberStyled { .. } => {
            let (stamp, x, y) = crate::number_patch(annotation)?;
            clipped(
                x as f32,
                y as f32,
                x as f32 + stamp.width as f32,
                y as f32 + stamp.height as f32,
                base.width,
                base.height,
            )
        }
        Tool::Text => {
            let stamp = crate::text_stamp(
                annotation.text.as_deref().unwrap(),
                annotation.color,
                annotation.thickness,
            )?;
            let x = (annotation.points[0].x + 0.5).floor();
            let y = (annotation.points[0].y + 0.5).floor();
            clipped(
                x,
                y,
                x + stamp.width as f32,
                y + stamp.height as f32,
                base.width,
                base.height,
            )
        }
        _ => {
            let padding = match annotation.tool {
                Tool::Arrow | Tool::ArrowStyled { .. } => 18.0 + annotation.thickness * 4.0,
                Tool::Marker => {
                    (annotation.thickness + 14.0) * std::f32::consts::FRAC_1_SQRT_2 + 2.0
                }
                _ => annotation.thickness + 2.0,
            };
            let left = annotation
                .points
                .iter()
                .map(|p| p.x)
                .fold(f32::INFINITY, f32::min);
            let top = annotation
                .points
                .iter()
                .map(|p| p.y)
                .fold(f32::INFINITY, f32::min);
            let right = annotation
                .points
                .iter()
                .map(|p| p.x)
                .fold(f32::NEG_INFINITY, f32::max);
            let bottom = annotation
                .points
                .iter()
                .map(|p| p.y)
                .fold(f32::NEG_INFINITY, f32::max);
            clipped(
                left - padding,
                top - padding,
                right + padding,
                bottom + padding,
                base.width,
                base.height,
            )
        }
    };
    let (left, top, right, bottom) = bounds.ok_or("Effect region does not intersect the image")?;
    let mut annotations = before.to_vec();
    annotations.push(annotation.clone());
    let composite = render(base, &annotations)?;
    Ok((
        crop(&composite, left, top, right - left, bottom - top)?,
        left,
        top,
    ))
}
