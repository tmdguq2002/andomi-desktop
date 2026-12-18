# QA 검토 — 야간 변경 (2026-12-19)

검토 대상: `develop` 브랜치의 커밋되지 않은 변경(`git diff`)과 새 파일 `spikes/s1s2/src-tauri/src/assist.rs`, `prefs.rs`, `docs/rhwp-review.md`. 코드는 수정하지 않았다.

빌드: `cargo clippy --offline --locked --target x86_64-pc-windows-msvc -p andomi-spike-s1s2 --tests -- -D warnings` 통과(경고 0). 단위 테스트는 실행하지 않았다(Windows 대상 교차 빌드).

## 요약

- Critical: 없음
- High: 없음
- Medium: 3건(모델 응답에 따라 패닉, 잠금 직후 일정 사본이 되살아나는 경쟁, 종일 일정 알림이 자정에 뜸)
- Low: 7건

## 확인한 항목(문제 없음)

| 항목 | 결과 |
|---|---|
| 키 미등록 시 진입 차단 | `#docs-local` 제거. `docs_show`는 `has_key()`가 false면 `invalid_key`로 거부(docs_helper.rs:144). 다른 경로에서 패널을 여는 코드 없음. 키 삭제 시 `docs_helper::dismiss`로 패널 파기 |
| 키 확인 요청 | `ENDPOINT` 상수(`https://api.exaone.ai/...`) 고정, `https_only`, 리디렉션 `none`, `retry::never`, 연결 10초, 전체 20초, `max_tokens` 16, 본문 미판독. 200만 저장, 401/403 `invalid_key`, 그 외(302·429·5xx·네트워크 오류) `unverified`로 저장 안 함. 교체 실패 시 기존 키 유지(테스트 있음) |
| 키 노출 | 로그에는 `not saved ({code})`와 자격 증명 오류 번호만 기록. reqwest 오류는 버리고 코드만 반환. `settings.json`에는 동의·알림 분·발화 해시만 저장. 화면에는 마스킹 입력란에만 남음(L2 참고) |
| 동의 우회 | `exaone_chat`이 백엔드에서 `settings.ai_consent`를 확인하고 아니면 `consent_required`. `ai_consent_save`는 `agreed:true`만 허용하고 `authorize`로 말풍선 창만 호출 가능. `exaone_test`는 고정 문구만 보냄 |
| 공문서 도우미 확인 절차 | `docs_helper`의 미리보기 ID + `confirmed` 소비(`PreviewStore::take`) 경로는 변경 없음 |
| 일정 등록과 잠금 | 확인 카드 [등록] 시에만 저장. 잠겨 있으면 암호 입력 → `trial_unlock` → `trial_add`(기존 경로, `has_key` 확인, 저장소 `valid()` 재검증, `calendar://changed` 발행). 잠금 우회 경로 없음 |
| 추출 JSON 검증 | 알 수 없는 키 거부, `intent` 정확 일치, 제목 1~100자·제어문자 거부, 날짜 `YYYY-MM-DD` 형태+실제 날짜+범위(−1년~+5년), 시각 `HH:MM` 엄격, 종료>시작, `allDay` bool만. 프롬프트 주입 결과도 편집 가능한 카드를 거쳐야 저장되고 표시는 `value`/`textContent`만 씀 |
| IME·중복 전송 | `isComposing`/`keyCode 229`면 무시, `Shift+Enter` 통과, `e.repeat` 무시, `busy`·`dialog.open`·카드 열림 시 무시. `run()`이 동기적으로 `busy`를 세움 |
| 알림 계산·중복 방지 | 15초 주기, `start - minutes` ≤ now < `start + 60초` 범위, 발화 키(FNV-1a: id+startAt)를 먼저 기록한 뒤 표시, 쓰기 실패 시에도 메모리 유지, 최대 500개. 일정 시각이 바뀌면 새 키. 재실행 후 중복 없음 |
| 레이아웃 | 창 460×660, 메뉴 360×350, 도우미 400×660, 로그는 넘치면 오래된 말풍선 제거. 달력 `ul` 높이 제한 제거는 `dialog`의 `max-height:94vh; overflow:auto`가 받쳐 줌 |

## 발견 사항

