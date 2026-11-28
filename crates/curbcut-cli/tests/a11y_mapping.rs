//! The accessibility documents are generated from the mapping data.
//!
//! `docs/A11Y_MAPPING.md`, `docs/VPAT.md`, and `docs/LIMITATIONS.md` are
//! written by `scripts/render_a11y_mapping.py`, which parses the same `WCAG`,
//! `COGA`, and `LIMITATIONS` constants this crate renders. These tests fail
//! when a published document no longer matches the Rust data, and when a row's
//! test link points at a test that does not exist.

use std::collections::BTreeSet;
use std::path::Path;

use curbcut_cli::vpat::{
    render_coga_table, render_limitations, render_vpat_table, render_wcag_table, slug,
    split_target, Status, TestKind, COGA, LIMITATIONS, WCAG,
};

const MAPPING_DOC: &str = include_str!("../../../docs/A11Y_MAPPING.md");
const VPAT_DOC: &str = include_str!("../../../docs/VPAT.md");
const LIMITATIONS_DOC: &str = include_str!("../../../docs/LIMITATIONS.md");
const AUDIT_DOC: &str = include_str!("../../../docs/A11Y_AUDIT.md");

/// The repository root, from this crate's manifest directory.
fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .to_path_buf()
}

/// Normalizes CRLF to LF.
///
/// `.gitattributes` pins the checkout to LF, but `include_str!` embeds whatever
/// bytes are on disk, and the renderers emit LF. Normalizing here keeps the
/// comparison about content rather than about the checkout's line endings.
fn normalized(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// The GitHub-style anchors of every heading in a document.
fn anchors(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter(|line| line.starts_with('#'))
        .map(|line| slug(line.trim_start_matches('#').trim()))
        .collect()
}

/// The GitHub-style anchors of the manual-procedure headings.
fn manual_anchors(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter(|line| line.starts_with("### "))
        .map(|line| slug(line.trim_start_matches('#').trim()))
        .collect()
}

/// Resolves one row's test target against the repository.
///
/// A target is a repository-relative path with a `#fragment`. For a Markdown
/// file the fragment must be the anchor of a heading. For a Rust file the path
/// must be under `crates/` (so `cargo test --workspace` compiles and runs it)
/// and the fragment must name a `#[test] fn <fragment>(`. A mention in a
/// comment, string, or non-test helper does not resolve.
fn resolve(test: &str) -> Result<(), String> {
    let (path, fragment) = split_target(test);
    let fragment = fragment.ok_or_else(|| format!("{test}: no #fragment"))?;
    let full = root().join(path);
    let text = std::fs::read_to_string(&full)
        .map_err(|error| format!("{test}: {}: {error}", full.display()))?;
    resolve_source(test, path, fragment, &text)
}

/// Resolves a target against in-memory source text.
///
/// Split out from [`resolve`] so the rule can be exercised without writing a
/// fixture to disk; `resolve` is the only caller that reads the repository.
fn resolve_source(test: &str, path: &str, fragment: &str, text: &str) -> Result<(), String> {
    if path.ends_with(".md") {
        if anchors(text).contains(fragment) {
            Ok(())
        } else {
            Err(format!("{test}: no heading with anchor {fragment}"))
        }
    } else if !path.starts_with("crates/") {
        Err(format!("{test}: {path} is not under crates/"))
    } else if declares_test(text, fragment) {
        Ok(())
    } else {
        Err(format!(
            "{test}: {path} does not declare `#[test] fn {fragment}(`"
        ))
    }
}

/// Whether `text` declares `#[test] fn <fragment>(`.
///
/// Comments and string/char literals are blanked before scanning, so a mention
/// in either cannot satisfy the rule. Between the `#[test]` attribute and the
/// function name only whitespace, other attributes, visibility, and
/// `async`/`unsafe`/`const`/`extern` modifiers are allowed. A `#[test]`
/// attached to a different function does not count.
fn declares_test(text: &str, fragment: &str) -> bool {
    let clean = blank_non_code(text.as_bytes());
    let bytes = clean.as_slice();
    let name = fragment.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'#' && bytes[i + 1] == b'[' {
            if let Some(end) = matching(bytes, i + 1, b'[', b']') {
                if trim_ascii(&bytes[i + 2..end]) == b"test" {
                    let pos = skip_between(bytes, end + 1);
                    if is_test_fn(bytes, pos, name) {
                        return true;
                    }
                }
                i = end + 1;
                continue;
            }
        }
        i += 1;
    }
    false
}

