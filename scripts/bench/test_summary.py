"""Run with: python3 -m unittest scripts/bench/test_summary.py"""
import importlib.util
import json
import pathlib
import tempfile
import unittest

spec = importlib.util.spec_from_file_location("summary", pathlib.Path(__file__).with_name("summary.py"))
summary = importlib.util.module_from_spec(spec)
spec.loader.exec_module(summary)

NONE = "no significant change"


class Speed(unittest.TestCase):
    def verdict(self, base, head):
        return summary.speed_verdict(base, head)[3]

    def test_slower_in_every_round(self):
        self.assertEqual(self.verdict([100, 100, 100], [110, 112, 108]), "slower")

    def test_faster_in_every_round(self):
        self.assertEqual(self.verdict([100, 100, 100], [80, 85, 90]), "faster")

    def test_below_five_percent_is_not_significant(self):
        self.assertEqual(self.verdict([100, 100, 100], [104, 103, 104]), NONE)

    def test_exactly_five_percent_counts(self):
        self.assertEqual(self.verdict([100, 100, 100], [105, 105, 105]), "slower")

    def test_a_round_under_five_percent_is_not_significant(self):
        # The median change is 50%, but round 1 saw only 2%: one noisy round must not decide.
        self.assertEqual(self.verdict([100, 100, 100], [102, 150, 150]), NONE)

    def test_one_round_in_the_other_direction_is_noise(self):
        self.assertEqual(self.verdict([100, 100, 100], [120, 120, 99]), NONE)

    def test_one_round_is_enough_for_quick(self):
        self.assertEqual(self.verdict([100], [150]), "slower")

    def test_reports_medians_and_median_change(self):
        base, head, c, _ = summary.speed_verdict([100, 200, 300], [110, 220, 330])
        self.assertEqual((base, head), (200, 220))
        self.assertAlmostEqual(c, 0.10)


class Memory(unittest.TestCase):
    def verdict(self, base, head):
        return summary.memory_verdict(base, head)[0]

    def test_more_peak(self):
        self.assertEqual(self.verdict({"peak": 10_000_000, "allocs": 50}, {"peak": 12_000_000, "allocs": 50}),
                         "more (peak)")

    def test_less_allocs(self):
        self.assertEqual(self.verdict({"peak": 10_000_000, "allocs": 10_000}, {"peak": 10_000_000, "allocs": 5_000}),
                         "less (allocs)")

    def test_under_two_percent_is_not_significant(self):
        self.assertEqual(self.verdict({"peak": 100_000_000, "allocs": 1_000_000},
                                      {"peak": 101_000_000, "allocs": 1_010_000}), NONE)

    def test_tiny_numbers_never_flag(self):
        # +100% in relative terms, but under the floors.
        self.assertEqual(self.verdict({"peak": 1000, "allocs": 10}, {"peak": 2000, "allocs": 20}), NONE)

    def test_floor_applies_even_with_a_big_percentage(self):
        self.assertEqual(self.verdict({"peak": 88, "allocs": 2}, {"peak": 60_000, "allocs": 90}), NONE)

    def test_conflicting_metrics_are_mixed(self):
        v = self.verdict({"peak": 10_000_000, "allocs": 1000}, {"peak": 20_000_000, "allocs": 500})
        self.assertTrue(v.startswith("mixed"), v)


class Files(unittest.TestCase):
    def test_reads_results_and_builds_tables(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = pathlib.Path(tmp)
            for r, (base, head) in enumerate([(100, 120), (100, 125)], start=1):
                for side, value in (("base", base), ("head", head)):
                    d = out / "speed" / f"r{r}" / side / "indexer_hash_x" / "new"
                    d.mkdir(parents=True)
                    (d / "benchmark.json").write_text(json.dumps({"full_id": "indexer/hash/x"}))
                    (d / "estimates.json").write_text(json.dumps({"median": {"point_estimate": value * 1e6}}))
            mem = out / "memory"
            for side in ("base", "head"):
                (mem / side).mkdir(parents=True)
            (mem / "ids.tsv").write_text("1\tindexer/mesh/y\n")
            (mem / "base" / "1.out").write_text("peak_bytes=1000000 allocs=500\n")
            (mem / "head" / "1.out").write_text("peak_bytes=2000000 allocs=500\n")
            (mem / "base" / "1.time").write_text("\tMaximum resident set size (kbytes): 2048\n")
            (mem / "head" / "1.time").write_text("\tMaximum resident set size (kbytes): 4096\n")

            text = summary.report(str(out), 2, "origin/main", "working tree")
            self.assertIn("| indexer/hash/x | 100 ms | 122 ms | +22.5% | slower |", text)
            self.assertIn("| indexer/mesh/y | 976.6 KiB | 1.9 MiB | +100.0% | 500 | 500 | +0.0% | 2.0 MiB | 4.0 MiB | more (peak) |", text)

    def test_quick_run_says_indicative(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = pathlib.Path(tmp)
            for side in ("base", "head"):
                d = out / "speed" / "r1" / side / "a" / "new"
                d.mkdir(parents=True)
                (d / "benchmark.json").write_text(json.dumps({"full_id": "a/b/c"}))
                (d / "estimates.json").write_text(json.dumps({"median": {"point_estimate": 1000.0}}))
            self.assertIn("indicative", summary.report(str(out), 1, "base", "head"))

    def test_case_missing_on_one_side(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = pathlib.Path(tmp)
            d = out / "speed" / "r1" / "head" / "a" / "new"
            d.mkdir(parents=True)
            (d / "benchmark.json").write_text(json.dumps({"full_id": "a/b/c"}))
            (d / "estimates.json").write_text(json.dumps({"median": {"point_estimate": 1000.0}}))
            self.assertIn("missing on one side", summary.report(str(out), 1, "base", "head"))


if __name__ == "__main__":
    unittest.main()
