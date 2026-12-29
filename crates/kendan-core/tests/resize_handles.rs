//! Ported from tests/tst_resizehandles.cpp and src/utils/resizehandles.{cpp,h}.
#![forbid(unsafe_code)]

use kendan_core::resize_handles::{self as resize, Cursor, Handle};
use kendan_core::{Point, Rect};

const BOX: Rect = Rect::new(100, 100, 201, 101);

fn inclusive(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
    Rect::from_inclusive_corners(Point::new(left, top), Point::new(right, bottom)).unwrap()
}

#[test]
fn box_of_includes_both_points_in_any_order() {
    for (first, second) in [
        (Point::new(0, 0), Point::new(10, 10)),
        (Point::new(10, 10), Point::new(0, 0)),
        (Point::new(0, 10), Point::new(10, 0)),
        (Point::new(10, 0), Point::new(0, 10)),
    ] {
        assert_eq!(resize::box_of(first, second), Some(Rect::new(0, 0, 11, 11)));
    }
    assert_eq!(
        resize::box_of(Point::new(1, 0), Point::new(0, 10)),
        Some(Rect::new(0, 0, 2, 11))
    );
    assert_eq!(
        resize::box_of(Point::new(5, 5), Point::new(5, 5)),
        Some(Rect::new(5, 5, 1, 1))
    );
}

#[test]
fn handle_hit_testing_uses_circular_tolerance_and_corner_priority() {
    for (pos, expected) in [
        (Point::new(100, 100), Handle::TopLeft),
        (Point::new(200, 100), Handle::Top),
        (Point::new(300, 100), Handle::TopRight),
        (Point::new(300, 150), Handle::Right),
        (Point::new(300, 200), Handle::BottomRight),
        (Point::new(200, 200), Handle::Bottom),
        (Point::new(100, 200), Handle::BottomLeft),
        (Point::new(100, 150), Handle::Left),
        (Point::new(105, 94), Handle::TopLeft),
        (Point::new(100, 92), Handle::TopLeft),
        (Point::new(100, 91), Handle::None),
        (Point::new(108, 108), Handle::None),
        (Point::new(150, 130), Handle::None),
        (Point::new(150, 100), Handle::None),
    ] {
        assert_eq!(resize::handle_at(BOX, pos, 8), expected);
    }
    assert_eq!(
        resize::handle_at(inclusive(100, 100, 102, 102), Point::new(101, 101), 8),
        Handle::TopLeft
    );
    assert_eq!(
        resize::handle_at(Rect::default(), Point::default(), 8),
        Handle::None
    );
    assert_eq!(
        resize::handle_center(Rect::default(), Handle::TopLeft),
        None
    );
    assert_eq!(
        resize::handle_center(BOX, Handle::None),
        Some(Point::new(200, 150))
    );
    assert_eq!(
        resize::handle_at(BOX, Point::new(100, 100), 0),
        Handle::TopLeft
    );
}

#[test]
fn resizing_moves_only_controlled_edges_and_preserves_flips() {
    for (handle, pos, expected) in [
        (
            Handle::TopLeft,
            Point::new(50, 40),
            inclusive(50, 40, 300, 200),
        ),
        (
            Handle::TopRight,
            Point::new(320, 90),
            inclusive(100, 90, 320, 200),
        ),
        (
            Handle::BottomRight,
            Point::new(350, 260),
            inclusive(100, 100, 350, 260),
        ),
        (
            Handle::BottomLeft,
            Point::new(90, 210),
            inclusive(90, 100, 300, 210),
        ),
        (
            Handle::Top,
            Point::new(999, 80),
            inclusive(100, 80, 300, 200),
        ),
        (
            Handle::Right,
            Point::new(350, 999),
            inclusive(100, 100, 350, 200),
        ),
        (
            Handle::Bottom,
            Point::new(0, 250),
            inclusive(100, 100, 300, 250),
        ),
        (
            Handle::Left,
            Point::new(120, 0),
            inclusive(120, 100, 300, 200),
        ),
        (
            Handle::Right,
            Point::new(40, 150),
            inclusive(40, 100, 100, 200),
        ),
        (
            Handle::BottomRight,
            Point::new(50, 50),
            inclusive(50, 50, 100, 100),
        ),
        (
            Handle::Right,
            Point::new(100, 150),
            inclusive(100, 100, 101, 200),
        ),
        (
            Handle::BottomRight,
            Point::new(100, 100),
            inclusive(100, 100, 101, 101),
        ),
        (
            Handle::Top,
            Point::new(0, 200),
            inclusive(100, 199, 300, 200),
        ),
        (Handle::None, Point::new(0, 0), BOX),
        (Handle::Start, Point::new(0, 0), BOX),
        (Handle::End, Point::new(0, 0), BOX),
    ] {
        assert_eq!(resize::resized(BOX, handle, pos), Some(expected));
    }
}

