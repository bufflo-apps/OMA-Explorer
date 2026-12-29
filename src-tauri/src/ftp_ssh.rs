// FTP + SSH connect, attached to OMA-Explorer.
// Original BuffloBox remote used system ssh/scp (sshpass -e for password);
// FTP had no dedicated original feature, so this uses system curl.
// Passwords are per-connection only: never saved, never in argv.
use serde::Serialize;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

#[derive(Serialize)]
pub struct RemoteEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: String,
    // v25: same date column as the local explorer.
    pub modified: String,
}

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

fn check_host(host: &str) -> Result<String, String> {
    let h = host.trim();
    if h.is_empty()
        || h.starts_with('-')
        || !h
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-_:[]".contains(c))
    {
        return Err("주소가 올바르지 않아요".into());
    }
    Ok(h.to_string())
}
fn check_user(user: &str) -> Result<String, String> {
    let u = user.trim();
    if u.starts_with('-')
        || !u
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-_@\\".contains(c))
    {
        return Err("계정이 올바르지 않아요".into());
    }
    Ok(u.to_string())
}
fn check_port(port: u16, default: u16) -> u16 {
    if port == 0 {
        default
    } else {
        port
    }
}
fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}
fn parse_ls(text: &str) -> Vec<RemoteEntry> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with("total ") {
            continue;
        }
        // MLSD: type=file;size=123;modify=20260101000000; name
        if line.contains(';') && line.contains("type=") {
            if let Some((facts, name)) = line.split_once("; ") {
                let name = name.trim().to_string();
                if name == "." || name == ".." || name.is_empty() {
                    continue;
                }
                let size = facts
                    .split(';')
                    .find_map(|f| f.strip_prefix("size="))
                    .unwrap_or("")
                    .to_string();
                let modified = facts
                    .split(';')
                    .find_map(|f| f.strip_prefix("modify="))
                    .unwrap_or("")
                    .to_string();
                out.push(RemoteEntry {
                    is_dir: facts.contains("type=dir"),
                    size,
                    modified,
                    name,
                });
                continue;
            }
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        // Windows FTP: 01-01-26  10:00AM       <DIR>          folder
        if parts.len() >= 4 && (parts[2] == "<DIR>" || parts[2].chars().all(|c| c.is_ascii_digit()))
        {
            let name = parts[3..].join(" ");
            if name != "." && name != ".." {
                out.push(RemoteEntry {
                    is_dir: parts[2] == "<DIR>",
                    size: if parts[2] == "<DIR>" {
                        String::new()
                    } else {
                        parts[2].to_string()
                    },
                    modified: format!("{} {}", parts[0], parts[1]),
                    name,
                });
            }
            continue;
        }
        if parts.len() >= 9
            && (line.starts_with('d') || line.starts_with('-') || line.starts_with('l'))
        {
            let name = parts[8..].join(" ");
            let name = name.split(" -> ").next().unwrap_or(&name).to_string();
            if name == "." || name == ".." {
                continue;
            }
            out.push(RemoteEntry {
                is_dir: line.starts_with('d'),
                size: parts[4].to_string(),
                modified: parts[5..8].join(" "),
                name,
            });
            continue;
        }
        // 이름만 오는 목록(NLST 등)
        let name = line
            .trim()
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or("")
            .to_string();
        if !name.is_empty() && name != "." && name != ".." {
            out.push(RemoteEntry {
                is_dir: line.trim().ends_with('/'),
                size: String::new(),
                modified: String::new(),
                name,
            });
        }
    }
    out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.cmp(&b.name)));
    out
}

