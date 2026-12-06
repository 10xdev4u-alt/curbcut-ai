#!/usr/bin/env python3
"""Self-test for the docs/RULES.md guard in curbcut-understand.

The guard is a Rust test. This script drives it from outside, two ways:

    scripts/rules_doc_selftest.py matrix   # mutate the document, expect the verdict
    scripts/rules_doc_selftest.py mutate   # break the guard, expect a named test to fail

Both run `cargo test --test rules_doc` in the checkout this file belongs to.

`matrix` writes each case's mutation to `docs/RULES.md`, runs the test, and
restores the file byte for byte in a `finally` block. Run it against a clean
tree: if it is interrupted the document is left mutated, and `git checkout --
docs/RULES.md` puts it back.

`mutate` edits the guard's source the same way and restores it. It names the
test that catches each mutation, so a clause no test covers is visible as GAP.
"""

import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DOC = os.path.join(ROOT, "docs/RULES.md")
TEST = os.path.join(ROOT, "crates/curbcut-understand/tests/rules_doc.rs")

FULL = '<table><tr><td>chunking</td><td>1</td></tr></table>'
PROSE = (
    "The version is `RULE_SET_VERSION`. A change to a rule's behavior is a version\n"
    "bump, not a silent edit, so a stored `Rationale` stays interpretable.\n"
)
SENT = "The version is `RULE_SET_VERSION`."
ROW = "| `distraction` | 2 | Score interruptions and suppress the highest band. |\n"

HTML = "contains raw HTML"
LINK = "Markdown link"
TAB = "contains a tab"
EMPTY = "empty list item"
ROW_MSG = "continuation row to a renderer"
SENT_MSG = "must name the constant in one paragraph"
HASH = "starts with `#` but is not an ATX heading"
BARE = "bare marker run"
INDENT = "is indented"

# Every needle that names a rejection maps to the stable code the guard prints.
# A guard message starts with `RULES_DOC_REJECT(<code>): `, so the matrix can
# require that code on the *first panic message* rather than any substring in
# the output: a page that echoes a needle back in a `{:?}` dump cannot satisfy
# a code it did not raise.
CODES = {
    HTML: "html",
    LINK: "link",
    TAB: "tab",
    EMPTY: "empty-item",
    ROW_MSG: "continuation-row",
    SENT_MSG: "version-sentence",
    HASH: "hash",
    BARE: "break",
    INDENT: "indent",
    "character reference": "char-ref",
    "exactly one line equal to the table header": "table-header",
    "but `Rule::version()` returns": "version-mismatch",
    "must have exactly one heading named `Rules`": "heading-count",
    "it must be level two": "heading-level",
}
CODES_MSG = "RULES_DOC_REJECT"
HEADER = "| Rule id | Version | What it does |"
SEP = "| --- | --- | --- |"


