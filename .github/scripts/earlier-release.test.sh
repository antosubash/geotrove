#!/usr/bin/env bash
# Checks earlier-release.sh, in a repository of its own.
set -euo pipefail
script=$(cd "$(dirname "$0")" && pwd)/earlier-release.sh
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir"
git init --quiet
commit() {
  git -c user.name=t -c user.email=t@example.org -c commit.gpgsign=false commit --quiet --allow-empty -m "$1"
  git rev-parse HEAD
}
# release TAG COMMIT: a commit of its own on top, as the workflow makes it.
release() {
  git checkout --quiet --detach "$2"
  commit "$1" > /dev/null
  git tag "$1"
  git checkout --quiet --detach "$2"
}

failed=0
check() {
  local got
  got=$(bash "$script" "$2")
  if [ "$got" != "$1" ]; then
    echo "FAIL  $3: expected '$1', got '$got'"
    failed=1
  fi
}

a=$(commit a)
check '' "$a" 'no tags'
release v0.0.1 "$a"
check '0.0.1 ' "$a" 'the first release'
git checkout --quiet --detach "$a"
b=$(commit b)
check '' "$b" 'a commit that is not released'
release v0.0.2 "$b"
check '0.0.1 ' "$a" 'an older release, after a newer one'
check '0.0.2 v0.0.1' "$b" 'the newest release'

[ "$failed" = 0 ] && echo "earlier-release.sh: all checks passed"
exit "$failed"
