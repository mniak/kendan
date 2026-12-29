//! Ported from tests/tst_dprscaling.cpp and src/utils/dprscaling.{cpp,h}.
#![forbid(unsafe_code)]

use kendan_core::dpr::{self, Error};
use kendan_core::{Point, Rect, Size};

#[test]
fn fit_crop_mixed_scale_regressions() {
    for (cropped, logical, reported, size, ratio) in [
        (
            Size::new(3840, 2160),
            Size::new(2560, 1440),
            2.0,
            Size::new(3840, 2160),
            1.5,
        ),
        (
            Size::new(2880, 1620),
            Size::new(1920, 1080),
            1.0,
            Size::new(1920, 1080),
            1.0,
        ),
        (
            Size::new(3840, 2160),
            Size::new(1920, 1080),
            2.0,
            Size::new(3840, 2160),
            2.0,
        ),
        (
            Size::new(1920, 1080),
            Size::new(1920, 1080),
            1.0,
            Size::new(1920, 1080),
            1.0,
        ),
        (
            Size::new(2880, 1080),
            Size::new(1920, 1080),
            1.0,
            Size::new(1920, 1080),
            1.0,
        ),
        (
            Size::new(1920, 1620),
            Size::new(1920, 1080),
            1.0,
            Size::new(1920, 1080),
            1.0,
        ),
    ] {
        let fit = dpr::fit_crop(cropped, logical, reported).unwrap();
        assert_eq!(fit.size, size);
        assert_eq!(fit.dpr, ratio);
    }
}

#[test]
fn fit_crop_never_enlarges_matching_aspect_ratios() {
    for width in (800..=4000).step_by(400) {
        let cropped = Size::new(width, width / 2);
        let fit = dpr::fit_crop(cropped, Size::new(1920, 960), 2.0).unwrap();
        assert!(fit.size.width <= cropped.width);
        assert!(fit.size.height <= cropped.height);
    }
}

#[test]
fn fit_crop_mismatched_aspect_ratio_never_enlarges_the_smaller_axis() {
    for (cropped, expected, ratio) in [
        (Size::new(100, 1000), Size::new(100, 200), 0.5),
        (Size::new(1000, 100), Size::new(200, 100), 1.0),
    ] {
        let fit = dpr::fit_crop(cropped, Size::new(200, 200), 1.0).unwrap();
        assert_eq!(fit.size, expected);
        assert_eq!(fit.dpr, ratio);
    }
}

#[test]
fn fit_crop_never_enlarges_independent_dimensions() {
    let dimensions = [0, 1, 2, 99, 100, 199, 200, 201, 1000, i32::MAX];
    for width in dimensions {
        for height in dimensions {
            let cropped = Size::new(width, height);
            for logical_width in [0, 1, 200, 4096] {
                for logical_height in [0, 1, 200, 4096] {
                    for reported in [0.001, 0.5, 1.0, 1.25, 1.5, 2.0, 4.0] {
                        let fit = dpr::fit_crop(
                            cropped,
                            Size::new(logical_width, logical_height),
                            reported,
                        )
                        .unwrap();
                        assert!((0..=width).contains(&fit.size.width));
                        assert!((0..=height).contains(&fit.size.height));
                    }
                }
            }
        }
    }
}

#[test]
fn fit_crop_zero_dimensions_remain_zero() {
    for (cropped, expected, ratio) in [
        (Size::new(0, 0), Size::new(0, 0), 0.0),
        (Size::new(0, 1000), Size::new(0, 200), 0.0),
        (Size::new(1000, 0), Size::new(200, 0), 1.0),
    ] {
        let fit = dpr::fit_crop(cropped, Size::new(200, 200), 1.0).unwrap();
        assert_eq!(fit.size, expected);
        assert_eq!(fit.dpr, ratio);
    }
    let fit = dpr::fit_crop(Size::new(10, 10), Size::new(1, 1), 0.1).unwrap();
    assert_eq!(fit.size, Size::new(0, 0));
    assert_eq!(fit.dpr, 0.0);
}

#[test]
fn degenerate_logical_size_preserves_crop_and_reported_ratio() {
    for logical in [
        Size::new(0, 0),
        Size::new(0, 20),
        Size::new(20, 0),
        Size::new(-1, 10),
    ] {
        for cropped in [
            Size::new(10, 10),
            Size::new(0, 0),
            Size::new(0, 1000),
            Size::new(1000, 0),
        ] {
            let fit = dpr::fit_crop(cropped, logical, 2.0).unwrap();
            assert_eq!(fit.size, cropped);
            assert_eq!(fit.dpr, 2.0);
        }
    }
}

