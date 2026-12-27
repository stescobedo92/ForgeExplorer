"""All records and failures are synthetic. No telemetry, files or launches."""
import json
from pathlib import Path
import runpy
import unittest
from unittest.mock import patch

module = runpy.run_path(str(Path(__file__).with_name("cold_validate.py")))
importer = runpy.run_path(str(Path(__file__).with_name("cold_import.py")))
validate, digest = module["validate"], module["digest"]
status, image = module["status"], module["IMAGE"]
START = 1_000_000_000


def encode(data):
    return json.dumps(data, separators=(",", ":")).encode("ascii")


def fixture():
    token = ":".join((module["IMAGE"].upper(), "1" * 64, "2" * 64))
    calibration_boot = digest(b"calibration")
    files = {"calibration.json": encode(dict(token=token, boot=calibration_boot))}
    records = []
    for i in range(1, 21):
        boot = digest(f"boot{i}".encode())
        files[boot + ".claim"] = b'{"reserved":true}'
        sample = dict(run=1, responsive_window_ms=50, initial_client_ms=60, f6_dispatch_ms=70.123,
                      focused_client_ms=135.691)
        run = dict(child_pid=1200 + i, qpc_hz=1_000_000, start_before=START, start_after=START + 1,
                   close_before=START + 700_000, sample=sample)
        obs = dict(format="ferric-candidate-v1", sha256=module["IMAGE"], boot=boot, boot_type=0,
                   calibration_boot=calibration_boot, reference=digest(token.encode()),
                   profile=module["PROFILE"], cache_state="unverified", presentation="unverified", run=run)
        raw = files[boot + ".json"] = encode(obs)
        end = START + 110_000 + 10_000 * i
        records.append(dict(boot=boot, observation_sha256=digest(raw), evidence_sha256=digest(f"test{i}".encode()),
                            setup_sha256=digest(b"lab"), source="synchronized-optical", full_boot=True,
                            first_launch=True, cold_cache=True, first_f6_displayed=True, child_pid=1200 + i,
                            qpc_hz=1_000_000, present_earliest=end - 100, present_latest=end))
    files["witness.json"] = encode(records[::-1])
    return files


def partial(candidates, witnessed):
    files = fixture()
    records = json.loads(files.pop("witness.json"))
    for ignored in records[candidates:]:
        for suffix in (".claim", ".json"):
            del files[ignored["boot"] + suffix]
    if witnessed:
        files["witness.json"] = encode(records[:witnessed])
    return files


def independent(count):
    files = partial(count, count)
    setup = b"lab"
    evidence = {"setup.bin": setup}
    for n, record in enumerate(json.loads(files.pop("witness.json")), 1):
        del record["evidence_sha256"]
        record.update(format="ferric-observer-v1", trial=n, sha256=image,
                      prior_launches=0, prelaunch_image_reads=0,
                      cache_check_qpc=START - 100, process_start_qpc=START + 200)
        for kind in ("cold", "display"):
            raw = digest(f"synthetic-{n}-{kind}".encode())
            evidence[f"{n:02}.{kind}"] = record[kind + "_sha256"] = raw
        evidence[f"{n:02}.json"] = encode(record)
    return files, evidence


