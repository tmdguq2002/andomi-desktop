# R27 설계 · 묻고 → 확인 → 만들기

- 기준 코드: `f20ef69`(R26). 이 문서만 작성했고 코드는 바꾸지 않았다.
- 원문 기준: `~/auc-ref/skill/auc-docs/SKILL.md`, `reference/{gongmun,yoji,report,report_b}.md`. 충돌하면 원문이 우선한다. 의도적으로 다르게 한 것은 §10에 모았다.
- 경로 약칭: `hwpdoc/` = `crates/andomi-hwpdoc/src/skill/`, `tauri/` = `spikes/s1s2/src-tauri/src/`, `ui/` = `spikes/s1s2/ui/`, `dev/` = `spikes/s1s2/dev/`

## 1. 현재 상태와 원인

| 증상 | 코드에서 확인한 것 | 확신도 |
|---|---|---|
| 3분 이상 | `siwc.rs`의 `/responses` 요청에 `reasoning`이 없다. 공식 문서상 생략하면 보통 `medium`이다. 질문 판단과 문서 전체 작성을 한 번에 시키고, 형식 오류면 처음부터 한 번 더 호출한다 | 유력. 사용자 PC의 `ai.log`를 보지 못해 어느 단계가 긴지는 미확인 |
| 기다리는 동안 스피너만 보임 | `siwc::stream()`이 SSE 델타를 받지만 `String`에 모아 `response.completed` 뒤에야 돌려준다. 화면에는 중간 결과가 가지 않는다 | 확정 |
| 만든 뒤에 물음 | `chat::RULES`가 "첫 요청부터 초안", "문서 없이 질문만 답하지 않는다"고 지시한다. `docpanel.js`의 `questionsFor`/`showField`가 작성 뒤에 묻는다 | 확정 |
| 커서가 여러 개 안 나옴 | `studio-init.js`의 커서 수가 `ceil(글자 수/110)`이다. 화면에 보이는 본문이 110자 이하면 **항상 1개**이고, `studio-test.mjs`도 보고서에서 `checkCarets(1)`을 정답으로 둔다. 전체 재생도 최대 1.9초다 | 확정 |
| 효과가 아예 없음 | Windows의 애니메이션 효과가 꺼져 있으면 `prefers-reduced-motion` 때문에 [작성 모션 보기]가 기본으로 꺼진다. 스크롤·클릭·키 입력이 있어도 즉시 끝난다 | 가능성. 사용자 PC 설정 미확인 |

### 스트리밍을 Studio에 직접 쓰지 않는 이유

실제 Studio 번들을 Linux Chromium에서 측정했다(1080×780, 표본 4종, 같은 프레임에서 6회씩 `loadFile`).

| 항목 | 결과 |
|---|---|
| 편집기 연결 | 1,572ms |
| 첫 로드 | 403~1,491ms |
| 다시 로드 | 343~447ms |
| 다시 로드할 때 화면 | 스크롤이 525 → 0으로 돌아가고, 쪽 캔버스가 0개인 순간이 있다 |

블록마다 다시 열면 매번 깜빡이고 보던 위치를 잃는다. `applyTextCommand`는 이미 있는 문단의 글자만 바꾸므로 블록을 추가할 수 없다. 그래서 받는 동안에는 호스트 화면의 **작성 종이**에 쓰고, 완성본만 Studio에 한 번 연다(§6).

## 2. 대화 상태 기계

### 2.1 단계

```
 start ─▶ type ─▶ ask ⟲ ─▶ confirm ⟲ ─▶ draft ─▶ done ⟲(수정)
            └──── fast ("질문하지 말고 바로") ───▶ draft
```

| phase | 화면 | AI 호출 | 다음 |
|---|---|---|---|
| `type` | "어떤 문서로 만들까요?" ① 요지 ② 공문서 ③ 보고서 | **없음**(즉시) | 종류를 고르면 `ask`, fast면 `draft` |
| `ask` | 질문 하나 | 답할 때마다 짧은 호출 1회 | 물을 것이 없으면 `confirm` |
| `confirm` | "이렇게 쓰겠습니다" 요약 | 수정 요청일 때만 1회 | [이대로 만들기]면 `draft` |
| `draft` | 작성 종이에 쓰기 | 긴 호출 1회(형식 오류면 +1회) | 성공하면 `done` |
| `done` | Studio와 전달 안내 | 수정 요청마다 1회 | `done` 유지 |

### 2.2 규칙 (Rust가 강제하고 AI에 맡기지 않음)

