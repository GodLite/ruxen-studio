//! Optional official-API fetch of a given published place; never opens or executes it.
use super::{direct_agent, random, resource_id, ProjectGrant, E, UNIVERSES};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use url::Url;

const DELIVERY: &str = "https://apis.roblox.com/asset-delivery-api/v1/assetId";
const LIMIT: u64 = 64 * 1024 * 1024;
const INVALID: E = "Not a supported binary Roblox place. Use Studio's Download a Copy instead.";
const IO: E = "Cannot safely save a new file in the selected folder";
const STOP: E = "Snapshot cancelled or grant expired";

/// The cancellation lock serializes sign-out against the final no-overwrite commit only.
#[derive(Clone, Default)]
pub struct SnapshotTask(Arc<Mutex<bool>>);
impl SnapshotTask {
    pub fn cancel(&self) {
        if let Ok(mut c) = self.0.lock() {
            *c = true;
        }
    }
    fn check(&self, g: &ProjectGrant) -> Result<(), E> {
        if self.0.lock().map_err(|_| STOP).map(|c| *c)? || !g.active() {
            Err(STOP)
        } else {
            Ok(())
        }
    }
}
struct Cdn(Url);
impl Cdn {
    fn parse(s: &str) -> Result<Self, E> {
        const BAD: E = "Roblox returned an unrecognized content delivery address";
        if s.len() > 8192
            || s.chars().any(|c| c.is_control() || c.is_whitespace())
            || s.contains('\\')
        {
            return Err(BAD);
        }
        let u = Url::parse(s).map_err(|_| BAD)?;
        let host = u.host_str().ok_or(BAD)?;
        if u.scheme() != "https"
            || !u.username().is_empty()
            || u.password().is_some()
            || u.port_or_known_default() != Some(443)
            || u.fragment().is_some()
            || !(host == "rbxcdn.com"
                || host
                    .strip_suffix(".rbxcdn.com")
                    .is_some_and(|p| !p.is_empty()))
        {
            return Err(BAD);
        }
        Ok(Self(u))
    }
}
#[derive(Deserialize)]
struct Place {
    path: String,
}
#[derive(Deserialize)]
struct Delivery {
    location: String,
}
fn get_json<T: serde::de::DeserializeOwned>(
    agent: &ureq::Agent,
    uri: String,
    grant: &ProjectGrant,
    asset: bool,
) -> Result<T, E> {
    // Callers supply one of two fixed API routes, interpolating validated numeric IDs only.
    grant.require_active()?;
    let mut req = agent
        .get(uri)
        .header("Authorization", format!("Bearer {}", grant.token))
        .header("Accept", "application/json");
    if asset {
        req = req.header("AssetType", "Place");
    }
    let mut response = req.call().map_err(|_| "Cannot reach Roblox Open Cloud")?;
    match response.status().as_u16() {
        200 => (),
        401 => return Err(grant.rejected()),
        403 | 404 => {
            return Err("This grant cannot read this published place; use Studio's Download a Copy")
        }
        429 => return Err("Roblox rate limit; try again later"),
        _ => return Err("Roblox refused the request; redirects are not followed"),
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(65536)
        .read_to_vec()
        .map_err(|_| "Invalid response from Roblox")?;
    serde_json::from_slice(&bytes).map_err(|_| "Invalid response from Roblox")
}
trait Transport {
    fn config_access(&self, universe: &str) -> Result<(), E>;
    fn place(&self, universe: &str, place: &str) -> Result<Place, E>;
    fn delivery(&self, place: &str) -> Result<Delivery, E>;
    fn content(
        &self,
        url: &Cdn,
        save: &mut dyn FnMut(&mut dyn Read) -> Result<String, E>,
    ) -> Result<String, E>;
}
struct Official<'a> {
    grant: &'a ProjectGrant,
    api: ureq::Agent,
}
impl Transport for Official<'_> {
    fn config_access(&self, u: &str) -> Result<(), E> {
        self.grant.latest_config(u).map(|_| ())
    }
    fn place(&self, u: &str, p: &str) -> Result<Place, E> {
        get_json(
            &self.api,
            format!("{UNIVERSES}/{u}/places/{p}"),
            self.grant,
            false,
        )
    }
    fn delivery(&self, p: &str) -> Result<Delivery, E> {
        get_json(&self.api, format!("{DELIVERY}/{p}"), self.grant, true)
    }
    fn content(
        &self,
        url: &Cdn,
        save: &mut dyn FnMut(&mut dyn Read) -> Result<String, E>,
    ) -> Result<String, E> {
        // New independent client, no Authorization, cookie, referrer, proxy or redirects.
        // ureq's default gzip feature decodes the wire encoding. The decoded stream is bounded below.
        let mut r = unsigned_content(&direct_agent(), url.0.as_str())?;
        save(&mut r.body_mut().as_reader())
    }
}
fn unsigned_content(agent: &ureq::Agent, url: &str) -> Result<ureq::http::Response<ureq::Body>, E> {
    let r = agent
        .get(url)
        .header("Accept-Encoding", "gzip")
        .call()
        .map_err(|_| "Cannot reach Roblox content delivery")?;
    if r.status().as_u16() != 200 {
        return Err("Content unavailable; redirects are not followed");
    }
    if r.headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .is_some_and(|n| n > LIMIT)
    {
        return Err("Snapshot exceeds the 64 MiB limit");
    }
    Ok(r)
}
impl ProjectGrant {
    pub fn can_snapshot(&self) -> bool {
        self.snapshot && self.active()
    }
    pub fn save_snapshot(
        &self,
        u: &str,
        p: &str,
        dir: &Path,
        cancel: &SnapshotTask,
    ) -> Result<String, E> {
        if log::max_level() >= log::LevelFilter::Debug {
            return Err("Turn off debug/trace logging before using account access");
        }
        fetch(
            self,
            u,
            p,
            dir,
            cancel,
            &Official {
                grant: self,
                api: direct_agent(),
            },
        )
    }
}
#[cfg(windows)]
fn fixed_local_drive(drive: u8) -> bool {
    // Do not write to mapped network drives or device paths. GetDriveTypeW accepts a root.
    if !drive.is_ascii_alphabetic() {
        return false;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDriveTypeW(root: *const u16) -> u32;
    }
    let root = [drive as u16, b':' as u16, b'\\' as u16, 0];
    // SAFETY: root is NUL-terminated UTF-16 and valid for this synchronous system call.
    matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 6) // removable, fixed, RAM disk
}
fn local_folder(dir: &Path) -> Result<PathBuf, E> {
    if !dir.is_absolute()
        || dir.parent().is_none()
        || dir.components().any(|c| matches!(c, Component::ParentDir))
    {
        return Err(IO);
    }
    #[cfg(windows)]
    {
        use std::path::Prefix;
        let drive = match dir.components().next() {
            Some(Component::Prefix(p)) => match p.kind() {
                Prefix::Disk(d) | Prefix::VerbatimDisk(d) => d,
                _ => return Err(IO),
            },
            _ => return Err(IO),
        };
        if !fixed_local_drive(drive) {
            return Err(IO);
        }
    }
    for p in dir.ancestors() {
        // Windows also yields a bare drive prefix ancestor with no directory semantics.
        #[cfg(windows)]
        if p.parent().is_none() && !p.has_root() {
            continue;
        }
        let m = std::fs::symlink_metadata(p).map_err(|_| IO)?;
        if !m.is_dir() || m.file_type().is_symlink() {
            return Err(IO);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if m.file_attributes() & 0x400 != 0 {
                return Err(IO);
            }
        }
    }
    dir.canonicalize().map_err(|_| IO)
}
fn fetch(
    g: &ProjectGrant,
    u: &str,
    p: &str,
    dir: &Path,
    task: &SnapshotTask,
    t: &impl Transport,
) -> Result<String, E> {
    if !g.can_snapshot() {
        return Err("Sign in with explicit published-place snapshot permission");
    }
    if !resource_id(u) || !resource_id(p) {
        return Err("Enter valid numeric universe and place IDs");
    }
    task.check(g)?;
    let dir = local_folder(dir)?;
    // Public metadata by itself does not prove scoped access: fail closed on config denial.
    t.config_access(u)?;
    task.check(g)?;
    if t.place(u, p)?.path != format!("universes/{u}/places/{p}") {
        return Err("Place does not belong to the selected experience");
    }
    task.check(g)?;
    let url = Cdn::parse(&t.delivery(p)?.location)?;
    task.check(g)?;
    let name = format!("place-{p}-{}.rbxl", random()?);
    t.content(&url, &mut |bytes| store(g, &dir, &name, task, bytes, LIMIT))
}
fn store(
    g: &ProjectGrant,
    dir: &Path,
    name: &str,
    task: &SnapshotTask,
    bytes: &mut dyn Read,
    limit: u64,
) -> Result<String, E> {
    const READ: E = "Incomplete place download; no snapshot committed";
    let mut tmp = tempfile::Builder::new()
        .prefix(".ruxen-snapshot-")
        .tempfile_in(dir)
        .map_err(|_| IO)?;
    let mut size = 0u64;
    let mut sha = Sha256::new();
    let mut b = [0u8; 32768];
    loop {
        task.check(g)?;
        let n = bytes.read(&mut b).map_err(|_| READ)?;
        if n == 0 {
            break;
        }
        size += n as u64;
        if size > limit {
            return Err("Snapshot exceeds the 64 MiB limit");
        }
        tmp.write_all(&b[..n]).map_err(|_| IO)?;
        sha.update(&b[..n]);
    }
    tmp.seek(SeekFrom::Start(0)).map_err(|_| IO)?;
    validate(tmp.as_file_mut(), size)?;
    tmp.as_file_mut().sync_all().map_err(|_| IO)?;
    let stop = task.0.lock().map_err(|_| STOP)?;
    if *stop || !g.active() {
        return Err(STOP);
    }
    let dest = dir.join(name);
    tmp.persist_noclobber(&dest).map_err(|_| IO)?;
    Ok(format!(
        "Saved {} ({} bytes)\nSHA-256: {:x}",
        dest.display(),
        size,
        sha.finalize()
    ))
}
/// Checks the binary envelope, chunk boundaries and footer without allocating from file-declared sizes.
/// This is not a script or semantic safety audit, and the snapshot is never opened automatically.
fn validate(r: &mut (impl Read + Seek), len: u64) -> Result<(), E> {
    fn u32le(b: &[u8]) -> u32 {
        u32::from_le_bytes(b.try_into().expect("fixed-width field"))
    }
    let mut h = [0u8; 32];
    r.read_exact(&mut h).map_err(|_| INVALID)?;
    if &h[..16] != b"<roblox!\x89\xff\r\n\x1a\n\0\0" || h[24..] != [0; 8] {
        return Err(INVALID);
    }
    let classes = u32le(&h[16..20]);
    let instances = u32le(&h[20..24]);
    if classes == 0 || classes > 8192 || classes > instances || instances > 2_000_000 {
        return Err(INVALID);
    }
    let (mut pos, mut raw_total, mut n, mut inst, mut parents) =
        (32u64, 0u64, 0usize, 0u32, 0usize);
    while pos + 16 <= len && n < 131072 {
        let mut ch = [0u8; 16];
        r.read_exact(&mut ch).map_err(|_| INVALID)?;
        let comp = u32le(&ch[4..8]) as u64;
        let raw = u32le(&ch[8..12]) as u64;
        let stored = if comp == 0 { raw } else { comp };
        raw_total += raw;
        pos += 16 + stored;
        n += 1;
        if pos > len
            || raw > 128 * 1024 * 1024
            || raw_total > 256 * 1024 * 1024
            || ch[12..] != [0; 4]
        {
            return Err(INVALID);
        }
        match &ch[..4] {
            b"INST" => {
                if raw < 9 {
                    return Err(INVALID);
                }
                inst += 1
            }
            b"PRNT" => {
                if raw < 5 {
                    return Err(INVALID);
                }
                parents += 1
            }
            b"END\0" => {
                let mut end = [0u8; 9];
                if raw != 9 || comp != 0 || inst != classes || parents != 1 || pos != len {
                    return Err(INVALID);
                }
                r.read_exact(&mut end).map_err(|_| INVALID)?;
                return if &end == b"</roblox>" {
                    Ok(())
                } else {
                    Err(INVALID)
                };
            }
            _ => (),
        }
        r.seek(SeekFrom::Current(stored as i64))
            .map_err(|_| INVALID)?;
    }
    Err(INVALID)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        cell::RefCell,
        io::Cursor,
        time::{Duration, Instant},
    };
    fn grant() -> ProjectGrant {
        ProjectGrant::new(
            "synthetic-test-value".into(),
            Instant::now() + Duration::from_secs(30),
            true,
            "12345",
            true,
        )
    }
    fn fixture() -> Vec<u8> {
        fn chunk(out: &mut Vec<u8>, name: &[u8; 4], body: &[u8]) {
            out.extend(name);
            out.extend([0; 4]);
            out.extend((body.len() as u32).to_le_bytes());
            out.extend([0; 4]);
            out.extend(body);
        }
        let mut b = b"<roblox!\x89\xff\r\n\x1a\n\0\0".to_vec();
        b.extend(1u32.to_le_bytes());
        b.extend(1u32.to_le_bytes());
        b.extend([0; 8]);
        // One Workspace service, index/referent 0; one parent (-1 = DataModel root).
        let mut inst = 0u32.to_le_bytes().to_vec();
        inst.extend(9u32.to_le_bytes());
        inst.extend(b"Workspace");
        inst.push(1);
        inst.extend(1u32.to_le_bytes());
        inst.extend([0; 4]);
        inst.push(1);
        chunk(&mut b, b"INST", &inst);
        let mut prnt = vec![0];
        prnt.extend(1u32.to_le_bytes());
        prnt.extend([0; 4]);
        prnt.extend([0, 0, 0, 1]);
        chunk(&mut b, b"PRNT", &prnt);
        chunk(&mut b, b"END\0", b"</roblox>");
        b
    }
    struct Mock {
        config: bool,
        path: String,
        location: String,
        data: Vec<u8>,
        calls: RefCell<Vec<&'static str>>,
    }
    impl Default for Mock {
        fn default() -> Self {
            Self {
                config: true,
                path: "universes/12/places/34".into(),
                location: "https://cdn.rbxcdn.com/fixture?signed=mock".into(),
                data: fixture(),
                calls: Default::default(),
            }
        }
    }
    impl Transport for Mock {
        fn config_access(&self, u: &str) -> Result<(), E> {
            assert_eq!(u, "12");
            self.calls.borrow_mut().push("scoped");
            if self.config {
                Ok(())
            } else {
                Err("denied")
            }
        }
        fn place(&self, u: &str, p: &str) -> Result<Place, E> {
            assert_eq!((u, p), ("12", "34"));
            self.calls.borrow_mut().push("place");
            Ok(Place {
                path: self.path.clone(),
            })
        }
        fn delivery(&self, p: &str) -> Result<Delivery, E> {
            assert_eq!(p, "34");
            self.calls.borrow_mut().push("delivery");
            Ok(Delivery {
                location: self.location.clone(),
            })
        }
        fn content(
            &self,
            url: &Cdn,
            save: &mut dyn FnMut(&mut dyn Read) -> Result<String, E>,
        ) -> Result<String, E> {
            assert_eq!(url.0.host_str(), Some("cdn.rbxcdn.com"));
            self.calls.borrow_mut().push("cdn");
            save(&mut self.data.as_slice())
        }
    }
    #[test]
    fn snapshot_401_invalidates_grant_and_refuses_further_calls() {
        let g = grant();
        let (origin, wire) = super::super::wire_tests::server(vec![(401, "{}".into())]);
        let result: Result<Place, E> =
            get_json(&direct_agent(), format!("{origin}/places/34"), &g, false);
        assert_eq!(result.err(), Some(super::super::CLOUD_REAUTHORIZE));
        assert_eq!(g.state(), super::super::GrantState::Rejected);
        assert!(!g.can_snapshot());
        let result: Result<Delivery, E> =
            get_json(&direct_agent(), format!("{origin}/delivery/34"), &g, true);
        assert_eq!(result.err(), Some(super::super::CLOUD_REAUTHORIZE));
        assert_eq!(wire.join().unwrap().len(), 1);
    }
    #[test]
    fn real_http_headers_separate_api_from_cdn_and_refuse_redirects() {
        let g = grant();
        let agent = direct_agent();
        let (t, h) = super::super::wire_tests::server(vec![
            (200, r#"{"path":"universes/12/places/34"}"#.into()),
            (
                200,
                r#"{"location":"https://t4.rbxcdn.com/fixture"}"#.into(),
            ),
            (200, "bytes".into()),
            (302, "".into()),
        ]);
        let _: Place = get_json(
            &agent,
            format!("{t}/cloud/v2/universes/12/places/34"),
            &g,
            false,
        )
        .unwrap();
        let _: Delivery = get_json(
            &agent,
            format!("{t}/asset-delivery-api/v1/assetId/34"),
            &g,
            true,
        )
        .unwrap();
        let mut r = unsigned_content(&agent, &format!("{t}/signed-fixture")).unwrap();
        assert_eq!(r.body_mut().read_to_string().unwrap(), "bytes");
        assert!(unsigned_content(&agent, &format!("{t}/redirect-fixture")).is_err());
        let requests = h.join().unwrap();
        assert!(requests[0].starts_with("GET /cloud/v2/universes/12/places/34 "));
        assert!(requests[1].starts_with("GET /asset-delivery-api/v1/assetId/34 "));
        for req in &requests[..2] {
            assert!(req
                .to_ascii_lowercase()
                .contains("authorization: bearer synthetic-test-value"));
        }
        assert!(requests[1]
            .to_ascii_lowercase()
            .contains("assettype: place"));
        for req in &requests[2..] {
            let low = req.to_ascii_lowercase();
            assert!(low.contains("accept-encoding: gzip"));
            assert!(
                !low.contains("authorization:")
                    && !low.contains("cookie:")
                    && !low.contains("referer:")
                    && !low.contains("synthetic-test-value")
            );
        }
    }
    #[test]
    fn published_snapshot_preserves_exact_bytes_and_returns_digest_not_signed_link() {
        let d = tempfile::tempdir().unwrap();
        let m = Mock::default();
        let receipt = fetch(&grant(), "12", "34", d.path(), &Default::default(), &m).unwrap();
        assert_eq!(&*m.calls.borrow(), &["scoped", "place", "delivery", "cdn"]);
        let items: Vec<_> = d.path().read_dir().unwrap().collect();
        assert_eq!(items.len(), 1);
        let dest = items[0].as_ref().unwrap().path();
        assert_eq!(dest.extension().unwrap(), "rbxl");
        assert_eq!(std::fs::read(dest).unwrap(), m.data);
        assert!(receipt.contains(&format!("{:x}", Sha256::digest(&m.data))));
        assert!(
            !receipt.contains("signed")
                && !receipt.contains("rbxcdn")
                && !receipt.contains("synthetic-test-value")
        );
    }
    #[test]
    fn missing_grant_denial_wrong_place_and_unsafe_delivery_stop_at_correct_boundary() {
        let d = tempfile::tempdir().unwrap();
        for (case, calls) in [(0, 0usize), (1, 1), (2, 2), (3, 3), (4, 0), (5, 0)] {
            let mut g = grant();
            let mut m = Mock::default();
            let task = SnapshotTask::default();
            match case {
                0 => g.snapshot = false,
                1 => m.config = false,
                2 => m.path = "universes/99/places/34".into(),
                3 => m.location = "https://evil.invalid/?private=example".into(),
                4 => task.cancel(),
                5 => g.expires = Instant::now(),
                _ => unreachable!(),
            };
            assert!(fetch(&g, "12", "34", d.path(), &task, &m).is_err());
            assert_eq!(m.calls.borrow().len(), calls);
            assert_eq!(d.path().read_dir().unwrap().count(), 0);
        }
    }
    #[test]
    fn cdn_is_exact_https_domain_without_credentials_or_redirect_targets() {
        for u in [
            "http://cdn.rbxcdn.com/a",
            "https://rbxcdn.com.evil.example/a",
            "https://fakerbxcdn.com/a",
            "https://127.0.0.1/x",
            "https://cdn.rbxcdn.com:444/x",
            "https://name@cdn.rbxcdn.com/a",
            "https://a:pw@cdn.rbxcdn.com/a",
            "https://cdn.rbxcdn.com/a#x",
            "https://cdn.rbxcdn.com\\@evil.invalid",
            "file:///tmp/no",
            "https://cdn.rbxcdn.com./a",
            "https://cdn.rbxcdn.com/\nx",
        ] {
            assert!(Cdn::parse(u).is_err(), "{u}");
        }
        assert!(Cdn::parse("https://t4.rbxcdn.com/place?signed=mock&part=1").is_ok());
    }
    #[test]
    fn rejects_truncated_html_chunk_bombs_wrong_footer_and_no_parent() {
        let good = fixture();
        let accepts = |b: &[u8]| validate(&mut Cursor::new(b), b.len() as u64).is_ok();
        assert!(accepts(&good));
        for n in 0..good.len() {
            assert!(!accepts(&good[..n]));
        }
        assert!(!accepts(b"<html>not a place</html>"));
        assert!(!accepts(b"<roblox version=\"4\"></roblox>"));
        for at in [0, 14, 24, good.len() - 1] {
            let mut b = good.clone();
            b[at] ^= 0xff;
            assert!(!accepts(&b));
        }
        let mut bomb = good.clone();
        bomb[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(!accepts(&bomb));
        let mut extra = good.clone();
        extra.push(0);
        assert!(!accepts(&extra));
        let mut no = good.clone();
        let i = no.windows(4).position(|w| w == b"PRNT").unwrap();
        no[i] = b'X';
        assert!(!accepts(&no));
    }
    #[test]
    fn limit_failure_mid_read_cancel_and_existing_file_leave_no_partial() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("existing.rbxl");
        std::fs::write(&p, b"older").unwrap();
        let g = grant();
        let task = SnapshotTask::default();
        assert!(store(
            &g,
            d.path(),
            "existing.rbxl",
            &task,
            &mut fixture().as_slice(),
            LIMIT
        )
        .is_err());
        assert_eq!(std::fs::read(p).unwrap(), b"older");
        assert!(store(
            &g,
            d.path(),
            "too-big.rbxl",
            &task,
            &mut fixture().as_slice(),
            8
        )
        .is_err());
        assert!(store(
            &g,
            d.path(),
            "bad.rbxl",
            &task,
            &mut b"<html>error".as_slice(),
            LIMIT
        )
        .is_err());
        struct CancelOnRead(SnapshotTask);
        impl Read for CancelOnRead {
            fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
                self.0.cancel();
                b[0] = 1;
                Ok(1)
            }
        }
        assert!(store(
            &g,
            d.path(),
            "cancel.rbxl",
            &task,
            &mut CancelOnRead(task.clone()),
            LIMIT
        )
        .is_err());
        assert_eq!(d.path().read_dir().unwrap().count(), 1);
    }
    #[cfg(unix)]
    #[test]
    fn rejects_symlink_folder_and_root() {
        let d = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(d.path(), d.path().join("link")).unwrap();
        assert!(local_folder(&d.path().join("link")).is_err());
        assert!(local_folder(Path::new("/")).is_err());
        assert!(local_folder(Path::new("../backup")).is_err());
    }
}
