"""Check independent observer exports, then optionally publish one private witness array."""
import json
import os
from pathlib import Path
import runpy
import sys
import tempfile

V = runpy.run_path(str(Path(__file__).with_name("cold_validate.py")))
parse, require, digest = V["parse"], V["require"], V["digest"]
integer, fingerprint = V["integer"], V["fingerprint"]
OUTPUT = Path(__file__).absolute().parents[2] / "target/phase1-diag"
SHARED = ("boot observation_sha256 setup_sha256 source full_boot first_launch cold_cache "
          "first_f6_displayed child_pid qpc_hz present_earliest present_latest")
EXTRA = ("format trial sha256 cold_sha256 display_sha256 prior_launches prelaunch_image_reads "
         "cache_check_qpc process_start_qpc")
ERRORS = (ValueError, OSError, KeyError, TypeError, ArithmeticError, RecursionError)


class InvalidTrial(ValueError):
    pass


def assemble(files, evidence, expected):
    """Use exact independent exports. Never infer a displayed frame from the client paint."""
    _, candidates, _ = V["inspect_series"](files, expected)
    count = (len(evidence) - 1) // 3
    require(1 <= count <= candidates and len(evidence) == 1 + 3 * count)
    setup = digest(evidence["setup.bin"])
    used = {digest(raw) for raw in files.values()}
    used.update(digest(raw) for name, raw in evidence.items() if name.endswith(".json"))
    require(setup not in used)
    used.add(setup)
    records = []
    for n in range(1, count + 1):
        try:
            raw = evidence[f"{n:02}.json"]
            row = parse(raw)
            V["fields"](row, SHARED + " " + EXTRA)
            require(row["format"] == "ferric-observer-v1" and integer(row["trial"]) == n)
            require(row["sha256"] == expected and row["setup_sha256"] == setup)
            for kind in ("cold", "display"):
                proof = fingerprint(evidence[f"{n:02}.{kind}"])
                require(proof == row[kind + "_sha256"] and proof not in used)
                used.add(proof)
            require(integer(row["prior_launches"], 0) == integer(row["prelaunch_image_reads"], 0) == 0)
            boot = fingerprint(row["boot"])
            run = parse(files[boot + ".json"])["run"]
            process = integer(row["process_start_qpc"])
            cache = integer(row["cache_check_qpc"])
            require(cache <= run["start_before"] and cache < process and run["start_after"] <= process)
            responsive = V["client_us"](run["sample"]["responsive_window_ms"])
            require((process - run["start_before"]) * 1_000_000 < responsive * run["qpc_hz"])
            witness = {key: row[key] for key in SHARED.split()}
            witness["evidence_sha256"] = digest(raw)
            records.append(witness)
            payload = json.dumps(records, separators=(",", ":"), allow_nan=False).encode("ascii")
            # Reuse every correlation and replay check, even for the first trial.
            _, _, intervals = V["inspect_series"](files | {"witness.json": payload}, expected)
        except ERRORS:
            raise InvalidTrial(f"Independent trial {n:02} is incomplete or inconsistent.") from None
    require("witness.json" not in files or files["witness.json"] == payload)
    return payload, intervals


def load(expected):
    files, _ = V["load_private"](expected)
    require(files)
    directory = OUTPUT / ("cold-evidence-" + expected)
    require(V["directory_present"](directory))
    allowed = {"setup.bin"} | {f"{i:02}.{kind}" for i in range(1, 21) for kind in ("json", "cold", "display")}
    sources = {}
    for path in directory.iterdir():
        require(path.name in allowed and path.name not in sources)
        sources[path.name] = V["read_private"](path, proof=path.suffix in (".cold", ".display"))
    return files, sources


def publish(destination, payload, recheck):
    # Windows os.rename fails if the destination already exists. Stage on the
    # same volume, outside both private directories, so partial data is invisible.
    require(os.name == "nt")
    tmp = tempfile.NamedTemporaryFile(dir=destination.parent.parent, prefix="cold-import-", delete=False)
    path = Path(tmp.name)
    original = os.fstat(tmp.fileno())
    try:
        with tmp:
            tmp.write(payload)
            tmp.flush()
            os.fsync(tmp.fileno())
        recheck()
        require(os.path.samestat(path.lstat(), original) and V["read_private"](path) == payload)
        os.rename(path, destination)
    finally:
        try:
            if os.path.samestat(path.lstat(), original):
                path.unlink()
        except FileNotFoundError:
            pass


def process(expected, write):
    files, sources = load(expected)
    payload, intervals = assemble(files, sources, expected)
    if write:
        require("witness.json" not in files and len(intervals) == 20)

        def recheck():
            require(load(expected) == (files, sources))

        publish(OUTPUT / ("cold-" + expected) / "witness.json", payload, recheck)
    return dict(published=write, matched=len(intervals), required=20,
                intervals_us=intervals, verified_cold="not-assessed")


def review(expected):
    """Only report ranks for the exact published bytes and unchanged originals."""
    files, sources = load(expected)
    require("witness.json" in files)
    _, intervals = assemble(files, sources, expected)  # Also compares the complete published array.
    require(len(intervals) == 20 and load(expected) == (files, sources))
    return V["validate"](files, expected) | {"originals_rechecked": 20}


if __name__ == "__main__":
    if len(sys.argv) != 4 or sys.argv[1] not in ("--check", "--publish-reviewed") or sys.argv[2] != "--sha256":
        sys.exit("Usage: cold_import.py (--check | --publish-reviewed) --sha256 RELEASE_SHA256")
    try:
        print(json.dumps(process(fingerprint(sys.argv[3].lower()), sys.argv[1] == "--publish-reviewed"), indent=2))
    except InvalidTrial as error:
        sys.exit(str(error))
    except ERRORS:
        sys.exit("Incomplete, unsafe, changed or conflicting cold evidence. Nothing published.")
