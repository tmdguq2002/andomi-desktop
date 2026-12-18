# UX-CHANGE-01 통합 시험판 사용자 요청 3건

대상은 배포용 통합 시험판 `spikes/s1s2`(`productName` 변경 전 `AndomiSpikeS1S2`, 변경 후 `안도미`, CI 산출물 `Andomi-Windows-x64-Setup`)다. `apps/desktop`은 이전 버전이므로 바꾸지 않는다. 설계 근거는 [architecture.md §8.4.1](architecture.md#841-통합-시험판-nsis-표시-이름-ux-change-01)과 [§10.2](architecture.md#102-개인-exaone-키-관리-key-01), IPC 표는 [integration-trial.md](integration-trial.md)에 있다. 확인하지 못한 사항은 **미확인**으로 표시한다.

> **변경 기록(2026-12-19, 사용자 요청)**: 아래 3번과 문구 표의 "등록할 때는 형식만 검사", 그리고 [architecture.md §10.2](architecture.md#102-개인-exaone-키-관리-key-01)의 "유효성 확인용 API 전송 금지"를 바꿨다. 이제 키를 처음 등록하거나 교체할 때 저장 전에 연결 시험과 같은 고정 HTTPS 경로(리디렉션·재시도 없음, 20초·응답 크기 제한)로 최소 요청 한 번을 보내 200이면 저장하고, 401·403은 `invalid_key`, 네트워크 실패·그 밖의 상태는 `unverified`로 저장하지 않는다. 키는 로그와 화면에 남기지 않는다. 키가 없으면 첫 화면은 키 등록만 가능하고 공문서 도우미 진입점도 숨기며 `docs_show`도 거부한다.

## 1. 결정 요약

| # | 요청 | 결정 |
|---|---|---|
| 1 | 바탕화면 바로가기 이름 "안도미" | `productName`을 `"안도미"`로 바꾼다. 바로가기, 시작 메뉴, 설치된 앱, 제거 키, 설치 폴더, HKCU Run 값 이름이 함께 바뀐다. `mainBinaryName`(`andomi-spike-s1s2`)과 `identifier`(`kr.or.auc.andomi.spike-s1s2`)는 유지한다. `NSIS_HOOK_PREINSTALL`에서 기존 `AndomiSpikeS1S2` 설치를 앱 데이터는 남기고 제거하며, 남은 Run 값과 바로가기를 지운다. |
| 2 | "개인 API 키 발급받으러 가기" 링크 | 기존 `exaone_open_guide()`를 그대로 쓴다. 인자가 없고 URL은 Rust 상수로 고정되어 있으며 `ShellExecuteW`로 기본 브라우저를 연다. 버튼 문구와 위치만 바꾼다. opener·shell 플러그인과 capability는 추가하지 않는다. 링크 모양의 `<button>`을 쓰고, WebView 이동은 기존 `on_navigation(local)`이 막는다. |
| 3 | 키를 Windows 자격 증명 관리자에 저장 | `windows` 0.62의 `Win32_Security_Credentials` 기능을 추가한다. 새 crate는 없다. 대상 `kr.or.auc.andomi.spike-s1s2/exaone-api-key`에 `CRED_TYPE_GENERIC`, `CRED_PERSIST_LOCAL_MACHINE`으로 저장한다. 상태값은 `none`/`session`에서 `none`/`saved`로 바꾸고 새 오류 `credential_error`를 추가한다. 잠금, 무입력, 종료 때는 메모리 캐시만 지우고 저장값은 유지한다. 저장 실패 시 메모리로 대체하지 않는다. 제거할 때는 **앱 데이터 삭제**를 선택한 경우에만 자격 증명을 지운다. |

## 2. 요청 1 영향 파일

| 파일 | 이름 의존 | 조치 |
|---|---|---|
| `spikes/s1s2/src-tauri/tauri.conf.json` | `productName` | `"안도미"`로 변경. `mainBinaryName`, `identifier`, 창 제목은 유지 |
| `spikes/s1s2/src-tauri/installer-hooks.nsh` | Run 값 이름 `${PRODUCTNAME}`, 오류 문구 | PREINSTALL 이전 설치 정리, POSTUNINSTALL 자격 증명 삭제 추가. 한글 리터럴은 넣지 않는다 |
| `.github/workflows/windows-build.yml` L230 `$product = "AndomiSpikeS1S2"`, L226 `$mine`(`DisplayName -like "Andomi*"`), L231–262 바로가기·Run 값 검사(커밋 8c97d3d의 `GetValueNames()` 검사 포함) | 제품 이름 | 시험판은 `$product = [string]::new([char[]](0xC548,0xB3C4,0xBBF8))`, `$mine`은 `DisplayName -eq $product`. `apps/desktop`은 `Andomi*` 유지. `Get-ChildItem … -Filter *-setup.exe`와 ASCII 복사 이름은 그대로 동작한다 |
| `spikes/s1s2/ui-smoke.ps1` | 프로세스 이름 `andomi-spike-s1s2`, `문서\AndomiSpike` 로그 경로만 사용 | **변경 불필요**(다른 에이전트가 수정 중이므로 손대지 않는다) |
| `packaging/scripts/install.ps1`, `uninstall.cmd`, `stage-layout.ps1` | MSIX 전용. 제품 이름이 아니라 `CN=Andomi Test`, matrix `identity`/`displayName` 사용 | 변경 불필요 |
| CI matrix `msixPrefix: AndomiSpikeS1S2`, MSIX `displayName` | MSIX 검사용 파일 이름 | 변경 불필요(NSIS와 별개) |
| `README.md` L14–15, `docs/test-checklist.md` L90 | 사용자 안내 문구의 `AndomiSpikeS1S2` | DOC-UX-01에서 "안도미"로 변경 |

## 3. 화면 문구 (요청 2·3)

| 위치 | 현재 | 변경 |
|---|---|---|
| `#guide` 버튼 | EXAONE 발급 페이지 열기 ↗ | **개인 API 키 발급받으러 가기 ↗** (링크 모양, 안내 목록 바로 아래, 키 입력란 위) |
| `#guide` 보조 설명(`aria-describedby`) | 없음 | 기본 브라우저에서 LG EXAONE 공식 안내 페이지가 열립니다. |
| 안내 열기 성공 알림 | 기본 브라우저에서 LG EXAONE 발급 페이지를 확인하세요. | 기본 브라우저에서 EXAONE 안내 페이지를 열었어요. 발급받은 키를 아래에 붙여 넣으세요. |
| `#address` | 버튼을 누르면 항상 표시 | `exaone_open_guide` 실패 시에만 표시: 브라우저에서 https://docs.exaone.ai/ko/docs/overview 를 여세요. |
| 배지 `#badge` | 미등록 / 키 등록됨 / 확인 필요 | 미등록 / **이 PC에 저장됨** / 확인 필요 |
| `#key-note` (미등록) | …키는 앱을 다시 실행할 때마다 입력해야 합니다… | AI 대화와 내 일정을 쓰려면 개인 키를 등록하세요. 키는 이 Windows 계정의 자격 증명 관리자에 저장되어 다음 실행 때 자동으로 불러옵니다. 등록할 때는 형식만 검사합니다. |
| `#key-note` (등록됨) | 키를 교체하거나 삭제할 수 있어요. 삭제하면 일정도 잠깁니다. | 키가 이 PC에 저장되어 있어요. 교체하거나 삭제할 수 있고, 삭제하면 일정도 잠깁니다. PC를 넘기기 전에 꼭 삭제하세요. |
| 등록 버튼 | 등록하고 시작하기 / 키 교체 | 저장하고 시작하기 / 키 교체 |
| 저장 성공 알림 | 키 등록 완료 · 설정에서 연결을 확인하세요. | 키를 이 PC에 저장했어요 · 다음 실행부터 자동으로 불러옵니다. 설정에서 연결을 확인하세요. |
| 삭제 확인 제목·설명·버튼 | 이 창에서 키를 지울까요? / EXAONE에서 발급받은 키 자체는 유지됩니다. / 키 삭제 | **이 PC에 저장된 키를 삭제할까요?** / Windows 자격 증명 관리자에서 키를 지우고 일정을 잠급니다. EXAONE에서 발급받은 키 자체는 폐기되지 않습니다. / 키 삭제 |
| 삭제 실패 알림 | (없음, `credential_error` 문구 사용) | 키를 삭제하지 못했습니다. 키가 이 PC에 남아 있을 수 있으니 잠시 후 다시 시도하세요. (`trial.js` `deleteFailed`. 키 삭제가 어떤 오류로 실패하든 표시, QA-UX-01 L-2) |
| 삭제 성공 알림 | 등록한 키와 대화를 지우고 일정을 잠갔습니다. | 저장된 키와 대화를 지우고 일정을 잠갔습니다. |
| 잠금 버튼 `#lock` | 잠금 · 키 지우기 | 잠금 |
| 달력 잠금 버튼 `calendar.html` `#lock` `title`·`aria-label` | 개인 키를 지우고 안도미와 달력의 일정을 잠급니다 / 일정 잠금 및 개인 키 삭제 | 안도미와 달력의 일정을 잠급니다. 저장된 키는 유지됩니다 / 일정 잠금 (QA-UX-01 M-1) |
| 잠금 성공 알림 | 일정을 잠그고 개인 키와 대화를 지웠습니다. | 일정을 잠그고 대화를 지웠습니다. 저장된 키는 유지됩니다. |
| 하단 안내(미등록) | 시험용 자료만 사용하세요. 창만 닫으면 키가 유지됩니다. | 시험용 자료만 사용하세요. |
| 오류 `credential_error` | (없음) | Windows 자격 증명 관리자를 사용할 수 없어 키를 저장하거나 확인하지 못했습니다. 잠시 후 다시 시도하세요. |

## 4. 작업 분해

| ID | 담당 | 파일 | 내용 | 완료 기준 | 테스트 |
|---|---|---|---|---|---|
| BE-UX-01 | BE | `spikes/s1s2/src-tauri/tauri.conf.json`, `installer-hooks.nsh` | `productName` "안도미". PREINSTALL: `HKCU\…\Uninstall\AndomiSpikeS1S2`의 `UninstallString`·`InstallLocation`을 읽어 있으면 `ExecWait '"<uninstall>" /S _?=<dir>'` 실행(`/DELETEAPPDATA` 금지). 이어 Run 값 `AndomiSpikeS1S2`, `$DESKTOP\AndomiSpikeS1S2.lnk`, `$SMPROGRAMS\AndomiSpikeS1S2.lnk`, 남은 `uninstall.exe`와 빈 폴더를 지운다. 이전 제거 키는 `uninstall.exe`가 없을 때만 삭제한다. 실패해도 설치는 계속한다. POSTUNINSTALL: `$DeleteAppDataCheckboxState = 1`이고 `$UpdateMode <> 1`일 때 `CredDeleteW("${BUNDLEID}/exaone-api-key", 1, 0)`. 기존 오류 문구 "Could not register Andomi for sign-in."은 유지한다(ASCII) | CI 빌드 성공, 설치 후 `안도미.lnk`·Run 값 `안도미`·`%LOCALAPPDATA%\안도미\andomi-spike-s1s2.exe` 존재, 이전 이름 흔적 0 | BE-UX-02의 CI 검사. 실기: 이전 CI 빌드(영문 이름)를 설치·실행한 상태에서 새 Setup 더블클릭 → 앱 1개, 자동 실행 1개, 일정 저장소 유지 |
| BE-UX-02 | BE(CI) | `.github/workflows/windows-build.yml` | §2 표대로 이름 검사 변경. NSIS 검사 앞에 가짜 이전 설치를 심는다: 이전 제거 키(없는 `uninstall.exe` 경로), Run 값, 바탕화면 `AndomiSpikeS1S2.lnk`. 설치 후 모두 사라졌는지 확인한다. 자격 증명 검사: 설치 후 `cmdkey /generic:kr.or.auc.andomi.spike-s1s2/exaone-api-key /user:EXAONE /pass:ci-dummy-not-a-key`로 가짜 키를 심고 `/S` 제거 뒤에는 남아 있는지, 재설치 후 `/S /DELETEAPPDATA` 제거 뒤에는 사라졌는지 `cmdkey /list:<대상>`로 확인한다 | 기존 검사(무인자 설치, 자동 실행 1개, `/S` 설치·제거, Run 값 이름 검사)와 새 검사 모두 녹색 | Windows 러너 |
| BE-UX-03 | BE | `spikes/s1s2/src-tauri/Cargo.toml`(`windows` 기능 `Win32_Security_Credentials` 추가), `src/trial_ai.rs`, `src/docs_helper.rs`(L231 `"session"`→`"saved"`), `src/trial.rs`(필요 시 호출부) | `KeyStore` 트레이트 + `CredentialStore`(cfg(windows)) + `MemoryStore`/`FailingStore`(테스트·비 Windows). `AiState`에 저장소, 캐시, 세대를 둔다. `save`는 쓰기 성공 후 캐시를 교체하고 `saved`를 반환한다. `status`는 캐시가 없으면 읽기를 시도한다. `clear`는 캐시만 지운다. `delete`는 `lock_session` 후 `CredDeleteW`(없음=성공). 읽기 버퍼는 0으로 덮은 뒤 `CredFree`. 검증 실패한 저장값은 `none` 처리. 로그에는 사건 이름과 Win32 오류 번호만 남긴다. 상수 `GUIDE_URL` 하나를 `exaone_open_guide`에서 사용한다 | `cargo test -p andomi-spike-s1s2 --locked`(Linux·Windows) 녹색. `Cargo.lock` 패키지 목록 변화 없음, `cargo deny check` 통과. `"session"` 문자열이 코드에 남지 않음 | 단위: 저장→`saved`, 재생성한 `AiState`(같은 MemoryStore)에서 자동 로드, `clear` 후 저장값 유지·진행 중 요청 `cancelled`, 삭제 후 `none`, 쓰기 실패 시 이전 상태 유지와 `credential_error`, 읽기 실패 `credential_error`, 잘못된 저장값 `none`, 대상 이름이 `tauri.conf.json` identifier + `/exaone-api-key`와 같고 `installer-hooks.nsh`에 `${BUNDLEID}/exaone-api-key`가 있음. Windows 전용: 임의 대상 `kr.or.auc.andomi.spike-s1s2/test-<uuid>`로 쓰기·덮어쓰기·읽기·삭제·없음 삭제 왕복(러너에서 로그온 세션 부족으로 실패하는지 **미확인**, 실패하면 `#[ignore]` 후 실기로 이관) |
| FE-UX-01 | FE | `spikes/s1s2/ui/trial.html`, `trial.css`, `trial.js` | §3 문구 적용. `keyRequest`는 `none`/`saved`만 허용, `registered = keyStatus === "saved"`, 배지 맵 변경. `errors.credential_error` 추가, `credential_error`는 `keyStatus = "unknown"`과 `상태 다시 확인`으로 연결. `#guide`는 링크 스타일 `<button type="button">`, `#address`는 실패 시에만 표시. 잠금 후 `forget()`이 `keyStatus`를 `none`으로 두지 않게 해서 메뉴로 복귀(일정만 잠김)하고, 키 삭제 후에만 등록 화면으로 간다 | 브라우저 모의 IPC에서 모든 상태(none/saved/unknown) 화면과 오류 문구 시연, 키 입력란이 요청 직후 비워짐, 외부 URL로 WebView가 이동하지 않음 | 모의 IPC: 등록→`saved` 배지, 재실행 모의(초기 `saved`)→바로 메뉴, 잠금→메뉴·일정 잠김, 삭제 확인·취소, `credential_error` 저장·조회, 안내 버튼 호출 1회·실패 시 주소 표시 |
| FE-UX-02 | FE | `spikes/s1s2/ui/docpanel.js` L102, `spikes/s1s2/dev/docpanel-stub.js` | `aiReady = () => status.ai === "saved"`. 스텁 값 갱신 | 문서 도우미 AI 양식이 키 저장 상태에서 활성 | 스텁에서 `none`/`saved` 전환 |
| DOC-UX-01 | Architect/PM | `README.md`(L14–15, L22–28), `docs/click-trial.md`(L8, L22, L25), `docs/bubble.md`(L10), `docs/calendar.md`(L21, L29, L31), `docs/docs-helper.md`(L148, L398), `docs/test-checklist.md`(항목 2, 5, 7, 9–12, L90), `docs/tasks.md`(KEY-02 행 갱신, UX 행 추가) | 이름 "안도미", 키 저장·자동 로드·삭제·인계 절차, 잠금 후 메뉴 복귀, 제거 시 앱 데이터 삭제 선택 안내로 갱신 | 문서 사이에 상충하는 "재실행마다 입력", "잠금 시 키 해제" 문구 0건 | `grep -n "다시 실행할 때마다\|키 지우기\|session" docs README.md` 검토 |
| QA-UX-01 | QA | `docs/reports/qa-ux01.md`(신규) | CI 결과와 실기 결과를 구분해 기록한다. 실기: 이전 영문 설치에서 업그레이드, 바탕화면·시작 메뉴·설치된 앱·작업 관리자 시작 앱 이름, 로그인 자동 실행 1회, 키 저장 후 트레이 종료→재실행 자동 로드, 자격 증명 관리자(제어판 > 자격 증명 관리자 > Windows 자격 증명 > 일반 자격 증명)에 대상 1건, 잠금·5분 무입력·Windows 잠금 후 키 재입력 없이 메뉴, 키 삭제 후 항목 제거, 제거(앱 데이터 삭제 선택/미선택), 안내 버튼이 기본 브라우저에서 열리고 WebView는 그대로인지 | 차단 결함 0, 아래 미확인 항목별 결과 기록 | 가짜 키만 사용. 실제 키와 외부 API 호출 없음 |

순서: BE-UX-03과 FE-UX-01·02는 IPC 계약(`none`/`saved`/`credential_error`)만 맞추면 동시에 진행할 수 있다. BE-UX-01과 BE-UX-02는 함께 병합한다. `ui-smoke.ps1`은 다른 에이전트의 수정이 끝난 뒤 회귀만 확인한다. 이 작업은 키를 등록하지 않으며, CI 러너에는 저장된 자격 증명이 없으므로 첫 화면은 계속 등록 화면이다.

## 5. 이 결정으로 무효가 되는 기존 기록

QA 보고서는 기록이므로 고치지 않는다. 아래 판정은 UX-CHANGE-01 이후 다시 검증한다.

- `docs/reports/qa-key04.md` L7, L9: 종료 시 메모리 삭제, "완전 종료 후 재실행하면 미등록". 이전 `apps/desktop` KEY 화면 기준이며 시험판 정책과 다르다.
- `docs/reports/qa-integrated.md` L7("잠금과 설정 창 파괴 시 키를 해제한다"), L8("세션 키"), L11("닫았다가 다시 열면 … 키가 사라지는지").
- `docs/reports/qa-calendar.md` L90: 키 삭제 → `lock_session` 경로는 유지된다. 5분 무입력·종료 시 "키를 지운다"는 이제 메모리 캐시만 지운다는 뜻이다.
- `docs/test-checklist.md` 항목 9(잠금 → 등록 단계), 10(5분 후 키 재요구), 11(재실행 시 등록 화면), 12(로그인 후 키 미표시)는 기대 결과가 바뀐다.

## 6. 위험과 미확인

- **미확인**: Tauri CLI 2.13.1이 한글 `productName`으로 NSIS를 문제없이 빌드하는지(생성 `installer.nsi`의 UTF-8 BOM, 출력 파일 이름). 첫 CI에서 확인한다.
- **미확인**: 공사 PC 그룹 정책이나 보안 제품이 일반 자격 증명 쓰기(`CredWriteW`)나 한글 설치 경로를 막는지. 공사 PC 실기에서 확인한다.
- **미확인**: GitHub Windows 러너에서 `CredWriteW` 단위 테스트가 동작하는지(로그온 세션).
- **미확인**: 이전 제거 프로그램을 `/S _?=`로 실행할 때 실행 중인 이전 앱을 재시작 관리자가 종료하는지, 업그레이드 후 일정 저장소(`%LOCALAPPDATA%\kr.or.auc.andomi.spike-s1s2`)가 남는지. QA-UX-01 실기에서 확인한다.
- 보안 수준 변화: 저장된 키는 같은 Windows 계정의 모든 프로세스와 공용 계정 사용자가 쓸 수 있다. 잠금과 무입력은 이제 키 사용을 막지 못하고 일정만 보호한다. 인계 전 키 삭제를 README·체크리스트에 눈에 띄게 둔다. 공용 계정용 "저장하지 않고 이번 실행에만 사용" 옵션은 이번 범위에 없다(필요하면 사용자 결정).
- 제거 시 **앱 데이터 삭제**를 선택하지 않으면 키가 남는다. 같은 버전을 다시 설치할 때 Tauri가 이전 제거 프로그램을 실행해도 키를 보존하려고 이렇게 정했다.
- 제품 이름 변경 뒤 기존 설치 정리에 실패하면 두 앱이 함께 설치되고 이중으로 자동 실행된다. PREINSTALL이 Run 값과 바로가기를 직접 지우는 대체 경로로 완화한다.
- `ShellExecuteW`를 COM 초기화 없이 비동기 작업 스레드에서 호출한다. 기존 시험(체크리스트 항목 5)에서는 동작했다. 기본 브라우저가 없거나 정책으로 막히면 `connection`을 반환하고 주소를 표시한다.
- 사용자 확인 필요(선택): 키가 저장된 상태에서 Windows 로그인 자동 실행 때도 시작 말풍선(메뉴)을 계속 띄울지. 설계는 기존 동작(항상 표시)을 유지한다.
