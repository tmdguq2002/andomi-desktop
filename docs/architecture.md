# 안도미 데스크톱 도우미: 시스템 설계 (T1)

- 문서 상태: 초안 v1 (Architect, 2026-12-15)
- 범위: 설계만 담는다. 구현 코드와 스캐폴딩은 없다.
- 표기: "미확인"은 공식 수치나 문서로 확인하지 못한 값이다. "추정"은 경험치라서 실측이 필요하다.
- 확정된 요구 (사용자 결정 반영)
  - 배포: 1차는 사용자 본인 Windows PC에서 로컬 테스트(MSIX 사이드로드 또는 개발용 설치)를 하고, 검증이 끝나면 Microsoft Store에 낸다. 사내 일괄 배포 시나리오는 이번 범위에서 뺀다.
  - 기능: P0은 배경 제거, PDF 합치기, PDF 나누기다. P1(이번 범위)은 얼굴 블러와 한글(HWP/HWPX)→PDF다. P2는 해상도 키우기다. AI 에이전트는 확장 지점만 둔다.
  - 테스트: Windows 실기 테스트는 사용자가 직접 한다. 빌드 결과물은 CI(GitHub Actions windows 러너)가 만들어 전달한다. 체크리스트는 `docs/test-checklist.md`에 있다.

---

## 0. 핵심 결정 요약

| # | 결정 | 한 줄 근거 |
|---|---|---|
| D1 | UI 셸은 **Tauri v2**(Rust 코어 + WebView2), 프런트는 **TypeScript + React + Vite**, 패키지 매니저는 bun | 설치 용량이 작다(앱 10~15MB, 추정). Linux에서 UI와 처리기를 대부분 개발·테스트할 수 있다. 투명/항상 위/작업표시줄 숨김/네이티브 파일 드롭(좌표 포함)을 지원한다 |
| D2 | 작업 처리는 **별도 프로세스 `andomi-worker.exe`(Rust)**가 맡는다. 코어와는 stdio NDJSON으로 통신한다 | 모델 OOM이나 손상 PDF로 죽어도 캐릭터 UI는 살아 있다. 강제 취소가 가능하다. UI 셸을 바꿔도(예: WPF 폴백) 처리기는 그대로 쓴다 |
| D3 | 배경 제거 기본 모델은 **IS-Net general-use fp16**이다. ONNX Runtime CPU EP로 실행한다. BiRefNet-lite는 경량화 실험 전용이며 RMBG-1.4/2.0은 배제한다 | §9.1 실측 및 사용자 선택 2A. 데이터셋 조건은 별도 확인 대상이다 |
| D4 | 얼굴 검출은 **YuNet(OpenCV Zoo)**을 1순위로, **MediaPipe BlazeFace(Apache-2.0)**를 2순위로 둔다. InsightFace 계열(SCRFD, RetinaFace 가중치)은 **배제** | 용량이 작고(수백 KB) CPU에서 빠르다. InsightFace 가중치는 비상업 조건이다 |
| D5 | PDF는 **PDFium(BSD/Apache) + `pdfium-render`(MIT/Apache)**로 처리한다. iText, MuPDF/PyMuPDF, Ghostscript(AGPL)와 poppler/pdftk(GPL)은 앱에 넣지 않는다 | 크롬 엔진이라 호환성이 좋고, 나누기 UI용 썸네일 렌더링도 된다 |
| D6 | 한글→PDF는 **사용자 PC에 설치된 한컴오피스 한글을 COM 자동화**로 호출한다. 한글이 없으면 도우미 카드를 "한글 필요" 상태로 비활성화하고 안내한다 | 쓸 만한 비AGPL 오픈소스 HWP 렌더러가 없다. MSIX(full trust)에서 out-of-proc COM 호출은 가능하다. 보안 모듈 등록 문제는 §8.3 참고 |
| D7 | 패키징은 **MSIX 하나의 매니페스트에 채널 2개**(`local-test`: 자체 서명 사이드로드, `store`: Store 제출용 `.msixupload`)를 둔다. 빠른 UI 반복 확인용으로 **NSIS 개발 설치본**(관리자 불필요)을 보조로 만든다 | 사용자 결정 1을 반영 |
| D8 | 캐릭터 애니메이션은 **정지 스프라이트 + 변형(바운스/기울기/좌우 이동/좌우 반전/포즈 교체)**으로 P0을 만든다. 추가 작화는 "있으면 좋음"으로 별도 요청한다 | 원본에 프레임이 없다. 턴어라운드(측면/뒷면)와 응용 포즈 4종으로 상태 표현이 가능하다 |
| D9 | 자산 파이프라인은 **PyMuPDF(빌드 도구 전용, 앱 미번들)**로 OCG 레이어를 끄고 켜며 영역 클립 렌더링 → 투명 PNG 다중 배율 + 히트 마스크 + 메타데이터를 만든다 | 스파이크로 확인함(§6.1) |
| D10 | 앱에는 `ToolRegistry`, `AgentHost`/`LlmProvider`, `chat` 확장 지점만 예약한다. K-EXAONE 2.5 API는 별도 개발 도구에서 먼저 검증한다 | 2026-12-16 사용자 결정 |

---

## 1. 제품 동작 정의 (UX → 시스템 이벤트)

| 단계 | 사용자에게 보이는 것 | 시스템 동작 |
|---|---|---|
| 상주 | 바탕화면에 안도미(투명 배경)가 떠 있다. 대기 모션(숨쉬기/가벼운 바운스) | `pet` 창: 투명, 항상 위(설정으로 끌 수 있음), 작업표시줄 숨김, 트레이 아이콘. 투명 픽셀은 클릭이 통과한다(§4.3) |
| 호버 | 마우스를 올리거나 **파일을 끌고 들어오면** 도우미 카드가 펼쳐진다. 제목 "친구에게 놓으면 바로 그 일을 해요" | `pet` 창이 메뉴 크기로 커진다. OLE 드래그 중에는 마우스 호버 이벤트가 오지 않으므로 **drag-enter도 메뉴 열기 트리거**로 쓴다 |
| 드래그 오버 | 끌고 있는 파일을 받을 수 있는 카드는 강조되고, 못 받는 카드는 흐려진다("PDF만 받아요") | Tauri `DragDropEvent::Enter/Over`(경로, 물리 좌표) → 프런트가 좌표로 카드를 판정 → `jobs.preflight`로 판단 |
| 드롭 | 해당 도우미 캐릭터가 바탕화면으로 걸어 나와 말풍선으로 진행 상태를 보여 준다 | `jobs.submit` → `stage` 창 생성 → `job` 이벤트 구독 |
| 옵션 필요 | (PDF 나누기 범위, PDF 합치기 순서 등) 말풍선 옆에 작은 옵션 패널 | `preflight.needsOptions=true`이면 옵션 UI를 먼저 띄운다 |
| 완료 | 축하 포즈 + "뚝딱! 완성" → 결과 토스트: 파일명, 기능명, 요약, [폴더 열기] [다르게] | `succeeded` 이벤트 → 토스트 렌더. [다르게]는 `jobs.rerun` |
| 실패 | 곤란 표정(대체 표현은 §6.4) + 쉬운 한국어 메시지 + [자세히] | `failed` 이벤트, `error.code`별 문구 |
| 클릭 | 기본은 메뉴 고정 열기. 설정에서 "마지막 결과 이미지 복사"(참고 제품 동작)를 고를 수 있다. 나중에는 "대화창 열기"(AI) | `pet.click` 동작 라우터(§10) |

결과 파일은 원본과 같은 폴더에 접미사를 붙여 저장한다(§5.6 명명 규칙).

---

## 2. 기술 스택 비교와 결정

### 2.1 비교표

| 기준 | **Tauri v2** | Electron | WinUI 3 (.NET) | WPF (.NET 8) |
|---|---|---|---|---|
| 투명·프레임 없음·항상 위·작업표시줄 숨김 | 지원(`transparent`, `decorations:false`, `alwaysOnTop`, `skipTaskbar`, `shadow:false`) | 지원 | **투명 창이 공식적으로 어렵다**(시스템 백드롭 우회, 픽셀 단위 투명 비공식) | 지원(`AllowsTransparency`) |
| 투명 영역 클릭 통과 | 창 전체 단위(`setIgnoreCursorEvents`)만 된다 → 커서 폴링 + 히트 마스크로 토글(§4.3). 창을 캐릭터 크기에 딱 맞춰 영향을 줄인다 | `setIgnoreMouseEvents(true,{forward:true})`로 호버 감지가 쉽다 | 어려움 | **레이어드 창이라 픽셀 알파 기반 통과가 OS 기본 동작** |
| 탐색기 → 특정 캐릭터 영역 드롭 판별 | 네이티브 드롭 이벤트가 **경로와 창 내 물리 좌표**를 준다 → `elementFromPoint`로 카드 판정. 고DPI 좌표 변환은 실기 검증 필요 | DOM 드롭 + `webUtils.getPathForFile` → 요소 단위 판정이 쉽다 | 요소 단위 가능 | **요소 단위 `AllowDrop`이 가장 자연스럽다** |
| MSIX/Store | 번들러가 MSIX를 직접 만들지 않는다(미확인: 최신 tauri-cli 지원 여부) → `--no-bundle` + `makeappx`로 조립. full trust 데스크톱 앱으로 Store 등록 가능 | 같다(electron-windows-store 등) | 기본 지원 | WAP 프로젝트로 지원 |
| 설치 용량(앱 셸) | **~10MB**(WebView2는 OS 것을 씀) | 150~250MB | 30~80MB(자체 포함) | 60~150MB(자체 포함, 트리밍 제한) |
| 유휴 메모리 | WebView2 프로세스군 80~150MB(추정) | 150~300MB(추정) | 낮음 | 낮음(50~100MB, 추정) |
| **Linux에서 개발 편의** | 프런트는 브라우저와 Linux 창에서 실행할 수 있다. Rust 처리기는 Linux에서 테스트된다. `cargo xwin`으로 Windows 교차 빌드 확인 가능 | Linux 실행 가능 | **불가**(빌드·실행 모두 Windows) | 빌드는 `EnableWindowsTargeting`으로 되지만 **실행 불가** |
| 향후 AI 대화창 | 웹 UI라 유리 | 유리 | 보통 | 보통 |

### 2.2 결정: Tauri v2

- 결정적인 이유는 두 가지다. ① Windows PC가 없는 Linux 개발 환경에서 UI와 처리기의 대부분을 실행하고 테스트할 수 있다. ② 설치 용량과 메모리가 Electron보다 훨씬 작다(저사양 공공 PC).
- 알려진 약점은 클릭 통과가 창 단위라는 점과 고DPI 드롭 좌표다. 이 둘은 스파이크 S1/S2(§13)로 먼저 확인한다.
- **폴백 계획**: S1/S2가 실패하면 UI 셸만 **WPF(.NET 8)**로 바꾼다. 처리기(`andomi-worker`)와 IPC 명세는 그대로 재사용한다. D2(프로세스 분리)가 이 폴백을 싸게 만든다.
- WebView2 런타임: Windows 11에는 기본 포함이고, Windows 10에도 Windows Update로 대부분 배포돼 있다. 앱이 시작할 때 버전을 확인하고, 없으면 설치 안내 대화상자를 띄운다(MSIX 안에서 부트스트래퍼를 실행하지 않는다). 최소 버전은 미확인이며 S1에서 정한다.

### 2.3 구성 요소 버전 방침

- Tauri 2.x 최신 안정판, Rust stable, Node LTS/bun, React 19, Vite. 정확한 버전은 BE-01/FE-01에서 lockfile로 고정한다.
- 대상 OS: Windows 10 1809(빌드 17763) 이상 x64. ARM64는 P2(onnxruntime/PDFium ARM64 바이너리가 있으므로 구조상 가능).

---

## 3. 구성도

```mermaid
flowchart LR
  subgraph User["사용자 PC (Windows 10/11)"]
    EXP["탐색기 / 바탕화면\n(파일 드래그)"]
    subgraph PKG["MSIX 패키지 (runFullTrust)"]
      subgraph APP["andomi.exe (Tauri 코어, Rust)"]
        WM["WindowManager\npet / stage / settings / chat(예약)"]
        HIT["HitTester\n커서 폴링 + 히트마스크"]
        JQ["JobQueue + Supervisor"]
        REG["HelperRegistry\n(helper.json 로드)"]
        SET["Settings / History / Log"]
        SYS["SystemBridge\nStartupTask, 트레이, 폴더 열기,\n프레젠테이션 모드 감지, 클립보드"]
        AG["AgentHost (예약, 미구현)"]
      end
      subgraph WV["WebView2 렌더러 (TS/React)"]
        PET["pet 창: 캐릭터 + 카드 메뉴"]
        STG["stage 창: 도우미 액터 + 말풍선 + 토스트"]
        SETW["settings 창"]
        CHAT["chat 창 (예약)"]
      end
      subgraph WK["andomi-worker.exe (Rust, 네트워크 미사용)"]
        P1["bg_remove (ORT)"]
        P2["pdf_merge / pdf_split (PDFium)"]
        P3["face_blur (ORT) - P1"]
        P4["hwp_to_pdf (한글 COM) - P1"]
        P5["upscale (ORT) - P2"]
      end
      MOD[("models/*.onnx\nonnxruntime.dll\npdfium.dll")]
    end
    HWP["한컴오피스 한글\n(사용자 설치, out-of-proc COM)"]
    FS[("원본 폴더\n결과 파일 저장")]
  end
  EXP -- OLE 드롭(경로, 좌표) --> APP
  APP <-- "Tauri invoke / event\n(andomi.job/1)" --> WV
  JQ <-- "stdio NDJSON\n(andomi.worker/1)" --> WK
  WK --> MOD
  P4 -. COM .-> HWP
  WK -- 읽기/쓰기 --> FS
```

### 3.1 프로세스

| 프로세스 | 역할 | 수명 | 권한/제약 |
|---|---|---|---|
| `andomi.exe` | 창 관리, 드롭 수신, 작업 큐, 설정, 로그, 시스템 연동 | 로그인~종료. 단일 인스턴스(이름 있는 뮤텍스 `Local\AUC.Andomi.SingleInstance`, 채널이 달라도 공유) | 사용자 권한. 파일 내용을 직접 처리하지 않는다 |
| WebView2 프로세스군 | UI 렌더링 | 창 수명 | Tauri capability로 최소 권한. `fs`, `shell` 플러그인 없음. 원격 콘텐츠 없음. 엄격한 CSP |
| `andomi-worker.exe` | 파일 처리 | 첫 작업 때 지연 시작, **5분 유휴 시 종료**(메모리 반환). 죽으면 Supervisor가 재시작 | 프로세스 우선순위 `BELOW_NORMAL`. 네트워크 코드 없음(의존성 감사로 확인). 입력 경로 검증 |
| 한글(Hwp.exe) | P1 HWP→PDF | 작업당 기동 후 종료 | 사용자 설치 앱. COM out-of-proc |

### 3.2 창

| 창 ID | 크기 | 속성 | 비고 |
|---|---|---|---|
| `pet` | 대기 시 캐릭터 크기(기본 높이 160 논리px), 메뉴가 열리면 카드 영역까지 확장 | transparent, no decorations, alwaysOnTop(설정), skipTaskbar, shadow false, resizable false, focus 받지 않음 | 위치는 모니터 ID + 상대 좌표로 저장. 화면 밖이면 기본 위치로 복귀 |
| `stage` | 작업 중에만 생성. 액터 + 말풍선 + 토스트 영역(작업 영역 우하단 기준 약 420×360) | transparent, alwaysOnTop, skipTaskbar. 토스트 버튼 외에는 클릭 통과 | 마지막 토스트가 닫히면 30초 뒤 파괴(메모리) |
| `settings` | 일반 창 | 일반 장식, 작업표시줄 표시 | 트레이나 카드 메뉴의 ⚙에서 연다 |
| `options` | 옵션 패널(나누기 범위, 합치기 순서 등) | 프레임 없음, 일반 z-order | `stage` 안 패널로 처리해도 된다(FE 판단) |
| `chat` | **예약** | - | AI 단계(§10) |

