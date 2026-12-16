# QA-R1c 시험판 재검증

**설치 보류**. 배포 가능한 설치 링크 없음.

- [9652151 Windows 검사](https://github.com/tmdguq2002/andomi-desktop/actions/runs/49668869531) 실패. 일반 CI 49668874233은 성공했다.
- N2 Medium 재현. `spikes/s1s2/ui-smoke.ps1:192`에서 다섯 번째 빠른 드롭 후 아래 창의 수신 횟수가 0을 초과했다. 입력 대상 전환 시점과 관련된 원인은 미확인이다.
- N1 High 재검증 미완료. 앞선 빠른 드롭 4회는 None 반환과 원본 보존을 통과했다. 5회째는 N2에서 중단되어 원본 보존 검사를 실행하지 못했다. 파일 삭제가 확인된 것은 아니다.
- [3f4817b 대조군](https://github.com/tmdguq2002/andomi-desktop/actions/runs/49668864733)은 OLE file drag started에서 중단되어 수정 전 삭제 재현 미확인.

드래그 시작 및 빠른 드롭 처리 수정 후 두 Windows 검사를 재실행하고 아래 창 수신 0건과 원본 보존을 모두 검증한다.
