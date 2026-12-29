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
# Names another file as the one with its overviews. GDAL writes no item with a domain, so the name makes room for it.
gdal_translate -q -mo OVERVIEW_FILE___________________=other.vrt "$elevation" other-overviews.tif
sed -i 's|OVERVIEW_FILE___________________|OVERVIEW_FILE" domain="OVERVIEWS|' other-overviews.tif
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
# A column of a type, with a value in it that SQLite takes and GDAL would read as another one.
typed() {
    ogr2ogr "$1.gpkg" point.csv -nln typed -a_srs EPSG:4326 -oo SEPARATOR=SEMICOLON
    ogrinfo -q "$1.gpkg" -sql "ALTER TABLE typed ADD COLUMN \"$2\" $3"
    ogrinfo -q "$1.gpkg" -sql "UPDATE typed SET \"$2\" = $4"
}
typed medium-overflow count MEDIUMINT 3000000000
typed small-overflow count SMALLINT 3000000000
typed fraction count SMALLINT 2.7
typed text-as-number height FLOAT "'high'"
typed not-boolean open BOOLEAN 5
typed blob-as-text note TEXT "x'00'"
typed bad-date day DATE "'2020-13-45'"
typed bad-time seen DATETIME 2459000.5
typed nul-in-text note TEXT "'ab' || char(0) || 'cd'"
typed time-in-date day DATE "'2020-01-02T03:04:05Z'"
broken=$'two\nlines'
typed line-break-bad "$broken" MEDIUMINT 3000000000
typed line-break-good "$broken" MEDIUMINT 1
# A database may keep its text in two bytes a letter, each with a byte of zero.
ogr2ogr utf-8.gpkg point.csv -nln typed -a_srs EPSG:4326 -oo SEPARATOR=SEMICOLON -lco SPATIAL_INDEX=NO
ogrinfo -q utf-8.gpkg -sql "ALTER TABLE typed ADD COLUMN note TEXT"
ogrinfo -q utf-8.gpkg -sql "UPDATE typed SET note = 'hello'"
# GDAL does not write it, so SQLite copies the file into a new database that does.
python3 - <<'PY'
import sqlite3

old, new = sqlite3.connect("utf-8.gpkg"), sqlite3.connect("utf-16.gpkg")
new.execute("PRAGMA encoding = 'UTF-16le'")
new.executescript("\n".join(old.iterdump()))
new.execute(f"PRAGMA application_id = {old.execute('PRAGMA application_id').fetchone()[0]}")
new.commit()
PY
typed slashed-time day DATE "'2020/01/02 10:00:00'"
# Names so long that the question about all columns would not fit on a command line.
long=$(printf 'n%.0s' {1..400})
{
    printf 'WKT'
    printf ",c%s$long" {1..200}
    printf '\n"POINT (15 48)"'
    printf ',%s' {1..200}
    printf '\n'
} >long-names.csv
{
    printf '"WKT"'
    printf ',"Integer%.0s"' {1..200}
    printf '\n'
} >long-names.csvt
ogr2ogr long-names.gpkg long-names.csv -nln long -a_srs EPSG:4326 -oo KEEP_GEOM_COLUMNS=NO
# The same with names that no command can carry.
sed "s/$long/$long${long:0:300}/g" long-names.csv >longer-names.csv
cp long-names.csvt longer-names.csvt
ogr2ogr longer-names.gpkg longer-names.csv -nln long -a_srs EPSG:4326 -oo KEEP_GEOM_COLUMNS=NO
# And such names of columns that are only looked at for binary data.
sed 's/"Integer",\?/"String",/g; s/,$//' long-names.csvt >longer-unnamed.csvt
cp longer-names.csv longer-unnamed.csv
ogr2ogr longer-unnamed.gpkg longer-unnamed.csv -nln long -a_srs EPSG:4326 -oo KEEP_GEOM_COLUMNS=NO
python3 - <<'PY'
import sqlite3

database = sqlite3.connect("longer-unnamed.gpkg")
database.execute("PRAGMA writable_schema = ON")
database.execute("UPDATE sqlite_master SET sql = replace(sql, ' TEXT', ' UUID') WHERE name = 'long'")
database.commit()
PY
# Types that GeoPackage does not name, and GDAL leaves out. The first row holds none of them.
printf 'WKT,name\n"POINT (15 48)",a\n"POINT (16 48)",b\n' >two.csv
ogr2ogr -f GPKG -a_srs EPSG:4326 -nln other -lco GEOMETRY_NAME=geom other-types.gpkg two.csv -oo KEEP_GEOM_COLUMNS=NO
for column in 'big BIGINT' 'price DECIMAL(10,2)' 'code VARCHAR(8)' 'seen TIMESTAMP' 'ok BOOL' 'empty BIGINT' \
    'id UUID' 'raw VARBINARY(16)' 'made BIGINT GENERATED ALWAYS AS (length(name)) VIRTUAL' \
    'shout TEXT GENERATED ALWAYS AS (upper(name)) VIRTUAL'; do
    ogrinfo -q other-types.gpkg -sql "ALTER TABLE other ADD COLUMN $column" 2>/dev/null
