//! OMA-Explorer core: file listing/ops, zip-as-folder, git CLI client,
//! freedesktop trash, recursive search, image thumbnails/previews, PTY shell.
//! No Tauri dependency so this crate is unit-tested headlessly.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub type R<T> = Result<T, String>;
fn err<T>(e: impl std::fmt::Display) -> R<T> {
    Err(e.to_string())
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Entry {
    pub name: String,
    /// Absolute path for real files; inner path for zip entries.
    pub path: String,
    pub is_dir: bool,
    pub is_zip: bool,
    pub is_image: bool,
    pub is_symlink: bool,
    pub size: u64,
    pub modified: i64, // unix seconds, 0 = unknown
    pub ext: String,
}

pub fn is_image_name(name: &str) -> bool {
    matches!(
        ext_of(name).as_str(),
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp"
    )
}
pub fn is_zip_name(name: &str) -> bool {
    matches!(ext_of(name).as_str(), "zip" | "jar" | "war")
}
pub fn ext_of(name: &str) -> String {
    name.rsplit('.')
        .next()
        .filter(|e| *e != name)
        .unwrap_or("")
        .to_ascii_lowercase()
}
fn mtime(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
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

/// List one directory only (never a whole-disk scan). Folders first is a
/// frontend sort concern; here entries come back in readdir order.
pub fn list_dir(path: &str, show_hidden: bool) -> R<Vec<Entry>> {
    let dir = expand_home(path);
    let rd = fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut out = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !show_hidden && name.starts_with('.') {
            continue;
        }
        let p = e.path();
        let ft = e.file_type().ok();
        let is_symlink = ft.map(|f| f.is_symlink()).unwrap_or(false);
        let meta = fs::metadata(&p).ok(); // follows symlinks
        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        out.push(Entry {
            is_zip: !is_dir && is_zip_name(&name),
            is_image: !is_dir && is_image_name(&name),
            ext: ext_of(&name),
            size: if is_dir {
                0
            } else {
                meta.as_ref().map(|m| m.len()).unwrap_or(0)
            },
            modified: meta.as_ref().map(mtime).unwrap_or(0),
            name,
            path: p.to_string_lossy().into_owned(),
            is_dir,
            is_symlink,
        });
    }
    Ok(out)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Place {
    pub name: String,
    pub path: String,
    pub kind: String,
}

/// Sidebar places: home, pinned XDG dirs that exist, trash, mounted drives.
pub fn places() -> Vec<Place> {
    let home = home_dir();
    let mut out = vec![Place {
        name: "Home".into(),
        path: home.to_string_lossy().into(),
        kind: "home".into(),
    }];
    for (name, sub, kind) in [
        ("Desktop", "Desktop", "desktop"),
        ("Downloads", "Downloads", "downloads"),
        ("Documents", "Documents", "documents"),
        ("Pictures", "Pictures", "pictures"),
        ("Videos", "Videos", "videos"),
        ("Music", "Music", "music"),
    ] {
        // Korean XDG names too (Bufflo's folders: 다운로드/문서/사진/비디오/음악/바탕 화면)
        let ko = match sub {
            "Desktop" => "바탕 화면",
            "Downloads" => "다운로드",
            "Documents" => "문서",
            "Pictures" => "사진",
            "Videos" => "비디오",
            "Music" => "음악",
            _ => sub,
        };
        for cand in [sub, ko] {
            let p = home.join(cand);
            if p.is_dir() {
                out.push(Place {
                    name: name.into(),
                    path: p.to_string_lossy().into(),
                    kind: kind.into(),
                });
                break;
            }
        }
    }
    out
}

pub fn drives() -> Vec<Place> {
    let mut out = vec![Place {
        name: "/".into(),
        path: "/".into(),
        kind: "drive".into(),
    }];
    let user = std::env::var("USER").unwrap_or_default();
    for base in [
        format!("/run/media/{user}"),
        format!("/media/{user}"),
        "/mnt".to_string(),
    ] {
        if let Ok(rd) = fs::read_dir(&base) {
            for e in rd.flatten() {
                if e.path().is_dir() {
                    out.push(Place {
                        name: e.file_name().to_string_lossy().into_owned(),
                        path: e.path().to_string_lossy().into_owned(),
                        kind: "drive".into(),
                    });
                }
            }
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out.dedup_by(|a, b| a.path == b.path);
    out
}

// ---------- file operations ----------
fn lexists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}
fn unique_dest(dir: &Path, name: &str) -> PathBuf {
    let mut cand = dir.join(name);
    if !lexists(&cand) {
        return cand;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    for i in 2..10000 {
        cand = dir.join(format!("{stem} ({i}){ext}"));
        if !lexists(&cand) {
            return cand;
        }
    }
    cand
}

/// One path component only: no separators, no `.`/`..`, no control
/// chars, not blank. Shared by create_folder/create_file/rename so a
/// crafted name can never escape the parent folder.
pub fn validate_name(name: &str) -> R<()> {
    if name.trim().is_empty()
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.contains('\\')
        || name.chars().any(|c| c.is_control())
    {
        return err(format!("invalid name: {name:?}"));
    }
    Ok(())
}
pub fn create_folder(parent: &str, name: &str) -> R<String> {
    validate_name(name)?;
    let parent = expand_home(parent);
    if !parent.is_dir() {
        return err(format!("parent is not a folder: {}", parent.display()));
    }
    // create_dir (not _all) + retry on a race: never silently reuse a
    // folder another process just created under the chosen name.
    for _ in 0..100 {
        let p = unique_dest(&parent, name);
        match fs::create_dir(&p) {
            Ok(()) => return Ok(p.to_string_lossy().into_owned()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return err(e),
        }
    }
    err("could not create folder (name keeps colliding)")
}
pub fn create_file(parent: &str, name: &str) -> R<String> {
    validate_name(name)?;
    let parent = expand_home(parent);
    if !parent.is_dir() {
        return err(format!("parent is not a folder: {}", parent.display()));
    }
    // create_new: File::create would truncate an existing file that
    // appeared after unique_dest checked.
    for _ in 0..100 {
        let p = unique_dest(&parent, name);
        match fs::OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(_) => return Ok(p.to_string_lossy().into_owned()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return err(e),
        }
    }
    err("could not create file (name keeps colliding)")
}
pub fn rename(path: &str, new_name: &str) -> R<String> {
    validate_name(new_name)?;
    let src = expand_home(path);
    if !lexists(&src) {
        return err(format!("no such file: {}", src.display()));
    }
    let parent = src.parent().ok_or("no parent")?;
    let dest = parent.join(new_name);
    if lexists(&dest) {
        return err("already exists");
    }
    fs::rename(&src, &dest).map_err(|e| e.to_string())?;
    Ok(dest.to_string_lossy().into_owned())
}

/// True when both paths exist and resolve (through symlinks) to the
/// same file/folder. Lexical comparison misses `dest` reached via a
/// symlinked folder, which previously let overwrite delete the source.
fn canonical_same(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}
static TEMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Fresh non-existing sibling path inside `dir` for temp-then-rename.
fn temp_sibling(dir: &Path, name: &str) -> PathBuf {
    loop {
        let n = TEMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let cand = dir.join(format!(
            ".oma-tmp-{}-{nanos}-{n}-{name}",
            std::process::id()
        ));
        if !lexists(&cand) {
            return cand;
        }
    }
}
/// Replace `target` with the already-complete `tmp` (same folder).
/// The old target is renamed aside first and only deleted after the
/// new one is in place; on failure it is renamed back. Never
/// delete-before-copy, so a failed copy cannot lose the old file.
fn swap_into_place(tmp: &Path, target: &Path) -> R<()> {
    if !lexists(target) {
        return fs::rename(tmp, target).map_err(|e| e.to_string());
    }
    let dir = target.parent().unwrap_or_else(|| Path::new("."));
    let name = target
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "item".into());
    let aside = temp_sibling(dir, &format!("old-{name}"));
    fs::rename(target, &aside).map_err(|e| e.to_string())?;
    match fs::rename(tmp, target) {
        Ok(()) => {
            let _ = remove_path(&aside);
            Ok(())
        }
        Err(e) => {
            let _ = fs::rename(&aside, target); // restore old target
            err(e)
        }
    }
}

/// v28: true if dest_dir is src itself or inside src, resolving
/// symlinks (lexical starts_with misses symlink-into-itself, which
/// recursed creating dest/dest/dest...).
fn dest_inside_src(src: &Path, dest_dir: &Path) -> bool {
    if dest_dir.starts_with(src) {
        return true;
    }
    match (fs::canonicalize(src), fs::canonicalize(dest_dir)) {
        (Ok(s), Ok(d)) => d.starts_with(&s),
        _ => false,
    }
}

fn copy_recursive(src: &Path, dest: &Path) -> R<()> {
    let meta = fs::symlink_metadata(src).map_err(|e| e.to_string())?;
    if meta.file_type().is_symlink() {
        #[cfg(unix)]
        {
            let target = fs::read_link(src).map_err(|e| e.to_string())?;
            std::os::unix::fs::symlink(&target, dest).map_err(|e| e.to_string())?;
            return Ok(());
        }
        #[cfg(not(unix))]
        return err("symlink copy unsupported");
    }
    if meta.is_dir() {
        fs::create_dir_all(dest).map_err(|e| e.to_string())?;
        for e in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
            copy_recursive(&e.path(), &dest.join(e.file_name()))?;
        }
        Ok(())
    } else if meta.is_file() {
        fs::copy(src, dest).map_err(|e| e.to_string())?;
        Ok(())
    } else {
        // v28: FIFO/device/socket — opening would block forever.
        err(format!("특수 파일은 복사하지 않아요: {}", src.display()))
    }
}

/// Copy (move=false) or move (move=true) paths into dest_dir. Name clashes
/// get " (2)" suffixes instead of overwriting. Returns final paths.
pub fn copy_move(paths: &[String], dest_dir: &str, mv: bool) -> R<Vec<String>> {
    let dest = expand_home(dest_dir);
    if !dest.is_dir() {
        return err("destination is not a folder");
    }
    let mut out = Vec::new();
    for p in paths {
        let src = expand_home(p);
        let name = src
            .file_name()
            .ok_or("bad path")?
            .to_string_lossy()
            .into_owned();
        if mv && canonical_same(&src, &dest.join(&name)) {
            out.push(p.clone()); // already there (maybe via symlink)
            continue;
        }
        if src.is_dir() && dest_inside_src(&src, &dest) {
            return err(format!("cannot move {name} into itself"));
        }
        let target = unique_dest(&dest, &name);
        if mv {
            if fs::rename(&src, &target).is_err() {
                copy_recursive(&src, &target)?;
                remove_path(&src)?;
            }
        } else {
            copy_recursive(&src, &target)?;
        }
        out.push(target.to_string_lossy().into_owned());
    }
    Ok(out)
}

/// Copy/move between the two explorer sets (Double Commander F5/F6, drag & drop).
/// With `overwrite=false` an existing target is kept and the copy lands as
/// "name (2)" (same as copy_move). With `overwrite=true` — only after the UI
/// confirmed with the user — the existing target is replaced.
pub fn copy_move_overwrite(
    paths: &[String],
    dest_dir: &str,
    mv: bool,
    overwrite: bool,
) -> R<Vec<String>> {
    if !overwrite {
        return copy_move(paths, dest_dir, mv);
    }
    let dest = expand_home(dest_dir);
    if !dest.is_dir() {
        return err("destination is not a folder");
    }
    let mut out = Vec::new();
    for p in paths {
        let src = expand_home(p);
        if !lexists(&src) {
            return err(format!("no such file: {}", src.display()));
        }
        let name = src
            .file_name()
            .ok_or("bad path")?
            .to_string_lossy()
            .into_owned();
        let target = dest.join(&name);
        if canonical_same(&src, &target) {
            if mv {
                out.push(p.clone()); // already at the target: no-op
                continue;
            }
            // Copy onto itself -> "name (2)", never truncate itself.
            let t = unique_dest(&dest, &name);
            copy_recursive(&src, &t)?;
            out.push(t.to_string_lossy().into_owned());
            continue;
        }
        if src.is_dir() && dest_inside_src(&src, &dest) {
            return err(format!("cannot move {name} into itself"));
        }
        // Temp-then-rename: build the complete copy beside the target
        // first; the old target survives any copy failure.
        let tmp = temp_sibling(&dest, &name);
        let staged = if mv && fs::rename(&src, &tmp).is_ok() {
            true // source itself staged (same filesystem)
        } else {
            if let Err(e) = copy_recursive(&src, &tmp) {
                let _ = remove_path(&tmp);
                return Err(e);
            }
            false
        };
        if let Err(e) = swap_into_place(&tmp, &target) {
            if staged {
                let _ = fs::rename(&tmp, &src); // put the source back
            } else {
                let _ = remove_path(&tmp);
            }
            return Err(e);
        }
        if mv && !staged {
            remove_path(&src)?;
        }
        out.push(target.to_string_lossy().into_owned());
    }
    Ok(out)
}

pub fn remove_path(p: &Path) -> R<()> {
    if p.is_dir() && !p.is_symlink() {
        fs::remove_dir_all(p)
    } else {
        fs::remove_file(p)
    }
    .map_err(|e| e.to_string())
}

/// Freedesktop trash: ~/.local/share/Trash/{files,info}. Never permanent.
pub fn trash(paths: &[String]) -> R<Vec<String>> {
    let base = home_dir().join(".local/share/Trash");
    let files = base.join("files");
    let info = base.join("info");
    fs::create_dir_all(&files).map_err(|e| e.to_string())?;
    fs::create_dir_all(&info).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for p in paths {
        let src = expand_home(p);
        let abs = if src.is_absolute() {
            src.clone()
        } else {
            std::env::current_dir().unwrap_or_default().join(&src)
        };
        let name = abs
            .file_name()
            .ok_or("bad path")?
            .to_string_lossy()
            .into_owned();
        let target = unique_dest(&files, &name);
        let tname = target.file_name().unwrap().to_string_lossy().into_owned();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let info_text = format!(
            "[Trash Info]\nPath={}\nDeletionDate={}\n",
            percent_encode_path(&abs.to_string_lossy()),
            iso_from_unix(now as i64)
        );
        fs::write(info.join(format!("{tname}.trashinfo")), info_text).map_err(|e| e.to_string())?;
        if fs::rename(&abs, &target).is_err() {
            copy_recursive(&abs, &target)?;
            remove_path(&abs)?;
        }
        out.push(target.to_string_lossy().into_owned());
    }
    Ok(out)
}
fn percent_encode_path(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
/// Minimal UTC ISO-8601 from unix seconds (no chrono dependency).
pub fn iso_from_unix(secs: i64) -> String {
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (h, mi, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // civil from days (Howard Hinnant's algorithm)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}")
}

/// Recursive name search under root, capped. Skips .git and (optionally) hidden.
pub fn search(root: &str, query: &str, show_hidden: bool, limit: usize) -> R<Vec<Entry>> {
    let q = query.to_lowercase();
    let mut out = Vec::new();
    let mut stack = vec![expand_home(root)];
    while let Some(dir) = stack.pop() {
        if out.len() >= limit {
            break;
        }
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            if out.len() >= limit {
                break;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if name == ".git" {
                continue;
            }
            if !show_hidden && name.starts_with('.') {
                continue;
            }
            let p = e.path();
            // v28: never descend into symlinked dirs (a -> .. would
            // loop forever); the link itself still matches by name.
            let link_meta = fs::symlink_metadata(&p).ok();
            let is_symlink = link_meta
                .as_ref()
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false);
            let meta = fs::metadata(&p).ok();
            let is_dir = !is_symlink
                && meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
            if name.to_lowercase().contains(&q) {
                out.push(Entry {
                    is_zip: !is_dir && is_zip_name(&name),
                    is_image: !is_dir && is_image_name(&name),
                    ext: ext_of(&name),
                    size: if is_dir {
                        0
                    } else {
                        meta.as_ref().map(|m| m.len()).unwrap_or(0)
                    },
                    modified: meta.as_ref().map(mtime).unwrap_or(0),
                    name: name.clone(),
                    path: p.to_string_lossy().into_owned(),
                    is_dir,
                    is_symlink,
                });
            }
            if is_dir {
                stack.push(p);
            }
        }
    }
    Ok(out)
}

pub fn open_default(path: &str) -> R<()> {
    let p = expand_home(path);
    let mut cmd = if cfg!(target_os = "macos") {
        Command::new("open")
    } else {
        Command::new("xdg-open")
    };
    let mut child = cmd
        .arg(&p)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    // v28: reap in a thread so xdg-open does not leave zombies.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

// ---------- zip as folder ----------
fn open_zip(zip_path: &str) -> R<zip::ZipArchive<fs::File>> {
    let f = fs::File::open(expand_home(zip_path)).map_err(|e| e.to_string())?;
    zip::ZipArchive::new(f).map_err(|e| e.to_string())
}
fn norm_inner(inner: &str) -> String {
    let mut s = inner.replace('\\', "/");
    while s.starts_with('/') {
        s.remove(0);
    }
    if !s.is_empty() && !s.ends_with('/') {
        s.push('/');
    }
    s
}

/// List one level inside a zip without extracting. inner="" is zip root.
pub fn zip_list(zip_path: &str, inner: &str) -> R<Vec<Entry>> {
    let mut ar = open_zip(zip_path)?;
    let prefix = norm_inner(inner);
    let mut dirs: BTreeMap<String, ()> = BTreeMap::new();
    let mut out = Vec::new();
    for i in 0..ar.len() {
        let f = ar.by_index(i).map_err(|e| e.to_string())?;
        let name = f.name().replace('\\', "/");
        if !name.starts_with(&prefix) || name == prefix {
            continue;
        }
        let rest = &name[prefix.len()..];
        if rest.is_empty() {
            continue;
        }
        if let Some(slash) = rest.find('/') {
            let d = &rest[..slash];
            if !d.is_empty() {
                dirs.insert(d.to_string(), ());
            }
            continue;
        }
        let modified = f
            .last_modified()
            .map(|dt| {
                // zip datetime is naive local; treat as UTC for display ordering
                let days = days_from_civil(dt.year() as i64, dt.month() as i64, dt.day() as i64);
                days * 86400
                    + dt.hour() as i64 * 3600
                    + dt.minute() as i64 * 60
                    + dt.second() as i64
            })
            .unwrap_or(0);
        out.push(Entry {
            is_zip: is_zip_name(rest),
            is_image: is_image_name(rest),
            ext: ext_of(rest),
            size: f.size(),
            modified,
            name: rest.to_string(),
            path: format!("{prefix}{rest}"),
            is_dir: false,
            is_symlink: false,
        });
    }
    let mut result: Vec<Entry> = dirs
        .into_keys()
        .map(|d| Entry {
            name: d.clone(),
            path: format!("{prefix}{d}"),
            is_dir: true,
            is_zip: false,
            is_image: false,
            is_symlink: false,
            size: 0,
            modified: 0,
            ext: String::new(),
        })
        .collect();
    result.extend(out);
    Ok(result)
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ZipPreview {
    pub entries: Vec<Entry>,
    pub total: usize,
    pub truncated: bool,
}

/// Full recursive zip contents for the Preview panel: every file plus its
/// ancestor folders (synthesized when the archive has no explicit folder
/// entries), in tree order, with uncompressed sizes. Folder size is the
/// sum of everything under it. Capped so a huge archive cannot freeze the
/// preview; `total`/`truncated` tell the UI what was left out.
pub fn zip_entries(zip_path: &str, cap: usize) -> R<ZipPreview> {
    let mut ar = open_zip(zip_path)?;
    let mut dirs: BTreeMap<String, (u64, i64)> = BTreeMap::new();
    let mut files: Vec<Entry> = Vec::new();
    for i in 0..ar.len() {
        let f = ar.by_index(i).map_err(|e| e.to_string())?;
        let name = f.name().replace('\\', "/");
        let trimmed = name.trim_end_matches('/');
        if trimmed.is_empty() {
            continue;
        }
        let modified = f
            .last_modified()
            .map(|dt| {
                let days = days_from_civil(dt.year() as i64, dt.month() as i64, dt.day() as i64);
                days * 86400
                    + dt.hour() as i64 * 3600
                    + dt.minute() as i64 * 60
                    + dt.second() as i64
            })
            .unwrap_or(0);
        let is_dir_entry = name.ends_with('/');
        // Register every ancestor folder (and the entry itself if a folder).
        let parts: Vec<&str> = trimmed.split('/').filter(|p| !p.is_empty()).collect();
        let dir_depth = if is_dir_entry {
            parts.len()
        } else {
            parts.len().saturating_sub(1)
        };
        for d in 1..=dir_depth {
            let dir_path = parts[..d].join("/");
            let slot = dirs.entry(dir_path).or_insert((0, 0));
            if !is_dir_entry {
                slot.0 = slot.0.saturating_add(f.size());
            }
            if modified > slot.1 {
                slot.1 = modified;
            }
        }
        if is_dir_entry {
            continue;
        }
        files.push(Entry {
            is_zip: is_zip_name(trimmed),
            is_image: is_image_name(trimmed),
            ext: ext_of(trimmed),
            size: f.size(),
            modified,
            name: parts.last().copied().unwrap_or(trimmed).to_string(),
            path: trimmed.to_string(),
            is_dir: false,
            is_symlink: false,
        });
    }
    let mut entries: Vec<Entry> = dirs
        .into_iter()
        .map(|(path, (size, modified))| Entry {
            name: path.rsplit('/').next().unwrap_or(&path).to_string(),
            path,
            is_dir: true,
            is_zip: false,
            is_image: false,
            is_symlink: false,
            size,
            modified,
            ext: String::new(),
        })
        .collect();
    entries.extend(files);
    entries.sort_by(|a, b| {
        a.path
            .to_lowercase()
            .cmp(&b.path.to_lowercase())
            .then_with(|| a.path.cmp(&b.path))
    });
    let total = entries.len();
    let truncated = total > cap;
    entries.truncate(cap);
    Ok(ZipPreview {
        entries,
        total,
        truncated,
    })
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn safe_join(base: &Path, inner: &str) -> R<PathBuf> {
    let mut out = base.to_path_buf();
    for c in Path::new(inner).components() {
        match c {
            Component::Normal(s) => out.push(s),
            Component::CurDir => {}
            _ => return err(format!("unsafe path in zip: {inner}")),
        }
    }
    Ok(out)
}

/// Zip-bomb guard: total uncompressed bytes one extract/restore may
/// write. 50 GiB is far above any real backup here, far below a bomb.
pub const MAX_EXTRACT_TOTAL: u64 = 50 * 1024 * 1024 * 1024;

/// Create `base` and the parent folders of `rel` inside it, one level
/// at a time, refusing symlinked levels, then verify the canonical
/// parent really is under the canonical base. Lexical safe_join alone
/// misses a pre-existing symlink inside the destination pointing out.
fn prepare_target(base: &Path, rel: &str) -> R<PathBuf> {
    fs::create_dir_all(base).map_err(|e| e.to_string())?;
    let base_canon = fs::canonicalize(base).map_err(|e| e.to_string())?;
    let target = safe_join(base, rel)?;
    let mut cur = base.to_path_buf();
    if let Some(parent_rel) = Path::new(rel).parent() {
        for c in parent_rel.components() {
            let Component::Normal(part) = c else { continue };
            cur.push(part);
            match fs::symlink_metadata(&cur) {
                Ok(m) if m.file_type().is_symlink() => {
                    return err(format!("unsafe symlink in destination: {}", cur.display()))
                }
                Ok(m) if !m.is_dir() => {
                    return err(format!("not a folder: {}", cur.display()))
                }
                Ok(_) => {}
                Err(_) => fs::create_dir(&cur).map_err(|e| e.to_string())?,
            }
            let canon = fs::canonicalize(&cur).map_err(|e| e.to_string())?;
            if !canon.starts_with(&base_canon) {
                return err(format!("unsafe path escapes destination: {rel}"));
            }
        }
    }
    Ok(target)
}

/// Copy at most `remaining` bytes; error (not silent truncation) if
/// the entry actually holds more than its declared size allowed.
fn copy_capped<Rd: Read, Wr: Write>(src: &mut Rd, dst: &mut Wr, remaining: u64) -> R<u64> {
    let mut limited = src.take(remaining.saturating_add(1));
    let n = std::io::copy(&mut limited, dst).map_err(|e| e.to_string())?;
    if n > remaining {
        return err(format!(
            "압축 해제 크기가 상한({}GiB)을 넘어요",
            MAX_EXTRACT_TOTAL / (1024 * 1024 * 1024)
        ));
    }
    Ok(n)
}
fn check_extract_total(total: u64) -> R<()> {
    if total > MAX_EXTRACT_TOTAL {
        return err(format!(
            "압축 해제 크기가 상한({}GiB)을 넘어요: {} bytes",
            MAX_EXTRACT_TOTAL / (1024 * 1024 * 1024),
            total
        ));
    }
    Ok(())
}

/// Extract selected inner entries (files or folders).
/// NOTE: empty `inner_paths` means extract ALL (the frontend relies
/// on `[]` for extract-all); it is not an error. Extracts into
/// dest_dir, keeping inner folder structure for folders and placing
/// single files by basename. Never overwrites: " (2)" suffix.
/// Canonical-prefix checked per file and capped at MAX_EXTRACT_TOTAL.
pub fn zip_extract(zip_path: &str, inner_paths: &[String], dest_dir: &str) -> R<Vec<String>> {
    let dest = expand_home(dest_dir);
    if dest_dir.trim().is_empty() {
        return err("destination folder is empty");
    }
    fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    let wanted: Vec<String> = inner_paths
        .iter()
        .map(|p| p.trim_end_matches('/').to_string())
        .collect();
    let rel_of = |name: &str| -> Option<String> {
        if wanted.is_empty() {
            Some(name.to_string())
        } else if wanted.iter().any(|w| name == *w) {
            Some(
                Path::new(name)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            )
        } else if let Some(w) = wanted.iter().find(|w| name.starts_with(&format!("{w}/"))) {
            Some(name[w.len() + 1..].to_string())
        } else {
            None
        }
    };
    // Pre-flight: declared total of the selection vs the cap, so a
    // zip bomb is refused before anything is written.
    {
        let mut ar = open_zip(zip_path)?;
        let mut total: u64 = 0;
        for i in 0..ar.len() {
            let f = ar.by_index(i).map_err(|e| e.to_string())?;
            let name = f.name().replace('\\', "/");
            if !name.ends_with('/') && rel_of(&name).is_some() {
                total = total.saturating_add(f.size());
            }
        }
        check_extract_total(total)?;
    }
    let mut ar = open_zip(zip_path)?;
    let mut written = Vec::new();
    let mut written_bytes: u64 = 0;
    for i in 0..ar.len() {
        let mut f = ar.by_index(i).map_err(|e| e.to_string())?;
        let name = f.name().replace('\\', "/");
        if name.ends_with('/') {
            continue;
        }
        let Some(rel) = rel_of(&name) else { continue };
        if rel.is_empty() {
            continue;
        }
        let mut target = prepare_target(&dest, &rel)?;
        if lexists(&target) {
            let parent = target.parent().unwrap_or(&dest).to_path_buf();
            let base = target
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            target = unique_dest(&parent, &base);
        }
        let mut out = fs::File::create(&target).map_err(|e| e.to_string())?;
        match copy_capped(&mut f, &mut out, MAX_EXTRACT_TOTAL - written_bytes) {
            Ok(n) => written_bytes += n,
            Err(e) => {
                drop(out);
                let _ = fs::remove_file(&target); // no partial file left
                return Err(e);
            }
        }
        written.push(target.to_string_lossy().into_owned());
    }
    if written.is_empty() {
        return err("nothing extracted (empty zip or no match)");
    }
    Ok(written)
}

/// Read one zip entry's bytes (preview), capped.
pub fn zip_read(zip_path: &str, inner: &str, cap: usize) -> R<Vec<u8>> {
    let mut ar = open_zip(zip_path)?;
    let mut f = ar.by_name(inner).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    std::io::Read::by_ref(&mut f)
        .take(cap as u64)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    Ok(buf)
}


// ---------- v27: copy/move + extract with progress/cancel ----------

fn path_total_size(p: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(p) else { return 0 };
    if meta.is_file() { return meta.len(); }
    if meta.is_dir() {
        return fs::read_dir(p).map(|rd| rd.flatten().map(|e| path_total_size(&e.path())).sum()).unwrap_or(0);
    }
    0
}

fn copy_file_progress(src: &Path, dest: &Path, cancel: &std::sync::atomic::AtomicBool,
                      done: &mut u64, total: u64,
                      progress: &mut dyn FnMut(u64, u64, &str)) -> R<()> {
    use std::sync::atomic::Ordering;
    if let Some(parent) = dest.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
    let mut inp = fs::File::open(src).map_err(|e| e.to_string())?;
    let mut out = std::io::BufWriter::with_capacity(1024 * 1024,
        fs::File::create(dest).map_err(|e| e.to_string())?);
    let mut buf = vec![0u8; 256 * 1024];
    let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(out);
            let _ = fs::remove_file(dest);
            return err("취소했어요");
        }
        let n = inp.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 { break; }
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        *done += n as u64;
        progress(*done, total, &name);
    }
    out.flush().map_err(|e| e.to_string())?;
    // Preserve permissions best-effort (fs::copy did this before).
    if let Ok(meta) = fs::metadata(src) { let _ = fs::set_permissions(dest, meta.permissions()); }
    Ok(())
}

fn copy_recursive_progress(src: &Path, dest: &Path, cancel: &std::sync::atomic::AtomicBool,
                           done: &mut u64, total: u64,
                           progress: &mut dyn FnMut(u64, u64, &str)) -> R<()> {
    use std::sync::atomic::Ordering;
    if cancel.load(Ordering::Relaxed) { return err("취소했어요"); }
    let meta = fs::symlink_metadata(src).map_err(|e| e.to_string())?;
    if meta.is_dir() {
        fs::create_dir_all(dest).map_err(|e| e.to_string())?;
        for e in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
            copy_recursive_progress(&e.path(), &dest.join(e.file_name()), cancel, done, total, progress)?;
        }
        Ok(())
    } else if meta.is_file() {
        copy_file_progress(src, dest, cancel, done, total, progress)
    } else if fs::metadata(src).map(|m| m.is_file()).unwrap_or(false) {
        // Symlink to a regular file: copy the target contents.
        copy_file_progress(src, dest, cancel, done, total, progress)
    } else {
        // v28: FIFO/device/broken link — opening would block forever
        // and cancel could never interrupt the read.
        err(format!("특수 파일은 복사하지 않아요: {}", src.display()))
    }
}

/// Copy/move with byte progress and cancel. Same naming/overwrite rules
/// as copy_move_overwrite; a same-filesystem move is a rename (instant,
/// progress jumps), a cross-device move copies then removes the source.
pub fn copy_move_progress(paths: &[String], dest_dir: &str, mv: bool, overwrite: bool,
                          cancel: &std::sync::atomic::AtomicBool,
                          progress: &mut dyn FnMut(u64, u64, &str)) -> R<Vec<String>> {
    use std::sync::atomic::Ordering;
    let dest = expand_home(dest_dir);
    if !dest.is_dir() { return err("destination is not a folder"); }
    let total: u64 = paths.iter().map(|p| path_total_size(&expand_home(p))).sum();
    let mut done: u64 = 0;
    let mut out = Vec::new();
    for p in paths {
        if cancel.load(Ordering::Relaxed) { return err("취소했어요"); }
        let src = expand_home(p);
        let name = src.file_name().ok_or("bad path")?.to_string_lossy().into_owned();
        progress(done, total, &name);
        if !lexists(&src) {
            return err(format!("no such file: {}", src.display()));
        }
        if src.is_dir() && dest_inside_src(&src, &dest) {
            return err(format!("cannot move {name} into itself"));
        }
        let plain_target = dest.join(&name);
        if canonical_same(&src, &plain_target) {
            if mv {
                done += path_total_size(&src);
                out.push(p.clone());
                progress(done, total, &name);
                continue;
            }
            let t = unique_dest(&dest, &name);
            copy_recursive_progress(&src, &t, cancel, &mut done, total, progress)?;
            out.push(t.to_string_lossy().into_owned());
            continue;
        }
        if overwrite {
            // Temp-then-rename (was delete-before-copy): the old target
            // survives a failed/cancelled copy.
            let tmp = temp_sibling(&dest, &name);
            let staged = mv && fs::rename(&src, &tmp).is_ok();
            if staged {
                done += path_total_size(&tmp);
                progress(done, total, &name);
            } else if let Err(e) =
                copy_recursive_progress(&src, &tmp, cancel, &mut done, total, progress)
            {
                let _ = remove_path(&tmp);
                return Err(e);
            }
            if let Err(e) = swap_into_place(&tmp, &plain_target) {
                if staged {
                    let _ = fs::rename(&tmp, &src);
                } else {
                    let _ = remove_path(&tmp);
                }
                return Err(e);
            }
            if mv && !staged {
                remove_path(&src)?;
            }
            out.push(plain_target.to_string_lossy().into_owned());
            continue;
        }
        let target = unique_dest(&dest, &name);
        if mv && fs::rename(&src, &target).is_ok() {
            done += path_total_size(&target);
            progress(done, total, &name);
        } else {
            // On failure remove the partial copy we just made.
            if let Err(e) =
                copy_recursive_progress(&src, &target, cancel, &mut done, total, progress)
            {
                let _ = remove_path(&target);
                return Err(e);
            }
            if mv { remove_path(&src)?; }
        }
        out.push(target.to_string_lossy().into_owned());
    }
    progress(total, total, "");
    Ok(out)
}

/// Extract with byte progress and cancel. Same selection/naming rules
/// as zip_extract; cancelling removes the half-written current file.
pub fn zip_extract_progress(zip_path: &str, inner_paths: &[String], dest_dir: &str,
                            cancel: &std::sync::atomic::AtomicBool,
                            progress: &mut dyn FnMut(u64, u64, &str)) -> R<Vec<String>> {
    use std::sync::atomic::Ordering;
    let dest = expand_home(dest_dir);
    fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    let wanted: Vec<String> = inner_paths.iter().map(|p| p.trim_end_matches('/').to_string()).collect();
    // First pass: total bytes of selected entries.
    let total: u64 = {
        let mut ar = open_zip(zip_path)?;
        let mut t = 0u64;
        for i in 0..ar.len() {
            let f = ar.by_index(i).map_err(|e| e.to_string())?;
            let name = f.name().replace('\\', "/");
            if name.ends_with('/') { continue; }
            let sel = wanted.is_empty() || wanted.iter().any(|w| name == *w || name.starts_with(&format!("{w}/")));
            if sel { t = t.saturating_add(f.size()); }
        }
        t
    };
    // Empty inner_paths = extract all (frontend contract, as zip_extract).
    check_extract_total(total)?;
    let mut ar = open_zip(zip_path)?;
    let mut written = Vec::new();
    let mut done: u64 = 0;
    for i in 0..ar.len() {
        if cancel.load(Ordering::Relaxed) { return err("취소했어요"); }
        let mut f = ar.by_index(i).map_err(|e| e.to_string())?;
        let name = f.name().replace('\\', "/");
        if name.ends_with('/') { continue; }
        let rel: Option<String> = if wanted.is_empty() {
            Some(name.clone())
        } else if wanted.iter().any(|w| name == *w) {
            Some(Path::new(&name).file_name().unwrap_or_default().to_string_lossy().into_owned())
        } else if let Some(w) = wanted.iter().find(|w| name.starts_with(&format!("{w}/"))) {
            Some(name[w.len() + 1..].to_string())
        } else { None };
        let Some(rel) = rel else { continue };
        if rel.is_empty() { continue; }
        let mut target = prepare_target(&dest, &rel)?;
        if lexists(&target) {
            let parent = target.parent().unwrap_or(&dest).to_path_buf();
            let base = target.file_name().unwrap_or_default().to_string_lossy().into_owned();
            target = unique_dest(&parent, &base);
        }
        progress(done, total, &name);
        let mut out = std::io::BufWriter::with_capacity(1024 * 1024,
            fs::File::create(&target).map_err(|e| e.to_string())?);
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            if cancel.load(Ordering::Relaxed) {
                drop(out);
                let _ = fs::remove_file(&target);
                return err("취소했어요");
            }
            let n = f.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 { break; }
            if done.saturating_add(n as u64) > MAX_EXTRACT_TOTAL {
                drop(out);
                let _ = fs::remove_file(&target);
                return err("압축 해제 크기가 상한(50GiB)을 넘어요");
            }
            out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            done += n as u64;
            progress(done, total, &name);
        }
        out.flush().map_err(|e| e.to_string())?;
        written.push(target.to_string_lossy().into_owned());
    }
    if written.is_empty() { return err("nothing extracted (empty zip or no match)"); }
    progress(total, total, "");
    Ok(written)
}

/// Create a zip from selected real paths (fast mode, v27).
pub fn zip_create(dest_zip: &str, paths: &[String]) -> R<String> {
    let cancel = std::sync::atomic::AtomicBool::new(false);
    zip_create_progress(dest_zip, paths, &[], &cancel, &mut |_, _, _| {})
}

// ---------- images: thumbnail + preview as data URLs ----------
use base64::Engine;
fn data_url_jpeg(img: &image::DynamicImage) -> R<String> {
    let mut buf = std::io::Cursor::new(Vec::new());
    img.to_rgb8()
        .write_to(&mut buf, image::ImageFormat::Jpeg)
        .map_err(|e| e.to_string())?;
    Ok(format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(buf.into_inner())
    ))
}
fn thumb_cache_path(path: &Path, size: u32) -> PathBuf {
    let meta = fs::metadata(path).ok();
    let key = format!(
        "{}|{}|{}|{}",
        path.display(),
        meta.as_ref().map(|m| m.len()).unwrap_or(0),
        meta.as_ref().map(mtime).unwrap_or(0),
        size
    );
    // FNV-1a hash, stable across runs
    let mut h: u64 = 0xcbf29ce484222325;
    for b in key.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    home_dir()
        .join(".cache/buffloexplorer/thumbs")
        .join(format!("{h:016x}.jpg"))
}

/// Thumbnail data URL, disk-cached by path+size+mtime. Lazy: only called
/// for visible grid cells from the frontend.
pub fn thumbnail(path: &str, size: u32) -> R<String> {
    let size = size.clamp(32, 384);
    let p = expand_home(path);
    let cache = thumb_cache_path(&p, size);
    if let Ok(data) = fs::read(&cache) {
        return Ok(format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(data)
        ));
    }
    let img = image::open(&p).map_err(|e| e.to_string())?;
    let thumb = img.thumbnail(size, size);
    let mut buf = std::io::Cursor::new(Vec::new());
    thumb
        .to_rgb8()
        .write_to(&mut buf, image::ImageFormat::Jpeg)
        .map_err(|e| e.to_string())?;
    let bytes = buf.into_inner();
    if let Some(parent) = cache.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&cache, &bytes);
    prune_thumb_cache(cache.parent());
    Ok(format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}
/// Keep the on-disk thumbnail cache bounded (oldest first).
fn prune_thumb_cache(dir: Option<&Path>) {
    let Some(dir) = dir else { return };
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut files: Vec<(SystemTime, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            if !m.is_file() {
                return None;
            }
            Some((m.modified().unwrap_or(UNIX_EPOCH), e.path()))
        })
        .collect();
    if files.len() <= 2000 {
        return;
    }
    files.sort_by_key(|(t, _)| *t);
    for (_, f) in files.iter().take(files.len() - 1500) {
        let _ = fs::remove_file(f);
    }
}
/// Larger preview (max dimension), for the right panel and viewer.
pub fn image_preview(path: &str, max: u32) -> R<String> {
    let max = max.clamp(64, 2400);
    let img = image::open(expand_home(path)).map_err(|e| e.to_string())?;
    data_url_jpeg(&img.thumbnail(max, max))
}
pub fn zip_image_preview(zip_path: &str, inner: &str, max: u32) -> R<String> {
    let max = max.clamp(64, 2400);
    let bytes = zip_read(zip_path, inner, 64 * 1024 * 1024)?;
    let img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
    data_url_jpeg(&img.thumbnail(max, max))
}
pub fn text_preview(path: &str, cap: usize) -> R<String> {
    let mut f = fs::File::open(expand_home(path)).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    std::io::Read::by_ref(&mut f)
        .take(cap as u64)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    if buf.contains(&0) {
        return err("binary file");
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}
pub fn zip_text_preview(zip_path: &str, inner: &str, cap: usize) -> R<String> {
    let buf = zip_read(zip_path, inner, cap)?;
    if buf.contains(&0) {
        return err("binary file");
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

// ---------- one-track mp3 test playback (native mpv / ffplay) ----------
// WebKitGTK audio is unreliable (GStreamer), so Preview plays a single
// mp3 through a native player instead: mpv first (IPC socket gives real
// position/duration and pause), ffplay second (SIGSTOP/SIGCONT pause,
// elapsed clock + ffprobe duration). No playlist: one file, then stop.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AudioStatus {
    pub path: String,
    pub player: String,
    pub playing: bool,
    pub paused: bool,
    pub finished: bool,
    pub position: f64,
    pub duration: Option<f64>,
}

fn find_executable(name: &str) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    dirs.push(PathBuf::from("/usr/local/bin"));
    dirs.push(PathBuf::from("/usr/bin"));
    dirs.into_iter().map(|d| d.join(name)).find(|p| p.is_file())
}

/// Which native player would be used, if any ("mpv" preferred).
pub fn audio_player_name() -> Option<String> {
    if find_executable("mpv").is_some() {
        Some("mpv".into())
    } else if find_executable("ffplay").is_some() {
        Some("ffplay".into())
    } else {
        None
    }
}

fn probe_duration(path: &Path) -> Option<f64> {
    let ffprobe = find_executable("ffprobe")?;
    let out = Command::new(ffprobe)
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(path)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|d| *d > 0.0)
}

