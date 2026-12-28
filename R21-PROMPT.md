# R21 · 사용 기능 소개 짧은 영상

## 사용자 요청 (원문)
> 사용기능에 대한 간단한 짧은 동영상을 만들어줘
> 일정 알림도 하나 넣어줘

## 합의된 기본안
- 40~60초, MP4(H.264, 1280×720, 30fps), 한국어 자막(화면 아래 짧은 한 줄), 음성 없음.
- 장면 순서(실제 앱 UI를 시험용 스텁 데이터로 녹화, 실제 AI 호출 없음):
  1. 첫 실행: ChatGPT 로그인 / EXAONE 키 입력 화면
  2. AI와 대화하며 새 문서 만들기 → 본문에 글자가 타이핑되는 모습(표지 다음 쪽부터)
  3. 공문서 도우미: 전체 다듬기 → 바뀐 부분 비교
  4. [점검]: 고칠 것/살펴볼 것, 빨간 ○○ 빈칸
  5. 내 일정: 비밀번호 + Enter 잠금 해제, **일정 알림 하나**(말풍선 알림이 뜨는 장면)
- 개인정보·실제 키·실제 계정 정보가 화면에 나오면 안 된다(가짜 이름·번호만).

## 참고
- 기존 시험 장치: `spikes/s1s2/dev/studio-test.mjs`(puppeteer-core, `CHROME`/`PUPPETEER` 환경변수), `docpanel-stub.js`, `ui/trial.*`, 일정·알림 UI. 녹화는 CDP 스크린캐스트 또는 프레임 캡처 → ffmpeg(`/home/kwon/.hermes/tools/ffmpeg-9.0.1-linux-x64/bin/ffmpeg`). 한글 글꼴: Pretendard(`~/.local/share/fonts`).
- 장면 연출(속도, 커서 강조, 전환)은 직접 판단.

## 산출물
- 영상: `/home/kwon/andomi-downloads/video/andomi-intro.mp4` (저장소 밖). 확인용 장면별 대표 프레임 PNG 5장을 같은 폴더 `frames/`에.
- 녹화 스크립트는 저장소 `spikes/s1s2/dev/record-intro.mjs`로 두어 다시 만들 수 있게 한다(앱 코드 변경은 녹화에 꼭 필요할 때만, 그 경우 보고).

## 금지
- 커밋·푸시·태그·Release 금지. 이 파일 수정 금지. `.claude/`, `apps/desktop` 건드리지 않음. 외부 업로드 금지.

## 보고
영상 경로·길이·용량, 장면별 시작 시각, 앱 코드 변경 여부, 미해결만 짧게.
