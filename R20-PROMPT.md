# R20 · 로그인 목록 정리 + 만들기 화면 시작 위치

## 사용자 요청 (원문)
> 1. 그럼 클로드 제미나이 로그인에서 지워줘
> 3. 만들기할때 처음에 표지를 보여주니깐 만드는게 안보여, 표지 다음장부터 보여줘

## 배경
- 1: Claude(구독 로그인)·Gemini(CLI OAuth)는 안도미 같은 제3자 앱에서 쓰는 것이 약관 위반이라 **로그인 방식에서 뺀다**. ChatGPT(Sign in with ChatGPT, R14)와 EXAONE(API 키)은 그대로 둔다. Claude·Gemini **API 키** 항목을 남길지, 이미 Claude/Gemini 로그인으로 설정해 둔 사용자의 저장 설정을 어떻게 옮길지(자동 전환·안내)는 직접 판단하고 보고에 적는다. 관련: `spikes/s1s2/src-tauri/src/account.rs`, `trial_ai.rs`, `ui/trial.js`, 첫 실행 화면.
- 3: AI로 새 문서를 만들 때(R15/R16 타이핑 모션) 편집기가 1쪽 표지를 보여 줘서 본문이 써지는 모습이 안 보인다. 만드는 동안과 끝난 뒤 화면을 **표지 다음 쪽(본문 시작)**부터 보이게 한다. 표지가 없는 문서는 기존대로.

## 환경·검증
- `AGENTS.md` 따름. `cargo fmt --all -- --check`, `cargo test --offline --locked`, Windows clippy `-D warnings`(zig 래퍼), `node --check`, `spikes/s1s2/dev/studio-test.mjs` 등 관련 시험 직접 실행·필요하면 시험 추가. 프로브는 `timeout 60`.

## 금지
- 커밋·푸시·태그·Release 금지. 이 파일 수정 금지. `.claude/`, `apps/desktop` 건드리지 않음. ChatGPT 로그인 흐름 자체는 바꾸지 않음.

## 보고
변경 파일, 설계 결정, 테스트 결과, 미해결만 짧게.
