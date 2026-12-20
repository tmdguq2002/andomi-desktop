# R6–R7 · 공문서 도우미를 "한글처럼 편집하는 창"으로 바꾸는 방법 조사

작성 2026-12-19. 코드 변경 없음. 대상 요청: "공문서 도우미를 누르면 새로 만들기/불러오기를 고르고, rhwp로 한글처럼 편집·작성할 수 있게. AI 기능은 한글 메뉴를 누르듯이 쓸 수 있게."

조사 당시: 400×660 패널, 탭 4개(새 문서/파일 서식/표지/AI 양식), 엔진 `crates/andomi-hwpdoc`(rhwp `=0.9.2`, Rust). 이전 설계는 [rhwp-migration.md](rhwp-migration.md).

## 1. 확인 방법

- `gh api`로 저장소 구조, `rhwp-studio`·`npm/editor`·`rhwp-desk` 문서를 읽었다. 저장소 HEAD(c200afa5, 2026-12-08)의 `rhwp-studio`, `npm`을 sparse clone했다(`/tmp/rhwp-src/repo`).
- npm `@rhwp/core@0.9.2`의 wasm을 `pkg/`에 넣고 rhwp-studio의 **오프라인 데스크톱 번들**(`build-desktop.mjs`, `RHWP_WITHOUT_AI=1 RHWP_WITHOUT_HWPCTRL=1`)을 빌드했다(`/tmp/rhwp-src/dist-desktop`). JS는 HEAD, wasm은 0.9.2라 버전이 정확히 맞지는 않는다. 실제 구현은 v0.9.2 태그 기준으로 빌드해야 한다.
- 헤드리스 Chromium(puppeteer-core)으로 번들을 띄워 메뉴, 입력, CSP, 외부 요청, `@rhwp/editor` iframe 임베드 API를 시험했다(스크립트 `/tmp/rhwp-tools/*.mjs`). WebView2(Windows)에서의 실행은 **미확인**이다.

## 2. 확인 결과

