use crate::document::{Annotation, Tool};
use eframe::egui::{self, Pos2, Rect, TextureHandle, Vec2, vec2};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RenderRevision {
    pub history: u64,
    pub gesture: u64,
    pub update: Option<u64>,
}

pub(crate) struct ImageEditor {
    base: kendan_render::Image,
    rendered: Option<kendan_render::Image>,
    tiles: Vec<ImageTile>,
    max_texture_side: Option<usize>,
    revision: Option<RenderRevision>,
    annotations: Vec<Annotation>,
    error: Option<String>,
}

pub(crate) struct ImageTile {
    pub texture: TextureHandle,
    pub rect: Rect,
    pub uv: Rect,
}

impl ImageEditor {
    pub fn new(base: kendan_render::Image) -> Self {
        Self {
            base,
            rendered: None,
            tiles: Vec::new(),
            max_texture_side: None,
            revision: None,
            annotations: Vec::new(),
            error: None,
        }
    }

    pub fn size(&self) -> Vec2 {
        vec2(
            self.base.width.max(1) as f32,
            self.base.height.max(1) as f32,
        )
    }

    pub fn base(&self) -> &kendan_render::Image {
        &self.base
    }

    pub fn prepare(&mut self) -> Result<(), String> {
        if self.rendered.is_some() {
            return Ok(());
        }
        match kendan_render::render(&self.base, &[]) {
            Ok(image) => {
                self.rendered = Some(image);
                self.error = None;
                Ok(())
            }
            Err(error) => {
                self.error = Some(error.clone());
                Err(error)
            }
        }
    }

    pub fn refresh(
        &mut self,
        ctx: &egui::Context,
        revision: RenderRevision,
        annotations: &[Annotation],
    ) {
        let max_texture_side = ctx.input(|input| input.max_texture_side);
        let limit_changed = self.max_texture_side != Some(max_texture_side);
        if self.revision == Some(revision) && !limit_changed && !self.tiles.is_empty() {
            return;
        }
        if self.revision != Some(revision) {
            if self.annotations != annotations {
                self.annotations = annotations.to_vec();
            }
            self.revision = Some(revision);
        }
        self.max_texture_side = Some(max_texture_side);
        if self.prepare().is_err() {
            self.tiles.clear();
            return;
        }
        if max_texture_side == 0 {
            self.tiles.clear();
            self.error = Some("The renderer reported a zero maximum texture size".into());
            return;
        }
        if !limit_changed && !self.tiles.is_empty() {
            return;
        }
        if limit_changed {
            self.tiles.clear();
        }
        let image = self.rendered.as_ref().unwrap();
        self.tiles = image_tiles(ctx, image, max_texture_side, "editor-image");
        self.error = None;
    }

