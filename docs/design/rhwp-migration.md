# R1 · 공문서 도우미 문서 엔진 교체 설계 (한글 COM → rhwp)

작성 2026-12-19, 브랜치 `develop`. 이 문서만 보고 구현 에이전트가 순서대로 구현할 수 있게 쓴다. 이전 검토는 [rhwp-review.md](../rhwp-review.md), 현재 설계는 [docs-helper.md](../docs-helper.md)다.

## 0. 사용자 결정 (변경 금지)

1. 새 UX는 파일 기반이다. (a) 마크다운이나 AI 양식 결과로 **새 HWPX를 만든다**. (b) **기존 HWP/HWPX 파일을 열어** 서식을 적용한 뒤 **다른 이름으로 저장**한다. 열린 한글 창의 선택 영역에 바로 적용하는 기능은 없앤다.
2. `hwp_com.rs`는 rhwp 경로가 Windows 실기 서식 검증을 통과한 뒤 삭제한다. 그때까지 파일은 남기고 기본 경로는 rhwp로 바꾼다.
3. 시험 단계 없이 바로 설계하고 구현한다.

## 1. 확인 결과 요약

확인은 저장소와 분리된 `/tmp/rhwp-probe`(단독 crate), `/tmp/rhwp-ws`(저장소 `git archive` 사본에 의존성만 추가)에서 했다. 저장소 파일과 `Cargo.lock`은 바꾸지 않았다. rhwp 버전은 **0.9.2**(`default-features = false`)다.

| # | 항목 | 결과 | 근거·수치 |
|---|---|---|---|
| 1 | 공개 Rust API: 새 문서, 문단, ParaShape, 글자 모양, 표 생성·병합, 그림, HWPX/HWP 저장, 기존 파일 열기·수정 | **통과** | §2 대응표. 시험 프로그램이 모두 호출해 성공했다 |
| 2 | 왼쪽 여백·내어쓰기 단위 | **통과(주의)** | IR `ParaShape.margin_left/indent/spacing_*`는 **HWPUNIT×2**(짝수=HWPUNIT, 홀수=글자 단위)로 저장한다(`renderer/style_resolver.rs` 주석, `para_margin_hwpunit`). JSON에 2배 값을 넣어야 한다. HWPX 저장 시 `<hc:left value=…>`는 다시 HWPUNIT으로 나온다(15pt 내어쓰기 → `intent -1500`) |
| 3 | 글머리 문자 | **통과** | 지금처럼 기호를 글자로 넣는다(`insert_text_native`). 한글 글머리표 속성(`headType: Bullet`, `numberingId`)도 JSON 키가 있지만 쓰지 않는다 |
| 4 | 표 테두리 | **통과** | `create_table_native` 기본 표는 실선 0.12mm(`borderFill id=3`, `SOLID`)다. 별도 설정이 필요 없다 |
| 5 | 그림(로고) 삽입 후 저장 | **통과** | `insert_picture_native` → HWPX에 `BinData/image1.png`, `<hp:pic>` 1개. 내용 손실 보고 `losses: []` |
| 6 | 기존 파일 열기·수정·다른 이름 저장 | **통과(rhwp가 만든 파일 기준)** | `DocumentCore::from_bytes`로 `out.hwpx`, `out.hwp`를 다시 열어 문단 모양을 바꾸고 HWPX로 저장했다. **한글이 만든 실제 공문서로는 미확인**(Linux에 표본 없음) |
| 7 | Linux 빌드 | **통과** | release 빌드 7분 34초(콜드). 이 서버에는 `cc`, `ar`가 없어 zig 래퍼를 썼다. CI의 ubuntu 러너에는 gcc가 있다 |
| 8 | `cargo check --target x86_64-pc-windows-msvc` | **조건부 통과** | Rust 코드는 통과했다. 다만 `aws-lc-sys`(C, ureq→rustls→aws-lc-rs)와 `blake3`(C/asm)는 로컬에 MSVC SDK 헤더가 없어 지정 zigcc로는 실패했다. C 부분만 mingw 헤더(`CC_x86_64_pc_windows_msvc` 래퍼)로 바꾸고 `AWS_LC_SYS_PREBUILT_NASM=1`을 주자 `Finished`가 나왔다. **실제 MSVC 링크와 실행은 미확인**이며 Windows CI에서 확인한다(§9.2) |
| 9 | `cargo deny check` (저장소 deny.toml) | **조건부 통과** | bans·sources·advisories는 통과했다. licenses는 2개 crate만 실패했다: `rhwp-jpeg-encoder`(`(MIT OR Apache-2.0) AND IJG`), `rhwp-zune-jpeg`(`(MIT OR Apache-2.0 OR Zlib) AND IJG`). 이 두 crate에만 `IJG` 예외를 두면 모두 통과한다. 저장소 전체 사본에서도 결과가 같았다 |
| 10 | 의존성 개수 | 측정 | 단독 crate 280개 패키지. 저장소 사본에 추가하면 Cargo.lock 패키지가 464개에서 **626개(+162)**로 늘어난다 |
| 11 | 바이너리 크기 증가 | 측정(Linux) | `strip`, thin LTO release 기준. serde_json만 쓰는 기준 바이너리 0.38MB → rhwp 시험 바이너리 20.0MB. **약 +19.6MB(gzip 약 +8.1MB)**. 내장 글꼴(`NotoSansKR-Regular.ttf` 등)과 빈 문서 템플릿이 들어간다. Windows 설치본 증가량은 **미확인**이며 CI 산출물로 잰다 |
| 12 | `ureq` 네트워크 경로 | **통과(조건 있음)** | 라이브러리 안의 `ureq` 호출은 `renderer/native_webfonts.rs::prepare_resource` 한 곳뿐이다(`cdn.jsdelivr.net`에서 글꼴을 받음). 이 함수에 닿는 공개 진입점은 `rhwp::renderer::native_webfonts::prepare` 하나이고, 라이브러리 안에서는 부르지 않는다(rhwp CLI의 렌더링 출력만 부름). 문서 생성·편집·저장 API만 쓰면 네트워크가 열리지 않는다. `strace -e socket,connect`로 시험 프로그램 전체 실행 중 소켓 0개를 확인했다. 다른 `TcpStream`/`std::net` 사용은 CLI·MCP 서버 쪽에만 있다 |
| 13 | 시험 문서 생성 | **통과** | `/tmp/rhwp-probe/out.hwpx`(9,596B), `out.hwp`(14,336B). 제목, □/○/−/· 4단계와 내어쓰기, 2×2 표, 병합 표, 로고, 쪽 나누기. 다시 열어 문단 모양 값을 확인했다. **한글 2020/2022에서 열어 본 확인은 미확인**(사용자 실기) |
| 14 | 성능 | 측정(Linux, release) | `begin_batch_native`/`end_batch_native`를 쓰면 문단 100개 0.24초, 200개 0.9초, 500개 5.3초다. 편집마다 문단 조판을 다시 해서 개수에 비례해 느려진다. 배치 없이 500개는 16초다. 마크다운 상한 400블록이면 약 3.5초로 본다. 저사양 PC는 **미확인** |
| 15 | MSRV 1.93.1 영향 | **영향 작음** | §11. CI 두 워크플로는 `dtolnay/rust-toolchain` stable(2026-12-15 고정)을 쓰므로 1.93.1보다 높다. `rust-version`을 고정 버전으로 빌드하는 작업은 없다. 워크스페이스 resolver가 "2"라 MSRV 기준 의존성 선택도 없다 |
| 16 | 파일 대화상자(새 crate 없이) | **통과** | Windows 전용 의존성에 이미 `rfd 0.15`가 있다(`trial.rs`의 백업 내보내기·가져오기). 같은 방식을 쓴다 |

