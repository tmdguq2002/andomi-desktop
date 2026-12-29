#!/usr/bin/env bash
# Run as the app user in a mini PC terminal. sudo asks for the password there.
# --check builds and checks the new Caddyfile without changing anything.
set -euo pipefail
cd "$(dirname "$0")"
site=hwpx.ticket-signal.co.kr
live=/etc/caddy/Caddyfile
if [ "$(id -u)" = 0 ]; then
  echo '사용자 계정으로 실행하세요. sudo는 필요할 때 물어봅니다.' >&2
  exit 1
fi
new=$(mktemp)
trap 'rm -f "$new"' EXIT
python3 - "$live" "$new" <<'PY'
import sys
from pathlib import Path
live = Path(sys.argv[1]).read_text()
anchor = "\t\trespond @private 404\n"
if "hwpx.ticket-signal.co.kr" in live:
    raise SystemExit("이미 적용된 설정입니다.")
if live.count(anchor) != 1:
    raise SystemExit("Caddyfile 모양이 예상과 다릅니다. 직접 확인하세요.")
redirect = Path("Caddyfile.redirect").read_text()
site = Path("Caddyfile.site").read_text()
Path(sys.argv[2]).write_text(live.replace(anchor, anchor + redirect) + "\n" + site)
PY
caddy adapt --config "$new" --adapter caddyfile >/dev/null
if [ "${1:-}" = --check ]; then
  diff -u "$live" "$new" || true
  exit 0
fi
address() { getent ahostsv4 "$1" | awk 'NR==1{print $1}'; }
if [ -z "$(address "$site")" ] || [ "$(address "$site")" != "$(address ticket-signal.co.kr)" ]; then
  echo "DNS가 아직 반영되지 않았습니다: $site" >&2
  exit 1
fi
if [ "$(curl -fsS http://127.0.0.1:4190/healthz)" != ok ]; then
  echo 'hwpx-web 서비스가 실행 중이 아닙니다.' >&2
  exit 1
fi
sudo -v
sudo caddy validate --config "$new" --adapter caddyfile
backup="$live.before-hwpx-$(date -u +%Y%m%dT%H%M%SZ)"
sudo cp -a "$live" "$backup"
sudo install -m 644 "$new" "$live"
if ! sudo systemctl reload caddy; then
  sudo cp -a "$backup" "$live"
  sudo systemctl reload caddy
  echo '적용에 실패해 이전 설정으로 되돌렸습니다.' >&2
  exit 1
fi
echo "적용했습니다. 이전 설정: $backup"
for _ in $(seq 1 30); do
  if curl -fsS -o /dev/null "https://$site/" 2>/dev/null; then
    echo "https://$site/ 접속 확인"
    exit 0
  fi
  sleep 2
done
echo '설정은 적용됐지만 HTTPS 접속을 아직 확인하지 못했습니다. 인증서 발급을 확인하세요.' >&2
exit 1