pub struct AudioPlayer {
    child: Child,
    player: String,
    path: String,
    started: Instant,
    paused_total: Duration,
    paused_since: Option<Instant>,
    duration: Option<f64>,
    socket: Option<PathBuf>,
}

impl AudioPlayer {
    /// Start playing one mp3. Tries mpv, then ffplay; if a player exits
    /// immediately on a longer track it is treated as failed and the next
    /// one is tried. Errors name the reason (no player installed, bad
    /// file, player refused) so the UI can show it instead of silence.
    pub fn play(path: &str) -> R<AudioPlayer> {
        let p = expand_home(path);
        if ext_of(&p.to_string_lossy()) != "mp3" {
            return err("mp3 파일만 재생 테스트할 수 있습니다 (mp3 only)");
        }
        if !p.is_file() {
            return err(format!("파일이 없습니다: {}", p.display()));
        }
        let abs = if p.is_absolute() {
            p.clone()
        } else {
            std::env::current_dir().unwrap_or_default().join(&p)
        };
        let duration = probe_duration(&abs);
        let mut errors: Vec<String> = Vec::new();
        for name in ["mpv", "ffplay"] {
            let Some(exe) = find_executable(name) else {
                continue;
            };
            match Self::spawn(&exe, name, &abs, duration) {
                Ok(mut player) => {
                    // Give it a moment: an instant exit on a real-length
                    // track means codec/audio-device failure, not the end.
                    std::thread::sleep(Duration::from_millis(300));
                    let exited = matches!(player.child.try_wait(), Ok(Some(_)));
                    if exited && duration.map(|d| d > 1.0).unwrap_or(false) {
                        errors.push(format!(
                            "{name}가 바로 종료됐습니다 (코덱/오디오 장치 문제일 수 있음)"
                        ));
                        player.stop();
                        continue;
                    }
                    return Ok(player);
                }
                Err(e) => errors.push(format!("{name}: {e}")),
            }
        }
        if errors.is_empty() {
            err("mpv/ffplay가 설치돼 있지 않습니다. mpv를 설치해 주세요 (예: sudo apt install mpv / sudo pacman -S mpv)")
        } else {
            err(errors.join(" · "))
        }
    }