class IndependentExport(unittest.TestCase):
    def test_one_trial_and_complete_roundtrip(self):
        assemble = importer["assemble"]
        for count in (1, 19, 20):
            files, evidence = independent(count)
            before = files.copy()
            payload, intervals = assemble(files, evidence, image)
            self.assertEqual(len(intervals), count)
            self.assertEqual(files, before)
            records = json.loads(payload)
            self.assertEqual(records[0]["evidence_sha256"], digest(evidence["01.json"]))
            self.assertNotIn("cache_check_qpc", records[0])
            files["witness.json"] = payload
            self.assertEqual(assemble(files, evidence, image), (payload, intervals))
            if count < 20:
                with self.assertRaises(ValueError):
                    validate(files)
            else:
                self.assertEqual(validate(files)["p95_us"], [299_899, 300_000])

    def test_mismatched_or_replayed_evidence(self):
        files, evidence = independent(2)
        trial = json.loads(evidence["01.json"])
        for key, bad in (
            ("trial", True), ("trial", 2), ("sha256", digest(b"other")), ("child_pid", 7),
            ("full_boot", False), ("cold_cache", False), ("prior_launches", 1),
            ("prelaunch_image_reads", 1), ("prelaunch_image_reads", False),
            ("cache_check_qpc", START + 1), ("cache_check_qpc", START + 201), ("process_start_qpc", START),
            ("process_start_qpc", START + 60_000), ("present_earliest", START + 100),
            ("first_f6_displayed", False), ("source", "PrintWindow"), ("untrusted_path", "extra"),
        ):
            with self.subTest(key=key), self.assertRaises(importer["InvalidTrial"]):
                importer["assemble"](files, evidence | {"01.json": encode(trial | {key: bad})}, image)
        for changes in (
            {"setup.bin": b"different"}, {"01.cold": digest(b"changed")}, {"01.display": digest(b"changed")},
            {"01.json": evidence["01.json"].replace(b'"trial":1', b'"trial":1,"trial":1')},
            {"01.cold": evidence["02.cold"], "01.json": encode(trial | {"cold_sha256": evidence["02.cold"]})},
            {"01.display": evidence["01.cold"], "01.json": encode(trial | {"display_sha256": evidence["01.cold"]})},
        ):
            with self.assertRaises(ValueError):
                importer["assemble"](files, evidence | changes, image)
        del evidence["01.cold"]
        with self.assertRaises(ValueError):
            importer["assemble"](files, evidence, image)

    def test_import_does_not_discard_slow_trials(self):
        files, evidence = independent(20)
        trial = json.loads(evidence["02.json"])
        trial.update(present_earliest=START + 315_000, present_latest=START + 315_500)
        evidence["02.json"] = encode(trial)
        payload, intervals = importer["assemble"](files, evidence, image)
        self.assertEqual(len(intervals), 20)
        self.assertEqual(validate(files | {"witness.json": payload})["comparison"], "above")

    def test_review_requires_publication_and_bound_originals(self):
        review = importer["review"]
        files, evidence = independent(20)
        with patch.dict(review.__globals__, load=lambda _: (files, evidence)):
            with self.assertRaises(ValueError):
                review(image)
            files["witness.json"], _ = importer["assemble"](files, evidence, image)
            result = review(image)
            self.assertEqual(result["originals_rechecked"], 20)
            self.assertEqual(result["p95_us"], [299_899, 300_000])
        # An internally consistent new export still cannot replace the published bytes.
        trial = json.loads(evidence["01.json"])
        replacement = digest(b"other display")
        changed = evidence | {"01.display": replacement, "01.json": encode(trial | {"display_sha256": replacement})}
        for sources in (changed, evidence | {"20.cold": replacement}, evidence | {"setup.bin": b"other"}):
            with patch.dict(review.__globals__, load=lambda _: (files, sources)), self.assertRaises(ValueError):
                review(image)
        reads = iter([(files, evidence), (files, changed)])
        with patch.dict(review.__globals__, load=lambda _: next(reads)), self.assertRaises(ValueError):
            review(image)

    def test_read_only_partial_stale_and_existing_destination(self):
        process = importer["process"]
        published = []

        def publish(_destination, payload, recheck):
            recheck()
            published.append(payload)

        files, sources = independent(19)
        with patch.dict(process.__globals__, load=lambda _: (files, sources), publish=publish):
            self.assertEqual(process(image, False)["matched"], 19)
            with self.assertRaises(ValueError):
                process(image, True)
            files, sources = independent(20)
            self.assertEqual(process(image, False)["verified_cold"], "not-assessed")
            self.assertEqual(published, [])
            self.assertTrue(process(image, True)["published"])
            files["witness.json"] = published[0]
            with self.assertRaises(ValueError):
                process(image, True)
            self.assertEqual(len(published), 1)
        files, sources = independent(20)
        loads = iter([(files, sources), (files, sources | {"setup.bin": b"changed"})])
        with patch.dict(process.__globals__, load=lambda _: next(loads), publish=publish):
            with self.assertRaises(ValueError):
                process(image, True)
        self.assertEqual(len(published), 1)


