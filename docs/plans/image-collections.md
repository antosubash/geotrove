# Image collections plan

**Goal:** People keep collections of images next to GIS datasets, decide who sees them, and share only copies without faces, number plates or hidden file data. One public address shows every public image on any map.

**Spec:** [docs/design.md](../design.md). This plan adds to it, and names the two places where images differ from other datasets.

**Starts when** the access matrix (Task 9) of the [thin slice](thin-slice.md) passes, because every new route goes into that matrix. The [order of work](https://github.com/antosubash/geotrove/issues/25) says what comes when.

## Decisions

Made on 27 December 2026:

- The group that carries permissions is the **project** of the design. The dataset search screen keeps the name “Catalog”.
- Start small, with one archive of about 200 photos. Large collections come later.
- A person checks the images before each publication, and a bad one can be removed at any time.
- Images the model is unsure about are flagged with a reason. People can report images, and one screen shows all reports.
- Originals of images are deleted 30 days after the check, unless the owner keeps them.
- Images with an unknown licence may be uploaded, but never become public.

The rest of this plan is a proposal. The names, routes and tables under [Shared contracts](#shared-contracts) hold until a pull request changes them here.

## Tasks

| Task | Adds | Waits for |
| --- | --- | --- |
| Detection trial | **Done,** see [Trial results](#trial-results) | – |
| **Done:** [1. Private collections](#task-1-private-collections) ([#28](https://github.com/antosubash/geotrove/issues/28)) | Archive upload, removal of hidden file data, map for the owner | Tasks 4, 8 and 9 of the thin slice |
| [2. Projects](#task-2-projects) ([#29](https://github.com/antosubash/geotrove/issues/29)) | Project permissions, first for ordinary datasets, and the public level | Task 9 of the thin slice, and withdrawing a dataset ([#27](https://github.com/antosubash/geotrove/issues/27)) |
| **Done:** [3. Cleaning](#task-3-cleaning) ([#30](https://github.com/antosubash/geotrove/issues/30)) | Covering faces and plates, unsure flags | Task 1 |
| **Done:** [4. Checking](#task-4-checking) ([#31](https://github.com/antosubash/geotrove/issues/31)) | Checking screen, withholding, deleting; opens sharing of collections | Task 3 |
| [5. Reports](#task-5-reports) ([#32](https://github.com/antosubash/geotrove/issues/32)) | Reports by signed-in people, the reports screen | Tasks 2 and 4 |
| [6. Public address](#task-6-public-address) ([#33](https://github.com/antosubash/geotrove/issues/33)) | The public list, reports by guests | Tasks 2, 4 and 5 |

Tasks 1 and 2 can run side by side.

Task 3 uses the [chosen models](#detection-models).

| Part | First version | Later |
| --- | --- | --- |
| Images | Own ordinary photos, as JPEG with GPS data | Flickr, street view, scraped images, 360°, HEIC |
| Upload | One archive, within `upload_limit` | Many archives, table of places |
| Access | Private, shared with named people, or public | Internal, on request, groups |
| Cleaning | On the ordinary processor | Graphics card, a model we train |
| Check | A person looks at every image, unsure ones first | All unsure images plus a random sample |
| Unsure images | Low score, person without a face, vehicle without a plate, small or cut-off face | Disagreement between models, text such as phone numbers |
| Reports | Report form, and a screen with all reports | Trusted volunteers, corrections to place and date |
| Global address | One list, `/public/images.geojson` | Map tiles, counts per area, STAC |

## Path of an image

```mermaid
flowchart TB
  upload["Upload<br/>archive of images, later with a table of places and licences"]
  intake["Private intake<br/>nobody but the owner can open anything"]
  originals["Originals<br/>owner only, deleted after 30 days or kept"]
  clean["Cleaning, with no network<br/>covers faces and plates, writes a new image"]
  check["Check by a person"]
  withheld["Withheld<br/>hidden from all but the owner and checkers"]
  maps["Maps inside Geotrove"]
  public["Global public list"]
  upload --> intake --> clean --> check
  intake --> originals
  check --> withheld
  withheld -->|"area added by hand"| clean
  check -->|"access allows it"| maps
  check -->|"public project, and licence allows sharing"| public
```

## Shared contracts

**Tables**

| Table | Columns |
| --- | --- |
| `datasets` | gains `kind enum[data,images]`, `project_id nullable`, `agreed_access enum[shared,public] nullable`, `keep_originals bool`, false by default, `originals_announced_at` and `originals_announced_to`, both nullable, for when an email said that originals go and to which owner, `rights_confirmed_at nullable` for when the owner confirmed the right to upload |
| `dataset_versions` | `kind` gains `images`; gains `original_deleted_at nullable` for archives |
| `users` | gains `is_admin bool`, false by default, changed only by a console command |
| `access_logs` | gains `image_id nullable`; `user_id`, `version_id` and `bytes_from` become nullable; `action` gains the actions on images |
| `grants` | gains `role enum[viewer,editor]`, viewer by default |
| `images` | `id uuid, dataset_id, version_id, name, checksum, original_key nullable, original_ended_at nullable, current_run_id nullable, taken_at nullable, position geometry(Point,4326) nullable, direction nullable, licence nullable, credit nullable, source_url nullable, state enum[waiting,cleaned,checked,failed], failure_reason nullable, cover_tries, cover_after nullable, cover_areas jsonb nullable, withheld_at nullable, timestamps`, unique on dataset and checksum |
| `image_deletions` | `image_id, version_id, deleted_at, files_deleted_at nullable`, without foreign keys, for photos deleted one by one |
| `image_runs` | `id uuid, image_id, models jsonb, areas jsonb, unsure jsonb, checked_by nullable, checked_at nullable, created_at` |
| `projects` | `id uuid, name, owner_id, access enum[private,shared,public], timestamps` |
| `project_members` | `project_id, user_id, role enum[viewer,contributor], expires_at nullable`, unique on project and user |
| `image_reports` | `id uuid, dataset_id, image_id nullable, user_id nullable, email nullable, language nullable, reason enum[private,offensive,rights,mistake], hides bool, note nullable, decision enum[keep,withhold,corrected,deleted] nullable, kept_run_id nullable, decided_by nullable, decided_at nullable, created_at`. Still to come: `area jsonb nullable` |
| `report_notices` | Who was told about which report by email: `id, report_id, user_id, created_at`, one row for each pair |

`models` is a list such as `[{"name":"grounding-dino-base","version":"…"}]`, and is empty for the copies that were made before anything looked for faces. `areas` and `unsure` hold places with edges from 0 to 1 from the top left corner, always left, top, right and bottom. `areas` is `[{"edges":[0.1,0.2,0.3,0.4],"shows":"face"}]`, `"plate"`, or `"hand"` for what a person has marked. `unsure` has a `reason` in place of `shows`: `low_score`, `person_without_face`, `vehicle_without_plate`, `small_face`, `cut_off_face` or `too_large`. Only a place that is `too_large` is not covered. They never hold a cut-out of a face.

- **`agreed_access`** is what the owner of a dataset or collection has agreed to. Empty means held back. A project opens a dataset no further than this, so a project that becomes public later does not open what its owner agreed to share with members only. For an ordinary dataset without a project, it counts alone. A dataset that leaves its project is held back again, so the database refuses to delete a project that still has datasets. The [release 1 plan](release-1.md) adds a level for institute staff to both columns.
- **`licence` of an image** is a code from a fixed list in the code, which says for each licence whether it allows sharing. Empty means unknown, so the image is never public. If the uploader confirms that one licence holds for the whole archive, it is copied to each image. A collection without one licence for all photos says so in `datasets.licence`, and its images have none. A new licence of the collection also goes to the images that had the old one.
- **Withheld and hidden by a report are separate.** `withheld_at` is set by a checker, or by an administrator who decides a report, and cleared by a checker only. An image is also hidden while it has an undecided report with `hides`.
- **A report outlives its image.** Deleting the image empties `image_id` and decides its open reports as “deleted”.

**An archive is a version** of kind `images`, so it uses the upload routes and the statuses of the thin slice. The archive is stored as `originals/{ver}/source.photos.zip`. Unpacking and decoding happen in the image service, never in the worker, which has the storage's keys. The worker then stores the results and deletes the archive, because it holds every original. `GET /versions/{version}/download` answers 404 for this kind, to the owner too. The archive of a failed version is deleted as well, with whatever photos were stored of it; the hourly `conversions:clean` tries again if the storage did not answer. Two archives of one collection are stored one after the other, because the second must know which photos the first one added. `meta` of a ready version is `{"photos": 200, "duplicates": 1, "skipped": 2}`, where `photos` counts the new ones, and `duplicates` also those that the collection had already. A photo that could not be read counts as there too, so uploading the same file again does not try it again.

**A backup** holds the originals and copies of the photos of every ready version, but no archive. Its list of deleted photos keeps a restore from bringing them back.

**The image service is the converter.** A job for it has `{"kind":"images"}` in `job.json` and the archive as `source/source.zip`; the other files are those of [Task 4 of the thin slice](thin-slice.md#task-4-conversion). `size.json` holds 3 times what the photos unpack to, because a copy of a strongly compressed photo is larger than the photo. `meta` in `result.json` is:

```json
{
  "photos": [
    {
      "name": "bridge.jpg", "folder": "photos/0", "checksum": "…", "width": 4000, "height": 3000,
      "taken_at": "2024-05-31T14:03:09", "position": [16.37, 48.21], "direction": 275.5
    },
    { "name": "broken.jpg", "folder": "photos/1", "checksum": "…", "reason": "This photo is damaged or is not a JPEG file" }
  ],
  "duplicates": 1,
  "skipped": 2
}
```

- `folder` is in `work/` and holds `original.jpg`, and `full.jpg`, `medium.jpg` and `small.jpg` unless there is a `reason`. The longest side is 1,280 pixels in `medium` and 320 in `small`; smaller photos are not enlarged. `folder` and `checksum` (SHA-256) are `null` for a photo that could not be unpacked.
- `name` is the file name without its folders. It is for people only.
- `taken_at` is what the camera's clock showed, without a time zone. It, `position` (longitude, latitude) and `direction` (degrees from north, for some cameras magnetic north) are `null` if the photo does not say. A place at 0,0 counts as none.
- `duplicates` counts files that are in the archive twice, `skipped` those that are not named `.jpg` or `.jpeg`, or that macOS added.
- Limits: 2,000 photos in an archive, 100 MB and 120 million pixels in a photo, 2 minutes and 2 GB of memory to read one. An archive that claims to unpack to more than twice its size and 16 MB is refused. A photo over a limit fails alone. If all files together need more than the space set aside, the archive is refused. So is one that holds two files with the same path, of any type.

**Covering is another job of the converter.** `job.json` is `{"kind":"cover","photos":[{"areas":[[0.1,0.2,0.3,0.4]]},{"areas":[]}]}`. The photo at place *n* of the list is `source/{n}.jpg`, always a `full` copy and never the original, so that it also works when the original is gone. An area is left, top, right and bottom, from 0 to 1. At most 1,000 fit in one photo. `size.json` and `go` work as for an archive. `meta` in `result.json` is `{"photos":[{"folder":"photos/0"},{"reason":"…"}]}`, in the same order. The folder holds new copies in all three sizes, in which each area is a solid black block. A photo with a `reason` has none. An area outside the photo or without a size, or a photo without `areas`, ends the job without a result, so it never counts as covered.

**The same job also finds faces and plates,** in each photo that has `"find": true`. They are covered together with the given `areas`. `meta` then also names the models, and says for each photo what was found:

```json
{
  "models": [{ "name": "IDEA-Research/grounding-dino-base", "version": "12bdfa31…" }],
  "photos": [
    {
      "folder": "photos/0",
      "areas": [{ "edges": [0.1, 0.2, 0.3, 0.4], "shows": "face" }],
      "unsure": [{ "edges": [0.1, 0.2, 0.3, 0.4], "reason": "low_score" }]
    }
  ]
}
```

- `areas` are what was covered, without those that were given. `shows` is `face` or `plate`.
- `reason` is `low_score`, `person_without_face`, `vehicle_without_plate`, `small_face`, `cut_off_face` or `too_large`. The last one is not covered: a face over 60% of the photo with a score below 0.5, or a plate over 30%, is nearly always a mistake. The limits are in `services/convert/src/find.rs`.
- Without its models, or if one does not run, the job ends without a result. So a photo never counts as covered because nothing looked at it.
- The models are part of the converter's image, in `/usr/share/geotrove/models`. `services/convert/models/` pins and makes them. They run one after another in the sandbox of one photo, which may use 8 GB of address space; about 3 GB of memory is really used.

**The job `CoverPhotos`** has a queue and a worker of its own, `photo-worker`, and hands over 10 photos at a time. A photo is `waiting` until its covered copies are stored, and becomes `cleaned` in the same step that shows them, so a run that is stopped never shows an uncovered photo as covered. One that cannot be covered is `failed`. If a batch ends in an error, its photos are tried one by one after the others of its kind. Photos with places marked by hand come first. A photo that ends in an error on its own is tried again after 1 hour, then after longer waits, and is `failed` after about three days, also if the fault was the converter's. The hourly `conversions:clean` sends lost jobs again. It also deletes the uncovered copies, a day after they were replaced: a backup that has begun still needs them, and no route sends them.

**Storage keys:** `images/{version}/{image}/original.jpg` and `images/{version}/{image}/{run}/{small|medium|full}.jpg`, built from ids and never from a user's input.

**Routes.** “See” means the image or collection is visible to the person under [Access](#access). “Checker” means the owner of the collection, or someone with an `editor` grant on it. A role in a project never makes someone a checker. Everyone else gets the usual 404.

| Route | Who | Task |
| --- | --- | --- |
| `GET /datasets/{dataset}/images.geojson` | see | 1 |
| `GET /images/{image}/{small\|medium\|full}` | see | 1 |
| `GET /images/{image}/original` | owner | 1 |
| `PATCH /images/{image}` | owner, for the place; from Task 4 a checker too, for place and date only | 1 |
| `GET /projects`, `POST /projects` | signed in and verified | 2 |
| `GET /projects/{project}` | members; everyone if public | 2 |
| `PATCH` and `DELETE /projects/{project}`, `POST` and `DELETE` on its members | owner of the project | 2 |
| `GET` and `PATCH /datasets/{dataset}/project` for the project and `agreed_access` | owner of the dataset. Joining a project or agreeing to more needs to own the project or be a contributor, else 404. Agreeing to less and leaving always work | 2 |
| `GET /datasets/{dataset}/check` | checker | 4 |
| `POST /images/{image}/check` | checker | 4 |
| `POST /images/{image}/areas` | checker | 4 |
| `POST` and `DELETE /images/{image}/withhold` | checker | 4 |
| `DELETE /images/{image}` | owner | 4 |
| `PATCH /datasets/{dataset}/originals` for `keep_originals` | owner | 4 |
| `POST /images/{image}/reports` | see; a guest can send `email` along | 5, 6 |
| `GET /reports` | signed in and verified; lists only what the person checks | 5 |
| `GET /reports/mine` | signed in and verified; own reports with reason and outcome, without the image | 5 |
| `GET /admin/reports` | administrator; the undecided reports about checked images of all collections, with the owner's name but without title and file name | 5 |
| `GET /admin/reports/{report}/image` | administrator, while the report is undecided; the cleaned image, never the original | 5 |
| `POST /admin/reports/{report}/decision` | administrator; “withhold” or “keep” only, with `run` | 5 |
| `POST /reports/{report}/decision` | checker; takes `decision` and `run`, the copy they looked at, and answers 409 if that is not the current one; “delete” only by the owner | 5 |
| `GET /public/images.geojson` | everyone, always as a guest | 6 |
| `GET /public/images/{image}/{small\|medium\|full}` | everyone, always as a guest | 6 |

Images are sent with `Cache-Control: private, no-cache` and an `ETag` made from the run and the size, checked after access, like tiles.

### How images differ from other datasets

- A `ready` version never changes, but a collection can lose an image when someone objects. Images therefore have a table of their own instead of being files of a version. Each cleaned copy still never changes; cleaning again writes a new one.
- Originals are never modified, but those of images are deleted after 30 days unless the owner keeps them, because uncovered faces are personal data.

## Access

- **A collection starts held back.** Only the owner sees it, and people the owner names, as with datasets today.
- **It can follow its project.** Its owner agrees to members only or to public. Nobody else can agree for them, not even the owner of the project. Before agreeing, the owner sees how many images that opens.
- **A project** is private, for its owner only; shared, for its members; or public, for everyone.
- **Public changes a rule.** Only verified accounts could open datasets. Task 2 lets everyone open what is public.
- **Originals are for the owner only,** also in downloads. Everyone else gets cleaned images, from every route.
- **Nobody but the owner sees an image before it is cleaned,** and nobody but the owner and checkers before it is checked.
- **One place decides.** Rules for projects, collections and images join the conditions in `app/src/policies/dataset.rs`.
- **Counts and map dots** never include images the visitor may not see. The one exception: editors learn how many still wait to be covered, so that they know when they are done.
- **File names** are for the owner only. Editors and everyone else see a photo without one.
- **The licence** counts for each photo. All that a collection offers allow sharing, but “All rights reserved” and “Unknown or not the same for all photos”. Only the owner changes it, because another one can open photos to everyone.
- **AI assistants** see the details of a public collection, but no photos. The owner cannot let them read another one, and they cannot propose to open one or to change its licence.
- **Administrators** cannot open a collection for an hour with a reason, as they can a dataset, because it may hold photos that nobody has checked.
- **The access log** counts a collection as opened with its page, its map or any of its photos; for guests, only the page.

The table shows checked images. The columns are what the project allows and the owner of the collection agreed to; held back also stands for a private project.

| Who | Held back | Members only | Public |
| --- | --- | --- | --- |
| Owner | Cleaned images and originals | Cleaned images and originals | Cleaned images and originals |
| Editor of the collection | Cleaned images, also unchecked and withheld ones | The same | The same |
| Person named on the collection | Cleaned images | Cleaned images | Cleaned images |
| Project member, also the project's owner | Not found | Cleaned images | Cleaned images |
| Administrator | Only reported images, on the reports page of the administration | The same | The same, and as everyone else |
| Everyone else | Not found | Not found | Cleaned images whose licence allows sharing |

Staff who see a collection because it is open to [all staff](release-1.md) count like members, so the licence closes nothing to them.

### Rights by source

| Source | Usual problem | Starting rule |
| --- | --- | --- |
| Own photos and street surveys | Many faces and plates | Can be public after cleaning |
| Flickr | Licence differs per photo, and many require credit | Public only with a recorded open licence and credit |
| Commercial street view | Terms usually forbid copying and republishing | Not public |
| Scraped from the internet | Owner and licence often unknown | Not public until the rights are recorded per image |

This table is general knowledge. Check a source's terms before importing from it.

Geotrove does not scrape. People collect outside and upload an archive, later with a table of file name, place, date, licence, credit and source link. Images without a place go to a list to complete, never to 0,0.

## Cleaning

No model finds every face, so cleaning is a model plus a check by a person, and never a promise that an image is anonymous.

- **Faces and plates** are covered with a solid or coarse block in the pixels. A light blur can sometimes be undone.
- **Hidden file data,** such as GPS, serial numbers, the owner's name and a small preview, does not carry over, because the clean copy is written new from the pixels. Rotation and colour profile are applied first.
- **Names in titles, tags and file names** stay with the owner. Only credit that the licence requires is shown.
- **The image service runs like the converter:** without network, with sandboxes that see one batch only. In Task 1 each photo has its own, so that a photo which crashes the reader does not stop the others. Task 1 builds it for unpacking and clean copies, and Task 3 adds the models. Reuse the converter's sandbox and its hand-over through the scratch disk.
- **Later,** a better model can run over the clean copies again, also when the originals are gone.

### Unsure images

A face that the model misses entirely has no score, so the score alone is not enough. An image is flagged when:

- something has a low score; it is covered anyway
- a person or vehicle is found, but no face or plate on it
- faces are very small or cut off at the edge
- something that may be a face or a plate is too large to be covered
- later: a second model, or the same one on an enlarged copy, finds something else

The checker sees the area outlined and the reason in words, most doubtful first. Each decision is kept, to learn which reasons are useful. In the [measurement](#what-the-converter-misses) they caught every photo with something uncovered, but there were only four, and half of all photos had a flag. So they set the order of the check and do not replace it.

### Checking and removing

The owner checks, or someone the owner names as editor. Checkers see cleaned images only.

- **Check** says that a covered copy may be shown. `POST /images/{image}/check` names the `run` that was on the screen, and gets 409 if another copy has replaced it, so nobody approves a copy that they have not seen. The page shows one photo at a time, 60 in a list: those with something uncovered first, then those with the most doubts. `GET /datasets/{dataset}/check` takes `show=open|checked|withheld` and `skip`, the number of photos stepped over.
- **Withhold** hides an image from everyone but the owner and checkers at once, before or after sharing. It can be undone.
- **Cover more** marks a missed face or plate by hand and covers it in the full clean copy, so it also works when the original is gone. In the same transaction, the image goes from `checked` back to `waiting`, so the old copy is refused to others at once, also if the new run fails. `POST /images/{image}/areas` takes the `run` that was on the screen and up to 100 `areas`, each as left, top, right and bottom. They stay in `images.cover_areas` until a run has covered them. The models do not look again, so the new run names those that have looked before, and it comes before photos that still wait for the models. A doubt that lies wholly inside a marked place is settled and leaves `unsure`. Without `areas`, the same address tries a photo again that has failed.
- **Delete** removes the image and its original for good. Only the owner can do this, and confirms it in a dialog. The row goes at once, with a line in `image_deletions`. A job then removes the files, and the hourly `deletions:clean` repeats that for two hours, because a worker may still store copies. Uploading the same photo again adds it as a new one.

**Originals** of checked photos are deleted 30 days after the check, which counts anew when a photo is covered again. A photo that nobody has checked keeps its original. The owner can keep them all with `keep_originals`. A week before the first ones go, the owner gets an email about all photos that are checked by then, and their page says the same; a photo that is checked later waits for the next email. Nothing goes without an email that a mail server took at least eight days ago for the present owner. Without a `mail_server` nobody is told, so nothing goes that was not announced before. Nothing goes while the account of the owner is disabled. Someone whose account is enabled again, or who turns `keep_originals` on and off, is told anew. The hourly `deletions:clean` first empties `original_key`, so that nobody gets the file any more, and removes the file a day later, because a backup that has begun still needs it. `original_ended_at` marks those that wait for that.

The access log records who withheld or deleted what, and who ended that, as the actions `withhold`, `show_again` and `delete_photo`, with the file name of the photo.

## Reports

Everyone who can see an image can report it, on public images also guests. They pick a reason and can mark the spot.

| Reason | At once |
| --- | --- |
| Face, plate or other private information | Hidden until a checker decides |
| Offensive or dangerous content | Hidden until a checker decides |
| Copyright or wrong credit | Stays visible, top of the list |
| Wrong place, date or other mistake | Stays visible, joins the list |

- **One screen shows all reported images** that wait for a person, the urgent ones first, or only those of one collection. Checkers see those of their own collections. Administrators have a page of their own with all of them, and open each image with a click. The log records that as `admin_open_photo`, unless they can see the image anyway. More filters can follow once lists get long.
- **Decisions** are cover more, withhold, correct, keep, or delete, which only the owner can choose. A signed-in person sees the outcome in the list of their own reports. A guest who left an email address gets it by email.
- **Against misuse,** each person can send `reports_per_day` reports, and each network without a confirmed account `guest_reports_per_day`. Once a checker has kept an image after a report that hides, another report no longer hides it by itself, until the image is covered anew.
- **Each report is decided on its own.** An image stays hidden until the last one that hides it is decided. Deleting the image ends them all.
- **Privacy of the reporter:** besides the reporter, only checkers and administrators see the report. They are not told who sent it. A guest's email address is optional and is deleted when the report is closed. Only the email about the outcome still holds it until it is sent.

## The global address

The first version is `/public/images.geojson`, a list that QGIS, Leaflet and MapLibre can open. It is enough for a few thousand images: it holds the newest 5,000, and says how many there are. Later come `/public/images/{z}/{x}/{y}.png`, dots for any map tool, and `/public/images/tiles.json`, vector tiles whose dots can be clicked. Each accepts a project as a filter, `?project=` with its id. The page of a project shows that address.

- **An image appears only if** a guest may see it and it has a place: its collection is public, and so is the project if it is in one, it is cleaned and checked, it is neither withheld nor hidden by a report, and its licence allows sharing.
- **It ignores who is asking.** It always answers as for a guest, also when the visitor is signed in.
- **Other websites may load it,** without cookies. Of the pages and files, this applies to the public addresses only; the API answers other websites too, for a token. They have a request limit for each network address, which counts people with an account too: `guest_downloads` for the list, `guest_tiles` for its photos.
- **It reads from the database,** not from prepared files, so a withheld image is missing from the next request.
- **Caching follows the tile routes:** `no-cache` with an `ETag`. Copies that others saved stay with them, which is why the check comes before publishing.

The [STAC](https://stacspec.org/) standard can follow with the STAC and OGC access of release 2.

## Tests and results of each task

Each task writes the failing tests first, and adds its routes to the access matrix.

### Task 1: Private collections

**Tests**

- an archive of the committed photos in `tests/data/images`, with GPS written into copies, gives one dot per photo at the right place
- a photo stored on its side is upright in all three sizes
- the copies hold no EXIF, XMP, small preview or data after the end of the image
- a photo without GPS, or at 0,0, is in the list to complete and not on the map
- the same photo twice is kept once
- a damaged photo ends as `failed` with a readable reason, and the others still work
- an archive with too many files, or one that grows too large when unpacked, or a photo with too many pixels, fails before it fills disk or memory
- names in the archive such as `../x.jpg` never decide where a file goes, and archives inside the archive are not opened
- the service that unpacks and decodes has no network, and a batch cannot read the files of another
- sharing a collection is refused, by a grant and through a project
- after unpacking, the archive is gone from storage

**Done when** the owner sees about 200 photos on a map, and everyone else gets “not found”.

### Task 2: Projects

**Tests**

- every row of the table under [Access](#access) that applies to ordinary datasets
- a dataset is held back until its owner agrees, and a project that becomes public does not open one agreed for members only
- nobody can put a dataset into a project they do not own or contribute to, and the answer does not show whether the project exists
- a guest and an unverified account can open the page, tiles and download of a public dataset, and the download is logged without a person
- a member whose end date has passed gets 404
- a contributor whose end date has passed, or who was removed, can still take a dataset out of the project, but cannot open it further
- the project page and its counts leave out what the visitor may not see

**Done when** the access matrix covers private, shared and public projects.

### Task 3: Cleaning

**Tests**

- pixels inside every found area are covered in all three sizes
- photos with nothing to hide, such as `colosseum`, get no covered area
- each reason for being unsure has a photo that triggers it
- a run that is stopped halfway starts again and leaves no half-written copy
- a run holds which models and versions made it

Automated tests use the committed photos and staged or generated ones, never those in `private/`.

**Done when** no route gives an image that is not cleaned to anyone but the owner, and the share of missed faces and plates is measured and written down here.

### Task 4: Checking

**Tests**

- a cleaned image that is not checked is 404 for a person the collection is shared with
- withholding takes effect on the next request, also with `If-None-Match`, and can be undone
- covering more makes a new run, also without the original; it must be checked again, and the old copies are deleted
- after covering more, the old copy is refused to others before the new run ends, and also when it fails
- deleting removes the row, the original and all copies from storage
- originals are deleted 30 days after the check, unless the owner keeps them
- each row of the table under [Access](#access) for collections, if Task 2 is built
- the log records who withheld or deleted an image
- an editor can check and withhold, but gets 404 on originals and on deleting

**Done when** an image that is not checked, or is withheld, is refused to everyone but the owner and checkers.

### Task 5: Reports

**Tests**

- a privacy report hides the image from the next request on; a report of a wrong place does not
- an image withheld by a checker stays withheld when its report ends as “keep”, and one with two open privacy reports stays hidden until both are decided
- when an administrator decides “withhold”, the image stays hidden, and every other decision but “keep” is refused to them
- after a checker keeps the image, a second report does not hide it but is listed
- a person cannot report an image they cannot see, and the answer is the usual 404
- the reporter sees the outcome, but not the hidden image
- deleting a reported image keeps the report and its decision
- checkers see only reports of their own collections; the log records when an administrator opens an image that is not public
- too many reports from one person are refused

**Done when** a checker can work through all reports of their collections on one screen.

### Task 6: Public address

**Tests**

- one image for each condition under [The global address](#the-global-address) that is not met: each is missing from the list and 404 by its id, but one without a place is only missing from the list
- the owner, signed in, gets the same list as a guest
- another website may read the public addresses, and no other route
- a withheld image is missing from the next request

**Done when** the list opens in QGIS and on another website.

## Detection models

Decided on 27 December 2026. All three say Apache 2.0 on their model cards.

| Finds | Model | Used with |
| --- | --- | --- |
| Faces | [Grounding DINO base](https://huggingface.co/IDEA-Research/grounding-dino-base) | the words “human face”, score 0.2 and up |
| Plates | [OWLv2 base ensemble](https://huggingface.co/google/owlv2-base-patch16-ensemble) | the words “license plate”, score 0.08 and up |
| Plates | [RT-DETRv2 plate model](https://huggingface.co/justjuu/rtdetr-v2-license-plate-detection) | score 0.7 and up |

A plate is covered when either plate model finds it. A face box over 60% of the photo is dropped unless its score is at least 0.5, and a plate box over 30%. The photo then gets a flag. Each box grows by a tenth on every side.

The converter runs them from Rust with [ort](https://crates.io/crates/ort). Do not use [Ultralytics YOLO](https://pypi.org/project/ultralytics/): its AGPL 3.0 does not fit this project.

## Trial results

The chosen models find nearly all marked faces and plates. A person still needs to check each image.

Tested on 27 December 2026 with 200 [Open Images](https://storage.googleapis.com/openimages/web/index.html) photos, with 181 marked faces and 135 marked plates, and the 28 sample photos of [tests/data/images](../../tests/data/images/README.md). No photo is larger than 1,024 pixels. The scripts are in [tools/blur-trial](../../tools/blur-trial/README.md).

| Finds | Model | Found alone |
| --- | --- | --- |
| Faces | Grounding DINO base | 97% |
| Faces | SCRFD 34G, for non-commercial research only | 94% |
| Faces | YuNet | 91% |
| Faces | CenterFace | 90% |
| Plates | OWLv2 base ensemble | 97% |
| Plates | YOLO11x plate model, AGPL 3.0 | 85% |
| Plates | RT-DETRv2 plate model | 82% |
| Plates | YOLOS or LPD_YuNet plate model, or the text found on vehicles | at most 76% |

- “Found alone” is the best score limit for each model on all 200 photos, with a cap on how much of a photo it may cover. It is not always the limit in the chosen set.
- The chosen set found 175 of 181 faces and 133 of 135 plates.
- Models and score limits were chosen on half of the 200 photos. On the other half they found 97% of faces and 97% of plates.
- On the sample photos it found every marked face and plate. It also covers some things that are neither, and statues and paintings.
- It takes about 10 seconds a photo on 4 processor cores. A set of small models took 1.3, but found only 93% of faces and 80% of plates.
- Running every model together adds little and hides much more of each photo.
- The terms of the photos the models were trained on are not checked.
- Not tested: a DETR plate model, whose classes have no names, street view, large photos, and [EgoBlur](https://pypi.org/project/egoblur/), whose model files need an email address and agreement to a licence.

### What the converter misses

Measured on 28 December 2026 with the converter itself, on the same 200 photos. Something counts as found when at least half of its marked area is covered.

| | Marked | Found | Missed |
| --- | --- | --- | --- |
| Faces | 181 | 177 | 4, or 2% |
| Plates | 135 | 133 | 2, or 1% |

- The missed ones are in four photos, and all four have a flag to look at them. So do 110 of the 200 photos.
- Half of these photos helped to choose the models and limits, and all of them the flags. So expect somewhat more misses on other photos.
- The marks are not complete. Faces and plates that nobody marked are not counted.
- A photo takes about 16 seconds on 4 processor cores.

## What the first version must not forget

| Topic | Proposal | Task |
| --- | --- | --- |
| Rotation and colours | Apply them before hidden data is removed | 1 |
| The same photo twice | Compare checksums and skip exact copies | 1 |
| GPS missing, wrong or at 0,0 | List these photos and let the owner place them on the map | 1 |
| Right to upload | The uploader confirms it and picks a licence for each collection | 1 |
| Slow browsing | Make a small and a medium copy of each clean image | 1 |
| Objections without an account | The setting `help_contact` next to the report form | 6 |
| New reports go unnoticed | An email to checkers: at once when an image becomes hidden, and otherwise one a day at most, from `reports:tell` | 5 |

Later: round exact places, for example near homes or nests of rare species, find similar photos, link a photo to a feature of a dataset, and download a collection as cleaned images with a table of places and credits.

### For all datasets

Images showed some topics that the design does not cover yet:

- **Withdrawing** ([#27](https://github.com/antosubash/geotrove/issues/27)): done. The [release 1 plan](release-1.md#27-withdraw-and-delete) describes it.
- **Personal data in attribute tables:** before publishing, list the columns that look personal and ask the owner to confirm.
- **Reports** should use the same form and screen for datasets.
- **Owners who leave:** an administrator moves the dataset to a new owner, and the log records it.
- **Backups:** set how long they live, and repeat deletions after restoring one.

## What to know

- Real images with faces or plates are personal data, so they wait for the outside security review in the design. Someone who knows data protection law should look at scraped images.
- Never commit photos that show people or plates. `tests/data/images/fetch.sh` downloads some for trials by hand only.
- Speed, storage and upload size need a test of their own before a large collection is imported.
- [Panoramax](https://pypi.org/project/geovisio/) (MIT) is an open-source server for street photos, with collections, a STAC-compatible API and a slot for a blurring service. Running it beside Geotrove would mean a second set of accounts and access rules, so we build our own and learn from its API.
