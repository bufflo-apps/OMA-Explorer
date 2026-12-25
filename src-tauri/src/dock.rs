//! cdock 독 탭: ~/.config/cdock/config.json을 기존 cdock과 공유한다.
//! store/apps 로직은 cdock 원본에서 가져왔고, gtk/freedesktop-icons/base64
//! 의존성은 빼서 새 크레이트 없이 동작하게 했다(xpm 아이콘은 글자 타일).
//! v43: 자동시작 토글(cdock.desktop), 설정 파일 실시간 반영(감시 스레드가
//! `dock-config-changed` 이벤트 발행 — CLI/원본 cdock 변경이 바로 보인다),
//! cdock CLI 전체(`bufflobox dock add|list|remove|run|apps|import|icons|
//! cell|icon|grid|autostart`, 접두사 없는 원본 형태도 받는다).
//! OMA-Explorer v11: 원래 BuffloBox dock(cdock) 소스를 그대로 가져왔다. 자동시작·상주·CLI·설정 감시는 탐색기에 넣지 않았다.

fn b64_encode(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        out.push(T[(b[0] >> 2) as usize] as char);
        out.push(T[(((b[0] & 3) << 4) | (b[1] >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 {
            T[(((b[1] & 15) << 2) | (b[2] >> 6)) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[(b[2] & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

// 설정 파일(~/.config/cdock/config.json). GUI와 CLI가 함께 사용한다.

use serde::{Deserialize, Serialize};
use std::{env, fs, path::PathBuf};

pub const MAX_SIDE: usize = 60;
pub const MIN_CELL: u32 = 40;
pub const MAX_CELL: u32 = 160;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// 파일, 폴더, 실행 파일, .desktop 파일
    Path,
    /// 셸 명령어
    Command,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Item {
    pub slot: usize,
    pub kind: Kind,
    pub target: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    pub cols: usize,
    pub rows: usize,
    pub position: Option<(i32, i32)>,
    pub items: Vec<Item>,
    pub show_names: bool,
    /// 칸 한 변의 길이(px)
    pub cell: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            cols: 4,
            rows: 7,
            position: None,
            items: Vec::new(),
            show_names: true,
            cell: 72,
        }
    }
}

impl Config {
    pub fn capacity(&self) -> usize {
        // Saturating: a hand-edited config with huge cols/rows must
        // not overflow-panic (debug) or wrap (release).
        self.cols.saturating_mul(self.rows)
    }

    /// Clamp every numeric field into its valid range and drop items
    /// that cannot exist in the grid (slot out of range, duplicate
    /// slot). Called on load and before save, so a corrupt or
    /// hand-edited config.json can never wedge the dock (cols=0 made
    /// grow_for divide by zero; huge cols made capacity overflow).
    pub fn normalize(&mut self) {
        self.cols = self.cols.clamp(1, MAX_SIDE);
        self.rows = self.rows.clamp(1, MAX_SIDE);
        self.cell = self.cell.clamp(MIN_CELL, MAX_CELL);
        let capacity = self.capacity();
        let mut seen = std::collections::HashSet::new();
        self.items
            .retain(|i| i.slot < capacity && seen.insert(i.slot));
        self.items.sort_by_key(|i| i.slot);
    }

    fn is_free(&self, slot: usize) -> bool {
        self.items.iter().all(|i| i.slot != slot)
    }

    fn first_free(&self) -> Option<usize> {
        (0..self.capacity()).find(|&s| self.is_free(s))
    }

    /// `want` 칸이 비어 있으면 그곳에, 아니면 첫 빈 칸에 넣는다.
    pub fn add(&mut self, mut item: Item, want: Option<usize>) -> Result<usize, String> {
        let slot = want
            .filter(|&s| s < self.capacity() && self.is_free(s))
            .or_else(|| self.first_free())
            .ok_or("dock이 가득 찼습니다")?;
        item.slot = slot;
        self.items.push(item);
        self.items.sort_by_key(|i| i.slot);
        Ok(slot)
    }

    pub fn remove(&mut self, slot: usize) -> Result<Item, String> {
        let at = self
            .items
            .iter()
            .position(|i| i.slot == slot)
            .ok_or("해당 칸에 항목이 없습니다")?;
        Ok(self.items.remove(at))
    }

    /// `None`이면 기본 아이콘으로 되돌린다.
    pub fn set_icon(&mut self, slot: usize, icon: Option<String>) -> Result<(), String> {
        let item = self
            .items
            .iter_mut()
            .find(|i| i.slot == slot)
            .ok_or("해당 칸에 항목이 없습니다")?;
        item.icon = icon;
        Ok(())
    }

    /// 두 칸의 내용을 맞바꾼다. 대상이 비어 있으면 이동.
    pub fn swap(&mut self, from: usize, to: usize) {
        if to >= self.capacity() || !self.items.iter().any(|i| i.slot == from) {
            return;
        }
        for item in &mut self.items {
            if item.slot == from {
                item.slot = to;
            } else if item.slot == to {
                item.slot = from;
            }
        }
        self.items.sort_by_key(|i| i.slot);
    }

    /// 새 항목 `extra`개가 들어가도록 격자를 키운다. 먼저 줄을 늘리고, 12줄을 넘으면 가로를 넓힌다.
    /// 기존 항목은 화면 위치(열, 행)를 유지한다.
    pub fn grow_for(&mut self, extra: usize) {
        const COMFORT_ROWS: usize = 12;
        self.normalize(); // cols/rows >= 1: div_ceil below is safe
        let needed = self.items.len().saturating_add(extra);
        if needed <= self.capacity() {
            return;
        }
        let mut cols = self.cols;
        if needed.div_ceil(cols) > COMFORT_ROWS {
            cols = needed.div_ceil(COMFORT_ROWS).clamp(self.cols, MAX_SIDE);
        }
        let rows = needed.div_ceil(cols).clamp(self.rows, MAX_SIDE);
        let _ = self.set_grid(cols, rows);
    }

    pub fn set_cell(&mut self, px: u32) -> Result<(), String> {
        if !(MIN_CELL..=MAX_CELL).contains(&px) {
            return Err(format!("칸 크기는 {MIN_CELL}~{MAX_CELL} 사이여야 합니다"));
        }
        self.cell = px;
        Ok(())
    }

    pub fn set_grid(&mut self, cols: usize, rows: usize) -> Result<(), String> {
        if !(1..=MAX_SIDE).contains(&cols) || !(1..=MAX_SIDE).contains(&rows) {
            return Err(format!("가로/세로는 1~{MAX_SIDE} 사이여야 합니다"));
        }
        let capacity = cols * rows;
        if self.items.len() > capacity {
            return Err(format!(
                "항목 {}개가 {cols}x{rows}에 다 들어가지 않습니다",
                self.items.len()
            ));
        }
        // 행/열 위치를 최대한 유지하고, 벗어나는 항목만 빈 칸으로 옮긴다.
        self.cols = self.cols.clamp(1, MAX_SIDE);
        self.rows = self.rows.clamp(1, MAX_SIDE);
        let old_cols = self.cols;
        let mut used = vec![false; capacity];
        let mut homeless = Vec::new();
        for (index, item) in self.items.iter_mut().enumerate() {
            let (col, row) = (item.slot % old_cols, item.slot / old_cols);
            if col < cols && row < rows {
                item.slot = row * cols + col;
                used[item.slot] = true;
            } else {
                homeless.push(index);
            }
        }
        for index in homeless {
            // Capacity was checked above, but duplicate slots in a
            // hand-edited config could still exhaust `used`; drop
            // such an item instead of panicking.
            match used.iter().position(|u| !u) {
                Some(slot) => {
                    used[slot] = true;
                    self.items[index].slot = slot;
                }
                None => {
                    self.items[index].slot = usize::MAX; // filtered below
                }
            }
        }
        self.items.retain(|i| i.slot < capacity);
        (self.cols, self.rows) = (cols, rows);
        self.items.sort_by_key(|i| i.slot);
        Ok(())
    }
}

/// `10*3`, `10x3`, `10×3` 형식(가로, 세로).
pub fn parse_grid(text: &str) -> Option<(usize, usize)> {
    let (cols, rows) = text.split_once(['x', 'X', '*', '×'])?;
    Some((cols.trim().parse().ok()?, rows.trim().parse().ok()?))
}

fn config_home() -> PathBuf {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config"))
}

pub fn dir() -> PathBuf {
    config_home().join("cdock")
}

pub fn path() -> PathBuf {
    dir().join("config.json")
}

pub fn load() -> Result<Config, String> {
    match fs::read_to_string(path()) {
        Ok(text) => {
            let mut config: Config = serde_json::from_str(&text).map_err(|e| {
                format!("설정 파일이 손상되었습니다({}): {e}", path().display())
            })?;
            config.normalize();
            Ok(config)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(e.to_string()),
    }
}

/// 잠금을 잡고 읽기-수정-쓰기. `f`가 실패하면 아무것도 저장하지 않는다.
pub fn update<T>(f: impl FnOnce(&mut Config) -> Result<T, String>) -> Result<T, String> {
    let io = |e: std::io::Error| e.to_string();
    fs::create_dir_all(dir()).map_err(io)?;
    let lock = fs::File::create(dir().join("lock")).map_err(io)?;
    lock.lock().map_err(io)?;

    let mut config = load()?;
    let out = f(&mut config)?;
    config.normalize();
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let tmp = dir().join(format!(
        "config.json.{}-{}.tmp",
        std::process::id(),
        SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let text = serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?;
    fs::write(&tmp, text).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        io(e)
    })?;
    fs::rename(&tmp, path()).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        io(e)
    })?;
    Ok(out)
}

// .desktop 파일 해석, 아이콘 찾기, 실행.

use std::os::unix::{fs::PermissionsExt, process::CommandExt};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;

fn home() -> PathBuf {
    PathBuf::from(env::var_os("HOME").unwrap_or_default())
}

/// `[group]` 안의 `key=value`를 읽는다.
fn ini_value(text: &str, group: &str, key: &str) -> Option<String> {
    let header = format!("[{group}]");
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == header;
        } else if inside {
            if let Some((k, v)) = line.split_once('=') {
                if k.trim() == key {
                    return Some(v.trim().to_string());
                }
            }
        }
    }
    None
}

fn desktop_value(text: &str, key: &str) -> Option<String> {
    ini_value(text, "Desktop Entry", key)
}

fn localized_name(text: &str) -> Option<String> {
    let lang = env::var("LC_ALL")
        .or_else(|_| env::var("LC_MESSAGES"))
        .or_else(|_| env::var("LANG"))
        .unwrap_or_default();
    let lang = lang.split(['_', '.']).next().unwrap_or("");
    desktop_value(text, &format!("Name[{lang}]")).or_else(|| desktop_value(text, "Name"))
}

fn is_desktop(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "desktop")
}

fn is_executable(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// 설치된 앱 이름(`firefox`, `org.kde.konsole`)으로 .desktop 파일을 찾는다.
fn find_desktop(id: &str) -> Option<PathBuf> {
    if id.is_empty() || id.contains(['/', ' ']) {
        return None;
    }
    let data_home =
        env::var_os("XDG_DATA_HOME").map_or_else(|| home().join(".local/share"), PathBuf::from);
    let data_dirs =
        env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    let file = format!("{}.desktop", id.trim_end_matches(".desktop"));
    std::iter::once(data_home)
        .chain(env::split_paths(&data_dirs))
        .chain([
            PathBuf::from("/var/lib/snapd/desktop"),
            "/var/lib/flatpak/exports/share".into(),
        ])
        .map(|d| d.join("applications").join(&file))
        .find(|p| p.is_file())
}

pub struct App {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    /// 시스템 앱 메뉴의 대분류(인터넷, 사무, 개발 …)
    pub group: &'static str,
}

/// freedesktop 메뉴 규격의 대표 카테고리 → 표시 분류. 앞에 있는 것이 우선한다.
const GROUPS: [(&str, &str); 13] = [
    ("Settings", "설정"),
    ("System", "시스템"),
    ("Network", "인터넷"),
    ("Office", "사무"),
    ("Development", "개발"),
    ("Graphics", "그래픽"),
    ("AudioVideo", "멀티미디어"),
    ("Audio", "멀티미디어"),
    ("Video", "멀티미디어"),
    ("Game", "게임"),
    ("Education", "교육"),
    ("Science", "과학"),
    ("Utility", "유틸리티"),
];

fn menu_group(text: &str) -> &'static str {
    let categories = desktop_value(text, "Categories").unwrap_or_default();
    let list: Vec<&str> = categories.split(';').collect();
    GROUPS
        .iter()
        .find(|(key, _)| list.contains(key))
        .map_or("기타", |(_, label)| label)
}

fn data_dirs() -> Vec<PathBuf> {
    let data_home =
        env::var_os("XDG_DATA_HOME").map_or_else(|| home().join(".local/share"), PathBuf::from);
    let data_dirs =
        env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    std::iter::once(data_home)
        .chain(env::split_paths(&data_dirs))
        .chain([
            PathBuf::from("/var/lib/snapd/desktop"),
            "/var/lib/flatpak/exports/share".into(),
            home().join(".local/share/flatpak/exports/share"),
        ])
        .collect()
}

fn in_path(program: &str) -> bool {
    if program.contains('/') {
        return is_executable(Path::new(program));
    }
    env::var_os("PATH")
        .is_some_and(|p| env::split_paths(&p).any(|d| is_executable(&d.join(program))))
}

/// 앱 메뉴에 보이는 항목인지(NoDisplay, OnlyShowIn, TryExec 규칙).
fn shown_in_menu(text: &str) -> bool {
    if desktop_value(text, "Type").as_deref() != Some("Application") {
        return false;
    }
    if ["NoDisplay", "Hidden"]
        .iter()
        .any(|k| desktop_value(text, k).as_deref() == Some("true"))
    {
        return false;
    }
    let current = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let current: Vec<&str> = current.split(':').filter(|s| !s.is_empty()).collect();
    let listed = |key| {
        desktop_value(text, key).map(|v| {
            v.split(';')
                .filter(|s| !s.is_empty())
                .any(|d| current.contains(&d))
        })
    };
    if listed("OnlyShowIn") == Some(false) || listed("NotShowIn") == Some(true) {
        return false;
    }
    desktop_value(text, "TryExec").is_none_or(|t| in_path(&t))
}

fn collect_apps(dir: &Path, prefix: &str, out: &mut Vec<App>) {
    collect_apps_depth(dir, prefix, out, 0);
}
fn collect_apps_depth(dir: &Path, prefix: &str, out: &mut Vec<App>, depth: usize) {
    // v28: depth cap + never descend symlinked dirs (loop safety).
    if depth > 8 || out.len() > 5000 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let file = entry.file_name().to_string_lossy().into_owned();
        let is_dir = fs::symlink_metadata(&path)
            .map(|m| m.is_dir())
            .unwrap_or(false);
        if is_dir {
            collect_apps_depth(&path, &format!("{prefix}{file}-"), out, depth + 1);
        } else if is_desktop(&path) {
            let id = format!("{prefix}{file}");
            if out.iter().any(|a| a.id == id) {
                continue; // 앞선 디렉터리(사용자 폴더)가 우선
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            if shown_in_menu(&text) {
                let name = localized_name(&text).unwrap_or_else(|| id.clone());
                let group = menu_group(&text);
                out.push(App {
                    id,
                    name,
                    path,
                    group,
                });
            }
        }
    }
}

/// 시스템에 설치되어 앱 메뉴에 보이는 프로그램, 이름순.
pub fn installed() -> Vec<App> {
    let mut apps = Vec::new();
    for dir in data_dirs() {
        collect_apps(&dir.join("applications"), "", &mut apps);
    }
    apps.sort_by_cached_key(|a| a.name.to_lowercase());
    apps
}

/// 앱 id(`firefox.desktop`, `firefox`)나 이름으로 설치된 앱을 찾는다.
pub fn find_installed(query: &str) -> Option<App> {
    let q = query.trim().to_lowercase();
    let q_id = q.trim_end_matches(".desktop");
    installed().into_iter().find(|a| {
        a.id.trim_end_matches(".desktop").to_lowercase() == q_id || a.name.to_lowercase() == q
    })
}

/// 검색 결과 한 줄. 앱이면 `target`이 .desktop 경로, 명령어면 프로그램 이름.
#[derive(serde::Serialize)]
pub struct Hit {
    pub name: String,
    pub target: String,
    pub app: bool,
}

/// 이름 일부로 설치된 앱(이름·id)과 PATH의 실행 파일을 찾는다. 앱이 먼저 나온다.
pub fn search(query: &str) -> Vec<Hit> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut apps: Vec<(bool, App)> = installed()
        .into_iter()
        .filter_map(|a| {
            let (name, id) = (a.name.to_lowercase(), a.id.to_lowercase());
            (name.contains(&q) || id.contains(&q))
                .then(|| (!(name.starts_with(&q) || id.starts_with(&q)), a))
        })
        .collect();
    apps.sort_by_key(|(weak, _)| *weak); // 안정 정렬: 접두사 일치가 위, 이름순 유지
    let mut hits: Vec<Hit> = apps
        .into_iter()
        .take(8)
        .map(|(_, a)| Hit {
            name: a.name,
            target: a.path.to_string_lossy().into_owned(),
            app: true,
        })
        .collect();

    let mut commands: Vec<String> = Vec::new();
    for dir in env::var_os("PATH").iter().flat_map(env::split_paths) {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.to_lowercase().starts_with(&q)
                && is_executable(&entry.path())
                && !commands.contains(&name)
            {
                commands.push(name);
            }
        }
    }
    commands.sort_by(|a, b| a.len().cmp(&b.len()).then(a.cmp(b)));
    hits.extend(commands.into_iter().take(6).map(|name| Hit {
        target: name.clone(),
        name,
        app: false,
    }));
    hits
}

/// 데스크톱 환경의 즐겨찾기 앱(순서대로). KDE는 kactivitymanagerd, GNOME 계열은 gsettings.
pub fn favorites() -> Vec<PathBuf> {
    let mut ids: Vec<String> = Vec::new();
    fn push(ids: &mut Vec<String>, id: &str) {
        if !ids.iter().any(|i| i == id) {
            ids.push(id.to_string());
        }
    }
    let stats =
        fs::read_to_string(home().join(".config/kactivitymanagerd-statsrc")).unwrap_or_default();
    let mut in_favorites = false;
    for line in stats.lines().map(str::trim) {
        if line.starts_with('[') {
            in_favorites = line.starts_with("[Favorites-");
        } else if let Some(list) = line.strip_prefix("ordering=").filter(|_| in_favorites) {
            for entry in list.split(',') {
                match entry.split_once(':') {
                    Some(("applications", id)) => push(&mut ids, id),
                    _ if entry.starts_with("file://") => push(&mut ids, &entry["file://".len()..]),
                    _ => {}
                }
            }
        }
    }
    if ids.is_empty() {
        let panel = home().join(".config/xfce4/panel");
        let mut files: Vec<PathBuf> = fs::read_dir(panel)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name().is_some_and(|n| {
                    n.to_string_lossy().starts_with("whiskermenu-")
                        && n.to_string_lossy().ends_with(".rc")
                })
            })
            .collect();
        files.sort();
        for file in files {
            for id in whisker_favorites(&fs::read_to_string(file).unwrap_or_default()) {
                push(&mut ids, &id);
            }
        }
    }
    if ids.is_empty() {
        let out = Command::new("gsettings")
            .args(["get", "org.gnome.shell", "favorite-apps"])
            .output();
        if let Some(out) = out.ok().filter(|o| o.status.success()) {
            for id in String::from_utf8_lossy(&out.stdout)
                .split('\'')
                .skip(1)
                .step_by(2)
            {
                push(&mut ids, id);
            }
        }
    }
    let mut found: Vec<PathBuf> = Vec::new();
    for id in ids {
        let path = if id.starts_with('/') {
            Some(PathBuf::from(&id)).filter(|p| p.is_file())
        } else {
            find_desktop(&id)
        };
        if let Some(path) = path.filter(|p| !found.contains(p)) {
            found.push(path);
        }
    }
    found
}

