use crate::document::{
    Annotation, CANVAS_SIZE, Document, Gesture, GestureKind, Handle, History, Tool, canvas_bounds,
};
use crate::toolbar::{self, Action, ButtonStyle, ToolbarRegions};
use eframe::egui::{
    self, Align2, Color32, CursorIcon, Event, FontId, Key, Order, Painter, PointerButton, Pos2,
    Rect, Sense, Shape, Stroke, StrokeKind, pos2, vec2,
};

pub(crate) struct Preview {
    history: History,
    gesture: Option<Gesture>,
    tool: Tool,
    color: Color32,
    thickness: f32,
    settings_open: bool,
    ui_color: Color32,
    contrast_ui_color: Color32,
    contrast_opacity: u8,
    show_help: bool,
}

impl Preview {
    pub fn new(config: fs_config::EditorConfig) -> Self {
        Self {
            history: History::new(config.undo_limit),
            gesture: None,
            tool: Tool::Select,
            color: color32(config.draw_color),
            thickness: config.draw_thickness.clamp(1, 30) as f32,
            settings_open: false,
            ui_color: color32(config.ui_color),
            contrast_ui_color: color32(config.contrast_ui_color),
            contrast_opacity: config.contrast_opacity,
            show_help: config.show_help,
        }
    }
}

#[derive(Clone, Copy)]
struct Canvas {
    rect: Rect,
    scale: f32,
}

impl Canvas {
    fn new(available: Rect) -> Self {
        let scale = (available.width() / CANVAS_SIZE.x)
            .min(available.height() / CANVAS_SIZE.y)
            .max(0.01);
        Self {
            rect: Rect::from_center_size(available.center(), CANVAS_SIZE * scale),
            scale,
        }
    }

    fn screen(self, point: Pos2) -> Pos2 {
        self.rect.min + point.to_vec2() * self.scale
    }

    fn local(self, point: Pos2) -> Pos2 {
        ((point - self.rect.min) / self.scale).to_pos2()
    }

    fn screen_rect(self, rect: Rect) -> Rect {
        Rect::from_min_max(self.screen(rect.min), self.screen(rect.max))
    }
}

impl Preview {
    fn document(&self) -> &Document {
        self.gesture
            .as_ref()
            .map_or(&self.history.document, |gesture| &gesture.document)
    }

    fn cancel_selection(&mut self) {
        self.gesture = None;
        self.settings_open = false;
        let mut next = self.history.document.clone();
        next.selection = None;
        self.history.commit(next);
        self.tool = Tool::Select;
    }

    fn clear(&mut self) {
        self.gesture = None;
        let mut next = self.history.document.clone();
        next.annotations.clear();
        self.history.commit(next);
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() || egui::Popup::is_any_open(ctx) {
            return;
        }
        ctx.input_mut(|input| {
            if input.consume_key(egui::Modifiers::NONE, Key::Escape) {
                if self.gesture.take().is_none() {
                    self.cancel_selection();
                }
                return;
            }
            if input.consume_key(
                egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
                Key::Z,
            ) || input.consume_key(egui::Modifiers::COMMAND, Key::Y)
            {
                self.gesture = None;
                self.history.redo();
            } else if input.consume_key(egui::Modifiers::COMMAND, Key::Z) {
                self.gesture = None;
                self.history.undo();
            }
            if self.gesture.is_some() {
                return;
            }
            for (key, tool) in [
                (Key::V, Tool::Select),
                (Key::P, Tool::Pencil),
                (Key::D, Tool::Line),
                (Key::A, Tool::Arrow),
                (Key::R, Tool::Rectangle),
                (Key::C, Tool::Ellipse),
            ] {
                if input.consume_key(egui::Modifiers::NONE, key) {
                    self.tool = tool;
                }
            }
            if input.consume_key(egui::Modifiers::NONE, Key::OpenBracket) {
                self.thickness = (self.thickness - 1.0).max(1.0);
            }
            if input.consume_key(egui::Modifiers::NONE, Key::CloseBracket) {
                self.thickness = (self.thickness + 1.0).min(30.0);
            }
        });
    }

