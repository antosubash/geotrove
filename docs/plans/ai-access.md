# AI, command line and MCP plan

**Goal:** An AI assistant or a script can find, inspect, upload, share and download datasets for its user, and never gets more than that user, or the dataset's owner, allows.

**Spec:** the section “AI assistants, scripts and the command line” in [docs/design.md](../design.md)

**Starts when** the access matrix (Task 9) of the [thin slice](thin-slice.md) passes, because every new way in goes into that matrix. The routes and names below are proposals until then. Before each step starts, its tests and interfaces are written out here, as in the thin slice.

## Order

| Step | Adds | Done when |
| --- | --- | --- |
| 1. Tokens and API | Personal access tokens, a JSON API, the AI setting | A script lists, shares and downloads datasets, and the access matrix covers the API |
| 2. Command line | `geotrove`: list, show, upload, download, share | A 1 GB file goes up and comes down again after a break in each |
| 3. MCP, reading | Find, inspect and preview, with a token | A coding agent describes a dataset, and gets “not found” for one its owner has not opened to AI |
| 4. MCP, sign-in and changes | OAuth sign-in from chat apps, and tools that change things | A chat app edits a description, and a share it prepares takes effect only after a click |
| 5. Questions about the data | Filters and summaries on attribute tables, raster values at a point | Answers match those of GDAL and SQL on the test files |
| 6. AI inside the app | Drafts of titles, descriptions and keywords, then search with plain questions | An owner accepts or rejects each draft, and nothing is sent anywhere while the feature is off |

Steps 1 to 4 belong to release 1. Step 5 needs the GeoParquet attribute tables of release 1. Step 6 stays in release 3, but may move forward.

## What each way in can do

| Action | Command line | MCP |
| --- | --- | --- |
| Find datasets and read their details | yes | yes |
| See the map | no | a small PNG from `crates/tiles` |
| Upload | in parts, and resumes | a link to the upload page, or the command to run |
| Download | in parts, and resumes | a link that checks access when opened |
| Edit title and description | yes | yes |
| Share, publish, delete | after a typed confirmation; with a token marked for AI, as under MCP | prepared, then confirmed by the person in the browser |

Files never travel through MCP. Actions the web app does not have yet reach the other two when it gets them.

## Rules

- **One access check.** The API and the tools load datasets through the conditions in `DatasetPolicy`'s file, like the pages. They never query datasets on their own.
- **Two kinds of token:** for a script, or for an AI assistant. A connection made through OAuth always counts as an assistant.
- **The AI setting is part of the access condition,** so lists, details, previews, links and downloads all follow it. For an assistant, a dataset that is not public and whose owner has not turned the setting on answers exactly like one that does not exist, also when the user owns it.
- **Only the owner changes the setting,** and only in a browser session. A dataset that an assistant creates starts with it on, because the assistant already has the content. The dataset page shows this.
- **Read or write.** A token without the right for an action is refused with 403, and an expired or unknown token with 401, before any dataset is looked up. The answer is the same for every id, so it says nothing about a dataset.
- **Confirming.** Sharing, publishing and deleting by an assistant only store a request. The person sees it in the app with the exact change, and confirms it in a browser session. Access is checked again at that moment. A request expires after a day. Until step 4 builds this, an assistant's token cannot share, publish or delete at all.
- **Text from datasets is data.** Tools return titles, descriptions and attribute values in fields of their own, never mixed into instructions. No tool fetches an address found in a dataset.
- **Tokens** are shown once, have an end date, never appear in an address or a log, and can be ended on the account page.
- **The access log** records the token or connection used.
- **Limits per token** on requests, rows returned and previews drawn.
- **The access matrix** gains these visitors: a read-only token, a read-and-write token, an expired token, and an assistant with the AI setting off and on. It also lists every MCP tool, and fails if one is missing.

## Where the code goes

- `app/src/routes/api.rs` and the handlers it needs, for the API. Rules shared with the pages move out of the page handlers instead of being copied.
- `app/src/mcp/`, for the MCP server at `/mcp`. A separate service would need a second public port and a second access check. A server only inside the command line would not work from web and phone apps.
- `crates/cli/`, for the `geotrove` program, which only talks to the API.

## What to know about the libraries

Checked on 27 December 2026. Check again before each step.

- Laravel for Rust 0.7 has personal access tokens with scopes, end dates and removal (`docs/api-authentication.md` in the crate).
- `token_can` answers `true` for browser sessions and outside a request. So never use it to ask whether the visitor is an assistant: a browser would count as one. Store the kind of token separately, and treat a token of unknown kind as an assistant.
- [rmcp](https://crates.io/crates/rmcp) 3.17 is the official MCP library, under Apache 2.0, and supports the [2026-07-28 version](https://modelcontextprotocol.io/specification/2026-07-28/changelog), which has no sessions.
- [laravel-rust-mcp](https://crates.io/crates/laravel-rust-mcp) and [laravel-mcp](https://crates.io/crates/laravel-mcp) are built for older framework versions, 0.1 and 0.5. Use rmcp directly unless one supports our version by then.
- [Claude](https://claude.com/docs/connectors/building/authentication) and [ChatGPT](https://developers.openai.com/api/docs/guides/developer-mode) need OAuth to connect each person with their own account. The framework has no OAuth server. The community packages [laravel-rust-passport](https://crates.io/crates/laravel-rust-passport) and [laravel-passport](https://crates.io/crates/laravel-passport) support framework 0.5 at most. Step 4 waits until one supports our version and has passed a security review. Do not write an OAuth server for this.
- Chat apps connect from the internet. A platform reachable only inside an institute can use steps 1 to 3 without extra network setup.
- The framework's `ai` feature has agents, tools that wait for approval, and models on the institute's own server through Ollama. Step 6 uses it.
