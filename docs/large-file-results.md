# Results with large files

## The whole system, 27 December 2026

Both files went through a running `docker compose up` system: upload, conversion, map tiles and download. All four conditions of the plan's Task 10 were met.

| Condition | Result |
| --- | --- |
| Both files reach `ready` | yes |
| The downloaded originals equal the uploaded ones | yes, by SHA-256 |
| The app stays under 500 MB of memory | 257 MiB at most, with the file cache |
| 95% of tiles arrive within 1 second | 40 ms for the raster, 81 ms for the vector file |

To repeat it, on a system of its own (the run restarts services and leaves its account and datasets behind):

```sh
bash tests/e2e/large/make.sh 1
docker compose up -d --build --wait
bash tests/e2e/large/run.sh large-files
```

It ran on a cloud machine with 4 virtual cores (Intel Xeon, 2.3 GHz), 16 GB of memory and a virtual disk, with release builds and the settings from `docker-compose.yml`. Everything, the client too, was on that one machine, so the times of upload and download leave out the network.

| | Raster | GeoPackage |
| --- | --- | --- |
| Contents | 20,224 × 12,032 float32 | 1,062,961 polygons |
| Size | 973 MB | 963 MB |
| Upload, stopped halfway and continued | 2.8 s, then 1.9 s | 4.0 s, then 2.6 s |
| Conversion, from the last part to `ready` | 16 s | 235 s |
| Reserved for converting, beyond the original | 1.0 GB | 9.6 GB |
| Most scratch space used | 1.4 GB | 2.1 GB |
| 200 random tiles, 6 at once: median | 19 ms | 29 ms |
| 95% within | 40 ms | 81 ms |
| Slowest | 80 ms | 122 ms |
| Largest tile, as sent | 98 KiB | 2.4 MiB |
| Download, stopped halfway and continued | 2.0 s | 3.1 s |

Most memory of each service, without and with the file cache. The system can take the file cache back when something else needs the memory.

| Service | Raster | with cache | GeoPackage | with cache |
| --- | --- | --- | --- | --- |
| app | 244 MiB | 257 MiB | 117 MiB | 150 MiB |
| worker | 16 MiB | 21 MiB | 16 MiB | 21 MiB |
| convert-worker | 76 MiB | 1,041 MiB | 86 MiB | 1,030 MiB |
| convert | 1,029 MiB | 1,446 MiB | 750 MiB | 1,493 MiB |
| db | 28 MiB | 270 MiB | 30 MiB | 270 MiB |
| storage | 555 MiB | 1,887 MiB | 642 MiB | 2,307 MiB |

- The scratch space and the memory without cache are sampled every 0.2 seconds, so a shorter peak can be missed. The memory with cache is the kernel's own record since the service started.
- The storage is the largest user of memory. It keeps each original and its map-ready copy.
- The vector map leaves out shapes below zoom level 7, and the page says to zoom in. Its tiles may be up to 5 MB, because the usual limit of 500 kB did not fit the data.

Also checked by hand in Chromium, with the same two files: the pages' upload form, left halfway by reloading the page and continued by choosing the file again; the page changing to the download by itself; both maps, with no failed tile; and the download, equal to the file. No errors in the pages. A download stopped halfway was tried with range requests only, not with a browser's own "resume".

## Conversion, 27 December 2026

The files come from `tests/e2e/large/make.sh`. The queue job fetched each from the storage, had it converted and stored the result. This ran on a machine with 4 cores, 16 GB of memory and an SSD, with the converter's image (GDAL 3.12.2, tippecanoe-rs 2.83.1), the settings from `docker-compose.yml`, and release builds.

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
