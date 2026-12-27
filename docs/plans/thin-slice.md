# Geotrove Thin Slice Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** One large raster and one large vector file can each be uploaded, kept private, shared with one colleague and viewed on a map, while anyone without access gets "not found".

**Architecture:** All server code is Rust, and the pages are React. A Laravel for Rust app owns accounts, datasets and access rules, and signs five-minute passes. One data service checks the pass on every request, then accepts upload parts, draws tiles and streams downloads from S3-compatible storage. A converter container with no network turns originals into map-ready files.

**Tech Stack:** Rust (stable, 1.99 or later), Laravel for Rust 0.7 (crate `laravel-rust`, pinned to an exact version), Inertia with React and TypeScript, PostgreSQL 16+ with PostGIS, axum, aws-sdk-s3, object_store 0.14, async-tiff 0.4, pmtiles 0.28, jsonwebtoken 12, GDAL 3.9+, tippecanoe-rs 2.83, MapLibre GL JS, SeaweedFS for local S3.

**Spec:** [docs/design.md](../design.md)

## Global Constraints

- Every upload starts private to its owner. This slice has only two access levels: private and shared with named people.
- A person who may not see a dataset gets HTTP 404 from both services, never 401 or 403. The body is the same as for a dataset that does not exist.
- A pass covers one dataset version and one purpose, and lasts 300 seconds.
- Originals are never modified. A version never changes once its status is `ready`.
- Files up to 300 GB must work. No code path may hold a whole file in memory.
- Only the Laravel app and the data service publish ports. The converter has no network at all.
- Tests start from the shared files in `tests/data/` (see its README) and never change them. Anything else a test needs is made from those files or generated. All test data is public or generated. No restricted or personal data in the repository, fixtures or demo instance; openly licensed data keeps its notice in the README.
- Accepted uploads in this slice: GeoTIFF (`.tif`, `.tiff`) and GeoPackage (`.gpkg`).
- Licence: Apache 2.0.

## Review Focus

1. **A download or upload that outlasts its pass.** A 300 GB transfer takes far longer than five minutes. A started download continues; an upload fetches a new pass before each part. Tests: Tasks 5 and 9.
2. **A file that is not what its name says,** such as a renamed ZIP or a truncated GeoTIFF. The version ends as `failed` with a readable reason, and nothing hangs. Test: Task 6.
3. **A raster with no coordinate system.** It fails with "This file has no coordinate system", rather than appearing at 0,0. Test: Task 6.
4. **Access removed while the map is open.** Tiles stop within five minutes and the page says access has ended. Test: Task 9.
5. **A raster whose no-data value is NaN, or missing.** NaN is always transparent. Test: Task 7.

## Decisions already tested

A 32-bit decimal raster in UTM was converted with GDAL's COG driver using `TILING_SCHEME=GoogleMapsCompatible`. Results:

- Each overview matches one web map zoom level exactly, so **the Rust code never reprojects**.
- Block edges do **not** always match map tile edges on overviews. One map tile can touch up to four blocks, so the renderer must assemble them.
- 500 random points matched the original to within one pixel.

manby and freestiler keep features in memory, so vector tiles use tippecanoe-rs, which works from temporary disk. The C++ tippecanoe takes the same options and can replace it.

## Laravel for Rust: what to know

- It is in beta, and versions before 1.0 may break things. Read the guides of the pinned version, which ship inside the crate under `docs/`, not guides for the PHP framework.
- **Its default 404s give hidden datasets away.** In JSON, a missing record answers "No query results for model `Dataset` with the key …", while `Access::deny_as_not_found()` answers "Not Found". So handlers never take a `Dataset` or `DatasetVersion` as an argument. They load them with `Dataset::visible_or_404` or `DatasetVersion::visible_or_404`, which answer both cases with `laravel::abort(404)`.
- Handlers for dataset routes take `Auth<User>`, not `Authenticated<User>`, because the latter sends guests to sign-in instead of answering 404.
- **The starter kit's UI package states no licence.** `@fluxui-dev/react` 0.0.1-beta has none, in its metadata or its files. Keep the kit's sign-in code but replace the Flux components with ones under an open licence, such as `@base-ui/react` (MIT), which the kit already includes. The kit still targets `laravel-rust` 0.1, so move its code to the pinned version with the crate's `docs/upgrade.md`.

