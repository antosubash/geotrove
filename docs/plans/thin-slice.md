# Geotrove Thin Slice Implementation Plan

**Goal:** One large raster and one large vector file can each be uploaded, kept private, shared with one colleague and viewed on a map, while anyone without access gets "not found".

**Architecture:** One Laravel for Rust app does everything a user can reach: accounts, datasets, access rules, uploads, map tiles and downloads. It checks access on every request. The same program, started as a queue worker, moves files between storage and scratch disk. A separate converter with no network turns originals into map-ready files.

**Tech Stack:** Rust (stable, 1.99 or later), Laravel for Rust 0.7 (crate `laravel-rust`, pinned to an exact version), Inertia with React and TypeScript, Base UI, PostgreSQL 16+ with PostGIS, aws-sdk-s3, object_store 0.14, async-tiff 0.4, pmtiles 0.28, GDAL 3.9+, tippecanoe-rs 2.83, bubblewrap, MapLibre GL JS, SeaweedFS for local S3.

**Spec:** [docs/design.md](../design.md)

## Global Constraints

- Every upload starts private to its owner. This slice has only two access levels: private and shared with named people.
- A person who may not see a dataset gets HTTP 404, never 401 or 403. The answer is the same as for a dataset that does not exist.
- Every request for a page, tile, part or download checks access itself. No response lets a later request skip the check.
- Only accounts with a verified email address can own, receive or open datasets. (Since #29, everyone can open public ones.)
- Originals are never modified. A version never changes once its status is `ready`.
- The largest file accepted is set by the setting `upload_limit`, by default 1,000,000,000 (1 GB). No other place in the code or the pages holds this number.
- The limit will rise to 300 GB later, so no code path may hold a whole file in memory or stop working above 1 GB.
- Only the Laravel app publishes a port. The converter has no network at all, and each conversion sees only its own files.
- Tests start from the shared files in `tests/data/` (see its README) and never change them. Anything else a test needs is made from those files or generated. All test data is public or generated. No restricted or personal data in the repository, fixtures or demo instance; openly licensed data keeps its notice in the README.
- Accepted uploads in this slice: GeoTIFF (`.tif`, `.tiff`) and GeoPackage (`.gpkg`).
- Licence: Apache 2.0.

## Review Focus

1. **A dropped transfer.** Uploads and downloads continue where they stopped, also hours later. Tests: Tasks 3, 7 and 10.
2. **A file that is not what its name says,** such as a renamed ZIP or a truncated GeoTIFF. The version ends as `failed` with a readable reason, and nothing hangs. Test: Task 4.
3. **A file made to attack GDAL.** It cannot reach the network, storage or anyone else's files. Test: Task 4.
4. **A raster with no coordinate system.** It fails with "This file has no coordinate system", rather than appearing at 0,0. Test: Task 4.
5. **A raster without a no-data value.** The empty edges that conversion adds are transparent, not drawn as zeros. Tests: Tasks 4 and 5.
6. **Access removed while the map is open or a download runs.** The next tile and the next 64 MiB are refused, and the page says access has ended. Tests: Tasks 5, 7 and 8.
7. **Heavy map traffic.** Signing in and opening pages stay fast while many tiles are drawn. Test: Task 5.

## Decisions already tested

A 32-bit decimal raster in UTM was converted with GDAL's COG driver using `TILING_SCHEME=GoogleMapsCompatible`. Results:

- Each overview matches one web map zoom level exactly, so **the tile code never reprojects**.
- Block edges do **not** always match map tile edges on overviews. One map tile can touch up to four blocks, so the renderer must assemble them.
- 500 random points matched the original to within one pixel.

Further tests on the files in `tests/data/`, with GDAL 3.8.4:

- Conversion pads a raster to whole blocks. Without a no-data value, GDAL fills the padding with 0, which would look like real data. `-a_nodata nan` for decimal rasters and `ADD_ALPHA=YES` for whole-number rasters both keep the padding apart.
- FlatGeobuf refuses a layer that mixes polygons and multipolygons, which many ordinary GeoPackages do. `-nlt GEOMETRY` accepts it.
- Conversion needed 2.4 to 6.1 times the size of the source on scratch disk. It depends on how far the raster is enlarged to reach the next zoom level, so a fixed factor is not safe.

manby and freestiler keep features in memory, so vector tiles use tippecanoe-rs, which works from temporary disk. The C++ tippecanoe takes the same options and can replace it.

## Laravel for Rust: what to know

- It is in beta, and versions before 1.0 may break things. Read the guides of the pinned version, which ship inside the crate under `docs/`, not guides for the PHP framework.
- **Its default 404s give hidden datasets away.** In JSON, a missing record answers "No query results for model `Dataset` with the key …", while `Access::deny_as_not_found()` answers "Not Found". So handlers never take a `Dataset` or `DatasetVersion` as an argument. They load them with `visible_or_404`, `editable_or_404` or `managed_or_404`, which answer every refusal with `laravel::abort(404)`.
- Handlers for dataset routes take `Auth<User>`, not `Authenticated<User>`, because the latter sends guests to sign-in instead of answering 404.
- Its storage stops at about 84 GB per file (10,000 parts of 8 MiB) and has no uploads that a browser can resume. Large files therefore use the `aws-sdk-s3` client of Laravel's own `s3` disk, through `LargeFiles`.
- It answers 503 when a handler takes over 30 seconds, which includes reading the body, and it limits bodies to 2 MB. The routes for parts and for `complete` need limits of their own.
- Requests other than `GET` need the CSRF token over plain HTTP. `fetch` does not send it by itself, so the uploader copies the `XSRF-TOKEN` cookie into the `X-XSRF-TOKEN` header.
- The pages are built from the components in `app/resources/js/components/ui`, on Base UI. The starter kit that the app began with still targets `laravel-rust` 0.1, so move its code to the pinned version with the crate's `docs/upgrade.md`.

## File Structure

```
geotrove/
  docker-compose.yml            all services, networks and volumes
  docs/design.md                the design
  Cargo.toml                    workspace of the three crates below
  app/                          Laravel for Rust application, web and queue worker
    database/migrations/        tables
    src/models/                 Dataset, DatasetVersion, Grant, AccessLog
    src/policies/dataset.rs     the only place access is decided
    src/services/large_files.rs           multipart uploads and ranged reads on S3
    src/services/scratch.rs               disk space and folders shared with the converter
    src/services/conversions.rs           finds lost conversions
    src/services/fair_queue.rs            lets people take turns
    src/jobs/convert_version.rs           moves files between storage and scratch
    src/http/handlers/                    datasets, grants, uploads, tiles, downloads
    resources/js/lib/uploader.ts          resumable upload in the browser
    resources/js/lib/dataset-map.ts       MapLibre map
    resources/js/pages/datasets/          React pages
  crates/tiles/                 draws tiles from map-ready files (crate geotrove-tiles)
    src/raster/{cog,window,render}.rs
    src/vector.rs               PMTiles
  services/convert/             converter (crate geotrove-convert)
    src/{main,job,sandbox,grid,raster,vector}.rs
  tests/data/                   ten small public datasets shared by all tests
  tests/e2e/                    browser test, network check, large-file run
```

`crates/tiles` knows nothing about Laravel, users or access. It can be tested alone, and could move to servers of its own if map traffic ever requires it.

## Shared contracts

**Storage keys:** `originals/{ver}/source.{tif|gpkg}`, with the other endings of [release 1](release-1.md#46-more-vector-formats), `derived/{ver}/raster.tif`, `derived/{ver}/vector.pmtiles`, `derived/{ver}/table-{i}.parquet`. The app builds them from the version id and never from a user's input.

**Routes.** All are in the `web` group and use the session. "See" means the owner or someone with a valid grant.

| Route | Who | Task |
| --- | --- | --- |
| `GET /datasets`, `POST /datasets` | signed in and verified | 2 |
| `GET /datasets/create` | signed in and verified | 8 |
| `GET /datasets/{dataset}` | see | 2 |
| `POST /datasets/{dataset}/grants`, `DELETE /datasets/{dataset}/grants/{grant}` | owner | 2 |
| `POST /datasets/{dataset}/versions` | owner | 3 |
| `GET /versions/{version}/parts` | owner | 3 |
| `PUT /versions/{version}/parts/{n}` | owner | 3 |
| `POST /versions/{version}/complete` | owner | 3 |
| `DELETE /versions/{version}/upload` | owner | 3 |
| `GET /versions/{version}/raster/{z}/{x}/{y}?min=&max=&ramp=&hidden=` | see | 5 |
| `GET /versions/{version}/vector/{z}/{x}/{y}` | see | 6 |
| `GET /versions/{version}/download` | see | 7 |

Tiles and downloads of a version that is not `ready` answer 409 to people who may edit the dataset, and 404 to all others.

---

### Task 1: Running skeleton and accounts

**Files:**
- Create: `docker-compose.yml`, `LICENSE`, `.github/workflows/ci.yml`; modify `README.md`, `.gitignore`
- Create: `app/` (Laravel for Rust with its official [React starter kit](https://github.com/laravel/laravel-rust-flux-react), whose MIT code covers registration, login and password reset), `crates/tiles/`, `services/convert/`, and the workspace `Cargo.toml`
- Test: `app/tests/accounts.rs`, `tests/e2e/network.sh`

**Interfaces:**
- Produces: compose services `app` (port 8000), `worker`, `convert-worker` and `scheduler` (the same image, running `queue:work`, `queue:work --queue=conversions` and `schedule:work`), `convert`, `db`, `storage`; volume `scratch` mounted at `/scratch` in `convert-worker`, `scheduler` and `convert`; bucket `geotrove`.
- Produces: `GET /up`, Laravel's health route.

- [x] **Step 1: Write the failing account tests**
  - `/up` answers 200
  - a person can register, sign in and sign out
  - a new account is not verified until its owner opens the link in the email
  - an unverified account that opens `/datasets` is asked to verify first
- [x] **Step 2: Run** `cargo test --test accounts` in `app/` → FAIL.
- [x] **Step 3: Implement** from the starter kit, and add email verification as in the crate's `docs/verification.md`.
- [x] **Step 4: Write `docker-compose.yml`.** `convert` has `network_mode: none`. `worker`, `db` and `storage` publish no ports. `convert` runs as a non-root user with a read-only root filesystem. The converter runs `bwrap` (bubblewrap) for each job, so check here that it starts inside the container. If it cannot, start one container per job from a small launcher outside the app and the worker, and record that choice in the design.
- [x] **Step 5: Write `tests/e2e/network.sh`** asserting that:
  - `docker compose port db 5432` and `docker compose port storage 8333` return nothing
  - `docker compose exec convert getent hosts storage` fails
- [x] **Step 6: Run** `docker compose up -d --wait && bash tests/e2e/network.sh && cargo test` → PASS.
- [x] **Step 7: Add the build and test commands to `AGENTS.md`,** then commit. `git commit -m "add running skeleton"`

### Task 2: Datasets and access rules

**Files:**
- Create: migrations and models `Dataset`, `DatasetVersion`, `Grant`; `app/src/policies/dataset.rs`; handlers `datasets` and `grants` in `app/src/http/handlers/`
- Test: `app/tests/dataset_access.rs`

**Interfaces:**
- Produces: `datasets(id uuid, owner_id, title, description, licence, timestamps)`
- Produces: `dataset_versions(id uuid, dataset_id, number int, kind enum[raster,vector], status enum[uploading,converting,ready,failed], failure_reason, original_key, original_name, size_bytes bigint, convert_bytes bigint nullable, upload_id, meta jsonb, footprint geometry(Polygon,4326))`
- Produces: `grants(id, dataset_id, user_id, expires_at nullable)`, unique on dataset and user
- Produces: `DatasetPolicy::view(visitor: &Visitor, dataset: &Dataset) -> laravel::Result<Access>`, `::edit(...)` and `::manage(...)`, all denying with `Access::deny_as_not_found()`. [#67](release-1.md#shared-names) replaced the user with a `Visitor`.
- Produces: `Dataset::visible_to(visitor: &Visitor) -> db::Condition`. It matches nothing for a guest or an unverified account. (Since #29, it matches public datasets.)
- Produces: `Dataset::visible_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Dataset>`, and `managed_or_404` in the same form, for the owner only
- Produces: `DatasetVersion::visible_or_404` and `::managed_or_404` in the same form, for routes that hold only a version id

- [x] **Step 1: Write the failing tests**

```rust
use laravel::testing::prelude::*;

// `user()`, `dataset_of(&owner)` and `grant(&dataset, &user, expires_at)` are helpers
// in tests/support/mod.rs that build rows with `create!`. `user()` is verified.

#[laravel::test]
async fn a_private_dataset_is_hidden_from_everyone_but_its_owner(app: Application) -> laravel::Result<()> {
    let (owner, stranger) = (user().await?, user().await?);
    let url = format!("/datasets/{}", dataset_of(&owner).await?.id);

    app.get(&url).acting_as(&owner).await.assert_ok();
    app.get(&url).acting_as(&stranger).await.assert_not_found();
    app.get(&url).await.assert_not_found();
    Ok(())
}

#[laravel::test]
async fn a_hidden_and_a_missing_dataset_answer_the_same(app: Application) -> laravel::Result<()> {
    let stranger = user().await?;
    let hidden = format!("/datasets/{}", dataset_of(&user().await?).await?.id);
    let missing = format!("/datasets/{}", laravel::str::uuid());

    let hidden = app.get(&hidden).header("accept", "application/json").acting_as(&stranger).await;
    let missing = app.get(&missing).header("accept", "application/json").acting_as(&stranger).await;

    hidden.assert_not_found();
    missing.assert_not_found();
    assert_eq!(hidden.json(), missing.json());
    Ok(())
}

#[laravel::test]
async fn a_grant_counts_until_it_expires(app: Application) -> laravel::Result<()> {
    let (dataset, colleague) = (dataset_of(&user().await?).await?, user().await?);
    grant(&dataset, &colleague, Some(laravel::now().plus(1.day()))).await?;
    let url = format!("/datasets/{}", dataset.id);

    app.get(&url).acting_as(&colleague).await.assert_ok();
    app.travel(2.days());
    app.get(&url).acting_as(&colleague).await.assert_not_found();
    Ok(())
}

#[laravel::test]
async fn a_colleague_cannot_share_the_dataset_further(app: Application) -> laravel::Result<()> {
    let (dataset, colleague) = (dataset_of(&user().await?).await?, user().await?);
    grant(&dataset, &colleague, None).await?;

    app.post(&format!("/datasets/{}/grants", dataset.id))
        .form([("email", "x@example.org")])
        .acting_as(&colleague)
        .await
        .assert_not_found();
    Ok(())
}
```

The code shows what to test. Adjust names to the pinned version where they differ. Repeat the second test for an HTML and an Inertia request.

Also test that an unverified account with a grant gets 404, and that sharing with an unverified account answers the same as sharing with an unknown address.
- [x] **Step 2: Run.** `cargo test --test dataset_access`, run in `app/` → FAIL.
- [x] **Step 3: Implement.** `GET /datasets` filters in SQL with the scope `Dataset::visible_to`; the policy uses the same scope, so list and page cannot disagree. Dataset pages do not redirect guests to sign-in, since a redirect would differ from "not found"; the 404 page offers a sign-in link to everyone. An id that is not a UUID also gives this 404.
- [x] **Step 4: Run** → PASS.
- [x] **Step 5: Commit.** `git commit -m "add datasets and access rules"`

### Task 3: Resumable upload

**Files:**
- Create: `app/src/config/uploads.rs`, `app/src/services/large_files.rs` (done), handler `uploads`, console command `uploads:clean`, an empty job `app/src/jobs/convert_version.rs` that Task 4 fills, `app/resources/js/lib/uploader.ts`, `app/resources/js/lib/remembered-upload.ts`, `app/resources/js/components/UploadForm.tsx`
- Test: `app/tests/uploads.rs`, `app/resources/js/lib/uploader.test.ts`

**Interfaces:**
- Consumes: `managed_or_404`
- Produces: the setting `upload_limit` in `app/src/settings.rs`, read with `UploadLimit::current()`; the upload page receives it as a prop
- Produces: `POST /datasets/{dataset}/versions` with `{name, size}` → `{version_id, part_size}`
- Produces: `GET /versions/{version}/parts` → `[{number, size}]`, read from storage with S3 `ListParts`
- Produces: `PUT /versions/{version}/parts/{n}`, whose body is the part itself
- Produces: `POST /versions/{version}/complete`, which sets the status to `converting` and dispatches `ConvertVersion { version_id }`
- Produces: `DELETE /versions/{version}/upload`, which gives up an unfinished upload and removes the version and its parts
- Produces (done): `LargeFiles` in `app/src/services/large_files.rs`, on Laravel's `s3` disk, with `start`, `parts`, `store_part`, `complete` and `abort` for a multipart upload, `store_file` for a local file, `size`, `read` for a byte range, and `abort_unfinished` for what an interrupted run left at a path. Take it as `Inject<LargeFiles>`. Delete files with `storage::disk("s3")`.
- Produces: `startUpload(datasetId, file, limit)` and `uploadFile(file, versionId, partSize, {onProgress}): Promise<void>` in `uploader.ts`. Both reject with `UploadStopped`, whose `reason` says whether the upload can continue.
- Produces: `UploadForm`, a plain form on the dataset page. It remembers in the browser which file an unfinished upload belongs to, so choosing the same file again continues it.

Part size is 64 MiB (67,108,864 bytes). S3 allows 10,000 parts, so 1 GB uses 15 and 300 GB would use about 4,500. Parts are numbered from 1, as in S3.

- [x] **Step 1: Write the failing server tests** against SeaweedFS
  - rejects other names; [release 1](release-1.md#46-more-vector-formats) says which, and with what message
  - with no setting, accepts 1,000,000,000 bytes and rejects one byte more with "Files can be at most 1 GB"
  - with `upload_limit` at 2000, rejects 2,001 bytes, and the message names the new limit
  - `settings:set` refuses a limit that is zero, not a number, or above 10,000 parts of 64 MiB
  - a part is stored under the number in its URL and appears in the list
  - a body above 64 MiB returns 413, and a part number outside 1 to the last part of the announced size returns 404
  - a list of 1,001 parts is complete (S3 returns at most 1,000 at a time; small parts are allowed until completion)
  - `complete` returns 409 when a part is missing or the total differs from the announced size
  - a part that takes 40 seconds to arrive is stored
  - `complete` called twice, or again after storage finished but the status was not saved, succeeds and converts once
  - `complete` on a `ready` or `failed` version succeeds and changes nothing
  - giving up an upload removes its parts; `uploads:clean` does the same for uploads without a new part for 7 days
- [x] **Step 2: Write the failing browser tests**
  - a file above the limit is refused before anything is sent
  - with parts 1 and 2 already stored, only part 3 onward is sent
  - each request carries the CSRF token
  - a failed part is retried 5 times, waiting 1, 2, 4, 8 and 16 seconds; after that, the page offers to continue
  - when the session has ended, the page asks the person to sign in and then continues
- [x] **Step 3: Run both** → FAIL.
- [x] **Step 4: Implement** with `LargeFiles`. Read the body as a stream, and set `LimitBody` to 64 MiB and `Timeout` to one hour on the part route; `complete` gets 15 minutes. `complete` first looks for the finished object and skips the storage step if it exists with the right size. Then, in one transaction, it moves the status from `uploading` to `converting` and dispatches the job. If the status is already `converting`, it only dispatches again, in case the job was lost; the job is unique per version. On `ready` or `failed` it does nothing. `uploads:clean` runs daily from the schedule. The browser sends 3 parts at a time.
- [x] **Step 5: Run** → PASS.
- [x] **Step 6: Commit.** `git commit -m "add resumable uploads"`

### Task 4: Conversion

This task is two pull requests: the converter (steps 1 to 6) and the job that runs it (steps 7 to 11).

**Files:**
- Create: `services/convert/src/{job,grid,raster,vector}.rs`, the migration for `scratch_reservations`; extend `main.rs` and `sandbox.rs`; fill `app/src/jobs/convert_version.rs`
- Test: `services/convert/tests/{jobs,raster,vector}.rs`, `app/tests/convert_version.rs`, `services/convert/tests/fixtures/make.sh`

**Interfaces:**
- Consumes: `LargeFiles` from Task 3
- Produces: one folder per attempt, `/scratch/{ver}/{attempt}/`, so an old attempt can never disturb a new one:

  | Path | Written by | Holds |
  | --- | --- | --- |
  | `job.json` | worker | `{"kind":"raster"\|"vector"}`, and `"format"` for the formats of [release 1](release-1.md#46-more-vector-formats). `"time_limit"` in seconds replaces the usual 22 hours. Written last, because the converter starts when it sees it |
  | `source/source.tif` or `source/source.gpkg`, and the other names of release 1 | worker | the original; read-only in the sandbox |
  | `work/` | sandbox | the output `raster.tif` or `vector.pmtiles`, and temporary files; the converter makes the folder when it starts the job |
  | `unpack.json` | converter | only for a zip without a shapefile: `{"bytes":…}`, what has to be unpacked before anything is known about the map |
  | `unpack-go` | worker | an empty file: the space for that is reserved, unpack |
  | `size.json` | converter | `{"bytes":…}`, the uncompressed size of the output raster, or for vectors 5 times the source, of a zip what it unpacks to, and of a CSV or GeoParquet file what its rows and columns need |
  | `go` | worker | an empty file: the space is reserved, start converting |
  | `result.json` | converter | `{"ok":true,"meta":{…}}` or `{"ok":false,"reason":"…"}` |
  | `cancel` | worker | an empty file: stop this job |
  | `stopped` | converter | an empty file: all processes of this job have ended |

  Files are written under a temporary name and then renamed. The sandbox sees only `source/` and `work/`.

  `stopped` without `result.json` means that the job was cancelled, or that the server was to blame, for example after a restart or with a full disk. The worker may then try again with a new attempt. The converter looks at `work/` every second and refuses a file for which it holds more than twice the announced size plus 64 MiB. No single file there can grow past that at all.
- Produces: `scratch_reservations(attempt uuid, version_id, bytes, created_at)`. Each run of the job makes a new id for its attempt, because the queue counts from 1 again when a lost job is sent again.
- Produces: raster `meta` = `{bands, dtype, nodata, alpha, min, max, minzoom, maxzoom, bounds, source, classes?}`; vector `meta` = `{layers:[{name, geometry, fields, too_small, source}], minzoom, maxzoom, complete_from, bounds}`.
  - `bounds` is `[west, south, east, north]` in degrees. A dataset that crosses longitude 180 reaches from -180 to 180.
  - `dtype` is `uint8`, `int8`, `uint16`, `int16`, `uint32`, `int32`, `float32` or `float64`. `bands` counts the alpha band too.
  - `classes` is `[{value, colour, label}]`, at most 64, and only for a raster of one band whose file brings a colour table or a table of its values. The app draws them until a style is saved.
  - `nodata` is a number, `null`, or a text such as `"NaN"`, which JSON has no number for.
  - `min` and `max` are the 2nd and 98th percentiles of the first band, from an overview, without empty pixels.
  - `geometry` is `point`, `line`, `polygon` or `mixed`. `fields` is `[{name, type}]`, with `number`, `string` or `boolean` as the type. Columns with binary data are not in the tiles, so they are not in `fields`.
  - From zoom level `complete_from` on, no shape is left out because a tile has no room for it. It is `null` if some are left out even at `maxzoom`. Below it, tiles show a selection.
  - `too_small` counts the lines and polygons of a layer, or parts of them, that are smaller than 1/4096 of a tile at `maxzoom`, so that the map may not show them. Places are rounded to that step: 40,075 km / 2^`maxzoom` / 4096 at the equator, which is 38 metres at level 8. Long slivers are not counted. It is `null` if they could not be counted, because a column named `geometry` hides the shape.
  - A page that shows the map says so when shapes are missing at `maxzoom` or below `complete_from`.
  - `source` describes the original, so that nobody has to open it again. For a raster it is `{crs, bands, width, height, pixel_size: [x, y]}`, with the pixel size in the units of `crs`. For a layer it is `{crs, rows, columns: [{name, type}]}`, with all rows, and all columns but the row number, and GDAL's names for the types. `crs` is a code such as `EPSG:3035`, or the whole definition (WKT, or PROJJSON for GeoParquet) if the system has no code.
  - `ConvertVersion` checks these keys and accepts others, because more may follow.

- [x] **Step 1: Write `make.sh`** to make the cases `tests/data/` lacks.
  - From `elevation-float32.tif`: a copy in EPSG:32633 with no-data -9999, one with NaN, one without a coordinate system and a truncated one.
  - From `satellite-red-uint16.tif`: a copy without its no-data value.
  - From `countries.shp.zip`: a copy renamed to `.tif`, and a GeoPackage made with plain `ogr2ogr`, plus a table without geometry, a layer named `roads:2020`, a row without geometry, a layer without rows, a layer with a geometry collection, and a layer with a single point; and a copy without a coordinate system.
  - `elevation-float32.tif`, `satellite-rgb-uint8.tif` and `europe.gpkg` are used as they are.
- [x] **Step 2: Write the failing converter tests**
  - the UTM raster gives a file in EPSG:3857 with 256-pixel blocks, float32 values and no-data -9999
  - `elevation-float32.tif`, which has no no-data value, keeps its minimum of 177.5, and its padding is NaN
  - the 16-bit copy without a no-data value has an alpha band that is 0 in the padding
  - a source with its own overviews, such as only every second one, gets overviews that each halve the one before
  - a source with a short non-ASCII artist tag converts to a file the tile crate opens
  - a source with more than four bands keeps only the drawn ones and its alpha band
  - both GeoPackages give PMTiles with every layer that has geometry, under its own name; rows without geometry and empty layers are left out, and collections are split
  - a GeoPackage with nothing to draw → reason is exactly `This file has nothing to show on a map`
  - no coordinate system, raster or vector → reason is exactly `This file has no coordinate system`
  - truncated file and renamed ZIP → reason is exactly `This file is damaged or is not a GeoTIFF`
  - a job cannot read a file placed in another version's folder
  - a job past its time limit, or with a `cancel` file, ends with all its child processes and then writes `stopped`
  - the original's checksum is unchanged afterwards
  - after a restart of the converter, and for a job it never started, `cancel` is answered with `stopped`
- [x] **Step 3: Run** → FAIL.
- [x] **Step 4: Implement the job runner.** Everything that opens the source, also to find its size, runs under `bwrap`. It sees the programs, `source/` read-only and `work/`, and nothing else of `/scratch`. Extend `services/convert/src/sandbox.rs`, which Task 1 made. Give `bwrap` a system call filter (`--seccomp`) that stops a job from making namespaces of its own; `--disable-userns` does not work inside the container. It has a time limit of 22 hours, which does not count the wait for `go`, and stopping it kills the first process of the sandbox, with which the system ends all others. The runner writes `stopped` when a job has ended. It also writes it for every folder whose job it is not running and that has `cancel` or `work/`, so a restart never leaves the worker waiting. A job that had not begun before the restart simply starts. The runner outside the sandbox checks what the job left in `work/` and writes the result.
- [x] **Step 5: Implement the raster path.**

```
gdal_translate -if GTiff -of VRT {bands} source/source.tif work/picked.vrt
gdalwarp -of VRT -t_srs EPSG:3857 -r near -te {edges} -tr {pixel} {pixel} {empty pixels} \
  work/picked.vrt work/warped.vrt
gdal_translate -of COG -co TILING_SCHEME=GoogleMapsCompatible -co ZOOM_LEVEL={zoom} \
  -co BLOCKSIZE=256 -co COMPRESS=ZSTD -co PREDICTOR=YES -co BIGTIFF=YES -co NUM_THREADS=ALL_CPUS \
  -co RESAMPLING=NEAREST -co OVERVIEWS=IGNORE_EXISTING -co ADD_ALPHA=NO {texts} work/warped.vrt work/raster.tif
```

  `OVERVIEWS=IGNORE_EXISTING` matters: GDAL otherwise keeps a source's own overviews, and the tile reader needs each to halve the one before.

  `{texts}` empties the text tags, because the tile reader stops at a short one that is not ASCII: `-mo TIFFTAG_DOCUMENTNAME= -mo TIFFTAG_IMAGEDESCRIPTION= -mo TIFFTAG_SOFTWARE= -mo TIFFTAG_DATETIME= -mo TIFFTAG_ARTIST= -mo TIFFTAG_HOSTCOMPUTER= -mo TIFFTAG_COPYRIGHT=`.

  `{bands}` is empty for up to four bands. A file with more keeps only the bands that are drawn, so that one tile never decodes hundreds: `-b 1 -b 2 -b 3` if those are red, green and blue, else `-b 1`, plus its alpha band. The original keeps them all.

  | Source | `{empty pixels}` |
  | --- | --- |
  | has its own alpha band, or a no-data value that its pixels can hold | nothing |
  | decimal values, no no-data value | `-srcnodata nan -dstnodata nan` |
  | whole numbers, no such no-data value; or any raster with a mask | `-srcnodata none -dstalpha` |

  - `{zoom}` is the zoom level nearest to the size of the raster's middle pixel, or of one nearer to the edge if the middle is beyond the end of the web map. `{edges}` are those of all map tiles that the raster touches. Both come from descriptions made by GDAL, without reading a pixel, and give the exact size of the output.
  - GDAL left alone reduces a raster across longitude 180, or from 0 to 360, to a single tile, because its two ends lie at the two ends of the map. So its extent is measured on a map that is centred on the raster, and the output spans the whole width of the web map.

  Accept 8, 16 and 32-bit whole numbers and 32 and 64-bit decimals; for anything else, fail with "This file uses a pixel type that is not supported". Nearest-neighbour keeps class codes valid; smoother overviews for continuous data come later.
- [x] **Step 6: Implement the vector path.** Skip tables without geometry. For layer number `i`, run:

```
ogr2ogr -if GPKG -f FlatGeobuf -t_srs EPSG:4326 -dim XY \
  -nlt GEOMETRY -nlt CONVERT_TO_LINEAR -explodecollections -lco SPATIAL_INDEX=NO \
  -sql 'SELECT {shape}, {columns} FROM {layer} WHERE {shape} IS NOT NULL AND NOT ST_IsEmpty({shape})' \
  work/layer-{i}.fgb source/source.gpkg
```

  Leave out layers that end up without rows. Then run `tippecanoe -zg --smallest-maximum-zoom-guess={least} --drop-densest-as-needed --extend-zooms-if-still-dropping -t work/tmp -o work/vector.pmtiles`, with one `-L '{"file":"work/layer-{i}.fgb","layer":"{name}"}'` per layer. Tippecanoe rounds places to 1/4096 of a tile at the last zoom level, and guesses a low one for a few shapes far apart, which would move them by kilometres. So `{least}` is 14 for a small number of points, and otherwise the deepest level, up to 14, at which the extent has at most 65,536 tiles: 8 for the whole world, where places are right to about 20 metres. If it cannot guess the zoom (exit code 110, for example with a single point), run it again with `-z14 --force` instead of `-zg`, because the first run leaves an unfinished file behind. All runs have `--no-tiny-polygon-reduction-at-maximum-zoom`, or small polygons would be merged into squares at the last zoom level. The numbers of shapes left out come from the notes (`strategies`) in the metadata of the output. Read them directly: `tippecanoe-decode` first loads the list of all tiles into memory. `--no-tile-stats` keeps the metadata short.

  Thousands of large shapes on top of each other never fit a tile of the usual 500 kB. Each further zoom level then only repeats them, until the space is used up. So if the space runs out, or tippecanoe ends with 100 because it cannot make a tile small enough, empty `work/` but for the copied layers and run it with `-z{least} --maximum-tile-bytes=5000000`, then with two levels fewer each time, down to level 4. The first that fits wins. 60,000 polygons with 20 corners took 1.4 MB in the largest tile, with none left out. Such a map loads more slowly, because its first zoom levels have large tiles too. Fewer levels round places more, so below level 4 the file is refused instead.

  Pass arguments as a list, never through a shell, and quote all names for SQL. `{columns}` leaves out binary data, at which tippecanoe-rs stops.
- [x] **Step 7: Write the failing job tests** with a prepared `result.json`
  - success sets `ready`; failure sets `failed` and shows the reason to the owner
  - an output that is a symlink or not a plain file, or `meta` that does not fit its type, ends as `failed`
  - a conversion past its time limit ends as `failed` after one attempt, the converter has written `stopped`, and scratch is empty
  - a worker killed halfway: the next worker starts a new attempt, ignores a late `result.json` of the old one, and the version ends as `ready`
  - with too little free scratch space, the job goes back to the queue, and the owner sees "Waiting for disk space"; after 20 such waits it still converts
- [x] **Step 8: Implement `ConvertVersion`.**
  1. Stop if the status is no longer `converting`. Cancel earlier attempts of the version and wait for their `stopped`. If the converter does not answer within 5 minutes, release the job.
  2. Reserve the source size, plus the space for converting if an earlier attempt saved it. Stream the original to scratch, and wait for `size.json`. A zip that holds another file than a shapefile is unpacked first: reserve what `unpack.json` names, then write `unpack-go`. The result then names the `kind` of map, which the version takes.
  3. Save twice that size as `convert_bytes` on the version, reserve it unless that is done, then write `go`. Tests needed up to 1.73 times the size. Reservations count against the disk's total, or against the setting `conversion_space` if that is less, inside one transaction, so two jobs cannot count on the same space. What is free now must be enough too, because other programs may use the disk.
  4. Wait for the result, for at most 23 hours. Store the output with `LargeFiles` in parts of 64 MiB, save `meta` and `footprint`, and set `ready`.
  5. In every case, write `cancel`, wait for `stopped`, delete the attempt's folder and its reservation.

  If the converter does not start a job within 5 minutes, release the job; that says nothing about the file. Deleting must not call itself for each level of folders, because a hostile file can leave thousands of them.

  The job has a queue of its own, `conversions`, so that emails never wait for a file that takes hours. It is unique per version, with `timeout = 24.hours()` (the default is 60 seconds), `retry_for = 7.days()` and `max_errors = 3`, because plain `tries` would count each wait for disk space. A bad file, a failed conversion and its own 23-hour limit fail for good at once through `attempt.fail(..)`; only a killed worker or lost storage leads to another attempt. The `failed` method sets the status and the reason. When space is short, the job deletes its folder and releases itself for 10 minutes. A file that could never fit fails with "This file needs more disk space than the server has". An hourly command removes folders and reservations that belong to no waiting or running job. It also sends a new job for a version that is `converting` without one; clear the lock of a lost job first, because it lasts 8 days.

  At most two files of one person are in the queue at a time, and three are converted at once, so nobody takes all places. The next file of a person is sent when one of theirs ends. A file that waits for disk space keeps its place, and the other files of the same person wait behind it. Imports from Zenodo work in the same way. `app/src/services/fair_queue.rs` does this.
- [x] **Step 9: Run** → PASS.
- [x] **Step 10: Try a 1 GB raster and a 1 GB GeoPackage** made with `tests/e2e/large/make.sh` (see Task 10). Record time, peak memory and peak scratch use in `docs/large-file-results.md`, and correct the space estimate if it is off. Fix what fails before starting on the maps.
- [x] **Step 11: Commit.** `git commit -m "convert uploads to map-ready files"`

### Task 5: Raster tiles

**Files:**
- Create: `crates/tiles/src/raster/{cog,window,render}.rs`, handler `tiles`
- Test: `crates/tiles/tests/raster.rs`, `app/tests/tiles.rs`

**Interfaces:**
- Consumes: `DatasetVersion::visible_or_404`, `meta` from Task 4
- Produces: `Cog::open(store: Arc<dyn ObjectStore>, path: Path)`, with `cog.levels()` and `cog.level_for(z)`
- Produces: `async fn tile(cog: &Cog, z: u8, x: u32, y: u32, style: &Style) -> Result<Option<Vec<u8>>, RasterError>`, which the route calls; `None` means there is no data there
- Produces: `fn tile_exists(z: u8, x: u32, y: u32) -> bool`
- Produces: `fn tile_window(z: u8, x: u32, y: u32, level: &Level) -> Option<PixelWindow>`
- Produces: `async fn read_window(cog: &Cog, level: usize, win: PixelWindow) -> Result<Window, RasterError>`, the tile's 256×256 values
- Produces: `fn render(win: &Window, style: &Style) -> Vec<u8>`, a 256×256 PNG
- Produces: `struct Style { min: f64, max: f64, ramp: Ramp, classes: Vec<Class> }`, with `Ramp` = `viridis` (default), `magma` or `grey`, and `struct Class { value: f64, colour: [u8; 3] }` (see [class colours](release-1.md#66-class-colours))

- [x] **Step 1: Write the failing tests of the crate**
  - `window_spans_four_blocks`: a tile at an overview whose origin is offset by 128 pixels equals the same area read with GDAL
  - `values_match_gdal`: 500 seeded random points are equal in `raster.tif` read by Rust and read by GDAL, for uint8, int16, uint16 and float32 (int16 is made from `elevation-float32.tif`)
  - `values_match_the_original`: the same points match the original file to within one pixel
  - `empty_pixels_are_transparent`: alpha is 0 for -9999, for NaN, and in the padding of both rasters without a no-data value
  - `outside_the_raster_is_empty`: a tile outside `bounds` gives no image
  - `below_the_smallest_overview_still_draws`: zoom 0 gives a PNG, sampled from the smallest overview
  - `rgb_image_keeps_its_colours`: `satellite-rgb-uint8.tif` is not coloured by a ramp
  - `class_colours_are_used`: `landcover-classes-uint8.tif` is drawn with the colour table in the file
- [x] **Step 2: Write the failing tests of the route**
  - a tile outside the raster answers 204; a zoom, column or row that cannot exist answers 404
  - the answer has `Cache-Control: private, no-cache` and an `ETag`, and the same request with `If-None-Match` answers 304
  - after a grant is removed, the next request answers 404, also with `If-None-Match`
  - while 200 tiles are being drawn, `/up` answers within 200 ms
- [x] **Step 3: Run** → FAIL.
- [x] **Step 4: Implement the crate.** Pick the overview whose zoom equals `z`, or else the nearest, taking each pixel from the nearest source pixel. The full-resolution zoom is `log2(2 * 20037508.342789244 / 256 / resolution)`, and each overview halves it. A GeoTIFF that says its values are points puts its tie point half a pixel inside the corner. Subtract the raster's origin from the tile's origin in pixels to get the window, then fetch every block it touches at the same time.
- [x] **Step 5: Implement the route.** Check access first, then the `ETag`, which is made from the version id and the style. `min`, `max` and `ramp` that cannot be used are left out, and `min` and `max` then come from `meta`. The app gives the crate its storage as a small `object_store` that only reads byte ranges through `LargeFiles`, so there is one set of storage settings. `tile` decodes and draws in `spawn_blocking`; run opening and drawing in a task of their own, so that a header is opened even if the browser gives up, and give every storage read a time limit, because the disk has none. Call it with at most as many tiles at once as the machine has cores; other tile requests wait their turn. Keep opened headers in an in-memory cache, keyed by version, bounded to 256 MiB by `Cog::memory_bytes` and dropping the least recently used, because a header lists every block of its file (about 75 MB for 4.6 million blocks). Open a version once at a time, and use the cache only after the access check. Reading a large header takes about six times its size for a moment, so before the size limit rises, open only one or two such headers at once.
- [x] **Step 6: Run** → PASS.
- [x] **Step 7: Commit.** `git commit -m "draw raster tiles"`

### Task 6: Vector tiles

**Files:**
- Create: `crates/tiles/src/vector.rs`; modify handler `tiles`
- Test: `crates/tiles/tests/vector.rs`, `app/tests/vector_tiles.rs`

**Interfaces:**
- Produces: `Archive::open(store: Arc<dyn ObjectStore>, path: Path)`, with `archive.content_encoding()`
- Produces: `async fn vector_tile(archive: &Archive, z: u8, x: u32, y: u32) -> Result<Option<Bytes>, VectorError>`; the bytes are as stored, still compressed

- [x] **Step 1: Write the failing tests**
  - a known tile made from `europe.gpkg` decodes to the layers `countries` and `places`
  - an empty tile answers 204
  - the answer has `Content-Type: application/vnd.mapbox-vector-tile`, a `Content-Encoding` matching the archive, and the same caching rules as raster tiles
- [x] **Step 2: Run** → FAIL.
- [x] **Step 3: Implement** with the `pmtiles` crate's `object-store` feature. Keep opened archives in a 256-entry cache, used only after the access check. An address always gives the same vector tile, so its `ETag` is the version id.
- [x] **Step 4: Run** → PASS.
- [x] **Step 5: Commit.** `git commit -m "serve vector tiles"`

### Task 7: Downloads

**Files:**
- Create: handler `downloads`, `AccessLog` model and migration
- Test: `app/tests/downloads.rs`, `app/tests/download_memory.rs`

**Interfaces:**
- Consumes: `LargeFiles` range reads from Task 3
- Produces: `access_logs(user_id, dataset_id, version_id, action, bytes_from, created_at)`, without foreign keys, so that the log outlasts what it names

- [x] **Step 1: Write the failing tests**
  - `Range: bytes=100-199` answers 206 with exactly those 100 bytes; a range past the end answers 416
  - the answer has a strong `ETag`, and `If-Range` with another value answers 200 with the whole file
  - the file name in `Content-Disposition` equals the original's, including `Größe 2020.tif`
  - a reader that pauses for 40 seconds, longer than a handler may take, gets the whole file
  - when storage drops the connection, the download goes on from the same byte
  - when the grant is removed during a download, the stream stops after the part in progress
  - each request that sends bytes of the file writes one row with action `download`
  - memory stays under 200 MB while streaming a file of 512 MB
- [x] **Step 2: Run** → FAIL.
- [x] **Step 3: Implement.** Stream the file as one 64 MiB range read after another, because a single long read from storage times out. Check access again before each one. The link stays the same, so a browser can resume hours later while the person is signed in.
- [x] **Step 4: Run** → PASS.
- [x] **Step 5: Commit.** `git commit -m "add downloads"`

### Task 8: Dataset page and sharing

This task is two pull requests: the pages without a map, then the map (`dataset-map.ts`, its test and the browser test).

**Files:**
- Create: `app/resources/js/pages/datasets/{index,show,create}.tsx`, `app/resources/js/lib/dataset-map.ts`
- Test: `app/resources/js/lib/dataset-map.test.ts`, `tests/e2e/slice.spec.ts` (Playwright)

**Interfaces:**
- Consumes: `meta` from Task 4, and the routes from Tasks 2 to 7
- Produces: `createDatasetMap(element, version): Promise<Map>`

- [x] **Step 1: Write the failing map test.** When a tile answers 404, the map is removed and the page shows "Your access to this dataset has ended". A 204 changes nothing.
- [x] **Step 2: Write the failing browser test.** The owner uploads `elevation-float32.tif` and `europe.gpkg`, waits for `ready` and sees both maps. The owner shares them with a colleague, who also sees both maps. A third person gets "not found" on both.
- [x] **Step 3: Run** → FAIL.
- [x] **Step 4: Implement the pages.** The dataset page puts the map first, then the description, licence and download. Its value-range fields and ramp picker start from `meta.min` and `meta.max`. The owner also sees people with access, an email field, an optional end date and a remove button. Sharing needs an existing, verified account; otherwise it offers to send an invitation ([release 1](release-1.md#65-invitations)).
- [x] **Step 5: Run** → PASS.
- [x] **Step 6: Commit.** `git commit -m "add dataset page and sharing"`

### Task 9: Access matrix

**Files:**
- Create: `app/tests/access_matrix.rs`, `app/tests/access-matrix.json`

**Interfaces:**
- Produces: `access-matrix.json`, listing the expected status of every route for guest, stranger, unverified account, colleague, colleague with an expired grant, and owner. It has since become a file for each feature in `access-matrix/`. Since #67 it lists the right that each route needs, and `access-levels.json` lists [who has it](release-1.md#tests-of-access).

- [x] **Step 1: Write the matrix.** On every route that names a dataset or version, guest, stranger, unverified account and expired colleague get 404. The colleague can view, get tiles and download, and gets 404 on everything else. `GET /datasets`, `GET /datasets/create` and `POST /datasets` name none: they send a guest to sign-in and an unverified account to verification, and each person's list holds only what they can see.
- [x] **Step 2: Write `every_route_is_listed`.** It compares the matrix with Laravel's route list, and fails naming any route that is missing.
- [x] **Step 3: Write `every_route_answers_as_listed`,** which calls each route as each person. For each 404, it also compares status, headers and body with those for an id that does not exist, in HTML, Inertia and JSON.
- [x] **Step 4: Prove the guard works.** Add a temporary route `/leak`, run the tests, see `every_route_is_listed` fail naming `/leak`, and remove the route. `a_forgotten_route_is_named` repeats this on every run.
- [x] **Step 5: Run** → PASS, and make it a required check in CI. It runs with the Rust tests, so `All checks` waits for it.
- [x] **Step 6: Commit.** `git commit -m "guard every route with the access matrix"`

### Task 10: Large-file run

**Files:**
- Create: `tests/e2e/large/make.sh` (with Task 4), `tests/e2e/large/run.sh`, `docs/large-file-results.md`

**Interfaces:**
- Consumes: the whole slice, on a machine with at least 20 GB of free scratch space

- [x] **Step 1: Write `make.sh SIZE_GB`** to generate a float32 GeoTIFF and a GeoPackage of about that size.
- [x] **Step 2: Write `run.sh`.** It uploads, stops the upload halfway and resumes, converts, requests 200 random tiles, then downloads the original, stops halfway, resumes and compares checksums. It records the time of each step, peak memory of each container, peak scratch use, and median and 95th-percentile tile time.
- [x] **Step 3: Run at 100 MB.** Fix anything that fails before going larger.
- [x] **Step 4: Run at 1 GB,** the default limit. It passes when:
  - both files reach `ready`
  - the downloaded originals equal the uploaded ones
  - the app stays under 500 MB of memory
  - 95% of tiles arrive within 1 second
- [x] **Step 5: Write the results** in `docs/large-file-results.md`. If tippecanoe-rs fails, repeat with the C++ tippecanoe and record both. If raster conversion fails, record where before changing the design.
- [x] **Step 6: Commit.** `git commit -m "record large-file results"`

---

## Done when

- The browser test in Task 8 and the access matrix in Task 9 pass in CI.
- The 1 GB run in Task 10 is recorded, with its numbers.

## Before raising the limit

Repeat Task 10 at the new size and record it, then change `upload_limit`. A run at 300 GB needs a machine with at least 3 TB of free scratch space.

## Left for release 1

The other access levels, groups, institute sign-in, the catalog search, the style editor, other file formats, dataset versions beyond the first, access tokens for scripts and QGIS, Zenodo import and the administration screens.
