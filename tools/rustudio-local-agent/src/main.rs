//! RuStudio Local Agent: native Rust frontend for native Rust serialization and Play.
//! Only private projects + known engine executables; no HTTP, shell, plugins or cloud.
mod binary;
mod gate;
mod scan;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
type RR<T> = Result<T, Box<dyn std::error::Error>>;
fn bad<T>(s: &str) -> RR<T> {
    Err(s.to_string().into())
}
fn sha(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
const M: u64 = 1 << 20;
fn check(p: &Path, dir: bool) -> RR<fs::Metadata> {
    let st = fs::symlink_metadata(p)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if st.file_attributes() & 0x400 != 0 {
            return bad("reparse points not permitted");
        }
    }
    if st.file_type().is_symlink() || if dir { !st.is_dir() } else { !st.is_file() } {
        return bad("expected ordinary project entry");
    }
    Ok(st)
}
fn bounded(path: &Path, cap: u64) -> RR<Vec<u8>> {
    let s = check(path, false)?;
    if s.len() == 0 || s.len() > cap {
        return bad("empty or oversized input");
    };
    let mut b = Vec::new();
    fs::File::open(path)?.take(cap + 1).read_to_end(&mut b)?;
    if b.len() as u64 != s.len() {
        return bad("input changed during read");
    }
    Ok(b)
}
/// Report the stage and byte budget rather than conflating an input place
/// with a generated XML or binary intermediate. Keep the existing read guard.
fn bounded_named(path: &Path, cap: u64, stage: &str) -> RR<Vec<u8>> {
    let len = check(path, false)
        .map_err(|e| format!("{stage}: {e}"))?
        .len();
    if len == 0 {
        return bad(&format!("{stage} is empty"));
    }
    if len > cap {
        return bad(&format!("{stage} exceeds {cap}-byte limit ({len} bytes)"));
    }
    bounded(path, cap).map_err(|e| format!("{stage}: {e}").into())
}

fn dir(root: &Path, sub: &str) -> RR<PathBuf> {
    let d = root.join(sub);
    check(&d, true)?;
    let d = d.canonicalize()?;
    if d.parent() != Some(root) {
        return bad("outside project");
    }
    Ok(d)
}
fn ext(n: &str) -> String {
    Path::new(n)
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}
fn valid(n: &str, exts: &[&str]) -> RR<()> {
    if n.is_empty()
        || n.len() > 96
        || !n.chars().next().unwrap().is_alphanumeric()
        || n.ends_with(['.', ' '])
        || !n
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '))
        || !exts.contains(&ext(n).as_str())
    {
        return bad("bad local file name/extension");
    }
    let d = n.split('.').next().unwrap().to_uppercase();
    if matches!(d.as_str(), "CON" | "PRN" | "NUL" | "AUX")
        || ["COM", "LPT"].iter().any(|p| {
            d.strip_prefix(*p)
                .is_some_and(|s| s.len() == 1 && s.as_bytes()[0].is_ascii_digit())
        })
    {
        return bad("system device names are forbidden");
    }
    Ok(())
}
fn nonce() -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    format!(
        "{}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        N.fetch_add(1, Ordering::Relaxed)
    )
}
struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn temp() -> RR<Temp> {
    let p = std::env::temp_dir().join(format!("rustudio-rust-local-{}", nonce()));
    let mut b = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.create(&p)?;
    Ok(Temp(p))
}
fn no_clobber(p: &Path, dest: &Path, bytes: &[u8]) -> RR<()> {
    if fs::symlink_metadata(dest).is_ok() {
        return bad("output exists; never overwritten");
    }
    let t = p.join(format!(".agent-{}.pending", nonce()));
    let mut f = OpenOptions::new().create_new(true).write(true).open(&t)?;
    let r = (|| -> RR<()> {
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::hard_link(&t, dest)?;
        Ok(())
    })();
    let _ = fs::remove_file(t);
    r
}
struct Settings {
    root: PathBuf,
    exe: PathBuf,
}

