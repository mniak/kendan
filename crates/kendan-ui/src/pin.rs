use crate::image_editor::{ImageTile, image_tiles};
use eframe::egui::{
    self, Color32, Key, Pos2, Rect, Sense, Vec2, ViewportCommand, ViewportId, vec2,
};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub(crate) struct Pins {
    windows: Vec<(ViewportId, Arc<Mutex<Pin>>)>,
    serial: u64,
}

struct Pin {
    image: kendan_render::Image,
    tiles: Vec<ImageTile>,
    texture_limit: usize,
    scale: f32,
    opacity: f32,
    open: bool,
    position: Option<Pos2>,
    status: Option<String>,
}

impl Pins {
    pub fn add(&mut self, image: kendan_render::Image, scale: f32, position: Option<Pos2>) {
        self.serial += 1;
        self.windows.push((
            ViewportId::from_hash_of(("kendan-pin", self.serial)),
            Arc::new(Mutex::new(Pin {
                image,
                tiles: Vec::new(),
                texture_limit: 0,
                scale,
                opacity: 1.0,
                open: true,
                position,
                status: None,
            })),
        ));
    }

    pub fn is_empty(&self) -> bool {
        !self.windows.iter().any(|(_, pin)| pin.lock().unwrap().open)
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        self.windows.retain(|(_, pin)| pin.lock().unwrap().open);
        for (id, pin) in &self.windows {
            let state = pin.lock().unwrap();
            let mut builder = egui::ViewportBuilder::default()
                .with_title("Kendan pin")
                .with_decorations(false)
                .with_resizable(false)
                .with_transparent(true)
                .with_always_on_top()
                .with_inner_size(state.size());
            if let Some(position) = state.position {
                builder = builder.with_position(position);
            }
            drop(state);
            let pin = pin.clone();
            ctx.show_viewport_deferred(*id, builder, move |ui, _| pin.lock().unwrap().show(ui));
        }
    }
}

impl Pin {
    fn size(&self) -> Vec2 {
        vec2(self.image.width as f32, self.image.height as f32) * self.scale
    }

    fn rotate(&mut self, right: bool) {
        self.image = rotate(&self.image, right);
        self.tiles.clear();
    }

    fn copy(&mut self) {
        self.status = Some(
            match kendan_platform::copy_image(self.image.width, self.image.height, &self.image.rgba)
            {
                Ok(()) => "Copied image".into(),
                Err(error) => format!("Could not copy: {error}"),
            },
        );
    }

    fn save(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Save pinned image")
            .add_filter("PNG image", &["png"])
            .set_file_name("screenshot.png")
            .save_file()
        {
            self.status = Some(match kendan_render::save_png(&self.image, &path) {
                Ok(()) => format!("Saved {}", path.display()),
                Err(error) => format!("Could not save: {error}"),
            });
        }
    }

