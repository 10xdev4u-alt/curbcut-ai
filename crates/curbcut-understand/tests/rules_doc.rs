//! `docs/RULES.md` must not restate rule data the code does not report.
//!
//! Every rule's `version()` returns the rule set version, but the document
//! prints a version number per table row. #243 bumped the constant from 1 to 2
//! and left the table saying 1, so a reader building a `Rationale` viewer would
//! key on the wrong version while every stored rationale said `v2`.
//!
//! These tests read the committed document and compare the whole table with the
//! compiled crate: id, version, and description.
//!
//! # The page is a restricted Markdown subset
//!
//! A hand-rolled renderer that tries to follow CommonMark keeps growing false
//! passes: HTML blocks, fence lengths, Setext paragraphs, escaped pipes, entity
//! spellings. This guard does not emulate a renderer. It pins the page to a
//! small subset and rejects anything else with a message that names the rule, so
//! the guard is small enough to audit and true to what it claims:
//!
//! - headings are ATX, at column zero, with exactly one space after the marker
//!   run (`## Rules`); a closing sequence is decoration (`## Rules ##`), and a
//!   bare `##` is an empty level-two heading that ends the section. A line
//!   whose content starts with `#` must be such a heading, at column zero or
//!   after blockquote and list markers, so `#360 is closed` and `#######` are
//!   rejected rather than guessed at;
//! - code appears only in fenced blocks, opened at column zero by a run of
//!   three or more backticks or tildes. A closer may be indented up to three
//!   spaces, must use the same marker, must be at least as long as the opener,
//!   and may carry only whitespace after it. Inside a fence any text is
//!   allowed, including `<`, `|`, `---`, and `&...;`;
//! - CR, CRLF, and LF are all line breaks, as they are to a renderer, so a
//!   checkout cannot hide a line from this guard that a reader would see;
//! - outside a fence the page has no indentation and no raw HTML or autolink:
//!   a `<` followed by a letter, `/`, `!`, or `?` begins one, so no HTML
//!   block, inline tag, comment, `<table>`, `<script>`, or `<https://…>` can
//!   appear anywhere in a paragraph. A `<` followed by a space is plain text,
//!   and a `<` inside an inline code span is literal, since a renderer reads no
//!   tag there (`Option<bool>` is readable, even when the span wraps across a
//!   line). Outside a fence the page has no tab, because a tab's effective
//!   indentation depends on the container a renderer has stripped, and it can
//!   turn a paragraph into indented code or the reverse. A list marker may pad
//!   its content with at most four spaces; more padding is an indented code
//!   block, which the page does not allow;
//! - a bullet or a one-to-nine-digit ordered marker starts a list item. Every
//!   number starts an item when no paragraph is open, when the line enters or
//!   leaves a blockquote, when a marker was already stripped on the line, or
//!   inside an open list; only `1.` may interrupt a plain paragraph in the
//!   container that is already open, so `2.` there is paragraph text. A marker
//!   with no content of its own (`-`, `2.`) is rejected;
//! - a code span may wrap across the lines of one paragraph, including a list
//!   item's or a blockquote's continuation lines, but not across a blank line,
//!   an ATX heading, a fence, a table row, a Setext line, a new list item, a
//!   container the paragraph does not reach, or an HTML block. Blockquote and
//!   list markers are stripped before a line is classified, so the same
//!   boundaries hold inside a `>` or a list item. A markerless line joins the
//!   open paragraph, exactly as a renderer joins `> a` with a following `b`,
//!   and so does a line whose explicit containers are a prefix of the
//!   paragraph's. Container order counts: `- > a` then `> b` is two blocks,
//!   because the list comes before the quote in the first, while `> - > a`
//!   then `> b` is one paragraph. A line with more leading blockquotes than
//!   the open paragraph is never a continuation;
//! - outside a fence the page has no Markdown link or image syntax: `](` opens
//!   a destination and `]:` opens a link reference definition, either of which
//!   can hide text from a reader. Both are exempt inside an inline code span;
//! - outside a fence the page also has no Setext heading or thematic break
//!   (an unspaced run of `-` or `=` underlines the paragraph above; three or
//!   more `-`, `*`, or `_` make a break, which may be spaced). A marker run is
//!   read as a break, never as a stack of list items. There is no HTML
//!   character reference, and exactly one table: the one under `## Rules`. A
//!   pipe outside a fence is therefore allowed only in that table;
//! - the table may sit anywhere under `## Rules`, but its header appears
//!   exactly once in the page, followed by the pinned separator and one row per
//!   rule. The table ends at a blank line, a heading, a fence, a blockquote, or
//!   a list item, as it does for a renderer, so a plain line directly after the
//!   last row is a one-cell continuation row; a code span cannot cross it, and
//!   the guard rejects it rather than reading it as prose. A line that is
//!   rejected earlier as a tab, an indent, an empty item, or a marker run never
//!   reaches this check, so the diagnostic names the rule that line breaks.
//!
//! A construct the guard cannot read with certainty is rejected, not guessed
//! at. That is why the page is not free-form Markdown: a legitimate edit has to
//! use the restricted form, and the failure message says which rule it broke.
//!
//! The document is read at runtime, not with `include_str!`: a guard on a
//! committed file is only meaningful if it reads the bytes on disk, and cargo
//! fingerprints can lag a file that changed inside one second.

use std::fs;

use curbcut_understand::rule::Rule;

const RULES_DOC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/RULES.md");

/// The table this test reads, pinned byte for byte.
const HEADER: &str = "| Rule id | Version | What it does |";
const SEPARATOR: &str = "| --- | --- | --- |";

/// The sentence that points the reader at the one source of the number.
const VERSION_SENTENCE: &str = "The version is `RULE_SET_VERSION`.";

/// One parsed row of the `## Rules` table.
#[derive(Debug, PartialEq, Eq)]
struct Row {
    id: String,
    version: u32,
    what: String,
}

/// One source line and whether it is inside a fenced code block.
struct Line {
    raw: String,
    in_fence: bool,
}

/// A fence being scanned: the marker character and the run length that opened
/// it.
#[derive(Clone, Copy)]
struct Fence {
    marker: char,
    length: usize,
}

/// One ATX heading: the line it is on, its level, and its text.
struct Heading {
    line: usize,
    level: usize,
    text: String,
}

/// Reads the committed document, normalizes line endings, and enforces the
/// subset before any test sees it.
///
/// A renderer treats CR, CRLF, and LF as the same line break. Normalizing all
/// three means a lone CR cannot make one line here that a renderer reads as
/// two, which would let a pipe table or a fence closer hide behind it.
fn load() -> Vec<Line> {
    let text = fs::read_to_string(RULES_DOC).unwrap_or_else(|error| {
        panic!("RULES_DOC_REJECT(unreadable): cannot read {RULES_DOC}: {error}")
    });
    let lines = scan(&text.replace("\r\n", "\n").replace('\r', "\n"));
    check_subset(&lines);
    lines
}

fn is_blank(line: &str) -> bool {
    line.trim().is_empty()
}

/// Drops an ATX closing sequence, which is decoration, not heading text.
///
/// `## Rules ##` reads as "Rules"; `## Rules#` reads as "Rules#", because a
/// closing sequence needs whitespace before it.
fn without_closing_sequence(text: &str) -> &str {
    let without = text.trim_end_matches('#');
    if without.len() == text.len() {
        return text;
    }
    if without.is_empty() || without.ends_with([' ', '\t']) {
        without.trim_end()
    } else {
        text
    }
}

