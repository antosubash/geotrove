import json, sys
from PIL import Image, ImageDraw
det=json.load(open("out/det.json"))["det"]
paths=sorted(p for p in det if "/images/" in p)
cells=[]
for p in paths:
    d=det[p]; im=Image.open(p).convert("RGB"); g=ImageDraw.Draw(im)
    sel=lambda n,t:[b for k in n for b in d[k] if b[4]>=t]
    def fill(b, col):
        x1,y1,x2,y2=b[:4]; px,py=(x2-x1)*.1,(y2-y1)*.1
        g.rectangle([x1-px,y1-py,x2+px,y2+py],fill=col)
    f=lambda b:(b[2]-b[0])<=.3*d["w"] and (b[2]-b[0])*(b[3]-b[1])<=.03*d["w"]*d["h"]
    for b in sel(["yunet","yunet2","center","center2"],.5): fill(b,(255,0,255))
    for b in [x for x in sel(["text"],0)+sel(["lpd","lpd_crop"],.5) if f(x)]: fill(b,(0,255,255))
    im.thumbnail((480,480)); c=Image.new("RGB",(480,500),"white"); c.paste(im,(0,20)); ImageDraw.Draw(c).text((4,4),p.split("/")[-1],fill="black"); cells.append(c)
for i in range(0,len(cells),12):
    s=Image.new("RGB",(1920,1500),"white")
    for j,c in enumerate(cells[i:i+12]): s.paste(c,((j%4)*480,(j//4)*500))
    s.save(f"out/sheet{i//12}.jpg",quality=88)
