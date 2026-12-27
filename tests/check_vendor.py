"""Verify both reviewed MIT WarpUI trees before invoking Cargo. Requires no Git or network."""

import hashlib
import os
from pathlib import Path
import stat
import unittest
from types import SimpleNamespace
from unittest.mock import Mock, patch


ROOT = Path(__file__).resolve().parents[1]
REV = "1ee63fe1878495b0a28875e95e1531d5cbb349a5"
# Hash the exact bytes from the pinned Git blobs plus the normalized manifest
# and reviewed edits. Never regenerate this constant as part of a build.
TREE_SHA256 = "668e4d4fabf59634e1f54981e912e60ae119f4094e9f1e3b0399482916d140ea"
FILES = 146
DIRECTORIES = 31  # Below vendor/warpui, excluding that directory itself.
CORE_TREE_SHA256 = "26391211623b360ec0693f6cb406c4e1d91c20cc91d32f66e2ee98bde0992a7d"
CORE_FILES = 149
CORE_DIRECTORIES = 27


def is_directory(path):
    """Classify one component before opening it, assuming an exclusive checkout."""
    info = path.lstat()
    if stat.S_ISLNK(info.st_mode) or (
        getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
    ):
        raise ValueError("Linked vendor path")
    if stat.S_ISDIR(info.st_mode):
        return True
    if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1:
        raise ValueError("Expected a regular private copy of each vendor file")
    if not 0 <= info.st_size <= 1024 * 1024:
        raise ValueError("Unexpected vendor file size")
    return False


def fingerprint(files):
    """Digest sorted ASCII POSIX paths using one 'sha256hex  path' line per file."""
    tree = hashlib.sha256()
    for name in sorted(files):
        tree.update(f"{files[name]}  {name}\n".encode("ascii"))
    return tree.hexdigest()


def tree_digest(root=ROOT, *, crate="warpui"):
    """Scan a project tree in O(bytes + n log n) time with bounded file counts."""
    if crate == "warpui":
        file_count, directory_count = FILES, DIRECTORIES
    elif crate == "warpui_core":
        file_count, directory_count = CORE_FILES, CORE_DIRECTORIES
    else:
        raise ValueError("Unrecognized vendor crate")
    root = Path(root)
    vendor = root / "vendor"
    source = vendor / crate
    if not all(is_directory(path) for path in (root, vendor, source)):
        raise ValueError(f"Expected the vendor/{crate} directory")
    files = {}
    directories = 0
    pending = [source]
    while pending:
        with os.scandir(pending.pop()) as entries:
            for entry in entries:
                path = Path(entry.path)
                if not entry.name.isascii() or not entry.name.isprintable() or "\\" in entry.name:
                    raise ValueError("Invalid vendor path")
                if is_directory(path):
                    directories += 1
                    if directories > directory_count:
                        raise ValueError("Extra vendor directory")
                    pending.append(path)
                else:
                    if len(files) >= file_count:
                        raise ValueError("Extra vendor file")
                    with path.open("rb") as stream:
                        files[path.relative_to(source).as_posix()] = hashlib.file_digest(
                            stream, "sha256"
                        ).hexdigest()
    if len(files) != file_count or directories != directory_count:
        raise ValueError("Incomplete vendor tree")
    return fingerprint(files)


def verified_digests(root=ROOT):
    """Check each independent pin before exposing either digest to callers."""
    pins = {"warpui": TREE_SHA256, "warpui_core": CORE_TREE_SHA256}
    for crate, expected in pins.items():
        try:
            actual = tree_digest(root, crate=crate)
        except OSError as error:
            raise ValueError(f"Unable to verify vendor/{crate}") from error
        if actual != expected:
            raise ValueError(f"Vendor contents differ from the reviewed {crate} patch")
    return pins


def verify_vendor(root=ROOT):
    """Verify both trees and preserve the renderer digest used by diagnostic reports."""
    return verified_digests(root)["warpui"]


