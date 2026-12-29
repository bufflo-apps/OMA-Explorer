// rclone + treesize attached from original sources (rclone-uploader-recovery, treesize-explorer)
use std::collections::HashMap;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
pub struct RcInner {
    child: Option<Child>,
    /// Last finished/stopped result, kept so rc_upload_status is
    /// non-destructive (polling twice must not lose the outcome).
    last: Option<String>,
}
pub struct RcState(pub Mutex<RcInner>);
impl Default for RcState {
    fn default() -> Self {
        Self(Mutex::new(RcInner { child: None, last: None }))
    }
}
fn expand_home(p: &str) -> std::path::PathBuf {
    let p = p.trim();
    if p == "~" {
        return explorer_core::home_dir();
    }
    if let Some(rest) = p.strip_prefix("~/") {
        return explorer_core::home_dir().join(rest);
    }
    std::path::PathBuf::from(p)
}
/// Validate an rclone remote designator: exactly `name:` where name
/// is a plain config-section name. Rejects flags (`--config=...`),
/// paths, embedded colons and control chars, so the target argv can
/// never be reinterpreted as an rclone option or another remote.
fn validate_remote(remote: &str) -> Result<String, String> {
    let r = remote.trim();
    let Some(name) = r.strip_suffix(':') else {
        return Err(format!("rclone 원격 형식이 올바르지 않아요: {remote} (예: gdrive:)"));
    };
    if name.is_empty()
        || name.starts_with('-')
        || name.starts_with('.')
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " ._-".contains(c))
    {
        return Err(format!("rclone 원격 이름이 올바르지 않아요: {remote}"));
    }
    Ok(format!("{name}:"))
}
fn validate_remote_path(path: &str) -> Result<String, String> {
    let p = path.trim();
    if p.chars().any(|c| c.is_control()) {
        return Err("원격 경로에 제어 문자가 있어요".into());
    }
    if p.split('/').any(|seg| seg == "..") {
        return Err("원격 경로에 .. 를 쓸 수 없어요".into());
    }
    Ok(p.trim_start_matches('/').to_string())
}
fn rc_target(remote: &str, path: &str) -> Result<String, String> {
    Ok(format!(
        "{}{}",
        validate_remote(remote)?,
        validate_remote_path(path)?
    ))
}
fn clamp_transfers(n: u32) -> u32 {
    n.clamp(1, 32)
}
fn run_rc(args: &[&str]) -> Result<String, String> {
    let out = Command::new("rclone")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("rclone 실행 실패: {e} (rclone 설치 확인)"))?;
    let s = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() {
        Ok(s)
    } else {
        Err(format!("{}{}", s, String::from_utf8_lossy(&out.stderr)))
    }
}
#[tauri::command]
pub fn rc_version() -> Result<String, String> {
    run_rc(&["version"])
}
#[tauri::command]
pub fn rc_remotes() -> Result<Vec<String>, String> {
    Ok(run_rc(&["listremotes"])?
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect())
}
#[tauri::command(async)]
pub fn rc_lsd(remote: String, path: String) -> Result<String, String> {
    let target = rc_target(&remote, &path)?;
    run_rc(&["lsd", &target])
}
#[tauri::command(async)]
pub fn rc_mkdir(remote: String, path: String) -> Result<String, String> {
    if path.trim().trim_matches('/').is_empty() {
        return Err("폴더 이름 확인".into());
    }
    let target = rc_target(&remote, &path)?;
    run_rc(&["mkdir", &target]).map(|_| "만들었어요".into())
}
#[tauri::command(async)]
pub fn rc_mount(remote: String, path: String, mountpoint: String) -> Result<String, String> {
    let target = rc_target(&remote, &path)?;
    let mp = expand_home(&mountpoint);
    if mountpoint.trim().is_empty()
        || mp == std::path::Path::new("/")
        || mp == explorer_core::home_dir()
    {
        return Err("마운트 위치가 올바르지 않아요 (홈/루트 자체는 안 돼요)".into());
    }
    std::fs::create_dir_all(&mp).map_err(|e| e.to_string())?;
    let mp_s = mp.to_string_lossy().into_owned();
    run_rc(&[
        "mount",
        &target,
        &mp_s,
        "--daemon",
        "--vfs-cache-mode",
        "writes",
    ])
    .map(|_| format!("마운트했어요: {mp_s}"))
}
#[tauri::command(async)]
pub fn rc_unmount(mountpoint: String) -> Result<String, String> {
    let mp = expand_home(&mountpoint);
    if mountpoint.trim().is_empty()
        || !mp.is_absolute()
        || mp == std::path::Path::new("/")
        || mp == explorer_core::home_dir()
    {
        return Err("마운트 해제 위치가 올바르지 않아요".into());
    }
    let mp = mp.to_string_lossy().into_owned();
    let out = Command::new("fusermount")
        .args(["-u", "--", &mp])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok("마운트 해제했어요".into())
    } else {
        let out2 = Command::new("umount")
            .args(["--", &mp])
            .stdin(Stdio::null())
            .output()
            .map_err(|e| e.to_string())?;
        if out2.status.success() {
            Ok("마운트 해제했어요".into())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).into_owned())
        }
    }
}
#[tauri::command]
pub fn rc_mounts() -> Result<String, String> {
    let out = Command::new("mount").output().map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| l.contains("rclone") || l.contains("fuse"))
        .collect::<Vec<_>>()
        .join("\n"))
}
fn bookmarks_path() -> std::path::PathBuf {
    explorer_core::home_dir().join(".local/share/buffloexplorer/rclone-bookmarks.json")
}
#[tauri::command]
pub fn rc_bookmarks_load() -> Result<serde_json::Value, String> {
    let p = bookmarks_path();
    let text = match std::fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(serde_json::json!([]))
        }
        Err(e) => return Err(e.to_string()),
    };
    match serde_json::from_str::<serde_json::Value>(&text) {
        Ok(v) if v.is_array() => Ok(v),
        _ => {
            let mut bak = p.with_extension("json.bak");
            let mut n = 2;
            while bak.exists() {
                bak = p.with_extension(format!("json.bak{n}"));
                n += 1;
            }
            let _ = std::fs::rename(&p, &bak);
            Err(format!(
                "rclone 북마크 파일이 손상돼서 {} 로 보관했어요",
                bak.display()
            ))
        }
    }
}
#[tauri::command]
pub fn rc_bookmarks_save(items: serde_json::Value) -> Result<(), String> {
    if !items.is_array() {
        return Err("rclone 북마크 목록 형식이 잘못됐어요 (배열이어야 해요)".into());
    }
    let p = bookmarks_path();
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(&items).map_err(|e| e.to_string())?;
    let _: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let tmp = p.with_extension(format!(
        "json.{}-{}.tmp",
        std::process::id(),
        SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::write(&tmp, text).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })?;
    std::fs::rename(&tmp, &p).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}
