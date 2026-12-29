use std::{cell::RefCell, sync::Arc};

use cosmic_text::{
    Align, Attrs, Buffer, Family, FontSystem, Metrics, Shaping, SwashCache, SwashContent, Wrap,
    fontdb,
};
use tiny_skia::{ColorU8, PixmapMut, PixmapPaint, PixmapRef, PremultipliedColorU8, Transform};

use crate::{Annotation, Image, buffer, image_size};

const PADDING: i64 = 2;
const MAX_TEXT_BYTES: usize = 16 * 1024;

struct TextRenderer {
    fonts: FontSystem,
    cache: SwashCache,
}

impl TextRenderer {
    fn new() -> Self {
        let fonts = FontSystem::new_with_fonts([fontdb::Source::Binary(Arc::new(
            epaint_default_fonts::HACK_REGULAR,
        ))]);
        Self {
            fonts,
            cache: SwashCache::new(),
        }
    }

    fn stamp(&mut self, text: &str, color: [u8; 4], font_size: f32) -> Result<Image, String> {
        if self.cache.image_cache.len() > 4096 {
            self.cache.image_cache.clear();
        }
        let mut layout = Buffer::new(&mut self.fonts, Metrics::relative(font_size, 1.3));
        layout.set_size(None, None);
        layout.set_wrap(Wrap::None);
        layout.set_text(
            text,
            &Attrs::new().family(Family::Name("Hack")),
            Shaping::Advanced,
            Some(Align::Left),
        );
        layout.shape_until_scroll(&mut self.fonts, false);
        let mut bounds = InkBounds::default();
        for run in layout.layout_runs() {
            bounds.right = bounds.right.max(run.line_w.ceil() as i64);
            bounds.bottom = bounds
                .bottom
                .max((run.line_top + run.line_height).ceil() as i64);
        }
        bounds.dimensions()?;
        for run in layout.layout_runs() {
            for glyph in run.glyphs {
                let physical = glyph.physical((0.0, run.line_y), 1.0);
                if let Some(image) = self.cache.get_image(&mut self.fonts, physical.cache_key) {
                    let left = i64::from(physical.x) + i64::from(image.placement.left);
                    let top = i64::from(physical.y) - i64::from(image.placement.top);
                    bounds.left = bounds.left.min(left);
                    bounds.top = bounds.top.min(top);
                    bounds.right = bounds.right.max(left + i64::from(image.placement.width));
                    bounds.bottom = bounds.bottom.max(top + i64::from(image.placement.height));
                    bounds.dimensions()?;
                }
            }
        }
        let (width, height, size) = bounds.dimensions()?;
        let mut rgba = buffer(size)?;
        if color[3] != 0 {
            for run in layout.layout_runs() {
                for glyph in run.glyphs {
                    let physical = glyph.physical((0.0, run.line_y), 1.0);
                    let Some(image) = self.cache.get_image(&mut self.fonts, physical.cache_key)
                    else {
                        continue;
                    };
                    let left = i64::from(physical.x) + i64::from(image.placement.left)
                        - bounds.left
                        + PADDING;
                    let top = i64::from(physical.y) - i64::from(image.placement.top) - bounds.top
                        + PADDING;
                    for y in 0..image.placement.height {
                        for x in 0..image.placement.width {
                            let index = (y * image.placement.width + x) as usize;
                            let coverage = match image.content {
                                SwashContent::Mask => image.data[index],
                                SwashContent::Color => image.data[index * 4 + 3],
                                SwashContent::SubpixelMask => {
                                    let p = &image.data[index * 4..index * 4 + 3];
                                    ((u16::from(p[0]) + u16::from(p[1]) + u16::from(p[2])) / 3)
                                        as u8
                                }
                            };
                            let alpha = (u32::from(coverage) * u32::from(color[3]) + 127) / 255;
                            let offset = (((top + i64::from(y)) as usize * width as usize)
                                + (left + i64::from(x)) as usize)
                                * 4;
                            for channel in 0..4 {
                                let source = if channel == 3 {
                                    alpha
                                } else {
                                    (u32::from(color[channel]) * alpha + 127) / 255
                                };
                                rgba[offset + channel] = (source
                                    + (u32::from(rgba[offset + channel]) * (255 - alpha) + 127)
                                        / 255)
                                    as u8;
                            }
                        }
                    }
                }
            }
        }
        for pixel in rgba.as_chunks_mut::<4>().0 {
            let color = PremultipliedColorU8::from_rgba(pixel[0], pixel[1], pixel[2], pixel[3])
                .ok_or("Text produced invalid premultiplied RGBA")?
                .demultiply();
            *pixel = [color.red(), color.green(), color.blue(), color.alpha()];
        }
        Ok(Image {
            width,
            height,
            rgba,
        })
    }
}

#[derive(Default)]
struct InkBounds {
    left: i64,
    top: i64,
    right: i64,
    bottom: i64,
}

impl InkBounds {
    fn dimensions(&self) -> Result<(u32, u32, usize), String> {
        let width = u32::try_from(self.right - self.left + PADDING * 2)
            .map_err(|_| "Text width exceeds image bounds")?;
        let height = u32::try_from(self.bottom - self.top + PADDING * 2)
            .map_err(|_| "Text height exceeds image bounds")?;
        Ok((width, height, image_size(width, height)?))
    }
}

thread_local! {
    static RENDERER: RefCell<TextRenderer> = RefCell::new(TextRenderer::new());
}

pub(super) fn validate_text(text: &str, font_size: f32) -> Result<(), String> {
    if text.len() > MAX_TEXT_BYTES {
        return Err("Text exceeds the 16 KiB limit".into());
    }
    if text.trim().is_empty() {
        return Err("Text must not be blank".into());
    }
    if !font_size.is_finite() || !(8.0..=200.0).contains(&font_size) {
        return Err("Text font size must be finite and between 8 and 200 pixels".into());
    }
    Ok(())
}

pub fn text_stamp(text: &str, color: [u8; 4], font_size: f32) -> Result<Image, String> {
    validate_text(text, font_size)?;
    RENDERER.with(|renderer| renderer.borrow_mut().stamp(text, color, font_size))
}

pub(super) fn draw_text(pixmap: &mut PixmapMut<'_>, annotation: &Annotation) -> Result<(), String> {
    let mut stamp = text_stamp(
        annotation
            .text
            .as_deref()
            .ok_or("Text annotation requires text")?,
        annotation.color,
        annotation.thickness,
    )?;
    for pixel in stamp.rgba.as_chunks_mut::<4>().0 {
        let color = ColorU8::from_rgba(pixel[0], pixel[1], pixel[2], pixel[3]).premultiply();
        *pixel = [color.red(), color.green(), color.blue(), color.alpha()];
    }
    let source = PixmapRef::from_bytes(&stamp.rgba, stamp.width, stamp.height)
        .ok_or("Cannot construct text stamp source")?;
    pixmap.draw_pixmap(
        (annotation.points[0].x + 0.5).floor() as i32,
        (annotation.points[0].y + 0.5).floor() as i32,
        source,
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
    Ok(())
}