    fn spawn(exe: &Path, name: &str, abs: &Path, duration: Option<f64>) -> R<AudioPlayer> {
        let mut cmd = Command::new(exe);
        let mut socket = None;
        if name == "mpv" {
            static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let sock = std::env::temp_dir().join(format!(
                "buffloexplorer-mpv-{}-{n}.sock",
                std::process::id()
            ));
            let _ = fs::remove_file(&sock);
            cmd.args([
                "--no-video",
                "--really-quiet",
                "--volume=80",
                &format!("--input-ipc-server={}", sock.display()),
            ])
            .arg("--")
            .arg(abs);
            socket = Some(sock);
        } else {
            cmd.args([
                "-nodisp",
                "-autoexit",
                "-loglevel",
                "error",
                "-volume",
                "80",
            ])
            .arg(abs);
        }
        let child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("실행 실패: {e}"))?;
        Ok(AudioPlayer {
            child,
            player: name.to_string(),
            path: abs.to_string_lossy().into_owned(),
            started: Instant::now(),
            paused_total: Duration::ZERO,
            paused_since: None,
            duration,
            socket,
        })
    }

    fn elapsed(&self) -> f64 {
        let paused_now = self
            .paused_since
            .map(|t| t.elapsed())
            .unwrap_or(Duration::ZERO);
        self.started
            .elapsed()
            .saturating_sub(self.paused_total + paused_now)
            .as_secs_f64()
    }

    /// mpv IPC round-trip; returns the raw JSON response line.
    #[cfg(unix)]
    fn mpv_ipc(&self, command_json: &str) -> Option<String> {
        use std::io::{BufRead, BufReader};
        use std::os::unix::net::UnixStream;
        let sock = self.socket.as_ref()?;
        let mut stream = UnixStream::connect(sock).ok()?;
        stream
            .set_read_timeout(Some(Duration::from_millis(400)))
            .ok()?;
        stream
            .write_all(format!("{command_json}\n").as_bytes())
            .ok()?;
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).ok()?;
        Some(line)
    }
    #[cfg(not(unix))]
    fn mpv_ipc(&self, _command_json: &str) -> Option<String> {
        None
    }

    fn mpv_number(&self, property: &str) -> Option<f64> {
        let resp = self.mpv_ipc(&format!(
            "{{\"command\":[\"get_property\",\"{property}\"]}}"
        ))?;
        let after = resp.split("\"data\":").nth(1)?;
        let num: String = after
            .trim_start()
            .chars()
            .take_while(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | 'e' | 'E' | '+'))
            .collect();
        num.parse().ok()
    }

    pub fn status(&mut self) -> AudioStatus {
        let finished = matches!(self.child.try_wait(), Ok(Some(_)));
        let paused = self.paused_since.is_some();
        let (mut position, mut duration) = (self.elapsed(), self.duration);
        if self.player == "mpv" && !finished {
            if let Some(pos) = self.mpv_number("time-pos") {
                position = pos;
            }
            if let Some(dur) = self.mpv_number("duration") {
                if dur > 0.0 {
                    duration = Some(dur);
                }
            }
        }
        if finished {
            if let Some(d) = duration {
                position = position.min(d);
            }
        } else if let Some(d) = duration {
            position = position.min(d);
        }
        AudioStatus {
            path: self.path.clone(),
            player: self.player.clone(),
            playing: !finished && !paused,
            paused,
            finished,
            position,
            duration,
        }
    }

    /// Pause if playing, resume if paused. Returns the new status.
    pub fn toggle_pause(&mut self) -> R<AudioStatus> {
        if matches!(self.child.try_wait(), Ok(Some(_))) {
            return err("이미 재생이 끝났습니다");
        }
        let want_pause = self.paused_since.is_none();
        if self.player == "mpv" {
            let resp = self.mpv_ipc(&format!(
                "{{\"command\":[\"set_property\",\"pause\",{want_pause}]}}"
            ));
            if resp.is_none() {
                return err("mpv 일시정지 명령이 닿지 않았습니다");
            }
        } else {
            #[cfg(unix)]
            {
                let sig = if want_pause {
                    libc::SIGSTOP
                } else {
                    libc::SIGCONT
                };
                let rc = unsafe { libc::kill(self.child.id() as libc::pid_t, sig) };
                if rc != 0 {
                    return err("ffplay 일시정지 신호 실패");
                }
            }
            #[cfg(not(unix))]
            return err("이 플랫폼에서는 ffplay 일시정지를 지원하지 않습니다");
        }
        if want_pause {
            self.paused_since = Some(Instant::now());
        } else if let Some(since) = self.paused_since.take() {
            self.paused_total += since.elapsed();
        }
        Ok(self.status())
    }

    pub fn stop(&mut self) {
        #[cfg(unix)]
        if self.paused_since.is_some() {
            // A stopped (SIGSTOP) ffplay must be continued before kill.
            unsafe {
                libc::kill(self.child.id() as libc::pid_t, libc::SIGCONT);
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(sock) = &self.socket {
            let _ = fs::remove_file(sock);
        }
    }
}
impl Drop for AudioPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

// ---------- git client (git CLI; credentials never read or logged) ----------
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct GitFile {
    pub path: String,
    pub index: String,
    pub worktree: String,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct GitStatus {
    pub is_repo: bool,
    pub root: String,
    pub branch: String,
    pub ahead: i64,
    pub behind: i64,
    pub files: Vec<GitFile>,
}
fn git(dir: &Path, args: &[&str]) -> R<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0") // never hang asking for a password
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("git 실행 실패: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() {
        Ok(stdout)
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        Err(mask_secrets(&format!("{}{}", stdout.trim(), stderr.trim())))
    }
}
/// Strip anything credential-looking from git output before it reaches UI/logs.
pub fn mask_secrets(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for token in s.split_whitespace() {
        if token.contains("://") && token.contains('@') {
            if let Some((scheme, rest)) = token.split_once("://") {
                if let Some((_cred, host)) = rest.rsplit_once('@') {
                    out.push_str(&format!("{scheme}://***@{host} "));
                    continue;
                }
            }
        }
        out.push_str(token);
        out.push(' ');
    }
    out.trim().to_string()
}

pub fn parse_porcelain_z(text: &str) -> Vec<GitFile> {
    let mut out = Vec::new();
    let mut fields = text.split('\0').filter(|f| !f.is_empty());
    while let Some(field) = fields.next() {
        let bytes = field.as_bytes();
        if bytes.len() < 4 || bytes[2] != b' ' {
            continue;
        }
        let (x, y) = (bytes[0] as char, bytes[1] as char);
        if x == 'R' || x == 'C' || y == 'R' || y == 'C' {
            let _ = fields.next(); // origin path field
        }
        out.push(GitFile {
            index: x.to_string(),
            worktree: y.to_string(),
            path: field[3..].to_string(),
        });
    }
    out
}
pub fn git_status(dir: &str) -> GitStatus {
    let d = expand_home(dir);
    let empty = GitStatus {
        is_repo: false,
        root: String::new(),
        branch: String::new(),
        ahead: 0,
        behind: 0,
        files: vec![],
    };
    let Ok(root) = git(&d, &["rev-parse", "--show-toplevel"]) else {
        return empty;
    };
    let root = root.trim().to_string();
    let branch = git(&d, &["branch", "--show-current"])
        .unwrap_or_default()
        .trim()
        .to_string();
    let (mut ahead, mut behind) = (0i64, 0i64);
    if let Ok(counts) = git(
        &d,
        &["rev-list", "--left-right", "--count", "HEAD...@{upstream}"],
    ) {
        let mut it = counts.split_whitespace();
        ahead = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        behind = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    }
    let mut files = Vec::new();
    // -z: NUL-separated, unquoted paths (spaces/newlines/quotes in file
    // names survive); rename/copy entries carry the origin path as the
    // following NUL field.
    if let Ok(porcelain) = git(&d, &["status", "--porcelain=v1", "-z", "-uall"]) {
        files = parse_porcelain_z(&porcelain);
    }
    GitStatus {
        is_repo: true,
        root,
        branch,
        ahead,
        behind,
        files,
    }
}
pub fn git_diff(dir: &str, file: &str, staged: bool) -> R<String> {
    let d = expand_home(dir);
    let mut args = vec!["diff"];
    if staged {
        args.push("--cached");
    }
    args.push("--");
    args.push(file);
    git(&d, &args)
}
pub fn git_stage(dir: &str, files: &[String]) -> R<String> {
    let mut args = vec!["add", "--"];
    args.extend(files.iter().map(|s| s.as_str()));
    git(&expand_home(dir), &args).map(|_| "staged".into())
}
pub fn git_unstage(dir: &str, files: &[String]) -> R<String> {
    let mut args = vec!["restore", "--staged", "--"];
    args.extend(files.iter().map(|s| s.as_str()));
    git(&expand_home(dir), &args).map(|_| "unstaged".into())
}
pub fn git_commit(dir: &str, message: &str) -> R<String> {
    if message.trim().is_empty() {
        return err("commit message is empty");
    }
    git(&expand_home(dir), &["commit", "-m", message])
}
pub fn git_sync(dir: &str, op: &str) -> R<String> {
    let args: &[&str] = match op {
        "pull" => &["pull", "--ff-only"],
        "push" => &["push"],
        "fetch" => &["fetch", "--all", "--prune"],
        _ => return err("unknown git op"),
    };
    git(&expand_home(dir), args)
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct GitLog {
    pub hash: String,
    pub date: String,
    pub author: String,
    pub subject: String,
}
pub fn git_log(dir: &str, limit: usize) -> R<Vec<GitLog>> {
    let n = format!("-{}", limit.clamp(1, 1000));
    let out = git(
        &expand_home(dir),
        &[
            "log",
            &n,
            "--date=short",
            "--pretty=format:%h%x1f%ad%x1f%an%x1f%s",
        ],
    )?;
    Ok(out
        .lines()
        .filter_map(|l| {
            let mut p = l.split('\u{1f}');
            Some(GitLog {
                hash: p.next()?.into(),
                date: p.next()?.into(),
                author: p.next()?.into(),
                subject: p.next()?.into(),
            })
        })
        .collect())
}
pub fn git_init(dir: &str) -> R<String> {
    git(&expand_home(dir), &["init"])
}
pub fn git_clone(url: &str, dest_parent: &str) -> R<String> {
    let url = url.trim();
    if url.is_empty() || url.starts_with('-') || url.chars().any(|c| c.is_control()) {
        return err("clone 주소가 올바르지 않아요");
    }
    let parent = expand_home(dest_parent.trim());
    if !parent.is_dir() {
        return err(format!("받을 폴더가 없어요: {}", parent.display()));
    }
    let out = Command::new("git")
        .arg("-C")
        .arg(&parent)
        // `--` so a URL can never be read as a git option
        // (e.g. --upload-pack=<cmd>).
        .args(["clone", "--", url])
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(mask_secrets(&String::from_utf8_lossy(&out.stderr)))
    } else {
        Err(mask_secrets(&String::from_utf8_lossy(&out.stderr)))
    }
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
        /// Spawn the user's shell in cwd on a real pseudo-terminal.
        /// Reader thread calls on_data with raw output chunks.
        pub fn spawn<F>(cwd: &str, cols: u16, rows: u16, on_data: F) -> R<Pty>
        where
            F: Fn(Vec<u8>) + Send + 'static,
        {
            let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".into());
            let cwd = expand_home(cwd);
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
            // v28: build C strings BEFORE fork — allocating in the
            // forked child of a multithreaded process can deadlock.
            let c_cwd = std::ffi::CString::new(cwd.to_string_lossy().as_bytes())
                .unwrap_or_else(|_| std::ffi::CString::new("/").unwrap());
            let c_shell = std::ffi::CString::new(shell.clone())
                .unwrap_or_else(|_| std::ffi::CString::new("/bin/sh").unwrap());
            let argv0 = std::ffi::CString::new(
                shell.rsplit('/').next().unwrap_or("sh"),
            )
            .unwrap_or_else(|_| std::ffi::CString::new("sh").unwrap());
            let term = std::ffi::CString::new("TERM=xterm-256color").unwrap();
            let pid = unsafe { libc::fork() };
            if pid < 0 {
                unsafe {
                    libc::close(master);
                    libc::close(slave);
                }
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
                    libc::chdir(c_cwd.as_ptr());
                    libc::putenv(term.as_ptr() as *mut _);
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
            // v28: kill the whole session group, then actually reap
            // (WNOHANG once left a zombie per shell). Idempotent.
            if self.child > 0 {
                unsafe {
                    libc::kill(-self.child, libc::SIGHUP);
                    libc::kill(self.child, libc::SIGHUP);
                    let mut status = 0;
                    let mut reaped = false;
                    for _ in 0..50 {
                        let r = libc::waitpid(self.child, &mut status, libc::WNOHANG);
                        if r == self.child || r < 0 {
                            reaped = true;
                            break;
                        }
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

// ---- v20: hover file info (permissions/owner/items/image size) ----
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FileInfo {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub size: u64,
    pub modified: i64,
    pub created: i64,
    pub permissions: String,
    pub owner: String,
    /// Direct children count for folders (capped), None for files.
    pub items: Option<u64>,
    pub items_capped: bool,
    pub image_width: Option<u32>,
    pub image_height: Option<u32>,
}
fn perm_string(mode: u32) -> String {
    let mut s = String::new();
    for (bit, ch) in [
        (0o400, 'r'), (0o200, 'w'), (0o100, 'x'),
        (0o040, 'r'), (0o020, 'w'), (0o010, 'x'),
        (0o004, 'r'), (0o002, 'w'), (0o001, 'x'),
    ] {
        s.push(if mode & bit != 0 { ch } else { '-' });
    }
    format!("{s} ({:o})", mode & 0o7777)
}
fn owner_name(uid: u32) -> String {
    if let Ok(passwd) = fs::read_to_string("/etc/passwd") {
        for line in passwd.lines() {
            let f: Vec<&str> = line.split(':').collect();
            if f.len() > 2 && f[2].parse::<u32>().ok() == Some(uid) {
                return format!("{} ({uid})", f[0]);
            }
        }
    }
    uid.to_string()
}
/// Image dimensions from the file header only (PNG/GIF/BMP/JPEG/WebP).
fn image_dims(p: &Path) -> (Option<u32>, Option<u32>) {
    let mut buf = [0u8; 65536];
    let n = match fs::File::open(p).and_then(|mut f| f.read(&mut buf)) {
        Ok(n) => n,
        Err(_) => return (None, None),
    };
    let b = &buf[..n];
    let be32 = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let le16 = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]) as u32;
    let le32 = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    if b.len() >= 24 && &b[..8] == b"\x89PNG\r\n\x1a\n" {
        return (Some(be32(16)), Some(be32(20)));
    }
    if b.len() >= 10 && (&b[..6] == b"GIF87a" || &b[..6] == b"GIF89a") {
        return (Some(le16(6)), Some(le16(8)));
    }
    if b.len() >= 26 && &b[..2] == b"BM" {
        return (Some(le32(18)), Some((le32(22) as i32).unsigned_abs()));
    }
    if b.len() >= 30 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        if &b[12..16] == b"VP8X" {
            let w = 1 + (b[24] as u32 | (b[25] as u32) << 8 | (b[26] as u32) << 16);
            let h = 1 + (b[27] as u32 | (b[28] as u32) << 8 | (b[29] as u32) << 16);
            return (Some(w), Some(h));
        }
        if &b[12..16] == b"VP8 " && b.len() >= 30 {
            return (Some(le16(26) & 0x3fff), Some(le16(28) & 0x3fff));
        }
        if &b[12..16] == b"VP8L" && b.len() >= 25 {
            let v = le32(21);
            return (Some((v & 0x3fff) + 1), Some(((v >> 14) & 0x3fff) + 1));
        }
    }
    if b.len() >= 4 && b[0] == 0xff && b[1] == 0xd8 {
        let mut i = 2usize;
        while i + 9 < b.len() {
            if b[i] != 0xff {
                break;
            }
            let marker = b[i + 1];
            let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
            if (0xc0..=0xcf).contains(&marker) && marker != 0xc4 && marker != 0xc8 && marker != 0xcc {
                let h = u16::from_be_bytes([b[i + 5], b[i + 6]]) as u32;
                let w = u16::from_be_bytes([b[i + 7], b[i + 8]]) as u32;
                return (Some(w), Some(h));
            }
            if len < 2 {
                break;
            }
            i += 2 + len;
        }
    }
    (None, None)
}
pub fn file_info(path: &str) -> R<FileInfo> {
    use std::os::unix::fs::MetadataExt;
    let p = expand_home(path);
    let link_meta = fs::symlink_metadata(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    let meta = fs::metadata(&p).unwrap_or_else(|_| link_meta.clone());
    let is_dir = meta.is_dir();
    let (items, items_capped) = if is_dir {
        match fs::read_dir(&p) {
            Ok(rd) => {
                let mut count = 0u64;
                let mut capped = false;
                for _ in rd {
                    count += 1;
                    if count >= 10000 {
                        capped = true;
                        break;
                    }
                }
                (Some(count), capped)
            }
            Err(_) => (None, false),
        }
    } else {
        (None, false)
    };
    let name = p
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.to_string_lossy().into_owned());
    let (image_width, image_height) = if !is_dir && is_image_name(&name) {
        image_dims(&p)
    } else {
        (None, None)
    };
    Ok(FileInfo {
        name,
        path: p.to_string_lossy().into_owned(),
        is_dir,
        is_symlink: link_meta.file_type().is_symlink(),
        size: if is_dir { 0 } else { meta.len() },
        modified: mtime(&meta),
        created: meta
            .created()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0),
        permissions: perm_string(meta.mode()),
        owner: owner_name(meta.uid()),
        items,
        items_capped,
        image_width,
        image_height,
    })
}

// ---------- v21: compress with progress/cancel + zip backup ----------

fn collect_files(src: &Path, arc: &str, out: &mut Vec<(PathBuf, String, u64)>) -> R<()> {
    let meta = fs::symlink_metadata(src).map_err(|e| e.to_string())?;
    if meta.is_dir() {
        let mut entries: Vec<_> = fs::read_dir(src)
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();
        entries.sort_by_key(|e| e.file_name());
        if entries.is_empty() {
            out.push((src.to_path_buf(), format!("{arc}/"), 0));
        }
        for e in entries {
            collect_files(
                &e.path(),
                &format!("{arc}/{}", e.file_name().to_string_lossy()),
                out,
            )?;
        }
    } else if meta.is_file() {
        out.push((src.to_path_buf(), arc.to_string(), meta.len()));
    }
    // symlinks/special files are skipped (not followed)
    Ok(())
}

/// Compression speed choice (v27). Fast is the default: deflate
/// level 1. Normal is the old default (level 6), Max is level 9.
/// Already-compressed files are stored uncompressed in every mode.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CompressMode {
    Fast,
    Normal,
    Max,
}
impl CompressMode {
    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "normal" | "보통" => CompressMode::Normal,
            "max" | "maximum" | "최대" => CompressMode::Max,
            _ => CompressMode::Fast,
        }
    }
    pub fn level(self) -> i64 {
        match self {
            CompressMode::Fast => 1,
            CompressMode::Normal => 6,
            CompressMode::Max => 9,
        }
    }
}
impl Default for CompressMode {
    fn default() -> Self { CompressMode::Fast }
}

