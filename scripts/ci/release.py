#!/usr/bin/env python3
"""Release helpers shared by the server and extension release workflows.

  release.py parse           --prefix v --tag v0.5.0-rc.1 [--expect-version 0.5.0]
  release.py previous-stable --prefix v --tag v0.5.0-rc.1
  release.py is-newest       --prefix v --tag v0.5.0
  release.py green-rc        --prefix v --workflow release.yml --tag v0.5.0 --sha <commit>
  release.py suggest-tag     --prefix v --version 0.4.0

`parse` checks that a tag is `<prefix>X.Y.Z` (a final) or `<prefix>X.Y.Z-rc.N` (a release candidate)
and that X.Y.Z is the version the repository says (`--expect-version`). It prints `key=value` lines,
ready for $GITHUB_OUTPUT.

`suggest-tag` names the release candidate a dry run pretends to release: `<prefix><version>-rc.1`,
or for the next patch when `<version>` already has its final tag (the state between a release and
the next version bump).

`green-rc` is the gate in front of every final tag: a final is allowed only on a commit that a
release candidate tag points at AND whose release workflow run, on that rc tag, finished green.

Tags come from `git tag` and runs from `gh run list`; `--tags-file` and `--runs-file` replace them
(one tag per line, and the JSON of `gh run list`), which is how the tests and a dry run use it.
Tests: python3 -m unittest scripts/ci/test_release.py
"""
import argparse
import json
import re
import subprocess
import sys

VERSION = r"(\d+)\.(\d+)\.(\d+)"


class ReleaseError(Exception):
    """The tag or the repository state is not one a release can go ahead with."""


def tag_pattern(prefix):
    return re.compile(rf"^{re.escape(prefix)}{VERSION}(?:-rc\.(\d+))?$")


def parse_tag(prefix, tag):
    """-> dict(kind, version, base, rc): `version` is the tag without its prefix."""
    m = tag_pattern(prefix).match(tag)
    if not m:
        raise ReleaseError(
            f"tag {tag!r} must look like {prefix}X.Y.Z (a release) or {prefix}X.Y.Z-rc.N (a release candidate)"
        )
    major, minor, patch, rc = m.groups()
    base = f"{major}.{minor}.{patch}"
    if rc is None:
        return {"kind": "final", "version": base, "base": base, "rc": ""}
    return {"kind": "rc", "version": f"{base}-rc.{rc}", "base": base, "rc": rc}


def version_key(base):
    return tuple(int(part) for part in base.split("."))


def stable_versions(prefix, tags):
    """The final (no `-`) tags among `tags`, as {tag: base version}."""
    out = {}
    for tag in tags:
        info = None
        try:
            info = parse_tag(prefix, tag.strip())
        except ReleaseError:
            continue
        if info["kind"] == "final":
            out[tag.strip()] = info["base"]
    return out


def previous_stable(prefix, tag, tags):
    """The highest stable tag below the version being released, or None."""
    base = version_key(parse_tag(prefix, tag)["base"])
    below = [(version_key(v), t) for t, v in stable_versions(prefix, tags).items() if version_key(v) < base]
    return max(below)[1] if below else None


def is_newest(prefix, tag, tags):
    """True when no stable tag is higher than the version being released (so `latest` may move)."""
    base = version_key(parse_tag(prefix, tag)["base"])
    return all(version_key(v) <= base for v in stable_versions(prefix, tags).values())


def suggest_tag(prefix, version, tags):
    if not re.fullmatch(VERSION, version):
        raise ReleaseError(f"{version!r} is not X.Y.Z")
    major, minor, patch = (int(p) for p in version.split("."))
    if f"{prefix}{version}" in {t.strip() for t in tags}:
        patch += 1
    return f"{prefix}{major}.{minor}.{patch}-rc.1"