/// Replaces comments and string/char literal contents with spaces, keeping
/// newlines and byte offsets so the scanners below still see real code.
fn blank_non_code(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                out.push(b' ');
                i += 1;
            }
        } else if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            out.extend_from_slice(b"  ");
            i += 2;
            while i < bytes.len()
                && !(bytes[i] == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/')
            {
                out.push(if bytes[i] == b'\n' { b'\n' } else { b' ' });
                i += 1;
            }
            if i < bytes.len() {
                out.extend_from_slice(b"  ");
                i += 2;
            }
        } else if bytes[i] == b'"' || is_char_literal(bytes, i) {
            let quote = bytes[i];
            // Blank one byte and let the loop below find the real closer.
            // Blanking all three bytes of `'a'` here would make the loop hunt
            // for a second closer and swallow every test that follows.
            out.push(b' ');
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    out.push(b' ');
                    if i + 1 < bytes.len() {
                        out.push(if bytes[i + 1] == b'\n' { b'\n' } else { b' ' });
                        i += 2;
                    } else {
                        i += 1;
                    }
                    continue;
                }
                if bytes[i] == quote {
                    out.push(b' ');
                    i += 1;
                    break;
                }
                out.push(if bytes[i] == b'\n' { b'\n' } else { b' ' });
                i += 1;
            }
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    out
}

/// `'` starts a char literal only when a closing `'` follows within four bytes.
/// Lifetimes such as `'a` are left alone so they cannot swallow a later test.
fn is_char_literal(bytes: &[u8], pos: usize) -> bool {
    if bytes[pos] != b'\'' {
        return false;
    }
    if pos + 2 < bytes.len() && bytes[pos + 2] == b'\'' {
        return true;
    }
    pos + 3 < bytes.len() && bytes[pos + 1] == b'\\' && bytes[pos + 3] == b'\''
}

/// Byte index of the closer matching the opener at `open`.
fn matching(bytes: &[u8], open: usize, opener: u8, closer: u8) -> Option<usize> {
    let mut depth = 0usize;
    for (offset, byte) in bytes[open..].iter().enumerate() {
        if *byte == opener {
            depth += 1;
        } else if *byte == closer {
            depth -= 1;
            if depth == 0 {
                return Some(open + offset);
            }
        }
    }
    None
}

fn trim_ascii(mut bytes: &[u8]) -> &[u8] {
    while bytes.first().is_some_and(u8::is_ascii_whitespace) {
        bytes = &bytes[1..];
    }
    while bytes.last().is_some_and(u8::is_ascii_whitespace) {
        bytes = &bytes[..bytes.len() - 1];
    }
    bytes
}

fn is_ident_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn starts_with_word(bytes: &[u8], pos: usize, word: &[u8]) -> bool {
    bytes[pos..].starts_with(word)
        && (pos + word.len() == bytes.len() || !is_ident_byte(bytes[pos + word.len()]))
}

/// Skips the tokens allowed between `#[test]` and the function name.
fn skip_between(bytes: &[u8], mut pos: usize) -> usize {
    loop {
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos + 1 < bytes.len() && bytes[pos] == b'#' && bytes[pos + 1] == b'[' {
            if let Some(end) = matching(bytes, pos + 1, b'[', b']') {
                pos = end + 1;
                continue;
            }
        }
        if starts_with_word(bytes, pos, b"pub") {
            pos += 3;
            while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
                pos += 1;
            }
            if pos < bytes.len() && bytes[pos] == b'(' {
                if let Some(end) = matching(bytes, pos, b'(', b')') {
                    pos = end + 1;
                }
            }
            continue;
        }
        let mut advanced = false;
        for modifier in [&b"async"[..], b"unsafe", b"const", b"extern"] {
            if starts_with_word(bytes, pos, modifier) {
                pos += modifier.len();
                advanced = true;
                break;
            }
        }
        if advanced {
            continue;
        }
        return pos;
    }
}

/// Whether a function named `name` starts at `pos`.
fn is_test_fn(bytes: &[u8], pos: usize, name: &[u8]) -> bool {
    if !starts_with_word(bytes, pos, b"fn") {
        return false;
    }
    let mut cursor = pos + 2;
    if cursor >= bytes.len() || !bytes[cursor].is_ascii_whitespace() {
        return false;
    }
    while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
        cursor += 1;
    }
    if !bytes[cursor..].starts_with(name) {
        return false;
    }
    cursor += name.len();
    if cursor < bytes.len() && is_ident_byte(bytes[cursor]) {
        return false;
    }
    while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
        cursor += 1;
    }
    cursor < bytes.len() && bytes[cursor] == b'('
}

