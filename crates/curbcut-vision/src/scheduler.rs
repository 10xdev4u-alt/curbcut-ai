//! Motion-aware frame scheduling.
//!
//! The scheduler decides which frames are worth a model call. It never sees
//! pixels: it compares [`MotionSignature`]s, which are fixed-size samples.
//!
//! Rules:
//!
//! - A protected frame is never analyzed and never advances the motion baseline
//!   or the coalescing window, though the `offered` and `protected` counters
//!   still rise.
//! - A frame whose motion against the previous frame is below the threshold is
//!   skipped.
//! - A moving frame inside the coalescing window is skipped, so a burst of
//!   motion produces one analysis instead of one per frame.
//! - The first frame after a quiet period is analyzed.
//!
//! The scheduler is deterministic: it reads `FrameMeta::captured_at`, never the
//! wall clock, and it holds no interior mutability.

use std::fmt;
use std::time::Duration;

use crate::frame::VisionFrame;
use crate::motion::MotionSignature;

/// The default motion threshold: 8% of the sampled bytes changed.
pub const DEFAULT_MOTION_THRESHOLD: f32 = 0.08;

/// The default coalescing window.
pub const DEFAULT_COALESCE: Duration = Duration::from_millis(500);

/// Why a frame was not analyzed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    /// The frame is protected and must never reach a model.
    Protected,
    /// Motion against the previous frame is below the threshold.
    Static,
    /// Motion is above the threshold, but a recent frame was already analyzed.
    Coalesced,
}

impl fmt::Display for SkipReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Protected => write!(f, "protected"),
            Self::Static => write!(f, "static"),
            Self::Coalesced => write!(f, "coalesced"),
        }
    }
}

/// Content-free counters for a scheduler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SchedulerStats {
    /// Frames offered to the scheduler.
    pub offered: u64,
    /// Frames sent to the models.
    pub analyzed: u64,
    /// Frames skipped because they were protected.
    pub protected: u64,
    /// Frames skipped because they were static.
    pub r#static: u64,
    /// Frames skipped because they were coalesced.
    pub coalesced: u64,
}

/// Decides whether a frame should be analyzed.
#[derive(Debug, Clone)]
pub struct Scheduler {
    threshold: f32,
    coalesce: Duration,
    previous: Option<MotionSignature>,
    last_analyzed_at: Option<Duration>,
    stats: SchedulerStats,
}

impl Default for Scheduler {
    fn default() -> Self {
        Self::new(DEFAULT_MOTION_THRESHOLD, DEFAULT_COALESCE)
    }
}

impl Scheduler {
    /// A scheduler with an explicit threshold and coalescing window.
    ///
    /// `threshold` is clamped to `0.0..=1.0`, and `NaN` falls back to
    /// [`DEFAULT_MOTION_THRESHOLD`]. A zero threshold analyzes every
    /// unprotected frame, subject to coalescing.
    pub fn new(threshold: f32, coalesce: Duration) -> Self {
        Self {
            threshold: clamp_threshold(threshold),
            coalesce,
            previous: None,
            last_analyzed_at: None,
            stats: SchedulerStats::default(),
        }
    }

    /// The motion threshold.
    ///
    /// Always in `0.0..=1.0`; the constructor and setter map `NaN` to
    /// [`DEFAULT_MOTION_THRESHOLD`].
    pub fn threshold(&self) -> f32 {
        self.threshold
    }

    /// Sets the motion threshold, clamped to `0.0..=1.0`. `NaN` falls back to
    /// [`DEFAULT_MOTION_THRESHOLD`].
    pub fn set_threshold(&mut self, threshold: f32) {
        self.threshold = clamp_threshold(threshold);
    }

    /// The coalescing window.
    pub fn coalesce(&self) -> Duration {
        self.coalesce
    }

    /// Sets the coalescing window. A zero window disables coalescing.
    pub fn set_coalesce(&mut self, coalesce: Duration) {
        self.coalesce = coalesce;
    }

    /// Content-free counters.
    pub fn stats(&self) -> SchedulerStats {
        self.stats
    }

    /// Returns `true` when `frame` should be analyzed.
    pub fn should_analyze(&mut self, frame: &VisionFrame<'_>) -> bool {
        self.decide(frame).is_none()
    }

