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

| Request | Token | Does |
| --- | --- | --- |
| `GET /api/datasets` | read | Lists the datasets you can open, public ones too, 50 per page. Without a token, only public ones. `next_page_url` leads to the next page. |
| `POST /api/datasets` | write | Creates one from `title`, `licence` and an optional `description`. Answers with its `id`. For a collection of photos also send `kind: "images"` and `rights_confirmed: true`, which says that you may upload them. Its `licence` has to be one of those [below](#collections-of-photos). |
| `GET /api/datasets/{dataset}` | read | Its details, what you may do with it, and its newest ready `version`. `withdrawn` says when and why its owner withdrew that version, and then only people who may edit the dataset get `version`. |
| `PATCH /api/datasets/{dataset}` | write | Changes the details you send and leaves the others: `title`, `description`, `licence`, `keywords`, `authors`, `covers_from`, `covers_to`, `source_url`, `source_doi`. `keywords` and `authors` are lists. `null` empties an optional one. |
| `GET /api/datasets/{dataset}/grants` | read | Who the dataset is shared with. Only for its owner. |
| `POST /api/datasets/{dataset}/grants` | write, script | Shares it with the account that has this `email`, until `expires_at` if you send it. |
| `DELETE /api/datasets/{dataset}/grants/{grant}` | write, script | Ends someone's access. |
| `POST /api/datasets/{dataset}/versions` | write | Announces a file with its `name` and its `size` in bytes. Answers with `version_id` and `part_size`. The file opens to everyone who can see the dataset as soon as it is ready. For a public dataset, that is everyone. |
| `PUT /api/versions/{version}/parts/{number}` | write | Sends one part. Parts count from 1, and all but the last are `part_size` bytes long. Any order works. |
| `GET /api/versions/{version}/parts` | write | The parts that have arrived, to continue after a break. |
| `POST /api/versions/{version}/complete` | write | Ends the upload and starts the conversion. You may repeat it after a lost answer. |
| `DELETE /api/versions/{version}/upload` | write | Gives up an unfinished upload. |
| `GET /api/versions/{version}` | read | The `status`: `uploading`, `importing`, `converting`, `ready` or `failed`, with a `failure_reason`. Only for people who may upload to the dataset. |
| `GET /api/versions/{version}/download` | read | The original file. Ask for a `Range` to continue after a break. |

The owner sees in the access log that you read the details or downloaded the file, and that you did it with a script or an assistant.

## Answers

| Status | Means |
| --- | --- |
| 400 | The request is broken, for example because a part broke off. Send it again. |
| 401 | The token is unknown, or it has ended. Creating a dataset without a token also gets this. |
| 403 | The token may not do this, whatever the dataset. An account without a confirmed address gets this when it creates a dataset. |
| 404 | There is no such dataset, or you may not do this with it. The answer is the same, so that nobody can find out about hidden data. |
| 409 | Not in this state. `message` says why: the file is not ready yet, parts are missing or have the wrong size, the upload has already finished, or it has ended and has to start again. |
| 410 | The version has been withdrawn. |
| 411 | A part was sent without `Content-Length`. |
| 413 | A part is larger than `part_size`. |
| 416 | The `Range` is outside the file. |
| 422 | A field is wrong. `errors` names each one. |
| 429 | Too many requests. A token may send 600 a minute, and one network address without a token 60. Without a token, downloads also count towards a limit that the website shares. A person may share 20 times a minute. `Retry-After` says how many seconds to wait. |

## Collections of photos

A dataset with the `kind` `images` holds photos, and takes zip archives of JPEG files. Only its owner can open it, and it cannot be shared yet. Its archives cannot be downloaded, and the API does not give out its photos.

When you create one or change its `licence`, send exactly one of these: `All rights reserved`, `CC0-1.0`, `CC-BY-4.0`, `CC-BY-SA-4.0`, `CC-BY-NC-4.0`, `CC-BY-2.0`, `CC-BY-SA-2.0` or `Unknown or not the same for all photos`.

## AI assistants

What an assistant reads goes to the company that runs it. So a token for an AI assistant can do less than you can:

- It sees public datasets. It sees any other dataset only if the owner has turned on **AI assistants may read this** on the dataset's page. This also holds for your own datasets.
- It changes a dataset on its own only while nobody but you can open it, and its project could not open it to others either.
- It never shares or deletes anything on its own, and never learns who has access.
- It can create a dataset and upload its file, but not start a collection of photos. Until you let assistants read the dataset, it only learns the status of that upload.

## The MCP server

AI assistants that speak the [Model Context Protocol](https://modelcontextprotocol.io) can find, describe, look at, create and edit datasets at `/mcp`. The assistant must be able to send a token. Web and phone chat apps that need a sign-in of their own do not work yet.

1. Create a token for an AI assistant, as above. It needs the right to make changes for `create_dataset` and everything below it in the table.
2. Add the server to the assistant. In Claude Code:

```sh
claude mcp add --transport http geotrove "$GEOTROVE/mcp" --header "Authorization: Bearer $TOKEN"
```

3. On the page of each dataset that it should read, turn on **AI assistants may read this**. It reads public datasets without that.

| Tool | Does |
| --- | --- |
| `find_datasets` | Finds the datasets it may read by words, area, time and type, or lists them all, 20 per page. |
| `get_dataset` | Gives the details of one, what its file holds, and links to its page and download for you to open. |
| `preview_dataset` | Draws a raster as a small picture, up to 30 times a minute. |
| `create_dataset` | Creates an empty dataset that only you can open, up to 30 an hour. |
| `prepare_upload` | Gives the page where you upload the file, and the [`geotrove`](cli.md) command that does it. For a dataset that others can open, it gives only the page. No file goes through the MCP server. |
| `edit_dataset` | Changes the details of a dataset that nobody but you can find or open. For any other of yours, it proposes the change. |
| `share_dataset`, `stop_sharing_dataset` | Proposes to let one person open a dataset, or to end that. |
| `delete_dataset` | Proposes to delete a dataset. |
| `check_proposal` | Says whether you have confirmed or declined what it proposed. |

A proposal changes nothing. The assistant gives you a link to a page that shows exactly what would happen, and there you confirm or decline it. **To confirm** in the menu lists what waits for you. A proposal ends after a day, or when you end the token. It never waits in the API or the command line tool.

Everyone who comes this way counts as an AI assistant, also with the token of a script.
