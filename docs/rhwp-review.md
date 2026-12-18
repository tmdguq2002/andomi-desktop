# rhwp 도입 검토 (2026-12-19)

대상은 [edwardkim/rhwp](https://github.com/edwardkim/rhwp)와 이를 fork해 쓰는 참고 사례 [nagmint12/hwpxcowork](https://github.com/nagmint12/hwpxcowork)다. `gh api`로 README, `Cargo.toml`, LICENSE, NOTICE, 디렉터리 목록, 릴리스 목록만 확인했다. 클론, 빌드, 실행은 하지 않았다. 확인하지 못한 내용은 **미확인**으로 적는다. 코드 변경은 없다.

## 1. 요약

| 항목 | 결론 |
|---|---|
| 라이선스 | rhwp는 MIT(Copyright 2025-2026 Edward Kim)라 안도미 배포에 걸림돌이 없다. 의존성 라이선스 전수 확인과 `cargo deny check` 통과 여부는 **미확인**이다. hwpxcowork는 Apache-2.0이다. 코드를 가져오면 NOTICE 표기 의무가 생기므로 참고만 한다. |
| 읽기 | HWP 5.0(OLE2)와 HWPX, 일부 HML을 파싱한다. 문단·표·글상자·그림·수식·차트·머리말/꼬리말·각주를 읽는다(README). |
| 쓰기(저장) | HWP 편집 저장, HWPX/HML 의미 보존 저장, HWPX→HWP 변환을 지원한다. `serialize_hwpx_with_report`가 손실 보고서(`ContentLossReport`)를 준다. 보고서가 비어도 무손실을 보장하지는 않는다(README_PACKAGE). |
| 공문서 서식 재현 | 문단 번호·글머리, 들여쓰기, 표(병합·테두리)는 렌더링과 IR 수준에서 지원한다. 안도미 규칙(□/○/−/· 단계, 내어쓰기, 표지)을 rhwp API로 **새로 만드는** 경로는 **미확인**이다. 공개 예제는 `insert_text_native`와 hwpctl 호환 30개 액션(TableCreate, CharShape, ParagraphShape 등)까지만 보여 준다. |
| 붙이는 방법 | Rust crate 직접 사용(`rhwp = "0.9.2"`, `default-features = false`)이 맞다. wasm(`@rhwp/core`)은 Tauri WebView 안에서 돌릴 수 있지만 IPC와 파일 경로가 늘어 이득이 없다. |
| hwp_com.rs 대체 | **실행 중인 한글 창을 편집하는 기능은 대체할 수 없다.** rhwp는 파일 엔진이고, hwp_com.rs는 사용자가 열어 둔 한글 문서의 선택 영역·커서·실행 취소를 COM으로 조작한다. 파일 단위 작업(새 문서 생성, 저장된 파일 읽기·검사, 한글이 없는 PC에서 미리보기)은 병행할 수 있다. |
| 크기·성능 | 의존성이 매우 크다(아래 §5). 릴리스 CLI 압축본만 약 30MB다. 안도미 설치본 증가량과 빌드 시간은 **미확인**이다. |
| 권고 | **보류**. 꼭 필요하면 "새 문서(HWPX) 생성만" 별도 시험 crate로 먼저 검증한다. 전면 교체는 권하지 않는다. |

## 2. 라이선스

- rhwp: `LICENSE` 파일은 MIT License(Copyright (c) 2025-2026 Edward Kim)다. `Cargo.toml`의 `license = "MIT"`와 일치한다.
- rhwp가 직접 고친 vendor crate는 `rhwp-pdf-import-backend`, `rhwp-svg2pdf`, `rhwp-zune-jpeg`, `rhwp-jpeg-encoder`, `rhwp-codec-resource`, `rhwp-hayro-*`, `rhwp-qcms`다. 각각 고유 라이선스를 따르며 개별 확인은 **미확인**이다. `THIRD_PARTY_LICENSES.md`(약 35KB)가 있다.
- 주요 직접 의존성은 `cfb`, `flate2`, `zip` 9, `quick-xml`, `roxmltree`, `image`, `resvg`/`usvg`, `rustybuzz`, `ttf-parser`, `chrono`, `serde`, 암호(`aes`, `argon2`, `chacha20poly1305`, `ml-kem`, `ml-dsa`, `ed25519-dalek` 등), `ureq`(non-wasm)이다. 대부분 MIT/Apache-2.0 계열로 알려져 있으나 이 저장소의 `deny.toml` 기준 통과 여부는 **미확인**이다.
- `THIRD_PARTY.md`에 개발 도구 `eslint-plugin-sonarjs`의 라이선스 표기 불일치(LGPL-3.0 대 SONAR Source-Available)가 적혀 있다. 제품 런타임에는 들어가지 않는다고 적혀 있고, 안도미가 crate만 쓰면 해당이 없다.
- hwpxcowork: Apache-2.0(Copyright 2026 nagmint12)이다. `vendor/rhwp`는 rhwp v0.9.0(커밋 `c9095c5f67`)에 한글 2022 동작 맞춤 수정(`// [hwpx-cowork]` 표시)을 3-way 병합한 fork다. 코드를 가져오면 LICENSE·NOTICE 동봉, 수정 표시, 원작자 표기가 필요하다.

## 3. 지원 범위

**읽기**: HWP 5.0, HWPX, HML(HWPML 2.9/2.91 검증 구조만)을 읽는다. `parse_document(bytes)`가 형식을 감지해 공통 IR(`sections → paragraphs`)을 돌려준다. 암호 문서는 `parse_document_with_password`를 쓴다. 표는 `extract_tables`로 뽑는다.

**쓰기**: `serialize_hwp`/`serialize_document`는 HWP를, `serialize_hwpx`는 HWPX를 출력한다. 입력 형식을 자동으로 유지하지 않는다. 그림이나 외부 리소스 같은 미지원 요소는 경고하고 손실 저장을 막는다(HML 기준). 실제 한글에서 저장본을 다시 열었을 때의 서식 보존률은 **미확인**이다.

**편집**: `DocumentService::open_bytes(...).into_core()`로 `DocumentCore`를 얻는다. `insert_text_native(section, para, offset, text)` 같은 Native 편집 API가 있다. 웹 에디터에는 hwpctl 호환 30개 액션과 Field API가 있다. Rust에서 문단 모양(왼쪽 여백·내어쓰기)이나 글머리 문자를 직접 지정하는 공개 API의 범위는 **미확인**이다.

**0.9.x 호환 약속**: parser IR, `DocumentService`/`DocumentCore` 공개 Native 조회·편집, serializer의 HWP/HWPX 저장과 `*_with_report`, 표준 오류 연동이다. renderer/layout 내부와 wasm facade는 약속 밖이다.

## 4. 공문서 서식 재현 가능성

| 서식 | rhwp로 가능한가 | 근거와 남은 확인 |
|---|---|---|
| 글머리(□ ○ − ·) | 읽기·렌더링은 된다("Paragraph numbering/bullets"). 문자로 넣으면 쓰기도 될 것으로 본다. | 한글의 글머리표 속성(ParaShape의 numbering/bullet ID)으로 넣을 수 있는지는 **미확인**이다. 지금 안도미는 문자 기호와 문단 모양으로 처리하므로 같은 방식이면 IR 편집으로 가능할 가능성이 높다. |
| 들여쓰기·내어쓰기 | 렌더링은 지원한다("indentation"). | IR의 ParaShape를 새로 만들거나 바꾸는 공개 API는 **미확인**이다. hwpctl 호환 `ParagraphShape` 액션은 웹 에디터 계층이다. |
| 표 | 읽기·렌더링·편집(웹 에디터 TableCreate, 행/열 삽입)을 지원한다. | Rust Native에서 표를 새로 만드는 API는 **미확인**이다. |
| 표지(제목·부제·날짜·기관명·로고) | 텍스트는 가능할 것으로 본다. 그림 삽입은 **미확인**이다. | 손실 보고서가 그림·리소스를 경고하는 구조라 로고 삽입 저장이 막힐 수 있다. |
| 기존 문서 일부 교체(선택 영역) | 파일을 다시 써야 한다. 열린 한글 창의 선택 영역에는 접근할 수 없다. | 사용자가 한글에서 편집 중인 문서와 충돌한다. |

## 5. 안도미(Rust/Tauri)에 붙이는 방법

1. **crate 직접(권장안)**: `spikes/s1s2/src-tauri`나 별도 crate에 `rhwp = { version = "0.9.2", default-features = false }`를 추가한다. 다음 조건을 먼저 풀어야 한다.
   - 최소 Rust 버전이 **1.93.1**이다(`rust-version`, `rust-toolchain.toml`). 이 저장소의 `rust-version = "1.85"`를 올려야 한다. 로컬 rustc는 1.100.1이라 빌드 자체는 가능할 것으로 보이나 CI 툴체인 확인이 필요하다.
   - `default-features = false`여도 renderer와 PDF 출력 의존성(`svg2pdf`, `usvg`, `pdf-writer`, `read-fonts`, `skera`, `ureq`, `wuff`)이 남는다. README_PACKAGE가 "parser-only 빌드가 아니다"라고 밝힌다. `ureq`(HTTP 클라이언트)가 포함되므로 안도미의 "외부 연결은 EXAONE 고정 주소만" 원칙을 지키는지 코드 경로 감사가 필요하다(**미확인**).
   - 공식 검증 대상은 Linux x86_64와 wasm32이다. Windows(`x86_64-pc-windows-msvc`) crate 소비는 검증 범위 밖이라고 적혀 있다. 단, Windows CLI 릴리스(약 30MB zip)는 있다.
   - `Cargo.lock`, `cargo deny check`, 오프라인 빌드(`--offline --locked`)에 새 crate 수십~수백 개가 들어온다. 정확한 수는 **미확인**이다.
2. **wasm(`@rhwp/core`)**: WebView2에서 돌릴 수 있다. 하지만 문서 바이트를 JS로 넘겨야 하고 CSP(`script-src 'self'`)에 wasm 실행 허용(`'wasm-unsafe-eval'`)을 추가해야 한다. 키·파일 접근을 Rust 코어에 두는 현재 경계와 맞지 않아 권하지 않는다.
3. **CLI 동봉**: 릴리스 바이너리(약 30MB)를 sidecar로 두고 `rhwp export-text --json` 같은 명령을 호출한다. 통합은 가장 쉽지만 설치본이 커지고 프로세스 실행 정책(백신·앱 제어) 위험이 있다.

## 6. hwp_com.rs와의 관계

`hwp_com.rs`는 사용자가 이미 열어 둔 한글(HwpFrame) 창을 Running Object Table에서 찾아 STA 스레드에서 IDispatch로 조작한다. 현재 문서의 상태, 선택 영역, 문단 텍스트를 읽고, 액션(`run`, `execute`)·텍스트 삽입·표지 삽입·로고 삽입을 수행한다. 한글의 실행 취소 기록 안에서 일하고, 사용자가 보는 화면에 바로 반영된다.

| 기능 | rhwp로 대체 | 비고 |
|---|---|---|
| 열린 문서의 선택 영역에 글머리·서식 적용 | 불가 | rhwp는 열린 한글 프로세스에 접근하지 않는다. |
| 마크다운을 커서 위치에 넣기, 되돌리기 | 불가 | 위와 같다. |
| 표지를 현재 문서 앞에 넣기 | 불가(파일 재작성만 가능) | 저장되지 않은 편집과 충돌한다. |
| 마크다운 → 새 HWPX 문서 만들기 | 병행 가능 | 한글이 없는 PC에서도 결과 파일을 만들 수 있다. 서식 재현은 §4의 미확인 항목에 달려 있다. |
| 저장된 HWP/HWPX 읽기·검사·텍스트 추출 | 병행 가능 | AI 양식에 "파일에서 가져오기"를 붙일 수 있다. |
| 한글이 없는 PC에서 미리보기(SVG/PDF) | 병행 가능 | renderer 의존성이 크다. |

전면 교체하면 "한글에서 보고 있는 문서에 바로 적용"이라는 공문서 도우미의 핵심 동작이 사라진다. 대체가 아니라 **파일 단위 보조 경로**로만 의미가 있다.

## 7. 크기·성능

- 저장소 크기는 GitHub 기준 약 12GB(`size` 12,034,516KB)다. 테스트 자료와 글꼴이 많다. crate 패키지는 `include` 목록으로 줄였지만 글꼴·메트릭 자료(`assets/fonts`, `data/font-metrics`)를 포함한다. 패키지 크기는 **미확인**이다.
- 릴리스 CLI: Windows x86_64 zip 약 30.9MB, Linux x86_64 tar.gz 약 31.1MB(v0.9.2).
- `DocumentCore`를 열면 스타일 해소, 줄 구성, 페이지 계산을 수행한다(README_PACKAGE). 단순 읽기는 parser IR 경로가 가볍다. 실제 공문서 크기(수십 쪽)에서의 시간·메모리는 **미확인**이다.
- 안도미 설치본(현재 NSIS)의 증가량과 저사양 PC 빌드·실행 시간은 **미확인**이다.

## 8. 위험

1. **변화 속도**: v0.9.0(2026-11-08), v0.9.1(11-18), v0.9.2(12-06)로 한 달에 1~2번 릴리스한다. CHANGELOG가 약 100KB다. 0.9.x 안에서도 렌더/레이아웃 내부는 호환을 약속하지 않는다.
2. **MSRV 상승**: 1.85에서 1.93.1로 올려야 한다. 다른 crate와 CI 이미지에도 영향을 준다.
3. **의존성 표면**: 암호, PDF, 이미지, 글꼴 처리, HTTP(`ureq`)가 함께 들어온다. 공급망 검토와 `cargo deny` 예외 관리 비용이 크다.
4. **Windows crate 소비 미검증**: 공식 검증 대상은 Linux와 wasm이다.
5. **서식 충실도**: 저장 결과를 한글에서 열었을 때의 차이는 rhwp 자체가 손실 보고서로 관리하는 영역이다. 공문서 규정 서식을 보장하려면 별도 검증 자료가 필요하다. hwpxcowork가 한글 2022 동작 맞춤 fork를 따로 유지하는 것이 그 비용을 보여 준다.
6. **fork 유지 부담**: hwpxcowork처럼 수정이 필요하면 upstream 병합 문서(`docs/RHWP_0.9.0_UPGRADE_*.md`)를 쓸 만큼 작업이 커진다.

## 9. 권고안과 작업량

| 안 | 내용 | 예상 작업량 | 판단 |
|---|---|---|---|
| A. 전면 교체 | hwp_com.rs를 걷어 내고 파일 기반으로 바꾼다. | 4~8주 이상. UX 재설계와 서식 검증 자료를 포함한다. | 권하지 않음. 열린 문서 편집이 사라진다. |
| B. 새 문서 생성만 | "마크다운/AI 양식 → 새 HWPX 파일 저장"을 한글이 없는 PC용 보조 기능으로 추가한다. | 시험 crate 1주(MSRV, deny, Windows 빌드, 크기 측정), 기능 1~2주, 서식 검증 1주 | 필요성이 확인되면 이 순서로 진행한다. |
| C. 보류 | 현재 COM 경로를 유지하고 rhwp 0.10 이후와 Windows crate 검증 상황을 다시 본다. | 0 | **권고** |

권고는 **C(보류)**다. B를 시작한다면 먼저 별도 브랜치에서 다음만 확인한다. (1) `default-features = false` 기준 Windows MSVC 빌드와 설치본 증가량, (2) `cargo deny check` 결과와 `ureq` 호출 경로, (3) 안도미 마크다운 예시를 HWPX로 만들어 한글 2020/2022에서 글머리·내어쓰기·표가 규정대로 보이는지.
