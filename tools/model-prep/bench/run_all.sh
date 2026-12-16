#!/usr/bin/env bash
# 전체 측정. 모든 조합을 메모리 상한이 있는 별도 cgroup에서 돌린다.
# 상한 없이 돌리면 BiRefNet-lite가 호스트 전체 OOM을 일으켜 다른 서비스까지 멈출 수 있다.
set -euo pipefail
cd "$(dirname "$0")"
out=${ANDOMI_BENCH_DIR:-"$PWD/../../../../andomi-bench"}
export ANDOMI_BENCH_DIR="$out"
mkdir -p -- "$out"
if ! mkdir -- "$out/results"; then
  echo "FAILED: 새 결과 디렉터리가 필요합니다. ANDOMI_BENCH_DIR을 확인하세요." >&2
  exit 1
fi
touch "$out/results/.incomplete"
run() { # run <상한> <bench.py 인자...>
  local cap=$1; shift
  systemd-run --user --scope -q -p MemoryMax="$cap" -p MemorySwapMax=0 \
    choom -n 1000 -- .venv/bin/python bench.py "$@" || {
      echo "FAILED: $*" >&2
      return 1
    }
}
for m in u2netp isnet; do
  run 3G $m fp32 --save-masks
  run 3G $m fp32 --threads 2
  run 3G $m fp32 --arena
  run 3G $m trim --save-masks
  run 3G $m trim --threads 2
  run 3G $m trim --arena
  run 3G $m fp16 --save-masks
  run 3G $m fp16 --threads 2
  run 3G $m int8-static --save-masks
  run 3G $m int8-static --threads 2
  run 3G $m int8-dynamic --save-masks --limit 16
done
run 8500M birefnet-lite fp32 --save-masks
run 8500M birefnet-lite fp32 --threads 2 --limit 12
run 8500M birefnet-lite fp16 --save-masks
run 8500M birefnet-lite fp16 --threads 2 --limit 12
run 8500M birefnet-lite int8-dynamic --save-masks --limit 16
run 8500M birefnet-lite int8-dynamic --threads 2 --limit 8
shopt -s nullglob
files=("$out"/results/*.json)
if (( ${#files[@]} != 28 )); then
  echo "FAILED: ${#files[@]}/28" >&2
  exit 1
fi
mv -- "$out/results/.incomplete" "$out/results/.complete"
