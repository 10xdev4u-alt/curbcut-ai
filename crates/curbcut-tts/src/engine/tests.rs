//! Tests for the speech engine abstraction.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use super::*;
use crate::voice::{VoiceId, VoiceSource};

fn voice() -> VoiceId {
    VoiceId::new("piper-en")
}

fn utterance(text: &str) -> Utterance {
    Utterance::new(text, voice())
}

/// A configurable engine for chain tests.
struct StubEngine {
    name: &'static str,
    available: bool,
    latency: u64,
    network: bool,
    outcome: Result<SpeechAudio, SpeechError>,
}

impl TtsEngine for StubEngine {
    fn name(&self) -> &'static str {
        self.name
    }

    fn kind(&self) -> EngineKind {
        EngineKind::Remote
    }

    fn is_available(&self) -> bool {
        self.available
    }

    fn start_latency_ms(&self) -> u64 {
        self.latency
    }

    fn uses_network(&self) -> bool {
        self.network
    }

    fn synthesize(&self, _utterance: &Utterance) -> Result<SpeechAudio, SpeechError> {
        self.outcome.clone()
    }
}

fn ok(hash: u64) -> Result<SpeechAudio, SpeechError> {
    Ok(SpeechAudio::new(22_050, 500, hash))
}

/// An engine whose availability changes between probes.
struct FlakyEngine {
    calls: AtomicUsize,
}

impl TtsEngine for FlakyEngine {
    fn name(&self) -> &'static str {
        "flaky"
    }

    fn kind(&self) -> EngineKind {
        EngineKind::Remote
    }

    fn is_available(&self) -> bool {
        // Unavailable to the candidate pass, available to a second probe.
        self.calls.fetch_add(1, Ordering::SeqCst) >= 1
    }

    fn start_latency_ms(&self) -> u64 {
        1
    }

    fn uses_network(&self) -> bool {
        false
    }

    fn synthesize(&self, _utterance: &Utterance) -> Result<SpeechAudio, SpeechError> {
        ok(1)
    }
}

#[test]
fn an_utterance_holds_its_fields() {
    let speech = utterance("hello there")
        .with_id(UtteranceId(7))
        .with_rate(2.0)
        .with_priority(Priority::High);

    assert_eq!(speech.id().get(), 7);
    assert_eq!(speech.text(), "hello there");
    assert_eq!(speech.voice(), &voice());
    assert_eq!(speech.rate(), 2.0);
    assert_eq!(speech.priority(), Priority::High);
    assert_eq!(speech.priority().as_str(), "high");
    assert!(!speech.is_empty());
    assert_eq!(speech.len_bytes(), 11);
}

#[test]
fn the_rate_is_clamped() {
    assert_eq!(utterance("a").with_rate(0.1).rate(), 0.5);
    assert_eq!(utterance("a").with_rate(9.0).rate(), 2.0);
    assert_eq!(utterance("a").with_rate(1.25).rate(), 1.25);
}

#[test]
fn a_nan_rate_falls_back_to_the_default() {
    // `f32::clamp` passes NaN, so the documented `0.5..=2.0` range did not
    // hold and every engine received a non-finite rate.
    assert_eq!(utterance("two words").with_rate(f32::NAN).rate(), 1.0);
    assert_eq!(utterance("two words").with_rate(f32::INFINITY).rate(), 2.0);
    assert_eq!(
        utterance("two words").with_rate(f32::NEG_INFINITY).rate(),
        0.5
    );

    // The script engine's duration for a NaN rate is the 1.0-rate duration.
    let engine = ScriptEngine::new();
    let at_one = engine.synthesize(&utterance("two words")).expect("audio");
    let at_nan = engine
        .synthesize(&utterance("two words").with_rate(f32::NAN))
        .expect("audio");
    assert_eq!(at_nan.duration_ms(), at_one.duration_ms());
}

#[test]
fn the_duration_normalises_a_non_finite_rate() {
    // `with_rate` maps NaN to 1.0, so this branch is defensive. Keep it, and
    // prove it: without it a NaN rate would cast to 0 and the clamp would
    // treat it as 0.5x, doubling the duration instead of staying neutral.
    assert_eq!(
        fallback_duration_ms(2, f32::NAN),
        fallback_duration_ms(2, 1.0)
    );
    assert_eq!(
        fallback_duration_ms(2, f32::INFINITY),
        fallback_duration_ms(2, 1.0)
    );
}

#[test]
fn an_empty_utterance_is_recognised() {
    assert!(utterance("").is_empty());
    assert!(utterance("   \n ").is_empty());
    assert!(!utterance("a").is_empty());
}

