#!/usr/bin/env bash
# Checks who can reach what in a running `docker compose up -d --wait`.
set -euo pipefail
cd "$(dirname "$0")/../.."

failed=0
check() {
    if "${@:2}"; then echo "ok    $1"; else echo "FAIL  $1"; failed=1; fi
}

# A container that is down would pass the checks that expect nothing or a refusal.
is_running() { [ -n "$(docker compose ps --status running -q "$1")" ]; }
published() {
    docker inspect --format '{{range .NetworkSettings.Ports}}{{range .}}{{.HostIp}}:{{.HostPort}} {{end}}{{end}}' "$(docker compose ps -q "$1")"
}
no_published_port() {
    local ports
    # Every published port of the service, not only the usual one.
    ports=$(published "$1") && [ -z "$ports" ]
}
only_this_machine() { [[ "$(published app)" =~ ^127\.0\.0\.1:[0-9]+\ $ ]]; }
cannot_find_storage() {
    local status=0
    docker compose exec -T convert getent hosts storage || status=$?
    # 2 is how getent says that it does not know the name.
    [ "$status" -eq 2 ]
}
app_answers() { curl -fsS "http://$(docker compose port app 8000)/up" >/dev/null; }
convert_has_only_loopback() { [ "$(docker compose exec -T convert ls /sys/class/net)" = lo ]; }
sandbox_starts() { docker compose exec -T convert geotrove-convert check >/dev/null; }
convert_is_not_root() { [ "$(docker compose exec -T convert id -u)" = 10001 ]; }
# Without the read-only setting, everyone may write to /tmp.
convert_is_read_only() {
    [ "$(docker compose exec -T convert sh -c 'if touch /tmp/x 2>/dev/null; then echo writable; else echo read-only; fi')" = read-only ]
}
scratch_is_shared() {
    docker compose exec -T convert-worker sh -c 'echo hello > /scratch/network-test' &&
        [ "$(docker compose exec -T convert sh -c 'cat /scratch/network-test && rm /scratch/network-test')" = hello ]
}
storage_asks_for_a_key() {
    [ "$(docker compose exec -T app curl -s -o /dev/null -w '%{http_code}' http://storage:8333/geotrove)" = 403 ]
}

can_use_storage() {
    [ "$(docker compose exec -T "$1" sh -c 'curl -s -o /dev/null -w "%{http_code}" --aws-sigv4 "aws:amz:$AWS_DEFAULT_REGION:s3" \
        --user "$AWS_ACCESS_KEY_ID:$AWS_SECRET_ACCESS_KEY" "$AWS_ENDPOINT/$AWS_BUCKET"')" = 200 ]
}

for service in app worker convert-worker import-worker photo-worker scheduler convert db storage; do
    check "$service is running" is_running "$service"
done
check "the app answers on its port" app_answers
check "the app's port is open to this machine only" only_this_machine
for service in worker convert-worker import-worker photo-worker scheduler convert db storage; do
    check "$service publishes no port" no_published_port "$service"
done
check "the converter cannot find the storage" cannot_find_storage
check "the converter has no network" convert_has_only_loopback
check "the converter is not root" convert_is_not_root
check "the converter's own files are read-only" convert_is_read_only
check "the converter's sandbox starts" sandbox_starts
check "the worker and the converter share /scratch" scratch_is_shared
check "the storage asks for a key" storage_asks_for_a_key
check "the app can use the storage" can_use_storage app
check "the worker can use the storage" can_use_storage convert-worker
check "the scheduler can clean up uploads" docker compose exec -T scheduler geotrove uploads:clean
check "the scheduler can clean up conversions" docker compose exec -T scheduler geotrove conversions:clean

exit "$failed"
