# R11 · auc-docs 스킬을 Python 없이 (Rust 이식)

## 사용자 요청 (원문)
> 2는 파이썬을 설치하지 않고 할 수 있는 방법을 찾아보자. 스킬을 rust로 변환한다음에 쓰는건?

(앞 맥락: R10에서 auc-docs 원본 Python 생성기·개인정보 검사기를 안도미가 실행하게 했지만, 직원 PC에 Python과 원본 스킬 설치, `ANDOMI_PYTHON`·`ANDOMI_AUC_DOCS` 환경 변수가 필요하다. 이를 없애고 싶다.)

## 도티 메모 (결정은 직접)
- 원본: `~/auc-ref/skill/auc-docs` — `scripts/{hwpx_io,build_hwpx,yoji,report,report_b,gongmun,check_privacy}.py`(약 1,000줄), `reference/*.md`, `templates/*.hwpx`, `SKILL.md`. 테스트 기준으로 `~/auc-ref/samples/*.hwpx`.
- 이미 있는 것: R9의 `crates/andomi-hwpdoc/src/auc.rs`(내장 서식 4종 + rhwp 생성), R10의 `spikes/s1s2/src-tauri/src/docs_helper/skill.rs`(Python 실행 경로).
- 목표: 원본 Python과 같은 결과(같은 입력 JSON → 같은 HWPX 구조·서식, 같은 개인정보 차단 규칙)를 Rust로 내고, Python 실행 경로와 환경 변수 의존을 앱에서 없앤다. 대화형 순차 질문은 R9 흐름을 쓴다.
- 검증: 원본 샘플 입력으로 Python 결과와 Rust 결과를 비교하는 테스트(XML 수준 비교, 차이가 있으면 이유 기록). 이 비교에 쓰는 Python은 개발용 테스트에서만, 앱 빌드·실행에는 넣지 않는다.
- Python 경로 코드를 지우는 것은 "삭제"가 아니라 대체 구현의 일부로 허용한다. 다른 파일 삭제는 목록으로 보고.
- 업데이트(R10 ③)는 사용자가 보류했다. 건드리지 않는다.

## 환경·검증
- `AGENTS.md`를 따른다. `cargo fmt --all -- --check`, `cargo test --offline --locked`, Windows 대상 clippy `-D warnings`(zig 래퍼), `node --check`, `spikes/s1s2/dev/studio-test.mjs`. 프로브는 `timeout 60`. 새 crate는 `cargo deny check`.

## 금지
- 커밋·푸시·태그 금지. 이 파일 수정 금지. `.claude/`, `apps/desktop` 건드리지 않음.

## 끝나면 보고
이식 범위(완료/차이), 원본 대비 비교 결과, 바뀐 파일, 검증 결과, 사용자 안내 변경점.
