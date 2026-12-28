//! This fork disables automatic and manual upstream binary replacement.

use rustudio_engine::theme;
use egui::{Align2, RichText};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// GitHub's latest release: never a draft or a pre-release, so a stable
/// build is only ever offered stable releases.
const FEED: &str = "https://api.github.com/repos/rustudio-org/rustudio/releases/latest";
/// Android early-release beta manifest hosted on web.rustudio.org.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const ANDROID_FEED: &str = "https://web.rustudio.org/android/latest.json";
const SNOOZE: Duration = Duration::from_secs(12 * 3600);

#[derive(Clone)]
pub struct Release {
    pub version: String,
    pub page: String,
    /// Optional monotonic Android `versionCode` for beta builds of the same version.
    version_code: u64,
    /// Optional short release notes shown in the notice.
    notes: Option<String>,
    /// This platform's download: (file name, URL).
    asset: Option<(String, String)>,
    /// Direct hex SHA-256 (used by Android manifest) or URL to a `SHA256SUMS` file.
    sha256: Option<String>,
    sums: Option<String>,
}

#[derive(Clone)]
enum Stage {
    Checking { manual: bool },
    Current,
    UpToDate(Instant),
    Available(Release),
    Downloading(Release),
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    NeedPermission(Release, PathBuf),
    Installed(Release, Option<PathBuf>),
    Failed(Release, String),
    CheckFailed(String),
}

pub struct Updater {
    stage: Arc<Mutex<Stage>>,
    hidden: bool,
    progress: Arc<Progress>,
}

/// Bytes of the download so far, and its size once the server says.
#[derive(Default)]
struct Progress {
    done: std::sync::atomic::AtomicU64,
    total: std::sync::atomic::AtomicU64,
}

impl Progress {
    fn fraction(&self) -> Option<f32> {
        use std::sync::atomic::Ordering::Relaxed;
        let t = self.total.load(Relaxed);
        (t > 0).then(|| (self.done.load(Relaxed) as f32 / t as f32).min(1.0))
    }
}

fn progress_text(p: &Progress) -> String {
    use std::sync::atomic::Ordering::Relaxed;
    let mb = |b: u64| b as f64 / 1_048_576.0;
    match (p.done.load(Relaxed), p.total.load(Relaxed)) {
        (d, 0) => format!("{:.1} MB", mb(d)),
        (d, t) => format!("{:.1} of {:.1} MB", mb(d), mb(t)),
    }
}

/// Where the newly installed executable is, once an update has been put in
/// place: a restart must start that one, not the renamed old file.
static INSTALLED_EXE: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn installed_exe() -> Option<PathBuf> {
    INSTALLED_EXE.lock().ok()?.clone()
}

/// Executable path to spawn when opening another window or restarting.
///
/// Prefers a newly installed update binary, and recovers from Linux's
/// `" (deleted)"` `/proc/self/exe` suffix when the running binary was
/// atomically replaced in place while this session stayed open.
pub fn launch_exe() -> std::io::Result<PathBuf> {
    resolve_launch_exe(
        installed_exe(),
        std::env::current_exe(),
        std::env::args_os().next().map(PathBuf::from),
    )
}

