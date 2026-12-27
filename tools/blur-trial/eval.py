import json, csv, numpy as np
from pathlib import Path
HERE = Path(__file__).resolve().parent
SAMPLES = HERE.parents[1] / "tests/data/images"
from PIL import Image
det = json.load(open("out/det.json"))["det"]
ev = json.load(open("data/eval.json"))
sm = {}
for r in csv.DictReader(open(SAMPLES / "boxes.csv")):
    sm.setdefault(r["file"], []).append((r["kind"],float(r["x_min"]),float(r["y_min"]),float(r["x_max"]),float(r["y_max"]),int(r["is_group"]),int(r["is_depiction"])))
def marks(path):
    if "/eval/" in path: return ev[path.split("/")[-1][:-4]]
    return sm.get(path.split("/images/")[1], [])
def sel(d, names, th):
    return [b[:4] for n in names for b in d[n] if b[4] >= th]
def mask(d, boxes, pad=0.1):
    m = np.zeros((d["h"], d["w"]), bool)
    for x1,y1,x2,y2 in boxes:
        px,py=(x2-x1)*pad,(y2-y1)*pad
        m[max(0,int(y1-py)):max(0,int(y2+py)+1), max(0,int(x1-px)):max(0,int(x2+px)+1)] = True
    return m
def score(kind, cfg, subset="eval", pad=0.1):
    tot={}; hit={}; extra=0; area=[]; n=0
    for p,d in det.items():
        if (subset=="eval") != ("/eval/" in p): continue
        boxes = [b for names,th in cfg for b in sel(d,names,th)]
        m = mask(d, boxes, pad); n+=1; area.append(m.mean())
        mk = [x for x in marks(p) if x[0]==kind]
        for k,x1,y1,x2,y2,g,dep in mk:
            if g or dep: continue
            a,b,c,e = int(x1*d["w"]),int(y1*d["h"]),int(x2*d["w"]),int(y2*d["h"])
            if c<=a or e<=b: continue
            size = min(c-a, e-b)
            bk = ("<16px" if size<16 else "16-32px" if size<32 else ">=32px") if kind=="face" else ("<12px" if size<12 else "12-24px" if size<24 else ">=24px")
            for key in ("all",bk):
                tot[key]=tot.get(key,0)+1
                hit[key]=hit.get(key,0)+ (m[b:e,a:c].mean()>=0.5)
        for x1,y1,x2,y2 in boxes:
            u=((x1+x2)/2/d["w"], (y1+y2)/2/d["h"])
            if not any(x[1]<=u[0]<=x[3] and x[2]<=u[1]<=x[4] for x in mk): extra+=1
    return " ".join(f"{k} {hit[k]}/{tot[k]}={hit[k]/tot[k]:.0%}" for k in sorted(tot, key=lambda k:(k!='all',k))), f"unmarked/img {extra/n:.2f}  covered {np.mean(area):.1%}"
F = {"yunet":["yunet"], "yunet+2x":["yunet","yunet2"], "center":["center"], "center+2x":["center","center2"], "all4":["yunet","yunet2","center","center2"]}
for th in (0.3,0.5,0.7):
    for k,v in F.items(): print("FACE",th,k,*score("face",[(v,th)]), sep=" | ")
for k,cfg in {"lpd":[(["lpd"],.5)], "lpd low":[(["lpd","lpd_crop"],.3)], "text-on-vehicle":[(["text"],0)], "text+lpd":[(["text"],0),(["lpd","lpd_crop"],.3)]}.items():
    print("PLATE",k,*score("plate",cfg), sep=" | ")

print("--- filtered")
def small(d, maxw, maxa):
    f=lambda b:(b[2]-b[0])<=maxw*d["w"] and (b[2]-b[0])*(b[3]-b[1])<=maxa*d["w"]*d["h"]
    for n in ("lpd","lpd_crop","text"): d[n+"_f"]=[b for b in d[n] if f(b)]
    d["veh"]=[b[:4]+[b[4]] for b in d["objs"] if b[5] in ("car","motorcycle","bus","truck")]