def matrix_cases():
    """(name, mutate, needles); needles None means the case must be accepted."""
    return [
        # A list that starts inside a newly entered or left quote.
        ("quote entry item 2, table",
         lambda t: t + f"\nLead.\n> 2. `still\n> 3. {FULL} still`\n", [HTML]),
        ("quote entry item 2, link title",
         lambda t: t.replace(PROSE, f"Lead.\n> 2. `x\n> 3. [y](/u \"{SENT}\") still`\n", 1),
         [LINK]),
        ("quote entry paren markers",
         lambda t: t + f"\nLead.\n> 2) `still\n> 3) {FULL} still`\n", [HTML]),
        ("quote entry item 0",
         lambda t: t + f"\nLead.\n> 0. `still\n> 1. {FULL} still`\n", [HTML]),
        ("quote entry item 9",
         lambda t: t + f"\nLead.\n> 9. `still\n> 9. {FULL} still`\n", [HTML]),
        ("quote entry nine-digit marker",
         lambda t: t + f"\nLead.\n> 123456789. `still\n> 2. {FULL} still`\n", [HTML]),
        ("depth-two entry",
         lambda t: t + f"\n> Para\n>> 2. `still\n>> 3. {FULL} still`\n", [HTML]),
        ("quote exit item 2",
         lambda t: t + f"\n> Para `code\n2. {FULL} still`\n", [HTML]),
        ("control: quote entry item 1",
         lambda t: t + f"\nLead.\n> 1. `still\n> 2. {FULL} still`\n", [HTML]),
        # Tabs are outside the subset.
        ("depth-2 ordered tab",
         lambda t: t + f"\n>> 1.\t `code\n>> x {FULL} still`\n", [TAB]),
        ("depth-2 bullet tab", lambda t: t + "\n>> -\t  x\n", [TAB]),
        ("spaced depth-2 space-tab", lambda t: t + "\n> > 1.  \tx\n", [TAB]),
        ("tab after quote marker", lambda t: t + "\n>\tx\n", [TAB]),
        ("tab after quote before bullet", lambda t: t + "\n>\t- x\n", [TAB]),
        ("tab after quote before heading", lambda t: t + "\n>\t## Head\n", [TAB]),
        ("tab in a sentence continuation",
         lambda t: t.replace(PROSE, "> The version is\n>\t`RULE_SET_VERSION`.\n", 1), [TAB]),
        ("mid-line tab", lambda t: t + "\nTwo\twords.\n", [TAB]),
        ("trailing tab", lambda t: t + "\nTwo words.\t\n", [TAB]),
        ("tab-only line", lambda t: t + "\n\t\n", [TAB]),
        ("tab in a fence stays legal", lambda t: t + "\n```text\na\tb\n```\n", None),
        # A lazy line joins a quoted paragraph, but never a deeper one.
        ("quoted sentence on a lazy line",
         lambda t: t.replace(PROSE, "> The version is\n`RULE_SET_VERSION`.\n", 1), None),
        ("quoted sentence, lazy line, quoted line",
         lambda t: t.replace(PROSE, "> The version\nis\n> `RULE_SET_VERSION`.\n", 1), None),
        ("control: lazy line then a list in a deeper quote",
         lambda t: t.replace(PROSE, ">> The version\n> is\n> 2. `RULE_SET_VERSION`.\n", 1),
         [SENT_MSG]),
        ("depth-2 lazy line",
         lambda t: t.replace(PROSE, ">> The version is\n> `RULE_SET_VERSION`.\n", 1), None),
        ("control: a deeper quote splits",
         lambda t: t.replace(PROSE, "> The version is\n>> `RULE_SET_VERSION`.\n", 1), [SENT_MSG]),
        # Segmentation agrees with the block model.
        ("two marker in an open paragraph",
         lambda t: t.replace(
             PROSE, "The version is\n2. `RULE_SET_VERSION`.\nA change is a bump.\n", 1),
         [SENT_MSG, "The version is 2. `RULE_SET_VERSION`. A change is a bump."]),
        # The cause named after the last table row.
        ("bare ordered marker", lambda t: t.replace(ROW, ROW + "2.\n", 1), [EMPTY]),
        ("spaced ordered marker", lambda t: t.replace(ROW, ROW + "2. \n", 1), [EMPTY]),
        ("bare plus marker", lambda t: t.replace(ROW, ROW + "+\n", 1), [EMPTY]),
        ("plain row", lambda t: t.replace(ROW, ROW + "plain\n", 1), [ROW_MSG]),
        ("pipe row", lambda t: t.replace(ROW, ROW + "| `evil` | 2 | X. |\n", 1), [ROW_MSG]),
        ("heading ends", lambda t: t.replace(ROW, ROW + "### Notes\n", 1), None),
        ("quote ends", lambda t: t.replace(ROW, ROW + "> note\n", 1), None),
        ("list ends", lambda t: t.replace(ROW, ROW + "- note\n", 1), None),
        ("fence ends", lambda t: t.replace(ROW, ROW + "``` info | x\ncode\n```\n", 1), None),
        # The restricted subset around the table.
        ("baseline", lambda t: t, None),
        ("two-space indent names indentation",
         lambda t: t.replace(ROW, ROW + "  plain\n", 1), [INDENT]),
        ("equals run names a marker run",
         lambda t: t.replace(ROW, ROW + "===\n", 1), [BARE]),
        ("hash reference names a heading", lambda t: t + "\n#360 is closed.\n", [HASH]),
        ("table restated in a wrapped span",
         lambda t: t + f"\nPara `code\n{FULL} still`\n", [HTML]),
        ("script-hidden sentence in a wrapped span",
         lambda t: t.replace(PROSE, f"Para `code\n<script>{SENT}</script> still`\n", 1), [HTML]),
        ("link definition outside a span",
         lambda t: t + f"\n[a]: /u \"{SENT}\"\n", [LINK]),
        ("character reference pipe",
         lambda t: t + "\n&#124; chunking &#124; 2 &#124; Group.\n", ["character reference"]),
        ("second table under another section",
         lambda t: t.replace(
             "\n## Pure functions\n",
             f"\n{HEADER}\n{SEP}\n| `evil` | 2 | Fabricated. |\n\n## Pure functions\n", 1),
         ["exactly one line equal to the table header"]),
        ("version drift",
         lambda t: t.replace("| `chunking` | 2 |", "| `chunking` | 1 |", 1),
         ["but `Rule::version()` returns"]),
        ("legitimate four-space bullet padding",
         lambda t: t + "\n-    `code\nlazy Vec<T> still` done.\n", None),
        ("legitimate depth-2 four-space padding",
         lambda t: t + "\n> > 1.    `code\n> > still` done.\n", None),
        ("list before quote, sentence split",
         lambda t: t.replace(PROSE, "- > The version is\n> `RULE_SET_VERSION`.\n", 1),
         [SENT_MSG]),
        ("list before quote, wrapped table",
         lambda t: t + f"\n- > Tail `still\n> x {FULL} still`\n", [HTML]),
        ("quote before list keeps the sentence",
         lambda t: t.replace(PROSE, "> - > The version is\n> `RULE_SET_VERSION`.\n", 1),
         None),
        ("list before quote, lazy line",
         lambda t: t.replace(PROSE, "- > The version is\n`RULE_SET_VERSION`.\n", 1),
         None),
        ("quote before list, item 2 in the outer quote",
         lambda t: t.replace(PROSE, "> - > The version\n> 2. `RULE_SET_VERSION`.\n", 1),
         [SENT_MSG]),
        ("rules heading renamed",
         lambda t: t.replace("## Rules\n", "## Rulez\n", 1),
         ["must have exactly one heading named `Rules`"]),
        ("rules heading at level one",
         lambda t: t.replace("## Rules\n", "# Rules\n", 1),
         ["it must be level two"]),
        ("legitimate wrapped span in a quote",
         lambda t: t + "\n> Para `Vec<T>\n> still` done.\n", None),
    ]