    fn toolbar(&mut self, ctx: &egui::Context, canvas: Canvas) -> ToolbarRegions {
        let Some(selection) = self.document().selection else {
            return ToolbarRegions::default();
        };
        if self.gesture.is_some() {
            return ToolbarRegions::default();
        }
        let mut regions = ToolbarRegions {
            buttons: toolbar::button_layout(
                canvas.screen_rect(selection),
                canvas.rect,
                Action::ALL.len(),
            ),
            settings: None,
        };
        let mut clicked = None;
        for (index, (&action, &rect)) in Action::ALL.iter().zip(&regions.buttons).enumerate() {
            let enabled = match action {
                Action::Undo => self.history.can_undo(),
                Action::Redo => self.history.can_redo(),
                Action::Clear => !self.history.document.annotations.is_empty(),
                _ => true,
            };
            let selected = match action {
                Action::Tool(tool) => self.tool == tool,
                Action::Settings => self.settings_open,
                _ => false,
            };
            if toolbar::circle_button(
                ctx,
                index,
                rect,
                action,
                ButtonStyle {
                    base: self.ui_color,
                    active: self.contrast_ui_color,
                    selected,
                    enabled,
                },
            ) {
                clicked = Some(action);
            }
        }
        match clicked {
            Some(Action::Tool(tool)) => self.tool = tool,
            Some(Action::Undo) => self.history.undo(),
            Some(Action::Redo) => self.history.redo(),
            Some(Action::Clear) => self.clear(),
            Some(Action::Cancel) => self.cancel_selection(),
            Some(Action::Settings) => self.settings_open = !self.settings_open,
            None => (),
        }
        if self.settings_open && self.document().selection.is_some() {
            let rect = toolbar::settings_rect(canvas.rect, &regions.buttons, vec2(236.0, 126.0));
            let result = egui::Area::new(egui::Id::unique("preview_tool_settings"))
                .order(Order::Foreground)
                .fixed_pos(rect.min)
                .default_size(rect.size())
                .movable(false)
                .show(ctx, |ui| {
                    ui.visuals_mut().selection.bg_fill = self.ui_color;
                    ui.visuals_mut().selection.stroke =
                        Stroke::new(1.0, contrast_text(self.ui_color));
                    ui.visuals_mut().widgets.active.bg_fill = self.ui_color;
                    ui.visuals_mut().widgets.active.fg_stroke =
                        Stroke::new(1.0, contrast_text(self.ui_color));
                    egui::Frame::popup(ui.style())
                        .stroke(Stroke::new(1.0, self.ui_color))
                        .show(ui, |ui| {
                            ui.set_width(rect.width() - 16.0);
                            ui.strong("Tool Settings");
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label("Color");
                                ui.color_edit_button_srgba(&mut self.color);
                            });
                            ui.label("Thickness");
                            ui.add(
                                egui::Slider::new(&mut self.thickness, 1.0..=30.0).suffix(" px"),
                            );
                        });
                });
            regions.settings = Some(result.response.rect);
        }
        regions
    }

    fn handle_at(&self, position: Pos2, scale: f32) -> Option<Handle> {
        let rect = self.document().selection?;
        Handle::ALL
            .into_iter()
            .find(|handle| handle.position(rect).distance(position) <= 8.0 / scale)
    }

    fn begin(&mut self, position: Pos2, scale: f32) {
        let position = canvas_bounds().clamp(position);
        let mut document = self.history.document.clone();
        let kind = if let (Some(rect), Some(handle)) =
            (document.selection, self.handle_at(position, scale))
        {
            GestureKind::Resize(rect, handle)
        } else if self.tool == Tool::Select || document.selection.is_none() {
            if let Some(rect) = document.selection.filter(|rect| rect.contains(position)) {
                GestureKind::Move(rect)
            } else {
                document.selection = Some(Rect::from_two_pos(position, position));
                GestureKind::Select
            }
        } else if document
            .selection
            .is_some_and(|rect| rect.contains(position))
        {
            document.annotations.push(Annotation {
                tool: self.tool,
                points: if self.tool == Tool::Pencil {
                    vec![position]
                } else {
                    vec![position, position]
                },
                color: self.color,
                thickness: self.thickness,
            });
            GestureKind::Draw
        } else {
            return;
        };
        self.gesture = Some(Gesture {
            start: position,
            kind,
            document,
        });
    }

    fn pointer_input(
        &mut self,
        ui: &egui::Ui,
        canvas: Canvas,
        toolbar: &ToolbarRegions,
        popup_open: bool,
    ) {
        let ctx = ui.ctx();
        if !ctx.input(|input| input.focused) {
            self.gesture = None;
            return;
        }
        let events = ctx.input(|input| input.events.clone());
        for event in events {
            match event {
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    ..
                } => {
                    if self.gesture.is_none()
                        && !popup_open
                        && canvas.rect.contains(pos)
                        && !toolbar.contains(pos)
                        && ctx.layer_id_at(pos) == Some(ui.layer_id())
                    {
                        self.begin(canvas.local(pos), canvas.scale);
                    }
                }
                Event::PointerMoved(pos) => {
                    if let Some(gesture) = &mut self.gesture {
                        gesture.update(canvas.local(pos));
                    }
                }
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    ..
                } => {
                    if let Some(mut gesture) = self.gesture.take() {
                        gesture.update(canvas.local(pos));
                        if let Some(document) = gesture.finish() {
                            self.history.commit(document);
                        }
                    }
                }
                _ => (),
            }
        }
        if self.gesture.is_some() && !ctx.input(|input| input.pointer.primary_down()) {
            self.gesture = None;
        }
        if let Some(pos) = ctx.pointer_hover_pos()
            && canvas.rect.contains(pos)
            && !toolbar.contains(pos)
            && ctx.layer_id_at(pos) == Some(ui.layer_id())
        {
            let local = canvas.local(pos);
            let cursor = if let Some(handle) = self.handle_at(local, canvas.scale) {
                match (handle.x, handle.y) {
                    (0, _) => CursorIcon::ResizeVertical,
                    (_, 0) => CursorIcon::ResizeHorizontal,
                    (x, y) if x == y => CursorIcon::ResizeNwSe,
                    _ => CursorIcon::ResizeNeSw,
                }
            } else if self.tool == Tool::Select
                && self
                    .document()
                    .selection
                    .is_some_and(|rect| rect.contains(local))
            {
                CursorIcon::Grab
            } else {
                CursorIcon::Crosshair
            };
            ctx.set_cursor_icon(cursor);
        }
    }

    fn paint(&self, painter: &Painter, canvas: Canvas) {
        paint_background(painter, canvas);
        let document = self.document();
        for annotation in &document.annotations {
            paint_annotation(painter, canvas, annotation);
        }
        let dim = Color32::from_black_alpha(self.contrast_opacity);
        if let Some(selection) = document.selection {
            let selected = canvas.screen_rect(selection);
            let full = canvas.rect;
            for rect in [
                Rect::from_min_max(full.min, pos2(full.right(), selected.top())),
                Rect::from_min_max(pos2(full.left(), selected.bottom()), full.max),
                Rect::from_min_max(pos2(full.left(), selected.top()), selected.left_bottom()),
                Rect::from_min_max(selected.right_top(), pos2(full.right(), selected.bottom())),
            ] {
                if rect.is_positive() {
                    painter.rect_filled(rect, 0.0, dim);
                }
            }
            let accent = self.ui_color;
            painter.rect_stroke(
                selected.expand(1.0),
                0.0,
                Stroke::new(3.5, self.contrast_ui_color),
                StrokeKind::Inside,
            );
            painter.rect_stroke(selected, 0.0, Stroke::new(1.5, accent), StrokeKind::Inside);
            for handle in Handle::ALL {
                painter.circle_filled(canvas.screen(handle.position(selection)), 4.0, accent);
            }
            let label = format!(
                "{:.0} × {:.0}  at {:.0}, {:.0}",
                selection.width(),
                selection.height(),
                selection.left(),
                selection.top()
            );
            painter.text(
                selected.min + vec2(8.0, 8.0),
                Align2::LEFT_TOP,
                label,
                FontId::monospace(13.0),
                Color32::WHITE,
            );
        } else {
            painter.rect_filled(canvas.rect, 0.0, dim);
            painter.text(
                canvas.rect.center(),
                Align2::CENTER_CENTER,
                "Drag to select a region of this synthetic canvas",
                FontId::proportional(21.0),
                Color32::WHITE,
            );
        }
    }
}