## File Structure

```
geotrove/
  docker-compose.yml            all services, networks and volumes
  docs/design.md                the design
  Cargo.toml                    workspace of the four crates below
  app/                          Laravel for Rust application
    database/migrations/        tables
    src/models/                 Dataset, DatasetVersion, Grant, AccessLog
    src/policies/dataset.rs     the only place access is decided
    src/services/pass_issuer.rs           signs passes
    src/services/multipart_uploads.rs     starts, lists and completes S3 uploads
    src/jobs/convert_version.rs           moves files between storage and scratch
    resources/js/lib/uploader.ts          resumable upload in the browser
    resources/js/lib/dataset-map.ts       MapLibre map and pass renewal
    resources/js/pages/datasets/          React pages
  crates/pass/                  the pass: claims, signing, checking (crate geotrove-pass)
  services/data/                data service (crate geotrove-data)
    src/http.rs                 routes and the uniform 404
    src/uploads.rs              receives one part
    src/raster/{cog,window,render}.rs
    src/vector.rs               PMTiles
    src/download.rs             range downloads
  services/convert/             converter (crate geotrove-convert)
    src/{main,job,raster,vector}.rs
  tests/data/                   ten small public datasets shared by all tests
  tests/e2e/                    access matrix, value checks, large-file run
```

## Shared contracts

**Pass:** a JWT signed with Ed25519 (`EdDSA`). Laravel holds the private key; the data service holds only the public key. Both use the same claims type from `crates/pass`, so they cannot drift apart.

| Claim | Value |
| --- | --- |
| `iss` / `aud` | `geotrove-app` / `geotrove-data` |
| `sub` | user id as a string |
| `ver` | version UUID |
| `scp` | `tiles`, `download` or `upload` |
| `key` | storage key, for `download` and `upload` only |
| `mpu` | S3 multipart upload id, for `upload` only |
| `name` | file name to save as, for `download` only |
| `iat` / `exp` | issue time / issue time + 300 |

**Storage keys:** `originals/{ver}/source.{tif|gpkg}`, `derived/{ver}/raster.tif`, `derived/{ver}/vector.pmtiles`.

**Data service routes**

| Route | Scope | Pass sent as |
| --- | --- | --- |
| `GET /health` | none | none |
| `PUT /uploads/{ver}/parts/{n}` | `upload` | `Authorization: Bearer` |
| `GET /raster/{ver}/{z}/{x}/{y}.png?min=&max=&ramp=` | `tiles` | `Authorization: Bearer` |
| `GET /vector/{ver}/{z}/{x}/{y}.mvt` | `tiles` | `Authorization: Bearer` |
| `GET /download/{ver}?pass=` | `download` | query, because the browser follows a link |

---

### Task 1: Running skeleton

