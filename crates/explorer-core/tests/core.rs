use explorer_core::*;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

static HOME_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn tmp(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("buffloexplorer-test-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn zip_browse_extract_preview() {
    let root = tmp("zip");
    let src = root.join("src");
    fs::create_dir_all(src.join("photos")).unwrap();
    fs::write(src.join("readme.txt"), "hello zip").unwrap();
    fs::write(src.join("photos/a.txt"), "AAA").unwrap();
    fs::write(src.join("photos/b.txt"), "BBB").unwrap();
    let zip_path = root.join("test.zip");
    zip_create(&zip_path.to_string_lossy(),
        &[src.join("readme.txt").to_string_lossy().into(),
          src.join("photos").to_string_lossy().into()]).unwrap();

    let top = zip_list(&zip_path.to_string_lossy(), "").unwrap();
    let names: Vec<&str> = top.iter().map(|e| e.name.as_str()).collect();
    assert!(names.contains(&"readme.txt") && names.contains(&"photos"), "{names:?}");
    assert!(top.iter().find(|e| e.name == "photos").unwrap().is_dir);

    let inner = zip_list(&zip_path.to_string_lossy(), "photos").unwrap();
    assert_eq!(inner.len(), 2);
    assert_eq!(zip_text_preview(&zip_path.to_string_lossy(), "readme.txt", 100).unwrap(), "hello zip");

    let dest = root.join("out");
    let written = zip_extract(&zip_path.to_string_lossy(),
        &["photos".to_string()], &dest.to_string_lossy()).unwrap();
    assert_eq!(written.len(), 2);
    assert_eq!(fs::read_to_string(dest.join("a.txt")).unwrap(), "AAA");

    let dest2 = root.join("out2");
    zip_extract(&zip_path.to_string_lossy(), &[], &dest2.to_string_lossy()).unwrap();
    assert_eq!(fs::read_to_string(dest2.join("photos/b.txt")).unwrap(), "BBB");
    // second extract must not overwrite: gets " (2)"
    zip_extract(&zip_path.to_string_lossy(), &["readme.txt".to_string()],
        &dest2.to_string_lossy()).unwrap();
    assert!(dest2.join("readme (2).txt").exists());
}

#[test]
fn zip_preview_full_tree_and_selected_extract() {
    let root = tmp("zippreview");
    let src = root.join("src");
    fs::create_dir_all(src.join("a/b")).unwrap();
    fs::write(src.join("top.txt"), "top").unwrap();
    fs::write(src.join("a/one.txt"), "12345").unwrap();
    fs::write(src.join("a/b/two.txt"), "1234567").unwrap();
    let zip_path = root.join("tree.zip");
    zip_create(&zip_path.to_string_lossy(),
        &[src.join("top.txt").to_string_lossy().into(),
          src.join("a").to_string_lossy().into()]).unwrap();

    let preview = zip_entries(&zip_path.to_string_lossy(), 100).unwrap();
    assert!(!preview.truncated);
    let paths: Vec<&str> = preview.entries.iter().map(|e| e.path.as_str()).collect();
    // Tree order: folder before its children, nested folder included.
    assert_eq!(paths, ["a", "a/b", "a/b/two.txt", "a/one.txt", "top.txt"], "{paths:?}");
    let a = preview.entries.iter().find(|e| e.path == "a").unwrap();
    assert!(a.is_dir && a.size == 12, "folder size is the sum below it: {a:?}");
    let two = preview.entries.iter().find(|e| e.path == "a/b/two.txt").unwrap();
    assert_eq!(two.name, "two.txt");
    assert_eq!(two.size, 7);

    // Cap: total still reported, entries truncated.
    let capped = zip_entries(&zip_path.to_string_lossy(), 2).unwrap();
    assert_eq!(capped.total, 5);
    assert!(capped.truncated && capped.entries.len() == 2);

    // Extract only the selected inner file; existing file is not overwritten.
    let dest = root.join("picked");
    fs::create_dir_all(&dest).unwrap();
    fs::write(dest.join("two.txt"), "old").unwrap();
    let written = zip_extract(&zip_path.to_string_lossy(),
        &["a/b/two.txt".to_string()], &dest.to_string_lossy()).unwrap();
    assert_eq!(written.len(), 1);
    assert_eq!(fs::read_to_string(dest.join("two.txt")).unwrap(), "old");
    assert_eq!(fs::read_to_string(dest.join("two (2).txt")).unwrap(), "1234567");
}

#[test]
fn audio_rejects_non_mp3_and_missing_file() {
    let root = tmp("audiobad");
    fs::write(root.join("song.wav"), b"not audio").unwrap();
    assert!(AudioPlayer::play(&root.join("song.wav").to_string_lossy()).is_err());
    assert!(AudioPlayer::play(&root.join("missing.mp3").to_string_lossy()).is_err());
}

/// Real playback through mpv/ffplay; ignored by default because it needs
/// a player and an audio device. Run manually with a dummy audio driver:
/// SDL_AUDIODRIVER=dummy cargo test -- --ignored audio_plays
#[test]
#[ignore]
fn audio_plays_pauses_and_stops_one_mp3() {
    let root = tmp("audioplay");
    let mp3 = root.join("tone.mp3");
    let made = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i", "sine=frequency=440:duration=5",
               "-codec:a", "libmp3lame", "-y"])
        .arg(&mp3).output().unwrap();
    assert!(made.status.success(), "ffmpeg make mp3: {}", String::from_utf8_lossy(&made.stderr));
    let mut player = AudioPlayer::play(&mp3.to_string_lossy()).unwrap();
    std::thread::sleep(Duration::from_millis(700));
    let st = player.status();
    assert!(st.playing && !st.finished, "{st:?}");
    assert!(st.duration.map(|d| d > 4.0).unwrap_or(false), "{st:?}");
    assert!(st.position > 0.2, "{st:?}");
    let paused = player.toggle_pause().unwrap();
    assert!(paused.paused && !paused.playing, "{paused:?}");
    let pos1 = player.status().position;
    std::thread::sleep(Duration::from_millis(600));
    let pos2 = player.status().position;
    assert!((pos2 - pos1).abs() < 0.35, "paused position must hold: {pos1} -> {pos2}");
    let resumed = player.toggle_pause().unwrap();
    assert!(resumed.playing, "{resumed:?}");
    player.stop();
    assert!(player.status().finished);
}

