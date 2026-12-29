use kendan_render::{
    Annotation, Image, Point, Tool, blur_patch, crop, effect_patch, number_patch,
    number_stamp_styled, render,
};

fn solid(width: u32, height: u32, color: [u8; 4]) -> Image {
    Image {
        width,
        height,
        rgba: color.repeat(width as usize * height as usize),
    }
}

fn pixel(image: &Image, x: u32, y: u32) -> [u8; 4] {
    let offset = ((y * image.width + x) * 4) as usize;
    image.rgba[offset..offset + 4].try_into().unwrap()
}

fn annotation(tool: Tool, a: (f32, f32), b: (f32, f32), thickness: f32) -> Annotation {
    Annotation {
        tool,
        points: vec![Point { x: a.0, y: a.1 }, Point { x: b.0, y: b.1 }],
        color: [240, 30, 10, 255],
        thickness,
        text: None,
    }
}

#[test]
fn filled_rectangle_expands_with_size_and_rounds_corners() {
    let base = solid(80, 80, [0; 4]);
    let rect = annotation(Tool::FilledRectangle, (60.0, 60.0), (20.0, 20.0), 10.0);
    let output = render(&base, std::slice::from_ref(&rect)).unwrap();
    assert_eq!(pixel(&output, 40, 40), rect.color);
    assert_eq!(pixel(&output, 40, 14), rect.color);
    assert_eq!(pixel(&output, 14, 14), [0; 4]);
    assert_eq!(pixel(&output, 40, 13), [0; 4]);
    assert_eq!(pixel(&output, 65, 40), rect.color);
    assert_eq!(pixel(&output, 66, 40), [0; 4]);
    let mut square = rect.clone();
    square.thickness = 0.0;
    let output = render(&base, &[square]).unwrap();
    assert_eq!(pixel(&output, 20, 20), rect.color);
    assert_eq!(pixel(&output, 19, 20), [0; 4]);
}

#[test]
fn marker_multiplies_at_35_percent_with_fourteen_pixel_padding_and_square_caps() {
    let base = solid(80, 60, [200, 100, 80, 255]);
    let mut marker = annotation(Tool::Marker, (25.0, 30.0), (55.0, 30.0), 6.0);
    marker.color = [255, 0, 0, 255];
    let output = render(&base, &[marker.clone()]).unwrap();
    for (actual, expected) in pixel(&output, 40, 30).into_iter().zip([200u8, 65, 52, 255]) {
        assert!(actual.abs_diff(expected) <= 1);
    }
    assert_eq!(pixel(&output, 15, 20), pixel(&output, 40, 30));
    assert_eq!(pixel(&output, 14, 20), pixel(&base, 14, 20));
    assert_eq!(pixel(&output, 40, 19), pixel(&base, 40, 19));
    let twice = render(&base, &[marker.clone(), marker.clone()]).unwrap();
    assert!(pixel(&twice, 40, 30)[1] < pixel(&output, 40, 30)[1]);
    let transparent = solid(80, 60, [0; 4]);
    let output = render(&transparent, &[marker.clone()]).unwrap();
    let p = pixel(&output, 40, 30);
    assert_eq!(&p[..3], &[255, 0, 0]);
    assert!(p[3].abs_diff(89) <= 1);
    marker.color[3] = 128;
    let output = render(&transparent, &[marker]).unwrap();
    assert!(pixel(&output, 40, 30)[3].abs_diff(45) <= 1);
}

#[test]
fn marker_uses_prior_composite_and_later_shapes_cover_it() {
    let base = solid(80, 60, [255; 4]);
    let mut fill = annotation(Tool::FilledRectangle, (10.0, 10.0), (70.0, 50.0), 0.0);
    fill.color = [0, 100, 200, 255];
    let mut marker = annotation(Tool::Marker, (20.0, 30.0), (60.0, 30.0), 2.0);
    marker.color = [255, 0, 0, 255];
    let after = render(&base, &[fill.clone(), marker.clone()]).unwrap();
    let before = render(&base, &[marker, fill.clone()]).unwrap();
    assert_eq!(pixel(&before, 40, 30), fill.color);
    for (actual, expected) in pixel(&after, 40, 30).into_iter().zip([0u8, 65, 130, 255]) {
        assert!(actual.abs_diff(expected) <= 1);
    }
}

#[test]
fn inversion_preserves_exact_alpha_and_hidden_rgb_and_is_an_involution() {
    let base = Image {
        width: 4,
        height: 1,
        rgba: vec![
            23, 91, 177, 1, 80, 150, 200, 0, 13, 27, 41, 128, 10, 20, 30, 255,
        ],
    };
    let mut invert = annotation(Tool::Invert, (-5.0, -4.0), (4.0, 1.0), 0.0);
    invert.color = [0; 4];
    let output = render(&base, &[invert.clone()]).unwrap();
    for x in 0..4 {
        let p = pixel(&base, x, 0);
        assert_eq!(
            pixel(&output, x, 0),
            [255 - p[0], 255 - p[1], 255 - p[2], p[3]]
        );
    }
    assert_eq!(render(&base, &[invert.clone(), invert]).unwrap(), base);
}

