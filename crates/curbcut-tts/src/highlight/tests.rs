//! Tests for word highlighting.

use super::*;
use curbcut_core::prop::{self, Rng, DEFAULT_CASES};

#[test]
fn the_documented_rules_match_the_docs() {
    let doc = include_str!("../../../../docs/HIGHLIGHT.md");
    for phrase in [
        "whitespace",
        "byte offset",
        "sentence limit",
        "backwards",
        "adapter reports word-boundary events",
        "unmeasured",
    ] {
        assert!(
            doc.contains(phrase),
            "docs/HIGHLIGHT.md does not state `{phrase}`"
        );
    }
}

/// The exact span of the `index`th word in `"word ".repeat(500)`.
fn sample_word(index: usize) -> TextSpan {
    let start = index * 5;
    TextSpan::new(start, start + 4)
}

#[test]
fn every_word_start_returns_that_word_with_no_drift() {
    let text = "word ".repeat(500);
    let mut karaoke = Karaoke::new(&text, TextSpan::new(0, text.len()));
    let mut starts = 0;
    let mut mids = 0;
    for index in 0..500 {
        let expected = sample_word(index);
        let at_start = karaoke
            .on_boundary(expected.start())
            .expect("every word start has a span");
        assert_eq!(
            at_start, expected,
            "word {index} drifted at its start: got {at_start:?}"
        );
        assert_eq!(&text[at_start.start()..at_start.end()], "word");
        starts += 1;

        let mid = expected.start() + 2;
        let at_mid = karaoke
            .on_boundary(mid)
            .expect("a mid-word offset belongs to the same word");
        assert_eq!(
            at_mid, expected,
            "word {index} drifted on a mid-word offset: got {at_mid:?}"
        );
        assert_eq!(&text[at_mid.start()..at_mid.end()], "word");
        mids += 1;
    }
    assert_eq!(starts, 500);
    assert_eq!(mids, 500);
    assert_eq!(karaoke.word_count(), 500);
    assert_eq!(karaoke.words().len(), 500);
    assert_eq!(karaoke.words()[0], sample_word(0));
    assert_eq!(karaoke.words()[499], sample_word(499));
}

#[test]
fn all_500_words_are_returned_in_order() {
    let text = "word ".repeat(500);
    let spans = word_spans(&text, TextSpan::new(0, text.len()));
    assert_eq!(spans.len(), 500);
    for (index, span) in spans.iter().enumerate() {
        assert_eq!(*span, sample_word(index), "word {index} is out of order");
        assert_eq!(&text[span.start()..span.end()], "word");
    }
}

#[test]
fn a_repeated_offset_is_ignored() {
    let text = "alpha beta gamma";
    let mut karaoke = Karaoke::new(text, TextSpan::new(0, text.len()));

    let first = karaoke.on_boundary(0).expect("the first word");
    assert_eq!(&text[first.start()..first.end()], "alpha");
    assert_eq!(karaoke.on_boundary(0), None);
    assert_eq!(
        karaoke.on_boundary(1),
        Some(first),
        "a later offset inside the word still belongs to it"
    );
    assert_eq!(
        karaoke.on_boundary(5),
        None,
        "5 is whitespace between the words"
    );
}

#[test]
fn a_backwards_offset_is_ignored() {
    let text = "alpha beta gamma";
    let mut karaoke = Karaoke::new(text, TextSpan::new(0, text.len()));

    assert_eq!(karaoke.on_boundary(6), Some(TextSpan::new(6, 10)));
    assert_eq!(karaoke.on_boundary(5), None);
    assert_eq!(karaoke.on_boundary(0), None);
    assert_eq!(
        karaoke.on_boundary(11),
        Some(TextSpan::new(11, 16)),
        "a forward offset after an ignored one still works"
    );
}

