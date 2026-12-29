use crate::document::Tool;
use eframe::egui::{self, Color32, Order, Rect, Sense, Stroke, Vec2, pos2, vec2};

pub(crate) const BUTTON_COUNT: usize = 20;
const BUTTON_SIZE: f32 = 32.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Tool(Tool),
    Undo,
    Redo,
    Clear,
    Cancel,
    Save,
    Copy,
    Pin,
    Settings,
}

impl Action {
    pub const ALL: [Self; BUTTON_COUNT] = [
        Self::Copy,
        Self::Tool(Tool::Blur),
        Self::Tool(Tool::Number),
        Self::Tool(Tool::Text),
        Self::Tool(Tool::Pencil),
        Self::Tool(Tool::Line),
        Self::Tool(Tool::Arrow),
        Self::Tool(Tool::Select),
        Self::Tool(Tool::Rectangle),
        Self::Tool(Tool::FilledRectangle),
        Self::Tool(Tool::Marker),
        Self::Tool(Tool::Invert),
        Self::Pin,
        Self::Tool(Tool::Ellipse),
        Self::Undo,
        Self::Redo,
        Self::Clear,
        Self::Cancel,
        Self::Save,
        Self::Settings,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Tool(Tool::Select) => "Select / move (V)",
            Self::Tool(tool) => {
                Tool::ALL
                    .iter()
                    .find(|(value, _)| *value == tool)
                    .unwrap()
                    .1
            }
            Self::Undo => "Undo (Ctrl/Cmd+Z)",
            Self::Redo => "Redo (Ctrl/Cmd+Shift+Z or Ctrl/Cmd+Y)",
            Self::Clear => "Clear annotations",
            Self::Cancel => "Cancel selection (Esc); annotations are retained",
            Self::Save => "Save selection as PNG (Ctrl/Cmd+S); unavailable in synthetic preview",
            Self::Copy => "Copy selection (Enter or Ctrl/Cmd+C); unavailable in synthetic preview",
            Self::Pin => "Pin selection in a floating window",
            Self::Settings => "Tool settings (Space)",
        }
    }

    fn icon(self, dark: bool) -> egui::Image<'static> {
        macro_rules! icon {
            ($name:literal) => {
                if dark {
                    egui::Image::from_bytes(
                        concat!("bytes://kendan/white/", $name, ".svg"),
                        include_bytes!(concat!("../../../data/img/material/white/", $name, ".svg")),
                    )
                } else {
                    egui::Image::from_bytes(
                        concat!("bytes://kendan/black/", $name, ".svg"),
                        include_bytes!(concat!("../../../data/img/material/black/", $name, ".svg")),
                    )
                }
            };
        }
        match self {
            Self::Tool(Tool::Pencil) => icon!("pencil"),
            Self::Tool(Tool::Line) => icon!("line"),
            Self::Tool(Tool::Arrow) => icon!("arrow-bottom-left"),
            Self::Tool(Tool::Select) => icon!("cursor-move"),
            Self::Tool(Tool::Rectangle) => icon!("square-outline"),
            Self::Tool(Tool::FilledRectangle) => icon!("square"),
            Self::Tool(Tool::Marker) => icon!("marker"),
            Self::Tool(Tool::Invert) => icon!("invert"),
            Self::Pin => icon!("pin"),
            Self::Tool(Tool::Ellipse) => icon!("circle-outline"),
            Self::Tool(Tool::Blur | Tool::Pixelate) => icon!("pixelate"),
            Self::Tool(Tool::Number) => icon!("circlecount-outline"),
            Self::Tool(Tool::Text) => icon!("text"),
            Self::Undo => icon!("undo-variant"),
            Self::Redo => icon!("redo-variant"),
            Self::Clear => icon!("delete"),
            Self::Cancel => icon!("close"),
            Self::Save => icon!("content-save"),
            Self::Copy => icon!("content-copy"),
            Self::Settings => icon!("config"),
        }
    }
}

#[derive(Default)]
pub(crate) struct ToolbarRegions {
    pub buttons: Vec<Rect>,
    pub settings: Option<Rect>,
}

impl ToolbarRegions {
    pub fn contains(&self, pos: egui::Pos2) -> bool {
        self.buttons
            .iter()
            .chain(self.settings.iter())
            .any(|rect| rect.contains(pos))
    }
}

pub(crate) fn is_dark(color: Color32) -> bool {
    0.30 * f32::from(color.r()) + 0.59 * f32::from(color.g()) + 0.11 * f32::from(color.b()) <= 127.5
}

pub(crate) struct ButtonStyle {
    pub base: Color32,
    pub active: Color32,
    pub selected: bool,
    pub enabled: bool,
}

