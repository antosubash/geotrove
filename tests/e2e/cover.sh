#!/usr/bin/env bash
# Lets the converter of a running `docker compose up -d --wait` find faces and number plates, with the real models.
# It uses statues, toys and a drawing, never photos of people.
set -euo pipefail
cd "$(dirname "$0")/../.."

job=/scratch/e2e-cover/1 failed=0
in_worker() { docker compose exec -T convert-worker sh -c "$1"; }

in_worker "rm -rf ${job%/1} && mkdir -p $job/source"
names=(colosseum brick-wall statue-face drawn-street garden-gnomes)
for number in "${!names[@]}"; do
    in_worker "cat > $job/source/$number.jpg" < "tests/data/images/${names[number]}.jpg"
done
# The statue far away, and cut off through one of its faces. Only the converter has GDAL.
from_statue() {
    docker compose exec -T convert gdal_translate -q -of JPEG --config GDAL_PAM_ENABLED NO "${@:2}" \
        /vsistdin/ /vsistdout/ < tests/data/images/statue-face.jpg | in_worker "cat > $job/source/$1.jpg"
}
from_statue 5 -srcwin -768 -1024 2304 3072 -outsize 768 1024
from_statue 6 -srcwin 312 0 456 1024

photo='{"find":true,"areas":[]}'
order="{\"kind\":\"cover\",\"photos\":[$photo,$photo,$photo,$photo,$photo,$photo,$photo]}"
in_worker "touch $job/go && echo '$order' > $job/new && mv $job/new $job/job.json"
in_worker "for i in \$(seq 900); do [ -e $job/stopped ] && break; sleep 1; done"
result=$(in_worker "cat $job/result.json" || echo '{}')

# Takes what is expected, and a condition on the answer. In it, `shown` and `doubts` say what was found in a photo.
expect() {
    local lines='def shown($n): [.meta.photos[$n].areas[].shows]; def doubts($n): [.meta.photos[$n].unsure[].reason];'
    if jq -e "$lines $2" <<< "$result" > /dev/null; then echo "ok    $1"; else echo "FAIL  $1"; failed=1; fi
}
expect "three models looked" '.meta.models | length == 3 and all(.name != "" and .version != "")'
expect "nothing is covered in a photo of a building" 'shown(0) == [] and doubts(0) == []'
expect "nothing is covered in a photo of a wall" 'shown(1) == [] and doubts(1) == []'
expect "both faces of a statue are covered" 'shown(2) == ["face", "face"]'
expect "a number plate is covered" 'shown(3) == ["plate"]'
expect "a person without a face is doubtful" 'doubts(3) | index("person_without_face")'
expect "a vehicle without a plate is doubtful" 'doubts(3) | map(select(. == "vehicle_without_plate")) == ["vehicle_without_plate"]'
expect "a low score is doubtful" 'doubts(4) | index("low_score")'
expect "a small face is doubtful" 'doubts(5) | index("small_face")'
expect "a face at the edge is doubtful" 'doubts(6) | index("cut_off_face")'

# The middle of a face of the statue, in each size.
for size in full medium small; do
    file="$job/work/photos/2/$size.jpg"
    width=$(docker compose exec -T convert gdalinfo -json "$file" | jq '.size[0]')
    colours=$(docker compose exec -T convert gdallocationinfo -valonly "$file" $((width * 407 / 1000)) $((width * 313 / 1000)))
    if [ "$(wc -w <<< "$colours")" = 3 ] && awk '$1 > 24 { exit 1 }' <<< "$colours"; then
        echo "ok    the face is black in the $size copy"
    else
        echo "FAIL  the face is not black in the $size copy:" $colours
        failed=1
    fi
done

if [ "$failed" = 0 ]; then in_worker "rm -r ${job%/1}"; else echo "$result"; fi
exit "$failed"
