"""Andomi app icon, tray icon and MSIX logos (architecture.md §6.2-8, task DS-A2).

BUILD TOOL ONLY. Uses PyMuPDF (AGPL-3.0) through build_sprites; only the generated PNG/ICO files ship.

Usage (from tools/asset-pipeline):
    uv run python build_icons.py            # write packaging/msix/Assets, src-tauri/icons and the review sheet
    uv run python build_icons.py --check    # rebuild into a temp dir and byte-compare with the files on disk

The art is the head of the flat `turn-front` pose. It is replayed from the vector paths of the source, so the
body (and the AUC wordmark on it) is left out without cutting through pixels, and every size is rendered
directly instead of being scaled from another icon:
  - a thin white rim keeps the navy hood and purple horn visible on dark taskbars; the `lightunplated`
    files, which Windows shows on light taskbars, leave it out and use the space for the head
  - up to 32 px the eyes, cheeks and mouth are fitted to whole pixels (HINTS) and the nose is dropped
"""

from __future__ import annotations

import argparse
import io
import struct
import sys
import tempfile
from functools import lru_cache
from pathlib import Path

import numpy as np
import pymupdf
import yaml
from PIL import Image, ImageDraw, ImageFont
from scipy import ndimage as ndi

import build_sprites as bs

MSIX_DIR = Path("packaging/msix/Assets")
ICON_DIR = Path("apps/desktop/src-tauri/icons")
SHEET = Path("assets/review/icon-sheet.png")

LAYER = "INFO"
HEAD_BOX = (240.0, 445.0, 294.0, 501.0)  # pt; holds every head path of turn-front completely
CHIN_Y = 490.0  # pt; head paths have their centre above this, scarf and body below
HEAD_PATHS = 17
SHADE_FILL = (0.53, 0.53, 0.53)  # shadow under the horn band ...
SHADE_OPACITY = 0.55  # ... whose blend get_drawings() does not report; a test compares it with the real render

# scale-100 size of each logo, and the share of the height taken by the head
LOGOS = {
    "StoreLogo": ((50, 50), 0.92),
    "Square44x44Logo": ((44, 44), 0.92),
    "Square150x150Logo": ((150, 150), 0.66),
    "Wide310x150Logo": ((310, 150), 0.66),
}
SCALES = (100, 125, 150, 200, 400)
TARGET_SIZES = (16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 256)
# Windows picks an entry by size. tauri-codegen 2.8.1 embeds only the largest one as the window icon.
APP_ICO_SIZES = (32, 16, 20, 24, 40, 48, 64, 128, 256)
TRAY_ICO_SIZES = (32, 16, 20, 24, 28, 40, 48)  # 16 px at 100..300 % display scale
APP_PNGS = {"32x32.png": 32, "128x128.png": 128, "128x128@2x.png": 256, "icon.png": 512}

# Whole-pixel boxes for the facial features: (inner edge, outer edge) distance from the vertical axis,
# then (top, bottom) from the icon's top. Mirrored for the other side. `smile` = raised mouth corners.
HINTS = {
    16: {"eye": (1, 3, 9, 11), "cheek": (3, 5, 11, 12), "mouth": (0, 1, 11, 12)},
    20: {"eye": (1, 3, 11, 14), "cheek": (3, 6, 14, 15), "mouth": (0, 1, 15, 16)},
    24: {"eye": (1, 3, 13, 16), "cheek": (4, 7, 16, 18), "mouth": (0, 2, 18, 19), "smile": (2, 3, 17, 18)},
    28: {"eye": (1, 3, 15, 18), "cheek": (4, 7, 18, 20), "mouth": (0, 2, 20, 21), "smile": (2, 3, 19, 20)},
    30: {"eye": (1, 4, 16, 20), "cheek": (5, 8, 20, 22), "mouth": (0, 2, 22, 23), "smile": (2, 3, 21, 22)},
    32: {"eye": (1, 4, 17, 21), "cheek": (5, 9, 21, 23), "mouth": (0, 2, 23, 24), "smile": (2, 4, 22, 23)},
}
EYE_RADIUS = {16: 0.25}  # share of the eye width; 0.5 = fully rounded ends, too faint for a 2x2 px eye


# --------------------------------------------------------------------------- art


