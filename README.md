# CurbCut AI

**Real-time cognitive accessibility overlay for any desktop app.**

CurbCut AI watches the screen with an on-device vision model, understands what is on it, and re-presents it in a way that works for ADHD, dyslexia, low literacy, brain injury, aging, and non-native readers — without sending a single pixel to the cloud.

It is not a screen reader. It is not a browser extension. It is a **curb cut**: a layer that helps the people who need it and makes things better for everyone.

---

## What it does

- **See any app.** Screen capture + on-device detection finds buttons, menus, fields, icons, and text in native apps, Electron apps, terminal UIs, games, and remote desktops — not just web pages.
- **Use the accessibility tree when it can.** Where macOS AX, Windows UI Automation, or Linux AT-SPI exposes semantics, CurbCut uses them as a fast, exact signal and falls back to vision where the tree is silent.
- **Simplify, don't shrink.** Dense menus become big icon grids with plain labels. Walls of text become short chunks with a summary. Jargon becomes plain language.
- **Protect attention.** Dim everything except the active task. Stop carousels and autoplay. Collapse notifications. Add a reading ruler and a focus lens.
- **Read aloud.** Hover any element and hear it. Follow along with karaoke highlighting. Control it all by voice or keyboard.
- **Remember for you.** Keep the steps of a task visible. Don't rely on memory. Offer undo and confirmation for irreversible actions.
- **Stay yours.** All inference is local. Profiles, app layouts, and preferences live in a local in-memory store today; encryption at rest is specified but not implemented (F-01/CC-093). No account. No telemetry by default.

---

## Status

**Pre-alpha.** The workspace is 14 std-only Rust crates; most implement the pure parts of the product: capture-model types, redaction, accessibility-tree mapping, planning and adaptation rules, rendering contracts, and a headless CLI, with unit and integration tests. The documents cover research, architecture, the engineering plan, and governance.

Not built yet: the Tauri desktop shell, real screen-capture and accessibility adapters, persisted or encrypted storage, wired network features, and model training or inference. The only socket path is the default-denied update check, which no shipped binary uses (see [`docs/NETWORK_POLICY.md`](docs/NETWORK_POLICY.md)). The CLI runs without a desktop shell or platform adapters.

Backlog counts — issues, pull requests, commits, review threads — are generated from the source data in [`backlog/METRICS.md`](backlog/METRICS.md). See [`docs/ROADMAP.md`](docs/ROADMAP.md) for the plan.

---

## Why this exists

Accessibility tooling is overwhelmingly blind-centric. Screen readers are excellent and necessary, but they solve one class of barrier. Cognitive accessibility — attention, memory, reading, processing speed, executive function — is massively underserved, harder to diagnose, and affects far more people than the blind community.

The W3C's own cognitive accessibility guidance is **supplemental**, not normative, and WCAG 2.2 explicitly says it does not address every user need for people with cognitive and learning disabilities. That gap is the opportunity.

Meanwhile, the regulatory floor is rising: the EU European Accessibility Act applied from **28 June 2025**, EN 301 549 is the presumed-conformity standard, and the US ADA / Section 508 / state laws keep expanding. But compliance is a floor, not a product. CurbCut targets **usable**, not merely conformant.

---

## The honest framing

CurbCut is **not** an "accessibility overlay" in the accessiBe sense, and the difference is load-bearing:

| accessiBe-style overlay | CurbCut AI |
| --- | --- |
| Runs in the page, rewrites DOM | Runs at the OS surface, reads pixels + a11y tree |
| Claims to make a site WCAG-compliant | Claims to make a session more usable, never compliant |
| Targets web only | Targets every app |
| Sells to site owners to dodge remediation | Sells to users and employers who want access |
| Opaque, marketing-driven | Open source, auditable, local-first |
| FTC ordered $1M over deceptive claims (Jan 2025) | Publishes its limits and its test results |

We will not claim compliance. We will claim measured outcomes for named personas, and we will publish the failures too.

---

## Who it is for

Primary personas (from W3C COGA, extended):

