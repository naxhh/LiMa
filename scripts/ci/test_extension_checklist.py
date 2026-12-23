"""Run with: python3 -m unittest scripts/ci/test_extension_checklist.py"""
import importlib.util
import pathlib
import unittest

spec = importlib.util.spec_from_file_location("checklist", pathlib.Path(__file__).with_name("extension-checklist.py"))
checklist = importlib.util.module_from_spec(spec)
spec.loader.exec_module(checklist)

TEXT = "If this changes `extension/**`: I tried the login-dependent import flows by hand in a real browser."
TICKED, OPEN = f"- [x] {TEXT}", f"- [ ] {TEXT}"
EXT, OTHER = ["extension/src/lib/lima.ts"], ["docs/TESTING.md", "crates/server/src/lib.rs", "extension/README.md"]


class Checklist(unittest.TestCase):
    def ok(self, body, files):
        return checklist.check(body, files)[0]

    def test_nothing_in_extension_passes_whatever_the_box(self):
        self.assertTrue(self.ok("", OTHER))
        self.assertTrue(self.ok(OPEN, OTHER))

    def test_ticked_box_passes(self):
        self.assertTrue(self.ok(f"## Checklist\n\n{TICKED}\n", EXT))
        self.assertTrue(self.ok(TICKED.replace("[x]", "[X]"), EXT))
        self.assertTrue(self.ok(TICKED.replace("\n", "\r\n") + "\r\n", EXT))

    def test_unticked_or_missing_fails(self):
        self.assertFalse(self.ok(OPEN, EXT))
        self.assertFalse(self.ok("", EXT))
        self.assertFalse(self.ok("no checklist here", EXT))

    def test_renamed_out_of_extension_counts(self):
        self.assertFalse(self.ok(OPEN, ["docs/x.md", "extension/src/lib/old.ts"]))

    def test_only_extension_code_needs_the_box(self):
        for code in [
            "extension/src/lib/lima.ts",
            "extension/src/entrypoints/popup/Popup.tsx",
            "extension/src/entrypoints/content/printables.ts",
            "extension/wxt.config.ts",
        ]:
            self.assertFalse(self.ok(OPEN, [code]), code)
        for other in [
            "extension/README.md",
            "extension/PRIVACY.md",
            "extension/src/lib/lima.test.ts",
            "extension/src/lib/real-server.test.ts",
            "extension/src/ui/Panel.spec.tsx",
            "extension/src/gen/openapi.ts",
            "extension/src/ui/styles.css",
            "extension/test/setup.ts",
            "extension/e2e/popup.spec.ts",
            "extension/scripts/build-store.mjs",
            "extension/store/listing.md",
            "extension/public/icon.png",
            "extension/package.json",
            "extension/pnpm-lock.yaml",
            "extension/eslint.config.js",
            "extension/vitest.config.ts",
            "docs/extension.ts",
            "src/extension/src/x.ts",
        ]:
            self.assertTrue(self.ok(OPEN, [other]), other)
        # One code file among the rest is enough.
        self.assertFalse(self.ok(OPEN, ["extension/README.md", "extension/src/lib/files.ts"]))

    def test_similar_text_does_not_count(self):
        for body in [
            f"> {TICKED}",
            f"  {TICKED}",
            f"* [x] {TEXT}",
            f"- [x] {TEXT} (really)",
            f"- [x] I tried the login-dependent import flows by hand in a real browser.",
            f"- [x] {TEXT.replace('extension/**', 'ui/**')}",
            f"[x] {TEXT}",
            f"- [x]{TEXT}",
            f"Note: {TICKED}",
        ]:
            self.assertFalse(self.ok(body, EXT), body)

    def test_hidden_copies_do_not_count(self):
        self.assertFalse(self.ok(f"{OPEN}\n<!--\n{TICKED}\n-->", EXT))
        self.assertFalse(self.ok(f"{OPEN}\n```\n{TICKED}\n```", EXT))
        self.assertFalse(self.ok(f"{OPEN}\n~~~md\n{TICKED}\n~~~", EXT))

    def test_a_ticked_copy_inside_a_comment_does_not_hide_the_real_line(self):
        self.assertTrue(self.ok(f"<!-- {OPEN} -->\n{TICKED}", EXT))

    def test_two_visible_copies_are_ambiguous(self):
        self.assertFalse(self.ok(f"{OPEN}\n{TICKED}", EXT))
        self.assertFalse(self.ok(f"{TICKED}\n{TICKED}", EXT))


if __name__ == "__main__":
    unittest.main()