def head_paths(data: bytes, page: int) -> list[dict]:
    """Vector paths of the turn-front head, in paint order."""
    renderer = bs.Renderer(data, page)
    renderer.set_layers([LAYER])
    x0, y0, x1, y1 = HEAD_BOX
    paths = []
    for d in renderer.doc[page].get_drawings():
        r = d["rect"]
        if x0 <= r.x0 and r.x1 <= x1 and y0 <= r.y0 and r.y1 <= y1 and (r.y0 + r.y1) / 2 < CHIN_Y:
            if d["type"] != "f" or any(it[0] not in ("l", "c") for it in d["items"]):
                raise bs.PipelineError(f"unexpected head path {d['type']} at {r}")
            paths.append({"items": d["items"], "fill": d["fill"], "rect": tuple(r), "part": _part(d)})
    if len(paths) != HEAD_PATHS:
        raise bs.PipelineError(f"expected {HEAD_PATHS} head paths, found {len(paths)}")
    return paths


def _part(d: dict) -> str | None:
    """Name the facial features: the only paths small enough to sit inside the face below the horns."""
    r, (red, green, blue) = d["rect"], d["fill"]
    if r.y0 < 476 or r.y1 > 488:
        return None
    if r.width > 11:
        return "mouth"
    if r.width > 8:
        return "cheek"
    if red + green + blue == 0:
        return "eye"
    return "glint" if (red, green, blue) == (1.0, 1.0, 1.0) else "nose"


