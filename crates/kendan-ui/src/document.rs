use eframe::egui::{Color32, Pos2, Rect, Vec2, pos2, vec2};

pub(crate) const CANVAS_SIZE: Vec2 = vec2(1000.0, 620.0);

#[cfg(test)]
pub(crate) fn canvas_bounds() -> Rect {
    Rect::from_min_size(Pos2::ZERO, CANVAS_SIZE)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tool {
    #[default]
    Select,
    Pencil,
    Line,
    Arrow,
    Rectangle,
    FilledRectangle,
    Marker,
    Invert,
    Ellipse,
    Blur,
    Pixelate,
    Number,
    Text,
}

impl Tool {
    pub const ALL: [(Self, &'static str); 13] = [
        (Self::Select, "Select (V)"),
        (Self::Pencil, "Pencil (P)"),
        (Self::Line, "Line (D)"),
        (Self::Arrow, "Arrow (A)"),
        (Self::Rectangle, "Rect (R)"),
        (Self::FilledRectangle, "Filled rectangle"),
        (Self::Marker, "Marker (M)"),
        (Self::Invert, "Invert (I)"),
        (Self::Ellipse, "Ellipse (C)"),
        (Self::Blur, "Gaussian blur (B)"),
        (Self::Pixelate, "Pixelate (B)"),
        (Self::Number, "Number stamp (N)"),
        (Self::Text, "Text (T); double-click to edit"),
    ];
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Annotation {
    pub tool: Tool,
    pub points: Vec<Pos2>,
    pub color: Color32,
    pub thickness: f32,
    pub number: Option<u32>,
    pub text: Option<String>,
    pub style: AnnotationStyle,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct AnnotationStyle {
    pub curved: bool,
    pub reverse: bool,
    pub counter_outline: bool,
}

impl Annotation {
    pub fn update(&mut self, position: Pos2) {
        if self.tool == Tool::Text {
            return;
        }
        if self.tool == Tool::Pencil {
            if self
                .points
                .last()
                .is_none_or(|last| last.distance(position) >= 0.5)
            {
                self.points.push(position);
            }
        } else {
            self.points[1] = position;
        }
    }

    pub fn is_valid(&self) -> bool {
        if self.tool == Tool::Text {
            return !self.points.is_empty()
                && self
                    .text
                    .as_ref()
                    .is_some_and(|text| !text.trim().is_empty());
        }
        if self.tool == Tool::Pencil {
            return !self.points.is_empty();
        }
        let delta = self.points[1] - self.points[0];
        match self.tool {
            Tool::Rectangle
            | Tool::FilledRectangle
            | Tool::Invert
            | Tool::Ellipse
            | Tool::Blur
            | Tool::Pixelate => delta.x.abs() >= 1.0 && delta.y.abs() >= 1.0,
            Tool::Number => self.number.is_some_and(|number| number > 0),
            Tool::Line | Tool::Arrow | Tool::Marker => delta.length() >= 1.0,
            _ => false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Document {
    pub selection: Option<Rect>,
    pub annotations: Vec<Annotation>,
}

impl Document {
    pub fn next_number(&self) -> Option<u32> {
        self.annotations
            .iter()
            .filter_map(|annotation| annotation.number)
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .map(|number| number.min(999))
    }
}

pub(crate) struct History {
    pub document: Document,
    pub revision: u64,
    undo: Vec<Document>,
    redo: Vec<Document>,
    limit: usize,
}

impl History {
    pub fn new(limit: u16) -> Self {
        Self {
            document: Document::default(),
            revision: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            limit: usize::from(limit),
        }
    }

    pub fn commit(&mut self, next: Document) {
        if next == self.document {
            return;
        }
        self.undo.push(std::mem::replace(&mut self.document, next));
        if self.limit > 0 && self.undo.len() > self.limit {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some(previous) = self.undo.pop() {
            self.revision = self.revision.wrapping_add(1);
            self.redo
                .push(std::mem::replace(&mut self.document, previous));
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.revision = self.revision.wrapping_add(1);
            self.undo.push(std::mem::replace(&mut self.document, next));
        }
    }
}

impl Default for History {
    fn default() -> Self {
        Self::new(100)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Handle {
    pub x: i8,
    pub y: i8,
}

impl Handle {
    pub const ALL: [Self; 8] = [
        Self { x: -1, y: -1 },
        Self { x: 1, y: -1 },
        Self { x: -1, y: 1 },
        Self { x: 1, y: 1 },
        Self { x: -1, y: 0 },
        Self { x: 1, y: 0 },
        Self { x: 0, y: -1 },
        Self { x: 0, y: 1 },
    ];

    pub fn position(self, rect: Rect) -> Pos2 {
        pos2(
            rect.center().x + f32::from(self.x) * rect.width() / 2.0,
            rect.center().y + f32::from(self.y) * rect.height() / 2.0,
        )
    }

    pub fn resize(self, rect: Rect, position: Pos2) -> Rect {
        let mut min = rect.min;
        let mut max = rect.max;
        match self.x {
            -1 => min.x = position.x,
            1 => max.x = position.x,
            _ => (),
        }
        match self.y {
            -1 => min.y = position.y,
            1 => max.y = position.y,
            _ => (),
        }
        Rect::from_two_pos(min, max)
    }
}

pub(crate) fn move_selection(rect: Rect, delta: Vec2, bounds: Rect) -> Rect {
    rect.translate(vec2(
        delta
            .x
            .clamp(bounds.min.x - rect.min.x, bounds.max.x - rect.max.x),
        delta
            .y
            .clamp(bounds.min.y - rect.min.y, bounds.max.y - rect.max.y),
    ))
}

pub(crate) enum GestureKind {
    Select,
    Move(Rect),
    Resize(Rect, Handle),
    Draw,
    ObjectMove(usize, Vec<Pos2>),
    ObjectEnd(usize, usize),
}

pub(crate) struct Gesture {
    pub bounds: Rect,
    pub revision: u64,
    pub start: Pos2,
    pub kind: GestureKind,
    pub document: Document,
}

impl Gesture {
    pub fn update(&mut self, position: Pos2) {
        let position = self.bounds.clamp(position);
        match &self.kind {
            GestureKind::Select => {
                self.document.selection = Some(Rect::from_two_pos(self.start, position));
            }
            GestureKind::Move(rect) => {
                self.document.selection =
                    Some(move_selection(*rect, position - self.start, self.bounds));
            }
            GestureKind::Resize(rect, handle) => {
                self.document.selection = Some(handle.resize(*rect, position));
            }
            GestureKind::Draw => {
                if let Some(annotation) = self.document.annotations.last_mut() {
                    annotation.update(position);
                    self.revision = self.revision.wrapping_add(1);
                }
            }
            GestureKind::ObjectMove(index, points) => {
                self.document.annotations[*index].points = points
                    .iter()
                    .map(|point| *point + (position - self.start))
                    .collect();
                self.revision = self.revision.wrapping_add(1);
            }
            GestureKind::ObjectEnd(index, end) => {
                self.document.annotations[*index].points[*end] = position;
                self.revision = self.revision.wrapping_add(1);
            }
        }
    }

    pub fn finish(mut self) -> Option<Document> {
        match self.kind {
            GestureKind::Draw => {
                if !self.document.annotations.last()?.is_valid() {
                    return None;
                }
            }
            GestureKind::ObjectMove(index, _) | GestureKind::ObjectEnd(index, _) => {
                if !self.document.annotations[index].is_valid() {
                    return None;
                }
            }
            _ => {
                let selection = self.document.selection?;
                if selection.width() < 1.0 || selection.height() < 1.0 {
                    return None;
                }
                self.document.selection = Some(selection.intersect(self.bounds));
            }
        }
        Some(self.document)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke() -> Annotation {
        Annotation {
            tool: Tool::Pencil,
            points: vec![pos2(20.0, 30.0)],
            color: Color32::RED,
            thickness: 4.0,
            number: None,
            text: None,
            style: Default::default(),
        }
    }

    #[test]
    fn numbered_stamps_follow_document_undo_redo_clear_and_branching() {
        let mut history = History::default();
        let stamp = |number| Annotation {
            tool: Tool::Number,
            points: vec![pos2(20.0, 30.0); 2],
            color: Color32::RED,
            thickness: 4.0,
            number: Some(number),
            text: None,
            style: Default::default(),
        };
        for number in 1..=3 {
            assert_eq!(history.document.next_number(), Some(number));
            let mut next = history.document.clone();
            next.annotations.push(stamp(number));
            history.commit(next);
        }
        history.undo();
        assert_eq!(history.document.next_number(), Some(3));
        history.redo();
        assert_eq!(history.document.next_number(), Some(4));
        history.undo();
        let mut next = history.document.clone();
        next.annotations.push(stamp(3));
        next.annotations.last_mut().unwrap().color = Color32::BLUE;
        history.commit(next);
        assert!(!history.can_redo());
        let mut empty = history.document.clone();
        empty.annotations.clear();
        history.commit(empty);
        assert_eq!(history.document.next_number(), Some(1));
        history.undo();
        assert_eq!(history.document.next_number(), Some(4));
    }

    #[test]
    fn stamp_click_is_valid_and_drag_updates_pointer_not_bubble() {
        let mut stamp = Annotation {
            tool: Tool::Number,
            points: vec![pos2(20.0, 30.0); 2],
            color: Color32::RED,
            thickness: 4.0,
            number: Some(1),
            text: None,
            style: Default::default(),
        };
        assert!(stamp.is_valid());
        stamp.update(pos2(70.0, 80.0));
        assert_eq!(stamp.points, vec![pos2(20.0, 30.0), pos2(70.0, 80.0)]);
    }

    #[test]
    fn whole_gesture_is_one_undo_step_and_redo_restores_style_and_points() {
        let mut history = History::default();
        let mut gesture = Gesture {
            bounds: canvas_bounds(),
            revision: 0,
            start: pos2(20.0, 30.0),
            kind: GestureKind::Draw,
            document: Document {
                annotations: vec![stroke()],
                ..Default::default()
            },
        };
        for x in 21..100 {
            gesture.update(pos2(x as f32, 35.0));
        }
        assert!(!history.can_undo());
        let final_document = gesture.finish().unwrap();
        history.commit(final_document.clone());
        history.undo();
        assert_eq!(history.document, Document::default());
        assert!(!history.can_undo());
        history.redo();
        assert_eq!(history.document, final_document);
        assert!(!history.can_redo());
    }

    #[test]
    fn new_branch_discards_redo_but_noop_preserves_it() {
        let mut history = History::default();
        let annotated = Document {
            annotations: vec![stroke()],
            ..Default::default()
        };
        history.commit(annotated.clone());
        history.undo();
        history.commit(Document::default());
        assert!(history.can_redo());
        let selected = Document {
            selection: Some(Rect::from_min_size(pos2(10.0, 15.0), vec2(100.0, 80.0))),
            ..Default::default()
        };
        history.commit(selected.clone());
        assert!(!history.can_redo());
        history.redo();
        assert_eq!(history.document, selected);
        history.undo();
        assert_eq!(history.document, Document::default());
        history.redo();
        assert_eq!(history.document, selected);
        assert_ne!(history.document, annotated);
    }

    #[test]
    fn selection_move_is_bounded_and_does_not_move_annotations() {
        let rect = Rect::from_min_size(pos2(50.0, 50.0), vec2(200.0, 100.0));
        let mut gesture = Gesture {
            bounds: canvas_bounds(),
            revision: 0,
            start: rect.center(),
            kind: GestureKind::Move(rect),
            document: Document {
                selection: Some(rect),
                annotations: vec![stroke()],
            },
        };
        gesture.update(pos2(2000.0, 2000.0));
        let result = gesture.finish().unwrap();
        let moved = result.selection.unwrap();
        assert_eq!(moved.max, canvas_bounds().max);
        assert_eq!(moved.size(), rect.size());
        assert_eq!(result.annotations, vec![stroke()]);
    }

    #[test]
    fn cancelled_and_degenerate_gestures_do_not_change_history() {
        let mut history = History::default();
        history.commit(Document {
            annotations: vec![stroke()],
            ..Default::default()
        });
        let before = history.document.clone();
        let gesture = Gesture {
            bounds: canvas_bounds(),
            revision: 0,
            start: pos2(40.0, 40.0),
            kind: GestureKind::Select,
            document: Document {
                selection: Some(Rect::from_min_size(pos2(40.0, 40.0), Vec2::ZERO)),
                ..before.clone()
            },
        };
        assert!(gesture.finish().is_none());
        assert_eq!(history.document, before);
        history.undo();
        assert_eq!(history.document, Document::default());
    }

    #[test]
    fn clear_and_cancel_selection_are_independently_undoable() {
        let original = Document {
            selection: Some(Rect::from_min_size(pos2(10.0, 10.0), vec2(80.0, 90.0))),
            annotations: vec![stroke()],
        };
        let mut history = History::default();
        history.commit(original.clone());
        let mut cleared = original.clone();
        cleared.annotations.clear();
        history.commit(cleared.clone());
        history.commit(Document::default());
        history.undo();
        assert_eq!(history.document, cleared);
        history.undo();
        assert_eq!(history.document, original);
    }

    #[test]
    fn undo_limit_keeps_latest_steps_and_zero_is_unlimited() {
        for (limit, expected_steps) in [(2, 2), (0, 5)] {
            let mut history = History::new(limit);
            for count in 1..=5 {
                history.commit(Document {
                    annotations: vec![stroke(); count],
                    ..Default::default()
                });
            }
            let mut steps = 0;
            while history.can_undo() {
                history.undo();
                steps += 1;
            }
            assert_eq!(steps, expected_steps);
            assert_eq!(history.document.annotations.len(), 5 - expected_steps);
        }
    }
}