/// Extensions that are already compressed: deflating them again only
/// burns time, so they go into the zip Stored (no compression).
pub fn is_precompressed_name(name: &str) -> bool {
    matches!(
        ext_of(name).as_str(),
        "mp3" | "jpg" | "jpeg" | "png" | "gif" | "mp4" | "mkv" | "avi"
            | "webp" | "zip" | "7z" | "rar" | "gz" | "xz" | "zst" | "bz2"
            | "apk" | "appimage" | "ogg" | "opus" | "flac" | "m4a" | "aac"
            | "mov" | "webm" | "heic" | "heif" | "jar" | "war" | "deb"
            | "rpm" | "tgz" | "tbz2" | "lz4" | "br" | "cab" | "iso"
    ) || name.to_ascii_lowercase().ends_with(".tar.gz")
        || name.to_ascii_lowercase().ends_with(".tar.xz")
        || name.to_ascii_lowercase().ends_with(".tar.zst")
}

fn zip_opts_for(name: &str, mode: CompressMode) -> zip::write::SimpleFileOptions {
    if is_precompressed_name(name) {
        zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored)
    } else {
        zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .compression_level(Some(mode.level()))
    }
}

type ZipEntrySpec = (PathBuf, String, u64);

fn write_entries<W: Write + std::io::Seek>(
    zw: &mut zip::ZipWriter<W>,
    files: &[ZipEntrySpec],
    mode: CompressMode,
    cancel: &std::sync::atomic::AtomicBool,
    done: &mut u64,
    total: u64,
    progress: &mut dyn FnMut(u64, u64, &str),
) -> R<()> {
    use std::sync::atomic::Ordering;
    let mut buf = vec![0u8; 256 * 1024];
    for (src, arc, _size) in files {
        if cancel.load(Ordering::Relaxed) {
            return err("취소했어요");
        }
        progress(*done, total, arc);
        if arc.ends_with('/') {
            zw.add_directory(arc, zip_opts_for(arc, mode)).map_err(|e| e.to_string())?;
            continue;
        }
        zw.start_file(arc, zip_opts_for(arc, mode)).map_err(|e| e.to_string())?;
        let mut f = fs::File::open(src).map_err(|e| e.to_string())?;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return err("취소했어요");
            }
            let n = f.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            zw.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            *done += n as u64;
            progress(*done, total, arc);
        }
    }
    Ok(())
}

