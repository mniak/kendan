use crate::document::{Annotation, Tool};
use crate::image_editor::{ImageTile, image_tiles, render_annotation};
use eframe::egui::{self, Color32, Pos2, Rect, Vec2, vec2};
use std::sync::{Arc, Condvar, Mutex, Weak};

const PREVIEW_MAX_SIDE: u32 = 768;
const PREVIEW_MAX_PIXELS: u64 = 262_144;

type BaseKey = (usize, usize, u32, u32);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Region {
    rect: Rect,
    tool: Tool,
    radius: f32,
}

struct Source {
    base: kendan_render::Image,
    annotations: Vec<Annotation>,
}

struct Request {
    token: u64,
    region: Region,
    source: Arc<Source>,
    ctx: egui::Context,
}

struct Pixels {
    image: kendan_render::Image,
    offset: Vec2,
    scale: f32,
}

struct Completion {
    token: u64,
    region: Region,
    result: Result<Pixels, String>,
}

#[derive(Default)]
struct Mailbox {
    token: u64,
    pending: Option<Request>,
    completed: Option<Completion>,
    shutdown: bool,
}

struct Worker {
    shared: Arc<(Mutex<Mailbox>, Condvar)>,
}

struct PreparedSource {
    source: Weak<Source>,
    result: Result<(kendan_render::Image, f32), String>,
}

impl Worker {
    fn new() -> Result<Self, String> {
        let mut prepared: Option<PreparedSource> = None;
        Self::spawn(move |request| {
            let source = Arc::downgrade(&request.source);
            if prepared
                .as_ref()
                .is_none_or(|prepared| !prepared.source.ptr_eq(&source))
            {
                prepared = Some(PreparedSource {
                    source,
                    result: prepare(&request.source),
                });
            }
            let (image, scale) = prepared
                .as_ref()
                .unwrap()
                .result
                .as_ref()
                .map_err(Clone::clone)?;
            let region = request.region;
            let annotation = kendan_render::Annotation {
                tool: match region.tool {
                    Tool::Pixelate => kendan_render::Tool::Pixelate,
                    _ => kendan_render::Tool::Blur,
                },
                points: [region.rect.min, region.rect.max]
                    .map(|point| kendan_render::Point {
                        x: point.x / scale,
                        y: point.y / scale,
                    })
                    .to_vec(),
                color: [0; 4],
                thickness: region.radius / scale,
                text: None,
            };
            let (image, x, y) = kendan_render::blur_patch(image, &[], &annotation)?;
            Ok(Pixels {
                image,
                offset: vec2(x as f32, y as f32) * *scale,
                scale: *scale,
            })
        })
    }

    fn spawn(
        mut render: impl FnMut(&Request) -> Result<Pixels, String> + Send + 'static,
    ) -> Result<Self, String> {
        let shared = Arc::new((Mutex::new(Mailbox::default()), Condvar::new()));
        let thread_shared = shared.clone();
        std::thread::Builder::new()
            .name("live-blur".into())
            .spawn(move || {
                let (lock, wake) = &*thread_shared;
                loop {
                    let request = {
                        let mut mailbox = lock.lock().unwrap();
                        while mailbox.pending.is_none() && !mailbox.shutdown {
                            mailbox = wake.wait(mailbox).unwrap();
                        }
                        if mailbox.shutdown {
                            return;
                        }
                        mailbox.pending.take().unwrap()
                    };
                    let result = render(&request);
                    let mut mailbox = lock.lock().unwrap();
                    if mailbox.shutdown {
                        return;
                    }
                    if mailbox.token == request.token {
                        mailbox.completed = Some(Completion {
                            token: request.token,
                            region: request.region,
                            result,
                        });
                        drop(mailbox);
                        request.ctx.request_repaint();
                    }
                }
            })
            .map_err(|error| format!("Cannot start live blur preview: {error}"))?;
        Ok(Self { shared })
    }

    fn cancel(&self, token: u64) {
        let mut mailbox = self.shared.0.lock().unwrap();
        mailbox.token = token;
        mailbox.pending = None;
        mailbox.completed = None;
    }

    fn submit(&self, request: Request) {
        let mut mailbox = self.shared.0.lock().unwrap();
        mailbox.token = request.token;
        mailbox.pending = Some(request);
        self.shared.1.notify_one();
    }

    fn take(&self) -> Option<Completion> {
        self.shared.0.lock().unwrap().completed.take()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let mut mailbox = self.shared.0.lock().unwrap();
        mailbox.shutdown = true;
        mailbox.pending = None;
        mailbox.completed = None;
        self.shared.1.notify_one();
    }
}