/// An ATX heading at column zero: level and text, or `None` when the line is
/// not a heading.
///
/// Exactly one space separates the marker run from the text. A second space, a
/// tab, or a missing space is rejected rather than guessed at, so the contract
/// above and the code agree.
fn atx_heading(line: &str) -> Option<(usize, &str)> {
    let level = line
        .chars()
        .take_while(|character| *character == '#')
        .count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let after = &line[level..];
    let text = if after.is_empty() {
        ""
    } else {
        let text = after.strip_prefix(' ')?;
        if text.starts_with([' ', '\t']) {
            return None;
        }
        text
    };
    Some((level, without_closing_sequence(text.trim_end())))
}

/// An opener: three or more backticks or tildes at column zero.
///
/// A backtick fence's info string cannot contain a backtick, so a line of
/// inline code is not a fence.
fn fence_open(line: &str) -> Option<Fence> {
    let marker = line.chars().next()?;
    if marker != '`' && marker != '~' {
        return None;
    }
    let length = line
        .chars()
        .take_while(|character| *character == marker)
        .count();
    if length < 3 {
        return None;
    }
    if marker == '`' && line[length..].contains('`') {
        return None;
    }
    Some(Fence { marker, length })
}

/// A closer: the same marker, at least as long as the opener, indented at most
/// three spaces, with only whitespace after the run.
fn fence_closes(line: &str, open: Fence) -> bool {
    let trimmed = line.trim_start_matches(' ');
    if line.len() - trimmed.len() > 3 {
        return false;
    }
    let length = trimmed
        .chars()
        .take_while(|character| *character == open.marker)
        .count();
    length >= open.length && trimmed[length..].trim().is_empty()
}

/// Marks each line as inside or outside a fenced code block.
fn scan(doc: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut fence: Option<Fence> = None;

    for raw in doc.lines() {
        if let Some(open) = fence {
            lines.push(Line {
                raw: raw.to_string(),
                in_fence: true,
            });
            if fence_closes(raw, open) {
                fence = None;
            }
            continue;
        }
        if let Some(open) = fence_open(raw) {
            fence = Some(open);
            lines.push(Line {
                raw: raw.to_string(),
                in_fence: true,
            });
            continue;
        }
        lines.push(Line {
            raw: raw.to_string(),
            in_fence: false,
        });
    }

    lines
}

/// True when the line is a Setext underline or a thematic break.
///
/// The page uses neither, and a parser that guesses between them gets the
/// section bounds wrong, so both are rejected:
///
/// - a Setext underline is one or more `-` or `=` with no spaces between them,
///   so `-` and `--` underline the paragraph above just as `---` does;
/// - a thematic break is three or more `-`, `*`, or `_`, which may be spaced.
fn is_setext_or_break(raw: &str) -> bool {
    let text = raw.trim();
    let unspaced: String = text
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    let mut markers = unspaced.chars();
    let first = match markers.next() {
        Some(first) if matches!(first, '-' | '=' | '*' | '_') => first,
        _ => return false,
    };
    if !markers.all(|character| character == first) {
        return false;
    }
    let count = unspaced.chars().count();
    match first {
        // A Setext underline must be unspaced, and one marker is enough. A
        // spaced run of `=` is neither an underline nor a break, because `=`
        // is not a break character, so it is plain text.
        '=' => text == unspaced,
        // A dash both underlines unspaced and breaks at three or more, spaced
        // or not.
        '-' => text == unspaced || count >= 3,
        // Thematic break: three markers are always required.
        _ => count >= 3,
    }
}

/// True when the byte at `index` is preceded by an odd number of backslashes,
/// so a renderer reads it as escaped punctuation rather than as markup.
///
/// Two backslashes are one literal backslash followed by an unescaped
/// delimiter, so only an odd run escapes.
fn escaped_at(bytes: &[u8], index: usize) -> bool {
    let mut backslashes = 0;
    let mut cursor = index;
    while cursor > 0 && bytes[cursor - 1] == b'\\' {
        backslashes += 1;
        cursor -= 1;
    }
    backslashes % 2 == 1
}

/// The byte ranges of inline code spans, whose text is literal.
///
/// A code span opens and closes with runs of the same number of backticks and
/// may contain `<`, so a renderer does not read a tag inside one. A backtick
/// escaped by an odd number of backslashes (`\``) cannot open a span. Escape
/// applies only to the opener: inside a span a backslash is literal content, so
/// any run of the same length closes it, escaped or not. An unmatched backtick
/// run is literal text and closes nothing.
fn code_spans(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut spans = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'`' {
            index += 1;
            continue;
        }
        if escaped_at(bytes, index) {
            index += 1;
            continue;
        }
        let open = index;
        while index < bytes.len() && bytes[index] == b'`' {
            index += 1;
        }
        let length = index - open;
        let mut cursor = index;
        while cursor < bytes.len() {
            if bytes[cursor] != b'`' {
                cursor += 1;
                continue;
            }
            let close = cursor;
            while cursor < bytes.len() && bytes[cursor] == b'`' {
                cursor += 1;
            }
            if cursor - close == length {
                spans.push((open, cursor));
                index = cursor;
                break;
            }
        }
    }
    spans
}

/// True when a byte index falls inside one of the literal code spans.
fn in_span(spans: &[(usize, usize)], index: usize) -> bool {
    spans
        .iter()
        .any(|(start, end)| (*start..*end).contains(&index))
}

/// The byte column of a `<` that begins raw HTML or an autolink, as a
/// renderer reads it.
///
/// A `<` followed by a letter, `/`, `!`, or `?` opens a tag (`<table>`,
/// `</div>`, `<!--`, `<!DOCTYPE`, `<?php`) or an autolink (`<https://…>`), so
/// it can render a table, hide text, or turn prose into a link. Any other `<`
/// is plain text, so prose may say `a < b`, and a `<` in an inline code span is
/// literal, so `Option<bool>` stays readable.
fn raw_html_start(text: &str) -> Option<usize> {
    let spans = code_spans(text);
    let bytes = text.as_bytes();
    let mut index = 0;
    while index + 1 < bytes.len() {
        if bytes[index] == b'<'
            && !in_span(&spans, index)
            && (bytes[index + 1].is_ascii_alphabetic()
                || matches!(bytes[index + 1], b'/' | b'!' | b'?'))
        {
            return Some(index);
        }
        index += 1;
    }
    None
}

/// The byte column where Markdown link or image syntax begins, if any.
///
/// `](` opens a destination and `]:` opens a link reference definition. Either
/// can hide text from a reader: a definition renders nothing, and an inline
/// link or image renders only its label. The page therefore carries no link
/// syntax, so a sentence a test finds in the source is a sentence a reader
/// sees. Both forms are exempt inside an inline code span, where a renderer
/// reads literal text.
fn markdown_link_start(text: &str) -> Option<usize> {
    let spans = code_spans(text);
    let bytes = text.as_bytes();
    let mut index = 0;
    while index + 1 < bytes.len() {
        if bytes[index] == b']'
            && !in_span(&spans, index)
            && matches!(bytes[index + 1], b'(' | b':')
        {
            return Some(index);
        }
        index += 1;
    }
    None
}

