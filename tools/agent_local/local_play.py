#!/usr/bin/env python3
"""Trusted place headless testing, using RuStudio's real multiplayer engine (no TCP server).
The caller (not a place or MCP request) configures the binary and a private workspace.
No shell is used. Linux x86_64 uses inherited network-denying seccomp. Windows:
requires explicit effective block for the selected executable (no automatic elevation).
"""
import argparse, ctypes as C, ctypes.util, hashlib, json, os, platform, re, signal, stat, subprocess, sys, tempfile
from pathlib import Path

def fail(msg):
    raise ValueError(msg)

def ordinary(path, directory=False):
    st = path.lstat()
    if getattr(st, "st_file_attributes", 0) & 0x400 or (not (stat.S_ISDIR if directory else stat.S_ISREG)(st.st_mode)):
        fail("expected ordinary directory" if directory else "expected ordinary file")
    return st

def source(root, name):
    if not re.fullmatch(r"[\w][\w .-]{0,88}\.(?:rbxl|rbxlx)", name, re.I):
        fail("invalid place name")
    ordinary(root, True); places=root.resolve()/"places"; ordinary(places, True)
    p=places/name; m=ordinary(p)
    if not 0<m.st_size<=64*(1<<20): fail("place size exceeds limit")
    if p.resolve().parent!=places: fail("outside project")
    with p.open("rb") as f: b=f.read(64*(1<<20)+1)
    if len(b)!=m.st_size: fail("place changed during read")
    return b

def linux_setup():
    if platform.machine() not in ("x86_64","amd64"): fail("network sandbox supported on Linux x86_64 only")
    sec=C.CDLL(ctypes.util.find_library("seccomp") or "libseccomp.so.2")
    sec.seccomp_init.argtypes=[C.c_uint32]; sec.seccomp_init.restype=C.c_void_p
    sec.seccomp_syscall_resolve_name.argtypes=[C.c_char_p]; sec.seccomp_syscall_resolve_name.restype=C.c_int
    sec.seccomp_rule_add.argtypes=[C.c_void_p,C.c_uint32,C.c_int,C.c_uint]
    sec.seccomp_load.argtypes=[C.c_void_p];sec.seccomp_release.argtypes=[C.c_void_p]
    # RuStudio's local sessions use in-process communication. No kernel sockets are needed.
    syscalls=[sec.seccomp_syscall_resolve_name(n) for n in (b"socket",b"socketpair",b"io_uring_setup")]
    if min(syscalls)<0: fail("cannot verify sandbox syscall numbers")
    def install():
        ctx=sec.seccomp_init(0x7fff0000)
        if not ctx: os._exit(125)
        for nr in syscalls:
            if sec.seccomp_rule_add(ctx,0x50001,nr,0)!=0: os._exit(125)
        if sec.seccomp_load(ctx)!=0: os._exit(125)
        sec.seccomp_release(ctx)
    return install

def private_profile(root):
    p=root/"agent-profile";p.mkdir()
    for n in ("home","data","config","state","cache","pictures"): (p/n).mkdir()
    return {"RUSTUDIO_AGENT_TEST_PROFILE_V1":str(p),"RUSTUDIO_LOCAL_DATASTORE":"1","RUSTUDIO_DATASTORE_MEMORY_ONLY":"1","RUSTUDIO_LOCAL_DATASTORE_DIR":str(p/"state"),"RUSTUDIO_NO_DIALOG":"1"}

