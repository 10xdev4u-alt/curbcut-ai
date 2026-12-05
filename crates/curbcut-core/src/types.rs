//! Core value types shared by every crate.
//!
//! The rule that matters most: these types may carry **lengths and hashes**, but
//! `Debug` and `Display` impls must never print screen content. Content lives in
//! `Element::label` and `Element::text`; every formatting path redacts it.

use std::collections::BTreeSet;
use std::fmt;

use crate::error::Result;
use crate::id::{AppId, ElementId, ProfileId, RuleId, StableId, TraceId};

/// A width and height in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Size {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

impl Size {
    /// Creates a size.
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    /// Whether either dimension is zero.
    pub fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// Area in pixels.
    pub fn area(self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }
}

/// A point in screen coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Point {
    /// X coordinate.
    pub x: i32,
    /// Y coordinate.
    pub y: i32,
}

impl Point {
    /// Creates a point.
    pub fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// An axis-aligned rectangle in screen coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
}

impl Rect {
    /// Creates a rectangle.
    pub fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Right edge, exclusive.
    ///
    /// Saturated: a rectangle with coordinates near `i32::MAX`, or a width
    /// above `i32::MAX`, yields `i32::MAX` rather than overflowing or wrapping.
    pub fn right(self) -> i32 {
        edge(self.x, self.width)
    }

    /// Bottom edge, exclusive.
    ///
    /// Saturated: a rectangle with coordinates near `i32::MAX`, or a height
    /// above `i32::MAX`, yields `i32::MAX` rather than overflowing or wrapping.
    pub fn bottom(self) -> i32 {
        edge(self.y, self.height)
    }

    /// Area.
    pub fn area(self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    /// Whether either dimension is zero.
    pub fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// Whether the point is inside.
    pub fn contains(self, point: Point) -> bool {
        point.x >= self.x && point.x < self.right() && point.y >= self.y && point.y < self.bottom()
    }

    /// Whether two rectangles overlap.
    pub fn intersects(self, other: Self) -> bool {
        self.intersection(other).is_some()
    }

    /// The overlapping region, or `None`.
    pub fn intersection(self, other: Self) -> Option<Self> {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        if right <= x || bottom <= y {
            return None;
        }
        Some(Self::new(
            x,
            y,
            dimension(i64::from(right) - i64::from(x)),
            dimension(i64::from(bottom) - i64::from(y)),
        ))
    }

    /// The smallest rectangle containing both.
    pub fn union(self, other: Self) -> Self {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        let right = self.right().max(other.right());
        let bottom = self.bottom().max(other.bottom());
        Self::new(
            x,
            y,
            dimension(i64::from(right) - i64::from(x)),
            dimension(i64::from(bottom) - i64::from(y)),
        )
    }

    /// Intersection over union, in `0.0..=1.0`.
    ///
    /// Both operands contribute their covered (saturated) area, not their raw
    /// `width * height`: mixing the two scores a rectangle below `1.0` against
    /// itself once an edge clamps. The union is computed in `u128`, so two
    /// maximal rectangles cannot clamp the denominator. `intersection` bounds
    /// the overlap by both operands' saturated spans, so the subtraction
    /// cannot underflow.
    pub fn iou(self, other: Self) -> f32 {
        match self.intersection(other) {
            Some(overlap) if !self.is_empty() => {
                let overlap_area = u128::from(overlap.area());
                let union = Self::effective_area(self) + Self::effective_area(other) - overlap_area;
                if union == 0 {
                    0.0
                } else {
                    overlap_area as f32 / union as f32
                }
            }
            _ => 0.0,
        }
    }

    /// The area a rectangle actually covers once its edges saturate.
    ///
    /// [`Rect::right`] and [`Rect::bottom`] clamp to `i32::MAX`, so a rectangle
    /// whose `x + width` passes `i32::MAX` covers fewer pixels than its raw
    /// [`Rect::area`] reports. A saturated span is at most `u32::MAX` (`2^32 - 1`), so the `u128`
    /// product cannot overflow.
    fn effective_area(r: Rect) -> u128 {
        let width = (i64::from(r.right()) - i64::from(r.x)).max(0) as u64;
        let height = (i64::from(r.bottom()) - i64::from(r.y)).max(0) as u64;
        u128::from(width) * u128::from(height)
    }
}

/// An edge from `origin` plus a `u32` dimension, computed in `i64`.
///
/// The exact sum can leave `i32`; it clamps rather than wrapping, so
/// `right() >= x` and `bottom() >= y` hold for any rectangle a caller can
/// build. The intermediate `i64` sum keeps the full dimension before clamping.
fn edge(origin: i32, value: u32) -> i32 {
    (i64::from(origin) + i64::from(value)).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// A signed extent as a `u32` dimension, clamped to the representable range.
fn dimension(value: i64) -> u32 {
    value.clamp(0, i64::from(u32::MAX)) as u32
}

/// The semantic role of an element.
///
/// [`Role::Unknown`] keeps the raw platform role so a profile can match it, but
/// it is a free-form string from the accessibility tree. `as_str` is the
/// accessor for it; `Debug` prints its length and `Display` prints `<unknown>`,
/// never the text.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Role {
    /// A button.
    Button,
    /// A hyperlink.
    Link,
    /// An editable text field.
    TextField,
    /// A checkbox.
    Checkbox,
    /// A radio button.
    Radio,
    /// A switch.
    Switch,
    /// A menu item.
    MenuItem,
    /// A tab.
    Tab,
    /// A dialog surface.
    Dialog,
    /// An alert or status message.
    Alert,
    /// An image.
    Image,
    /// An icon.
    Icon,
    /// Static text.
    StaticText,
    /// A heading.
    Heading,
    /// A list container.
    List,
    /// A list item.
    ListItem,
    /// A table.
    Table,
    /// A role we do not map yet; the raw platform role is preserved.
    Unknown(String),
}

impl Role {
    /// Whether the role is directly interactive.
    pub fn is_interactive(&self) -> bool {
        matches!(
            self,
            Role::Button
                | Role::Link
                | Role::TextField
                | Role::Checkbox
                | Role::Radio
                | Role::Switch
                | Role::MenuItem
                | Role::Tab
        )
    }

