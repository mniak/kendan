use std::path::Path;

use tiny_skia::{
    ColorU8, FillRule, LineCap, LineJoin, Paint, PathBuilder, PixmapMut, PremultipliedColorU8,
    Rect, Stroke, Transform,
};

mod arrow;
mod blur;
mod counter;
mod effects;
mod number;
mod text;

pub use blur::blur_patch;
pub use counter::{number_patch, number_stamp_styled};
pub use effects::effect_patch;
pub use number::number_stamp;
pub use text::text_stamp;

const MAX_IMAGE_BYTES: usize = 256 * 1024 * 1024;
const MAX_GEOMETRY: f32 = (i32::MAX / 4) as f32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Pencil,
    Line,
    Arrow,
    ArrowStyled { curved: bool, reverse: bool },
    Rectangle,
    FilledRectangle,
    Marker,
    Invert,
    Ellipse,
    Blur,
    Pixelate,
    Number(u32),
    NumberStyled { number: u32, outline: bool },
    Text,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Annotation {
    pub tool: Tool,
    pub points: Vec<Point>,
    pub color: [u8; 4],
    pub thickness: f32,
    pub text: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

fn image_size(width: u32, height: u32) -> Result<usize, String> {
    if width == 0 || height == 0 {
        return Err("Image dimensions must be nonzero".into());
    }
    let bytes = usize::try_from(width)
        .ok()
        .and_then(|width| usize::try_from(height).ok()?.checked_mul(width))
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or("Image dimensions overflow the addressable buffer size")?;
    if bytes > MAX_IMAGE_BYTES {
        return Err("Decoded image exceeds the 256 MiB limit".into());
    }
    Ok(bytes)
}

fn validate_image(image: &Image) -> Result<usize, String> {
    let size = image_size(image.width, image.height)?;
    if image.rgba.len() != size {
        return Err("RGBA buffer length does not match the image dimensions".into());
    }
    Ok(size)
}

fn buffer(size: usize) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    data.try_reserve_exact(size)
        .map_err(|error| format!("Cannot allocate image buffer: {error}"))?;
    data.resize(size, 0);
    Ok(data)
}

fn validate_annotation(annotation: &Annotation) -> Result<(), String> {
    if annotation.tool == Tool::Text {
        text::validate_text(
            annotation
                .text
                .as_deref()
                .ok_or("Text annotation requires text")?,
            annotation.thickness,
        )?;
    }
    if matches!(
        annotation.tool,
        Tool::Number(0) | Tool::NumberStyled { number: 0, .. }
    ) {
        return Err("Number stamps must be at least 1".into());
    }
    if !annotation.thickness.is_finite()
        || annotation.thickness < 0.0
        || (annotation.thickness == 0.0
            && !matches!(
                annotation.tool,
                Tool::FilledRectangle
                    | Tool::Marker
                    | Tool::Invert
                    | Tool::ArrowStyled { .. }
                    | Tool::NumberStyled { .. }
            ))
        || annotation.thickness > MAX_GEOMETRY
    {
        return Err(
            "Stroke thickness must be finite, positive, and within rasterizer bounds".into(),
        );
    }
    if annotation.points.is_empty()
        || (annotation.tool != Tool::Pencil && annotation.points.len() != 2)
    {
        return Err("Pencil requires at least one point; other tools require exactly two".into());
    }
    if annotation.points.iter().any(|point| {
        !point.x.is_finite()
            || !point.y.is_finite()
            || point.x.abs() > MAX_GEOMETRY
            || point.y.abs() > MAX_GEOMETRY
    }) {
        return Err("Annotation coordinates must be finite and within rasterizer bounds".into());
    }
    Ok(())
}

pub fn render(base: &Image, annotations: &[Annotation]) -> Result<Image, String> {
    validate_image(base)?;
    for annotation in annotations {
        validate_annotation(annotation)?;
    }
    if !annotations
        .iter()
        .any(|annotation| annotation.tool == Tool::Invert)
    {
        return render_layer(base, annotations);
    }
    let mut composite = base.clone();
    let mut start = 0;
    for (index, annotation) in annotations.iter().enumerate() {
        if annotation.tool == Tool::Invert {
            if start < index {
                composite = render_layer(&composite, &annotations[start..index])?;
            }
            effects::invert(&mut composite, annotation);
            start = index + 1;
        }
    }
    if start < annotations.len() {
        composite = render_layer(&composite, &annotations[start..])?;
    }
    Ok(composite)
}

fn render_layer(base: &Image, annotations: &[Annotation]) -> Result<Image, String> {
    let size = validate_image(base)?;
    for annotation in annotations {
        validate_annotation(annotation)?;
    }
    let mut rgba = buffer(size)?;
    for (source, target) in base
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(rgba.as_chunks_mut::<4>().0.iter_mut())
    {
        let color = ColorU8::from_rgba(source[0], source[1], source[2], source[3]).premultiply();
        target.copy_from_slice(&[color.red(), color.green(), color.blue(), color.alpha()]);
    }
    {
        let mut pixmap = PixmapMut::from_bytes(&mut rgba, base.width, base.height)
            .ok_or("Image dimensions are not supported by the rasterizer")?;
        for annotation in annotations {
            draw(&mut pixmap, annotation)?;
        }
    }
    for (source, target) in base
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(rgba.as_chunks_mut::<4>().0.iter_mut())
    {
        let original = ColorU8::from_rgba(source[0], source[1], source[2], source[3]).premultiply();
        if *target
            == [
                original.red(),
                original.green(),
                original.blue(),
                original.alpha(),
            ]
        {
            target.copy_from_slice(source);
        } else {
            let color = PremultipliedColorU8::from_rgba(target[0], target[1], target[2], target[3])
                .ok_or("Rasterizer produced invalid premultiplied RGBA")?
                .demultiply();
            target.copy_from_slice(&[color.red(), color.green(), color.blue(), color.alpha()]);
        }
    }
    Ok(Image {
        width: base.width,
        height: base.height,
        rgba,
    })
}

