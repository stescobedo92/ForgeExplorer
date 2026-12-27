"""Controlled Windows A/B of wgpu memory hints in disposable, offline copies."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import runpy
import subprocess


HERE = Path(__file__).resolve().parent
BUILD = runpy.run_path(str(HERE / "build.py"))
ROOT = BUILD["ROOT"]
POLICY = runpy.run_path(str(ROOT / "tests/check_warp.py"))
REV = POLICY["REV"]
WARP = POLICY["WARP"]
RESOURCE = "renderer/src/rendering/wgpu/resources.rs"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def metadata(root):
    return json.loads(subprocess.check_output(
        ["cargo", "metadata", "--frozen", "--format-version", "1"], cwd=root, timeout=120
    ))


def graph(data):
    """Canonical package identities, features, aliases and all conditional edges."""
    ids = {p["id"]: (p["name"], p["version"], p["license"],
                     WARP if p["name"] == "warpui" else p["source"])
           for p in data["packages"]}
    if len(set(ids.values())) != len(data["packages"]):
        raise ValueError("Ambiguous graph")
    records = []
    for node in data["resolve"]["nodes"]:
        edges = [(d["name"], ids[d["pkg"]], sorted(json.dumps(k, sort_keys=True)
                 for k in d["dep_kinds"])) for d in node["deps"]]
        records.append((ids[node["id"]], sorted(node["features"]), sorted(edges)))
    return digest(json.dumps(sorted(records), separators=(",", ":")).encode())


def manifest(package):
    """Flatten the MIT crate's resolved manifest, keeping only non-dev dependencies."""
    quote = json.dumps
    lines = ['[package]', 'name = "warpui"', 'version = "0.0.0"', 'edition = "2024"',
             'license = "MIT"', 'publish = false', '', '[features]']
    for key, value in sorted(package["features"].items()):
        lines.append(f"{quote(key)} = {quote(value)}")
    for dep in package["dependencies"]:
        if dep["kind"] == "dev":
            continue
        target = "target." + quote(dep["target"]) + "." if dep["target"] else ""
        kind = {None: "dependencies", "build": "build-dependencies"}[dep["kind"]]
        key = dep["rename"] or dep["name"]
        lines.extend(["", f"[{target}{kind}.{quote(key)}]"])
        if dep["rename"]:
            lines.append("package = " + quote(dep["name"]))
        source = dep["source"]
        if source == POLICY["REGISTRY"]:
            lines.append("version = " + quote(dep["req"]))
        else:
            url, _, rev = source.removeprefix("git+").partition("?rev=")
            rev = rev.split("#")[0]
            if source != WARP and not POLICY["FORK"].fullmatch(source + "#" + rev):
                raise ValueError("Unexpected renderer dependency")
            lines.extend(["git = " + quote(url), "rev = " + quote(rev)])
        for key, value in (("features", dep["features"]), ("optional", dep["optional"]),
                           ("default-features", dep["uses_default_features"])):
            lines.append(f"{key} = {quote(value)}")
    return ("\n".join(lines) + "\n").encode()


