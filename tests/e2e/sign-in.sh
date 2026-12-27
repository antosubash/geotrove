#!/usr/bin/env bash
# Signs in to a running `docker compose up -d --wait` through a real Keycloak, once as staff and once
# as a guest of the institute's system. Sets up the sign-in while the system runs, and removes it again.
# It makes accounts, so run it only on a system for tests.
set -euo pipefail
cd "$(dirname "$0")/../.."

keycloak=http://localhost:8080/realms/institute
name=geotrove-e2e-keycloak
failed=0

geotrove() { docker compose exec -T app geotrove "$@"; }
clean_up() {
    docker rm -f "$name" >/dev/null 2>&1 || true
    geotrove settings:reset institute_sign_in >/dev/null 2>&1 || true
    geotrove settings:reset institute_client_secret >/dev/null 2>&1 || true
}
trap clean_up EXIT
docker rm -f "$name" >/dev/null 2>&1 || true

geotrove settings:set institute_client_secret <<<only-for-tests
geotrove settings:set institute_sign_in "$(
    cat <<JSON
{"system": {"openid": {
    "authorize_url": "$keycloak/protocol/openid-connect/auth",
    "token_url": "$keycloak/protocol/openid-connect/token",
    "user_url": "$keycloak/protocol/openid-connect/userinfo"
 }}, "client_id": "geotrove", "name": "Example Institute", "staff_claim": "roles=staff"}
JSON
)"

# It shares the network of `app`, so that both find each other at localhost and no port is opened.
docker run -d --name "$name" --network "container:$(docker compose ps -q app)" \
    -v "$PWD/tests/e2e/sign-in-realm.json:/opt/keycloak/data/import/realm.json:ro" \
    keycloak/keycloak:26.4 start-dev --import-realm >/dev/null
in_app() { docker compose exec -T app sh -c "$1"; }
if ! in_app "for i in \$(seq 90); do curl -fs -o /dev/null $keycloak && exit; sleep 1; done; exit 1"; then
    docker logs --tail 50 "$name"
    exit 1
fi

# Prints the address where the browser ends up after filling in Keycloak's form.
sign_in() {
    in_app "cd \$(mktemp -d) &&
        form=\$(curl -sSL -c jar -b jar http://localhost:8000/auth/openid/redirect |
            grep -o 'action=\"[^\"]*\"' | head -n 1 | cut -d '\"' -f 2 | sed 's/&amp;/\\&/g') &&
        curl -sSL -c jar -b jar -o /dev/null -w '%{url_effective}' \"\$form\" \
            --data-urlencode username=$1 --data-urlencode password=only-for-tests"
}
account() {
    docker compose exec -T db psql -U geotrove -At -c \
        "SELECT email_verified_at IS NOT NULL, coalesce(staff_until > now() + interval '29 days', false)
         FROM users WHERE email = '$1' AND provider = 'openid'"
}

# Names the person, their address, and whether the address is confirmed and they are staff.
check() {
    local round url found
    for round in first second; do
        url=$(sign_in "$1") && found=$(account "$2")
        if [ "$url" = http://localhost:8000/datasets ] && [ "$found" = "$3" ]; then
            echo "ok    $1, $round sign-in"
        else
            echo "FAIL  $1, $round sign-in: ended at $url with '$found' instead of '$3'"
            failed=1
        fi
    done
}

check ada ada@example.org 't|t'
check guest grace@example.com 't|f'

exit "$failed"