/// True when the text contains an HTML character reference, which a reader
/// renders as the character it names rather than as the source the page shows.
///
/// Both forms are rejected, not just the ones that spell a pipe: `&#124;` and
/// `&vert;` would render as a cell boundary, and any other reference still
/// means the page's source and its rendering disagree. A reference needs its
/// terminating `;`, so `&#124` without one is plain text.
fn html_character_reference(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'&' {
            index += 1;
            continue;
        }
        let mut cursor = index + 1;
        if bytes.get(cursor) == Some(&b'#') {
            cursor += 1;
            let hexadecimal = matches!(bytes.get(cursor), Some(b'x') | Some(b'X'));
            if hexadecimal {
                cursor += 1;
            }
            let digits = cursor;
            while cursor < bytes.len()
                && if hexadecimal {
                    bytes[cursor].is_ascii_hexdigit()
                } else {
                    bytes[cursor].is_ascii_digit()
                }
            {
                cursor += 1;
            }
            if cursor > digits && bytes.get(cursor) == Some(&b';') {
                return true;
            }
        } else {
            let name = cursor;
            while cursor < bytes.len() && bytes[cursor].is_ascii_alphanumeric() {
                cursor += 1;
            }
            if cursor > name && bytes.get(cursor) == Some(&b';') {
                return true;
            }
        }
        index += 1;
    }
    false
}

/// Rejects every construct outside the restricted Markdown subset documented on
/// this module. Fenced code is exempt.
///
/// The checks that depend on one line run per line. Raw HTML and link syntax
/// can span lines (an inline code span and a link definition may wrap), so they
/// run over the blocks a renderer reads as one paragraph.
fn check_subset(lines: &[Line]) {
    for (index, line) in lines.iter().enumerate() {
        if line.in_fence {
            continue;
        }
        // The tab check reads the line untrimmed. Trailing whitespace is
        // invisible to a renderer, so a tab there is harmless, but the contract
        // is "no tab outside a fence", and a rule with an unstated exception is
        // the kind of claim this guard exists to avoid.
        if line.raw.contains('\t') {
            panic!(
                "RULES_DOC_REJECT(tab): docs/RULES.md line {} contains a tab outside a code fence; a tab's indentation depends on the container a renderer has stripped, so the page uses spaces: {:?}",
                index + 1,
                line.raw
            );
        }
        let raw = line.raw.trim_end();
        if is_blank(raw) {
            continue;
        }
        let number = index + 1;

        if raw.starts_with(' ') {
            panic!(
                "RULES_DOC_REJECT(indent): docs/RULES.md line {number} is indented; text and tables outside a code fence must start at column zero: {raw:?}"
            );
        }
        if raw.starts_with('#') && atx_heading(raw).is_none() {
            panic!(
                "RULES_DOC_REJECT(hash): docs/RULES.md line {number} starts with `#` but is not an ATX heading (`## Rules`): {raw:?}"
            );
        }
        if is_setext_or_break(raw) {
            panic!(
                "RULES_DOC_REJECT(break): docs/RULES.md line {number} is a bare marker run; the page uses ATX headings, allows no thematic break, and gives every list item content: {raw:?}"
            );
        }
        if empty_list_item(raw) {
            panic!(
                "RULES_DOC_REJECT(empty-item): docs/RULES.md line {number} is an empty list item; the page gives every list item content, and a bare marker starts a block of its own: {raw:?}"
            );
        }
        if html_character_reference(raw) {
            panic!(
                "RULES_DOC_REJECT(char-ref): docs/RULES.md line {number} contains an HTML character reference; write the character itself, and put a pipe only in the rules table or a fence: {raw:?}"
            );
        }
    }
    check_blocks(lines);
}

/// True when the line's content after its containers is a list marker with
/// nothing after it: `+`, `1.`, or `2)` followed only by spaces.
///
/// A renderer reads such a line as an empty list item, which starts a block and
/// ends a table, so the page gives every item content. A lone `-` is also a
/// Setext underline, and the marker-run check names that cause first.
fn empty_list_item(raw: &str) -> bool {
    let (_, _, _, rest, _) = leading_content(raw, None);
    let text = rest.trim_end();
    let bytes = text.as_bytes();
    match bytes.first() {
        Some(b'-' | b'+' | b'*') => bytes.len() == 1,
        Some(digit) if digit.is_ascii_digit() => {
            let digits = bytes
                .iter()
                .take_while(|byte| byte.is_ascii_digit())
                .count();
            (1..=9).contains(&digits)
                && bytes.len() == digits + 1
                && matches!(bytes[digits], b'.' | b')')
        }
        _ => false,
    }
}

/// The zero-based line index and byte column of an offset in a joined block.
fn locate(joined: &str, column: usize) -> (usize, usize) {
    let mut offset = 0;
    for (line, part) in joined.split('\n').enumerate() {
        if column <= offset + part.len() {
            return (line, column.saturating_sub(offset));
        }
        offset += part.len() + 1;
    }
    (0, column)
}

/// The tag names that begin a CommonMark type-1 HTML block.
///
/// These open a block that runs to their closing tag. Their start condition has
/// no `/>` form, so `<script/>` stays inside a paragraph and a code span may
/// legitimately wrap across a line that starts with one.
const HTML_TYPE_1_TAGS: [&str; 4] = ["pre", "script", "style", "textarea"];

/// The tag names that begin a CommonMark type-6 HTML block.
///
/// Type 6 opens with an open or closing tag followed by whitespace, `>`, `/>`,
/// or the end of the line. A type-7 tag such as `<span>` does not interrupt a
/// paragraph, so a code span may legitimately wrap across a line that starts
/// with one.
const HTML_TYPE_6_TAGS: [&str; 62] = [
    "address",
    "article",
    "aside",
    "base",
    "basefont",
    "blockquote",
    "body",
    "caption",
    "center",
    "col",
    "colgroup",
    "dd",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "frame",
    "frameset",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hr",
    "html",
    "iframe",
    "legend",
    "li",
    "link",
    "main",
    "menu",
    "menuitem",
    "nav",
    "noframes",
    "ol",
    "optgroup",
    "option",
    "p",
    "param",
    "search",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "title",
    "tr",
    "track",
    "ul",
];

/// True when the line opens an HTML block a renderer starts mid-paragraph.
fn starts_html_block(raw: &str) -> bool {
    let rest = match raw.strip_prefix('<') {
        Some(rest) => rest,
        None => return false,
    };
    if rest.starts_with('!') || rest.starts_with('?') {
        return true;
    }
    let closing = rest.starts_with('/');
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    let name: String = rest
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .flat_map(char::to_lowercase)
        .collect();
    if name.is_empty() {
        return false;
    }
    let after = &rest[name.len()..];
    let first = after.chars().next();
    let ends = matches!(first, None | Some(' ' | '\t' | '>'));
    let self_closing = first == Some('/') && after[1..].starts_with('>');
    if closing {
        // A closing type-1 tag (`</script>`) is not a type-1 start condition;
        // a renderer keeps the paragraph open. A closing type-6 tag does start
        // a block, exactly like an opening one.
        HTML_TYPE_6_TAGS.contains(&name.as_str()) && (ends || self_closing)
    } else if HTML_TYPE_1_TAGS.contains(&name.as_str()) {
        ends
    } else if HTML_TYPE_6_TAGS.contains(&name.as_str()) {
        ends || self_closing
    } else {
        false
    }
}

