# 안도미 데스크톱 도우미 구현 작업 목록

- 기준 문서: `docs/architecture.md` (T1 설계 v1)
- 담당: **BE**(Backend: Rust 코어, 워커, 처리기, 패키징, CI), **FE**(Frontend: TS/React UI, 애니메이션), **DS**(Data Scientist: 모델 선정·변환·벤치마크, 자산 파이프라인), **QA**(테스트 설계, 픽스처, 자동 테스트, 사용자 실기 테스트 지원)
- 실기 테스트는 사용자가 한다(`docs/test-checklist.md`). QA는 체크리스트 유지와 결과 분류를 맡는다.
- 단계: Phase 0 기반·스파이크 → Phase 1 P0 기능 → Phase 2 로컬 테스트 배포 → Phase 3 P1(얼굴 블러, 한글→PDF) → Phase 4 Store 제출 → Phase 5 P2 → **Phase 6 AI 에이전트(마지막)**
- 공통 완료 기준: 리뷰 통과, CI 녹색, 새 의존성의 라이선스가 `cargo-deny`/`license-checker` 허용 목록에 있음.
- 사용자 선택 3C에 따라 독립 작업을 병렬 진행한다. BE-10 이후 BE-13, DS-03과 경량화 실험, MOVE-01 이후 개인 일정 설계·화면 모형은 서로의 완료를 기다리지 않는다. 메모리 사용이 큰 모델 작업은 한 번에 하나씩 실행한다. 각 구현은 QA 이후 통합한다.

## Phase 0: 기반과 스파이크

| ID | 담당 | 작업 | 선행 | 완료 기준 |
|---|---|---|---|---|
| BE-01 | BE | 저장소 골격: Cargo workspace(`andomi-api`, `andomi-processors`, `andomi-worker`, `src-tauri`), `cargo-deny` 설정(AGPL/GPL 차단) | 사용자: GitHub 저장소 생성 | `cargo test` 녹색, deny 규칙이 GPL crate 추가 시 실패하는 것 확인 |
| FE-01 | FE | 프런트 골격: Vite + React + TS + bun, 창별 엔트리(pet/stage/settings/options), `ipc/mock.ts` | BE-01 | `bun run dev`로 브라우저에서 mock 코어 기반 pet 화면 표시, vitest 녹색 |
| BE-02 | BE | `andomi-api`: §5 타입 전체, 오류 코드, 명명 규칙(§5.6), 페이지 범위 파서, JSON Schema/TS 생성, 생성물 diff CI 검사 | BE-01 | 명명/범위 파서 단위 테스트(충돌 `(2)`, 한글 파일명, UNC, 260자 초과), TS 타입이 `apps/desktop/src/generated`에 생성됨. `OUTPUT_EXISTS`, 필드 단위 `SettingsPatch`와 병합 함수(§5.7), 겹치는 쪽 범위 허용과 쪽수 상한(§7.3) 테스트 |
| BE-03 | BE | CI `ci.yml`(ubuntu): fmt/clippy/test, 프런트 lint/test, 라이선스 검사 | BE-01, FE-01 | PR에서 자동 실행 |
| BE-04 | BE | CI `windows-build.yml` 뼈대 + `make-test-cert.yml`: `--no-bundle` → stage-layout → makeappx → signtool → NSIS → 러너 설치/실행/제거 스모크 (S6) | BE-01, 사용자: Secret 등록 | Artifacts에 msix+cer+install.ps1 zip, dev-setup.exe 생성. 러너에서 설치와 10초 생존 확인 |
| DS-A1 | DS | 자산 파이프라인 v1 (§6.2): `poses.yaml`, 레이어 제어 렌더, 트림, 앵커, 다중 배율, 히트마스크, `sprites.json`, contact sheet. PyMuPDF는 `tools/` 전용 | - | 11개 포즈(§6.1 표 + 턴어라운드 분리 + 반전본) 산출, 원본 sha256 검증, 원본 파일 불변(해시 동일), 재실행 시 바이트 동일 |
| DS-A2 | DS | MSIX 로고와 트레이 아이콘 생성(scale-100~400, ICO) | DS-A1 | 매니페스트 필수 로고 전부 존재, 작은 크기에서 형태가 식별됨(리뷰) |
| BE-05 | BE | 스파이크 S1/S2용 최소 빌드: 투명 pet 창, 드롭 이벤트 좌표 로그, 히트마스크 클릭 통과 토글 (제품 코드와 분리된 `spikes/` 브랜치) | BE-04, DS-A1 | CI 산출물로 사용자에게 전달 가능 |
| QA-01 | QA | 테스트 픽스처 수집: 공개 가능 이미지(인물/단체/물체/로고), PDF(한글 생성, 스캔, 양식, 암호, 손상, 500쪽), HWP/HWPX 샘플(직접 작성), 라이선스 기록 | - | `tests/fixtures/README`에 출처와 라이선스, 실제 공문서·개인정보 없음 |
| QA-02 | QA | `test-checklist.md`의 S1/S2 절차로 사용자 실기 테스트 진행 지원, 결과 분류 | BE-05 | 결과 기록. **Tauri 유지/WPF 폴백 ADR 작성(BE와 공동)** |

