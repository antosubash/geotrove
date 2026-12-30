# shellcheck shell=bash
# What backup.sh and restore.sh share. A backup folder holds:
#
#   database.dump     the database, made by pg_dump
#   database.sha256   its checksum
#   files/            the files of the storage, under their keys
#   files.tsv         for each of them: key, size, time of change in the storage, SHA-256
#   deleted.txt       versions of the dump that were deleted before their files were copied
#   deletions.tsv     everything ever deleted: dataset, version or `-` for the dataset itself, and time.
#                     It may be newer than the dump. Folders of older versions of Geotrove have none.
#   photo-deletions.tsv  the same for photos deleted one by one: photo, its version, and time

tab=$'\t'

die() {
    echo "$*" >&2
    exit 1
}

# psql in the database `$1`, running `$2`.
database_query() {
    docker compose exec -T db psql -U geotrove -d "$1" -v ON_ERROR_STOP=1 -X -qtAc "$2" </dev/null
}

# Notes in the database that a backup ended, in the column `$1`. A system that is not updated yet has no
# place for that, and one without a database cannot be told: the app then finds the backup missing.
record_backup() {
    database_query geotrove "UPDATE monitoring SET $1 = now() AT TIME ZONE 'UTC'" >/dev/null 2>&1 ||
        echo "Could not note in Geotrove how this backup ended." >&2
}

# rclone on the private network, with the folder `$1` as /backup. It knows the storage as `storage:`.
storage() {
    local folder=$1
    shift
    docker compose run --rm --no-deps -T --user "$(id -u):$(id -g)" --volume "$folder:/backup" rclone "$@"
}

# Every file in the storage: key, size and time of change.
storage_list() {
    storage "$1" lsf --recursive --files-only --format pst --separator "$tab" --use-server-modtime \
        storage:geotrove </dev/null
}

# Prints what a list of deletions of the folder `$1` holds, or fails if a line is not in order. The list is that of
# datasets unless `$2` names another.
deletions() {
    local list=$1/${2:-deletions.tsv}
    [ -f "$list" ] || return 0
    awk -F '\t' '
        BEGIN { id = "^[0-9a-f]+-[0-9a-f]+-[0-9a-f]+-[0-9a-f]+-[0-9a-f]+$" }
        NF != 3 || $1 !~ id || ($2 != "-" && $2 !~ id) || $3 !~ /^[0-9TZ:.+ -]+$/ { bad = 1; exit 1 }
        { print }
        END { exit bad }
    ' "$list" || die "The list in $list is damaged."
}

# The versions in that list, one to a line.
deleted_versions() {
    deletions "$1" | awk -F '\t' '$2 != "-" { print $2 }'
}

# The photos in the list of those that were deleted one by one, one to a line.
deleted_photos() {
    deletions "$1" photo-deletions.tsv | cut -f1
}

