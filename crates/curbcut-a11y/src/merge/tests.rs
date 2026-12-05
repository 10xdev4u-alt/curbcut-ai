//! Tests for the a11y + vision merge.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use curbcut_core::id::{AppId, ElementId};
use curbcut_core::types::{Element, ElementState, Role, Source};

use super::*;

fn app() -> AppId {
    AppId::new("demo")
}

fn element(id: u64, x: i32, y: i32, w: u32, h: u32, role: Role) -> Element {
    Element::new(ElementId(id), Rect::new(x, y, w, h), role, app())
}

fn detection(x: i32, y: i32, w: u32, h: u32, role: Role) -> VisionDetection {
    VisionDetection::new(Rect::new(x, y, w, h), role, 0.8)
}

#[test]
fn the_config_has_sane_defaults() {
    let config = MergeConfig::default();
    assert_eq!(config.min_iou(), DEFAULT_MIN_IOU);
    assert_eq!(config.rect_conflict_iou(), DEFAULT_RECT_CONFLICT_IOU);
    assert_eq!(config.vision_id_start(), DEFAULT_VISION_ID_START);
    assert_eq!(DEFAULT_MIN_IOU, 0.3);
    assert_eq!(DEFAULT_RECT_CONFLICT_IOU, 0.5);

    let clamped = MergeConfig::new(2.0, -1.0, 7);
    assert_eq!(clamped.min_iou(), 1.0);
    assert_eq!(clamped.rect_conflict_iou(), 0.0);
    assert_eq!(clamped.vision_id_start(), 7);
}

#[test]
fn a_nan_threshold_falls_back_to_its_default() {
    // `f32::clamp` passes NaN, and every comparison with NaN is false, so a
    // NaN threshold widens matching instead of disabling it.
    let config = MergeConfig::new(f32::NAN, f32::NAN, DEFAULT_VISION_ID_START);

    // IoU 0.1 is below the default 0.3 floor, so the pair must not match.
    let engine = MergeEngine::new(config);
    let a = element(1, 0, 0, 100, 50, Role::Button);
    let v = detection(0, 0, 100, 5, Role::Button);
    let report = engine.merge(app(), &[a], std::slice::from_ref(&v));
    assert_eq!(report.matched(), 0, "a weak overlap must not match");
    assert_eq!(report.a11y_only(), 1);
    assert_eq!(report.vision_only(), 1);

    // IoU 2/3 is above the default 0.5 agreement point, so the a11y rect wins
    // and no rect conflict is recorded.
    let a = element(1, 0, 0, 100, 100, Role::Button);
    let v = detection(10, 0, 100, 80, Role::Button);
    let report = engine.merge(app(), &[a], std::slice::from_ref(&v));
    assert_eq!(report.matched(), 1);
    assert_eq!(report.conflicts(), 0);
    assert_eq!(
        report.elements()[0].element().rect,
        Rect::new(0, 0, 100, 100)
    );

    assert_eq!(config.min_iou(), DEFAULT_MIN_IOU);
    assert_eq!(config.rect_conflict_iou(), DEFAULT_RECT_CONFLICT_IOU);
}

#[test]
fn role_compatibility_is_family_based() {
    assert_eq!(
        role_compatibility(&Role::Button, &Role::Button),
        RoleCompat::Same
    );
    assert_eq!(
        role_compatibility(&Role::Button, &Role::Link),
        RoleCompat::Compatible
    );
    assert_eq!(
        role_compatibility(&Role::StaticText, &Role::Heading),
        RoleCompat::Compatible
    );
    assert_eq!(
        role_compatibility(&Role::Button, &Role::StaticText),
        RoleCompat::Different
    );
    assert_eq!(
        role_compatibility(&Role::Image, &Role::Button),
        RoleCompat::Different
    );
    assert_eq!(
        role_compatibility(&Role::Unknown("weird".to_string()), &Role::Button),
        RoleCompat::Compatible
    );
}

