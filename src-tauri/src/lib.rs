use base64::Engine;
use explorer_core as core;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;
use tauri::{Emitter, Manager, State};
mod backup_net;
mod bookmarks;
mod buildtest;
mod dock;
mod ftp_ssh;
mod rclone_treesize;

#[derive(Default)]
struct Terms(Mutex<HashMap<u32, core::pty::Pty>>);
/// One mp3 test track at a time, across all sets.
#[derive(Default)]
struct Audio(Mutex<Option<core::AudioPlayer>>);
static NEXT_TERM: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

fn settings_path() -> std::path::PathBuf {
    core::home_dir().join(".local/share/buffloexplorer/settings.json")
}

#[tauri::command]
fn load_settings() -> Value {
    // v28: fall back to the .bak copy if the main file is corrupt.
    let p = settings_path();
    for cand in [p.clone(), p.with_extension("json.bak")] {
        if let Some(v) = std::fs::read_to_string(&cand)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
        {
            return v;
        }
    }
    serde_json::json!({})
}
#[tauri::command]
fn save_settings(settings: Value) -> Result<(), String> {
    // Atomic save (tmp + rename) with a .bak of the previous file, so
    // a crash mid-write cannot lose all settings/bookmarks.
    if !settings.is_object() {
        return Err("설정 형식이 잘못됐어요 (객체여야 해요)".into());
    }
    let p = settings_path();
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    // Validate the serialized JSON parses back BEFORE touching .bak:
    // a bad payload must never replace the last good backup.
    let _: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    // Only a previous file that is itself valid JSON becomes .bak;
    // copying a corrupt main file over a good .bak would destroy the
    // very fallback load_settings relies on.
    if let Ok(prev) = std::fs::read_to_string(&p) {
        if serde_json::from_str::<Value>(&prev).is_ok() {
            let _ = std::fs::copy(&p, p.with_extension("json.bak"));
        }
    }
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = p.with_extension(format!(
        "json.{}-{nanos}-{}.tmp",
        std::process::id(),
        SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    {
        use std::io::Write;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp).map_err(|e| e.to_string())?;
        f.write_all(text.as_bytes())
            .and_then(|()| f.sync_all())
            .map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                e.to_string()
            })?;
    }
    std::fs::rename(&tmp, &p).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}
