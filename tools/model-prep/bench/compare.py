"""변형 마스크를 같은 모델의 fp32 마스크와 비교한다(정답 대비 정확도가 아니다)."""
from collections import defaultdict

import numpy as np
from PIL import Image

from common import MODELS, OUT, test_set


def load(tag, p):
    f = OUT / "masks" / tag / f"{p.stem}.png"
    return np.asarray(Image.open(f), dtype=np.float32) / 255 if f.exists() else None


print("| 모델·변형 | n | MAE 평균 | MAE 최대 | IoU@0.5 중앙값 | IoU 최소(이미지) | IoU<0.98 |")
print("|---|---|---|---|---|---|---|")
for m in MODELS:
    for v in ("trim", "fp16", "int8-static", "int8-dynamic"):
        rows = []
        for kind, p in test_set():
            a, b = load(f"{m}.fp32", p), load(f"{m}.{v}", p)
            if a is None or b is None:
                continue
            A, B = a > .5, b > .5
            iou = (A & B).sum() / (A | B).sum() if (A | B).any() else 1.0
            rows.append((kind, p.stem, float(abs(a - b).mean()), float(iou)))
        if not rows:
            continue
        mae, iou = np.array([r[2] for r in rows]), np.array([r[3] for r in rows])
        w = rows[int(iou.argmin())]
        print(f"| {m} {v} | {len(rows)} | {mae.mean():.4f} | {mae.max():.4f} | {np.median(iou):.4f} "
              f"| {iou.min():.3f} ({w[1]}) | {(iou < .98).sum()} |")
        by = defaultdict(list)
        for r in rows:
            by[r[0]].append(r[2])
        print("  유형별 MAE:", {k: round(float(np.mean(x)), 4) for k, x in by.items()})