#[test]
fn an_identical_pair_merges_into_one_element() {
    let engine = MergeEngine::default();
    let mut a = element(1, 0, 0, 100, 50, Role::Button);
    a.label = Some("Save".to_string());
    a.text = Some("Save".to_string());
    let v = detection(0, 0, 100, 50, Role::Button);

    let report = engine.merge(app(), &[a.clone()], std::slice::from_ref(&v));

    assert_eq!(report.len(), 1);
    assert_eq!(report.matched(), 1);
    assert_eq!(report.a11y_only(), 0);
    assert_eq!(report.vision_only(), 0);
    assert_eq!(report.conflicts(), 0);

    let merged = &report.elements()[0];
    assert!(merged.is_matched());
    assert!(!merged.is_semantic_only());
    assert!(!merged.is_vision_only());
    assert!(!merged.has_conflicts());

    let element = merged.element();
    assert_eq!(element.id, ElementId(1));
    assert_eq!(element.rect, Rect::new(0, 0, 100, 50));
    assert_eq!(element.role, Role::Button);
    assert_eq!(element.label.as_deref(), Some("Save"));
    assert_eq!(element.text.as_deref(), Some("Save"));
    assert_eq!(element.state, ElementState::enabled());
    assert_eq!(element.confidence, 1.0, "the higher confidence wins");

    let provenance = merged.provenance();
    assert!(provenance.rect.source.contains(Source::A11y));
    assert!(provenance.label.source.contains(Source::A11y));
    assert!(provenance.text.source.contains(Source::A11y));
    assert!(provenance.state.source.contains(Source::A11y));
    assert!(!provenance.rect.source.contains(Source::Vision));
}

#[test]
fn vision_supplies_text_when_a11y_is_silent() {
    let engine = MergeEngine::default();
    let a = element(1, 0, 0, 100, 50, Role::StaticText);
    let v = detection(0, 0, 100, 50, Role::StaticText).with_text("Recognized words");

    let report = engine.merge(app(), &[a], &[v]);
    let merged = &report.elements()[0];

    assert_eq!(merged.element().text.as_deref(), Some("Recognized words"));
    assert!(merged.provenance().text.source.contains(Source::Vision));
    assert!(!merged.provenance().text.source.contains(Source::A11y));
    assert_eq!(report.conflicts(), 0);
}

#[test]
fn a11y_wins_the_role_and_the_disagreement_is_flagged() {
    let engine = MergeEngine::default();
    let a = element(1, 0, 0, 100, 100, Role::Button);
    let v = detection(30, 0, 100, 100, Role::Link);

    let report = engine.merge(app(), &[a], &[v]);
    let merged = &report.elements()[0];

    assert_eq!(merged.element().role, Role::Button);
    assert_eq!(report.conflicts(), 1);
    let conflict = &merged.conflicts()[0];
    assert_eq!(conflict.property(), MergeProperty::Role);
    assert_eq!(conflict.a11y(), &ConflictValue::role(&Role::Button));
    assert_eq!(conflict.vision(), &ConflictValue::role(&Role::Link));
    // The value is the a11y role, so its provenance names a11y alone. The
    // disagreement lives in the conflict list.
    assert!(merged.provenance().role.source.contains(Source::A11y));
    assert!(!merged.provenance().role.source.contains(Source::Vision));
    assert_eq!(conflict.describe(), "role: a11y=button, vision=link");
}

#[test]
fn a_role_conflict_keeps_the_a11y_role_and_its_confidence() {
    let engine = MergeEngine::default();
    let mut a = element(1, 0, 0, 100, 100, Role::Button);
    a.confidence = 0.4;
    let v = VisionDetection::new(Rect::new(0, 0, 100, 100), Role::Link, 0.9);

    let report = engine.merge(app(), &[a], &[v]);
    let merged = &report.elements()[0];

    assert_eq!(merged.element().role, Role::Button);
    assert_eq!(report.conflicts(), 1);
    // The kept value is a11y's, so its provenance carries a11y's 0.4, not the
    // detector's higher 0.9, and not the element's own max of 0.9.
    assert_eq!(merged.provenance().role.confidence, 0.4);
    assert!(merged.provenance().role.source.contains(Source::A11y));
    assert!(!merged.provenance().role.source.contains(Source::Vision));
    assert_eq!(merged.element().confidence, 0.9);
}

#[test]
fn a_role_conflict_bounds_the_role_confidence() {
    // `Provenance` documents `0.0..=1.0`, so the role property clamps an
    // out-of-range element confidence. The element's own confidence is not a
    // provenance value and keeps the higher of the two pipelines' figures.
    let engine = MergeEngine::default();
    for (raw, expected) in [(2.5_f32, 1.0_f32), (-1.0, 0.0)] {
        let mut a = element(1, 0, 0, 100, 100, Role::Button);
        a.confidence = raw;
        let v = VisionDetection::new(Rect::new(0, 0, 100, 100), Role::Link, 0.2);
        let report = engine.merge(app(), &[a], &[v]);
        let merged = &report.elements()[0];
        assert_eq!(merged.provenance().role.confidence, expected);
        assert_eq!(report.conflicts(), 1);
    }
}

