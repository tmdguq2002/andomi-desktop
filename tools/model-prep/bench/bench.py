"""한 조합(모델, 변형, 스레드, 아레나)을 새 프로세스에서 측정하고 JSON과 마스크를 남긴다.

사용: python bench.py <모델> <변형> [--threads N] [--arena] [--limit N] [--save-masks]
--threads 0은 ONNX Runtime 기본값(물리 코어 수)이다.
"""
import argparse
import json
import os
import subprocess
import sys
import time
from pathlib import Path

import numpy as np
import onnxruntime as ort
from PIL import Image

from common import MODELS, OUT, postprocess, test_set
from paths import target


def status_mib(key):
    with open("/proc/self/status") as f:
        for line in f:
            if line.startswith(key + ":"):
                return int(line.split()[1]) / 1024


def cpu_busy_s():
    """(호스트 전체, 이 프로세스)의 누적 CPU 사용 시간. 차이로 다른 프로세스의 부하를 잰다."""
    v = [int(x) for x in open("/proc/stat").readline().split()[1:9]]
    own = os.times()
    return (sum(v) - v[3] - v[4]) / os.sysconf("SC_CLK_TCK"), own.user + own.system


ap = argparse.ArgumentParser()
ap.add_argument("model")
ap.add_argument("variant")
ap.add_argument("--threads", type=int, default=0)
ap.add_argument("--arena", action="store_true")
ap.add_argument("--limit", type=int, default=0)
ap.add_argument("--save-masks", action="store_true")
a = ap.parse_args()

cfg = MODELS[a.model]
path = target(a.model, a.variant)
files = test_set()
if a.limit:  # 유형이 고루 섞이도록 일정 간격으로 고른다
    files = [files[i] for i in np.linspace(0, len(files) - 1, a.limit).round().astype(int)]
# 이미지 디코딩 메모리가 RSS 최대값에 섞이지 않도록 전처리 결과를 별도 프로세스에서 파일로 만들어 둔다.
cache = OUT / "inputs" / a.model
subprocess.run([sys.executable, "common.py", a.model], check=True, cwd=Path(__file__).parent)

load_before = os.getloadavg()
base = status_mib("VmHWM")
so = ort.SessionOptions()
so.intra_op_num_threads = a.threads
so.enable_cpu_mem_arena = a.arena
so.log_severity_level = 3
t = time.perf_counter()
sess = ort.InferenceSession(str(path), so, providers=["CPUExecutionProvider"])
load_s = time.perf_counter() - t
load_peak = status_mib("VmHWM")
inp, out = sess.get_inputs()[0].name, sess.get_outputs()[0].name

tag = f"{a.model}.{a.variant}.t{a.threads}.{'arena' if a.arena else 'noarena'}"
mask_dir = OUT / "masks" / f"{a.model}.{a.variant}"
first, times = None, []
wall0, (host0, own0) = time.perf_counter(), cpu_busy_s()
for i, (_, p) in enumerate(files):
    x = np.load(cache / f"{p.stem}.npy")
    if i == 0:  # 첫 실행은 예열로 보고 따로 기록한다
        t = time.perf_counter()
        sess.run([out], {inp: x})
        first = time.perf_counter() - t
    t = time.perf_counter()
    y = sess.run([out], {inp: x})[0]
    times.append(time.perf_counter() - t)
    if a.save_masks:
        mask_dir.mkdir(parents=True, exist_ok=True)
        Image.fromarray((postprocess(y, cfg) * 255).round().astype(np.uint8)).save(mask_dir / f"{p.stem}.png")

wall1, (host1, own1) = time.perf_counter(), cpu_busy_s()
r = dict(model=a.model, variant=a.variant, threads=a.threads, arena=a.arena, n=len(times),
         file_mb=path.stat().st_size / 1e6, load_s=load_s, first_s=first,
         median_s=float(np.median(times)), p95_s=float(np.percentile(times, 95)), max_s=max(times),
         base_rss_mib=base, load_peak_rss_mib=load_peak, peak_rss_mib=status_mib("VmHWM"),
         other_cpu_cores=((host1 - host0) - (own1 - own0)) / (wall1 - wall0),
         loadavg_before=load_before, loadavg_after=os.getloadavg(),
         finished=time.strftime("%F %T"), times=times)
(OUT / "results").mkdir(parents=True, exist_ok=True)
(OUT / "results" / f"{tag}.json").write_text(json.dumps(r, indent=1))
print(tag, {k: round(v, 2) for k, v in r.items() if isinstance(v, float)}, flush=True)