    pub fn tiles(&self) -> &[ImageTile] {
        &self.tiles
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn export(&self, selection: Rect) -> Result<kendan_render::Image, String> {
        let image = self.rendered.as_ref().ok_or_else(|| {
            self.error
                .clone()
                .unwrap_or_else(|| "Image is not ready".into())
        })?;
        let [x, y, width, height] = pixel_crop(selection, image.width, image.height)?;
        let annotations: Vec<_> = self
            .annotations
            .iter()
            .filter_map(render_annotation)
            .collect();
        if annotations.is_empty() {
            kendan_render::crop(image, x, y, width, height)
        } else {
            let composite = kendan_render::render(image, &annotations)?;
            kendan_render::crop(&composite, x, y, width, height)
        }
    }
}

pub(crate) fn image_tiles(
    ctx: &egui::Context,
    image: &kendan_render::Image,
    max_texture_side: usize,
    name: &str,
) -> Vec<ImageTile> {
    let mut tiles = Vec::new();
    if max_texture_side == 0 {
        return tiles;
    }
    let width = image.width as usize;
    let height = image.height as usize;
    let gutter = usize::from(max_texture_side > 2);
    let tile_side = max_texture_side - 2 * gutter;
    let mut index = 0;
    for y in (0..height).step_by(tile_side) {
        for x in (0..width).step_by(tile_side) {
            let right = x.saturating_add(tile_side).min(width);
            let bottom = y.saturating_add(tile_side).min(height);
            let left_sample = x.saturating_sub(gutter);
            let top_sample = y.saturating_sub(gutter);
            let right_sample = right.saturating_add(gutter).min(width);
            let bottom_sample = bottom.saturating_add(gutter).min(height);
            let texture_width = right_sample - left_sample;
            let texture_height = bottom_sample - top_sample;
            let mut rgba = Vec::with_capacity(texture_width * texture_height * 4);
            for row in top_sample..bottom_sample {
                rgba.extend_from_slice(
                    &image.rgba[(row * width + left_sample) * 4..(row * width + right_sample) * 4],
                );
            }
            let pixels =
                egui::ColorImage::from_rgba_unmultiplied([texture_width, texture_height], &rgba);
            let rect = Rect::from_min_max(
                egui::pos2(x as f32, y as f32),
                egui::pos2(right as f32, bottom as f32),
            );
            let uv = Rect::from_min_max(
                egui::pos2(
                    (x - left_sample) as f32 / texture_width as f32,
                    (y - top_sample) as f32 / texture_height as f32,
                ),
                egui::pos2(
                    (right - left_sample) as f32 / texture_width as f32,
                    (bottom - top_sample) as f32 / texture_height as f32,
                ),
            );
            tiles.push(ImageTile {
                texture: ctx.load_texture(
                    format!("{name}-{index}"),
                    pixels,
                    egui::TextureOptions::LINEAR,
                ),
                rect,
                uv,
            });
            index += 1;
        }
    }
    tiles
}

pub(crate) fn render_annotation(annotation: &Annotation) -> Option<kendan_render::Annotation> {
    let tool = match annotation.tool {
        Tool::Select => return None,
        Tool::Pencil => kendan_render::Tool::Pencil,
        Tool::Line => kendan_render::Tool::Line,
        Tool::Arrow => kendan_render::Tool::ArrowStyled {
            curved: annotation.style.curved,
            reverse: annotation.style.reverse,
        },
        Tool::Rectangle => kendan_render::Tool::Rectangle,
        Tool::FilledRectangle => kendan_render::Tool::FilledRectangle,
        Tool::Marker => kendan_render::Tool::Marker,
        Tool::Invert => kendan_render::Tool::Invert,
        Tool::Ellipse => kendan_render::Tool::Ellipse,
        Tool::Blur => kendan_render::Tool::Blur,
        Tool::Pixelate => kendan_render::Tool::Pixelate,
        Tool::Number => kendan_render::Tool::NumberStyled {
            number: annotation.number.unwrap_or(0),
            outline: annotation.style.counter_outline,
        },
        Tool::Text => kendan_render::Tool::Text,
    };
    Some(kendan_render::Annotation {
        tool,
        points: annotation
            .points
            .iter()
            .map(|point| kendan_render::Point {
                x: point.x,
                y: point.y,
            })
            .collect(),
        color: annotation.color.to_srgba_unmultiplied(),
        thickness: annotation.thickness,
        text: annotation.text.clone(),
    })
}

pub(crate) fn pixel_crop(selection: Rect, width: u32, height: u32) -> Result<[u32; 4], String> {
    if !selection.is_finite() || !selection.is_positive() {
        return Err("Select a non-empty image region before saving".into());
    }
    let selection = selection.intersect(Rect::from_min_size(
        Pos2::ZERO,
        vec2(width as f32, height as f32),
    ));
    if !selection.is_positive() {
        return Err("Selection is outside the image".into());
    }
    let snap = |coordinate: f32| {
        let rounded = coordinate.round();
        if (coordinate - rounded).abs() < 0.001 {
            rounded
        } else {
            coordinate
        }
    };
    let x = (snap(selection.left()).floor() as u32).min(width);
    let y = (snap(selection.top()).floor() as u32).min(height);
    let right = (snap(selection.right()).ceil() as u32).min(width);
    let bottom = (snap(selection.bottom()).ceil() as u32).min(height);
    if right <= x || bottom <= y {
        return Err("Select a non-empty image region before saving".into());
    }
    Ok([x, y, right - x, bottom - y])
}

#[derive(Default, Debug, PartialEq, Eq)]
pub(crate) enum SaveState {
    #[default]
    Idle,
    Requested,
}

impl SaveState {
    pub fn request(&mut self, image_backed: bool, selection: Option<Rect>, drawing: bool) -> bool {
        if *self != Self::Idle
            || !image_backed
            || drawing
            || !selection.is_some_and(|r| r.is_positive())
        {
            return false;
        }
        *self = Self::Requested;
        true
    }

