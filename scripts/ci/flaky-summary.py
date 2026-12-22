#!/usr/bin/env python3
"""Append the tests that needed a retry (nextest JUnit) to the GitHub job summary.

Usage: flaky-summary.py <junit.xml> [title]
Writes to $GITHUB_STEP_SUMMARY when set, otherwise to stdout. Always exits 0: a flaky test
passed in the end and must not fail the job.
"""
import os
import sys
import xml.etree.ElementTree as ET


def main() -> None:
    path = sys.argv[1]
    title = sys.argv[2] if len(sys.argv) > 2 else "tests"
    flaky = []
    if os.path.exists(path):
        for case in ET.parse(path).getroot().iter("testcase"):
            if case.find("flakyFailure") is not None or case.find("flakyError") is not None:
                runs = len(case.findall("flakyFailure")) + len(case.findall("flakyError")) + 1
                flaky.append((f"{case.get('classname')} {case.get('name')}", runs))

    lines = []
    if flaky:
        lines.append(f"### Flaky {title} ({len(flaky)})")
        lines.append("")
        lines.append("Passed only after a retry. Fix or quarantine them.")
        lines.append("")
        for name, runs in flaky:
            lines.append(f"- `{name}` ({runs} runs)")
        lines.append("")
    else:
        lines.append(f"No flaky {title}.")
        lines.append("")

    out = "\n".join(lines)
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as f:
            f.write(out + "\n")
    else:
        print(out)


if __name__ == "__main__":
    main()
