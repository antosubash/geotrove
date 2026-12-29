#!/usr/bin/env bash
# Backs up a system with data, restores it into an empty one and looks around there.
# It runs a system of its own, under a name of its own, and removes it with its data at the end.
set -euo pipefail
# So that a failed step inside `$(upload …)` stops the test.
shopt -s inherit_errexit
cd "$(dirname "$0")/../.."

# Never the project's usual name: this test deletes the volumes of the system it works on.
export COMPOSE_PROJECT_NAME=geotrove-backup-test
work=$(mktemp -d)
backup=$work/backup
export APP_PORT=${BACKUP_TEST_PORT:-18000}
url=http://localhost:$APP_PORT
export APP_URL=$url
APP_KEY=base64:$(openssl rand -base64 32)
DB_PASSWORD=$(openssl rand -hex 24)
STORAGE_SECRET_KEY=$(openssl rand -hex 24)
export APP_KEY DB_PASSWORD STORAGE_SECRET_KEY
export STORAGE_ACCESS_KEY=geotrove

cleanup() {
    local status=$?
    [ "$status" -eq 0 ] || docker compose logs --tail 50 || true
    docker compose down --volumes --remove-orphans >/dev/null 2>&1 || true
    rm -rf "${work:?}"
}
trap cleanup EXIT

failed=0
check() {
    if "${@:2}"; then echo "ok    $1"; else echo "FAIL  $1"; failed=1; fi
}

sql() { docker compose exec -T db psql -U geotrove -d geotrove -v ON_ERROR_STOP=1 -tAc "$1"; }
storage() { docker compose run --rm --no-deps -T rclone "$@"; }

# --- A browser with a cookie jar per person -------------------------------------------------------

# Names the person, the method, the path and more arguments for curl. Prints the status.
request() {
    local jar=$work/$1.cookies token=
    if [ -e "$jar" ]; then
        token=$(awk '$6 == "XSRF-TOKEN" { print $7 }' "$jar" | sed 's/%3D/=/g; s/%2F/\//g; s/%2B/+/g')
    fi
    curl -sS -o "$work/body" -w '%{http_code}' -b "$jar" -c "$jar" -X "$2" \
        -H "X-XSRF-TOKEN: $token" -H "Origin: $url" -H 'Accept: application/json' "${@:4}" "$url$3"
}
# Like `request`, after the status that it must answer with.
expect() {
    local wanted=$1 got
    shift
    got=$(request "$@")
    if [ "$got" != "$wanted" ]; then
        echo "$1 $2 $3: expected $wanted, got $got: $(head -c 500 "$work/body")" >&2
        return 1
    fi
}

json=(-H 'Content-Type: application/json')

# Gives the person a verified account and signs them in.
join() {
    local account="\"email\":\"$1@example.com\",\"password\":\"long-enough-password\""
    request "$1" GET /register >/dev/null
    request "$1" POST /register "${json[@]}" \
        -d "{\"name\":\"$1\",$account,\"password_confirmation\":\"long-enough-password\"}" >/dev/null
    sql "UPDATE users SET email_verified_at = now() WHERE email = '$1@example.com'" >/dev/null
    [ "$(sql "SELECT count(*) FROM users WHERE email = '$1@example.com'")" = 1 ]
}
sign_in() {
    : >"$work/$1.cookies"
    request "$1" GET /login >/dev/null
    request "$1" POST /login "${json[@]}" \
        -d "{\"email\":\"$1@example.com\",\"password\":\"long-enough-password\"}" >/dev/null
}

