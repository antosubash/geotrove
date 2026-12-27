import csv, random, sys, urllib.request, concurrent.futures as cf, os, json
FACE, PLATE = "/m/0dzct", "/m/01jfm_"
b = {}
for r in csv.DictReader(open("data/boxes-val.csv")):
    if r["LabelName"] in (FACE, PLATE):
        b.setdefault(r["ImageID"], []).append(("face" if r["LabelName"]==FACE else "plate",
          float(r["XMin"]),float(r["YMin"]),float(r["XMax"]),float(r["YMax"]), int(r["IsGroupOf"]), int(r["IsDepiction"])))
real = lambda i,k: any(x[0]==k and not x[5] and not x[6] for x in b[i])
rng = random.Random(1)
plates = sorted(i for i in b if real(i,"plate")); faces = sorted(i for i in b if real(i,"face") and not real(i,"plate"))
print(len(plates), len(faces))
pick = rng.sample(plates, min(100,len(plates))) + rng.sample(faces, 100)
os.makedirs("data/eval", exist_ok=True)
def get(i): urllib.request.urlretrieve(f"https://open-images-dataset.s3.amazonaws.com/validation/{i}.jpg", f"data/eval/{i}.jpg")
with cf.ThreadPoolExecutor(8) as ex: list(ex.map(get, pick))
json.dump({i:b[i] for i in pick}, open("data/eval.json","w"))
print(len(pick))
