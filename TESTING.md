# OMA-Explorer v31 테스트 기록 / Testing notes

## 헤드리스로 확인한 것 (이 환경)

- `node --check`: `src/app.js`, `src/feat19/20/21/22/23/25/26.js` 전부 통과
- 정적 대조: JS `invoke()` 명령 이름이 전부 Tauri handler에 등록됨, 인자 키 camelCase 일치, `listen()` 이벤트가 백엔드에서 emit됨
- jsdom 하네스 (Tauri mock): 스크립트 8개 로드, 창 4개 렌더, 상단 기능 버튼(rclone/Dock/백업/FTP/SSH/네트워크/BuildTest/TreeSize/북마크/언어)을 각각 눌러 탭·설정 패널이 열리는 것 확인, 오류 없음
- `cargo check --tests` 통과 (GTK/WebKit 없는 환경이라 stub pkg-config 사용 — 최종 링크 빌드는 PC에서 확인 필요)
- 코어 테스트: explorer-core 14+3, buildtest-core 29+2, src-tauri 단위 테스트 17개 통과

## PC에서 눌러 확인할 것 (기능별)

- 로컬: 폴더 이동/탭/검색(얕은·깊은)/정렬/선택(Ctrl·Shift·Ctrl+A)/복사·이동(F5/F6, 창 사이 드래그)/이름 바꾸기/휴지통/압축·해제/zip 안 보기/미리보기·이미지 뷰어/mp3 재생
- Git 패널: 상태/스테이지/커밋/동기화, 폴더를 바꾸는 도중 클릭해도 엉뚱한 저장소에 적용되지 않는지
- 터미널: 열기/닫기/폴더 따라가기, 레이아웃 1x1↔2x2 전환 후 상태 유지
- 기능 탭: 각 창 + 버튼으로 rclone/TreeSize/Dock/백업·복원/네트워크/FTP/SSH/BuildTest 탭 추가, 탭 닫기(활성 탭 앞의 탭 닫기), 앱 재시작 후 탭 복원
- FTP/SSH/rclone: 접속/목록/폴더 트리/업로드·다운로드/취소, 서버를 바꿨을 때 이전 서버 목록이 남지 않는지, 선택 다운로드(병렬)
- TreeSize: 스캔/취소/접기·펼치기, 북마크 저장
- Dock: 아이콘 추가(셀에 드롭)/실행/삭제, 설정의 셀 크기·이름 표시가 실제와 같은지
- 백업·복원: 백업 만들기, 원래 위치로 복원, 대상 지정 복원, 빈 대상이면 거부되는지
- 북마크: 기능 북마크 저장/수정/삭제, 수정 취소 후 새 북마크 저장이 옛것을 덮지 않는지
- 설정: 테마/언어/레이아웃 저장·복원, 오른쪽 패널에서만 설정이 열리는지

## 알려진 한계

- 이 환경에는 GTK/WebKit, rclone 서버, FTP/SSH 서버, mpv가 없어 최종 빌드와 실제 원격 전송·재생은 PC 확인이 필요합니다. 해당 기능은 실패 시 패널에 이유를 표시하도록 했습니다.
- 휴지통 폴더 안에서는 복원/비우기 전용 동작이 아직 없습니다 (일반 폴더처럼 보임).
- 레거시 패널 코드(app.js 뒤쪽)는 feat 탭으로 대체됐지만 아직 남아 있습니다. 동작에는 영향이 없습니다.

## Headless checks (this environment)

- `node --check` on all frontend scripts; invoke/listen static cross-checks
- jsdom harness with mocked Tauri: scripts load, 4 panes render, every top feature button opens its tab/settings without errors
- `cargo check --tests` (stub pkg-config; final link build needs a PC)
- Core tests: explorer-core 14+3, buildtest-core 29+2, src-tauri unit tests 17

## Click-test on PC

Local ops, Git, terminal, each feature tab (add/close/restart-restore), FTP/SSH/rclone transfer + cancel, TreeSize scan/collapse, Dock add/launch, backup/restore (incl. empty-target rejection), bookmarks edit/cancel, theme/language/layout persistence.

## Known limits

No GTK/WebKit/rclone/FTP/SSH/mpv in the test environment, so final build and live remote transfer/playback need PC verification; failures surface in-panel. Trash folder has no restore/empty actions yet. Legacy panel code remains but is superseded by feature tabs.
