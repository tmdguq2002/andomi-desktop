# R18 · 제출 전 점검과 빈칸(○○) 규칙

요구 사항은 저장소 루트의 `R18-PROMPT.md`를 따른다. 이 문서는 Backend와 Frontend가 나눠 구현할 계약이다. 두 담당은 §3(IPC)만 공유하고, 상대 파일은 고치지 않는다(§8).

## 1. 결정

| 항목 | 결정 | 이유 |
|---|---|---|
| 점검 위치 | `crates/andomi-hwpdoc/src/check/` 새 모듈. 순수 함수 `check(bytes) -> Report` | 바이트만 받으므로 Linux에서 시험할 수 있다. Tauri·파일·네트워크·Python을 쓰지 않는다 |
| 문서 읽기 | XML 정규식 대신 기존 `open()`으로 `DocumentCore`를 열어 순회 | 편집기와 같은 엔진이라 구역·문단 번호가 맞는다. HWP도 함께 된다 |
| 결과 화면 | 모달이 아닌 오른쪽 패널 | 목록을 보면서 편집기에서 고쳐야 한다 |
| 자동 점검 | **새 작성본을 연 직후**와 **저장 직후**에 조용히 실행하고 버튼에 개수만 표시. 패널은 자동으로 열지 않음 | 작성 모션은 편집기 `resize`에 멈추므로(`studio-init.js`의 `writing`) 패널을 열면 모션이 끊긴다 |
| 저장 차단 | 하지 않음 | 점검은 무늬 찾기라 틀릴 수 있다. 저장을 막지 않고 알리기만 한다 |
| 자동 수정 | 하지 않음. 바꿀 말만 제안 | 요구 범위 밖이고, 문맥을 모르는 치환은 위험하다 |
| 빨간 ○○ | AI가 색을 지정하지 않고, 생성기가 완성된 XML의 `○○`를 찾아 빨간 글자로 나눔 | 요지·보고서·공문, 표 칸, 결재란까지 한 곳에서 처리한다 |

### 실제 번들로 확인한 것 (rhwp v0.9.2, Chromium 1255)

- 편집기 SDK에 `focusTarget`이 이미 있다. 본문 문단 전체를 선택하고 화면 가운데로 스크롤한 뒤 `{focused, page}`를 돌려준다.
- 대상은 **구역 바로 아래 문단**뿐이다. `length`가 현재 글자 수와 정확히 같아야 하고 4,000 이하여야 한다. 다르면 `TARGET_NOT_FOUND`가 난다.
- 표가 든 문단(글자 수 0)으로도 이동된다. 다만 캐럿이 표 끝에 놓여, 긴 표에서는 해당 칸이 화면 밖일 수 있다. 칸 안으로 직접 이동하는 호출은 공개돼 있지 않다.
- 이동과 `exportHwpx`는 `changeSeq`·`dirty`를 바꾸지 않는다. 직접 타자는 `changeSeq`를 올린다. `notifySaved`는 `changeSeq`를 그대로 둔다.
- 빨간 `○○`를 선택하거나 지우고 값을 입력하면 앞 글자의 검은색을 따른다. 채운 뒤 색을 되돌리는 기능은 필요 없다.

## 2. 점검 모듈 (Rust)

### 2.1 파일과 자료형

```
crates/andomi-hwpdoc/src/check/mod.rs    자료형, check(), 문서 순회, 집계
crates/andomi-hwpdoc/src/check/text.rs   개인정보·끝맺음·이모지·빈칸
crates/andomi-hwpdoc/src/check/sums.rs   표 합계 검산
crates/andomi-hwpdoc/src/check/tests.rs
```

`lib.rs`에는 `pub mod check;`만 더한다. `skill/privacy.rs`는 AI 전송·생성 차단용이고 결과가 `bool`이므로 고치거나 재사용하지 않는다.

