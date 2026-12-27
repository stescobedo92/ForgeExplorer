"""Verify the reviewed MIT WarpUI tree before invoking Cargo. Requires no Git or network."""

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
TREE_SHA256 = "484177d6e0d26f585daf414f9d9a3e10143a8a469afb82d251811ac849a18fcb"
FILES = 143
DIRECTORIES = 31  # Below vendor/warpui, excluding that directory itself.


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


def tree_digest(root=ROOT):
    """Scan a project tree in O(bytes + n log n) time with bounded file counts."""
    root = Path(root)
    vendor = root / "vendor"
    source = vendor / "warpui"
    if not all(is_directory(path) for path in (root, vendor, source)):
        raise ValueError("Expected the vendor/warpui directory")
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
                    if directories > DIRECTORIES:
                        raise ValueError("Extra vendor directory")
                    pending.append(path)
                else:
                    if len(files) >= FILES:
                        raise ValueError("Extra vendor file")
                    with path.open("rb") as stream:
                        files[path.relative_to(source).as_posix()] = hashlib.file_digest(
                            stream, "sha256"
                        ).hexdigest()
    if len(files) != FILES or directories != DIRECTORIES:
        raise ValueError("Incomplete vendor tree")
    return fingerprint(files)


def verify_vendor(root=ROOT):
    """Return the pinned digest only after a successful standalone verification."""
    try:
        actual = tree_digest(root)
    except OSError as error:
        raise ValueError("Unable to verify vendor tree") from error
    if actual != TREE_SHA256:
        raise ValueError("Vendor contents differ from the reviewed WarpUI patch")
    return actual


class VendorBoundary(unittest.TestCase):
    def test_reviewed_tree(self):
        self.assertEqual(verify_vendor(), TREE_SHA256)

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
        ):
            with self.subTest(key=key), patch.dict(globals(), {key: value}):
                with self.assertRaises(ValueError):
                    verify_vendor()


if __name__ == "__main__":
    unittest.main(verbosity=2)
