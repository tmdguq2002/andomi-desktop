# R35 설계 · 웹 HWPX 편집기 + AI (`hwpx.ticket-signal.co.kr`)

- 기준 코드: `3dc6090`(R33). 이 문서만 작성했고 코드는 바꾸지 않았다.
- 경로 약칭: `web/` = `apps/hwpx-web/`(새로 만듦), `hwpdoc/` = `crates/andomi-hwpdoc/src/skill/`, `ui/` = `spikes/s1s2/ui/`, `tauri/` = `spikes/s1s2/src-tauri/src/`
- OpenAI 문서는 `/home/kwon/andomi-downloads/siwc-full.txt`를 근거로 했다. 문서에 없는 값은 `확인 필요`로 적는다.

**주소 변경 (사용자 결정 "A", 2026-12-29):** `ticket-signal.co.kr/hwpx`가 아니라 `hwpx.ticket-signal.co.kr`의 최상위 경로에 둔다. 회사 문서와 API 키를 다루므로 `/accounts` 등과 origin을 나눈다.

## 0. 바뀐 점 (2026-12-29, "추가 결정"과 "추가 결정 2" 반영)

**최신: "추가 결정 2".** 동료들이 회사 문서를 넣으므로 Gemini를 빼고 OpenAI 키만 받는다. 이미 만든 Gemini 코드는 지운다.

| 지우거나 바꿀 것 | 어디 | 맡는 역할 |
|---|---|---|
| `src/gemini.rs`, Gemini 확인·호출·오류 코드(`gemini_limit`), `HWPX_GEMINI_MODEL`, `HWPX_TEST_GEMINI`를 없앤다 | §2.2, §3.5, §4.7, §8 | 서버 |
| `/auth/key`는 `provider:"openai"`만 받는다. 다른 값이나 빠진 값은 `invalid_input`이고 밖으로 아무것도 보내지 않는다. `/api/ai/*` 본문의 `provider`도 거절한다 | §4.2, §4.6 | 서버 |
| `/api/session`과 동의 응답에서 `notice`를 없앤다. `provider`는 `openai` 또는 `chatgpt`다 | §4.3 | 서버·화면 |
| 제공자 고르기와 Gemini 안내를 없앤다. 동의 창에 OpenAI 전송과 회사 규정 안내를 항상 보인다 | §3.5, §4.3 | 화면 |
| `e2e/fake-gemini.mjs`를 없앤다. 서버 15·17·19번, 화면 4번, 종단 10·11번 시험이 바뀐다 | §10, §11 | 모두 |

아래는 "추가 결정" 때 바뀐 것이며, 위 내용에 맞게 고쳤다.

여러 명이 각자 자기 API 키로 들어오는 방식으로 시작하고, GPT 로그인은 승인 뒤에 켠다. **아래에 없는 계약은 그대로다.**

| # | 바뀐 것 | 어디 | 맡는 역할 |
|---|---|---|---|
| 1 | 첫 화면은 언제나 API 키 화면. "준비 중" 화면은 없앤다. GPT 버튼은 클라이언트 ID가 있을 때만 보인다 | §3.1, §3.2 | 서버·화면 |
| 2 | 새 경로 `POST /auth/key`. 키를 확인하고 세션을 만든다 | §3.5, §4.2 | 서버·화면 |
| 3 | `GET /?key=1`은 세션이 있어도 키 화면을 준다. 키를 다시 넣거나 바꿀 때 쓴다 | §4.2 | 서버·화면 |
| 4 | `/api/session`에 `provider` 추가. `ai`에 `key_rejected` 추가. `destination`은 실제 전송 주소와 모델 | §4.3 | 서버·화면 |
| 5 | `/api/ai/consent` 응답의 `provider`·`destination`도 세션에 맞는 값 | §4.3 | 서버·화면 |
| 6 | 새 오류 코드 `key_no_access`. 기존 `invalid_key`, `openai_quota`, `openai_limit`도 쓴다. OpenAI 접속 실패는 503 | §4.1 | 서버·화면 |
| 7 | OpenAI 키의 호출 규칙 | §4.7 | 서버 |
| 8 | 화면 CSP의 `connect-src`에 `P/auth/key` 추가 | §6.4 | 서버 |
| 9 | 설정 `HWPX_OPENAI_MODEL` 추가 | §8 | 서버 |
| 10 | 새 파일 `src/keys.rs` | §10 | 서버 |
| 11 | 시험 추가: 서버 15~20번, 화면 4번, 종단 9~12번. 서버 2번은 바뀜 | §11 | 모두 |

`/api/ai/*`의 요청과 SSE 이벤트, `/api/doc/*`, 형식, `host.js` 구조, Studio 격리는 바뀌지 않는다.

## 1. 결정

1. **파일은 브라우저 안에서만 열고 저장한다.** 서버는 문서를 보관하지 않는다. 점검·다듬기를 누를 때만 바이트를 받아 처리하고 버린다.
2. **Studio는 opaque origin iframe에 가둔다.** `allow-same-origin`을 빼고, 응답 CSP에도 `sandbox allow-scripts`를 넣어 주소를 직접 열어도 갇히게 한다.
3. **서버는 새 Rust 바이너리 `hwpx-web` 하나다.** 세션·토큰은 메모리에만 두며, 재시작하면 다시 로그인한다.
4. **형식은 `auc`와 `general` 두 가지다.** 대화 상태 기계·스트림·개인정보 검사를 같이 쓰고, 지시문과 마지막 렌더러만 다르다.
5. **화면 코드는 복사하지 않는다.** 플랫폼에 닿는 부분을 `host.js`로 빼고 설치형과 웹이 각자 구현한다.
6. **각자 자기 API 키로 들어온다.** OpenAI 키만 받고, 문서 내용을 다른 AI 회사로 보내는 경로는 두지 않는다. 서버 주인의 키나 로그인을 나눠 쓰는 길은 만들지 않는다.
7. **GPT 로그인은 정식 웹 OIDC로 구현해 두고, 클라이언트 설정이 있을 때만 보인다.** 플랜 사용 범위도 설정값이다.

### 1.1 측정

2026-12-29에 이 서버에서 임시 프로브로 쟀다. Chromium은 Playwright 1255이고 Studio 번들은 `ui/studio`의 v0.9.2다. 사용자 PC의 값은 아니다.

| 확인한 것 | 결과 |
|---|---|
| `sandbox="allow-scripts"` + 경로 제한 CSP로 보고서 템플릿(6쪽) 열기 | 준비 0.4초, 열기 1.8초. HWPX·HWP 내보내기 성공 |
| 그 프레임에서 부모 DOM, 쿠키 읽기 | 둘 다 `SecurityError` |
| 그 프레임에서 `/accounts/…` 요청 | CSP가 막아 서버에 도달하지 않음 |
| Studio 안의 `Worker` | 직접 생성은 `SecurityError`, blob으로 감싸도 실패. 번들에서 쓰는 곳은 PDF 가져오기와 양식 스크립트 두 곳 |
| Studio 안의 인쇄 | 인쇄용 하위 프레임의 문서에 접근할 수 없어 동작하지 않을 것으로 본다 |
| Caddy 2.10.2 + `encode` + `handle_path`를 거친 SSE | 200ms 간격 조각이 바로 도착. 브라우저 쪽을 끊으면 뒤쪽 연결도 닫힘 |

따라서 웹판에서는 PDF 가져오기, 양식 스크립트, Studio 안의 인쇄를 지원하지 않는다. 인쇄는 내려받은 파일로 한다.

### 1.2 제외한 방식

