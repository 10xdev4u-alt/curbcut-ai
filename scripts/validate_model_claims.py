#!/usr/bin/env python3
"""Fail if docs/MODELS.md presents target latency budgets as measured facts.

Issue #261 (CC-134) found the models document saying the budgets were
"Measured on 1080p capture, active window, warm models" and "checked in CI on
three reference machines", with a 20% regression failing the build. No model
is loaded in this repository, no CI job measures model latency, and the only
benchmark job runs ``scripts/reproduce_benchmark.py`` against a redaction byte
count. The same page also called model files "signed" while SECURITY.md and
docs/MODEL_GUARD.md limit that to a test-only HMAC release-MAC guard with no
production loader and no Ed25519 backend (CC-094).

This guard rejects the measurement phrases, requires the honest sentences and
the link to the redaction benchmark, and requires any "signed" model claim to
carry the test-only / no-production-loader qualifier and the CC-094 reference.
It checks declared text, not a benchmark run. Run ``--self-test`` to apply
every named mutation to a pristine copy and require detection. Every mutation
source is preflighted.
"""

from __future__ import annotations

import argparse
import re
import shutil
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

MODELS = "docs/MODELS.md"
README = "README.md"
WORKFLOW = ".github/workflows/ci.yml"

DOCUMENTS = (MODELS, README, WORKFLOW)

# Phrases that assert a measurement or a CI latency gate. None of these can be
# true today, so every one is rejected outright rather than excused nearby.
MEASUREMENT_PHRASES = (
    "checked in CI on three reference machines",
    "Measured on",
    "warm models",
)

# The honest replacement for the old measurement claim. The exact two-line
# shape keeps a stray "targets" elsewhere in the section from satisfying it.
LATENCY_HONEST = (
    "These are targets, not measurements. No model is loaded in this repository "
    "yet,\nso no run here has produced these numbers."
)
NO_LATENCY_GATE = "No CI job measures model latency today."
BENCHMARK_SCRIPT = "`scripts/reproduce_benchmark.py`"
BENCHMARK_SCOPE = "measures redaction throughput"
TABLE_HEADER = "| Stage | p50 target | p95 target | Budget |"

# A "signed" model claim must carry the same qualifier the threat model uses.
SIGNED_MODEL = re.compile(
    r"(?i)(?:\bsigned\b|\brelease signature\b)[^\n]*\bmodels?\b"
    r"|\bmodels?\b[^\n]*(?:\bsigned\b|\brelease signature\b)"
)
SIGNING_QUALIFIERS = re.compile(r"(?i)\b(?:test-only|no production loader)\b")
SIGNING_REF = re.compile(r"(?i)\bcc-094\b")
# The document's own honest characterization, so the qualifier cannot be
# removed while every remaining "signed" line stays absent.
SIGNING_HONEST = (
    "a test-only HMAC release-MAC guard verifies the pin, with no production "
    "loader and no Ed25519 backend wired (CC-094"
)


def flatten(text: str) -> str:
    return " ".join(text.lower().split())


def paragraphs(text: str) -> list[str]:
    """Flatten each blank-line-separated block so a hard wrap cannot split a claim."""
    return [" ".join(block.lower().split()) for block in text.split("\n\n")]


def validate(root: Path) -> list[str]:
    errors: list[str] = []
    documents: dict[str, str] = {}
    for relative in DOCUMENTS:
        path = root / relative
        if not path.is_file():
            errors.append(f"missing {relative}")
            continue
        try:
            documents[relative] = path.read_text(encoding="utf-8")
        except (OSError, UnicodeError) as error:
            errors.append(f"{relative}: cannot read: {error}")
    if errors:
        return errors

    models = documents[MODELS]

    # Matching runs on the flattened document so a hard wrap between two words
    # cannot slip a claim past the guard.
    flat_models = flatten(models)
    for phrase in MEASUREMENT_PHRASES:
        if phrase.lower() in flat_models:
            errors.append(
                f"{MODELS} still presents {phrase!r} as a measurement"
            )

    if LATENCY_HONEST not in models:
        errors.append(
            f"{MODELS} no longer states that the latency budgets are targets, "
            "not measurements, with no model loaded in this repository"
        )
    if NO_LATENCY_GATE not in models:
        errors.append(f"{MODELS} no longer says no CI job measures model latency")
    if TABLE_HEADER not in models:
        errors.append(
            f"{MODELS} budget table columns are no longer labelled 'target'"
        )
    if BENCHMARK_SCRIPT not in models:
        errors.append(
            f"{MODELS} no longer links {BENCHMARK_SCRIPT} as the only benchmark"
        )
    if BENCHMARK_SCOPE not in models:
        errors.append(
            f"{MODELS} no longer says the benchmark measures redaction throughput"
        )

    # Signing is judged per paragraph: a qualifier in a distant paragraph must
    # not excuse a bare "signed" claim, but a hard wrap inside the same
    # paragraph must not split the claim away from its qualifier.
    signed_without_qualifier = False
    for block in paragraphs(models):
        if not SIGNED_MODEL.search(block):
            continue
        if not (SIGNING_QUALIFIERS.search(block) and SIGNING_REF.search(block)):
            signed_without_qualifier = True
            break
    if signed_without_qualifier:
        errors.append(
            f"{MODELS} still claims models are signed without the test-only "
            "HMAC / no-production-loader qualifier and CC-094"
        )
    if SIGNING_HONEST not in models:
        errors.append(
            f"{MODELS} no longer carries the test-only HMAC release-MAC "
            "qualifier and CC-094"
        )

    if "validate_model_claims.py" not in flatten(documents[README]):
        errors.append("README.md no longer indexes scripts/validate_model_claims.py")

    workflow = documents[WORKFLOW]
    if "scripts/validate_model_claims.py --self-test" not in workflow:
        errors.append("CI no longer self-tests the model-claims validator")
    if not re.search(r"python3 scripts/validate_model_claims\.py\n", workflow):
        errors.append("CI no longer runs the model-claims validator")
    return errors


