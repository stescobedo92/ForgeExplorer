"""Check one private series. Only reviewed independent evidence can establish a cold display."""
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import stat
import sys
from decimal import Decimal

IMAGE = "1758adc65bbab1e3171d0eaef62409939141ac810565214e623b9bdc8586c08e"
PROFILE = "windows-default-home-1120x720@96"
METRICS = ("responsive_window_ms", "initial_client_ms", "f6_dispatch_ms", "focused_client_ms")
LIMIT = 300_000  # microseconds


def require(ok, reason="Invalid or inconsistent observation"):
    if not ok:
        raise ValueError(reason)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def fields(record, names):
    require(type(record) is dict and record.keys() == set(names.split()))


def fingerprint(value):
    require(type(value) is str and re.fullmatch("[0-9a-f]{64}", value) and value != "0" * 64)
    return value


def integer(value, minimum=1):
    require(type(value) is int and minimum <= value < 2**63)
    return value


def unique_fields(pairs):
    result = dict(pairs)
    require(len(pairs) == len(result), "Duplicate JSON field")
    return result


def parse(data):
    require(0 < len(data) <= 65_536)
    return json.loads(data.decode("ascii"), object_pairs_hook=unique_fields, parse_float=Decimal)


def client_us(value):
    require(type(value) in (int, Decimal) and 0 < value <= 30_001)
    require(type(value) is int or value.as_tuple().exponent >= -3)
    return int(value * 1000)


def check_candidate(observation, boot, calibration_boot, reference, expected):
    fields(observation, "format sha256 boot boot_type calibration_boot reference profile cache_state presentation run")
    require(observation["format"] == "ferric-candidate-v1" and observation["sha256"] == expected)
    require(observation["boot"] == boot and integer(observation["boot_type"], 0) == 0)
    require(observation["calibration_boot"] == calibration_boot != boot)
    require(observation["reference"] == reference and observation["profile"] == PROFILE)
    require(observation["cache_state"] == observation["presentation"] == "unverified")

    run = observation["run"]
    fields(run, "child_pid qpc_hz start_before start_after close_before sample")
    sample = run["sample"]
    fields(sample, "run " + " ".join(METRICS))
    require(integer(sample["run"]) == 1)
    responsive, initial, dispatch, focused = (client_us(sample[k]) for k in METRICS)
    require(responsive < initial <= dispatch < focused)
    hz = integer(run["qpc_hz"])
    start, latest, close = (integer(run[k]) for k in ("start_before", "start_after", "close_before"))
    require(start <= latest < close and (close - start) <= 60 * hz)
    require((close - latest) * 1_000_000 > focused * hz)
    pid = integer(run["child_pid"])
    require(pid < 2**32)
    return pid, hz, start, latest, close, dispatch


def bounds(candidate, witness):
    # A single reviewed evidence item covers this full boot, launch and first displayed F6 result.
    pid, hz, start, latest, close, dispatch = candidate
    require(witness["source"] in ("display-telemetry", "synchronized-optical"))
    require(all(witness[k] is True for k in ("full_boot", "first_launch", "cold_cache", "first_f6_displayed")))
    require(integer(witness["child_pid"]) == pid)
    require(integer(witness["qpc_hz"]) == hz)
    first, last = (integer(witness[k]) for k in ("present_earliest", "present_latest"))
    # F6 dispatch is rounded to the nearest microsecond in the existing client probe.
    # Require even the earliest plausible presentation to follow the dispatch interval.
    require((first - latest) * 1_000_000 >= (dispatch + 1) * hz and first <= last < close)
    return (first - latest) * 1_000_000 // hz, ((last - start) * 1_000_000 + hz - 1) // hz


