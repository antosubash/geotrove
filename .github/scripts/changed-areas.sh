#!/usr/bin/env bash
# Reads changed paths (or `STATUS<TAB>PATH` lines from `git diff --name-status`), one per line,
# and says which CI jobs they need.
# A path that no rule names needs every job, so a new kind of file is never skipped by accident.
set -euo pipefail

rust=false pages=false system=false
while IFS= read -r line; do
  [ -z "$line" ] && continue
  status=''
  path=$line
  if [[ "$line" == *$'\t'* ]]; then
    status=${line%%$'\t'*}
    path=${line#*$'\t'}
  fi
  case $path in
    # Git quotes unusual names. Do not guess what they are.
    \"*) rust=true pages=true system=true ;;
    # The first `*` also matches slashes, so this covers every folder.
    *.md | docs/* | LICENSE | .github/ISSUE_TEMPLATE/*) ;;
    # The Rust tests only check that each page file exists, so editing an existing page needs no Rust run.
    app/resources/js/pages/*)
      if [ "$status" = M ]; then
        pages=true system=true
      else
        rust=true pages=true system=true
      fi
      ;;
    # The app draws small pictures of maps in the same colours and on the same outlines. Its tests compare them.
    app/resources/js/lib/basemaps.ts | app/resources/js/lib/layer-colour.ts | app/resources/js/assets/world.json)
      rust=true pages=true system=true
      ;;
    app/resources/js/* | app/resources/css/* | app/lang/*.json | app/public/* | app/package.json | app/package-lock.json | app/vite.config.ts | app/tsconfig.json | app/.npmrc)
      pages=true system=true
      ;;
    app/tests/*.rs | crates/*/tests/*.rs | services/*/tests/*) rust=true ;;
    app/*.rs | crates/*.rs | services/*.rs) rust=true system=true ;;
    # `npm run check` also looks at the format of these files.
    app/tests/access-matrix/*.json | app/tests/access-levels.json | app/tests/access-projects.json | app/tests/access-presentations.json | app/tests/access-assistants.json)
      rust=true pages=true
      ;;
    tests/e2e/*) system=true ;;
    *) rust=true pages=true system=true ;;
  esac
done

printf 'rust=%s\npages=%s\nsystem=%s\n' "$rust" "$pages" "$system"