// ---------- FTP (curl) ----------
/// 주소 칸에 ftp://, 계정@, 포트, 뒤 경로를 같이 넣어도 받아준다.
/// Returns (scheme, host, port): ftps:// is PRESERVED (it used to be
/// stripped and silently downgraded to plain ftp://).
fn normalize_ftp_host(host: &str, port: u16) -> Result<(String, String, u16), String> {
    let mut h = host.trim().to_string();
    let mut scheme = "ftp".to_string();
    for prefix in ["ftp://", "ftps://", "FTP://", "FTPS://"] {
        if let Some(rest) = h.strip_prefix(prefix) {
            scheme = prefix.trim_end_matches("://").to_ascii_lowercase();
            h = rest.to_string();
            break;
        }
    }
    if let Some((_, rest)) = h.rsplit_once('@') {
        h = rest.to_string();
    }
    h = h.split('/').next().unwrap_or("").to_string();
    let mut port = port;
    if !h.starts_with('[') {
        if let Some((name, p)) = h.rsplit_once(':') {
            if let Ok(parsed) = p.parse::<u16>() {
                h = name.to_string();
                if port == 0 || port == 21 {
                    port = parsed;
                }
            }
        }
    }
    let default_port = if scheme == "ftps" { 990 } else { 21 };
    // An explicit non-default port in the field wins; the UI's 21
    // placeholder must not override the ftps default.
    let port = if scheme == "ftps" && (port == 0 || port == 21) {
        default_port
    } else {
        check_port(port, default_port)
    };
    Ok((scheme, check_host(&h)?, port))
}
fn ftp_encode_path(path: &str) -> String {
    let mut out = String::new();
    for seg in path.split('/') {
        if !out.is_empty() || path.starts_with('/') {
            out.push('/');
        }
        for b in seg.bytes() {
            if b.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:@".contains(&b) {
                out.push(b as char);
            } else {
                out.push_str(&format!("%{b:02X}"));
            }
        }
    }
    if out.is_empty() {
        out.push('/');
    }
    out
}
fn ftp_url(scheme: &str, host: &str, port: u16, path: &str) -> String {
    let p = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };
    format!("{scheme}://{host}:{port}{}", ftp_encode_path(&p))
}
fn check_no_control(what: &str, v: &str) -> Result<(), String> {
    if v.chars().any(|c| c.is_control()) {
        return Err(format!("{what}에 제어 문자가 있어요"));
    }
    Ok(())
}
fn curl_ftp(
    user: &str,
    password: &str,
    url: &str,
    extra: &[&str],
    create_dirs: bool,
    secure: bool,
) -> Result<String, String> {
    // Credentials go into a curl config on stdin: a newline/control
    // char in user/password could inject extra config directives.
    check_no_control("계정", user)?;
    check_no_control("비밀번호", password)?;
    let user = if user.is_empty() { "anonymous" } else { user };
    let password = if password.is_empty() && user == "anonymous" {
        "bufflo@example.com"
    } else {
        password
    };
    let mut cmd = Command::new("curl");
    // No --max-time: a fixed 300s cap killed large transfers. Stall
    // detection instead (abort only if <1 B/s for 5 minutes).
    cmd.args([
        "-sS",
        "--connect-timeout",
        "15",
        "--speed-limit",
        "1",
        "--speed-time",
        "300",
    ]);
    if secure {
        // FTPS: require TLS, never fall back to plaintext.
        cmd.arg("--ssl-reqd");
    }
    if create_dirs {
        cmd.arg("--ftp-create-dirs");
    }
    cmd.args(["-K", "-"]);
    cmd.args(extra);
    cmd.arg("--");
    cmd.arg(url);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("curl 실행 실패: {e}"))?;
    // credentials via stdin config, not argv
    let cfg = format!(
        "user = \"{}:{}\"\n",
        user.replace('\\', "\\\\").replace('"', "\\\""),
        password.replace('\\', "\\\\").replace('"', "\\\"")
    );
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(cfg.as_bytes());
    }
    let o = child.wait_with_output().map_err(|e| e.to_string())?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).into_owned())
    } else {
        Err(format!(
            "FTP 실패: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        ))
    }
}

#[tauri::command(async)]
pub fn ftp_list(
    host: String,
    port: u16,
    user: String,
    password: String,
    path: String,
) -> Result<Vec<RemoteEntry>, String> {
    let (scheme, host, port) = normalize_ftp_host(&host, port)?;
    let secure = scheme == "ftps";
    let user = check_user(&user)?;
    check_no_control("경로", &path)?;
    let p = if path.trim().is_empty() {
        "/".into()
    } else {
        path.trim().to_string()
    };
    let url = ftp_url(&scheme, &host, port, &format!("{}/", p.trim_end_matches('/')));
    let text = match curl_ftp(&user, &password, &url, &[], false, secure) {
        Ok(t) => t,
        Err(first) => {
            curl_ftp(&user, &password, &url, &["--disable-epsv"], false, secure)
                .map_err(|_| first)?
        }
    };
    let items = parse_ls(&text);
    if items.is_empty() {
        // LIST가 비는 서버는 MLSD로 다시 묻는다.
        if let Ok(mlsd) = curl_ftp(&user, &password, &url, &["-X", "MLSD"], false, secure) {
            let items = parse_ls(&mlsd);
            if !items.is_empty() {
                return Ok(items);
            }
        }
    }
    Ok(items)
}

#[tauri::command(async)]
pub fn ftp_download(
    host: String,
    port: u16,
    user: String,
    password: String,
    remote_path: String,
    local_dir: String,
) -> Result<String, String> {
    let (scheme, nhost, port) = normalize_ftp_host(&host, port)?;
    let secure = scheme == "ftps";
    let user = check_user(&user)?;
    check_no_control("원격 경로", &remote_path)?;
    let dir = expand(local_dir.trim());
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let remote = remote_path.trim().trim_end_matches('/').to_string();
    let name = remote.rsplit('/').next().unwrap_or("").to_string();
    if name.is_empty() || name == "." || name == ".." {
        return Err(format!("다운로드할 파일 이름이 올바르지 않아요: {remote_path}"));
    }
    let dst = dir.join(&name);
    let url = ftp_url(&scheme, &nhost, port, &remote);
    // Download to a temp sibling, rename on success: a failed or
    // interrupted transfer leaves no partial file at the real name
    // and never clobbers a previous good copy.
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let tmp = dir.join(format!(
        ".oma-part-{}-{}-{name}",
        std::process::id(),
        SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    match curl_ftp(&user, &password, &url, &["-o", &tmp.to_string_lossy()], false, secure) {
        Ok(_) => {
            if dst.is_dir() {
                let _ = std::fs::remove_file(&tmp);
                return Err(format!("같은 이름의 폴더가 있어요: {}", dst.display()));
            }
            std::fs::rename(&tmp, &dst).map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                e.to_string()
            })?;
            Ok(format!("다운로드했어요: {}", dst.display()))
        }
        Err(first) => {
            let _ = std::fs::remove_file(&tmp); // partial cleanup
            // 폴더면 목록을 받아 안쪽까지 재귀 다운로드한다.
            // 없는 파일/폴더는 목록도 실패하므로 원래 오류를 돌려준다.
            // Pass the ORIGINAL host (with scheme) so ftps survives.
            let items = ftp_list(
                host.clone(), port, user.clone(), password.clone(), remote.clone(),
            )
            .map_err(|_| first)?;
            std::fs::create_dir_all(&dst).map_err(|e| e.to_string())?;
            for item in items {
                if item.name.is_empty()
                    || item.name == "."
                    || item.name == ".."
                    || item.name.contains('/')
                    || item.name.contains('\\')
                    || item.name.chars().any(|c| c.is_control())
                {
                    return Err(format!("서버가 준 이름이 올바르지 않아요: {:?}", item.name));
                }
                ftp_download(
                    host.clone(),
                    port,
                    user.clone(),
                    password.clone(),
                    format!("{remote}/{}", item.name),
                    dst.to_string_lossy().into_owned(),
                )?;
            }
            Ok(format!("다운로드했어요: {}", dst.display()))
        }
    }
}

#[tauri::command(async)]
pub fn ftp_upload(
    host: String,
    port: u16,
    user: String,
    password: String,
    local_path: String,
    remote_dir: String,
) -> Result<String, String> {
    let (scheme, nhost, port) = normalize_ftp_host(&host, port)?;
    let secure = scheme == "ftps";
    let user = check_user(&user)?;
    check_no_control("원격 경로", &remote_dir)?;
    let src = expand(local_path.trim());
    if src.is_dir() {
        let name = src
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let rd = remote_dir.trim().trim_end_matches('/');
        let target = format!("{rd}/{name}");
        // 빈 폴더도 생기도록 먼저 만든다(이미 있으면 목록 확인으로 통과).
        check_no_control("폴더 이름", &name)?;
        let root_url = ftp_url(&scheme, &nhost, port, "/");
        if let Err(e) = curl_ftp(
            &user,
            &password,
            &root_url,
            &["-Q", &format!("MKD {target}")],
            false,
            secure,
        ) {
            ftp_list(host.clone(), port, user.clone(), password.clone(), target.clone())
                .map_err(|_| e)?;
        }
        let mut entries: Vec<_> = std::fs::read_dir(&src)
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            ftp_upload(
                host.clone(),
                port,
                user.clone(),
                password.clone(),
                entry.path().to_string_lossy().into_owned(),
                target.clone(),
            )?;
        }
        return Ok(format!("업로드했어요: {target}"));
    }
    if !src.is_file() {
        return Err(format!("파일이 없어요: {}", src.display()));
    }
    let name = src
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    check_no_control("파일 이름", &name)?;
    let rd = remote_dir.trim().trim_end_matches('/');
    let url = ftp_url(&scheme, &nhost, port, &format!("{rd}/{name}"));
    curl_ftp(&user, &password, &url, &["-T", &src.to_string_lossy()], true, secure)?;
    Ok(format!("업로드했어요: {rd}/{name}"))
}

