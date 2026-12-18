<p align="center">
  <img src="apps/desktop/src/assets/sprites/turn-front@2x.png" width="100" alt="안도미">
</p>

# 안도미 데스크톱 도우미

Windows에서 안도미를 클릭하면 **AI 대화 · 내 일정 · 백업 및 복원 · 설정** 메뉴가 열립니다. 캐릭터를 누른 채 움직이면 위치를 바꿀 수 있습니다.

## Windows x64 시험판 설치

[최신 성공 빌드에서 설치 파일 찾기](https://github.com/tmdguq2002/andomi-desktop/actions/workflows/windows-build.yml?query=is%3Asuccess) · [main 빌드](https://github.com/tmdguq2002/andomi-desktop/actions/workflows/windows-build.yml?query=branch%3Amain+is%3Asuccess) · [develop 빌드](https://github.com/tmdguq2002/andomi-desktop/actions/workflows/windows-build.yml?query=branch%3Adevelop+is%3Asuccess)

1. 저장소 접근 권한이 있는 GitHub 계정으로 로그인하고 최근 성공한 실행을 엽니다. **Artifacts**에서 **`Andomi-Windows-x64-Setup-버전`** ZIP을 받습니다. 빌드 파일은 30일간 보관합니다.
2. ZIP 압축을 모두 풀고 **`Andomi-Windows-x64-Setup.exe`를 더블클릭**합니다. 현재 Windows 사용자에게 설치되고 바탕화면에 **안도미** 바로가기가 생깁니다. 설치 후 안도미가 열리며 다음 Windows 로그인 때도 자동 실행됩니다. 예전 이름(`AndomiSpikeS1S2`)으로 설치한 시험판이 있으면 새 설치가 이전 앱과 바로가기, 자동 실행 항목을 정리합니다. 일정 저장소와 저장된 키는 그대로 둡니다.
3. 자동 실행을 끄려면 Windows 작업 관리자에서 **시작 앱**을 열어 **안도미** 항목을 사용 안 함으로 변경하세요. 제거하려면 안도미를 종료하고 Windows 설정의 설치된 앱에서 **안도미**를 제거합니다. 제거 화면에서 **앱 데이터 삭제**를 선택해야 일정과 저장된 키도 지워집니다. 선택하지 않으면 키가 이 PC에 남습니다.

> [!WARNING]
> **PC를 넘기거나 다른 사람과 같이 쓰기 전에 키를 삭제하세요.** 개인 키는 Windows 자격 증명 관리자에 저장되어 안도미를 종료하거나 잠가도 지워지지 않습니다. 안도미의 **설정 > 키 삭제**를 누르거나, 앱을 제거할 때 **앱 데이터 삭제**를 선택하세요. 키가 노출됐다고 의심되면 발급처에서 키를 폐기하고 다시 발급받으세요.

> [!IMPORTANT]
> 개인 PC에서 가상 자료로만 사용하세요. EXE는 코드 서명이 없는 개발 시험판입니다. 보안 정책으로 설치가 차단되면 기관 담당자와 확인하세요. 자동 실행과 바탕화면 바로가기는 위 EXE 설치 경로에서 지원합니다.

**기존 시험판에서 옮길 때** 기존 일정은 먼저 별도 암호로 내보내고 안도미를 종료하세요. 이전 MSIX와 EXE 설치본은 별도 앱으로 동작하며 저장 위치가 다를 수 있습니다. MSIX를 사용했다면 백업을 확인한 후 기존 ZIP의 `uninstall.cmd`로 제거하고 새 EXE를 설치하세요. 새 저장소가 비어 있을 때만 백업을 불러올 수 있습니다.

## 개인 EXAONE 키로 시작하기

1. 첫 화면의 **개인 API 키 발급받으러 가기**를 누르거나 [LG EXAONE API 공식 페이지](https://docs.exaone.ai/ko/docs/overview)에 접속합니다.
2. 본인 계정으로 로그인하고 **API Key 발급하기**를 선택합니다. 발급받은 키는 안전한 개인 저장소에 보관합니다.
3. 안도미에 개인 키를 붙여 넣고 **저장하고 시작하기**를 누르면 메뉴가 열립니다. 저장할 때는 입력 형식만 확인합니다. 실제 인증은 **설정**의 연결 시험에서 확인하세요.

키는 현재 Windows 계정의 **자격 증명 관리자**에 저장되고, 안도미를 다시 실행하면 자동으로 불러옵니다. 창 닫기, **잠금**, 5분 무입력, Windows 잠금, 앱 종료는 일정만 잠그고 대화를 지웁니다. 저장된 키는 지우지 않으므로 다시 열면 키 입력 없이 메뉴가 보이고, 일정은 개인 암호를 입력해야 볼 수 있습니다. 키를 지우는 방법은 **설정 > 키 삭제**와 제거할 때 **앱 데이터 삭제** 선택 두 가지뿐입니다. 같은 Windows 계정을 쓰는 사람은 저장된 키로 AI 기능을 쓸 수 있으니 공용 계정에서는 사용 후 키를 삭제하세요.

## 시험할 기능

- **AI 대화**에서 전송을 승인한 질문 한 건만 LG로 보냅니다. 이전 대화와 일정을 자동으로 보내지 않습니다. 개인정보, 내부 문서, 인증정보는 입력하지 마세요.
- **내 일정**에서 시험용 암호로 저장소를 만들고 일회 일정을 등록합니다. 창을 닫고 캐릭터를 다시 클릭해 암호로 일정을 열어 봅니다.
- **백업 및 복원**에서 새 파일로 암호화 백업합니다. API 키는 포함되지 않습니다. 백업 암호를 잊으면 해당 파일을 열 수 없습니다.

PDF 합치기·나누기, 배경 지우기, 얼굴 블러는 이전 위치 검사에만 쓰였던 카드로 이번 메뉴에서 제외했습니다. 파일 변환, 반복 일정과 알림은 개발 중입니다.

[클릭형 시험판 동작과 검사 범위](docs/click-trial.md)

## 저장소 안내

| 경로 | 내용 |
| --- | --- |
| [spikes/s1s2](spikes/s1s2/) | Windows 통합 시험판 |
| [apps/desktop](apps/desktop/) | Tauri 2 데스크톱 앱의 기본 구조 |
| [crates](crates/) | Rust 공통 라이브러리와 작업 처리 구성 요소 |
| [packaging](packaging/) | Windows 패키지 구성과 설치 스크립트 |
| [tools](tools/) | 캐릭터 이미지 생성과 모델 준비 도구 |

[시스템 설계](docs/architecture.md) · [개발 작업 목록](docs/tasks.md) · [전체 테스트 체크리스트](docs/test-checklist.md)