/// XFCE Whisker 메뉴 설정(`favorites=a.desktop,b.desktop`)에서 앱 id를 읽는다.
fn whisker_favorites(text: &str) -> Vec<String> {
    text.lines()
        .find_map(|l| l.trim().strip_prefix("favorites="))
        .map(|v| {
            v.split(',')
                .map(str::trim)
                .filter(|s| s.ends_with(".desktop"))
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

/// xfconf의 `/Net/IconThemeName`.
fn xfce_icon_theme() -> Option<String> {
    let xml =
        fs::read_to_string(home().join(".config/xfce4/xfconf/xfce-perchannel-xml/xsettings.xml"))
            .ok()?;
    let rest = &xml[xml.find("name=\"IconThemeName\"")?..];
    let value = &rest[rest.find("value=\"")? + 7..];
    Some(value[..value.find('"')?].to_string()).filter(|v| !v.is_empty())
}

#[derive(Default)]
pub struct Summary {
    pub added: usize,
    pub duplicate: usize,
    pub no_room: usize,
    pub grown_to: Option<(usize, usize)>,
}

impl std::fmt::Display for Summary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}개 등록", self.added)?;
        if let Some((cols, rows)) = self.grown_to {
            write!(f, "(격자를 {cols}×{rows}로 확장)")?;
        }
        if self.duplicate > 0 {
            write!(f, ", 이미 있음 {}개", self.duplicate)?;
        }
        if self.no_room > 0 {
            write!(f, ", 빈 칸 부족 {}개(크기를 늘려 보세요)", self.no_room)?;
        }
        Ok(())
    }
}