- 단일 WebView2 환경(user data folder 공유)으로 브라우저 프로세스를 공유한다.
- **프레젠테이션 모드 자동 숨김**: `SHQueryUserNotificationState`가 `QUNS_PRESENTATION_MODE` 또는 `QUNS_RUNNING_D3D_FULL_SCREEN`/`QUNS_BUSY`이면 `pet`을 숨긴다(공공기관에서 발표하는 중에 캐릭터가 화면에 나오는 것을 막는다). 기본값은 켜짐.
- z-order 모드(설정): `항상 위`(기본) / `일반`(다른 창 뒤로 가려짐). "바탕화면 아이콘 사이에만 보이기"(WorkerW 부모화)는 불안정해서 P0에서 하지 않는다.

---

## 4. 창·입력 처리 세부

### 4.1 드롭 판정 흐름

1. 코어는 `pet` 창의 Tauri `DragDropEvent`를 받는다. `Enter{paths, position}`, `Over{position}`, `Drop{paths, position}`, `Leave`.
2. 코어가 프런트로 `pet://drag` 이벤트를 보낸다: `{phase, paths?, x, y}`. 좌표는 **창 클라이언트 기준 논리 px**로 변환해서 보낸다(`physical / scaleFactor`). 변환 책임은 코어에 있다.
3. 프런트는 `document.elementFromPoint(x,y)`로 `[data-helper-id]` 카드를 찾는다.
4. `Enter` 때 한 번 `jobs.preflight({helperId: "*", inputs})`를 호출해서 각 도우미의 수락 여부를 받고 카드 강조에 쓴다.
5. `Drop`이 카드 위면 `jobs.submit`, 카드 밖이면 무시하고 "카드 위에 놓아 주세요" 말풍선을 띄운다.
6. **경로가 없는 드롭**(Outlook 첨부, 메신저, 압축 파일 내부 같은 가상 파일)이면 `INPUT_VIRTUAL_FILE` 오류로 "먼저 바탕화면에 저장한 뒤 끌어다 주세요"라고 안내한다.

### 4.2 드래그 접근성 대안

- 카드를 클릭하면 파일 선택 대화상자가 열린다(코어의 `dialog.pickFiles`). 드래그하기 어려운 사용자와 키보드 사용자를 위한 경로다.
- 트레이 메뉴에서 "도우미 열기"로 같은 동작을 한다.
- P2: 탐색기 오른쪽 클릭 메뉴(`desktop4:FileExplorerContextMenus` + `IExplorerCommand` COM 핸들러). 복잡해서 뒤로 미룬다.

### 4.3 투명 영역 클릭 통과

- 원칙: `pet` 창을 캐릭터 경계 상자 크기로 작게 유지한다. 투명 여백이 최소라서 일상 클릭 간섭이 적다.
- 보강: 코어의 `HitTester`가 30Hz로 `GetCursorPos`를 폴링한다. 커서가 `pet` 창 사각형 안에 있으면 현재 스프라이트의 **히트 마스크**(자산 파이프라인 산출, §6.2)를 조회해서 불투명이면 `setIgnoreCursorEvents(false)`, 투명이면 `true`로 둔다. 메뉴가 열려 있는 동안에는 카드 사각형도 히트 영역이다.
- 드래그 중에도 커서 폴링은 동작한다. OLE 드롭 대상은 커서 아래 창으로 정해지므로, 캐릭터나 카드 위에서는 창이 드롭 대상이 된다. **실기 검증 필요(S2)**.
- 커서가 창 사각형 밖이면 폴링 주기를 4Hz로 낮춘다(CPU 절약).

---

## 5. 내부 API 명세 (Backend·Frontend 공통 계약)

명세 이름은 `andomi.job/1`이다. 타입의 단일 원천은 Rust `crates/andomi-api`(serde)이고, 여기서 TypeScript 타입(`ts-rs` 또는 `typeshare`)과 JSON Schema(`schemars`)를 생성한다. 생성물이 바뀌었는데 커밋하지 않으면 CI가 실패한다.

### 5.1 공통 규칙

- 인코딩은 UTF-8 JSON, 필드는 camelCase, 시간은 ISO-8601 UTC 문자열(`ts`), 소요 시간은 ms 정수.
- `jobId`: ULID 문자열(정렬 가능).
- 경로: **Windows 절대 경로 문자열**(UNC `\\server\share\...` 포함). 프런트는 경로를 해석하지 않고 표시용으로만 쓴다. 표시용 파일명은 `name` 필드를 쓴다.
- 사용자 문구(`message`)는 한국어 완성 문장이다. 기계 판단에는 `code`/`stage`를 쓴다.
- 버전: 모든 최상위 메시지에 `api: "andomi.job/1"`. 깨지는 변경은 `/2`로 올린다. 필드 추가는 깨지지 않는 변경으로 보고, 수신 측은 모르는 필드를 무시한다.
- 좌표와 크기는 논리 px다. `pet` 창 관련 값(`Rect`, `pet://drag`의 `x`/`y`)은 모두 **창 클라이언트 영역의 왼쪽 위가 원점**이라서 `getBoundingClientRect()` 값을 그대로 쓸 수 있다.

### 5.2 공통 타입 (TypeScript 표기)

```ts
type JobId = string;            // ULID
type HelperId = string;         // "bg-remove" | "pdf-merge" | "pdf-split" | "face-blur" | "hwp-to-pdf" | "upscale" | ...
type FileKind = "image" | "pdf" | "hwp" | "hwpx" | "other";

interface InputFile {
  path: string;                 // 절대 경로
  name: string;                 // 표시용 파일명 (확장자 포함)
  ext: string;                  // 소문자, 점 포함 ".jpg"
  kind: FileKind;
  sizeBytes: number;
}

interface OutputPolicy {
  dir: "same-as-input" | { path: string };   // 기본 same-as-input (여러 입력이면 첫 입력 폴더)
  suffix?: string;                            // 생략 시 도우미 기본 접미사
  onConflict: "rename" | "overwrite" | "fail"; // 기본 "rename" → "이름 (2).ext". 세부 규칙은 §5.6
}

type JobOrigin = "drop" | "picker" | "rerun" | "agent" | "menu";

interface JobRequest {
  api: "andomi.job/1";
  helperId: HelperId;
  inputs: string[];             // 절대 경로 목록. 합치기 순서는 이 배열의 순서로만 정한다 (§5.3)
  options: Record<string, unknown>; // 도우미 optionsSchema로 검증
  output?: Partial<OutputPolicy>;
  origin: JobOrigin;
  clientRequestId?: string;     // 프런트 중복 제출 방지
  parentJobId?: JobId;          // rerun일 때 원 작업
}

type JobState = "queued" | "running" | "succeeded" | "failed" | "cancelled";

interface Progress {
  stage: string;                // 기계 키: "validate" | "load_model" | "infer" | "postprocess" | "write" | "open_doc" | "pages" ...
  message: string;              // 말풍선 문구 "배경을 지우는 중이에요"
  percent: number | null;       // 0~100, 모르면 null (말풍선은 점 애니메이션)
  current?: number;             // 예: 3번째 파일 / 12쪽
  total?: number;
}

interface OutputFile {
  path: string;
  name: string;
  kind: FileKind;
  sizeBytes: number;
  role: "primary" | "extra";    // 토스트는 primary 첫 번째를 대표로 표시
}

interface JobSummary {
  title: string;                // "배경 지우기"
  detail: string;               // "사진 3장 완료" / "얼굴 20개" / "12쪽 → 3개 파일"
  metrics?: Record<string, number | string>; // { faces: 20, pages: 12 } 등 (agent가 활용)
}

type ErrorCode =
  | "INPUT_NOT_FOUND" | "INPUT_UNSUPPORTED" | "INPUT_TOO_LARGE" | "INPUT_TOO_MANY"
  | "INPUT_VIRTUAL_FILE"        // 경로 없는 드롭
  | "INPUT_ENCRYPTED"           // 암호 PDF
  | "INPUT_DRM"                 // 문서보안(DRM) 암호화로 추정 (헤더 불일치)
  | "INPUT_CORRUPT"
  | "OPTION_INVALID"            // 예: 페이지 범위 문법 오류
  | "OUTPUT_DENIED"             // 쓰기 권한 없음, 랜섬웨어 보호(제어된 폴더 액세스) 등
  | "OUTPUT_EXISTS"             // 같은 이름의 파일이 이미 있음 (onConflict: "fail", 또는 빈 번호 없음)
  | "OUTPUT_DISK_FULL" | "OUTPUT_PATH_TOO_LONG"
  | "MODEL_MISSING" | "MODEL_LOAD_FAILED" | "OUT_OF_MEMORY"
  | "DEPENDENCY_MISSING"        // 한글 미설치 등
  | "DEPENDENCY_FAILED"         // 한글 자동화 실패/응답 없음
  | "WORKER_CRASHED" | "TIMEOUT" | "CANCELLED" | "INTERNAL";

interface JobError {
  code: ErrorCode;
  message: string;              // 사용자용 한국어
  hint?: string;                // "바탕화면에 저장한 뒤 다시 끌어다 주세요"
  detail?: string;              // 개발자용 (로그와 [자세히]에만)
  retryable: boolean;
  inputPath?: string;           // 어느 입력에서 났는지
}

interface JobSnapshot {
  jobId: JobId;
  helperId: HelperId;
  state: JobState;
  request: JobRequest;
  progress?: Progress;
  outputs?: OutputFile[];
  summary?: JobSummary;
  error?: JobError;
  partial?: { succeeded: number; failed: number; errors: JobError[] }; // 배치 일부 실패
  createdAt: string; startedAt?: string; finishedAt?: string;
  elapsedMs?: number;
}
```

### 5.3 프런트 → 코어 명령 (Tauri `invoke`)

| 명령 | 요청 | 응답 | 오류 |
|---|---|---|---|
| `helpers_list` | `{}` | `HelperDescriptor[]`(§7.1 매니페스트에 런타임 상태 `availability` 추가) | - |
| `jobs_preflight` | `{ helperId: HelperId \| "*", inputs: string[] }` | `PreflightResult[]` (아래) | 경로 문제는 결과 안에 담는다 |
| `jobs_submit` | `JobRequest` | `{ jobId }` | `OPTION_INVALID`, `INPUT_*`(동기 검증 실패) |
| `jobs_cancel` | `{ jobId }` | `{ ok: boolean }` | - |
| `jobs_rerun` | `{ jobId, options, output? }` | `{ jobId }` (새 작업, `parentJobId` 설정). 입력과 순서는 원 작업과 같다 | 원본 입력이 없으면 `INPUT_NOT_FOUND` |
| `jobs_get` | `{ jobId }` | `JobSnapshot` | - |
| `jobs_list` | `{ limit?: number }` | `JobSnapshot[]` (최근 50개, 디스크에 보존) | - |
| `shell_reveal` | `{ path }` | `{ ok }` | 탐색기에서 파일을 선택한 상태로 연다(`explorer /select,`) |
| `dialog_pick_files` | `{ helperId }` | `string[]` | 도우미 accepts로 필터 |
| `settings_get` / `settings_set` | `{}` / `SettingsPatch` (바꿀 필드만, §5.7) | `Settings` (반영 후 전체) | `OPTION_INVALID`(값이 잘못되면 패치 전체를 거부) |
| `clipboard_copy_image` | `{ path }` | `{ ok }` | 클릭 동작 "결과 복사" |
| `pet_set_menu_open` | `{ open: boolean, cardRects: Rect[] }` | `{}` | 창 크기 변경과 히트 영역 갱신. 마지막 호출이 이전 `cardRects`를 통째로 대체하므로 배치가 바뀌면 다시 보낸다. `open: false`면 `cardRects`는 `[]` |
| `app_info` | `{}` | `{ version, channel: "local-test"\|"store"\|"dev", webview2Version, workerStatus }` | - |
| `logs_export` | `{}` | `{ path }` | 로그를 zip으로 바탕화면에 저장 |

```ts
interface PreflightResult {
  helperId: HelperId;
  accepted: boolean;
  reason?: JobError;            // 미수락 사유 (예: INPUT_UNSUPPORTED "PDF만 받아요")
  mode?: string;                // 도우미별 해석: pdf 계열 "merge" | "split"
  normalizedInputs?: InputFile[]; // multiMode "combine"이면 자연 정렬, 그 외에는 받은 순서
  needsOptions: boolean;        // true면 제출 전에 옵션 UI를 띄운다
  defaultOptions: Record<string, unknown>;
  warnings?: string[];          // "파일이 커서 1분쯤 걸려요"
}

interface HelperAvailability {  // HelperDescriptor.availability
  available: boolean;
  reason?: { code: ErrorCode; message: string }; // available=false면 반드시 있고, true면 없다
}

interface Rect { x: number; y: number; width: number; height: number } // 논리 px (§5.1), width/height >= 0
```

- `HelperAvailability`는 워커 `capabilities` 응답(§5.5)의 `available`/`reason`과 값이 같다. 카드 상태 표시에만 쓰므로 `JobError` 전체가 아니라 `code`와 `message`만 담는다.
- **합치기 순서**
  - 기본 순서는 코어가 `jobs_preflight`에서 정해 `normalizedInputs`로 준다. 프런트는 따로 정렬하지 않는다.
  - 프런트는 이 순서를 보여 주고, 사용자가 확정한 순서대로 `jobs_submit.inputs`에 담는다. 코어(submit)와 워커는 다시 정렬하지 않는다.
  - 완료된 합치기를 **순서를 바꿔** 다시 실행할 때는 `jobs_rerun` 대신 `origin: "rerun"`과 `parentJobId`를 넣은 `jobs_submit`을 쓴다.
- **자연 정렬 규칙**: 경로가 아닌 파일명을 NFC로 맞추고 대소문자를 무시해 비교한다. 연속된 ASCII 숫자는 자릿수 제한 없이 수로 비교한다(`2월.pdf` < `10월.pdf`). 나머지 문자는 코드포인트 순이다. 파일명이 같으면 앞자리 0이 적은 쪽, 그다음 전체 경로 순으로 정한다. `andomi-api`의 순수 함수로 두고 코어가 호출한다(BE-12).

### 5.4 코어 → 프런트 이벤트 (Tauri `emit`)

| 이벤트 | 페이로드 | 비고 |
|---|---|---|
| `andomi://job` | `JobEvent` (아래) | 모든 창이 구독. `jobId`로 거른다 |
| `pet://drag` | `{ phase: "enter"\|"over"\|"drop"\|"leave", paths?: string[], x: number, y: number }` | 논리 px |
| `pet://visibility` | `{ visible: boolean, reason: "user"\|"presentation"\|"fullscreen" }` | |
| `app://settings` | `Settings` | 저장할 때마다 보낸 창을 포함한 모든 창에, 저장된 순서대로 보낸다 (§5.7) |
| `app://worker` | `{ status: "idle"\|"starting"\|"ready"\|"busy"\|"crashed"\|"stopped" }` | 디버그와 설정 화면 |
| `agent://*` | **예약** | §10 |

```ts
type JobEvent =
  | { api: "andomi.job/1"; type: "accepted";  ts: string; snapshot: JobSnapshot }
  | { api: "andomi.job/1"; type: "started";   ts: string; jobId: JobId }
  | { api: "andomi.job/1"; type: "progress";  ts: string; jobId: JobId; progress: Progress }
  | { api: "andomi.job/1"; type: "succeeded"; ts: string; jobId: JobId; outputs: OutputFile[]; summary: JobSummary; elapsedMs: number; partial?: JobSnapshot["partial"] }
  | { api: "andomi.job/1"; type: "failed";    ts: string; jobId: JobId; error: JobError }
  | { api: "andomi.job/1"; type: "cancelled"; ts: string; jobId: JobId };
```

- 순서 보장: 한 `jobId` 안에서 `accepted → started → progress* → (succeeded|failed|cancelled)`. 진행률 이벤트는 코어가 **100ms 단위로 합쳐서** 보낸다.
- 말풍선 최소 노출: 프런트는 작업이 0.3초 만에 끝나도 "하는 중" 말풍선을 최소 0.8초 보여 준다(연출 규칙이라 API와 무관).

### 5.5 코어 ↔ 워커 프로토콜 (`andomi.worker/1`)

- 전송: 워커의 stdin(코어→워커)과 stdout(워커→코어)에 **한 줄당 JSON 하나(NDJSON)**. stderr는 로그 전용(코어가 받아서 로그 파일에 `[worker]` 접두사로 기록).
- 워커 실행: `andomi-worker.exe --protocol andomi.worker/1 --models <dir> --log-level info`. 작업 디렉터리는 패키지 설치 폴더가 아니라 앱 데이터 `tmp/`.
- JSON-RPC 2.0과 비슷하지만 단순화했다.