class ColdStatus(unittest.TestCase):
    hot = b'{"observed":false}'
    used = b'{"observed":true}'

    def test_preflight_excludes_retries_full_and_damaged_series(self):
        check, boot = module["preflight"], digest(b"next")
        for count in (0, 1, 19):
            ready = check(partial(count, 0), image, boot, None)
            self.assertEqual((ready["preflight"], ready["verified_cold"]), ("local-checks-passed", "not-assessed"))
        for files, current, marker in (
            ({}, boot, None), (partial(1, 0), None, None), (partial(1, 0), boot, self.used),
            (partial(19, 0), boot, self.hot), (partial(20, 0), boot, None), (partial(20, 20), boot, None),
        ):
            self.assertEqual(check(files, image, current, marker)["preflight"], "blocked")
        for files in (partial(19, 1), partial(20, 19), partial(0, 0) | {"witness.json": b"[]"},
                      partial(1, 0) | {boot + ".claim": b'{"reserved":true}'}):
            with self.assertRaises(ValueError):
                check(files, image, boot, None)

    def test_boot_exclusions_and_missing_setup(self):
        previous, other = digest(b"calibration"), digest(b"next")
        self.assertEqual(status({}, image, other, None)["state"], "missing-calibration")
        files = partial(0, 0)
        for current, marker, reason in ((previous, self.hot, "reserved-warm"),
                                         (other, self.hot, "reserved-warm"),
                                         (other, self.used, "reserved-observation"),
                                         (None, None, "unavailable")):
            result = status(files, image, current, marker)
            self.assertEqual((result["state"], result["boot"]), ("boot-blocked", reason))
            self.assertEqual(result["candidates"], 0)
            self.assertEqual(result["matched_witness_records"], 0)
            self.assertEqual(result["verified_cold"], "not-assessed")
        with self.assertRaises(ValueError):
            status(files, image, previous, None)
        with self.assertRaises(ValueError):
            status(files, image, other, b'{"observed":0}')

    def test_partial_counts_do_not_relax_acceptance(self):
        for candidates, witnessed, state in (
            (0, 0, "independent-controls-required"),
            (6, 2, "independent-controls-required"),
            (20, 0, "awaiting-witness"),
            (20, 19, "awaiting-witness"),
            (20, 20, "review-required"),
        ):
            files = partial(candidates, witnessed)
            before = files.copy()
            current = digest(b"next")
            result = status(files, image, current, None)
            self.assertEqual(files, before)
            self.assertEqual(result["state"], state)
            self.assertEqual(result["candidates"], candidates)
            self.assertEqual(result["matched_witness_records"], witnessed)
            self.assertEqual(result["verified_cold"], "not-assessed")
            self.assertNotIn(current, json.dumps(result))
            self.assertNotIn(digest(b"calibration"), json.dumps(result))
            self.assertNotIn("comparison", result)
            self.assertNotIn("p95_us", result)
            if witnessed < 20:
                with self.assertRaises(ValueError):
                    validate(files)

    def test_invalid_setup_failed_attempt_or_unmatched_witness(self):
        files = partial(2, 1)
        current = digest(b"next")
        first = json.loads(files["witness.json"])[0]
        self.assertEqual(status(files, image, first["boot"], self.used)["state"], "boot-blocked")
        for key, bad in (
            ("calibration.json", b"{}"),
            (current + ".claim", b'{"reserved":true}'),
            (first["boot"] + ".claim", b'{"reserved":false}'),
            (first["boot"] + ".json", b'{"cache_state":"warm"}'),
            ("witness.json", encode([first | {"boot": current}])),
            ("witness.json", encode([first, first])),
            ("witness.json", encode([first | {"cold_cache": False}])),
        ):
            with self.subTest(key=key), self.assertRaises((ValueError, KeyError)):
                status(files | {key: bad}, image, current, None)


