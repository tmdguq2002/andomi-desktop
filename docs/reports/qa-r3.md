# QA-R3 · BE-02 공통 API

2026-12-16, be-02-api `1049c307aef743f57b10e4cb00d6f839470247b9` 기준. 루트 docs/architecture.md §5·§7.3 및 docs/tasks.md의 BE-02와 대조했다.

**BE-02 범위 승인.** Critical 0, High 0, Medium 0, Low 1.

## Linux 로컬 검증

- `cargo test --offline --locked -p andomi-api --features codegen` 단위 43건과 골든 41건 통과.
- `cargo run --offline --locked -p andomi-api --features codegen --bin andomi-api-codegen -- --check` 및 `tsc --noEmit --strict apps/desktop/src/generated/andomi-api.ts` 통과.
- naming.rs에서 보호 목록에 포함된 입력과 같은 작업의 기존 결과는 overwrite에서도 다른 이름을 찾는다. fail은 OUTPUT_EXISTS로 끝난다. 한글 정규화, UNC, 긴 경로와 충돌 번호 검사 통과.
- settings.rs에서 위치와 배율을 양쪽 순서로 적용해도 두 값이 유지된다. position, lastOptions, suffix만 명시적 null로 지울 수 있다. 타입과 생성물에는 SettingsPatch, app://settings, Rect, HelperAvailability가 반영됐다.
- page_range.rs에서 중복과 순서를 유지하고 선택 쪽수 합계 상한을 적용한다.

## Low R3-1

crates/andomi-api/src/page_range.rs 138행은 숫자 변환 실패 시 u32::MAX로 대체한다. 별도 실행으로 `parse_page_ranges("4294967296", u32::MAX)`가 오류 대신 4294967295쪽을 반환함을 재현했다. 문서 전체가 정확히 4294967295쪽인 경우에만 발생한다. 변환 실패 시 OutOfRange를 반환하고 해당 경계값 회귀 테스트를 권한다.

## 후속 검증

BE-10에서 Windows 파일 ID 기반 별칭 보호와 경쟁 상황의 원자 저장, BE-12에서 실제 설정 잠금·저장·이벤트 발행과 도우미 ID·접미사 검증 및 자연 정렬을 확인해야 한다. 이번 검증은 순수 함수와 통신 계약에 한정한다.

## R3-1 재검증

2026-12-16 `50918df` 승인. R3-1 해결. `cargo test --offline --locked -p andomi-api --features codegen` 단위 44건과 골든 41건 모두 통과했다. 회귀 테스트에서 최댓값 4294967295쪽은 허용하고 4294967296은 단일 쪽, 범위 끝 및 열린 범위 시작 모두 OutOfRange로 거부했다. 남은 결함 없음.
