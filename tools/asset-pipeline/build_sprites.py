"""Andomi character asset pipeline v1 (architecture.md §6.2, task DS-A1).

BUILD TOOL ONLY. Uses PyMuPDF (AGPL-3.0); it must never be imported from apps/ or shipped.
Only the generated PNG/JSON files go into the app.

Usage (from tools/asset-pipeline):
    uv run python build_sprites.py            # build into apps/desktop/src/assets/sprites + contact sheet
    uv run python build_sprites.py --check    # rebuild into a temp dir and byte-compare with committed output

The source .ai is read once into memory (never opened for writing); its sha256 must match
assets/poses.yaml `sourceSha256`, and it is re-hashed after the build to prove it is unchanged.
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import io
import json
import math
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path

import numpy as np
import oxipng
import pymupdf
import yaml
from PIL import Image, ImageDraw, ImageFont
from scipy import ndimage as ndi

PIPELINE_VERSION = "1.1.0"  # 1.1.0: manual anchors ([x, y] pt) are honoured
SCHEMA_VERSION = 1

REPO_ROOT = Path(__file__).resolve().parents[2]
DEFAULT_POSES = REPO_ROOT / "assets" / "poses.yaml"
DEFAULT_OUT = REPO_ROOT / "apps" / "desktop" / "src" / "assets" / "sprites"
DEFAULT_SHEET = REPO_ROOT / "assets" / "review" / "contact-sheet.png"


class SourceHashMismatch(RuntimeError):
    pass


class PipelineError(RuntimeError):
    pass


# --------------------------------------------------------------------------- source


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    return sha256_bytes(path.read_bytes())


def load_source(path: Path, expected_sha256: str) -> bytes:
    """Read the source read-only into memory and verify its sha256 (step 1)."""
    with open(path, "rb") as fh:  # read-only; PyMuPDF only ever sees the in-memory copy
        data = fh.read()
    actual = sha256_bytes(data)
    if actual != expected_sha256.lower():
        raise SourceHashMismatch(
            f"source sha256 mismatch for {path}: expected {expected_sha256}, got {actual}. "
            "The original artwork changed; review it and update poses.yaml sourceSha256 deliberately."
        )
    return data


# --------------------------------------------------------------------------- rendering


class Renderer:
    def __init__(self, data: bytes, page: int):
        self.doc = pymupdf.open(stream=data, filetype="pdf")
        self.page_no = page
        self.layer_names = {c["text"]: c["number"] for c in self.doc.layer_ui_configs()}
        self._active: tuple[str, ...] | None = None

    def set_layers(self, layers: list[str]) -> None:
        key = tuple(sorted(layers))
        if key == self._active:
            return
        unknown = set(layers) - set(self.layer_names)
        if unknown:
            raise PipelineError(f"unknown layers {sorted(unknown)}; available {sorted(self.layer_names)}")
        for name, num in sorted(self.layer_names.items()):
            # action 0 = set ON, 2 = set OFF (in-memory optional content config only)
            self.doc.set_layer_ui_config(num, action=0 if name in layers else 2)
        self._active = key

    def render_rgba(self, layers: list[str], zoom: float, clip: tuple[float, float, float, float] | None = None):
        """Return (premultiplied RGBA uint8 array, pixel origin (x, y))."""
        self.set_layers(layers)
        page = self.doc[self.page_no]
        kwargs = {"matrix": pymupdf.Matrix(zoom, zoom), "alpha": True}
        if clip is not None:
            kwargs["clip"] = pymupdf.Rect(*clip)
        pix = page.get_pixmap(**kwargs)
        arr = np.frombuffer(pix.samples, dtype=np.uint8).reshape(pix.h, pix.w, 4).copy()
        return arr, (pix.x, pix.y)


def unpremultiply(rgba: np.ndarray) -> np.ndarray:
    """MuPDF pixmaps are premultiplied; PNG needs straight alpha (step 4, premultiply check)."""
    a = rgba[..., 3].astype(np.uint32)
    rgb = rgba[..., :3].astype(np.uint32)
    if np.any(rgb > a[..., None]):
        raise PipelineError("premultiplied invariant violated (rgb > alpha); renderer output unexpected")
    out = np.zeros_like(rgba)
    nz = a > 0
    out[..., :3][nz] = np.minimum(255, (rgb[nz] * 255 + a[nz][:, None] // 2) // a[nz][:, None])
    out[..., 3] = rgba[..., 3]
    return out


# --------------------------------------------------------------------------- components


@dataclass
class Analysis:
    zoom: float
    labels: np.ndarray  # int32 label map of dilated coverage, 0 = background
    boxes_pt: dict[int, tuple[float, float, float, float]]  # tight (undilated) bbox per label
    areas: dict[int, int]


def analyse(renderer: Renderer, layers: list[str], zoom: float, merge_px: int) -> Analysis:
    rgba, _ = renderer.render_rgba(layers, zoom)
    cover = rgba[..., 3] > 0
    merged = ndi.binary_dilation(cover, iterations=merge_px) if merge_px else cover
    labels, n = ndi.label(merged, structure=np.ones((3, 3), dtype=bool))
    labels = labels.astype(np.int32)
    boxes: dict[int, tuple[float, float, float, float]] = {}
    areas: dict[int, int] = {}
    for idx, sl in enumerate(ndi.find_objects(labels), start=1):
        if sl is None:
            continue
        sub = cover[sl] & (labels[sl] == idx)
        if not sub.any():
            continue
        ys, xs = np.nonzero(sub)
        y0, x0 = sl[0].start + ys.min(), sl[1].start + xs.min()
        y1, x1 = sl[0].start + ys.max() + 1, sl[1].start + xs.max() + 1
        boxes[idx] = (x0 / zoom, y0 / zoom, x1 / zoom, y1 / zoom)
        areas[idx] = int(sub.sum())
    return Analysis(zoom, labels, boxes, areas)


def _centre(b):
    return ((b[0] + b[2]) / 2, (b[1] + b[3]) / 2)


def _inside(p, r):
    return r[0] <= p[0] <= r[2] and r[1] <= p[1] <= r[3]


def select_components(pose: dict, an: Analysis, min_area: int) -> set[int]:
    clip = pose["clip"]
    if "bbox" in clip:
        sel = {i for i, b in an.boxes_pt.items() if _inside(_centre(b), clip["bbox"])}
    elif "auto" in clip:
        region, n = clip["auto"]["region"], clip["auto"]["component"]
        big = sorted(
            (i for i, b in an.boxes_pt.items() if an.areas[i] >= min_area and _inside(_centre(b), region)),
            key=lambda i: (an.boxes_pt[i][0], an.boxes_pt[i][1]),
        )
        if n >= len(big):
            raise PipelineError(f"{pose['id']}: component {n} requested, only {len(big)} found in region")
        sel = {big[n]}
    else:
        raise PipelineError(f"{pose['id']}: clip needs bbox or auto")
    for ex in pose.get("excludeComponents", []) or []:
        px, py = ex["at"]

        def dist(i):
            b = an.boxes_pt[i]
            dx = max(b[0] - px, 0, px - b[2])
            dy = max(b[1] - py, 0, py - b[3])
            return (dx * dx + dy * dy, i)

        victim = min(sel, key=dist)
        sel.discard(victim)
    if not sel:
        raise PipelineError(f"{pose['id']}: no components selected")
    return sel


# --------------------------------------------------------------------------- per-sprite processing


def render_selection(renderer: Renderer, layers, an: Analysis, sel: set[int], zoom: float):
    """Render the selected components at `zoom`, masking out every non-selected component.

    Returns (premultiplied RGBA, pixel origin (x, y) of the array on the zoomed page).
    """
    x0 = min(an.boxes_pt[i][0] for i in sel)
    y0 = min(an.boxes_pt[i][1] for i in sel)
    x1 = max(an.boxes_pt[i][2] for i in sel)
    y1 = max(an.boxes_pt[i][3] for i in sel)
    m = 2.0  # pt margin; trimmed afterwards
    rgba, (ox, oy) = renderer.render_rgba(layers, zoom, (x0 - m, y0 - m, x1 + m, y1 + m))
    h, w = rgba.shape[:2]
    # map output pixel centres to analysis-label pixels
    ax = np.floor((ox + np.arange(w) + 0.5) / zoom * an.zoom).astype(np.int64)
    ay = np.floor((oy + np.arange(h) + 0.5) / zoom * an.zoom).astype(np.int64)
    ax = np.clip(ax, 0, an.labels.shape[1] - 1)
    ay = np.clip(ay, 0, an.labels.shape[0] - 1)
    lab = an.labels[np.ix_(ay, ax)]
    foreign = (lab != 0) & ~np.isin(lab, list(sel))
    rgba[foreign] = 0
    return rgba, (ox, oy)


def trim_and_pad(rgba: np.ndarray, pad: int) -> tuple[np.ndarray, tuple[int, int]]:
    """Returns (trimmed + padded array, offset (x, y) of its top-left corner in the input array)."""
    a = rgba[..., 3]
    ys, xs = np.nonzero(a)
    if len(ys) == 0:
        raise PipelineError("empty sprite after masking")
    crop = rgba[ys.min() : ys.max() + 1, xs.min() : xs.max() + 1]
    return np.pad(crop, ((pad, pad), (pad, pad), (0, 0))), (int(xs.min()) - pad, int(ys.min()) - pad)


def anchor_of(rgba: np.ndarray) -> tuple[float, int]:
    """Centre of the bottom-most non-transparent row (step 5). Returns (x, y) in px of the sprite."""
    a = rgba[..., 3]
    rows = np.nonzero(a.any(axis=1))[0]
    y = int(rows.max())
    xs = np.nonzero(a[y])[0]
    return (float(round((int(xs.min()) + int(xs.max()) + 1) / 2, 1)), y + 1)


def manual_anchor(pose: dict) -> tuple[float, float] | None:
    """The pose's `anchor`: None for "auto" (or absent), else the validated [x, y] in pt."""
    a = pose.get("anchor", "auto")
    if a == "auto":
        return None
    if (
        isinstance(a, list)
        and len(a) == 2
        and all(isinstance(v, (int, float)) and not isinstance(v, bool) for v in a)
    ):
        return (float(a[0]), float(a[1]))
    raise PipelineError(f"{pose['id']}: anchor must be 'auto' or [x, y] in pt, got {a!r}")