#[test]
fn git_status_stage_commit_log() {
    let root = tmp("git");
    let d = root.to_string_lossy().into_owned();
    git_init(&d).unwrap();
    // local identity for the test repo only
    for (k, v) in [("user.email", "test@example.com"), ("user.name", "Test")] {
        std::process::Command::new("git").arg("-C").arg(&root)
            .args(["config", k, v]).output().unwrap();
    }
    fs::write(root.join("a.txt"), "one\n").unwrap();
    let st = git_status(&d);
    assert!(st.is_repo);
    assert_eq!(st.files.len(), 1);
    assert_eq!(st.files[0].worktree, "?");
    git_stage(&d, &["a.txt".to_string()]).unwrap();
    let st = git_status(&d);
    assert_eq!(st.files[0].index, "A");
    git_commit(&d, "first").unwrap();
    assert!(git_status(&d).files.is_empty());
    fs::write(root.join("a.txt"), "one\ntwo\n").unwrap();
    let st = git_status(&d);
    assert_eq!(st.files[0].worktree, "M");
    assert!(git_diff(&d, "a.txt", false).unwrap().contains("+two"));
    let log = git_log(&d, 5).unwrap();
    assert_eq!(log[0].subject, "first");
    assert!(!git_status(&tmp("nogit").to_string_lossy()).is_repo);
}