// ---------- SSH (system ssh/scp, original remote 방식) ----------
/// Accept `ssh://user@host:port/path`, `user@host`, `host:port` in
/// the host field, like the FTP side. Returns (host, port, user_hint).
fn normalize_ssh_host(
    host: &str,
    port: u16,
    user: &str,
) -> Result<(String, u16, String), String> {
    let mut h = host.trim().to_string();
    for prefix in ["ssh://", "sftp://", "SSH://", "SFTP://"] {
        if let Some(rest) = h.strip_prefix(prefix) {
            h = rest.to_string();
            break;
        }
    }
    let mut user = user.trim().to_string();
    if let Some((u, rest)) = h.rsplit_once('@') {
        if user.is_empty() {
            user = u.split(':').next().unwrap_or("").to_string();
        }
        h = rest.to_string();
    }
    h = h.split('/').next().unwrap_or("").to_string();
    let mut port = port;
    if !h.starts_with('[') {
        if let Some((name, p)) = h.rsplit_once(':') {
            if let Ok(parsed) = p.parse::<u16>() {
                h = name.to_string();
                if port == 0 || port == 22 {
                    port = parsed;
                }
            }
        }
    }
    Ok((check_host(&h)?, check_port(port, 22), check_user(&user)?))
}
fn ensure_sshpass(password: &str) -> Result<(), String> {
    if password.is_empty() {
        return Ok(());
    }
    let found = std::env::var_os("PATH")
        .map(|paths| {
            std::env::split_paths(&paths).any(|d| d.join("sshpass").is_file())
        })
        .unwrap_or(false);
    if found {
        Ok(())
    } else {
        Err("비밀번호 접속에는 sshpass가 필요해요. sshpass를 설치하거나 비밀번호를 비우고 키 인증을 쓰세요".into())
    }
}
fn ssh_cmd(host: &str, port: u16, user: &str, password: &str, program: &str) -> Command {
    let mut cmd = if password.is_empty() {
        Command::new(program)
    } else {
        let mut c = Command::new("sshpass");
        c.arg("-e").arg(program);
        c.env("SSHPASS", password);
        c
    };
    if program == "scp" {
        cmd.args(["-P", &port.to_string()]);
    } else {
        cmd.args(["-p", &port.to_string()]);
    }
    cmd.args([
        "-o",
        "ConnectTimeout=15",
        "-o",
        "ConnectionAttempts=1",
        "-o",
        "ServerAliveInterval=15",
        "-o",
        "ServerAliveCountMax=4",
        "-o",
        "StrictHostKeyChecking=accept-new",
    ]);
    if password.is_empty() {
        // Key/agent auth only: never hang on an interactive prompt
        // nobody can answer (stdin is null anyway).
        cmd.args(["-o", "BatchMode=yes"]);
    } else {
        // sshpass feeds the password prompt; BatchMode would disable
        // password auth entirely, so limit prompts instead.
        cmd.args([
            "-o",
            "BatchMode=no",
            "-o",
            "PreferredAuthentications=password,keyboard-interactive",
            "-o",
            "NumberOfPasswordPrompts=1",
        ]);
    }
    let _ = (host, user);
    cmd
}
fn ssh_target(host: &str, user: &str) -> String {
    if user.is_empty() {
        host.to_string()
    } else {
        format!("{user}@{host}")
    }
}
/// Quote a remote path for scp: the remote side is shell-parsed, so
/// spaces/metachars must be quoted. `~`/`~/...` keep the tilde
/// outside the quotes so it still expands to the remote home.
fn scp_remote_path(path: &str) -> String {
    let p = path.trim();
    if p == "~" {
        "~".to_string()
    } else if let Some(rest) = p.strip_prefix("~/") {
        format!("~/{}", shell_quote(rest))
    } else {
        shell_quote(p)
    }
}
fn run(cmd: &mut Command, what: &str) -> Result<String, String> {
    let o = cmd
        .stdin(Stdio::null())
        .output()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                format!("{what} 실행 실패: ssh/scp/sshpass 중 없는 프로그램이 있어요 ({e})")
            } else {
                format!("{what} 실행 실패: {e}")
            }
        })?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).into_owned())
    } else {
        Err(format!(
            "{what} 실패: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        ))
    }
}

#[tauri::command(async)]
pub fn ssh_test(host: String, port: u16, user: String, password: String) -> Result<String, String> {
    let (host, port, user) = normalize_ssh_host(&host, port, &user)?;
    ensure_sshpass(&password)?;
    let mut cmd = ssh_cmd(&host, port, &user, &password, "ssh");
    cmd.arg(ssh_target(&host, &user))
        .arg("echo ssh-ok; hostname; pwd");
    let out = run(&mut cmd, "SSH 접속")?;
    Ok(format!("SSH 접속됐어요\n{out}"))
}

#[tauri::command(async)]
pub fn ssh_list(
    host: String,
    port: u16,
    user: String,
    password: String,
    path: String,
) -> Result<Vec<RemoteEntry>, String> {
    let (host, port, user) = normalize_ssh_host(&host, port, &user)?;
    ensure_sshpass(&password)?;
    check_no_control("경로", &path)?;
    let p = if path.trim().is_empty() {
        "~".into()
    } else {
        path.trim().to_string()
    };
    let remote = if p == "~" {
        "ls -la -- ~".to_string()
    } else if let Some(rest) = p.strip_prefix("~/") {
        // '~/폴더'를 통째로 따옴표로 감싸면 ~가 안 풀려 하위 폴더가
        // 열리지 않았다. ~는 밖에 두고 나머지만 감싼다.
        format!("ls -la -- ~/{}", shell_quote(rest))
    } else {
        format!("ls -la -- {}", shell_quote(&p))
    };
    let mut cmd = ssh_cmd(&host, port, &user, &password, "ssh");
    cmd.arg(ssh_target(&host, &user)).arg(remote);
    let out = run(&mut cmd, "SSH 목록")?;
    Ok(parse_ls(&out))
}

#[tauri::command(async)]
pub fn ssh_download(
    host: String,
    port: u16,
    user: String,
    password: String,
    remote_path: String,
    local_dir: String,
) -> Result<String, String> {
    let (host, port, user) = normalize_ssh_host(&host, port, &user)?;
    ensure_sshpass(&password)?;
    check_no_control("원격 경로", &remote_path)?;
    if remote_path.trim().is_empty() || remote_path.trim() == "/" {
        return Err("다운로드할 원격 경로를 지정하세요 (루트 전체는 안 돼요)".into());
    }
    let dir = expand(local_dir.trim());
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut cmd = ssh_cmd(&host, port, &user, &password, "scp");
    cmd.arg("-r")
        .arg("--")
        .arg(format!(
            "{}:{}",
            ssh_target(&host, &user),
            scp_remote_path(&remote_path)
        ))
        .arg(&dir);
    run(&mut cmd, "SSH 다운로드")?;
    Ok(format!("다운로드했어요: {}", dir.display()))
}

#[tauri::command(async)]
pub fn ssh_upload(
    host: String,
    port: u16,
    user: String,
    password: String,
    local_path: String,
    remote_dir: String,
) -> Result<String, String> {
    let (host, port, user) = normalize_ssh_host(&host, port, &user)?;
    ensure_sshpass(&password)?;
    check_no_control("원격 경로", &remote_dir)?;
    let src = expand(local_path.trim());
    if !src.exists() {
        return Err(format!("파일이 없어요: {}", src.display()));
    }
    let rd = if remote_dir.trim().is_empty() {
        "~".into()
    } else {
        remote_dir.trim().to_string()
    };
    let mut cmd = ssh_cmd(&host, port, &user, &password, "scp");
    if src.is_dir() {
        cmd.arg("-r");
    }
    cmd.arg("--")
        .arg(&src)
        .arg(format!(
            "{}:{}",
            ssh_target(&host, &user),
            scp_remote_path(&rd)
        ));
    run(&mut cmd, "SSH 업로드")?;
    Ok(format!("업로드했어요: {rd}"))
}

// ---------- 멀티 커넥션: 동시 1~16개 병렬 전송 ----------
fn clamp_concurrency(n: usize) -> usize {
    n.clamp(1, 16)
}
fn run_parallel<T, F>(items: Vec<T>, concurrency: usize, job: F) -> Vec<Result<String, String>>
where
    T: Send,
    F: Fn(T) -> Result<String, String> + Sync,
{
    let concurrency = clamp_concurrency(concurrency).min(items.len().max(1));
    let queue = std::sync::Mutex::new(items.into_iter().enumerate().collect::<Vec<_>>());
    let results: std::sync::Mutex<Vec<(usize, Result<String, String>)>> =
        std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..concurrency {
            scope.spawn(|| loop {
                let next = queue.lock().unwrap().pop();
                let Some((idx, item)) = next else { break };
                let result = job(item);
                results.lock().unwrap().push((idx, result));
            });
        }
    });
    let mut out = results.into_inner().unwrap();
    out.sort_by_key(|(idx, _)| *idx);
    out.into_iter().map(|(_, r)| r).collect()
}
fn summarize(results: Vec<Result<String, String>>, concurrency: usize) -> Result<String, String> {
    let total = results.len();
    let ok = results.iter().filter(|r| r.is_ok()).count();
    let mut lines = vec![format!(
        "동시 {}개로 {ok}/{total}개 완료",
        clamp_concurrency(concurrency)
    )];
    for r in results {
        match r {
            Ok(m) => lines.push(m),
            Err(e) => lines.push(format!("실패: {e}")),
        }
    }
    if ok == 0 && total > 0 {
        Err(lines.join("\n"))
    } else {
        Ok(lines.join("\n"))
    }
}

