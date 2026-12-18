# CAL-QA · 바탕화면 달력(CAL-01) 검증 보고 (3차)

## 3차 판정 · 2026-12-18

**달력 변경 승인 가능.** Critical·High 0건. 2차에서 남은 N-1과 N-2는 모의 환경에서 해결을 확인했다. Windows 실기 12항목은 미확인이다.

- `node --check`로 `calendar.js`와 `trial.js`를 검사하고 `git diff --check`를 실행했다. 모두 통과했다.
- Linux Chromium에서 `/tmp/cal-fe-test/test.py`의 모의 IPC 검사를 독립 재실행해 **53/53 통과**했다. 실행 중 스크린샷 저장은 생략했다. 저장 성공 뒤 숨겨지는 재조회 버튼은 DOM 클릭으로 호출해 핸들러만 확인했다. 실행 기록은 임시 파일 `/tmp/qa3-calendar.log`에 있다.
- N-1 해결. Rust `trial.rs`의 `EventTarget::webview_window(label)`과 두 화면의 `WebviewWindow` 구독 대상을 Tauri 2.13.1 `src/manager/mod.rs`의 라벨 비교 규칙과 대조했다. 달력은 `calendar`, 말풍선은 `trial`로 수신 범위를 한정한다. 상대 창으로 보낸 알림은 무시하고 내 창으로 온 변경 알림은 처리한다. 모의 검사에서 저장 안내와 입력 초안도 유지됐다.
- N-2 해결. 한글 조합 중 Esc와 취소 이벤트, 조합 종료 직후 취소 이벤트에서 입력과 대화상자가 유지됐다. 일반 Esc로는 대화상자가 닫혔다. 실제 Windows IME와 WebView2의 이벤트 순서는 실기 항목 5에서 확인한다.
- 3차 범위는 두 화면 수정과 이벤트 호환성이다. 아래 2차 기록은 당시 소스 기준이며 Rust 빌드와 단위 테스트 결과는 2차에 해당한다.

## 2차 검증 기록

- 대상: `develop` 브랜치의 커밋되지 않은 변경(`trial.rs`, `trial_store.rs`, `logic.rs`, `main.rs`, `capabilities/calendar.json`, `ui/calendar.{html,css,js}`, `ui/trial.{html,css,js}`)
- 기준: `docs/calendar.md` 검증 기준 1~5
- 검증일: 2026-12-18 (Linux 호스트, Windows 실기 없음). 소스는 수정하지 않았고 커밋도 하지 않았다.
- 이력: 1차(같은 날) 판정 **수정 필요**. Rust 컴파일 실패, `calendar.js` 없음, 달력 명령·창·권한·이벤트 없음(C-1~3, H-1~3, M-1~2, L-1~2).

### 2차 당시 판정 · 승인 가능 (Windows 실기 점검 조건)

1차 지적 10건이 모두 해결됐다. 형식 검사, Windows 대상 check와 clippy(`-D warnings`), 순수 단위 테스트 12개, 모의 IPC 브라우저 검사 40개가 모두 통과했다. 프런트엔드와 백엔드의 명령 이름, 인자 키, 응답·오류 형식, 이벤트 이름, 권한도 서로 맞는다. Critical과 High는 없다. Medium 1건(N-1, 달력 저장 완료 문구가 바로 지워짐)은 기능을 막지 않지만, 사용자 실기 전에 고치기를 권한다. 창 배치, 실제 IPC, 잠금 타이밍은 Windows 실기에서만 확인할 수 있다.

## 실행한 명령