/// Own process RSS in MB (Linux /proc), for the version-corner display.
#[tauri::command]
fn memory_usage() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|t| {
            t.lines()
                .find(|l| l.starts_with("VmRSS:"))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|v| v.parse::<u64>().ok())
        })
        .map(|kb| kb / 1024)
        .unwrap_or(0)
}
static NEXT_WINDOW: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(2);
/// Open another OMA-Explorer window (large window, not maximized).
#[tauri::command]
fn open_new_window(app: tauri::AppHandle) -> Result<(), String> {
    let n = NEXT_WINDOW.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    tauri::WebviewWindowBuilder::new(
        &app,
        format!("main-{n}"),
        tauri::WebviewUrl::App("index.html".into()),
    )
    .title("OMA-Explorer")
    .inner_size(1800.0, 1100.0)
    .min_inner_size(980.0, 560.0)
    .focused(true)
    .build()
    .map(|_| ())
    .map_err(|e| e.to_string())
}
#[tauri::command]
fn home() -> String {
    core::home_dir().to_string_lossy().into_owned()
}
#[tauri::command]
fn places() -> Vec<core::Place> {
    core::places()
}
#[tauri::command]
fn drives() -> Vec<core::Place> {
    core::drives()
}
#[tauri::command]
fn list_dir(path: String, show_hidden: bool) -> Result<Vec<core::Entry>, String> {
    core::list_dir(&path, show_hidden)
}
#[tauri::command]
fn file_info(path: String) -> Result<core::FileInfo, String> {
    core::file_info(&path)
}
#[tauri::command]
fn zip_list(zip_path: String, inner: String) -> Result<Vec<core::Entry>, String> {
    core::zip_list(&zip_path, &inner)
}
#[tauri::command(async)]
fn search(root: String, query: String, show_hidden: bool) -> Result<Vec<core::Entry>, String> {
    core::search(&root, &query, show_hidden, 500)
}
#[tauri::command]
fn create_folder(parent: String, name: String) -> Result<String, String> {
    core::create_folder(&parent, &name)
}
#[tauri::command]
fn create_file(parent: String, name: String) -> Result<String, String> {
    core::create_file(&parent, &name)
}
#[tauri::command]
fn rename(path: String, new_name: String) -> Result<String, String> {
    core::rename(&path, &new_name)
}
#[tauri::command(async)]
fn copy_move(paths: Vec<String>, dest_dir: String, mv: bool) -> Result<Vec<String>, String> {
    core::copy_move(&paths, &dest_dir, mv)
}
#[tauri::command(async)]
fn copy_move_overwrite(
    paths: Vec<String>,
    dest_dir: String,
    mv: bool,
    overwrite: bool,
) -> Result<Vec<String>, String> {
    core::copy_move_overwrite(&paths, &dest_dir, mv, overwrite)
}
#[tauri::command]
fn trash(paths: Vec<String>) -> Result<Vec<String>, String> {
    core::trash(&paths)
}
#[tauri::command(async)]
fn zip_entries(zip_path: String) -> Result<core::ZipPreview, String> {
    core::zip_entries(&zip_path, 2000)
}
#[tauri::command(async)]
fn zip_extract(
    zip_path: String,
    inner_paths: Vec<String>,
    dest_dir: String,
) -> Result<Vec<String>, String> {
    core::zip_extract(&zip_path, &inner_paths, &dest_dir)
}
#[tauri::command(async)]
fn zip_create(dest_zip: String, paths: Vec<String>) -> Result<String, String> {
    core::zip_create(&dest_zip, &paths)
}
#[tauri::command(async)]
fn thumbnail(path: String, size: u32) -> Result<String, String> {
    core::thumbnail(&path, size)
}
#[tauri::command(async)]
fn image_preview(path: String, max: u32) -> Result<String, String> {
    core::image_preview(&path, max)
}
#[tauri::command(async)]
fn zip_image_preview(zip_path: String, inner: String, max: u32) -> Result<String, String> {
    core::zip_image_preview(&zip_path, &inner, max)
}
#[tauri::command]
fn text_preview(path: String) -> Result<String, String> {
    core::text_preview(&path, 65536)
}
#[tauri::command]
fn zip_text_preview(zip_path: String, inner: String) -> Result<String, String> {
    core::zip_text_preview(&zip_path, &inner, 65536)
}
#[tauri::command]
fn open_default(path: String) -> Result<(), String> {
    core::open_default(&path)
}
#[tauri::command(async)]
fn git_status(dir: String) -> core::GitStatus {
    core::git_status(&dir)
}
#[tauri::command]
fn git_diff(dir: String, file: String, staged: bool) -> Result<String, String> {
    core::git_diff(&dir, &file, staged)
}
#[tauri::command]
fn git_stage(dir: String, files: Vec<String>) -> Result<String, String> {
    core::git_stage(&dir, &files)
}
#[tauri::command]
fn git_unstage(dir: String, files: Vec<String>) -> Result<String, String> {
    core::git_unstage(&dir, &files)
}
#[tauri::command]
fn git_commit(dir: String, message: String) -> Result<String, String> {
    core::git_commit(&dir, &message)
}
#[tauri::command(async)]
fn git_sync(dir: String, op: String) -> Result<String, String> {
    core::git_sync(&dir, &op)
}
#[tauri::command]
fn git_log(dir: String, limit: usize) -> Result<Vec<core::GitLog>, String> {
    core::git_log(&dir, limit)
}
#[tauri::command]
fn git_init(dir: String) -> Result<String, String> {
    core::git_init(&dir)
}
#[tauri::command(async)]
fn git_clone(url: String, dest_parent: String) -> Result<String, String> {
    core::git_clone(&url, &dest_parent)
}

// ---- one-track mp3 test playback (native mpv/ffplay, see core) ----
#[tauri::command]
fn audio_play(state: State<Audio>, path: String) -> Result<core::AudioStatus, String> {
    let mut slot = state.0.lock().unwrap();
    if let Some(mut old) = slot.take() {
        old.stop();
    }
    let mut player = core::AudioPlayer::play(&path)?;
    let status = player.status();
    *slot = Some(player);
    Ok(status)
}
#[tauri::command]
fn audio_toggle_pause(state: State<Audio>) -> Result<core::AudioStatus, String> {
    let mut slot = state.0.lock().unwrap();
    let player = slot.as_mut().ok_or("재생 중인 곡이 없습니다")?;
    player.toggle_pause()
}
#[tauri::command]
fn audio_stop(state: State<Audio>) -> Result<(), String> {
    let mut slot = state.0.lock().unwrap();
    if let Some(mut player) = slot.take() {
        player.stop();
    }
    Ok(())
}
#[tauri::command]
fn audio_status(state: State<Audio>) -> Option<core::AudioStatus> {
    let mut slot = state.0.lock().unwrap();
    slot.as_mut().map(|p| p.status())
}