#[test]
fn an_offset_in_whitespace_has_no_word() {
    let text = "alpha  beta";
    let mut karaoke = Karaoke::new(text, TextSpan::new(0, text.len()));
    assert_eq!(karaoke.on_boundary(5), None);
    assert_eq!(karaoke.on_boundary(6), None);
    assert_eq!(karaoke.on_boundary(7), Some(TextSpan::new(7, 11)));
}

#[test]
fn a_rejected_whitespace_offset_does_not_hide_an_earlier_word() {
    let text = "ab cd ef";
    let mut karaoke = Karaoke::new(text, TextSpan::new(0, text.len()));
    assert_eq!(karaoke.on_boundary(0), Some(TextSpan::new(0, 2)));
    // The space before "ef" is not a word: it must not consume the ordering
    // watermark, or "cd" could never be highlighted again.
    assert_eq!(karaoke.on_boundary(5), None);
    assert_eq!(karaoke.on_boundary(3), Some(TextSpan::new(3, 5)));
    assert_eq!(karaoke.on_boundary(4), Some(TextSpan::new(3, 5)));
}

#[test]
fn an_offset_outside_the_limit_is_ignored() {
    let text = "alpha beta";
    let mut karaoke = Karaoke::new(text, TextSpan::new(0, 5));

    assert_eq!(karaoke.limit(), TextSpan::new(0, 5));
    assert_eq!(karaoke.on_boundary(6), None);
    assert_eq!(
        karaoke.on_boundary(0),
        Some(TextSpan::new(0, 5)),
        "an out-of-limit offset must not consume the ordering state"
    );
    assert_eq!(karaoke.on_boundary(0), None);
}

#[test]
fn multi_byte_text_never_yields_an_invalid_slice() {
    let cases = [
        "héllo wörld",
        "café ☕ bar",
        "你好世界",
        "こんにちは 世界",
        "👋 hi 👋",
        "naïve façade — résumé",
        "e\u{301} t\u{301}",
    ];
    for text in cases {
        let limit = TextSpan::new(0, text.len());
        let spans = word_spans(text, limit);
        assert!(!spans.is_empty(), "no word in a non-empty text");
        for span in spans {
            let slice = text
                .get(span.start()..span.end())
                .expect("a span must slice on a character boundary");
            assert!(!slice.is_empty());
            assert!(
                !slice.chars().any(char::is_whitespace),
                "a word span must not contain whitespace"
            );
        }

        let mut karaoke = Karaoke::new(text, limit);
        for offset in 0..=text.len() {
            let _ = karaoke.on_boundary(offset);
        }
    }
}

#[test]
fn an_empty_text_has_no_words() {
    let spans = word_spans("", TextSpan::new(0, 0));
    assert!(spans.is_empty());
    assert!(word_spans("", TextSpan::new(0, 40)).is_empty());

    let mut karaoke = Karaoke::new("", TextSpan::new(0, 0));
    assert_eq!(karaoke.word_count(), 0);
    assert_eq!(karaoke.limit(), TextSpan::new(0, 0));
    assert_eq!(karaoke.on_boundary(0), None);

    let default = Karaoke::default();
    assert_eq!(default.word_count(), 0);
    assert_eq!(default.limit(), TextSpan::new(0, 0));
    assert!(default.words().is_empty());
}

#[test]
fn one_word_is_one_span() {
    let text = "hello";
    let spans = word_spans(text, TextSpan::new(0, text.len()));
    assert_eq!(spans, vec![TextSpan::new(0, 5)]);

    let mut karaoke = Karaoke::new(text, TextSpan::new(0, text.len()));
    assert_eq!(karaoke.on_boundary(0), Some(TextSpan::new(0, 5)));
    assert_eq!(karaoke.on_boundary(4), Some(TextSpan::new(0, 5)));
    assert_eq!(
        karaoke.on_boundary(5),
        None,
        "the limit is half-open at its end"
    );
}

#[test]
fn a_limit_that_ends_mid_word_is_truncated() {
    let text = "hello world";
    let spans = word_spans(text, TextSpan::new(0, 8));
    assert_eq!(spans, vec![TextSpan::new(0, 5), TextSpan::new(6, 8)]);
    assert_eq!(&text[spans[1].start()..spans[1].end()], "wo");
    for span in spans {
        assert!(span.end() <= 8);
    }
}