#[test]
fn file_ops_search_trash() {
    // HOME is redirected so trash lands in the temp home, not the real one.
    let _g = HOME_LOCK.lock().unwrap();
    let root = tmp("ops");
    std::env::set_var("HOME", &root);
    let d = root.to_string_lossy().into_owned();
    create_folder(&d, "sub").unwrap();
    create_file(&root.join("sub").to_string_lossy(), "findme.txt").unwrap();
    create_file(&d, "other.md").unwrap();
    let found = search(&d, "findme", false, 10).unwrap();
    assert_eq!(found.len(), 1);
    let copied = copy_move(&[root.join("other.md").to_string_lossy().into()],
        &root.join("sub").to_string_lossy(), false).unwrap();
    assert!(PathBuf::from(&copied[0]).exists());
    let renamed = rename(&copied[0], "renamed.md").unwrap();
    assert!(renamed.ends_with("renamed.md"));
    trash(&[renamed]).unwrap();
    assert!(!root.join("sub/renamed.md").exists());
    assert!(root.join(".local/share/Trash/files/renamed.md").exists());
    assert!(root.join(".local/share/Trash/info/renamed.md.trashinfo").exists());
    let listed = list_dir(&d, false).unwrap();
    assert!(listed.iter().any(|e| e.name == "sub" && e.is_dir));
}

#[test]
fn image_thumb_and_preview() {
    let _g = HOME_LOCK.lock().unwrap();
    let root = tmp("img");
    std::env::set_var("HOME", &root);
    let img = image::RgbImage::from_pixel(64, 48, image::Rgb([200, 120, 90]));
    let p = root.join("pic.jpg");
    img.save(&p).unwrap();
    let thumb = thumbnail(&p.to_string_lossy(), 32).unwrap();
    assert!(thumb.starts_with("data:image/jpeg;base64,"));
    // second call hits the disk cache
    assert_eq!(thumbnail(&p.to_string_lossy(), 32).unwrap(), thumb);
    assert!(image_preview(&p.to_string_lossy(), 100).unwrap()
        .starts_with("data:image/jpeg;base64,"));
}

#[cfg(unix)]
#[test]
fn pty_real_shell_echo_and_cwd() {
    let root = tmp("pty");
    let out = Arc::new(Mutex::new(Vec::<u8>::new()));
    let out2 = out.clone();
    let mut term = pty::Pty::spawn(&root.to_string_lossy(), 80, 24,
        move |chunk| out2.lock().unwrap().extend_from_slice(&chunk)).unwrap();
    term.write(b"echo BUFFLO_PTY_OK; pwd\n").unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let text = String::from_utf8_lossy(&out.lock().unwrap()).into_owned();
        if text.contains("BUFFLO_PTY_OK") && text.contains(&root.to_string_lossy().to_string()) {
            break;
        }
        assert!(Instant::now() < deadline, "pty output so far: {text}");
        std::thread::sleep(Duration::from_millis(50));
    }
    term.resize(100, 30);
    term.kill();
}

#[test]
fn set_to_set_copy_move_overwrite() {
    let root = tmp("sets");
    let a = root.join("set1"); let b = root.join("set2");
    fs::create_dir_all(&a).unwrap(); fs::create_dir_all(&b).unwrap();
    fs::write(a.join("note.txt"), "from set1").unwrap();
    fs::write(b.join("note.txt"), "old in set2").unwrap();
    let src = vec![a.join("note.txt").to_string_lossy().into_owned()];
    let dest = b.to_string_lossy().into_owned();
    // no overwrite: existing file kept, copy lands as "note (2).txt"
    let out = copy_move_overwrite(&src, &dest, false, false).unwrap();
    assert!(out[0].ends_with("note (2).txt"), "{out:?}");
    assert_eq!(fs::read_to_string(b.join("note.txt")).unwrap(), "old in set2");
    assert!(a.join("note.txt").exists());
    // confirmed overwrite copy: target replaced, source kept
    copy_move_overwrite(&src, &dest, false, true).unwrap();
    assert_eq!(fs::read_to_string(b.join("note.txt")).unwrap(), "from set1");
    assert!(a.join("note.txt").exists());
    // confirmed overwrite move: source gone
    fs::write(a.join("note.txt"), "moved").unwrap();
    copy_move_overwrite(&src, &dest, true, true).unwrap();
    assert_eq!(fs::read_to_string(b.join("note.txt")).unwrap(), "moved");
    assert!(!a.join("note.txt").exists());
    // folder move to other set, and moving a folder into itself is refused
    fs::create_dir_all(a.join("dir/sub")).unwrap();
    fs::write(a.join("dir/sub/f.txt"), "x").unwrap();
    let dsrc = vec![a.join("dir").to_string_lossy().into_owned()];
    copy_move_overwrite(&dsrc, &dest, true, false).unwrap();
    assert_eq!(fs::read_to_string(b.join("dir/sub/f.txt")).unwrap(), "x");
    assert!(!a.join("dir").exists());
    let self_src = vec![b.join("dir").to_string_lossy().into_owned()];
    assert!(copy_move_overwrite(&self_src, &b.join("dir/sub").to_string_lossy(), true, true).is_err());
}

