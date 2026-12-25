use buildtest_core as core;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::process::Child;
use std::sync::Mutex;
use tauri::{Emitter, Manager, State};

/// id -> (child, label); None = registered before spawn finishes,
/// so a stop racing the spawn still finds (and reports) the job.
#[derive(Default)]
pub struct Jobs(Mutex<HashMap<u32, Option<(Child, String)>>>);
static NEXT_JOB: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

/// Serializes every settings load-modify-save. Without it, a shortcut
/// add and a settings save could interleave and one silently overwrote
/// the other ("settings kept not applying, then suddenly applied").
static SETTINGS_LOCK: Mutex<()> = Mutex::new(());
fn settings_path() -> std::path::PathBuf {
    core::data_dir().join("settings.json")
}
fn load() -> core::Settings {
    core::Settings::load_from(&settings_path())
}
fn store(s: &core::Settings) -> Result<(), String> {
    s.save_to(&settings_path())
}

#[tauri::command]
pub fn bt_get_settings() -> core::Settings {
    let _g = SETTINGS_LOCK.lock().unwrap();
    load()
}
#[tauri::command]
pub fn bt_save_settings(mut settings: core::Settings) -> Result<(), String> {
    let _g = SETTINGS_LOCK.lock().unwrap();
    // The watcher records processed files directly in the settings file;
    // a frontend save holding an older copy must not erase those records
    // (that would auto-run the same zip again) or the baseline flag.
    let existing = load();
    for rec in existing.processed {
        if !settings.processed.contains(&rec) {
            settings.processed.push(rec);
        }
    }
    settings.watch_baseline_done |= existing.watch_baseline_done;
    settings.watch_seen_v2 |= existing.watch_seen_v2;
    // A frontend copy from before bookmarks existed must not wipe them.
    if settings.source_bookmarks.is_empty() && !existing.source_bookmarks.is_empty() {
        settings.source_bookmarks = existing.source_bookmarks;
    } else {
        // Keep per-bookmark baseline flags the watcher set meanwhile.
        for b in settings.source_bookmarks.iter_mut() {
            if existing
                .source_bookmarks
                .iter()
                .any(|x| core::same_folder(&x.path, &b.path) && x.baselined)
            {
                b.baselined = true;
            }
        }
    }
    settings.normalize_bookmarks();
    settings.unify_shortcuts();
    store(&settings)
}
#[tauri::command]
pub fn bt_home() -> String {
    core::home_dir().to_string_lossy().into_owned()
}
#[tauri::command]
pub fn bt_places() -> Vec<core::Place> {
    core::places()
}
#[tauri::command]
pub fn bt_list_dir(path: String, show_hidden: bool) -> Result<Vec<core::Entry>, String> {
    core::list_dir(&path, show_hidden)
}
/// Create the source/target folder if missing so the first screen is
/// never an empty list with an os error 2 in the log.
#[tauri::command]
pub fn bt_ensure_folder(path: String) -> Result<core::EnsuredDir, String> {
    core::ensure_dir(&path)
}
#[tauri::command]
pub fn bt_run_options() -> Vec<core::RunOption> {
    core::options()
}