// ---- terminal: real PTY shell, output streamed as base64 events ----
#[tauri::command]
fn term_spawn(
    app: tauri::AppHandle,
    state: State<Terms>,
    cwd: String,
    cols: u16,
    rows: u16,
) -> Result<u32, String> {
    let id = NEXT_TERM.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let handle = app.clone();
    let pty = core::pty::Pty::spawn(&cwd, cols, rows, move |chunk| {
        let _ = handle.emit(
            "pty-data",
            serde_json::json!({
                "id": id,
                "data": base64::engine::general_purpose::STANDARD.encode(chunk),
            }),
        );
    })?;
    {
        let mut map = state.0.lock().unwrap();
        // v28: drop shells that already exited (their Drop reaps).
        map.retain(|_, p| p.alive.load(std::sync::atomic::Ordering::SeqCst));
        map.insert(id, pty);
    }
    Ok(id)
}
#[tauri::command]
fn term_write(state: State<Terms>, id: u32, data: String) -> Result<(), String> {
    let map = state.0.lock().unwrap();
    let pty = map.get(&id).ok_or("terminal not running")?;
    pty.write(data.as_bytes())
}
#[tauri::command]
fn term_resize(state: State<Terms>, id: u32, cols: u16, rows: u16) {
    if let Some(pty) = state.0.lock().unwrap().get(&id) {
        pty.resize(cols, rows);
    }
}
#[tauri::command]
fn term_kill(state: State<Terms>, id: u32) {
    if let Some(mut pty) = state.0.lock().unwrap().remove(&id) {
        pty.kill();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
// ---------- v21: progress jobs (compress / backup / restore) ----------
#[derive(Default)]
struct Jobs(Mutex<HashMap<String, std::sync::Arc<std::sync::atomic::AtomicBool>>>);

fn job_flag(
    state: &State<'_, Jobs>,
    job_id: &str,
) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
    let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    state
        .0
        .lock()
        .unwrap()
        .insert(job_id.to_string(), flag.clone());
    flag
}
fn job_done(state: &State<'_, Jobs>, job_id: &str) {
    state.0.lock().unwrap().remove(job_id);
}
fn emit_progress(app: &tauri::AppHandle, job_id: &str, done: u64, total: u64, name: &str) {
    let _ = app.emit(
        "job-progress",
        serde_json::json!({"jobId": job_id, "done": done, "total": total, "name": name}),
    );
}

#[tauri::command]
fn job_cancel(state: State<'_, Jobs>, job_id: String) {
    if let Some(f) = state.0.lock().unwrap().get(&job_id) {
        f.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

#[tauri::command]
async fn zip_create_job(
    app: tauri::AppHandle,
    state: State<'_, Jobs>,
    job_id: String,
    dest_zip: String,
    paths: Vec<String>,
    mode: Option<String>,
) -> Result<String, String> {
    let flag = job_flag(&state, &job_id);
    let jid = job_id.clone();
    let mode = core::CompressMode::from_str(mode.as_deref().unwrap_or("fast"));
    let r = tauri::async_runtime::spawn_blocking(move || {
        let mut last = std::time::Instant::now();
        core::zip_create_progress_with_mode(&dest_zip, &paths, &[], mode, &flag, &mut |done, total, name| {
            if last.elapsed() > std::time::Duration::from_millis(120) || done == total {
                last = std::time::Instant::now();
                emit_progress(&app, &jid, done, total, name);
            }
        })
    })
    .await;
    job_done(&state, &job_id);
    r.map_err(|e| e.to_string())?
}

#[tauri::command]
fn backup_presets() -> Vec<core::BackupPreset> {
    core::backup_presets()
}
#[tauri::command]
fn backup_list2(dest_dir: String) -> Result<Vec<core::BackupItem>, String> {
    core::backup_list2(&dest_dir)
}

#[tauri::command]
async fn backup_create_zip2(
    app: tauri::AppHandle,
    state: State<'_, Jobs>,
    job_id: String,
    srcs: Vec<String>,
    dest_dir: String,
    label: String,
    mode: Option<String>,
) -> Result<String, String> {
    let flag = job_flag(&state, &job_id);
    let jid = job_id.clone();
    let mode = core::CompressMode::from_str(mode.as_deref().unwrap_or("fast"));
    let r = tauri::async_runtime::spawn_blocking(move || {
        let mut last = std::time::Instant::now();
        core::backup_create_zip_with_mode(&srcs, &dest_dir, &label, mode, &flag, &mut |done, total, name| {
            if last.elapsed() > std::time::Duration::from_millis(120) || done == total {
                last = std::time::Instant::now();
                emit_progress(&app, &jid, done, total, name);
            }
        })
    })
    .await;
    job_done(&state, &job_id);
    r.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn backup_restore_zip2(
    app: tauri::AppHandle,
    state: State<'_, Jobs>,
    job_id: String,
    backup_path: String,
    target_dir: String,
) -> Result<String, String> {
    let flag = job_flag(&state, &job_id);
    let jid = job_id.clone();
    let r = tauri::async_runtime::spawn_blocking(move || {
        let mut last = std::time::Instant::now();
        core::backup_restore_zip(
            &backup_path,
            &target_dir,
            &flag,
            &mut |done, total, name| {
                if last.elapsed() > std::time::Duration::from_millis(120) || done == total {
                    last = std::time::Instant::now();
                    emit_progress(&app, &jid, done, total, name);
                }
            },
        )
    })
    .await;
    job_done(&state, &job_id);
    r.map_err(|e| e.to_string())?
}

// v27: local copy/move + extract as cancellable progress jobs.
#[tauri::command]
async fn copy_move_job(
    app: tauri::AppHandle,
    state: State<'_, Jobs>,
    job_id: String,
    paths: Vec<String>,
    dest_dir: String,
    mv: bool,
    overwrite: bool,
) -> Result<Vec<String>, String> {
    let flag = job_flag(&state, &job_id);
    let jid = job_id.clone();
    let r = tauri::async_runtime::spawn_blocking(move || {
        let mut last = std::time::Instant::now();
        core::copy_move_progress(&paths, &dest_dir, mv, overwrite, &flag,
            &mut |done, total, name| {
                if last.elapsed() > std::time::Duration::from_millis(120) || done == total {
                    last = std::time::Instant::now();
                    emit_progress(&app, &jid, done, total, name);
                }
            })
    })
    .await;
    job_done(&state, &job_id);
    r.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn zip_extract_job(
    app: tauri::AppHandle,
    state: State<'_, Jobs>,
    job_id: String,
    zip_path: String,
    inner_paths: Vec<String>,
    dest_dir: String,
) -> Result<Vec<String>, String> {
    let flag = job_flag(&state, &job_id);
    let jid = job_id.clone();
    let r = tauri::async_runtime::spawn_blocking(move || {
        let mut last = std::time::Instant::now();
        core::zip_extract_progress(&zip_path, &inner_paths, &dest_dir, &flag,
            &mut |done, total, name| {
                if last.elapsed() > std::time::Duration::from_millis(120) || done == total {
                    last = std::time::Instant::now();
                    emit_progress(&app, &jid, done, total, name);
                }
            })
    })
    .await;
    job_done(&state, &job_id);
    r.map_err(|e| e.to_string())?
}

pub fn run() {
    tauri::Builder::default()
        .manage(Terms::default())
        .manage(Audio::default())
        .manage(Jobs::default())
        .manage(rclone_treesize::RcState::default())
        .manage(rclone_treesize::SizeJobs::default())
        .manage(rclone_treesize::RcJobs::default())
        .manage(ftp_ssh::RemoteJobs::default())
        .manage(buildtest::make_jobs())
        .invoke_handler(tauri::generate_handler![
            load_settings,
            memory_usage,
            open_new_window,
            save_settings,
            home,
            places,
            drives,
            list_dir,
            file_info,
            zip_list,
            search,
            create_folder,
            create_file,
            rename,
            copy_move,
            copy_move_overwrite,
            trash,
            zip_entries,
            zip_extract,
            zip_create,
            audio_play,
            audio_toggle_pause,
            audio_stop,
            audio_status,
            thumbnail,
            image_preview,
            zip_image_preview,
            text_preview,
            zip_text_preview,
            open_default,
            git_status,
            git_diff,
            git_stage,
            git_unstage,
            git_commit,
            git_sync,
            git_log,
            git_init,
            git_clone,
            term_spawn,
            term_write,
            term_resize,
            term_kill,
            rclone_treesize::rc_version,
            rclone_treesize::rc_remotes,
            rclone_treesize::rc_lsd,
            rclone_treesize::rc_mkdir,
            rclone_treesize::rc_mount,
            rclone_treesize::rc_unmount,
            rclone_treesize::rc_mounts,
            rclone_treesize::rc_bookmarks_load,
            rclone_treesize::rc_bookmarks_save,
            rclone_treesize::rc_upload,
            rclone_treesize::rc_upload_status,
            rclone_treesize::rc_upload_stop,
            rclone_treesize::rc_check,
            rclone_treesize::rc_test_write,
            rclone_treesize::rc_ls,
            rclone_treesize::rc_copy_paths,
            rclone_treesize::rc_download_paths,
            rclone_treesize::rc_copy_paths_job,
            rclone_treesize::rc_download_paths_job,
            rclone_treesize::rc_job_cancel,
            rclone_treesize::treesize_scan,
            rclone_treesize::treesize_cache_load,
            rclone_treesize::treesize_scan_start,
            rclone_treesize::path_size_start,
            rclone_treesize::size_job_status,
            rclone_treesize::size_job_cancel,
            dock::dock_get_view,
            dock::dock_add_paths,
            dock::dock_add_input,
            dock::dock_launch,
            dock::dock_launch_app,
            dock::dock_remove,
            dock::dock_rename,
            dock::dock_set_icon,
            dock::dock_list_apps,
            dock::dock_app_icon,
            dock::dock_search_programs,
            dock::dock_auto_icons,
            dock::dock_import_apps,
            dock::dock_import_favorites,
            dock::dock_import_all_apps,
            dock::dock_set_show_names,
            dock::dock_set_cell,
            dock::dock_swap,
            dock::dock_set_grid,
            dock::panel_icon,
            backup_net::backup_create,
            backup_net::backup_list,
            backup_net::backup_restore,
            job_cancel,
            zip_create_job,
            copy_move_job,
            zip_extract_job,
            backup_presets,
            backup_list2,
            backup_create_zip2,
            backup_restore_zip2,
            backup_net::net_mounts,
            backup_net::net_connect,
            backup_net::net_disconnect,
            backup_net::net_saved_load,
            backup_net::net_saved_save,
            ftp_ssh::ftp_list,
            ftp_ssh::ftp_download,
            ftp_ssh::ftp_upload,
            ftp_ssh::ssh_test,
            ftp_ssh::ssh_list,
            ftp_ssh::ssh_download,
            ftp_ssh::ssh_upload,
            ftp_ssh::ftp_download_many,
            ftp_ssh::ftp_upload_many,
            ftp_ssh::ssh_download_many,
            ftp_ssh::ssh_upload_many,
            ftp_ssh::ftp_download_many_job,
            ftp_ssh::ftp_upload_many_job,
            ftp_ssh::ssh_download_many_job,
            ftp_ssh::ssh_upload_many_job,
            ftp_ssh::remote_job_cancel,
            bookmarks::conn_bookmarks_load,
            bookmarks::conn_bookmarks_save,
            bookmarks::feat_bookmarks_load,
            bookmarks::feat_bookmarks_save,
            buildtest::bt_get_settings,
            buildtest::bt_save_settings,
            buildtest::bt_ensure_folder,
            buildtest::bt_run_options,
            buildtest::bt_add_shortcut,
            buildtest::bt_update_shortcut,
            buildtest::bt_delete_shortcut,
            buildtest::bt_add_source_bookmark,
            buildtest::bt_set_active_source,
            buildtest::bt_rename_source_bookmark,
            buildtest::bt_delete_source_bookmark,
            buildtest::bt_watch_scan,
            buildtest::bt_mark_processed,
            buildtest::bt_dest_exists,
            buildtest::bt_extract_and_plan,
            buildtest::bt_extract_only,
            buildtest::bt_plan_only,
            buildtest::bt_plan_multi,
            buildtest::bt_smart_prepare,
            buildtest::bt_save_log,
            buildtest::bt_run_job,
            buildtest::bt_launch_job,
            buildtest::bt_stop_job,
        ])
        .setup(|app| {
            // Optional start path from CLI arg (file association / terminal launch).
            if let Some(arg) = std::env::args().nth(1) {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.emit("open-path", arg);
                }
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OMA-Explorer");
}
