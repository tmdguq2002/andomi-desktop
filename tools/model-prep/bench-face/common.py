"""DS-10 공통: 경로, 테스트 세트, 이미지 읽기."""
import os
from pathlib import Path

from PIL import Image, ImageOps

REPO = Path(__file__).resolve().parents[3]
IMAGES = REPO / "tests/fixtures/images"
FACE = REPO / "models/face"
# 실존 인물이 보이는 결과물은 공개 저장소 밖에만 둔다.
OUT = Path(os.environ.get("ANDOMI_BENCH_DIR", REPO.parent / "andomi-bench")) / "face"


def test_set():
    files = []
    for kind in ("group", "portrait", "large", "hair", "object", "logo"):
        files += sorted((IMAGES / kind).glob(f"{kind}_*"))
    return [f for f in files if "large_9" not in f.name]  # 크기 초과 시험용 합성 파일 제외


def find(stem):
    return next(f for f in test_set() if f.stem.startswith(stem))


def load(path):
    return ImageOps.exif_transpose(Image.open(path)).convert("RGB")
