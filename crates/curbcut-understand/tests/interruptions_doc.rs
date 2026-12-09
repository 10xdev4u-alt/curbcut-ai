//! `docs/INTERRUPTIONS.md` §Privacy must name the fields `Interruption` has.
//!
//! #376: the page said the result holds "two flags", but the struct has one
//! boolean. A reader auditing what a detection can carry would look for a field
//! that does not exist, and the module doc already said "a flag".
//!
//! `Debug` prints every field by name, so its dump is the authoritative field
//! list: the tests derive the names and values from the dump instead of naming
//! them here. The section is held to a grammar, so a sentence that claims a
//! field the struct does not have cannot pass:
//!
//! - The intro is the canonical sentence. A synonym for a claim verb cannot
//!   therefore state a second field; editing the prose means updating this test
//!   on purpose.
//! - The claim is `The result holds <item>, <item>, and <item>;` followed by
//!   the canonical no-string promise, compared without regard to ASCII case.
//! - The items are separated by `,`, and only the last may be introduced by
//!   `and `. The list does not end in a separator and no item is empty.
//! - An item is `a`/`an` plus exactly one field's words, in order. The one
//!   boolean field's item also ends with `flag`.
//! - Each field is named by exactly one item and exactly one boolean exists.

use std::iter::Peekable;
use std::str::Chars;

use curbcut_core::types::{Interruption, InterruptionKind, Rect};

const DOC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/INTERRUPTIONS.md");

const CLAIM_START: &str = "The result holds ";

/// The section's first sentence, pinned so a synonym cannot claim a field.
const INTRO: &str =
    "The module reads a label or text in memory to spot a cookie notice or a dismiss control";

/// The section's last sentence, pinned so the promise cannot be extended.
const PROMISE: &str =
    "no string leaves the module, so a detection dump cannot leak what is on screen";

/// One field as `Debug` prints it: the name and the rendered value.
#[derive(Debug)]
struct Field {
    name: String,
    value: String,
}

fn privacy_section(document: &str) -> &str {
    assert_eq!(
        document.matches("## Privacy").count(),
        1,
        "the page has one Privacy section"
    );
    let heading = document
        .find("## Privacy")
        .expect("the page has a Privacy section");
    let rest = &document[heading..];
    let end = rest[1..]
        .find("\n## ")
        .map_or(rest.len(), |offset| offset + 1);
    let section = &rest[..end];
    section
        .find('\n')
        .map_or(section, |newline| &section[newline + 1..])
}

/// The section with every whitespace run collapsed to one space.
///
/// The page wraps at about eighty columns, so a rewrap must not change the
/// grammar.
fn normalize(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The top-level fields of a struct dump, in print order.
///
/// `Debug` nests a composite value inside its own braces, so a comma or a colon
/// only separates fields at depth one outside a string or char literal.
fn top_level_fields(dump: &str) -> Vec<Field> {
    let open = dump.find('{').expect("a struct dump opens with a brace");
    let body = &dump[open + 1..];
    let mut fields = Vec::new();
    let mut depth = 1_i32;
    let mut quoted: Option<char> = None;
    let mut escaped = false;
    let mut name: Option<String> = None;
    let mut value = String::new();
    let mut characters = body.chars().peekable();
    while let Some(character) = characters.next() {
        if let Some(quote) = quoted {
            if name.is_some() {
                value.push(character);
            }
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == quote {
                quoted = None;
            }
            continue;
        }
        match character {
            '"' => {
                quoted = Some('"');
                if name.is_some() {
                    value.push(character);
                }
            }
            // A char literal is opaque: `'{'` must not open a struct, and a
            // closing quote must not open a bogus string.
            '\'' if opens_char_literal(&characters) => {
                quoted = Some('\'');
                if name.is_some() {
                    value.push(character);
                }
            }
            '{' | '[' | '(' => {
                depth += 1;
                if name.is_some() {
                    value.push(character);
                }
            }
            '}' | ']' | ')' => {
                depth -= 1;
                if depth == 0 {
                    if let Some(name) = name.take() {
                        fields.push(Field {
                            name,
                            value: std::mem::take(&mut value).trim().to_string(),
                        });
                    }
                    break;
                }
                value.push(character);
            }
            ',' if depth == 1 => {
                if let Some(name) = name.take() {
                    fields.push(Field {
                        name,
                        value: std::mem::take(&mut value).trim().to_string(),
                    });
                }
            }
            ':' if depth == 1 && name.is_none() => {
                name = Some(value.trim().to_string());
                value.clear();
            }
            _ => value.push(character),
        }
    }
    fields
}

/// Whether the peekable starts a char literal such as `'a'`, `'0'`, `'{'`, or
/// `'\''`.
///
/// A lifetime such as `'a` has no closing quote and is not a char literal.
fn opens_char_literal(characters: &Peekable<Chars<'_>>) -> bool {
    let mut lookahead = characters.clone();
    match (lookahead.next(), lookahead.next()) {
        (Some('\\'), Some(_)) => lookahead.next() == Some('\''),
        (Some(_), Some('\'')) => true,
        _ => false,
    }
}

/// Whether a rendered value contains a string literal.
///
/// `String` prints with double quotes. A `char` may be `'"'`, which is a
/// single-quoted literal and is not a string.
fn holds_a_string(value: &str) -> bool {
    let mut characters = value.chars().peekable();
    while let Some(character) = characters.next() {
        if character == '"' {
            return true;
        }
        if character == '\'' && opens_char_literal(&characters) {
            while let Some(next) = characters.next() {
                if next == '\\' {
                    characters.next();
                } else if next == '\'' {
                    break;
                }
            }
        }
    }
    false
}

/// The word list of a label, where `_` is part of a word so a field such as
/// `screen_rect` stays nameable.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|character: char| !character.is_alphanumeric() && character != '_')
        .filter(|word| !word.is_empty())
}

