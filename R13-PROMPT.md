# R13 · 터미널 없이 버튼으로 로그인

## 사용자 요청 (원문)
> 로그인 버튼을 만들어서 웹으로 로그인해야지 사람들이 터미널을 어떻게 써

## 맥락
- R12에서 GPT(Codex CLI)·Gemini(Gemini CLI)·Claude(Claude Code)를 각자 계정 로그인으로 연결했지만, 직원이 CLI를 직접 설치하고 터미널에서 `codex login`, `gemini`, `claude auth login`을 실행해야 한다(`spikes/s1s2/src-tauri/src/account.rs`, `google.mjs`, `ui/trial.*`).
- 목표: 직원은 **터미널을 전혀 열지 않는다.** 첫 실행·설정 화면에서 [ChatGPT로 로그인] [Google로 로그인] [Claude로 로그인] 버튼을 누르면 기본 브라우저에 각 서비스 로그인 페이지가 열리고, 로그인을 마치면 앱이 연결 완료를 감지해 표시한다. [로그아웃]도 버튼으로.
- 설계 판단은 직접:
  - 각 CLI가 제공하는 브라우저 로그인 흐름(장치 코드/로컬 콜백)을 앱이 숨은 프로세스로 실행하고 출력·콜백을 처리하는 방식, 또는 다른 공식 방식. hwpxcowork(`~/hwpxcowork-ref`)가 어떻게 처리하는지 확인.
  - CLI가 없을 때: 버튼 하나로 공식 배포본을 받아 사용자 폴더에 설치(관리자 권한 없이)하거나, 앱 설치본에 포함하는 방법 중 판단. 출처·무결성 확인, 라이선스 검토, 설치 전 사용자 확인. Node가 필요한 CLI(Gemini)는 Node 없이 되는 방법을 우선 찾고, 안 되면 대안과 이유를 보고.
  - 로그인 정보는 각 CLI 자체 저장소에 두고 안도미는 읽거나 복사하지 않는다. 화면·로그에 토큰 노출 금지.
  - 공문서 도우미 전송 전 미리보기·확인, CLI에 파일·도구 권한을 주지 않는 원칙 유지.
- EXAONE은 지금처럼 API 키 입력.

## 환경·검증
- `AGENTS.md`. `cargo fmt --all -- --check`, `cargo test --offline --locked`, Windows clippy `-D warnings`(zig 래퍼), `node --check`, `studio-test.mjs`, 로그인 화면 Chromium 모의 시험(버튼 → 진행 중 → 완료/취소/시간 초과/설치 필요). 프로브 `timeout 60`. 새 crate는 `cargo deny check`.
- 공식 설치 주소·로그인 방식 확인을 위해 필요한 웹 조회는 해도 된다(읽기만).

## 금지
- 커밋·푸시·태그·Release 금지. 이 파일 수정 금지. `.claude/`, `apps/desktop`, 보류된 업데이트 기능 건드리지 않음. 실제 계정 로그인 시도 금지.

## 끝나면 보고
서비스별 로그인 흐름과 직원이 누르는 버튼 순서, CLI 설치 방식, 완료/부분/미완료, 바뀐 파일, 검증 결과, Windows 실기 확인 항목.
