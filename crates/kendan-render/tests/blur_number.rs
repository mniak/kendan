use kendan_render::{Annotation, Image, Point, Tool, blur_patch, crop, number_stamp, render};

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

fn checkerboard(width: u32, height: u32) -> Image {
    let mut image = solid(width, height, [0; 4]);
    for y in 0..height {
        for x in 0..width {
            let value = if (x + y) % 2 == 0 { 0 } else { 255 };
            let offset = ((y * width + x) * 4) as usize;
            image.rgba[offset..offset + 4].copy_from_slice(&[value, value, value, 255]);
        }
    }
    image
}

#[test]
fn gaussian_smooths_checkerboard_and_changes_only_selected_pixels() {
    let base = checkerboard(48, 40);
    let original = base.clone();
    let blur = annotation(Tool::Blur, (36.0, 32.0), (8.0, 6.0), 6.0);
    let output = render(&base, &[blur]).unwrap();
    for y in 0..base.height {
        for x in 0..base.width {
            if (8..36).contains(&x) && (6..32).contains(&y) {
                assert!((126..=129).contains(&pixel(&output, x, y)[0]));
                assert_eq!(pixel(&output, x, y)[3], 255);
            } else {
                assert_eq!(pixel(&output, x, y), pixel(&base, x, y));
            }
        }
    }
    assert_eq!(base, original);
}

