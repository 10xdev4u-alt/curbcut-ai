//! Word spans for karaoke highlighting while reading aloud.
//!
//! A renderer needs a byte range to paint behind the word being spoken. This
//! module computes that range from the caller's text and the current sentence,
//! and [`Karaoke`] turns a stream of word-boundary offsets into the span to
//! highlight. It is the pure half: nothing here speaks, draws, or observes a
//! clock. See [`../../../docs/HIGHLIGHT.md`](../../../docs/HIGHLIGHT.md).
//!
//! Four rules hold:
//!
//! - **A word is a run of non-whitespace characters.** Words are separated by
//!   any Unicode whitespace. A script without spaces, such as Han text, is one
//!   word per sentence, which is the honest answer for whitespace-delimited
//!   highlighting rather than a guess at word segmentation.
//! - **A span is a byte offset into the caller's text.** The text is borrowed,
//!   never copied, and every span slices on a character boundary. A limit that
//!   ends inside a multi-byte character is clamped back, so a returned span is
//!   always a valid `&str` slice.
//! - **Nothing crosses the sentence limit.** [`word_spans`] starts and ends
//!   inside the limit it is given, and a word cut by the limit is truncated
//!   rather than extended.
//! - **Time only moves forward.** [`Karaoke::on_boundary`] ignores a repeated
//!   or earlier offset, so a duplicated or reordered engine event never moves
//!   the highlight backwards.

use crate::read::TextSpan;

/// The byte spans of the whitespace-delimited words inside `limit`.
///
/// The spans are in reading order, are absolute offsets into `text`, and lie
/// inside `limit` after both are clamped to `text`. A word that the limit cuts
/// is returned truncated: a limit that ends mid-word keeps the fragment up to
/// the limit, and a limit that starts mid-word starts with that fragment. The
/// text itself is borrowed and never copied.
///
/// An empty text, an empty limit, or a limit that starts past the end of the
/// text yields no span rather than a panic. A limit that only ends past the end
/// is clamped to the text.
pub fn word_spans(text: &str, limit: TextSpan) -> Vec<TextSpan> {
    let mut spans = Vec::new();
    let Some((start, end)) = clamp_to_chars(text, limit) else {
        return spans;
    };
    let slice = &text[start..end];
    let mut word_start: Option<usize> = None;
    for (at, ch) in slice.char_indices() {
        if ch.is_whitespace() {
            if let Some(offset) = word_start.take() {
                spans.push(TextSpan::new(start + offset, start + at));
            }
        } else if word_start.is_none() {
            word_start = Some(at);
        }
    }
    if let Some(offset) = word_start {
        spans.push(TextSpan::new(start + offset, end));
    }
    spans
}

/// The karaoke state for one sentence.
///
/// Construct it from the sentence's span, then feed it each word-boundary
/// offset the engine reports. It returns the span of the word that owns the
/// offset, or `None` when the offset is outside the limit, already seen, or in
/// the whitespace between words. It stores spans and one offset; it never
/// stores the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Karaoke {
    /// The words of the sentence, in reading order.
    spans: Vec<TextSpan>,
    /// The sentence the words belong to.
    limit: TextSpan,
    /// The last offset that was accepted, so time cannot move backwards.
    last: Option<usize>,
}

impl Karaoke {
    /// Creates the state for one sentence of `text`.
    ///
    /// `limit` is normally the span [`crate::read::ReadingCursor::next_sentence`]
    /// returned. It is clamped to `text` exactly as [`word_spans`] clamps it.
    pub fn new(text: &str, limit: TextSpan) -> Self {
        let limit = clamp_to_chars(text, limit).map_or_else(
            || TextSpan::new(0, 0),
            |(start, end)| TextSpan::new(start, end),
        );
        Self {
            spans: word_spans(text, limit),
            limit,
            last: None,
        }
    }

    /// The sentence limit that was accepted, clamped to the text.
    pub const fn limit(&self) -> TextSpan {
        self.limit
    }

    /// The number of words in the sentence.
    pub fn word_count(&self) -> usize {
        self.spans.len()
    }

    /// Returns the span of the word that contains `offset`.
    ///
    /// A repeated or backwards offset returns `None` and changes nothing, as
    /// does an offset outside the sentence limit or in the whitespace between
    /// two words. The returned span is always inside [`Karaoke::limit`].
    pub fn on_boundary(&mut self, offset: usize) -> Option<TextSpan> {
        if !self.limit.contains(offset) {
            return None;
        }
        if self.last.is_some_and(|last| offset <= last) {
            return None;
        }
        // Only an offset that lands on a word moves the watermark; a rejected
        // whitespace offset must leave every earlier word reachable.
        let found = self
            .spans
            .iter()
            .copied()
            .find(|span| span.contains(offset));
        if found.is_some() {
            self.last = Some(offset);
        }
        found
    }

    /// The span of every word in the sentence, in reading order.
    pub fn words(&self) -> &[TextSpan] {
        &self.spans
    }
}

impl Default for Karaoke {
    fn default() -> Self {
        Self {
            spans: Vec::new(),
            limit: TextSpan::new(0, 0),
            last: None,
        }
    }
}

/// Clamps `limit` to `text` and to character boundaries.
///
/// Returns `None` when the result covers no bytes, including when clamping the
/// end back would cross the start.
fn clamp_to_chars(text: &str, limit: TextSpan) -> Option<(usize, usize)> {
    let len = text.len();
    let mut start = limit.start().min(len);
    let mut end = limit.end().min(len);
    while start < len && !text.is_char_boundary(start) {
        start += 1;
    }
    while end > start && !text.is_char_boundary(end) {
        end -= 1;
    }
    if end <= start {
        None
    } else {
        Some((start, end))
    }
}

#[cfg(test)]
mod tests;
