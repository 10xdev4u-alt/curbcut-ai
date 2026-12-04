//! Tests for the reading ruler and focus lens.

use curbcut_core::types::{Point, Rect};

use super::*;

fn screen() -> Rect {
    Rect::new(0, 0, 100, 100)
}

fn wide_screen() -> Rect {
    Rect::new(0, 0, 400, 400)
}

#[test]
fn line_count_is_clamped_to_one_to_three() {
    assert_eq!(ReadingRuler::new(0, 10, MotionMode::Full).line_count(), 1);
    assert_eq!(ReadingRuler::new(1, 10, MotionMode::Full).line_count(), 1);
    assert_eq!(ReadingRuler::new(2, 10, MotionMode::Full).line_count(), 2);
    assert_eq!(ReadingRuler::new(3, 10, MotionMode::Full).line_count(), 3);
    assert_eq!(ReadingRuler::new(9, 10, MotionMode::Full).line_count(), 3);

    let mut ruler = ReadingRuler::new(2, 10, MotionMode::Full);
    ruler.set_line_count(0);
    assert_eq!(ruler.line_count(), 1);
    ruler.set_line_count(7);
    assert_eq!(ruler.line_count(), 3);
}

#[test]
fn band_height_is_lines_times_line_height() {
    assert_eq!(ReadingRuler::new(1, 10, MotionMode::Full).band_height(), 10);
    assert_eq!(ReadingRuler::new(2, 10, MotionMode::Full).band_height(), 20);
    assert_eq!(ReadingRuler::new(3, 12, MotionMode::Full).band_height(), 36);
}

#[test]
fn band_height_saturates_instead_of_overflowing() {
    // Three lines of u32::MAX pixels do not fit in u32.
    assert_eq!(
        ReadingRuler::new(3, u32::MAX, MotionMode::Full).band_height(),
        u32::MAX
    );
    assert_eq!(
        ReadingRuler::new(2, u32::MAX / 2 + 1, MotionMode::Full).band_height(),
        u32::MAX
    );
    // A product below the boundary is exact, and the boundary stays exact.
    assert_eq!(
        ReadingRuler::new(3, 1_431_655_764, MotionMode::Full).band_height(),
        4_294_967_292
    );
    assert_eq!(
        ReadingRuler::new(3, 1_431_655_765, MotionMode::Full).band_height(),
        u32::MAX
    );
}

#[test]
fn a_band_taller_than_the_screen_does_not_overflow() {
    let mut ruler = ReadingRuler::new(3, u32::MAX, MotionMode::Full);

    // The band is taller than the screen, so the top pins to the screen origin.
    assert_eq!(ruler.move_to(40, screen()), Some(0));
    assert!(ruler.rect(screen()).is_some());
}

#[test]
fn the_ruler_clamps_to_the_screen() {
    let mut ruler = ReadingRuler::new(3, 10, MotionMode::Full);
    assert_eq!(ruler.move_to(-50, screen()), Some(0));
    assert_eq!(ruler.move_to(200, screen()), Some(70));
    assert_eq!(ruler.move_to(40, screen()), Some(40));
}

#[test]
fn the_ruler_spans_the_screen_width() {
    let mut ruler = ReadingRuler::new(2, 10, MotionMode::Full);
    ruler.move_to(40, screen());

    assert_eq!(ruler.rect(screen()), Some(Rect::new(0, 40, 100, 20)));
}

#[test]
fn reduced_motion_hides_the_ruler() {
    let mut ruler = ReadingRuler::new(2, 10, MotionMode::Reduced);

    assert_eq!(ruler.rect(screen()), None);
    assert_eq!(ruler.move_to(40, screen()), None);

    ruler.set_motion(MotionMode::Full);
    assert_eq!(ruler.move_to(40, screen()), Some(40));
    assert_eq!(ruler.rect(screen()), Some(Rect::new(0, 40, 100, 20)));
}