/// 여러 항목을 첫 빈 칸부터 등록한다. 이미 등록된 대상은 건너뛰고, `grow`면 칸이 모자랄 때 격자를 키운다.
pub fn import(paths: &[PathBuf], grow: bool) -> Result<Summary, String> {
    let items: Vec<Item> = paths.iter().filter_map(|p| path_item(p).ok()).collect();
    update(|config| {
        let mut summary = Summary::default();
        if grow {
            let new = items
                .iter()
                .filter(|n| config.items.iter().all(|i| i.target != n.target))
                .count();
            let before = (config.cols, config.rows);
            config.grow_for(new);
            if (config.cols, config.rows) != before {
                summary.grown_to = Some((config.cols, config.rows));
            }
        }
        for item in items {
            if config.items.iter().any(|i| i.target == item.target) {
                summary.duplicate += 1;
            } else if config.add(item, None).is_ok() {
                summary.added += 1;
            } else {
                summary.no_room += 1;
            }
        }
        Ok(summary)
    })
}

/// 설치된 앱 전부 등록(필요하면 격자 확장). 실행 전 설정을 `config.json.bak`로 백업한다.
pub fn import_all() -> Result<String, String> {
    let _ = fs::copy(path(), dir().join("config.json.bak"));
    let paths: Vec<PathBuf> = installed().into_iter().map(|a| a.path).collect();
    import(&paths, true).map(|s| s.to_string())
}