#[tauri::command]
pub fn rc_upload(
    state: tauri::State<RcState>,
    src: String,
    remote: String,
    path: String,
    dry_run: bool,
    mode: String,
    transfers: u32,
    checkers: u32,
) -> Result<String, String> {
    let verb = match mode.as_str() {
        "copy" => "copy",
        "sync" => "sync",
        _ => return Err(format!("복사 방식 확인: {mode} (copy 또는 sync)")),
    };
    // Sync deletes everything at the destination not in the source:
    // syncing to the remote root (empty path) is refused outright.
    if verb == "sync" && path.trim().trim_matches('/').is_empty() {
        return Err(
            "원격 루트로는 동기화(sync)할 수 없어요. 대상 폴더를 지정하세요 (루트의 다른 파일이 삭제돼요)"
                .into(),
        );
    }
    let src_path = expand_home(&src);
    if src.trim().is_empty() || !src_path.exists() {
        return Err(format!("원본이 없어요: {}", src_path.display()));
    }
    let target = rc_target(&remote, &path)?;
    let mut args = vec![
        verb.to_string(),
        src_path.to_string_lossy().into_owned(),
        target,
        "--transfers".into(),
        clamp_transfers(transfers).to_string(),
        "--checkers".into(),
        clamp_transfers(checkers).to_string(),
        "--retries".into(),
        "12".into(),
        "--stats".into(),
        "2s".into(),
        "-v".into(),
    ];
    if dry_run {
        args.push("--dry-run".into());
    }
    // v28: never replace a running child (the dropped Child would be
    // orphaned/zombie), and never pipe output nobody reads — rclone
    // --stats would fill the pipe buffer and block forever. Only the
    // exit status is used here, so output goes to null.
    {
        let mut inner = state.0.lock().unwrap();
        if let Some(c) = inner.child.as_mut() {
            match c.try_wait() {
                Ok(None) => return Err("다른 rclone 전송이 실행 중이에요. 끝나거나 중지한 뒤 다시 하세요.".into()),
                Ok(Some(s)) => {
                    inner.last = Some(format!("끝났어요: {s}"));
                    inner.child = None;
                }
                Err(_) => inner.child = None,
            }
        }
    }
    let child = Command::new("rclone")
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("rclone 실행 실패: {e}"))?;
    {
        let mut inner = state.0.lock().unwrap();
        inner.child = Some(child);
        inner.last = None;
    }
    Ok(if dry_run {
        "사전 테스트 시작했어요 (실제 복사 없음)".into()
    } else if verb == "sync" {
        "동기화 시작했어요 (원격에만 있는 파일은 삭제돼요)".into()
    } else {
        "복사 시작했어요".into()
    })
}
#[tauri::command]
pub fn rc_upload_status(state: tauri::State<RcState>) -> Result<String, String> {
    let mut inner = state.0.lock().unwrap();
    if let Some(c) = inner.child.as_mut() {
        match c.try_wait() {
            Ok(Some(s)) => {
                // Record the result and KEEP it: later polls return
                // the same outcome instead of "실행 중 아님".
                let msg = format!("끝났어요: {s}");
                inner.child = None;
                inner.last = Some(msg.clone());
                return Ok(msg);
            }
            Ok(None) => return Ok("전송 중".into()),
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(inner
        .last
        .clone()
        .unwrap_or_else(|| "실행 중 아님".into()))
}
#[tauri::command]
pub fn rc_upload_stop(state: tauri::State<RcState>) -> Result<String, String> {
    let mut inner = state.0.lock().unwrap();
    if let Some(mut c) = inner.child.take() {
        let _ = c.kill();
        let _ = c.wait(); // reap, no zombie
        inner.last = Some("중지했어요".into());
        Ok("중지했어요".into())
    } else {
        Ok(inner
            .last
            .clone()
            .unwrap_or_else(|| "실행 중 아님".into()))
    }
}
#[tauri::command(async)]
pub fn rc_check(src: String, remote: String, path: String) -> Result<String, String> {
    let src_path = expand_home(&src);
    if src.trim().is_empty() || !src_path.exists() {
        return Err(format!("원본이 없어요: {}", src_path.display()));
    }
    let target = rc_target(&remote, &path)?;
    run_rc(&["check", &src_path.to_string_lossy(), &target, "--one-way"])
}
#[tauri::command(async)]
pub fn rc_test_write(remote: String, path: String) -> Result<String, String> {
    let name = format!("bufflo-test-{}.txt", std::process::id());
    let tmp = std::env::temp_dir().join(&name);
    std::fs::write(&tmp, b"bufflo rclone write test").map_err(|e| e.to_string())?;
    let target = rc_target(&remote, &path)?;
    let r = run_rc(&[
        "copyto",
        &tmp.to_string_lossy(),
        &format!("{}/{}", target.trim_end_matches('/'), name),
    ]);
    let _ = std::fs::remove_file(&tmp);
    r?;
    run_rc(&[
        "deletefile",
        &format!("{}/{}", target.trim_end_matches('/'), name),
    ])?;
    Ok("쓰기 권한 확인했어요 (임시 파일 올리고 지웠어요)".into())
}
// ---- treesize: folder size tree, manual rescan ----
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct SizeNode {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub is_dir: bool,
    pub children: Vec<SizeNode>,
}
// Full size at every depth (v22): the old depth>=3 branch returned
// size 0, so deep folders and every % derived from them were wrong.
// Children are only materialised to depth 8; below that we still
// walk for the real size. Symlinks are not followed.
//
// v26: WHY the first TreeSize open was so slow — treesize_scan was a
// plain synchronous Tauri command that recursively walked the WHOLE
// tree (every file, every depth) before returning anything, so the
// tab sat on "스캔 중…" with no progress, no cancel and no partial
// result until the entire disk walk finished. Now the scan runs on
// a background thread, reports progress (files/dirs/bytes + current
// path), can be cancelled, publishes each finished top-level child
// as a partial result, and the finished tree is cached on disk so
// reopening shows the previous result instantly (manual rescan).
#[derive(Default)]
struct ScanCtx {
    cancel: AtomicBool,
    files: AtomicU64,
    dirs: AtomicU64,
    bytes: AtomicU64,
    errors: AtomicU64,
    current: Mutex<String>,
}
impl ScanCtx {
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
    fn note_current(&self, p: &std::path::Path) {
        // Cheap throttle: only the dir walk updates this, and only
        // when the counter crosses a multiple of 256.
        if self.dirs.load(Ordering::Relaxed) % 256 == 0 {
            if let Ok(mut c) = self.current.lock() {
                *c = p.to_string_lossy().into_owned();
            }
        }
    }
}
fn walk_size_ctx(p: &std::path::Path, ctx: &ScanCtx) -> u64 {
    if ctx.cancelled() {
        return 0;
    }
    let md = std::fs::symlink_metadata(p);
    let is_dir = md.as_ref().map(|m| m.is_dir()).unwrap_or(false);
    if !is_dir {
        let n = md.map(|m| m.len()).unwrap_or(0);
        ctx.files.fetch_add(1, Ordering::Relaxed);
        ctx.bytes.fetch_add(n, Ordering::Relaxed);
        return n;
    }
    ctx.dirs.fetch_add(1, Ordering::Relaxed);
    ctx.note_current(p);
    let mut total = 0u64;
    match std::fs::read_dir(p) {
        Ok(rd) => {
            for e in rd.flatten() {
                if ctx.cancelled() {
                    break;
                }
                total = total.saturating_add(walk_size_ctx(&e.path(), ctx));
            }
        }
        Err(_) => {
            ctx.errors.fetch_add(1, Ordering::Relaxed);
        }
    }
    total
}
fn dir_size_ctx(p: &std::path::Path, depth: u32, ctx: &ScanCtx) -> SizeNode {
    let name = p
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.to_string_lossy().into_owned());
    let md = std::fs::symlink_metadata(p);
    let is_dir = md.as_ref().map(|m| m.is_dir()).unwrap_or(false);
    if !is_dir {
        let n = md.map(|m| m.len()).unwrap_or(0);
        ctx.files.fetch_add(1, Ordering::Relaxed);
        ctx.bytes.fetch_add(n, Ordering::Relaxed);
        return SizeNode {
            name,
            path: p.to_string_lossy().into_owned(),
            size: n,
            is_dir: false,
            children: vec![],
        };
    }
    if depth >= 8 {
        return SizeNode {
            name,
            path: p.to_string_lossy().into_owned(),
            size: walk_size_ctx(p, ctx),
            is_dir: true,
            children: vec![],
        };
    }
    ctx.dirs.fetch_add(1, Ordering::Relaxed);
    ctx.note_current(p);
    let mut children = Vec::new();
    let mut total = 0u64;
    match std::fs::read_dir(p) {
        Ok(rd) => {
            for e in rd.flatten() {
                if ctx.cancelled() {
                    break;
                }
                let child = dir_size_ctx(&e.path(), depth + 1, ctx);
                total = total.saturating_add(child.size);
                children.push(child);
            }
        }
        Err(_) => {
            ctx.errors.fetch_add(1, Ordering::Relaxed);
        }
    }
    children.sort_by(|a, b| b.size.cmp(&a.size));
    children.truncate(200);
    SizeNode {
        name,
        path: p.to_string_lossy().into_owned(),
        size: total,
        is_dir: true,
        children,
    }
}
fn walk_size(p: &std::path::Path) -> u64 {
    walk_size_ctx(p, &ScanCtx::default())
}
fn dir_size(p: &std::path::Path, depth: u32) -> SizeNode {
    dir_size_ctx(p, depth, &ScanCtx::default())
}
#[cfg(test)]
mod treesize_tests {
    use super::*;
    #[test]
    fn deep_folder_size_and_child_sum() {
        let base = std::env::temp_dir().join(format!("bufflo-ts22-{}", std::process::id()));
        let deep = base.join("a/b/c/d/e");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join("big.bin"), vec![0u8; 700]).unwrap();
        std::fs::write(base.join("small.bin"), vec![0u8; 300]).unwrap();
        let root = dir_size(&base, 0);
        assert_eq!(root.size, 1000);
        let child_sum: u64 = root.children.iter().map(|c| c.size).sum();
        assert!(child_sum <= root.size);
        assert_eq!(child_sum, 1000);
        std::fs::remove_dir_all(&base).ok();
    }
    #[test]
    fn path_size_counts_files_and_dirs() {
        let base = std::env::temp_dir().join(format!("bufflo-ps26-{}", std::process::id()));
        let sub = base.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("a.bin"), vec![0u8; 400]).unwrap();
        std::fs::write(base.join("b.bin"), vec![0u8; 600]).unwrap();
        let ctx = ScanCtx::default();
        let st = path_size_stats(&base, &ctx);
        assert_eq!(st.size, 1000);
        assert_eq!(st.files, 2);
        assert_eq!(st.dirs, 2); // base + sub
        assert!(st.is_dir);
        std::fs::remove_dir_all(&base).ok();
    }
    #[test]
    fn cancelled_scan_stops() {
        let base = std::env::temp_dir().join(format!("bufflo-ps26c-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(base.join("a.bin"), vec![0u8; 10]).unwrap();
        let ctx = ScanCtx::default();
        ctx.cancel.store(true, Ordering::Relaxed);
        assert_eq!(walk_size_ctx(&base, &ctx), 0);
        std::fs::remove_dir_all(&base).ok();
    }
    #[test]
    fn cache_key_is_stable_and_path_specific() {
        assert_eq!(cache_key("/home/z"), cache_key("/home/z"));
        assert_ne!(cache_key("/home/z"), cache_key("/home/z/a"));
    }
}
#[tauri::command(async)]
pub fn treesize_scan(path: String) -> Result<SizeNode, String> {
    let p = expand_home(&path);
    if path.trim().is_empty() || !p.exists() {
        return Err("경로가 없어요".into());
    }
    Ok(dir_size(&p, 0))
}

// ---- v26: background size jobs (TreeSize scan + single path size) ----
#[derive(serde::Serialize, Clone, Default)]
pub struct PathSize {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
    pub files: u64,
    pub dirs: u64,
    pub errors: u64,
    pub cached: bool,
}
fn path_size_stats(p: &std::path::Path, ctx: &ScanCtx) -> PathSize {
    let md = std::fs::symlink_metadata(p);
    let is_dir = md.as_ref().map(|m| m.is_dir()).unwrap_or(false);
    let size = if is_dir {
        walk_size_ctx(p, ctx)
    } else {
        let n = md.map(|m| m.len()).unwrap_or(0);
        ctx.files.fetch_add(1, Ordering::Relaxed);
        ctx.bytes.fetch_add(n, Ordering::Relaxed);
        n
    };
    PathSize {
        path: p.to_string_lossy().into_owned(),
        name: p
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| p.to_string_lossy().into_owned()),
        size,
        is_dir,
        files: ctx.files.load(Ordering::Relaxed),
        dirs: ctx.dirs.load(Ordering::Relaxed),
        errors: ctx.errors.load(Ordering::Relaxed),
        cached: false,
    }
}
struct SizeJob {
    ctx: Arc<ScanCtx>,
    kind: &'static str,   // "treesize" | "path"
    state: Mutex<String>, // running | done | cancelled | error
    error: Mutex<String>,
    partial: Mutex<Option<SizeNode>>,
    result: Mutex<Option<SizeNode>>,
    path_result: Mutex<Option<PathSize>>,
}
#[derive(Default)]
pub struct SizeJobs {
    jobs: Mutex<HashMap<String, Arc<SizeJob>>>,
    // path -> (finished stats, unix secs). Same folder hovered again
    // answers instantly; entries older than 10 min are recomputed.
    cache: Arc<Mutex<HashMap<String, (PathSize, u64)>>>,
}
fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
fn new_job(state: &SizeJobs, kind: &'static str) -> (String, Arc<SizeJob>) {
    // v28: monotonic sequence — two jobs in the same millisecond must
    // not collide and overwrite each other in the map.
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let id = format!(
        "size-{}-{}-{}",
        std::process::id(),
        now_secs() * 1000
            + (std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_millis() as u64)
                .unwrap_or(0)),
        SEQ.fetch_add(1, Ordering::Relaxed)
    );
    let job = Arc::new(SizeJob {
        ctx: Arc::new(ScanCtx::default()),
        kind,
        state: Mutex::new("running".into()),
        error: Mutex::new(String::new()),
        partial: Mutex::new(None),
        result: Mutex::new(None),
        path_result: Mutex::new(None),
    });
    let mut map = state.jobs.lock().unwrap();
    // Keep the map small: drop finished jobs beyond the newest few.
    if map.len() > 24 {
        map.retain(|_, j| *j.state.lock().unwrap() == "running");
    }
    map.insert(id.clone(), job.clone());
    (id, job)
}
fn cache_key(path: &str) -> String {
    // FNV-1a; only a cache file name, not a security hash.
    let mut h: u64 = 0xcbf29ce484222325;
    for b in path.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}
