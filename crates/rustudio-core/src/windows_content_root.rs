//! Locate readable Studio content; never opens programs, registry data, browser profiles or sessions.
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[cfg(any(windows, test))]
fn is_reparse(attributes: u32) -> bool {
    attributes & 0x400 != 0
}
fn plain(path: &Path, dir: bool) -> Option<fs::Metadata> {
    let meta = fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() || (if dir { !meta.is_dir() } else { !meta.is_file() }) {
        return None;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if is_reparse(meta.file_attributes()) {
            return None;
        }
    }
    Some(meta)
}
pub(super) fn find(versions: &Path) -> Option<PathBuf> {
    // Check only predictable subpaths in the Roblox versions folder. Numeric game
    // asset IDs, browser cookies, saved login state and application data are not read.
    plain(versions.parent()?, true)?;
    plain(versions, true)?;
    let mut newest: Option<(SystemTime, PathBuf)> = None;
    for entry in fs::read_dir(versions).ok()?.flatten() {
        let name = entry.file_name();
        let Some(s) = name.to_str().and_then(|s| s.strip_prefix("version-")) else {
            continue;
        };
        if s.is_empty() || s.len() > 64 || !s.bytes().all(|c| c.is_ascii_alphanumeric()) {
            continue;
        }
        let p = entry.path();
        if plain(&p, true).is_none()
            || [
                "content",
                "ExtraContent",
                "ExtraContent/scripts",
                "ExtraContent/scripts/PlayerScripts",
            ]
            .iter()
            .any(|d| plain(&p.join(d), true).is_none())
        {
            continue;
        }
        let Some(exe) = plain(&p.join("RobloxStudioBeta.exe"), false) else {
            continue;
        };
        if exe.len() == 0 {
            continue;
        }
        let choice = (exe.modified().unwrap_or(SystemTime::UNIX_EPOCH), p);
        if newest.as_ref().is_none_or(|last| last < &choice) {
            newest = Some(choice)
        }
    }
    newest.map(|(_, p)| p)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reparse_point_bit_is_rejected_even_on_a_directory() {
        assert!(super::is_reparse(0x410));
        assert!(super::is_reparse(0x420));
        assert!(!super::is_reparse(0x10));
        assert!(!super::is_reparse(0x20));
    }
    #[test]
    fn ignores_players_incomplete_install_and_aliases() {
        let dir = std::env::temp_dir().join(format!(
            "ruxen-install-fixture-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        struct Clean(PathBuf);
        impl Drop for Clean {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _clean = Clean(dir.clone());
        let versions = dir.join("Versions");
        fs::create_dir(&versions).unwrap();
        let create = |name: &str, exe: &str, complete: bool| {
            let p = versions.join(name);
            fs::create_dir_all(p.join("content")).unwrap();
            fs::write(p.join(exe), b"fixture only, never executed").unwrap();
            if complete {
                fs::create_dir_all(p.join("ExtraContent/scripts/PlayerScripts")).unwrap();
            }
            p
        };
        create("version-player", "RobloxPlayerBeta.exe", true);
        create("version-incomplete", "RobloxStudioBeta.exe", false);
        create("different-app", "RobloxStudioBeta.exe", true);
        assert!(find(&versions).is_none());
        let good = create("version-A123", "RobloxStudioBeta.exe", true);
        #[cfg(unix)]
        std::os::unix::fs::symlink(&good, versions.join("version-zzzz")).unwrap();
        assert_eq!(find(&versions), Some(good.clone()));
        let newer = create("version-B234", "RobloxStudioBeta.exe", true);
        for (root, stamp) in [(&good, 11), (&newer, 12)] {
            fs::File::options()
                .write(true)
                .open(root.join("RobloxStudioBeta.exe"))
                .unwrap()
                .set_times(
                    fs::FileTimes::new().set_modified(
                        SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(stamp),
                    ),
                )
                .unwrap();
        }
        assert_eq!(find(&versions), Some(newer.clone()));
        fs::remove_file(newer.join("RobloxStudioBeta.exe")).unwrap();
        assert_eq!(find(&versions), Some(good.clone()));
        fs::remove_file(good.join("RobloxStudioBeta.exe")).unwrap();
        assert!(find(&versions).is_none());
    }
}
