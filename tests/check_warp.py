"""Check Cargo's all-target graph and exercise policy failures without editing files."""

import json
import re
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REV = "1ee63fe1878495b0a28875e95e1531d5cbb349a5"
WARP = f"git+https://github.com/warpdotdev/warp.git?rev={REV}#{REV}"
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
FIRST_PARTY = "LicenseRef-Ferric-Proprietary"
FORK = re.compile(
    r"git\+https://github\.com/warpdotdev/(cosmic-text\.git|dwrote-rs|font-kit|winit\.git)"
    r"\?rev=([0-9a-f]{40})#\2"
)
UI = {"warpui", "warpui_core"}
ADAPTERS = {
    "command", "markdown_parser", "string-offset", "sum_tree", "warp_errors", "warp_util"
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def check_heapless(version):
    require(
        re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version)
        and tuple(map(int, version.split("."))) >= (0, 9, 4),
        "heapless is below the reviewed security floor",
    )


def check_graph(packages, nodes, members):
    """O(packages + edges). Follow Cargo IDs even if a dependency was renamed."""
    require(packages.keys() == nodes.keys(), "incomplete resolution")
    local = {}
    ui = {}
    for key, package in packages.items():
        name = package["name"]
        source = package["source"]
        license_id = package["license"]
        require(license_id and "AGPL" not in license_id.upper(), f"license rejected for {name}")
        if source is None:
            require(license_id == FIRST_PARTY, f"incorrect local license for {name}")
        else:
            require(FIRST_PARTY.lower() not in license_id.lower(), "external use of local license")
        require(all(dep in nodes for dep in nodes[key]["dependencies"]), "unknown dependency")

        if name in UI or source == WARP:
            require(name in UI and source == WARP, "unexpected Warp package or revision")
            require(name not in ui and license_id == "MIT", "expected one MIT copy per UI crate")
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
            require(source == REGISTRY or FORK.fullmatch(source), "unapproved dependency source")
            if name == "heapless":
                check_heapless(package["version"])

    require(ui.keys() == UI, "missing WarpUI crate")
    require(
        ADAPTERS | {"rstar", "ferric-app", "ferric-ui"} <= local.keys(),
        "missing local adapter or application crate",
    )
    ids = local | ui
    for name, required in {
        "ferric-app": {"ferric-ui", "warpui"},
        "ferric-ui": {"warpui_core"},
        "warpui": {"warpui_core", "command", "markdown_parser", "sum_tree", "warp_errors"},
        "warpui_core": (ADAPTERS - {"command"}) | {"rstar"},
    }.items():
        dependencies = nodes[ids[name]]["dependencies"]
        require(
            {ids[dep] for dep in required} <= set(dependencies),
            f"unexpected dependency wiring for {name}",
        )


class WarpBoundary(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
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
            self.reject(name, "unreviewed features", node=True, features=["log_named_telemetry_events"])

    def test_adapters_are_local_and_used(self):
        self.reject("command", "external adapter", source=REGISTRY, license="MIT")
        self.reject("sum_tree", "misplaced manifest", manifest_path=str(ROOT / "Cargo.toml"))
        self.reject("warpui_core", "unexpected dependency wiring", node=True, dependencies=[])

    def test_heapless_floor(self):
        check_heapless("0.9.4")
        check_heapless("0.10.0")
        for version in ("0.8.0", "0.9.4-rc.1"):
            self.reject("tracing", "security floor", name="heapless", version=version)


if __name__ == "__main__":
    unittest.main(verbosity=2)