#[test]
fn a_matched_pair_bounds_every_property_confidence() {
    // Every property goes through a constructor that enforces the documented
    // `0.0..=1.0` range, so an out-of-range element confidence cannot leak
    // into a provenance value.
    let engine = MergeEngine::default();
    let mut a = element(1, 0, 0, 100, 100, Role::Button);
    a.confidence = 1.5;
    a.label = Some("Save".to_string());
    a.text = Some("Save".to_string());
    let v = VisionDetection::new(Rect::new(0, 0, 100, 100), Role::Button, 0.2).with_text("Save");
    let report = engine.merge(app(), &[a], &[v]);
    let merged = &report.elements()[0];
    let provenance = merged.provenance();
    for (name, confidence) in [
        ("rect", provenance.rect.confidence),
        ("role", provenance.role.confidence),
        ("label", provenance.label.confidence),
        ("text", provenance.text.confidence),
        ("state", provenance.state.confidence),
    ] {
        assert_eq!(confidence, 1.0, "{name} confidence was {confidence}");
    }
    // The element's own confidence is not a provenance value: it stays the
    // higher of the two pipelines' raw figures.
    assert_eq!(merged.element().confidence, 1.5);
}

#[test]
fn an_a11y_only_element_bounds_every_property_confidence() {
    let engine = MergeEngine::default();
    let mut a = element(1, 0, 0, 10, 10, Role::TextField);
    a.confidence = -1.0;
    a.label = Some("Name".to_string());
    a.text = Some("Name".to_string());
    let report = engine.merge(app(), &[a], &[]);
    let merged = &report.elements()[0];
    let provenance = merged.provenance();
    for (name, confidence) in [
        ("rect", provenance.rect.confidence),
        ("role", provenance.role.confidence),
        ("label", provenance.label.confidence),
        ("text", provenance.text.confidence),
        ("state", provenance.state.confidence),
    ] {
        assert_eq!(confidence, 0.0, "{name} confidence was {confidence}");
    }
    assert_eq!(merged.element().confidence, -1.0);
}

#[test]
fn a_vision_only_nan_confidence_bounds_every_property() {
    let engine = MergeEngine::default();
    let v = VisionDetection::new(Rect::new(0, 0, 40, 20), Role::Link, f32::NAN).with_text("Home");
    assert!(v.confidence().is_nan());
    let report = engine.merge(app(), &[], std::slice::from_ref(&v));
    let merged = &report.elements()[0];
    let provenance = merged.provenance();
    for (name, confidence) in [
        ("rect", provenance.rect.confidence),
        ("role", provenance.role.confidence),
        ("text", provenance.text.confidence),
    ] {
        assert_eq!(confidence, 0.0, "{name} confidence was {confidence}");
    }
    // The detector's raw figure is passed through to the element unchanged:
    // `Element::confidence` is not a provenance value, and this change leaves
    // it alone.
    assert!(merged.element().confidence.is_nan());
}

#[test]
fn a_reconciled_rect_bounds_a_nan_confidence() {
    // A 0.4 IoU matches but is below the 0.5 conflict threshold, so the rect
    // comes from `reconciled`, which must clamp too. `max` drops a single
    // `NaN`, so the cases cover a finite survivor, an in-range value, and the
    // all-`NaN` fallback to `0.0`.
    let engine = MergeEngine::default();
    for (a_confidence, v_confidence, expected) in [
        (f32::NAN, f32::NAN, 0.0),
        (f32::NAN, 0.6, 0.6),
        (1.5, 0.6, 1.0),
    ] {
        let mut a = element(1, 0, 0, 100, 100, Role::Button);
        a.confidence = a_confidence;
        let v = VisionDetection::new(Rect::new(0, 0, 40, 100), Role::Button, v_confidence);
        let report = engine.merge(app(), &[a], std::slice::from_ref(&v));
        let merged = &report.elements()[0];
        assert_eq!(report.conflicts(), 1);
        assert_eq!(merged.provenance().rect.confidence, expected);
    }
}

