"""DS-03 reference. Linux only. Generate to a new directory, compare against tracked masks."""
import argparse
import hashlib
from pathlib import Path
import resource

from common import IMAGES, MODELS, REPO, load_rgb, postprocess, preprocess
from paths import target
import numpy as np
from PIL import Image, ImageOps

MODEL_HASH = "867456a3a84d3984b723ef97fb521d4343d9c31caeaabd7ec94d08da73817c8b"
GOLDEN = REPO / "tests/fixtures/isnet-fp16"
SOURCES = (
    "logo/logo_01_fictional_on_white.png",
    "logo/logo_02_fictional_on_white_lowq.jpg",
    "logo/logo_03_fictional_on_dark.png",
    "logo/logo_04_red_seal_on_white.png",
    "png/png_02_red_seal_rgba.png",
)


def box(x, r):
    """Separable mean over clipped square windows."""
    for axis in (1, 0):
        n = x.shape[axis]
        lo = np.maximum(0, np.arange(n) - r)
        hi = np.minimum(n, np.arange(n) + r + 1)
        pad = [(0, 0), (0, 0)]
        pad[axis] = (1, 0)
        sums = np.pad(x.cumsum(axis, dtype=np.float64), pad)
        x = (sums.take(hi, axis) - sums.take(lo, axis)) / (hi - lo).reshape(
            (-1, 1) if axis == 0 else (1, -1)
        )
    return x


def refine(rgb, alpha, mask, edge=1):
    if edge not in range(4):
        raise ValueError("invalid edge")
    p = np.asarray(mask.resize(rgb.size, Image.Resampling.BILINEAR), dtype=np.float64) / 255
    if edge:
        i = np.asarray(rgb, dtype=np.float64) @ [0.299, 0.587, 0.114] / 255
        mu, mp = box(i, edge), box(p, edge)
        var = np.maximum(0, box(i * i, edge) - mu * mu)
        a = (box(i * p, edge) - mu * mp) / (var + 0.001)
        b = mp - a * mu
        p = np.clip(box(a, edge) * i + box(b, edge), 0, 1)
    return np.rint(p * alpha).astype(np.uint8)


def predict():
    import onnxruntime as ort

    path = target("isnet", "fp16")
    with path.open("rb") as f:
        if hashlib.file_digest(f, "sha256").hexdigest() != MODEL_HASH:
            raise ValueError("unexpected model hash")
    so = ort.SessionOptions()
    so.enable_cpu_mem_arena = False
    so.intra_op_num_threads = 2
    so.log_severity_level = 3
    session = ort.InferenceSession(str(path), so, providers=["CPUExecutionProvider"])
    src, out = session.get_inputs()[0], session.get_outputs()[0]
    print(src.name, src.type, src.shape, out.name, out.type, out.shape, flush=True)
    cfg = MODELS["isnet"]
    for name in SOURCES:
        path = IMAGES / name
        rgb = load_rgb(path)
        with Image.open(path) as im:
            alpha = np.asarray(ImageOps.exif_transpose(im).convert("RGBA").getchannel("A"))
        y = session.run([out.name], {src.name: preprocess(rgb, cfg)})[0]
        if y.squeeze().shape != (1024, 1024) or not np.isfinite(y).all():
            raise ValueError("invalid mask")
        mask = Image.fromarray(np.rint(255 * postprocess(y, cfg)).astype(np.uint8))
        yield path.stem, refine(rgb, alpha, mask)


def read(folder, stem):
    with Image.open(folder / f"{stem}.png") as im:
        if im.mode not in ("L", "RGBA") or im.format != "PNG":
            raise ValueError("provide 8-bit grayscale masks or RGBA PNG")
        return np.asarray(im.getchannel("A") if im.mode == "RGBA" else im)


def compare(stem, candidate):
    expected = read(GOLDEN, stem)
    if candidate.shape != expected.shape:
        raise ValueError(f"{stem}: size mismatch")
    a, b = expected >= 128, candidate >= 128
    union = np.count_nonzero(a | b)
    iou = np.count_nonzero(a & b) / union if union else 0
    mae = np.abs(candidate.astype(np.int16) - expected).mean()
    print(f"{stem}: IoU={iou:.6f} MAE={mae:.4f}", flush=True)
    return iou >= 0.98


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--generate", type=Path, help="new output directory")
    group.add_argument("--compare", type=Path, help="compare without model inference")
    args = parser.parse_args()
    soft, hard = resource.getrlimit(resource.RLIMIT_AS)
    limit = 3 * 1024**3
    resource.setrlimit(resource.RLIMIT_AS, (min(soft, limit) if soft >= 0 else limit, hard))
    if args.generate:
        args.generate.mkdir(exist_ok=False)
    samples = ((Path(name).stem, read(args.compare, Path(name).stem))
               for name in SOURCES) if args.compare else predict()
    passed = True
    for stem, mask in samples:
        if args.generate:
            area = np.count_nonzero(mask >= 128)
            if not 0 < area < mask.size:
                raise ValueError(f"{stem}: degenerate mask")
            Image.fromarray(mask).save(args.generate / f"{stem}.png")
            print(stem, area, flush=True)
        else:
            passed &= compare(stem, mask)
    print("peak RSS KiB", resource.getrusage(resource.RUSAGE_SELF).ru_maxrss)
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
