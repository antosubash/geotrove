#!/usr/bin/env bash
# Hands a file of each format to the converter of a running `docker compose up -d --wait`, as the worker will.
set -euo pipefail
cd "$(dirname "$0")/../.."

failed=0
in_worker() { docker compose exec -T convert-worker sh -c "$1"; }

# Names the kind, the file, its name in `source/`, the output and, where the kind does not say it, the format.
convert() {
    local folder="/scratch/e2e-$3/1" result order="{\"kind\":\"$1\"${5:+,\"format\":\"$5\"}}"
    in_worker "rm -rf /scratch/e2e-$3 && mkdir -p $folder/source"
    in_worker "cat > $folder/source/$3" <"$2"
    in_worker "touch $folder/go && echo '$order' > $folder/new && mv $folder/new $folder/job.json"
    in_worker "for i in \$(seq 120); do [ -e $folder/stopped ] && break; sleep 0.5; done"
    result=$(in_worker "cat $folder/result.json && [ -s $folder/work/$4 ] && rm -r /scratch/e2e-$3" || true)
    if [[ "$result" == *'"ok":true'* ]]; then echo "ok    $2"; else echo "FAIL  $2: $result"; failed=1; fi
}

convert raster tests/data/elevation-float32.tif source.tif raster.tif
convert vector tests/data/europe.gpkg source.gpkg vector.pmtiles
convert vector tests/data/countries.shp.zip source.zip vector.pmtiles shapefile
convert vector tests/data/rivers.geojson source.geojson vector.pmtiles geojson
# These two go through the converter's own reader, which runs in a sandbox inside the container.
convert vector tests/data/weather-stations.csv source.csv vector.pmtiles csv
convert vector tests/data/places.parquet source.parquet vector.pmtiles parquet

exit "$failed"
