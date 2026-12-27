"""Check Cargo's all-target graph and exercise policy failures without editing files."""

import hashlib
import json
import re
import runpy
import subprocess
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
VENDOR = runpy.run_path(str(ROOT / "tests/check_vendor.py"))
REV = VENDOR["REV"]
REMOTE = "https://github.com/warpdotdev/warp.git"
WARP = f"git+{REMOTE}?rev={REV}#{REV}"
GRAPH_SHA256 = "95c45ecc25f92041972101662b0cfc5faee25f1c99c4de2fa71df8d1146820cf"
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
FIRST_PARTY = "LicenseRef-Ferric-Proprietary"
FORK = re.compile(
    r"git\+https://github\.com/warpdotdev/(cosmic-text\.git|dwrote-rs|font-kit|winit\.git)"
    r"\?rev=([0-9a-f]{40})#\2"
)
SERVO = "https://github.com/servo/core-foundation-rs"
SERVO_REV = "6f844cf1a1a18e25b70fcdf1bcdc458555bd2eff"
SERVO_SOURCE = f"git+{SERVO}?rev={SERVO_REV}#{SERVO_REV}"
APPLE_BINDINGS = {
    "core-foundation": "0.10.1", "core-foundation-sys": "0.8.7",
    "core-graphics": "0.25.0", "core-graphics-types": "0.2.0", "core-text": "21.1.0",
}
SECURITY_FLOORS = {"heapless": (0, 9, 4), "zbus": (6, 9, 0)}
UI = {"warpui", "warpui_core"}
ADAPTERS = {
    "command", "markdown_parser", "string-offset", "sum_tree", "warp_errors", "warp_util"
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def check_security_floor(name, version):
    require(
        re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version)
        and tuple(map(int, version.split("."))) >= SECURITY_FLOORS[name],
        f"{name} is below the reviewed security floor",
    )


def check_manifest(manifest):
    """A path patch hides the original git declaration from resolved metadata."""
    workspace = manifest["workspace"]
    for name in UI:
        pin = workspace["dependencies"][name]
        require(
            pin == {"git": REMOTE, "rev": REV, "default-features": False},
            f"unexpected Warp declaration for {name}",
        )
        path = f"vendor/{name}"
        require(
            manifest["patch"][REMOTE].get(name) == {"path": path}
            and path in workspace.get("exclude", []),
            f"unexpected WarpUI patch for {name}",
        )
    for name in APPLE_BINDINGS:
        require(
            manifest["patch"].get("crates-io", {}).get(name) == {"git": SERVO, "rev": SERVO_REV},
            f"unexpected Apple binding for {name}",
        )


def graph_digest(packages, nodes):
    """Canonicalize identities, features, aliases, dependency kinds and target conditions.

    O((packages + edges) log(packages + edges)). Both reviewed vendor directories
    are checked separately before substituting their upstream ID for comparisons.
    """
    identities = {
        key: (
            p["name"], p["version"], p["license"],
            WARP if p["name"] in UI else p["source"],
        )
        for key, p in packages.items()
    }
    require(len(set(identities.values())) == len(identities), "ambiguous package identity")
    records = []
    for key, node in nodes.items():
        require(
            set(node["dependencies"]) == {dep["pkg"] for dep in node["deps"]},
            "inconsistent dependency edges",
        )
        edges = []
        for dep in node["deps"]:
            kinds = sorted(json.dumps(kind, sort_keys=True) for kind in dep["dep_kinds"])
            edges.append((dep["name"], identities[dep["pkg"]], kinds))
        records.append((identities[key], sorted(node["features"]), sorted(edges)))
    return hashlib.sha256(json.dumps(sorted(records), separators=(",", ":")).encode()).hexdigest()


