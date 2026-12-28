# R10 · 안도미 개선 6건

## 사용자 요청 (원문)
> 1. 알림 소리와 함께 메시지나 그런걸로 알림을 알 수 있게 해줘
> 2. 완료 일정은 완료 처리할수 있게 해줘(완료되면 취소선으로)
> 3. 설정에 업데이트할 수 있게 해주고 깃허브에 최신판이 있는지 확인하고 있으면 업데이트 할 수 있게 해줘
> 4. auc-docx 스킬을 아예 사용할수는 없어?
> 5. 그리고 엑사원의 속도가 너무 느려 사용하는 사람이 각 사용하는 gpt, 제미나이, 클로드를 사용해서 이걸 사용할 수 있어? 엑사원 사용하는거 처럼
> 6. 그리고 시각적으로 고쳐지는건 안됨
> https://github.com/nagmint12/hwpxcowork 이걸 다시 확인해서 기능 재현

## 도티 메모 (참고, 결정은 직접)
- 4·5는 질문 형태다. 가능 여부와 방법을 판단해 구현하고, 못 하는 부분은 이유를 보고한다. "auc-docx"는 auc-docs 스킬로 해석했다.
- 6: R9에서 넣은 "수정 과정 시각화"(비교창의 보라색 강조·안도미 커서 애니메이션)가 사용자 PC에서 기대대로 동작하지 않는다는 뜻이다. hwpxcowork의 "AI 반영"처럼 **편집기 본문 자체에서** 반영 모션이 보이게 재현한다(README의 `docs/assets/readme-ai-apply.webp` 참고).
- 5: hwpxcowork는 API 키 대신 사용자의 구독 CLI(Codex=ChatGPT, Claude Code)를 MCP로 연결한다. 이 방식과 API 키 방식(OpenAI·Gemini·Anthropic)을 비교해 안도미에 맞는 것을 고른다. 키는 기존 EXAONE 키처럼 Windows 자격 증명 관리자에 저장하고 화면·로그에 노출하지 않는다. 공문서 도우미 전송 전 매번 미리보기·확인 원칙은 제공자와 무관하게 유지한다.
- 3: GitHub 저장소는 `tmdguq2002/andomi-desktop`. 지금은 CI 산출물만 있고 Release가 없다. 업데이트 방식(Tauri updater, 서명 키, Release 발행)을 설계·구현하되, **서명 키 생성·GitHub Secrets 등록·Release/태그 발행은 하지 말고** 사용자가 할 단계로 보고한다.
- 1: Windows 알림(토스트)과 소리. 키 잠금·개인정보 원칙(잠긴 상태에서 일정 제목 노출 금지) 유지.

## 참고 자료 (네트워크 없이 로컬 사본을 읽는다)
- hwpxcowork: `~/hwpxcowork-ref` (라이선스·NOTICE 확인 후 코드 재사용 시 고지 추가)
- auc-docs: `~/auc-ref/skill/auc-docs`
- 현재 구조: `docs/design/rhwp-editor-options.md`, `docs/docs-helper.md`, `AGENTS.md`

## 환경·검증
- `AGENTS.md`를 따른다(빌드는 저장소 `target/`에서만, 래퍼 `~/.local/toolchains/zig-wrappers`).
- `cargo fmt --all -- --check`, `cargo test --offline --locked`, Windows 대상 clippy `-D warnings`(`CC_x86_64_pc_windows_msvc=$HOME/.local/toolchains/zig-wrappers/cc-wingnu AR_x86_64_pc_windows_msvc=$HOME/.local/toolchains/zig-wrappers/lib-zig`), `node --check`, `spikes/s1s2/dev/studio-test.mjs` 등 Chromium 모의 시험. 프로브는 `timeout 60`.
- 새 외부 crate를 추가하면 `cargo deny check` 통과 확인.
- 임시 폴더는 작업 끝에 정리.

## 금지
- 커밋·푸시·태그·Release 발행 금지. 이 파일 수정 금지. `.claude/`, `apps/desktop` 건드리지 않음. 파일 삭제가 필요하면 목록으로 보고.

## 끝나면 보고
항목 1~6별 완료/부분/미완료와 이유, 바뀐 파일, 검증 결과, 사용자가 직접 해야 할 일(업데이트 서명 키 등), Windows 실기에서만 확인 가능한 항목.
