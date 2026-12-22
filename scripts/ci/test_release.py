"""Tests for scripts/ci/release.py: python3 -m unittest scripts/ci/test_release.py"""
import json
import os
import stat
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, os.path.dirname(__file__))
import release  # noqa: E402

SCRIPT = os.path.join(os.path.dirname(__file__), "release.py")
SHA = "a" * 40
OTHER = "b" * 40

REPO_TAGS = [
    "v0.1.0", "v0.2.0", "v0.3.0", "v0.4.0", "v0.9.0", "v0.10.0",
    "v0.5.0-rc.1", "v0.5.0-rc.2", "extension-v0.2.0", "extension-v0.3.0", "extension-updates", "nightly",
]


def run(prefix, workflow_tag, conclusion="success", sha=SHA, event="push"):
    return {"headBranch": workflow_tag, "headSha": sha, "conclusion": conclusion, "event": event, "status": "completed",
            "url": f"https://github.com/x/y/actions/runs/{abs(hash(workflow_tag + sha)) % 1000}"}


class Parse(unittest.TestCase):
    def test_final_and_rc(self):
        self.assertEqual(release.parse_tag("v", "v1.2.3"),
                         {"kind": "final", "version": "1.2.3", "base": "1.2.3", "rc": ""})
        self.assertEqual(release.parse_tag("v", "v1.2.3-rc.4"),
                         {"kind": "rc", "version": "1.2.3-rc.4", "base": "1.2.3", "rc": "4"})

    def test_extension_prefix_is_not_a_server_tag(self):
        with self.assertRaises(release.ReleaseError):
            release.parse_tag("v", "extension-v0.3.0")
        self.assertEqual(release.parse_tag("extension-v", "extension-v0.3.0-rc.1")["kind"], "rc")

    def test_rejects_anything_else(self):
        for bad in ["v1.2", "v1.2.3-beta.1", "v1.2.3-rc", "v1.2.3-rc.1-x", "1.2.3", "v1.2.3.4", "vx"]:
            with self.assertRaises(release.ReleaseError, msg=bad):
                release.parse_tag("v", bad)


class Selection(unittest.TestCase):
    def test_previous_stable_is_the_highest_stable_below(self):
        self.assertEqual(release.previous_stable("v", "v0.5.0-rc.1", REPO_TAGS), "v0.4.0")
        self.assertEqual(release.previous_stable("v", "v0.5.0", REPO_TAGS), "v0.4.0")
        # the rc tags and the extension tags are never candidates
        self.assertEqual(release.previous_stable("v", "v0.9.0", REPO_TAGS), "v0.4.0")
        # compared as numbers, not text: 0.10.0 is above 0.9.0
        self.assertEqual(release.previous_stable("v", "v0.10.1", REPO_TAGS), "v0.10.0")
        self.assertEqual(release.previous_stable("v", "v0.9.1-rc.1", REPO_TAGS), "v0.9.0")
        # a patch on an old line
        self.assertEqual(release.previous_stable("v", "v0.3.1", REPO_TAGS), "v0.3.0")

    def test_previous_stable_none(self):
        self.assertIsNone(release.previous_stable("v", "v0.1.0", REPO_TAGS))
        self.assertIsNone(release.previous_stable("v", "v0.1.0", []))

    def test_previous_stable_for_the_extension(self):
        self.assertEqual(release.previous_stable("extension-v", "extension-v0.3.1-rc.1", REPO_TAGS), "extension-v0.3.0")

    def test_is_newest(self):
        self.assertTrue(release.is_newest("v", "v0.11.0", REPO_TAGS))
        self.assertTrue(release.is_newest("v", "v0.10.0", REPO_TAGS))
        self.assertFalse(release.is_newest("v", "v0.9.1", REPO_TAGS))
        self.assertFalse(release.is_newest("v", "v0.4.1", REPO_TAGS))


class Suggest(unittest.TestCase):
    def test_suggest_tag(self):
        # 0.4.0 is already released, so the next candidate is 0.4.1; 0.5.0 is not released yet
        self.assertEqual(release.suggest_tag("v", "0.4.0", REPO_TAGS), "v0.4.1-rc.1")
        self.assertEqual(release.suggest_tag("v", "0.5.0", REPO_TAGS), "v0.5.0-rc.1")
        self.assertEqual(release.suggest_tag("extension-v", "0.3.0", REPO_TAGS), "extension-v0.3.1-rc.1")
        with self.assertRaises(release.ReleaseError):
            release.suggest_tag("v", "0.5", REPO_TAGS)


