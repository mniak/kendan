#![forbid(unsafe_code)]

pub mod dpr;
pub mod geometry;
pub mod monitor_focus;
pub mod resize_handles;

pub use geometry::{Point, Rect, Size};