def collected_files(root: Path) -> list[str]:
    return list(DOCUMENTS)


def materialize(target: Path, pristine: dict[str, str]) -> None:
    if target.exists():
        shutil.rmtree(target)
    for relative, text in pristine.items():
        path = target / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8", newline="\n")


CASES: tuple[dict[str, object], ...] = (
    {
        "label": "measured-on claim restored",
        "edit": [
            (
                MODELS,
                "These are targets, not measurements.",
                "Measured on 1080p capture.",
            )
        ],
        "expect": "still presents 'Measured on' as a measurement",
    },
    {
        "label": "three-reference-machines CI gate restored",
        "edit": [
            (
                MODELS,
                NO_LATENCY_GATE,
                "Budgets are checked in CI on three reference machines.",
            )
        ],
        "expect": "still presents 'checked in CI on three reference machines'",
    },
    {
        "label": "warm-models measurement claim restored",
        "edit": [
            (
                MODELS,
                "design against on 1080p capture with the active window.",
                "design against on 1080p capture with the active window, warm "
                "models.",
            )
        ],
        "expect": "still presents 'warm models' as a measurement",
    },
    {
        "label": "bare signed-model claim restored",
        "edit": [
            (
                MODELS,
                "Model files are pinned by SHA-256 when a model is added. A "
                "test-only HMAC\n  release-MAC guard verifies the pin in CI, with "
                "no production loader and no\n  Ed25519 backend wired (CC-094); "
                "the guard rejects a model that fails rather\n  than loading it. "
                "No model is loaded in this repository yet; see\n  "
                "[`MODEL_GUARD.md`](MODEL_GUARD.md).",
                "Models are pinned by hash and signed.",
            )
        ],
        "expect": "still claims models are signed",
    },
    {
        "label": "signed claim loses the CC-094 reference",
        "edit": [
            (
                MODELS,
                "(CC-094, [`MODEL_GUARD.md`]",
                "(CC-999, [`MODEL_GUARD.md`]",
            )
        ],
        "expect": "no longer carries the test-only HMAC release-MAC qualifier and CC-094",
    },
    {
        "label": "targets-not-measurements sentence removed",
        "edit": [
            (
                MODELS,
                "These are targets, not measurements. ",
                "",
            )
        ],
        "expect": "no longer states that the latency budgets are targets",
    },
    {
        "label": "no-model-loaded sentence removed from the budget section",
        "edit": [
            (
                MODELS,
                "No model is loaded in this repository yet,\nso no run here has "
                "produced these numbers.",
                "No run here has produced these numbers.",
            )
        ],
        "expect": "no model loaded in this repository",
    },
    {
        "label": "no-CI-latency-gate sentence removed",
        "edit": [
            (
                MODELS,
                NO_LATENCY_GATE,
                "Latency is tracked on a dashboard.",
            )
        ],
        "expect": "no longer says no CI job measures model latency",
    },
    {
        "label": "budget header loses its target labels",
        "edit": [
            (
                MODELS,
                TABLE_HEADER,
                "| Stage | p50 | p95 | Budget |",
            )
        ],
        "expect": "no longer labelled 'target'",
    },
    {
        "label": "benchmark link points at a model benchmark",
        "edit": [
            (
                MODELS,
                BENCHMARK_SCRIPT,
                "`scripts/bench_models.py`",
            )
        ],
        "expect": "no longer links `scripts/reproduce_benchmark.py`",
    },
    {
        "label": "benchmark scope widened to inference latency",
        "edit": [
            (
                MODELS,
                BENCHMARK_SCOPE,
                "measures inference latency",
            )
        ],
        "expect": "no longer says the benchmark measures redaction throughput",
    },
    {
        "label": "readme drops the validator",
        "edit": [(README, "validate_model_claims.py", "validate_removed.py")],
        "expect": "no longer indexes scripts/validate_model_claims.py",
    },
    {
        "label": "CI drops the self-test",
        "edit": [
            (
                WORKFLOW,
                "scripts/validate_model_claims.py --self-test",
                "scripts/validate_hashes.py --self-test",
            )
        ],
        "expect": "no longer self-tests the model-claims validator",
    },
    {
        "label": "CI drops the plain run",
        "edit": [
            (
                WORKFLOW,
                "python3 scripts/validate_model_claims.py\n",
                "python3 scripts/validate_security_table.py\n",
            )
        ],
        "expect": "no longer runs the model-claims validator",
    },
    {
        "label": "measured-on claim split across a hard wrap",
        "edit": [
            (
                MODELS,
                "These are targets, not measurements.",
                "Measured\non 1080p capture, active window, warm models.",
            )
        ],
        "expect": "still presents 'Measured on' as a measurement",
    },
    {
        "label": "signed claim split across a hard wrap",
        "edit": [
            (
                MODELS,
                "Model files are pinned by SHA-256 when a model is added. A "
                "test-only HMAC\n  release-MAC guard verifies the pin in CI, with "
                "no production loader and no\n  Ed25519 backend wired (CC-094); "
                "the guard rejects a model that fails rather\n  than loading it. "
                "No model is loaded in this repository yet; see\n  "
                "[`MODEL_GUARD.md`](MODEL_GUARD.md).",
                "Model files are\n  signed by the release key.",
            )
        ],
        "expect": "still claims models are signed",
    },
)


