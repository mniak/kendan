use crate::document::{
    Annotation, AnnotationStyle, CANVAS_SIZE, Document, Gesture, GestureKind, Handle, History, Tool,
};
use crate::image_editor::{ImageEditor, RenderRevision, SaveState};
use crate::toolbar::{self, Action, ButtonStyle, ToolbarRegions};
use eframe::egui::{
    self, Align2, Color32, CursorIcon, Event, FontId, Key, Order, Painter, PointerButton, Pos2,
    Rect, Sense, Shape, Stroke, StrokeKind, Vec2, pos2, vec2,
};
use raw_window_handle::HasWindowHandle;
use std::time::{Duration, Instant};

struct TextDraft {
    annotation: Annotation,
    editing: Option<usize>,
    focus: bool,
    rect: Option<Rect>,
}

#[derive(Clone, Copy, PartialEq)]
enum TextCompletion {
    Commit,
    Copy,
}

pub(crate) struct Preview {
    history: History,
    gesture: Option<Gesture>,
    tool: Tool,
    color: Color32,
    thickness: f32,
    blur_size: f32,
    pixelate_size: f32,
    stamp_size: f32,
    next_count: u32,
    counter_revision: u64,
    style: AnnotationStyle,
    selected_object: Option<usize>,
    pin_requested: bool,
    pins: crate::pin::Pins,
    root_hidden: bool,
    hover_counter: crate::effects::EffectCache,
    blur_mode: Tool,
    tool_colors: [Color32; Tool::ALL.len()],
    tool_thicknesses: [f32; Tool::ALL.len()],
    text_size: f32,
    text_draft: Option<TextDraft>,
    ime_composing: bool,
    text_completion: Option<TextCompletion>,
    settings_open: bool,
    ui_color: Color32,
    contrast_ui_color: Color32,
    contrast_opacity: u8,
    show_help: bool,
    image: Option<ImageEditor>,
    save: SaveState,
    status: Option<String>,
    status_started: Option<Instant>,
    reported_image_error: Option<String>,
    reported_effect_error: Option<String>,
    overlay_display: Option<u32>,
    copy_requested: bool,
    effects: crate::effects::EffectCache,
    live_blur: crate::live_blur::LiveBlur,
}

impl Preview {
    pub fn new(config: kendan_config::EditorConfig) -> Self {
        Self {
            history: History::new(config.undo_limit),
            gesture: None,
            tool: Tool::Select,
            color: color32(config.draw_color),
            thickness: config.draw_thickness.clamp(1, 30) as f32,
            blur_size: config.draw_thickness.clamp(1, 30) as f32,
            pixelate_size: 12.0,
            stamp_size: config.draw_circle_counter_size.clamp(1, 100) as f32,
            next_count: 1,
            counter_revision: 0,
            style: AnnotationStyle {
                curved: config.arrow_style == 1,
                reverse: config.reverse_arrow,
                counter_outline: config.draw_circle_counter_outline,
            },
            selected_object: None,
            pin_requested: false,
            pins: crate::pin::Pins::default(),
            root_hidden: false,
            hover_counter: crate::effects::EffectCache::default(),
            blur_mode: Tool::Blur,
            tool_colors: [color32(config.draw_color); Tool::ALL.len()],
            tool_thicknesses: [config.draw_thickness.clamp(1, 30) as f32; Tool::ALL.len()],
            text_size: config.draw_font_size.saturating_add(8).clamp(8, 200) as f32,
            text_draft: None,
            ime_composing: false,
            text_completion: None,
            settings_open: false,
            ui_color: color32(config.ui_color),
            contrast_ui_color: color32(config.contrast_ui_color),
            contrast_opacity: config.contrast_opacity,
            show_help: config.show_help,
            image: None,
            save: SaveState::default(),
            status: None,
            status_started: None,
            reported_image_error: None,
            reported_effect_error: None,
            overlay_display: None,
            copy_requested: false,
            effects: crate::effects::EffectCache::default(),
            live_blur: crate::live_blur::LiveBlur::default(),
        }
    }

    pub fn with_image(image: kendan_render::Image, config: kendan_config::EditorConfig) -> Self {
        let mut editor = Self::new(config);
        editor.image = Some(ImageEditor::new(image));
        editor
    }

    pub fn capture_overlay(
        image: kendan_render::Image,
        config: kendan_config::EditorConfig,
        display_id: u32,
    ) -> Result<Self, String> {
        let mut editor = Self::with_image(image, config);
        editor.overlay_display = Some(display_id);
        if let Some(image) = &mut editor.image {
            image.prepare()?;
        }
        Ok(editor)
    }

    fn set_status(&mut self, status: String) {
        self.status = Some(status);
        self.status_started = Some(Instant::now());
    }

    fn size(&self) -> Vec2 {
        self.image.as_ref().map_or(CANVAS_SIZE, ImageEditor::size)
    }

    fn bounds(&self) -> Rect {
        Rect::from_min_size(Pos2::ZERO, self.size())
    }

    fn request_save(&mut self) {
        if !self.commit_text() {
            return;
        }
        self.save.request(
            self.image.is_some(),
            self.history.document.selection,
            self.gesture.is_some(),
        );
        if self.image.is_none() {
            self.set_status("PNG Save is unavailable in the synthetic preview".into());
        } else if self.history.document.selection.is_none() {
            self.set_status("Select an image region before saving".into());
        }
    }

    fn request_copy(&mut self) {
        if !self.commit_text() {
            return;
        }
        if self.image.is_some()
            && self.history.document.selection.is_some()
            && self.gesture.is_none()
        {
            self.copy_requested = true;
        } else {
            self.set_status("Select a captured image region before copying".into());
        }
    }

