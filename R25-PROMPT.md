# R25 · "물어보지 않음", "표지 여전히 보임" 반복 실패 원인 규명

## 사용자 보고 (원문, v0.1.45 실제 Windows 앱 + ChatGPT 유료 계정)
> 1. 문서만들때 물어보지 않았음
> 2. 만들때 표지를 여전히 보여줌

## 배경 (중요)
- 2번은 **세 번째 실패**다. R20(dcc7bbf/3f180bd), R22(bbfd6c6), R24(6eef241/222ead7)에서 매번 "표지 다음 쪽부터 표시"를 고쳤다고 보고했고 Chromium 스텁 시험(`spikes/s1s2/dev/studio-test.mjs`, `docpanel-stub.js`)도 통과했지만 실제 앱에서는 그대로다. 1번도 R24에서 "작성 뒤 빈 곳(○○, [확인]) 묻기"를 넣고 스텁 시험은 통과했지만 실제로는 묻지 않는다.
- 즉 **시험이 실제 경로를 재현하지 못하고 있다**. 스텁과 실제(Tauri IPC `docs_*`, `docs_helper.rs`, `docs_helper/studio-init.js`, rhwp Studio iframe `studio.localhost`, WebView2, 실제 ChatGPT 응답 형태, R24 auc_json 복구/재요청 경로)의 차이를 찾아야 한다.
- 사용자가 "문서 만들 때" 쓰는 진입점이 여러 개일 수 있다(대화로 문서 만들기, AI 양식 새 문서 등). 모든 진입점을 확인한다.

## 역할
- **Architect(Claude, 이번 단계)**: 코드 수정 없이 `docs/reports/r25-rootcause.md` 작성.
  - 두 증상 각각: 사용자가 실제로 지나가는 코드 경로(진입점부터 화면 표시까지, file:line), 스텁 시험이 그 경로와 어디서 갈라지는지, 가장 유력한 원인과 근거, 확신도.
  - 1번: 실제 ChatGPT가 ○○/[확인]을 남기지 않고 값을 지어내 채우는 경우(R18 ○○ 규칙 미준수), auc_json 복구 경로에서 빈칸 정보가 사라지는 경우, 질문 단계가 특정 진입점에만 연결된 경우 등을 검토.
  - 2번: 표지 다음 쪽 이동이 실행되는 시점(렌더 완료 신호, iframe 로드, 문서 교체 후 Studio가 스크롤을 1쪽으로 되돌리는지, 맞춤 확대(R22 창 너비 맞춤)가 스크롤을 리셋하는지, WebView2 차이)을 검토.
  - 수정 방향과, **실제 경로를 재현하는 시험**(스텁 대신 실제 `docs_helper`/Studio 번들을 쓰는 시험, 또는 스텁을 실제 동작과 맞추는 방법) 설계, Codex 담당 파일 목록.
- **Implementer(Codex)**: 보고서대로 고치고, 새 시험이 수정 전 코드에서 실패하고 수정 후 통과하는지 확인.
- **Architect REVIEW**: diff 검토, `docs/reports/r25-review.md`.

## 환경·검증
- `AGENTS.md`. fmt, `cargo test --offline --locked`, Windows clippy `-D warnings`, `node --check`, `studio-test.mjs`. 프로브는 `timeout 60`. 실제 OpenAI 호출 금지(토큰 없음).

## 금지
- 커밋·푸시·태그·Release 금지. 이 파일 수정 금지. `.claude/`, `apps/desktop` 건드리지 않음. 로그인·키 방식 바꾸지 않음.
