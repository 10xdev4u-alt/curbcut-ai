//! Hit-testing: which overlay target owns a delivered point.
//!
//! [`crate::hit::target_at`] walks a fitted target list in paint order and
//! returns the last target whose rectangle contains the point, so the topmost
//! drawn surface wins. Edges are half-open through
//! [`curbcut_core::types::Rect::contains`]: the left and top edges are inside,
//! the right and bottom edges are outside. A target with zero area never hits,
//! and an empty list yields `None`.
//!
//! This decides only which surface owns a point the platform has already
//! delivered. See [`../../../docs/HIT_TESTING.md`](../../../docs/HIT_TESTING.md).

use curbcut_core::types::Point;

use crate::targets::FittedTarget;

/// Returns the topmost target that contains `point`.
///
/// `targets` is in paint order: index `0` is painted first, and each later
/// entry is painted over the ones before it. The last entry whose fitted
/// rectangle contains the point therefore wins. An earlier target paints under
/// a later one, so it never wins a point the later target also covers.
///
/// Zero-area targets never hit: [`curbcut_core::types::Rect::contains`]
/// excludes the right and bottom edges, so a target with a zero width or height
/// has no interior.
///
/// Returns `None` when the list is empty or no target contains the point.
pub fn target_at(point: Point, targets: &[FittedTarget]) -> Option<&FittedTarget> {
    targets
        .iter()
        .rev()
        .find(|target| target.rect().contains(point))
}

#[cfg(test)]
mod tests;
