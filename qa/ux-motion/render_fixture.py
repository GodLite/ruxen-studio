"""Composite the actual vendored-egui mesh/atlas export; not a full app capture."""
import pathlib
import struct
import sys
import numpy as np
from PIL import Image, ImageDraw, ImageFont

def render(path):
    data = memoryview(path.read_bytes())
    off = 0
    def read(fmt):
        nonlocal off
        d = struct.unpack_from(fmt, data, off)
        off += struct.calcsize(fmt)
        return d[0] if len(d) == 1 else d
    assert bytes(data[:4]) == b"UIM1"
    off = 4
    w, h, tw, th = read("<4I")
    texture = np.frombuffer(data[off:off+tw*th*4], dtype=np.uint8).reshape(th,tw,4).astype(np.float32)/255
    off += tw*th*4
    image = np.zeros((h,w,4),np.float32)
    count = read("<I")
    for _ in range(count):
        clip = read("<4f")
        nv, ni = read("<2I")
        vertices = np.frombuffer(data[off:off+nv*20],dtype=[("pos","<f4",2),("uv","<f4",2),("rgba","u1",4)])
        off += nv*20
        indices = np.frombuffer(data[off:off+ni*4],dtype="<u4").reshape(-1,3)
        off += ni*4
        for ids in indices:
            v = vertices[ids]
            p = v["pos"]
            x0=max(0,int(np.floor(max(clip[0],p[:,0].min()))))
            y0=max(0,int(np.floor(max(clip[1],p[:,1].min()))))
            x1=min(w,int(np.ceil(min(clip[2],p[:,0].max()))))
            y1=min(h,int(np.ceil(min(clip[3],p[:,1].max()))))
            if x1<=x0 or y1<=y0: continue
            x,y=np.meshgrid(np.arange(x0,x1,dtype=np.float32)+.5,np.arange(y0,y1,dtype=np.float32)+.5)
            a,b,c=p
            det=(b[1]-c[1])*(a[0]-c[0])+(c[0]-b[0])*(a[1]-c[1])
            if abs(det)<1e-8: continue
            s=((b[1]-c[1])*(x-c[0])+(c[0]-b[0])*(y-c[1]))/det
            t=((c[1]-a[1])*(x-c[0])+(a[0]-c[0])*(y-c[1]))/det
            z=1-s-t
            inside=(s>=-1e-5)&(t>=-1e-5)&(z>=-1e-5)&(x>=clip[0])&(x<clip[2])&(y>=clip[1])&(y<clip[3])
            if not np.any(inside): continue
            weights=np.stack([s[inside],t[inside],z[inside]],axis=1)
            uv=weights @ v["uv"]
            colors=(weights @ (v["rgba"].astype(np.float32)/255))
            tx=np.clip(uv[:,0]*tw-.5,0,tw-1); ty=np.clip(uv[:,1]*th-.5,0,th-1)
            xx=np.floor(tx).astype(np.int32); yy=np.floor(ty).astype(np.int32)
            xq=np.minimum(xx+1,tw-1); yq=np.minimum(yy+1,th-1)
            fx=(tx-xx)[:,None]; fy=(ty-yy)[:,None]
            tex=(texture[yy,xx]*(1-fx)+texture[yy,xq]*fx)*(1-fy)+(texture[yq,xx]*(1-fx)+texture[yq,xq]*fx)*fy
            src=np.clip(colors*tex,0,1)
            dst=image[y0:y1,x0:x1]
            dst[inside]=src+dst[inside]*(1-src[:,3:4])
    assert off==len(data)
    rgba=np.clip(image*255+.5,0,255).astype(np.uint8)
    return Image.fromarray(rgba,"RGBA").convert("RGB")

def main(directory):
    directory=pathlib.Path(directory)
    specs=[
        ("stock-controls","Stock controls — fixed geometry"),
        ("motion-rest","Patched — resting state"),
        ("motion-0ms","Switch UI — 0 ms; active panel immediate"),
        ("motion-80ms","80 ms — moving accent, hover settling"),
        ("motion-180ms","180 ms — settled, no new repaint"),
    ]
    imgs=[]
    for stem,label in specs:
        img=render(directory/(stem+".mesh"))
        img.save(directory/(stem+".png"))
        imgs.append((label,img))
    sheet=Image.new("RGB",(800,5*210+72),(18,20,25))
    draw=ImageDraw.Draw(sheet)
    try: font=ImageFont.truetype("DejaVuSans.ttf",15); title=ImageFont.truetype("DejaVuSans-Bold.ttf",20)
    except OSError: font=title=ImageFont.load_default()
    draw.text((20,12),"RUXEN / RUSTUDIO — EDITOR MOTION R01",font=title,fill=(245,246,250))
    draw.text((20,40),"Actual vendored egui fixture, CPU mesh composite; not a full native app capture.",font=font,fill=(167,174,186))
    for i,(label,img) in enumerate(imgs):
        top=62+i*210
        draw.text((20,top+8),label,font=font,fill=(180,192,218))
        sheet.paste(img,(20,top+28))
    sheet.save(directory/"motion-proof.png")

if __name__=="__main__":
    main(sys.argv[1])