| 명령 | 결과 |
|---|---|
| `cargo fmt --all -- --check` | 통과 |
| `git diff --check` | 통과 |
| `cargo check --locked --offline --target x86_64-pc-windows-msvc --tests -p andomi-spike-s1s2` (zig cc shim을 PATH에 둠) | 통과. 경고 없음 |
| `cargo clippy` (같은 대상, `--tests`, `-- -D warnings`) | 통과. 경고 없음 |
| 순수 테스트(`/tmp` 임시 크레이트에서 `#[path]`로 `trial_store.rs`, `logic.rs` 포함, 저장소의 `Cargo.lock`으로 오프라인 빌드) | **12 passed**. 신규 5개(`calendar_input_contract`, `calendar_items_are_sorted_and_locked_views_rejected`, `closing_one_window_keeps_the_shared_session`, `calendar_reservation_rejects_locked_and_stale_sessions`, `calendar_sits_right_in_the_work_area_and_shrinks`) 포함. 임시 크레이트는 삭제함 |
| `/tmp/cal-fe-test/test.py` (헤드리스 Chromium, 모의 IPC, PC 시간대 LA) | **40/40 passed** |
| 추가 모의 검사 `/tmp/calqa2-fe/echo.py` (실제 Tauri처럼 달력 저장 시 자기 창에도 변경 이벤트가 오도록 모의) | 저장 완료 문구가 약 20ms 뒤 빈 문자열로 바뀜 → N-1 |
| 재실행(검증 마무리 시점) | 검증 도중 달력과 무관한 작업이 `Cargo.toml`에 `crates/andomi-docfmt`를 추가했다. 이 크레이트에 아직 `src/lib.rs`/`main.rs`가 없어 작업공간 전체의 `cargo check`와 `fmt`가 "no targets specified"로 실패한다. 달력 변경 때문이 아니다. 다만 이 상태로 함께 커밋하면 CI가 실패하므로 커밋 범위를 나눠야 한다 |
| 호스트 `cargo test -p andomi-spike-s1s2` | 실행 불가(호스트에 webkit 개발 라이브러리 없음). 대신 위 순수 테스트로 대체 |

## 연동 계약 점검(프런트엔드 ↔ 백엔드)

| 항목 | 프런트엔드 | 백엔드 | 결과 |
|---|---|---|---|
| 달력 열기 | `trial.js:317` `invoke("calendar_show")`, `"ok"` 확인 | `trial.rs:310` `Result<&'static str>`로 `"ok"` | 일치 |
| 상태 조회 | `calendar.js:110` `calendar_status` | `trial.rs:375` → `View{state,items:[{id,title,startAt}]}` (`unlocked`가 아니면 `"locked"` 오류) | 일치. 단위 테스트가 JSON 키 3개와 `startAt` 이름을 확인 |
| 추가 | `calendar.js:280` `{title, startAt}` | `trial.rs:380` `title: String, start_at: String`. Tauri v2 기본 규칙으로 `startAt`에 대응(기존 `trial_add`와 같은 방식) | 일치 |
| 잠금 | `calendar.js:332` `"ok"` 확인 | `trial.rs:387` `"ok"` | 일치 |
| 오류 형식 | 문자열 코드 비교(`calendar.js:49`, `:101`, `:114`, `:289`) | `Result<_, &'static str>`라서 문자열로 거절됨 | 일치 |
| 이벤트 | `calendar.js:356`, `trial.js:408` `calendar://changed` 구독 | `trial.rs:68-70` 본문 없는 `emit_to` | 이름 일치. 대상 범위는 N-1 참고 |
| 권한 | 달력 창은 `plugin:event|listen/unlisten`만 사용 | `capabilities/calendar.json`: `windows:["calendar"]`, `core:event:allow-listen/unlisten`만 허용. 빌드 산출 `gen/schemas/capabilities.json`에 `calendar`(`local:true`) 반영됨 | 충분. 파일·대화상자·셸·네트워크 권한 없음 |
| 앱 명령 호출 허용 | 달력 창에서 `calendar_*` 호출 | `build.rs`가 앱 ACL 매니페스트를 정의하지 않으므로 Tauri 2.13.1(`webview/mod.rs:2232`)은 로컬 페이지의 앱 명령에 ACL을 적용하지 않음. 실제 차단은 Rust의 라벨+경로 검사(`trial.rs:35` `authorize_calendar`, 기존 `authorize`)가 담당 | 호출 가능. `trial` 창과 같은 구조 |
| 말풍선 권한 | `trial.js`가 새로 `calendar://changed` 구독과 `calendar_show` 호출 | `trial.json`의 listen/unlisten과 앱 명령 무ACL 규칙으로 충분 | 변경 불필요 |
| CSP, 전역 API | `calendar.html`은 외부 스크립트 `calendar.js`만 사용, 인라인 스크립트·외부 URL 없음 | `tauri.conf.json`의 전역 CSP(`script-src 'self'`)와 `withGlobalTauri: true`가 모든 창에 적용 | 문제 없음 |
| 탐색 잠금 | - | `trial.rs:333` `.on_navigation(calendar_local)`(`/calendar.html`만 허용) | 문제 없음 |