# Prints the id of a new dataset with this title.
dataset() {
    request owner POST /datasets "${json[@]}" -d "{\"title\":\"$1\",\"licence\":\"CC0\"}" >/dev/null
    sql "SELECT id FROM datasets WHERE title = '$1'"
}
# Names the dataset, the file name and the size. Prints the new version's id.
announce() {
    expect 200 owner POST "/datasets/$1/versions" "${json[@]}" -d "{\"name\":\"$2\",\"size\":$3}"
    sed 's/.*"version_id":"\([^"]*\)".*/\1/' "$work/body"
}
upload() {
    local version
    version=$(announce "$1" "$(basename "$2")" "$(stat -c %s "$2")")
    expect 204 owner PUT "/versions/$version/parts/1" -H "Content-Type: application/octet-stream" --data-binary "@$2"
    expect 204 owner POST "/versions/$version/complete"
    echo "$version"
}
# Waits until the version's file is converted for the map.
converted() {
    local status
    for _ in $(seq 120); do
        status=$(sql "SELECT status FROM dataset_versions WHERE id = '$1'")
        case $status in
            ready) return 0 ;;
            failed) break ;;
        esac
        sleep 1
    done
    echo "The version $1 is not converted: $status" >&2
    return 1
}

. tests/e2e/backup-features.sh

# --- A system with data ---------------------------------------------------------------------------

docker compose down --volumes --remove-orphans >/dev/null 2>&1 || true
docker compose up -d --build --wait
# It would replace the copies of the photo while this script looks at them.
docker compose stop photo-worker >/dev/null

docker compose exec -T app geotrove settings:set open_registration true
join owner
join stranger
sign_in owner

raster_dataset=$(dataset Elevation)
raster=$(upload "$raster_dataset" tests/data/elevation-float32.tif)
vector_dataset=$(dataset Europe)
vector=$(upload "$vector_dataset" tests/data/europe.gpkg)
# A map for each of its four variables.
netcdf=$(upload "$(dataset Sea)" tests/data/sea-surface-temperature.nc)
photos_dataset=$(dataset Photos)
sql "UPDATE datasets SET kind = 'images' WHERE id = '$photos_dataset'" >/dev/null
(cd tests/data/images && zip -q -0 "$work/photos.zip" brick-wall.jpg)
photos=$(upload "$photos_dataset" "$work/photos.zip")
unfinished_dataset=$(dataset Unfinished)
unfinished=$(announce "$unfinished_dataset" large.tif 100000000)
head -c 67108864 /dev/zero >"$work/part"
expect 204 owner PUT "/versions/$unfinished/parts/1" -H "Content-Type: application/octet-stream" --data-binary "@$work/part"

# This one is backed up, and deleted afterwards.
removed_dataset=$(dataset Removed)
removed=$(upload "$removed_dataset" tests/data/elevation-float32.tif)

converted "$raster"
converted "$vector"
converted "$netcdf"
converted "$photos"
cover_photos
photo_id=$(sql "SELECT id FROM images WHERE version_id = '$photos'")
photo_run=$(sql "SELECT current_run_id FROM images WHERE version_id = '$photos'")
photo_files() {
    local name
    for name in original "$photo_run/small" "$photo_run/medium" "$photo_run/full"; do
        storage cat "storage:geotrove/images/$photos/$photo_id/$name.jpg" | sha256sum
    done
}
photo_sums=$(photo_files)
# A photo that could not be read keeps its original and has no copies.
unread=$(sql "SELECT gen_random_uuid()")
unread_file=images/$photos/$unread/original.jpg
storage rcat "storage:geotrove/$unread_file" <tests/data/images/brick-wall.jpg
sql "INSERT INTO images (id, dataset_id, version_id, name, original_key, state, created_at, updated_at)
     VALUES ('$unread', '$photos_dataset', '$photos', 'unread.jpg', '$unread_file', 'failed', now(), now())" >/dev/null