#[test]
fn magnification_is_clamped() {
    assert_eq!(
        FocusLens::new(0.5, 0, 0, MotionMode::Full).magnification(),
        1.0
    );
    assert_eq!(
        FocusLens::new(1.0, 0, 0, MotionMode::Full).magnification(),
        1.0
    );
    assert_eq!(
        FocusLens::new(2.5, 0, 0, MotionMode::Full).magnification(),
        2.5
    );
    assert_eq!(
        FocusLens::new(99.0, 0, 0, MotionMode::Full).magnification(),
        8.0
    );

    let mut lens = FocusLens::new(2.0, 0, 0, MotionMode::Full);
    lens.set_magnification(0.1);
    assert_eq!(lens.magnification(), 1.0);
    lens.set_magnification(20.0);
    assert_eq!(lens.magnification(), 8.0);
}

#[test]
fn a_non_finite_magnification_falls_back_to_the_default() {
    // `f64::clamp` lets NaN through, but 1.0 is the default and the documented
    // floor, so a NaN lens must still magnify the whole screen.
    let mut lens = FocusLens::new(f64::NAN, 0, 0, MotionMode::Full);
    lens.update(Point::new(50, 50), screen());
    assert_eq!(lens.source_rect(screen()), Some(Rect::new(0, 0, 100, 100)));
    assert_eq!(lens.magnification(), 1.0);
    assert_eq!(
        FocusLens::new(f64::INFINITY, 0, 0, MotionMode::Full).magnification(),
        8.0
    );
    assert_eq!(
        FocusLens::new(f64::NEG_INFINITY, 0, 0, MotionMode::Full).magnification(),
        1.0
    );

    lens.set_magnification(f64::NAN);
    assert_eq!(lens.magnification(), 1.0);

    lens.update(Point::new(50, 50), screen());
    assert_eq!(lens.source_rect(screen()), Some(Rect::new(0, 0, 100, 100)));
}

#[test]
fn lead_and_dead_zone_are_clamped() {
    let lens = FocusLens::new(2.0, -5, -1, MotionMode::Full);
    assert_eq!(lens.lead_px(), 0);
    assert_eq!(lens.dead_zone_px(), 0);

    let lens = FocusLens::new(2.0, 500, 500, MotionMode::Full);
    assert_eq!(lens.lead_px(), 64);
    assert_eq!(lens.dead_zone_px(), 64);
}

#[test]
fn the_first_update_centres_on_the_pointer() {
    let mut lens = FocusLens::new(2.0, 10, 0, MotionMode::Full);

    assert_eq!(lens.center(), None);
    assert_eq!(
        lens.update(Point::new(100, 100), wide_screen()),
        Some(Point::new(100, 100))
    );
    assert_eq!(lens.center(), Some(Point::new(100, 100)));
}

#[test]
fn the_lens_leads_in_the_direction_of_travel() {
    let mut lens = FocusLens::new(2.0, 10, 0, MotionMode::Full);
    lens.update(Point::new(100, 100), wide_screen());

    // Moving right leads the target right; the centre moves halfway to it.
    assert_eq!(
        lens.update(Point::new(140, 100), wide_screen()),
        Some(Point::new(125, 100))
    );
}

#[test]
fn a_move_inside_the_dead_zone_does_not_move_the_lens() {
    let mut lens = FocusLens::new(2.0, 10, 8, MotionMode::Full);
    lens.update(Point::new(100, 100), wide_screen());

    assert_eq!(
        lens.update(Point::new(103, 100), wide_screen()),
        Some(Point::new(100, 100)),
        "a trembling pointer must not shake the lens"
    );

    // A move past the dead zone does move it.
    assert_eq!(
        lens.update(Point::new(120, 100), wide_screen()),
        Some(Point::new(115, 100))
    );
}

#[test]
fn a_first_placement_never_lands_outside_the_screen() {
    // First placement: no previous pointer, so no lead. A pointer past the
    // bottom-right corner must still centre the lens on a screen pixel. The
    // smoothed centre is not clamped, so this is a first-placement property,
    // not an invariant of every update.
    let screen = Rect::new(0, 0, 800, 600);
    let mut lens = FocusLens::new(2.0, 64, 8, MotionMode::Full);

    let centre = lens
        .update(Point::new(1000, 1000), screen)
        .expect("the lens is enabled");
    assert!(
        screen.contains(centre),
        "the lens centre {centre:?} is outside {screen:?}"
    );
    assert_eq!(
        centre,
        Point::new(799, 599),
        "the last point inside the screen"
    );
}