    pub fn finish(&mut self, result: Option<Result<PathBuf, String>>) -> String {
        *self = Self::Idle;
        match result {
            None => "Save cancelled".into(),
            Some(Ok(path)) => format!("Saved PNG: {}", path.display()),
            Some(Err(error)) => format!("Could not save PNG: {error}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Color32, pos2};

    fn assert_tile_uploads(editor: &ImageEditor, ctx: &egui::Context, limit: usize) {
        let mut delta = ctx.tex_manager().write().take_delta();
        let image = editor.rendered.as_ref().unwrap();
        let mut coverage = vec![0_u8; image.width as usize * image.height as usize];
        for tile in editor.tiles() {
            let updates = delta.set.get(&tile.texture.id()).unwrap();
            assert_eq!(updates.len(), 1);
            let egui::ImageData::Color(pixels) = &updates[0].image;
            let [width, height] = pixels.resolution();
            assert!(width > 0 && width <= limit);
            assert!(height > 0 && height <= limit);
            let offset_x = (tile.uv.left() * width as f32).round() as usize;
            let offset_y = (tile.uv.top() * height as f32).round() as usize;
            assert!((tile.uv.width() * width as f32 - tile.rect.width()).abs() < 0.001);
            assert!((tile.uv.height() * height as f32 - tile.rect.height()).abs() < 0.001);
            let source_x = tile.rect.left() as usize - offset_x;
            let source_y = tile.rect.top() as usize - offset_y;
            for y in 0..height {
                for x in 0..width {
                    let source = ((source_y + y) * image.width as usize + source_x + x) * 4;
                    let rgba = &image.rgba[source..source + 4];
                    assert_eq!(
                        pixels[(x, y)],
                        Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3])
                    );
                }
            }
            for y in tile.rect.top() as usize..tile.rect.bottom() as usize {
                for x in tile.rect.left() as usize..tile.rect.right() as usize {
                    coverage[y * image.width as usize + x] += 1;
                }
            }
        }
        assert!(coverage.iter().all(|&count| count == 1));
        delta.clear();
    }

    #[test]
    fn effect_mapping_and_export_preserve_number_and_order() {
        let ctx = egui::Context::default();
        let base = kendan_render::Image {
            width: 96,
            height: 64,
            rgba: [30, 60, 90, 255].repeat(96 * 64),
        };
        let number = Annotation {
            tool: Tool::Number,
            points: vec![pos2(48.0, 32.0), pos2(48.0, 32.0)],
            color: Color32::RED,
            thickness: 3.0,
            number: Some(42),
            text: None,
            style: Default::default(),
        };
        let mapped = render_annotation(&number).unwrap();
        assert_eq!(
            mapped.tool,
            kendan_render::Tool::NumberStyled {
                number: 42,
                outline: false
            }
        );
        assert_eq!(mapped.color, [255, 0, 0, 255]);
        assert_eq!(mapped.thickness, 3.0);
        let blur = Annotation {
            tool: Tool::Blur,
            points: vec![pos2(40.0, 20.0), pos2(64.0, 44.0)],
            number: None,
            text: None,
            ..number.clone()
        };
        assert_eq!(
            render_annotation(&blur).unwrap().tool,
            kendan_render::Tool::Blur
        );
        let pixelated = Annotation {
            tool: Tool::Pixelate,
            ..blur.clone()
        };
        assert_eq!(
            render_annotation(&pixelated).unwrap().tool,
            kendan_render::Tool::Pixelate
        );
        let annotations = vec![number, blur];
        let expected = kendan_render::render(
            &base,
            &annotations
                .iter()
                .filter_map(render_annotation)
                .collect::<Vec<_>>(),
        )
        .unwrap();
        assert_ne!(expected, base);
        let mut editor = ImageEditor::new(base.clone());
        assert_eq!(editor.base(), &base);
        editor.refresh(
            &ctx,
            RenderRevision {
                history: 1,
                gesture: 0,
                update: None,
            },
            &annotations,
        );
        let full = Rect::from_min_size(Pos2::ZERO, editor.size());
        assert_eq!(editor.export(full).unwrap(), expected);
    }

    #[test]
    fn large_image_tiles_preserve_export_and_retile_without_rendering() {
        let ctx = egui::Context::default();
        ctx.input_mut(|input| input.max_texture_side = 2048);
        let mut rgba = Vec::with_capacity(3600 * 2338 * 4);
        for y in 0..2338 {
            for x in 0..3600 {
                rgba.extend_from_slice(&[(x % 256) as u8, (y % 256) as u8, 90, 255]);
            }
        }
        let base = kendan_render::Image {
            width: 3600,
            height: 2338,
            rgba,
        };
        let mut editor = ImageEditor::new(base.clone());
        editor.prepare().unwrap();
        assert!(editor.tiles().is_empty());
        let cpu_pixels = editor.rendered.as_ref().unwrap().rgba.as_ptr();
        let revision = RenderRevision {
            history: 0,
            gesture: 0,
            update: None,
        };
        editor.refresh(&ctx, revision, &[]);
        assert_eq!(editor.rendered.as_ref().unwrap().rgba.as_ptr(), cpu_pixels);
        assert_eq!(editor.tiles().len(), 4);
        assert_tile_uploads(&editor, &ctx, 2048);
        let full = Rect::from_min_size(Pos2::ZERO, editor.size());
        assert_eq!(editor.export(full).unwrap(), base);

        ctx.input_mut(|input| input.max_texture_side = 1024);
        editor.refresh(&ctx, revision, &[]);
        assert_eq!(editor.rendered.as_ref().unwrap().rgba.as_ptr(), cpu_pixels);
        assert_eq!(editor.tiles().len(), 12);
        assert_tile_uploads(&editor, &ctx, 1024);
        assert_eq!(editor.export(full).unwrap(), base);

        let ids: Vec<_> = editor
            .tiles()
            .iter()
            .map(|tile| tile.texture.id())
            .collect();
        let annotation = Annotation {
            tool: Tool::Line,
            points: vec![pos2(1000.0, 100.0), pos2(1100.0, 100.0)],
            color: Color32::RED,
            thickness: 4.0,
            number: None,
            text: None,
            style: Default::default(),
        };
        editor.refresh(
            &ctx,
            RenderRevision {
                history: 1,
                ..revision
            },
            std::slice::from_ref(&annotation),
        );
        assert_eq!(
            editor
                .tiles()
                .iter()
                .map(|tile| tile.texture.id())
                .collect::<Vec<_>>(),
            ids
        );
        assert!(ctx.tex_manager().write().take_delta().is_empty());
        assert_eq!(editor.rendered.as_ref().unwrap().rgba.as_ptr(), cpu_pixels);
        assert_eq!(editor.rendered.as_ref().unwrap(), &base);
        let expected =
            kendan_render::render(&base, &[render_annotation(&annotation).unwrap()]).unwrap();
        assert_ne!(expected, base);
        assert_eq!(editor.export(full).unwrap(), expected);
        editor.prepare().unwrap();
        assert_eq!(editor.export(full).unwrap(), expected);
    }

    #[test]
    fn warm_edits_undo_redo_clear_and_selection_keep_base_textures() {
        let ctx = egui::Context::default();
        ctx.input_mut(|input| input.max_texture_side = 16);
        let base = kendan_render::Image {
            width: 32,
            height: 24,
            rgba: [30, 60, 90, 255].repeat(32 * 24),
        };
        let mut editor = ImageEditor::new(base.clone());
        let mut revision = RenderRevision {
            history: 0,
            gesture: 0,
            update: None,
        };
        editor.refresh(&ctx, revision, &[]);
        assert_tile_uploads(&editor, &ctx, 16);
        let cpu_pixels = editor.rendered.as_ref().unwrap().rgba.as_ptr();
        let ids: Vec<_> = editor
            .tiles()
            .iter()
            .map(|tile| tile.texture.id())
            .collect();
        let full = Rect::from_min_size(Pos2::ZERO, editor.size());
        let first = Annotation {
            tool: Tool::Line,
            points: vec![pos2(4.0, 10.0), pos2(28.0, 10.0)],
            color: Color32::RED,
            thickness: 4.0,
            number: None,
            text: None,
            style: Default::default(),
        };
        let mut second = first.clone();
        second.points = vec![pos2(4.0, 18.0), pos2(28.0, 18.0)];
        second.color = Color32::GREEN;
        let states = [
            vec![first.clone()],
            vec![first.clone(), second.clone()],
            vec![first.clone()],
            vec![first.clone(), second],
            vec![],
        ];
        let mut previous = base.clone();
        for annotations in states {
            revision.history += 1;
            editor.refresh(&ctx, revision, &annotations);
            let expected = kendan_render::render(
                &base,
                &annotations
                    .iter()
                    .filter_map(render_annotation)
                    .collect::<Vec<_>>(),
            )
            .unwrap();
            assert_ne!(expected, previous);
            assert_eq!(editor.export(full).unwrap(), expected);
            previous = expected;
            assert_eq!(editor.rendered.as_ref().unwrap().rgba.as_ptr(), cpu_pixels);
            assert_eq!(editor.rendered.as_ref().unwrap(), &base);
            assert_eq!(
                editor
                    .tiles()
                    .iter()
                    .map(|tile| tile.texture.id())
                    .collect::<Vec<_>>(),
                ids
            );
            assert!(ctx.tex_manager().write().take_delta().is_empty());
        }
        revision.gesture += 1;
        revision.update = Some(1);
        editor.refresh(&ctx, revision, std::slice::from_ref(&first));
        let snapshot = editor.annotations.as_ptr();
        let points = editor.annotations[0].points.as_ptr();
        for update in 2..5 {
            revision.update = Some(update);
            editor.refresh(&ctx, revision, std::slice::from_ref(&first));
            assert_eq!(editor.annotations.as_ptr(), snapshot);
            assert_eq!(editor.annotations[0].points.as_ptr(), points);
            assert_eq!(editor.rendered.as_ref().unwrap().rgba.as_ptr(), cpu_pixels);
            assert!(ctx.tex_manager().write().take_delta().is_empty());
        }
        revision.update = None;
        revision.gesture += 1;
        editor.refresh(&ctx, revision, &[]);
        assert_eq!(editor.export(full).unwrap(), base);
        assert!(ctx.tex_manager().write().take_delta().is_empty());
    }

    #[test]
    fn raster_validation_is_deferred_to_export_and_recovers_after_clear() {
        let ctx = egui::Context::default();
        let base = kendan_render::Image {
            width: 8,
            height: 8,
            rgba: [30, 60, 90, 255].repeat(64),
        };
        let mut editor = ImageEditor::new(base.clone());
        let revision = RenderRevision {
            history: 0,
            gesture: 0,
            update: Some(1),
        };
        let annotation = Annotation {
            tool: Tool::Line,
            points: vec![pos2(1.0, 1.0)],
            color: Color32::RED,
            thickness: 2.0,
            number: None,
            text: None,
            style: Default::default(),
        };
        editor.refresh(&ctx, revision, &[annotation]);
        assert!(editor.error().is_none());
        assert_tile_uploads(&editor, &ctx, ctx.input(|input| input.max_texture_side));
        let full = Rect::from_min_size(Pos2::ZERO, editor.size());
        assert!(editor.export(full).is_err());
        editor.refresh(
            &ctx,
            RenderRevision {
                history: 1,
                ..revision
            },
            &[],
        );
        assert_eq!(editor.export(full).unwrap(), base);
        assert!(ctx.tex_manager().write().take_delta().is_empty());
    }

    #[test]
    fn zero_limit_keeps_cpu_image_and_recovers_with_tiny_tiles() {
        let ctx = egui::Context::default();
        let base = kendan_render::Image {
            width: 5,
            height: 4,
            rgba: [30, 60, 90, 255].repeat(20),
        };
        let mut editor = ImageEditor::new(base.clone());
        let revision = RenderRevision {
            history: 0,
            gesture: 0,
            update: None,
        };
        ctx.input_mut(|input| input.max_texture_side = 0);
        editor.refresh(&ctx, revision, &[]);
        assert!(editor.error().unwrap().contains("zero"));
        assert!(editor.tiles().is_empty());
        let cpu_pixels = editor.rendered.as_ref().unwrap().rgba.as_ptr();
        let full = Rect::from_min_size(Pos2::ZERO, editor.size());
        assert_eq!(editor.export(full).unwrap(), base);
        for limit in [1, 2, 3, 8] {
            ctx.input_mut(|input| input.max_texture_side = limit);
            editor.refresh(&ctx, revision, &[]);
            assert!(editor.error().is_none());
            assert_eq!(editor.rendered.as_ref().unwrap().rgba.as_ptr(), cpu_pixels);
            assert_tile_uploads(&editor, &ctx, limit);
        }
    }

    #[test]
    fn prepare_rejects_invalid_images_without_textures() {
        for base in [
            kendan_render::Image {
                width: 0,
                height: 1,
                rgba: Vec::new(),
            },
            kendan_render::Image {
                width: 2,
                height: 2,
                rgba: vec![0; 4],
            },
        ] {
            let mut editor = ImageEditor::new(base);
            let error = editor.prepare().unwrap_err();
            assert_eq!(editor.error(), Some(error.as_str()));
            assert!(editor.rendered.is_none());
            assert!(editor.tiles().is_empty());
        }
    }

    #[test]
    fn crop_rounds_outward_and_clamps_to_image_pixels() {
        assert_eq!(
            pixel_crop(Rect::from_min_max(pos2(1.2, 2.8), pos2(30.1, 40.2)), 24, 32),
            Ok([1, 2, 23, 30])
        );
        assert_eq!(
            pixel_crop(Rect::from_min_max(pos2(-4.0, -8.0), pos2(2.0, 3.0)), 24, 32),
            Ok([0, 0, 2, 3])
        );
        assert!(pixel_crop(Rect::NOTHING, 24, 32).is_err());
        assert!(
            pixel_crop(
                Rect::from_min_size(pos2(40.0, 40.0), Vec2::splat(4.0)),
                24,
                32
            )
            .is_err()
        );
    }

    #[test]
    fn save_requests_require_real_image_and_selection_and_allow_retry() {
        let mut state = SaveState::default();
        let selection = Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(10.0)));
        assert!(!state.request(false, selection, false));
        assert!(!state.request(true, None, false));
        assert!(!state.request(true, selection, true));
        assert!(state.request(true, selection, false));
        assert!(!state.request(true, selection, false));
        assert_eq!(state.finish(None), "Save cancelled");
        assert!(state.request(true, selection, false));
        assert!(
            state
                .finish(Some(Err("disk full".into())))
                .contains("disk full")
        );
        assert!(state.request(true, selection, false));
        assert!(
            state
                .finish(Some(Ok(PathBuf::from("shot.png"))))
                .contains("shot.png")
        );
        assert_eq!(state, SaveState::Idle);
    }