pub(crate) fn circle_button(
    ctx: &egui::Context,
    index: usize,
    rect: Rect,
    action: Action,
    style: ButtonStyle,
) -> bool {
    egui::Area::new(egui::Id::unique(("preview_tool", index)))
        .order(Order::Foreground)
        .fixed_pos(rect.min)
        .default_size(rect.size())
        .movable(false)
        .fade_in(false)
        .show(ctx, |ui| {
            ui.set_min_size(rect.size());
            ui.set_max_size(rect.size());
            let (rect, response) = ui.allocate_exact_size(rect.size(), Sense::click());
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::Role::Button,
                    style.enabled,
                    style.selected,
                    action.label(),
                )
            });
            let mut fill = if style.selected {
                style.active
            } else {
                style.base
            };
            if style.enabled && (response.hovered() || response.is_pointer_button_down_on()) {
                let shift = if is_dark(fill) { 30 } else { -45 };
                let channel = |value: u8| (i16::from(value) + shift).clamp(0, 255) as u8;
                fill = Color32::from_rgb(channel(fill.r()), channel(fill.g()), channel(fill.b()));
            }
            let radius = rect.width() / 2.0;
            ui.painter().circle_filled(
                rect.center() + vec2(0.0, 1.0),
                radius + 1.0,
                Color32::from_black_alpha(80),
            );
            ui.painter().circle_filled(rect.center(), radius, fill);
            if style.selected {
                let foreground = if is_dark(fill) {
                    Color32::WHITE
                } else {
                    Color32::BLACK
                };
                ui.painter().circle_stroke(
                    rect.center(),
                    radius - 1.5,
                    Stroke::new(1.5, foreground),
                );
            }
            action
                .icon(is_dark(fill))
                .tint(Color32::from_white_alpha(if style.enabled {
                    255
                } else {
                    90
                }))
                .paint_at(ui, Rect::from_center_size(rect.center(), rect.size() * 0.6));
            if action == Action::Tool(Tool::Number) {
                let color = if is_dark(fill) {
                    Color32::WHITE
                } else {
                    Color32::BLACK
                };
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "1",
                    egui::FontId::monospace(rect.height() * 0.36),
                    color.gamma_multiply(if style.enabled { 1.0 } else { 0.35 }),
                );
            }
            let response = response.on_hover_text(action.label());
            style.enabled && response.clicked()
        })
        .inner
}

pub(crate) fn button_layout(selection: Rect, canvas: Rect, count: usize) -> Vec<Rect> {
    if count == 0 || !canvas.is_positive() {
        return Vec::new();
    }
    let margin = 4.0_f32.min(canvas.width().min(canvas.height()) * 0.05);
    let bounds = canvas.shrink(margin);
    let mut size = BUTTON_SIZE.min(bounds.width()).min(bounds.height());
    while grid_capacity(bounds, size) < count {
        size *= 0.9;
    }
    let gap = size / 4.0;
    let step = size + gap;
    let mut ring =
        Rect::from_center_size(selection.center(), selection.size().max(Vec2::splat(size)));
    let mut buttons = Vec::with_capacity(count);
    for _ in 0..count {
        for side in 0..4 {
            let horizontal = side % 2 == 0;
            let span = if horizontal {
                ring.width()
            } else {
                ring.height()
            };
            let slots = (((span + gap) / step) as usize).min(count - buttons.len());
            let length = slots as f32 * step - gap;
            for slot in 0..slots {
                let offset = slot as f32 * step;
                let min = match side {
                    0 => pos2(ring.center().x - length / 2.0 + offset, ring.bottom() + gap),
                    1 => pos2(
                        ring.right() + gap,
                        ring.center().y + length / 2.0 - size - offset,
                    ),
                    2 => pos2(
                        ring.center().x + length / 2.0 - size - offset,
                        ring.top() - gap - size,
                    ),
                    _ => pos2(
                        ring.left() - gap - size,
                        ring.center().y - length / 2.0 + offset,
                    ),
                };
                let rect = Rect::from_min_size(min, Vec2::splat(size));
                if bounds.contains_rect(rect)
                    && !selection.intersects(rect)
                    && buttons
                        .iter()
                        .all(|other: &Rect| !other.expand(gap / 2.0).intersects(rect))
                {
                    buttons.push(rect);
                }
            }
            if buttons.len() == count {
                return buttons;
            }
        }
        ring = ring.expand(step);
    }
    let inner = selection.intersect(bounds).shrink(gap);
    let bounds = if grid_capacity(inner, size) >= count {
        inner
    } else {
        bounds
    };
    let columns = (((bounds.width() + gap) / step) as usize).max(1);
    (0..count)
        .map(|index| {
            let row = index / columns;
            let row_count = columns.min(count - row * columns);
            let width = row_count as f32 * step - gap;
            Rect::from_min_size(
                pos2(
                    bounds.center().x - width / 2.0 + (index % columns) as f32 * step,
                    bounds.bottom() - size - row as f32 * step,
                ),
                Vec2::splat(size),
            )
        })
        .collect()
}

fn grid_capacity(bounds: Rect, size: f32) -> usize {
    let gap = size / 4.0;
    (((bounds.width() + gap).max(0.0) / (size + gap)) as usize)
        * (((bounds.height() + gap).max(0.0) / (size + gap)) as usize)
}