class GreenRc(unittest.TestCase):
    def check(self, tags, runs, tag="v0.5.0", sha=SHA):
        return release.green_rc("v", tag, sha, tags, runs)

    def test_green_rc(self):
        tag, url = self.check(["v0.5.0-rc.1"], [run("v", "v0.5.0-rc.1")])
        self.assertEqual(tag, "v0.5.0-rc.1")
        self.assertTrue(url.startswith("https://"))

    def test_no_rc_tag_on_the_commit(self):
        with self.assertRaisesRegex(release.ReleaseError, "no release candidate tag v0.5.0-rc.N"):
            self.check([], [run("v", "v0.5.0-rc.1")])
        # another version's rc, or a stable tag, does not count
        with self.assertRaisesRegex(release.ReleaseError, "no release candidate"):
            self.check(["v0.6.0-rc.1", "v0.4.0", "nightly"], [run("v", "v0.6.0-rc.1")])

    def test_rc_tag_without_a_run(self):
        with self.assertRaisesRegex(release.ReleaseError, "no run found"):
            self.check(["v0.5.0-rc.1"], [])

    def test_failed_or_running_rc(self):
        with self.assertRaisesRegex(release.ReleaseError, "v0.5.0-rc.1: failure"):
            self.check(["v0.5.0-rc.1"], [run("v", "v0.5.0-rc.1", "failure")])
        running = run("v", "v0.5.0-rc.1", "")
        running["status"] = "in_progress"
        with self.assertRaisesRegex(release.ReleaseError, "in_progress"):
            self.check(["v0.5.0-rc.1"], [running])
        with self.assertRaises(release.ReleaseError):
            self.check(["v0.5.0-rc.1"], [run("v", "v0.5.0-rc.1", "cancelled")])

    def test_green_run_of_another_commit_does_not_count(self):
        with self.assertRaises(release.ReleaseError):
            self.check(["v0.5.0-rc.1"], [run("v", "v0.5.0-rc.1", sha=OTHER)])

    def test_a_dry_run_does_not_count(self):
        with self.assertRaises(release.ReleaseError):
            self.check(["v0.5.0-rc.1"], [run("v", "v0.5.0-rc.1", event="workflow_dispatch")])

    def test_a_later_green_rc_counts_after_a_failed_one(self):
        runs = [run("v", "v0.5.0-rc.1", "failure"), run("v", "v0.5.0-rc.2")]
        self.assertEqual(self.check(["v0.5.0-rc.1", "v0.5.0-rc.2"], runs)[0], "v0.5.0-rc.2")
        # and the earlier green one is still good when the later one failed
        runs = [run("v", "v0.5.0-rc.1"), run("v", "v0.5.0-rc.2", "failure")]
        self.assertEqual(self.check(["v0.5.0-rc.1", "v0.5.0-rc.2"], runs)[0], "v0.5.0-rc.1")

    def test_rc_numbers_compare_as_numbers(self):
        tags = ["v0.5.0-rc.2", "v0.5.0-rc.10"]
        self.assertEqual(self.check(tags, [run("v", t) for t in tags])[0], "v0.5.0-rc.10")

    def test_extension_prefix(self):
        tag, _ = release.green_rc("extension-v", "extension-v0.3.1", SHA, ["extension-v0.3.1-rc.1", "v0.5.0-rc.1"],
                                  [run("x", "extension-v0.3.1-rc.1")])
        self.assertEqual(tag, "extension-v0.3.1-rc.1")