def _apply(tmp: Path, case: dict[str, object]) -> None:
    for relative in case.get("delete", ()):  # type: ignore[union-attr]
        (tmp / str(relative)).unlink(missing_ok=True)
    for relative, old, new in case.get("edit", ()):  # type: ignore[union-attr]
        path = tmp / str(relative)
        text = path.read_text(encoding="utf-8")
        if old == new:
            raise AssertionError(f"case is a no-op: {old!r} in {relative}")
        if old not in text:
            raise AssertionError(f"case no longer applies: {old!r} not in {relative}")
        path.write_text(text.replace(old, new, 1), encoding="utf-8", newline="\n")


def self_test() -> int:
    pristine = {
        relative: (ROOT / relative).read_text(encoding="utf-8")
        for relative in collected_files(ROOT)
    }
    # Check every mutation source before touching any file: a stale fixture
    # must fail loudly instead of passing vacuously several cases later.
    for case in CASES:
        for relative, old, new in case.get("edit", ()):  # type: ignore[union-attr]
            key = str(relative)
            if old == new:
                print(
                    f"SELF-TEST FAILED: no-op fixture in {case['label']}: "
                    f"{old!r} in {key}",
                    file=sys.stderr,
                )
                return 1
            if old not in pristine[key]:
                print(
                    f"SELF-TEST FAILED: stale fixture in {case['label']}: "
                    f"{old!r} not in {key}",
                    file=sys.stderr,
                )
                return 1
        for relative in case.get("delete", ()):  # type: ignore[union-attr]
            if str(relative) not in pristine:
                print(
                    f"SELF-TEST FAILED: stale deletion in {case['label']}: {relative}",
                    file=sys.stderr,
                )
                return 1

    tmp = Path(tempfile.mkdtemp(prefix="curbcut-model-claims-"))
    try:
        materialize(tmp, pristine)
        if validate(tmp):
            print("SELF-TEST FAILED: a pristine copy did not pass", file=sys.stderr)
            return 1
        print("self-test: the committed documents pass")

        for case in CASES:
            materialize(tmp, pristine)
            try:
                _apply(tmp, case)
            except AssertionError as error:
                print(f"SELF-TEST FAILED: {case['label']}: {error}", file=sys.stderr)
                return 1
            errors = validate(tmp)
            expected = str(case["expect"])
            if not any(expected.lower() in error.lower() for error in errors):
                print(
                    f"SELF-TEST FAILED: {case['label']} was not detected with "
                    f"{expected!r} (got {errors[:2]})",
                    file=sys.stderr,
                )
                return 1

        print(
            f"self-test: {len(CASES)} named attacks were each detected by their "
            "own check"
        )
        return 0
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--self-test",
        action="store_true",
        help=f"apply {len(CASES)} named attacks and require detection",
    )
    args = parser.parse_args()

    if args.self_test:
        return self_test()

    errors = validate(ROOT)
    for message in errors:
        print(f"FAIL: {message}", file=sys.stderr)
    if errors:
        print(f"{len(errors)} model-claim check(s) failed", file=sys.stderr)
        return 1
    print("the model budgets are labelled targets and no model is loaded today")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
