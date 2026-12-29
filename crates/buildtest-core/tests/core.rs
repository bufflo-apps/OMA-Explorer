use buildtest_core::*;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("bufflobuildtest-test-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}
fn make_zip(path: &Path, entries: &[(&str, &str)]) {
    let f = fs::File::create(path).unwrap();
    let mut zw = zip::ZipWriter::new(f);
    let opts: zip::write::FileOptions<()> = zip::write::FileOptions::default();
    for (name, body) in entries {
        zw.start_file(*name, opts).unwrap();
        zw.write_all(body.as_bytes()).unwrap();
    }
    zw.finish().unwrap();
}

#[test]
fn shortcut_numbering_and_names() {
    let mut s = Settings::default();
    assert_eq!(s.source_dir, "~/bufflo/zip");
    assert_eq!(s.target_dir, "~/bufflo/src");
    let a = s.add_shortcut("/home/z/bufflo/zip/buffloexplorer-261221-v5.zip").shortcut;
    let b = s.add_shortcut("/home/z/bufflo/zip/bufflosystem-261221-v5.zip").shortcut;
    assert_eq!((a.number, a.name.as_str()), (1, "buffloexplorer v5"));
    assert_eq!((b.number, b.name.as_str()), (2, "bufflosystem v5"));
    // Same zip again: same shortcut, no new number.
    let again = s.add_shortcut("/home/z/bufflo/zip/buffloexplorer-261221-v5.zip");
    assert_eq!(again.action, "same");
    assert_eq!(again.shortcut.number, 1);
    assert_eq!(s.shortcuts.len(), 2);
    // Delete then add: number is not reused.
    s.shortcuts.retain(|x| x.number != 1);
    let c = s.add_shortcut("/x/bufflogguf-261221-v3.zip").shortcut;
    assert_eq!(c.number, 3);
    // Save / load round trip keeps shortcuts and next number.
    let d = tmp("settings");
    let p = d.join("settings.json");
    s.save_to(&p).unwrap();
    let loaded = Settings::load_from(&p);
    assert_eq!(loaded.shortcuts.len(), 2);
    assert_eq!(loaded.next_number, 4);
    // Broken file falls back to defaults instead of crashing.
    fs::write(&p, "{broken").unwrap();
    assert_eq!(Settings::load_from(&p).next_number, 1);
}

#[test]
fn extract_single_top_folder_and_flat() {
    let d = tmp("extract");
    let zip1 = d.join("myapp-261221-v1.zip");
    make_zip(&zip1, &[
        ("myapp/src-tauri/Cargo.toml", "[package]\nname=\"myapp\"\n"),
        ("myapp/src/main.rs", "fn main(){}"),
    ]);
    let dest = extract_dest(zip1.to_str().unwrap(), d.to_str().unwrap(), "number");
    let root = extract_zip(zip1.to_str().unwrap(), &dest).unwrap();
    assert!(Path::new(&root).join("src-tauri/Cargo.toml").is_file(), "root={root}");
    assert!(root.ends_with("myapp"), "single top folder becomes root: {root}");

    let zip2 = d.join("flat.zip");
    make_zip(&zip2, &[("Cargo.toml", "[package]\n"), ("main.rs", "fn main(){}")]);
    let dest2 = extract_dest(zip2.to_str().unwrap(), d.to_str().unwrap(), "number");
    let root2 = extract_zip(zip2.to_str().unwrap(), &dest2).unwrap();
    assert!(Path::new(&root2).join("Cargo.toml").is_file());
    assert_eq!(root2, dest2.to_string_lossy());

    // Number mode avoids clobbering an existing extraction.
    let dest3 = extract_dest(zip1.to_str().unwrap(), d.to_str().unwrap(), "number");
    assert!(dest3.to_string_lossy().ends_with("-2"), "{dest3:?}");
    assert!(dest_exists(zip1.to_str().unwrap(), d.to_str().unwrap()));
}

#[test]
fn extract_refuses_escape() {
    let d = tmp("escape");
    let zip1 = d.join("evil.zip");
    // enclosed_name() rejects ../ so extraction must fail, not write outside.
    make_zip(&zip1, &[("../evil.txt", "x")]);
    let dest = d.join("out");
    let r = extract_zip(zip1.to_str().unwrap(), &dest);
    assert!(r.is_err(), "expected refusal, got {r:?}");
    assert!(!d.join("evil.txt").exists());
}

#[test]
fn cargo_dir_and_run_plans() {
    let d = tmp("plans");
    let root = d.join("proj");
    fs::create_dir_all(root.join("src-tauri")).unwrap();
    fs::write(root.join("src-tauri/Cargo.toml"), "[package]\n").unwrap();
    let cargo_dir = find_cargo_dir(&root);
    assert!(cargo_dir.ends_with("src-tauri"));

    let once = plan_run(root.to_str().unwrap(), "once", "").unwrap();
    // v6: build waits in the foreground, the app launches detached.
    assert_eq!(once.command, "cargo build");
    assert_eq!(once.launch_command, "cargo run");
    assert!(once.cwd.ends_with("src-tauri"));

    let rel = plan_run(root.to_str().unwrap(), "release_run", "").unwrap();
    assert_eq!(rel.command, "cargo build --release");
    assert_eq!(rel.launch_command, "./build-release.sh --run-only");
    assert!(cargo_dir.join("build-release.sh").is_file(), "template created");
    assert!(!rel.notes.is_empty());
    // Second time: the user's own script is not overwritten. The only
    // note is that the binary name could not be determined (no name in
    // this test Cargo.toml), never a template note.
    fs::write(cargo_dir.join("build-release.sh"), "# mine\n").unwrap();
    let rel2 = plan_run(root.to_str().unwrap(), "release_run", "").unwrap();
    assert!(!rel2.notes.iter().any(|n| n.contains("템플릿")), "{:?}", rel2.notes);
    assert_eq!(fs::read_to_string(cargo_dir.join("build-release.sh")).unwrap(), "# mine\n");

    let app = plan_run(root.to_str().unwrap(), "appimage_install", "").unwrap();
    assert_eq!(app.command, "./build-appimage.sh --install-deps --install");
    assert_eq!(app.cwd, root.to_string_lossy(), "appimage runs at project root");
    assert!(root.join("build-appimage.sh").is_file());

    let cr = plan_run(root.to_str().unwrap(), "cargo_run", "").unwrap();
    assert_eq!(cr.command, "cargo build");
    assert_eq!(cr.launch_command, "cargo run");
    assert_eq!(plan_run(root.to_str().unwrap(), "cargo_release", "").unwrap().command,
        "cargo build --release");
    assert_eq!(plan_run(root.to_str().unwrap(), "custom", "make test").unwrap().command, "make test");
    assert!(plan_run(root.to_str().unwrap(), "custom", "  ").is_err());
    assert!(plan_run(root.to_str().unwrap(), "nope", "").is_err());
    assert_eq!(options().len(), 6);
}

#[test]
fn multi_plan_and_sequential_run() {
    let d = tmp("multi");
    let z1 = d.join("a-261221-v1.zip");
    let z2 = d.join("b-261221-v2.zip");
    make_zip(&z1, &[("a/Cargo.toml", "[package]\n")]);
    make_zip(&z2, &[("b/Cargo.toml", "[package]\n")]);
    let steps = plan_multi(
        &[z1.to_string_lossy().into_owned(), z2.to_string_lossy().into_owned()],
        d.to_str().unwrap(), "number");
    assert_eq!(steps.len(), 2);
    assert_eq!(steps[0].name, "a-v1");
    assert_eq!(steps[1].name, "b-v2");
    // Sequential: extract+run each; a failure does not stop the next.
    let mut results = Vec::new();
    for (i, step) in steps.iter().enumerate() {
        let root = extract_zip(&step.zip_path, Path::new(&step.dest)).unwrap();
        let cmd = if i == 0 { "exit 3" } else { "echo ok-b" };
        let (code, out) = run_collect(&root, cmd).unwrap();
        results.push((code, out));
    }
    assert_eq!(results[0].0, 3);
    assert_eq!(results[1].0, 0);
    assert!(results[1].1.contains("ok-b"));
}

#[test]
fn list_dir_marks_zips_first() {
    let d = tmp("list");
    fs::write(d.join("note.txt"), "x").unwrap();
    fs::write(d.join("app-261221-v1.zip"), "x").unwrap();
    fs::create_dir(d.join("folder")).unwrap();
    fs::write(d.join(".hidden"), "x").unwrap();
    let entries = list_dir(d.to_str().unwrap(), false).unwrap();
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, vec!["folder", "app-261221-v1.zip", "note.txt"]);
    assert!(entries[1].is_zip);
}

