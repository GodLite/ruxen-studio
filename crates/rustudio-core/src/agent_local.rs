//! No-window, local-only commands. No server, listener, OAuth, publish, cloud, or
//! script evaluation. The owner selects a private workspace in the launcher.
//! A successful write is a NEW revision. Nothing replaces the input place.
use crate::{
    asset_import::{import_local_bytes, TargetKind},
    doc::Document,
};
use rbx_dom_weak::{
    types::{Ref, Variant},
    ustr,
};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

type R<T> = Result<T, String>;
const MIB: u64 = 1024 * 1024;
fn fail(s: &str) -> String {
    s.to_owned()
}
fn safe_name(n: &str) -> bool {
    let stem = n.split('.').next().unwrap_or("").to_ascii_uppercase();
    !n.is_empty()
        && n.len() <= 112
        && !n.starts_with('.')
        && !n.ends_with(['.', ' '])
        && !n.starts_with(' ')
        && n.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ' '))
        && !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !["LPT", "COM"].iter().any(|p| {
            stem.strip_prefix(*p)
                .is_some_and(|s| s.len() == 1 && s.as_bytes()[0].is_ascii_digit())
        })
}
fn ext(n: &str) -> String {
    Path::new(n)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}
fn checked_dir(p: &Path) -> R<PathBuf> {
    let m = fs::symlink_metadata(p).map_err(|e| e.to_string())?;
    if !m.is_dir() || link(&m) {
        return Err(fail("expected ordinary directory"));
    }
    fs::canonicalize(p).map_err(|e| e.to_string())
}
fn link(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    m.file_type().is_symlink()
}
fn directory(root: &Path, group: &str) -> R<PathBuf> {
    let d = checked_dir(&root.join(group))?;
    if d.parent() != Some(root) {
        return Err(fail("workspace child escaped root"));
    }
    Ok(d)
}
fn input(d: &Path, n: &str, exts: &[&str], limit: u64) -> R<Vec<u8>> {
    if !safe_name(n) || !exts.contains(&ext(n).as_str()) {
        return Err(fail("invalid relative file name or extension"));
    }
    let p = d.join(n);
    let m = fs::symlink_metadata(&p).map_err(|e| e.to_string())?;
    if link(&m) || !m.is_file() || m.len() == 0 || m.len() > limit {
        return Err(fail("not a bounded ordinary input file"));
    }
    if fs::canonicalize(&p).map_err(|e| e.to_string())?.parent() != Some(d) {
        return Err(fail("input escaped workspace directory"));
    }
    let mut b = Vec::new();
    File::open(&p)
        .map_err(|e| e.to_string())?
        .take(limit + 1)
        .read_to_end(&mut b)
        .map_err(|e| e.to_string())?;
    if b.len() as u64 != m.len() || b.len() as u64 > limit {
        return Err(fail("input changed during read"));
    }
    Ok(b)
}
fn result_copy(doc: &Document, d: &Path, n: &str) -> R<Value> {
    let extension = ext(n);
    if !safe_name(n) || !matches!(extension.as_str(), "rbxl" | "rbxlx") {
        return Err(fail("output must be a new place file"));
    }
    let dest = d.join(n);
    if fs::symlink_metadata(&dest).is_ok() {
        return Err(fail(
            "output exists; original/revisions are never overwritten",
        ));
    }
    let bytes = doc.encode_all(extension == "rbxlx")?;
    if bytes.len() as u64 > 128 * MIB {
        return Err(fail("output too large"));
    }
    // Check native round-trip before exposing a revision.
    let verified = Document::from_place_bytes(&bytes, n.into())?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let tmp = d.join(format!(
        ".rustudio-agent-{}-{}.tmp",
        std::process::id(),
        nonce
    ));
    let mut f = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&tmp)
        .map_err(|e| e.to_string())?;
    let result = (|| -> R<()> {
        f.write_all(&bytes).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
        drop(f);
        fs::hard_link(&tmp, &dest).map_err(|e| format!("no-clobber commit failed: {e}"))?;
        Ok(())
    })();
    let _ = fs::remove_file(&tmp);
    result?;
    Ok(
        json!({"file":n,"bytes":bytes.len(),"blake3":blake3::hash(&bytes).to_hex().to_string(),"instances":verified.dom.descendants().count(),"mode":"new-copy"}),
    )
}
fn script_ref(doc: &Document, path: &str) -> R<Ref> {
    if path.len() > 1024 {
        return Err(fail("script path too long"));
    }
    let mut p = doc.dom.root_ref();
    for piece in path.split('/') {
        if piece.is_empty() || piece == "." || piece == ".." {
            return Err(fail("invalid instance path"));
        }
        let mut ids = doc
            .dom
            .get_by_ref(p)
            .ok_or("missing parent")?
            .children()
            .iter()
            .copied()
            .filter(|r| doc.dom.get_by_ref(*r).is_some_and(|v| v.name == piece));
        p = ids.next().ok_or("instance not found")?;
        if ids.next().is_some() {
            return Err(fail("ambiguous instance path"));
        }
    }
    let inst = doc.dom.get_by_ref(p).ok_or("missing instance")?;
    if !crate::doc::is_a(inst.class.as_str(), "LuaSourceContainer") {
        return Err(fail("not a script"));
    }
    Ok(p)
}
fn source(doc: &Document, id: Ref) -> R<String> {
    match doc.prop(id, "Source") {
        Some(Variant::String(s)) => Ok(s),
        _ => Err(fail("Source not available")),
    }
}
/// Account-free native read-only lookup. Keep the existing write path and
/// its script resolver unchanged: these commands never mutate a Document.
fn exact_read_path(doc: &Document, path: &str) -> R<Ref> {
    if path.is_empty() || path.len() > 1024 {
        return Err(fail("invalid instance path length"));
    }
    let parts: Vec<_> = path.split('/').collect();
    if parts.len() > 64
        || parts.iter().any(|p| {
            p.is_empty()
                || p.starts_with('$')
                || *p == "."
                || *p == ".."
                || p.chars().any(char::is_control)
        })
    {
        return Err(fail("invalid instance path"));
    }
    let mut parent = doc.dom.root_ref();
    for piece in parts {
        let mut matches = doc
            .dom
            .get_by_ref(parent)
            .ok_or("missing instance parent")?
            .children()
            .iter()
            .copied()
            .filter(|r| doc.dom.get_by_ref(*r).is_some_and(|i| i.name == piece));
        parent = matches.next().ok_or("instance path not found")?;
        if matches.next().is_some() {
            return Err(fail("ambiguous instance path"));
        }
    }
    Ok(parent)
}

