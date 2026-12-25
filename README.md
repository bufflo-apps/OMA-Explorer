# OMA-Explorer v31 (0.31.0)

> v31 (0.31.0): stabilization pass after a full audit. Fixed feature-tab layout restore being wiped at boot, keyboard/drop acting on the hidden local tab, Ctrl+A selecting filtered-out files, stale selection/git/viewer state, dialog promises hanging, async refresh races overwriting newer lists, remote tree cache leaking across servers, dead FTP selected-download and BuildTest dropped-file run, Dock settings overwriting backend state, backup restore to empty/root target, copy-overwrite deleting the target before copying, rclone commands running locally when no remote was chosen, FTPS silently downgrading to plain FTP, BuildTest stop wedging the queue, bookmark/settings files not written atomically, and long transfers blocking the UI (async commands). See TESTING.md for what was tested headlessly and the PC click-test checklist. Do not build v30 or older.

> v30 (0.30.0): renamed from BuffloExplorer to OMA-Explorer (OMA- = public distribution, Bufflo = internal). No feature change. Do not build v29 or older for distribution.


A Linux file explorer built with Rust + Tauri. Light beige/pink design by
default, with the six Bufflo themes (dark green, navy, dark gray, cafe
caramel, light gray, slate blue) selectable and saved. English by default,
Korean switchable in Settings / top right.