    /// The stable string form used in profiles and plans.
    pub fn as_str(&self) -> &str {
        match self {
            Role::Button => "button",
            Role::Link => "link",
            Role::TextField => "text_field",
            Role::Checkbox => "checkbox",
            Role::Radio => "radio",
            Role::Switch => "switch",
            Role::MenuItem => "menu_item",
            Role::Tab => "tab",
            Role::Dialog => "dialog",
            Role::Alert => "alert",
            Role::Image => "image",
            Role::Icon => "icon",
            Role::StaticText => "static_text",
            Role::Heading => "heading",
            Role::List => "list",
            Role::ListItem => "list_item",
            Role::Table => "table",
            Role::Unknown(raw) => raw,
        }
    }
}

impl fmt::Debug for Role {
    /// Prints the variant name; an unknown role prints its raw string's length.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Role::Unknown(raw) => f
                .debug_struct("Unknown")
                .field("raw_len", &raw.len())
                .finish(),
            Role::Button => f.write_str("Button"),
            Role::Link => f.write_str("Link"),
            Role::TextField => f.write_str("TextField"),
            Role::Checkbox => f.write_str("Checkbox"),
            Role::Radio => f.write_str("Radio"),
            Role::Switch => f.write_str("Switch"),
            Role::MenuItem => f.write_str("MenuItem"),
            Role::Tab => f.write_str("Tab"),
            Role::Dialog => f.write_str("Dialog"),
            Role::Alert => f.write_str("Alert"),
            Role::Image => f.write_str("Image"),
            Role::Icon => f.write_str("Icon"),
            Role::StaticText => f.write_str("StaticText"),
            Role::Heading => f.write_str("Heading"),
            Role::List => f.write_str("List"),
            Role::ListItem => f.write_str("ListItem"),
            Role::Table => f.write_str("Table"),
        }
    }
}

