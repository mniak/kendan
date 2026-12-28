use eframe::egui::{Color32, Pos2, Rect, Vec2, pos2, vec2};

pub(crate) const CANVAS_SIZE: Vec2 = vec2(1000.0, 620.0);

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
    Ellipse,
}

impl Tool {
    pub const ALL: [(Self, &'static str); 6] = [
        (Self::Select, "Select (V)"),
        (Self::Pencil, "Pencil (P)"),
        (Self::Line, "Line (D)"),
        (Self::Arrow, "Arrow (A)"),
        (Self::Rectangle, "Rect (R)"),
        (Self::Ellipse, "Ellipse (C)"),
    ];
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Annotation {
    pub tool: Tool,
    pub points: Vec<Pos2>,
    pub color: Color32,
    pub thickness: f32,
}

impl Annotation {
    pub fn update(&mut self, position: Pos2) {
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
        if self.tool == Tool::Pencil {
            return !self.points.is_empty();
        }
        let delta = self.points[1] - self.points[0];
        match self.tool {
            Tool::Rectangle | Tool::Ellipse => delta.x.abs() >= 1.0 && delta.y.abs() >= 1.0,
            Tool::Line | Tool::Arrow => delta.length() >= 1.0,
            _ => false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Document {
    pub selection: Option<Rect>,
    pub annotations: Vec<Annotation>,
}

pub(crate) struct History {
    pub document: Document,
    undo: Vec<Document>,
    redo: Vec<Document>,
    limit: usize,
}

impl History {
    pub fn new(limit: u16) -> Self {
        Self {
            document: Document::default(),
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
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some(previous) = self.undo.pop() {
            self.redo
                .push(std::mem::replace(&mut self.document, previous));
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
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

pub(crate) fn move_selection(rect: Rect, delta: Vec2) -> Rect {
    rect.translate(vec2(
        delta.x.clamp(-rect.min.x, CANVAS_SIZE.x - rect.max.x),
        delta.y.clamp(-rect.min.y, CANVAS_SIZE.y - rect.max.y),
    ))
}

pub(crate) enum GestureKind {
    Select,
    Move(Rect),
    Resize(Rect, Handle),
    Draw,
}

pub(crate) struct Gesture {
    pub start: Pos2,
    pub kind: GestureKind,
    pub document: Document,
}

impl Gesture {
    pub fn update(&mut self, position: Pos2) {
        let position = canvas_bounds().clamp(position);
        match self.kind {
            GestureKind::Select => {
                self.document.selection = Some(Rect::from_two_pos(self.start, position));
            }
            GestureKind::Move(rect) => {
                self.document.selection = Some(move_selection(rect, position - self.start));
            }
            GestureKind::Resize(rect, handle) => {
                self.document.selection = Some(handle.resize(rect, position));
            }
            GestureKind::Draw => {
                if let Some(annotation) = self.document.annotations.last_mut() {
                    annotation.update(position);
                }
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
            _ => {
                let selection = self.document.selection?;
                if selection.width() < 2.0 || selection.height() < 2.0 {
                    return None;
                }
                self.document.selection = Some(selection.intersect(canvas_bounds()));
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
        }
    }

    #[test]
    fn whole_gesture_is_one_undo_step_and_redo_restores_style_and_points() {
        let mut history = History::default();
        let mut gesture = Gesture {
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
