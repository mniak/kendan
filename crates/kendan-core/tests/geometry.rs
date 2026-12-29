#![forbid(unsafe_code)]

use kendan_core::{Point, Rect, Size};

#[test]
fn half_open_rectangles_have_explicit_pixel_edges() {
    let rect = Rect::new(-10, -20, 10, 20);
    assert!(rect.contains(Point::new(-10, -20)));
    assert!(rect.contains(Point::new(-1, -1)));
    assert!(!rect.contains(Point::new(0, -1)));
    assert!(!rect.contains(Point::new(-1, 0)));
    assert_eq!(rect.right_exclusive(), 0);
    assert_eq!(rect.bottom_exclusive(), 0);
    assert_eq!(rect.right_inclusive(), Some(-1));
    assert_eq!(rect.bottom_inclusive(), Some(-1));
    assert_eq!(rect.pixel_center(), Some(Point::new(-5, -10)));
    assert_eq!(rect.size(), Size::new(10, 20));
}

#[test]
fn empty_rectangles_have_no_pixel_edges_or_center() {
    for rect in [
        Rect::default(),
        Rect::new(i32::MIN, 0, 0, 10),
        Rect::new(0, i32::MIN, 10, 0),
    ] {
        assert!(rect.is_empty());
        assert!(!rect.contains(rect.origin()));
        assert_eq!(rect.right_inclusive(), None);
        assert_eq!(rect.bottom_inclusive(), None);
        assert_eq!(rect.pixel_center(), None);
    }
}

#[test]
fn checked_geometry_rejects_overflow_and_negative_extents() {
    assert_eq!(Rect::checked_new(0, 0, -1, 1), None);
    assert_eq!(Rect::checked_new(i32::MAX, 0, 1, 1), None);
    assert_eq!(
        Rect::from_inclusive_corners(Point::new(i32::MIN, 0), Point::new(i32::MAX, 0)),
        None
    );
    assert_eq!(
        Rect::from_inclusive_corners(Point::new(i32::MAX, 0), Point::new(i32::MAX, 0)),
        None
    );
    assert_eq!(
        Rect::new(0, 0, 1, 1).translated(Point::new(i32::MAX, 0)),
        None
    );
}

#[test]
fn intersections_exclude_touching_edges() {
    let first = Rect::new(-10, -10, 20, 20);
    assert_eq!(
        first.intersection(Rect::new(0, 0, 20, 20)),
        Some(Rect::new(0, 0, 10, 10))
    );
    assert_eq!(first.intersection(Rect::new(10, 0, 10, 10)), None);
    assert_eq!(first.intersection(Rect::default()), None);
    assert_eq!(
        first.translated(Point::new(10, 20)),
        Some(Rect::new(0, 10, 20, 20))
    );
}

#[test]
fn distances_do_not_overflow_at_coordinate_limits() {
    let distance = Point::new(i32::MIN, i32::MIN).squared_distance(Point::new(i32::MAX, i32::MAX));
    assert_eq!(distance, 2 * u128::from(u32::MAX).pow(2));
}