#[test]
fn a_limit_that_starts_mid_word_is_truncated() {
    let text = "hello world";
    let spans = word_spans(text, TextSpan::new(3, 11));
    assert_eq!(spans, vec![TextSpan::new(3, 5), TextSpan::new(6, 11)]);
    assert_eq!(&text[spans[0].start()..spans[0].end()], "lo");
}

#[test]
fn a_limit_that_ends_mid_character_is_clamped_back() {
    let text = "café";
    let spans = word_spans(text, TextSpan::new(0, 4));
    assert_eq!(spans, vec![TextSpan::new(0, 3)]);
    assert_eq!(&text[spans[0].start()..spans[0].end()], "caf");
    assert_eq!(word_spans(text, TextSpan::new(0, 4))[0].end(), 3);
}

#[test]
fn a_limit_past_the_end_is_clamped_to_the_text() {
    let text = "alpha beta";
    let spans = word_spans(text, TextSpan::new(0, 10_000));
    assert_eq!(spans, vec![TextSpan::new(0, 5), TextSpan::new(6, 10)]);
    assert!(word_spans(text, TextSpan::new(10_000, 20_000)).is_empty());
}

#[test]
fn words_never_include_whitespace() {
    let text = "  alpha\tbeta\n gamma  ";
    let spans = word_spans(text, TextSpan::new(0, text.len()));
    assert_eq!(spans.len(), 3);
    for span in spans {
        let slice = &text[span.start()..span.end()];
        assert!(!slice.chars().any(char::is_whitespace), "got {slice:?}");
    }
}

/// A random limit over a fixed multi-script text.
fn random_limit(rng: &mut Rng, len: usize) -> TextSpan {
    let start = rng.between(0, len as u64 + 4) as usize;
    let end = rng.between(0, len as u64 + 4) as usize;
    TextSpan::new(start, end)
}

#[test]
fn random_offsets_never_return_a_span_outside_the_limit() {
    let text = "hello wörld 你好 👋 café\tnaïve\nend";
    let len = text.len();
    let cases = prop::case_budget("CURBCUT_PROP_CASES", DEFAULT_CASES);
    let mut accepted = 0_u64;
    let mut spans_seen = 0_u64;
    prop::run(0x0770_0000, cases, |rng, _| {
        let limit = random_limit(rng, len);
        let spans = word_spans(text, limit);
        for span in &spans {
            let Some(slice) = text.get(span.start()..span.end()) else {
                return Err("word_spans returned a span on a non-boundary".to_string());
            };
            if slice.is_empty() {
                return Err("word_spans returned an empty span".to_string());
            }
            if slice.chars().any(char::is_whitespace) {
                return Err("word_spans returned whitespace inside a word".to_string());
            }
            if span.start() < limit.start() || span.end() > limit.end() {
                return Err("word_spans crossed the sentence limit".to_string());
            }
            spans_seen += 1;
        }

        let mut karaoke = Karaoke::new(text, limit);
        let clamped = karaoke.limit();
        for _ in 0..8 {
            let offset = rng.between(0, len as u64) as usize;
            let Some(span) = karaoke.on_boundary(offset) else {
                continue;
            };
            if !span.contains(offset) {
                return Err("on_boundary returned a span that omits its offset".to_string());
            }
            if text.get(span.start()..span.end()).is_none() {
                return Err("on_boundary returned a non-boundary span".to_string());
            }
            if span.start() < clamped.start() || span.end() > clamped.end() {
                return Err("on_boundary crossed the sentence limit".to_string());
            }
            accepted += 1;
        }
        Ok(())
    })
    .expect("random limits and offsets stay inside the sentence");

    if cases > 0 {
        assert!(spans_seen > 0, "the property never exercised a word span");
        assert!(accepted > 0, "the property never exercised a boundary");
    }
}
