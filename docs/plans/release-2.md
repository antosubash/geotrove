# Release 2 plan

**Goal:** Private data moves in, and a paper cites a dataset here. People find data that they have to ask for, a published version has a DOI, and QGIS and other programs open the data directly.

**Architecture:** Everything stays in the one Laravel app, with its worker and the converter without network. The new ways to find, ask for and review a dataset are conditions in `app/src/policies/dataset.rs`. The new addresses for other programs are part of the [API](../api.md) and use its tokens and access rules. The only new service that the server talks to is DataCite, and only when it is set up.

**Spec:** [docs/design.md](../design.md). The rules in [AGENTS.md](../../AGENTS.md) hold, and so do the rights, tables and shared names of the [release 1 plan](release-1.md), which this plan extends.

Three things of release 1 are still open and stay there: chat apps ([#54](https://github.com/antosubash/geotrove/issues/54)), and the outside review and the restore on a real server ([#56](https://github.com/antosubash/geotrove/issues/56)). Real private data waits for #56, however much of this plan is done.

## What can start when

Each line runs in order. The lines run side by side.

| Line | Issues in order | First one waits for |
| --- | --- | --- |
| **Room** | [#311](https://github.com/antosubash/geotrove/issues/311) room on the dataset page | nothing |
| **Access** | [#312](https://github.com/antosubash/geotrove/issues/312) find, [#313](https://github.com/antosubash/geotrove/issues/313) ask, [#314](https://github.com/antosubash/geotrove/issues/314) ask without an account, [#315](https://github.com/antosubash/geotrove/issues/315) review | [#311](https://github.com/antosubash/geotrove/issues/311) |
| **DOIs** | [#316](https://github.com/antosubash/geotrove/issues/316) DataCite, [#317](https://github.com/antosubash/geotrove/issues/317) DOI of a version (also waits for [#312](https://github.com/antosubash/geotrove/issues/312)) | nothing |
| **Usage** | [#318](https://github.com/antosubash/geotrove/issues/318) usage statistics | [#311](https://github.com/antosubash/geotrove/issues/311) |
| **Time** | [#319](https://github.com/antosubash/geotrove/issues/319) converter, [#320](https://github.com/antosubash/geotrove/issues/320) app, [#321](https://github.com/antosubash/geotrove/issues/321) time slider (also waits for [#311](https://github.com/antosubash/geotrove/issues/311)) | nothing |
| **Programs** | [#322](https://github.com/antosubash/geotrove/issues/322) STAC, [#323](https://github.com/antosubash/geotrove/issues/323) maps in QGIS | nothing; these two also run beside each other |
| **Features** | [#324](https://github.com/antosubash/geotrove/issues/324) converter, [#325](https://github.com/antosubash/geotrove/issues/325) OGC API Features, [#326](https://github.com/antosubash/geotrove/issues/326) addresses on the dataset page (also waits for [#311](https://github.com/antosubash/geotrove/issues/311) and [#323](https://github.com/antosubash/geotrove/issues/323)) | nothing |

| Issue | Size | Suggested model |
| --- | --- | --- |
| [#311](https://github.com/antosubash/geotrove/issues/311) Room on the dataset page | small | Sonnet |
| [#312](https://github.com/antosubash/geotrove/issues/312) Find a dataset without opening it | large | Opus |
| [#313](https://github.com/antosubash/geotrove/issues/313) Ask for access | medium | Opus |
| [#314](https://github.com/antosubash/geotrove/issues/314) Ask without an account | small | Sonnet |
| [#315](https://github.com/antosubash/geotrove/issues/315) Review before publishing | large | Opus |
| [#316](https://github.com/antosubash/geotrove/issues/316) Register DOIs with DataCite | medium | Opus |
| [#317](https://github.com/antosubash/geotrove/issues/317) DOI of a version | medium | Opus |
| [#318](https://github.com/antosubash/geotrove/issues/318) Usage statistics | medium | Sonnet |
| [#319](https://github.com/antosubash/geotrove/issues/319) Convert NetCDF | large | Sonnet; Opus if grids cause trouble |
| [#320](https://github.com/antosubash/geotrove/issues/320) Store and draw time steps | medium | Sonnet |
| [#321](https://github.com/antosubash/geotrove/issues/321) Time slider | medium | Sonnet |
| [#322](https://github.com/antosubash/geotrove/issues/322) STAC | medium | Sonnet |
| [#323](https://github.com/antosubash/geotrove/issues/323) Maps in QGIS | small | Sonnet |
| [#324](https://github.com/antosubash/geotrove/issues/324) Shapes that can be searched by area | large | Opus |
| [#325](https://github.com/antosubash/geotrove/issues/325) OGC API Features | medium | Sonnet |
| [#326](https://github.com/antosubash/geotrove/issues/326) Addresses on the dataset page | small | Sonnet |

### Keeping the queue short

In release 1, pull requests that changed the same pages waited for each other for hours. So here:

- **One open pull request for each line.** The next part of a line starts when the one before is merged.
- **At most four open pull requests that change code,** over all lines. Each one runs for 10 to 20 minutes in CI, and jobs queue behind each other.
- **Only the access line changes who may see what.** #317 adds one public address, and the others only call the conditions that exist.
- **#311 comes first,** because seven parts add something to the dataset page. Until it is merged, start the parts that do not touch that page: #316, #319, #322, #323, #324.
- **Files of their own.** Each part has its own handler, service, component, route file, test file and file in `app/tests/access-matrix/`. What it adds to a shared file is one line or one field.
- **#320 and #324 both change `convert_version.rs`,** each in a step of its own. #316 and #323 may add a setting before #311 has split `settings.rs`. The later one to merge brings in `main`.
- **Shared lists.** `app/lang/de.json` is sorted, so put a text where it belongs. In the status list of `AGENTS.md`, put a line next to the one it extends, not at the end.

## Decisions

Made while planning, on 28 December 2026. The maintainer can change any of them until its task is built.

1. **“On request” is a switch beside the level, not a level in the row.** Its owner lets everyone find a dataset and ask for access, whoever may open it already. So a dataset can be open to staff and on request for everyone else.
2. **Whoever finds a dataset does not learn where it lies.** The outline of a file can itself be the secret, such as the place of a rare plant. They see its details, but no map, outline, file name or column name, and a search by area leaves it out.
3. **An owner can write terms,** and whoever asks has to accept them. The text and the time are kept with the request. There are no signed documents.
4. **Review is off until the institute names the people who do it.** It covers what opens to everyone. Sharing with people, groups, a project or staff needs none.
5. **Each version gets a DOI of its own,** when its owner asks for one. There is no extra DOI for all versions together. A dataset that has a DOI elsewhere, such as an import from Zenodo, gets none here, because one thing should have one DOI.
6. **DOIs come from DataCite** and are off until the institute has an account there. All tests use simulated answers.
7. **A DOI outlives the data.** Its owner can still hide or delete the dataset. The address of the DOI then shows a page that says what it was.
8. **Usage is counted from the access log,** without storing anything new about people. Everyone sees the totals of a public dataset, and only its owner sees them by month.
9. **Each time step of a NetCDF file becomes a map of its own.** The code that draws maps and the tests that compare it with GDAL then stay as they are.
10. **QGIS gets rasters through WMTS and vectors through OGC API Features.** Its [manual](https://docs.qgis.org/latest/en/docs/user_manual/working_with_ogc/ogc_client_support.html) lists both, with sign-in, and does not list OGC API Tiles. STAC is for finding datasets, also from Python and R.

## Access

### The right to find

A new right comes before those of [release 1](release-1.md#rights). Each right includes the ones before it.

| Right | Lets a person | Who |
| --- | --- | --- |
| **find** | see the title, description, licence, keywords, authors, time covered, source, owner's name, kind, and the number, date, size and DOI of each released version; ask for access | everyone, also guests, while the owner lets everyone find it and its project, if it has one, is public; and whoever may see it |
| see, edit, manage | as in release 1 | as in release 1, and reviewers may see what waits for their review |

```rust
// app/src/policies/dataset.rs
impl Dataset {
    /// The datasets whose details this visitor may read. For the catalog and the dataset page, and for nothing else.
    pub fn found_by(visitor: &Visitor) -> Condition;     // visible_to | by_offer
    // found_or_404: (visitor: &Visitor, id: Uuid) -> laravel::Result<Self>
    // visible_to gains by_review with #315
}
```

- **`catalog::matching` keeps to `visible_to`,** because the MCP server, the start page, the outlines and STAC use it too. Only the list, the count and the choices on the catalog page use a second function, `catalog::findable`, which starts from `found_by`. With a box, it is the same as `matching`.
- `only_for_its_owner` is false for a dataset that everyone may find. Otherwise an assistant could write private text into its description. `if_open_to` does not narrow `by_offer`, because everyone can read it anyway.
- Tiles, downloads, rows, values, styles and all other routes keep `visible_to`. They answer 404 to someone who may only find the dataset, as they do for a dataset that does not exist.
- The API, the command line, the MCP server and STAC list what a person can open, not what they can only find.
- `access-levels.json` gains `find` between `none` and `see`. The comparison of lists with pages then says: the catalog lists exactly what has a page, and outlines and `/datasets` hold exactly what a person may see.

| Task | New situations | New people |
| --- | --- | --- |
| [#312](https://github.com/antosubash/geotrove/issues/312) | on request; on request and open to staff; on request in a project that is not public | |
| [#313](https://github.com/antosubash/geotrove/issues/313) | | someone who has asked; someone whose request was refused |
| [#315](https://github.com/antosubash/geotrove/issues/315) | waits for review; newest version waits for review. In every situation there is also a refused one | reviewer, former reviewer; the owner, an editor and an administrator are in the group too |

## Shared contracts

**Tables.** Each task adds its own migration.

| Table | Columns | Task |
| --- | --- | --- |
| `datasets` | `on_request bool`, false by default | #312 |
| `datasets` | `terms text nullable` | #313 |
| `access_requests` | `id uuid, dataset_id, user_id nullable, name nullable, email nullable, reason, terms nullable, terms_accepted_at nullable, decision enum[granted,refused] nullable, answer nullable, decided_at nullable, ended_at nullable, timestamps`, and `language nullable` of a guest. `terms` is a copy. `ended_at` is set when a request ends without a decision. At most one that is neither decided nor ended for each dataset and person, or address of a guest | #313; `name`, `email` and `language` are used from #314 on |
| `datasets` | `reviewed_at nullable`: when someone last approved what everyone gets. Whatever is opened or released without a review empties it | #315 |
| `reviews` | `id uuid, dataset_id, group_id nullable, version_id nullable, asked_by nullable, wish jsonb, seen jsonb, note nullable, approved bool nullable, answer nullable, decided_by nullable, decided_at nullable, timestamps`. `group_id` is the group that the owner was told, and `version_id` the version to be released. At most one without an answer for each dataset; one that is taken back is deleted | #315 |
| `dois` | `id uuid, doi unique, system enum[test,live], dataset_id, version_id unique, number, title, authors, publisher, year, licence, state enum[waiting,findable,hidden,failed], error nullable, sent_at nullable, gone_at nullable, timestamps`, without foreign keys, because a row outlives its dataset | #316 |
| `access_logs` | `robot bool`, false by default | #318 |
| `usage_days` | `dataset_id, day, through, opens, downloads`, unique on the first three, without foreign keys | #318 |

**Settings.** None is an environment variable, because each can change while the system runs.

| Setting | Holds | Without it | Task |
| --- | --- | --- | --- |
| `access_requests_per_day` | how many requests one person may send | 20 | #313 |
| `guest_access_requests_per_day` | how many may come from one network without an account | 5 | #314 |
| `reviewers` | the name of the group that reviews | nothing is reviewed | #315 |
| `doi_registry` | `test` or `live`, the repository account and the prefix | DOIs are off | #316 |
| `doi_password` | the password of that account, encrypted | DOIs are off | #316 |
| `token_tiles` | how many tiles a minute one token may ask for | 6000 | #323 |

Administrators cannot change `reviewers`, `doi_registry` or `doi_password` on their page. The first decides who sees data before it is public, and the others make entries that nobody can delete.

**Storage keys:** `derived/{ver}/raster-{v}-{t}.tif`, where `v` is the variable's place in `meta.series.variables` and `t` the time step's place in its `times`, both from 0. `derived/{ver}/features-{i}.fgb` and `features-{i}.rows`, where `i` is the layer's place in `meta.layers`. The second lists where each row is in the first, because the index by area orders shapes by place. `meta.features` counts the layers that have both. The columns of the features are named by their place, `c0` for the number of the row, because GDAL drops names that differ only in case; their names are those of the attribute table, in its order. GDAL's memory grows with the number of shapes, which is accepted for the 1 GB limit and must be solved before it rises to 300 GB. Both lie in a folder that deleting already empties.

**Routes.** Everyone without the right gets the usual 404.

| Route | Who | Task |
| --- | --- | --- |
| `GET /datasets/{dataset}`, `GET /datasets/{dataset}/versions/{number}`, `GET /catalog` | from now on: find | #312 |
| `POST /datasets/{dataset}/access-requests` | find, signed in and verified; from #314 on also guests | #313 |
| `GET /access-requests` | signed in and verified; holds those they sent and those they decide | #313 |
| `POST /access-requests/{request}/decision` | manage | #313 |
| `DELETE /access-requests/{request}` | whoever sent it | #313 |
| `GET /reviews`, `POST /reviews/{review}/decision` | reviewers | #315 |
| `DELETE /reviews/{review}` | manage | #315 |
| `POST /versions/{version}/doi` | manage | #317 |
| `GET /doi/{suffix}` | everyone, also guests | #317 |
| `GET /datasets/{dataset}/usage` | manage | #318 |
| `GET /admin/usage` | administrators | #318 |
| `GET /versions/{version}/raster/{z}/{x}/{y}` and `…/values/{longitude}/{latitude}` gain `?variable=&step=` | see the version | #320 |
| `POST /api/versions/{version}/values` gains `variable` and `step` | see the version | #320 |
| `GET /api/stac` and the addresses below it | everyone, also guests; holds only what they see | #322 |
| `GET /api/datasets/{dataset}/wmts`, `GET /api/versions/{version}/raster/{z}/{x}/{y}`, `GET /api/versions/{version}/vector/{z}/{x}/{y}` | see | #323 |
| `GET /api/datasets/{dataset}/features` and the addresses below it | see | #325 |

**Shared rules**

- Whatever a person writes to someone else, such as a reason or an answer, is shown as plain text and has a length limit.
- Whatever stores more about people changes `privacy.tsx` in the same pull request: #313, #314, #315, #317 and #318.
- An address for other programs sends its token in the header `Authorization`, never in the address. QGIS does this with the method “API Header”.

## Review focus

1. **Finding shows more than it should:** an outline, a count, a file name, a search by area or a shared link. Tests: #312.
2. **Something opens without its review:** through a project, a date, an assistant's proposal, the API or a later version. Tests: #315.
3. **A DOI is made twice, or for something that may change or vanish.** Tests: #316, #317.
4. **A map shows a wrong value, time or place without saying so:** scaled numbers, unusual calendars, longitudes from 0 to 360. Tests: #319, #320.
5. **A new way in forgets a rule:** a token that ended, a withdrawn version, a limit, a line in the access log. Tests: #322, #323, #325.
6. **Requests and answers become a way to send emails to strangers.** Tests: #313, #314.

## Tasks

Each task writes the failing tests first, adds its routes to the access matrix, and updates `AGENTS.md`, `README.md`, the user guide and the design where they change. Each text on a page has its German text.

### #311 Room on the dataset page

**Files:** `app/src/http/handlers/datasets.rs`, a new `app/src/http/handlers/dataset_page.rs`, `app/resources/js/pages/datasets/show.tsx`, new components, `app/src/settings.rs`

`datasets.rs` has almost 600 lines and `show.tsx` lists every prop by hand, so each new feature changes both in the same places. The code that builds the page moves to a file of its own. Its parts, such as the file, the versions and what only the owner sees, become functions that each return one prop with an object. On the page, each part becomes a component that takes that object. Nothing looks or answers differently.

`app/src/settings.rs` is close to 600 lines too, and four parts add settings. Its types move to files in `app/src/settings/`, by subject.

**Done when** all existing tests pass unchanged, except for the names of props, and a new part needs one line in the handler and one on the page.

### #312 Find a dataset without opening it

**Files:** migration, `app/src/policies/dataset.rs`, `app/src/services/{openness,catalog}.rs`, handler `datasets`, `app/resources/js/pages/datasets/{found,project}.tsx`, `app/tests/on_request.rs`, the access tests

On the page where the owner chooses who may see a dataset, a switch says “Everyone may find it and ask for access”. It is there for each level but “Everyone”. Before it is saved, the page lists what everyone then learns. Like the public level, it needs a released version that is not withdrawn. It goes off when the dataset leaves its project, when the project is deleted, when the dataset gets a new owner, and when it becomes public. Saving another level or a date leaves it as the form has it.

Someone who may only find the dataset gets the page `found.tsx`: its details, how to cite it, and how to ask. If the owner cannot be reached, it says to contact the institute, with the setting `help_contact`.

**Tests**

- each person of the matrix gets the right that the table above says, in each situation
- the reduced page, its page data and its link preview hold no file name, outline, bounds, column, change note, attachment, project or name of another person
- the start page, the MCP server, the API and the outlines never hold a dataset that the visitor may only find
- a search by area leaves the dataset out, and `total` and the outlines do too; a search by word, keyword, licence, kind and time finds it
- version pages show a released version only; the number of an unreleased one answers 404
- an assistant's change to the details waits for the owner once everyone may find the dataset
- turning the switch off counts from the next request on
- with 10,000 datasets, the catalog still answers in under 300 ms

**Done when** a guest finds a private dataset whose owner wants that, and gets nothing of its files.

### #313 Ask for access

**Files:** migration, model `AccessRequest`, `app/src/services/access_requests.rs`, handler `access_requests`, `app/resources/js/pages/access-requests/index.tsx`, `found.tsx`, `app/tests/access_requests.rs`

A person gives a reason of at most 1000 characters, and accepts the terms if the owner wrote any. The owner gets an email and sees the request in a list, with the person's name and address and whether they are staff. They grant it, if they like until a day, or refuse it, with an optional answer. Granting makes an ordinary viewer grant through the service that sharing uses. The person gets an email either way. Both kinds of email follow the switch on the account page, and the menu shows the owner how many requests wait.

Only the owner writes the terms and decides, not an editor and never a token. Terms bind only those who ask after they were written; people whom the owner adds by hand accept nothing.

**Tests**

- granting gives access from the next request on, and it ends on the day that the owner set
- someone who already sees the dataset cannot ask, and a second request while one waits is refused; after a refusal, they can ask again after 30 days
- two decisions at the same time make one grant and one email
- a request for a dataset that the person cannot find answers 404, with the same body as for one that does not exist
- a request without the terms, or with a text that has changed since the page was opened, is refused and shows the new text
- waiting requests end when the dataset can no longer be found, is deleted or gets a new owner, and the sender sees that
- a disabled account's requests cannot be granted; closing an account deletes its requests
- the limit for a day holds over all datasets

**Done when** a stranger with an account finds a dataset, asks, and opens it after the owner has agreed.

### #314 Ask without an account

**Files:** `app/src/services/access_requests.rs`, `found.tsx`, `app/tests/guest_access_requests.rs`

Registration is closed by default, so outsiders have no account with which to ask. A guest also gives a name and an email address. The owner sees that nobody has confirmed the address. Granting sends the [invitation](release-1.md#65-invitations) that exists already, so only the reader of that mailbox gets in. Before the decision, nothing is sent to the address. A second request from the same address, while one waits or within 30 days of a refusal, gets the same answer as the first and is not stored. Without a mail server nobody could be answered, so the page then asks people to log in or to contact the institute.

**Tests**

- granting invites with the owner's end date, and the invited person sees the dataset
- the answer to a guest is the same whether or not the address has an account
- the email after a refusal holds nothing that the guest wrote, and goes out once
- granting takes nothing away from an address that has access or an invitation already: an editor keeps role and end date, a viewer gets the later end date
- the limit counts for each network address, also when many requests arrive at once
- name and address are deleted once the days in `leftovers_days` have passed since `decided_at` or `ended_at`, and at least 30 days after `decided_at`, because a refused address has to wait that long; a guest's request that nobody decides ends after 90 days

**Done when** someone without an account asks, is invited and opens the dataset.

### #315 Review before publishing

Two pull requests: the rule and its tests, then the pages.

**Files:** migration, model `Review`, `app/src/services/{reviews,openness,versions}.rs`, `app/src/policies/dataset.rs`, handler `reviews`, `app/resources/js/pages/reviews/`, `app/tests/reviews.rs`

The setting `reviewers` names a group. While it is set, these wait for one of its members:

- the owner's agreement to make a dataset public, now or on a day, or to let everyone find it
- releasing a version of a dataset with such an agreement

What counts is what the owner agreed to, not who can open the dataset at that moment. A project that is open only to its members can be opened to everyone later, without asking the owners again. The check sits in the services that do these things, so that pages, API and confirmed proposals cannot go around it. Photos that are added to a public collection need no review of their own, because a person checks each one already.

The owner is told who reviews and what they will see, and sends it. From then until the decision, the reviewers may see the dataset with the versions in question, in the browser only. An administrator cannot review, because they choose who is in a group and must not let themselves in. Each opening is in the access log. `reached_by` and `only_for_its_owner` count an open review like a share with the group, so that the log names who was added, and an assistant changes nothing that reviewers read. The reviewer approves, or refuses with a reason. Approving does at once what the owner wished.

Reviewers also get versions that are withdrawn, because the owner can make those available again without asking. Closing a dataset, postponing its day or moving it needs no new review, unless it then reaches everyone for the first time. If the owner chooses something else about who sees the dataset while it waits, the review ends.

**Tests**

- none of this happens without an approval, on every way: page, API, command line, proposal of an assistant, editor, a day that comes
- an approval counts for exactly what was seen: if a version, a detail or the level has changed since, it is refused and the reviewer is told
- nobody reviews a dataset that they own or edit, and an administrator in the group sees nothing through it
- a reviewer loses the right to see with the decision, when the owner takes the request back, and when they leave the group
- a photo collection shows a reviewer only its checked photos
- someone who joins or leaves the group while a review is open is in the owner's access log, like other changes of groups
- if the group is deleted or empty, nothing is published and administrators get a warning
- turning the setting on changes nothing that is public or has a day already; a project cannot be opened to everyone while it holds an agreement from before that nobody has reviewed, and says so; the owner of such a dataset can send it for review as it stands
- a new version of a dataset whose owner agreed to “everyone” is reviewed also while its project is open only to members
- two reviewers who decide at once make one decision

**Done when** an owner publishes a dataset only after someone else has looked at it, and without the setting everything works as before.

### #316 Register DOIs with DataCite

**Files:** migration, `app/src/settings/doi.rs`, `app/src/services/datacite.rs`, `app/src/services/dois.rs`, job `SendDoi`, a kind of warning, `app/tests/datacite.rs`

No page yet. `dois::reserve(version)` stores a row with a DOI of the prefix and ten random letters and digits, and the job sends it. Because the DOI is stored before it is sent, a repeat after a lost answer cannot make a second one. The job sends the whole record, built from the row and the dataset, but only while everyone may find the dataset. After that it sends nothing but the new state:

| DataCite | From |
| --- | --- |
| `url` | `/doi/{suffix}` below the address of the app |
| `creators` | `authors`, one per line |
| `titles`, `descriptions`, `subjects`, `rightsList` | title, description, keywords, licence |
| `publisher` | the setting `institute_name` |
| `publicationYear`, `version`, `sizes` | the version's release, number and size |
| `types` | `Dataset` |
| `dates` | the time covered, as `Collected` |
| `relatedIdentifiers` | `IsNewVersionOf` and `IsPreviousVersionOf` between versions with a DOI |

The outline is not sent, and the page of #317 says what is. DataCite knows [three states](https://support.datacite.org/docs/doi-states). A DOI that was ever findable cannot be deleted, only hidden.

The app talks to `api.datacite.org` or `api.test.datacite.org` alone, with the guarded client of the Zenodo import. `dois:sync` sends the address and the state of every DOI again, for example after the address of the app has changed, and the whole record where everyone may still find the dataset.

**Before writing the job,** read how DataCite answers a second `POST` for a DOI that exists and a `PUT` for one that does not. Its pages do not say it clearly, and the job relies on it.

**Tests,** with the framework's fake HTTP client

- a lost answer, a timeout and a worker that stops halfway lead to one DOI
- a server error is tried again with growing pauses; a refusal ends as `failed`, with DataCite's reason for administrators and a warning
- the password appears in no log, error, page or answer
- the settings refuse a prefix that is not `10.` and digits, and an account without a password
- a DOI of the test system is never shown as a real one, and moving to `live` leaves it behind
- authors with accents, commas or a single name arrive as written

**Done when** a command registers a version against simulated answers. Once the institute has a test account, someone tries it there and notes the result here.

### #317 DOI of a version

**Files:** `app/src/services/dois.rs`, handlers `dois` and `dataset_page`, `app/src/services/deletions.rs`, `app/resources/js/pages/dois/gone.tsx`, a component `Doi.tsx`, `app/resources/js/lib/cite.ts`, `app/tests/dois.rs`

The owner asks for a DOI on the page of a version. The page says that it is for good, and what DataCite publishes. It needs a released version that is not withdrawn, in a dataset that everyone may find or open at that moment, with at least one author and no DOI of its own from elsewhere, and the setting `institute_name`, which becomes the publisher. Collections of photos get none, because they can lose photos.

`/doi/{suffix}` leads to the page of the version if the visitor may find it. If not, it shows a page with what was public when the DOI was made: title, authors, year, publisher, version, the DOI, and that the data is no longer available. It answers 410 and looks the same whether the dataset is hidden or deleted.

A dataset stops being findable in many ways: its level, its project, a new owner, withdrawing, deleting. Instead of a line in each of them, a command looks each minute at every DOI. It should be findable while a guest may find the dataset and the version is not withdrawn, and hidden otherwise. What differs is sent. Only deleting writes to the row itself, because the dataset is gone afterwards.

**Tests**

- each missing condition is refused with a sentence that says what to do
- the citation, the version page and new machine-readable data on it (schema.org) name the DOI
- changed details are sent again, but nothing except the state is sent while a guest cannot find the dataset; withdrawing, hiding and deleting hide the DOI at DataCite, and undoing brings it back
- the page for data that is gone shows nothing that was written after the dataset was hidden
- an unknown suffix, one that DataCite has not confirmed yet and one of the test system give the usual 404 to everyone but the owner
- deleting a dataset and its DOI's last state happen in one transaction, and the row survives the owner's account

**Done when** a version is cited by its DOI, and the DOI still leads somewhere after the dataset is gone.

### #318 Usage statistics

**Files:** migration, `app/src/services/usage.rs`, command `usage:count`, handler `usage`, `app/resources/js/pages/datasets/usage.tsx`, `app/resources/js/pages/admin/usage.tsx`, `app/tests/usage.rs`

A command counts the lines of the access log for the day before, every night. An opening is one person, script or guest in one hour, as the log has it. A download is one person and version on one day, however many pieces it had. The log does not tell guests apart, so for them each line that starts at the first byte is one, as on the page of the log. The owner's own are left out, and so are administrators who opened the dataset for an hour. This follows the idea of the [COUNTER code for research data](https://coprd.countermetrics.org/en/1.0.1/10-processing.html), but the pages do not claim to follow it.

The app marks a request as a robot's if its `User-Agent` names a search engine from a maintained list. The log keeps the mark, not the name. Ordinary programs such as `curl` count.

Everyone who opens a public dataset sees its totals. The owner sees each month, split into browser, scripts and assistants, as bars and as a table. Administrators see totals of the whole system, and no dataset.

**Tests**

- counting a day twice, or again after a missed night, gives the same numbers
- a download in 50 pieces counts once, also for a guest, and two guests count twice; robots and the owner count nothing
- a dataset that is not public shows its numbers only to its owner
- the numbers never say who: the page and its data hold no name
- ten million lines are counted without holding them in memory

**Done when** an owner sees how often a dataset was opened and downloaded in each month.

### #319 Convert NetCDF

**Files:** `services/convert/src/{formats,raster,job}.rs`, a new `services/convert/src/netcdf.rs`, `services/convert/tests/netcdf.rs`

Tried on 28 December 2026 with `sea-surface-temperature.nc` in the converter's image (Ubuntu 26.04, GDAL 3.12.2): the driver is there. Three things are not as in a GeoTIFF:

- GDAL finds **no coordinate system** in that file. Its axes are in `degrees_north` and `degrees_east`, so the converter then takes EPSG:4326.
- The numbers are stored as **whole numbers with a factor** (here 0.01). Each map copy holds the real values, as Float32, or Float64 if the source does.
- **Longitudes run from 0 to 360.** With the coordinate system set, GDAL puts both halves in the right place.

The converter writes one Cloud-Optimized GeoTIFF for each variable and time step, `work/raster-{v}-{t}.tif`, the same way as for a GeoTIFF. A depth or height counts as a variable of its own, such as “Temperature at 10 m”. At most 1000 maps are made from one file.

```json
"series": {
  "variables": [{ "name": "sst", "title": "Daily sea surface temperature", "unit": "Celsius",
                  "level": null, "min": -1.8, "max": 29.4, "times": ["2020-01-01T12:00:00"] }],
  "left_out": ["lat_bnds"]
}
```

The other fields of `meta` are those of a raster and describe the first map. `min` and `max` are percentiles over all steps, so that colours do not jump. `times` are texts, because some climate models use years of 360 days.

**Tests**

- values at several places, on both sides of longitude 180, equal those that GDAL reads from the source with the factor applied
- a file with several steps, made in the test, gives one map for each, with the right time; so do “hours since” and calendars without leap days or with 360 days
- fill values and values outside `valid_range` are empty on the map
- more than 1000 maps fail with a reason that says the number and how to split the file
- a rotated or curved grid, and a file without a map in it, fail with a readable reason; variables without a place are left out and named
- only the netCDF driver opens the file, a renamed file fails as damaged, and an address inside the file reaches no other file and no network
- the space that is set aside covers all maps of a file with 1000 steps

**Done when** `sea-surface-temperature.nc` becomes four maps with the right values.

### #320 Store and draw time steps

**Files:** `app/src/services/{uploads,tiles,map,facts,openness}.rs`, `app/src/jobs/convert_version.rs`, `app/src/models/meta.rs`, handlers `tiles`, `values` and `api/questions`, `app/src/mcp/questions.rs`, `app/tests/netcdf.rs`

The app takes `.nc`, stored as `source.nc`. The kind stays `raster`. `?variable=&step=` name the map, and both are 0 if left out, so that everything that knows only rasters shows the first map. A map that does not exist answers 404. The values in the API and the MCP tool that reads them take the same two, and every answer names its variable, time and unit. The cache of opened files is keyed by the version and the map. The list of what opens to others names the variables.

**Tests**

- the API and the MCP tool never give a value without saying of which variable and time
- each step draws its own values, and no two maps share an `ETag`
- the version is `ready` only when all maps are stored; an attempt that stops halfway leaves nothing behind
- `derived_bytes` and the storage limit count all maps
- a version from before this change works as it did
- 100 steps, one after the other, keep the memory of the app within the limit of its cache

**Done when** a NetCDF file can be uploaded, and its first map is shown.

### #321 Time slider

**Files:** a component `TimeSlider.tsx`, `DatasetMap.tsx`, `app/resources/js/lib/dataset-map.ts`, `app/src/models/style.rs`, `app/src/services/styles.rs`, `style.tsx`

The map gets a list of variables, a slider with the time of the step, and buttons for one step back, one step on and play. The step is in the address of the page, so that a link shows the same map. A tap shows the value with its unit at that time. Each variable has a style of its own: `{"type":"series","variables":[{"variable":"sst","style":{…}}]}`.

**Tests**

- the slider works by touch, mouse and keyboard, and says the time to a screen reader
- the old map stays until the new one is drawn, and a fast move ends at the last step asked for
- playing stops when the page is hidden, and waits for a slow map
- a style for one variable leaves the others alone; a style with an unknown variable is refused
- a file with one step has no slider, and one with one variable no list

**Done when** someone on a phone plays a year of monthly maps.

### #322 STAC

**Files:** `app/src/routes/stac.rs`, handler `api/stac`, `app/src/services/stac.rs`, `app/tests/stac.rs`

[STAC](https://stacspec.org) is a common way to list maps and images by place and time. Below `/api/stac` are the landing page, `conformance`, `collections`, `collections/datasets`, its `items`, and `search` with `bbox` or `intersects`, `datetime`, `ids`, `collections`, `limit` and paging, by `GET` and `POST`. All datasets are in the one collection `datasets`. An item is a dataset with its newest released version. It names the outline, time, licence, keywords, DOI, the page, and the original as an asset with its size and checksum. The search uses `catalog::matching`.

An item needs a time. A dataset without one gives the day of its release, and `docs/api.md` says so.

Photo collections, withdrawn versions and datasets that a person can only find are left out.

**Tests**

- each person of the matrix gets only their datasets, in items, in the search and in `numberMatched`; one that they may only find is in none of them
- the answers follow the STAC 1.1 schemas, which the test keeps as files; [stac-api-validator](https://pypi.org/project/stac-api-validator/) is run by hand, with its result in the pull request
- paging gives each dataset once while others are added
- a box across longitude 180 and an open time span work; a wrong one answers 400
- an assistant's token gets only what its owner allows

**Done when** `pystac-client` finds and downloads a private dataset with a token, and QGIS lists the public ones.

### #323 Maps in QGIS

**Files:** `app/src/routes/maps.rs`, handler `api/maps`, `app/src/http/middleware/`, `app/tests/wmts.rs`

`/api/datasets/{dataset}/wmts` answers with the description of a WMTS 1.0.0 service. It has one layer for the newest released version of a raster, drawn with its saved style. The tiles come from the same code as on the dataset page. For a vector file, QGIS takes the tiles as they are, under `/api/versions/{version}/vector/{z}/{x}/{y}`.

One map asks for hundreds of tiles, more than the limit of the API allows. So tiles have limits of their own: `token_tiles` for a token, and `guest_tiles` for guests, together with those of the pages.

After #320, each variable is a layer and the time is a WMTS dimension. Whichever of the two is merged second adds that.

**Tests**

- GDAL's WMTS driver opens the address, with a token and as a guest, and reads the colours that the page shows
- a title with `<`, `&` and quotes gives valid XML
- a token that ended, a withdrawn version and a hidden dataset answer as the rest of the API does
- a person's tiles are in the access log, once an hour
- a changed style shows after the next reading of the description

**Done when** a private raster is shown in QGIS with a token.

### #324 Shapes that can be searched by area

**Files:** `services/convert/src/vector.rs`, a new `services/convert/src/features.rs`, `app/src/jobs/convert_version.rs`, a new `crates/features/`

QGIS asks for the shapes in the part of the map that it shows. The [attribute tables](release-1.md#47-attribute-tables) are in the order of the source and in its coordinate system, so each question would read the whole file. The converter therefore also writes `features-{i}.fgb` for each layer: FlatGeobuf, in longitude and latitude, one shape for each row with its number and columns, and with FlatGeobuf's index by area. The copy that it makes for the map today does not fit, because it splits shapes and has no index.

`crates/features` finds the shapes of a box, or the next ones after a position, by reading only the ranges it needs. Like `crates/tables`, it runs in a process of its own with limited memory, and knows nothing about users.

**Start with a measurement** on the 1 GB vector file: time and memory of writing the index, size, and time for a box with 1000 shapes. The goal is under one second, with memory that does not grow with the file. If GDAL's writer needs too much memory, keep the shapes in the attribute table and add an index file instead, and change this plan.

**Tests**

- for each vector file in `tests/data/`, the shapes of several boxes equal those that `ogr2ogr -spat` finds, also in EPSG:3035
- a row with several parts stays one feature; rows without a shape are left out of a box, and counted
- a damaged file ends with an error, not with a crash or endless memory
- the space set aside for vectors is measured again and corrected

**Done when** the measurement is in `docs/large-file-results.md`. Versions converted earlier have no such file, and later features must accept that.

### #325 OGC API Features

**Files:** `app/src/routes/features.rs`, handler `api/features`, `app/tests/features.rs`

`/api/datasets/{dataset}/features` is the landing page of a small service with the layers of one dataset as collections, by the [standard](https://docs.ogc.org/is/17-069r4/17-069r4.html), parts Core and GeoJSON. It has `conformance`, `collections`, `collections/{layer}`, `…/items` with `bbox`, `limit` and paging, and `…/items/{row}`. An answer holds at most 1000 shapes. The coordinates are longitude and latitude. Filters by column stay with the API's [questions](../api.md#questions-about-the-data).

A page counts as a request of the API and not as a question. Thirty questions a minute would stop QGIS after 30,000 shapes. At most 4 pages are read at once, 3 of them for guests.

**Tests**

- GDAL's OAPIF driver reads each test file completely, page by page, with the same shapes and values as `ogrinfo` reads from the source
- the answers follow the schemas of the standard
- a version released between two pages does not mix with the old one: the next page answers 409 and says to start again
- a version without the file of #324 answers 404 with a reason, after the access check
- limits of time, memory and number hold as for the questions; guests cannot take all places

**Done when** a private vector file is shown in QGIS with its attributes, with a token.

### #326 Addresses on the dataset page

**Files:** a component `OtherPrograms.tsx`, handler `dataset_page`, `docs/guide.md`, `docs/api.md`

A folded part “Use in QGIS and other programs” shows the address that fits the kind of file, a button to copy it, and the steps in QGIS in a few lines. For data that is not public, it leads to the page for access tokens and says where the token goes. The guide has the same with more words, and examples for Python and R.

**Done when** someone who has never done it opens a private dataset in QGIS by following the page.

## Not in this release

- Signed documents, payments or contracts for access
- One DOI for all versions of a dataset, ORCID accounts, DOIs from others than DataCite
- WMS, WCS, WFS, OGC API Tiles, and changing data from QGIS
- Zarr, GRIB, HDF5, curved grids, and a chart of one place over time
- Maps with several layers, stories, dashboards and maps in other websites, which are [release 3](https://github.com/antosubash/geotrove/issues/59)

## Open for the maintainer

None of these holds up the start.

- **DOIs:** the library has to confirm that it can give the institute a DataCite account, first for the test system. Until then DOIs stay off.
- **Review:** who would be in the group, and whether the institute wants it at all.
- **Server:** #56 needs one before real private data moves in.