pub fn path_item(path: &Path) -> Result<Item, String> {
    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    if !path.exists() {
        return Err(format!("파일이 없습니다: {}", path.display()));
    }
    let target = path
        .to_str()
        .ok_or("UTF-8이 아닌 경로는 지원하지 않습니다")?
        .to_string();
    let desktop_name = is_desktop(&path)
        .then(|| fs::read_to_string(&path).ok())
        .flatten()
        .and_then(|t| localized_name(&t));
    let name = desktop_name
        .or_else(|| path.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| target.clone());
    Ok(Item {
        slot: 0,
        kind: Kind::Path,
        target,
        name,
        icon: None,
    })
}

/// 명령어에서 실제 프로그램 이름을 찾는다. `systemd-run --user -p X=1 firefox`,
/// `env A=1 nice -n 5 firefox` 같은 앞붙이(래퍼)와 옵션은 건너뛴다.
fn program_word(command: &str) -> Option<&str> {
    const WRAPPERS: [&str; 12] = [
        "systemd-run",
        "env",
        "nice",
        "ionice",
        "nohup",
        "setsid",
        "sudo",
        "taskset",
        "timeout",
        "prlimit",
        "cpulimit",
        "firejail",
    ];
    let mut words = command.split_whitespace().peekable();
    let mut wrapped = false;
    let mut first = None;
    while let Some(w) = words.next() {
        first.get_or_insert(w);
        let base = w.rsplit('/').next().unwrap_or(w);
        if WRAPPERS.contains(&base) {
            wrapped = true;
            continue;
        }
        if wrapped && (w.starts_with('-') || w.contains('=')) {
            // 옵션 값이 따로 오는 형태(-p X=1, -n 5)는 값도 건너뛴다.
            if w.starts_with('-') && !w.contains('=') && w.len() == 2 {
                if let Some(v) = words.peek() {
                    if !v.starts_with('-') && (v.contains('=') || v.parse::<f64>().is_ok()) {
                        words.next();
                    }
                }
            }
            continue;
        }
        if !wrapped && w.contains('=') && !w.starts_with('/') {
            continue; // VAR=값 firefox
        }
        return Some(w);
    }
    first
}

pub fn command_item(command: &str) -> Result<Item, String> {
    let command = command.trim();
    let first = program_word(command).ok_or("빈 명령어입니다")?;
    let name = first.rsplit('/').next().unwrap_or(first).to_string();
    Ok(Item {
        slot: 0,
        kind: Kind::Command,
        target: command.into(),
        name,
        icon: None,
    })
}

/// 설치된 앱 이름이면 그 앱, 아니면 셸 명령어.
pub fn resolve_app(input: &str) -> Result<Item, String> {
    match find_desktop(input) {
        Some(desktop) => path_item(&desktop),
        None => command_item(input),
    }
}

/// 경로 → 설치된 앱 이름 → 셸 명령어 순으로 해석한다.
pub fn resolve(input: &str) -> Result<Item, String> {
    if Path::new(input).exists() {
        path_item(Path::new(input))
    } else {
        resolve_app(input)
    }
}