/// The segments of a field name, so `screen_rect` is named by `a screen rect`.
fn segments(field: &str) -> Vec<&str> {
    field
        .split('_')
        .filter(|segment| !segment.is_empty())
        .collect()
}

/// The words after the leading `a` or `an`, or `None` when the item has no
/// article.
fn item_body(item: &str) -> Option<Vec<&str>> {
    let mut words = words(item);
    match words.next() {
        Some("a") | Some("an") => Some(words.collect()),
        _ => None,
    }
}

/// Whether `body` is exactly `field`'s words in order.
///
/// Underscores may be written as spaces (`a screen rect`) or kept verbatim
/// (`a screen_rect`).
fn plain_names(field: &str, body: &[&str]) -> bool {
    body == segments(field).as_slice() || (body.len() == 1 && body[0] == field)
}

/// Whether `body` is exactly `field`'s words in order and ends with `flag`.
///
/// A boolean whose name already ends in `flag` does not repeat the marker, and
/// no other item may carry `flag`, so a page cannot describe three flags for a
/// result with one boolean.
///
/// A plain field named `<boolean>_flag` beside that boolean cannot be named:
/// the boolean's item body is exactly the plain field's segments, so one item
/// hits both fields and the page is rejected. The collision fails loudly, never
/// as a false pass.
fn flagged_names(field: &str, body: &[&str]) -> bool {
    let segments = segments(field);
    let needs_marker = segments.last() != Some(&"flag");
    let mut expected = segments;
    if needs_marker {
        expected.push("flag");
    }
    if body == expected.as_slice() {
        return true;
    }
    let mut verbatim = vec![field];
    if needs_marker {
        verbatim.push("flag");
    }
    body == verbatim.as_slice()
}

/// The items of the claim: split on `,`, and drop the conjunction `and` from
/// the last item only.
///
/// The word `and` inside an item is not a separator, so a field named `and`
/// stays nameable. A leading or interior `and` is not a conjunction either, so
/// it stays in the item and fails the field match instead of vanishing.
fn claimed_items(clause: &str) -> Vec<&str> {
    let mut items: Vec<&str> = clause.split(',').map(str::trim).collect();
    if let Some(last) = items.pop() {
        items.push(last.strip_prefix("and ").unwrap_or(last).trim());
    }
    items
}

fn sample(dismissible: bool) -> Interruption {
    Interruption {
        kind: InterruptionKind::Popup,
        rect: Rect::new(10, 20, 30, 40),
        dismissible,
    }
}

fn document() -> String {
    std::fs::read_to_string(DOC).expect("the page is committed")
}

/// Whether `text` is the canonical promise sentence.
///
/// ASCII case is ignored, so a sentence-case or upper-case page still passes;
/// every other character must match.
fn promise_is_canonical(text: &str) -> bool {
    text.eq_ignore_ascii_case(&format!("{PROMISE}."))
}