## Phase 1: P0 기능

| ID | 담당 | 작업 | 선행 | 완료 기준 |
|---|---|---|---|---|
| BE-10 | BE | 워커: NDJSON 루프(§5.5), hello/capabilities/run/cancel/ping/shutdown, 협조 취소, 임시 파일 → 원자 rename, `--selftest` | BE-02 | 프로토콜 계약 테스트(골든 JSON), 취소 3초 내 응답, 강제 종료 시 임시 파일 정리. 저장 직전에 같은 이름이 생겨도 덮어쓰지 않음, 다른 경로로 가리킨 원본도 파일 ID로 보호(§5.5, §5.6, Windows CI) |
| BE-11 | BE | 코어: JobQueue, Supervisor(지연 시작, 5분 유휴 종료, 크래시 재시작 제한, 타임아웃), 이벤트 100ms 합치기, history.jsonl | BE-10 | 통합 테스트: 워커 강제 크래시 → `WORKER_CRASHED` 이벤트, 큐 20개 초과 거부 |
| BE-12 | BE | 코어: Tauri 명령/이벤트 전체(§5.3, §5.4), HelperRegistry(`helper.json` 로드·검증), 설정 저장(§5.7), `jobs_preflight`의 합치기 기본 순서(자연 정렬 함수는 `andomi-api`에 추가, §5.3), 로그(마스킹, 회전), `logs_export` | BE-02, BE-11 | 명령별 단위 테스트, 서로 다른 설정 필드를 동시에 저장해도 둘 다 유지, `2월.pdf`가 `10월.pdf`보다 앞, capability 최소 권한(fs/shell 플러그인 없음) |
| BE-13 | BE | 처리기 `pdf-merge`/`pdf-split` (PDFium, 암호/손상/DRM 판별, 4가지 나누기 모드) | BE-10, QA-01 | 픽스처 전체 통과(Linux CI), 500쪽 나누기 30초 이내(CI 기준), 쪽 수와 순서 검증. 합치기는 `inputs` 순서 그대로, 겹친 범위(`1-3,3-5`)와 중복 쪽(`1,1,2`) 처리 |
| DS-01 | DS | 배경 제거 후보 확보: IS-Net, BiRefNet-lite, U²-Netp ONNX + 라이선스 원문 보관 + `models.lock.json`(URL, 리비전, sha256) | - | 세 모델의 라이선스 원문 파일과 해시 기록, RMBG 계열 미포함 확인 |
| DS-02 | DS | 벤치마크: 테스트 세트 40~60장 × 모델 × fp32/fp16/int8, 저사양 프로필(스레드 2, 메모리 측정), 정성 평가 | DS-01, QA-01 | 보고서(표 + 예시 그리드), §9.1 결정 규칙에 따른 추천 1개(+빠름 모드 여부). 사용자 승인 |
| DS-03 | DS | P0 · 2A 승인 모델 IS-Net general-use fp16 전/후처리 명세, 리사이즈, 정규화, 마스크 업샘플, 가장자리 처리 | DS-02 승인 | BE가 구현할 수 있는 수식/파라미터 문서 + 골든 출력 5장(IoU 기준 0.98) |
| [DS-02A](reports/ds-02a.md) | DS | P1 · BiRefNet-lite 경량화 실험. 메모리 제한 아래 축소 입력 가능 여부 검증 | DS-02 승인 | 원본 대비 속도·메모리·품질 또는 불가 사유와 근거 기록. 기본 패키지에는 포함하지 않음 |
| BE-14 | BE | 처리기 `bg-remove` (ORT load-dynamic, ModelStore sha256 검증·지연 로드, EXIF, 50MP 제한, batch) | BE-10, DS-03 | 골든 IoU ≥ 0.98, 실패 코드(손상, 초과) 테스트, 워커 셀프테스트 포함 |
| FE-10 | FE | pet 창: 스프라이트 렌더(배율별), 대기 애니메이션, 위치 드래그 이동과 저장(`position`만 패치), 움직임 줄이기 | FE-01, DS-A1 | mock에서 동작, 60초 무입력 시 애니메이션 정지 |
| BE-15 | BE | 창 관리: pet 창 속성, 메뉴 크기 전환, HitTester(폴링+히트마스크), 드롭 이벤트 논리 px 변환 → `pet://drag`, 트레이, 프레젠테이션 모드 숨김, 단일 인스턴스 | BE-12, QA-02(ADR) | Windows CI 빌드, 사용자 실기 S1/S2 재확인 |
| FE-11 | FE | 카드 메뉴: 호버/drag-enter 열기, 카드 판정(`elementFromPoint`), preflight 기반 강조/흐림, 카드 클릭 → 파일 선택, 키보드 탐색 | FE-10, BE-12 | mock 드래그 이벤트 시나리오 테스트, 키보드만으로 제출 가능 |
| FE-12 | FE | stage 창: 액터 등장/걷기/작업 중/완료/실패 연출(§6.4), 말풍선 진행률, 최소 노출 0.8초 | FE-10 | mock 작업 이벤트 재생 테스트, 스토리 녹화 GIF 리뷰 |
| FE-13 | FE | 결과 토스트: 파일명, 기능명, 요약, [폴더 열기](`shell_reveal`), [다르게](옵션 패널 → `jobs_rerun`), 오류 토스트 [자세히] | FE-12 | 오류 코드 전부의 사용자 문구 표(QA 리뷰). `OUTPUT_EXISTS`와 `OUTPUT_DENIED` 문구 구분 |
| FE-14 | FE | 옵션 UI: JSON Schema 기반 자동 폼 + PDF 합치기 순서 정렬 UI + 나누기 범위 입력(검증 메시지) | FE-11 | 범위 문법 오류 즉시 표시, 겹친 쪽은 알리되 실행 허용, 합치기는 `normalizedInputs`로 시작해 드래그로 변경하고 `inputs` 순서로 제출 |
| FE-15 | FE | 설정 창: 크기, 항상 위, 프레젠테이션 숨김, 클릭 동작, 로그인 시 실행, 도우미 켜기/접미사, 로그 내보내기, 앱 정보·제3자 고지 | BE-12 | 설정 저장과 재시작 후 유지, 바꾼 필드만 전송, `app://settings`로 다른 창의 변경 반영 |
| BE-16 | BE | 도우미 매니페스트 3종(`bg-remove`, `pdf-merge`, `pdf-split`)과 `redirect` 동작, speech 문구 | BE-12, FE-11 | 카드 3장 표시, PDF 1개를 합치기에 드롭 → 대기 안내 |
| QA-10 | QA | 자동 테스트: 처리기 픽스처 매트릭스, 프로토콜 계약, E2E(tauri-driver, Windows 러너: 설정 창, 카드 클릭 → 파일 선택 → 결과 파일 존재) | BE-13, BE-14, FE-13 | `windows-build.yml`에서 E2E 녹색 |

