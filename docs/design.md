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

**Not included**

- Desktop-style analysis in the browser; QGIS, Python and R do that.
- 3D scenes and ArcGIS migration.
- One public site that hosts data for everyone.

The project fails if a private dataset leaks, or if uploading is more work than emailing a file.

## Name

Geotrove is the chosen name. All six names below were unused on npm, crates.io and PyPI on 27 December 2026.

| Name | Idea | Watch out for |
| --- | --- | --- |
| **Geotrove** | A trove of geodata, as in “treasure trove” | “Geo” names are common |
| Layerhouse | A house for map layers | Does not say “map” at first glance |
| Mapharbor | A safe harbour where maps come and go | Spelled harbor or harbour |
| Terrafolio | A portfolio of the Earth; suits the showcase side | Says less about storing data |
| Geoatrium | An open hall with private rooms around it | Atrium is an existing biodiversity system with GIS search |
| Mapothek | From “mapoteka”, a map library in Polish and Czech | English speakers may need to hear it once |

Geokeep was dropped because an iPhone app uses it, Geovitrine because it is close to ETH Zurich’s GeoVITe, and Geothek because it is already a mapping program. GitHub, domain names and trademarks still need checking.

## Access

Every upload starts private to its owner. The owner then picks one of five levels.

| Level | Who can find it | Who can open it |
| --- | --- | --- |
| Private | Owner | Owner |
| Project | Named people and groups, including outside partners | The same people |
| Internal | Signed-in institute staff | Signed-in institute staff |
| On request | Everyone | People the owner approves |
| Public | Everyone | Everyone |

- Access given to a person or group can have an end date.
- A dataset can switch to public on a set date, for example when a paper appears.
- People who cannot find a dataset get “not found”, never “no permission”, so its existence stays hidden.
- Roles are viewer, editor and owner. Administrators manage accounts, and the log records it if they open private data.
- Staff sign in with the institute account; outside partners join by invitation. Everyone confirms their email address before they can own or receive data.

## Architecture

Only one program faces the outside: the Laravel app. It decides who may open a dataset and also serves the tiles, uploads and downloads, so every request passes the same access check.

