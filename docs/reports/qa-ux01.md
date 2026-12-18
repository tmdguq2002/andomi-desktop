# QA-UX-01 · 통합 시험판 사용자 요청 3건(UX-CHANGE-01) 검증 보고

## 판정 · 2026-12-18

**조건부 승인 가능.** Critical과 High는 0건, Medium 3건, Low 5건이다. 코드와 설치 훅이 명세(`docs/ux-change-01.md`, `architecture.md` §8.4.1·§10.2·§10.3, `integration-trial.md`)와 맞는다. 키가 로그, 화면, IPC 응답, 웹 저장소에 남지 않는 것도 확인했다. Medium M-1(달력 잠금 버튼 안내 문구)과 M-3(README의 인계 안내)은 사용자가 "잠그거나 종료하면 키가 지워진다"고 믿게 만든다. 사용자에게 배포하기 전에 고쳐야 한다. M-2는 핵심 업그레이드 경로를 CI가 검사하지 않는다는 공백이다. Windows 실기에서 확인하거나 CI 검사를 보강해야 한다.

- 대상: `develop`(HEAD `9eb3037`)의 커밋되지 않은 변경 13개 파일과 신규 `docs/ux-change-01.md`. `.claude/`는 제외했다. 직전 커밋 `9eb3037`(CI-FIX)도 함께 검토했다.
- 환경: Linux 호스트. Windows 러너와 실기는 없다. 소스는 수정하지 않았고 커밋도 하지 않았다. 비교 기준선은 `git worktree add --detach /tmp/qa-base HEAD`로 만들었고 검증 후 제거했다. 작업 트리 상태는 검증 전과 같다.
- 확인한 사용자 요구
  1. 바탕화면 바로가기 "안도미": `productName`을 `"안도미"`로 바꿨다. `mainBinaryName`과 `identifier`는 유지했다. 바로가기 이름이 `${PRODUCTNAME}`에서 나오는 것은 Tauri 2.13.1 템플릿으로 확인했다.
  2. "개인 API 키 발급받으러 가기": 링크 모양의 `<button type="button">`을 쓴다. 인자 없는 `exaone_open_guide`가 Rust 상수 `GUIDE_URL`(`https://docs.exaone.ai/ko/docs/overview`)만 `ShellExecuteW`로 연다. 화면에서 URL을 넘길 경로가 없다.
  3. 자격 증명 관리자 저장: `CredentialStore`가 대상 `kr.or.auc.andomi.spike-s1s2/exaone-api-key`에 `CRED_TYPE_GENERIC`, `CRED_PERSIST_LOCAL_MACHINE`으로 저장한다. 재실행하면 자동으로 불러오고 설정의 키 삭제로 지운다.

## 실행한 명령