## Phase 2: 로컬 테스트 배포 (사용자 PC)

| ID | 담당 | 작업 | 선행 | 완료 기준 |
|---|---|---|---|---|
| BE-20 | BE | MSIX local-test 매니페스트 완성: runFullTrust, StartupTask(Enabled=false), longPathAware, 로고, `resources.pri` | BE-04, DS-A2 | 러너 설치 스모크 통과 |
| BE-21 | BE | StartupTask WinRT 연동(S7), 상태 동기화(DisabledByUser 안내) | BE-20 | 사용자 실기에서 재로그인 자동 실행 확인 |
| BE-22 | BE | WebView2 버전 확인과 안내, `install.ps1`(인증서 등록 관리자 상승 → Add-AppxPackage), 산출물 zip 구성, ThirdPartyNotices 생성 | BE-20 | 체크리스트의 설치 단계와 일치 |
| QA-20 | QA | `test-checklist.md` 1차 실행 지원: 설치, P0 기능, 성능, 환경 항목 결과 수집 → 이슈 등록 | BE-22, QA-10 | 체크리스트 결과표, 차단 이슈 0 |

## Phase 3: P1 기능 (이번 범위)

| ID | 담당 | 작업 | 선행 | 완료 기준 |
|---|---|---|---|---|
| DS-10 | DS | 얼굴 검출 모델 선정: YuNet(라이선스 원문 재확인), BlazeFace(ONNX 변환 검증), UltraFace 비교. 단체 사진 작은 얼굴 재현율, 타일 추론 파라미터 | QA-01 | 재현율/정밀도 표, 추천 1개 + 임계값 2단계(기본/더 꼼꼼히), 라이선스 원문 보관 |
| BE-30 | BE | 처리기 `face-blur`: 검출(타일+NMS) → 타원 마스크 blur/mosaic/solid, 원본 포맷 보존, GPS EXIF 제거 옵션, 0개 검출 처리 | DS-10, BE-14 | 단체 사진 픽스처에서 DS 기준 재현율 충족, 0개면 파일 미생성 |
| FE-30 | FE | 얼굴 블러 카드, 옵션(스타일, 강도, 꼼꼼히), 요약 "얼굴 N개" | BE-30, FE-14 | 다르게 → 강도 변경 재실행 |
| BE-31 | BE | 처리기 `hwp-to-pdf`: 한글 ProgID 감지(capabilities), STA 스레드 COM, Open/SaveAs PDF, 타임아웃과 Hwp.exe 정리, 오류 매핑(`DEPENDENCY_MISSING/FAILED`) (S5) | BE-10 | Windows 러너에서는 "한글 없음" 경로만 자동 테스트. 사용자 PC(한글 설치)에서 변환 성공 |
| BE-32 | BE | 한글 보안 승인 처리: local-test는 `unvirtualizedResources` + 보안 모듈 등록 실험, Store판은 승인 안내 모드. 채널별 매니페스트 분기 | BE-31 | 두 방식 모두 사용자 실기 결과 기록, ADR |
| FE-31 | FE | 한글→PDF 카드: 한글 없음 상태(회색, 자물쇠, 안내), 승인 창 안내 말풍선 | BE-31 | 미설치 PC 시나리오 체크리스트 통과 |
| QA-30 | QA | P1 체크리스트 항목 추가 실행 지원(한글 버전별, 한글 실행 중, 미설치) | BE-32, FE-31 | 결과표 |