#[test]
fn inversion_respects_order_clipping_and_fractional_region_edges() {
    let base = solid(64, 64, [20, 40, 60, 255]);
    let fill = annotation(Tool::FilledRectangle, (10.0, 10.0), (50.0, 50.0), 0.0);
    let invert = annotation(Tool::Invert, (40.2, 40.2), (20.8, -5.0), 1.0);
    let output = render(&base, &[fill.clone(), invert.clone()]).unwrap();
    assert_eq!(pixel(&output, 30, 30), [15, 225, 245, 255]);
    assert_eq!(pixel(&output, 20, 0), [235, 215, 195, 255]);
    assert_eq!(pixel(&output, 40, 40), [15, 225, 245, 255]);
    assert_eq!(pixel(&output, 41, 40), fill.color);
    assert_eq!(pixel(&output, 19, 0), pixel(&base, 19, 0));
    let reverse = render(&base, &[invert, fill.clone()]).unwrap();
    assert_eq!(pixel(&reverse, 30, 30), fill.color);
}

#[test]
fn curved_arrow_has_concave_head_straight_shaft_and_reverse_swaps_endpoints() {
    let base = solid(140, 100, [0; 4]);
    let straight = annotation(
        Tool::ArrowStyled {
            curved: false,
            reverse: false,
        },
        (20.0, 50.0),
        (110.0, 50.0),
        4.0,
    );
    let mut curved = straight.clone();
    curved.tool = Tool::ArrowStyled {
        curved: true,
        reverse: false,
    };
    let default_image = render(&base, std::slice::from_ref(&straight)).unwrap();
    let curved_image = render(&base, &[curved.clone()]).unwrap();
    assert_eq!(pixel(&default_image, 84, 54), straight.color);
    assert!(pixel(&curved_image, 84, 54)[3] < 128);
    assert_eq!(pixel(&curved_image, 92, 50), straight.color);
    assert_eq!(pixel(&curved_image, 40, 50), straight.color);
    assert_eq!(pixel(&curved_image, 18, 50), [0; 4]);
    assert_eq!(pixel(&default_image, 18, 50), straight.color);
    for curved in [false, true] {
        let mut reverse = straight.clone();
        reverse.tool = Tool::ArrowStyled {
            curved,
            reverse: true,
        };
        let mut swapped = reverse.clone();
        swapped.tool = Tool::ArrowStyled {
            curved,
            reverse: false,
        };
        swapped.points.swap(0, 1);
        assert_eq!(
            render(&base, &[reverse]).unwrap(),
            render(&base, &[swapped]).unwrap()
        );
    }
    let mut legacy = straight.clone();
    legacy.tool = Tool::Arrow;
    assert_eq!(render(&base, &[legacy]).unwrap(), default_image);
}

#[test]
fn short_arrows_keep_original_full_head_width_and_degenerate_arrows_are_empty() {
    let base = solid(80, 80, [0; 4]);
    for curved in [false, true] {
        let arrow = annotation(
            Tool::ArrowStyled {
                curved,
                reverse: false,
            },
            (30.0, 40.0),
            (34.0, 40.0),
            4.0,
        );
        let output = render(&base, std::slice::from_ref(&arrow)).unwrap();
        assert!(pixel(&output, if curved { 31 } else { 30 }, 34)[3] > 0);
        let mut zero = arrow;
        zero.points[1] = zero.points[0];
        assert_eq!(render(&base, &[zero]).unwrap(), base);
    }
}

#[test]
fn counter_patch_contains_complete_pointer_and_fractional_bubble_with_padding() {
    let base = solid(180, 160, [0; 4]);
    for tip in [(145.0, 110.0), (10.0, 120.0), (90.0, 5.0), (15.0, 5.0)] {
        let counter = annotation(
            Tool::NumberStyled {
                number: 42,
                outline: true,
            },
            (70.25, 60.75),
            tip,
            5.0,
        );
        let (patch, x, y) = number_patch(&counter).unwrap();
        assert!(x >= 0 && y >= 0);
        let full = render(&base, std::slice::from_ref(&counter)).unwrap();
        assert_eq!(
            patch,
            crop(&full, x as u32, y as u32, patch.width, patch.height).unwrap()
        );
        let mut opaque = 0;
        for py in 0..patch.height {
            for px in 0..patch.width {
                if px == 0 || py == 0 || px + 1 == patch.width || py + 1 == patch.height {
                    assert_eq!(pixel(&patch, px, py)[3], 0);
                }
                if pixel(&patch, px, py)[3] != 0 {
                    opaque += 1;
                }
            }
        }
        assert!(opaque > 1600);
        let midpoint = (
            (counter.points[0].x + tip.0) / 2.0,
            (counter.points[0].y + tip.1) / 2.0,
        );
        assert_eq!(
            pixel(&full, midpoint.0 as u32, midpoint.1 as u32),
            counter.color
        );
    }
}