fn treesize_cache_file(path: &str) -> std::path::PathBuf {
    explorer_core::home_dir()
        .join(".local/share/buffloexplorer/treesize-cache")
        .join(format!("{}.json", cache_key(path)))
}
#[derive(serde::Serialize, serde::Deserialize)]
struct TreeCache {
    path: String,
    saved_at: u64,
    root: SizeNode,
}
/// Previous scan result for instant display; None if never scanned.
/// The UI shows this first and only rescans on the manual button.
#[tauri::command]
pub fn treesize_cache_load(path: String) -> Option<serde_json::Value> {
    let path = expand_home(&path).to_string_lossy().into_owned();
    let text = std::fs::read_to_string(treesize_cache_file(&path)).ok()?;
    let cache: TreeCache = serde_json::from_str(&text).ok()?;
    if cache.path != path {
        return None;
    }
    Some(serde_json::json!({
        "saved_at": cache.saved_at,
        "root": serde_json::to_value(&cache.root).ok()?,
    }))
}
fn treesize_cache_save(path: &str, root: &SizeNode) {
    let file = treesize_cache_file(path);
    if let Some(parent) = file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let cache = TreeCache {
        path: path.to_string(),
        saved_at: now_secs(),
        root: root.clone(),
    };
    if let Ok(text) = serde_json::to_string(&cache) {
        let _ = std::fs::write(&file, text);
    }
}
/// Start a background TreeSize scan. Returns a job id immediately;
/// poll treesize_scan_status. Top-level children are scanned one by
/// one and published as `partial` so the UI fills in progressively.
#[tauri::command]
pub fn treesize_scan_start(state: tauri::State<SizeJobs>, path: String) -> Result<String, String> {
    let p = expand_home(&path);
    let path = p.to_string_lossy().into_owned();
    if !p.exists() {
        return Err("경로가 없어요".into());
    }
    let (id, job) = new_job(&state, "treesize");
    std::thread::spawn(move || {
        let ctx = job.ctx.clone();
        let root = if p.is_dir() {
            // Scan top-level children one by one for partial results.
            let name = p
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.to_string_lossy().into_owned());
            ctx.dirs.fetch_add(1, Ordering::Relaxed);
            let mut children: Vec<SizeNode> = Vec::new();
            let mut total = 0u64;
            match std::fs::read_dir(&p) {
                Ok(rd) => {
                    let entries: Vec<_> = rd.flatten().collect();
                    let mut last_partial = std::time::Instant::now()
                        - std::time::Duration::from_millis(300);
                    for e in entries {
                        if ctx.cancelled() {
                            break;
                        }
                        let child = dir_size_ctx(&e.path(), 1, &ctx);
                        total = total.saturating_add(child.size);
                        children.push(child);
                        // v28: cloning+sorting all children per child is
                        // O(n^2) on huge top levels; publish at most
                        // every 250ms (UI polls at 300ms anyway).
                        if last_partial.elapsed() < std::time::Duration::from_millis(250) {
                            continue;
                        }
                        last_partial = std::time::Instant::now();
                        let mut partial_children = children.clone();
                        partial_children.sort_by(|a, b| b.size.cmp(&a.size));
                        partial_children.truncate(200);
                        *job.partial.lock().unwrap() = Some(SizeNode {
                            name: name.clone(),
                            path: p.to_string_lossy().into_owned(),
                            size: total,
                            is_dir: true,
                            children: partial_children,
                        });
                    }
                }
                Err(e) => {
                    *job.error.lock().unwrap() = e.to_string();
                    *job.state.lock().unwrap() = "error".into();
                    return;
                }
            }
            children.sort_by(|a, b| b.size.cmp(&a.size));
            children.truncate(200);
            SizeNode {
                name,
                path: p.to_string_lossy().into_owned(),
                size: total,
                is_dir: true,
                children,
            }
        } else {
            dir_size_ctx(&p, 0, &ctx)
        };
        if ctx.cancelled() {
            *job.state.lock().unwrap() = "cancelled".into();
            return;
        }
        treesize_cache_save(&path, &root);
        *job.result.lock().unwrap() = Some(root);
        *job.state.lock().unwrap() = "done".into();
    });
    Ok(id)
}
#[derive(serde::Serialize)]
pub struct SizeJobStatus {
    pub state: String,
    pub kind: String,
    pub files: u64,
    pub dirs: u64,
    pub bytes: u64,
    pub errors: u64,
    pub current: String,
    pub error: String,
    pub partial: Option<SizeNode>,
    pub result: Option<SizeNode>,
    pub path_result: Option<PathSize>,
}
fn job_status(job: &SizeJob) -> SizeJobStatus {
    SizeJobStatus {
        state: job.state.lock().unwrap().clone(),
        kind: job.kind.to_string(),
        files: job.ctx.files.load(Ordering::Relaxed),
        dirs: job.ctx.dirs.load(Ordering::Relaxed),
        bytes: job.ctx.bytes.load(Ordering::Relaxed),
        errors: job.ctx.errors.load(Ordering::Relaxed),
        current: job.ctx.current.lock().unwrap().clone(),
        error: job.error.lock().unwrap().clone(),
        partial: job.partial.lock().unwrap().clone(),
        result: job.result.lock().unwrap().clone(),
        path_result: job.path_result.lock().unwrap().clone(),
    }
}
#[tauri::command]
pub fn size_job_status(
    state: tauri::State<SizeJobs>,
    job_id: String,
) -> Result<SizeJobStatus, String> {
    let job = state
        .jobs
        .lock()
        .unwrap()
        .get(&job_id)
        .cloned()
        .ok_or_else(|| "작업이 없어요".to_string())?;
    Ok(job_status(&job))
}
#[tauri::command]
pub fn size_job_cancel(state: tauri::State<SizeJobs>, job_id: String) -> Result<(), String> {
    if let Some(job) = state.jobs.lock().unwrap().get(&job_id) {
        job.ctx.cancel.store(true, Ordering::Relaxed);
    }
    Ok(())
}
/// Background size of one file/folder (hover + right-click 크기 보기).
/// Cached results (<10 min) return as an already-done job.
#[tauri::command]
pub fn path_size_start(state: tauri::State<SizeJobs>, path: String) -> Result<String, String> {
    let p = expand_home(&path);
    let path = p.to_string_lossy().into_owned();
    if !p.exists() {
        return Err("경로가 없어요".into());
    }
    let (id, job) = new_job(&state, "path");
    {
        let cache = state.cache.lock().unwrap();
        if let Some((stats, at)) = cache.get(&path) {
            if now_secs().saturating_sub(*at) < 600 {
                let mut hit = stats.clone();
                hit.cached = true;
                job.ctx.files.store(hit.files, Ordering::Relaxed);
                job.ctx.dirs.store(hit.dirs, Ordering::Relaxed);
                job.ctx.bytes.store(hit.size, Ordering::Relaxed);
                *job.path_result.lock().unwrap() = Some(hit);
                *job.state.lock().unwrap() = "done".into();
                return Ok(id);
            }
        }
    }
    let cache = state.cache.clone();
    std::thread::spawn(move || {
        let stats = path_size_stats(&p, &job.ctx);
        if job.ctx.cancelled() {
            *job.state.lock().unwrap() = "cancelled".into();
            return;
        }
        {
            let mut cache = cache.lock().unwrap();
            // v28: cap + drop expired entries (was unbounded).
            let now = now_secs();
            cache.retain(|_, (_, at)| now.saturating_sub(*at) < 600);
            if cache.len() >= 300 {
                if let Some(old) = cache.keys().next().cloned() {
                    cache.remove(&old);
                }
            }
            cache.insert(path.clone(), (stats.clone(), now));
        }
        *job.path_result.lock().unwrap() = Some(stats);
        *job.state.lock().unwrap() = "done".into();
    });
    Ok(id)
}