1. **첫 질문은 항상 종류다.** 요청에 종류가 있으면 `recommended`로 표시만 한다. 감지는 키워드로 한다: `요지|한 장` → yoji, `공문|시행문|기안문|협조 요청` → gongmun, `보고` → report. 둘 이상 걸리면 추천하지 않는다.
2. **fast**는 `(질문|묻|물어보)[^.\n]{0,8}(말고|않고|없이)`로 감지하거나 [바로 만들기] 버튼으로 켠다. 종류가 있으면 바로 `draft`, 없으면 종류 질문 하나만 하고 `draft`로 간다. "바로 써 줘"만으로는 켜지 않는다.
3. **한 번에 하나.** AI 답에 질문이 여러 개면 형식 오류다.
4. **공문의 붙임.** `attach_asked=false`인데 AI가 요약을 돌려주면 요약을 버리고 고정 질문을 낸다: "첨부할 문서가 있나요? 있으면 문서 이름을 알려 주세요." 그 답을 넣고 다시 호출한다. 첫 요청에 붙임이 적혀 있어도 확인한다.
5. **요약 확인 없이 `draft`로 가지 않는다**(fast 제외). `docs_draft`는 `phase=draft`가 아니면 `invalid_input`이다.
6. **모름**은 답 `"모름"`으로 기록한다. 같은 `topic`을 다시 묻지 않으며, 문서에는 `○○`로 남고 전달 목록에 나온다.
7. AI 질문은 최대 **10개**(종류 질문 제외). 넘으면 프롬프트에 `must_summarize:true`를 넣는다. 묻지 못한 항목은 요약의 `assumed`에 보인다. 붙임 질문은 이 제한과 상관없이 한다.
8. **개인정보.** 입력이 `privacy::json`에 걸리면 보내지 않고 `auc_privacy`를 돌려주며 상태를 유지한다. 화면 문구: "이름·전화·이메일은 받지 않아요. 한글에서 직접 채우시면 됩니다."
9. AI가 개인정보를 물으면 한 번 재요청하고, 또 물으면 `must_summarize`로 넘긴다. 지금의 검사식(`chat.rs`의 `question()`)은 "이름"을 무조건 막아 **"문서 이름을 알려 주세요"도 버린다.** `topic=attachments|title`에서는 `이름`을 허용한다.
10. `confirm`에서 `네|예|좋아요|좋습니다|그대로|이대로|확인|ㅇㅇ|ok`와 전체가 일치하면(공백·문장부호 제외) 확인으로 본다. 그 밖의 글은 요약 수정 요청이다.

### 2.3 상태 JSON

상태는 Rust 순수 함수가 만들고 화면은 **내용을 해석하지 않고 보관했다가 돌려준다**. 지금처럼 화면 메모리에만 두고 저장·로그는 하지 않는다. 호출이 실패하거나 취소되면 화면은 이전 상태를 그대로 쓴다.

```json
{"v": 1, "phase": "ask", "type": "gongmun", "fast": false,
 "source": "풋살장 점검 요청 공문 써 줘 …",
 "qa": [{"topic": "receiver", "question": "수신은 어디인가요?", "answer": "체육시설 부서 세 곳"}],
 "pending": {"topic": "facts", "question": "점검 기간은 언제인가요?", "draft": ""},
 "attach_asked": false, "asked": 2, "summary": null}
```

받을 때마다 `v`, `phase`, `type`, 배열 길이(`qa` ≤ 24), 전체 글자 수를 검사한다. 어긋나면 `invalid_input`이다.

## 3. IPC 계약

모든 명령은 기존처럼 `x-andomi-host`, 창 라벨, 페이지를 검사한다. AI를 부르는 경우 동의(`consent_required`)와 `epoch` 취소 검사도 그대로 한다. capability는 바꾸지 않는다(이벤트 구독은 이미 허용됨).

| 명령·이벤트 | 상태 |
|---|---|
| `docs_flow_step` | 신규 |
| `docs_draft` | 신규. 생성·검사·HWPX까지 한 번에 처리 |
| `docs://draft` | 신규 이벤트. docpanel에만 전송 |
| `docs_ai_send` | `templateId:"polish"`만 남긴다. `conversation` 인자와 chat 분기 삭제 |
| `docs_chat_render` | 삭제(`docs_draft`로 합침) |
| `docs_ai_cancel`, `docs_ai_consent` | 그대로 |

### 3.1 `docs_flow_step`

인자: `{state: State|null, action: Action}`

```json
{"kind": "start",  "text": "…"}
{"kind": "answer", "text": "…"}
{"kind": "skip"}
{"kind": "fast"}
{"kind": "confirm"}
{"kind": "change", "text": "제목을 바꿔 줘"}
```

`start`는 `state:null`일 때만 받는다. `type` 단계의 `answer`는 `yoji|gongmun|report` 또는 사용자가 쓴 글이다. 종류를 알 수 없으면 같은 질문을 다시 돌려준다(AI 호출 없음).

결과: `{state, turn}`. `turn`은 셋 중 하나다. 필드는 항상 모두 있고, 없는 값은 빈 문자열이나 빈 배열이다.

```json
{"kind": "question", "topic": "type",
 "question": "어떤 문서로 만들까요?", "why": "종류에 따라 서식과 물어볼 내용이 달라져요.",
 "draft": "", "options": [
   {"value": "yoji", "label": "① 요지 (한 장 요약)", "recommended": false},
   {"value": "gongmun", "label": "② 공문서 (시행문)", "recommended": true},
   {"value": "report", "label": "③ 보고서 (표지+본문)", "recommended": false}]}
```

