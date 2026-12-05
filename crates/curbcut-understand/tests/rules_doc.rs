//! `docs/RULES.md` must not restate rule data the code does not report.
//!
//! Every rule's `version()` returns the single `RULE_SET_VERSION` constant, but
//! the document prints a version number per table row. #243 bumped the constant
//! from 1 to 2 and left the table saying 1, so a reader building a `Rationale`
//! viewer would have keyed on the wrong version while every stored rationale
//! said `v2`.
//!
//! These tests read the committed document and compare the whole table with the
//! compiled crate: id, version, and description. The parser is structural: the
//! `## Rules` section may contain exactly one table, and every line in it that
//! contains a `|` must be the header, the separator, or a data row. A second
//! table, a stray row before the header, a `### Rules` sub-heading, or a row
//! written without a leading pipe fails instead of being silently ignored.

use curbcut_understand::rule::{Rule, RULE_SET_VERSION};

const RULES_DOC: &str = include_str!("../../../docs/RULES.md");

/// The table this test reads, pinned byte for byte.
const HEADER: &str = "| Rule id | Version | What it does |";

/// One parsed row of the `## Rules` table.
#[derive(Debug, PartialEq, Eq)]
struct Row {
    id: String,
    version: u32,
    what: String,
}

/// Normalizes CRLF to LF so the comparison is about content, not checkout.
fn normalized(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// True when `line` is a Markdown separator row with exactly three columns.
///
/// Accepts the compact `|---|---|---|` form and alignment colons, so a
/// formatting-only edit is not a failure, but rejects a separator with the
/// wrong number of columns.
fn is_three_column_separator(line: &str) -> bool {
    if !line.starts_with('|') || !line.ends_with('|') {
        return false;
    }
    let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
    cells.len() == 3
        && cells.iter().all(|cell| {
            !cell.is_empty() && cell.contains('-') && cell.chars().all(|c| matches!(c, '-' | ':'))
        })
}

/// The trimmed lines of the one `## Rules` section, heading excluded.
///
/// The heading is found as a whole line, and the section ends at the next
/// level-two heading (`## `). Splitting on the bare string `## Rules` would
/// also match the `## Rules` inside `### Rules`, letting a sub-heading end the
/// section early and hide the table under it.
fn section() -> Vec<String> {
    let doc = normalized(RULES_DOC);
    let lines: Vec<&str> = doc.lines().map(str::trim).collect();

    // `## Rules` may appear exactly once, on its own heading line. Any other
    // mention, such as a `### Rules` sub-heading or prose, would let a reader
    // see a second table that this test never examined.
    let mentions: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|line| line.contains("## Rules"))
        .collect();
    assert_eq!(
        mentions,
        vec!["## Rules"],
        "docs/RULES.md must mention `## Rules` once, on its own heading line; found {mentions:?}"
    );

    let start = lines
        .iter()
        .position(|line| *line == "## Rules")
        .expect("docs/RULES.md has a `## Rules` heading")
        + 1;
    let end = lines[start..]
        .iter()
        .position(|line| line.starts_with("## "))
        .map_or(lines.len(), |offset| start + offset);
    lines[start..end]
        .iter()
        .map(|line| (*line).to_string())
        .collect()
}

/// Parses the one table under `## Rules`, failing closed on anything else.
///
/// Exactly one table may live in the section. Between the heading and the
/// header only blank lines may appear, so a paragraph or a table cannot sit
/// where nobody compares it. After the last row prose is allowed, but no line
/// may contain a `|`, because such a line is a table the reader sees and this
/// test does not read. Nothing is skipped by cell content.
fn rows() -> Vec<Row> {
    let lines = section();

    let header = lines
        .iter()
        .position(|line| line == HEADER)
        .expect("docs/RULES.md has the `| Rule id | Version | What it does |` header");
    if let Some(stray) = lines[..header].iter().find(|line| !line.is_empty()) {
        panic!("docs/RULES.md has content between `## Rules` and the table header: {stray:?}");
    }

    let separator = lines
        .get(header + 1)
        .expect("docs/RULES.md has a separator under the rules header");
    assert!(
        is_three_column_separator(separator),
        "docs/RULES.md needs a three-column separator under the rules header, found {separator:?}"
    );

    let mut rows = Vec::new();
    let mut index = header + 2;
    while let Some(line) = lines.get(index) {
        if !line.starts_with('|') {
            break;
        }
        let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
        assert_eq!(
            cells.len(),
            3,
            "docs/RULES.md table row has {} cells, expected 3: {line}",
            cells.len()
        );

        let raw_id = cells[0];
        assert!(
            raw_id.len() >= 2 && raw_id.starts_with('`') && raw_id.ends_with('`'),
            "docs/RULES.md rule id must be backticked: {raw_id:?}"
        );
        let id = raw_id.trim_matches('`').to_string();
        assert!(!id.is_empty(), "docs/RULES.md row has an empty rule id");

        let version: u32 = cells[1].parse().unwrap_or_else(|_| {
            panic!("docs/RULES.md version cell is not a number: {:?}", cells[1])
        });
        assert_eq!(
            version.to_string(),
            cells[1],
            "docs/RULES.md version cell is not a canonical decimal: {:?}",
            cells[1]
        );

        rows.push(Row {
            id,
            version,
            what: cells[2].to_string(),
        });
        index += 1;
    }

    // Any pipe left in the section is a table this test did not read: a second
    // table after a blank line, one under a `###` sub-heading, one written
    // without leading pipes, or a quoted one. All are visible to the reader.
    if let Some(stray) = lines[index..].iter().find(|line| line.contains('|')) {
        panic!("docs/RULES.md has a second table under `## Rules`, starting at {stray:?}");
    }

    assert!(
        !rows.is_empty(),
        "docs/RULES.md has no rows under its rules header"
    );
    rows
}

/// Every row, unless the table no longer covers the whole rule set.
///
/// Each test calls this so a table that lost rows fails every test, not just
/// the order test.
fn complete_table() -> Vec<Row> {
    let rows = rows();
    assert_eq!(
        rows.len(),
        Rule::ALL.len(),
        "docs/RULES.md has {} rows but the code defines {} rules",
        rows.len(),
        Rule::ALL.len()
    );
    rows
}

#[test]
fn the_table_lists_every_rule_in_the_code_order() {
    let documented: Vec<String> = complete_table().into_iter().map(|row| row.id).collect();
    let coded: Vec<String> = Rule::ALL
        .iter()
        .map(|rule| rule.name().to_string())
        .collect();
    assert_eq!(
        documented, coded,
        "docs/RULES.md must list every rule in `Rule::ALL` order"
    );
}

#[test]
fn every_documented_version_matches_rule_set_version() {
    for row in complete_table() {
        assert_eq!(
            row.version, RULE_SET_VERSION,
            "docs/RULES.md documents {} at version {}, but the code reports {}",
            row.id, row.version, RULE_SET_VERSION
        );
    }
}

#[test]
fn every_row_describes_its_rule_the_way_the_code_does() {
    for (row, rule) in complete_table().into_iter().zip(Rule::ALL) {
        assert_eq!(
            row.what,
            rule.description(),
            "docs/RULES.md describes {} as {:?}, but `Rule::description()` says {:?}",
            row.id,
            row.what,
            rule.description()
        );
    }
}

#[test]
fn the_rules_section_points_at_the_constant_instead_of_a_literal() {
    assert!(
        section()
            .iter()
            .any(|line| line.contains("The version is `RULE_SET_VERSION`.")),
        "the `## Rules` section must name the constant so the number has one source"
    );
}