enum NativeRead<'a> {
    Inspect,
    Find(&'a str),
    Source(&'a str, usize, usize),
}

impl Settings {
    fn load() -> RR<Self> {
        let r = PathBuf::from(
            std::env::var_os("RUSTUDIO_AGENT_WORKSPACE").ok_or("missing configured project")?,
        );
        if !r.is_absolute() {
            return bad("absolute project required");
        }
        check(&r, true)?;
        let root = r.canonicalize()?;
        if root.parent().is_none() {
            return bad("refusing whole drive");
        }
        let exe = PathBuf::from(
            std::env::var_os("RUSTUDIO_AGENT_TEST_BINARY")
                .ok_or("missing configured test executable")?,
        );
        if !exe.is_absolute() {
            return bad("absolute executable required");
        }
        check(&exe, false)?;
        Ok(Self {
            root,
            exe: exe.canonicalize()?,
        })
    }
    fn native_build(
        &self,
        t: &Path,
        base: &[u8],
        base_ext: &str,
        format: &str,
        model: Option<(&[u8], &str)>,
        overlay: Option<Value>,
    ) -> RR<Vec<u8>> {
        let d = t.join(nonce());
        fs::create_dir(&d)?;
        let proj = d.join("project");
        fs::create_dir(&proj)?;
        fs::write(proj.join(format!("base.{base_ext}")), base)?;
        let mut tree = overlay
            .unwrap_or_else(|| json!({"$className":"DataModel","$ignoreUnknownInstances":true}));
        if let Some((b, n)) = model {
            fs::write(proj.join("asset.rbxmx"), b)?;
            let mut w = json!({"$className":"Workspace","$ignoreUnknownInstances":true});
            w[n] = json!({"$path":"asset.rbxmx"});
            tree["Workspace"] = w
        }
        let cfg = proj.join("local.project.json");
        fs::write(
            &cfg,
            serde_json::to_vec(&json!({"name":"base","tree":tree}))?,
        )?;
        let output = d.join(format!("built.{format}"));
        let mut cmd = Command::new(&self.exe);
        cmd.arg("--build").arg(&output).arg(cfg);
        gate::run(cmd, &d, &self.exe, 90)?;
        let stage = if format == "rbxlx" {
            "native XML conversion output"
        } else {
            "native binary build output"
        };
        bounded_named(&output, 64 * M, stage)
    }

    /// Only these fixed read operations use the existing isolated native DOM
    /// path. There is deliberately no native write or Play dispatch here.
    fn native_read_receipt(
        &self,
        t: &Path,
        bytes: &[u8],
        op: NativeRead<'_>,
    ) -> RR<(binary::Envelope, Vec<u8>)> {
        let header = binary::validate(bytes)?;
        let d = t.join(nonce());
        let workspace = d.join("workspace");
        let p = workspace.join("places");
        fs::create_dir(&d)?;
        fs::create_dir(&workspace)?;
        fs::create_dir(&p)?;
        fs::write(p.join("input.rbxl"), bytes)?;
        let mut cmd = Command::new(&self.exe);
        cmd.arg("agent-local");
        match op {
            NativeRead::Inspect => {
                cmd.args(["inspect", "input.rbxl"]);
            }
            NativeRead::Find(path) => {
                cmd.args(["find", "input.rbxl", path]);
            }
            NativeRead::Source(path, start, limit) => {
                cmd.args([
                    "get-source",
                    "input.rbxl",
                    path,
                    &start.to_string(),
                    &limit.to_string(),
                ]);
            }
        }
        let receipt = gate::run_native_read(cmd, &d, &self.exe, &workspace, 90)
            .map_err(|e| format!("native read-only operation failed: {e}"))?;
        Ok((header, receipt))
    }

    /// Inventory a binary place directly in the native editor's read-only
    /// command. Do not materialize an expanded XML document or run Lua.
    fn native_inspect(&self, t: &Path, name: &str, bytes: &[u8]) -> RR<Value> {
        let (header, receipt) = self.native_read_receipt(t, bytes, NativeRead::Inspect)?;
        let verified = binary::verify_receipt(&receipt, bytes)?;
        Ok(json!({
            "place":name,
            "sha256":sha(bytes),
            "classes":verified.classes,
            "inspection_mode":"native_binary_dom",
            "header_instances":header.instances,
            "header_classes":header.classes,
            "counted_instances":verified.counted_instances,
            "input_bytes":bytes.len(),
            "declared_unpacked_bytes":header.raw_bytes,
            "chunk_count":header.chunks,
        }))
    }

    fn native_find(&self, t: &Path, bytes: &[u8], path: &str) -> RR<Value> {
        let parts = binary::read_path(path)?;
        let (_, receipt) = self.native_read_receipt(t, bytes, NativeRead::Find(path))?;
        let mut result = binary::verify_find(&receipt, bytes, &parts)?;
        result["place_sha256"] = json!(sha(bytes));
        result["inspection_mode"] = json!("native_binary_dom");
        Ok(result)
    }

    fn native_get_source(
        &self,
        t: &Path,
        bytes: &[u8],
        path: &str,
        start: usize,
        limit: usize,
    ) -> RR<Value> {
        let parts = binary::read_path(path)?;
        if start == 0 || !(1..=200).contains(&limit) {
            return bad("line starts at 1; limit 1..200");
        }
        let (_, receipt) =
            self.native_read_receipt(t, bytes, NativeRead::Source(path, start, limit))?;
        let mut result = binary::verify_source(&receipt, bytes, &parts, start, limit)?;
        result["place_sha256"] = json!(sha(bytes));
        result["inspection_mode"] = json!("native_binary_dom");
        Ok(result)
    }

    fn play(
        &self,
        t: &Path,
        bytes: &[u8],
        format: &str,
        clients: u8,
        seconds: u8,
        marker: &str,
    ) -> RR<Value> {
        if !(1..=8).contains(&clients)
            || !(1..=90).contains(&seconds)
            || marker.is_empty()
            || marker.len() > 100
            || !marker
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
        {
            return bad("invalid test parameters");
        }
        let d = t.join(nonce());
        fs::create_dir(&d)?;
        let file = d.join(format!("tested.{format}"));
        fs::write(&file, bytes)?;
        let result = d.join("result.json");
        let mut cmd = Command::new(&self.exe);
        cmd.arg(file)
            .args([
                "--no-render",
                "--no-ui",
                "--play-multi",
                &clients.to_string(),
                "--play",
                "--clients",
                &clients.to_string(),
                "--seconds",
                &seconds.to_string(),
                "--from-play",
                "--fixed-dt",
                "60hz",
                "--no-addons",
                "--no-plugins",
                "--result",
            ])
            .arg(&result);
        gate::run(cmd, &d, &self.exe, 90_u64.max(u64::from(seconds) * 4))?;
        let v: Value = serde_json::from_slice(&bounded(&result, 8 * M)?)?;
        let lines = v["output"]
            .as_array()
            .ok_or("no output receipt")?
            .iter()
            .filter_map(|x| x["text"].as_str())
            .collect::<Vec<_>>();
        let started = lines
            .iter()
            .any(|l| l.contains(&format!("1 server and {clients} client")));
        let stopped = lines
            .iter()
            .any(|l| l.contains("Stopped after") && l.contains("DataModel"));
        if !started
            || !stopped
            || v["ended"] != "EndTest"
            || v["end_test_value"] != marker
            || v["errors"] != 0
            || v["exit_code"] != 0
            || v["toolbox"]["signed_in"] != false
        {
            return bad("test did not prove expected EndTest, clean stop and signed-out state; no result committed");
        }
        let witness = lines
            .iter()
            .filter(|l| {
                l.starts_with('[')
                    && (l.contains("] LOCAL_WITNESS_CLIENT ")
                        || l.contains("] LOCAL_WITNESS_SERVER "))
            })
            .take(24)
            .map(|s| {
                s.split("  —  ")
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(180)
                    .collect::<String>()
            })
            .collect::<Vec<_>>();
        Ok(
            json!({"clients":clients,"pass":true,"sha256":sha(bytes),"ended":"EndTest","value":marker,"stopped":stopped,"started":started,"errors":0,"warnings":v["warnings"],"signed_in":false,"witness":witness}),
        )
    }
    fn trusted(&self, name: &str, b: &[u8]) -> RR<()> {
        let pol: Value =
            serde_json::from_slice(&bounded(&self.root.join("test-trust.json"), 65536)?)?;
        if pol.get(name).and_then(|v| v.as_str()) != Some(sha(b).as_str()) {
            return bad("unapproved base revision");
        }
        Ok(())
    }
}
fn main_inner(args: &[String]) -> RR<Value> {
    if args.is_empty() {
        return bad("usage: inspect PLACE | find PLACE PATH | play PLACE CLIENTS SECONDS MARKER | qualify PLACE PASSIVE.rbxmx NEW_PLACE CLIENTS SECONDS MARKER");
    }
    let cfg = Settings::load()?;
    let places = dir(&cfg.root, "places")?;
    let t = temp()?;
    let Some(name) = args.get(1) else {
        return bad("missing place");
    };
    valid(name, &["rbxl", "rbxlx"])?;
    let b = bounded_named(&places.join(name), 32 * M, "input place")?;
    let bx = ext(name);
    let op = args[0].as_str();
    if op == "play" && args.len() == 5 {
        cfg.trusted(name, &b)?;
        return cfg.play(&t.0, &b, &bx, args[2].parse()?, args[3].parse()?, &args[4]);
    }
    if !matches!(
        (op, args.len()),
        ("qualify", 7) | ("inspect", 2) | ("find", 3) | ("get-source", 5) | ("set-source", 6)
    ) {
        return bad("bad operation or argument count");
    }
    if bx == "rbxl" {
        match op {
            "inspect" => return cfg.native_inspect(&t.0, name, &b),
            "find" => return cfg.native_find(&t.0, &b, &args[2]),
            "get-source" => {
                return cfg.native_get_source(
                    &t.0,
                    &b,
                    &args[2],
                    args[3].parse()?,
                    args[4].parse()?,
                )
            }
            _ => (),
        }
    }
    let xml = if bx == "rbxlx" && !matches!(op, "qualify" | "set-source") {
        b.clone()
    } else {
        cfg.native_build(&t.0, &b, &bx, "rbxlx", None, None)?
    };
    let prev = scan::parse(&xml, false)?;
    if op == "inspect" {
        let mut counts = std::collections::BTreeMap::new();
        for i in &prev.objects {
            *counts.entry(&i.class).or_insert(0_u32) += 1
        }
        return Ok(json!({"place":name,"sha256":sha(&b),"classes":counts}));
    }
    if op == "find" {
        let parts = args[2].split('/').map(str::to_string).collect::<Vec<_>>();
        let hits = (0..prev.objects.len())
            .filter(|&i| prev.path(i) == parts)
            .collect::<Vec<_>>();
        if hits.len() != 1 {
            return bad("missing or ambiguous path");
        }
        let target = hits[0];
        return Ok(
            json!({"path":parts,"class":prev.objects[target].class,"children":prev.objects.iter().filter(|x|x.parent==Some(target)).take(250).map(|x|json!({"name":x.name,"class":x.class})).collect::<Vec<_>>()}),
        );
    }
    if matches!(op, "get-source" | "set-source") {
        let parts = args[2].split('/').map(str::to_string).collect::<Vec<_>>();
        if parts.is_empty()
            || parts.len() > 64
            || parts
                .iter()
                .any(|q| q.is_empty() || q.starts_with('$') || q == "." || q == "..")
        {
            return bad("invalid script path");
        }
        let mut ancestors = Vec::new();
        for depth in 1..=parts.len() {
            let prefix = &parts[..depth];
            let ids = (0..prev.objects.len())
                .filter(|&i| prev.path(i).as_slice() == prefix)
                .take(2)
                .collect::<Vec<_>>();
            if ids.len() != 1 {
                return bad("missing or ambiguous path");
            }
            ancestors.push(ids[0]);
        }
        let id = *ancestors.last().unwrap();
        let target = &prev.objects[id];
        if !matches!(
            target.class.as_str(),
            "Script" | "LocalScript" | "ModuleScript"
        ) {
            return bad("not a supported script");
        }
        let old = target.body.as_deref().ok_or("source is unavailable")?;
        let fingerprint = sha(old.as_bytes());
        if op == "get-source" {
            let begin: usize = args[3].parse()?;
            let limit: usize = args[4].parse()?;
            if begin == 0 || !(1..=200).contains(&limit) {
                return bad("line starts at 1; limit 1..200");
            }
            let selected = old.lines().skip(begin - 1).take(limit).collect::<Vec<_>>();
            if selected.iter().map(|s| s.len()).sum::<usize>() > 32768 {
                return bad("reduce requested line count");
            }
            return Ok(
                json!({"path":parts,"sha256":fingerprint,"bytes":old.len(),"start":begin,"lines":selected,"total_lines":old.lines().count()}),
            );
        }
        if std::env::var("RUSTUDIO_AGENT_EDIT_SCRIPTS").as_deref() != Ok("1") {
            return bad("workspace did not enable script edits");
        }
        if fingerprint != args[3] {
            return bad("stale source fingerprint");
        }
        valid(&args[4], &["lua", "luau"])?;
        let source = String::from_utf8(bounded(&dir(&cfg.root, "scripts")?.join(&args[4]), M)?)?;
        let output = &args[5];
        valid(output, &["rbxl", "rbxlx"])?;
        let dest = places.join(output);
        if fs::symlink_metadata(&dest).is_ok() {
            return bad("output exists; not overwritten");
        }
        let mut overlay = json!({"$className":"DataModel","$ignoreUnknownInstances":true});
        let mut at = &mut overlay;
        for &i in &ancestors {
            let o = &prev.objects[i];
            at[&o.name] = json!({"$className":o.class,"$ignoreUnknownInstances":true});
            at = &mut at[&o.name];
        }
        at["$properties"] = json!({"Source":source});
        let ox = ext(output);
        let final_bytes = cfg.native_build(&t.0, &b, &bx, &ox, None, Some(overlay))?;
        let reopened = if ox == "rbxlx" {
            final_bytes.clone()
        } else {
            cfg.native_build(&t.0, &final_bytes, &ox, "rbxlx", None, None)?
        };
        let newdoc = scan::parse(&reopened, false)?;
        let mut expected = prev.inventory();
        expected.remove(&(
            parts.clone(),
            target.class.clone(),
            Some(fingerprint.clone()),
        ));
        *expected
            .entry((
                parts.clone(),
                target.class.clone(),
                Some(sha(source.as_bytes())),
            ))
            .or_default() += 1;
        if expected != newdoc.inventory() {
            return bad("native script readback mismatch; nothing committed");
        }
        no_clobber(&places, &dest, &final_bytes)?;
        return Ok(
            json!({"file":output,"sha256":sha(&final_bytes),"path":parts,"before":fingerprint,"after":sha(source.as_bytes()),"all_other_instance_paths_and_scripts_unchanged":true,"mode":"new-copy","executed":false}),
        );
    }
    cfg.trusted(name, &b)?;
    let an = &args[2];
    valid(an, &["rbxmx"])?;
    let out = &args[3];
    valid(out, &["rbxl", "rbxlx"])?;
    let dest = places.join(out);
    if fs::symlink_metadata(&dest).is_ok() {
        return bad("output exists; never overwritten");
    }
    let a = bounded(&dir(&cfg.root, "assets")?.join(an), 8 * M)?;
    let model = scan::parse(&a, true)?;
    let mname = &model
        .objects
        .iter()
        .find(|x| x.parent.is_none())
        .unwrap()
        .name;
    // Mapping key is JSON data generated here. Disallow reserved/special project keys.
    if mname.starts_with('$')
        || mname.chars().any(|c| matches!(c, '/' | '\\' | '\0'))
        || mname == "."
        || mname == ".."
    {
        return bad("invalid model root name");
    }
    let ws = prev
        .objects
        .iter()
        .enumerate()
        .filter(|(_, o)| o.parent.is_none() && o.name == "Workspace" && o.class == "Workspace")
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    if ws.len() != 1
        || prev
            .objects
            .iter()
            .any(|o| o.parent == Some(ws[0]) && &o.name == mname)
    {
        return bad("workspace missing, ambiguous or imported name already exists");
    }
    let ox = ext(out);
    let final_bytes = cfg.native_build(&t.0, &b, &bx, &ox, Some((&a, mname)), None)?;
    let check = if ox == "rbxlx" {
        final_bytes.clone()
    } else {
        cfg.native_build(&t.0, &final_bytes, &ox, "rbxlx", None, None)?
    };
    let final_doc = scan::parse(&check, false)?;
    let mut expected = prev.inventory();
    for (k, n) in model.contributed() {
        *expected.entry(k).or_default() += n
    }
    let actual = final_doc.inventory();
    if expected != actual {
        return bad(
            "native readback hierarchy or script fingerprint does not match; no output committed",
        );
    }
    let qa = cfg.play(
        &t.0,
        &final_bytes,
        &ox,
        args[4].parse()?,
        args[5].parse()?,
        &args[6],
    )?;
    no_clobber(&places, &dest, &final_bytes)?;
    Ok(
        json!({"file":out,"sha256":sha(&final_bytes),"bytes":final_bytes.len(),"base_sha256":sha(&b),"asset_sha256":sha(&a),"inserted":mname,"inserted_instances":model.objects.len(),"all_instance_paths_and_script_sources_verified":true,"test":qa}),
    )
}
fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    match main_inner(&args) {
        Ok(v) => println!("{v}"),
        Err(e) => {
            eprintln!("{}", json!({"error":e.to_string()}));
            std::process::exit(1)
        }
    }
}
