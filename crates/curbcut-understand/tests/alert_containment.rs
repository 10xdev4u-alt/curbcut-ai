//! An alert must sit inside the surface it marks, not merely overlap it.
//!
//! `docs/INTERRUPTIONS.md` says a surface is dismissible "when an alert role
//! sits inside it", and `Surface::has_alert` is documented as "whether an alert
//! element sits inside the surface". Both names, and the reason the page gives
//! ("an alert is transient by definition"), require containment. The detector
//! used `rect.intersects(element.rect)`, so an alert that only overlapped a
//! dialog's edge made the dialog alert-bearing: the popup was classified as a
//! toast and reported as dismissible.

use curbcut_core::id::{AppId, ElementId};
use curbcut_core::types::{Element, InterruptionKind, Rect, Region, RegionKind, Role, ScreenGraph};
use curbcut_understand::interruption::detect_interruptions;

fn app() -> AppId {
    AppId::new("example")
}

fn element(id: u64, rect: Rect, role: Role) -> Element {
    Element::new(ElementId(id), rect, role, app())
}

fn graph(elements: Vec<Element>, regions: Vec<Region>) -> ScreenGraph {
    ScreenGraph {
        elements,
        regions,
        app: Some(app()),
        trace_id: None,
    }
}

fn screen() -> Rect {
    Rect::new(0, 0, 1000, 800)
}

/// An alert that overlaps the dialog's bottom edge by 40 px without sitting
/// inside it: `400..600 x 470..510` is not contained in `400..600 x 300..500`.
#[test]
fn an_overlapping_alert_does_not_mark_the_dialog_dismissible() {
    let dialog = element(1, Rect::new(400, 300, 200, 200), Role::Dialog);
    let alert = element(2, Rect::new(400, 470, 200, 40), Role::Alert);
    let detected = detect_interruptions(screen(), &graph(vec![dialog, alert], Vec::new()));

    let popup = detected
        .iter()
        .find(|item| item.rect == Rect::new(400, 300, 200, 200))
        .expect("the dialog is reported");
    assert_eq!(
        popup.kind,
        InterruptionKind::Popup,
        "a dialog that merely overlaps an alert is still a popup, not a toast"
    );
    assert!(
        !popup.dismissible,
        "an alert that does not sit inside the dialog cannot make it dismissible"
    );
}

/// The containment case the docs describe still works.
#[test]
fn an_alert_inside_the_dialog_marks_it_dismissible() {
    let dialog = element(1, Rect::new(400, 300, 200, 200), Role::Dialog);
    let alert = element(2, Rect::new(450, 400, 100, 40), Role::Alert);
    let detected = detect_interruptions(screen(), &graph(vec![dialog, alert], Vec::new()));

    let popup = detected
        .iter()
        .find(|item| item.rect == Rect::new(400, 300, 200, 200))
        .expect("the dialog is reported");
    assert_eq!(popup.kind, InterruptionKind::Toast);
    assert!(
        popup.dismissible,
        "an alert inside the dialog is transient, so the dialog is dismissible"
    );
}

/// A full-screen modal that contains a small alert stays a paywall but inherits
/// the alert's dismissibility, as the crate's unit test asserts.
#[test]
fn a_modal_containing_an_alert_stays_a_dismissible_paywall() {
    let modal = Region {
        kind: RegionKind::Modal,
        rect: Rect::new(0, 0, 1000, 800),
        reading_order: 0,
    };
    let alert = element(1, Rect::new(400, 760, 200, 30), Role::Alert);
    let detected = detect_interruptions(screen(), &graph(vec![alert], vec![modal]));
    assert_eq!(detected.len(), 1);
    assert_eq!(detected[0].kind, InterruptionKind::Paywall);
    assert!(detected[0].dismissible);
}

/// The interruption reported for `dialog` with one alert in the graph.
fn dialog_with(dialog: Rect, alert: Rect) -> curbcut_core::types::Interruption {
    let detected = detect_interruptions(
        screen(),
        &graph(
            vec![
                element(1, dialog, Role::Dialog),
                element(2, alert, Role::Alert),
            ],
            Vec::new(),
        ),
    );
    detected
        .into_iter()
        .find(|item| item.rect == dialog)
        .expect("the dialog is reported")
}

