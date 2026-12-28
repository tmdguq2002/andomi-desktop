# R14 · ChatGPT를 "Sign in with ChatGPT"로 (CLI 없이)

## 사용자 요청 (원문)
> 일단 gpt만 바꿔줘

## 맥락
- R13에서 GPT는 Codex CLI를 버튼으로 자동 설치한 뒤 그 CLI의 브라우저 로그인으로 연결한다(`spikes/s1s2/src-tauri/src/account.rs` 등). 사용자는 **로그인 도구 설치 없이 바로 로그인**을 원한다.
- OpenAI 공식 "Sign in with ChatGPT"(SIWC): PC에서 도는 오픈소스·개인 앱이 사용자의 ChatGPT 요금제 사용량으로 Responses API를 부를 수 있다. 클라이언트 비밀 없이 오픈소스 로그인 흐름이 클라이언트를 등록하고 OAuth 자격을 발급한다.
  - 문서: https://developers.openai.com/siwc/quickstart , https://developers.openai.com/siwc/token-sharing-open-source , 쿡북 https://developers.openai.com/cookbook/articles/sign-in-with-chatgpt , 예제 https://github.com/openai/sign-in-with-chatgpt-devkit (Paste Perfect, `@siwc/local`), 약관 https://openai.com/policies/sign-in-with-chatgpt-terms
  - 이 문서들은 웹으로 읽어도 된다(읽기만).
- 해야 할 일: GPT 연결을 SIWC로 바꾼다. 버튼 [ChatGPT로 계속] → 기본 브라우저 로그인·허용 → 앱으로 돌아와 연결 완료 표시, [연결 해제]. 요청은 Responses API로. Codex CLI 설치·실행 경로는 GPT에서 제거한다(Gemini·Claude는 이번에 건드리지 않음).
- 구현 방식 판단: 안도미는 Rust/Tauri다. Node SDK(`@siwc/local`)를 그대로 넣을지, 문서의 프로토콜을 Rust로 구현할지 판단한다. 새 의존성은 최소로, `cargo deny check`.
- 약관 준수: 앱 자체 이름("안도미")으로 표시, 토큰은 사용자 PC에만 저장(Windows 자격 증명 관리자 등 OS 암호화 저장소), 화면·로그에 토큰·인증 URL 노출 금지, 비밀번호·쿠키 요구 금지. 요금제 미지원 계정·사용량 소진 시 안내 문구.
- 공문서 도우미 전송 전 매번 미리보기·확인 원칙 유지.
- **자격 조건 확인**: SIWC 오픈소스 흐름이 저장소 라이선스·등록 절차를 요구하는지 문서로 확인한다. LICENSE 파일 추가나 OpenAI 쪽 등록처럼 사용자가 결정·실행할 일은 **하지 말고** 보고에 "사용자 할 일"로 적는다. 등록 없이는 동작하지 않으면 그 사실과 대안을 보고.

## 환경·검증
- `AGENTS.md`. `cargo fmt --all -- --check`, `cargo test --offline --locked`, Windows clippy `-D warnings`(zig 래퍼), `node --check`, `studio-test.mjs`, 로그인 화면 Chromium 모의 시험(시작·완료·취소·시간 초과·요금제 미지원·해제). 프로브 `timeout 60`.

## 금지
- 커밋·푸시·태그·Release 금지. 이 파일 수정 금지. `.claude/`, `apps/desktop`, 보류된 업데이트, Gemini·Claude 연결 방식 건드리지 않음. 실제 계정 로그인 시도 금지. LICENSE 추가 금지.

## 끝나면 보고
로그인 흐름(직원이 누르는 순서), 구현 방식, 사용자 할 일(라이선스·등록 등), 완료/부분/미완료, 바뀐 파일, 검증 결과, Windows 실기 확인 항목.
