//! A region that holds no addressable pixel is always re-analyzed.
//!
//! `docs/STABILITY.md` says `should_reanalyze(rect)` is `false` only when a
//! live track covers the region, and a region holding no pixel has nothing a
//! track can cover. `Rect::is_empty` catches a zero width or height but not a
//! rect that starts at `i32::MAX`: its saturated `right()` equals its own `x`,
//! so every point fails `Rect::contains`, yet a track whose right edge
//! saturates at `i32::MAX` was reported as covering it.

use curbcut_a11y::stability::{Observation, StabilityConfig, StabilityTracker};
use curbcut_core::types::Rect;

fn tracker_with(rect: Rect) -> StabilityTracker {
    let mut tracker = StabilityTracker::new(StabilityConfig::new(0.3, 5, true, 100.0));
    tracker.update(1, &[Observation::new(rect, 7, 1.0)]);
    tracker
}

/// A region at `x = i32::MAX` has a positive area but no addressable pixel.
#[test]
fn a_region_at_the_coordinate_limit_is_reanalyzed() {
    let tracker = tracker_with(Rect::new(i32::MAX - 10, 0, 10, 10));
    assert!(tracker.should_reanalyze(Rect::new(i32::MAX, 0, 1, 10)));
    assert!(tracker.should_reanalyze(Rect::new(i32::MAX, 0, 5, 10)));
}

/// The same on the vertical axis.
#[test]
fn a_region_at_the_bottom_coordinate_limit_is_reanalyzed() {
    let tracker = tracker_with(Rect::new(0, i32::MAX - 10, 10, 10));
    assert!(tracker.should_reanalyze(Rect::new(0, i32::MAX, 10, 1)));
}

/// The last addressable column inside the track is covered, so it is not
/// re-analyzed. This is the control that keeps the fix from rejecting real
/// coverage at the limit.
#[test]
fn the_last_addressable_column_is_covered() {
    let tracker = tracker_with(Rect::new(i32::MAX - 10, 0, 10, 10));
    assert!(!tracker.should_reanalyze(Rect::new(i32::MAX - 1, 0, 1, 10)));
}

/// An empty region is still re-analyzed, as it was before.
#[test]
fn an_empty_region_is_reanalyzed() {
    let tracker = tracker_with(Rect::new(0, 0, 100, 100));
    assert!(tracker.should_reanalyze(Rect::new(10, 10, 0, 10)));
    assert!(tracker.should_reanalyze(Rect::new(10, 10, 10, 0)));
}

/// A partially covered region is re-analyzed.
#[test]
fn a_partially_covered_region_is_reanalyzed() {
    let tracker = tracker_with(Rect::new(0, 0, 100, 100));
    assert!(tracker.should_reanalyze(Rect::new(90, 0, 20, 10)));
}

/// A fully covered region is not.
#[test]
fn a_fully_covered_region_is_not_reanalyzed() {
    let tracker = tracker_with(Rect::new(0, 0, 100, 100));
    assert!(!tracker.should_reanalyze(Rect::new(10, 10, 20, 20)));
}
