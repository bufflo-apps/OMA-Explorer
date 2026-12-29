//! BuffloBuildTest core: received source zip -> extract -> build/run test.
//! No network, no publishing. Everything runs locally in the target folder.
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub type R<T> = Result<T, String>;
fn err<T>(m: impl Into<String>) -> R<T> {
    Err(m.into())
}

pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}
pub fn expand_home(p: &str) -> PathBuf {
    if p == "~" {
        return home_dir();
    }
    if let Some(rest) = p.strip_prefix("~/") {
        return home_dir().join(rest);
    }
    PathBuf::from(p)
}
pub fn data_dir() -> PathBuf {
    home_dir().join(".local/share/bufflobuildtest")
}

// ---------- settings & shortcuts ----------
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Shortcut {
    pub id: u64,
    /// Display number, assigned in creation order and kept stable.
    pub number: u64,
    pub name: String,
    pub zip_path: String,
    /// Default run option id (see OPTIONS).
    #[serde(default = "default_option")]
    pub option: String,
    #[serde(default)]
    pub custom_command: String,
    /// Folder the zip was extracted to last time (empty = not extracted yet).
    #[serde(default)]
    pub extracted_dir: String,
}
fn default_option() -> String {
    "once".into()
}

/// Result of folding a zip into the shortcut buttons (v7): the one
/// button for the program, plus what happened, so the UI can log it
/// and run the opened zip even when the button kept a newer version.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortcutAdd {
    pub shortcut: Shortcut,
    /// "created" | "updated" | "same" | "kept_newer"
    pub action: String,
    /// Display name of the zip that was opened, e.g. "bufflozip v25".
    pub opened_name: String,
    /// Button name before this add (empty when created).
    pub previous_name: String,
    /// Button name after this add, e.g. "bufflozip v28".
    pub button_name: String,
}

/// One bookmarked source folder (v5). The 10-second watcher watches
/// every bookmark, not just the currently open source folder.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SourceBookmark {
    pub id: u64,
    pub name: String,
    pub path: String,
    /// Zips already sitting in this folder when it was first watched
    /// are recorded as seen (not auto-built en masse). A bookmark
    /// added later gets its own baseline on the next watch tick.
    #[serde(default)]
    pub baselined: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    /// Currently active source folder; always one of source_bookmarks.
    #[serde(default = "default_source")]
    pub source_dir: String,
    /// All bookmarked source folders (v5). v4 settings have none:
    /// the old single source_dir becomes the first bookmark.
    #[serde(default)]
    pub source_bookmarks: Vec<SourceBookmark>,
    #[serde(default = "default_target")]
    pub target_dir: String,
    #[serde(default)]
    pub shortcuts: Vec<Shortcut>,
    #[serde(default)]
    pub next_number: u64,
    #[serde(default)]
    pub theme: String,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub last_dir: String,
    /// The first-run "folder was created" banner is shown only once.
    #[serde(default)]
    pub notice_dismissed: bool,
    #[serde(default = "default_sort_key")]
    pub sort_key: String,
    #[serde(default = "default_true")]
    pub sort_desc: bool,
    /// 10-second source-folder check (detection only by default, v9):
    /// a new file is classified and shown at the top with a run button.
    /// Nothing extracts/builds/deploys/installs/runs until Bufflo
    /// presses that file's button, unless he enabled auto-run for its
    /// kind or project rule below. Default on (detection).
    #[serde(default = "default_true")]
    pub auto_watch: bool,
    /// Files already handled by the watcher (name identity + size +
    /// modified), so the same file is never auto-run twice.
    #[serde(default)]
    pub processed: Vec<ProcessedFile>,
    /// First v4 run records the zips already sitting in the source
    /// folder as seen, instead of auto-building the whole folder.
    #[serde(default)]
    pub watch_baseline_done: bool,
    /// v11/v10: the seen-file record used to be capped at 500, so in a
    /// folder with more old files than that the oldest records fell
    /// off and those files were re-detected (and re-logged) forever.
    /// On the first scan with this flag unset, a large pile of
    /// unrecorded old files is recorded as seen in one summary line
    /// instead of one log line per file.
    #[serde(default)]
    pub watch_seen_v2: bool,
    /// Project file-name rules (v8 Zip Smart): when a downloaded file
    /// name matches a pattern, handle it the registered way
    /// (auto/build/deploy/install/custom command) with one click.
    #[serde(default)]
    pub project_rules: Vec<ProjectRule>,
    /// Kinds Bufflo explicitly enabled for auto-run in Settings
    /// ("zip" | "tarball" | "deb" | "appimage"). Default: empty =
    /// detect only, never auto-run (v9, Bufflo rule).
    #[serde(default)]
    pub auto_run_kinds: Vec<String>,
}

/// One registered project rule: file-name pattern -> handling.
/// action: "auto" | "build" | "deploy" | "install" | "custom".
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProjectRule {
    pub id: u64,
    /// Glob with * and ? (e.g. "buffsw-web-*"), or plain substring.
    pub pattern: String,
    #[serde(default = "default_rule_action")]
    pub action: String,
    /// Shell command for action="custom", run in the extracted root.
    #[serde(default)]
    pub command: String,
    /// Auto-run matching arrivals without a button press. Only when
    /// Bufflo turned it on for this rule; default off (detect only).
    #[serde(default)]
    pub auto_run: bool,
}
fn default_rule_action() -> String { "auto".into() }

