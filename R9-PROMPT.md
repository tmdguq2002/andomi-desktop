# R9 · 공문서 도우미 개선 4건

## 사용자 요청 (원문)
> 1. AI양식으로 새문서는 요지, 결과서, 공문서 3가지이고 내 클로드 스킬 중 auc-docs 스킬같이 만들어줘 https://github.com/tmdguq2002/auc 이거 참고해
> 2. AI 대화는 없애고 그 자리에 공문서 도우미를 넣어줘
> 3. 공문서 도우미에서 굵게 표시가 좀 이상하게 나타나 고쳐줘
> 4. 고칠때 무엇을 고치는지 시각적으로 나타내줘 https://media.fmkorea.com/files/attach/new5/20261218/10668547095_10402273707_951b86617c581ccc3041ae79ab9fc819.mp4?d 이거 참고해

## 참고 자료 (도티가 준비)
- 1번: auc-docs 스킬 원본은 `gh api repos/tmdguq2002/auc/...`로 읽는다(`skill/auc-docs/SKILL.md`, `reference/{yoji,report,report_b,gongmun}.md`, `scripts/*.py`, `samples/*.hwpx`, `docs/images/*.png`). 로컬 사본: `~/.claude/plugins/synced/*/auc-docs`.
- 3번: 사용자가 보낸 화면 `docs/design/r9-ref/bold-bug.png` ("소요예산 : 500,000원" 줄의 굵은 글자가 번져 보임).
- 4번: 참고 영상 `docs/design/r9-ref/edit-anim.mp4`(12초), 프레임 모음 `docs/design/r9-ref/frames.png`. 도티가 본 내용: 바뀔 영역에 보라색 막대(자리 표시)가 깔리고, 이름표가 붙은 커서가 움직이며, 막대가 실제 글자로 채워진다.

## 유지할 원칙
- 현재 공문서 도우미는 R7 구현(rhwp-studio 편집 창, `docs/design/rhwp-editor-options.md`). EXAONE 전송은 매번 미리보기·확인, AI 결과는 사람이 [바꾸기]/[새 문서로 열기]를 눌러야 반영.
- 키 등록 전 잠금, 잠금 시 비우기 등 기존 규칙 유지.

## 환경·검증
- `AGENTS.md`를 따른다(빌드는 저장소 `target/`에서만, 래퍼 `~/.local/toolchains/zig-wrappers`).
- `cargo fmt --all -- --check`, `cargo test --offline --locked`, Windows 대상 clippy `-D warnings`(`CC_x86_64_pc_windows_msvc=$HOME/.local/toolchains/zig-wrappers/cc-wingnu AR_x86_64_pc_windows_msvc=$HOME/.local/toolchains/zig-wrappers/lib-zig`), `node --check`, `spikes/s1s2/dev/studio-test.mjs` 등 Chromium 모의 시험. 프로브는 `timeout 60`.
- 임시 폴더는 작업 끝에 정리.

## 금지
- 커밋·푸시·태그 금지. 이 파일 수정 금지. `.claude/`, `apps/desktop` 건드리지 않음. 파일 삭제가 필요하면 목록으로 보고.

## 끝나면 보고
항목 1~4별 완료/미완료, 바뀐 파일, 검증 결과, 굵게 문제의 원인, Windows 실기에서만 확인 가능한 항목.
