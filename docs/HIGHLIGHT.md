# Word highlighting

`crates/curbcut-tts/src/highlight.rs` computes the byte span of the word being
spoken so the overlay can paint karaoke highlighting while reading aloud.
`CC-077`.

The setting already exists: `read_aloud.highlight = "word"` is the default in
`crates/curbcut-core/src/config.rs`, and `docs/CONFIG_SCHEMA.md` documents
`none`, `word`, and `line`. This module is the pure half behind that setting.
It does not speak, draw, or read a clock.

## Rules

1. **A word is a run of non-whitespace characters.** Words are separated by any
   Unicode whitespace. A script that does not use spaces, such as Han text, is
   one word for the whole sentence. That is the truthful result for
   whitespace-delimited highlighting, not a claim to segment every script.
2. **A span is a byte offset into the caller's text.** Offsets are absolute and
   half-open, matching `TextSpan` and the reading cursor. The text is borrowed
   and never copied, and a returned span always slices on a character boundary.
3. **Nothing crosses the sentence limit.** `word_spans` starts and ends inside
   the limit it is given. A word cut by the limit is truncated at the limit
   rather than extended past it.
4. **Time only moves forward.** `Karaoke::on_boundary` accepts a word-boundary
   offset that is later than the last accepted one. A repeated or earlier
   offset returns `None` and changes nothing, so a duplicated or reordered
   engine event cannot move the highlight backwards.
5. **Only offsets leave the module.** Spans and counts are stored; `Karaoke`
   never keeps the text, and its `Debug` output is offsets only.

## Boundaries

`word_spans(text, limit)` returns the words in reading order. Both ends of the
limit are clamped to the text, and a limit end inside a multi-byte character is
moved back to the previous character boundary, so the returned spans are always
valid slices. A limit that ends mid-word keeps the fragment up to the limit; a
limit that starts mid-word starts with that fragment. The alternative, dropping
a partial word, would silently lose a highlight the reader can see.

`Karaoke::new(text, limit)` is the state for one sentence, normally the span
`ReadingCursor::next_sentence` returned. `on_boundary(offset)` returns the word
containing the offset, or `None` in three cases: the offset is outside the
limit, the offset is not later than the last accepted one, or the offset lands
in the whitespace between two words. A new sentence is a new `Karaoke`, so the
ordering rule never carries across a sentence.

## Limitation

No adapter reports word-boundary events yet. The engines in
`crates/curbcut-tts/src/engine.rs` produce audio and a duration, not per-word
timings, so nothing feeds `Karaoke` a boundary in a running build. End-to-end
alignment between the spoken word and the painted span is therefore
**unmeasured**. What exists and is tested is the span computation and the
ordering rule above. Until an engine adapter reports boundaries, a user who sets
`highlight = "word"` gets spans computed only when a caller supplies offsets;
the setting alone is not a visible highlight.

This is also not a claim of accuracy across scripts. Latin text with spaces is
the case the rules describe; Han, Japanese, and other unspaced scripts collapse
to one span per sentence by rule 1.
