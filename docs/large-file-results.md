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
