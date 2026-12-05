//! Tests for text chunking.

use super::*;

fn kinds(chunks: &[TextChunk]) -> Vec<&'static str> {
    chunks.iter().map(|chunk| chunk.kind().as_str()).collect()
}

fn texts<'a>(chunks: &[TextChunk], source: &'a str) -> Vec<&'a str> {
    chunks.iter().map(|chunk| chunk.text(source)).collect()
}

fn ids(chunks: &[TextChunk]) -> Vec<u64> {
    chunks.iter().map(|chunk| chunk.id().get()).collect()
}

#[test]
fn kinds_are_named() {
    assert_eq!(ChunkKind::Heading.as_str(), "heading");
    assert_eq!(ChunkKind::ListItem.as_str(), "list-item");
    assert_eq!(ChunkKind::Table.as_str(), "table");
    assert_eq!(ChunkKind::Sentence.as_str(), "sentence");
    assert_eq!(ChunkKind::Clause.as_str(), "clause");
}

#[test]
fn an_empty_source_has_no_chunks() {
    assert!(chunk_text("").is_empty());
    assert!(chunk_text("\n\n").is_empty());
}

#[test]
fn a_single_sentence_is_one_chunk() {
    let source = "One sentence.";
    let chunks = chunk_text(source);
    assert_eq!(kinds(&chunks), vec!["sentence"]);
    assert_eq!(texts(&chunks, source), vec!["One sentence."]);
    assert_eq!(chunks[0].start(), 0);
    assert_eq!(chunks[0].end(), source.len());
    assert_eq!(chunks[0].len(), source.len());
    assert!(!chunks[0].is_empty());
}

#[test]
fn sentences_are_split_on_terminators() {
    let source = "One. Two! Three?";
    let chunks = chunk_text(source);
    assert_eq!(kinds(&chunks), vec!["sentence", "sentence", "sentence"]);
    assert_eq!(texts(&chunks, source), vec!["One.", "Two!", "Three?"]);
}

#[test]
fn a_sentence_ending_in_a_quote_keeps_the_quote() {
    let source = "She said \"Go.\" Then she left.";
    let chunks = chunk_text(source);
    assert_eq!(
        texts(&chunks, source),
        vec!["She said \"Go.\"", "Then she left."]
    );
}

#[test]
fn a_decimal_is_not_a_sentence_boundary() {
    let source = "Pi is 3.14 today.";
    let chunks = chunk_text(source);
    assert_eq!(texts(&chunks, source), vec!["Pi is 3.14 today."]);
}

#[test]
fn an_abbreviation_is_not_a_sentence_boundary() {
    let source = "We saw e.g. A bird.";
    let chunks = chunk_text(source);
    assert_eq!(texts(&chunks, source), vec!["We saw e.g. A bird."]);

    let source = "Dr. Smith left.";
    assert_eq!(texts(&chunk_text(source), source), vec!["Dr. Smith left."]);
}

#[test]
fn a_lowercase_word_after_a_period_is_not_a_boundary() {
    let source = "It is etc. really.";
    let chunks = chunk_text(source);
    assert_eq!(texts(&chunks, source), vec!["It is etc. really."]);
}

#[test]
fn headings_are_their_own_chunks() {
    let source = "# Title\n\nBody text.";
    let chunks = chunk_text(source);
    assert_eq!(kinds(&chunks), vec!["heading", "sentence"]);
    assert_eq!(texts(&chunks, source), vec!["# Title", "Body text."]);
}

#[test]
fn an_all_caps_line_is_a_heading() {
    let source = "WARNING\n\nRead this.";
    let chunks = chunk_text(source);
    assert_eq!(kinds(&chunks), vec!["heading", "sentence"]);
    assert_eq!(texts(&chunks, source), vec!["WARNING", "Read this."]);
}

#[test]
fn list_items_are_their_own_chunks() {
    let source = "- One\n- Two\n";
    let chunks = chunk_text(source);
    assert_eq!(kinds(&chunks), vec!["list-item", "list-item"]);
    assert_eq!(texts(&chunks, source), vec!["- One", "- Two"]);
}

#[test]
fn numbered_list_items_are_chunks() {
    let source = "1. One\n2) Two\n";
    let chunks = chunk_text(source);
    assert_eq!(kinds(&chunks), vec!["list-item", "list-item"]);
    assert_eq!(texts(&chunks, source), vec!["1. One", "2) Two"]);
}

#[test]
fn a_table_is_one_chunk() {
    let source = "| a | b |\n| --- | --- |\n| 1 | 2 |\n";
    let chunks = chunk_text(source);
    assert_eq!(kinds(&chunks), vec!["table"]);
    assert_eq!(chunks.len(), 1);
    let text = chunks[0].text(source);
    assert!(text.contains("| a | b |"));
    assert!(text.contains("| --- | --- |"));
    assert!(text.contains("| 1 | 2 |"));
}