def check_graph(packages, nodes, members):
    """Follow Cargo IDs even if a dependency was renamed, then verify the full graph."""
    require(packages.keys() == nodes.keys(), "incomplete resolution")
    local = {}
    ui = {}
    for key, package in packages.items():
        name = package["name"]
        source = package["source"]
        license_id = package["license"]
        require(license_id and "AGPL" not in license_id.upper(), f"license rejected for {name}")
        if source is None and name not in UI:
            require(license_id == FIRST_PARTY, f"incorrect local license for {name}")
        else:
            require(FIRST_PARTY.lower() not in license_id.lower(), "external use of local license")
        require(all(dep in nodes for dep in nodes[key]["dependencies"]), "unknown dependency")

        if name in UI or source == WARP:
            require(name in UI and source is None, "unexpected Warp package or revision")
            require(name not in ui and license_id == "MIT", "expected one MIT copy per UI crate")
            manifest = Path(package["manifest_path"])
            require(
                key not in members and package["publish"] == []
                and manifest == ROOT / "vendor" / name / "Cargo.toml"
                and manifest.resolve(strict=True) == manifest,
                "misplaced or publishable vendor package",
            )
            require(nodes[key]["features"] == [], f"unreviewed features on {name}")
            ui[name] = key
        elif source is None:
            require(key in members and name not in local, "unexpected local dependency")
            if name in ADAPTERS or name == "rstar":
                directory = ROOT / "support" / ("rstar-compat" if name == "rstar" else name)
            else:
                require(name.startswith("ferric-"), "unknown workspace member")
                directory = ROOT / "crates" / name
            manifest = Path(package["manifest_path"])
            require(
                manifest == directory / "Cargo.toml" and manifest.resolve(strict=True) == manifest,
                f"misplaced manifest for {name}",
            )
            local[name] = key
        else:
            require(name not in ADAPTERS, f"external adapter {name}")
            require(
                source == REGISTRY or FORK.fullmatch(source)
                or (source == SERVO_SOURCE and APPLE_BINDINGS.get(name) == package["version"]),
                "unapproved dependency source",
            )
            if name in SECURITY_FLOORS:
                check_security_floor(name, package["version"])

    require(ui.keys() == UI, "missing WarpUI crate")
    require(set(local.values()) == members, "unexpected workspace members")
    require(
        ADAPTERS | {"rstar", "ferric-app", "ferric-core", "ferric-fs", "ferric-platform",
                    "ferric-ui"} <= local.keys(),
        "missing local adapter or application crate",
    )
    ids = local | ui
    for name, required in {
        "ferric-app": {"ferric-core", "ferric-fs", "ferric-ui", "warpui"},
        "ferric-fs": {"ferric-core", "ferric-platform"},
        "ferric-ui": {"warpui_core"},
        "warpui": {"warpui_core", "command", "markdown_parser", "sum_tree", "warp_errors",
                   "ferric-platform"},
        "warpui_core": (ADAPTERS - {"command"}) | {"rstar"},
    }.items():
        dependencies = nodes[ids[name]]["dependencies"]
        require(
            {ids[dep] for dep in required} <= set(dependencies),
            f"unexpected dependency wiring for {name}",
        )
    platform = ids["ferric-platform"]
    edges = [edge for edge in nodes[ids["warpui"]]["deps"] if edge["pkg"] == platform]
    require(
        edges == [{
            "name": "ferric_platform", "pkg": platform,
            "dep_kinds": [{"kind": None, "target": 'cfg(target_os = "windows")'}],
        }],
        "expected one Windows-only WarpUI platform dependency",
    )
    require(graph_digest(packages, nodes) == GRAPH_SHA256, "unreviewed dependency graph")


