# QA 검토 R3 — 공문서 도우미 엔진 교체(한글 COM → rhwp)

검토 대상: HEAD `37fb9de` 이후 커밋되지 않은 변경 전체(`git diff`와 새 파일 `crates/andomi-hwpdoc/`, `crates/andomi-docfmt/src/restyle.rs`, `spikes/s1s2/src-tauri/src/docs_helper/{file.rs,logo.rs}`). 명세는 `docs/design/rhwp-migration.md`의 §0, §1, §5를 보고 나머지는 필요한 곳만 대조했다. 코드는 수정하지 않았다. 빌드와 테스트는 PM 담당이라 다시 돌리지 않았다.

## 요약

- Critical: 없음
- High: 없음
- Medium: 2건(작은 화면에서 저장 버튼이 잘림, IJG 출처 문구가 일반 시험용 Setup 배포물에 없음)
- Low: 7건

## 확인한 항목(문제 없음)

| 항목 | 결과 |
|---|---|
| 원본 덮어쓰기 금지 | `docs_file_save`가 대화상자 결과에 확장자를 붙인 **뒤** `same_file`로 비교한다(docs_helper.rs:405-409). `canonicalize`를 쓰고, 대상이 아직 없으면 부모 폴더를 canonicalize해 파일 이름을 붙인다. Windows에서는 소문자로 바꿔 비교한다. `.`·대소문자 테스트가 있다. 원본은 열 때 한 번만 읽는다(`Opened.bytes`) |
| 원자적 쓰기 | `NamedTempFile::new_in(대상 폴더)` → `sync_all` → `persist`. 실패하면 `save_failed`를 돌려주고 임시 파일은 지운다 |
| 크기·확장자 | 열기: 확장자 `hwp`/`hwpx`(대소문자 무시), `symlink_metadata().is_file()`, 50MB(file.rs:77-92). 엔진 쪽 `open`에서 바이트 길이를 한 번 더 확인한다(lib.rs:80). 로고는 2MB, 4096px, 재분석 지점(reparse point)을 거부한다 |
| content_loss | `export_*_with_report`의 `content_loss()`가 비어 있지 않으면 바이트를 돌려주지 않고 `ContentLoss`. `file::write`보다 앞이라 디스크에 쓰지 않는다(lib.rs:110-113) |
| 경로 노출 | UI와 상태 이벤트에는 `file_name`만 보낸다(`name`, `status()`). 로그에 경로를 쓰는 코드가 없다 |
| 패닉 | rhwp 호출과 대화상자는 모두 `spawn_blocking` 안에서 돈다. 패닉은 `JoinError` → `save_failed`로 바뀐다(release는 unwind). 인덱싱은 미리 구한 범위 안에서만 한다 |
| 네트워크 | rhwp 0.9.2 소스 기준으로 `ureq` 호출은 `renderer/native_webfonts.rs` 한 곳뿐이다. 이를 부르는 곳은 rhwp CLI(`cli/outputs`)뿐이고 `DocumentCore`에서는 부르지 않는다. 앱 코드는 `DocumentCore`와 `model`만 쓴다. CI 검사(`native_webfonts\|rhwp::renderer`)는 별칭·중괄호 import를 써도 `native_webfonts`라는 글자가 남으므로 이 진입점을 잡는다 |
| 공급망 | `rhwp = { version = "=0.9.2", default-features = false }`. deny.toml 예외는 `rhwp-jpeg-encoder`, `rhwp-zune-jpeg`의 IJG 2건뿐이다. MSRV는 1.85 → 1.93.1이고 CI는 stable 고정 툴체인이다(설계 §11과 일치). `is_multiple_of` 변경은 새 clippy 대응이다 |
| 키 잠금·invalid_key | `docs_show`는 키가 없으면 `invalid_key`를 돌려준다(docs_helper.rs:133). `docs_ai_preview`도 키를 확인한다. 잠금·무입력·창 닫기 때 `revoke()`가 `opened`를 비운다(테스트 있음). `blocking()`과 `still()`이 세션이 바뀐 뒤의 결과를 버린다 |
| AI 전송 확인 | `docs_ai_preview` → 확인 창(전송 내용 전체, 남은 시간) → `docs_ai_send(previewId, confirmed)` → `PreviewStore::take`로 한 번만 소비. 이 흐름은 바뀌지 않았다. 한글 선택 영역을 함께 보내던 기능만 빠졌다(`None`) |