AT_BLOCK = "Some(paragraph) => had_list || paragraph.in_list || depth != paragraph.depth,"
JOIN = "Some(paragraph) if !had_list && leading_quotes <= paragraph.leading_quotes"
PARAGRAPH_JOIN = (
    "            open,\n"
    "            Some(paragraph) if !had_list && leading_quotes <= paragraph.leading_quotes\n"
    "        );\n"
    "        if joins {\n"
    "            if !current.is_empty() {"
)


def mutations():
    """(name, old, new, tests that must fail)."""
    return [
        ("drop the in-list clause from at_block_start", AT_BLOCK,
         "Some(paragraph) => had_list || depth != paragraph.depth,",
         ["a_paragraph_inside_a_list_accepts_any_number"]),
        ("drop the depth-change clause from at_block_start", AT_BLOCK,
         "Some(paragraph) => had_list || paragraph.in_list,",
         ["a_marker_at_quote_entry_starts_a_list"]),
        ("drop the already-stripped clause from at_block_start", AT_BLOCK,
         "Some(paragraph) => paragraph.in_list || depth != paragraph.depth,",
         ["a_nested_marker_inside_a_paragraph_starts_a_list"]),
        ("make the check_blocks join strict", JOIN,
         "Some(paragraph) if !had_list && leading_quotes == paragraph.leading_quotes",
         ["a_span_crosses_a_lazy_line_into_a_quote"]),
        ("make the section_paragraphs join strict", PARAGRAPH_JOIN,
         PARAGRAPH_JOIN.replace(
             "leading_quotes <= paragraph.leading_quotes",
             "leading_quotes == paragraph.leading_quotes"),
         ["a_lazy_line_joins_a_quoted_paragraph"]),
        ("drop container order from the check_blocks join", JOIN,
         "Some(paragraph) if !had_list && depth <= paragraph.depth",
         ["a_list_before_a_quote_splits_a_wrapped_span"]),
        ("drop container order from the section_paragraphs join", PARAGRAPH_JOIN,
         PARAGRAPH_JOIN.replace(
             "leading_quotes <= paragraph.leading_quotes", "depth <= paragraph.depth"),
         ["a_list_before_a_quote_ends_the_paragraph"]),
        ("remove the tab ban", "if line.raw.contains('\\t') {",
         "if false && line.raw.contains('\\t') {", ["a_tab_outside_a_fence_is_rejected"]),
        ("remove the empty-item ban", "if empty_list_item(raw) {",
         "if false && empty_list_item(raw) {", ["an_empty_ordered_item_is_rejected"]),
        ("allow a continuation row after the table", "let ends_table = line.in_fence",
         "let ends_table = true || line.in_fence",
         ["a_plain_line_after_the_last_row_is_a_continuation_row"]),
        ("treat four spaces of padding as indented", "index - marker > 4",
         "index - marker > 3", ["a_marker_may_pad_four_spaces_but_not_five"]),
        ("drop leading-zero handling from the number test",
         "if block_start || text[..index].trim_start_matches('0') == \"1\" {",
         "if block_start || &text[..index] == \"1\" {",
         ["only_one_interrupts_a_plain_paragraph"]),
        ("let any number interrupt a plain paragraph",
         "if block_start || text[..index].trim_start_matches('0') == \"1\" {",
         "if true {", ["only_one_interrupts_a_plain_paragraph"]),
        ("stop ending the table at a heading",
         "|| matches!(block_start(rest), BlockStart::Heading);",
         "|| matches!(block_start(rest), BlockStart::Blank);",
         ["a_heading_after_the_last_row_ends_the_table"]),
        ("remove the escaped-backtick gate from code_spans",
         "if escaped_at(bytes, index) {",
         "if false && escaped_at(bytes, index) {",
         ["an_escaped_backtick_cannot_open_a_span"]),
        ("let a lazy line replace the open paragraph's depth",
         "        current.push_str(rest);\n    }\n    finish(&mut current, &mut paragraphs);",
         "        open = Some(OpenParagraph {\n            depth,\n            leading_quotes,\n"
         "            in_list: had_list,\n        });\n"
         "        current.push_str(rest);\n    }\n"
         "    finish(&mut current, &mut paragraphs);",
         ["a_lazy_line_then_a_quoted_line_stays_one_paragraph"]),
    ]