def inspect_series(files, expected):
    """Enforce the same identity and consistency checks on partial and complete records."""
    require(len(files["calibration.json"]) <= 1024)  # Same limit as the collector.
    calibration = parse(files["calibration.json"])
    fields(calibration, "token boot")
    calibration_boot = fingerprint(calibration["boot"])
    token = calibration["token"]
    require(type(token) is str and re.fullmatch(r"[A-F0-9]{64}(:[A-F0-9]{64}){2}", token))
    image, initial, focused = token.split(":")
    require(image.lower() == fingerprint(expected) and initial != focused)
    reference = digest(token.encode("ascii"))
    candidates, runs, names = {}, set(), {"calibration.json"}
    for filename in files.keys() - {"calibration.json", "witness.json"}:
        if not filename.endswith(".json"):
            continue
        boot = fingerprint(filename[:-5])
        claim = boot + ".claim"
        names.update((claim, filename))
        require(files[claim] == b'{"reserved":true}')
        candidate = check_candidate(parse(files[filename]), boot, calibration_boot, reference, expected)
        candidates[boot] = candidate
        pid, _, start, latest, close, _ = candidate
        runs.add((pid, start, latest, close))
    require(len(runs) == len(candidates) <= 20, "Repeated run or extra observation")
    require(len({c[1] for c in candidates.values()}) <= 1, "Changed performance counter frequency")
    records = []
    if "witness.json" in files:
        names.add("witness.json")
        records = parse(files["witness.json"])
    require(names == files.keys(), "Extra or incomplete observations")
    require(type(records) is list and len(records) <= len(candidates))
    evidence, boots, settings, times = set(), set(), set(), []
    for witness in records:
        fields(witness, "boot observation_sha256 evidence_sha256 setup_sha256 source full_boot "
                        "first_launch cold_cache first_f6_displayed child_pid qpc_hz present_earliest present_latest")
        boot = fingerprint(witness["boot"])
        proof = fingerprint(witness["evidence_sha256"])
        require(boot in candidates and boot not in boots and proof not in evidence, "Unmatched boot or repeated evidence")
        evidence.add(proof)
        boots.add(boot)
        raw = files[boot + ".json"]
        require(digest(raw) == witness["observation_sha256"] != proof)
        settings.add((fingerprint(witness["setup_sha256"]), witness["source"], integer(witness["qpc_hz"])))
        times.append(bounds(candidates[boot], witness))
    require(len(settings) <= 1, "Mixed setup")
    return calibration_boot, len(candidates), times


def validate(files, expected=IMAGE):
    """Compute interval ranks in memory. The reviewed CLI must first bind the originals."""
    _, count, times = inspect_series(files, expected)
    require(count == len(times) == 20, "Need 20 independent observations")
    # Bound each rank separately. Never round an uncertain crossing down to a pass.
    low, high = (sorted(t[i] for t in times) for i in (0, 1))
    ranks = {key: [low[i], high[i]] for key, i in (("p50_us", 9), ("p95_us", 18))}
    status = "above" if low[18] > LIMIT else "within" if high[18] <= LIMIT else "indeterminate"
    return {"basis": "conditional on independent evidence review", "sha256": expected,
            "observations_us": times, **ranks, "limit_us": LIMIT, "comparison": status}


def read_private(path, *, proof=False):
    """Read a small record or stream a bounded independent artifact into SHA-256."""
    meta = path.lstat()
    require(stat.S_ISREG(meta.st_mode) and not meta.st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT)
    require(meta.st_nlink == 1 and 0 < meta.st_size <= (256 * 1024**2 if proof else 65_536))

    def unchanged(other):
        require(os.path.samestat(meta, other) and other.st_nlink == 1
                and (meta.st_size, meta.st_mtime_ns) == (other.st_size, other.st_mtime_ns))

    with path.open("rb") as file:
        unchanged(os.fstat(file.fileno()))
        if proof:
            hasher = hashlib.sha256()
            remaining = meta.st_size
            while remaining:
                chunk = file.read(min(remaining, 1024**2))
                require(chunk)
                hasher.update(chunk)
                remaining -= len(chunk)
            data = hasher.hexdigest()
        else:
            data = file.read(65_537)
            require(len(data) == meta.st_size)
        require(not file.read(1))
        unchanged(os.fstat(file.fileno()))
        unchanged(path.lstat())
    return data


def directory_present(folder):
    try:
        meta = folder.lstat()
    except FileNotFoundError:
        return False
    require(stat.S_ISDIR(meta.st_mode) and not meta.st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT)
    return True