    fn copy_requested(&mut self, ctx: &egui::Context) {
        if !std::mem::take(&mut self.copy_requested) {
            return;
        }
        let result = self
            .history
            .document
            .selection
            .ok_or_else(|| "Select a region before copying".to_string())
            .and_then(|selection| {
                self.image
                    .as_ref()
                    .ok_or_else(|| "No captured image".to_string())?
                    .export(selection)
            })
            .and_then(|image| kendan_platform::copy_image(image.width, image.height, &image.rgba));
        match result {
            Ok(()) if self.overlay_display.is_some() => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close)
            }
            Ok(()) => self.set_status("Image copied to clipboard".into()),
            Err(error) => self.set_status(format!("Could not copy image: {error}")),
        }
    }

    fn refresh_image(&mut self, ctx: &egui::Context) {
        let revision = RenderRevision {
            history: self.history.revision,
            gesture: 0,
            update: None,
        };
        if let Some(image) = &mut self.image {
            image.refresh(ctx, revision, &self.history.document.annotations);
        }
    }

    fn save_requested(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if self.save != SaveState::Requested {
            return;
        }
        if self.gesture.is_some() {
            let status = self
                .save
                .finish(Some(Err("Finish drawing before saving".into())));
            self.set_status(status);
            return;
        }
        let Some(image) = &self.image else {
            self.save = SaveState::Idle;
            return;
        };
        let result = self
            .history
            .document
            .selection
            .ok_or_else(|| "Select an image region before saving".into())
            .and_then(|selection| image.export(selection));
        let overlay = self.overlay_display.is_some();
        if overlay && result.is_ok() {
            let lowered = frame
                .window_handle()
                .map_err(|error| error.to_string())
                .and_then(|handle| kendan_platform::set_capture_overlay_level(handle, false));
            if let Err(error) = lowered {
                let status = self.save.finish(Some(Err(error)));
                self.set_status(status);
                return;
            }
        }
        let opened_dialog = result.is_ok();
        let result = match result {
            Err(error) => Some(Err(error)),
            Ok(image) => rfd::FileDialog::new()
                .set_parent(frame)
                .set_title("Save screenshot as PNG")
                .add_filter("PNG image", &["png"])
                .set_file_name("screenshot.png")
                .save_file()
                .map(|path| kendan_render::save_png(&image, &path).map(|()| path)),
        };
        let saved = matches!(result, Some(Ok(_)));
        let status = self.save.finish(result);
        self.set_status(status);
        if overlay && saved {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if overlay && opened_dialog {
            let restored = frame
                .window_handle()
                .map_err(|error| error.to_string())
                .and_then(|handle| kendan_platform::set_capture_overlay_level(handle, true));
            if let Err(error) = restored {
                self.set_status(format!("Could not restore capture overlay: {error}"));
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Canvas {
    rect: Rect,
    scale: f32,
    ratio: Vec2,
}

impl Canvas {
    #[cfg(test)]
    fn new(available: Rect) -> Self {
        Self::fit(available, CANVAS_SIZE)
    }

    fn fit(available: Rect, size: Vec2) -> Self {
        let scale = (available.width() / size.x)
            .min(available.height() / size.y)
            .max(f32::EPSILON);
        Self {
            rect: Rect::from_center_size(available.center(), size * scale),
            scale,
            ratio: Vec2::splat(scale),
        }
    }

    fn overlay(viewport: Rect, image_size: Vec2) -> Self {
        let ratio = viewport.size() / image_size;
        Self {
            rect: viewport,
            scale: ratio.x.min(ratio.y).max(f32::EPSILON),
            ratio,
        }
    }

    fn screen(self, point: Pos2) -> Pos2 {
        self.rect.min + point.to_vec2() * self.ratio
    }

    fn local(self, point: Pos2) -> Pos2 {
        ((point - self.rect.min) / self.ratio).to_pos2()
    }

    fn screen_rect(self, rect: Rect) -> Rect {
        Rect::from_min_max(self.screen(rect.min), self.screen(rect.max))
    }
}

impl Preview {
    fn select_tool(&mut self, tool: Tool) {
        self.selected_object = None;
        self.tool_colors[self.tool as usize] = self.color;
        self.tool_thicknesses[self.tool as usize] = self.thickness;
        self.tool = tool;
        self.color = self.tool_colors[tool as usize];
        self.thickness = self.tool_thicknesses[tool as usize];
        if matches!(tool, Tool::Blur | Tool::Pixelate) {
            self.blur_mode = tool;
        }
    }

    fn annotation_size(&self) -> f32 {
        match self.tool {
            Tool::Blur => self.blur_size,
            Tool::Pixelate => self.pixelate_size,
            Tool::Number => self.stamp_size,
            Tool::Text => self.text_size,
            _ => self.thickness,
        }
    }

    fn adjust_size(&mut self, delta: f32) {
        let (size, min, max) = match self.tool {
            Tool::Select => return,
            Tool::Blur => (&mut self.blur_size, 1.0, 30.0),
            Tool::Pixelate => (&mut self.pixelate_size, 2.0, 64.0),
            Tool::Number => (&mut self.stamp_size, 1.0, 100.0),
            Tool::Text => (&mut self.text_size, 8.0, 200.0),
            _ => (&mut self.thickness, 1.0, 30.0),
        };
        *size = (*size + delta).clamp(min, max);
    }

    fn start_text(&mut self, position: Pos2, editing: Option<usize>) {
        self.ime_composing = false;
        self.select_tool(Tool::Text);
        let annotation = editing
            .map(|index| self.history.document.annotations[index].clone())
            .unwrap_or_else(|| Annotation {
                tool: Tool::Text,
                points: vec![position, position],
                color: self.color,
                thickness: self.text_size,
                number: None,
                text: Some(String::new()),
                style: self.style,
            });
        self.color = annotation.color;
        self.text_size = annotation.thickness;
        self.gesture = None;
        self.text_draft = Some(TextDraft {
            annotation,
            editing,
            focus: true,
            rect: None,
        });
    }

    fn commit_text(&mut self) -> bool {
        let Some(mut draft) = self.text_draft.take() else {
            return true;
        };
        draft.annotation.color = self.color;
        draft.annotation.thickness = self.text_size;
        if !draft.annotation.is_valid() {
            return true;
        }
        if let Err(error) = kendan_render::text_stamp(
            draft.annotation.text.as_deref().unwrap_or_default(),
            draft.annotation.color.to_srgba_unmultiplied(),
            draft.annotation.thickness,
        ) {
            draft.focus = true;
            self.text_draft = Some(draft);
            self.set_status(format!("Could not commit text: {error}"));
            return false;
        }
        let mut next = self.history.document.clone();
        if let Some(index) = draft.editing {
            next.annotations[index] = draft.annotation;
        } else {
            next.annotations.push(draft.annotation);
        }
        self.history.commit(next);
        true
    }

    fn text_at(&self, position: Pos2) -> Option<usize> {
        self.history
            .document
            .annotations
            .iter()
            .enumerate()
            .rev()
            .find_map(|(index, annotation)| {
                if annotation.tool != Tool::Text {
                    return None;
                }
                let start = *annotation.points.first()?;
                let stamp = kendan_render::text_stamp(
                    annotation.text.as_deref().unwrap_or_default(),
                    annotation.color.to_srgba_unmultiplied(),
                    annotation.thickness,
                )
                .ok()?;
                Rect::from_min_size(start, vec2(stamp.width as f32, stamp.height as f32))
                    .expand(3.0)
                    .contains(position)
                    .then_some(index)
            })
    }

    fn show_text_editor(&mut self, ctx: &egui::Context, canvas: Canvas) {
        let completion = self.text_completion.take();
        let Some(draft) = &mut self.text_draft else {
            return;
        };
        draft.annotation.color = self.color;
        draft.annotation.thickness = self.text_size;
        let request_focus = draft.focus;
        draft.focus &= ctx.input(|input| input.pointer.primary_down());
        if request_focus {
            ctx.memory_mut(|memory| memory.request_focus(text_edit_id()));
        }
        let surrender_focus_on = ctx.options(|options| options.input_options.surrender_focus_on);
        if request_focus {
            ctx.options_mut(|options| {
                options.input_options.surrender_focus_on = egui::SurrenderFocusOn::Never
            });
        }
        let result = egui::Area::new(egui::Id::unique("preview_inline_text"))
            .order(Order::Foreground)
            .fixed_pos(canvas.screen(draft.annotation.points[0]))
            .movable(false)
            .constrain(false)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_clip_rect(canvas.rect);
                let font = FontId::monospace((self.text_size * canvas.scale).max(1.0));
                let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, _: f32| {
                    ui.fonts_mut(|fonts| {
                        fonts.layout_no_wrap(text.as_str().to_owned(), font.clone(), self.color)
                    })
                };
                let width = layouter(ui, draft.annotation.text.as_ref().unwrap(), 0.0)
                    .size()
                    .x
                    + font.size;
                let response = ui.add(
                    egui::TextEdit::multiline(draft.annotation.text.get_or_insert_default())
                        .id(text_edit_id())
                        .return_key(egui::KeyboardShortcut::new(
                            egui::Modifiers::SHIFT,
                            Key::Enter,
                        ))
                        .font(font.clone())
                        .layouter(&mut layouter)
                        .text_color(self.color)
                        .frame(egui::Frame::NONE)
                        .background_color(Color32::TRANSPARENT)
                        .margin(Vec2::ZERO)
                        .desired_width(width)
                        .min_size(vec2(1.0, 0.0))
                        .desired_rows(1),
                );
                if request_focus {
                    response.request_focus();
                }
                response.rect
            });
        if request_focus {
            ctx.options_mut(|options| {
                options.input_options.surrender_focus_on = surrender_focus_on
            });
        }
        draft.rect = Some(result.inner);
        if completion == Some(TextCompletion::Copy) {
            self.request_copy();
        } else if completion == Some(TextCompletion::Commit) {
            self.commit_text();
        }
        if completion.is_some() && self.text_draft.is_none() {
            ctx.memory_mut(|memory| memory.surrender_focus(text_edit_id()));
        }
    }

    fn document(&self) -> &Document {
        self.gesture
            .as_ref()
            .map_or(&self.history.document, |gesture| &gesture.document)
    }

    fn cancel_selection(&mut self) {
        self.text_draft = None;
        self.gesture = None;
        self.settings_open = false;
        let mut next = self.history.document.clone();
        next.selection = None;
        self.history.commit(next);
        self.select_tool(Tool::Select);
    }

    fn clear(&mut self) {
        self.text_draft = None;
        self.gesture = None;
        let mut next = self.history.document.clone();
        next.annotations.clear();
        self.history.commit(next);
    }

    fn escape(&mut self, ctx: &egui::Context, popup_open: bool) {
        if popup_open {
            egui::Popup::close_all(ctx);
            return;
        }
        if self.text_draft.take().is_some() {
            ctx.memory_mut(|memory| memory.surrender_focus(text_edit_id()));
            return;
        }
        if self.gesture.take().is_some() {
            return;
        }
        if self.settings_open {
            self.settings_open = false;
        } else if self.overlay_display.is_some() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            self.cancel_selection();
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        self.text_completion = None;
        let ime_event = ctx.input(|input| {
            if !input.focused {
                self.ime_composing = false;
            }
            let mut seen = false;
            for event in &input.events {
                if let Event::Ime(event) = event {
                    seen = true;
                    match event {
                        egui::ImeEvent::Preedit { text, .. } => {
                            self.ime_composing = !text.is_empty()
                        }
                        egui::ImeEvent::Commit(_) => self.ime_composing = false,
                        _ => (),
                    }
                }
            }
            seen
        });
        if self.ime_composing || ime_event {
            return;
        }
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Escape)) {
            self.escape(ctx, egui::Popup::is_any_open(ctx));
            return;
        }
        if !ctx.egui_wants_keyboard_input()
            && !self.text_draft.as_ref().is_some_and(|draft| draft.focus)
            && !egui::Popup::is_any_open(ctx)
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Space))
        {
            self.settings_open = !self.settings_open;
        }
        if self.text_draft.is_some() {
            if !egui::Popup::is_any_open(ctx)
                && ctx.memory(|memory| memory.focused().is_none_or(|id| id == text_edit_id()))
            {
                if ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, Key::Enter)) {
                    self.text_completion = Some(TextCompletion::Commit);
                } else if consume_plain_enter(ctx) {
                    self.text_completion = Some(TextCompletion::Copy);
                } else if ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, Key::S))
                {
                    self.request_save();
                    ctx.memory_mut(|memory| memory.surrender_focus(text_edit_id()));
                }
            }
            return;
        }
        if ctx.egui_wants_keyboard_input() || egui::Popup::is_any_open(ctx) {
            return;
        }
        if consume_plain_enter(ctx) {
            self.request_copy();
        }
        ctx.input_mut(|input| {
            if input.consume_key(egui::Modifiers::COMMAND, Key::C) {
                self.request_copy();
            }
            if input.consume_key(egui::Modifiers::COMMAND, Key::S) {
                self.request_save();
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
                (Key::M, Tool::Marker),
                (Key::I, Tool::Invert),
                (Key::C, Tool::Ellipse),
                (Key::B, self.blur_mode),
                (Key::N, Tool::Number),
                (Key::T, Tool::Text),
            ] {
                if input.consume_key(egui::Modifiers::NONE, key)
                    && (!matches!(
                        tool,
                        Tool::Blur | Tool::Pixelate | Tool::Marker | Tool::Invert
                    ) || self.image.is_some())
                {
                    self.select_tool(tool);
                }
            }
            if input.consume_key(egui::Modifiers::NONE, Key::OpenBracket) {
                self.adjust_size(-1.0);
            }
            if input.consume_key(egui::Modifiers::NONE, Key::CloseBracket) {
                self.adjust_size(1.0);
            }
        });
    }

    fn toolbar(&mut self, ctx: &egui::Context, canvas: Canvas) -> ToolbarRegions {
        let selection = self.document().selection;
        if self.gesture.is_some() {
            return ToolbarRegions::default();
        }
        let mut toolbar_canvas = canvas.rect;
        if self.settings_open && canvas.rect.width() > 280.0 {
            toolbar_canvas.min.x = toolbar::settings_rect(canvas.rect).right();
        }
        let mut regions = ToolbarRegions {
            buttons: selection.map_or_else(Vec::new, |selection| {
                toolbar::button_layout(
                    canvas.screen_rect(selection),
                    toolbar_canvas,
                    Action::ALL.len(),
                )
            }),
            settings: None,
        };
        let mut clicked = None;
        for (index, (&action, &rect)) in Action::ALL.iter().zip(&regions.buttons).enumerate() {
            let enabled = match action {
                Action::Undo => self.history.can_undo(),
                Action::Redo => self.history.can_redo(),
                Action::Clear => !self.history.document.annotations.is_empty(),
                Action::Save => self.image.is_some() && self.save == SaveState::Idle,
                Action::Copy => self.image.is_some() && !self.copy_requested,
                Action::Pin => self.image.is_some(),
                Action::Tool(Tool::Blur | Tool::Marker | Tool::Invert) => self.image.is_some(),
                _ => true,
            };
            let selected = match action {
                Action::Tool(Tool::Blur) => matches!(self.tool, Tool::Blur | Tool::Pixelate),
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
        if clicked.is_some_and(|action| !matches!(action, Action::Settings | Action::Cancel)) {
            if self.commit_text() {
                ctx.memory_mut(|memory| memory.surrender_focus(text_edit_id()));
            } else {
                clicked = None;
            }
        }
        match clicked {
            Some(Action::Tool(Tool::Blur)) => self.select_tool(self.blur_mode),
            Some(Action::Tool(tool)) => self.select_tool(tool),
            Some(Action::Undo) => self.history.undo(),
            Some(Action::Redo) => self.history.redo(),
            Some(Action::Clear) => self.clear(),
            Some(Action::Cancel) if self.overlay_display.is_some() => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Some(Action::Cancel) => self.cancel_selection(),
            Some(Action::Settings) => self.settings_open = !self.settings_open,
            Some(Action::Save) => self.request_save(),
            Some(Action::Copy) => self.request_copy(),
            Some(Action::Pin) => self.pin_requested = true,
            None => (),
        }
        if self.settings_open {
            let rect = toolbar::settings_rect(canvas.rect);
            egui::Area::new(egui::Id::unique("preview_tool_settings"))
                .order(Order::Foreground)
                .fixed_pos(rect.min)
                .default_size(rect.size())
                .movable(false)
                .constrain(false)
                .fade_in(false)
                .show(ctx, |ui| {
                    ui.set_min_size(rect.size());
                    ui.set_max_size(rect.size());
                    ui.set_clip_rect(rect);
                    ui.set_visuals(egui::Visuals::dark());
                    ui.visuals_mut().override_text_color = Some(Color32::from_rgb(225, 228, 233));
                    ui.visuals_mut().selection.bg_fill = Color32::from_rgb(57, 67, 82);
                    ui.visuals_mut().selection.stroke = Stroke::new(1.0, Color32::WHITE);
                    ui.spacing_mut().item_spacing = vec2(8.0, 10.0);
                    ui.spacing_mut().button_padding = vec2(10.0, 7.0);
                    ui.painter()
                        .rect_filled(rect, 0.0, Color32::from_rgb(27, 29, 34));
                    ui.painter().line_segment(
                        [rect.right_top(), rect.right_bottom()],
                        Stroke::new(1.0, Color32::from_rgb(63, 67, 76)),
                    );
                    egui::Frame::NONE.inner_margin(16.0).show(ui, |ui| {
                        ui.set_width((rect.width() - 32.0).max(0.0));
                        egui::ScrollArea::vertical()
                            .max_height((rect.height() - 32.0).max(0.0))
                            .auto_shrink([false, false])
                            .show(ui, |ui| self.tool_settings(ui));
                    });
                });
            regions.settings = Some(rect);
        }
        regions
    }

    fn tool_settings(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("TOOL SETTINGS")
                    .size(10.0)
                    .color(Color32::GRAY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(egui::Button::new("×").frame(false))
                    .on_hover_text("Close tool settings (Space)")
                    .clicked()
                {
                    self.settings_open = false;
                }
            });
        });
        let (name, shortcut) = match self.tool {
            Tool::Select => ("Select / move", "V"),
            Tool::Pencil => ("Pencil", "P"),
            Tool::Line => ("Line", "D"),
            Tool::Arrow => ("Arrow", "A"),
            Tool::Rectangle => ("Rectangle", "R"),
            Tool::FilledRectangle => ("Filled rectangle", ""),
            Tool::Marker => ("Marker", "M"),
            Tool::Invert => ("Invert", "I"),
            Tool::Ellipse => ("Ellipse", "C"),
            Tool::Blur => ("Gaussian blur", "B"),
            Tool::Pixelate => ("Pixelate", "B"),
            Tool::Number => ("Number stamp", "N"),
            Tool::Text => ("Text", "T"),
        };
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(name).size(19.0).strong());
            egui::Frame::NONE
                .fill(Color32::from_rgb(48, 52, 61))
                .corner_radius(5)
                .inner_margin(5.0)
                .show(ui, |ui| {
                    ui.label(egui::RichText::new(shortcut).monospace().size(11.0));
                });
        });
        ui.add_space(4.0);
        ui.separator();
        if self.tool == Tool::Select {
            ui.label(
                "Drag to select a region. Drag inside it to move, or drag its handles to resize.",
            );
        } else if matches!(self.tool, Tool::Blur | Tool::Pixelate) {
            settings_section(ui, "Effect");
            let mut mode = self.blur_mode;
            ui.horizontal(|ui| {
                ui.selectable_value(&mut mode, Tool::Blur, "Gaussian");
                ui.selectable_value(&mut mode, Tool::Pixelate, "Pixelate");
            });
            if mode != self.tool {
                self.select_tool(mode);
            }
            if mode == Tool::Blur {
                settings_size(ui, "Radius", &mut self.blur_size, 1.0..=30.0);
            } else {
                settings_size(ui, "Block size", &mut self.pixelate_size, 2.0..=64.0);
            }
            ui.small("Drag across the image to apply the effect.");
        } else {
            if self.tool == Tool::Number {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::hover());
                    ui.painter().circle_filled(rect.center(), 22.0, self.color);
                    let next = Some(self.next_count);
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        next.map_or_else(|| "–".into(), |number| number.to_string()),
                        FontId::monospace(20.0),
                        contrast_text(self.color),
                    );
                    ui.vertical(|ui| {
                        ui.strong("Next number");
                        ui.small(next.map_or_else(
                            || "Sequence complete".into(),
                            |number| format!("Current: {number}"),
                        ));
                    });
                });
                ui.label("Click to place 1, 2, 3…");
                ui.small(
                    "Drag from the bubble to add a pointer. Ctrl+wheel changes the next number.",
                );
                ui.add(
                    egui::DragValue::new(&mut self.next_count)
                        .range(1..=999)
                        .prefix("Next: "),
                );
                ui.checkbox(&mut self.style.counter_outline, "Counter outline");
                if let Some(index) = self.selected_object {
                    let mut number = self.history.document.annotations[index].number.unwrap_or(1);
                    if ui
                        .add(
                            egui::DragValue::new(&mut number)
                                .range(1..=999)
                                .prefix("Selected: "),
                        )
                        .changed()
                    {
                        let mut next = self.history.document.clone();
                        next.annotations[index].number = Some(number);
                        self.history.commit(next);
                    }
                }
            }
            if self.tool == Tool::Arrow {
                settings_section(ui, "Arrow style");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.style.curved, false, "Default");
                    ui.selectable_value(&mut self.style.curved, true, "Curved");
                });
                ui.checkbox(&mut self.style.reverse, "Reverse arrow");
                ui.small("Ctrl while dragging snaps to 45° directions.");
            }
            settings_section(ui, "Colour");
            ui.horizontal_wrapped(|ui| {
                for (label, color) in [
                    ("Red", Color32::from_rgb(239, 68, 68)),
                    ("Amber", Color32::from_rgb(245, 179, 52)),
                    ("Green", Color32::from_rgb(68, 196, 132)),
                    ("Blue", Color32::from_rgb(75, 145, 245)),
                    ("Violet", Color32::from_rgb(174, 113, 240)),
                    ("White", Color32::WHITE),
                    ("Black", Color32::BLACK),
                ] {
                    let (rect, response) = ui.allocate_exact_size(vec2(22.0, 26.0), Sense::click());
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::Role::Button,
                            true,
                            self.color == color,
                            label,
                        )
                    });
                    ui.painter().circle_filled(rect.center(), 9.0, color);
                    if self.color == color || response.hovered() || response.has_focus() {
                        ui.painter().circle_stroke(
                            rect.center(),
                            11.0,
                            Stroke::new(1.5, Color32::WHITE),
                        );
                    }
                    if response.on_hover_text(label).clicked() {
                        self.color = color;
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.color_edit_button_srgba(&mut self.color);
                ui.small("Custom colour");
            });
            match self.tool {
                Tool::Number => settings_size(ui, "Size", &mut self.stamp_size, 1.0..=100.0),
                Tool::Text => settings_size(ui, "Font size", &mut self.text_size, 8.0..=200.0),
                _ => settings_size(ui, "Stroke", &mut self.thickness, 1.0..=30.0),
            }
        }
        ui.add_space(16.0);
        ui.separator();
        ui.small("Enter  Copy selection");
        ui.small("[ / ]  Adjust size · Space  Settings");
        if self.tool == Tool::Text {
            ui.small("Shift+Enter  New line");
            ui.small("Ctrl/Cmd+Enter  Finish text");
        }
        ui.small("Esc  Dismiss / cancel");
        if let Some(index) = self.selected_object {
            let mut next = self.history.document.clone();
            if let Some(annotation) = next.annotations.get_mut(index) {
                annotation.color = self.color;
                annotation.thickness = self.annotation_size();
                annotation.style = self.style;
            }
            self.history.commit(next);
            if ui.button("Delete selected object").clicked() {
                let mut next = self.history.document.clone();
                next.annotations.remove(index);
                self.history.commit(next);
                self.selected_object = None;
            }
        }
    }

    fn handle_at(&self, position: Pos2, scale: f32) -> Option<Handle> {
        let rect = self.document().selection?;
        Handle::ALL
            .into_iter()
            .find(|handle| handle.position(rect).distance(position) <= 8.0 / scale)
    }

    fn begin(&mut self, position: Pos2, scale: f32) {
        let position = self.bounds().clamp(position);
        if self.text_draft.is_some() {
            return;
        }
        if self.tool == Tool::Text
            && self
                .history
                .document
                .selection
                .is_some_and(|rect| rect.contains(position))
        {
            self.start_text(position, None);
            return;
        }
        let mut document = self.history.document.clone();
        let object = self.object_at(position, scale);
        let kind = if let Some((index, end)) = object {
            let annotation = &document.annotations[index];
            let tool = annotation.tool;
            let color = annotation.color;
            let size = annotation.thickness;
            let style = annotation.style;
            self.select_tool(tool);
            self.selected_object = Some(index);
            self.color = color;
            self.style = style;
            if tool == Tool::Number {
                self.stamp_size = size;
            } else {
                self.thickness = size;
            }
            if let Some(end) = end {
                GestureKind::ObjectEnd(index, end)
            } else {
                GestureKind::ObjectMove(index, annotation.points.clone())
            }
        } else if let (Some(rect), Some(handle)) =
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
            self.selected_object = None;
            document.annotations.push(Annotation {
                tool: self.tool,
                points: if self.tool == Tool::Pencil {
                    vec![position]
                } else {
                    vec![position, position]
                },
                color: self.color,
                thickness: self.annotation_size(),
                number: if self.tool == Tool::Number {
                    Some(self.next_count)
                } else {
                    None
                },
                text: None,
                style: self.style,
            });
            GestureKind::Draw
        } else {
            return;
        };
        self.gesture = Some(Gesture {
            bounds: self.bounds(),
            revision: 0,
            start: position,
            kind,
            document,
        });
    }

    fn object_at(&self, position: Pos2, scale: f32) -> Option<(usize, Option<usize>)> {
        self.history
            .document
            .annotations
            .iter()
            .enumerate()
            .rev()
            .find_map(|(index, annotation)| {
                if !matches!(annotation.tool, Tool::Number | Tool::Arrow)
                    || annotation.points.len() < 2
                {
                    return None;
                }
                if self.tool != Tool::Select && self.selected_object != Some(index) {
                    return None;
                }
                let start = annotation.points[0];
                let end = annotation.points[1];
                if (annotation.tool == Tool::Arrow
                    || start.distance(end) > annotation.thickness + 15.0)
                    && end.distance(position) <= 8.0 / scale
                {
                    return Some((index, Some(1)));
                }
                if annotation.tool == Tool::Arrow && start.distance(position) <= 8.0 / scale {
                    return Some((index, Some(0)));
                }
                let hit = if annotation.tool == Tool::Number {
                    start.distance(position) <= annotation.thickness + 17.0
                } else {
                    let direction = end - start;
                    let t = ((position - start).dot(direction) / direction.length_sq().max(0.001))
                        .clamp(0.0, 1.0);
                    (start + direction * t).distance(position)
                        <= (annotation.thickness / 2.0).max(6.0 / scale)
                };
                hit.then_some((index, None))
            })
    }

    fn sync_counter(&mut self) {
        if self.counter_revision != self.history.revision {
            self.next_count = self.history.document.next_number().unwrap_or(999);
            self.counter_revision = self.history.revision;
        }
        if self
            .selected_object
            .is_some_and(|index| index >= self.history.document.annotations.len())
        {
            self.selected_object = None;
        }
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
                    if let Some(draft) = &self.text_draft {
                        if !popup_open
                            && !toolbar.contains(pos)
                            && !draft.rect.is_some_and(|rect| rect.contains(pos))
                        {
                            self.commit_text();
                            ctx.memory_mut(|memory| memory.surrender_focus(text_edit_id()));
                        }
                        continue;
                    }
                    if self.gesture.is_none()
                        && !popup_open
                        && canvas.rect.contains(pos)
                        && !toolbar.contains(pos)
                        && ctx.layer_id_at(pos) == Some(ui.layer_id())
                    {
                        let local = canvas.local(pos);
                        if self.tool == Tool::Text
                            && let Some(index) = self.text_at(local)
                        {
                            self.start_text(local, Some(index));
                        } else {
                            self.begin(local, canvas.scale);
                        }
                    }
                }
                Event::PointerMoved(pos) => {
                    if let Some(gesture) = &mut self.gesture {
                        update_gesture(
                            gesture,
                            canvas.local(pos),
                            ctx.input(|input| input.modifiers.ctrl),
                        );
                    }
                }
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    ..
                } => {
                    if self.text_draft.is_none()
                        && ctx.input(|input| {
                            input.pointer.button_double_clicked(PointerButton::Primary)
                        })
                        && !toolbar.contains(pos)
                        && !popup_open
                        && ctx.layer_id_at(pos) == Some(ui.layer_id())
                        && let Some(index) = self.text_at(canvas.local(pos))
                    {
                        self.gesture = None;
                        self.start_text(canvas.local(pos), Some(index));
                        continue;
                    }
                    if let Some(mut gesture) = self.gesture.take() {
                        update_gesture(
                            &mut gesture,
                            canvas.local(pos),
                            ctx.input(|input| input.modifiers.ctrl),
                        );
                        let count = matches!(gesture.kind, GestureKind::Draw)
                            .then(|| {
                                gesture
                                    .document
                                    .annotations
                                    .last()
                                    .and_then(|annotation| annotation.number)
                            })
                            .flatten();
                        if let Some(document) = gesture.finish() {
                            self.history.commit(document);
                            if let Some(count) = count {
                                self.next_count = (count + 1).min(999);
                                self.counter_revision = self.history.revision;
                            }
                        }
                    }
                }
                Event::MouseWheel {
                    delta, modifiers, ..
                } if self.tool == Tool::Number
                    && modifiers.ctrl
                    && !popup_open
                    && self.gesture.is_none()
                    && ctx
                        .pointer_hover_pos()
                        .is_some_and(|pos| canvas.rect.contains(pos) && !toolbar.contains(pos)) =>
                {
                    self.next_count =
                        (self.next_count as i32 + delta.y.signum() as i32).clamp(1, 999) as u32;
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
        let document = self.document();
        if let Some(image) = &self.image {
            for tile in image.tiles() {
                painter.image(
                    tile.texture.id(),
                    canvas.screen_rect(tile.rect),
                    tile.uv,
                    Color32::WHITE,
                );
            }
        } else {
            paint_background(painter, canvas);
        }
        for (index, annotation) in document.annotations.iter().enumerate() {
            if self.text_draft.as_ref().and_then(|draft| draft.editing) == Some(index) {
                continue;
            }
            if !self
                .effects
                .paint(painter, index, canvas.rect.min, canvas.ratio)
            {
                paint_annotation(painter, canvas, annotation);
            }
        }
        self.live_blur.paint(painter, canvas.rect.min, canvas.ratio);
        if let Some(annotation) = self
            .selected_object
            .and_then(|index| document.annotations.get(index))
        {
            for (index, point) in annotation.points.iter().enumerate() {
                if annotation.tool == Tool::Number
                    && (index == 0
                        || annotation.points[0].distance(*point) <= annotation.thickness + 15.0)
                {
                    continue;
                }
                painter.circle_filled(canvas.screen(*point), 5.0, Color32::WHITE);
                painter.circle_stroke(canvas.screen(*point), 5.0, Stroke::new(1.5, self.ui_color));
            }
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
            if self.overlay_display.is_none() {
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
            }
        } else {
            painter.rect_filled(canvas.rect, 0.0, dim);
            if self.overlay_display.is_none() {
                painter.text(
                    canvas.rect.center(),
                    Align2::CENTER_CENTER,
                    if self.image.is_some() {
                        "Drag to select an image region"
                    } else {
                        "Drag to select a region of this synthetic canvas"
                    },
                    FontId::proportional(21.0),
                    Color32::WHITE,
                );
            }
        }
    }
}

