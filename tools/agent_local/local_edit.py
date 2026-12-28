#!/usr/bin/env python3
"""Portable, copy-only RBXLX editing for stock RuStudio. JSON output; never executes Luau."""
import argparse, collections, copy, hashlib, json, os, re, secrets, stat, sys, tempfile
import xml.etree.ElementTree as ET
from pathlib import Path
M=1<<20
def fail(s): raise ValueError(s)
def valid_name(n, ends):
    if (not re.fullmatch(r"[\w][\w .-]{0,88}",n) or n[-1] in ". " or
        n.split(".")[0].upper() in {"CON","PRN","AUX","NUL",*(f"{p}{i}" for p in ("LPT","COM") for i in range(10))} or
        Path(n).suffix.lower() not in ends): fail("invalid local file name or extension")

def ordinary(path, dir=False):
    st=path.lstat()
    if getattr(st,"st_file_attributes",0)&0x400 or not (stat.S_ISDIR if dir else stat.S_ISREG)(st.st_mode): fail("not an ordinary project entry")
    return st
def group(root,name):
    ordinary(root,True)
    p=root.resolve()/name
    ordinary(p,True)
    if p.resolve().parent!=root.resolve(): fail("outside project")
    return p
def read(p,n,ext,cap):
    valid_name(n,ext);f=p/n;st=ordinary(f)
    if not 0<st.st_size<=cap or f.resolve().parent!=p: fail("input outside path or size limit")
    with f.open("rb") as h:b=h.read(cap+1)
    if len(b)!=st.st_size:fail("input changed during read")
    return b
def parse(b):
    # Reject the entire declaration syntax; no DTDs/entities/XInclude or implicit external IO.
    if re.search(br"<!\s*(?:DOCTYPE|ENTITY)\b",b,re.I) or b'\x00' in b or b'XInclude' in b:fail("unsupported XML declarations, encoding or include")
    b.decode("utf-8-sig")
    r=ET.fromstring(b)
    if r.tag!="roblox" or r.get("version")!="4": fail("not Roblox XML v4")
    count=0; stack=[(r,0)]
    while stack:
        node,depth=stack.pop();count+=1
        if depth>180 or count>350000: fail("XML complexity limit")
        stack.extend((v,depth+1) for v in node)
    return r
def name(i):
    n=i.find("./Properties/string[@name='Name']")
    return (n.text or "") if n is not None else i.get("class","")
def path(r,s):
    if len(s)>1000: fail("long instance path")
    for step in s.split("/"):
        if step in ("",".",".."): fail("invalid instance path")
        v=[i for i in r.findall("Item") if name(i)==step]
        if len(v)!=1:fail("target missing or ambiguous: "+step)
        r=v[0]
    return r
def save(p,n,r):
    valid_name(n,[".rbxlx"]);dest=p/n
    if os.path.lexists(dest):fail("destination exists; previous revisions are never replaced")
    b=ET.tostring(r,encoding="utf-8",xml_declaration=True)
    if len(b)>64*M: fail("new revision exceeds size limit")
    parse(b)
    f=tempfile.NamedTemporaryFile(prefix=".agent-",dir=p,delete=False)
    try:
        with f: f.write(b); f.flush();os.fsync(f.fileno())
        os.link(f.name,dest)  # Atomic no-overwrite publication on NTFS/ext4.
    finally:os.unlink(f.name)
    return {"file":n,"bytes":len(b),"sha256":hashlib.sha256(b).hexdigest(),"mode":"new-copy"}
def source(i):
    if i.get("class") not in {"Script","LocalScript","ModuleScript"}: fail("not a supported script")
    nodes=[v for v in i.findall("./Properties/*") if v.get("name")=="Source" and v.tag in ("ProtectedString","string")]
    if len(nodes)!=1 or len(nodes[0]):fail("unsupported source representation")
    return nodes[0]