/// A zero-width alert on the dialog's exclusive right edge is outside every
/// point of the dialog (`Rect::contains` rejects `x == right`), and it paints
/// no pixel, so it cannot mark the dialog.
#[test]
fn a_zero_width_alert_on_the_right_edge_does_not_mark_the_dialog() {
    let dialog = Rect::new(400, 300, 200, 200);
    let popup = dialog_with(dialog, Rect::new(600, 400, 0, 10));
    assert_eq!(popup.kind, InterruptionKind::Popup);
    assert!(
        !popup.dismissible,
        "an empty alert cannot make a dialog dismissible"
    );
}

/// The same on the exclusive bottom edge.
#[test]
fn a_zero_height_alert_on_the_bottom_edge_does_not_mark_the_dialog() {
    let dialog = Rect::new(400, 300, 200, 200);
    let popup = dialog_with(dialog, Rect::new(450, 500, 100, 0));
    assert_eq!(popup.kind, InterruptionKind::Popup);
    assert!(
        !popup.dismissible,
        "an empty alert cannot make a dialog dismissible"
    );
}

/// The corner case: both exclusive edges at once.
#[test]
fn a_zero_area_alert_at_the_corner_does_not_mark_the_dialog() {
    let dialog = Rect::new(400, 300, 200, 200);
    let popup = dialog_with(dialog, Rect::new(600, 500, 0, 0));
    assert_eq!(popup.kind, InterruptionKind::Popup);
    assert!(
        !popup.dismissible,
        "an empty alert cannot make a dialog dismissible"
    );
}

/// A zero-area alert inside the dialog paints nothing either.
#[test]
fn a_zero_area_alert_inside_the_dialog_does_not_mark_it() {
    let dialog = Rect::new(400, 300, 200, 200);
    let popup = dialog_with(dialog, Rect::new(450, 400, 0, 0));
    assert_eq!(popup.kind, InterruptionKind::Popup);
    assert!(
        !popup.dismissible,
        "an empty alert cannot make a dialog dismissible"
    );
}

/// An alert whose origin is `i32::MAX` has no pixel left of the saturated right
/// edge, so it must not mark a dialog whose own right edge saturates there too.
#[test]
fn a_saturated_empty_alert_at_the_coordinate_limit_does_not_mark_the_dialog() {
    let dialog = Rect::new(i32::MAX - 10, 300, 10, 200);
    let popup = dialog_with(dialog, Rect::new(i32::MAX, 400, 1, 10));
    assert_eq!(popup.kind, InterruptionKind::Popup);
    assert!(
        !popup.dismissible,
        "an alert with no pixel inside cannot mark the dialog"
    );
}

/// A one-pixel-wide alert on the dialog's last column is non-empty and ends at
/// the shared edge, so it is contained.
#[test]
fn a_one_pixel_alert_on_the_last_column_marks_the_dialog() {
    let dialog = Rect::new(400, 300, 200, 200);
    let popup = dialog_with(dialog, Rect::new(599, 400, 1, 10));
    assert_eq!(popup.kind, InterruptionKind::Toast);
    assert!(popup.dismissible);
}

/// An alert one pixel wider than the dialog on each side is not contained.
#[test]
fn a_wider_alert_does_not_mark_the_dialog() {
    let dialog = Rect::new(400, 300, 200, 200);
    let popup = dialog_with(dialog, Rect::new(399, 400, 202, 40));
    assert_eq!(popup.kind, InterruptionKind::Popup);
    assert!(
        !popup.dismissible,
        "an alert that protrudes cannot make the dialog dismissible"
    );
}

/// The dialog's box itself counts: edges are inclusive on the inside.
#[test]
fn an_alert_equal_to_the_dialog_marks_it() {
    let dialog = Rect::new(400, 300, 200, 200);
    let popup = dialog_with(dialog, dialog);
    assert_eq!(popup.kind, InterruptionKind::Toast);
    assert!(popup.dismissible);
}