/// True when the text is a fence opener by the same rule `scan` uses.
///
/// A backtick fence's info string cannot contain a backtick, so a line of
/// inline code is not a fence, even when it starts with three backticks.
fn is_fence_opener(text: &str) -> bool {
    fence_open(text).is_some()
}

/// The content after a list marker.
///
/// A bullet needs a space after the marker; an ordered item needs one to nine
/// digits, `.` or `)`, and a space. An ordered marker is one to nine digits, as
/// CommonMark defines it. The number matters only when the marker tries to
/// interrupt a plain paragraph in the container that is already open: there,
/// `1.` is the only number that starts a list. At block start, in a container
/// the line has just entered or left, and inside an open list, every number
/// starts an item.
struct ListMarker<'a> {
    content: &'a str,
    /// True when the padding after the marker is more than four spaces, which
    /// makes the content an indented code block rather than a paragraph.
    indented: bool,
}

/// The content after `marker` and whether the padding makes it indented code,
/// or `None` when the marker is not followed by a space and content.
fn marker_content(text: &str, marker: usize) -> Option<(&str, bool)> {
    let bytes = text.as_bytes();
    let mut index = marker;
    while index < bytes.len() && bytes[index] == b' ' {
        index += 1;
    }
    let content = &text[index..];
    if content.is_empty() {
        return None;
    }
    Some((content, index - marker > 4))
}

