"""Makes what the converter needs to find faces and number plates.

    python export.py OUTPUT

It downloads the models that `models.json` names, and turns each into an ONNX file, which runs without Python. The words
that the models look for are fixed here, so their text half runs once, now, and is left out of the files.

Every file takes one photo and gives `scores`, one row for each place and one column for each thing, and `boxes`: the
middle, width and height of each place, from 0 to 1.
"""

import hashlib
import json
import shutil
import sys
from pathlib import Path

import onnxruntime
import torch
from huggingface_hub import snapshot_download
from transformers import AutoModelForObjectDetection, AutoModelForZeroShotObjectDetection, AutoTokenizer
from transformers.modeling_outputs import BaseModelOutput
from transformers.models.grounding_dino import modeling_grounding_dino as grounding_dino

# `src/reader/finder.rs` knows the order.
FACE = "human face."
THINGS = ["license plate", "a person", "a car", "a truck", "a bus", "a motorcycle"]


class Faces(torch.nn.Module):
    """Grounding DINO, which takes photos of any size whose sides are multiples of 32, and at least 416."""

    def __init__(self, folder):
        super().__init__()
        self.model = AutoModelForZeroShotObjectDetection.from_pretrained(folder).eval()
        text = AutoTokenizer.from_pretrained(folder)(FACE, return_tensors="pt")
        for name, value in text.items():
            self.register_buffer(name, value)
        seen = {}
        backbone = self.model.model.text_backbone
        hook = backbone.register_forward_hook(lambda _module, _input, output: seen.update(text=output[0]))
        with torch.no_grad():
            self.model(pixel_values=torch.zeros(1, 3, 320, 320), **text)
        hook.remove()
        self.model.model.text_backbone = Constant(seen["text"])
        # It looks for special words in a way that ONNX does not have, and always finds the same.
        masks = grounding_dino.generate_masks_with_special_tokens_and_transfer_map(
            text["input_ids"], self.model.model.special_tokens
        )
        grounding_dino.generate_masks_with_special_tokens_and_transfer_map = lambda *_args, **_kwargs: masks
        # The export would keep the sizes of the example photo here, and then look in the wrong places in others.
        as_tensor = torch.as_tensor
        torch.as_tensor = lambda data, **kwargs: (
            torch.stack([torch.stack([as_tensor(side) for side in size]) for size in data])
            if isinstance(data, list) and torch.jit.is_tracing()
            else as_tensor(data, **kwargs)
        )

    def forward(self, photo):
        found = self.model(
            pixel_values=photo,
            input_ids=self.input_ids,
            token_type_ids=self.token_type_ids,
            attention_mask=self.attention_mask,
        )
        return found.logits[0].sigmoid().amax(-1, keepdim=True), found.pred_boxes[0]


class Constant(torch.nn.Module):
    def __init__(self, value):
        super().__init__()
        self.register_buffer("value", value)

    def forward(self, *_args, **_kwargs):
        return BaseModelOutput(last_hidden_state=self.value)


class Things(torch.nn.Module):
    """OWLv2, which takes photos of 960 by 960."""

    def __init__(self, folder):
        super().__init__()
        self.model = AutoModelForZeroShotObjectDetection.from_pretrained(folder).eval()
        text = AutoTokenizer.from_pretrained(folder)(THINGS, padding="max_length", max_length=16, return_tensors="pt")
        with torch.no_grad():
            words = self.model.owlv2.get_text_features(**text)
            words = getattr(words, "pooler_output", words)
        self.register_buffer("words", (words / words.norm(dim=-1, keepdim=True)).unsqueeze(0))
        del self.model.owlv2.text_model

    def forward(self, photo):
        features = self.model.owlv2.vision_model(pixel_values=photo).last_hidden_state
        features = self.model.owlv2.vision_model.post_layernorm(features)
        # As in `image_text_embedder` of the original: the first token, which stands for the whole photo, joins the others.
        features = self.model.layer_norm(features[:, 1:] * features[:, :1])
        side = self.model.config.vision_config.image_size // self.model.config.vision_config.patch_size
        logits, _ = self.model.class_predictor(features, self.words, None)
        boxes = self.model.box_predictor(features, features.reshape(1, side, side, -1))
        return logits[0].sigmoid(), boxes[0]


class Plates(torch.nn.Module):
    """RT-DETRv2, which takes photos of 640 by 640."""

    def __init__(self, folder):
        super().__init__()
        self.model = AutoModelForObjectDetection.from_pretrained(folder).eval()

    def forward(self, photo):
        found = self.model(pixel_values=photo)
        return found.logits[0].sigmoid().amax(-1, keepdim=True), found.pred_boxes[0]


def download(model):
    folder = Path(
        snapshot_download(
            model["name"], revision=model["version"], allow_patterns=["*.json", "*.txt", "model.safetensors"]
        )
    )
    with (folder / "model.safetensors").open("rb") as weights:
        found = hashlib.file_digest(weights, "sha256").hexdigest()
    if found != model["sha256"]:
        raise SystemExit(f"{model['name']} is not the file that was tried out: {found}")
    return folder


def main():
    here, output = Path(__file__).parent, Path(sys.argv[1])
    output.mkdir(parents=True, exist_ok=True)
    # The class, and the height and width of the example photo.
    kinds = {
        "faces.onnx": (Faces, 800, 1088),
        "things.onnx": (Things, 960, 960),
        "plates.onnx": (Plates, 640, 640),
    }
    for model in json.loads((here / "models.json").read_text()):
        kind, height, width = kinds[model["file"]]
        torch.onnx.export(
            kind(download(model)),
            torch.rand(1, 3, height, width),
            output / model["file"],
            input_names=["photo"],
            output_names=["scores", "boxes"],
            dynamic_axes={"photo": {2: "height", 3: "width"}} if kind is Faces else {},
            opset_version=17,
            # The newer exporter cannot follow Grounding DINO.
            dynamo=False,
        )
    for name in ["models.json", "NOTICE"]:
        shutil.copy(here / name, output)
    runtime = Path(onnxruntime.__file__).parent
    shutil.copy(next(runtime.glob("capi/libonnxruntime.so.*")), output / "libonnxruntime.so")
    shutil.copy(runtime / "LICENSE", output / "LICENSE.onnxruntime")
    shutil.copy(runtime / "ThirdPartyNotices.txt", output / "ThirdPartyNotices.onnxruntime.txt")


main()