| 명령 | 결과 |
|---|---|
| `cargo fmt --all -- --check` | 통과 |
| `git diff --check` | 통과 |
| `cargo test --offline --locked` (저장소 루트, `default-members`) | 통과. andomi-api 41+41, docfmt 14, drop 2, processors 1, vault 5, worker 10. 실패 0 |
| `cargo test -p andomi-spike-s1s2` (Linux 호스트) | 실행 불가. 호스트에 `pkg-config`와 glib/webkit 개발 라이브러리가 없어 `glib-sys` 빌드 스크립트가 실패한다. 이전 QA와 같은 제약이다. CI(`ci.yml` Linux `--workspace`, `windows-build.yml` Windows `-p andomi-spike-s1s2`)에서는 실행된다 |
| 대체 단위 테스트: `trial_ai.rs`에서 Tauri 의존 부분(명령 함수, `probe`/`send`/`transmit`, `Fault::report`)만 제거한 임시 크레이트 `/tmp/qa-ux01-unit`(serde_json, zeroize만 사용, 오프라인) | **8/8 통과**: `key_session_and_confirmation`, `saved_key_survives_restart_and_lock`, `credential_failures_keep_the_previous_state`, `invalid_stored_value_counts_as_none`, `credential_target_matches_identifier_and_uninstaller`(실제 `tauri.conf.json`과 `installer-hooks.nsh`를 읽음), `only_the_confirmed_question_is_sent`, `document_limits_are_separate`, `limited_replies`. Windows 전용 `credential_manager_round_trip`은 미실행 |
| `cargo check --offline --locked --target x86_64-pc-windows-msvc -p andomi-spike-s1s2 --tests` | 통과. 경고 없음 |
| `cargo clippy` 같은 대상, `--tests`와 테스트 제외 두 경우, `-- -D warnings` | 둘 다 통과 |
| `node --check` (`ui/*.js`, `dev/*.js` 전체) | 통과 |
| `/tmp/fe-ux01/trial_test.py` (경로만 바꾼 복사본, 헤드리스 Chromium, 모의 IPC) | 현재 **81/81 통과**. 변경 전 코드에서는 15 통과·14 실패 후 중단(새 문구와 `saved`를 기대하므로 당연하다) |
| `/tmp/fe-ux01/cal_test.py` | 현재 **53/53 통과**. 변경 전 코드에서는 46 통과 후 trial 화면 단계에서 중단(같은 이유) |
| `/tmp/fe-ux01/ofc_test.py` | 현재 62 통과·2 실패·중단. **변경 전 코드에서도 똑같이** 62 통과·2 실패·같은 줄(205)에서 중단. 실패 항목도 같다(`revert write:true`, `send once`). 결과 차이는 무작위 미리보기 ID뿐 |
| `/tmp/qa-ofc-check/fe2.py` (OFC QA 때 쓴 하네스, 경로만 바꿈) | 현재 **78/78 통과**, 변경 전 78/78 통과 |
| `/tmp/qa-ofc-check/entry.py`의 `session`을 `saved`로 바꾼 사본 | 통과. 키 없음은 `#docs-local`, 키 저장됨은 `#docs`에서 `docs_show` 1회 호출 |

**문서 패널 하네스 판정: 하네스가 낡은 것이고 회귀는 아니다.** FE가 실행한 `/tmp/fe-ux01/ofc_test.py`는 OFC QA 이전 버전(`/tmp/ofc-fe/test.py`)에서 크롬 경로만 바꾼 것이다. OFC QA는 이 하네스를 세 군데 고친 `fe2.py`로 78개를 통과시켰다. 고친 내용은 `revertExact` 설정과 되돌리기 재시도 추가, `send once` 검사 전 이전 `docs_ai_send` 호출 기록 비우기, `#md-text` 입력 전 `#tab-md` 클릭이다. `fe2.py`는 변경 전후 모두 78/78이다. 따라서 "변경 전후 동일" 보고는 사실이고, 2건 실패와 중단은 하네스 결함이다.

## 결함

### Medium

**M-1. 달력 잠금 버튼이 아직 "개인 키 삭제"라고 안내한다**
- 위치: `spikes/s1s2/ui/calendar.html:20` (`title="개인 키를 지우고 안도미와 달력의 일정을 잠급니다"`, `aria-label="일정 잠금 및 개인 키 삭제"`). 관련 주석 `spikes/s1s2/src-tauri/src/trial.rs:386`(`/// Deletes the personal key, ...`)
- 근거: 이번 변경 뒤 `calendar_lock` → `lock_session` → `AiState::clear()`는 메모리 캐시만 비운다. 자격 증명은 남는다(`saved_key_survives_restart_and_lock` 테스트와 §10.2). 말풍선 잠금 버튼은 `잠금 · 키 지우기`를 `잠금`으로 바꿨지만 달력 버튼은 바뀌지 않았다. 마우스를 올리거나 화면 읽기 프로그램을 쓰는 사용자는 PC를 넘기기 전에 달력에서 잠그면 키가 지워진다고 믿을 수 있다. UX-CHANGE-01 §2·§4 영향 파일 목록에도 이 파일이 빠져 있다.
- 권장: `title="안도미와 달력의 일정을 잠급니다. 저장된 키는 유지됩니다"`, `aria-label="일정 잠금"`으로 바꾸고 `trial.rs:386` 주석도 "drops the cached key"로 고친다. `cal_test.py`에 문구 검사를 추가한다.

