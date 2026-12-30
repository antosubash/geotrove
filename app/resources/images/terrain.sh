#!/usr/bin/env bash
# Makes terrain.webp, the picture behind the start page, from the terrain height in tests/data. Needs GDAL, and
# Python with Pillow.
set -euo pipefail
cd "$(dirname "$0")"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

gdalwarp -q -t_srs EPSG:32633 -tr 25 25 -r cubicspline ../../../tests/data/elevation-float32.tif "$work/metres.tif"
# Warped, the edges are empty, so a frame is cut off.
gdal_translate -q -srcwin 40 60 1410 1220 "$work/metres.tif" "$work/height.tif"
printf '%s\n' '180 116 163 137' '230 150 187 146' '320 214 208 156' '430 222 184 128' '540 201 150 100' '700 171 116 78' > "$work/colours"
gdaldem color-relief -q "$work/height.tif" "$work/colours" "$work/colour.tif"
gdaldem hillshade -q -z 2.5 -multidirectional "$work/height.tif" "$work/shade.tif"
python3 - "$work" <<'PYTHON'
import sys
from PIL import Image, ImageChops

work = sys.argv[1]
shade = Image.open(f"{work}/shade.tif").convert("L").point(lambda light: min(255, int(115 + light * 0.77)))
colour = Image.open(f"{work}/colour.tif").convert("RGB")
both = ImageChops.multiply(colour, Image.merge("RGB", [shade] * 3))
# The outermost points have no shade.
both.crop((1, 1, both.width - 1, both.height - 1)).save("terrain.webp", quality=72, method=6)
PYTHON