#[test]
fn a_saturated_screen_origin_does_not_panic() {
    // `right()` saturates to `i32::MAX`, so the exclusive edge cannot step
    // below the origin. The clamp must stay total rather than panic.
    let saturated = Rect::new(i32::MAX, 0, 1, 1);
    let mut lens = FocusLens::new(2.0, 0, 0, MotionMode::Full);

    assert_eq!(
        lens.update(Point::new(5, 5), saturated),
        Some(Point::new(i32::MAX, 0))
    );
}

#[test]
fn a_single_pixel_screen_has_one_place_to_put_the_lens() {
    let one = Rect::new(7, 9, 1, 1);
    let mut lens = FocusLens::new(2.0, 64, 0, MotionMode::Full);

    let centre = lens
        .update(Point::new(1000, 1000), one)
        .expect("the lens is enabled");
    assert_eq!(centre, Point::new(7, 9));
    assert!(one.contains(centre));
}

#[test]
fn an_empty_screen_does_not_panic() {
    // An empty axis has no inside point. The clamp must stay total instead of
    // asking `i32::clamp` for a range whose minimum is above its maximum.
    let empty = Rect::new(10, 20, 0, 0);
    let mut lens = FocusLens::new(2.0, 64, 0, MotionMode::Full);

    assert_eq!(
        lens.update(Point::new(1000, 1000), empty),
        Some(Point::new(10, 20))
    );
}

#[test]
fn a_pointer_jump_across_the_i32_range_does_not_overflow() {
    let screen = Rect::new(0, 0, 800, 600);
    let mut lens = FocusLens::new(2.0, 64, 0, MotionMode::Full);
    lens.update(Point::new(i32::MIN, 300), screen);

    // The dead-zone delta and the lead both span the whole i32 range.
    let centre = lens
        .update(Point::new(i32::MAX, 300), screen)
        .expect("the lens is enabled");
    assert!(screen.contains(centre), "{centre:?} is outside {screen:?}");
}

#[test]
fn a_pointer_at_the_top_edge_does_not_overflow() {
    let screen = Rect::new(0, 0, 800, 600);
    let mut lens = FocusLens::new(2.0, 64, 0, MotionMode::Full);
    lens.update(Point::new(i32::MAX - 10, 300), screen);

    // The lead is added to a pointer that is already at the maximum.
    let centre = lens
        .update(Point::new(i32::MAX, 300), screen)
        .expect("the lens is enabled");
    assert!(screen.contains(centre), "{centre:?} is outside {screen:?}");
}

#[test]
fn a_screen_spanning_the_i32_range_does_not_overflow_on_the_half_step() {
    // `right()` saturates at i32::MAX, so this screen covers every x.
    let screen = Rect::new(i32::MIN, 0, u32::MAX, 1);
    let mut lens = FocusLens::new(2.0, 64, 0, MotionMode::Full);
    lens.update(Point::new(i32::MIN, 0), screen);

    // The first pointer plus i32::MAX: the pointer delta fits, but the target
    // and the centre are still at opposite ends of the range, so the halfway
    // step subtracts a difference above i32::MAX.
    let centre = lens
        .update(Point::new(i32::MIN + i32::MAX, 0), screen)
        .expect("the lens is enabled");
    assert!(screen.contains(centre), "{centre:?} is outside {screen:?}");
}

#[test]
fn the_lens_moves_smoothly_not_by_jumps() {
    let mut lens = FocusLens::new(2.0, 0, 0, MotionMode::Full);
    lens.update(Point::new(100, 100), wide_screen());

    // Halfway, not all the way: the lens eases instead of jumping.
    assert_eq!(
        lens.update(Point::new(200, 100), wide_screen()),
        Some(Point::new(150, 100))
    );
}

#[test]
fn reduced_motion_hides_the_lens() {
    let mut lens = FocusLens::new(2.0, 10, 0, MotionMode::Reduced);

    assert_eq!(lens.update(Point::new(50, 50), screen()), None);
    assert_eq!(lens.center(), None);

    lens.set_motion(MotionMode::Full);
    assert_eq!(
        lens.update(Point::new(50, 50), screen()),
        Some(Point::new(50, 50))
    );
}