impl fmt::Display for Role {
    /// The stable name for a known role; `<unknown>` for a raw platform role.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Role::Unknown(_) => f.write_str("<unknown>"),
            Role::Button => f.write_str("button"),
            Role::Link => f.write_str("link"),
            Role::TextField => f.write_str("text_field"),
            Role::Checkbox => f.write_str("checkbox"),
            Role::Radio => f.write_str("radio"),
            Role::Switch => f.write_str("switch"),
            Role::MenuItem => f.write_str("menu_item"),
            Role::Tab => f.write_str("tab"),
            Role::Dialog => f.write_str("dialog"),
            Role::Alert => f.write_str("alert"),
            Role::Image => f.write_str("image"),
            Role::Icon => f.write_str("icon"),
            Role::StaticText => f.write_str("static_text"),
            Role::Heading => f.write_str("heading"),
            Role::List => f.write_str("list"),
            Role::ListItem => f.write_str("list_item"),
            Role::Table => f.write_str("table"),
        }
    }
}

/// The state flags an element can report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ElementState {
    /// Enabled.
    pub enabled: bool,
    /// Focused.
    pub focused: bool,
    /// Selected.
    pub selected: bool,
    /// Expanded.
    pub expanded: bool,
}

impl ElementState {
    /// The default state: enabled, nothing else.
    pub fn enabled() -> Self {
        Self {
            enabled: true,
            ..Self::default()
        }
    }

    /// Whether the element is disabled.
    pub fn is_disabled(&self) -> bool {
        !self.enabled
    }

    /// Whether the element has focus.
    pub fn has_focus(&self) -> bool {
        self.focused
    }
}

/// Where a property came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Source {
    /// The platform accessibility tree.
    A11y,
    /// The vision pipeline.
    Vision,
    /// Both, reconciled.
    Merged,
}

/// A set of [`Source`]s, ordered deterministically.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct SourceSet(u8);

impl SourceSet {
    /// An empty set.
    pub const EMPTY: Self = Self(0);

    /// Adds a source.
    pub fn insert(&mut self, source: Source) {
        self.0 |= Self::mask(source);
    }

    /// Whether the source is present.
    pub fn contains(&self, source: Source) -> bool {
        self.0 & Self::mask(source) != 0
    }

    /// Whether the set is empty.
    pub fn is_empty(&self) -> bool {
        self.0 == 0
    }

    /// Number of sources.
    pub fn len(&self) -> usize {
        self.0.count_ones() as usize
    }

    fn mask(source: Source) -> u8 {
        match source {
            Source::A11y => 1,
            Source::Vision => 2,
            Source::Merged => 4,
        }
    }
}

impl From<Source> for SourceSet {
    fn from(value: Source) -> Self {
        let mut set = Self::EMPTY;
        set.insert(value);
        set
    }
}

/// Per-property provenance.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Provenance {
    /// Which pipelines produced this value.
    pub source: SourceSet,
    /// Confidence in `0.0..=1.0` when built through a constructor.
    ///
    /// [`Provenance::new`] and [`Provenance::from_sources`] enforce the range
    /// for every `f32`: a finite value is clamped, and `NaN` becomes `0.0` so a
    /// missing confidence never reads as a trusted one. The field is public, so
    /// a struct literal can still hold an out-of-range value.
    pub confidence: f32,
}

impl Provenance {
    /// Creates a provenance value from one source, clamping confidence.
    ///
    /// `NaN` becomes `0.0`; `±inf` and any finite out-of-range value clamp to
    /// the nearest bound.
    pub fn new(source: Source, confidence: f32) -> Self {
        Self::from_sources(SourceSet::from(source), confidence)
    }

    /// Creates a provenance value from several sources, clamping confidence.
    ///
    /// Same range rule as [`Provenance::new`]. A property produced by both
    /// pipelines uses this form.
    pub fn from_sources(source: SourceSet, confidence: f32) -> Self {
        Self {
            source,
            confidence: clamp_confidence(confidence),
        }
    }
}

/// Clamps a confidence into `0.0..=1.0`, mapping `NaN` to `0.0`.
///
/// `f32::clamp` passes `NaN` through because both of its comparisons are false,
/// so the non-finite case is handled here.
fn clamp_confidence(confidence: f32) -> f32 {
    if confidence.is_nan() {
        0.0
    } else {
        confidence.clamp(0.0, 1.0)
    }
}