```jsonc
// 코어 → 워커
{"v":1,"id":"m1","method":"hello","params":{"coreVersion":"0.1.0"}}
{"v":1,"id":"m2","method":"run","params":{
  "jobId":"01JF...","helperId":"pdf-split",
  "inputs":[{"path":"C:\\Users\\a\\Desktop\\보고서.pdf","name":"보고서.pdf","ext":".pdf","kind":"pdf","sizeBytes":123456}],
  "options":{"mode":"ranges","ranges":"1-3,5,7-","oneFilePerRange":true},
  "output":{"dir":"C:\\Users\\a\\Desktop","suffix":null,"onConflict":"rename"},
  "limits":{"timeoutMs":300000,"maxMemoryMb":1500}}}
{"v":1,"method":"cancel","params":{"jobId":"01JF..."}}   // 알림(id 없음)
{"v":1,"id":"m3","method":"ping"}
{"v":1,"id":"m4","method":"capabilities"}
{"v":1,"method":"shutdown"}

// 워커 → 코어
{"v":1,"id":"m1","result":{"workerVersion":"0.1.0","protocol":"andomi.worker/1"}}
{"v":1,"event":"progress","params":{"jobId":"01JF...","progress":{"stage":"pages","message":"쪽을 나누는 중이에요","percent":40,"current":5,"total":12}}}
{"v":1,"id":"m2","result":{"outputs":[...OutputFile],"summary":{...JobSummary},"partial":null}}
{"v":1,"id":"m2","error":{"code":"INPUT_ENCRYPTED","message":"암호가 걸린 PDF예요","retryable":false,"inputPath":"..."}}
{"v":1,"id":"m4","result":{"processors":[{"helperId":"bg-remove","version":"1.0.0","available":true},{"helperId":"hwp-to-pdf","available":false,"reason":{"code":"DEPENDENCY_MISSING","message":"한글 프로그램이 설치돼 있지 않아요"}}],"models":[{"id":"isnet-general-use","sha256":"...","loaded":false}]}}
```

- 동시성: P0에서 워커는 **한 번에 작업 1개**다. 큐는 코어에 있다(FIFO, 최대 대기 20개, 넘으면 `INPUT_TOO_MANY`).
- 취소: `cancel`을 받으면 워커는 단계/페이지/파일 경계에서 협조적으로 중단하고 `error.code="CANCELLED"`로 응답한다. 3초 안에 응답이 없으면 코어가 프로세스를 강제 종료하고 재시작한다.
- 타임아웃: 도우미 매니페스트의 `timeoutMs`(기본값: 배경 제거 120초/파일, PDF 300초, HWP 180초/파일). 넘으면 강제 종료하고 `TIMEOUT`.
- 크래시: 워커가 비정상 종료하면 진행 중인 작업은 `WORKER_CRASHED`(retryable=true)가 된다. 1분에 3번 넘게 죽으면 재시작을 멈추고 트레이에 경고를 띄운다.
- 출력 원자성: 결과는 같은 폴더의 `.~andomi-<jobId>-<n>.tmp`에 쓰고 완료 후 최종 이름으로 rename한다. `onConflict`가 `rename`/`fail`이면 이 rename은 **기존 파일을 교체하지 않는 방식**이어야 한다(Rust `std::fs::rename`은 교체하므로 쓰지 않는다). 그 사이 같은 이름이 생겼으면 `rename`은 다음 번호로 다시 시도하고 `fail`은 `OUTPUT_EXISTS`로 끝낸다. 실패하거나 취소되면 임시 파일을 지운다. 시작할 때 남은 임시 파일을 지우는 일은 앱 데이터 `tmp/`에만 한다(사용자 폴더는 작업 시점에만 건드린다).
- 메모리: 모델은 첫 사용 때 로드하고, 워커가 유휴 종료될 때 해제된다. ORT 스레드 수는 `min(물리 코어, 4)`.

### 5.6 출력 명명 규칙 (공용 crate `andomi-api::naming`)

| 도우미 | 결과 이름 | 예 |
|---|---|---|
| 배경 제거 | `<stem>_누끼.png` | `증명사진_누끼.png` |
| PDF 합치기 | `<첫 파일 stem>_외<N-1>건_합본.pdf` | `1월보고_외2건_합본.pdf` |
| PDF 나누기(범위별) | `<stem>_p<시작>-<끝>.pdf` | `보고서_p1-3.pdf`, `보고서_p5.pdf` |
| PDF 나누기(쪽마다) | `<stem>_<쪽 번호 0채움>.pdf` | `보고서_01.pdf` |
| 얼굴 블러 | `<stem>_블러.<원래 확장자>` | `아이들_블러.jpg` |
| 한글→PDF | `<stem>.pdf`(충돌하면 `<stem>_변환.pdf`) | `공문.pdf` |
| 해상도 키우기(P2) | `<stem>_x2.<ext>` | |

- 같은 이름이 이미 있을 때(`onConflict`)

| 값 | 다른 파일이 이미 있음 | 이 작업의 입력 원본이거나 이 작업이 앞서 만든 결과임 |
|---|---|---|
| `rename`(기본) | `이름 (2).ext`, `이름 (3).ext` … (탐색기 관례) | 왼쪽과 같음 |
| `overwrite` | 덮어쓴다 | **덮어쓰지 않고** 비어 있는 번호를 붙인다 |
| `fail` | `OUTPUT_EXISTS` | `OUTPUT_EXISTS` |

- 원본 보호는 작업의 **모든 입력**에 적용한다(아직 처리하지 않은 입력 포함). [다르게]로 만든 새 작업이 이전 작업의 결과를 `overwrite`로 덮어쓰는 것은 허용한다.
- 경로 문자열 비교만으로는 같은 파일을 놓칠 수 있다(매핑 드라이브와 UNC, 8.3 짧은 이름, 링크). 워커는 기존 파일을 덮어쓰기 직전에 파일 ID(볼륨 일련번호 + 파일 번호)도 입력과 비교하고, 같으면 보호 대상으로 처리한다.
- `fail`인 `pdf-split`은 결과를 쓰기 전에 모든 이름을 먼저 확인해 일부만 저장되는 일을 줄인다. batch 도우미는 파일마다 따로 판정하고 실패를 `partial`에 담는다.
- `OUTPUT_EXISTS`는 `retryable: false`다. 문구는 "같은 이름의 파일이 이미 있어요", 힌트는 "기존 파일의 이름을 바꾸거나 옮긴 뒤 다시 해 주세요"다. 권한 문제인 `OUTPUT_DENIED`와 합치지 않는다.
- 실제 저장된 이름은 항상 `OutputFile`로 알린다. 프런트가 이름을 추측하지 않는다.
- 경로 길이가 260자를 넘으면 `\\?\` 접두 경로를 쓴다. 매니페스트에 `longPathAware`를 넣는다. 그래도 실패하면 `OUTPUT_PATH_TOO_LONG`.
- 접미사는 설정에서 바꿀 수 있다(`settings.helpers.<id>.suffix`).

### 5.7 설정 스키마 (요지)

```ts
interface Settings {
  schemaVersion: 1;
  pet: { scale: 0.75|1|1.25|1.5; alwaysOnTop: boolean; hideInPresentation: boolean;
         position: { monitorId: string; x: number; y: number } | null;
         clickAction: "open-menu" | "copy-last-result" /* | "open-chat" (예약) */;
         reduceMotion: boolean; };
  startup: { launchAtLogin: boolean };   // StartupTask 상태와 동기화
  helpers: Record<HelperId, { enabled: boolean; suffix?: string; lastOptions?: Record<string, unknown> }>;
  privacy: { logFileNames: boolean };    // 기본 false: 로그에 파일명 대신 해시와 확장자만 남김
  agent?: unknown;                       // 예약 (§10)
}

// settings_set 요청. 모든 필드가 선택이고, 생략한 필드는 바뀌지 않는다.
interface SettingsPatch {
  pet?: Partial<Settings["pet"]>;        // position은 통째로 교체, null이면 기본 위치
  startup?: Partial<Settings["startup"]>;
  helpers?: Record<HelperId, {           // 적은 도우미만 바뀐다
    enabled?: boolean;
    suffix?: string | null;              // null이면 지우고 도우미 기본값으로
    lastOptions?: Record<string, unknown> | null; // 통째로 교체, null이면 지움
  }>;
  privacy?: Partial<Settings["privacy"]>;
}
```

- **null**: 위에서 `null`을 적은 세 필드(`position`, `suffix`, `lastOptions`)만 받는다. 다른 필드의 `null`은 "생략"으로 넘기지 않고 `OPTION_INVALID`로 거부한다.
- `schemaVersion`과 `agent`는 패치할 수 없다. 등록되지 않은 도우미 ID와 파일명에 쓸 수 없는 `suffix`는 `OPTION_INVALID`다. 저장된 항목이 없는 도우미는 `enabled: true`에서 시작한다.
- **동시 저장**: 설정은 코어만 소유한다. 코어는 잠금 하나 안에서 `최신 설정에 병합 → 검증 → 임시 파일 저장 → 교체 → app://settings 발행`을 처리한다. 검증이나 저장에 실패하면 이전 설정을 그대로 둔다.
- 그래서 `pet` 창이 `position`을, `settings` 창이 `scale`을 동시에 저장해도 둘 다 남는다. **같은 필드**를 동시에 바꾸면 나중에 처리된 값이 남는다. 버전 번호나 충돌 오류는 두지 않는다.
- 프런트 규칙: 사용자가 바꾼 필드만 보낸다. 가지고 있던 `Settings` 전체를 패치로 되돌려 보내면 다른 창의 변경을 덮어쓴다.
- 화면 상태는 `app://settings`로 갱신한다. 시작할 때는 이벤트를 먼저 구독한 뒤 `settings_get`을 부르고, 응답 전에 이벤트가 왔으면 응답을 버린다.

---

## 6. 캐릭터 자산 파이프라인

### 6.1 원본 분석 결과 (이번 작업 중 /tmp에서 실행한 확인용 렌더, 원본 미수정)

- `andomi_original.ai`: PDF 호환, 1페이지, MediaBox 595.276×841.89pt(A4). Illustrator 29.0.
- OCG 레이어 6개: `BG`, `MAIN`, `INFO`, `APP`, `MOCKUP`, `FONT`.
  - `BG`: 하늘·건물 배경, 정보 패널(하늘색 둥근 상자). **캐릭터 추출 때는 끈다.**
  - `MAIN`: 메인 달리기 포즈(그라데이션과 입체 셰이딩, 바닥 그림자 포함).
  - `INFO`: 상반신 정면 1개(**아래쪽이 패널 경계에서 잘려 있어 전신 용도로 부적합**) + 턴어라운드 4종(정면, 왼쪽 측면, 오른쪽 3/4 후면, 뒷면). 평면(flat) 스타일.
  - `APP`: 응용 포즈 4종(축하·꽃가루, 안전모, 수영 고글·물보라, 축구공). 평면 스타일. 소품(꽃가루, 물보라, 공)이 캐릭터와 같은 레이어에 붙어 있다.
  - `MOCKUP`: 목업 이미지(래스터 포함). 쓰지 않는다.
  - `FONT`: 문구와 로고(추정). 로고는 별도 추출 대상.
- `BG/MOCKUP/FONT/INFO`를 끄고 렌더하면 `MAIN+APP`이 **알파 채널 투명 배경**으로 깨끗하게 나왔다. 600dpi 확대 렌더에서 외곽선이 매끈해서 캐릭터는 **벡터**로 판단한다. 래스터 이미지 21개는 목업, 배경 장식 등으로 추정한다.
- 연결 성분으로 측정한 대략의 경계 상자(pt, 좌상단 원점, 약 12pt 여백 포함):

| 포즈 ID(제안) | 레이어 | bbox (x0,y0,x1,y1) pt | 비고 |
|---|---|---|---|
| `main-run` | MAIN | (156, 27, 418, 329) | 바닥 그림자 포함 |
| `info-bust` | INFO | (60, 348, 211, 545) | 하단 잘림, 아이콘 크롭 용도만 |
| `turn-front`, `turn-left`, `turn-back34`, `turn-back` | INFO | 합계 (228, 433, 515, 535) | 파이프라인이 연결 성분으로 4개로 분리 |
| `app-celebrate` | APP | (57, 553, 181, 693) | 꽃가루 포함 |
| `app-helmet` | APP | (192, 569, 286, 693) | |
| `app-goggles` | APP | (306, 582, 437, 693) | 물보라 포함(가로로 김) |
| `app-soccer` | APP | (440, 566, 531, 693) | 축구공 포함 |

### 6.2 파이프라인 설계 (`tools/asset-pipeline/`, Python + uv)

> **라이선스 주의**: PyMuPDF(MuPDF)는 AGPL-3.0이다. **개발 PC와 CI에서 빌드 도구로만 쓴다.** 앱 패키지에 포함하거나 링크하지 않으며, 산출물(PNG/JSON)만 앱에 들어간다. 산출 이미지는 프로그램의 "출력"이라 AGPL 적용 대상이 아니다(일반 해석, 법무 확인 권장). 도구 디렉터리는 앱 빌드 의존성 그래프와 분리한다(`apps/`에서 import 금지, CI에서 확인).

1. **입력 검증**: `assets/source/andomi_original.ai`를 읽기 전용으로 열고 sha256을 `assets/poses.yaml`의 `sourceSha256`과 비교한다. 다르면 중단한다(원본이 바뀐 것을 감지).
2. **포즈 정의** `assets/poses.yaml`: 포즈마다 `id`, `layers`(켤 레이어), `clip`(pt bbox 또는 `auto: component N`), `anchor`(발 기준점, 자동 계산 가능), `targetHeight`(논리 px), `flip`(좌우 반전 파생 여부), `excludeComponents`(예: 꽃가루를 떼어 낸 변형).
3. **렌더**: 지정 레이어만 켜고 `clip`으로 `get_pixmap(alpha=True)`를 호출한다. 배율은 1x/1.5x/2x/3x(DPI 100/150/200/300% 대응). 기준 높이는 pet 160px, 카드 96px, 액터 120px.
4. **후처리**: 투명 여백 트림 → 균일 패딩 4px → 프리멀티플라이 경계 확인 → `oxipng` 무손실 압축(도구 전용).
5. **앵커/정렬**: 알파 최하단 행의 중심을 `anchor`로 저장한다. 포즈를 바꿀 때 발 위치가 튀지 않게 한다.
6. **히트 마스크**: 알파 > 32를 불투명으로 보고, 1x 기준 1/2 해상도 비트마스크를 RLE로 저장(`sprites.json` 안 base64)한다. 코어의 `HitTester`가 쓴다.
7. **파생물**: 좌우 반전본(`*-flipR`), 그림자 분리본(`main-run`의 바닥 그림자는 CSS로 대체할 수 있게 그림자를 뺀 버전도 만든다. 가능하면 연결 성분 제거, 안 되면 디자이너에게 요청).
8. **앱 아이콘과 Store 로고**: `turn-front` 머리 부분 크롭으로 Square44x44, Square150x150, Wide310x150, StoreLogo 50x50 등의 MSIX 필수 로고를 scale-100~400 규격으로 만든다. 트레이 아이콘용 16/20/24/32 ICO.
9. **SVG**: P0에서는 쓰지 않는다. `MAIN`의 그라데이션/블렌드 효과는 SVG 변환 충실도를 보장할 수 없다. 평면 포즈의 SVG는 필요할 때 별도로 검증한다.
10. **산출물**: `apps/desktop/src/assets/sprites/<poseId>@<scale>x.png`, `sprites.json`(크기, 앵커, 히트마스크, 원본 해시, 파이프라인 버전, 포즈별 `frames[]` 배열: 지금은 1프레임, 추가 작화가 오면 확장), 검토용 `contact-sheet.png`.
11. **재현성**: PyMuPDF 버전을 `uv.lock`으로 고정한다. 결과 PNG 해시를 커밋하고, CI가 재생성 결과와 비교한다(렌더러 버전이 바뀌면 diff를 리뷰).
12. 대안: 법무가 AGPL 도구 사용 자체를 꺼리면 `pypdfium2`(Apache/BSD)로 바꿀 수 있다. 다만 OCG 레이어 제어가 약하므로 BG가 겹치는 `MAIN` 추출이 어렵다. 그럴 때는 디자이너에게 포즈별 PNG 내보내기를 요청한다.

