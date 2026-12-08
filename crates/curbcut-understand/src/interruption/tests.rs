//! Tests for interruption detection.

use super::*;
use curbcut_core::id::{AppId, ElementId};
use curbcut_core::types::{Element, Region};

fn screen() -> Rect {
    Rect::new(0, 0, 1000, 800)
}

fn app() -> AppId {
    AppId::new("example")
}

fn element(id: u64, rect: Rect, role: Role) -> Element {
    Element::new(ElementId(id), rect, role, app())
}

fn labelled(element: Element, label: &str) -> Element {
    Element {
        label: Some(label.to_string()),
        ..element
    }
}

fn with_text(element: Element, text: &str) -> Element {
    Element {
        text: Some(text.to_string()),
        ..element
    }
}

fn graph(elements: Vec<Element>, regions: Vec<Region>) -> ScreenGraph {
    ScreenGraph {
        elements,
        regions,
        app: Some(app()),
        trace_id: None,
    }
}

fn kinds(interruptions: &[Interruption]) -> Vec<InterruptionKind> {
    interruptions.iter().map(|item| item.kind).collect()
}

#[test]
fn an_empty_graph_has_no_interruptions() {
    let detected = detect_interruptions(screen(), &graph(Vec::new(), Vec::new()));
    assert!(detected.is_empty());
}

#[test]
fn a_centered_dialog_is_a_popup() {
    let dialog = element(1, Rect::new(400, 300, 200, 200), Role::Dialog);
    let detected = detect_interruptions(screen(), &graph(vec![dialog], Vec::new()));
    assert_eq!(kinds(&detected), vec![InterruptionKind::Popup]);
    assert_eq!(detected[0].rect, Rect::new(400, 300, 200, 200));
    assert!(!detected[0].dismissible);
}

#[test]
fn a_large_surface_is_a_paywall() {
    let dialog = element(1, Rect::new(100, 100, 800, 600), Role::Dialog);
    let detected = detect_interruptions(screen(), &graph(vec![dialog], Vec::new()));
    assert_eq!(kinds(&detected), vec![InterruptionKind::Paywall]);
}

#[test]
fn a_tall_centered_box_is_a_popup_not_a_banner() {
    let dialog = element(1, Rect::new(200, 200, 600, 400), Role::Dialog);
    let detected = detect_interruptions(screen(), &graph(vec![dialog], Vec::new()));
    assert_eq!(kinds(&detected), vec![InterruptionKind::Popup]);
}

#[test]
fn a_bottom_cookie_notice_is_classified() {
    let region = Region {
        kind: RegionKind::Floating,
        rect: Rect::new(0, 700, 1000, 100),
        reading_order: 0,
    };
    let text = with_text(
        element(1, Rect::new(0, 700, 1000, 100), Role::StaticText),
        "We use cookies",
    );
    let detected = detect_interruptions(screen(), &graph(vec![text], vec![region]));
    assert_eq!(kinds(&detected), vec![InterruptionKind::CookieNotice]);
}

#[test]
fn a_cookie_mention_in_the_text_counts_when_the_label_differs() {
    let region = Region {
        kind: RegionKind::Floating,
        rect: Rect::new(0, 700, 1000, 100),
        reading_order: 0,
    };
    let text = Element {
        label: Some("Sign in".to_string()),
        text: Some("We use cookies".to_string()),
        ..element(1, Rect::new(0, 700, 1000, 100), Role::StaticText)
    };
    let detected = detect_interruptions(screen(), &graph(vec![text], vec![region]));
    assert_eq!(kinds(&detected), vec![InterruptionKind::CookieNotice]);
}

#[test]
fn a_top_bar_is_a_banner() {
    let region = Region {
        kind: RegionKind::Floating,
        rect: Rect::new(0, 0, 1000, 80),
        reading_order: 0,
    };
    let detected = detect_interruptions(screen(), &graph(Vec::new(), vec![region]));
    assert_eq!(kinds(&detected), vec![InterruptionKind::Banner]);
}

#[test]
fn a_full_width_edge_bar_is_a_banner_not_a_wide_toast() {
    let detector = InterruptionDetector::new(screen());
    let surface = Surface {
        rect: Rect::new(0, 0, 1000, 80),
        dismissible: false,
        mentions_cookie: false,
        has_alert: false,
    };
    assert_eq!(detector.classify(&surface), InterruptionKind::Banner);
}