```json
{"kind": "summary", "summary": {
  "type": "gongmun", "style": "", "shape": "사장 명의",
  "shape_reason": "공사 차원의 점검 지시라서 사장 명의로 골랐어요.",
  "title": "풋살장 안전사고 발생 관련 안전점검 실시 요청",
  "dept": "안전감사팀", "sender": "안양도시공사사장",
  "receiver": "수신자참조", "receivers": ["종합운동장사업부장", "동안체육사업부장"],
  "items": [{"heading": "", "gist": "사고 발생 사실"}, {"heading": "", "gist": "점검 기간과 점검 사항"}],
  "attachments": ["안전점검표"], "approvers": ["★담당자", "안전감사팀장", "사장"], "cooperators": [],
  "unknown": ["점검 결과 제출 기한"], "assumed": ["공개구분: 공개"], "dropped": []}}
```

```json
{"kind": "ready"}
```

오류: `invalid_input`, `auc_privacy`, `auc_json`(재요청도 실패), `chat_limit`, 기존 연결·인증 코드.

### 3.2 `docs_draft`

인자: `{id, state, revise}`

- `id`: 화면이 만든 UUID. 이벤트를 요청과 짝짓는 데만 쓴다.
- `revise`: 첫 작성은 `null`(`phase=draft` 필요). 수정은 `{previous: Document, input: "…"}`(`phase=done` 필요).

결과:

```json
{"state": {"v": 1, "phase": "done"},
 "document": {"type": "gongmun"},
 "data": "<Base64 HWPX>", "start": null,
 "notes": {"decided": ["사장 명의: 공사 차원의 점검 지시"],
           "fill": ["점검 결과 제출 기한", "이름·전화·이메일", "문서번호", "시행일자"]}}
```

(`state`와 `document`는 예시에서 줄였다. 실제로는 전체가 온다.) `start`의 뜻은 R25와 같다: A형 `{section:0,paragraph:1}`, B형 `{section:1,paragraph:0}`, 그 외 `null`.

`notes`는 AI를 더 부르지 않고 만든다. `decided`는 요약의 `shape_reason`과 `assumed`, `fill`은 `unknown` + 문서에서 `○○`·`[확인]`·`미정`이 있는 칸의 항목명 + 종류별 고정 칸이다. fast에서는 `fill`을 맨 위에 보인다.

### 3.3 `docs://draft`

```json
{"id": "…", "seq": 0, "kind": "stage", "stage": "thinking"}
{"id": "…", "seq": 1, "kind": "block", "path": ["title"], "role": "title", "runs": [["안전점검 실시 요청", false]]}
{"id": "…", "seq": 2, "kind": "block", "path": ["sections", 0, "blocks", 1], "role": "circle", "runs": [["점검기간: ", true], ["2026. 1. 12.", false]]}
{"id": "…", "seq": 3, "kind": "block", "path": ["sections", 0, "blocks", 2], "role": "table", "header": ["부서", "직급"], "rows": [["기획부", "6급"]]}
{"id": "…", "seq": 4, "kind": "restart"}
```

- `stage`: `thinking`(요청 전송) → `writing`(첫 블록) → `rendering`(HWPX 생성)
- `role`: `title, subtitle, purpose, summary, receiver, heading, num, circle, square, agenda, dash, bullet, note, text, box, attachment, table`. `text`에는 `level`(0~5)이 더 있다.
- 화면은 `id`가 다르거나 `seq`가 이전 이하인 이벤트를 버린다. 이벤트는 **보여 주기용**이다. 하나도 오지 않아도 결과가 맞아야 하고, 명령이 끝난 뒤 온 이벤트는 무시한다.
- 새 권한이 필요 없고 `docs://status`와 같은 방식이라 Tauri `Channel` 대신 이벤트를 쓴다.

## 4. AI 호출 계약

### 4.1 세 가지 호출

| | 질문(`Ask`) | 작성(`Draft`) | 수정(`Revise`) |
|---|---|---|---|
| 지시문 | 공통 원칙 + 고른 종류의 질문 표 | 공통 원칙 + 고른 종류의 JSON·문체 | Draft와 같음 |
| 자료 | 오늘 날짜, `source`, `qa`, `attach_asked`, 이전 요약과 수정 요청, `must_summarize` | 오늘 날짜, 확인한 요약, `source`, `qa` | 이전 문서, 수정 요청 |
| 출력 | 질문 1개 **또는** 요약 | 문서 JSON 하나 | 전체 문서 JSON |
| `reasoning.effort` | 지원 목록에 있으면 `none` → `minimal` → `low` 순 | `low` | `low` |
| 출력 제한(키 방식) | `max_tokens` 2048 | 4096 | 4096 |
| 응답 크기 제한 | 16KiB | 128KiB | 128KiB |
| 무응답 제한 | 120초 | 300초 | 300초 |
| 입력 | 합계 16,000자 이내, 넘으면 `chat_limit` | 같음 | 같음 |

모델은 세 호출 모두 `select_model`이 고른 것(목록의 mini·instant·fast 우선)을 쓴다.

### 4.2 ChatGPT 요금제 경로의 요청 본문

