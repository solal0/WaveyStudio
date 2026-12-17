"""Builds Wavey Studio's program icon, crates/wavey_studio/windows/wavey.ico,
from the owner's mark assets/Wavey.png drawn in the brand blue #00A2FF (the
same colouring as `wavey_build::logo`). Needs Pillow.

usage: python scripts/wavey/gen_icon.py
"""

from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "assets" / "Wavey.png"
OUT = ROOT / "crates" / "wavey_studio" / "windows" / "wavey.ico"
BRAND = (0x00, 0xA2, 0xFF)
SIZES = [16, 24, 32, 48, 64, 128, 256]


def main():
    mark = Image.open(SOURCE).convert("RGBA")
    alpha = mark.getchannel("A")
    tinted = Image.new("RGBA", mark.size, BRAND + (0,))
    tinted.putalpha(alpha)
    tinted.save(OUT, format="ICO", sizes=[(s, s) for s in SIZES])
    print(f"wrote {OUT}")


if __name__ == "__main__":
    main()
