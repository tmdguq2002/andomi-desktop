# R19 · 전체 문단 다듬기

## 사용자 요청 (원문)
> 선택문단 다듬기를 전체문단 다듬기로 확장해줘

## 참고
- 현재 버튼: `spikes/s1s2/ui/docpanel.html:36` `data-action="polish"` "선택 문단 다듬기…" 와 연결된 UI·IPC·AI 호출 흐름(R9 수정 시각화, R17 진행 스피너, R18 점검/○○ 규칙)을 따라가서 설계는 직접 판단한다.
- 기존 동작(선택 문단만)을 없앨지 둘 다 둘지, 긴 문서의 나눔 전송·진행 표시·적용 방식, 표/○○/서식 보존, R18 점검과의 연결은 직접 판단하고 결정 이유를 보고에 적는다.

## 환경·검증
- `AGENTS.md` 따름. `cargo fmt --all -- --check`, `cargo test --offline --locked`, Windows clippy `-D warnings`(zig 래퍼), `node --check`, `spikes/s1s2/dev/studio-test.mjs` 등 관련 시험 직접 실행. 프로브는 `timeout 60`.

## 금지
- 커밋·푸시·태그·Release 금지. 이 파일 수정 금지. `.claude/`, `apps/desktop`, AI 연결(로그인·키) 방식 건드리지 않음.

## 보고
변경 파일, 설계 결정, 테스트 결과, 미해결만 짧게.