#[test]
fn a_dismiss_glyph_in_the_text_counts() {
    let dialog = element(1, Rect::new(400, 300, 200, 200), Role::Dialog);
    let close = with_text(element(2, Rect::new(500, 480, 80, 16), Role::Button), "×");
    let detected = detect_interruptions(screen(), &graph(vec![dialog, close], Vec::new()));
    assert!(detected[0].dismissible);
}

#[test]
fn an_alert_inside_a_full_screen_modal_is_part_of_the_modal() {
    let region = Region {
        kind: RegionKind::Modal,
        rect: Rect::new(0, 0, 1000, 800),
        reading_order: 0,
    };
    let alert = element(1, Rect::new(400, 760, 200, 30), Role::Alert);
    let detected = detect_interruptions(screen(), &graph(vec![alert], vec![region]));
    assert_eq!(detected.len(), 1);
    assert_eq!(kinds(&detected), vec![InterruptionKind::Paywall]);
    assert!(detected[0].dismissible, "the modal inherits the alert");
}

#[test]
fn a_huge_rectangle_does_not_overflow() {
    let dialog = element(
        1,
        Rect::new(i32::MAX - 10, i32::MAX - 10, 100, 100),
        Role::Dialog,
    );
    let detected = detect_interruptions(screen(), &graph(vec![dialog], Vec::new()));
    assert_eq!(detected.len(), 1);
}

#[test]
fn an_extreme_top_coordinate_does_not_overflow() {
    let detector = InterruptionDetector::new(Rect::new(0, 1, 1920, 1080));
    let surface = Surface {
        rect: Rect::new(100, i32::MIN, 400, 200),
        dismissible: false,
        mentions_cookie: true,
        has_alert: false,
    };
    assert_eq!(detector.classify(&surface), InterruptionKind::Toast);
}

#[test]
fn an_extreme_bottom_coordinate_does_not_overflow() {
    let detector = InterruptionDetector::new(Rect::new(0, -2000, 1920, 100));
    let surface = Surface {
        rect: Rect::new(100, i32::MAX - 200, 400, 200),
        dismissible: false,
        mentions_cookie: true,
        has_alert: false,
    };
    assert_eq!(detector.classify(&surface), InterruptionKind::CookieNotice);
}

#[test]
fn an_extreme_bottom_edge_distance_does_not_overflow() {
    let detector = InterruptionDetector::new(Rect::new(0, -100, 1920, 50));
    let surface = Surface {
        rect: Rect::new(100, i32::MAX - 200, 400, 200),
        dismissible: false,
        mentions_cookie: true,
        has_alert: false,
    };
    assert_eq!(detector.classify(&surface), InterruptionKind::CookieNotice);
}

#[test]
fn a_bottom_bar_without_a_cookie_word_is_a_banner() {
    let region = Region {
        kind: RegionKind::Floating,
        rect: Rect::new(0, 700, 1000, 100),
        reading_order: 0,
    };
    let detected = detect_interruptions(screen(), &graph(Vec::new(), vec![region]));
    assert_eq!(kinds(&detected), vec![InterruptionKind::Banner]);
}

#[test]
fn a_small_bottom_alert_is_a_toast() {
    let alert = element(1, Rect::new(400, 760, 200, 30), Role::Alert);
    let detected = detect_interruptions(screen(), &graph(vec![alert], Vec::new()));
    assert_eq!(kinds(&detected), vec![InterruptionKind::Toast]);
    assert!(detected[0].dismissible, "an alert is transient");
}

#[test]
fn a_close_button_marks_a_popup_dismissible() {
    let dialog = element(1, Rect::new(400, 300, 200, 200), Role::Dialog);
    let close = labelled(
        element(2, Rect::new(500, 480, 80, 16), Role::Button),
        "Close",
    );
    let detected = detect_interruptions(screen(), &graph(vec![dialog, close], Vec::new()));
    assert_eq!(kinds(&detected), vec![InterruptionKind::Popup]);
    assert!(detected[0].dismissible);
}

#[test]
fn a_button_that_does_not_dismiss_leaves_the_popup_stuck() {
    let dialog = element(1, Rect::new(400, 300, 200, 200), Role::Dialog);
    let go = labelled(element(2, Rect::new(500, 480, 80, 16), Role::Button), "Go");
    let detected = detect_interruptions(screen(), &graph(vec![dialog, go], Vec::new()));
    assert!(!detected[0].dismissible);
}

