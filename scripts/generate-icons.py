#!/usr/bin/env python3
"""Generate the placeholder app icons (Midnight gradient) as PNG files.

The PNGs under src-tauri/icons/ are generated artifacts, not source: a
fresh clone regenerates them with this script before a Tauri build.
Pure standard library, deterministic output.

Usage: python3 scripts/generate-icons.py
"""

import struct
import zlib
from pathlib import Path

# Midnight palette endpoints (sample theme colors).
TOP = (0x0B, 0x10, 0x26)     # deep navy
BOTTOM = (0x7C, 0x5C, 0xFF)  # violet accent

ICONS = {
    "32x32.png": 32,
    "128x128.png": 128,
    "128x128@2x.png": 256,
    "icon.png": 512,
}


def chunk(tag: bytes, data: bytes) -> bytes:
    return struct.pack(">I", len(data)) + tag + data + struct.pack(
        ">I", zlib.crc32(tag + data) & 0xFFFFFFFF
    )


def gradient_png(size: int) -> bytes:
    rows = []
    for y in range(size):
        t = y / max(size - 1, 1)
        r = round(TOP[0] + (BOTTOM[0] - TOP[0]) * t)
        g = round(TOP[1] + (BOTTOM[1] - TOP[1]) * t)
        b = round(TOP[2] + (BOTTOM[2] - TOP[2]) * t)
        rows.append(b"\x00" + bytes((r, g, b, 255)) * size)
    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(b"".join(rows), 9))
        + chunk(b"IEND", b"")
    )


def main() -> None:
    out = Path(__file__).resolve().parent.parent / "src-tauri" / "icons"
    out.mkdir(parents=True, exist_ok=True)
    for name, size in ICONS.items():
        (out / name).write_bytes(gradient_png(size))
        print(f"wrote {out / name} ({size}x{size})")


if __name__ == "__main__":
    main()
