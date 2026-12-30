# Test datasets

Ten small public datasets, 3.8 MB in total, that the tests share. Tests read these files and never change them.

| File | Format | Contents | Coordinates | Good for testing |
| --- | --- | --- | --- | --- |
| `elevation-float32.tif` | GeoTIFF, 32-bit decimal | Terrain height, 600 × 360 | EPSG:4326 | Colour ramps, a raster with no no-data value |
| `satellite-red-uint16.tif` | GeoTIFF, 16-bit | Sentinel-2 red band, 512 × 512 | EPSG:32633 | Value ranges, no-data 0, reprojection from UTM |
| `satellite-rgb-uint8.tif` | GeoTIFF, 3 bands, 8-bit | Sentinel-2 true colour, same area | EPSG:32633 | Images that must keep their colours |
| `landcover-classes-uint8.tif` | GeoTIFF, 8-bit with colour table | Land cover classes, 720 × 480 | EPSG:4326 | Class codes that must not be averaged |
| `sea-surface-temperature.nc` | NetCDF | Global sea temperature on 1 January 2020, 4 variables | Longitude and latitude, 0 to 360 | NetCDF, one map for each variable |
| `countries.shp.zip` | Shapefile, zipped | 177 countries | EPSG:4326 | Polygons, shapes reaching the South Pole and 180° |
| `europe.gpkg` | GeoPackage | 36 country polygons and 48 city points | EPSG:3035 | Two layers in one file, reprojection |
| `rivers.geojson` | GeoJSON | 13 rivers and lake centre lines | EPSG:4326 | Lines |
| `places.parquet` | GeoParquet | 243 cities | EPSG:4326 | Points with attributes |
| `weather-stations.csv` | CSV | 238 Austrian weather stations | `LAT` and `LON` columns | Finding coordinate columns |

The four GeoTIFFs overlap around Krems, Austria, so they can also be shown together.

The first slice accepts only GeoTIFF and GeoPackage. Until the other formats are supported, their files serve as uploads that must be refused.

[`images/`](images/README.md) holds sample photos, with their own list of sources and licences.

Damaged files, a missing coordinate system and NaN values do not occur here. Tests that need them make them from these files.

## What was changed

- **As published:** `countries.shp.zip` and `sea-surface-temperature.nc`.
- **Cut out of a larger file, values unchanged:** the four GeoTIFFs, and the Austrian rows of `weather-stations.csv`.
- **Converted from Natural Earth shapefiles:** `europe.gpkg`, `rivers.geojson` and `places.parquet`. `europe.gpkg` leaves out Iceland, and France and Russia, whose shapes reach far beyond Europe.

`fetch.sh` holds the exact sources and steps. `sha256sum -c SHA256SUMS`, run in this folder, checks the files.

## Sources and licences

These files keep their own licences; the repository's licence does not cover them.

| Files | Source | Terms |
| --- | --- | --- |
| `countries.shp.zip`, `europe.gpkg`, `rivers.geojson`, `places.parquet` | [Natural Earth](https://www.naturalearthdata.com/) | Public domain |
| `app/resources/js/assets/world.json`, the map background made from `countries.shp.zip` | [Natural Earth](https://www.naturalearthdata.com/) | Public domain |
| `sea-surface-temperature.nc` | [NOAA OISST v2.1](https://registry.opendata.aws/noaa-cdr-oceanic/) | US government data, open use |
| `weather-stations.csv` | [NOAA Integrated Surface Database](https://registry.opendata.aws/noaa-isd/), station list | US government data, open use |
| `landcover-classes-uint8.tif` | [ESA WorldCover 2021 v200](https://doi.org/10.5281/zenodo.7254221) | CC BY 4.0 |
| `satellite-red-uint16.tif`, `satellite-rgb-uint8.tif` | [Sentinel-2 L2A](https://registry.opendata.aws/sentinel-2-l2a-cogs/), 29 June 2023 | Copernicus Sentinel terms: free use with the notice below |
| `elevation-float32.tif` | [Copernicus DEM GLO-90](https://registry.opendata.aws/copernicus-dem/) | Copernicus DEM licence: free use with the notice below |
| `app/resources/images/terrain.webp`, the picture on the start page made from `elevation-float32.tif` | [Copernicus DEM GLO-90](https://registry.opendata.aws/copernicus-dem/) | Copernicus DEM licence: free use with the notice below |

Required notices:

- © ESA WorldCover project 2021 / Contains modified Copernicus Sentinel data (2021) processed by ESA WorldCover consortium.
- Contains modified Copernicus Sentinel data 2023.
- Sea surface temperature and weather station list: NOAA National Centers for Environmental Information. The station list is an extract, not the original NOAA file.
- Produced using Copernicus WorldDEM-90 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved. The organisations in charge of the Copernicus programme by law or by delegation do not incur any liability for any use of the Copernicus WorldDEM-90.
