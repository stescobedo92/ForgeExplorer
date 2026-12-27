"""Replay the recorded local subset of the original budgets, never a cold-start gate."""
import hashlib
import json
from pathlib import Path
import unittest


DOCS = Path(__file__).resolve().parents[1] / "docs"
SOURCE = "d5a861344f9d8492b3d1a374cd66ee9cb577311f"
WINDOWS = "79cd5871bc4e33a6c8fe9981dbf161045fd2a4c672c61e6a015ba7451112adb1"
LINUX = "281a1fb0efc93aee0fcd313d887eed73f13e762fda8a48672e0696a7c8d0280e"
REFRESH = "e2137c729b157ff90add93a5767437b081ce99e49c4fd1e9f2043901920083cd"
WINDOWS_REFRESH = "bd3e62331ab57f156ab264f843d581c50b34fa3ab05e2306175af4afbf4ffaa7"
RSS_BYTES = 80_000_000


def record(name):
    return json.loads((DOCS / "measurements" / f"{name}.json").read_bytes())


class DirectoryEvidence(unittest.TestCase):
    def reading(self, name, digest=LINUX):
        result = record(name)
        self.assertEqual(result["sha256"], digest)
        return result

    def test_windows_hardware_idle_and_first_rows(self):
        for key, image in (("windows-p2-medium", WINDOWS), ("windows-refresh-medium", WINDOWS_REFRESH)):
            with self.subTest(build=key):
                self.check_windows_medium(self.reading(key, image))

    def test_refresh_controls_are_warm_only(self):
        control = self.reading("windows-refresh-warm-control", WINDOWS_REFRESH)
        self.assertEqual(control["mode"], "warm-feasibility")
        warm = self.reading("windows-refresh-warm", WINDOWS_REFRESH)
        self.assertEqual([s["run"] for s in warm["samples"]], list(range(1, 21)))
        focus = sorted(s["focused_client_ms"] for s in warm["samples"])
        self.assertEqual([focus[9], focus[18]],
                         [warm["warm_focused_client_p50_ms"], warm["warm_focused_client_p95_ms"]])
        for sample in [*warm["samples"], control["sample"]]:
            self.assertTrue(0 < sample["initial_client_ms"] <= sample["f6_dispatch_ms"]
                            <= sample["focused_client_ms"])

    def check_windows_medium(self, data):
        self.assertEqual((data["tabs"], data["fixture_files"], data["exit_code"]), (1, 10_000, 0))
        self.assertEqual(data["backend_request"], "default")
        self.assertTrue(0 < data["executable_bytes"] <= 20_000_000)
        if data["sha256"] == WINDOWS_REFRESH:
            report = (DOCS / "PHASE_2.md").read_text(encoding="utf-8")
            self.assertIn(f'| {data["executable_bytes"]:,} |', report)
            self.assertIn(WINDOWS_REFRESH, report)
        self.assertTrue(data["file_selection_refresh_and_history"])
        self.assertTrue(0 < data["first_observed_page_ms"] <= 100)
        modules = data["renderer_modules_loaded"]
        for name in ("d3d11.dll", "igd10iumd64.dll", "dcomp.dll"):
            self.assertIs(modules[name], True)
        self.assertIs(modules["d3d10warp.dll"], False)
        self.assertEqual(data["rss_limit_bytes"], RSS_BYTES)
        self.assertEqual([s["target_second"] for s in data["listing"]], [1, 5, 15, 30])
        idle = data["listing"][-1]
        for side in ("before", "after"):
            self.assertTrue(0 < idle[side]["working_set_bytes"] <= RSS_BYTES)

    def test_linux_residency_and_visible_rows(self):
        for key, scale, limit in (("medium", "10k", 100), ("large", "100k", 150)):
            data = self.reading(f"linux-p2-{key}")
            self.assertEqual(data["fixture"], scale)
            self.assertTrue(0 < data["first_observed_rows_ms"] <= limit)
            samples = data["residency"]
            self.assertEqual([s["target_second"] for s in samples], [1, 5, 15, 30])
            if key == "medium":
                self.assertTrue(0 < samples[-1]["rss_bytes"] <= RSS_BYTES)

    def test_real_directory_workers(self):
        for os_name in ("windows", "linux"):
            report = record(f"{os_name}-p2-worker")
            self.assertEqual(report["source_commit"], SOURCE)
            rows = report["samples"]
            self.assertEqual([(r["entries"], r["round"]) for r in rows],
                             [(count, i) for count in (10_000, 100_000) for i in range(1, 6)])
            for row in rows:
                self.assertTrue(0 < row["first_page_us"] <= row["scan_us"])
                self.assertGreater(row["natural_sort_us"], 0)
                if row["entries"] == 10_000:
                    self.assertLessEqual(row["scan_us"] + row["natural_sort_us"], 500_000)
                else:
                    self.assertLessEqual(row["natural_sort_us"], 200_000)

    def test_two_sizes_and_original_client_images(self):
        small = self.reading("linux-p2-views")
        large = self.reading("linux-p2-views-large")
        self.assertEqual((small["fixture"], large["fixture"]), ("10k", "100k"))
        self.assertEqual(small["checks"], large["checks"])
        self.assertEqual(len(set(small["checks"])), 26)
        self.assertTrue(0 < small["stable_client_ms"]["normal"] <= 500)
        self.assertTrue(0 < large["stable_client_ms"]["ascending"] <= 200)
        for name in ("ascending", "range", "icons"):
            path = DOCS / "screenshots" / "02-views" / f"linux-{name}.png"
            self.assertEqual(hashlib.sha256(path.read_bytes()).hexdigest(),
                             small["png_sha256"][name])

    def test_live_changes_and_unchanged_view_evidence(self):
        for size, suffix, record_name, budget in (
            ("10k", "", "medium", 100), ("100k", "-large", "large", 150),
        ):
            with self.subTest(size=size):
                old = self.reading("linux-p2-views" + suffix)
                current = self.reading("linux-refresh-views" + suffix, REFRESH)
                self.assertEqual(current["fixture"], size)
                self.assertEqual(current["checks"], old["checks"])
                self.assertEqual(current["png_sha256"], old["png_sha256"])
                live = current["automatic_refresh"]
                self.assertIs(live["ascending_preserved"], True)
                self.assertIs(live["stayed_home"], True)
                self.assertEqual(set(live["stable_client_ms"]), {"create", "rename", "delete"})
                self.assertTrue(all(t > 0 for t in live["stable_client_ms"].values()))
                listing = self.reading("linux-refresh-" + record_name, REFRESH)
                self.assertEqual(listing["fixture"], size)
                self.assertTrue(0 < listing["first_observed_rows_ms"] <= budget)
                if size == "10k":
                    self.assertTrue(0 < current["stable_client_ms"]["normal"] <= 500)
                    sample = listing["residency"][-1]
                    self.assertEqual(sample["target_second"], 30)
                    self.assertTrue(0 < sample["rss_bytes"] <= RSS_BYTES)
                else:
                    self.assertTrue(0 < current["stable_client_ms"]["ascending"] <= 200)

    def test_shutdown_and_fallback(self):
        for key, count in (("trace", 4), ("trace-gl", 1), ("burst", 48), ("burst-gl", 12)):
            report = self.reading(f"linux-p2-{key}")
            self.assertTrue(report["passed"])
            self.assertEqual(len(report["samples"]), count)
            for row in report["samples"]:
                self.assertEqual(row["exit"], 0)
                if key.startswith("trace"):
                    self.assertEqual((row["workers_at_exit"], row["new_threads_before_exit"]), ([], 0))
        report = self.reading("linux-p2-fallback")
        self.assertEqual(report["invalid_parent_exit"], 1)
        trials = report["trials"]
        self.assertEqual([(r["mode"], r["fault"]) for r in trials],
                         [("default", None), ("gl", None), ("vulkan", None),
                          ("default", "SIGTERM"), ("default", "SIGSTOP")])
        self.assertEqual(trials[0]["loaded"], [])
        self.assertGreater(trials[0]["probe_sampled_high_water_bytes"], 0)
        for row in trials:
            self.assertEqual((row["exit"], row["children_after_interaction"]), (0, 0))


if __name__ == "__main__":
    unittest.main()
