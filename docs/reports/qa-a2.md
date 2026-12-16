# QA · DS-A2 아이콘 및 물안경 포즈

2026-12-16, main aaa9e06 위의 로컬 변경 기준. docs/tasks.md DS-A2 완료 기준을 충족하여 **승인**한다. Critical·High·Medium·Low 각 0건.

- tools/asset-pipeline에서 `.venv/bin/pytest -q -p no:cacheprovider` 실행 결과 34건 모두 통과(60.81초). 원본 AI SHA-256은 생성 전후 `b85a6ef4293d6d65a04bd6996b3ac940bc9cd85cc8763d49825e238473b6e9e4`로 같다. 재생성한 아이콘, 스프라이트, 검토 이미지가 저장소 파일과 일치했다.
- AppxManifest.local-test.xml.tmpl의 StoreLogo, Square44x44Logo, Square150x150Logo, Wide310x150Logo를 대조했다. 기본 4개와 각 100·125·150·200·400% 20개, 14개 크기의 3종 변형 42개로 Assets PNG 66개를 확인했다. icon.ico 9개 크기, tray.ico 7개 크기 디코딩 및 픽셀 검사 통과.
- assets/review/icon-sheet.png를 검토했다. 밝고 어두운 배경 모두 16px에서 주황·보라 뿔과 얼굴 윤곽이 구별된다. 이 크기에서는 표정의 세부 표현이 제한적이다.
- app-goggles의 기준점은 원본 [353.70, 680.20]이며 1배에서 x=38.5→46.1, y=106 유지. 1·1.5·2·3배 좌표 검사 통과. 스프라이트 PNG에 변경은 없다.
- 실제 Windows 작업표시줄 표시 및 MSIX 리소스 선택은 미확인이다. 패키지 및 실기 검증에서 확인할 항목이다.
