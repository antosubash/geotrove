#!/usr/bin/env bash
# Hands two files to the converter of a running `docker compose up -d --wait`, as the worker will.
set -euo pipefail
cd "$(dirname "$0")/../.."

failed=0
in_worker() { docker compose exec -T convert-worker sh -c "$1"; }

# Names the kind, the file, its name in `source/` and the output.
convert() {
    local folder="/scratch/e2e-$1/1" result
    in_worker "rm -rf /scratch/e2e-$1 && mkdir -p $folder/source"
    in_worker "cat > $folder/source/$3" <"$2"
    in_worker "touch $folder/go && echo '{\"kind\":\"$1\"}' > $folder/new && mv $folder/new $folder/job.json"
    in_worker "for i in \$(seq 120); do [ -e $folder/stopped ] && break; sleep 0.5; done"
    result=$(in_worker "cat $folder/result.json && [ -s $folder/work/$4 ] && rm -r /scratch/e2e-$1" || true)
    if [[ "$result" == *'"ok":true'* ]]; then echo "ok    $2"; else echo "FAIL  $2: $result"; failed=1; fi
}

convert raster tests/data/elevation-float32.tif source.tif raster.tif
convert vector tests/data/europe.gpkg source.gpkg vector.pmtiles

exit "$failed"
