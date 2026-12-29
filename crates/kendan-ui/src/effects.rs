use crate::document::{Annotation, Tool};
use crate::image_editor::{ImageTile, image_tiles, render_annotation};
use eframe::egui::{self, Color32, Pos2, Rect, Vec2, vec2};

#[derive(Default)]
pub(crate) struct EffectCache {
    annotations: Vec<Annotation>,
    entries: Vec<Option<Result<Patch, String>>>,
    base: Option<(usize, usize, u32, u32)>,
    max_texture_side: Option<usize>,
    error: Option<String>,
    source: Option<(Vec<Annotation>, kendan_render::Image)>,
}

struct Patch {
    image: kendan_render::Image,
    offset: Vec2,
    tiles: Vec<ImageTile>,
}

impl EffectCache {
    pub fn refresh(
        &mut self,
        ctx: &egui::Context,
        base: Option<&kendan_render::Image>,
        annotations: &[Annotation],
    ) {
        let base_key = base.map(|image| {
            (
                image.rgba.as_ptr() as usize,
                image.rgba.len(),
                image.width,
                image.height,
            )
        });
        let max_texture_side = ctx.input(|input| input.max_texture_side);
        let limit_changed = self.max_texture_side != Some(max_texture_side);
        if self.base == base_key && self.annotations == annotations && !limit_changed {
            return;
        }
        let prefix = if self.base == base_key {
            self.annotations
                .iter()
                .zip(annotations)
                .take_while(|(a, b)| a == b)
                .count()
        } else {
            self.source = None;
            0
        };
        self.entries.truncate(prefix);
        self.annotations.truncate(prefix);
        self.annotations.extend_from_slice(&annotations[prefix..]);
        self.base = base_key;
        self.max_texture_side = Some(max_texture_side);
        if limit_changed {
            for (index, entry) in self.entries.iter_mut().enumerate() {
                if let Some(Ok(patch)) = entry {
                    patch.tiles = image_tiles(
                        ctx,
                        &patch.image,
                        max_texture_side,
                        &format!("effect-{index}"),
                    );
                }
            }
        }
        for (index, annotation) in annotations.iter().enumerate().skip(prefix) {
            if !annotation.is_valid() {
                self.entries.push(None);
                continue;
            }
            let image = match annotation.tool {
                Tool::Blur
                | Tool::Pixelate
                | Tool::Marker
                | Tool::Invert
                | Tool::Arrow
                | Tool::FilledRectangle
                    if base.is_some()
                        || !matches!(annotation.tool, Tool::Arrow | Tool::FilledRectangle) =>
                {
                    Some((|| {
                        let base = base.ok_or("Effect requires a captured image")?;
                        let before: Vec<_> = annotations[..index]
                            .iter()
                            .filter_map(render_annotation)
                            .collect();
                        let blur =
                            render_annotation(annotation).ok_or("Cannot map blur annotation")?;
                        let (image, x, y) =
                            if matches!(annotation.tool, Tool::Blur | Tool::Pixelate) {
                                kendan_render::effect_patch(base, &before, &blur)?
                            } else {
                                if self
                                    .source
                                    .as_ref()
                                    .is_none_or(|(previous, _)| previous != &annotations[..index])
                                {
                                    self.source = Some((
                                        annotations[..index].to_vec(),
                                        kendan_render::render(base, &before)?,
                                    ));
                                }
                                let source = &self.source.as_ref().unwrap().1;
                                let padding = 24.0 + annotation.thickness * 5.0;
                                let bounds =
                                    Rect::from_two_pos(annotation.points[0], annotation.points[1])
                                        .expand(padding);
                                let [x, y, width, height] = crate::image_editor::pixel_crop(
                                    bounds,
                                    source.width,
                                    source.height,
                                )?;
                                let cropped = kendan_render::crop(source, x, y, width, height)?;
                                let mut local = blur;
                                for point in &mut local.points {
                                    point.x -= x as f32;
                                    point.y -= y as f32;
                                }
                                let (image, dx, dy) =
                                    kendan_render::effect_patch(&cropped, &[], &local)?;
                                (image, x + dx, y + dy)
                            };
                        Ok((image, vec2(x as f32, y as f32)))
                    })())
                }
                Tool::Number => Some((|| {
                    let annotation = render_annotation(annotation).ok_or("Cannot map counter")?;
                    let (image, x, y) = kendan_render::number_patch(&annotation)?;
                    Ok((image, vec2(x as f32, y as f32)))
                })()),
                Tool::Text => Some((|| {
                    let position = annotation
                        .points
                        .first()
                        .filter(|point| point.is_finite())
                        .ok_or("Text requires a finite position")?;
                    let text = annotation
                        .text
                        .as_deref()
                        .ok_or("Text content is missing")?;
                    let image = kendan_render::text_stamp(
                        text,
                        annotation.color.to_srgba_unmultiplied(),
                        annotation.thickness,
                    )?;
                    Ok((image, vec2(position.x.round(), position.y.round())))
                })()),
                _ => None,
            };
            self.entries.push(image.map(|result: Result<_, String>| {
                result.map(|(image, offset)| {
                    let tiles =
                        image_tiles(ctx, &image, max_texture_side, &format!("effect-{index}"));
                    Patch {
                        image,
                        offset,
                        tiles,
                    }
                })
            }));
        }
        self.error = if max_texture_side == 0 {
            Some("The renderer reported a zero maximum texture size".into())
        } else {
            self.entries.iter().find_map(|entry| match entry {
                Some(Err(error)) => Some(error.clone()),
                _ => None,
            })
        };
    }