/// Zip `paths` (each stored under its basename, duplicates suffixed),
/// reporting (done_bytes, total_bytes, name) and honouring `cancel`.
/// On cancel/error the partial zip is removed. Fast mode by default.
pub fn zip_create_progress(
    dest_zip: &str,
    paths: &[String],
    extra: &[(String, Vec<u8>)],
    cancel: &std::sync::atomic::AtomicBool,
    progress: &mut dyn FnMut(u64, u64, &str),
) -> R<String> {
    zip_create_progress_with_mode(dest_zip, paths, extra, CompressMode::Fast, cancel, progress)
}

pub fn zip_create_progress_with_mode(
    dest_zip: &str,
    paths: &[String],
    extra: &[(String, Vec<u8>)],
    mode: CompressMode,
    cancel: &std::sync::atomic::AtomicBool,
    progress: &mut dyn FnMut(u64, u64, &str),
) -> R<String> {
    use std::sync::atomic::Ordering;
    let dest = expand_home(dest_zip);
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    // v28: write to a temp sibling and rename on success, so cancel/
    // error never destroys a pre-existing dest, and a dest inside the
    // source folder is never read while being written.
    static ZIP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let tmp_dest = dest.with_file_name(format!(
        ".{}.tmp-{}-{}",
        dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "out.zip".into()),
        std::process::id(),
        ZIP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let mut files: Vec<ZipEntrySpec> = Vec::new();
    let mut used: Vec<String> = extra.iter().map(|(n, _)| n.clone()).collect();
    for p in paths {
        let src = expand_home(p);
        if !src.exists() {
            return err(format!("없는 경로예요: {}", src.display()));
        }
        let mut base = src
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "folder".into());
        if used.contains(&base) {
            let mut n = 2;
            while used.contains(&format!("{base} ({n})")) {
                n += 1;
            }
            base = format!("{base} ({n})");
        }
        used.push(base.clone());
        collect_files(&src, &base, &mut files)?;
    }
    // Exclude the destination itself if it sits inside a source folder.
    {
        let dest_canon = fs::canonicalize(&dest).ok();
        files.retain(|(src, _, _)| {
            src != &dest && src != &tmp_dest
                && match (&dest_canon, fs::canonicalize(src)) {
                    (Some(d), Ok(c)) => &c != d,
                    _ => true,
                }
        });
    }
    let extra_total: u64 = extra.iter().map(|(_, d)| d.len() as u64).sum();
    let total: u64 = files.iter().map(|f| f.2).sum::<u64>() + extra_total;
    let compressible: u64 = files
        .iter()
        .filter(|f| !f.1.ends_with('/') && !is_precompressed_name(&f.1))
        .map(|f| f.2)
        .sum();
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .clamp(1, 8);
    // Parallel only when it can actually help: several files and enough
    // compressible bytes. Each worker compresses a contiguous chunk into
    // a temporary zip on the same filesystem; the final zip raw-copies
    // the already-compressed entries in the original order (no second
    // compression pass, streaming, bounded memory).
    let parallel = workers > 1 && files.len() >= 4 && total >= 16 * 1024 * 1024
        && compressible >= 8 * 1024 * 1024;

    let result = (|| -> R<()> {
        if !parallel {
            let file = fs::File::create(&tmp_dest).map_err(|e| e.to_string())?;
            let mut zw = zip::ZipWriter::new(std::io::BufWriter::with_capacity(1024 * 1024, file));
            let mut done: u64 = 0;
            for (name, data) in extra {
                if cancel.load(Ordering::Relaxed) {
                    return err("취소했어요");
                }
                zw.start_file(name, zip_opts_for(name, mode)).map_err(|e| e.to_string())?;
                zw.write_all(data).map_err(|e| e.to_string())?;
                done += data.len() as u64;
                progress(done, total, name);
            }
            write_entries(&mut zw, &files, mode, cancel, &mut done, total, progress)?;
            zw.finish().map_err(|e| e.to_string())?;
            progress(total, total, "");
            return Ok(());
        }

        // Split into contiguous, work-balanced chunks (stored files are
        // mostly I/O, deflated files are CPU work).
        let weight = |f: &ZipEntrySpec| -> u64 {
            if f.1.ends_with('/') {
                0
            } else if is_precompressed_name(&f.1) {
                f.2 / 16 + 1
            } else {
                f.2 + 1
            }
        };
        let total_weight: u64 = files.iter().map(weight).sum();
        let target = (total_weight / workers as u64).max(1);
        let mut chunks: Vec<&[ZipEntrySpec]> = Vec::new();
        let mut start = 0usize;
        let mut acc = 0u64;
        for i in 0..files.len() {
            acc += weight(&files[i]);
            let last = i + 1 == files.len();
            if (acc >= target && chunks.len() + 1 < workers && !last) || last {
                chunks.push(&files[start..=i]);
                start = i + 1;
                acc = 0;
            }
        }
        if chunks.len() < 2 {
            // Fell back to one chunk: do it sequentially in place.
            let file = fs::File::create(&tmp_dest).map_err(|e| e.to_string())?;
            let mut zw = zip::ZipWriter::new(std::io::BufWriter::with_capacity(1024 * 1024, file));
            let mut done: u64 = 0;
            for (name, data) in extra {
                zw.start_file(name, zip_opts_for(name, mode)).map_err(|e| e.to_string())?;
                zw.write_all(data).map_err(|e| e.to_string())?;
                done += data.len() as u64;
                progress(done, total, name);
            }
            write_entries(&mut zw, &files, mode, cancel, &mut done, total, progress)?;
            zw.finish().map_err(|e| e.to_string())?;
            progress(total, total, "");
            return Ok(());
        }

        let parent = dest.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp_dir = parent.join(format!(".buffloexplorer-zip-{}-{}-{}", std::process::id(), stamp, ZIP_SEQ.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
        let cleanup = |tmp_dir: &Path| {
            let _ = fs::remove_dir_all(tmp_dir);
        };

        let done_atomic = std::sync::atomic::AtomicU64::new(extra_total);
        let current = std::sync::Mutex::new(String::new());
        let chunk_paths: Vec<PathBuf> = (0..chunks.len())
            .map(|i| tmp_dir.join(format!("chunk-{i}.zip")))
            .collect();

        let worker_result: R<()> = std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for (chunk, chunk_path) in chunks.iter().zip(chunk_paths.iter()) {
                let done_atomic = &done_atomic;
                let current = &current;
                handles.push(scope.spawn(move || -> R<()> {
                    let file = fs::File::create(chunk_path).map_err(|e| e.to_string())?;
                    let mut zw = zip::ZipWriter::new(
                        std::io::BufWriter::with_capacity(1024 * 1024, file));
                    let mut local_done: u64 = 0;
                    let mut last_reported: u64 = 0;
                    let mut cb = |d: u64, _t: u64, name: &str| {
                        if d > last_reported {
                            done_atomic.fetch_add(d - last_reported, Ordering::Relaxed);
                            last_reported = d;
                        }
                        if !name.is_empty() {
                            if let Ok(mut cur) = current.lock() {
                                if *cur != name {
                                    *cur = name.to_string();
                                }
                            }
                        }
                    };
                    write_entries(&mut zw, chunk, mode, cancel, &mut local_done, 0, &mut cb)?;
                    zw.finish().map_err(|e| e.to_string())?;
                    Ok(())
                }));
            }
            // Poll progress on this thread while workers compress.
            loop {
                let done = done_atomic.load(Ordering::Relaxed).min(total);
                let name = current.lock().map(|c| c.clone()).unwrap_or_default();
                progress(done, total, &name);
                if handles.iter().all(|h| h.is_finished()) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            for h in handles {
                match h.join() {
                    Ok(r) => r?,
                    Err(_) => return err("압축 작업이 중단됐어요"),
                }
            }
            Ok(())
        });
        if let Err(e) = worker_result {
            cleanup(&tmp_dir);
            return Err(e);
        }
        if cancel.load(Ordering::Relaxed) {
            cleanup(&tmp_dir);
            return err("취소했어요");
        }

        // Merge: extra entries first, then raw-copy chunk entries in order.
        let merge_result = (|| -> R<()> {
            let file = fs::File::create(&tmp_dest).map_err(|e| e.to_string())?;
            let mut zw = zip::ZipWriter::new(std::io::BufWriter::with_capacity(1024 * 1024, file));
            for (name, data) in extra {
                zw.start_file(name, zip_opts_for(name, mode)).map_err(|e| e.to_string())?;
                zw.write_all(data).map_err(|e| e.to_string())?;
            }
            for chunk_path in &chunk_paths {
                if cancel.load(Ordering::Relaxed) {
                    return err("취소했어요");
                }
                let f = fs::File::open(chunk_path).map_err(|e| e.to_string())?;
                let mut ar = zip::ZipArchive::new(std::io::BufReader::with_capacity(1024 * 1024, f))
                    .map_err(|e| e.to_string())?;
                for i in 0..ar.len() {
                    if cancel.load(Ordering::Relaxed) {
                        return err("취소했어요");
                    }
                    let entry = ar.by_index(i).map_err(|e| e.to_string())?;
                    zw.raw_copy_file(entry).map_err(|e| e.to_string())?;
                }
            }
            zw.finish().map_err(|e| e.to_string())?;
            Ok(())
        })();
        cleanup(&tmp_dir);
        merge_result?;
        progress(total, total, "");
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp_dest);
        return Err(e);
    }
    fs::rename(&tmp_dest, &dest).map_err(|e| {
        let _ = fs::remove_file(&tmp_dest);
        e.to_string()
    })?;
    Ok(dest.to_string_lossy().into_owned())
}

#[derive(Serialize, Clone, Debug)]
pub struct BackupPreset {
    pub name: String,
    pub path: String,
    pub exists: bool,
}

/// System-settings folders a user commonly backs up. Only folders that
/// actually exist are marked exists=true; the UI shows the rest as absent.
pub fn backup_presets() -> Vec<BackupPreset> {
    let home = home_dir();
    let cand: Vec<(&str, PathBuf)> = vec![
        ("전체 설정 (~/.config)", home.join(".config")),
        ("앱 데이터 (~/.local/share)", home.join(".local/share")),
        ("KDE/Plasma 설정 파일들 (~/.config 안)", home.join(".config/plasma-org.kde.plasma.desktop-appletsrc")),
        ("Firefox 프로필 (~/.mozilla)", home.join(".mozilla")),
        ("Chrome 프로필", home.join(".config/google-chrome")),
        ("Chromium 프로필", home.join(".config/chromium")),
        ("VS Code 설정", home.join(".config/Code")),
        ("SSH 키·설정 (~/.ssh)", home.join(".ssh")),
        ("문서 (~/Documents)", home.join("Documents")),
    ];
    cand.into_iter()
        .map(|(name, p)| BackupPreset {
            name: name.to_string(),
            exists: p.exists(),
            path: p.to_string_lossy().into_owned(),
        })
        .collect()
}

fn backup_stamp() -> String {
    // local time via `date` (no chrono dependency, same as backup_net)
    std::process::Command::new("date")
        .arg("+%Y%m%d-%H%M%S")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "backup".into())
}

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Back up `srcs` into ONE dated zip in dest_dir:
/// `<label>-YYYYMMDD-HHMMSS.zip`, with a manifest recording the original
/// absolute paths so restore can put things back where they came from.
pub fn backup_create_zip(
    srcs: &[String],
    dest_dir: &str,
    label: &str,
    cancel: &std::sync::atomic::AtomicBool,
    progress: &mut dyn FnMut(u64, u64, &str),
) -> R<String> {
    backup_create_zip_with_mode(srcs, dest_dir, label, CompressMode::Fast, cancel, progress)
}