**M-2. 실제 이전 설치를 제거하는 업그레이드 경로를 CI가 검사하지 않는다**
- 위치: `.github/workflows/windows-build.yml:260-282`, `spikes/s1s2/src-tauri/installer-hooks.nsh:51-79`
- 근거: CI의 가짜 이전 설치는 `uninstall.exe`가 없는 경우만 만든다. 그래서 `${FileExists}`가 거짓이 되고 레지스트리 키 삭제와 Run 값·바로가기 삭제만 검사된다. 사용자 PC에서 실제로 일어나는 경로는 검사되지 않는다. 실제 이전 `uninstall.exe`를 `ExecWait '"…" /S _?=<dir>'`로 실행하고, 실행 중인 이전 앱을 재시작 관리자로 종료하고, exit 0을 확인한 뒤 `uninstall.exe`와 폴더를 지우는 경로다. 요구 1의 가장 큰 위험(이중 설치·이중 자동 실행)이 이 경로에 있다. 코드 검토로는 다음을 확인했다. 따옴표 제거 매크로는 Tauri가 기록하는 `"$INSTDIR\uninstall.exe"`, `"$INSTDIR"` 형식과 맞는다. `_?=`는 마지막 인자이며 따옴표가 없다. `/DELETEAPPDATA`를 넘기지 않는다. 실패 시 이전 키를 남긴다. 실제 실행 결과는 **미확인**이다.
- 권장: CI에서 `productName`만 `AndomiSpikeS1S2`로 덮어쓴 NSIS를 한 번 더 번들한다(`--config '{"productName":"AndomiSpikeS1S2"}'`, 같은 `target/release` exe 재사용). 이 설치본을 설치·실행한 뒤 새 Setup을 무인자로 실행하고 다음을 검사한다. 이전 제거 키, `%LOCALAPPDATA%\AndomiSpikeS1S2`, 이전 바로가기·Run 값이 모두 없어야 한다. 프로세스는 1개여야 한다. `%LOCALAPPDATA%\kr.or.auc.andomi.spike-s1s2`는 남아 있어야 한다. 보강하지 않으면 QA 실기 항목 1을 차단 조건으로 둔다.

**M-3. README의 키 안내가 반대로 바뀌었다(DOC-UX-01 미반영)**
- 위치: `README.md:14-15`(`AndomiSpikeS1S2` 바로가기·제거 이름), `README.md:28`("앱을 실행할 때마다 키를 입력합니다… **잠금 · 키 지우기**, 5분 무입력 또는 앱 종료 시 키가 해제됩니다. 자리를 넘길 때는 안도미를 완전히 종료하세요."), `docs/test-checklist.md:90`과 항목 9~12
- 근거: DOC-UX-01은 별도 작업이지만, 이번 변경을 그대로 배포하면 README의 인계 절차("완전히 종료")로는 키가 지워지지 않는다. 키는 Windows 계정에 남아 다음 사용자가 쓸 수 있다. 보안 안내가 틀린 상태다.
- 권장: 이 변경과 같은 배포에 DOC-UX-01을 포함한다. 인계 전 **설정 > 키 삭제**, 제거할 때 **앱 데이터 삭제** 선택을 README 상단 가까이에 둔다.

### Low

**L-1. CI가 제거 완료를 제거 키 삭제 시점으로 판단해 자격 증명 검사가 시간에 의존한다**
- 위치: `.github/workflows/windows-build.yml:229-232`(`Wait-Removed`), `:304-319`
- 근거: Tauri 2.13.1 `installer.nsi`의 `Section Uninstall` 순서는 `DeleteRegKey ${UNINSTKEY}` → Run 값 삭제 → `$DeleteAppDataCheckboxState = 1`이면 `RmDir /r $LOCALAPPDATA\${BUNDLEID}` → `NSIS_HOOK_POSTUNINSTALL`(CredDeleteW)이다. `Wait-Removed`는 제거 키가 사라지면 2초만 더 기다린다. `/DELETEAPPDATA` 경우에는 WebView2 데이터 삭제가 2초를 넘기면 "left the saved key"로 잘못 실패할 수 있다(간헐 실패). 일반 제거의 "kept" 검사도 원칙적으로 시간에 의존한다.
- 권장: 제거 프로그램 프로세스가 끝날 때까지 기다린다. NSIS는 `%TEMP%\~nsuA.tmp\Un_A.exe`로 자신을 다시 실행하므로 `Wait-Process -Name Un_A -Timeout 60`를 쓴다. 아니면 삭제 검사에서 `Test-Credential`이 거짓이 될 때까지 최대 30초 반복한다.