#[test]
fn the_content_hash_is_stable() {
    assert_eq!(
        utterance("same").content_hash(),
        utterance("same").content_hash()
    );
    assert_ne!(
        utterance("same").content_hash(),
        utterance("different").content_hash()
    );
}

#[test]
fn an_utterance_is_redacted_in_logs() {
    let speech = utterance("alpha-bravo-charlie");
    let summary = speech.describe();

    assert_eq!(
        summary,
        format!(
            "utterance 0 ({} bytes, hash {})",
            speech.len_bytes(),
            speech.content_hash()
        )
    );
    assert!(!summary.contains("alpha-bravo-charlie"));

    let debug = format!("{speech:?}");
    assert!(!debug.contains("alpha-bravo-charlie"));
    assert!(debug.contains("<redacted>"));
}

#[test]
fn engine_kinds_are_described() {
    assert_eq!(EngineKind::Piper.as_str(), "piper");
    assert!(EngineKind::Piper.is_local());
    assert!(!EngineKind::Remote.is_local());
    assert!(EngineKind::Piper.requires_voice_download());
    assert!(!EngineKind::Script.requires_voice_download());
}

#[test]
fn default_voice_sources_map_engines() {
    assert_eq!(
        default_voice_source(EngineKind::Piper),
        Some(VoiceSource::Piper)
    );
    assert_eq!(
        default_voice_source(EngineKind::Sapi),
        Some(VoiceSource::Sapi)
    );
    assert_eq!(default_voice_source(EngineKind::Script), None);
}

#[test]
fn the_budget_defaults_to_fifty_milliseconds() {
    assert_eq!(LatencyBudget::DEFAULT_MAX_START_MS, 50);
    assert_eq!(LatencyBudget::default().max_start_ms(), 50);
    assert!(LatencyBudget::default().allows(50));
    assert!(!LatencyBudget::default().allows(51));
    assert!(LatencyBudget::new(5).allows(5));
}

#[test]
fn the_script_engine_is_the_instant_local_fallback() {
    let engine = ScriptEngine::new();

    assert_eq!(engine.name(), "script");
    assert_eq!(engine.kind(), EngineKind::Script);
    assert!(engine.is_available());
    assert_eq!(engine.start_latency_ms(), 5);
    assert!(!engine.uses_network());
    assert!(LatencyBudget::default().allows(engine.start_latency_ms()));
}

#[test]
fn the_script_engine_synthesizes_a_handle() {
    let engine = ScriptEngine::new();
    let speech = utterance("one two three");

    let audio = engine.synthesize(&speech).expect("it synthesizes");
    assert_eq!(audio.sample_rate_hz(), 22_050);
    assert_eq!(audio.duration_ms(), 240, "120 ms plus 40 ms per word");
    assert_eq!(audio.content_hash(), speech.content_hash());

    assert_eq!(engine.synthesize(&utterance("")), Err(SpeechError::Empty));
}

#[test]
fn a_higher_rate_shortens_the_fallback() {
    let engine = ScriptEngine::new();
    let speech = utterance("one two three");

    let slow = engine
        .synthesize(&speech.clone().with_rate(0.5))
        .expect("it synthesizes")
        .duration_ms();
    let normal = engine
        .synthesize(&speech.clone().with_rate(1.0))
        .expect("it synthesizes")
        .duration_ms();
    let fast = engine
        .synthesize(&speech.clone().with_rate(2.0))
        .expect("it synthesizes")
        .duration_ms();

    assert_eq!(slow, 480, "half rate doubles the 240 ms base");
    assert_eq!(normal, 240, "120 ms plus 40 ms per word at 1.0");
    assert_eq!(fast, 120, "double rate halves the 240 ms base");
    assert!(slow > normal, "a slower rate takes longer");
    assert!(normal > fast, "a faster rate takes less time");
}

#[test]
fn the_fallback_rate_clamps_at_both_ends() {
    let engine = ScriptEngine::new();
    let speech = utterance("one two three");

    let below = engine
        .synthesize(&speech.clone().with_rate(0.1))
        .expect("it synthesizes");
    let floor = engine
        .synthesize(&speech.clone().with_rate(0.5))
        .expect("it synthesizes");
    let ceiling = engine
        .synthesize(&speech.clone().with_rate(2.0))
        .expect("it synthesizes");
    let above = engine
        .synthesize(&speech.clone().with_rate(9.0))
        .expect("it synthesizes");

    assert_eq!(below.duration_ms(), floor.duration_ms());
    assert_eq!(above.duration_ms(), ceiling.duration_ms());
    assert_eq!(
        floor.duration_ms(),
        480,
        "the slowest rate doubles the base"
    );
    assert_eq!(
        ceiling.duration_ms(),
        120,
        "the fastest rate halves the base"
    );
}