### 6.3 도우미-포즈 대응 제안

| 용도 | 포즈 | 이유(이야기) | 비고 |
|---|---|---|---|
| 바탕화면 상주(기본) | `main-run` | 대표 이미지, 팔을 벌린 환영 동작 | **사용자 결정**: 평면 스타일 `turn-front`로 통일할지 |
| 배경 지우기 | `app-goggles` "쏙쏙 안도미"(가칭) | 물안경으로 꼼꼼히 보고 쏙 건져 낸다 | 물보라 소품을 '작업 중' 연출로 활용 |
| PDF 합치기 | `app-soccer` "모아 안도미"(가칭) | 흩어진 공(문서)을 모아 골인 | |
| PDF 나누기 | `app-helmet` "뚝딱 안도미"(가칭) | 안전모를 쓰고 공사하듯 쪼갠다 | |
| 얼굴 블러(P1) | `turn-back` 또는 추가 작화(손으로 눈 가리기) | 뒤돌아 "안 볼게요" = 개인정보 보호 | 추가 작화 우선순위 1 |
| 한글→PDF(P1) | `turn-front` + 서류 소품 추가 작화 | 기존 포즈 중 맞는 것이 없다 | 임시로 `info-bust` 크롭 카드 |
| 완료 공통 | `app-celebrate` | "뚝딱! 완성" | 모든 도우미 공통 |
| 걷기 | `turn-left` / 반전 | 측면 포즈 + 바운스로 걷기 표현 | |
| 퇴장 | `turn-back34`, `turn-back` | 뒤돌아 들어가기 | |

카드 이름(가칭)은 사용자 결정 사항이다. 카드 4장(배경 지우기, 합치기, 나누기, 얼굴 블러) 다음에 한글→PDF를 5번째 카드로 두거나, 카드 영역을 2행으로 만든다(FE 판단, 최대 6장).

### 6.4 애니메이션 판단

- **결론: P0/P1은 추가 작화 없이 정지 이미지 + 변형으로 간다.** 상태 표현에 필요한 포즈(대기, 측면, 뒷면, 완료)가 원본에 있으므로 출시를 막지 않는다.

| 상태 | 표현(CSS transform / Web Animations, GPU 합성만 사용) |
|---|---|
| 대기 | 2.4초 주기 숨쉬기(scaleY 1→1.02), 6~10초마다 랜덤 작은 점프. 60초 동안 입력이 없으면 정지(저사양 CPU 절약) |
| 호버/드래그 진입 | 살짝 점프 + 카드가 부채꼴로 펼쳐진다 |
| 걷기(등장/퇴장) | 측면 포즈로 바꾼 뒤 좌우 translateX + 걸음마다 4px 바운스 + ±3° 기울기 교대, 방향은 반전본 |
| 작업 중 | 도우미 포즈에 ±4° 흔들기 + 소품 파티클(CSS로 만든 물방울, 종이 조각) + 말풍선 진행률 |
| 완료 | `app-celebrate`로 바꾸고 점프 2회, 꽃가루는 원본에 포함 |
| 실패 | 기존 포즈에 고개 기울기(-8°) + 말풍선 색 변경. 미안한 표정 포즈가 없다는 점이 한계 |
| 움직임 줄이기 | `prefers-reduced-motion` 또는 설정 → 포즈 교체만 |

- **추가 작화 요청 목록(선택, 우선순위 순)**: ① 얼굴 블러용 "눈 가리기" 포즈, ② 실패/곤란 표정, ③ 한글→PDF용 "서류 든" 포즈, ④ 눈 깜빡임(감은 눈 1프레임), ⑤ 걷기 2~4프레임, ⑥ 작업 중 도구 든 포즈(가위, 스테이플러), ⑦ 잠자기(장시간 유휴). `sprites.json`의 `frames[]`가 이미 있으므로 작화가 들어와도 코드는 바뀌지 않는다.
- 스타일 차이: `main-run`은 입체 셰이딩이고 나머지는 평면이다. 상주를 `main-run`으로, 도우미를 평면으로 두면 "대표 캐릭터 vs 친구들"로 읽힐 수 있어 허용 가능하다고 본다. 사용자 결정 사항으로 남긴다.

---

## 7. 도우미(플러그인) 인터페이스

도우미 = 매니페스트(`helper.json`) + 처리기(워커 안의 Rust `Processor`) + 옵션 UI(스키마 기반 자동 폼, 필요하면 커스텀 컴포넌트) + 포즈.

- **정적 등록(컴파일 시점)**만 지원한다. 런타임에 외부 DLL이나 스크립트 플러그인을 내려받아 실행하지 않는다(Store 정책 10.2.2: 앱 기능을 바꾸는 코드 다운로드 금지, 보안).
- 새 도우미 추가 절차: `helpers/<id>/helper.json` 작성 → `crates/andomi-processors/src/<id>/` 구현 + 레지스트리 한 줄 → 필요하면 `apps/desktop/src/helpers/<id>/Options.tsx` → 포즈 지정 → 테스트 픽스처.

### 7.1 매니페스트 스키마 (`helper.json`)

```jsonc
{
  "id": "pdf-split",
  "version": "1.0.0",
  "tier": "P0",                        // P0 | P1 | P2 (빌드 플래그로 노출 제어)
  "card": {
    "name": "뚝딱 안도미",              // 가칭
    "feature": "PDF 나누기",
    "tagline": "쪽을 골라 나눠 드려요",
    "pose": "app-helmet",
    "order": 30
  },
  "accepts": {
    "kinds": ["pdf"],
    "exts": [".pdf"],
    "minFiles": 1, "maxFiles": 1,
    "maxFileBytes": 524288000
  },
  "multiMode": "single",               // single | batch(파일마다 독립 실행) | combine(여러 파일 → 결과 1개)
  "redirect": {                        // 조건이 맞으면 다른 도우미를 제안 (UX 보조)
    "whenFilesGte": 2, "to": "pdf-merge", "ask": true
  },
  "optionsSchema": { "$ref": "./options.schema.json" },  // JSON Schema 2020-12
  "uiSchema": { "mode": { "widget": "segmented" }, "ranges": { "placeholder": "예: 1-3, 5, 7-" } },
  "defaultOptions": { "mode": "ranges", "ranges": "", "oneFilePerRange": true },
  "needsOptions": "always",            // never | always | ifAmbiguous
  "output": { "suffix": "_p{range}", "ext": ".pdf" },
  "speech": {                          // 말풍선 문구 (stage 키 → 문구)
    "start": "나눠 볼게요!",
    "stages": { "open_doc": "PDF를 여는 중이에요", "pages": "쪽을 나누는 중이에요", "write": "저장하는 중" },
    "done": "뚝딱! 완성",
    "summaryTemplate": "{pages}쪽 → {files}개 파일"
  },
  "timeoutMs": 300000,
  "requires": { "models": [], "external": [] },          // 예: hwp-to-pdf → ["hancom-hwp"]
  "agentTool": {                       // AI 단계에서 자동 도구화 (§10)
    "name": "split_pdf",
    "description": "PDF 파일을 지정한 쪽 범위로 나눈다.",
    "sideEffects": "writes-files"
  }
}
```

### 7.2 워커 측 처리기 계약 (Rust, 인터페이스 정의만)

```rust
pub trait Processor: Send + Sync {
    fn id(&self) -> &'static str;
    /// 외부 의존성이나 모델이 있는지 확인. capabilities 응답에 쓴다.
    fn availability(&self, env: &Env) -> Availability;
    /// 빠른 검증(파일 헤더, 페이지 수 등). 무거운 작업 금지(< 200ms 목표).
    fn preflight(&self, inputs: &[InputFile], opts: &serde_json::Value) -> Result<Preflight, JobError>;
    /// 실제 처리. 진행률 보고, 취소 확인, 임시 파일 → 원자적 rename은 ctx가 돕는다.
    fn run(&self, ctx: &mut JobContext, inputs: &[InputFile], opts: &serde_json::Value)
        -> Result<JobOutput, JobError>;
}
// JobContext: progress(stage, percent, current, total) / is_cancelled() / output_writer(naming) /
//             models(): &ModelStore (지연 로드, sha256 검증) / tmp_dir() / log
```

### 7.3 도우미별 기능 정의

| ID | 티어 | 입력 | 핵심 옵션 | 처리 | 결과 요약 예 |
|---|---|---|---|---|---|
| `bg-remove` | P0 | png/jpg/jpeg/bmp/webp/tif(첫 쪽), 최대 20개(batch), 50MP 이하 | `trim`(피사체에 맞춰 자르기, 기본 끔), `edge`(부드러움 0~3), `quality`(모델 2개를 쓸 때만) | EXIF 회전 보정 → 1024 리사이즈 추론 → 마스크를 원본 크기로 업샘플(가이디드 필터 보정) → RGBA PNG | "사진 3장 배경을 지웠어요" |
| `pdf-merge` | P0 | pdf 2~50개 (+ P1: 이미지를 PDF 쪽으로) | 옵션 없음. 순서는 `JobRequest.inputs`로만 정한다(옵션 UI에서 드래그로 변경, 기본은 자연 정렬, §5.3). **탐색기 드롭 순서는 선택 순서와 다를 수 있어서 신뢰하지 않는다** | PDFium `FPDF_ImportPages` → 저장 | "3개 → 27쪽 합본" |
| `pdf-split` | P0 | pdf 1개 | `mode`: `ranges`(예 "1-3,5,7-") / `every`(N쪽마다) / `each`(한 쪽씩) / `extract`(범위를 한 파일로), `oneFilePerRange` | 범위 파서(공용) → 쪽 가져오기. 옵션 UI에 쪽 썸네일(PDFium 렌더, 워커 `thumbnails` 메서드 추가 필요 시) | "12쪽 → 3개 파일" |
| `face-blur` | P1 | 이미지(bg-remove와 같음), batch | `style`: `blur`/`mosaic`/`solid`, `strength`, `padding`(얼굴 상자 확장 %), `minFaceSize`, [다르게]로 강도 조절 | 얼굴 검출(§9.2) → 타원 마스크 블러 → 원본 포맷으로 저장(JPEG 품질 95, EXIF의 GPS 제거 옵션) | "얼굴 20개 가렸어요" (0개면 "얼굴을 못 찾았어요", 원본 미변경) |
| `hwp-to-pdf` | P1 | hwp/hwpx, batch(최대 20) | `openPassword?`(P2) | 한글 COM 자동화(§8.3) | "공문 2건 PDF로 바꿨어요" |
| `upscale` | P2 | 이미지 | `scale`: 2/4 | Real-ESRGAN 계열 타일 추론 | |

- PDF 드롭 UX 제안: "합치기" 카드에 PDF 1개를 놓으면 "하나 더 끌어다 놓아 주세요" 대기 상태(30초)가 되고, "나누기" 카드에 여러 개를 놓으면 "합칠까요?"라고 묻는다(`redirect`).
- 페이지 범위 문법(`ranges`, `extract` 공통)
  - 쉼표로 나눈 `N`, `N-M`, `N-`(끝까지). 쪽은 1부터 세고, 적은 순서를 유지한다.
  - **겹치거나 중복된 범위는 허용하고 적은 그대로 처리한다.** `1-3,3-5`는 경계 쪽을 두 파일에 모두 넣고, `extract`의 `1,1,2`는 1쪽을 두 번 넣는다. 합치거나 지우지 않는다. 똑같은 범위를 파일별로 나누면 두 번째 파일은 §5.6에 따라 `(2)`가 된다(`fail`이면 `OUTPUT_EXISTS`).
  - 오타일 수도 있으므로 프런트는 입력 중에 "3쪽이 두 번 들어가요"라고 알리되 실행은 막지 않는다.
  - 결과 쪽수의 합이 `max(10,000, 문서 쪽수)`를 넘으면 `OPTION_INVALID`다. `1-,1-,…` 같은 입력으로 출력이 끝없이 커지는 것을 막는다.
  - 빈 입력, 문법 오류, 0쪽, 거꾸로 쓴 범위, 문서 쪽수 초과는 `OPTION_INVALID`다. 문서 쪽수는 워커가 파일을 열어야 알 수 있으므로 최종 검증은 워커가 한다.
- 암호 PDF: 열기 암호가 있으면 `INPUT_ENCRYPTED`. 권한 암호만 있으면 PDFium이 열 수 있으므로 처리한다(결과에 원본 권한이 유지되지 않는다는 점은 알려진 제약).
- 알려진 제약: PDFium 쪽 가져오기는 **책갈피(outline)와 일부 문서 수준 양식/첨부를 옮기지 않는다**. 필요하면 P2에서 lopdf 후처리로 보완한다.
- DRM: 공공기관 문서보안(DRM) 솔루션이 적용된 파일은 디스크 내용이 암호화돼 있어서 헤더가 맞지 않는다. 이때는 `INPUT_DRM`("보안 문서는 처리할 수 없어요. 보안 해제 후 다시 시도해 주세요")으로 안내한다.

---

## 8. MSIX / Store

### 8.1 매니페스트 핵심

| 항목 | 결정 |
|---|---|
| 앱 유형 | 패키지된 데스크톱 앱. `EntryPoint="Windows.FullTrustApplication"` |
| `runFullTrust` | **필요**(restricted capability). Win32 데스크톱 앱 MSIX의 표준이고, Store 제출 때 사유 기재가 필요하다. 사유: "투명 데스크톱 캐릭터 창, 사용자가 드롭한 로컬 파일을 원본 폴더에 처리 결과로 저장, 로컬 처리 프로세스 실행" |
| 자식 프로세스 | `andomi-worker.exe`는 패키지 안 실행 파일이라 full trust에서 실행 가능(별도 Application 항목은 불필요. 미확인 시 S6에서 확인) |
| 자동 실행 | `uap5:Extension Category="windows.startupTask"`, `uap5:StartupTask TaskId="AndomiStartup" Enabled="false" DisplayName="안도미"`. 첫 실행 온보딩과 설정 토글에서 WinRT `StartupTask.RequestEnableAsync()`를 호출한다. `DisabledByUser`(작업 관리자에서 끔)이면 앱이 다시 켤 수 없으니 "작업 관리자 > 시작 앱에서 켜 주세요"라고 안내한다. **Tauri autostart 플러그인(HKCU Run 레지스트리)은 MSIX에서 가상화되어 동작하지 않으므로 쓰지 않는다** |
| 파일 접근 | full trust라서 사용자 권한 범위의 전체 파일 시스템에 접근한다. `broadFileSystemAccess` 불필요. 단 Defender **제어된 폴더 액세스**가 켜져 있으면 바탕화면/문서 쓰기가 차단될 수 있다 → `OUTPUT_DENIED` 안내 |
| AppData | `%LOCALAPPDATA%` 쓰기는 패키지 전용 위치(`Packages\<PFN>\LocalCache\Local\...`)로 리디렉션된다. 제거하면 함께 지워진다 |
| HKCU 쓰기 | 패키지 전용 하이브로 가상화된다(패키지 밖 프로세스에는 보이지 않는다). 한글 보안 모듈 등록에 영향(§8.3) |
| 긴 경로 | 앱 매니페스트(exe 내장)에 `longPathAware` |
| 단일 인스턴스 | 이름 있는 뮤텍스 + 두 번째 실행 시 기존 인스턴스에 "보이기" 신호 |
| 대상 | `TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.17763.0"` |
| 버전 | `Major.Minor.Build.0` (네 번째 자리는 Store 규칙상 0) |

### 8.2 모델 번들 용량

- 모델은 **패키지에 포함**한다(인터넷 차단 환경, 첫 실행 다운로드 없음).
- 예상 패키지 크기(압축 전, 추정): 앱+프런트 15MB + onnxruntime.dll 15~20MB + pdfium.dll 5~7MB + 배경 제거 모델 45~180MB(양자화에 따라) + 얼굴 검출 0.3~1MB + 스프라이트 3MB ≈ **85~230MB**.
- Store 패키지 상한(수 GB)에는 한참 못 미친다. 다만 다운로드 체감을 위해 **배경 제거 모델은 fp16 또는 int8 양자화본을 목표로 100MB 이하**로 잡는다(DS-02에서 품질 확인).
- P2 해상도 키우기 모델은 기본 패키지에 넣지 않고 **MSIX 선택적 패키지(optional package)/Store 추가 콘텐츠**로 분리할 자리를 둔다.
- **onnxruntime.dll 충돌 주의**: Windows 11에는 System32에 오래된 `onnxruntime.dll`이 있는 경우가 있다. `ort` crate의 `load-dynamic`으로 **패키지 폴더의 절대 경로를 지정해서 로드**한다(S3).

