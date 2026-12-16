"""labels.json과 비교한다. 사용: python evaluate.py <임계값,...> [태그 일부...]

맞음: 정답 상자와 IoU 0.3 이상(점수 높은 순 1:1). 애매한 얼굴(ignore)에 걸친 검출은 정답도 오답도 아니다.
크기 구간: 얼굴 높이 / 사진 긴 변. 작음 4% 미만, 중간 4~10%, 큼 10% 이상.
"""
import json
import sys
from pathlib import Path

import numpy as np

from common import OUT
from detectors import iou_matrix

LAB = json.loads(Path(__file__).with_name("labels.json").read_text())
BINS = ("작음", "중간", "큼")


def bin_of(box, size):
    r = (box[3] - box[1]) / max(size)
    return 0 if r < 0.04 else 1 if r < 0.10 else 2


def match(dets, lab, thr, iou=0.3):
    """반환: 얼굴별 맞음 여부, 오검출 상자 목록."""
    d = np.array(dets, float).reshape(-1, 5)
    d = d[d[:, 4] >= thr]
    G = np.array([f["box"] for f in lab["faces"]], float).reshape(-1, 4)
    I = np.array(lab["ignore"], float).reshape(-1, 4)
    hit, fp = [False] * len(G), []
    m = iou_matrix(d, G)[0] if len(G) else np.zeros((len(d), 0))
    for k in range(len(d)):
        c = [(m[k, j], j) for j in range(len(G)) if not hit[j] and m[k, j] >= iou]
        if c:
            hit[max(c)[1]] = True
            continue
        if len(I):
            lt, rb = np.maximum(d[k, :2], I[:, :2]), np.minimum(d[k, 2:4], I[:, 2:])
            inside = np.prod(np.clip(rb - lt, 0, None), 1) / np.prod(d[k, 2:4] - d[k, :2])
            if inside.max() >= 0.5 or iou_matrix(d[k:k + 1], I)[0].max() >= iou:
                continue
        fp.append(d[k].tolist())
    return hit, fp


def score(dets, thr, iou=0.3):
    n, h, fps, fp_img = np.zeros(3, int), np.zeros(3, int), np.zeros(3, int), 0
    for k, lab in LAB.items():
        hit, fp = match(dets[k], lab, thr, iou)
        for f, x in zip(lab["faces"], hit):
            b = bin_of(f["box"], lab["size"])
            n[b] += 1
            h[b] += x
        for x in fp:
            fps[bin_of(x, lab["size"])] += 1
        fp_img += bool(fp)
    return n, h, fps, fp_img


if __name__ == "__main__":
    thrs = [float(x) for x in sys.argv[1].split(",")]
    print("| 조합 | 임계값 | 재현율 | 작음 | 중간 | 큼 | 정밀도 | 정밀도 작음/중간/큼 | 오검출 | 오검출 사진 | 재현율(IoU 0.5) |")
    print("|" + "---|" * 11)
    for f in sorted((OUT / "results").glob("*.json")):
        if len(sys.argv) > 2 and not any(a in f.stem for a in sys.argv[2:]):
            continue
        r = json.loads(f.read_text())
        for t in thrs:
            if t < r.get("floor", 0.05):
                raise ValueError(f"{f.stem}: threshold below saved score floor")
            n, h, fp, fi = score(r["dets"], t)
            h5 = score(r["dets"], t, 0.5)[1]
            pr = [f"{a / (a + b):.2f}" if a + b else "-" for a, b in zip(h, fp)]
            print(f"| {f.stem} | {t} | {h.sum() / n.sum():.3f} ({h.sum()}/{n.sum()}) | " + " | ".join(f"{a}/{b}" for a, b in zip(h, n))
                  + f" | {h.sum() / max(1, h.sum() + fp.sum()):.3f} | {' / '.join(pr)} | {fp.sum()} | {fi} | {h5.sum() / n.sum():.3f} |")
