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

# Fails when the app runs or the database holds data. Sessions, the cache and
# the settings, whose defaults are stored when someone opens a page, say nothing about that.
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
        AND tablename NOT IN ('migrations', 'spatial_ref_sys', 'sessions', 'cache', 'cache_locks', 'features')")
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

# The files first, so that the database never names one that is not there.
if [ -s "$folder/files.tsv" ]; then
    cut -f1 "$folder/files.tsv" |
        storage "$folder" copy /backup/files storage:geotrove --files-from-raw - --no-traverse
fi

# Into a database of its own, which takes the place of the empty one only when it is complete.
database_query postgres "DROP DATABASE IF EXISTS geotrove_restore"
database_query postgres "CREATE DATABASE geotrove_restore TEMPLATE template0"
docker compose exec -T db pg_restore -U geotrove -d geotrove_restore --exit-on-error --single-transaction \
    <"$folder/database.dump"
# The copy can take hours, so look again. Without FORCE, a database that someone is using stays.
check_unused
database_query postgres "DROP DATABASE IF EXISTS geotrove"
database_query postgres "ALTER DATABASE geotrove_restore RENAME TO geotrove"

echo "Restored from $folder. Now start the system: docker compose up -d --wait"
