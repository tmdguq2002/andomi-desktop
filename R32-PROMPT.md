# R32 · R31 2차 QA에서 남은 3건

## 근거
`docs/reports/r31-qa2.md`(Claude, 커밋 a5f255b): 통과 91 · 실패 6. 남은 실패는 R31 리뷰 M2·L1·L2.

## 고칠 것
1. **M2 재시도 버튼 대기 시간** (4건): 화면(`ui/docpanel.js:421`)과 앱 내부(`src/trial_ai.rs:544`)가 각각 15초 고정. 서버 `Retry-After`를 `limited_until`에 반영하고, 오류와 함께 남은 초를 화면에 넘겨 카운트다운을 맞춘다. 다시 보내도 남은 시간을 새로 시작하지 않게. `exaone_day_limit`·`openai_quota`(하루 한도·잔액 부족)에는 카운트다운 버튼을 붙이지 않고 무엇을 하면 되는지 안내.
2. **L1 새 EXAONE 키 등록 후 이전 키 차단 남음**: `store_key`(`:466`)와 `delete`(`:493`)에서 `limited_until`을 비운다(차단은 제공자+키 기준).
3. **L2 ChatGPT 일시 429를 "사용 한도 도달"로 안내**: `subscription_sharing_usage_limit_exceeded`만 `gpt_limit`, 나머지 429는 "ChatGPT 요청이 잠시 많습니다"용 별도 코드(`src/ai_http.rs:126`, `src/account/siwc.rs:186,192`, 화면 문구).
- 각 항목은 Claude의 `spikes/s1s2/dev/app-path-qa.mjs` 해당 시나리오가 통과해야 한다. 그 하네스를 돌려 확인.

## 검증·금지
- `AGENTS.md`: fmt, `cargo test --offline --locked`, Windows clippy `-D warnings`, `node --check`, `studio-test.mjs`, `app-path-qa.mjs`.
- 커밋·푸시 금지. 이 파일·`docs/reports/*`·QA 하네스 수정 금지. 로그인 방식 바꾸지 않음.

## 보고
항목별 원인·수정(file:line), 하네스 결과, 미해결만 짧게.
