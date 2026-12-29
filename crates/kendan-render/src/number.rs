use std::sync::OnceLock;

use ab_glyph::{Font, FontArc, Glyph, PxScale, ScaleFont, point};
use tiny_skia::{
    ColorU8, FillRule, Paint, PathBuilder, PixmapMut, PixmapPaint, PixmapRef, PremultipliedColorU8,
    Stroke, Transform,
};

use crate::{Annotation, Image, MAX_GEOMETRY, buffer, image_size};

pub(super) fn font() -> Result<&'static FontArc, String> {
    static FONT: OnceLock<Result<FontArc, String>> = OnceLock::new();
    FONT.get_or_init(|| {
        FontArc::try_from_slice(epaint_default_fonts::HACK_REGULAR)
            .map_err(|error| format!("Cannot load number stamp font: {error}"))
    })
    .as_ref()
    .map_err(Clone::clone)
}

pub(super) fn glyphs(font: &FontArc, text: &str, scale: f32) -> Vec<Glyph> {
    let scaled = font.as_scaled(PxScale::from(scale));
    let mut x = 0.0;
    text.chars()
        .map(|character| {
            let id = font.glyph_id(character);
            let glyph = id.with_scale_and_position(scale, point(x, 0.0));
            x += scaled.h_advance(id);
            glyph
        })
        .collect()
}

pub(super) fn ink_bounds(font: &FontArc, glyphs: &[Glyph]) -> Result<ab_glyph::Rect, String> {
    glyphs
        .iter()
        .filter_map(|glyph| font.outline_glyph(glyph.clone()))
        .map(|glyph| glyph.px_bounds())
        .reduce(|a, b| ab_glyph::Rect {
            min: point(a.min.x.min(b.min.x), a.min.y.min(b.min.y)),
            max: point(a.max.x.max(b.max.x), a.max.y.max(b.max.y)),
        })
        .ok_or_else(|| "Number stamp has no glyph outlines".into())
}

pub fn number_stamp(number: u32, color: [u8; 4], thickness: f32) -> Result<Image, String> {
    if number == 0 {
        return Err("Number stamps must be at least 1".into());
    }
    if !thickness.is_finite() || thickness <= 0.0 || thickness > MAX_GEOMETRY {
        return Err(
            "Stamp thickness must be finite, positive, and within rasterizer bounds".into(),
        );
    }
    let radius = 12.0 + thickness;
    let side = 2 * (radius + 2.0).ceil() as u32;
    let mut rgba = buffer(image_size(side, side)?)?;
    let center = side as f32 / 2.0;
    let contrast = if 0.2126 * color[0] as f32 + 0.7152 * color[1] as f32 + 0.0722 * color[2] as f32
        >= 128.0
    {
        0
    } else {
        255
    };
    {
        let mut pixmap = PixmapMut::from_bytes(&mut rgba, side, side)
            .ok_or("Cannot construct number stamp pixmap")?;
        let circle = PathBuilder::from_circle(center, center, radius)
            .ok_or("Cannot construct number stamp circle")?;
        let mut paint = Paint {
            anti_alias: true,
            ..Paint::default()
        };
        paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
        pixmap.fill_path(
            &circle,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
        paint.set_color_rgba8(contrast, contrast, contrast, color[3]);
        pixmap.stroke_path(
            &circle,
            &paint,
            &Stroke {
                width: 2.0,
                ..Stroke::default()
            },
            Transform::identity(),
            None,
        );
    }
    let font = font()?;
    let text = number.to_string();
    let initial_scale = radius * 1.6;
    let initial = glyphs(font, &text, initial_scale);
    let bounds = ink_bounds(font, &initial)?;
    let scale = initial_scale
        * (radius * 1.5 / bounds.width())
            .min(radius * 1.3 / bounds.height())
            .min(1.0);
    let glyphs = glyphs(font, &text, scale);
    let bounds = ink_bounds(font, &glyphs)?;
    let offset = point(
        center - (bounds.min.x + bounds.max.x) / 2.0,
        center - (bounds.min.y + bounds.max.y) / 2.0,
    );
    for mut glyph in glyphs {
        glyph.position += offset;
        if let Some(outline) = font.outline_glyph(glyph) {
            let bounds = outline.px_bounds();
            outline.draw(|x, y, coverage| {
                let x = bounds.min.x as i32 + x as i32;
                let y = bounds.min.y as i32 + y as i32;
                if x < 0 || y < 0 || x >= side as i32 || y >= side as i32 {
                    return;
                }
                let alpha = (coverage * color[3] as f32).round() as u32;
                let offset = (y as usize * side as usize + x as usize) * 4;
                for channel in 0..4 {
                    let source = if channel == 3 {
                        alpha
                    } else {
                        contrast as u32 * alpha / 255
                    };
                    rgba[offset + channel] = (source
                        + (rgba[offset + channel] as u32 * (255 - alpha) + 127) / 255)
                        as u8;
                }
            });
        }
    }
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let color = PremultipliedColorU8::from_rgba(pixel[0], pixel[1], pixel[2], pixel[3])
            .ok_or("Number stamp produced invalid premultiplied RGBA")?
            .demultiply();
        *pixel = [color.red(), color.green(), color.blue(), color.alpha()];
    }
    Ok(Image {
        width: side,
        height: side,
        rgba,
    })
}

pub(super) fn draw_number(
    pixmap: &mut PixmapMut<'_>,
    annotation: &Annotation,
    number: u32,
) -> Result<(), String> {
    let mut stamp = number_stamp(number, annotation.color, annotation.thickness)?;
    for pixel in stamp.rgba.as_chunks_mut::<4>().0 {
        let color = ColorU8::from_rgba(pixel[0], pixel[1], pixel[2], pixel[3]).premultiply();
        *pixel = [color.red(), color.green(), color.blue(), color.alpha()];
    }
    let x = (annotation.points[0].x - stamp.width as f32 / 2.0 + 0.5).floor() as i32;
    let y = (annotation.points[0].y - stamp.height as f32 / 2.0 + 0.5).floor() as i32;
    let source = PixmapRef::from_bytes(&stamp.rgba, stamp.width, stamp.height)
        .ok_or("Cannot construct number stamp source")?;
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
