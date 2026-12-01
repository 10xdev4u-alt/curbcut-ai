//! Tests for hit-testing.

use curbcut_core::prop::{self, Rng};
use curbcut_core::types::{Point, Rect};

use super::*;
use crate::targets::{Target, TargetId, TargetLayout};

/// A fitted target inside a roomy layout.
///
/// The rectangle is at least the 60 px minimum and inside the bounds, so
/// `fit` returns it unchanged.
fn fitted(id: u64, x: i32, y: i32, width: u32, height: u32) -> FittedTarget {
    fit_in(
        id,
        Rect::new(x, y, width, height),
        Rect::new(0, 0, 10_000, 10_000),
    )
}

/// Fits one target inside `bounds`.
fn fit_in(id: u64, rect: Rect, bounds: Rect) -> FittedTarget {
    TargetLayout::default().fit(Target::new(TargetId(id), rect), bounds)
}

/// The id of the target `target_at` returned, if any.
fn hit_id(point: Point, targets: &[FittedTarget]) -> Option<u64> {
    target_at(point, targets).map(|target| target.id().get())
}

#[test]
fn the_topmost_of_three_overlapping_targets_wins() {
    let targets = [
        fitted(1, 0, 0, 100, 100),
        fitted(2, 20, 20, 100, 100),
        fitted(3, 40, 40, 100, 100),
    ];

    assert_eq!(hit_id(Point::new(50, 50), &targets), Some(3));
    assert_eq!(
        hit_id(Point::new(25, 25), &targets),
        Some(2),
        "two targets cover this point; the later one is on top"
    );
    assert_eq!(
        hit_id(Point::new(5, 5), &targets),
        Some(1),
        "only the first target covers this point"
    );
}

#[test]
fn a_later_target_wins_a_tie_on_the_same_rectangle() {
    let targets = [fitted(1, 100, 100, 60, 60), fitted(2, 100, 100, 60, 60)];

    assert_eq!(hit_id(Point::new(120, 120), &targets), Some(2));
}

#[test]
fn the_right_and_bottom_edges_are_outside() {
    let targets = [fitted(1, 10, 10, 60, 60)];

    assert_eq!(hit_id(Point::new(10, 10), &targets), Some(1));
    assert_eq!(hit_id(Point::new(69, 69), &targets), Some(1));
    assert_eq!(
        hit_id(Point::new(70, 50), &targets),
        None,
        "x + width is outside"
    );
    assert_eq!(
        hit_id(Point::new(50, 70), &targets),
        None,
        "y + height is outside"
    );
    assert_eq!(hit_id(Point::new(9, 50), &targets), None);
    assert_eq!(hit_id(Point::new(50, 9), &targets), None);
}

#[test]
fn a_zero_area_target_is_never_hit() {
    let targets = [
        fitted(1, 0, 0, 0, 60),
        fitted(2, 0, 0, 60, 0),
        fitted(3, 0, 0, 0, 0),
    ];

    for target in &targets {
        assert!(target.rect().is_empty(), "the fixture must have zero area");
    }
    assert_eq!(hit_id(Point::new(0, 0), &targets), None);
    assert_eq!(hit_id(Point::new(30, 30), &targets), None);
}

#[test]
fn an_empty_target_list_returns_none() {
    assert!(target_at(Point::new(0, 0), &[]).is_none());
    assert!(target_at(Point::new(i32::MAX, i32::MAX), &[]).is_none());
}

#[test]
fn a_point_outside_every_target_returns_none() {
    let targets = [fitted(1, 0, 0, 60, 60), fitted(2, 200, 200, 60, 60)];

    assert_eq!(hit_id(Point::new(-1, -1), &targets), None);
    assert_eq!(hit_id(Point::new(100, 100), &targets), None);
    assert_eq!(hit_id(Point::new(1000, 1000), &targets), None);
}

#[test]
fn extreme_coordinates_are_handled_without_overflow() {
    let bounds = Rect::new(i32::MIN, i32::MIN, u32::MAX, u32::MAX);
    let targets = [fit_in(1, bounds, bounds)];

    assert_eq!(
        hit_id(Point::new(i32::MIN, i32::MIN), &targets),
        Some(1),
        "the top-left corner is inside"
    );
    assert_eq!(hit_id(Point::new(0, 0), &targets), Some(1));
    assert_eq!(
        hit_id(Point::new(i32::MAX - 1, i32::MAX - 1), &targets),
        Some(1)
    );
    assert_eq!(
        hit_id(Point::new(i32::MAX, i32::MAX), &targets),
        None,
        "the saturated edge is still exclusive"
    );
    assert_eq!(hit_id(Point::new(i32::MAX, 0), &targets), None);
}

/// A generated rectangle: a non-negative position and a size from zero up.
fn random_rect(rng: &mut Rng) -> Rect {
    let width = rng.between(0, 400) as u32;
    let height = rng.between(0, 400) as u32;
    let x = rng.between(0, 800) as i32;
    let y = rng.between(0, 800) as i32;
    Rect::new(x, y, width, height)
}

#[test]
fn every_sampled_point_returns_the_last_containing_target() {
    let cases = prop::case_budget("CURBCUT_PROP_CASES", prop::DEFAULT_CASES);
    let layout = TargetLayout::default();
    let bounds = Rect::new(0, 0, 1_000, 1_000);
    let mut hits = 0_u64;
    prop::run(0x0690_0000, cases, |rng, _| {
        let count = rng.between(0, 8) as usize;
        let mut targets = Vec::with_capacity(count);
        for index in 0..count {
            let rect = random_rect(rng);
            targets.push(layout.fit(Target::new(TargetId(index as u64), rect), bounds));
        }
        for _ in 0..8 {
            let point = Point::new(rng.between(0, 1_200) as i32, rng.between(0, 1_200) as i32);
            let expected = targets
                .iter()
                .rposition(|target| target.rect().contains(point))
                .map(|index| targets[index].id().get());
            let actual = hit_id(point, &targets);
            if actual != expected {
                return Err("target_at did not return the last containing target".to_string());
            }
            if actual.is_some() {
                hits += 1;
            }
        }
        Ok(())
    })
    .expect("every sampled point returns the last containing target");
    if cases > 0 {
        assert!(hits > 0, "the property never exercised a hit");
    }
}

#[test]
fn the_documented_rules_match_the_code() {
    let doc = include_str!("../../../../docs/HIT_TESTING.md");
    for phrase in [
        "topmost",
        "last painted",
        "half-open",
        "zero area",
        "platform",
        "delivered at all",
    ] {
        assert!(
            doc.contains(phrase),
            "docs/HIT_TESTING.md does not state `{phrase}`"
        );
    }
}
