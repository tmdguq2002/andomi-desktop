# R23 · ChatGPT 로그인 "AI 서비스에 연결할 수 없습니다" 원인 찾기와 고치기

## 사용자 보고 (원문)
> ai에 왜 연결을 할수가 없대
> 챗지피티, 집, 유료계정

즉 집 인터넷, ChatGPT 유료 계정, Sign in with ChatGPT(R14)로 쓰는데 "AI 서비스에 연결할 수 없습니다. 네트워크를 확인하세요."가 뜬다(v0.1.42).

## 도티가 코드에서 본 것 (확인 필요, 가설)
- `spikes/s1s2/src-tauri/src/account/siwc.rs`
  - `client(seconds)`가 **전체 요청 timeout**을 건다. VERIFY 20초, CHAT 45초, DOCUMENT 90초(`trial_ai.rs:586-616`). 토큰 갱신 + `/v1/models` + 스트리밍 응답이 모두 이 안에 들어가야 한다. 모델은 목록의 첫 `visibility=list` 항목(아마 추론 모델 GPT-6.3 Astra)이라 응답이 늦으면 시간 초과 → `NET("connection")`.
  - `checked()`/`failure()`: 200·401·403·429 외 상태(400 `subscription_sharing_unsupported_capability`, 503 `subscription_sharing_usage_unavailable` 등)가 모두 `NET`이 된다.
  - `stream()`: `response.completed` 없이 끝나면 `NET`.
  - 공식 문서: https://developers.openai.com/siwc/token-sharing-open-source/models-and-inference , https://developers.openai.com/siwc/token-sharing-open-source/errors-and-recovery (상태·error.code·request id 보존 권장)
- `trial_ai.rs:660`도 같은 문제(200/401/403/429 외 → connection).

## 할 일
1. 실제 원인을 가려낼 수 있게: 시간 초과, 연결 실패(DNS/TLS/프록시), HTTP 상태+`error.code`, 스트림 중단, 모델 목록 비어 있음을 **서로 다른 오류로** 나누고 사용자 문구도 원인별로(쉬운 말) 보여 준다. 진단용으로 상태 코드·error.code·request id를 이 PC 로그(개인정보·토큰 제외)에 남기고, 설정에 **[연결 진단]** 버튼(R16 알림 진단처럼)으로 단계별(토큰 갱신 → 모델 목록 → 짧은 응답) 결과를 보여 준다.
2. 근본 원인 수정: 전체 timeout 대신 연결 timeout + 스트림 idle timeout(데이터가 계속 오면 끊지 않음) 등으로 바꾸고, 모델 선택(빠른 모델 우선, 또는 사용자가 고르기)을 직접 판단한다. 공식 문서 흐름과 맞는지 확인.
3. EXAONE 경로(`trial_ai.rs`)도 같은 오류 분류 문제를 같이 고친다.
4. Windows 시스템 프록시를 따를지 판단(회사망 대비)하고 보고.

## 환경·검증
- `AGENTS.md` 따름. fmt, `cargo test --offline --locked`, Windows clippy `-D warnings`, `node --check`, `studio-test.mjs`. 오류 분류·idle timeout·스트림 중단에 대한 단위 테스트를 추가(로컬 가짜 서버 등). 실제 OpenAI 호출은 하지 않는다(토큰 없음).

## 금지
- 커밋·푸시·태그·Release 금지. 이 파일 수정 금지. `.claude/`, `apps/desktop` 건드리지 않음. 로그인 방식(SIWC) 자체를 다른 방식으로 바꾸지 않음. 토큰·키를 로그에 남기지 않음.

## 보고
가장 유력한 원인과 근거, 변경 파일, 결정, 테스트 결과, 사용자가 확인할 것, 미해결만 짧게.
