import json, time, glob, sys, os
import numpy as np, cv2
from PIL import Image, ImageOps
from deface.centerface import CenterFace
from rapidocr_onnxruntime import RapidOCR
from rfdetr import RFDETRBase
from pathlib import Path
HERE = Path(__file__).resolve().parent
SAMPLES = HERE.parents[1] / "tests/data/images"
sys.path.insert(0, "models")  # lpd_yunet.py is downloaded next to the models
from lpd_yunet import LPD_YuNet

yunet = cv2.FaceDetectorYN.create("models/face_detection_yunet_2023mar.onnx", "", (320,320), 0.3, 0.3, 5000)
center = CenterFace(in_shape=None, backend="onnxrt")
lpd = LPD_YuNet("models/license_plate_detection_lpd_yunet_2023mar.onnx", [320,240], 0.3, 0.3)
ocr = RapidOCR()
detr = RFDETRBase(pretrain_weights=os.path.abspath("models/rf-detr-base-coco.pth"))
VEH = {"car","motorcycle","bus","truck"}
times = {}
def timed(k, f):
    t = time.perf_counter(); r = f(); times[k] = times.get(k,0) + time.perf_counter()-t; return r

def f_yunet(im, s):
    a = cv2.resize(im, None, fx=s, fy=s) if s != 1 else im
    yunet.setInputSize((a.shape[1], a.shape[0]))
    d = yunet.detect(a)[1]
    return [] if d is None else [[x/s, y/s, (x+w)/s, (y+h)/s, float(r[-1])] for r in d for x,y,w,h in [map(float, r[:4])]]

def f_center(im, s):
    a = cv2.resize(im, None, fx=s, fy=s) if s != 1 else im
    d, _ = center(cv2.cvtColor(a, cv2.COLOR_BGR2RGB), threshold=0.2)
    return [[float(x1)/s, float(y1)/s, float(x2)/s, float(y2)/s, float(c)] for x1,y1,x2,y2,c in d]

def f_lpd(im, ox=0, oy=0, W=640):
    h, w = im.shape[:2]; s = min(W/w, W/h)
    nw, nh = W, W*3//4
    s = min(nw/w, nh/h)
    a = cv2.resize(im, (max(1,int(w*s)), max(1,int(h*s))))
    canvas = np.zeros((nh,nw,3), np.uint8); canvas[:a.shape[0], :a.shape[1]] = a
    lpd.setInputSize([nw,nh])
    out = []
    for r in lpd.infer(canvas):
        p = r[:8].reshape(4,2)/s
        out.append([float(p[:,0].min())+ox, float(p[:,1].min())+oy, float(p[:,0].max())+ox, float(p[:,1].max())+oy, float(r[-1])])
    return out

def crops(im, objs):
    H, W = im.shape[:2]
    for x1,y1,x2,y2,c,name in objs:
        if name not in VEH: continue
        px, py = (x2-x1)*.05, (y2-y1)*.05
        a,b,cc,d = int(max(0,x1-px)), int(max(0,y1-py)), int(min(W,x2+px)), int(min(H,y2+py))
        if cc-a >= 12 and d-b >= 12: yield a,b,im[b:d, a:cc]

def f_text(crop, ox, oy):
    s = max(1.0, 640/max(crop.shape[:2]))
    a = cv2.resize(crop, None, fx=s, fy=s) if s > 1 else crop
    res, _ = ocr(a, use_det=True, use_cls=False, use_rec=False)
    out = []
    for q in res or []:
        p = np.array(q, dtype=float)/s
        out.append([p[:,0].min()+ox, p[:,1].min()+oy, p[:,0].max()+ox, p[:,1].max()+oy, 1.0])
    return [[float(v) for v in o] for o in out]

def run(path):
    im = cv2.imread(path, cv2.IMREAD_COLOR | cv2.IMREAD_IGNORE_ORIENTATION)
    H, W = im.shape[:2]
    r = {"w":W, "h":H}
    r["yunet"] = timed("yunet", lambda: f_yunet(im,1))
    r["yunet2"] = timed("yunet2", lambda: f_yunet(im,2))
    r["center"] = timed("center", lambda: f_center(im,1))
    r["center2"] = timed("center2", lambda: f_center(im,2))
    def objs():
        d = detr.predict(Image.fromarray(im[:,:,::-1].copy()), threshold=0.3)
        names = d.data.get("class_name")
        return [[*map(float,b), float(c), str(n)] for b,c,n in zip(d.xyxy, d.confidence, names)]
    r["objs"] = timed("rfdetr", objs)
    r["lpd"] = timed("lpd", lambda: f_lpd(im))
    r["lpd_crop"] = timed("lpd_crop", lambda: [b for a,y,c in crops(im, r["objs"]) for b in f_lpd(c,a,y)])
    r["text"] = timed("text", lambda: [b for a,y,c in crops(im, r["objs"]) for b in f_text(c,a,y)])
    return r

out = {}
for name, pat in [("sample", f"{SAMPLES}/**/*.jpg"), ("eval", os.path.abspath("data/eval") + "/*.jpg")]:
    for f in sorted(glob.glob(pat, recursive=True)):
        out[f] = run(f)
    print(name, len(out), flush=True)
json.dump({"det":out, "times":times, "n":len(out)}, open("out/det.json","w"))
print({k: round(v/len(out),3) for k,v in times.items()})
