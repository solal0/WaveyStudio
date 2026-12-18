"""Builds Wavey Studio's program icon, crates/wavey_studio/windows/wavey.ico,
from the owner's assets/Wavey.ico (one 256px image) at every size Windows
asks for. Needs Pillow.

usage: python scripts/wavey/gen_icon.py
"""

from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "assets" / "Wavey.ico"
OUT = ROOT / "crates" / "wavey_studio" / "windows" / "wavey.ico"
SIZES = [16, 24, 32, 48, 64, 128, 256]


def main():
    icon = Image.open(SOURCE)
    icon.size = max(icon.info["sizes"])
    icon.load()
    icon.convert("RGBA").save(OUT, format="ICO", sizes=[(s, s) for s in SIZES])
    print(f"wrote {OUT}")


if __name__ == "__main__":
    main()
