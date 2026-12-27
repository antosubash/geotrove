#!/usr/bin/env bash
# Makes a raster and a vector file of about the given size: make.sh SIZE_GB [FOLDER]
# Needs GDAL and three times the size on the disk.
set -euo pipefail

size=${1:?Give the size in GB, such as 1 or 0.1}
folder=$(realpath -m "${2:-large-files}")
data=$(realpath "$(dirname "$0")/../../data")
mkdir -p "$folder"
cd "$folder"

# Real heights, drawn larger. Uncompressed, with 4 bytes per pixel, like much research data.
# Whole blocks of 256 pixels, as padding would push the file over the size, which is also the upload limit.
read -r width height < <(awk -v bytes="${size}e9" \
    'BEGIN { w = sqrt(bytes / 4 * 600 / 360); print int(w / 256) * 256, int(w * 0.6 / 256) * 256 }')
gdal_translate -q -r cubic -outsize "$width" "$height" -co TILED=YES -co BIGTIFF=IF_SAFER \
    "$data/elevation-float32.tif" raster.tif

# Fields side by side across Europe, each with 40 corners and a few facts: about 940 bytes in a GeoPackage.
fields() {
    awk -v bytes="${size}e9" 'BEGIN {
        print "WKT;number;name;area"
        side = int(sqrt(bytes / 940)); pi = atan2(0, -1)
        for (k = 0; k < 40; k++) { x[k] = 0.48 * cos(k * pi / 20) * 30 / side; y[k] = 0.48 * sin(k * pi / 20) * 20 / side }
        for (row = 0; row < side; row++) for (column = 0; column < side; column++) {
            east = -5 + column * 30 / side; north = 38 + row * 20 / side
            printf "POLYGON (("
            for (k = 0; k <= 40; k++) printf "%s%.7f %.7f", k ? "," : "", east + x[k % 40], north + y[k % 40]
            printf "));%d;field %d in row %d;%.3f\n", row * side + column, column, row, (column % 97) * 1.25
        }
    }'
}
fields >vector.csv
rm -f vector.gpkg
ogr2ogr -f GPKG -nln fields -a_srs EPSG:4326 -gt 100000 -oo AUTODETECT_TYPE=YES -oo SEPARATOR=SEMICOLON \
    -oo KEEP_GEOM_COLUMNS=NO vector.gpkg vector.csv
rm vector.csv

ls -l raster.tif vector.gpkg
