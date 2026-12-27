#!/usr/bin/env bash
# Reads changed paths, one per line, and says which CI jobs they need.
# A path that no rule names needs every job, so a new kind of file is never skipped by accident.
set -euo pipefail

rust=false pages=false system=false
while IFS= read -r path; do
  case $path in
    # Git quotes unusual names. Do not guess what they are.
    \"*) rust=true pages=true system=true ;;
    # The first `*` also matches slashes, so this covers every folder.
    *.md | docs/* | LICENSE | .github/ISSUE_TEMPLATE/*) ;;
    # The Rust tests check that each page they expect has a file here.
    app/resources/js/pages/*) rust=true pages=true system=true ;;
    app/resources/js/* | app/resources/css/*) pages=true system=true ;;
    app/tests/*.rs | crates/*/tests/*.rs | services/*/tests/*) rust=true ;;
    app/*.rs | crates/*.rs | services/*.rs) rust=true system=true ;;
    # `npm run check` also looks at the format of these files.
    app/tests/access-matrix/*.json | app/tests/access-levels.json) rust=true pages=true ;;
    tests/e2e/*) system=true ;;
    *) rust=true pages=true system=true ;;
  esac
done

printf 'rust=%s\npages=%s\nsystem=%s\n' "$rust" "$pages" "$system"
