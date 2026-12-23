// SSH / FTP / network-drive bookmarks (v13).
// Stored per kind under ~/.local/share/buffloexplorer/bookmarks-<kind>.json.
// SSH/FTP passwords are stored in the bookmark file only (mode 0600),
// per Bufflo instruction 2026-12-22. Network bookmarks carry no password.
use std::path::PathBuf;

fn expand(p: &str) -> PathBuf {
    if let Some(rest) = p.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(p)
}

fn kind_ok(kind: &str) -> Result<&str, String> {
    match kind {
        "ssh" | "ftp" | "net" => Ok(kind),
        _ => Err(format!("알 수 없는 북마크 종류: {kind}")),
    }
}

fn bookmarks_path(kind: &str) -> PathBuf {
    expand(&format!(
        "~/.local/share/buffloexplorer/bookmarks-{kind}.json"
    ))
}

// Keep the password field only for ssh/ftp; strip token/secret fields always,
// and strip passwords from network bookmarks.
fn sanitize(kind: &str, items: &mut serde_json::Value) {
    if let Some(arr) = items.as_array_mut() {
        for item in arr.iter_mut() {
            if let Some(obj) = item.as_object_mut() {
                let bad: Vec<String> = obj
                    .keys()
                    .filter(|k| {
                        let lk = k.to_lowercase();
                        (kind == "net"
                            && (lk.contains("password") || lk.contains("passwd") || lk == "pw"))
                            || lk.contains("token")
                            || lk.contains("secret")
                    })
                    .cloned()
                    .collect();
                for k in bad {
                    obj.remove(&k);
                }
            }
        }
    }
}

#[tauri::command]
pub fn conn_bookmarks_load(kind: String) -> Result<serde_json::Value, String> {
    let kind = kind_ok(&kind)?;
    let p = bookmarks_path(kind);
    if let Ok(s) = std::fs::read_to_string(&p) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&s) {
            if v.is_array() {
                return Ok(v);
            }
        }
    }
    // Migrate the old network-drive saved list (plain URL strings) once.
    if kind == "net" {
        let old = expand("~/.local/share/buffloexplorer/net-drives.json");
        if let Ok(s) = std::fs::read_to_string(&old) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&s) {
                if let Some(arr) = v.as_array() {
                    let items: Vec<serde_json::Value> = arr
                        .iter()
                        .filter_map(|u| u.as_str())
                        .filter(|u| !u.trim().is_empty())
                        .map(|u| serde_json::json!({"name": u, "url": u}))
                        .collect();
                    return Ok(serde_json::Value::Array(items));
                }
            }
        }
    }
    Ok(serde_json::json!([]))
}

#[tauri::command]
pub fn conn_bookmarks_save(kind: String, mut items: serde_json::Value) -> Result<(), String> {
    let kind = kind_ok(&kind)?;
    if !items.is_array() {
        return Err("북마크 목록 형식이 잘못됐어요".into());
    }
    sanitize(kind, &mut items);
    let p = bookmarks_path(kind);
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&p, serde_json::to_string_pretty(&items).unwrap()).map_err(|e| e.to_string())?;
    // Bookmark files may hold SSH/FTP passwords: owner read/write only.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

// ---- v20: unified feature bookmarks (all 8 kinds, designated pane) ----
// Stored in bookmarks-feat.json as {"migrated":true,"items":[...]}.
// Passwords live only in this 0600 file (ftp/ssh cfg), never in the
// layout/settings file. Token/secret fields are stripped everywhere.
fn feat_bookmarks_path() -> PathBuf {
    expand("~/.local/share/buffloexplorer/bookmarks-feat.json")
}
fn sanitize_value(kind: &str, v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Object(obj) => {
            let bad: Vec<String> = obj
                .keys()
                .filter(|k| {
                    let lk = k.to_lowercase();
                    lk.contains("token")
                        || lk.contains("secret")
                        || ((kind != "ftp" && kind != "ssh")
                            && (lk.contains("password") || lk.contains("passwd") || lk == "pw"))
                })
                .cloned()
                .collect();
            for k in bad {
                obj.remove(&k);
            }
            for child in obj.values_mut() {
                sanitize_value(kind, child);
            }
        }
        serde_json::Value::Array(arr) => {
            for child in arr.iter_mut() {
                sanitize_value(kind, child);
            }
        }
        _ => {}
    }
}
#[tauri::command]
pub fn feat_bookmarks_load() -> serde_json::Value {
    if let Ok(s) = std::fs::read_to_string(feat_bookmarks_path()) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&s) {
            if v.is_object() && v.get("items").map(|i| i.is_array()).unwrap_or(false) {
                return v;
            }
            if v.is_array() {
                return serde_json::json!({"migrated": true, "items": v});
            }
        }
    }
    serde_json::json!({"migrated": false, "items": []})
}
#[tauri::command]
pub fn feat_bookmarks_save(mut data: serde_json::Value) -> Result<(), String> {
    if data.is_array() {
        data = serde_json::json!({"migrated": true, "items": data});
    }
    let items = data
        .get_mut("items")
        .and_then(|i| i.as_array_mut())
        .ok_or("북마크 목록 형식이 잘못됐어요")?;
    for item in items.iter_mut() {
        let kind = item
            .get("kind")
            .and_then(|k| k.as_str())
            .unwrap_or("")
            .to_string();
        match kind.as_str() {
            "local" | "rclone" | "treesize" | "dock" | "backup" | "net" | "ftp" | "ssh" => {}
            _ => return Err(format!("알 수 없는 북마크 종류: {kind}")),
        }
        sanitize_value(&kind, item);
    }
    data["migrated"] = serde_json::json!(true);
    let p = feat_bookmarks_path();
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&p, serde_json::to_string_pretty(&data).unwrap()).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