#[test]
fn scaled_rectangle_rows() {
    for (logical, ratio, expected) in [
        (
            Rect::new(100, 50, 300, 200),
            1.0,
            Rect::new(100, 50, 300, 200),
        ),
        (
            Rect::new(100, 50, 300, 200),
            2.0,
            Rect::new(200, 100, 600, 400),
        ),
        (
            Rect::new(100, 50, 301, 201),
            1.5,
            Rect::new(150, 75, 452, 302),
        ),
        (Rect::new(0, 0, 101, 101), 1.5, Rect::new(0, 0, 152, 152)),
        (Rect::new(10, 10, 0, 0), 1.5, Rect::new(15, 15, 0, 0)),
        (
            Rect::new(-101, -51, 101, 51),
            1.5,
            Rect::new(-152, -77, 152, 77),
        ),
    ] {
        assert_eq!(dpr::to_device_pixels(logical, ratio), Ok(expected));
    }
    for ratio in 1..=4 {
        assert_eq!(
            dpr::to_device_pixels(Rect::new(37, 91, 613, 227), f64::from(ratio)),
            Ok(Rect::new(37 * ratio, 91 * ratio, 613 * ratio, 227 * ratio))
        );
    }
}

#[test]
fn fractional_scaling_preserves_shared_edges_in_both_axes_and_negative_origins() {
    for ratio in [1.25, 1.5, 1.75, 2.25] {
        for origin in [-250, -100, 0, 100] {
            for split in 1..200 {
                let left =
                    dpr::to_device_pixels(Rect::new(origin, origin, split, 50), ratio).unwrap();
                let right = dpr::to_device_pixels(
                    Rect::new(origin + split, origin, 200 - split, 50),
                    ratio,
                )
                .unwrap();
                assert_eq!(left.right_exclusive(), right.left());
                let top =
                    dpr::to_device_pixels(Rect::new(origin, origin, 50, split), ratio).unwrap();
                let bottom = dpr::to_device_pixels(
                    Rect::new(origin, origin + split, 50, 200 - split),
                    ratio,
                )
                .unwrap();
                assert_eq!(top.bottom_exclusive(), bottom.top());
            }
        }
    }
}

#[test]
fn global_points_use_capture_origin_and_ratio() {
    for (global, origin, ratio, expected) in [
        (
            Point::new(100, 200),
            Point::new(0, 0),
            1.0,
            Point::new(100, 200),
        ),
        (
            Point::new(2000, 100),
            Point::new(1920, 0),
            1.5,
            Point::new(120, 150),
        ),
        (
            Point::new(100, 800),
            Point::new(0, 360),
            1.0,
            Point::new(100, 440),
        ),
        (
            Point::new(1930, 5),
            Point::new(1920, 0),
            2.0,
            Point::new(20, 10),
        ),
        (
            Point::new(1920, 0),
            Point::new(1920, 0),
            1.5,
            Point::new(0, 0),
        ),
        (
            Point::new(1921, 1),
            Point::new(1920, 0),
            1.5,
            Point::new(2, 2),
        ),
        (
            Point::new(-1919, -99),
            Point::new(-1920, -100),
            1.5,
            Point::new(2, 2),
        ),
        (
            Point::new(-1921, -101),
            Point::new(-1920, -100),
            1.5,
            Point::new(-2, -2),
        ),
    ] {
        assert_eq!(dpr::to_pixmap_point(global, origin, ratio), Ok(expected));
    }
}

#[test]
fn lengths_preserve_fractional_input_and_round_half_away_from_zero() {
    for (logical, ratio, expected) in [
        (7.0, 1.0, 7),
        (7.0, 1.5, 11),
        (11.0, 1.5, 17),
        (7.0, 2.0, 14),
        (0.0, 1.5, 0),
        (3.5, 2.0, 7),
        (-1.0, 1.5, -2),
    ] {
        assert_eq!(dpr::to_device_length(logical, ratio), Ok(expected));
    }
}

#[test]
fn invalid_inputs_and_overflow_are_reported() {
    for ratio in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            dpr::fit_crop(Size::new(1, 1), Size::new(1, 1), ratio),
            Err(Error::InvalidScale)
        );
        assert_eq!(
            dpr::to_device_pixels(Rect::default(), ratio),
            Err(Error::InvalidScale)
        );
        assert_eq!(dpr::to_device_length(1.0, ratio), Err(Error::InvalidScale));
        assert_eq!(
            dpr::to_pixmap_point(Point::default(), Point::default(), ratio),
            Err(Error::InvalidScale)
        );
    }
    assert_eq!(
        dpr::fit_crop(Size::new(-1, 1), Size::new(1, 1), 1.0),
        Err(Error::InvalidSize)
    );
    assert_eq!(dpr::to_device_length(f64::NAN, 1.0), Err(Error::OutOfRange));
    assert_eq!(
        dpr::to_device_pixels(Rect::new(0, 0, i32::MAX, 1), 2.0),
        Err(Error::OutOfRange)
    );
    assert_eq!(
        dpr::to_device_pixels(Rect::new(-1_000_000_000, 0, 2_000_000_000, 1), 2.0),
        Err(Error::OutOfRange)
    );
    assert_eq!(
        dpr::to_pixmap_point(Point::new(i32::MAX, 0), Point::new(i32::MIN, 0), 1.0),
        Err(Error::OutOfRange)
    );
}
