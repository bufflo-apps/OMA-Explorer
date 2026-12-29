// backup/restore + network drive, attached from original BuffloBox sources
// (bookmarks backup/restore, list_mounts SMB/NFS/rclone in treesize-explorer)
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;

fn expand(p: &str) -> PathBuf {
    if p == "~" {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home);
        }
    }
    if let Some(rest) = p.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(p)
}
/// Canonical form for comparisons: canonicalize when it exists, else
/// canonicalize the nearest existing ancestor and re-join the rest
/// (lexically resolving `.`/`..` in the remainder).
fn canon_or_abs(p: &Path) -> PathBuf {
    if let Ok(c) = std::fs::canonicalize(p) {
        return c;
    }
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("/"))
            .join(p)
    };
    let mut norm = PathBuf::new();
    for c in abs.components() {
        match c {
            std::path::Component::ParentDir => {
                norm.pop();
            }
            std::path::Component::CurDir => {}
            other => norm.push(other.as_os_str()),
        }
    }
    // Resolve symlinks in the existing prefix.
    let mut prefix = norm.clone();
    let mut rest: Vec<std::ffi::OsString> = Vec::new();
    loop {
        if let Ok(c) = std::fs::canonicalize(&prefix) {
            let mut out = c;
            for part in rest.iter().rev() {
                out.push(part);
            }
            return out;
        }
        match prefix.file_name() {
            Some(name) => {
                rest.push(name.to_os_string());
                prefix.pop();
            }
            None => return norm,
        }
    }
}
fn paths_overlap(a: &Path, b: &Path) -> bool {
    let (a, b) = (canon_or_abs(a), canon_or_abs(b));
    a.starts_with(&b) || b.starts_with(&a)
}
/// Restore/create target guard: non-empty, not `/`, not the home
/// folder itself, and not overlapping the source (restoring a folder
/// into itself or its parent would recurse/corrupt the backup).
fn validate_target(src: &Path, target_raw: &str, target: &Path) -> Result<(), String> {
    if target_raw.trim().is_empty() {
        return Err("대상 폴더를 먼저 지정하세요".into());
    }
    let canon = canon_or_abs(target);
    if canon == Path::new("/") {
        return Err("루트(/)에는 복원/백업할 수 없어요. 폴더를 지정하세요".into());
    }
    if let Some(home) = std::env::var_os("HOME") {
        if canon == canon_or_abs(&PathBuf::from(home)) {
            return Err("홈 폴더 자체에는 복원/백업할 수 없어요. 하위 폴더를 지정하세요".into());
        }
    }
    if paths_overlap(src, target) {
        return Err(format!(
            "원본과 대상이 겹쳐요: {} ↔ {}",
            src.display(),
            target.display()
        ));
    }
    Ok(())
}
fn stamp() -> String {
    let out = Command::new("date").arg("+%Y%m%d-%H%M%S").output();
    match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        Err(_) => "backup".into(),
    }
}
fn copy_tree(src: &Path, dst: &Path) -> Result<String, String> {
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    // rsync -a (no --delete: never deletes destination files)
    let rsync = Command::new("rsync")
        .args(["-a", "--info=stats1", "--"])
        .arg(format!("{}/", src.display()))
        .arg(format!("{}/", dst.display()))
        .stdin(std::process::Stdio::null())
        .output();
    match rsync {
        Ok(o) if o.status.success() => return Ok(String::from_utf8_lossy(&o.stdout).into_owned()),
        Ok(o) => {
            let e = String::from_utf8_lossy(&o.stderr).into_owned();
            if !e.contains("command not found") {
                return Err(e);
            }
        }
        Err(_) => {}
    }
    let o = Command::new("cp")
        .args(["-a", "--"])
        .arg(format!("{}/.", src.display()))
        .arg(dst)
        .output()
        .map_err(|e| e.to_string())?;
    if o.status.success() {
        Ok("cp -a 복사 완료".into())
    } else {
        Err(String::from_utf8_lossy(&o.stderr).into_owned())
    }
}

#[derive(Serialize)]
pub struct BackupInfo {
    pub path: String,
    pub name: String,
    pub modified: String,
}