fn native_find(doc: &Document, place: &[u8], name: &str, path: &str) -> R<Value> {
    let target = exact_read_path(doc, path)?;
    let i = doc.dom.get_by_ref(target).ok_or("missing instance")?;
    let count = i.children().len();
    if i.class.as_str().len() > 256 || count > 160_000 {
        return Err(fail("native child count exceeds read-only instance limit"));
    }
    let mut children = Vec::new();
    for r in i.children().iter().take(250) {
        let child = doc.dom.get_by_ref(*r).ok_or("missing child")?;
        if child.name.len() > 256 || child.class.as_str().len() > 256 {
            return Err(fail("native child name exceeds read-only receipt limit"));
        }
        children.push(json!({"name":child.name,"class":child.class.as_str()}));
    }
    Ok(json!({
        "place":name,"blake3":blake3::hash(place).to_hex().to_string(),
        "path":path.split('/').collect::<Vec<_>>(),"class":i.class.as_str(),
        "children":children,"child_count":count,"truncated":count>250
    }))
}

fn native_get_source(
    doc: &Document,
    place: &[u8],
    name: &str,
    path: &str,
    start: usize,
    limit: usize,
) -> R<Value> {
    use sha2::{Digest, Sha256};
    if start == 0 || !(1..=200).contains(&limit) {
        return Err(fail("line starts at 1; limit 1..200"));
    }
    let target = exact_read_path(doc, path)?;
    let i = doc.dom.get_by_ref(target).ok_or("missing instance")?;
    if !matches!(i.class.as_str(), "Script" | "LocalScript" | "ModuleScript") {
        return Err(fail("not a supported script"));
    }
    // Read stored Source, without cloning the whole string or falling back to
    // execution or a remote asset. Only the bounded selection is serialized.
    let Some(Variant::String(s)) = i.properties.get(&ustr("Source")) else {
        return Err(fail("source unavailable"));
    };
    if s.len() as u64 > 64 * MIB {
        return Err(fail("source exceeds bounded read-only byte limit"));
    }
    let lines: Vec<_> = s.lines().skip(start - 1).take(limit).collect();
    if lines.iter().map(|l| l.len()).sum::<usize>() > 32768 {
        return Err(fail("reduce requested line count"));
    }
    Ok(json!({
        "place":name,"blake3":blake3::hash(place).to_hex().to_string(),
        "path":path.split('/').collect::<Vec<_>>(),"class":i.class.as_str(),
        "sha256":format!("{:x}",Sha256::digest(s.as_bytes())),
        "bytes":s.len(),"start":start,"lines":lines,"total_lines":s.lines().count()
    }))
}