#[test]
fn the_source_rect_shrinks_with_magnification() {
    let mut lens = FocusLens::new(2.0, 0, 0, MotionMode::Full);
    lens.update(Point::new(50, 50), screen());
    assert_eq!(lens.source_rect(screen()), Some(Rect::new(25, 25, 50, 50)));

    lens.set_magnification(4.0);
    assert_eq!(lens.source_rect(screen()), Some(Rect::new(38, 38, 25, 25)));
}

#[test]
fn the_source_rect_clamps_to_the_screen() {
    let mut lens = FocusLens::new(1.0, 0, 0, MotionMode::Full);
    lens.update(Point::new(5, 5), screen());

    assert_eq!(lens.source_rect(screen()), Some(Rect::new(0, 0, 100, 100)));
}

#[test]
fn the_source_rect_fits_a_landscape_screen() {
    // A 16:9 screen is wider than it is tall, so a square built from its width
    // is taller than the screen. The region must be bounded by the shorter
    // side and stay centred on the lens.
    let landscape = Rect::new(0, 0, 1920, 1080);

    let mut lens = FocusLens::new(1.0, 0, 0, MotionMode::Full);
    lens.update(Point::new(960, 540), landscape);
    let rect = lens.source_rect(landscape).expect("placed");
    assert_eq!(rect, Rect::new(420, 0, 1080, 1080));
    assert!(
        rect.bottom() <= landscape.bottom(),
        "{rect:?} exceeds {landscape:?}"
    );

    lens.set_magnification(1.5);
    let rect = lens.source_rect(landscape).expect("placed");
    assert_eq!(rect, Rect::new(600, 180, 720, 720));
    assert_eq!(
        rect.y + (rect.height as i32) / 2,
        540,
        "the region is centred on the lens"
    );
}

#[test]
fn the_source_rect_fits_a_portrait_screen() {
    let portrait = Rect::new(0, 0, 1080, 1920);
    let mut lens = FocusLens::new(1.0, 0, 0, MotionMode::Full);
    lens.update(Point::new(540, 960), portrait);

    let rect = lens.source_rect(portrait).expect("placed");
    assert_eq!(rect, Rect::new(0, 420, 1080, 1080));
    assert!(
        rect.right() <= portrait.right(),
        "{rect:?} exceeds {portrait:?}"
    );
}

#[test]
fn every_source_rect_fits_inside_its_screen() {
    let screens = [
        Rect::new(0, 0, 1920, 1080),
        Rect::new(0, 0, 2560, 1440),
        Rect::new(0, 0, 1280, 1024),
        Rect::new(0, 0, 1080, 1920),
        Rect::new(0, 0, 3440, 1440),
        Rect::new(0, 0, 100, 100),
    ];
    for screen in screens {
        for magnification in [1.0, 1.25, 1.5, 2.0, 3.0, 8.0] {
            let mut lens = FocusLens::new(magnification, 0, 0, MotionMode::Full);
            for point in [
                Point::new(screen.x + 1, screen.y + 1),
                Point::new(screen.right() - 1, screen.bottom() - 1),
                Point::new(screen.right() / 2, screen.bottom() / 2),
            ] {
                lens.update(point, screen);
                let rect = lens.source_rect(screen).expect("placed");
                assert!(
                    rect.x >= screen.x && rect.y >= screen.y,
                    "{rect:?} starts outside {screen:?} at {magnification}x"
                );
                assert!(
                    rect.right() <= screen.right() && rect.bottom() <= screen.bottom(),
                    "{rect:?} exceeds {screen:?} at {magnification}x"
                );
                assert!(
                    rect.width <= screen.width && rect.height <= screen.height,
                    "{rect:?} is larger than {screen:?} at {magnification}x"
                );
            }
        }
    }
}

#[test]
fn the_source_rect_is_none_before_the_lens_is_placed() {
    let lens = FocusLens::new(2.0, 0, 0, MotionMode::Full);
    assert_eq!(lens.source_rect(screen()), None);
}

#[test]
fn the_documented_rules_match_the_code() {
    let doc = include_str!("../../../../docs/FOCUS.md");
    for word in ["ruler", "lens", "reduced", "jitter"] {
        assert!(doc.contains(word), "docs/FOCUS.md does not state `{word}`");
    }
}
