#!/usr/bin/env bash
# Makes the files that tests/data lacks, in the folder given as the only argument.
set -euo pipefail
data="$(cd "$(dirname "$0")/../../../../tests/data" && pwd)"
cd "$1"
export GDAL_PAM_ENABLED=NO

# Rasters
elevation="$data/elevation-float32.tif"
gdalwarp -q -t_srs EPSG:32633 -dstnodata -9999 "$elevation" utm.tif
# A wider area, so the edges are NaN. No tag says that NaN is empty.
gdalwarp -q -dstnodata nan -te 15.2 48.2 15.9 48.7 "$elevation" marked.tif
gdal_translate -q -a_nodata none marked.tif nan.tif
gdal_translate -q -of VRT "$elevation" no-crs.vrt
sed -i '/<SRS/d' no-crs.vrt
gdal_translate -q no-crs.vrt no-crs.tif
gdal_translate -q -a_srs 'LOCAL_CS["Drawing",UNIT["metre",1]]' "$elevation" drawing.tif
gdal_translate -q -scale 0 9000 -9999 -9999 -a_nodata -9999 "$elevation" empty.tif
# Georeferencing without a place: gdalinfo then shows none.
gdal_translate -q -co PROFILE=BASELINE "$elevation" bare.tif
gdal_translate -q -a_srs EPSG:4326 bare.tif unplaced.tif
# Across longitude 180, and from 0 to 360 as climate models have it.
gdal_translate -q -a_ullr 170 10 190 0 "$elevation" across-180.tif
gdal_translate -q -a_ullr 0 90 360 -90 "$elevation" from-0-to-360.tif
gdal_translate -q -a_srs EPSG:32601 -a_ullr 100000 1000000 300000 900000 "$elevation" across-180-utm.tif
gdal_translate -q -a_ullr -180 90 180 -90 "$elevation" world.tif
gdal_translate -q -a_srs EPSG:3413 -a_ullr -3000000 3000000 3000000 -3000000 "$elevation" pole.tif
gdal_translate -q -a_srs EPSG:3413 -a_ullr -800000 800000 800000 -800000 "$elevation" near-pole.tif
gdal_translate -q -a_ullr -30 90 50 0 "$elevation" north.tif
gdal_translate -q -a_ullr 10 87.5 20 83.5 "$elevation" past-the-map.tif
gdal_translate -q -a_srs '+proj=tmerc +lat_0=48 +lon_0=15 +ellps=GRS80 +units=m' -a_ullr 0 9000 9000 0 "$elevation" named.vrt -of VRT
sed -i 's|PROJCS\["[^"]*"|PROJCS["Mod\xe8le"|' named.vrt
gdal_translate -q named.vrt latin-1.tif
cp "$elevation" own-overviews.tif
gdaladdo -q own-overviews.tif 4
gdal_translate -q -a_ullr 10 50 40 49 "$elevation" flat-pixels.tif
# A Japanese system, whose degrees lie some 400 m away from those of GPS.
gdal_translate -q -a_srs EPSG:4301 -a_ullr 139.7515969 35.7 139.7582266 35.6967568 "$elevation" tokyo.tif
# Starts half a pixel before longitude -180, as terrain tiles do.
gdal_translate -q -a_ullr -180.0083333 10 -170 0 "$elevation" hair-past-180.tif
gdal_translate -q -of VRT -a_gt 16 -0.01 0 48 0 -0.01 "$elevation" east-to-west.vrt
gdal_translate -q east-to-west.vrt east-to-west.tif
gdal_translate -q -mo TIFFTAG_ARTIST=Zoë "$elevation" accent.tif
gdal_translate -q -ot CFloat32 "$elevation" complex.tif
head -c 300000 "$elevation" >truncated.tif
gdal_translate -q -a_nodata none "$data/satellite-red-uint16.tif" red-unmarked.tif
gdal_translate -q -ot UInt32 red-unmarked.tif red-uint32.tif
gdal_translate -q -ot Int16 red-unmarked.tif red-int16.tif
gdal_translate -q -of VRT red-unmarked.tif impossible.vrt
sed -i 's|<ColorInterp>|<NoDataValue>-9999</NoDataValue><ColorInterp>|' impossible.vrt
gdal_translate -q impossible.vrt impossible-no-data.tif
gdal_translate -q -a_nodata none "$data/landcover-classes-uint8.tif" classes-unmarked.tif
gdal_translate -q -b 1 -b 1 -b 1 -colorinterp_3 alpha -scale_3 0 1 255 255 "$data/satellite-rgb-uint8.tif" alpha.tif
gdal_translate -q -b 1 -mask 3 --config GDAL_TIFF_INTERNAL_MASK YES -a_nodata none alpha.tif masked.tif
rgb="$data/satellite-rgb-uint8.tif"
gdal_translate -q -b 1 -b 2 -b 3 -b 1 -b 2 -b 3 "$rgb" six-colour.tif
gdal_translate -q -b 3 -b 2 -b 1 -b 1 -b 2 -a_nodata none -colorinterp gray,undefined,undefined,undefined,alpha "$rgb" five.tif
unzip -q "$data/countries.shp.zip" -d shapefile
cp "$data/countries.shp.zip" zip.tif