#[test]
fn a_table_is_not_split_by_a_period_or_a_sentence() {
    let source = "| Item | Note |\n| --- | --- |\n| A | 3.14 is pi. |\n";
    let chunks = chunk_text(source);
    assert_eq!(kinds(&chunks), vec!["table"]);
    assert_eq!(chunks.len(), 1, "a table is never split across chunks");
}

#[test]
fn a_table_between_paragraphs_is_one_chunk() {
    let source = "Before.\n\n| a |\n| --- |\n\nAfter.";
    let chunks = chunk_text(source);
    assert_eq!(kinds(&chunks), vec!["sentence", "table", "sentence"]);
}

#[test]
fn a_paragraph_longer_than_one_line_is_split_into_sentences() {
    let source = "First line.\nSecond line.\n";
    let chunks = chunk_text(source);
    assert_eq!(kinds(&chunks), vec!["sentence", "sentence"]);
    assert_eq!(texts(&chunks, source), vec!["First line.", "Second line."]);
}

#[test]
fn chunk_ids_are_sequential_and_stable() {
    let source = "# Title\n\nOne. Two.\n\n- Item";
    let first = chunk_text(source);
    let second = chunk_text(source);
    assert_eq!(ids(&first), vec![0, 1, 2, 3]);
    assert_eq!(first, second, "chunking is deterministic");
}

#[test]
fn crlf_lines_are_handled() {
    let source = "One.\r\nTwo.\r\n";
    let chunks = chunk_text(source);
    assert_eq!(texts(&chunks, source), vec!["One.", "Two."]);
}

#[test]
fn a_trailing_newline_is_not_a_chunk() {
    let source = "One.\n";
    let chunks = chunk_text(source);
    assert_eq!(chunks.len(), 1);
    assert_eq!(chunks[0].end(), 4);
}

#[test]
fn a_paragraph_is_covered_by_its_sentences() {
    let source = "Alpha beta. Gamma delta! Epsilon?";
    let chunks = chunk_text(source);
    let joined: String = chunks
        .iter()
        .map(|chunk| chunk.text(source))
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(joined, source);
}

#[test]
fn clauses_are_split_on_punctuation() {
    let source = "One, two; three: four.";
    let chunks = split_clauses(source, 0, source.len(), 0);
    assert_eq!(kinds(&chunks), vec!["clause", "clause", "clause", "clause"]);
    assert_eq!(texts(&chunks, source), vec!["One", "two", "three", "four."]);
    assert_eq!(ids(&chunks), vec![0, 1, 2, 3]);
}

#[test]
fn clause_ids_continue_from_the_first_id() {
    let source = "One, two.";
    let chunks = split_clauses(source, 0, source.len(), 7);
    assert_eq!(ids(&chunks), vec![7, 8]);
}

#[test]
fn a_clause_break_needs_a_following_space() {
    let source = "One,two.";
    let chunks = split_clauses(source, 0, source.len(), 0);
    assert_eq!(chunks.len(), 1);
    assert_eq!(texts(&chunks, source), vec!["One,two."]);
}

#[test]
fn a_clause_does_not_split_a_number_or_a_time() {
    let source = "Pay 1,000 now.";
    let chunks = split_clauses(source, 0, source.len(), 0);
    assert_eq!(texts(&chunks, source), vec!["Pay 1,000 now."]);

    let source = "At 12:30, go.";
    let chunks = split_clauses(source, 0, source.len(), 0);
    assert_eq!(texts(&chunks, source), vec!["At 12:30", "go."]);
}

#[test]
fn clauses_use_a_subrange_of_the_source() {
    let source = "Noise. Alpha, beta. More.";
    let sentence_start = source.find("Alpha").expect("found");
    let sentence_end = sentence_start + source[sentence_start..].find('.').expect("found") + 1;
    let chunks = split_clauses(source, sentence_start, sentence_end, 2);
    assert_eq!(texts(&chunks, source), vec!["Alpha", "beta."]);
    assert_eq!(chunks[0].start(), sentence_start);
    assert_eq!(chunks[0].end(), sentence_start + "Alpha".len());
    assert_eq!(ids(&chunks), vec![2, 3]);
}

#[test]
fn an_empty_clause_is_skipped() {
    let source = "One, , two.";
    let chunks = split_clauses(source, 0, source.len(), 0);
    assert_eq!(texts(&chunks, source), vec!["One", "two."]);
}

