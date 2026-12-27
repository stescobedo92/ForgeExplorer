"""Check drive navigation on a disposable macOS runner with a private HFS+ image."""
from contextlib import contextmanager
import os
from pathlib import Path
import plistlib
import re
import secrets
import subprocess
import sys
import tempfile
import unittest


def attachment(entries, expected):
    mounts = [e for e in entries if "mount-point" in e]
    if len(mounts) != 1 or mounts[0]["mount-point"] != str(expected):
        raise ValueError("Unexpected mount point")
    device = mounts[0]["dev-entry"]
    if not re.fullmatch(r"/dev/disk[0-9]+(?:s[0-9]+)?", device):
        raise ValueError("Unexpected device")
    return device


def hdiutil(*options):
    return subprocess.run(
        ["/usr/bin/hdiutil", *options], check=True, stdout=subprocess.PIPE,
        stdin=subprocess.DEVNULL, timeout=60,
    ).stdout


@contextmanager
def attached(image, mount, run=hdiutil):
    device = None
    try:
        data = run("attach", "-readonly", "-noautoopen", "-plist", image)
        device = attachment(plistlib.loads(data)["system-entities"], mount)
        yield
    finally:
        # Even if attach timed out or returned malformed output, only detach
        # a single mount still attributed to this exact private image.
        images = plistlib.loads(run("info", "-plist"))["images"]
        own = [item for item in images if item.get("image-path") == str(image)]
        if len(own) != 1:
            raise RuntimeError("Cannot establish test image identity")
        current = attachment(own[0]["system-entities"], mount)
        if device is not None and device != current:
            raise RuntimeError("Test volume device changed")
        run("detach", current)


def verify(token, state):
    run = subprocess.run(
        ["cargo", "test", "--locked", "-p", "ferric-fs", "--test", "macos_navigation",
         "--", "--ignored", "--exact", "mounted_volume", "--nocapture"],
        env=dict(os.environ, FERRIC_VOLUME_TOKEN=token, FERRIC_VOLUME_STATE=state),
        check=True, stdout=subprocess.PIPE, timeout=90,
    )
    if b"verified test volume" not in run.stdout:
        raise RuntimeError("Missing volume test result")
    print(f"Verified read-only test volume ({state})", flush=True)
    return run.stdout


def picker(report):
    targets = re.findall(rb"(?m)^private picker 1 ([0-9])$", report)
    if len(targets) != 1:
        raise RuntimeError("Cannot establish private picker contents")
    return targets[0].decode("ascii")


def exercise(on_mount=None):
    if (sys.platform != "darwin" or os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted"
            or os.environ.get("GITHUB_ACTIONS") != "true"):
        raise RuntimeError("Requires a disposable hosted macOS runner")
    token = secrets.token_hex(8)
    name = "Ferric-" + token
    mount = Path("/Volumes") / name
    if os.path.lexists(mount):
        raise FileExistsError("Volume name already in use")
    with tempfile.TemporaryDirectory() as work:
        source = Path(work) / "source"
        folder = source / "Test Folder"
        folder.mkdir(parents=True)
        (folder / "notes.txt").write_bytes(token.encode("ascii"))
        image = Path(work).resolve(strict=True) / "fixture.dmg"
        hdiutil("create", "-format", "UDRO", "-fs", "HFS+", "-volname", name,
                "-srcfolder", source, image)
        with attached(image, mount):
            if not mount.is_mount() or not os.statvfs(mount).f_flag & os.ST_RDONLY:
                raise RuntimeError("Expected a read-only test volume")
            report = verify(token, "mounted")
            if on_mount is not None:
                index = picker(report)
                on_mount(mount, index)
                if picker(verify(token, "mounted")) != index:
                    raise RuntimeError("Test volume changed during the click sequence")
        verify(token, "detached")


class AttachmentTests(unittest.TestCase):
    def test_picker_requires_a_unique_visible_target(self):
        mark = b"private picker 1 2\n"
        self.assertEqual(picker(b"running test\n" + mark), "2")
        for data in (b"", mark * 2, b"private picker 0 2", b"private picker 1 10", b"private picker 1 -1"):
            with self.assertRaises(RuntimeError):
                picker(data)

    def test_detach_only_our_attachment(self):
        volume = "/Volumes/Ferric-fixture"
        disk = {"mount-point": volume, "dev-entry": "/dev/disk12s1"}

        def device(entries):
            return attachment(entries, volume)

        self.assertEqual(device([{"dev-entry": "/dev/disk12"}, disk]), "/dev/disk12s1")
        for rows in ([], [disk, disk], [dict(disk, **{"mount-point": "/Volumes/Other"})],
                     [dict(disk, **{"dev-entry": "/dev/disk1/../disk2"})]):
            with self.assertRaises(ValueError):
                device(rows)


    def test_cleanup_rechecks_private_image_even_with_invalid_attach_output(self):
        path = Path("/private/test/fixture.dmg")
        volume = "/Volumes/Ferric-fixture"
        entity = {"mount-point": volume, "dev-entry": "/dev/disk12s1"}
        own = {"image-path": str(path), "system-entities": [entity]}
        changed = dict(own)
        changed["system-entities"] = [{"mount-point": volume, "dev-entry": "/dev/disk13s1"}]
        others = {"image-path": "/private/other/fixture.dmg", "system-entities": [entity]}
        calls = []

        def fake(command, *args):
            calls.append((command, *args))
            if command == "attach":
                return reply
            if command == "info":
                return plistlib.dumps({"images": images})
            if command != "detach":
                raise AssertionError("Unexpected command")

        images = [own]
        reply = b"invalid"
        with self.assertRaises(plistlib.InvalidFileException), attached(path, volume, fake):
            self.fail("Invalid output accepted")
        self.assertEqual(calls[-1], ("detach", "/dev/disk12s1"))
        reply = plistlib.dumps(own)
        for images in ([others], [changed], [own, own], []):
            calls.clear()
            with self.assertRaises(RuntimeError), attached(path, volume, fake):
                pass
            self.assertEqual(calls[-1], ("info", "-plist"))


if __name__ == "__main__":
    if sys.argv[1:] == ["--test"]:
        unittest.main(argv=[sys.argv[0]])
    elif sys.argv[1:] == ["--hosted"]:
        exercise()
    else:
        sys.exit("Use --test or --hosted")