def anchor_from_pt(
    pid: str, pt: tuple[float, float], zoom: float, origin: tuple[int, int], shape: tuple[int, ...]
) -> tuple[float, int]:
    """Page point -> sprite px, same precision as anchor_of.

    x to 0.1 px; y is the lower edge of the pixel row containing the point (ceil), because the
    auto rule also counts a partially covered bottom row as a full one.
    """
    x, y = round(float(pt[0] * zoom - origin[0]), 1), math.ceil(pt[1] * zoom - origin[1])
    if not (0 <= x <= shape[1] and 0 <= y <= shape[0]):
        raise PipelineError(f"{pid}: anchor {list(pt)} pt lies outside the sprite")
    return (x, y)


def png_bytes(rgba: np.ndarray) -> bytes:
    buf = io.BytesIO()
    Image.fromarray(rgba, "RGBA").save(buf, format="PNG", compress_level=9)
    # lossless, deterministic recompression (doc: oxipng, tool-only)
    return oxipng.optimize_from_memory(buf.getvalue(), level=2, strip=oxipng.StripChunks.safe())


def _uleb128(n: int) -> bytes:
    out = bytearray()
    while True:
        b = n & 0x7F
        n >>= 7
        if n:
            out.append(b | 0x80)
        else:
            out.append(b)
            return bytes(out)