pub fn dispatch(root: &Path, args: &[String], allow_source: bool) -> R<Value> {
    let root = checked_dir(root)?;
    if root.parent().is_none() {
        return Err(fail("workspace must not be a filesystem root"));
    }
    let p = directory(&root, "places")?;
    let op = args.first().ok_or("missing operation")?.as_str();
    if args.len() < 2 {
        return Err(fail("missing local place name"));
    }
    let place = input(&p, &args[1], &["rbxl", "rbxlx"], 64 * MIB)?;
    let mut doc = Document::from_place_bytes(&place, args[1].clone())?;
    match (op,args.len()) {
      ("inspect",2)=>{let mut counts=BTreeMap::<String,usize>::new();for i in doc.dom.descendants(){*counts.entry(i.class.to_string()).or_default()+=1}
        Ok(json!({"place":args[1],"classes":counts,"blake3":blake3::hash(&place).to_hex().to_string()}))}
      ("find",3)=>native_find(&doc,&place,&args[1],&args[2]),
      ("get-source",5)=>native_get_source(&doc,&place,&args[1],&args[2],
        args[3].parse().map_err(|_|fail("invalid start line"))?,
        args[4].parse().map_err(|_|fail("invalid line limit"))?),
      ("asset-proof",3)=>crate::agent_asset_proof::evidence(&doc,&args[2]),
      ("import",4)|("import-at",7)=>{
        let assets=directory(&root,"assets")?;
        let data=input(&assets,&args[2],&["rbxm","rbxmx","obj","glb","fbx","png","jpg","jpeg","wav","ogg","mp3"],32*MIB)?;
        // No base dir: a file cannot cause companion files to be read from disk.
        let model=import_local_bytes(&args[2],&data,None,TargetKind::Workspace)?;
        if model.descendants().count()>50000{return Err(fail("asset instance limit exceeded"))}
        if model.descendants().any(|i|crate::doc::is_a(i.class.as_str(),"LuaSourceContainer")||i.class.as_str()=="PackageLink"){return Err(fail("executable or linked model rejected; use passive asset"))}
        for inst in model.descendants() {
            for (key,value) in &inst.properties {
                let content = matches!(value, Variant::Content(_) | Variant::ContentId(_)) ||
                    matches!(key.as_str().to_ascii_lowercase().as_str(), "meshid"|"meshcontent"|"textureid"|"texturecontent"|"texture"|"soundid"|"soundcontent"|"image"|"colormap"|"metalnessmap"|"normalmap"|"roughnessmap"|"alphamap"|"emissivemaskcontent"|"linkedsource");
                if content {
                    if let Some(uri) = crate::doc::content_string(Some(value.clone())) {
                        if !uri.starts_with("rbxtemp://rustudio/import/") || crate::assets::generated(&uri).is_none() {
                            return Err(fail("asset contains external content; supply a self-contained file"));
                        }
                    }
                }
            }
        }
        let parent=doc.workspace().ok_or("missing Workspace")?;let refs=doc.try_paste_dom(model,parent,"Local asset import");
        if refs.is_empty(){return Err(fail("no importable roots"))}
        let names=refs.iter().filter_map(|r|doc.dom.get_by_ref(*r).map(|i|i.name.clone())).collect::<Vec<_>>();
        let dest=if op=="import-at"{
          if ext(&args[2])!="glb"{return Err(fail("explicit origin is supported only for a GLB Model"))}
          let mut pos=[0.0f32;3];for(i,v)in pos.iter_mut().enumerate(){*v=args[3+i].parse::<f32>().map_err(|_|fail("invalid origin"))?;if !v.is_finite()||v.abs()>10000.0{return Err(fail("invalid origin"))}}
          crate::agent_asset_proof::apply_origin(&mut doc,&refs,pos)?;&args[6]
        }else{&args[3]};
        let mut out=result_copy(&doc,&p,dest)?;out["inserted"]=json!(names); Ok(out)}
      ("source-info",3)=>{let id=script_ref(&doc,&args[2])?;let s=source(&doc,id)?;Ok(json!({"path":args[2],"bytes":s.len(),"blake3":blake3::hash(s.as_bytes()).to_hex().to_string()}))}
      ("set-source",6)=>{
        if !allow_source{return Err(fail("script editing was not enabled by workspace launcher"))}
        let id=script_ref(&doc,&args[2])?;let before=source(&doc,id)?;
        if blake3::hash(before.as_bytes()).to_hex().as_str()!=args[3]{return Err(fail("source fingerprint conflict"))}
        let b=input(&directory(&root,"scripts")?,&args[4],&["lua","luau"],MIB)?;
        let s=String::from_utf8(b).map_err(|_|fail("source must be UTF-8"))?;
        doc.set_props("Set local script source",vec![(id,ustr("Source"),Variant::String(s.clone()))],None);
        if source(&doc,id)?!=s{return Err(fail("source readback mismatch"))} result_copy(&doc,&p,&args[5])}
      _=>Err(fail("supported: inspect PLACE | find PLACE INSTANCE/PATH | get-source PLACE INSTANCE/PATH START LIMIT | import PLACE ASSET NEW_PLACE | source-info PLACE INSTANCE/PATH | set-source PLACE INSTANCE/PATH OLD_BLAKE3 FILE.luau NEW_PLACE"))
    }
}
pub fn run(args: &[String]) -> i32 {
    let result = std::env::var_os("RUSTUDIO_AGENT_WORKSPACE")
        .ok_or_else(|| fail("workspace was not configured by launcher"))
        .and_then(|root| {
            dispatch(
                Path::new(&root),
                args,
                std::env::var("RUSTUDIO_AGENT_EDIT_SCRIPTS").as_deref() == Ok("1"),
            )
        });
    match result {
        Ok(v) => {
            println!("{v}");
            0
        }
        Err(e) => {
            eprintln!("{}", json!({"error":e}));
            1
        }
    }
}