**L-2. 키 삭제 실패 때 안내가 "저장하거나 확인하지 못했습니다"뿐이다**
- 위치: `spikes/s1s2/ui/trial.js:21`(`credential_error` 문구), `:371-376`
- 근거: `exaone_key_delete`는 일정을 먼저 잠근 뒤 `CredDeleteW`를 호출한다. 삭제에 실패하면 키는 남지만 화면은 "확인 필요"와 저장·확인 실패 문구만 보여 준다. 인계 중인 사용자가 키가 남았다는 사실을 놓칠 수 있다. "상태 다시 확인"을 누르면 `이 PC에 저장됨`이 다시 보이므로 알아낼 방법은 있다.
- 권장: 삭제 경로에서만 "키를 삭제하지 못했습니다. 키가 이 PC에 남아 있을 수 있으니 다시 시도하세요."를 쓴다. 명세 §3 표에 행을 추가한다.

**L-3. 자격 증명 읽기 실패가 달력·문서 도우미에서 `invalid_key`로 바뀐다**
- 위치: `spikes/s1s2/src-tauri/src/trial_ai.rs:251-256`(`has_key`가 읽기 오류를 `false`로 바꿈), 호출부 `trial.rs:229, 315, 359`, `docs_helper.rs:231, 482`
- 근거: 명세대로 AI 요청(`begin`)과 `exaone_key_status`는 `credential_error`를 돌려준다. 반면 달력 열기·일정 명령·문서 도우미는 같은 상황에서 `invalid_key`를 돌려준다. 그래서 "키를 등록하세요"(`calendar.js:12`)나 키 없음 상태가 보인다. 사용자가 이미 저장된 키를 다시 등록하려 할 수 있다. 안전 측(기능 차단)이라 Low다.
- 권장: `has_key`를 `Result<bool, Fault>`로 바꾸거나 호출부에서 `credential_error`를 구분한다. 당장 고치지 않으면 명세에 이 동작을 기록한다.

**L-4. §10.2의 재설치 설명이 Tauri 동작과 일부 다르다**
- 위치: `docs/architecture.md` §10.2 "제거(uninstall)" 항목("Tauri가 이전 제거 프로그램을 `/P`로 실행할 때")
- 근거: `pages/reinstall.nsh`(2.13.1)는 대화형 재설치에서 이전 제거 프로그램을 `/P` 없이 실행한다. 이때 앱 데이터 삭제 확인란이 있는 확인 페이지가 보인다. `/P`는 설치 관리자가 passive일 때만 붙는다. 무인자 더블클릭은 훅이 passive로 바꾼다. `/S` 재설치는 재설치 페이지를 건너뛰어 제거 프로그램을 실행하지 않는다. 대화형 경로에서 사용자가 확인란을 직접 고르지 않으면 키가 유지된다는 결론은 맞다.
- 권장: 문장을 "passive(`/P`)·무인 재설치는 확인란 없이 실행되어 키가 유지되고, 대화형 재설치에서 사용자가 앱 데이터 삭제를 고르면 키도 지워진다"로 고친다.

**L-5. 문서 패널 회귀 하네스가 두 벌로 나뉘어 있다**
- 위치: `/tmp/fe-ux01/ofc_test.py`(낡음), `/tmp/qa-ofc-check/fe2.py`(OFC QA에서 고침)
- 근거: FE가 낡은 사본을 써서 62/64와 중단을 "변경 전후 동일"로 보고했다. 회귀를 판정하는 기준선이 흔들린다.
- 권장: `fe2.py`를 기준 하네스로 정해 저장소 밖 공용 위치나 `spikes/s1s2/dev/`에 둔다. 낡은 사본은 폐기한다.

## 중점 점검 결과

### 1. 보안