/// One zip the watcher has already handled.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProcessedFile {
    pub path: String,
    /// Program+version identity, e.g. "bufflozip-v28" (date and "(1)"
    /// copy suffix removed), so a re-downloaded copy of the same
    /// version is not auto-run again.
    pub identity: String,
    pub size: u64,
    pub modified: i64,
}
fn default_sort_key() -> String { "date".into() }
fn default_true() -> bool { true }
fn default_source() -> String {
    "~/bufflo/zip".into()
}
fn default_target() -> String {
    "~/bufflo/src".into()
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            source_dir: default_source(),
            source_bookmarks: vec![SourceBookmark {
                id: 1,
                name: bookmark_name(&default_source()),
                path: default_source(),
                baselined: false,
            }],
            target_dir: default_target(),
            shortcuts: vec![],
            next_number: 1,
            theme: String::new(),
            lang: String::new(),
            last_dir: String::new(),
            notice_dismissed: false,
            sort_key: default_sort_key(),
            sort_desc: true,
            auto_watch: true,
            processed: vec![],
            watch_baseline_done: false,
            watch_seen_v2: false,
            project_rules: vec![],
            auto_run_kinds: vec![],
        }
    }
}
impl Settings {
    pub fn load_from(path: &Path) -> Settings {
        let mut s: Settings = fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        s.normalize_bookmarks();
        s.unify_shortcuts();
        s
    }
    /// v4 -> v5 migration and invariant keeper: the old single
    /// source_dir becomes the first bookmark, duplicate paths fold
    /// into one, and the active source_dir is always bookmarked.
    pub fn normalize_bookmarks(&mut self) {
        let mut kept: Vec<SourceBookmark> = Vec::new();
        for b in self.source_bookmarks.drain(..) {
            let path = b.path.trim().to_string();
            if path.is_empty() {
                continue;
            }
            if let Some(slot) = kept
                .iter_mut()
                .find(|k| same_folder(&k.path, &path))
            {
                slot.baselined |= b.baselined;
                if slot.name.trim().is_empty() {
                    slot.name = b.name;
                }
            } else {
                kept.push(SourceBookmark {
                    name: if b.name.trim().is_empty() {
                        bookmark_name(&path)
                    } else {
                        b.name
                    },
                    path,
                    ..b
                });
            }
        }
        self.source_bookmarks = kept;
        if self.source_bookmarks.is_empty() {
            // v4 settings: single source becomes the first bookmark.
            // If v4 already baselined it, do not baseline it again.
            let path = if self.source_dir.trim().is_empty() {
                default_source()
            } else {
                self.source_dir.clone()
            };
            self.source_bookmarks.push(SourceBookmark {
                id: 1,
                name: bookmark_name(&path),
                path,
                baselined: self.watch_baseline_done,
            });
        }
        // Active source must be one of the bookmarks.
        if !self
            .source_bookmarks
            .iter()
            .any(|b| same_folder(&b.path, &self.source_dir))
        {
            let id = self.next_bookmark_id();
            let path = self.source_dir.clone();
            self.source_bookmarks.push(SourceBookmark {
                id,
                name: bookmark_name(&path),
                path,
                baselined: false,
            });
        }
        // Stable unique ids even if an old/hand-edited file repeats one.
        let mut seen: Vec<u64> = Vec::new();
        for i in 0..self.source_bookmarks.len() {
            if self.source_bookmarks[i].id == 0 || seen.contains(&self.source_bookmarks[i].id) {
                self.source_bookmarks[i].id = seen.iter().max().copied().unwrap_or(0) + 1;
            }
            seen.push(self.source_bookmarks[i].id);
        }
    }
    fn next_bookmark_id(&self) -> u64 {
        self.source_bookmarks.iter().map(|b| b.id).max().unwrap_or(0) + 1
    }
    /// Add a source-folder bookmark (or return the existing one for
    /// the same folder). A new bookmark is not baselined yet: the
    /// watcher first records the zips already in it as seen, then
    /// auto-builds only new arrivals.
    pub fn add_source_bookmark(&mut self, path: &str, name: &str) -> SourceBookmark {
        self.normalize_bookmarks();
        let path = path.trim();
        if let Some(b) = self
            .source_bookmarks
            .iter()
            .find(|b| same_folder(&b.path, path))
        {
            return b.clone();
        }
        let b = SourceBookmark {
            id: self.next_bookmark_id(),
            name: if name.trim().is_empty() {
                bookmark_name(path)
            } else {
                name.trim().to_string()
            },
            path: path.to_string(),
            baselined: false,
        };
        self.source_bookmarks.push(b.clone());
        b
    }
    /// Make a bookmarked folder the active source folder (adding the
    /// bookmark first if needed). Returns the bookmark.
    pub fn set_active_source(&mut self, path: &str) -> SourceBookmark {
        let b = self.add_source_bookmark(path, "");
        self.source_dir = b.path.clone();
        b
    }
    pub fn rename_source_bookmark(&mut self, id: u64, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        if let Some(b) = self.source_bookmarks.iter_mut().find(|b| b.id == id) {
            b.name = name.to_string();
            true
        } else {
            false
        }
    }
    /// Remove a bookmark. The last bookmark cannot be removed (the
    /// active source must stay bookmarked); removing the active one
    /// switches the active source to the first remaining bookmark.
    pub fn remove_source_bookmark(&mut self, id: u64) -> bool {
        self.normalize_bookmarks();
        if self.source_bookmarks.len() <= 1 {
            return false;
        }
        let Some(pos) = self.source_bookmarks.iter().position(|b| b.id == id) else {
            return false;
        };
        let removed = self.source_bookmarks.remove(pos);
        if same_folder(&removed.path, &self.source_dir) {
            self.source_dir = self.source_bookmarks[0].path.clone();
        }
        true
    }
    /// Every folder the 10-second watcher must check.
    pub fn source_bookmark_paths(&self) -> Vec<String> {
        self.source_bookmarks.iter().map(|b| b.path.clone()).collect()
    }
    /// One program = one shortcut button (v7, Bufflo request: buttons
    /// piled up per version, e.g. bufflozip v25 + v27 + v28). Buttons
    /// accumulated per version merge into one: the lowest number (and
    /// id) is kept so the button stays in place, while the zip path,
    /// name, extracted folder and run option come from the newest
    /// version (ties: most recently modified zip). Same-version
    /// copies ("v28" / "v28(1)") merge the same way.
    pub fn unify_shortcuts(&mut self) {
        let mut kept: Vec<Shortcut> = Vec::new();
        for sc in self.shortcuts.drain(..) {
            let program = zip_program(&sc.zip_path);
            if let Some(slot) = kept
                .iter_mut()
                .find(|k| zip_program(&k.zip_path) == program)
            {
                if sc.number < slot.number {
                    slot.number = sc.number;
                    slot.id = sc.id;
                }
                if newer_zip(&sc.zip_path, &slot.zip_path) {
                    slot.zip_path = sc.zip_path;
                    slot.name = sc.name;
                    slot.extracted_dir = sc.extracted_dir;
                    slot.option = sc.option;
                    slot.custom_command = sc.custom_command;
                }
            } else {
                kept.push(sc);
            }
        }
        // Old-style names ("bufflozip-v28") become the display name
        // ("bufflozip v28"); a name Bufflo typed himself is kept.
        for k in kept.iter_mut() {
            if k.name == shortcut_name(&k.zip_path) {
                k.name = shortcut_display_name(&k.zip_path);
            }
        }
        self.shortcuts = kept;
    }
    /// Record a file as seen by the watcher. No fixed cap: capping
    /// this at 500 made folders with more old files than that forget
    /// the oldest ones, which were then re-detected and re-logged on
    /// every scan, forever. Growth is bounded by prune_processed,
    /// which never drops a record for a file still in the folder.
    pub fn mark_processed(&mut self, entry: &Entry) {
        let rec = ProcessedFile {
            path: entry.path.clone(),
            identity: zip_identity(&entry.path),
            size: entry.size,
            modified: entry.modified,
        };
        if !self.processed.contains(&rec) {
            self.processed.push(rec);
        }
    }
    /// Bound the seen record without ever forgetting a file that is
    /// still sitting in a watched folder: records matching a current
    /// file are all kept, records for files that are gone keep only
    /// the newest 500 (so a re-downloaded copy is still recognised).
    /// Returns true when something was dropped.
    pub fn prune_processed(&mut self, current: &[Entry]) -> bool {
        use std::collections::HashSet;
        let keys: HashSet<(&str, u64, i64)> = current
            .iter()
            .map(|e| (e.path.as_str(), e.size, e.modified))
            .collect();
        let ids: HashSet<(String, u64)> = current
            .iter()
            .map(|e| (zip_identity(&e.path), e.size))
            .collect();
        let stale: Vec<usize> = self
            .processed
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                !keys.contains(&(r.path.as_str(), r.size, r.modified))
                    && !ids.contains(&(r.identity.clone(), r.size))
            })
            .map(|(i, _)| i)
            .collect();
        if stale.len() <= 500 {
            return false;
        }
        let drop: HashSet<usize> = stale[..stale.len() - 500].iter().copied().collect();
        let mut i = 0usize;
        self.processed.retain(|_| {
            let keep = !drop.contains(&i);
            i += 1;
            keep
        });
        true
    }
    /// First scan after the seen-record fix: if a large pile of files
    /// in the watched folders has no seen record (the old 500 cap
    /// forgot them), record them all as seen at once and return how
    /// many, so the caller logs one summary line instead of hundreds
    /// of detection lines. A handful of unrecorded files is treated
    /// as genuinely new arrivals and left for normal detection.
    /// Returns None when this already ran.
    pub fn first_scan_rebaseline(&mut self, current: &[Entry]) -> Option<usize> {
        if self.watch_seen_v2 {
            return None;
        }
        self.watch_seen_v2 = true;
        let forgotten: Vec<Entry> = current
            .iter()
            .filter(|e| is_smart_entry(e) && !self.already_processed(e))
            .cloned()
            .collect();
        if forgotten.len() <= 20 {
            return Some(0);
        }
        let n = forgotten.len();
        for e in &forgotten {
            self.mark_processed(e);
        }
        Some(n)
    }
    pub fn already_processed(&self, entry: &Entry) -> bool {
        let id = zip_identity(&entry.path);
        self.processed.iter().any(|r| {
            (r.path == entry.path && r.size == entry.size && r.modified == entry.modified)
                || (r.identity == id && r.size == entry.size)
        })
    }
    pub fn save_to(&self, path: &Path) -> R<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        // Write to a temp file first so a crash cannot truncate existing data.
        // Unique temp name: concurrent saves must not share one temp file
        // (that made settings intermittently fail or lose the last change).
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = path.with_extension(format!(
            "json.{}-{stamp}-{seq}.tmp",
            std::process::id()
        ));
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        // Validate it parses back before it can replace the real file.
        let _: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| e.to_string())?;
        fs::write(&tmp, text).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            e.to_string()
        })?;
        fs::rename(&tmp, path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            e.to_string()
        })
    }
    /// Add a shortcut for a zip, or fold it into the program's one
    /// existing button (v7). Numbers keep increasing and are never
    /// reused after deletion.
    ///
    /// - New program: a new numbered button ("created").
    /// - Newer version of a known program: the same button is updated
    ///   to the new zip and its name shows the new version
    ///   ("updated"); number, option and custom command are kept.
    /// - Same version (including a "(1)" copy): the button points at
    ///   the copy just opened ("same").
    /// - Older version: the button is NOT downgraded ("kept_newer");
    ///   the caller runs the opened zip itself and logs that the
    ///   button still points at the newer version.
    pub fn add_shortcut(&mut self, zip_path: &str) -> ShortcutAdd {
        let program = zip_program(zip_path);
        let opened_name = shortcut_display_name(zip_path);
        if let Some(s) = self
            .shortcuts
            .iter_mut()
            .find(|s| zip_program(&s.zip_path) == program)
        {
            let previous_name = s.name.clone();
            let cmp = compare_zip_versions(zip_path, &s.zip_path);
            let action = match cmp {
                std::cmp::Ordering::Less => "kept_newer",
                std::cmp::Ordering::Greater => {
                    let auto_name = s.name == shortcut_name(&s.zip_path)
                        || s.name == shortcut_display_name(&s.zip_path);
                    s.zip_path = zip_path.to_string();
                    if auto_name {
                        s.name = opened_name.clone();
                    }
                    s.extracted_dir = String::new();
                    "updated"
                }
                std::cmp::Ordering::Equal => {
                    if s.zip_path != zip_path {
                        let auto_name = s.name == shortcut_name(&s.zip_path)
                            || s.name == shortcut_display_name(&s.zip_path);
                        s.zip_path = zip_path.to_string();
                        if auto_name {
                            s.name = opened_name.clone();
                        }
                        s.extracted_dir = String::new();
                    }
                    "same"
                }
            };
            return ShortcutAdd {
                button_name: s.name.clone(),
                shortcut: s.clone(),
                action: action.to_string(),
                opened_name,
                previous_name,
            };
        }
        if self.next_number == 0 {
            self.next_number = 1;
        }
        let number = self.next_number;
        self.next_number += 1;
        let s = Shortcut {
            id: number,
            number,
            name: opened_name.clone(),
            zip_path: zip_path.to_string(),
            option: default_option(),
            custom_command: String::new(),
            extracted_dir: String::new(),
        };
        self.shortcuts.push(s.clone());
        ShortcutAdd {
            button_name: s.name.clone(),
            shortcut: s,
            action: "created".to_string(),
            opened_name,
            previous_name: String::new(),
        }
    }
}

/// Two spellings of the same folder: "~/bufflo/zip", the expanded
/// path, and a trailing slash all count as one bookmark.
pub fn same_folder(a: &str, b: &str) -> bool {
    let norm = |p: &str| {
        let expanded = expand_home(p.trim());
        let text = expanded.to_string_lossy().trim_end_matches('/').to_string();
        if text.is_empty() { "/".to_string() } else { text }
    };
    norm(a) == norm(b)
}