    #[test]
    fn export_crops_shared_raster_after_annotations_and_idle_reuses_texture() {
        let ctx = egui::Context::default();
        let mut editor = ImageEditor::new(kendan_render::Image {
            width: 32,
            height: 24,
            rgba: [30, 60, 90, 255].repeat(32 * 24),
        });
        let annotation = Annotation {
            tool: Tool::Line,
            points: vec![pos2(4.0, 10.0), pos2(28.0, 10.0)],
            color: Color32::RED,
            thickness: 4.0,
            number: None,
            text: None,
            style: Default::default(),
        };
        let revision = RenderRevision {
            history: 1,
            gesture: 0,
            update: None,
        };
        editor.refresh(&ctx, revision, std::slice::from_ref(&annotation));
        let pixels = editor.rendered.as_ref().unwrap().rgba.as_ptr();
        let texture = editor.tiles()[0].texture.id();
        editor.refresh(&ctx, revision, std::slice::from_ref(&annotation));
        assert_eq!(editor.rendered.as_ref().unwrap().rgba.as_ptr(), pixels);
        assert_eq!(editor.tiles()[0].texture.id(), texture);
        let cropped = editor
            .export(Rect::from_min_max(pos2(8.0, 8.0), pos2(24.0, 16.0)))
            .unwrap();
        assert_eq!((cropped.width, cropped.height), (16, 8));
        assert_eq!(
            &cropped.rgba[(2 * 16 + 4) * 4..(2 * 16 + 5) * 4],
            &[255, 0, 0, 255]
        );
        let rendered =
            kendan_render::render(&editor.base, &[render_annotation(&annotation).unwrap()])
                .unwrap();
        for row in 0..8 {
            assert_eq!(
                &cropped.rgba[row * 16 * 4..(row + 1) * 16 * 4],
                &rendered.rgba[((row + 8) * 32 + 8) * 4..((row + 8) * 32 + 24) * 4]
            );
        }
    }
}