fn icon_theme() -> String {
    fs::read_to_string(home().join(".config/kdeglobals"))
        .ok()
        .and_then(|t| ini_value(&t, "Icons", "Theme"))
        .or_else(xfce_icon_theme)
        .or_else(|| {
            let t = fs::read_to_string(home().join(".config/gtk-3.0/settings.ini")).ok()?;
            ini_value(&t, "Settings", "gtk-icon-theme-name")
        })
        .unwrap_or_else(|| "breeze".into())
}

fn themed(name: &str) -> Option<PathBuf> {
    let name = name.trim();
    if Path::new(name).is_absolute() || name.starts_with("~/") {
        let p = if let Some(rest) = name.strip_prefix("~/") {
            home().join(rest)
        } else {
            PathBuf::from(name)
        };
        return Some(p).filter(|p| p.is_file());
    }
    let _ = icon_theme();
    // Icon=firefox.png / Icon=firefox.svg 형태도 이름만으로 찾는다.
    let stem = name
        .rsplit('/')
        .next()
        .unwrap_or(name)
        .rsplit_once('.')
        .filter(|(_, ext)| matches!(ext.to_lowercase().as_str(), "png" | "svg" | "xpm" | "ico"))
        .map(|(stem, _)| stem)
        .unwrap_or(name);
    icon_index()
        .by_name
        .get(&stem.to_lowercase())
        .cloned()
        .or_else(|| fuzzy_icon(stem))
}

/// 패널 공용 아이콘: 테마 아이콘 이름/파일 경로/확장자를 실제 아이콘
/// 이미지 data URL로 돌려준다. treesize·네트워크·SSH·FTP 패널에서 쓴다.
#[tauri::command(async)]
pub fn panel_icon(name: String) -> Option<String> {
    let key = name.trim().to_lowercase();
    let mapped = match key.as_str() {
        "folder" | "dir" | "directory" => "folder",
        "network" | "smb" | "nfs" | "sftp" | "ftp" | "ssh" => "folder-remote",
        "file" => "text-x-generic",
        "image" | "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "ico" | "bmp" => {
            "image-x-generic"
        }
        "audio" | "mp3" | "flac" | "ogg" | "wav" | "m4a" => "audio-x-generic",
        "video" | "mp4" | "mkv" | "avi" | "mov" | "webm" => "video-x-generic",
        "zip" | "tar" | "gz" | "xz" | "7z" | "rar" | "bz2" => "package-x-generic",
        "pdf" => "application-pdf",
        "txt" | "md" | "log" => "text-x-generic",
        "desktop" => "application-x-executable",
        other => other,
    };
    themed(mapped)
        .and_then(|p| data_url(&p))
        .or_else(|| themed("text-x-generic").and_then(|p| data_url(&p)))
}

/// 웹뷰가 못 읽는 형식(xpm 등)을 gdk-pixbuf로 읽어 PNG data URL로 바꾼다.
fn pixbuf_png(_path: &Path) -> Option<String> {
    None
}

/// 실행 파일 이름(`remote-setup`)으로, 같은 Exec를 쓰는 설치된 앱의 아이콘 이름을 찾는다.
fn exec_icons() -> &'static std::collections::HashMap<String, String> {
    static MAP: std::sync::OnceLock<std::collections::HashMap<String, String>> =
        std::sync::OnceLock::new();
    const GENERIC: [&str; 12] = [
        "sh", "bash", "env", "xdg-open", "python", "python3", "java", "flatpak", "snap", "gio",
        "wine", "sudo",
    ];
    MAP.get_or_init(|| {
        let mut map = std::collections::HashMap::new();
        for app in installed() {
            let Ok(text) = fs::read_to_string(&app.path) else {
                continue;
            };
            let (Some(exec), Some(icon)) =
                (desktop_value(&text, "Exec"), desktop_value(&text, "Icon"))
            else {
                continue;
            };
            let program = exec
                .split_whitespace()
                .find(|w| !w.contains('=') && *w != "env")
                .unwrap_or("");
            let base = program
                .trim_matches('"')
                .rsplit('/')
                .next()
                .unwrap_or("")
                .to_lowercase();
            if !base.is_empty() && !GENERIC.contains(&base.as_str()) {
                map.entry(base).or_insert(icon);
            }
        }
        map
    })
}

/// 설치된 앱 아이콘 파일 색인(이름 → 가장 좋은 파일).
struct IconIndex {
    by_name: std::collections::HashMap<String, PathBuf>,
    names: Vec<String>,
}

fn icon_size_rank(path: &Path) -> u32 {
    match path.extension().and_then(|e| e.to_str()) {
        Some("svg") => 0,
        Some("xpm") => 1000,
        _ => {
            // 48~64px 근처가 좋다. 경로에서 `48x48`, `64` 같은 폴더 이름을 읽는다.
            let size = path
                .components()
                .filter_map(|c| {
                    c.as_os_str()
                        .to_str()?
                        .split(['x', '@'])
                        .next()?
                        .parse::<u32>()
                        .ok()
                })
                .last()
                .unwrap_or(48);
            1 + size.abs_diff(64)
        }
    }
}

fn walk_icons(
    dir: &Path,
    depth: u32,
    in_apps: bool,
    best: &mut std::collections::HashMap<String, (u32, PathBuf)>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if depth < 6 {
                walk_icons(&path, depth + 1, in_apps || name == "apps", best);
            }
        } else if true {
            let _ = in_apps;
            let Some((stem, ext)) = name.rsplit_once('.') else {
                continue;
            };
            if matches!(ext, "svg" | "png" | "xpm") {
                let rank = icon_size_rank(&path);
                let slot = best
                    .entry(stem.to_lowercase())
                    .or_insert((u32::MAX, path.clone()));
                if rank < slot.0 {
                    *slot = (rank, path);
                }
            }
        }
    }
}

fn icon_index() -> &'static IconIndex {
    static INDEX: std::sync::OnceLock<IconIndex> = std::sync::OnceLock::new();
    INDEX.get_or_init(|| {
        let mut best = std::collections::HashMap::new();
        for dir in data_dirs() {
            walk_icons(&dir.join("icons"), 0, false, &mut best);
        }
        walk_icons(&home().join(".icons"), 0, false, &mut best);
        walk_icons(Path::new("/usr/share/pixmaps"), 0, true, &mut best);
        let by_name: std::collections::HashMap<_, _> =
            best.into_iter().map(|(k, (_, p))| (k, p)).collect();
        let mut names: Vec<String> = by_name.keys().cloned().collect();
        names.sort();
        IconIndex { by_name, names }
    })
}

