#!/usr/bin/env bash
# Lets more and more people use maps, the catalog and downloads of a running
# `docker compose up -d --wait` at once: load.sh FOLDER, where FOLDER holds what `make.sh` made.
# It adds accounts and public datasets that stay, and needs TRUSTED_PROXIES=* so that each guest can
# have an address of their own, so run it only on a system of its own, never on one that others use.
# Needs Node 22.18 or 24. PEOPLE sets the steps, such as "10,50,200", and STEP_SECONDS their length.
# Settings for `docker compose` come from its usual variables, and APP_URL as for run.sh.
set -euo pipefail

folder=$(realpath "${1:?Give the folder that make.sh filled}")
cd "$(dirname "$0")/../../.."

exec node --experimental-transform-types --disable-warning=ExperimentalWarning \
    --import ./tests/e2e/large/app-paths.mjs tests/e2e/large/load.mjs "$folder"
