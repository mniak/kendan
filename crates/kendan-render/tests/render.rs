use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use kendan_render::{Annotation, Image, Point, Tool, crop, render, save_png};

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

fn annotation(tool: Tool, points: &[(f32, f32)], color: [u8; 4], thickness: f32) -> Annotation {
    Annotation {
        tool,
        points: points.iter().map(|&(x, y)| Point { x, y }).collect(),
        color,
        thickness,
        text: None,
    }
}

struct TempFile(PathBuf);

impl TempFile {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self(std::env::temp_dir().join(format!(
            "kendan-render-{}-{}-{}.png",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        )))
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn translucent_stroke_composites_over_opaque_background() {
    let base = solid(32, 32, [0, 0, 255, 255]);
    let line = annotation(
        Tool::Line,
        &[(4.0, 16.0), (28.0, 16.0)],
        [255, 0, 0, 128],
        6.0,
    );
    let output = render(&base, &[line]).unwrap();
    assert_eq!(pixel(&output, 16, 16), [128, 0, 127, 255]);
    assert!(
        output
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[3] == 255)
    );
    assert_eq!(pixel(&output, 0, 0), [0, 0, 255, 255]);
    assert_eq!(pixel(&base, 16, 16), [0, 0, 255, 255]);
}

#[test]
fn output_channels_are_straight_rgba_and_base_is_premultiplied_for_compositing() {
    let base = solid(32, 32, [0, 255, 0, 128]);
    let line = annotation(
        Tool::Line,
        &[(4.0, 16.0), (28.0, 16.0)],
        [255, 0, 0, 128],
        6.0,
    );
    let output = render(&base, &[line]).unwrap();
    let actual = pixel(&output, 16, 16);
    for (actual, expected) in actual.into_iter().zip([170u8, 85, 0, 192]) {
        assert!(actual.abs_diff(expected) <= 1, "{actual} != {expected}");
    }
    let transparent = solid(32, 32, [0, 0, 0, 0]);
    let line = annotation(
        Tool::Line,
        &[(4.0, 16.0), (28.0, 16.0)],
        [255, 0, 255, 128],
        6.0,
    );
    let output = render(&transparent, &[line]).unwrap();
    assert_eq!(pixel(&output, 16, 16), [255, 0, 255, 128]);
}

#[test]
fn unchanged_pixels_preserve_low_alpha_channels_and_hidden_rgb() {
    let base = Image {
        width: 3,
        height: 1,
        rgba: vec![23, 91, 177, 1, 80, 150, 200, 0, 13, 27, 41, 128],
    };
    assert_eq!(render(&base, &[]).unwrap(), base);
    let outside = annotation(Tool::Line, &[(-20.0, -20.0), (-10.0, -10.0)], [255; 4], 2.0);
    assert_eq!(render(&base, &[outside]).unwrap(), base);
}

#[test]
fn annotation_order_controls_overlap() {
    let base = solid(32, 32, [255; 4]);
    let red = annotation(
        Tool::Line,
        &[(2.0, 16.0), (30.0, 16.0)],
        [255, 0, 0, 255],
        6.0,
    );
    let blue = annotation(
        Tool::Line,
        &[(16.0, 2.0), (16.0, 30.0)],
        [0, 0, 255, 255],
        6.0,
    );
    let forward = render(&base, &[red.clone(), blue.clone()]).unwrap();
    let reverse = render(&base, &[blue, red]).unwrap();
    assert_eq!(pixel(&forward, 16, 16), [0, 0, 255, 255]);
    assert_eq!(pixel(&reverse, 16, 16), [255, 0, 0, 255]);
    assert_eq!(pixel(&forward, 6, 16), [255, 0, 0, 255]);
}

#[test]
fn shapes_are_outlines_and_support_reversed_corners() {
    for tool in [Tool::Rectangle, Tool::Ellipse] {
        let base = solid(64, 64, [255; 4]);
        let shape = annotation(tool, &[(52.0, 52.0), (12.0, 12.0)], [0, 0, 0, 255], 4.0);
        let output = render(&base, &[shape]).unwrap();
        assert_eq!(pixel(&output, 32, 32), [255; 4]);
        assert_eq!(pixel(&output, 32, 12), [0, 0, 0, 255]);
        assert_eq!(pixel(&output, 32, 52), [0, 0, 0, 255]);
        assert_eq!(pixel(&output, 2, 2), [255; 4]);
    }
}

#[test]
fn pencil_draws_a_round_dot_and_a_connected_path() {
    let base = solid(64, 64, [0; 4]);
    let dot = annotation(Tool::Pencil, &[(12.0, 12.0)], [255, 0, 0, 255], 10.0);
    let path = annotation(
        Tool::Pencil,
        &[(24.0, 16.0), (44.0, 16.0), (44.0, 44.0)],
        [0, 255, 0, 255],
        4.0,
    );
    let output = render(&base, &[dot, path]).unwrap();
    assert_eq!(pixel(&output, 12, 12), [255, 0, 0, 255]);
    assert_eq!(pixel(&output, 7, 7), [0; 4]);
    assert_eq!(pixel(&output, 32, 16), [0, 255, 0, 255]);
    assert_eq!(pixel(&output, 44, 32), [0, 255, 0, 255]);
    assert_eq!(pixel(&output, 32, 32), [0; 4]);
    assert!(
        output
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[3] > 0 && pixel[3] < 255)
    );
}

