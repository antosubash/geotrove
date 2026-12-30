# Release 3 plan

**Goal:** A project presents its results from the platform. People put several datasets on one map, tell a story around it, build a dashboard from the rows of a dataset, and show all of these on their own websites. AI inside the app drafts descriptions and turns plain questions into searches.

**Architecture:** Everything stays in the one Laravel app. A map, a story and a dashboard are three kinds of one new record, the **presentation**. It names datasets and never opens one: each reader gets only the layers and numbers that they could open without it. The rows are counted by the [questions](ai-access.md#step-6-questions-about-the-data) that exist, and the maps are drawn from the tiles that exist. Only the AI features talk to a new service, and only once the institute has chosen one.

**Spec:** [docs/design.md](../design.md). The rules in [AGENTS.md](../../AGENTS.md) hold, and so do the rights, tables and shared names of the plans for [release 1](release-1.md) and [release 2](release-2.md), which this plan extends.

Nothing here waits for what is still open in release 1: chat apps ([#54](https://github.com/antosubash/geotrove/issues/54)) and the restore on a real server ([#56](https://github.com/antosubash/geotrove/issues/56)).

## What can start when

Each line runs in order. The lines run side by side.

| Line | Issues in order | First one waits for |
| --- | --- | --- |
| **Map** | [#362](https://github.com/antosubash/geotrove/issues/362) several datasets on one map, [#371](https://github.com/antosubash/geotrove/issues/371) maps on other websites, [#372](https://github.com/antosubash/geotrove/issues/372) presentations on other websites (also waits for [#366](https://github.com/antosubash/geotrove/issues/366) and [#369](https://github.com/antosubash/geotrove/issues/369)) | nothing |
| **Access** | [#363](https://github.com/antosubash/geotrove/issues/363) presentations and who sees them, [#364](https://github.com/antosubash/geotrove/issues/364) maps with several layers (also waits for [#362](https://github.com/antosubash/geotrove/issues/362)), [#365](https://github.com/antosubash/geotrove/issues/365) review | nothing |
| **Stories** | [#366](https://github.com/antosubash/geotrove/issues/366) stories (also waits for [#368](https://github.com/antosubash/geotrove/issues/368)), [#367](https://github.com/antosubash/geotrove/issues/367) photos in a story | [#364](https://github.com/antosubash/geotrove/issues/364) |
| **Numbers** | [#368](https://github.com/antosubash/geotrove/issues/368) numbers and charts, [#369](https://github.com/antosubash/geotrove/issues/369) dashboards (also waits for [#364](https://github.com/antosubash/geotrove/issues/364)), [#370](https://github.com/antosubash/geotrove/issues/370) a choice for readers | [#363](https://github.com/antosubash/geotrove/issues/363) |
| **Project** | [#373](https://github.com/antosubash/geotrove/issues/373) the page of a project | [#364](https://github.com/antosubash/geotrove/issues/364) |
| **Programs** | [#374](https://github.com/antosubash/geotrove/issues/374) API and command line, [#375](https://github.com/antosubash/geotrove/issues/375) tools for assistants | [#365](https://github.com/antosubash/geotrove/issues/365) |
| **AI** | [#376](https://github.com/antosubash/geotrove/issues/376) drafts of details, [#377](https://github.com/antosubash/geotrove/issues/377) search with a question | nothing |

| Issue | Size | Suggested model |
| --- | --- | --- |
| [#362](https://github.com/antosubash/geotrove/issues/362) Several datasets on one map | medium | Sonnet |
| [#363](https://github.com/antosubash/geotrove/issues/363) Presentations and who sees them | large | Opus |
| [#364](https://github.com/antosubash/geotrove/issues/364) Maps with several layers | large | Sonnet |
| [#365](https://github.com/antosubash/geotrove/issues/365) Review of presentations | medium | Opus |
| [#366](https://github.com/antosubash/geotrove/issues/366) Stories | large | Sonnet |
| [#367](https://github.com/antosubash/geotrove/issues/367) Photos in a story | small | Sonnet |
| [#368](https://github.com/antosubash/geotrove/issues/368) Numbers and charts | large | Sonnet |
| [#369](https://github.com/antosubash/geotrove/issues/369) Dashboards | large | Sonnet |
| [#370](https://github.com/antosubash/geotrove/issues/370) A choice for readers | medium | Sonnet |
| [#371](https://github.com/antosubash/geotrove/issues/371) Maps on other websites | medium | Sonnet |
| [#372](https://github.com/antosubash/geotrove/issues/372) Presentations on other websites | small | Sonnet |
| [#373](https://github.com/antosubash/geotrove/issues/373) The page of a project | medium | Sonnet |
| [#374](https://github.com/antosubash/geotrove/issues/374) API and command line | medium | Sonnet |
| [#375](https://github.com/antosubash/geotrove/issues/375) Tools for assistants | medium | Opus |
| [#376](https://github.com/antosubash/geotrove/issues/376) Drafts of details | large | Opus |
| [#377](https://github.com/antosubash/geotrove/issues/377) Search with a question | medium | Sonnet |

### Keeping the queue short

- **One open pull request for each line, and at most four that change code** over all lines, as in release 2.
- **Three parts can start now:** [#362](https://github.com/antosubash/geotrove/issues/362), [#363](https://github.com/antosubash/geotrove/issues/363) and [#376](https://github.com/antosubash/geotrove/issues/376). They share no file except the lists below. [#371](https://github.com/antosubash/geotrove/issues/371) follows as soon as [#362](https://github.com/antosubash/geotrove/issues/362) is merged, and [#368](https://github.com/antosubash/geotrove/issues/368) as soon as [#363](https://github.com/antosubash/geotrove/issues/363) is.
- **After [#364](https://github.com/antosubash/geotrove/issues/364), more parts are free than the queue holds.** Take them in this order: [#366](https://github.com/antosubash/geotrove/issues/366), [#369](https://github.com/antosubash/geotrove/issues/369), [#365](https://github.com/antosubash/geotrove/issues/365), [#373](https://github.com/antosubash/geotrove/issues/373), [#374](https://github.com/antosubash/geotrove/issues/374). [#366](https://github.com/antosubash/geotrove/issues/366) and [#369](https://github.com/antosubash/geotrove/issues/369) both show a chart, with the component of [#368](https://github.com/antosubash/geotrove/issues/368), and texts, with the one of [#364](https://github.com/antosubash/geotrove/issues/364). A map, a story and a dashboard each have an editor and a reader component of their own, so [#366](https://github.com/antosubash/geotrove/issues/366) and [#369](https://github.com/antosubash/geotrove/issues/369) share only the lists of kinds and the parts of an editor that all kinds have: `useDraft`, `DraftParts` and `DraftMap`.
- **Only [#363](https://github.com/antosubash/geotrove/issues/363) and [#365](https://github.com/antosubash/geotrove/issues/365) change who may see what.** They are never open at the same time. The others call the conditions that exist.
- **[#362](https://github.com/antosubash/geotrove/issues/362) comes before everything that draws,** because [#364](https://github.com/antosubash/geotrove/issues/364) and [#371](https://github.com/antosubash/geotrove/issues/371) would otherwise change the same file in two ways.
- **Files of their own.** Each part has its own handler, service, component, route file, test file and file in `app/tests/access-matrix/`. `app/lang/de.json` is sorted, so put a text where it belongs. In the status list of `AGENTS.md`, put a line next to the one it extends.

## Decisions

Made while planning, on 29 December 2026. The maintainer can change any of them until its task is built.

1. **Maps, stories and dashboards are one record.** They share access, drafts, publishing, review, embedding and the API, so each rule is written and tested once.
2. **A presentation never opens a dataset.** What a reader may not open is left out without a word, because even a gap would say that something is there. Before publishing, its author sees which layers which readers will miss.
3. **It is published in a project, and seen by whoever sees that project.** There is no second set of levels. A single author makes a project for it, which takes one field.
4. **Everyone edits a draft of their own.** What readers see changes only when the author publishes again. There is one author, and no editing together.
5. **It keeps the version of each dataset that its author chose.** A text about numbers would become wrong if the numbers changed under it. The editor says when there is a newer version, and one tap takes it.
6. **A story has one map.** Its sections move that map and switch its layers. Pictures come only from photo collections, where faces and number plates are covered and a person has checked them. There is no other way to upload a picture.
7. **Charts are counted from the rows of vector files and tables,** with the questions of the API. There is no query language and no chart of a raster.
8. **Only what everyone may see works on other websites,** on any website, and without cookies. Someone who is signed in sees there what a guest sees.
9. **An assistant prepares, a person publishes.** An assistant writes only drafts, which no reader sees. So it needs no proposals here.
10. **AI inside the app is off until the server's administrator names a provider.** A provider outside the institute learns only about datasets that an outside assistant could read, and never gets rows or values.

## Presentations

### Who may do what

| Right | Lets a person | Who |
| --- | --- | --- |
| **see** | read what is published, with the datasets that they may open | its author; the owner of its project; the members of its project unless it is private; staff if the project is internal or public; everyone else, with or without an account, only if the project is public and `for_everyone` is set |
| **write** | read and change the draft, publish it, take it back, delete it | its author. To publish, they must also own the project or contribute to it at that moment |
| **take down** | end its publishing | the owner of the project, besides its author |

- The rules are conditions in a new `app/src/policies/presentation.rs`, built from those of `Project`. As for datasets, no other file decides, and lists use the same conditions as pages.
- Someone without the right gets the 404 of a page that does not exist. The owner of a project never sees a draft of someone else.
- **`for_everyone`** says that nobody needs to approve what is published before everyone sees it. Each publishing decides it anew: without the setting `reviewers` it is set, and with the setting only an approval sets it ([#365](https://github.com/antosubash/geotrove/issues/365)). A person with an account who has nothing to do with the project counts as everyone else, not as a member.
- **A private project** is closed to its members, as it is for datasets. Only its owner and the author see what is published there.
- **An assistant** sees what guests see. It also reads and changes the draft of its user if the author has turned on “AI assistants may read this”, or if the last change came from the same token. It gets no draft that holds a dataset, a chart or a photo which it may not read; that answers like a draft that does not exist.
- **Administrators** see nothing more than others.

`app/tests/access-presentations.json` lists by hand which right each person has in each situation: draft without a project, draft of something published, published in a project of each level, published but not `for_everyone`, published in a project that has become private, taken down, author who has left the project. `access_matrix.rs` reads it like the other files.

### What a reader gets

One function, `presentations::shown_to(visitor, presentation)`, makes the answer for every way in: page, embed, API and MCP. For each version in the content, it asks `DatasetVersion::visible_to` and leaves out:

- a layer, chart or number whose version the reader may not open, that is not ready, or that is withdrawn, also when the reader could still open it as its owner
- a photo that they may not see
- each mention of what was left out, such as its place in a section, its style, its title and its id

The number of what was left out is never in the answer. The tiles, rows and photos then check access again, each on its own request.

When a dataset is deleted, its layers, charts and photos are removed from all drafts and published contents in the same transaction, because a style can hold values of its columns. The same goes for a single photo that is deleted. This raises `revision`, so an open editor cannot write them back.

### Tables

Each task adds its own migration.

| Table | Columns | Task |
| --- | --- | --- |
| `presentations` | `id uuid, author_id, project_id nullable, kind enum[map,story,dashboard], draft jsonb, revision int, drafted_through nullable, open_to_assistants bool, published jsonb nullable, published_at nullable, for_everyone bool, timestamps`, and from [#365](https://github.com/antosubash/geotrove/issues/365) on `reviewed_at nullable` and `reviewed_parts jsonb nullable`. `project_id` is set exactly while it is published. `revision` grows with each change of the draft. `drafted_through` is the token of the last change, if an assistant made it | [#363](https://github.com/antosubash/geotrove/issues/363) |
| `presentation_versions` | `presentation_id, version_id, in_draft bool, in_published bool`, unique on the first two. Written together with the contents. For finding presentations that use a dataset, never for access | [#363](https://github.com/antosubash/geotrove/issues/363) |
| `presentation_photos` | the same with `image_id` | [#367](https://github.com/antosubash/geotrove/issues/367) |
| `chart_answers` | `id, version_id, question_hash, answer text, used_at`, unique on version and hash, deleted with the version | [#368](https://github.com/antosubash/geotrove/issues/368) |
| `reviews` | `dataset_id` becomes nullable, and `presentation_id nullable` is new. Exactly one of them is set | [#365](https://github.com/antosubash/geotrove/issues/365) |
| `projects` | `about text nullable`, `leading_presentation_id nullable` | [#373](https://github.com/antosubash/geotrove/issues/373) |

### Contents

`draft` and `published` hold the same type, which `app/src/models/presentation.rs` defines. A content that does not fit it is refused, with the place of the fault.

```json
{
  "title": "Rain and harvests", "summary": "Where two dry years hurt most.",
  "layers": [{ "id": "k3v9…", "version_id": "…", "title": null, "style": null, "opacity": 1, "shown": true,
               "variable": 0, "step": 0, "off": [] }],
  "view": [9.5, 46.4, 17.2, 49.0],
  "sections": [{ "id": "x7qd…", "text": "…", "view": null, "shown": ["k3v9…"], "steps": { "k3v9…": 3 }, "chart": null, "photo": null }],
  "tiles": [{ "id": "p2mw…", "type": "bars", "title": "Harvest", "width": "half", "chart": { "id": "c5tn…", "version_id": "…", "question": {} } }]
}
```

- **Ids:** each layer, section, tile, chart, photo and the choice of a dashboard has an id. Whoever sends a content may use any names that are unique in it, so that a new section can name a new layer. The server replaces each id that the stored draft does not have with a random one, changes what refers to it in the same step, and answers with the stored content and its `revision`. An address such as `…/charts/{part}` names a chart by it. A place in a list or an id like “b” would tell a reader that something before it was left out. An id that is not in what this reader gets answers 404.
- `layers` go from bottom to top. `style` is a `Style` as the [style editor](release-1.md#45-style-editor) saves it, checked against the file by the same code. Without one, the layer looks as its owner saved it. Laravel trims the texts of a form, but names of columns and values match only with their spaces. So the draft is read from the body as it came, as the API's questions are. `off` names the layers of a vector file that are switched off.
- `view` is a box, so that a phone and a wide screen show the same place.
- `sections` belong to a story, `tiles` to a dashboard. A map has neither.
- `question` is the body of the API's [summary](../api.md#questions-about-the-data).
- **Limits:** 10 layers, 50 sections, 12 tiles, 10,000 characters for a text and 1 MB in all.
- **Text** is Markdown with headings, bold, italics, lists and links to `http`, `https` and `mailto`. It is drawn by [react-markdown](https://github.com/remarkjs/react-markdown) (MIT) without HTML and without pictures, because a picture from elsewhere would tell its server who reads.

### Routes

Everyone without the right gets the usual 404.

| Route | Who | Task |
| --- | --- | --- |
| `GET /presentations`, `POST /presentations` | signed in and verified; lists their own | [#363](https://github.com/antosubash/geotrove/issues/363) |
| `GET /presentations/{presentation}` | see. While nothing is published, it leads the author to the draft | [#363](https://github.com/antosubash/geotrove/issues/363) |
| `GET /presentations/{presentation}/edit` | write | [#363](https://github.com/antosubash/geotrove/issues/363) |
| `PUT /presentations/{presentation}/draft` with `revision` and `content` | write; 409 if the draft has changed since | [#363](https://github.com/antosubash/geotrove/issues/363) |
| `PUT /presentations/{presentation}/assistants` with `open` | write, browser only | [#363](https://github.com/antosubash/geotrove/issues/363) |
| `GET /presentations/{presentation}/publish`, `POST` with `project`, `revision` and `confirmed`, and from [#365](https://github.com/antosubash/geotrove/issues/365) on `review` and `review_note` | write | [#363](https://github.com/antosubash/geotrove/issues/363) |
| `DELETE /presentations/{presentation}/publish` | write, take down | [#363](https://github.com/antosubash/geotrove/issues/363) |
| `DELETE /presentations/{presentation}` | write | [#363](https://github.com/antosubash/geotrove/issues/363) |
| `GET /presentations/{presentation}/charts/{part}` | see | [#368](https://github.com/antosubash/geotrove/issues/368) |
| `GET /reviews/{review}`, `GET /reviews/{review}/charts/{part}` | the reviewers, while it waits, with what a guest gets | [#365](https://github.com/antosubash/geotrove/issues/365) |
| `POST /versions/{version}/summary` | see the version | [#368](https://github.com/antosubash/geotrove/issues/368) |
| `GET /embed/datasets/{dataset}` | guests, whoever asks | [#371](https://github.com/antosubash/geotrove/issues/371) |
| `GET /embed/presentations/{presentation}`, `GET /embed/presentations/{presentation}/charts/{part}` | guests, whoever asks | [#372](https://github.com/antosubash/geotrove/issues/372) |
| `GET /api/presentations`, `GET /api/presentations/{presentation}` | see | [#374](https://github.com/antosubash/geotrove/issues/374) |
| `GET /api/presentations/{presentation}/draft`, with its `revision` | write, scope `read` | [#374](https://github.com/antosubash/geotrove/issues/374) |
| `POST /api/presentations`, `PUT …/draft` | write, scope `write` | [#374](https://github.com/antosubash/geotrove/issues/374) |
| `POST …/publish`, `DELETE …/publish`, `DELETE …` | write, scope `share` | [#374](https://github.com/antosubash/geotrove/issues/374) |
| `POST /datasets/{dataset}/details/draft` | edit the dataset, browser only | [#376](https://github.com/antosubash/geotrove/issues/376) |
| `POST /catalog/question` | signed in and verified, browser only | [#377](https://github.com/antosubash/geotrove/issues/377) |

### Settings

None is an environment variable, because each can change while the system runs.

| Setting | Holds | Without it | Task |
| --- | --- | --- | --- |
| `ai_provider` | `anthropic`, `openai`, `gemini`, or `compatible` for a server that speaks OpenAI's protocol, such as Ollama | no AI in the app | [#376](https://github.com/antosubash/geotrove/issues/376) |
| `ai_model` | the name of the model | the framework's default for that provider; without one, `compatible` stays off | [#376](https://github.com/antosubash/geotrove/issues/376) |
| `ai_key` | the key, stored encrypted | the first three stay off, and a `compatible` server gets none | [#376](https://github.com/antosubash/geotrove/issues/376) |
| `ai_address` | the address of a `compatible` server | that provider stays off | [#376](https://github.com/antosubash/geotrove/issues/376) |
| `ai_in_house` | whether that server belongs to the institute | no, so it counts as outside | [#376](https://github.com/antosubash/geotrove/issues/376) |
| `ai_requests_per_day` | how many requests one person may cause | 50 | [#376](https://github.com/antosubash/geotrove/issues/376) |

Administrators can change only `ai_requests_per_day` on their page. The others decide where data goes. A new `ai_provider` or `ai_address` removes `ai_key` and sets `ai_in_house` to no, and a new provider also removes `ai_model`, so that nothing meant for one server goes to the next.

## Review focus

1. **A presentation tells of a dataset that the reader may not open:** a title, a style with values, a number in a chart, an id in the page data, a gap in a list, an error. Tests: [#363](https://github.com/antosubash/geotrove/issues/363), [#368](https://github.com/antosubash/geotrove/issues/368), [#367](https://github.com/antosubash/geotrove/issues/367), [#372](https://github.com/antosubash/geotrove/issues/372), [#374](https://github.com/antosubash/geotrove/issues/374).
2. **Something reaches everyone without its review:** through a project or a dataset that opens later, a script, or a change after the approval. Tests: [#365](https://github.com/antosubash/geotrove/issues/365), [#374](https://github.com/antosubash/geotrove/issues/374).
3. **A website elsewhere gets more than a guest,** or can make someone who is signed in do something. Tests: [#371](https://github.com/antosubash/geotrove/issues/371), [#372](https://github.com/antosubash/geotrove/issues/372).
4. **Private data goes to an AI provider,** or a text in a file steers what the app does. Tests: [#376](https://github.com/antosubash/geotrove/issues/376), [#377](https://github.com/antosubash/geotrove/issues/377).
5. **A popular dashboard stops everyone's questions.** Tests: [#368](https://github.com/antosubash/geotrove/issues/368), [#370](https://github.com/antosubash/geotrove/issues/370).
6. **Two changes at once lose one of them,** in two browser windows or with an assistant. Tests: [#363](https://github.com/antosubash/geotrove/issues/363).

## Tasks

Each task writes the failing tests first, adds its routes to the access matrix, and updates `AGENTS.md`, `README.md`, the user guide and the design where they change. Each text on a page has its German text. Each new page works on a phone and goes into the pages that `tests/e2e/slice.spec.ts` checks.

### #362 Several datasets on one map

**Files:** `app/resources/js/lib/dataset-map.ts`, new files beside it, `app/resources/js/components/DatasetMap.tsx`

`dataset-map.ts` keeps one version for each map: one source called `data`, one style, one queue for the changes of a raster. It becomes a list of layers, each with a source, a style, an opacity, a queue and a place in the order. `createDatasetMap` stays as the case with one layer. The file has over 400 lines, so what belongs to one layer moves to a file of its own.

**Tests**

- a raster, a vector file and a NetCDF step are drawn in the given order, and changing one asks for no tile of the others
- when the tiles of one layer answer 404 or 410, only that layer goes; a 403 for two-step sign-in still ends the map
- a tap shows the value or the popup of the highest layer that has one there, with its title
- ten layers on a phone stay within the memory of the browser, and layers that are not shown ask for nothing
- all existing tests of the map pass unchanged

**Done when** the dataset page works as before on the new code, and a test page shows three datasets.

### #363 Presentations and who sees them

Two pull requests: the rule, the routes and their tests, then the pages.

**Files:** migration, `app/src/models/presentation.rs`, `app/src/policies/presentation.rs`, `app/src/services/presentations.rs`, `app/src/routes/presentations.rs`, handler `presentations`, `app/resources/js/pages/presentations/{index,publish}.tsx`, `app/src/services/{accounts,projects,deletions}.rs`, `app/tests/{presentations,presentation_access}.rs`, `app/tests/access-presentations.json`

[Presentations](#presentations) holds the rules. The page `publish` names the project and who then sees the presentation. It lists each layer that not all of them can open, with the title that the author gave it, because its dataset opens less far than the project. `Dataset::seen_by` says how far, with two exceptions. Its `Members` are those of the dataset's own project, so they count only if the presentation is published in the same one. And it knows nothing about versions, so one that is withdrawn or not released counts as open to nobody.

- **Deleting a project** takes its presentations down and keeps the drafts. The page says how many.
- **Closing an account** deletes the drafts. What is published goes to the owner of its project, with the published content as the draft, after `shown_to` has left out what that owner may not open, for readers too. `open_to_assistants` goes off and `drafted_through` is emptied, because the new author has allowed nothing. If the author owns the project too, the account cannot be closed anyway.
- **A disabled author's** presentations stay published, and the owner of the project can take them down.
- **Leaving a project** takes nothing down. The author can still take it down, but not publish again.
- Readers see the author's name, so `privacy.tsx` changes.

**Tests**

- every person of `access-presentations.json` gets exactly that right, on the page, in the lists and in the page data
- for each person and each situation of `access-levels.json`, the page data holds a layer exactly if that person may open the dataset, and nothing else about it
- access that ends, a version that is withdrawn and a dataset that is deleted count from the next request on, and nothing of a deleted dataset stays in any content
- a draft never reaches a reader, also not through the title in a list, a shared link or an error
- a change with an old `revision` answers 409 and loses nothing; two at the same moment keep one
- the page `publish` names a dataset that is open to the members of another project, and an unreleased version of a public one
- publishing checks the project again inside the transaction, while a member is removed or the project is deleted
- an id such as “a” or “b” in a new content never reaches a reader, and the sections still name the right layers
- a style and a question with a column whose name ends in a space are stored unchanged
- a content with an unknown field, a wrong style, too many layers or a new version that the author may not open is refused, and the last case reads like an id that does not exist. One that is in the stored draft already stays allowed, so that losing access to a dataset does not stop the author from saving

**Done when** the access tests pass for all three kinds, although only the page of a map is built next.

### #364 Maps with several layers

**Files:** `app/resources/js/pages/presentations/{edit,show}.tsx`, components `MapLayers.tsx`, `ChooseDataset.tsx`, `PresentationMap.tsx` and `Markdown.tsx`, `StyleRows.tsx` and what else the style page uses, `app/tests/presentation_pages.rs`

The editor shows the map and a list of layers. A person adds a dataset by searching the catalog or their own datasets, moves it up or down with buttons as well as by dragging, and changes its title, opacity, style and time step. “Use this view” keeps the place on the map. The draft is saved after each change, and the page says so. A newer version of a dataset is offered, and what its style names and the file no longer has is said, as on the style page.

A reader gets the map, a legend with a switch for each layer, the summary as Markdown, the author, and a list of the datasets with links and their licences.

A dataset page offers “Use in a map”, which starts a draft with it.

**Tests**

- the style of a layer changes nothing on the page of its dataset
- a dataset that its author may not open any more shows in the editor as a layer that is gone, and can be removed
- the order can be changed by keyboard and by touch
- losing the connection while saving loses nothing, and the page says that it is not saved
- HTML, a script, a picture and a `javascript:` link in a text do nothing
- a map whose layers are all hidden from the reader still opens, with its text

**Done when** someone makes a map with three datasets on a phone, publishes it, and a guest opens it.

### #365 Review of presentations

**Files:** migration, `app/src/services/reviews.rs`, `app/src/policies/{review,presentation}.rs`, handler `reviews`, `app/resources/js/pages/reviews/index.tsx`, `app/tests/presentation_reviews.rs`

[Review before publishing](release-2.md#315-review-before-publishing) covers datasets. A story can hold private facts in its text, so it needs the same. While the setting `reviewers` names a group, publishing in a public project sends the draft to that group, and readers keep what was published before. An approval publishes exactly what was seen and sets `for_everyone`.

In a project that is not public, publishing needs no review, and `for_everyone` is not set, also if an earlier state was approved. The author sends it with `review`; without that, publishing in a public project is refused and names the group, as it is for datasets. When the project stops being public, the review ends, because nobody has to look any more.

When a project becomes public while the setting is on, `for_everyone` goes off for each presentation in it without `reviewed_at`, also for one from before the setting. Everyone else sees these only once their author has sent them for review, which the page of the presentation tells the author. What everyone could already see when the setting was turned on stays open.

The reviewer sees the draft as a guest would. A layer, chart or photo that guests may not open is not in it, but members may see it, and its dataset can open later. So `reviewed_parts` keeps the ids of the parts that the reviewer saw, and whoever sees the presentation only because of `for_everyone` gets no others. It is `null` without a review, and then all parts count. An empty list means that the reviewer saw no part, and then none does. Nobody reviews their own presentation, and an administrator reviews none.

**Tests**

- neither the page nor a project that opens later goes around it, also not for what was published before the setting; [#374](https://github.com/antosubash/geotrove/issues/374) tests the API and the command line
- a dataset or a collection that opens after the approval adds nothing to what guests see of the presentation, and members see it. This is tried for a layer, a tile, the chart and the photo of a section, the choice of a dashboard, and a map of which the reviewer saw no layer. The later of this task and the one that adds the part writes its case
- publishing again without a review, in a project that has been narrowed since the approval, takes the approval away
- a change of the draft while it waits ends the review
- a reviewer sees the draft only while it waits, only in the browser, and only with the datasets that a guest sees
- two decisions at once make one; a group that is empty or deleted publishes nothing and warns administrators
- without the setting, everything works as before

**Done when** a story reaches everyone only after someone else has read it.

### #366 Stories

**Files:** `app/resources/js/pages/presentations/`, components `StoryEditor.tsx` and `Story.tsx`, `app/tests/stories.rs`

On a wide screen, the text scrolls beside the map. On a phone, the map stays at the top, as the [style page](../../app/resources/js/components/DatasetMap.tsx) does it already, and the text scrolls below. A section that comes into view moves the map, switches its layers and sets their time. Buttons lead to the next and the last section, for people who do not scroll. The browser's `IntersectionObserver` is enough for this, without a package.

In the editor, a section is written as text, and “Use this view” and the switches of the layers keep what the map shows. A section can also hold one chart, made with the editor of [#368](https://github.com/antosubash/geotrove/issues/368). Its dataset need not be on the story's map, because a table cannot be.

**Tests**

- scrolling fast ends at the section that is in view, and never at an earlier one
- with “reduce motion” the map jumps instead of flying
- a screen reader reads the sections in order, and the map does not take the focus
- the address names the section, so that a link opens the story there

**Done when** someone reads a story with five sections on a phone, and the map follows.

### #367 Photos in a story

**Files:** migration, `app/src/services/presentations.rs`, `StoryEditor.tsx`, `Story.tsx`, `app/tests/story_photos.rs`

A section shows a photo that its author chooses from a collection that they may open, with its licence and credit. It comes from the address that the page of the collection uses, in the size that fits. `Image::visible_to` decides for each reader.

**Tests**

- a photo that is withheld, reported, deleted or not checked again after a change is gone for readers from the next request on, with its credit
- in a public story, guests see only photos with a licence that lets others use them
- a photo without a description says so to a screen reader; the author can write one

**Done when** a public story shows a photo, and hides it as soon as its collection does.

### #368 Numbers and charts

**Files:** `crates/tables/`, migration, `app/src/services/{questions,charts}.rs`, `docs/api.md`, handler `charts`, components `Chart.tsx` and `ChartEditor.tsx`, `app/tests/charts.rs`

A chart is one summary: a number, bars for groups, or a line over a column of numbers or dates, or across several columns such as one for each year. Two questions are answered at once in the whole system, so a public page must not ask for each reader. A version never changes, so its answer never does either: `chart_answers` keeps it, and access is checked before the table is read. Readers can ask only for the charts of a published presentation, by the id of the part, and get 404 once the author has published without it. The author tries a chart with `POST /versions/{version}/summary`, which counts as a question.

**A line needs more than the summary can do today.** It gives at most 100 groups, those with the highest value first, which would draw the 100 highest days of a year as if they followed each other. So `crates/tables` learns to sort groups by their own value, and to group a date by day, month or year and a number by steps of equal size. The API and the MCP server gain the same. A line that would still have more points than an answer holds is refused, with the advice to take larger steps.

Neither Base UI nor the app's components have charts. [Recharts](https://recharts.github.io) (MIT, maintained) draws the lines; only pages with a line load it. Bars are plain elements of the page, so that a long name takes as many rows as it needs, also on a phone. Each chart also has a table with the same numbers, as the usage page has.

**Tests**

- the numbers equal those of `POST /api/versions/{version}/summary`, and those that GDAL's SQL gives
- a line over the days of a year has every day that the file has, in order, and leaves a gap where days are missing
- a reader who may not open the version gets the usual 404, also when the answer is kept
- a hundred readers at once cause one question, and at least one of the two places stays free for others
- if a question fails or takes too long, the page says so in the place of that chart, and it is not kept as an answer
- empty values, one group, 100 groups and very long names stay readable at 360 pixels, and more groups than are shown are named with their number
- answers that no presentation uses are deleted after the days in `leftovers_days`

**Done when** a chart on a published page is answered from the table for every reader but the first.

### #369 Dashboards

**Files:** components `DashboardEditor.tsx` and `Dashboard.tsx`, `app/tests/dashboards.rs`

A dashboard has up to 12 tiles: a number, bars, a line, a text or one map with its layers. They fill a half or the full width, in the order of the list, and stand below each other on a phone, except two numbers of half the width in a row. The editor changes that order as [#364](https://github.com/antosubash/geotrove/issues/364) does. There is no free placing, which would not work on a phone.

**Tests**

- a tile that the reader may not see leaves no gap, and the rest moves up
- each tile loads on its own, so that a slow one holds up no other
- the page prints with all its tiles

**Done when** someone makes a dashboard with a map, two numbers and a chart, and it works on a phone.

### #370 A choice for readers

**Files:** `app/src/models/presentation.rs`, `app/src/services/charts.rs`, `Dashboard.tsx`, `DashboardEditor.tsx`, `app/tests/dashboards.rs`

A dashboard can have one list of up to 20 values, such as countries, which its author picks from a column. For each dataset, they name the column that holds the same values. A choice then adds one filter to each chart and to the shapes on the map. The server takes only values of the published list, so the number of different questions stays small. The choice is in the address of the page.

The values come from a dataset, so they can be as private as it is. The list keeps the version that they were picked from, and only a reader who may open that version gets the list. A review and the deletion of that dataset treat the list as a part like any other.

The content gains `"choice": { "id": "…", "title": "Country", "values": ["Austria"], "version_id": "…", "columns": [{ "version_id": "…", "layer": 1, "column": "country" }] }`.

**Tests**

- a chart whose dataset has no such column stays as it is and says that the choice does not count for it
- a value that is not in the list answers 422 without asking a question
- a reader who may open only another dataset of the dashboard gets neither the list nor one of its values, also not by asking for it in the address
- the shapes on the map are the same that the filter of the API finds

**Done when** choosing a country changes the numbers, the charts and the map together.

### #371 Maps on other websites

**Files:** `app/src/routes/embed.rs`, handler `embed`, a view and `app/resources/js/embed.tsx`, `app/vite.config.ts`, a fold on the dataset page, `docs/guide.md`, `app/tests/embed.rs`, `tests/e2e/`

`/embed/datasets/{dataset}` is a page with only the map, its legend, the time slider, the title and a link to the dataset. Like `/public`, it is outside the pages: it has no session, sets no cookie and never looks at who asks. Its requests for tiles and values are sent without cookies (`credentials: 'omit'`), so that someone who is signed in at the same address gets what a guest gets.

Laravel forbids other websites to show a page in a frame (`X-Frame-Options: SAMEORIGIN`). For the answers under `/embed` alone, the header `Content-Security-Policy: frame-ancestors *` lifts that, because browsers then ignore the older header. All other pages stay as they are.

The dataset page of a public dataset has the lines to copy, with a height to choose. The language is that of the institute, or `?lang=`.

**Tests**

- a dataset that is not public answers the usual 404 to its signed-in owner too, and so does one that does not exist
- every other page still forbids frames, which a test checks over all routes
- no answer under `/embed` sets a cookie, and nothing on the page changes anything
- a page on another address shows the map in Chromium, also in a narrow frame, and one finger scrolls past it
- tiles count for the limit of guests, and in the access log as those of a guest

**Done when** a page on another address shows a public dataset with its style, and the guide says how.

### #372 Presentations on other websites

**Files:** handler `embed`, `app/resources/js/embed.tsx`, the page of a presentation, `app/tests/embed.rs`

The same for a map, a story and a dashboard that everyone may see, with the reader components that the pages use. A story inside a frame scrolls by itself, so it says so and has its buttons at the bottom.

**Tests**

- a presentation that is not `for_everyone`, or whose project is not public, answers 404 to everyone
- the layers are those that a guest may open, also for someone who may open more
- charts come from `/embed/…/charts/{part}`, without a cookie

**Done when** a story, a map and a dashboard each run inside a page on another address.

### #373 The page of a project

**Files:** migration, handlers `projects`, `welcome` and `dataset_page`, `app/resources/js/pages/projects/show.tsx`, `Welcome.tsx`, `app/tests/project_page.rs`

A project has only a name today. It gains a text about itself, in the Markdown of the stories, and its owner can choose one presentation that leads. The page shows the text, then that presentation, then the other ones, then the datasets. The author of one that waits for a review sees that here too; if [#365](https://github.com/antosubash/geotrove/issues/365) is not merged yet, it adds this. The settings and members move below a fold for the owner.

The start page shows the three newest presentations that everyone may see. A dataset page lists those that show it, if the reader may see them. A link to a public project or presentation shows its title and summary where it is shared.

The text of a project needs no review, as its name needs none, and as a public dataset's description can change without one. The page where it is written says who will read it.

**Tests**

- each list holds only what `Presentation::visible_to` allows, also in its count
- the leading presentation counts only while it is published in this project
- the leading presentation is not named to a reader who may not see it
- a link preview says nothing about a project that guests may not open

**Done when** a guest who opens a public project learns what it is about and opens its story with one tap.

### #374 API and command line

**Files:** `app/src/routes/api.rs`, handler `api/presentations`, `crates/cli/src/`, `docs/api.md`, `docs/cli.md`, `app/tests/api_presentations.rs`

The API has the routes [above](#routes) with the same content as the pages. The command line gets `geotrove presentations`, then `list`, `show`, `create <file>`, `edit <id> <file>`, `publish <id> --project <id>` and `unpublish <id>`. The file is the content as JSON. `show <id> --draft --json` writes the draft with its `revision`, and only such a file is taken by `edit`. What readers get leaves out parts, so writing that back would lose them. `publish` asks for the title to be typed again, as sharing asks for the address.

**Tests**

- the answer of `GET` leaves out what the token's person may not open, and for an assistant's token also what its owner keeps from assistants
- a token marked for AI cannot publish, take down or delete
- a file from an older `revision`, or without one, is refused and changes nothing
- while reviewers are named, publishing through the API or the command line opens nothing to everyone and says that it waits

**Done when** a script makes a map from three datasets and publishes it.

### #375 Tools for assistants

**Files:** `app/src/mcp/presentations.rs`, `app/tests/access-tools.json`, `app/tests/mcp_presentations.rs`

| Tool | Takes | Does |
| --- | --- | --- |
| `find_presentations` | `words`, `project_id`, `kind`, `page`, all optional | lists what everyone sees, and the drafts that it may read |
| `get_presentation` | `presentation_id`, `draft` | the content, with texts only in fields |
| `create_presentation` | `kind`, `content` | makes a draft and gives the link where the person publishes it |
| `edit_presentation` | `presentation_id`, `revision`, `content` | changes a draft that it may read |

There is no tool that publishes, shares or deletes. The answer says that only the person can publish. The page `publish` shows invisible characters as marks, whoever made the last change, as the page of a [proposal](ai-access.md#step-4-mcp-changes) does.

**Tests**

- a dataset that its owner keeps from assistants cannot be put into a draft, and the error is that of a missing one
- a draft that holds such a dataset answers like one that does not exist
- once a person has changed a draft, the assistant that made it needs the author's switch
- an assistant's change to the draft of something published changes nothing for readers

**Done when** an assistant prepares a story from public datasets, and its user publishes it with a click.

### #376 Drafts of details

**Files:** `app/src/settings/ai.rs`, `app/src/services/drafts.rs`, handler `drafts`, `app/resources/js/pages/datasets/edit.tsx`, `app/resources/js/pages/privacy.tsx`, `docs/install.md`, `app/tests/drafts.rs`

The [AI access plan](ai-access.md#order) has this as its step 7. The framework's `ai` feature asks the model and checks that the answer has the right form. Its own configuration comes from environment variables. This one can change while the system runs, so the settings are read for each request and passed as a provider made at that moment (“Runtime providers and user keys” in the framework's guide).

On the page where details are edited, a button “Draft with AI” is there once a provider is set. Beforehand it says what is sent and to whom. **Sent are** the title, description and keywords as they stand, the kind, the names of layers, columns and variables with their units and times, the coordinate system, the extent and the time covered. A layer has its name sent only from a GeoPackage, because in every other format that is the name of the file. Of a collection of photos, only the first three, the kind and the time covered are sent. **Never sent are** rows, values, file names, people, projects and who has access.

- **Outside or in-house:** unless `ai_in_house` is on, the dataset must be one that the same person's assistant could read: public, or with the switch “AI assistants may read this”. Otherwise the page says which switch is missing. The facts come from the newest version that such an assistant could open, never from one that waits for its release while others can open the dataset. This needs a function of its own in `policies/dataset.rs`: `Visitor::as_assistant` changes nothing for someone in the browser.
- **Accept or reject:** each of the three drafts stands beside its field. Accepting one fills in the field, and nothing is stored until the form is saved. The language is that of the page.
- **Text from a file is data.** The model has no tools, its answer is only three texts with the limits of the form, and the page shows them as plain text.
- **The access log** of the owner says that a draft was asked for and whether it went outside, when an editor asked.
- The privacy page names the feature and the provider. The install guide says how to run a model on the institute's own server. The part of the design about which services the app talks to changes too.

**Tests**

- with the framework's fake, the request holds exactly the fields above, for a vector file, a raster and a NetCDF file
- with a provider outside, nothing is sent for a dataset that assistants may not read, and nothing of an unreleased version of a public one
- without a provider there is no button, and the route answers 404
- a column named like an instruction changes no other field; an answer that is too long, empty or in the wrong form ends with a message
- a slow or failing provider ends after 60 seconds, holds no database connection meanwhile, and shows none of its error text or the key
- the limit for a day holds also for requests at the same time

**Done when** an owner accepts a drafted description, and nothing is sent anywhere while the feature is off.

### #377 Search with a question

**Files:** `app/src/services/asking.rs`, handler `catalog_questions`, `app/resources/js/pages/catalog.tsx`, `app/tests/catalog_questions.rs`

The model turns a question into the filters of the catalog: words, box, dates, kind, keyword, licence and order. The answer leads to the ordinary address of the catalog with those filters set, where each can be seen, changed and removed. So the search itself, and who finds what, stays as it is. Only the question is sent, with the list of kinds and today's date, and no keyword or title from the catalog. The field is there only for people who are signed in and only while a provider is set, and it shares the limit for a day.

**Tests**

- each filter goes through `catalog::filters`, and what does not fit is left out and said
- a question that asks for private data finds what the same filters find
- an area across longitude 180 works; a place that the model does not know searches by its name instead
- the question is not in the address, the log or the database

**Done when** “rasters about rain in Austria since 2015” opens the catalog with those filters set.

## Not in this release

- Editing a presentation together, comments, and earlier published states
- Copies of a map as a picture or PDF, and slides
- Pictures from outside a photo collection, videos, and HTML in a text
- Charts of rasters or of one place over time, and joining two datasets
- Dashboards that change by themselves, because data comes only with a new version
- Maps on other websites that need a sign-in, and a list of allowed websites
- Drafts of whole stories inside the app; an assistant can prepare one through MCP
- 3D scenes, and a street map

## Open for the maintainer

Neither holds up the start.

- **AI provider:** which one the institute uses, or a server of its own. Until then the feature stays off.
- **First project:** which one presents its results here, so that its needs can decide between two ways to do something.