#[tauri::command(async)]
pub fn backup_create(src: String, dest_dir: String) -> Result<String, String> {
    if src.trim().is_empty() {
        return Err("백업할 폴더를 먼저 지정하세요".into());
    }
    let srcp = expand(src.trim());
    if !srcp.is_dir() {
        return Err(format!("원본 폴더가 없어요: {}", srcp.display()));
    }
    let dest_base = expand(dest_dir.trim());
    let name = srcp
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "folder".into());
    let dst = dest_base.join(format!("{}-{}", name, stamp()));
    // Validate the final dated folder (dest_dir may legitimately be
    // the source's parent; the dated sibling must not overlap).
    validate_target(&srcp, &dest_dir, &dst)?;
    let log = copy_tree(&srcp, &dst)?;
    Ok(format!("백업했어요: {}\n{}", dst.display(), log))
}

#[tauri::command]
pub fn backup_list(dest_dir: String) -> Result<Vec<BackupInfo>, String> {
    let dir = expand(dest_dir.trim());
    let mut out = Vec::new();
    let rd = std::fs::read_dir(&dir).map_err(|e| format!("백업 폴더 읽기 실패: {e}"))?;
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            let modified = e
                .metadata()
                .and_then(|m| m.modified())
                .map(|t| format!("{:?}", t))
                .unwrap_or_default();
            out.push(BackupInfo {
                name: e.file_name().to_string_lossy().into_owned(),
                path: p.to_string_lossy().into_owned(),
                modified,
            });
        }
    }
    out.sort_by(|a, b| b.name.cmp(&a.name));
    Ok(out)
}

#[tauri::command(async)]
pub fn backup_restore(backup_path: String, target_dir: String) -> Result<String, String> {
    if backup_path.trim().is_empty() {
        return Err("백업 폴더를 먼저 지정하세요".into());
    }
    let srcp = expand(backup_path.trim());
    if !srcp.is_dir() {
        return Err(format!("백업 폴더가 없어요: {}", srcp.display()));
    }
    let dst = expand(target_dir.trim());
    // Empty/root/home/overlap targets are rejected before anything
    // is copied (an empty target previously resolved to the cwd).
    validate_target(&srcp, &target_dir, &dst)?;
    // safety: snapshot current target first (original restore did safety backup)
    let mut note = String::new();
    if dst.is_dir() {
        let safety = dst.with_file_name(format!(
            "{}-복원전안전백업-{}",
            dst.file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "folder".into()),
            stamp()
        ));
        let safety = if paths_overlap(&srcp, &safety) || safety.exists() {
            dst.with_file_name(format!(
                "{}-복원전안전백업-{}-{}",
                dst.file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "folder".into()),
                stamp(),
                std::process::id()
            ))
        } else {
            safety
        };
        copy_tree(&dst, &safety)?;
        note = format!("복원 전 현재 상태 안전백업: {}\n", safety.display());
    }
    let log = copy_tree(&srcp, &dst)?;
    Ok(format!(
        "{}복원했어요: {} → {}\n{}",
        note,
        srcp.display(),
        dst.display(),
        log
    ))
}

#[derive(Serialize)]
pub struct NetMount {
    pub source: String,
    pub mountpoint: String,
    pub fstype: String,
}

// original list_mounts: /proc/mounts SMB/NFS/rclone only
#[tauri::command]
pub fn net_mounts() -> Vec<NetMount> {
    let content = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
    content
        .lines()
        .filter_map(|line| {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 3 {
                return None;
            }
            let (source, mountpoint, fstype) = (parts[0], parts[1], parts[2]);
            let interesting = fstype.contains("cifs")
                || fstype.contains("smb")
                || fstype.starts_with("nfs")
                || fstype.contains("fuse.rclone")
                || fstype.contains("fuse.gvfsd")
                || source.contains("rclone");
            if !interesting {
                return None;
            }
            Some(NetMount {
                source: source.replace("\\040", " "),
                mountpoint: mountpoint.replace("\\040", " "),
                fstype: fstype.to_string(),
            })
        })
        .collect()
}

fn gio(args: &[&str]) -> Result<String, String> {
    let o = Command::new("gio")
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("gio 실행 실패: {e}"))?;
    if o.status.success() {
        Ok(format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ))
    } else {
        Err(format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ))
    }
}

