//! Ported from tests/tst_monitorfocus.cpp and src/utils/monitorfocus.{cpp,h}.
#![forbid(unsafe_code)]

use kendan_core::monitor_focus::{ActiveMonitorTracker, monitor_index_at, monitor_without_picker};
use kendan_core::{Point, Rect};

fn layout() -> [Rect; 2] {
    [
        Rect::new(1920, 0, 2560, 1440),
        Rect::new(0, 360, 1920, 1080),
    ]
}

#[test]
fn lookup_obeys_gaps_and_exclusive_edges() {
    for (point, expected) in [
        (Point::new(2000, 100), Some(0)),
        (Point::new(100, 800), Some(1)),
        (Point::new(100, 100), None),
        (Point::new(1919, 800), Some(1)),
        (Point::new(1920, 800), Some(0)),
        (Point::new(4479, 1439), Some(0)),
        (Point::new(4480, 1439), None),
        (Point::new(2000, 1440), None),
        (Point::new(99999, 99999), None),
        (Point::new(-50, -50), None),
    ] {
        assert_eq!(monitor_index_at(&layout(), point), expected);
    }
    assert_eq!(monitor_index_at(&[], Point::default()), None);
}

#[test]
fn negative_origins_and_overlapping_monitors_use_first_match() {
    let monitors = [
        Rect::new(-1920, -1080, 1920, 1080),
        Rect::new(0, -1080, 1920, 1080),
        Rect::new(-100, -100, 200, 200),
    ];
    assert_eq!(
        monitor_index_at(&monitors, Point::new(-1920, -1080)),
        Some(0)
    );
    assert_eq!(monitor_index_at(&monitors, Point::new(-1, -1)), Some(0));
    assert_eq!(monitor_index_at(&monitors, Point::new(0, -1)), Some(1));
    assert_eq!(monitor_index_at(&monitors, Point::new(0, 0)), Some(2));
    assert_eq!(monitor_index_at(&[Rect::default()], Point::default()), None);
}

#[test]
fn picker_is_skipped_only_for_known_cursor_on_monitor() {
    for (follow, cursor, expected) in [
        (true, Some(Point::new(2000, 100)), Some(0)),
        (true, Some(Point::new(100, 800)), Some(1)),
        (true, None, None),
        (true, Some(Point::new(100, 100)), None),
        (false, Some(Point::new(2000, 100)), None),
    ] {
        assert_eq!(monitor_without_picker(follow, cursor, &layout()), expected);
    }
}

#[test]
fn tracker_switches_on_enter_and_retains_active_on_leave_or_unknown() {
    let mut tracker = ActiveMonitorTracker::new(2, None);
    assert_eq!(tracker.active_monitor(), None);
    assert_eq!(tracker.monitor_count(), 2);
    assert!(!tracker.is_latched());
    assert!(tracker.pointer_at(Some(0)));
    assert_eq!(tracker.active_monitor(), Some(0));
    assert!(!tracker.pointer_at(Some(0)));
    assert!(tracker.should_switch_to(Some(1)));
    assert!(!tracker.should_switch_to(Some(0)));
    assert!(!tracker.should_switch_to(None));
    assert!(!tracker.should_switch_to(Some(2)));
    assert!(tracker.pointer_at(Some(1)));
    for index in [None, Some(7), Some(usize::MAX)] {
        assert!(!tracker.pointer_at(index));
        assert_eq!(tracker.active_monitor(), Some(1));
    }
    assert!(!tracker.pointer_left(Some(1)));
    assert_eq!(tracker.active_monitor(), Some(1));
}

#[test]
fn first_edit_permanently_latches_and_recovers_a_lost_enter() {
    for (pressed, expected) in [(None, Some(1)), (Some(0), Some(0)), (Some(7), Some(1))] {
        let mut tracker = ActiveMonitorTracker::new(2, None);
        tracker.pointer_at(Some(1));
        tracker.begin_editing(pressed);
        assert!(tracker.is_latched());
        assert_eq!(tracker.active_monitor(), expected);
        for index in [None, Some(0), Some(1), Some(2)] {
            assert!(!tracker.should_switch_to(index));
            assert!(!tracker.pointer_at(index));
            assert!(!tracker.pointer_left(index));
            tracker.begin_editing(index);
            assert_eq!(tracker.active_monitor(), expected);
        }
    }
}

#[test]
fn tracker_validates_initial_monitor_and_can_latch_without_one() {
    let single = ActiveMonitorTracker::new(1, Some(0));
    assert!(!single.should_switch_to(Some(0)));
    assert!(!single.should_switch_to(Some(1)));
    assert_eq!(ActiveMonitorTracker::new(1, Some(1)).active_monitor(), None);
    let mut empty = ActiveMonitorTracker::new(0, Some(0));
    assert_eq!(empty.active_monitor(), None);
    assert!(!empty.pointer_at(Some(0)));
    empty.begin_editing(None);
    assert!(empty.is_latched());
    assert_eq!(empty.active_monitor(), None);
}