```rust
pub fn check(bytes: &[u8]) -> Result<Report, Error>;   // Error는 기존 crate::Error

pub struct Report { pub items: Vec<Item>, pub fix: usize, pub review: usize,
                    pub unfilled: usize, pub truncated: bool }
pub struct Item {
    pub kind: Kind,            // Rrn, Mobile, Email, Sum, Ending, Emoji, Unfilled
    pub severity: Severity,    // Fix, Review
    pub at: At,
    pub before: String,        // 앞 문맥, 최대 16자
    pub text: String,          // 걸린 조각, 최대 40자
    pub after: String,         // 뒤 문맥, 최대 16자
    pub count: usize,          // 이 항목이 묶은 개수, 1 이상
    pub suggestion: Option<&'static str>,
    pub sum: Option<Sum>,      // { written: String, added: String }
}
pub struct At {
    pub section: usize, pub paragraph: usize,  // 구역 바로 아래 문단
    pub length: usize,                         // 그 문단의 text.chars().count()
    pub part: Part,            // Body, Table, Textbox, Note, Header, Footer
    pub cell: Option<(u16, u16)>,              // 가장 바깥 표의 행·열, 0부터
    pub movable: bool,
}
```

- `movable`은 `length <= 4000`이고 `part`가 머리말·꼬리말이 아닐 때만 참이다.
- `items`는 고칠 것 먼저, 그 안에서는 문서 순서다. 최대 200개만 담고 넘으면 `truncated = true`로 한다. `fix`·`review`·`unfilled`는 자르기 전 값이다.
- `fix`·`review`는 항목 수다. `unfilled`는 `Unfilled` 항목들의 `count` 합이다.
- 로그를 남기지 않는다. 오류에도 문서 글을 넣지 않는다.

### 2.2 순회

`sections → paragraphs`에서 문단 글을 검사하고 그 문단의 `controls`로 내려간다.

| 컨트롤 | 내려갈 곳 | `part` |
|---|---|---|
| `Table` | `cells[].paragraphs`, `caption` | Table (캡션은 `cell: None`) |
| `Shape` | `drawing().text_box.paragraphs`, `Group`의 자식 | Textbox |
| `Footnote`, `Endnote` | `paragraphs` | Note |
| `Header`, `Footer` | `paragraphs` | Header, Footer |

- 중첩돼도 `section`·`paragraph`·`length`·`cell`은 가장 바깥 것을 유지한다.
- 재귀는 16단계에서 멈춘다.
- 숨은 설명, 메모, 그림 속 글자는 검사하지 않는다.
- CI가 `rhwp::renderer` 문자열을 금지하므로 쪽 번호는 구하지 않는다. 쪽은 `focusTarget` 결과로 화면에 표시한다.

### 2.3 글 규칙

Rust `regex`에는 앞뒤 보기가 없다. 숫자 경계는 `privacy.rs`처럼 일치한 자리의 앞뒤 글자를 따로 확인한다.

| 종류 | 조건 | 심각도 | 제안 |
|---|---|---|---|
| `rrn` | `\d{6}\s?[-–]\s?[1-8]\d{6}`, 앞뒤가 숫자가 아니고 월 01~12, 일 01~31 | 고칠 것 | 지우거나 생년월일만 남기세요 |
| `rrn` | 붙임표 없는 13자리, 위와 같은 날짜·성별 자리 조건 | 살펴볼 것 | 주민등록번호인지 확인하세요 |
| `mobile` | `01[016789]` + 3~4자리 + 4자리(구분은 `-`, `.`, 공백 또는 없음), `+82 10…` | 살펴볼 것 | 공개해도 되는 번호인지 확인하세요 |
| `email` | `privacy.rs`와 같은 전자우편 무늬 | 살펴볼 것 | 공개해도 되는 주소인지 확인하세요 |
| `ending` | 아래 표 | 고칠 것 | 아래 표 |
| `emoji` | 아래 설명 | 고칠 것 | 지우세요 |
| `unfilled` | 아래 설명 | 살펴볼 것 | 값을 채우거나 항목을 지우세요 |

**주민등록번호 가림**: `text`, `before`, `after`를 만들기 전에 문단 안의 모든 `rrn` 일치를 `900101-1******`로 바꾼다. 뒤 6자리는 IPC로 나가지 않는다. 사무실 전화(031 등)는 시행문에 필요한 정보라 찾지 않는다.

**끝맺음** (`tools/style_rules.json`에서 끝맺음만 추림)

| 무늬 | 제안 |
|---|---|
| `기대된다`, `기대됩니다`, `기대됨`, `전망된다`, `전망됩니다` | ‘~한다’, ‘~할 수 있다’ 또는 ‘향상’, ‘확산’ 같은 명사형으로 |
| `시사하는 바가 크`, `주목할 만하` | 결론을 바로 쓰세요 |
| `라고 할 수 있(다\|음\|습니다)`, `라고 볼 수 있(다\|음\|습니다)` | ‘~이다’로 바로 쓰세요 |

