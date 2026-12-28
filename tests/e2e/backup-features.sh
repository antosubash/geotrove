# shellcheck shell=bash disable=SC2154
# What backup.sh seeds and looks at for the features that came after the scripts: versions, groups,
# two-step sign-in, the institute's name, logo and privacy notice, checked photos and attribute tables.
# It uses the helpers and names of backup.sh.

# Has the photos covered, as a system in use does. The models that find faces and plates take a download of
# 1.5 GB from hosts that some networks refuse, so `BACKUP_TEST_WITHOUT_MODELS=1` leaves the covering out.
cover_photos() {
    [ -z "${BACKUP_TEST_WITHOUT_MODELS-}" ] || return 0
    docker compose start photo-worker >/dev/null
    local state=
    for _ in $(seq 600); do
        state=$(sql "SELECT state FROM images WHERE version_id = '$photos'")
        [ "$state" = waiting ] || break
        sleep 1
    done
    docker compose stop photo-worker >/dev/null
    [ "$state" = cleaned ] || {
        echo "The photo is not covered: $state" >&2
        return 1
    }
}

# The code that an authenticator app shows now for this key.
code_for() {
    python3 -I -c '
import base64, hmac, struct, sys, time
key = sys.argv[1]
digest = hmac.digest(base64.b32decode(key + "=" * (-len(key) % 8)), struct.pack(">Q", int(time.time()) // 30), "sha1")
start = digest[-1] & 15
print("%06d" % ((struct.unpack(">I", digest[start:start + 4])[0] & 0x7FFFFFFF) % 1000000))
' "$1"
}

released_and_withdrawn() {
    sql "SELECT id, released_at IS NOT NULL, withdrawn_at IS NOT NULL, withdrawn_reason FROM dataset_versions
         WHERE id IN ('$second', '$withdrawn') ORDER BY id"
}

# Copies of the covered or uncovered photo, as the owner gets them.
photo_shown() {
    local size
    for size in small medium full; do
        expect 200 owner GET "/images/$photo_id/$size" && sha256sum <"$work/body" || return 1
    done
}

# The rows of the vector file, which are read from its attribute tables.
rows_of_vector() {
    expect 200 owner GET "/versions/$vector/download/csv?layer=1" && sha256sum <"$work/body"
}

seed_features() {
    # A second version, released, and a version of another dataset, withdrawn.
    local file=tests/data/satellite-rgb-uint8.tif
    expect 200 owner POST "/datasets/$raster_dataset/versions" "${json[@]}" \
        -d "{\"name\":\"corrected.tif\",\"size\":$(stat -c %s "$file"),\"change_note\":\"Corrected.\"}"
    second=$(sed 's/.*"version_id":"\([^"]*\)".*/\1/' "$work/body")
    expect 204 owner PUT "/versions/$second/parts/1" -H "Content-Type: application/octet-stream" --data-binary "@$file"
    expect 204 owner POST "/versions/$second/complete"
    converted "$second"
    request owner POST "/versions/$second/release" "${json[@]}" >/dev/null
    local withdrawn_dataset
    withdrawn_dataset=$(dataset Withdrawn)
    withdrawn=$(upload "$withdrawn_dataset" tests/data/elevation-float32.tif)
    converted "$withdrawn"
    request owner POST "/versions/$withdrawn/withdraw" "${json[@]}" -d '{"reason":"Wrong units."}' >/dev/null
    versions_before=$(released_and_withdrawn)
    [[ $versions_before == *"$second|t|f"* && $versions_before == *"$withdrawn|"?"|t|Wrong units."* ]]

    # A group through which a colleague sees the raster. Administrators cannot put themselves into a group,
    # so someone else makes it.
    join colleague
    join admin
    docker compose exec -T app geotrove accounts:admin admin@example.com >/dev/null
    sign_in admin
    request admin POST /admin/groups "${json[@]}" -d '{"name":"Hydrology"}' >/dev/null
    local group member
    group=$(sql "SELECT id FROM groups WHERE name = 'Hydrology'")
    for member in owner colleague; do
        request admin POST "/admin/groups/$group/members" "${json[@]}" -d "{\"email\":\"$member@example.com\"}" >/dev/null
    done
    # An owner shares with the groups that they are in.
    request owner POST "/datasets/$raster_dataset/grants" "${json[@]}" -d '{"group":"Hydrology"}' >/dev/null
    sign_in colleague
    expect 200 colleague GET "/datasets/$raster_dataset"

    # Someone with two-step sign-in. Its secret is encrypted with `APP_KEY`.
    join careful
    sign_in careful
    request careful POST /confirm-password "${json[@]}" -d '{"password":"long-enough-password"}' >/dev/null
    request careful POST /account/two-step "${json[@]}" >/dev/null
    expect 200 careful GET /account/two-step -H 'Accept: text/html'
    two_step_key=$(sed 's/&quot;/"/g' "$work/body" | grep -o '"key":"[A-Z2-7]*"' | head -n 1 | cut -d '"' -f 4)
    request careful POST /account/two-step/confirm "${json[@]}" -d "{\"code\":\"$(code_for "$two_step_key")\"}" >/dev/null
    [ "$(sql "SELECT two_factor IS NOT NULL FROM users WHERE email = 'careful@example.com'")" = t ]

    docker compose exec -T app geotrove settings:set institute_name 'Institute of Examples' >/dev/null
    docker compose exec -T app geotrove settings:set privacy_notice 'Ask the example office.' >/dev/null
    request admin POST /admin/settings/institute_logo -F value=@tests/data/images/brick-wall.jpg >/dev/null
    expect 200 owner GET /institute-logo.png
    cp "$work/body" "$work/logo.png"

    # The owner has looked at the photo.
    if [ -z "${BACKUP_TEST_WITHOUT_MODELS-}" ]; then
        expect 204 owner POST "/images/$photo_id/check" "${json[@]}" -d "{\"run\":\"$photo_run\"}"
    fi
    photo_state=$(sql "SELECT state, current_run_id, withheld_at FROM images WHERE id = '$photo_id'")
    shown_before=$(photo_shown)
    rows_before=$(rows_of_vector)
}

check_features() {
    versions_are_back() { [ "$(released_and_withdrawn)" = "$versions_before" ]; }
    check "released and withdrawn versions are as before" versions_are_back
    check "the owner downloads the second version" downloads_the_same "$second" tests/data/satellite-rgb-uint8.tif
    check "the owner sees the page of the first version" \
        expect 200 owner GET "/datasets/$raster_dataset/versions/1" -H 'Accept: text/html'

    sign_in colleague
    check "a member of the group sees the dataset" expect 200 colleague GET "/datasets/$raster_dataset"
    check "a member of the group downloads it" expect 200 colleague GET "/versions/$second/download"
    check "a member of the group sees no other dataset" expect 404 colleague GET "/datasets/$vector_dataset"

    sign_in careful
    password_alone_is_not_enough() {
        expect 401 careful GET /datasets && request careful POST /login "${json[@]}" \
            -d '{"email":"careful@example.com","password":"long-enough-password"}' >/dev/null &&
            grep -q two_factor "$work/body"
    }
    check "two-step sign-in still asks for a code" password_alone_is_not_enough
    request careful POST /login/code "${json[@]}" -d "{\"code\":\"$(code_for "$two_step_key")\"}" >/dev/null
    check "the code from the same authenticator key signs in" expect 200 careful GET /datasets

    logo_is_back() { expect 200 owner GET /institute-logo.png && cmp -s "$work/body" "$work/logo.png"; }
    check "the institute's logo is back" logo_is_back
    says() { expect 200 stranger GET "$1" -H 'Accept: text/html' && grep -qF -- "$2" "$work/body"; }
    check "the institute's name is back" says /privacy 'Institute of Examples'
    check "the privacy notice is back" says /privacy 'Ask the example office.'

    photo_state_is_back() {
        [ "$(sql "SELECT state, current_run_id, withheld_at FROM images WHERE id = '$photo_id'")" = "$photo_state" ]
    }
    check "the photo is as covered and checked as before" photo_state_is_back
    shows_the_same_photo() { [ "$(photo_shown)" = "$shown_before" ]; }
    check "the owner sees the same copies of the photo" shows_the_same_photo
    check "a stranger gets no copy of the photo" expect 404 stranger GET "/images/$photo_id/medium"
    reads_the_same_rows() { [ "$(rows_of_vector)" = "$rows_before" ]; }
    check "the attribute rows are the same" reads_the_same_rows
}

# The step in docs/backups.md for a restored system with another `APP_KEY`. It changes the system, so it comes last.
check_another_app_key() {
    local key
    key=base64:$(openssl rand -base64 32)
    APP_KEY=$key docker compose up -d --wait app >/dev/null
    has_the_key() { [ "$(docker compose exec -T app printenv APP_KEY)" = "$key" ]; }
    check "the app runs with another key" has_the_key
    docker compose exec -T app geotrove accounts:two-step-off --all >/dev/null
    sign_in careful
    check "with another key, people sign in by password once two-step sign-in is off" expect 200 careful GET /datasets
    sign_in owner
    check "with another key, the files still download" downloads_the_same "$raster" tests/data/elevation-float32.tif
}
