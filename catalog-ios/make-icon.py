"""Opaque 1024px Nightwell Catalog icon: monochrome N with catalogue lines."""
import math, struct, zlib, json
from pathlib import Path
size=1024
root=Path(__file__).parent/"Catalog"/"Assets.xcassets"
target=root/"AppIcon.appiconset"
target.mkdir(parents=True,exist_ok=True)
(root/"Contents.json").write_text(json.dumps({"info":{"author":"xcode","version":1}}))
(target/"Contents.json").write_text(json.dumps({"images":[{"filename":"Icon.png","idiom":"universal","platform":"ios","size":"1024x1024"}],"info":{"author":"xcode","version":1}}))
def line(x,y,a,b,c,d):
    dx,dy=c-a,d-b
    t=max(0,min(1,((x-a)*dx+(y-b)*dy)/(dx*dx+dy*dy)))
    return math.hypot(x-a-t*dx,y-b-t*dy)
def stroke(distance,r):
    return max(0,min(1,(r-distance)*size))
raw=bytearray()
for j in range(size):
    raw.append(0)
    y=(j+.5)/size
    for i in range(size):
        x=(i+.5)/size
        glow=max(0,1-math.hypot(x-.45,y-.36)/.72)
        v=12+24*glow*glow
        n=min(line(x,y,.26,.61,.26,.26),line(x,y,.26,.26,.59,.61),line(x,y,.59,.61,.59,.26))
        n_alpha=stroke(n,.043)
        marks=min(line(x,y,.32,.76,.74,.76),line(x,y,.32,.68,.74,.68))
        lines_alpha=stroke(marks,.013)
        v=int(min(255,v+(239-v)*n_alpha+(155-v)*lines_alpha*(1-n_alpha)))
        raw.extend((v,v,v))
def chunk(tag,payload):
    return struct.pack(">I",len(payload))+tag+payload+struct.pack(">I",zlib.crc32(tag+payload)&0xffffffff)
(target/"Icon.png").write_bytes(b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">2I5B",size,size,8,2,0,0,0))+chunk(b"IDAT",zlib.compress(raw,6))+chunk(b"IEND",b""))
