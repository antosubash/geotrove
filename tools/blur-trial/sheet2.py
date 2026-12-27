from pathlib import Path
exec((Path(__file__).parent / "combine.py").read_text().split("TH = [")[0])
from PIL import Image, ImageDraw
cells=[]
for p in sorted(q for q in det if "/images/private/" in q):
    im=Image.open(p).convert("RGB"); g=ImageDraw.Draw(im)
    for kind,cfg,col in (("face",[("Grounding DINO",.2)],(255,0,255)),("plate",[("OWLv2",.05),("RT-DETRv2 plates",.7)],(0,255,255))):
        for n,t in cfg:
            for x1,y1,x2,y2,s in D[kind][n].get(p,[]):
                if s>=t: px,py=(x2-x1)*.1,(y2-y1)*.1; g.rectangle([x1-px,y1-py,x2+px,y2+py],fill=col)
    im.thumbnail((480,480)); c=Image.new("RGB",(480,500),"white"); c.paste(im,(0,20)); ImageDraw.Draw(c).text((4,4),p.split("/")[-1],fill="black"); cells.append(c)
s=Image.new("RGB",(1920,2500),"white")
for j,c in enumerate(cells): s.paste(c,((j%4)*480,(j//4)*500))
s.save("out/best.jpg",quality=88)