class WarpBoundary(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        VENDOR["verify_vendor"]()
        cls.manifest = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
        check_manifest(cls.manifest)
        result = subprocess.run(
            ["cargo", "metadata", "--locked", "--format-version", "1"],
            cwd=ROOT, stdout=subprocess.PIPE, timeout=300, check=True,
        )
        data = json.loads(result.stdout)
        cls.packages = {p["id"]: p for p in data["packages"]}
        cls.nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
        cls.members = set(data["workspace_members"])
        require(len(cls.packages) == len(data["packages"]), "duplicate package ID")
        require(len(cls.nodes) == len(data["resolve"]["nodes"]), "duplicate node ID")

    def test_locked_workspace(self):
        check_graph(self.packages, self.nodes, self.members)

    def reject(self, package_name, reason, *, node=False, **fields):
        key = next(k for k, p in self.packages.items() if p["name"] == package_name)
        packages, nodes = self.packages.copy(), self.nodes.copy()
        records = nodes if node else packages
        records[key] = records[key] | fields
        with self.assertRaisesRegex(ValueError, reason):
            check_graph(packages, nodes, self.members)

    def test_git_pin_and_scope(self):
        self.reject("warpui", "unexpected Warp", source=WARP.replace(REV, "0" * 40))
        self.reject("warpui_core", "unexpected Warp", source=WARP.replace("?rev=", "?branch="))
        self.reject("tracing", "unexpected Warp", source=WARP)
        self.reject("tracing", "unapproved dependency source", source=WARP.replace(".git", ""))

    def test_apple_sources_and_graphics_types(self):
        self.reject("core-text", "unapproved dependency source",
                    source=SERVO_SOURCE.replace(SERVO_REV, "0" * 40))
        self.reject("tracing", "unapproved dependency source", source=SERVO_SOURCE)
        patches = self.manifest["patch"]
        pins = patches["crates-io"] | {"core-text": {"git": SERVO, "branch": "main"}}
        with self.assertRaisesRegex(ValueError, "unexpected Apple binding"):
            check_manifest(self.manifest | {"patch": patches | {"crates-io": pins}})

        # Passing native values across crate versions fails on both Darwin targets.
        shared = {p["name"]: k for k, p in self.packages.items() if p["source"] == SERVO_SOURCE}
        self.assertEqual(shared.keys(), APPLE_BINDINGS.keys())
        for name in ("font-kit", "warpui", "core-text"):
            key, = (k for k, p in self.packages.items() if p["name"] == name)
            deps = self.nodes[key]["dependencies"]
            self.assertIn(shared["core-graphics"], deps)
            if name != "core-text":
                self.assertIn(shared["core-text"], deps)

    def test_original_declarations_survive_the_patch(self):
        for name in sorted(UI):
            workspace = self.manifest["workspace"]
            old = workspace["dependencies"]
            deps = old | {name: old[name] | {"rev": "0" * 40}}
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "Warp declaration"):
                check_manifest(self.manifest | {"workspace": workspace | {"dependencies": deps}})
            patches = self.manifest["patch"][REMOTE] | {name: {"path": "other"}}
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "WarpUI patch"):
                check_manifest(self.manifest | {"patch": {REMOTE: patches}})
            excluded = [path for path in workspace["exclude"] if path != f"vendor/{name}"]
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "WarpUI patch"):
                check_manifest(self.manifest | {"workspace": workspace | {"exclude": excluded}})

    def test_only_reviewed_local_mit_packages_are_accepted(self):
        for name in sorted(UI):
            with self.subTest(name=name):
                self.reject(name, "unexpected Warp", source=WARP)
                self.reject(name, "one MIT copy", license="Apache-2.0")
                self.reject(name, "misplaced", manifest_path=str(ROOT / "Cargo.toml"))
                self.reject(name, "publishable", publish=None)
                key = next(k for k, p in self.packages.items() if p["name"] == name)
                with self.assertRaisesRegex(ValueError, "misplaced"):
                    check_graph(self.packages, self.nodes, self.members | {key})

    def test_renderer_platform_dependency_is_windows_only(self):
        renderer = next(k for k, p in self.packages.items() if p["name"] == "warpui")
        edges = self.nodes[renderer]["deps"]
        platform, = (edge for edge in edges if edge["name"] == "ferric_platform")
        rest = [edge for edge in edges if edge != platform]
        for change in (
            {"name": "other_platform"},
            {"dep_kinds": [{"kind": None, "target": None}]},
            {"dep_kinds": [{"kind": "build", "target": 'cfg(target_os = "windows")'}]},
        ):
            with self.subTest(change=change):
                self.reject("warpui", "Windows-only", node=True, deps=[*rest, platform | change])
        self.reject("warpui", "Windows-only", node=True, deps=rest)

    def test_transitive_drift(self):
        self.reject("tracing", "unreviewed dependency graph", version="0.0.0")
        package = next(k for k, p in self.packages.items() if p["name"] == "warpui")
        first, *rest = self.nodes[package]["deps"]
        for change in (
            {"name": "unexpected_alias"},
            {"dep_kinds": [{"kind": "build", "target": None}]},
            {"dep_kinds": [{"kind": None, "target": "cfg(windows)"}]},
        ):
            with self.subTest(change=change):
                self.reject(
                    "warpui", "unreviewed dependency graph", node=True, deps=[first | change, *rest]
                )

    def test_incomplete_graph(self):
        with self.assertRaisesRegex(ValueError, "incomplete resolution"):
            check_graph(self.packages, {}, self.members)
        self.reject("warpui", "unknown dependency", node=True, dependencies=["unresolved"])

    def test_licenses(self):
        self.reject("warpui_core", "one MIT copy", license="Apache-2.0")
        for license_id in (None, "MIT OR AGPL-3.0-only"):
            self.reject("tracing", "license rejected", license=license_id)

    def test_private_license_stays_local(self):
        self.reject("warp_errors", "incorrect local license", license="MIT")
        self.reject("tracing", "external use of local license", license=f"MIT OR {FIRST_PARTY}")

    def test_telemetry_cannot_be_enabled(self):
        for name in UI:
            self.reject(
                name, "unreviewed features", node=True, features=["log_named_telemetry_events"]
            )

    def test_adapters_are_local_and_used(self):
        self.reject("command", "external adapter", source=REGISTRY, license="MIT")
        self.reject("sum_tree", "misplaced manifest", manifest_path=str(ROOT / "Cargo.toml"))
        self.reject("warpui_core", "unexpected dependency wiring", node=True, dependencies=[])

    def test_zbus_floor(self):
        check_security_floor("zbus", "6.9.0")
        check_security_floor("zbus", "6.10.0")
        for version in ("5.19.0", "6.8.9", "6.9.0-rc.1"):
            with self.subTest(version=version):
                self.reject("zbus", "security floor", version=version)

    def test_heapless_floor(self):
        check_security_floor("heapless", "0.9.4")
        check_security_floor("heapless", "0.10.0")
        for version in ("0.8.0", "0.9.4-rc.1"):
            self.reject("tracing", "security floor", name="heapless", version=version)


if __name__ == "__main__":
    unittest.main(verbosity=2)
