//! Resize positions refer to inclusive pixel edges, not Rect's exclusive edges.
//! Fallible operations return None when the result cannot fit the geometry range.

use crate::geometry::{Point, Rect};

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum Handle {
    #[default]
    None,
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
    Start,
    End,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Cursor {
    ResizeForwardDiagonal,
    ResizeBackwardDiagonal,
    ResizeHorizontal,
    ResizeVertical,
    ResizeAll,
    ClosedHand,
    OpenHand,
}

pub fn box_of(first: Point, second: Point) -> Option<Rect> {
    Rect::from_inclusive_corners(first, second)
}

pub fn handle_center(rect: Rect, handle: Handle) -> Option<Point> {
    let center = rect.pixel_center()?;
    let right = rect.right_inclusive()?;
    let bottom = rect.bottom_inclusive()?;
    Some(match handle {
        Handle::TopLeft => rect.origin(),
        Handle::Top => Point::new(center.x, rect.top()),
        Handle::TopRight => Point::new(right, rect.top()),
        Handle::Right => Point::new(right, center.y),
        Handle::BottomRight => Point::new(right, bottom),
        Handle::Bottom => Point::new(center.x, bottom),
        Handle::BottomLeft => Point::new(rect.left(), bottom),
        Handle::Left => Point::new(rect.left(), center.y),
        Handle::None | Handle::Start | Handle::End => center,
    })
}

pub fn handle_at(rect: Rect, pos: Point, tolerance: u32) -> Handle {
    let reach = u128::from(tolerance).pow(2);
    for handle in [
        Handle::TopLeft,
        Handle::TopRight,
        Handle::BottomRight,
        Handle::BottomLeft,
        Handle::Top,
        Handle::Right,
        Handle::Bottom,
        Handle::Left,
    ] {
        if handle_center(rect, handle).is_some_and(|center| center.squared_distance(pos) <= reach) {
            return handle;
        }
    }
    Handle::None
}

fn place_edge(moving: i32, fixed: i32, to: i32) -> Option<i32> {
    if to != fixed {
        Some(to)
    } else if moving < fixed {
        fixed.checked_sub(1)
    } else {
        fixed.checked_add(1)
    }
}

fn dragged_edges(rect: Rect, handle: Handle, pos: Point) -> Option<[i32; 4]> {
    let [mut left, mut top, mut right, mut bottom] = [
        rect.left(),
        rect.top(),
        rect.right_inclusive()?,
        rect.bottom_inclusive()?,
    ];
    if matches!(handle, Handle::TopLeft | Handle::Left | Handle::BottomLeft) {
        left = place_edge(left, right, pos.x)?;
    }
    if matches!(
        handle,
        Handle::TopRight | Handle::Right | Handle::BottomRight
    ) {
        right = place_edge(right, left, pos.x)?;
    }
    if matches!(handle, Handle::TopLeft | Handle::Top | Handle::TopRight) {
        top = place_edge(top, bottom, pos.y)?;
    }
    if matches!(
        handle,
        Handle::BottomLeft | Handle::Bottom | Handle::BottomRight
    ) {
        bottom = place_edge(bottom, top, pos.y)?;
    }
    Some([left, top, right, bottom])
}

pub fn resized(start: Rect, handle: Handle, pos: Point) -> Option<Rect> {
    if start.is_empty() {
        return Some(start);
    }
    let [left, top, right, bottom] = dragged_edges(start, handle, pos)?;
    box_of(Point::new(left, top), Point::new(right, bottom))
}

pub fn endpoint_at(first: Point, second: Point, pos: Point, tolerance: u32) -> Handle {
    let reach = u128::from(tolerance).pow(2);
    let to_first = pos.squared_distance(first);
    let to_second = pos.squared_distance(second);
    if to_second <= reach && to_second <= to_first {
        Handle::End
    } else if to_first <= reach {
        Handle::Start
    } else {
        Handle::None
    }
}

pub fn moved_endpoint(
    first: Point,
    second: Point,
    handle: Handle,
    pos: Point,
) -> Option<(Point, Point)> {
    let nudged = |moving: Point, fixed: Point| {
        if pos != fixed {
            Some(pos)
        } else {
            Some(Point::new(place_edge(moving.x, fixed.x, fixed.x)?, fixed.y))
        }
    };
    match handle {
        Handle::Start => Some((nudged(first, second)?, second)),
        Handle::End => Some((first, nudged(second, first)?)),
        _ => Some((first, second)),
    }
}

fn rescale(value: i32, from1: i32, from2: i32, to1: i32, to2: i32) -> Option<i32> {
    if from1 == from2 {
        return Some(value);
    }
    let numerator = (i128::from(value) - i128::from(from1)) * (i128::from(to2) - i128::from(to1));
    let denominator = i128::from(from2) - i128::from(from1);
    let quotient = numerator / denominator;
    let remainder = numerator % denominator;
    let rounded = quotient
        + if remainder.abs() * 2 >= denominator.abs() {
            numerator.signum() * denominator.signum()
        } else {
            0
        };
    (i128::from(to1) + rounded).try_into().ok()
}

pub fn stretched(points: &[Point], rect: Rect, handle: Handle, pos: Point) -> Option<Vec<Point>> {
    if rect.is_empty() {
        return Some(points.to_vec());
    }
    let [left, top, right, bottom] = dragged_edges(rect, handle, pos)?;
    let old_right = rect.right_inclusive()?;
    let old_bottom = rect.bottom_inclusive()?;
    points
        .iter()
        .map(|point| {
            Some(Point::new(
                rescale(point.x, rect.left(), old_right, left, right)?,
                rescale(point.y, rect.top(), old_bottom, top, bottom)?,
            ))
        })
        .collect()
}

pub fn object_cursor(handle: Handle, moving_object: bool, over_object: bool) -> Option<Cursor> {
    match handle {
        Handle::TopLeft | Handle::BottomRight => Some(Cursor::ResizeForwardDiagonal),
        Handle::TopRight | Handle::BottomLeft => Some(Cursor::ResizeBackwardDiagonal),
        Handle::Left | Handle::Right => Some(Cursor::ResizeHorizontal),
        Handle::Top | Handle::Bottom => Some(Cursor::ResizeVertical),
        Handle::Start | Handle::End => Some(Cursor::ResizeAll),
        Handle::None if moving_object => Some(Cursor::ClosedHand),
        Handle::None if over_object => Some(Cursor::OpenHand),
        Handle::None => None,
    }
}