#[test]
fn a_dialog_inside_a_modal_region_is_reported_once() {
    let region = Region {
        kind: RegionKind::Modal,
        rect: Rect::new(0, 0, 1000, 800),
        reading_order: 0,
    };
    let dialog = element(1, Rect::new(400, 300, 200, 200), Role::Dialog);
    let detected = detect_interruptions(screen(), &graph(vec![dialog], vec![region]));
    assert_eq!(detected.len(), 1, "the nested dialog is part of the modal");
}

#[test]
fn the_result_is_sorted_by_rectangle() {
    let lower = element(1, Rect::new(100, 500, 100, 100), Role::Dialog);
    let upper = element(2, Rect::new(600, 100, 100, 100), Role::Dialog);
    let detected = detect_interruptions(screen(), &graph(vec![lower, upper], Vec::new()));
    let rects: Vec<Rect> = detected.iter().map(|item| item.rect).collect();
    assert_eq!(
        rects,
        vec![Rect::new(600, 100, 100, 100), Rect::new(100, 500, 100, 100)]
    );
}

#[test]
fn detection_is_deterministic() {
    let dialog = element(1, Rect::new(400, 300, 200, 200), Role::Dialog);
    let graph = graph(vec![dialog], Vec::new());
    assert_eq!(
        detect_interruptions(screen(), &graph),
        detect_interruptions(screen(), &graph)
    );
}

#[test]
fn a_lower_paywall_threshold_changes_the_kind() {
    let dialog = element(1, Rect::new(400, 300, 200, 200), Role::Dialog);
    let graph = graph(vec![dialog], Vec::new());
    let config = DetectorConfig {
        paywall_area_ratio: 0.01,
        ..DetectorConfig::default()
    };
    let detector = InterruptionDetector::with_config(screen(), config);
    assert_eq!(detector.detect(&graph)[0].kind, InterruptionKind::Paywall);
    assert_eq!(
        InterruptionDetector::new(screen()).detect(&graph)[0].kind,
        InterruptionKind::Popup
    );
}

#[test]
fn thresholds_are_clamped() {
    let config = DetectorConfig {
        paywall_area_ratio: 2.0,
        banner_width_ratio: -1.0,
        ..DetectorConfig::default()
    };
    let clamped = InterruptionDetector::with_config(screen(), config).config();
    assert_eq!(clamped.paywall_area_ratio, 1.0);
    assert_eq!(clamped.banner_width_ratio, 0.0);
}

#[test]
fn a_nan_threshold_falls_back_to_its_default() {
    let config = DetectorConfig {
        paywall_area_ratio: f32::NAN,
        containment_ratio: f32::NAN,
        ..DetectorConfig::default()
    };
    let clamped = InterruptionDetector::with_config(screen(), config).config();
    assert_eq!(clamped.paywall_area_ratio, DEFAULT_PAYWALL_AREA_RATIO);
    assert_eq!(clamped.containment_ratio, DEFAULT_CONTAINMENT_RATIO);
}

#[test]
fn an_empty_screen_still_classifies() {
    let dialog = element(1, Rect::new(400, 300, 200, 200), Role::Dialog);
    let detected = detect_interruptions(Rect::new(0, 0, 0, 0), &graph(vec![dialog], Vec::new()));
    assert_eq!(kinds(&detected), vec![InterruptionKind::Popup]);
}

#[test]
fn content_never_reaches_the_result() {
    let region = Region {
        kind: RegionKind::Floating,
        rect: Rect::new(0, 700, 1000, 100),
        reading_order: 0,
    };
    let text = labelled(
        element(1, Rect::new(0, 700, 1000, 100), Role::StaticText),
        "Cookie settings and tracking",
    );
    let detected = detect_interruptions(screen(), &graph(vec![text], vec![region]));
    let rendered = format!("{:?}", detected[0]);
    assert!(!rendered.contains("cookie"), "the label leaked: {rendered}");
    assert!(
        !rendered.contains("tracking"),
        "the label leaked: {rendered}"
    );
}

#[test]
fn the_documented_rules_match_the_code() {
    let doc = include_str!("../../../../docs/INTERRUPTIONS.md");
    for word in [
        "interruption",
        "toast",
        "banner",
        "popup",
        "cookie",
        "paywall",
        "dismissible",
    ] {
        assert!(
            doc.contains(word),
            "docs/INTERRUPTIONS.md does not state `{word}`"
        );
    }
}

