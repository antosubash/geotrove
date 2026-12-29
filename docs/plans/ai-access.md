# AI, command line and MCP plan

**Goal:** An AI assistant or a script can find, inspect, upload, share and download datasets for its user, within what that user may do and what the dataset's owner allows. The design names the cases the platform cannot tell apart.

**Spec:** the section “AI assistants, scripts and the command line” in [docs/design.md](../design.md)

**Starts when** the access matrix (Task 9) of the [thin slice](thin-slice.md) passes and the access policy is prepared ([#67](https://github.com/antosubash/geotrove/issues/67)), because every new way in goes into both. The [release 1 plan](release-1.md) shows how the steps fit between the other work. The routes and names below are proposals until then. Before each step starts, its tests and interfaces are written out here, as in the thin slice.

## Order

| Step | Adds | Done when |
| --- | --- | --- |
| 1. Tokens and API | Personal access tokens, a JSON API that includes uploads in parts, the AI setting | A script lists, shares and downloads datasets, and the access matrix covers the API |
| 2. Command line | `geotrove`: list, show, upload, download, share | A 1 GB file goes up and comes down again after a break in each |
| 3. MCP, reading | Find, inspect and preview, with a token | A coding agent describes a dataset, and gets “not found” for one its owner has not opened to AI |
| 4. MCP, changes | Tools that change things, and confirming in the browser | An agent edits a private dataset's description, and a share it prepares takes effect only after a click |
| 5. Sign-in from chat apps | OAuth | A person adds the platform to a chat app and sees only what the rules allow |
| [6.](#step-6-questions-about-the-data) Questions about the data | Filters and summaries on attribute tables, raster values at a point | Answers match those of GDAL and SQL on the test files |
| 7. AI inside the app | Drafts of titles, descriptions and keywords, then search with plain questions | An owner accepts or rejects each draft, and nothing is sent anywhere while the feature is off |

Steps 1 to 4 belong to release 1. Step 5 joins it if the OAuth package below is ready in time, and holds nothing else up. Step 6 needs the GeoParquet attribute tables of release 1. Step 7 is part of the [release 3 plan](release-3.md#376-drafts-of-details).

## What each way in can do

| Action | Command line | MCP |
| --- | --- | --- |
| Find datasets and read their details | yes | yes |
| See the map | no | a small PNG from `crates/tiles`, for rasters; vectors would need a renderer of their own |
| Upload | in parts, and resumes | a link to the upload page, or the command to run |
| Download | in parts, and resumes | a link that checks access when opened |
| Edit title and description | yes; with a token marked for AI, only if nobody else can find or open the dataset | at once if only the owner can find or open the dataset, now or from a set date, otherwise confirmed by the person in the browser |
| Share, publish, delete | after a typed confirmation; not with a token marked for AI | prepared, then confirmed by the person in the browser |

Files never travel through MCP. Actions the web app does not have yet reach the other two when it gets them.

## Rules

- **One access check.** The API and the tools load datasets through the conditions in `DatasetPolicy`'s file, like the pages. They never query datasets on their own.
- **Two kinds of token:** for a script, or for an AI assistant. Everything that arrives at `/mcp` counts as an assistant, whatever its token says, and so does every connection made through OAuth.
- **The AI setting is part of the access condition,** so lists, details, previews, links and downloads all follow it. For an assistant, a dataset that is not public and whose owner has not turned the setting on answers exactly like one that does not exist, also when the user owns it. The one exception is the upload in the next rule.
- **Only the owner changes the setting,** and only in a browser session. It starts off on every dataset, also on one that an assistant creates, because the person may upload the file without the assistant ever reading it. The connection that created a dataset can finish that upload and see its status, but no reason for a failure and nothing read from the file, until the owner turns the setting on.
- **Read or write.** A token without the right for an action is refused with 403, and an expired or unknown token with 401, before any dataset is looked up. The answer is the same for every id, so it says nothing about a dataset. A request to the API without a token is a guest's, and gets the usual 404. `/mcp` answers 401 to every request without a token, which is how chat apps start their sign-in.
- **Confirming.** Sharing, publishing and deleting by an assistant only store a request. So does any other change to a dataset that someone besides the owner can find or open, now or from a set date, including releasing a new version. Otherwise an assistant tricked by one dataset could copy private data into another that is public. Uploading a version needs no confirming, because it waits for its release. An assistant cannot upload where someone besides the person may edit the dataset, because they would see the version at once. The person does that on the page. An assistant's upload is never released by itself if others can find the dataset. The person sees it in the app with the exact change, and confirms it in a browser session. Access is checked again at that moment. A request expires after a day. [Step 4](#step-4-mcp-changes) says how. Until it is built, an assistant's token cannot make any change that needs confirming.
- **Text from datasets is data.** Tools return titles, descriptions and attribute values in fields of their own, never mixed into instructions. No tool fetches an address found in a dataset.
- **Tokens** are shown once, have an end date, never appear in an address or a log, and can be ended on the account page.
- **The access log** records the token or connection used.
- **Limits per token** on requests, rows returned and previews drawn.
- **The access matrix** gains these visitors: a read-only token, a read-and-write token, an expired token, an assistant with the AI setting off and on, an ordinary token used at `/mcp`, and the connection that created a dataset. It also lists every MCP tool, and fails if one is missing.

## Step 1: tokens and API

Two pull requests: first the tokens, the setting and the access rules, then the API.

**Tokens.** Laravel stores them, with a hash of the secret. What a token may do is in its scopes: `read`, `write` and `share`. The scope `script` marks the token of a script, and any token without it counts as an assistant's. `Holder::of` in `app/src/services/tokens.rs` reads the mark from the token itself.

| Token | Scopes |
| --- | --- |
| Script, read-only | `script`, `read` |
| Script, read and write | `script`, `read`, `write`, `share` |
| Assistant, read-only | `read` |
| Assistant, read and write | `read`, `write` |

**Pages,** only for a browser session:

| Route | Does |
| --- | --- |
| `GET /tokens` | lists the person's tokens |
| `POST /tokens` with `name`, `holder`, `may_write` and `days` (1 to 365) | creates one, and answers with the secret, which no page and no session keeps |
| `DELETE /tokens/{token}` | ends one |
| `PUT /datasets/{dataset}/assistants` with `open` | the AI setting, for the owner |

**Access.** `Visitor` knows the way in: the browser, a script or an assistant. For an assistant, `visible_to` and `edited_by` hold only datasets with the setting on. `edited_by` also needs that nobody else has access or an open invitation, and `managed_by` holds nothing.

**API.** [docs/api.md](../api.md) lists the routes. `app/src/routes/api.rs` puts each into a group with the scope it needs, which `Needs` checks before anything is looked up. Uploads and downloads use the same handlers as the pages.

- `filled_by` holds the datasets a visitor may upload to: those they may edit, and for an assistant also those that its own token created, as long as nobody else has access or an open invitation. They also hold those in `proposed_by`, except collections of photos and datasets that someone else may edit or is invited to edit, because an editor sees a file before its release. `datasets.created_through` keeps the id of that token. Whoever gets a version through `fillable_or_404` may not be allowed to see it.
- `access_logs` stores the way in and the id of the token.
- A token may send 600 requests a minute.

**Tests.** `access-matrix/` names the `scope` of each API route, and `upload` marks those for an assistant that may only upload, such as the one that created a dataset. `access_matrix.rs` tries each route with bad tokens, with each kind of token in each situation, and with the token that created the dataset. `app/tests/access-assistants.json` lists by hand which right the assistant of each person has in each situation. `app/tests/tokens.rs` also compares it with the lists, the policy and the check during a download.

## Step 2: command line

`crates/cli/` builds `geotrove`. It uses only the [API](../api.md), so the app decides every right. The server's own program is built as `geotrove-server` and is still called `geotrove` in its container.

| Command | Does |
| --- | --- |
| `login <address>` | asks for a token without showing it, or reads it from a pipe, tries it and keeps it |
| `logout` | forgets the address and the token |
| `list` | every dataset the token can open |
| `show <dataset>` | its details and newest released version |
| `edit <dataset>` with `--title`, `--description` or `--licence` | changes those |
| `upload <file>` with `--dataset <id>`, or `--title` and `--licence` | sends the file in parts, to that dataset or a new one; `--wait` also waits for the conversion, and `--note` says what has changed since the last version |
| `status <version>` | how an upload and its conversion are going |
| `release <version>` | gives a later version to everyone who can open the dataset |
| `download <dataset>` | fetches the original of the newest released version; `--to` names the file |
| `grants <dataset>` | who it is shared with |
| `share <dataset> <email>`, `unshare <dataset> <email>` | after the address is typed again, at the prompt or through a pipe; there is no option to skip this. `--editor` lets the person also change the dataset |

`list`, `show`, `status` and `grants` also print JSON with `--json`.

**Address and token** are kept in `geotrove/login.json` in the person's configuration folder, which only they can read. `GEOTROVE_URL` and `GEOTROVE_TOKEN` win over it. A token never goes on the command line, is never printed, goes only to the address it was given for, and goes over HTTPS unless the address is this machine. Redirects are not followed.

**Breaks.** A request that broke off is sent again, and `429` is waited out. An upload keeps a note next to the login until the file is complete, so the same command continues it: it asks which parts have arrived and sends the rest. A download writes to a file that ends in `.part` and asks for the rest with `Range`. A second run of the same transfer is refused while the first goes on.

**Text from the server** is printed without control characters, and a downloaded file never gets a path or a hidden name from it. An existing file is kept unless `--force` is given.

**Tests** in `crates/cli/tests/` run the program against the app on a real port, with a proxy between them that breaks connections.

## Step 3: MCP, reading

The server answers at `/mcp`, in `app/src/mcp/`. It uses the official library rmcp and keeps nothing between two requests, so each one is checked on its own. Older programs that start with `initialize` work as well.

| Tool | Takes | Gives |
| --- | --- | --- |
| `find_datasets` | `words`, `area`, `from`, `to`, `kind`, `keyword`, `licence`, `sort`, `page`, all optional | The datasets that the assistant may read and that fit, 20 per page |
| `get_dataset` | `dataset_id` | The details, what the file holds, and links to the page and the download |
| `preview_dataset` | `dataset_id` | A picture of a raster, 256 by 256 pixels, in the owner's colours, with the box that the whole picture covers. Not for vector data or photos |

- **The visitor** is an assistant for every token: `Visitor::as_assistant`. The tools load datasets with `Dataset::seen_or_404` and versions with `DatasetVersion::served_to`.
- **A hidden dataset** gets the same answer as a missing one, and as a text that is no id: an error of the tool, with a fixed text that names the AI setting.
- **Text from datasets** only stands in fields of `structuredContent`, and in the same JSON as text. The instructions of the server say that it is data. Error texts never repeat it.
- **Links** are for the person: they open in the browser, with the person's own sign-in and rights. A token does not open them.
- **Limits per token:** the 600 requests a minute of the API, and 30 pictures a minute. An answer has at most 20 datasets, or 50 layers with 100 columns each, and at most 200 characters of a name or coordinate system.
- **The access log** gets a line when an assistant reads the details of a dataset or looks at its picture, once an hour for each token and version. Lists are not written, nor what the owner's own assistant reads.
- **Searching** uses the query and the checks of the catalog page. A wrong filter is an error, never a list of everything.

**Tests.** `access-matrix/` lists the address `/mcp`. `access-tools.json` lists every tool with the right it needs, and `mcp_access.rs` tries each one in every situation of `access-assistants.json`, with the tokens of an assistant and of a script. `mcp.rs` covers the answers, and `crates/tiles/tests/preview.rs` compares the picture's values with GDAL's.

## Step 4: MCP, changes

An assistant changes at once what only the owner can find or open. Everything else it can only propose, and the owner decides in the browser. A file is the exception: it may upload one, which waits for its release.

| Tool | Takes | Does |
| --- | --- | --- |
| `create_dataset` | `title`, `licence`, `description` | Creates a dataset, private to the person. Not a photo collection, for which a person has to confirm the rights |
| `prepare_upload` | `dataset_id` | Changes nothing. Gives the link to the page where the person uploads, and the `geotrove upload` command if others cannot see the file before its release |
| `edit_dataset` | `dataset_id` and the details of `PATCH /api/datasets/{dataset}` | Changes them at once if only the owner can find or open the dataset, now or from a set date. Otherwise proposes it |
| `share_dataset` | `dataset_id`, `email`, `expires_at` | Proposes it |
| `stop_sharing_dataset` | `dataset_id`, `email` | Proposes it, also for an open invitation |
| `delete_dataset` | `dataset_id` | Proposes it |
| `release_version` | `version_id` | At once or proposed, like `edit_dataset`. One that is released already gives the version |
| `publish_dataset` | `dataset_id` | Proposes the level Public, at once and in the project where the dataset is. The owner chooses another level or a date on the page |
| `check_proposal` | `proposal_id` | Says whether it is waiting, confirmed, declined or expired. Only for the token that made it |

**Who may.** The token needs the scope `write`, also to propose. `/mcp` asks only for `read`, so each of these tools except `check_proposal` checks `write` itself, before it looks anything up. A token without it gets one fixed error for every id, and so does an account without a confirmed address.

One new condition joins the others in `app/src/policies/dataset.rs`:

```rust
impl Dataset {
    /// The datasets this visitor may propose changes to. The owner decides about each change.
    pub fn proposed_by(visitor: &Visitor) -> Condition;
}
```

- For an assistant it holds the datasets that the person owns and assistants may read. For a browser or a script it holds nothing, because they change things themselves.
- `edit_dataset` tries `edited_by` first and then `proposed_by`. `edited_by` counts at the moment of the change, with the dataset locked.
- `prepare_upload` takes `proposed_by` or `filled_by`. It gives the command only for `filled_by`, and not for the first file of a dataset that others can open. An agent that runs commands could use the person's own login, and a first file from a person does not wait for a release. Every later file waits, whoever sends it.
- All others get the error for a dataset that does not exist, also for one that the assistant may read but the person does not own.

`access-assistants.json` gains the right `propose`, between `see` and `edit`. The owner's assistant has it wherever it has `see` today. `upload` follows after `propose`: the owner's assistant has it unless someone else may edit the dataset or is invited to. An assistant with `edit` may also upload and propose.

**The table `proposals`**

| Column | Holds |
| --- | --- |
| `id` | uuid, in the address of the page |
| `user_id`, `dataset_id` | the owner who decides, and the dataset. Deleting either deletes the row |
| `token_id` | the token that proposed it. No foreign key, because a backup leaves the tokens out |
| `change` | JSON with a `kind` and exactly what will be stored, already checked and cleaned |
| `expires_at` | a day after it was made |
| `answered_at`, `confirmed` | empty until the owner decides |

- Nothing changes a proposal after it is stored. The assistant can only make another one.
- A proposal waits only while its token exists and has not expired, and while the person may still make the change.
- The same change proposed twice by one token gives the proposal that is already waiting. One person has at most 20 waiting, counted under a lock, and the next is refused.
- A daily command deletes proposals 30 days after they were made, because they can hold an email address.

The checks of a change are those of its form on the page, so a proposal that could never work is refused at once. What the assistant may not know is left out: whether an address has an account, has access or is invited. It gets the same answer each time, and only the page tells the owner.

**Pages,** only for a browser session of a confirmed account:

| Route | Does |
| --- | --- |
| `GET /proposals` | lists what waits for the person. The menu shows how many |
| `GET /proposals/{proposal}` | shows one |
| `POST /proposals/{proposal}/confirm` with `seen`, `confirmation` for a deletion and `confirmed` for making public | makes the change |
| `DELETE /proposals/{proposal}` | declines it |

- **The page of a proposal** names the token, the dataset and the change: the old and the new value of each detail, or what a deletion removes. For a share it shows the address, whether it has an account, and the end date of access now and afterwards. It says that an assistant proposed the change, and that the owner should confirm only what they asked for.
- **When more people will see the dataset,** the page also shows everything they will see: all details, versions, attachments and column names. The assistant may have changed those at once. Such a change cannot be confirmed while a file of the dataset is still uploading, importing or converting, because it would open to them unseen.
- **Invisible characters,** and ones that change the direction of reading, appear as visible marks in every text on this page, also in file and column names. They could otherwise hide private data in a change that looks harmless. They are not refused, because some languages need them.
- **`seen`** stands for the state of the dataset that the page showed: its details, its newest version whatever its status, its level, and who has access or is invited. If any of it has changed, nothing happens and the page opens again with a message.
- **Confirming** is one transaction. It locks the project, then the invitations of the dataset, then the dataset, then the proposal, which is the order of accepting an invitation and of deleting. Then it checks access as the page for the same change does, compares `seen`, and runs the same code as that page. So nothing gets in between the look and the click, and two clicks make the change once. If the change fails, the proposal keeps waiting.
- **Sharing** with an address without a confirmed account sends an invitation, as the owner's own page does.
- **Releasing** shows who can see the dataset, the note, the columns and the attachments of the version. It says so if an assistant sent the file. It cannot be confirmed if it is not known what is in the file.
- **Making public** also asks the owner to tick that they have checked the list, as the page of the dataset does. A project that keeps the dataset closed, or in which the owner may not put datasets any more, is named only on the page. The assistant is not told.
- **Deleting** asks the owner to type `delete`, as the dataset page does.
- **Someone else's proposal,** and one that no longer waits, is 404.

**What the assistant gets.** A tool that proposes says so in fixed words and gives the `proposal_id` and the link for the person. `check_proposal` gives the state alone, never a reason. The proposal of a deleted dataset is gone, so confirming a deletion looks like one that does not exist. The error says that both are possible.

**The API** does not take proposals. A token marked for AI can do there only what needs no confirming.

**Limits:** the 600 requests a minute of the API, and 30 new datasets or proposals an hour for each token.

**Tests**

- `access-tools.json` names the right of each tool, `mcp_access.rs` tries each one with a token that may only read, and `access-matrix/` gains the four routes.
- An assistant edits a private dataset at once. After the owner shares it, invites someone or agrees to a level, the same call changes nothing and gives a proposal.
- A share takes effect only after the click: until then the other person gets 404.
- Asking for a dataset that is hidden, that belongs to someone else or that does not exist gives the same answer.
- Sharing with an address that has an account, that has none and that is not confirmed gives the assistant the same answer. So does the end of a share for an address with access, with an invitation and with neither.
- A proposal does nothing when it is expired, declined, already confirmed, someone else's, or made by a token that has ended or expired. The same goes when the person no longer owns the dataset.
- The confirm route refuses an access token.
- A change to the dataset after the page was opened stops the confirmation. This is tried for the description, a new version, a new grant and a new invitation.
- A share cannot be confirmed while a second version converts.
- A share for someone who has access until a date shows that date and the new one.
- An assistant hides text in a description through the API and then proposes a share. The page shows marks where the hidden text is. The same goes for the name of a column.
- Two clicks at the same moment share once and send one invitation. Confirming while the person accepts an invitation, or while the dataset is deleted, does not deadlock.
- No answer of a tool repeats text from a dataset outside a field.

**Three pull requests:** first `create_dataset`, `prepare_upload` and `edit_dataset` for datasets that only the owner can open. Then the proposals, with their pages. `release_version` and `publish_dataset` come last.

## Step 6: questions about the data

Two pull requests: first the rows of vector files, then the values of rasters at a point.

**Rows.** `crates/tables` reads the attribute table of a layer. It knows nothing about users, like `crates/tiles`.

| API, with the right to read | MCP | Gives |
| --- | --- | --- |
| `POST /api/versions/{version}/rows` | `read_rows` | rows that fit filters, sorted if asked |
| `POST /api/versions/{version}/summary` | `summarise_rows` | number, sum, mean, lowest and highest, for all rows or for groups |

[docs/api.md](../api.md#questions-about-the-data) lists what a question may hold. A tool takes the same question beside its `dataset_id`.

- **No query language.** A question names columns and picks from fixed lists of tests and calculations. SQL would need an engine that can also read files and addresses, and rules to keep it from doing so. Here there is nothing to keep from anything.
- **Access** is that of a download: the policy decides before the question is even read. The access log counts a question as opening the dataset.
- **The page** `/versions/{version}/rows` shows the same table to people, 50 rows and 20 columns at a time, and asks in the same way.
- **Time:** the settings `question_seconds` and `questions_per_minute`. Two questions are answered at once, and others wait for as long at most. Those of one person are answered one after the other, and those of guests take one of the two places at most. The charts of what is published take turns of their own.
- **Memory:** a program that broke out of its limits in the converter could have written the file, and there are more ways to make a reader ask for gigabytes, or never end, than checks could cover. So each question gets a process of its own: the server's program, started with `answer-question`. The operating system limits its memory to 768 MiB. It gets no settings and no secrets, and the server hands it only the parts of that one table. The server ends it when the time is over. This limits what a question uses. It is no sandbox like that of the converter, which is the only place where uploaded files are opened.
- **Text from the data** stands only in fields of the answer. A refusal names the place in the question, never a column or value of the file.

**Values.** `POST /api/versions/{version}/values` and the tool `read_values` give the value of each band at a place, from the copy for the map. `crates/tiles` reads one block for it, with the limits of a map tile. The bands of a colour count as empty only together, as on the map. A tap on the map asks the same at `/versions/{version}/values/{longitude}/{latitude}`.

**Tests.** `crates/tables/tests` compares filters, orders and summaries with SQL that GDAL runs on the test files, and tries damaged files. `crates/tiles/tests/values.rs` compares values with those of `gdallocationinfo`. `app/tests/questions.rs` covers both ways in, and `app/tests/question_process.rs` tries tables that were made to use up memory and time.

## Where the code goes

- `app/src/routes/api.rs` and the handlers it needs, for the API. Rules shared with the pages move out of the page handlers instead of being copied.
- `crates/tables/`, for reading attribute tables. Pages that show a table use it too.
- `app/src/mcp/`, for the MCP server at `/mcp`. A separate service would need a second public port and a second access check. A server only inside the command line would not work from web and phone apps.
- `crates/cli/`, for the `geotrove` program, which only talks to the API.

## What to know about the libraries

Checked on 27 December 2026. Check again before each step.

- Laravel for Rust 0.7 has personal access tokens with scopes, end dates and removal (`docs/api-authentication.md` in the crate).
- `token_can` answers `true` for browser sessions and outside a request. So never use it to ask whether the visitor is an assistant: a browser would count as one. Store the kind of token separately, and treat a token of unknown kind as an assistant.
- [rmcp](https://crates.io/crates/rmcp) 3.17 is the official MCP library, under Apache 2.0, and supports the [2026-07-28 version](https://modelcontextprotocol.io/specification/2026-07-28/changelog), which has no sessions.
- [laravel-rust-mcp](https://crates.io/crates/laravel-rust-mcp) and [laravel-mcp](https://crates.io/crates/laravel-mcp) are built for older framework versions, 0.1 and 0.5. Use rmcp directly unless one supports our version by then.
- [Claude](https://claude.com/docs/connectors/building/authentication) and [ChatGPT](https://developers.openai.com/api/docs/guides/developer-mode) need OAuth to connect each person with their own account. The framework has no OAuth server. The community packages [laravel-rust-passport](https://crates.io/crates/laravel-rust-passport) and [laravel-passport](https://crates.io/crates/laravel-passport) support framework 0.5 at most. Step 5 waits until one supports our version and has passed a security review. Do not write an OAuth server for this.
- Chat apps connect from the internet. A platform reachable only inside an institute can use steps 1 to 4 without extra network setup.
- The framework's `ai` feature has agents, tools that wait for approval, and models on the institute's own server through Ollama. Step 7 uses it. With an outside provider, it sends only datasets that an outside assistant could read.