- **Yuki** — ADHD, loses focus, overwhelmed by dense pages and carousels.
- **Tal** — dyslexia, needs spacing, ruler, read-aloud, plain language.
- **George** — Down syndrome, needs symbols, one step at a time, no memory load.
- **Maria** — memory loss, needs steps visible, undo, confirmation.
- **Kwame** — TBI, needs short critical paths, no interruptions, clear feedback.
- **Amy** — autistic, needs literal language, predictable layout, no surprise motion.
- **Alison** — aging, mild cognitive impairment, needs familiar patterns and patience.

Secondary (the curb cut): ESL readers, tired clinicians, students, traders, anyone in a noisy room or on a small screen.

---

## Repository map

```
README.md                  This file
docs/
  RESEARCH.md              Deep research: problem, prior art, market, tech, risks
  PRODUCT_SPEC.md          Features, personas, user journeys, UX principles
  ARCHITECTURE.md          System architecture, crates, data flow, event model
  ENGINEERING_PLAN.md      Phase-by-phase plan with exit criteria
  ADAPTERS.md              Per-OS capture / a11y / input / TTS details
  MODELS.md                Model zoo, budgets, quantization, fallbacks
  INNOVATIONS.md           Creative extensions and differentiators
  THREAT_MODEL.md          Security and privacy threat model
  INCIDENT_RESPONSE.md     Severity levels, containment, disclosure, rehearsal
  POSTMORTEM_TEMPLATE.md   Blameless postmortem and dry-run write-up template
  A11Y_MAPPING.md          WCAG 2.2 + COGA mapping and honest limits
  A11Y_AUDIT.md            Manual accessibility audit protocol (generated links)
  VPAT.md                  Draft VPAT for our own UI (generated)
  LIMITATIONS.md           Published limitations (generated)
  ROLE_MAPPING.md          Platform role/state compatibility tables (generated)
  REDACTION.md             Redaction layer, canary fixture, no-content CI test
  DATA_INVENTORY.md        Data classes, retention rules, provisional lawful bases
  DPIA.md                  Privacy impact assessment summary (internal, not audited; §Audit status)
  PRIVACY_FINDINGS.md      Findings register with owners, due dates, and tracking
  STUDY_PROTOCOL.md        12-week longitudinal outcome study protocol (pre-ethics)
  CONSENT_TEXT.md          Versioned study consent text with five granular layers
  SUPPLY_CHAIN.md          SBOM, attestation format, and the unmet reproducibility claim
  DATASET.md               Published fixture corpus, license, and benchmark reproduction
  NETWORK_POLICY.md        Network channels, kill switch, and the update-check exception
  SECURE_BUFFERS.md        Zeroizing byte/text buffers: guard byte, drop counter
  GOLDEN_TESTS.md          Golden plan snapshots: per-OS files, reviewable diffs
  DIFFERENTIAL_TESTS.md    Reading-order/role baseline vs a screen reader
  PROPERTY_TESTS.md        Seeded property tests and parser fuzzing: harness and suites
  CHAOS_TESTS.md           Failure injection: permission, cache, huge screen, remote desktop
  MODEL_GUARD.md           Model hash pinning and release signature keys
  HASHES.md                The four hash constructions: what each protects and does not
  RULES.md                 Deterministic rule layer: ids, thresholds, tests
  RULES_ENGINE.md          Forward-chaining rules: facts, priority, conflict, toggles
  CLI.md                   Headless CLI: commands, exit codes, redacted dump
  VISION.md                Vision pipeline: scheduler, stages, privacy
  MOTION_DETECTION.md      Motion classification: carousel, autoplay, countdown
  LAYOUT_ANALYSIS.md       Layout analysis: regions, overlap resolution, reading order
  DIRTY_RECT.md            Dirty-rect re-analysis: grid diff, regions, cooldown
  PROFILE_GRAPH.md         Profile graph: 40-setting registry, preview, validation
  CONFIG_SCHEMA.md         One versioned TOML document: inheritance, validation, defaults
  LAYOUT.md                Layout solver: tile packing and reflow, invariants, fuzz
  DIMMING.md               Dimming: except-regions, scrim plan, reduced motion
  GRID.md                  Icon grid: tile layout, label policy, search
  SHORTCUTS.md             Global shortcut catalog: actions, defaults, rebinding
  PLAN_CACHE.md            Plan cache: bounded LRU plans and opt-in per-app memory
  UNDERSTANDING_CACHE.md   Understanding cache: encoded results keyed by input and model
  LAYOUT_MEMORY.md         Per-user, per-app, per-window layout memory: migration and reset
  LEARNED_SIMPLIFICATIONS.md Learned simplifications: hashed accept/reject feedback, bounded adaptation
  CONFIRM.md               Confirmation and undo: consequence, outcome, action log
  HOVER.md                 Pointer tracking: dwell, move threshold, Wayland limit
  HIGHLIGHT.md             Karaoke word highlighting: word spans, ordering, unmeasured alignment
  CLICKS.md                Click routing: consume or hand off, focus, no double-click
  FOCUS_ORDER.md           Keyboard focus order: tab cycle, no traps, shortcuts
  SWITCH_ACCESS.md         Switch access: auto scan, step scan, dwell clicking
  CONSENT.md               Action consent: consequence first, scoped receipt, role-only log
  PROVENANCE.md            Provenance panel: rule links, originals, log-safe hashes
  RIGHT_TO_EXPLANATION.md  Right to explanation: a plain-language report of every action
  STOP_MOTION.md           Stop-motion mode: freeze carousels, autoplay, countdowns
  ONE_STEP.md              One-step mode: one visible step, progress, Your answers
  FOCUS.md                 Reading ruler and focus lens: lead, dead zone, reduced motion
  ANIMATION.md             Animation policy: 150 ms cap, reduced motion, no vestibular triggers
  LARGE_TARGETS.md         Large-target mode: 60 px minimum, spacing, no silent clipping
  HIT_TESTING.md           Hit-testing: topmost target wins, half-open edges, delivery limit
  PROTECTED_CONTENT.md     Protected content: DRM, secure desktop, a11y-only fallback
  READING_LEVEL.md         Reading scores: Flesch, FK, SMOG, ARI, script check, cache
  READING_POSITION.md      Read-aloud position: selection or pointer, remembered across gaps
  JARGON.md                Jargon dictionary and acronym expansion: sources, locales, overrides
  TEXT_CHUNKING.md         Text chunking: headings, list items, tables, sentences, clauses
  TYPOGRAPHY.md            Typography around a reflow: font fallback, line box, alignment, AA
  INTERRUPTIONS.md         Interruption detection: toast, banner, popup, cookie, paywall
  INTERRUPTION_INBOX.md    Interruption inbox: file, batch by app and kind, review on demand
  ICON_SEMANTICS.md        Icon semantics: accessible label, caption, neighbours, uncertainty
  SUMMARIZE.md             Extractive summarization: key points, citations, ROUGE reported
  NORMALIZE.md             Numbers, dates, and units spoken: money, unambiguous dates, unit systems
  SPEECH.md                TTS engines, voices, fallback chain, and audio focus
  VOICE_COMMANDS.md        Voice command grammar, help, and push-to-talk
  VOICE_PIPELINE.md        Capture, buffer, ASR, and the planned sub-second bound
  COEXISTENCE.md           Coexistence with a screen reader: duck or pause, never overlap
  SENSITIVE_CONTENT.md     Sensitive-content guard: financial, medical, legal
  DESTRUCTIVE_ACTIONS.md   Destructive-action catalog, preview, and confirmation
  MERGE.md                 A11y + vision merge: IoU matching, provenance, conflicts
  STABILITY.md             StableIds across frames, scroll compensation, re-analysis
  WRITE_GUARD.md           Write guard: WriteA11y token, attempt log, denied no-op
  MEANING.md               Meaning-preservation checker: entities, numbers, negation
  TELEMETRY.md             Counts-only telemetry schema, allowlist, opt-in export
  TRANSMISSION_PATHS.md    Planned crash-report and companion channels: no code today
  ETHICS.md                The never list, honest-claim standard, panel authority
  ROADMAP.md               Timeline and milestones
supply-chain/
  registry-licenses.json   Recorded licenses for dependencies outside the workspace
backlog/
  data_issues.py           Source data: epics and issues
  data_prs.py              Source data: pull requests (derived from issues)
  data_commits.py          Source data: root and PR commits
  EPICS.md                 Epics and definitions of done
  ISSUES.md                Issues with acceptance criteria
  PRS.md                   PR specs with review threads
  COMMITS.md               Commit sequence
  METRICS.md               Backlog statistics generated from the source data
  INCIDENTS.md             Incident register: date, severity, status, link
scripts/
  render_backlog.py        Regenerates the backlog documents from source data
  validate_incident_plan.py Fails if the incident plan loses a guarantee
  new_issue.py             Scaffold a correctly-labelled issue
  publish_issues.py        Publish the backlog to GitHub and record the CC-># map
  scaffold_workspace.py    Regenerates the 14-crate workspace skeleton
  validate_data_inventory.py  Checks inventory vocabularies, finding links, and DPIA
  validate_retention.py      Reconciles enforced rules and planned retention targets
  validate_voice_pipeline.py Checks the voice path has no retention overclaims
  validate_transmission_paths.py Checks off-device paths have no invented channels
  validate_network_policy.py Checks the update-check exception and its controls
  validate_until_deleted.py Checks deletion controls, cadence, and cross-references
  validate_privacy_audit.py Checks the audit-status statement and its cross-references
  validate_telemetry_retention.py Checks the never-stored rule and its summaries
  validate_hashes.py         Checks the hash statement and its cross-references
  validate_security_table.py Checks the tested-guarantees table stays finite and accurate
  validate_readme_status.py Checks the README status, crate count, and backlog link
  validate_encryption_claims.py Checks the docs do not promise at-rest encryption
  validate_model_claims.py   Checks model budgets are targets, not measurements
  sbom.py                    Generates the SBOM and an unsigned attestation placeholder
  validate_supply_chain.py   Checks release prerequisites and supply-chain claims
  validate_reproducibility.py Checks the two-build record and its honest limit
  validate_dataset.py        Checks the published corpus, manifest, and license
  reproduce_benchmark.py     Runs the benchmark and asserts its byte count
  study_instrument.py        Scores SUS and task responses; counts and pseudonyms only
  validate_study_protocol.py Checks protocol sections and consent guarantees
.github/
  ISSUE_TEMPLATE/          Bug, feature, and engineering-task templates
  PULL_REQUEST_TEMPLATE.md PR checklist (privacy, security, a11y, rollback)
  CODEOWNERS               Per-path human ownership
  workflows/ci.yml         4-target matrix, frontend, backlog drift, scaffold drift
CONTRIBUTING.md            How to contribute, review culture, setup
CODE_OF_CONDUCT.md         Contributor Covenant 2.1
SECURITY.md                Disclosure policy and security model
LICENSE                    AGPL-3.0
```