fn list_marker(text: &str, block_start: bool) -> Option<ListMarker<'_>> {
    let bytes = text.as_bytes();
    match bytes.first() {
        Some(b'-' | b'+' | b'*') => {
            if !matches!(bytes.get(1), Some(b' ')) {
                return None;
            }
            let (content, indented) = marker_content(text, 1)?;
            Some(ListMarker { content, indented })
        }
        Some(digit) if digit.is_ascii_digit() => {
            let mut index = 0;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index += 1;
            }
            if !(1..=9).contains(&index)
                || !matches!(bytes.get(index), Some(b'.' | b')'))
                || !matches!(bytes.get(index + 1), Some(b' '))
            {
                return None;
            }
            let (content, indented) = marker_content(text, index + 1)?;
            if block_start || text[..index].trim_start_matches('0') == "1" {
                Some(ListMarker { content, indented })
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Strips the block containers in front of a line: blockquote markers and list
/// markers, nested in any order.
///
/// Returns the total blockquote depth, the blockquote markers before the first
/// list marker (or the total depth when the line has none), whether a list
/// marker appeared, the content after every marker, and whether a marker's
/// padding is indented. A heading, blank line, fence, HTML block, or new list
/// item after these markers starts a block of its own; only plain content
/// continues the paragraph above. A line that is itself a marker run (`* * *`)
/// stops the loop, so a thematic break is classified as one rather than
/// stripped away as nested list items.
///
/// The two counts differ because container *order* matters. A renderer joins a
/// plain line to the open paragraph when the line's explicit containers are a
/// prefix of the paragraph's stack, so `- > a` then `> b` is two blocks (the
/// list sits before the quote in the first), while `> - > a` then `> b` is one
/// paragraph (both are quote, then list, then quote). Quote counts alone cannot
/// see that: both pairs are depth 2 then depth 1, and both first lines carry a
/// list marker. That is why a join compares the quotes before the first list.
///
/// `open` is the paragraph above this line, if it is still open. A list marker
/// starts a new block when no paragraph is open, when this line changes the
/// blockquote depth (a paragraph cannot cross a container: a renderer ends it
/// and starts a list there, whether the line enters `> 2.` or leaves
/// `> a` for `2. b`), when a marker was already stripped on this line, or when
/// the open paragraph sits inside a list item. Only a marker that would
/// interrupt a plain paragraph in the same container must be `1.`.
fn leading_content(raw: &str, open: Option<OpenParagraph>) -> (usize, usize, bool, &str, bool) {
    let mut depth = 0;
    let mut leading_quotes = 0;
    let mut had_list = false;
    let mut indented = false;
    let mut rest = raw;
    loop {
        let mut stripped = false;
        while let Some(after) = rest.strip_prefix('>') {
            depth += 1;
            rest = after.strip_prefix(' ').unwrap_or(after);
            stripped = true;
        }
        if is_setext_or_break(rest) {
            break;
        }
        let at_block_start = match open {
            None => true,
            Some(paragraph) => had_list || paragraph.in_list || depth != paragraph.depth,
        };
        if let Some(marker) = list_marker(rest, at_block_start) {
            if !had_list {
                leading_quotes = depth;
            }
            had_list = true;
            indented |= marker.indented;
            rest = marker.content;
            stripped = true;
        }
        if !stripped {
            break;
        }
    }
    if !had_list {
        leading_quotes = depth;
    }
    (depth, leading_quotes, had_list, rest, indented)
}

/// The kind of block a line's content starts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BlockStart {
    Blank,
    Paragraph,
    Heading,
    Html,
    Fence,
    Setext,
    TableRow,
}

/// Classifies content whose container markers are already stripped.
fn block_start(content: &str) -> BlockStart {
    let text = content.trim_end();
    if text.trim().is_empty() {
        return BlockStart::Blank;
    }
    if atx_heading(text).is_some() {
        return BlockStart::Heading;
    }
    if starts_html_block(text) {
        return BlockStart::Html;
    }
    if is_fence_opener(text) {
        return BlockStart::Fence;
    }
    if is_setext_or_break(text) {
        return BlockStart::Setext;
    }
    if text.contains('|') {
        return BlockStart::TableRow;
    }
    BlockStart::Paragraph
}

/// A paragraph that is open, and the container it sits in.
#[derive(Clone, Copy)]
struct OpenParagraph {
    depth: usize,
    leading_quotes: usize,
    in_list: bool,
}

/// Rejects raw HTML and link syntax over the blocks a renderer reads as one
/// paragraph.
///
/// Container markers are stripped before a line is classified, so a heading,
/// list item, blank quote line, HTML block, fence, or thematic break inside a
/// blockquote or list item ends the paragraph exactly as it does at top level.
/// A code span may wrap across the plain continuation lines of one paragraph,
/// but not across any of those boundaries. A markerless line is a lazy
/// continuation of the open paragraph, exactly as a renderer joins `>> one`
/// with a following `> two`, and a line whose leading blockquotes are no more
/// than the open paragraph's continues it there too: `- > a` then `> b` splits
/// (the list precedes the quote), while `> - > a` then `> b` joins. The open
/// paragraph keeps the containers it started in.
fn check_blocks(lines: &[Line]) {
    fn flush(joined: &mut String, start: usize) {
        if joined.is_empty() {
            return;
        }
        if let Some(column) = raw_html_start(joined) {
            let (line, offset) = locate(joined, column);
            panic!(
                "RULES_DOC_REJECT(html): docs/RULES.md line {} contains raw HTML or an autolink at column {offset}; a `<` followed by a letter, `/`, `!`, or `?` begins one, which can render its own table, hide text, or become a link. Put it in a fence or write `<` followed by a space: {:?}",
                start + line,
                joined.split('\n').nth(line).unwrap_or(joined)
            );
        }
        if let Some(column) = markdown_link_start(joined) {
            let (line, offset) = locate(joined, column);
            panic!(
                "RULES_DOC_REJECT(link): docs/RULES.md line {} contains Markdown link or image syntax at column {offset}; `](` opens a destination and `]:` opens a link reference definition, which can hide text a reader never sees. Use plain text or put it in a fence: {:?}",
                start + line,
                joined.split('\n').nth(line).unwrap_or(joined)
            );
        }
        joined.clear();
    }

    let mut start = 0;
    let mut joined = String::new();
    let mut open: Option<OpenParagraph> = None;
    for (index, line) in lines.iter().enumerate() {
        let raw = line.raw.trim_end();
        if line.in_fence {
            flush(&mut joined, start);
            open = None;
            continue;
        }
        let (depth, leading_quotes, had_list, rest, indented) = leading_content(raw, open);
        if indented || rest.starts_with(' ') || rest.starts_with('\t') {
            panic!(
                "RULES_DOC_REJECT(indent): docs/RULES.md line {} is indented inside a blockquote or list item; text outside a code fence must start at column zero, and a list marker may pad its content by at most four columns: {raw:?}",
                index + 1
            );
        }
        if rest.starts_with('#') && atx_heading(rest).is_none() {
            panic!(
                "RULES_DOC_REJECT(hash): docs/RULES.md line {} starts with `#` but is not an ATX heading (`## Rules`): {raw:?}",
                index + 1
            );
        }
        match block_start(rest) {
            BlockStart::Blank => {
                flush(&mut joined, start);
                open = None;
            }
            BlockStart::Heading | BlockStart::Html | BlockStart::TableRow => {
                flush(&mut joined, start);
                let mut own = raw.to_string();
                flush(&mut own, index + 1);
                open = None;
            }
            BlockStart::Setext => {
                flush(&mut joined, start);
                panic!(
                    "RULES_DOC_REJECT(break): docs/RULES.md line {} is a bare marker run; the page uses ATX headings, allows no thematic break, and gives every list item content: {raw:?}",
                    index + 1
                );
            }
            BlockStart::Fence => {
                flush(&mut joined, start);
                panic!(
                    "RULES_DOC_REJECT(fence): docs/RULES.md line {} opens a code fence inside a blockquote or list item; a fence must open at column zero: {raw:?}",
                    index + 1
                );
            }
            BlockStart::Paragraph => {
                let joins = matches!(
                    open,
                    Some(paragraph) if !had_list && leading_quotes <= paragraph.leading_quotes
                );
                if joins {
                    joined.push('\n');
                    joined.push_str(raw);
                } else {
                    flush(&mut joined, start);
                    start = index + 1;
                    joined.push_str(raw);
                    open = Some(OpenParagraph {
                        depth,
                        leading_quotes,
                        in_list: had_list,
                    });
                }
            }
        }
    }
    flush(&mut joined, start);
}

/// Every ATX heading outside a fence.
fn headings(lines: &[Line]) -> Vec<Heading> {
    lines
        .iter()
        .enumerate()
        .filter(|(_, line)| !line.in_fence)
        .filter_map(|(index, line)| {
            atx_heading(&line.raw).map(|(level, text)| Heading {
                line: index,
                level,
                text: text.to_string(),
            })
        })
        .collect()
}

/// The line after the one `Rules` heading and the line where the section ends.
fn section_bounds(lines: &[Line]) -> (usize, usize) {
    let all = headings(lines);
    let named: Vec<&Heading> = all
        .iter()
        .filter(|heading| heading.text.eq_ignore_ascii_case("rules"))
        .collect();
    assert_eq!(
        named.len(),
        1,
        "RULES_DOC_REJECT(heading-count): docs/RULES.md must have exactly one heading named `Rules`, found {} at {:?}",
        named.len(),
        named
            .iter()
            .map(|heading| format!(
                "line {} (level {}): {:?}",
                heading.line + 1,
                heading.level,
                heading.text
            ))
            .collect::<Vec<_>>()
    );

    let heading = named[0];
    assert_eq!(
        heading.level,
        2,
        "RULES_DOC_REJECT(heading-level): docs/RULES.md has a level-{} heading named `Rules` at line {}; it must be level two",
        heading.level,
        heading.line + 1
    );

    let end = all
        .iter()
        .filter(|other| other.line > heading.line && other.level <= 2)
        .map(|other| other.line)
        .next()
        .unwrap_or(lines.len());
    (heading.line + 1, end)
}

/// The trimmed cells of a row, whether or not it carries outer pipes.
fn cells(line: &str) -> Vec<&str> {
    let rest = line.trim_end();
    let rest = rest.strip_prefix('|').unwrap_or(rest);
    let rest = rest.strip_suffix('|').unwrap_or(rest);
    rest.split('|').map(str::trim).collect()
}

/// The text of a single-code-span cell, with its delimiting backticks removed.
fn code_span(cell: &str) -> Option<&str> {
    let length = cell
        .chars()
        .take_while(|character| *character == '`')
        .count();
    if length == 0 || cell.len() < 2 * length || !cell.ends_with(&"`".repeat(length)) {
        return None;
    }
    let inner = &cell[length..cell.len() - length];
    if inner.contains('`') {
        return None;
    }
    let inner = inner
        .strip_prefix(' ')
        .and_then(|rest| rest.strip_suffix(' '))
        .unwrap_or(inner);
    Some(inner)
}

/// The one table under `## Rules`, and the line range it occupies.
struct Table {
    rows: Vec<Row>,
    start: usize,
    end: usize,
}

/// Parses the one table under `## Rules`, failing closed on anything else.
///
/// Shape and version parsing live here, so a malformed row fails every test
/// that reads the table. The tests below then compare what was parsed: each
/// one names the drift it finds, and an id the code does not define fails each
/// test that looks it up.
fn table() -> Table {
    table_in(&load())
}

/// Parses the table out of an already-scanned page.
///
/// Split from [`table`] so the tests can hand it a synthetic page: the five
/// committed tests read one document, and a branch only a malformed page can
/// reach needs a page the repository does not contain.
fn table_in(lines: &[Line]) -> Table {
    let (after, end) = section_bounds(lines);

    // The heading may be followed by prose, a fence, or a subheading, but the
    // table header itself must appear exactly once in the page. A second copy
    // is a second table or a restated one, and either is rejected.
    let headers: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| !line.in_fence && line.raw.trim_end() == HEADER)
        .map(|(position, _)| position)
        .collect();
    assert_eq!(
        headers.len(),
        1,
        "RULES_DOC_REJECT(table-header): docs/RULES.md must contain exactly one line equal to the table header `{HEADER}`, found {} at {:?}",
        headers.len(),
        headers
            .iter()
            .map(|position| position + 1)
            .collect::<Vec<_>>()
    );
    let start = headers[0];
    assert!(
        start >= after && start < end,
        "RULES_DOC_REJECT(table-extent): the rules table header is at line {}, outside the `## Rules` section (lines {}-{})",
        start + 1,
        after + 1,
        end
    );
    let mut index = start + 1;

    let separator = lines
        .get(index)
        .map(|line| line.raw.trim_end())
        .unwrap_or("");
    assert_eq!(
        separator, SEPARATOR,
        "RULES_DOC_REJECT(table-separator): the rules header must be followed by the separator `{SEPARATOR}`, found {separator:?}"
    );
    index += 1;

    let mut parsed = Vec::new();
    for position in 0..Rule::ALL.len() {
        let line = lines.get(index).unwrap_or_else(|| {
            panic!(
                "RULES_DOC_REJECT(table-rows): the rules table has only {position} rows; `Rule::ALL` has {}",
                Rule::ALL.len()
            )
        });
        let raw = line.raw.trim_end();
        if is_blank(raw) {
            panic!(
                "RULES_DOC_REJECT(table-rows): the rules table has {position} rows; `Rule::ALL` has {}",
                Rule::ALL.len()
            );
        }
        let row = cells(raw);
        assert_eq!(
            row.len(),
            3,
            "RULES_DOC_REJECT(row-cells): row {position} of the rules table must have 3 cells, found {}: {raw:?}",
            row.len()
        );

        let id = code_span(row[0]).unwrap_or_else(|| {
            panic!(
                "RULES_DOC_REJECT(row-id): row {position} of the rules table must start with one backticked rule id: {raw:?}"
            )
        });
        assert!(
            !id.is_empty(),
            "RULES_DOC_REJECT(row-id): row {position} of the rules table has an empty rule id: {raw:?}"
        );

        let version: u32 = row[1].parse().unwrap_or_else(|_| {
            let (negative, digits) = match row[1].strip_prefix('-') {
                Some(digits) => (true, digits),
                None => (false, row[1].strip_prefix('+').unwrap_or(row[1])),
            };
            if !digits.is_empty() && digits.chars().all(|character| character.is_ascii_digit()) {
                if negative {
                    panic!(
                        "RULES_DOC_REJECT(row-version): the row for `{id}` has version {:?}, which must be a non-negative decimal number",
                        row[1]
                    );
                }
                panic!(
                    "RULES_DOC_REJECT(row-version): the row for `{id}` has version {:?}, which does not fit in u32",
                    row[1]
                );
            }
            panic!(
                "RULES_DOC_REJECT(row-version): the row for `{id}` has version {:?}, which is not a decimal number",
                row[1]
            )
        });
        assert_eq!(
            row[1],
            version.to_string(),
            "RULES_DOC_REJECT(row-version): the row for `{id}` must spell its version as `{version}`, found {:?}",
            row[1]
        );

        parsed.push(Row {
            id: id.to_string(),
            version,
            what: row[2].to_string(),
        });
        index += 1;
    }

    assert!(
        index <= end,
        "RULES_DOC_REJECT(table-extent): the rules table continues past the end of the `## Rules` section at line {}; a heading ends the table for a renderer, so the guard must not read rows a reader would see as prose",
        end + 1
    );
    // A table ends at a blank line or another block-level structure, not at the
    // first line without a pipe. A plain line directly after the last row is a
    // one-cell continuation row to a renderer, and each line is its own cell, so
    // a code span cannot cross it. The table has one row per rule, so a
    // continuation row is rejected here, with or without a pipe. A tab, an
    // indent, an empty item, a marker run, and an HTML block are rejected by
    // `check_subset` first, so they never arrive here.
    if let Some(line) = lines.get(index).filter(|_| index < end) {
        let raw = line.raw.trim_end();
        let (depth, _, had_list, rest, _) = leading_content(raw, None);
        let ends_table = line.in_fence
            || is_blank(raw)
            || depth > 0
            || had_list
            || matches!(block_start(rest), BlockStart::Heading);
        if !ends_table {
            panic!(
                "RULES_DOC_REJECT(continuation-row): the rules table has {} rows, but line {} directly after it is a continuation row to a renderer; a table ends at a blank line, a heading, a fence, a blockquote, or a list item: {:?}",
                Rule::ALL.len(),
                index + 1,
                raw
            );
        }
    }

    Table {
        rows: parsed,
        start,
        end: index,
    }
}

