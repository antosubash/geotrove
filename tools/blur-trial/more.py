"""Run one extra model over all photos; writes out/more_<name>.json."""
import json, sys, time, numpy as np, cv2, torch
from PIL import Image
from huggingface_hub import hf_hub_download, snapshot_download
name = sys.argv[1]
paths = sorted(json.load(open("out/det.json"))["det"])
def hf(repo, f): return hf_hub_download(repo, f)

def load(p):
    return cv2.imread(p, cv2.IMREAD_COLOR | cv2.IMREAD_IGNORE_ORIENTATION)

if name.startswith("scrfd"):
    import onnxruntime as ort
    s = ort.InferenceSession(hf("RuteNL/SCRFD-face-detection-ONNX", {"scrfd10":"10g_bnkps.onnx","scrfd34":"34g_gnkps.onnx"}[name]), providers=["CPUExecutionProvider"])
    def run_at(im, side):
        k = side / max(im.shape[:2]); a = cv2.resize(im, None, fx=k, fy=k)
        H, W = ((side, side) if name == "scrfd34" else ((a.shape[0]+31)//32*32, (a.shape[1]+31)//32*32))
        c = np.zeros((H, W, 3), np.uint8); c[:a.shape[0], :a.shape[1]] = a
        x = cv2.dnn.blobFromImage(c, 1/128, (W, H), (127.5,)*3, swapRB=True)
        o = s.run(None, {s.get_inputs()[0].name: x})
        o = [t.reshape(-1, t.shape[-1]) for t in o]
        boxes = []
        for st in (8, 16, 32):
            n = (H//st)*(W//st)*2
            sc = next(t for t in o if t.shape == (n, 1))[:, 0]; bb = next(t for t in o if t.shape == (n, 4))
            yy, xx = np.mgrid[0:H//st, 0:W//st]; ctr = np.repeat(np.stack([xx, yy], -1).reshape(-1, 2)*st, 2, axis=0)
            for i in np.where(sc > 0.2)[0]:
                cx, cy = ctr[i]; l, t, r, b = bb[i]*st
                boxes.append([(cx-l)/k, (cy-t)/k, (cx+r)/k, (cy+b)/k, float(sc[i])])
        return boxes
    def det(p):
        im = load(p); b = run_at(im, 640) + ([] if name == "scrfd34" else run_at(im, 1280))
        if not b: return []
        keep = cv2.dnn.NMSBoxes([[x1,y1,x2-x1,y2-y1] for x1,y1,x2,y2,c in b], [c[-1] for c in b], 0.2, 0.4)
        return [["face", *map(float, b[i])] for i in np.array(keep).ravel()]
elif name == "yolo11":
    import onnxruntime as ort
    s = ort.InferenceSession(hf("morsetechlab/yolov11-license-plate-detection", "license-plate-finetune-v1x.onnx"), providers=["CPUExecutionProvider"])
    inp = s.get_inputs()[0]; print("input", inp.shape, flush=True)
    def det(p):
        im = load(p); side = inp.shape[2] if isinstance(inp.shape[2], int) else 1024
        k = side / max(im.shape[:2]); a = cv2.resize(im, None, fx=k, fy=k)
        c = np.full((side, side, 3), 114, np.uint8); c[:a.shape[0], :a.shape[1]] = a
        o = s.run(None, {inp.name: cv2.dnn.blobFromImage(c, 1/255, (side, side), swapRB=True)})[0][0]
        o = o[:, o[4] > 0.05]
        b = [[(cx-w/2)/k, (cy-h/2)/k, (cx+w/2)/k, (cy+h/2)/k, float(sc)] for cx,cy,w,h,sc in o.T]
        if not b: return []
        keep = cv2.dnn.NMSBoxes([[x1,y1,x2-x1,y2-y1] for x1,y1,x2,y2,c in b], [c[-1] for c in b], 0.05, 0.5)
        return [["plate", *map(float, b[i])] for i in np.array(keep).ravel()]
else:
    from transformers import AutoProcessor, AutoModelForZeroShotObjectDetection, AutoModelForObjectDetection, AutoImageProcessor
    closed = {"rtdetr":"justjuu/rtdetr-v2-license-plate-detection", "yolos":"nickmuchi/yolos-small-finetuned-license-plate-detection", "detr":"parkvision/license-plate-detection-detr"}
    if name in closed:
        repo = closed[name]
        pr = AutoImageProcessor.from_pretrained(repo); m = AutoModelForObjectDetection.from_pretrained(repo).eval()
        print(m.config.id2label, flush=True)
        def det(p):
            im = Image.open(p).convert("RGB")
            with torch.inference_mode(): o = m(**pr(images=im, return_tensors="pt"))
            r = pr.post_process_object_detection(o, threshold=0.05, target_sizes=[(im.height, im.width)])[0]
            return [["plate", *b, float(s)] for b, s, l in zip(r["boxes"].tolist(), r["scores"], r["labels"].tolist()) if "plate" in m.config.id2label[l].lower() or len(m.config.id2label) == 1]
    else:
        repo = {"gdino":"IDEA-Research/grounding-dino-base", "owlv2":"google/owlv2-base-patch16-ensemble"}[name]
        pr = AutoProcessor.from_pretrained(repo); m = AutoModelForZeroShotObjectDetection.from_pretrained(repo).eval()
        def one(im, words):
            text = ". ".join(words) + "." if name == "gdino" else [words]
            x = pr(images=im, text=text, return_tensors="pt")
            with torch.inference_mode(): o = m(**x)
            if name == "gdino":
                r = pr.post_process_grounded_object_detection(o, x.input_ids, threshold=0.15, text_threshold=0.15, target_sizes=[(im.height, im.width)])[0]
                return r["boxes"].tolist(), r["scores"].tolist()
            side = max(im.size)  # OWLv2 pads to a square
            r = pr.post_process_grounded_object_detection(o, threshold=0.08, target_sizes=[(side, side)])[0]
            return r["boxes"].tolist(), r["scores"].tolist()
        def det(p):
            im = Image.open(p).convert("RGB"); out = []
            for kind, word in (("face", "human face"), ("plate", "license plate")):
                if name == "owlv2" and kind == "face": word = "a human face"
                b, s = one(im, [word]); out += [[kind, *bb, float(ss)] for bb, ss in zip(b, s)]
            return out

res = {}; t = time.time()
for i, p in enumerate(paths):
    res[p] = det(p)
    if i % 25 == 24 or i == len(paths)-1:
        json.dump({"det":res, "sec": (time.time()-t)/len(res)}, open(f"out/more_{name}.json","w")); print(i+1, round((time.time()-t)/(i+1),2), flush=True)
