# R12 · 첫 실행 연결 방식, EXAONE 실패, 알림 방식

## 사용자 요청 (원문)
> 1. 설치 후 처음 실행시 엑사원만 api고 다른건 로그인으로
> 2. 엑사원으로 테스트 하니깐 안되는데 테스트해봐
> 3. 알림은 무엇을 도와드릴까요를 끄고 안도미만 있는 상태에서 말풍선이라던지 그런걸로 알려줘

## 도티 메모 (결정은 직접)
### 2. EXAONE 실패 (가장 먼저)
- 사용자가 0.1.30에서 EXAONE을 썼는데 안 된다고 했다. 어느 단계(키 등록 확인 / 대화·공문서 전송)에서, 어떤 문구로 실패했는지는 모른다.
- 도티가 코드에서 찾은 유력한 원인: `spikes/s1s2/src-tauri/src/trial_ai.rs`
  - 키 확인 요청 `VERIFY`가 `max_tokens: 16` + `reasoning_effort: "low"`로 간다. 추론 모델은 16토큰 안에 답을 못 끝내 `finish_reason`이 `"length"`가 되기 쉽다.
  - 그런데 `check_reply`(약 635행)는 `finish_reason == "stop"`만 받는다. 그러면 정상 키도 `invalid_response`로 거부되어 **키 등록 자체가 실패**할 수 있다. 일반 전송도 긴 추론 뒤 `length`로 끝나거나 `content`가 비고 `reasoning_content`만 있으면 같은 오류가 난다.
  - `data["model"] == "k-exaone"` 정확 일치 검사도 응답 모델명이 버전 접미사를 붙이면 실패한다.
- 공식 문서 확인: https://docs.exaone.ai/ko/docs/k-exaone (모델 `k-exaone`, OpenAI 호환, 예시 `max_tokens: 1024`, `finish_reason: "stop"`). 키 없이 호출하면 401 `invalid_api_key`(확인함).
- 해야 할 일: 실제 응답 형태(추론 필드, `length`, 모델명 변형)를 모두 받아들이도록 고치고, 키 확인은 인증 성공(200 + 정상 JSON)만으로 판단하게 한다. 사용자에게 보이는 오류 문구가 원인을 알 수 있게 구체적인지 확인.
- **실키 시험**: 사용자가 `~/.config/andomi-test/exaone.key`(권한 600)에 키를 넣으면, 그 파일을 읽어 실제 API로 키 확인·짧은 대화 1회를 시험하는 개발용 스크립트(`spikes/s1s2/dev/` 아래, 키를 출력·로그·커밋하지 않음)를 만들고 실행한다. 파일이 없으면 모의 응답 시험만 하고 "실키 미확인"으로 보고.

### 1. 첫 실행 연결 방식
- 첫 실행 화면: EXAONE은 지금처럼 API 키. GPT·Gemini·Claude는 API 키가 아니라 **각자 계정 로그인(구독)** 으로 연결.
- 참고: `~/hwpxcowork-ref` — 사용자의 Codex(ChatGPT 구독)·Claude Code(Claude 구독) CLI를 연결해 API 키 없이 쓴다. Gemini는 Gemini CLI(Google 계정 로그인) 가능성을 조사.
- 직원 PC에 무엇을 설치해야 하는지(Node, 각 CLI), 무료 계정으로 되는지(Claude Code는 유료 요금제 필요 여부 확인 필요)를 판단해 화면 안내와 보고에 적는다. 설치가 없으면 해당 선택지는 "설치 필요"로 안내.
- 원칙 유지: 공문서 도우미 전송은 제공자와 무관하게 매번 미리보기·확인. 문서 파일 경로나 다른 파일을 CLI에 넘기지 않고 보낼 글만 전달. CLI가 파일·도구를 쓰지 못하게(읽기 전용/도구 끔) 실행.
- R10의 API 키 방식(GPT·Gemini·Claude)은 로그인 방식으로 바꾸되, 필요하면 고급 설정에 남겨도 된다(판단).

### 3. 알림 방식
- 지금 알림 때 "무엇을 도와드릴까요?" 패널(`ui/trial.js` 139행 근처 home 페이지)이 열리는 것으로 보인다. 알림 때는 이 패널을 열지 말고, **안도미 캐릭터만 있는 상태에서 머리 위 작은 말풍선**으로 알린다(소리 유지, 클릭하면 패널/일정 열기, 잠시 뒤 자동으로 사라짐). Windows 토스트는 유지할지 판단.
- 잠금 상태에서 일정 제목 비노출 원칙 유지.

## 환경·검증
- `AGENTS.md`. `cargo fmt --all -- --check`, `cargo test --offline --locked`, Windows clippy `-D warnings`(zig 래퍼), `node --check`, `studio-test.mjs`, 해당 화면 Chromium 모의 시험. 프로브 `timeout 60`. 새 crate는 `cargo deny check`.

## 금지
- 커밋·푸시·태그·Release 금지. 이 파일 수정 금지. `.claude/`, `apps/desktop`, 보류된 업데이트 기능 건드리지 않음. 키를 출력·저장·커밋하지 않음.

## 끝나면 보고
항목별 완료/부분/미완료, EXAONE 실패 원인(확인/추정 구분)과 실키 시험 결과, 직원 PC 준비물, 바뀐 파일, 검증 결과, Windows 실기 확인 항목.