#[cfg(unix)]
#[test]
fn pty_real_shell_echo_and_cwd() {
    use std::sync::{Arc, Mutex};
    let d = tmp("pty");
    let out = Arc::new(Mutex::new(Vec::<u8>::new()));
    let out2 = out.clone();
    let pty = pty::Pty::spawn(d.to_str().unwrap(), 80, 24, move |chunk| {
        out2.lock().unwrap().extend_from_slice(&chunk);
    }).unwrap();
    pty.write(b"echo bufflo-pty-ok; pwd\n").unwrap();
    let mut seen = String::new();
    for _ in 0..50 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        seen = String::from_utf8_lossy(&out.lock().unwrap()).into_owned();
        if seen.contains("bufflo-pty-ok") && seen.contains(&*d.to_string_lossy()) { break; }
    }
    assert!(seen.contains("bufflo-pty-ok"), "pty output: {seen}");
    assert!(seen.contains(&*d.to_string_lossy()), "pty cwd: {seen}");
}

#[test]
fn ensure_dir_creates_missing_and_fallback_picks_existing() {
    let base = tmp("ensure");
    let missing = base.join("bufflo/zip");
    let r = ensure_dir(missing.to_str().unwrap()).unwrap();
    assert!(r.created);
    assert!(missing.is_dir());
    // Second time: exists, not created again.
    let r2 = ensure_dir(missing.to_str().unwrap()).unwrap();
    assert!(!r2.created);
    // Fallback skips missing candidates, picks the first existing one.
    let dl = base.join("Downloads");
    fs::create_dir_all(&dl).unwrap();
    let picked = first_existing_dir(&[
        base.join("nope").to_str().unwrap(),
        dl.to_str().unwrap(),
        base.to_str().unwrap(),
    ]);
    assert_eq!(picked.as_deref(), Some(dl.to_str().unwrap()));
    assert_eq!(first_existing_dir(&[base.join("nope").to_str().unwrap()]), None);
}

#[test]
fn sort_and_search_entries() {
    let mk = |name: &str, is_dir: bool, size: u64, modified: i64| Entry {
        name: name.into(), path: format!("/x/{name}"), is_dir,
        is_zip: name.ends_with(".zip"), size, modified, ..Default::default()
    };
    let mut v = vec![
        mk("b.zip", false, 300, 100),
        mk("A.zip", false, 100, 300),
        mk("folder", true, 0, 50),
        mk("note.txt", false, 200, 200),
    ];
    // Default: folders first, then newest date first.
    sort_entries(&mut v, "date", true);
    let names: Vec<&str> = v.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, vec!["folder", "A.zip", "note.txt", "b.zip"]);
    // Name ascending (case-insensitive), folders still first.
    sort_entries(&mut v, "name", false);
    let names: Vec<&str> = v.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, vec!["folder", "A.zip", "b.zip", "note.txt"]);
    // Size descending.
    sort_entries(&mut v, "size", true);
    let names: Vec<&str> = v.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, vec!["folder", "b.zip", "note.txt", "A.zip"]);
    // Search filters by name, case-insensitive; empty query keeps all.
    assert_eq!(filter_entries(&v, "ZIP").len(), 2);
    assert_eq!(filter_entries(&v, "  a.z ").len(), 1);
    assert_eq!(filter_entries(&v, "").len(), 4);
    assert_eq!(filter_entries(&v, "nope").len(), 0);
}

