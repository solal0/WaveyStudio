"""Generates Wavey Core Content v0 (spec §7.8): the sky, sun, moon, face,
spawn, particle and placeholder textures and the character sound set,
drawn and synthesised here from nothing, so they are Wavey's own work
(CC0-1.0) and derive from no Roblox asset.

Deterministic: the same script writes byte-identical files. Only the Python
standard library is used.

usage: python scripts/wavey/gen_core_content.py
"""

import math
import random
import struct
import wave
import zlib
from pathlib import Path

OUT = Path(__file__).resolve().parents[2] / "crates" / "wavey_core_content" / "content"


def png(path, width, height, pixel, alpha=True):
    """Writes `pixel(x, y) -> (r, g, b[, a])`, each 0..255, as a PNG."""
    channels = 4 if alpha else 3
    rows = bytearray()
    for y in range(height):
        rows.append(0)
        for x in range(width):
            p = pixel(x, y)
            rows.extend(max(0, min(255, int(round(c)))) for c in p[:channels])

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    header = struct.pack(">IIBBBBB", width, height, 8, 6 if alpha else 2, 0, 0, 0)
    data = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(bytes(rows), 9)) + chunk(b"IEND", b"")
    target = OUT / path
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_bytes(data)


def mix(a, b, t):
    return tuple(x + (y - x) * t for x, y in zip(a, b))


def smooth(t):
    t = max(0.0, min(1.0, t))
    return t * t * (3 - 2 * t)


# Sky colours: zenith, horizon, ground.
ZENITH = (74, 128, 214)
HORIZON = (196, 222, 245)
GROUND = (120, 124, 128)


def sky():
    size = 256
    for face in ("rt", "lf", "ft", "bk"):
        # Row 0 is the top of a side panel, the middle row the horizon.
        def side(x, y):
            v = y / (size - 1)
            if v < 0.5:
                return mix(ZENITH, HORIZON, smooth(v / 0.5) ** 1.5)
            return mix(HORIZON, GROUND, smooth((v - 0.5) / 0.08))

        png(f"sky/sky512_{face}.tex", size, size, side, alpha=False)
    png("sky/sky512_up.tex", size, size, lambda x, y: ZENITH, alpha=False)
    png("sky/sky512_dn.tex", size, size, lambda x, y: GROUND, alpha=False)

    # Sun and moon are drawn additively over the sky: black is transparent.
    def disc(colour, radius, glow):
        def pixel(x, y):
            d = math.hypot(x - 63.5, y - 63.5) / 64
            core = 1.0 - smooth((d - radius) / 0.03)
            halo = max(0.0, 1.0 - d) ** glow * 0.35
            k = min(1.0, core + halo)
            return tuple(c * k for c in colour)

        return pixel

    png("sky/sun.jpg", 128, 128, disc((255, 250, 235), 0.32, 3.0), alpha=False)
    png("sky/moon.jpg", 128, 128, disc((215, 220, 230), 0.42, 8.0), alpha=False)


def face():
    size = 256

    def pixel(x, y):
        u, v = x / size, y / size
        eye = min(math.hypot((u - 0.36) / 0.045, (v - 0.40) / 0.075), math.hypot((u - 0.64) / 0.045, (v - 0.40) / 0.075))
        r = math.hypot(u - 0.5, v - 0.47)
        smile = abs(r - 0.21) < 0.022 and v > 0.56
        on = eye <= 1.0 or smile
        return (20, 20, 20, 255 if on else 0)

    png("textures/face.png", size, size, pixel)


def spawn():
    size = 256

    def pixel(x, y):
        d = math.hypot(x - 127.5, y - 127.5) / 128
        ring = abs(d - 0.72) < 0.07
        dot = d < 0.22
        return (255, 255, 255, 230 if ring or dot else 0)

    png("textures/SpawnLocation.png", size, size, pixel)


def particles():
    size = 64

    def soft(x, y):
        d = math.hypot(x - 31.5, y - 31.5) / 32
        return (255, 255, 255, 255 * (1 - smooth(d)))

    def sparkle(x, y):
        dx, dy = abs(x - 31.5) / 32, abs(y - 31.5) / 32
        star = max(0.0, 1 - (dx * dy) * 40 - max(dx, dy) * 0.9)
        core = max(0.0, 1 - math.hypot(dx, dy) * 3)
        return (255, 255, 255, 255 * min(1.0, star + core))

    png("textures/particles/smoke_main.dds", size, size, soft)
    png("textures/particles/fire_main.dds", size, size, soft)
    png("textures/particles/sparkles_main.dds", size, size, sparkle)
    png("textures/ui/GuiImagePlaceholder.png", 64, 64, lambda x, y: (200, 200, 200, 255))


RATE = 22050


def wav(path, seconds, sample):
    """Writes mono 16-bit `sample(t) -> -1..1` as a WAV."""
    frames = bytearray()
    count = int(RATE * seconds)
    for i in range(count):
        t = i / RATE
        frames.extend(struct.pack("<h", int(max(-1.0, min(1.0, sample(t))) * 32767 * 0.8)))
    target = OUT / path
    target.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(target), "wb") as out:
        out.setnchannels(1)
        out.setsampwidth(2)
        out.setframerate(RATE)
        out.writeframes(bytes(frames))


def sounds():
    noise = random.Random(0xA7E)
    table = [noise.uniform(-1, 1) for _ in range(RATE)]

    def n(t):
        return table[int(t * RATE) % RATE]

    def env(t, length, attack=0.005):
        return min(1.0, t / attack) * max(0.0, 1 - t / length)

    def sweep(f0, f1, length):
        def s(t):
            f = f0 + (f1 - f0) * t / length
            return math.sin(2 * math.pi * f * t) * env(t, length)

        return s

    wav("sounds/action_jump.mp3", 0.18, sweep(300, 700, 0.18))
    wav("sounds/action_jump_land.mp3", 0.12, lambda t: (n(t) * 0.5 + math.sin(2 * math.pi * 90 * t)) * env(t, 0.12))
    wav("sounds/action_footsteps_plastic.mp3", 0.07, lambda t: n(t) * env(t, 0.07, 0.002) * 0.6)
    wav("sounds/action_get_up.mp3", 0.2, sweep(200, 400, 0.2))
    wav("sounds/action_falling.ogg", 1.0, lambda t: n(t) * 0.15 * (0.6 + 0.4 * math.sin(2 * math.pi * 1.5 * t)))
    wav("sounds/action_swim.mp3", 0.4, lambda t: n(t) * env(t, 0.4, 0.08) * 0.4)
    wav("sounds/impact_water.mp3", 0.35, lambda t: n(t) * env(t, 0.35, 0.003) * 0.8)
    wav("sounds/uuhhh.mp3", 0.4, sweep(420, 160, 0.4))
    wav("sounds/clickfast.wav", 0.03, lambda t: math.sin(2 * math.pi * 1800 * t) * env(t, 0.03, 0.001))


if __name__ == "__main__":
    sky()
    face()
    spawn()
    particles()
    sounds()
    for path in sorted(OUT.rglob("*")):
        if path.is_file():
            print(path.relative_to(OUT).as_posix(), path.stat().st_size)
