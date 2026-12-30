#!/usr/bin/env bash
# Checks next-version.sh.
set -euo pipefail
cd "$(dirname "$0")"

failed=0
# check EXPECTED TAGS BUMP [CUSTOM]; EXPECTED is "refused" where the script must fail.
check() {
  local expected=$1 tags=$2 got
  shift 2
  got=$(printf '%s' "$tags" | bash next-version.sh "$@" 2>/dev/null) || got=refused
  if [ "$got" != "$expected" ]; then
    echo "FAIL  tags [${tags//$'\n'/ }] $*: expected $expected, got $got"
    failed=1
  fi
}

# Without a release, the first one is 0.0.1.
check 0.0.1 '' patch
check 0.1.0 '' minor
check 1.0.0 '' major
check 0.0.1 '' custom 0.0.1
# Versions are compared as numbers, and other tags do not count.
check 0.0.11 $'v0.0.9\nv0.0.10\n' patch
check 1.3.0 $'v1.2.3\nv0.9.0\n' minor
check 2.0.0 $'v1.2.3\n' major
check 0.0.2 $'v0.0.1\nv9.9.9-rc1\nnightly\nv01.0.0\n' patch
check 2.5.0 $'v1.2.3\n' custom 2.5.0
check v0.10.0 $'v0.0.9\nv0.10.0\nv01.0.0\n' latest
check '' '' latest
# A typed version is a new, higher one, written as three numbers.
check refused $'v1.2.3\n' custom 1.2.3
check refused $'v1.2.3\n' custom 1.0.0
check refused '' custom 0.0.0
check refused '' custom ''
check refused '' custom v1.0.0
check refused '' custom 1.0
check refused '' custom 1.0.0-rc1
check refused '' custom 01.0.0
check refused '' custom '1.0.0; echo'
# A version typed beside another choice would be ignored without a word.
check refused '' patch 2.0.0
check refused '' other

[ "$failed" = 0 ] && echo "next-version.sh: all checks passed"
exit "$failed"
