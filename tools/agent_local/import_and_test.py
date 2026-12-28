#!/usr/bin/env python3
"""Atomic stock RuStudio pipeline: approved base => passive import => native multiplayer QA => new file only.
Supports binary or XML bases and outputs. No approvals per passive import; no grant for other revisions."""
import argparse, hashlib, json, os, shutil, subprocess as S, sys, tempfile
from pathlib import Path
from types import SimpleNamespace
import local_edit as edit
import local_play as play

def convert(src, ext, exe):
    # Non-executing native Rojo project overlay with no mapped children. Empty private project;
    # engine picks the only base place by name. Never pass user-created project JSON to --build.
    if src.suffix.lower()==ext: return src.read_bytes()
    with tempfile.TemporaryDirectory(prefix="rustudio-format-") as tmp:
        d=Path(tmp); proj=d/"project";proj.mkdir(); profile=d/"profile";profile.mkdir()
        (proj/("base"+src.suffix.lower())).write_bytes(src.read_bytes())
        cfg=proj/"place.project.json";cfg.write_text('{"name":"base","tree":{"$className":"DataModel","$ignoreUnknownInstances":true}}')
        dst=d/("converted"+ext); env={k:os.environ[k] for k in ("SystemRoot","WINDIR","SystemDrive","LANG","LC_ALL") if k in os.environ}
        for k in ("HOME","USERPROFILE","APPDATA","LOCALAPPDATA","XDG_CONFIG_HOME","XDG_DATA_HOME","XDG_CACHE_HOME","RUSTUDIO_CACHE_DIR","TEMP","TMP","TMPDIR"):env[k]=str(profile)
        for k in ("RUSTUDIO_OFFLINE","RUSTUDIO_NO_KEYRING","RUSTUDIO_NO_STUDIO_FETCH","RUSTUDIO_NO_ADDONS","RUSTUDIO_NO_PLUGINS","RUSTUDIO_NO_UPDATE_CHECK"):env[k]="1"
        env["RUSTUDIO_COOKIE_FILE"]=str(profile/"absent")
        env.update(play.private_profile(d))
        setup={}
        if sys.platform=="linux":setup["preexec_fn"]=play.linux_setup()
        elif sys.platform=="win32":play.windows_gate(exe)
        else:raise ValueError("no verified network boundary")
        proc=S.run([str(exe),"--build",str(dst),str(cfg)],cwd=d,env=env,stdin=S.DEVNULL,stdout=S.DEVNULL,stderr=S.DEVNULL,timeout=90,**setup)
        if proc.returncode or not dst.is_file() or not 0<dst.stat().st_size<=64*edit.M:raise ValueError("native format conversion failed or exceeds limit")
        return dst.read_bytes()