impl eframe::App for Preview {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

impl Preview {
    fn show(&mut self, ui: &mut egui::Ui) {
        self.shortcuts(ui.ctx());
        egui::Frame::central_panel(ui.style()).show(ui, |ui| {
            ui.heading("Synthetic editor preview");
            ui.label(
                "Generated artwork only · No screenshot capture, export, or clipboard integration",
            );
            ui.checkbox(&mut self.show_help, "Show shortcut help");
            if self.show_help {
                ui.label("V: select / move · P/D/A/R/C: draw · Drag handles to resize · [ / ]: thickness");
                ui.label("Ctrl/Cmd+Z: undo · Ctrl/Cmd+Shift+Z: redo · Esc: cancel gesture, then selection");
            }
            ui.separator();
            let available = ui.available_rect_before_wrap();
            let canvas = Canvas::new(available.shrink(4.0));
            ui.allocate_rect(available, Sense::hover());
            let popup_was_open = egui::Popup::is_any_open(ui.ctx());
            let toolbar = self.toolbar(ui.ctx(), canvas);
            let popup_open = popup_was_open || egui::Popup::is_any_open(ui.ctx());
            self.pointer_input(ui, canvas, &toolbar, popup_open);
            self.paint(&ui.painter().with_clip_rect(canvas.rect), canvas);
        });
    }
}

fn color32(color: fs_config::Color) -> Color32 {
    Color32::from_rgba_unmultiplied(color.red, color.green, color.blue, color.alpha)
}

fn contrast_text(color: Color32) -> Color32 {
    if toolbar::is_dark(color) {
        Color32::WHITE
    } else {
        Color32::BLACK
    }
}

fn paint_background(painter: &Painter, canvas: Canvas) {
    painter.rect_filled(canvas.rect, 0.0, Color32::from_rgb(34, 45, 66));
    for x in (0..=1000).step_by(40) {
        painter.line_segment(
            [
                canvas.screen(pos2(x as f32, 0.0)),
                canvas.screen(pos2(x as f32, 620.0)),
            ],
            Stroke::new(1.0, Color32::from_rgb(44, 57, 79)),
        );
    }
    for y in (0..=620).step_by(40) {
        painter.line_segment(
            [
                canvas.screen(pos2(0.0, y as f32)),
                canvas.screen(pos2(1000.0, y as f32)),
            ],
            Stroke::new(1.0, Color32::from_rgb(44, 57, 79)),
        );
    }
    for (rect, color) in [
        (
            Rect::from_min_size(pos2(100.0, 160.0), vec2(340.0, 260.0)),
            Color32::from_rgb(70, 107, 146),
        ),
        (
            Rect::from_min_size(pos2(480.0, 280.0), vec2(380.0, 210.0)),
            Color32::from_rgb(58, 128, 122),
        ),
    ] {
        painter.rect_filled(canvas.screen_rect(rect), 12.0, color);
    }
    painter.circle_filled(
        canvas.screen(pos2(720.0, 180.0)),
        70.0 * canvas.scale,
        Color32::from_rgb(220, 172, 83),
    );
    painter.text(
        canvas.screen(pos2(130.0, 200.0)),
        Align2::LEFT_TOP,
        "FLAMESHOT / RUST",
        FontId::proportional(26.0 * canvas.scale),
        Color32::WHITE,
    );
    painter.text(
        canvas.screen(pos2(130.0, 245.0)),
        Align2::LEFT_TOP,
        "A canvas for trying tools",
        FontId::proportional(18.0 * canvas.scale),
        Color32::WHITE,
    );
    painter.text(
        canvas.screen(pos2(510.0, 320.0)),
        Align2::LEFT_TOP,
        "Select. Draw. Undo. Repeat.",
        FontId::proportional(23.0 * canvas.scale),
        Color32::WHITE,
    );
    painter.text(
        canvas.screen(pos2(30.0, 580.0)),
        Align2::LEFT_TOP,
        "SYNTHETIC ARTWORK  ·  1000 × 620 logical units  ·  egui preview renderer",
        FontId::monospace(14.0 * canvas.scale),
        Color32::LIGHT_GRAY,
    );
}

fn paint_annotation(painter: &Painter, canvas: Canvas, annotation: &Annotation) {
    let points: Vec<_> = annotation
        .points
        .iter()
        .map(|point| canvas.screen(*point))
        .collect();
    let stroke = Stroke::new(annotation.thickness * canvas.scale, annotation.color);
    let Some(&start) = points.first() else { return };
    let end = *points.last().unwrap_or(&start);
    let rect = Rect::from_two_pos(start, end);
    match annotation.tool {
        Tool::Pencil => {
            if points.len() == 1 {
                painter.circle_filled(start, stroke.width / 2.0, stroke.color);
            } else {
                painter.add(Shape::line(points, stroke));
            }
        }
        Tool::Line => {
            painter.line_segment([start, end], stroke);
        }
        Tool::Arrow => {
            let delta = end - start;
            if delta.length() > 0.01 {
                let direction = delta.normalized();
                let length =
                    ((18.0 + annotation.thickness * 2.0) * canvas.scale).min(delta.length());
                let half_width = ((5.0 + annotation.thickness) * canvas.scale).min(length * 0.7);
                let base = end - direction * length;
                let side = vec2(-direction.y, direction.x) * half_width;
                painter.line_segment([start, base], stroke);
                painter.add(Shape::convex_polygon(
                    vec![end, base + side, base - side],
                    stroke.color,
                    Stroke::NONE,
                ));
            }
        }
        Tool::Rectangle => {
            painter.rect_stroke(rect, 0.0, stroke, StrokeKind::Middle);
        }
        Tool::Ellipse => {
            let vertices = (0..96)
                .map(|index| {
                    let angle = index as f32 * std::f32::consts::TAU / 96.0;
                    rect.center()
                        + vec2(
                            angle.cos() * rect.width() / 2.0,
                            angle.sin() * rect.height() / 2.0,
                        )
                })
                .collect();
            painter.add(Shape::closed_line(vertices, stroke));
        }
        Tool::Select => (),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(
        preview: &mut Preview,
        ctx: &egui::Context,
        canvas: Canvas,
        events: Vec<Event>,
        popup_open: bool,
    ) -> ToolbarRegions {
        egui_extras::install_image_loaders(ctx);
        let mut toolbar = ToolbarRegions::default();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 900.0))),
                events,
                ..Default::default()
            },
            |ui| {
                ui.allocate_rect(canvas.rect, Sense::hover());
                toolbar = preview.toolbar(ctx, canvas);
                preview.pointer_input(ui, canvas, &toolbar, popup_open);
                preview.paint(&ui.painter().with_clip_rect(canvas.rect), canvas);
            },
        );
        output.textures_delta.clear();
        toolbar
    }

    fn button(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn toolbar_and_popup_input_cannot_start_canvas_gestures() {
        let ctx = egui::Context::default();
        let mut preview = Preview::new(fs_config::EditorConfig::default());
        let canvas = Canvas::new(Rect::from_min_size(pos2(30.0, 120.0), CANVAS_SIZE));
        preview.history.document.selection = Some(canvas_bounds());
        frame(&mut preview, &ctx, canvas, vec![], false);
        let toolbar = frame(&mut preview, &ctx, canvas, vec![], false);
        let pos = toolbar.buttons[0].center();
        frame(
            &mut preview,
            &ctx,
            canvas,
            vec![Event::PointerMoved(pos), button(pos, true)],
            false,
        );
        assert!(preview.gesture.is_none());
        frame(&mut preview, &ctx, canvas, vec![button(pos, false)], false);
        let pos = canvas.screen(pos2(100.0, 500.0));
        frame(
            &mut preview,
            &ctx,
            canvas,
            vec![Event::PointerMoved(pos), button(pos, true)],
            true,
        );
        assert!(preview.gesture.is_none());
        assert!(!preview.history.can_undo());
    }

    #[test]
    fn tools_are_hidden_until_selection_and_while_dragging() {
        let ctx = egui::Context::default();
        let mut preview = Preview::new(fs_config::EditorConfig::default());
        let canvas = Canvas::new(Rect::from_min_size(pos2(30.0, 120.0), CANVAS_SIZE));
        let regions = frame(&mut preview, &ctx, canvas, vec![], false);
        assert!(regions.buttons.is_empty());
        assert!(regions.settings.is_none());
        let start = canvas.screen(pos2(200.0, 200.0));
        frame(&mut preview, &ctx, canvas, vec![button(start, true)], false);
        let regions = frame(&mut preview, &ctx, canvas, vec![], false);
        assert!(preview.gesture.is_some());
        assert!(regions.buttons.is_empty());
        assert!(regions.settings.is_none());
        let end = canvas.screen(pos2(400.0, 400.0));
        frame(&mut preview, &ctx, canvas, vec![button(end, false)], false);
        let regions = frame(&mut preview, &ctx, canvas, vec![], false);
        assert_eq!(regions.buttons.len(), toolbar::BUTTON_COUNT);
    }

    #[test]
    fn circular_toolbar_does_not_block_the_image_between_its_buttons() {
        for selection in [
            Rect::from_center_size(canvas_bounds().center(), vec2(112.0, 112.0)),
            canvas_bounds(),
        ] {
            let ctx = egui::Context::default();
            let mut preview = Preview::new(fs_config::EditorConfig::default());
            let canvas = Canvas::new(Rect::from_min_size(pos2(30.0, 120.0), CANVAS_SIZE));
            preview.history.document.selection = Some(selection);
            preview.tool = Tool::Pencil;
            frame(&mut preview, &ctx, canvas, vec![], false);
            let regions = frame(&mut preview, &ctx, canvas, vec![], false);
            let start = canvas.screen(selection.center());
            assert!(!regions.contains(start));
            frame(
                &mut preview,
                &ctx,
                canvas,
                vec![Event::PointerMoved(start), button(start, true)],
                false,
            );
            assert!(matches!(
                preview.gesture.as_ref().map(|gesture| &gesture.kind),
                Some(GestureKind::Draw)
            ));
            let end = start + vec2(10.0, 10.0);
            frame(
                &mut preview,
                &ctx,
                canvas,
                vec![Event::PointerMoved(end), button(end, false)],
                false,
            );
            assert_eq!(preview.history.document.annotations.len(), 1);
        }
    }

    fn click(preview: &mut Preview, ctx: &egui::Context, canvas: Canvas, position: Pos2) {
        frame(
            preview,
            ctx,
            canvas,
            vec![Event::PointerMoved(position), button(position, true)],
            false,
        );
        assert!(preview.gesture.is_none());
        frame(preview, ctx, canvas, vec![button(position, false)], false);
        assert!(preview.gesture.is_none());
    }

    #[test]
    fn gear_toggles_compact_settings_and_panel_does_not_start_a_gesture() {
        let ctx = egui::Context::default();
        let mut preview = Preview::new(fs_config::EditorConfig::default());
        let canvas = Canvas::new(Rect::from_min_size(pos2(30.0, 120.0), CANVAS_SIZE * 0.65));
        preview.history.document.selection = Some(canvas_bounds());
        frame(&mut preview, &ctx, canvas, vec![], false);
        let regions = frame(&mut preview, &ctx, canvas, vec![], false);
        assert!(regions.settings.is_none());
        let gear = regions.buttons.last().unwrap().center();
        click(&mut preview, &ctx, canvas, gear);
        assert!(preview.settings_open);
        let regions = frame(&mut preview, &ctx, canvas, vec![], false);
        let panel = regions.settings.unwrap();
        assert!(canvas.rect.contains_rect(panel));
        assert!(panel.width() < 260.0 && panel.height() < 150.0);
        assert!(regions.buttons.iter().all(|rect| !rect.intersects(panel)));
        click(&mut preview, &ctx, canvas, panel.min + vec2(20.0, 12.0));
        assert!(preview.settings_open);
        click(&mut preview, &ctx, canvas, gear);
        assert!(!preview.settings_open);
        assert!(!preview.history.can_undo());
    }

    #[test]
    fn icon_actions_preserve_tool_selection_and_history() {
        let ctx = egui::Context::default();
        let mut preview = Preview::new(fs_config::EditorConfig::default());
        let canvas = Canvas::new(Rect::from_min_size(pos2(30.0, 120.0), CANVAS_SIZE));
        preview.history.document.selection = Some(canvas_bounds());
        frame(&mut preview, &ctx, canvas, vec![], false);
        let regions = frame(&mut preview, &ctx, canvas, vec![], false);
        for (index, action) in Action::ALL.iter().enumerate() {
            if let Action::Tool(tool) = action {
                click(&mut preview, &ctx, canvas, regions.buttons[index].center());
                assert_eq!(preview.tool, *tool);
            }
        }
        preview.tool = Tool::Pencil;
        preview.begin(pos2(300.0, 200.0), canvas.scale);
        let mut gesture = preview.gesture.take().unwrap();
        gesture.update(pos2(330.0, 220.0));
        preview.history.commit(gesture.finish().unwrap());
        for (action, expected_count) in [
            (Action::Undo, 0),
            (Action::Redo, 1),
            (Action::Clear, 0),
            (Action::Undo, 1),
        ] {
            let index = Action::ALL
                .iter()
                .position(|value| *value == action)
                .unwrap();
            click(&mut preview, &ctx, canvas, regions.buttons[index].center());
            assert_eq!(preview.history.document.annotations.len(), expected_count);
        }
        let index = Action::ALL
            .iter()
            .position(|value| *value == Action::Cancel)
            .unwrap();
        click(&mut preview, &ctx, canvas, regions.buttons[index].center());
        assert!(preview.history.document.selection.is_none());
        assert_eq!(preview.history.document.annotations.len(), 1);
        preview.history.undo();
        assert_eq!(preview.history.document.selection, Some(canvas_bounds()));
    }

    #[test]
    fn canvas_drag_commits_local_coordinates_once_and_release_outside_is_clamped() {
        let ctx = egui::Context::default();
        let mut preview = Preview::new(fs_config::EditorConfig::default());
        let canvas = Canvas::new(Rect::from_min_size(pos2(80.0, 140.0), CANVAS_SIZE * 0.8));
        frame(&mut preview, &ctx, canvas, vec![], false);
        frame(&mut preview, &ctx, canvas, vec![], false);
        let start = canvas.screen(pos2(100.0, 300.0));
        frame(
            &mut preview,
            &ctx,
            canvas,
            vec![Event::PointerMoved(start), button(start, true)],
            false,
        );
        assert!(preview.gesture.is_some());
        assert!(!preview.history.can_undo());
        let end = canvas.screen(pos2(1300.0, 900.0));
        frame(
            &mut preview,
            &ctx,
            canvas,
            vec![Event::PointerMoved(end), button(end, false)],
            false,
        );
        assert!(preview.gesture.is_none());
        assert_eq!(
            preview.history.document.selection,
            Some(Rect::from_min_max(pos2(100.0, 300.0), canvas_bounds().max))
        );
        preview.history.undo();
        assert_eq!(preview.history.document, Document::default());
        assert!(!preview.history.can_undo());
    }

    #[test]
    fn drawing_and_resize_preserve_document_coordinates_after_canvas_resize() {
        let mut preview = Preview::new(fs_config::EditorConfig::default());
        preview.history.document.selection =
            Some(Rect::from_min_max(pos2(100.0, 100.0), pos2(900.0, 500.0)));
        for tool in [
            Tool::Pencil,
            Tool::Line,
            Tool::Arrow,
            Tool::Rectangle,
            Tool::Ellipse,
        ] {
            preview.tool = tool;
            preview.begin(pos2(200.0, 200.0), 1.0);
            let mut gesture = preview.gesture.take().unwrap();
            gesture.update(pos2(400.0, 350.0));
            preview.history.commit(gesture.finish().unwrap());
        }
        let original = preview.history.document.clone();
        let resized_canvas =
            Canvas::new(Rect::from_min_size(pos2(200.0, 150.0), CANVAS_SIZE * 0.5));
        for annotation in &original.annotations {
            for point in &annotation.points {
                assert_eq!(resized_canvas.local(resized_canvas.screen(*point)), *point);
            }
        }
        preview.begin(pos2(900.0, 500.0), 0.5);
        let mut gesture = preview.gesture.take().unwrap();
        assert!(matches!(gesture.kind, GestureKind::Resize(_, _)));
        gesture.update(pos2(50.0, 50.0));
        preview.history.commit(gesture.finish().unwrap());
        assert_eq!(
            preview.history.document.selection,
            Some(Rect::from_min_max(pos2(50.0, 50.0), pos2(100.0, 100.0)))
        );
        assert_eq!(preview.history.document.annotations, original.annotations);
        preview.history.undo();
        assert_eq!(preview.history.document, original);
    }
}
