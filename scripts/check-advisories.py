"""Gate every warning in cargo-audit 0.22.2's full lockfile report. See docs/SECURITY.md."""

import json
from pathlib import Path
import subprocess
import sys
import unittest


# Only RustSec maintenance notices reviewed for this exact package and version.
# Keep the normal cargo audit output visible. No advisory IDs are suppressed.
REVIEWED = {
    "RUSTSEC-2025-0141": ("bincode", "1.3.3"),
    "RUSTSEC-2026-0543": ("chrono", "0.4.46"),
    "RUSTSEC-2024-0388": ("derivative", "2.2.0"),
    "RUSTSEC-2024-0384": ("instant", "0.1.13"),
    "RUSTSEC-2024-0436": ("paste", "1.0.15"),
    "RUSTSEC-2026-0206": ("rustybuzz", "0.20.1"),
    "RUSTSEC-2026-0192": ("ttf-parser", "0.25.1"),
    "RUSTSEC-2026-0371": ("zbus_names", "4.3.5"),
    "RUSTSEC-2026-0370": ("zvariant", "5.15.1"),
    "RUSTSEC-2026-0372": ("zvariant_derive", "5.15.1"),
}
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
SETTINGS = {
    "target_arch": [],
    "target_os": [],
    "severity": None,
    "ignore": [],
    "informational_warnings": ["unmaintained", "unsound", "notice"],
}


def verify(report):
    """Validate a full audit in O(warnings) time, failing closed on schema changes."""
    if report["settings"] != SETTINGS or report["database"]["advisory-count"] <= 0:
        raise ValueError("Expected an unfiltered audit with the full RustSec database")
    if report["lockfile"]["dependency-count"] <= 0:
        raise ValueError("Empty lockfile report")
    if report["vulnerabilities"] != {"found": False, "count": 0, "list": []}:
        raise ValueError("RustSec vulnerability or unexpected report format")
    groups = report["warnings"]
    if not isinstance(groups, dict) or groups.keys() - {"unmaintained"}:
        raise ValueError("Unexpected warning category")
    notices = groups.get("unmaintained", [])
    if not isinstance(notices, list):
        raise ValueError("Invalid maintenance warning list")
    for warning in notices:
        advisory = warning["advisory"]
        package = warning["package"]
        if (
            warning["kind"] != "unmaintained"
            or advisory["informational"] != "unmaintained"
            or advisory["cvss"] is not None
            or warning["versions"]["patched"] != []
            or package["source"] != REGISTRY
            or advisory["package"] != package["name"]
            or REVIEWED.get(advisory["id"]) != (package["name"], package["version"])
        ):
            raise ValueError("Unreviewed advisory or changed package. Inspect cargo audit")
    return len(notices)


def main():
    try:
        audit = subprocess.run(
            ["cargo", "audit", "--format", "json"],
            cwd=Path(__file__).resolve().parents[1],
            stdout=subprocess.PIPE,
            timeout=300,
            check=True,
        )
        count = verify(json.loads(audit.stdout))
    except subprocess.TimeoutExpired:
        print("Advisory gate timed out after 300 seconds", file=sys.stderr)
        return 1
    except (OSError, subprocess.CalledProcessError, KeyError, TypeError, ValueError) as error:
        print(f"Advisory gate failed ({error!a})", file=sys.stderr)
        return 1
    print(f"{count} reviewed maintenance notices. No new advisories.")
    return 0


class PolicyTests(unittest.TestCase):
    def setUp(self):
        self.notice = {
            "kind": "unmaintained",
            "advisory": {
                "id": "RUSTSEC-2025-0141",
                "package": "bincode",
                "informational": "unmaintained",
                "cvss": None,
            },
            "package": {"name": "bincode", "version": "1.3.3", "source": REGISTRY},
            "versions": {"patched": []},
        }
        self.report = {
            "settings": dict(SETTINGS),
            "database": {"advisory-count": 1},
            "lockfile": {"dependency-count": 1},
            "vulnerabilities": {"found": False, "count": 0, "list": []},
            "warnings": {"unmaintained": [self.notice]},
        }

    def test_reviewed_or_removed(self):
        self.assertEqual(verify(self.report), 1)
        self.report["warnings"] = {}
        self.assertEqual(verify(self.report), 0)

    def test_new_advisory_and_changed_dependency(self):
        for item, key, value in [
            ("advisory", "id", "RUSTSEC-2099-0000"),
            ("advisory", "informational", "unsound"),
            ("advisory", "cvss", "changed"),
            ("package", "version", "1.3.4"),
            ("package", "source", "unapproved-registry"),
            ("versions", "patched", [">=1.3.4"]),
        ]:
            with self.subTest(item=item, key=key):
                previous = self.notice[item][key]
                self.notice[item][key] = value
                with self.assertRaises(ValueError):
                    verify(self.report)
                self.notice[item][key] = previous

    def test_vulnerability_or_partial_report(self):
        for key, value in [
            ("vulnerabilities", {"found": True, "count": 1, "list": [{}]}),
            ("warnings", {"unsound": [{}]}),
            ("warnings", {"yanked": [{}]}),
            ("warnings", {"unmaintained": {}}),
            ("settings", dict(SETTINGS, ignore=["RUSTSEC-2025-0141"])),
            ("database", {"advisory-count": 0}),
            ("lockfile", {"dependency-count": 0}),
        ]:
            with self.subTest(section=key), self.assertRaises(ValueError):
                verify({**self.report, key: value})


if __name__ == "__main__":
    if sys.argv[1:] == ["--test"]:
        unittest.main(argv=sys.argv[:1])
    elif len(sys.argv) == 1:
        sys.exit(main())
    else:
        sys.exit("Usage: python scripts/check-advisories.py [--test]")