#[test]
fn disagreeing_rects_are_unioned_and_flagged() {
    let engine = MergeEngine::default();
    let a = element(1, 0, 0, 100, 100, Role::Button);
    // IoU is 5000 / 15000 = 0.333: enough to match, not enough to agree.
    let v = detection(50, 0, 100, 100, Role::Button);

    let report = engine.merge(app(), &[a], &[v]);
    let merged = &report.elements()[0];

    assert_eq!(merged.element().rect, Rect::new(0, 0, 150, 100));
    assert_eq!(report.conflicts(), 1);
    let conflict = &merged.conflicts()[0];
    assert_eq!(conflict.property(), MergeProperty::Rect);
    assert_eq!(
        conflict.a11y(),
        &ConflictValue::rect(Rect::new(0, 0, 100, 100))
    );
    assert_eq!(
        conflict.vision(),
        &ConflictValue::rect(Rect::new(50, 0, 100, 100))
    );
    assert!(merged.provenance().rect.source.contains(Source::Vision));
    assert!(conflict.describe().contains("rect: a11y="));
}

#[test]
fn text_provenance_carries_the_confidence_of_the_pipeline_that_produced_it() {
    let engine = MergeEngine::default();
    // The a11y element has no text, so the text below is the detector's.
    let a = element(1, 0, 0, 100, 50, Role::StaticText);
    let v = detection(0, 0, 100, 50, Role::StaticText).with_text("Recognized words");

    let report = engine.merge(app(), &[a], &[v]);
    let merged = &report.elements()[0];
    let text = merged.provenance().text;

    assert!(text.source.contains(Source::Vision));
    assert_eq!(
        text.confidence, 0.8,
        "the text came from vision, so its provenance must carry the vision confidence, not the a11y element's 1.0"
    );
}

#[test]
fn a_blank_a11y_text_is_silence_so_vision_supplies_the_text() {
    let engine = MergeEngine::default();
    // An adapter commonly reports `Some("")` for a node with no accessible
    // name. That is silence, not text: the detector's words are all there is.
    for blank in ["", " ", "   ", "\n\t "] {
        let mut a = element(1, 0, 0, 100, 50, Role::StaticText);
        a.text = Some(blank.to_string());
        let v = detection(0, 0, 100, 50, Role::StaticText).with_text("Recognized words");

        let report = engine.merge(app(), &[a], &[v]);
        let merged = &report.elements()[0];
        assert_eq!(
            merged.element().text.as_deref(),
            Some("Recognized words"),
            "{blank:?} is silence, so the vision text must survive"
        );
        assert!(merged.provenance().text.source.contains(Source::Vision));
        assert!(!merged.provenance().text.source.contains(Source::A11y));
        assert_eq!(merged.provenance().text.confidence, 0.8);
        assert_eq!(
            report.conflicts(),
            0,
            "a blank a11y string and a vision string do not disagree"
        );
    }
}

#[test]
fn a11y_text_keeps_the_a11y_confidence_even_when_vision_agrees() {
    let engine = MergeEngine::default();
    let mut a = element(1, 0, 0, 100, 50, Role::StaticText);
    a.text = Some("Save".to_string());
    a.confidence = 0.6;
    let v = detection(0, 0, 100, 50, Role::StaticText).with_text("Save");

    let report = engine.merge(app(), &[a], &[v]);
    let merged = &report.elements()[0];
    let text = merged.provenance().text;

    assert!(text.source.contains(Source::A11y));
    assert_eq!(
        text.confidence, 0.6,
        "the a11y pipeline produced the text, so it carries the a11y confidence"
    );
    assert_eq!(
        merged.element().confidence,
        0.8,
        "the element confidence is still the higher of the two"
    );
}

#[test]
fn a_blank_detection_is_silence() {
    let engine = MergeEngine::default();

    // Both sides blank: no text, no conflict.
    let mut a = element(1, 0, 0, 10, 10, Role::StaticText);
    a.text = Some("  ".to_string());
    let v = detection(0, 0, 10, 10, Role::StaticText).with_text("\n");
    let report = engine.merge(app(), &[a], &[v]);
    let merged = &report.elements()[0];
    assert_eq!(merged.element().text.as_deref(), None);
    assert!(merged.provenance().text.source.is_empty());
    assert_eq!(report.conflicts(), 0);

    // A blank detection yields to a11y text that has content.
    let mut a = element(1, 0, 0, 10, 10, Role::StaticText);
    a.text = Some("Save".to_string());
    let v = detection(0, 0, 10, 10, Role::StaticText).with_text("   ");
    let report = engine.merge(app(), &[a], &[v]);
    let merged = &report.elements()[0];
    assert_eq!(merged.element().text.as_deref(), Some("Save"));
    assert!(merged.provenance().text.source.contains(Source::A11y));
    assert_eq!(report.conflicts(), 0);
}

