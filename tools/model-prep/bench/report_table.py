"""results/*.json을 보고서용 성능 표로 출력한다."""
import json

from common import MODELS, OUT

results = OUT / "results"
files = list(results.glob("*.json"))
if (results / ".incomplete").exists() or len(files) != 28:
    raise SystemExit(f"측정 미완료 또는 결과 개수 오류 ({len(files)}/28): {results}")
rows = [json.loads(f.read_text()) for f in files]
for row in rows:
    # 이전 JSON의 _mb 값도 VmHWM을 1024로 나눈 MiB였다.
    if "peak_rss_mib" not in row:
        row["peak_rss_mib"] = row["peak_rss_mb"]

print("| 모델 | 변형 | 파일(MB) | 스레드 | 아레나 | n | 로드(초) | 중앙값(초) | p95(초) | 최대 RSS(MiB) | 타 프로세스 CPU(코어) |")
print("|" + "---|" * 11)
order = ["fp32", "trim", "fp16", "int8-static", "int8-dynamic"]
for r in sorted(rows, key=lambda r: (list(MODELS).index(r["model"]), order.index(r["variant"]), r["arena"], r["threads"])):
    print(f"| {r['model']} | {r['variant']} | {r['file_mb']:.1f} | {r['threads'] or '기본(4)'} | {'켬' if r['arena'] else '끔'} | {r['n']} "
          f"| {r['load_s']:.2f} | {r['median_s']:.2f} | {r['p95_s']:.2f} | {r['peak_rss_mib']:.0f} | {r['other_cpu_cores']:.2f} |")