## 발견 사항

| ID | 심각도 | 파일:줄 | 내용 | 권고 |
|---|---|---|---|---|
| M1 | Medium | spikes/s1s2/src-tauri/src/docs_helper.rs:158, ui/docpanel.css(`#content { overflow:hidden }`, `#md-text { height:260px }`) | 창이 400×660 논리 px로 고정되어 있다(`resizable(false)`, 작업 영역 기준으로 줄이지 않고 `center()`만 함). 내용 영역은 `overflow:hidden`이다. 1366×768 화면을 125% 배율로 쓰면 작업 영역이 약 575px라 창 아래가 화면 밖으로 나간다. 새 문서 탭에서는 260px 입력란, 검사 결과(최대 96px), 표지 체크, 저장 버튼 순이라 **[새 HWPX로 저장…] 버튼이 가장 먼저 잘린다**. 규칙 경고(`#rules-note`)가 보이면 100%에서도 여유가 거의 없다. 예전 tracking 경로에 있던 작업 영역 맞춤이 같이 빠졌다 | 창 높이를 `min(660, 작업 영역)`으로 맞춘다. 입력란은 고정 높이 대신 `flex:1; min-height` 정도로 두거나 `#content`를 `overflow:auto`로 둔다. 체크리스트 14e(배율 100/125/150%)로 실기 확인한다 |
| M2 | Medium | .github/workflows/windows-build.yml:167-171 | IJG 출처 문구("this software is based in part on the work of the Independent JPEG Group")를 `spike-s1s2`의 **MSIX zip README**에만 넣었다. README에도 적혀 있듯 일반 시험은 별도 `Andomi-Windows-x64-Setup` 배포물로 하는데, 여기에는 문구가 없고 설치된 앱 안에도 없다. deny.toml 주석이 말하는 "배포 문서에 출처 문구 필요"를 채우지 못한다 | Setup ZIP/설치본(예: 설치 폴더의 THIRD-PARTY 또는 앱 정보 화면)에도 같은 문구를 넣는다 |
| L1 | Low | spikes/s1s2/src-tauri/src/docs_helper.rs:339-345 | `docs_md_save`(새 문서)는 열어 둔 원본과 비교하지 않는다. 사용자가 저장 대화상자에서 (b)에서 연 원본을 고르고 덮어쓰기 확인을 누르면 원본이 새 문서로 바뀐다. "원본은 한 번 읽기만 한다"는 설계 취지와 어긋난다 | `opened`가 있으면 같은 `same_file` 검사를 한 줄 추가한다 |
| L2 | Low | .github/workflows/ci.yml:43 | 검사 범위가 `crates/andomi-hwpdoc`과 `spikes/s1s2/src-tauri/src` 두 곳뿐이다. 나중에 다른 crate가 rhwp를 쓰면 잡지 못한다. 단계 이름의 "rg"와 달리 실제로는 `grep`이다(동작은 같음) | 저장소 전체(`--include='*.rs'`, docs 제외)로 넓힌다 |
| L3 | Low | crates/andomi-hwpdoc/src/tests.rs | `content_loss`로 저장을 거부하는 경로에 테스트가 없다(크기 초과는 있음). 거부는 핵심 안전 장치다 | 손실 보고가 나오는 표본이 없으면 `save()`의 판정을 작은 함수로 떼어 단위 테스트한다 |
| L4 | Low | crates/andomi-hwpdoc/src/lib.rs:79-84 | 50MB 제한은 압축된 크기 기준이다. HWPX(zip)의 압축 해제 크기나 HWP 내부 스트림 크기는 rhwp에 맡긴다. 압축 폭탄이면 메모리 부족으로 앱이 종료될 수 있다(`catch_unwind`로 막을 수 없음). 사용자가 직접 고른 파일이라 영향은 자기 앱 종료에 그친다 | 위험 수용으로 문서화하거나, HWPX이면 zip 항목의 압축 해제 크기 합계를 먼저 확인한다 |
| L5 | Low | spikes/s1s2/src-tauri/src/docs_helper/file.rs:94-100 | 저장 대상이 한글에서 열려 있으면(잠김) `persist`가 실패하는데, 사용자에게는 일반 `save_failed`만 보인다 | 오류 문구에 "같은 이름의 파일이 열려 있으면 닫고 다시 저장" 안내를 추가한다 |
| L6 | Low | spikes/s1s2/src-tauri/src/docs_helper.rs:282-303 | `blocking()`에는 시간 제한이 없다. 문단이 많은 큰 문서(설계 §1 #14: 500문단 5.3초, 비례해 증가)에서 restyle이 오래 걸리는 동안 5분 무입력 잠금이 걸리면, 끝난 결과를 `locked`로 버린다. 주석의 "timeout"은 무입력 잠금을 가리킨다 | 처리 중에는 무입력 타이머를 멈추거나, 주석을 실제 동작에 맞게 고친다 |
| L7 | Low | spikes/s1s2/src-tauri/src/docs_helper/tracking.rs, hwp_com.rs | `mod` 선언을 지워 두 파일이 더 이상 컴파일되지 않는다. 설계 §3.4대로 남겨 두는 것이지만, 컴파일되지 않는 코드는 실기 검증 뒤 되살릴 때 깨져 있을 수 있다 | 삭제 시점(실기 통과 후)을 이슈로 정해 두고 그대로 둔다. 별도 조치는 필요 없다 |

참고(결함 아님)
- `same_file`은 canonicalize와 소문자 비교로 경로를 정규화한다. 하드 링크처럼 경로 문자열이 다른 같은 파일은 구별하지 못한다. 다만 `persist`는 대상 디렉터리 항목만 바꾸므로 다른 링크의 원본 내용은 바뀌지 않는다.
- `inspect`는 형식을 확장자가 아니라 내용(`PK` 시작 여부)으로 정한다. 확장자가 `.hwp`인 HWPX도 HWPX로 다룬다. 저장 형식은 사용자가 고른다.

## 승인 여부

**조건부 승인.** Critical/High는 없다. 파일 안전(원본 보호, 원자적 쓰기, 크기·확장자 검사, content_loss 차단), 네트워크 차단, 키 잠금, AI 전송 전 확인은 설계대로 지켜진다. Windows 시험판 배포 전에 M1(작은 화면에서 저장 버튼 잘림)과 M2(IJG 문구 누락)를 고치기를 권한다. L1은 한 줄 수정이라 함께 처리하면 좋다. 나머지 Low는 후속 처리로 충분하다.

## 조치 결과 (PM 확인, 2026-12-19)
- M1 수정: `logic::docpanel(screen)`로 작업 영역에 맞춰 창을 줄이고, 창이 작으면 `#content`를 세로 스크롤함. 테스트 `docpanel_fits_above_the_taskbar` 추가.
- M2 수정: `THIRD_PARTY_NOTICES.txt`(rhwp MIT 고지와 IJG 문구)를 `bundle.resources`로 Setup에 포함함.
- L1 수정: `docs_md_save`도 열어 둔 원본과 `same_file`로 비교함.
- 나머지 Low는 이번에 고치지 않음.
- 재검증: fmt, `cargo test`(hwpdoc 10/10 포함), `cargo deny check`, Windows 대상 clippy, 모의 IPC 66/66 모두 통과.