/// Opening/selecting a zip folds it into the program's one numbered
/// shortcut button (v7): a newer version updates the button, an
/// older version leaves the button on the newest version.
#[tauri::command]
pub fn bt_add_shortcut(zip_path: String) -> Result<core::ShortcutAdd, String> {
    let _g = SETTINGS_LOCK.lock().unwrap();
    let mut s = load();
    let shortcut = s.add_shortcut(&zip_path);
    store(&s)?;
    Ok(shortcut)
}
#[tauri::command]
pub fn bt_update_shortcut(shortcut: core::Shortcut) -> Result<(), String> {
    let _g = SETTINGS_LOCK.lock().unwrap();
    let mut s = load();
    if let Some(slot) = s.shortcuts.iter_mut().find(|x| x.id == shortcut.id) {
        *slot = shortcut;
    } else {
        s.shortcuts.push(shortcut);
    }
    // Editing a zip path must not leave two buttons for one program.
    s.unify_shortcuts();
    store(&s)
}
#[tauri::command]
pub fn bt_delete_shortcut(id: u64) -> Result<(), String> {
    let _g = SETTINGS_LOCK.lock().unwrap();
    let mut s = load();
    s.shortcuts.retain(|x| x.id != id);
    store(&s)
}
/// Source-folder bookmarks (v5): several source folders, all watched.
#[tauri::command]
pub fn bt_add_source_bookmark(path: String, name: String) -> Result<core::SourceBookmark, String> {
    let _g = SETTINGS_LOCK.lock().unwrap();
    core::ensure_dir(&path)?;
    let mut s = load();
    let b = s.add_source_bookmark(&path, &name);
    store(&s)?;
    Ok(b)
}
#[tauri::command]
pub fn bt_set_active_source(path: String) -> Result<core::SourceBookmark, String> {
    let _g = SETTINGS_LOCK.lock().unwrap();
    core::ensure_dir(&path)?;
    let mut s = load();
    let b = s.set_active_source(&path);
    s.last_dir = core::expand_home(&b.path).to_string_lossy().into_owned();
    store(&s)?;
    Ok(b)
}
#[tauri::command]
pub fn bt_rename_source_bookmark(id: u64, name: String) -> Result<(), String> {
    let _g = SETTINGS_LOCK.lock().unwrap();
    let mut s = load();
    if !s.rename_source_bookmark(id, &name) {
        return Err("bookmark not found or name empty".into());
    }
    store(&s)
}
#[tauri::command]
pub fn bt_delete_source_bookmark(id: u64) -> Result<(), String> {
    let _g = SETTINGS_LOCK.lock().unwrap();
    let mut s = load();
    if !s.remove_source_bookmark(id) {
        return Err("the last source bookmark cannot be deleted".into());
    }
    store(&s)
}
#[derive(serde::Serialize)]
pub struct WatchScan {
    enabled: bool,
    /// Zips recorded as already-seen for a newly watched bookmark (not auto-run).
    baselined: usize,
    ready: Vec<core::Entry>,
    pending: Vec<core::ProcessedFile>,
}
/// 10-second source-folder check (v4). The frontend passes back the
/// pending list from the previous tick; a zip is ready only when its
/// size and mtime were identical on both ticks, so a file still
/// downloading is never built half-written. On the first run the zips
/// already in the folder are recorded as seen instead of auto-building
/// the whole folder at once.
#[tauri::command(async)]
pub fn bt_watch_scan(pending: Vec<core::ProcessedFile>) -> Result<WatchScan, String> {
    let _g = SETTINGS_LOCK.lock().unwrap();
    let mut settings = load();
    if !settings.auto_watch {
        return Ok(WatchScan {
            enabled: false,
            baselined: 0,
            ready: vec![],
            pending: vec![],
        });
    }
    // v5: watch every bookmarked source folder. A bookmark that was
    // never baselined (first v5 run, or newly added) first records
    // the zips already in it as seen, so adding a folder full of old
    // zips never auto-builds the whole folder; other bookmarks keep
    // being watched in the same tick.
    let mut entries: Vec<core::Entry> = Vec::new();
    let mut all_entries: Vec<core::Entry> = Vec::new();
    let mut baselined = 0usize;
    let mut changed = false;
    for i in 0..settings.source_bookmarks.len() {
        let path = settings.source_bookmarks[i].path.clone();
        let _ = core::ensure_dir(&path);
        let listed = core::list_dir(&path, false).unwrap_or_default();
        all_entries.extend(listed.iter().cloned());
        if !settings.source_bookmarks[i].baselined {
            for e in listed.iter().filter(|e| core::is_smart_entry(e)) {
                if !settings.already_processed(e) {
                    baselined += 1;
                }
                settings.mark_processed(e);
            }
            settings.source_bookmarks[i].baselined = true;
            changed = true;
        } else {
            entries.extend(listed);
        }
    }
    // Seen-record fix, first scan: a large pile of old files whose
    // records fell off the old 500 cap is recorded as seen in one
    // go (one summary line in the log), never re-detected file by
    // file. After that, prune only records for files that are gone.
    if let Some(n) = settings.first_scan_rebaseline(&all_entries) {
        changed = true;
        if n > 0 {
            baselined += n;
            store(&settings)?;
            return Ok(WatchScan {
                enabled: true,
                baselined,
                ready: vec![],
                pending: vec![],
            });
        }
    }
    if settings.prune_processed(&all_entries) {
        changed = true;
    }
    if !settings.watch_baseline_done && settings.source_bookmarks.iter().all(|b| b.baselined) {
        settings.watch_baseline_done = true;
        changed = true;
    }
    if changed {
        store(&settings)?;
    }
    // Same version in two folders folds into one row/job; processed
    // records are identity+size based, so folders never double-run.
    let entries = core::dedupe_entries(entries);
    let mut decision = core::watch_decide(&entries, &settings.processed, &pending);
    // v9: detect only by default. Mark auto-run solely where Bufflo
    // enabled it (kind toggle in Settings or per-rule toggle).
    for e in &mut decision.ready {
        e.auto_run = core::should_auto_run(&settings, &e.name);
    }
    Ok(WatchScan {
        enabled: true,
        baselined,
        ready: decision.ready,
        pending: decision.pending,
    })
}
/// Record a zip as handled so the watcher never auto-runs it again.
#[tauri::command]
pub fn bt_mark_processed(entry: core::Entry) -> Result<(), String> {
    let _g = SETTINGS_LOCK.lock().unwrap();
    let mut settings = load();
    settings.mark_processed(&entry);
    store(&settings)
}
#[tauri::command]
pub fn bt_dest_exists(zip_path: String) -> bool {
    let _g = SETTINGS_LOCK.lock().unwrap();
    core::dest_exists(&zip_path, &load().target_dir)
}