#[tauri::command(async)]
pub fn ftp_download_many(
    host: String,
    port: u16,
    user: String,
    password: String,
    remote_paths: Vec<String>,
    local_dir: String,
    concurrency: usize,
) -> Result<String, String> {
    let results = run_parallel(remote_paths, concurrency, |remote_path| {
        ftp_download(
            host.clone(),
            port,
            user.clone(),
            password.clone(),
            remote_path,
            local_dir.clone(),
        )
    });
    summarize(results, concurrency)
}
#[tauri::command(async)]
pub fn ftp_upload_many(
    host: String,
    port: u16,
    user: String,
    password: String,
    local_paths: Vec<String>,
    remote_dir: String,
    concurrency: usize,
) -> Result<String, String> {
    let results = run_parallel(local_paths, concurrency, |local_path| {
        ftp_upload(
            host.clone(),
            port,
            user.clone(),
            password.clone(),
            local_path,
            remote_dir.clone(),
        )
    });
    summarize(results, concurrency)
}
#[tauri::command(async)]
pub fn ssh_download_many(
    host: String,
    port: u16,
    user: String,
    password: String,
    remote_paths: Vec<String>,
    local_dir: String,
    concurrency: usize,
) -> Result<String, String> {
    let results = run_parallel(remote_paths, concurrency, |remote_path| {
        ssh_download(
            host.clone(),
            port,
            user.clone(),
            password.clone(),
            remote_path,
            local_dir.clone(),
        )
    });
    summarize(results, concurrency)
}
#[tauri::command(async)]
pub fn ssh_upload_many(
    host: String,
    port: u16,
    user: String,
    password: String,
    local_paths: Vec<String>,
    remote_dir: String,
    concurrency: usize,
) -> Result<String, String> {
    let results = run_parallel(local_paths, concurrency, |local_path| {
        ssh_upload(
            host.clone(),
            port,
            user.clone(),
            password.clone(),
            local_path,
            remote_dir.clone(),
        )
    });
    summarize(results, concurrency)
}