#[test]
fn file_info_hover_details() {
    let root = tmp("fileinfo");
    fs::write(root.join("a.txt"), "hello").unwrap();
    fs::create_dir_all(root.join("sub")).unwrap();
    fs::write(root.join("sub/b.txt"), "x").unwrap();
    // Minimal PNG header with IHDR 3x2.
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend_from_slice(&[0, 0, 0, 13]);
    png.extend_from_slice(b"IHDR");
    png.extend_from_slice(&3u32.to_be_bytes());
    png.extend_from_slice(&2u32.to_be_bytes());
    png.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
    fs::write(root.join("pic.png"), &png).unwrap();

    let f = file_info(&root.join("a.txt").to_string_lossy()).unwrap();
    assert_eq!(f.size, 5);
    assert!(!f.is_dir);
    assert!(f.permissions.contains('('), "{}", f.permissions);
    assert!(!f.owner.is_empty());
    let d = file_info(&root.to_string_lossy()).unwrap();
    assert!(d.is_dir);
    assert_eq!(d.items, Some(3));
    let img = file_info(&root.join("pic.png").to_string_lossy()).unwrap();
    assert_eq!(img.image_width, Some(3));
    assert_eq!(img.image_height, Some(2));
}

#[test]
fn backup_zip_roundtrip_list_restore() {
    let root = tmp("backup21");
    let a = root.join("myconf");
    fs::create_dir_all(a.join("sub")).unwrap();
    fs::write(a.join("settings.ini"), "theme=caramel").unwrap();
    fs::write(a.join("sub/deep.txt"), "deep-data").unwrap();
    let dest = root.join("backups");
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let mut last_pct = 0u64;
    let zip = backup_create_zip(
        &[a.to_string_lossy().into_owned()],
        &dest.to_string_lossy(),
        "myconf",
        &cancel,
        &mut |done, total, _| {
            if total > 0 {
                last_pct = done * 100 / total;
            }
        },
    )
    .unwrap();
    assert!(zip.ends_with(".zip") && PathBuf::from(&zip).exists(), "{zip}");
    assert_eq!(last_pct, 100);
    let items = backup_list2(&dest.to_string_lossy()).unwrap();
    assert_eq!(items.len(), 1);
    assert!(items[0].is_zip && items[0].size > 0);
    assert_eq!(items[0].sources, vec![a.to_string_lossy().into_owned()]);
    // restore to a chosen folder
    let out = root.join("restored");
    backup_restore_zip(&zip, &out.to_string_lossy(), &cancel, &mut |_, _, _| {}).unwrap();
    assert_eq!(
        fs::read_to_string(out.join("myconf/settings.ini")).unwrap(),
        "theme=caramel"
    );
    assert_eq!(
        fs::read_to_string(out.join("myconf/sub/deep.txt")).unwrap(),
        "deep-data"
    );
    // restore to original location overwrites changed file
    fs::write(a.join("settings.ini"), "changed").unwrap();
    backup_restore_zip(&zip, "", &cancel, &mut |_, _, _| {}).unwrap();
    assert_eq!(
        fs::read_to_string(a.join("settings.ini")).unwrap(),
        "theme=caramel"
    );
    // presets always list candidates with exists flags
    let presets = backup_presets();
    assert!(presets.len() >= 5);
    assert!(presets.iter().all(|p| !p.path.is_empty()));
    // cancel: partial zip removed
    let cancel2 = std::sync::atomic::AtomicBool::new(true);
    let r = backup_create_zip(
        &[a.to_string_lossy().into_owned()],
        &dest.to_string_lossy(),
        "cancelled",
        &cancel2,
        &mut |_, _, _| {},
    );
    assert!(r.is_err());
    assert_eq!(backup_list2(&dest.to_string_lossy()).unwrap().len(), 1);
}