## 1차 지적 사항 재확인

| 번호 | 결과 | 근거 |
|---|---|---|
| C-1 컴파일 실패 | 해결 | `run()`이 `windows(...).current()` 사용(`trial.rs:226`). check·clippy 통과 |
| C-2 `calendar.js` 없음 | 해결 | `ui/calendar.js` 357행. 월 격자, 서울 기준 날짜, 시각순 정렬, `textContent` 렌더링, 조합 Enter 차단, 저장 중 중복 방지, 최신 요청만 반영, 잠금 후 늦은 결과 무시. 모의 검사 통과 |
| C-3 명령·창 생성 없음 | 해결 | `calendar_show/status/add/lock`(`trial.rs:310-393`), 등록(`main.rs:454-457`). 창 제목·1000×680·항상 위 끔·크기 조절·기존 창 복원·포커스(`trial.rs:313-352`), 펫이 있는 모니터 작업 영역 오른쪽 배치(`trial.rs:289`, `logic.rs` `calendar()`) |
| H-1 권한 없음 | 해결 | `capabilities/calendar.json` |
| H-2 이벤트 발행 없음 | 해결 | 말풍선의 추가·복원 성공 → `calendar`(`trial.rs:235`), 달력 추가 성공 → `trial`(`trial.rs:369`). 실패 시 보내지 않음(`??` 뒤에 발행) |
| H-3 상태 전이 테스트 없음 | 해결 | `trial_store.rs:538`, `:575`가 한 창 닫기, 두 창 닫기, 중복 예약(`busy`), 생성 중 잠금, 생성 중 폐기, 오래된 `Arc` 거부를 확인 |
| M-1 생성 중 폐기 검사 불완전 | 해결 | 생성 전 `Arc<Store>`를 잡고 생성 후 `check`(`Arc::ptr_eq`, `trial_store.rs:103`)로 비교(`trial.rs:174`, `:343`). 플래그는 `Destroyed`나 생성 실패 때만 내림 |
| M-2 자동 새로고침이 알림을 지움 | 해결 | `trial.js:204` 조용한 새로고침. 진행 중 명령이 있으면 끝난 뒤 다시 실행, 입력 초안 유지(`applyStatus(data, true)`, `trial.js:155`). 모의 검사 통과 |
| L-1 형식 위반 | 해결 | `cargo fmt --check` 통과 |
| L-2 중복 닫기 | 해결 | `main.rs:216`에서 `trial::clear`만 호출 |

## 새 발견 사항

### Critical · High

없음.

### Medium

**N-1. 변경 이벤트가 보낸 창에도 도착해, 달력 저장 완료 문구가 바로 지워짐**
- 근거: 백엔드는 `emit_to(EventTarget::webview_window("trial"|"calendar"))`로 반대 창만 지정한다(`trial.rs:70`). 하지만 두 화면은 전역 `window.__TAURI__.event.listen(...)`으로 구독하고(`calendar.js:356`, `trial.js:408`), 이 함수의 기본 대상은 `Any`다. Tauri 2.13.1의 `match_any_or_filter`(`event/listener.rs:360`)는 `Any` 구독을 대상 필터와 관계없이 통과시킨다. 따라서 명세의 "반대 창에만"이 실제로는 지켜지지 않고 두 창 모두 받는다.
- 실패 시나리오: 달력에서 일정을 저장하면 `calendar.js:286`이 "일정을 저장했어요. (날짜 시각)"을 표시한다. 그런데 자기 이벤트로 `refresh()`가 실행되고, 응답이 오면 `calendar.js:111`이 상태 줄을 빈 문자열로 덮는다. 모의 재현에서 문구가 약 20ms 만에 사라졌다. 사용자는 저장 확인 문구를 볼 수 없다(목록에는 반영됨). 말풍선도 자기 추가·복원 뒤 `trial_status`를 한 번 더 호출한다. 이쪽은 M-2 수정 덕분에 화면에 해는 없다.
- 권고: 구독 시 대상을 자기 창으로 한정한다(예: `listen(name, cb, {target: {kind: "WebviewWindow", label: "calendar"}})` 또는 `getCurrentWebviewWindow().listen`). 또는 `refresh()`가 직전 저장 결과 문구를 지우지 않도록 한다. 기존 모의 검사는 대상 구분을 흉내 내지 않아 이 문제를 잡지 못했다.