#[test]
fn the_page_has_no_other_table() {
    let lines = load();
    let rules = table();
    // The page has one table. Every pipe outside it is either a second table
    // or a row that could restate rule data, so it is rejected, not classified.
    for (position, line) in lines.iter().enumerate() {
        if line.in_fence || (position >= rules.start && position < rules.end) {
            continue;
        }
        assert!(
            !line.raw.contains('|'),
            "RULES_DOC_REJECT(second-table): docs/RULES.md may contain only one table, the rules table; line {} has a pipe: {:?}",
            position + 1,
            line.raw.trim_end()
        );
    }
}

#[test]
fn the_table_lists_every_rule_in_the_code_order() {
    let documented: Vec<String> = table().rows.into_iter().map(|row| row.id).collect();
    let coded: Vec<String> = Rule::ALL
        .iter()
        .map(|rule| rule.name().to_string())
        .collect();
    assert_eq!(
        documented, coded,
        "RULES_DOC_REJECT(table-order): docs/RULES.md must list every rule in `Rule::ALL` order"
    );
}

#[test]
fn every_documented_version_matches_the_rule_version() {
    for row in table().rows {
        let rule = Rule::ALL
            .iter()
            .find(|rule| rule.name() == row.id)
            .unwrap_or_else(|| {
                panic!(
                    "RULES_DOC_REJECT(unknown-rule): docs/RULES.md documents `{}`, which is not a rule in `Rule::ALL`",
                    row.id
                )
            });
        assert_eq!(
            row.version,
            rule.version(),
            "RULES_DOC_REJECT(version-mismatch): docs/RULES.md documents {} at version {}, but `Rule::version()` returns {}",
            row.id,
            row.version,
            rule.version()
        );
    }
}

#[test]
fn every_row_describes_its_rule_the_way_the_code_does() {
    for row in table().rows {
        let rule = Rule::ALL
            .iter()
            .find(|rule| rule.name() == row.id)
            .unwrap_or_else(|| {
                panic!(
                    "RULES_DOC_REJECT(unknown-rule): docs/RULES.md documents `{}`, which is not a rule in `Rule::ALL`",
                    row.id
                )
            });
        assert_eq!(
            row.what,
            rule.description(),
            "RULES_DOC_REJECT(row-description): docs/RULES.md describes {} as {:?}, but `Rule::description()` says {:?}",
            row.id,
            row.what,
            rule.description()
        );
    }
}