### 8.3 한글(HWP/HWPX) → PDF 결론

| 질문 | 결론 |
|---|---|
| 사용자 PC 한글 의존? | **예, 필수.** 한컴오피스 한글(2014 이상 추정, 정확한 하한은 미확인)이 설치돼 있어야 한다. 비AGPL/비GPL이면서 HWP 5.0과 HWPX를 PDF로 충실하게 렌더링하는 오픈소스는 없다(pyhwp는 AGPL이고 렌더링이 불완전하다. LibreOffice 기본 필터는 HWP 97 위주이고, H2Orestart 확장은 GPL에 LibreOffice 수백 MB를 요구한다. 서버 변환은 외부 전송이라 배제) |
| 방식 | 워커가 전용 STA 스레드에서 COM ProgID `HWPFrame.HwpObject`를 생성한다(out-of-proc). 순서는 `RegisterModule("FilePathCheckDLL", ...)` → `Open(path)` → `SaveAs(out, "PDF")`(버전별 차이는 미확인. 실패하면 `HAction` "FileSaveAsPdf"/인쇄 경로를 시도) → `Quit`. 창은 숨김. 작업당 180초 타임아웃, 넘으면 Hwp.exe 프로세스를 종료 |
| MSIX 샌드박스에서 가능? | **COM 호출 자체는 가능**하다. full trust 패키지 앱은 시스템에 등록된 out-of-proc COM 서버를 활성화할 수 있다. 실기 검증 필요(S5) |
| 걸림돌: 보안 승인 창 | 한글 자동화는 파일에 접근할 때마다 "접근 허용" 대화상자를 띄운다. 이를 막으려면 보안 모듈 DLL을 `HKCU\Software\HNC\HwpAutomation\Modules`에 등록해야 하는데, **MSIX의 HKCU 쓰기는 가상화되어 한글(패키지 밖 프로세스)에게 보이지 않는다.** 선택지: (a) 매니페스트에 `desktop6:RegistryWriteVirtualization=disabled` + restricted capability `unvirtualizedResources`를 넣는다. 로컬 테스트판에서는 가능하지만, Store 승인은 사유 심사라 불확실하다(미확인). (b) 승인 창을 그대로 두고 말풍선으로 "한글 창에서 [모두 허용]을 눌러 주세요"라고 안내한다. Store판의 기본값. (c) 보안 모듈 DLL의 재배포 허용 여부는 한컴 SDK 라이선스상 미확인 → 한컴에 확인할 때까지 번들하지 않는다 |
| 한글이 없을 때 | `capabilities`에서 ProgID 등록 여부를 확인한다. 카드는 회색 + 자물쇠 배지 + "한글 프로그램이 있어야 해요"로 바꾸고, 드롭하면 말풍선으로 "이 PC에 한글이 없어서 바꿀 수 없어요. 한글에서 [파일 > PDF로 저장하기]를 쓰거나 한글이 설치된 PC에서 해 주세요"라고 안내한다(`DEPENDENCY_MISSING`). 카드를 숨기지 않는 이유는 기능의 존재를 알리기 위해서다. 설정에서 숨길 수 있다 |
| 기타 위험 | 한글이 실행 중인 사용자 문서와 충돌(별도 인스턴스 생성 여부 미확인), 한글 업데이트 팝업, 라이선스 만료 팝업으로 멈춤 → 타임아웃 + 안내. DRM 문서는 한글 자체가 열 수 있으면 변환될 수 있지만, 결과 PDF에 보안이 적용되지 않을 수 있어 **공사 보안 규정 확인 필요** |

### 8.4 로컬 테스트용 설치 패키지 (사용자 결정 1)

CI가 세 가지 산출물을 만든다. 사용자는 GitHub Actions 실행 결과의 Artifacts에서 zip을 받는다.

| 산출물 | 용도 | 서명 | 관리자 권한 |
|---|---|---|---|
| **A. `Andomi-dev-setup.exe` (NSIS, currentUser 설치)** | 빠른 UI·기능 확인. 패키지 전용 기능(StartupTask, AppData 리디렉션)은 확인할 수 없다 | 서명 없음 → SmartScreen "Windows의 PC 보호" → [추가 정보] → [실행] | **불필요** |
| **B. `Andomi_<ver>_x64_localtest.msix` + `AndomiTest.cer` + `install.ps1`** | Store 출시 전 실제 패키지 동작 검증(권장 경로) | CI가 **자체 서명 테스트 인증서**로 서명. 인증서 주체(Subject)는 매니페스트 `Publisher`(예 `CN=AndomiLocalTest`)와 정확히 같아야 한다 | **인증서 신뢰 등록 1회만 관리자 필요**(`LocalMachine\TrustedPeople`). 그 뒤 설치/업데이트/제거는 관리자 불필요 |
| C. `Andomi_<ver>_x64.msixupload` | Store 제출용(서명 안 함, Store가 서명) | - | - |

- B의 인증서 처리
  - 테스트 인증서(PFX)는 **사용자 소유 GitHub 저장소의 Actions Secret**에 둔다(`MSIX_TEST_PFX_BASE64`, `MSIX_TEST_PFX_PASSWORD`). 최초 생성은 Windows 러너의 `New-SelfSignedCertificate`로 1회 실행하는 워크플로(`make-test-cert.yml`, 수동 실행)로 한다. 공개키 `.cer`만 아티팩트로 배포한다.
  - 설치 순서: ① `AndomiTest.cer` 더블클릭 → [인증서 설치] → **로컬 컴퓨터** → "모든 인증서를 다음 저장소에 저장" → **신뢰할 수 있는 사람** (이 단계에서 UAC 관리자 확인) ② `.msix` 더블클릭 → 앱 설치 관리자에서 [설치]. `install.ps1`은 이 두 단계를 대신해 준다(첫 단계에서 관리자 권한 상승 요청).
  - 관리자 권한이 전혀 없을 때: A(NSIS)만 쓸 수 있다. 서명 안 된 MSIX 설치(`Add-AppxPackage -AllowUnsigned` + 특수 Publisher OID)는 Windows 11 일부 버전에서 지원된다고 알려져 있지만 **조건과 관리자 필요 여부가 미확인**이라 기본 경로로 삼지 않는다.
  - "앱 설치 관리자(App Installer)"가 없거나 막혀 있으면 PowerShell `Add-AppxPackage .\Andomi.msix`를 쓴다(관리자 불필요).
  - 업데이트: 같은 인증서로 서명한 상위 버전 `.msix`를 다시 더블클릭하면 업그레이드된다. 설정은 유지된다.
  - B와 Store판을 한 PC에 같이 설치하면 다른 앱 두 개가 된다. 뮤텍스로 동시 실행을 막고, Store판을 설치하기 전에 테스트판을 제거하라고 체크리스트에 적는다.
- 상용 코드 서명 인증서(OV/EV)나 Azure Trusted Signing은 Store 경로에서는 필요 없다(Store가 서명한다). 그래서 이번 범위에서는 쓰지 않는다.

#### 8.4.1 통합 시험판 NSIS 표시 이름 (UX-CHANGE-01)

배포 대상인 통합 시험판(`spikes/s1s2`, 산출물 `Andomi-Windows-x64-Setup`)의 바로가기 이름은 한글 "안도미"로 한다. `apps/desktop`은 이전 버전이라 바꾸지 않는다.

**결정: `productName`을 `"안도미"`로 바꾼다. 바로가기 이름만 따로 바꾸지 않는다.** Tauri 2.13.1 NSIS 템플릿은 `PRODUCTNAME` 하나로 다음 이름을 모두 만든다. 하나만 바꾸면 다른 이름과 맞지 않게 된다.

| 위치 | 현재 | 변경 후 |
|---|---|---|
| 바탕화면·시작 메뉴 바로가기 | `AndomiSpikeS1S2.lnk` | `안도미.lnk` |
| 설치된 앱 표시 이름, 제거 키 `HKCU\…\Uninstall\<이름>` | `AndomiSpikeS1S2` | `안도미` |
| 기본 설치 폴더 `%LOCALAPPDATA%\<이름>` | `…\AndomiSpikeS1S2` | `…\안도미` |
| HKCU Run 값 이름(`installer-hooks.nsh`) | `AndomiSpikeS1S2` | `안도미` |
| 설치 관리자·exe 버전 정보(ProductName, FileDescription), 작업 관리자 시작 앱 표시 | `AndomiSpikeS1S2` | `안도미` |
| 번들 원본 파일 `target/release/bundle/nsis/<이름>_<ver>_x64-setup.exe` | 영문 | 한글. CI가 `Andomi-Windows-x64-Setup.exe`로 복사하므로 배포 파일 이름은 ASCII로 유지된다 |

- **바꾸지 않는 값**
  - `mainBinaryName`은 ASCII `andomi-spike-s1s2`로 유지한다. CI matrix의 `exe`·`process`, `ui-smoke.ps1`의 `Get-Process`, 재시작 관리자의 실행 중 검사, 로그와 PowerShell 5.1 스크립트가 이 이름을 쓰고 콘솔 코드 페이지 문제를 피할 수 있다.
  - `identifier`(`kr.or.auc.andomi.spike-s1s2`)도 유지한다. 일정 저장소(`%LOCALAPPDATA%\<identifier>\trial-v1.vault`), WebView2 데이터, AUMID, 자격 증명 대상 이름(§10.2)이 이 값을 사용하므로 바꾸면 기존 데이터를 잃는다.
  - `문서\AndomiSpike` 로그 폴더와 MSIX `displayName`(이미 한글)은 이번 변경 범위가 아니다.
- **기각한 대안: 설치 후 바로가기 이름만 변경.** 제거 절차는 `$DESKTOP\${PRODUCTNAME}.lnk`만 지우므로 제거 훅을 따로 만들어야 한다. 갱신 설치의 `CreateOrUpdateDesktopShortcut`이 영문 바로가기를 다시 만들 수 있다. 설치된 앱과 시작 앱 목록에는 여전히 영문 이름이 보인다.
- **기존 설치 정리(업그레이드).** 제품 이름이 바뀌면 NSIS는 기존 `AndomiSpikeS1S2` 설치를 같은 앱으로 인식하지 않는다. 그대로 두면 두 앱이 함께 설치되고 로그인 시 두 번 실행된다. `installer-hooks.nsh`의 `NSIS_HOOK_PREINSTALL`에서 다음을 처리한다.
  1. `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\AndomiSpikeS1S2`의 `UninstallString`과 `InstallLocation`을 읽는다. 값이 있으면 `ExecWait '"<uninstall.exe>" /S _?=<InstallLocation>'`을 실행한다. `/DELETEAPPDATA`는 **넘기지 않는다**. 이 옵션이 있으면 `%LOCALAPPDATA%\<identifier>`의 일정 저장소가 지워진다. 이전 제거 프로그램은 실행 중인 이전 exe를 재시작 관리자로 종료한다. 이 처리는 자신의 경로에 있는 exe만 대상으로 하므로 새 설치 검사가 이전 exe를 대신 종료하지 않는다.
  2. 제거 프로그램이 없거나 실패해도 설치를 멈추지 않는다. 이전 Run 값 `AndomiSpikeS1S2`와 `$DESKTOP\AndomiSpikeS1S2.lnk`, `$SMPROGRAMS\AndomiSpikeS1S2.lnk`를 직접 지운다. 이 이름은 이 제품만 쓰므로 바로가기 대상은 확인하지 않는다. 이전 제거 키는 이전 `uninstall.exe`가 실제로 없을 때만 지운다. 이후 `_?=`로 남은 `uninstall.exe`와 빈 폴더를 지운다.
  3. 훅 파일에는 한글 문자열을 넣지 않는다. 새 이름은 `${PRODUCTNAME}`, 이전 이름은 ASCII 상수 `AndomiSpikeS1S2`로 참조해 `.nsh` 인코딩 문제를 피한다.
- **유니코드와 한글 경로 위험.** Tauri 템플릿은 `Unicode true`로 빌드한다. 생성된 `installer.nsi`의 UTF-8 BOM 처리와 한글 `productName`의 CI 빌드 성공 여부는 **미확인**이므로 첫 CI에서 확인한다. 레지스트리, 바로가기, Rust 표준 라이브러리, WebView2는 UTF-16 API를 쓴다. Windows PowerShell 5.1이 BOM 없는 `.ps1`을 ANSI로 읽어 한글 리터럴이 깨지므로 검사 스크립트에는 한글 리터럴 대신 `[string]::new([char[]](0xC548,0xB3C4,0xBBF8))`을 쓴다. 이름을 접두어 `Andomi*`로 찾는 기존 CI 조건은 시험판에서 `-eq $product`로 바꾼다. 공문서 도우미 표지 로고는 설치 폴더가 아니라 `%LOCALAPPDATA%\kr.or.auc.andomi.spike-s1s2\docs-logo.png`(`docs_helper/logo.rs`)에서 읽어 rhwp로 문서에 넣으므로 영향을 받지 않는다(2026-12-19 rhwp 교체, [design/rhwp-migration.md](design/rhwp-migration.md)). 설치 폴더 경로를 ANSI API로 처리하는 백신, 보안 에이전트, 기관 자산관리 도구가 있는지는 **미확인**이며 공사 PC에서 실기로 확인한다.
- 영향 받는 파일과 검증 절차는 [UX-CHANGE-01](ux-change-01.md)에 정리한다.

### 8.5 Store 제출 경로

1. **Partner Center 개발자 계정**(사용자 결정): 공사 캐릭터와 공사 브랜드이므로 **회사(조직) 계정**을 권장한다. 조직 인증 서류와 수수료는 미확인(정책이 자주 바뀜). 계정 생성은 사용자가 직접 한다.
2. 앱 이름 예약(예: "안도미 도우미") → Partner Center가 주는 **Package/Identity/Name, Publisher(CN=GUID), PublisherDisplayName**을 GitHub Secret/변수(`STORE_IDENTITY_NAME`, `STORE_PUBLISHER`)에 넣는다. 그러면 CI가 Store 채널 매니페스트를 이 값으로 만든다.
3. CI `release.yml`이 산출물 C(`.msixupload`)를 만들고 WACK(Windows App Certification Kit)를 실행한다(러너에 WACK가 있는지는 미확인 → 없으면 사용자 PC에서 실행하는 항목을 체크리스트에 넣는다).
4. 제출 정보: 설명, 스크린샷(1366×768 이상), 카테고리(생산성), 연령 등급 설문, **개인정보처리방침 URL**(로컬 처리, 수집 없음을 명시하고 공사 홈페이지 등에 게시), `runFullTrust` 사유, (해당 시) `unvirtualizedResources` 사유, 캐릭터 사용 권한 근거(공사 소유 IP. 심사에서 요청하면 제출).
5. 인증 통과 → 공개 범위 선택(공개 / 링크로만 접근 가능한 비공개 목록). 1차 공개 전 비공개 목록으로 본인 검증을 권장한다.
6. 업데이트: 버전을 올린 `.msixupload`를 새 제출로 올린다. 사용자 PC의 Store가 자동 업데이트한다. 앱 내 업데이트 기능은 Store 채널에서 끈다.
7. 자동화(선택, 나중): `msstore` CLI/Partner Center 제출 API로 CI에서 제출.

### 8.6 Store 인증에서 걸릴 만한 부분 체크리스트

- [ ] `runFullTrust` 사유 문구, (한글 보안 모듈을 쓰면) `unvirtualizedResources` 사유. 거절되면 Store판에서는 §8.3 (b) 방식으로 바꾼다
- [ ] 자동 실행: 기본 꺼짐. 사용자가 명시적으로 동의해야 켜지고, 설정에서 끌 수 있어야 한다
- [ ] 항상 위 창: 전체 화면/프레젠테이션에서 자동 숨김, 트레이에서 숨기기/종료가 가능해야 한다(사용자 제어 가능성)
- [ ] 첫 실행 크래시 없음: 깨끗한 Windows 10 1809+/11에서 WebView2가 없으면 안내만 하고 크래시하지 않는다
- [ ] 설치 폴더에 쓰지 않는다(모든 쓰기는 AppData 또는 사용자 지정 위치)
- [ ] 런타임 코드 다운로드 없음(정책 10.2.2), 네트워크 사용 없음(P0~P1)
- [ ] 개인정보처리방침 URL, 앱 설명과 실제 기능 일치(정책 10.1)
- [ ] 접근성: 키보드로 카드 선택, 파일 선택 대화상자 대체 경로, 고대비 모드에서 말풍선 가독성
- [ ] 로고 규격과 `resources.pri`(배율별 로고)
- [ ] 제거 시 잔여물 없음(StartupTask 해제는 OS가 처리)
- [ ] 제3자 라이선스 고지(앱 정보 화면 + `ThirdPartyNotices.txt`)
- [ ] 캐릭터/로고 상표 권리 증빙 준비
- [ ] 한글 의존 기능: 설명에 "한컴오피스 한글 설치 필요"를 명시