| 방식 | 이유 |
|---|---|
| Studio에 `allow-same-origin` 유지 | 문서에서 스크립트 주입이 나면 `/accounts` 세션까지 닿는다 |
| `docpanel.js`를 웹용으로 복사 | 1,241줄이 둘로 갈라져 수정이 어긋난다 |
| `siwc.rs`를 공용 크레이트로 옮기기 | 루프백·DPAPI·전역 상태에 묶여 있고 설치형 회귀 위험이 크다. 필요한 규칙만 비동기로 새로 쓴다 |
| 토큰을 디스크에 암호화해 보관 | 키도 같은 서버에 있어 이득이 작다. 재로그인 비용이 더 싸다 |

## 2. 구조

```
브라우저                                  Caddy                 hwpx-web 127.0.0.1:4190
/ (세션 있으면 편집기, 없으면 키 화면) → 정적 파일, /auth/*, /api/*
  └ iframe /studio/ (opaque origin)                         ├ 문서 작업 프로세스 (문서마다 1개)
     MessagePort로만 통신                                         └ api.openai.com, auth.openai.com
```

### 2.1 데이터가 있는 곳

| 데이터 | 위치 | 없어지는 때 |
|---|---|---|
| 열거나 만든 문서 | 브라우저 메모리 | 탭을 닫을 때 |
| 대화, 직전 AI 작성본 | 브라우저 메모리. AI 요청마다 서버로 전송 | 새 대화, 탭 닫기 |
| 점검·다듬기용 문서 바이트 | 서버 메모리, 요청 처리 중에만 | 응답 직후 |
| 작성 중 부분 문서 | 서버 메모리, 그 세션에만 | 작성이 끝나거나 취소될 때 |
| API 키, GPT 토큰, 동의 여부 | 서버 메모리의 세션 | 로그아웃, 만료, 재시작 |
| 화면 설정(작성 모션, 마지막 형식) | `localStorage`, 키는 `hwpx.` 접두어 | 사용자가 지울 때 |

설치형은 저장한 뒤 자동으로 점검한다. 웹판은 그러면 저장할 때마다 문서가 서버로 가므로 **자동 점검은 AI 작성·다듬기 직후에만** 하고, 나머지는 [점검]을 눌렀을 때만 한다. 화면에는 "점검할 때 문서를 서버로 보내며 보관하지 않아요"라고 적는다.

### 2.2 서버 모듈

| 파일 | 맡는 일 |
|---|---|
| `src/main.rs` | 시작, 라우터, 패닉 훅(위치만 기록), `doc-worker` 하위 명령 분기 |
| `src/config.rs` | 환경 변수 검사. 잘못되면 시작하지 않는다 |
| `src/session.rs` | 세션 저장소, 쿠키, CSRF, 만료, 동의, 진행 중 AI 요청 |
| `src/auth.rs` | OIDC 거래, 콜백, ID 토큰 검증, 로그아웃 |
| `src/keys.rs` | API 키 확인, 횟수 제한, 키 세션 만들기 |
| `src/openai.rs` | GPT 토큰 갱신, 모델 선택, Responses 스트림, 재시도. OpenAI 키도 이 스트림을 쓴다 |
| `src/api.rs` | `/api/*` 처리와 SSE |
| `src/docwork.rs` | 문서 작업 프로세스 실행과 제한 |
| `src/assets.rs` | 정적 파일, 응답 헤더, `index.html` 선택 |

- 의존성: `axum`, `tokio`, `reqwest`(`json`, `rustls-no-provider`), `rustls`(`ring`), `ring`, `base64`, `jiff`, `serde`, `serde_json`, `zeroize`, `form_urlencoded`, `libc`, `quick-xml`, `zip`. `axum`은 새로 내려받는다.
- 이 서버에는 OpenSSL 개발 파일이 없어 `native-tls`를 쓰지 않는다. `main`에서 ring 제공자를 설치한다. `reqwest` 0.13.5는 두 TLS 기능이 같이 켜지면 native-tls를 기본으로 쓰므로 `--workspace` 빌드에서 설치형의 TLS 선택은 바뀌지 않는다. 웹판은 rustls를 명시해서 고른다.
- `Cargo.toml`의 `members`와 `default-members`에 추가한다.

### 2.3 신뢰하지 않는 문서 처리

점검, 문단 읽기, 다듬기 대상 찾기는 업로드한 문서를 파싱한다. 같은 프로세스에서 하면 악성 파일 하나가 모두의 세션을 끊을 수 있다.

- 자기 바이너리를 `hwpx-web doc-worker <check|paragraph|polish-targets>`로 띄우고, 표준 입력으로 문서를 주고 표준 출력으로 JSON을 받는다.
- 환경 변수를 비우고 띄워 비밀값과 토큰이 그 프로세스에 없게 한다. 표준 오류는 버린다.
- 본문 수신부터 작업 종료까지 `account.key`당 1개만 처리한다. 같은 세션의 중복 요청은 바로 `busy`다. 같은 키를 쓰는 다른 세션은 계정별로 먼저 온 순서대로 최대 5초 기다린다. 이때 전체 자리나 본문 버퍼를 쓰지 않는다. 문서 작업에 접속 주소별 제한은 없다.
- 전체 업로드 자리는 6개다. 본문을 읽기 전에 잡고 작업 종료까지 유지한다. 3초간 본문 데이터가 오지 않으면 `doc_timeout`으로 끝낸다. 데이터가 계속 들어와도 전체 수신은 10분까지다(20MB를 초당 35KB로 보내는 시간). 받는 중에 세션이 끝나면 `signed_out`으로 바로 끝낸다.
- 본문을 받은 뒤에만 작업 프로세스 자리를 잡는다. 전체 동시 2개다. 업로드와 작업 자리는 각각 5초 안에 나지 않으면 `busy`다. 작업 프로세스가 20초를 넘으면 종료하고 같은 계정의 문서 작업을 30초간 제한한다. 새로 로그인해도 이 제한이 유지된다. 세션끼리 대기열과 시간 초과 시각만 공유한다.
- Linux 작업 프로세스별 주소 공간은 768MiB다. HWPX는 압축 해제 합계 96MiB, XML 문단 100,000개까지 허용한다.
- 메모리는 systemd `MemoryMax`로 막고 `OOMPolicy=continue`로 본체를 살린다.
- AI 작성본은 내장 템플릿과 검사한 JSON으로 만들므로 본체의 `spawn_blocking`에서 처리한다. 빈 문서, 미리보기, 작성 마무리를 합쳐 전체 3개, `account.key`당 2개까지 동시에 만든다. 자리는 요청이 아니라 작업이 들고 있어 끊긴 요청의 작업도 센다. 작성 하나의 미리보기는 한 번에 하나만 만들고 같은 `rev`는 다시 만들지 않는다.
- 정적 파일은 시작할 때 한 번 읽어(약 67MB) 모든 응답이 같은 메모리를 쓴다. 자산을 바꾸면 서비스를 다시 시작해야 한다.
- 요청 본문은 `/auth/key` 10초, `/api/ai/*` 30초 안에 다 와야 하며 넘으면 `connection`이다. 서비스의 열린 파일 한도는 65,536개다.

## 3. 로그인과 세션

들어오는 길은 두 가지다. 기본은 API 키(§3.5)이고, GPT 로그인(§3.1, §3.2, §3.4)은 `HWPX_CLIENT_ID`가 있을 때만 쓴다. 세션 규칙(§3.3)은 같다.

### 3.1 GPT 로그인 흐름