| 항목 | 결과 |
|---|---|
| 로그 | `Fault::report`는 `"{event} (error {number})"`만 기록한다. 사건 이름 3종(`credential read/write/delete failed`)과 Win32 번호뿐이며 키와 대상 이름은 없다. `Fault`의 `Debug`에도 키가 없다 |
| IPC 응답 | `exaone_key_*`는 `none`/`saved`/오류 코드만 반환한다. 키를 조회하는 명령은 없다. `finish`가 키가 들어 있는 응답을 `invalid_response`로 바꾼다. `validate_input`은 키가 들어 있는 메시지를 거부한다 |
| 화면·웹 저장소 | 입력란은 `type=password`이고 요청 전에 `clearInputs()`로 비운다(하네스 "save: key input empty right after request"). `localStorage`와 `sessionStorage`는 비어 있다(하네스 "no web storage") |
| 메모리 | 입력 `String`, 캐시, `CredReadW` 결과를 `Zeroizing`으로 감싼다. 읽기 블롭은 복사 후 `zeroize()`하고 `CredFree`한다. 쓰기용 블롭 복사본도 `Zeroizing<Vec<u8>>`이다. `CredFree`에 넘기기 전 블롭 쓰기는 호출자 소유 버퍼라 허용된다 |
| `CredReadW` | `PCWSTR`(NUL 종료 UTF-16 대상), `CRED_TYPE_GENERIC`, flags `None`(0), `&mut *mut CREDENTIALW`. 성공 시 null 검사 후 `CredentialBlobSize`바이트만 읽는다. 크기 0이나 null 블롭이면 빈 문자열이 되어 검증에서 `none`이 된다. UTF-8이 아닌 값(예: `cmdkey`가 저장한 UTF-16 암호)은 빈 값이나 NUL이 섞인 값이 되어 `none`이 된다. `ERROR_NOT_FOUND`(1168)는 `Ok(None)`이다. HRESULT `0x8007xxxx`를 Win32 번호로 바꾸는 처리도 맞다 |
| `CredWriteW` | `Type=GENERIC`, `TargetName`(가변 복사본), `UserName="EXAONE"`, `Persist=LOCAL_MACHINE`, flags 0이다. 블롭은 최대 1024바이트로 `CRED_MAX_CREDENTIAL_BLOB_SIZE`(5×512)보다 작다. 모든 포인터가 호출보다 오래 산다 |
| `CredDeleteW` | 같은 대상과 유형이다. `ERROR_NOT_FOUND`는 성공으로 처리한다. `delete()`는 세션 잠금을 잡은 채 캐시를 비우고 세대를 올린 뒤 삭제하므로, 동시에 실행된 `load`가 지워지는 값을 다시 캐시하지 못한다 |
| 대상 이름 일치 | Rust `TARGET`, `tauri.conf.json`의 `identifier` + `/exaone-api-key`, NSIS `${BUNDLEID}/exaone-api-key`, CI `$cred`가 모두 같다. 단위 테스트로도 고정했다 |
| 안내 URL | `exaone_open_guide`는 인자가 없고 `GUIDE_URL` 상수만 사용한다. 화면에는 `<a href>`가 없다. `#address`는 선택 가능한 텍스트일 뿐이다. 하네스에서 WebView가 이동하지 않았다. opener·shell 플러그인과 capability 변경은 없다 |
| 저장 실패 | 메모리로 대신 저장하지 않는다. 쓰기에 실패해도 이전 키가 유지된다(테스트 확인) |
| 남은 위험(설계상 수용) | 잠금과 무입력은 이제 키 사용을 막지 못한다. `has_key()`가 문서 도우미 상태 조회 때도 캐시를 다시 채우므로, 잠금 직후에도 키가 다시 메모리에 올라온다. §10.2의 "같은 계정 프로세스는 읽을 수 있음"과 같은 수준의 위험이며 명세가 수용했다 |

### 2. NSIS 훅(Tauri CLI 2.13.1 템플릿 대조)

공개 저장소 태그 `tauri-cli-v2.13.1`의 `crates/tauri-bundler/src/bundle/windows/nsis/installer.nsi`, `includes/process.nsh`, `includes/pages/reinstall.nsh`, `includes/pages/uninstall-confirm.nsh`, `mod.rs`를 내려받아 대조했다(사본 `/tmp/qa-ux01-nsis/`). 로컬 cargo registry에는 tauri-bundler 소스가 없었다.

