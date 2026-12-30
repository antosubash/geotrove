# Geotrove design

27 December 2026

An open-source platform where a research institute keeps, controls and shows all its public and private GIS data in one place. All server code is Rust: one [Laravel for Rust](https://github.com/laravel/rust) app manages people and rules, and moves and draws the data. “Laravel” below always means Laravel for Rust, not the PHP framework.

## Purpose and scope

Research institutes often publish data on Zenodo, where it is safe but hard to explore, and keep private data elsewhere. This platform replaces that split with one home for both. It starts as an independent experiment, tested with public or sample data only.

**Goals**

- Every dataset has one page, with a live map, description, citation and download.
- Owners decide who can find and who can open each dataset.
- Large rasters and vectors open quickly without downloading the whole file.
- Any institute can run it on its own servers.
- An AI assistant can work with the data for its user, and never gets more access than they have.

**Not included**

- Desktop-style analysis in the browser; QGIS, Python and R do that.
- 3D scenes and ArcGIS migration.
- One public site that hosts data for everyone.

The project fails if a private dataset leaks, or if uploading is more work than emailing a file.

## Access

Every upload starts private to its owner. The owner then picks one of five levels. “On request” is a switch that goes with each of the first three: everyone finds the dataset, and whoever could open it still can. People ask for access on its page, with a reason, and accept the terms if the owner has written any. Without an account, they give a name and an email address, and get an invitation there if the owner agrees. The owner grants that, if they like until a day, or refuses it.

| Level | Who can find it | Who can open it |
| --- | --- | --- |
| Private | Owner | Owner |
| Project | Named people and groups, including outside partners | The same people |
| Internal | Signed-in institute staff | Signed-in institute staff |
| On request | Everyone | People the owner approves |
| Public | Everyone | Everyone |

- Access given to a person or group can have an end date.
- An institute can have someone look first at what goes to everyone. Once the setting `reviewers` names a group, a dataset becomes public or can be found by everyone, now or on a day, only after a member of that group has approved it. The same holds for each new version of such a dataset, also while its project keeps it from everyone. The owner sends it to them; until one of them decides, they see the dataset in the browser. Administrators never review, because they choose who is in a group. What was open before the setting stays open. Maps, stories and dashboards go the same way: the group reads the draft as a guest would, and an approval publishes only the parts that the reviewer saw.
- Whoever only finds a dataset reads its title, description and other details, and the number, date and size of each released version. They see no map, outline, file name or column name, and a search by area leaves it out, because the place itself can be the secret.
- A dataset can switch to public on a set date, for example when a paper appears.
- People who cannot find a dataset get “not found”, never “no permission”, so its existence stays hidden.
- Roles are viewer, editor and owner. An editor can change details and style, and upload and release versions. Only the owner shares, publishes, withdraws and deletes.
- Only invited people and institute staff get an account, unless an administrator opens registration to everyone.
- Administrators manage accounts and groups, can give a dataset to a new owner but not to themselves, and see no private data by default. They can open a dataset for one hour with a reason, and look at single photos that were reported. The log records both, and the owner sees it.
- People get an email when someone shares a dataset with their account, and owners when a file is ready or has failed, or when someone asks for access, who then gets one with the answer. Those who check a collection of photos get one when a photo is reported. The email can name the dataset, so access is checked when it is sent, not when it is queued. Each person can turn these emails off. Sharing with a group sends none, and neither does a project. An email can get lost if the server stops in the moment after the change, and is then not sent again, but one about reports is made up for a day later.
- An owner can withdraw a version or delete a dataset. This counts from the next request on.
  - **Withdrawing can be undone** and changes no file. The page says when and why to those who could already see it. No older version takes its place, because it may have the same fault, but each one keeps its own page. The owner still gets the file.
  - **Deleting is final,** so the owner types `delete` first. The rows go at once, and the files right after. A list of what was deleted stays, so that files are removed even if the storage fails at that moment, and so that restoring a backup does not bring the data back.
- Staff sign in with the institute account. Only that, with the staff mark of the institute's system, or an administrator's command on the server makes someone staff, never the email address. Outside partners join by invitation. Everyone confirms their email address before they can own or receive data. People close their own account once they own no dataset or project. What they published in projects of others goes to the owners of those projects. The access log keeps its lines, without their name. Administrators can require two-step sign-in of everyone who has a password. Access tokens of people who have not set it up then wait too, because a token that was made with the password alone would be a way around it.

## AI assistants, scripts and the command line

People can also use the platform through a JSON API, a command-line program and an MCP server, the standard way for AI assistants to use other software. All three are part of the app or call it, and use the same access check as the pages. Other programs also find datasets by place and time through [STAC](api.md#find-datasets-with-stac), which is part of the API, and QGIS [shows the maps](api.md#show-maps-in-qgis) through WMTS and vector tiles. The same programs read the shapes of a vector file with its attributes through [OGC API Features](api.md#open-vector-files-with-ogc-api-features), also part of the API. The [build plan](plans/ai-access.md) has the steps.

What an outside assistant reads goes to the company that runs it. So a person's own access is not enough for data that is not public:

- **Owners decide.** An assistant can read public datasets, and others only if the owner has turned on “AI assistants may read this”. The setting always starts off, and only the owner can change it, in the browser. Otherwise the assistant gets “not found”.
- **An assistant may read, upload and edit on its own.** Sharing, publishing and deleting wait until the person confirms them in the browser, because text inside a dataset can hold instructions meant to trick an assistant. So does any change to a dataset that others can find or open, now or from a set date, since it could carry private data to them. A file that it uploads there waits until the person releases it.
- **Every token and connection has limits.** It is read-only or read-and-write, has an end date, and can be ended at once.
- **Questions, not a query language.** Assistants and scripts can filter, sort and sum up the rows of a vector file or a table, and read the values of a raster at a place. They pick from fixed lists, so a question cannot reach another file or the network. Settings limit how many there are and how long each may take. People read a raster's values with a tap on the map.
- **AI features inside the app are off by default.** The institute picks the provider, or runs a model on its own server. An outside provider gets only what an outside assistant could read, and never rows or values. A model drafts the title, the description and the keywords of a dataset, and a person accepts or rejects each. It also turns a question about the catalog into its filters.

The platform cannot always tell a person from an agent. Everything that comes through MCP counts as an assistant, and so does a token marked “for an AI assistant”. An agent that uses the command line with an ordinary token, or controls the person's own browser, looks like that person.

## Architecture

Only one program faces the outside: the Laravel app. It decides who may open a dataset and also serves the tiles, uploads and downloads, so every request passes the same access check.

```mermaid
flowchart TB
  users["Browser, later QGIS, Python, R,<br/>command line, AI assistants"]
  app["Laravel app<br/>accounts, permissions, pages<br/>tiles, uploads, downloads"]
  subgraph internal["Internal network: not reachable from outside"]
    db[("PostgreSQL + PostGIS")]
    worker["Queue worker<br/>moves files to and from scratch"]
    storage[("File storage (S3)<br/>originals, map-ready copies")]
  end
  subgraph offline["No network"]
    convert["Converter<br/>GDAL, tippecanoe-rs"]
  end
  users --> app
  app --> db
  app <--> storage
  app -->|"conversion jobs"| worker
  worker <--> storage
  worker <-->|"scratch disk"| convert
```

- **Access is checked on every request,** also for each tile and each part of a download. Removing someone’s access therefore takes effect at once. What a person has already downloaded stays with them.
- **Rows in other formats:** a layer of a vector file can also be downloaded as CSV, and as GeoJSON if its shapes are longitude and latitude on WGS 84. It is written from the stored attribute table while it is downloaded, under the same access rule as the file, in a process of its own with limited memory. Only a few are written at once, at most one for each account, token or, for guests, network, and one place is kept from guests. A download that is taken too slowly ends. Two guests who read just fast enough can still keep other guests waiting. The setting `export_seconds` holds how long one may take.
- **Imports from Zenodo** are the only downloads that a user can cause. For an import, the app and the import worker talk to `zenodo.org` alone, over HTTPS and at public addresses. A redirect or a link to anywhere else is refused, so an import cannot reach the internal network.
- **The AI provider** is the only other service that a page makes the app talk to, besides the institute's sign-in and the mail server. The app asks it only when someone wants a draft or asks the catalog a question, waits at most a minute, and gives the model no tools. Which provider that is, and whether its server belongs to the institute, only the command on the server can set.
- **Tile drawing** is a separate library that knows nothing about users. It runs inside the app with a limit on how many tiles are drawn at once, so pages stay fast. If map traffic outgrows one app, several copies can run side by side.
- **The converter** opens files that strangers may have made, so it has no network and no storage credentials, and each conversion sees only its own files. Each job runs in a bubblewrap sandbox inside the converter's container, with a system call filter that stops it from making namespaces of its own. For this, the container gets a few more system calls than Docker allows by default, listed at the end of `services/convert/seccomp.json`, and runs without Docker's AppArmor profile, because that forbids mounting. It has no root rights and none of Docker's default capabilities. The server must let ordinary programs create user namespaces, which recent Ubuntu versions block by default.
- **Martin** is not needed at first, because vector tiles come from PMTiles files. It can be added later as a library for tiles straight from PostGIS.
- **GDAL** is the one part not written in Rust. It reads far more formats, and has decades more use, than the Rust alternatives.
- **Settings** that can change while the system runs are application-wide feature flags of Laravel, which keeps them in the database and reads them again for every request and job. A command on the server changes them. Administrators can also change those on a page that cannot open private data. Where email goes and how the institute signs people in stay with the command: whoever changes them could get into any account. So does the AI provider, because the titles of private datasets can go there. Environment variables hold only what the system needs to start.
- **MapLibre** draws the maps in the browser, inside React pages that Laravel serves through Inertia. The default background is an outline of the countries that comes with the app, so no outside service learns which place someone looks at. Readers can switch to a dark outline, or opt in to external basemaps (OpenStreetMap, satellite or terrain) on a dataset map.
- **Laravel for Rust** is in beta: it was announced on 1 December 2026, and versions before 1.0 may break things. The project pins an exact version and upgrades in pull requests of their own.

## Large rasters and vectors

The platform keeps the original file untouched and makes a map-ready copy. The design allows for files of up to 300 GB.

**For now, a file may be at most 1 GB.** The setting `upload_limit` holds the limit, so raising it needs neither a code change nor a restart. Before it is raised, the large-file run in the build plan is repeated at the new size.

**Each person can have a storage limit.** The setting `storage_limit` holds the one for everyone, and administrators can give single accounts another. Without a setting there is no limit. Files are refused before they are sent, whichever way they come. An upload or import that is still running counts in full, so that several at once cannot pass the limit together. The files of a dataset count for its owner, also when an editor uploads them; the editor learns only that there is no room. Whoever may upload can give up an upload that was left. Map copies and the photos of an archive count once they are made, and can take a person over the limit, because their size is not known before.

1. The browser or a command-line tool uploads in pieces and resumes after a dropped connection.
2. A worker checks the file in an isolated container with no network access.
3. The worker converts it, as in the table below.
4. The owner sees a preview, fills in the missing metadata and picks an access level.

|  | Rasters | Vectors |
| --- | --- | --- |
| Accepted first | GeoTIFF, NetCDF | GeoPackage, Shapefile, GeoParquet, GeoJSON, CSV, Parquet, Excel and OpenDocument. CSV and Parquet without places, and spreadsheets, become [tables](plans/tables.md), with rows and no map |
| Map-ready copy | Cloud-Optimized GeoTIFF with overviews, reprojected by GDAL to the web map grid | PMTiles for the map, GeoParquet for the attribute table, FlatGeobuf in longitude and latitude to search shapes by area |
| Drawn by | Own Rust code on the async-tiff library | The pmtiles Rust library |
| Styling | Colour ramp, value range, class colours, no-data | Colour by attribute, labels, popups |
| Main risk | The drawing code is new, so its values are checked against GDAL | The Rust tile builder is young and untested at 300 GB |

Martin cannot draw the rasters: its [raster support](https://maplibre.org/martin/sources-cog-files/) covers 8-bit images only, while most scientific rasters use 16-bit or decimal values.

Vector tiles are built with tippecanoe-rs, a Rust port of tippecanoe that works from temporary disk. Faster tools such as manby hold every feature in memory, which rules them out for the largest files. The original C++ tippecanoe takes the same commands and is the fallback. If the raster code proves too slow to finish, TiTiler (Python) can stand in behind the same permission check.

Map copies can roughly double storage, so budget for twice the size of the originals. The worker also needs fast temporary disk to convert a file: small tests used 2.4 to 6.1 times the size of the source, so plan at least 3 TB for files of 300 GB. A strongly compressed file can need more; the platform then says so instead of filling the disk. Of a NetCDF file, each variable and time step is a map of its own. The page chooses one with a list and a time slider that plays, and each variable has a style of its own.

## Image collections

A dataset can also be a collection of images, such as photos from a survey or Flickr. Others see only copies in which faces, number plates and hidden file data are removed, and which a person has checked, the owner or an editor. In a public collection, everyone sees only photos with a licence that lets others use them. Everyone who can see an image can report it, also without an account. One public address shows all public images on any map.

Two rules differ from other datasets. A collection can lose an image when someone objects, and originals are deleted 30 days after the check unless the owner keeps them. The [build plan](plans/image-collections.md) has the steps.

## Maps, stories and dashboards

This is release 3. The rules for who sees what, and publishing, are built. The editors are not yet. The [build plan](plans/release-3.md) has the rules and the steps.

A project presents its results as maps with several datasets, as stories whose map changes with the text, and as dashboards with numbers and charts. These three are one record, a **presentation**. Its author works on a draft and publishes it in a project, and whoever may open the project then sees it.

- **A presentation never opens a dataset.** Each reader gets only the layers, numbers and photos that they could open without it. What they may not open is left out without a word, so that its existence stays hidden. Before publishing, the author sees what others will miss.
- **It keeps the versions that its author chose,** so that a text still fits its numbers.
- **A chart asks its file once.** The answer is kept with the version, and access is checked before it is read. Of the two questions that run at the same time, charts take one at most, and those of one author wait for each other, so a popular page does not stop everyone else's.
- **Other websites** can show what everyone may see, and nothing else, also to someone who is signed in.
- **An assistant prepares drafts,** and only a person publishes them.
- **Review:** an institute that has someone look first at what goes to everyone has them look at presentations too.

## Data model and screens

A dataset can belong to a project and has numbered versions. The project can narrow who sees a dataset, but never opens it further than its owner agreed. A published version never changes; a correction creates a new one, which others see once an owner or editor releases it.

| Record | Holds |
| --- | --- |
| Project | Name, members, program |
| Dataset | Title, description, licence, owner, access level, keywords, authors, time covered, source address and DOI, whether AI assistants may read it |
| Version | Number, files, map-ready copies, change note |
| File | Name, size, checksum, format |
| Grant | Person or group, role, end date |
| Presentation (release 3) | Kind, author, project, draft, published content |
| Log entry | Who, what, which dataset, when, through which connection |

The pages get a new look, in which the map fills the screen and the rest lies over it or beside it. The [plan](plans/new-look.md) has its designs and steps.

Release 1 has six screens:

- **Catalog:** search by word, place, time, type, keyword and licence, in a chosen order, with a map of dataset outlines.
- **Dataset page:** a large map first, then description, citation, files and versions.
- **Upload:** drop a file, watch the conversion, complete the details.
- **Style editor:** colours, value range, labels and popups, saved as the default view.
- **Sharing:** the access levels, people, end dates and the access log.
- **Usage:** how often a dataset was opened and downloaded in each month, counted each night from the access log, without names. Everyone sees the totals of a public dataset, its owner sees each month, and administrators see the whole system.
- **Administration:** accounts, groups, storage use, failed conversions and warnings about faults: a nearly full disk, a failed or missing backup, stuck or failing conversions and emails that cannot be sent. Administrators get an email too, except about email.

## Languages

Pages and emails are written in English and translated into German. A person's choice counts, then the language that the institute set, which is English until it sets another. The browser's language is not read, so that an institute decides what a visitor sees first. The API, the command line and the MCP server stay in English, because programs read them. [translations.md](translations.md) says how texts are written.

## Releases

The build plans are [thin-slice.md](plans/thin-slice.md) for release 0, [release-1.md](plans/release-1.md) for release 1, [release-2.md](plans/release-2.md) for release 2 and [release-3.md](plans/release-3.md) for release 3.

Work starts with a thin slice that tests the riskiest parts: one large raster and one large vector file, each uploaded, kept private, shared with one colleague and viewed on a map.

| Release | Adds | Done when |
| --- | --- | --- |
| 0. Thin slice | Upload, conversion, access checks, basic map | A colleague with access sees both maps, and one without access gets “not found” |
| 1. Usable | The six screens, institute sign-in, Zenodo import, access tokens, API, command line, MCP server | One group keeps its real public data here |
| 2. Trusted repository | Access requests, review before publishing, usage statistics, NetCDF, STAC and OGC access for QGIS | Private data moves in, and a paper cites a dataset here |
| 3. Showcase | Multi-layer maps, stories, dashboards, embeds, AI-drafted metadata | A project presents its results from the platform |

## Security and AI-written code

AI writes most of the code, so tests and human review carry the trust. Real private data stays out until both checks below pass.

- **Permission tests:** every address in the app, and every tool of the MCP server, is tried as each type of user, for each access level. The build fails if one is missing.
- **Outside review:** a person with security experience reviews sign-in, access checks, uploads, conversion and downloads.

Other rules:

- Raster values shown on the map are compared with GDAL’s results for the same points.
- Backups are restored on a test server on a schedule, not only taken.
- Every download of non-public data is logged. For now, log entries are kept without a time limit, although they hold names. The privacy page tells people so, and the institute adds its own text there.

## Open decisions

- [ ] Name: is Geotrove free on GitHub, as a domain and as a trademark?
- [ ] Total storage: how much data is there altogether?
- [ ] Licensed data: should people sign terms before they get access? The [release 2 plan](plans/release-2.md) proposes a text that people accept when they ask, and no signed documents.
- [ ] Hosting: institute servers or a cloud provider?
- [x] DOIs: none of our own. A version is cited by its address here, and by the DOI of its source if it has one.
- [ ] Upkeep: who maintains the platform after the first year?
- [x] Licence: Apache 2.0, because other institutes can adopt it easily.

## Sources

- [Martin: raster file sources](https://maplibre.org/martin/sources-cog-files/)
- [Laravel for Rust: installation and beta notice](https://laravel.com/rust/docs/installation)
