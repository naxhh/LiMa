#!/usr/bin/env python3
"""The `extension-pr-checklist` check: a PR that changes the extension's code must tick one box.

    extension-checklist.py --body-file BODY --files-file FILES

BODY is the pull request description, FILES the changed file names, one per line (a renamed
file lists both names). The check passes when no extension code changed: see `is_extension_code`
(README, tests, generated types, styles, scripts, e2e and lockfile changes don't count).
Otherwise the description must contain the template's line, ticked, exactly once:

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


CODE_SUFFIXES = (".ts", ".tsx", ".js", ".jsx", ".mjs")


def is_extension_code(path: str) -> bool:
    """Code that runs in the browser, so only a person can say the login flows still work.

    That is the TypeScript and JavaScript under `extension/src/`, and `extension/wxt.config.ts`
    (it writes the manifest: permissions and content scripts). Not code: tests, the generated API
    types (`src/gen/`), styles, and everything outside `src/` (README, scripts, e2e, store
    listing, lockfile).
    """
    if path == "extension/wxt.config.ts":
        return True
    if not path.startswith("extension/src/") or not path.endswith(CODE_SUFFIXES):
        return False
    name = path.rsplit("/", 1)[-1]
    is_test = ".test." in name or ".spec." in name
    return not is_test and not path.startswith("extension/src/gen/")


def touches_extension(files: list[str]) -> bool:
    return any(is_extension_code(f) for f in files)


def check(body: str, files: list[str]) -> tuple[bool, str]:
    if not touches_extension(files):
        return True, "No extension code changed: nothing to confirm."
    marks = [m.group("mark") for line in visible_lines(body) if (m := LINE.match(line))]
    if len(marks) == 1 and marks[0] in "xX":
        return True, "Extension code changed and the login-flow box is ticked."
    if len(marks) == 0:
        return False, "Extension code changed but the description has no checklist line for it (use the PR template)."
    if len(marks) > 1:
        return False, "The login-flow checklist line appears more than once: keep exactly one."
    return False, (
        "Extension code changed: try the login-dependent import flows by hand in a real browser "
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
