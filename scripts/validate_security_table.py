#!/usr/bin/env python3
"""Fail if the SECURITY.md "Hard guarantees we test" table regresses.

Issue #251 split this guard out of ``validate_supply_chain.py``, which had
grown past CONTRIBUTING.md's 800-line cap. The table must stay finite and
accurate: a sixth row would put an unenforced claim into a table of tested
ones, and the first row must name the checks CI actually runs rather than the
old prose about grepping logs, dumps, and crash reports.

This checks declared text, not the checks themselves. Run ``--self-test`` to
apply every named mutation to a pristine copy and require detection. Every
mutation source is preflighted.
"""

from __future__ import annotations

import argparse
import re
import shutil
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

SECURITY_POLICY = "SECURITY.md"
README = "README.md"
WORKFLOW = ".github/workflows/ci.yml"

DOCUMENTS = (SECURITY_POLICY, README, WORKFLOW)

SECURITY_TABLE_HEADING = "Hard guarantees we test"

FALSE_PHRASE = "greps logs, dumps, and crash reports"

ROW1_ENFORCEMENT = (
    "CI runs redaction unit tests, a repository canary scan "
    "(`scripts/check_no_content_logging.py`), and a panic-payload silence check "
    "(`scripts/check_panic_silence.py`)."
)
ROW_MODEL_GUARD = (
    "| Model guard is tested | Hash vectors and a test-only HMAC release-MAC "
    "guard run in CI; no production loader or Ed25519 backend is wired "
    "(docs/MODEL_GUARD.md). |"
)
ROW1_TOKENS = (
    "no_content_logging",
    "check_no_content_logging.py",
    "check_panic_silence.py",
)


def flatten(text: str) -> str:
    return " ".join(text.lower().split())


def table_rows(text: str) -> list[str] | None:
    """Return the data rows under ``## Hard guarantees we test``.

    ``None`` means the table (or its two-column header) is missing. A blank
    line or any non-table line ends the table, so moving a row into another
    section cannot leave it counted here.
    """
    lines = text.splitlines()
    start = next(
        (
            index
            for index, line in enumerate(lines)
            if re.fullmatch(
                rf"##\s+{re.escape(SECURITY_TABLE_HEADING)}", line.strip(), re.IGNORECASE
            )
        ),
        None,
    )
    if start is None:
        return None

    rows: list[str] = []
    seen_header = False
    for line in lines[start + 1 :]:
        stripped = line.strip()
        if not stripped.startswith("|"):
            if seen_header:
                break
            continue
        cells = [cell.strip() for cell in stripped.strip("|").split("|")]
        if len(cells) != 2:
            return None
        if all(re.fullmatch(r":?-{3,}:?", cell) for cell in cells):
            continue
        if not seen_header:
            if cells != ["Guarantee", "How it is enforced"]:
                return None
            seen_header = True
            continue
        rows.append(stripped)
    return rows if seen_header else None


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

    security = documents[SECURITY_POLICY]
    if FALSE_PHRASE in security:
        errors.append(f"{SECURITY_POLICY} still claims {FALSE_PHRASE!r}")

    # The tested-guarantees table must stay finite and accurate. A sixth row
    # smuggled back in would put an unenforced claim into a table of tested
    # ones, so count the rows and pin the first row to the checks CI actually
    # runs rather than to the old prose about grepping crash reports.
    rows = table_rows(security)
    if rows is None:
        errors.append(f"{SECURITY_POLICY} has no '{SECURITY_TABLE_HEADING}' table")
    else:
        if len(rows) != 5:
            errors.append(
                f"{SECURITY_POLICY} '{SECURITY_TABLE_HEADING}' table has "
                f"{len(rows)} rows, expected exactly 5"
            )
        if rows:
            first_row = flatten(rows[0])
            for token in ROW1_TOKENS:
                if token not in first_row:
                    errors.append(
                        f"{SECURITY_POLICY} tested-guarantees row 1 no longer "
                        f"names {token!r}"
                    )

    readme = flatten(documents[README])
    if "validate_security_table.py" not in readme:
        errors.append("README.md no longer indexes scripts/validate_security_table.py")

    workflow = documents[WORKFLOW]
    if "scripts/validate_security_table.py --self-test" not in workflow:
        errors.append("CI no longer self-tests the security-table validator")
    if not re.search(r"python3 scripts/validate_security_table\.py\n", workflow):
        errors.append("CI no longer runs the security-table validator")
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
        "label": "security table row 1 log-grep claim restored",
        "edit": [
            (
                SECURITY_POLICY,
                ROW1_ENFORCEMENT,
                "A CI test greps logs, dumps, and crash reports for fixture "
                "strings.",
            )
        ],
        "expect": "still claims 'greps logs, dumps, and crash reports'",
    },
    {
        "label": "security table gains a sixth row",
        "edit": [
            (
                SECURITY_POLICY,
                ROW_MODEL_GUARD,
                ROW_MODEL_GUARD
                + "\n| Keys are not in the repo | no keychain adapter |",
            )
        ],
        "expect": "expected exactly 5",
    },
    {
        "label": "security table row 1 loses the panic-silence check",
        "edit": [
            (
                SECURITY_POLICY,
                "`scripts/check_panic_silence.py`",
                "`scripts/panic_payload_probe.rs`",
            )
        ],
        "expect": "row 1 no longer names 'check_panic_silence.py'",
    },
    {
        "label": "readme drops the validator",
        "edit": [(README, "validate_security_table.py", "validate_removed.py")],
        "expect": "no longer indexes scripts/validate_security_table.py",
    },
    {
        "label": "CI drops the self-test",
        "edit": [
            (
                WORKFLOW,
                "scripts/validate_security_table.py --self-test",
                "scripts/validate_hashes.py --self-test",
            )
        ],
        "expect": "no longer self-tests the security-table validator",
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

    tmp = Path(tempfile.mkdtemp(prefix="curbcut-security-table-"))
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
        print(f"{len(errors)} security-table check(s) failed", file=sys.stderr)
        return 1
    print("the tested-guarantees table is finite and names the real CI checks")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
