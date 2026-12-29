# Release 1 plan

**Goal:** One group keeps its real public data in Geotrove. People find it, open it, style it, correct it and share it at the right level, and the institute can run the platform.

**Architecture:** Everything stays in the one Laravel app, with its worker and the converter without network. All new levels, groups and roles are conditions in `app/src/policies/dataset.rs`. The only new process is `import-worker`, the same program for a queue of its own (#50).

**Spec:** [docs/design.md](../design.md). The thin slice's [global constraints](thin-slice.md#global-constraints) hold here too, except for the two access levels and the two accepted formats, which this release extends.

Three plans share this release. This one covers the pages, the levels and the data. [ai-access.md](ai-access.md) covers tokens, API, command line and MCP. [image-collections.md](image-collections.md) covers projects, which come first for ordinary datasets, and images.

## What can start when

Issues in the same row can be built at the same time, by different people. "Start" means that nothing unmerged blocks the work.

| Start | Issues |
| --- | --- |
| **Now,** beside the thin slice | [#64](https://github.com/antosubash/geotrove/issues/64) details, [#65](https://github.com/antosubash/geotrove/issues/65) invitations, [#66](https://github.com/antosubash/geotrove/issues/66) class colours, [#46](https://github.com/antosubash/geotrove/issues/46) formats (converter half), [#41](https://github.com/antosubash/geotrove/issues/41) institute sign-in, [#69](https://github.com/antosubash/geotrove/issues/69) backups (its test of tiles needs #17, #18 and #19) |
| After the conversion job (#17) | #46 (app half), [#47](https://github.com/antosubash/geotrove/issues/47) attribute tables |
| After the map (#20) and #66 | [#45](https://github.com/antosubash/geotrove/issues/45) style editor |
| After #17 and #64 | [#50](https://github.com/antosubash/geotrove/issues/50) Zenodo import |
| After the access matrix (#21) | [#67](https://github.com/antosubash/geotrove/issues/67) policy, [#48](https://github.com/antosubash/geotrove/issues/48) access log, [#44](https://github.com/antosubash/geotrove/issues/44) catalog (also needs #17 and #64) |
| After #67 | [#27](https://github.com/antosubash/geotrove/issues/27) withdraw and delete (also needs #17), [#23](https://github.com/antosubash/geotrove/issues/23) tokens and API, [#49](https://github.com/antosubash/geotrove/issues/49) administration (also needs #17) |
| After #27 | [#29](https://github.com/antosubash/geotrove/issues/29) projects and public, [#43](https://github.com/antosubash/geotrove/issues/43) versions (also needs #20 and #64) |
| After #23 | [#51](https://github.com/antosubash/geotrove/issues/51) command line, [#52](https://github.com/antosubash/geotrove/issues/52) MCP reading |
| After #29 and #43 | [#40](https://github.com/antosubash/geotrove/issues/40) levels, groups and editors |
| After #40, #48 and #49 | [#68](https://github.com/antosubash/geotrove/issues/68) groups screen, opening private data |
| After #52 | [#53](https://github.com/antosubash/geotrove/issues/53) MCP changes (also needs #29), [#55](https://github.com/antosubash/geotrove/issues/55) questions (also needs #47), [#54](https://github.com/antosubash/geotrove/issues/54) chat apps (also needs a reviewed OAuth package) |
| Last | [#56](https://github.com/antosubash/geotrove/issues/56) outside review and restore on a test server |

[#42](https://github.com/antosubash/geotrove/issues/42) SMTP and [#34](https://github.com/antosubash/geotrove/issues/34) dense layers are already being built, and need nothing from this plan.

**One line runs in order:** #67, #27, #29, #40, #68. Each changes who may see what, so two at once would be hard to review. Do not split this line over several people at the same time. #23, #43 and #49 also touch the policy, each in a function of its own, so they run beside it.

**#43, #46, #47 and #49 all change `convert_version.rs`.** Each adds a step of its own. The later one to merge brings in `main` and solves the conflicts.

**A route built before the access matrix exists** is tested as each kind of person in its own pull request, as `AGENTS.md` says. #21 then lists it.

## Decisions

Made while planning, on 27 December 2026. The maintainer can change any of them until its task is built.

1. **Four levels now, the fifth later.** "On request" needs requests and approvals, which are release 2. Until then nobody can find a dataset that they cannot open.
2. **A dataset needs no project.** Without one, the level its owner agreed to counts alone. With one, the project can only narrow it.
3. **An email address never makes someone staff.** Only signing in with an institute account that carries the staff mark does, or an administrator's command. A guest account in the institute's system is not staff. It lasts 30 days and is renewed by each such sign-in, so people who leave lose access by themselves.
4. **A corrected version waits until someone releases it.** As long as none was ever released, a version is shown as soon as it is ready, as today. Later ones could replace public data by mistake, so an owner or editor looks at them first.
5. **Administrators see no private data by default,** not even titles. They can open a dataset for one hour with a reason, and its owner sees that. They cannot get around this by adding themselves to a group or moving a dataset to themselves.
6. **A date for going public needs no timer.** The condition compares it with the clock on every request.

## Access

### Rights

| Right | Lets a person | Who |
| --- | --- | --- |
| see | open page, map, tiles and downloads; find it in lists | everyone in the table below |
| edit | change details and style, upload, release a version, see unreleased and withdrawn ones | owner, and people or groups with the `editor` role |
| manage | share, set the level and project, withdraw, delete, read the log, change the AI setting | owner only |

A role in a project never gives the right to edit a dataset.

### Who can see a dataset

The columns are the level that counts: the lower of what the owner agreed to and what the project allows. The levels rise in this order.

| Who | Held back | Members | Internal | Public |
| --- | --- | --- | --- | --- |
| Owner; person or group with a grant that has not ended | sees | sees | sees | sees |
| Member of its project, also through a group, and the project's owner | 404 | sees | sees | sees |
| Staff | 404 | 404 | sees | sees |
| Any other account; guest; unverified or disabled account | 404 | 404 | 404 | sees |

- **Members** of a dataset without a project are nobody, so that level is the same as held back.
- An unverified or disabled account counts as a guest, whatever grants it has.
- Any other end date works as grants do today: from that moment on, the row no longer applies.

### Shared names

Task #67 made these. Every later task uses them and adds only its own function.

```rust
// app/src/policies/visitor.rs
pub struct Visitor { user: Option<User>, through: Through }
pub enum Through { Browser, Script(i64), Assistant(i64) }   // with the id of the token

impl Visitor {
    pub async fn of(auth: &Auth<User>) -> laravel::Result<Self>;
    /// Someone other than the sender of the request, such as the person who sent an invitation.
    pub fn in_browser(user: Option<User>) -> Self;
    /// The owner of a token, with what the token leaves of their rights.
    pub fn with_token(user: User, token: &PersonalAccessToken) -> Self;
    pub fn through(&self) -> Through;
    /// The account, if it may own and receive data: verified, and from #49 on not disabled.
    pub fn account(&self) -> Option<&User>;
    /// Staff of the institute at this moment, and with an account as above.
    pub fn is_staff(&self) -> bool;
    /// The same visitor as the database knows them now. For checks during a long answer. Fails if their token has ended.
    pub async fn reload(&self) -> laravel::Result<Self>;
}

// app/src/policies/dataset.rs
// For a dataset that is loaded already: visitor.can(DatasetPolicy::manage, &dataset), also view and edit.
impl Dataset {
    pub fn visible_to(visitor: &Visitor) -> Condition;   // by_ownership | by_grant | by_project | by_staff | by_level | by_opening
    pub fn edited_by(visitor: &Visitor) -> Condition;    // by_ownership | by_editor_grant
    pub fn managed_by(visitor: &Visitor) -> Condition;   // by_ownership
    /// For uploads: edited_by, and those where an assistant may only upload. It does not mean that they may see it.
    pub fn filled_by(visitor: &Visitor) -> Condition;
    /// For the list at `/datasets`: by_ownership | by_grant | by_project. The rest is in the catalog.
    pub fn own_or_shared_with(visitor: &Visitor) -> Condition;
    // visible_or_404, editable_or_404, managed_or_404: (auth: &Auth<User>, id: Uuid) -> laravel::Result<Self>
}
impl DatasetVersion {
    /// The dataset is visible, and the version is released or the visitor may edit it.
    pub fn visible_to(visitor: &Visitor) -> Condition;
    /// What pages and lists pick the newest of: released versions, also a withdrawn one.
    pub fn shown() -> Condition;
    /// For tiles and downloads: `visible_or_404`, then 409 if it is not ready.
    /// 410 if it is withdrawn, except for those who may edit.
    pub async fn served_or_refused(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self>;
    /// The same check during a long answer. It reloads the visitor itself.
    pub async fn still_served(visitor: &Visitor, id: Uuid) -> laravel::Result<()>;
    // visible_or_404, editable_or_404, managed_or_404 as above
}
```

Each `by_…` function is one reason to see a dataset, and is private to the file. `visible_to` joins them with "or", and `if_open_to` then narrows the result for assistants with "and". `edited_by` and `managed_by` do not go through `visible_to`, so each narrows its own. A new level that lets others find or open a dataset also goes into `only_for_its_owner`, except `by_opening`: an administrator's hour must not stop the owner's work. `if_open_to` lets assistants read what `by_level` opens to everyone. `app/tests/access-assistants.json` lists what assistants may do, and needs the new situations too. Lists, counts, outlines, pages, tiles and downloads all go through these conditions.

### Tests of access

The access matrix lists each route with the status for each person. With levels this would grow to thousands of lines, so #67 split it in two:

- `access-matrix/` says for each route which right it needs and what it answers to those who have it. A route that is not about a dataset needs none, and lists its answers for a guest, an unverified account and a verified one.
- `access-levels.json` says for each situation of a dataset, and each person, which right they have. It is written by hand from the tables above, never made by the code.
- `access-projects.json` says the same for the routes about a project, by what the project allows. Whoever may open its page still sees only the datasets there that `access-levels.json` lets them see.

The test tries every route with every situation and person. Each task adds its situations to `access-levels.json` and `arrange` in `app/tests/support/levels.rs`, and its people to `people` in `app/tests/support/mod.rs`. Some need more of the test itself: #27 and #43 change a version, so `arrange` must also get that; #27 answers 410 to some who see a version, and gives nobody a right to a deleted dataset; and from #40 on, two people may change the same thing, so each needs a fresh one.

| Task | Situations | People |
| --- | --- | --- |
| #67 | held back | guest, stranger, unverified, colleague, expired colleague, owner |
| #27 | version withdrawn, dataset deleted | |
| #29 | each pair of agreed level and project access | project owner, member, contributor, member whose date has passed, member of another project |
| #43 | newest version not released | |
| #40 | internal; public from tomorrow; public since yesterday | editor, expired editor, staff, staff whose 30 days are over, group member, former group member |
| #49 | | administrator, disabled account with a grant |
| #68 | opened by an administrator; opening over | that administrator, another administrator |

For every situation and person, one more test compares the page with the catalog, its counts and its outlines. They must agree. `/datasets` must never list a dataset whose page is refused. Until #44 is built, the test uses `visible_to` in place of the catalog.

## Shared contracts

**Tables.** Each task adds its own migration. Where two tasks need the same column, the first to merge adds it.

| Table | Columns | Task |
| --- | --- | --- |
| `datasets` | `keywords text`, one per line; `authors text`, one per line; `covers_from date nullable`, `covers_to date nullable`; `source_url nullable`, `source_doi nullable` | #64 |
| `datasets` | `project_id nullable`, `agreed_access enum[shared,public] nullable`, as in the [image plan](image-collections.md#shared-contracts) | #29 |
| `datasets` | `agreed_access` gains `internal`; `public_from timestamp nullable` | #40 |
| `projects` | `access` gains `internal` | #40 |
| `dataset_versions` | `withdrawn_at nullable`, `withdrawn_reason nullable` | #27 |
| `dataset_versions` | `released_at nullable`, `needs_release bool`, false by default, `change_note nullable`, `checksum nullable` (SHA-256 of the original) | #43 |
| `dataset_versions` | `derived_bytes bigint nullable`, the size of everything made from the original, so #47 adds its tables; for an archive of photos the size of the photos and their copies; empty for versions converted before #49; 0 on a failed version once its stored maps are removed (#340) | #49 |
| `dataset_deletions` | `id, dataset_id, version_id nullable, deleted_at, files_deleted_at nullable`, without foreign keys. A deleted dataset has one row without a version, and one for each version | #27 |
| `version_styles` | `id`, `version_id` unique, `style jsonb, updated_by nullable, timestamps` | #45 |
| `attachments` | `id uuid, version_id, name, size_bytes, checksum, key` | #50 |
| `zenodo_imports` | `version_id` as primary key, `record_id, checksum, parts nullable, files_removed_at nullable` | #50 |
| `dataset_versions` | `status` gains `importing` | #50 |
| `access_logs` | `attachment_id nullable` | #50 |
| `grants` | `role enum[viewer,editor]`, viewer by default; `user_id` becomes nullable; `group_id nullable`; exactly one of the two is set; unique on dataset and user, and on dataset and group | #40 |
| `project_members` | `user_id` becomes nullable; `group_id nullable`, with the same rules | #40 |
| `groups`, `group_members` | `id, name unique, timestamps`; `group_id, user_id`, unique together | #40 |
| `group_members` | `added_by nullable`, the name and address of the administrator who added them | #68 |
| `users` | `staff_until timestamp nullable`, set by sign-in; `staff_by_hand_until timestamp nullable`, set by the command. Someone is staff while either lies ahead | #40 or #41 |
| `users` | `password` becomes nullable; `provider nullable`, `provider_id nullable`, unique together | #41 |
| `users` | `is_admin bool`, false by default; `disabled_at nullable`, `last_login_at nullable` | #49 |
| `users` | `new_email nullable`, the address that waits to be confirmed. Until then `email` counts | #137 |
| `users` | `two_factor nullable`, encrypted: the secret of the authenticator app and the unused recovery codes | #140 |
| `users` | `wants_emails bool`, true by default: whether they are told about shared datasets and finished files | #148 |
| `invitations` | `id uuid, dataset_id, email, token_hash unique, invited_by, access_until nullable, expires_at, accepted_at nullable, timestamps`, unique on dataset and email | #65 |
| `access_logs` | `action` gains `open`; `user_id`, `version_id` and `bytes_from` become nullable | #48 or #29 |
| `access_logs` | `action` gains `admin_open`, `group_change` and `owner_change`; `details jsonb nullable` holds the reason and names | #68 |
| `admin_openings` | `id, user_id, dataset_id, reason, expires_at, created_at` | #68 |

**Storage keys:** `derived/{ver}/table-{i}.parquet`, where `i` is the layer's place in `meta.layers`, from 0. `attachments/{ver}/{attachment}/file`. Both are built from ids.

**Routes.** See, edit and manage are the rights above. Everyone without the right gets the usual 404.

| Route | Who | Task |
| --- | --- | --- |
| `GET /datasets/{dataset}/edit`, `PATCH /datasets/{dataset}` | edit | #64 |
| `POST /datasets/{dataset}/invitations`, `DELETE /datasets/{dataset}/invitations/{invitation}` | manage | #65 |
| `GET /invitations?token=…`, `POST /invitations` with the token in the form | whoever has the link | #65 |
| `GET /auth/{provider}/redirect`, `GET /auth/{provider}/callback` | guests | #41 |
| `POST` and `DELETE /versions/{version}/withdraw`, `DELETE /datasets/{dataset}` | manage | #27 |
| `GET` and `PATCH /datasets/{dataset}/project`, and the project routes | see the [image plan](image-collections.md#shared-contracts) | #29 |
| `POST /versions/{version}/release` | edit | #43 |
| `GET /datasets/{dataset}/versions/{number}` | see the version | #43 |
| `GET /catalog`, `GET /catalog/outlines` | everyone, also guests; holds only what they see | #44 |
| `GET /privacy` | everyone, also guests | #139 |
| `GET /versions/{version}/style`, `PUT` and `DELETE` on it | edit | #45 |
| `GET /datasets/{dataset}/log` | manage | #48 |
| `GET /imports/zenodo`, `POST /imports/zenodo` | signed in and verified | #50 |
| `GET /attachments/{attachment}/download` | see the version | #50 |
| `GET /admin`, `/admin/accounts`, `/admin/storage`, `/admin/conversions`; `POST` and `DELETE /admin/accounts/{user}/disabled` | administrators | #49 |
| `PUT /admin/accounts/{user}/storage-limit` | administrators | #143 |
| `GET /admin/settings`, `PATCH` and `DELETE /admin/settings/{name}` | administrators | #95 |
| `GET`, `PATCH` and `DELETE /account`, `PUT` and `DELETE /account/email`, `GET /account/email/confirm`, `PUT /account/password` | signed in and verified, for their own account | #137, #138 |
| `GET`, `POST` and `DELETE /account/two-step`, `POST /account/two-step/confirm`, `POST /account/two-step/recovery-codes` | the same, once they have just confirmed their password | #140 |
| `PUT /account/emails` | signed in and verified, for their own account | #148 |
| `GET` and `POST /confirm-password` | signed in | #140 |
| `GET` and `POST /login/code` | guests who have given the right password | #140 |
| `/admin/groups` and its members; `POST /admin/datasets/{dataset}/openings`; `PATCH /admin/datasets/{dataset}/owner` | administrators | #68 |

**Shared rules**

- Logic that a page and the API both need goes to `app/src/services/`, so that #23 calls it instead of copying it.
- A form that opens data to more people first shows what it opens: files, versions, attachments and column names.
- Text from a dataset, such as an attribute in a popup, is shown as text, never as HTML.

## Review focus

1. **Someone looks in from the side:** a count, an outline, a search result, a citation, an attachment or a style that shows a hidden dataset. Tests: #44, #45, #50, and the comparison of lists with pages.
2. **Access ends while something runs,** such as a download, an upload by an editor or an administrator's hour. Tests: #40, #68.
3. **Two things happen at once:** deleting while converting, releasing two versions, accepting an invitation twice. Tests: #27, #43, #65.
4. **A wrong file or a wrong level is corrected quickly.** Withdrawing and lowering a level count from the next request on. Tests: #27, #29, #40.
5. **An account is taken over through a new way to sign in,** by an address that nobody confirmed. Tests: #41, #65.
6. **Files from many programs:** odd encodings, wrong separators, archives with several layers. Tests: #46.

## Tasks

Each task writes the failing tests first, adds its routes to the access matrix, and updates `AGENTS.md`, `README.md` and the design where they change.

### #64 Edit the details

**Files:** migration, `app/src/http/handlers/datasets.rs`, `app/resources/js/pages/datasets/edit.tsx`, `app/tests/dataset_details.rs`

**Tests**

- the owner changes each field and sees it on the page; title and licence cannot be emptied
- at most 20 keywords of 100 characters, and at most 50 authors of 255; empty lines and repeated keywords are dropped
- `covers_to` before `covers_from` is refused; either may be empty
- `source_url` that is not `http` or `https` is refused
- a refused form keeps what was typed

**Done when** the details can be changed on a page of their own.

### #65 Invitations

**Files:** migration, model `Invitation`, handler `invitations`, `app/resources/js/pages/invitations/show.tsx`, `Sharing.tsx`, `app/tests/invitations.rs`

An owner who shares with an address that has no verified account is offered to invite it. The email holds a link with 43 random letters and digits, which are as hard to guess as 32 random bytes. The database keeps only their SHA-256 hash. The link works for 14 days and once. Its secret is in the query and not in the path, because the framework logs the path of each request. Sessions are always encrypted in the database, because they hold the last address opened.

The page shows who invites, but nothing of the dataset. The address is fixed. Opening the link proves that the person reads that mailbox, so the new account is verified.

Only invited people may register by default, and `/register` answers 404. `accounts:invite {email}` on the server invites the first person, without a dataset. An administrator opens registration to everyone with the setting `open_registration`. For that, `dataset_id` and `invited_by` may be empty.

**Tests**

- an invited person sets a name and password, is signed in and verified, and sees the dataset until `access_until`
- an old, used, withdrawn or unknown link gives the same 404
- inviting the same address again replaces the first link
- an existing verified account with that address gives its password on the page and accepts; another signed-in account cannot
- an unverified account with that address gets a new password, and its old password and sessions stop working, because anyone could have registered it
- if the inviter no longer owns the dataset, or it is deleted, accepting makes the account but gives no access
- accepting twice at once makes one account and one grant
- sharing with the person directly, or removing their access, closes the open invitation for that dataset
- the owner sees open invitations and can withdraw them; 20 invitations a minute are the limit

**Done when** an invited partner creates an account and opens the dataset.

### #66 Class colours

**Files:** `crates/tiles/src/raster/{render,window}.rs`, `crates/tiles/tests/classes.rs`

**Interfaces:** `Style` gains `classes: Vec<Class>`, with `struct Class { value: f64, colour: [u8; 3] }`. If it is empty, everything is drawn as today. The tile route passes an empty list until #45.

**Tests**

- each class of `landcover-classes-uint8.tif` gets the chosen colour instead of the one in the file
- a value without a class is transparent, and so are empty pixels, also when a class has the no-data value
- classes on a float raster match only the exact value
- `satellite-rgb-uint8.tif` ignores classes and keeps its colours

**Done when** the tests pass and `values_match_gdal` still does.

### #46 More vector formats

Two pull requests: the converter, then the app.

**Files:** `services/convert/src/{job,vector}.rs`, new `services/convert/src/{formats,reader}.rs` and `reader/{csv,parquet}.rs`; then `app/src/services/uploads.rs`, `app/src/jobs/convert_version.rs`

**Interfaces:** `job.json` gains `"format"`. Without it, the converter picks `geotiff` or `gpkg` from the kind, so both halves can be merged in any order.

| `format` | Upload ends in | Stored as | Read with |
| --- | --- | --- | --- |
| `geotiff` | `.tif`, `.tiff` | `source.tif` | as today |
| `gpkg` | `.gpkg` | `source.gpkg` | as today |
| `shapefile` | `.zip` | `source.zip` | GDAL, through `/vsizip/`, without unpacking to disk. A zip without a shapefile may hold one GeoTIFF, NetCDF, GeoPackage or GeoJSON file, which is unpacked |
| `geojson` | `.geojson`, `.json` | `source.geojson` | GDAL |
| `csv` | `.csv` | `source.csv` | our own code, see below |
| `parquet` | `.parquet` | `source.parquet` | our own code, see below |

**CSV and GeoParquet are read by our own code.** `geotrove-convert read` turns them into a table of text in `work/`, with the shapes as WKT and the type of each column in a `.csvt` file. From then on, GDAL reads that table and the file goes the usual way. The reader runs inside the sandbox, like GDAL, because the file is hostile. It holds only a few rows in memory, and may take 2 GB at most. A shapefile is refused if GDAL cannot turn its text into UTF-8, because its `.cpg` is missing or wrong.

- **Parquet:** Ubuntu 26.04 ships GDAL 3.12.2 without that driver, tested on 27 December 2026. The reader uses the Rust [parquet](https://crates.io/crates/parquet) crate, one batch of rows after another, and takes shapes stored as WKB. A file without the `geo` entry of GeoParquet needs coordinate columns, as a CSV file does.
- **CSV:** GDAL guesses the type of a column from the start of a file, so later values were cut or lost, and `007` became 7. The reader looks at every row. Only whole numbers without leading zeros and ordinary decimals count as numbers, so `01.11` and `12e4` stay text. An exponent with a sign, such as `1e-05`, is a number. The file must be UTF-8 and have as many fields in every row as in the first.
- **A table, not FlatGeobuf,** because the FlatGeobuf writer for Rust keeps something for every row in memory.

For CSV and plain Parquet, the coordinate columns are found by name, in any case: `longitude`, `lon`, `long`, `lng`, `centroid_x` or `x`, and `latitude`, `lat`, `centroid_y` or `y`. The dataset page says which two placed the points. Where no columns have these names, or they hold no degrees, whoever may upload a correction chooses two on the dataset page: the job then carries them as `coordinates`, and the refusal before it carries the file's `columns`. They must hold degrees (EPSG:4326). Where semicolons separate the columns, a comma may be the decimal mark. A first line such as `sep=;` names the separator. Rows without usable coordinates are left out of the map, and `meta.layers[].skipped` counts them for the owner.

**Tests**

- `countries.shp.zip`, `rivers.geojson`, `places.parquet` and `weather-stations.csv` become maps with 177, 13, 243 and 238 shapes
- a zip with two shapefiles gives two layers; one with no file that can become a map fails and says what to zip; an archive inside the archive is not opened, and names such as `../x.shp` reach no other file
- a shapefile without `.prj` fails with "This file has no coordinate system"
- attribute text in Latin-1 with a `.cpg` file is read correctly
- a zip with more than 100 shapefiles fails with "This archive holds more than 100 shapefiles"
- a CSV with semicolons or tabs works; one without coordinate columns fails with "This file has no coordinate columns. Name them longitude and latitude, lon and lat, or x and y"; coordinates beyond 180 or 90 count as unusable
- a truncated file, and one renamed from another format, fail with "This file is damaged or is not a …", naming the format
- a zip that grows without end stops at the limits of the job
- memory does not grow with the number of rows, shown with a generated CSV and a small memory limit, and tried by hand with GeoJSON, GeoParquet and CSV of 500 MB
- the app refuses other names, such as `sea-surface-temperature.nc`, with "This kind of file does not work here. Upload a GeoTIFF, GeoPackage, zipped Shapefile, GeoParquet, GeoJSON or CSV file"

**Done when** each format can be uploaded and seen on a map.

### #41 Institute sign-in

**Files:** migration, `app/src/settings/institute.rs`, `app/src/social.rs`, handler `auth/social`, `Login.tsx`, `app/tests/institute_sign_in.rs`, `app/tests/institute_systems.rs`

The framework signs people in with OAuth and OpenID Connect (`docs/social-login.md` in the crate). Each of the three systems below has a setting such as `google_sign_in`, and one such as `google_client_secret`, which is stored encrypted. They can be on together, each with its own button, and can change while the app runs. An account belongs to one of them, which alone says whether the person is staff. Laravel makes its drivers once, at the start, so a small driver of our own looks up the system at each sign-in:

- `microsoft` does what the built-in driver does. `tenant` must be one organisation's id, and an ID token from another one is refused. The setting refuses `common`, `organizations` or `consumers`, because anyone could then become staff.
- `google` is for Google Workspace, and uses Laravel's own driver. `domain` must be one organisation's domain, and an account without it in the claim `hd` is refused with a message.
- `openid` is for Keycloak and similar systems, set up with the three addresses `authorize_url`, `token_url` and `user_url`, which must use HTTPS. A person's details may be in the user info or in the ID token.

`staff_claim` names the claim and value that mark staff, such as `roles=staff`. Without it, or for a person who lacks it, sign-in works but makes nobody staff, because such systems also hold guests and partners. Microsoft also needs the claim `xms_edov`, or every address counts as unconfirmed. Google sends no roles, so there the domain can be the mark. The README says how to set up each.

An account whose address nobody confirmed belongs to whoever confirms it. So whatever confirms it, a sign-in, a new password or an invitation, also removes the ways in that were there before: the password, the link to an institute account, and all sessions. Sessions end only when the password changes, so an account without one gets a random one.

The maintainer decided that any system with OpenID Connect should work, with support for Microsoft and Google. SAML is not planned.

**Tests,** with the framework's fake provider

- the first sign-in makes an account; the next finds it by provider and id, also after the address changed there
- each sign-in with the staff claim sets `staff_until` to 30 days from now; signing in with a password does not
- a guest of the institute's system, who lacks the claim, does not become staff, and the next sign-in of someone who lost it clears `staff_until`; neither touches `staff_by_hand_until`
- a confirmed address that belongs to an account already linked to another id is refused, so a reused address never inherits an older account
- a confirmed address links an existing account that has no link yet; if that account was never verified, its old password and sessions stop working
- an address that the provider has not confirmed never links to an existing account; a new account must confirm it by email
- an account without a password can set one through the reset email; if its address was never confirmed, that also removes its link to an institute account
- cancelling at the provider leads back to sign-in with a message
- with no provider set, the button is missing and the routes answer 404

**Done when** a staff member signs in through a test provider that runs in a container.

### #69 Backups

**Files:** `scripts/backup.sh`, `scripts/restore.sh`, `tests/e2e/backup.sh`, `docs/backups.md`

`backup.sh DIR` first dumps the database with `pg_dump`, then copies new files from storage with rclone in a container on the private network. Last, it writes `dataset_deletions` to a file, once #27 has made that table. Files never change, so every file of a finished version is then either copied or in that list. `restore.sh DIR` works only on an empty system.

**Tests**

- a backup made during an upload restores; the unfinished upload is cleaned up later
- after a restore into empty volumes, a private raster and vector show the same tiles and downloads, and strangers get 404
- a dataset deleted between the dump and the copy does not make the backup fail
- a backup with any other missing or changed file fails its check and names the file
- `restore.sh` refuses a system that holds data
- neither script prints a password or opens a port
- after #27: a dataset deleted since the backup stays deleted, because restoring applies the newest list found

`docs/backups.md` says that backups hold private data, that `.env` must be kept separately, and how to run both on a schedule.

The scripts can be written now. The test of tiles needs #17, #18 and #19.

**Done when** the restore test runs weekly in CI. Doing it on a real test server is part of #56.

### #47 Attribute tables

**Files:** a new `services/convert/src/table.rs`, `services/convert/src/vector.rs`, `app/src/jobs/convert_version.rs`

**Interfaces:** the sandbox writes `work/table-{i}.parquet` for each layer in `meta.layers`, and the worker stores it as `derived/{ver}/table-{i}.parquet`. The worker records their number as `meta.tables`. A table is GeoParquet 1.1 with all rows in the order of the source, also those without a shape, all columns but binary ones, and shapes in the original coordinate system.

GDAL here cannot write Parquet (see #46), so our own code does. For a GeoPackage, Shapefile or GeoJSON file, `ogr2ogr` first copies the layer to a GeoPackage, which keeps every value that fits the type of its column, and every shape. FlatGeobuf does not: it turns an empty point into the point 0 0, fails on an empty line and drops heights. A GeoParquet or CSV file is read directly, so GeoParquet keeps every type. Curves become straight lines. Column names are those of the map, which differ from the source where a name repeats or holds a line break. A CSV column of numbers stays text if a 64-bit float would change a value. A layer of more than 1998 columns is refused.

**Tests**

- for each vector file in `tests/data/`, rows, column names, types and values equal what `ogrinfo` reads from the source, also empty values, dates and 64-bit numbers
- an expected table that is missing, or is a link, ends the job as `failed`
- memory does not grow with the number of rows
- the space set aside for vectors is measured again and corrected
- the version becomes `ready` only when map and tables are stored

**Done when** each new vector version has its tables. Versions converted earlier have none, and later features must accept that.

### #45 Style editor

**Files:** migration, `app/src/models/style.rs`, handler `styles`, `app/src/http/handlers/tiles.rs`, `app/resources/js/pages/datasets/style.tsx`, `app/resources/js/lib/{dataset-map,style}.ts`, `app/tests/styles.rs`

**Interfaces:** each version can have a style. It can change, unlike the version's files. A version without one uses that of the newest earlier version that is shown and not withdrawn, so a correction keeps its look. The server checks a style as a typed struct:

- raster: `{"type":"ramp","min":…,"max":…,"ramp":"viridis"}` or `{"type":"classes","classes":[{"value":1,"colour":"#1f77b4","label":"Forest"}]}`
- vector: `{"type":"vector","layers":[{"layer","colour","by","stops":[{"value","colour","label"}],"mode":"single"|"categories"|"steps","label","popup":[fields]}]}`

The raster tile route gains `classes=1:1f77b4,2:ff7f0e`. At most 64 classes or stops. Vector styles are applied in the browser.

**Tests**

- a saved style is what the next visitor sees first, and changing the view does not save it
- colours that are not `#rrggbb`, a minimum above the maximum, more than 64 classes, NaN and unknown kinds are refused
- a style taken over from an earlier version that names a column or layer which this one lacks falls back to the default for that part, and the editor says so
- a new class and label saved for an unreleased or withdrawn version appear in no answer to a viewer, also not on the page of another version
- a raster with red, green and blue bands offers no colours to edit
- two different styles never share an `ETag`; wrong `classes` in the address answer 422, but only to people who see the dataset
- a popup shows `<img onerror=…>` in an attribute as plain text
- deleting the style brings back the earlier version's style, or the default if there is none
- each colour scale has a legend, and the preview matches the saved map

**Done when** a saved style is what everyone who may open the dataset sees first.

### #50 Zenodo import

**Files:** migration, `app/src/services/zenodo.rs`, job `ImportZenodo`, handler `imports`, model `Attachment`, `app/resources/js/pages/imports/zenodo.tsx`, `app/tests/zenodo.rs`

A person pastes an address or DOI. The page lists the record's files, and the person picks the one for the map. The others become attachments. The dataset starts private, with title, description, authors, keywords, licence, publication's DOI and address filled in.

**Test answer:** `app/tests/fixtures/zenodo-record.json` is a real answer of `GET https://zenodo.org/api/records/7254221`, with invented names for the authors. It confirms the field names: `files[].key`, `size`, and `checksum` as `md5:…`. Links in an answer are never used; every address is built from the number and the file name.

**Tests,** with the framework's fake HTTP client

- only a number leaves the form: `10.5281/zenodo.7254221`, `https://zenodo.org/records/7254221` and `https://doi.org/10.5281/zenodo.7254221` work, and any other host is refused
- the worker talks only to `zenodo.org`, also when a link or redirect in the answer points elsewhere
- a file above `upload_limit` is refused before it is fetched, and a stream longer than announced is stopped
- a wrong checksum ends as `failed` with a reason, and leaves no file behind
- a worker that stops halfway continues without a second dataset
- HTML in the description becomes plain text
- a restricted or missing record, a busy server and a record without a usable file each give a readable reason
- attachments follow the access of their version, go with it when it is withdrawn or deleted, and downloads of them are logged and can be continued

**Done when** a small public record is imported in a test that does not reach Zenodo.

### #67 Prepare the policy

**Files:** `app/src/policies/{dataset,visitor}.rs`, the handlers that call them, `app/tests/access_matrix.rs`, `app/tests/access-matrix/`, a new `app/tests/access-levels.json`

Makes the [shared names](#shared-names) without changing any answer. `edited_by` equals `managed_by` for now. Details and styles use `editable_or_404`, and uploads `fillable_or_404` since #23. Grants keep `managed_or_404`. Tiles and downloads share `served_or_refused`. The show page and the catalog, if it is there, pick the version with `DatasetVersion::shown()`.

**Tests**

- the matrix gives the same answer for every route and person as before, compared in the pull request
- the matrix test fails if a route names no right, or a situation leaves out a person
- a download stops after the part in progress when the account behind it is removed

**Done when** the matrix passes in its new form.

### #48 Access log

**Files:** migration, `app/src/models/access_log.rs`, handler `access_logs`, `app/resources/js/pages/datasets/log.tsx`, `app/tests/access_log.rs`

**Tests**

- opening the page writes `open`, once an hour for each person and version; so do the tiles of a map, the pages to edit the details and the style, and the table; reads of the details or the state of a version with a token count the same way, for each token; the owner's own visits are not written, nor are the tiles of guests, who are counted once an hour for each dataset
- the owner sees name, action, version and time, newest first, 50 to a page; the pieces of one download on one day are one line
- guests appear as a daily number, without address; it counts one visit an hour for each network address, or for each token, so people who share one count together
- the entries of a person whose account is gone stay, without a name
- a colleague, an editor and a stranger get 404
- if the log cannot be written, a download of data that is not public is refused

The page is `/datasets/{dataset}/log`, linked from sharing. A day is a day in UTC, and the pieces of one download are those of one person and version on that day. The owner's downloads are listed, because every download of data that is not public is logged.

**Done when** the owner sees the entries of their own datasets only.

### #49 Administration

**Files:** migration, `app/src/policies/admin.rs`, handlers in `app/src/http/handlers/admin/`, pages in `app/resources/js/pages/admin/`, `app/src/jobs/convert_version.rs` for `derived_bytes`, `app/tests/admin.rs`

`accounts:admin {email}` on the server makes an administrator, and with `--remove` takes the role away. No page can. Accounts are listed with name, address, last sign-in, staff date and storage used. Failed conversions are listed with owner, file size, time and reason, but without title or file name.

**Tests**

- everyone else, also guests, gets the same 404 as for a page that does not exist
- being an administrator opens no dataset and adds nothing to lists or the catalog
- a disabled account cannot sign in, its sessions and remembered sign-ins end at once, and it counts as a guest; people it shared with keep their access
- an administrator cannot disable themselves
- storage adds up originals, map copies, tables, photos and attachments, for each account and in total
- the settings page changes only the settings that cannot open private data, and never shows a secret

**Done when** only administrators reach the screens.

### #44 Catalog

**Files:** migration for the search index, `app/src/services/catalog.rs`, handler `catalog`, `app/resources/js/pages/catalog.tsx`, `app/tests/catalog.rs`

**Interfaces:** `GET /catalog?q=&bbox=west,south,east,north&from=&to=&kind=raster|vector|images&keyword=&licence=&sort=newest|oldest|title&page=`. Twenty to a page. Without `sort`, best match first, or newest first without words. A keyword is matched whole and whatever its capitals, a licence exactly. The page offers the licences and keywords of the datasets that the visitor may see, the most used first when there are too many. `GET /catalog/outlines` takes the same filters and answers GeoJSON with at most 500 outlines, and `total` with the number that match. Outlines come from `footprint` of the version that is shown.

The index covers title, description and keywords with PostgreSQL's `simple` language, because an institute writes in several. `/datasets` stays as the list of a person's own and shared datasets.

**Tests**

- each person of the matrix gets only their datasets, in the list, the outlines, `total` and the number of pages
- until #29, a guest gets an empty catalog, not an error
- words are found in title, description and keywords; quotes and `-` work; `'`, `%` and `:*` do no harm
- a box across longitude 180 finds data on both sides; a box that is no box is refused
- `kind` and the outline come from the same shown version, so neither gives an unreleased one away
- a time filter finds every dataset that overlaps it, and leaves out those without a time
- a dataset without a map-ready version is in the list, but has no outline
- the outline is that of the newest shown version, and there is none while that one is withdrawn (with #27); an unreleased version never changes it (with #43)
- with 10,000 datasets, the answer takes under 300 ms

**Done when** each kind of person gets only their datasets, in the list, on the map and in the counts.

### #27 Withdraw and delete

**Files:** migration, handler `withdrawals`, `datasets::destroy`, job `DeleteFiles`, `app/src/policies/dataset.rs`, `show.tsx`, `app/tests/withdraw.rs`

**Withdrawing** hides a ready version and can be undone. Its files do not change. If it is the newest shown version, people who see the dataset find the notice, the date and the reason on its page. The version before it does not take its place, because it may have the same fault. Tiles and downloads answer 410 to them, and still work for those who may edit.

**Deleting** is final. One transaction removes the rows and writes `dataset_deletions`. The job then removes everything under `originals/{ver}/`, `derived/{ver}/` and `attachments/{ver}/`, and an hourly command repeats it until `files_deleted_at` is set. That happens two hours after the deletion at the earliest, because a request that began before it may still store something. A worker that is converting looks every 5 seconds whether its version was deleted. The owner types `delete` to confirm.

Whatever adds a row for a dataset turns the error for a dataset deleted a moment before into a 404, with `deletions::gone_is_404`. New files of a version go into one of the three folders above, or `deletions::FOLDERS` has to name theirs.

**Tests**

- after withdrawing, page, tiles and download refuse the next request, also with `If-None-Match`, and a running download stops after the part in progress
- strangers get the same 404 before and after
- undoing brings back the same bytes
- deleting works for a version in every status: an open upload is ended in storage, a conversion is cancelled, and a worker that finishes late leaves no file behind
- if storage fails while deleting, nobody can open the data and the next run removes the files
- a version whose dataset was deleted is 404 for its former owner too, and the access log keeps its rows
- a colleague and an editor cannot withdraw or delete

**Done when** nothing of a deleted dataset is left in storage or answers a request.

### #29 Projects and the public level

The [image plan](image-collections.md#task-2-projects) has the tables, routes and most tests. This plan adds:

- a dataset without a project can be made public by its owner; `agreed_access` then counts alone
- going public needs a shown version that is not withdrawn, and a page that lists what becomes visible: every released version and its attached files, withdrawn ones too, with every column name of a vector file. The owner confirms that list, and the server refuses if it has changed since
- a dataset that leaves its project, or whose project is deleted, is held back: `agreed_access` becomes empty, and the owner is told. Otherwise one that was agreed to be public, but was narrowed to members by its project, would become public by leaving
- a guest's tiles and downloads have a request limit for each network address, in the settings `guest_tiles` and `guest_downloads`
- lowering the level, or making the project private, counts from the next tile on

This task changes the rule in `AGENTS.md` that only verified accounts can open datasets, and lets a guest's download and visit be logged without a person.

**Done when** a guest opens a public dataset, and nothing else.

### #43 Versions

**Files:** migration, `app/src/services/uploads.rs`, handlers `versions` and `datasets`, `app/src/policies/dataset.rs`, `app/src/jobs/convert_version.rs` for the checksum, `app/resources/js/pages/datasets/show.tsx`, `app/resources/js/lib/cite.ts`, `app/tests/versions.rs`

`POST /datasets/{dataset}/versions` takes an optional `change_note`, and requires it once a version was released. A version that becomes ready gets `released_at` at once if none was ever released, also when it is number 2 after a failed first upload. The one exception is a version with `needs_release`, which marks an upload by an assistant: it waits if anyone but the owner can find the dataset at that moment, or from a set date on. #23 sets the mark, or this task does if it comes second. An archive of photos only adds to its collection, and only the owner sees those photos, so it needs no note and never waits. This has to change when collections can be shared. A file that was announced before the first release may have no note. The migration sets `released_at` for all versions that are ready. The worker computes the checksum while it copies the original to scratch.

`POST /versions/{version}/release` has a twin in the API, with the scope `write`. An assistant can use it only while nobody but the owner can find the dataset.

The page opens the newest shown version, or one chosen by number, and lists the others. A version that is not released is 404 for everyone who may not edit, also while it is uploading or converting. This replaces the 409 of the thin slice for them. The citation is `{authors} ({year}). {title} (Version {number}). {platform}. {address}`, with the owner's name if there are no authors. If the source has a DOI, `Source: https://doi.org/…` follows. It does not replace the address, because it leads to the original and not to a corrected version.

**Tests**

- while version 2 is uploading, converting, failed or waiting for release, everyone else sees version 1 and gets 404 for version 2 on every route, and the numbers do not show that it exists
- an owner or editor sees the preview and releases it; from the next request on, it is what everyone sees
- after a damaged first upload, the second is shown when ready, and needs no change note
- version 1 keeps its page, tiles, download and checksum
- a version that is not ready, or is withdrawn, cannot be released; releasing twice changes nothing
- when version 2 is withdrawn, the page shows the notice, and version 1 is still available by its number
- the checksum equals that of `sha256sum`
- the address of version 1 stays the same after version 2 is released

**Done when** a second version can be uploaded, released and downloaded, and the first is unchanged.

### #40 Levels, groups and editors

**Files:** migrations, `app/src/policies/dataset.rs`, models `Group` and `Grant`, handlers `grants` and `projects`, `Sharing.tsx`, `app/tests/levels.rs`

- **Internal** opens a dataset, or the page of a project, to staff. Choosing it asks for the same confirmation as going public, because nobody knows all staff by name. `accounts:staff {email} --days {n}` sets `staff_by_hand_until`, so this task does not wait for #41.
- **From a date:** once `public_from` has passed, the owner's level counts as public. A project still narrows it. Code reads the level with `Dataset::agreed_now()`, or with `agreed_to` in a condition, and never `agreed_access` alone. Only the owner sees the date. Choosing it asks for the same confirmation as going public.
- **Groups:** a grant or a project membership names a person or a group. Staff can share with every group, others only with groups they belong to. #68 adds the page to manage them; until then, tests make them.
- **Editors** get the edit right. Until now, every grant was a viewer's. If #45, #48 or #23 is merged later than this task, it adds its own test as an editor.

**Tests**

- every row and column of [Who can see a dataset](#who-can-see-a-dataset), for lists and pages
- one second before `public_from` a guest gets 404, at that moment 200, without any job running
- lowering the level, moving to another project, leaving one, or its deletion also clears `public_from`, unless the owner confirms the date again, so an old date never opens a dataset later
- the date never shows on the page or in the API to anyone but the owner
- someone with a grant of their own that has ended, and one through a group that has not, still sees the dataset, and the other way round
- leaving a group ends access from the next request on; deleting a group ends its grants
- sharing with a group one does not belong to answers the same as with a group that does not exist
- an editor changes details and style, uploads and releases, and gets 404 on sharing, level, withdrawing, deleting, the log and the AI setting
- an editor whose date passes during an upload is refused at the next part, and the owner can finish or give up that upload

**Done when** the access matrix covers every level and role.

### #68 Groups screen and opening private data

**Files:** migration, handlers `admin/groups`, `admin/openings`, `admin/owners`, pages in `app/resources/js/pages/admin/`, `app/src/policies/dataset.rs`, `app/tests/admin_openings.rs`

**Tests**

- without an opening, an administrator gets 404 on private data like anyone else
- an opening needs a reason, lasts one hour, lets that administrator see and download, and never edit or manage
- the opening is written to the log as `admin_open` with its reason before the first answer; the owner sees both, and gets an email with the reason, also if the dataset then moves to someone else
- an opening never counts for a token or an assistant
- an administrator who loses the role loses the opening at once
- a collection of photos cannot be opened, and answers like a dataset that does not exist
- a dataset can move to another verified account, but not to the administrator who moves it; the old owner cannot change it any more, opens it only if it is open to them in another way, and gets an email, also with a disabled account, and the new owner gets one too and sees who moved it in the log
- moving it ends open invitations, what assistants have proposed to the old owner, a day that still lies ahead on which it would become public, and what the old owner agreed to beyond what its project allows now; everything that is open stays open
- a change that the old owner began before the move, such as sharing or deleting it, is refused after it
- the files of a dataset that moves count for the new owner, also beyond their storage limit, which only stops their next upload
- a collection of photos can move too, because its photos would otherwise be lost with an owner who leaves
- administrators cannot add themselves to a group; adding anyone writes `group_change` with both names to the log of each dataset that the group reaches, where its owner sees it
- when someone in a group opens or downloads a dataset, its log names the group and the administrator who added them, also if they joined before the group could open it
- adding someone to a group shows how many datasets this opens, without naming them

Two administrators, or one with a second account, can still work together. The record names them, but nothing stops them.

**Done when** no administrator can open private data without leaving a record that its owner sees.

### Tokens, API, command line and MCP

[ai-access.md](ai-access.md) has the order and the rules. #23 can start as soon as #67 is merged. It does not wait for the levels:

- It adds `Script` and `Assistant` to `Through`, and the AI setting as one more condition. A new level then works for tokens without more code.
- `Visitor::reload` also loads the token again, so an ended token stops a running download.
- Later tasks of this plan add their own API routes only if #23 is merged. If it is not, #23 adds them.
- Tools for sharing, publishing and deleting in #53 follow the web app. They need #27 and #29.
- Uploading a corrected version needs no confirmation if only the person who uses the assistant may edit the dataset, because nobody else sees it before release. If anyone else may edit it, or is invited to, the person uploads the file. Releasing always follows the rule in that plan.

### Last: before real private data

#56 covers the outside review, its fixes, and a restore on a test server. Until it is done, only public or sample data goes in.

## Questions for the maintainer

None of these holds up the first tasks.

| Question | Needed for | Until then |
| --- | --- | --- |
| Institute servers or a cloud provider? | #56, and where backups go | backups to a folder |
| Who does the outside security review? | #56 | public and sample data only |

The others in [#60](https://github.com/antosubash/geotrove/issues/60) do not touch this release.

## Done when

- Every issue in the table above but #54 and #56 is merged, and the access matrix covers every route, level and role. #54 joins if its OAuth package is ready in time.
- One group's public datasets are in Geotrove, with details, styles and citations, and a guest finds them in the catalog.
- A backup of that system was restored.