pub(crate) fn settings_rect(canvas: Rect) -> Rect {
    Rect::from_min_size(
        canvas.min,
        vec2(240.0_f32.min(canvas.width()), canvas.height()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_original_icon_loads_in_both_theme_variants() {
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        for dark in [true, false] {
            for action in Action::ALL {
                let result = action
                    .icon(dark)
                    .load_for_size(&ctx, Vec2::splat(BUTTON_SIZE * 0.6));
                assert!(
                    matches!(result, Ok(egui::load::TexturePoll::Ready { .. })),
                    "{action:?}, dark={dark} did not load"
                );
            }
        }
    }

    fn assert_layout(selection: Rect, canvas: Rect) -> Vec<Rect> {
        let buttons = button_layout(selection, canvas, BUTTON_COUNT);
        assert_eq!(buttons.len(), BUTTON_COUNT);
        for (index, rect) in buttons.iter().enumerate() {
            assert!(rect.is_positive());
            assert!(canvas.contains_rect(*rect), "{rect:?} outside {canvas:?}");
            for other in &buttons[index + 1..] {
                assert!(!rect.intersects(*other), "{rect:?} overlaps {other:?}");
            }
        }
        buttons
    }

    #[test]
    fn number_button_draws_its_digit_without_svg_text_support() {
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let mut output = None;
        for _ in 0..2 {
            if let Some(mut previous) = output.take() {
                let previous: &mut egui::FullOutput = &mut previous;
                previous.textures_delta.clear();
            }
            output = Some(ctx.run_ui(egui::RawInput::default(), |_| {
                circle_button(
                    &ctx,
                    0,
                    Rect::from_min_size(pos2(20.0, 20.0), Vec2::splat(32.0)),
                    Action::Tool(Tool::Number),
                    ButtonStyle {
                        base: Color32::from_rgb(116, 0, 150),
                        active: Color32::BLACK,
                        selected: false,
                        enabled: true,
                    },
                );
            }));
        }
        let mut output = output.unwrap();
        fn has_digit(shape: &egui::Shape) -> bool {
            match shape {
                egui::Shape::Text(text) => text.galley.text() == "1",
                egui::Shape::Vec(shapes) => shapes.iter().any(has_digit),
                _ => false,
            }
        }
        assert!(output.shapes.iter().any(|shape| has_digit(&shape.shape)));
        output.textures_delta.clear();
    }

    #[test]
    fn full_canvas_uses_visible_internal_rows() {
        for size in [vec2(1000.0, 620.0), vec2(640.0, 380.0), vec2(160.0, 100.0)] {
            let canvas = Rect::from_min_size(pos2(30.0, 120.0), size);
            assert_layout(canvas, canvas);
        }
    }

    #[test]
    fn tiny_selections_and_all_corners_keep_every_button_visible_and_separate() {
        let canvas = Rect::from_min_size(pos2(30.0, 120.0), vec2(640.0, 380.0));
        for size in [Vec2::splat(2.0), vec2(80.0, 60.0), vec2(620.0, 360.0)] {
            for min in [
                canvas.min,
                canvas.max - size,
                pos2(canvas.left(), canvas.bottom() - size.y),
                pos2(canvas.right() - size.x, canvas.top()),
                canvas.center() - size / 2.0,
            ] {
                assert_layout(Rect::from_min_size(min, size), canvas);
            }
        }
    }

    #[test]
    fn follows_bottom_right_top_left_order_without_covering_selection() {
        let canvas = Rect::from_min_size(egui::Pos2::ZERO, vec2(1000.0, 620.0));
        let selection = Rect::from_center_size(canvas.center(), vec2(112.0, 112.0));
        let buttons = assert_layout(selection, canvas);
        assert!(
            buttons[..3]
                .iter()
                .all(|rect| rect.top() > selection.bottom())
        );
        assert!(
            buttons[3..6]
                .iter()
                .all(|rect| rect.left() > selection.right())
        );
        assert!(
            buttons[6..9]
                .iter()
                .all(|rect| rect.bottom() < selection.top())
        );
        assert!(
            buttons[9..12]
                .iter()
                .all(|rect| rect.right() < selection.left())
        );
        assert!(
            buttons[12..17]
                .iter()
                .all(|rect| rect.top() > buttons[0].bottom())
        );
        assert!(buttons.iter().all(|rect| !rect.intersects(selection)));
    }

    #[test]
    fn settings_is_a_full_height_left_overlay_with_bounded_width() {
        for size in [vec2(640.0, 380.0), vec2(160.0, 100.0)] {
            let canvas = Rect::from_min_size(pos2(30.0, 120.0), size);
            let panel = settings_rect(canvas);
            assert!(canvas.contains_rect(panel));
            assert_eq!(panel.min, canvas.min);
            assert_eq!(panel.height(), canvas.height());
            assert_eq!(panel.width(), 240.0_f32.min(canvas.width()));
        }
    }
}
