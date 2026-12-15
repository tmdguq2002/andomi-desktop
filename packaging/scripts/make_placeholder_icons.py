"""Interim app icons and MSIX logos from the turn-front sprite.

DS-A2 owns the real logo set (head crop, scale-100..400 variants, tray ICO).
Until then the packaging uses these plain fits of the whole figure.

Run from the repo root:  uv run --with pillow packaging/scripts/make_placeholder_icons.py
"""

from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / "apps/desktop/src/assets/sprites/turn-front@3x.png"
MSIX_ASSETS = ROOT / "packaging/msix/Assets"
ICON_DIRS = [ROOT / "apps/desktop/src-tauri/icons", ROOT / "spikes/s1s2/src-tauri/icons"]


def fit(img: Image.Image, w: int, h: int, margin: float = 0.06) -> Image.Image:
    canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    box_w, box_h = int(w * (1 - 2 * margin)), int(h * (1 - 2 * margin))
    scale = min(box_w / img.width, box_h / img.height)
    resized = img.resize((max(1, round(img.width * scale)), max(1, round(img.height * scale))), Image.LANCZOS)
    canvas.alpha_composite(resized, ((w - resized.width) // 2, (h - resized.height) // 2))
    return canvas


def main() -> None:
    src = Image.open(SRC).convert("RGBA")
    src = src.crop(src.getbbox())

    MSIX_ASSETS.mkdir(parents=True, exist_ok=True)
    for name, (w, h) in {
        "StoreLogo.png": (50, 50),
        "Square44x44Logo.png": (44, 44),
        "Square150x150Logo.png": (150, 150),
        "Wide310x150Logo.png": (310, 150),
    }.items():
        fit(src, w, h).save(MSIX_ASSETS / name, optimize=True)

    for d in ICON_DIRS:
        d.mkdir(parents=True, exist_ok=True)
        big = fit(src, 512, 512, margin=0.03)
        big.save(d / "icon.png", optimize=True)
        for size, name in [(32, "32x32.png"), (128, "128x128.png"), (256, "128x128@2x.png")]:
            fit(src, size, size, margin=0.03).save(d / name, optimize=True)
        big.save(d / "icon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])


if __name__ == "__main__":
    main()