/// Default bookmark display name from the folder path:
/// "~/bufflo/zip" -> "bufflo/zip", "/home/z/다운로드" -> "다운로드".
pub fn bookmark_name(path: &str) -> String {
    let expanded = expand_home(path.trim());
    let parts: Vec<String> = expanded
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(os) => Some(os.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    match parts.len() {
        0 => path.trim().to_string(),
        1 => parts[0].clone(),
        n => {
            let last = &parts[n - 1];
            if ["zip", "src", "source", "downloads"].contains(&last.to_lowercase().as_str()) {
                format!("{}/{}", parts[n - 2], last)
            } else {
                last.clone()
            }
        }
    }
}

fn file_modified(path: &str) -> i64 {
    fs::metadata(expand_home(path))
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Strip a browser copy suffix: "v28(1)", "v28 (2)", "v28-copy",
/// "v28 copy" all mean the same file as "v28".
pub fn strip_copy_suffix(stem: &str) -> String {
    let mut s = stem.trim().to_string();
    loop {
        // v28: ASCII lowering keeps byte indices valid on the original.
        let lower = s.to_ascii_lowercase();
        let mut changed = false;
        if lower.ends_with(')') {
            if let Some(open) = lower.rfind('(') {
                let inside = &lower[open + 1..lower.len() - 1];
                if !inside.is_empty() && inside.chars().all(|c| c.is_ascii_digit()) {
                    s = s[..open].trim_end().to_string();
                    changed = true;
                }
            }
        }
        for suf in ["-copy", "_copy", " copy", "-복사본", " 복사본"] {
            if lower.ends_with(suf) {
                s = s[..s.len() - suf.len()].trim_end().to_string();
                changed = true;
            }
        }
        if !changed {
            return s;
        }
    }
}

/// Program+version identity of a zip: date stamp and copy suffix
/// removed, lowercased. "bufflozip-261220-v28(1).zip" and
/// "bufflozip-261219-v28.zip" are both "bufflozip-v28".
pub fn zip_identity(zip_path: &str) -> String {
    shortcut_name(zip_path).to_lowercase()
}

/// "buffloexplorer-261221-v5.zip" -> "buffloexplorer-v5" (date stamp dropped).
pub fn shortcut_name(zip_path: &str) -> String {
    let file = Path::new(zip_path)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let lower = file.to_ascii_lowercase(); // v28: byte-index safe
    let mut stem_ref = file.as_str();
    for suf in [".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst", ".tgz", ".tar",
                ".zip", ".deb", ".appimage"] {
        if lower.ends_with(suf) {
            stem_ref = &file[..file.len() - suf.len()];
            break;
        }
    }
    let stem_owned = strip_copy_suffix(stem_ref);
    let stem = stem_owned.as_str();
    let parts: Vec<&str> = stem.split('-').collect();
    let kept: Vec<&str> = parts
        .iter()
        .cloned()
        .filter(|p| !(p.len() == 6 && p.chars().all(|c| c.is_ascii_digit())))
        .collect();
    if kept.is_empty() {
        stem.to_string()
    } else {
        kept.join("-")
    }
}

/// Split "bufflozip-v28" into ("bufflozip", Some("v28")). Only a
/// trailing "-v<numbers>" segment counts as the version, so program
/// names with their own numbers stay intact.
fn split_version(name: &str) -> (&str, Option<&str>) {
    if let Some(idx) = name.rfind("-v") {
        let ver = &name[idx + 2..];
        if idx > 0
            && !ver.is_empty()
            && ver
                .split('.')
                .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        {
            return (&name[..idx], Some(&name[idx + 1..]));
        }
    }
    if let Some(idx) = name.rfind("-V") {
        let ver = &name[idx + 2..];
        if idx > 0
            && !ver.is_empty()
            && ver
                .split('.')
                .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        {
            return (&name[..idx], Some(&name[idx + 1..]));
        }
    }
    (name, None)
}

/// Program key of a zip, version excluded, lowercased: the shortcut
/// button identity since v7. "bufflozip-261220-v28.zip" and
/// "bufflozip-261219-v25.zip" are both "bufflozip";
/// "bufflosw-web-261221-v59.zip" is "bufflosw-web".
pub fn zip_program(zip_path: &str) -> String {
    split_version(&shortcut_name(zip_path)).0.to_lowercase()
}

/// Version numbers of a zip, e.g. [28] or [0, 28, 0]; None when the
/// file name carries no "-v<numbers>" segment.
pub fn zip_version(zip_path: &str) -> Option<Vec<u64>> {
    let name = shortcut_name(zip_path);
    split_version(&name).1.map(|v| {
        v[1..]
            .split('.')
            .map(|p| p.parse::<u64>().unwrap_or(0))
            .collect()
    })
}

/// Compare two zips of (usually) the same program by version number.
/// A versioned zip counts as newer than an unversioned one.
pub fn compare_zip_versions(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (zip_version(a), zip_version(b)) {
        (Some(x), Some(y)) => {
            for i in 0..x.len().max(y.len()) {
                let ord = x.get(i).copied().unwrap_or(0).cmp(&y.get(i).copied().unwrap_or(0));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            Ordering::Equal
        }
        (Some(_), None) => Ordering::Greater,
        (None, Some(_)) => Ordering::Less,
        (None, None) => Ordering::Equal,
    }
}

/// Is zip `a` the one a merged button should point at, over `b`?
/// Higher version wins; same version, the most recently modified
/// copy wins.
fn newer_zip(a: &str, b: &str) -> bool {
    match compare_zip_versions(a, b) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => file_modified(a) >= file_modified(b),
    }
}

/// Button display name: program + current version with a space,
/// "bufflozip-261220-v28.zip" -> "bufflozip v28". Unversioned zips
/// keep their plain name.
pub fn shortcut_display_name(zip_path: &str) -> String {
    let name = shortcut_name(zip_path);
    let (program, version) = split_version(&name);
    match version {
        Some(v) => format!("{program} {v}"),
        None => name,
    }
}

// ---------- file listing ----------
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub is_zip: bool,
    /// zip | tarball | deb | appimage | unknown (v8 Zip Smart kind)
    #[serde(default)]
    pub kind: String,
    pub size: u64,
    pub modified: i64,
    /// How many same-program same-version copies this row represents
    /// (1 = only itself). The list shows one row per version.
    #[serde(default = "default_one")]
    pub dup_count: u32,
    /// Names of the folded copies, for the tooltip.
    #[serde(default)]
    pub dup_names: Vec<String>,
    /// Watcher decision for a newly detected file: true only when
    /// Bufflo enabled auto-run for its kind or matched project rule.
    /// Default false = detect only, wait for the row's run button.
    #[serde(default)]
    pub auto_run: bool,
}
fn default_one() -> u32 { 1 }
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub path: String,
    pub icon: String,
}

pub fn places() -> Vec<Place> {
    let home = home_dir();
    let mut out = vec![Place {
        name: "Home".into(),
        path: home.to_string_lossy().into_owned(),
        icon: "🏠".into(),
    }];
    for (name, rel, icon) in [
        ("Downloads", "다운로드", "⬇️"),
        ("Downloads", "Downloads", "⬇️"),
        ("Documents", "문서", "📄"),
        ("Documents", "Documents", "📄"),
    ] {
        let p = home.join(rel);
        if p.is_dir() && !out.iter().any(|x| x.path == p.to_string_lossy()) {
            out.push(Place {
                name: name.into(),
                path: p.to_string_lossy().into_owned(),
                icon: icon.into(),
            });
        }
    }
    out.push(Place {
        name: "/".into(),
        path: "/".into(),
        icon: "💽".into(),
    });
    out
}

/// Create a folder (and parents) if it does not exist yet.
/// Returns the expanded path and whether it had to be created, so the UI
/// can tell the user instead of showing an empty screen (v2 fix: the
/// default source folder ~/bufflo/zip did not exist on Bufflo's PC and
/// the first listing failed with os error 2).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnsuredDir {
    pub path: String,
    pub created: bool,
}
pub fn ensure_dir(path: &str) -> R<EnsuredDir> {
    let dir = expand_home(path);
    let created = !dir.is_dir();
    if created {
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    Ok(EnsuredDir {
        path: dir.to_string_lossy().into_owned(),
        created,
    })
}

/// First candidate that is an existing directory (start-folder fallback:
/// last folder -> source folder -> Downloads -> Home).
pub fn first_existing_dir(candidates: &[&str]) -> Option<String> {
    candidates
        .iter()
        .map(|c| expand_home(c))
        .find(|p| p.is_dir())
        .map(|p| p.to_string_lossy().into_owned())
}

pub fn list_dir(path: &str, show_hidden: bool) -> R<Vec<Entry>> {
    let dir = expand_home(path);
    let rd = fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut out = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !show_hidden && name.starts_with('.') {
            continue;
        }
        let meta = e.metadata().ok();
        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        let modified = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        out.push(Entry {
            kind: if is_dir { "dir".into() } else { file_kind(&name).into() },
            is_zip: !is_dir && name.to_lowercase().ends_with(".zip"),
            size: meta
                .as_ref()
                .map(|m| if m.is_dir() { 0 } else { m.len() })
                .unwrap_or(0),
            path: e.path().to_string_lossy().into_owned(),
            name,
            is_dir,
            modified,
            dup_count: 1,
            dup_names: vec![],
            auto_run: false,
        });
    }
    let mut out = dedupe_entries(out);
    sort_entries(&mut out, "date", true);
    Ok(out)
}

/// Sort file entries for the list. Folders always stay on top; within
/// each group the chosen key applies. Default in the UI is date, newest
/// first, so the zip just received is at the top.
pub fn sort_entries(entries: &mut [Entry], key: &str, desc: bool) {
    entries.sort_by(|a, b| {
        let group = b.is_dir.cmp(&a.is_dir);
        if group != std::cmp::Ordering::Equal {
            return group;
        }
        let ord = match key {
            "size" => a.size.cmp(&b.size),
            "date" => a.modified.cmp(&b.modified),
            _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        };
        let ord = if desc { ord.reverse() } else { ord };
        ord.then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

/// Case-insensitive name filter for the search box. Empty query = all.
pub fn filter_entries<'a>(entries: &'a [Entry], query: &str) -> Vec<&'a Entry> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return entries.iter().collect();
    }
    entries
        .iter()
        .filter(|e| e.name.to_lowercase().contains(&q))
        .collect()
}

