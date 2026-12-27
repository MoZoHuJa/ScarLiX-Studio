#!/usr/bin/env python3
"""Generate the final ScarLiX Studio app icons as PNG files.

Design (0.2.0): a rounded-square Midnight tile (deep navy to violet
diagonal gradient), a bold geometric "S" stroke in near-white, and a
violet accent dot. The PNGs under src-tauri/icons/ are generated
artifacts, not source: a fresh clone regenerates them with this script
before a Tauri build, because the upload route carries UTF-8 text
only. Pure standard library, deterministic output, 4x supersampling
for antialiased edges.

Usage: python3 scripts/generate-icons.py
"""

import math
import struct
import zlib
from pathlib import Path

TOP = (0x0B, 0x10, 0x26)  # deep navy
BOTTOM = (0x7C, 0x5C, 0xFF)  # violet accent
STROKE = (0xF2, 0xF0, 0xFF)  # near-white
DOT = (0xB7, 0x9C, 0xFF)  # light violet

ICONS = {
    "32x32.png": 32,
    "128x128.png": 128,
    "128x128@2x.png": 256,
    "icon.png": 512,
}

SS = 4  # supersampling factor


def chunk(tag: bytes, data: bytes) -> bytes:
    return struct.pack(">I", len(data)) + tag + data + struct.pack(
        ">I", zlib.crc32(tag + data) & 0xFFFFFFFF
    )


def dist_to_segment(px, py, ax, ay, bx, by):
    dx, dy = bx - ax, by - ay
    length2 = dx * dx + dy * dy
    t = 0.0 if length2 == 0 else max(0.0, min(1.0, ((px - ax) * dx + (py - ay) * dy) / length2))
    cx, cy = ax + t * dx, ay + t * dy
    return math.hypot(px - cx, py - cy)


# Geometric S as a polyline in unit space, plus the accent dot.
S_POINTS = [
    (0.68, 0.30),
    (0.50, 0.22),
    (0.34, 0.30),
    (0.34, 0.42),
    (0.50, 0.50),
    (0.66, 0.58),
    (0.66, 0.70),
    (0.50, 0.78),
    (0.32, 0.70),
]
S_WIDTH = 0.085
DOT_CENTER = (0.72, 0.76)
DOT_RADIUS = 0.055
CORNER = 0.20  # rounded-corner radius in unit space
INSET = 0.04


def sample(x: float, y: float):
    """RGBA at unit-space point (x, y), or transparent outside the tile."""
    # Rounded-square tile test.
    lo, hi = INSET, 1.0 - INSET
    if x < lo or x > hi or y < lo or y > hi:
        return (0, 0, 0, 0)
    cx = min(max(x, lo + CORNER), hi - CORNER)
    cy = min(max(y, lo + CORNER), hi - CORNER)
    if math.hypot(x - cx, y - cy) > CORNER:
        return (0, 0, 0, 0)
    t = (x + y) / 2.0
    r = round(TOP[0] + (BOTTOM[0] - TOP[0]) * t)
    g = round(TOP[1] + (BOTTOM[1] - TOP[1]) * t)
    b = round(TOP[2] + (BOTTOM[2] - TOP[2]) * t)
    d = min(
        dist_to_segment(x, y, *S_POINTS[i], *S_POINTS[i + 1])
        for i in range(len(S_POINTS) - 1)
    )
    if d <= S_WIDTH / 2.0:
        return (*STROKE, 255)
    if math.hypot(x - DOT_CENTER[0], y - DOT_CENTER[1]) <= DOT_RADIUS:
        return (*DOT, 255)
    return (r, g, b, 255)


def icon_png(size: int) -> bytes:
    ss = SS if size <= 128 else 2
    rows = []
    for py in range(size):
        row = bytearray(b"\x00")
        for px in range(size):
            acc = [0, 0, 0, 0]
            for sy in range(ss):
                for sx in range(ss):
                    x = (px + (sx + 0.5) / ss) / size
                    y = (py + (sy + 0.5) / ss) / size
                    rgba = sample(x, y)
                    # Premultiply by alpha so edges blend cleanly.
                    a = rgba[3] / 255.0
                    acc[0] += rgba[0] * a
                    acc[1] += rgba[1] * a
                    acc[2] += rgba[2] * a
                    acc[3] += rgba[3]
            n = ss * ss
            alpha = acc[3] / n
            if alpha <= 0:
                row += b"\x00\x00\x00\x00"
            else:
                scale = 255.0 / alpha
                row += bytes(
                    (
                        min(255, round(acc[0] / n * scale)),
                        min(255, round(acc[1] / n * scale)),
                        min(255, round(acc[2] / n * scale)),
                        round(alpha),
                    )
                )
        rows.append(bytes(row))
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
        target = out / name
        target.write_bytes(icon_png(size))
        target.chmod(0o644)  # appimagetool rejects 0640 icons
        print(f"wrote {out / name} ({size}x{size})")


if __name__ == "__main__":
    main()
