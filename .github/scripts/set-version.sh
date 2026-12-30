#!/usr/bin/env bash
# set-version.sh VERSION: writes the version of a release into a checkout. The repository itself holds
# 0.0.0, which stands for a build that is no release. The help page and `geotrove --version` show it.
set -euo pipefail
version=$1

# Also run on Windows, where lines end in a carriage return, and on macOS, whose sed differs.
awk -v v="$version" '
  /^version = "0\.0\.0"/ { $0 = "version = \"" v "\""; found++ }
  { print }
  END { exit found != 1 }
' Cargo.toml > Cargo.toml.new || { echo "Cargo.toml holds no version 0.0.0 to replace" >&2; exit 1; }
mv Cargo.toml.new Cargo.toml

# The lock file too, because a release builds with `--locked`.
awk -v v="$version" '
  /^name = "geotrove/ { ours = 1 }
  ours && /^version = / { $0 = "version = \"" v "\""; ours = 0 }
  { print }
' Cargo.lock > Cargo.lock.new
mv Cargo.lock.new Cargo.lock
