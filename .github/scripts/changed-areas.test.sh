#!/usr/bin/env bash
# Tests changed-areas.sh. Each case is the jobs that must run, then the changed paths.
set -euo pipefail
cd "$(dirname "$0")"

failed=0
check() {
  local want=$1 got
  shift
  got=$(printf '%s\n' "$@" | bash ./changed-areas.sh | sed -n 's/=true$//p' | paste -sd ' ')
  if [ "$got" != "$want" ]; then
    echo "$*: wanted '$want', got '$got'"
    failed=1
  fi
}

check '' README.md docs/design.md app/.agents/skills/queues-and-workflows/SKILL.md LICENSE .github/ISSUE_TEMPLATE/work.md
check 'rust pages system' docs/design.md Cargo.lock
check 'rust pages system' .github/workflows/ci.yml
check 'rust pages system' app/package-lock.json
check 'rust pages system' some/new/file
check 'rust pages system' tests/data/rivers.geojson
check 'rust pages system' '"docs/caf\303\251.md"'
check 'rust pages system' app/resources/js/pages/Welcome.tsx
check 'pages system' app/resources/js/lib/uploader.ts app/resources/css/app.css
check 'rust pages system' app/resources/views/app.html
check 'rust system' app/src/main.rs docs/design.md
check 'rust system' app/database/migrations/0001_01_01_000000_create_users_table.rs
check 'rust' app/tests/uploads.rs crates/tiles/tests/raster.rs services/convert/tests/fixtures/make.sh
check 'rust pages' app/tests/access-matrix/api.json app/tests/access_matrix.rs
check 'rust pages' app/tests/access-levels.json
check 'system' tests/e2e/network.sh
check 'rust pages system' app/tests/uploads.rs app/resources/js/app.tsx

exit "$failed"