def load_private(expected, current=None):
    require(os.name == "nt" and "CI" not in os.environ)
    root = Path(__file__).absolute().parents[2]
    require(re.fullmatch("[a-zA-Z]:", root.drive) and directory_present(root))
    output = root / "target" / "phase1-diag"
    directory = output / ("cold-" + fingerprint(expected))
    reservations = output / "cold-boots"
    if not directory_present(root / "target") or not directory_present(output):
        return {}, None
    marker = None
    if directory_present(reservations) and current is not None:
        try:
            marker = read_private(reservations / (fingerprint(current) + ".claim"))
        except FileNotFoundError:
            pass
    if not directory_present(directory):
        return {}, marker
    files = {}
    for path in directory.iterdir():
        require(len(files) < 42 and re.fullmatch(r"(?:[a-f0-9]{64}\.(?:claim|json)|(?:calibration|witness)\.json)", path.name))
        files[path.name] = read_private(path)
        if path.suffix == ".claim":
            require(read_private(reservations / path.name) == b'{"observed":true}')
    if files:
        boot = fingerprint(parse(files["calibration.json"])["boot"])
        require(read_private(reservations / (boot + ".claim")) == b'{"observed":false}')
    return files, marker


def status(files, expected, current, marker):
    """A boot can be excluded here. Its cache state and actual presentation cannot be established."""
    require(marker in (None, b'{"observed":false}', b'{"observed":true}'))
    boot = "unavailable" if current is None else "unreserved"
    if current is not None:
        fingerprint(current)
        if marker is not None:
            boot = "reserved-warm" if marker == b'{"observed":false}' else "reserved-observation"
    calibration, count, times = "missing", 0, []
    if files:
        previous, count, times = inspect_series(files, expected)
        calibration = "same-boot" if previous == current else "present"
        if previous == current:
            require(boot == "reserved-warm")
        if current and current + ".claim" in files:
            require(boot == "reserved-observation")
    if not files:
        state = "missing-calibration"
    elif count == 20:
        state = "review-required" if len(times) == 20 else "awaiting-witness"
    elif boot != "unreserved":
        state = "boot-blocked"
    else:
        state = "independent-controls-required"
    return dict(state=state, expected_sha256=fingerprint(expected), boot=boot, calibration=calibration, candidates=count,
                matched_witness_records=len(times), required=20, verified_cold="not-assessed")


def preflight(files, expected, current, marker):
    """Only read the lightweight series. Independent exports may arrive later."""
    result = status(files, expected, current, marker)
    # Publication is final. A premature or partial array cannot be extended in place.
    if "witness.json" in files:
        require(result["candidates"] == result["matched_witness_records"] == 20)
    allowed = result["state"] == "independent-controls-required"
    return result | {"preflight": "local-checks-passed" if allowed else "blocked"}


if __name__ == "__main__":
    if len(sys.argv) == 4 and sys.argv[1] in ("--status", "--preflight") and sys.argv[2] == "--sha256":
        try:
            expected = fingerprint(sys.argv[3].lower())
            tag = sys.stdin.buffer.readline(68).strip().decode("ascii")
            current = None if tag == "unavailable" else fingerprint(tag)
            files, marker = load_private(expected, current)
            check = preflight if sys.argv[1] == "--preflight" else status
            result = check(files, expected, current, marker)
        except (ValueError, OSError, KeyError, TypeError, ArithmeticError, RecursionError):
            print(json.dumps(dict(state="invalid-setup-or-series", candidates=None,
                                  matched_witness_records=None, required=20, verified_cold="not-assessed")))
            sys.exit(1)
        print(json.dumps(result, indent=2))
        sys.exit(2 if result.get("preflight") == "blocked" else 0)
    if sys.argv[1:] != ["--reviewed"] and not (len(sys.argv) == 4 and sys.argv[1:3] == ["--reviewed", "--sha256"]):
        sys.exit("Use --reviewed only after independent review of cold and display evidence.")
    try:
        expected = IMAGE if len(sys.argv) == 2 else fingerprint(sys.argv[3].lower())
        # Load the sibling only for the final gate. Readiness must never stream proofs.
        importer = runpy.run_path(str(Path(__file__).with_name("cold_import.py")))
        result = importer["review"](expected)
    except (ValueError, OSError, KeyError, TypeError, ArithmeticError, RecursionError):
        sys.exit("Cold evidence missing, incomplete or inconsistent. No result.")
    print(json.dumps(result, indent=2))
    sys.exit({"within": 0, "above": 2, "indeterminate": 3}[result["comparison"]])
