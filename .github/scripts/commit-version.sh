#!/usr/bin/env bash
# commit-version.sh VERSION: sets the version and commits it, for the tag of the release. Every job
# that runs this on the same commit gets the same new commit, so the images can name the one that is
# tagged later. The commit is on no branch.
set -euo pipefail
version=$1

bash "$(dirname "$0")/set-version.sh" "$version"
date=$(git show -s --format=%cI HEAD)
GIT_AUTHOR_DATE=$date GIT_COMMITTER_DATE=$date git \
  -c user.name='github-actions[bot]' \
  -c user.email='41898282+github-actions[bot]@users.noreply.github.com' \
  -c commit.gpgsign=false \
  commit --quiet --message "Release $version" Cargo.toml Cargo.lock
