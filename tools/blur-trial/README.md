# Detection trial

Scripts that measured how well free models find faces and number plates, on 27 December 2026. The [image collections plan](../../docs/plans/image-collections.md#trial-results) gives the results. These scripts are a record of that trial. The app does not use them.

| File | Does |
| --- | --- |
| `pick.py` | picks and downloads 200 labelled photos from Open Images |
| `detect.py` | runs the small models over those photos and the sample photos |
| `more.py <name>` | runs one larger model over the same photos |
| `eval.py` | scores the small models |
| `combine.py` | compares all models and combinations of them |
| `sheet.py`, `sheet2.py` | draw what was covered, to judge by eye |
| `results.txt`, `results-small-models.txt` | what `combine.py` and `eval.py` printed; the lines that list each miss are left out |

`score` in `eval.py` counts a face or plate as found when at least half of it is covered, after each box grows by a tenth on every side.

`results.txt` shows OWLv2 at 0.05. `more.py` already drops its boxes below 0.08, so that is the real limit.

The times per photo were read from the runs and are not in the results files. The scripts did not score the DETR plate model, because its classes have no names.

## Run it again

The photos show real people and number plates. Keep them, and every picture made from them, out of the repository.

Work in an empty directory outside the repository. `$TRIAL` below is this folder. The trial used Python 3.13 and no graphics card. The larger models take several gigabytes of disk.

```sh
"$TRIAL/../../tests/data/images/fetch.sh"
uv venv venv && . venv/bin/activate
uv pip install numpy==2.5.5 pillow==13.0.0 opencv-python-headless==5.1.0.95 \
  onnx==1.24.0 onnxruntime==1.32.0 deface==1.5.0 rapidocr-onnxruntime==1.4.4 \
  rfdetr==1.14.1 torch==2.16.0 torchvision==0.29.2 transformers==5.27.1 \
  timm==1.0.32 scipy==1.18.1 huggingface-hub==2.8.0
mkdir -p data models out

curl -o data/boxes-val.csv https://storage.googleapis.com/openimages/v5/validation-annotations-bbox.csv
zoo=https://media.githubusercontent.com/media/opencv/opencv_zoo/main/models
curl -o models/face_detection_yunet_2023mar.onnx $zoo/face_detection_yunet/face_detection_yunet_2023mar.onnx
curl -o models/license_plate_detection_lpd_yunet_2023mar.onnx $zoo/license_plate_detection_yunet/license_plate_detection_lpd_yunet_2023mar.onnx
curl -o models/lpd_yunet.py https://raw.githubusercontent.com/opencv/opencv_zoo/main/models/license_plate_detection_yunet/lpd_yunet.py
curl -o models/rf-detr-base-coco.pth https://storage.googleapis.com/rfdetr/rf-detr-base-coco.pth

python "$TRIAL/pick.py"
python "$TRIAL/detect.py"
for name in scrfd10 scrfd34 yolo11 rtdetr yolos detr gdino owlv2; do
  python "$TRIAL/more.py" $name
done
python "$TRIAL/eval.py"
python "$TRIAL/combine.py"
```

`more.py` downloads its models from Hugging Face.

## Licences of the models

Only the licences named on the model cards were read. The terms of the photos each model was trained on are not checked.

| Model | Licence |
| --- | --- |
| Grounding DINO base, OWLv2 base, RT-DETRv2 plate model | Apache 2.0 |
| YuNet, CenterFace | MIT |
| LPD_YuNet, RF-DETR base, RapidOCR | Apache 2.0 |
| SCRFD | InsightFace allows its trained models for non-commercial research only |
| YOLO11x plate model | AGPL 3.0 |
| YOLOS and DETR plate models | not checked |
