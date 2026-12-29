"""Independent, synthetic skin-parity fixture. Standard library only, glTF 2.0."""
import json, struct, hashlib, pathlib, math
from collections import Counter
ROOT=pathlib.Path(__file__).resolve().parent
def sha(data): return hashlib.sha256(data).hexdigest()
def save(name,data):
    if isinstance(data,str): data=data.encode('utf-8')
    with (ROOT/name).open('xb') as f: f.write(data)
def js(x): return json.dumps(x,separators=(',',':'),ensure_ascii=True).encode()
def pad(data,c=b'\0'): return data+c*((-len(data))%4)
buf=bytearray(); views=[]; ac=[]
def acc(rows,fmt,typ,component,mm=False,target=None):
    rows=[tuple(row) for row in rows]; n=len(rows[0]); blob=b''.join(struct.pack('<'+fmt*n,*row) for row in rows)
    buf.extend(b'\0'*((-len(buf))%4)); v={'buffer':0,'byteOffset':len(buf),'byteLength':len(blob)}
    if target: v['target']=target
    vi=len(views);views.append(v);buf.extend(blob); a={'bufferView':vi,'componentType':component,'count':len(rows),'type':typ}
    if mm: a.update(min=[min(r[i] for r in rows) for i in range(n)],max=[max(r[i] for r in rows) for i in range(n)])
    ac.append(a);return len(ac)-1