#[test]
fn endpoint_hit_testing_picks_nearest_and_end_on_ties() {
    let first = Point::new(100, 100);
    for (second, pos, expected) in [
        (Point::new(300, 200), first, Handle::Start),
        (Point::new(300, 200), Point::new(305, 195), Handle::End),
        (Point::new(300, 200), Point::new(200, 150), Handle::None),
        (Point::new(300, 200), Point::new(100, 109), Handle::None),
        (Point::new(104, 100), Point::new(101, 100), Handle::Start),
        (Point::new(104, 100), Point::new(103, 100), Handle::End),
        (Point::new(104, 100), Point::new(102, 100), Handle::End),
        (first, first, Handle::End),
    ] {
        assert_eq!(resize::endpoint_at(first, second, pos, 8), expected);
    }
}

#[test]
fn moved_endpoints_cannot_collapse_onto_each_other() {
    let first = Point::new(100, 100);
    let second = Point::new(300, 200);
    for (handle, pos, expected) in [
        (
            Handle::Start,
            Point::new(50, 60),
            (Point::new(50, 60), second),
        ),
        (
            Handle::End,
            Point::new(400, 10),
            (first, Point::new(400, 10)),
        ),
        (Handle::End, first, (first, Point::new(101, 100))),
        (Handle::Start, second, (Point::new(299, 200), second)),
        (Handle::None, Point::default(), (first, second)),
    ] {
        assert_eq!(
            resize::moved_endpoint(first, second, handle, pos),
            Some(expected)
        );
    }
    assert_eq!(
        resize::moved_endpoint(first, Point::new(100, 200), Handle::End, first),
        Some((first, Point::new(101, 100)))
    );
}

#[test]
fn strokes_stretch_and_mirror_without_reordering_points() {
    let stroke = [
        Point::new(100, 100),
        Point::new(200, 150),
        Point::new(300, 200),
    ];
    for (handle, pos, expected) in [
        (
            Handle::BottomRight,
            Point::new(500, 300),
            [
                Point::new(100, 100),
                Point::new(300, 200),
                Point::new(500, 300),
            ],
        ),
        (
            Handle::Right,
            Point::new(200, 999),
            [
                Point::new(100, 100),
                Point::new(150, 150),
                Point::new(200, 200),
            ],
        ),
        (
            Handle::TopLeft,
            Point::new(200, 150),
            [
                Point::new(200, 150),
                Point::new(250, 175),
                Point::new(300, 200),
            ],
        ),
        (
            Handle::Left,
            Point::new(500, 0),
            [
                Point::new(500, 100),
                Point::new(400, 150),
                Point::new(300, 200),
            ],
        ),
        (Handle::None, Point::default(), stroke),
    ] {
        assert_eq!(
            resize::stretched(&stroke, BOX, handle, pos),
            Some(expected.to_vec())
        );
    }
}