![version](https://img.shields.io/badge/version-0.31.0-blue)

## Design (Bufflo, 2026-12-22 14:33 KST, v19)

**2x2 = 4 panes, feature tabs inside each pane, settings on the right.**
The main screen is four panes. Each pane has its own tab bar; the +
button adds a tab (local explorer / rclone / TreeSize / Dock /
backup-restore / network / FTP / SSH / BuildTest) that runs inside that pane, and
the same feature may be open in several panes. Display (file lists,
trees, dock icons) lives in the pane tabs; settings (connection info,
bookmarks, passwords, folders) live ONLY in the right settings panel.
Dialogs and the image viewer share that panel. Dragging files between
panes copies by default; Shift+drop moves (local to local). Still
banned and blocked in code (`enforcePanelOnly()`): a separate section
beside/below, a bottom bar, a screen-covering popup. Pane tab layout
is saved/restored; passwords are not written into the layout state
(they stay in the 0600 bookmark files).

## Features

- **v29: FTP/SSH tested against local FTP (pyftpdlib) and OpenSSH servers.** Fixed SSH subfolder listing (`~/...` quoting), FTP listing no longer creates missing folders, FTP/SSH folder download and FTP folder upload (recursive, empty folders included).
- **v28: stabilization pass (no new features).** Fixed a tree
  expand/load cycle, selection no longer re-renders whole lists,
  load/git races, image viewer zoom re-requests, rclone pipe
  blocking + zombie children, PTY reaping, symlink-loop search,
  copy-into-itself via symlink, zip destination self-inclusion
  (temp file + rename), settings atomic save with backup, and
  several unbounded caches/popups. Core tests pass in debug too.

- **v27: fast compression + no silent file operations.** Compress
  defaults to deflate level 1 (Settings: 빠름/보통/최대), already-
  compressed files (mp3/jpg/png/mp4/mkv/webp/zip/7z/rar/gz/xz/zst/
  bz2/apk/AppImage etc.) are stored uncompressed, and many-file jobs
  compress in parallel chunks merged in order (temp chunks on the
  same filesystem, streamed, cleaned up; cancel/error removes the
  partial zip). Backup zip uses the same fast path. Local sample
  bench (24 files, ~100MB: half compressible logs, half random
  mp3/jpg-like): v26 3.29-3.35s / 55.66MB -> v27 fast 0.39-0.68s /
  57.31MB (normal 1.26s / 55.65MB). Every file operation now shows
  a small stacked progress popup: copy/move (byte % + cancel),
  delete/trash, extract (% + cancel), compress/backup/restore,
  rclone drop copy/download (rclone %/speed + cancel, list refresh
  after), FTP/SSH upload/download (file-count % + cancel for
  multi, status for single), rclone scheduled/manual copy,
  rename/create/Dock add/git clone-sync/mount. Completion shows
  count + elapsed and stays 6s; failure shows the reason and waits
  for manual close. No screen-covering overlay.
- **v26: TreeSize opens instantly** (background scan with progress,
  cancel and partial results; previous scan result from disk cache
  shows first, rescan is manual). Hover a file/folder and wait to
  see its size in the hover popup (folder size computed in the
  background, cached, cancelled on mouse-leave); right-click
  "크기 보기" shows size (files/folders count, % of TreeSize total)
  in a popup at that spot. Remote folders: known file size only,
  no remote total calculation.
- **v25: rclone/FTP/SSH tabs use the local explorer's exact shape**
  (same navbar/crumbs/search, sidebar folder tree, toolbar, list
  columns checkbox/name/tag/date/size, list/grid view, sorting,
  status bar; same HTML classes, not a look-alike). Remote-only
  gaps stay disabled in the same toolbar spots (cut/paste/rename/
  delete/extract have no remote backend; deep search is current
  folder only; no preview/terminal inside remote tabs).

- **v23: BuildTest as the 8th pane-tab feature** (moved from
  BuffloALL; same buildtest-core as BuffloALL v10 / BuffloBuildTest
  v11, same settings file so shortcuts carry over). Detect only by
  default, per-file Run button, auto-run only for kinds Bufflo
  enabled in the right settings panel, web deploy.sh beta first and
  main only by button, zip dropped from a local pane is listed, not
  run. Log capped inside the tab.

- **v22: TreeSize bookmark save + folder tree / file list both show
  size and % of the scan total with bars; pane set labels removed;
  FTP/SSH/rclone folder tree on the LEFT, same layout/design as the
  local explorer (tree left, list right).**
- **v21: scrollbars clear of close/settings buttons, FTP/SSH/rclone
  folder tree in the tab (current location highlighted),
  Compress progress popup at the click spot, backup as ① pick what
  (A folder / system presets) ② pick where (B) ③ compress to dated
  zip, restore from list to original place or chosen folder.**
- **v20: rclone schedule, hover info, tree right-click, feature
  bookmarks** — rclone settings (right panel) gained a schedule:
  time (HH:MM), daily/weekday/weekend/custom days, on/off (default
  off; only runs when Bufflo turned it on), copy or sync, next-run
  and last-result lines. It runs only while the app is open (no
  system timer); missed runs while closed are not made up, and a run
  is skipped with a log line if another rclone transfer is running.
  Hovering a file/folder for ~600ms shows a small layered info popup
  (kind, size or folder item count — folder size is not calculated,
  modified date, permissions, owner, path, image thumbnail/dimensions;
  FTP/SSH/rclone rows show name/size/path too); it hides on move,
  scroll or drag, and can be turned off in Settings. Right-click now
  works on the folder tree, the TreeSize tree and feature rows
  (open, open in new tab/other pane, copy, cut, rename, trash, copy
  path, properties; TreeSize scan/refresh). Unified feature
  bookmarks: save any feature's settings with a name and a designated
  pane (1-4) from its settings panel or the top ⭐ 북마크 button;
  clicking a bookmark opens that feature tab in the designated pane
  and connects with the saved settings (FTP/SSH list, network mount,
  rclone remote, local folder, TreeSize scan, backup list). Existing
  FTP/SSH/network/rclone/folder bookmarks are imported once into the
  unified list (old files kept); passwords stay only in the 0600
  bookmark file, never in the layout/settings file.


- **Layout grid 1×1 / 1×2 / 2×1 / 2×2 (v3)** — the four panels (sidebar /
  file list / preview·Git / terminal) are one set. The layout menu at the
  top switches between **1×1** (one set, full window), **1×2** (two sets
  side by side), **2×1** (two sets stacked) and **2×2** (four sets).
  Each set is independent: its own tabs, folder, breadcrumb, search,
  selection, preview/Git and its own terminal opened in its own folder.
  The layout and every set's tabs/folders are saved and restored; old
  one/two-set settings are carried over. Click a set to make it active
  (accent border + Set label), **Tab** cycles sets, **F5** copies the
  selection to the destination set's folder, **F6** moves it — the
  destination is the set that was active just before, otherwise the next
  set, and the status bar shows it (`F5/F6 → Set N`). A confirm dialog
  names any files that would be overwritten. Dragging onto another set
  copies (Ctrl = move); the status bar shows copy/move while dragging.
  Copy/move into or out of a zip folder is refused with a reason.
  Narrow sets shrink the sidebar (icons only in 2×2) and preview, and
  the list drops the Tag column first, then Size, so Name never overlaps.
  Terminals default to at most ~25% of the set height and start collapsed
  in 2×1 / 2×2; the terminal bar button or Ctrl+` reopens them.

- **Preview zip contents + mp3 test play, mouse back/forward,
  drag-to-terminal (v4)** — selecting a `.zip` shows its whole inside in
  the Preview panel (folder tree with sizes); tick entries and
  **Extract selected**, or **Extract all**, into a folder named after the
  zip (never overwrites). Selecting an `.mp3` shows a one-track test
  player in Preview: play/pause/stop with progress, played natively via
  **mpv** (preferred) or **ffplay** because WebKitGTK audio is unreliable;
  if neither is installed or playback fails, the reason is shown in the
  panel. Selecting another file stops the track. Mouse **back/forward
  buttons** (3/4) move the active set through its history (ignored over
  the terminal and inputs). Dragging files from the list onto the
  terminal below inserts their full quoted paths into the shell input —
  input only, Enter is never sent; several files are space-joined, and
  each set's terminal receives its own drop.

- **Resizable sidebar and preview (v6)** — drag the right edge of the left
  sidebar in any set to change its width (56–420 px). Drag the left edge of
  the Preview/Git panel the same way (180–520 px). Double-click either edge
  to return to the responsive default. Widths are saved per set and restored
  on restart; in narrow 1×2/2×1/2×2 sets the displayed panels shrink only as
  needed to keep the file list usable, without losing the saved preference.
  A very narrow sidebar switches to icons only. Arrow keys adjust a focused
  boundary (Shift for larger steps).

- **Tabs + breadcrumb path** — folder tabs, back/forward/up/reload, click a
  breadcrumb segment to jump, click empty breadcrumb space to type a path.
- **Sidebar** — Home, Pinned (Desktop/Downloads/Documents/Pictures/Videos/
  Music, Korean XDG names recognized), Recycle Bin, mounted drives,
  bookmarks (add/remove, saved), Network, Git shortcut, Settings at bottom.
- **List & grid views** — Name/Tag/Date modified/Size columns with sorting,
  checkbox multi-select (Ctrl/Shift click too), thumbnail grid with lazy,
  disk-cached thumbnails. Status bar shows item/selected counts and size.
- **File operations** — new folder/file, cut/copy/paste, rename, delete to
  trash (freedesktop trash, never permanent), drag & drop move (Ctrl = copy),
  drop files from other apps to copy in, right-click menu, copy path,
  compress selection to zip, open with default app, hidden-file toggle,
  current-folder filter + deep (recursive) search.
- **Zip as folder** — double-click a `.zip`/`.jar`/`.war` to browse inside
  without extracting. Breadcrumb shows the inner path. Preview text/images
  inside, extract selected entries or everything. Extraction never
  overwrites (adds ` (2)`) and rejects unsafe paths.
- **Image viewer** — jpg/png/webp/gif thumbnails, right-panel preview,
  double-click for full viewer with prev/next, zoom (buttons/wheel), rotate.
- **Git client** — when the folder is a repository: branch, ahead/behind,
  changed files (M/A/D/??) with per-file stage/unstage, diff view, commit,
  fetch/pull/push, recent log. Not a repository: `git init` and clone
  buttons. Uses the git CLI; credentials are never read or logged, and
  credential-looking text is masked in error output. Auth failures show the
  git error instead of hanging (terminal prompts disabled).
- **Real terminal** — bottom panel like Dolphin's, a real PTY shell
  (xterm.js + `openpty`) starting in the current folder. Optional
  "follow folder" cd sync, hide/show (Ctrl+`), drag to resize, restart.