#[test]
fn the_privacy_section_names_exactly_the_fields_the_result_has() {
    let text = document();
    let page = normalize(privacy_section(&text));
    let dump = format!("{:?}", sample(false));
    let fields = top_level_fields(&dump);
    let field_names: Vec<&str> = fields.iter().map(|field| field.name.as_str()).collect();
    let booleans: Vec<&str> = fields
        .iter()
        .filter(|field| field.value == "true" || field.value == "false")
        .map(|field| field.name.as_str())
        .collect();
    assert_eq!(
        booleans.len(),
        1,
        "`Interruption` has one boolean field: {fields:?}"
    );

    let claim = page
        .strip_prefix(INTRO)
        .unwrap_or_else(|| panic!("the intro is the canonical sentence: {page}"))
        .strip_prefix(". ")
        .unwrap_or_else(|| panic!("the intro ends with a period: {page}"))
        .strip_prefix(CLAIM_START)
        .unwrap_or_else(|| panic!("the claim starts with {CLAIM_START:?}: {page}"));
    let (items_text, promise) = claim
        .split_once("; ")
        .unwrap_or_else(|| panic!("the claim ends with `; ` before the promise: {claim}"));
    assert!(
        promise_is_canonical(promise),
        "the promise is the canonical no-string sentence: {promise:?}"
    );
    assert!(
        !items_text.ends_with(',') && !items_text.ends_with(';'),
        "the items end with the last item, not a separator: {items_text:?}"
    );

    let items = claimed_items(items_text);
    assert_eq!(
        items.len(),
        fields.len(),
        "the page names one item per field: page {items:?} vs dump {field_names:?}"
    );

    let mut named = vec![false; field_names.len()];
    for item in &items {
        let body =
            item_body(item).unwrap_or_else(|| panic!("an item starts with `a` or `an`: {item:?}"));
        let hits: Vec<usize> = field_names
            .iter()
            .enumerate()
            .filter(|(_, field)| {
                if booleans.contains(field) {
                    flagged_names(field, &body)
                } else {
                    plain_names(field, &body)
                }
            })
            .map(|(index, _)| index)
            .collect();
        assert_eq!(hits.len(), 1, "an item names exactly one field: {item:?}");
        let index = hits[0];
        assert!(!named[index], "two items name one field: {item:?}");
        named[index] = true;
    }
    assert!(
        named.iter().all(|seen| *seen),
        "every field is named: {items:?}"
    );
}

#[test]
fn no_field_of_the_result_carries_a_string() {
    let dump = format!("{:?}", sample(true));
    for field in top_level_fields(&dump) {
        assert!(
            !holds_a_string(&field.value),
            "the page promises no string leaves the module, but `{}` holds one: {:?}",
            field.name,
            field.value
        );
    }
}

#[test]
fn field_matching_is_exact_and_flags_only_the_boolean() {
    // The article is stripped, so a field named `a` is nameable.
    assert_eq!(item_body("a a").as_deref(), Some(&["a"][..]));
    assert!(plain_names("a", &["a"]));

    // A longer name wins by exact equality: `a rect side` is `rect_side`, not
    // `side`, so item order cannot change which field an item names.
    assert!(plain_names("rect_side", &["rect", "side"]));
    assert!(!plain_names("side", &["rect", "side"]));
    assert!(flagged_names("side", &["side", "flag"]));
    assert!(!flagged_names("side", &["rect", "side", "flag"]));

    // Only the boolean's item ends with `flag`, and a word cannot repeat.
    assert!(!plain_names("kind", &["kind", "flag"]));
    assert!(!flagged_names(
        "dismissible",
        &["dismissible", "flag", "flag"]
    ));
    assert!(!plain_names("rect", &["rect", "rect", "rect"]));

    // A field named `and` is not split out of an item, and only the last item
    // may start with the conjunction.
    let items = claimed_items("a kind, a rect, and a and flag");
    assert_eq!(items, vec!["a kind", "a rect", "a and flag"]);
    assert!(flagged_names("and", &item_body("a and flag").unwrap()));
    let leading = claimed_items("and a kind, a rect, and a dismissible flag");
    assert_eq!(leading, vec!["and a kind", "a rect", "a dismissible flag"]);
    assert_eq!(item_body(leading[0]), None);

    // An empty part is kept, so a doubled or trailing comma cannot vanish.
    assert_eq!(
        claimed_items("a kind,, a rect"),
        vec!["a kind", "", "a rect"]
    );
    assert_eq!(claimed_items("a kind,"), vec!["a kind", ""]);

    // A field named `flag` is still nameable beside the boolean field.
    assert!(plain_names("flag", &["flag"]));
    assert!(flagged_names("dismissible", &["dismissible", "flag"]));

    // The underscore form names a field verbatim, and a boolean whose name
    // already ends in `flag` does not repeat the marker.
    assert!(plain_names("screen_rect", &["screen_rect"]));
    assert!(plain_names("screen_rect", &["screen", "rect"]));
    assert!(flagged_names("a_b", &["a_b", "flag"]));
    assert!(flagged_names("flag", &["flag"]));
    assert!(flagged_names("x_flag", &["x", "flag"]));
    assert!(flagged_names("x_flag", &["x_flag"]));
    assert!(!flagged_names("x_flag", &["x", "flag", "flag"]));

    // The promise ignores ASCII case and nothing else.
    assert!(promise_is_canonical(
        "no string leaves the module, so a detection dump cannot leak what is on screen."
    ));
    assert!(promise_is_canonical(
        "NO STRING LEAVES THE MODULE, SO A DETECTION DUMP CANNOT LEAK WHAT IS ON SCREEN."
    ));
    assert!(!promise_is_canonical(
        "no string leaves the module, so a detection dump cannot leak what is on the screen."
    ));
    assert!(!promise_is_canonical(
        "no strings leave the module, so a detection dump cannot leak what is on screen."
    ));
}
