# Results with large files

## The whole system, 27 December 2026

Both files went through a running `docker compose up` system: upload, conversion, map tiles and download. All four conditions of the plan's Task 10 were met.

| Condition | Result |
| --- | --- |
| Both files reach `ready` | yes |
| The downloaded originals equal the uploaded ones | yes, by SHA-256 |
| The app stays under 500 MB of memory | 272 MiB at most, with the file cache |
| 95% of tiles arrive within 1 second | 31 ms for the raster, 66 ms for the vector file |

To repeat it, on a system of its own (the run restarts services and leaves its account and datasets behind):

```sh
bash tests/e2e/large/make.sh 1
docker compose up -d --build --wait
bash tests/e2e/large/run.sh large-files
```

It ran on a cloud machine with 4 virtual cores (Intel Xeon, 2.3 GHz), 16 GB of memory and a virtual disk, with release builds and the settings from `docker-compose.yml`. Everything, the client too, was on that one machine, so the times of upload and download leave out the network.

| | Raster | GeoPackage |
| --- | --- | --- |
| Contents | 20,361 × 12,216 float32 | 1,062,961 polygons |
| Size | 995 MB | 963 MB |
| Upload, stopped halfway and continued | 11.7 s, then 1.8 s | 13.5 s, then 3.0 s |
| Conversion, from the last part to `ready` | 40 s | 234 s |
| Reserved for converting, beyond the original | 4.1 GB | 9.6 GB |
| Most scratch space used | 2.3 GB | 2.1 GB |
| 200 requests for tiles at random places, 6 at once: median | 20 ms | 22 ms |
| 95% within | 31 ms | 66 ms |
| Slowest | 58 ms | 124 ms |
| Largest tile, as sent | 98 KiB | 459 KiB |
| Download, stopped halfway and continued | 2.1 s | 3.0 s |

Most memory of each service, without and with the file cache. The system can take the file cache back when something else needs the memory.

| Service | Raster | with cache | GeoPackage | with cache |
| --- | --- | --- | --- | --- |
| app | 255 MiB | 272 MiB | 133 MiB | 166 MiB |
| worker | 18 MiB | 23 MiB | 18 MiB | 22 MiB |
| convert-worker | 76 MiB | 1,061 MiB | 75 MiB | 1,025 MiB |
| convert | 1,389 MiB | 2,642 MiB | 765 MiB | 1,494 MiB |
| db | 29 MiB | 64 MiB | 31 MiB | 70 MiB |
| storage | 672 MiB | 2,377 MiB | 728 MiB | 1,043 MiB |

- The scratch space and the memory without cache are sampled every 0.2 seconds, so a shorter peak can be missed. The memory with cache is the kernel's own record since the service started, which was just before each file.
- The converter and the storage use the most memory. The storage keeps each original and its map-ready copy.
- The vector map leaves out shapes below zoom level 7, and the page says to zoom in. Its tiles may be up to 5 MB, because the usual limit of 500 kB did not fit the data. Tile sizes are those sent, compressed.
- The lower zoom levels have few tiles, so some of the 200 requests ask for the same one again.

Also checked by hand in Chromium, with the vector file and a raster a little smaller (973 MB): the pages' upload form, left halfway by reloading the page and continued by choosing the file again; the page changing to the download by itself; both maps, with no failed tile; and the download, equal to the file. No errors in the pages. A download stopped halfway was tried with range requests only, not with a browser's own "resume".

## Conversion, 27 December 2026

The files come from an earlier `tests/e2e/large/make.sh`, whose raster was in tiles and just over 1 GB. The queue job fetched each from the storage, had it converted and stored the result. This ran on a machine with 4 cores, 16 GB of memory and an SSD, with the converter's image (GDAL 3.12.2, tippecanoe-rs 2.83.1), the settings from `docker-compose.yml`, and release builds.

| | Raster, 0.1 GB | GeoPackage, 0.1 GB | Raster, 1 GB | GeoPackage, 1 GB |
| --- | --- | --- | --- | --- |
| Contents | 6,454 × 3,872 float32 | 116,964 polygons | 20,412 × 12,247 float32 | 1,062,961 polygons |
| Size | 109 MB | 105 MB | 1,007 MB | 963 MB |
| Time, all in all | 5 s | 31 s | 33 s | 197 s |
| Map-ready file | 71 MB | 39 MB | 744 MB | 153 MB |
| Most scratch space used | 0.20 GB | 0.24 GB | 2.2 GB | 2.1 GB |
| Scratch space reserved | 0.37 GB | 1.2 GB | 5.1 GB | 10.6 GB |
| Most memory, converter | 457 MiB | 322 MiB | 1,809 MiB | 753 MiB |
| Most memory, worker | 72 MiB | 83 MiB | 94 MiB | 91 MiB |

- The worker's memory does not grow with the file.
- The converter's memory includes files that the system keeps in memory only while nothing else needs it.
- The job reserves far more than these files need, above all for the GeoPackage. The estimate stays as it is, because other files needed up to 6.1 times their size, and a full disk would harm the database and the storage. Look at it again before raising the limit.

## Attribute tables

Measured on 27 December 2026 with 1.5 million points and six columns. The tables are written after the map, when its temporary files are gone, so they need less room than the map did. The space set aside for vectors stays as it was.