impl eframe::App for Preview {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if self.root_hidden {
            self.pins.show(ui.ctx());
            if self.pins.is_empty() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
            return;
        }
        if ui.ctx().input(|input| input.viewport().close_requested()) && !self.pins.is_empty() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Visible(false));
            self.root_hidden = true;
        }
        self.show(ui);
        if std::mem::take(&mut self.pin_requested) {
            let result = self
                .history
                .document
                .selection
                .ok_or_else(|| "Select an image region before pinning".to_string())
                .and_then(|selection| {
                    self.image
                        .as_ref()
                        .ok_or_else(|| "No captured image".to_string())?
                        .export(selection)
                });
            match result {
                Ok(image) => {
                    let scale = if self.overlay_display.is_some() {
                        ui.ctx().viewport_rect().width() / self.size().x
                    } else {
                        1.0
                    };
                    let position = ui
                        .ctx()
                        .input(|input| input.viewport().outer_rect.map(|rect| rect.min))
                        .map(|origin| {
                            origin + self.history.document.selection.unwrap().min.to_vec2() * scale
                        });
                    self.pins.add(image, scale, position);
                    if self.overlay_display.is_some() {
                        self.root_hidden = true;
                        ui.ctx()
                            .send_viewport_cmd(egui::ViewportCommand::Visible(false));
                    }
                }
                Err(error) => self.set_status(error),
            }
        }
        self.pins.show(ui.ctx());
        self.copy_requested(ui.ctx());
        if self.save == SaveState::Requested {
            self.save_requested(ui.ctx(), frame);
            ui.ctx().request_repaint();
        }
    }
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }
}