pub fn backup_create_zip_with_mode(
    srcs: &[String],
    dest_dir: &str,
    label: &str,
    mode: CompressMode,
    cancel: &std::sync::atomic::AtomicBool,
    progress: &mut dyn FnMut(u64, u64, &str),
) -> R<String> {
    let srcs: Vec<String> = srcs
        .iter()
        .map(|s| expand_home(s.trim()).to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .collect();
    if srcs.is_empty() {
        return err("백업할 폴더를 먼저 고르세요");
    }
    for s in &srcs {
        if !Path::new(s).exists() {
            return err(format!("백업할 경로가 없어요: {s}"));
        }
    }
    let dest = expand_home(dest_dir.trim());
    if dest.as_os_str().is_empty() {
        return err("저장할 폴더(B)를 먼저 지정하세요");
    }
    fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    let label: String = label
        .chars()
        .map(|c| if c.is_alphanumeric() || "-_".contains(c) { c } else { '-' })
        .collect();
    let label = if label.trim_matches('-').is_empty() {
        if srcs.len() == 1 {
            Path::new(&srcs[0])
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "backup".into())
        } else {
            "backup".into()
        }
    } else {
        label
    };
    let zip_path = dest.join(format!("{label}-{}.zip", backup_stamp()));
    let manifest = format!(
        "{{\"app\":\"buffloexplorer\",\"kind\":\"backup\",\"created\":\"{}\",\"sources\":[{}]}}\n",
        backup_stamp(),
        srcs.iter()
            .map(|s| format!("\"{}\"", json_escape(s)))
            .collect::<Vec<_>>()
            .join(",")
    );
    zip_create_progress_with_mode(
        &zip_path.to_string_lossy(),
        &srcs,
        &[(
            "bufflo-backup-manifest.json".to_string(),
            manifest.into_bytes(),
        )],
        mode,
        cancel,
        progress,
    )
}

