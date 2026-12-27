"""Verify the Ferric Files icon set. Optional export requires the pinned resvg CLI."""

import argparse
import hashlib
import os
from pathlib import Path
import re
import stat
import struct
import subprocess
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
import zlib

ROOT = Path(__file__).resolve().parents[1] / "assets" / "icons"
SIZES = (16, 24, 32, 48, 64, 128, 256, 512, 1024)
ICO_SIZES = SIZES[:7]
ICNS_FRAMES = (
    (b"icp4", 16), (b"ic11", 32), (b"icp5", 32), (b"ic12", 64),
    (b"icp6", 64), (b"ic07", 128), (b"ic13", 256), (b"ic08", 256),
    (b"ic14", 512), (b"ic09", 512), (b"ic10", 1024),
)


def windows(frames):
    """ICO directory followed by the original PNG bytes. O(total PNG bytes)."""
    header = struct.pack("<HHH", 0, 1, len(ICO_SIZES))
    entry = struct.Struct("<BBBBHHII")
    offset = len(header) + len(ICO_SIZES) * entry.size
    directory = bytearray(header)
    for size in ICO_SIZES:
        pixel = size % 256  # Zero encodes the 256-pixel frame in ICONDIR.
        length = len(frames[size])
        directory += entry.pack(pixel, pixel, 0, 0, 1, 32, length, offset)
        offset += length
    return bytes(directory) + b"".join(frames[size] for size in ICO_SIZES)


def macos(frames):
    """Big-endian ICNS chunks, each length includes its 8-byte header. O(total bytes)."""
    def chunk(tag, data):
        return struct.pack(">4sI", tag, len(data) + 8) + data

    return chunk(b"icns", b"".join(chunk(tag, frames[size]) for tag, size in ICNS_FRAMES))


