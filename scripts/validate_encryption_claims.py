#!/usr/bin/env python3
"""Fail if the docs promise at-rest encryption that the code does not implement.

Issue #256 (CC-132) found the front page saying profiles live "in an encrypted
local store", and the architecture and threat-model tables listing "SQLCipher",
"encrypted DB", and "RAM + encrypted cache" as present-tense facts. The store
crates are in-memory only (SECURITY.md, docs/PRIVACY_FINDINGS.md F-01, CC-093),
so those phrases are false as written.

This guard rejects each exact phrase unless its own line carries an F-01 /
CC-093 / "planned" marker, requires the honest README sentence that says where
profiles live today, and keeps F-01 OPEN. It checks declared text, not the
store code. Run ``--self-test`` to apply every named mutation to a pristine
copy and require detection. Every mutation source is preflighted.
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
ARCHITECTURE = "docs/ARCHITECTURE.md"
THREAT = "docs/THREAT_MODEL.md"
INVENTORY = "docs/DATA_INVENTORY.md"
FINDINGS = "docs/PRIVACY_FINDINGS.md"
WORKFLOW = ".github/workflows/ci.yml"

DOCUMENTS = (README, ARCHITECTURE, THREAT, INVENTORY, FINDINGS, WORKFLOW)

# A dishonest phrase is allowed only on a line that admits the store is not
# encrypted yet AND names the tracking finding. Requiring both halves stops a
# stray "planned" elsewhere in the sentence from excusing the claim.
QUALIFIER = re.compile(r"(?i)\b(?:planned|none today|not implemented)\b")
FINDING_REF = re.compile(r"(?i)\b(?:f-01|cc-093)\b")

# The model-signing claim is a different gap: the SHA-256 pin is real and
# tested, the production signature backend is not wired. Require the concrete
# qualifier and the tracking finding, not just the word "planned".
SIGNING_QUALIFIERS = re.compile(r"(?i)\b(?:test-only|no production loader)\b")
SIGNING_REF = re.compile(r"(?i)\b(?:f-01|cc-093|cc-094)\b")

# Phrases that must never appear as fact, with or without a nearby marker.
STRICT_PHRASES = (
    (README, "encrypted local store"),
    (ARCHITECTURE, "encrypted DB"),
    (ARCHITECTURE, "SQLite | SQLCipher"),
    (THREAT, "RAM + encrypted cache"),
)

# Phrases that legitimately appear in a "planned" row, but only when the same
# line also names F-01/CC-093 and says the feature is not implemented today.
MARKED_PHRASES = (
    (ARCHITECTURE, "encrypted with SQLCipher/Stronghold"),
    (THREAT, "SQLCipher with a key in the OS keychain"),
)

README_HONEST = (
    "Profiles, app layouts, and preferences live in a local in-memory store "
    "today; encryption at rest is specified but not implemented (F-01/CC-093)."
)

# Rows that describe stored classes. A row may name SQLCipher, but only next
# to a marker that says it is planned.
GUARDED_ROWS = (
    (ARCHITECTURE, "Text/OCR"),
    (ARCHITECTURE, "Profiles/settings"),
    (ARCHITECTURE, "App layouts"),
    (ARCHITECTURE, "Learned simplifications"),
    (THREAT, "OCR text"),
    (THREAT, "Profiles"),
    (THREAT, "App layouts"),
    (THREAT, "Learned simplifications"),
)

ENCRYPTION_WORDS = ("sqlcipher", "encryption", "encrypted")

# Directory-map lines that describe a crate's responsibilities.
GUARDED_LINES = ((ARCHITECTURE, "curbcut-store/"),)

# The inventory is the source of truth the tables defer to.
PLANNED_CLASSES = ("DC-13", "DC-14", "DC-15")

SIGNED_MODEL = re.compile(r"(?i)\bsigned\b.*\bmodel|\bmodel\b.*\bsigned\b")


def flatten(text: str) -> str:
    return " ".join(text.lower().split())


def table_cells(text: str, first_cell: str) -> list[str] | None:
    for line in text.splitlines():
        stripped = line.strip()
        if not (stripped.startswith("|") and stripped.endswith("|")):
            continue
        cells = [cell.strip() for cell in stripped.strip("|").split("|")]
        if cells and cells[0] == first_cell:
            return cells
    return None


def marker(text: str) -> bool:
    return (
        QUALIFIER.search(text) is not None and FINDING_REF.search(text) is not None
    )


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

    # A strict phrase is never excused: if it is on the page, the page is
    # claiming it as fact. Matching is case-insensitive so a capital letter
    # cannot slip past the only guard on the hero sentence.
    for relative, phrase in STRICT_PHRASES:
        for line in documents[relative].splitlines():
            if phrase.lower() in line.lower():
                errors.append(
                    f"{relative} still claims {phrase!r} as a present fact"
                )
                break

    # A marked phrase may stay, but only next to both halves of the marker.
    for relative, phrase in MARKED_PHRASES:
        for line in documents[relative].splitlines():
            if phrase.lower() in line.lower() and not marker(line):
                errors.append(
                    f"{relative} still claims {phrase!r} without a planned "
                    "qualifier and an F-01/CC-093 reference"
                )
                break

    readme = documents[README]
    if README_HONEST not in readme:
        errors.append(
            "README.md no longer states where profiles live today "
            "(the local in-memory store sentence)"
        )

    for relative, first_cell in GUARDED_ROWS:
        cells = table_cells(documents[relative], first_cell)
        if cells is None:
            errors.append(f"{relative} has no {first_cell!r} row")
            continue
        row = "|".join(cells)
        if any(word in row.lower() for word in ENCRYPTION_WORDS) and not marker(row):
            errors.append(
                f"{relative} {first_cell!r} row claims encryption without a "
                "planned marker"
            )

    for line in documents[THREAT].splitlines():
        if SIGNED_MODEL.search(line) and not (
            SIGNING_QUALIFIERS.search(line) and SIGNING_REF.search(line)
        ):
            errors.append(
                "THREAT_MODEL.md still claims models are signed without the "
                "test-only HMAC / no-production-loader qualifier"
            )
            break

    # Directory-map lines in the architecture doc describe what each crate
    # ships. An encryption word there needs the same planned marker as a row.
    for relative, anchor in GUARDED_LINES:
        for line in documents[relative].splitlines():
            if not line.lstrip().startswith(anchor):
                continue
            if any(word in line.lower() for word in ENCRYPTION_WORDS) and not marker(
                line
            ):
                errors.append(
                    f"{relative} {anchor!r} line claims encryption without a "
                    "planned marker"
                )
            break

    f01 = table_cells(documents[FINDINGS], "F-01")
    if f01 is None:
        errors.append("PRIVACY_FINDINGS.md has no F-01 row")
    else:
        if len(f01) < 5:
            errors.append("F-01 row is truncated")
        else:
            if f01[2] != "OPEN":
                errors.append(f"PRIVACY_FINDINGS.md F-01 is {f01[2]!r}, no longer OPEN")
            if "in-memory" not in flatten(f01[4]):
                errors.append("F-01 summary no longer records the in-memory store")

    for dc in PLANNED_CLASSES:
        cells = table_cells(documents[INVENTORY], dc)
        if cells is None:
            errors.append(f"DATA_INVENTORY.md has no {dc} row")
            continue
        if len(cells) < 11:
            errors.append(f"DATA_INVENTORY.md {dc} row is truncated")
            continue
        if cells[9] != "planned":
            errors.append(
                f"DATA_INVENTORY.md {dc} code status is {cells[9]!r}, not 'planned'"
            )
        if "F-01" not in cells[10]:
            errors.append(f"DATA_INVENTORY.md {dc} no longer links F-01")

    if "validate_encryption_claims.py" not in flatten(readme):
        errors.append("README.md no longer indexes scripts/validate_encryption_claims.py")

    workflow = documents[WORKFLOW]
    if "scripts/validate_encryption_claims.py --self-test" not in workflow:
        errors.append("CI no longer self-tests the encryption-claims validator")
    if not re.search(r"python3 scripts/validate_encryption_claims\.py\n", workflow):
        errors.append("CI no longer runs the encryption-claims validator")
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
        "label": "readme encrypted-store promise restored",
        "edit": [
            (
                README,
                README_HONEST,
                "Profiles, app layouts, and preferences live in an encrypted "
                "local store.",
            )
        ],
        "expect": "README.md still claims 'encrypted local store'",
    },
    {
        "label": "architecture encrypted DB restored",
        "edit": [
            (
                ARCHITECTURE,
                "| Text/OCR | RAM + model cache | none today; cache encryption planned (F-01, CC-093) |",
                "| Text/OCR | RAM + model cache | encrypted DB |",
            )
        ],
        "expect": "ARCHITECTURE.md still claims 'encrypted DB'",
    },
    {
        "label": "architecture SQLite / SQLCipher restored",
        "edit": [
            (
                ARCHITECTURE,
                "| Profiles/settings | SQLite (planned) | SQLCipher planned (F-01, CC-093) | until deleted |",
                "| Profiles/settings | SQLite | SQLCipher | until deleted |",
            )
        ],
        "expect": "ARCHITECTURE.md still claims 'SQLite | SQLCipher'",
    },
    {
        "label": "architecture stack row drops the planned marker",
        "edit": [
            (
                ARCHITECTURE,
                "| Storage | SQLite (via `sqlx` or `rusqlite`), encrypted with SQLCipher/Stronghold (planned; F-01/CC-093) |",
                "| Storage | SQLite (via `sqlx` or `rusqlite`), encrypted with SQLCipher/Stronghold |",
            )
        ],
        "expect": "ARCHITECTURE.md still claims 'encrypted with SQLCipher/Stronghold'",
    },
    {
        "label": "threat model encrypted cache restored",
        "edit": [
            (
                THREAT,
                "| OCR text | RAM + model cache | session + LRU | none today; cache encryption planned (F-01, CC-093) | never |",
                "| OCR text | RAM + encrypted cache | session + LRU | at rest | never |",
            )
        ],
        "expect": "THREAT_MODEL.md still claims 'RAM + encrypted cache'",
    },
    {
        "label": "threat model keychain cipher restored",
        "edit": [
            (
                THREAT,
                "- SQLCipher with a key in the OS keychain (Keychain / DPAPI / libsecret) is planned, not implemented (F-01/CC-093); the store is in-memory only today.",
                "- SQLCipher with a key in the OS keychain (Keychain / DPAPI / libsecret).",
            )
        ],
        "expect": "THREAT_MODEL.md still claims 'SQLCipher with a key in the OS keychain'",
    },
    {
        "label": "threat model row loses its planned marker",
        "edit": [
            (
                THREAT,
                "| Profiles | SQLite (planned) | until deleted | SQLCipher planned (F-01, CC-093) | never |",
                "| Profiles | SQLite | until deleted | SQLCipher | never |",
            )
        ],
        "expect": "THREAT_MODEL.md 'Profiles' row claims encryption without a planned marker",
    },
    {
        "label": "threat model bare signed-model claim restored",
        "edit": [
            (
                THREAT,
                "  - Models pinned by hash; a test-only HMAC release-MAC guard verifies the pin, with no production loader and no Ed25519 backend wired (CC-094); no remote model download at runtime.",
                "  - Models pinned by hash and signed; no remote model download at runtime.",
            )
        ],
        "expect": "THREAT_MODEL.md still claims models are signed",
    },
    {
        "label": "readme loses where profiles live today",
        "edit": [(README, README_HONEST, "Profiles and preferences live in memory.")],
        "expect": "README.md no longer states where profiles live today",
    },
    {
        "label": "architecture profiles row deleted",
        "edit": [
            (
                ARCHITECTURE,
                "| Profiles/settings | SQLite (planned) | SQLCipher planned (F-01, CC-093) | until deleted |\n",
                "",
            )
        ],
        "expect": "ARCHITECTURE.md has no 'Profiles/settings' row",
    },
    {
        "label": "F-01 flipped to mitigated",
        "edit": [(FINDINGS, "| F-01 | HIGH | OPEN |", "| F-01 | HIGH | MITIGATED |")],
        "expect": "F-01 is 'MITIGATED', no longer OPEN",
    },
    {
        "label": "F-01 summary loses the in-memory store",
        "edit": [
            (
                FINDINGS,
                "the store crates implement only in-memory maps",
                "the store crates implement SQLCipher maps",
            )
        ],
        "expect": "F-01 summary no longer records the in-memory store",
    },
    {
        "label": "inventory class status flipped to implemented",
        "edit": [
            (
                INVENTORY,
                "| consent | none required to author, sync is separately opt-in | opt-in | derived | planned | F-01, F-09 |",
                "| consent | none required to author, sync is separately opt-in | opt-in | derived | implemented | F-01, F-09 |",
            )
        ],
        "expect": "DATA_INVENTORY.md DC-13 code status is 'implemented', not 'planned'",
    },
    {
        "label": "readme drops the validator",
        "edit": [
            (README, "validate_encryption_claims.py", "validate_removed.py")
        ],
        "expect": "no longer indexes scripts/validate_encryption_claims.py",
    },
    {
        "label": "CI drops the self-test",
        "edit": [
            (
                WORKFLOW,
                "scripts/validate_encryption_claims.py --self-test",
                "scripts/validate_hashes.py --self-test",
            )
        ],
        "expect": "no longer self-tests the encryption-claims validator",
    },
    {
        "label": "CI drops the plain run",
        "edit": [
            (
                WORKFLOW,
                "python3 scripts/validate_encryption_claims.py\n",
                "python3 scripts/validate_security_table.py\n",
            )
        ],
        "expect": "no longer runs the encryption-claims validator",
    },
    {
        "label": "readme encrypted-store promise with a distant planned marker",
        "edit": [
            (
                README,
                README_HONEST,
                "Profiles, app layouts, and preferences live in an encrypted "
                "local store. A password manager is planned.",
            )
        ],
        "expect": "README.md still claims 'encrypted local store'",
    },
    {
        "label": "readme encrypted-store promise in capitals",
        "edit": [
            (README, README_HONEST, "Profiles live in an Encrypted local store.")
        ],
        "expect": "README.md still claims 'encrypted local store'",
    },
    {
        "label": "architecture stack row drops the finding reference",
        "edit": [
            (
                ARCHITECTURE,
                "| Storage | SQLite (via `sqlx` or `rusqlite`), encrypted with SQLCipher/Stronghold (planned; F-01/CC-093) |",
                "| Storage | SQLite (via `sqlx` or `rusqlite`), encrypted with SQLCipher/Stronghold (planned) |",
            )
        ],
        "expect": "ARCHITECTURE.md still claims 'encrypted with SQLCipher/Stronghold'",
    },
    {
        "label": "architecture store line drops the planned marker",
        "edit": [
            (
                ARCHITECTURE,
                "In-memory maps and plan cache (SQLite, migrations, encryption planned; F-01/CC-093)",
                "SQLite schema, migrations, repositories, encryption, plan cache",
            )
        ],
        "expect": "ARCHITECTURE.md 'curbcut-store/' line claims encryption",
    },
    {
        "label": "threat model signed-model claim keeps only a planned word",
        "edit": [
            (
                THREAT,
                "  - Models pinned by hash; a test-only HMAC release-MAC guard verifies the pin, with no production loader and no Ed25519 backend wired (CC-094); no remote model download at runtime.",
                "  - Models pinned by hash and signed; a production model loader is planned.",
            )
        ],
        "expect": "THREAT_MODEL.md still claims models are signed",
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
    # A stale fixture must fail loudly instead of passing vacuously, so check
    # every mutation source before touching any file.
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

    tmp = Path(tempfile.mkdtemp(prefix="curbcut-encryption-claims-"))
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
        print(f"{len(errors)} encryption-claim check(s) failed", file=sys.stderr)
        return 1
    print("the docs describe the in-memory store and mark at-rest encryption planned")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
