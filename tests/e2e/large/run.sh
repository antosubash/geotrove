#!/usr/bin/env bash
# Puts a large raster and a large vector file through a running `docker compose up -d --wait`:
# run.sh FOLDER, where FOLDER holds what `make.sh` made. It restarts the services to measure them,
# and adds an account and two datasets that stay, so run it only on a system of its own.
# Needs Node 22.18 or later. Settings for `docker compose` come from its usual variables.
set -euo pipefail

folder=$(realpath "${1:?Give the folder that make.sh filled}")
cd "$(dirname "$0")/../../.."

exec node --experimental-transform-types --disable-warning=ExperimentalWarning tests/e2e/large/run.mjs "$folder"