done
ogrinfo -q other-types.gpkg -sql "UPDATE other SET big = 9000000000, price = 1.25, code = '007', seen = '2020-01-02 03:04:05', ok = 1, id = x'0102', raw = x'0304' WHERE name = 'b'" 2>/dev/null
cp other-types.gpkg other-misfit.gpkg
cp other-types.gpkg other-rounded.gpkg
ogrinfo -q other-rounded.gpkg -sql "UPDATE other SET price = 9007199254740993" 2>/dev/null
ogrinfo -q other-misfit.gpkg -sql "UPDATE other SET big = 'many'" 2>/dev/null
# The same types with values that they can hold, at their ends, and a date written in another way.
typed values medium MEDIUMINT -2147483648
fit() {
    ogrinfo -q values.gpkg -sql "ALTER TABLE typed ADD COLUMN $1 $2"
    ogrinfo -q values.gpkg -sql "UPDATE typed SET $1 = $3"
}
fit small SMALLINT 100000
fit big INTEGER 9223372036854775807
fit half FLOAT 2.5
fit open BOOLEAN 1
fit note TEXT 42
# NULs that only pad a text lose nothing, and neither does midnight in a date.
fit padded TEXT "'ab' || char(0) || char(0)"
fit midnight DATE "'2020-01-02T00:00:00'"
fit day DATE "'2020/01/02'"
fit gap MEDIUMINT NULL
head -c 60000 many.gpkg >truncated.gpkg
rm shapefile/*.prj
quietly no-crs.gpkg "$countries" -nln countries

# Shapefiles. `zipped` puts the named files of `parts/` into an archive, under the names given.
mkdir parts
cp "$data/countries.shp.zip" parts/countries.zip
unzip -q "$data/countries.shp.zip" -d parts
shp=parts/ne_110m_admin_0_countries
ogr2ogr -f "ESRI Shapefile" latin.shp point.csv -nln latin -a_srs EPSG:4326 -oo SEPARATOR=SEMICOLON \
    -dialect SQLite -sql "SELECT geometry, 'Zürich' AS city FROM point" -lco ENCODING=ISO-8859-1
python3 - "$shp" <<'PY'
import struct, sys, zipfile
base = sys.argv[1]
def make(name, entries):
    with zipfile.ZipFile(name, "w", zipfile.ZIP_DEFLATED) as archive:
        # `write` would tidy up the names.
        for entry, path in entries:
            archive.writestr(zipfile.ZipInfo(entry), open(path, "rb").read(), zipfile.ZIP_DEFLATED)
def shapefile(stem, under, extensions=("shp", "shx", "dbf", "prj", "cpg")):
    return [(f"{under}.{e}", f"{stem}.{e}") for e in extensions]
make("two.shp.zip", shapefile(base, "first/countries") + shapefile(base, "second/countries"))
make("latin.shp.zip", shapefile("latin", "latin"))
make("no-prj.shp.zip", shapefile(base, "countries", ("shp", "shx", "dbf")))
make("nested.shp.zip", [("inner.zip", "parts/countries.zip")])
make("escaping.shp.zip", shapefile(base, "../countries") + shapefile(base, "/absolute")
     + shapefile(base, "..\\up") + shapefile(base, "\\rooted"))
# As some Windows tools write folders.
make("backslashes.shp.zip", shapefile(base, "maps\\countries"))
make("no-shapefile.zip", [("readme.txt", "parts/countries.zip")])
# A million and a half points, each with the same long text: 400 MB, which takes 2 MB in the archive.
rows = 1_500_000
record = struct.pack("<idd", 1, 15.0, 48.0)
# Every row of the index points at the one shape.
shp = struct.pack(">ii", 1, 10) + record
def header(length):
    return struct.pack(">i20xi", 9994, length // 2) + struct.pack("<ii8d", 1000, 1, 15, 48, 15, 48, 0, 0, 0, 0)
shx = struct.pack(">ii", 50, 10) * rows
field = struct.pack("<11sc4xBB14x", b"text", b"C", 254, 0)
dbf = struct.pack("<BBBBIHH20x", 3, 26, 1, 1, rows, 32 + 32 + 1, 255) + field + b"\r" + (b" " + b"a" * 254) * rows
with zipfile.ZipFile("bomb.shp.zip", "w", zipfile.ZIP_DEFLATED) as archive:
    archive.writestr("bomb.shp", header(100 + len(shp)) + shp)
    archive.writestr("bomb.shx", header(100 + len(shx)) + shx)
    archive.writestr("bomb.dbf", dbf)
    archive.write(f"{base}.prj", "bomb.prj")
PY
head -c 100000 "$data/countries.shp.zip" >truncated.zip
cp "$data/rivers.geojson" renamed.zip

# GeoJSON
cat >mixed.geojson <<'JSON'
{"type":"FeatureCollection","features":[
{"type":"Feature","properties":{"tags":["a","b"],"counts":[1,2],"at":"12:00:00","nested":{"a":1}},"geometry":{"type":"Point","coordinates":[15,48]}},
{"type":"Feature","properties":{},"geometry":null},
{"type":"Feature","properties":{},"geometry":{"type":"MultiPoint","coordinates":[]}},
{"type":"Feature","properties":{},"geometry":{"type":"LineString","coordinates":[]}}
]}
JSON
head -c 20000 "$data/rivers.geojson" >truncated.geojson
cp "$data/places.parquet" renamed.geojson

# CSV
printf 'name;Longitude;Latitude;code\nWien;16,37;48,21;007\nfar;200;48;1\nsouth;16;-91;2\nnone;;;3\ntext;east;north;4\nGraz;15.44;47.07;010\n' >semicolons.csv
printf 'x\ty\tWKT\n15\t48\tPOINT (0 0)\n' >tabs.csv
printf 'lon,lat,whole,decimal,late\n' >types.csv
for i in $(seq 5000); do echo "15,48,$i,$i,$i"; done >>types.csv
printf '15,48,-7,2.5,unknown\n' >>types.csv
printf '\xef\xbb\xbfLON,LAT\n15,48\n' >bom.csv
printf 'name,height\nWien,151\n' >no-columns.csv
printf 'name,lon,lat\n"Wien,16,48\n' >truncated.csv
printf 'name,lon,lat\nK\xf6ln,7,51\n' >latin-1.csv
printf 'lon,lat\nabc,def\n' >no-coordinates.csv
cp "$data/places.parquet" renamed.csv
cp "$data/rivers.geojson" renamed.parquet
head -c 5000 "$data/places.parquet" >truncated.parquet
python3 - <<'PY'
import zipfile
with zipfile.ZipFile("many.shp.zip", "w") as archive:
    for number in range(101):
        archive.writestr(f"{number}.shp", b"")
PY

# Short rows, which take far more room as a map than as text.
awk 'BEGIN { print "lon,lat"; for (i = 0; i < 1000000; i++) printf "%d,%d\n", i % 9, i % 7 }' >short-rows.csv
printf 'lon,lat,2020,name\n15,48,7,a\n16,48,8,b\n' >years.csv
printf 'lon,lat,a;b;c;d;e\n15,48,kept\n' >separators.csv
printf 'lon,lat,nace,power,measured,signed\n15,48,01.11,12e4,1.5e-3,+013.5\n16,48,10.10,3E10,2.0E+2,-007.5\n' >codes.csv
printf 'sep=;\nlon;lat\n15;48\n' >excel.csv
# Shapefiles with text in Latin-1 that nothing names, and with names that nothing calls UTF-8.
python3 - <<'PY'
import zipfile
parts = {e: open(f"latin.{e}", "rb").read() for e in ("shp", "shx", "dbf", "prj")}
unnamed = bytearray(parts["dbf"])
unnamed[29] = 0
with zipfile.ZipFile("no-encoding.shp.zip", "w") as archive:
    for extension, content in {**parts, "dbf": bytes(unnamed)}.items():
        archive.writestr(f"latin.{extension}", content)

class Unflagged(zipfile.ZipInfo):
    def _encodeFilenameFlags(self):
        return self.filename.encode("utf-8"), self.flag_bits

with zipfile.ZipFile("umlaut.shp.zip", "w") as archive:
    for extension in ("shp", "shx", "dbf", "prj"):
        archive.writestr(Unflagged(f"größe.{extension}"), parts[extension])
    archive.write("latin.cpg", "größe.cpg")
PY

# Few rows spread over the world, with many columns: each tile repeats all the names.
awk 'BEGIN { printf "lon,lat"; for (c = 0; c < 100; c++) printf ",indicator_%d", c; print ""
    for (i = 0; i < 4500; i++) { printf "%d.%d,%d.%d", (i * 137) % 359 - 179, i % 10, (i * 53) % 169 - 84, i % 7; for (c = 0; c < 100; c++) printf ",%d", c % 10; print "" } }' >wide.csv
printf 'lon,lat,small,large\n15,48,0.05,1\n16,48,1e-05,2E+02\n' >exponents.csv
printf 'lon,lat,"Population\n2020",name\n15,48,7,a\n' >broken-name.csv
python3 - <<'PY'
import zipfile
parts = {e: open(f"latin.{e}", "rb").read() for e in ("shp", "shx", "dbf", "prj")}
unnamed = bytearray(parts["dbf"])
unnamed[29] = 0
for name, cpg in (("odd-cpg", b"ANSI 1252"), ("wrong-cpg", b"UTF-8"), ("empty-cpg", b""), ("named-cpg", b"1252")):
    with zipfile.ZipFile(f"{name}.shp.zip", "w") as archive:
        for extension, content in {**parts, "dbf": bytes(unnamed), "cpg": cpg}.items():
            archive.writestr(f"latin.{extension}", content)
PY

# An encoding that GDAL knows under another name than the usual ones, and a value cut at the width of its field.
python3 - <<'PY'
import zipfile
parts = {e: open(f"latin.{e}", "rb").read() for e in ("shp", "shx", "dbf", "prj")}
dbf = bytearray(parts["dbf"])
dbf[29] = 0
start = int.from_bytes(dbf[8:10], "little") + 1
width = int.from_bytes(dbf[10:12], "little") - 1
def shapefile(name, text, cpg):
    dbf[start : start + width] = text[:width].ljust(width)
    with zipfile.ZipFile(f"{name}.shp.zip", "w") as archive:
        for extension, content in {**parts, "dbf": bytes(dbf), "cpg": cpg}.items():
            archive.writestr(f"latin.{extension}", content)
shapefile("gbk-cpg", "东京".encode("gbk"), b"GBK")
# Two of the three bytes of the last character fit.
cut = ("x" * ((width - 2) % 3) + "東" * width).encode()
shapefile("cut-utf-8", cut, b"UTF-8")
# GDAL knows this encoding, and drops what is not part of it.
shapefile("dropped-letters", "Zürich".encode("latin-1"), b"US-ASCII")
PY

# Attribute tables
cat >values.geojson <<'JSON'
{"type":"FeatureCollection","features":[
{"type":"Feature","properties":{"code":"007","day":"2020/01/02","big":9223372036854775000},"geometry":{"type":"Point","coordinates":[16,48,171]}},
{"type":"Feature","properties":{"code":"","day":"2020-13-45","big":null},"geometry":null},
{"type":"Feature","properties":{"code":"z","day":"","big":-1},"geometry":{"type":"Polygon","coordinates":[]}},
{"type":"Feature","properties":{"code":"+43","day":"today"},"geometry":{"type":"Point","coordinates":[17,47]}}]}
JSON
cat >shapes.csv <<'CSV'
WKT;n;geom_text;day;moment;flag
"POINT Z (16 48 171)";a;x;2020/02/29;2020/02/29 10:11:12.5+00;true
"POINT EMPTY";b;;;;false
"MULTIPOLYGON EMPTY";c;;;;
;d;;;;
"CURVEPOLYGON (CIRCULARSTRING (16 48,16.001 48,16.001 48.001,16 48.001,16 48))";e;;;;
"LINESTRING Z (16 48 1,16.001 48.001 2)";f;;;;
CSV
printf '"WKT","String","String","Date","DateTime","Integer(Boolean)"\n' >shapes.csvt
ogr2ogr -f GPKG -a_srs EPSG:4326 -nln shapes -lco GEOMETRY_NAME=geom shapes.gpkg shapes.csv -oo SEPARATOR=SEMICOLON -oo KEEP_GEOM_COLUMNS=NO -oo EMPTY_STRING_AS_NULL=YES
ogrinfo -q shapes.gpkg -sql "ALTER TABLE shapes ADD COLUMN photo BLOB" >/dev/null
printf 'code;count;lon;lat\n007;5;16,5;48\n8;;;\n;-2;17;47\nx y;;200;1\n' >rows.csv
printf 'mixed,long,plain,whole,full,lon,lat\n9007199254740993,0.12345678901234567890,1.50,9007199254740993,48.858370000000001,15,48\n0.5,1.5,1e-05,2,0.10000000000000001,15,48\n' >precise.csv
printf 'WKT,small,single,flag\n"POINT (15 48)",1,0.5,1\n' >oversized.csv
printf '"WKT","Integer(Int16)","Real(Float32)","Integer(Boolean)"\n' >oversized.csvt
ogr2ogr -f GPKG -a_srs EPSG:4326 -nln oversized -lco GEOMETRY_NAME=geom oversized.gpkg oversized.csv -oo KEEP_GEOM_COLUMNS=NO
ogrinfo -q oversized.gpkg -dialect SQLite -sql "UPDATE oversized SET small = 100000, single = 0.1" >/dev/null

# Archives that hold one file that can become a map, with what belongs to it.
mkdir archive
# Only the files beside it say where this GeoTIFF lies.
GDAL_PAM_ENABLED=YES gdal_translate -q -co PROFILE=BASELINE -co TFW=YES "$data/landcover-classes-uint8.tif" archive/placed.tif
python3 - "$data" <<'PY'
import re, struct, sys, zipfile
data = sys.argv[1]
def make(name, entries):
    with zipfile.ZipFile(name, "w", zipfile.ZIP_DEFLATED) as archive:
        for entry, content in entries:
            archive.writestr(zipfile.ZipInfo(entry), content, zipfile.ZIP_DEFLATED)
def read(path):
    return open(path, "rb").read()
tif = read("archive/placed.tif")
make("raster.zip", [
    ("Land cover /Classes.TIF", tif),
    ("Land cover /Classes.TFW", read("archive/placed.tfw")),
    ("Land cover /Classes.TIF.aux.xml", read("archive/placed.tif.aux.xml")),
    # Never read, because the map gets overviews of its own.
    ("Land cover /Classes.TIF.ovr", b"not a TIFF"),
    ("Land cover /classes.csv", b"code,name\n10,Trees\n"),
    ("Land cover /readme.txt", b"About this file"),
    ("__MACOSX/Land cover /._Classes.TIF", b"junk"),
])
for name, source in (("netcdf", "sea-surface-temperature.nc"), ("geopackage", "europe.gpkg"), ("geojson", "rivers.geojson")):
    make(f"{name}.zip", [(f"folder/{source}", read(f"{data}/{source}"))])
make("two-maps.zip", [("a.tif", tif), ("b.gpkg", read(f"{data}/europe.gpkg"))])
make("empty-tif.zip", [("a.tif", b"")])
make("empty-geojson.zip", [("a.geojson", b"")])
make("long-ending.zip", [("a.tiff", tif), ("a.tiffw", read("archive/placed.tfw")),
                         # Without the place, which only the world file may give.
                         ("a.tiff.aux.xml", re.sub(rb"<GeoTransform>.*</GeoTransform>", b"", read("archive/placed.tif.aux.xml")))])
named = b'<PAMDataset><Metadata domain="OVERVIEWS"><MDI key="OVERVIEW_FILE">other.vrt</MDI></Metadata></PAMDataset>'
make("other-overviews.zip", [("a.tif", read(f"{data}/elevation-float32.tif")), ("a.tif.aux.xml", named)])
# The table of contents claims a size that is not the file's.
def claim(name, size):
    make(name, [("large.tif", bytes(100_000))])
    content = bytearray(read(name))
    struct.pack_into("<I", content, content.index(b"PK\x01\x02") + 24, size)
    open(name, "wb").write(content)
claim("claims-too-much.zip", 4_000_000_000)
claim("claims-too-little.zip", 100)
PY

# A layer that is a view which needs SpatiaLite.
cp "$data/europe.gpkg" view.gpkg
chmod u+w view.gpkg
ogrinfo -q view.gpkg -sql "CREATE VIEW centres AS SELECT fid AS OGC_FID, ST_Centroid(geom) AS geom FROM countries" >/dev/null
ogrinfo -q view.gpkg -sql "INSERT INTO gpkg_contents (table_name, data_type, identifier, srs_id) SELECT 'centres', 'features', 'centres', srs_id FROM gpkg_contents WHERE table_name = 'countries'" >/dev/null
ogrinfo -q view.gpkg -sql "INSERT INTO gpkg_geometry_columns SELECT 'centres', 'geom', 'POINT', srs_id, 0, 0 FROM gpkg_geometry_columns WHERE table_name = 'countries'" >/dev/null

# A view without shapes that cannot be read, which was never going to be on the map.
cp "$data/europe.gpkg" stale-view.gpkg
chmod u+w stale-view.gpkg
ogrinfo -q stale-view.gpkg -sql "CREATE VIEW stale AS SELECT fid, ST_Perimeter(geom) AS length FROM countries" >/dev/null
