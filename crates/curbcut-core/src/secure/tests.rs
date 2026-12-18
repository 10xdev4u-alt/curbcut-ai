//! Tests for the zeroizing buffers.

use super::*;

/// Words that `docs/SECURE_BUFFERS.md` must state, so the doc and the module
/// cannot drift apart.
#[test]
fn the_documented_rules_match_the_docs() {
    let doc = include_str!("../../../../docs/SECURE_BUFFERS.md");
    for word in [
        "GUARD_BYTE",
        "zeroize",
        "SecureBuffer",
        "SecureText",
        "length",
    ] {
        assert!(
            doc.contains(word),
            "docs/SECURE_BUFFERS.md does not state `{word}`"
        );
    }
}

#[test]
fn a_fresh_buffer_is_filled_with_the_guard_byte() {
    let buffer = SecureBuffer::new(8);
    assert_eq!(buffer.len(), 8);
    assert!(!buffer.is_empty());
    assert!(buffer.is_zeroized());
    assert!(buffer.as_slice().iter().all(|byte| *byte == GUARD_BYTE));
}

#[test]
fn from_slice_copies_the_bytes_and_is_not_zeroized_yet() {
    let buffer = SecureBuffer::from_slice(b"pixels");
    assert_eq!(buffer.as_slice(), b"pixels");
    assert_eq!(buffer.len(), 6);
    assert!(!buffer.is_zeroized());
}

#[test]
fn dropping_a_buffer_zeroizes_it() {
    reset_zeroized_on_drop();
    let buffer = SecureBuffer::from_slice(b"pixels");
    drop(buffer);
    assert_eq!(zeroized_on_drop(), 1, "dropping a buffer zeroizes it");
}

#[test]
fn zeroize_overwrites_the_bytes_in_place() {
    let mut buffer = SecureBuffer::from_slice(b"pixels");
    buffer.zeroize();
    assert!(buffer.is_zeroized());
    assert!(buffer.as_slice().iter().all(|byte| *byte == GUARD_BYTE));
}

#[test]
fn from_vec_takes_ownership_of_the_bytes() {
    let buffer = SecureBuffer::from_vec(vec![1, 2, 3]);
    assert_eq!(buffer.as_slice(), &[1, 2, 3]);
    assert!(!buffer.is_zeroized());
}

#[test]
fn as_mut_slice_writes_and_the_buffer_still_zeroizes_on_drop() {
    reset_zeroized_on_drop();
    let mut buffer = SecureBuffer::new(4);
    buffer.as_mut_slice().copy_from_slice(b"rgba");
    assert_eq!(buffer.as_slice(), b"rgba");
    drop(buffer);
    assert_eq!(zeroized_on_drop(), 1);
}

/// Builds a vector of `len` live bytes whose allocation still holds `spare`
/// bytes of the original content past the length.
fn truncated_bytes(original: &[u8], len: usize) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(original.len());
    bytes.extend_from_slice(original);
    bytes.truncate(len);
    assert!(bytes.capacity() > len, "the case needs spare capacity");
    bytes
}

#[test]
fn dropping_a_buffer_overwrites_the_spare_capacity() {
    reset_zeroized_bytes();
    let bytes = truncated_bytes(b"SECRET-TAIL", 6);
    let capacity = bytes.capacity();
    let buffer = SecureBuffer::from_vec(bytes);
    assert_eq!(buffer.len(), 6);
    drop(buffer);
    assert_eq!(
        zeroized_bytes(),
        capacity,
        "the spare capacity must be overwritten, not just the live bytes"
    );
}

#[test]
fn an_explicit_zeroize_overwrites_the_spare_capacity() {
    reset_zeroized_bytes();
    let bytes = truncated_bytes(b"SECRET-TAIL", 6);
    let capacity = bytes.capacity();
    let mut buffer = SecureBuffer::from_vec(bytes);
    buffer.zeroize();
    assert_eq!(zeroized_bytes(), capacity);
    assert!(buffer.is_zeroized());
}

#[test]
fn dropping_a_truncated_text_overwrites_the_spare_capacity() {
    reset_zeroized_bytes();
    let mut text = String::from("SECRET-TEXT-9F3A");
    text.truncate(6);
    let capacity = text.capacity();
    assert!(capacity > 6, "the case needs spare capacity");
    drop(SecureText::new(text));
    assert_eq!(zeroized_bytes(), capacity);
}

#[test]
fn a_text_buffer_round_trips_utf8() {
    let text = SecureText::new("héllo wörld");
    assert_eq!(text.as_str(), "héllo wörld");
    assert_eq!(text.len(), "héllo wörld".len());
    assert!(!text.is_empty());
    assert_eq!(text.as_bytes(), "héllo wörld".as_bytes());
    assert_eq!(text.as_ref(), "héllo wörld");
}

#[test]
fn an_empty_text_is_empty() {
    let text = SecureText::new(String::new());
    assert!(text.is_empty());
    assert_eq!(text.len(), 0);
    assert_eq!(text.as_str(), "");
}

#[test]
fn dropping_text_zeroizes_it() {
    reset_zeroized_on_drop();
    let text = SecureText::new("SCREEN-TEXT-9F3A");
    drop(text);
    assert_eq!(zeroized_on_drop(), 1, "dropping text zeroizes it");
}