#[derive(Serialize, Clone, Debug)]
pub struct BackupItem {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub modified: i64,
    pub is_zip: bool,
    pub sources: Vec<String>,
}

fn backup_sources(zip_path: &Path) -> Vec<String> {
    let Ok(data) = zip_read(
        &zip_path.to_string_lossy(),
        "bufflo-backup-manifest.json",
        1 << 20,
    ) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&data);
    let Some(start) = text.find("\"sources\":[") else {
        return Vec::new();
    };
    let rest = &text[start + 11..];
    let Some(end) = rest.find(']') else {
        return Vec::new();
    };
    // tiny string-array parser (paths we wrote, \" and \\ escapes)
    let mut out = Vec::new();
    let mut chars = rest[..end].chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            let mut s = String::new();
            while let Some(c) = chars.next() {
                if c == '\\' {
                    if let Some(n) = chars.next() {
                        s.push(n);
                    }
                } else if c == '"' {
                    break;
                } else {
                    s.push(c);
                }
            }
            out.push(s);
        }
    }
    out
}

/// List backups in dest_dir: dated zips (new) and old backup folders.
pub fn backup_list2(dest_dir: &str) -> R<Vec<BackupItem>> {
    let dir = expand_home(dest_dir.trim());
    let mut out = Vec::new();
    let rd = fs::read_dir(&dir).map_err(|e| format!("백업 폴더 읽기 실패: {e}"))?;
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        let meta = e.metadata().ok();
        let is_zip = p.is_file() && name.to_lowercase().ends_with(".zip");
        if !is_zip && !p.is_dir() {
            continue;
        }
        out.push(BackupItem {
            sources: if is_zip { backup_sources(&p) } else { Vec::new() },
            path: p.to_string_lossy().into_owned(),
            name,
            size: meta.as_ref().map(|m| m.len()).unwrap_or(0),
            modified: meta.as_ref().map(mtime).unwrap_or(0),
            is_zip,
        });
    }
    out.sort_by(|a, b| b.modified.cmp(&a.modified).then(b.name.cmp(&a.name)));
    Ok(out)
}