| Upload | Size | Announced | Peak of `work/` | Peak while writing tables |
| --- | --- | --- | --- | --- |
| CSV | 187 MB | 937 MB | 714 MB | 246 MB |
| GeoPackage | 305 MB | 1.5 GB | 587 MB | 380 MB |
| Zipped Shapefile | 74 MB | 2.7 GB | 593 MB | 380 MB |

## Many people at once, 28 December 2026

People browse the catalog, look at maps and download, all at once, on a system with 2,002 public datasets. No request failed with up to 400 people. With 100 people, 95% of the pages and tiles of each kind came within 0.6 s. With 200, 95% came within 2.6 s for pages and 3.2 s for tiles. With 400, those were 6.3 s and 9.4 s, and the run stopped there.

To repeat it, on a system of its own, never on one that others use (it adds accounts and public datasets that stay):

```sh
bash tests/e2e/large/make.sh 0.1
echo 'TRUSTED_PROXIES=*' >>.env
docker compose up -d --build --wait
bash tests/e2e/large/load.sh large-files
```

### What one person does

A visit opens the catalog, half the time with a search word, and its outlines. It then opens one of two datasets with a map, asks for 12 tiles, 6 at once, pauses, and asks for 12 more. One visit in ten ends with a download of the whole file, 96 or 98 MB. Pauses last 1 to 5 seconds. Three in ten people are signed in, each to their own account. Guests each seem to have their own address. Each step lasts 60 seconds, plus the time to finish what was started.

The two datasets with files are a 98 MB float32 raster and a 96 MB GeoPackage of polygons. The other 2,000 are copies of their rows, so that the catalog has many to search.

### Numbers

Response times in milliseconds, median and 95th percentile. A download is the whole file.

| People | 10 | 25 | 50 | 100 | 200 | 400 |
| --- | --- | --- | --- | --- | --- | --- |
| Requests a second | 28 | 71 | 142 | 268 | 279 | 290 |
| Received, MB a second | 9 | 33 | 78 | 158 | 159 | 142 |
| Failed requests | 0 | 0 | 0 | 0 | 0 | 0 |
| Catalog | 11 / 37 | 12 / 39 | 14 / 55 | 31 / 129 | 860 / 1,416 | 2,165 / 3,511 |
| Outlines | 14 / 36 | 16 / 32 | 17 / 54 | 37 / 117 | 537 / 944 | 1,300 / 2,268 |
| Dataset page | 10 / 22 | 10 / 43 | 10 / 47 | 42 / 275 | 1,642 / 2,590 | 4,861 / 6,293 |
| Raster tile | 18 / 33 | 21 / 67 | 25 / 102 | 97 / 588 | 1,100 / 3,196 | 2,865 / 9,352 |
| Vector tile | 19 / 50 | 21 / 68 | 26 / 97 | 73 / 285 | 1,013 / 3,003 | 2,623 / 7,972 |
| Download | 221 / 221 | 323 / 541 | 305 / 574 | 531 / 982 | 1,489 / 2,353 | 3,115 / 4,191 |
| Processor, all 4 cores | 11% | 24% | 45% | 79% | 92% | 94% |
| Memory of the app, MiB | 252 | 272 | 341 | 425 | 553 | 632 |
| Memory of PostgreSQL, MiB | 102 | 126 | 134 | 136 | 136 | 136 |
| Memory of the storage, MiB | 383 | 486 | 496 | 540 | 586 | 639 |

Only one visit in the step with 10 people ended with a download, so its download time is that one, and it received less. Requests a second count what ended within the 60 seconds. Memory is what the programs held by themselves, without the file cache and without the memory that PostgreSQL's processes share. With those, the kernel's records over the whole run were at most 802 MiB for the app, 258 MiB for PostgreSQL and 855 MiB for the storage. Runs differ: three runs with 200 people did 279 to 308 requests a second.

### What limits first

- **The processor.** Requests a second stop growing at about 100 to 200 people, with the 4 cores 92% to 94% busy. The load itself used 0.7 of them.
- **Database connections**, for pages. The app has 10. In two runs each with 200 people, 40 connections brought the median dataset page from 1.4 s to 0.1 s, and the median vector tile from 0.8 to 0.9 s to 0.1 s. Raster tiles went from 1 s to about 3 to 4 s, and requests a second stayed about the same. See [#286](https://github.com/antosubash/geotrove/issues/286).
- **Guests who share an address**, before either, if they do. About eight of them at work use up the 1,200 tiles a minute that one address may ask for. In an early run with all guests on one address, the limit raised far up and 400 people, 269 tile requests of 18,642 failed with status 500. See [#287](https://github.com/antosubash/geotrove/issues/287).

Since then the limit is 6,000 tiles a minute, and requests from one address are counted one after the other, so they no longer fail. On the same machine one address got about 900 tile requests a second counted, where it got 600 to 800 before, and the slowest 5% of 2,000 requests at once took 2 to 3 s instead of 7 s.

### What these numbers do not tell

- There was no real server. It ran on a cloud machine with 4 virtual cores (Intel Xeon, 2.3 GHz), 16 GB of memory and a virtual disk, with release builds of `main` at a8e8f31.
- The load ran on the same machine, and took processor time from the system.
- There was no network, no web server in front and no HTTPS. Real downloads are slower, and each holds its connection much longer.
- Browsers also load scripts and styles, and keep tiles that they have seen. The load does neither.
- The maps are of two small files. A catalog of copies is not a real catalog.
- Nobody uploaded, and no file was converted, while people looked. A conversion also needs the processor.
- A step of 60 seconds does not show what happens over hours.