#[test]
fn a_word_ending_in_an_abbreviation_is_still_a_boundary() {
    let source = "He aims. Then he rests.";
    let chunks = chunk_text(source);
    assert_eq!(texts(&chunks, source), vec!["He aims.", "Then he rests."]);
}

#[test]
fn a_digit_ending_sentence_followed_by_a_digit_starting_sentence_splits() {
    let source = "Version 2. 5 items follow.";
    let chunks = chunk_text(source);
    assert_eq!(
        texts(&chunks, source),
        vec!["Version 2.", "5 items follow."]
    );
}

#[test]
fn an_all_caps_list_item_is_a_list_item() {
    let source = "- IMPORTANT\n- URGENT\n";
    let chunks = chunk_text(source);
    assert_eq!(kinds(&chunks), vec!["list-item", "list-item"]);
    assert_eq!(texts(&chunks, source), vec!["- IMPORTANT", "- URGENT"]);
}

#[test]
fn a_unicode_lowercase_word_after_a_period_is_not_a_boundary() {
    let source = "Hi. élan vital.";
    let chunks = chunk_text(source);
    assert_eq!(texts(&chunks, source), vec!["Hi. élan vital."]);
}

#[test]
fn split_clauses_rejects_a_non_char_boundary() {
    let source = "héllo, world";
    assert!(split_clauses(source, 0, 2, 0).is_empty());
    assert!(split_clauses(source, 2, 12, 0).is_empty());
    assert!(split_clauses(source, 0, 20, 0).is_empty());
}

#[test]
fn an_indented_special_line_is_trimmed() {
    let source = "  # Title";
    let chunks = chunk_text(source);
    assert_eq!(texts(&chunks, source), vec!["# Title"]);
}

#[test]
fn the_documented_rules_match_the_code() {
    let doc = include_str!("../../../../docs/TEXT_CHUNKING.md");
    for word in ["chunk", "sentence", "clause", "table", "heading"] {
        assert!(
            doc.contains(word),
            "docs/TEXT_CHUNKING.md does not state `{word}`"
        );
    }
}

#[test]
fn an_initialism_does_not_split_a_sentence() {
    let source = "The U.S. President spoke today. It was brief.";
    let chunks = chunk_text(source);
    assert_eq!(
        texts(&chunks, source),
        vec!["The U.S. President spoke today.", "It was brief."]
    );

    let source = "A.B. testing. Next.";
    let chunks = chunk_text(source);
    assert_eq!(texts(&chunks, source), vec!["A.B. testing.", "Next."]);
}

#[test]
fn a_two_letter_initialism_does_not_split_a_sentence() {
    let source = "Ph.D. students. More.";
    let chunks = chunk_text(source);
    assert_eq!(texts(&chunks, source), vec!["Ph.D. students.", "More."]);
}

#[test]
fn the_sentence_ends_at_the_real_period_after_an_initialism() {
    let source = "The U.S. President spoke. Next item follows.";
    let chunks = chunk_text(source);
    assert_eq!(
        texts(&chunks, source),
        vec!["The U.S. President spoke.", "Next item follows."]
    );
}

#[test]
fn a_known_abbreviation_followed_by_a_capital_keeps_its_boundary() {
    let source = "Dr. Smith left. Then he slept.";
    let chunks = chunk_text(source);
    assert_eq!(
        texts(&chunks, source),
        vec!["Dr. Smith left.", "Then he slept."]
    );
}

#[test]
fn ordinary_sentence_splitting_is_unchanged() {
    let source = "Alpha. Beta! Gamma?";
    let chunks = chunk_text(source);
    assert_eq!(texts(&chunks, source), vec!["Alpha.", "Beta!", "Gamma?"]);
}

#[test]
fn chunks_stay_non_empty_and_non_overlapping_on_a_long_input() {
    let unit = "The U.S. President spoke today. It was brief. ";
    let repeats = 50_000 / unit.len() + 1;
    let source = unit.repeat(repeats);
    assert!(source.len() >= 50_000);

    let chunks = chunk_text(&source);
    assert_eq!(ids(&chunks), (0..chunks.len() as u64).collect::<Vec<_>>());
    let mut previous_end = 0_usize;
    for chunk in &chunks {
        assert!(!chunk.is_empty(), "no empty chunk");
        assert!(chunk.start() >= previous_end, "chunks do not overlap");
        assert!(
            source.get(chunk.start()..chunk.end()).is_some(),
            "char boundaries"
        );
        previous_end = chunk.end();
    }
    assert!(previous_end <= source.len());
}

