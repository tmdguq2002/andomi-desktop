# QA-R1d 시험판 0.1.12 (862b0df)

**사용자 PC에서 시험 승인.** 미해결 Critical/High 0건. [일반 CI](https://github.com/tmdguq2002/andomi-desktop/actions/runs/49684461001) 세 작업 및 [Windows](https://github.com/tmdguq2002/andomi-desktop/actions/runs/49684280462) 두 앱 모두 통과했다. 0.1.11에서 install.ps1의 Enter 안내 출력과 입력 대기를 분리했다. 손상 패키지의 오류 안내, MSIX 설치·10초 실행·앱과 인증서 제거, NSIS 설치 및 제거를 확인했다. UI 검사에서 카드 Copy, 빈틈 및 복사 불가 송신자 None, 빠른 드롭 12회 모두 원본 보존과 아래 창 수신 0건을 재확인했다.

두 ZIP을 직접 내려받아 GitHub SHA-256과 일치하며 압축 검사에 통과한 것을 확인했다. GitHub 저장소 접근 권한이 필요하고 보관 기간은 30일이다.

- [Windows x64 시험판 MSIX ZIP](https://github.com/tmdguq2002/andomi-desktop/actions/runs/49684280462/artifacts/16947059180)을 모두 풀고 install.ps1 우클릭 → PowerShell에서 실행 → 테스트 인증서 등록 관리자 확인 → 시작 메뉴의 안도미 스파이크 S1·S2 실행. README.txt의 커밋과 버전이 일치한다. 제거는 uninstall.cmd로 하며 다른 시험 앱이 없으면 인증서도 삭제한다.
- [사용자 계정용 개발판 ZIP](https://github.com/tmdguq2002/andomi-desktop/actions/runs/49684280462/artifacts/16947004280)은 관리자 권한이 없는 경우 선택한다. 압축을 풀고 Andomi-spike-s1s2-dev-setup.exe를 실행한다. 서명되지 않아 조직 정책에 따라 막힐 수 있다. 설정 → 앱에서 제거한다.
- [실기 점검표](https://github.com/tmdguq2002/andomi-desktop/blob/862b0df29dd14633a351b19ae57c60a6e1b10e19/docs/test-checklist.md)대로 복제된 연습 파일만 사용하고 카드가 열린 후 놓는다. 실제 탐색기, 고배율, 첫 입력 감지보다 짧은 전체 드래그는 미확인이다. 로그를 공개하지 않는다.

## 이전 검사 0.1.11 (74eaedf)

**설치 보류.** [Windows 검사](https://github.com/tmdguq2002/andomi-desktop/actions/runs/49683357398)에서 UI 검사는 통과했으나 두 앱 모두 제거 오류 안내 검사 실패. 산출물 API에는 화면 캡처 `ci-ui-smoke-screenshots-0.1.11` 1건(198231 bytes, 16947192757)만 있다. 설치 파일 없음.

## 파일 보호

- N1 High 해결 확인. [대조군 3f4817b 재실행](https://github.com/tmdguq2002/andomi-desktop/actions/runs/49668864733/attempts/2)에서 카드 드롭 직후 `got back: Copy, Move, Link; its file exists: False`로 모의 송신 앱이 시험 파일을 삭제했다. 수정본은 카드에서 Copy만, 빈틈 및 Move/Link 전용 송신자에게 None을 반환했고 모두 원본이 남았다. `crates/andomi-drop/src/target.rs`의 Drop도 복사 허용 여부와 위치에 따라 Copy 또는 None만 돌려준다.
- N2 Medium 재현 조건 통과. `Press::update`가 창 밖 버튼 누름을 관측하면 이동을 기다리지 않고 입력을 받는다. 출발점 250ms 누름 후 캐릭터에 도착해 15ms 뒤 놓기 12회 모두 아래 창 수신 0, None, 원본 존재를 확인했다. 첫 폴링 전에 끝나는 드래그, 실제 탐색기, 고배율은 미확인이다.
- [일반 CI](https://github.com/tmdguq2002/andomi-desktop/actions/runs/49683362040) 세 작업 성공, Rust 20개 통과. 두 앱 MSIX 설치 및 10초 실행 통과. 시험판 로그에서 UI smoke passed 확인.

## 제거 안내와 설치

Medium. 손상 패키지 시험에서 두 앱 모두 오류 사유 Central Directory corrupt 및 종료 코드 10은 확인됐다. 리디렉션된 출력에서 Enter 문구 확인에 실패했다. `packaging/scripts/install.ps1`의 Finish에서 안내 출력과 Read-Host 대기를 분리한 뒤 재검증을 권한다. 실제 대화형 창에서 대기하는지 미확인. 후속 앱·인증서 제거와 NSIS 검사도 건너뛰었다.

다음 Windows 검사 통과 및 QA 승인 후에만 해당 실행의 Andomi-spike-s1s2-localtest 압축을 풀고 install.ps1을 우클릭해 PowerShell에서 실행한다. 인증서 등록에는 관리자 권한이 필요하다. 시작 메뉴에서 시험판을 실행하고 복제한 파일만 사용한다. 시험 후 같은 폴더의 uninstall.cmd로 앱과 테스트 인증서를 제거한다.
