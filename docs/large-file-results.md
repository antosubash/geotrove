# Results with large files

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

Uploads, tiles and downloads of large files are still to be measured.

## Attribute tables

Measured on 27 December 2026 with 1.5 million points and six columns. The tables are written after the map, when its temporary files are gone, so they need less room than the map did. The space set aside for vectors stays as it was.

| Upload | Size | Announced | Peak of `work/` | Peak while writing tables |
| --- | --- | --- | --- | --- |
| CSV | 187 MB | 937 MB | 714 MB | 246 MB |
| GeoPackage | 305 MB | 1.5 GB | 587 MB | 380 MB |
| Zipped Shapefile | 74 MB | 2.7 GB | 593 MB | 380 MB |