| # | 항목 | 결과 | 근거 |
|---|---|---|---|
| 1 | rhwp에 WYSIWYG 편집기가 있는가 | **있음** | `rhwp-studio`(TypeScript 약 14만 줄, Vite) + wasm 엔진. 온라인 데모 `edwardkim.github.io/rhwp`. 임베드용 `@rhwp/editor`(iframe SDK, 0.9.2), 저수준 `@rhwp/core`(wasm, 0.9.2) |
| 2 | 라이선스 | MIT | rhwp-studio·@rhwp/editor·@rhwp/core 모두 MIT. 번들 글꼴은 대부분 OFL이나 `Cafe24*`, `Happiness-Sans`는 별도 PDF 라이선스(검토 필요, 빼도 됨) |
| 3 | 편집 기능 | 확인 | 실제 메뉴: 파일, 편집(되돌리기·다시 실행, 오려 두기·복사·붙이기, 모양 복사, 찾기·바꾸기), 보기(배율, 쪽 맞춤, 조판 부호), 입력(도형, 그림, 글상자, 수식, 각주, 문자표, 하이퍼링크), 서식(진하게, **글자 모양 Alt+L, 문단 모양 Alt+T**, 글머리표, 정렬, 줄 간격, 스타일), 쪽(편집 용지, 머리말·꼬리말, 쪽 나누기, 단), 표(만들기, 셀 합치기·나누기, 줄/칸 추가, 테두리, 계산식). 눈금자와 쪽 보기가 있다. 등록 명령 195개. 헤드리스에서 새 문서에 글자를 입력해 화면에 그려지는 것을 확인했다 |
| 4 | 성숙도 | 0.x, 활발 | 0.9.0(11-08) → 0.9.1(11-18) → 0.9.2(12-06). 스타 4,247. e2e 테스트 수십 개. 1.0 전이라 API·동작이 자주 바뀐다 |
| 5 | 오프라인 번들 크기 | 76MB(압축 tar 47MB) | `rhwp_bg.wasm` 29.2MB, `canvaskit.wasm` 7.3MB, JS·CSS 약 2MB, 글꼴 30MB(48개) |
| 6 | 외부 연결 | **없음(조건)** | 번들 JS에 `cdn.jsdelivr.net` 글꼴 주소 264개가 있으나 데스크톱 빌드는 `__RHWP_DISABLE_EXTERNAL_WEBFONTS__ = true`로 끈다. 시험 중 외부 요청 0건(data:/blob:만). 내장 AI 패널(Claude/OpenAI/Gemini)은 `RHWP_WITHOUT_AI=1`로 번들에서 빠진다. CSP `connect-src 'self'`로 한 번 더 막을 수 있다 |
| 7 | CSP | `'wasm-unsafe-eval'` 필요 | `script-src 'self' 'wasm-unsafe-eval'; worker-src 'self' blob:; img-src/font-src 'self' data: blob:`로 정상 동작. `'wasm-unsafe-eval'`을 빼면 `WASM 초기화 실패: CompileError`. `unsafe-eval`, 인라인 스크립트는 필요 없다. Tauri CSP는 앱 전체에 적용되므로 다른 창도 이 값을 받는다 |
| 8 | iframe 임베드(`@rhwp/editor` `createStudio`) | **동작** | 같은 출처로 띄운 오프라인 번들에서 `loadFile(hwpx)`→`{pageCount:2}`, `getSelectionContext()`, `getDocumentState()`(SHA 포함), `exportHwpx()`(9,596B), `commands.list()` 동작. `?chrome=embed`이면 파일 명령(새로·열기·저장·인쇄·PDF·HTML 내보내기)이 빠져 파일 입출력을 호스트가 맡는다. SDK는 HTTP(S) 출처만 받는다. Tauri Windows 기본 출처 `http://tauri.localhost`가 통과하는지는 **미확인** |
| 9 | 데스크톱 호스트 방식(`window.rhwpDesktopHost`) | 문서 확인 | Studio를 최상위 페이지로 띄우고 호스트가 열기·저장 대화상자와 디스크 쓰기를 맡는 v1 메시지 규약(`load.chunk`, `export.chunk`, `saved`, 128MiB 한도). 파일 경로는 호스트만 갖는다. 다만 선택 문단 읽기·바꾸기 같은 AI용 API는 이 규약에 없다. 실제 연결은 **미확인** |
| 10 | AI에 쓸 편집 API | 확인 | `getSelectionContext()` → `applyTextCommand()`(문서 epoch·변경 번호·SHA로 묶어 문단 하나를 바꿈, `revertTextCommand()`로 되돌림). 대상은 컨트롤·혼합 서식 없는 본문 문단 전체, 4,000자까지. 실제 바꾸기 호출은 **미확인** |
| 11 | 플러그인으로 메뉴 추가 | 제한 | Studio 플러그인은 빌드 시 허용 목록(`resolvePlugin`)에 있는 것만 로드한다. 안도미 메뉴를 Studio 메뉴 안에 넣으려면 Studio 소스를 고쳐야 한다(fork 유지 부담) |
| 12 | 메모리 | 약 440MB | 헤드리스 Chromium 자식 프로세스 RSS 합(임베드+작은 문서). WebView2 수치는 **미확인** |
| 13 | 한글 글꼴 표시 | 미확인 | Linux 헤드리스에는 한글 시스템 글꼴이 없어 일부가 네모로 보였다. 번들 글꼴과 Windows 글꼴로 표시되는지는 Windows에서 확인한다. 저장 파일의 글꼴 이름은 바뀌지 않는다 |
| 14 | `rhwp-desk`(rhwp의 Tauri 앱) | 참고만 | Windows 데스크톱 워크벤치(1480×920, `csp: null`, ureq로 OpenAI 호환 서버 호출). 편집기 임베드 사례로 쓰기 어렵다 |
| 15 | 큰 창 크기 | 1100×760 충분 | 헤드리스 1100×760에서 메뉴, 도구 상자 2줄, 눈금자, A4 한 쪽 폭이 잘리지 않는다 |

