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

People browse the catalog, look at maps and download, all at once, on a system with 2,002 public datasets. No request failed with up to 400 people. With 100 people, 95% of every kind of page and tile came within 0.6 s. With 200 people, pages took about 2 s and tiles up to 4 s. With 400, pages took up to 6 s and tiles 9 s, and the run stopped there.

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
| Requests a second | 26 | 65 | 129 | 245 | 281 | 280 |
| Received, MB a second | 25 | 51 | 84 | 152 | 177 | 151 |
| Failed requests | 0 | 0 | 0 | 0 | 0 | 0 |
| Catalog | 14 / 94 | 15 / 68 | 18 / 116 | 49 / 368 | 524 / 1,110 | 2,081 / 3,398 |
| Outlines | 18 / 45 | 16 / 78 | 21 / 176 | 56 / 267 | 423 / 707 | 1,201 / 1,992 |
| Dataset page | 11 / 32 | 10 / 40 | 13 / 51 | 51 / 239 | 1,043 / 2,080 | 4,348 / 5,713 |
| Raster tile | 21 / 40 | 21 / 53 | 28 / 109 | 103 / 589 | 1,145 / 3,640 | 3,230 / 8,765 |
| Vector tile | 21 / 63 | 21 / 75 | 27 / 99 | 72 / 263 | 702 / 2,940 | 2,770 / 8,600 |
| Download | 265 / 343 | 262 / 493 | 276 / 532 | 493 / 965 | 1,165 / 2,260 | 3,169 / 4,573 |
| Processor, all 4 cores | 14% | 25% | 44% | 76% | 82% | 87% |
| Memory of the app, MiB | 271 | 283 | 373 | 492 | 693 | 769 |
| Memory of PostgreSQL, MiB | 104 | 124 | 135 | 133 | 134 | 137 |
| Memory of the storage, MiB | 409 | 497 | 532 | 567 | 667 | 660 |

Memory is what the programs held, without the file cache. With it, the kernel's record was at most 960 MiB for the app. Runs differ by about a fifth: three runs with 200 people did 257 to 307 requests a second.

### What limits first

- **The processor.** Requests a second stop growing at about 100 to 200 people, with the 4 cores 82% to 87% busy. The load itself used 0.6 of them.
- **Database connections**, for pages. The app has 10. With 40, the median dataset page with 200 people took 0.1 to 0.2 s instead of 1.7 s, but raster tiles took longer, and there were only about 10% more requests. See [#286](https://github.com/antosubash/geotrove/issues/286).
- **Guests who share an address**, before either, if they do. About eight of them at work use up the 1,200 tiles a minute that one address may ask for. See [#287](https://github.com/antosubash/geotrove/issues/287).

### What these numbers do not tell

- There was no real server. It ran on a cloud machine with 4 virtual cores (Intel Xeon, 2.3 GHz), 16 GB of memory and a virtual disk, with release builds of `main` at a8e8f31.
- The load ran on the same machine, and took processor time from the system.
- There was no network, no web server in front and no HTTPS. Real downloads are slower, and each holds its connection much longer.
- Browsers also load scripts and styles, and keep tiles that they have seen. The load does neither.
- The maps are of two small files. A catalog of copies is not a real catalog.
- Nobody uploaded, and no file was converted, while people looked. A conversion also needs the processor.
- A step of 60 seconds does not show what happens over hours.
