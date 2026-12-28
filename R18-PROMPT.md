# R18 · 제출 전 점검 + 빈칸(○○) 규칙

## 사용자 요청
> (한글 고수 글 https://develog.develrocket.com/@wnqudgus1234/hangeul-gosu-hwpx-guide 를 보고) 1번(점검)·2번(○○ 규칙) 진행 — "ㄱㄱ"

## 범위
1. **제출 전 점검**: 공문서 도우미에 [점검]. 편집 중 문서(Studio에서 내보낸 HWPX 바이트)를 검사해 **고칠 것 / 살펴볼 것** 두 목록으로 보여 준다. 항목을 누르면 편집기에서 해당 문단으로 이동(가능한 범위에서).
   - 주민등록번호 꼴 → 고칠 것(반드시 지움)
   - 휴대전화·전자우편 → 살펴볼 것
   - 표 합계 검산: "합계/계/소계" 행·열의 적힌 값과 위 칸 합이 다르면 살펴볼 것(적힌 값·더한 값 표시)
   - 계획서·보고서에 쓰지 않는 끝맺음("~기대된다" 등)·이모지 → 고칠 것, 바꿀 말 제안
   - 채우지 않은 자리(○○, [확인]) → 살펴볼 것(남은 개수)
   - 저장(또는 새 문서 생성) 직후 자동 점검할지, 버튼만 둘지는 판단.
2. **○○ 규칙**: 대화형 문서 작성(R17) AI 지시에 "자료에 없는 숫자·이름·날짜는 지어내지 말고 빨간 ○○로 남긴다"를 넣고, 생성기가 ○○를 빨간 글자로 넣게 한다. 점검의 "채우지 않은 자리"와 연결.

## 참고 (로컬 사본, 네트워크 없이)
- `~/hangeul-gosu-ref` (MIT, 커밋 658db25): `tools/check_all.py`, `check_privacy.py`, `check_numbers.py`, `check_blank.py`, `check_official.py`, `lint_style.py`, `rules/{writing,checklist,official-doc,terms}.md`, `no_terms.json`. 규칙·말뭉치 데이터를 쓰면 MIT 고지를 추가한다.
- 안도미 기존: R11 Rust 개인정보 검사기 `crates/andomi-hwpdoc/src/skill/`, R17 대화형 문서 흐름, Studio 연동 `spikes/s1s2/src-tauri/src/docs_helper*`, `ui/docpanel.*`.

## 역할 (오케스트레이션)
- Architect(Claude): 설계 문서 `docs/design/r18-check.md`만 쓴다 — 점검 모듈 위치·데이터 구조(항목: 종류, 심각도, 위치, 원문 조각, 제안), IPC 계약(`docs_check` 등 이름·입출력 JSON), 화면 동작, 테스트 목록, Backend/Frontend 파일 담당 경계. 코드 작성 금지. 나중에 REVIEW 모드로 `docs/reports/r18-review.md`.
- Backend(Codex): 설계대로 Rust 점검 로직(Python 없이) + Tauri IPC + 생성기 ○○ 빨간 글자 + AI 지시문 변경 + 단위 테스트.
- Frontend(Codex): 설계대로 [점검] 버튼, 결과 목록 UI, 항목 클릭 이동, 스텁·Chromium 시험.

## 환경·검증
- `AGENTS.md`. `cargo fmt --all -- --check`, `cargo test --offline --locked`, Windows clippy `-D warnings`(zig 래퍼), `node --check`, `spikes/s1s2/dev/studio-test.mjs`. 프로브 `timeout 60`.

## 금지
- 커밋·푸시·태그·Release 금지. 이 파일 수정 금지. `.claude/`, `apps/desktop`, 보류된 업데이트, AI 연결 방식 건드리지 않음. 담당 경계 밖 파일 수정 금지(필요하면 보고).
