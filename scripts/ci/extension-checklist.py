#!/usr/bin/env python3
"""The `extension-pr-checklist` check: a PR that changes `extension/**` must tick one box.

    extension-checklist.py --body-file BODY --files-file FILES

BODY is the pull request description, FILES the changed file names, one per line (a renamed
file lists both names). The check passes when nothing under `extension/` changed. Otherwise the
description must contain the template's line, ticked, exactly once:

    - [x] If this changes `extension/**`: I tried the login-dependent import flows by hand in a real browser.

The line is matched whole, so other text in the description cannot satisfy it: a quote, an indented
copy, a copy inside a code block or an HTML comment, or a line that only looks similar does not count.
Two copies (one ticked, one not) are ambiguous and fail.
"""
import argparse
import re
import sys

LINE = re.compile(
    r"^- \[(?P<mark>[ xX])\] If this changes `extension/\*\*`: "
    r"I tried the login-dependent import flows by hand in a real browser\.$"
)


def visible_lines(body: str) -> list[str]:
    """The description without HTML comments and fenced code blocks, which a reader never sees as text."""
    body = body.replace("\r\n", "\n").replace("\r", "\n")
    body = re.sub(r"<!--.*?-->", "", body, flags=re.S)
    lines, fenced = [], False
    for line in body.split("\n"):
        if re.match(r"^ {0,3}(```|~~~)", line):
            fenced = not fenced
            continue
        if not fenced:
            lines.append(line.rstrip())
    return lines


def touches_extension(files: list[str]) -> bool:
    return any(f.startswith("extension/") for f in files)


def check(body: str, files: list[str]) -> tuple[bool, str]:
    if not touches_extension(files):
        return True, "No file under extension/ changed: nothing to confirm."
    marks = [m.group("mark") for line in visible_lines(body) if (m := LINE.match(line))]
    if len(marks) == 1 and marks[0] in "xX":
        return True, "extension/ changed and the login-flow box is ticked."
    if len(marks) == 0:
        return False, "extension/ changed but the description has no checklist line for it (use the PR template)."
    if len(marks) > 1:
        return False, "The login-flow checklist line appears more than once: keep exactly one."
    return False, (
        "extension/ changed: try the login-dependent import flows by hand in a real browser "
        "(MakerWorld and Printables downloads), then tick the box in the pull request description."
    )


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--body-file", required=True)
    parser.add_argument("--files-file", required=True)
    args = parser.parse_args()
    body = open(args.body_file, encoding="utf-8").read()
    files = [l.strip() for l in open(args.files_file, encoding="utf-8").read().splitlines() if l.strip()]
    ok, message = check(body, files)
    print(("ok: " if ok else "FAIL: ") + message)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