def windows_gate(binary):
    # This is a compatibility probe on the owner-configured, verified EXE, not
    # a signature check. Do not start stock Windows versions that use real
    # Windows KnownFolders even when their child's APPDATA is overridden.
    marker=b"RUSTUDIO_AGENT_TEST_PROFILE_V1"
    if binary.stat().st_size>512*(1<<20):fail("unexpected test executable size")
    found=False;tail=b""
    with binary.open("rb") as f:
        for chunk in iter(lambda:f.read(1<<20),b""):
            data=tail+chunk
            if marker in data:found=True;break
            tail=data[-len(marker):]
    if not found:fail("selected Windows binary lacks the separate agent test profile option; not launched")
    # Fail closed unless all active profiles and all filters of a program-specific
    # Block rule prove usable. No policy changes, elevation, or user-supplied commands.
    ps=Path(os.environ["SystemRoot"])/"System32/WindowsPowerShell/v1.0/powershell.exe"
    code=r"""
$ErrorActionPreference='Stop'
$p=@(Get-NetFirewallProfile -PolicyStore ActiveStore)
if($p.Count -ne 3 -or @($p|Where-Object {$_.Enabled -ne 'True'}).Count){ exit 2 }
$apps=Get-NetFirewallApplicationFilter -PolicyStore ActiveStore -Program $env:RUSTUDIO_EXPECT_EXE
foreach($a in $apps){
 foreach($r in @(Get-NetFirewallRule -AssociatedNetFirewallApplicationFilter $a)){
  if("$($r.Enabled)" -ne 'True' -or "$($r.Direction)" -ne 'Outbound' -or "$($r.Action)" -ne 'Block' -or "$($r.Profile)" -ne 'Any'){continue}
  $ad=$r|Get-NetFirewallAddressFilter; $po=$r|Get-NetFirewallPortFilter; $sv=$r|Get-NetFirewallServiceFilter
  $if=$r|Get-NetFirewallInterfaceFilter; $it=$r|Get-NetFirewallInterfaceTypeFilter; $se=$r|Get-NetFirewallSecurityFilter
  if("$($ad.LocalAddress)" -eq 'Any' -and "$($ad.RemoteAddress)" -eq 'Any' -and "$($po.Protocol)" -eq 'Any' -and "$($po.LocalPort)" -eq 'Any' -and "$($po.RemotePort)" -eq 'Any' -and "$($sv.Service)" -eq 'Any' -and "$($if.InterfaceAlias)" -eq 'Any' -and "$($it.InterfaceType)" -eq 'Any' -and "$($a.Package)" -eq 'Any' -and "$($se.LocalUser)" -eq 'Any' -and "$($se.RemoteUser)" -eq 'Any' -and "$($se.RemoteMachine)" -eq 'Any'){exit 0}
 }
}
exit 3
"""
    e={"SystemRoot":os.environ["SystemRoot"],"WINDIR":os.environ["SystemRoot"],"RUSTUDIO_EXPECT_EXE":str(binary)}
    s=subprocess.run([str(ps),"-NoLogo","-NoProfile","-NonInteractive","-Command",code],env=e,
        stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=20)
    if s.returncode: fail("no verified outbound Windows Firewall block for the dedicated RuStudio test executable; test was not launched")