def is_panic_header(line):
    """Whether `line` opens a panic message."""
    return "panicked at" in line and line.rstrip().endswith(":")


def panic_messages(output):
    """Every panic message in a test run, in output order.

    Rust prints `thread '<name>' panicked at <file>:<line>:` and then the
    message, which may wrap. A message ends at the next panic header or at the
    `note: run with` backtrace hint, so text outside one (a test name, an echoed
    source line) cannot be read as a reason.

    Libtest lists failures in completion order, which is not stable across
    runs, so a caller must treat these as a set rather than take the first.
    """
    lines = output.splitlines()
    messages = []
    index = 0
    while index < len(lines):
        if is_panic_header(lines[index]):
            collected = []
            for following in lines[index + 1:]:
                if is_panic_header(following) or following.startswith("note:"):
                    break
                collected.append(following)
            message = "\n".join(collected).strip()
            if message:
                messages.append(message)
        index += 1
    return messages


def stable_code(message):
    """The `RULES_DOC_REJECT(<code>)` a message names, or None.

    `assert_eq!` and `assert!` with a message print it after
    "assertion `left == right` failed: " or "assertion failed: ", so the code
    sits behind that frame. Only the start of the first line counts: an echoed
    document string that happens to contain a code cannot satisfy it.
    """
    first = message.splitlines()[0].strip()
    for frame in ("assertion `left == right` failed: ", "assertion failed: "):
        if first.startswith(frame):
            first = first[len(frame):]
            break
    if not first.startswith(f"{CODES_MSG}("):
        return None
    end = first.find(")")
    if end < 0:
        return None
    return first[len(CODES_MSG) + 1:end]