#[test]
fn the_fallback_duration_counts_words_not_bytes() {
    let engine = ScriptEngine::new();

    let one = engine
        .synthesize(&utterance("日本語"))
        .expect("it synthesizes");
    assert_eq!(
        one.duration_ms(),
        160,
        "one word at 1.0, however many bytes"
    );

    let speech = utterance("héllo wörld 日本語");
    assert!(speech.len_bytes() > 3, "the text really is multi-byte");
    let three = engine.synthesize(&speech).expect("it synthesizes");
    assert_eq!(
        three.duration_ms(),
        240,
        "three words, whatever their bytes"
    );
}

#[test]
fn a_very_long_utterance_does_not_overflow() {
    let engine = ScriptEngine::new();
    let text = "word ".repeat(10_000);
    let speech = utterance(&text);

    let normal = engine.synthesize(&speech).expect("it synthesizes");
    assert_eq!(
        normal.duration_ms(),
        400_120,
        "120 ms plus 40 ms for 10 000 words"
    );

    let fast = engine
        .synthesize(&speech.clone().with_rate(2.0))
        .expect("it synthesizes");
    assert_eq!(fast.duration_ms(), 200_060);
}

#[test]
fn an_utterance_with_no_words_keeps_the_lead_in() {
    assert_eq!(fallback_duration_ms(0, 1.0), 120, "the base with no words");
    assert_eq!(fallback_duration_ms(0, 0.5), 240);
    assert_eq!(fallback_duration_ms(0, 2.0), 60);
}

#[test]
fn a_saturated_word_count_clamps_instead_of_overflowing() {
    for rate in [0.5, 1.0, 2.0] {
        let duration = fallback_duration_ms(u64::MAX, rate);
        assert!(duration > 0, "saturation still yields a duration");
    }

    assert_eq!(fallback_duration_ms(u64::MAX, 0.5), u64::MAX / 500);
    assert_eq!(fallback_duration_ms(u64::MAX, 1.0), u64::MAX / 1_000);
    assert_eq!(fallback_duration_ms(u64::MAX, 2.0), u64::MAX / 2_000);
}

#[test]
fn a_non_finite_rate_does_not_panic() {
    for rate in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(fallback_duration_ms(3, rate) > 0);
    }
}

#[test]
fn an_empty_chain_has_no_engine() {
    let chain = FallbackChain::new(Vec::new());
    assert_eq!(chain.engine_count(), 0);
    assert_eq!(
        chain.select(&utterance("hello")).err(),
        Some(SpeechError::Unavailable)
    );
    assert_eq!(
        chain.speak(&utterance("hello")),
        Err(SpeechError::Unavailable)
    );
}

#[test]
fn an_empty_utterance_is_rejected() {
    let chain = FallbackChain::new(vec![Arc::new(ScriptEngine)]);

    assert_eq!(chain.select(&utterance("")).err(), Some(SpeechError::Empty));
    assert_eq!(chain.speak(&utterance("")), Err(SpeechError::Empty));
}

#[test]
fn the_chain_selects_the_first_engine_that_fits() {
    let slow = Arc::new(StubEngine {
        name: "slow",
        available: true,
        latency: 200,
        network: false,
        outcome: ok(1),
    });
    let fast: Arc<dyn TtsEngine> = Arc::new(ScriptEngine);
    let chain = FallbackChain::new(vec![slow, Arc::clone(&fast)]);

    let selected = chain.select(&utterance("hello")).expect("an engine");
    assert_eq!(selected.name(), "script");
    assert_eq!(chain.engine_count(), 2, "counting happens before filtering");
}

#[test]
fn engines_over_the_budget_are_skipped() {
    let slow = Arc::new(StubEngine {
        name: "slow",
        available: true,
        latency: 90,
        network: false,
        outcome: ok(1),
    });
    let chain = FallbackChain::new(vec![slow]);

    assert_eq!(
        chain.select(&utterance("hello")).err(),
        Some(SpeechError::OverBudget)
    );
    assert_eq!(
        chain.speak(&utterance("hello")),
        Err(SpeechError::OverBudget)
    );
}

#[test]
fn network_engines_are_never_the_fallback() {
    let remote = Arc::new(StubEngine {
        name: "remote",
        available: true,
        latency: 1,
        network: true,
        outcome: ok(1),
    });
    let chain = FallbackChain::new(vec![remote]);

    assert_eq!(
        chain.select(&utterance("hello")).err(),
        Some(SpeechError::Unavailable),
        "nothing was usable offline, so the budget was not the blocker"
    );
    assert_eq!(
        chain.speak(&utterance("hello")),
        Err(SpeechError::Unavailable)
    );
    assert_eq!(chain.candidates().count(), 0);
}

