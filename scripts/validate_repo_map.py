#!/usr/bin/env python3
"""Fail if the README repository map does not match ``docs/``.

Issue #398 (CC-199): the map listed 83 of 88 documents. Five had no row at all
(``CONFIG_SCHEMA.md``, ``READING_POSITION.md``, ``RIGHT_TO_EXPLANATION.md``,
``TYPOGRAPHY.md``, ``UNDERSTANDING_CACHE.md``), so a reader who starts at the
README cannot find them, and nothing caught the drift. This checks both
directions inside the ``docs/`` section:

* every ``docs/*.md`` file has exactly one row there;
* every row there names a file that exists.

Only the ``docs/`` section is checked; the ``supply-chain/`` and ``backlog/``
sections have their own files and are out of scope. The block is split on
``"\\n"`` only, so any other leading whitespace -- tab, form feed, vertical
tab, the Unicode separators -- still marks a row rather than starting a new
line. The block is read as directory sections followed by rows. Every row is
either parsed or reported: a row that is not a ``.md`` file, a row with no
directory section above it, and a missing ``docs/`` section are errors rather
than silently skipped, because the check can only trust a map whose every row
it parsed.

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
DOCS = "docs"
MAP_HEADING = "Repository map"
DOCS_DIR_LINE = "docs/"


def fenced_block(text: str) -> list[str] | None:
    """The lines inside the first fenced block after ``## Repository map``.

    The text is split on ``"\\n"`` only. ``str.splitlines`` also breaks on
    form feed, vertical tab, ``\\x1c``–``\\x1e``, ``\\x85``, and the Unicode line
    separators; a line split there would lose its leading whitespace before
    the row test can see it.
    """
    lines = text.split("\n")
    heading = next(
        (
            index
            for index, line in enumerate(lines)
            if re.fullmatch(rf"##\s+{re.escape(MAP_HEADING)}", line.strip(), re.IGNORECASE)
        ),
        None,
    )
    if heading is None:
        return None
    try:
        opening = next(
            index for index in range(heading, len(lines)) if lines[index].startswith("```")
        )
        closing = next(
            index for index in range(opening + 1, len(lines)) if lines[index].strip() == "```"
        )
    except StopIteration:
        return None
    return lines[opening + 1 : closing]


def documented_rows(text: str) -> tuple[list[str], list[str]] | None:
    """The ``docs/`` file names the map lists, and the rows that are malformed.

    The block is a list of entries at column zero: a directory opens a section,
    and any other entry is a root file that closes the previous section. A row
    belongs to the section above it when it starts with any whitespace, not
    just a space, so a tab- or form-feed-indented row is parsed rather than
    mistaken for a column-zero entry. A row's first token must be a ``.md``
    name, and a row with no directory section above it is malformed; both are
    reported instead of skipped, so a row cannot hide.
    """
    block = fenced_block(text)
    if block is None:
        return None
    names: list[str] = []
    bad: list[str] = []
    section: str | None = None
    found_docs = False
    for line in block:
        stripped = line.strip()
        if not stripped:
            continue
        if not line[:1].isspace():
            section = stripped if stripped.endswith("/") else None
            found_docs = found_docs or section == DOCS_DIR_LINE
            continue
        if section is None:
            bad.append(f"row {stripped!r} has no directory section above it")
            continue
        if section != DOCS_DIR_LINE:
            continue
        token = stripped.split()[0]
        if token.endswith(".md"):
            names.append(token)
        else:
            bad.append(f"row {stripped!r} does not name a .md file")
    if not found_docs:
        bad.append(f"no {DOCS_DIR_LINE!r} section")
    return names, bad


def docs_files(root: Path) -> list[str]:
    """The markdown files directly under ``docs/``, sorted."""
    docs = root / DOCS
    if not docs.is_dir():
        return []
    return sorted(path.name for path in docs.glob("*.md") if path.is_file())


def validate(root: Path) -> list[str]:
    errors: list[str] = []
    path = root / README
    if not path.is_file():
        return [f"missing {README}"]
    try:
        readme = path.read_text(encoding="utf-8")
    except (OSError, UnicodeError) as error:
        return [f"{README}: cannot read: {error}"]

    parsed = documented_rows(readme)
    if parsed is None:
        return [f"{README} has no '## {MAP_HEADING}' fenced block"]
    rows, bad = parsed

    actual = docs_files(root)
    if not actual:
        return [f"{DOCS}/ is missing or holds no markdown"]

    errors.extend(f"{README} repository map: {message}" for message in bad)
    seen: set[str] = set()
    for name in rows:
        if name in seen:
            errors.append(f"{README} lists docs/{name} twice in the repository map")
        seen.add(name)
        if name not in actual:
            errors.append(
                f"{README} lists docs/{name} in the repository map, but "
                f"{DOCS}/{name} does not exist"
            )
    for name in actual:
        if name not in seen:
            errors.append(
                f"{DOCS}/{name} has no row in the {README} repository map"
            )
    return errors


def collected_files(root: Path) -> list[str]:
    return [README]


def materialize(target: Path, pristine: dict[str, str], docs_names: tuple[str, ...]) -> None:
    if target.exists():
        shutil.rmtree(target)
    for relative, text in pristine.items():
        path = target / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8", newline="\n")
    # Reproduce the docs/ listing the check reads. Only the file names matter.
    for name in docs_names:
        path = target / DOCS / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("", encoding="utf-8", newline="\n")


CASES: tuple[dict[str, object], ...] = (
    {
        "label": "a documented file loses its row",
        "edit": [
            (
                README,
                "  TYPOGRAPHY.md            Typography around a reflow: font "
                "fallback, line box, alignment, AA\n",
                "",
            )
        ],
        "expect": "docs/TYPOGRAPHY.md has no row",
    },
    {
        "label": "the map lists a file that does not exist",
        "edit": [
            (
                README,
                "  TYPOGRAPHY.md            Typography around a reflow",
                "  NO_SUCH_DOC.md           A doc that was deleted. Typography "
                "around a reflow",
            )
        ],
        "expect": "docs/NO_SUCH_DOC.md does not exist",
    },
    {
        "label": "a file is listed twice with a three-space indent",
        "edit": [
            (
                README,
                "  TYPOGRAPHY.md            Typography around a reflow",
                "   TYPOGRAPHY.md           A duplicate row\n"
                "  TYPOGRAPHY.md            Typography around a reflow",
            )
        ],
        "expect": "lists docs/TYPOGRAPHY.md twice",
    },
    {
        "label": "a docs row is not a markdown file",
        "edit": [
            (
                README,
                "  TYPOGRAPHY.md            Typography around a reflow",
                "  TYPOGRAPHY.txt           A row that is not markdown\n"
                "  TYPOGRAPHY.md            Typography around a reflow",
            )
        ],
        "expect": "does not name a .md file",
    },
    {
        "label": "a row without a description names a missing file",
        "edit": [
            (
                README,
                "  TYPOGRAPHY.md            Typography around a reflow",
                "  GHOST.md\n"
                "  TYPOGRAPHY.md            Typography around a reflow",
            )
        ],
        "expect": "docs/GHOST.md does not exist",
    },
    {
        "label": "a tab-indented duplicate ends the docs section",
        "edit": [
            (
                README,
                "  ROADMAP.md               Timeline and milestones\n",
                "  ROADMAP.md               Timeline and milestones\n"
                "\tTYPOGRAPHY.md            A tab-indented duplicate\n",
            )
        ],
        "expect": "lists docs/TYPOGRAPHY.md twice",
    },
    {
        "label": "a form-feed-indented duplicate ends the docs section",
        "edit": [
            (
                README,
                "  ROADMAP.md               Timeline and milestones\n",
                "  ROADMAP.md               Timeline and milestones\n"
                "\x0cTYPOGRAPHY.md            A form-feed-indented duplicate\n",
            )
        ],
        "expect": "lists docs/TYPOGRAPHY.md twice",
    },
    {
        "label": "a docs row sits above the docs/ section",
        "edit": [
            (
                README,
                "README.md                  This file\ndocs/\n",
                "  TYPOGRAPHY.md            Typography around a reflow\n"
                "README.md                  This file\ndocs/\n",
            )
        ],
        "expect": "has no directory section above it",
    },
)


def _apply(tmp: Path, case: dict[str, object]) -> None:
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
    docs_names = tuple(docs_files(ROOT))
    # Preflight every mutation against the committed text: a stale fixture must
    # fail loudly instead of passing vacuously.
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

    tmp = Path(tempfile.mkdtemp(prefix="curbcut-repo-map-"))
    try:
        materialize(tmp, pristine, docs_names)
        if validate(tmp):
            print(
                f"SELF-TEST FAILED: a pristine copy did not pass: {validate(tmp)[:2]}",
                file=sys.stderr,
            )
            return 1
        print("self-test: the committed README map covers docs/")

        for case in CASES:
            materialize(tmp, pristine, docs_names)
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
        print(f"{len(errors)} repository-map check(s) failed", file=sys.stderr)
        return 1
    print("every docs/ file has exactly one row in the README repository map")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