photo_bytes=$(sql "SELECT derived_bytes FROM dataset_versions WHERE id = '$photos'")
# Two that are deleted: one after a backup, and one while a backup runs.
single_photo() {
    local id
    id=$(sql "SELECT gen_random_uuid()")
    storage rcat "storage:geotrove/images/$photos/$id/original.jpg" <tests/data/images/brick-wall.jpg
    sql "INSERT INTO images (id, dataset_id, version_id, name, original_key, state, created_at, updated_at)
         VALUES ('$id', '$photos_dataset', '$photos', '$1', 'images/$photos/$id/original.jpg', 'failed', now(), now())" >/dev/null
    sql "UPDATE dataset_versions SET derived_bytes = derived_bytes + $(stat -c %s tests/data/images/brick-wall.jpg) WHERE id = '$photos'" >/dev/null
    echo "$id"
}
removed_photo=$(single_photo removed.jpg)
doomed_photo=$(single_photo doomed.jpg)
converted "$removed"
# A map can hold values from the dataset it shows, which have to go with it.
sql "WITH made AS (INSERT INTO presentations (id, author_id, kind, draft, created_at, updated_at)
     SELECT gen_random_uuid(), owner_id, 'map', '{\"title\": \"Hills\", \"layers\":
         [{\"id\": \"hills\", \"version_id\": \"$removed\", \"title\": \"Secret\"}]}', now(), now()
     FROM datasets WHERE id = '$removed_dataset' RETURNING id)
     INSERT INTO presentation_versions (presentation_id, version_id, in_draft, in_published)
     SELECT id, '$removed', true, false FROM made" >/dev/null
# What an import leaves: a ready version with a second file, and a failed one whose files are gone.
attachment=attachments/$raster/legend/file
echo legend | storage rcat "storage:geotrove/$attachment"
sql "INSERT INTO attachments (id, version_id, name, size_bytes, checksum, key)
     VALUES (gen_random_uuid(), '$raster', 'legend.txt', 7, '', '$attachment')" >/dev/null
failed_dataset=$(dataset Failed)
sql "INSERT INTO dataset_versions (id, dataset_id, number, kind, status, original_key, original_name, size_bytes, created_at, updated_at)
     VALUES ('$failed_dataset', '$failed_dataset', 1, 'raster', 'failed', 'originals/$failed_dataset/source.tif', 'gone.tif', 7, now(), now());
     INSERT INTO zenodo_imports (version_id, record_id, checksum) VALUES ('$failed_dataset', 1, '')" >/dev/null
map_files() {
    storage cat "storage:geotrove/derived/$raster/raster.tif" | sha256sum
    storage cat "storage:geotrove/derived/$vector/vector.pmtiles" | sha256sum
    # europe.gpkg has two layers, so this is the last table.
    storage cat "storage:geotrove/derived/$vector/table-1.parquet" | sha256sum
}
maps=$(map_files)

# A raster tile wholly inside the elevation data, and the one vector tile that shows the whole world.
raster_tile=/versions/$raster/raster/11/1112/708
vector_tile=/versions/$vector/vector/0/0/0
# A 204 would mean that nothing was drawn.
tile() { expect 200 owner GET "$1" && [ -s "$work/body" ] && cp "$work/body" "$2"; }
tile "$raster_tile" "$work/raster.tile"
tile "$vector_tile" "$work/vector.tile"

seed_features

# This one is deleted while a backup runs.
doomed_dataset=$(dataset Doomed)
doomed=$(upload "$doomed_dataset" tests/data/elevation-float32.tif)
converted "$doomed"

# These would work on the unfinished versions below, whose files or records do not exist, and note that they failed.
docker compose stop convert-worker import-worker >/dev/null

# What an attempt to store photos leaves when the backup runs during it: files that no row names, of a photo
# that was dropped, of an older run, and of an archive that is still being stored.
strays=(
    "images/$photos/00000000-0000-0000-0000-000000000000/original.jpg"
    "images/$photos/$photo_id/00000000-0000-0000-0000-000000000000/full.jpg"
)
broken_dataset=$(dataset Broken)
sql "UPDATE datasets SET kind = 'images' WHERE id = '$broken_dataset'" >/dev/null
sql "INSERT INTO dataset_versions (id, dataset_id, number, kind, status, original_key, original_name, size_bytes, created_at, updated_at)
     VALUES ('$broken_dataset', '$broken_dataset', 1, 'images', 'converting', 'originals/$broken_dataset/source.photos.zip', 'photos.zip', 7, now(), now());
     INSERT INTO images (id, dataset_id, version_id, name, original_key, state, created_at, updated_at)
     VALUES ('$broken_dataset', '$broken_dataset', '$broken_dataset', 'half.jpg', 'images/$broken_dataset/$broken_dataset/original.jpg', 'waiting', now(), now())" >/dev/null
strays+=("images/$broken_dataset/$broken_dataset/original.jpg")
# What an import that failed leaves, and one that began after the dump, whose version no row knows.
unknown=11111111-1111-1111-1111-111111111111
strays+=(
    "originals/$failed_dataset/source.tif"
    "attachments/$failed_dataset/$failed_dataset/file"
    "originals/$unknown/source.tif"
    "attachments/$unknown/$unknown/file"
    "derived/$unknown/raster.tif"
)
for key in "${strays[@]}"; do
    storage rcat "storage:geotrove/$key" <tests/data/images/brick-wall.jpg
done
# What a version holds that is still being imported, or whose conversion failed. Both are restored.
kept=()
for state in importing failed; do
    id=$(sql "SELECT gen_random_uuid()")
    of=$(dataset "Kept $state")
    sql "INSERT INTO dataset_versions (id, dataset_id, number, kind, status, original_key, original_name, size_bytes, created_at, updated_at)
         VALUES ('$id', '$of', 1, 'raster', '$state', 'originals/$id/source.tif', 'kept.tif', $(stat -c %s tests/data/elevation-float32.tif), now(), now())" >/dev/null
    [ "$state" = failed ] || sql "INSERT INTO zenodo_imports (version_id, record_id, checksum) VALUES ('$id', 1, '')" >/dev/null
    kept+=("originals/$id/source.tif")
done
for key in "${kept[@]}"; do
    storage rcat "storage:geotrove/$key" <tests/data/elevation-float32.tif
done

# --- Backups --------------------------------------------------------------------------------------

# What the storage holds while an archive of photos is being converted.
archive=originals/00000000-0000-0000-0000-000000000000/source.photos.zip
storage rcat "storage:geotrove/$archive" <"$work/photos.zip"
check "a backup made during an upload succeeds" bash scripts/backup.sh "$backup" >"$work/backup.log" 2>&1
cat "$work/backup.log"
storage deletefile "storage:geotrove/$archive"
strays_are_in_the_backup() {
    local key
    for key in "${strays[@]}"; do [ -f "$backup/files/$key" ] || return 1; done
}
noted() { [ "$(sql "SELECT $1 IS NOT NULL FROM monitoring")" = t ]; }
check "the app knows that a backup finished" noted backup_succeeded_at
check "the backup holds the files that no row names" strays_are_in_the_backup
no_archive() { [ ! -e "$backup/files/$archive" ] && ! grep -q 'photos\.zip' "$backup/files.tsv"; }
check "the backup holds no archive of photos" no_archive
no_secret_printed() { ! grep -qF -e "$DB_PASSWORD" -e "$STORAGE_SECRET_KEY" "$work/backup.log"; }
check "the backup prints no password" no_secret_printed
only_the_app_has_a_port() {
    [ "$(docker ps --filter "label=com.docker.compose.project=$COMPOSE_PROJECT_NAME" --format '{{.Ports}}' |
        grep -c -- '->')" = 1 ]
}
check "the backup opens no port" only_the_app_has_a_port
private_folder() { [ "$(stat -c %a "$backup")" = 700 ] && [ "$(stat -c %a "$backup/database.dump")" = 600 ]; }
check "only its owner can read the backup" private_folder
check "the backup passes its check" bash scripts/restore.sh --check "$backup"
check "a second backup into the same folder succeeds" bash scripts/backup.sh "$backup"

# A dataset and a photo are deleted after the database was dumped and before their files are copied.
mkdir "$work/bin"
real=$(command -v docker)
cat >"$work/bin/docker" <<SHIM
#!/usr/bin/env bash
if [[ "\$*" == *" rclone lsf "* ]] && [ ! -e "$work/deleted" ]; then
    touch "$work/deleted"
    $real compose exec -T db psql -U geotrove -d geotrove -qc "DELETE FROM dataset_versions WHERE id = '$doomed'" </dev/null
    $real compose exec -T db psql -U geotrove -d geotrove -qc "DELETE FROM images WHERE id = '$doomed_photo'" \
        -c "INSERT INTO image_deletions (image_id, version_id, deleted_at) VALUES ('$doomed_photo', '$photos', now())" \
        -c "UPDATE dataset_versions SET derived_bytes = derived_bytes - $(stat -c %s tests/data/images/brick-wall.jpg) WHERE id = '$photos'" </dev/null
    $real compose run --rm --no-deps -T rclone deletefile "storage:geotrove/images/$photos/$doomed_photo/original.jpg" </dev/null
    $real compose run --rm --no-deps -T rclone deletefile "storage:geotrove/originals/$doomed/source.tif" </dev/null
    $real compose run --rm --no-deps -T rclone deletefile "storage:geotrove/derived/$doomed/raster.tif" </dev/null
fi
exec $real "\$@"
SHIM
chmod +x "$work/bin/docker"
check "a dataset and a photo deleted while the backup runs do not make it fail" \
    env PATH="$work/bin:$PATH" bash scripts/backup.sh "$work/with-deletion"
check "the deletion happened" test -e "$work/deleted"
check "that backup passes its check" bash scripts/restore.sh --check "$work/with-deletion"

# Damages a copy of the backup in the named way. The check must fail and name the file.
refuses_damage() {
    local copy=$work/damaged key=${2:-originals/$raster/source.tif}
    local file=files/$key
    rm -rf "${copy:?}"
    cp -a "$backup" "$copy"
    case $1 in
        missing) rm "${copy:?}/$file" ;;
        changed) printf 'X' | dd of="$copy/$file" bs=1 seek=100 conv=notrunc status=none ;;
        unlisted)
            rm "${copy:?}/$file"
            sed -i "\|$key|d" "$copy/files.tsv"
            ;;
    esac
    ! bash scripts/restore.sh --check "$copy" >"$work/check.log" 2>&1 &&
        grep -q "$key" "$work/check.log"
}
check "a missing file fails the check by name" refuses_damage missing
check "a changed file fails the check by name" refuses_damage changed
check "a ready version's file that no list names fails the check too" refuses_damage unlisted
check "so does an attachment that no list names" refuses_damage unlisted "$attachment"

