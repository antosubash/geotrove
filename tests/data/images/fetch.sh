#!/usr/bin/env bash
# Downloads the sample photos listed in sources.csv, and checks that they are unchanged.
# The photos in private/ show real people and number plates, so they are never committed.
# Needs: curl, sha256sum, and uv or Python 3.
#
# Usage: tests/data/images/fetch.sh
set -euo pipefail

cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p private

python=(python3)
command -v python3 > /dev/null || python=(uv run --quiet --no-project python)

"${python[@]}" - > "$tmp/list" <<'PY'
import csv

for row in csv.DictReader(open("sources.csv", encoding="utf-8", newline="")):
    print(row["sha256"], row["open_images_id"], row["file"])
PY

while read -r sha id file; do
  if echo "$sha  $file" | sha256sum --status -c - 2> /dev/null; then continue; fi
  curl --fail --silent --show-error --location --retry 3 -o "$tmp/image" \
    "https://open-images-dataset.s3.amazonaws.com/validation/$id.jpg"
  echo "$sha  $tmp/image" | sha256sum --quiet -c -
  mv "$tmp/image" "$file"
  chmod 644 "$file"
  echo "Downloaded $file"
done < "$tmp/list"
