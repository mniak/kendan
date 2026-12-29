use kendan_render::{Annotation, Image, Point, Tool, blur_patch, crop, render};

fn annotation(tool: Tool, a: (f32, f32), b: (f32, f32), thickness: f32) -> Annotation {
    Annotation {
        tool,
        points: vec![Point { x: a.0, y: a.1 }, Point { x: b.0, y: b.1 }],
        color: [0; 4],
        thickness,
        text: None,
    }
}

fn image(width: u32, height: u32, color: impl Fn(u32, u32) -> [u8; 4]) -> Image {
    let mut rgba = Vec::new();
    for y in 0..height {
        for x in 0..width {
            rgba.extend(color(x, y));
        }
    }
    Image {
        width,
        height,
        rgba,
    }
}

fn pixel(image: &Image, x: u32, y: u32) -> [u8; 4] {
    let offset = ((y * image.width + x) * 4) as usize;
    image.rgba[offset..offset + 4].try_into().unwrap()
}

fn assert_block(image: &Image, bounds: (u32, u32, u32, u32), expected: [u8; 4]) {
    for y in bounds.1..bounds.3 {
        for x in bounds.0..bounds.2 {
            assert_eq!(pixel(image, x, y), expected, "pixel at {x}, {y}");
        }
    }
}

#[test]
fn square_blocks_average_pixels_and_partial_edges_without_changing_outside() {
    let base = image(16, 14, |x, y| [(x * 10) as u8, (y * 16) as u8, 0, 255]);
    let original = base.clone();
    let effect = annotation(Tool::Pixelate, (12.2, 10.1), (3.7, 2.8), 4.0);
    let output = render(&base, &[effect]).unwrap();
    for (left, right, red) in [(3, 7, 45), (7, 11, 85), (11, 13, 115)] {
        for (top, bottom, green) in [(2, 6, 56), (6, 10, 120), (10, 11, 160)] {
            assert_block(&output, (left, top, right, bottom), [red, green, 0, 255]);
        }
    }
    for y in 0..base.height {
        for x in 0..base.width {
            if !(3..13).contains(&x) || !(2..11).contains(&y) {
                assert_eq!(pixel(&output, x, y), pixel(&base, x, y));
            }
        }
    }
    assert_eq!(base, original);
}

#[test]
fn clipped_grid_stays_anchored_to_unclipped_annotation_minimum() {
    let base = image(7, 6, |x, y| [(x * 20) as u8, (y * 20) as u8, 0, 255]);
    let effect = annotation(Tool::Pixelate, (-3.2, -2.1), (10.0, 9.0), 4.0);
    let output = render(&base, std::slice::from_ref(&effect)).unwrap();
    for (left, right, red) in [(0, 4, 30), (4, 7, 100)] {
        for (top, bottom, green) in [(0, 1, 0), (1, 5, 50), (5, 6, 100)] {
            assert_block(&output, (left, top, right, bottom), [red, green, 0, 255]);
        }
    }
    let mut reversed = effect;
    reversed.points.reverse();
    assert_eq!(output, render(&base, &[reversed]).unwrap());
}

#[test]
fn pixelated_blocks_and_gaussian_ramp_are_distinct() {
    let base = image(
        24,
        16,
        |x, _| if x < 11 { [0, 0, 0, 255] } else { [255; 4] },
    );
    let pixelate = annotation(Tool::Pixelate, (3.0, 2.0), (21.0, 14.0), 6.0);
    let blur = Annotation {
        tool: Tool::Blur,
        ..pixelate.clone()
    };
    let blocked = render(&base, &[pixelate]).unwrap();
    let smooth = render(&base, &[blur]).unwrap();
    assert_block(&blocked, (9, 2, 15, 8), [170, 170, 170, 255]);
    assert!(pixel(&smooth, 10, 5)[0] < pixel(&smooth, 11, 5)[0]);
    assert_ne!(blocked, smooth);
}

#[test]
fn block_size_is_rounded_up_and_clamped_to_two_through_sixty_four() {
    let base = image(140, 80, |x, y| [(x * 17) as u8, (y * 23) as u8, 0, 255]);
    for (size, equivalent) in [(0.1, 2.0), (1.9, 2.0), (3.1, 4.0), (400.0, 64.0)] {
        let effect = annotation(Tool::Pixelate, (3.0, 5.0), (137.0, 78.0), size);
        let clamped = Annotation {
            thickness: equivalent,
            ..effect.clone()
        };
        assert_eq!(
            render(&base, &[effect]).unwrap(),
            render(&base, &[clamped]).unwrap()
        );
    }
}

