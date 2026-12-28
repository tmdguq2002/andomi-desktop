# R31 · "요청이 잠시 많습니다" — 실제 앱 경로 원인 규명과 실제 경로 QA

## 사용자 보고 (원문, v0.1.53)
> 너 내가 qa 확실하게 하라고 했지?

화면(도티가 옮겨 적음): "AI와 문서 작성" 창, 첫 메시지 `llm wiki 교육 결과보고`를 보내자 바로 빨간 안내 **"요청이 잠시 많습니다. 몇 초 뒤 다시 시도하세요."** 질문이 하나도 나오지 않음. 사용자는 ChatGPT 유료 계정으로 로그인해 쓴다고 했다(R14 SIWC). EXAONE 키도 예전에 저장했을 수 있음(확인 필요).

## 도티가 본 코드 (가설, 확인 필요)
- 이 문구의 코드 `rate_limit`은 **API 키 경로에서만** 나온다: `spikes/s1s2/src-tauri/src/trial_ai.rs:480`(`verdict`), `:688`(`reply_status`) — HTTP 429. ChatGPT 로그인(SIWC) 경로 `account/siwc.rs:162,168`은 429를 `gpt_limit`로 바꾼다. 즉 이번 요청은 **ChatGPT가 아니라 API 키 경로(EXAONE 등)로 갔거나**, 다른 곳에서 `rate_limit`이 만들어졌다.
- `trial_ai.rs:334` `AiState::provider()`는 저장된 자격 증명을 읽지 못하면 `Provider::Exaone`으로 떨어진다. `docs_helper.rs:483,492,514,641`이 이 값을 써서 `trial_ai::document`를 부른다. 로그인 상태·저장소 형식(`load`, 311~320행)·R20에서 지운 Claude/Gemini 흔적에 따라 엉뚱한 제공자로 갈 수 있는지 확인.
- R29/R30 QA는 `codex app-server`로 모델만 불렀다 — **앱의 제공자 선택·SIWC·trial_ai 경로·오류 변환은 한 번도 실제로 돌지 않았다.** 이것이 QA 구멍이다.

## 할 일
1. **원인 규명(Architect/Claude)** `docs/reports/r31-rootcause.md`: 이 화면이 나오는 모든 경로(제공자 선택, 저장소 상태 조합, SIWC/API 키, 429/Retry-After 처리, R29 질문 턴 흐름에서 호출 횟수·동시 호출)를 file:line으로. 가장 유력한 원인과 확신도. 사용자가 확인할 것(설정 화면에서 연결된 제공자, `%LOCALAPPDATA%\kr.or.auc.andomi.spike-s1s2\ai.log` 줄)도 적는다.
2. **수정(Codex)**: 원인 수정 + 다음을 포함.
   - 화면에 **지금 어느 AI로 보내는지** 표시(예: "ChatGPT로 작성 중"), 로그인과 실제 사용 제공자가 다르면 막고 안내.
   - 429는 `Retry-After`/지수 대기로 자동 재시도(사용자에게는 진행 표시), 끝내 실패하면 제공자별 정확한 문구(ChatGPT 한도 / EXAONE 한도 / 서버 혼잡)와 [다시 시도].
   - `ai.log`에 제공자·단계·상태 코드·request id 기록(내용·토큰 제외).
3. **실제 앱 경로 QA(Claude)** `docs/reports/r31-qa.md`: 모델만이 아니라 **앱의 Rust 경로 그대로**(docs_helper → trial_ai/account → HTTP)를 돌리는 하네스를 만든다(가짜 HTTP 서버로 SIWC·EXAONE·429·Retry-After·토큰 만료·모델 목록 등 응답을 재현, 저장소 상태 조합 포함). 이 하네스가 **수정 전 코드에서 이번 화면을 재현하고 수정 후 통과**해야 한다. 실제 모델 QA(R29 도구)도 기준 15개 1회 다시.

## 환경·검증
- `AGENTS.md`. fmt, `cargo test --offline --locked`, Windows clippy `-D warnings`, `node --check`, `studio-test.mjs`. 실제 OpenAI SIWC 토큰은 없음.

## 금지
- 커밋·푸시·태그·Release 금지. 이 파일 수정 금지. `.claude/`, `apps/desktop`, `~/auc-ref` 수정 금지. 로그인 방식(SIWC) 자체를 바꾸지 않음. 토큰·키를 로그에 남기지 않음.

## 추가: 사용자 실측 (원문)
> 1. ChatGPT로 작성 중
> 2. (ai.log)
```
1798427571 stage=key_headers ms=201
1798427571 status=429 code=rate_limit_exceeded request_id=01a2baa2-fb00-7b8f-b0b3-f399e9b3d25a
1798427571 stage=chat_ai ms=204
1798427573 stage=key_headers ms=100
1798427573 status=429 code=rate_limit_exceeded request_id=01a2baa3-0297-7a19-a5fb-daef84342948
1798427573 stage=chat_ai ms=103
1798427574 stage=key_headers ms=102
1798427574 status=429 code=rate_limit_exceeded ...
1798427575 stage=key_headers ms=118
1798427575 status=429 code=rate_limit_exceeded ...
```
도티 해석(확인 필요): `key_headers`는 HEAD 기준 `trial_ai.rs:849`에서 **API 키 경로에서만** 찍힌다(SIWC는 `account::send`로 빠지고 이 줄에 오지 않음). `rate_limit_exceeded`는 OpenAI API 오류 코드 형태. 즉 화면은 "ChatGPT"라고 보여 주지만 실제로는 **OpenAI API 키 제공자(`Provider::Openai`, api.openai.com · gpt-4.1-mini)** 로 갔고, 그 키의 한도/크레딧 부족으로 100~200ms 만에 429가 나며, 1초 간격으로 4번 연속 다시 보냈다(재시도 폭주). SIWC 로그인 세션이 있는데 저장소에는 예전 OpenAI API 키가 남아 우선된 것 같다. 이 가설을 1순위로 검증하고, 화면 표시(ChatGPT 로그인 vs OpenAI API 키)를 구분하라.