/// Fold same-program same-version zips into one row: the most recent
/// copy represents the version, the rest are counted in dup_count and
/// named in dup_names. Non-zip entries pass through untouched.
pub fn dedupe_entries(entries: Vec<Entry>) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for e in entries {
        if !e.is_zip {
            out.push(e);
            continue;
        }
        let id = zip_identity(&e.path);
        if let Some(slot) = out
            .iter_mut()
            .find(|x| x.is_zip && zip_identity(&x.path) == id)
        {
            slot.dup_count += 1;
            if e.modified > slot.modified
                || (e.modified == slot.modified && e.name.len() < slot.name.len())
            {
                slot.dup_names.push(slot.name.clone());
                let count = slot.dup_count;
                let names = std::mem::take(&mut slot.dup_names);
                *slot = e;
                slot.dup_count = count;
                slot.dup_names = names;
            } else {
                slot.dup_names.push(e.name.clone());
            }
        } else {
            out.push(e);
        }
    }
    out
}

// ---------- 10-second source-folder watch ----------
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchDecision {
    /// New zips whose size/mtime stayed stable across two checks:
    /// show at the top and build/run automatically.
    pub ready: Vec<Entry>,
    /// New zips seen for the first time (or still changing while
    /// downloading); checked again on the next 10-second tick.
    pub pending: Vec<ProcessedFile>,
}
/// Decide what the watcher does with the current source-folder listing.
/// Already-processed files (same path+size+mtime, or same version with
/// the same size, e.g. a "(1)" re-download) never run again. A file is
/// ready only when the previous tick saw the exact same size and mtime,
/// so a zip still downloading is not built half-written.
pub fn watch_decide(
    current: &[Entry],
    processed: &[ProcessedFile],
    pending: &[ProcessedFile],
) -> WatchDecision {
    let mut ready = Vec::new();
    let mut next_pending = Vec::new();
    for e in current.iter().filter(|e| is_smart_entry(e)) {
        let id = zip_identity(&e.path);
        let done = processed.iter().any(|r| {
            (r.path == e.path && r.size == e.size && r.modified == e.modified)
                || (r.identity == id && r.size == e.size)
        });
        if done {
            continue;
        }
        let stable = pending
            .iter()
            .any(|r| r.path == e.path && r.size == e.size && r.modified == e.modified);
        if stable {
            ready.push(e.clone());
        } else {
            next_pending.push(ProcessedFile {
                path: e.path.clone(),
                identity: id,
                size: e.size,
                modified: e.modified,
            });
        }
    }
    // The same program+version with the same size sitting in two
    // bookmark folders is one job, never two (v5 multi-folder watch).
    let mut seen_ready: Vec<(String, u64)> = Vec::new();
    ready.retain(|e| {
        let key = (zip_identity(&e.path), e.size);
        if seen_ready.contains(&key) {
            false
        } else {
            seen_ready.push(key);
            true
        }
    });
    // A pending copy of a version that is already ready elsewhere
    // must not become a second run on the next tick.
    next_pending.retain(|r| {
        !ready
            .iter()
            .any(|e| zip_identity(&e.path) == r.identity && e.size == r.size)
    });
    // Oldest first, so several new zips build in arrival order.
    ready.sort_by_key(|e| e.modified);
    WatchDecision { ready, pending: next_pending }
}

// ---------- zip extraction ----------
/// Folder a zip extracts to: <target>/<zip stem>. If it already exists and
/// `mode` is "number", append -2, -3, ... "overwrite" reuses it as-is.
pub fn extract_dest(zip_path: &str, target_dir: &str, mode: &str) -> PathBuf {
    let stem = Path::new(zip_path)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "extracted".into());
    let base = expand_home(target_dir).join(&stem);
    if mode != "number" || !base.exists() {
        return base;
    }
    for n in 2..1000 {
        let cand = expand_home(target_dir).join(format!("{stem}-{n}"));
        if !cand.exists() {
            return cand;
        }
    }
    base
}
pub fn dest_exists(zip_path: &str, target_dir: &str) -> bool {
    extract_dest(zip_path, target_dir, "overwrite").exists()
}

/// Zip-bomb guard, same cap as explorer-core extracts.
pub const MAX_EXTRACT_TOTAL: u64 = 50 * 1024 * 1024 * 1024;

/// Extract a zip into dest. Refuses absolute paths and `..` escapes,
/// symlinked intermediate folders, and totals over MAX_EXTRACT_TOTAL;
/// a failed entry leaves no partial file behind.
/// If the zip has a single top folder, that folder becomes the project root
/// (returned path), so commands run in the right place either way.
pub fn extract_zip(zip_path: &str, dest: &Path) -> R<String> {
    let file = fs::File::open(expand_home(zip_path)).map_err(|e| format!("{zip_path}: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("zip open failed: {e}"))?;
    // Pre-flight declared total vs cap.
    let mut declared: u64 = 0;
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if !entry.is_dir() {
            declared = declared.saturating_add(entry.size());
        }
    }
    if declared > MAX_EXTRACT_TOTAL {
        return err(format!(
            "압축 해제 크기가 상한(50GiB)을 넘어요: {declared} bytes"
        ));
    }
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let dest_canon = dest.canonicalize().map_err(|e| e.to_string())?;
    let mut top_folders: Vec<String> = Vec::new();
    let mut top_files = 0usize;
    let mut written_files = 0usize;
    let mut written_bytes: u64 = 0;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            return err(format!("unsafe path in zip: {}", entry.name()));
        };
        if rel.as_os_str().is_empty() {
            continue;
        }
        if let Some(first) = rel.components().next() {
            let first = first.as_os_str().to_string_lossy().into_owned();
            if rel.components().count() > 1 || entry.is_dir() {
                if !top_folders.contains(&first) {
                    top_folders.push(first);
                }
            } else {
                top_files += 1;
            }
        }
        // Walk/create parent levels, refusing symlinks, and verify the
        // canonical parent stays under the canonical destination.
        let mut cur = dest.to_path_buf();
        if let Some(parent_rel) = rel.parent() {
            for c in parent_rel.components() {
                let std::path::Component::Normal(part) = c else {
                    return err(format!("unsafe path in zip: {}", entry.name()));
                };
                cur.push(part);
                match fs::symlink_metadata(&cur) {
                    Ok(m) if m.file_type().is_symlink() => {
                        return err(format!(
                            "unsafe symlink in destination: {}",
                            cur.display()
                        ))
                    }
                    Ok(m) if !m.is_dir() => {
                        return err(format!("not a folder: {}", cur.display()))
                    }
                    Ok(_) => {}
                    Err(_) => fs::create_dir(&cur).map_err(|e| e.to_string())?,
                }
                if !cur
                    .canonicalize()
                    .map(|c| c.starts_with(&dest_canon))
                    .unwrap_or(false)
                {
                    return err(format!("unsafe path in zip: {}", entry.name()));
                }
            }
        }
        let out_path = dest.join(&rel);
        if entry.is_dir() {
            match fs::symlink_metadata(&out_path) {
                Ok(m) if m.file_type().is_symlink() => {
                    return err(format!(
                        "unsafe symlink in destination: {}",
                        out_path.display()
                    ))
                }
                Ok(_) => {}
                Err(_) => fs::create_dir(&out_path).map_err(|e| e.to_string())?,
            }
        } else {
            if fs::symlink_metadata(&out_path)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false)
            {
                return err(format!(
                    "unsafe symlink in destination: {}",
                    out_path.display()
                ));
            }
            // Stream to disk (a big entry must not load into RAM),
            // capped at the remaining budget; partial file removed
            // on any failure.
            let remaining = MAX_EXTRACT_TOTAL - written_bytes;
            let result = (|| -> R<u64> {
                let mut f = std::io::BufWriter::with_capacity(
                    1024 * 1024,
                    fs::File::create(&out_path).map_err(|e| e.to_string())?,
                );
                let mut limited = (&mut entry).take(remaining.saturating_add(1));
                let n = std::io::copy(&mut limited, &mut f).map_err(|e| e.to_string())?;
                f.flush().map_err(|e| e.to_string())?;
                if n > remaining {
                    return err("압축 해제 크기가 상한(50GiB)을 넘어요");
                }
                Ok(n)
            })();
            match result {
                Ok(n) => {
                    written_bytes += n;
                    written_files += 1;
                }
                Err(e) => {
                    let _ = fs::remove_file(&out_path);
                    return Err(e);
                }
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if let Some(mode) = entry.unix_mode() {
                    // Never restore setuid/setgid/sticky bits.
                    let _ =
                        fs::set_permissions(&out_path, fs::Permissions::from_mode(mode & 0o777));
                }
            }
        }
    }
    if written_files == 0 {
        return err("zip 안에 파일이 없어요 (빈 압축 파일)");
    }
    let root = if top_folders.len() == 1 && top_files == 0 {
        dest.join(&top_folders[0])
    } else {
        dest.to_path_buf()
    };
    Ok(root.to_string_lossy().into_owned())
}

// ---------- run options ----------
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunOption {
    pub id: String,
    pub label: String,
    pub command: String,
}
pub fn options() -> Vec<RunOption> {
    [
        ("once", "1회 실행 (풀고 바로 실행)", ""),
        (
            "release_run",
            "cargo build --release && ./build-release.sh --run-only",
            "cargo build --release && ./build-release.sh --run-only",
        ),
        (
            "appimage_install",
            "AppImage 만들기 + install",
            "./build-appimage.sh --install-deps --install",
        ),
        ("cargo_run", "cargo run", "cargo run"),
        (
            "cargo_release",
            "cargo build --release",
            "cargo build --release",
        ),
        ("custom", "직접 입력 명령", ""),
    ]
    .iter()
    .map(|(id, label, cmd)| RunOption {
        id: id.to_string(),
        label: label.to_string(),
        command: cmd.to_string(),
    })
    .collect()
}