#[test]
fn unavailable_engines_are_skipped() {
    let down = Arc::new(StubEngine {
        name: "down",
        available: false,
        latency: 1,
        network: false,
        outcome: ok(1),
    });
    let chain = FallbackChain::new(vec![down]);

    assert_eq!(
        chain.select(&utterance("hello")).err(),
        Some(SpeechError::Unavailable)
    );
    assert_eq!(
        chain.speak(&utterance("hello")),
        Err(SpeechError::Unavailable)
    );
}

#[test]
fn an_over_budget_engine_is_the_only_over_budget_reason() {
    let down = Arc::new(StubEngine {
        name: "down",
        available: false,
        latency: 1,
        network: false,
        outcome: ok(1),
    });
    let slow = Arc::new(StubEngine {
        name: "slow",
        available: true,
        latency: 90,
        network: false,
        outcome: ok(1),
    });
    let chain = FallbackChain::new(vec![down, slow]);

    assert_eq!(
        chain.select(&utterance("hello")).err(),
        Some(SpeechError::OverBudget),
        "an available offline engine was skipped for its latency"
    );
    assert_eq!(
        chain.speak(&utterance("hello")),
        Err(SpeechError::OverBudget)
    );
}

#[test]
fn a_network_engine_does_not_hide_an_over_budget_engine() {
    let remote = Arc::new(StubEngine {
        name: "remote",
        available: true,
        latency: 1,
        network: true,
        outcome: ok(1),
    });
    let slow = Arc::new(StubEngine {
        name: "slow",
        available: true,
        latency: 90,
        network: false,
        outcome: ok(1),
    });
    let chain = FallbackChain::new(vec![remote, slow]);

    assert_eq!(
        chain.select(&utterance("hello")).err(),
        Some(SpeechError::OverBudget)
    );
    assert_eq!(
        chain.speak(&utterance("hello")),
        Err(SpeechError::OverBudget)
    );
}

#[test]
fn the_no_candidate_reason_does_not_trust_a_second_availability_probe() {
    let flaky = Arc::new(FlakyEngine {
        calls: AtomicUsize::new(0),
    });
    let chain = FallbackChain::new(vec![flaky]);

    assert_eq!(
        chain.select(&utterance("hello")).err(),
        Some(SpeechError::Unavailable),
        "the candidate pass saw it unavailable; an in-budget engine cannot be over budget"
    );
}

#[test]
fn an_empty_utterance_is_rejected_before_any_engine_runs() {
    let remote = Arc::new(StubEngine {
        name: "remote",
        available: true,
        latency: 1,
        network: true,
        outcome: ok(1),
    });
    let chain = FallbackChain::new(vec![remote]);

    assert_eq!(chain.select(&utterance("")).err(), Some(SpeechError::Empty));
    assert_eq!(
        chain.speak(&utterance("")),
        Err(SpeechError::Empty),
        "an empty utterance is rejected before the no-candidate reason"
    );
}

#[test]
fn the_chain_falls_through_a_failing_engine() {
    let failing = Arc::new(StubEngine {
        name: "failing",
        available: true,
        latency: 1,
        network: false,
        outcome: Err(SpeechError::Interrupted),
    });
    let working = Arc::new(StubEngine {
        name: "working",
        available: true,
        latency: 2,
        network: false,
        outcome: ok(42),
    });
    let chain = FallbackChain::new(vec![failing, working]);

    let audio = chain.speak(&utterance("hello")).expect("the second engine");
    assert_eq!(audio.content_hash(), 42);
}

#[test]
fn a_chain_where_every_engine_fails_reports_the_last_error() {
    let first = Arc::new(StubEngine {
        name: "first",
        available: true,
        latency: 1,
        network: false,
        outcome: Err(SpeechError::Interrupted),
    });
    let second = Arc::new(StubEngine {
        name: "second",
        available: true,
        latency: 2,
        network: false,
        outcome: Err(SpeechError::VoiceNotDownloaded(voice())),
    });
    let chain = FallbackChain::new(vec![first, second]);

    assert_eq!(
        chain.speak(&utterance("hello")),
        Err(SpeechError::VoiceNotDownloaded(voice()))
    );
}

#[test]
fn the_budget_can_be_tightened() {
    let engine = Arc::new(ScriptEngine);
    let mut chain = FallbackChain::new(vec![engine]);
    chain.set_budget(LatencyBudget::new(4));

    assert_eq!(
        chain.select(&utterance("hello")).err(),
        Some(SpeechError::OverBudget)
    );
}

#[test]
fn the_documented_rules_match_the_code() {
    let doc = include_str!("../../../../docs/SPEECH.md");
    for word in ["voice", "opt-in", "fallback", "network", "audio"] {
        assert!(doc.contains(word), "docs/SPEECH.md does not state `{word}`");
    }
}