def extract(checkout, destination):
    """Read only regular MIT UI sources and the accompanying MIT notice by object ID."""
    def git(*args, data=None):
        return subprocess.check_output(["git", "--no-replace-objects", *args],
                                       cwd=checkout, input=data, timeout=60)

    if git("rev-parse", "HEAD").strip().decode() != REV:
        raise ValueError("Unexpected checkout")
    prefix = b"crates/warpui/"
    entries = git("ls-tree", "-rz", REV, "--", "LICENSE-MIT",
                  "crates/warpui/src", "crates/warpui/build.rs")
    paths = []
    for row in filter(None, entries.split(b"\0")):
        meta, _, raw = row.partition(b"\t")
        if not re.fullmatch(rb"100644 blob [0-9a-f]{40}", meta):
            raise ValueError("Unexpected Git object")
        if raw != b"LICENSE-MIT" and not raw.startswith(prefix):
            raise ValueError("Outside MIT crate")
        rel = raw.removeprefix(prefix).decode("ascii")
        if not all(re.fullmatch(r"\.?[a-zA-Z0-9_][a-zA-Z0-9_.-]*", part) for part in rel.split("/")):
            raise ValueError("Invalid source path")
        paths.append((meta.split()[-1], rel))
    blobs = git("cat-file", "--batch", data=b"".join(oid + b"\n" for oid, _ in paths))
    pos = 0
    for oid, rel in paths:
        end = blobs.index(b"\n", pos)
        key, kind, size = blobs[pos:end].split()
        pos = end + 1
        content = blobs[pos:pos + int(size)]
        pos += int(size) + 1
        actual = hashlib.sha1(b"blob " + size + b"\0" + content, usedforsecurity=False)
        if key != oid or kind != b"blob" or actual.hexdigest().encode() != oid:
            raise ValueError("Unexpected renderer blob")
        path = destination / rel
        path.parent.mkdir(exist_ok=True, parents=True)
        with path.open("xb") as stream:
            stream.write(content)
    if pos != len(blobs) or not (destination / "LICENSE-MIT").is_file():
        raise ValueError("Incomplete extraction")
    return digest(entries)


def prepare(probe, variant):
    original = metadata(ROOT)
    packages = {p["id"]: p for p in original["packages"]}
    POLICY["check_graph"](packages, {n["id"]: n for n in original["resolve"]["nodes"]},
                          set(original["workspace_members"]))
    package, = (p for p in packages.values() if p["name"] == "warpui")
    source = BUILD["stage_source"](probe)
    renderer = source / "renderer"
    renderer.mkdir()
    tree = extract(Path(package["manifest_path"]).parents[2], renderer)
    normalized = manifest(package)
    with (renderer / "Cargo.toml").open("xb") as stream:
        stream.write(normalized)
    edit = BUILD["edit"]
    pin = 'warpui = { git = "https://github.com/warpdotdev/warp.git", rev = "' + REV + '"'
    edit("Cargo.toml", [("[workspace]\n", '[workspace]\nexclude = ["renderer"]\n'),
                        (pin, 'warpui = { path = "renderer"')], source)
    header = 'name = "warpui"\nversion = "0.0.0"\n'
    edit("Cargo.lock", [(header + f'source = "{WARP}"\n', header)], source)
    before = digest((source / RESOURCE).read_bytes())
    if variant in ("memory", "deferred"):
        field = "            required_limits: limits,\n"
        edit(RESOURCE, [(field + "            ..Default::default()",
                         field + "            memory_hints: wgpu::MemoryHints::MemoryUsage,\n"
                         "            ..Default::default()")], source)
    changes = {}
    if variant == "deferred":
        changes["deferred"] = runpy.run_path(str(HERE / "deferred.py"))["apply"](edit, source)
    current = metadata(source)
    local, = (p for p in current["packages"] if p["name"] == "warpui")
    reference = graph(original)
    if (local["source"] is not None or Path(local["manifest_path"]) != renderer / "Cargo.toml"
            or graph(current) != reference):
        raise ValueError("Renderer experiment changed dependency graph")
    return dict(variant=variant, revision=REV, tree=tree, manifest=digest(normalized),
                graph=reference, packages=len(packages), resource_before=before,
                resource_after=digest((source / RESOURCE).read_bytes()),
                lock=digest((source / "Cargo.lock").read_bytes()), **changes)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("variant", choices=["control", "memory", "deferred"])
    variant = parser.parse_args().variant
    probe = ROOT / "target" / ("render-" + variant)
    report = prepare(probe, variant)
    binary = BUILD["compile_probe"](probe, frozen=True)
    report.update(sha256=digest(binary.read_bytes()), size=binary.stat().st_size)
    with (probe / "manifest.json").open("x", encoding="utf8") as stream:
        json.dump(report, stream, indent=2)
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