def at(j): return (0.,0.,0.) if j==0 else (((j-1)%13)*.25, 0., ((j-1)//13)*.25)
nodes=[{'name':'Root','children':list(range(1,54))}]+[{'name':('ZeroLeaf' if j==53 else f'Joint{j:02}'),'translation':list(at(j))} for j in range(1,54)]
nodes.append({'name':'RigMesh','mesh':0,'skin':0})
ibm=[]
for j in range(54):
    x,y,z=at(j); ibm.append([1,0,0,0,0,1,0,0,0,0,1,0,-x,-y,-z,1])
bind=acc(ibm,'f','MAT4',5126)
prims=[]
for st,en in ((1,27),(27,53)):
    P=[];N=[];J=[];W=[];UV=[]
    for j in range(st,en):
        x,y,z=at(j)
        for k,(dx,dz) in enumerate(((0,0),(0,.1),(.1,0))):
            P.append((x+dx,y,z+dz)); N.append((0,1,0));UV.append(((0,0),(0,1),(1,0))[k])
            mixed=j==26 and k==2
            J.append((j,27 if mixed else 0,0,0));W.append((.5,.5,0,0) if mixed else (1,0,0,0))
    attrs={'POSITION':acc(P,'f','VEC3',5126,True,34962),'NORMAL':acc(N,'f','VEC3',5126,target=34962),'TEXCOORD_0':acc(UV,'f','VEC2',5126,target=34962),'JOINTS_0':acc(J,'B','VEC4',5121,target=34962),'WEIGHTS_0':acc(W,'f','VEC4',5126,target=34962)}
    prims.append({'attributes':attrs,'indices':acc([(n,) for n in range(len(P))],'H','SCALAR',5123,target=34963),'material':len(prims),'mode':4})
x,_,z=at(27); times=acc([(0,),(1,)],'f','SCALAR',5126,True); trans=acc([(x,0,z),(x,.2,z)],'f','VEC3',5126)
model={'asset':{'version':'2.0','generator':'Independent Studio parity fixture R01'},'scene':0,'scenes':[{'nodes':[0,54]}],'nodes':nodes,'meshes':[{'name':'RigMesh','primitives':prims}],'skins':[{'name':'SharedRig','joints':list(range(54)),'inverseBindMatrices':bind,'skeleton':0}],'materials':[{'name':n,'pbrMetallicRoughness':{'baseColorFactor':col,'metallicFactor':0,'roughnessFactor':1}} for n,col in [('A',[0.8,0.2,0.1,1]),('B',[0.1,0.3,0.8,1])]],'animations':[{'name':'Joint27_Up','samplers':[{'input':times,'output':trans,'interpolation':'LINEAR'}],'channels':[{'sampler':0,'target':{'node':27,'path':'translation'}}]}],'buffers':[{'byteLength':len(buf)}],'bufferViews':views,'accessors':ac}
jb=pad(js(model),b' ');bb=pad(bytes(buf));file=struct.pack('<4sII',b'glTF',2,28+len(jb)+len(bb))+struct.pack('<I4s',len(jb),b'JSON')+jb+struct.pack('<I4s',len(bb),b'BIN\0')+bb
save('Rig54.glb',file)
# Independent read-back: no reliance on builder arrays.
data=(ROOT/'Rig54.glb').read_bytes();magic,version,size=struct.unpack_from('<4sII',data);assert magic==b'glTF' and version==2 and size==len(data)
nj,tag=struct.unpack_from('<I4s',data,12);assert tag==b'JSON';g=json.loads(data[20:20+nj]);nb,tag=struct.unpack_from('<I4s',data,20+nj);assert tag==b'BIN\0';binary=data[28+nj:];assert len(binary)==nb
def read(ix):
    a=g['accessors'][ix];v=g['bufferViews'][a['bufferView']]; comps={'SCALAR':1,'VEC2':2,'VEC3':3,'VEC4':4,'MAT4':16}[a['type']]; f='<'+{5121:'B',5123:'H',5126:'f'}[a['componentType']]*comps;s=struct.calcsize(f); assert a['count']*s==v['byteLength'];return [struct.unpack_from(f,binary,v['byteOffset']+i*s) for i in range(a['count'])]
rig=g['skins'][0];assert len(set(rig['joints']))==54;ibs=read(rig['inverseBindMatrices']);assert len(ibs)==54
for j,b in enumerate(ibs):
    p=g['nodes'][rig['joints'][j]].get('translation',[0,0,0]);assert all(abs(p[k]+b[12+k])<1e-6 for k in range(3))
a=g['animations'][0];s=a['samplers'][0];assert a['channels'][0]['target']=={'node':27,'path':'translation'};assert read(s['input'])==[(0.,),(1.,)];v0,v1=read(s['output']);dy=(v1[1]-v0[1])/2
stats=[];dy_all=[]
for prim in g['meshes'][0]['primitives']:
    q=prim['attributes'];pos=read(q['POSITION']);jsi=read(q['JOINTS_0']);ws=read(q['WEIGHTS_0']);indices=read(prim['indices']); assert len(indices)%3==0 and set(i for i, in indices)==set(range(len(pos)));assert len(pos)==len(jsi)==len(ws)
    used=set()
    for row,w in zip(jsi,ws):
        assert abs(sum(w)-1)<1e-6 and min(w)>=0
        used.update(j for j,weight in zip(row,w) if weight>0)
        dy_all.append(sum(dy*weight for j,weight in zip(row,w) if rig['joints'][j]==27))
    stats.append({'triangles':len(indices)//3,'uniqueWeightedJoints':len(used)})
hist=dict(Counter(round(x,6) for x in dy_all));assert stats==[{'triangles':26,'uniqueWeightedJoints':27},{'triangles':26,'uniqueWeightedJoints':26}];assert hist=={0.0:152,0.05:1,0.1:3}
receipt={'sha256':sha(data),'bytes':len(data),'authoredSource':'entirely synthetic, two-material triangles; no game content','topology':'54 joints: root, 52 weighted leaves, 1 intentionally zero-weight leaf','primitiveStats':stats,'metersDeltaYHistogramAtHalfSecond':hist,'toleranceMeters':1e-5,'counts':'52 triangles, 156 vertices, 1 animation; this is a fixture check, not a Studio test'}
save('Rig54-receipt.json',json.dumps(receipt,indent=2,sort_keys=True)); print(json.dumps(receipt,ensure_ascii=True))