/// A UI element in the merged screen graph.
#[derive(Clone, PartialEq)]
pub struct Element {
    /// Stable element id.
    pub id: ElementId,
    /// Screen rectangle.
    pub rect: Rect,
    /// Semantic role.
    pub role: Role,
    /// Accessible label, if any. Content: never format it directly.
    pub label: Option<String>,
    /// Recognized text, if any. Content: never format it directly.
    pub text: Option<String>,
    /// State flags.
    pub state: ElementState,
    /// Confidence from the producing pipeline.
    pub confidence: f32,
    /// Where the element came from.
    pub source: SourceSet,
    /// Cross-frame stable id.
    pub stable_id: Option<StableId>,
    /// Owning application.
    pub app: AppId,
}

impl Element {
    /// Creates an element.
    pub fn new(id: ElementId, rect: Rect, role: Role, app: AppId) -> Self {
        Self {
            id,
            rect,
            role,
            label: None,
            text: None,
            state: ElementState::enabled(),
            confidence: 1.0,
            source: SourceSet::EMPTY,
            stable_id: None,
            app,
        }
    }

    /// Whether the element is directly interactive.
    pub fn is_interactive(&self) -> bool {
        self.role.is_interactive() && !self.state.is_disabled()
    }

    /// A redacted copy safe for logs and dumps.
    pub fn redacted(&self) -> RedactedElement {
        RedactedElement {
            id: self.id,
            rect: self.rect,
            role: self.role.clone(),
            label_len: self.label.as_ref().map_or(0, String::len),
            text_len: self.text.as_ref().map_or(0, String::len),
            confidence: self.confidence,
            source: self.source,
        }
    }
}

impl fmt::Debug for Element {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Element")
            .field("id", &self.id)
            .field("rect", &self.rect)
            .field("role", &self.role)
            .field("label_len", &self.label.as_ref().map_or(0, String::len))
            .field("text_len", &self.text.as_ref().map_or(0, String::len))
            .field("state", &self.state)
            .field("confidence", &self.confidence)
            .field("source", &self.source)
            .finish()
    }
}

/// A content-free view of an [`Element`].
#[derive(Debug, Clone, PartialEq)]
pub struct RedactedElement {
    /// Element id.
    pub id: ElementId,
    /// Screen rectangle.
    pub rect: Rect,
    /// Role.
    pub role: Role,
    /// Label length in bytes.
    pub label_len: usize,
    /// Text length in bytes.
    pub text_len: usize,
    /// Confidence.
    pub confidence: f32,
    /// Source set.
    pub source: SourceSet,
}

/// A layout region.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    /// Region kind.
    pub kind: RegionKind,
    /// Screen rectangle.
    pub rect: Rect,
    /// Reading-order rank.
    pub reading_order: usize,
}

/// The kind of a layout region.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RegionKind {
    /// Header.
    Header,
    /// Navigation.
    Nav,
    /// Main content.
    Main,
    /// Complementary content.
    Aside,
    /// Footer.
    Footer,
    /// Modal surface.
    Modal,
    /// Floating overlay.
    Floating,
}

/// A media element.
#[derive(Debug, Clone, PartialEq)]
pub struct Media {
    /// Media kind.
    pub kind: MediaKind,
    /// Screen rectangle.
    pub rect: Rect,
    /// Whether motion was detected.
    pub motion: bool,
}

/// The kind of a media element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaKind {
    /// Image.
    Image,
    /// Video.
    Video,
    /// Carousel.
    Carousel,
    /// Countdown timer.
    Countdown,
}

/// A transient interruption.
#[derive(Debug, Clone, PartialEq)]
pub struct Interruption {
    /// Interruption kind.
    pub kind: InterruptionKind,
    /// Screen rectangle.
    pub rect: Rect,
    /// Whether it can be dismissed.
    pub dismissible: bool,
}

/// The kind of an interruption.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InterruptionKind {
    /// Toast.
    Toast,
    /// Banner.
    Banner,
    /// Popup.
    Popup,
    /// Cookie notice.
    CookieNotice,
    /// Paywall.
    Paywall,
}

/// A reading-level band.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReadingLevel {
    /// Easy.
    Easy,
    /// Plain.
    Plain,
    /// Complex,
    Complex,
}

impl ReadingLevel {
    /// Maps a Flesch reading-ease score to a band.
    pub fn from_flesch(score: f32) -> Self {
        if score >= 70.0 {
            ReadingLevel::Easy
        } else if score >= 50.0 {
            ReadingLevel::Plain
        } else {
            ReadingLevel::Complex
        }
    }
}