#[derive(serde::Serialize)]
pub struct Prepared {
    root: String,
    cwd: String,
    command: String,
    launch_command: String,
    notes: Vec<String>,
}
/// Extract the zip into the target folder, then plan the run command.
/// mode: "overwrite" reuses the existing folder, "number" extracts to -2, -3...
#[tauri::command(async)]
pub fn bt_extract_and_plan(
    zip_path: String,
    option: String,
    custom_command: String,
    mode: String,
) -> Result<Prepared, String> {
    let settings = load();
    let dest = core::extract_dest(&zip_path, &settings.target_dir, &mode);
    let root = core::extract_zip(&zip_path, &dest)?;
    let plan = core::plan_run(&root, &option, &custom_command)?;
    Ok(Prepared {
        root,
        cwd: plan.cwd,
        command: plan.command,
        launch_command: plan.launch_command,
        notes: plan.notes,
    })
}
/// Extract only (multi-zip "extract all"), returns the project root.
#[tauri::command(async)]
pub fn bt_extract_only(zip_path: String, mode: String) -> Result<String, String> {
    let settings = load();
    let dest = core::extract_dest(&zip_path, &settings.target_dir, &mode);
    core::extract_zip(&zip_path, &dest)
}
/// Plan a command for an already-extracted folder (no re-extract).
#[tauri::command]
pub fn bt_plan_only(
    root: String,
    option: String,
    custom_command: String,
) -> Result<Prepared, String> {
    let plan = core::plan_run(&root, &option, &custom_command)?;
    Ok(Prepared {
        root,
        cwd: plan.cwd,
        command: plan.command,
        launch_command: plan.launch_command,
        notes: plan.notes,
    })
}

/// Zip Smart one-click (v8): classify the downloaded file, extract
/// archives, inspect (deploy.sh / Cargo / install / AppImage) and
/// apply the matched project rule. No path typing anywhere.
#[tauri::command(async)]
pub fn bt_smart_prepare(path: String, mode: String) -> Result<core::SmartPrepared, String> {
    let settings = load();
    core::smart_prepare(&path, &settings.target_dir, &mode, &settings.project_rules)
}

/// Save the log to a file so Bufflo can send it to Muse.
/// Returns the saved path (data folder / logs).
#[tauri::command]
pub fn bt_save_log(text: String) -> Result<String, String> {
    let dir = core::data_dir().join("logs");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let path = dir.join(format!("buildtest-log-{stamp}.log"));
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command(async)]
pub fn bt_plan_multi(zips: Vec<String>, mode: String) -> Vec<core::MultiStep> {
    core::plan_multi(&zips, &load().target_dir, &mode)
}