/// 이름 `remote-setup`에서 아이콘 이름 후보를 만든다: 원본, 군더더기 뺀 이름, 구분자 변형.
fn icon_name_variants(name: &str) -> Vec<String> {
    const SUFFIX: [&str; 12] = [
        "-setup",
        "-install",
        "-installer",
        "-launcher",
        "-gui",
        "-cli",
        "-client",
        "-bin",
        "-app",
        "-desktop",
        "-start",
        "-run",
    ];
    let mut base = name.to_lowercase();
    for ext in [
        ".sh",
        ".py",
        ".appimage",
        ".exe",
        ".bin",
        ".run",
        ".pl",
        ".rb",
    ] {
        if let Some(stripped) = base.strip_suffix(ext) {
            base = stripped.to_string();
        }
    }
    let mut out = vec![base.clone()];
    let mut stem = base
        .trim_end_matches(|c: char| c.is_ascii_digit() || c == '.' || c == '-' || c == '_')
        .to_string();
    for suffix in SUFFIX {
        if let Some(s) = stem.strip_suffix(suffix) {
            stem = s.to_string();
        }
    }
    for v in [
        stem.clone(),
        stem.replace('-', "_"),
        stem.replace('_', "-"),
        stem.replace(['-', '_', ' '], ""),
    ] {
        if v.len() >= 3 && !out.contains(&v) {
            out.push(v);
        }
    }
    out
}

/// 이름이 비슷한 설치된 아이콘 파일을 찾는다. 정확히 같은 이름 → 단어별 → 부분 일치 순.
fn fuzzy_icon(name: &str) -> Option<PathBuf> {
    const STOP: [&str; 16] = [
        "app", "bin", "run", "setup", "install", "tool", "tools", "gui", "cli", "the", "for",
        "and", "new", "test", "my", "start",
    ];
    let index = icon_index();
    let variants = icon_name_variants(name);
    if let Some(p) = variants
        .iter()
        .filter(|v| v.len() >= 3)
        .find_map(|v| index.by_name.get(v))
    {
        return Some(p.clone());
    }
    let mut tokens: Vec<String> = variants
        .iter()
        .flat_map(|v| {
            v.split(|c: char| !c.is_alphanumeric())
                .map(String::from)
                .collect::<Vec<_>>()
        })
        .filter(|t| t.chars().count() >= 3 && !STOP.contains(&t.as_str()))
        .collect();
    tokens.sort_by_key(|t| std::cmp::Reverse(t.len()));
    tokens.dedup();
    if let Some(p) = tokens.iter().find_map(|t| index.by_name.get(t)) {
        return Some(p.clone());
    }
    // 부분 일치는 오탐이 많아 4글자 이상일 때만, 가장 짧은(가장 가까운) 이름을 고른다.
    let contains = |needle: &str| {
        index
            .names
            .iter()
            .filter(|n| n.contains(needle))
            .min_by_key(|n| n.len())
    };
    variants
        .iter()
        .chain(tokens.iter())
        .filter(|v| v.chars().count() >= 4)
        .find_map(|v| contains(v))
        .and_then(|n| index.by_name.get(n).cloned())
}

/// 실행 파일 주변(같은 폴더, 상위 3단계, icons/assets 등 하위 폴더)의 이미지.
fn nearby_icon(path: &Path) -> Option<PathBuf> {
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    let mut dir = path.parent();
    for _ in 0..4 {
        let d = dir?;
        for sub in [
            "",
            "icons",
            "icon",
            "assets",
            "img",
            "images",
            "resources",
            "res",
            "share/icons",
        ] {
            for base in [stem.as_str(), "icon", "logo", "app"] {
                for ext in ["png", "svg", "ico", "xpm"] {
                    let p = d.join(sub).join(format!("{base}.{ext}"));
                    if p.is_file() && data_url(&p).is_some() {
                        return Some(p);
                    }
                }
            }
        }
        dir = d.parent().filter(|p| p.components().count() > 3); // /home/user 위로는 올라가지 않는다
    }
    None
}

/// 아이콘이 없는 항목에 붙일 아이콘 파일 경로.
pub fn find_icon_for(item: &Item) -> Option<String> {
    let found = match item.kind {
        Kind::Path if is_executable(Path::new(&item.target)) => {
            nearby_icon(Path::new(&item.target))
        }
        _ => None,
    };
    found
        .or_else(|| fuzzy_icon(&item.name))
        .or_else(|| match item.kind {
            Kind::Path => Path::new(&item.target)
                .file_name()
                .and_then(|n| fuzzy_icon(&n.to_string_lossy())),
            Kind::Command => None,
        })
        .map(|p| p.to_string_lossy().into_owned())
}

pub struct AutoReport {
    pub found: Vec<(String, String)>,
    pub missing: Vec<String>,
}

impl std::fmt::Display for AutoReport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "아이콘 {}개 붙임", self.found.len())?;
        if !self.missing.is_empty() {
            let shown: Vec<&str> = self.missing.iter().take(5).map(String::as_str).collect();
            let more = self.missing.len().saturating_sub(5);
            write!(
                f,
                ", 못 찾음 {}개({}{})",
                self.missing.len(),
                shown.join(", "),
                if more > 0 {
                    format!(" 외 {more}")
                } else {
                    String::new()
                }
            )?;
        }
        Ok(())
    }
}

/// 아이콘이 없는(글자 타일로 보이는) 항목에 아이콘을 찾아 설정에 저장한다. 직전 설정은 config.json.bak.
pub fn auto_icons() -> Result<AutoReport, String> {
    let config = load()?;
    let (mut found, mut missing) = (Vec::new(), Vec::new());
    let mut apply: Vec<(usize, String, String)> = Vec::new();
    for item in config
        .items
        .iter()
        .filter(|i| i.icon.is_none() && icon_for(i).is_none())
    {
        match find_icon_for(item) {
            Some(icon) => {
                found.push((item.name.clone(), icon.clone()));
                apply.push((item.slot, item.target.clone(), icon));
            }
            None => missing.push(item.name.clone()),
        }
    }
    if !apply.is_empty() {
        let _ = fs::copy(path(), dir().join("config.json.bak"));
        update(|c| {
            for (slot, target, icon) in &apply {
                if let Some(i) = c
                    .items
                    .iter_mut()
                    .find(|i| i.slot == *slot && i.target == *target)
                {
                    i.icon = Some(icon.clone());
                }
            }
            Ok(())
        })?;
    }
    Ok(AutoReport { found, missing })
}

/// 실행 파일 옆의 `<이름>.png`, `icon.png`, `logo.svg` 같은 이미지.
fn neighbor_icon(path: &Path) -> Option<String> {
    let dir = path.parent()?;
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    [stem.as_str(), "icon", "logo"]
        .iter()
        .flat_map(|base| ["png", "svg", "ico", "xpm"].map(|ext| dir.join(format!("{base}.{ext}"))))
        .filter(|p| p.is_file())
        .find_map(|p| data_url(&p))
}

