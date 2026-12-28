#!/usr/bin/env python3
"""Development test driver only (not the production CLI). Real engine, temporary private project."""
import hashlib,json,os,shutil,subprocess as sp,sys,tempfile,time
from pathlib import Path
src=Path(__file__).resolve().parent
fixtures=src.parent/"agent_local/fixtures"
A,engine=map(lambda s:str(Path(s).resolve()),sys.argv[1:3])
def sha(b):return hashlib.sha256(b).hexdigest()
with tempfile.TemporaryDirectory(prefix="rustudio-rust-accept-") as tmp:
 r=Path(tmp); p=r/"places";a=r/"assets";sc=r/"scripts";[x.mkdir() for x in (p,a,sc)]
 base=(fixtures/"two_clients.rbxlx").read_bytes()
 model=(fixtures/"inspection_cover.rbxmx").read_bytes()
 (p/"base.rbxlx").write_bytes(base);(a/"cover.rbxmx").write_bytes(model)
 (a/"active.rbxmx").write_bytes(model.replace(b'class="Part"',b'class="Script"'))
 (a/"linked.rbxmx").write_bytes(model.replace(b'<bool name="Anchored">true</bool>',b'<Content name="Texture"><url>rbxassetid://10</url></Content>'))
 (sc/"change.luau").write_bytes(b"print('offline test edition')\n")
 (r/"test-trust.json").write_text(json.dumps({"base.rbxlx":sha(base)}))
 env=dict(os.environ,RUSTUDIO_AGENT_WORKSPACE=str(r),RUSTUDIO_AGENT_TEST_BINARY=engine);env.pop("RUSTUDIO_AGENT_EDIT_SCRIPTS",None)
 result={}
 def cmd(label,args,ok=True,extra={}):
  start=time.monotonic();z=sp.run([A]+args,env={**env,**extra},stdout=sp.PIPE,stderr=sp.PIPE,timeout=140)
  if (z.returncode==0)!=ok:raise RuntimeError((label,z.returncode,z.stdout[-1500:],z.stderr[-1500:]))
  ans=json.loads(z.stdout if ok else z.stderr);result[label]={"wall_seconds":round(time.monotonic()-start,3),"data":ans};return ans
 marker="RUSTUDIO_TWO_DISTINCT_CLIENTS_OK"
 x=cmd("xml_to_binary_qualify",["qualify","base.rbxlx","cover.rbxmx","qualified.rbxl","2","6",marker])
 assert x["test"]["pass"] and x["inserted_instances"]==2 and len(x["test"]["witness"])==4
 assert cmd("native_binary_reopen",["find","qualified.rbxl","Workspace/InspectionCover"])["children"]==[{"class":"Part","name":"Plate"}]
 cmd("reject_overwrite",["qualify","base.rbxlx","cover.rbxmx","qualified.rbxl","2","6",marker],False)
 cmd("reject_active_import",["qualify","base.rbxlx","active.rbxmx","bad.rbxl","2","6",marker],False)
 cmd("reject_remote_content",["qualify","base.rbxlx","linked.rbxmx","bad.rbxl","2","6",marker],False)
 cmd("reject_unapproved_play",["play","qualified.rbxl","2","6",marker],False)
 cmd("reject_false_test",["qualify","base.rbxlx","cover.rbxmx","bad.rbxl","2","6","NOT_EXPECTED"],False);assert not(p/"bad.rbxl").exists()
 cmd("reject_traversal",["inspect","../base.rbxlx"],False)
 if os.name!="nt":
  (p/"symlink.rbxlx").symlink_to(fixtures/"two_clients.rbxlx")
  cmd("reject_symlink",["inspect","symlink.rbxlx"],False)
 path="ServerScriptService/ServerWitness"
 old=cmd("script_read",["get-source","qualified.rbxl",path,"1","2"]);assert len(old["lines"])==2 and "Players" in old["lines"][0]
 edit=["set-source","qualified.rbxl",path,old["sha256"],"change.luau","changed.rbxl"]
 cmd("reject_edit_without_opt_in",edit,False);stale=edit.copy();stale[3]="0"*64
 cmd("reject_stale",stale,False,{"RUSTUDIO_AGENT_EDIT_SCRIPTS":"1"})
 cmd("script_native_commit",edit,extra={"RUSTUDIO_AGENT_EDIT_SCRIPTS":"1"})
 read=cmd("script_native_reopen",["get-source","changed.rbxl",path,"1","2"]);assert read["sha256"]==sha((sc/"change.luau").read_bytes())
 assert sha((p/"base.rbxlx").read_bytes())==sha(base);result["original_untouched"]=sha(base)
 print(json.dumps(result,indent=2))
