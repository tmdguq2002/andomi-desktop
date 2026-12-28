# R29 · auc-docs 스킬 원문 그대로 + 실제 모델 QA + 2초 타자 효과

## 사용자 요청 (원문)
> 아니 superpowers 스킬을 그대로 쓰면 안돼? 그리고 아직도 속도가 너무 느려 qa도 충분히해서 오류 안나오게 하고
> 그리고 커서 움직일때 스크롤 내리면 글쓰기가 정지됨. 커서를 빠르게 써서 다다다닥 해서 2초안에 다 써지게 해줘

## 사용자 정정 (원문)
> 아니 auc-docs 스킬을 그대로 쓸 수 있어?

→ superpowers가 아니라 **auc-docs 스킬을 그대로** 쓴다(위 첫 줄의 "superpowers"는 사용자가 정정함). superpowers 내용은 쓰지 않는다.

## 배경
- R27에서 auc-docs 절차를 Rust 상태 기계 + 질문 턴마다 **엄격 JSON**으로 다시 구현했고(`crates/andomi-hwpdoc/src/skill/flow.rs`, `prompts.rs`, `stream.rs`), R28이 해석을 넉넉하게 고쳤다. 사용자는 여전히 느리고 오류가 난다고 느낀다.
- 목표: Claude가 스킬을 쓰는 것과 똑같이, **`~/auc-ref/skill/auc-docs/SKILL.md`와 `reference/*.md` 원문(약 22KB)을 AI 지시문에 그대로 넣고** AI가 그 절차대로 사용자와 자유롭게 대화하게 한다(문서 종류 질문 → 한 번에 하나씩 질문 → 붙임 → 요약 확인 → 생성). 안도미 쪽 상태 기계·질문 JSON 검증은 걷어내거나 최소화한다(개인정보 질문 차단 같은 안전장치만 유지).
- 원래 스킬은 마지막에 `scripts/build_hwpx.py`(+ `yoji.py`/`gongmun.py`/`report.py`/`report_b.py`, `templates/*.hwpx`)를 실행해 HWPX를 만든다. 안도미에는 R11에서 이것을 **Rust로 바이트 동일하게 이식**해 두었다(`crates/andomi-hwpdoc/src/skill/`, `auc.rs`). 따라서 AI는 스킬이 스크립트에 넘기는 것과 같은 입력(JSON 사양)을 내고, 안도미가 Rust로 렌더한다. 스킬 원문 중 "스크립트를 실행하라", 파일 경로, 셸 명령처럼 안도미 안에서 의미 없는 부분만 짧은 덧붙임 지시로 대체(원문은 고치지 않고 그대로 포함). `check_privacy.py`도 R11/R18 Rust 검사로 대응.
- 대화 턴은 **자유 텍스트 스트리밍**(형식 오류가 원천적으로 없음), 마지막 생성 턴만 구조화 출력. 질문 턴엔 빠른 설정, 생성 턴만 강한 설정 등은 Architect가 판단.
- 원문은 빌드 때 포함(`include_str!` 등, 저장소에 사본을 두고 `~/auc-ref`와 같은지 확인하는 시험). 출처 표기.

## 속도
- 단계별 실제 지연을 잰다. 미니PC에는 SIWC 토큰이 없지만 **`codex exec`(ChatGPT 로그인, `-m <model>`, `--json`, `-o`)로 같은 계열 실제 GPT 모델을 부를 수 있다** — 안도미가 보내는 지시문/대화를 그대로 넣어 질문 턴·최종 생성의 실제 응답 시간과 답 모양을 수집하는 QA 도구(`spikes/s1s2/dev/real-model-qa.*`)를 만든다. 사용량을 아끼게 시나리오 수·출력 길이를 제한하고 결과(시간·통과/실패·실패 원인)를 파일로 남긴다. 답 원문은 저장소에 커밋하지 않는다(가짜 자료만 넣으므로 개인정보는 없지만 `.gitignore`된 폴더에).
- 목표: 질문 한 턴 체감 수 초, 최종 생성 시작까지 짧게(스트리밍으로 바로 쓰기 시작).

## QA (오류 안 나오게) — 사용자 지시: "qa는 클로드 시켜"
- **QA는 Architect(Claude)가 맡는다.** Backend는 QA 도구만 만들고(시나리오 정의·실행·결과표 출력), 실행·판정·추가 탐색 시험은 Claude가 한다.
- 실제 모델 QA: 요지·공문·보고서 A/B × (자료 충분 / 자료 부족 / "질문 없이 바로" / "모름" 답 / 붙임 있음) 등 최소 10개 시나리오를 **실제 GPT로** 끝까지 돌려 형식 오류 0건을 목표로. 실패하면 원인 고치고 다시. 결과표를 보고에.
- 기존 시험(`studio-test.mjs`, cargo test)도 통과.

## 타자 효과
- 지금: 스크롤하면 글쓰기가 멈춘다. 요구: 스크롤해도 멈추지 않고, **여러 커서가 빠르게 다다다닥 써서 2초 안에 다 써지게**(문서 길이와 상관없이 총 2초 이내, 화면 밖 부분은 즉시 채우거나 함께 진행). prefers-reduced-motion 존중. 실제 Studio 경로로 시험(스크롤 중에도 계속, 2초 이내 완료).

## 역할
- Architect(Claude): DESIGN `docs/design/r29-auc-skill-flow.md` — 대화 설계(auc-docs 원문을 지시문에 그대로 넣는 방식, 스크립트 단계 → Rust 렌더 연결), 모델·reasoning·호출 계약, 스트리밍, 타자 효과 사양, 실제 모델 QA 도구 설계와 시나리오, Backend/Frontend 파일 경계. 이후 REVIEW `docs/reports/r29-review.md`(맨 위 `Critical N · High N · Medium N · Low N`) — 실제 모델 QA 결과표를 근거로 판단.
- Backend(Codex) / Frontend(Codex): 설계대로 병렬 구현. QA 도구 코드는 Backend가 만들되 실행은 하지 않아도 된다(스모크 1회만).
- Architect QA(Claude): 구현 뒤 실제 모델 QA 도구를 직접 돌리고, 필요하면 시나리오를 늘려 끝까지 검증. 결과표 `docs/reports/r29-qa.md`(시나리오별 시간·통과/실패·원인). 코드 수정 금지.

## 환경·검증
- `AGENTS.md`. fmt, `cargo test --offline --locked`, Windows clippy `-D warnings`, `node --check`, `studio-test.mjs`, `record-intro.mjs` 깨지지 않게, 실제 모델 QA 도구 실행.

## 금지
- 커밋·푸시·태그·Release 금지. 이 파일 수정 금지. `.claude/`, `apps/desktop`, `~/auc-ref` 수정 금지. 로그인·키 방식 바꾸지 않음.