#[test]
fn a_wide_surface_still_contains_its_own_centre() {
    // Positive control: ordinary rects are unchanged. Each axis then gets the
    // two failure modes: a dimension that does not fit in `i32` (the cast
    // wraps at 0x8000_0001) and an edge that saturates at `i32::MAX` (adding
    // the half width would return the exclusive edge). The negative one-pixel
    // and full-span cases pin floor division: truncation and `i32::midpoint`
    // both land on an exclusive edge for an odd sum.
    assert_eq!(center(Rect::new(10, 10, 2, 2)), Point::new(11, 11));
    assert_eq!(center(Rect::new(-192, -200, 1, 1)), Point::new(-192, -200));
    assert_eq!(
        center(Rect::new(0, 0, 0x8000_0001, 10)),
        Point::new(1_073_741_823, 5)
    );
    assert_eq!(
        center(Rect::new(0, 0, 10, 0x8000_0001)),
        Point::new(5, 1_073_741_823)
    );
    assert_eq!(
        center(Rect::new(i32::MAX - 10, 0, 100, 10)),
        Point::new(i32::MAX - 5, 5)
    );
    assert_eq!(
        center(Rect::new(0, i32::MAX - 10, 10, 100)),
        Point::new(5, i32::MAX - 5)
    );
    assert_eq!(
        center(Rect::new(i32::MIN, i32::MIN, u32::MAX, u32::MAX)),
        Point::new(-1, -1)
    );
}

#[test]
fn a_dismiss_control_on_a_very_wide_rect_is_seen() {
    let rect = Rect::new(0, 0, 0x8000_0001, 10);
    let dialog = element(1, rect, Role::Dialog);
    let close = labelled(element(2, rect, Role::Button), "Close");
    let detector = InterruptionDetector::new(screen());
    assert!(
        detector.has_dismiss_control(&graph(vec![dialog, close], Vec::new()), rect),
        "a Close button covering its own wide surface is a dismiss control"
    );
}

#[test]
fn a_punctuated_multi_word_dismiss_label_still_dismisses() {
    // UI copy usually ends the label with punctuation. `Got it!` is the same
    // control as `Got it`, and the doc lists the bare form as a dismiss action.
    for label in [
        "Got it",
        "Got it!",
        "Got-it!",
        "(Got it)",
        "Got, it",
        "No thanks",
        "No thanks.",
        "Not now",
        "Not now!",
        // The word arm matches any dismiss word, not only the first or last
        // one, not only when every word is a dismiss word, and not only when
        // exactly one word is: `Accept and close` and `Close OK` carry two,
        // and `Please close now` keeps its only dismiss word in the middle.
        "Window close",
        "Save and close",
        "Close window",
        "Accept all",
        "OK proceed",
        "Accept and close",
        "Close OK",
        "Please close now",
    ] {
        let dialog = element(1, Rect::new(400, 300, 200, 200), Role::Dialog);
        let button = labelled(element(2, Rect::new(500, 480, 80, 16), Role::Button), label);
        let detected = detect_interruptions(screen(), &graph(vec![dialog, button], Vec::new()));
        assert_eq!(kinds(&detected), vec![InterruptionKind::Popup]);
        assert!(detected[0].dismissible, "{label:?} is a dismiss control");
    }
}

#[test]
fn every_documented_dismiss_word_and_label_dismisses() {
    // `docs/INTERRUPTIONS.md` §Dismissibility names each of these. Naming every
    // one keeps a constant deletion from slipping through: the tests below only
    // use `close`, `dismiss`, `accept`, `ok`, `got it`, `no thanks`, and
    // `not now`, so the rest would otherwise be unexercised.
    for label in [
        // Single words, capitalised so the comparison also lowercases.
        "Close",
        "Dismiss",
        "Accept",
        "Agree",
        "OK",
        "Okay",
        "Reject",
        "Decline",
        // Whole labels, including the one-token `x` and the `×` glyph, which
        // the word list cannot match.
        "got it",
        "no thanks",
        "not now",
        "x",
        "X",
        "×",
    ] {
        let dialog = element(1, Rect::new(400, 300, 200, 200), Role::Dialog);
        let button = labelled(element(2, Rect::new(500, 480, 80, 16), Role::Button), label);
        let detected = detect_interruptions(screen(), &graph(vec![dialog, button], Vec::new()));
        assert!(detected[0].dismissible, "{label:?} is a dismiss control");
    }
}

