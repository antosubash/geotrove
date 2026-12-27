#!/usr/bin/env bash
# Checks who can reach what in a running `docker compose up -d --wait`.
set -euo pipefail
cd "$(dirname "$0")/../.."

failed=0
check() {
    if "${@:2}"; then echo "ok    $1"; else echo "FAIL  $1"; failed=1; fi
}

no_published_port() {
    # Every published port of the service, not only the usual one.
    [ -z "$(docker inspect --format '{{range $port, $to := .NetworkSettings.Ports}}{{range $to}}{{$port}} {{end}}{{end}}' "$(docker compose ps -q "$1")")" ]
}
# The command must run and answer no: a container that is down must not count as a pass.
says_no() {
    local status=0
    docker compose exec -T "$@" >/dev/null 2>&1 || status=$?
    [ "$status" -eq "${EXPECTED:-1}" ]
}
app_answers() { curl -fsS "http://$(docker compose port app 8000)/up" >/dev/null; }
convert_has_only_loopback() { [ "$(docker compose exec -T convert ls /sys/class/net)" = lo ]; }
sandbox_starts() { docker compose exec -T convert geotrove-convert check >/dev/null; }
convert_is_not_root() { [ "$(docker compose exec -T convert id -u)" != 0 ]; }
scratch_is_shared() {
    docker compose exec -T worker sh -c 'echo hello > /scratch/network-test' &&
        [ "$(docker compose exec -T convert sh -c 'cat /scratch/network-test && rm /scratch/network-test')" = hello ]
}
storage_asks_for_a_key() {
    [ "$(docker compose exec -T app curl -s -o /dev/null -w '%{http_code}' http://storage:8333/geotrove)" = 403 ]
}

check "the app answers on its port" app_answers
for service in worker convert db storage; do
    check "$service publishes no port" no_published_port "$service"
done
EXPECTED=2 check "the converter cannot find the storage" says_no convert getent hosts storage
check "the converter has no network" convert_has_only_loopback
check "the converter is not root" convert_is_not_root
check "the converter cannot change its own files" says_no convert test -w /usr/local/bin
check "the converter's sandbox starts" sandbox_starts
check "the worker and the converter share /scratch" scratch_is_shared
check "the storage asks for a key" storage_asks_for_a_key

exit "$failed"
