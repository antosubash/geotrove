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
| [1. Private collections](#task-1-private-collections) ([#28](https://github.com/antosubash/geotrove/issues/28)) | Archive upload, removal of hidden file data, map for the owner | Tasks 4, 8 and 9 of the thin slice |
| [2. Projects](#task-2-projects) ([#29](https://github.com/antosubash/geotrove/issues/29)) | Project permissions, collections and datasets on one map | Withdrawing a dataset ([#27](https://github.com/antosubash/geotrove/issues/27)) |
| [3. Cleaning](#task-3-cleaning) ([#30](https://github.com/antosubash/geotrove/issues/30)) | Covering faces and plates, unsure flags | Task 1, and a decision on the detection models |
| [4. Checking](#task-4-checking) ([#31](https://github.com/antosubash/geotrove/issues/31)) | Checking screen, withholding, deleting | Task 3 |
| [5. Reports](#task-5-reports) ([#32](https://github.com/antosubash/geotrove/issues/32)) | Reports by signed-in people, the reports screen | Tasks 2 and 4 |
| [6. Public address](#task-6-public-address) ([#33](https://github.com/antosubash/geotrove/issues/33)) | The public list, reports by guests | Tasks 2, 4 and 5 |

Task 3 needs a better plate detector first, because the free ones miss too many plates.

| Part | First version | Later |
| --- | --- | --- |
| Images | Own ordinary photos, as JPEG with GPS data | Flickr, street view, scraped images, 360°, HEIC |
| Upload | One archive, within `UPLOAD_MAX_BYTES` | Many archives, table of places |
| Access | Private, shared with named people, or public | Internal, on request, groups |
| Cleaning | On the ordinary processor | Graphics card, a model we train |
| Check | A person looks at every image, unsure ones first | All unsure images plus a random sample |
| Unsure images | Low score, person without a face, small or cut-off face | Second model, text such as phone numbers |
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
| `datasets` | gains `kind enum[data,images]`, `credit nullable`, `project_id nullable`, `follows_project bool`, false by default |
| `grants` | gains `role enum[viewer,editor]`, viewer by default |
| `images` | `id uuid, dataset_id, version_id, name, checksum, original_key nullable, current_run_id nullable, taken_at nullable, position geometry(Point,4326) nullable, direction nullable, licence nullable, credit nullable, source_url nullable, state enum[waiting,cleaned,checked,failed], failure_reason nullable, withheld_at nullable, timestamps`, unique on dataset and checksum |
| `image_runs` | `id uuid, image_id, models jsonb, areas jsonb, unsure jsonb, checked_by nullable, checked_at nullable, created_at` |
| `projects` | `id uuid, name, owner_id, access enum[private,shared,public], timestamps` |
| `project_members` | `project_id, user_id, role enum[viewer,editor], expires_at nullable`, unique on project and user |
| `image_reports` | `id uuid, image_id, user_id nullable, email nullable, reason, area jsonb nullable, note, decision nullable, decided_by nullable, decided_at nullable, created_at` |

`areas` and `unsure` hold boxes from 0 to 1 from the top left corner, as `boxes.csv` in `tests/data/images` does; `unsure` adds a reason to each. They never hold a cut-out of a face.

**An archive is a version** of kind `images`, so it uses the upload routes and the statuses of the thin slice. The worker unpacks it, then deletes the archive, because it holds every original. `GET /versions/{version}/download` answers 404 for this kind, to the owner too.

**Storage keys:** `images/{image}/original.jpg` and `images/{image}/{run}/{small|medium|full}.jpg`, built from ids and never from a user's input.

**Routes.** “See” means the image or collection is visible to the person under [Access](#access). “Checker” means the owner or an editor. Everyone else gets the usual 404.

| Route | Who | Task |
| --- | --- | --- |
| `GET /datasets/{dataset}/images.geojson` | see | 1 |
| `GET /images/{image}/{small\|medium\|full}` | see | 1 |
| `GET /images/{image}/original` | owner | 1 |
| `PATCH /images/{image}` for place, date, licence and credit | owner | 1 |
| `GET /projects`, `POST /projects` | signed in and verified | 2 |
| `GET /projects/{project}` | members; everyone if public | 2 |
| `PATCH /projects/{project}`, `POST` and `DELETE` on its members | owner of the project | 2 |
| `PATCH /datasets/{dataset}/project` | owner of the dataset | 2 |
| `GET /datasets/{dataset}/check` | checker | 4 |
| `POST /images/{image}/check` | checker | 4 |
| `POST /images/{image}/areas` | checker | 4 |
| `POST` and `DELETE /images/{image}/withhold` | checker | 4 |
| `DELETE /images/{image}` | owner | 4 |
| `POST /images/{image}/reports` | see | 5 |
| `GET /reports` | signed in and verified; lists only what the person checks, or all for an administrator | 5 |
| `POST /reports/{report}/decision` | checker | 5 |
| `GET /public/images.geojson` | everyone, always as a guest | 6 |
| `GET /public/images/{image}/{small\|medium\|full}` | everyone, always as a guest | 6 |

Images are sent with `Cache-Control: private, no-cache` and an `ETag` made from the run and the size, checked after access, like tiles.

### How images differ from other datasets

- A `ready` version never changes, but a collection can lose an image when someone objects. Images therefore have a table of their own instead of being files of a version. Each cleaned copy still never changes; cleaning again writes a new one.
- Originals are never modified, but those of images are deleted after 30 days unless the owner keeps them, because uncovered faces are personal data.

## Access

- **A collection starts held back.** Only the owner sees it, and people the owner names, as with datasets today.
- **It can follow its project.** The owner turns this on. Before a project becomes public, the owner sees how many images that opens.
- **Originals are for the owner only,** also in downloads. Everyone else gets cleaned images, from every route.
- **Nobody but the owner sees an image before it is cleaned,** and nobody but the owner and checkers before it is checked.
- **One place decides.** Rules for projects, collections and images join the conditions in `app/src/policies/dataset.rs`.
- **Counts and map dots** never include images the visitor may not see.
- **AI assistants** follow the rule in the design, and never get originals.

| Who | Held-back collection | Follows a members-only project | Follows a public project |
| --- | --- | --- | --- |
| Owner | Cleaned images and originals | Cleaned images and originals | Cleaned images and originals |
| Person named on the collection | Cleaned images | Cleaned images | Cleaned images |
| Project member | Not found | Cleaned images | Cleaned images |
| Everyone else | Not found | Not found | Cleaned images whose licence allows sharing |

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
- **Exact places** can be rounded, for example near homes or nests of rare species.
- **It runs like the converter:** a separate service without network, with one sandbox per batch. Reuse the converter's sandbox and its hand-over through the scratch disk.
- **Later,** a better model can run over the clean copies again, also when the originals are gone.

### Unsure images

A face that the model misses entirely has no score, so the score alone is not enough. An image is flagged when:

- something has a low score; it is covered anyway
- a person or vehicle is found, but no face or plate on it
- faces are very small, blurred or cut off at the edge
- a second model, or the same one on an enlarged copy, finds something else

The checker sees the area outlined and the reason in words, most doubtful first. Each decision is kept, to learn which reasons are useful. The trial shows that these flags miss most photos with an uncovered plate, so they set the order of the check and do not replace it.

### Checking and removing

The owner checks, or someone the owner names as editor. Checkers see cleaned images only.

- **Withhold** hides an image from everyone but the owner and checkers at once, before or after sharing. It can be undone.
- **Cover more** marks a missed face or plate by hand and cleans the image again.
- **Delete** removes the image and its original for good. Only the owner can do this.

The access log records who withheld or deleted what.

## Reports

Everyone who can see an image can report it, on public images also guests. They pick a reason and can mark the spot.

| Reason | At once |
| --- | --- |
| Face, plate or other private information | Hidden until a checker decides |
| Offensive or dangerous content | Hidden until a checker decides |
| Copyright or wrong credit | Stays visible, top of the list |
| Wrong place, date or other mistake | Stays visible, joins the list |

- **One screen shows all reported images,** with filters for project, reason, state and age. Checkers see those of their own collections, administrators see all. The log records when an administrator opens a private image.
- **Decisions** are cover more, withhold, delete, correct or keep. The person who reported can see the outcome.
- **Against misuse,** reports are limited per person and network. Once a checker has kept an image, another report no longer hides it by itself.
- **Privacy of the reporter:** only checkers and administrators see the report. A guest's email address is optional and is deleted when the report is closed.

## The global address

The first version is `/public/images.geojson`, a list that QGIS, Leaflet and MapLibre can open. It is enough for a few thousand images. Later come `/public/images/{z}/{x}/{y}.png`, dots for any map tool, and `/public/images/tiles.json`, vector tiles whose dots can be clicked. Each accepts a project as a filter.

- **An image appears only if** its project is public, its collection follows the project, it is cleaned and checked and not withheld, and its licence allows sharing.
- **It ignores who is asking.** It always answers as for a guest, also when the visitor is signed in.
- **Other websites may load it,** without cookies. This applies to the public addresses only. They have a request limit.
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
- sharing a collection is refused until Task 4 is built
- after unpacking, the archive is gone from storage

**Done when** the owner sees about 200 photos on a map, and everyone else gets “not found”.

### Task 2: Projects

**Tests**

- every row of the table under [Access](#access) that needs no image, for datasets and collections
- a new dataset or collection does not follow its project until its owner says so
- a member whose end date has passed gets 404
- the project page and its counts leave out what the visitor may not see
- making a project public shows first which datasets and how many images it opens

**Done when** the access matrix covers private, shared and public projects.

### Task 3: Cleaning

**Tests**

- pixels inside every found area are covered in all three sizes
- `statue-face` and `garden-gnomes` may be covered, and are then flagged; photos with nothing to hide come out unchanged
- each reason for being unsure has a photo that triggers it
- a run that is stopped halfway starts again and leaves no half-written copy
- the service has no network, and a batch cannot read the files of another

Automated tests use the committed photos and staged or generated ones, never those in `private/`.

**Done when** no route gives an image that is not cleaned to anyone but the owner, and the share of missed faces and plates is measured and written down here.

### Task 4: Checking

**Tests**

- a cleaned image that is not checked is 404 for a person the collection is shared with
- withholding takes effect on the next request, also with `If-None-Match`, and can be undone
- covering more makes a new run, which must be checked again; the old copies are deleted
- deleting removes the row, the original and all copies from storage
- originals are deleted 30 days after the check, unless the owner keeps them
- an editor can check and withhold, but gets 404 on originals and on deleting

**Done when** an image that is not checked, or is withheld, is refused to everyone but the owner and checkers.

### Task 5: Reports

**Tests**

- a privacy report hides the image from the next request on; a report of a wrong place does not
- after a checker keeps the image, a second report does not hide it but is listed
- a person cannot report an image they cannot see, and the answer is the usual 404
- checkers see only reports of their own collections; the log records when an administrator opens a private image
- too many reports from one person are refused

**Done when** a checker can work through all reports of their collections on one screen.

### Task 6: Public address

**Tests**

- one image for each condition under [The global address](#the-global-address) that is not met: each is missing from the list and 404 by its id
- the owner, signed in, gets the same list as a guest
- another website may read the public addresses, and no other route
- a withheld image is missing from the next request

**Done when** the list opens in QGIS and on another website.

## Trial results

Free models find most faces, but miss too many number plates. Both still need a person to check each image.

Tested on 27 December 2026 with 200 [Open Images](https://storage.googleapis.com/openimages/web/index.html) photos, with 181 marked faces and 135 marked plates, and the 28 sample photos of [tests/data/images](../../tests/data/images/README.md). No photo is larger than 1,024 pixels. Settings were picked on the same photos, so real results are likely somewhat worse.

| What | Method | Found |
| --- | --- | --- |
| Faces | YuNet alone | 88% |
| Faces | YuNet and CenterFace, each also on an enlarged copy | 93% |
| Plates | LPD_YuNet alone, trained on Chinese plates | 45% |
| Plates | Text found on vehicles, plus LPD_YuNet | 80% |
| Plates | Cover every whole vehicle | 100%, but hides 39% of the average photo |

- Faces of 32 pixels or more: 95% found. Smaller ones: 15 of 20.
- The full set of models took about 1.3 seconds a photo on 4 processor cores.
- In the sample photos it missed two side-on faces, and plates on a bus and two cars. It covered statues and a painting, which should stay sharp.
- The unsure flags caught 8 of 9 photos with a missed face, but only 8 of 26 with a missed plate. They also flagged 111 of the 200 photos.
- The code and models used are under MIT or Apache 2.0. The terms of the photos they were trained on are not checked.
- Not tested: running the models from Rust, street view, large photos, and [EgoBlur](https://pypi.org/project/egoblur/), whose model files need an email address and agreement to a licence.

Other candidates are [RF-DETR](https://pypi.org/project/rfdetr/) (Apache 2.0), which we would train ourselves, and not [Ultralytics YOLO](https://pypi.org/project/ultralytics/), whose AGPL 3.0 does not fit this project. Models should run from Rust, for example with [ort](https://crates.io/crates/ort). If that fails, a small Python program inside the sandbox is the fallback, an exception like GDAL.

## What the first version must not forget

| Topic | Proposal | Task |
| --- | --- | --- |
| Rotation and colours | Apply them before hidden data is removed | 1 |
| The same photo twice | Compare checksums and skip exact copies | 1 |
| GPS missing, wrong or at 0,0 | List these photos and let the owner place them on the map | 1 |
| Right to upload | The uploader confirms it and picks a licence for each collection | 1 |
| Slow browsing | Make a small and a medium copy of each clean image | 1 |
| Objections without an account | A public contact address next to the report form | 6 |
| New reports go unnoticed | An email to checkers, at most once a day except for privacy reports | 5 |

Later: find similar photos, link a photo to a feature of a dataset, and download a collection as cleaned images with a table of places and credits.

### For all datasets

Images showed some topics that the design does not cover yet:

- **Withdrawing** ([#27](https://github.com/antosubash/geotrove/issues/27)): an owner should be able to withdraw a shared version or delete a dataset. The page then says it was withdrawn, but only to people who could already see it. This is needed before anything is public.
- **Personal data in attribute tables:** before publishing, list the columns that look personal and ask the owner to confirm.
- **Reports** should use the same form and screen for datasets.
- **Owners who leave:** an administrator moves the dataset to a new owner, and the log records it.
- **Backups:** set how long they live, and repeat deletions after restoring one.

## What to know

- Real images with faces or plates are personal data, so they wait for the outside security review in the design. Someone who knows data protection law should look at scraped images.
- Never commit photos that show people or plates. `tests/data/images/fetch.sh` downloads some for trials by hand only.
- Speed, storage and upload size need a test of their own before a large collection is imported.
- [Panoramax](https://pypi.org/project/geovisio/) (MIT) is an open-source server for street photos, with collections, a STAC-compatible API and a slot for a blurring service. Running it beside Geotrove would mean a second set of accounts and access rules, so we build our own and learn from its API.