fn draw(pixmap: &mut PixmapMut<'_>, annotation: &Annotation) -> Result<(), String> {
    if annotation.tool == Tool::Blur {
        return blur::draw_blur(pixmap, annotation);
    }
    if annotation.tool == Tool::Pixelate {
        return blur::draw_pixelate(pixmap, annotation);
    }
    if let Tool::Number(number) = annotation.tool {
        return number::draw_number(pixmap, annotation, number);
    }
    if matches!(annotation.tool, Tool::NumberStyled { .. }) {
        return counter::draw_number(pixmap, annotation);
    }
    if annotation.tool == Tool::Text {
        return text::draw_text(pixmap, annotation);
    }
    if annotation.color[3] == 0 {
        return Ok(());
    }
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    let [r, g, b, a] = annotation.color;
    paint.set_color_rgba8(r, g, b, a);
    let stroke = Stroke {
        width: annotation.thickness,
        line_cap: LineCap::Square,
        line_join: LineJoin::Bevel,
        ..Stroke::default()
    };
    let start = annotation.points[0];
    let end = *annotation.points.last().unwrap();
    let mut builder = PathBuilder::new();
    match annotation.tool {
        Tool::Pencil if annotation.points.len() == 1 => {
            let path = PathBuilder::from_circle(start.x, start.y, annotation.thickness / 2.0)
                .ok_or("Cannot construct pencil mark")?;
            pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
            return Ok(());
        }
        Tool::Pencil => {
            builder.move_to(start.x, start.y);
            for point in &annotation.points[1..] {
                builder.line_to(point.x, point.y);
            }
        }
        Tool::Line => {
            builder.move_to(start.x, start.y);
            builder.line_to(end.x, end.y);
        }
        Tool::Arrow | Tool::ArrowStyled { .. } => return arrow::draw_arrow(pixmap, annotation),
        Tool::FilledRectangle => return effects::draw_filled_rectangle(pixmap, annotation),
        Tool::Marker => return effects::draw_marker(pixmap, annotation),
        Tool::Rectangle | Tool::Ellipse => {
            let left = start.x.min(end.x);
            let top = start.y.min(end.y);
            let right = start.x.max(end.x);
            let bottom = start.y.max(end.y);
            if left == right || top == bottom {
                return Ok(());
            }
            let rect = Rect::from_ltrb(left, top, right, bottom)
                .ok_or("Cannot construct annotation bounds")?;
            if annotation.tool == Tool::Rectangle {
                builder.push_rect(rect);
            } else {
                builder.push_oval(rect);
            }
        }
        Tool::Blur
        | Tool::Pixelate
        | Tool::Number(_)
        | Tool::NumberStyled { .. }
        | Tool::Text
        | Tool::Invert => unreachable!(),
    }
    stroke_path(pixmap, builder, &paint, &stroke)
}

fn stroke_path(
    pixmap: &mut PixmapMut<'_>,
    builder: PathBuilder,
    paint: &Paint<'_>,
    stroke: &Stroke,
) -> Result<(), String> {
    let path = builder.finish().ok_or("Cannot construct annotation path")?;
    pixmap.stroke_path(&path, paint, stroke, Transform::identity(), None);
    Ok(())
}

pub fn crop(image: &Image, x: u32, y: u32, width: u32, height: u32) -> Result<Image, String> {
    validate_image(image)?;
    let size = image_size(width, height)?;
    let right = x
        .checked_add(width)
        .ok_or("Crop horizontal bounds overflow")?;
    let bottom = y
        .checked_add(height)
        .ok_or("Crop vertical bounds overflow")?;
    if right > image.width || bottom > image.height {
        return Err("Crop extends beyond image bounds".into());
    }
    let mut rgba = buffer(size)?;
    let stride = image.width as usize * 4;
    let row_size = width as usize * 4;
    for (row, target) in rgba.chunks_exact_mut(row_size).enumerate() {
        let offset = (y as usize + row) * stride + x as usize * 4;
        target.copy_from_slice(&image.rgba[offset..offset + row_size]);
    }
    Ok(Image {
        width,
        height,
        rgba,
    })
}

pub fn save_png(image: &Image, path: &Path) -> Result<(), String> {
    validate_image(image)?;
    image::save_buffer_with_format(
        path,
        &image.rgba,
        image.width,
        image.height,
        image::ColorType::Rgba8,
        image::ImageFormat::Png,
    )
    .map_err(|error| format!("Cannot save PNG to {}: {error}", path.display()))
}