/// Restore a backup zip. target_dir empty = back to the original
/// locations recorded in the manifest (each top entry goes to the
/// parent of its original path). Otherwise everything is extracted
/// under target_dir. Existing files ARE overwritten (UI confirms first).
pub fn backup_restore_zip(
    zip_path: &str,
    target_dir: &str,
    cancel: &std::sync::atomic::AtomicBool,
    progress: &mut dyn FnMut(u64, u64, &str),
) -> R<String> {
    use std::sync::atomic::Ordering;
    let zp = expand_home(zip_path.trim());
    let sources = backup_sources(&zp);
    let target = target_dir.trim();
    // map top-level entry name -> destination base dir
    let mut bases: Vec<(String, PathBuf)> = Vec::new();
    if target.is_empty() {
        if sources.is_empty() {
            return err("원래 위치 정보가 없는 압축 파일이에요. 복원할 폴더를 지정하세요");
        }
        // entries were stored under basename (duplicates suffixed " (2)")
        let mut used: Vec<String> = vec!["bufflo-backup-manifest.json".into()];
        for s in &sources {
            let p = Path::new(s);
            let mut base = p
                .file_name()
                .map(|x| x.to_string_lossy().into_owned())
                .unwrap_or_else(|| "folder".into());
            if used.contains(&base) {
                let mut n = 2;
                while used.contains(&format!("{base} ({n})")) {
                    n += 1;
                }
                base = format!("{base} ({n})");
            }
            used.push(base.clone());
            let parent = p.parent().map(|x| x.to_path_buf()).unwrap_or_default();
            // stored name may be suffixed; restore under the real basename
            let real = p
                .file_name()
                .map(|x| x.to_string_lossy().into_owned())
                .unwrap_or(base.clone());
            let dest_base = parent.join(real);
            // The manifest is zip-controlled: never let it aim a
            // restore at /, the home folder itself, or system dirs.
            let home = home_dir();
            let bad = !dest_base.is_absolute()
                || dest_base == Path::new("/")
                || dest_base == home
                || ["/etc", "/usr", "/bin", "/sbin", "/boot", "/proc", "/sys", "/dev"]
                    .iter()
                    .any(|sys| dest_base.starts_with(sys));
            if bad {
                return err(format!(
                    "복원 위치가 안전하지 않아요: {} (복원할 폴더를 직접 지정하세요)",
                    dest_base.display()
                ));
            }
            bases.push((base, dest_base));
        }
    } else {
        let t = expand_home(target);
        if t == Path::new("/") {
            return err("루트(/)에는 복원할 수 없어요. 폴더를 지정하세요");
        }
    }
    let mut ar = open_zip(&zp.to_string_lossy())?;
    let total: u64 = (0..ar.len())
        .filter_map(|i| ar.by_index(i).ok().map(|f| f.size()))
        .fold(0u64, |acc, n| acc.saturating_add(n));
    check_extract_total(total)?;
    let mut done: u64 = 0;
    let mut written = 0usize;
    for i in 0..ar.len() {
        if cancel.load(Ordering::Relaxed) {
            return err("취소했어요 (일부 파일은 이미 복원됐을 수 있어요)");
        }
        let mut f = ar.by_index(i).map_err(|e| e.to_string())?;
        let name = f.name().replace('\\', "/");
        if name == "bufflo-backup-manifest.json" || name.ends_with('/') {
            continue;
        }
        // Resolve through prepare_target: canonical-prefix checked,
        // symlinked intermediate folders refused.
        let out_path = if target.is_empty() {
            let top = name.split('/').next().unwrap_or("");
            let Some((_, base_dir)) = bases.iter().find(|(b, _)| b == top) else {
                continue;
            };
            let rel = name[top.len()..].trim_start_matches('/');
            if rel.is_empty() {
                // The backed-up item itself is a single file.
                if let Some(parent) = base_dir.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                if lexists(base_dir)
                    && fs::symlink_metadata(base_dir)
                        .map(|m| m.file_type().is_symlink())
                        .unwrap_or(false)
                {
                    return err(format!(
                        "복원 위치가 심볼릭 링크예요: {}",
                        base_dir.display()
                    ));
                }
                base_dir.clone()
            } else {
                prepare_target(base_dir, rel)?
            }
        } else {
            prepare_target(&expand_home(target), &name)?
        };
        if lexists(&out_path)
            && fs::symlink_metadata(&out_path)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false)
        {
            return err(format!("복원 위치가 심볼릭 링크예요: {}", out_path.display()));
        }
        progress(done, total, &name);
        // Write beside the target, rename over it: cancelling or an
        // error never leaves a half-written file at the real path,
        // and the previous file survives until the new one is whole.
        let parent = out_path
            .parent()
            .map(|x| x.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        fs::create_dir_all(&parent).map_err(|e| e.to_string())?;
        let tmp = temp_sibling(
            &parent,
            out_path
                .file_name()
                .map(|x| x.to_string_lossy().into_owned())
                .as_deref()
                .unwrap_or("restore"),
        );
        let mut out = fs::File::create(&tmp).map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; 128 * 1024];
        let mut file_done: u64 = 0;
        let mut failure: Option<String> = None;
        loop {
            if cancel.load(Ordering::Relaxed) {
                failure = Some("취소했어요 (일부 파일은 이미 복원됐을 수 있어요)".into());
                break;
            }
            match f.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if done.saturating_add(n as u64) > MAX_EXTRACT_TOTAL {
                        failure = Some("압축 해제 크기가 상한(50GiB)을 넘어요".into());
                        break;
                    }
                    if let Err(e) = out.write_all(&buf[..n]) {
                        failure = Some(e.to_string());
                        break;
                    }
                    done += n as u64;
                    file_done += n as u64;
                    progress(done, total, &name);
                }
                Err(e) => {
                    failure = Some(e.to_string());
                    break;
                }
            }
        }
        drop(out);
        if let Some(e) = failure {
            let _ = fs::remove_file(&tmp); // partial cleanup
            return Err(e);
        }
        let _ = file_done;
        swap_into_place(&tmp, &out_path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            e
        })?;
        written += 1;
    }
    if written == 0 {
        return err("복원할 파일이 없어요 (빈 백업이거나 원래 위치와 맞는 항목이 없어요)");
    }
    progress(total, total, "");
    Ok(format!(
        "복원했어요: {}개 파일 → {}",
        written,
        if target.is_empty() {
            sources.join(", ")
        } else {
            target.to_string()
        }
    ))
}

#[cfg(test)]
mod validation_tests {
    use super::*;
    #[test]
    fn name_validation_rejects_escapes() {
        for bad in ["", "  ", ".", "..", "../x", "a/b", "a\\b", "a\nb"] {
            assert!(validate_name(bad).is_err(), "{bad:?}");
        }
        for good in ["file.txt", "새 폴더", ".hidden", "a..b"] {
            assert!(validate_name(good).is_ok(), "{good:?}");
        }
    }
    #[test]
    fn porcelain_z_keeps_spaces_and_skips_rename_origin() {
        let text = " M a b.txt\0R  new name.txt\0old name.txt\0?? untracked\nline.txt\0";
        let files = parse_porcelain_z(text);
        assert_eq!(files.len(), 3);
        assert_eq!(files[0].path, "a b.txt");
        assert_eq!(files[1].path, "new name.txt");
        assert_eq!(files[2].path, "untracked\nline.txt");
    }
    #[test]
    fn extract_cap() {
        assert!(check_extract_total(MAX_EXTRACT_TOTAL).is_ok());
        assert!(check_extract_total(MAX_EXTRACT_TOTAL + 1).is_err());
    }
}