for d in det.values(): small(d,.3,.03)
for k,cfg in {"lpd .3 size-limited":[(["lpd_f","lpd_crop_f"],.3)], "lpd .5 size-limited":[(["lpd_f","lpd_crop_f"],.5)],"text+lpd.3 limited":[(["text_f"],0),(["lpd_f","lpd_crop_f"],.3)],"text+lpd.5 limited":[(["text_f"],0),(["lpd_f","lpd_crop_f"],.5)],"text+lpd.8 limited":[(["text_f"],0),(["lpd_f","lpd_crop_f"],.8)],"whole vehicles":[(["veh"],.3)]}.items():
    print("PLATE",k,*score("plate",cfg), sep=" | ")
# unsure flags: does a flag point at the images where a marked face or plate was missed?
def flags(p,d):
    persons=[b for b in d["objs"] if b[5]=="person" and (b[3]-b[1])>=60]
    faces=sel(d,["yunet","yunet2","center","center2"],.5)
    nof=sum(1 for q in persons if not any(q[0]<=(f[0]+f[2])/2<=q[2] and q[1]<=(f[1]+f[3])/2<=q[3] for f in faces))
    low=[b for n in ("yunet","center") for b in d[n] if .3<=b[4]<.6]
    veh=[b for b in d["objs"] if b[5] in ("car","motorcycle","bus","truck") and b[2]-b[0]>=60]
    pl=sel(d,["text_f"],0)+sel(d,["lpd_f","lpd_crop_f"],.5)
    nop=sum(1 for q in veh if not any(q[0]<=(f[0]+f[2])/2<=q[2] and q[1]<=(f[1]+f[3])/2<=q[3] for f in pl))
    return {"person without face":nof>0,"low score":len(low)>0,"vehicle without plate":nop>0}
cnt={}; fl={}; n=0; miss={"face":0,"plate":0}
for p,d in det.items():
    if "/eval/" not in p: continue
    n+=1; f=flags(p,d)
    for k,v in f.items(): cnt[k]=cnt.get(k,0)+v
    for kind,cfg,want in [("face",[["yunet","yunet2","center","center2"],.5],("person without face","low score")),("plate",None,("vehicle without plate",))]:
        boxes = sel(d,cfg[0],cfg[1]) if cfg else sel(d,["text_f"],0)+sel(d,["lpd_f","lpd_crop_f"],.5)
        m=mask(d,boxes)
        bad=any(m[int(y1*d["h"]):int(y2*d["h"])+1,int(x1*d["w"]):int(x2*d["w"])+1].mean()<.5 for k,x1,y1,x2,y2,g,dep in marks(p) if k==kind and not g and not dep)
        if bad:
            miss[kind]+=1; fl[kind]=fl.get(kind,0)+any(f[w] for w in want)
print("images",n,"flag rates",cnt,"images with a miss",miss,"of which flagged",fl, "any flag", sum(any(flags(p,d).values()) for p,d in det.items() if "/eval/" in p))
print("--- sample")
print("FACE", *score("face",[(["yunet","yunet2","center","center2"],.5)],"sample"), sep=" | ")
for d in det.values(): small(d,.3,.03)
print("PLATE", *score("plate",[(["text_f"],0),(["lpd_f","lpd_crop_f"],.5)],"sample"), sep=" | ")
for p,d in det.items():
    if "/images/" not in p: continue
    for kind,b in (("face",sel(d,["yunet","yunet2","center","center2"],.5)),("plate",sel(d,["text_f"],0)+sel(d,["lpd_f","lpd_crop_f"],.5))):
        m=mask(d,b)
        for k,x1,y1,x2,y2,g,dep in marks(p):
            if k==kind and not g and not dep and m[int(y1*d["h"]):int(y2*d["h"])+1,int(x1*d["w"]):int(x2*d["w"])+1].mean()<.5: print("miss",kind,p.split("/")[-1],round(x1,2),round(y1,2), f"{(x2-x1)*d['w']:.0f}x{(y2-y1)*d['h']:.0f}px")