fn resolve_launch_exe(
    installed: Option<PathBuf>,
    current: std::io::Result<PathBuf>,
    argv0: Option<PathBuf>,
) -> std::io::Result<PathBuf> {
    if let Some(exe) = installed.filter(|p| p.is_file()) {
        return Ok(exe);
    }
    let exe = current?;
    if exe.is_file() {
        return Ok(exe);
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        if let Some(stripped) = exe.as_os_str().as_bytes().strip_suffix(b" (deleted)") {
            let candidate = PathBuf::from(std::ffi::OsStr::from_bytes(stripped));
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    if let Some(arg0) = argv0.filter(|p| p.is_file()) {
        return Ok(arg0);
    }
    Ok(exe)
}

pub enum Action {
    None,
    Restart,
}

impl Updater {
    pub fn start() -> Self {
        Updater { stage: Arc::new(Mutex::new(Stage::Current)), hidden:true, progress:Arc::default() }
    }

    /// Manually checks for an update right now, clearing any active snooze and
    /// displaying checking / up-to-date / error feedback.
    pub fn check_now(&mut self) {
        // Do not install an upstream build over this login fork.
    }

    /// The notice, if there is something to show. Call once per frame.
    pub fn show(&mut self, ctx: &egui::Context) -> Action {
        let _=ctx; Action::None
    }

    fn install(&self, r: Release) {
        *self.stage.lock().unwrap() = Stage::Downloading(r.clone());
        let s = self.stage.clone();
        let progress = self.progress.clone();
        std::thread::Builder::new()
            .name("update install".into())
            .spawn(move || {
                #[cfg(target_os = "android")]
                {
                    let next = match download_android_apk(&r, &progress) {
                        Ok(apk_path) => match rustudio_core::android_ffi::install_apk(&apk_path) {
                            Ok(()) => Stage::Installed(r, Some(apk_path)),
                            Err(e) if e == "PERMISSION_REQUIRED" => Stage::NeedPermission(r, apk_path),
                            Err(e) => Stage::Failed(r, e),
                        },
                        Err(e) => Stage::Failed(r, e),
                    };
                    *s.lock().unwrap() = next;
                }
                #[cfg(not(target_os = "android"))]
                {
                    let next = match install(&r, &progress) {
                        Ok(exe) => {
                            *INSTALLED_EXE.lock().unwrap() = Some(exe);
                            Stage::Installed(r, None)
                        }
                        Err(e) => Stage::Failed(r, e),
                    };
                    *s.lock().unwrap() = next;
                }
            })
            .ok();
    }

    fn retry_android_install(&self, r: Release, apk_path: PathBuf) {
        #[cfg(target_os = "android")]
        {
            let s = self.stage.clone();
            std::thread::Builder::new()
                .name("update apk install".into())
                .spawn(move || {
                    let next = match rustudio_core::android_ffi::install_apk(&apk_path) {
                        Ok(()) => Stage::Installed(r, Some(apk_path)),
                        Err(e) if e == "PERMISSION_REQUIRED" => Stage::NeedPermission(r, apk_path),
                        Err(e) => Stage::Failed(r, e),
                    };
                    *s.lock().unwrap() = next;
                })
                .ok();
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = (r, apk_path);
        }
    }
}

fn spawn_check(stage: Arc<Mutex<Stage>>, manual: bool) {
    std::thread::Builder::new()
        .name("update check".into())
        .spawn(move || {
            remove_leftovers();
            let next = match check() {
                Ok(Some(r)) => Stage::Available(r),
                Ok(None) => {
                    if manual {
                        Stage::UpToDate(Instant::now())
                    } else {
                        Stage::Current
                    }
                }
                Err(e) => {
                    log::warn!("update check: {e}");
                    if manual {
                        Stage::CheckFailed(e)
                    } else {
                        Stage::Current
                    }
                }
            };
            *stage.lock().unwrap() = next;
        })
        .ok();
}

fn agent() -> ureq::Agent {
    rustudio_account::http::agent_with_config(
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(600)))
            .user_agent(concat!("rustudio/", env!("CARGO_PKG_VERSION")))
            .build(),
    )
}

fn get(url: &str) -> Result<Vec<u8>, String> {
    let mut resp = agent().get(url).call().map_err(|e| format!("{url}: {e}"))?;
    resp.body_mut().with_config().limit(1 << 30).read_to_vec().map_err(|e| format!("{url}: {e}"))
}

/// `get`, counting bytes into `progress` as they arrive.
fn download(url: &str, progress: &Progress) -> Result<Vec<u8>, String> {
    use std::io::Read;
    use std::sync::atomic::Ordering::Relaxed;
    let mut resp = agent().get(url).call().map_err(|e| format!("{url}: {e}"))?;
    let total = resp.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse::<u64>().ok()).unwrap_or(0);
    progress.total.store(total, Relaxed);
    progress.done.store(0, Relaxed);
    let mut reader = resp.body_mut().with_config().limit(1 << 30).reader();
    let mut out = Vec::with_capacity(total as usize);
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("{url}: {e}"))?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
        progress.done.store(out.len() as u64, Relaxed);
    }
    Ok(out)
}