- 끝맺음은 계획서·보고서 규칙이다. 시행문이면 건너뛴다. 공백을 뺀 문단 중 `수신`으로 시작하는 것과 `끝.`으로 끝나는 것이 모두 있으면 시행문으로 본다.
- 비유, 번역 투, 꾸밈말, 느낌표 등 나머지 규칙은 넣지 않는다. 요청 범위 밖이고 오탐이 많다.

**이모지**: `U+1F1E6–1F1FF`, `U+1F300–1FAFF`, `U+FE0F`가 바로 뒤에 붙은 글자, 그리고 `✅ ❌ ❗ ❓ ⭐ ✨ ⚡ ⛔`. 참고 도구의 넓은 범위는 공문서에 흔한 `☎ ☞ ✓`까지 잡으므로 쓰지 않는다. `★ ☆ ❍ ※ □ ○ ☎ ☞ ✓ ✔`는 걸리지 않아야 한다(`❍`, `★`는 내장 서식에 있다). 한 문단의 이모지는 한 항목으로 묶는다.

**채우지 않은 자리**

- `○{2,}` 한 덩어리를 1개로 센다.
- `\[[^\]\n]{0,14}확인\]`
- 홑 `○`는 바로 뒤가 `. 월 일 시 분 명 원 건 %`일 때만 센다. 문단 첫 글자(앞 공백 제외)의 홑 `○`는 글머리이므로 뺀다.
- 한 문단의 것은 한 항목으로 묶고 `count`에 개수를 넣는다. `text`는 첫 번째 조각이다.
- 서식에 들어 있는 `031-389-○○○○`, `○○부-○○`도 센다. 실제로 채워야 하는 자리다.
- `홍○○`처럼 일부러 가린 이름도 걸린다. `총○○명`과 구별할 수 없어 살펴볼 것으로 둔다.

### 2.4 표 합계 검산

틀렸다고 단정하지 않는다. 검산할 수 없으면 아무것도 내지 않는다. 모든 표(중첩 포함)에 적용한다.

1. **머리 행**: 0행부터 0행 칸의 최대 `row_span`만큼. `2025`, `2026` 같은 연도 머리를 더하지 않기 위해 0행은 항상 머리로 본다.
2. **합계 이름**: 공백을 뺀 칸이 `^(합계|총계|소계|계)(\(.*\))?$`.
3. **값**: `[-△▲]?[\d,]+(\.\d+)?` 뒤에 단위(`원 천원 만원 백만원 억원 명 건 개 회 대 부 시간 %`)를 허용한다. `△`·`▲`는 음수다. 빈 칸과 `-`는 0이며 더할 값의 개수에는 넣지 않는다. `f64` 대신 소수 자릿수를 맞춘 `i128`로 계산한다.
4. **합계 행**: 첫 숫자 칸보다 왼쪽에 합계 이름이 있는 행이다. 숫자 열마다 위쪽 본문 행을 더한다.
5. **합계 열**: 머리 행에 합계 이름이 있는 열이다. 같은 행에서 왼쪽 숫자 칸을 더한다. 단가 × 수량 같은 표를 잘못 잡지 않도록, **같은 열에서 합이 맞는 다른 행이 하나 이상 있을 때만** 맞지 않는 행을 낸다.
6. **소계**: 직전 합계류 행(열) 다음부터 더한다.
7. **합계·총계·계**: 다음 중 하나라도 적힌 값과 같으면 맞는 것으로 본다. 다르면 `added`에는 첫 번째 값을 넣는다.
   - 합계류를 뺀 전체 합
   - 소계의 합
   - 직전 합계류 다음부터의 합
8. **건너뛰기**
   - 더할 값이 2개 미만
   - 더할 칸에 값으로 읽히지 않는 글(`미정`, `○○`, `120(30)`)이 있음
   - 단위가 서로 다름
   - 숫자 칸이 가로로 합쳐져 열이 맞지 않음
   - 머리에 `율 률 비율 % 평균 점수 지수 단가 순번 번호 연번`이 있음. 단, 적힌 합계가 100±0.6인 구성비 열은 검사한다
9. **허용 오차**: 정수는 0. 소수는 마지막 자리 단위의 0.5배 × 더한 개수(반올림).