#[test]
fn the_initialism_period_helper_matches_the_whole_run() {
    let text = "The U.S. President";
    let internal = text.find("U.").expect("found") + 1;
    let closing = text.find("S.").expect("found") + 1;
    assert!(is_initialism_period(text, internal));
    assert!(is_initialism_period(text, closing));

    let text = "Ph.D. students";
    let internal = text.find("Ph.").expect("found") + "Ph.".len() - 1;
    assert!(is_initialism_period(text, internal));
    let closing = text.find("D.").expect("found") + 1;
    assert!(
        !is_initialism_period(text, closing),
        "lowercase continuation"
    );

    assert!(!is_initialism_period("He aims. Then", 7));
    assert!(!is_initialism_period("Pi is 3.14 today.", 7));
}

#[test]
fn a_chunk_never_keeps_non_ascii_whitespace() {
    // A no-break space and an ideographic space are whitespace, so a chunk is
    // trimmed exactly as it is for an ASCII space. Before the fix the heading
    // and sentence chunks kept the invisible byte.
    let heading = "# Title\u{00A0}";
    assert_eq!(texts(&chunk_text(heading), heading), vec!["# Title"]);
    let ideographic = "# Title\u{3000}";
    assert_eq!(
        texts(&chunk_text(ideographic), ideographic),
        vec!["# Title"]
    );

    let item = "\u{00A0}- item";
    assert_eq!(texts(&chunk_text(item), item), vec!["- item"]);

    let sentence = "Hello world.\u{00A0}";
    let chunks = chunk_text(sentence);
    assert_eq!(texts(&chunks, sentence), vec!["Hello world."]);
    assert_eq!(chunks[0].len(), "Hello world.".len());
}

#[test]
fn a_sentence_starts_after_non_ascii_whitespace() {
    // "the next non-space character starts a new sentence" in the docs; a
    // no-break space and an ideographic space are spaces.
    for space in ['\u{00A0}', '\u{2003}', '\u{3000}'] {
        let source = format!("First sentence.{space}Second sentence.");
        let chunks = chunk_text(&source);
        assert_eq!(
            texts(&chunks, &source),
            vec!["First sentence.", "Second sentence."],
            "U+{:04X} must separate sentences",
            space as u32
        );
    }
}

#[test]
fn a_clause_breaks_after_non_ascii_whitespace() {
    // A clause excludes the punctuation that ends it, so the break shows as a
    // new chunk after the no-break space.
    let source = "alpha,\u{00A0}beta; gamma";
    let chunks = split_clauses(source, 0, source.len(), 0);
    assert_eq!(texts(&chunks, source), vec!["alpha", "beta", "gamma"]);
}

#[test]
fn a_number_group_is_not_broken_by_non_ascii_whitespace() {
    // `1,\u{00A0}000` is one number, so the comma is not a clause break.
    let source = "It grew 1,\u{00A0}000 today";
    let chunks = split_clauses(source, 0, source.len(), 0);
    assert_eq!(texts(&chunks, source), vec![source]);
}

#[test]
fn an_initialism_survives_non_ascii_whitespace() {
    // The closing period of `U.S.` is not the end of the sentence when a
    // capital word follows, and the gap between them may be any whitespace.
    let source = "The U.S.\u{00A0}President spoke today. It was brief.";
    let chunks = chunk_text(source);
    assert_eq!(
        texts(&chunks, source),
        vec!["The U.S.\u{00A0}President spoke today.", "It was brief."]
    );
}

#[test]
fn a_whitespace_only_range_has_no_clause() {
    // A chunk never consists of whitespace, so a no-break space alone is not a
    // clause.
    assert!(split_clauses("\u{00A0}", 0, 2, 0).is_empty());
    assert!(split_clauses("\u{3000}", 0, 3, 0).is_empty());
    assert!(chunk_text("\u{00A0}").is_empty());
}

#[test]
fn a_reversed_range_is_the_empty_chunk_at_start() {
    // `TextChunk::new` is public and documents no precondition, so a caller
    // that computes `end < start` must get an empty chunk, not a panic.
    // `TextSpan::new` in curbcut-tts already clamps the same way.
    let chunk = TextChunk::new(ChunkId(0), ChunkKind::Sentence, 10, 4);
    assert_eq!(chunk.len(), 0);
    assert!(chunk.is_empty());
    assert_eq!(chunk.start(), 10);
    assert_eq!(chunk.end(), 10);
    assert_eq!(chunk.text("0123456789abcdef"), "");
}

#[test]
fn an_ordered_range_is_unchanged() {
    let chunk = TextChunk::new(ChunkId(1), ChunkKind::Clause, 3, 7);
    assert_eq!(chunk.len(), 4);
    assert!(!chunk.is_empty());
    assert_eq!(chunk.text("0123456789"), "3456");
}