    pub fn paint(&self, painter: &egui::Painter, index: usize, origin: Pos2, ratio: Vec2) -> bool {
        let Some(Some(entry)) = self.entries.get(index) else {
            return false;
        };
        if let Ok(patch) = entry {
            for tile in &patch.tiles {
                let transform = |point: Pos2| {
                    let point = point.to_vec2() + patch.offset;
                    origin + vec2(point.x * ratio.x, point.y * ratio.y)
                };
                painter.image(
                    tile.texture.id(),
                    Rect::from_min_max(transform(tile.rect.min), transform(tile.rect.max)),
                    tile.uv,
                    Color32::WHITE,
                );
            }
        }
        true
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Document, History};
    use eframe::egui::pos2;

    fn annotation(tool: Tool) -> Annotation {
        Annotation {
            tool,
            points: vec![pos2(4.0, 4.0), pos2(28.0, 28.0)],
            color: Color32::RED,
            thickness: 3.0,
            number: (tool == Tool::Number).then_some(12),
            text: None,
            style: Default::default(),
        }
    }

    fn base() -> kendan_render::Image {
        kendan_render::Image {
            width: 32,
            height: 32,
            rgba: [40, 80, 120, 255].repeat(32 * 32),
        }
    }

    fn patch(cache: &EffectCache, index: usize) -> &Patch {
        cache.entries[index].as_ref().unwrap().as_ref().unwrap()
    }

    #[test]
    fn committed_text_uses_export_raster_and_reuses_cached_texture() {
        let ctx = egui::Context::default();
        let text = Annotation {
            tool: Tool::Text,
            points: vec![pos2(12.0, 8.0); 2],
            color: Color32::RED,
            thickness: 20.0,
            number: None,
            text: Some("Olá\nRust".into()),
            style: Default::default(),
        };
        let mut cache = EffectCache::default();
        cache.refresh(&ctx, None, std::slice::from_ref(&text));
        assert!(cache.error().is_none());
        let expected = kendan_render::text_stamp("Olá\nRust", [255, 0, 0, 255], 20.0).unwrap();
        assert_eq!(patch(&cache, 0).image, expected);
        assert_eq!(patch(&cache, 0).offset, vec2(12.0, 8.0));
        let id = patch(&cache, 0).tiles[0].texture.id();
        ctx.tex_manager().write().take_delta().clear();
        cache.refresh(&ctx, None, std::slice::from_ref(&text));
        assert_eq!(patch(&cache, 0).tiles[0].texture.id(), id);
        assert!(ctx.tex_manager().write().take_delta().is_empty());
    }

    #[test]
    fn selection_and_idle_reuse_effects_and_append_preserves_prefix() {
        let ctx = egui::Context::default();
        let base = base();
        let mut history = History::default();
        history.commit(Document {
            annotations: vec![annotation(Tool::Blur)],
            ..Default::default()
        });
        let mut cache = EffectCache::default();
        cache.refresh(&ctx, Some(&base), &history.document.annotations);
        let pixels = patch(&cache, 0).image.rgba.as_ptr();
        let texture = patch(&cache, 0).tiles[0].texture.id();
        ctx.tex_manager().write().take_delta().clear();
        for x in 0..4 {
            let mut selected = history.document.clone();
            selected.selection = Some(Rect::from_min_size(pos2(x as f32, 0.0), Vec2::splat(10.0)));
            history.commit(selected);
            cache.refresh(&ctx, Some(&base), &history.document.annotations);
            assert_eq!(patch(&cache, 0).image.rgba.as_ptr(), pixels);
            assert_eq!(patch(&cache, 0).tiles[0].texture.id(), texture);
            assert!(ctx.tex_manager().write().take_delta().is_empty());
        }
        history.document.annotations.push(annotation(Tool::Number));
        cache.refresh(&ctx, Some(&base), &history.document.annotations);
        assert_eq!(patch(&cache, 0).image.rgba.as_ptr(), pixels);
        assert_eq!(patch(&cache, 0).tiles[0].texture.id(), texture);
        assert!(cache.error().is_none());
    }

