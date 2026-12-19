# QA 검토 R5 — 요청 1회 추출, 429 재시도, [내 일정] 말로 등록

범위: HEAD `884e3d3` 이후 커밋되지 않은 diff(assist.rs, trial_ai.rs, main.rs, trial.js/html/css, docpanel.js, integration-trial.md). 코드는 수정하지 않았다. 빌드는 PM이 확인한다.

## 결과

Critical/High 없음. **승인 가능**(아래 Low는 후속 처리로 충분하다).

## 확인한 항목

| 항목 | 결과 |
|---|---|
| 재시도와 잠금·취소·키 삭제 | 429이면서 `Retry-After`가 정수 5초 이하일 때만 1회 재시도한다. 기다린 뒤 세션 `generation`과 `active()`를 다시 확인한다. 잠금(`AiState::clear`), 키 삭제·교체 때 `generation`이 증가하고, 공문서 도우미 취소 때 epoch가 바뀌므로 재시도는 `cancelled`로 끝난다. 날짜 형식 헤더, 6초 이상, 헤더 없음, 503에는 재시도하지 않는다(테스트 있음). 키 확인(`verify_online`)은 별도 클라이언트라 재시도하지 않는다 |
| 공문서 도우미 확인 절차 | 재시도는 사용자가 확인한 **같은 요청 본문**을 한 번 더 보낼 뿐이다. 미리보기 ID를 소비하는 `take(preview_id, confirmed)` 경로는 바뀌지 않았다 |
| `exaone_schedule` | `authorize` 다음에 동의 확인(`consent_required`), 1~200자 제한, 그다음 `transmit` → `begin`에서 키를 확인한다. 반환은 `Draft`뿐이고 저장 경로가 없다. 등록은 기존 확인 카드 → `trial_unlock`/`trial_add`로만 한다. UI 쪽도 `maxlength=200`과 같은 검사를 한다 |
| XSS | 일반 답변은 `bubble()`의 `document.createTextNode`로만 넣는다. 카드는 `input.value`를 쓴다 |
| 프롬프트 주입 | 응답이 `{`로 시작하면 `parse_draft` 엄격 검증 → `Schedule`이어도 카드만 띄운다. 확인 없이 저장되는 경로는 없다 |
| IME·중복 | `#quick` keydown에서 `isComposing`/`229`이면 무시하고, `e.repeat`·`busy`·`dialog.open`이면 무시한다 |
| 요청 횟수 | 대화의 일정 추출 경로는 요청 1회로 줄었고, 두 번째 요청을 보내던 `final_error`는 없어졌다 |

## 발견 사항

| ID | 심각도 | 파일:줄 | 내용 | 권고 |
|---|---|---|---|---|
| L1 | Low | assist.rs `read_extraction` | 응답이 `{`로 시작할 때만 JSON으로 본다. 모델이 "네, 등록할게요. {…}"처럼 앞말을 붙이면 일정 카드 없이 JSON 원문이 일반 답변으로 표시된다. 예전에는 `parse_draft`가 앞말이 있어도 JSON을 찾았다 | `Chat`으로 처리하기 전에 `parse_draft(text)`를 한 번 시도한다(성공하면 `Schedule`) |
| L2 | Low | assist.rs `read_extraction` | 일정 요청처럼 보이는 질문에 모델이 `{`로 시작하는 정상 답변(예: JSON 예시)을 쓰면 `schedule_unclear` 오류가 된다. 흔하지 않다 | 수용 가능. 오류 문구에 "일반 질문은 '등록' 같은 말 없이 다시 보내 주세요"를 덧붙이는 정도 |
| L3 | Low | trial_ai.rs `probe` | 공문서 도우미에서 사용자가 한 번 확인한 내용이 429일 때 같은 내용으로 한 번 더 전송될 수 있다. 같은 내용이라 확인 절차 우회는 아니다. 다만 docs-helper.md·integration-trial.md에 "429 짧은 대기 시 1회 자동 재시도"가 공문서 도우미에도 적용된다는 문장이 없다 | 문서에 한 줄 추가 |
| L4 | Low | trial_ai.rs `probe` | 재시도 조건을 확인한 뒤 `drop(session)`하고 나서 실제로 보내기까지 아주 짧은 틈이 있다. 그 사이 잠금이 걸려도 요청이 나간다. 첫 요청에도 같은 틈이 있어 새 위험은 아니다 | 조치 불필요(기록만) |
| L5 | Low | trial.html/css(`.quick` 행), trial.js `SHOWN=2` | 내 일정 화면에 한 줄 입력 행이 늘었다. 460×660 기준으로 목록을 2건으로 줄여 맞췄다고 보이지만, 125%·150% 배율과 `#rules`·`#more`·알림 배너가 함께 보일 때 잘리는지는 실기로 확인하지 않았다 | 체크리스트 14e에서 내 일정 화면을 함께 확인 |
| L6 | Low | trial.js `quickSchedule` | 성공하면 `go()`를 거치지 않고 `page = "chat"`으로 바로 바꾼다. 지금은 `run()`이 `render()`를 부르므로 동작에는 문제가 없지만, `go()`가 하는 정리(`closeDraft`, 입력 초기화)를 건너뛴다 | 현재 흐름에서는 무해. 나중에 `go()`에 정리 단계가 늘어나면 함께 맞춘다 |

## 승인 여부

**승인 가능.** 재시도는 잠금·취소·키 삭제 뒤에 보내지 않는다. 동의·키 규칙과 확인 카드 절차가 유지되고, 화면 출력은 textContent 방식이다. L1은 수정이 작고 사용자가 체감하므로 다음 작업에 포함하기를 권한다.
