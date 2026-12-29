use kendan_render::{Annotation, Image, Point, Tool, blur_patch, crop, render, text_stamp};

fn solid(width: u32, height: u32, color: [u8; 4]) -> Image {
    Image {
        width,
        height,
        rgba: color.repeat(width as usize * height as usize),
    }
}

fn text(content: &str, x: f32, y: f32, size: f32) -> Annotation {
    Annotation {
        tool: Tool::Text,
        points: vec![Point { x, y }; 2],
        color: [230, 45, 90, 255],
        thickness: size,
        text: Some(content.into()),
    }
}

fn pixel(image: &Image, x: u32, y: u32) -> [u8; 4] {
    let offset = (y as usize * image.width as usize + x as usize) * 4;
    image.rgba[offset..offset + 4].try_into().unwrap()
}

fn assert_padding(image: &Image) {
    for y in 0..image.height {
        for x in 0..image.width {
            if x < 2 || y < 2 || x >= image.width - 2 || y >= image.height - 2 {
                assert_eq!(pixel(image, x, y), [0; 4], "padding at {x}, {y}");
            }
        }
    }
    assert!(image.rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
}

#[test]
fn portuguese_accents_combining_marks_and_bearings_have_transparent_padding() {
    for content in [
        "Olá, ação! São João — café",
        "ÁÉÍÓÚ àêõ ç jg",
        "A\u{301}\u{302}\u{303}\u{308}j\u{323}",
    ] {
        let stamp = text_stamp(content, [255; 4], 38.0).unwrap();
        assert_padding(&stamp);
        assert_eq!(stamp, text_stamp(content, [255; 4], 38.0).unwrap());
    }
    assert_ne!(
        text_stamp("ação", [255; 4], 32.0).unwrap(),
        text_stamp("acao", [255; 4], 32.0).unwrap(),
    );
}

#[test]
fn multiline_preserves_explicit_blank_lines_and_does_not_wrap_long_paragraphs() {
    let one = text_stamp("Olá", [255; 4], 40.0).unwrap();
    let two = text_stamp("Olá\nOlá", [255; 4], 40.0).unwrap();
    let blank = text_stamp("Olá\n\nOlá", [255; 4], 40.0).unwrap();
    assert_eq!(one.width, two.width);
    assert_eq!(two.width, blank.width);
    assert_eq!(two.height - one.height, 52);
    assert_eq!(blank.height - two.height, 52);
    assert_eq!(crop(&two, 0, 0, one.width, one.height).unwrap(), one);
    assert_eq!(crop(&two, 0, 52, one.width, one.height).unwrap(), one);
    assert_eq!(crop(&blank, 0, 104, one.width, one.height).unwrap(), one);
    let long = text_stamp(&"Olá mundo ".repeat(100), [255; 4], 40.0).unwrap();
    assert_eq!(long.height, one.height);
    assert!(long.width > 10_000);
    assert_eq!(text_stamp("Olá\r\nOlá", [255; 4], 40.0).unwrap(), two);
    assert_eq!(
        text_stamp("Olá\n", [255; 4], 40.0).unwrap().height,
        two.height
    );
}

#[test]
fn transparency_and_selected_color_survive_compositing() {
    let transparent = text_stamp("ação", [255, 20, 30, 0], 32.0).unwrap();
    assert!(transparent.rgba.iter().all(|&v| v == 0));
    let stamp = text_stamp("ação", [255, 0, 255, 128], 32.0).unwrap();
    assert!(stamp.rgba.as_chunks::<4>().0.iter().any(|p| p[3] == 128));
    for p in stamp.rgba.as_chunks::<4>().0 {
        assert!(p[3] <= 128);
        if p[3] > 0 {
            assert_eq!(&p[..3], &[255, 0, 255]);
        }
    }
    let mut annotation = text("ação", 0.0, 0.0, 32.0);
    annotation.color = [255, 0, 255, 128];
    let base = solid(stamp.width, stamp.height, [0, 0, 255, 255]);
    let output = render(&base, std::slice::from_ref(&annotation)).unwrap();
    for (source, result) in stamp
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(output.rgba.as_chunks::<4>().0)
    {
        assert_eq!(*result, [source[3], 0, 255, 255]);
    }
    annotation.color[3] = 0;
    let base = solid(stamp.width, stamp.height, [23, 91, 177, 1]);
    assert_eq!(render(&base, &[annotation]).unwrap(), base);
}

#[test]
fn public_stamp_matches_render_at_top_left_rounded_anchor_and_clipped_edges() {
    for color in [[230, 45, 90, 255], [23, 91, 177, 73]] {
        let mut annotation = text("São João\njá", 20.25, 30.75, 24.0);
        annotation.color = color;
        annotation.points[1] = Point { x: 1.0, y: 2.0 };
        let stamp = text_stamp(annotation.text.as_deref().unwrap(), color, 24.0).unwrap();
        let base = solid(stamp.width + 50, stamp.height + 60, [0; 4]);
        let full = render(&base, std::slice::from_ref(&annotation)).unwrap();
        assert_eq!(
            crop(&full, 20, 31, stamp.width, stamp.height).unwrap(),
            stamp
        );
        annotation.points[0] = Point { x: -12.5, y: -9.5 };
        let clipped = render(&base, &[annotation]).unwrap();
        assert_eq!(
            crop(&clipped, 0, 0, stamp.width - 12, stamp.height - 9).unwrap(),
            crop(&stamp, 12, 9, stamp.width - 12, stamp.height - 9).unwrap(),
        );
    }
}

#[test]
fn blur_crop_matches_full_render_when_text_anchor_is_outside_and_prior_blurs_overlap() {
    let base = solid(500, 240, [17, 40, 60, 255]);
    let annotation = text("ação antes do blur\nSão João", 10.5, 20.5, 32.0);
    let prior_blur = Annotation {
        tool: Tool::Blur,
        points: vec![Point { x: 110.0, y: 10.0 }, Point { x: 320.0, y: 140.0 }],
        color: [0; 4],
        thickness: 15.0,
        text: None,
    };
    let blur = Annotation {
        points: vec![Point { x: 170.2, y: 35.8 }, Point { x: 350.3, y: 120.1 }],
        thickness: 9.0,
        ..prior_blur.clone()
    };
    for before in [
        vec![annotation.clone()],
        vec![annotation.clone(), prior_blur],
    ] {
        let (patch, x, y) = blur_patch(&base, &before, &blur).unwrap();
        assert!(x > annotation.points[0].x as u32);
        let mut all = before;
        all.push(blur.clone());
        let full = render(&base, &all).unwrap();
        assert_eq!(patch, crop(&full, x, y, patch.width, patch.height).unwrap());
        assert_ne!(patch, crop(&base, x, y, patch.width, patch.height).unwrap());
    }
    let blurred = render(&base, &[annotation.clone(), blur.clone()]).unwrap();
    let sharp = render(&base, &[blur, annotation.clone()]).unwrap();
    assert_ne!(blurred, sharp);
    assert_eq!(sharp, render(&base, &[annotation]).unwrap());
}

#[test]
fn invalid_text_size_byte_limits_and_geometry_are_rejected_even_when_invisible() {
    for content in ["", " \n\t\r", "\u{2003}"] {
        assert!(text_stamp(content, [0; 4], 24.0).is_err());
    }
    for size in [0.0, 7.9, 200.1, f32::NAN, f32::INFINITY, f32::MAX] {
        assert!(text_stamp("Olá", [0; 4], size).is_err());
    }
    for size in [8.0, 200.0] {
        assert!(text_stamp("Olá", [0; 4], size).is_ok());
    }
    assert!(
        text_stamp(&"é".repeat(8193), [0; 4], 8.0)
            .unwrap_err()
            .contains("16 KiB")
    );
    assert!(text_stamp(&"x".repeat(16384), [0; 4], 8.0).is_ok());
    assert!(
        text_stamp(&"W".repeat(16384), [0; 4], 200.0)
            .unwrap_err()
            .contains("256 MiB")
    );
    assert!(
        text_stamp(
            &format!("{}{}", "W".repeat(8000), "\n".repeat(8000)),
            [0; 4],
            200.0
        )
        .unwrap_err()
        .contains("256 MiB")
    );
    let base = solid(8, 8, [0; 4]);
    let valid = text("Olá", 1000.0, 1000.0, 24.0);
    for content in [None, Some("\n ".into()), Some("x".repeat(16385))] {
        let mut invalid = valid.clone();
        invalid.text = content;
        invalid.color = [0; 4];
        assert!(render(&base, &[invalid]).is_err());
    }
    for points in [
        vec![],
        vec![Point { x: 0.0, y: 0.0 }],
        vec![Point { x: 0.0, y: 0.0 }; 3],
        vec![
            Point {
                x: f32::NAN,
                y: 0.0
            };
            2
        ],
    ] {
        let mut invalid = valid.clone();
        invalid.points = points;
        assert!(render(&base, &[invalid]).is_err());
    }
}

#[test]
fn nonlatin_and_bidirectional_text_can_be_shaped_with_available_fonts() {
    for content in [
        "Ελληνικά Русский",
        "مرحبا بالعالم",
        "שלום world",
        "日本語 中文",
        "हिन्दी",
    ] {
        let stamp = text_stamp(content, [255; 4], 32.0).unwrap();
        assert_padding(&stamp);
    }
}