    #[test]
    fn blur_patch_matches_ordered_export_and_constant_pixels() {
        let ctx = egui::Context::default();
        let base = base();
        let mut cache = EffectCache::default();
        let mut annotations = vec![annotation(Tool::Blur)];
        cache.refresh(&ctx, Some(&base), &annotations);
        assert!(
            patch(&cache, 0)
                .image
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| *pixel == [40, 80, 120, 255])
        );
        annotations.insert(0, annotation(Tool::Line));
        annotations.push(Annotation {
            points: vec![pos2(12.0, 12.0), pos2(31.0, 31.0)],
            ..annotation(Tool::Blur)
        });
        cache.refresh(&ctx, Some(&base), &annotations);
        let rendered = kendan_render::render(
            &base,
            &annotations
                .iter()
                .filter_map(render_annotation)
                .collect::<Vec<_>>(),
        )
        .unwrap();
        let patch = patch(&cache, 2);
        let expected = kendan_render::crop(
            &rendered,
            patch.offset.x as u32,
            patch.offset.y as u32,
            patch.image.width,
            patch.image.height,
        )
        .unwrap();
        assert_eq!(patch.image, expected);
        assert!(
            patch
                .image
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| *pixel != [40, 80, 120, 255])
        );
    }

    #[test]
    fn preview_numbers_use_renderer_pixels_and_tiled_gutters() {
        let ctx = egui::Context::default();
        ctx.input_mut(|input| input.max_texture_side = 8);
        let number = annotation(Tool::Number);
        let mut cache = EffectCache::default();
        cache.refresh(&ctx, None, std::slice::from_ref(&number));
        assert!(cache.error().is_none());
        let stamp = patch(&cache, 0);
        assert_eq!(
            stamp.image,
            kendan_render::number_patch(&render_annotation(&number).unwrap())
                .unwrap()
                .0
        );
        assert_eq!(stamp.offset, {
            let (_, x, y) =
                kendan_render::number_patch(&render_annotation(&number).unwrap()).unwrap();
            vec2(x as f32, y as f32)
        });
        let pixels = stamp.image.rgba.as_ptr();
        let mut delta = ctx.tex_manager().write().take_delta();
        let mut coverage = vec![0; stamp.image.width as usize * stamp.image.height as usize];
        for tile in &stamp.tiles {
            let updates = &delta.set[&tile.texture.id()];
            let egui::ImageData::Color(image) = &updates[0].image;
            let [width, height] = image.resolution();
            assert!(width <= 8 && height <= 8);
            let left = tile.rect.left() as usize - (tile.uv.left() * width as f32).round() as usize;
            let top = tile.rect.top() as usize - (tile.uv.top() * height as f32).round() as usize;
            for y in 0..height {
                for x in 0..width {
                    let offset = ((top + y) * stamp.image.width as usize + left + x) * 4;
                    let rgba = &stamp.image.rgba[offset..offset + 4];
                    assert_eq!(
                        image[(x, y)],
                        Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3])
                    );
                }
            }
            for y in tile.rect.top() as usize..tile.rect.bottom() as usize {
                for x in tile.rect.left() as usize..tile.rect.right() as usize {
                    coverage[y * stamp.image.width as usize + x] += 1;
                }
            }
        }
        assert!(coverage.iter().all(|&count| count == 1));
        delta.clear();
        for limit in [0, 1, 2, 16] {
            ctx.input_mut(|input| input.max_texture_side = limit);
            cache.refresh(&ctx, None, std::slice::from_ref(&number));
            assert_eq!(patch(&cache, 0).image.rgba.as_ptr(), pixels);
            assert_eq!(cache.error().is_some(), limit == 0);
        }
    }

    #[test]
    fn number_patch_placement_matches_export_at_fractional_coordinates() {
        let ctx = egui::Context::default();
        let base = kendan_render::Image {
            width: 96,
            height: 96,
            rgba: vec![0; 96 * 96 * 4],
        };
        let number = Annotation {
            points: vec![pos2(48.25, 47.75); 2],
            ..annotation(Tool::Number)
        };
        let mut cache = EffectCache::default();
        cache.refresh(&ctx, Some(&base), std::slice::from_ref(&number));
        let patch = patch(&cache, 0);
        let rendered =
            kendan_render::render(&base, &[render_annotation(&number).unwrap()]).unwrap();
        let cropped = kendan_render::crop(
            &rendered,
            patch.offset.x as u32,
            patch.offset.y as u32,
            patch.image.width,
            patch.image.height,
        )
        .unwrap();
        assert_eq!(patch.image, cropped);
    }

    #[test]
    fn unavailable_blur_is_cached_and_clearing_recovers() {
        let ctx = egui::Context::default();
        let mut cache = EffectCache::default();
        let annotations = [annotation(Tool::Blur)];
        ctx.tex_manager().write().take_delta().clear();
        cache.refresh(&ctx, None, &annotations);
        assert!(cache.error().unwrap().contains("captured image"));
        cache.refresh(&ctx, None, &annotations);
        assert!(ctx.tex_manager().write().take_delta().is_empty());
        let painter = ctx.layer_painter(egui::LayerId::background());
        assert!(cache.paint(&painter, 0, Pos2::ZERO, Vec2::splat(1.0)));
        cache.refresh(&ctx, None, &[annotation(Tool::Line)]);
        assert!(cache.error().is_none());
        assert!(!cache.paint(&painter, 0, Pos2::ZERO, Vec2::splat(1.0)));
    }
}