fn data_url(path: &Path) -> Option<String> {
    // 아이콘 파일 읽기+base64는 경로·크기·수정시각 기준으로 캐시한다.
    // 독 재진입마다 전 항목 아이콘을 다시 읽어 전송하던 비용 제거.
    static CACHE: std::sync::Mutex<
        Option<std::collections::HashMap<std::path::PathBuf, (u64, i64, Option<String>)>>,
    > = std::sync::Mutex::new(None);
    let meta = fs::metadata(path).ok();
    let stamp = meta.as_ref().map(|m| {
        (
            m.len(),
            m.modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0),
        )
    });
    if let Some((len, mtime)) = stamp {
        if let Ok(guard) = CACHE.lock() {
            if let Some((cached_len, cached_mtime, url)) =
                guard.as_ref().and_then(|map| map.get(path))
            {
                if *cached_len == len && *cached_mtime == mtime {
                    return url.clone();
                }
            }
        }
    }
    let url = data_url_uncached(path);
    if let Some((len, mtime)) = stamp {
        if let Ok(mut guard) = CACHE.lock() {
            let map = guard.get_or_insert_with(Default::default);
            if map.len() > 2000 {
                map.clear();
            }
            map.insert(path.to_path_buf(), (len, mtime, url.clone()));
        }
    }
    url
}

fn data_url_uncached(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if matches!(
        ext.as_str(),
        "xpm" | "bmp" | "tif" | "tiff" | "tga" | "pnm" | "ppm" | "pbm"
    ) {
        return pixbuf_png(path);
    }
    let mime = match ext.as_str() {
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        _ => return None,
    };
    if fs::metadata(path).ok()?.len() > 4 * 1024 * 1024 {
        return None;
    }
    Some(format!(
        "data:{mime};base64,{}",
        b64_encode(&fs::read(path).ok()?)
    ))
}

/// 사용자가 준 아이콘(파일 경로나 테마 아이콘 이름)을 저장할 값으로 바꾼다.
pub fn custom_icon(input: &str) -> Result<String, String> {
    let input = input.trim();
    let expanded = match input.strip_prefix("~/") {
        Some(rest) => home().join(rest),
        None => PathBuf::from(input),
    };
    let value = match fs::canonicalize(&expanded) {
        Ok(path) if path.is_file() => path.to_string_lossy().into_owned(),
        _ => input.to_string(),
    };
    themed(&value)
        .and_then(|p| data_url(&p))
        .map(|_| value)
        .ok_or_else(|| format!("아이콘으로 쓸 수 없습니다: {input} (png, svg, jpg, gif, webp, ico 4MB 이하 또는 아이콘 이름)"))
}

/// 항목의 아이콘을 data URL로 돌려준다. 없으면 UI가 글자 아이콘을 그린다.
pub fn icon_for(item: &Item) -> Option<String> {
    let lookup = |name: &str| themed(name).and_then(|p| data_url(&p));
    if let Some(custom) = &item.icon {
        return lookup(custom);
    }
    match item.kind {
        // 테마에 없으면 None: 범용 아이콘 대신 UI가 이름 첫 글자 타일을 그린다.
        Kind::Command => lookup(&item.name).or_else(|| {
            exec_icons()
                .get(&item.name.to_lowercase())
                .and_then(|n| lookup(n))
        }),
        Kind::Path => {
            let path = Path::new(&item.target);
            if is_desktop(path) {
                let text = fs::read_to_string(path).ok();
                text.and_then(|t| desktop_value(&t, "Icon"))
                    .and_then(|n| lookup(&n))
            } else if path.is_dir() {
                lookup("folder")
            } else if let Some(image) = data_url(path) {
                Some(image)
            } else if is_executable(path) {
                let program = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                lookup(&item.name)
                    .or_else(|| exec_icons().get(&program).and_then(|n| lookup(n)))
                    .or_else(|| neighbor_icon(path))
            } else {
                lookup("text-x-generic")
            }
        }
    }
}

fn spawn(mut command: Command) -> Result<(), String> {
    let mut child = command
        .current_dir(home())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|e| e.to_string())?;
    thread::spawn(move || child.wait());
    Ok(())
}

pub fn launch(item: &Item) -> Result<(), String> {
    let mut command;
    match item.kind {
        Kind::Command => {
            command = Command::new("sh");
            command.arg("-c").arg(&item.target);
        }
        Kind::Path => {
            let path = Path::new(&item.target);
            if !path.exists() {
                return Err(format!("파일이 없습니다: {}", item.target));
            }
            if is_desktop(path) {
                // Exec의 필드 코드, Terminal=, Path= 처리는 gio에 맡긴다.
                command = Command::new("gio");
                command.arg("launch").arg(path);
            } else if is_executable(path) {
                command = Command::new(path);
            } else {
                command = Command::new("xdg-open");
                command.arg(path);
            }
        }
    }
    spawn(command)
}

// ---------- Tauri 커맨드 ----------
#[derive(Serialize)]
pub struct DockView {
    pub cols: usize,
    pub rows: usize,
    pub show_names: bool,
    pub cell: u32,
    pub items: Vec<DockViewItem>,
    pub config_path: String,
    pub autostart_enabled: bool,
    pub autostart_external: bool,
}
#[derive(Serialize)]
pub struct DockViewItem {
    pub slot: usize,
    pub name: String,
    pub file: String,
    pub target: String,
    pub kind: String,
    pub icon: Option<String>,
}

#[tauri::command]
pub async fn dock_get_view() -> Result<DockView, String> {
    tauri::async_runtime::spawn_blocking(move || dock_get_view_blocking())
        .await
        .map_err(|e| e.to_string())?
}