/// Criterion ids with a recorded `pass` in the audit results table.
///
/// Only rows between the results-table header and the next `## ` heading count.
/// The protocol says `fail` and `blocked` never raise a row to `Supports`, so
/// those results must not license a claim either.
fn recorded_audit_results(text: &str) -> BTreeSet<String> {
    let mut in_table = false;
    let mut results = BTreeSet::new();
    for line in text.lines() {
        if line.starts_with("## ") {
            in_table = false;
        }
        if line.starts_with("| Criterion | Result |") {
            in_table = true;
            continue;
        }
        if !in_table || !line.starts_with('|') {
            continue;
        }
        let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
        if cells.len() < 2 || cells[0] == "Criterion" || cells[0].starts_with('-') {
            continue;
        }
        if cells[1].eq_ignore_ascii_case("pass") {
            results.insert(
                cells[0]
                    .split_whitespace()
                    .next()
                    .unwrap_or(cells[0])
                    .to_string(),
            );
        }
    }
    results
}

/// The fragments the manual WCAG rows point at.
fn manual_fragments() -> BTreeSet<String> {
    WCAG.iter()
        .filter(|row| row.kind == TestKind::Manual)
        .filter_map(|row| split_target(row.test).1)
        .map(str::to_string)
        .collect()
}

/// A `.rs#fragment` target must name a real `#[test] fn`, not merely contain
/// the fragment as text. These tests exercise [`resolve_source`] in memory so
/// the rule is checked without writing fixtures into the repository.
#[test]
fn a_rust_fragment_in_only_a_comment_is_rejected() {
    let source = "// fn fake_test() {}\nfn helper() {}\n";
    assert!(
        resolve_source(
            "crates/curbcut-cli/tests/example.rs#fake_test",
            "crates/curbcut-cli/tests/example.rs",
            "fake_test",
            source,
        )
        .is_err(),
        "a fragment that only appears in a comment must not resolve"
    );
}

#[test]
fn a_char_literal_before_a_real_test_does_not_hide_it() {
    // A simple char literal must not swallow the rest of the file while
    // comments/strings are blanked; the Python resolver follows the same rule.
    for source in [
        "'a'\n#[test]\nfn real_test() {}\n",
        "'\\n'\n#[cfg(test)]\n#[test]\nfn real_test() {}\n",
        "fn prior() { let c = 'x'; }\n#[test]\nfn real_test() {}\n",
    ] {
        assert!(
            resolve_source(
                "crates/curbcut-cli/tests/example.rs#real_test",
                "crates/curbcut-cli/tests/example.rs",
                "real_test",
                source,
            )
            .is_ok(),
            "a real #[test] after a char literal must resolve: {source:?}"
        );
    }
}

#[test]
fn a_rust_fragment_in_only_a_helper_is_rejected() {
    let source = "fn helper() { let fake_test = 1; let _ = fake_test; }\n";
    assert!(
        resolve_source(
            "crates/curbcut-cli/tests/example.rs#fake_test",
            "crates/curbcut-cli/tests/example.rs",
            "fake_test",
            source,
        )
        .is_err(),
        "a fragment that only appears in a non-test helper must not resolve"
    );
}

#[test]
fn a_rust_target_outside_crates_is_rejected() {
    let source = "#[test]\nfn real_test() {}\n";
    assert!(
        resolve_source(
            "scripts/example.rs#real_test",
            "scripts/example.rs",
            "real_test",
            source
        )
        .is_err(),
        "a test outside crates/ is not run by cargo test --workspace"
    );
}

#[test]
fn a_test_attribute_on_another_function_does_not_count() {
    let source = "#[test]\nfn other_test() {}\n\nfn fake_test() {}\n";
    assert!(
        resolve_source(
            "crates/curbcut-cli/tests/example.rs#fake_test",
            "crates/curbcut-cli/tests/example.rs",
            "fake_test",
            source,
        )
        .is_err(),
        "a #[test] attached to a different function must not resolve the target"
    );
}

#[test]
fn a_real_test_function_is_accepted() {
    let source = "#[test]\nfn real_test() {}\n";
    assert!(
        resolve_source(
            "crates/curbcut-cli/tests/example.rs#real_test",
            "crates/curbcut-cli/tests/example.rs",
            "real_test",
            source,
        )
        .is_ok(),
        "a real #[test] fn under crates/ must resolve"
    );
}

