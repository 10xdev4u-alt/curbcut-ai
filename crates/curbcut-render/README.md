# curbcut-render

Overlay plan types, hit-testing, and rendering contracts.

## Status

The focus surfaces are implemented: `ReadingRuler` highlights one to
three text lines and `FocusLens` magnifies a region with a pointer lead
and a jitter dead zone; both are disabled under reduced motion. The
animation policy caps every animation at 150 ms, applies an essential
change instantly under reduced motion, refuses decoration, and never
allows a vestibular trigger. Large-target mode scales every target to
a 60 px minimum where it can and translates it inside the bounds. A
target the bounds cannot hold is cropped to them, and a target with a
zero edge stays below the minimum at every scale; both are reported
as `clipped`. It separates targets to 8 px where it can, and reports
a pair that is still closer on the later target as `clipped`.
Hit-testing returns the last painted target that contains a delivered
point, with half-open edges; the platform still decides whether an
event is delivered at all. See
[`../../docs/FOCUS.md`](../../docs/FOCUS.md),
[`../../docs/ANIMATION.md`](../../docs/ANIMATION.md),
[`../../docs/LARGE_TARGETS.md`](../../docs/LARGE_TARGETS.md), and
[`../../docs/HIT_TESTING.md`](../../docs/HIT_TESTING.md).

## Build and test

```bash
cargo test -p curbcut-render
cargo clippy -p curbcut-render --all-targets -- -D warnings
```

## Privacy

This crate must never log screen content, OCR text, or raw accessibility strings.
Counts and hashes only.