#[test]
fn binary_name_from_cargo_toml() {
    let d = tmp("binname");
    // Package name only (the bufflozip case).
    fs::write(d.join("Cargo.toml"),
        "[package]\nname = \"bufflozip\"\nversion = \"0.28.0\"\n").unwrap();
    assert_eq!(binary_name(&d).as_deref(), Some("bufflozip"));
    // [[bin]] matching the package wins over other bins.
    fs::write(d.join("Cargo.toml"),
        "[package]\nname = \"bufflozip\"\n\n[[bin]]\nname = \"helper\"\n\n[[bin]]\nname = \"bufflozip\"\n").unwrap();
    assert_eq!(binary_name(&d).as_deref(), Some("bufflozip"));
    // default-run wins over everything.
    fs::write(d.join("Cargo.toml"),
        "[package]\nname = \"bufflozip\"\ndefault-run = \"bufflozip-gui\"\n").unwrap();
    assert_eq!(binary_name(&d).as_deref(), Some("bufflozip-gui"));
    // No name anywhere: None, never a guess.
    fs::write(d.join("Cargo.toml"), "[package]\nversion = \"0.1.0\"\n").unwrap();
    assert_eq!(binary_name(&d), None);
}

#[test]
fn release_template_runs_only_the_project_binary() {
    let d = tmp("relbin");
    let root = d.join("bufflozip-261220-v28");
    fs::create_dir_all(root.join("src-tauri")).unwrap();
    fs::write(root.join("src-tauri/Cargo.toml"),
        "[package]\nname = \"bufflozip\"\nversion = \"0.28.0\"\n").unwrap();
    // Old BuffloBuildTest template (picked first executable in shared
    // target -> ran bufflosonic) must be upgraded in place.
    let script = root.join("src-tauri/build-release.sh");
    fs::write(&script,
        "#!/usr/bin/env bash\n# Created by BuffloBuildTest because this project had no build-release.sh.\nBIN=$(find target/release -maxdepth 1 -type f -executable | head -1)\n").unwrap();
    let plan = plan_run(root.to_str().unwrap(), "release_run", "").unwrap();
    assert_eq!(plan.command, "cargo build --release");
    assert_eq!(plan.launch_command,
        "BUFFLO_BIN_NAME='bufflozip' ./build-release.sh --run-only");
    assert!(plan.notes.iter().any(|n| n.contains("실행 파일: bufflozip")), "{:?}", plan.notes);
    let body = fs::read_to_string(&script).unwrap();
    assert!(body.contains("BIN_NAME=\"${BUFFLO_BIN_NAME:-bufflozip}\""), "{body}");
    assert!(!body.contains("head -1"), "must not pick first executable: {body}");
    // The user's own script is still never overwritten.
    fs::write(&script, "# mine\n").unwrap();
    let plan2 = plan_run(root.to_str().unwrap(), "release_run", "").unwrap();
    assert_eq!(fs::read_to_string(&script).unwrap(), "# mine\n");
    assert!(plan2.notes.iter().any(|n| n.contains("실행 파일: bufflozip")));
    // cargo run also pins the binary (build foreground, launch detached).
    let cr = plan_run(root.to_str().unwrap(), "cargo_run", "").unwrap();
    assert_eq!(cr.command, "cargo build --bin bufflozip");
    assert_eq!(cr.launch_command, "cargo run --bin bufflozip");
    let once = plan_run(root.to_str().unwrap(), "once", "").unwrap();
    assert_eq!(once.command, "cargo build --bin bufflozip");
    assert_eq!(once.launch_command, "cargo run --bin bufflozip");
    // Build-only and custom options launch nothing detached.
    assert_eq!(plan_run(root.to_str().unwrap(), "cargo_release", "").unwrap().launch_command, "");
    assert_eq!(plan_run(root.to_str().unwrap(), "custom", "make test").unwrap().launch_command, "");
}