#[test]
fn other_attributes_between_test_and_fn_are_allowed() {
    let source = "#[cfg(test)]\n#[test]\n#[ignore]\npub fn real_test() {}\n";
    assert!(
        resolve_source(
            "crates/curbcut-cli/tests/example.rs#real_test",
            "crates/curbcut-cli/tests/example.rs",
            "real_test",
            source,
        )
        .is_ok(),
        "attributes and visibility between #[test] and the fn must be allowed"
    );
}

#[test]
fn markdown_fragment_behavior_is_unchanged() {
    let doc = "# Real heading\n\n## Another heading\n";
    assert!(
        resolve_source(
            "docs/example.md#real-heading",
            "docs/example.md",
            "real-heading",
            doc
        )
        .is_ok(),
        "a Markdown fragment is still a heading anchor"
    );
    assert!(
        resolve_source("docs/example.md#missing", "docs/example.md", "missing", doc).is_err(),
        "a missing Markdown anchor must still fail"
    );
}

#[test]
fn every_wcag_row_target_resolves() {
    for row in WCAG {
        resolve(row.test).unwrap_or_else(|detail| panic!("{}: {detail}", row.criterion));
    }
}

#[test]
fn every_coga_row_target_resolves() {
    for row in COGA {
        resolve(row.test).unwrap_or_else(|detail| panic!("{}: {detail}", row.objective));
    }
}

#[test]
fn the_mapping_doc_matches_the_rust_tables() {
    let wcag = render_wcag_table();
    let coga = render_coga_table();
    let doc = normalized(MAPPING_DOC);
    assert!(doc.contains(&wcag), "the WCAG table is stale");
    assert!(doc.contains(&coga), "the COGA table is stale");
}

#[test]
fn the_vpat_doc_matches_the_rust_table() {
    let table = render_vpat_table();
    let doc = normalized(VPAT_DOC);
    assert!(doc.contains(&table), "the VPAT table is stale");
    assert!(doc.contains("DRAFT"), "the VPAT draft banner is missing");
    assert!(
        doc.contains("Human review"),
        "the review checklist is missing"
    );
}

#[test]
fn the_limitations_doc_matches_the_rust_list() {
    let list = render_limitations();
    assert_eq!(
        list.lines().count(),
        LIMITATIONS.len(),
        "the rendered list lost an item"
    );
    assert!(
        normalized(LIMITATIONS_DOC).contains(&list),
        "the limitations list is stale"
    );
}

#[test]
fn manual_rows_point_at_the_audit_doc() {
    assert!(!manual_fragments().is_empty(), "no manual rows were found");
    for row in WCAG {
        let (path, _) = split_target(row.test);
        if row.kind == TestKind::Manual {
            assert_eq!(path, "docs/A11Y_AUDIT.md", "{}", row.criterion);
        } else {
            assert!(path.ends_with(".rs"), "{}: {}", row.criterion, path);
        }
    }
}

#[test]
fn the_audit_doc_has_exactly_the_manual_headings() {
    let expected = manual_fragments();
    let actual = manual_anchors(AUDIT_DOC);
    assert_eq!(
        actual, expected,
        "the audit protocol and the manual mapping rows disagree"
    );
}

#[test]
fn the_audit_doc_records_how_to_run_and_the_scope() {
    assert!(
        AUDIT_DOC.contains("## How to run"),
        "the procedure is missing"
    );
    assert!(AUDIT_DOC.contains("## Scope"), "the scope is missing");
    assert!(
        AUDIT_DOC.contains("## Platforms"),
        "the platforms are missing"
    );
}

#[test]
fn no_vpat_remark_claims_a_manual_test_was_verified() {
    let table = render_vpat_table();
    assert!(
        !table.contains("Verified by manual test"),
        "the VPAT still claims a manual procedure was executed"
    );
    assert!(
        !VPAT_DOC.contains("Verified by manual test"),
        "the generated VPAT.md still claims a manual procedure was executed"
    );
    for row in WCAG.iter().filter(|row| row.kind == TestKind::Manual) {
        assert!(
            table.contains(&format!(
                "Manual procedure only — no result recorded: {}",
                row.test
            )),
            "{}: the VPAT does not say the manual result is missing",
            row.criterion
        );
    }
}

#[test]
fn a_manual_claim_requires_a_recorded_audit_result() {
    let recorded = recorded_audit_results(AUDIT_DOC);
    let unbacked: Vec<&str> = WCAG
        .iter()
        .filter(|row| row.kind == TestKind::Manual)
        .filter(|row| matches!(row.status, Status::Supports | Status::Partial))
        .filter(|row| !recorded.contains(row.id()))
        .map(|row| row.criterion)
        .collect();
    assert!(
        unbacked.is_empty(),
        "manual rows claimed without an audit result: {unbacked:?}"
    );
}