#[test]
fn gaussian_has_smooth_non_block_edges_and_samples_outside_selection() {
    let mut base = solid(64, 32, [0, 0, 0, 255]);
    for y in 0..32 {
        for x in 32..64 {
            let offset = ((y * 64 + x) * 4) as usize;
            base.rgba[offset..offset + 4].copy_from_slice(&[255; 4]);
        }
    }
    let blur = annotation(Tool::Blur, (32.0, 4.0), (48.0, 28.0), 12.0);
    let output = render(&base, &[blur]).unwrap();
    let ramp: Vec<_> = (32..40).map(|x| pixel(&output, x, 16)[0]).collect();
    assert!(ramp[0] > 127 && ramp[0] < 160);
    assert!(ramp.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(pixel(&output, 31, 16), pixel(&base, 31, 16));
}

#[test]
fn blur_filters_prior_drawings_and_leaves_later_drawings_sharp() {
    let base = solid(64, 64, [0, 0, 0, 255]);
    let line = annotation(Tool::Line, (8.0, 32.0), (56.0, 32.0), 2.0);
    let blur = annotation(Tool::Blur, (4.0, 4.0), (60.0, 60.0), 12.0);
    let blurred = render(&base, &[line.clone(), blur.clone()]).unwrap();
    let sharp = render(&base, &[blur, line]).unwrap();
    assert!(pixel(&blurred, 32, 32)[0] < 100);
    assert!(pixel(&blurred, 32, 28)[0] > 0);
    assert_eq!(pixel(&sharp, 32, 32), [240, 30, 10, 255]);
    assert_eq!(pixel(&sharp, 32, 28), [0, 0, 0, 255]);
}

#[test]
fn blur_uses_premultiplied_alpha_without_hidden_rgb_ghosts() {
    let mut base = solid(40, 20, [255, 0, 0, 0]);
    for y in 0..20 {
        let offset = ((y * 40 + 20) * 4) as usize;
        base.rgba[offset..offset + 4].copy_from_slice(&[0, 0, 255, 255]);
    }
    let blur = annotation(Tool::Blur, (10.0, 2.0), (30.0, 18.0), 9.0);
    let result = render(&base, &[blur]).unwrap();
    for x in 15..26 {
        let p = pixel(&result, x, 10);
        assert_eq!(&p[..3], &[0, 0, 255]);
        assert!(p[3] > 0 && p[3] < 255);
    }
    assert_eq!(pixel(&result, 0, 0), [255, 0, 0, 0]);
}

#[test]
fn blur_respects_image_edges_fractional_regions_and_radius_limits() {
    let base = checkerboard(11, 7);
    let blur = annotation(Tool::Blur, (-20.0, -3.0), (5.2, 3.2), 0.1);
    let output = render(&base, std::slice::from_ref(&blur)).unwrap();
    let mut minimum = blur.clone();
    minimum.thickness = 1.0;
    assert_eq!(output, render(&base, &[minimum]).unwrap());
    let mut maximum = blur.clone();
    maximum.thickness = 30.0;
    let mut above = maximum.clone();
    above.thickness = 300.0;
    assert_eq!(
        render(&base, &[maximum]).unwrap(),
        render(&base, &[above]).unwrap()
    );
    for y in 0..7 {
        for x in 0..11 {
            if x >= 6 || y >= 4 {
                assert_eq!(pixel(&output, x, y), pixel(&base, x, y));
            }
        }
    }
    let constant = solid(3, 2, [25, 100, 225, 255]);
    assert_eq!(render(&constant, &[blur]).unwrap(), constant);
}

#[test]
fn cropped_patch_matches_full_composite_with_overlapping_prior_blurs_and_shapes() {
    let base = checkerboard(160, 130);
    let before = vec![
        annotation(Tool::Line, (0.0, 68.0), (150.0, 68.0), 5.0),
        annotation(Tool::Blur, (10.0, 10.0), (110.0, 100.0), 18.0),
        annotation(Tool::Rectangle, (46.0, 48.0), (108.0, 95.0), 3.0),
        annotation(Tool::Number(27), (63.5, 72.5), (63.5, 72.5), 3.0),
        annotation(Tool::Blur, (90.0, 70.0), (140.0, 120.0), 9.0),
    ];
    for (a, b) in [
        ((55.2, 56.8), (96.3, 89.1)),
        ((-5.0, -9.0), (18.0, 16.0)),
        ((145.0, 122.0), (180.0, 140.0)),
    ] {
        let blur = annotation(Tool::Blur, a, b, 12.0);
        let (patch, x, y) = blur_patch(&base, &before, &blur).unwrap();
        let mut all = before.clone();
        all.push(blur);
        let full = render(&base, &all).unwrap();
        assert_eq!(patch, crop(&full, x, y, patch.width, patch.height).unwrap());
    }
}

#[test]
fn blur_validation_empty_regions_and_transparent_tool_color() {
    let base = checkerboard(16, 16);
    let mut blur = annotation(Tool::Blur, (2.0, 2.0), (12.0, 12.0), 4.0);
    let expected = render(&base, std::slice::from_ref(&blur)).unwrap();
    blur.color = [0; 4];
    assert_eq!(
        render(&base, std::slice::from_ref(&blur)).unwrap(),
        expected
    );
    for invalid in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::MAX] {
        blur.thickness = invalid;
        assert!(render(&base, std::slice::from_ref(&blur)).is_err());
        assert!(blur_patch(&base, &[], &blur).is_err());
    }
    blur.thickness = 2.0;
    for points in [
        vec![],
        vec![Point { x: 2.0, y: 2.0 }],
        vec![Point { x: 2.0, y: 2.0 }; 3],
    ] {
        blur.points = points;
        assert!(render(&base, std::slice::from_ref(&blur)).is_err());
        assert!(blur_patch(&base, &[], &blur).is_err());
    }
    for (a, b) in [((3.2, 3.2), (3.2, 9.0)), ((-9.0, -9.0), (-1.0, -1.0))] {
        let blur = annotation(Tool::Blur, a, b, 3.0);
        assert_eq!(render(&base, std::slice::from_ref(&blur)).unwrap(), base);
        assert!(blur_patch(&base, &[], &blur).is_err());
    }
    let line = annotation(Tool::Line, (2.0, 2.0), (12.0, 12.0), 2.0);
    assert!(blur_patch(&base, &[], &line).is_err());
    let blur = annotation(Tool::Blur, (2.0, 2.0), (12.0, 12.0), 2.0);
    let invalid = solid(0, 1, [0; 4]);
    assert!(blur_patch(&invalid, &[], &blur).is_err());
    let mut invalid = line;
    invalid.thickness = f32::NAN;
    assert!(blur_patch(&base, &[invalid], &blur).is_err());
}

#[test]
fn number_stamps_have_shared_radius_center_padding_and_distinct_readable_digits() {
    let one = number_stamp(1, [240, 30, 10, 255], 3.0).unwrap();
    let two = number_stamp(2, [240, 30, 10, 255], 3.0).unwrap();
    assert_eq!((one.width, one.height), (34, 34));
    assert_ne!(one, two);
    for stamp in [&one, &two] {
        let white = stamp
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[..3] == [255; 3])
            .count();
        assert!(white > 60);
        for coordinate in 0..stamp.width {
            assert_eq!(pixel(stamp, coordinate, 0)[3], 0);
            assert_eq!(pixel(stamp, coordinate, stamp.height - 1)[3], 0);
            assert_eq!(pixel(stamp, 0, coordinate)[3], 0);
            assert_eq!(pixel(stamp, stamp.width - 1, coordinate)[3], 0);
        }
    }
    assert_eq!(number_stamp(1, [255; 4], 3.25).unwrap().width, 36);
}

