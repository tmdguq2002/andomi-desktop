# R7 · 공문서 도우미 한글형 편집 창 (이어서 진행)

## 사용자 요청 (원문)
> 공문서 도우미는 누르면 새로만들기, 불러오기를 선택할 수 있고 rhwp로 한글처럼 편집 작성을 할 수 있게해줘 ai기능들은 한글메뉴 누르듯이 쓸 수 있게 해주고

## 확정된 결정 (사용자 승인)
- 설계 문서: `docs/design/rhwp-editor-options.md`. 권고안 (A) rhwp-studio 임베드(`?chrome=embed`) + 안도미 메뉴줄.
- 400×660 패널은 없애고 편집 창 하나로 통합.
- AI 결과는 전후 비교를 보여 준 뒤 [바꾸기]를 눌러야 문서에 반영(`applyTextCommand`, 되돌리기 `revertTextCommand`).
- 공문서 도우미의 EXAONE 전송은 매번 미리보기·확인 유지.
- 함께 고칠 것: QA R5 L1. 모델이 JSON 앞에 문장을 붙이면 일정 카드 대신 JSON 원문이 대화에 보이는 문제.

## 이전 에이전트가 하다 멈춘 것 (커밋 안 됨, 사용량 한도로 중단)
- `crates/andomi-hwpdoc/src/evidence.rs`, `lib.rs`·`tests.rs`·`Cargo.toml`(sha2) 변경: AI 문단 다듬기용 문단 증거값
- `spikes/s1s2/studio/build.mjs`, `studio.lock.json`: rhwp v0.9.2 오프라인 번들 빌드(1단계 시작)
- `.gitignore`: 번들 출력 폴더 제외
- 이것들이 빌드·테스트되는지 먼저 확인하고 이어서 진행한다.

## 진행 순서
설계 §8의 1~6단계. 1단계(번들 CI 빌드, CSP, Windows WebView2에서 iframe 출처·IPC 경계)가 막히면 그 자리에서 멈추고 원인과 대안((C) 간이 편집기 등)을 보고한다.

## 환경·검증
- 실제 배포 앱은 `spikes/s1s2`(Tauri 2). `apps/desktop`은 건드리지 않는다.
- `export PATH="$HOME/.local/toolchains/zig-wrappers:$HOME/.cargo/bin:$HOME/.local/share/zigcc/bin:$PATH"` (이 서버에 `ar`이 없어 zig 래퍼 필요. `$HOME/.local/toolchains/zig-wrappers`이 없으면 보고).
- `cargo fmt --all -- --check`, `cargo test --offline --locked`, `cargo clippy --offline --locked --target x86_64-pc-windows-msvc -p andomi-spike-s1s2 --tests -- -D warnings` (Windows 대상은 `CC_x86_64_pc_windows_msvc=$HOME/.local/toolchains/zig-wrappers/cc-wingnu AR_x86_64_pc_windows_msvc=$HOME/.local/toolchains/zig-wrappers/lib-zig` 래퍼 사용), `node --check` ui·dev js.
- 오래 걸릴 수 있는 프로브·서버는 `timeout 60`으로 감싼다.

## 금지
- 커밋·푸시·태그 금지. main 브랜치 작업 금지. `.claude/` 건드리지 않음. 이 파일(R7-PROMPT.md) 수정 금지.
- 회계결산 관련 작업은 이 저장소에서 하지 않는다.
- 파일 삭제가 필요하면 하지 말고 목록으로 보고.

## 끝나면 보고
단계별 완료/미완료, 바뀐 파일 목록, 검증 명령 결과, Windows 실기·CI에서만 확인 가능한 항목.