/// A release version that orders like semver for the tags rustudio uses:
/// `0.3.3-alpha.1 < 0.3.3-beta.1 < 0.3.3-rc.1 < 0.3.3`. A pre-release
/// sorts below its own release, so someone on an alpha is offered the
/// stable version once it is out. Build metadata (`+...`) is ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Version {
    core: [u64; 3],
    /// (stage, number): alpha 0, beta 1, rc 2, unknown tags 0; a stable
    /// release is (3, 0), above every pre-release of the same core.
    pre: (u8, u64),
}

fn version_of(tag: &str) -> Option<Version> {
    let tag = tag.trim().trim_start_matches('v');
    let tag = tag.split('+').next()?;
    let (core, pre) = match tag.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (tag, None),
    };
    let mut it = core.split('.').map(|p| p.parse::<u64>().ok());
    let core = [it.next()??, it.next()??, it.next()??];
    if it.next().is_some() {
        return None;
    }
    let pre = match pre {
        None => (3, 0),
        Some(pre) => {
            let pre = pre.to_ascii_lowercase();
            let name = pre.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
            let number = pre[name.len()..].trim_start_matches('.').split('.').next().and_then(|n| n.parse().ok()).unwrap_or(0);
            let stage = match name {
                "beta" => 1,
                "rc" => 2,
                _ => 0,
            };
            (stage, number)
        }
    };
    Some(Version { core, pre })
}

fn asset_suffix() -> Option<&'static str> {
    if cfg!(target_os = "macos") {
        Some("macos-universal.zip")
    } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some("windows-x64.zip")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("linux-x86_64.tar.gz")
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        Some("linux-aarch64.tar.gz")
    } else {
        None
    }
}

fn check() -> Result<Option<Release>, String> {
    #[cfg(target_os = "android")]
    {
        return check_android();
    }
    #[cfg(not(target_os = "android"))]
    {
        let url = std::env::var("RUSTUDIO_UPDATE_URL").unwrap_or_else(|_| FEED.into());
        let feed: serde_json::Value = serde_json::from_slice(&get(&url)?).map_err(|e| format!("{url}: {e}"))?;
        let tag = feed["tag_name"].as_str().ok_or("release without tag_name")?;
        let (Some(latest), Some(ours)) = (version_of(tag), version_of(env!("CARGO_PKG_VERSION"))) else {
            return Err(format!("can't compare versions {tag} and {}", env!("CARGO_PKG_VERSION")));
        };
        // A feed that does list a pre-release (RUSTUDIO_UPDATE_URL) offers it
        // only to someone already on a pre-release.
        let stable = ours.pre == (3, 0);
        if latest <= ours || (stable && feed["prerelease"].as_bool() == Some(true)) {
            return Ok(None);
        }
        let assets: Vec<(String, String)> = feed["assets"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| Some((x["name"].as_str()?.to_string(), x["browser_download_url"].as_str()?.to_string())))
                    .collect()
            })
            .unwrap_or_default();
        let asset = asset_suffix().and_then(|suf| assets.iter().find(|(n, _)| n.ends_with(suf)).cloned());
        let sums = assets.iter().find(|(n, _)| n == "SHA256SUMS").map(|(_, u)| u.clone());
        Ok(Some(Release {
            version: tag.trim_start_matches('v').to_string(),
            page: feed["html_url"].as_str().unwrap_or("https://github.com/rustudio-org/rustudio/releases").to_string(),
            version_code: 0,
            notes: None,
            asset,
            sha256: None,
            sums,
        }))
    }
}

