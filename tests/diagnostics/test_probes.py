"""Offline checks for isolation and graph identity. No builds or GUI actions."""

import copy
from pathlib import Path
import runpy
import stat
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch


HERE = Path(__file__).resolve().parent
RENDERER = runpy.run_path(str(HERE / "renderer.py"))
BUILD = RENDERER["BUILD"]
PAIR = runpy.run_path(str(HERE / "pair.py"))


class IsolationTests(unittest.TestCase):
    def test_paths_reject_symbolic_links_and_reparse_points(self):
        for kind, bits in ((stat.S_IFLNK, 0), (stat.S_IFDIR, 0x400), (stat.S_IFREG, 0x400)):
            path = Mock()
            path.lstat.return_value = SimpleNamespace(st_mode=kind, st_file_attributes=bits)
            with self.subTest(kind=kind, bits=bits), self.assertRaises(ValueError):
                BUILD["check_path"](path)

    def test_missing_or_ambiguous_patch_point_cannot_write(self):
        for text in ("missing", "marker marker"):
            with (patch.object(Path, "read_text", return_value=text),
                  patch.object(Path, "write_text") as write, self.assertRaises(RuntimeError)):
                BUILD["edit"]("unused", [("marker", "replacement")])
            write.assert_not_called()

    def test_wrong_image_refused_before_use(self):
        with (patch.dict(PAIR["check_image"].__globals__, regular=lambda p: p),
              patch.object(Path, "read_bytes", return_value=b"changed"),
              self.assertRaises(ValueError)):
            PAIR["check_image"](HERE, {"sha256": "0" * 64})

    def test_nonpinned_dependency_refused(self):
        dep = {"kind": None, "target": None, "name": "ui", "rename": None,
               "source": "git+https://example.invalid/ui?branch=main"}
        with self.assertRaises(ValueError):
            RENDERER["manifest"]({"features": {}, "dependencies": [dep]})

    def test_graph_keeps_feature_source_alias_version_and_target(self):
        graph = RENDERER["graph"]
        data = {
            "packages": [
                {"id": "app", "name": "app", "version": "1", "license": "MIT", "source": None},
                {"id": "dep", "name": "dep", "version": "1", "license": "MIT", "source": "registry"},
            ],
            "resolve": {"nodes": [
                {"id": "app", "features": [], "deps": [
                    {"name": "alias", "pkg": "dep", "dep_kinds": [{"kind": None, "target": None}]}
                ]},
                {"id": "dep", "features": ["a", "b"], "deps": []},
            ]},
        }
        digest = graph(data)
        data["resolve"]["nodes"][1]["features"].reverse()
        self.assertEqual(digest, graph(data))
        for key in ("features", "source", "name", "version", "target", "kind", "license"):
            changed = copy.deepcopy(data)
            app, dep = changed["resolve"]["nodes"]
            edge = app["deps"][0]
            if key == "features":
                dep[key].append("new")
            elif key in ("target", "kind"):
                edge["dep_kinds"][0][key] = "other"
            elif key == "name":
                edge[key] = "new_alias"
            else:
                changed["packages"][1][key] = "changed"
            with self.subTest(key=key):
                self.assertNotEqual(digest, graph(changed))


if __name__ == "__main__":
    unittest.main()