#[test]
fn an_invisible_format_mark_is_not_text() {
    let engine = MergeEngine::default();

    // An adapter can report a zero-width or formatting mark for a node whose
    // text renders as nothing. That is silence, so the detector's words survive.
    for blank in ["\u{200b}", "\u{00ad}", "\u{feff}", "\u{2060}", "\u{200d}"] {
        let mut a = element(1, 0, 0, 100, 50, Role::StaticText);
        a.text = Some(blank.to_string());
        let v = detection(0, 0, 100, 50, Role::StaticText).with_text("Recognized words");

        let report = engine.merge(app(), &[a], &[v]);
        let merged = &report.elements()[0];
        assert_eq!(
            merged.element().text.as_deref(),
            Some("Recognized words"),
            "{blank:?} renders as nothing"
        );
        assert!(merged.provenance().text.source.contains(Source::Vision));
        assert_eq!(merged.provenance().text.confidence, 0.8);
        assert_eq!(report.conflicts(), 0);
    }
}

#[test]
fn a_soft_hyphen_inside_a_word_is_still_text() {
    let engine = MergeEngine::default();
    let mut a = element(1, 0, 0, 100, 50, Role::StaticText);
    a.text = Some("co\u{00ad}operate".to_string());
    let v = detection(0, 0, 100, 50, Role::StaticText).with_text("co\u{00ad}operate");

    let report = engine.merge(app(), &[a], &[v]);
    let merged = &report.elements()[0];
    assert_eq!(merged.element().text.as_deref(), Some("co\u{00ad}operate"));
    assert!(merged.provenance().text.source.contains(Source::A11y));
    assert_eq!(report.conflicts(), 0);
}

#[test]
fn a_single_source_blank_text_is_absent() {
    let engine = MergeEngine::default();

    // A vision-only element drops a blank detection instead of carrying a
    // string of spaces into the graph.
    let v = detection(0, 0, 10, 10, Role::StaticText).with_text("  ");
    let report = engine.merge(app(), &[], std::slice::from_ref(&v));
    let merged = &report.elements()[0];
    assert_eq!(merged.element().text.as_deref(), None);
    assert!(merged.provenance().text.source.is_empty());

    // The same rule for an a11y-only element.
    let mut a = element(1, 0, 0, 10, 10, Role::StaticText);
    a.text = Some("\u{200b}".to_string());
    let report = engine.merge(app(), &[a], &[]);
    let merged = &report.elements()[0];
    assert_eq!(merged.element().text.as_deref(), None);
    assert!(merged.provenance().text.source.is_empty());
}

#[test]
fn disagreeing_text_is_flagged_without_the_content() {
    let engine = MergeEngine::default();
    let mut a = element(1, 0, 0, 100, 50, Role::StaticText);
    a.text = Some("Save".to_string());
    let v = detection(0, 0, 100, 50, Role::StaticText).with_text("Save now");

    let report = engine.merge(app(), &[a], &[v]);
    let merged = &report.elements()[0];

    assert_eq!(merged.element().text.as_deref(), Some("Save"), "a11y wins");
    assert_eq!(report.conflicts(), 1);
    let conflict = &merged.conflicts()[0];
    assert_eq!(conflict.property(), MergeProperty::Text);

    let described = conflict.describe();
    assert!(described.contains("text: a11y="));
    assert!(
        !described.contains("Save"),
        "the content must not be described"
    );
    assert!(!described.contains("now"));
    assert!(described.contains("bytes"));
}

#[test]
fn a_text_conflict_carries_lengths_and_hashes() {
    let value = ConflictValue::content(Some("abcd"));
    match value {
        ConflictValue::Content { len, hash } => {
            assert_eq!(len, 4);
            assert_ne!(hash, 0);
        }
        other => panic!("expected content, got {other:?}"),
    }
    assert_eq!(ConflictValue::content(None), ConflictValue::Absent);

    let mut hasher = DefaultHasher::new();
    "abcd".hash(&mut hasher);
    let expected = format!("4 bytes (hash {})", hasher.finish());
    assert_eq!(ConflictValue::content(Some("abcd")).describe(), expected);
}