1. `GET /`에 유효한 세션이 없으면 키 화면(`login.html`)을 준다. 클라이언트 ID가 있으면 **ChatGPT로 계속하기** 버튼도 보이며 `data-oai-siwc-button` 속성을 단다. 없으면 버튼을 숨기고 승인 이야기도 하지 않는다.
2. `GET /auth/login`이 `state`, `nonce`, PKCE 검증값, 거래 ID를 각각 32바이트 난수로 만든다. 거래는 메모리에 10분 두고 거래 쿠키로 브라우저와 묶는다.
3. OpenAI가 `GET /auth/callback`으로 돌려보낸다. 거래를 **먼저 꺼내 지운 뒤** 만료와 `state`를 확인한다. 같은 콜백을 두 번 쓸 수 없다.
4. 서버가 코드를 교환한다. 비밀값이 있으면 `client_secret_basic`, 없으면 공개 클라이언트 방식이다. 둘 다 PKCE를 쓴다.
5. ID 토큰을 검증한다: `RS256`만 허용, `kid`로 JWKS 키 선택, 서명, `iss` 정확히 일치, `aud`는 우리 클라이언트 하나, `exp`·`iat`(오차 5초), `nonce`, 비어 있지 않은 `sub`.
6. 새 세션 ID를 만들고 `/`로 보낸다. 이전 세션이 있으면 지운다.

- 엔드포인트는 discovery 문서에서 읽고 1시간 캐시한다. `issuer`가 설정과 같고 모든 엔드포인트의 origin이 issuer와 같아야 한다. 리디렉션은 따라가지 않는다.
- 모르는 `kid`가 오면 JWKS를 한 번만 다시 받는다.
- 로그인에 실패하면 `/?login=<정해진 코드>`로 보낸다. OpenAI가 준 문구는 화면에 옮기지 않는다.

### 3.2 GPT 플랜 사용 범위

이 표는 GPT 로그인 세션에만 해당한다.