/// Why an action or plan step exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rationale {
    /// The rule that produced it.
    pub rule: RuleId,
    /// Human-readable rule text. This is rule prose, never screen content.
    pub text: String,
}

impl Rationale {
    /// Creates a rationale.
    pub fn new(rule: RuleId, text: impl Into<String>) -> Self {
        Self {
            rule,
            text: text.into(),
        }
    }
}

/// An action the overlay may request. It never carries content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    /// Action kind.
    pub kind: ActionKind,
    /// Target element.
    pub target: ElementId,
}

/// The kind of action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActionKind {
    /// Activate the target.
    Click,
    /// Move focus to the target.
    Focus,
    /// Scroll the target into view.
    ScrollIntoView,
    /// Dismiss the target.
    Dismiss,
    /// Invoke the target's default action.
    Invoke,
}

/// The most words a tile label may contain.
///
/// Shared by [`Tile`] and the icon-grid label policy so the two cannot drift.
pub const MAX_LABEL_WORDS: usize = 8;

/// A tile in a simplified layout.
#[derive(Clone, PartialEq)]
pub struct Tile {
    /// Tile id.
    pub id: ElementId,
    /// Plain label, at most [`MAX_LABEL_WORDS`] words.
    pub label: String,
    /// Screen rectangle.
    pub rect: Rect,
    /// Action to perform on activation.
    pub action: Action,
}

impl fmt::Debug for Tile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tile")
            .field("id", &self.id)
            .field("label_len", &self.label.len())
            .field("rect", &self.rect)
            .field("action", &self.action)
            .finish()
    }
}

/// A layout made of tiles.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Layout {
    /// Tiles in reading order.
    pub tiles: Vec<Tile>,
    /// Reading order over element ids.
    pub reading_order: Vec<ElementId>,
}

/// A step in a decomposed task.
#[derive(Clone, PartialEq, Eq)]
pub struct Step {
    /// Step id.
    pub id: crate::id::ChunkId,
    /// Short title.
    pub title: String,
    /// Optional detail.
    pub detail: Option<String>,
    /// Whether the step is complete.
    pub done: bool,
}

impl fmt::Debug for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Step")
            .field("id", &self.id)
            .field("title_len", &self.title.len())
            .field("detail_len", &self.detail.as_ref().map_or(0, String::len))
            .field("done", &self.done)
            .finish()
    }
}

/// Text styling for a reflowed view.
#[derive(Debug, Clone, PartialEq)]
pub struct TextStyle {
    /// Font family.
    pub font_family: String,
    /// Size in points.
    pub size_pt: f32,
    /// Line height multiplier.
    pub line_height: f32,
    /// Alignment.
    pub align: TextAlign,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            font_family: "system".to_string(),
            size_pt: 18.0,
            line_height: 1.5,
            align: TextAlign::Start,
        }
    }
}

/// Text alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    /// Start of line.
    Start,
    /// Center.
    Center,
    /// Justified.
    Justify,
}

/// Highlight styling for read-aloud.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HighlightMode {
    /// No highlight.
    #[default]
    None,
    /// Word highlight.
    Word,
    /// Line highlight.
    Line,
}

/// A complete overlay plan.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OverlayPlan {
    /// Profile that produced the plan.
    pub profile: Option<ProfileId>,
    /// Simplified layout.
    pub layout: Layout,
    /// Decomposed steps.
    pub steps: Vec<Step>,
    /// Highlight mode.
    pub highlight: HighlightMode,
    /// Rationale for the plan.
    pub rationale: Vec<Rationale>,
}

/// The merged screen graph for one frame.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ScreenGraph {
    /// Elements.
    pub elements: Vec<Element>,
    /// Regions.
    pub regions: Vec<Region>,
    /// Owning application.
    pub app: Option<AppId>,
    /// Trace id for the frame that produced this graph.
    pub trace_id: Option<TraceId>,
}

impl ScreenGraph {
    /// Creates an empty graph.
    pub fn new(app: AppId) -> Self {
        Self {
            elements: Vec::new(),
            regions: Vec::new(),
            app: Some(app),
            trace_id: None,
        }
    }

    /// Finds an element by id.
    pub fn element(&self, id: ElementId) -> Option<&Element> {
        self.elements.iter().find(|e| e.id == id)
    }