#[test]
fn an_incompatible_role_never_matches() {
    let engine = MergeEngine::default();
    let a = element(1, 0, 0, 100, 100, Role::Button);
    let v = detection(0, 0, 100, 100, Role::StaticText);

    let report = engine.merge(app(), &[a], &[v]);
    assert_eq!(report.matched(), 0);
    assert_eq!(report.a11y_only(), 1);
    assert_eq!(report.vision_only(), 1);
}

#[test]
fn the_best_iou_wins_a_contested_element() {
    let engine = MergeEngine::default();
    let a = element(1, 0, 0, 100, 100, Role::Button);
    let exact = detection(0, 0, 100, 100, Role::Button);
    let partial = detection(10, 10, 100, 100, Role::Button);

    let report = engine.merge(app(), std::slice::from_ref(&a), &[exact, partial]);
    assert_eq!(report.matched(), 1);
    assert_eq!(report.vision_only(), 1);
    assert_eq!(
        report.elements()[0].element().rect,
        Rect::new(0, 0, 100, 100)
    );
}

#[test]
fn unmatched_a11y_becomes_semantic_only() {
    let engine = MergeEngine::default();
    let a = element(1, 1_000, 1_000, 10, 10, Role::TextField);

    let report = engine.merge(app(), std::slice::from_ref(&a), &[]);
    let merged = &report.elements()[0];

    assert!(merged.is_semantic_only());
    assert!(!merged.is_matched());
    assert_eq!(merged.element().id, ElementId(1));
    assert_eq!(merged.element().rect, Rect::new(1_000, 1_000, 10, 10));
    assert!(merged.provenance().role.source.contains(Source::A11y));
}

#[test]
fn unmatched_vision_becomes_vision_only() {
    let engine = MergeEngine::default();
    let v = detection(0, 0, 40, 20, Role::Icon).with_text("Home");

    let report = engine.merge(app(), &[], std::slice::from_ref(&v));
    let merged = &report.elements()[0];

    assert!(merged.is_vision_only());
    assert_eq!(merged.element().id, ElementId(DEFAULT_VISION_ID_START));
    assert_eq!(merged.element().rect, Rect::new(0, 0, 40, 20));
    assert_eq!(merged.element().role, Role::Icon);
    assert_eq!(merged.element().text.as_deref(), Some("Home"));
    assert_eq!(merged.element().app, app());
    assert!(merged.provenance().rect.source.contains(Source::Vision));
    // The role value is the detection's, so its provenance names vision alone
    // at the detection's confidence.
    assert!(merged.provenance().role.source.contains(Source::Vision));
    assert!(!merged.provenance().role.source.contains(Source::A11y));
    assert_eq!(merged.provenance().role.confidence, 0.8);
}

#[test]
fn vision_only_ids_follow_the_input_order() {
    let engine = MergeEngine::default();
    let first = detection(0, 0, 10, 10, Role::Icon);
    let second = detection(20, 0, 10, 10, Role::Icon);

    let report = engine.merge(app(), &[], &[first, second]);
    let ids: Vec<u64> = report
        .elements()
        .iter()
        .map(|merged| merged.element().id.get())
        .collect();
    assert_eq!(
        ids,
        vec![DEFAULT_VISION_ID_START, DEFAULT_VISION_ID_START + 1]
    );
}

#[test]
fn a_vision_id_never_collides_with_an_a11y_id() {
    // The configured start sits exactly on an a11y id. The vision-only element
    // must take the next free value instead of duplicating it: the graph is
    // keyed by id, and a duplicate is rejected by the core validator.
    let a = element(1_000, 0, 0, 10, 10, Role::Button);
    let v = detection(500, 500, 10, 10, Role::Button);
    let engine = MergeEngine::new(MergeConfig::new(0.3, 0.5, 1_000));

    let report = engine.merge(app(), std::slice::from_ref(&a), std::slice::from_ref(&v));
    let ids: Vec<u64> = report
        .elements()
        .iter()
        .map(|merged| merged.element().id.get())
        .collect();
    assert_eq!(ids, vec![1_000, 1_001]);
    assert_ne!(ids[0], ids[1], "merged element ids must be unique");
}