- **Fast** — only the current folder is read; no disk scan at startup.
  Thumbnails load lazily for visible cells and are cached under
  `~/.cache/buffloexplorer/thumbs`.

Settings and bookmarks: `~/.local/share/buffloexplorer/settings.json`.

## Build

```bash
unzip buffloexplorer-261221-v6.zip
cd buffloexplorer
./build-appimage.sh --install-deps --install
```

`--install-deps` installs Tauri build packages via apt (Ubuntu) or pacman
(Arch). `--install` puts the AppImage in `~/.local/opt/buffloexplorer/` with
a desktop entry. It does **not** change your default file manager.

Run from source instead: `cargo tauri dev` (needs `cargo install tauri-cli --version "^2"`).

## Layout

```
src/                 frontend (index.html, style.css, app.js, vendor/xterm.js)
src-tauri/           Tauri shell: commands, PTY streaming, settings
crates/explorer-core file ops, zip-as-folder, git, trash, search, images, PTY
themes/              Bufflo common themes (6)
```

Core logic has no Tauri dependency and is unit-tested headlessly:
`cargo test --manifest-path crates/explorer-core/Cargo.toml`

---

# OMA-Explorer (한국어)

Rust + Tauri 리눅스 파일 탐색기입니다. 기본 색상은 연한 베이지/핑크이고,
사용하던 테마 6종(다크그린·곤색·다크그레이·카페 카라멜·연한그레이·
슬레이트 블루)을 골라 저장할 수 있습니다. 기본 언어는 영어, 설정이나
상단 오른쪽에서 한국어로 바꿉니다.