| 상황 | `ai` 값 | 화면 |
|---|---|---|
| 클라이언트 ID 없음 | GPT 세션이 생기지 않음 | GPT 버튼 없음. API 키 화면만 보임 |
| 로그인 범위만 설정됨 | `not_configured` | 편집·저장·점검은 되고, AI 버튼에 "ChatGPT 연결 승인 대기 중" |
| 플랜 범위를 요청했지만 받지 못함 | `not_granted` | "이 계정에서 ChatGPT 플랜 사용이 허용되지 않았어요"와 다시 연결 버튼 |
| 받음 | `ready` | "ChatGPT 플랜 사용 중"과 [사용량 관리](https://chatgpt.com/settings/usage) 링크 |

- 허용 여부는 토큰 응답의 `scope`로 판단한다. 요청한 플랜 범위가 모두 있어야 `ready`다.
- 공개 문서의 범위 이름(`offline_access resource.invoke chatgpt.tokens.use.direct`)과 `resource=https://api.openai.com/v1`은 **오픈소스 동적 등록용**이다. 웹 클라이언트에서도 같은지는 `확인 필요`라서 코드에 고정하지 않는다.

### 3.3 세션

| 항목 | 값 |
|---|---|
| 세션 쿠키 | `__Host-hwpx_sid`; `Path=/; HttpOnly; Secure; SameSite=Lax` |
| 거래 쿠키 | `__Host-hwpx_login`; `Path=/`, 10분, 나머지는 같음 |
| 만료 | 마지막 사용 후 2시간, 최대 12시간 |
| 상한 | 세션 200개, 거래 1,000개. 거래가 넘치면 오래된 것부터 지우고, 세션이 넘치면 새 로그인을 거절. `account.key`당 세션은 20개까지이며, 넘으면 그 계정에서 가장 오래 쓰지 않은 세션을 끝낸다(AI 작성 중인 세션은 뒤로 미룬다) |
| CSRF 값 | 세션마다 난수. `GET /api/session`으로 받고 `X-Hwpx-Csrf`로 보냄 |

- 주소를 혼자 쓰므로 `__Host-` 접두어를 쓴다. 쿠키가 다른 서비스로 가지 않고, `ticket-signal.co.kr`에서 이 쿠키를 덮어쓸 수도 없다. `SameSite=Strict`는 OpenAI에서 돌아올 때 거래 쿠키가 빠지므로 쓰지 않는다.
- **편집 중에 세션이 끝나도 화면을 옮기지 않는다.** 문서가 탭에만 있기 때문이다. "다시 들어가기"는 새 탭에서 열고(`./?key=1&tab=1`), 끝나면 원래 탭이 `GET /api/session`을 다시 부른다. `account.key`가 전과 다르면 대화를 지우고 문서는 남긴다.
- CSRF 값이 세션마다 다르므로, 다른 탭에서 계정을 바꾸면 이전 탭의 요청은 `session_changed`로 거절된다. 이전 대화가 새 계정으로 전송되지 않는다.
- 로그아웃은 갱신 토큰을 `revocation_endpoint`에서 폐기하고 세션을 지운다. 폐기에 실패해도 세션은 지우고 화면에 알린다.

### 3.4 GPT 토큰

- 토큰 구조체는 `Debug`를 구현하지 않고 `Zeroizing`에 담는다. `/api/session` 응답에도 넣지 않는다.
- 만료 60초 전부터 갱신한다. 세션별 비동기 잠금으로 한 번에 하나만 갱신하고, 새 갱신 토큰을 받으면 함께 바꾼다.
- `invalid_grant` 계열이면 토큰을 지우고 `gpt_login`, 네트워크 오류면 토큰을 유지한다.

### 3.5 API 키

**화면 순서:** 비용·전송 안내 → [키 발급 페이지 열기] → 키 입력 → [확인하고 시작].

| 항목 | 값 |
|---|---|
| 발급 페이지(새 탭, `noopener`) | `https://platform.openai.com/api-keys` |
| 키 입력 **전**에 보이는 안내 | "OpenAI API 요금은 ChatGPT 구독과 별도로 청구돼요." |
| 확인 요청 | `GET https://api.openai.com/v1/models/{모델}`, `Authorization: Bearer` |
| 잘못된 키의 응답 | 401 `invalid_api_key` |

- 확인 요청은 모델 정보만 읽는다. 사용자 글을 보내지 않고 답변도 만들지 않는다. 200일 때만 세션을 만든다.
- 잘못된 키의 응답은 2026-12-29에 OpenAI 모델 **목록** 주소로 가짜 키를 보내 확인했다. 진짜 키로 성공하는 경우와 모델별 주소는 확인하지 못했다.
- 서버는 확인 전에 모양만 본다: 앞뒤 공백 제거, 공백 없는 ASCII 20~512자. 접두어는 바뀔 수 있어 검사하지 않는다. 실패한 키를 다른 곳에 다시 물어보지 않는다.
- IPv4 주소 또는 IPv6 /64당 10분에 키 확인 실패 20회까지 허용한다. IPv4 매핑 주소는 IPv4로 센다. 동시 요청으로 한도를 넘지 않도록 확인 직전에 1회를 예약하고, 성공하거나 OpenAI 쪽 장애(접속 실패, 시간 초과, 5xx, 429)면 돌려준다. 거절된 키와 중도 연결 종료는 횟수에 남는다.
- 같은 키는 한 번에 하나만 확인하며, 이 대기는 전체 자리를 잡기 전에 한다. OpenAI가 받아 준 키는 60초 동안 다시 확인하지 않는다(키가 아니라 HMAC 값과 시각만 둔다). 거절된 키는 매번 다시 확인한다.
- 서버 전체에서 키를 동시에 4개까지 확인한다. 자리가 없으면 순서대로 최대 5초 기다린 뒤 `rate_limit`을 반환한다. 제공자 확인은 15초로 끊고 재시도하지 않는다.
- **키를 두는 곳:** 세션 안의 `Zeroizing<String>` 하나뿐이다. 요청 본문 버퍼도 지운다. 보낼 때 헤더 값을 `sensitive`로 표시한다. `Debug`, 오류 문구, `/api/session`, 작업 프로세스에 넣지 않는다. 키 끝 네 글자도 보여 주지 않는다.
- 로그아웃, 만료, 새 키 입력, 서버 재시작 때 키가 사라진다. 진행 중인 요청도 취소한다.
- 화면은 입력칸을 `type="password"`, `autocomplete="off"`로 두고, 보낸 직후 값을 비운다. URL과 `localStorage`에 넣지 않는다.
- 새 키를 넣으면 새 세션이다. 동의도 다시 받는다. 확인에 실패하면 기존 세션은 그대로 둔다.
- `account.key`는 서버가 켜질 때 만든 난수 키로 `openai|API 키`를 HMAC한 값이다. 같은 키로 다시 들어오면 대화가 이어지고, 키가 바뀌면 대화를 지운다.
- 두 사람이 같은 키를 넣어도 세션, 동의, 작성 중 문서는 따로다. 모든 조회는 `account.key`가 아니라 세션으로 한다.

## 4. HTTP API 계약

공개 주소의 경로와 서버가 받는 경로가 같다. 화면은 상대 경로만 쓴다.

### 4.1 공통 규칙

- `/api/*`는 세션 쿠키가 필요하다. `GET /api/session`을 뺀 전부가 `X-Hwpx-Csrf`도 요구한다.
- `POST`는 `Origin`이 공개 origin과 같아야 한다. `Sec-Fetch-Site`가 있으면 `same-origin`이어야 한다.
- 오류 본문은 `{"error":"<코드>"}`뿐이다. 코드는 설치형 `docpanel.js`의 `errors` 키를 그대로 쓰고 아래만 더한다.
- `/api/*`, `/auth/*`, HTML 응답은 `Cache-Control: no-store`다. 이름에 해시가 있는 `/studio/assets/*`는 `public, max-age=31536000, immutable`, 나머지 정적 파일은 `no-cache`와 ETag로 재검증한다. CORS 허용 헤더는 `/studio/*`에만 둔다.

| 상태 | 코드 |
|---|---|
| 400 | `invalid_input`, `invalid_file`, `target_unsupported`, `auc_privacy`, `chat_limit`, `invalid_key` |
| 401 | `signed_out` (새 코드) |
| 403 | `consent_required`, `forbidden` (새 코드: Origin·CSRF 없음), `gpt_plan`, `key_no_access` (새 코드: 키는 맞지만 이 모델을 쓸 수 없음) |
| 409 | `busy`, `session_changed` (새 코드) |
| 413 | `too_large` |
| 429 | `rate_limit`(우리 서버의 제한), `openai_limit`, `openai_quota` |
| 503 | `login_not_ready`, `ai_not_ready` (새 코드), `connection`, `ai_timeout`, `ai_unavailable` |
| 504 | `doc_timeout` (새 코드) |

### 4.2 화면과 로그인

| 메서드·경로 | 동작 |
|---|---|
| `GET /` | 세션이 있으면 `app.html`, 없으면 `login.html`(API 키 화면) |
| `GET /?key=1` | 세션이 있어도 `login.html`. `&tab=1`이면 끝난 뒤 `/?login=done`으로 간다 |
| `POST /auth/key` | 아래 설명 |
| `GET /ui/*` | 화면 JS·CSS |
| `GET /studio/*` | Studio 번들. 공개 정적 파일이며 쿠키를 보지 않는다 |
| `GET /auth/login` | 302로 OpenAI. `?tab=1`이면 끝난 뒤 "이 탭을 닫고 돌아가세요" 화면. 설정이 없으면 `/?login=not_ready` |
| `GET /auth/callback` | §3.1. 언제나 303으로 끝난다 |
| `POST /auth/logout` | CSRF 필요. `{"revoked":true\|false}` |
| `GET /healthz` | `ok`. 버전이나 설정은 알리지 않는다. Caddy 조각에서 밖으로는 404로 막는다 |

`POST /auth/key`

- 본문은 JSON이고 상한은 4KB다: `{"provider":"openai","key":"…"}`. `provider`가 `openai`가 아니거나 없으면 `invalid_input`이고, 어디에도 요청을 보내지 않는다.
- 세션이 없을 때 부르므로 CSRF 값은 받지 않는다. 대신 `Origin` 일치, `Sec-Fetch-Site`(있으면 `same-origin`), `Content-Type: application/json`을 모두 요구한다.
- 성공하면 200 `{"ok":true}`와 세션 쿠키를 준다. 기존 세션은 이때 끝낸다. 화면은 `./` 또는 `./?login=done`으로 옮긴다.
- 실패: `invalid_input`(모양), `invalid_key`, `key_no_access`(403·404), `rate_limit`, `openai_limit`·`openai_quota`(OpenAI의 429), `connection`·`ai_timeout`·`ai_unavailable`, `busy`(세션이 가득 참). 쿠키는 바꾸지 않는다.

### 4.3 세션과 동의

`GET /api/session`

```json
{
  "csrf": "…",
  "account": {"key": "세션 밖에서 의미 없는 해시", "label": "OpenAI API 키"},
  "provider": "openai | chatgpt",
  "ai": "ready | key_rejected | not_granted | not_configured",
  "consented": false,
  "destination": "api.openai.com · gpt-6-luna",
  "formats": [
    {"id": "general", "name": "일반 형식", "hint": "기관 이름 없는 보고서·계획서·회의록·안내문"},
    {"id": "auc", "name": "안양도시공사 형식", "hint": "요지 · 공문서 · 보고서"}
  ]
}
```

- GPT 세션의 `account.key`는 `iss|client|sub`를 HMAC한 값이고 `label`은 ID 토큰의 `name`, 없으면 `email`이다. 키 세션의 값은 §3.5를 따르며 `label`은 "OpenAI API 키"다.
- `destination`은 실제 전송 주소와 모델이다: `api.openai.com · {모델}`, GPT는 `ChatGPT 로그인`.
- **동의 창은 언제나 아래 두 가지를 보인다**(GPT 세션도 같다). 체크해야 보낼 수 있다.
  - "입력한 대화와 문서 내용(AI 작성본, 다듬을 문단)이 OpenAI로 전송돼요."
  - "회사의 외부 AI 사용 규정을 따라 주세요. 이름·전화·이메일은 넣지 마세요."
- 키 세션의 `ai`는 `ready`로 시작한다. 쓰는 중에 OpenAI가 키를 거절하면 `key_rejected`가 된다. 편집·저장·점검은 계속 되고, AI 자리에는 [키 다시 입력](`./?key=1&tab=1`)을 보인다.
- `POST /api/ai/consent` 본문 `{"agreed":bool}` → `{"agreed":bool,"provider":"…","recovery":false,"destination":"…"}`. 설치형 `docs_ai_consent`와 모양이 같다. 동의는 세션이 끝나면 사라진다.

### 4.4 문서

문서는 base64가 아니라 `application/octet-stream` 원본으로 주고받는다. 상한은 20MB다. 브라우저에서 열고 저장만 할 때는 설치형과 같은 50MB다.

| 메서드·경로 | 응답 |
|---|---|
| `GET /api/doc/blank` | 빈 HWPX 바이트. 일반 형식 규칙으로 만든다 |
| `GET /api/doc/warm?format=` | 편집기를 데울 골격 HWPX 바이트 |
| `POST /api/doc/check` | `docs_check`와 같은 JSON |
| `POST /api/doc/paragraph?section=&paragraph=` | `docs_paragraph`와 같은 JSON |
| `POST /api/doc/polish-targets` | `[[section, paragraph, text], …]` |

### 4.5 AI

| 메서드·경로 | 요청 본문(JSON, 상한 512KB) | 응답 |
|---|---|---|
| `POST /api/ai/chat` | `{"id":uuid,"format":"auc\|general","state":…,"text":…}` | SSE |
| `POST /api/ai/draft` | 같음. 첫 작성은 `text:null` | SSE |
| `GET /api/ai/drafts/{id}/view?after=N` | | `{"rev","data","start"}` 또는 `null`. `data`는 base64 |
| `POST /api/ai/polish` | `{"template_id":"polish","fields":{…},"selection":…}` | SSE |
| `POST /api/ai/cancel` | 없음 | `{"ok":true}` |

SSE 응답 헤더는 `Content-Type: text/event-stream`, `Cache-Control: no-store, no-transform`이다. 15초마다 주석 줄을 보낸다. 스트림을 열기 전에 알 수 있는 오류는 §4.1의 상태 코드로 답한다.

| `event` | `data` |
|---|---|
| `chat` | `docs://chat` 이벤트와 같음 |
| `draft` | `docs://draft` 이벤트와 같음 (`stage`, `rev`, `restart`) |
| `retry` | 밀리초. 0이면 안내를 지운다 |
| `cooldown` | `[코드, 밀리초]` |
| `result` | 설치형 명령의 반환값과 같음. 정확히 한 번, 마지막에 온다 |
| `error` | `{"error":코드}`. `result` 대신 마지막에 온다 |

`result`나 `error` 없이 끊기면 화면은 `stream_interrupted`로 처리한다.

### 4.6 AI 처리 규칙

- 순서: 세션 → 형식 → 입력 크기 → 개인정보 검사(`flow`가 이미 함) → 동의 → `ai` 상태 → 진행 중 요청 확인. 하나라도 걸리면 OpenAI로 아무것도 보내지 않는다. `ai`가 `key_rejected`면 `invalid_key`, `not_*`면 `ai_not_ready`다.
- 보낼 곳은 세션만으로 정한다. `/api/ai/*` 본문에 `provider`가 있으면 값과 관계없이 `invalid_input`이다.
- 세션당 AI 요청은 하나다. 두 번째는 `busy`다. 다른 세션은 막지 않는다. `account.key`당 동시 5개, 서버 전체 동시 20개까지이며 넘으면 `busy`다.
- 응답 수신이 끊기거나 `cancel`이 오면 OpenAI 연결을 바로 닫고 부분 문서를 지운다.
- OpenAI와 GPT 호출은 `POST {API}/responses`에 `stream:true`, `store:false`다. `system` 역할과 `max_output_tokens`는 쓰지 않는다. `response.completed`를 받아야만 성공이다.
- 429 재시도, `Retry-After`, 오류 분류, 모델 선택 순서, `reasoning` 거절 처리는 설치형 `ai_http.rs`·`siwc.rs`와 같은 값으로 새로 쓴다. 모델 선택과 5분 캐시는 GPT 세션에만 해당한다.
- 시간 제한: 연결 10초, 대화 무응답 120초, 작성 무응답 300초, 요청 전체 15분.
- 작성 재시도 1회, 부분 문서 `rev` 규칙은 `docs_helper.rs`의 `docs_draft`와 같다.

### 4.7 OpenAI 키 호출

| 항목 | 값 |
|---|---|
| 모델 기본값 | `gpt-6-luna` |
| 주소·인증 | `POST {OpenAI}/responses`, `Authorization: Bearer` |
| 저장 | **언제나 `store:false`.** 바꾸는 설정이나 요청 값은 두지 않는다 |
| 지시문·추론 | `instructions`, `reasoning:{"effort":"low"}` |
| 글 조각·성공 | `response.output_text.delta`, `response.completed` |
| 길이 초과 | `response.incomplete` → `token_limit` |
| 거절된 키 | 401 → `invalid_key` |
| 한도 | `insufficient_quota` → `openai_quota`(재시도 안 함), 그 밖의 429 → `openai_limit` |

- 설치형의 모델 이름을 옮기지 않는다. 설치형의 `gpt-4.1-mini`는 [OpenAI 종료 목록](https://developers.openai.com/api/docs/deprecations)에 2027-01-14 종료로 올라 있고 대체 모델이 `gpt-6-luna`다. 설치형은 이번에 고치지 않는다.
- OpenAI의 오류 문구에는 입력한 키가 들어올 수 있다. 화면과 로그에 옮기지 않고 정해진 코드로만 바꾼다.
- 추론 값 때문에 400이 오면 그 값만 빼고 한 번 더 보낸다.
- `store:false`는 응답 저장을 끄는 것이다. OpenAI가 입력을 전혀 보관하지 않는다고 화면에 적지 않는다(§12).
- 보낼 글 어디에든 자기 키가 들어 있으면 보내지 않고 `invalid_input`이다.
- 키 세션은 GPT 로그인으로, GPT 세션은 키로 자동으로 넘어가지 않는다.

## 5. 문서 형식

`hwpdoc/flow.rs`에 형식을 받는 함수를 더한다. 지금 있는 함수는 `Style::Auc`를 넘기는 한 줄짜리로 남겨 설치형 호출부와 테스트가 바뀌지 않게 한다.

```rust
pub enum Style { Auc, General }
pub fn instructions_for(style: Style, today: &str, app: &str) -> String;
pub fn accept_for(style: Style, s: &V, user: &V, reply: &str) -> Result<V>;
pub fn preview_for(style: Style, state: &V, doc: &V, done: bool) -> Result<(Vec<u8>, V)>;
pub fn finish_for(style: Style, …) -> Result<V>;   // 나머지 인자는 finish와 같음
// chat(), draft(), retryable()은 두 형식이 같이 쓴다
```

### 5.1 안양도시공사 형식

- 원문 5개와 템플릿 4개를 그대로 쓴다. 덧붙임 지시에 있는 "안도미"만 `app` 값("편집기")으로 바꾼다. 원문 해시 테스트는 유지된다.

### 5.2 일반 형식

- 새 지시문 `hwpdoc/general/PROMPT.md`를 쓴다. 표시 약속(`[[선택]]`, `[[작성]]`, `[[JSON]]`, "이렇게 쓰겠습니다"), 질문은 한 번에 하나, 지어내지 않기, 개인정보를 묻지 않기는 같다. 첫 질문은 보고서·계획서·회의록·안내문 중 고르기다.
- JSON은 기존 스캐너가 읽을 수 있는 모양만 쓴다.

```json
{"type":"report","title":"…","sections":[{"title":"…","blocks":[
  {"circle":"…"},{"dash":"…"},{"note":"…"},{"table":{"header":["…"],"rows":[["…"]]}}]}],
 "decided":["…"]}
```

- `chat::parse`를 거친 뒤 `type`, `title`, `sections`만 남긴다. 그래야 `dept`·`purpose` 기본값과 결재선·문서번호 안내가 섞이지 않는다. 보고서가 아닌 `type`은 `auc_json_type`으로 재시도한다.
- `andomi_docfmt`의 `Block`으로 바꿔 `plan` → `andomi_hwpdoc::create`로 만든다. 제목 → `Title`, 섹션 → 번호가 붙은 `Heading` 1단계, `circle`·`square`·`agenda`·`num` → `l1`, `dash`·`bullet` → `l2`, `note` → `ref`. 사진은 `auc_json_block`, 10열·30행을 넘는 표는 `auc_json_table`이다.
- 규칙은 새 파일 `crates/andomi-docfmt/rules/general.v1.json`이다. 이름은 "일반 형식", 표지 기관명은 "기관명"이며 로고는 끈다. 표지는 만들지 않는다. 기본 규칙 파일은 바꾸지 않는다.
- `notes.fill`에는 `○○`가 남은 칸만 적는다. `start`는 `null`이라 첫 쪽부터 보인다.

### 5.3 고르는 화면

- 시작 화면에서 형식을 고르고, AI 창 위쪽에도 현재 형식을 보여 준다. 처음 값은 **일반 형식**이다.
- 대화 중에 바꾸면 새 대화를 시작할지 묻는다. 형식은 요청마다 보내며 서버에는 저장하지 않는다.
- 파일 열기·직접 편집·저장은 형식과 무관하다.

## 6. 화면

### 6.1 `host.js`

`docpanel.js`, `live-editor.js`, `studio-host.js`는 아래만 통해 바깥과 만난다.

```js
export function invoke(name, args)      // 설치형: Tauri. 웹: fetch와 SSE
export function listen(name, fn)        // 설치형: Tauri. 웹: 페이지 안 이벤트
export const studio = { url, sandbox, allow, target }
export const text = { errors, consent(destination), saved, autoCheckOnSave }
```

- 설치형 `ui/host.js`는 지금 코드를 옮긴 것이다. 시험 스텁이 나중에 `window.__TAURI__`를 넣으므로 호출할 때마다 읽는다.
- 웹 `studio` 값: `sandbox="allow-scripts"`, `target="*"`. opaque origin에는 정확한 대상 origin을 쓸 수 없다. 우리가 만든 iframe의 `contentWindow`로만 보내며, `frame-src`가 `/studio/` 밖으로 나가는 것을 막는다.
- `EditorTransport`는 rhwp에서 만들어지는 파일이라 고치지 않는다. `StudioPort`가 생성 직후 `_targetOrigin`을 `studio.target`으로 바꾼다.

### 6.2 웹 `host.js`의 명령 대응

| 명령 | 웹 구현 |
|---|---|
| `docs_status`, `docs_rules` | `/api/session`에서 만든다. `ai`가 `ready`면 `saved` |
| `docs_file_open` | 파일 선택 창. 50MB와 앞 바이트(ZIP 또는 OLE)만 확인하고 Studio에 넘긴다 |
| `docs_file_save` | Blob 내려받기. 서버를 거치지 않는다. 이름에서 경로·제어 문자를 뺀다 |
| `docs_file_close`, `docs_close` | 서버 호출 없음 |
| `docs_create`, `docs_live_warm` | `/api/doc/blank`, `/api/doc/warm` |
| `docs_check`, `docs_paragraph`, `docs_polish_targets` | `/api/doc/*` |
| `docs_chat`, `docs_draft`, `docs_ai_send` | SSE. 이벤트는 `listen` 쪽으로, `result`는 반환값으로 |
| `docs_draft_view`, `docs_ai_consent`, `docs_ai_cancel` | §4.3, §4.5. 취소는 `AbortController`도 함께 부른다 |

### 6.3 Studio 프레임

- 서버가 `studio/index.html`의 맨 앞 스크립트로 `web-init.js`와 `studio-init.js`를 넣는다.
- `web-init.js`: `localStorage`·`sessionStorage`를 메모리 구현으로 바꾸고, Studio의 파일 메뉴를 숨긴다. Ctrl+S는 부모에게 `hwpx-save`만 보낸다. 부모는 현재 iframe의 `source`일 때만 받아 [저장]과 같은 동작을 한다.
- 격리된 프레임은 브라우저 캐시를 공유하지 못한다. 부모 화면이 조립 때 정한 `rhwp_bg-*.wasm`만 한 번 받아 작업 영역의 Studio 프레임에 MessagePort로 전달한다. 프레임이 보낸 URL은 사용하지 않는다.
- 웹 작성이 끝나면 직접 스크롤한 경우를 제외하고 문서 처음을 보여 준다. 대화창과 동의창은 회사 규정이 허용한 문서만 사용하고 개인정보·인증 정보는 제외하도록 안내한다.
- `studio-init.js`는 설치형 파일을 쓴다. 자산 조립 때 `http://studio.localhost`(2곳), `http://tauri.localhost`(1곳)를 자리표시로, `↖ 안도미`(1곳)를 `↖ AI`로 바꾼다. 개수가 다르면 조립을 실패시킨다. origin 자리표시는 서버가 채운다.

### 6.4 응답 헤더

`P`는 공개 주소(`https://hwpx.ticket-signal.co.kr/`)다. `'self'` 대신 필요한 경로만 적는다.

```
화면   default-src 'none'; script-src P/ui/; style-src P/ui/; img-src P/ui/ data:; connect-src P/api/ P/auth/key P/auth/logout P/studio/assets/;
       frame-src P/studio/; frame-ancestors 'none'; form-action 'none'; base-uri 'none'
Studio sandbox allow-scripts; default-src 'none'; script-src P/studio/ 'wasm-unsafe-eval'; style-src P/studio/ 'unsafe-inline';
       img-src P/studio/ data: blob:; font-src P/studio/ data: blob:; connect-src P/studio/; frame-ancestors <origin>;
       form-action 'none'; base-uri 'none'
```

- 공통: `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`. 화면에는 `Cross-Origin-Opener-Policy: same-origin`도 넣는다.
- `/studio/*`에만 `Access-Control-Allow-Origin: *`을 준다. 모듈 스크립트와 글꼴이 opaque origin에서 CORS로 요청되기 때문이다.
- 서비스 워커는 등록하지 않는다. AI와 문서의 글은 `textContent`로만 넣는다.

### 6.5 문구

- 제품 이름은 "HWPX 편집기"다. 안도미 이름·캐릭터, 일정, 말풍선, 백업은 넣지 않는다.
- 첫 화면의 제목은 "내 API 키로 시작하기"다. 아래에 문서가 어디로 가는지와 "키는 로그아웃하거나 만료될 때까지 서버 메모리에만 둬요"를 적고, 오픈소스 고지(`/studio/THIRD_PARTY_LICENSES.md`)를 링크한다.
- 저장하지 않은 변경이 있으면 `beforeunload`로 알린다. 이를 위해 `docpanel.js`가 변경 여부를 내보낸다.

## 7. 보안과 개인정보

| 위험 | 막는 방법 |
|---|---|
| 악성 문서가 Studio에서 스크립트를 실행 | opaque origin, 경로 제한 CSP. 쿠키·부모·다른 서비스에 닿지 못한다 |
| 악성 문서가 서버 파서를 멈추거나 메모리를 소모 | 별도 프로세스, 시간·메모리·동시 수 제한 |
| 다른 사이트의 위조 요청 | `SameSite=Lax`, `Origin`, CSRF 값 |
| 로그인 응답 바꿔치기·재사용 | 거래 쿠키, `state`, `nonce`, PKCE, 한 번만 쓰는 거래 |
| 세션 사이에 문서·대화가 섞임 | 전역 상태 없음. 부분 문서는 세션 안에서만 찾고, 남의 ID에는 `null` |
| 훔친 키를 우리 서버로 확인해 보는 시도 | `/auth/key` 횟수 제한(§3.5), 다른 사이트에서 부르기 차단 |
| 로그인 남용 | `/auth/login`을 IPv4 주소 또는 IPv6 /64당 1분 20회로 제한. 주소는 Caddy가 덮어쓴 `X-Hwpx-Client-IP`만 믿는다 |

- **로그에 남기는 것:** 시각, 경로 이름, 상태, 걸린 시간, 정해진 오류 코드, OpenAI 요청 ID. 쿼리 문자열, 본문, 파일 이름, 계정, API 키, 토큰은 남기지 않는다.
- **주소 분리:** `/accounts` 등과 origin이 달라, 그쪽에서 스크립트 주입이 나도 이 화면을 읽거나 조작할 수 없다. 같은 도메인 아래 있으므로 비슷하게 꾸민 가짜 화면으로 속이는 것까지 막지는 못한다.

## 8. 설정

| 변수 | 기본값 | 설명 |
|---|---|---|
| `HWPX_PUBLIC_URL` | 필수 | `https://hwpx.ticket-signal.co.kr/`. 콜백, 쿠키 경로, CSP를 여기서 만든다 |
| `HWPX_LISTEN` | `127.0.0.1:4190` | 루프백이 아니면 시작하지 않는다 |
| `HWPX_ASSETS` | 필수 | 조립한 정적 파일 폴더 |
| `HWPX_OPENAI_MODEL` | `gpt-6-luna` | OpenAI 키 세션의 모델 |
| `HWPX_CLIENT_ID` | 없음 | 없으면 GPT 버튼을 숨긴다 |
| `HWPX_CLIENT_SECRET_FILE` | 없음 | 비밀값 파일 경로. 다른 사용자가 읽을 수 있으면 시작하지 않는다 |
| `HWPX_LOGIN_SCOPES` | `openid profile email` | |
| `HWPX_PLAN_SCOPES` | 없음 | 승인 뒤 채운다. `확인 필요` |
| `HWPX_RESOURCE` | 없음 | 승인 뒤 채운다. `확인 필요` |
| `HWPX_MODEL` | 없음 | GPT 세션 전용. 비우면 모델 목록에서 고른다 |
| `HWPX_TEST_ISSUER`, `HWPX_TEST_API` | 없음 | 가짜 서버 주소. `HWPX_TEST_API`는 `…/v1`에 해당한다 |

**서버 주인의 API 키를 받는 설정은 없다.** `OPENAI_API_KEY` 같은 환경 변수는 읽지 않는다.

**시험용 주소가 운영에서 켜지지 않게 하는 규칙:** `HWPX_TEST_*`는 공개 주소와 시험 주소가 모두 `http://127.0.0.1`일 때만 받는다. 하나라도 아니면 시작을 거부한다. 공개 주소가 `http://127.0.0.1`이면 둘 다 있어야 시작한다. 시험이 실수로 진짜 OpenAI를 부르지 않게 하기 위해서다. 로그인 검증을 건너뛰는 코드는 두지 않으며, 가짜 서버도 진짜 서명과 `nonce`를 거친다. 공개 주소가 `http`인 시험에서만 쿠키의 `__Host-` 접두어와 `Secure`를 뺀다.

## 9. 배포 준비물 (`web/deploy/`, 파일만)

- `hwpx-web.service`: 기존 사용자 서비스와 같은 틀(`UMask=0077`, `NoNewPrivileges`, `PrivateTmp`, `Restart=always`)에 `MemoryMax=2G`, `MemorySwapMax=0`, `OOMPolicy=continue`, `LimitCORE=0`, `LimitNOFILE=65536`을 더한다. 실행 파일과 자산은 저장소가 아니라 `%h/hwpx-web/`에 복사한 것을 쓴다.
- `hwpx-web.env.example`: §8의 변수. 비밀값은 없다.
- `Caddyfile.site`: `hwpx.ticket-signal.co.kr` 사이트. 본문 21MB, `/healthz` 차단, 접속 주소 덮어쓰기, 액세스 로그 제외.
- `Caddyfile.redirect`: `ticket-signal.co.kr/hwpx`를 새 주소로 308 이동.
- `activate-domain.sh`: 현재 Caddyfile에 위 둘을 더해 검사·백업·적용하고, 실패하면 되돌린다. `--check`는 바뀔 내용만 보인다.

`flush_interval -1`은 넣지 않는다. SSE는 없어도 바로 전달되는 것을 확인했고, 이 값을 넣으면 브라우저가 끊어도 뒤쪽 요청이 취소되지 않을 수 있다.

- `README.md`: 빌드 → 복사 → 설정 → 서비스 시작 → Caddy 검사와 적용 → 확인. 되돌리기는 Caddy 조각을 빼고 서비스를 멈추는 것으로 끝난다. 지울 데이터는 없다.

## 10. 역할별 파일 경계

겹치는 파일은 없다. 다른 역할의 파일을 고쳐야 하면 고치지 말고 요청한다.

| 역할 | 고칠 수 있는 파일 | 끝나는 조건 |
|---|---|---|
| **서버** | `web/Cargo.toml`, `web/src/**`, `web/tests/*.rs`, `hwpdoc/flow.rs`, `hwpdoc/prompts.rs`, `hwpdoc/mod.rs`, 새 `hwpdoc/general.rs`·`hwpdoc/general/PROMPT.md`, `hwpdoc/tests.rs`(추가만), 새 `crates/andomi-docfmt/rules/general.v1.json`, 루트 `Cargo.toml`, `Cargo.lock` | §11.1, §11.2 통과 |
| **화면** | `web/ui/**`(`app.html`, `login.html`, `login.js`, `app.js`, `app.css`, `host.js`, `web-init.js`), `web/build-assets.mjs`, `ui/host.js`(새로 만듦), `ui/docpanel.js`, `ui/live-editor.js`, `ui/studio-host.js` | §11.3 통과, 설치형 화면 시험 통과 |
| **QA·배포** | `web/e2e/**`(`run.mjs`, `fake-openai.mjs`, `proxy.mjs`), `web/deploy/**` | §11.4 통과, 보고 |

- 아무도 고치지 않는 것: `tauri/**`, `ui/docpanel.html`, `ui/docpanel.css`, `hwpdoc/source/**`, `hwpdoc/templates/**`, 기본 규칙 파일, 프롬프트의 금지 목록.
- 순서: 서버와 화면은 §4와 §6.1을 기준으로 동시에 시작한다. QA는 가짜 서버를 먼저 만들고 두 역할이 끝나면 종단 시험을 돌린다.
- 조립 결과는 `target/hwpx-web/`에 둔다. 빌드 폴더를 새로 만들지 않는다.

## 11. 테스트 목록

### 11.1 라이브러리 (`cargo test`)

1. 기존 테스트가 수정 없이 통과한다. `Style::Auc` 결과는 기존 함수와 바이트까지 같다.
2. 웹용 AUC 지시문에 "안도미"가 없고 원문 5개는 그대로 들어 있다.
3. 일반 형식: 지시문과 만든 HWPX의 모든 항목에 `안양`, `AUC`, `안도미`, `공사`가 없다.
4. 일반 형식: 제목·섹션·목록·표가 든 JSON이 문서가 되고 다시 열린다. 사진, 큰 표, 다른 `type`은 정해진 코드로 거절한다.
5. 일반 형식: 부분 문서가 섹션마다 만들어지고 마지막 부분 문서와 완성본의 본문이 같다. 개인정보가 있으면 `auc_privacy`다.
6. 일반 형식의 첫 질문에 요지·공문서 선택지가 나오지 않고, `notes.fill`에 결재일자·문서번호가 없다.

### 11.2 서버 (`cargo test`, 가짜 서버는 루프백)

1. 설정: 시험 주소 + 운영 공개 주소, 루프백이 아닌 수신 주소, 열린 비밀값 파일은 모두 시작 거부.
2. 클라이언트 ID가 없으면 첫 화면이 API 키 화면이고 GPT 버튼이 보이지 않는다. `/auth/login`은 OpenAI로 보내지 않는다. ID가 있으면 버튼이 보인다.
3. 콜백: `state` 없음·다름·만료·재사용, 다른 브라우저의 거래, `error=access_denied`를 모두 거절.
4. ID 토큰: 서명, `alg`, `iss`, `aud`, `exp`, `nonce`, `sub`가 틀리면 각각 거절. 키가 바뀌면 JWKS를 한 번 다시 받는다.
5. 공개·비밀 클라이언트의 토큰 요청 모양이 문서와 같다.
6. 쿠키 속성과 경로, 로그인할 때 세션 ID 교체, 유휴·최대 만료, 로그아웃 뒤 거절.
7. `/api/*` 전부: 세션 없음 401, CSRF·Origin 틀림 403, 세션이 바뀐 탭 409.
8. **세션 분리:** B가 A의 작성 ID로 `view`를 부르면 `null`. A의 취소·동의가 B에 영향을 주지 않는다.
9. 동의 전, `ai`가 `ready`가 아닐 때, 개인정보가 있을 때 OpenAI 호출이 0회다.
10. 만료 직전에 동시에 요청해도 갱신은 1회다. `invalid_grant`와 네트워크 오류를 구분한다.
11. Responses: 조각난 스트림, 중간 끊김, `response.failed`, 429 재시도, 취소하면 위쪽 연결이 닫힘.
12. 문서 작업은 정상 20MiB, 문단 3만 개, 깨진 파일, 20MiB 초과, 작업 시간 초과와 계정별 대기, 느린 업로드와 수신 중단, 작업 프로세스 환경에 비밀값이 없음을 확인한다. 같은 계정의 6개 세션이 느린 HWP·HWPX 또는 멈춘 업로드를 보내도 같은 주소의 다른 계정은 점검할 수 있다.
13. 응답 헤더가 §6.4와 같고 CORS 허용은 `/studio/*`에만 있다. `..`와 인코딩된 경로는 404.
14. 로그를 모아 토큰·코드·문서 글·파일 이름 표식이 없는지 확인한다.

15. `/auth/key`: 정상 키, 잘못된 키, 403·404, 429, 시간 초과, 접속 실패가 각각 정해진 코드로 끝난다. 200이 아니면 쿠키도 세션도 생기지 않고 기존 세션은 남는다.
16. `/auth/key`: `Origin`·`Content-Type`이 틀리면 403, 4KB 초과는 413, 모양이 틀린 키는 OpenAI를 부르지 않는다. 횟수를 넘기면 429이고 OpenAI를 부르지 않는다.
17. **키 분리:** A와 B가 서로 다른 OpenAI 키로 동시에 작성할 때 가짜 서버가 받은 키가 각자의 것이다. 같은 키를 넣은 두 세션도 작성 ID와 동의를 공유하지 않는다.
18. 로그아웃·만료·키 교체 뒤에는 이전 키로 가는 요청이 0회다. 진행 중인 요청은 닫힌다.
19. **다른 제공자 거절:** `/auth/key`의 `provider`가 `gemini`·`exaone`·`claude`·빈 값·없음이면 `invalid_input`이고 쿠키·세션·밖으로 나간 요청이 없다. `/api/ai/*` 본문의 `provider`도 거절한다. OpenAI로 간 모든 작성 요청에 `store:false`가 있다. 쓰는 중 401이면 `key_rejected`로 바뀐다.
20. 표식이 든 키로 정상·실패 흐름을 모두 돌린 뒤 로그, 모든 응답 본문과 헤더, 작업 프로세스의 환경에 표식이 없다. 서버 환경에 `OPENAI_API_KEY`를 넣어도 쓰이지 않는다.

### 11.3 화면

1. 바꾼 JS는 `node --check`. 자산 조립의 치환 개수가 다르면 실패한다.
2. 설치형 회귀: `spikes/s1s2/dev/studio-test.mjs`를 전체로 돌린다. 시험 파일은 고치지 않는다.
3. 조립한 화면 파일(Studio 번들과 내려받은 라이선스 제외)에 `안도미`, `말풍선`, `이 PC`, `tauri.localhost`가 사용자에게 보이는 글로 남지 않는다. 공유 파일의 기본 문구는 `host.js`가 덮어쓰는지로 확인한다.

4. 키 입력칸보다 앞에 별도 과금 안내가 보이고 발급 버튼 주소가 맞다. 동의 창에 OpenAI 전송과 회사 규정 안내가 모두 보이고, 체크 전에는 보낼 수 없다. 조립한 화면 파일(Studio 번들과 설치형 공유 파일 제외)에 Gemini가 없다.

### 11.4 종단 시험 (`node web/e2e/run.mjs`)

`proxy.mjs`가 배포용 `Caddyfile.site`를 그대로 쓰고 `/accounts/`에 감시용 가짜 페이지를 둔다. 가짜 OpenAI는 키 확인과 Responses, 그리고 진짜 RSA 서명으로 GPT 로그인을 흉내 낸다. 1~8번은 9~12번에서 만든 키 세션으로 돌려도 되지만, GPT 로그인으로 들어가 작성까지 가는 흐름을 한 번은 남긴다.

1. 처음 접속 → 첫 화면 → GPT 로그인 → 편집기 → 작성 1회(클라이언트 ID를 넣은 실행).
2. **일반 형식:** 형식 선택 → HWPX 열기 → 글자 입력 → 동의 → 대화 → 작성 → 저장 → 저장한 파일 다시 열기. 입력한 글과 AI 글을 각각 확인한다.
3. **안양도시공사 형식:** 형식 선택 → 대화 → 작성 → 저장 → 다시 열기. 표지와 본문을 확인한다.
4. 문단 다듬기 1회와 되돌리기, 점검 1회.
5. 브라우저 두 개로 다른 계정에 로그인해 문서·대화·작성 ID가 섞이지 않는지 확인.
6. Studio 프레임에서 부모, 쿠키, `/accounts/`에 접근할 수 없고 감시 페이지 요청이 0건. `/studio/index.html`을 직접 열어도 같다.
7. 편집 중 세션을 만료시켜도 문서가 남고, 새 탭에서 다시 로그인한 뒤 이어서 작성된다.
8. 외부 주소 요청 0건. 콘솔 오류와 CSP 위반이 없다(알려진 Worker 거부는 제외 목록에 적는다).

9. **OpenAI 키:** 클라이언트 ID 없이 실행 → 첫 화면이 키 화면이고 GPT 버튼 없음 → 키 입력 → 일반 형식 작성 → 저장 → 다시 열기.
10. **안양도시공사 형식:** 키 입력 → 동의 창 안내 확인 → 작성 → 저장 → 다시 열기. `provider:"gemini"`로 `/auth/key`를 직접 부르면 거절된다.
11. 잘못된 키는 거절되고 편집기가 열리지 않는다. 올바른 키로 바로 다시 들어갈 수 있다.
12. 브라우저 두 개에서 다른 키로 동시에 작성해 키·문서·대화가 섞이지 않는다. 끝나면 서버 로그, `localStorage`, `sessionStorage`, 주소, 화면 글에 키가 없는지 확인한다.

한 번만 확인할 것: 같은 흐름의 9번을 이 서버의 Caddy 바이너리로 `admin off`, 루프백 포트에서 돌린다. `/etc/caddy`는 건드리지 않는다.

명령: `cargo fmt --all -- --check`, `cargo test --offline --locked`(의존성을 받은 뒤), 바꾼 JS마다 `node --check`, 위 종단 시험.

## 12. 확인 필요

| 항목 | 누가 | 그 전까지 |
|---|---|---|
| OpenAI 신청과 클라이언트 ID. 공개 게시 전에는 등록한 조직의 구성원만 로그인할 수 있다 | 사용자 | API 키로 쓴다. GPT 버튼은 숨긴다 |
| 진짜 OpenAI 키로 확인 요청과 작성이 되는지, `gpt-6-luna`의 한국어 작성 품질 | 사용자 키로 배포 전 1회 | 가짜 서버로만 시험 |
| 회사 규정이 회사 문서를 개인 OpenAI 키로 보내는 것을 허용하는지 | 사용자·회사 | 동의 창에서 규정을 따르라고 안내한다 |
| `store:false`일 때 OpenAI가 입력을 따로 보관하는지와 그 기간 | 공개 전 OpenAI 데이터 정책에서 확인 | 보관하지 않는다고 말하지 않는다 |
| 웹 클라이언트의 플랜 범위, `resource`, 갱신 토큰 제공 여부, 모델 목록 응답 모양 | OpenAI 답변 | 설정값을 비워 GPT 세션의 AI를 끈다 |
| 클라이언트 종류(공개·비밀) | OpenAI 답변 | 둘 다 구현하고 시험 |
| 계정 보안 알림(back-channel logout)이 필수인지 | OpenAI 답변 | 구현하지 않는다. 세션에 `sub`와 `sid`를 둬서 나중에 붙일 수 있다 |
| 공식 로그인 버튼 이미지 사용 조건 | 사용자·OpenAI | 글자 버튼 |
| 공개 웹에서 누구나 안양도시공사 서식(로고 포함)으로 문서를 만들 수 있어도 되는지 | 사용자 | 요청대로 선택지에 넣는다. **공개 전에 확인을 권한다** |

OpenAI 말고 다른 AI 제공자는 넣지 않는다.
