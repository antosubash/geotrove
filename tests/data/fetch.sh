#!/usr/bin/env bash
# Rebuilds the test datasets from their public sources.
# Tests use the committed files and never run this script.
# Needs: curl, GDAL 3.8+, uv.
#
# Usage: tests/data/fetch.sh [output directory]
set -euo pipefail

out=$(realpath -m "${1:-$(dirname "$0")}")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$out"

export GDAL_DISABLE_READDIR_ON_OPEN=EMPTY_DIR
export GDAL_PAM_ENABLED=NO

natural_earth=https://naturalearth.s3.amazonaws.com
dem=https://copernicus-dem-90m.s3.amazonaws.com/Copernicus_DSM_COG_30_N48_00_E015_00_DEM/Copernicus_DSM_COG_30_N48_00_E015_00_DEM.tif
worldcover=https://esa-worldcover.s3.eu-central-1.amazonaws.com/v200/2021/map/ESA_WorldCover_10m_2021_v200_N48E015_Map.tif
sentinel=https://sentinel-cogs.s3.us-west-2.amazonaws.com/sentinel-s2-l2a-cogs/33/U/WP/2023/6/S2A_33UWP_20230629_0_L2A
sst=https://noaa-cdr-sea-surface-temp-optimum-interpolation-pds.s3.amazonaws.com/data/v2.1/avhrr/202001/oisst-avhrr-v02r01.20200101.nc
stations=https://noaa-isd-pds.s3.amazonaws.com/isd-history.csv

get() { curl --fail --silent --show-error --location --retry 3 -o "$2" "$1"; }

# --- Rasters: small windows around Krems, Austria, with pixel values unchanged ---

tif=(-q -of GTiff -co COMPRESS=DEFLATE -co TILED=YES -co BLOCKXSIZE=256 -co BLOCKYSIZE=256)

gdal_translate "${tif[@]}" -co PREDICTOR=3 \
  -projwin 15.4 48.6 15.9 48.3 "/vsicurl/$dem" "$out/elevation-float32.tif"
gdal_translate "${tif[@]}" \
  -projwin 15.57 48.43 15.63 48.39 "/vsicurl/$worldcover" "$out/landcover-classes-uint8.tif"
gdal_translate "${tif[@]}" -co PREDICTOR=2 \
  -projwin 542000 5364000 547120 5358880 "/vsicurl/$sentinel/B04.tif" "$out/satellite-red-uint16.tif"
gdal_translate "${tif[@]}" -co PHOTOMETRIC=RGB \
  -projwin 542000 5364000 547120 5358880 "/vsicurl/$sentinel/TCI.tif" "$out/satellite-rgb-uint8.tif"
get "$sst" "$out/sea-surface-temperature.nc"

# --- Vectors ---

get "$natural_earth/110m_cultural/ne_110m_admin_0_countries.zip" "$out/countries.shp.zip"
get "$natural_earth/110m_cultural/ne_110m_populated_places_simple.zip" "$tmp/places.zip"
get "$natural_earth/110m_physical/ne_110m_rivers_lake_centerlines.zip" "$tmp/rivers.zip"

ogr2ogr -f GeoJSON -lco RFC7946=YES "$out/rivers.geojson" "/vsizip/$tmp/rivers.zip"

# Two layers, polygons and points, in the European grid EPSG:3035.
export OGR_CURRENT_DATE=2026-12-27T00:00:00.000Z
europe=(-t_srs EPSG:3035 -spat -11 35 32 71)
ogr2ogr -f GPKG "${europe[@]}" -nln countries -nlt PROMOTE_TO_MULTI \
  -where "CONTINENT = 'Europe' AND NAME NOT IN ('Russia', 'France')" \
  -select NAME,ISO_A3_EH,POP_EST "$out/europe.gpkg" "/vsizip/$out/countries.shp.zip"
ogr2ogr -f GPKG -update "${europe[@]}" -nln places \
  -select name,adm0name,pop_max "$out/europe.gpkg" "/vsizip/$tmp/places.zip"

uv run --quiet --no-project --with geopandas==1.1.1 --with pyarrow==21.0.0 \
  python - "$tmp/places.zip" "$out/places.parquet" <<'PY'
import sys
import geopandas

places = geopandas.read_file(sys.argv[1])
places[["name", "adm0name", "pop_max", "geometry"]].to_parquet(sys.argv[2], index=False)
PY

# The header and the Austrian rows, otherwise as published. A few stations in Australia and
# Antarctica also carry Austria's country code AU, so southern latitudes are left out.
get "$stations" "$tmp/stations.csv"
awk -F'","' 'NR == 1 || ($4 == "AU" && $7 > 0)' "$tmp/stations.csv" > "$out/weather-stations.csv"