#[test]
fn old_settings_json_still_loads() {
    let d = tmp("oldsettings");
    let p = d.join("settings.json");
    // v2 settings: no notice_dismissed / sort fields.
    fs::write(&p, r#"{"source_dir":"~/bufflo/zip","target_dir":"/home/z/bin/build","shortcuts":[],"next_number":2,"theme":"beige-pink","lang":"ko","last_dir":"/home/z/다운로드"}"#).unwrap();
    let s = Settings::load_from(&p);
    assert_eq!(s.target_dir, "/home/z/bin/build");
    assert_eq!(s.lang, "ko");
    assert!(!s.notice_dismissed);
    assert_eq!(s.sort_key, "date");
    assert!(s.sort_desc);
}

#[cfg(unix)]
#[test]
fn release_template_executes_exact_binary_in_shared_target() {
    use std::os::unix::fs::PermissionsExt;
    let d = tmp("sharedtarget");
    let root = d.join("bufflozip-261220-v28");
    fs::create_dir_all(root.join("src-tauri/src")).unwrap();
    fs::write(root.join("src-tauri/Cargo.toml"),
        "[package]\nname = \"bufflozip\"\nversion = \"0.28.0\"\nedition = \"2021\"\n").unwrap();
    fs::write(root.join("src-tauri/src/main.rs"), "fn main() {}\n").unwrap();
    // Shared cargo target holding another program's binary too.
    let shared = d.join("shared-target");
    fs::create_dir_all(shared.join("release")).unwrap();
    for (name, body) in [("bufflosonic", "echo WRONG-BINARY"), ("bufflozip", "echo RIGHT-BINARY")] {
        let f = shared.join("release").join(name);
        fs::write(&f, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&f, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let plan = plan_run(root.to_str().unwrap(), "release_run", "").unwrap();
    let (code, out) = run_collect(&plan.cwd, &format!(
        "CARGO_TARGET_DIR={} ./build-release.sh --run-only", shared.display())).unwrap();
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("RIGHT-BINARY"), "{out}");
    assert!(!out.contains("WRONG-BINARY"), "{out}");
    assert!(out.contains("expected binary: bufflozip"), "{out}");
}

#[test]
fn same_version_unifies_in_list_and_shortcuts() {
    // Identity: date stamp and "(1)" copy suffix do not make a new version.
    assert_eq!(zip_identity("/dl/bufflozip-261220-v28.zip"), "bufflozip-v28");
    assert_eq!(zip_identity("/dl/bufflozip-261220-v28(1).zip"), "bufflozip-v28");
    assert_eq!(zip_identity("/dl/bufflozip-261219-v28 (2).zip"), "bufflozip-v28");
    assert_eq!(shortcut_name("/dl/bufflozip-261220-v28(1).zip"), "bufflozip-v28");
    assert_ne!(zip_identity("/dl/bufflozip-261220-v27.zip"), "bufflozip-v28");

    let mk = |name: &str, size: u64, modified: i64| Entry {
        name: name.into(), path: format!("/dl/{name}"), is_dir: false,
        is_zip: true, kind: "zip".into(), size, modified, dup_count: 1, dup_names: vec![], auto_run: false,
    };
    let rows = dedupe_entries(vec![
        mk("bufflozip-261220-v28.zip", 100, 1000),
        mk("bufflozip-261220-v28(1).zip", 100, 2000),
        mk("bufflozip-261220-v27.zip", 90, 500),
        mk("bufflosystem-261221-v5.zip", 80, 3000),
    ]);
    assert_eq!(rows.len(), 3, "v28 copies fold into one row");
    let v28 = rows.iter().find(|e| e.name.contains("v28")).unwrap();
    assert_eq!(v28.dup_count, 2);
    assert_eq!(v28.name, "bufflozip-261220-v28(1).zip", "most recent represents");
    assert_eq!(v28.dup_names, vec!["bufflozip-261220-v28.zip".to_string()]);

    // Shortcut buttons: same version updates the existing button.
    let mut s = Settings::default();
    let a = s.add_shortcut("/dl/bufflozip-261220-v28.zip").shortcut;
    let b = s.add_shortcut("/dl/bufflozip-261220-v28(1).zip").shortcut;
    assert_eq!(a.number, b.number);
    assert_eq!(s.shortcuts.len(), 1);
    assert!(b.zip_path.ends_with("v28(1).zip"));
    assert_eq!(b.name, "bufflozip v28");
    // Buttons accumulated per version merge into one per program on
    // load (v7): lowest number kept, newest version wins.
    let d = tmp("unify");
    let p = d.join("settings.json");
    fs::write(&p, r#"{"shortcuts":[
      {"id":1,"number":1,"name":"bufflozip-v25","zip_path":"/dl/bufflozip-261219-v25.zip"},
      {"id":2,"number":2,"name":"bufflozip-v28","zip_path":"/dl/bufflozip-261220-v28.zip"},
      {"id":3,"number":3,"name":"bufflozip-v27","zip_path":"/dl/bufflozip-261220-v27.zip"},
      {"id":4,"number":4,"name":"bufflosystem-v5","zip_path":"/dl/bufflosystem-261221-v5.zip"}
    ],"next_number":5}"#).unwrap();
    let loaded = Settings::load_from(&p);
    assert_eq!(loaded.shortcuts.len(), 2, "one button per program");
    let zip_btn = loaded.shortcuts.iter().find(|x| x.name.starts_with("bufflozip")).unwrap();
    assert_eq!(zip_btn.number, 1, "lowest number kept");
    assert_eq!(zip_btn.name, "bufflozip v28", "newest version shown");
    assert!(zip_btn.zip_path.ends_with("v28.zip"));
}

#[test]
fn watch_new_file_stable_then_ready_once() {
    let mk = |name: &str, size: u64, modified: i64| Entry {
        name: name.into(), path: format!("/src/{name}"), is_dir: false,
        is_zip: true, kind: "zip".into(), size, modified, dup_count: 1, dup_names: vec![], auto_run: false,
    };
    let cur = vec![mk("bufflozip-261220-v28.zip", 100, 1000)];
    // First sight: pending only (could still be downloading).
    let d1 = watch_decide(&cur, &[], &[]);
    assert!(d1.ready.is_empty());
    assert_eq!(d1.pending.len(), 1);
    // Same size+mtime next tick: ready.
    let d2 = watch_decide(&cur, &[], &d1.pending);
    assert_eq!(d2.ready.len(), 1);
    assert!(d2.pending.is_empty());
    // Still growing: size changed, back to pending, not ready.
    let grown = vec![mk("bufflozip-261220-v28.zip", 150, 1010)];
    let d3 = watch_decide(&grown, &[], &d1.pending);
    assert!(d3.ready.is_empty());
    assert_eq!(d3.pending[0].size, 150);
    // Already processed: never again, even as a "(1)" copy same size.
    let mut s = Settings::default();
    s.mark_processed(&cur[0]);
    assert!(s.already_processed(&cur[0]));
    let copy = mk("bufflozip-261220-v28(1).zip", 100, 9999);
    assert!(s.already_processed(&copy), "same version+size copy skipped");
    let d4 = watch_decide(&[copy], &s.processed, &[]);
    assert!(d4.ready.is_empty() && d4.pending.is_empty());
    // Same version but different size (rebuilt zip): treated as new.
    let rebuilt = mk("bufflozip-261220-v28.zip", 120, 2000);
    assert!(!s.already_processed(&rebuilt));
    // Non-zip files are ignored by the watcher.
    let txt = Entry { name: "note.txt".into(), path: "/src/note.txt".into(),
        is_zip: false, size: 1, modified: 1, ..Default::default() };
    let d5 = watch_decide(&[txt], &[], &[]);
    assert!(d5.ready.is_empty() && d5.pending.is_empty());
    // Processed records survive save/load; v3 settings get defaults.
    let dir = tmp("watchsettings");
    let p = dir.join("settings.json");
    s.save_to(&p).unwrap();
    let loaded = Settings::load_from(&p);
    assert_eq!(loaded.processed.len(), 1);
    assert!(loaded.auto_watch, "auto watch defaults on");
    fs::write(&p, r#"{"source_dir":"~/bufflo/zip","shortcuts":[],"next_number":2,"sort_key":"date","sort_desc":true}"#).unwrap();
    let v3 = Settings::load_from(&p);
    assert!(v3.auto_watch && !v3.watch_baseline_done && v3.processed.is_empty());
}

#[test]
fn source_bookmarks_add_rename_delete_and_active() {
    let mut s = Settings::default();
    assert_eq!(s.source_bookmarks.len(), 1, "default source is first bookmark");
    assert_eq!(s.source_bookmarks[0].path, "~/bufflo/zip");
    assert_eq!(s.source_bookmarks[0].name, "bufflo/zip");

    let dl = s.add_source_bookmark("/home/z/다운로드", "");
    assert_eq!(dl.name, "다운로드");
    assert!(!dl.baselined, "new bookmark baselines on first watch tick");
    // Same folder, different spelling: no duplicate bookmark.
    let again = s.add_source_bookmark("/home/z/다운로드/", "다른이름");
    assert_eq!(again.id, dl.id);
    assert_eq!(s.source_bookmarks.len(), 2);
    assert!(same_folder("~/bufflo/zip", &format!("{}/bufflo/zip/", home_dir().display())));

    // Click = open + current source.
    let active = s.set_active_source("/home/z/다운로드");
    assert_eq!(s.source_dir, active.path);
    // Rename keeps path; empty name refused.
    assert!(s.rename_source_bookmark(dl.id, "받은 zip"));
    assert!(!s.rename_source_bookmark(dl.id, "  "));
    assert_eq!(s.source_bookmarks[1].name, "받은 zip");
    // Deleting the active bookmark switches to the first remaining.
    assert!(s.remove_source_bookmark(dl.id));
    assert_eq!(s.source_dir, "~/bufflo/zip");
    // The last bookmark cannot be deleted.
    let last = s.source_bookmarks[0].id;
    assert!(!s.remove_source_bookmark(last));
    assert_eq!(s.source_bookmarks.len(), 1);

    // Save/load round trip keeps bookmarks and active source.
    s.add_source_bookmark("/mnt/data/zip", "data zip");
    s.set_active_source("/mnt/data/zip");
    let d = tmp("bookmarks");
    let p = d.join("settings.json");
    s.save_to(&p).unwrap();
    let loaded = Settings::load_from(&p);
    assert_eq!(loaded.source_bookmarks.len(), 2);
    assert_eq!(loaded.source_dir, "/mnt/data/zip");
    assert_eq!(loaded.source_bookmark_paths(),
        vec!["~/bufflo/zip".to_string(), "/mnt/data/zip".to_string()]);
}

#[test]
fn v4_settings_source_becomes_first_bookmark() {
    let d = tmp("v4bookmarks");
    let p = d.join("settings.json");
    // v4 settings: single source_dir, watch already baselined, no bookmarks.
    fs::write(&p, r#"{"source_dir":"/home/z/다운로드","target_dir":"/home/z/bin/build","shortcuts":[],"next_number":2,"auto_watch":true,"watch_baseline_done":true,"processed":[]}"#).unwrap();
    let s = Settings::load_from(&p);
    assert_eq!(s.source_bookmarks.len(), 1);
    assert_eq!(s.source_bookmarks[0].path, "/home/z/다운로드");
    assert_eq!(s.source_bookmarks[0].name, "다운로드");
    assert!(s.source_bookmarks[0].baselined, "v4 baseline carries over, no re-baseline");
    assert_eq!(s.source_dir, "/home/z/다운로드");
    // v4 settings before any baseline: bookmark starts unbaselined.
    fs::write(&p, r#"{"source_dir":"~/bufflo/zip","shortcuts":[],"next_number":1}"#).unwrap();
    let s2 = Settings::load_from(&p);
    assert_eq!(s2.source_bookmarks.len(), 1);
    assert!(!s2.source_bookmarks[0].baselined);
    // Duplicate bookmark paths in a hand-edited file fold into one.
    fs::write(&p, r#"{"source_dir":"/a/zip","shortcuts":[],"next_number":1,
      "source_bookmarks":[
        {"id":1,"name":"a","path":"/a/zip","baselined":true},
        {"id":1,"name":"dup","path":"/a/zip/","baselined":false},
        {"id":2,"name":"b","path":"/b/zip","baselined":false}]}"#).unwrap();
    let s3 = Settings::load_from(&p);
    assert_eq!(s3.source_bookmarks.len(), 2);
    assert!(s3.source_bookmarks[0].baselined);
    assert_ne!(s3.source_bookmarks[0].id, s3.source_bookmarks[1].id);
}

#[test]
fn multi_folder_watch_never_runs_same_version_twice() {
    let mk = |dir: &str, name: &str, size: u64, modified: i64| Entry {
        name: name.into(), path: format!("{dir}/{name}"), is_dir: false,
        is_zip: true, kind: "zip".into(), size, modified, dup_count: 1, dup_names: vec![], auto_run: false,
    };
    // Same version+size in two bookmark folders, both stable: one job.
    let a = mk("/dl", "bufflozip-261220-v28.zip", 100, 1000);
    let b = mk("/data", "bufflozip-261220-v28(1).zip", 100, 1000);
    let pending = vec![
        ProcessedFile { path: a.path.clone(), identity: zip_identity(&a.path), size: 100, modified: 1000 },
        ProcessedFile { path: b.path.clone(), identity: zip_identity(&b.path), size: 100, modified: 1000 },
    ];
    let d = watch_decide(&[a.clone(), b.clone()], &[], &pending);
    assert_eq!(d.ready.len(), 1, "same version in two folders runs once");
    assert!(d.pending.is_empty(), "the other copy must not run next tick");
    // After it is processed, the copy in the other folder is skipped
    // even though its path was never recorded.
    let mut s = Settings::default();
    s.mark_processed(&d.ready[0]);
    assert!(s.already_processed(&a) && s.already_processed(&b));
    let d2 = watch_decide(&[a, b], &s.processed, &[]);
    assert!(d2.ready.is_empty() && d2.pending.is_empty());
    // Different versions in different folders both run, oldest first.
    let c = mk("/dl", "bufflozip-261220-v29.zip", 110, 2000);
    let e = mk("/data", "bufflosystem-261221-v5.zip", 90, 1500);
    let pending2 = vec![
        ProcessedFile { path: c.path.clone(), identity: zip_identity(&c.path), size: 110, modified: 2000 },
        ProcessedFile { path: e.path.clone(), identity: zip_identity(&e.path), size: 90, modified: 1500 },
    ];
    let d3 = watch_decide(&[c, e], &s.processed, &pending2);
    assert_eq!(d3.ready.len(), 2);
    assert_eq!(d3.ready[0].name, "bufflosystem-261221-v5.zip");
}

#[cfg(unix)]
#[test]
fn two_auto_runs_in_a_row_both_proceed() {
    // v6 regression: one auto-run launching a GUI app that stays open
    // must not block the next auto-run. Simulate the queue the way the
    // frontend runs it: foreground build (wait), detached launch
    // (return at once), then the second job's build+launch while the
    // first "app" is still alive.
    use std::time::{Duration, Instant};
    let d = tmp("tworuns");
    let cwd = d.to_str().unwrap();

    let t0 = Instant::now();
    let (code, _) = run_collect(cwd, "true").unwrap(); // build 1
    assert_eq!(code, 0);
    let mut app1 = spawn_detached(cwd, "sleep 30").unwrap(); // app 1 stays open
    assert!(t0.elapsed() < Duration::from_secs(5), "launch must return at once");
    assert!(app1.try_wait().unwrap().is_none(), "app 1 still running");

    // Second auto-run proceeds while app 1 is alive.
    let (code, _) = run_collect(cwd, "true").unwrap(); // build 2
    assert_eq!(code, 0);
    let mut app2 = spawn_detached(cwd, "sleep 30").unwrap();
    assert!(app2.try_wait().unwrap().is_none(), "app 2 launched too");
    assert!(app1.try_wait().unwrap().is_none(), "app 1 untouched by job 2");

    // Stop path: killing the process group ends each app (Stop button).
    for app in [&mut app1, &mut app2] {
        unsafe { libc::kill(-(app.id() as i32), libc::SIGTERM) };
        let t = Instant::now();
        loop {
            if app.try_wait().unwrap().is_some() { break; }
            assert!(t.elapsed() < Duration::from_secs(5), "app must die on SIGTERM");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}


#[test]
fn one_button_per_program_across_versions() {
    // Program key and version parsing.
    assert_eq!(zip_program("/dl/bufflozip-261220-v28.zip"), "bufflozip");
    assert_eq!(zip_program("/dl/bufflozip-261219-v25(1).zip"), "bufflozip");
    assert_eq!(zip_program("/dl/bufflosw-web-261221-v59.zip"), "bufflosw-web");
    assert_eq!(zip_program("/dl/bufflomusic-docker-261220-v7.zip"), "bufflomusic-docker");
    assert_eq!(zip_version("/dl/bufflozip-261220-v28.zip"), Some(vec![28]));
    assert_eq!(shortcut_display_name("/dl/bufflozip-261220-v28.zip"), "bufflozip v28");
    assert_eq!(shortcut_display_name("/dl/plain.zip"), "plain");
    assert_eq!(compare_zip_versions("/dl/a-v10.zip", "/dl/a-v9.zip"),
        std::cmp::Ordering::Greater, "numeric, not text, compare");

    let mut s = Settings::default();
    // v25 first: button created.
    let r1 = s.add_shortcut("/dl/bufflozip-261219-v25.zip");
    assert_eq!(r1.action, "created");
    assert_eq!(r1.shortcut.name, "bufflozip v25");
    // Keep the user's default option across updates.
    s.shortcuts[0].option = "appimage_install".into();
    // v27, then v28: same button updated, never a second button.
    let r2 = s.add_shortcut("/dl/bufflozip-261220-v27.zip");
    assert_eq!(r2.action, "updated");
    assert_eq!(r2.previous_name, "bufflozip v25");
    assert_eq!(r2.button_name, "bufflozip v27");
    let r3 = s.add_shortcut("/dl/bufflozip-261220-v28.zip");
    assert_eq!(r3.action, "updated");
    assert_eq!(s.shortcuts.len(), 1, "one button per program");
    assert_eq!(s.shortcuts[0].number, r1.shortcut.number);
    assert_eq!(s.shortcuts[0].name, "bufflozip v28");
    assert_eq!(s.shortcuts[0].option, "appimage_install", "option kept");
    // Same version copy: same button, points at the opened copy.
    let r4 = s.add_shortcut("/dl/bufflozip-261220-v28(1).zip");
    assert_eq!(r4.action, "same");
    assert_eq!(s.shortcuts.len(), 1);
    assert!(s.shortcuts[0].zip_path.ends_with("v28(1).zip"));
    // Older version opened: button NOT downgraded.
    let r5 = s.add_shortcut("/dl/bufflozip-261219-v25.zip");
    assert_eq!(r5.action, "kept_newer");
    assert_eq!(r5.opened_name, "bufflozip v25");
    assert_eq!(r5.button_name, "bufflozip v28");
    assert_eq!(s.shortcuts.len(), 1);
    assert!(s.shortcuts[0].zip_path.ends_with("v28(1).zip"),
        "button still points at the newest version");
    // A different program still gets its own button and number.
    let r6 = s.add_shortcut("/dl/bufflosystem-261221-v5.zip");
    assert_eq!(r6.action, "created");
    assert_eq!(s.shortcuts.len(), 2);
    assert_ne!(r6.shortcut.number, r1.shortcut.number);
    // A name Bufflo typed himself survives a version update.
    s.shortcuts[0].name = "내 zip".into();
    let r7 = s.add_shortcut("/dl/bufflozip-261221-v29.zip");
    assert_eq!(r7.action, "updated");
    assert_eq!(s.shortcuts[0].name, "내 zip");
    assert!(s.shortcuts[0].zip_path.ends_with("v29.zip"));
}

#[test]
fn smart_kinds_rules_and_deploy() {
    assert_eq!(file_kind("app-1.0.tar.gz"), "tarball");
    assert_eq!(file_kind("app.zip"), "zip");
    assert_eq!(file_kind("app.deb"), "deb");
    assert_eq!(file_kind("App.AppImage"), "appimage");
    assert_eq!(file_kind("readme.txt"), "unknown");
    assert!(glob_match("buffsw-web-*", "buffsw-web-261221-v59.zip"));
    assert!(glob_match("buffsw", "buffsw-web-v59.zip"));
    assert!(!glob_match("treemap-*", "buffsw-web-v59.zip"));
    let rules = vec![ProjectRule {
        id: 1, pattern: "buffsw-*".into(), action: "deploy".into(), command: String::new(), auto_run: false,
    }];
    assert_eq!(match_project_rule(&rules, "buffsw-web-v59.zip").unwrap().action, "deploy");
    assert!(match_project_rule(&rules, "bufflozip-v28.zip").is_none());

    // web service source: deploy.sh wins, beta first
    let dir = std::env::temp_dir().join(format!("bt-smart-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let web = dir.join("buffsw-web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("deploy.sh"), "#!/bin/sh\n").unwrap();
    std::fs::write(web.join("Cargo.toml"), "[package]\nname=\"x\"\n").unwrap();
    let prep = inspect_root(&dir);
    assert_eq!(prep.kind, "web");
    assert_eq!(prep.command, "./deploy.sh beta");
    assert!(prep.cwd.ends_with("buffsw-web"));

    // rust source
    let rs = dir.join("rustapp");
    std::fs::create_dir_all(&rs).unwrap();
    std::fs::write(rs.join("Cargo.toml"), "[package]\nname=\"rustapp\"\n").unwrap();
    let prep = inspect_root(&rs);
    assert_eq!(prep.kind, "rust");
    assert!(prep.command.contains("cargo build"));

    // deb / appimage plans need no typing, deb needs confirm
    let deb = dir.join("app.deb");
    std::fs::write(&deb, b"x").unwrap();
    let prep = smart_prepare(deb.to_str().unwrap(), dir.to_str().unwrap(), "overwrite", &[]).unwrap();
    assert_eq!(prep.kind, "deb");
    assert!(prep.needs_confirm);
    assert!(prep.command.contains("pkexec apt install"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn smart_watch_includes_tarball_deb_appimage() {
    let mk = |name: &str| Entry {
        name: name.into(), path: format!("/dl/{name}"), is_dir: false,
        is_zip: name.ends_with(".zip"), kind: file_kind(name).into(),
        size: 10, modified: 100, dup_count: 1, dup_names: vec![], auto_run: false,
    };
    let current = vec![mk("a.tar.gz"), mk("b.deb"), mk("c.AppImage"), mk("d.txt")];
    let pending: Vec<ProcessedFile> = current.iter().map(|e| ProcessedFile {
        path: e.path.clone(), identity: zip_identity(&e.path),
        size: e.size, modified: e.modified,
    }).collect();
    let d = watch_decide(&current, &[], &pending);
    assert_eq!(d.ready.len(), 3);
}

#[test]
fn error_log_extract() {
    let text = "start\ncompiling x\nerror[E0502]: borrow\n  --> src/lib.rs:86\nwarning: unused\ndone";
    let out = extract_error_log(text);
    assert!(out.contains("error[E0502]"));
    assert!(out.contains("src/lib.rs:86"));
    assert!(!out.contains("start"));
    assert_eq!(extract_error_log("a\nb"), "a\nb");
}

#[test]
fn detect_only_by_default_auto_only_when_enabled() {
    // Default settings: nothing auto-runs, whatever the kind or rule.
    let mut s = Settings::default();
    assert!(s.auto_run_kinds.is_empty());
    for name in ["a.zip", "b.tar.gz", "c.deb", "d.AppImage"] {
        assert!(!should_auto_run(&s, name), "{name} must wait for its run button");
    }
    s.project_rules = vec![ProjectRule {
        id: 1, pattern: "buffsw-*".into(), action: "deploy".into(),
        command: String::new(), auto_run: false,
    }];
    assert!(!should_auto_run(&s, "buffsw-web-v59.zip"));
    // Enabling one kind auto-runs only that kind.
    s.auto_run_kinds = vec!["zip".into()];
    assert!(should_auto_run(&s, "a.zip"));
    assert!(!should_auto_run(&s, "b.tar.gz"));
    assert!(!should_auto_run(&s, "c.deb"));
    // Enabling a project rule auto-runs only matching files.
    s.auto_run_kinds = vec![];
    s.project_rules[0].auto_run = true;
    assert!(should_auto_run(&s, "buffsw-web-v59.zip"));
    assert!(!should_auto_run(&s, "bufflozip-v28.zip"));
    // Old settings JSON without the new fields loads as detect-only.
    let old: Settings = serde_json::from_str(
        r#"{"project_rules":[{"id":1,"pattern":"x-*","action":"build"}]}"#).unwrap();
    assert!(old.auto_run_kinds.is_empty());
    assert!(!old.project_rules[0].auto_run);
    assert!(!should_auto_run(&old, "x-1.zip"));
}

#[test]
fn child_env_drops_appimage_mount_keeps_the_rest() {
    // Environment as inherited from BuildTest running as an AppImage.
    let vars = vec![
        ("APPDIR".into(), "/tmp/.mount_BuffloPabc123".into()),
        ("APPIMAGE".into(), "/home/z/BuffloBuildTest.AppImage".into()),
        ("ARGV0".into(), "./BuffloBuildTest.AppImage".into()),
        ("OWD".into(), "/home/z".into()),
        ("LD_PRELOAD".into(), "/tmp/.mount_BuffloPabc123/usr/lib/libapprun_hooks.so".into()),
        ("WEBKIT_EXEC_PATH".into(), "././/lib/x86_64-linux-gnu/webkit2gtk-4.1".into()),
        ("GTK_PATH".into(), "/tmp/.mount_BuffloPabc123/usr/lib/gtk-3.0".into()),
        ("GTK_EXE_PREFIX".into(), "/tmp/.mount_BuffloPabc123/usr".into()),
        ("GDK_PIXBUF_MODULEDIR".into(), "/tmp/.mount_BuffloPabc123/usr/lib/gdk-pixbuf".into()),
        ("GIO_MODULE_DIR".into(), "/tmp/.mount_BuffloPabc123/usr/lib/gio/modules".into()),
        ("GSETTINGS_SCHEMA_DIR".into(), "/tmp/.mount_BuffloPabc123/usr/share/glib-2.0/schemas".into()),
        ("LD_LIBRARY_PATH".into(), "/tmp/.mount_BuffloPabc123/usr/lib:/home/z/lib".into()),
        ("PATH".into(), "/tmp/.mount_BuffloPabc123/usr/bin:/usr/local/bin:/usr/bin:/bin".into()),
        ("XDG_DATA_DIRS".into(), "/tmp/.mount_BuffloPabc123/usr/share:/usr/share".into()),
        ("HOME".into(), "/home/z".into()),
        ("DISPLAY".into(), ":0".into()),
        ("LANG".into(), "ko_KR.UTF-8".into()),
    ];
    let cleaned = clean_child_env(vars);
    let get = |k: &str| cleaned.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    // AppImage variables are gone entirely.
    for gone in ["APPDIR", "APPIMAGE", "ARGV0", "OWD", "LD_PRELOAD",
                 "WEBKIT_EXEC_PATH", "GTK_PATH", "GTK_EXE_PREFIX",
                 "GDK_PIXBUF_MODULEDIR", "GIO_MODULE_DIR", "GSETTINGS_SCHEMA_DIR"] {
        assert_eq!(get(gone), None, "{gone} must be removed");
    }
    // No mount entry survives anywhere.
    assert!(cleaned.iter().all(|(_, v)| !v.contains("/tmp/.mount_")));
    // Colon lists keep their normal entries.
    assert_eq!(get("LD_LIBRARY_PATH"), Some("/home/z/lib"));
    assert_eq!(get("PATH"), Some("/usr/local/bin:/usr/bin:/bin"));
    assert_eq!(get("XDG_DATA_DIRS"), Some("/usr/share"));
    // Ordinary variables are untouched.
    assert_eq!(get("HOME"), Some("/home/z"));
    assert_eq!(get("DISPLAY"), Some(":0"));
    assert_eq!(get("LANG"), Some("ko_KR.UTF-8"));
}

#[test]
fn child_env_empty_lists_and_path_fallback() {
    let cleaned = clean_child_env(vec![
        ("LD_LIBRARY_PATH".into(), "/tmp/.mount_X/usr/lib".into()),
        ("XDG_DATA_DIRS".into(), "/tmp/.mount_X/usr/share".into()),
        ("PATH".into(), "/tmp/.mount_X/usr/bin".into()),
    ]);
    let get = |k: &str| cleaned.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    assert_eq!(get("LD_LIBRARY_PATH"), None);
    assert_eq!(get("XDG_DATA_DIRS"), None);
    assert_eq!(get("PATH"), Some("/usr/local/bin:/usr/bin:/bin"));
}

#[test]
fn webkit_exec_path_only_when_it_really_exists() {
    // Whatever this machine has, a returned path must really hold
    // the executable; otherwise it must be None (no invented path).
    match find_webkit_exec_path() {
        Some(dir) => assert!(dir.join("WebKitNetworkProcess").is_file()),
        None => {}
    }
}

#[test]
fn seen_record_never_forgets_files_still_in_folder() {
    // Regression: the seen record was capped at 500, so a folder with
    // more old files than that re-detected (and re-logged) the oldest
    // ones on every scan, forever.
    let mk = |i: usize| Entry {
        name: format!("prog{i}-261220-v1.zip"),
        path: format!("/src/prog{i}-261220-v1.zip"),
        is_dir: false, is_zip: true, kind: "zip".into(),
        size: 100 + i as u64, modified: 1000 + i as i64,
        dup_count: 1, dup_names: vec![], auto_run: false,
    };
    let current: Vec<Entry> = (0..600).map(mk).collect();
    let mut s = Settings::default();
    for e in &current {
        s.mark_processed(e);
    }
    assert_eq!(s.processed.len(), 600, "no 500 cap on the seen record");
    // Re-scan: nothing pending, nothing ready, no log lines.
    let d = watch_decide(&current, &s.processed, &[]);
    assert!(d.ready.is_empty() && d.pending.is_empty());
    // Prune keeps every record for a file still present...
    assert!(!s.prune_processed(&current));
    assert_eq!(s.processed.len(), 600);
    // ...and bounds records for files that are gone to the newest 500.
    let gone: Vec<Entry> = (600..1300).map(mk).collect();
    for e in &gone {
        s.mark_processed(e);
    }
    assert!(s.prune_processed(&current));
    assert_eq!(s.processed.len(), 600 + 500);
    for e in &current {
        assert!(s.already_processed(e), "current file forgotten: {}", e.name);
    }
    let d2 = watch_decide(&current, &s.processed, &[]);
    assert!(d2.ready.is_empty() && d2.pending.is_empty());
    // Seen record + flag survive save/load.
    let dir = tmp("seenrecord");
    let p = dir.join("settings.json");
    s.watch_seen_v2 = true;
    s.save_to(&p).unwrap();
    let loaded = Settings::load_from(&p);
    assert_eq!(loaded.processed.len(), 1100);
    assert!(loaded.watch_seen_v2);
}

#[test]
fn first_scan_rebaselines_forgotten_old_files_once() {
    let mk = |i: usize| Entry {
        name: format!("old{i}-261220-v1.zip"),
        path: format!("/src/old{i}-261220-v1.zip"),
        is_dir: false, is_zip: true, kind: "zip".into(),
        size: 100 + i as u64, modified: 1000 + i as i64,
        dup_count: 1, dup_names: vec![], auto_run: false,
    };
    // A large pile with no seen record (old cap forgot them):
    // recorded in one go, summary count only, then never again.
    let pile: Vec<Entry> = (0..300).map(mk).collect();
    let mut s = Settings::default();
    assert_eq!(s.first_scan_rebaseline(&pile), Some(300));
    let d = watch_decide(&pile, &s.processed, &[]);
    assert!(d.ready.is_empty() && d.pending.is_empty(), "re-scan logs nothing");
    assert_eq!(s.first_scan_rebaseline(&pile), None, "runs once only");
    // A handful of unrecorded files is genuinely new: not baselined.
    let few: Vec<Entry> = (0..3).map(mk).collect();
    let mut s2 = Settings::default();
    assert_eq!(s2.first_scan_rebaseline(&few), Some(0));
    assert!(s2.processed.is_empty());
    let d2 = watch_decide(&few, &s2.processed, &[]);
    assert_eq!(d2.pending.len(), 3, "new arrivals still detected");
}