    /// A redacted view of the graph.
    pub fn redacted(&self) -> Vec<RedactedElement> {
        self.elements.iter().map(Element::redacted).collect()
    }

    /// Interactive elements in reading order.
    pub fn sort_reading_order(&self) -> Vec<&Element> {
        let mut out: Vec<&Element> = self
            .elements
            .iter()
            .filter(|e| e.is_interactive())
            .collect();
        out.sort_by_key(|e| (e.rect.y, e.rect.x, e.id));
        out
    }

    /// Validates the graph.
    pub fn validate(&self) -> Result<()> {
        let mut seen = BTreeSet::new();
        for e in &self.elements {
            if !seen.insert(e.id) {
                return Err(crate::error::CurbCutError::InvalidInput {
                    field: format!("duplicate element id {}", e.id),
                });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_iou_known() {
        let a = Rect::new(0, 0, 10, 10);
        let b = Rect::new(5, 5, 10, 10);
        assert!((a.iou(b) - 25.0 / 175.0).abs() < 1e-6);
        assert!((b.iou(a) - a.iou(b)).abs() < 1e-6);
    }

    #[test]
    fn rect_self_iou_is_one_when_edges_saturate() {
        // `right()` and `bottom()` clamp to `i32::MAX`, but `area()` stays the
        // raw `width * height`. IoU must use the covered (saturated) area for
        // both operands, or a rectangle compared with itself scores below 1.0.
        for anchor in [-5, 0, 1000, i32::MAX - 10] {
            let rect = Rect::new(anchor, anchor, u32::MAX, u32::MAX);
            let score = rect.iou(rect);
            assert!(
                (score - 1.0).abs() < 1e-6,
                "self-IoU at ({anchor}, {anchor}) was {score}"
            );
            // A mixed x/y anchor exercises the two saturated edges separately.
            let mixed = Rect::new(anchor, 0, u32::MAX, u32::MAX);
            let mixed_score = mixed.iou(mixed);
            assert!(
                (mixed_score - 1.0).abs() < 1e-6,
                "mixed self-IoU at x={anchor} was {mixed_score}"
            );
        }
        // Saturation without a maximal dimension.
        let rect = Rect::new(-1_000_000, -1_000_000, 3_000_000_000, 3_000_000_000);
        let score = rect.iou(rect);
        assert!(
            (score - 1.0).abs() < 1e-6,
            "self-IoU with a dimension of 3e9 was {score}"
        );
        // An origin at i32::MAX covers no pixels after saturation; self-IoU
        // is zero, which is consistent with a zero covered area.
        let zero = Rect::new(i32::MAX, i32::MAX, 10, 10);
        assert_eq!(zero.iou(zero), 0.0);
    }

    #[test]
    fn rect_iou_unchanged_for_ordinary_rectangles() {
        // Control: where no edge saturates, effective and raw areas agree, so
        // the score must be exactly what it was before the saturated fix.
        let a = Rect::new(0, 0, 10, 10);
        let b = Rect::new(5, 5, 10, 10);
        let overlap = 25.0;
        let union = 100.0 + 100.0 - overlap;
        assert!((a.iou(b) - overlap / union).abs() < 1e-6);
        assert!((b.iou(a) - a.iou(b)).abs() < 1e-6);
        assert!((a.iou(a) - 1.0).abs() < 1e-6);
        assert_eq!(a.iou(Rect::new(20, 20, 5, 5)), 0.0);
        assert_eq!(
            a.iou(Rect::new(10, 0, 10, 10)),
            0.0,
            "edge-touching rectangles do not overlap"
        );
    }

    #[test]
    fn rect_intersection_and_union() {
        let a = Rect::new(0, 0, 10, 10);
        let b = Rect::new(5, 5, 10, 10);
        assert_eq!(a.intersection(b), Some(Rect::new(5, 5, 5, 5)));
        assert_eq!(a.union(b), Rect::new(0, 0, 15, 15));
        assert_eq!(a.intersection(Rect::new(20, 20, 1, 1)), None);
    }

    #[test]
    fn rect_edges_saturate_instead_of_overflowing() {
        let rect = Rect::new(i32::MAX - 10, i32::MAX - 10, 100, 100);
        assert_eq!(rect.right(), i32::MAX);
        assert_eq!(rect.bottom(), i32::MAX);
        assert_eq!(
            rect.intersection(rect),
            Some(Rect::new(i32::MAX - 10, i32::MAX - 10, 10, 10))
        );
    }

    #[test]
    fn a_dimension_above_i32_max_never_wraps_negative() {
        // A `u32` wider than `i32::MAX` used to cast negative, so `right()`
        // landed left of `x`. It saturates now.
        let rect = Rect::new(-5, -5, u32::MAX, u32::MAX);
        assert_eq!(rect.right(), i32::MAX);
        assert_eq!(rect.bottom(), i32::MAX);
        assert!(rect.right() >= rect.x);
        assert!(rect.bottom() >= rect.y);
        // The area is exact in `u64`.
        assert_eq!(rect.area(), u64::from(u32::MAX) * u64::from(u32::MAX));
    }

    #[test]
    fn extreme_rectangles_stay_consistent() {
        let a = Rect::new(i32::MIN, i32::MIN, u32::MAX, u32::MAX);
        let b = Rect::new(i32::MAX - 1, i32::MAX - 1, u32::MAX, u32::MAX);
        let union = a.union(b);
        assert!(union.x <= union.right());
        assert!(union.y <= union.bottom());
        assert_eq!(union.width, u32::MAX);
        assert_eq!(union.height, u32::MAX);
        let overlap = a.intersection(b).expect("the extremes overlap");
        assert!(overlap.width >= 1);
        assert!(overlap.height >= 1);
        // Two maximal rectangles have a combined area past `u64::MAX`, which
        // used to saturate the denominator and score an IoU far above one.
        let iou = a.iou(b);
        assert!((0.0..=1.0).contains(&iou), "{iou}");
        assert!(iou < 1e-10, "the overlap is a single pixel: {iou}");
        let self_iou = a.iou(a);
        assert!(
            (self_iou - 1.0).abs() < 1e-6,
            "a maximal rectangle against itself scores {self_iou}"
        );
        let identical = Rect::new(5, 5, 50, 50);
        assert!((identical.iou(identical) - 1.0).abs() < 1e-6);
        assert_eq!(
            Rect::new(0, 0, 10, 10).iou(Rect::new(20, 20, 5, 5)),
            0.0,
            "disjoint rectangles have no intersection"
        );
    }

    #[test]
    fn source_set_merged() {
        let mut set = SourceSet::from(Source::A11y);
        set.insert(Source::Vision);
        assert_eq!(set.len(), 2);
        assert!(set.contains(Source::A11y));
        assert!(set.contains(Source::Vision));
    }

    #[test]
    fn role_interactive() {
        assert!(Role::Button.is_interactive());
        assert!(!Role::StaticText.is_interactive());
        assert_eq!(Role::Unknown("widget".into()).as_str(), "widget");
    }

    #[test]
    fn element_debug_redacts_content() {
        let mut e = Element::new(
            ElementId(1),
            Rect::new(0, 0, 10, 10),
            Role::TextField,
            AppId::new("mail"),
        );
        e.label = Some("SECRET_LABEL".to_string());
        e.text = Some("SECRET_TEXT".to_string());
        let dbg = format!("{e:?}");
        assert!(!dbg.contains("SECRET_LABEL"));
        assert!(!dbg.contains("SECRET_TEXT"));
        assert!(dbg.contains("label_len"));
        assert!(dbg.contains("text_len"));
    }

    #[test]
    fn tile_debug_redacts_label() {
        let tile = Tile {
            id: ElementId(3),
            label: "SECRET_TILE_LABEL".to_string(),
            rect: Rect::new(0, 0, 20, 20),
            action: Action {
                kind: ActionKind::Click,
                target: ElementId(3),
            },
        };
        let dbg = format!("{tile:?}");
        assert!(!dbg.contains("SECRET_TILE_LABEL"));
        assert!(dbg.contains("label_len"));
        assert!(dbg.contains("rect"));
    }

    #[test]
    fn step_debug_redacts_title_and_detail() {
        let step = Step {
            id: crate::id::ChunkId(4),
            title: "SECRET_STEP_TITLE".to_string(),
            detail: Some("SECRET_STEP_DETAIL".to_string()),
            done: false,
        };
        let dbg = format!("{step:?}");
        assert!(!dbg.contains("SECRET_STEP_TITLE"));
        assert!(!dbg.contains("SECRET_STEP_DETAIL"));
        assert!(dbg.contains("title_len"));
        assert!(dbg.contains("detail_len"));
    }

    #[test]
    fn overlay_plan_debug_redacts_nested_content() {
        let plan = OverlayPlan {
            profile: Some(ProfileId::focus()),
            layout: Layout {
                tiles: vec![Tile {
                    id: ElementId(3),
                    label: "SECRET_TILE_LABEL".to_string(),
                    rect: Rect::new(0, 0, 20, 20),
                    action: Action {
                        kind: ActionKind::Click,
                        target: ElementId(3),
                    },
                }],
                reading_order: vec![ElementId(3)],
            },
            steps: vec![Step {
                id: crate::id::ChunkId(4),
                title: "SECRET_STEP_TITLE".to_string(),
                detail: Some("SECRET_STEP_DETAIL".to_string()),
                done: false,
            }],
            highlight: HighlightMode::None,
            rationale: vec![Rationale::new(
                RuleId::new("simplify"),
                "Rule prose is safe.",
            )],
        };
        let dbg = format!("{plan:?}");
        assert!(!dbg.contains("SECRET_TILE_LABEL"));
        assert!(!dbg.contains("SECRET_STEP_TITLE"));
        assert!(!dbg.contains("SECRET_STEP_DETAIL"));
        assert!(dbg.contains("Rule prose is safe."));
    }

    #[test]
    fn screengraph_redacted_has_no_content() {
        let mut g = ScreenGraph::new(AppId::new("mail"));
        let mut e = Element::new(
            ElementId(1),
            Rect::new(0, 0, 10, 10),
            Role::StaticText,
            AppId::new("mail"),
        );
        e.text = Some("SECRET_TEXT".to_string());
        g.elements.push(e);
        let redacted = format!("{:?}", g.redacted());
        assert!(!redacted.contains("SECRET_TEXT"));
    }

    #[test]
    fn graph_validate_rejects_duplicates() {
        let mut g = ScreenGraph::new(AppId::new("mail"));
        let e = Element::new(
            ElementId(1),
            Rect::new(0, 0, 1, 1),
            Role::Button,
            AppId::new("mail"),
        );
        g.elements.push(e.clone());
        g.elements.push(e);
        assert!(g.validate().is_err());
    }

    #[test]
    fn provenance_confidence_is_total() {
        // `f32::clamp` alone passes `NaN` through, so the constructor must
        // handle it. Every other input keeps the documented clamp.
        assert_eq!(Provenance::new(Source::A11y, f32::NAN).confidence, 0.0);
        assert_eq!(Provenance::new(Source::A11y, f32::INFINITY).confidence, 1.0);
        assert_eq!(
            Provenance::new(Source::A11y, f32::NEG_INFINITY).confidence,
            0.0
        );
        assert_eq!(Provenance::new(Source::A11y, 1.5).confidence, 1.0);
        assert_eq!(Provenance::new(Source::A11y, -0.5).confidence, 0.0);
        assert_eq!(Provenance::new(Source::A11y, 0.7).confidence, 0.7);
    }

    #[test]
    fn provenance_from_sources_clamps_both_sources() {
        let mut both = SourceSet::EMPTY;
        both.insert(Source::A11y);
        both.insert(Source::Vision);
        let provenance = Provenance::from_sources(both, f32::NAN);
        assert_eq!(provenance.source, both);
        assert_eq!(provenance.confidence, 0.0);
        assert_eq!(Provenance::from_sources(both, 2.5).confidence, 1.0);
    }

    #[test]
    fn an_unknown_role_never_prints_its_raw_string() {
        let raw = "CC-ROLE-SECRET-aX9";
        let role = Role::Unknown(raw.to_string());
        let debug = format!("{role:?}");
        let display = format!("{role}");
        assert_eq!(debug, "Unknown { raw_len: 18 }");
        assert_eq!(display, "<unknown>");
        assert_eq!(role.as_str(), raw, "the accessor still keeps the raw role");
        // Known roles format exactly as before.
        assert_eq!(format!("{:?}", Role::Button), "Button");
        assert_eq!(format!("{}", Role::Button), "button");
    }
}
