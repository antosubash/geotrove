# The API

An AI assistant that speaks MCP can use [the MCP server](#the-mcp-server) instead.

A script or an AI assistant can use Geotrove through a JSON API at `/api`. It answers by the same access rules as the pages. The [command line tool](cli.md) uses it for you.

## Start

1. Open **Access tokens** in the menu under your name and create a token. Say whether it is for a script or for an AI assistant, and whether it may make changes. You see it only once.
2. Send it with each request: `Authorization: Bearer geotrove_…`

```sh
export GEOTROVE=https://geotrove.example.org TOKEN=geotrove_…
curl -H "Authorization: Bearer $TOKEN" "$GEOTROVE/api/datasets"
```

Never put a token in an address, because logs keep addresses. If one leaks, end it on the same page. It stops at once. A running download stops before its next 64 MiB.

## Routes

Programs that speak STAC find datasets [below `/api/stac`](#find-datasets-with-stac). Map programs such as QGIS [show them](#show-maps-in-qgis).

| Request | Token | Does |
| --- | --- | --- |
| `GET /api/datasets` | read | Lists the datasets you can open, public ones too, 50 per page. Without a token, only public ones. `next_page_url` leads to the next page. |
| `POST /api/datasets` | write | Creates one from `title`, `licence` and an optional `description`. Answers with its `id`. For a collection of photos also send `kind: "images"` and `rights_confirmed: true`, which says that you may upload them. Its `licence` has to be one of those [below](#collections-of-photos). |
| `GET /api/datasets/{dataset}` | read | Its details, what you may do with it, and its newest released `version`, with the SHA-256 `checksum` of its file. `withdrawn` says when and why its owner withdrew that version, and then only people who may edit the dataset get `version`. |
| `PATCH /api/datasets/{dataset}` | write | Changes the details you send and leaves the others: `title`, `description`, `licence`, `keywords`, `authors`, `covers_from`, `covers_to`, `source_url`, `source_doi`. `keywords` and `authors` are lists. `null` empties an optional one. |
| `GET /api/datasets/{dataset}/grants` | read | Who the dataset is shared with. A group has a `name` and no `email`. Only for its owner. |
| `POST /api/datasets/{dataset}/grants` | write, script | Shares it with the account that has this `email`, or with the group that has the name `group`, until `expires_at` if you send it. With the `role` `editor` they may also change its details and style, and upload and release files. Without a `role` they become a `viewer`, also if they were an editor before. Staff can name every group, others only those that they are in. |
| `DELETE /api/datasets/{dataset}/grants/{grant}` | write, script | Ends this share. Access that someone also has through a group or a project stays. |
| `POST /api/datasets/{dataset}/versions` | write | Announces a file with its `name` and its `size` in bytes. Once a version was released, a new one also needs a `change_note` that says what has changed, in at most 1000 characters, and waits until it is released. An archive of photos needs neither. Answers with `version_id` and `part_size`. A file that the owner has no room for is refused with 422, and `errors.size` says so, to the owner also how much is left. |
| `PUT /api/versions/{version}/parts/{number}` | write | Sends one part. Parts count from 1, and all but the last are `part_size` bytes long. Any order works. |
| `GET /api/versions/{version}/parts` | write | The parts that have arrived, to continue after a break. |
| `POST /api/versions/{version}/complete` | write | Ends the upload and starts the conversion. You may repeat it after a lost answer. |
| `DELETE /api/versions/{version}/upload` | write | Gives up an unfinished upload. |
| `GET /api/versions/{version}` | read | The `status`: `uploading`, `importing`, `converting`, `ready` or `failed`, with a `failure_reason`. Only for people who may upload to the dataset. |
| `POST /api/versions/{version}/release` | write | Gives a ready version to everyone who sees the dataset. The first one is released by itself, unless an assistant uploaded it and others can find the dataset. |
| `POST /api/versions/{version}/values` | read | The value of each band of a raster [at a place](#questions-about-the-data). |
| `POST /api/versions/{version}/rows` | read | Rows of a vector file or a table, with [filters](#questions-about-the-data). |
| `POST /api/versions/{version}/summary` | read | Counts, sums, means, lowest and highest values of those rows. |
| `GET /api/versions/{version}/download` | read | The original file. Ask for a `Range` to continue after a break. |

The owner sees in the access log that you read the details or rows, or downloaded the file, and that you did it with a script or an assistant.

## Maps, stories and dashboards

A script can make them and publish them. Each one has a `draft`, which only its author reads, and what is published, which whoever sees its project reads. What a reader gets leaves out the parts that they may not open.

| Request | Token | Does |
| --- | --- | --- |
| `GET /api/presentations` | read | Your drafts and what is published for you, 50 per page. |
| `POST /api/presentations` | write | Starts a draft from `kind` (`map`, `story` or `dashboard`) and `content`, which needs at least a `title`. Answers with the `id`, the `revision` and the stored `content`, where new parts have ids of the server. |
| `GET /api/presentations/{presentation}` | read | What is published: `content`, its `sources` and `photos`, and the `project`. Its author gets `content: null` while nothing is published. |
| `GET /api/presentations/{presentation}/draft` | read | The draft with its `revision`. Only for its author. |
| `PUT /api/presentations/{presentation}/draft` | write | Saves `content` as the whole new draft. `revision` is the one that you read; if the draft has changed since, you get 409 and nothing is changed. |
| `POST /api/presentations/{presentation}/publish` | write, script | Publishes the draft in `project`, with the `revision` that you read and `confirmed: true`. Answers `published`. While someone has to review what everyone gets, a public project needs `review: true`, and an optional `review_note`: `published` is then `false`, and nothing is open until the reviewer agrees. |
| `DELETE /api/presentations/{presentation}/publish` | write, script | Takes it down. The draft stays. For its author and the owner of the project. |
| `DELETE /api/presentations/{presentation}` | write, script | Deletes it. |

The `content` is what the pages save: `title`, `summary`, `layers`, `view`, and for a story `sections` and for a dashboard `tiles`. A layer names a `version_id` and has an `id` of its own. The easiest way to learn the rest is to make one on the page and read its draft.

An assistant's token can start and change drafts. It lists and reads what is published for everyone, like a guest, so its list holds no drafts: keep the `id` that starting one answers with. It reads a draft only if the author has let assistants read it, or if it made the last change itself, and never one with a photo or with a dataset that it may not read. It cannot publish, take down or delete.

## Find datasets with STAC

[STAC](https://stacspec.org) is a common way to list maps and images by place and time. Point a STAC program at `$GEOTROVE/api/stac`. Without a token it finds the public datasets. With a token, in the header `Authorization`, it finds what the token may open.

```python
from pystac_client import Client

client = Client.open("https://geotrove.example.org/api/stac", headers={"Authorization": "Bearer geotrove_…"})
for item in client.search(bbox=[9.5, 46.4, 17.2, 49.0]).items():
    print(item.properties["title"], item.assets["original"].href)
```

The download at `href` needs the same header.

| Request | Gives |
| --- | --- |
| `GET /api/stac` | The landing page. |
| `GET /api/stac/conformance` | The parts of the standard that are answered. |
| `GET /api/stac/collections` | The one collection, `datasets`, which holds every dataset. |
| `GET /api/stac/collections/datasets/items` | Its items, the newest dataset first. Takes `bbox`, `datetime`, `limit` and `token`. |
| `GET /api/stac/collections/datasets/items/{dataset}` | One item. |
| `GET` and `POST /api/stac/search` | A search by `bbox` or `intersects`, `datetime`, `ids`, `collections`, `limit` and `token`. By `POST`, send them as JSON. |
| `GET /api/stac/api` | The addresses, as OpenAPI. |

- An item is a dataset with its newest released version: outline, time, licence, keywords, its DOI if it has one from elsewhere, the page, and the original file with its size and SHA-256 checksum.
- Collections of photos are left out, and so is a dataset whose newest version is withdrawn or not released yet.
- The time of an item is the whole days that its data covers. **A dataset without a time gives the day on which its newest version was released.** A search by `datetime` goes by the same days.
- `license` is the SPDX name of the licence, or `other`. `geotrove:licence` has the words of the owner.
- A page holds 10 items, or `limit` up to 100. The link `next` leads to the next one. `token` there is the place in the list, not an access token.
- `intersects` takes a GeoJSON geometry in longitude and latitude, and finds datasets whose outline touches it. Send it instead of `bbox`. It has at most 1000 positions, and it is valid: the lines of a polygon do not cross and its parts do not overlap. Only a few searches by a shape run at once; another waits, and then answers 429. A search whose query runs longer than the setting `search_seconds` (5) is stopped.
- A wrong search answers 400, with the reason in `description`.
- The limits on requests and the access log are those of the rest of the API. Reading one item is logged, a list of them is not.

## Show maps in QGIS

Both kinds of map have addresses for programs such as QGIS. A dataset's page shows the one that fits, with the [steps](guide/tools.md#qgis-and-other-programs). Public datasets need no token. For the others, send the token in the header `Authorization`: in QGIS, add an authentication configuration of the type **API Header** with the key `Authorization` and the value `Bearer geotrove_…`, and choose it for the connection.

| Request | Gives |
| --- | --- |
| `GET /api/datasets/{dataset}/wmts` | A WMTS 1.0.0 service with one layer: the newest released version of a raster, drawn with its saved style. In QGIS: **Add Layer**, **Add WMS/WMTS Layer**, **New**, and paste the address. |
| `GET /api/versions/{version}/raster/{z}/{x}/{y}` | A PNG tile, 256 pixels, in Web Mercator. The description above names these, with the style in the address. |
| `GET /api/versions/{version}/vector/{z}/{x}/{y}` | A Mapbox vector tile of a vector file. In QGIS: **Add Layer**, **Add Vector Tile Layer**, with `{z}`, `{x}` and `{y}` left in the address. `GET /api/datasets/{dataset}` gives the `version` with its `id`, `min_zoom` and `max_zoom`: enter the last two as the zoom levels in QGIS, or the map goes blank when you zoom further in. QGIS chooses its own colours. |

A changed style shows once the program reads the description again. A vector tile address names one version, so change it after a new version is released. A place without data answers 204.

Tiles and descriptions have limits of their own, not those of the rest of the API: a token may ask for 6000 a minute, and one network address without a token shares the limit of the website's maps. The owner sees in the access log that you opened the dataset, at most once an hour.

## Open vector files with OGC API Features

[OGC API Features](https://docs.ogc.org/is/17-069r4/17-069r4.html) is how QGIS and other programs read shapes with their attributes. Each vector dataset is a small service at `$GEOTROVE/api/datasets/{dataset}/features`, with one collection for each layer. A private one needs a token in the header `Authorization`.

In QGIS, choose **Layer**, **Add Layer**, **Add WFS / OGC API - Features Layer**, make a new connection with that address, and add the header as an API header in its authentication. With GDAL:

```sh
ogrinfo -al "OAPIF:$GEOTROVE/api/datasets/$DATASET/features"
```

| Request | Gives |
| --- | --- |
| `GET …/features` | The landing page. |
| `GET …/features/conformance` | The parts of the standard that are answered: Core and GeoJSON. |
| `GET …/features/collections` and `…/collections/{layer}` | The layers. `{layer}` counts from 1. |
| `GET …/features/collections/{layer}/items` | The shapes, as GeoJSON. Takes `bbox`, `limit` (100 by default, at most 1000) and `datetime`. |
| `GET …/features/collections/{layer}/items/{row}` | The shape of one row of the table. |
| `GET …/features/api` | The addresses, as OpenAPI. |

- The service holds the newest released version. While that one is withdrawn, there is none.
- Coordinates are longitude and latitude.
- Follow the link `next` for the next page. If a new version is released in between, it answers 409: start again from the first page.
- A page may hold fewer shapes than `limit` and still have a `next`.
- 422 says that the shapes could not be read in time or in the memory there is. Ask for fewer at a time, or for a smaller box.
- Rows without a shape are not here, and a shape of more than 64 MiB is left out.
- `datetime` changes nothing, because the shapes have no time of their own.
- To filter by column, [ask a question](#questions-about-the-data).
- Files uploaded before this was added answer 404 with the reason. Upload them again.
- The limits on requests are those of the rest of the API, and reading shapes is in the owner's access log.

## Answers

| Status | Means |
| --- | --- |
| 400 | The request is broken, for example because a part broke off. Send it again. |
| 401 | The token is unknown, or it has ended. Creating a dataset without a token also gets this. |
| 403 | The token may not do this, whatever the dataset. Or the system requires two-step sign-in and you have not set it up, as `message` then says. The same token works again once you have. An account without a confirmed address gets this when it creates a dataset. |
| 404 | There is no such dataset, or you may not do this with it. The answer is the same, so that nobody can find out about hidden data. |
| 409 | Not in this state. `message` says why: the file is not ready yet, the version is withdrawn and cannot be released, parts are missing or have the wrong size, the upload has already finished, or it has ended and has to start again. |
| 410 | The version has been withdrawn. |
| 411 | A part was sent without `Content-Length`. |
| 413 | A part is larger than `part_size`, or than the announced size leaves for it. |
| 416 | The `Range` is outside the file. |
| 422 | A field is wrong. `errors` names each one. |
| 429 | Too many requests. A token may send 600 a minute, and one network address without a token 60. [Map tiles](#show-maps-in-qgis) are counted on their own. Without a token, downloads also count towards a limit that the website shares. A person may share 20 times a minute. `Retry-After` says how many seconds to wait. |

## Questions about the data

A CSV or Parquet file without places is a **table**, and so is an Excel (`.xlsx`) or OpenDocument (`.ods`) file, which has a layer for each sheet. You upload, find, share and download it like a vector file. `GET /api/datasets/{dataset}` gives its `version` with the `kind` `table`. It has no map, so the addresses for map programs answer 404, and STAC lists it with `geometry: null`. Columns of longitude and latitude under other names in a CSV or Parquet file are chosen on its page; a spreadsheet offers no such choice.

Vector files and tables answer questions about their rows. Send the question as JSON. It changes nothing, so a read-only token is enough.

```sh
curl -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" "$GEOTROVE/api/versions/$VERSION/rows" -d '{
  "filters": [{"column": "people", "is": "at_least", "value": 1000000}],
  "columns": ["name", "people"],
  "sort": {"column": "people", "descending": true},
  "limit": 5
}'
```

`rows` gives as `column_count` how many columns there are, the `columns` of the answer with their types, the `rows` with their values in the same order, and as `fitting` how many rows fit, also those that are not given.

```sh
curl -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" "$GEOTROVE/api/versions/$VERSION/summary" -d '{
  "group_by": ["country"],
  "summaries": [{"of": "sum", "column": "people"}, {"of": "count", "column": "name"}]
}'
```

`summary` gives the `groups`, each with its `values` of the columns in `group_by`, its number of `rows` and its `summaries` in the order of the question. The groups with the highest first summary come first, or with `"lowest_first": true` the lowest. `group_count` is the number of all groups. Without `group_by` there is one group, unless the question has `across`, which is below.

For a line over time, or over a number, group by steps and ask for the groups in their own order:

```sh
curl -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" "$GEOTROVE/api/versions/$VERSION/summary" -d '{
  "group_by": [{"column": "measured_on", "step": "month"}],
  "summaries": [{"of": "mean", "column": "rain"}],
  "in_order": true
}'
```

- `step` is `day`, `month` or `year` for a date or a time, and a number above 0 for a column of numbers. The value of a group is its first day, or the number at which it starts: with 10, a 27 falls into the group 20. A time falls into the day that the file says.
- With `"in_order": true`, the groups come from the lowest to the highest of their own values, those without a value last. A step without any row has no group.
- Without `limit`, a question with `in_order` gives all groups, and is refused if there are more than 500. Then take larger steps. `limit` gives only the first ones.

A table can also have a column for each year, or another row of values side by side. `across` then gives one group for each of the named columns, at most 200, and none if no row fits:

```sh
curl -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" "$GEOTROVE/api/versions/$VERSION/summary" -d '{
  "filters": [{"column": "country", "is": "equal", "value": "Kenya"}],
  "across": {"of": "sum", "columns": ["2000", "2001", "2002"]}
}'
```

The value of a group is the name of its column, and its one summary is the calculation on that column. `group_by`, `summaries`, `lowest_first`, `in_order` and `limit` are left out. The groups come in the order of the question. If all the names are whole numbers, the values are numbers, and the lowest comes first.

About all these questions:

- `layer` is the number of the layer, from 1. You need it only if the file has several.
- `is` can be `equal`, `not_equal`, `less_than`, `at_most`, `more_than`, `at_least`, `one_of` with a list, `contains`, `empty` or `not_empty`. A row has to fit all filters. `contains` ignores upper and lower case.
- `of` can be `count`, `sum`, `mean`, `min` or `max`. Empty values are left out.
- A missing value, a text without characters and "not a number" are all empty. They fit only the filter `empty` and show as `null`.
- Texts sort by their character codes, so capital letters come before small ones. A text of more than 200 characters is cut off in the answer and ends in `…`.
- Infinity and whole numbers beyond 64 bits come as texts, because JSON has no numbers for them.
- Shapes, lists and other nested values cannot be asked about.
- One question takes up to 20 filters, 20 columns, 3 columns to group by and 10 summaries, or 200 columns in `across`. An answer has up to 100 rows or groups, 20 if you do not say, with `in_order` up to 500 groups, and with `across` up to 200.
- To read on, give in `skip` how many rows to pass over, and in `skip_columns` how many columns. With `sort`, `skip` can be at most 1,000. For a whole large file, download it.
- A summary has at most 5,000 groups before the first ones are picked. Texts of more than 1,000 bytes cannot be sorted, grouped or used for the lowest and highest value. Filters work on them.
- A file uploaded before Geotrove kept attribute tables cannot answer. Upload it again.

A raster gives its values at a place, in degrees:

```sh
curl -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" "$GEOTROVE/api/versions/$VERSION/values" -d '{
  "longitude": 15.6, "latitude": 48.4
}'
```

`values` has one value for each band, and `null` where there is no data. A band that only says where data is (alpha) has none. Infinity comes as text. `inside` is `false` for a place outside the raster. The values are those of the copy for the map, so one may come from the pixel beside. `bands` is the number of all bands in the file, also that one. If there are more than four, the copy has only those that the map draws: the first, or the first three if they are colours. Values are as stored, without the scale and offset that some files name.

A NetCDF file has a map for each variable and time step. The dataset page and the MCP tool `get_dataset` list them in the order of their numbers, up to the first 100 variables, and `"variable"` and `"step"` name one, both from 0 and both 0 if left out. The answer then also holds `variable`, `title`, `level`, `unit` and `time`, and its values have the scale and offset of the file applied. A map that does not exist answers 404.

The setting `questions_per_minute` holds how many questions a token may ask in a minute, 30 by default, and `question_seconds` how long one answer may take, 20 by default. The page that shows the table and taps on a raster count as well, for each account. Guests are counted by their network address. Questions about rows are answered one at a time for each person, and one at a time for all guests together, so ask the next when the answer is there: one that has to wait longer than an answer may take gets 429.

## Collections of photos

A dataset with the `kind` `images` holds photos, and takes zip archives of JPEG files. It is shared and opened like any other dataset, but others see only the photos that someone has checked, on its page. Its archives cannot be downloaded, and the API does not give out its photos. Only those who may edit the collection get its `version`.

Only the owner can change the `licence` of a collection, because another one can open its photos to everyone.

When you create one or change its `licence`, send exactly one of these: `All rights reserved`, `CC0-1.0`, `CC-BY-4.0`, `CC-BY-SA-4.0`, `CC-BY-NC-4.0`, `CC-BY-2.0`, `CC-BY-SA-2.0` or `Unknown or not the same for all photos`.

## AI assistants

What an assistant reads goes to the company that runs it. So a token for an AI assistant can do less than you can:

- It sees public datasets. It sees any other dataset only if the owner has turned on **AI assistants may read this** on the dataset's page. This also holds for your own datasets.
- It changes a dataset on its own only while nobody but you can find or open it, its project could not open it to others either, and no day is set on which it becomes public.
- It can also upload a file to your other datasets that it sees, as long as nobody but you may edit them or is invited to, but no photos to a collection. The file waits until you release it, and only someone whom you make an editor meanwhile sees it before. Until then, the assistant only learns the status of the upload.
- It never shares or deletes anything on its own, and never learns who has access.
- It can create a dataset and upload its file, but not start a collection of photos. Until you let assistants read the dataset, it only learns the status of that upload.

## The MCP server

AI assistants that speak the [Model Context Protocol](https://modelcontextprotocol.io) can find, describe, look at, create and edit datasets, ask about their data, and prepare maps, stories and dashboards, at `/mcp`. The assistant must be able to send a token. Web and phone chat apps that need a sign-in of their own do not work yet.

1. Create a token for an AI assistant, as above. It needs the right to make changes for `create_dataset` and everything below it in the table.
2. Add the server to the assistant. In Claude Code:

```sh
claude mcp add --transport http geotrove "$GEOTROVE/mcp" --header "Authorization: Bearer $TOKEN"
```

3. On the page of each dataset that it should read, turn on **AI assistants may read this**. It reads public datasets without that.

| Tool | Does |
| --- | --- |
| `find_datasets` | Finds the datasets it may read by words, area, time, type, keyword and licence, in a chosen order, or lists them all, 20 per page. |
| `get_dataset` | Gives the details of one, what its file holds, such as the columns and number of rows of a table, and links to its page and download for you to open. |
| `preview_dataset` | Draws a raster as a small picture, up to 30 times a minute, of a NetCDF file its first map. |
| `read_rows` | Gives rows of a vector file or a table that fit some filters. |
| `summarise_rows` | Counts those rows, and calculates sums, means, lowest and highest values, also for groups. |
| `read_values` | Gives the values of a raster at a place, of a NetCDF file for one variable and time step. |
| `find_presentations` | Finds the maps, stories and dashboards that everyone sees, and the drafts that it may read, 20 per page. |
| `get_presentation` | Gives what is published for everyone, or a draft that it may read. |
| `create_dataset` | Creates an empty dataset that only you can open, up to 30 an hour. |
| `prepare_upload` | Gives the page where you upload the file, and the [`geotrove`](cli.md) command that does it. If others could see the file before you release it, it gives only the page: for the first file of a dataset that others can open, and where someone else may edit. No file goes through the MCP server. |
| `edit_dataset` | Changes the details of a dataset that nobody but you can find or open, and that has no day set on which it becomes public. For any other of yours, it proposes the change. |
| `share_dataset`, `stop_sharing_dataset` | Proposes to let one person see a dataset, or to end that. You share with groups and editors on the page. |
| `release_version` | Shows a file that waits for its release to everyone who can open its dataset. At once if nobody but you can find or open it, otherwise it proposes it. |
| `publish_dataset` | Proposes to make a dataset public. You choose another level, a project or a date on the page. |
| `delete_dataset` | Proposes to delete a dataset. |
| `check_proposal` | Says whether you have confirmed or declined what it proposed. |
| `create_presentation` | Starts a draft, up to 30 an hour together with new datasets and proposals, and gives the page where you publish it. |
| `edit_presentation` | Changes a draft that it may read. What is published stays until you publish again. A change ends a waiting review of the draft. |

For maps, stories and dashboards, [the rules above](#maps-stories-and-dashboards) hold. No tool publishes, takes down or deletes one.

A proposal changes nothing. The assistant gives you a link to a page that shows exactly what would happen, and there you confirm or decline it. **To confirm** in the menu lists what waits for you. A proposal ends after a day, or when you end the token. It never waits in the API or the command line tool.

Everyone who comes this way counts as an AI assistant, also with the token of a script.