impl Preview {
    fn show(&mut self, ui: &mut egui::Ui) {
        self.shortcuts(ui.ctx());
        self.sync_counter();
        if self.overlay_display.is_some() {
            let canvas = Canvas::overlay(ui.ctx().viewport_rect(), self.size());
            self.show_canvas(ui, canvas);
            self.show_status(ui.ctx());
            return;
        }
        egui::Frame::central_panel(ui.style()).show(ui, |ui| {
            if self.image.is_some() {
                ui.heading("Image editor");
                ui.label("Select a region, annotate, then Enter to copy · Ctrl/Cmd+S to save");
            } else {
                ui.heading("Synthetic editor preview");
                ui.label("Generated artwork only · PNG Save is disabled");
            }
            if let Some(error) = self.image.as_ref().and_then(ImageEditor::error) {
                ui.colored_label(Color32::LIGHT_RED, format!("Could not render image: {error}"));
            }
            if let Some(status) = &self.status {
                ui.label(status);
            }
            ui.checkbox(&mut self.show_help, "Show shortcut help");
            if self.show_help {
                ui.label("V: select / move · P/D/A/R/C: draw · B: blur · N: number · T: text · [ / ]: size · Space: tool settings");
                ui.label("Enter: copy · Text: Shift+Enter for newline · Ctrl/Cmd+Enter to finish · Esc to cancel · double-click to edit");
                ui.label("Ctrl/Cmd+Z: undo · Ctrl/Cmd+Shift+Z: redo · Esc: cancel gesture, then selection");
            }
            ui.separator();
            let available = ui.available_rect_before_wrap();
            let canvas = Canvas::fit(available.shrink(4.0), self.size());
            ui.allocate_rect(available, Sense::hover());
            self.show_canvas(ui, canvas);
        });
    }

    fn show_canvas(&mut self, ui: &mut egui::Ui, canvas: Canvas) {
        self.sync_counter();
        let popup_was_open = egui::Popup::is_any_open(ui.ctx());
        let toolbar = self.toolbar(ui.ctx(), canvas);
        let had_draft = self.text_draft.is_some();
        self.show_text_editor(ui.ctx(), canvas);
        let popup_open = popup_was_open || egui::Popup::is_any_open(ui.ctx());
        self.pointer_input(ui, canvas, &toolbar, popup_open);
        if !had_draft && self.text_draft.is_some() {
            self.show_text_editor(ui.ctx(), canvas);
        }
        self.refresh_image(ui.ctx());
        let annotations = self
            .gesture
            .as_ref()
            .map_or(&self.history.document.annotations, |gesture| {
                &gesture.document.annotations
            });
        let effect_annotations = if self.gesture.as_ref().is_some_and(|gesture| {
            matches!(gesture.kind, GestureKind::Draw)
                && gesture
                    .document
                    .annotations
                    .last()
                    .is_some_and(|annotation| {
                        matches!(annotation.tool, Tool::Blur | Tool::Pixelate)
                    })
        }) {
            &annotations[..annotations.len() - 1]
        } else {
            annotations.as_slice()
        };
        self.effects.refresh(
            ui.ctx(),
            self.image.as_ref().map(ImageEditor::base),
            effect_annotations,
        );
        self.live_blur.update(
            ui.ctx(),
            self.image.as_ref().map(ImageEditor::base),
            &self.history.document.annotations,
            self.gesture
                .as_ref()
                .filter(|gesture| matches!(gesture.kind, GestureKind::Draw))
                .and_then(|gesture| gesture.document.annotations.last())
                .filter(|annotation| matches!(annotation.tool, Tool::Blur | Tool::Pixelate)),
        );
        let error = self
            .effects
            .error()
            .or_else(|| self.live_blur.error())
            .map(str::to_owned);
        if self.reported_effect_error != error {
            if let Some(error) = &error {
                self.set_status(error.clone());
            }
            self.reported_effect_error = error;
        }
        self.paint(&ui.painter().with_clip_rect(canvas.rect), canvas);
        let hover = ui.ctx().pointer_hover_pos().filter(|pos| {
            self.tool == Tool::Number
                && self.gesture.is_none()
                && self.selected_object.is_none()
                && !popup_open
                && !toolbar.contains(*pos)
                && self
                    .document()
                    .selection
                    .is_some_and(|selection| canvas.screen_rect(selection).contains(*pos))
        });
        if let Some(pos) = hover {
            let annotation = Annotation {
                tool: Tool::Number,
                points: vec![Pos2::ZERO; 2],
                color: self.color,
                thickness: self.stamp_size,
                number: Some(self.next_count),
                text: None,
                style: self.style,
            };
            self.hover_counter.refresh(ui.ctx(), None, &[annotation]);
            let mut painter = ui.painter().with_clip_rect(canvas.rect);
            painter.set_opacity(0.35);
            self.hover_counter.paint(&painter, 0, pos, canvas.ratio);
        }
    }

    fn show_status(&mut self, ctx: &egui::Context) {
        let error = self
            .image
            .as_ref()
            .and_then(ImageEditor::error)
            .map(str::to_owned);
        if self.reported_image_error != error {
            if let Some(error) = &error {
                self.set_status(format!("Could not render image: {error}"));
            }
            self.reported_image_error = error;
        }
        let lifetime = Duration::from_secs(5);
        if self
            .status_started
            .is_some_and(|start| start.elapsed() >= lifetime)
        {
            self.status = None;
            self.status_started = None;
        }
        if let Some(status) = &self.status {
            egui::Area::new(egui::Id::unique("capture_status"))
                .order(Order::Foreground)
                .anchor(Align2::CENTER_TOP, vec2(0.0, 16.0))
                .interactable(false)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.label(status);
                    });
                });
            if let Some(start) = self.status_started {
                ctx.request_repaint_after(lifetime.saturating_sub(start.elapsed()));
            }
        }
    }
}

fn text_edit_id() -> egui::Id {
    egui::Id::unique("preview_text_edit")
}

fn update_gesture(gesture: &mut Gesture, mut position: Pos2, snap: bool) {
    let anchor = match gesture.kind {
        GestureKind::Draw => gesture
            .document
            .annotations
            .last()
            .filter(|annotation| matches!(annotation.tool, Tool::Arrow | Tool::Line | Tool::Marker))
            .map(|annotation| annotation.points[0]),
        GestureKind::ObjectEnd(index, end) => (gesture.document.annotations[index].tool
            == Tool::Arrow)
            .then(|| gesture.document.annotations[index].points[1 - end]),
        _ => None,
    };
    if snap && let Some(anchor) = anchor {
        let delta = position - anchor;
        let angle =
            (delta.angle() / std::f32::consts::FRAC_PI_4).round() * std::f32::consts::FRAC_PI_4;
        let direction = Vec2::angled(angle);
        position = anchor + direction * delta.dot(direction);
    }
    gesture.update(position);
}