#[cfg(target_os = "android")]
fn check_android() -> Result<Option<Release>, String> {
    let url = std::env::var("RUSTUDIO_UPDATE_URL").unwrap_or_else(|_| ANDROID_FEED.into());
    let feed: serde_json::Value = serde_json::from_slice(&get(&url)?).map_err(|e| format!("{url}: {e}"))?;
    let remote_ver_str = feed["version"].as_str().ok_or("manifest missing version")?;
    let remote_code = feed["version_code"].as_u64().unwrap_or(0);
    let local_ver_str = env!("CARGO_PKG_VERSION");
    let local_code = rustudio_core::android_ffi::app_version_code();
    let (Some(latest), Some(ours)) = (version_of(remote_ver_str), version_of(local_ver_str)) else {
        return Err(format!("can't compare versions {remote_ver_str} and {local_ver_str}"));
    };
    let newer = if latest != ours {
        latest > ours
    } else {
        remote_code > local_code
    };
    if !newer {
        return Ok(None);
    }
    let abi = rustudio_core::android_ffi::primary_abi();
    let apks = &feed["apks"];
    let entry = apks
        .get(&abi)
        .or_else(|| apks.get("universal"))
        .or_else(|| (abi == "arm64-v8a").then(|| apks.get("arm64-v8a")).flatten());
    let (asset, sha256) = match entry {
        Some(e) => {
            let name = e["name"].as_str().unwrap_or("rustudio-update.apk").to_string();
            let dl_url = e["url"].as_str().map(str::to_string);
            let sum = e["sha256"].as_str().map(|s| s.trim().to_ascii_lowercase());
            (dl_url.map(|u| (name, u)), sum)
        }
        None => (None, None),
    };
    Ok(Some(Release {
        version: remote_ver_str.trim_start_matches('v').to_string(),
        page: feed["page"].as_str().unwrap_or("").to_string(),
        version_code: remote_code,
        notes: feed["notes"].as_str().map(str::to_string),
        asset,
        sha256,
        sums: None,
    }))
}

#[cfg(target_os = "android")]
fn download_android_apk(r: &Release, progress: &Progress) -> Result<PathBuf, String> {
    let (name, url) = r.asset.clone().ok_or("no APK for this device architecture")?;
    let want = r
        .sha256
        .clone()
        .filter(|s| s.len() == 64)
        .ok_or("update manifest is missing a valid SHA-256 checksum")?;
    let data = download(&url, progress)?;
    let got: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
    if got != want {
        return Err(format!("{name}: checksum mismatch, nothing was installed"));
    }
    let dir = rustudio_core::paths::cache().join("updates");
    std::fs::create_dir_all(&dir).map_err(|e| format!("can't create update cache dir: {e}"))?;
    let safe_name = name.replace(['/', '\\'], "_");
    let path = dir.join(safe_name);
    std::fs::write(&path, &data).map_err(|e| format!("can't write APK to cache: {e}"))?;
    Ok(path)
}

