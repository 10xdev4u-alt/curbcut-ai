# curbcut-tts

TTS abstraction, audio focus, voice command grammar, reading position, and word highlighting.

## Status

The speech abstraction is implemented: `TtsEngine` is the adapter
trait, `ScriptEngine` is the always-available local fallback, and
`FallbackChain` skips engines that are unavailable, over the start
budget, or on the network. `VoiceCatalog` gates downloads behind an
opt-in and `AudioFocus` is a single-holder state machine. The voice
command grammar matches the longest catalog phrase on a word boundary,
renders the "what can I say?" panel, and `PushToTalk` is a hold-or-
toggle microphone state machine. `Coexistence` is the arbiter with a
screen reader: `ScreenReader` reports off/listening/speaking,
`Ducking` is pause (the default) or a clamped duck level, and the
arbiter never sounds over an announcement, holds rather than drops a
request, and resumes it when the reader goes quiet. `simulate` runs a
one-hour schedule and counts every overlap. `ReadingCursor` reads the
current selection or reads from the pointer one sentence at a time,
keeps the position across a stop and resume, and stores offsets only.
`word_spans` returns the byte span of every whitespace-delimited word
inside a sentence, and `Karaoke` turns a word-boundary offset into the
span to paint and ignores a repeated or earlier offset. No adapter
reports word-boundary events yet, so end-to-end alignment is
unmeasured; this is the pure half only.
See
[`../../docs/SPEECH.md`](../../docs/SPEECH.md),
[`../../docs/VOICE_COMMANDS.md`](../../docs/VOICE_COMMANDS.md),
[`../../docs/COEXISTENCE.md`](../../docs/COEXISTENCE.md),
[`../../docs/READING_POSITION.md`](../../docs/READING_POSITION.md), and
[`../../docs/HIGHLIGHT.md`](../../docs/HIGHLIGHT.md).

## Build and test

```bash
cargo test -p curbcut-tts
cargo clippy -p curbcut-tts --all-targets -- -D warnings
```

## Privacy

This crate must never log screen content, OCR text, or raw accessibility strings.
Counts and hashes only.