#[test]
fn degenerate_resize_and_stretch_are_defined() {
    let vertical = [Point::new(100, 100), Point::new(100, 200)];
    assert_eq!(
        resize::stretched(
            &vertical,
            inclusive(100, 100, 100, 200),
            Handle::BottomRight,
            Point::new(150, 300)
        ),
        Some(vec![Point::new(100, 100), Point::new(100, 300)])
    );
    let horizontal = [Point::new(100, 100), Point::new(200, 100)];
    assert_eq!(
        resize::stretched(
            &horizontal,
            inclusive(100, 100, 200, 100),
            Handle::BottomRight,
            Point::new(300, 150)
        ),
        Some(vec![Point::new(100, 100), Point::new(300, 100)])
    );
    let single = inclusive(5, 5, 5, 5);
    assert_eq!(
        resize::resized(single, Handle::BottomRight, Point::new(5, 5)),
        Some(inclusive(5, 5, 6, 6))
    );
    assert_eq!(
        resize::stretched(
            &[Point::new(5, 5)],
            single,
            Handle::BottomRight,
            Point::new(20, 20)
        ),
        Some(vec![Point::new(5, 5)])
    );
    assert_eq!(
        resize::resized(Rect::default(), Handle::TopLeft, Point::new(20, 20)),
        Some(Rect::default())
    );
    assert_eq!(
        resize::stretched(
            &vertical,
            Rect::default(),
            Handle::TopLeft,
            Point::default()
        ),
        Some(vertical.to_vec())
    );
    assert_eq!(
        resize::stretched(&[], BOX, Handle::Right, Point::new(500, 0)),
        Some(vec![])
    );
}

#[test]
fn stroke_rounding_is_half_away_from_zero_including_mirrors() {
    let stroke = [Point::new(0, 0), Point::new(1, 1), Point::new(2, 2)];
    let rect = inclusive(0, 0, 2, 2);
    assert_eq!(
        resize::stretched(&stroke, rect, Handle::BottomRight, Point::new(1, 1)),
        Some(vec![Point::new(0, 0), Point::new(1, 1), Point::new(1, 1)])
    );
    assert_eq!(
        resize::stretched(&stroke, rect, Handle::BottomRight, Point::new(-1, -1)),
        Some(vec![
            Point::new(0, 0),
            Point::new(-1, -1),
            Point::new(-1, -1)
        ])
    );
}

#[test]
fn cursor_priority_is_handles_then_moving_then_hover() {
    for (handle, cursor) in [
        (Handle::TopLeft, Cursor::ResizeForwardDiagonal),
        (Handle::BottomRight, Cursor::ResizeForwardDiagonal),
        (Handle::TopRight, Cursor::ResizeBackwardDiagonal),
        (Handle::BottomLeft, Cursor::ResizeBackwardDiagonal),
        (Handle::Left, Cursor::ResizeHorizontal),
        (Handle::Right, Cursor::ResizeHorizontal),
        (Handle::Top, Cursor::ResizeVertical),
        (Handle::Bottom, Cursor::ResizeVertical),
        (Handle::Start, Cursor::ResizeAll),
        (Handle::End, Cursor::ResizeAll),
    ] {
        for moving in [false, true] {
            for over in [false, true] {
                assert_eq!(resize::object_cursor(handle, moving, over), Some(cursor));
            }
        }
    }
    assert_eq!(
        resize::object_cursor(Handle::None, false, true),
        Some(Cursor::OpenHand)
    );
    assert_eq!(
        resize::object_cursor(Handle::None, true, true),
        Some(Cursor::ClosedHand)
    );
    assert_eq!(
        resize::object_cursor(Handle::None, true, false),
        Some(Cursor::ClosedHand)
    );
    assert_eq!(resize::object_cursor(Handle::None, false, false), None);
}

#[test]
fn extreme_coordinates_do_not_overflow_or_wrap_hit_tests() {
    let first = Point::new(i32::MIN, i32::MIN);
    let second = Point::new(i32::MAX, i32::MAX);
    assert_eq!(
        resize::endpoint_at(first, first, second, u32::MAX),
        Handle::None
    );
    assert_eq!(resize::box_of(first, second), None);
    assert_eq!(
        resize::moved_endpoint(second, second, Handle::End, second),
        None
    );
    assert_eq!(
        resize::resized(BOX, Handle::Right, Point::new(i32::MAX, 150)),
        None
    );
    let stroke = [Point::new(i32::MAX, 1)];
    assert_eq!(
        resize::stretched(
            &stroke,
            inclusive(0, 0, 1, 1),
            Handle::Right,
            Point::new(i32::MAX, 1)
        ),
        None
    );
}