## 3. 넣는 방법 비교

| | (A) rhwp-studio 웹 편집기 임베드 | (B) Rust 렌더링(SVG) + IPC 편집 | (C) 자체 간이 편집기(문단 목록) → rhwp 저장 |
|---|---|---|---|
| 가능 여부 | 가능(헤드리스에서 임베드·입력·내보내기 확인) | 이론상 가능 | 가능 |
| "한글처럼" | 가깝다(메뉴, 도구 상자, 쪽 보기, 실행 취소, 표·그림) | 커서, 한글 IME 조합, 선택, 줄 단위 히트 테스트를 새로 만들어야 한다 | 아니다(문단 목록과 단계 선택 정도) |
| 파일 입출력 | `?chrome=embed`로 파일 명령을 끄고 Rust가 대화상자·경로 검증·원자적 저장을 맡는다. 바이트만 오간다 | Rust | Rust |
| 외부 연결 | 빌드 플래그 2개 + CSP로 차단 | 없음 | 없음 |
| 설치본 | 약 +45~50MB(압축, 글꼴 정리 시 감소) | 작음 | 작음 |
| CSP | `'wasm-unsafe-eval'`, `worker-src blob:` 추가 | 변경 없음 | 변경 없음 |
| 엔진 이중화 | wasm(편집)과 Rust(`andomi-hwpdoc`, 생성·규칙 적용)가 같은 rhwp 버전이어야 한다 | 단일 | 단일 |
| 작업량 | 약 8.5일 | 6~10주 이상 | 약 3~4일 |
| 주요 위험 | 번들 빌드 재현성(wasm-pack, Node), Tauri iframe 출처·IPC 경계, WebView2 메모리, rhwp 0.x 변경 | 사실상 편집기 재개발 | 요청과 다름 |

## 4. 권고안: (A) 임베드, `?chrome=embed` + 안도미 메뉴줄

### 4.1 구성

- **창**: 공문서 도우미 항목을 누르면 편집 창 하나(`docedit`)를 연다. 400×660 패널은 없앤다. 첫 화면에서 [새로 만들기], [불러오기], [마크다운으로 만들기], [AI 양식으로 만들기]를 고른다.
- **화면**: 맨 위에 안도미 메뉴줄(파일 · 공문서 · AI)을 두고, 그 아래를 iframe의 rhwp-studio(`ui/studio/index.html?chrome=embed`)로 채운다. Studio의 편집·서식·입력·표·쪽 메뉴와 도구 상자는 그대로 쓴다.
- **파일(안도미 메뉴)**: 새로 만들기, 열기, 저장, 다른 이름으로 저장. 대화상자와 쓰기는 Rust(`rfd`, R1의 경로 검증·`same_file`·원자적 저장)가 맡는다. 화면은 `loadFile(bytes)`, `exportHwpx()/exportHwp()`로 바이트만 주고받는다. 경로는 화면에 보내지 않는다. 저장하지 않은 변경(`dirty`)이 있으면 창을 닫거나 새 문서를 열 때 묻는다.
- **엔진 역할**: 편집은 wasm(Studio). 마크다운→HWPX 생성, 공문서 규칙 일괄 적용, 표지는 지금의 Rust `andomi-hwpdoc`을 그대로 쓰고 결과 바이트를 Studio에 다시 연다. 두 rhwp 버전을 같은 값(0.9.2)으로 고정한다.
- **빌드**: rhwp v0.9.2 태그 소스로 `build-desktop.mjs`를 `RHWP_WITHOUT_AI=1 RHWP_WITHOUT_HWPCTRL=1`로 빌드하고 CI가 `ui/studio/`에 넣는다(저장소에는 넣지 않음, 해시 검증). wasm은 같은 태그로 빌드하거나 npm `@rhwp/core@0.9.2`를 쓴다. 라이선스가 따로인 글꼴(`Cafe24*`, `Happiness-Sans`)은 뺀다.
- **CSP**: `script-src 'self' 'wasm-unsafe-eval'; worker-src 'self' blob:; img-src 'self' data: blob:; font-src 'self' data: blob:; connect-src 'self' ipc: http://ipc.localhost`. 외부 주소는 넣지 않는다.

