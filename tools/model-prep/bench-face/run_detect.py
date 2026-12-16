"""한 조합의 검출 결과(낮은 점수까지)와 시간, 메모리를 저장한다.

사용: python run_detect.py <모델> [--size N] [--grid N] [--overlap 0.2] [--threads 2]
시간은 리사이즈+추론+디코딩+NMS이고 파일 디코딩은 뺀다. 각 이미지를 한 번 돌리고, 시작 때 예열 1회를 한다.
"""
import argparse
import json
import os
import time

import numpy as np

from common import OUT, load, test_set
from detectors import Detector


def mb(key):
    return next(int(x.split()[1]) / 1024 for x in open("/proc/self/status") if x.startswith(key + ":"))


ap = argparse.ArgumentParser()
ap.add_argument("model")
ap.add_argument("--size", type=int, default=0)
ap.add_argument("--grid", type=int, default=0)
ap.add_argument("--overlap", type=float, default=0.2)
ap.add_argument("--threads", type=int, default=2)
a = ap.parse_args()
t = time.perf_counter()
det = Detector(a.model, a.threads)
load_s = time.perf_counter() - t
size = a.size or det.size
floor = 0.3 if a.model == "ultraface" else 0.05
res, times, first = {}, {}, True
la = os.getloadavg()
for f in test_set():
    im = load(f)
    im.load()
    if first:
        det.detect(im, size, a.grid, a.overlap, floor=floor)
        first = False
    t = time.perf_counter()
    d = det.detect(im, size, a.grid, a.overlap, floor=floor)
    times[f.stem] = time.perf_counter() - t
    res[f.stem] = np.round(d, 4).tolist()
small = [v for k, v in times.items() if not k.startswith("large")]
tag = f"{a.model}.s{size}.g{a.grid}" + (f".o{a.overlap}" if a.grid and a.overlap != 0.2 else "") + (f".t{a.threads}" if a.threads != 2 else "")
r = dict(tag=tag, model=a.model, size=size, grid=a.grid, overlap=a.overlap, threads=a.threads, load_s=load_s,
         median_s=float(np.median(small)), p95_s=float(np.percentile(small, 95)),
         large_s=float(np.median([v for k, v in times.items() if k.startswith("large")])),
         peak_rss_mb=mb("VmHWM"), loadavg=[la, os.getloadavg()], times=times, dets=res)
r["floor"] = floor
(OUT / "results").mkdir(parents=True, exist_ok=True)
(OUT / "results" / f"{tag}.json").write_text(json.dumps(r))
print(tag, {k: round(v, 3) for k, v in r.items() if isinstance(v, float)}, flush=True)