#[test]
fn multi_digit_text_is_centered_and_fits_inside_the_circle() {
    for number in [1, 2, 12, 128, 1000, u32::MAX] {
        let stamp = number_stamp(number, [0, 0, 0, 255], 8.0).unwrap();
        let center = stamp.width as f32 / 2.0;
        let mut bounds = (stamp.width, stamp.height, 0, 0);
        let mut count = 0;
        for y in 4..stamp.height - 4 {
            for x in 4..stamp.width - 4 {
                if (x as f32 + 0.5 - center).hypot(y as f32 + 0.5 - center) < 18.0
                    && pixel(&stamp, x, y)[0] > 80
                {
                    bounds.0 = bounds.0.min(x);
                    bounds.1 = bounds.1.min(y);
                    bounds.2 = bounds.2.max(x);
                    bounds.3 = bounds.3.max(y);
                    count += 1;
                }
            }
        }
        assert!(count > 20, "number {number}");
        assert!(
            ((bounds.0 + bounds.2 + 1) as f32 / 2.0 - center).abs() <= 1.5,
            "number {number}: {bounds:?}"
        );
        assert!(
            ((bounds.1 + bounds.3 + 1) as f32 / 2.0 - center).abs() <= 1.5,
            "number {number}: {bounds:?}"
        );
        assert!(bounds.0 >= 6 && bounds.2 < stamp.width - 6);
        assert!(bounds.1 >= 6 && bounds.3 < stamp.height - 6);
    }
}

#[test]
fn number_text_and_outline_contrast_with_light_and_dark_fills() {
    for (fill, ink) in [([255, 255, 255, 255], 0), ([0, 0, 0, 255], 255)] {
        let stamp = number_stamp(8, fill, 4.0).unwrap();
        let middle = stamp.width / 2;
        assert_eq!(pixel(&stamp, middle, 1), [ink, ink, ink, 255]);
        let ink_count = (8..stamp.height - 8)
            .flat_map(|y| (8..stamp.width - 8).map(move |x| (x, y)))
            .filter(|&(x, y)| pixel(&stamp, x, y) == [ink, ink, ink, 255])
            .count();
        assert!(ink_count > 20);
    }
}

#[test]
fn rendered_number_matches_public_stamp_at_rounded_first_point_origin_and_clips() {
    let base = solid(80, 80, [0; 4]);
    let number = annotation(Tool::Number(42), (40.25, 40.75), (40.25, 40.75), 4.0);
    let stamp = number_stamp(42, number.color, number.thickness).unwrap();
    let output = render(&base, std::slice::from_ref(&number)).unwrap();
    let x = (number.points[0].x - stamp.width as f32 / 2.0).round() as u32;
    let y = (number.points[0].y - stamp.height as f32 / 2.0).round() as u32;
    assert_eq!(
        crop(&output, x, y, stamp.width, stamp.height).unwrap(),
        stamp
    );
    let number = annotation(Tool::Number(42), (0.0, 0.0), (0.0, 0.0), 4.0);
    let output = render(&base, &[number]).unwrap();
    assert_eq!(
        crop(&output, 0, 0, stamp.width / 2, stamp.height / 2).unwrap(),
        crop(
            &stamp,
            stamp.width / 2,
            stamp.height / 2,
            stamp.width / 2,
            stamp.height / 2
        )
        .unwrap()
    );
    assert_eq!(base, solid(80, 80, [0; 4]));
}

#[test]
fn number_validation_and_transparency() {
    let base = solid(32, 32, [12, 34, 56, 128]);
    assert!(number_stamp(0, [255; 4], 2.0).is_err());
    let zero = annotation(Tool::Number(0), (16.0, 16.0), (16.0, 16.0), 2.0);
    assert!(render(&base, &[zero]).is_err());
    for thickness in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::MAX, 10000.0] {
        assert!(number_stamp(1, [0; 4], thickness).is_err());
        let number = annotation(Tool::Number(1), (16.0, 16.0), (16.0, 16.0), thickness);
        assert!(render(&base, &[number]).is_err());
    }
    for points in [
        vec![],
        vec![Point { x: 16.0, y: 16.0 }],
        vec![Point { x: 16.0, y: 16.0 }; 3],
        vec![
            Point {
                x: f32::NAN,
                y: 16.0
            };
            2
        ],
    ] {
        let mut number = annotation(Tool::Number(1), (16.0, 16.0), (16.0, 16.0), 2.0);
        number.points = points;
        assert!(render(&base, &[number]).is_err());
    }
    let stamp = number_stamp(99, [255, 20, 30, 0], 3.0).unwrap();
    assert!(stamp.rgba.iter().all(|&byte| byte == 0));
    let mut number = annotation(Tool::Number(99), (16.0, 16.0), (16.0, 16.0), 3.0);
    number.color[3] = 0;
    assert_eq!(render(&base, &[number]).unwrap(), base);
}
