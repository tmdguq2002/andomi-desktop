# HWPX 웹 편집기 배포

Linux 사용자 서비스와 Caddy를 사용한다. 배포 전 회사의 외부 AI 사용 규정, 서식·로고 사용 허가와 과부하 위험을 검토한다. 이 절차는 자동으로 실행되지 않는다.

## 빌드와 시험

저장소 루트에서 실행한다. Node.js 22, Python 3, Caddy 2.10 이상, Rust와 OpenSSL 명령이 필요하다. 설치형 Studio 번들이 없으면 먼저 `node spikes/s1s2/studio/build.mjs <rhwp-v0.9.2-체크아웃>`을 실행한다. 고정 커밋은 `spikes/s1s2/studio/studio.lock.json`에 있다.

```sh
export PATH="$HOME/.local/toolchains/zig-wrappers:$HOME/.cargo/bin:$HOME/.local/share/zigcc/bin:$PATH"
web=apps/hwpx-web
npm ci --prefix "$web/e2e"
node "$web/e2e/node_modules/playwright-core/cli.js" install chromium --only-shell
cargo build --locked -p hwpx-web
node "$web/build-assets.mjs"
node "$web/e2e/run.mjs"
cargo build --release --locked -p hwpx-web
```

이미 설치된 Chromium을 쓰려면 설치 단계 대신 `CHROME`에 실행 파일의 절대 경로를 지정한다. 종단 시험은 로컬 가짜 OpenAI와 임시 포트의 실제 서버를 쓴다. 운영 키가 필요 없다.

## 설치

처음 설치할 때 같은 셸에서 실행한다. 갱신 시 기존 환경 파일은 보존하고 이전 실행 파일과 자산을 백업한다.

```sh
dest="$HOME/hwpx-web"
install -d -m 700 "$dest" "$HOME/.config/systemd/user"
install -m 700 target/release/hwpx-web "$dest/hwpx-web"
cp -R target/hwpx-web "$dest/assets"
install -m 600 "$web/deploy/hwpx-web.env.example" "$dest/hwpx-web.env"
install -m 644 "$web/deploy/hwpx-web.service" "$HOME/.config/systemd/user/"
```

`~/hwpx-web/hwpx-web.env`에서 공개 URL과 수신 주소를 확인한다. 개인 API 키는 각 사용자가 웹 화면에만 입력한다. 승인 전에는 GPT 설정을 비워 둔다. 승인 후 콜백 주소는 `https://hwpx.ticket-signal.co.kr/auth/callback`이다. 비밀 클라이언트라면 비밀값을 별도 파일에 두고 권한을 0600으로 제한한다. 플랜 범위와 resource는 승인 내용을 확인한 뒤 설정한다.

```sh
systemctl --user daemon-reload
systemctl --user enable --now hwpx-web.service
systemctl --user show hwpx-web.service -p MemoryMax -p MemorySwapMax -p LimitCORE -p OOMPolicy
curl -fsS http://127.0.0.1:4190/healthz
```

사용자 로그아웃 뒤에도 서비스가 유지되도록 사용자 관리자 설정을 확인한다. 사용자 네임스페이스와 cgroup v2 메모리 제어가 지원되고 메모리 2 GiB, 스왑 0, 코어 0 제한이 적용되는지 확인한다. 로컬 상태 응답은 `ok`여야 한다.

## Caddy 연결과 되돌리기

먼저 가비아 DNS에 A 레코드를 등록한다. 호스트는 `hwpx`, 값은 `ticket-signal.co.kr`의 A 레코드와 같은 IP다.

`Caddyfile.site`는 새 주소의 설정이고, `Caddyfile.redirect`는 `ticket-signal.co.kr/hwpx`로 온 사람을 새 주소로 보낸다. 스크립트가 현재 `/etc/caddy/Caddyfile`에 둘을 더하고, 검사와 백업 뒤 적용한다. 적용에 실패하면 이전 설정으로 되돌린다. 다음 명령은 운영 관리자가 배포할 때만 실행한다.

```sh
apps/hwpx-web/deploy/activate-domain.sh --check   # 바뀔 내용만 보기
apps/hwpx-web/deploy/activate-domain.sh
curl -I https://ticket-signal.co.kr/hwpx              # 308
curl -i https://hwpx.ticket-signal.co.kr/healthz      # 404
```

브라우저에서 `https://hwpx.ticket-signal.co.kr/`의 키 입력과 저장을 확인한다. 되돌리기 전 열린 문서를 내려받도록 안내한다. 되돌릴 때는 더한 두 부분을 빼고 `sudo caddy validate --config /etc/caddy/Caddyfile && sudo systemctl reload caddy`를 실행한다. `systemctl --user disable --now hwpx-web.service`로 서비스를 내리면 메모리의 키와 세션도 사라진다.