- 이름이 모두 실제로 있다. `NSIS_HOOK_PREINSTALL`(`Section Install`, `SetOutPath $INSTDIR` 직후, 새 경로 `CheckIfAppIsRunning` 전), `NSIS_HOOK_POSTUNINSTALL`(앱 데이터 삭제 뒤), `${BUNDLEID}`, `${PRODUCTNAME}`, `${MAINBINARYNAME}`, `$UpdateMode`(installer.nsi `Var`), `$DeleteAppDataCheckboxState`(uninstall-confirm.nsh `Var`)를 확인했다. 훅 파일은 49행에서 포함되고 정의는 그 아래에 있다. 하지만 훅은 매크로 본문 안에서만 이 이름을 쓰고 매크로는 삽입 위치(정의 뒤)에서 펼쳐지므로 문제없다.
- POSTUNINSTALL 조건은 템플릿의 앱 데이터 삭제 조건과 같다(`$DeleteAppDataCheckboxState = 1`, `$UpdateMode <> 1`). 업데이터 `/UPDATE`, 일반 `/S`·`/P` 제거, 같은 버전 `/S` 재설치(재설치 페이지 생략)에서는 키가 지워지지 않는다. `System::Call 'advapi32::CredDeleteW(w …, i 1, i 0) i .r0'`의 인자 형식이 맞다. 템플릿은 x64에서 `Unicode true`라 `w`가 맞다.
- PREINSTALL은 `/DELETEAPPDATA` 없이 `/S _?=<dir>`로만 실행한다. 일정 저장소(`%LOCALAPPDATA%\<identifier>`)는 지우지 않는다. 이전 제거 프로그램은 `/S`이므로 `CheckIfAppIsRunning`의 `IfSilent kill`을 거쳐 이전 exe만 `RmShutdown`한다. 결과가 정확히 `"0"`일 때만 `uninstall.exe`와 빈 폴더를 지운다. 이전 제거 키는 `uninstall.exe`가 없을 때만 지운다. 명세보다 보수적이며 의도한 차이다. 이전 이름의 Run 값과 바로가기는 항상 지운다. 이전 설치가 없으면 모든 명령이 아무 일도 하지 않는다.
- ASCII: 훅 파일 전체가 ASCII다(단위 테스트 `hooks.is_ascii()`). 기존 오류 문구 "Could not register Andomi for sign-in."도 유지됐다.

### 3. CI 워크플로

- 새 검사가 실제로 실패할 수 있는지 확인했다. 이전 설치 정리 3종은 throw로 끝난다. `Test-Credential`은 `Target:` 줄이 있을 때만 참이다. 일치하는 항목이 없을 때 출력되는 "Currently stored credentials for …"와 "* NONE *"는 패턴에 맞지 않으므로 항상 통과하지 않는다. 가짜 키를 저장할 때는 `$LASTEXITCODE`를 `Test-Credential` 실행 전에 평가한다. 설치 폴더가 `%LOCALAPPDATA%\안도미`인지 검사하는 항목이 추가됐다.
- 기존 검사는 약해지지 않았다. 무인자 설치, 자동 실행 1개, `/S` 설치·제거, 바로가기 대상, Run 값 이름 검사가 그대로다. 고정 5초 대기는 `Wait-Removed`(최대 30초 + 2초)로 바뀌어 더 엄격해졌다. 시험판의 `$mine`은 `-eq $product`라 가짜 `AndomiSpikeS1S2` 항목과 섞이지 않는다. `apps/desktop`은 `Andomi*`를 유지한다.
- 한계: L-1(제거 완료를 판단하는 시점), M-2(실제 업그레이드 경로 미검사). 한글 `productName`의 NSIS 빌드와 BOM은 첫 CI 실행에서만 확인할 수 있다. `mod.rs`는 라이선스와 언어 파일만 BOM을 붙여 다시 쓴다.

### 4. 프런트엔드 상태 전이