## 기능

- **배치 그리드 1×1 / 1×2 / 2×1 / 2×2 (v3)** — 네 패널(사이드바/파일
  목록/미리보기·Git/터미널)이 한 세트입니다. 상단 배치 메뉴에서
  **1×1**(한 세트, 창 전체), **1×2**(두 세트 좌우), **2×1**(두 세트
  위아래), **2×2**(네 세트)를 고릅니다. 세트마다 탭·폴더·경로·검색·
  선택·미리보기/Git·자기 폴더에서 열리는 자기 터미널이 따로입니다.
  배치와 모든 세트의 탭/폴더는 저장돼 다시 켜면 복원되고, 옛 한 세트/
  두 세트 설정은 그대로 이어받습니다. 클릭한 세트가 활성 세트(강조
  테두리+세트 표시), **Tab** 세트 전환, **F5** 목적지 세트 폴더로 복사,
  **F6** 이동 — 목적지는 직전에 활성이던 세트, 없으면 다음 세트이며
  상태줄에 `F5/F6 목적지 세트 N`으로 표시됩니다. 덮어쓸 파일이 있으면
  이름을 보여주는 확인 창이 뜹니다. 다른 세트로 끌어다 놓으면 복사
  (Ctrl이면 이동), 끄는 동안 상태줄에 복사/이동이 표시됩니다. zip 폴더
  안팎 복사/이동은 이유를 보여주고 거부합니다. 세트가 좁아지면
  사이드바(2×2에서는 아이콘만)와 미리보기가 먼저 줄고, 목록은 태그 열,
  그다음 크기 열을 접어 이름이 겹치지 않습니다. 터미널 기본 높이는
  세트의 약 25% 이하이고 2×1·2×2에서는 접힌 채 시작합니다. 터미널
  줄의 버튼이나 Ctrl+`로 다시 펼칩니다.

- **미리보기 zip 내부·mp3 재생 테스트, 마우스 뒤로/앞으로, 터미널로
  끌어다 놓기 (v4)** — zip을 선택하면 미리보기 패널에 내부 전체가
  폴더 구조와 크기까지 나옵니다. 항목을 체크해 **선택 항목 풀기**,
  또는 **전부 풀기**로 zip 이름 폴더에 풉니다(덮어쓰지 않음). mp3를
  선택하면 미리보기에 한 곡 재생 테스트가 나옵니다. 재생/일시정지/
  정지와 진행 표시가 있고, WebKitGTK 오디오가 불안정해서 **mpv**
  (우선)나 **ffplay**로 네이티브 재생합니다. 둘 다 없거나 재생이
  실패하면 이유가 패널에 표시됩니다. 다른 파일을 선택하면 정지합니다.
  마우스 **뒤로/앞으로 버튼**(3/4)으로 활성 세트 기록을 오갑니다
  (터미널·입력칸 위에서는 방해하지 않음). 목록 파일을 아래 터미널에
  끌어다 놓으면 전체 경로가 따옴표 처리돼 셸 입력에 들어갑니다.
  입력만 하고 Enter는 보내지 않으며, 여러 파일은 공백으로 이어지고
  세트별 터미널에 각각 들어갑니다.

- **왼쪽 창·미리보기 너비 조절 (v6)** — 각 세트 왼쪽 사이드바의 오른쪽
  경계를 끌면 너비가 바뀌고(56–420px), 미리보기/Git 패널의 왼쪽 경계도
  같은 방식으로 조절됩니다(180–520px). 경계를 더블클릭하면 기본 너비로
  돌아갑니다. 너비는 세트별로 저장돼 재시작해도 유지되며, 좁은
  1×2·2×1·2×2 세트에서는 파일 목록을 쓸 수 있게 표시 너비만 줄이고
  저장한 선호 너비는 잃지 않습니다. 아주 좁은 사이드바는 아이콘만
  표시합니다. 경계에 포커스가 있을 때 방향키로도 조절할 수 있습니다.

- **탭 + 경로 breadcrumb** — 폴더 탭, 뒤로/앞으로/위/새로고침, breadcrumb
  클릭 이동, 빈 곳 클릭하면 경로 직접 입력.
- **왼쪽 사이드바** — Home, 고정(바탕 화면/다운로드/문서/사진/비디오/음악),
  휴지통, 마운트된 드라이브, 북마크(추가/삭제 저장), 네트워크, Git 바로가기,
  맨 아래 설정.
- **목록·그리드 보기** — 이름/태그/수정한 날짜/크기 열 정렬, 체크박스
  다중선택(Ctrl/Shift 클릭), 썸네일 그리드(보이는 것만 늦게 읽고 캐시).
  상태줄에 항목 수·선택 수·선택 용량 표시.
- **파일 작업** — 새 폴더/파일, 잘라내기/복사/붙여넣기, 이름변경,
  휴지통으로 삭제(영구 삭제 아님), 드래그앤드롭 이동(Ctrl이면 복사),
  다른 앱에서 끌어다 놓으면 복사, 우클릭 메뉴, 경로 복사, 선택 항목 zip
  압축, 기본 앱으로 열기, 숨김파일 토글, 현재 폴더 필터 + 하위 검색.
- **zip 폴더 인식** — zip을 더블클릭하면 풀지 않고 폴더처럼 들어가서
  탐색합니다. 안쪽 경로가 breadcrumb에 나오고, 안의 글/사진 미리보기,
  선택 항목만 풀기·전부 풀기가 됩니다. 덮어쓰지 않고 ` (2)`를 붙입니다.
- **이미지 뷰어** — jpg/png/webp/gif 썸네일, 오른쪽 미리보기, 더블클릭하면
  이전/다음·확대/축소(버튼/휠)·회전이 되는 뷰어.
- **git 클라이언트** — 저장소 폴더면 브랜치, ahead/behind, 변경 파일
  (M/A/D/??) stage/unstage, diff 보기, 커밋, fetch/pull/push, 최근 기록.
  저장소가 아니면 git init·clone 버튼. git CLI를 쓰며 비밀번호/토큰은
  읽지도, 화면·로그에 찍지도 않습니다. 인증 실패 시 멈추지 않고 이유를
  보여줍니다.
- **실제 터미널** — Dolphin처럼 아래에 붙은 진짜 PTY 셸(xterm.js +
  openpty)입니다. 현재 폴더에서 열리고, 폴더 따라가기(cd 동기화) 옵션,
  접기/펼치기(Ctrl+`), 높이 조절, 재시작이 됩니다.