// ---- v19: rclone list in pane + drag copy/download between panes ----
#[derive(serde::Serialize)]
pub struct RcEntry {
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
    pub modified: String,
}
fn rc_join(remote: &str, path: &str, name: &str) -> Result<String, String> {
    if name.trim().is_empty()
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.contains('\\')
        || name.chars().any(|c| c.is_control())
    {
        return Err(format!("이름 확인: {name}"));
    }
    let base = rc_target(remote, path)?;
    Ok(format!("{}/{}", base.trim_end_matches('/'), name))
}
#[tauri::command(async)]
pub fn rc_ls(remote: String, path: String) -> Result<Vec<RcEntry>, String> {
    let target = rc_target(&remote, &path)?;
    let out = run_rc(&["lsjson", &target])?;
    let v: serde_json::Value =
        serde_json::from_str(&out).map_err(|e| format!("rclone 목록 해석 실패: {e}"))?;
    let mut entries: Vec<RcEntry> = v
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|e| {
                    Some(RcEntry {
                        name: e.get("Name")?.as_str()?.to_string(),
                        size: e.get("Size").and_then(|s| s.as_u64()).unwrap_or(0),
                        is_dir: e.get("IsDir").and_then(|s| s.as_bool()).unwrap_or(false),
                        modified: e
                            .get("ModTime")
                            .and_then(|s| s.as_str())
                            .unwrap_or("")
                            .to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.cmp(&b.name)));
    Ok(entries)
}
/// Local paths dropped on an rclone pane: copy (or move) each into
/// remote:path, keeping the file/folder name.
#[tauri::command(async)]
pub fn rc_copy_paths(
    paths: Vec<String>,
    remote: String,
    path: String,
    mv: bool,
) -> Result<String, String> {
    if paths.is_empty() {
        return Err("복사할 파일이 없어요".into());
    }
    // Validate everything before copying anything.
    validate_remote(&remote)?;
    validate_remote_path(&path)?;
    for p in &paths {
        let src = expand_home(p);
        if !src.exists() {
            return Err(format!("원본이 없어요: {}", src.display()));
        }
    }
    let mut done = Vec::new();
    for p in &paths {
        let src = expand_home(p);
        let name = src
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .ok_or_else(|| format!("경로 확인: {p}"))?;
        let dst = rc_join(&remote, &path, &name)?;
        let verb = if src.is_dir() {
            if mv {
                "move"
            } else {
                "copy"
            }
        } else if mv {
            "moveto"
        } else {
            "copyto"
        };
        run_rc(&[verb, &src.to_string_lossy(), &dst])?;
        done.push(name);
    }
    Ok(format!(
        "rclone {} 완료: {}개 → {}{}",
        if mv { "이동" } else { "복사" },
        done.len(),
        remote,
        path
    ))
}
/// rclone rows dropped on a local pane: download each name from
/// remote:path into local_dir, keeping the name.
#[tauri::command(async)]
pub fn rc_download_paths(
    names: Vec<String>,
    remote: String,
    path: String,
    local_dir: String,
    mv: bool,
) -> Result<String, String> {
    if names.is_empty() {
        return Err("다운로드할 파일이 없어요".into());
    }
    let local = expand_home(&local_dir);
    if !local.is_dir() {
        return Err(format!("내 폴더가 없어요: {local_dir}"));
    }
    for name in &names {
        rc_join(&remote, &path, name)?; // validate all names first
    }
    let mut done = Vec::new();
    for name in &names {
        let src = rc_join(&remote, &path, name)?;
        let dst = local.join(name);
        // lsjson told us is_dir on the JS side only via the row; rclone
        // copyto works for files, copy for folders. Try file first,
        // fall back to folder copy into dst.
        let file_verb = if mv { "moveto" } else { "copyto" };
        let dir_verb = if mv { "move" } else { "copy" };
        if run_rc(&[file_verb, &src, &dst.to_string_lossy()]).is_err() {
            // Remove a partial file so the folder copy can proceed.
            if dst.is_file() {
                let _ = std::fs::remove_file(&dst);
            }
            std::fs::create_dir_all(&dst).map_err(|e| e.to_string())?;
            run_rc(&[dir_verb, &src, &dst.to_string_lossy()])?;
        }
        done.push(name.clone());
    }
    Ok(format!(
        "rclone 다운로드 완료: {}개 → {}",
        done.len(),
        local_dir
    ))
}

// ---- v27: rclone copy/download jobs with progress + cancel ----
// Bufflo: dropping on an rclone folder copied silently. These run
// rclone with --stats and stream percent/speed to the popup, and the
// cancel button kills the rclone child.
pub struct RcJobSlot {
    child: Option<Child>,
    cancelled: bool,
}
#[derive(Default)]
pub struct RcJobs(pub Mutex<HashMap<String, Arc<Mutex<RcJobSlot>>>>);

#[tauri::command]
pub fn rc_job_cancel(state: tauri::State<RcJobs>, job_id: String) {
    if let Some(slot) = state.0.lock().unwrap().get(&job_id).cloned() {
        let mut guard = slot.lock().unwrap();
        // Flag first: a cancel landing before spawn (or between
        // files of a multi-file job) is not lost.
        guard.cancelled = true;
        if let Some(mut child) = guard.child.take() {
            let _ = child.kill();
            let _ = child.wait(); // reap, no zombie
        }
    }
}
fn rc_job_slot(jobs: &RcJobs, job_id: &str) -> Arc<Mutex<RcJobSlot>> {
    jobs.0
        .lock()
        .unwrap()
        .entry(job_id.to_string())
        .or_insert_with(|| {
            Arc::new(Mutex::new(RcJobSlot {
                child: None,
                cancelled: false,
            }))
        })
        .clone()
}
fn rc_job_finish(jobs: &RcJobs, job_id: &str) {
    jobs.0.lock().unwrap().remove(job_id);
}

fn parse_rc_percent(line: &str) -> Option<u64> {
    // "Transferred: 1.234 MiB / 10 MiB, 12%, 1.2 MiB/s, ETA 7s"
    let idx = line.find('%')?;
    let before = &line[..idx];
    let num: String = before.chars().rev().take_while(|c| c.is_ascii_digit()).collect();
    if num.is_empty() { return None; }
    num.chars().rev().collect::<String>().parse().ok()
}

fn run_rc_progress(
    app: &tauri::AppHandle,
    jobs: &RcJobs,
    job_id: &str,
    args: &[&str],
    base_pct: u64,
    span_pct: u64,
    label: &str,
) -> Result<String, String> {
    use std::io::BufRead;
    use tauri::Emitter;
    // Register the slot BEFORE spawning so cancel can always find it.
    let slot = rc_job_slot(jobs, job_id);
    if slot.lock().unwrap().cancelled {
        rc_job_finish(jobs, job_id);
        return Err("취소했어요".into());
    }
    let mut full: Vec<&str> = args.to_vec();
    full.extend(["--stats", "1s", "--stats-one-line", "-v"]);
    let mut child = Command::new("rclone")
        .args(&full)
        .stdin(Stdio::null())
        .stdout(Stdio::null()) // unread pipe can block rclone
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("rclone 실행 실패: {e} (rclone 설치 확인)"))?;
    let stderr = child.stderr.take();
    {
        let mut guard = slot.lock().unwrap();
        if guard.cancelled {
            drop(guard);
            let _ = child.kill();
            let _ = child.wait();
            rc_job_finish(jobs, job_id);
            return Err("취소했어요".into());
        }
        guard.child = Some(child);
    }
    let mut tail: Vec<String> = Vec::new();
    if let Some(err) = stderr {
        // read_until + lossy: lines() would end the stream at the
        // first non-UTF8 byte in a file name.
        let mut reader = std::io::BufReader::new(err);
        let mut buf: Vec<u8> = Vec::new();
        loop {
            buf.clear();
            match reader.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let line = String::from_utf8_lossy(&buf)
                        .trim_end_matches(['\n', '\r'])
                        .to_string();
                    if let Some(pct) = parse_rc_percent(&line) {
                        let overall = base_pct + span_pct * pct.min(100) / 100;
                        let _ = app.emit("job-progress", serde_json::json!({
                            "jobId": job_id, "done": overall, "total": 100,
                            "name": format!("{label} · {}", line.trim())
                        }));
                    }
                    tail.push(line);
                    if tail.len() > 12 { tail.remove(0); }
                }
            }
        }
    }
    let status = {
        let mut guard = slot.lock().unwrap();
        if guard.cancelled {
            rc_job_finish(jobs, job_id);
            return Err("취소했어요".into());
        }
        match guard.child.as_mut() {
            Some(c) => {
                let st = c.wait().map_err(|e| e.to_string())?;
                guard.child = None; // keep slot+flag for the next file
                st
            }
            None => {
                rc_job_finish(jobs, job_id);
                return Err("취소했어요".into());
            }
        }
    };
    if status.success() {
        Ok(tail.join("\n"))
    } else if status.code().is_none() {
        Err("취소했어요".into())
    } else {
        Err(format!("rclone 실패 ({status})\n{}", tail.join("\n")))
    }
}