/// Folder commands should run in: src-tauri with Cargo.toml first, then the
/// root, then the first child folder that has Cargo.toml.
pub fn find_cargo_dir(root: &Path) -> PathBuf {
    let src_tauri = root.join("src-tauri");
    if src_tauri.join("Cargo.toml").is_file() {
        return src_tauri;
    }
    if root.join("Cargo.toml").is_file() {
        return root.to_path_buf();
    }
    if let Ok(rd) = fs::read_dir(root) {
        let mut children: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        children.sort();
        for child in &children {
            if child.join("src-tauri/Cargo.toml").is_file() {
                return child.join("src-tauri");
            }
        }
        for child in &children {
            if child.join("Cargo.toml").is_file() {
                return child.clone();
            }
        }
    }
    root.to_path_buf()
}
/// Project root for scripts like build-appimage.sh (parent of src-tauri).
pub fn project_root(cargo_dir: &Path) -> PathBuf {
    if cargo_dir
        .file_name()
        .map(|n| n == "src-tauri")
        .unwrap_or(false)
    {
        cargo_dir
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| cargo_dir.to_path_buf())
    } else {
        cargo_dir.to_path_buf()
    }
}

/// Binary name for a Cargo project: `default-run`, else the `[[bin]]`
/// matching the package name, else the first `[[bin]]`, else the package
/// name. This is what stops a shared cargo target folder from running
/// some other program's binary (v2 ran bufflosonic for bufflozip).
pub fn binary_name(cargo_dir: &Path) -> Option<String> {
    let text = fs::read_to_string(cargo_dir.join("Cargo.toml")).ok()?;
    let mut section = String::new();
    let mut package_name: Option<String> = None;
    let mut default_run: Option<String> = None;
    let mut bins: Vec<String> = Vec::new();
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.starts_with('[') {
            section = line.trim_matches(|c| c == '[' || c == ']').trim().to_string();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let value = value.trim().trim_matches('"').trim_matches('\'').to_string();
        match (section.as_str(), key.trim()) {
            ("package", "name") => package_name = Some(value),
            ("package", "default-run") => default_run = Some(value),
            ("bin", "name") => bins.push(value),
            _ => {}
        }
    }
    let valid = |n: &String| {
        !n.is_empty()
            && n.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    if let Some(n) = default_run.filter(valid) {
        return Some(n);
    }
    if let Some(pkg) = &package_name {
        if bins.iter().any(|b| b == pkg) {
            return Some(pkg.clone());
        }
    }
    if let Some(n) = bins.into_iter().find(valid) {
        return Some(n);
    }
    package_name.filter(valid)
}

fn build_release_template(bin_name: &str) -> String {
    format!(
        r#"#!/usr/bin/env bash
# Created by BuffloBuildTest because this project had no build-release.sh.
# --run-only: run the already-built release binary.
# The binary name is fixed to this project ({bin_name}); a shared cargo
# target folder must never run another program's binary.
set -euo pipefail
cd "$(dirname "$0")"
BIN_NAME="${{BUFFLO_BIN_NAME:-{bin_name}}}"
if [ "${{1:-}}" = "--run-only" ]; then
  TARGET_DIR=$(cargo metadata --format-version 1 --no-deps 2>/dev/null | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p' || true)
  BIN=""
  for cand in "target/release/$BIN_NAME" "${{TARGET_DIR:-/nonexistent}}/release/$BIN_NAME"; do
    if [ -x "$cand" ]; then BIN="$cand"; break; fi
  done
  if [ -z "$BIN" ]; then
    echo "release binary '$BIN_NAME' not found (looked in target/release and ${{TARGET_DIR:-?}}/release); run cargo build --release first"
    exit 1
  fi
  echo "running $BIN (expected binary: $BIN_NAME)"
  exec "$BIN"
fi
cargo build --release
"#
    )
}
const BUILD_APPIMAGE_TEMPLATE: &str = r#"#!/usr/bin/env bash
# Created by BuffloBuildTest because this project had no build-appimage.sh.
set -euo pipefail
cd "$(dirname "$0")"
if [ "${1:-}" = "--install-deps" ] || [ "${2:-}" = "--install-deps" ]; then
  if command -v apt-get >/dev/null; then
    sudo apt-get update && sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev build-essential curl wget file libxdo-dev libssl-dev
  elif command -v pacman >/dev/null; then
    sudo pacman -S --needed webkit2gtk-4.1 gtk3 libayatana-appindicator librsvg base-devel curl wget file xdotool openssl
  fi
fi
command -v cargo-tauri >/dev/null || cargo install tauri-cli --version "^2" --locked
cd src-tauri
cargo tauri build --bundles appimage
echo "AppImage is under target/release/bundle/appimage/"
"#;

/// Create a script template only when missing; never overwrite the
/// project's own script. Exception: a build-release.sh that BuffloBuildTest
/// itself generated earlier (it carries our marker and picked the first
/// executable in a possibly shared target folder) is upgraded in place to
/// the exact-binary-name version.
pub fn ensure_template(dir: &Path, name: &str, bin_name: Option<&str>) -> R<bool> {
    let path = dir.join(name);
    if path.exists() {
        if name == "build-release.sh" {
            if let Ok(old) = fs::read_to_string(&path) {
                let ours = old.contains("Created by BuffloBuildTest");
                let fixed = bin_name
                    .map(|b| old.contains(&format!("BIN_NAME=\"${{BUFFLO_BIN_NAME:-{b}}}\"")))
                    .unwrap_or(false);
                if ours && !fixed {
                    let body = build_release_template(bin_name.unwrap_or(""));
                    fs::write(&path, body).map_err(|e| e.to_string())?;
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o755));
                    }
                    return Ok(true);
                }
            }
        }
        return Ok(false);
    }
    let body_owned;
    let body = match name {
        "build-release.sh" => {
            body_owned = build_release_template(bin_name.unwrap_or(""));
            body_owned.as_str()
        }
        "build-appimage.sh" => BUILD_APPIMAGE_TEMPLATE,
        _ => return err(format!("unknown template {name}")),
    };
    fs::write(&path, body).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o755));
    }
    Ok(true)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunPlan {
    pub cwd: String,
    /// Foreground part (build). The job queue waits for this only.
    pub command: String,
    /// Launch part (the GUI app itself). v6: started detached after the
    /// build succeeds, so a running app never blocks the queue, the
    /// watcher, or the UI. Empty when there is nothing to launch.
    pub launch_command: String,
    pub notes: Vec<String>,
}
/// Turn an option id into a concrete (cwd, shell command) for an extracted root.
pub fn plan_run(root: &str, option: &str, custom_command: &str) -> R<RunPlan> {
    let root_path = expand_home(root);
    if !root_path.is_dir() {
        return err(format!("extracted folder not found: {root}"));
    }
    let cargo_dir = find_cargo_dir(&root_path);
    let proj = project_root(&cargo_dir);
    let bin_name = binary_name(&cargo_dir);
    let mut notes = Vec::new();
    let (cwd, command, launch_command) = match option {
        "once" => {
            if cargo_dir.join("Cargo.toml").is_file() {
                // Build in the foreground, launch detached: `cargo run`
                // in the foreground waited until the GUI app closed, so
                // one auto-run blocked everything after it (v6 fix).
                let (build, launch) = match &bin_name {
                    Some(b) => (
                        format!("cargo build --bin {b}"),
                        format!("cargo run --bin {b}"),
                    ),
                    None => ("cargo build".to_string(), "cargo run".to_string()),
                };
                (cargo_dir.clone(), build, launch)
            } else if proj.join("build-release.sh").is_file() {
                (proj.clone(), String::new(), "./build-release.sh --run-only".to_string())
            } else if proj.join("run.sh").is_file() {
                (proj.clone(), String::new(), "./run.sh".to_string())
            } else {
                (proj.clone(), "ls -la".to_string(), String::new())
            }
        }
        "release_run" => {
            if ensure_template(&cargo_dir, "build-release.sh", bin_name.as_deref())? {
                notes.push(
                    "build-release.sh 템플릿을 만들거나 실행 파일 이름 기준으로 고쳤습니다."
                        .into(),
                );
            }
            match &bin_name {
                Some(b) => notes.push(format!(
                    "실행 파일: {b} (공유 cargo target에서도 이 이름만 실행합니다)"
                )),
                None => notes.push(
                    "Cargo.toml에서 실행 파일 이름을 정하지 못했습니다. build-release.sh가 고르는 파일을 로그에서 확인하세요."
                        .into(),
                ),
            }
            let launch = match &bin_name {
                Some(b) => format!("BUFFLO_BIN_NAME='{b}' ./build-release.sh --run-only"),
                None => "./build-release.sh --run-only".into(),
            };
            (cargo_dir.clone(), "cargo build --release".into(), launch)
        }
        "appimage_install" => {
            if ensure_template(&proj, "build-appimage.sh", bin_name.as_deref())? {
                notes.push("build-appimage.sh가 없어 템플릿을 만들었습니다.".into());
            }
            (
                proj.clone(),
                "./build-appimage.sh --install-deps --install".into(),
                String::new(),
            )
        }
        "cargo_run" => {
            let (build, launch) = match &bin_name {
                Some(b) => (
                    format!("cargo build --bin {b}"),
                    format!("cargo run --bin {b}"),
                ),
                None => ("cargo build".into(), "cargo run".into()),
            };
            (cargo_dir.clone(), build, launch)
        }
        "cargo_release" => (cargo_dir.clone(), "cargo build --release".into(), String::new()),
        "custom" => {
            let cmd = custom_command.trim();
            if cmd.is_empty() {
                return err("직접 입력 명령이 비어 있습니다.");
            }
            (cargo_dir.clone(), cmd.to_string(), String::new())
        }
        other => return err(format!("unknown option {other}")),
    };
    Ok(RunPlan {
        cwd: cwd.to_string_lossy().into_owned(),
        command,
        launch_command,
        notes,
    })
}