def pipeline(root,place,asset,output,clients,seconds,expect):
    if root==root.parent:raise ValueError("private project folder required")
    p=edit.group(root,"places"); assets=edit.group(root,"assets")
    edit.valid_name(output,[".rbxl",".rbxlx"]);dest=p/output
    if os.path.lexists(dest):raise ValueError("output exists; not overwritten")
    base=edit.read(p,place,[".rbxl",".rbxlx"],32*edit.M);model=edit.read(assets,asset,[".rbxmx"],8*edit.M)
    pol=root/"test-trust.json"; st=edit.ordinary(pol)
    if st.st_size>65536:raise ValueError("oversized trust policy")
    pol=json.loads(pol.read_text(encoding="utf-8-sig"))
    if pol.get(place)!=hashlib.sha256(base).hexdigest():raise ValueError("unapproved base revision")
    exe=Path(os.environ["RUSTUDIO_AGENT_TEST_BINARY"])
    if not exe.is_absolute():raise ValueError("absolute RuStudio test executable required")
    edit.ordinary(exe);exe=exe.resolve()
    with tempfile.TemporaryDirectory(prefix="rustudio-qualified-import-") as tmp:
        r=Path(tmp);rp=r/"places";ra=r/"assets";rp.mkdir();ra.mkdir()
        snap=r/("input"+Path(place).suffix.lower());snap.write_bytes(base)
        (rp/"base.rbxlx").write_bytes(convert(snap,".rbxlx",exe));(ra/"candidate.rbxmx").write_bytes(model)
        receipt=edit.go(r,SimpleNamespace(op="import",place="base.rbxlx",asset="candidate.rbxmx",output="edited.rbxlx"))
        # Only the *specific bytes* our passive importer derived from the approved snapshot
        # are trusted, privately, for this test. Never write the project trust policy.
        fmt=Path(output).suffix.lower();candidate=rp/("verified"+fmt)
        final=convert(rp/"edited.rbxlx",fmt,exe);candidate.write_bytes(final);digest=hashlib.sha256(final).hexdigest()
        # Re-open the exact final bytes with the native decoder; compare all imported
        # classes/names/hierarchy and every pre-existing script path/class/source digest.
        src_xml=edit.parse((rp/"base.rbxlx").read_bytes());edited=edit.parse((rp/"edited.rbxlx").read_bytes())
        reopened=edit.parse(convert(candidate,".rbxlx",exe))
        def shape(i):
            return [i.get("class"),edit.name(i),sorted((shape(c) for c in i.findall("Item")),key=repr)]
        def sources(r):
            entries=[];todo=[(r,())]
            while todo:
                it,path=todo.pop()
                for obj in it.findall("Item"):
                    key=path+(edit.name(obj),);todo.append((obj,key))
                    if obj.get("class") in {"Script","LocalScript","ModuleScript"}:
                        n=edit.source(obj);entries.append([key,obj.get("class"),sha((n.text or "").encode("utf-8"))])
            return sorted(entries,key=repr)
        if sources(src_xml)!=sources(reopened): raise ValueError("persisted script inventory/source changed")
        checks={}
        for name in receipt["inserted"]:
            if "/" in name: raise ValueError("unsupported imported root name")
            expected=shape(edit.path(edited,"Workspace/"+name));got=shape(edit.path(reopened,"Workspace/"+name))
            if expected!=got:raise ValueError("persisted imported hierarchy changed")
            checks[name]=got
        (r/"test-trust.json").write_text(json.dumps({candidate.name:digest}))
        old=os.environ.get("RUSTUDIO_AGENT_WORKSPACE")
        try:
            os.environ["RUSTUDIO_AGENT_WORKSPACE"]=str(r)
            qa=play.run(candidate.name,clients,seconds,expect)
        finally:
            if old is None:os.environ.pop("RUSTUDIO_AGENT_WORKSPACE",None)
            else:os.environ["RUSTUDIO_AGENT_WORKSPACE"]=old
        if not qa["pass"] or sha(final)!=qa["sha256"]:raise ValueError("receipt mismatch")
        with tempfile.NamedTemporaryFile(prefix=".agent-qualified-",dir=p,delete=False) as f:
            src=Path(f.name)
        try:
            with src.open("wb") as w:w.write(final);w.flush();os.fsync(w.fileno())
            os.link(src,dest)
        finally:src.unlink()
        return {"file":output,"bytes":len(final),"sha256":digest,"base_sha256":sha(base),"asset_sha256":sha(model),"inserted":receipt["inserted"],"persisted_hierarchies":checks,"script_sources_unchanged":True,"test":qa}
def sha(b):return hashlib.sha256(b).hexdigest()
if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    for n in ("place","asset","output"):p.add_argument(n)
    p.add_argument("--clients",type=int,default=2);p.add_argument("--seconds",type=int,default=12);p.add_argument("--expect",required=True);a=p.parse_args()
    try:
        v=pipeline(Path(os.environ["RUSTUDIO_AGENT_WORKSPACE"]).absolute(),a.place,a.asset,a.output,a.clients,a.seconds,a.expect)
        print(json.dumps(v))
    except (OSError,ValueError,TypeError,KeyError,AttributeError,S.SubprocessError,edit.ET.ParseError) as e:
        print(json.dumps({"error":str(e)}),file=sys.stderr);sys.exit(1)
