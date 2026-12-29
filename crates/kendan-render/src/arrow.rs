use tiny_skia::{FillRule, LineCap, Paint, PathBuilder, PixmapMut, Stroke, Transform};

use crate::{Annotation, Point, Tool, stroke_path};

pub(super) fn draw_arrow(
    pixmap: &mut PixmapMut<'_>,
    annotation: &Annotation,
) -> Result<(), String> {
    let (curved, reverse) = match annotation.tool {
        Tool::ArrowStyled { curved, reverse } => (curved, reverse),
        _ => (false, false),
    };
    let (start, end) = if reverse {
        (annotation.points[1], annotation.points[0])
    } else {
        (annotation.points[0], annotation.points[1])
    };
    let distance = (end.x - start.x).hypot(end.y - start.y);
    if distance == 0.0 {
        return Ok(());
    }
    let ux = (end.x - start.x) / distance;
    let uy = (end.y - start.y) / distance;
    let size = annotation.thickness;
    let head_length = 18.0 + size * 2.0;
    let half_width = 5.0 + size;
    let shaft_length = if distance < head_length {
        (size / 4.0).floor()
    } else {
        distance - head_length
    };
    let mut shaft_end = Point {
        x: (start.x + ux * shaft_length).round(),
        y: (start.y + uy * shaft_length).round(),
    };
    let base = if curved {
        shaft_end
    } else {
        let base_distance = if distance < head_length {
            distance + size * 2.0 - (distance + size * 2.0).trunc()
        } else {
            distance - head_length
        };
        Point {
            x: start.x + ux * base_distance,
            y: start.y + uy * base_distance,
        }
    };
    let notch_depth = ((end.x - base.x).hypot(end.y - base.y) * 0.45).min(half_width);
    if curved {
        shaft_end.x += ux * (notch_depth + 1.0);
        shaft_end.y += uy * (notch_depth + 1.0);
    }
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    let [r, g, b, a] = annotation.color;
    paint.set_color_rgba8(r, g, b, a);
    let mut shaft = PathBuilder::new();
    shaft.move_to(start.x, start.y);
    shaft.line_to(shaft_end.x, shaft_end.y);
    stroke_path(
        pixmap,
        shaft,
        &paint,
        &Stroke {
            width: size.max(1.0),
            line_cap: if curved {
                LineCap::Butt
            } else {
                LineCap::Square
            },
            ..Stroke::default()
        },
    )?;
    let mut head = PathBuilder::new();
    head.move_to(end.x, end.y);
    head.line_to(base.x - uy * half_width, base.y + ux * half_width);
    if curved {
        head.quad_to(
            base.x - uy * half_width * 0.25,
            base.y + ux * half_width * 0.25,
            base.x + ux * notch_depth,
            base.y + uy * notch_depth,
        );
        head.quad_to(
            base.x + uy * half_width * 0.25,
            base.y - ux * half_width * 0.25,
            base.x + uy * half_width,
            base.y - ux * half_width,
        );
    } else {
        head.line_to(base.x + uy * half_width, base.y - ux * half_width);
    }
    head.close();
    let path = head.finish().ok_or("Cannot construct arrowhead")?;
    pixmap.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );
    Ok(())
}