class VendorBoundary(unittest.TestCase):
    def test_macos_lifecycle_callbacks_take_one_application_argument(self):
        verify_vendor()
        mac = ROOT / "vendor/warpui/src/platform/mac"
        header = (mac / "objc/app.h").read_text(encoding="utf-8")
        delegate = (mac / "objc/app.m").read_text(encoding="utf-8")
        rust = (mac / "app.rs").read_text(encoding="utf-8")
        # AppKit invokes the delegate methods. Their calls into Rust are direct
        # C function calls, with no implicit selector or notification argument.
        for event in ("did_become_active", "did_resign_active", "will_terminate"):
            name = f"warp_app_{event}"
            with self.subTest(callback=name):
                self.assertIn(f"void {name}(id app);", header)
                self.assertEqual(delegate.count(f"{name}("), 1)
                self.assertIn(f"{name}(note.object);", delegate)
                signature = f'extern "C-unwind" fn {name}(this: &mut Object) {{'
                self.assertTrue(signature in rust, f"Expected {signature}")

    def test_macos_requires_real_shaders_and_volatile_defaults(self):
        verify_vendor()
        package = ROOT / "vendor/warpui"
        build = (package / "build.rs").read_text(encoding="utf-8")
        if "WARP_LOCAL_SKIP_METAL" in build or 'library.starts_with(b"MTLB")' not in build:
            self.fail("Metal library verification must be mandatory")
        app = (package / "src/platform/mac/objc/app.m").read_text(encoding="utf-8")
        if ('registerDefaults:@{@"NSAutoFillHeuristicControllerEnabled": @NO}' not in app
                or 'setBool:NO forKey:@"NSAutoFillHeuristicControllerEnabled"' in app):
            self.fail("This app preference must stay volatile")

    def test_reviewed_tree(self):
        self.assertEqual(verify_vendor(), TREE_SHA256)
        self.assertEqual(tree_digest(crate="warpui_core"), CORE_TREE_SHA256)
        self.assertNotEqual(CORE_TREE_SHA256, TREE_SHA256)

    def test_crate_selection_is_restricted(self):
        for crate in ("", "..", "WarpUI", "warpui/../warpui_core", "/warpui"):
            with self.subTest(crate=crate), self.assertRaises(ValueError):
                tree_digest(crate=crate)

    def test_paths_and_contents_are_bound_independent_of_walk_order(self):
        files = {"Cargo.toml": "a" * 64, "build.rs": "b" * 64, "src/lib.rs": "c" * 64}
        expected = fingerprint(files)
        self.assertEqual(expected, fingerprint(dict(reversed(files.items()))))
        for name in files:
            with self.subTest(name=name):
                self.assertNotEqual(expected, fingerprint(files | {name: "0" * 64}))
                changed = files.copy()
                changed[name.upper()] = changed.pop(name)
                self.assertNotEqual(expected, fingerprint(changed))

    def test_linked_and_special_files_refused(self):
        for mode, attributes, links, size in (
            (stat.S_IFLNK, 0, 1, 1), (stat.S_IFIFO, 0, 1, 1),
            (stat.S_IFREG, 0, 2, 1), (stat.S_IFREG, 0, 1, 1024 * 1024 + 1),
            (stat.S_IFREG, stat.FILE_ATTRIBUTE_REPARSE_POINT, 1, 1),
            (stat.S_IFDIR, stat.FILE_ATTRIBUTE_REPARSE_POINT, 1, 1),
        ):
            path = Mock()
            path.lstat.return_value = SimpleNamespace(
                st_mode=mode, st_file_attributes=attributes, st_nlink=links, st_size=size
            )
            with self.subTest(mode=mode, attributes=attributes), self.assertRaises(ValueError):
                is_directory(path)

    def test_missing_extra_and_modified_inputs_refused(self):
        for key, value in (
            ("FILES", FILES + 1), ("FILES", FILES - 1),
            ("DIRECTORIES", DIRECTORIES + 1), ("DIRECTORIES", DIRECTORIES - 1),
            ("TREE_SHA256", "0" * 64),
            ("CORE_FILES", CORE_FILES + 1), ("CORE_FILES", CORE_FILES - 1),
            ("CORE_DIRECTORIES", CORE_DIRECTORIES + 1),
            ("CORE_DIRECTORIES", CORE_DIRECTORIES - 1),
            ("CORE_TREE_SHA256", "0" * 64),
        ):
            with self.subTest(key=key), patch.dict(globals(), {key: value}):
                with self.assertRaises(ValueError):
                    verify_vendor()


if __name__ == "__main__":
    unittest.main(verbosity=2)
