# Hit-testing

`crates/curbcut-render/src/hit.rs` decides which overlay target owns a point.
`CC-069`.

## Rules

1. **The topmost target wins.** `targets` is in paint order: index 0 is
   painted first, and each later entry is painted over the ones before it.
   The last painted target whose rectangle contains the point wins. There is
   no z field; the list order is the whole convention, so a caller that
   reorders the list changes which surface owns a point.
2. **Edges are half-open.** `target_at` uses `Rect::contains`: the left and top
   edges are inside, the right and bottom edges are outside. A point at exactly
   `x + width` or `y + height` is outside the target.
3. **A zero area target never hits.** A rectangle with a zero width or height
   has no interior, so it cannot own a point.
4. **The function is total.** An empty list returns `None`, and extreme
   coordinates return a value instead of panicking. `Rect::right` and
   `Rect::bottom` saturate at `i32::MAX`, so a point at exactly `i32::MAX` is
   outside a rectangle whose right or bottom edge saturated there — the
   saturated edge stays exclusive.

## API

`target_at(point, targets)` returns `Option<&FittedTarget>`. It borrows the
target list and allocates nothing.

```rust
pub fn target_at(point: Point, targets: &[FittedTarget]) -> Option<&FittedTarget>
```

## Convention

Paint order is list order. `TargetLayout::layout` keeps the input order, so a
caller passes the layout result to `target_at` unchanged and the target drawn
last is the target a click reaches first. No new ordering field was added to
`FittedTarget` or `TargetLayout`.

## Limitation

The platform decides whether an event is delivered at all. A click that the
operating system sends to the app, or a pointer position the platform does not
report to the overlay, never reaches `target_at`. This function decides only
which surface owns a point that was delivered; it does not capture, hook, or
re-route input, and it makes no claim about click-through at the OS level. On
Wayland, for example, a client cannot observe the global pointer, so there may
be no point to test at all.

The function reads ids and rectangles only; it never sees screen content and
logs nothing.

## Tests

- `cargo test -p curbcut-render hit`
- The property test samples up to eight fitted targets and eight points per
  case, and asserts the returned target is the last index containing the point,
  or `None` when no target does. The default 2,000 cases make 16,000 point
  checks; `CURBCUT_PROP_CASES` raises or lowers the case count.

See [`../crates/curbcut-render/src/hit.rs`](../crates/curbcut-render/src/hit.rs).