/// Plan for several zips at once: extract each, then build each in order.
/// The caller runs them sequentially and keeps going after a failure.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiStep {
    pub zip_path: String,
    pub name: String,
    pub dest: String,
}
pub fn plan_multi(zips: &[String], target_dir: &str, mode: &str) -> Vec<MultiStep> {
    zips.iter()
        .map(|z| MultiStep {
            zip_path: z.clone(),
            name: shortcut_name(z),
            dest: extract_dest(z, target_dir, mode)
                .to_string_lossy()
                .into_owned(),
        })
        .collect()
}

// ---------- child process environment (BuffloALL v8, same fix as BuffloBuildTest v10) ----------
// BuffloALL itself usually runs as an AppImage. Its environment
// (APPDIR, LD_LIBRARY_PATH=/tmp/.mount_..., WEBKIT_EXEC_PATH pointing
// into the mount, ...) must not leak into the programs it builds and
// launches: a child Tauri app then looks for WebKitNetworkProcess
// under "././/lib/x86_64-linux-gnu/webkit2gtk-4.1/" and dies at start
// ("Unable to spawn a new child process ... exit -1"), even though
// the build succeeded. Every child BuffloALL spawns (BuildTest build/launch/
// PTY terminal/tar, GGUF llama-server, MP3 playback, curl,
// xdg-open, system tools) goes through the cleaning below.
// Memory limits are separate: GGUF and MP3 children get the
// cleaned environment but no memory cap (v7 rule).

/// AppImage / bundled-runtime variables removed from children outright.
pub const CHILD_ENV_REMOVE: &[&str] = &[
    "APPDIR",
    "APPIMAGE",
    "ARGV0",
    "OWD",
    "LD_PRELOAD",
    "WEBKIT_EXEC_PATH",
    "GTK_PATH",
    "GTK_EXE_PREFIX",
    "GDK_PIXBUF_MODULEDIR",
    "GDK_PIXBUF_MODULE_FILE",
    "GIO_MODULE_DIR",
    "GSETTINGS_SCHEMA_DIR",
    "GST_PLUGIN_PATH",
    "GST_PLUGIN_SYSTEM_PATH",
];

/// Colon-list variables where only the AppImage mount entries
/// (`/tmp/.mount_*`) are dropped; the rest is kept as-is.
pub const CHILD_ENV_FILTER_LISTS: &[&str] = &["LD_LIBRARY_PATH", "PATH", "XDG_DATA_DIRS"];

fn is_appimage_mount_entry(entry: &str) -> bool {
    entry.starts_with("/tmp/.mount_")
}

/// Pure cleaning step, unit-tested: drop the AppImage variables,
/// strip `/tmp/.mount_*` entries from the colon lists, keep every
/// other variable untouched. A list left empty is dropped, except
/// PATH which falls back to the system default so shells still work.
pub fn clean_child_env<I>(vars: I) -> Vec<(String, String)>
where
    I: IntoIterator<Item = (String, String)>,
{
    let mut out = Vec::new();
    for (key, value) in vars {
        if CHILD_ENV_REMOVE.contains(&key.as_str()) {
            continue;
        }
        if CHILD_ENV_FILTER_LISTS.contains(&key.as_str()) {
            let kept: Vec<&str> = value
                .split(':')
                .filter(|e| !e.is_empty() && !is_appimage_mount_entry(e))
                .collect();
            if kept.is_empty() {
                if key == "PATH" {
                    out.push((key, "/usr/local/bin:/usr/bin:/bin".to_string()));
                }
                continue;
            }
            out.push((key, kept.join(":")));
            continue;
        }
        out.push((key, value));
    }
    out
}

/// Folder that actually contains the system WebKitNetworkProcess,
/// if one exists. Never invents a path: returns None when no
/// candidate directory holds the executable, so the child falls
/// back to WebKit's own default lookup.
pub fn find_webkit_exec_path() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = [
        "/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1",
        "/usr/lib/aarch64-linux-gnu/webkit2gtk-4.1",
        "/usr/lib/arm-linux-gnueabihf/webkit2gtk-4.1",
        "/usr/lib64/webkit2gtk-4.1",
        "/usr/lib/webkit2gtk-4.1",
        "/usr/libexec/webkit2gtk-4.1",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();
    // Any other multiarch folder under /usr/lib.
    if let Ok(entries) = fs::read_dir("/usr/lib") {
        for entry in entries.flatten() {
            candidates.push(entry.path().join("webkit2gtk-4.1"));
        }
    }
    candidates
        .into_iter()
        .find(|dir| dir.join("WebKitNetworkProcess").is_file())
}

/// Cleaned environment for a child, including a system
/// WEBKIT_EXEC_PATH when one really exists on this machine.
pub fn child_env() -> Vec<(String, String)> {
    let vars = std::env::vars_os().map(|(k, v)| {
        (
            k.to_string_lossy().into_owned(),
            v.to_string_lossy().into_owned(),
        )
    });
    let mut env = clean_child_env(vars);
    if let Some(dir) = find_webkit_exec_path() {
        env.push((
            "WEBKIT_EXEC_PATH".to_string(),
            dir.to_string_lossy().into_owned(),
        ));
    }
    env
}

/// Apply the cleaned environment to a child command. The parent
/// environment is replaced, not merged, so nothing AppImage-shaped
/// can slip through.
pub fn apply_child_env(cmd: &mut std::process::Command) {
    cmd.env_clear();
    for (key, value) in child_env() {
        cmd.env(key, value);
    }
}

/// Run a shell command to completion, collecting output (used by tests and
/// short checks; the app itself streams through its own runner).
pub fn run_collect(cwd: &str, command: &str) -> R<(i32, String)> {
    let mut cmd = std::process::Command::new("bash");
    apply_child_env(&mut cmd);
    let out = cmd
        .arg("-lc")
        .arg(command)
        .current_dir(expand_home(cwd))
        .output()
        .map_err(|e| e.to_string())?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    Ok((out.status.code().unwrap_or(-1), text))
}

/// Start a shell command detached (its own session on unix) and return
/// immediately. Used for launching the built GUI app: the caller never
/// waits for the app to close, so the next build/run can proceed while
/// the app stays open. The returned child is still tracked by the app
/// so the Stop button can kill the whole process group.
/// 자식 프로세스 메모리 상한(MB)을 systemd-run 사용자 스코프의
/// MemoryMax(cgroup)로 건다. 0이면 상한 없음.
/// systemd-run이 없으면 상한 없이 실행하지 않고 이유를 돌려준다
/// (상한이 걸린 척하지 않기 위해서).
pub fn spawn_detached(cwd: &str, command: &str) -> R<std::process::Child> {
    spawn_detached_limit(cwd, command, 0)
}

pub fn spawn_detached_limit(
    cwd: &str,
    command: &str,
    limit_mb: u64,
) -> R<std::process::Child> {
    let mut cmd = if limit_mb > 0 {
        let mut check = std::process::Command::new("systemd-run");
        apply_child_env(&mut check);
        if check
            .args(["--user", "--version"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|st| !st.success())
            .unwrap_or(true)
        {
            return err(format!(
                "메모리 상한 {limit_mb}MB를 걸 수 없습니다: systemd-run --user를 쓸 수 없습니다. 상한 설정을 0(제한 없음)으로 바꾸거나 systemd 사용자 세션을 확인하세요."));
        }
        let mut c = std::process::Command::new("systemd-run");
        c.args(["--user", "--scope", "-q",
                "-p", &format!("MemoryMax={}M", limit_mb),
                "-p", "MemorySwapMax=0",
                "--", "bash", "-lc"])
            .arg(command);
        c
    } else {
        let mut c = std::process::Command::new("bash");
        c.arg("-lc").arg(command);
        c
    };
    apply_child_env(&mut cmd);
    cmd
        .current_dir(expand_home(cwd))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
    }
    cmd.spawn().map_err(|e| format!("launch failed: {e}"))
}