fn dock_get_view_blocking() -> Result<DockView, String> {
    let config = load()?;
    let items = config
        .items
        .iter()
        .map(|i| {
            let file = match i.kind {
                Kind::Path => i.target.rsplit('/').next().unwrap_or_default().to_string(),
                Kind::Command => i.target.clone(),
            };
            DockViewItem {
                slot: i.slot,
                name: i.name.clone(),
                file,
                target: i.target.clone(),
                kind: match i.kind {
                    Kind::Path => "path".into(),
                    Kind::Command => "command".into(),
                },
                icon: icon_for(i),
            }
        })
        .collect();
    Ok(DockView {
        cols: config.cols,
        rows: config.rows,
        show_names: config.show_names,
        cell: config.cell,
        items,
        config_path: path().to_string_lossy().into_owned(),
        autostart_enabled: false,
        autostart_external: false,
    })
}
#[tauri::command(async)]
pub fn dock_add_paths(paths: Vec<PathBuf>, slot: Option<usize>) -> Result<(), String> {
    let items = paths
        .iter()
        .map(|p| path_item(p))
        .collect::<Result<Vec<_>, _>>()?;
    update(|config| {
        for (n, item) in items.into_iter().enumerate() {
            config.add(item, slot.map(|s| s.saturating_add(n)))?;
        }
        Ok(())
    })
}
#[tauri::command(async)]
pub fn dock_add_input(input: String, name: String, slot: Option<usize>) -> Result<(), String> {
    let input = input.trim();
    let home = std::env::var("HOME").unwrap_or_default();
    let expanded = match input.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("{home}{rest}"),
        _ => input.to_string(),
    };
    let p = std::path::Path::new(&expanded);
    let mut item = if p.is_absolute() && p.exists() {
        path_item(p)?
    } else if input.contains('/') {
        command_item(input)?
    } else {
        resolve_app(input)?
    };
    if !name.trim().is_empty() {
        item.name = name.trim().to_string();
    }
    update(|c| c.add(item, slot).map(drop))
}
#[tauri::command(async)]
pub fn dock_launch(slot: usize) -> Result<(), String> {
    let config = load()?;
    let item = config
        .items
        .iter()
        .find(|i| i.slot == slot)
        .ok_or("빈 칸입니다")?;
    launch(item)
}
#[tauri::command(async)]
pub fn dock_launch_app(path: PathBuf) -> Result<(), String> {
    launch(&path_item(&path)?)
}
#[tauri::command(async)]
pub fn dock_remove(slot: usize) -> Result<(), String> {
    update(|c| c.remove(slot).map(drop))
}
#[tauri::command(async)]
pub fn dock_rename(slot: usize, name: String) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("이름을 입력하세요".into());
    }
    update(|c| {
        let i = c
            .items
            .iter_mut()
            .find(|i| i.slot == slot)
            .ok_or("해당 칸에 항목이 없습니다")?;
        i.name = name.trim().to_string();
        Ok(())
    })
}
#[tauri::command(async)]
pub fn dock_set_icon(slot: usize, icon: String) -> Result<(), String> {
    let icon = if icon.trim().is_empty() {
        None
    } else {
        Some(custom_icon(&icon)?)
    };
    update(|c| c.set_icon(slot, icon))
}
#[derive(Serialize)]
pub struct DockAppView {
    pub name: String,
    pub group: &'static str,
    pub path: String,
    pub favorite: bool,
    pub added: bool,
}
#[tauri::command(async)]
pub fn dock_list_apps() -> Result<Vec<DockAppView>, String> {
    let favorites = favorites();
    let added: Vec<String> = load()?.items.into_iter().map(|i| i.target).collect();
    Ok(installed()
        .into_iter()
        .map(|a| {
            let path = a.path.to_string_lossy().into_owned();
            DockAppView {
                favorite: favorites.contains(&a.path),
                added: added.contains(&path),
                group: a.group,
                name: a.name,
                path,
            }
        })
        .collect())
}
#[tauri::command(async)]
pub fn dock_app_icon(path: String) -> Option<String> {
    icon_for(&path_item(std::path::Path::new(&path)).ok()?)
}
#[tauri::command(async)]
pub fn dock_search_programs(query: String) -> Vec<Hit> {
    search(&query)
}
#[tauri::command(async)]
pub fn dock_auto_icons() -> Result<String, String> {
    auto_icons().map(|r| r.to_string())
}
#[tauri::command(async)]
pub fn dock_import_apps(paths: Vec<PathBuf>) -> Result<String, String> {
    import(&paths, false).map(|s| s.to_string())
}
#[tauri::command(async)]
pub fn dock_import_favorites() -> Result<String, String> {
    let favorites = favorites();
    if favorites.is_empty() {
        return Err("즐겨찾기 앱을 찾지 못했습니다".into());
    }
    import(&favorites, false).map(|s| s.to_string())
}
#[tauri::command(async)]
pub fn dock_import_all_apps() -> Result<String, String> {
    import_all()
}
#[tauri::command(async)]
pub fn dock_set_show_names(on: bool) -> Result<(), String> {
    update(|c| {
        c.show_names = on;
        Ok(())
    })
}
#[tauri::command(async)]
pub fn dock_set_cell(px: u32) -> Result<(), String> {
    update(|c| c.set_cell(px))
}
#[tauri::command(async)]
pub fn dock_swap(from: usize, to: usize) -> Result<(), String> {
    update(|c| {
        c.swap(from, to);
        Ok(())
    })
}
#[tauri::command(async)]
pub fn dock_set_grid(size: String) -> Result<(), String> {
    let (cols, rows) = parse_grid(&size).ok_or("10*3 형식으로 입력하세요")?;
    update(|c| c.set_grid(cols, rows))
}

#[cfg(test)]
mod config_tests {
    use super::*;
    fn item(slot: usize) -> Item {
        Item {
            slot,
            kind: Kind::Path,
            target: format!("/tmp/{slot}"),
            name: format!("i{slot}"),
            icon: None,
        }
    }
    #[test]
    fn normalize_clamps_and_dedupes() {
        let mut c = Config {
            cols: 0,
            rows: usize::MAX,
            cell: 0,
            items: vec![item(0), item(0), item(9999)],
            ..Config::default()
        };
        c.normalize();
        assert_eq!(c.cols, 1);
        assert_eq!(c.rows, MAX_SIDE);
        assert_eq!(c.cell, MIN_CELL);
        assert_eq!(c.items.len(), 1);
        assert_eq!(c.capacity(), MAX_SIDE);
        let mut c2 = Config { cols: usize::MAX, rows: usize::MAX, cell: u32::MAX, ..Config::default() };
        assert_eq!(c2.capacity(), usize::MAX); // saturating, no panic
        c2.normalize();
        assert_eq!((c2.cols, c2.rows, c2.cell), (MAX_SIDE, MAX_SIDE, MAX_CELL));
    }
    #[test]
    fn grow_for_never_divides_by_zero_or_overflows() {
        let mut c = Config { cols: 0, rows: 0, ..Config::default() };
        c.grow_for(usize::MAX);
        assert!((1..=MAX_SIDE).contains(&c.cols));
        assert!((1..=MAX_SIDE).contains(&c.rows));
    }
    #[test]
    fn set_grid_rejects_out_of_range() {
        let mut c = Config::default();
        assert!(c.set_grid(0, 4).is_err());
        assert!(c.set_grid(4, MAX_SIDE + 1).is_err());
        assert!(c.set_cell(MIN_CELL - 1).is_err());
        assert!(c.set_cell(MAX_CELL + 1).is_err());
    }
}