def green_rc(prefix, tag, sha, rc_tags_at_sha, runs):
    """The rc tag whose release run was green on `sha`; ReleaseError (with the reason) when none.

    `rc_tags_at_sha`: every tag that points at `sha`. `runs`: dicts from `gh run list --json
    headBranch,headSha,conclusion,event,url` (for a tag run `headBranch` is the tag name).
    """
    base = parse_tag(prefix, tag)["base"]
    candidates = []
    for t in rc_tags_at_sha:
        try:
            info = parse_tag(prefix, t.strip())
        except ReleaseError:
            continue
        if info["kind"] == "rc" and info["base"] == base:
            candidates.append((int(info["rc"]), t.strip()))
    if not candidates:
        raise ReleaseError(
            f"no release candidate tag {prefix}{base}-rc.N points at commit {sha[:12]}. "
            f"Tag the release candidate on this commit first and wait for its run to go green."
        )
    candidates.sort(reverse=True)
    names = {t for _, t in candidates}
    if callable(runs):  # fetched only when there is something to look up
        runs = runs()
    for _, t in candidates:
        for run in runs:
            if (
                run.get("headBranch") == t
                and run.get("headSha") == sha
                and run.get("event") == "push"
                and run.get("conclusion") == "success"
            ):
                return t, run.get("url", "")
    seen = sorted(
        f"{run.get('headBranch')}: {run.get('conclusion') or run.get('status') or 'unknown'}"
        for run in runs
        if run.get("headBranch") in names and run.get("headSha") == sha
    )
    raise ReleaseError(
        f"release candidate tag(s) {', '.join(sorted(names))} point at commit {sha[:12]} but none has a "
        f"successful release run ({'; '.join(seen) if seen else 'no run found'}). "
        f"Fix what failed on main and tag the next release candidate."
    )


def read_lines(path):
    with open(path) as f:
        return [line.strip() for line in f if line.strip()]


def git_tags(points_at=None):
    cmd = ["git", "tag", "--list"]
    if points_at:
        cmd += ["--points-at", points_at]
    return subprocess.run(cmd, check=True, capture_output=True, text=True).stdout.split()


def gh_runs(workflow):
    result = subprocess.run(
        [
            "gh", "run", "list", "--workflow", workflow, "--event", "push", "--limit", "300",
            "--json", "headBranch,headSha,conclusion,status,event,url",
        ],
        capture_output=True, text=True,
    )
    if result.returncode != 0:
        raise ReleaseError(f"cannot list the runs of {workflow}: {result.stderr.strip() or 'gh failed'}")
    return json.loads(result.stdout)


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    for name in ("parse", "previous-stable", "is-newest", "green-rc", "suggest-tag"):
        s = sub.add_parser(name)
        s.add_argument("--prefix", required=True, help="tag prefix: v or extension-v")
        if name == "suggest-tag":
            s.add_argument("--version", required=True)
            s.add_argument("--tags-file")
        else:
            s.add_argument("--tag", required=True)
        if name in ("previous-stable", "is-newest", "green-rc"):
            s.add_argument("--tags-file")
        if name == "parse":
            s.add_argument("--expect-version", help="X.Y.Z the repository declares; the tag must match it")
        if name == "green-rc":
            s.add_argument("--workflow", required=True)
            s.add_argument("--sha", required=True)
            s.add_argument("--runs-file")
    args = p.parse_args(argv)

    try:
        if args.cmd == "parse":
            info = parse_tag(args.prefix, args.tag)
            if args.expect_version and info["base"] != args.expect_version:
                raise ReleaseError(
                    f"tag {args.tag} is for version {info['base']} but the repository says {args.expect_version}. "
                    f"Bump the version in a PR first (without the -rc.N suffix)."
                )
            for key in ("kind", "version", "base", "rc"):
                print(f"{key}={info[key]}")
        elif args.cmd == "previous-stable":
            tags = read_lines(args.tags_file) if args.tags_file else git_tags()
            print(previous_stable(args.prefix, args.tag, tags) or "")
        elif args.cmd == "is-newest":
            tags = read_lines(args.tags_file) if args.tags_file else git_tags()
            print("true" if is_newest(args.prefix, args.tag, tags) else "false")
        elif args.cmd == "suggest-tag":
            tags = read_lines(args.tags_file) if args.tags_file else git_tags()
            print(suggest_tag(args.prefix, args.version, tags))
        elif args.cmd == "green-rc":
            at_sha = read_lines(args.tags_file) if args.tags_file else git_tags(points_at=args.sha)
            runs = json.load(open(args.runs_file)) if args.runs_file else (lambda: gh_runs(args.workflow))
            rc_tag, url = green_rc(args.prefix, args.tag, args.sha, at_sha, runs)
            print(f"rc_tag={rc_tag}")
            print(f"rc_run={url}")
    except ReleaseError as e:
        print(f"::error::{e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