/// The prose paragraphs in the `## Rules` section, with wrapped lines joined.
///
/// A renderer joins the lines of one paragraph with spaces, so a sentence may
/// wrap at any word. A blank line, a heading, a fence, a table row, a thematic
/// break, or a new list item ends the paragraph, inside a blockquote or list
/// item as well as at column zero, because a renderer starts a new block there.
///
/// Unwrapped lines join exactly as [`check_blocks`] joins them: the same
/// container stripping, the same marker rule, and a markerless or
/// prefix-container line whose leading blockquotes do not exceed the open
/// paragraph's. The two must agree, or a page one accepts as one paragraph the
/// other splits in two.
fn section_paragraphs(lines: &[Line], after: usize, end: usize) -> Vec<String> {
    let mut paragraphs = Vec::new();
    let mut current = String::new();
    let mut open: Option<OpenParagraph> = None;
    fn finish(current: &mut String, paragraphs: &mut Vec<String>) {
        if !current.is_empty() {
            paragraphs.push(std::mem::take(current));
        }
    }
    for line in &lines[after..end] {
        let raw = line.raw.trim_end();
        if line.in_fence {
            finish(&mut current, &mut paragraphs);
            open = None;
            continue;
        }
        let (depth, leading_quotes, had_list, rest, indented) = leading_content(raw, open);
        let boundary = indented
            || is_blank(rest)
            || matches!(
                block_start(rest),
                BlockStart::Blank
                    | BlockStart::Heading
                    | BlockStart::Html
                    | BlockStart::Fence
                    | BlockStart::Setext
                    | BlockStart::TableRow
            );
        if boundary {
            finish(&mut current, &mut paragraphs);
            open = None;
            continue;
        }
        let joins = matches!(
            open,
            Some(paragraph) if !had_list && leading_quotes <= paragraph.leading_quotes
        );
        if joins {
            if !current.is_empty() {
                current.push(' ');
            }
        } else {
            finish(&mut current, &mut paragraphs);
            // A joining line changes neither the depth nor the list status of
            // the open paragraph, exactly as in `check_blocks`: `> a`, then a
            // lazy `b`, then `> c` is one paragraph at depth one, and `> c` must
            // not be read as a fresh block because the lazy line was shallower.
            open = Some(OpenParagraph {
                depth,
                leading_quotes,
                in_list: had_list,
            });
        }
        current.push_str(rest);
    }
    finish(&mut current, &mut paragraphs);
    paragraphs
}

#[test]
fn the_rules_section_points_at_the_constant_instead_of_a_literal() {
    let lines = load();
    let (after, end) = section_bounds(&lines);
    let paragraphs = section_paragraphs(&lines, after, end);
    assert!(
        paragraphs
            .iter()
            .any(|paragraph| paragraph.contains(VERSION_SENTENCE)),
        "RULES_DOC_REJECT(version-sentence): the `## Rules` section must name the constant in one paragraph, so the number has one source; found {paragraphs:?}"
    );
}

// The five tests above read one fixed document, so a branch only a malformed
// page can reach is never exercised by them. The tests below drive the helpers
// with synthetic pages, so a change to the block model fails a named test
// instead of only failing the external matrix.

/// Parses a small synthetic page, without the repository's document.
fn synthetic(doc: &str) -> Vec<Line> {
    scan(&doc.replace("\r\n", "\n").replace('\r', "\n"))
}

/// A page with a well-formed rules table and `tail` directly under its last row.
fn synthetic_table(tail: &str) -> Vec<Line> {
    synthetic(&format!(
        "## Rules\n\n{HEADER}\n{SEPARATOR}\n\
         | `alpha` | 1 | First. |\n\
         | `beta` | 1 | Second. |\n\
         | `gamma` | 1 | Third. |\n\
         | `delta` | 1 | Fourth. |\n\
         {tail}\n"
    ))
}

#[test]
fn a_marker_at_quote_entry_starts_a_list() {
    // `lead` then `> 2. x`: the renderer ends the paragraph and starts an
    // ordered list inside the new quote, so `2.` is a block start.
    let lines = synthetic("lead\n> 2. still\n");
    let open = OpenParagraph {
        depth: 0,
        leading_quotes: 0,
        in_list: false,
    };
    let (depth, _, had_list, rest, _) = leading_content(lines[1].raw.trim_end(), Some(open));
    assert_eq!((depth, had_list, rest), (1, true, "still"));
}

#[test]
fn a_marker_at_quote_exit_starts_a_list() {
    // `> a` then `2. b`: the renderer ends the quoted paragraph and starts a
    // top-level list, so the number does not have to be `1`.
    let lines = synthetic("> a\n2. b\n");
    let open = OpenParagraph {
        depth: 1,
        leading_quotes: 1,
        in_list: false,
    };
    let (depth, _, had_list, rest, _) = leading_content(lines[1].raw.trim_end(), Some(open));
    assert_eq!((depth, had_list, rest), (0, true, "b"));
}

#[test]
fn only_one_interrupts_a_plain_paragraph() {
    let open = OpenParagraph {
        depth: 0,
        leading_quotes: 0,
        in_list: false,
    };
    let (_, _, had_list, rest, _) = leading_content("1. still", Some(open));
    assert_eq!((had_list, rest), (true, "still"));
    let (_, _, had_list, rest, _) = leading_content("2. still", Some(open));
    assert_eq!(
        (had_list, rest),
        (false, "2. still"),
        "`2.` cannot interrupt a paragraph"
    );
    // A leading zero does not change the number.
    let (_, _, had_list, _, _) = leading_content("01. still", Some(open));
    assert!(had_list, "`01.` is list item 1 and does interrupt");
}

#[test]
fn a_nested_marker_inside_a_paragraph_starts_a_list() {
    // `- 2. still` with a paragraph open at the same depth: the bullet is
    // stripped first, and a marker already stripped on the line makes the
    // ordered marker a block start, though `2.` alone cannot interrupt. The
    // renderer makes a nested `<ol start="2">` either way, so the guard must
    // see `still` as content rather than the text `2. still`.
    let open = OpenParagraph {
        depth: 0,
        leading_quotes: 0,
        in_list: false,
    };
    let (_, _, _, rest, _) = leading_content("- 2. still", Some(open));
    assert_eq!(rest, "still", "`- 2.` starts a nested ordered list");
}

#[test]
fn a_paragraph_inside_a_list_accepts_any_number() {
    let open = OpenParagraph {
        depth: 0,
        leading_quotes: 0,
        in_list: true,
    };
    let (_, _, had_list, rest, _) = leading_content("2. still", Some(open));
    assert_eq!((had_list, rest), (true, "still"));
}

#[test]
#[should_panic(expected = "contains raw HTML")]
fn a_span_cannot_cross_a_list_that_starts_inside_a_new_quote() {
    // A quote entry ends the paragraph, so item 2 is a new block and the span
    // opened in item 1 cannot reach the table in item 2.
    let lines =
        synthetic("Lead.\n> 2. `still\n> 3. <table><tr><td>chunking</td></tr></table> still`\n");
    check_blocks(&lines);
}

#[test]
#[should_panic(expected = "contains a tab")]
fn a_tab_outside_a_fence_is_rejected() {
    check_subset(&synthetic("a\tb\n"));
}

#[test]
#[should_panic(expected = "empty list item")]
fn an_empty_ordered_item_is_rejected() {
    check_subset(&synthetic("2.\n"));
}

#[test]
#[should_panic(expected = "continuation row")]
fn a_plain_line_after_the_last_row_is_a_continuation_row() {
    table_in(&synthetic_table("plain"));
}

#[test]
fn a_heading_after_the_last_row_ends_the_table() {
    let table = table_in(&synthetic_table("### Notes"));
    assert_eq!(table.rows.len(), Rule::ALL.len());
}

#[test]
fn a_lazy_line_then_a_quoted_line_stays_one_paragraph() {
    // `> The version`, a lazy `is`, then `> `RULE_SET_VERSION`.`: the lazy line
    // is shallower, but a renderer keeps the paragraph at depth one, so the
    // quoted line joins it. Replacing the open paragraph's depth with the lazy
    // line's split it here and rejected a legitimate sentence.
    let lines = synthetic("> The version\nis\n> `RULE_SET_VERSION`.\n");
    let paragraphs = section_paragraphs(&lines, 0, lines.len());
    assert_eq!(
        paragraphs,
        vec!["The version is `RULE_SET_VERSION`.".to_string()],
        "a lazy line does not lower the open paragraph's depth"
    );
}