// ---------- PTY terminal (real shell, unix) ----------
#[cfg(unix)]
pub mod pty {
    use super::*;
    use std::os::unix::io::RawFd;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    pub struct Pty {
        master: RawFd,
        child: libc::pid_t,
        pub alive: Arc<AtomicBool>,
    }
    impl Pty {
        pub fn spawn<F>(cwd: &str, cols: u16, rows: u16, on_data: F) -> R<Pty>
        where
            F: Fn(Vec<u8>) + Send + 'static,
        {
            let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".into());
            let cwd = expand_home(cwd);
            // Cleaned child environment, prepared before fork so the
            // child only calls unsetenv/putenv (v8: no AppImage
            // mount variables in the terminal shell either).
            let unset_names: Vec<std::ffi::CString> = CHILD_ENV_REMOVE
                .iter()
                .chain(CHILD_ENV_FILTER_LISTS.iter())
                .filter_map(|name| std::ffi::CString::new(*name).ok())
                .collect();
            let mut env_strings: Vec<std::ffi::CString> = child_env()
                .into_iter()
                .filter_map(|(k, v)| std::ffi::CString::new(format!("{k}={v}")).ok())
                .collect();
            env_strings.push(
                std::ffi::CString::new("TERM=xterm-256color").unwrap(),
            );
            let (mut master, mut slave) = (0 as RawFd, 0 as RawFd);
            let mut ws = libc::winsize {
                ws_col: cols.max(10),
                ws_row: rows.max(3),
                ws_xpixel: 0,
                ws_ypixel: 0,
            };
            let rc = unsafe {
                libc::openpty(
                    &mut master,
                    &mut slave,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    &mut ws,
                )
            };
            if rc != 0 {
                return err("openpty failed");
            }
            let pid = unsafe { libc::fork() };
            if pid < 0 {
                return err("fork failed");
            }
            if pid == 0 {
                unsafe {
                    libc::setsid();
                    libc::ioctl(slave, libc::TIOCSCTTY, 0);
                    libc::dup2(slave, 0);
                    libc::dup2(slave, 1);
                    libc::dup2(slave, 2);
                    if slave > 2 {
                        libc::close(slave);
                    }
                    libc::close(master);
                    let c_cwd = std::ffi::CString::new(cwd.to_string_lossy().as_bytes()).unwrap();
                    libc::chdir(c_cwd.as_ptr());
                    let c_shell = std::ffi::CString::new(shell.clone()).unwrap();
                    let argv0 =
                        std::ffi::CString::new(shell.rsplit('/').next().unwrap_or("sh")).unwrap();
                    for name in &unset_names {
                        libc::unsetenv(name.as_ptr());
                    }
                    for entry in env_strings {
                        libc::putenv(entry.into_raw());
                    }
                    let args = [argv0.as_ptr(), std::ptr::null()];
                    libc::execvp(c_shell.as_ptr(), args.as_ptr());
                    libc::_exit(127);
                }
            }
            unsafe {
                libc::close(slave);
            }
            let alive = Arc::new(AtomicBool::new(true));
            let alive2 = alive.clone();
            std::thread::spawn(move || {
                let mut buf = [0u8; 8192];
                loop {
                    let n = unsafe { libc::read(master, buf.as_mut_ptr() as *mut _, buf.len()) };
                    if n <= 0 {
                        break;
                    }
                    on_data(buf[..n as usize].to_vec());
                }
                alive2.store(false, Ordering::SeqCst);
            });
            Ok(Pty {
                master,
                child: pid,
                alive,
            })
        }
        pub fn write(&self, data: &[u8]) -> R<()> {
            let mut off = 0;
            while off < data.len() {
                let n = unsafe {
                    libc::write(
                        self.master,
                        data[off..].as_ptr() as *const _,
                        data.len() - off,
                    )
                };
                if n <= 0 {
                    return err("terminal write failed (shell exited?)");
                }
                off += n as usize;
            }
            Ok(())
        }
        pub fn resize(&self, cols: u16, rows: u16) {
            let ws = libc::winsize {
                ws_col: cols.max(10),
                ws_row: rows.max(3),
                ws_xpixel: 0,
                ws_ypixel: 0,
            };
            unsafe {
                libc::ioctl(self.master, libc::TIOCSWINSZ, &ws);
            }
        }
        pub fn kill(&mut self) {
            // v28: group kill + real reap, idempotent (see explorer-core).
            if self.child > 0 {
                unsafe {
                    libc::kill(-self.child, libc::SIGHUP);
                    libc::kill(self.child, libc::SIGHUP);
                    let mut status = 0;
                    let mut reaped = false;
                    for _ in 0..50 {
                        let r = libc::waitpid(self.child, &mut status, libc::WNOHANG);
                        if r == self.child || r < 0 { reaped = true; break; }
                        std::thread::sleep(std::time::Duration::from_millis(20));
                    }
                    if !reaped {
                        libc::kill(-self.child, libc::SIGKILL);
                        libc::kill(self.child, libc::SIGKILL);
                        libc::waitpid(self.child, &mut status, 0);
                    }
                }
                self.child = -1;
            }
            if self.master >= 0 {
                unsafe { libc::close(self.master) };
                self.master = -1;
            }
            self.alive.store(false, Ordering::SeqCst);
        }
    }
    impl Drop for Pty {
        fn drop(&mut self) {
            // v28: always reap + close, even after natural shell exit.
            self.kill();
        }
    }
}

// ---------- Zip Smart: kind detection, project rules, deploy (v8) ----------

/// Downloaded-file kind from its name. No typing: the watcher and the
/// file list classify every arrival by this.
pub fn file_kind(name: &str) -> &'static str {
    let n = name.to_lowercase();
    if n.ends_with(".zip") {
        "zip"
    } else if n.ends_with(".tar.gz") || n.ends_with(".tgz") || n.ends_with(".tar.xz")
        || n.ends_with(".tar.bz2") || n.ends_with(".tar.zst") || n.ends_with(".tar")
    {
        "tarball"
    } else if n.ends_with(".deb") {
        "deb"
    } else if n.ends_with(".appimage") {
        "appimage"
    } else {
        "unknown"
    }
}

pub fn is_smart_entry(e: &Entry) -> bool {
    !e.is_dir && matches!(file_kind(&e.name), "zip" | "tarball" | "deb" | "appimage")
}

/// Simple glob: * = any run, ? = one char, case-insensitive.
/// A pattern without wildcards matches as a substring, so registering
/// just "buffsw" catches every buffsw file.
/// Iterative two-pointer match with star backtracking: the old
/// recursive version was exponential on patterns like "*a*a*a*b"
/// against long names (and could overflow the stack).
pub fn glob_match(pattern: &str, name: &str) -> bool {
    let pat = pattern.trim().to_lowercase();
    let name = name.to_lowercase();
    if pat.is_empty() {
        return false;
    }
    if !pat.contains('*') && !pat.contains('?') {
        return name.contains(&pat);
    }
    let p: Vec<char> = pat.chars().collect();
    let n: Vec<char> = name.chars().collect();
    let (mut pi, mut ni) = (0usize, 0usize);
    // Last '*' seen and how much of `n` it had consumed when seen.
    let (mut star, mut star_ni): (Option<usize>, usize) = (None, 0);
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            star_ni = ni;
            pi += 1;
        } else if let Some(sp) = star {
            // Let the last star swallow one more char and retry.
            pi = sp + 1;
            star_ni += 1;
            ni = star_ni;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

pub fn match_project_rule<'a>(rules: &'a [ProjectRule], file_name: &str) -> Option<&'a ProjectRule> {
    rules.iter().find(|r| glob_match(&r.pattern, file_name))
}

/// v9 rule: detection never implies execution. A newly detected file
/// auto-runs ONLY when Bufflo explicitly enabled auto-run for its
/// kind in Settings, or for the project rule it matches. Everything
/// else waits for the per-file run button.
pub fn should_auto_run(settings: &Settings, file_name: &str) -> bool {
    let kind = file_kind(file_name);
    if settings.auto_run_kinds.iter().any(|k| k == kind) {
        return true;
    }
    match_project_rule(&settings.project_rules, file_name)
        .map(|r| r.auto_run)
        .unwrap_or(false)
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartPrepared {
    /// zip | tarball | deb | appimage | rust | web | install | unknown
    pub kind: String,
    /// auto | build | deploy | install | custom (rule action applied)
    pub action: String,
    pub root: String,
    pub cwd: String,
    pub command: String,
    pub launch_command: String,
    /// deb install etc.: the UI must confirm before running.
    pub needs_confirm: bool,
    /// Matched project-rule pattern, "" when none.
    pub rule_pattern: String,
    pub notes: Vec<String>,
}

/// Find deploy.sh at the root or one folder below it (web service
/// source). Returns the folder deploy.sh should run in.
pub fn find_deploy_dir(root: &Path) -> Option<PathBuf> {
    if root.join("deploy.sh").is_file() {
        return Some(root.to_path_buf());
    }
    let mut children: Vec<PathBuf> = fs::read_dir(root)
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect())
        .unwrap_or_default();
    children.sort();
    children
        .into_iter()
        .find(|c| c.join("deploy.sh").is_file())
}

fn find_install_script(root: &Path) -> Option<PathBuf> {
    for name in ["install-appimage.sh", "install.sh", "run.sh"] {
        if root.join(name).is_file() {
            return Some(root.to_path_buf());
        }
    }
    let mut children: Vec<PathBuf> = fs::read_dir(root)
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect())
        .unwrap_or_default();
    children.sort();
    children.into_iter().find(|c| {
        ["install-appimage.sh", "install.sh", "run.sh"]
            .iter()
            .any(|n| c.join(n).is_file())
    })
}

