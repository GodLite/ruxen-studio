#!/usr/bin/env python3
"""Public, synthetic regression. No published assets, authentication or network.
Usage: python verify_glb.py /absolute/path/to/agent_local(core example).
Fixture uses only self-authored triangles and 2x2 checker data."""
from pathlib import Path
import base64,binascii,hashlib,json,os,struct,subprocess,sys,tempfile,zlib,xml.etree.ElementTree as ET
def png(color):
 def chunk(a,b):return struct.pack(">I",len(b))+a+b+struct.pack(">I",binascii.crc32(a+b)&0xffffffff)
 return b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",2,2,8,2,0,0,0))+chunk(b"IDAT",zlib.compress((b"\x00"+bytes(color)*2)*2))+chunk(b"IEND",b"")
def glb():
 blob=bytearray();views=[]
 def add(x):
  blob.extend(b"\0"*((-len(blob))%4));v=len(views);views.append({"buffer":0,"byteOffset":len(blob),"byteLength":len(x)});blob.extend(x);return v
 pos=add(struct.pack("<9f",0,0,0,.28,0,0,0,.56,0));uv=add(struct.pack("<6f",0,0,1,0,0,1));raw=[png([186,153,142]),png([128,128,255]),png([255,117,43])];ims=[{"bufferView":add(x),"mimeType":"image/png"} for x in raw]
 primitive={"mode":4,"attributes":{"POSITION":0,"TEXCOORD_0":1},"material":0}
 d={"asset":{"version":"2.0"},"buffers":[{"byteLength":len(blob)}],"bufferViews":views,"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],"meshes":[{"name":"Sample","primitives":[primitive,primitive]}],"accessors":[{"bufferView":pos,"componentType":5126,"type":"VEC3","count":3,"min":[0,0,0],"max":[.28,.56,0]},{"bufferView":uv,"componentType":5126,"type":"VEC2","count":3}],"images":ims,"textures":[{"source":i} for i in range(3)],"materials":[{"pbrMetallicRoughness":{"baseColorTexture":{"index":0},"metallicRoughnessTexture":{"index":2}},"normalTexture":{"index":1}}]}
 j=json.dumps(d,separators=(",",":")).encode();j+=b" "*((-len(j))%4);blob+=b"\0"*((-len(blob))%4);return struct.pack("<4sII",b"glTF",2,28+len(j)+len(blob))+struct.pack("<I4s",len(j),b"JSON")+j+struct.pack("<I4s",len(blob),b"BIN\0")+blob,raw
def main():
 core=str(Path(sys.argv[1]).resolve()); fixture=Path(__file__).parent/"fixtures/two_clients.rbxlx"
 with tempfile.TemporaryDirectory(prefix="rustudio-glb-regression-")as tmp:
  r=Path(tmp);p=r/"places";a=r/"assets";p.mkdir();a.mkdir();(r/"scripts").mkdir()
  payload,imgs=glb();(a/"Sample.glb").write_bytes(payload);before=fixture.read_bytes();(p/"base.rbxlx").write_bytes(before)
  def run(*args,ok=True):
   z=subprocess.run([core,*args],capture_output=True,env=dict(os.environ,RUSTUDIO_AGENT_WORKSPACE=str(r)),timeout=60)
   if (z.returncode==0)!=ok:raise RuntimeError((args,z.stderr[-800:]))
   return json.loads(z.stdout if ok else z.stderr)
  src="ServerScriptService/ServerWitness";initial=run("source-info","base.rbxlx",src)
  run("import-at","base.rbxlx","Sample.glb","2","3","4","result.rbxlx")
  result=run("asset-proof","result.rbxlx","Sample")
  assert result["pivot_studs"]==[2,3,4] and len(result["mesh_parts"])==len(result["surfaces"])==2
  for part in result["mesh_parts"]:
   assert max(abs(x-y)for x,y in zip(part["size"],[1,2,.001]))<1e-4
   assert max(abs(x-y)for x,y in zip(part["center"],[2.5,4,4]))<1e-4
   geom=result["payloads"][part["links"]["MeshId"]];assert geom["triangles"]==1 and geom["uvs"]==3
  sa=result["surfaces"][0]["links"];assert {"ColorMap","NormalMap","MetalnessMap","RoughnessMap"}<=set(sa)
  data={i.findtext("./Properties/string[@name='Name']"):base64.b64decode(i.findtext("./Properties/BinaryString[@name='Value']"))for i in ET.parse(p/"result.rbxlx").iter("Item") if i.get("class")=="BinaryStringValue"}
  assert data[sa["ColorMap"]]==imgs[0] and data[sa["NormalMap"]]==imgs[1]
  assert run("source-info","result.rbxlx",src)==initial and (p/"base.rbxlx").read_bytes()==before
  run("import-at","base.rbxlx","Sample.glb","2","3","4","result.rbxlx",ok=False)
  print(json.dumps({"pass":True,"fresh_process_readback":True,"pivot_studs":result["pivot_studs"],"mesh_parts":2,"triangle_instances":2,"payloads":len(result["payloads"]),"source_preserved":True}))
if __name__=="__main__":main()