---

## 9. 모델과 런타임

### 9.1 배경 제거 모델 결정

사용자가 [DS-02](reports/ds-02-bg-benchmark.md) 및 [QA 검토](reports/qa-ds02.md) 후 2A를 선택했다. 기존 보고서의 승인 대기 표시는 당시 상태다. **IS-Net general-use fp16**(90.4 MB, CPU 스레드 2, 메모리 아레나 끔)을 기본으로 채택했다. Linux N100에서 48장 추론 중앙값 4.22초, 최대 RSS 1,186 MiB였다. Windows 성능은 미확인이다. 어두운 옷이나 머리카락을 배경으로 잘못 판정할 수 있다. BiRefNet-lite는 메모리 한도를 둔 별도 실험에서만 입력 해상도 축소 가능성과 효과를 검증한다. 실험 결과는 기본 모델 적용의 선행 조건이 아니다.

[DS-02A](reports/ds-02a.md)에서 확인한 IS-Net fp16 변환본은 90,447,799바이트다. BiRefNet-lite의 512² 입력 실험은 원본과 입출력 크기만 수정한 모델 모두 추론 전 실패했다. 저해상도 메모리 절감률과 품질은 미확인이다. 아래 실측 시간은 Linux N100, 2스레드, 아레나 해제 기준이다.

| 모델 | 라이선스(가중치) | 파일 크기(별도 표기 없으면 fp32) | 입력 | CPU 추론(1장) | 품질/비고 | 판정 |
|---|---|---|---|---|---|---|
| **IS-Net general-use fp16** | Apache-2.0 | **90.4 MB 실측** | 1024² | 4.22초(48장 중앙값) | 어두운 옷·머리카락 손실 주의 | **기본 모델** |
| IS-Net general-use fp32 원본 | Apache-2.0 | 178.6 MB 실측 | 1024² | 4.11초(48장 중앙값) | 변환 전 비교 기준 | 미동봉 |
| **BiRefNet-lite fp32 원본** (ZhengPeng7, swin-T) | MIT | 224.0 MB 실측 | 1024² | 18.21초(12장 중앙값) | 최대 RSS 6,537 MiB | **경량화 실험 전용** |
| BiRefNet(일반, swin-L) | MIT | ~900MB(추정) | 1024² | 매우 느림 | 저사양 부적합 | 배제(용량) |
| U²-Net | Apache-2.0 | ~176MB | 320² | 1~2초(추정) | 경계가 거칠다 | 폴백 후보 |
| U²-Netp | Apache-2.0 | ~4.7MB | 320² | 0.2~0.5초(추정) | 품질 낮음 | 초저사양 "빠름" 모드 후보 |
| MODNet | Apache-2.0 | ~25MB | 512² | 0.3~1초(추정) | **인물 전용**(증명사진에 강함) | 옵션 후보(인물 모드) |
| BEN2 base | 미확인(MIT로 알려졌으나 확인 필요) | 미확인 | 1024² | 미확인 | | 라이선스 확인 전 보류 |
| silueta (rembg) | 미확인 | ~43MB | 320² | 미확인 | | 보류 |
| **RMBG-1.4** (BRIA) | bria-rmbg-1.4 라이선스: **비상업**, 상업 사용은 별도 계약 | ~176MB | | | 공공기관 업무 사용을 "비상업"으로 볼지 모호 | **배제** |
| **RMBG-2.0** (BRIA) | **CC BY-NC 4.0** | | | | | **배제** |

- 주의: IS-Net/U²-Net/BiRefNet은 연구용 데이터셋(DIS5K, DUTS 등)으로 학습됐다. 가중치 라이선스는 저자 표기를 따르되, 데이터셋 조건에서 오는 잔여 위험은 "미확인, 법무 검토 권장"으로 기록한다.
- 확정 절차(DS-01~03): 공사 업무형 테스트 세트(인물 증명사진, 행사 사진, 제품/물품, 로고·도장 스캔, 문서 위 물체) 40~60장 × 후보 3개(IS-Net, BiRefNet-lite, U²-Netp) × fp32/fp16/int8로 측정한다. 지표는 정성 평가(3점 척도), 저사양 기준기(4GB RAM, 2~4코어, GPU 없음) 시간과 최대 메모리. 결정 규칙: 저사양에서 1장 15초 이내, 메모리 1.5GB 이내, 정성 평균이 가장 높은 것. 같으면 작은 것.
- 모델 획득: 원 저장소/Hugging Face의 **고정 리비전 URL + sha256**을 `models/models.lock.json`에 기록한다. CI는 이 파일로 받아서 캐시한다. 저장소에는 가중치를 커밋하지 않는다(Git LFS 미사용).

### 9.2 얼굴 검출 후보 (P1)

| 모델 | 라이선스 | 크기 | CPU 속도 | 비고 | 판정 |
|---|---|---|---|---|---|
| **YuNet** (OpenCV Zoo `face_detection_yunet_2023mar`) | MIT(OpenCV Zoo 표기로 알고 있음, **배포 전 재확인 필요**) | ~0.3MB | 수 ms~수십 ms(640px, 추정) | 작은 얼굴과 단체 사진에서 양호, ONNX 제공 | **1순위** |
| **MediaPipe BlazeFace** (short/full range) | Apache-2.0 | ~0.2~1MB | 매우 빠름 | 원본은 TFLite → ONNX 변환 필요(tf2onnx, 변환 검증 필요). short-range는 근거리 셀카용이라 단체 사진에 약하다 | 2순위 |
| UltraFace (Ultra-Light-Fast-Generic-Face-Detector) | MIT | ~1MB | 매우 빠름 | 작은 얼굴 재현율이 낮다(추정) | 3순위 |
| SCRFD / RetinaFace (InsightFace 가중치) | **비상업 연구용** | | | | **배제** |
| YOLOv8-face 계열 | AGPL(Ultralytics 파생) | | | | **배제** |

- 단체 사진의 작은 얼굴을 위해 **타일 추론**(1280px 이상이면 2×2 겹침 타일)과 NMS 병합을 쓴다. 재현율 우선(놓친 얼굴은 개인정보 위험)으로 임계값을 낮게 잡고, [다르게] 옵션에 "더 꼼꼼히"(임계값을 더 낮춤)를 둔다.
- 결과 토스트 요약에 검출 개수를 보여 주고, "놓친 얼굴이 있으면 [다르게] > 더 꼼꼼히"라고 안내한다. 검출 결과 미리보기(상자 표시)는 P2.

### 9.3 해상도 키우기 (P2, 자리만)

- Real-ESRGAN `realesr-general-x4v3`(BSD-3-Clause, 수 MB), 타일 추론. Swin2SR(Apache-2.0)은 무거워서 보류. 선택적 패키지로 분리한다.

### 9.4 런타임

- **ONNX Runtime(MIT)**, Rust `ort` crate(MIT/Apache-2.0, `load-dynamic`). 기본 실행 제공자는 **CPU EP**.
- GPU 가속은 P2 검토 항목이다. ORT DirectML EP(MIT, DirectML.dll 재배포)는 유지 보수 모드로 알려져 있고, Windows ML(Windows App SDK 기반)이 후속 경로다. 둘 다 미확인이므로 P0에서는 쓰지 않는다.
- 이미지 입출력: Rust `image` crate(MIT/Apache), 디코딩 한도(픽셀 수, 메모리) 설정으로 압축 폭탄을 막는다. `kamadak-exif`(MIT/Apache)로 회전 정보를 읽는다.

---

## 10. AI 에이전트 확장 지점

### 10.1 개발용 EXAONE 검증 계약 (AR-60)