#[test]
fn arrow_has_a_shortened_shaft_and_filled_triangle_pointing_to_end() {
    let base = solid(96, 64, [0; 4]);
    let arrow = annotation(
        Tool::Arrow,
        &[(12.0, 32.0), (80.0, 32.0)],
        [255, 0, 0, 255],
        4.0,
    );
    let output = render(&base, &[arrow]).unwrap();
    assert_eq!(pixel(&output, 24, 32), [255, 0, 0, 255]);
    assert_eq!(pixel(&output, 56, 37), [255, 0, 0, 255]);
    assert_eq!(pixel(&output, 70, 32), [255, 0, 0, 255]);
    assert_eq!(pixel(&output, 24, 37), [0; 4]);
    assert_eq!(pixel(&output, 76, 37), [0; 4]);
    assert_eq!(pixel(&output, 83, 32), [0; 4]);
    let short = annotation(Tool::Arrow, &[(30.0, 32.0), (34.0, 32.0)], [255; 4], 4.0);
    let output = render(&base, &[short]).unwrap();
    assert_eq!(pixel(&output, 30, 22), [0; 4]);
    assert!(pixel(&output, 31, 32)[3] > 0);
}

#[test]
fn crop_copies_exact_rows_and_includes_right_bottom_edge() {
    let base = Image {
        width: 3,
        height: 2,
        rgba: (0..24).collect(),
    };
    let output = crop(&base, 1, 0, 2, 2).unwrap();
    assert_eq!((output.width, output.height), (2, 2));
    assert_eq!(
        output.rgba,
        [4, 5, 6, 7, 8, 9, 10, 11, 16, 17, 18, 19, 20, 21, 22, 23]
    );
    assert_eq!(crop(&base, 0, 0, 3, 2).unwrap(), base);
    assert_eq!(crop(&base, 2, 1, 1, 1).unwrap().rgba, [20, 21, 22, 23]);
}

#[test]
fn png_roundtrip_preserves_dimensions_and_straight_rgba() {
    let base = Image {
        width: 2,
        height: 2,
        rgba: vec![255, 0, 17, 128, 9, 8, 7, 0, 1, 2, 3, 255, 111, 222, 33, 64],
    };
    let file = TempFile::new();
    save_png(&base, &file.0).unwrap();
    let decoded = image::open(&file.0).unwrap().into_rgba8();
    assert_eq!(decoded.dimensions(), (2, 2));
    assert_eq!(decoded.into_raw(), base.rgba);
}

#[test]
fn all_image_apis_reject_invalid_buffers_dimensions_and_oversized_images() {
    let file = TempFile::new();
    for image in [
        Image {
            width: 0,
            height: 1,
            rgba: vec![],
        },
        Image {
            width: 1,
            height: 0,
            rgba: vec![],
        },
        Image {
            width: 1,
            height: 1,
            rgba: vec![0; 3],
        },
        Image {
            width: 1,
            height: 1,
            rgba: vec![0; 5],
        },
        Image {
            width: u32::MAX,
            height: u32::MAX,
            rgba: vec![],
        },
        Image {
            width: 8192,
            height: 8193,
            rgba: vec![],
        },
    ] {
        assert!(render(&image, &[]).is_err());
        assert!(crop(&image, 0, 0, 1, 1).is_err());
        assert!(save_png(&image, &file.0).is_err());
        assert!(!file.0.exists());
    }
}

#[test]
fn crop_rejects_empty_out_of_bounds_and_overflowing_regions() {
    let base = solid(4, 4, [255; 4]);
    for (x, y, width, height) in [
        (0, 0, 0, 1),
        (0, 0, 1, 0),
        (3, 0, 2, 1),
        (0, 3, 1, 2),
        (u32::MAX, 0, 2, 1),
        (0, u32::MAX, 1, 2),
        (0, 0, u32::MAX, u32::MAX),
    ] {
        assert!(crop(&base, x, y, width, height).is_err());
    }
}

#[test]
fn invalid_annotations_return_errors_even_if_transparent_or_outside_image() {
    let base = solid(16, 16, [255; 4]);
    for thickness in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::MAX] {
        let line = annotation(Tool::Line, &[(1.0, 1.0), (12.0, 12.0)], [0; 4], thickness);
        assert!(render(&base, &[line]).is_err());
    }
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX] {
        for points in [[(bad, 0.0), (1.0, 1.0)], [(0.0, 0.0), (1.0, bad)]] {
            let line = annotation(Tool::Line, &points, [0; 4], 2.0);
            assert!(render(&base, &[line]).is_err());
        }
    }
    for tool in [
        Tool::Pencil,
        Tool::Line,
        Tool::Arrow,
        Tool::Rectangle,
        Tool::Ellipse,
    ] {
        let empty = annotation(tool, &[], [255; 4], 2.0);
        assert!(render(&base, &[empty]).is_err());
        if tool != Tool::Pencil {
            let missing = annotation(tool, &[(1.0, 1.0)], [255; 4], 2.0);
            assert!(render(&base, &[missing]).is_err());
        }
    }
}

#[test]
fn png_write_errors_are_reported() {
    let directory = std::env::temp_dir();
    assert!(save_png(&solid(1, 1, [255; 4]), &directory).is_err());
}