#[test]
fn blocks_average_premultiplied_rgba_and_follow_annotation_order() {
    let base = image(8, 8, |x, _| {
        if x % 4 == 0 {
            [0, 0, 255, 255]
        } else {
            [255, 0, 0, 0]
        }
    });
    let effect = annotation(Tool::Pixelate, (2.0, 2.0), (6.0, 6.0), 4.0);
    let output = render(&base, std::slice::from_ref(&effect)).unwrap();
    assert_block(&output, (2, 2, 6, 6), [0, 0, 255, 64]);
    assert_eq!(pixel(&output, 1, 1), [255, 0, 0, 0]);

    let base = image(8, 8, |_, _| [0, 0, 0, 0]);
    let mut line = annotation(Tool::Line, (0.0, 3.0), (8.0, 3.0), 2.0);
    line.color = [0, 255, 0, 128];
    let blocked = render(&base, &[line.clone(), effect.clone()]).unwrap();
    assert_block(&blocked, (2, 2, 6, 6), [0, 255, 0, 64]);
    let sharp = render(&base, &[effect, line]).unwrap();
    assert_eq!(pixel(&sharp, 3, 3), [0, 255, 0, 128]);
    assert_eq!(pixel(&sharp, 3, 4), [0; 4]);
}

#[test]
fn patches_match_export_for_nested_pixelate_gaussian_and_text_dependencies() {
    let base = image(240, 180, |x, y| {
        [
            (x * 43 + y * 17) as u8,
            (x * 7 + y * 53) as u8,
            (x * 29 + y * 11) as u8,
            (x * 13 + y * 19) as u8,
        ]
    });
    let mut text = annotation(Tool::Text, (10.5, 12.5), (10.5, 12.5), 28.0);
    text.text = Some("São João\nPixel blocks".into());
    text.color = [200, 40, 70, 160];
    let before = vec![
        annotation(Tool::Blur, (2.0, 3.0), (220.0, 160.0), 7.0),
        text.clone(),
        annotation(Tool::Pixelate, (-5.2, -7.8), (230.0, 170.0), 23.0),
        annotation(Tool::Blur, (20.0, 15.0), (205.0, 145.0), 11.0),
        text,
        annotation(Tool::Pixelate, (17.3, 19.7), (195.2, 155.1), 17.0),
    ];
    for tool in [Tool::Blur, Tool::Pixelate] {
        for (a, b) in [
            ((73.2, 51.7), (95.3, 83.1)),
            ((181.0, 129.0), (172.0, 126.0)),
            ((-4.0, -6.0), (12.1, 14.1)),
            ((223.0, 163.0), (250.0, 190.0)),
        ] {
            let effect = annotation(tool, a, b, 8.0);
            let (patch, x, y) = blur_patch(&base, &before, &effect).unwrap();
            let mut all = before.clone();
            all.push(effect);
            let full = render(&base, &all).unwrap();
            assert_eq!(
                patch,
                crop(&full, x, y, patch.width, patch.height).unwrap(),
                "{tool:?} at {a:?}"
            );
        }
    }
}

#[test]
fn pixelate_patch_can_render_on_worker_and_matches_translated_export() {
    let base = image(100, 80, |x, y| [(x * 13) as u8, (y * 17) as u8, 0, 255]);
    let prior = annotation(Tool::Pixelate, (7.5, 9.5), (84.0, 72.0), 13.0);
    let effect = annotation(Tool::Pixelate, (31.5, 30.5), (55.2, 50.3), 7.0);
    let full = render(&base, &[prior.clone(), effect.clone()]).unwrap();
    let (patch, x, y) = std::thread::spawn(move || blur_patch(&base, &[prior], &effect))
        .join()
        .unwrap()
        .unwrap();
    assert_eq!(patch, crop(&full, x, y, patch.width, patch.height).unwrap());
}

#[test]
fn pixelate_validates_geometry_and_empty_regions_and_ignores_tool_color() {
    let base = image(16, 16, |x, y| [(x * 16) as u8, (y * 16) as u8, 0, 255]);
    let effect = annotation(Tool::Pixelate, (2.0, 2.0), (12.0, 12.0), 4.0);
    let colored = Annotation {
        color: [255; 4],
        ..effect.clone()
    };
    assert_eq!(
        render(&base, std::slice::from_ref(&effect)).unwrap(),
        render(&base, &[colored]).unwrap()
    );
    for thickness in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::MAX] {
        let invalid = Annotation {
            thickness,
            ..effect.clone()
        };
        assert!(render(&base, std::slice::from_ref(&invalid)).is_err());
        assert!(blur_patch(&base, &[], &invalid).is_err());
    }
    for points in [
        vec![],
        vec![Point { x: 2.0, y: 2.0 }],
        vec![
            Point {
                x: f32::NAN,
                y: 2.0
            };
            2
        ],
        vec![Point { x: 2.0, y: 2.0 }; 3],
    ] {
        let invalid = Annotation {
            points,
            ..effect.clone()
        };
        assert!(render(&base, std::slice::from_ref(&invalid)).is_err());
        assert!(blur_patch(&base, &[], &invalid).is_err());
    }
    for (a, b) in [((3.2, 3.2), (3.2, 9.0)), ((-9.0, -9.0), (-1.0, -1.0))] {
        let empty = annotation(Tool::Pixelate, a, b, 4.0);
        assert_eq!(render(&base, std::slice::from_ref(&empty)).unwrap(), base);
        assert!(blur_patch(&base, &[], &empty).is_err());
    }
}