#[test]
fn compress_mode_and_precompressed() {
    assert_eq!(CompressMode::from_str("fast"), CompressMode::Fast);
    assert_eq!(CompressMode::from_str("normal"), CompressMode::Normal);
    assert_eq!(CompressMode::from_str("max"), CompressMode::Max);
    assert_eq!(CompressMode::from_str(""), CompressMode::Fast);
    assert_eq!(CompressMode::Fast.level(), 1);
    assert!(is_precompressed_name("song.MP3"));
    assert!(is_precompressed_name("photo.jpg"));
    assert!(is_precompressed_name("movie.mkv"));
    assert!(is_precompressed_name("pack.tar.gz"));
    assert!(is_precompressed_name("app.AppImage"));
    assert!(!is_precompressed_name("notes.txt"));
    assert!(!is_precompressed_name("data.json"));
}

#[test]
fn zip_fast_stored_and_parallel_roundtrip() {
    let root = tmp("zipfast27");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    // 8 compressible files x ~2.5MB = ~20MB -> parallel path.
    let line = "2026-12-22 INFO request completed successfully status=200\n";
    let mut paths = Vec::new();
    for i in 0..8 {
        let p = src.join(format!("log{i}.log"));
        let mut data = String::new();
        while data.len() < 2_500_000 {
            data.push_str(&format!("{line} id={i} seq={}\n", data.len()));
        }
        fs::write(&p, &data).unwrap();
        paths.push(p.to_string_lossy().into_owned());
    }
    // Already-compressed files: stored, content must survive byte-exact.
    let mut media = Vec::new();
    for (i, ext) in ["mp3", "jpg", "mp4", "zip"].iter().enumerate() {
        let p = src.join(format!("media{i}.{ext}"));
        let data: Vec<u8> = (0..300_000u32).map(|n| ((n.wrapping_mul(2654435761)) >> 13) as u8).collect();
        fs::write(&p, &data).unwrap();
        media.push((p.clone(), data));
        paths.push(p.to_string_lossy().into_owned());
    }
    let zip_path = root.join("fast.zip");
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let mut last = 0u64;
    zip_create_progress_with_mode(
        &zip_path.to_string_lossy(), &paths, &[], CompressMode::Fast, &cancel,
        &mut |done, total, _| { if total > 0 { last = done * 100 / total; } },
    ).unwrap();
    assert_eq!(last, 100);
    assert!(!root.read_dir().unwrap().flatten()
        .any(|e| e.file_name().to_string_lossy().starts_with(".buffloexplorer-zip-")),
        "temp chunk dir must be cleaned");
    let out = root.join("out");
    let written = zip_extract(&zip_path.to_string_lossy(), &[], &out.to_string_lossy()).unwrap();
    assert_eq!(written.len(), 12);
    for (p, data) in &media {
        let name = p.file_name().unwrap();
        assert_eq!(&fs::read(out.join(name)).unwrap(), data, "{name:?} bytes differ");
    }
    assert!(fs::read_to_string(out.join("log0.log")).unwrap().contains("completed successfully"));
    // Cancel: partial zip removed.
    let cancel2 = std::sync::atomic::AtomicBool::new(true);
    let zip2 = root.join("cancelled.zip");
    assert!(zip_create_progress_with_mode(
        &zip2.to_string_lossy(), &paths, &[], CompressMode::Fast, &cancel2,
        &mut |_, _, _| {}).is_err());
    assert!(!zip2.exists());
}

