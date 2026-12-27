# shellcheck shell=bash
# What backup.sh and restore.sh share. A backup folder holds:
#
#   database.dump     the database, made by pg_dump
#   database.sha256   its checksum
#   files/            the files of the storage, under their keys
#   files.tsv         for each of them: key, size, time of change in the storage, SHA-256
#   deleted.txt       versions of the dump that were deleted before their files were copied

tab=$'\t'

die() {
    echo "$*" >&2
    exit 1
}

# psql in the database `$1`, running `$2`.
database_query() {
    docker compose exec -T db psql -U geotrove -d "$1" -v ON_ERROR_STOP=1 -X -qtAc "$2" </dev/null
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

# Prints a line for each file that the versions in a dump need: version id, key and size, or `-`
# for a file whose size the database does not know.
required_files() {
    docker compose exec -T db pg_restore --data-only --table=dataset_versions --table=images --file=- <"$1" |
        awk -F '\t' '
        /^COPY public\.(dataset_versions|images) / {
            columns = $0
            sub(/^COPY public\./, "", columns)
            table = columns
            sub(/ .*/, "", table)
            sub(/^[^(]*\(/, "", columns)
            sub(/\) FROM stdin;$/, "", columns)
            count = split(columns, names, ", ")
            for (i = 1; i <= count; i++) at[table, names[i]] = i
            next
        }
        table != "" && $0 == "\\." { if (table == "dataset_versions") found = 1; table = ""; next }
        table == "dataset_versions" {
            id = $at[table, "id"]
            status = $at[table, "status"]
            kind = $at[table, "kind"]
            # An upload that is not finished has no file yet.
            if (status == "uploading") next
            # An archive is deleted once its photos are stored, and they follow in the table `images`.
            if (kind == "images") { if (status == "ready") has_photos[id] = 1; next }
            print id "\t" $at[table, "original_key"] "\t" $at[table, "size_bytes"]
            if (status == "ready")
                print id "\tderived/" id "/" (kind == "raster" ? "raster.tif" : "vector.pmtiles") "\t-"
        }
        table == "images" {
            count_photos++
            version[count_photos] = $at[table, "version_id"]
            photo[count_photos] = $at[table, "id"]
            original[count_photos] = $at[table, "original_key"]
            run[count_photos] = $at[table, "current_run_id"]
        }
        END {
            if (!found) exit 1
            split("small medium full", sizes, " ")
            for (i = 1; i <= count_photos; i++) {
                if (!(version[i] in has_photos)) continue
                if (original[i] != "\\N") print version[i] "\t" original[i] "\t-"
                if (run[i] == "\\N") continue
                for (size in sizes)
                    print version[i] "\timages/" photo[i] "/" run[i] "/" sizes[size] ".jpg\t-"
            }
        }
    ' || die "Could not read the versions from $1."
}

# Names each file that the dump in `$2` needs and the list `$3` of the folder `$1` does not have.
# Returns 1 if there is one.
check_required() {
    local folder=$1 required
    # Callers test the result, which switches `set -e` off in here.
    required=$(required_files "$2") || return 1
    awk -F '\t' '
        FILENAME == ARGV[1] { deleted[$1] = 1; next }
        FILENAME == ARGV[2] { size[$1] = $2; next }
        $0 == "" || ($1 in deleted) { next }
        !($2 in size) { print "missing: " $2; bad = 1; next }
        $3 != "-" && size[$2] != $3 { print "changed: " $2; bad = 1 }
        END { exit bad }
    ' "$folder/${4:-deleted.txt}" "$3" - <<<"$required" >&2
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