class Cli(unittest.TestCase):
    """The command line, with a fake `gh` (recorded output) on the PATH and a throwaway git repo."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = Path(self.tmp.name)
        self.runs = self.dir / "runs.json"
        gh = self.dir / "bin" / "gh"
        gh.parent.mkdir()
        gh.write_text(f"#!/bin/sh\n[ \"$1 $2\" = 'run list' ] || exit 9\ncat {self.runs}\n")
        gh.chmod(gh.stat().st_mode | stat.S_IEXEC)
        self.env = {**os.environ, "PATH": f"{gh.parent}:{os.environ['PATH']}",
                    "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@t", "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@t"}
        self.git("init", "-q")
        self.git("commit", "-q", "--allow-empty", "-m", "one")

    def git(self, *args):
        return subprocess.run(["git", *args], cwd=self.dir, env=self.env, check=True, capture_output=True, text=True).stdout.strip()

    def release(self, *args):
        return subprocess.run([sys.executable, "-I", SCRIPT, *args], cwd=self.dir, env=self.env, capture_output=True, text=True)

    def test_green_rc_reads_git_and_gh(self):
        sha = self.git("rev-parse", "HEAD")
        self.git("tag", "-a", "-m", "rc", "v0.5.0-rc.1")  # annotated: --points-at must see through it
        self.runs.write_text(json.dumps([run("v", "v0.5.0-rc.1", sha=sha)]))
        r = self.release("green-rc", "--prefix", "v", "--workflow", "release.yml", "--tag", "v0.5.0", "--sha", sha)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("rc_tag=v0.5.0-rc.1", r.stdout)

    def test_green_rc_refuses(self):
        sha = self.git("rev-parse", "HEAD")
        self.runs.write_text("[]")
        r = self.release("green-rc", "--prefix", "v", "--workflow", "release.yml", "--tag", "v0.5.0", "--sha", sha)
        self.assertEqual(r.returncode, 1)
        self.assertIn("::error::no release candidate tag v0.5.0-rc.N", r.stderr)
        self.git("tag", "v0.5.0-rc.1")
        self.runs.write_text(json.dumps([run("v", "v0.5.0-rc.1", "failure", sha=sha)]))
        r = self.release("green-rc", "--prefix", "v", "--workflow", "release.yml", "--tag", "v0.5.0", "--sha", sha)
        self.assertEqual(r.returncode, 1)
        self.assertIn("none has a successful release run", r.stderr)

    def test_a_tag_of_another_commit_does_not_count(self):
        first = self.git("rev-parse", "HEAD")
        self.git("tag", "v0.5.0-rc.1")
        self.git("commit", "-q", "--allow-empty", "-m", "two")
        sha = self.git("rev-parse", "HEAD")
        self.runs.write_text(json.dumps([run("v", "v0.5.0-rc.1", sha=first)]))
        r = self.release("green-rc", "--prefix", "v", "--workflow", "release.yml", "--tag", "v0.5.0", "--sha", sha)
        self.assertEqual(r.returncode, 1)
        self.assertIn("no release candidate tag", r.stderr)

    def test_parse_and_version_match(self):
        r = self.release("parse", "--prefix", "v", "--tag", "v0.5.0-rc.1", "--expect-version", "0.5.0")
        self.assertEqual(r.stdout.split(), ["kind=rc", "version=0.5.0-rc.1", "base=0.5.0", "rc=1"])
        r = self.release("parse", "--prefix", "v", "--tag", "v0.5.0-rc.1", "--expect-version", "0.4.0")
        self.assertEqual(r.returncode, 1)
        self.assertIn("repository says 0.4.0", r.stderr)

    def test_previous_stable_from_git(self):
        for t in ["v0.3.0", "v0.4.0", "v0.5.0-rc.1", "extension-v0.9.0"]:
            self.git("tag", t)
        r = self.release("previous-stable", "--prefix", "v", "--tag", "v0.5.0-rc.2")
        self.assertEqual(r.stdout.strip(), "v0.4.0")
        r = self.release("is-newest", "--prefix", "v", "--tag", "v0.5.0")
        self.assertEqual(r.stdout.strip(), "true")


class Promote(unittest.TestCase):
    """scripts/ci/promote-image.sh against a stub `docker` that records its calls."""

    PROMOTE = os.path.join(os.path.dirname(__file__), "promote-image.sh")

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.log = Path(self.tmp.name) / "log"
        self.stub = Path(self.tmp.name) / "docker"
        self.stub.write_text(
            '#!/bin/sh\necho "$*" >> "$STUB_LOG"\n'
            'case "$*" in *"inspect"*":latest"*) echo "{\\"digest\\":\\"${LATEST_DIGEST:-sha256:rc}\\"}";;'
            ' *inspect*) echo \'{"digest":"sha256:rc"}\';; esac\n'
        )
        self.stub.chmod(self.stub.stat().st_mode | stat.S_IEXEC)

    def promote(self, *args, **env):
        return subprocess.run(
            ["bash", self.PROMOTE, *args], capture_output=True, text=True,
            env={**os.environ, "DOCKER": str(self.stub), "STUB_LOG": str(self.log), **env},
        )

    def test_retags_the_rc_digest_and_never_builds(self):
        r = self.promote("v0.5.0", "v0.5.0-rc.2", "true")
        self.assertEqual(r.returncode, 0, r.stderr)
        calls = self.log.read_text()
        self.assertIn("imagetools create -t ghcr.io/naxhh/lima:0.5.0 -t ghcr.io/naxhh/lima:0.5 "
                      "-t ghcr.io/naxhh/lima:latest ghcr.io/naxhh/lima@sha256:rc", calls)
        self.assertNotIn("build ", calls.replace("buildx imagetools", ""))

    def test_latest_only_for_the_newest(self):
        self.assertEqual(self.promote("v0.4.2", "v0.4.2-rc.1", "false").returncode, 0)
        self.assertNotIn("latest", self.log.read_text().split("create")[1].split("\n")[0])

    def test_fails_when_a_tag_is_not_the_rc_digest(self):
        r = self.promote("v0.5.0", "v0.5.0-rc.2", "true", LATEST_DIGEST="sha256:other")
        self.assertEqual(r.returncode, 1)
        self.assertIn("not the release candidate's", r.stderr)

    def test_dry_run_touches_nothing(self):
        r = self.promote("v0.5.0", "v0.5.0-rc.2", "true", DRY_RUN="true")
        self.assertEqual(r.returncode, 0)
        self.assertFalse(self.log.exists())


if __name__ == "__main__":
    unittest.main()