    /// The reason a frame was skipped, or `None` when it should be analyzed.
    ///
    /// This is the whole decision. It advances the motion baseline and the
    /// coalescing window only for unprotected frames; the counters count every
    /// offered frame, protected included.
    pub fn decide(&mut self, frame: &VisionFrame<'_>) -> Option<SkipReason> {
        self.stats.offered += 1;

        if frame.protected {
            self.stats.protected += 1;
            return Some(SkipReason::Protected);
        }

        let signature = MotionSignature::from_pixels(frame.pixels);
        let motion = self
            .previous
            .as_ref()
            .map_or(1.0, |previous| signature.score_against(previous));
        self.previous = Some(signature);

        if motion < self.threshold {
            self.stats.r#static += 1;
            return Some(SkipReason::Static);
        }

        let now = frame.meta.captured_at;
        let coalesced = self
            .last_analyzed_at
            .is_some_and(|last| now.saturating_sub(last) < self.coalesce);
        if coalesced {
            self.stats.coalesced += 1;
            return Some(SkipReason::Coalesced);
        }

        self.last_analyzed_at = Some(now);
        self.stats.analyzed += 1;
        None
    }
}

/// Clamps a motion threshold into `0.0..=1.0`, mapping `NaN` to the default.
///
/// `f32::clamp` passes `NaN` through because both comparisons are false, and a
/// `NaN` threshold makes `motion < threshold` false for every frame, so the
/// static branch is never taken and a still screen is analyzed once per
/// coalescing window.
fn clamp_threshold(threshold: f32) -> f32 {
    if threshold.is_nan() {
        DEFAULT_MOTION_THRESHOLD
    } else {
        threshold.clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use curbcut_capture::ring::FrameMeta;
    use curbcut_core::id::FrameId;

    fn meta(id: u64, at_ms: u64) -> FrameMeta {
        FrameMeta {
            id: FrameId(id),
            captured_at: Duration::from_millis(at_ms),
            width: 10,
            height: 10,
            hash: [0u8; 32],
        }
    }

    fn solid(pixel: u8) -> Vec<u8> {
        vec![pixel; 256]
    }

    fn gradient(seed: u8) -> Vec<u8> {
        (0..256)
            .map(|index| (index as u8).wrapping_add(seed))
            .collect()
    }

    fn partial_change() -> Vec<u8> {
        let mut pixels = vec![0u8; 256];
        pixels[0] = 1;
        pixels
    }

    /// A frame over a temporary buffer. The buffer must live for the statement.
    fn frame(id: u64, at_ms: u64, pixels: &[u8]) -> VisionFrame<'_> {
        VisionFrame::new(meta(id, at_ms), pixels)
    }

    #[test]
    fn the_first_frame_is_analyzed() {
        let mut scheduler = Scheduler::default();
        assert!(scheduler.should_analyze(&frame(1, 0, &solid(1))));
        assert_eq!(scheduler.stats().analyzed, 1);
    }

    #[test]
    fn a_static_frame_is_skipped() {
        let mut scheduler = Scheduler::default();
        assert!(scheduler.should_analyze(&frame(1, 0, &solid(1))));
        assert!(!scheduler.should_analyze(&frame(2, 16, &solid(1))));
        assert!(!scheduler.should_analyze(&frame(3, 32, &solid(1))));
        assert_eq!(scheduler.stats().r#static, 2);
        assert_eq!(scheduler.stats().analyzed, 1);
    }

    #[test]
    fn a_moving_frame_outside_the_window_is_analyzed() {
        let mut scheduler = Scheduler::default();
        assert!(scheduler.should_analyze(&frame(1, 0, &solid(1))));
        assert!(scheduler.should_analyze(&frame(2, 1000, &gradient(2))));
        assert_eq!(scheduler.stats().analyzed, 2);
    }

    #[test]
    fn a_burst_is_coalesced() {
        let mut scheduler = Scheduler::default();
        assert!(scheduler.should_analyze(&frame(1, 0, &solid(1))));
        for id in 2..=5 {
            let at = id * 50;
            assert!(
                !scheduler.should_analyze(&frame(id, at, &gradient(id as u8))),
                "frame {id} should be coalesced"
            );
        }
        assert_eq!(scheduler.stats().coalesced, 4);
        assert_eq!(scheduler.stats().analyzed, 1);
        assert!(scheduler.should_analyze(&frame(6, 1000, &gradient(6))));
        assert_eq!(scheduler.stats().analyzed, 2);
    }

    #[test]
    fn a_protected_frame_advances_no_motion_state_but_counts_as_offered() {
        let mut scheduler = Scheduler::default();
        let pixels = solid(1);
        let protected = frame(1, 0, &pixels).protected();
        assert!(!scheduler.should_analyze(&protected));
        let stats = scheduler.stats();
        assert_eq!(stats.offered, 1, "a protected frame is still offered");
        assert_eq!(stats.protected, 1);
        assert_eq!(stats.analyzed, 0);
        assert!(
            scheduler.previous.is_none(),
            "the motion baseline must not advance"
        );
        assert!(
            scheduler.last_analyzed_at.is_none(),
            "the coalescing window must not move"
        );

        assert!(scheduler.should_analyze(&frame(2, 16, &solid(2))));
    }

    #[test]
    fn a_protected_frame_after_an_analyzed_frame_advances_no_motion_state() {
        let mut scheduler = Scheduler::default();
        assert!(scheduler.should_analyze(&frame(1, 0, &solid(1))));
        let previous = scheduler.previous.clone();
        let last_analyzed_at = scheduler.last_analyzed_at;

        let pixels = solid(1);
        let protected = frame(2, 16, &pixels).protected();
        assert!(!scheduler.should_analyze(&protected));

        assert_eq!(scheduler.previous, previous, "previous must not advance");
        assert_eq!(
            scheduler.last_analyzed_at, last_analyzed_at,
            "the coalescing window must not move"
        );
        assert_eq!(scheduler.stats().protected, 1);
        assert_eq!(scheduler.stats().analyzed, 1);
    }

    #[test]
    fn motion_below_the_threshold_is_static() {
        let mut scheduler = Scheduler::new(0.9, Duration::from_millis(1));
        assert!(scheduler.should_analyze(&frame(1, 0, &solid(0))));
        assert!(!scheduler.should_analyze(&frame(2, 16, &partial_change())));
        assert_eq!(scheduler.stats().r#static, 1);
    }

    #[test]
    fn a_zero_threshold_analyzes_every_unprotected_frame() {
        let mut scheduler = Scheduler::new(0.0, Duration::ZERO);
        assert!(scheduler.should_analyze(&frame(1, 0, &solid(1))));
        assert!(scheduler.should_analyze(&frame(2, 1, &solid(1))));
        assert_eq!(scheduler.stats().analyzed, 2);
    }

    #[test]
    fn the_threshold_is_clamped() {
        let scheduler = Scheduler::new(7.5, DEFAULT_COALESCE);
        assert_eq!(scheduler.threshold(), 1.0);
        let scheduler = Scheduler::new(-1.0, DEFAULT_COALESCE);
        assert_eq!(scheduler.threshold(), 0.0);
        assert_eq!(
            Scheduler::new(f32::INFINITY, DEFAULT_COALESCE).threshold(),
            1.0
        );
        assert_eq!(
            Scheduler::new(f32::NEG_INFINITY, DEFAULT_COALESCE).threshold(),
            0.0
        );
        assert_eq!(Scheduler::new(0.5, DEFAULT_COALESCE).threshold(), 0.5);

        // `f32::clamp` passes `NaN`, so the constructor and the setter both
        // replace it with the default rather than an arbitrary bound.
        let mut scheduler = Scheduler::new(f32::NAN, DEFAULT_COALESCE);
        assert_eq!(scheduler.threshold(), DEFAULT_MOTION_THRESHOLD);
        scheduler.set_threshold(f32::NAN);
        assert_eq!(scheduler.threshold(), DEFAULT_MOTION_THRESHOLD);
        scheduler.set_threshold(f32::INFINITY);
        assert_eq!(scheduler.threshold(), 1.0);
        scheduler.set_threshold(-0.5);
        assert_eq!(scheduler.threshold(), 0.0);
    }

    #[test]
    fn a_nan_threshold_still_skips_a_static_screen() {
        // With a raw `NaN` threshold the `motion < threshold` test is false for
        // every frame, so the static branch is never taken and a still screen
        // is analyzed once per coalescing window.
        let mut scheduler = Scheduler::new(f32::NAN, DEFAULT_COALESCE);
        let pixels = solid(7);
        let mut analyzed = Vec::new();
        for index in 0..6u64 {
            let at = index * 500;
            if scheduler.should_analyze(&frame(index + 1, at, &pixels)) {
                analyzed.push(at);
            }
        }
        assert_eq!(
            analyzed,
            vec![0],
            "a static screen was analyzed {analyzed:?}"
        );
        let stats = scheduler.stats();
        assert_eq!(stats.analyzed, 1);
        assert_eq!(stats.r#static, 5);
    }

    #[test]
    fn decisions_are_deterministic() {
        let run = || {
            let mut scheduler = Scheduler::default();
            let decisions = vec![
                scheduler.should_analyze(&frame(1, 0, &solid(1))),
                scheduler.should_analyze(&frame(2, 16, &solid(1))),
                scheduler.should_analyze(&frame(3, 50, &gradient(3))),
                scheduler.should_analyze(&frame(4, 1000, &gradient(4))),
            ];
            decisions
        };
        assert_eq!(run(), run());
        assert_eq!(run(), vec![true, false, false, true]);
    }

    #[test]
    fn decide_reports_the_skip_reason() {
        let mut scheduler = Scheduler::default();
        assert_eq!(scheduler.decide(&frame(1, 0, &solid(1))), None);
        assert_eq!(
            scheduler.decide(&frame(2, 16, &solid(1))),
            Some(SkipReason::Static)
        );
        assert_eq!(
            scheduler.decide(&frame(3, 50, &gradient(3))),
            Some(SkipReason::Coalesced)
        );
        assert_eq!(
            scheduler.decide(&frame(4, 1000, &solid(1)).protected()),
            Some(SkipReason::Protected)
        );
    }

    /// The text of a doc comment with its `//!` or `///` prefixes removed, one
    /// line per source line. Stripping the prefixes matters: joining them into
    /// the sentence leaves `///` in the middle, so a wrapped stale sentence
    /// would not match.
    fn doc_lines(text: &str) -> String {
        text.lines()
            .map(|line| {
                let line = line.trim_start();
                let line = line
                    .strip_prefix("//!")
                    .or_else(|| line.strip_prefix("///"))
                    .unwrap_or(line);
                line.trim()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The paragraph that contains `anchor`, with whitespace collapsed.
    fn paragraph_with(text: &str, anchor: &str) -> String {
        let start = text.find(anchor).expect("the anchor is in the docs");
        let before = text[..start].rfind("\n\n").map_or(0, |index| index + 2);
        let after = text[start..]
            .find("\n\n")
            .map_or(text.len(), |index| start + index);
        collapse(&text[before..after])
    }

    fn collapse(text: &str) -> String {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn the_document_says_protected_frames_still_count() {
        let vision = include_str!("../../../docs/VISION.md");
        let source = include_str!("scheduler.rs");
        let docs = doc_lines(
            source
                .split("#[cfg(test)]")
                .next()
                .expect("the scheduler source has module docs"),
        );
        for text in [vision, &docs] {
            // The bullets wrap at different columns, so compare on one line.
            let text = collapse(text);
            for stale in [
                "scheduler state does not advance",
                "never changes scheduler state",
                "updates scheduler state only for unprotected frames",
            ] {
                assert!(
                    !text.contains(stale),
                    "the scheduler docs claim a protected frame changes no scheduler \
                     state, but `decide` increments `offered` and `protected`: `{stale}`"
                );
            }
        }

        // Each site must say both halves itself. A whole-source check would let
        // one site drop "counters" while another still contains the word.
        let row = vision
            .lines()
            .find(|line| line.contains("| `Protected` |"))
            .expect("docs/VISION.md has a Protected row");
        assert!(
            row.contains("motion baseline") && row.contains("counters"),
            "the VISION Protected row does not separate the motion state from the counters"
        );
        let module = paragraph_with(&docs, "A protected frame is never analyzed");
        assert!(
            module.contains("motion baseline") && module.contains("counters"),
            "the scheduler module doc does not separate the motion state from the counters"
        );
        let decide = paragraph_with(&docs, "This is the whole decision");
        assert!(
            decide.contains("motion baseline") && decide.contains("counters"),
            "decide's doc does not separate the motion state from the counters"
        );
    }

    #[test]
    fn counters_sum_to_the_offered_frames() {
        let mut scheduler = Scheduler::default();
        scheduler.should_analyze(&frame(1, 0, &solid(1)));
        scheduler.should_analyze(&frame(2, 16, &solid(1)));
        scheduler.should_analyze(&frame(3, 50, &gradient(3)));
        scheduler.should_analyze(&frame(4, 1000, &solid(1)).protected());
        let stats = scheduler.stats();
        assert_eq!(
            stats.analyzed + stats.r#static + stats.coalesced + stats.protected,
            stats.offered
        );
    }
}