[공식 제한](https://developers.openai.com/siwc/llms-full.txt)(2026-12-27 확인): `store:false`, `stream:true` 필수. `max_output_tokens`, `temperature`, `top_p`, `metadata`, `previous_response_id` 등은 쓸 수 없다. system 역할 항목은 거절되며 `instructions`를 쓴다. `reasoning`은 금지 목록에 없지만, 허용한다고 명시한 문장도 찾지 못했다.

```json
{"model": "<slug>", "instructions": "<지시문>",
 "input": [{"role": "user", "content": "<자료 JSON>"}],
 "reasoning": {"effort": "low"}, "store": false, "stream": true}
```

- 출력 길이를 API로 제한할 수 없으므로 지시문으로 줄인다("설명·울타리·들여쓰기 없는 한 줄 JSON").
- `reasoning` 지원 값은 모델마다 다르고 [지원하지 않는 값은 400](https://developers.openai.com/api/docs/guides/reasoning.md)이다. 모델 목록에 `supported_reasoning_levels`가 있으면 그 안에서 고르고, 없으면 `low`를 보낸다. 이 필드가 오는지는 **미확인**이라 없어도 동작해야 한다.
- 스트림 시작 전 400이고 코드가 `subscription_sharing_unsupported_capability`, `unsupported_value`, `unsupported_parameter` 중 하나면 `reasoning`만 빼고 **한 번** 다시 보낸다. 결과를 `ModelChoice`에 기억해 5분 캐시 동안 반복하지 않는다. 다른 오류는 재시도하지 않는다.
- `text.format`(JSON 스키마)은 이번에 쓰지 않는다. 이 경로의 지원 여부가 미확인이고 기존 형식 복구가 있다.

키 방식(EXAONE 등)은 지금처럼 비스트리밍이다. 지시문은 system, 자료는 user로 나눈다. 블록 이벤트 없이 `stage`만 온다.

### 4.3 질문 턴 출력

```json
{"ask": {"topic": "tone", "question": "요청을 '철저히 이행'처럼 강하게 쓸까요, '협조 부탁' 정도로 쓸까요?",
         "why": "문장 끝맺음이 달라져요.", "draft": "철저히 이행하여 주시기 바랍니다.", "options": ["강하게", "부드럽게"]}}
```

```json
{"summary": {"type": "gongmun"}}
```

`ask`와 `summary` 중 정확히 하나만 있어야 한다. `summary`는 §3.1과 같은 필드에서 `dropped`를 뺀 것이다.

| 검사 | 실패하면 |
|---|---|
| `question` 1~160자, `why` ≤ 80자, `draft` ≤ 300자, `options` ≤ 4개(각 40자) | `question`은 형식 오류, 나머지는 그 필드만 비움 |
| 물음표 2개 이상 | 형식 오류(여러 질문) |
| `topic`이 해당 종류의 표에 있음 | 형식 오류 |
| 이미 답했거나 "모름"인 `topic`(`facts`는 예외) | 형식 오류 |
| `summary.type`이 고른 종류와 같고, 보고서는 `style`이 a 또는 b | 형식 오류 |
| 붙임 이름이 `source`나 답에 있음(공백·부수 제외하고 비교) | 요약에서 빼고 `dropped`에 넣어 "말씀하신 적이 없어 뺐어요"로 표시 |

형식 오류는 고정 코드만 붙여 한 번 재요청한다. 거절된 답은 다시 보내지 않는다(R24와 같음).

### 4.4 `topic`과 우선순위

질문 문구와 예시는 reference의 "질문으로 확정할 것" 표를 **행 단위로 그대로** 지시문에 옮긴다. 자료로 답이 되는 행은 묻지 않는다.

| 종류 | 순서 |
|---|---|
| gongmun | `receiver, facts, title, dept, attachments, tone, emphasis, approvers, box, cooperators, disclosure, via` |
| yoji | `facts, title, date, dept, layout`(표·사진), `emphasis, label` |
| report | `purpose, facts, outline, dept, approvers, table, emphasis, photo, disclosure` |
| report B형 추가 | `agenda, summary, subtitle, title_emphasis` |

- `via`는 원문에 "보통 없음"이므로 자료에 경유 이야기가 있을 때만 묻는다.
- 모양(A/B형, 발신명의, 표 위주)은 묻지 않고 AI가 원문 기준으로 골라 `shape`와 `shape_reason`에 적는다. 사용자가 말한 모양이 우선이다.
- 요지에 주제가 둘 이상이면 `layout` 질문으로 "요지를 따로 만들까요?"를 묻는다.

### 4.5 작성 지시문: 지금 `RULES`와 원문의 차이

생성기(`gongmun.rs`, `pages.rs`)는 원문 기능을 이미 지원한다. 빠진 것은 대부분 지시문이다.

| 원문 | 지금 `RULES` | 조치 |
|---|---|---|
| 질문 표 4종, 요약 확인, 합리화 차단 표 | 없음 | 질문 지시문에 추가 |
| 협조: 공문 3칸, **보고서 6칸** | 모두 3명 이내 | 보고서는 6명 |
| 강조 `[문구, true]` | 없음 | 4종 모두 추가 |
| 공문 `box`, `via`, `disclosure`, 하위 5단계·14개 | 없음(`sub`만) | 추가 |
| 공문 문체: 배경→요청→협조 순서, `관련: …`, 금액 병기, 쌍점 규칙, 짧으면 한 문단 | "정중한 합니다체"만 | 추가 |
| 요지 `label`, `note`, `photo`, `항목명 : 내용` | 일부만 | 추가 |
| 보고서 `when`, `photo`, 두 줄 이내, 소제목 되풀이 금지 | 없음 | 추가 |
| B형 부제목·제목 강조·`[안건N]` 직접 쓰기 | 일부만 | 추가 |

- 고른 종류의 지시만 보낸다. 네 종류를 모두 보내는 지금보다 짧다.
- 최상위 `questions`는 없앤다. 오면 버린다.
- **확정 값은 코드가 덮어쓴다**(`flow::pin`). 요약에서 확인받은 `type, style, title, dept, sender, receiver, receivers, attachments, approvers, cooperators`를 AI 답 위에 다시 넣는다. 제목이 강조 목록이면 이어 붙인 글이 요약과 같을 때 강조를 살린다. fast와 수정에서는 덮어쓰지 않는다. 단, fast에서 `source`에 없는 붙임은 뺀다.

## 5. 스트리밍과 형식 복구

```
SSE delta ─▶ siwc::stream(on_text) ─┬─▶ String(지금과 같음) ─▶ chat::parse ─▶ pin ─▶ render ─▶ 결과
                                    └─▶ BlockStream ─▶ 개인정보 검사 ─▶ docs://draft
```

- `BlockStream`(신규, 순수 Rust)은 델타를 받아 **완성된 블록만** 내보낸다. 글자 단위로 보내지 않는 이유는 이스케이프가 중간에 잘리는 문제와, 완성된 표·문장이어야 개인정보 검사가 정확하다는 점이다. 글자 단위 효과는 화면이 만든다.
- 표준 키만 알아본다. `items`, `content` 같은 별칭은 조용히 건너뛰고 `chat::parse`가 나중에 처리한다. 앞에 설명문이나 울타리가 있어도 첫 `{`부터 읽는다.
- `BlockStream`은 오류를 내지 않는다. 이해하지 못하면 내보내기를 멈출 뿐이고 **최종 판정은 항상 `chat::parse`가 한다.** R24 복구와 충돌하지 않는 이유다.
- 블록이 개인정보 검사에 걸리면 그 블록부터 모두 멈춘다. 최종 결과는 지금처럼 `auc_privacy`다.
- 형식 오류(`auc_json*`)로 재요청하면 `restart`를 보낸다. 화면은 종이를 지우지 않고, 같은 `path`의 글이 같으면 그대로 두고 다르면 즉시 바꾼다. 두 번째 답에 없는 블록은 완성본으로 바뀔 때 사라진다.
- HWPX 생성에서 난 `auc_json*`도 같은 재요청 대상에 넣는다(지금은 바로 실패). 재요청은 합쳐서 한 번이다.
- 취소: `on_text`와 SSE 줄마다 `active()`를 검사해 거짓이면 연결을 끊고 `cancelled`를 돌려준다.

### 로그 (`ai.log`, 기존 `stage=… ms=…` 형식)

기존 단계(`account, models, headers, headers_to_delta, response_total, format_retry, hwpx`)는 유지한다. `document_ai`는 `flow_ask`, `draft_ai`, `revise_ai`로 나누고, `draft_first_block`(전송 → 첫 블록), `effort_rejected`를 추가한다. 내용·질문·토큰은 기록하지 않는다.

## 6. 작성 종이와 여러 커서

### 6.1 화면 순서

1. 질문과 요약은 지금의 큰 `#ai` 모달에서 한다. 좁은 창의 하단 대화 띠는 90~128px라 질문 카드와 요약이 들어가지 않는다.
2. [이대로 만들기]를 누르면 먼저 미저장 변경을 확인한다(`discard()`). **지금은 AI가 끝난 뒤 묻기 때문에** 거절하면 기다린 결과를 잃는다.
3. 모달을 닫고 대화를 옆(좁으면 아래)에 붙인 뒤, `#workspace`에 `#draft-sheet`를 띄운다. 뒤에서는 지금처럼 빈 Studio를 준비한다.
4. 요약에서 확정된 글(제목, 수신, 발신, 절 제목, 붙임)을 **즉시** 여러 커서가 쓰기 시작한다. AI가 생각하는 동안에도 확인받은 내용이 써지므로 빈 화면이 없다.
5. 블록 이벤트가 오면 해당 자리에 이어 쓴다.
6. 결과가 오면 남은 글을 1.2초 안에 마저 쓰면서 동시에 Studio에 완성본을 연다. 둘 다 끝나면 바꾼다.
7. 실패·취소하면 종이를 치우고 원래 문서나 홈으로 돌아간다. 상태는 `draft` 직전의 `confirm`으로 돌려 [이대로 만들기]를 다시 누를 수 있게 한다.

상태 문구: `thinking` "확인한 내용으로 쓰는 중…", `writing` "본문을 쓰는 중…", `rendering` "한글 문서로 만드는 중…". 옆에 경과 초를 보인다.

### 6.2 커서 사양

| 항목 | 값 |
|---|---|
| 모양 | 2px 세로 캐럿 + **마우스 화살표**. 사용자가 말한 것이 "마우스가 여러 개"다. 색은 커서마다 다르게 |
| 개수 | 대기 글이 있으면 최대 5개(창 폭 1300px 미만 4개). 서로 다른 블록을 맡는다 |
| 속도 | 커서당 초당 30자(±20%). 대기 글이 200자를 넘으면 45자 |
| 단위 | `Intl.Segmenter` 글자 단위. `requestAnimationFrame`의 경과 시간으로 계산 |
| 표 | 칸 하나가 작업 하나라 여러 칸을 동시에 쓴다 |
| 글이 없을 때 | 마지막 자리에서 깜빡인다. 2개까지 남긴다 |
| 자동 스크롤 | 가장 아래 커서가 보이게 따라간다. 사용자가 스크롤하면 멈춘다 |
| 창이 가려짐 | `visibilitychange`에서 대기 글을 즉시 채운다 |
| 모션 끔 | 커서 없이 블록이 통째로 나타난다. 스트리밍은 유지 |
| 접근성 | 종이는 `aria-hidden`. 상태 문구만 `role="status"`로 읽는다 |

종이는 A4 비율의 흰 바탕에 종류별 모양(대제목 상자, 기호, 표 테두리)을 CSS로 흉내 낸다. 글은 `textContent`로만 넣는다. 미리보기이므로 쪽 나눔과 결재란은 맞추지 않는다.

[작성 모션 보기]는 유지한다. OS의 동작 줄이기 때문에 꺼져 있으면 옆에 "Windows 애니메이션 효과가 꺼져 있어 꺼 두었어요"를 보인다. 저장된 사용자 선택이 있으면 그것을 따른다.

### 6.3 Studio 안의 글씨 효과

| 경우 | 완성본을 연 뒤 |
|---|---|
| 종이에 블록이 1개 이상 써졌음 | `andomi-show-body`만. 같은 글을 두 번 쓰지 않는다 |
| 블록이 없었음(키 방식), 수정 요청 | 강화한 `andomi-writing-body` 또는 `andomi-writing` |

강화 내용(`studio-init.js`의 `writing()`):

- 커서 수: `min(줄 묶음 수, clamp(ceil(글자 수/45), 3, 6))`. 줄 묶음이 3개 이상이면 **최소 3개**다.
- 재생 시간: `clamp(가장 긴 커서의 글자 수 × 24ms, 2200, 3600)`
- 캐럿 색 `#7533eb`는 유지한다(시험이 이 색을 찾는다). 화살표는 다른 색으로 캐럿 오른쪽 아래에 둔다.
- 입력·스크롤하면 즉시 끝나는 동작과 15초 안전 해제는 유지한다. 단, 편집기를 연 직후 300ms 안의 `scroll`·`resize`는 배치 변화로 보고 무시한다. `pointerdown`·`keydown`·`wheel`은 언제나 끝낸다.

### 6.4 질문·요약·전달 화면

- 질문 카드: 질문, 이유(작은 글씨), 선택지 버튼, 제안 초안이 있으면 [이대로], [모름], [바로 만들기]. 입력란은 항상 열려 있다. `recommended`는 "추천" 표시와 첫 포커스를 받는다.
- 요약 카드 제목은 "이렇게 쓰겠습니다". 고른 모양과 이유, 제목, 수신, 항목 요지, 붙임(없으면 "없음"), 결재선, 모르는 것, 기본값으로 둔 것을 표로 보인다. 버튼은 [이대로 만들기]와 입력란(바꿀 내용)이다.
- 전달 메시지: "제가 정한 부분"(`decided`), "한글에서 채울 칸"(`fill`), 요청에 없던 숫자가 있으면 "확인할 값". 마지막 것은 기존 `numbers()`를 **질문이 아니라 목록**으로 쓰며, 비교 대상은 `source`와 모든 답이다.
- 삭제: `questionsFor`, `showField`, `skipped`, `pendingFields`, `focusField`, 하단 `#fill`. `#chat-skip`은 [모름]으로 바꾼다.

## 7. 파일 경계

### Backend (Codex)

| 파일 | 작업 |
|---|---|
| `hwpdoc/flow.rs` (신규) | 상태 기계. `plan(state, action) -> Local(turn) \| Ask(prompt)`, `accept(state, reply)`, `pin`, `notes` |
| `hwpdoc/prompts.rs` (신규) | 질문·작성 지시문(종류별) |
| `hwpdoc/stream.rs` (신규) | `BlockStream` |
| `hwpdoc/chat.rs` | `RULES`·`questions` 제거. `parse`, `parse_or_retry` 유지 |
| `hwpdoc/mod.rs`, `tests.rs` | 모듈 등록, 시험, `flow-*.json` 표본 |
| `tauri/docs_helper.rs`, `main.rs` | 새 명령 2개, 이벤트, `docs_chat_render` 삭제 |
| `tauri/trial_ai.rs` | `Limits`에 호출 종류를 명시(지금은 `chars == DOCUMENT.chars`로 구분), 지시문·자료 분리, `on_text` 전달 |
| `tauri/account.rs`, `account/siwc.rs` | `instructions`, `reasoning`, 400 대체, `stream(on_text)`. 로그인·토큰 코드는 건드리지 않는다 |
| `docs/docs-helper.md` §7·§8 | 새 흐름과 IPC |

순수 로직은 반드시 `andomi-hwpdoc`에 둔다. `andomi-spike-s1s2` 시험은 이 서버에서 `glib-sys` 때문에 빌드되지 않아 Windows CI에서만 돈다.

### Frontend (Codex)

| 파일 | 작업 |
|---|---|
| `ui/docpanel.{html,js,css}` | 질문·요약·전달 화면, 새 IPC, 작성 뒤 질문 삭제 |
| `ui/draft-sheet.{js,css}` (신규) | 작성 종이와 커서. IPC를 모르는 모듈: `open(summary)`, `block(event)`, `restart()`, `finish()`, `close()` |
| `tauri/docs_helper/studio-init.js` | §6.3. **이 파일만 `tauri/` 아래에서 Frontend 담당** |
| `dev/docpanel-stub.js`, `studio-test.mjs`, `record-intro.mjs` | 새 표본과 시험 |

### 맞물리는 지점

1. 계약은 §3이다. 바꿔야 하면 한쪽에서 임의로 바꾸지 말고 Architect에 알린다.
2. Backend가 **먼저** 표본 생성 시험을 넣는다. `ANDOMI_HWPDOC_SAMPLES`에 `flow-{gongmun,yoji,report,report_b,fast,retry}.json`을 만든다.

```json
{"steps": [{"action": {"kind": "start", "text": "…"}, "result": {"state": {}, "turn": {}}}],
 "events": [{"after": 0, "event": {"seq": 0, "kind": "stage", "stage": "thinking"}}],
 "draft": {"state": {}, "document": {}, "data": "…", "start": null, "notes": {}}}
```

`result`, `event`, `draft`는 명령이 쓰는 **같은 조립 함수**의 출력이어야 한다(R25 리뷰 M3). `after`는 앞 이벤트 뒤 지연(ms)이다. 스텁은 이 파일을 재생하고, `action`이 표본과 다르면 `stub_contract`로 실패한다.

3. 기존 `chat-*.json` 표본은 새 시험으로 모두 옮긴 뒤 지운다.

## 8. 시험 목록

### 8.1 `cargo test -p andomi-hwpdoc` (Linux에서 실행 가능)

| # | 확인 |
|---|---|
| F1 | 요청에 "공문"이 있어도 첫 턴은 종류 질문이고 gongmun이 추천이다. AI 프롬프트가 만들어지지 않는다 |
| F2 | fast + 종류 → 바로 `ready`. fast + 종류 없음 → 종류 질문 하나 뒤 `ready`. "바로 써 줘"만으로는 fast가 아니다 |
| F3 | 공문에서 붙임을 묻기 전 요약 → 붙임 질문으로 바뀐다. "문서 이름" 문구가 개인정보 검사에 걸리지 않는다 |
| F4 | `confirm` 없이 `docs_draft` 조립 → `invalid_input` |
| F5 | 질문 2개, 모르는 topic, 반복 topic, `ask`+`summary` 동시 → 재요청 1회, 두 번째도 실패하면 `auc_json`이고 상태는 그대로 |
| F6 | 전화번호가 든 답 → `auc_privacy`, 상태 유지, 프롬프트 없음. AI가 전화번호를 물음 → 재요청 뒤 요약 |
| F7 | 사용자가 말하지 않은 붙임 → `dropped` |
| F8 | "모름" → 다시 묻지 않고 `unknown`과 `fill`에 나온다 |
| F9 | 질문 10개 뒤 `must_summarize`. 붙임은 그래도 묻는다 |
| F10 | AI가 제목·수신·붙임을 바꿔 답해도 `pin` 뒤에는 요약 값이다. B형 제목 강조는 유지 |
| F11 | 지시문에 고른 종류의 reference 표 항목이 모두 있고 다른 종류의 JSON 예시는 없다 |
| B1 | `BlockStream`: 문서 4종을 1글자, 7글자, 전체 단위로 나눠 넣어도 같은 블록 순서. `\n`, `\"`, `\uXXXX` 중간 분할 포함 |
| B2 | 앞 설명문·울타리, 별칭 키, 잘린 JSON → 패닉·오류 없음. 최종 `chat::parse` 결과는 스트림과 무관 |
| B3 | 전화번호 블록부터 이벤트가 멈춘다. `성명` 열이 있는 표는 완성된 뒤 판정한다 |
| B4 | 표본 생성: §7의 `flow-*.json` 6개. 문서는 `render_with_start`를 통과 |

### 8.2 Windows CI (`andomi-spike-s1s2`, 가짜 서버)

`/responses` 호출 부분을 주소를 받는 함수로 떼어 `TcpListener` 가짜 SSE 서버로 시험한다. 실제 OpenAI는 부르지 않는다.

| # | 확인 |
|---|---|
| S1 | 요청 본문: `instructions`, `store:false`, `stream:true`, `reasoning.effort`가 있고 `max_output_tokens`·system 항목이 없다 |
| S2 | 델타를 지연해 보낼 때 `on_text`가 `completed`보다 먼저, 조각마다 불린다 |
| S3 | 400 `unsupported_value` → `reasoning` 없이 1회 재전송하고 다음 요청도 뺀다. 401·429는 재전송하지 않는다 |
| S4 | 스트림 중 취소 → 다음 줄에서 `cancelled`, 연결 종료 |
| S5 | 진행 이벤트만 오는 긴 침묵은 유지, 완전한 침묵은 `ai_timeout`(기존 시험 유지) |
| S6 | 중간에 끊긴 스트림 → 이벤트가 나갔어도 결과는 `stream_interrupted` |

### 8.3 `studio-test.mjs` (실제 화면 코드 + 실제 Studio 번들 + Rust 표본)

| # | 확인 |
|---|---|
| U1 | 종류 → 질문 → 붙임 → 요약 → 생성 전체. 요약 확인 전 `docs_draft` 호출이 **0회** |
| U2 | 질문은 한 번에 하나이고 질문·입력란이 `elementFromPoint`로 보인다. 960×600(배율 1, 1.5)과 1100×728 |
| U3 | [이대로], [모름], [바로 만들기], 요약 수정이 올바른 `action`을 보낸다 |
| U4 | **첫 블록을 2초 늦춘 상태**에서 확인 후 700ms 안에 서로 다른 줄의 커서가 3개 이상이고, 300ms 간격 두 장에서 각 줄의 글자가 늘어난다 |
| U5 | 결과가 오기 전에 본문 블록 글이 종이에 보인다 |
| U6 | 커서가 막 나타난 글자 오른쪽 3px 안에 있다(종이와 Studio 모두) |
| U7 | 완성 뒤 표시 쪽: 보고서 A·B는 2, 요지·공문은 1. 확대율 검사(`checkZoom`) 유지 |
| U8 | 동작 줄이기 → 커서 0개, 블록과 최종 문서는 정상. 체크하면 커서가 나온다 |
| U9 | `restart` 표본: 종이가 비지 않고 최종 문서가 맞다 |
| U10 | 이벤트 0개(키 방식) → 최종 문서가 열리고 Studio 커서가 3개 이상 |
| U11 | 다른 `id`, 거꾸로 온 `seq`, 끝난 뒤 온 이벤트 무시 |
| U12 | 취소·오류·잠금(`docs://cleared`) → 종이가 사라지고 이전 문서와 상태 유지. 잠금은 상태까지 지움 |
| U13 | 미저장 변경 확인이 `docs_draft` **전에** 뜨고, 거절하면 호출하지 않는다 |
| U14 | 완성 뒤 질문이 나오지 않고 전달 목록만 보인다. 수정 요청은 `revise`로 간다 |

기존 다듬기·점검·저장·일정 시험은 그대로 통과해야 한다. CI의 이 단계 제한이 2분이므로 표본 지연은 필요한 곳(U4)만 길게 둔다.

### 8.4 시험이 결함을 잡는지 확인 (R25 교훈)

IPC 모양이 바뀌므로 옛 코드에서 실패하는 것은 증거가 되지 않는다. 새 코드에서 아래를 하나씩 되돌려 **해당 시험이 실패하는지** 확인하고 결과를 보고한다: 종류 질문 건너뛰기(F1·U1), 붙임 강제 제거(F3), 커서 1개로 제한(U4·U10), 블록 이벤트 무시(U5), `pin` 제거(F10).

### 8.5 `record-intro.mjs`

작성 장면은 22초 지점에서 끝나야 한다(`hold(22)`). 요청 입력 → 종류 클릭 → 질문 하나 답 → 요약 확인 → 작성 종이의 여러 커서 → 완성본 순서로 맞추고, 전체 1,560프레임은 유지한다.

### 8.6 시험으로 확인할 수 없는 것

실제 ChatGPT의 질문 품질과 시간, `reasoning` 허용 여부, WebView2 화면은 배포 뒤 사용자 PC에서만 확인된다. 그 전에는 "시험 통과, 실기 확인 전"으로 보고한다. 확인 순서: "풋살장 안전점검 요청 공문 써 줘"로 한 번 끝까지 진행 → `ai.log`에서 `flow_ask`, `headers_to_delta`, `draft_first_block`, `draft_ai`, `effort_rejected` 확인.

## 9. 목표

| 구간 | 목표 | 근거 |
|---|---|---|
| 종류 질문 | 체감상 즉시 | AI 호출 없음 |
| [이대로 만들기] → 첫 글자 | 0.7초 이내 | 확정된 요약을 먼저 씀(U4) |
| 결과 수신 → Studio 표시 | 3초 이내 | 재로드 실측 약 0.4초 + 너비 맞춤·본문 이동 |
| 질문 턴, 최종 생성 시간 | 값을 약속하지 않음 | 실제 모델로 측정하지 못했다. 배포 뒤 로그로 판단 |

## 10. 원문과 다르게 한 것, 하지 않는 것

| 항목 | 이유 |
|---|---|
| 질문 10개 제한 | 원문에는 제한이 없다. 공문 표가 12행이라 끝없이 이어질 수 있다. 남은 항목은 요약에서 확인받는다 |
| 종류 추천을 키워드로 판단 | 원문은 요청에 적힌 종류를 추천하라고만 한다. AI 없이 바로 보여 줄 수 있다 |
| 자료는 대화 입력만 | 원문은 PDF·HWPX도 받는다. 파일 첨부는 이번 범위가 아니다 |
| 다음 질문 미리 만들기 | 앞 답에 따라 질문이 바뀌어야 하므로 하지 않는다 |
| 키 방식 스트리밍 | 사용자 경로는 ChatGPT다. 키 방식도 새 흐름과 커서 효과는 받는다 |