---

## Principles

1. **Local first.** No cloud call is required for any core feature. If a feature needs the network, it is opt-in, off by default, and degrades gracefully.
2. **Pixels are sensitive.** Screen contents are the most private data a machine holds. Treat every frame as a secret. Process in memory, encrypt at rest, never log content.
3. **Nothing moves without consent.** The overlay is a guest. It never clicks, types, submits, or dismisses anything unless the user asked for that exact action in that exact session.
4. **Measure, don't marketed.** Every claim in the README must be reproducible from a benchmark or a usability session in this repo.
5. **Design with users, not for them.** Paid advisory panel of users with cognitive and learning disabilities. Their feedback is a release gate, not a blog post.
6. **Small, sharp, composable.** One process does one thing. Crates are small. The overlay is a plugin, not a monolith.

One documented exception to principle 1: the update check is compiled into
every build and denied by default by an internal switch. A persisted
`update_check` setting and a gated dial path exist, but no shipped binary or UI
uses them, so this is not a shipped user control yet (#221). See
[`docs/NETWORK_POLICY.md`](docs/NETWORK_POLICY.md).

---

## License

TBD — likely AGPL-3.0 for the core (to prevent proprietary relicensing of the accessibility layer) with a commercial exception for OEM/enterprise embedding. See [`docs/RESEARCH.md`](docs/RESEARCH.md#licensing) for the analysis.

---

## Contact

Do not open issues for support. For accessibility feedback, see [`CONTRIBUTING.md`](CONTRIBUTING.md). For security, see [`SECURITY.md`](SECURITY.md).
