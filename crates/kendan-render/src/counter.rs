use ab_glyph::{Font, ScaleFont, point};
use tiny_skia::{
    ColorU8, FillRule, LineJoin, Paint, PathBuilder, PixmapMut, PixmapPaint, PixmapRef,
    PremultipliedColorU8, Stroke, Transform,
};

use crate::{Annotation, Image, Point, Tool, buffer, image_size, number, validate_annotation};

pub fn number_stamp_styled(
    number: u32,
    color: [u8; 4],
    thickness: f32,
    outline: bool,
) -> Result<Image, String> {
    let annotation = Annotation {
        tool: Tool::NumberStyled { number, outline },
        points: vec![Point { x: 0.0, y: 0.0 }; 2],
        color,
        thickness,
        text: None,
    };
    number_patch(&annotation).map(|(image, _, _)| image)
}

pub fn number_patch(annotation: &Annotation) -> Result<(Image, i32, i32), String> {
    validate_annotation(annotation)?;
    let (number, outline) = match annotation.tool {
        Tool::Number(number) => {
            let stamp = crate::number_stamp(number, annotation.color, annotation.thickness)?;
            let x = (annotation.points[0].x - stamp.width as f32 / 2.0 + 0.5).floor() as i32;
            let y = (annotation.points[0].y - stamp.height as f32 / 2.0 + 0.5).floor() as i32;
            return Ok((stamp, x, y));
        }
        Tool::NumberStyled { number, outline } => (number, outline),
        _ => return Err("Number patch requires a number annotation".into()),
    };
    let center = annotation.points[0];
    let tip = annotation.points[1];
    let radius = annotation.thickness + 15.0;
    let distance = (tip.x - center.x).hypot(tip.y - center.y);
    let pointer = distance > radius;
    let padding = 4.0;
    let left = (center.x - radius).min(if pointer { tip.x } else { center.x }) - padding;
    let top = (center.y - radius).min(if pointer { tip.y } else { center.y }) - padding;
    let right = (center.x + radius).max(if pointer { tip.x } else { center.x }) + padding;
    let bottom = (center.y + radius).max(if pointer { tip.y } else { center.y }) + padding;
    let x = left.floor() as i32;
    let y = top.floor() as i32;
    let width = (right.ceil() - left.floor()) as u32;
    let height = (bottom.ceil() - top.floor()) as u32;
    let mut rgba = buffer(image_size(width, height)?)?;
    let cx = center.x - x as f32;
    let cy = center.y - y as f32;
    let [r, g, b, a] = annotation.color;
    let contrast = if 0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * (b as f32) < 128.0 {
        255
    } else {
        0
    };
    {
        let mut pixmap = PixmapMut::from_bytes(&mut rgba, width, height)
            .ok_or("Cannot construct number patch")?;
        let mut paint = Paint {
            anti_alias: true,
            ..Paint::default()
        };
        paint.set_color_rgba8(r, g, b, a);
        if pointer {
            let nx = (tip.y - center.y) / distance * radius;
            let ny = -(tip.x - center.x) / distance * radius;
            let px = (center.x + nx).round() - center.x;
            let py = (center.y + ny).round() - center.y;
            let mut path = PathBuilder::new();
            path.move_to(cx, cy);
            path.line_to(cx + px, cy + py);
            path.line_to(tip.x - x as f32, tip.y - y as f32);
            path.line_to(cx - px, cy - py);
            path.close();
            let path = path.finish().ok_or("Cannot construct number pointer")?;
            pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
            pixmap.stroke_path(
                &path,
                &paint,
                &Stroke {
                    width: 1.0,
                    line_join: LineJoin::Bevel,
                    ..Stroke::default()
                },
                Transform::identity(),
                None,
            );
        }
        if outline {
            let outer = PathBuilder::from_circle(cx, cy, radius + 2.0)
                .ok_or("Cannot construct number outline")?;
            let opposite = 255 - contrast;
            paint.set_color_rgba8(opposite, opposite, opposite, 255);
            pixmap.fill_path(
                &outer,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
            paint.set_color_rgba8(contrast, contrast, contrast, 255);
            pixmap.stroke_path(
                &outer,
                &paint,
                &Stroke::default(),
                Transform::identity(),
                None,
            );
        }
        let circle =
            PathBuilder::from_circle(cx, cy, radius).ok_or("Cannot construct number circle")?;
        paint.set_color_rgba8(r, g, b, a);
        pixmap.fill_path(
            &circle,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
        if outline {
            paint.set_color_rgba8(contrast, contrast, contrast, 255);
            pixmap.stroke_path(
                &circle,
                &paint,
                &Stroke::default(),
                Transform::identity(),
                None,
            );
        }
    }
    draw_digits(
        &mut rgba,
        width,
        height,
        number,
        radius,
        Point { x: cx, y: cy },
        contrast,
    )?;
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let color = PremultipliedColorU8::from_rgba(pixel[0], pixel[1], pixel[2], pixel[3])
            .ok_or("Number patch produced invalid premultiplied RGBA")?
            .demultiply();
        *pixel = [color.red(), color.green(), color.blue(), color.alpha()];
    }
    Ok((
        Image {
            width,
            height,
            rgba,
        },
        x,
        y,
    ))
}

fn draw_digits(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    number: u32,
    radius: f32,
    center: Point,
    contrast: u8,
) -> Result<(), String> {
    let font = number::font()?;
    let text = number.to_string();
    let mut scale = radius;
    loop {
        let scaled = font.as_scaled(scale);
        let advance: f32 = text
            .chars()
            .map(|c| scaled.h_advance(font.glyph_id(c)))
            .sum();
        if advance + scale * 0.035 <= radius || scale <= 1.0 {
            break;
        }
        scale -= 1.0;
    }
    let glyphs = number::glyphs(font, &text, scale);
    let bounds = number::ink_bounds(font, &glyphs)?;
    let embolden = scale * 0.035;
    let offset = point(
        center.x - (bounds.min.x + bounds.max.x + embolden) / 2.0,
        center.y - (bounds.min.y + bounds.max.y) / 2.0,
    );
    let mut mask = buffer(rgba.len() / 4)?;
    for glyph in glyphs {
        for shift in [0.0, embolden] {
            let mut glyph = glyph.clone();
            glyph.position += offset + point(shift, 0.0);
            if let Some(outline) = font.outline_glyph(glyph) {
                let bounds = outline.px_bounds();
                outline.draw(|x, y, coverage| {
                    let x = bounds.min.x as i32 + x as i32;
                    let y = bounds.min.y as i32 + y as i32;
                    if x >= 0 && y >= 0 && x < width as i32 && y < height as i32 {
                        let index = y as usize * width as usize + x as usize;
                        mask[index] = mask[index].max((coverage * 255.0).round() as u8);
                    }
                });
            }
        }
    }
    for (pixel, alpha) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(mask) {
        let alpha = u32::from(alpha);
        for (channel, target) in pixel.iter_mut().enumerate() {
            let source = if channel == 3 {
                alpha
            } else {
                u32::from(contrast) * alpha / 255
            };
            *target = (source + (u32::from(*target) * (255 - alpha) + 127) / 255) as u8;
        }
    }
    Ok(())
}

pub(super) fn draw_number(
    pixmap: &mut PixmapMut<'_>,
    annotation: &Annotation,
) -> Result<(), String> {
    let (mut stamp, x, y) = number_patch(annotation)?;
    for pixel in stamp.rgba.as_chunks_mut::<4>().0 {
        let color = ColorU8::from_rgba(pixel[0], pixel[1], pixel[2], pixel[3]).premultiply();
        *pixel = [color.red(), color.green(), color.blue(), color.alpha()];
    }
    let source = PixmapRef::from_bytes(&stamp.rgba, stamp.width, stamp.height)
        .ok_or("Cannot construct number patch source")?;
    pixmap.draw_pixmap(
        x,
        y,
        source,
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
    Ok(())
}