## Phase 4: Store 제출

| ID | 담당 | 작업 | 선행 | 완료 기준 |
|---|---|---|---|---|
| BE-40 | BE | store 매니페스트 템플릿(Partner Center Identity/Publisher 변수), `release.yml`(`.msixupload`, WACK 시도) | QA-20, 사용자: Partner Center 앱 이름 예약 | 태그 푸시로 업로드 파일 생성 |
| QA-40 | QA | §8.6 인증 체크리스트 점검, WACK(러너 또는 사용자 PC) 결과, 스크린샷 제작 | BE-40, QA-30 | 체크리스트 전 항목 확인 |
| FE-40 | FE | Store 목록 자산: 스크린샷 연출, 설명문 초안(한글 필요 명시), 개인정보처리방침 초안(로컬 처리, 수집 없음) | QA-40 | 사용자 검토 완료 |
| QA-41 | QA | Store판 설치 후 체크리스트 재실행(테스트판 제거 후) | 사용자: 제출과 인증 통과 | 회귀 없음 |

## Phase 5: P2

| ID | 담당 | 작업 | 선행 | 완료 기준 |
|---|---|---|---|---|
| DS-50 | DS | 해상도 키우기 모델(Real-ESRGAN general-x4v3) 변환·타일 파라미터·속도 측정 | - | 저사양 2MP 입력 x2 시간 보고 |
| BE-50 | BE | `upscale` 처리기 + MSIX 선택적 패키지 분리 검토 | DS-50 | 기본 패키지 크기 불변 |
| BE-51 | BE | PDF 책갈피 보존(lopdf 후처리), 이미지 → PDF 합치기 | BE-13 | 픽스처 통과 |
| FE-50 | FE | 추가 작화 반영(frames 애니메이션), 탐색기 우클릭 메뉴 검토 | 작화 수령 | |

