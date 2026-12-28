#!/usr/bin/env bash
# Backs up the database and the stored files of a running `docker compose` system: docs/backups.md.
#
#   bash scripts/backup.sh DIR
#
# Use the same folder every time: only new files are copied.
set -euo pipefail

[ $# = 1 ] || { echo "Usage: bash scripts/backup.sh DIR" >&2; exit 2; }
repo=$(cd "$(dirname "$0")/.." && pwd)
. "$repo/scripts/lib/backup.sh"

# The app warns its administrators when a backup fails or none has finished for a while. From here on, every
# way out but success counts as a failure.
work='' folder='' is_busy=''
finish() {
    local status=$?
    [ "$status" = 0 ] || [ -n "$is_busy" ] || (cd "$repo" && record_backup backup_failed_at)
    [ -z "$work" ] || rm -rf "${work:?}" "${folder:?}/incoming"
}
trap finish EXIT
# Without these, a run that is stopped looks to `finish` like one that succeeded.
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

# Backups hold private data.
umask 077
mkdir -p "$1/files"
chmod 700 "$1" "$1/files"
folder=$(cd "$1" && pwd)
cd "$repo"

[[ $folder != *:* ]] || die "The folder's path must not hold a colon."
running=$(docker compose ps --status running --services)
grep -qx db <<<"$running" && grep -qx storage <<<"$running" ||
    die "The database and the storage must be running: docker compose up -d --wait"
exec 9>"$folder/.lock"
flock -n 9 || {
    is_busy=1
    die "Another backup into $folder is running."
}

# Before hours of copying, because a damaged list stops the backup at the end.
deletions "$folder" >/dev/null
deletions "$folder" photo-deletions.tsv >/dev/null

# The database first: every file of a version that it calls finished is stored by now. Without sessions
# and access tokens, or a restore would bring back those that ended since.
docker compose exec -T db pg_dump -U geotrove -d geotrove --format=custom \
    --exclude-table-data=sessions --exclude-table-data=cache --exclude-table-data=cache_locks \
    --exclude-table-data=personal_access_tokens \
    >"$folder/database.dump.new" </dev/null

# Then the files that are new, or that changed since the last backup. They wait in `incoming/`, so
# that a fault in the storage cannot replace a good copy.
work=$(mktemp -d)
rm -rf "${folder:?}/incoming"
mkdir "$folder/incoming"
# An archive of photos is deleted once they are stored one by one. In a backup it would stay.
storage_list "$folder" | awk -F '\t' '$1 !~ /^originals\/[^\/]*\/source\.photos\.zip$/' >"$work/stored"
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
    storage "$folder" copy storage:geotrove /backup/incoming \
        --files-from-raw - --ignore-times --no-traverse <"$work/wanted"
fi

# The files of the last backup's finished versions never change again.
: >"$work/fixed"
if [ -f "$folder/database.dump" ]; then
    previous=$(required_files "$folder/database.dump") ||
        die "The last backup's dump is damaged. Keep this folder, and back up into a new one."
    cut -f2 <<<"$previous" >"$work/fixed"
fi

# What the storage holds now: not a file that was deleted after it was listed.
: >"$work/available"
: >"$work/copied"
changed=0
while IFS=$tab read -r key size time; do
    if grep -qxF -- "$key" "$work/wanted"; then
        [ -f "$folder/incoming/$key" ] || continue
        sum=$(sha256sum <"$folder/incoming/$key")
        sum=${sum%% *}
        old=$(awk -F '\t' -v key="$key" '$1 == key { print $4 }' "$folder/files.tsv")
        if [ -n "$old" ] && [ "$old" != "$sum" ] && grep -qxF -- "$key" "$work/fixed"; then
            echo "changed in the storage: $key" >&2
            changed=1
        fi
        printf '%s\t%s\t%s\t%s\n' "$key" "$size" "$time" "$sum" >>"$work/copied"
    fi
    printf '%s\t%s\n' "$key" "$size" >>"$work/available"
done <"$work/stored"
[ "$changed" = 0 ] || die "The backup failed: the files above must never change. The last backup is kept."

# What was deleted, for restoring this dump or an older one. Lines stay, also if the database no
# longer has them. The table is missing in a system that is not updated yet.
#
# Names the list in the folder, the table, and two columns with ids.
remember_deleted() {
    local has_table
    deletions "$folder" "$1" >"$work/deletions"
    # On a line of its own, because `if` would take a query that fails for a missing table.
    has_table=$(database_query geotrove "SELECT to_regclass('$2')")
    if [ -n "$has_table" ]; then
        database_query geotrove "SELECT concat_ws(E'\t', $3, coalesce($4::text, '-'), deleted_at) FROM $2" >>"$work/deletions"
    fi
    awk -F '\t' '!seen[$1 FS $2]++' "$work/deletions" >"$folder/$1.new"
    mv "$folder/$1.new" "$folder/$1"
}
# After the files, so that everything that was deleted before its files were copied is named. Before the dump, so
# that a dump is never newer than its lists.
remember_deleted deletions.tsv dataset_deletions dataset_id version_id
remember_deleted photo-deletions.tsv image_deletions image_id version_id

# A file may be missing because its version or its photo was deleted after the dump. Any other is a fault.
: >"$folder/deleted.txt.new"
required=$(required_files "$folder/database.dump.new")
while IFS=$tab read -r id key _; do
    [ -n "$id" ] && ! grep -qF -- "$key$tab" "$work/available" || continue
    [[ $id =~ ^[0-9a-f-]{36}$ ]] || die "The dump holds a version with a strange id."
    exists=$(database_query geotrove "SELECT 1 FROM dataset_versions WHERE id = '$id'")
    [ -n "$exists" ] || echo "$id" >>"$folder/deleted.txt.new"
done <<<"$required"
check_required "$folder" "$folder/database.dump.new" "$work/available" deleted.txt.new ||
    die "The backup failed: the files above are not in the storage. The last backup is kept."

# Everything is in order: move the new copies into place. rclone runs apart from this script's umask.
chmod -R go= "$folder/incoming"
while IFS=$tab read -r key _; do
    mkdir -p "$(dirname "$folder/files/$key")"
    mv "$folder/incoming/$key" "$folder/files/$key"
done <"$work/copied"
awk -F '\t' 'FILENAME == ARGV[1] { replaced[$1] = 1; print; next } !($1 in replaced)' \
    "$work/copied" "$folder/files.tsv" >"$folder/files.tsv.new"
mv "$folder/files.tsv.new" "$folder/files.tsv"

(cd "$folder" && sha256sum database.dump.new | sed 's/\.new$//' >database.sha256.new)
mv "$folder/database.dump.new" "$folder/database.dump"
mv "$folder/database.sha256.new" "$folder/database.sha256"
mv "$folder/deleted.txt.new" "$folder/deleted.txt"

echo "Backup finished in $folder: the database and $(wc -l <"$folder/files.tsv") files," \
    "$(wc -l <"$work/copied") of them new."

record_backup backup_succeeded_at