    fn show(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if ctx.input(|input| input.viewport().close_requested()) {
            self.open = false;
        }
        if !ctx.egui_wants_keyboard_input() {
            ctx.input_mut(|input| {
                if input.consume_key(egui::Modifiers::NONE, Key::Escape)
                    || input.consume_key(egui::Modifiers::COMMAND, Key::Q)
                {
                    self.open = false;
                }
                if input.consume_key(egui::Modifiers::COMMAND, Key::C) {
                    self.copy();
                }
                if input.consume_key(egui::Modifiers::COMMAND, Key::S) {
                    self.save();
                }
                for (key, opacity) in [
                    (Key::Num0, 1.0),
                    (Key::Num1, 0.1),
                    (Key::Num2, 0.2),
                    (Key::Num3, 0.3),
                    (Key::Num4, 0.4),
                    (Key::Num5, 0.5),
                    (Key::Num6, 0.6),
                    (Key::Num7, 0.7),
                    (Key::Num8, 0.8),
                    (Key::Num9, 0.9),
                ] {
                    if input.consume_key(egui::Modifiers::NONE, key) {
                        self.opacity = opacity;
                    }
                }
            });
        }
        if !self.open {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            ctx.request_repaint_of(ViewportId::ROOT);
            return;
        }
        let old_size = self.size();
        if !egui::Popup::is_any_open(&ctx) {
            let (scroll, zoom) = ctx.input(|input| {
                (
                    input
                        .events
                        .iter()
                        .filter_map(|event| match event {
                            egui::Event::MouseWheel { delta, .. } => Some(delta.y),
                            _ => None,
                        })
                        .sum::<f32>(),
                    input.zoom_delta(),
                )
            });
            if scroll != 0.0 {
                self.scale *= 1.03_f32.powf(scroll.signum());
            }
            self.scale = (self.scale * zoom).clamp(0.05, 8.0);
        }
        let limit = ctx.input(|input| input.max_texture_side);
        if self.tiles.is_empty() || self.texture_limit != limit {
            self.tiles = image_tiles(&ctx, &self.image, limit, "pin");
            self.texture_limit = limit;
        }
        let rect = ctx.viewport_rect();
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        let mut painter = ui.painter().clone();
        painter.set_opacity(self.opacity);
        for tile in &self.tiles {
            painter.image(
                tile.texture.id(),
                Rect::from_min_max(
                    rect.min + tile.rect.min.to_vec2() * self.scale,
                    rect.min + tile.rect.max.to_vec2() * self.scale,
                ),
                tile.uv,
                Color32::WHITE,
            );
        }
        if response.is_pointer_button_down_on()
            && ctx.input(|input| input.pointer.primary_pressed())
            && !egui::Popup::is_any_open(&ctx)
        {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        response.context_menu(|ui| {
            if ui.button("Copy to clipboard").clicked() {
                self.copy();
                ui.close();
            }
            if ui.button("Save to file…").clicked() {
                self.save();
                ui.close();
            }
            ui.separator();
            if ui.button("Rotate right 90°").clicked() {
                self.rotate(true);
                ui.close();
            }
            if ui.button("Rotate left 90°").clicked() {
                self.rotate(false);
                ui.close();
            }
            if ui.button("Increase opacity").clicked() {
                self.opacity = (self.opacity + 0.1).min(1.0);
            }
            if ui.button("Decrease opacity").clicked() {
                self.opacity = (self.opacity - 0.1).max(0.1);
            }
            if ui.button("Reset zoom").clicked() {
                self.scale = 1.0;
                ui.close();
            }
            ui.separator();
            if let Some(status) = &self.status {
                ui.label(status);
            }
            if ui.button("Close (Esc)").clicked() {
                self.open = false;
                ui.close();
            }
        });
        if self.size() != old_size {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(self.size()));
        }
        self.position = ctx.input(|input| input.viewport().outer_rect.map(|rect| rect.min));
        if !self.open {
            ctx.request_repaint_of(ViewportId::ROOT);
        }
    }
}

fn rotate(image: &kendan_render::Image, right: bool) -> kendan_render::Image {
    let mut result = kendan_render::Image {
        width: image.height,
        height: image.width,
        rgba: vec![0; image.rgba.len()],
    };
    for y in 0..image.height {
        for x in 0..image.width {
            let (dx, dy) = if right {
                (image.height - 1 - y, x)
            } else {
                (y, image.width - 1 - x)
            };
            let source = ((y * image.width + x) * 4) as usize;
            let dest = ((dy * result.width + dx) * 4) as usize;
            result.rgba[dest..dest + 4].copy_from_slice(&image.rgba[source..source + 4]);
        }
    }
    result
}

pub(crate) struct PinApp(pub Pins);

impl eframe::App for PinApp {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.0.show(ui.ctx());
        if self.0.is_empty() {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
    }
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_preserves_pixels_and_inverse_restores_non_square_image() {
        let image = kendan_render::Image {
            width: 2,
            height: 3,
            rgba: (1..=6).flat_map(|n| [n, 0, 0, 255]).collect(),
        };
        let right = rotate(&image, true);
        assert_eq!((right.width, right.height), (3, 2));
        assert_eq!(
            right
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .map(|pixel| pixel[0])
                .collect::<Vec<_>>(),
            [5, 3, 1, 6, 4, 2]
        );
        assert_eq!(rotate(&right, false), image);
        assert_eq!(rotate(&rotate(&rotate(&right, true), true), true), image);
    }
}