- **속도** — 시작할 때 디스크 전체를 스캔하지 않고 현재 폴더만 읽습니다.
  썸네일은 보이는 칸만 읽어 `~/.cache/buffloexplorer/thumbs`에 캐시합니다.

설정·북마크: `~/.local/share/buffloexplorer/settings.json`

## 빌드

```bash
unzip buffloexplorer-261221-v6.zip
cd buffloexplorer
./build-appimage.sh --install-deps --install
```

기본 파일관리자(Dolphin) 설정은 바꾸지 않습니다.

buffloexplorer-v17 · v0.17.0


## v7 — rclone + TreeSize

상단 ☁ rclone 버튼: 원격 목록·폴더 보기·폴더 만들기·마운트/해제·북마크 저장·사전 테스트·실제 복사·진행 확인·중지·쓰기 권한 확인·검증 비교. 상단 🌳 TreeSize 버튼: 폴더 용량 트리·수동 재스캔.

상단 🚀 Dock 버튼과 하단 Dock 바: 설치된 앱 검색·추가, 직접 명령 추가, 삭제·순서 이동, 열 수·칸 크기 조절, 클릭 실행.

## v10 메모리 최적화

- 큰 폴더 목록을 250개씩 나눠 렌더링(스크롤 시 추가), 숨은 세트·닫은 패널 DOM 해제
- 히스토리 50·탭 20·트리 캐시 40·로그 3만 자·터미널 스크롤백 1000줄 제한
- 썸네일 디스크 캐시 2000개 제한, 하단 버전 옆 자체 메모리(RSS) 표시

