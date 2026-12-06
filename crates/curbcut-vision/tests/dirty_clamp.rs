//! Every public entry point clamps its configuration.
//!
//! `docs/DIRTY_RECT.md` says configuration is clamped "on every entry point":
//! `grid_cols * grid_rows` is halved until it fits `MAX_GRID_CELLS`, and a zero
//! grid falls back to the default, "so a large dimension cannot wrap the
//! product and request a huge table". `diff` and `ReanalysisTrigger::new` clamp;
//! `cell_means` is public and took the config as given, so a caller could ask it
//! for a million cells or for none at all.

use curbcut_vision::dirty::{self, DirtyConfig, MAX_GRID_CELLS};

fn frame(width: u32, height: u32) -> Vec<u8> {
    vec![0u8; (width as usize) * (height as usize) * 4]
}

#[test]
fn cell_means_clamps_an_oversized_grid() {
    let config = DirtyConfig {
        grid_cols: 1_000,
        grid_rows: 1_000,
        ..DirtyConfig::default()
    };
    let means = dirty::cell_means(&frame(8, 8), 8, 8, &config).expect("an 8x8 frame is measurable");
    // `clamped()` halves alternately while the product is over the cap, so
    // 1,000 x 1,000 becomes 62 x 62. Pin the count: deriving it from
    // `config.clamped().cells()` would pass even if the clamp stopped halving
    // too early.
    assert_eq!(
        means.len(),
        3_844,
        "a 1,000 x 1,000 grid must clamp to 62 x 62 = 3,844 cells"
    );
    assert!(
        means.len() <= MAX_GRID_CELLS,
        "cell_means returned {} cells, more than MAX_GRID_CELLS = {MAX_GRID_CELLS}",
        means.len()
    );
}

#[test]
fn cell_means_clamps_a_zero_grid_to_the_default() {
    let config = DirtyConfig {
        grid_cols: 0,
        grid_rows: 0,
        ..DirtyConfig::default()
    };
    let means = dirty::cell_means(&frame(8, 8), 8, 8, &config).expect("an 8x8 frame is measurable");
    assert_eq!(
        means.len(),
        144,
        "a zero grid must fall back to the default 16 x 9 = 144 grid, not report no cells"
    );
}