fn find_appimage(root: &Path) -> Option<PathBuf> {
    fn walk(dir: &Path, depth: usize) -> Option<PathBuf> {
        if depth > 2 {
            return None;
        }
        let mut entries: Vec<PathBuf> = fs::read_dir(dir)
            .map(|rd| rd.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        entries.sort();
        for p in &entries {
            if p.is_file()
                && p.file_name()
                    .map(|n| n.to_string_lossy().to_lowercase().ends_with(".appimage"))
                    .unwrap_or(false)
            {
                return Some(p.clone());
            }
        }
        entries
            .iter()
            .filter(|p| p.is_dir())
            .find_map(|p| walk(p, depth + 1))
    }
    walk(root, 0)
}

/// Inspect an extracted folder (or a source folder as-is) and decide
/// how to handle it. deploy.sh (web service) wins over Cargo, then
/// Rust build/run, then install script / AppImage.
pub fn inspect_root(root: &Path) -> SmartPrepared {
    let root_s = root.to_string_lossy().into_owned();
    if let Some(dir) = find_deploy_dir(root) {
        return SmartPrepared {
            kind: "web".into(),
            action: "deploy".into(),
            root: root_s,
            cwd: dir.to_string_lossy().into_owned(),
            // Beta first, always. Main deploy is a separate click.
            command: "./deploy.sh beta".into(),
            launch_command: String::new(),
            needs_confirm: false,
            rule_pattern: String::new(),
            notes: vec![
                "웹서비스 소스(deploy.sh)예요. 규칙대로 베타부터 배포해요: ./deploy.sh beta".into(),
                "베타 확인 후 메인 배포는 로그 아래 [메인 배포] 버튼으로 해요: ./deploy.sh".into(),
            ],
        };
    }
    let cargo_dir = find_cargo_dir(root);
    if cargo_dir.join("Cargo.toml").is_file() {
        if let Ok(plan) = plan_run(&root_s, "once", "") {
            return SmartPrepared {
                kind: "rust".into(),
                action: "build".into(),
                root: root_s,
                cwd: plan.cwd,
                command: plan.command,
                launch_command: plan.launch_command,
                needs_confirm: false,
                rule_pattern: String::new(),
                notes: plan.notes,
            };
        }
    }
    if let Some(dir) = find_install_script(root) {
        let script = ["install-appimage.sh", "install.sh", "run.sh"]
            .iter()
            .find(|n| dir.join(n).is_file())
            .unwrap();
        let launch = if *script == "run.sh" {
            format!("./{script}")
        } else {
            String::new()
        };
        return SmartPrepared {
            kind: "install".into(),
            action: "install".into(),
            root: root_s,
            cwd: dir.to_string_lossy().into_owned(),
            command: if launch.is_empty() {
                format!("bash ./{script}")
            } else {
                String::new()
            },
            launch_command: launch,
            needs_confirm: false,
            rule_pattern: String::new(),
            notes: vec![format!("설치 스크립트 {script} 를 실행해요.")],
        };
    }
    if let Some(app) = find_appimage(root) {
        return SmartPrepared {
            kind: "appimage".into(),
            action: "install".into(),
            root: root_s,
            cwd: app
                .parent()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            command: format!("chmod +x {}", shell_quote(&app.to_string_lossy())),
            launch_command: shell_quote(&app.to_string_lossy()),
            needs_confirm: false,
            rule_pattern: String::new(),
            notes: vec!["AppImage 실행 권한을 주고 실행해요.".into()],
        };
    }
    SmartPrepared {
        kind: "unknown".into(),
        action: "auto".into(),
        root: root_s.clone(),
        cwd: root_s,
        command: "ls -la".into(),
        launch_command: String::new(),
        needs_confirm: false,
        rule_pattern: String::new(),
        notes: vec![
            "deploy.sh도 Cargo.toml도 설치 스크립트도 못 찾았어요. 폴더 목록만 보여줘요.".into(),
        ],
    }
}

/// Extract a zip/tarball into the target folder; returns project root.
pub fn extract_archive(path: &str, target_dir: &str, mode: &str) -> R<String> {
    let kind = file_kind(Path::new(path).file_name().unwrap_or_default().to_string_lossy().as_ref());
    let dest = extract_dest(path, target_dir, mode);
    match kind {
        "zip" => extract_zip(path, &dest),
        "tarball" => {
            fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
            // Validate the listing first: absolute/`..` entries and
            // link entries can escape dest when tar follows them.
            let mut list_cmd = std::process::Command::new("tar");
            apply_child_env(&mut list_cmd);
            let listing = list_cmd
                .arg("-tvf")
                .arg(expand_home(path))
                .output()
                .map_err(|e| format!("tar 실행 실패: {e}"))?;
            if !listing.status.success() {
                return err(format!(
                    "tar 목록 읽기 실패: {}",
                    String::from_utf8_lossy(&listing.stderr).trim()
                ));
            }
            for line in String::from_utf8_lossy(&listing.stdout).lines() {
                let kind = line.chars().next().unwrap_or(' ');
                if kind == 'l' || kind == 'h' {
                    return err(format!("tar 안의 링크 항목은 풀지 않아요: {line}"));
                }
                if !matches!(kind, '-' | 'd') {
                    // device/fifo/socket entries
                    return err(format!("tar 안의 특수 파일은 풀지 않아요: {line}"));
                }
                // Entry name is the last field(s); check every token
                // that looks like a path for escapes.
                for tok in line.split_whitespace() {
                    if tok.starts_with('/')
                        || tok.split('/').any(|seg| seg == "..")
                    {
                        return err(format!("tar 안에 안전하지 않은 경로가 있어요: {tok}"));
                    }
                }
            }
            let mut tar_cmd = std::process::Command::new("tar");
            apply_child_env(&mut tar_cmd);
            let out = tar_cmd
                .arg("--no-same-owner")
                .arg("--no-same-permissions")
                .arg("-xf")
                .arg(expand_home(path))
                .arg("-C")
                .arg(&dest)
                .output()
                .map_err(|e| format!("tar 실행 실패: {e}"))?;
            if !out.status.success() {
                return err(format!(
                    "tar 풀기 실패: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ));
            }
            // single top folder becomes the project root
            let entries: Vec<PathBuf> = fs::read_dir(&dest)
                .map(|rd| rd.flatten().map(|e| e.path()).collect())
                .unwrap_or_default();
            if entries.len() == 1 && entries[0].is_dir() {
                Ok(entries[0].to_string_lossy().into_owned())
            } else {
                Ok(dest.to_string_lossy().into_owned())
            }
        }
        _ => err(format!("압축 파일이 아니에요: {path}")),
    }
}

/// One-click Zip Smart: classify the downloaded file, extract if it
/// is an archive, inspect the result, and apply the matched project
/// rule. The UI only runs the returned command; no path typing.
pub fn smart_prepare(
    path: &str,
    target_dir: &str,
    mode: &str,
    rules: &[ProjectRule],
) -> R<SmartPrepared> {
    let p = expand_home(path);
    if !p.exists() {
        return err(format!("파일이 없어요: {path}"));
    }
    let file_name = p
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let rule = match_project_rule(rules, &file_name).cloned();
    let kind = file_kind(&file_name);
    let mut prep = if p.is_dir() {
        inspect_root(&p)
    } else {
        match kind {
            "zip" | "tarball" => {
                let root = extract_archive(path, target_dir, mode)?;
                let mut prep = inspect_root(Path::new(&root));
                prep.notes.insert(
                    0,
                    format!("{kind} 파일을 {root} 에 풀고 종류를 판별했어요."),
                );
                prep
            }
            "deb" => SmartPrepared {
                kind: "deb".into(),
                action: "install".into(),
                root: String::new(),
                cwd: p
                    .parent()
                    .map(|x| x.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                command: format!(
                    "pkexec apt install -y {}",
                    shell_quote(&p.to_string_lossy())
                ),
                launch_command: String::new(),
                needs_confirm: true,
                rule_pattern: String::new(),
                notes: vec![
                    "deb 패키지예요. 확인 후 설치해요. 비밀번호는 시스템 창에서 입력하고 앱은 저장하지 않아요.".into(),
                ],
            },
            "appimage" => SmartPrepared {
                kind: "appimage".into(),
                action: "install".into(),
                root: String::new(),
                cwd: p
                    .parent()
                    .map(|x| x.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                command: format!("chmod +x {}", shell_quote(&p.to_string_lossy())),
                launch_command: shell_quote(&p.to_string_lossy()),
                needs_confirm: false,
                rule_pattern: String::new(),
                notes: vec!["AppImage 실행 권한을 주고 실행해요.".into()],
            },
            _ => return err(format!("종류를 알 수 없어요: {file_name} (zip/tar.gz/deb/AppImage/소스 폴더)")),
        }
    };
    if let Some(rule) = rule {
        prep.rule_pattern = rule.pattern.clone();
        prep.notes.push(format!(
            "프로젝트 규칙 '{}' 에 걸렸어요: {} 방식으로 처리해요.",
            rule.pattern, rule.action
        ));
        match rule.action.as_str() {
            "build" if !prep.root.is_empty() && prep.kind != "web" => {
                if let Ok(plan) = plan_run(&prep.root, "once", "") {
                    prep.cwd = plan.cwd;
                    prep.command = plan.command;
                    prep.launch_command = plan.launch_command;
                    prep.action = "build".into();
                }
            }
            "deploy" if !prep.root.is_empty() => {
                if let Some(dir) = find_deploy_dir(Path::new(&prep.root)) {
                    prep.kind = "web".into();
                    prep.cwd = dir.to_string_lossy().into_owned();
                    prep.command = "./deploy.sh beta".into();
                    prep.launch_command = String::new();
                    prep.action = "deploy".into();
                }
            }
            "custom" if !rule.command.trim().is_empty() => {
                if prep.cwd.is_empty() {
                    prep.cwd = prep.root.clone();
                }
                prep.command = rule.command.clone();
                prep.launch_command = String::new();
                prep.action = "custom".into();
            }
            "install" => {
                prep.action = "install".into();
            }
            _ => {}
        }
    }
    Ok(prep)
}

/// Error lines (with one line of context before each) for copying the
/// failing part of the log to send to Muse.
pub fn extract_error_log(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut keep = vec![false; lines.len()];
    let marks = ["error", "failed", "failure", "panic", "✗", "exit 101", "could not compile"];
    for (i, line) in lines.iter().enumerate() {
        let lower = line.to_lowercase();
        if marks.iter().any(|m| lower.contains(m)) {
            keep[i] = true;
            if i > 0 {
                keep[i - 1] = true;
            }
            if i + 1 < lines.len() {
                keep[i + 1] = true;
            }
        }
    }
    let out: Vec<&str> = lines
        .iter()
        .zip(keep.iter())
        .filter(|(_, k)| **k)
        .map(|(l, _)| *l)
        .collect();
    if out.is_empty() {
        // no error marks: last 60 lines are the useful part
        let start = lines.len().saturating_sub(60);
        lines[start..].join("\n")
    } else {
        out.join("\n")
    }
}

#[cfg(test)]
mod glob_tests {
    use super::glob_match;
    #[test]
    fn glob_basics() {
        assert!(glob_match("*.zip", "a.ZIP"));
        assert!(glob_match("buffsw-*", "buffsw-web-v1.zip"));
        assert!(!glob_match("buffsw-*", "other.zip"));
        assert!(glob_match("a?c", "abc"));
        assert!(!glob_match("a?c", "ac"));
        assert!(glob_match("buffsw", "xxbuffswyy")); // substring rule
        assert!(!glob_match("", "x"));
        assert!(glob_match("*", ""));
        assert!(glob_match("**a**", "banana"));
    }
    #[test]
    fn glob_no_exponential_blowup() {
        // Recursive matcher took effectively forever on this shape.
        let name = "a".repeat(200);
        assert!(!glob_match("*a*a*a*a*a*a*a*b", &name));
        assert!(glob_match("*a*a*a*a*a*a*a*", &name));
    }
}
