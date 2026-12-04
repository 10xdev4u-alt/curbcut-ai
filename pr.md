## Problem

`Progress::ratio` promises that an out-of-range `current` clamps to `1.0`, and
`docs/ONE_STEP.md:60` repeats it. `Progress::new` is public, so `current` is
caller input. At `usize::MAX` the `current + 1` overflows before the clamp:

```text
thread 'one_step::tests::progress_handles_an_index_at_usize_max' panicked at crates/curbcut-adapt/src/one_step.rs:328:14:
attempt to add with overflow
```

In release the addition wraps, so `ratio()` and `percent()` report `0.0` for an
index past the end. `step_number()` and `is_last()` break the same way.

## Fix

Use `saturating_add(1)` in `ratio`, `step_number`, and `is_last`. In-range
values are unchanged; the existing `Progress::new(5, 3)` clamp test still
passes.

## Test

`progress_handles_an_index_at_usize_max` covers the documented clamp at
`usize::MAX`, saturating `step_number`, non-overflowing `is_last`, and a
representable last step.

## Verification

- `cargo test -p curbcut-adapt`: 298 lib + 5 property tests pass.
- `cargo clippy -p curbcut-adapt --all-targets -- -D warnings`: clean.
- Full local gate set: `ALL GATES PASSED`.

Closes #325