```mermaid
flowchart TB
  users["Browser, later QGIS, Python, R"]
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
- **Tile drawing** is a separate library that knows nothing about users. It runs inside the app with a limit on how many tiles are drawn at once, so pages stay fast. If map traffic outgrows one app, several copies can run side by side.
- **The converter** opens files that strangers may have made, so it has no network and no storage credentials, and each conversion sees only its own files.
- **Martin** is not needed at first, because vector tiles come from PMTiles files. It can be added later as a library for tiles straight from PostGIS.
- **GDAL** is the one part not written in Rust. It reads far more formats, and has decades more use, than the Rust alternatives.
- **MapLibre** draws the maps in the browser, inside React pages that Laravel serves through Inertia.
- **Laravel for Rust** is in beta: it was announced on 1 December 2026, and versions before 1.0 may break things. The project pins an exact version and upgrades in pull requests of their own.

## Large rasters and vectors

The platform keeps the original file untouched and makes a map-ready copy. The largest files at the institute are 100 to 300 GB, and the design allows for them.

**For now, a file may be at most 1 GB.** The server setting `UPLOAD_MAX_BYTES` holds the limit, so raising it needs no code change. Before it is raised, the large-file run in the build plan is repeated at the new size.

1. The browser or a command-line tool uploads in pieces and resumes after a dropped connection.
2. A worker checks the file in an isolated container with no network access.
3. The worker converts it, as in the table below.
4. The owner sees a preview, fills in the missing metadata and picks an access level.

|  | Rasters | Vectors |
| --- | --- | --- |
| Accepted first | GeoTIFF | GeoPackage, Shapefile, GeoParquet, GeoJSON, CSV with coordinates |
| Map-ready copy | Cloud-Optimized GeoTIFF with overviews, reprojected by GDAL to the web map grid | PMTiles for the map, GeoParquet for the attribute table |
| Drawn by | Own Rust code on the async-tiff library | The pmtiles Rust library |
| Styling | Colour ramp, value range, class colours, no-data | Colour by attribute, labels, popups |
| Main risk | The drawing code is new, so its values are checked against GDAL | The Rust tile builder is young and untested at 300 GB |

Martin cannot draw the rasters: its [raster support](https://maplibre.org/martin/sources-cog-files/) covers 8-bit images only, while most scientific rasters use 16-bit or decimal values.

Vector tiles are built with tippecanoe-rs, a Rust port of tippecanoe that works from temporary disk. Faster tools such as manby hold every feature in memory, which rules them out for the largest files. The original C++ tippecanoe takes the same commands and is the fallback. If the raster code proves too slow to finish, TiTiler (Python) can stand in behind the same permission check.

Map copies can roughly double storage, so budget for twice the size of the originals. The worker also needs fast temporary disk to convert a file: small tests used 2.4 to 6.1 times the size of the source, so plan at least 3 TB for files of 300 GB. A strongly compressed file can need more; the platform then says so instead of filling the disk. NetCDF comes in release 2, with a time slider.

## Data model and screens

A dataset belongs to a project and has numbered versions. A published version never changes; a correction creates a new one.

| Record | Holds |
| --- | --- |
| Project | Name, members, program |
| Dataset | Title, description, licence, owner, access level, keywords |
| Version | Number, files, map-ready copies, change note, DOI when issued |
| File | Name, size, checksum, format |
| Grant | Person or group, role, end date |
| Log entry | Who, what, which dataset, when |

Release 1 has six screens:

- **Catalog:** search by word, place, time and type, with a map of dataset outlines.
- **Dataset page:** a large map first, then description, citation, files and versions.
- **Upload:** drop a file, watch the conversion, complete the details.
- **Style editor:** colours, value range, labels and popups, saved as the default view.
- **Sharing:** the five access levels, people, end dates and the access log.
- **Administration:** accounts, groups, storage use and failed conversions.

## Approaches

The platform is a new application in Rust, built on Laravel for Rust, taking its feature list from InvenioRDM and GeoLens.

| Approach | Gains | Costs |
| --- | --- | --- |
| **New app on Laravel for Rust (chosen)** | Full control of design, access rules and direction; one language | The most work, including security for private data; a framework still in beta |
| Extend [GeoLens](https://github.com/geolens-io/geolens) | Catalog, maps and permissions already exist | Tied to a young project; Python, not Rust |
| Extend InvenioRDM | DOIs, versions and archiving already exist | Almost all map features would be new |

GeoLens uses the Apache 2.0 licence, so its design can be studied and its code reused with attribution.

## Releases

Work starts with a thin slice that tests the riskiest parts: one large raster and one large vector file, each uploaded, kept private, shared with one colleague and viewed on a map.

| Release | Adds | Done when |
| --- | --- | --- |
| 0. Thin slice | Upload, conversion, access checks, basic map | A colleague with access sees both maps, and one without access gets “not found” |
| 1. Usable | The six screens, institute sign-in, Zenodo import | One group keeps its real public data here |
| 2. Trusted repository | DOIs, access requests, review before publishing, usage statistics, NetCDF, STAC and OGC access for QGIS | Private data moves in, and a paper cites a dataset here |
| 3. Showcase | Multi-layer maps, stories, dashboards, embeds, AI-drafted metadata | A project presents its results from the platform |

## Security and AI-written code

AI writes most of the code, so tests and human review carry the trust. Real private data stays out until both checks below pass.

- **Permission tests:** every address in the app is tried as each type of user, for each access level. The build fails if one is missing.
- **Outside review:** a person with security experience reviews sign-in, access checks, uploads, conversion and downloads.

Other rules:

- Raster values shown on the map are compared with GDAL’s results for the same points.
- Backups are restored on a test server on a schedule, not only taken.
- Every download of non-public data is logged.

## Open decisions

- [ ] Name: is Geotrove free on GitHub, as a domain and as a trademark?
- [ ] Total storage: how much data is there altogether?
- [ ] Licensed data: most private data is licensed. Signed terms before access are left out for now; revisit before release 2.
- [ ] Hosting: institute servers or a cloud provider?
- [ ] DOIs: can the library issue them through DataCite?
- [ ] Upkeep: who maintains the platform after the first year?
- [ ] Licence: Apache 2.0 is proposed because other institutes can adopt it easily.

## Sources

- [Martin: raster file sources](https://maplibre.org/martin/sources-cog-files/)
- [Laravel for Rust: installation and beta notice](https://laravel.com/rust/docs/installation)
- [GeoLens README](https://raw.githubusercontent.com/geolens-io/geolens/HEAD/README.md)
