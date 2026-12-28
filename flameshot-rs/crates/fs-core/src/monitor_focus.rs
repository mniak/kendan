use crate::geometry::{Point, Rect};

pub fn monitor_index_at(monitors: &[Rect], global_pos: Point) -> Option<usize> {
    monitors.iter().position(|rect| rect.contains(global_pos))
}

pub fn monitor_without_picker(
    follow_cursor: bool,
    cursor_pos: Option<Point>,
    monitors: &[Rect],
) -> Option<usize> {
    if follow_cursor {
        monitor_index_at(monitors, cursor_pos?)
    } else {
        None
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActiveMonitorTracker {
    count: usize,
    active: Option<usize>,
    latched: bool,
}

impl ActiveMonitorTracker {
    pub fn new(monitor_count: usize, initial_monitor: Option<usize>) -> Self {
        Self {
            count: monitor_count,
            active: initial_monitor.filter(|&index| index < monitor_count),
            latched: false,
        }
    }

    pub fn active_monitor(&self) -> Option<usize> {
        self.active
    }
    pub fn monitor_count(&self) -> usize {
        self.count
    }
    pub fn is_latched(&self) -> bool {
        self.latched
    }

    pub fn should_switch_to(&self, monitor: Option<usize>) -> bool {
        !self.latched && monitor.is_some_and(|index| index < self.count) && monitor != self.active
    }

    pub fn pointer_at(&mut self, monitor: Option<usize>) -> bool {
        if !self.should_switch_to(monitor) {
            return false;
        }
        self.active = monitor;
        true
    }

    pub fn pointer_left(&mut self, _monitor: Option<usize>) -> bool {
        false
    }

    pub fn begin_editing(&mut self, monitor: Option<usize>) {
        if self.latched {
            return;
        }
        if monitor.is_some_and(|index| index < self.count) {
            self.active = monitor;
        }
        self.latched = true;
    }
}