시험 코드: `/tmp/rhwp-probe/src/main.rs`(생성·재열기), `/tmp/rhwp-probe/src/bin/bench.rs`(성능).

## 2. hwp_com.rs 기능 → rhwp API 대응표

rhwp 함수는 모두 `rhwp::DocumentCore`의 메서드다. 위치는 `0`번 구역(`sec`), 문단 번호(`para`), 문단 안 글자 위치(`offset`, **Rust `char` 개수**, UTF-16 아님)로 지정한다. 서식 인자는 JSON 문자열이다.

| 현재 hwp_com.rs (COM) | 용도 | rhwp 대응 | 비고 |
|---|---|---|---|
| ROT 열거·창 매칭·`connect`, `status`, `doc_key`, `writable` | 실행 중인 한글에 붙기 | **없음(삭제)** | 파일 기반이라 필요 없다 |
| `Sta` 스레드, `apartment`, 시간 제한 | COM STA | **없음** | `spawn_blocking`에서 순수 함수 호출 |
| (빈 문서는 사용자가 연 문서) | 새 문서 | `DocumentCore::new_empty()` → `create_blank_document_native()` | 내장 `blank2010.hwp` 템플릿. 문단 1개(빈 문단)로 시작 |
| `MoveDocBegin/End`, `select`, `selection`, `current_range` | 캐럿·블록 | **없음** | 문단 번호로 직접 지정 |
| `BreakPara` | 문단 추가 | `insert_paragraph_native(sec, idx)` | `idx == 문단 수`이면 끝에 추가. 새 문단은 **앞 문단 모양을 물려받는다** |
| `insert_text`, `InsertText` | 글자 넣기 | `insert_text_native(sec, para, offset, text)` | |
| `execute("ParagraphShape", LeftMargin/Indentation/PrevSpacing/NextSpacing/LineSpacing*)` + `ParagraphShapeAlign*` | 문단 모양 | `apply_para_format_native(sec, para, json)` | 키: `alignment`(`left/right/center/justify`), `marginLeft`, `indent`, `spacingBefore`, `spacingAfter`(모두 **HWPUNIT×2**), `lineSpacing`(%), `lineSpacingType:"Percent"` |
| `execute("CharShape", Height/FaceNameHangul/FaceNameLatin/Bold)` | 글자 모양 | `apply_char_format_native(sec, para, start, end, json)` | 키: `fontName`(글꼴 이름, 없으면 등록), `fontSize`(1/100pt = HWPUNIT, `CharFmt.height` 그대로), `bold` |
| `TableCreate`(Rows, Cols, WidthType) | 표 | `create_table_with_options_native(sec, para, 0, rows, cols, &TableCreationOptions{column_alignments, repeat_header, column_widths:None})` | **빈 문단이 이미 있어야** 한다(문단 번호 범위 검사). 표를 담은 문단 뒤에 빈 문단 1개가 자동으로 생긴다. 반환 JSON `{"paraIdx","controlIdx"}` |
| `TableRightCell` + `insert_text` | 셀 글자 | `insert_text_in_cell_native(sec, table_para, control_idx, cell_idx, 0, 0, text)` | `cell_idx = row*cols + col`(병합 전) |
| 셀 안 `ParagraphShape`/`CharShape` | 셀 서식 | `apply_para_format_in_cell_native`, `apply_char_format_in_cell_native` | 함수 존재만 확인. 인자 순서는 구현 시 소스 확인 |
| `TableCellBlock`+`TableCellBlockExtend`+`TableMergeCell` | 가로 병합 | `merge_table_cells_native(sec, table_para, control_idx, row, col, row, col+span-1)` | 시험: `{"ok":true,"cellCount":3}`. 글자를 다 넣은 뒤 병합한다 |
| (기본 테두리) | 표 테두리 | 기본값 실선 0.12mm | 바꿀 일이 생기면 `set_cell_properties_native(json "borderFillId" 등)` |
| `insert_picture`(`InsertPicture` + 보안 모듈 승인) | 로고 | `insert_picture_native(sec, para, offset, &[], png_bytes, width_hu, height_hu, px_w, px_h, "png", "기관 로고", None, None)` | 경로가 아니라 **바이트**를 넘긴다. 보안 모듈 승인 창(`security_denied`)이 없어진다 |
| `BreakPage` | 쪽 나누기 | `insert_page_break_native(sec, para, offset)` | 문단을 나누고 쪽 나눔 속성을 붙인다 |
| `BreakSection` | 구역 나누기 | `split_section_native(...)` | 존재만 확인. 동작 미확인. 안 되면 쪽 나누기로 대신하고 테스트에 적는다 |
| `paragraph_text`, `read_range`, `scan`, `table_blocks`(HTML 파싱) | 선택 영역 읽기 | `document().sections[s].paragraphs[i].text`, `.controls`(`Control::Table`) | 새 UX에서는 (b) 서식 적용 대상 판별에만 쓴다 |
| `logo()`, `logo_size()` | 로고 파일 검증, 크기 | 그대로 옮긴다(§4.3 `docs_helper/logo.rs`) | Windows 전용 `MetadataExt` 부분은 `cfg(windows)` 유지 |
| (저장은 사용자가 한글에서) | 저장 | `export_hwpx_native_with_report()` / `export_hwp_with_adapter_snapshot_with_report()` | 보고서의 `content_loss().losses`가 비어 있지 않으면 저장하지 않는다(§5.4) |
| (열기는 사용자가 한글에서) | 기존 파일 열기 | `DocumentCore::from_bytes(&bytes)` | HWP/HWPX 자동 판별. 암호 문서는 오류 |
| 일괄 편집 | 속도 | `begin_batch_native()` … `end_batch_native()` | 반드시 감싼다(§1 #14) |

## 3. 모듈 구조

```
crates/andomi-docfmt      (기존, 순수)  규칙, 마크다운 파서, DocOp 계획, AI 양식
  └ src/restyle.rs        (신규)        문단 글자 → 규정 서식 판별
crates/andomi-hwpdoc      (신규, 순수)  DocOp → rhwp 문서, 기존 문서 서식 적용, 저장 바이트
spikes/s1s2/src-tauri
  └ src/docs_helper.rs    (변경)        창, 권한, IPC, AI 연결
  └ src/docs_helper/file.rs (신규)      파일 대화상자, 경로 검증, 원자적 저장
  └ src/docs_helper/logo.rs (신규)      hwp_com.rs의 logo()/logo_size() 이동
  └ src/hwp_com.rs, src/docs_helper/tracking.rs  (컴파일 제외, 삭제 대기)
```

### 3.1 `andomi-hwpdoc` (신규 crate)

- 위치 `crates/andomi-hwpdoc`. 의존성: `andomi-docfmt`, `rhwp = { version = "=0.9.2", default-features = false }`. 버전을 `=`로 고정한다(0.9.x 안에서도 API가 자주 바뀐다).
- 워크스페이스 `members`와 `default-members`에 넣는다. Tauri 없이 Linux에서 `cargo test -p andomi-hwpdoc`가 돈다.
- Tauri, 파일 시스템, 네트워크를 쓰지 않는다. 입력은 바이트와 값, 출력은 바이트와 값이다.
- **금지**: `rhwp::renderer` 모듈, `native_webfonts`, CLI/MCP 관련 모듈을 쓰지 않는다. CI에서 문자열 검사로 막는다(§9.2).

공개 API(이 이상 늘리지 않는다):

```rust
pub struct Logo { pub png: Vec<u8>, pub width_hu: u32, pub height_hu: u32, pub px_w: u32, pub px_h: u32 }
pub enum Format { Hwpx, Hwp }

/// (a) 새 문서. ops는 andomi_docfmt::layout::{plan, cover}의 결과(표지 ops를 앞에 붙인 것).
pub fn create(ops: &[DocOp], rules: &Rules, logo: Option<&Logo>) -> Result<Built, Error>;
/// (b) 열기 전 요약. 원본 바이트는 바꾸지 않는다.
pub fn inspect(bytes: &[u8], rules: &Rules) -> Result<Summary, Error>;
/// (b) 서식 적용. cover가 있으면 맨 앞에 넣는다.
pub fn restyle(bytes: &[u8], rules: &Rules, cover: Option<&[DocOp]>, logo: Option<&Logo>, format: Format) -> Result<Built, Error>;

pub struct Built   { pub bytes: Vec<u8>, pub paragraphs: usize, pub tables: usize, pub formatted: usize, pub logo: &'static str /* "inserted"|"skipped" */ }
pub struct Summary { pub format: Format, pub paragraphs: usize, pub targets: usize, pub tables: usize }
pub enum Error { InvalidFile, TooLarge, ContentLoss(usize), Failed }   // code(): invalid_file, too_large, content_loss, save_failed
```

내부 구성:

- `write.rs`: `Writer { core, sec, next: usize, fresh: bool }`. `DocOp`를 순서대로 rhwp 호출로 바꾼다(§6).
- `restyle.rs`: 모든 구역의 본문 문단(표 셀 제외)을 돌며 `andomi_docfmt::restyle::classify`로 판별하고 서식을 적용한다.
- `units.rs`: `ParaFmt` → JSON 변환(×2), `CharFmt` → JSON 변환. 순수 함수라 단위 테스트한다.
- `create`와 `restyle`은 시작할 때 `begin_batch_native`, 저장 직전 `end_batch_native`를 부른다.
- 저장은 `export_*_with_report`로 하고 손실이 있으면 `Error::ContentLoss(n)`을 돌려준다.

### 3.2 `andomi-docfmt` 변경

- 신규 `restyle.rs`: `pub fn classify(text: &str, r: &Rules) -> Option<(ParaFmt, CharFmt)>`. 기존 `revert::strip_bullet`(현재 `pub(crate)`)으로 글머리 단계를 찾고 `layout::bullet_style`로 서식을 만든다. 기호가 없는 문단은 `None`이다. 번호 항목(`1.`, `가.`)까지 넓히는 것은 이번 범위가 아니다.
- `driver`, `exec`, `mock`, `dock`, `revert`는 COM 전용이지만 **COM 삭제 때 함께 지운다**. 지금은 그대로 두어 기존 테스트가 계속 돈다.

### 3.3 spike crate(`andomi-spike-s1s2`) 변경

- `Cargo.toml`: `andomi-hwpdoc` 추가. `png`는 Windows 전용에서 일반 의존성으로 옮긴다(로고 검증을 Linux 테스트에서도 컴파일하기 위해. `rhwp`가 이미 `png`를 끌어온다). `rfd`는 Windows 전용 그대로 둔다.
- `main.rs`: `mod hwp_com;`을 지운다(파일은 남김). `docs_reconnect`, `docs_layout`, `docs_bullet`, `docs_cover`, `docs_md_import`, `docs_md_apply`, `docs_md_revert` 등록을 빼고 새 명령을 등록한다(§4).
- `docs_helper.rs`: `Panel`에서 `sta`, `dock`, `expanded`, `history`를 뺀다. `opened: Mutex<Option<Opened>>`를 더한다(`Opened { path: PathBuf, name: String, bytes: Vec<u8> }`). `revoke()`가 `opened`도 비운다. `mod tracking;`을 지운다(파일은 남김).
- 창: `inner_size(400., 660.)`로 바로 연다. 도킹과 compact 모드가 없다. 나머지 창 속성(테두리 없음, 그림자, 크기 고정, `on_navigation(local)`)은 그대로다.
- capability `docpanel.json`은 바꾸지 않는다. 파일 대화상자는 Rust가 띄우므로 docpanel에 파일 권한을 주지 않는다.

### 3.4 hwp_com.rs를 남겨 두는 방식

**권장: 컴파일에서 빼고 파일만 남긴다.**

- `main.rs`의 `mod hwp_com;`, `docs_helper.rs`의 `mod tracking;`을 지운다. 두 파일 맨 위에 `//! 사용하지 않음. rhwp 경로 실기 검증 후 삭제(docs/design/rhwp-migration.md §3.4).` 한 줄을 붙인다.
- 전환 커밋 직전 커밋에 `hwp-com-last` 태그를 만든다. 그 커밋의 Windows CI 산출물이 되돌림 경로다.
- 실기 검증 통과 후 삭제 목록: `hwp_com.rs`, `docs_helper/tracking.rs`, `andomi-docfmt`의 `driver.rs`·`exec.rs`·`mock.rs`·`dock.rs`·`revert.rs`(`strip_bullet`은 `restyle.rs`로 옮긴 뒤), `windows` crate의 COM 관련 feature(`Win32_System_Com`, `Win32_System_Ole`, `Win32_System_Variant`. 자격 증명용 `Win32_Security_Credentials`는 유지), `dom_query`.
- 기능 플래그(`hwp-com`)로 한 설치본 안에서 두 경로를 오가게 하는 방식은 쓰지 않는다. 옛 UI와 IPC를 함께 유지해야 해서 1일 이상 더 든다. 사용자가 원하면 그때 추가한다.

## 4. IPC 명세

모든 명령은 지금처럼 호출 창 라벨 `docpanel`과 경로 `/docpanel.html`을 검사한다(`authorize`). 실패하면 `locked`다.

### 4.1 명령 표

상태 열: **유지**, **변경**, **삭제**, **신규**.

| 상태 | 명령 | 인자 | 반환 | 오류 코드 |
|---|---|---|---|---|
| 유지 | `docs_show()` (trial) | - | `ok` | `invalid_key`, `locked` |
| 변경 | `docs_status()` | - | `Status`(§4.2) | - |
| 삭제 | `docs_reconnect()` | | | |
| 삭제 | `docs_layout({mode, drag})` | | | |
| 신규 | `docs_drag()` | - | `ok`. 헤더를 끌면 `start_dragging()` | `locked` |
| 유지 | `docs_rules()` | - | `{name, levels, source, logoAvailable, warning?}` | - |
| 삭제 | `docs_bullet({level})` | | | |
| 삭제 | `docs_cover({...})` | | 표지는 아래 저장 명령의 `cover` 인자로 옮긴다 | |
| 유지 | `docs_md_check({markdown})` | 문자열 | `{ok, issues, stats}` | `too_large` |
| 삭제 | `docs_md_import()` | | | |
| 삭제 | `docs_md_apply({markdown, target})` | | `docs_md_save`로 대체 | |
| 삭제 | `docs_md_revert({write})` | | | |
| 신규 | `docs_md_save({markdown, cover?})` | `cover: Cover \| null` | 저장 대화상자 → 새 HWPX 저장 → `{name, paragraphs, tables, logo}` | `invalid_markdown`, `too_large`, `invalid_input`, `cancelled`, `content_loss`, `save_failed` |
| 신규 | `docs_file_open()` | - | 열기 대화상자(`*.hwp;*.hwpx`) → `{name, format:'hwp'\|'hwpx', paragraphs, targets, tables}` | `cancelled`, `invalid_file`, `too_large` |
| 신규 | `docs_file_save({cover?, format})` | `format: 'hwpx'\|'hwp'` | 저장 대화상자 → 서식 적용본 저장 → `{name, formatted, logo}` | `no_file`, `cancelled`, `same_file`, `invalid_input`, `content_loss`, `save_failed` |
| 신규 | `docs_file_close()` | - | `ok`. 열어 둔 파일 상태를 비운다 | - |
| 유지 | `docs_templates()` | - | 그대로 | - |
| 변경 | `docs_ai_preview({templateId, fields})` | `includeSelection` **삭제** | `{previewId, message, chars, limit, destination, expiresInSec}`(`includesSelection` 삭제) | `invalid_input`, `too_large`, `invalid_key` |
| 유지 | `docs_ai_send({previewId, confirmed})` | | `{markdown, check}` 또는 `{candidates}` | 기존과 같음 |
| 유지 | `docs_ai_cancel()` | | `ok` | |
| 유지 | `docs_close()` | | 창을 닫고 열어 둔 파일 상태도 비움 | |

`Cover = {title, subtitle?, date, org?, logo: boolean}`. 검증은 기존 `layout::cover`가 한다(`invalid_input`). `logo`가 true여도 로고 파일이 없거나 검증에 실패하면 `"skipped"`다.

`name`은 파일 이름만 돌려준다. **전체 경로는 UI로 보내지 않는다**(기존 원칙: 오류·응답에 경로 넣지 않음).

### 4.2 `Status`

```ts
type Status = {
  ai: 'none' | 'saved';
  rules: 'default' | 'user' | 'user_invalid';
  file: null | { name: string; format: 'hwp' | 'hwpx' };   // 열어 둔 파일
};
```

`hwp`, `version`, `securityModule`, `mode`는 뺀다.

### 4.3 이벤트

| 상태 | 이벤트 | 본문 |
|---|---|---|
| 변경 | `docs://status` | `Status`. 파일 열기·닫기, 키 상태가 바뀔 때 |
| 삭제 | `docs://layout` | |
| 유지 | `docs://cleared` | 입력란, 미리보기, 응답, **열어 둔 파일 상태**를 비운다 |

### 4.4 오류 코드

추가: `invalid_file`(열 수 없는 파일, 암호·배포용 문서 포함), `same_file`(저장 위치가 원본과 같음), `content_loss`(저장하면 내용이 빠짐), `save_failed`(쓰기 실패), `no_file`(열어 둔 파일 없음). 기본 경로에서 `hwp_*`, `security_denied`, `no_selection`, `unsupported_selection`, `revert_unavailable`은 더 이상 나오지 않는다. 오류 문자열에 경로와 문서 내용을 넣지 않는다.

## 5. 파일 선택·저장 흐름

### 5.1 대화상자

- 새 crate 없이 이미 있는 `rfd 0.15`(Windows 전용 의존성)를 쓴다. `trial.rs::choose`와 같은 방식이다. `rfd::FileDialog::new().set_parent(&win)`으로 docpanel에 모달로 띄운다(Tauri `WebviewWindow`는 raw-window-handle을 구현한다).
- 대화상자는 `spawn_blocking` 안에서 띄운다. 취소하면 `cancelled`다.
- Linux(개발·CI)에서는 `#[cfg(not(windows))]`로 `Err("save_failed")`를 돌려준다. 핵심 로직은 `andomi-hwpdoc`과 `file.rs`의 순수 함수에서 테스트한다.

| 흐름 | 대화상자 | 필터 | 기본 이름·위치 |
|---|---|---|---|
| `docs_md_save` | 저장 | `한글 문서(*.hwpx)` | `{제목 또는 '공문서'}.hwpx`. 제목은 마크다운 첫 `#` 줄. 파일 이름에 쓸 수 없는 글자는 `_`로 바꾸고 50자로 자른다. 위치는 rfd 기본값(마지막 위치) |
| `docs_file_open` | 열기 | `한글 문서(*.hwp, *.hwpx)` | - |
| `docs_file_save` | 저장 | `format`에 맞는 확장자 하나 | 원본과 같은 폴더, `{원본 이름}_서식.{hwpx\|hwp}` |

### 5.2 경로 검증 (`file.rs`, 순수 함수로 테스트)

1. 열기: 일반 파일인지(`symlink_metadata().is_file()`), 크기 50MB 이하인지 확인한 뒤 바이트를 읽는다. 확장자는 `hwp`/`hwpx`(대소문자 무시)만 받는다. 아니면 `invalid_file`, 크기 초과는 `too_large`.
2. 저장: 확장자가 없거나 다르면 선택한 형식의 확장자를 붙인다.
3. **원본 덮어쓰기 금지**: 열어 둔 원본 경로와 저장 경로를 `std::fs::canonicalize`로 비교한다. 저장 경로가 아직 없으면 부모 폴더를 canonicalize하고 파일 이름을 붙여 비교한다. Windows에서는 대소문자를 무시해 비교한다. 같으면 `same_file`. 바뀐 이름(심볼릭 링크 등)은 canonicalize가 풀어 준다.
4. 다른 기존 파일 덮어쓰기는 Windows 저장 대화상자의 덮어쓰기 확인에 맡긴다.

### 5.3 원자적 쓰기

`tempfile::NamedTempFile::new_in(저장 폴더)`에 쓰고 `persist(저장 경로)`로 바꾼다(`tempfile`은 이미 의존성). 실패하면 임시 파일이 지워지고 `save_failed`다. 원본 파일은 열 때 한 번 읽기만 한다.

### 5.4 내용 손실 차단

rhwp가 저장 형식에서 표현하지 못하는 요소가 있으면 `export_*_with_report`의 `losses`가 비지 않는다. 이때는 **저장하지 않고** `content_loss`를 돌려준다. UI 문구: "이 문서에는 안도미가 그대로 저장할 수 없는 요소가 있어 저장하지 않았어요. 원본은 그대로예요."

### 5.5 상태 보관

`docs_file_open`은 `Opened { path, name, bytes }`만 보관한다. `DocumentCore`는 보관하지 않는다(스레드 간 이동 문제를 피하고 매번 원본에서 다시 만든다). `docs_file_save`는 `bytes`로 `restyle`을 새로 실행한다. `revoke()`(잠금, 5분 무입력, 창 닫기)에서 비운다.

## 6. 공문서 서식 규칙 → rhwp IR

기존 `andomi_docfmt::layout::plan(blocks, rules)`, `layout::cover(cover, rules)`가 만든 `Vec<DocOp>`를 그대로 입력으로 쓴다. 파서와 계획 코드는 바꾸지 않는다.

### 6.1 단위와 JSON

| `DocOp` 값 | 단위 | rhwp JSON | 변환 |
|---|---|---|---|
| `ParaFmt.left` | HWPUNIT | `marginLeft` | **×2** |
| `ParaFmt.indent`(내어쓰기는 음수) | HWPUNIT | `indent` | **×2** |
| `ParaFmt.before`, `after` | HWPUNIT | `spacingBefore`, `spacingAfter` | **×2** |
| `ParaFmt.spacing` | % | `lineSpacing` + `lineSpacingType:"Percent"` | 그대로 |
| `ParaFmt.align` | enum | `alignment` | `left/center/right/justify` |
| `CharFmt.font` | 이름 | `fontName` | 그대로(없으면 rhwp가 글꼴 목록에 등록) |
| `CharFmt.height` | 1/100pt | `fontSize` | 그대로 |
| `CharFmt.bold`, `Run.bold` | bool | `bold` | 그대로 |

예: 2단계 ○(left 10pt, hanging 15pt) → `ParaFmt{left: 2500, indent: -1500}` → JSON `{"marginLeft":5000,"indent":-3000}` → HWPX `<hc:left value="2500"/><hc:intent value="-1500"/>`.

### 6.2 `Writer` 규칙

- 빈 문서는 빈 문단 1개로 시작한다. 첫 `DocOp`는 이 문단에 쓴다(`fresh = true`).
- **모든 문단에 문단 모양과 글자 모양을 빠짐없이 적용한다.** 새 문단은 앞 문단 모양을 물려받기 때문이다(시험에서 표 문단이 앞 문단의 `left=9000`을 물려받았다).
- `Paragraph{runs, para, char}`: 새 문단 추가 → 모든 run 글자를 이어 넣기 → `apply_para_format_native` → 전체 범위에 `{fontName, fontSize, bold:false}` → `bold` run 범위에만 `{bold:true}`. 범위는 `char` 개수로 센다.
- `Table{rows, align, header, merges}`: 빈 문단 추가 → `create_table_with_options_native`(`column_alignments` = `ColAlign`→`Alignment`, 기본은 Left, `repeat_header: Some(header)`) → 셀마다 `insert_text_in_cell_native` → 셀 문단에 `layout::body` 서식과 정렬, 글자 `rules.table.font/size`, 머리행은 `header_bold` → `merges`를 `merge_table_cells_native`로 적용. `fallback`은 쓰지 않는다(rhwp는 병합을 지원한다). 표 뒤에 자동으로 생긴 빈 문단을 다음 `DocOp`가 이어 쓴다(`fresh = true`).
- `PageBreak`: 직전 문단 끝에서 `insert_page_break_native(sec, last, len)`. 나뉜 새 문단을 다음 `DocOp`가 쓴다. 문서 맨 끝의 쪽 나누기는 무시한다.
- `SectionBreak`: `split_section_native`로 시도한다. 안 되면 `PageBreak`와 같게 처리하고 테스트에 그 사실을 적는다(규칙 기본값은 `breakAfter: "page"`).
- `Logo{width_mm}`: 로고가 있으면 빈 문단에 `insert_picture_native`(가운데 정렬 문단). 크기는 기존 `logo_size` 계산(가로 mm → HWPUNIT, 비율 유지). 없으면 건너뛰고 `logo: "skipped"`.
- 페이지 설정(용지, 여백)은 내장 빈 문서 템플릿 값을 그대로 쓴다. 규칙 파일에 쪽 여백 항목이 없으므로 새로 만들지 않는다. 실기에서 A4인지 확인한다(§9.3).

### 6.3 (b) 기존 문서 서식 적용

- 대상: 모든 구역의 본문 문단. 표 셀 안 문단, 머리말·꼬리말, 각주는 건드리지 않는다.
- 판별: `classify(paragraph.text, rules)`. 맨 앞이 규칙 파일의 글머리 기호(`□ ○ − · * ※`)인 문단만 대상이다.
- 적용: 대상 문단에 `apply_para_format_native`(left/indent/before, 정렬 양쪽, 줄 간격)와 문단 전체 `apply_char_format_native`(`fontName`, `fontSize`)를 적용한다. 글자는 바꾸지 않는다. `bold`는 건드리지 않는다(기존 굵게 유지).
- 표지: `cover`가 있으면 맨 앞에 빈 문단을 넣어(`insert_paragraph_native(0, 0)`) 표지 ops를 쓰고 끝에 쪽 나누기를 넣는다.
- `inspect`는 같은 판별로 `targets` 수만 센다. UI가 "서식 대상 문단 N개"를 보여 준다. 0개여도 저장은 할 수 있다(표지만 넣는 경우).

## 7. UI 변경 (docpanel)

창은 400×660 고정, 한 화면, 창 스크롤 없음. 목록·입력란 안에서만 스크롤을 허용하되 높이를 고정한다.

### 7.1 없애는 것

- 왼쪽 세로 팔레트(`#palette`) 전체와 compact 모드, `[팔레트로]` 버튼.
- 한글 연결 상태줄(`#statusbar`), `[다시 연결]`, 연결 상태 패널(`#state`).
- 글머리 버튼 줄(`#s-bullets`, `#p-bullets`).
- 마크다운 탭의 `[선택 영역 가져오기]`, 되돌리기 영역(`[문서에 되돌리기]`, `[입력란으로만]`).
- 표지 탭의 `[표지 넣기]` 버튼과 한글 접근 허용 안내 문구.
- AI 탭의 `한글에서 선택한 내용 포함` 체크, 확인 대화상자의 `#confirm-selection`.

### 7.2 배치 (위에서 아래, 논리 px 대략)

| 영역 | 높이 | 내용 |
|---|---|---|
| 헤더 | 44 | 끌기 영역(`docs_drag`), 제목 "공문서 도우미", 닫기 |
| 탭 | 36 | `[새 문서] [파일 서식] [표지] [AI 양식]` 4개 |
| 알림줄 `#feedback` | 24 | 결과·오류 한 줄 |
| 탭 내용 | 나머지(약 540) | 아래 |

- **새 문서**: 마크다운 입력란(높이 고정 260, 내부 스크롤), `[검사]`와 글자 수, 검사 요약 한 줄 + 문제 목록(최대 높이 96, 내부 스크롤), `☐ 표지 포함(표지 탭 내용)`, 주 버튼 `[새 HWPX로 저장…]`(검사 오류가 있으면 비활성).
- **파일 서식**: `[파일 열기…]`, 파일 카드(이름, 형식, 문단 N, 서식 대상 M, 표 K. 없으면 "열린 파일이 없어요"), 저장 형식 선택(`HWPX`(기본) / `HWP`), `☐ 표지 포함(표지 탭 내용)`, 안내 "원본은 바꾸지 않아요. 다른 이름으로 저장해요.", 주 버튼 `[서식 적용 후 다른 이름으로 저장…]`(파일이 없으면 비활성), 작은 `[파일 닫기]`.
- **표지**: 기존 입력(제목+AI변환, 후보 목록, 부제, 날짜, 기관명, 로고 체크). 아래 안내 "새 문서나 파일 서식에서 '표지 포함'을 켜면 맨 앞에 들어가요." 로고 파일이 없으면 기존처럼 체크 비활성과 안내.
- **AI 양식**: 기존과 같다. 응답은 새 문서 탭의 입력란으로 들어가고 탭을 새 문서로 바꾼다.
- 저장이 끝나면 알림줄에 "저장했어요: {name}"을 보여 준다. `content_loss`, `same_file` 등은 §4.4 문구를 쓴다.
- 오래 걸리는 저장(§1 #14)을 위해 주 버튼을 누르면 버튼을 비활성화하고 "만드는 중…"을 보인다.

### 7.3 파일

- `ui/docpanel.html`, `docpanel.js`, `docpanel.css`를 고친다. 새 파일을 만들지 않는다.
- `dev/docpanel-stub.js`: 삭제된 명령을 지우고 새 명령(`docs_md_save`, `docs_file_open`, `docs_file_save`, `docs_file_close`, `docs_drag`)과 새 `Status`를 흉내 낸다. `failNext`로 각 오류 코드를 낼 수 있게 한다.

## 8. 의존성·CI 설정 변경

- 워크스페이스 `Cargo.toml`: `members`, `default-members`에 `crates/andomi-hwpdoc` 추가. `rust-version = "1.93.1"`.
- `deny.toml`: 아래를 추가한다. IJG는 바이너리 배포 시 문서에 "this software is based in part on the work of the Independent JPEG Group" 문구를 넣어야 한다. 설치본 안내문(`windows-build.yml`의 README 생성 줄)에 한 줄 넣는다.
  ```toml
  # rhwp가 고친 JPEG 코덱. IJG는 허용형이며 배포 문서에 출처 문구가 필요하다(windows-build.yml README).
  [[licenses.exceptions]]
  crate = "rhwp-jpeg-encoder"
  allow = ["IJG"]
  [[licenses.exceptions]]
  crate = "rhwp-zune-jpeg"
  allow = ["IJG"]
  ```
- `.github/workflows/windows-build.yml`: job `env`에 `AWS_LC_SYS_PREBUILT_NASM: "1"`(러너에 NASM이 없을 때 `aws-lc-sys` 빌드용). 테스트 단계를 `cargo test -p andomi-spike-s1s2 -p andomi-hwpdoc --release --locked`로 바꾼다. 테스트에서 만든 `.hwpx`/`.hwp`를 산출물(`build/artifact/rhwp-samples/`)에 넣어 실기 확인에 쓴다.
- `.github/workflows/ci.yml`: 네트워크 경로 금지 검사 단계 추가.
  ```sh
  ! grep -rnE 'native_webfonts|rhwp::renderer' crates/andomi-hwpdoc spikes/s1s2/src-tauri/src
  ```
- `tools/exaone-smoke/Cargo.toml`(별도 워크스페이스, `rust-version = "1.85"`)은 rhwp를 쓰지 않으므로 바꾸지 않는다.

## 9. 테스트 계획

### 9.1 Linux 순수 테스트 (`cargo test -p andomi-docfmt -p andomi-hwpdoc`)

andomi-docfmt:
- `restyle::classify`: 단계별 기호 6종, 기호 뒤 공백 없음, 앞 공백, 기호 아님, 빈 문자열.

andomi-hwpdoc(생성한 바이트를 `DocumentCore::from_bytes`로 다시 열어 IR을 검사한다):
1. 단위: `ParaFmt` → JSON이 ×2 값인지(○ 2단계 예시 `5000/-3000`).
2. 마크다운 예시(docs-helper.md §5.1)로 `create` → 문단 글자 순서, 단계별 `para_shapes[id].margin_left/indent`, 글자 모양 `base_size`, 글꼴 이름, 굵게 run.
3. 표: 2×2, 머리행 굵게, 열 정렬, `merges` 적용 후 셀 수, 표 테두리 `borderFill`이 실선.
4. 표 뒤·쪽 나누기 뒤 문단이 앞 문단 모양을 물려받지 않는다(모두 명시 적용).
5. 표지: `layout::cover` ops 맨 앞, 쪽 나누기 속성, 로고 있으면 그림 1개와 `"inserted"`, 없으면 `"skipped"`.
6. `restyle`: `create`로 서식 없는 문단(`"□ 가"`, `"○ 나"`, `"일반 문단"`, 표 셀 안 `"□ 셀"`)을 만든 바이트를 입력 → 기호 문단만 바뀌고 일반 문단·셀은 그대로, `formatted == 2`.
7. HWPX와 HWP 두 형식 모두 저장 → 다시 열기 → 손실 보고 비어 있음.
8. `inspect`: 잘못된 바이트 → `invalid_file`, 정상 → 개수.
9. 상한: 마크다운 400블록이 debug 테스트에서 끝나는지(시간 검사는 하지 않는다).

spike crate(`file.rs` 순수 함수, Linux에서 컴파일되는 부분):
- 저장 이름 정리(금지 글자, 50자), 확장자 붙이기, `same_file`(같은 경로, 대소문자 차이(Windows만), 아직 없는 저장 경로).

UI:
- 스텁으로 `docpanel.html`을 열어 400×660에서 `document.scrollingElement.scrollHeight <= 660`인지, 4개 탭 각각과 오류 상태(문제 목록 최대, 긴 파일 이름)에서 확인한다(Playwright, webapp-testing).

### 9.2 CI

- ubuntu `ci.yml`: 위 테스트, clippy, fmt, 네트워크 경로 금지 검사, cargo-deny(licenses 예외 포함).
- Windows `windows-build.yml`: MSVC 실제 빌드(§1 #8의 미확인 해소), `andomi-hwpdoc` 테스트, 설치본 크기 기록(이전 빌드와 비교), 샘플 `.hwpx`/`.hwp` 산출물.
- 결과 보고에서 "CI 통과"와 "실기 확인"을 구분한다.

### 9.3 Windows 실기 검증 (한글 2020, 2022 각각)

준비: CI 산출물의 `rhwp-samples/`, 가상 내용으로 한글에서 직접 만든 연습 문서 HWP 1개·HWPX 1개(글머리 기호 문단, 표, 그림 포함). 실제 공문서와 개인정보는 쓰지 않는다.

1. 샘플 `.hwpx`, `.hwp`가 경고 없이 열리는가. 용지가 A4인가.
2. □/○/−/· 문단에서 [문단 모양] 대화상자의 왼쪽 여백·내어쓰기가 규칙 값(pt)과 같은가(두 배·절반이 아닌가). 둘째 줄이 기호 뒤 글자에 맞는가. 사진을 남긴다.
3. 글꼴(휴먼명조, 중고딕)과 크기, 제목 굵게·가운데 정렬.
4. 표 테두리 실선, 머리행 굵게, 가로 병합, 열 정렬.
5. 표지: 첫 쪽 표지, 본문은 다음 쪽부터. 로고 크기·위치.
6. 앱에서 [새 HWPX로 저장]으로 만든 파일을 한글로 열고 고친 뒤 저장할 수 있는가.
7. 연습 문서를 [파일 서식]으로 열어 저장 → 원본이 바뀌지 않았는가(수정 시각). 결과 파일에서 기호 문단만 바뀌고 표·그림·머리말·쪽 설정이 그대로인가.
8. 원본과 같은 이름으로 저장하려 하면 막히는가.
9. HWP로 저장한 결과가 한글에서 열리는가.
10. 문단 300개 정도 문서의 저장 시간(초)을 기록한다.

1~9가 두 버전에서 통과하면 §3.4 삭제를 진행한다.

## 10. 구현 순서와 작업량 (한 구현 에이전트 기준)

| 단계 | 내용 | 완료 조건 | 예상 |
|---|---|---|---|
| 1 | `hwp-com-last` 태그 위치 기록(태그 생성은 사용자 승인 후), 워크스페이스에 `andomi-hwpdoc` 뼈대, `rust-version` 1.93.1, `deny.toml` 예외, CI env·검사 단계 | `cargo build -p andomi-hwpdoc`, `cargo deny check` 통과 | 0.5일 |
| 2 | `andomi-docfmt::restyle::classify` + 테스트 | §9.1 docfmt 통과 | 0.25일 |
| 3 | `andomi-hwpdoc` `units`, `write`(문단·표·병합·쪽 나누기·로고), `create` + 테스트 1~5, 7 | 테스트 통과, 샘플 파일 생성 | 1.5일 |
| 4 | `restyle`, `inspect` + 테스트 6, 8, 9 | 테스트 통과 | 0.5일 |
| 5 | spike: `logo.rs` 이동, `file.rs`(대화상자, 경로 검증, 원자적 쓰기), 새 IPC, 삭제 IPC 정리, `Panel` 정리, `mod hwp_com`·`mod tracking` 제외, 창 400×660 | `cargo clippy --workspace -D warnings`, `cargo check --target x86_64-pc-windows-msvc`(§1 #8 환경 변수) | 1일 |
| 6 | docpanel UI 개편, 스텁 갱신, 400×660 배치 검사 | 스텁으로 4개 탭·오류 상태 화면 확인 | 1일 |
| 7 | 문서 갱신: `docs-helper.md` §2·§3·§5.3~5.4·§6·§8·§9, `integration-trial.md` IPC 표, `architecture.md` 공문서 도우미 언급 | 문서와 코드의 IPC 표 일치 | 0.5일 |
| 8 | Windows CI 실행, MSVC 빌드·크기 확인, 오류 수정 | windows-build 통과, 산출물에 샘플 | 0.5일 |
| | 합계 | | **약 5.75일** |

사용자 실기 검증(§9.3)과 그 뒤 COM 코드 삭제(0.5일)는 별도다.

## 11. MSRV 1.93.1 상승 영향

- 워크스페이스 `rust-version`은 모든 멤버 crate(`andomi-api`, `-docfmt`, `-drop`, `-processors`, `-worker`, `-vault`, `apps/desktop`, spike)가 물려받는다. 메타데이터만 바뀌고 코드 변경은 없다.
- CI는 `ci.yml`, `windows-build.yml` 모두 stable(2026-12-15 고정 커밋)을 쓴다. 로컬 rustc는 1.100.1이다. 1.85로 빌드하는 작업이 없어 깨지는 곳이 없다.
- `resolver = "2"`라 MSRV에 따라 의존성 버전이 달라지지 않는다. Cargo.lock 변화는 rhwp 추가분뿐이다.
- `tools/exaone-smoke`는 별도 워크스페이스라 영향이 없다.
- 개발자 PC에 1.93.1보다 낮은 툴체인이 있으면 빌드가 거부된다. `rustup update`로 해결한다.

## 12. 위험과 막히는 조건

| 위험 | 영향 | 대응 | 사용자에게 다시 물을 조건 |
|---|---|---|---|
| Windows MSVC에서 `aws-lc-sys` 빌드 실패 | 설치본을 못 만든다 | `AWS_LC_SYS_PREBUILT_NASM=1`. 그래도 안 되면 CI에 NASM 설치 단계 추가 | 둘 다 안 되면: ureq를 빈 crate로 바꾸는 `[patch]`(유지 부담 큼), rhwp fork, 도입 보류 중 선택 |
| 한글이 rhwp 저장본의 여백·글머리를 다르게 보여 줌 | 서식 검증 실패 | §9.3 사진으로 값 비교 후 `units.rs` 보정 | 보정으로 안 맞으면(예: 한글이 파일을 못 엶) 엔진 교체를 계속할지 |
| 한글이 만든 실제 문서를 열고 저장할 때 손실 | (b) 기능을 못 씀 | `content_loss`로 저장 차단, 원본 보존 | 흔한 공문서 대부분이 차단되면 (b)를 "표지만/새 문서만"으로 줄일지 |
| 설치본 약 +8MB(압축)~+20MB | 배포 크기 | 그대로 둔다 | 허용 한도가 따로 있으면 |
| 문단 수에 비례해 저장이 느림(400블록 약 3.5초, 저사양 미확인) | 기다림 | 배치 모드, "만드는 중…" 표시 | 저사양 PC에서 10초를 넘으면 |
| rhwp 0.9.x API 변경 | 업데이트 시 빌드 깨짐 | `=0.9.2` 고정, 사용 함수는 `write.rs`/`restyle.rs`에만 둔다 | - |
| 공급망(+162 패키지, 암호·PDF·이미지 포함) | 검토 부담 | cargo-deny, 네트워크 경로 금지 검사 | - |
| IJG 표기 의무 | 라이선스 | 설치본 안내문에 한 줄 | 안내문 위치를 바꾸고 싶으면 |

구현을 시작하기 전에 꼭 물어야 할 항목은 없다. 아래는 기본값으로 진행하고 결과 보고에서 확인받는다.

- (b)의 "서식 적용" 범위를 **글머리 기호로 시작하는 본문 문단의 문단·글자 모양 + 선택적 표지**로 정했다. 번호 항목(`1.`, `가.`)과 제목은 포함하지 않는다.
- (b)의 저장 형식은 HWPX 기본, HWP 선택 가능으로 정했다.
- hwp_com.rs 보존은 컴파일 제외 + 태그 방식(§3.4)으로 정했다.
