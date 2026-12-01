#!/usr/bin/env python3
"""Fail if README.md's Status section drifts from the workspace.

Issue #262 (CC-135): the Status section hardcoded backlog counts that went stale
every lap, and it still said no product code existed after the workspace had
grown to a real set of crates with tests. This checks the declared text, not the
crates themselves:

* no hardcoded issue/PR/commit count in the Status section;
* no "No product code has shipped yet" anywhere in README.md;
* a link to ``backlog/METRICS.md`` so counts come from the generated source;
* a stated crate count that matches the ``crates/*/`` directories containing
  ``src/lib.rs``.

Run ``--self-test`` to apply every named mutation to a pristine copy and require
detection. Every mutation source is preflighted.
"""

from __future__ import annotations

import argparse
import re
import shutil
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

README = "README.md"
CRATES = "crates"
METRICS = "backlog/METRICS.md"
STATUS_HEADING = "Status"

FALSE_PHRASE = "No product code has shipped yet"

# The old sentence was "**124-issue / 124-PR / 329-commit** ...". Match the
# shape, not one stale value, so a future hardcoded count is caught too. The
# separator may be a hyphen or plain whitespace, and review threads are the
# third count the old sentence carried.
HARDCODED_COUNT_RE = re.compile(
    r"\b\d{2,4}(?:\s*-\s*|\s+)(?:issues?|PRs?|pull requests?|commits?|review threads?)\b",
    re.IGNORECASE,
)
CRATE_COUNT_RE = re.compile(r"\b(\d+)\s+(?:std-only\s+)?Rust crates\b")


def flatten(text: str) -> str:
    return " ".join(text.lower().split())


def status_section(text: str) -> str | None:
    """Return the body under ``## Status``, without the heading or separator."""
    lines = text.splitlines()
    start = next(
        (
            index
            for index, line in enumerate(lines)
            if re.fullmatch(
                rf"##\s+{re.escape(STATUS_HEADING)}", line.strip(), re.IGNORECASE
            )
        ),
        None,
    )
    if start is None:
        return None

    body: list[str] = []
    for line in lines[start + 1 :]:
        if re.match(r"##\s+", line) or line.strip() == "---":
            break
        body.append(line)
    return "\n".join(body)


def crate_count(root: Path) -> int | None:
    """Count ``crates/*/`` directories that contain ``src/lib.rs``."""
    crates = root / CRATES
    if not crates.is_dir():
        return None
    return sum(
        1
        for directory in crates.iterdir()
        if directory.is_dir() and (directory / "src" / "lib.rs").is_file()
    )


def validate(root: Path) -> list[str]:
    errors: list[str] = []
    path = root / README
    if not path.is_file():
        return [f"missing {README}"]
    try:
        readme = path.read_text(encoding="utf-8")
    except (OSError, UnicodeError) as error:
        return [f"{README}: cannot read: {error}"]

    status = status_section(readme)
    if status is None:
        errors.append(f"{README} has no '## {STATUS_HEADING}' section")
    else:
        hardcoded = HARDCODED_COUNT_RE.search(status)
        if hardcoded is not None:
            errors.append(
                f"{README} still hardcodes a backlog count in the Status "
                f"section: {hardcoded.group(0)!r}"
            )

    if FALSE_PHRASE.lower() in flatten(readme):
        errors.append(f"{README} still says {FALSE_PHRASE!r}")

    if f"]({METRICS})" not in readme:
        errors.append(f"{README} does not link to {METRICS}")

    actual = crate_count(root)
    if actual is None:
        errors.append(
            f"{CRATES}/ is missing, so the stated crate count cannot be checked"
        )
    elif status is not None:
        stated_matches = CRATE_COUNT_RE.findall(status)
        if not stated_matches:
            errors.append(
                f"{README} Status does not state a crate count like "
                f"'14 std-only Rust crates'"
            )
        else:
            stated = int(stated_matches[0])
            if stated != actual:
                errors.append(
                    f"{README} states {stated} Rust crates but {actual} "
                    f"{CRATES}/*/ directories contain src/lib.rs"
                )
    return errors


def collected_files(root: Path) -> list[str]:
    return [README]


def materialize(
    target: Path, pristine: dict[str, str], crate_names: tuple[str, ...]
) -> None:
    if target.exists():
        shutil.rmtree(target)
    for relative, text in pristine.items():
        path = target / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8", newline="\n")
    # Reproduce the crate layout the count reads. Only lib.rs presence matters.
    for name in crate_names:
        lib = target / CRATES / name / "src" / "lib.rs"
        lib.parent.mkdir(parents=True, exist_ok=True)
        lib.write_text("", encoding="utf-8", newline="\n")


CASES: tuple[dict[str, object], ...] = (
    {
        "label": "hardcoded backlog counts return to Status",
        "edit": [
            (
                README,
                "Backlog counts — issues, pull requests, commits, review threads — are generated",
                "A **124-issue / 124-PR / 329-commit** backlog with 246 review "
                "threads. Backlog counts — issues, pull requests, commits, review "
                "threads — are generated",
            )
        ],
        "expect": "hardcodes a backlog count",
    },
    {
        "label": "the no-product-code claim returns",
        "edit": [
            (
                README,
                "Not built yet:",
                "No product code has shipped yet. Not built yet:",
            )
        ],
        "expect": "No product code has shipped yet",
    },
    {
        "label": "the METRICS link is removed",
        "edit": [
            (
                README,
                f"[`{METRICS}`]({METRICS})",
                f"`{METRICS}`",
            )
        ],
        "expect": f"does not link to {METRICS}",
    },
    {
        "label": "the stated crate count is wrong",
        "edit": [
            (
                README,
                "14 std-only Rust crates",
                "15 std-only Rust crates",
            )
        ],
        "expect": "states 15 Rust crates but 14",
    },
    {
        "label": "a count returns without a hyphen",
        "edit": [
            (
                README,
                "Backlog counts — issues, pull requests, commits, review threads — are generated",
                "The backlog holds 130 issues. Backlog counts — issues, pull requests, "
                "commits, review threads — are generated",
            )
        ],
        "expect": "hardcodes a backlog count",
    },
    {
        "label": "a review-thread count returns",
        "edit": [
            (
                README,
                "Backlog counts — issues, pull requests, commits, review threads — are generated",
                "With 260 review threads. Backlog counts — issues, pull requests, "
                "commits, review threads — are generated",
            )
        ],
        "expect": "hardcodes a backlog count",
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
    crate_names = tuple(
        sorted(
            directory.name
            for directory in (ROOT / CRATES).iterdir()
            if directory.is_dir() and (directory / "src" / "lib.rs").is_file()
        )
    )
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

    tmp = Path(tempfile.mkdtemp(prefix="curbcut-readme-status-"))
    try:
        materialize(tmp, pristine, crate_names)
        if validate(tmp):
            print("SELF-TEST FAILED: a pristine copy did not pass", file=sys.stderr)
            return 1
        print("self-test: the committed README passes")

        for case in CASES:
            materialize(tmp, pristine, crate_names)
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
        print(f"{len(errors)} README-status check(s) failed", file=sys.stderr)
        return 1
    print("the README status, crate count, and backlog link are current")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