# Prints a line for each file that the versions in a dump need: version id, key and size, or `-`
# for a file whose size the database does not know. A restore leaves out a file under images/ that is not
# named here, so a new kind of file there has to be added.
required_files() {
    docker compose exec -T db pg_restore --data-only --table=dataset_versions --table=attachments \
        --table=zenodo_imports --table=images --file=- <"$1" | awk -F '\t' -v list="${2-}" '
        /^COPY public\.[a-z_]+ \(/ {
            table = $0
            sub(/^COPY public\./, "", table)
            sub(/ .*/, "", table)
            columns = $0
            sub(/^[^(]*\(/, "", columns)
            sub(/\) FROM stdin;$/, "", columns)
            count = split(columns, names, ", ")
            for (i = 1; i <= count; i++) at[names[i]] = i
            copying = 1
            next
        }
        copying && $0 == "\\." { copying = 0; if (table == "dataset_versions") found = 1; next }
        !copying { next }
        # The files of an import that failed or goes on are not all there.
        table == "zenodo_imports" { unfinished[$at["version_id"]] = 1; imported[$at["version_id"]] = 1 }
        table == "attachments" {
            id = $at["version_id"]
            needed[id] = needed[id] id "\t" $at["key"] "\t" $at["size_bytes"] "\n"
        }
        table == "dataset_versions" {
            id = $at["id"]
            status = $at["status"]
            state[id] = status
            # An upload that is not finished has no file yet.
            if (status == "uploading") next
            # An archive is deleted once its photos are stored, and they are in the table `images`.
            if ($at["kind"] == "images") { if (status != "ready") unfinished[id] = 1; next }
            needed[id] = needed[id] id "\t" $at["original_key"] "\t" $at["size_bytes"] "\n"
            if (status == "ready") {
                # A NetCDF file has a map for each variable and time step, counted in "maps".
                if ($at["kind"] == "raster" && match($at["meta"], /"maps": \[[0-9, ]+\]/)) {
                    variables = split(substr($at["meta"], RSTART + 9, RLENGTH - 10), steps, ", ")
                    for (variable = 1; variable <= variables; variable++)
                        for (step = 0; step < steps[variable]; step++)
                            needed[id] = needed[id] id "\tderived/" id "/raster-" variable - 1 "-" step ".tif\t-\n"
                } else if ($at["kind"] != "table") {
                    # A table has no map, only its tables below.
                    needed[id] = needed[id] id "\tderived/" id "/" ($at["kind"] == "raster" ? "raster.tif" : "vector.pmtiles") "\t-\n"
                }
                # Versions that were converted earlier have no tables, and their facts no count of them.
                if (match($at["meta"], /"tables": [0-9]+/)) {
                    tables = substr($at["meta"], RSTART + 10, RLENGTH - 10) + 0
                    for (number = 0; number < tables; number++)
                        needed[id] = needed[id] id "\tderived/" id "/table-" number ".parquet\t-\n"
                }
                if (match($at["meta"], /"features": [0-9]+/)) {
                    features = substr($at["meta"], RSTART + 12, RLENGTH - 12) + 0
                    for (number = 0; number < features; number++) {
                        needed[id] = needed[id] id "\tderived/" id "/features-" number ".fgb\t-\n"
                        needed[id] = needed[id] id "\tderived/" id "/features-" number ".rows\t-\n"
                    }
                }
            }
        }
        table == "images" {
            id = $at["version_id"]
            run = $at["current_run_id"]
            if ($at["original_key"] != "\\N") needed[id] = needed[id] id "\t" $at["original_key"] "\t-\n"
            if (run == "\\N") next
            split("small medium full", sizes, " ")
            for (size in sizes)
                needed[id] = needed[id] id "\timages/" id "/" $at["id"] "/" run "/" sizes[size] ".jpg\t-\n"
        }
        END {
            if (!found) exit 1
            if (list == "versions") {
                for (id in state) if (!(id in imported && state[id] == "failed")) print id
                exit
            }
            for (id in needed) if (!(id in unfinished)) printf "%s", needed[id]
        }
    ' || die "Could not read the versions from $1."
}

# Prints the versions of a dump whose files a restore copies: every one but those of a failed import, whose
# files were removed.
restorable_versions() {
    required_files "$1" versions
}

# Names each file that the dump in `$2` needs and the list `$3` of the folder `$1` does not have.
# Returns 1 if there is one. Deleted versions and photos need none, because a restore leaves them out.
check_required() {
    local folder=$1 required deleted photos
    # Callers test the result, which switches `set -e` off in here.
    required=$(required_files "$2") || return 1
    deleted=$(deleted_versions "$folder") || return 1
    photos=$(deleted_photos "$folder") || return 1
    awk -F '\t' '
        FILENAME == ARGV[1] { deleted[$1] = 1; next }
        FILENAME == ARGV[2] { photo[$1] = 1; next }
        FILENAME == ARGV[3] { size[$1] = $2; next }
        { split($2, parts, "/") }
        $0 == "" || ($1 in deleted) || (parts[1] == "images" && parts[3] in photo) { next }
        !($2 in size) { print "missing: " $2; bad = 1; next }
        $3 != "-" && size[$2] != $3 { print "changed: " $2; bad = 1 }
        END { exit bad }
    ' <(cat "$folder/${4:-deleted.txt}" - <<<"$deleted") <(printf '%s\n' "$photos") "$3" - <<<"$required" >&2
}

# Fails, and names the files, unless the backup in `$1` is whole.
check_backup() {
    local folder=$1 key size time sum bad=0
    [ -f "$folder/database.dump" ] && [ -f "$folder/files.tsv" ] && [ -f "$folder/deleted.txt" ] ||
        die "$folder holds no finished backup."
    (cd "$folder" && sha256sum --quiet -c database.sha256) >&2 || die "changed: database.dump"

    while IFS=$tab read -r key size time sum; do
        if [ ! -f "$folder/files/$key" ]; then
            echo "missing: $key" >&2
            bad=1
        elif [ "$(sha256sum <"$folder/files/$key")" != "$sum  -" ]; then
            echo "changed: $key" >&2
            bad=1
        fi
    done <"$folder/files.tsv"

    check_required "$folder" "$folder/database.dump" "$folder/files.tsv" || bad=1
    [ "$bad" = 0 ] || die "The backup in $folder is not whole."
}
