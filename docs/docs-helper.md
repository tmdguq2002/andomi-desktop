# OFC-00 · 공문서 도우미 설계 (1차 배포 범위)

- 상태: 설계 v1 (2026-12-18). 구현 작업은 [tasks.md](tasks.md#공문서-도우미-1차)의 OFC-01~05와 OFC-QA다.
- 대상: [통합 시험판](integration-trial.md)(`spikes/s1s2`)에 공문서 도우미 창을 하나 더 붙인다. 별도 창을 추가하는 방식은 [바탕화면 달력](calendar.md)과 같다.
- 확정된 사용자 결정. 이 문서에서 다시 논의하지 않는다.
  1. 지금 열려 있는 한글 문서를 한컴오피스 한글 자동화(HwpObject COM)로 직접 고친다. Windows 전용이고 한글이 설치돼 있어야 한다. 한글이 없으면 도우미는 "한글 필요" 상태로 비활성화한다.
  2. 문서 내용은 **보낼 때마다 확인 대화상자**에서 전송 내용을 보여 주고 직원이 명시적으로 승인한 경우에만 EXAONE에 보낸다. 조용히 보내는 경로는 없다.
  3. 1차 범위는 팔레트, 글머리, 표지, 마크다운↔공문서(되돌리기 포함), AI 양식이다. 명패·참석명단, 차트, 안양시 지도, 공사 전용 서식 패키지는 2차로 미루고 확장 지점만 둔다.
- 기존 문서와의 관계
  - [architecture.md](architecture.md) D6과 §8.3(한글 COM, 보안 모듈)은 그대로 따른다. 이 문서는 "파일 변환"이 아니라 "열린 문서 편집"에 맞게 구체화한다.
  - §10.4는 "내부 문서는 전송하지 않는다"고 적고 있다. 공문서 도우미의 AI 양식에 한해 사용자 결정 2가 이를 대신한다. 매번 확인을 받고 사용자가 고른 내용만 보낸다. architecture.md §10.4에 이 예외를 반영하는 작업은 Architect의 후속 정리로 남긴다(이번 작업에서는 해당 파일을 수정하지 않는다).
  - AI 기능의 직원 배포는 [Phase 6](tasks.md#phase-6-ai-에이전트-마지막-단계)과 같은 조건(LG 이용약관과 기관 보안 검토)을 따른다. 글머리, 표지, 마크다운 변환은 AI 없이 동작하므로 이 조건과 상관없다.

아래에서 **미확인**은 한컴 공식 문서(HwpAutomation, ActionTable, ParameterSetTable 2025-04-15판, `developer.hancom.com/hwpautomation`)에서 확인하지 못했고 사용자 PC 실기로 확인해야 하는 항목이다. 공식 문서로 확인한 항목은 근거 문서 이름을 붙였다.

---

## 1. 전체 구성

```mermaid
flowchart LR
  subgraph Andomi[andomi-spike-s1s2 프로세스]
    TRIAL[trial 창<br/>말풍선 메뉴] -->|docs_show| CORE
    DOCP[docpanel 창<br/>팔레트·작업 시트] -->|invoke docs_*| CORE[Rust 코어<br/>docs_helper.rs]
    CORE --> FMT[andomi-docfmt<br/>순수 Rust: 규칙·파서·조판·역변환·양식]
    CORE --> STA[hwp-sta 스레드<br/>HwpDriver 구현 hwp_com.rs]
    CORE --> DOCK[dock 감시<br/>WinEvent 훅]
    CORE --> AI[trial_ai.rs<br/>AiState·EXAONE 전송]
  end
  STA -- out-of-proc COM<br/>IDispatch 늦은 바인딩 --> HWP[Hwp.exe<br/>사용자가 연 문서]
  DOCK -. HWND 위치·최소화·전경 .-> HWP
  AI -- 확인 후 1회 --> EX[(api.exaone.ai)]
```

- **andomi-docfmt**(새 순수 crate, `crates/andomi-docfmt`, workspace `default-members`에 포함): 서식 규칙(JSON), 마크다운 방언 파서, 조판 모델(`DocOp` 계획), 역변환, 변환 기록 지문, AI 양식 렌더링, 도킹 좌표 계산을 맡는다. Windows나 Tauri에 의존하지 않으므로 Linux에서 단위 테스트한다. `HwpDriver` 트레이트와 모의 구현(`MockHwp`)도 여기에 둔다.
- **hwp_com.rs**(spike crate, `cfg(windows)`): `HwpDriver`의 실제 구현이다. COM을 다루는 코드는 여기에만 둔다.
- **docs_helper.rs**(spike crate): 창 수명, 권한 검사, IPC, 도킹, AI 미리보기와 전송 연결을 맡는다.
- 워커(`andomi-worker`)는 쓰지 않는다. 워커는 네트워크 없이 파일을 처리하는 프로세스이고, 이 기능은 사용자가 연 문서를 대화형으로 고친다. 기존 `hwp-to-pdf`(BE-31)와는 COM 유틸리티(`dispatch` 도우미 함수)만 나중에 공유할 수 있다.

## 2. 한글 자동화 방식

### 2.1 결정: Rust 프로세스 안에서 `windows` crate로 IDispatch 늦은 바인딩

| 후보 | 판단 |
|---|---|
| **A. Rust `windows` crate, IDispatch 늦은 바인딩 (채택)** | 추가 설치가 없고 기존 Rust 코어에서 오류 코드와 시간 제한을 직접 관리한다. 한글은 out-of-proc 서버라서 한글이 멈추거나 죽어도 앱 프로세스는 HRESULT 오류만 받는다. `windows`(MIT/Apache-2.0)의 `Win32_System_Com`, `Win32_System_Ole`, `Win32_System_Variant` 기능을 쓴다. 기존 `windows-sys`는 그대로 둔다 |
| B. PowerShell 도우미 | Windows에 기본 설치돼 있지만 공공기관 PC는 실행 정책, 제한 언어 모드(Constrained Language Mode에서는 허용 목록 밖 COM 객체 생성이 막힌다), 백신·EDR 탐지에 자주 걸린다. 문서 내용을 명령줄이나 표준 입출력으로 넘겨야 해서 노출 경로도 늘어난다. 배제 |
| C. .NET Framework 4.8 도우미 exe | Windows 10/11에 기본 포함돼 설치는 없지만 언어와 빌드 체인이 하나 늘고 프로세스 간 프로토콜이 따로 필요하다. A에서 VARIANT 처리 문제가 해결되지 않을 때만 대안으로 둔다 |
| D. Python(pyhwpx 등) | 설치가 필요하다. 배제 |

- 형식 라이브러리 기반 이른 바인딩은 한글 버전마다 형식 라이브러리가 달라 쓰지 않는다. 모든 호출을 `GetIDsOfNames` + `Invoke`로 처리한다. DISPID는 연결마다 캐시한다.
- 파라미터 셋은 공식 문서의 `CreateAction(id)` → `CreateSet()` → `GetDefault(set)` → `SetItem(name, value)` → `Execute(set)` 방식만 쓴다(HwpAutomation.pdf의 CharShape 예제). 항목 이름은 문자열이어서 늦은 바인딩 코드 하나로 모든 액션을 처리할 수 있다. 파라미터 셋이 필요 없는 액션은 `HAction.Run(id)`을 쓴다.

### 2.2 스레드 (STA)

- 전용 스레드 `hwp-sta` 하나에서 `CoInitializeEx(COINIT_APARTMENTTHREADED)`를 호출하고, 연결한 `IDispatch`를 이 스레드에서만 사용한다. 코어는 `mpsc` 채널로 작업 하나(`HwpJob`)를 보내고 `oneshot`으로 결과를 받는다. Tauri 명령은 비동기로 기다리므로 창이 멈추지 않는다.
- 작업은 한 번에 하나만 실행한다. 진행 중에 들어온 요청은 큐에 넣지 않고 `hwp_busy`로 바로 거절한다. 사용자가 버튼을 연달아 눌러도 문서가 두 번 바뀌지 않는다.
- 스레드는 작업을 기다리는 동안 `MsgWaitForMultipleObjectsEx`로 메시지를 펌프한다(STA 요구 사항).
- 작업마다 시간 제한을 둔다. 글머리는 10초, 표지와 마크다운 적용은 60초다. 넘으면 `hwp_unresponsive`를 돌려주고 연결을 버린 뒤 다음 요청에서 다시 연결한다. 이미 보낸 COM 호출은 취소할 수 없으므로 한글이 나중에 일부 작업을 끝낼 수 있다. 이 경우 UI에서 "한글에서 결과를 확인하고 필요하면 Ctrl+Z로 되돌려 주세요"라고 안내한다.
- 호출하기 전에 한글 주 창에 `IsWindowEnabled(hwnd)`를 확인한다. `FALSE`이면 한글에 모달 대화상자(저장, 인쇄, 보안 승인 등)가 열려 있는 것이므로 COM을 호출하지 않고 `hwp_busy`를 돌려준다. COM 호출이 모달 대화상자 뒤에서 막히는 경우 대부분을 이렇게 피한다.

### 2.3 실행 중인 한글에 연결하기

새 한글을 띄우지 않는다. `CoCreateInstance`는 숨은 새 인스턴스를 만들기 때문에 1차에서는 쓰지 않는다.

1. **설치 확인**: `CLSIDFromProgID("HWPFrame.HwpObject")`가 성공하면 설치된 것이다. 실패하면 `hwp_not_installed`다. 공식 예제는 `HwpFrame.HwpObject.2`를 쓴다. 버전 없는 ProgID가 모든 버전에 등록돼 있는지는 **미확인**이므로 실패하면 `.2`도 시도한다.
2. **대상 창 고르기**: `EnumWindows`는 Z 순서대로 창을 돌려준다. 이 순서에서 처음 나오는 창 중 보이고 소유자가 없는 최상위 창이면서 프로세스 이미지 이름이 `Hwp.exe`인 창(`QueryFullProcessImageNameW`)을 "직원이 마지막으로 쓰던 한글 창"으로 본다. 한글 주 창의 클래스 이름은 **미확인**이라 조건에 쓰지 않는다.
3. **COM 객체 얻기**: `GetRunningObjectTable` → `EnumRunning` → 모니커마다 `GetDisplayName`을 확인해 `!HwpObject.`로 시작하는 항목을 `GetObject` → `IDispatch`로 얻는다. 이 이름 규칙(예: 한글 2022의 `!HwpObject.120.1`)은 커뮤니티 자료에서 나온 것이며 공식 문서에는 없다. **미확인**. 보조 수단으로 `GetActiveObject(CLSID)`도 시도한다(한글이 `RegisterActiveObject`를 하는지는 **미확인**).
4. **창과 객체 맞추기**: 후보 객체마다 `XHwpWindows.Active_XHwpWindow`의 `Left/Top/Width/Height`(HwpAutomation.pdf에 있는 속성)를 2단계의 HWND 사각형과 비교해 같은 창을 고른다. 이 속성의 단위(물리 픽셀인지)는 **미확인**이다. 맞는 것이 없고 후보가 하나뿐이면 그 객체를 쓴다. 여러 개인데 맞는 것이 없으면 `hwp_not_running`과 "쓰려는 한글 창을 한 번 클릭한 뒤 [다시 연결]을 눌러 주세요"를 안내한다.
5. **문서 식별**: 한 창에 탭이 여러 개면 `XHwpDocuments.Active_XHwpDocument`가 대상 문서다. 변환 기록의 키는 `(HWND, 문서 ID, 경로)`로 잡는다. 문서 ID와 경로 속성의 이름과 형식은 HwpAutomation.pdf의 IXHwpDocument 항목을 따른다. 정확한 동작은 **미확인**이다. 경로는 메모리에서만 쓰고 로그나 이벤트에 넣지 않는다.
6. **편집 가능 여부**: `EditMode`가 0(읽기 전용)이나 16(배포용 문서)이면 `hwp_readonly`다(HwpAutomation.pdf).

연결은 docpanel 창이 열려 있는 동안만 유지하고 창을 닫으면 해제한다. 한글이 닫혀 RPC 오류(`RPC_E_DISCONNECTED`, `RPC_S_SERVER_UNAVAILABLE`)가 나면 연결을 버리고 `hwp_not_running`으로 바꾼다.

### 2.4 보안 모듈(FilePathCheckerModule)의 영향

- 공식 안내에 따르면 자동화가 **로컬 파일에 접근하거나 저장할 때** 보안 승인 메시지가 뜬다. 보안 모듈 DLL을 레지스트리에 등록하고 `RegisterModule("FilePathCheckDLL", <모듈 이름>)`을 호출하면 이 메시지가 뜨지 않는다. 재배포 가능 여부와 MSIX에서 HKCU 가상화 문제는 architecture.md §8.3의 결론을 따른다. **번들하지 않는다.**
- 그래서 1차 설계는 **파일에 접근하지 않는 동작만으로** 주요 기능을 만든다.

| 동작 | 파일 접근 | 승인 창 |
|---|---|---|
| 선택 위치 읽기, 텍스트 읽기(`GetSelectedPosBySet`, `GetPos/SetPos`, `InitScan/GetText`) | 없음 | 뜨지 않음(문서 기준 추정, **미확인**) |
| 글자·문단 모양, 텍스트 넣기, 표 만들기, 쪽 나누기 | 없음 | 뜨지 않음(추정, **미확인**) |
| 로고 넣기 `InsertPicture(path)` | 있음 | **뜬다**. 모듈이 없으면 한글 창의 [접근 허용]을 직원이 눌러야 한다 |
| `GetTextFile/SetTextFile` | 문서상 내부에서 Save/Insert를 호출 | **미확인**. 1차 필수 경로에서 쓰지 않는다 |

- 로고는 표지 기능의 선택 항목이며 기본값은 켬이다. 넣을 때 팔레트에 "한글 창에 '접근 허용' 창이 뜨면 [허용]을 눌러 주세요"를 먼저 보여 준다. 허용하지 않거나 시간이 지나면 로고 없이 표지를 마무리하고 `security_denied`를 알린다. 표지의 나머지 부분은 남는다.
- 대안(실기 비교 대상): 로고 이미지를 클립보드에 넣고 `Run("Paste")`로 붙이면 파일 경로 검사를 거치지 않는다. 직원의 클립보드를 덮어쓰고 모든 형식을 복원할 수는 없으므로 기본값으로 쓰지 않는다. 실기에서 승인 창이 지나치게 불편하면 설정으로 고를 수 있게 한다(OFC-QA에서 판단).
- `status.securityModule`은 `RegisterModule` 결과를 보고만 한다(`registered|absent`). 이 앱은 레지스트리에 모듈을 등록하지 않는다. 보안 모듈 등록 실험은 BE-32 범위다.

### 2.5 기능별 사용 API

모두 `CreateAction/CreateSet/SetItem/Execute` 또는 `Run`으로 호출한다. 파라미터 항목 이름은 ParameterSetTable.pdf를 따른다.

| 용도 | API / 액션 | 파라미터 셋 항목 | 근거 |
|---|---|---|---|
| 선택 범위 | `GetSelectedPosBySet(s, e)`, `SelectionMode`(0x0F 마스크) | ListParaPos | HwpAutomation.pdf |
| 캐럿 이동 | `GetPos/SetPos(list, para, pos)`, `SelectText(spara, spos, epara, epos)`, `Run("MoveParaBegin" / "MoveSelParaEnd" / "MoveDocBegin" / "MoveDocEnd")` | - | HwpAutomation.pdf, ActionTable.pdf |
| 텍스트 읽기 | `InitScan(maskNormal, scanWithinSelection 0x00ff)` → `GetText` 반복 → `ReleaseScan` | - | HwpAutomation.pdf |
| 문단 모양 | `ParagraphShape` | ParaShape: `LeftMargin`, `Indentation`, `PrevSpacing`, `NextSpacing`, `LineSpacingType`, `LineSpacing`, 정렬(`ParagraphShapeAlignCenter` 등 별도 액션) | ParameterSetTable.pdf §91 |
| 글자 모양 | `CharShape` | CharShape: `Height`(HWPUNIT), `FaceNameHangul/Latin/...`, `Bold` | HwpAutomation.pdf 예제, ParameterSetTable.pdf |
| 텍스트 넣기 | `InsertText` | InsertText: `Text` | ActionTable.pdf |
| 기존 기호 지우기 | `SelectText` 후 `Run("Delete")` | - | ActionTable.pdf |
| 문단 나누기 | `Run("BreakPara")` | - | ActionTable.pdf |
| 표 만들기 | `TableCreate` | TableCreation: `Rows`, `Cols`, `WidthType`, `ColWidth` 등 | ParameterSetTable.pdf §116 |
| 셀 이동, 표 빠져나오기 | `Run("TableRightCell")`, `Run("Close")`(상위 리스트로 이동) | - | ActionTable.pdf |
| 쪽 나누기 | `Run("BreakPage")`(선택: `BreakSection`) | - | ActionTable.pdf |
| 표지를 문서 맨 앞에 | `Run("MoveDocBegin")` → 표지 문단들 → `BreakPage` | - | ActionTable.pdf |
| 로고 | `InsertPicture(path, embedded=true, sizeoption=1, ..., width, height)` | - | HwpAutomation.pdf |
| 상태 | `EditMode`, `IsModified`, `Version` | - | HwpAutomation.pdf |

알려진 위험(**미확인**):

- ParaShape의 `LeftMargin`과 `Indentation`의 단위는 문서상 HWPUNIT(1pt = 100)이다. 일부 버전에서 문단 여백이 두 배로 적용된다는 커뮤니티 보고가 있다. 내어쓰기를 음수로 주는지 양수로 주는지도 문서에 명시돼 있지 않다. OFC-02 실기 스모크에서 값을 하나 넣고 [문단 모양] 대화상자에 표시되는 값과 비교해 확정한다.
- 자동화로 실행한 동작이 한글의 되돌리기(Ctrl+Z) 기록에 한 단계로 묶이는지 **미확인**이다. 묶이지 않으면 Ctrl+Z를 여러 번 눌러야 한다. 1차에서는 사용자에게 이 점을 안내한다. 마크다운 변환에는 자체 되돌리기(§5.4)가 있다.
- `SetMessageBoxMode`로 한글 메시지 상자를 자동으로 누를 수 있지만 직원의 한글 전체에 영향을 주므로 **쓰지 않는다.**
- 한글 2014~2024 사이의 액션과 항목 차이는 **미확인**이다. 지원 하한은 실기 결과로 정한다. 기본값은 사용자 PC 버전이다.

### 2.6 `HwpDriver` 트레이트 (andomi-docfmt)

COM 구현과 모의 구현이 같은 계약을 따른다. 기능 로직(글머리 적용, 표지, 변환)은 이 트레이트만 호출하므로 Linux에서 시험할 수 있다.

```rust
pub trait HwpDriver {
    fn status(&mut self) -> Result<HwpStatus, HwpError>;              // 설치, 연결, 편집 가능, 버전
    fn selection(&mut self) -> Result<Selection, HwpError>;           // 목록 ID, 시작·끝 문단과 위치. 블록이 없으면 캐럿 문단
    fn paragraph_text(&mut self, at: ParaRef) -> Result<String, HwpError>;
    fn select(&mut self, range: Range) -> Result<(), HwpError>;
    fn run(&mut self, action: &'static str) -> Result<(), HwpError>;  // 허용 목록의 액션 ID만
    fn execute(&mut self, action: &'static str, items: &[(&'static str, Value)]) -> Result<(), HwpError>;
    fn insert_text(&mut self, text: &str) -> Result<(), HwpError>;
    fn insert_picture(&mut self, asset: LogoAsset, size: SizeHu) -> Result<(), HwpError>;
    fn read_range(&mut self, range: Range) -> Result<Vec<ReadBlock>, HwpError>; // 문단 텍스트와 표 셀 구조
}
```

- 액션 ID와 항목 이름은 `&'static str` 허용 목록이다. UI에서 받은 문자열로 액션을 실행하지 않는다.
- 기능 로직은 `DocOp` 계획(§5.3)을 만들고 실행기 하나가 계획을 드라이버 호출로 바꾼다. `MockHwp`는 메모리에 문서 모델(문단, 글자·문단 모양, 표)을 두고 같은 호출을 적용한다.
- 표 셀 구조를 읽는 `read_range`의 COM 구현 방식(컨트롤 순회 대 `GetTextFile("HTML","saveblock")`)은 OFC-02에서 실기로 고른다. 승인 창이 뜨지 않는 쪽을 쓴다.

## 3. 팔레트 창 `docpanel`

### 3.1 열기와 단일 인스턴스

- 진입점은 말풍선 메뉴의 **공문서 도우미** 항목이다(`trial` → `docs_show()`). 1차에서는 트레이 항목을 추가하지 않는다.
- 창 라벨은 `docpanel`, 로컬 페이지는 `/docpanel.html`이다. 이미 열려 있으면 새로 만들지 않고 복원하며 한글에 다시 연결을 시도한다. 창 생성은 달력처럼 `spawn_blocking`에서 하고, 위치를 정한 다음에 보여 준다.
- 말풍선(`trial`)을 닫아도 docpanel은 유지된다. 글머리, 표지, 마크다운 기능은 일정 저장소나 키 상태에 의존하지 않는다. AI 양식은 키가 저장되어 있을 때(`ai: 'saved'`)만 활성화된다.
- `trial::clear`(5분 무입력, 세션 접근 상실, 앱 종료)와 `lock_session`(잠금, 키 삭제)이 실행되면 docpanel의 **AI 미리보기, AI 응답, 마크다운 입력란, 변환 기록**을 지우고 진행 중인 AI 요청을 세대 번호로 무효화한다. 두 경로 모두 메모리의 키 캐시를 비우지만, Windows 자격 증명 관리자에 저장된 키는 설정의 키 삭제(`exaone_key_delete`: `lock_session` 후 `CredDeleteW`)에서만 지운다([architecture.md §10.2](architecture.md#102-개인-exaone-키-관리-key-01)). 팔레트는 닫지 않는다. 앱 종료 시에는 창을 닫고 COM 연결을 해제한다.

### 3.2 모양과 크기

| 모드 | 크기(논리 px) | 내용 |
|---|---|---|
| `compact`(팔레트) | 56 × 최대 440 | 세로 버튼 열: `□ ○ − · * ※`(규칙 파일의 단계 순서), 구분선, [표지], [MD], [AI 양식], [⋯ 연결 상태]. 맨 위에 끌기 손잡이와 닫기 |
| `expanded`(작업 시트) | 380 × 620 | 표지 입력, 마크다운 편집·검사·적용·되돌리기, AI 양식 입력과 전송 확인. 상단 [팔레트로] 버튼 |

- 창 속성: 테두리 없음, 투명 아님, 그림자 있음, 크기 조절 불가, 작업표시줄 숨김, 제목 "안도미 · 공문서 도우미". Windows 접근성 도구와 Esc 처리는 말풍선 규칙을 따른다(확인 대화상자가 떠 있으면 Esc는 대화상자만 취소한다).
- 버튼 아이콘 옆에 툴팁으로 "1단계 □ (휴먼명조 15pt)"처럼 규칙 이름을 보여 준다. 키보드로 모든 버튼에 접근할 수 있다.
- 한글이 없거나 연결되지 않은 상태에서는 기능 버튼을 회색으로 바꾸고 안내 한 줄과 [다시 연결]을 보여 준다. 숨기지 않는다(architecture.md §8.3의 "한글 필요" 원칙).

### 3.3 한글 창에 붙기(도킹)

- **위치 계산**(순수 함수, andomi-docfmt `dock::place`): 입력은 한글 창의 보이는 사각형(`DwmGetWindowAttribute(DWMWA_EXTENDED_FRAME_BOUNDS)`, 물리 px), 한글 창이 있는 모니터의 작업 영역과 배율, 팔레트 모드와 크기, 사용자가 끌어서 정한 세로 오프셋이다. 우선순위는 다음과 같다.
  1. 한글 창 오른쪽 바깥(간격 4px)에 맞추고, 세로 위치는 한글 창 위쪽에서 오프셋만큼 내린다.
  2. 오른쪽에 자리가 없으면 왼쪽 바깥에 둔다.
  3. 둘 다 없으면(최대화 등) 한글 창 안쪽 오른쪽 가장자리에서 24px 안으로 들인다. 세로 오프셋 기본값은 160 논리 px다. 한글 리본·도구상자를 가리지 않기 위한 값이고, 실기 후 조정한다.
  4. 결과를 작업 영역 안으로 자른다. 작업 시트(`expanded`)도 같은 규칙으로 놓는다.
- 배율은 **한글 창이 있는 모니터**(`MonitorFromWindow`)의 값을 쓴다. 모니터를 옮기면 다음 위치 변경 때 크기를 다시 계산한다. 음수 좌표 보조 모니터도 지원한다. 앱은 기존처럼 Per-Monitor v2로 동작한다.
- **추적**: docpanel이 열려 있는 동안 전용 스레드에서 `SetWinEventHook(WINEVENT_OUTOFCONTEXT)`를 한글 프로세스 ID로 한정해 건다. 받는 이벤트는 `EVENT_OBJECT_LOCATIONCHANGE`(대상 HWND, `OBJID_WINDOW`만), `EVENT_SYSTEM_MINIMIZESTART/END`, `EVENT_SYSTEM_MOVESIZEEND`, `EVENT_OBJECT_DESTROY`다. 전경 변화는 프로세스와 무관한 `EVENT_SYSTEM_FOREGROUND`로 받는다. 위치 변경은 16ms 단위로 합쳐 `SetWindowPos(SWP_NOACTIVATE)`로 옮긴다. 훅이 실패하면 250ms 폴링으로 대신한다.
- **최소화와 종료**: 한글이 최소화되면 팔레트를 숨기고, 복원되면 다시 보여 준다. 한글 창이 없어지면 연결을 끊고 팔레트를 마지막 위치에 "연결 끊김" 상태로 남긴다. 다른 한글 창을 쓰려면 [다시 연결]을 누른다(§2.3의 2단계부터 다시).
- **항상 위 정책**: 시스템 전체 항상 위로 두지 않는다. 전경 창이 대상 한글 창이거나 docpanel 자신일 때만 `HWND_TOPMOST`로 두고, 다른 앱이 전경이 되면 `HWND_NOTOPMOST`로 바꾼 뒤 한글 창 바로 위 Z 순서(`SetWindowPos(hwndInsertAfter=한글 창의 바로 위)`)에 둔다. 다른 앱을 가리지 않으면서 한글 위에는 보이게 하기 위해서다. 한글 창을 소유자(owner)로 지정하는 방식은 프로세스 사이에서 입력 큐가 묶여 한글이 멈출 때 앱도 함께 멈출 수 있어서 쓰지 않는다.
- **포커스**: 버튼을 누르면 docpanel이 활성화될 수 있다. 한글의 블록 선택은 포커스를 잃어도 유지된다(실기 확인 대상, **미확인**). 글머리, 표지, 변환 작업이 끝나면 한글 창을 다시 전경으로 가져온다(`SetForegroundWindow`. 우리가 전경이므로 허용된다). 작업 시트에 글자를 입력하는 동안에는 포커스를 가져오지 않는다.

## 4. 공문서 서식 규칙 (설정 데이터)

공사 서식 원본을 아직 받지 않았으므로 **임시 기본값**을 앱에 내장하고 JSON으로 바꿀 수 있게 한다. 실제 값은 사용자가 준 견본 HWP에서 문단·글자 모양을 읽어 정한다(OFC-QA 선행 항목, §9).

- 내장 기본값: `crates/andomi-docfmt/rules/default.v1.json`(`include_str!`)
- 사용자 덮어쓰기(선택): `%LOCALAPPDATA%\kr.or.auc.andomi.spike-s1s2\docs-rules.json`. 읽을 때 스키마를 검사하고, 틀리면 기본값으로 동작하며 팔레트 상태 줄에 "서식 파일 오류로 기본값 사용"을 보여 준다. 화면에서 편집하는 기능은 2차다.
- 단위는 pt(소수 1자리)이고 코어에서 HWPUNIT(×100)으로 바꾼다. 들여쓰기 값은 모두 **본문 왼쪽 기준 절대값**이다.

```json
{
  "schema": "andomi.docs-rules/1",
  "name": "임시 기본값(공사 서식 확인 전)",
  "body":  { "font": "휴먼명조", "size": 15, "lineSpacing": 160 },
  "levels": [
    { "id": "l1",   "symbol": "□", "font": "휴먼명조", "size": 15, "left": 0,  "hanging": 15, "prevSpacing": 6 },
    { "id": "l2",   "symbol": "○", "font": "휴먼명조", "size": 15, "left": 10, "hanging": 15, "prevSpacing": 3 },
    { "id": "l3",   "symbol": "−", "font": "휴먼명조", "size": 15, "left": 20, "hanging": 15, "prevSpacing": 0 },
    { "id": "l4",   "symbol": "·", "font": "휴먼명조", "size": 15, "left": 30, "hanging": 12, "prevSpacing": 0 },
    { "id": "note", "symbol": "*", "font": "중고딕",   "size": 13, "left": 20, "hanging": 10, "prevSpacing": 0 },
    { "id": "ref",  "symbol": "※", "font": "중고딕",   "size": 13, "left": 0,  "hanging": 15, "prevSpacing": 3 }
  ],
  "headings": {
    "title": { "font": "HY헤드라인M", "size": 22, "bold": true, "align": "center", "nextSpacing": 12 },
    "scheme": ["1.", "가.", "1)", "가)"],
    "styles": [
      { "font": "HY헤드라인M", "size": 16, "bold": true,  "left": 0 },
      { "font": "휴먼명조",    "size": 15, "bold": true,  "left": 0 },
      { "font": "휴먼명조",    "size": 15, "bold": false, "left": 10 },
      { "font": "휴먼명조",    "size": 15, "bold": false, "left": 20 }
    ]
  },
  "table": { "font": "휴먼명조", "size": 12, "headerBold": true, "widthType": "page" },
  "cover": {
    "titleSize": 28, "titleFont": "HY헤드라인M", "subtitleSize": 16, "dateSize": 16,
    "org": "안양도시공사", "orgSize": 18, "logo": { "use": true, "widthMm": 40 },
    "topMarginMm": 80, "breakAfter": "page"
  }
}
```

- 기호 뒤에는 공백 한 칸을 넣는다. `hanging`은 기호와 공백 폭(내어쓰기)이다. 둘째 줄이 기호 뒤 글자와 맞도록 한다.
- `−`(U+2212)와 `·`(U+00B7)는 기본값이다. 기관에서 하이픈 `-`이나 `ㆍ`(U+318D)를 쓰면 규칙 파일에서 바꾼다. 역변환은 규칙 파일의 기호 목록으로 판단하므로 바뀐 기호에도 동작한다.
- 글꼴이 PC에 없으면 한글이 대체 글꼴을 쓴다. 이 앱은 글꼴을 설치하지 않는다.
- **글머리 적용 규칙(1단계)**: 블록이 있으면 블록 안의 모든 문단에, 없으면 캐럿이 있는 문단에 적용한다. 각 문단 앞에 이미 규칙의 기호(+공백)가 있으면 지우고 새 기호로 바꾼다. 다시 누르면 단계를 바꿀 수 있고, `none`은 기호와 들여쓰기를 지운다. 빈 문단은 건너뛴다. 블록이 표 셀과 본문에 걸치는 등 리스트가 둘 이상이면 `unsupported_selection`이다. 표 셀 하나 안의 블록은 허용한다. 처리 후 원래 블록을 다시 선택한다. 한 번에 최대 500문단이다.

## 5. 마크다운 ↔ 공문서

### 5.1 방언 (andomi-md v1)

줄 단위로 해석한다. CommonMark와 비슷하지만 **아래에 적은 것만** 지원한다. 그 밖의 문법은 글자 그대로 본문이 된다. 입력은 UTF-8, 줄바꿈 `\n`(CRLF는 정규화), 최대 20,000자 / 400블록이다.

| 입력 | 의미 | 공문서 출력(기본 규칙) |
|---|---|---|
| `# 제목` | 문서 제목(한 번만, 맨 앞) | 가운데 정렬 큰 제목 |
| `## 텍스트` | 1수준 항목 | `1. 텍스트` (번호는 자동으로 1, 2, 3…) |
| `### 텍스트` | 2수준 | `가. 텍스트` (가, 나, 다… 하위 번호는 상위 항목마다 다시 시작) |
| `#### 텍스트` | 3수준 | `1) 텍스트` |
| `##### 텍스트` | 4수준 | `가) 텍스트` |
| `- 텍스트` | 글머리 1단계 | `□ 텍스트` |
| `  - 텍스트`(공백 2칸) | 2단계 | `○ 텍스트` |
| `    - 텍스트`(4칸) | 3단계 | `− 텍스트` |
| `      - 텍스트`(6칸) | 4단계 | `· 텍스트` |
| `* 텍스트`(줄 맨 앞, 들여쓰기는 위와 같음) | 주석 | `* 텍스트`(note 규칙) |
| `※ 텍스트` | 참고 | `※ 텍스트`(ref 규칙) |
| 빈 줄 | 블록 구분 | 문단을 만들지 않는다 |
| 그 밖의 줄 | 본문 문단 | body 규칙 |
| `\` 로 시작하는 줄 | 첫 `\`를 떼고 글자 그대로 본문 | 예: `\- 이건 목록 아님` |
| `**굵게**` | 줄 안 굵게 | 해당 글자만 Bold |
| 표 | 아래 참고 | 표 |
| ` ```조직도 ` 블록 | 아래 참고 | 조직도 표 |

- 번호 체계 `["1.","가.","1)","가)"]`는 규칙 파일의 `headings.scheme`에서 바꿀 수 있다(예: `Ⅰ.`, `1.`, `가.`, `1)`). 가나다 순서는 `가 나 다 라 마 바 사 아 자 차 카 타 파 하`이고 14개를 넘으면 `invalid_markdown`(`heading_overflow`)이다.
- 수준을 건너뛰면(`##` 다음 바로 `####`) 오류가 아니라 경고 `level_skip`을 보여 주고 그대로 쓴다. 글머리 들여쓰기가 2의 배수가 아니면 가까운 아래 단계로 맞추고 경고한다.
- 탭 문자는 공백 4칸으로 바꾼다. 제어 문자(탭과 줄바꿈 제외)는 거부한다(`invalid_markdown`, `control_char`).
- **표**: GFM 파이프 표다. 머리 행과 구분 행(`|---|:---:|`)이 반드시 있어야 한다. 열 수는 머리 행을 따르고 짧은 행은 빈 셀로 채우며 긴 행은 오류(`table_shape`)다. 셀 안의 `\|`는 글자 `|`다. 셀 안 줄바꿈, 셀 병합, 중첩 표는 1차에서 지원하지 않는다. 최대 30행 × 10열, 셀당 500자다. 정렬 표시(`:---:`)는 셀 문단 정렬에 반영한다. 머리 행은 굵게 처리한다.
- **조직도**: 펜스 블록의 정보 문자열이 정확히 `조직도`인 경우다. 안쪽 각 줄은 `- 이름` 또는 `- 이름 | 보조 문구`이고, 공백 2칸 들여쓰기로 부모·자식을 나타낸다. 최상위는 하나, 깊이 최대 4, 노드 최대 40개다. 1차는 **표로 그린다.** 수준마다 한 행을 두고, 각 노드는 자식들이 차지하는 열 폭만큼 셀을 합쳐 가운데에 배치한다. 셀 병합은 `TableCellBlock`과 병합 액션을 쓴다(액션 ID와 동작은 OFC-02에서 확인, **미확인**). 병합이 실패하면 수준별 목록 표(수준 열 + 이름 열)로 대신하고 경고한다. 도형 기반 조직도는 2차다.

~~~markdown
# 2027년 시설 안전점검 추진계획

## 추진 배경
- 노후 시설 증가에 따른 사전 점검 필요
  - 준공 20년 이상 시설 12개소
* 2026년 말 기준
※ 세부 일정은 붙임 참조

## 추진 내용
### 점검 대상
| 구분 | 시설 수 | 비고 |
|---|---:|---|
| 체육시설 | 7 | |
| 주차시설 | 5 | 지하 포함 |

```조직도
- 사장
  - 경영본부 | 총괄
  - 시설본부
```
~~~

### 5.2 파서 출력과 오류

`docs_md_check`는 문서를 건드리지 않고 파싱만 한다. 결과는 `{ok, issues:[{line, severity:'error'|'warning', code}], stats:{headings, bullets, tables, orgcharts, paragraphs}}`이다. 오류 코드는 `control_char`, `title_not_first`, `heading_overflow`, `table_shape`, `table_too_large`, `cell_too_long`, `orgchart_shape`, `orgchart_too_large`, `too_large`이고 경고 코드는 `level_skip`, `indent_rounded`, `empty_table_cell_row`다. 오류가 하나라도 있으면 적용 버튼을 비활성화한다. 오류 메시지에 입력 원문을 넣지 않고 줄 번호와 코드만 쓴다.

### 5.3 조판 모델

파서 결과(`Block`)를 규칙과 결합해 `Vec<DocOp>` 계획을 만든다. 이 계획만 드라이버에 넘긴다.

```rust
enum DocOp {
    Paragraph { runs: Vec<Run>, para: ParaFmt, char: CharFmt, role: Role }, // role: Title|Heading(n)|Bullet(id)|Body
    Table { cols: u16, align: Vec<Align>, rows: Vec<Vec<String>>, header: bool, role: Role }, // role: Table|OrgChart
    PageBreak, SectionBreak,
    Logo { width_mm: f32 },
    // 2차 확장 지점: Chart{..}, Map{..}, NamePlate{..}, Image{..}
}
```

- 마크다운 적용은 블록이 있으면 블록을 지우고 그 자리에, 없으면 캐럿 위치에 넣는다(`target: 'selection'|'cursor'`). 블록 대상이면 UI가 "선택한 내용을 바꿉니다"라고 확인을 받는다. 마크다운 원문 입력란은 docpanel 작업 시트에 있다. 한글 문서에 직접 적은 마크다운을 가져오려면 [선택 영역 가져오기]를 누른다. 이 버튼은 블록 텍스트를 `read_range`로 읽어 입력란에 채운다.
- 실행기는 넣기 전에 시작 위치를 `GetPos`로 기록하고, 끝나면 끝 위치를 기록한다. 이 범위로 변환 기록(§5.4)을 만든다.
- 실행 중 오류가 나면 거기서 멈추고 `hwp_failed`와 함께 "일부만 들어갔을 수 있어요. 한글에서 Ctrl+Z로 되돌려 주세요"를 안내한다. 이미 넣은 부분을 앱이 지우지는 않는다(지우는 동작 자체가 실패할 수 있다).

### 5.4 되돌리기를 무손실로 만드는 방법

**결정: 2단계 구조. 문서나 디스크에 원문을 따로 저장하지 않는다.**

1. **변환 기록(정확한 원문, 메모리)**: 적용할 때마다 `{recordId, docKey, 시작·끝 위치, fingerprint, sourceMarkdown}`을 앱 메모리에 둔다. `fingerprint`는 넣은 범위를 `read_range`로 다시 읽어 정규화한 텍스트와 표 구조의 SHA-256이다. 되돌리기 요청 시 대상 범위를 다시 읽는다. 대상은 블록이 있으면 블록, 없으면 같은 문서의 가장 최근 기록 범위다. 문서 키, 범위, 지문이 모두 같은 기록이 있으면 **저장해 둔 원문을 그대로** 돌려준다(공백, `*`·`-` 표기까지 바이트 단위로 같다). 기록은 docpanel 세션 동안만 유지하고, 문서마다 최근 20개, 원문 합계 1MB까지 보관한다. §3.1의 지우기 조건에서 함께 지운다.
2. **구조 역변환(정규형, 기록이 없을 때)**: 앱을 다시 시작했거나 직원이 내용을 고친 경우다. 대상 블록을 읽어 문단 앞머리의 **글자 그대로 들어간 기호와 번호**(`□ ○ − · * ※`, `1. 가. 1) 가)` 등 규칙 파일의 값)로 수준을 판단한다. 표는 셀 구조로 GFM 표를 만든다. 이렇게 만든 마크다운은 정규형이다(번호는 `##` 수준으로, 들여쓰기는 2칸, 기호 앞뒤 공백 정규화). 고친 내용도 그대로 반영된다. 조직도는 1차에서 일반 표로 돌아오고 "조직도는 표로 되돌렸어요"라는 경고가 붙는다. 굵게는 글자 모양을 읽지 않으므로 사라진다(경고 `bold_lost`).
   - 정규형 검사 범위는 본문, 항목, 글머리, 기본 정렬 표다. `parse → plan → (MockHwp 적용) → 역변환 → parse → plan`의 두 계획이 같아야 한다. 이 왕복 성질을 Linux에서 속성 기반 테스트로 검증한다. 일반 문단의 숫자를 항목 번호로 오인할 수 있고 제목 스타일과 열 정렬은 복원할 수 없어 추정본은 입력란에서만 검토한다.
- 결과는 `{markdown, exact:boolean, warnings}`다. [문서에 되돌리기]는 문서 키, 범위, 지문이 모두 일치하고 삭제 직전 다시 읽은 내용도 같은 경우에만 저장된 마크다운 원문을 본문 문단으로 넣는다. 기록이 없거나 일치하지 않으면 블록을 직접 선택했더라도 `revert_unavailable`을 반환하며 삭제와 삽입을 수행하지 않는다. [입력란으로만]을 누르면 문서는 그대로 두고 작업 시트 입력란에 채운다.
- 이 방식을 고른 이유
  - 한글이 공문서 기호를 글자 그대로 입력하는 관행을 따르므로 기호 자체가 구조 정보가 된다. 숨은 데이터가 없어도 문서만으로 대부분 복원할 수 있다.
  - 원문을 문서 안에 숨기는 방식(숨은 설명, 누름틀 메모, 문서 정보 사용자 속성)은 문서를 다른 기관에 보낼 때 고치기 전 원문이 함께 나갈 수 있다. 또 숨은 설명 액션(`Comment`)은 파라미터 셋이 없어 자동화로 내용을 넣을 수 있는지 **미확인**이고, 사용자 속성은 한글 2024 이상에서만 지원한다(ParameterSetTable.pdf SummaryInfo). 그래서 채택하지 않았다.
  - 디스크에 기록을 남기는 방식은 문서 내용을 앱 저장소에 보관하게 되고, 기존 암호화 저장소는 일정 잠금 암호에 묶여 있다. 그래서 채택하지 않았다.
- 한계: 앱을 다시 시작한 뒤 비정규형 입력(예: 들여쓰기 3칸)은 정규형으로 돌아온다. 이 경우 `exact:false`이며 UI에 "표기 방식이 조금 달라질 수 있어요"라고 표시한다.

## 6. 표지 (2단계)

- 작업 시트 입력은 제목(필수, 1~100자), 부제(선택, 100자), 날짜(기본 오늘, 서울 기준 `YYYY. M. D.` 표기), 기관명(규칙 파일 기본값 "안양도시공사"), 로고 포함 여부다.
- [표지 넣기]는 AI 없이 로컬에서 만든다. `MoveDocBegin`으로 이동한 뒤 위 여백만큼 빈 문단(문단 간격으로 처리), 제목, 부제, 날짜, 로고, 기관명을 넣고 `BreakPage`(규칙 `breakAfter: "section"`이면 `BreakSection`)를 넣는다. 원래 첫 문단의 모양을 물려받지 않도록 표지 문단마다 글자·문단 모양을 명시한다. 넣은 다음 캐럿을 본문 첫 위치로 옮긴다.
- 문서 첫 문단에 이미 같은 제목이 있으면 "표지가 이미 있는 것 같아요. 그래도 넣을까요?"를 확인한다(텍스트 비교만 한다).
- **AI변환**(선택 버튼): 입력한 **제목 한 줄만** 확인 대화상자를 거쳐 보내 공문서 제목 후보 3개와 부제 후보를 받는다. 직원이 하나를 고르면 입력란에 채운다. 이후 [표지 넣기]는 똑같이 로컬에서 동작한다. 전송 계약은 §7.2와 같다(양식 ID `cover-title`).
- **로고 자산**: 공사 공식 로고 파일은 아직 없다. 1차 빌드에는 로고를 넣지 않고, 사용자가 `%LOCALAPPDATA%\...\docs-logo.png`(PNG, 2MB 이하, 4096px 이하. 코어가 크기와 형식을 확인)를 두면 그 파일을 쓴다. 파일이 없으면 로고 체크박스를 비활성화하고 "로고 파일을 넣으면 쓸 수 있어요"를 보여 준다. `InsertPicture`에는 검증한 이 파일 경로만 넘긴다(§2.4 승인 창).

## 7. AI 양식 (4단계)

### 7.1 양식 형식

양식은 코어에 내장한다(`crates/andomi-docfmt/templates/*.json`, `include_str!`). UI가 프롬프트 본문을 바꿀 수 없다. 1차 양식은 `plan`(추진계획), `result`(결과보고), `cover-title`(표지 제목 다듬기, 표지 전용) 세 가지다.

```json
{
  "schema": "andomi.docs-template/1",
  "id": "plan",
  "title": "추진계획",
  "fields": [
    { "id": "subject",    "label": "사업명",        "kind": "line", "required": true,  "max": 100 },
    { "id": "background", "label": "추진 배경",     "kind": "text", "required": true,  "max": 1000 },
    { "id": "content",    "label": "주요 내용",     "kind": "text", "required": true,  "max": 2000 },
    { "id": "schedule",   "label": "추진 일정",     "kind": "text", "required": false, "max": 500 },
    { "id": "budget",     "label": "소요 예산",     "kind": "line", "required": false, "max": 200 }
  ],
  "prompt": "다음 내용으로 공공기관 '추진계획' 보고서 초안을 작성하세요.\n\n사업명: {{subject}}\n추진 배경: {{background}}\n주요 내용: {{content}}\n추진 일정: {{schedule|없음}}\n소요 예산: {{budget|없음}}\n\n{{>format}}",
  "sections": ["추진 배경", "추진 개요", "세부 추진 내용", "추진 일정", "소요 예산", "기대 효과", "행정 사항"]
}
```

- 치환 문법은 `{{필드}}`, `{{필드|빈값 대체}}`, `{{>format}}` 세 가지뿐이다. 조건문과 반복은 없다. `{{>format}}`은 공통 출력 지침으로 바뀐다. 공통 출력 지침은 §5.1 방언만 쓰고 머리말·맺음말 없이 마크다운만 답하며 개인정보를 지어내지 말라는 내용이고, 코어에 내장한다.
- 필드 값은 앞뒤 공백을 지우고, 제어 문자(줄바꿈과 탭 제외)는 거부한다. `{{`·`}}` 문자열은 그대로 둔다(한 번만 치환하므로 다시 해석되지 않는다).
- **선택 내용 포함**(체크박스, 기본 끔): 켜면 한글의 현재 블록 텍스트를 `read_range`로 읽어 "참고 자료:" 아래에 붙인다. 블록이 없으면 `no_selection`이다.
- 2차 확장 지점: 같은 형식의 양식 묶음을 공사 서식 패키지로 추가한다(`templates/` 디렉터리 단위, 스키마 버전 유지). 명패·참석명단은 표 출력 양식으로 추가한다.

### 7.2 전송 확인 대화상자 계약

1. UI가 `docs_ai_preview({templateId, fields, includeSelection})`를 호출한다. 코어는 양식을 렌더링하고, 선택 내용을 읽어 붙이고, 길이(최대 6,000자)를 검사한다. 그리고 **최종 메시지 문자열을 코어 메모리에 보관**한 뒤 `{previewId, message, chars, limit, destination, includesSelection, expiresInSec:120}`을 돌려준다. `previewId`는 무작위 UUID이며 한 번만 쓸 수 있다.
2. UI는 모달 대화상자에 다음을 보여 준다.
   - 제목 "EXAONE에 보낼 내용 확인"
   - 받는 곳 `api.exaone.ai · k-exaone (LG AI연구원)`
   - `message` 전체(읽기 전용, 스크롤. 텍스트로만 표시하고 HTML로 해석하지 않는다)와 글자 수
   - 선택 내용이 들어 있으면 강조 문구 "한글 문서에서 선택한 내용이 포함돼 있어요"
   - 안내 "개인정보·비공개 정보가 있으면 보내지 마세요. 응답은 문서에 넣기 전에 다시 확인할 수 있어요."
   - [취소](기본 포커스, Esc)와 [보내기]
3. [보내기]를 누르면 `docs_ai_send({previewId, confirmed:true})`를 호출한다. 코어는 보관해 둔 문자열만 보낸다. UI가 보낸 내용으로 메시지를 바꿀 수 없다. 미리보기 이후 한글 선택이나 입력이 바뀌어도 미리보기 그대로 보낸다. 바꾸려면 다시 미리 본다. 만료, 재사용, 알 수 없는 ID는 `preview_expired`다. `confirmed`가 `true`가 아니면 `cancelled`다.
4. 취소하거나 창을 닫으면 `docs_ai_cancel()`이 미리보기를 버린다. 전송 중 취소는 세대 번호로 응답을 버린다(이미 나간 요청을 되돌릴 수는 없다).
5. 응답은 `{markdown, check}`이다. 바로 문서에 넣지 않고 작업 시트의 마크다운 입력란에 채운다. 직원이 검토하고 고친 뒤 [적용]을 누르면 §5 경로로 들어간다. 응답 앞뒤의 코드 펜스(```` ```markdown ````)는 벗긴다.

### 7.3 기존 EXAONE 경로 재사용

- 키는 기존 `AiState`의 키(메모리 캐시, 비어 있으면 자격 증명 관리자에서 읽음)를 그대로 쓴다. 키가 없으면 `invalid_key`를 돌려주고 "말풍선 > 설정에서 키를 등록해 주세요"를 안내한다. docpanel에는 키 입력 화면이 없다.
- `trial_ai.rs`의 전송 함수(`begin/probe/finish`, 주소 고정, 리디렉션·재시도 금지, 시간 제한, 응답 크기 제한, 키 포함 응답 거부)를 재사용한다. 호출 창 검사와 한도만 매개변수로 분리한다. 기존 `exaone_chat`은 2,000자 / `max_tokens` 2048을 유지한다. 문서용은 메시지 6,000자, `max_tokens` 4096, 응답 128KB, 시간 제한 90초다. 동시에 하나만 보낸다(`busy`). 대화창과 같은 `busy` 플래그를 공유한다.
- 단일 사용자 메시지만 보낸다. 시스템 메시지, 도구, 첨부, 대화 기록은 보내지 않는다. 파일 경로와 문서 이름은 메시지에 넣지 않는다.
- **로그와 저장 금지**: 메시지, 필드 값, 선택 내용, 응답, 마크다운, 문서 제목·경로는 로그, 이벤트, 오류 문자열, 웹 저장소, 클립보드에 남기지 않는다. 로그에는 `docs ai sent chars=1234 ok` 같은 동작과 크기만 남긴다. 기존 `logger.rs` 규칙을 따른다.

## 8. IPC

모든 명령은 호출 창의 **라벨과 로컬 페이지 경로**를 함께 검사한다(달력과 같은 `page()` 검사). `docpanel`은 `/docpanel.html`이다. 실패하면 `locked`다. docpanel에는 파일 선택, 범용 파일 접근, 키 관리, 셸 권한을 주지 않는다. capability는 `capabilities/docpanel.json`에 이벤트 구독(`core:event:allow-listen/unlisten`)만 둔다.

| 호출 창 | 명령 | 인자 | 결과 | 주요 오류 |
|---|---|---|---|---|
| trial | `docs_show()` | - | 단일 docpanel 창을 열거나 앞으로 가져온 뒤 `ok` | `locked` |
| docpanel | `docs_status()` | - | `Status`(아래) | - |
| docpanel | `docs_reconnect()` | - | 다시 연결한 뒤 `Status` | `hwp_not_installed`, `hwp_not_running` |
| docpanel | `docs_layout({mode})` | `'compact'\|'expanded'` | `{side:'left'\|'right'\|'inside'}`. 코어가 크기와 위치를 적용한다 | - |
| docpanel | `docs_rules()` | - | `{name, levels:[{id,symbol,font,size}], source:'default'\|'user', warning?}` | - |
| docpanel | `docs_bullet({level})` | `'l1'..'l4'\|'note'\|'ref'\|'none'` | `{paragraphs:number}` | `hwp_*`, `unsupported_selection`, `too_large` |
| docpanel | `docs_cover({title, subtitle?, date, org?, logo})` | 문자열, `date`는 `YYYY-MM-DD`, `logo` bool | `{logo:'inserted'\|'skipped'\|'denied'}` | `invalid_input`, `hwp_*` |
| docpanel | `docs_md_check({markdown})` | 문자열 | `{ok, issues, stats}` | `too_large` |
| docpanel | `docs_md_import()` | - | `{markdown}`(현재 블록 텍스트) | `no_selection`, `hwp_*` |
| docpanel | `docs_md_apply({markdown, target})` | `target: 'cursor'\|'selection'` | `{recordId, paragraphs, tables}` | `invalid_markdown`, `no_selection`, `hwp_*` |
| docpanel | `docs_md_revert({write})` | `write`: 문서에 되돌릴지 | `{markdown, exact, warnings}` | `revert_unavailable`, `hwp_*` |
| docpanel | `docs_templates()` | - | `[{id, title, fields:[{id,label,kind,required,max}]}]` | - |
| docpanel | `docs_ai_preview({templateId, fields, includeSelection})` | | `{previewId, message, chars, limit, destination, includesSelection, expiresInSec}` | `invalid_input`, `too_large`, `no_selection`, `invalid_key` |
| docpanel | `docs_ai_send({previewId, confirmed})` | | `{markdown, check}`(`cover-title`이면 `{candidates:[...]}`) | `cancelled`, `preview_expired`, `busy`, `invalid_key`, `authentication`, `rate_limit`, `connection`, `invalid_response` |
| docpanel | `docs_ai_cancel()` | - | `ok` | - |
| docpanel | `docs_close()` | - | docpanel만 닫는다 | - |

`Status`:

```ts
type Status = {
  hwp: 'not_installed' | 'not_running' | 'connected' | 'busy' | 'readonly';
  version?: string;                       // Version 속성에서 얻은 "12.0" 형식. 문서 이름·경로는 넣지 않는다
  securityModule: 'registered' | 'absent';
  mode: 'compact' | 'expanded';
  ai: 'none' | 'saved';                   // 키 저장 여부만
  rules: 'default' | 'user' | 'user_invalid';
};
```

이벤트(본문에 문서 내용 없음):

| 이벤트 | 대상 | 본문 |
|---|---|---|
| `docs://status` | docpanel | `Status`. 연결, 최소화 복원, 모달 상태가 바뀔 때 |
| `docs://layout` | docpanel | `{side}`. 도킹 위치가 바뀔 때 |
| `docs://cleared` | docpanel | 없음. §3.1의 지우기가 일어났을 때 입력란·미리보기·응답을 비운다 |

오류 코드(문자열). UI는 모르는 코드를 일반 안내로 처리한다. 오류에 문서 내용, 경로, HRESULT 원문을 넣지 않는다(HRESULT는 16진수로만 로그에 남긴다).

| 코드 | 의미 | 안내 문구(요지) |
|---|---|---|
| `hwp_not_installed` | 한글 ProgID 없음 | 이 PC에 한글이 있어야 해요 |
| `hwp_not_running` | 연결할 한글 창·문서 없음, 연결 끊김 | 한글에서 문서를 연 뒤 [다시 연결] |
| `hwp_busy` | 한글에 대화상자가 열려 있거나 다른 작업이 진행 중 | 한글 창의 대화상자를 닫고 다시 눌러 주세요 |
| `hwp_readonly` | 읽기 전용, 배포용 문서 | 편집할 수 없는 문서예요 |
| `hwp_unresponsive` | 시간 초과 | 한글이 응답하지 않아요. 결과를 확인해 주세요 |
| `hwp_failed` | 액션 실패(HRESULT, Execute false) | 일부만 바뀌었을 수 있어요. Ctrl+Z |
| `security_denied` | 파일 접근 승인 거부·시간 초과(로고) | 로고 없이 넣었어요 |
| `no_selection` | 블록이 필요한 동작에 블록 없음 | 한글에서 범위를 먼저 선택해 주세요 |
| `unsupported_selection` | 리스트가 여럿이거나 개체 선택 상태 | 본문이나 셀 하나 안에서만 선택해 주세요 |
| `too_large` | 문단·글자·표 상한 초과 | 나눠서 해 주세요 |
| `invalid_markdown` | 파서 오류 | 줄 번호와 코드를 표시 |
| `revert_unavailable` | 대상 범위가 없거나 문서에 쓸 원문 기록이 일치하지 않음 | 범위를 선택한 뒤 [입력란으로만]에서 결과를 확인해 주세요 |
| `preview_expired` | 미리보기 만료, 재사용 | 다시 확인해 주세요 |
| `invalid_input`, `cancelled`, `busy`, `locked`, `invalid_key`, `authentication`, `rate_limit`, `connection`, `invalid_response` | 기존 시험판 코드와 같은 뜻 | 기존 문구 |

## 9. 테스트 전략

개발은 Linux에서 하고 실제 한글 확인은 사용자 Windows PC에서 한다. 한글이 필요한 부분을 최소로 줄이고 나머지는 자동으로 검사한다.

### 9.1 Linux 단위 테스트 (`cargo test -p andomi-docfmt`, 기존 ubuntu CI)

- 규칙 JSON: 기본값 스키마 검사, 잘못된 사용자 파일이면 기본값으로 대체, pt→HWPUNIT 변환.
- 마크다운 파서: §5.1 표의 각 행, 오류·경고 코드, 경계값(20,000자, 30×10 표, 조직도 40노드, 가나다 14개), CRLF·탭·제어 문자, `\` 이스케이프, `\|`.
- 조판: 골든 `DocOp` 계획(JSON 스냅샷) 10종 이상. 번호 재시작, 글머리 단계별 들여쓰기와 크기.
- `MockHwp` 실행: 글머리 적용의 멱등성(같은 단계를 두 번 눌러도 기호가 하나), 단계 변경, `none`, 빈 문단 건너뛰기, 다중 리스트 거부, 표지가 문서 맨 앞에 들어가고 원래 첫 문단이 바뀌지 않음.
- 역변환: 정규형 왕복 속성 테스트(`proptest`, 무작위 정규형 문서 1,000개), 변환 기록 지문 일치·불일치, 미기록 번호 문단을 선택했을 때 쓰기 차단과 삭제 미호출, 기록 상한(20개, 1MB) 퇴출.
- AI 양식: 치환, 빈값 대체, 필수 필드 누락, 6,000자 경계, 선택 내용 포함 여부, `{{` 재해석 없음, 미리보기 ID 1회 사용과 만료, 응답 코드 펜스 제거. 전송은 기존처럼 모의 전송기만 쓴다.
- 도킹 `dock::place`: 오른쪽, 왼쪽, 안쪽, 최대화, 음수 좌표 모니터, 배율 100/125/150/200%, 작업 영역 자르기.
- docpanel UI: 브라우저에서 `window.__TAURI__` 스텁으로 `docpanel.html`을 열어 상태별 화면(한글 없음, 연결됨, 바쁨, 키 없음), 확인 대화상자의 기본 포커스와 Esc, 텍스트로만 표시하는지(HTML 형태 응답)를 확인한다(webapp-testing, 선택).

### 9.2 Windows CI (`windows-build.yml`, 한글 없음)

- 기존 `cargo test -p andomi-spike-s1s2 --release`에 `cfg(windows)` 테스트를 더한다.
  - 늦은 바인딩 도우미(`dispatch::call/get/put`, VARIANT 변환)를 Windows 기본 COM 객체 `Scripting.Dictionary`로 시험한다(Add, Item, Count, 한글 문자열, 정수, bool, 오류 HRESULT).
  - STA 스레드 시작·종료, 시간 제한, 작업 중 두 번째 요청 `hwp_busy`(가짜 드라이버를 STA 스레드에서 실행).
  - 한글 없는 러너에서 `status()`는 `hwp_not_installed`, ROT 열거는 빈 결과이고 패닉하지 않는다.
- 설치 스모크는 기존대로 유지한다. docpanel 창 자동 열기 검사는 1차에서 필수로 두지 않는다(러너에 한글이 없어 연결 상태만 확인 가능).
- 한글 동작 자체는 CI로 검증할 수 없다. 결과 보고에서 "CI 통과"와 "실기 확인"을 구분한다.

### 9.3 사용자 실기 점검표 (비개발자용 개요, 상세는 OFC-QA가 `test-checklist.md`에 추가)

준비: 한글 버전 기록(도움말 > 정보), 가상 내용만 쓴 연습 문서 2개, (선택) 로고 PNG. 실제 공문서와 개인정보는 쓰지 않는다.

1. 한글을 끈 상태에서 말풍선 > 공문서 도우미를 연다 → "한글에서 문서를 열어 주세요"가 뜨고 버튼이 회색인가.
2. 한글로 연습 문서를 열고 [다시 연결] → 팔레트가 한글 창 오른쪽에 붙는가. 한글 창을 옮기기, 크기 바꾸기, 최대화, 최소화, 다른 모니터로 옮기기에서 따라오는가. 다른 앱을 앞에 띄우면 팔레트가 그 앱을 가리지 않는가.
3. 세 줄을 선택하고 □, ○, − 를 차례로 눌러 기호, 들여쓰기, 글자 크기가 바뀌는가. 같은 버튼을 두 번 눌러도 기호가 하나인가. 둘째 줄 들여쓰기가 기호 뒤 글자에 맞는가(값이 두 배로 들어가지 않는가). 한글의 [문단 모양] 대화상자에서 왼쪽 여백과 내어쓰기 값을 사진으로 남긴다.
4. 한글에 대화상자(예: 글자 모양)를 띄운 채 버튼을 누르면 "대화상자를 닫아 주세요"가 뜨고 문서가 바뀌지 않는가.
5. 표지: 제목을 넣고 [표지 넣기] → 첫 쪽에 표지가 생기고 본문이 다음 쪽부터 시작하는가. 로고를 켰을 때 한글의 접근 허용 창이 뜨는지, 허용과 거부 각각의 결과를 기록한다.
6. 마크다운 예시(§5.1)를 붙여 넣고 [검사] → [적용] → 번호, 기호, 표, 조직도가 맞는가. [되돌리기] → 원래 글이 똑같이 돌아오는가. 앱을 다시 시작한 뒤 표를 한 칸 고치고 블록을 선택한다. [문서에 되돌리기]가 차단되고 원문이 유지되는가. [입력란으로만]에서 고친 내용이 반영된 마크다운이 나오는가.
7. Ctrl+Z를 몇 번 눌러야 적용 전으로 돌아가는지 기록한다.
8. AI 양식(키 등록 후): 추진계획 필드를 가상 내용으로 채우고 [미리 보기] → 확인 창에 보낼 글 전체와 받는 곳이 보이는가. [취소]하면 아무것도 보내지 않는가. [보내기] → 응답이 입력란에 들어오고 문서는 그대로인가. [적용]으로 문서가 만들어지는가. 선택 내용 포함을 켰을 때 강조 문구가 보이는가.
9. 5분 동안 입력하지 않거나 말풍선에서 잠그면 AI 응답과 입력란이 비워지는가. 팔레트는 남아 있는가.
10. 한글을 닫으면 팔레트가 "연결 끊김"으로 바뀌고 앱이 멈추지 않는가.

## 10. 사용자 확인이 필요한 항목 (기본값으로 진행)

| 항목 | 기본값 | 필요 시점 |
|---|---|---|
| 공사 서식 견본 HWP(□○− 단계별 글꼴, 크기, 여백, 번호 체계) | §4 임시 기본값 | OFC-QA 실기 전. 받으면 규칙 JSON만 바꾼다 |
| 공사 로고 파일과 사용 승인 | 로고 없이 배포, 사용자가 파일을 두면 사용 | 표지 실기 전 |
| 사용자 PC의 한글 버전 | 실기 PC 버전을 지원 하한으로 기록 | OFC-02 스모크 |

## 11. 위험

| ID | 위험 | 영향 | 대응 |
|---|---|---|---|
| OR1 | 실행 중 한글 연결 방식(ROT 이름)이 버전마다 다르거나 등록되지 않음(**미확인**) | 기능 전체 | OFC-02의 첫 실기 스모크로 가장 먼저 확인한다. 실패하면 대안: 한글을 `CoCreateInstance`로 띄우고 직원 문서를 그 인스턴스에서 열게 하는 방식(파일 열기에 승인 창 필요). 사용자 결정이 필요해진다 |
| OR2 | 문단 여백 단위·부호(**미확인**) | 글머리 품질 | 실기 3번 항목으로 보정 계수를 규칙 엔진에 둔다 |
| OR3 | HwpAutomation 라이선스: 공식 페이지는 "개인 비상업 무료, 상업적 이용(판매되는 솔루션·애플리케이션)은 한컴 승인과 별도 라이선스 필요"라고 적고 있다. 공사 내부 무료 배포가 여기에 해당하는지 **미확인** | 직원 배포 | 시험판은 개인 PC 시험으로 한정한다. 직원 배포 전에 사용자가 한컴에 확인한다(architecture.md §14 보안 모듈 재배포 확인과 함께) |
| OR4 | COM 호출이 한글 모달 상태에서 막힘 | 앱 응답성 | STA 분리, `IsWindowEnabled` 사전 검사, 시간 제한 |
| OR5 | 자동화 동작의 Ctrl+Z 단위(**미확인**) | 되돌리기 편의 | 안내, 마크다운 자체 되돌리기 |
| OR6 | 포커스 이동 시 한글 블록 유지(**미확인**) | 글머리 | 실패하면 팔레트를 비활성 창(`WS_EX_NOACTIVATE`)으로 바꾸고 입력은 작업 시트에서만 받는다 |
| OR7 | AI 응답이 방언을 벗어남 | 변환 품질 | 응답을 바로 넣지 않고 검사·편집 후 적용 |
| OR8 | 문서 내용 외부 전송 | 보안 | 매번 확인, 코어 보관 문자열만 전송, 로그 금지, 직원 배포는 Phase 6 조건 |

## 12. 2차 확장 지점 (상세 설계 없음)

- `DocOp`에 `Chart`, `Map`, `NamePlate`, `Image` 변형을 추가한다. 실행기는 모르는 변형을 `unsupported`로 거절한다.
- 팔레트 버튼 목록을 규칙 파일처럼 `palette` 배열로 정의한다. 1차는 고정 목록을 쓰고, 2차에서 공사 서식 패키지가 버튼을 추가한다.
- 양식 디렉터리(`templates/`)와 규칙 파일을 묶은 "서식 패키지"(`andomi.docs-pack/1`)로 공사 전용 서식을 배포한다.
- 명패·참석명단은 표 출력 양식과 `NamePlate` 연산으로, 안양시 지도는 로컬 이미지 자산과 `Image` 연산으로 만든다(파일 접근이므로 §2.4 승인 창 정책을 따른다).