항목의 위치는 적힌 합계 칸이다. `text`는 합계 이름, `written`은 적힌 글 그대로, `added`는 천 단위 쉼표를 넣은 값이다. `계`가 맨 위에 있고 아래 값을 더하는 표는 이번에 검산하지 않는다.

## 3. IPC 계약

### `docs_check`

`docs_helper.rs`에 추가하고 `main.rs`의 `generate_handler!`에 등록한다. `docs_transform`처럼 `blocking` + `decode`를 쓴다. 창 권한과 `x-andomi-host` 검사는 기존 경로로 적용된다. 파일 상태(`opened`, `pending`)는 읽거나 바꾸지 않는다.

입력:

```json
{ "data": "<HWPX 또는 HWP의 base64>" }
```

출력:

```json
{
  "fix": 1, "review": 2, "unfilled": 3, "truncated": false,
  "items": [
    { "kind": "rrn", "severity": "fix",
      "at": { "section": 0, "paragraph": 4, "length": 31, "part": "body", "cell": null, "movable": true },
      "before": "신청인 ", "text": "900101-1******", "after": " 확인",
      "count": 1, "suggestion": "지우거나 생년월일만 남기세요", "sum": null },
    { "kind": "sum", "severity": "review",
      "at": { "section": 0, "paragraph": 9, "length": 0, "part": "table", "cell": { "row": 4, "col": 2 }, "movable": true },
      "before": "", "text": "합계", "after": "",
      "count": 1, "suggestion": null, "sum": { "written": "120명", "added": "118" } },
    { "kind": "unfilled", "severity": "review",
      "at": { "section": 0, "paragraph": 12, "length": 18, "part": "body", "cell": null, "movable": true },
      "before": "참석 ", "text": "○○", "after": "명 예정",
      "count": 3, "suggestion": "값을 채우거나 항목을 지우세요", "sum": null }
  ]
}
```

- `kind`: `rrn` `mobile` `email` `sum` `ending` `emoji` `unfilled`
- `severity`: `fix` `review`
- `part`: `body` `table` `textbox` `note` `header` `footer`
- 키는 항상 모두 있다. 없는 값은 `null`이다.
- 오류는 기존 코드만 쓴다: `too_large`, `invalid_file`, `locked`, `save_failed`.
- 기존 명령의 입출력은 바꾸지 않는다.

## 4. ○○ 규칙

### 4.1 AI 지시문 (`skill/chat.rs`의 `RULES`)

질문 규칙과 "날짜·수치·근거…" 두 문장을 아래 뜻으로 바꾼다. 나머지는 그대로 둔다.

- 문서 종류나 주제, 전할 내용을 알 수 없을 때만 가장 필요한 질문 하나를 한다. **숫자·이름·날짜만 빠졌으면 묻지 말고** 작성한다.
- 자료에 없는 숫자·이름·날짜·근거·결정사항은 지어내지 않고 그 자리에 `○○`를 쓴다. 예: `참석 ○○명`, `2026. ○○. ○○.`
- `○○`는 프로그램이 빨간 글자로 바꾼다. 색, 태그, 설명, `[확인]`을 붙이지 않는다.
- 수정 요청에서 값을 받으면 해당 `○○`만 바꾸고 나머지 `○○`는 남긴다.

성명 `○○○`, 문서번호 `부서-○○`, 시행·결재일 빈 문자열 규칙은 유지한다. `docfmt/templates/polish.json`의 지시에는 "○○는 그대로 둔다"를 더한다.

### 4.2 생성기의 빨간 글자 (`skill/mod.rs`)

`build()`에서 `unique()`를 적용한 구역 XML과 `header.xml`을 받아, 압축하기 전에 한 번 처리한다. 새 파일 `skill/blank.rs`에 둔다.

1. `<hp:run charPrIDRef="N">` 바로 아래 `<hp:t>` 글에서 `○{2,}`를 찾는다. 태그 속성은 건드리지 않는다.
2. run을 `앞 글(N) · ○○(R) · 뒤 글(N)`으로 나눈다. 빈 조각은 만들지 않는다. 첫 run의 `<hp:ctrl>`, 글 속 `<hp:tab/>` 같은 자식은 원래 자리에 남긴다.
3. `R`은 `N`의 `charPr`를 복제하고 `textColor="#FF0000"`만 바꾼 것이다. `N`마다 하나만 만든다. id는 최댓값 + 1부터 이어 붙이고 `hh:charProperties`의 `itemCnt`를 고친다. `gongmun.rs`의 `flat()`과 같은 방식이다.
4. 문서의 글 자체는 바뀌지 않는다. 따라서 미리보기 글과 `privacy::xml` 결과도 같아야 한다.