// ---- v27: FTP/SSH many-transfer jobs: progress popup + cancel ----
// Progress is completed-files / total-files; cancel stops files that
// have not started yet (an in-flight curl/scp finishes its file).
#[derive(Default)]
pub struct RemoteJobs(
    pub std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<std::sync::atomic::AtomicBool>>>,
);

#[tauri::command]
pub fn remote_job_cancel(state: tauri::State<RemoteJobs>, job_id: String) {
    if let Some(f) = state.0.lock().unwrap().get(&job_id) {
        f.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

fn run_parallel_job<T, F>(
    app: &tauri::AppHandle,
    state: &RemoteJobs,
    job_id: &str,
    items: Vec<T>,
    concurrency: usize,
    label: &(dyn Fn(&T) -> String + Sync),
    job: F,
) -> Vec<Result<String, String>>
where
    T: Send,
    F: Fn(T) -> Result<String, String> + Sync,
{
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use tauri::Emitter;
    let total = items.len() as u64;
    let flag = std::sync::Arc::new(AtomicBool::new(false));
    state.0.lock().unwrap().insert(job_id.to_string(), flag.clone());
    let done = AtomicU64::new(0);
    let results = run_parallel(items, concurrency, |item| {
        if flag.load(Ordering::Relaxed) {
            return Err("취소했어요".into());
        }
        let name = label(&item);
        let r = job(item);
        let d = done.fetch_add(1, Ordering::Relaxed) + 1;
        let _ = app.emit("job-progress", serde_json::json!({
            "jobId": job_id, "done": d, "total": total, "name": name
        }));
        r
    });
    state.0.lock().unwrap().remove(job_id);
    results
}

#[tauri::command(async)]
pub fn ftp_download_many_job(
    app: tauri::AppHandle,
    state: tauri::State<RemoteJobs>,
    job_id: String,
    host: String,
    port: u16,
    user: String,
    password: String,
    remote_paths: Vec<String>,
    local_dir: String,
    concurrency: usize,
) -> Result<String, String> {
    let results = run_parallel_job(&app, &state, &job_id, remote_paths, concurrency,
        &|p: &String| p.rsplit('/').next().unwrap_or(p).to_string(),
        |item| ftp_download(host.clone(), port, user.clone(), password.clone(), item, local_dir.clone()));
    summarize(results, concurrency)
}

#[tauri::command(async)]
pub fn ftp_upload_many_job(
    app: tauri::AppHandle,
    state: tauri::State<RemoteJobs>,
    job_id: String,
    host: String,
    port: u16,
    user: String,
    password: String,
    local_paths: Vec<String>,
    remote_dir: String,
    concurrency: usize,
) -> Result<String, String> {
    let results = run_parallel_job(&app, &state, &job_id, local_paths, concurrency,
        &|p: &String| p.rsplit('/').next().unwrap_or(p).to_string(),
        |item| ftp_upload(host.clone(), port, user.clone(), password.clone(), item, remote_dir.clone()));
    summarize(results, concurrency)
}

#[tauri::command(async)]
pub fn ssh_download_many_job(
    app: tauri::AppHandle,
    state: tauri::State<RemoteJobs>,
    job_id: String,
    host: String,
    port: u16,
    user: String,
    password: String,
    remote_paths: Vec<String>,
    local_dir: String,
    concurrency: usize,
) -> Result<String, String> {
    let results = run_parallel_job(&app, &state, &job_id, remote_paths, concurrency,
        &|p: &String| p.rsplit('/').next().unwrap_or(p).to_string(),
        |item| ssh_download(host.clone(), port, user.clone(), password.clone(), item, local_dir.clone()));
    summarize(results, concurrency)
}

#[tauri::command(async)]
pub fn ssh_upload_many_job(
    app: tauri::AppHandle,
    state: tauri::State<RemoteJobs>,
    job_id: String,
    host: String,
    port: u16,
    user: String,
    password: String,
    local_paths: Vec<String>,
    remote_dir: String,
    concurrency: usize,
) -> Result<String, String> {
    let results = run_parallel_job(&app, &state, &job_id, local_paths, concurrency,
        &|p: &String| p.rsplit('/').next().unwrap_or(p).to_string(),
        |item| ssh_upload(host.clone(), port, user.clone(), password.clone(), item, remote_dir.clone()));
    summarize(results, concurrency)
}

#[cfg(test)]
mod remote_validation_tests {
    use super::*;
    #[test]
    fn ftps_scheme_preserved() {
        let (scheme, host, port) = normalize_ftp_host("ftps://example.com", 21).unwrap();
        assert_eq!((scheme.as_str(), host.as_str(), port), ("ftps", "example.com", 990));
        let (scheme, _, port) = normalize_ftp_host("ftp://example.com:2121/x", 21).unwrap();
        assert_eq!((scheme.as_str(), port), ("ftp", 2121));
    }
    #[test]
    fn ssh_host_normalized() {
        let (host, port, user) =
            normalize_ssh_host("ssh://alice@example.com:2222/home", 22, "").unwrap();
        assert_eq!((host.as_str(), port, user.as_str()), ("example.com", 2222, "alice"));
        assert!(normalize_ssh_host("-oProxyCommand=x", 22, "").is_err());
    }
    #[test]
    fn scp_path_quoting() {
        assert_eq!(scp_remote_path("~"), "~");
        assert_eq!(scp_remote_path("~/a b"), "~/'a b'");
        assert_eq!(scp_remote_path("/a b/$(x)"), "'/a b/$(x)'");
    }
    #[test]
    fn control_chars_rejected() {
        assert!(check_no_control("비밀번호", "a\nb").is_err());
        assert!(check_no_control("비밀번호", "abc").is_ok());
    }
}