### 4.2 AI 메뉴와 "전송 전 매번 미리보기·확인"

원칙은 그대로 유지한다. **EXAONE으로 나가는 것은 모두 Rust가 만든 미리보기와 확인 대화상자를 거친다.** 로컬 기능은 확인 없이 실행한다.

| 메뉴 | 보내는가 | 흐름 |
|---|---|---|
| 공문서 › 규칙 서식 적용 | 아니요 | `exportHwpx` → Rust `restyle` → `loadFile`. 다시 열기라 Studio 실행 취소 기록이 지워지므로 "되돌리기 기록이 지워져요" 확인 한 번 |
| 공문서 › 표지 넣기… | 아니요 | 기존 표지 입력 대화상자 → Rust → `loadFile`(같은 경고) |
| 공문서 › 마크다운으로 새 문서… | 아니요 | 입력·검사 대화상자 → Rust `create` → 새 문서로 열기 |
| AI › AI 양식으로 새 문서… | 예 | 양식 필드 입력 → `docs_ai_preview`(Rust가 보낼 글 전체 생성) → **확인 대화상자**(받는 곳, 전체 내용, 글자 수, 만료) → `docs_ai_send` → 결과 마크다운 검사 화면 → [새 문서로 열기] |
| AI › 선택 문단 다듬기… | 예 | `getSelectionContext()`로 대상 문단 하나 확인(조건이 안 맞으면 안내) → 문단 글을 Rust에 넘겨 미리보기 생성 → **확인 대화상자**("선택한 문단이 포함돼 있어요" 강조) → 응답을 전후 비교로 보여 줌 → [바꾸기]면 `applyTextCommand`, 바꾼 뒤에도 [되돌리기]는 `revertTextCommand` |
| AI › 제목 후보… | 예 | 기존 `cover-title`과 같음 |

- 미리보기 ID 1회 사용·만료, 잠금 시 비우기(`docs://cleared`)는 기존 규약을 그대로 쓴다. 편집 창의 문서 자체는 잠금 때 닫지 않지만, 보낼 내용과 응답은 지운다.
- 응답이 문서에 들어가기 전 항상 사람이 [바꾸기]/[새 문서로 열기]를 누른다. 자동 적용은 하지 않는다.
- Studio 내장 AI는 빌드에서 빼므로 메뉴가 두 벌이 되지 않는다.

### 4.3 창 크기와 "스크롤 없음" 원칙

- 편집 창은 크기 조절 가능, 기본 1100×760, 최소 960×600으로 한다. 1366×768 노트북은 작업 표시줄을 빼면 약 728px라 기본 높이를 작업 영역에 맞춰 줄이거나 최대화로 연다.
- "스크롤 없음"은 고정 크기 패널(말풍선, 400×660)의 원칙이다. 편집 창은 예외로 두고, **문서 영역만** 스크롤한다. 메뉴줄, 대화상자, 첫 화면은 스크롤 없이 보이게 한다. 이 예외를 문서에 적는다.

## 5. 대안

