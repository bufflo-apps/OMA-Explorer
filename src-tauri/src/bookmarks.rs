// SSH / FTP / network-drive bookmarks (v13).
// Stored per kind under ~/.local/share/buffloexplorer/bookmarks-<kind>.json.
// SSH/FTP passwords are stored in the bookmark file only (mode 0600),
// per Bufflo instruction 2026-12-22. Network bookmarks carry no password.
use std::path::PathBuf;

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

/// Atomic 0600 write: tmp file in the same folder created with mode
/// 0600 from the start (passwords must never sit in a world-readable
/// file, even briefly), fsync, rename over the target.
fn write_atomic_0600(p: &std::path::Path, text: &str) -> Result<(), String> {
    use std::io::Write;
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let parent = p.parent().unwrap_or_else(|| std::path::Path::new("."));
    let base = p
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "bookmarks.json".into());
    for _ in 0..100 {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = parent.join(format!(
            ".{base}.{}-{nanos}-{}.tmp",
            std::process::id(),
            SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        match opts.open(&tmp) {
            Ok(mut f) => {
                let r = f
                    .write_all(text.as_bytes())
                    .and_then(|()| f.sync_all())
                    .map_err(|e| e.to_string());
                drop(f);
                if let Err(e) = r {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(e);
                }
                return std::fs::rename(&tmp, p).map_err(|e| {
                    let _ = std::fs::remove_file(&tmp);
                    e.to_string()
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("임시 파일을 만들지 못했어요".into())
}

/// Preserve a corrupt bookmark file as `<name>.bak` (numbered if a
/// .bak already exists) instead of silently discarding it, so the
/// passwords/bookmarks in it can still be recovered by hand.
fn preserve_corrupt(p: &std::path::Path) -> PathBuf {
    let mut cand = p.with_extension("json.bak");
    let mut n = 2;
    while cand.exists() {
        cand = p.with_extension(format!("json.bak{n}"));
        n += 1;
    }
    if std::fs::rename(p, &cand).is_err() {
        let _ = std::fs::copy(p, &cand);
    }
    cand
}

/// Read+parse a bookmark file. Missing -> Ok(None). Present but
/// unparsable/wrong shape -> preserved as .bak and an error is
/// returned (never silently replaced by an empty list, which the
/// next save would then make permanent).
fn load_json_file(
    p: &std::path::Path,
    shape_ok: impl Fn(&serde_json::Value) -> bool,
) -> Result<Option<serde_json::Value>, String> {
    let text = match std::fs::read_to_string(p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    match serde_json::from_str::<serde_json::Value>(&text) {
        Ok(v) if shape_ok(&v) => Ok(Some(v)),
        _ => {
            let bak = preserve_corrupt(p);
            Err(format!(
                "북마크 파일이 손상돼서 {} 로 보관했어요. 확인 후 다시 저장하세요",
                bak.display()
            ))
        }
    }
}

/// Strip `user:password@` userinfo from a URL string value.
fn strip_url_credentials(s: &str) -> String {
    if let Some((scheme, rest)) = s.split_once("://") {
        let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let authority = &rest[..authority_end];
        if let Some((_, host)) = authority.rsplit_once('@') {
            return format!("{scheme}://{host}{}", &rest[authority_end..]);
        }
    }
    s.to_string()
}
fn is_secret_key(kind: &str, lk: &str) -> bool {
    lk.contains("token")
        || lk.contains("secret")
        || lk.contains("api_key")
        || lk.contains("apikey")
        || lk.contains("private_key")
        || ((kind != "ftp" && kind != "ssh")
            && (lk.contains("password") || lk.contains("passwd") || lk == "pw"))
}
/// Recursive sanitize: secret fields at ANY depth, URL credentials
/// in any string value. Passwords survive only for ftp/ssh kinds.
fn sanitize_recursive(kind: &str, v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Object(obj) => {
            let bad: Vec<String> = obj
                .keys()
                .filter(|k| is_secret_key(kind, &k.to_lowercase()))
                .cloned()
                .collect();
            for k in bad {
                obj.remove(&k);
            }
            for child in obj.values_mut() {
                sanitize_recursive(kind, child);
            }
        }
        serde_json::Value::Array(arr) => {
            for child in arr.iter_mut() {
                sanitize_recursive(kind, child);
            }
        }
        serde_json::Value::String(text) => {
            *text = strip_url_credentials(text);
        }
        _ => {}
    }
}

// Keep the password field only for ssh/ftp; strip token/secret fields
// at any depth always, passwords from network bookmarks, and URL
// credentials from every string.
fn sanitize(kind: &str, items: &mut serde_json::Value) {
    sanitize_recursive(kind, items);
}

#[tauri::command]
pub fn conn_bookmarks_load(kind: String) -> Result<serde_json::Value, String> {
    let kind = kind_ok(&kind)?;
    let p = bookmarks_path(kind);
    if let Some(v) = load_json_file(&p, |v| v.is_array())? {
        return Ok(v);
    }
    // Migrate the old network-drive saved list (plain URL strings) once.
    if kind == "net" {
        let old = expand("~/.local/share/buffloexplorer/net-drives.json");
        if let Some(v) = load_json_file(&old, |v| v.is_array())? {
            if let Some(arr) = v.as_array() {
                let items: Vec<serde_json::Value> = arr
                    .iter()
                    .filter_map(|u| u.as_str())
                    .filter(|u| !u.trim().is_empty())
                    .map(|u| {
                        let clean = strip_url_credentials(u.trim());
                        serde_json::json!({"name": clean, "url": clean})
                    })
                    .collect();
                return Ok(serde_json::Value::Array(items));
            }
        }
    }
    Ok(serde_json::json!([]))
}

#[tauri::command]
pub fn conn_bookmarks_save(kind: String, mut items: serde_json::Value) -> Result<(), String> {
    let kind = kind_ok(&kind)?;
    let arr = items
        .as_array()
        .ok_or("북마크 목록 형식이 잘못됐어요 (배열이어야 해요)")?;
    if arr.len() > 10_000 || !arr.iter().all(|i| i.is_object()) {
        return Err("북마크 목록 형식이 잘못됐어요".into());
    }
    sanitize(kind, &mut items);
    let text = serde_json::to_string_pretty(&items).map_err(|e| e.to_string())?;
    // Validate before it replaces the previous file.
    let _: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    write_atomic_0600(&bookmarks_path(kind), &text)
}

// ---- v20: unified feature bookmarks (all 8 kinds, designated pane) ----
// Stored in bookmarks-feat.json as {"migrated":true,"items":[...]}.
// Passwords live only in this 0600 file (ftp/ssh cfg), never in the
// layout/settings file. Token/secret fields are stripped everywhere.
fn feat_bookmarks_path() -> PathBuf {
    expand("~/.local/share/buffloexplorer/bookmarks-feat.json")
}
fn sanitize_value(kind: &str, v: &mut serde_json::Value) {
    sanitize_recursive(kind, v);
}

#[tauri::command]
pub fn feat_bookmarks_load() -> Result<serde_json::Value, String> {
    let p = feat_bookmarks_path();
    match load_json_file(&p, |v| {
        v.is_array()
            || (v.is_object() && v.get("items").map(|i| i.is_array()).unwrap_or(false))
    })? {
        Some(v) if v.is_array() => Ok(serde_json::json!({"migrated": true, "items": v})),
        Some(v) => Ok(v),
        None => Ok(serde_json::json!({"migrated": false, "items": []})),
    }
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
    if items.len() > 10_000 {
        return Err("북마크가 너무 많아요".into());
    }
    for item in items.iter_mut() {
        if !item.is_object() {
            return Err("북마크 목록 형식이 잘못됐어요".into());
        }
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
    let text = serde_json::to_string_pretty(&data).map_err(|e| e.to_string())?;
    let _: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    write_atomic_0600(&feat_bookmarks_path(), &text)
}

#[cfg(test)]
mod sanitize_tests {
    use super::*;
    #[test]
    fn strips_nested_secrets_and_url_credentials() {
        let mut v = serde_json::json!([{
            "name": "x",
            "url": "smb://user:pass@host/share",
            "cfg": {"password": "p", "nested": [{"token": "t", "api_key": "k"}]}
        }]);
        sanitize("net", &mut v);
        let text = v.to_string();
        assert!(!text.contains("pass@"), "{text}");
        assert!(!text.contains("\"password\""), "{text}");
        assert!(!text.contains("\"token\""), "{text}");
        assert!(text.contains("smb://host/share"), "{text}");
    }
    #[test]
    fn ftp_keeps_password_but_not_token() {
        let mut v = serde_json::json!([{"password": "p", "cfg": {"secret": "s"}}]);
        sanitize("ftp", &mut v);
        assert_eq!(v[0]["password"], "p");
        assert!(v[0]["cfg"].get("secret").is_none());
    }
    #[test]
    fn url_credentials_only_in_authority() {
        assert_eq!(strip_url_credentials("https://a:b@h/p@x"), "https://h/p@x");
        assert_eq!(strip_url_credentials("user@example.com"), "user@example.com");
        assert_eq!(strip_url_credentials("/path/with@at"), "/path/with@at");
    }
}