#[test]
fn a_lazy_line_does_not_hide_a_list_in_a_deeper_quote() {
    // The reverse direction: a depth-2 paragraph, a lazy depth-1 line, then
    // `2.` at depth one. The renderer keeps the paragraph at depth two, so the
    // marker enters a different container and starts a list; the guard must
    // split there instead of reporting one phantom paragraph.
    let lines = synthetic(">> The version\n> is\n> 2. `RULE_SET_VERSION`.\n");
    let paragraphs = section_paragraphs(&lines, 0, lines.len());
    assert_eq!(
        paragraphs,
        vec![
            "The version is".to_string(),
            "`RULE_SET_VERSION`.".to_string()
        ],
        "`2.` at a shallower depth is a list in another container"
    );
}

#[test]
fn a_list_before_a_quote_ends_the_paragraph() {
    // `- > a` then `> b`: the renderer closes the list item's quote and opens a
    // top-level quote, so `> b` is a paragraph of its own. Both lines are two
    // containers deep on the first and one on the second, so a quote count
    // alone would join them; the list comes before the quote in the first, and
    // that is what breaks the prefix.
    let lines = synthetic("- > a\n> b\n");
    let paragraphs = section_paragraphs(&lines, 0, lines.len());
    assert_eq!(
        paragraphs,
        vec!["a".to_string(), "b".to_string()],
        "a list before a quote is not a prefix of a bare quote"
    );
}

#[test]
fn a_quote_before_a_list_keeps_the_paragraph() {
    // `> - > a` then `> b`: quote, then list, then quote in the first, and a
    // prefix of that in the second, so the renderer joins them.
    let lines = synthetic("> - > a\n> b\n");
    let paragraphs = section_paragraphs(&lines, 0, lines.len());
    assert_eq!(
        paragraphs,
        vec!["a b".to_string()],
        "a quote line joins a paragraph that is quote, then list, then quote"
    );
}

#[test]
fn a_list_before_a_quote_ends_at_a_list_in_that_quote() {
    // `> - > a` then `> 2. b`: the marker starts a list in the outer quote, so
    // it is not a continuation even though the leading quotes agree.
    let lines = synthetic("> - > a\n> 2. b\n");
    let paragraphs = section_paragraphs(&lines, 0, lines.len());
    assert_eq!(paragraphs, vec!["a".to_string(), "b".to_string()]);
}

#[test]
fn a_lazy_line_still_joins_after_a_list_before_a_quote() {
    // The same stack as `a_list_before_a_quote_ends_the_paragraph`, but the
    // second line is markerless, so it is a lazy continuation and the renderer
    // keeps one paragraph.
    let lines = synthetic("- > a\nb\n");
    let paragraphs = section_paragraphs(&lines, 0, lines.len());
    assert_eq!(paragraphs, vec!["a b".to_string()]);
}

#[test]
fn a_quote_after_a_list_item_does_not_carry_the_sentence() {
    // The round-15 shape: the sentence is split, so the constant is named in
    // one paragraph and its number in another. The document must not do this.
    let lines = synthetic("- > The version is\n> `RULE_SET_VERSION`.\n");
    let paragraphs = section_paragraphs(&lines, 0, lines.len());
    assert_eq!(
        paragraphs,
        vec![
            "The version is".to_string(),
            "`RULE_SET_VERSION`.".to_string()
        ]
    );
    assert!(
        !paragraphs
            .iter()
            .any(|paragraph| paragraph.contains(VERSION_SENTENCE)),
        "the sentence is split across two renderer paragraphs"
    );
}

#[test]
#[should_panic(expected = "contains raw HTML")]
fn a_list_before_a_quote_splits_a_wrapped_span() {
    // `- > Tail `still` then `> x <table>…` — the renderer closes the list
    // item's quote, so the span cannot reach the table. A quote count alone
    // joined them and the span exempted a rendered table.
    let lines =
        synthetic("- > Tail `still\n> x <table><tr><td>chunking</td></tr></table> still`\n");
    check_blocks(&lines);
}

#[test]
#[should_panic(expected = "contains raw HTML")]
fn an_escaped_backtick_cannot_open_a_span() {
    // An odd run of backslashes makes the backtick literal, so no span opens
    // and the table is raw HTML. Without the `escaped_at` gate the first
    // backtick opened a span that ran to the escaped closer and exempted it.
    let lines =
        synthetic("Para \\` still\nx <table><tr><td>chunking</td><td>1</td></tr></table> still`\n");
    check_blocks(&lines);
}

#[test]
fn a_lazy_line_joins_a_quoted_paragraph() {
    // The renderer joins these into one `<p>` inside the quote; the sentence
    // test must see the same paragraph.
    let lines = synthetic("> The version is\n`RULE_SET_VERSION`.\n");
    let paragraphs = section_paragraphs(&lines, 0, lines.len());
    assert_eq!(
        paragraphs,
        vec!["The version is `RULE_SET_VERSION`.".to_string()],
        "a markerless line at a shallower depth is a lazy continuation"
    );
}

#[test]
fn a_marker_may_pad_four_spaces_but_not_five() {
    let open = OpenParagraph {
        depth: 0,
        leading_quotes: 0,
        in_list: false,
    };
    // The renderer makes a paragraph for four spaces and indented code for
    // five, with the same tab-stop and container rules at any depth.
    let (_, _, _, rest, indented) = leading_content("1.    still", Some(open));
    assert_eq!(
        (rest, indented),
        ("still", false),
        "four spaces after the marker is still a paragraph"
    );
    let (_, _, _, _, indented) = leading_content("1.     still", Some(open));
    assert!(indented, "five spaces after the marker makes indented code");
}

#[test]
fn a_span_crosses_a_lazy_line_into_a_quote() {
    // `> Para `Vec<T>`` then `still` done.`: the markerless line is at depth
    // zero, shallower than the quote, so the renderer keeps one paragraph and
    // the span closes on the second line. A `depth ==` join would leave the
    // span unterminated and reject a legitimate page.
    let lines = synthetic("> Para `Vec<T>\nstill` done.\n");
    check_blocks(&lines);
}

#[test]
fn a_deeper_quote_does_not_join() {
    let lines = synthetic("> one\n>> two\n");
    let paragraphs = section_paragraphs(&lines, 0, lines.len());
    assert_eq!(
        paragraphs,
        vec!["one".to_string(), "two".to_string()],
        "a deeper quote is a new block, not a continuation"
    );
}

#[test]
fn a_two_marker_is_paragraph_text_inside_an_open_paragraph() {
    // `2.` cannot interrupt, so the renderer keeps one paragraph and the marker
    // stays visible; segmentation must agree with `check_blocks`.
    let lines = synthetic("The version is\n2. `RULE_SET_VERSION`.\n");
    let paragraphs = section_paragraphs(&lines, 0, lines.len());
    assert_eq!(
        paragraphs,
        vec!["The version is 2. `RULE_SET_VERSION`.".to_string()]
    );
}