**Files:**
- Create: `docker-compose.yml`, `LICENSE`, `.github/workflows/ci.yml`; modify `README.md`, `.gitignore`
- Create: `app/` (Laravel for Rust with its official [Flux React starter kit](https://github.com/laravel/laravel-rust-flux-react), whose MIT code covers registration, login and password reset), `crates/pass/`, `services/data/`, `services/convert/`, and the workspace `Cargo.toml`
- Test: `tests/e2e/network.sh`, `services/data/tests/health.rs`

**Interfaces:**
- Produces: compose services `app` (port 8000), `data` (port 8080), `worker`, `convert`, `db`, `storage`; volume `scratch` mounted at `/scratch` in `worker` and `convert`; bucket `geotrove`.
- Produces: `geotrove_data::http::router(state: AppState) -> axum::Router`.

- [ ] **Step 1: Write the failing health test**

```rust
#[tokio::test]
async fn health_returns_ok() {
    let res = router(test_state()).oneshot(get("/health")).await.unwrap();
    assert_eq!(res.status(), 200);
}
```

- [ ] **Step 2: Run it.** `cargo test -p geotrove-data` → FAIL, `router` not found.
- [ ] **Step 3: Implement `router`** and `AppState { store: Arc<AmazonS3>, pass_key: DecodingKey }`. Use the concrete S3 type, because part uploads need its `MultipartStore` trait.
- [ ] **Step 4: Allow the app's address in the data service.** The two run on different ports, so browsers need CORS: only the app's origin, the methods `GET` and `PUT`, and the headers `Authorization` and `Range`. A test checks that another origin gets no CORS headers.
- [ ] **Step 5: Write `docker-compose.yml`.** `convert` has `network_mode: none`. `db` and `storage` publish no ports. `convert` runs as a non-root user with a read-only root filesystem.
- [ ] **Step 6: Write `tests/e2e/network.sh`** asserting that:
  - `docker compose port db 5432` and `docker compose port storage 8333` return nothing
  - `docker compose exec convert getent hosts storage` fails
- [ ] **Step 7: Run** `docker compose up -d --wait && bash tests/e2e/network.sh && cargo test` → PASS.
- [ ] **Step 8: Add the build and test commands to `AGENTS.md`,** then commit. `git commit -m "add running skeleton"`

### Task 2: Datasets and access rules

**Files:**
- Create: migrations and models `Dataset`, `DatasetVersion`, `Grant`; `app/src/policies/dataset.rs`; handlers `datasets` and `grants` in `app/src/http/handlers/`
- Test: `app/tests/dataset_access.rs`

**Interfaces:**
- Produces: `datasets(id uuid, owner_id, title, description, licence, timestamps)`
- Produces: `dataset_versions(id uuid, dataset_id, number int, kind enum[raster,vector], status enum[uploading,converting,ready,failed], failure_reason, original_key, original_name, size_bytes bigint, upload_id, meta jsonb, footprint geometry(Polygon,4326))`
- Produces: `grants(dataset_id, user_id, expires_at nullable)`, unique on the pair
- Produces: `DatasetPolicy::view(user: Option<&User>, dataset: &Dataset) -> laravel::Result<Access>` and `::manage(...)`, both denying with `Access::deny_as_not_found()`
- Produces: `Dataset::visible_to(user: Option<&User>) -> db::Condition` and `Dataset::visible_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Dataset>`
- Produces: `DatasetVersion::visible_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<DatasetVersion>`, for routes that hold only a version id
- Produces: `GET /datasets`, `POST /datasets`, `GET /datasets/{dataset}`, `POST|DELETE /datasets/{dataset}/grants`

- [ ] **Step 1: Write the failing tests**

```rust
use laravel::testing::prelude::*;

// `user()`, `dataset_of(&owner)` and `grant(&dataset, &user, expires_at)` are helpers
// in tests/support/mod.rs that build rows with `create!`.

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
    let missing = format!("/datasets/{}", Uuid::new_v4());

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

- [ ] **Step 2: Run.** `cargo test --test dataset_access`, run in `app/` → FAIL.
- [ ] **Step 3: Implement.** `GET /datasets` filters in SQL with the scope `Dataset::visible_to`; the policy uses the same scope, so list and page cannot disagree. Dataset pages do not redirect guests to sign-in, since a redirect would differ from "not found"; the 404 page offers a sign-in link to everyone.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit.** `git commit -m "add datasets and access rules"`

### Task 3: Laravel issues passes

**Files:**
- Create: `crates/pass/src/lib.rs`, `app/src/services/pass_issuer.rs`, handler `passes`, console command `geotrove:keys`, `AccessLog` model and migration
- Test: `app/tests/passes.rs`

**Interfaces:**
- Consumes: `DatasetPolicy::view`
- Produces, in `geotrove-pass`: `enum Scope { Tiles, Download, Upload }`
- Produces, in `geotrove-pass`: `struct Claims { sub: String, ver: Uuid, scp: Scope, key: Option<String>, mpu: Option<String>, name: Option<String>, iat: u64, exp: u64 }`, which also reads and writes `iss` and `aud`
- Produces, in `geotrove-pass`: `fn sign(claims: &Claims, key: &EncodingKey) -> Result<String, PassError>`
- Produces: `PassIssuer::tiles(&self, user: &User, version: &DatasetVersion) -> laravel::Result<String>`, and `download` and `upload` in the same form
- Produces: `POST /versions/{version}/passes` with `{scope}` → `{pass, expires_at}`
- Produces: `access_logs(user_id, dataset_id, version_id, action, created_at)`

- [ ] **Step 1: Write the failing tests**
  - `issues_a_tiles_pass_that_lasts_300_seconds`: decoded claims equal the contract, and `exp - iat == 300`
  - `refuses_a_pass_to_someone_without_access`: 404
  - `a_hidden_and_a_missing_version_answer_the_same`: status and JSON body are equal
  - `refuses_an_upload_pass_to_a_colleague`: 404
  - `refuses_tiles_and_download_passes_until_ready`: 409 for the owner
  - `logs_a_download_pass`: one `access_logs` row with action `download`
- [ ] **Step 2: Run** → FAIL.
- [ ] **Step 3: Implement** with `jsonwebtoken`, algorithm `EdDSA`. Take the time from `laravel::now()`, so tests can control it. `geotrove:keys` writes the private key outside the repository and prints the public key.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit.** `git commit -m "issue signed passes"`

### Task 4: The data service checks passes

**Files:**
- Modify: `crates/pass/src/lib.rs`, `services/data/src/http.rs`
- Test: `crates/pass/tests/verify.rs`, `services/data/tests/refusals.rs`

**Interfaces:**
- Consumes: `Scope` and `Claims` from Task 3
- Produces, in `geotrove-pass`: `fn verify(token: &str, key: &DecodingKey, ver: Uuid, scope: Scope) -> Result<Claims, PassError>`
- Produces: `fn not_found() -> Response`, used for every refusal

- [ ] **Step 1: Write the failing test table.** `verify` accepts a valid pass and rejects each of these:

| Case | Change to a valid pass |
| --- | --- |
| expired | `exp` one second ago, with zero leeway |
| wrong version | another UUID in the path |
| wrong scope | `tiles` pass on a download |
| wrong audience or issuer | `aud` or `iss` = `other` |
| unsigned | header `alg: none` |
| confused key | `alg: HS256`, signed with the public key's bytes |
| altered | one byte of the payload changed |

- [ ] **Step 2: Write `every_refusal_looks_the_same`.** For each case, and for no pass at all, the raster route returns 404 with identical headers and body.
- [ ] **Step 3: Run** → FAIL.
- [ ] **Step 4: Implement.** Allow only `EdDSA`, set `leeway = 0`, and require all contract claims. Request logs record the path without its query string.
- [ ] **Step 5: Run** → PASS.
- [ ] **Step 6: Commit.** `git commit -m "verify passes in the data service"`

### Task 5: Resumable upload

**Files:**
- Create: `app/src/services/multipart_uploads.rs`, handler `uploads`, `app/resources/js/lib/uploader.ts`, `services/data/src/uploads.rs`
- Test: `app/tests/uploads.rs`, `services/data/tests/uploads.rs`, `app/resources/js/lib/uploader.test.ts`

**Interfaces:**
- Consumes: `PassIssuer::upload`, `verify`
- Produces: `POST /datasets/{dataset}/versions` with `{name, size}` → `{version_id, part_size}`
- Produces: `GET /versions/{version}/parts` → `[{number, size}]`, read from storage with S3 `ListParts`
- Produces: `POST /versions/{version}/complete`, which sets the status to `converting` and dispatches `ConvertVersion`
- Produces: `uploadFile(file, versionId, partSize, {onProgress}): Promise<void>`

Part size is 64 MiB (67,108,864 bytes). S3 allows 10,000 parts, so 300 GB uses about 4,500.

- [ ] **Step 1: Write the failing Laravel tests**
  - rejects `countries.shp.zip` with "Upload a GeoTIFF or GeoPackage file"
  - rejects a size above 300 GB (300,000,000,000 bytes)
  - `complete` returns 409 when the total size of stored parts differs from the announced size
- [ ] **Step 2: Write the failing data service tests** against SeaweedFS
  - a part is stored and appears in `ListParts`
  - a body above 64 MiB returns 413
  - part number 0 or 10,001 returns 404
- [ ] **Step 3: Write the failing browser tests**
  - with parts 1 and 2 already stored, only part 3 onward is sent
  - a new pass is requested before a part when the current one has under 60 seconds left
  - a failed part is retried 5 times, waiting 1, 2, 4, 8 and 16 seconds
- [ ] **Step 4: Run all three** → FAIL.
- [ ] **Step 5: Implement.** Laravel starts, lists and completes multipart uploads with `aws-sdk-s3`, because Laravel's own storage has no multipart uploads that a browser can resume. The data service only stores one part, with `MultipartStore::put_part` using `key` and `mpu` from the pass. The browser sends 3 parts at a time.
- [ ] **Step 6: Run** → PASS.
- [ ] **Step 7: Commit.** `git commit -m "add resumable uploads"`

### Task 6: Conversion

**Files:**
- Create: `services/convert/src/{main,job,raster,vector}.rs`, `app/src/jobs/convert_version.rs`
- Test: `services/convert/tests/convert.rs`, `app/tests/convert_version.rs`, `services/convert/tests/fixtures/make.sh`

**Interfaces:**
- Produces: job file `/scratch/{ver}/job.json` = `{"kind":"raster"|"vector","source":"source.tif"}`
- Produces: `/scratch/{ver}/result.json` = `{"ok":true,"output":"raster.tif","meta":{…}}` or `{"ok":false,"reason":"…"}`, written to a temporary name and then renamed
- Produces: raster `meta` = `{bands, dtype, nodata, min, max, minzoom, maxzoom, bounds}`; vector `meta` = `{layers:[{name, geometry, fields}], minzoom, maxzoom, bounds}`. `bounds` is `[west, south, east, north]` in degrees; `min` and `max` are the 2nd and 98th percentiles from an overview.

- [ ] **Step 1: Write `make.sh`** to make the cases `tests/data/` lacks. From `elevation-float32.tif`: a copy in EPSG:32633 with no-data -9999, one with NaN, one without a coordinate system and a truncated one. From `countries.shp.zip`: a copy renamed to `.tif`. The 3-band image is `satellite-rgb-uint8.tif` and the GeoPackage is `europe.gpkg`, both used as they are.
- [ ] **Step 2: Write the failing converter tests**
  - the float raster gives a file in EPSG:3857 with 256-pixel blocks, float32 values and no-data -9999
  - the GeoPackage gives PMTiles containing both layers
  - no coordinate system → reason is exactly `This file has no coordinate system`
  - truncated file and renamed ZIP → reason is exactly `This file is damaged or is not a GeoTIFF`
  - the original's checksum is unchanged afterwards
- [ ] **Step 3: Run** → FAIL.
- [ ] **Step 4: Implement the raster path.**

```
gdal_translate -of COG -co TILING_SCHEME=GoogleMapsCompatible -co ADD_ALPHA=NO \
  -co COMPRESS=ZSTD -co PREDICTOR=YES -co BIGTIFF=YES -co NUM_THREADS=ALL_CPUS \
  -co RESAMPLING=NEAREST source.tif raster.tif
```

  Force the driver with `-if GTiff`. Nearest-neighbour keeps class codes valid; smoother overviews for continuous data come later.
- [ ] **Step 5: Implement the vector path.** For each layer, `ogr2ogr -if GPKG -f FlatGeobuf -t_srs EPSG:4326 -lco SPATIAL_INDEX=NO`, then one `tippecanoe -zg --drop-densest-as-needed --extend-zooms-if-still-dropping -t /scratch/{ver}/tmp -o vector.pmtiles -L name:file …`.
- [ ] **Step 6: Implement `ConvertVersion`.** It streams the original to scratch, writes the job, waits for the result, stores the output, saves `meta` and `footprint`, and sets `ready` or `failed`. It clears scratch in every case, also after a timeout, which cancels the job at an `.await`: clean up from a drop guard, not from code after the wait. It is a queued job with `timeout = 24.hours()`, unique per version; the default timeout is 60 seconds. It refuses to start with less free scratch space than 3 times the file size.
- [ ] **Step 7: Write and run the Laravel tests** with a prepared `result.json`: success sets `ready`; failure sets `failed` and shows the reason to the owner; scratch is empty afterwards.
- [ ] **Step 8: Commit.** `git commit -m "convert uploads to map-ready files"`

### Task 7: Raster tiles

**Files:**
- Create: `services/data/src/raster/{cog,window,render}.rs`
- Test: `services/data/tests/raster.rs`

**Interfaces:**
- Produces: `fn tile_window(z: u8, x: u32, y: u32, level: &Level) -> Option<PixelWindow>`
- Produces: `async fn read_window(cog: &Cog, level: usize, win: PixelWindow) -> Result<Window, RasterError>`
- Produces: `fn render(win: &Window, style: &Style) -> Vec<u8>`, a 256×256 PNG
- Produces: `struct Style { min: f64, max: f64, ramp: Ramp }`, with `Ramp` = `viridis` (default), `magma` or `grey`

- [ ] **Step 1: Write the failing tests**
  - `window_spans_four_blocks`: a tile at an overview whose origin is offset by 128 pixels equals the same area read with GDAL
  - `values_match_gdal`: 500 seeded random points are equal in `raster.tif` read by Rust and read by GDAL, for uint8, int16, uint16 and float32 (int16 is made from `elevation-float32.tif`)
  - `nodata_and_nan_are_transparent`: alpha is 0 for -9999 and for NaN when no no-data value is set
  - `outside_the_raster_is_empty`: a tile outside `bounds` returns 204
  - `below_the_smallest_overview_still_draws`: zoom 0 returns a PNG, sampled from the smallest overview
  - `rgb_image_keeps_its_colours`: `satellite-rgb-uint8.tif` is not coloured by a ramp
- [ ] **Step 2: Run** → FAIL.
- [ ] **Step 3: Implement.** Pick the overview whose zoom equals `z`. Its zoom is `log2(2 * 20037508.342789244 / 256 / resolution)`, rounded. Subtract the raster's origin from the tile's origin in pixels to get the window, then fetch every block it touches at the same time. Decode in `spawn_blocking`. Keep opened headers in an in-memory cache of 256 entries, keyed by version.
- [ ] **Step 4: Send `Cache-Control: private, max-age=300`** and assert it in a test.
- [ ] **Step 5: Run** → PASS.
- [ ] **Step 6: Commit.** `git commit -m "draw raster tiles"`

### Task 8: Vector tiles

**Files:**
- Create: `services/data/src/vector.rs`
- Test: `services/data/tests/vector.rs`

**Interfaces:**
- Produces: `async fn tile(archive: &Archive, z: u8, x: u32, y: u32) -> Result<Option<Bytes>, VectorError>`

- [ ] **Step 1: Write the failing tests**
  - a known tile made from `europe.gpkg` decodes to the layers `countries` and `places`
  - an empty tile returns 204
  - the response has `Content-Type: application/vnd.mapbox-vector-tile`, a `Content-Encoding` matching the archive, and `Cache-Control: private, max-age=300`
- [ ] **Step 2: Run** → FAIL.
- [ ] **Step 3: Implement** with the `pmtiles` crate's `object-store` feature. Keep opened archives in a 256-entry cache.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit.** `git commit -m "serve vector tiles"`

### Task 9: Dataset page, sharing and download

**Files:**
- Create: `app/resources/js/pages/datasets/{index,show,create}.tsx`, `app/resources/js/lib/dataset-map.ts`, `services/data/src/download.rs`
- Test: `app/resources/js/lib/dataset-map.test.ts`, `services/data/tests/download.rs`, `tests/e2e/slice.spec.ts` (Playwright)

**Interfaces:**
- Consumes: pass route from Task 3, `meta` from Task 6, tile routes from Tasks 7 and 8
- Produces: `createDatasetMap(element, version): Promise<Map>`, which sends the pass through MapLibre's `transformRequest`

- [ ] **Step 1: Write the failing download tests**
  - `Range: bytes=100-199` returns 206 with exactly those 100 bytes
  - the file name in `Content-Disposition` equals the claim `name`, including `Größe 2020.tif`
  - a download that starts with one second left on its pass runs to the end
  - memory stays under 200 MB while streaming a 2 GB file
- [ ] **Step 2: Write the failing map tests**
  - a new pass is fetched 60 seconds before the old one ends
  - when renewal returns 404, the map is removed and the page shows "Your access to this dataset has ended"
- [ ] **Step 3: Write the failing browser test.** The owner uploads `elevation-float32.tif` and `europe.gpkg`, waits for `ready` and sees both maps. The owner shares them with a colleague, who also sees both maps. A third person gets "not found" on both.
- [ ] **Step 4: Run** → FAIL.
- [ ] **Step 5: Implement the pages.** The dataset page puts the map first, then the description, licence and download. Its value-range fields and ramp picker start from `meta.min` and `meta.max`. The owner also sees people with access, an email field, an optional end date and a remove button. Sharing needs an existing account; for an unknown email it says "Ask them to create an account first".
- [ ] **Step 6: Run** → PASS.
- [ ] **Step 7: Commit.** `git commit -m "add dataset page, sharing and downloads"`

### Task 10: Access matrix

**Files:**
- Create: `app/tests/access_matrix.rs`, `tests/e2e/access-matrix.json`, `services/data/tests/access_matrix.rs`

**Interfaces:**
- Produces: `access-matrix.json`, listing the expected status of every route for guest, stranger, colleague, colleague with an expired grant, and owner

- [ ] **Step 1: Write the matrix.** Status 404 for guest, stranger and expired colleague on every dataset route. The colleague can view, get tiles and download, and gets 404 on everything else.
- [ ] **Step 2: Write `every_route_is_listed`.** It compares the matrix with Laravel's route list and with the data service's route table, and fails naming any route that is missing.
- [ ] **Step 3: Write `every_route_answers_as_listed`,** which calls each route as each person.
- [ ] **Step 4: Prove the guard works.** Add a temporary route `/leak`, run the tests, see `every_route_is_listed` fail naming `/leak`, and remove the route.
- [ ] **Step 5: Run** → PASS, and make it a required check in CI.
- [ ] **Step 6: Commit.** `git commit -m "guard every route with the access matrix"`

### Task 11: Large-file run

**Files:**
- Create: `tests/e2e/large/make.sh`, `tests/e2e/large/run.sh`, `docs/large-file-results.md`

**Interfaces:**
- Consumes: the whole slice, on a machine with at least 1 TB of free scratch space

- [ ] **Step 1: Write `make.sh SIZE_GB`** to generate a float32 GeoTIFF and a GeoPackage of about that size.
- [ ] **Step 2: Write `run.sh`.** It uploads, stops the upload halfway and resumes, converts, then requests 200 random tiles. It records upload time, conversion time, peak memory of each container, peak scratch use, and median and 95th-percentile tile time.
- [ ] **Step 3: Run at 5 GB.** Fix anything that fails before going larger.
- [ ] **Step 4: Run at 300 GB.** It passes when:
  - both files reach `ready`
  - the data service stays under 1 GB of memory
  - 95% of tiles arrive within 1 second
- [ ] **Step 5: Write the results** in `docs/large-file-results.md`. If tippecanoe-rs fails, repeat with the C++ tippecanoe and record both. If raster conversion fails, record where before changing the design.
- [ ] **Step 6: Commit.** `git commit -m "record large-file results"`

---

## Done when

- The browser test in Task 9 and the access matrix in Task 10 pass in CI.
- The 300 GB run in Task 11 is recorded, with its numbers.

## Left for release 1

The other access levels, groups, institute sign-in, the catalog search, the style editor, other file formats, dataset versions beyond the first, Zenodo import and the administration screens.