class ColdSeries(unittest.TestCase):
    def test_nearest_ranks_and_uncertainty(self):
        files = fixture()
        result = validate(files)
        self.assertEqual(result["p50_us"], [209_899, 210_000])
        self.assertEqual(result["p95_us"], [299_899, 300_000])
        self.assertEqual(result["comparison"], "within")
        records = json.loads(files["witness.json"])
        records[1]["present_latest"] += 1
        files["witness.json"] = encode(records)
        self.assertEqual(validate(files)["comparison"], "indeterminate")
        records[1].update(present_earliest=START + 300_002, present_latest=START + 300_003)
        files["witness.json"] = encode(records)
        self.assertEqual(validate(files)["comparison"], "above")

    def test_incomplete_and_replayed(self):
        files = fixture()
        records = json.loads(files["witness.json"])
        for broken in (records[:-1], records + records[:1], records[:-1] + records[:1]):
            with self.assertRaises(ValueError):
                validate(files | {"witness.json": encode(broken)})
        for key in ("witness.json", "calibration.json", records[0]["boot"] + ".claim", records[0]["boot"] + ".json"):
            with self.assertRaises((KeyError, ValueError)):
                validate({k: v for k, v in files.items() if k != key})
        with self.assertRaises(ValueError):
            validate(files | {"extra.claim": b'{"reserved":true}'})
        with self.assertRaises(ValueError):
            validate(files, digest(b"wrong release"))
        # Even changing the boot and rehashing the input cannot reuse another launch.
        name = records[0]["boot"] + ".json"
        obj = json.loads(files[name])
        obj["run"] = json.loads(files[records[1]["boot"] + ".json"])["run"]
        records[0].update(child_pid=obj["run"]["child_pid"], observation_sha256=digest(encode(obj)))
        with self.assertRaises(ValueError):
            validate(files | {name: encode(obj), "witness.json": encode(records)})

    def test_witness(self):
        files = fixture()
        records = json.loads(files["witness.json"])
        for key, value in (
            ("source", "PrintWindow"), ("first_launch", False), ("full_boot", False),
            ("cold_cache", False), ("first_f6_displayed", 1), ("child_pid", 0), ("qpc_hz", 10_000_000),
            ("setup_sha256", digest(b"other")), ("evidence_sha256", records[1]["evidence_sha256"]),
            ("observation_sha256", records[1]["observation_sha256"]), ("present_earliest", START + 50),
            ("present_latest", START + 700_000), ("present_latest", START + 90_000),
            ("present_latest", True), ("present_latest", 1.2), ("extra", "ignored"),
        ):
            with self.subTest(key=key), self.assertRaises(ValueError):
                altered = [records[0] | {key: value}, *records[1:]]
                validate(files | {"witness.json": encode(altered)})

    def test_corrupted_observation_even_with_matching_digest(self):
        files = fixture()
        for key, value in (
            ("boot_type", 1), ("boot_type", False), ("boot", digest(b"calibration")),
            ("profile", "other"), ("sha256", digest(b"other")), ("reference", digest(b"other")),
            ("cache_state", "warm"), ("cache_state", "cold"), ("presentation", "confirmed"),
            ("run.sample.run", True), ("run.sample.responsive_window_ms", -1),
            ("run.sample.initial_client_ms", float("nan")), ("run.sample.f6_dispatch_ms", 10.5),
            ("run.sample.focused_client_ms", float("inf")), ("run.sample.focused_client_ms", 98.1234),
            ("run.close_before", START), ("run.start_after", START - 1),
        ):
            with self.subTest(key=key), self.assertRaises(ValueError):
                records = json.loads(files["witness.json"])
                name = records[0]["boot"] + ".json"
                obj = target = json.loads(files[name])
                *parts, leaf = key.split(".")
                for part in parts:
                    target = target[part]
                target[leaf] = value
                data = encode(obj)
                records[0]["observation_sha256"] = digest(data)
                validate(files | {name: data, "witness.json": encode(records)})

    def test_ambiguous_json(self):
        files = fixture()
        with self.assertRaises(ValueError):
            validate(files | {"witness.json": files["witness.json"].replace(b'{"boot":', b'{"boot":0,"boot":', 1)})


if __name__ == "__main__":
    unittest.main()