def go(root,a):
    root=root.absolute()
    if root==root.parent:fail("private project folder required")
    p=group(root,"places")
    b=read(p,a.place,[".rbxlx"],32*M);r=parse(b)
    if a.op=="inspect":
        return {"sha256":hashlib.sha256(b).hexdigest(),"classes":dict(collections.Counter(i.get("class") for i in r.iter("Item")))}
    if a.op=="find":
        obj=path(r,a.path)
        return {"path":a.path,"class":obj.get("class"),"children":[{"name":name(j),"class":j.get("class")} for j in obj.findall("Item")[:200]],"total_children":len(obj.findall("Item"))}
    if a.op=="import":
        asset=parse(read(group(root,"assets"),a.asset,[".rbxmx"],8*M))
        if not asset.findall("Item") or any(n.tag not in ("Item","External","Meta") for n in asset): fail("only self-contained model XML is supported")
        # Narrow passive geometry subset, not imported code, linked packages or unknown active classes.
        allowed={"Model","Folder","Part","WedgePart","CornerWedgePart","TrussPart","MeshPart","SpecialMesh","BlockMesh","CylinderMesh","Attachment","Weld","WeldConstraint","Decal","Texture","SurfaceAppearance","Color3Value","Vector3Value","ObjectValue","NumberValue","IntValue","BoolValue","StringValue","CFrameValue"}
        nodes=list(asset.iter("Item"))
        if len(nodes)>10000 or any(i.get("class") not in allowed for i in nodes):fail("asset must consist of passive supported geometry")
        # XML-only portable import must not introduce network/file dependencies.
        # Old/new serializers use url/uri elements or strings for these properties.
        uriprops={"meshid","meshcontent","textureid","texturecontent","texture","soundid","soundcontent","image","colorMap".lower(),"metalnessmap","normalmap","roughnessmap","alphamap","emissivemaskcontent","linkedsource"}
        for n in asset.iter():
            if n.tag in ("uri","url","ContentId","Content") or n.get("name","").lower() in uriprops:
                if any(t.strip() for t in n.itertext()):fail("external mesh/texture/content URI not allowed in portable passive model")
        refs={i.get("referent") for i in r.iter("Item") if i.get("referent")}
        mapping={}
        for i in nodes:
            old=i.get("referent")
            if old:
                if old=="null" or old in mapping: fail("invalid or duplicate model referent")
                while True:
                    new="RBX"+secrets.token_hex(16).upper()
                    if new not in refs: break
                refs.add(new);mapping[old]=new;i.set("referent",new)
        for ref in asset.iter("Ref"):
            old=(ref.text or "").strip()
            if old=="null":continue
            if old not in mapping: fail("external model referent")
            ref.text=mapping[old]
        if any(True for _ in asset.iter("SharedString")): fail("shared-string tables need the native importer")
        target=path(r,"Workspace")
        if target.get("class")!="Workspace": fail("expected Workspace")
        existing={name(j) for j in target.findall("Item")};added=[]
        for j in asset.findall("Item"):
            nm=name(j)
            if not nm or nm in existing: fail("ambiguous or duplicate root name")
            existing.add(nm);target.append(copy.deepcopy(j));added.append(nm)
        return {**save(p,a.output,r),"inserted":added}
    s=source(path(r,a.path));v=(s.text or "").encode("utf-8");digest=hashlib.sha256(v).hexdigest()
    if a.op=="source-info":return {"path":a.path,"bytes":len(v),"sha256":digest}
    if os.environ.get("RUSTUDIO_AGENT_EDIT_SCRIPTS")!="1" or a.expected!=digest: fail("editing not enabled or source changed")
    new=read(group(root,"scripts"),a.script,[".lua",".luau"],M).decode("utf-8");s.text=new
    return save(p,a.output,r)
if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__);sub=p.add_subparsers(dest='op',required=True)
    for op,names in {"inspect":["place"],"find":["place","path"],"import":["place","asset","output"],"source-info":["place","path"],"set-source":["place","path","expected","script","output"]}.items():
        subp=sub.add_parser(op)
        for nm in names:subp.add_argument(nm)
    a=p.parse_args()
    try: print(json.dumps(go(Path(os.environ["RUSTUDIO_AGENT_WORKSPACE"]),a),ensure_ascii=True))
    except (OSError,ValueError,TypeError,KeyError,AttributeError,ET.ParseError) as e:
        print(json.dumps({"error":str(e)},ensure_ascii=True),file=sys.stderr);sys.exit(1)