def run(place,clients,seconds,expect):
    if not 1<=clients<=8 or not 1<=seconds<=90: fail("clients: 1..8; seconds: 1..90")
    if not re.fullmatch(r"[A-Za-z0-9_.-]{1,100}",expect): fail("invalid EndTest marker")
    root=Path(os.environ["RUSTUDIO_AGENT_WORKSPACE"]).absolute()
    if root==root.parent: fail("project root required")
    b=source(root,place); digest=hashlib.sha256(b).hexdigest()
    # This file is owner-managed: the editor/import endpoint never writes to the project root.
    policy=root/"test-trust.json"; st=ordinary(policy)
    if st.st_size>65536: fail("policy too large")
    trust=json.loads(policy.read_text(encoding="utf-8-sig"))
    if trust.get(place)!=digest: fail("place revision not trusted for execution; it was not run")
    exe=Path(os.environ["RUSTUDIO_AGENT_TEST_BINARY"])
    if not exe.is_absolute(): fail("absolute configured RuStudio executable required")
    ordinary(exe); exe=exe.resolve()
    setup={}
    if sys.platform=="linux": setup.update(preexec_fn=linux_setup(),start_new_session=True)
    elif sys.platform=="win32": windows_gate(exe)
    else: fail("no tested network restriction on this platform")
    with tempfile.TemporaryDirectory(prefix="rustudio-local-test-") as work:
        d=Path(work); staged=d/("input"+Path(place).suffix); staged.write_bytes(b)
        for n in ("profile","cache","tmp","data","config","runtime"): (d/n).mkdir(mode=0o700)
        e={k:os.environ[k] for k in ("SystemRoot","WINDIR","SystemDrive","LANG","LC_ALL") if k in os.environ}
        for k,n in {"HOME":"profile","USERPROFILE":"profile","APPDATA":"config","LOCALAPPDATA":"data","TMP":"tmp","TEMP":"tmp","TMPDIR":"tmp","XDG_RUNTIME_DIR":"runtime","XDG_CONFIG_HOME":"config","XDG_CACHE_HOME":"cache","XDG_DATA_HOME":"data","RUSTUDIO_CACHE_DIR":"cache","RUSTUDIO_SESSION_CACHE":"cache/session","RUSTUDIO_COOKIE_FILE":"profile/nonexistent","RUSTUDIO_MCP_SETTINGS":"profile/no-mcp.json","RUSTUDIO_MCP_SESSIONS":"profile/no-mcp"}.items(): e[k]=str(d/n)
        for k in ("RUSTUDIO_NO_KEYRING","RUSTUDIO_OFFLINE","RUSTUDIO_NO_STUDIO_FETCH","RUSTUDIO_NO_UPDATE_CHECK","RUSTUDIO_NO_ADDONS","RUSTUDIO_NO_PLUGINS","RUSTUDIO_DETERMINISTIC"):e[k]="1"
        e.update(private_profile(d))
        dst=d/"result.json"
        argv=[str(exe),str(staged),"--no-render","--no-ui","--play-multi",str(clients),"--play","--clients",str(clients),"--seconds",str(seconds),"--from-play","--fixed-dt","60hz","--no-addons","--no-plugins","--result",str(dst)]
        proc=subprocess.Popen(argv,cwd=d,env=e,stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,**setup)
        try:
            rc=proc.wait(timeout=max(90,seconds*4))
        finally:
            if proc.poll() is None:
                if sys.platform=="linux": os.killpg(proc.pid,signal.SIGKILL)
                else: proc.kill()
                proc.wait()
        if rc or not dst.is_file() or dst.stat().st_size>8*(1<<20): fail(f"test process failed; exit={rc}")
        v=json.loads(dst.read_bytes())
        out=[s.get("text","") for s in v.get("output",[]) if isinstance(s,dict)]
        witness=[s.split("  —  ")[0][:200] for s in out if re.match(r"^\[(Player\d+|Server)\] LOCAL_WITNESS_(CLIENT|SERVER) ",s)]
        stopped=any("Stopped after" in s and "DataModel" in s for s in out)
        started=any(f"1 server and {clients} client" in s for s in out)
        ok=(v.get("ended")=="EndTest" and v.get("end_test_value")==expect and v.get("errors")==0 and v.get("exit_code")==0 and v.get("toolbox",{}).get("signed_in") is False and started and stopped)
        if not ok: fail(f"test assertion failed: ended={v.get('ended')!r}, errors={v.get('errors')}, start={started}, stop={stopped}; no pass issued")
        return {"pass":True,"clients":clients,"sha256":digest,"ended":"EndTest","value":expect,"started":started,"stopped":stopped,"errors":v["errors"],"warnings":v.get("warnings"),"signed_in":False,"witness":witness}

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("place");p.add_argument("--clients",type=int,default=2);p.add_argument("--seconds",type=int,default=12);p.add_argument("--expect",required=True)
    a=p.parse_args()
    try: print(json.dumps(run(a.place,a.clients,a.seconds,a.expect),ensure_ascii=True))
    except (OSError,ValueError,TypeError,KeyError,AttributeError,subprocess.SubprocessError) as e:
        print(json.dumps({"error":str(e)},ensure_ascii=True),file=sys.stderr);sys.exit(1)