# `$1` is the name of a file that was made from an upload.
lost_in_storage() {
    local status=0
    rm -rf "${work:?}/incomplete"
    storage moveto "storage:geotrove/$1" storage:geotrove/aside
    bash scripts/backup.sh "$work/incomplete" >"$work/check.log" 2>&1 || status=$?
    storage moveto storage:geotrove/aside "storage:geotrove/$1"
    [ "$status" -ne 0 ] && grep -q "$1" "$work/check.log" && [ ! -e "$work/incomplete/database.dump" ]
}
check "a backup of a system that lost a map fails and names it" lost_in_storage "derived/$vector/vector.pmtiles"
check "a backup of a system that lost one of the maps of a NetCDF file fails and names it" \
    lost_in_storage "derived/$netcdf/raster-2-0.tif"
check "a backup of a system that lost a table fails and names it" \
    lost_in_storage "derived/$vector/table-1.parquet"
check "a backup of a system that lost a photo fails and names it" \
    lost_in_storage "images/$photos/$photo_id/$photo_run/small.jpg"

# Changes the raster's original in the storage, the way `$1` says. The next backup into the same
# folder must fail, name the file and leave the last backup whole.
keeps_the_good_copy() {
    local original=storage:geotrove/originals/$raster/source.tif status=0
    case $1 in
        lost) storage deletefile "$original" ;;
        shorter) head -c 100 tests/data/elevation-float32.tif | storage rcat "$original" ;;
        different) head -c "$(stat -c %s tests/data/elevation-float32.tif)" /dev/zero | storage rcat "$original" ;;
    esac
    bash scripts/backup.sh "$backup" >"$work/check.log" 2>&1 || status=$?
    storage rcat "$original" <tests/data/elevation-float32.tif
    [ "$status" -ne 0 ] && grep -q "originals/$raster/source.tif" "$work/check.log" &&
        bash scripts/restore.sh --check "$backup"
}
check "a file lost since the last backup makes the next one fail" keeps_the_good_copy lost
check "a file that got shorter does not replace its copy" keeps_the_good_copy shorter
check "a file that changed at the same size does not replace its copy" keeps_the_good_copy different
# The file is back as it was, with a new time.
check "a file with only a new time is backed up" bash scripts/backup.sh "$backup"