struct Patch {
    pixels: Pixels,
    tiles: Vec<ImageTile>,
    max_texture_side: usize,
}

#[derive(Default)]
pub(crate) struct LiveBlur {
    worker: Option<Worker>,
    token: u64,
    base: Option<BaseKey>,
    anchor: Option<Pos2>,
    source: Option<Arc<Source>>,
    requested: Option<Region>,
    current: Option<Region>,
    patch: Option<Patch>,
    error: Option<String>,
}

impl LiveBlur {
    pub fn update(
        &mut self,
        ctx: &egui::Context,
        base: Option<&kendan_render::Image>,
        committed: &[Annotation],
        active: Option<&Annotation>,
    ) {
        let Some((base, annotation, region)) = base.and_then(|base| {
            let annotation = active?;
            if !matches!(annotation.tool, Tool::Blur | Tool::Pixelate)
                || annotation.points.len() != 2
                || annotation.points.iter().any(|point| !point.is_finite())
                || !annotation.thickness.is_finite()
                || annotation.thickness <= 0.0
            {
                return None;
            }
            let rect = Rect::from_two_pos(annotation.points[0], annotation.points[1]);
            let bounds =
                Rect::from_min_size(Pos2::ZERO, vec2(base.width as f32, base.height as f32));
            if !rect.intersect(bounds).is_positive() {
                return None;
            }
            Some((
                base,
                annotation,
                Region {
                    rect,
                    tool: annotation.tool,
                    radius: annotation.thickness.clamp(
                        1.0,
                        if annotation.tool == Tool::Blur {
                            30.0
                        } else {
                            64.0
                        },
                    ),
                },
            ))
        }) else {
            self.cancel();
            return;
        };
        let base_key = (
            base.rgba.as_ptr() as usize,
            base.rgba.len(),
            base.width,
            base.height,
        );
        let changed = self.base != Some(base_key)
            || self.anchor != Some(annotation.points[0])
            || self
                .source
                .as_ref()
                .is_none_or(|source| source.annotations != committed);
        if changed {
            self.cancel();
            self.base = Some(base_key);
            self.anchor = Some(annotation.points[0]);
            self.source = Some(Arc::new(Source {
                base: base.clone(),
                annotations: committed.to_vec(),
            }));
        } else if self
            .current
            .is_some_and(|current| current.tool != region.tool || current.radius != region.radius)
        {
            self.token = self.token.wrapping_add(1);
            if let Some(worker) = &self.worker {
                worker.cancel(self.token);
            }
            self.requested = None;
            self.patch = None;
            self.error = None;
        }
        self.current = Some(region);
        if self.worker.is_none() {
            match Worker::new() {
                Ok(worker) => self.worker = Some(worker),
                Err(error) => {
                    self.error = Some(error);
                    return;
                }
            }
        }
        let worker = self.worker.as_ref().unwrap();
        let max_texture_side = ctx.input(|input| input.max_texture_side);
        if let Some(completion) = worker.take()
            && completion.token == self.token
            && completion.region.tool == region.tool
            && completion.region.radius == region.radius
        {
            match completion.result {
                Ok(pixels) => {
                    self.patch = Some(Patch {
                        tiles: image_tiles(ctx, &pixels.image, max_texture_side, "live-blur"),
                        pixels,
                        max_texture_side,
                    });
                    self.error = None;
                }
                Err(error) => self.error = Some(error),
            }
        }
        if let Some(patch) = self.patch.as_mut()
            && patch.max_texture_side != max_texture_side
        {
            patch.tiles = image_tiles(ctx, &patch.pixels.image, max_texture_side, "live-blur");
            patch.max_texture_side = max_texture_side;
        }
        if self.requested != Some(region) {
            worker.submit(Request {
                token: self.token,
                region,
                source: self.source.as_ref().unwrap().clone(),
                ctx: ctx.clone(),
            });
            self.requested = Some(region);
        }
    }

    pub fn paint(&self, painter: &egui::Painter, origin: Pos2, ratio: Vec2) -> bool {
        let (Some(patch), Some(current)) = (&self.patch, self.current) else {
            return false;
        };
        let transform = |point: Pos2| origin + vec2(point.x * ratio.x, point.y * ratio.y);
        let clip = Rect::from_two_pos(transform(current.rect.min), transform(current.rect.max));
        let painter = painter.with_clip_rect(painter.clip_rect().intersect(clip));
        for tile in &patch.tiles {
            let position = |point: Pos2| {
                transform((point.to_vec2() * patch.pixels.scale + patch.pixels.offset).to_pos2())
            };
            painter.image(
                tile.texture.id(),
                Rect::from_min_max(position(tile.rect.min), position(tile.rect.max)),
                tile.uv,
                Color32::WHITE,
            );
        }
        !patch.tiles.is_empty()
    }