- 별도 Rust 도구 `tools/exaone-smoke`에 요청 생성, 전송, 응답 판정을 분리한다. 앱과 워커에서 의존하지 않고 설치 파일에도 넣지 않는다. 기본 테스트는 메모리에서 모의 전송기를 사용한다.
- 인자가 없으면 가상 문장과 전송 대상을 미리 보여 주고 종료한다. 정확히 `--live`를 지정한 경우에만 표준 입력 파이프에서 키 한 줄을 받아 한 번 호출한다. 잘못된 인자, 취소, 빈 키, 임시 값은 전송 전에 거부한다. 키는 Bitwarden의 `ANDOMI_EXAONE_API_KEY`에서 실행자가 주입하며 명령 인자, 파일, 로그에 남기지 않는다.
- [공식 API](https://docs.exaone.ai/en/docs/k-exaone)의 `POST https://api.exaone.ai/v1/chat/completions`에 Bearer 인증을 사용한다. 주소 고정, 리디렉션과 자동 재시도 금지, 유한 타임아웃과 응답 크기 제한을 적용한다. `model=k-exaone`, `stream=false`, `reasoning_effort=low` 및 토큰 상한을 지정한다.
- 단일 사용자 메시지는 “가상 회의가 오후 3시에 시작합니다. 30분 전 알림 시각만 HH:MM 형식으로 답하세요.”로 고정한다. 임의 입력, 첨부, 도구 호출, 일정 등록은 지원하지 않는다.
- HTTP 200에서 모델이 일치하고 첫 답변이 정상 종료되며 도구 요청 없이 공백 제거 후 `14:30`과 일치해야 성공이다. 원문, 추론 내용, 서버 오류 본문은 출력하지 않는다. 인증 실패, 한도 초과, 연결 실패, 시간 초과, 기타 HTTP 오류, 잘못된 응답은 구분 가능한 오류로 종료한다.

### 10.2 개인 EXAONE 키 관리 (KEY-01)

개발용 Bitwarden 키와 직원 개인 키는 분리한다. 이 절의 기준 구현은 배포 대상인 통합 시험판 `spikes/s1s2`(`trial_ai.rs`, `trial.html`/`trial.js`)다. 이전 `apps/desktop`의 KEY-01 임시 설정 화면(`settings.js`, 세션 메모리 보관)은 이전 버전이며 이번 개정 대상이 아니다. 화면은 로컬 `trial` 창에서 `window.__TAURI__.core.invoke`로만 호출한다. 키 등록·상태 확인·삭제는 외부 네트워크를 쓰지 않는다.

**UX-CHANGE-01 개정(사용자 결정, 2026-12-18).** 기존에는 키를 프로세스 메모리에만 두고 앱을 다시 실행할 때마다 입력받았다. 이를 바꿔 **Windows 자격 증명 관리자(Credential Manager)의 현재 사용자 범위에 저장**한다. 재실행할 때 자동으로 불러오고, 설정에서 삭제할 수 있다. 저장 형식은 아래와 같다.

| 항목 | 값 |
|---|---|
| 구현 | `windows` 0.62 crate(이미 의존)에 `Win32_Security_Credentials` 기능만 추가해 `CredWriteW`/`CredReadW`/`CredDeleteW`/`CredFree`를 직접 호출한다. 새 crate가 없으므로 `Cargo.lock`의 패키지 목록과 `deny.toml`이 바뀌지 않는다 |
| 유형·범위 | `CRED_TYPE_GENERIC`, `CRED_PERSIST_LOCAL_MACHINE`(현재 Windows 사용자의 이 PC 자격 증명 저장소에만 저장, 로밍 프로필로 이동하지 않음) |
| 대상 이름(TargetName) | `kr.or.auc.andomi.spike-s1s2/exaone-api-key` (`<identifier>/exaone-api-key`. NSIS에서는 `${BUNDLEID}/exaone-api-key`) |
| UserName | `EXAONE` (자격 증명 관리자 화면 표시용. 개인 식별 정보는 넣지 않는다) |
| 값(CredentialBlob) | 검증을 통과한 키의 ASCII 바이트(최대 1024바이트, OS 한도 2560바이트 이내). 다른 메타데이터·이메일·일정과 연결하지 않는다 |
| 보호 | Windows가 사용자 로그온 자격 증명 기반 DPAPI로 암호화한다. **같은 Windows 계정으로 실행되는 모든 프로세스는 읽을 수 있다.** 같은 계정의 악성 프로그램이나 잠금 해제된 세션을 쓰는 다른 사람은 막지 못한다 |

- **기각한 대안: `keyring` crate.** 현재 crates.io 최신은 4.2.0(MIT OR Apache-2.0)이다. 4.x는 `keyring-core`와 저장소별 crate(`windows-native-keyring-store` 1.1.0)로 구조가 바뀌어 3.x(`windows-native` 기능)와 API가 다르다. 새 패키지가 `Cargo.lock`에 늘고, `deny.toml` 라이선스 검사를 받아야 한다. 저장 범위 기본값(`CRED_PERSIST_ENTERPRISE`, 로밍 가능성)도 직접 확인해야 한다. 사용하는 Windows API는 네 개뿐이므로 직접 호출하는 편이 의존성과 검토 범위가 작다. 비 Windows 빌드에는 아래 모의 저장소를 쓴다.
- **구조.** `trial_ai.rs`에 `KeyStore` 트레이트(`read() -> Result<Option<Zeroizing<String>>>`, `write(&str) -> Result<()>`, `delete() -> Result<()>`)를 둔다. Windows는 `CredentialStore`, 비 Windows와 단위 테스트는 `MemoryStore`와 오류 주입용 `FailingStore`를 쓴다. `AiState`는 저장소와 메모리 캐시 `Option<Zeroizing<String>>`, 세대 번호를 가진다. 요청할 때 캐시가 비어 있으면 저장소에서 한 번 읽어 채운다. `CredReadW` 버퍼는 복사 직후 0으로 덮고 `CredFree`한다.

| IPC | 동작 | 성공 | 실패 |
|---|---|---|---|
| `exaone_key_status()` | 캐시 또는 자격 증명 존재만 확인. 키 값은 반환하지 않는다 | `none`, `saved` | `credential_error` |
| `exaone_key_save({key})` | 양끝 공백 제거 후 ASCII 0x21–0x7e 1~1024자 검증, `PENDING_USER_INPUT` 거부 → `CredWriteW`(기존 값 덮어쓰기) 성공 후에만 캐시 교체·세대 증가·문서 도우미 미리보기 취소 | `saved` | `invalid_key`, `credential_error` |
| `exaone_key_delete()` | 확인 후 `lock_session`(캐시 삭제, 세대 증가, 일정 잠금, 달력 닫기) → `CredDeleteW`. 대상이 없으면(`ERROR_NOT_FOUND`) 성공 | `none` | `credential_error` |
| `exaone_open_guide()` | 인자 없음. 코드에 고정한 `https://docs.exaone.ai/ko/docs/overview`를 `ShellExecuteW("open")`으로 기본 브라우저에 연다 | `ok` | `connection` |

상태값 `session`은 없앤다. 문서 도우미 상태의 `ai` 필드도 `'none' | 'saved'`로 바꾼다. 마스킹한 입력은 요청 직후 비운다. 키 조회 IPC를 만들지 않는다. 자격 증명 관리자 이외의 파일, 일반 설정, 로그, 웹 저장소, 백업에는 키를 기록하지 않는다. 클라우드 동기화는 하지 않는다. 키를 처음 등록하거나 교체할 때는 저장 전에 고정 문장 최소 요청 한 번으로 유효성을 확인한다(200만 저장, 401·403은 `invalid_key`, 그 밖은 `unverified`로 저장하지 않음). 처음 설계의 "유효성 확인용 API 전송 금지"는 사용자 요청으로 2026-12-19에 바꿨다. 로그에는 `credential read failed` 같은 사건 이름과 Win32 오류 번호만 남기고 키와 대상 값은 남기지 않는다.

- **잠금·무입력·창 닫기와의 관계.** 메모리 캐시만 내리고 저장된 자격 증명은 유지한다.
  - 일반 창 닫기: 기존과 같다. 일정은 잠그고 대화는 지우며 캐시는 유지한다.
  - 명시적 잠금, 달력 잠금, 5분 무입력, Windows 세션 잠금·접근 상실, 트레이 종료: 일정 잠금, 대화·문서 도우미 미리보기 삭제, **캐시 삭제와 세대 증가**(진행 중인 응답 폐기)를 수행한다. 자격 증명은 지우지 않는다. 다음 요청 때 자동으로 다시 읽으므로 키를 다시 입력하지 않는다.
  - 그 결과 잠금 뒤 화면은 키 등록 단계가 아니라 메뉴로 돌아간다. 일정은 개인 암호를 다시 입력해야 볼 수 있다. 잠금 버튼 문구는 `잠금 · 키 지우기`에서 `잠금`으로 바꾼다. 달력 잠금 버튼도 `title` "안도미와 달력의 일정을 잠급니다. 저장된 키는 유지됩니다", `aria-label` "일정 잠금"으로 맞춘다.
  - 키 삭제만이 저장된 키를 지운다. 삭제하면 기존처럼 일정도 잠근다.
- **저장 실패.** `CredWriteW`가 실패하면 메모리에만 임시로 두지 않는다(대체 동작 없음). 이전 상태(`none` 또는 이전에 저장된 키)를 그대로 유지하고 `credential_error`를 돌려준다. 읽기 실패 시 상태는 `credential_error`다. UI는 `unknown`(확인 필요)과 `상태 다시 확인` 버튼을 보여 준다. 저장된 값이 검증 규칙에 맞지 않으면 `none`으로 처리하고 지우지 않는다. 다음 등록 때 덮어쓴다. 기관 그룹 정책(예: 자격 증명 저장 제한)으로 일반 자격 증명 쓰기가 막히는지는 **미확인**이므로 공사 PC 실기에서 확인한다.
- **제거(uninstall).** `installer-hooks.nsh`의 `NSIS_HOOK_POSTUNINSTALL`에서 `$DeleteAppDataCheckboxState = 1`이고 `$UpdateMode <> 1`일 때만 `System::Call 'advapi32::CredDeleteW(w "${BUNDLEID}/exaone-api-key", i 1, i 0) i .r0'`을 실행한다. Tauri 제거 화면의 **앱 데이터 삭제** 확인란 또는 `/DELETEAPPDATA`와 같은 조건이며, 이때 일정 저장소도 함께 지운다. 확인란 없이 제거하면 키는 남는다. 재설치할 때 저장된 키가 의도치 않게 지워지지 않게 하려는 조건이다. Tauri CLI 2.13.1 NSIS 템플릿(`pages/reinstall.nsh`) 기준으로 재설치 경로는 셋이다. (1) 설치 관리자가 passive일 때만(무인자 더블클릭은 `installer-hooks.nsh`가 passive로 바꾼다) 이전 제거 프로그램을 `/P`로 실행하며, 확인 페이지가 없어 확인란이 선택되지 않으므로 키가 유지된다. (2) 대화형 재설치에서는 `/P` 없이 실행되어 **앱 데이터 삭제** 확인란이 있는 제거 확인 페이지가 보인다. 사용자가 확인란을 고르지 않으면 키가 유지되고, 고르면 일정 저장소와 함께 키도 지워진다. (3) `/S` 재설치는 재설치 페이지를 건너뛰어 이전 제거 프로그램을 실행하지 않는다. 제거 후 남은 키는 다시 설치하면 자동으로 불러온다. PC 인계 절차의 기본 경로는 **앱 설정에서 키 삭제**다.
- **PC 인계.** 키가 Windows 계정에 남으므로 앱 종료만으로는 정리되지 않는다. 인계 전에 설정에서 키를 삭제한다. 앱을 제거하면서 정리할 때는 **앱 데이터 삭제**를 선택한다. 공용 Windows 계정에서는 같은 계정 사용자가 저장된 키로 AI 기능을 쓸 수 있다. 로컬 삭제는 발급처의 키 폐기가 아니다. 이전 PC에 접근할 수 없거나 노출이 의심되면 발급처에서 기존 키를 폐기하고 재발급한다.
- **발급 안내 링크.** 키 입력란 바로 위, 안내 목록 아래에 **개인 API 키 발급받으러 가기 ↗** 버튼을 둔다(`id="guide"`). 미등록 첫 화면과 설정 화면에 모두 보인다. `<a href>`가 아니라 링크 모양의 `<button type="button">`으로 만들어 WebView가 직접 이동하지 않게 하고 `exaone_open_guide()`만 호출한다. `trial` 창의 `on_navigation(local)`은 외부 이동을 계속 거부한다. 허용 URL은 Rust 상수 하나로 고정한다. 화면에서 URL이나 인자를 받지 않는다. `tauri-plugin-opener`/`shell` 플러그인은 추가하지 않고 capability도 바꾸지 않는다. 열기에 실패한 경우에만 주소 `https://docs.exaone.ai/ko/docs/overview`를 선택 가능한 텍스트로 보여 준다.

### 10.3 개인 일정과 인사이동 시 백업·복원 (MOVE-01 설계 확정)

사용자 선택 1A에 따라 서버 없이 개인 암호로 로컬 데이터를 보호하고 암호화 파일로 이동한다. 아래는 구현 기준이다. 일정과 알림은 오프라인에서 동작하며 EXAONE 키를 잃어버리거나 교체·폐기해도 조회, 알림, 백업과 복원에 영향을 주지 않는다. API 키를 사용자 식별이나 암호화에 사용하지 않는다.

1. **개인 데이터 잠금**. 공용 PC와 공용 Windows 계정에서도 개인별 로컬 일정 저장소를 별도 잠금 암호로 암호화한다. 시작 시 잠그고 자리 비움·Windows 잠금·사용자 전환 때 다시 잠근다. 잠금 중에는 일정 내용과 개인 알림을 노출하지 않고 잠금을 해제할 때 놓친 알림을 보여 준다. 공용 계정에서 다른 사람이 앱을 사용할 수 있으므로 인계 전에는 수동으로도 잠근다.
2. **내보내기**. 잠금을 해제한 사용자의 일정 ID, 내용, 시간대, 반복·예외, 완료 상태, 알림 규칙과 발송 이력만 내보낸다. API 키, 인증정보, 잠금 암호, 첨부 파일과 로컬 경로는 제외한다. 별도 백업 암호로 무결성을 검증할 수 있게 암호화하고 기관이 허용한 위치에 저장한다. 평문 임시 파일을 만들지 않는다. 백업 암호를 잃으면 해당 파일은 복구할 수 없다. 원본에 접근할 수 있을 때 새 백업을 만든다.
3. **불러오기**. 새 PC에서 대상 개인 저장소를 만들거나 잠금을 해제한다. 백업 암호와 무결성, 형식 버전, 크기, 일정 필드와 반복 규칙을 검증한 뒤 추가·중복·충돌 건수를 먼저 표시한다. ID와 내용이 같으면 건너뛰고 동일 ID의 내용이 다르면 사용자가 기존 유지 또는 교체를 고른다. 확인 후 일정과 알림 상태를 한 트랜잭션에 반영한다. 실패·취소 시 기존 데이터를 유지한다. 성공 후 발송 이력에 따라 알림을 재구성해 중복 발송을 방지한다.
4. **이전 PC 정리**. 새 PC에서 일정 건수, 반복 일정, 다음 알림을 확인한다. 백업이나 복원만으로 원본을 자동 삭제하지 않는다. 이전 PC에서 본인 저장소 잠금을 해제하고 별도 삭제 확인을 거쳐 해당 사용자 데이터와 예약 알림을 정리한다. API 키도 설정의 **키 삭제**로 Windows 자격 증명 관리자에서 따로 지우고 앱을 종료한다(§10.2). 이전 PC에 접근할 수 없으면 담당 부서에 정리를 요청한다. 새 PC에서 기존 PC를 원격 삭제하지 않는다.

#### 일정 및 개인 데이터 설정 화면 계약

초기 화면 모형은 기존 앱과 분리한다. 가상 데이터와 메모리 상태만 사용하며 실제 암호 입력, 파일 접근, 영구 저장, 알림 발송, 네트워크 호출을 하지 않는다. 모의 동작임을 표시한다.

| 타입 | 화면에서 사용하는 값 |
|---|---|
| VaultState | `'empty' \| 'locked' \| 'unlocked'` |
| Schedule | `{id:string,title:string,startAt:string,timeZone:string,repeat:'none'\|'daily'\|'weekly'\|'monthly',remindMinutes:number[],done:boolean}` |
| Preview | `{added:number,duplicates:number,conflicts:{id:string,current:Schedule,incoming:Schedule}[]}` |
| 충돌별 선택 | 일정 ID별 `'keep'`(기본) 또는 `'replace'` |

- **일정**. 저장소가 없으면 생성 안내, 기존 저장소는 잠금 상태로 시작한다. 잠금을 풀면 목록, 추가, 완료 표시를 제공한다. ID는 생성 후 유지한다. 제목은 공백만 입력할 수 없다. 시작 시각은 UTC 오프셋을 포함한 ISO 8601, 시간대는 IANA 이름(기본 `Asia/Seoul`)이다. 알림은 시작 시각에서 뺄 0 이상의 정수 분 목록이며 중복은 제거한다. 빈 목록은 알림 없음이다. 반복 완료는 화면의 해당 회차에만 적용한다. 회차 및 알림 발송 이력은 저장소에서 별도로 관리한다.
- **설정 → 개인 데이터**. 직접 잠금, 내보내기, 불러오기, 이전 PC 정리를 분리한다. 잠그면 목록, 편집 내용, 미리보기와 충돌 선택을 지운다. 잠긴 상태에서는 코어도 데이터 접근을 거절한다. 불러오기 확정 전 저장소가 바뀌면 다시 미리 본다. 인계 정리는 복원 확인 안내 후 별도로 재인증하고 삭제 대상을 확인한다. 공유 Windows 계정에서 다른 직원이 이미 잠금 해제된 세션을 인수하는 상황은 암호로 막을 수 없으므로 인계 전 잠그거나 앱을 완전히 종료한다.

#### 저장소와 파일 형식의 경계

Rust 코어만 데이터 파일과 암호를 다룬다. 암호·복호화 키·일정 내용을 일반 설정, 작업 이력, 로그나 오류 메시지에 기록하지 않는다. UI의 Schedule은 저장 파일 전체를 나타내지 않는다. 백업 본문은 허용된 일정·회차·알림 필드만 명시적으로 직렬화한다. 형식 버전과 용도를 구분하고 개인 저장소와 내보내기 파일은 각각 독립적으로 암호화한다. [MOVE-02A v1 명세](move-format.md)에 Argon2id와 ChaCha20-Poly1305 매개변수, 크기 상한, IPC, 회차 식별과 검증값을 정의했다.

복원 시 헤더 크기, 허용된 버전과 키 유도 비용을 먼저 제한한다. 인증 성공 전 본문을 처리하지 않는다. 손상·암호 오류는 동일한 오류로 처리한다. 동일 백업 내 중복 ID는 거부한다. 백업 파일은 새 이름으로만 쓰고 검증 실패 시 기존 파일을 보존한다. 개인 잠금 암호를 잃으면 해당 저장소에서 복구할 수 없으며, 별도 백업과 백업 암호가 있을 때만 새 저장소로 옮길 수 있다. 서버 재설정이나 원격 복구는 제공하지 않는다.

### 10.4 Phase 6 앱 연동 (예약)

외부 전송은 기본으로 끈다. 전송할 문장을 먼저 보여 주고 사용자가 확인한 경우에만 전송한다. 개인정보와 내부 문서는 전송하지 않는다. 첨부 경로와 도구 실행 결과는 로컬에 유지한다.

```mermaid
flowchart LR
  PET[pet 클릭] -->|clickAction=open-chat| CHAT[chat 창]
  CHAT -->|agent_send| AH[AgentHost]
  AH -->|LlmProvider trait| LLM[(K-EXAONE 2.5 API)]
  AH -->|tool call| TR[ToolRegistry]
  TR -->|helper.json agentTool + optionsSchema| JQ[JobQueue: jobs_submit origin=agent]
  JQ --> WK[worker]
```

- `ToolRegistry`: 등록된 도우미 중 `agentTool`이 있는 것을 `{name, description, inputSchema = {inputs: string[], options: optionsSchema}}`로 자동 노출한다. 결과는 `JobSummary.metrics` + `OutputFile[]`. 도우미를 추가하면 도구도 자동으로 늘어난다.
- `AgentHost` 인터페이스(예약): `start_session() / send(message, attachments: path[]) / cancel() / on_event(token|tool_call|tool_result|done|error)`.
- `LlmProvider` 트레이트(예약): `chat(messages, tools, stream) -> Stream<Event>`. 로컬 모델이든 원격 API든 이 뒤에 숨긴다. **지금은 구현체를 두지 않는다.**
- 안전 규칙(지금 문서로 고정)
  - 에이전트가 시작한 작업(`origin:"agent"`)이 파일을 쓰기 전에 사용자 확인 카드를 띄운다(기본).
  - 에이전트는 사용자가 대화에 첨부하거나 드롭한 경로에만 접근한다. 디렉터리 탐색 도구는 기본 제공하지 않는다.
  - 워커는 계속 네트워크를 쓰지 않는다. 네트워크는 `AgentHost`(코어)에만 허용하고, 프록시 설정 자리(`settings.agent.network.proxy`)를 둔다.
  - 붙이는 시점에 개인정보처리방침, Store 데이터 수집 고지, (원격 LLM이면) 공사 보안성 검토를 갱신한다.
- 예약 식별자: 창 `chat`, 이벤트 `agent://*`, 명령 `agent_*`, 설정 `agent`, crate `andomi-agent`(빈 상태로 만들지 않고 이름만 예약).

---

## 11. 디렉터리 구조 (저장소)

```
andomi/
├─ apps/desktop/
│  ├─ src/                         # 프런트 (TS/React)
│  │  ├─ windows/{pet,stage,settings,options,chat(예약)}/
│  │  ├─ ipc/                      # client.ts (Tauri), mock.ts (브라우저 개발/테스트용 가짜 코어)
│  │  ├─ generated/                # andomi-api에서 생성한 TS 타입 (수정 금지)
│  │  ├─ helpers/<id>/             # 커스텀 옵션 UI (필요할 때만)
│  │  ├─ components/{Bubble,Toast,CardMenu,SchemaForm,Sprite}/
│  │  └─ assets/sprites/           # 자산 파이프라인 산출물 + sprites.json
│  └─ src-tauri/                   # 코어 (Rust)
│     ├─ src/{main.rs, windows/, hit_test/, ipc/, jobs/, supervisor/, registry/, settings/, history/, system/{startup,tray,presentation,clipboard,shell}/, logging/}
│     ├─ capabilities/             # Tauri 권한 (최소)
│     └─ tauri.conf.json
├─ crates/
│  ├─ andomi-api/                  # 공용 타입, 명명 규칙, 범위 파서, 스키마/TS 생성
│  ├─ andomi-processors/           # bg_remove, pdf_merge, pdf_split, face_blur, hwp_to_pdf(cfg windows), upscale(P2)
│  └─ andomi-worker/               # 워커 바이너리 (NDJSON 루프, ModelStore, 취소)
├─ helpers/<id>/{helper.json, options.schema.json}
├─ assets/
│  ├─ source/andomi_original.ai    # 원본 (읽기 전용, 수정 금지)
│  └─ poses.yaml                   # 포즈 정의, 원본 sha256
├─ tools/
│  ├─ asset-pipeline/              # Python/uv, PyMuPDF (빌드 전용, AGPL 격리)
│  └─ model-prep/                  # 모델 다운로드, 검증, 변환, 양자화, 벤치마크 (Python/uv)
├─ models/models.lock.json         # URL + sha256 (가중치 자체는 gitignore)
├─ packaging/
│  ├─ msix/{AppxManifest.local-test.xml.tmpl, AppxManifest.store.xml.tmpl, Assets/, priconfig.xml}
│  ├─ nsis/                        # 개발 설치본 설정
│  ├─ scripts/{stage-layout.ps1, install.ps1}
│  └─ ThirdPartyNotices.txt        # 생성물
├─ tests/
│  ├─ fixtures/{images,pdf,hwp}/   # 공개 가능 샘플만 (실제 공문서 금지)
│  └─ e2e/                         # tauri-driver 기반 (Windows CI)
├─ .github/workflows/{ci.yml, windows-build.yml, release.yml, make-test-cert.yml}
└─ docs/{architecture.md, tasks.md, test-checklist.md, adr/}
```

### 11.1 런타임 위치 (사용자 PC)

| 항목 | 위치 | 비고 |
|---|---|---|
| 프로그램, 모델, DLL | MSIX 설치 폴더(`C:\Program Files\WindowsApps\...`, 읽기 전용) | NSIS판은 `%LOCALAPPDATA%\Programs\Andomi` |
| 설정 | `%LOCALAPPDATA%\AUC.Andomi\settings.json` (MSIX에서는 패키지 LocalCache로 자동 리디렉션) | `schemaVersion` 마이그레이션 |
| 작업 기록 | 같은 폴더 `history.jsonl` (최근 50건, [다르게] 재실행용) | 파일명 포함 → 설정에서 "기록 지우기" |
| 로그 | 같은 폴더 `logs/andomi-YYYYMMDD.log` (`tracing`, 일 단위 회전, 7일 보관, 파일당 10MB) | 기본으로 **파일명을 마스킹**(sha256 앞 8자 + 확장자). 워커 stderr 포함. 트레이 "로그 내보내기" → 바탕화면 zip |
| 크래시 | 같은 폴더 `crash/` (패닉 메시지와 백트레이스. 미니덤프는 P2) | 외부 전송 없음 |
| 임시 | 같은 폴더 `tmp/` (시작할 때 정리) + 결과 폴더의 `.~andomi-*.tmp` (작업 중에만) | |

### 11.2 업데이트 방식

| 채널 | 방식 |
|---|---|
| 로컬 테스트(MSIX) | 새 CI 빌드 `.msix`를 더블클릭해서 덮어 설치. 앱 내 업데이터 없음 |
| 개발 설치본(NSIS) | 새 setup.exe를 다시 실행 |
| Store | Store 자동 업데이트. 앱 내 업데이터 없음(Tauri updater 플러그인은 쓰지 않는다) |

채널은 빌드 시 `ANDOMI_CHANNEL=dev|local-test|store`로 고정되고 `app_info`로 노출된다.

---

## 12. CI 빌드 방안 (GitHub Actions 전제)

> 사용자 소유 GitHub 저장소(비공개 권장. 원본 .ai와 공사 자산 포함)가 필요하다. 저장소와 Secret 생성은 사용자가 한다.

| 워크플로 | 러너 | 단계 | 산출물 |
|---|---|---|---|
| `ci.yml` (PR/푸시) | ubuntu-latest | Rust fmt/clippy/test(`andomi-api`, `andomi-processors`. PDF와 이미지 처리기는 Linux에서도 테스트. PDFium Linux 바이너리 사용), 프런트 lint/typecheck/vitest(mock IPC), 생성 타입 diff 확인, 자산 파이프라인 재현성 확인, 라이선스 검사(`cargo-deny`로 AGPL/GPL 차단, 프런트는 `license-checker`) | 테스트 리포트 |
| `windows-build.yml` (main 푸시, 수동) | windows-latest | 모델 받기(`models.lock.json`, 캐시) → `cargo build --release`(코어, 워커) → `tauri build --no-bundle` → `stage-layout.ps1`(exe, dll, 모델, 스프라이트, 로고 배치) → `makepri` → `makeappx pack`(local-test 매니페스트) → `signtool sign`(테스트 PFX Secret) → NSIS 설치본 → **스모크 테스트**: 러너에 인증서 등록 + `Add-AppxPackage` + 앱 실행 10초 생존 확인 + `andomi-worker --selftest tests/fixtures`(모델 로드, 배경 제거 1장, PDF 합치기/나누기) + 제거 | `Andomi-localtest-<ver>.zip`(msix, cer, install.ps1, 체크리스트 링크), `Andomi-dev-setup.exe` |
| `release.yml` (태그 `v*`) | windows-latest | 위와 같음 + store 매니페스트로 `.msixupload` 생성 + WACK 실행(가능하면) + ThirdPartyNotices 생성 | `.msixupload`, WACK 리포트 |
| `make-test-cert.yml` (수동, 1회) | windows-latest | `New-SelfSignedCertificate`로 테스트 인증서 생성 → PFX를 base64로 출력해 사용자가 Secret에 등록하도록 안내(로그에 노출하지 않고 만료 기간이 짧은 아티팩트로 전달) | 일회성 |

- Linux 로컬 개발: `bun run dev`(브라우저 + mock IPC)로 UI를 개발하고, `cargo tauri dev`(webkitgtk, X11 컴포지터 필요)로 투명 창을 대략 확인한다. `cargo xwin build --target x86_64-pc-windows-msvc`로 Windows 컴파일 오류를 미리 잡는다(선택).
- E2E: `tauri-driver` + msedgedriver로 Windows 러너에서 설정 창과 카드 클릭 → 파일 선택 경로를 자동화한다. **탐색기 드래그앤드롭, 투명도, 클릭 통과는 CI에서 검증하지 않는다**(사용자 실기 테스트).
- 사용자 전달 흐름: CI가 성공하면 Actions 실행 페이지의 Artifacts → zip 다운로드 → `docs/test-checklist.md`대로 설치/테스트 → 결과를 체크리스트 양식으로 회신(스크린샷, 로그 zip).

---

## 13. 설계 확인용 스파이크 (제안만, 이번 작업에서 구현하지 않음)

| ID | 질문 | 성공 기준 | 검증 위치 |
|---|---|---|---|
| S1 | Tauri 투명 pet 창에 탐색기 드롭 + 좌표로 카드 판정 + 드래그 중 창 크기 변경 | 100/125/150/175% 배율, 혼합 DPI 듀얼 모니터에서 카드 판정 정확 | 사용자 PC |
| S2 | 커서 폴링 + 히트 마스크로 클릭 통과 토글, 드래그 중에도 동작 | 캐릭터 옆 1px 투명 영역 아래 바탕화면 아이콘이 클릭·더블클릭됨. 캐릭터 위로는 드롭됨. 유휴 CPU 1% 미만 | 사용자 PC |
| S3 | MSIX 안에서 ORT `load-dynamic` + 패키지 DLL 로드(System32 충돌 없음) | 셀프테스트 통과 | CI + 사용자 PC |
| S4 | PDFium 합치기/나누기 충실도(한글에서 만든 PDF, 스캔 PDF, 양식 PDF, 대용량 500쪽) | 시각 비교 통과, 500쪽 나누기 30초 이내 | CI(Linux) |
| S5 | MSIX full trust에서 한글 COM 자동화 + 보안 승인 창 처리 방식 | 승인 창 없이(local-test) 또는 1회 승인으로(Store판) 변환 성공 | **사용자 PC(한글 설치)** |
| S6 | `--no-bundle` + makeappx 파이프라인, 워커 자식 프로세스 실행 | 러너 설치·실행·제거 성공 | CI |
| S7 | WinRT `StartupTask` 호출(Rust `windows` crate) | 재로그인 후 자동 실행 | 사용자 PC |

S1/S2 결과에 따라 Tauri 유지 또는 WPF 셸 폴백을 결정한다(ADR로 기록).

---

## 14. 라이선스 표

| 구성 요소 | 라이선스 | 배포 형태 | 판정/의무 |
|---|---|---|---|
| Tauri, wry, tao | MIT / Apache-2.0 | 정적 링크 | 고지 |
| WebView2 Runtime | Microsoft 재배포 조건 | **번들 안 함**(OS 것) | - |
| React, Vite(빌드), 기타 npm | MIT 등 | 번들 | `license-checker`로 GPL/AGPL 차단 |
| ONNX Runtime | MIT | `onnxruntime.dll` 동봉 | 고지 |
| `ort` crate | MIT / Apache-2.0 | 링크 | 고지 |
| PDFium (+ FreeType FTL, libjpeg-turbo, zlib, lcms2, OpenJPEG, ICU 등 포함 서드파티) | BSD-3-Clause / Apache-2.0 + 각 서드파티 | `pdfium.dll` 동봉(bblanchon/pdfium-binaries 등) | 서드파티 고지를 모두 포함. FreeType은 FTL을 선택하고 크레디트 표기 |
| `pdfium-render` | MIT / Apache-2.0 | 링크 | 고지 |
| `image`, `serde`, `tracing`, `windows` crate 등 | MIT / Apache-2.0 | 링크 | `cargo-deny`로 관리 |
| IS-Net 가중치 | Apache-2.0 | 모델 동봉 | 고지, 데이터셋 잔여 위험 기록 |
| BiRefNet 가중치 | MIT | (채택 시) 동봉 | 고지 |
| U²-Net / U²-Netp | Apache-2.0 | (채택 시) 동봉 | 고지 |
| MODNet | Apache-2.0 | (채택 시) 동봉 | 고지 |
| **YuNet** | MIT(재확인 필요) | 동봉 | 고지 |
| **MediaPipe BlazeFace** | Apache-2.0 | (채택 시) 동봉 | 고지 + 변환 사실 명시 |
| UltraFace | MIT | (채택 시) | 고지 |
| Real-ESRGAN realesr-general-x4v3 (P2) | BSD-3-Clause | 선택적 패키지 | 고지 |
| PyMuPDF / MuPDF | **AGPL-3.0** | **빌드 도구 전용, 앱 미포함** | 앱과 분리. 산출물만 사용 |
| oxipng(도구) | MIT | 도구 전용 | - |
| 안도미 캐릭터, AUC 로고 | 안양도시공사 소유(사용 승인 받음) | 스프라이트, 로고 | Store 심사용 권리 증빙 준비 |
| 한컴오피스 한글 | 상용(사용자 보유) | **번들 안 함**, COM 호출만 | 보안 모듈 DLL 재배포 여부 미확인 → 번들 금지 |
| **배제**: RMBG-1.4(비상업), RMBG-2.0(CC BY-NC), InsightFace SCRFD/RetinaFace 가중치(비상업), Ultralytics YOLO 계열(AGPL), iText(AGPL), MuPDF 런타임(AGPL), Ghostscript(AGPL), poppler/pdftk/pyhwp/H2Orestart(GPL/AGPL) | | | 앱에 포함 금지. CI 라이선스 검사로 차단 |

---

## 15. Windows 실기 검증이 반드시 필요한 항목 (CI로 대체 불가)

사용자가 직접 수행한다. 단계별 절차는 `docs/test-checklist.md`에 있다.

1. 투명 창 렌더링(검은 배경이나 테두리가 생기지 않는지), GPU와 드라이버, 원격 데스크톱/VDI 환경.
2. 투명 영역 클릭 통과, 캐릭터 위 클릭, 바탕화면 아이콘 조작 간섭(S2).
3. 탐색기 → 카드 드롭 판정. 배율 100/125/150%, 다중 모니터(S1).
4. 가상 파일 드롭(Outlook 첨부, 메신저, zip 내부) 안내 문구.
5. 항상 위와 전체 화면 / PowerPoint 슬라이드 쇼 자동 숨김, Win+D, 가상 데스크톱, 작업표시줄 자동 숨김.
6. MSIX 설치(인증서 관리자 1회), 업그레이드, 제거, 설정 유지.
7. StartupTask: 재로그인 자동 실행, 작업 관리자 시작 앱 토글과 동기화(S7).
8. 저사양 성능: 배경 제거 시간과 메모리, 유휴 CPU, 메모리 총량.
9. 백신(V3 등), 문서보안(DRM), 제어된 폴더 액세스, SmartScreen 동작.
10. 한글 COM 변환: 한글 버전별, 보안 승인 창, 한글이 실행 중일 때, 한글 미설치 안내(S5).
11. 네트워크 드라이브, OneDrive, 한글/특수문자/긴 경로 파일명.
12. WebView2 미설치 또는 구버전 PC에서 안내 동작.
13. 고대비 모드, 키보드 조작, 내레이터로 카드 이름 읽기.
14. (Store 직전) WACK 로컬 실행 결과.

---

## 16. 위험과 미확인 사항

| # | 항목 | 영향 | 대응 |
|---|---|---|---|
| R1 | Tauri 창 단위 클릭 통과와 드래그 중 토글이 기대대로 동작하는지(미확인) | 핵심 UX | S1/S2 먼저 → 실패하면 WPF 셸 폴백(워커 재사용) |
| R2 | 고DPI/혼합 DPI 드롭 좌표 변환 오류(Tauri 이슈 이력이 있다고 알려짐, 미확인) | 엉뚱한 카드에 드롭 | 코어에서 변환하고 실기 검증. 판정 여유 여백 |
| R3 | 한글 COM: 버전별 API 차이, 보안 승인 창, HKCU 가상화, `unvirtualizedResources` Store 승인 여부(미확인), 보안 모듈 재배포권(미확인) | P1 기능 품질/Store 승인 | 로컬 테스트판에서 먼저 검증. Store판은 승인 창 안내 방식 |
| R4 | 배경 제거 CPU 속도와 메모리(모든 수치 추정) | 저사양에서 느림 | DS 벤치마크, 양자화, 빠름 모드(U²-Netp) |
| R5 | 학습 데이터셋 라이선스 잔여 위험(IS-Net, BiRefNet, U²-Net) | 법적 | 법무 검토 요청 항목으로 기록 |
| R6 | YuNet 라이선스 표기 재확인, BEN2/silueta 라이선스 미확인 | 모델 선택 | 확인 전 미채택 |
| R7 | WebView2 미설치 PC(폐쇄망 Windows 10) | 실행 불가 | 시작 시 안내. 개발 설치본 NSIS에는 부트스트래퍼 포함 가능 |
| R8 | DRM, 백신, 제어된 폴더 액세스가 쓰기나 실행을 차단 | 기능 실패 | 오류 코드별 안내, 로그 |
| R9 | 탐색기 드롭 순서 ≠ 사용자 의도 순서 | 합본 순서 오류 | 합치기는 순서 확인 UI 필수 |
| R10 | PDFium의 책갈피/양식 미보존 | 결과 품질 | 알려진 제약으로 고지, P2 보완 |
| R11 | 상주 창 메모리(WebView2 창 여러 개) | 저사양 | stage를 필요할 때만 생성, 유휴 애니메이션 정지 |
| R12 | Store 정책과 수수료, 계정 요건(미확인) | 출시 일정 | 사용자가 Partner Center 계정을 미리 확인 |
| R13 | tauri-cli의 MSIX 직접 지원 여부(미확인). 지원되면 조립 스크립트를 단순화 | 빌드 | S6에서 확인 |
| R14 | GitHub 러너의 WACK 사용 가능 여부(미확인) | 인증 전 확인 | 불가하면 사용자 PC에서 실행 |
| R15 | 서명 안 된 MSIX 설치(`-AllowUnsigned`) 조건(미확인) | 관리자 없는 테스트 | 기본 경로는 인증서 1회 등록 |
| R16 | 메인 포즈(입체)와 응용 포즈(평면) 스타일 차이 | 일관성 | 사용자 결정 |
| R17 | 캐릭터 원본 저장소 보관(공사 IP) | 유출 | 비공개 저장소 |
| R18 | 개인 EXAONE 키를 Windows 자격 증명 관리자에 저장(§10.2). 같은 Windows 계정의 프로세스와 공용 계정 사용자가 사용할 수 있고, 기관 그룹 정책이 저장을 막을 수 있음(미확인) | 키 노출·저장 실패 | 인계 전 키 삭제 안내, 제거 시 앱 데이터 삭제 선택, 실패 시 `credential_error` 표시 |
| R19 | 한글 `productName`("안도미")에 따른 NSIS 빌드·한글 설치 경로·기존 `AndomiSpikeS1S2` 설치 정리(§8.4.1, 미확인) | 설치 실패, 이중 설치·이중 자동 실행 | 첫 CI에서 빌드·이전 설치 모의 정리 검사, 공사 PC 실기 |

## 17. 사용자 결정이 필요한 사항

1. 상주 캐릭터 포즈: `main-run`(입체, 대표 이미지) 또는 `turn-front`(평면, 도우미와 통일).
2. 도우미 카드 이름(가칭: 쏙쏙/모아/뚝딱 안도미 등)과 문구.
3. 기본 z-order: 항상 위(기본 제안) 또는 일반.
4. Partner Center 계정 주체(공사 조직 계정 권장)와 개설 시점, 개인정보처리방침 게시 위치.
5. GitHub 저장소(비공개)와 Actions 사용, 테스트 인증서 Secret 등록.
6. 한글→PDF Store판의 보안 승인 창 처리: 안내 방식(기본) 또는 `unvirtualizedResources` 신청.
7. 추가 작화 요청 여부(§6.4 목록).
