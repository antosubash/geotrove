#!/usr/bin/env bash
# next-version.sh patch|minor|major|custom [VERSION]: reads the tags of the releases so far, one per
# line, and prints the version of the next one. The first release has no tag to follow.
# `next-version.sh latest` prints the tag of the newest release, or nothing.
set -euo pipefail

bump=${1:-} custom=${2:-}
number='(0|[1-9][0-9]*)'
latest=$({ grep -E "^v$number\.$number\.$number\$" || true; } | sed 's/^v//' | sort -V | tail -n1)
if [ "$bump" = latest ]; then
  echo "${latest:+v$latest}"
  exit
fi
latest=${latest:-0.0.0}
IFS=. read -r major minor patch <<< "$latest"

refuse() {
  echo "$1" >&2
  exit 1
}

[ "$bump" = custom ] || [ -z "$custom" ] || refuse "Choose custom to type a version"
case $bump in
  patch) echo "$major.$minor.$((patch + 1))" ;;
  minor) echo "$major.$((minor + 1)).0" ;;
  major) echo "$((major + 1)).0.0" ;;
  custom)
    [[ $custom =~ ^$number\.$number\.$number$ ]] || refuse "Give a version such as 0.1.0"
    [ "$custom" != "$latest" ] && [ "$(printf '%s\n' "$latest" "$custom" | sort -V | tail -n1)" = "$custom" ] ||
      refuse "Give a version higher than $latest"
    echo "$custom"
    ;;
  *) refuse "Choose patch, minor, major or custom" ;;
esac