# GeoPackages
countries=shapefile/ne_110m_admin_0_countries.shp
quietly() { ogr2ogr "$@" 2>/dev/null; } # GDAL warns that the layer mixes polygons and multipolygons.
add() { quietly -update many.gpkg "$@"; }
# Turns lines of "shape;name" into a layer.
shapes() {
    { echo "WKT;name" && cat; } >"$1.csv"
    ogr2ogr -update "$2" "$1.csv" -nln "$1" -nlt "$3" -a_srs EPSG:4326 -oo SEPARATOR=SEMICOLON -oo KEEP_GEOM_COLUMNS=NO
}
quietly many.gpkg "$countries" -nln countries
add "$countries" -nln table -nlt NONE -limit 3
add "$countries" -nln empty -where "1 = 0"
add "$data/rivers.geojson" -nln roads:2020
shapes gaps many.gpkg GEOMETRY <<<'POINT (15 48);with a shape
;without a shape
POINT EMPTY;with an empty shape'
shapes shapeless many.gpkg GEOMETRY <<<';without a shape'
shapes collection many.gpkg GEOMETRYCOLLECTION <<<'GEOMETRYCOLLECTION (POINT (15 48),LINESTRING (15 48,16 49));both'
shapes curve many.gpkg CIRCULARSTRING <<<'CIRCULARSTRING (15 48,16 49,17 48);arc'
shapes point many.gpkg POINT <<<'POINT (15 48);alone'

ogr2ogr shapeless.gpkg shapeless.csv -a_srs EPSG:4326 -oo SEPARATOR=SEMICOLON
ogr2ogr dash.gpkg point.csv -nln point -a_srs EPSG:4326 -oo SEPARATOR=SEMICOLON
# GDAL does not make such a name, but it reads one.
ogrinfo -q dash.gpkg -sql 'ALTER TABLE "point" RENAME TO "-point"'
# Weather stations, whose attributes tell where each one should be.
head -n 21 "$data/weather-stations.csv" >stations.csv
ogr2ogr stations.gpkg stations.csv -nln stations -a_srs EPSG:4326 -dialect SQLite \
    -sql 'SELECT MakePoint(CAST(LON AS REAL), CAST(LAT AS REAL)) AS shape, CAST(LON AS REAL) AS lon, CAST(LAT AS REAL) AS lat FROM stations'
place() { printf 'WKT;name\n%s;x\n' "$2" >"$1.csv" && ogr2ogr "$1.gpkg" "$1.csv" -a_srs EPSG:4326 -oo SEPARATOR=SEMICOLON; }
place past-180 'LINESTRING (190 -20,200 -10)'
place over-180 'LINESTRING (170 -20,190 -10)'
place metres 'LINESTRING (500000 5300000,500100 5300100)'
place bend 'LINESTRING (15 48,15.005 48.004,15.01 48)'
ogr2ogr latin-1.gpkg point.csv -nln caf_ -a_srs EPSG:4326 -oo SEPARATOR=SEMICOLON
sed -i 's/caf_/caf\xe9/g' latin-1.gpkg
quietly table.gpkg "$countries" -nln table -nlt NONE
# A photo column and names that need quotes.
quietly odd.gpkg "$countries" -limit 5 -nln odd -dialect SQLite \
    -sql "SELECT geometry, NAME AS \"a, \"\"b\"\"\", CAST('x' AS BLOB) AS photo, POP_EST FROM ne_110m_admin_0_countries"
head -c 60000 many.gpkg >truncated.gpkg
rm shapefile/*.prj
quietly no-crs.gpkg "$countries" -nln countries