#[test]
fn copy_move_and_extract_progress_roundtrip() {
    let root = tmp("progress27");
    let src = root.join("a");
    fs::create_dir_all(src.join("sub")).unwrap();
    fs::write(src.join("one.txt"), "one".repeat(1000)).unwrap();
    fs::write(src.join("sub/two.txt"), "two".repeat(1000)).unwrap();
    let dest = root.join("dest");
    fs::create_dir_all(&dest).unwrap();
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let mut last = 0u64;
    let out = copy_move_progress(
        &[src.to_string_lossy().into_owned()], &dest.to_string_lossy(),
        false, false, &cancel,
        &mut |done, total, _| { if total > 0 { last = done * 100 / total; } },
    ).unwrap();
    assert_eq!(last, 100);
    assert_eq!(fs::read_to_string(dest.join("a/sub/two.txt")).unwrap(), "two".repeat(1000));
    assert_eq!(out.len(), 1);
    // Extract progress
    let zip_path = root.join("x.zip");
    zip_create(&zip_path.to_string_lossy(), &[src.to_string_lossy().into_owned()]).unwrap();
    let out2 = root.join("out2");
    let mut last2 = 0u64;
    let written = zip_extract_progress(
        &zip_path.to_string_lossy(), &[], &out2.to_string_lossy(), &cancel,
        &mut |done, total, _| { if total > 0 { last2 = done * 100 / total; } },
    ).unwrap();
    assert_eq!(last2, 100);
    assert_eq!(written.len(), 2);
    assert_eq!(fs::read_to_string(out2.join("a/one.txt")).unwrap(), "one".repeat(1000));
}

#[test]
fn v28_symlink_loop_and_self_copy_and_zip_dest_inside() {
    let root = tmp("v28stab");
    let src = root.join("src");
    fs::create_dir_all(src.join("sub")).unwrap();
    fs::write(src.join("sub/needle.txt"), "x").unwrap();
    #[cfg(unix)]
    {
        // Symlink loop: search must terminate and still find the file.
        std::os::unix::fs::symlink(&src, src.join("loop")).unwrap();
        let hits = search(&src.to_string_lossy(), "needle", false, 500).unwrap();
        assert_eq!(hits.len(), 1, "{hits:?}");
        // Copy into itself through a symlink must be refused.
        let link = root.join("link-to-src");
        std::os::unix::fs::symlink(&src, &link).unwrap();
        let r = copy_move(
            &[src.to_string_lossy().into_owned()],
            &link.join("sub").to_string_lossy(),
            false,
        );
        assert!(r.is_err(), "self-copy via symlink must fail: {r:?}");
        assert!(!src.join("sub/src").exists());
    }
    // Zip destination inside the source folder, pre-existing: the old
    // file is replaced only on success and is not included in itself.
    let dest = src.join("out.zip");
    fs::write(&dest, b"OLD").unwrap();
    zip_create(&dest.to_string_lossy(), &[src.to_string_lossy().into_owned()]).unwrap();
    let top = zip_list(&dest.to_string_lossy(), "").unwrap();
    assert!(top.iter().any(|e| e.name == "src"), "{top:?}");
    let inner = zip_list(&dest.to_string_lossy(), "src").unwrap();
    assert!(
        !inner.iter().any(|e| e.name == "out.zip"),
        "dest must not include itself: {inner:?}"
    );
    // Cancelled zip leaves the pre-existing destination untouched.
    fs::write(&dest, b"KEEP-ME").unwrap();
    let cancel = std::sync::atomic::AtomicBool::new(true);
    let r = zip_create_progress(
        &dest.to_string_lossy(),
        &[src.to_string_lossy().into_owned()],
        &[],
        &cancel,
        &mut |_, _, _| {},
    );
    assert!(r.is_err());
    assert_eq!(fs::read(&dest).unwrap(), b"KEEP-ME");
}