GLYPHS = frozenset("""
    archive audio back check chevron-down chevron-right clock close code copy cut desktop
    details document documents downloads drive executable file folder forward grid home
    image list maximize minimize monitor moon more music network paste pictures pin plus
    refresh rename restore search settings share sidebar sort star sun trash up video videos view
""".split())
SHORTCUTS = frozenset("desktop downloads documents pictures music videos".split())
SVG = "{http://www.w3.org/2000/svg}"
ATTRIBUTES = {
    "svg": {"width", "height", "viewBox", "fill", "stroke", "stroke-width",
            "stroke-linecap", "stroke-linejoin"},
    "path": {"fill", "stroke", "stroke-width", "stroke-linecap", "stroke-linejoin",
             "d", "transform"},
    "rect": {"x", "y", "width", "height", "rx", "fill"},
    "defs": set(),
    "linearGradient": {"id", "x1", "x2", "y1", "y2", "gradientUnits"},
    "stop": {"offset", "stop-color"},
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def check_local(path, directory=False):
    """Reject links and Windows junctions in the private checkout."""
    metadata = path.lstat()
    allowed = stat.S_ISDIR if directory else stat.S_ISREG
    require(allowed(metadata.st_mode) and
            not getattr(metadata, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT,
            f"Unexpected file type at {path.name}")


def read(path, limit=1_048_576):
    check_local(path)
    with path.open("rb") as handle:
        data = handle.read(limit + 1)
    require(0 < len(data) <= limit, f"Invalid length at {path.name}")
    return data


def check_svg(data, dimensions):
    """Accept only this project's small, static vector vocabulary. O(source bytes)."""
    require(data.isascii() and not any(s in data for s in (b"<!", b"<?", b"&", b"\0")),
            "Unexpected XML declaration or encoding")
    root = ET.fromstring(data)
    size = "1024 1024" if dimensions == "128 128" else dimensions
    require(root.tag == SVG + "svg" and root.get("viewBox") == "0 0 " + dimensions,
            "Invalid view box")
    require([root.get("width"), root.get("height")] == size.split(),
            "Unexpected intrinsic dimensions")
    require(root.find(SVG + "path") is not None, "Missing geometry")
    for node in root.iter():
        name = node.tag.removeprefix(SVG)
        require((node is root or name != "svg") and node.tag.startswith(SVG) and name in ATTRIBUTES and
                node.attrib.keys() <= ATTRIBUTES[name], "Unexpected SVG element or attribute")
        for key, value in node.attrib.items():
            if key in ("fill", "stroke", "stop-color"):
                require(re.fullmatch(r"none|#[0-9A-F]{6}|url\(#(?:tile|cover)\)", value),
                        "Nonlocal SVG paint")
            if key == "d":
                require(re.fullmatch(r"M[MLHVQCSAZ0-9 .-]+", value), "Invalid path vocabulary")
    if dimensions == "24 24":
        # WarpUI's wgpu shader reads the red channel as the glyph coverage.
        require(root.get("fill") == "none" and root.get("stroke") == "#FFFFFF" and
                root.get("stroke-width") == "1.8" and len(root) == 1 and
                root[0].attrib.keys() == {"d"}, "Expected a monochrome glyph")
    if dimensions == "56 48":
        stops = root.findall(f"{SVG}defs/{SVG}linearGradient/{SVG}stop")
        require(len(stops) == 2 and root[-1].get("stroke"), "Missing shortcut colors")
        shade = [bytes.fromhex(stop.get("stop-color", "")[1:]) for stop in stops]
        require(all(len(rgb) == 3 for rgb in shade), "Expected solid gradient stops")
        # Each channel varies monotonically between stops. Its darkest possible value
        # gives a conservative contrast bound even when the gradient changes hue.
        darkest = [min(pair) for pair in zip(*shade)]
        ink = bytes.fromhex(root[-1].get("stroke")[1:])
        require(len(ink) == 3 and (luminance(darkest) + .05) / (luminance(ink) + .05) >= 3,
                "Shortcut pictogram contrast below 3:1")


def luminance(rgb):
    """WCAG 2.2 relative luminance in O(1) for a single sRGB triplet."""
    def linear(value):
        channel = value / 255
        return channel / 12.92 if channel <= .04045 else ((channel + .055) / 1.055) ** 2.4

    red, green, blue = map(linear, rgb)
    return .2126 * red + .7152 * green + .0722 * blue


def check_png(data, size):
    """Verify resvg's RGBA8 PNG profile with bounded inflation. O(width × height)."""
    require(data.startswith(b"\x89PNG\r\n\x1a\n"), "Invalid PNG signature")
    offset = 8
    for expected in (b"IHDR", b"IDAT", b"IEND"):
        count, tag = struct.unpack_from(">I4s", data, offset)
        end = offset + 8 + count
        require(tag == expected and end + 4 <= len(data), "Invalid PNG chunk")
        crc, = struct.unpack_from(">I", data, end)
        require(crc == zlib.crc32(data[offset + 4:end]), "Invalid PNG checksum")
        payload = data[offset + 8:end]
        if tag == b"IHDR":
            require(payload == struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0),
                    "Invalid PNG dimensions or format")
        elif tag == b"IDAT":
            stride = size * 4 + 1
            limit = stride * size
            decoder = zlib.decompressobj()
            pixels = decoder.decompress(payload, limit + 1)
            require(decoder.eof and not decoder.unused_data and len(pixels) == limit and
                    max(pixels[::stride]) <= 4, "Invalid PNG pixels")
        else:
            require(count == 0 and end + 4 == len(data), "Trailing PNG data")
        offset = end + 4


def render(renderer, source, size):
    """Pass the verified SVG directly to resvg, with no external resources."""
    result = subprocess.run(
        [renderer, "--resources-dir", ROOT, "--skip-system-fonts", "--width", str(size), "-", "-c"],
        input=source, capture_output=True, check=True, timeout=15,
    )
    require(not result.stderr, "resvg emitted a diagnostic")
    return result.stdout


def publish(path, payload):
    """Replace one regular export atomically in an exclusively controlled tree."""
    if path.exists() or path.is_symlink():
        check_local(path)
        if read(path) == payload:
            return
    output = tempfile.NamedTemporaryFile(dir=path.parent, delete=False)
    try:
        with output:
            output.write(payload)
        os.replace(output.name, path)
    except BaseException:
        Path(output.name).unlink(missing_ok=True)
        raise


def check_catalog(renderer=None, write=False):
    for folder in (ROOT.parent, ROOT, ROOT / "shortcuts", ROOT / "glyphs"):
        check_local(folder, directory=True)
    if write:
        require(renderer is not None, "Regeneration requires a renderer")
        (ROOT / "png").mkdir(exist_ok=True)
    check_local(ROOT / "png", directory=True)
    if renderer:
        renderer = renderer.resolve(strict=True)
        check_local(renderer)
        version = subprocess.run([renderer, "--version"], capture_output=True,
                                 check=True, timeout=10).stdout.strip()
        require(version == b"0.47.0", "Expected resvg 0.47.0")
    for group, names, dimensions in (("glyphs", GLYPHS, "24 24"),
                                     ("shortcuts", SHORTCUTS, "56 48")):
        directory = ROOT / group
        require({p.name for p in directory.glob("*.svg")} == {n + ".svg" for n in names},
                f"Unexpected {group} list")
        for name in sorted(names):
            source = read(directory / (name + ".svg"), 4096)
            check_svg(source, dimensions)
            if renderer:
                render(renderer, source, int(dimensions.split()[0]))

    artwork = read(ROOT / "app-icon.svg", 4096)
    check_svg(artwork, "128 128")
    frames = {}
    exports = {}
    for size in SIZES:
        file = ROOT / "png" / f"{size}.png"
        data = render(renderer, artwork, size) if renderer else read(file)
        check_png(data, size)
        frames[size] = exports[file] = data
    exports[ROOT / "app-icon.ico"] = windows(frames)
    exports[ROOT / "app-icon.icns"] = macos(frames)
    sources = {ROOT / "app-icon.svg": artwork, **exports}
    exports[ROOT / "app-icon.sha256"] = "".join(
        f"{hashlib.sha256(data).hexdigest()}  {path.relative_to(ROOT).as_posix()}\n"
        for path, data in sources.items()
    ).encode("ascii")
    for path, data in exports.items():
        if write:
            publish(path, data)
        require(read(path) == data, f"Icon export mismatch at {path.name}")
    print(f"Verified {len(GLYPHS)} glyphs, {len(SHORTCUTS)} shortcuts, {len(SIZES)} PNGs, "
          f"{len(ICO_SIZES)} ICO and {len(ICNS_FRAMES)} ICNS frames.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--resvg", type=Path, help="Path to a trusted resvg 0.47.0 executable")
    parser.add_argument("--write", action="store_true", help="Regenerate the fixed export paths")
    args = parser.parse_args()
    if args.write and not args.resvg:
        parser.error("--write requires --resvg")
    try:
        check_catalog(args.resvg, args.write)
    except (OSError, ValueError, ET.ParseError, struct.error, zlib.error,
            subprocess.SubprocessError) as error:
        sys.exit(f"Icon verification failed. {error}")


class IconTests(unittest.TestCase):
    def test_rejects_active_or_external_svg(self):
        original = read(ROOT / "glyphs" / "back.svg")
        for replacement in (b'<!DOCTYPE svg><svg ', b'<svg onload="run()" ',
                            b'<svg href="file:///bad" '):
            with self.assertRaises(ValueError):
                check_svg(original.replace(b"<svg ", replacement), "24 24")
        with self.assertRaises(ValueError):
            check_svg(original.replace(b"#FFFFFF", b"url(https://invalid)"), "24 24")
        with self.assertRaises(ValueError):
            check_svg(original.replace(b'height="24"', b'height="999999"'), "24 24")

    def test_rejects_glyphs_that_are_invisible_in_the_wgpu_mask(self):
        original = read(ROOT / "glyphs" / "home.svg")
        with self.assertRaisesRegex(ValueError, "monochrome"):
            check_svg(original.replace(b"#FFFFFF", b"#000000"), "24 24")

    def test_shortcut_contrast(self):
        original = read(ROOT / "shortcuts" / "music.svg")
        check_svg(original, "56 48")
        faint = re.sub(rb'stroke="#[A-F0-9]{6}"', b'stroke="#FFFFFF"', original)
        with self.assertRaisesRegex(ValueError, "contrast"):
            check_svg(faint, "56 48")

    def test_rejects_mismatched_or_corrupt_frame(self):
        frame = read(ROOT / "png" / "16.png")
        for invalid in (frame[:-1], frame + b"!", frame[:60] + b"\x00\xff" + frame[62:]):
            with self.assertRaises((ValueError, struct.error)):
                check_png(invalid, 16)
        with self.assertRaises(ValueError):
            check_png(frame, 24)

    def test_windows_directory(self):
        data = read(ROOT / "app-icon.ico")
        self.assertEqual(struct.unpack_from("<HHH", data), (0, 1, 7))
        end = 6 + 7 * 16
        for index, size in enumerate((16, 24, 32, 48, 64, 128, 256)):
            w, h, colors, reserved, planes, depth, length, offset = struct.unpack_from(
                "<BBBBHHII", data, 6 + 16 * index
            )
            self.assertEqual((w or 256, h or 256, colors, reserved, planes, depth, offset),
                             (size, size, 0, 0, 1, 32, end))
            end = offset + length
            self.assertEqual(data[offset:end], read(ROOT / "png" / f"{size}.png"))
        self.assertEqual(end, len(data))

    def test_mac_chunks(self):
        data = read(ROOT / "app-icon.icns")
        self.assertEqual(struct.unpack_from(">4sI", data), (b"icns", len(data)))
        offset = 8
        seen = set()
        while offset < len(data):
            tag, length = struct.unpack_from(">4sI", data, offset)
            self.assertGreater(length, 8)
            self.assertNotIn(tag, seen)
            seen.add(tag)
            size = dict(ICNS_FRAMES)[tag]
            self.assertEqual(data[offset + 8:offset + length], read(ROOT / "png" / f"{size}.png"))
            offset += length
        self.assertEqual(offset, len(data))
        self.assertEqual(len(seen), 11)


if __name__ == "__main__":
    if sys.argv[1:] == ["--test"]:
        unittest.main(argv=[sys.argv[0]])
    else:
        main()