def hit_mask(rgba_1x: np.ndarray, threshold: int, down: int) -> dict:
    """alpha>threshold bitmask at 1/down of the 1x sprite, a cell is opaque if any source pixel is (step 6).

    Encoding: row-major run lengths, alternating transparent/opaque, starting with transparent
    (first run may be 0), each run as unsigned LEB128, then base64.
    """
    opaque = rgba_1x[..., 3] > threshold
    h, w = opaque.shape
    H, W = -(-h // down), -(-w // down)
    padded = np.zeros((H * down, W * down), dtype=bool)
    padded[:h, :w] = opaque
    cells = padded.reshape(H, down, W, down).any(axis=(1, 3)).ravel()
    runs = []
    cur, n = False, 0
    for v in cells.tolist():
        if v == cur:
            n += 1
        else:
            runs.append(n)
            cur, n = v, 1
    runs.append(n)
    data = b"".join(_uleb128(r) for r in runs)
    return {"width": W, "height": H, "opaqueCells": int(cells.sum()), "data": base64.b64encode(data).decode("ascii")}


def decode_hit_mask(mask: dict) -> np.ndarray:
    raw = base64.b64decode(mask["data"])
    runs, n, shift = [], 0, 0
    for b in raw:
        n |= (b & 0x7F) << shift
        if b & 0x80:
            shift += 7
        else:
            runs.append(n)
            n, shift = 0, 0
    cells, v = [], False
    for r in runs:
        cells.extend([v] * r)
        v = not v
    return np.array(cells, dtype=bool).reshape(mask["height"], mask["width"])


def scale_tag(s: float) -> str:
    return f"{s:g}x"


# --------------------------------------------------------------------------- build


def build(poses_path: Path, out_dir: Path, sheet_path: Path | None, log=print) -> dict:
    cfg = yaml.safe_load(poses_path.read_text(encoding="utf-8"))
    src_rel = cfg["source"]
    src_path = (REPO_ROOT / src_rel) if not Path(src_rel).is_absolute() else Path(src_rel)
    expected = cfg["sourceSha256"]
    data = load_source(src_path, expected)
    log(f"source ok  {src_rel}  sha256={expected}")

    r = cfg["render"]
    scales = [float(s) for s in r["scales"]]
    hm = cfg["hitMask"]
    renderer = Renderer(data, cfg.get("page", 0))

    analyses: dict[tuple, Analysis] = {}
    pt_scale: dict[str, float] = {}  # logical px per pt at 1x
    files: dict[str, bytes] = {}
    entries = []

    poses = cfg["poses"]
    ids = [p["id"] for p in poses]
    if len(set(ids)) != len(ids):
        raise PipelineError("duplicate pose ids")

    for pose in poses:
        pid, layers = pose["id"], list(pose["layers"])
        key = tuple(sorted(layers))
        if key not in analyses:
            analyses[key] = analyse(renderer, layers, r["analysisZoom"], r["componentMergePx"])
        an = analyses[key]
        sel = select_components(pose, an, r["minComponentArea"])
        h_pt = max(an.boxes_pt[i][3] for i in sel) - min(an.boxes_pt[i][1] for i in sel)
        if "targetHeight" in pose:
            pt_scale[pid] = pose["targetHeight"] / h_pt
        elif "matchScale" in pose:
            if pose["matchScale"] not in pt_scale:
                raise PipelineError(f"{pid}: matchScale {pose['matchScale']} must be defined earlier")
            pt_scale[pid] = pt_scale[pose["matchScale"]]
        else:
            raise PipelineError(f"{pid}: needs targetHeight or matchScale")

        manual = manual_anchor(pose)
        straight: dict[float, np.ndarray] = {}
        anchors: dict[float, tuple[float, int]] = {}
        for s in scales:
            zoom = pt_scale[pid] * s
            rgba, (ox, oy) = render_selection(renderer, layers, an, sel, zoom)
            arr, (dx, dy) = trim_and_pad(rgba, round(r["padding"] * s))
            straight[s] = unpremultiply(arr)
            anchors[s] = (
                anchor_of(straight[s])
                if manual is None
                else anchor_from_pt(pid, manual, zoom, (ox + dx, oy + dy), arr.shape)
            )

        variants = [(pid, None, straight, anchors)]
        if pose.get("flip"):
            mirrored = {s: np.ascontiguousarray(a[:, ::-1]) for s, a in straight.items()}
            m_anchors = {
                s: anchor_of(a) if manual is None else (round(a.shape[1] - anchors[s][0], 1), anchors[s][1])
                for s, a in mirrored.items()
            }
            variants.append((f"{pid}-flipR", pid, mirrored, m_anchors))

        for vid, flip_of, imgs, anch in variants:
            images = []
            for s in scales:
                arr = imgs[s]
                b = png_bytes(arr)
                name = f"{vid}@{scale_tag(s)}.png"
                files[name] = b
                ax, ay = anch[s]
                images.append(
                    {
                        "scale": s,
                        "file": name,
                        "width": int(arr.shape[1]),
                        "height": int(arr.shape[0]),
                        "anchor": {"x": ax, "y": ay},
                        "sha256": sha256_bytes(b),
                    }
                )
            one = imgs[1.0]
            entries.append(
                {
                    "id": vid,
                    "flipOf": flip_of,
                    "layers": layers,
                    "style": pose.get("style"),
                    "use": pose.get("use"),
                    "pxPerPt": round(pt_scale[pid], 6),
                    "size": {"width": int(one.shape[1]), "height": int(one.shape[0])},
                    "anchor": dict(zip(("x", "y"), anch[1.0])),
                    "frames": [
                        {
                            "images": images,
                            "hitMask": hit_mask(one, hm["alphaThreshold"], hm["downsample"]),
                        }
                    ],
                }
            )
            log(f"pose {vid:<20} 1x {one.shape[1]}x{one.shape[0]}  anchor={anch[1.0]}")

    manifest = {
        "schemaVersion": SCHEMA_VERSION,
        "pipelineVersion": PIPELINE_VERSION,
        "source": {"path": src_rel, "sha256": expected},
        "renderer": {"pymupdf": pymupdf.__version__, "mupdf": pymupdf.mupdf_version},
        "scales": scales,
        "padding": r["padding"],
        "anchorRule": "px from sprite top-left; centre of bottom-most non-transparent row unless poses.yaml sets the anchor in pt",
        "hitMask": {
            "alphaThreshold": hm["alphaThreshold"],
            "downsample": hm["downsample"],
            "basis": "1x sprite; cell opaque if any covered pixel has alpha > threshold",
            "encoding": "row-major run lengths, alternating transparent/opaque starting with transparent, unsigned LEB128, base64",
        },
        "poses": entries,
    }

    out_dir.mkdir(parents=True, exist_ok=True)
    expected_names = set(files) | {"sprites.json"}
    for stale in sorted(out_dir.glob("*.png")):
        if stale.name not in expected_names:
            stale.unlink()
    for name, b in sorted(files.items()):
        (out_dir / name).write_bytes(b)
    (out_dir / "sprites.json").write_text(
        json.dumps(manifest, ensure_ascii=False, indent=2, sort_keys=False) + "\n", encoding="utf-8", newline="\n"
    )
    if sheet_path is not None:
        sheet_path.parent.mkdir(parents=True, exist_ok=True)
        sheet_path.write_bytes(contact_sheet(out_dir, manifest))

    after = sha256_file(src_path)
    if after != expected:
        raise SourceHashMismatch(f"source changed during build: {after}")
    log(f"source unchanged after build  sha256={after}")
    log(f"{len(entries)} poses, {len(files)} png -> {out_dir}")
    return manifest


# --------------------------------------------------------------------------- contact sheet


def contact_sheet(sprite_dir: Path, manifest: dict, cols: int = 4, scale: float = 2.0) -> bytes:
    poses = manifest["poses"]
    imgs = []
    for p in poses:
        im = next(i for i in p["frames"][0]["images"] if i["scale"] == scale)
        imgs.append((p, im, Image.open(sprite_dir / im["file"]).convert("RGBA")))
    cell_w = max(i[2].width for i in imgs) + 24
    cell_h = max(i[2].height for i in imgs) + 56
    rows = -(-len(imgs) // cols)
    W, H = cols * cell_w, rows * cell_h + 40
    # checkerboard
    yy, xx = np.mgrid[0:H, 0:W]
    cb = ((yy // 12 + xx // 12) % 2).astype(bool)
    base = np.where(cb[..., None], np.array([204, 204, 204, 255], np.uint8), np.array([250, 250, 250, 255], np.uint8))
    sheet = Image.fromarray(base.astype(np.uint8), "RGBA")
    d = ImageDraw.Draw(sheet)
    title = ImageFont.load_default(size=16)
    font = ImageFont.load_default(size=13)
    d.rectangle([0, 0, W, 32], fill=(40, 40, 60, 255))
    d.text(
        (10, 8),
        f"andomi sprites @{scale:g}x  pipeline {manifest['pipelineVersion']}  src {manifest['source']['sha256'][:12]}  "
        f"red + = anchor",
        fill=(255, 255, 255, 255),
        font=title,
    )
    for k, (p, im, img) in enumerate(imgs):
        cx, cy = (k % cols) * cell_w, 40 + (k // cols) * cell_h
        d.rectangle([cx, cy, cx + cell_w - 1, cy + cell_h - 1], outline=(120, 120, 140, 255))
        ox = cx + (cell_w - img.width) // 2
        oy = cy + 8 + (cell_h - 56 - img.height)  # bottom-align so anchors line up per row
        sheet.alpha_composite(img, (ox, oy))
        d.rectangle([ox, oy, ox + img.width - 1, oy + img.height - 1], outline=(0, 120, 255, 255))
        axp, ayp = ox + im["anchor"]["x"], oy + im["anchor"]["y"]
        d.line([axp - 6, ayp, axp + 6, ayp], fill=(230, 0, 0, 255), width=2)
        d.line([axp, ayp - 6, axp, ayp + 6], fill=(230, 0, 0, 255), width=2)
        d.text((cx + 8, cy + cell_h - 44), p["id"], fill=(0, 0, 0, 255), font=title)
        d.text(
            (cx + 8, cy + cell_h - 22),
            f"1x {p['size']['width']}x{p['size']['height']}  {'+'.join(p['layers'])}",
            fill=(60, 60, 60, 255),
            font=font,
        )
    buf = io.BytesIO()
    sheet.convert("RGB").save(buf, format="PNG", compress_level=9)
    return buf.getvalue()


# --------------------------------------------------------------------------- check mode


def compare_dirs(a: Path, b: Path) -> list[str]:
    diffs = []
    names = sorted({p.name for p in a.iterdir()} | {p.name for p in b.iterdir()})
    for n in names:
        pa, pb = a / n, b / n
        if not pa.exists() or not pb.exists():
            diffs.append(f"missing: {n}")
        elif pa.read_bytes() != pb.read_bytes():
            diffs.append(f"differs: {n}")
    return diffs


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--poses", type=Path, default=DEFAULT_POSES)
    ap.add_argument("--out", type=Path, default=DEFAULT_OUT)
    ap.add_argument("--sheet", type=Path, default=DEFAULT_SHEET)
    ap.add_argument("--check", action="store_true", help="rebuild to a temp dir and compare with --out / --sheet")
    args = ap.parse_args(argv)
    try:
        if args.check:
            with tempfile.TemporaryDirectory() as tmp:
                t = Path(tmp)
                build(args.poses, t / "sprites", t / "contact-sheet.png", log=lambda *_: None)
                diffs = compare_dirs(t / "sprites", args.out)
                if (t / "contact-sheet.png").read_bytes() != args.sheet.read_bytes():
                    diffs.append("differs: contact-sheet.png")
            if diffs:
                print("REPRODUCIBILITY CHECK FAILED\n  " + "\n  ".join(diffs))
                return 1
            print("reproducibility check ok: regenerated output is byte-identical")
            return 0
        build(args.poses, args.out, args.sheet)
        return 0
    except (SourceHashMismatch, PipelineError) as e:
        print(f"ERROR: {e}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