# A dataset and a photo are deleted after a backup. The old dump is then restored with the list of a newer backup.
bash scripts/backup.sh "$backup" >/dev/null
mkdir "$work/older"
cp -p "$backup"/{database.dump,database.sha256,deleted.txt} "$work/older"
files_of() { storage lsf --recursive --files-only storage:geotrove | grep -F "/$1/" || true; }
check "the dataset has files before it is deleted" test -n "$(files_of "$removed")"
check "the owner deletes a dataset" expect 302 owner DELETE "/datasets/$removed_dataset" "${json[@]}" \
    -d '{"confirmation":"delete"}'
check "the photo has a file before it is deleted" test -n "$(files_of "$removed_photo")"
check "the owner deletes a photo" expect 204 owner DELETE "/images/$removed_photo"
files_are_gone() {
    for _ in $(seq 30); do
        [ -n "$(files_of "$1")" ] || return 0
        sleep 1
    done
    return 1
}
check "its files leave the storage" files_are_gone "$removed"
check "the file of the photo leaves the storage" files_are_gone "$removed_photo"
cat >"$work/bin/docker" <<SHIM
#!/usr/bin/env bash
[[ "\$*" != *to_regclass* ]] || { touch "$work/list-failed"; exit 1; }
exec $real "\$@"
SHIM
keeps_the_last_backup() {
    local before
    before=$(cat "$backup/database.sha256")
    ! PATH="$work/bin:$PATH" bash scripts/backup.sh "$backup" >"$work/check.log" 2>&1 &&
        [ -e "$work/list-failed" ] && [ "$(cat "$backup/database.sha256")" = "$before" ]
}
check "a backup that cannot read the deletions fails" keeps_the_last_backup
check "the app knows that a backup failed" noted backup_failed_at
check "a backup after a deletion succeeds" bash scripts/backup.sh "$backup"
cp -p "$work/older"/* "$backup"
check "an older dump with the newer list passes its check" bash scripts/restore.sh --check "$backup"

# --- Restoring ------------------------------------------------------------------------------------

refuses() { ! bash scripts/restore.sh "$backup" >"$work/restore.log" 2>&1 && grep -q "$1" "$work/restore.log"; }
check "restoring is refused while the system runs" refuses 'still running'
docker compose stop app worker convert-worker import-worker photo-worker scheduler >/dev/null
check "restoring is refused when the database holds data" refuses 'database already holds data'
sql 'TRUNCATE users, groups, institute_logo, datasets, dataset_versions, images, dataset_deletions, image_deletions, grants, access_logs, jobs CASCADE' >/dev/null
printf 'other' | storage rcat storage:geotrove/other
check "restoring is refused when the storage holds other files" refuses 'storage already holds'

docker compose down --volumes >/dev/null
# Someone starts the app while the files are being copied.
cat >"$work/bin/docker" <<SHIM
#!/usr/bin/env bash
if [[ "\$*" == *" copy /backup/files "* ]]; then
    $real compose up -d --wait app </dev/null
fi
exec $real "\$@"
SHIM
started_in_between() {
    ! PATH="$work/bin:$PATH" bash scripts/restore.sh "$backup" >"$work/restore.log" 2>&1 &&
        grep -q 'still running' "$work/restore.log" &&
        [ "$(sql 'SELECT count(*) FROM users')" = 0 ]
}
check "restoring stops when the system comes into use meanwhile" started_in_between

docker compose down --volumes >/dev/null
check "restoring into an empty system succeeds" bash scripts/restore.sh "$backup" >"$work/backup.log" 2>&1
cat "$work/backup.log"
check "the restore prints no password" no_secret_printed
docker compose up -d --wait
# As at the start: a job that waits from before the backup would replace the copies of the photo.
docker compose stop photo-worker >/dev/null

sign_in owner
sign_in stranger
# Otherwise the refusals below would be those of a guest.
check "the stranger is signed in" expect 200 stranger GET /datasets
downloads_the_same() {
    expect 200 owner GET "/versions/$1/download" && cmp -s "$work/body" "$2"
}
check "the owner downloads the same raster" downloads_the_same "$raster" tests/data/elevation-float32.tif
check "the owner downloads the same vector" downloads_the_same "$vector" tests/data/europe.gpkg
for id in "$raster_dataset" "$vector_dataset"; do
    check "the owner sees dataset $id" expect 200 owner GET "/datasets/$id" -H 'Accept: text/html'
    check "a stranger does not see dataset $id" expect 404 stranger GET "/datasets/$id"
done
for id in "$raster" "$vector"; do
    check "a stranger cannot download version $id" expect 404 stranger GET "/versions/$id/download"
done
draws_the_same() {
    expect 200 owner GET "$1" && cmp -s "$work/body" "$2"
}
check "the owner sees the same raster tile" draws_the_same "$raster_tile" "$work/raster.tile"
check "the owner sees the same vector tile" draws_the_same "$vector_tile" "$work/vector.tile"
check "a stranger gets no raster tile" expect 404 stranger GET "$raster_tile"
check "a stranger gets no vector tile" expect 404 stranger GET "$vector_tile"
maps_are_back() { [ "$(map_files)" = "$maps" ]; }
check "the map files are back" maps_are_back
photos_are_back() { [ "$(photo_files)" = "$photo_sums" ]; }
check "the photos are back" photos_are_back
# Names the key and the file that it was made from.
stored_is() { storage cat "storage:geotrove/$1" | cmp -s - "$2"; }
check "a photo without copies is back" stored_is "$unread_file" tests/data/images/brick-wall.jpg
echo legend >"$work/legend"
check "the attachment is back" stored_is "$attachment" "$work/legend"
for key in "${kept[@]}"; do
    check "the file of a version that is not ready is back: $key" stored_is "$key" tests/data/elevation-float32.tif
done
strays_stay_out() {
    local listed key
    listed=$(storage lsf --recursive --files-only storage:geotrove) || return 1
    for key in "${strays[@]}"; do
        ! grep -qxF -- "$key" <<<"$listed" || return 1
    done
}
check "files that no row names are not restored" strays_stay_out

check "the deleted dataset stays deleted" expect 404 owner GET "/datasets/$removed_dataset"
check "its version stays deleted" expect 404 owner GET "/versions/$removed/download"
check "its files stay deleted" test -z "$(files_of "$removed")"
remembers_the_deletion() {
    [ "$(sql "SELECT count(*) FROM dataset_deletions WHERE dataset_id = '$removed_dataset'")" = 2 ]
}
check "the restored system remembers the deletion for its next backup" remembers_the_deletion
check "the deleted photo stays deleted" expect 404 owner GET "/images/$removed_photo/original"
check "its file stays deleted" test -z "$(files_of "$removed_photo")"
remembers_the_photo() {
    [ "$(sql "SELECT count(*) FROM image_deletions WHERE image_id = '$removed_photo'")" = 1 ] &&
        [ -z "$(sql "SELECT id FROM images WHERE id = '$removed_photo'")" ]
}
check "the restored system remembers that deletion too" remembers_the_photo
counts_what_is_there() {
    [ "$(sql "SELECT derived_bytes FROM dataset_versions WHERE id = '$photos'")" = "$photo_bytes" ]
}
check "neither deleted photo counts for the owner's space" counts_what_is_there

# The storage no longer knows the unfinished upload, and the usual clean-up removes what is left of it.
unfinished_is_cleaned_up() {
    sql "UPDATE dataset_versions SET created_at = now() - interval '8 days' WHERE id = '$unfinished'" >/dev/null
    docker compose exec -T scheduler geotrove uploads:clean >/dev/null &&
        [ -z "$(sql "SELECT id FROM dataset_versions WHERE id = '$unfinished'")" ]
}
check "the unfinished upload is cleaned up later" unfinished_is_cleaned_up
the_map_forgets() {
    docker compose exec -T scheduler geotrove deletions:clean >/dev/null &&
        [ "$(sql "SELECT count(*) FROM presentations WHERE draft->>'title' = 'Hills' AND draft::text NOT LIKE '%Secret%'")" = 1 ]
}
check "a map of the older dump loses what it held of the deleted dataset" the_map_forgets

check_features
check_another_app_key

exit "$failed"
