"""Draws Wavey's application icon (spec §4.1, L7: upstream's logo is not
reused): a rounded blue square with three white waves, as a multi-size ICO
of PNG images. Wavey's own work, CC0-1.0. Deterministic.

usage: python scripts/wavey/gen_icon.py
"""

import math
import struct
import zlib
from pathlib import Path

OUT = Path(__file__).resolve().parents[2] / "crates" / "wavey_studio" / "windows" / "wavey.ico"


def pixel(u, v):
    # Rounded square, radius 0.22 of the side.
    r = 0.22
    dx = max(abs(u - 0.5) - (0.5 - r), 0.0)
    dy = max(abs(v - 0.5) - (0.5 - r), 0.0)
    inside = math.hypot(dx, dy) <= r
    if not inside:
        return (0, 0, 0, 0)
    top, bottom = (64, 156, 255), (24, 86, 214)
    base = tuple(int(a + (b - a) * v) for a, b in zip(top, bottom))
    for k, y0 in enumerate((0.33, 0.5, 0.67)):
        wave = y0 + 0.04 * math.sin(u * 1.6 * math.pi * 2)
        if abs(v - wave) < 0.034 and 0.17 < u < 0.83:
            return (255, 255, 255, 255)
    return base + (255,)


def png(size):
    rows = bytearray()
    ss = 4  # supersampling for smooth edges
    for y in range(size):
        rows.append(0)
        for x in range(size):
            acc = [0, 0, 0, 0]
            for sy in range(ss):
                for sx in range(ss):
                    p = pixel((x + (sx + 0.5) / ss) / size, (y + (sy + 0.5) / ss) / size)
                    for i in range(4):
                        acc[i] += p[i]
            rows.extend(round(c / (ss * ss)) for c in acc)

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    header = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(bytes(rows), 9)) + chunk(b"IEND", b"")


def main():
    sizes = [16, 24, 32, 48, 64, 128, 256]
    images = [png(s) for s in sizes]
    out = struct.pack("<HHH", 0, 1, len(sizes))
    offset = 6 + 16 * len(sizes)
    for size, image in zip(sizes, images):
        dim = 0 if size == 256 else size
        out += struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(image), offset)
        offset += len(image)
    out += b"".join(images)
    OUT.write_bytes(out)
    (OUT.parent / "wavey-256.png").write_bytes(images[-1])
    print(OUT, len(out))


if __name__ == "__main__":
    main()