- `keyRequest`는 `none`과 `saved`만 받는다. 이전 값 `session`은 `storage_error`가 되고 `확인 필요`로 처리된다. 문서 패널도 `session`을 키 없음으로 본다(하네스 확인).
- 잠금: `forget()`은 더 이상 `keyStatus`를 바꾸지 않는다. 그래서 잠금 후 메뉴로 돌아간다. 일정은 `trial_lock` → `lock_session`으로 저장소가 잠기고 내 일정 화면에 잠금 해제 양식이 보인다(하네스 "lock: schedule locked"). 달력도 우회되지 않는다. `calendar_show`의 `reserve_calendar`가 `require_unlocked`로 막고, `calendar_run`은 `.unlocked()`로 막는다. 키 다시 입력 없이 개인 암호로 해제된다.
- `credential_error`: 저장, 조회, 삭제, AI 요청 어디서든 `forget()` 뒤 `keyStatus = "unknown"`이 되어 `확인 필요`와 `상태 다시 확인`이 보인다. 다시 확인하면 `saved`나 `none`으로 돌아온다(하네스 확인). 삭제 실패 때의 문구는 L-2 참고.
- 안내 버튼: 성공하면 주소를 숨기고, 실패할 때만 주소를 보이며, 다시 시도해 성공하면 다시 숨긴다. 버튼을 누를 때마다 IPC를 정확히 1회 호출한다.

### 5. 커밋 9eb3037 (`main.rs` `poll_loop`)

`let idle = native::idle_for().min(started.elapsed());`는 앱 시작 후 경과 시간을 무입력 시간의 상한으로 삼는다. 이미 무입력 상태인 세션에서 시작해도 처음 5분 동안은 `trial::clear`가 실행되지 않는다. 5분 뒤에는 원래대로 정리된다. 커서를 얻지 못할 때(`cursor.is_none()`, 보안 데스크톱·세션 잠금)는 이전처럼 바로 정리한다. 무입력 판정만 늦췄고 잠금 판정은 늦추지 않았으므로 보안 후퇴가 아니다. 이번 변경 뒤 `clear()`는 캐시만 비우고 키를 지우지 않으므로 시작 직후 말풍선 동작과도 충돌하지 않는다. 결함 없음.

## 미확인 항목 (Windows 러너·실기 필요)

1. CI: 한글 `productName`으로 NSIS 빌드 성공 여부, 산출물 `안도미_0.1.0_x64-setup.exe` 복사, 새 NSIS 스모크 검사 전체 통과, Windows 러너에서 `credential_manager_round_trip`(로그온 세션 부족 시 `ERROR_NO_SUCH_LOGON_SESSION` 1312 가능), `ui-smoke.ps1` 회귀
2. 실기: 실제 영문 `AndomiSpikeS1S2` 설치·실행 중 새 Setup 더블클릭 → 앱 1개, 자동 실행 1개, 이전 제거 항목·폴더 없음, 일정 저장소 유지(M-2)
3. 실기: 바탕화면·시작 메뉴·설치된 앱·작업 관리자 시작 앱에 "안도미" 표시, `%LOCALAPPDATA%\안도미` 경로를 백신·보안 에이전트가 정상 처리하는지
4. 실기: 키 저장 → 트레이 종료 → 재실행 시 자동 로드. 자격 증명 관리자 > Windows 자격 증명 > 일반 자격 증명에 대상 1건. 잠금·5분 무입력·Windows 잠금 후 키 다시 입력 없이 메뉴로 복귀. 키 삭제 후 항목 제거
5. 실기: 제거 시 앱 데이터 삭제 선택/미선택에 따른 키 삭제/유지, 대화형 재설치에서 확인란을 고르지 않았을 때 키 유지
6. 실기: 안내 버튼이 기본 브라우저를 열고 WebView는 그대로인지, 비동기 작업 스레드에서 COM 초기화 없이 호출한 `ShellExecuteW`가 동작하는지
7. 공사 PC: 그룹 정책이나 보안 제품이 `CredWriteW` 또는 한글 설치 경로를 막는지

## 임시 산출물

- 하네스 사본과 로그: `/tmp/qa-ux01-h/{cur,base,fe2cur,fe2base}/`, `/tmp/qa-ux01-h/entry.py`
- 단위 테스트 임시 크레이트: `/tmp/qa-ux01-unit/` (빌드 산출물 삭제)
- Tauri 2.13.1 NSIS 템플릿 사본: `/tmp/qa-ux01-nsis/`
- 기준선 worktree `/tmp/qa-base`는 제거했다(`git worktree list`에 없음)
