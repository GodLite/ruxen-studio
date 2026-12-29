//! Headless child isolation. Network is not needed for in-process multiplayer.
use super::{bad, RR};
use std::{
    fs,
    io::Read,
    path::Path,
    process::{Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

pub fn run(c: Command, d: &Path, exe: &Path, seconds: u64) -> RR<()> {
    run_guarded(c, d, exe, seconds, None).map(|_| ())
}

/// The existing editor's read-only native inspection command needs only the
/// freshly populated private copy and a bounded JSON stdout receipt. It uses
/// the same firewall/seccomp, profile and deadline checks as every other child.
pub fn run_native_inspect(
    c: Command,
    d: &Path,
    exe: &Path,
    workspace: &Path,
    seconds: u64,
) -> RR<Vec<u8>> {
    if workspace != d.join("workspace") {
        return bad("native inspection workspace must be the isolated copy");
    }
    super::check(workspace, true)?;
    run_guarded(c, d, exe, seconds, Some(workspace))
}

fn run_guarded(
    mut c: Command,
    d: &Path,
    exe: &Path,
    seconds: u64,
    inspect_root: Option<&Path>,
) -> RR<Vec<u8>> {
    c.env_clear();
    for k in ["SystemRoot", "WINDIR", "SystemDrive", "LANG", "LC_ALL"] {
        if let Some(v) = std::env::var_os(k) {
            c.env(k, v);
        }
    }
    let profile = d.join("profile");
    for n in [
        "home", "data", "config", "state", "cache", "pictures", "tmp",
    ] {
        fs::create_dir_all(profile.join(n))?
    }
    for (k, n) in [
        ("HOME", "home"),
        ("USERPROFILE", "home"),
        ("APPDATA", "config"),
        ("LOCALAPPDATA", "data"),
        ("XDG_CONFIG_HOME", "config"),
        ("XDG_DATA_HOME", "data"),
        ("XDG_STATE_HOME", "state"),
        ("XDG_RUNTIME_DIR", "state"),
        ("XDG_CACHE_HOME", "cache"),
        ("RUSTUDIO_COOKIE_FILE", "absent"),
        ("RUSTUDIO_SESSION_CACHE", "cache/session"),
        ("RUSTUDIO_CACHE_DIR", "cache"),
        ("RUSTUDIO_MCP_SETTINGS", "config/no-mcp"),
        ("RUSTUDIO_MCP_SESSIONS", "state/no-mcp"),
        ("RUSTUDIO_LOCAL_DATASTORE_DIR", "state"),
        ("TMP", "tmp"),
        ("TEMP", "tmp"),
        ("TMPDIR", "tmp"),
    ] {
        c.env(k, profile.join(n));
    }
    for k in [
        "RUSTUDIO_NO_KEYRING",
        "RUSTUDIO_OFFLINE",
        "RUSTUDIO_NO_STUDIO_FETCH",
        "RUSTUDIO_NO_UPDATE_CHECK",
        "RUSTUDIO_NO_ADDONS",
        "RUSTUDIO_NO_PLUGINS",
        "RUSTUDIO_DETERMINISTIC",
        "RUSTUDIO_NO_DIALOG",
        "RUSTUDIO_LOCAL_DATASTORE",
        "RUSTUDIO_DATASTORE_MEMORY_ONLY",
    ] {
        c.env(k, "1");
    }
    c.env("RUSTUDIO_AGENT_TEST_PROFILE_V1", &profile)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .current_dir(d);
    if let Some(workspace) = inspect_root {
        // Never inherit the owner's workspace, edit enablement, account or
        // trust file. This is a fixed read-only command on a temporary copy.
        c.env("RUSTUDIO_AGENT_WORKSPACE", workspace)
            .stdout(Stdio::piped());
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        use std::os::unix::process::CommandExt;
        // Deny all socket creation and io_uring for this child and descendants. x86-64 ABI only.
        // The local Server/Client sessions are separate VM contexts in the same instance.
        let _ = exe;
        unsafe {
            c.pre_exec(|| {
                let st = |code, k| libc::sock_filter {
                    code,
                    jt: 0,
                    jf: 0,
                    k,
                };
                let jeq = |k| libc::sock_filter {
                    code: 0x15,
                    jt: 0,
                    jf: 1,
                    k,
                };
                let deny = 0x50000 | libc::EPERM as u32;
                let filter = [
                    st(0x20, 4),
                    libc::sock_filter {
                        code: 0x15,
                        jt: 1,
                        jf: 0,
                        k: 0xc000003e,
                    },
                    st(0x06, 0x80000000),
                    st(0x20, 0),
                    st(0x54, 0x3fffffff),
                    jeq(libc::SYS_socket as u32),
                    st(0x06, deny),
                    jeq(libc::SYS_socketpair as u32),
                    st(0x06, deny),
                    jeq(libc::SYS_io_uring_setup as u32),
                    st(0x06, deny),
                    st(0x06, 0x7fff0000),
                ];
                let p = libc::sock_fprog {
                    len: filter.len() as u16,
                    filter: filter.as_ptr() as *mut _,
                };
                if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) < 0
                    || libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &p) < 0
                {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    {
        windows_gate(exe)?;
    }
    #[cfg(not(any(windows, all(target_os = "linux", target_arch = "x86_64"))))]
    {
        return bad("no offline test boundary on this platform");
    }
    let mut child = c.spawn()?;
    // Drain only the inspection receipt, concurrently and with a hard read
    // limit, so a child cannot fill a pipe and deadlock the deadline loop.
    let receipt = if inspect_root.is_some() {
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return bad("native inspection: no receipt pipe");
        };
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let result = stdout
                .take(super::binary::MAX_RECEIPT_BYTES + 1)
                .read_to_end(&mut bytes)
                .map(|_| bytes);
            let _ = tx.send(result);
        });
        Some(rx)
    } else {
        None
    };
    let mut captured = None;
    let start = Instant::now();
    loop {
        if captured.is_none() {
            if let Some(rx) = &receipt {
                match rx.try_recv() {
                    Ok(Ok(bytes)) if bytes.len() as u64 <= super::binary::MAX_RECEIPT_BYTES => {
                        captured = Some(bytes);
                    }
                    Ok(Ok(_)) => {
                        let _ = child.kill();
                        let _ = child.wait();
                        return bad("native inspection: receipt size limit exceeded");
                    }
                    Ok(Err(_)) | Err(mpsc::TryRecvError::Disconnected) => {
                        let _ = child.kill();
                        let _ = child.wait();
                        return bad("native inspection: cannot read receipt");
                    }
                    Err(mpsc::TryRecvError::Empty) => (),
                }
            }
        }
        if let Some(s) = child.try_wait()? {
            if !s.success() {
                return bad("RuStudio process exited with error");
            }
            if let Some(rx) = receipt {
                // A successfully exited child should close stdout. Bound this
                // wait too instead of joining a pipe held by another process.
                let bytes = match captured {
                    Some(bytes) => bytes,
                    None => rx
                        .recv_timeout(Duration::from_secs(2))
                        .map_err(|_| "native inspection: receipt did not close")?
                        .map_err(|_| "native inspection: cannot read receipt")?,
                };
                if bytes.is_empty() || bytes.len() as u64 > super::binary::MAX_RECEIPT_BYTES {
                    return bad("native inspection: empty or oversized receipt");
                }
                return Ok(bytes);
            }
            return Ok(Vec::new());
        }
        if start.elapsed() > Duration::from_secs(seconds) {
            let _ = child.kill();
            let _ = child.wait();
            return bad("RuStudio test deadline expired");
        }
        std::thread::sleep(Duration::from_millis(50))
    }
}
#[cfg(windows)]
fn windows_gate(exe: &Path) -> RR<()> {
    use std::io::Read;
    let f = fs::File::open(exe)?;
    if f.metadata()?.len() > 512 * 1024 * 1024 {
        return bad("unexpected test binary size");
    };
    let mut reader = std::io::BufReader::new(f);
    let mut buf = vec![0u8; 1024 * 1024 + 64];
    let m = b"RUSTUDIO_AGENT_TEST_PROFILE_V1";
    let mut carry = 0;
    let mut found = false;
    loop {
        let n = reader.read(&mut buf[carry..])?;
        if n == 0 {
            break;
        }
        let end = n + carry;
        if buf[..end].windows(m.len()).any(|x| x == m) {
            found = true;
            break;
        }
        carry = m.len().min(end);
        buf.copy_within(end - carry..end, 0);
    }
    if !found {
        return bad("Windows test executable lacks the isolated KnownFolders option");
    }
    let sys = std::env::var_os("SystemRoot").ok_or("SystemRoot missing")?;
    let ps = Path::new(&sys).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let mut c = Command::new(ps);
    c.args([
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        include_str!("firewall.ps1"),
    ])
    .env_clear()
    .env("SystemRoot", &sys)
    .env("WINDIR", &sys)
    .env("RUSTUDIO_EXPECT_EXE", exe)
    .stdin(Stdio::null())
    .stderr(Stdio::null())
    .stdout(Stdio::null());
    let mut child = c.spawn()?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            if !status.success() {
                return bad("no effective outbound Windows Firewall block for the test copy");
            }
            return Ok(());
        }
        if start.elapsed() > Duration::from_secs(20) {
            let _ = child.kill();
            let _ = child.wait();
            return bad("cannot verify Windows Firewall");
        }
        std::thread::sleep(Duration::from_millis(50))
    }
}