#[tauri::command]
pub async fn rc_copy_paths_job(
    app: tauri::AppHandle,
    state: tauri::State<'_, RcJobs>,
    job_id: String,
    paths: Vec<String>,
    remote: String,
    path: String,
    mv: bool,
) -> Result<String, String> {
    if paths.is_empty() {
        return Err("복사할 파일이 없어요".into());
    }
    validate_remote(&remote)?;
    validate_remote_path(&path)?;
    for p in &paths {
        let src = expand_home(p);
        if !src.exists() {
            return Err(format!("원본이 없어요: {}", src.display()));
        }
    }
    let _slot = rc_job_slot(&state, &job_id); // register before any spawn
    let result = (|| -> Result<String, String> {
        let n = paths.len() as u64;
        let mut done = Vec::new();
        for (i, p) in paths.iter().enumerate() {
            let src = expand_home(p);
            let name = src.file_name().map(|s| s.to_string_lossy().into_owned())
                .ok_or_else(|| format!("경로 확인: {p}"))?;
            let dst = rc_join(&remote, &path, &name)?;
            let verb = if src.is_dir() {
                if mv { "move" } else { "copy" }
            } else if mv { "moveto" } else { "copyto" };
            run_rc_progress(&app, &state, &job_id,
                &[verb, &src.to_string_lossy(), &dst],
                i as u64 * 100 / n, 100 / n, &name)?;
            done.push(name);
        }
        Ok(format!("rclone {} 완료: {}개 → {}{}",
            if mv { "이동" } else { "복사" }, done.len(), remote, path))
    })();
    rc_job_finish(&state, &job_id);
    result
}

