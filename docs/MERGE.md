# A11y + vision merge

`crates/curbcut-a11y/src/merge.rs` turns an accessibility tree and a set of
vision detections into one screen graph. `CC-030`.

## Rules

1. **Matching is deterministic.** Every candidate pair is scored by IoU, sorted
   by IoU descending then a11y index then vision index, and taken greedily. Two
   runs over the same input produce the same graph.
2. **A11y wins for name, role, and state.** Vision supplies text when a11y is
   silent, and a blank string counts as silent: adapters commonly report
   `Some("")` for a node with no accessible name, and dropping the detector's
   words would lose content the pipeline actually captured. Blank means no
   visible character: an empty string, whitespace, or a zero-width or
   formatting mark such as a soft hyphen on its own. A soft hyphen inside a
   word leaves the letters visible, so that word is still text. The rule is the
   same on every path — a matched pair, a vision-only node, and an a11y-only
   node — so a whitespace-only string never becomes text in the graph. When the
   two rects disagree the merged rect is the union.
3. **A disagreement is kept, not dropped.** A `MergeConflict` records both
   sides: role names, rectangles, or a content length and hash. No raw content
   is stored.
4. **Every property has provenance.** `ProvenanceMap` records which pipelines
   supplied the rect, role, label, text, and state of a merged element, and each
   property's confidence is the confidence of the pipeline that supplied that
   property, clamped to `0.0..=1.0` — a `NaN` becomes `0.0`, so a missing
   confidence never reads as a trusted one. A vision-sourced text does not
   inherit the a11y element's confidence. For a matched pair the role is the
   a11y role, so the role provenance names only a11y; a role disagreement is a
   conflict, not a second source for the value. The element's own `confidence`
   is still the higher of the two, because the element exists in both
   pipelines.
5. **Ids are unique.** A vision-only id is allocated from the ids the graph
   already holds, so it cannot duplicate an a11y id or another vision-only id.
   The k-th unmatched detection takes the k-th free id at or after the start,
   so input order is preserved. The core validator rejects a graph with a
   duplicate id.

## Matching

A pair is a candidate when:

- `IoU >= MergeConfig::min_iou` (default `0.3`), and
- `role_compatibility` is not `Different`.

`role_compatibility` returns `Same` for equal roles, `Compatible` for two roles
in the same family (interactive, text, container, visual) or for an unknown
role, and `Different` otherwise. A `Button` and a `Link` are compatible; a
`Button` and a `StaticText` are not.

`MergeEngine::merge` takes the candidates in order and accepts a pair only when
neither side is already used, so each a11y element and each detection appears in
at most one merged element.

## Merging

For an accepted pair:

| Property | Rule | Conflict |
| --- | --- | --- |
| `rect` | a11y rect when IoU ≥ `rect_conflict_iou` (0.5), else the union | when IoU < 0.5 |
| `role` | the a11y role; provenance names only a11y | when both roles are known and differ |
| `label` | the a11y label, if any | never |
| `text` | the a11y text when it has a visible character, else the vision text; blank is absent | when both have visible text and differ |
| `state` | the a11y state | never |

The merged confidence is the higher of the two. `source` is `A11y | Vision`.

Unmatched a11y elements become **semantic-only** nodes (`is_semantic_only`):
invisible but focusable, with a11y provenance on every property. Unmatched
vision detections become **vision-only** nodes (`is_vision_only`) with ids from
`MergeConfig::vision_id_start` (default `1_000_000_000`) in input order, taking
the first free id at or after that value. An id already in the graph — an a11y
element's, or an earlier vision-only element's — is skipped, and the search
wraps at the top of the id space, so merged ids are unique even when the start
overlaps the a11y tree or sits at `u64::MAX`.

## API

- `MergeConfig::new(min_iou, rect_conflict_iou, vision_id_start)` and
  accessors; `Default` uses the constants above. Each threshold is clamped to
  `0.0..=1.0`, and a `NaN` falls back to its own default (`0.3` for `min_iou`,
  `0.5` for `rect_conflict_iou`), because every ordering comparison with `NaN`
  is false: a `NaN` floor would accept any positive overlap, and a `NaN`
  agreement point would always take the union rect.
- `MergeEngine::new(config)`, `config()`, and
  `merge(app, a11y, vision) -> MergeReport`.
- `MergeReport::{elements, matched, a11y_only, vision_only, conflicts, len,
  is_empty}`.
- `MergedElement::{element, provenance, conflicts, has_conflicts, is_matched,
  is_semantic_only, is_vision_only}`.
- `ProvenanceMap { rect, role, label, text, state }`.
- `MergeConflict::{property, a11y, vision, describe}` and
  `ConflictValue::{Role, Rect, Content { len, hash }, State, Absent}`.

## Conflicts

`MergeConflict::describe` renders a content-free sentence such as
`role: a11y=button, vision=link` or `text: a11y=4 bytes (hash 903121), vision=8
bytes (hash 1204455)`. A content conflict therefore keeps both values' shape
without keeping the values, so the provenance panel can show it and a log can
carry it.

## Privacy

`VisionDetection` redacts its text in `Debug`, and `Element` already redacts
label and text. The merge stores no pixels, no raw detections, and no conflict
text. The workspace canary scan covers this crate.