- `○○`가 없으면 출력 바이트가 지금과 같아야 한다.
- `compare_original` 시험은 Python 원본과 바이트를 비교하므로 빨간 글자 단계를 거치지 않은 결과로 비교하게 한다(예: `build(&spec, false)`).
- 대화 작성(`docs_chat_render`)과 JSON 가져오기(`docs_auc_import`) 모두 적용된다. 마크다운 새 문서와 `auc::create`에는 적용하지 않는다. 점검은 색이 아닌 글자를 보므로 어느 문서에서나 동작한다.

**알려진 영향**: 빨간 `○○`가 섞인 문단은 글자 모양이 둘 이상이라 `선택 문단 다듬기`가 `target_unsupported`로 거절한다. 엔진 제약이므로 우회하지 않는다. Frontend가 오류 문구에 "○○가 있으면 먼저 채워 주세요"를 더한다.

## 5. 화면

### 5.1 배치

- 메뉴 막대의 `AI` 다음에 `<button id="check-open" data-action="check" data-doc>점검</button>`을 둔다. 문서가 없거나 작업 중이면 꺼진다.
- 결과가 있으면 `점검 5`처럼 `fix + review`를 붙인다. `fix > 0`이면 빨간 글자로 표시한다. `aria-label`은 "점검, 고칠 것 1개, 살펴볼 것 4개"처럼 쓴다.
- 패널은 `<aside id="check" aria-label="제출 전 점검" hidden>`이다. `body` 격자를 두 열로 바꿔 메뉴와 상태 줄은 전체 폭, 본문과 패널은 가운데 줄에 둔다. 패널 폭은 300px이고 패널 안에서만 스크롤한다. 960×600에서 페이지 전체 스크롤이 생기면 안 된다.

```
┌ 안도미  파일  공문서  AI  [점검 5]              ● 결과보고서.hwpx ┐
├──────────────────────────────────────────┬────────────────────────┤
│                                          │ 제출 전 점검  [다시][×] │
│                                          │ 고칠 것 1               │
│              편집기                      │  주민등록번호           │
│                                          │  신청인 900101-1****** │
│                                          │  → 지우거나 …          │
│                                          │ 살펴볼 것 4             │
│                                          │  합계가 달라요 · 표 5행 3열│
│                                          │  적힌 값 120명 · 더한 값 118│
│                                          │  채우지 않은 자리 3곳   │
├──────────────────────────────────────────┴────────────────────────┤
│ 상태 줄                                                           │
└────────────────────────────────────────────────────────────────────┘
```

- 두 묶음 제목은 항상 보인다. 비어 있으면 "없어요"라고 쓴다.
- 둘 다 0개면 "찾은 항목이 없어요. 내용은 직접 한 번 더 확인하세요."를 보인다. "통과"라고 쓰지 않는다.
- 패널 아래에 "무늬로 찾아 놓치거나 잘못 짚을 수 있어요. 점검은 이 PC에서만 해요."를 적는다.
- `truncated`면 "앞의 200개만 보여요."를 덧붙인다.
- 문서 글은 `textContent`로만 넣는다. 걸린 조각은 `<mark>`로 강조한다.
- 행·열은 1을 더해 표시한다.
- `movable: true`인 항목은 `<button>`, 아니면 일반 글로 두고 "머리말", "꼬리말" 또는 "긴 문단"을 표시한다.

이름표: `rrn` 주민등록번호 · `mobile` 휴대전화 · `email` 전자우편 · `sum` 합계가 달라요 · `ending` 끝맺음 · `emoji` 이모지 · `unfilled` 채우지 않은 자리.

### 5.2 동작

| 계기 | 동작 |
|---|---|
| [점검], [다시] | `getDocumentState` → `exportHwpx`(HWP 문서는 `exportHwp`) → `docs_check` → 패널 표시. `operation()`으로 감싼다 |
| AI 작성본, JSON 가져오기, 마크다운 새 문서를 연 직후 | 받은 `data`로 `docs_check`. 배지만 갱신 |
| 저장 성공 직후 | 저장에 쓴 `data`로 `docs_check`. 배지를 갱신하고, 패널이 열려 있으면 목록도 갱신 |
| 문서 교체, `docs://cleared` | 결과를 버리고 배지를 지우고 패널을 닫음 |