    pub fn error(&self) -> Option<&str> {
        if self
            .patch
            .as_ref()
            .is_some_and(|patch| patch.max_texture_side == 0)
        {
            Some("The renderer reported a zero maximum texture size")
        } else {
            self.error.as_deref()
        }
    }

    fn cancel(&mut self) {
        if self.source.is_some() {
            self.token = self.token.wrapping_add(1);
            if let Some(worker) = &self.worker {
                worker.cancel(self.token);
            }
        }
        self.base = None;
        self.anchor = None;
        self.source = None;
        self.requested = None;
        self.current = None;
        self.patch = None;
        self.error = None;
    }
}

fn prepare(source: &Source) -> Result<(kendan_render::Image, f32), String> {
    let base = &source.base;
    let size = (u64::from(base.width) * u64::from(base.height)).checked_mul(4);
    if base.width == 0 || base.height == 0 || size != Some(base.rgba.len() as u64) {
        return Err("Live blur requires a valid RGBA image".into());
    }
    let annotations: Vec<_> = source
        .annotations
        .iter()
        .filter_map(render_annotation)
        .collect();
    let composite = if annotations.is_empty() {
        None
    } else {
        Some(kendan_render::render(base, &annotations)?)
    };
    let base = composite.as_ref().unwrap_or(base);
    let mut factor = base
        .width
        .max(base.height)
        .div_ceil(PREVIEW_MAX_SIDE)
        .max(
            ((u64::from(base.width) * u64::from(base.height)) as f64 / PREVIEW_MAX_PIXELS as f64)
                .sqrt()
                .ceil() as u32,
        )
        .max(1);
    while u64::from(base.width.div_ceil(factor)) * u64::from(base.height.div_ceil(factor))
        > PREVIEW_MAX_PIXELS
    {
        factor += 1;
    }
    let width = base.width.div_ceil(factor);
    let height = base.height.div_ceil(factor);
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        for x in 0..width {
            let right = ((x + 1) * factor).min(base.width);
            let bottom = ((y + 1) * factor).min(base.height);
            let mut channels = [0_u64; 4];
            let count = u64::from(right - x * factor) * u64::from(bottom - y * factor);
            for sample_y in y * factor..bottom {
                for sample_x in x * factor..right {
                    let offset = (sample_y as usize * base.width as usize + sample_x as usize) * 4;
                    let pixel = &base.rgba[offset..offset + 4];
                    let alpha = u64::from(pixel[3]);
                    for (sum, channel) in channels[..3].iter_mut().zip(&pixel[..3]) {
                        *sum += u64::from(*channel) * alpha;
                    }
                    channels[3] += alpha;
                }
            }
            let alpha = channels[3];
            let color = |sum: u64| (sum + alpha / 2).checked_div(alpha).unwrap_or(0) as u8;
            rgba.extend_from_slice(&[
                color(channels[0]),
                color(channels[1]),
                color(channels[2]),
                ((alpha + count / 2) / count) as u8,
            ]);
        }
    }
    let scale = factor as f32;
    let image = kendan_render::Image {
        width,
        height,
        rgba,
    };
    Ok((image, scale))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    fn base() -> kendan_render::Image {
        let rgba = (0..64 * 48)
            .flat_map(|index| {
                let value = if (index / 64 + index % 64) % 2 == 0 {
                    0
                } else {
                    255
                };
                [value, value, value, 255]
            })
            .collect();
        kendan_render::Image {
            width: 64,
            height: 48,
            rgba,
        }
    }

    fn annotation(tool: Tool, right: f32) -> Annotation {
        Annotation {
            tool,
            points: vec![pos2(2.0, 3.0), pos2(right, 40.0)],
            color: Color32::RED,
            thickness: 8.0,
            number: None,
            text: None,
            style: Default::default(),
        }
    }

    fn wait_until(mut ready: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !ready() {
            assert!(Instant::now() < deadline, "live preview worker timed out");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn produces_real_patch_during_active_gesture_and_reuses_snapshot() {
        for tool in [Tool::Blur, Tool::Pixelate] {
            let ctx = egui::Context::default();
            ctx.input_mut(|input| input.max_texture_side = 16);
            let base = base();
            let before = [annotation(Tool::Line, 60.0)];
            let mut active = annotation(tool, 25.0);
            let mut live = LiveBlur::default();
            wait_until(|| {
                live.update(&ctx, Some(&base), &before, Some(&active));
                live.patch.is_some()
            });
            assert!(live.error().is_none());
            let expected = kendan_render::blur_patch(
                &base,
                &[render_annotation(&before[0]).unwrap()],
                &render_annotation(&active).unwrap(),
            )
            .unwrap();
            assert_eq!(live.patch.as_ref().unwrap().pixels.image, expected.0);
            let source = Arc::as_ptr(live.source.as_ref().unwrap());
            let pixels = live.source.as_ref().unwrap().base.rgba.as_ptr();
            let old_width = live.patch.as_ref().unwrap().pixels.image.width;
            active.points[1].x = 55.0;
            live.update(&ctx, Some(&base), &before, Some(&active));
            assert_eq!(Arc::as_ptr(live.source.as_ref().unwrap()), source);
            assert_eq!(live.source.as_ref().unwrap().base.rgba.as_ptr(), pixels);
            assert!(live.paint(
                &ctx.layer_painter(egui::LayerId::background()),
                Pos2::ZERO,
                Vec2::splat(1.0)
            ));
            wait_until(|| {
                live.update(&ctx, Some(&base), &before, Some(&active));
                live.patch.as_ref().unwrap().pixels.image.width > old_width
            });
            let mut delta = ctx.tex_manager().write().take_delta();
            for updates in delta.set.values() {
                for update in updates {
                    let egui::ImageData::Color(image) = &update.image;
                    assert!(image.resolution().into_iter().all(|side| side <= 16));
                }
            }
            delta.clear();
            let token = live.token;
            active.thickness += 1.0;
            live.update(&ctx, Some(&base), &before, Some(&active));
            assert_ne!(live.token, token);
            assert_eq!(Arc::as_ptr(live.source.as_ref().unwrap()), source);
            assert!(live.patch.is_none());
            live.update(&ctx, Some(&base), &before, None);
            assert!(!live.paint(
                &ctx.layer_painter(egui::LayerId::background()),
                Pos2::ZERO,
                Vec2::splat(1.0)
            ));
        }
    }

    #[test]
    fn pending_is_latest_only_and_finishes_without_more_pointer_movement() {
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let worker = Worker::spawn(move |request| {
            started_tx.send((request.token, request.region)).unwrap();
            release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            Ok(Pixels {
                image: base(),
                offset: Vec2::ZERO,
                scale: 1.0,
            })
        })
        .unwrap();
        let ctx = egui::Context::default();
        let source = Arc::new(Source {
            base: base(),
            annotations: vec![],
        });
        let request = |token, right| Request {
            token,
            region: Region {
                rect: Rect::from_min_max(pos2(2.0, 3.0), pos2(right, 40.0)),
                tool: Tool::Blur,
                radius: 8.0,
            },
            source: source.clone(),
            ctx: ctx.clone(),
        };
        worker.submit(request(1, 10.0));
        assert_eq!(
            started_rx
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .1
                .rect
                .right(),
            10.0
        );
        worker.submit(request(1, 20.0));
        worker.submit(request(1, 30.0));
        worker.submit(request(1, 40.0));
        release_tx.send(()).unwrap();
        assert_eq!(
            started_rx
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .1
                .rect
                .right(),
            40.0
        );
        let outdated = worker.take().unwrap();
        assert_eq!(outdated.region.rect.right(), 10.0);
        release_tx.send(()).unwrap();
        let mut completion = None;
        wait_until(|| {
            completion = worker.take();
            completion.is_some()
        });
        assert_eq!(completion.unwrap().region.rect.right(), 40.0);
        assert!(started_rx.try_recv().is_err());
    }

    #[test]
    fn canceled_in_flight_result_cannot_replace_new_gesture() {
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let worker = Worker::spawn(move |request| {
            started_tx.send(request.token).unwrap();
            release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            Ok(Pixels {
                image: base(),
                offset: Vec2::ZERO,
                scale: 1.0,
            })
        })
        .unwrap();
        let ctx = egui::Context::default();
        let base = base();
        let active = annotation(Tool::Blur, 25.0);
        let mut live = LiveBlur {
            worker: Some(worker),
            ..Default::default()
        };
        live.update(&ctx, Some(&base), &[], Some(&active));
        let old_token = started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        live.update(&ctx, Some(&base), &[], None);
        live.update(&ctx, Some(&base), &[], Some(&active));
        assert_ne!(live.token, old_token);
        release_tx.send(()).unwrap();
        assert_eq!(
            started_rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            live.token
        );
        live.update(&ctx, Some(&base), &[], Some(&active));
        assert!(live.patch.is_none());
        release_tx.send(()).unwrap();
        wait_until(|| {
            live.update(&ctx, Some(&base), &[], Some(&active));
            live.patch.is_some()
        });
    }

    #[test]
    fn preview_is_bounded_and_invalid_inputs_recover() {
        let large = Source {
            base: kendan_render::Image {
                width: 2400,
                height: 1800,
                rgba: [20, 40, 60, 255].repeat(2400 * 1800),
            },
            annotations: vec![],
        };
        let (preview, scale) = prepare(&large).unwrap();
        assert!(scale > 1.0);
        assert!(preview.width.max(preview.height) <= PREVIEW_MAX_SIDE);
        assert!(u64::from(preview.width) * u64::from(preview.height) <= PREVIEW_MAX_PIXELS);
        let ctx = egui::Context::default();
        let mut base = base();
        base.rgba.pop();
        let active = annotation(Tool::Blur, 30.0);
        let mut live = LiveBlur::default();
        wait_until(|| {
            live.update(&ctx, Some(&base), &[], Some(&active));
            live.error().is_some()
        });
        live.update(&ctx, None, &[], Some(&active));
        assert!(live.error().is_none());
        base.rgba.push(255);
        let zero = Annotation {
            points: vec![pos2(2.0, 3.0); 2],
            ..active.clone()
        };
        live.update(&ctx, Some(&base), &[], Some(&zero));
        assert!(live.source.is_none());
        wait_until(|| {
            live.update(&ctx, Some(&base), &[], Some(&active));
            live.patch.is_some()
        });
        ctx.input_mut(|input| input.max_texture_side = 0);
        live.update(&ctx, Some(&base), &[], Some(&active));
        assert!(live.error().unwrap().contains("zero"));
        ctx.input_mut(|input| input.max_texture_side = 32);
        live.update(&ctx, Some(&base), &[], Some(&active));
        assert!(live.error().is_none());
        assert!(!live.patch.as_ref().unwrap().tiles.is_empty());
    }

    #[test]
    fn large_preview_composites_committed_text_before_downsampling() {
        let ctx = egui::Context::default();
        let base = kendan_render::Image {
            width: 2400,
            height: 1800,
            rgba: [255, 255, 255, 255].repeat(2400 * 1800),
        };
        let committed = [Annotation {
            tool: Tool::Text,
            points: vec![pos2(12.0, 12.0); 2],
            color: Color32::BLACK,
            thickness: 16.0,
            number: None,
            text: Some("Retina preview".into()),
            style: Default::default(),
        }];
        let active = Annotation {
            points: vec![Pos2::ZERO, pos2(240.0, 120.0)],
            ..annotation(Tool::Blur, 240.0)
        };
        let mut live = LiveBlur::default();
        wait_until(|| {
            live.update(&ctx, Some(&base), &committed, Some(&active));
            assert!(live.error().is_none(), "{:?}", live.error());
            live.patch.is_some()
        });
        let patch = &live.patch.as_ref().unwrap().pixels;
        assert!(committed[0].thickness / patch.scale < 8.0);
        assert!(
            patch
                .image
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[0] < 255)
        );
        assert!(live.paint(
            &ctx.layer_painter(egui::LayerId::background()),
            Pos2::ZERO,
            Vec2::splat(1.0)
        ));
    }

    #[test]
    fn downsampling_weights_colors_by_alpha_and_clears_transparent_rgb() {
        let mut base = kendan_render::Image {
            width: 770,
            height: 2,
            rgba: [255, 0, 0, 0].repeat(770 * 2),
        };
        base.rgba[..4].copy_from_slice(&[0, 0, 255, 255]);
        base.rgba[4..8].copy_from_slice(&[0, 255, 0, 85]);
        let (preview, scale) = prepare(&Source {
            base,
            annotations: vec![],
        })
        .unwrap();
        assert_eq!(scale, 2.0);
        assert_eq!(&preview.rgba[..4], &[0, 64, 191, 85]);
        assert!(preview.rgba[4..].iter().all(|channel| *channel == 0));
    }

    #[test]
    fn dropping_worker_wakes_idle_thread_and_releases_renderer() {
        let (alive, released) = mpsc::channel::<()>();
        let worker = Worker::spawn(move |_| {
            let _ = &alive;
            unreachable!()
        })
        .unwrap();
        drop(worker);
        assert_eq!(
            released.recv_timeout(Duration::from_secs(5)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
    }
}