### Low

**N-2. 대화상자 `cancel` 이벤트의 `isComposing` 검사는 효과가 없음** — `calendar.js:314`. `cancel`은 일반 `Event`라서 `isComposing` 속성이 없다. 한글 조합 중 Esc를 누르면 조합 취소와 함께 대화상자가 닫히고 입력이 지워질 수 있다. Windows IME 실기에서 확인한다.

**N-3. 말풍선 파일 대화상자가 열린 동안 달력이 350ms 간격으로 계속 재시도함** — `calendar.js:114`. 백업·복원 대화상자가 열린 동안 저장소 세션 잠금이 유지되므로 `calendar_status`가 `busy`를 돌려준다. 그동안 달력은 간격 제한 없이 재조회한다. 기능상 해는 없고, 로그에도 남지 않는다.

## 그 밖의 확인 결과

- 세션·잠금 경합: `calendar_show`는 `current()`와 `reserve_calendar(&store)`(같은 `Arc` 확인), 생성 후 `check`를 거친다. 생성 중 말풍선 잠금, 키 삭제(`trial_ai.rs:100` → `lock_session`), 5분 무입력·세션 상실(`main.rs:217` → `clear`), 트레이 종료(`main.rs:426`)가 일어나면 생성된 창을 파괴하고 `"locked"`를 돌려준다. 생성이 끝났지만 표시 전에 잠기면 `lock_session`의 `dismiss`가 창을 닫는다. 진행 중이던 `calendar_add`는 교체된 이전 `Store`가 `close()`되어 `LOCKED`로 끝난다.
- 잠금 뒤 열린 창: 말풍선 잠금과 키 삭제는 달력을 닫는다(`trial.rs:90-93`). 달력 잠금은 키를 지우고(`AiState::clear`) 저장소를 잠근 뒤 두 창을 닫는다(`trial.rs:387-392`). 무입력·종료는 두 창을 닫는다(`trial.rs:81-86`).
- `require_unlocked`(`trial_store.rs:264`)는 `try_lock`만 쓰므로, `Windows` 뮤텍스를 잡은 상태로 오래 막히지 않는다(파일 대화상자 대기 중에는 `busy`).
- 민감 정보: 새 로그는 고정 문자열(`calendar opened/closed/open failed`)뿐이다. 창 제목은 고정 문자열, 이벤트 본문은 `null`이다. `calendar.js`는 웹 저장소, `innerHTML`, `console`, 외부 URL을 쓰지 않는다. 달력 경로는 AI 모듈을 호출하지 않는다.
- 제목 길이는 UTF-8 바이트로 프런트엔드(`calendar.js:271`)와 Rust(`calendar_input_contract`) 양쪽에서 확인한다. `maxlength`는 제거됐다.

## CI 영향(보고만)

- `.github/workflows/windows-build.yml`: `cargo test -p andomi-spike-s1s2 --release --locked`에는 신규 테스트 5개가 들어간다. 호스트에서 모두 통과했다. Windows 전용 차이는 잠금 파일 `share_mode(0)`인데, 신규 테스트는 다음 `Unlock` 전에 이전 세션을 닫아(`close`/`relock`) 파일 잠금을 풀므로 충돌하지 않을 것으로 본다(실행은 미확인). `tauri build`는 `capabilities/calendar.json`을 자동으로 포함한다.
- `spikes/s1s2/ui-smoke.ps1`: 말풍선(`안도미 · 메뉴`)과 로그 `[trial] opened|closed|open failed`만 검사한다. 새 로그 `[trial] calendar ...`는 기존 정규식과 겹치지 않는다. 달력 창이 없어도 통과하며, 스크립트를 바꿀 필요는 없다. 달력 자동 점검은 CI에 없다.

