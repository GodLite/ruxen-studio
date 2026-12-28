#!/usr/bin/env python3
"""Destructive only in a unique temporary test directory. Optional flags test native binaries."""
import argparse, hashlib, json, os, shutil, subprocess as S, sys, tempfile
from pathlib import Path
here=Path(__file__).resolve().parent
def sha(x):return hashlib.sha256(x).hexdigest()
def main(runtime=None,core=None):
    results={}
    with tempfile.TemporaryDirectory(prefix="rustudio-agent-qa-") as tmp:
        root=Path(tmp);p=root/"places";a=root/"assets";sc=root/"scripts"
        for d in (p,a,sc):d.mkdir()
        original=(here/"fixtures/two_clients.rbxlx").read_bytes()
        (p/"game.rbxlx").write_bytes(original)
        model=(here/"fixtures/inspection_cover.rbxmx").read_bytes()
        (a/"cover.rbxmx").write_bytes(model);(a/"triangle.obj").write_bytes((here/"fixtures/triangle.obj").read_bytes())
        (a/"scripted.rbxmx").write_bytes(model.replace(b'class="Part"',b'class="Script"'))
        (a/"external-content.rbxmx").write_bytes(model.replace(b'<bool name="Anchored">true</bool>',b'<Content name="Texture"><url>rbxassetid://10</url></Content>'))
        (a/"foreign.rbxmx").write_bytes(model.replace(b'<bool name="Anchored">true</bool>',b'<Ref name="Value">foreign</Ref>'))
        (a/"duplicate.rbxmx").write_bytes(model.replace(b'class="Part"',b'class="Part" referent="id"').replace(b'class="Model"',b'class="Model" referent="id"'))
        (a/"referents.rbxmx").write_bytes(model.replace(b'class="Part"',b'class="Part" referent="plate"').replace(b'class="Model"',b'class="Model" referent="cover"').replace(b'<string name="Name">InspectionCover</string>',b'<string name="Name">ReferenceCover</string><Ref name="PrimaryPart">plate</Ref>'))
        (sc/"change.luau").write_text("print('LOCAL_CHANGE_ONLY')\n",encoding="utf-8")
        env=dict(os.environ,RUSTUDIO_AGENT_WORKSPACE=str(root)); env.pop("RUSTUDIO_AGENT_EDIT_SCRIPTS",None)
        def run(label,cmd,ok=True,extra=None):
            h=S.run(cmd,capture_output=True,env={**env,**(extra or {})},text=True,timeout=140)
            if (h.returncode==0)!=ok: raise AssertionError((label,h.returncode,h.stdout[-1000:],h.stderr[-1000:]))
            v=json.loads(h.stdout if ok else h.stderr);results[label]=v
            return v
        def edit(label,*cmd,**kw): return run(label,[sys.executable,str(here/"local_edit.py"),*cmd],**kw)
        def play(label,place,ok=True,**kwargs): return run(label,[sys.executable,str(here/"local_play.py"),place,"--clients","2","--seconds","4","--expect",kwargs.get("marker","RUSTUDIO_TWO_DISTINCT_CLIENTS_OK")],ok,{"RUSTUDIO_AGENT_TEST_BINARY":str(runtime)})
        srcpath="ServerScriptService/ServerWitness"
        orig=edit("xml_inspect","inspect","game.rbxlx");assert orig["classes"]["Script"]==1
        ed=edit("xml_import","import","game.rbxlx","cover.rbxmx","rev1.rbxlx");assert ed["inserted"]==["InspectionCover"]
        assert edit("xml_reopen","find","rev1.rbxlx","Workspace/InspectionCover")["children"]==[{"class":"Part","name":"Plate"}]
        edit("reject_overwrite","import","game.rbxlx","cover.rbxmx","rev1.rbxlx",ok=False)
        edit("reject_duplicate_name","import","rev1.rbxlx","cover.rbxmx","dup-unsafe.rbxlx",ok=False)
        edit("reject_executable_asset","import","game.rbxlx","scripted.rbxmx","active.rbxlx",ok=False)
        edit("reject_external_content","import","game.rbxlx","external-content.rbxmx","linked.rbxlx",ok=False)
        edit("reject_external_ref","import","game.rbxlx","foreign.rbxmx","external.rbxlx",ok=False)
        edit("reject_duplicate_ref","import","game.rbxlx","duplicate.rbxmx","duplicate.rbxlx",ok=False)
        ed=edit("internal_ref_remap","import","rev1.rbxlx","referents.rbxmx","rev2.rbxlx")
        import xml.etree.ElementTree as ET
        tree=ET.parse(p/"rev2.rbxlx")
        target=next(i for i in tree.iter("Item") if i.findtext("./Properties/string[@name='Name']")=="ReferenceCover")
        assert target.findtext("./Properties/Ref[@name='PrimaryPart']")==target.find("Item").get("referent")!="plate"
        edit("reject_traversal","inspect","../game.rbxlx",ok=False)
        if os.name!="nt":
            (p/"outside.rbxlx").symlink_to(here/"fixtures/two_clients.rbxlx")
            edit("reject_symlink","inspect","outside.rbxlx",ok=False)
        info=edit("source_info","source-info","rev1.rbxlx",srcpath);before=info["sha256"]
        args=["set-source","rev1.rbxlx",srcpath,before,"change.luau","changed.rbxlx"]
        edit("deny_edit_default",*args,ok=False)
        failargs=args.copy();failargs[3]="0"*64
        edit("deny_stale_edit",*failargs,ok=False,extra={"RUSTUDIO_AGENT_EDIT_SCRIPTS":"1"})
        edit("source_edit",*args,extra={"RUSTUDIO_AGENT_EDIT_SCRIPTS":"1"})
        assert edit("source_reopen","source-info","changed.rbxlx",srcpath)["sha256"]==sha((sc/"change.luau").read_bytes())
        assert (p/"game.rbxlx").read_bytes()==original
        results["original_unchanged"]=sha(original)
        selected="rev1.rbxlx"
        if core:
            def nat(label,*args,**kw):return run(label,[str(core),*args],**kw)
            nat("native_inspect","inspect","game.rbxlx")
            nat("native_model_to_binary","import","game.rbxlx","cover.rbxmx","native.rbxl")
            cnt=nat("native_binary_reopen","inspect","native.rbxl");assert cnt["classes"]["Model"]>=1 and cnt["classes"]["Part"]>=1
            nat("native_obj_to_xml","import","native.rbxl","triangle.obj","native-mesh.rbxlx")
            cnt=nat("native_mesh_reopen","inspect","native-mesh.rbxlx");assert cnt["classes"]["MeshPart"]>=1
            tree=ET.parse(p/"native-mesh.rbxlx");assert any(i.get("class")=="BinaryStringValue" for i in tree.iter("Item")),"missing embedded native mesh asset"
            nat("native_no_overwrite","import","game.rbxlx","cover.rbxmx","native.rbxl",ok=False)
            nat("native_no_script_import","import","game.rbxlx","scripted.rbxmx","bad.rbxl",ok=False)
            nat("native_no_path_escape","inspect","../native.rbxl",ok=False)
            src=nat("native_source_info","source-info","native.rbxl",srcpath)["blake3"]
            args=["set-source","native.rbxl",srcpath,src,"change.luau","native-edit.rbxl"]
            nat("native_script_optin",*args,ok=False)
            bad=args.copy();bad[3]="0"*64
            nat("native_script_stale",*bad,ok=False,extra={"RUSTUDIO_AGENT_EDIT_SCRIPTS":"1"})
            nat("native_script_set",*args,extra={"RUSTUDIO_AGENT_EDIT_SCRIPTS":"1"})
            rr=nat("native_script_reopen","source-info","native-edit.rbxl",srcpath);assert rr["blake3"]!=src and rr["bytes"]==len((sc/"change.luau").read_bytes())
            assert (p/"game.rbxlx").read_bytes()==original
            selected="native-mesh.rbxlx"
        if runtime:
            pol=root/"test-trust.json";pol.write_text("{}")
            play("reject_untrusted",selected,ok=False)
            pol.write_text(json.dumps({selected:sha((p/selected).read_bytes())}))
            receipt=play("native_two_clients",selected)
            w=receipt["witness"];assert len(w)==4 and "Player1 -1" in w[0] and any("Player2 -2" in line for line in w)
            play("reject_wrong_EndTest",selected,ok=False,marker="NOT_THE_FIXTURE_MARKER")
            assert (p/"game.rbxlx").read_bytes()==original
    return results

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("--runtime",type=Path);p.add_argument("--core",type=Path)
    opt=p.parse_args();print(json.dumps(main(opt.runtime.resolve() if opt.runtime else None,opt.core.resolve() if opt.core else None),indent=2))