- **(C) 간이 편집기**: 문단 목록(단계 선택, 글 입력, 표는 마크다운)만 편집하고 rhwp로 저장한다. 3~4일, 번들·CSP 변경이 없다. 대신 "한글처럼"은 아니다. (A)의 위험(§6)이 막히면 이쪽으로 간다.
- **(A') 데스크톱 호스트 방식**: Studio를 최상위 페이지로 열고 `window.rhwpDesktopHost`로 파일만 연결한다. Studio 파일 메뉴를 그대로 쓸 수 있으나 AI용 선택·바꾸기 API가 없어 AI 메뉴를 붙이려면 Studio를 고쳐야 한다.
- **(B)**는 권하지 않는다.

## 6. 위험과 막히는 조건

| 위험 | 확인 방법 | 막히면 |
|---|---|---|
| WebView2에서 `http://tauri.localhost` 출처를 SDK가 받는지, iframe 안 Studio가 안도미 IPC를 부를 수 없는지 | 1단계에서 Windows CI 산출물로 실기 | 출처가 막히면 `useHttpsScheme` 시험. iframe이 IPC를 부를 수 있으면 명령마다 호출 프레임 URL 검사 추가 |
| Studio 번들 빌드 재현성(Node, wasm-pack, 태그 고정) | CI에서 해시 비교 | npm `@rhwp/core` wasm 사용 |
| 설치본 +45~50MB, 메모리 약 440MB | CI 크기, 실기 작업 관리자 | 글꼴 정리. 그래도 크면 사용자 판단 |
| wasm과 Rust의 rhwp 버전 차이 | 둘 다 0.9.2 고정, 왕복 테스트 | 생성도 wasm 쪽으로 옮김(추가 2일) |
| `applyTextCommand` 조건(혼합 서식·컨트롤 없는 문단) | 실제 공문서로 시험 | 다듬기 결과를 "복사" 버튼으로만 제공 |
| 휴먼명조 등 한컴 글꼴이 없는 PC의 화면 표시 | 실기 | 화면만 대체 글꼴, 저장 글꼴명은 유지된다고 안내 |
| rhwp 0.x 변경 | 버전 고정 | - |

## 7. 사용자에게 물어야 할 결정

1. **편집기 방식**: (A) rhwp 편집기 임베드(한글과 비슷, 약 8.5일, 설치본 +45~50MB, 메모리 증가) / (C) 간이 편집기(3~4일, 한글과는 다름).
2. **400×660 패널**: (a) 없애고 편집 창 하나로(권고) / (b) 패널은 "새로 만들기·불러오기" 선택용으로 남기고 편집 창을 따로 연다.
3. **AI 결과 넣는 방식**: (a) 선택 문단 다듬기는 미리보기 후 [바꾸기]로 문단을 바꾼다(권고, 되돌리기 가능) / (b) 결과를 새 문서나 복사용으로만 주고 문서는 사람이 직접 고친다.

## 8. 예상 작업량 (권고안 A, 구현 에이전트 1명)

| 단계 | 내용 | 예상 |
|---|---|---|
| 1 | Studio v0.9.2 오프라인 번들 CI 빌드(AI·hwpctrl 제외, 외부 글꼴 차단, 글꼴 정리, 해시), CSP 변경, Windows에서 iframe 출처·IPC 경계 확인 | 1.5일 |
| 2 | 편집 창(크기, 첫 화면), 파일 메뉴 IPC(열기·저장·다른 이름, `dirty` 확인, 경로 검증 재사용) | 2일 |
| 3 | 공문서 메뉴(규칙 적용, 표지, 마크다운→새 문서)를 `andomi-hwpdoc`과 연결 | 1일 |
| 4 | AI 메뉴(양식→새 문서, 선택 문단 다듬기 미리보기·확인·전후 비교·바꾸기·되돌리기, 제목 후보), 다듬기용 양식 추가 | 1.5일 |
| 5 | 400×660 패널 정리, 스텁과 헤드리스 e2e(메뉴, 확인 대화상자, 외부 요청 0건, CSP) | 1.5일 |
| 6 | 문서(docs-helper, integration-trial IPC 표, 이 문서), Windows CI 크기·메모리 기록 | 1일 |
| | 합계 | **약 8.5일** + 사용자 실기 |

## 9. R7 구현과 검증

2026-12-20에 A 방식, 단일 창, 전후 비교 후 바꾸기로 확정했다. §1~8은 조사 당시 기록이다. 창과 capability 이름은 호환성을 위해 `docpanel`을 유지하고 내부를 편집기로 교체했다. [메뉴와 IPC 계약](../docs-helper.md#3-편집-창)을 참고한다.

### 출처와 명령 경계

- 같은 출처로 만든 iframe은 Chromium에서 부모의 모의 `__TAURI__.core.invoke`를 호출할 수 있었다. 부모는 `http://tauri.localhost/docpanel.html`, 편집기는 `http://studio.localhost/index.html?chrome=embed&renderer=canvas2d`로 분리했다. 두 주소 모두 앱 내부 프로토콜이며 별도 HTTP 서버가 필요 없다.
- 앱의 `frame-src`는 Studio만 허용한다. `docs_helper/studio.rs`는 편집 창에서 요청한 번들 경로만 읽는다. Studio의 CSP는 자체 리소스, WASM, 로컬 글꼴과 blob 워커를 허용하며 연결은 자기 출처로 제한한다. iframe sandbox는 스크립트 실행과 고유 출처 유지만 허용한다.
- `studio-host.js`가 고정된 목적지에 MessagePort를 넘긴다. v1 세션, 요청 ID와 응답 구조를 고정 SDK가 검사한다. 초기화 실패 시 기존 window 메시지 방식으로 전환하지 않는다. 허용 요청은 ready, loadFile, exportHwpx, exportHwp, notifySaved, getDocumentState, getSelectionContext, applyTextCommand, revertTextCommand다. Studio 메시지를 앱 명령으로 전달하는 경로는 없다.
- Tauri는 등록된 프로토콜도 로컬로 취급한다. 창 URL만으로 호출 프레임을 식별할 수 없으므로 최상위 편집 페이지에만 창마다 생성한 인증값을 설정한다. Rust에서 편집 창의 앱 명령을 처리하기 전에 명령 이름과 헤더를 검사하고 각 명령에서 창 라벨과 페이지를 다시 확인한다. 키와 파일 경로는 iframe으로 보내지 않는다.
- Studio 출처에서만 IndexedDB를 비활성화해 rhwp 복구 초안은 해당 프레임 메모리에만 남긴다. 비정상 종료 후 자동 복구는 지원하지 않는다.
- Studio의 파일 메뉴에는 쪽 설정 등만 남는다. 열기와 저장은 상단 안도미 메뉴에서 한다. 새 문서를 준비하는 동안에만 이전 iframe과 새 iframe이 공존하므로 이때 메모리가 더 필요하다.

### 빌드와 시험

`spikes/s1s2/studio/studio.lock.json`은 v0.9.2 커밋, npm 무결성 값, WASM SHA-256을 고정한다. 새 체크아웃에서 `node spikes/s1s2/studio/build.mjs <rhwp 경로>`를 실행한다. 기존 출력이 있으면 덮어쓰지 않으므로 비교 빌드는 두 번째 인수에 빈 UI 경로를 지정한다. CI는 통합 시험판에서만 번들을 만들고 Rust 시험이 만든 샘플을 사용한다.

`dev/studio-test.mjs`는 CHROME, PUPPETEER(모듈 경로), ANDOMI_HWPDOC_SAMPLES를 받아 실제 Studio와 모의 IPC를 시험한다. 로컬 Chromium에서 부모 접근 거부, 위조 메시지 무시, 외부 네트워크 요청 0건, 새 문서 입력·미저장 보호, HWP/HWPX 내보내기, AI 확인·비교·바꾸기·되돌리기를 확인했다. 파일 대화상자와 EXAONE은 스텁이며 서식과 표지 생성은 Rust 테스트로 따로 확인한다. Linux 재빌드 결과 Studio 폴더는 66.1 MiB였다.

Windows CI는 번들, NSIS, MSIX 크기와 Chromium 호스트의 JS 힙을 기록한다. JS 힙 측정에는 WebView2 프로세스 전체 메모리가 포함되지 않는다. 설치본에서 다음을 확인한다.

1. WebView2에서 두 출처와 MIME·CSP, 헤더 전달, 명령 거부와 정상 편집을 확인한다.
2. 한글 IME, 글꼴 대체, 최소 크기·고배율 작업 영역, 창 닫기와 잠금을 점검한다.
3. 실제 파일 대화상자, 동일 경로 거부, 외부 변경 감지, 저장 후 한글 재열기를 확인한다.
4. 작업 관리자에서 시작 전, 편집 중, 문서 교체 중과 종료 후의 앱 및 WebView2 메모리를 기록한다.