## 검증 기준 대조

| 기준 | 결과 |
|---|---|
| 1. 잠금 전 직접 호출 거절, 창 하나 | 코드·단위 테스트로 충족(라벨+경로 검사, `unlocked()`, `reserve_calendar`의 `busy`, 기존 창 재사용). Windows 실기 **미확인** |
| 2. 윤년 2월, 6주 달, 연말·연초 이동, 서울 기준 오늘 | 모의 브라우저에서 충족(2028-02 29일, 2026-08 6주, 12월↔1월, LA 시간대에서 서울 날짜 표시). WebView2 실기 **미확인** |
| 3. 역순 저장 후 시각순, 양방향 추가, 백업 복원, 재실행 | 정렬·이벤트·초안 유지는 단위·모의 검사로 충족. 실제 이벤트 전달, 복원 후 달력 갱신, 재실행 후 유지는 Windows 실기 **미확인**. N-1 참고 |
| 4. 빈 제목, 잘못된 시각, 중복 클릭, 취소, 저장 실패, 한글 조합 Enter, HTML 제목 | 모의 검사와 Rust 검증으로 충족. 실제 Windows IME 동작(N-2 포함) **미확인** |
| 5. 한 창 닫기, 두 창 닫기, 잠금, 키 삭제, 5분 무입력, 생성 중 잠금 | 상태 전이는 단위 테스트로 충족, 창 닫기 코드는 검토로 확인. 실제 창 동작과 타이밍은 Windows 실기 **미확인** |

## 사용자용 Windows 실기 점검 목록

가상 일정만 사용한다.

1. 안도미를 눌러 말풍선 → 내 일정에서 잠금을 푼 뒤 **바탕화면 달력 열기**를 누른다. 화면 오른쪽에 ‘안도미 · 바탕화면 달력’ 창이 뜨고 작업표시줄을 가리지 않는지 본다.
2. 버튼을 여러 번 눌러도 달력 창이 하나뿐인지, 최소화한 뒤 다시 누르면 앞으로 나오는지 본다.
3. 달력에서 같은 날에 15:00, 08:00 순서로 두 건을 저장한다. 달력과 말풍선 양쪽에 08:00이 먼저 보이는지 본다. 저장 직후 아래쪽에 "저장했어요" 문구가 보이는지도 적어 둔다(N-1).
4. 말풍선에서 일정을 추가하면 달력에 바로 나타나는지, 달력에서 추가하면 말풍선 목록에 나타나는지 본다. 이때 다른 쪽에 쓰고 있던 글자가 지워지지 않아야 한다.
5. 한글로 제목을 입력하다 Enter를 누르면 한 건만 저장되는지, 조합 중 Esc를 누르면 어떻게 되는지 본다.
6. 이전 달·다음 달·오늘 버튼으로 12월↔1월, 2028년 2월(29일)을 확인하고, 오늘 표시가 한국 날짜와 같은지 본다.
7. 말풍선만 닫아도 달력에서 계속 저장되는지, 달력만 닫아도 말풍선에서 계속 쓸 수 있는지 본다.
8. 달력의 **잠금**을 누르면 달력과 말풍선이 모두 닫히고, 다시 열 때 암호와 개인 키를 새로 요구하는지 본다.
9. 말풍선에서 잠그거나 개인 키를 지우면 달력이 닫히는지 본다.
10. 5분 동안 마우스·키보드를 쓰지 않으면 두 창이 모두 닫히는지 본다.
11. 안도미를 종료했다가 다시 실행하고 잠금을 풀었을 때 저장한 일정이 남아 있는지 본다.
12. 트레이 메뉴의 로그 폴더에서 `spike-log.txt`를 열어, 일정 제목이 기록되지 않았는지 확인한다.
