"""DS-02 공통 설정: 경로, 테스트 세트, 전처리와 후처리."""
import os
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageOps

REPO = Path(__file__).resolve().parents[3]
IMAGES = REPO / "tests/fixtures/images"
# 실존 인물 사진이 든 결과물은 공개 저장소 밖에 둔다.
OUT = Path(os.environ.get("ANDOMI_BENCH_DIR", REPO.parent / "andomi-bench"))

MEAN_IN = [0.485, 0.456, 0.406]
STD_IN = [0.229, 0.224, 0.225]
MODELS = {
    "isnet": dict(file="isnet-general-use.onnx", size=1024, mean=[0.5] * 3, std=[1.0] * 3, logits=False),
    "birefnet-lite": dict(file="BiRefNet-general-bb_swin_v1_tiny-epoch_232.onnx", size=1024,
                          mean=MEAN_IN, std=STD_IN, logits=True),
    "u2netp": dict(file="u2netp.onnx", size=320, mean=MEAN_IN, std=STD_IN, logits=False),
}

# group에서 test에 넣는 번호. 나머지 group과 large는 int8 보정용이며 테스트와 겹치지 않는다.
GROUP_TEST = ("01", "03", "04", "06", "10", "11", "12", "15", "20")


def test_set():
    files = []
    for kind in ("portrait", "hair", "object", "logo"):
        files += [(kind, p) for p in sorted((IMAGES / kind).glob(f"{kind}_*"))]
    files += [("logo", IMAGES / "png" / n) for n in ("png_01_logo_rgba_transparent.png", "png_02_red_seal_rgba.png")]
    files += [("group", p) for p in sorted((IMAGES / "group").glob("group_*")) if p.name[6:8] in GROUP_TEST]
    return files


def calibration_set():
    files = [p for p in sorted((IMAGES / "group").glob("group_*")) if p.name[6:8] not in GROUP_TEST]
    return files + sorted((IMAGES / "large").glob("large_0*.jpg"))


def load_rgb(path):
    im = ImageOps.exif_transpose(Image.open(path))
    if im.mode in ("RGBA", "LA", "P"):
        im = im.convert("RGBA")
        bg = Image.new("RGBA", im.size, "white")
        im = Image.alpha_composite(bg, im)
    return im.convert("RGB")


def preprocess(im, cfg):
    x = np.asarray(im.resize((cfg["size"],) * 2, Image.BILINEAR), dtype=np.float32) / 255.0
    x = (x - np.float32(cfg["mean"])) / np.float32(cfg["std"])
    return x.transpose(2, 0, 1)[None]


def postprocess(y, cfg):
    """모델 해상도의 0~1 마스크. IS-Net과 U2-Net은 원 저장소처럼 min-max 정규화한다."""
    y = y.squeeze().astype(np.float32)
    if cfg["logits"]:
        return 1 / (1 + np.exp(-np.clip(y, -50, 50)))
    return (y - y.min()) / max(float(y.max() - y.min()), 1e-6)


if __name__ == "__main__":  # 전처리 결과를 캐시한다: python common.py <모델>
    cache = OUT / "inputs" / sys.argv[1]
    cache.mkdir(parents=True, exist_ok=True)
    for _, p in test_set():
        if not (cache / f"{p.stem}.npy").exists():
            np.save(cache / f"{p.stem}.npy", preprocess(load_rgb(p), MODELS[sys.argv[1]]))