fn consume_plain_enter(ctx: &egui::Context) -> bool {
    ctx.input_mut(|input| {
        let mut pressed = false;
        input.events.retain(|event| {
            if let Event::Key {
                key: Key::Enter,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
                && modifiers.is_none()
            {
                pressed |= !repeat;
                false
            } else {
                true
            }
        });
        pressed
    })
}

fn settings_section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(6.0);
    ui.label(egui::RichText::new(title).size(12.0).strong());
}

fn settings_size(
    ui: &mut egui::Ui,
    title: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
) {
    settings_section(ui, title);
    ui.spacing_mut().slider_width = (ui.available_width() - 68.0).max(24.0);
    ui.add(egui::Slider::new(value, range).suffix(" px").integer());
}

fn color32(color: kendan_config::Color) -> Color32 {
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
        "KENDAN / RUST",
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
        Tool::FilledRectangle => {
            painter.rect_filled(rect, 0.0, annotation.color);
        }
        Tool::Marker => {
            painter.line_segment([start, end], stroke);
        }
        Tool::Invert => {
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(1.0, Color32::WHITE),
                StrokeKind::Inside,
            );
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
        Tool::Blur | Tool::Pixelate => {
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(1.5, Color32::WHITE),
                StrokeKind::Inside,
            );
        }
        Tool::Number => {
            let radius = (12.0 + annotation.thickness) * canvas.scale;
            painter.circle_filled(start, radius, annotation.color);
            painter.text(
                start,
                Align2::CENTER_CENTER,
                annotation.number.unwrap_or(1).to_string(),
                FontId::monospace(radius),
                contrast_text(annotation.color),
            );
        }
        Tool::Text => {
            painter.text(
                start,
                Align2::LEFT_TOP,
                annotation.text.as_deref().unwrap_or_default(),
                FontId::monospace(annotation.thickness * canvas.scale),
                annotation.color,
            );
        }
        Tool::Select => (),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::canvas_bounds;

    fn key(key: Key, modifiers: egui::Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn text_frame(
        editor: &mut Preview,
        ctx: &egui::Context,
        events: Vec<Event>,
    ) -> egui::FullOutput {
        egui_extras::install_image_loaders(ctx);
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(canvas_bounds()),
                events,
                ..Default::default()
            },
            |ui| {
                editor.shortcuts(ctx);
                editor.show_canvas(ui, Canvas::overlay(canvas_bounds(), editor.size()));
            },
        )
    }

    fn text_editor() -> Preview {
        let mut editor = Preview::new(kendan_config::EditorConfig::default());
        editor.history.document.selection = Some(editor.bounds());
        editor.tool = Tool::Text;
        editor
    }

    #[test]
    fn enter_requests_the_same_copy_as_the_button_with_or_without_selection() {
        for captured in [false, true] {
            for selected in [false, true] {
                let ctx = egui::Context::default();
                let mut editor = if captured {
                    overlay_editor()
                } else {
                    text_editor()
                };
                editor.history.document.selection = selected.then(|| editor.bounds());
                editor.tool = Tool::Select;
                editor.settings_open = true;
                text_frame(&mut editor, &ctx, vec![]).textures_delta.clear();
                let before = editor.history.document.clone();
                text_frame(
                    &mut editor,
                    &ctx,
                    vec![key(Key::Enter, egui::Modifiers::NONE)],
                )
                .textures_delta
                .clear();
                let keyboard = (editor.copy_requested, editor.status.clone());
                assert_eq!(editor.copy_requested, captured && selected);
                assert_eq!(editor.history.document, before);
                editor.copy_requested = false;
                editor.status = None;
                editor.request_copy();
                assert_eq!((editor.copy_requested, editor.status.clone()), keyboard);
            }
        }
    }

    #[test]
    fn enter_commits_latest_text_before_requesting_copy_and_command_enter_only_commits() {
        for modifiers in [egui::Modifiers::NONE, egui::Modifiers::COMMAND] {
            let ctx = egui::Context::default();
            let mut editor = overlay_editor();
            editor.history.document.selection = Some(editor.bounds());
            editor.start_text(pos2(2.0, 2.0), None);
            text_frame(&mut editor, &ctx, vec![]).textures_delta.clear();
            text_frame(
                &mut editor,
                &ctx,
                vec![
                    Event::Text("Latest text".into()),
                    key(Key::Enter, modifiers),
                ],
            )
            .textures_delta
            .clear();
            assert!(editor.text_draft.is_none());
            assert_eq!(
                editor.history.document.annotations[0].text.as_deref(),
                Some("Latest text")
            );
            assert_eq!(editor.copy_requested, modifiers.is_none());
            assert!(!ctx.memory(|memory| memory.has_focus(text_edit_id())));
            editor.history.undo();
            assert!(editor.history.document.annotations.is_empty());
        }
    }

    #[test]
    fn enter_leaves_ime_candidates_to_the_text_editor_until_composition_finishes() {
        let ctx = egui::Context::default();
        let mut editor = overlay_editor();
        editor.history.document.selection = Some(editor.bounds());
        editor.start_text(pos2(2.0, 2.0), None);
        text_frame(&mut editor, &ctx, vec![]).textures_delta.clear();
        text_frame(
            &mut editor,
            &ctx,
            vec![Event::Ime(egui::ImeEvent::Preedit {
                text: "に".into(),
                active_range_chars: None,
            })],
        )
        .textures_delta
        .clear();
        text_frame(
            &mut editor,
            &ctx,
            vec![key(Key::Enter, egui::Modifiers::NONE)],
        )
        .textures_delta
        .clear();
        assert!(editor.text_draft.is_some());
        assert!(!editor.copy_requested);
        text_frame(
            &mut editor,
            &ctx,
            vec![
                Event::Ime(egui::ImeEvent::Commit("日".into())),
                key(Key::Enter, egui::Modifiers::NONE),
            ],
        )
        .textures_delta
        .clear();
        assert!(editor.text_draft.is_some());
        assert!(!editor.copy_requested);
        let mut release = key(Key::Enter, egui::Modifiers::NONE);
        if let Event::Key { pressed, .. } = &mut release {
            *pressed = false;
        }
        text_frame(&mut editor, &ctx, vec![release])
            .textures_delta
            .clear();
        text_frame(
            &mut editor,
            &ctx,
            vec![key(Key::Enter, egui::Modifiers::NONE)],
        )
        .textures_delta
        .clear();
        assert!(editor.copy_requested);
        assert_eq!(
            editor.history.document.annotations[0].text.as_deref(),
            Some("日")
        );
    }

    #[test]
    fn enter_finishes_numeric_input_without_copying_or_committing_text_draft() {
        for draft in [false, true] {
            let ctx = egui::Context::default();
            let mut editor = overlay_editor();
            editor.history.document.selection = Some(editor.bounds());
            if draft {
                editor.start_text(pos2(2.0, 2.0), None);
                text_frame(&mut editor, &ctx, vec![]).textures_delta.clear();
            }
            let mut value = 12.0;
            for pass in 0..3 {
                let events = if pass == 2 {
                    vec![key(Key::Enter, egui::Modifiers::NONE)]
                } else {
                    vec![]
                };
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        editor.shortcuts(&ctx);
                        let response = ui.add(egui::DragValue::new(&mut value));
                        if pass == 0 {
                            response.request_focus();
                        }
                        editor.show_text_editor(
                            &ctx,
                            Canvas::overlay(canvas_bounds(), editor.size()),
                        );
                    },
                );
                output.textures_delta.clear();
            }
            assert!(!editor.copy_requested);
            assert_eq!(editor.text_draft.is_some(), draft);
            assert_eq!(value, 12.0);
        }
    }

    #[test]
    fn enter_does_not_copy_while_a_sidebar_popup_is_open() {
        let ctx = egui::Context::default();
        let mut editor = overlay_editor();
        editor.history.document.selection = Some(editor.bounds());
        let mut output = ctx.run_ui(
            egui::RawInput {
                events: vec![key(Key::Enter, egui::Modifiers::NONE)],
                ..Default::default()
            },
            |_| {
                egui::Popup::open_id(&ctx, egui::Id::unique("sidebar_popup_test"));
                editor.shortcuts(&ctx);
            },
        );
        output.textures_delta.clear();
        assert!(!editor.copy_requested);
    }

    #[test]
    fn space_toggles_sidebar_but_types_spaces_in_focused_text() {
        let ctx = egui::Context::default();
        let mut editor = text_editor();
        text_frame(&mut editor, &ctx, vec![]).textures_delta.clear();
        for expected in [true, false] {
            text_frame(
                &mut editor,
                &ctx,
                vec![key(Key::Space, egui::Modifiers::NONE)],
            )
            .textures_delta
            .clear();
            assert_eq!(editor.settings_open, expected);
        }
        editor.start_text(pos2(300.0, 200.0), None);
        text_frame(&mut editor, &ctx, vec![]).textures_delta.clear();
        text_frame(
            &mut editor,
            &ctx,
            vec![
                Event::Text("First".into()),
                key(Key::Space, egui::Modifiers::NONE),
                Event::Text(" word".into()),
            ],
        )
        .textures_delta
        .clear();
        assert!(!editor.settings_open);
        assert_eq!(
            editor
                .text_draft
                .as_ref()
                .unwrap()
                .annotation
                .text
                .as_deref(),
            Some("First word")
        );
        ctx.memory_mut(|memory| memory.surrender_focus(text_edit_id()));
        text_frame(
            &mut editor,
            &ctx,
            vec![key(Key::Space, egui::Modifiers::NONE)],
        )
        .textures_delta
        .clear();
        assert!(editor.settings_open);
        assert!(editor.text_draft.is_some());
    }

    #[test]
    fn inline_text_paints_only_text_and_cursor_at_annotation_origin() {
        let ctx = egui::Context::default();
        let mut editor = text_editor();
        let origin = pos2(300.0, 200.0);
        editor.start_text(origin, None);
        editor.text_draft.as_mut().unwrap().annotation.text = Some("On image\nSecond line".into());
        let canvas = Canvas::overlay(canvas_bounds(), editor.size());
        fn inspect(shape: &Shape, origin: Pos2, found: &mut bool) {
            match shape {
                Shape::Vec(shapes) => {
                    for shape in shapes {
                        inspect(shape, origin, found);
                    }
                }
                Shape::Text(text) => {
                    assert_eq!(text.galley.job.text, "On image\nSecond line");
                    assert!(text.pos.distance(origin) < 0.1, "{:?}", text.pos);
                    *found = true;
                }
                Shape::Rect(rect) => {
                    assert!(rect.fill == Color32::TRANSPARENT || rect.rect.width() <= 2.0)
                }
                Shape::Noop | Shape::LineSegment { .. } => (),
                other => panic!("Unexpected inline editor decoration: {other:?}"),
            }
        }
        for pass in 0..2 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(canvas_bounds()),
                    ..Default::default()
                },
                |_| editor.show_text_editor(&ctx, canvas),
            );
            if pass == 1 {
                let mut found = false;
                for shape in &output.shapes {
                    inspect(&shape.shape, origin, &mut found);
                }
                assert!(found);
                assert_eq!(
                    editor.text_draft.as_ref().unwrap().rect.unwrap().min,
                    origin
                );
            }
            output.textures_delta.clear();
        }
    }

    #[test]
    fn sidebar_controls_match_tool_and_preserve_image_geometry() {
        let ctx = egui::Context::default();
        let mut editor = overlay_editor();
        editor.history.document.selection = Some(editor.bounds());
        let viewport = canvas_bounds();
        egui_extras::install_image_loaders(&ctx);
        fn inspect(
            shape: &Shape,
            text: &mut Vec<String>,
            texture: egui::TextureId,
            viewport: Rect,
            image: &mut bool,
        ) {
            match shape {
                Shape::Vec(shapes) => {
                    for shape in shapes {
                        inspect(shape, text, texture, viewport, image);
                    }
                }
                Shape::Text(shape) => text.push(shape.galley.job.text.clone()),
                Shape::Mesh(mesh) if mesh.texture_id == texture => {
                    assert_eq!(mesh.calc_bounds(), viewport);
                    *image = true;
                }
                _ => (),
            }
        }
        for (tool, expected, forbidden) in [
            (Tool::Select, "Drag to select a region.", "Colour"),
            (Tool::Line, "Stroke", "Font size"),
            (Tool::Number, "Click to place 1, 2, 3…", "Stroke"),
            (Tool::Text, "Font size", "Stroke"),
            (Tool::Blur, "Gaussian blur", "Colour"),
            (Tool::Pixelate, "Pixelate", "Colour"),
        ] {
            editor.select_tool(tool);
            for (pass, open) in [false, true, true].into_iter().enumerate() {
                editor.settings_open = open;
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(viewport),
                        ..Default::default()
                    },
                    |ui| editor.show(ui),
                );
                let texture = editor.image.as_ref().unwrap().tiles()[0].texture.id();
                let mut text = Vec::new();
                let mut image = false;
                for shape in &output.shapes {
                    inspect(&shape.shape, &mut text, texture, viewport, &mut image);
                }
                assert!(image);
                if pass == 2 {
                    assert!(text.iter().any(|text| text == "TOOL SETTINGS"), "{text:?}");
                    assert!(
                        text.iter().any(|text| text.contains(expected)),
                        "{tool:?}: {text:?}"
                    );
                    assert!(
                        !text.iter().any(|text| text == forbidden),
                        "{tool:?}: {text:?}"
                    );
                }
                assert_eq!(ctx.viewport_rect(), viewport);
                assert_eq!(editor.history.document.selection, Some(editor.bounds()));
                output.textures_delta.clear();
            }
        }
    }

    #[test]
    fn tool_sizes_colors_and_blur_mode_survive_switches_and_stamp_annotations() {
        let ctx = egui::Context::default();
        let mut editor = overlay_editor();
        editor.history.document.selection = Some(editor.bounds());
        editor.select_tool(Tool::Line);
        editor.thickness = 7.0;
        editor.color = Color32::BLUE;
        editor.select_tool(Tool::Pencil);
        editor.thickness = 3.0;
        editor.color = Color32::GREEN;
        editor.blur_size = 8.0;
        editor.pixelate_size = 16.0;
        editor.stamp_size = 20.0;
        editor.text_size = 32.0;
        for (tool, expected) in [
            (Tool::Blur, 8.0),
            (Tool::Pixelate, 16.0),
            (Tool::Number, 20.0),
            (Tool::Line, 7.0),
            (Tool::Pencil, 3.0),
        ] {
            editor.select_tool(tool);
            editor.begin(pos2(15.0, 12.0), 10.0);
            let mut gesture = editor.gesture.take().unwrap();
            gesture.update(pos2(25.0, 18.0));
            let document = gesture.finish().unwrap();
            let annotation = document.annotations.last().unwrap();
            assert_eq!(annotation.tool, tool);
            assert_eq!(annotation.thickness, expected);
            if tool == Tool::Line {
                assert_eq!(annotation.color, Color32::BLUE);
            }
            if tool == Tool::Pencil {
                assert_eq!(annotation.color, Color32::GREEN);
            }
            editor.history.commit(document);
        }
        assert_eq!(editor.text_size, 32.0);
        let mut output = ctx.run_ui(
            egui::RawInput {
                events: vec![key(Key::B, egui::Modifiers::NONE)],
                ..Default::default()
            },
            |_| editor.shortcuts(&ctx),
        );
        output.textures_delta.clear();
        assert_eq!(editor.tool, Tool::Pixelate);
        assert_eq!(editor.history.document.annotations[0].tool, Tool::Blur);
        assert_eq!(editor.history.document.annotations[1].tool, Tool::Pixelate);
    }

    #[test]
    fn text_click_focuses_immediately_and_multiline_commit_is_one_undo_step() {
        let ctx = egui::Context::default();
        let mut editor = text_editor();
        text_frame(&mut editor, &ctx, vec![]).textures_delta.clear();
        let position = pos2(200.0, 200.0);
        text_frame(
            &mut editor,
            &ctx,
            vec![Event::PointerMoved(position), button(position, true)],
        )
        .textures_delta
        .clear();
        assert!(ctx.memory(|memory| memory.has_focus(text_edit_id())));
        assert!(editor.gesture.is_none());
        text_frame(
            &mut editor,
            &ctx,
            vec![button(position, false), Event::Text("First".into())],
        )
        .textures_delta
        .clear();
        text_frame(
            &mut editor,
            &ctx,
            vec![
                key(Key::Enter, egui::Modifiers::SHIFT),
                Event::Text("Second".into()),
            ],
        )
        .textures_delta
        .clear();
        assert_eq!(
            editor
                .text_draft
                .as_ref()
                .unwrap()
                .annotation
                .text
                .as_deref(),
            Some("First\nSecond")
        );
        assert!(!editor.history.can_undo());
        text_frame(
            &mut editor,
            &ctx,
            vec![key(Key::Enter, egui::Modifiers::COMMAND)],
        )
        .textures_delta
        .clear();
        assert!(editor.text_draft.is_none());
        assert_eq!(
            editor.history.document.annotations[0].text.as_deref(),
            Some("First\nSecond")
        );
        assert_eq!(
            editor.history.document.annotations[0].points,
            vec![position; 2]
        );
        let committed = editor.history.document.clone();
        editor.history.undo();
        assert!(editor.history.document.annotations.is_empty());
        assert!(!editor.history.can_undo());
        editor.history.redo();
        assert_eq!(editor.history.document, committed);
    }

    #[test]
    fn text_escape_and_blank_commit_preserve_selection_and_history() {
        let ctx = egui::Context::default();
        let mut editor = text_editor();
        editor.overlay_display = Some(1);
        editor.start_text(pos2(200.0, 200.0), None);
        editor.text_draft.as_mut().unwrap().annotation.text = Some("Discard me".into());
        assert!(!escape_frame(&mut editor, &ctx, false));
        assert!(editor.text_draft.is_none());
        assert_eq!(editor.history.document.selection, Some(editor.bounds()));
        assert!(!editor.history.can_undo());
        for text in ["", "  \n \t"] {
            editor.start_text(pos2(200.0, 200.0), None);
            editor.text_draft.as_mut().unwrap().annotation.text = Some(text.into());
            editor.commit_text();
            assert!(!editor.history.can_undo());
        }
    }

    #[test]
    fn text_shortcuts_stay_in_editor_and_outside_click_commits_without_drawing() {
        let ctx = egui::Context::default();
        let mut editor = text_editor();
        editor.start_text(pos2(200.0, 200.0), None);
        text_frame(&mut editor, &ctx, vec![]).textures_delta.clear();
        text_frame(
            &mut editor,
            &ctx,
            vec![
                Event::Text("TBN".into()),
                key(Key::T, egui::Modifiers::NONE),
                key(Key::B, egui::Modifiers::NONE),
                key(Key::N, egui::Modifiers::NONE),
            ],
        )
        .textures_delta
        .clear();
        assert_eq!(editor.tool, Tool::Text);
        assert!(!editor.copy_requested);
        text_frame(
            &mut editor,
            &ctx,
            vec![key(Key::A, egui::Modifiers::COMMAND)],
        )
        .textures_delta
        .clear();
        let mut copied = text_frame(&mut editor, &ctx, vec![Event::Copy]);
        assert!(copied.platform_output.commands.iter().any(
            |command| matches!(command, egui::OutputCommand::CopyText(text) if text == "TBN")
        ));
        copied.textures_delta.clear();
        assert!(!editor.copy_requested);
        assert!(editor.text_draft.is_some());
        let outside = pos2(700.0, 400.0);
        text_frame(
            &mut editor,
            &ctx,
            vec![Event::PointerMoved(outside), button(outside, true)],
        )
        .textures_delta
        .clear();
        assert!(editor.text_draft.is_none());
        assert!(editor.gesture.is_none());
        assert_eq!(editor.history.document.annotations.len(), 1);
        text_frame(&mut editor, &ctx, vec![button(outside, false)])
            .textures_delta
            .clear();
        assert!(editor.text_draft.is_none());
    }

    #[test]
    fn text_actions_flush_draft_and_style_before_export_without_dialog_or_clipboard() {
        for save in [false, true] {
            let ctx = egui::Context::default();
            let mut editor = overlay_editor();
            editor.history.document.selection = Some(editor.bounds());
            editor.start_text(pos2(2.0, 2.0), None);
            editor.text_draft.as_mut().unwrap().annotation.text = Some("Hi".into());
            editor.color = Color32::RED;
            editor.text_size = 12.0;
            if save {
                editor.request_save();
            } else {
                editor.request_copy();
            }
            assert!(editor.text_draft.is_none());
            assert_eq!(editor.save == SaveState::Requested, save);
            assert_eq!(editor.copy_requested, !save);
            assert_eq!(editor.history.document.annotations[0].color, Color32::RED);
            assert_eq!(editor.history.document.annotations[0].thickness, 12.0);
            editor.refresh_image(&ctx);
            let exported = editor
                .image
                .as_ref()
                .unwrap()
                .export(editor.bounds())
                .unwrap();
            assert_ne!(exported.rgba, [30, 60, 90, 255].repeat(40 * 24));
        }
    }

    #[test]
    fn text_reedit_replaces_one_annotation_and_cancel_keeps_original() {
        let ctx = egui::Context::default();
        let mut editor = text_editor();
        editor.start_text(pos2(200.0, 200.0), None);
        editor.text_draft.as_mut().unwrap().annotation.text = Some("Original".into());
        editor.commit_text();
        let original = editor.history.document.clone();
        editor.start_text(pos2(205.0, 205.0), Some(0));
        editor.text_draft.as_mut().unwrap().annotation.text = Some("Cancelled".into());
        editor.escape(&ctx, false);
        assert_eq!(editor.history.document, original);
        editor.start_text(pos2(205.0, 205.0), Some(0));
        editor.text_draft.as_mut().unwrap().annotation.text = Some("Revised\ntext".into());
        editor.text_size = 30.0;
        editor.commit_text();
        assert_eq!(editor.history.document.annotations.len(), 1);
        assert_eq!(
            editor.history.document.annotations[0].points,
            vec![pos2(200.0, 200.0); 2]
        );
        assert_eq!(
            editor.history.document.annotations[0].text.as_deref(),
            Some("Revised\ntext")
        );
        editor.history.undo();
        assert_eq!(editor.history.document, original);
    }

    #[test]
    fn text_double_click_reopens_committed_stamp_without_history_change() {
        let ctx = egui::Context::default();
        let mut editor = text_editor();
        editor.start_text(pos2(200.0, 200.0), None);
        editor.text_draft.as_mut().unwrap().annotation.text = Some("Double click".into());
        editor.commit_text();
        editor.tool = Tool::Select;
        let original = editor.history.document.clone();
        text_frame(&mut editor, &ctx, vec![]).textures_delta.clear();
        let position = pos2(205.0, 205.0);
        for _ in 0..2 {
            text_frame(
                &mut editor,
                &ctx,
                vec![Event::PointerMoved(position), button(position, true)],
            )
            .textures_delta
            .clear();
            text_frame(&mut editor, &ctx, vec![button(position, false)])
                .textures_delta
                .clear();
        }
        assert_eq!(editor.text_draft.as_ref().unwrap().editing, Some(0));
        assert!(editor.gesture.is_none());
        assert_eq!(editor.history.document, original);
        assert!(ctx.memory(|memory| memory.has_focus(text_edit_id())));
    }

    #[test]
    fn text_validation_keeps_oversized_draft_and_blocks_screenshot_actions() {
        let mut editor = overlay_editor();
        editor.history.document.selection = Some(editor.bounds());
        editor.start_text(pos2(2.0, 2.0), None);
        editor.text_draft.as_mut().unwrap().annotation.text = Some("a".repeat(16 * 1024 + 1));
        editor.request_copy();
        assert!(!editor.copy_requested);
        editor.request_save();
        assert_eq!(editor.save, SaveState::Idle);
        assert!(editor.text_draft.is_some());
        assert!(!editor.history.can_undo());
        assert!(
            editor
                .status
                .as_deref()
                .unwrap()
                .starts_with("Could not commit text:")
        );
    }

    #[test]
    fn text_draft_uses_separate_config_size_and_typing_keeps_screenshot_texture() {
        let config = kendan_config::EditorConfig {
            draw_font_size: 22,
            draw_thickness: 3,
            ..Default::default()
        };
        let mut editor = Preview::with_image(
            kendan_render::Image {
                width: 1000,
                height: 620,
                rgba: [30, 60, 90, 255].repeat(1000 * 620),
            },
            config,
        );
        editor.history.document.selection = Some(editor.bounds());
        assert_eq!(editor.text_size, 30.0);
        assert_eq!(editor.thickness, 3.0);
        let ctx = egui::Context::default();
        text_frame(&mut editor, &ctx, vec![]).textures_delta.clear();
        let texture = editor.image.as_ref().unwrap().tiles()[0].texture.id();
        editor.start_text(pos2(200.0, 200.0), None);
        text_frame(&mut editor, &ctx, vec![]).textures_delta.clear();
        let mut output = text_frame(
            &mut editor,
            &ctx,
            vec![Event::Text("Typing\nwithout reraster".into())],
        );
        assert!(
            !output
                .textures_delta
                .set
                .iter()
                .any(|(id, _)| *id == texture)
        );
        output.textures_delta.clear();
        assert!(!editor.history.can_undo());
        let inside = editor.text_draft.as_ref().unwrap().rect.unwrap().center();
        text_frame(
            &mut editor,
            &ctx,
            vec![Event::PointerMoved(inside), button(inside, true)],
        )
        .textures_delta
        .clear();
        assert!(editor.text_draft.is_some());
        assert!(editor.gesture.is_none());
    }

    #[test]
    fn overlay_canvas_maps_entire_retina_image_without_insets_or_letterboxing() {
        let size = vec2(3840.0, 2160.0);
        for origin in [Pos2::ZERO, pos2(-1920.0, -180.0)] {
            let viewport = Rect::from_min_size(origin, size / 2.0);
            let canvas = Canvas::overlay(viewport, size);
            assert_eq!(canvas.rect, viewport);
            assert_eq!(canvas.scale, 0.5);
            assert_eq!(
                canvas.screen_rect(Rect::from_min_size(Pos2::ZERO, size)),
                viewport
            );
            assert_eq!(canvas.local(viewport.min), Pos2::ZERO);
            assert_eq!(canvas.local(viewport.max), size.to_pos2());
            let selection = Rect::from_min_max(
                canvas.local(origin + vec2(10.0, 15.0)),
                canvas.local(origin + vec2(100.0, 120.0)),
            );
            assert_eq!(
                crate::image_editor::pixel_crop(selection, 3840, 2160),
                Ok([20, 30, 180, 210])
            );
        }
        let viewport = Rect::from_min_size(Pos2::ZERO, vec2(1919.5, 1080.0));
        let canvas = Canvas::overlay(viewport, size);
        assert_eq!(canvas.screen(size.to_pos2()), viewport.max);
        assert_eq!(canvas.local(viewport.max), size.to_pos2());
    }

    fn overlay_editor() -> Preview {
        Preview::capture_overlay(
            kendan_render::Image {
                width: 40,
                height: 24,
                rgba: [30, 60, 90, 255].repeat(40 * 24),
            },
            kendan_config::EditorConfig::default(),
            1,
        )
        .unwrap()
    }

    #[test]
    fn image_gestures_paint_immediately_without_screenshot_uploads() {
        let ctx = egui::Context::default();
        let mut editor = overlay_editor();
        let input = || egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 240.0))),
            ..Default::default()
        };
        let mut initial = ctx.run_ui(input(), |ui| editor.show(ui));
        initial.textures_delta.clear();
        let texture_ids: Vec<_> = editor
            .image
            .as_ref()
            .unwrap()
            .tiles()
            .iter()
            .map(|tile| tile.texture.id())
            .collect();
        editor.begin(pos2(2.0, 2.0), 10.0);
        editor.gesture.as_mut().unwrap().update(pos2(38.0, 22.0));
        let mut selection_frame = ctx.run_ui(input(), |ui| {
            editor.refresh_image(ui.ctx());
            editor.paint(
                ui.painter(),
                Canvas::overlay(ui.ctx().viewport_rect(), editor.size()),
            );
        });
        assert!(selection_frame.textures_delta.set.is_empty());
        selection_frame.textures_delta.clear();
        editor
            .history
            .commit(editor.gesture.take().unwrap().finish().unwrap());
        editor.tool = Tool::Line;
        editor.color = Color32::RED;
        editor.begin(pos2(10.0, 10.0), 10.0);
        editor.gesture.as_mut().unwrap().update(pos2(30.0, 10.0));
        let mut drawing_frame = ctx.run_ui(input(), |ui| {
            editor.refresh_image(ui.ctx());
            editor.paint(
                ui.painter(),
                Canvas::overlay(ui.ctx().viewport_rect(), editor.size()),
            );
        });
        assert!(drawing_frame.textures_delta.set.is_empty());
        assert!(drawing_frame.shapes.iter().any(|shape| matches!(
            &shape.shape,
            Shape::LineSegment { points, stroke }
                if stroke.color == Color32::RED && points[1].distance(pos2(300.0, 100.0)) < 0.01
        )));
        drawing_frame.textures_delta.clear();
        assert_eq!(
            texture_ids,
            editor
                .image
                .as_ref()
                .unwrap()
                .tiles()
                .iter()
                .map(|tile| tile.texture.id())
                .collect::<Vec<_>>()
        );
        assert!(editor.history.document.annotations.is_empty());
        editor
            .history
            .commit(editor.gesture.take().unwrap().finish().unwrap());
        editor.refresh_image(&ctx);
        let image = editor
            .image
            .as_ref()
            .unwrap()
            .export(Rect::from_min_max(pos2(2.0, 2.0), pos2(38.0, 22.0)))
            .unwrap();
        assert!(image.rgba.as_chunks::<4>().0.contains(&[255, 0, 0, 255]));
    }

    #[test]
    fn live_blur_paints_during_drag_and_clears_on_escape_without_base_uploads() {
        for tool in [Tool::Blur, Tool::Pixelate] {
            let ctx = egui::Context::default();
            let mut editor = overlay_editor();
            editor.history.document.selection = Some(editor.bounds());
            editor.select_tool(tool);
            text_frame(&mut editor, &ctx, vec![]).textures_delta.clear();
            let texture = editor.image.as_ref().unwrap().tiles()[0].texture.id();
            editor.begin(pos2(10.0, 8.0), 10.0);
            editor.gesture.as_mut().unwrap().update(pos2(28.0, 18.0));
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut painted = false;
            while !painted && Instant::now() < deadline {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(canvas_bounds()),
                        events: vec![button(pos2(500.0, 300.0), true)],
                        ..Default::default()
                    },
                    |ui| {
                        let canvas = Canvas::overlay(canvas_bounds(), editor.size());
                        editor.show_canvas(ui, canvas);
                        painted =
                            editor
                                .live_blur
                                .paint(ui.painter(), canvas.rect.min, canvas.ratio);
                    },
                );
                assert!(
                    !output
                        .textures_delta
                        .set
                        .iter()
                        .any(|(id, _)| *id == texture)
                );
                output.textures_delta.clear();
                if !painted {
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
            assert!(painted, "{tool:?} did not paint during the active gesture");
            assert!(editor.gesture.is_some());
            assert!(editor.history.document.annotations.is_empty());
            text_frame(
                &mut editor,
                &ctx,
                vec![key(Key::Escape, egui::Modifiers::NONE)],
            )
            .textures_delta
            .clear();
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                assert!(
                    !editor
                        .live_blur
                        .paint(ui.painter(), Pos2::ZERO, Vec2::splat(1.0))
                );
            });
            output.textures_delta.clear();
            assert!(editor.gesture.is_none());
            assert!(!editor.history.can_undo());
        }
    }

    #[test]
    fn retina_capture_defers_upload_until_first_frame_receives_backend_limits() {
        let ctx = egui::Context::default();
        assert_eq!(ctx.input(|input| input.max_texture_side), 2048);
        let mut editor = Preview::capture_overlay(
            kendan_render::Image {
                width: 3600,
                height: 2338,
                rgba: [30, 60, 90, 255].repeat(3600 * 2338),
            },
            kendan_config::EditorConfig::default(),
            1,
        )
        .unwrap();
        assert!(editor.image.as_ref().unwrap().tiles().is_empty());
        let mut output = ctx.run_ui(
            egui::RawInput {
                max_texture_side: Some(4096),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1800.0, 1169.0))),
                ..Default::default()
            },
            |ui| editor.show(ui),
        );
        let tiles = editor.image.as_ref().unwrap().tiles();
        assert_eq!(tiles.len(), 1);
        assert_eq!(tiles[0].texture.resolution(), [3600, 2338]);
        output.textures_delta.clear();
    }

    #[test]
    fn overlay_first_frame_has_preloaded_full_viewport_image_and_no_text() {
        let ctx = egui::Context::default();
        let mut editor = overlay_editor();
        assert!(editor.image.as_ref().unwrap().tiles().is_empty());
        let viewport = Rect::from_min_size(Pos2::ZERO, vec2(20.0, 12.0));
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(viewport),
                ..Default::default()
            },
            |ui| editor.show(ui),
        );
        let texture = editor.image.as_ref().unwrap().tiles()[0].texture.id();
        fn inspect(
            shape: &Shape,
            texture: egui::TextureId,
            viewport: Rect,
            image_found: &mut bool,
        ) {
            match shape {
                Shape::Text(_) => panic!("overlay unexpectedly painted text"),
                Shape::Vec(shapes) => {
                    for shape in shapes {
                        inspect(shape, texture, viewport, image_found);
                    }
                }
                Shape::Mesh(mesh) if mesh.texture_id == texture => {
                    assert_eq!(mesh.calc_bounds(), viewport);
                    *image_found = true;
                }
                _ => (),
            }
        }
        let mut image_found = false;
        for shape in &output.shapes {
            inspect(&shape.shape, texture, viewport, &mut image_found);
        }
        assert!(image_found);
        assert!(
            output
                .textures_delta
                .set
                .iter()
                .any(|(id, _)| *id == texture)
        );
        output.textures_delta.clear();
        assert!(editor.history.document.selection.is_none());
    }

    fn escape_frame(editor: &mut Preview, ctx: &egui::Context, popup: bool) -> bool {
        let mut output = ctx.run_ui(egui::RawInput::default(), |_| editor.escape(ctx, popup));
        output.textures_delta.clear();
        output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .iter()
            .any(|command| matches!(command, egui::ViewportCommand::Close))
    }

    #[test]
    fn escape_dismisses_popup_gesture_settings_then_closes_overlay_with_selection() {
        let ctx = egui::Context::default();
        let mut editor = overlay_editor();
        editor.history.document.selection = Some(editor.bounds());
        editor.settings_open = true;
        editor.begin(pos2(15.0, 12.0), 0.5);
        assert!(!escape_frame(&mut editor, &ctx, true));
        assert!(editor.gesture.is_some());
        assert!(!escape_frame(&mut editor, &ctx, false));
        assert!(editor.gesture.is_none());
        assert!(editor.settings_open);
        assert!(!escape_frame(&mut editor, &ctx, false));
        assert!(!editor.settings_open);
        assert!(escape_frame(&mut editor, &ctx, false));
        assert_eq!(editor.history.document.selection, Some(editor.bounds()));
        editor.history.document.selection = None;
        assert!(escape_frame(&mut editor, &ctx, false));
    }

    #[test]
    fn escape_in_preview_still_cancels_selection_without_closing_window() {
        let ctx = egui::Context::default();
        let mut editor = Preview::new(kendan_config::EditorConfig::default());
        editor.history.document.selection = Some(editor.bounds());
        assert!(!escape_frame(&mut editor, &ctx, false));
        assert!(editor.history.document.selection.is_none());
        assert!(!escape_frame(&mut editor, &ctx, false));
    }

    #[test]
    fn overlay_cancel_button_closes_without_discarding_selection() {
        let ctx = egui::Context::default();
        let mut editor = overlay_editor();
        editor.history.document.selection = Some(editor.bounds());
        let canvas = Canvas::overlay(
            Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 620.0)),
            editor.size(),
        );
        frame(&mut editor, &ctx, canvas, vec![], false);
        let regions = frame(&mut editor, &ctx, canvas, vec![], false);
        let index = Action::ALL
            .iter()
            .position(|action| *action == Action::Cancel)
            .unwrap();
        let position = regions.buttons[index].center();
        frame(
            &mut editor,
            &ctx,
            canvas,
            vec![Event::PointerMoved(position), button(position, true)],
            false,
        );
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 900.0))),
                events: vec![button(position, false)],
                ..Default::default()
            },
            |_| {
                editor.toolbar(&ctx, canvas);
            },
        );
        output.textures_delta.clear();
        assert!(
            output.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .iter()
                .any(|command| matches!(command, egui::ViewportCommand::Close))
        );
        assert_eq!(editor.history.document.selection, Some(editor.bounds()));
    }

    #[test]
    fn overlay_status_expires_without_changing_canvas_bounds() {
        let ctx = egui::Context::default();
        let mut editor = overlay_editor();
        editor.set_status("Save cancelled".into());
        editor.status_started = Some(Instant::now() - Duration::from_secs(6));
        let viewport = Rect::from_min_size(Pos2::ZERO, vec2(20.0, 12.0));
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(viewport),
                ..Default::default()
            },
            |ui| {
                editor.show(ui);
                assert_eq!(ui.ctx().viewport_rect(), viewport);
            },
        );
        output.textures_delta.clear();
        assert!(editor.status.is_none());
        assert!(editor.status_started.is_none());
    }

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
    fn image_canvas_selection_move_resize_and_crop_use_real_pixel_dimensions() {
        for size in [vec2(240.0, 180.0), vec2(3840.0, 2160.0)] {
            let mut editor = Preview::with_image(
                kendan_render::Image {
                    width: size.x as u32,
                    height: size.y as u32,
                    rgba: Vec::new(),
                },
                kendan_config::EditorConfig::default(),
            );
            let canvas = Canvas::fit(
                Rect::from_min_size(pos2(40.0, 100.0), vec2(960.0, 600.0)),
                size,
            );
            let start = pos2(20.0, 30.0);
            editor.begin(canvas.local(canvas.screen(start)), canvas.scale);
            let mut gesture = editor.gesture.take().unwrap();
            gesture.update(canvas.local(canvas.screen((size * 2.0).to_pos2())));
            editor.history.commit(gesture.finish().unwrap());
            let selection = editor.history.document.selection.unwrap();
            assert!(selection.min.distance(start) < 0.001);
            assert_eq!(selection.max, size.to_pos2());
            let crop =
                crate::image_editor::pixel_crop(selection, size.x as u32, size.y as u32).unwrap();
            assert_eq!(crop, [20, 30, size.x as u32 - 20, size.y as u32 - 30]);
            let original_size = selection.size();
            editor.begin(selection.center(), canvas.scale);
            let mut gesture = editor.gesture.take().unwrap();
            assert!(matches!(gesture.kind, GestureKind::Move(_)));
            gesture.update(pos2(-100.0, -100.0));
            editor.history.commit(gesture.finish().unwrap());
            let moved = editor.history.document.selection.unwrap();
            assert_eq!(moved.min, Pos2::ZERO);
            assert_eq!(moved.size(), original_size);
            editor.begin(moved.max, canvas.scale);
            let mut gesture = editor.gesture.take().unwrap();
            assert!(matches!(gesture.kind, GestureKind::Resize(_, _)));
            gesture.update((size * 2.0).to_pos2());
            editor.history.commit(gesture.finish().unwrap());
            assert_eq!(editor.history.document.selection, Some(editor.bounds()));
        }
    }

    #[test]
    fn save_shortcut_only_queues_image_editor_save_without_opening_dialog() {
        for image_backed in [false, true] {
            let mut editor = Preview::new(kendan_config::EditorConfig::default());
            if image_backed {
                editor.image = Some(ImageEditor::new(kendan_render::Image {
                    width: 20,
                    height: 20,
                    rgba: vec![255; 20 * 20 * 4],
                }));
            }
            editor.history.document.selection = Some(editor.bounds());
            let before = editor.history.document.clone();
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events: vec![Event::Key {
                        key: Key::S,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::COMMAND,
                    }],
                    ..Default::default()
                },
                |_| editor.shortcuts(&ctx),
            );
            output.textures_delta.clear();
            assert_eq!(
                editor.save,
                if image_backed {
                    SaveState::Requested
                } else {
                    SaveState::Idle
                }
            );
            assert_eq!(editor.history.document, before);
            assert!(!editor.history.can_undo());
        }
    }

    #[test]
    fn toolbar_and_popup_input_cannot_start_canvas_gestures() {
        let ctx = egui::Context::default();
        let mut preview = Preview::new(kendan_config::EditorConfig::default());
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
        let mut preview = Preview::new(kendan_config::EditorConfig::default());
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
            let mut preview = Preview::new(kendan_config::EditorConfig::default());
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
    fn copy_shortcut_queues_only_for_a_captured_selection() {
        for captured in [false, true] {
            let ctx = egui::Context::default();
            let mut editor = if captured {
                overlay_editor()
            } else {
                Preview::new(kendan_config::EditorConfig::default())
            };
            editor.history.document.selection =
                Some(Rect::from_min_size(pos2(2.0, 2.0), vec2(20.0, 15.0)));
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events: vec![Event::Key {
                        key: Key::C,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::COMMAND,
                    }],
                    ..Default::default()
                },
                |_| editor.shortcuts(&ctx),
            );
            output.textures_delta.clear();
            assert_eq!(editor.copy_requested, captured);
            assert_eq!(editor.tool, Tool::Select);
        }
    }

    #[test]
    fn move_uses_latest_pointer_without_accumulating_delta_or_frame_delay() {
        let ctx = egui::Context::default();
        let mut preview = Preview::new(kendan_config::EditorConfig::default());
        let canvas = Canvas::new(Rect::from_min_size(Pos2::ZERO, CANVAS_SIZE));
        let selection = Rect::from_min_size(pos2(100.0, 100.0), vec2(300.0, 200.0));
        preview.history.document.selection = Some(selection);
        preview.begin(selection.center(), canvas.scale);
        let start = canvas.screen(selection.center());
        let end = start + vec2(103.0, 57.0);
        let mut output = ctx.run_ui(
            egui::RawInput {
                events: vec![
                    button(start, true),
                    Event::PointerMoved(start + vec2(15.0, 20.0)),
                    Event::PointerMoved(end),
                ],
                ..Default::default()
            },
            |ui| preview.pointer_input(ui, canvas, &ToolbarRegions::default(), false),
        );
        assert_eq!(
            preview.document().selection,
            Some(selection.translate(vec2(103.0, 57.0)))
        );
        output.textures_delta.clear();
        let mut released = ctx.run_ui(
            egui::RawInput {
                events: vec![button(end, false)],
                ..Default::default()
            },
            |ui| preview.pointer_input(ui, canvas, &ToolbarRegions::default(), false),
        );
        released.textures_delta.clear();
        assert!(preview.gesture.is_none());
        assert_eq!(
            preview.history.document.selection,
            Some(selection.translate(vec2(103.0, 57.0)))
        );
    }

    #[test]
    fn gear_toggles_full_height_sidebar_and_panel_does_not_start_a_gesture() {
        let ctx = egui::Context::default();
        let mut preview = Preview::new(kendan_config::EditorConfig::default());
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
        assert_eq!(panel.min, canvas.rect.min);
        assert_eq!(panel.width(), 240.0);
        assert_eq!(panel.height(), canvas.rect.height());
        assert!(regions.buttons.iter().all(|rect| !rect.intersects(panel)));
        click(&mut preview, &ctx, canvas, panel.min + vec2(20.0, 12.0));
        assert!(preview.settings_open);
        let gear = regions.buttons.last().unwrap().center();
        click(&mut preview, &ctx, canvas, gear);
        assert!(!preview.settings_open);
        assert!(!preview.history.can_undo());
    }

    #[test]
    fn number_sidebar_keeps_canvas_clicks_available_and_previews_the_next_stamp() {
        let ctx = egui::Context::default();
        let mut editor = text_editor();
        editor.select_tool(Tool::Number);
        editor.settings_open = true;
        for _ in 0..2 {
            text_frame(&mut editor, &ctx, vec![]).textures_delta.clear();
        }
        for (number, position) in [(1, pos2(500.0, 250.0)), (2, pos2(650.0, 300.0))] {
            text_frame(
                &mut editor,
                &ctx,
                vec![Event::PointerMoved(position), button(position, true)],
            )
            .textures_delta
            .clear();
            text_frame(&mut editor, &ctx, vec![button(position, false)])
                .textures_delta
                .clear();
            assert_eq!(
                editor.history.document.annotations.last().unwrap().number,
                Some(number)
            );
        }
        let mut output = text_frame(&mut editor, &ctx, vec![]);
        assert!(output.shapes.iter().any(|shape| matches!(&shape.shape, Shape::Text(text) if text.galley.job.text == "Current: 3")));
        output.textures_delta.clear();
        assert!(editor.settings_open);
        assert_eq!(editor.history.document.selection, Some(editor.bounds()));
        editor.history.undo();
        let mut output = text_frame(&mut editor, &ctx, vec![]);
        assert!(output.shapes.iter().any(|shape| matches!(&shape.shape, Shape::Text(text) if text.galley.job.text == "Current: 2")));
        output.textures_delta.clear();
    }

    #[test]
    fn icon_actions_preserve_tool_selection_and_history() {
        let ctx = egui::Context::default();
        let mut preview = Preview::new(kendan_config::EditorConfig::default());
        let canvas = Canvas::new(Rect::from_min_size(pos2(30.0, 120.0), CANVAS_SIZE));
        preview.history.document.selection = Some(canvas_bounds());
        frame(&mut preview, &ctx, canvas, vec![], false);
        let regions = frame(&mut preview, &ctx, canvas, vec![], false);
        for (index, action) in Action::ALL.iter().enumerate() {
            if let Action::Tool(tool) = action
                && !matches!(tool, Tool::Blur | Tool::Marker | Tool::Invert)
            {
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
        let mut preview = Preview::new(kendan_config::EditorConfig::default());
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
        let mut preview = Preview::new(kendan_config::EditorConfig::default());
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
