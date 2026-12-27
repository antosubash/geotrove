#!/usr/bin/env bash
# Backs up the database and the stored files of a running `docker compose` system: docs/backups.md.
#
#   bash scripts/backup.sh DIR
#
# Use the same folder every time: only new files are copied.
set -euo pipefail

[ $# = 1 ] || { echo "Usage: bash scripts/backup.sh DIR" >&2; exit 2; }
# Backups hold private data.
umask 077
mkdir -p "$1/files"
folder=$(cd "$1" && pwd)
cd "$(dirname "$0")/.."
. scripts/lib/backup.sh

[[ $folder != *:* ]] || die "The folder's path must not hold a colon."
running=$(docker compose ps --status running --services)
grep -qx db <<<"$running" && grep -qx storage <<<"$running" ||
    die "The database and the storage must be running: docker compose up -d --wait"
exec 9>"$folder/.lock"
flock -n 9 || die "Another backup into $folder is running."

# The database first: every file of a version that it calls finished is stored by now.
docker compose exec -T db pg_dump -U geotrove -d geotrove --format=custom \
    --exclude-table-data=sessions --exclude-table-data=cache --exclude-table-data=cache_locks \
    >"$folder/database.dump.new" </dev/null

# Then the files that are new, or that changed since the last backup.
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
storage_list "$folder" >"$work/stored"
touch "$folder/files.tsv"
awk -F '\t' '
    FILENAME == ARGV[1] { copied[$1 FS $2 FS $3] = 1; next }
    { print ($0 in copied ? "known" : "new") FS $0 }
' "$folder/files.tsv" "$work/stored" >"$work/compared"
: >"$work/wanted"
while IFS=$tab read -r state key size _; do
    if [ "$state" = new ] || [ ! -f "$folder/files/$key" ] || [ "$(stat -c %s "$folder/files/$key")" != "$size" ]; then
        echo "$key" >>"$work/wanted"
    fi
done <"$work/compared"

if [ -s "$work/wanted" ]; then
    storage "$folder" copy storage:geotrove /backup/files \
        --files-from-raw - --ignore-times --no-traverse <"$work/wanted"
fi

# A file that was deleted after it was listed has not arrived, and keeps its old line if it has one.
: >"$work/copied"
awk -F '\t' 'FILENAME == ARGV[1] { wanted[$1] = 1; next } $1 in wanted' "$work/wanted" "$work/stored" >"$work/arrived"
while IFS=$tab read -r key size time; do
    if [ -f "$folder/files/$key" ]; then
        sum=$(sha256sum <"$folder/files/$key")
        printf '%s\t%s\t%s\t%s\n' "$key" "$size" "$time" "${sum%% *}" >>"$work/copied"
    fi
done <"$work/arrived"
awk -F '\t' 'FILENAME == ARGV[1] { replaced[$1] = 1; print; next } !($1 in replaced)' \
    "$work/copied" "$folder/files.tsv" >"$folder/files.tsv.new"
mv "$folder/files.tsv.new" "$folder/files.tsv"

# A file may be missing because its version was deleted after the dump. Any other is a fault.
: >"$folder/deleted.txt.new"
required=$(required_files "$folder/database.dump.new")
while IFS=$tab read -r id key _; do
    [ -n "$id" ] && [ ! -f "$folder/files/$key" ] || continue
    [[ $id =~ ^[0-9a-f-]{36}$ ]] || die "The dump holds a version with a strange id."
    exists=$(database_query geotrove "SELECT 1 FROM dataset_versions WHERE id = '$id'")
    [ -n "$exists" ] || echo "$id" >>"$folder/deleted.txt.new"
done <<<"$required"
check_required "$folder" "$folder/database.dump.new" "$folder/files.tsv" deleted.txt.new ||
    die "The backup failed: the files above are not in the storage. The last backup is kept."

(cd "$folder" && sha256sum database.dump.new | sed 's/\.new$//' >database.sha256.new)
mv "$folder/database.dump.new" "$folder/database.dump"
mv "$folder/database.sha256.new" "$folder/database.sha256"
mv "$folder/deleted.txt.new" "$folder/deleted.txt"

echo "Backup finished in $folder: the database and $(wc -l <"$folder/files.tsv") files," \
    "$(wc -l <"$work/copied") of them new."
