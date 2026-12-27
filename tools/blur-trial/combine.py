import json, glob, itertools, numpy as np, hashlib
from pathlib import Path
exec((Path(__file__).parent / "eval.py").read_text().split("F = {")[0])   # det, marks(), mask()
ev_paths = sorted(p for p in det if "/eval/" in p)
A = ev_paths[0::2]; B = ev_paths[1::2]; S = sorted(p for p in det if "/images/" in p)
D = {}   # D[kind][detector][path] = [[x1,y1,x2,y2,score]]
def add(kind, name, p, b): D.setdefault(kind,{}).setdefault(name,{}).setdefault(p,[]).extend(b)
for p,d in det.items():
    for n,k in (("YuNet","yunet"),("YuNet 2x","yunet2"),("CenterFace","center"),("CenterFace 2x","center2")): add("face",n,p,d[k])
    add("plate","LPD_YuNet",p,d["lpd"]+d["lpd_crop"]); add("plate","Text on vehicles",p,[b[:4]+[1.0] for b in d["text"]])
names = {"scrfd10":"SCRFD 10G","scrfd34":"SCRFD 34G","yolo11":"YOLO11x plates","rtdetr":"RT-DETRv2 plates","yolos":"YOLOS plates","detr":"DETR plates","gdino":"Grounding DINO","owlv2":"OWLv2"}
for f in glob.glob("out/more_*.json"):
    n = names[f.split("more_")[1][:-5]]; r = json.load(open(f))["det"]
    if len(r) != len(det): print("incomplete", n, len(r)); continue
    for p,bs in r.items():
        for kind in ("face","plate"):
            b = [x[1:] for x in bs if x[0]==kind]
            if any(x[0]==kind for q in r.values() for x in q) if False else True: add(kind,n,p,b)
for kind in D:
    D[kind] = {n:v for n,v in D[kind].items() if any(v.values())}
for kind in D:     # drop boxes too large to be what they claim
    for n,v in D[kind].items():
        for p,bs in v.items():
            d = det[p]; wh = d["w"]*d["h"]
            v[p] = [b for b in bs if (((b[2]-b[0])<=.3*d["w"] and (b[2]-b[0])*(b[3]-b[1])<=.03*wh) if n in ("LPD_YuNet","Text on vehicles") else (b[2]-b[0])*(b[3]-b[1])<=.3*wh)] if kind=="plate" else [b for b in bs if (b[2]-b[0])*(b[3]-b[1])<=.6*wh]
MK = {}
for p,d in det.items():
    for k,x1,y1,x2,y2,g,dep in marks(p):
        if g or dep: continue
        a,b,c,e = int(x1*d["w"]),int(y1*d["h"]),int(x2*d["w"]),int(y2*d["h"])
        if c>a and e>b: MK.setdefault((k,p),[]).append((a,b,c,e))
def run(kind, cfg, paths, detail=False):
    hit=tot=0; area=0; small=[0,0]; extra=0
    for p in paths:
        d=det[p]; boxes=[b[:4] for n,th in cfg for b in D[kind][n].get(p,[]) if b[4]>=th]
        m=mask(d,boxes); area+=m.mean()
        for a,b,c,e in MK.get((kind,p),[]):
            ok = m[b:e,a:c].mean()>=.5; tot+=1; hit+=ok
            if min(c-a,e-b) < (32 if kind=="face" else 24): small[0]+=ok; small[1]+=1
        if detail:
            al=[x for x in marks(p) if x[0]==kind]
            extra+=sum(1 for x1,y1,x2,y2 in boxes if not any(q[1]<=(x1+x2)/2/d["w"]<=q[3] and q[2]<=(y1+y2)/2/d["h"]<=q[4] for q in al))
    return (hit, tot, area/len(paths), small, extra/len(paths))
TH = [.05,.1,.15,.2,.25,.3,.4,.5,.6,.7,.8,.9]
def ths(n): return [1.0] if n=="Text on vehicles" else TH
def show(label, kind, cfg, paths):
    h,t,a,s,x = run(kind,cfg,paths,True)
    print(f"  {label:34s} {h}/{t}={h/t:4.0%}  small {s[0]}/{s[1]}  covers {a:5.1%}  unmarked/img {x:.2f}")
for kind, budgets in (("face",(.06,.08,.12)),("plate",(.02,.04,.08))):
    print("====", kind, "single detectors, best threshold under each cover budget, all 200 photos")
    for n in D[kind]:
        for bud in budgets:
            c=[(run(kind,[(n,t)],ev_paths),t) for t in ths(n)]
            c=[(r[0],t) for r,t in c if r[2]<=bud]
            if c:
                h,t=max(c); show(f"{n} @{t} (<= {bud:.0%})",kind,[(n,t)],ev_paths)
            else: print(f"  {n} none under {bud:.0%}")
    print("====", kind, "combinations chosen on half A, scored on half B")
    for bud in budgets:
        cfg=[]; best=(0,0)
        while len(cfg)<5:
            cand=[]
            for n in D[kind]:
                if any(n==m for m,_ in cfg): continue
                for t in ths(n):
                    r=run(kind,cfg+[(n,t)],A)
                    if r[2]<=bud and r[0]>best[0]: cand.append((r[0],-r[2],n,t))
            if not cand: break
            h,a,n,t=max(cand); cfg.append((n,t)); best=(h,-a)
        print(f" budget {bud:.0%}:", cfg)
        show("half A (chosen on)",kind,cfg,A); show("half B (not seen)",kind,cfg,B); show("all 200",kind,cfg,ev_paths); show("our 28 samples",kind,cfg,S)
    print("==== everything at 0.3")
    show("all",kind,[(n,1.0 if n=="Text on vehicles" else .3) for n in D[kind]],ev_paths)
    show("all",kind,[(n,1.0 if n=="Text on vehicles" else .1) for n in D[kind]],ev_paths)
