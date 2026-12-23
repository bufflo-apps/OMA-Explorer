// backup/restore + network drive, attached from original BuffloBox sources
// (bookmarks backup/restore, list_mounts SMB/NFS/rclone in treesize-explorer)
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;

fn expand(p: &str) -> PathBuf {
    if let Some(rest) = p.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(p)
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
        .args(["-a", "--info=stats1"])
        .arg(format!("{}/", src.display()))
        .arg(format!("{}/", dst.display()))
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
        .args(["-a"])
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

#[tauri::command]
pub fn backup_create(src: String, dest_dir: String) -> Result<String, String> {
    let srcp = expand(src.trim());
    if !srcp.is_dir() {
        return Err(format!("원본 폴더가 없어요: {}", srcp.display()));
    }
    let name = srcp
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "folder".into());
    let dst = expand(dest_dir.trim()).join(format!("{}-{}", name, stamp()));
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

#[tauri::command]
pub fn backup_restore(backup_path: String, target_dir: String) -> Result<String, String> {
    let srcp = expand(backup_path.trim());
    if !srcp.is_dir() {
        return Err(format!("백업 폴더가 없어요: {}", srcp.display()));
    }
    let dst = expand(target_dir.trim());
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
#[tauri::command]
pub fn net_connect(url: String) -> Result<String, String> {
    let u = url.trim();
    if !(u.starts_with("smb://")
        || u.starts_with("nfs://")
        || u.starts_with("sftp://")
        || u.starts_with("ftp://"))
    {
        return Err("주소는 smb://, nfs://, sftp:// 로 시작해야 해요".into());
    }
    gio(&["mount", u]).map(|s| format!("연결했어요: {u}\n{s}"))
}

#[tauri::command]
pub fn net_disconnect(mountpoint: String) -> Result<String, String> {
    let mp = mountpoint.trim();
    if let Ok(s) = gio(&["mount", "-u", mp]) {
        return Ok(format!("연결 해제했어요: {mp}\n{s}"));
    }
    for cmd in ["fusermount3", "fusermount", "umount"] {
        let args: Vec<&str> = if cmd == "umount" {
            vec![mp]
        } else {
            vec!["-u", mp]
        };
        if let Ok(o) = Command::new(cmd).args(&args).output() {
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
pub fn net_saved_load() -> serde_json::Value {
    std::fs::read_to_string(saved_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!([]))
}
#[tauri::command]
pub fn net_saved_save(items: serde_json::Value) -> Result<(), String> {
    let p = saved_path();
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&p, serde_json::to_string_pretty(&items).unwrap()).map_err(|e| e.to_string())
}
