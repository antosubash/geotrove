#!/usr/bin/env bash
# Restores a backup of scripts/backup.sh into an empty system: docs/backups.md.
#
#   bash scripts/restore.sh DIR           restore
#   bash scripts/restore.sh --check DIR   only check that the backup is whole
#
# It never replaces anything: it refuses a system that runs or that holds data.
set -euo pipefail

usage() { echo "Usage: bash scripts/restore.sh [--check] DIR" >&2; exit 2; }
check_only=false
if [ "${1-}" = --check ]; then
    check_only=true
    shift
fi
[ $# = 1 ] || usage
folder=$(cd "$1" && pwd)
cd "$(dirname "$0")/.."
. scripts/lib/backup.sh

[[ $folder != *:* ]] || die "The folder's path must not hold a colon."

if $check_only; then
    # Leave a running database alone: `up` would restart it if its settings had changed.
    [ -n "$(docker compose ps --status running -q db)" ] || docker compose up -d --wait db >/dev/null
    check_backup "$folder"
    echo "The backup in $folder is whole."
    exit
fi

# Fails when the app runs or the database holds data. Sessions, the cache, the
# settings, whose defaults are stored when someone opens a page, and the notes on faults, which the
# migrations begin, say nothing about that.
check_unused() {
    local running others exists tables table row
    running=$(docker compose ps --status running --services)
    others=$(grep -vxE 'db|storage|convert' <<<"$running" || true)
    [ -z "$others" ] ||
        die "Refusing to restore: ${others//$'\n'/, } still running. Restore into a new system, before it first starts."
    docker compose up -d --wait db storage >/dev/null

    exists=$(database_query postgres "SELECT 1 FROM pg_database WHERE datname = 'geotrove'")
    [ -n "$exists" ] || return 0
    tables=$(database_query geotrove "SELECT quote_ident(tablename) FROM pg_tables WHERE schemaname = 'public'
        AND tablename NOT IN ('migrations', 'spatial_ref_sys', 'sessions', 'cache', 'cache_locks', 'features', 'warnings',
        'monitoring')")
    for table in $tables; do
        row=$(database_query geotrove "SELECT 1 FROM public.$table LIMIT 1")
        [ -z "$row" ] || die "Refusing to restore: the database already holds data, in the table $table."
    done
}

check_unused
check_backup "$folder"

# Files that a restore which broke off has copied are no reason to refuse. Any other file is.
stored=$(storage_list "$folder")
awk -F '\t' '
    FILENAME == ARGV[1] { size[$1] = $2; next }
    $0 != "" && (!($1 in size) || size[$1] != $2) { exit 1 }
' "$folder/files.tsv" - <<<"$stored" ||
    die "Refusing to restore: the storage already holds files that are not in this backup."

# What was deleted since stays deleted. The folder can also hold files that the database of the dump no longer,
# or not yet, knows: of a failed import, of an upload or import that began after the dump, and photos of an
# attempt that failed or was repeated. So only the files of the versions in the dump are copied, except those of
# a failed import, and under images/ only what `required_files` names, which leaves out every photo of a version
# that is not ready.
deleted=$(deletions "$folder")
photos=$(deletions "$folder" photo-deletions.tsv)
required=$(required_files "$folder/database.dump")
versions=$(restorable_versions "$folder/database.dump")
files=$(awk -F '\t' '
    FILENAME == ARGV[1] { deleted[$1] = 1; next }
    FILENAME == ARGV[2] { named[$2] = 1; next }
    FILENAME == ARGV[3] { photo[$1] = 1; next }
    FILENAME == ARGV[4] { known[$1] = 1; next }
    { split($1, parts, "/") }
    parts[2] in deleted { next }
    parts[1] == "images" && (!($1 in named) || parts[3] in photo) { next }
    (parts[1] == "originals" || parts[1] == "derived" || parts[1] == "attachments") && !(parts[2] in known) { next }
    { print $1 }
' <(deleted_versions "$folder") <(printf '%s\n' "$required") <(deleted_photos "$folder") - "$folder/files.tsv" <<<"$versions")

# The files first, so that the database never names one that is not there.
if [ -n "$files" ]; then
    storage "$folder" copy /backup/files storage:geotrove --files-from-raw - --no-traverse <<<"$files"
fi

# Into a database of its own, which takes the place of the empty one only when it is complete.
database_query postgres "DROP DATABASE IF EXISTS geotrove_restore"
database_query postgres "CREATE DATABASE geotrove_restore TEMPLATE template0"
docker compose exec -T db pg_restore -U geotrove -d geotrove_restore --exit-on-error --single-transaction \
    <"$folder/database.dump"
if [ -n "$deleted" ]; then
    {
        cat <<'SQL'
CREATE TEMP TABLE deleted (dataset_id uuid, version_id uuid, deleted_at timestamptz);
COPY deleted FROM STDIN WITH (NULL '-');
SQL
        printf '%s\n\\.\n' "$deleted"
        cat <<'SQL'
DELETE FROM dataset_versions
    WHERE id IN (SELECT version_id FROM deleted)
       OR dataset_id IN (SELECT dataset_id FROM deleted WHERE version_id IS NULL);
DELETE FROM datasets WHERE id IN (SELECT dataset_id FROM deleted WHERE version_id IS NULL);
-- A dump from before this table was made has none. The app then makes it empty.
SELECT to_regclass('dataset_deletions') IS NOT NULL AS has_list \gset
\if :has_list
    -- `files_deleted_at` stays empty, so that the app looks in the storage itself.
    INSERT INTO dataset_deletions (dataset_id, version_id, deleted_at)
        SELECT dataset_id, version_id, deleted_at FROM deleted
        WHERE NOT EXISTS (
            SELECT FROM dataset_deletions AS known
            WHERE known.dataset_id = deleted.dataset_id AND known.version_id IS NOT DISTINCT FROM deleted.version_id
        );
\endif
SQL
    } | docker compose exec -T db psql -U geotrove -d geotrove_restore -v ON_ERROR_STOP=1 -X -q --single-transaction
fi
if [ -n "$photos" ]; then
    # What each version of the dump holds less without them, for the space that its owner uses. A photo
    # that was deleted before any backup had copied it has no size here, and goes on counting.
    freed=$(awk -F '\t' '
        FILENAME == ARGV[1] { photo[$1] = 1; next }
        FILENAME == ARGV[2] { named[$2] = 1; next }
        { split($1, parts, "/") }
        parts[1] == "images" && ($1 in named) && parts[3] in photo { bytes[parts[2]] += $2 }
        END { for (version in bytes) printf "%s\t%.0f\n", version, bytes[version] }
    ' <(printf '%s\n' "$photos") <(printf '%s\n' "$required") "$folder/files.tsv")
    {
        cat <<'SQL'
CREATE TEMP TABLE deleted (image_id uuid, version_id uuid, deleted_at timestamptz);
COPY deleted FROM STDIN;
SQL
        printf '%s\n\\.\n' "$photos"
        cat <<'SQL'
CREATE TEMP TABLE freed (version_id uuid, bytes bigint);
COPY freed FROM STDIN;
SQL
        [ -z "$freed" ] || printf '%s\n' "$freed"
        printf '\\.\n'
        cat <<'SQL'
-- A dump from before there were photos has none of these tables.
SELECT to_regclass('images') IS NOT NULL AS has_photos \gset
\if :has_photos
    -- An archive that nobody has measured has no number, and counts as a whole.
    UPDATE dataset_versions SET derived_bytes = greatest(derived_bytes - freed.bytes, 0)
        FROM freed WHERE freed.version_id = dataset_versions.id AND derived_bytes IS NOT NULL;
    DELETE FROM images WHERE id IN (SELECT image_id FROM deleted);
\endif
SELECT to_regclass('image_reports') IS NOT NULL AS has_reports \gset
\if :has_reports
    -- Only a deleted photo leaves its reports without one.
    UPDATE image_reports SET decision = 'deleted', decided_at = now() WHERE image_id IS NULL AND decision IS NULL;
\endif
SELECT to_regclass('image_deletions') IS NOT NULL AS has_list \gset
\if :has_list
    INSERT INTO image_deletions (image_id, version_id, deleted_at)
        SELECT image_id, version_id, deleted_at FROM deleted
        WHERE NOT EXISTS (SELECT FROM image_deletions AS known WHERE known.image_id = deleted.image_id);
\endif
SQL
    } | docker compose exec -T db psql -U geotrove -d geotrove_restore -v ON_ERROR_STOP=1 -X -q --single-transaction
fi
# The copy can take hours, so look again. Without FORCE, a database that someone is using stays.
check_unused
database_query postgres "DROP DATABASE IF EXISTS geotrove"
database_query postgres "ALTER DATABASE geotrove_restore RENAME TO geotrove"

echo "Restored from $folder. Now start the system: docker compose up -d --wait"