#[test]
fn debug_prints_a_length_and_never_the_bytes() {
    let buffer = SecureBuffer::from_slice(b"SCREEN-TEXT-9F3A");
    let rendered = format!("{buffer:?}");
    assert!(rendered.contains("SecureBuffer"));
    assert!(rendered.contains("len"));
    assert!(rendered.contains("16"));
    assert!(
        !rendered.contains("SCREEN-TEXT"),
        "Debug must not leak bytes"
    );

    let text = SecureText::new("SCREEN-TEXT-9F3A");
    let rendered = format!("{text:?}");
    assert!(rendered.contains("SecureText"));
    assert!(rendered.contains("len"));
    assert!(rendered.contains("16"));
    assert!(
        !rendered.contains("SCREEN-TEXT"),
        "Debug must not leak text"
    );
}

/// The module documentation (the `//!` block) of `secure.rs`, on one line.
fn module_doc() -> String {
    include_str!("../secure.rs")
        .lines()
        .filter_map(|line| line.strip_prefix("//!"))
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(" ")
}

/// The paragraph of `docs/SECURE_BUFFERS.md` that introduces the two types,
/// with its line breaks collapsed.
fn types_paragraph() -> String {
    let doc = include_str!("../../../../docs/SECURE_BUFFERS.md");
    let start = doc
        .find("Both own a `Vec<u8>`")
        .expect("docs/SECURE_BUFFERS.md has the two-types paragraph");
    let end = doc[start..]
        .find("\n\n")
        .map_or(doc.len(), |index| start + index);
    doc[start..end]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// `SecureBuffer`'s `Debug` prints `len` and `zeroized`; `SecureText`'s prints
/// `len` only. The docs once said both print the length "and nothing else",
/// which was false for the buffer.
#[test]
fn a_buffer_debug_prints_the_zeroized_flag() {
    let buffer = SecureBuffer::from_slice(b"SCREEN-TEXT-9F3A");
    let rendered = format!("{buffer:?}");
    assert!(
        rendered.contains("zeroized: "),
        "`SecureBuffer`'s Debug prints the hygiene state, got `{rendered}`"
    );

    let text = SecureText::new("SCREEN-TEXT-9F3A");
    let rendered = format!("{text:?}");
    assert!(
        !rendered.contains("zeroized"),
        "`SecureText`'s Debug prints only its length, got `{rendered}`"
    );
}

#[test]
fn the_documents_say_what_each_debug_prints() {
    for (name, text) in [
        (
            "docs/SECURE_BUFFERS.md",
            include_str!("../../../../docs/SECURE_BUFFERS.md"),
        ),
        ("secure.rs", include_str!("../secure.rs")),
    ] {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            !text.contains("and nothing else"),
            "{name} says both `Debug` implementations print a length and nothing \
             else, but `SecureBuffer` also prints `zeroized`"
        );
    }

    let paragraph = types_paragraph();
    assert!(
        paragraph.contains("zeroized") && paragraph.contains("byte length"),
        "docs/SECURE_BUFFERS.md does not say that `SecureText` prints the byte \
         length and `SecureBuffer` also prints `zeroized`: `{paragraph}`"
    );

    let module = module_doc();
    assert!(
        module.contains("zeroized") && module.contains("metadata"),
        "the `secure` module doc does not name the metadata each `Debug` prints: \
         `{module}`"
    );
}

/// The `docs/ARCHITECTURE.md` bullet that describes the two secure buffers,
/// from its first line to the next bullet, with its line breaks collapsed.
fn architecture_buffers_bullet(text: &str) -> String {
    let mut taken = Vec::new();
    let mut started = false;
    for line in text.lines() {
        if !started {
            if line.contains("`SecureBuffer` is an owned byte buffer") {
                started = true;
                taken.push(line.trim_start_matches('-').trim());
            }
            continue;
        }
        if line.starts_with("- ") || line.trim().is_empty() {
            break;
        }
        taken.push(line.trim());
    }
    assert!(started, "docs/ARCHITECTURE.md describes the secure buffers");
    taken.join(" ")
}

/// `docs/SECURE_BUFFERS.md` and `docs/ARCHITECTURE.md` must give the same
/// `Debug` spec: a length, and for `SecureBuffer` the `zeroized` flag.
#[test]
fn the_architecture_doc_names_the_zeroized_flag_too() {
    let architecture = include_str!("../../../../docs/ARCHITECTURE.md");
    let bullet = architecture_buffers_bullet(architecture);
    assert!(
        bullet.contains("zeroized"),
        "docs/ARCHITECTURE.md says `Debug` prints a length and omits \
         `SecureBuffer`'s `zeroized` flag, which `docs/SECURE_BUFFERS.md` \
         names: `{bullet}`"
    );
    assert!(
        bullet.contains("length"),
        "docs/ARCHITECTURE.md no longer says `Debug` prints a length: `{bullet}`"
    );
}

#[test]
fn clones_drop_independently() {
    reset_zeroized_on_drop();
    let buffer = SecureBuffer::from_slice(b"pixels");
    let clone = buffer.clone();
    drop(buffer);
    assert_eq!(zeroized_on_drop(), 1);
    drop(clone);
    assert_eq!(zeroized_on_drop(), 2);
}

#[test]
fn equality_compares_the_bytes() {
    assert_eq!(
        SecureBuffer::from_slice(b"a"),
        SecureBuffer::from_slice(b"a")
    );
    assert_ne!(
        SecureBuffer::from_slice(b"a"),
        SecureBuffer::from_slice(b"b")
    );
    assert_eq!(SecureText::new("a"), SecureText::new("a"));
    assert_ne!(SecureText::new("a"), SecureText::new("b"));
}