#[test]
fn counter_radius_outline_rings_and_pointer_threshold_follow_original() {
    let plain = number_stamp_styled(8, [240, 30, 10, 255], 3.0, false).unwrap();
    let outlined = number_stamp_styled(8, [240, 30, 10, 255], 3.0, true).unwrap();
    assert_eq!((plain.width, plain.height), (44, 44));
    assert_eq!(pixel(&plain, 22, 4), [240, 30, 10, 255]);
    assert_eq!(pixel(&plain, 22, 2), [0; 4]);
    assert!(pixel(&outlined, 22, 2)[3] > 200);
    let ring = pixel(&outlined, 22, 3);
    assert_eq!(ring[3], 255);
    assert!(ring[0] < 128 && ring[0] == ring[1] && ring[1] == ring[2]);
    let counter = annotation(
        Tool::NumberStyled {
            number: 8,
            outline: false,
        },
        (50.0, 50.0),
        (68.0, 50.0),
        3.0,
    );
    let mut centered = counter.clone();
    centered.points[1] = centered.points[0];
    assert_eq!(
        number_patch(&counter).unwrap(),
        number_patch(&centered).unwrap()
    );
    let mut pointer = counter;
    pointer.points[1].x = 100.0;
    let (patch, x, y) = number_patch(&pointer).unwrap();
    assert_eq!(
        pixel(&patch, (80 - x) as u32, (50 - y) as u32),
        pointer.color
    );
}

#[test]
fn styled_digits_fit_radius_wide_box_and_contrast_remains_opaque() {
    for number in [1, 12, 999, u32::MAX] {
        let stamp = number_stamp_styled(number, [0, 0, 0, 255], 10.0, false).unwrap();
        let center = stamp.width / 2;
        let mut count = 0;
        for y in 0..stamp.height {
            for x in 0..stamp.width {
                if pixel(&stamp, x, y)[0] > 0 {
                    assert!(x.abs_diff(center) <= 14);
                    assert!(y.abs_diff(center) <= 14);
                    count += 1;
                }
            }
        }
        assert!(count > 10, "{number}");
    }
    let stamp = number_stamp_styled(8, [0, 0, 0, 0], 5.0, true).unwrap();
    assert!(stamp.rgba.as_chunks::<4>().0.iter().any(|p| p[3] == 255));
}

#[test]
fn effect_patches_match_final_crops_and_cover_all_modified_pixels_in_order() {
    let base = solid(180, 160, [24, 65, 120, 128]);
    let before = vec![
        annotation(Tool::FilledRectangle, (20.0, 30.0), (125.0, 115.0), 7.0),
        annotation(Tool::Marker, (12.0, 80.0), (130.0, 40.0), 5.0),
        annotation(Tool::Invert, (55.0, 40.0), (150.0, 120.0), 1.0),
        annotation(Tool::Blur, (20.0, 20.0), (160.0, 135.0), 9.0),
    ];
    let previous = render(&base, &before).unwrap();
    for tool in [
        Tool::FilledRectangle,
        Tool::Marker,
        Tool::Invert,
        Tool::ArrowStyled {
            curved: true,
            reverse: true,
        },
        Tool::NumberStyled {
            number: 123,
            outline: true,
        },
    ] {
        let effect = annotation(tool, (60.25, 50.75), (150.0, 120.0), 6.0);
        let (patch, x, y) = effect_patch(&base, &before, &effect).unwrap();
        let mut all = before.clone();
        all.push(effect);
        let full = render(&base, &all).unwrap();
        assert_eq!(patch, crop(&full, x, y, patch.width, patch.height).unwrap());
        for py in 0..base.height {
            for px in 0..base.width {
                if px < x || py < y || px >= x + patch.width || py >= y + patch.height {
                    assert_eq!(pixel(&full, px, py), pixel(&previous, px, py));
                }
            }
        }
    }
    let blur = annotation(Tool::Blur, (60.0, 50.0), (120.0, 110.0), 3.0);
    let (patch, x, y) = blur_patch(&base, &before, &blur).unwrap();
    let mut all = before;
    all.push(blur);
    let full = render(&base, &all).unwrap();
    assert_eq!(patch, crop(&full, x, y, patch.width, patch.height).unwrap());
}

#[test]
fn new_apis_validate_geometry_numbers_and_patch_intersections() {
    let base = solid(40, 40, [255; 4]);
    assert!(number_stamp_styled(0, [255; 4], 3.0, true).is_err());
    for size in [-1.0, f32::NAN, f32::INFINITY, 10000.0] {
        assert!(number_stamp_styled(1, [255; 4], size, false).is_err());
    }
    assert!(number_stamp_styled(1, [255; 4], 0.0, true).is_ok());
    let line = annotation(Tool::Line, (10.0, 10.0), (20.0, 20.0), 1.0);
    assert!(number_patch(&line).is_err());
    let outside = annotation(Tool::Invert, (-20.0, -20.0), (-10.0, -10.0), 1.0);
    assert_eq!(render(&base, std::slice::from_ref(&outside)).unwrap(), base);
    assert!(effect_patch(&base, &[], &outside).is_err());
    let mut invalid = line.clone();
    invalid.points[0].x = f32::NAN;
    assert!(effect_patch(&base, &[invalid], &line).is_err());
}