- 자동 점검은 기다리지 않고 실행한다. 실패해도 저장이나 열기 결과를 오류로 바꾸지 않고 배지만 비운다.
- 자동 점검에는 실행 번호를 둔다. 그사이 문서가 바뀌었거나 새 점검이 시작됐으면 늦게 온 결과를 버린다.
- 저장 뒤 `fix > 0`이면 "저장했어요. 고칠 것 1개가 있어요. [점검]에서 확인하세요."로 알린다. 그 외에는 지금처럼 "저장했어요."다.
- AI 작성 뒤 `unfilled > 0`이면 기존 안내에 "빨간 ○○ 3곳을 채워 주세요."를 더한다.

### 5.3 항목으로 이동

`studio-host.js`의 허용 목록에 `focusTarget`을 더한다. 다른 메서드는 더하지 않는다.

1. `getDocumentState()`의 `documentEpoch`·`changeSeq`가 점검 때와 같으면 바로 이동한다.
   `focusTarget({ kind: "body_paragraph", section, paragraph, charOffset: 0, length })`
2. 다르면 점검을 다시 실행해 목록을 바꾼다. 같은 `kind`·`text`·`before`·`after` 중 문단 번호가 가장 가까운 항목으로 이동한다. 없으면 "고쳤거나 위치가 바뀌었어요. 목록을 새로 고쳤어요."
3. 성공하면 상태 줄에 "2쪽으로 이동했어요."를 쓴다. 표 안이면 "2쪽 표의 5행 3열을 확인하세요."로 쓴다. 이동 단위는 표를 담은 문단까지다.
4. 실패하면 "이 위치로 이동하지 못했어요. 문서에서 직접 찾아 주세요."
5. 패널은 계속 열어 두고 누른 항목에 `aria-current="true"`를 표시한다. 이동하면 포커스는 편집기로 간다.

`#workspace`가 `inert`인 동안에는 포커스가 들어가지 않으므로 `busy`를 풀어 `inert`를 해제한 뒤 `focusTarget`을 부른다.

## 6. 개인정보와 라이선스

- 점검은 모두 로컬에서 한다. 결과는 DOM과 지역 변수에만 두고 저장소, 로그, AI 요청에 넣지 않는다.
- 끝맺음 규칙과 합계 검산은 `hangeul-gosu`(커밋 `658db25`)를 참고한다. `spikes/s1s2/src-tauri/THIRD_PARTY_NOTICES.txt`에 이름, `Copyright (c) 2026 유영재 (yoorrard)`, MIT 전문을 더한다. `check/text.rs` 첫머리에도 출처를 한 줄 적는다.
- Python 파일, 말뭉치, `rules/*.md`는 저장소에 복사하지 않는다.

## 7. 시험

### Backend

`check/tests.rs`

1. `rrn`: `900101-1234567`은 고칠 것이고 결과 JSON 어디에도 `234567`이 없다. 한 문단에 둘이면 서로의 문맥에서도 가려진다. `901301-1234567`(13월)과 앞뒤에 숫자가 더 붙은 것은 제외. 붙임표 없는 13자리는 살펴볼 것
2. `mobile`·`email`: `010-1234-5678`, `01012345678`, `+82-10-1234-5678`, `a+b@auc.or.kr`은 걸림. `031-389-5354`, `○○○@auc.or.kr`은 제외
3. `ending`: 각 무늬와 제안. 시행문에서는 제외
4. `emoji`: `🎉`, `✅`, `☎️`(FE0F)는 걸림. `★ ❍ ※ ☎ ☞ ✓`는 제외
5. `unfilled`: `2026. ○○. ○○.`은 2개. `○ 추진 배경`은 0개. `○월 ○일`은 문단 첫머리가 아닐 때 2개. `[담당자 확인]`은 1개
6. 합계 행: 맞음, 틀림, 천 단위 쉼표, `△`, 빈 칸과 `-`, 단위, 소계 + 합계, 소수 반올림
7. 합계 열: 다른 행이 맞을 때 틀린 행만 냄. 단가 × 수량 표는 내지 않음
8. 건너뛰기: 연도 머리, 비율 열, 구성비 100%, `미정`이 섞인 열, 가로로 합쳐진 칸, 더할 값 1개
9. 위치: 본문, 표 칸(행·열), 글상자, 각주, 머리말(`movable: false`), 두 번째 구역, 4,001자 문단
10. 201개 항목에서 `items`는 200개, 집계는 201, `truncated`는 참
11. 깨진 파일은 `invalid_file`. HWP 바이트도 점검됨