// connect network drive: smb://host/share, nfs://host/path, sftp://host/path
#[tauri::command(async)]
pub fn net_connect(url: String) -> Result<String, String> {
    let u = url.trim();
    if u.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("주소에 공백/제어 문자가 있어요".into());
    }
    if !(u.starts_with("smb://")
        || u.starts_with("nfs://")
        || u.starts_with("sftp://")
        || u.starts_with("ftp://"))
    {
        return Err("주소는 smb://, nfs://, sftp:// 로 시작해야 해요".into());
    }
    // Host part must be present (smb:// alone mounts nothing sane).
    let after = u.split("://").nth(1).unwrap_or("");
    if after.trim_matches('/').is_empty() {
        return Err("주소 뒤에 호스트/공유 이름이 필요해요".into());
    }
    gio(&["mount", u]).map(|s| format!("연결했어요: {u}\n{s}"))
}

#[tauri::command(async)]
pub fn net_disconnect(mountpoint: String) -> Result<String, String> {
    let mp_owned = expand(mountpoint.trim());
    let mp = mp_owned.to_string_lossy().into_owned();
    // Only ever unmount a real, absolute mountpoint: never /, home,
    // a relative path, or something that is not mounted at all.
    let canon = canon_or_abs(&mp_owned);
    if mountpoint.trim().is_empty()
        || !mp_owned.is_absolute()
        || canon == Path::new("/")
        || std::env::var_os("HOME")
            .map(|h| canon == canon_or_abs(&PathBuf::from(h)))
            .unwrap_or(false)
    {
        return Err(format!("연결 해제할 마운트 위치가 올바르지 않아요: {mp}"));
    }
    let known = net_mounts().iter().any(|m| m.mountpoint == mp)
        || mp.contains("/gvfs/");
    if !known {
        return Err(format!(
            "네트워크 마운트 목록에 없는 위치예요: {mp} (이미 해제됐을 수 있어요)"
        ));
    }
    if let Ok(s) = gio(&["mount", "-u", &mp]) {
        return Ok(format!("연결 해제했어요: {mp}\n{s}"));
    }
    for cmd in ["fusermount3", "fusermount", "umount"] {
        let args: Vec<&str> = if cmd == "umount" {
            vec!["--", &mp]
        } else {
            vec!["-u", "--", &mp]
        };
        if let Ok(o) = Command::new(cmd)
            .args(&args)
            .stdin(std::process::Stdio::null())
            .output()
        {
            if o.status.success() {
                return Ok(format!("연결 해제했어요: {mp}"));
            }
        }
    }
    Err(format!("연결 해제 실패: {mp} (사용 중인지 확인)"))
}

fn saved_path() -> PathBuf {
    expand("~/.local/share/buffloexplorer/net-drives.json")
}
#[tauri::command]
pub fn net_saved_load() -> Result<serde_json::Value, String> {
    let p = saved_path();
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
            // Preserve the corrupt file instead of silently
            // returning [] (which the next save would cement).
            let mut bak = p.with_extension("json.bak");
            let mut n = 2;
            while bak.exists() {
                bak = p.with_extension(format!("json.bak{n}"));
                n += 1;
            }
            let _ = std::fs::rename(&p, &bak);
            Err(format!(
                "저장된 네트워크 드라이브 파일이 손상돼서 {} 로 보관했어요",
                bak.display()
            ))
        }
    }
}
#[tauri::command]
pub fn net_saved_save(items: serde_json::Value) -> Result<(), String> {
    if !items.is_array() {
        return Err("네트워크 드라이브 목록 형식이 잘못됐어요 (배열이어야 해요)".into());
    }
    let p = saved_path();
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

#[cfg(test)]
mod target_tests {
    use super::*;
    #[test]
    fn overlap_and_root_rejected() {
        let src = Path::new("/tmp/oma-a/b");
        assert!(paths_overlap(src, Path::new("/tmp/oma-a")));
        assert!(paths_overlap(src, Path::new("/tmp/oma-a/b/c")));
        assert!(!paths_overlap(src, Path::new("/tmp/oma-other")));
        assert!(validate_target(src, "", Path::new("")).is_err());
        assert!(validate_target(src, "/", Path::new("/")).is_err());
        assert!(validate_target(src, "/tmp/oma-a", Path::new("/tmp/oma-a")).is_err());
    }
}
