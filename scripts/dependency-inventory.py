"""Write a deterministic license and usage inventory of all external Cargo packages."""

import csv
import json
import runpy
import subprocess
import sys
from pathlib import Path


def main():
    """O(n log n + edges) for the sorted all-target dependency inventory."""
    root = Path(__file__).resolve().parents[1]
    vendor = runpy.run_path(str(root / "tests/check_vendor.py"))
    digest = vendor["verify_vendor"]()
    result = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked"],
        cwd=root, stdout=subprocess.PIPE, timeout=300, check=True,
    )
    graph = json.loads(result.stdout)
    packages = {package["id"]: package for package in graph["packages"]}
    parents = {key: set() for key in packages}
    for node in graph["resolve"]["nodes"]:
        for child in node["dependencies"]:
            parents[child].add(packages[node["id"]]["name"])

    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(["package", "version", "license expression", "source", "required by"])
    for key, package in sorted(packages.items(), key=lambda pair: (
        pair[1]["name"], pair[1]["version"], pair[1]["source"] or ""
    )):
        source = package["source"]
        if source is None:
            if package["name"] != "warpui":
                continue
            source = f"git+https://github.com/warpdotdev/warp.git#{vendor['REV']} (local MIT patch sha256 {digest})"
        if source == "registry+https://github.com/rust-lang/crates.io-index":
            source = "crates.io"
        fields = [
            package["name"], package["version"], package["license"], source,
            " ".join(sorted(parents[key])),
        ]
        if any(not field or field.lstrip().startswith(("=", "+", "-", "@"))
               or not field.isprintable() for field in fields):
            raise ValueError("Empty or unsafe inventory field")
        writer.writerow(fields)


if __name__ == "__main__":
    main()