| ID | 심각도 | 파일:줄 | 내용 | 권고 |
|---|---|---|---|---|
| M1 | Medium | spikes/s1s2/src-tauri/src/assist.rs:121 | `&text[text.find('{')?..=text.rfind('}')?]`는 `}`가 `{`보다 앞에만 있는 응답(예: `"} 일정 아님 {"`)에서 시작>끝 슬라이스로 **패닉**한다. 사용자 문장이 프롬프트에 그대로 들어가므로 사용자가 유도할 수도 있다. release 프로필이 unwind라 앱은 살아도 async 명령의 응답이 오지 않아 말풍선이 `busy`에 머물 수 있다. 테스트에 이 경우가 없다 | `let (a, b) = (find, rfind); if b < a { return None }` 또는 `text.get(a..=b)?` 사용, 테스트 추가 |
| M2 | Medium | spikes/s1s2/src-tauri/src/trial.rs:88, 263, 398 | `run`/`calendar_run`이 `spawn_blocking` 완료 후 `remember()`로 사본을 덮어쓰는데 세션 유효성을 다시 보지 않는다. 실행 중 잠금·키 삭제·무입력 잠금(`lock_session` → `forget_schedules`)이 끼면, 이전 세션의 unlocked 뷰가 사본을 되살려 **잠긴 상태에서도 일정 제목이 알림으로 뜰 수 있다**(창은 좁지만 다음 갱신 전까지 유지) | `remember`를 `windows(app).check(&store)` 성공 시에만 수행(같은 잠금 아래에서) |
| M3 | Medium | spikes/s1s2/ui/trial.js:555, assist.rs:198 | 종일 일정은 `00:00` 시작으로 저장되므로 알림이 "N분 전"이면 전날 23:xx, "시작 시각"이면 자정에 "00:00 ○○ (종일) · 지금 시작"으로 뜬다. 앱이 그 시각에 열려 있으면 의미 없는 알림이 나간다 | 종일 표시를 저장 형식에서 구분할 수 없으면 최소한 `(종일)` 일정은 알림 제외 또는 당일 09:00 기준 등 규칙을 정하고 문서화 |
| L1 | Low | spikes/s1s2/ui/trial.js:602 | `takeReminders`가 `#reminder-text`를 덮어써 확인하지 않은 이전 알림이 사라진다. 발화 키는 이미 기록돼 다시 뜨지 않는다 | 숨김 상태가 아니면 기존 줄에 이어 붙이기 |
| L2 | Low | spikes/s1s2/ui/trial.js:398 | `unverified`일 때 키를 `#key`(password)에 되돌려 둔다. 화면에는 마스킹되지만 DOM에 남고, 다른 화면으로 가도 지워지는지 `go()` 경로에서 보장되지 않는다(`clearInputs`는 `#save`/`#delete`에서만 호출) | 페이지 이동·`forget` 시 `#key`도 비우기 |
| L3 | Low | spikes/s1s2/src-tauri/src/trial_ai.rs:660-676 | 사전 필터를 통과했지만 추출 결과가 `intent:chat`/불량이면 같은 문장을 **두 번** EXAONE에 보낸다(지연·한도 소모 2배). 동의 범위 안이라 보안 문제는 아님 | 문서에 명시하거나, `intent:chat`일 때만 재요청하고 형식 오류는 그대로 답변으로 처리하는 등 단순화 검토 |
| L4 | Low | spikes/s1s2/ui/trial.html:36 | AI 대화 화면의 "개인정보와 내부 자료는 입력하지 마세요" 상시 안내가 빠졌다. 동의는 최초 1회뿐이라 이후 사용자에게 보이는 경고가 없다 | 짧은 상시 문구(예: 입력란 placeholder나 hint)를 유지 |
| L5 | Low | spikes/s1s2/ui/trial.js:553-557 | 종료 시각과 종일 여부는 저장 필드가 없어 제목 문자열(`(~11:00)`, `(종일)`)로만 남는다. 달력·알림이 이를 해석하지 못하고, 카드에서 종료·종일 UI를 새로 만든 것은 현재 저장 구조 대비 범위 확장이다 | 시험판 한계로 문서화하거나 카드에서 종료/종일을 빼고 단순화 |
| L6 | Low | spikes/s1s2/src-tauri/src/assist.rs:148 | 추출 날짜를 1년 전까지 허용해 지난 일정이 카드에 채워질 수 있다(카드에서 수정 가능하므로 안전 문제는 아님) | 오늘 이전이면 카드에 경고 표시 정도 |
| L7 | Low | docs/rhwp-review.md | 이번 7개 변경과 무관한 조사 문서가 같은 작업 트리에 섞여 있다 | 별도 커밋으로 분리 |

참고(결함 아님): 알림은 저장소가 열려 있을 때만 동작하므로 재실행 직후에는 잠금 해제 전까지 알리지 않는다. README·integration-trial.md에 적혀 있다. 한글 조합 중 마지막 글자에서 Enter를 누르면 글자만 확정되고 한 번 더 Enter가 필요하다(의도된 동작, 체크리스트 14b와 일치).

## 승인 여부

**조건부 승인.** Critical/High는 없다. 다만 M1(패닉으로 UI 정지 가능)과 M2(잠금 후 일정 제목 노출 가능)는 수정이 작고 보안·안정성에 걸리므로 Windows 빌드 배포 전 수정 후 재확인을 권한다. M3는 시험 전 규칙만 정해도 된다. Low는 후속 처리로 충분하다.

## 조치 결과 (PM 확인, 2026-12-19)
- M1 수정: `assist.rs`에서 `text.get(..)?`로 바꿔 패닉 대신 None을 돌려줌. 테스트 `closing_brace_before_opening_brace_is_not_a_panic` 추가.
- M2 수정: `trial.rs` `remember()`가 `windows.check(store)`를 통과할 때만 사본을 기록함. 잠금·초기화 뒤 `forget_schedules`를 한 번 더 호출함.
- M3 수정: " (종일)" 일정은 알림 대상에서 뺌.
- Low L1~L7: 이번에는 고치지 않음(보고서에 기록만).
- 재검증: fmt, Windows 대상 clippy -D warnings(--tests), `cargo test`, 순수 모듈 테스트 15/15 모두 통과.
