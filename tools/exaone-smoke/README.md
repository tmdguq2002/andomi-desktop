# EXAONE 가상 일정 검증

[AR-60 계약](../../docs/architecture.md#101-개발용-exaone-검증-계약-ar-60)을 확인하는 독립 개발 도구다. Windows 앱과 워커에 포함하지 않는다. Linux의 `/proc`, `/usr/bin/curl` 8.4 이상, Rust 1.85 이상을 사용한다.

이 디렉터리에서 다음 명령으로 모의 검사와 전송 미리보기를 실행한다. 아래 단계에는 API 키가 필요 없다.

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --locked
./target/debug/exaone-smoke
```

## 실제 호출

미리보기의 고정 가상 문장과 LG API 주소를 확인하고 개발용 전송에 동의한 경우에만 실행한다. 인증된 Bitwarden CLI와 jq가 필요하다. `BWS_PROJECT_ID` 환경 변수에 개발용 프로젝트 ID를 설정한다. 키를 직접 입력하거나 명령 인자·파일·로그에 남기지 않는다. 아래 파이프 전체를 Bash에서 한 번에 실행한다.

```bash
set -o pipefail
bws secret list "${BWS_PROJECT_ID:?}" |
  jq -er '[.[] | select(.key=="ANDOMI_EXAONE_API_KEY")] | select(length==1) | .[0].value | strings' |
  ./target/debug/exaone-smoke --live
```

API에는 고정 문장만 보내고 키는 인증 헤더에만 넣는다. 시간 제한은 45초, 응답 상한은 64 KiB다. 리디렉션과 자동 재시도는 하지 않는다. 실제 일정은 등록하지 않는다.

`PASS`는 정상 응답에서 기대한 알림 시각 14시 30분을 확인했다는 뜻이다. 오류 시 종료 코드는 1이다. `Arguments`와 `Key`는 전송 전 거부, `Authentication`은 인증 실패, `RateLimit`은 한도 초과, `Http`는 기타 HTTP 오류다. `Connection`과 `Timeout`은 통신 문제이며 `InvalidResponse`는 응답 크기, 형식 또는 답변 검증 실패다.
