"""Check one private series. Only reviewed independent evidence can establish a cold display."""
import hashlib
import json
import os
from pathlib import Path
import re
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


def bounds(observation, witness, boot, calibration_boot, reference, expected):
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

    # A single reviewed evidence item covers this full boot, launch and first displayed F6 result.
    require(witness["source"] in ("display-telemetry", "synchronized-optical"))
    require(all(witness[k] is True for k in ("full_boot", "first_launch", "cold_cache", "first_f6_displayed")))
    require(integer(witness["child_pid"]) == integer(run["child_pid"]) < 2**32)
    require(integer(witness["qpc_hz"]) == hz)
    first, last = (integer(witness[k]) for k in ("present_earliest", "present_latest"))
    # F6 dispatch is rounded to the nearest microsecond in the existing client probe.
    # Require even the earliest plausible presentation to follow the dispatch interval.
    require((first - latest) * 1_000_000 >= (dispatch + 1) * hz and first <= last < close)
    return (first - latest) * 1_000_000 // hz, ((last - start) * 1_000_000 + hz - 1) // hz


def validate(files, expected=IMAGE):
    calibration = parse(files["calibration.json"])
    fields(calibration, "token boot")
    calibration_boot = fingerprint(calibration["boot"])
    token = calibration["token"]
    require(type(token) is str and re.fullmatch(r"[A-F0-9]{64}(:[A-F0-9]{64}){2}", token))
    image, initial, focused = token.split(":")
    require(image.lower() == fingerprint(expected) and initial != focused)
    reference = digest(token.encode("ascii"))
    records = parse(files["witness.json"])
    require(type(records) is list and len(records) == 20, "Need 20 independent observations")
    names = {"calibration.json", "witness.json"}
    evidence, boots, settings, runs, times = set(), set(), set(), set(), []
    for witness in records:
        fields(witness, "boot observation_sha256 evidence_sha256 setup_sha256 source full_boot "
                        "first_launch cold_cache first_f6_displayed child_pid qpc_hz present_earliest present_latest")
        boot = fingerprint(witness["boot"])
        proof = fingerprint(witness["evidence_sha256"])
        require(boot not in boots and proof not in evidence, "Repeated boot or evidence")
        evidence.add(proof)
        boots.add(boot)
        claim, filename = boot + ".claim", boot + ".json"
        names.update((claim, filename))
        require(files[claim] == b'{"reserved":true}')
        raw = files[filename]
        require(digest(raw) == witness["observation_sha256"] != proof)
        settings.add((fingerprint(witness["setup_sha256"]), witness["source"], integer(witness["qpc_hz"])))
        observation = parse(raw)
        times.append(bounds(observation, witness, boot, calibration_boot, reference, expected))
        run = observation["run"]
        runs.add((run["child_pid"], run["start_before"], run["start_after"], run["close_before"]))
    require(len(runs) == 20 and len(settings) == 1 and names == files.keys(),
            "Repeated run, mixed setup, extra or incomplete observations")
    # Bound each rank separately. Never round an uncertain crossing down to a pass.
    low, high = (sorted(t[i] for t in times) for i in (0, 1))
    ranks = {key: [low[i], high[i]] for key, i in (("p50_us", 9), ("p95_us", 18))}
    status = "above" if low[18] > LIMIT else "within" if high[18] <= LIMIT else "indeterminate"
    return {"basis": "conditional on independent evidence review", "sha256": expected,
            "observations_us": times, **ranks, "limit_us": LIMIT, "comparison": status}


def read_private(path):
    meta = path.lstat()
    require(stat.S_ISREG(meta.st_mode) and not meta.st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT)
    require(meta.st_nlink == 1 and 0 < meta.st_size <= 65_536)
    with path.open("rb") as file:
        data = file.read(65_537)
    require(len(data) == meta.st_size)
    return data


def load_private(expected):
    require(os.name == "nt" and "CI" not in os.environ)
    root = Path(__file__).absolute().parents[2]
    require(re.fullmatch("[a-zA-Z]:", root.drive))
    output = root / "target" / "phase1-diag"
    directory = output / ("cold-" + fingerprint(expected))
    reservations = output / "cold-boots"
    for folder in (root, root / "target", output, directory, reservations):
        meta = folder.lstat()
        require(stat.S_ISDIR(meta.st_mode) and not meta.st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT)
    files = {}
    for path in directory.iterdir():
        require(len(files) < 42 and re.fullmatch(r"(?:[a-f0-9]{64}\.(?:claim|json)|(?:calibration|witness)\.json)", path.name))
        files[path.name] = read_private(path)
        if path.suffix == ".claim":
            require(read_private(reservations / path.name) == b'{"observed":true}')
    boot = fingerprint(parse(files["calibration.json"])["boot"])
    require(read_private(reservations / (boot + ".claim")) == b'{"observed":false}')
    return files


if __name__ == "__main__":
    if sys.argv[1:] != ["--reviewed"] and not (len(sys.argv) == 4 and sys.argv[1:3] == ["--reviewed", "--sha256"]):
        sys.exit("Use --reviewed only after independent review of cold and display evidence.")
    try:
        expected = IMAGE if len(sys.argv) == 2 else fingerprint(sys.argv[3].lower())
        result = validate(load_private(expected), expected)
    except (ValueError, OSError, KeyError, TypeError, ArithmeticError, RecursionError):
        sys.exit("Cold evidence missing, incomplete or inconsistent. No result.")
    print(json.dumps(result, indent=2))
    sys.exit({"within": 0, "above": 2, "indeterminate": 3}[result["comparison"]])
