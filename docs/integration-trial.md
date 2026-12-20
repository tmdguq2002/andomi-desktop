# 안도미 Windows 통합 시험판

개인 PC에서 가상 일정으로 시험하는 개발 빌드다. 직원 배포와 정식 앱은 별도다. 기존 캐릭터의 투명 창, 이동, 카드 열기, 드롭 위치 검사는 유지한다. 파일 변환, 복수 프로필, 반복 일정, Windows 시스템 알림, 기존 일정과 백업 병합은 이번 시험 범위에서 제외한다.

## 창과 구현 경계

- `spikes/s1s2/src-tauri`가 기존 트레이에 **일정 및 AI 설정**을 추가한다. 창이 없으면 로컬 `trial.html`을 말풍선 창(메뉴 360×350, 그 밖의 화면 460×660 논리 px, 작업 영역보다 크면 줄임)으로 열고, 있으면 그 창에 포커스를 준다. 창 라벨은 `trial`이다. 기존 `pet`에만 드롭과 위치 감시를 적용한다. 창 닫기와 앱 종료 시 열린 저장소를 잠근다. 개인 키는 Windows 자격 증명 관리자에 저장된 값을 유지하고, 앱 종료·잠금·무입력 시 메모리 캐시만 지운다([architecture.md §10.2](architecture.md#102-개인-exaone-키-관리-key-01), UX-CHANGE-01).
- `spikes/s1s2/ui/trial.html`, `trial.css`, `trial.js`에서 일정과 AI 설정을 제공한다. 기본 CSP를 유지하고 로컬 스크립트만 사용한다. HTML로 사용자 입력을 해석하지 않는다. 민감한 값은 웹 저장소, URL, 로그, 클립보드에 복사하지 않는다. 암호와 키는 가린 상태로 입력하고 요청 후 지운다.
- Rust 코어는 사용자 데이터 명령 호출자가 로컬 `trial` 창인지 확인한다. 파일 대화상자, 암호화와 외부 연결은 코어에서만 실행한다. 암호 연산과 네트워크 대기 중 창을 멈추지 않는다. 쓰기는 직렬화하고 중복 실행이나 폐기된 세션의 늦은 결과로 유효한 데이터를 바꾸지 않는다.

## 시험판 IPC

`window.__TAURI__.core.invoke`로 아래 명령을 호출한다. 일정 응답은 `{state,items}`다. state는 `empty`, `locked`, `unlocked` 중 하나다. items는 `{id,title,startAt}`의 배열이며 잠겼거나 저장소가 없을 때는 빈 배열이다. 잠금 시 이전 목록과 편집 중인 내용을 화면에서 지운다.

| 명령 | 인자 | 결과 |
|---|---|---|
| `trial_status` | 없음 | 현재 일정 응답 |
| `trial_create` | password, confirmation | 새 저장소를 만든 뒤 일정 응답 |
| `trial_unlock` | password | 인증 성공 후 일정 응답 |
| `trial_lock` | 없음 | 잠금 후 일정 응답 |
| `trial_add` | title, startAt | 저장에 성공한 뒤 일정 응답 |
| `trial_export` | password, confirmation | 새 백업 저장 후 일정 응답 |
| `trial_import` | password, confirmed=true | 일정이 없는 열린 저장소에만 복원하고 일정 응답 |
| `exaone_key_status` | 없음 | `none` 또는 `saved`(Windows 자격 증명 관리자에 저장됨) |
| `exaone_key_save` | key | EXAONE에 최소 요청 한 번으로 키를 확인한 뒤(200만 통과) 자격 증명 관리자에 저장하고 `saved`. 401·403은 `invalid_key`, 그 밖의 상태·시간 초과·네트워크 실패는 `unverified`이며 어느 쪽도 저장하지 않는다 |
| `exaone_key_delete` | 없음 | 일정을 잠그고 저장된 자격 증명을 지운 뒤 `none` |
| `exaone_open_guide` | 없음 | 고정 주소 `https://docs.exaone.ai/ko/docs/overview`를 기본 브라우저로 연 뒤 `ok` |
| `exaone_test` | confirmed=true | 응답 확인 후 `ok` |
| `ai_consent_status` | 없음 | AI 대화 최초 동의 저장 여부(boolean) |
| `ai_consent_save` | agreed=true | 동의를 일반 설정 파일(`settings.json`)에 저장한 뒤 `true`. `agreed`가 true가 아니면 `cancelled` |
| `exaone_chat` | message | 동의 전이면 `consent_required`. 일정 등록 요청으로 보이면(로컬 키워드 + 날짜·시각 표현) 추출 요청 **한 번**으로 `{schedule:{title,date,start,end,allDay}}` 또는 일정이 아니면 같은 응답의 일반 답변 `{reply}`. 일정 JSON이 맞지 않으면 `schedule_unclear`. 그 밖의 메시지는 `{reply}`. 연속 재요청은 하지 않는다 |
| `exaone_schedule` | message(200자) | [내 일정] 한 줄 입력. 동의·키 규칙은 `exaone_chat`과 같고 추출 요청 한 번으로 `{title,date,start,end,allDay}`. 일정이 아니면 `schedule_unclear`(일반 대화로 넘기지 않음) |
| `reminder_get` | 없음 | 일정 알림 몇 분 전(`null`=알리지 않음, 0·5·10·15·30·60) |
| `reminder_set` | minutes | 위 값만 허용해 설정 파일에 저장한 뒤 같은 값 |
| `reminder_take` | 없음 | 아직 표시하지 않은 알림 `[{title,startAt,minutesLeft}]`을 꺼낸다 |
| `docs_show` | 없음 | 키가 있으면 단일 편집 창을 열고 없으면 invalid_key |
| `docs_status`, `docs_rules`, `docs_templates` | 없음 | 상태, 서식 규칙, AI 양식 |
| `docs_create`, `docs_md_check` | markdown | 빈 문서 또는 마크다운으로 HWPX 생성, 마크다운 검사 |
| `docs_file_open`, `docs_file_close` | 없음, acceptOpen | 파일 읽기, Studio 로드 후 저장 대상 전환 |
| `docs_file_save` | data, format, saveAs | 현재 파일 또는 다른 이름으로 원자적 저장 |
| `docs_transform`, `docs_paragraph` | data와 cover 또는 문단 위치 | 규칙 적용·표지 삽입 또는 문단 증거값 |
| `docs_ai_preview`, `docs_ai_send`, `docs_ai_cancel` | 양식·필드·선택 원문, previewId·confirmed, 없음 | 매번 전송 미리보기, 확인 후 1회 전송, 취소 |
| `docs_close` | 없음 | 변경 확인 후 창 종료 |

편집 창의 앱 명령은 최상위 페이지에만 전달된 창별 인증값을 요구한다. [전체 IPC 표](docs-helper.md#8-ipc)를 참고한다.

실패는 문자열 코드로 구분한다. 입력·암호·파일 관련 코드는 `invalid_input`, `invalid_envelope`, `locked`, `busy`, `already_exists`, `cancelled`, `storage_error`다. AI 연결에서는 `invalid_key`, `authentication`, `rate_limit`, `connection`, `invalid_response`, `unverified`(키 확인 불가), `consent_required`(AI 대화 동의 전)를 추가로 사용한다. 자격 증명 관리자 읽기·쓰기·삭제 실패는 `credential_error`다. 일정 저장소 오류 `storage_error`와 구분한다. UI는 예상하지 못한 오류도 일반 안내로 처리한다. 오류에 파일 경로, 인증 헤더, 키, 일정 내용, 외부 응답 원문을 넣지 않는다.

## 저장과 인계

[MOVE-02A](move-format.md)의 저장소와 백업 암호화 형식을 사용한다. 한 Windows 사용자당 시험판 저장소 하나를 관리한다. 정식 앱의 프로필 선택과 병합 IPC를 대신하는 제한된 시험용 명령이다. 저장소 생성 시 기존 파일을 교체하지 않는다. 시작할 때 기존 저장소가 있으면 잠금 상태다. 잠금, 설정 창 종료, 앱 재시작 후 재인증을 확인한다. Windows 세션 잠금과 무입력 자동 잠금은 별도 실기 검증이 필요하다.

일정은 일회성 서울 시각 `YYYY-MM-DDTHH:mm:00+09:00`으로 입력하며 코어에서 날짜와 제목을 검증한다. 파일에는 UUID v4, Asia/Seoul, 반복 없음, 빈 알림 목록을 기록한다. 백업에는 일정 이외의 설정이나 EXAONE 인증정보를 넣지 않는다. 복원 시 인증과 본문 검증을 먼저 수행하고 지원하지 않는 반복, 알림 기록 등은 유실시키지 않도록 파일 전체를 거부한다. 원본 백업도 변경하지 않는다.

내보내기는 네이티브 저장 대화상자로 새 파일에만 허용한다. 가져오기는 일정이 0건인 열린 저장소에서 명시적 확인 후 네이티브 열기 대화상자로 진행한다. 입력한 백업 암호로 연 파일의 내용을 대상 저장소 암호로 다시 암호화한다. 취소, 인증 실패, 저장 실패 시 기존 저장소를 유지한다. 저장소 삭제와 이전 PC 원격 정리는 수행하지 않는다. 같은 Windows 계정을 인계하는 환경에서는 가상 자료로만 검증한다.

## EXAONE 연결

저장소 암호와 API 키는 독립적이다. 키는 현재 Windows 사용자의 자격 증명 관리자(`CRED_TYPE_GENERIC`, `CRED_PERSIST_LOCAL_MACHINE`, 대상 `kr.or.auc.andomi.spike-s1s2/exaone-api-key`)에 저장하고, 재실행하면 자동으로 불러온다. 저장값은 설정의 키 삭제나 앱 제거 때 **앱 데이터 삭제**를 선택한 경우에만 지운다. 저장에 실패하면 메모리에만 두지 않고 이전 상태를 유지한다. 키를 처음 등록하거나 교체할 때는 저장 전에 아래 고정 문장으로 LG 공식 `https://api.exaone.ai/v1/chat/completions`에 최소 요청(`max_tokens` 16, 20초 제한) 한 번을 보내 응답 상태만 확인한다(사용자 요청으로 변경, 2026-12-19). 일정 동작과 설정 창을 여는 과정에서는 API를 호출하지 않는다. 연결 시험은 사용자가 고정 문장을 미리 보고 승인할 때마다 한 번 요청한다.

> 연결 확인용입니다. 안녕하세요 라고만 답하세요.

EXAONE이 HTTP 429를 주면 `rate_limit`("요청이 잠시 많습니다. 몇 초 뒤 다시 시도하세요")이다. `Retry-After`가 5초 이하의 초 단위 값이면 그만큼 기다렸다가 한 번만 다시 보낸다(잠금·취소되면 보내지 않음). AI 대화는 설치 후 첫 전송 때 한 번 받은 동의(체크박스)를 `settings.json`에 저장하고, 이후 메시지마다 확인 창을 띄우지 않는다. 코어도 동의 전에는 `exaone_chat`을 거부한다. 공문서 도우미 전송은 매번 미리보기와 확인을 유지한다. 일정 추출 응답은 JSON 형식·알려진 필드·날짜 범위(오늘 기준 -1년~+5년)·시각 형식·종료>시작을 로컬에서 검증하고, 실패하면 같은 질문을 일반 대화로 다시 보낸다. 등록은 사용자가 카드에서 [등록]을 누를 때 `trial_add`로만 저장한다. 저장소 형식에 종료·종일 필드가 없어 제목 뒤에 `(~HH:MM)`·`(종일)`을 붙이고 종일은 00:00으로 저장한다.

일정 알림은 열린 저장소의 일정 사본(메모리)으로 15초마다 계산해 말풍선에 띄운다. 잠금·무입력·창 닫기로 세션이 끝나면 사본을 지우므로 알리지 않는다. 이미 띄운 알림은 일정 ID와 시각의 해시만 설정 파일에 남겨 재실행 후에도 다시 띄우지 않으며, 시작 1분이 지난 일정은 알리지 않는다. 설정 파일에는 키, 일정 제목, 일정 시각을 쓰지 않는다.

모델은 `k-exaone`이다. 키는 Bearer 헤더에만 쓰고 도구 호출·첨부·일정 내용·대화 기록을 포함하지 않는다. 리디렉션과 자동 재시도를 금지하고 대기 시간과 응답 크기를 제한한다. 응답에 예상한 인사말이 있는지 확인한다. CI에서는 실제 API 키를 사용하지 않는다.

## 빌드와 확인

`.github/workflows/windows-build.yml`에 `develop` push를 추가한다. 기존 `main` 경로를 유지한다. 시험 대상은 캐릭터를 포함하는 `spike-s1s2` 작업이다. 설치·실행·제거와 캐릭터 자동 검사가 통과한 빌드의 커밋과 패키지 버전을 함께 기록한다. 기존 캐릭터 검사만으로 새 기능의 실제 Windows 동작이 검증되지는 않는다.

1. 트레이에서 설정을 두 번 열어 한 창만 나타나는지 확인한다. 기존 캐릭터를 움직이고 카드에 연습 파일을 놓아 본다.
2. 가상 일정 한 건을 추가해 잠금과 재실행 후 다시 열고, 오답 암호에서 내용이 노출되지 않는지 확인한다.
3. 다른 암호로 백업하고 빈 별도 시험 환경에서 복원한다. 일정이 있는 환경, 손상된 백업, 잘못된 암호, 대화상자 취소도 확인한다.
4. 키 등록과 교체, 삭제, 창 닫기 후 상태를 검사한다. 앱 재실행 후 키가 자동으로 불러와지는지, 잠금·5분 무입력 후 키 재입력 없이 메뉴로 돌아오고 일정만 잠기는지, 키 삭제 후 자격 증명 관리자에서 항목이 사라지는지 확인한다. 실제 외부 요청은 사용자 본인이 연결 시험에 동의한 경우에만 수행한다.