#[tauri::command]
pub async fn rc_download_paths_job(
    app: tauri::AppHandle,
    state: tauri::State<'_, RcJobs>,
    job_id: String,
    names: Vec<String>,
    remote: String,
    path: String,
    local_dir: String,
    mv: bool,
) -> Result<String, String> {
    if names.is_empty() {
        return Err("다운로드할 파일이 없어요".into());
    }
    let local = expand_home(&local_dir);
    if !local.is_dir() {
        return Err(format!("내 폴더가 없어요: {local_dir}"));
    }
    for name in &names {
        rc_join(&remote, &path, name)?;
    }
    let _slot = rc_job_slot(&state, &job_id);
    let result = (|| -> Result<String, String> {
        let n = names.len() as u64;
        let mut done = Vec::new();
        for (i, name) in names.iter().enumerate() {
            let src = rc_join(&remote, &path, name)?;
            let dst = local.join(name);
            let dst_s = dst.to_string_lossy().into_owned();
            let file_verb = if mv { "moveto" } else { "copyto" };
            let dir_verb = if mv { "move" } else { "copy" };
            let base = i as u64 * 100 / n;
            let span = 100 / n;
            if let Err(e) = run_rc_progress(&app, &state, &job_id,
                &[file_verb, &src, &dst_s], base, span, name) {
                if e == "취소했어요" {
                    return Err(e);
                }
                if dst.is_file() {
                    let _ = std::fs::remove_file(&dst); // partial file
                }
                std::fs::create_dir_all(&dst).map_err(|e| e.to_string())?;
                run_rc_progress(&app, &state, &job_id,
                    &[dir_verb, &src, &dst_s], base, span, name)?;
            }
            done.push(name.clone());
        }
        Ok(format!("rclone 다운로드 완료: {}개 → {}", done.len(), local_dir))
    })();
    rc_job_finish(&state, &job_id);
    result
}

#[cfg(test)]
mod rc_validation_tests {
    use super::*;
    #[test]
    fn remote_format() {
        assert_eq!(validate_remote("gdrive:").unwrap(), "gdrive:");
        assert_eq!(validate_remote("my drive-1:").unwrap(), "my drive-1:");
        for bad in ["", "gdrive", ":path", "--config=/tmp/x:", "a:b:", "/tmp:", "-x:", "a/b:"] {
            assert!(validate_remote(bad).is_err(), "{bad}");
        }
        assert!(rc_target("gdrive:", "/a/b").is_ok());
        assert!(rc_target("gdrive:", "../etc").is_err());
        assert!(rc_target("gdrive", "a").is_err());
    }
    #[test]
    fn transfers_clamped() {
        assert_eq!(clamp_transfers(0), 1);
        assert_eq!(clamp_transfers(8), 8);
        assert_eq!(clamp_transfers(10_000), 32);
    }
}
