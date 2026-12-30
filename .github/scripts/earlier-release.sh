#!/usr/bin/env bash
# earlier-release.sh COMMIT: prints the version that was tagged from this commit and the tag of the
# release before it, such as "0.0.2 v0.0.1", or nothing. Needs the release tags and their parents.
# The tag of a release is a commit of its own on top of the one that it was built from.
set -euo pipefail
commit=$1

tags=$(git tag --list 'v*' | grep -E '^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$' | sort -V || true)
found='' previous=''
before=''
for tag in $tags; do
  if [ "$(git rev-parse --verify --quiet "$tag^" || true)" = "$commit" ]; then
    found=${tag#v} previous=$before
  fi
  before=$tag
done
[ -z "$found" ] || echo "$found $previous"
