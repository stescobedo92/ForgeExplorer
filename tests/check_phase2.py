"""Replay the recorded local subset of the original budgets, never a cold-start gate."""
import hashlib
import json
from pathlib import Path
import unittest


DOCS = Path(__file__).resolve().parents[1] / "docs"
SOURCE = "d5a861344f9d8492b3d1a374cd66ee9cb577311f"
WINDOWS = "79cd5871bc4e33a6c8fe9981dbf161045fd2a4c672c61e6a015ba7451112adb1"
LINUX = "281a1fb0efc93aee0fcd313d887eed73f13e762fda8a48672e0696a7c8d0280e"
RSS_BYTES = 80_000_000


def record(name):
    return json.loads((DOCS / "measurements" / f"{name}.json").read_bytes())


class DirectoryEvidence(unittest.TestCase):
    def reading(self, name, digest=LINUX):
        result = record(name)
        self.assertEqual(result["sha256"], digest)
        return result

    def test_windows_hardware_idle_and_first_rows(self):
        data = self.reading("windows-p2-medium", WINDOWS)
        self.assertEqual((data["tabs"], data["fixture_files"], data["exit_code"]), (1, 10_000, 0))
        self.assertEqual(data["backend_request"], "default")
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