/// Running out of a cargo `target/{debug,release}` folder: built from source.
fn source_build() -> bool {
    if cfg!(target_os = "android") {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    let parts: Vec<_> = exe.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
    parts.windows(2).any(|w| w[0] == "target" && (w[1] == "release" || w[1] == "debug"))
}

fn snooze_file() -> PathBuf {
    rustudio_core::paths::config().join("rustudio").join("update-dismissed")
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn snoozed() -> bool {
    std::fs::read_to_string(snooze_file())
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .is_some_and(|t| now() < t + SNOOZE.as_secs())
}

fn snooze() {
    let f = snooze_file();
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(f, now().to_string());
}

/// The folder whose contents an update replaces: the `.app` bundle on macOS,
/// else the executable's folder.
fn install_root() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().and_then(|e| e.canonicalize()).map_err(|e| format!("can't find rustudio's own file: {e}"))?;
    if cfg!(target_os = "macos") {
        exe.ancestors()
            .find(|p| p.extension().is_some_and(|x| x == "app"))
            .map(Path::to_path_buf)
            .ok_or_else(|| "rustudio isn't running from an .app bundle".into())
    } else {
        exe.parent().map(Path::to_path_buf).ok_or_else(|| "rustudio's folder is unknown".into())
    }
}

/// Old copies an earlier update renamed out of the way.
fn remove_leftovers() {
    #[cfg(target_os = "android")]
    {
        let dir = rustudio_core::paths::cache().join("updates");
        let _ = std::fs::remove_dir_all(dir);
        return;
    }
    #[cfg(not(target_os = "android"))]
    {
        let Ok(root) = install_root() else { return };
        if cfg!(target_os = "macos") {
            let _ = std::fs::remove_dir_all(root.with_extension("app.old"));
        } else if let Ok(dir) = std::fs::read_dir(&root) {
            for e in dir.flatten() {
                if e.file_name().to_string_lossy().ends_with(".update-old") {
                    let path = e.path();
                    if path.is_dir() {
                        let _ = std::fs::remove_dir_all(path);
                    } else {
                        let _ = std::fs::remove_file(path);
                    }
                }
            }
        }
    }
}

#[cfg(not(target_os = "android"))]
fn install(r: &Release, progress: &Progress) -> Result<PathBuf, String> {
    let (name, url) = r.asset.clone().ok_or("no download for this platform")?;
    let root = install_root()?;
    let data = download(&url, progress)?;
    let sums_url = r.sums.clone().ok_or("the release has no SHA256SUMS")?;
    let sums = String::from_utf8_lossy(&get(&sums_url)?).to_string();
    let want = sums
        .lines()
        .find_map(|l| {
            let mut it = l.split_whitespace();
            let (h, f) = (it.next()?, it.next()?);
            (f.trim_start_matches('*') == name).then(|| h.to_ascii_lowercase())
        })
        .ok_or_else(|| format!("{name} isn't in SHA256SUMS"))?;
    let got: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
    if got != want {
        return Err(format!("{name}: checksum mismatch, nothing was changed"));
    }
    // Unpack next to the install so the final renames stay on one disk.
    let stage = root.parent().ok_or("no folder above the install")?.join(format!(".rustudio-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&stage);
    std::fs::create_dir_all(&stage).map_err(|e| format!("can't write next to {}: {e}", root.display()))?;
    let result = unpack_and_swap(&data, &name, &stage, &root);
    let _ = std::fs::remove_dir_all(&stage);
    result
}

fn unpack_and_swap(data: &[u8], name: &str, stage: &Path, root: &Path) -> Result<PathBuf, String> {
    let archive = stage.join(name);
    std::fs::write(&archive, data).map_err(|e| e.to_string())?;
    let out = stage.join("out");
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let status = if cfg!(target_os = "macos") {
        std::process::Command::new("ditto").arg("-x").arg("-k").arg(&archive).arg(&out).status()
    } else {
        // Windows 10+ ships bsdtar as tar.exe, which reads zip too.
        std::process::Command::new("tar").arg("-xf").arg(&archive).arg("-C").arg(&out).status()
    };
    match status {
        Ok(s) if s.success() => {}
        Ok(s) => return Err(format!("unpacking {name} failed ({s})")),
        Err(e) => return Err(format!("can't run the unpacker: {e}")),
    }
    if cfg!(target_os = "macos") {
        let new_app = out.join("rustudio.app");
        if !new_app.is_dir() {
            return Err(format!("{name} has no rustudio.app"));
        }
        let old = root.with_extension("app.old");
        let _ = std::fs::remove_dir_all(&old);
        std::fs::rename(root, &old).map_err(|e| format!("can't move {}: {e}", root.display()))?;
        if let Err(e) = std::fs::rename(&new_app, root) {
            let _ = std::fs::rename(&old, root);
            return Err(format!("can't put the new app in place: {e}"));
        }
        return Ok(root.join("Contents/MacOS/rustudio"));
    }
    // Linux / Windows: one folder holding the executable and its data files.
    let folder = std::fs::read_dir(&out)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.is_dir())
        .ok_or_else(|| format!("{name} has no folder inside"))?;
    let exe_name = if cfg!(windows) { "rustudio.exe" } else { "rustudio" };
    if !folder.join(exe_name).is_file() {
        return Err(format!("{name} has no {exe_name}"));
    }
    for file in [exe_name, "api-dump.json"] {
        let src = folder.join(file);
        let dst = root.join(file);
        if !src.is_file() {
            continue;
        }
        let tmp = root.join(format!("{file}.update-new"));
        std::fs::copy(&src, &tmp).map_err(|e| format!("can't write {}: {e}", tmp.display()))?;
        if dst.exists() {
            // A running executable can be renamed (Windows too), not overwritten.
            std::fs::rename(&dst, root.join(format!("{file}.update-old"))).map_err(|e| format!("can't move {}: {e}", dst.display()))?;
        }
        std::fs::rename(&tmp, &dst).map_err(|e| format!("can't put {} in place: {e}", dst.display()))?;
    }
    let src_plugins = folder.join("plugins");
    if src_plugins.is_dir() {
        let dst = root.join("plugins");
        let tmp = root.join("plugins.update-new");
        let old = root.join("plugins.update-old");
        let _ = std::fs::remove_dir_all(&tmp);
        copy_dir_all(&src_plugins, &tmp)
            .map_err(|e| format!("can't copy plugins to {}: {e}", tmp.display()))?;
        let had_old = dst.exists();
        if had_old {
            let _ = std::fs::remove_dir_all(&old);
            std::fs::rename(&dst, &old)
                .map_err(|e| format!("can't move {}: {e}", dst.display()))?;
        }
        if let Err(e) = std::fs::rename(&tmp, &dst) {
            if had_old {
                let _ = std::fs::rename(&old, &dst);
            }
            return Err(format!("can't put {} in place: {e}", dst.display()));
        }
    }
    Ok(root.join(exe_name))
}

fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir_all(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare() {
        let core = |v: &str| version_of(v).map(|v| v.core);
        assert_eq!(core("v0.1.0"), Some([0, 1, 0]));
        assert_eq!(core("0.10.2"), Some([0, 10, 2]));
        assert_eq!(core("v1.2.3-rc1"), Some([1, 2, 3]));
        assert!(version_of("v0.2.0") > version_of("v0.1.9"));
        assert!(version_of("v0.10.0") > version_of("v0.9.0"));
        assert_eq!(version_of("latest"), None);
        assert_eq!(version_of("0.1"), None);
    }

    #[test]
    fn pre_releases_compare() {
        let v = |s: &str| version_of(s).unwrap();
        assert_eq!(v("0.3.3-alpha.1").core, [0, 3, 3]);
        // A pre-release sorts below its own release and above the last one.
        assert!(v("v0.3.3-alpha.1") < v("v0.3.3"));
        assert!(v("v0.3.3-alpha.1") > v("v0.3.2"));
        assert!(v("v0.3.3-alpha.1") < v("v0.3.3-alpha.2"));
        assert!(v("v0.3.3-alpha.2") < v("v0.3.3-beta.1"));
        assert!(v("v0.3.3-beta.1") < v("v0.3.3-rc.1"));
        assert!(v("v0.3.3-rc.1") < v("v0.3.3"));
        assert!(v("v0.3.3-alpha.10") > v("v0.3.3-alpha.9"));
        assert_eq!(v("v1.2.3-rc1"), v("v1.2.3-rc.1"));
        assert_eq!(v("0.3.3+build.5"), v("0.3.3"));
        // Someone on the alpha is offered the stable release (the feed's
        // releases/latest never lists pre-releases); a stable user is not
        // offered an older alpha.
        assert!(v("v0.3.3") > v("0.3.3-alpha.1"));
        assert!(v("v0.4.0") > v("0.3.3-alpha.1"));
        assert!(v("v0.3.2") <= v("0.3.2"));
        // This build's own version parses, whatever its suffix.
        assert!(version_of(env!("CARGO_PKG_VERSION")).is_some());
    }

    #[cfg(unix)]
    #[test]
    fn launch_exe_recovers_from_linux_deleted_suffix() {
        let dir = std::env::temp_dir().join(format!("rustudio-launch-exe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let replaced = dir.join("rustudio");
        std::fs::write(&replaced, b"new-bin").unwrap();
        let deleted = dir.join("rustudio (deleted)");

        let got = resolve_launch_exe(None, Ok(deleted), None).unwrap();
        assert_eq!(got, replaced);

        let updated = dir.join("rustudio-updated");
        std::fs::write(&updated, b"updated-bin").unwrap();
        let got_installed = resolve_launch_exe(Some(updated.clone()), Ok(replaced.clone()), None).unwrap();
        assert_eq!(got_installed, updated);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