## 독립 선행 검증 · K-EXAONE 2.5

> 2026-12-16 사용자가 LG AI연구원 K-EXAONE 2.5 API를 선정하고 가상 문장으로 개발용 실제 호출을 승인했다. [검증 계약](architecture.md#101-개발용-exaone-검증-계약-ar-60)에 따라 앱 개발과 분리한다.

기본 설치 파일은 500MB 이하를 목표로 하며 생성형 모델을 포함하지 않는다. 사내 서버에 GPU나 모델 실행 환경을 요구하지 않는다. 기존 파일 처리와 로컬 알림은 API 연결에 의존하지 않도록 한다.

| ID | 담당 | 작업 | 선행 | 완료 기준 |
|---|---|---|---|---|
| AR-60 | Architect | P0 · EXAONE 연동 경계와 모의 응답 계약 설계 | 제공자 결정 완료 | 외부 전송 기본 끔, 전송 전 확인, 개인정보·내부 문서 전송 금지, 파일 경로와 도구 결과 자동 전송 금지, 키 관리 및 장애 처리 명세 |
| QA-59 | QA | P0 · 모의 검증 시나리오 검토 | AR-60 | 가상 입력으로 미승인 전송, 취소, 잘못된 도구 요청, 호출 한도 초과, 연결 끊김에 대한 기대 결과와 검증 방법 기록 |
| BE-59 | BE | P0 · Rust 개발용 어댑터와 가상 일정 검증 도구 구현 | AR-60 | 명시적 동의 시에만 고정 문장 1회 전송, 모의 성공·오류 검사 통과 |
| QA-59B | QA | P0 · 개발용 도구 검증 | BE-59, QA-59 | 미동의 시 전송 0회, 민감정보 미출력, 앱·워커 의존성 불변 확인 후 실호출 결과 판정 |

## 개인 EXAONE 키 설정

| ID | 담당 | 작업 | 선행 | 완료 기준 |
|---|---|---|---|---|
| KEY-01 | Architect | P0 · 개인 키 보관 및 인사이동 설계 | 사용자 결정 | 아키텍처 §10.2에 저장 정책과 IPC 정의 |
| KEY-02 | BE | P0 · 키 관리 IPC | KEY-01 | UX-CHANGE-01로 개정: Windows 자격 증명 관리자(`<identifier>/exaone-api-key`)에 저장하고 재실행 시 자동 로드. 상태 `none`/`saved`, 오류 `credential_error`. 잠금·무입력·종료는 메모리 캐시만 비우고 키 삭제만 저장값을 지움. 교체·삭제 및 오류 검증(§10.2) |
| UX-CHANGE-01 | Architect·BE·FE·QA | P0 · 사용자 요청 3건: 앱·바로가기 이름 "안도미"(예전 `AndomiSpikeS1S2` 설치는 새 설치가 정리), "개인 API 키 발급받으러 가기" 링크, 키를 자격 증명 관리자에 저장 ([ux-change-01.md](ux-change-01.md): BE-UX-01~03, FE-UX-01~02, DOC-UX-01, QA-UX-01) | KEY-01, 사용자 결정 | CI 녹색, `docs/reports/qa-ux01.md` 차단 결함 0, 실기 S0(예전 이름 설치에서 업그레이드: 앱 1개·자동 실행 1개·일정 유지·옛 바로가기 없음) 통과. 제거 시 앱 데이터 삭제 선택 때만 키 삭제, 인계 전 키 삭제 안내가 README·점검표에 있음 |
| KEY-03 | FE | P0 · 개인 키 설정 | KEY-01 | 입력 마스킹, 삭제 확인, 공용 계정·인사이동 안내 |
| KEY-04 | QA | P0 · 저장 정책 검증 | KEY-02, KEY-03 | 가짜 키로 상태 전환과 노출 방지 확인, Windows 미검증 항목 명시 |

## 개인 일정 및 암호화 백업 (사용자 선택 1A)

아키텍처 §10.3에 따라 서버 없이 개인 암호와 암호화 파일로 이동한다. EXAONE 개인 키가 없어도 동작해야 한다. 설계 승인과 실제 저장·복원 기능의 구현 완료를 구분한다.

| ID | 담당 | 작업 | 선행 | 완료 기준 |
|---|---|---|---|---|
| MOVE-01 | Architect | P0 · 개인 일정 잠금, 암호화 백업, 화면 계약 | 사용자 1A | §10.3에 키 독립성, 백업 범위, 암호 분실 한계, 복원 충돌·취소 규칙 확정 |
| MOVE-02A | Architect | P0 · [저장 형식과 IPC 명세 v1](move-format.md) | MOVE-01 | 암호화 매개변수, 지원 버전·상한, 회차·알림 식별, 오류, 테스트 벡터 정의 |
| MOVE-03A | FE | P0 · 일정과 설정의 독립 모의 화면 | MOVE-01 | 가상 데이터만 사용해 잠금, 추가·완료, 복원 미리보기, 충돌·취소, 별도 삭제 확인 시연 |
| MOVE-02B | BE | P0 · 개인별 암호화 저장소, 일정 및 로컬 알림 | MOVE-02A | 재실행 잠금, 잠금 중 노출 차단, 키 변경·분실과 무관한 조회·알림 |
| MOVE-02C | BE | P0 · 암호화 내보내기, 검증·복원, 이전 PC 정리 | MOVE-02B | 인증정보 제외, 실패 시 원본 보존, 중복 알림 방지, 자동 삭제 없음 |
| MOVE-03B | FE | P0 · 실제 코어 연동 | MOVE-03A, MOVE-02C | 모의 데이터 제거, 암호 분실 안내, 잠금 시 화면 비움, 충돌과 별도 정리 확인 |
| MOVE-04 | QA | P0 · 공용 PC 인계·복원 검증 | MOVE-02C, MOVE-03B | 타 사용자 노출 방지, 잘못된 암호·손상·중단 시 원본 유지, 같은 파일 재복원 후 중복 0건 |

## Phase 6: AI 에이전트 (마지막 단계)

직원 배포는 보류한다. 사용자가 LG에 기관 공동 이용 가능 여부를 확인한다. 배포 전 [이용약관](https://docs.exaone.ai/ko/terms/terms-of-service)에 따른 직원 이용 범위와 키 발급 방식, 데이터 보관·학습 조건을 확인하고 기관 보안 검토를 거친다.

| ID | 담당 | 작업 | 선행 | 완료 기준 |
|---|---|---|---|---|
| BE-60 | BE | `ToolRegistry`: helper.json `agentTool` + optionsSchema → 도구 정의 자동 생성, `origin:"agent"` 제출과 쓰기 전 확인 | Phase 4 완료, 사용자: 제공자 결정 | 도우미 6종이 도구로 노출되고 확인 카드가 동작 |
| BE-61 | BE | `AgentHost` + `LlmProvider` 구현체 1개(K-EXAONE 2.5 API), 프록시 설정, 네트워크는 코어로만 제한 | BE-60, QA-59 | 워커 네트워크 미사용 유지(감사), 개인정보처리방침과 보안성 검토 갱신 |
| FE-60 | FE | `chat` 창, pet 클릭 동작 "대화창 열기", 도구 실행 진행/결과를 기존 stage 연출과 연결 | BE-61 | 대화에서 "이 PDF 3쪽까지 잘라 줘" → split 실행 |
| QA-60 | QA | 에이전트 안전 테스트: 첨부 외 경로 접근 차단, 확인 없이 쓰기 금지, 오프라인 시 안내 | FE-60 | 체크리스트 추가 |

## 공문서 도우미 (1차)

[OFC-00 설계](docs-helper.md)에 따라 열려 있는 한글 문서를 COM 자동화로 고친다. 범위는 팔레트, 글머리, 표지, 마크다운↔공문서(되돌리기), AI 양식이다. 명패·참석명단, 차트, 지도, 공사 서식 패키지는 2차다. 문서 내용은 매번 확인을 받은 뒤에만 EXAONE에 보낸다. OFC-01, OFC-02, OFC-04는 설계의 계약(§2.6 트레이트, §8 IPC)을 기준으로 동시에 시작한다. 한글이 필요한 확인은 사용자 PC 실기로만 한다.

| ID | 담당 | 작업 | 선행 | 완료 기준 |
|---|---|---|---|---|
| OFC-00 | Architect | 설계: 자동화 방식, 도킹, 서식 규칙, 마크다운 방언과 되돌리기, AI 전송 확인, IPC, 테스트 | 사용자 결정 1~3 | `docs/docs-helper.md` |
| OFC-01 | BE | 순수 crate `andomi-docfmt`: 규칙 JSON(기본값·검증), 마크다운 파서, `DocOp` 조판, 글머리·표지·변환 로직, 역변환과 변환 기록, AI 양식 렌더링·미리보기, 도킹 좌표 `dock::place`, `HwpDriver` 트레이트와 `MockHwp` | OFC-00 | `default-members`에 포함되어 Linux CI 녹색. 설계 §9.1 항목 전부 테스트, 정규형 왕복 속성 테스트 통과, Windows·Tauri 의존 없음, 새 의존성 라이선스 허용 목록 통과 |
| OFC-02 | BE | `hwp_com.rs`(`cfg(windows)`): `windows` crate IDispatch 늦은 바인딩, `hwp-sta` 스레드, 설치 확인, ROT·HWND 연결, `IsWindowEnabled` 사전 검사, 시간 제한, 오류 매핑, `HwpDriver` 구현, `read_range` 방식 선택 | OFC-00(트레이트는 OFC-01과 공유. 먼저 트레이트만 합의해 병합) | Windows CI에서 `Scripting.Dictionary` 늦은 바인딩 테스트와 한글 없음 경로 녹색. **사용자 실기 스모크**(연결, 텍스트 한 줄 넣기, 문단 여백 단위·부호 확인)에서 설계의 미확인 항목(ROT 이름, 여백 단위, 블록 유지, 승인 창 여부) 결과를 설계 문서에 기록 |
| OFC-03 | BE | `docs_helper.rs`: `docpanel` 창 수명·단일 인스턴스·권한 검사(`/docpanel.html`), 도킹 추적(WinEvent 훅, 폴링 대체, 전경 기반 항상 위), IPC·이벤트 전체(§8), `trial_ai.rs` 전송 함수 매개변수화(문서용 한도), 미리보기 보관·1회 사용, 지우기 연동(`clear`/`lock_session`), `capabilities/docpanel.json` | OFC-01, OFC-02(모의 드라이버로 먼저 시작 가능) | 명령별 단위 테스트(라벨·URL 거부, 미리보기 재사용·만료 `preview_expired`, 미확인 전송 0회, 로그에 내용 없음), 기존 `exaone_chat` 한도와 테스트 불변, Windows CI 녹색 |
| OFC-04 | FE | `docpanel.html/css/js`: 팔레트(compact)와 작업 시트(expanded), 한글 없음·연결 끊김·바쁨 상태, 표지 입력, 마크다운 편집·검사 결과·적용·되돌리기, AI 양식 입력, 전송 확인 대화상자(취소 기본 포커스, Esc, 텍스트로만 표시), `docs://*` 이벤트 처리, 브라우저용 `__TAURI__` 스텁 | OFC-00(계약), 통합은 OFC-03 | 스텁으로 모든 상태 화면과 오류 코드 문구 시연, 키보드만으로 조작 가능, HTML 형태 응답이 실행되지 않음, 지우기 이벤트에서 입력·미리보기·응답 비움 |
| OFC-05 | FE | 말풍선 메뉴에 **공문서 도우미** 항목 추가(`trial` → `docs_show`) | 진행 중인 달력 변경의 QA·병합(같은 `trial.*` 파일), OFC-03 | 메뉴에서 열기, 두 번 눌러도 창 하나, 말풍선을 닫아도 팔레트 유지, 기존 메뉴·달력 동작 회귀 없음 |
| OFC-QA | QA | 테스트 계획과 결과: Linux·Windows CI 항목 검토, 가상 연습 문서(HWP) 2종, `test-checklist.md`에 설계 §9.3 실기 점검표 추가, 사용자 실기 지원과 결과 분류(`docs/reports/qa-ofc.md`) | OFC-03, OFC-04, OFC-05. 사용자: 공사 서식 견본 HWP와 로고(없으면 임시 기본값으로 진행) | 점검표 10개 항목 결과표, CI 통과와 실기 확인을 구분, 차단 이슈 0, 미확인 항목 해소 여부 기록, 서식 견본을 받으면 규칙 JSON 값 확정 |
