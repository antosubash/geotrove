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

People browse the catalog, look at maps and download, all at once, on a system with 2,002 public datasets, with the app's default of 20 database connections. No request failed with up to 400 people. With 100 people, 95% of the pages and tiles of each kind came within 0.4 s. With 200, 95% came within about 1 s for pages and vector tiles, over three runs, and raster tiles within 5 s or so. With 400, those were 2.7 s for pages, 6.2 s for vector tiles and 17 s for raster tiles.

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
| Requests a second | 28 | 71 | 143 | 279 | 329 | 334 |
| Received, MB a second | 9 | 33 | 78 | 166 | 203 | 170 |
| Failed requests | 0 | 0 | 0 | 0 | 0 | 0 |
| Catalog | 11 / 39 | 10 / 32 | 12 / 47 | 23 / 85 | 50 / 146 | 182 / 823 |
| Outlines | 14 / 28 | 13 / 35 | 14 / 51 | 25 / 77 | 55 / 129 | 145 / 571 |
| Dataset page | 10 / 21 | 9 / 30 | 10 / 46 | 21 / 95 | 75 / 308 | 569 / 2,731 |
| Raster tile | 17 / 30 | 18 / 46 | 22 / 107 | 49 / 361 | 3,192 / 5,072 | 9,031 / 17,223 |
| Vector tile | 18 / 46 | 17 / 52 | 22 / 92 | 43 / 166 | 107 / 432 | 584 / 6,234 |
| Download | 202 / 202 | 252 / 536 | 288 / 547 | 363 / 871 | 523 / 1,079 | 766 / 2,580 |
| Processor, all 4 cores | 11% | 21% | 40% | 75% | 92% | 95% |
| Memory of the app, MiB | 217 | 271 | 335 | 515 | 601 | 923 |
| Memory of PostgreSQL, MiB | 122 | 164 | 238 | 252 | 255 | 254 |
| Memory of the storage, MiB | 457 | 501 | 523 | 584 | 622 | 693 |

Only one visit in the step with 10 people ended with a download, so its download time is that one, and it received less. Requests a second count what ended within the 60 seconds. Memory is what the programs held by themselves, without the file cache and without the memory that PostgreSQL's processes share. With those, the kernel's records over the whole run were at most 1,136 MiB for the app, 416 MiB for PostgreSQL and 1,009 MiB for the storage, with the 800 people below. Runs differ a lot: two runs with 400 people and 20 connections did 334 and 437 requests a second.

With 800 people, Docker's forwarding of the port on this machine stopped, so requests were refused, while the app still answered inside its container. That happened with 10 connections and with 20. It was not looked into further, and these 800 are not in the table.

### What limits first

- **The processor.** Requests a second stop growing at about 100 to 200 people, with the 4 cores 92% to 95% busy. The load itself used 0.7 to 0.8 of them.
- **Database connections.** The app keeps at most 20 (`DB_MAX_CONNECTIONS`), where it had 10 before. Two runs each with 200 people, median times:

  | Connections | 10 | 20 | 30 | 40 |
  | --- | --- | --- | --- | --- |
  | Dataset page, ms | 409 and 116 | 99 and 84 | 88 and 73 | 86 and 72 |
  | Vector tile, ms | 366 and 125 | 129 and 108 | 124 and 93 | 118 and 87 |
  | Raster tile, s | 2.8 and 1.8 | 3.0 and 2.9 | 3.1 and 2.3 | 2.5 and 2.1 |
  | Requests a second | 308 and 386 | 333 and 333 | 325 and 360 | 339 and 375 |
  | Memory of PostgreSQL, MiB | 140 | 250 | 357 | 462 |

  With 400 people, in one more run each, apart from the table above, 20 connections brought the median dataset page from 1.4 s to 0.1 s and the median vector tile from 0.9 s to 0.2 s. The median raster tile took longer, 7.1 s for 4.8 s, and 95% came within 9.9 s for 9.7 s. 30 and 40 add little for more memory. PostgreSQL allows 100 connections for all services together.
- **Guests who share an address.** An address may ask for 6,000 tiles a minute without a confirmed account, about 40 people moving maps. The setting `guest_tiles` raises it. Requests from one address are counted one after the other, at about 900 a second on this machine.

### What these numbers do not tell

- There was no real server. It ran on a cloud machine with 4 virtual cores (Intel Xeon, 2.3 GHz), 16 GB of memory and a virtual disk, with release builds of `main` at ec553b4.
- The load ran on the same machine, and took processor time from the system.
- There was no network, no web server in front and no HTTPS. Real downloads are slower, and each holds its connection much longer.
- Browsers also load scripts and styles, and keep tiles that they have seen. The load does neither.
- The maps are of two small files. A catalog of copies is not a real catalog.
- Nobody uploaded, and no file was converted, while people looked. A conversion also needs the processor.
- A step of 60 seconds does not show what happens over hours.

## Shapes searched by area

Measured on 28 December 2026 with the converter's release build on the cloud machine above, but with GDAL 3.8.4. The vector file is the 963 MB GeoPackage of 1,062,961 polygons from `tests/e2e/large/make.sh 1`.

| | |
| --- | --- |
| Writing the shapes and their index, within the whole conversion of 170 s | 7 s |
| The file with the shapes | 870 MB, and 8.5 MB for the list of rows |
| Memory of GDAL while writing it, alone | 216 MB |
| A box with 1,000 shapes | 20 ms, 12 reads of 3 MB in all |
| A box with 117 shapes | 2 ms |
| The first or a late page of 1,000 | 14 ms |
| A box over almost everything, the first 1,000 | 1.1 s, which reads the whole index; a box around all of the file needs no search |
| Most memory of the search | 56 MB |

The times of the search are from a local file. From the storage, each read is a request of its own.

GDAL writes the shapes to a temporary file before it sorts them, and removes the name of that file at once, so measuring `work/` misses it. This counts what the whole disk lost:

| Upload | Size | Reserved | Most disk used |
| --- | --- | --- | --- |
| GeoPackage, polygons | 963 MB | 9.7 GB | 3.8 GB |
| CSV, 1.5 million points | 96 MB | 1.6 GB | 1.1 GB |
| Zipped Shapefile, 250,000 polygons | 66 MB | 2.2 GB | 0.6 GB |
| GeoJSON, 250,000 polygons | 322 MB | 3.3 GB | 0.8 GB |

The CSV had little to spare before the room set aside for CSV and GeoParquet files was raised by 100 bytes for each row. The GeoPackage takes more than at first, because its layer is copied once more with declared types, so that no value is cut short.

GDAL's memory grows with the number of shapes: 10 million points took 1 GB in `ogr2ogr` alone. That holds for the 1 GB limit, but not for 300 GB, so the index has to be written another way before the limit rises that far. The list of rows is written straight to disk and does not grow in memory.