class HeadArt:
    def __init__(self, paths: list[dict]):
        self.paths = paths
        # tight geometric bounds: hood outline for x and bottom, horn outline for the top
        outline = [p for p in paths if p["part"] is None]
        pts = np.array([q for p in outline for s in p["items"] for q in _flatten(s)])
        self.x0, self.y0 = pts.min(axis=0)
        self.x1, self.y1 = pts.max(axis=0)
        self.render = lru_cache(maxsize=None)(self._render)

    def _render(self, size: int, rim: bool) -> np.ndarray:
        """size x size straight-alpha RGBA head, filling the square (minus the rim)."""
        ss = max(4, -(-1024 // size))  # integer supersampling, so HINTS fall on exact pixel edges
        full = size * ss
        rim_px = max(0.5, size * 0.025) if rim else 0.0
        k = (size - 2 * rim_px) * ss / max(self.x1 - self.x0, self.y1 - self.y0)
        cx, cy = (self.x0 + self.x1) / 2, (self.y0 + self.y1) / 2

        def place(p):
            return pymupdf.Point((p.x - cx) * k + full / 2, (p.y - cy) * k + full / 2)

        hints = HINTS.get(size)
        doc = pymupdf.open()
        page = doc.new_page(width=full, height=full)
        for path in self.paths:
            part = path["part"]
            shape = page.new_shape()
            opacity = SHADE_OPACITY if np.allclose(path["fill"], SHADE_FILL, atol=0.01) else 1.0
            if hints and part in ("glint", "nose"):
                continue
            if hints and part:
                inner, outer, top, bottom = (v * ss for v in hints[part])
                if part == "mouth":
                    shape.draw_rect(pymupdf.Rect(full / 2 - outer, top, full / 2 + outer, bottom))
                    if "smile" in hints:
                        a, b, t, u = (v * ss for v in hints["smile"])
                        shape.draw_rect(pymupdf.Rect(full / 2 - b, t, full / 2 - a, u))
                        shape.draw_rect(pymupdf.Rect(full / 2 + a, t, full / 2 + b, u))
                    opacity = 0.6  # a full black pixel row would outweigh the thin smile it stands for
                else:
                    left = path["rect"][0] < cx
                    a, b = (full / 2 - outer, full / 2 - inner) if left else (full / 2 + inner, full / 2 + outer)
                    shape.draw_rect(pymupdf.Rect(a, top, b, bottom), radius=EYE_RADIUS.get(size, 0.5) if part == "eye" else None)
            else:
                for it in path["items"]:
                    (shape.draw_line if it[0] == "l" else shape.draw_bezier)(*map(place, it[1:]))
            shape.finish(fill=path["fill"], color=None, width=0, closePath=True, fill_opacity=opacity)
            shape.commit()
        pix = page.get_pixmap(alpha=True)
        big = np.frombuffer(pix.samples, np.uint8).reshape(full, full, 4).astype(np.float64) / 255
        if rim:
            dist = ndi.distance_transform_edt(big[..., 3] < 0.5)
            white = np.clip(rim_px * ss - dist + 0.5, 0, 1)[..., None]
            big = big + white * (1 - big[..., 3:])
        small = big.reshape(size, ss, size, ss, 4).mean(axis=(1, 3))
        premultiplied = np.floor(small * 255 + 0.5).astype(np.uint8)
        premultiplied[..., :3] = np.minimum(premultiplied[..., :3], premultiplied[..., 3:])
        return bs.unpremultiply(premultiplied)


def _flatten(segment) -> list[tuple[float, float]]:
    pts = np.array([(p.x, p.y) for p in segment[1:]])
    if segment[0] == "l":
        return [tuple(p) for p in pts]
    t = np.linspace(0, 1, 33)[:, None]
    curve = (1 - t) ** 3 * pts[0] + 3 * (1 - t) ** 2 * t * pts[1] + 3 * (1 - t) * t**2 * pts[2] + t**3 * pts[3]
    return [tuple(p) for p in curve]


def logo(art: HeadArt, w: int, h: int, share: float) -> np.ndarray:
    """Head centred on a transparent w x h canvas."""
    size = round(h * share)
    size += (h - size) % 2
    out = np.zeros((h, w, 4), np.uint8)
    y, x = (h - size) // 2, (w - size) // 2
    out[y : y + size, x : x + size] = art.render(size, True)
    return out


# --------------------------------------------------------------------------- ICO


def ico_bytes(frames: list[np.ndarray]) -> bytes:
    """Multi-size ICO, entries in the given order. 32-bit BMP entries, PNG only for 256 px."""
    blobs = []
    for a in frames:
        n = a.shape[0]
        if n >= 256:
            blobs.append(bs.png_bytes(a))
            continue
        header = struct.pack("<IiiHHIIiiII", 40, n, 2 * n, 1, 32, 0, 0, 0, 0, 0, 0)
        bgra = a[::-1, :, [2, 1, 0, 3]].tobytes()
        stride = -(-n // 32) * 4
        mask = np.zeros((n, stride * 8), np.uint8)
        mask[:, :n] = a[::-1, :, 3] == 0
        blobs.append(header + bgra + np.packbits(mask, axis=1).tobytes())
    out = struct.pack("<HHH", 0, 1, len(frames))
    offset = 6 + 16 * len(frames)
    for a, b in zip(frames, blobs):
        n = a.shape[0] % 256  # 256 is stored as 0
        out += struct.pack("<BBBBHHII", n, n, 0, 0, 1, 32, len(b), offset)
        offset += len(b)
    return out + b"".join(blobs)


# --------------------------------------------------------------------------- build


def scaled(v: int, scale: int) -> int:
    return (v * scale + 50) // 100  # half up: 150 at 125 % = 188


def make_files(art: HeadArt) -> dict[Path, bytes]:
    files: dict[Path, bytes] = {}
    for name, ((w, h), share) in LOGOS.items():
        for s in SCALES:
            png = bs.png_bytes(logo(art, scaled(w, s), scaled(h, s), share))
            files[MSIX_DIR / f"{name}.scale-{s}.png"] = png
            if s == 100:  # the name the manifest uses; the only one Windows finds without resources.pri
                files[MSIX_DIR / f"{name}.png"] = png
    for n in TARGET_SIZES:
        rimmed, plain = bs.png_bytes(art.render(n, True)), bs.png_bytes(art.render(n, False))
        base = f"Square44x44Logo.targetsize-{n}"
        files[MSIX_DIR / f"{base}.png"] = rimmed
        files[MSIX_DIR / f"{base}_altform-unplated.png"] = rimmed
        files[MSIX_DIR / f"{base}_altform-lightunplated.png"] = plain
    for name, n in APP_PNGS.items():
        files[ICON_DIR / name] = bs.png_bytes(art.render(n, True))
    files[ICON_DIR / "icon.ico"] = ico_bytes([art.render(n, True) for n in APP_ICO_SIZES])
    files[ICON_DIR / "tray.ico"] = ico_bytes([art.render(n, True) for n in TRAY_ICO_SIZES])
    return files


def build(root: Path, poses_path: Path = bs.DEFAULT_POSES, log=print) -> list[Path]:
    """Write every icon below `root` (the repo root, or a temp dir for --check). Returns relative paths."""
    cfg = yaml.safe_load(poses_path.read_text(encoding="utf-8"))
    src = bs.REPO_ROOT / cfg["source"]
    data = bs.load_source(src, cfg["sourceSha256"])
    log(f"source ok  {cfg['source']}  sha256={cfg['sourceSha256']}")
    files = make_files(HeadArt(head_paths(data, cfg.get("page", 0))))
    files[SHEET] = review_sheet(files)
    for rel, b in sorted(files.items()):
        (root / rel).parent.mkdir(parents=True, exist_ok=True)
        (root / rel).write_bytes(b)
    after = bs.sha256_file(src)
    if after != cfg["sourceSha256"].lower():
        raise bs.SourceHashMismatch(f"source changed during build: {after}")
    log(f"source unchanged after build  sha256={after}")
    log(f"{len(files)} files, {sum(map(len, files.values())):,} bytes")
    return sorted(files)


def check(root: Path = bs.REPO_ROOT) -> list[str]:
    """Differences between a fresh build and the files below `root`."""
    with tempfile.TemporaryDirectory() as tmp:
        names = build(Path(tmp), log=lambda *_: None)
        diffs = [
            f"{'differs' if (root / n).exists() else 'missing'}: {n}"
            for n in names
            if not (root / n).exists() or (root / n).read_bytes() != (Path(tmp) / n).read_bytes()
        ]
    extra = {p.relative_to(root) for p in (root / MSIX_DIR).glob("*.png")} - set(names)
    return diffs + [f"unexpected: {n}" for n in sorted(extra)]


# --------------------------------------------------------------------------- review sheet


def review_sheet(files: dict[Path, bytes]) -> bytes:
    """Icons on the Windows 11 dark and light taskbar colours and on an accent-coloured tile."""
    ico = Image.open(io.BytesIO(files[ICON_DIR / "tray.ico"]))
    tray = {n: ico.ico.getimage((n, n)).convert("RGBA") for n in sorted(TRAY_ICO_SIZES)}

    def png(name):
        return Image.open(io.BytesIO(files[MSIX_DIR / f"{name}.png"])).convert("RGBA")

    W, zoom, half = 1660, 7, 560
    sheet = Image.new("RGBA", (W, 2 * half + 350), (255, 255, 255, 255))
    d = ImageDraw.Draw(sheet)
    font = ImageFont.load_default(size=14)

    def row(images, y, scale=1, x=20, gap=20, label=None, ink=None):
        for n, im in images:
            im = im.resize((im.width * scale, im.height * scale), Image.Resampling.NEAREST)
            sheet.alpha_composite(im, (x, y))
            if label:
                d.text((x, y + im.height + 4), label.format(n), fill=ink, font=font)
            x += im.width + gap

    themes = (
        ("dark taskbar #202020", (32, 32, 32, 255), (230, 230, 230, 255), "unplated"),
        ("light taskbar #F3F3F3", (243, 243, 243, 255), (30, 30, 30, 255), "lightunplated"),
    )
    for k, (title, bg, ink, form) in enumerate(themes):
        y = k * half
        d.rectangle([0, y, W, y + half - 1], fill=bg)
        d.text((20, y + 8), f"{title}   tray.ico, {zoom}x zoom", fill=ink, font=font)
        row([(n, tray[n]) for n in (16, 20, 24, 28, 32)], y + 30, zoom, label="{} px", ink=ink)
        d.text((1000, y + 8), "tray.ico, actual size", fill=ink, font=font)
        row([(n, im) for n, im in tray.items()], y + 30, x=1000, label="{}", ink=ink)
        d.text((20, y + 290), f"Square44x44Logo.targetsize-N_altform-{form}, {zoom}x zoom", fill=ink, font=font)
        msix = [(n, png(f"Square44x44Logo.targetsize-{n}_altform-{form}")) for n in TARGET_SIZES]
        row(msix[:5], y + 312, zoom, label="{} px", ink=ink)
        d.text((1000, y + 290), "actual size", fill=ink, font=font)
        row(msix[:8], y + 312, x=1000, label="{}", ink=ink)
        row(msix[8:13], y + 400, x=1000, label="{}", ink=ink)
        sheet.alpha_composite(msix[-1][1].resize((192, 192), Image.Resampling.LANCZOS), (1455, y + 312))

    y = 2 * half
    d.text((20, y + 8), "MSIX logos on tile colours (actual size): scale-100, then scale-200", fill=(0, 0, 0, 255), font=font)
    x = 20
    for s, names in ((100, LOGOS), (200, ("Square150x150Logo", "Wide310x150Logo"))):
        for i, name in enumerate(names):
            im = png(f"{name}.scale-{s}")
            # Windows default accent, dark grey, accent, light grey
            d.rectangle(
                [x, y + 32, x + im.width - 1, y + 31 + im.height],
                fill=((0, 120, 212, 255), (43, 43, 43, 255), (0, 120, 212, 255), (240, 240, 240, 255))[i],
            )
            sheet.alpha_composite(im, (x, y + 32))
            x += im.width + 12
    buf = io.BytesIO()
    sheet.convert("RGB").save(buf, format="PNG", compress_level=9)
    return buf.getvalue()


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--check", action="store_true", help="rebuild to a temp dir and compare with the files on disk")
    args = ap.parse_args(argv)
    try:
        if args.check:
            diffs = check()
            if diffs:
                print("REPRODUCIBILITY CHECK FAILED\n  " + "\n  ".join(diffs))
                return 1
            print("reproducibility check ok: regenerated icons are byte-identical")
            return 0
        build(bs.REPO_ROOT)
        return 0
    except (bs.SourceHashMismatch, bs.PipelineError) as e:
        print(f"ERROR: {e}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