#[test]
fn a_label_is_lowercased_with_unicode_mappings() {
    // `char::to_lowercase` folds every script, not only ASCII. The Kelvin sign
    // U+212A lowercases to `k`, so `OK` reads as `ok` and `OKAY` as `okay`.
    // An ASCII-only lowercasing would leave both stuck, and no other test would
    // notice, so this label pins the branch.
    for label in ["O\u{212A}", "O\u{212A}AY"] {
        let dialog = element(1, Rect::new(400, 300, 200, 200), Role::Dialog);
        let button = labelled(element(2, Rect::new(500, 480, 80, 16), Role::Button), label);
        let detected = detect_interruptions(screen(), &graph(vec![dialog, button], Vec::new()));
        assert!(
            detected[0].dismissible,
            "{label:?} lowercases to a dismiss word"
        );
    }
}

#[test]
fn a_punctuated_label_that_does_not_dismiss_stays_stuck() {
    // Stripping punctuation must not turn unrelated copy into a dismiss
    // control: only the listed words and whole labels count.
    for label in [
        "Continue.",
        "Submit!",
        "Learn more.",
        "Next.",
        // A label with no word does not match the whole-label list: only
        // punctuation, whitespace, or a decorative glyph that is not `×`.
        "",
        "!!!",
        "---",
        "   ",
        "✕",
        // The whole-label arm is an exact word list, not a subset.
        "Got it now",
        // A token is an alphanumeric run, so a digit keeps `close1` from
        // matching the `close` word.
        "Close1",
        "ok2",
        // The whole-label arm compares the complete word list, so a fragment
        // of a listed label is not that label: `No` is not `no thanks`, and
        // `Got` is not `got it`.
        "No",
        "Got",
        "Thanks",
        "It",
        "Not",
        "Now",
        // The comparison is an ordered list equality, not a set: reversed or
        // duplicated copy is not the listed label.
        "Thanks no",
        "Now not",
        "It got",
        "Got got it",
        // `is_alphanumeric` is Unicode-aware, so a non-ASCII letter is part of
        // the word it touches and a label beside the glyph is not the glyph.
        "éclose",
        "closeé",
        "é×",
        "café",
        // The glyph arm needs the label to be exactly `×` after trimming, not
        // to start with or contain one, and the trim stops at an alphanumeric
        // character rather than at any non-letter.
        "××",
        "× ×",
        "×!!×",
        "×a",
        "a×",
        "×1",
        "1×",
    ] {
        let dialog = element(1, Rect::new(400, 300, 200, 200), Role::Dialog);
        let button = labelled(element(2, Rect::new(500, 480, 80, 16), Role::Button), label);
        let detected = detect_interruptions(screen(), &graph(vec![dialog, button], Vec::new()));
        assert!(
            !detected[0].dismissible,
            "{label:?} is not a dismiss control"
        );
    }
}

#[test]
fn a_dismiss_word_glued_to_the_glyph_still_dismisses() {
    // `×` is a separator for the word split, so an extracted label that joins
    // the glyph to a dismiss word keeps the word: `×Close` must dismiss exactly
    // like `Close`.
    for label in ["×Close", "Close×", "ok×", "×ok", "×Dismiss", "accept×"] {
        let dialog = element(1, Rect::new(400, 300, 200, 200), Role::Dialog);
        let close = labelled(element(2, Rect::new(500, 480, 80, 16), Role::Button), label);
        let detected = detect_interruptions(screen(), &graph(vec![dialog, close], Vec::new()));
        assert!(detected[0].dismissible, "{label:?} carries a dismiss word");
    }
}

#[test]
fn a_punctuated_dismiss_glyph_still_dismisses() {
    // `×` is the one label with no alphanumeric word, and the doc lists it as a
    // dismiss action. It follows the same rule as every other label: other
    // punctuation around it is a separator.
    // Any punctuation is a separator, not only ASCII punctuation: `…` and `«»
    // are not alphanumeric, so they wrap the glyph exactly as `!` and `[` do.
    for label in ["×", "×!", "[×]", "( × )", "× ...", "…×", "«×»", "×…", "…×…"] {
        let dialog = element(1, Rect::new(400, 300, 200, 200), Role::Dialog);
        let close = with_text(element(2, Rect::new(500, 480, 80, 16), Role::Button), label);
        let detected = detect_interruptions(screen(), &graph(vec![dialog, close], Vec::new()));
        assert!(detected[0].dismissible, "{label:?} is a dismiss glyph");
    }
}