def reason_matches(output, needles):
    """True when the run's rejections are exactly the expected reasons.

    A case mutates the document one way and expects one reason, so the set of
    codes every panic names must equal the expected set: an extra uncoded or
    different failure is not the reason the case claims. Set equality keeps the
    verdict stable when two tests report the same failure in either order.
    Any needle without a code must appear inside one of the messages, which is
    where a guard prints the text it read.
    """
    messages = panic_messages(output)
    if not messages:
        return False
    codes = [stable_code(message) for message in messages]
    expected = {CODES[needle] for needle in needles if needle in CODES}
    if not expected:
        return False
    if None in codes or set(codes) != expected:
        return False
    for needle in needles:
        if needle not in CODES and not any(needle in message for message in messages):
            return False
    return True


def build():
    """Compile the test binary and report whether it built."""
    return subprocess.run(
        ["cargo", "test", "-q", "-p", "curbcut-understand", "--test", "rules_doc",
         "--no-run"],
        cwd=ROOT, capture_output=True, text=True, timeout=900)


def run_test(filter_=None):
    command = ["cargo", "test", "-q", "-p", "curbcut-understand", "--test", "rules_doc"]
    if filter_:
        command.append(filter_)
    return subprocess.run(command, cwd=ROOT, capture_output=True, text=True, timeout=900)


def rewrite(path, text):
    with open(path, "w", encoding="utf-8", newline="") as handle:
        handle.write(text)


def matrix():
    with open(DOC, encoding="utf-8", newline="") as handle:
        base = handle.read()
    cases = matrix_cases()
    passed = 0
    try:
        for name, mutate, needles in cases:
            rewrite(DOC, mutate(base))
            run = run_test()
            rewrite(DOC, base)
            output = run.stdout + run.stderr
            if needles is None:
                good = run.returncode == 0
                verdict = "accepted" if good else "REJECTED"
            else:
                matched = run.returncode != 0 and reason_matches(output, needles)
                good = matched
                verdict = "correct reason" if good else "WRONG reason"
            passed += good
            print(f"{'OK ' if good else 'BAD'} {name:<44} {verdict} (exit {run.returncode})")
            if not good:
                for line in output.splitlines():
                    if "panicked at" in line:
                        print(f"      {line.strip()[:170]}")
                        break
    finally:
        rewrite(DOC, base)
    print(f"{passed}/{len(cases)} cases at the intended verdict")
    return 0 if passed == len(cases) else 1


def mutate():
    with open(TEST, encoding="utf-8", newline="") as handle:
        base = handle.read()
    cases = mutations()
    caught = 0
    try:
        for name, old, new, tests in cases:
            if old not in base:
                print(f"GAP {name:<52} anchor missing")
                continue
            rewrite(TEST, base.replace(old, new, 1))
            # A mutation that does not compile is a GAP, not a caught mutation:
            # without this a broken edit could "fail" the run for the wrong
            # reason, and a compile error that echoes the source could look
            # like the named test failed.
            compiled = build()
            if compiled.returncode != 0:
                rewrite(TEST, base)
                print(f"GAP {name:<52} does not compile")
                continue
            failures = []
            for test in tests:
                run = run_test(test)
                output = run.stdout + run.stderr
                # A filter matching nothing exits 0, and a compile error or an
                # echoed source line is not a failure of this test: require the
                # per-test failure section libtest prints.
                failed = run.returncode != 0 and f"---- {test} stdout ----" in output
                if failed:
                    failures.append(test)
            rewrite(TEST, base)
            good = bool(failures)
            caught += good
            print(f"{'OK ' if good else 'GAP'} {name:<52} "
                  f"{'caught by ' + failures[0] if good else 'UNCAUGHT'}")
    finally:
        rewrite(TEST, base)
    print(f"{caught}/{len(cases)} mutations caught by a named test")
    return 0 if caught == len(cases) else 1


def main(argv):
    if len(argv) != 2 or argv[1] not in {"matrix", "mutate"}:
        print(__doc__.strip())
        return 2
    return matrix() if argv[1] == "matrix" else mutate()


if __name__ == "__main__":
    sys.exit(main(sys.argv))