#[test]
fn a_vision_id_never_collides_with_another_at_the_top_of_the_id_space() {
    // `start + index` with `saturating_add` mapped every detection onto
    // `u64::MAX`, so two vision-only elements shared one id.
    let engine = MergeEngine::new(MergeConfig::new(0.3, 0.5, u64::MAX));
    let first = detection(0, 0, 10, 10, Role::Icon);
    let second = detection(20, 0, 10, 10, Role::Icon);

    let report = engine.merge(app(), &[], &[first, second]);
    let ids: Vec<u64> = report
        .elements()
        .iter()
        .map(|merged| merged.element().id.get())
        .collect();
    assert_eq!(
        ids,
        vec![u64::MAX, 0],
        "the search wraps to the first free id"
    );
}

#[test]
fn vision_ids_keep_input_order_while_skipping_used_ids() {
    // a11y ids 10 and 12 are in the graph, so the three detections take 11,
    // 13, and 14, in input order.
    let a = vec![
        element(10, 0, 0, 10, 10, Role::Button),
        element(12, 0, 0, 10, 10, Role::StaticText),
    ];
    let v = vec![
        detection(500, 0, 10, 10, Role::Button),
        detection(600, 0, 10, 10, Role::StaticText),
        detection(700, 0, 10, 10, Role::Icon),
    ];
    let engine = MergeEngine::new(MergeConfig::new(0.3, 0.5, 10));

    let report = engine.merge(app(), &a, &v);
    let ids: Vec<u64> = report
        .elements()
        .iter()
        .map(|merged| merged.element().id.get())
        .collect();
    assert_eq!(ids, vec![10, 12, 11, 13, 14]);
    let unique: std::collections::BTreeSet<u64> = ids.iter().copied().collect();
    assert_eq!(unique.len(), ids.len(), "every merged id is unique");
}

#[test]
fn the_merge_is_deterministic() {
    let a = vec![
        element(1, 0, 0, 100, 100, Role::Button),
        element(2, 200, 0, 50, 50, Role::StaticText),
        element(3, 400, 0, 50, 50, Role::Link),
    ];
    let v = vec![
        detection(0, 0, 100, 100, Role::Button),
        detection(210, 5, 50, 50, Role::StaticText),
        detection(600, 0, 50, 50, Role::Icon),
    ];

    let first = MergeEngine::default().merge(app(), &a, &v);
    let second = MergeEngine::default().merge(app(), &a, &v);
    assert_eq!(first, second);
    assert_eq!(first.matched(), 2);
    assert_eq!(first.vision_only(), 1);
}

#[test]
fn empty_inputs_produce_an_empty_graph() {
    let report = MergeEngine::default().merge(app(), &[], &[]);
    assert!(report.is_empty());
    assert_eq!(report.len(), 0);
    assert_eq!(report.matched(), 0);
}

#[test]
fn a_detection_redacts_its_text_in_logs() {
    let detection = detection(0, 0, 10, 10, Role::StaticText).with_text("alpha-bravo");
    let debug = format!("{detection:?}");
    assert!(!debug.contains("alpha-bravo"));
    assert!(debug.contains("text_len"));
}

#[test]
fn merge_properties_are_named() {
    assert_eq!(MergeProperty::Rect.as_str(), "rect");
    assert_eq!(MergeProperty::Text.as_str(), "text");
    assert_eq!(MergeProperty::ALL.len(), 5);
    assert_eq!(MergeProperty::State.to_string(), "state");
}

#[test]
fn the_documented_rules_match_the_code() {
    let doc = include_str!("../../../../docs/MERGE.md");
    for word in ["merge", "iou", "provenance", "conflict", "deterministic"] {
        assert!(doc.contains(word), "docs/MERGE.md does not state `{word}`");
    }
}

#[test]
fn a_role_conflict_description_does_not_echo_an_unknown_raw_role() {
    // A raw platform role is free-form text, so the diagnostic panel must not
    // reproduce it even when a caller builds a role conflict directly.
    let raw = "CC-ROLE-SECRET-aX9";
    let described = ConflictValue::role(&Role::Unknown(raw.to_string())).describe();
    assert_eq!(described, "<unknown>");
    let conflict = MergeConflict::new(
        MergeProperty::Role,
        ConflictValue::role(&Role::Unknown(raw.to_string())),
        ConflictValue::role(&Role::Button),
    );
    let sentence = conflict.describe();
    assert!(!sentence.contains(raw), "{sentence}");
    assert_eq!(sentence, "role: a11y=<unknown>, vision=button");
}