## v11 패널 · dock · 아이콘 · FTP

- TreeSize·네트워크 드라이브·SSH·FTP·Dock은 별도 창/모달이 아니라 탐색기 안 오른쪽 패널로 열리고, 같은 버튼을 다시 누르거나 닫기로 닫힙니다. 한 번에 하나만 열립니다.
- Dock은 원래 BuffloBox dock(cdock)입니다: ~/.config/cdock/config.json 공유, 격자 칸, 실제 앱 아이콘(.desktop Icon·테마 아이콘·아이콘 자동 찾기), 클릭 실행, 드래그 자리 이동, 우클릭 실행/이름 변경/아이콘 지정/제거/빈 칸 등록, 파일·폴더 끌어다 놓기, 앱 이름·명령어·경로 등록과 검색, 설치된 앱 목록(분류·검색·아이콘·바로 실행·독에 추가), 즐겨찾기/모두 등록, 이름 표시·칸 크기·격자 크기. 하단 Dock 바도 같은 항목을 실제 아이콘으로 보여줍니다.
- TreeSize·네트워크 드라이브·SSH·FTP 패널 항목에도 실제 테마 아이콘이 표시됩니다.
- FTP: 주소에 ftp://·포트를 같이 넣어도 되고, 계정을 비우면 anonymous로 접속합니다. 한글·공백 경로 인코딩, LIST/MLSD/Windows 형식 목록 파싱, EPSV 실패 시 재시도를 넣었습니다.
- FTP·SSH 멀티 커넥션: 동시 접속 수 1·2·4·8·12·16개 선택(기본 8). 원격 목록에서 파일 체크해 선택 다운로드 병렬, 올릴 파일은 한 줄에 하나씩 적어 업로드 병렬.