/// Spawn a shell command in its own session, stream its output as
/// job-data events and its exit code as job-done. Shared by run_job
/// (foreground build; the frontend queue waits for job-done) and
/// launch_job (detached GUI app; the frontend does NOT wait, so a
/// running app can never block the next build/run or the watcher).
fn spawn_job(
    app: tauri::AppHandle,
    state: &State<Jobs>,
    cwd: String,
    command: String,
    label: String,
) -> Result<u32, String> {
    let id = NEXT_JOB.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    // Register BEFORE spawning: a stop that lands while the child is
    // being created finds the job instead of "not running".
    state.0.lock().unwrap().insert(id, None);
    // Explorer 설정의 자식 메모리 상한 (기본 8192MB, 0=제한 없음)
    let limit_mb = std::env::var("HOME")
        .ok()
        .map(|h| std::path::PathBuf::from(h).join(".local/share/buffloexplorer/settings.json"))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("child_mem_limit_mb").and_then(|x| x.as_u64()))
        .unwrap_or(8192);
    let mut child = match core::spawn_detached_limit(&cwd, &command, limit_mb) {
        Ok(c) => c,
        Err(e) => {
            state.0.lock().unwrap().remove(&id);
            return Err(e);
        }
    };
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    {
        let mut map = state.0.lock().unwrap();
        if !map.contains_key(&id) {
            // Stopped while spawning: stop_job already emitted
            // bt-job-done; kill the just-created child, don't leak it.
            drop(map);
            #[cfg(unix)]
            unsafe {
                libc::kill(-(child.id() as i32), libc::SIGKILL);
            }
            let _ = child.kill();
            let _ = child.wait();
            return Ok(id);
        }
        map.insert(id, Some((child, label.clone())));
    }
    // read_until + lossy decode: BufRead::lines() errors on invalid
    // UTF-8 and map_while(Result::ok) then silently ended the whole
    // output stream at the first non-UTF8 byte.
    fn emit_lines<Rd: Read + Send + 'static>(
        handle: tauri::AppHandle,
        id: u32,
        stream: Option<Rd>,
    ) {
        if let Some(s) = stream {
            std::thread::spawn(move || {
                let mut reader = BufReader::new(s);
                let mut buf: Vec<u8> = Vec::new();
                loop {
                    buf.clear();
                    match reader.read_until(b'\n', &mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            let line = String::from_utf8_lossy(&buf);
                            let line = line.trim_end_matches(['\n', '\r']);
                            let _ = handle.emit(
                                "bt-job-data",
                                serde_json::json!({"id": id, "line": line}),
                            );
                        }
                    }
                }
            });
        }
    }
    emit_lines(app.clone(), id, stdout);
    emit_lines(app.clone(), id, stderr);
    // Completion waiter: poll the child and report the exit code.
    let app2 = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(200));
        let state = app2.state::<Jobs>();
        let mut map = state.0.lock().unwrap();
        match map.get_mut(&id) {
            Some(Some((child, _))) => match child.try_wait() {
                Ok(Some(status)) => {
                    map.remove(&id);
                    drop(map);
                    let _ = app2.emit(
                        "bt-job-done",
                        serde_json::json!({
                            "id": id, "label": label,
                            "code": status.code().unwrap_or(-1),
                            "limit_mb": limit_mb,
                        }),
                    );
                    break;
                }
                Ok(None) => continue,
                Err(e) => {
                    map.remove(&id);
                    drop(map);
                    let _ = app2.emit(
                        "bt-job-done",
                        serde_json::json!({
                            "id": id, "label": label, "code": -1, "error": e.to_string(),
                        }),
                    );
                    break;
                }
            },
            // Still spawning, or stopped+removed by bt_stop_job (which
            // emits bt-job-done itself).
            Some(None) => continue,
            None => break,
        }
    });
    Ok(id)
}

/// Run a build/test command in the foreground (queue waits for it).
#[tauri::command]
pub fn bt_run_job(
    app: tauri::AppHandle,
    state: State<Jobs>,
    cwd: String,
    command: String,
    label: String,
) -> Result<u32, String> {
    spawn_job(app, &state, cwd, command, label)
}

/// Launch the built app detached and return at once (v6). The app is
/// still tracked in Jobs, so stop_job can kill it; its output keeps
/// streaming into the log and job-done fires when it finally exits.
#[tauri::command]
pub fn bt_launch_job(
    app: tauri::AppHandle,
    state: State<Jobs>,
    cwd: String,
    command: String,
    label: String,
) -> Result<u32, String> {
    spawn_job(app, &state, cwd, command, label)
}
#[tauri::command]
pub fn bt_stop_job(app: tauri::AppHandle, state: State<Jobs>, id: u32) -> bool {
    // Take the child out first and release the lock before waiting:
    // v5 held the Jobs lock across child.wait() (temporary guard in
    // the if-let), so stopping an app that ignored SIGTERM froze
    // every later job insert and the waiter thread.
    let entry = state.0.lock().unwrap().remove(&id);
    match entry {
        Some(entry) => {
            let label = entry
                .as_ref()
                .map(|(_, label)| label.clone())
                .unwrap_or_default();
            // The waiter thread sees the job gone and stays silent,
            // so stop must emit bt-job-done itself — otherwise the
            // frontend queue waits forever for a stopped job.
            let _ = app.emit(
                "bt-job-done",
                serde_json::json!({"id": id, "label": label, "code": -1, "stopped": true}),
            );
            if let Some((mut child, _)) = entry {
                // Reap in a background thread so a stubborn app cannot
                // freeze the UI thread either: SIGTERM the whole
                // process group, give it 2s, then SIGKILL.
                std::thread::spawn(move || {
                    #[cfg(unix)]
                    unsafe {
                        libc::kill(-(child.id() as i32), libc::SIGTERM);
                    }
                    for _ in 0..20 {
                        match child.try_wait() {
                            Ok(Some(_)) => return,
                            Ok(None) => {
                                std::thread::sleep(std::time::Duration::from_millis(100))
                            }
                            Err(_) => return,
                        }
                    }
                    #[cfg(unix)]
                    unsafe {
                        libc::kill(-(child.id() as i32), libc::SIGKILL);
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                });
            }
            true
        }
        None => false,
    }
}

pub fn make_jobs() -> Jobs {
    Jobs::default()
}