`skill/tests.rs`

12. 네 서식 모두 `○○`가 빨간 `charPr`를 참조하고, 원래 `charPr`와 색 말고는 같음. `itemCnt`가 실제 개수와 같음
13. 표 칸, 굵은 글, `when`의 탭, 공문 첫 문단, 결재란의 `○○`도 빨간색
14. `○○`가 없는 문서는 빨간 글자 단계 전후 XML이 같음
15. rhwp로 다시 열어 내보낼 때 `content_loss`가 비어 있고 문단 글이 단계 전과 같음
16. `RULES`에 `○○` 규칙이 있음. 기존 대화·개인정보 시험 유지

**공유 시료**: `ANDOMI_HWPDOC_SAMPLES`가 있으면 `keep()`으로 `check.hwpx`(일곱 종류를 하나씩 이상, 표 안과 본문 포함)와 `check.json`(§3 출력 그대로)을 남긴다. JSON 변환은 IPC와 시험이 같은 함수를 쓰게 `Report::to_json()`으로 둔다.

### Frontend

`dev/docpanel-stub.js`에 `docs_check`를 추가한다(입력 키는 `data`만). `dev/studio-test.mjs`는 `check.hwpx`를 실제 편집기에 열고 `check.json`을 답으로 준다.

1. 문서가 없으면 [점검]이 꺼져 있음
2. 두 묶음의 개수와 순서, 합계의 적힌 값·더한 값, 행·열 표시
3. 본문 항목을 누르면 `getSelectionContext().target`의 구역·문단이 항목과 같음
4. 표 항목을 누르면 그 표를 담은 문단으로 이동하고 행·열 안내가 나옴
5. 글을 입력한 뒤 누르면 `docs_check`가 한 번 더 호출됨. 항목이 사라졌으면 안내가 나옴
6. 저장 후 배지 갱신. `docs_check`가 실패해도 저장은 성공
7. AI 작성 후 배지만 바뀌고 패널은 닫혀 있음. 작성 모션 시험이 그대로 통과
8. 늦게 온 자동 점검이 새 문서의 배지를 바꾸지 않음
9. `docs://cleared` 후 패널에 글이 남지 않음
10. `<b>`가 든 문맥이 글자로 보임
11. 960×600에서 페이지 스크롤이 없고 외부 요청과 콘솔 오류가 0개

### 공통 확인

`cargo fmt --all -- --check`, `cargo test --offline --locked`, Windows clippy `-D warnings`, `node --check`, `studio-test.mjs`. 빌드는 저장소의 `target/`만 쓴다.

직접 확인할 것: 한글에서 빨간 `○○`가 보이는지, 실제 결과보고서 몇 건에서 합계 오탐이 없는지.

## 8. 파일 담당

| Backend | Frontend |
|---|---|
| `crates/andomi-hwpdoc/src/check/*` (새 파일) | `spikes/s1s2/ui/docpanel.html` |
| `crates/andomi-hwpdoc/src/lib.rs` | `spikes/s1s2/ui/docpanel.js` |
| `crates/andomi-hwpdoc/src/tests.rs` (공유 시료) | `spikes/s1s2/ui/docpanel.css` |
| `crates/andomi-hwpdoc/src/skill/{blank,mod,chat,tests}.rs` | `spikes/s1s2/ui/studio-host.js` |
| `crates/andomi-docfmt/templates/polish.json` | `spikes/s1s2/dev/docpanel-stub.js` |
| `spikes/s1s2/src-tauri/src/docs_helper.rs` | `spikes/s1s2/dev/studio-test.mjs` |
| `spikes/s1s2/src-tauri/src/main.rs` (명령 등록 한 줄) | |
| `spikes/s1s2/src-tauri/THIRD_PARTY_NOTICES.txt` | |

- 두 담당은 동시에 시작할 수 있다. Frontend는 시료가 나오기 전까지 §3의 예시로 스텁을 만든다.
- `studio-init.js`, `skill/privacy.rs`, `auc.rs`, `ui/studio/`, `ui/editor/`, `apps/desktop`은 아무도 고치지 않는다.
- 새 의존성은 없다. §3을 바꿔야 하면 구현하지 말고 먼저 보고한다.
