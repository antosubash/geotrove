//! NetCDF files, which become one map for each variable and time step.

mod support;

use std::f64::consts::PI;
use std::fs;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use serde_json::{Value, json};
use support::{Attempt, Converter, assert_close, data, fixture, gdalinfo, run};

/// Half the width of the web map, in metres.
const HALF_WORLD: f64 = 20_037_508.342_789_244;

/// Makes a NetCDF file from its description in the CDL language, which `ncgen` reads.
fn netcdf(folder: &tempfile::TempDir, name: &str, cdl: &str) -> PathBuf {
    let text = folder.path().join(format!("{name}.cdl"));
    let file = folder.path().join(format!("{name}.nc"));
    fs::write(&text, format!("netcdf {name} {{\n{cdl}\n}}\n")).unwrap();
    run(Command::new("ncgen").args(["-4", "-o"]).arg(&file).arg(&text));
    file
}

fn submit(converter: &Converter, file: &std::path::Path) -> Attempt {
    converter.hand_over(file, "source.nc", &json!({"kind": "raster", "format": "netcdf"}))
}

fn convert(converter: &Converter, file: &std::path::Path) -> Attempt {
    let attempt = submit(converter, file);
    attempt.go();
    attempt
}

/// What a map holds at a place on the web map, given in degrees. NaN where it is empty.
fn on_map(map: &str, longitude: f64, latitude: f64) -> f64 {
    let (x, y) = pixel_of(map, longitude, latitude);
    number(&["-valonly", map, &x.to_string(), &y.to_string()])
}

fn pixel_of(map: &str, longitude: f64, latitude: f64) -> (u64, u64) {
    let transform: [f64; 6] = serde_json::from_value(gdalinfo(map)["geoTransform"].clone()).unwrap();
    let x = longitude / 180.0 * HALF_WORLD;
    let y = latitude.to_radians().tan().asinh() / PI * HALF_WORLD;
    (
        ((x - transform[0]) / transform[1]) as u64,
        ((y - transform[3]) / transform[5]) as u64,
    )
}

/// The longitude and latitude of the middle of the pixel that holds a place.
fn middle_of_pixel(map: &str, longitude: f64, latitude: f64) -> (f64, f64) {
    let transform: [f64; 6] = serde_json::from_value(gdalinfo(map)["geoTransform"].clone()).unwrap();
    let (column, row) = pixel_of(map, longitude, latitude);
    let x = transform[0] + (column as f64 + 0.5) * transform[1];
    let y = transform[3] + (row as f64 + 0.5) * transform[5];
    (x / HALF_WORLD * 180.0, (y / HALF_WORLD * PI).sinh().atan().to_degrees())
}

fn number(args: &[&str]) -> f64 {
    let output = run(Command::new("gdallocationinfo").args(args));
    let text = String::from_utf8(output.stdout).unwrap();
    text.trim().parse().unwrap_or_else(|_| panic!("{args:?}: {text}"))
}

#[test]
fn sea_surface_temperature_becomes_four_maps_with_the_right_values() {
    let converter = Converter::start();
    let source = data("sea-surface-temperature.nc");
    let attempt = convert(&converter, &source);
    let meta = attempt.meta();

    let variables = meta["series"]["variables"].as_array().unwrap();
    let names: Vec<_> = variables.iter().map(|v| v["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["anom", "err", "ice", "sst"]);
    let sst = &variables[3];
    assert_eq!(sst["title"], "Daily sea surface temperature");
    assert_eq!(sst["unit"], "Celsius");
    assert_eq!(sst["level"], Value::Null);
    assert_eq!(sst["times"], json!(["2020-01-01T12:00:00"]));
    let (min, max) = (sst["min"].as_f64().unwrap(), sst["max"].as_f64().unwrap());
    assert!((-2.0..0.0).contains(&min) && (27.0..31.0).contains(&max), "{sst}");
    assert_eq!(meta["series"]["left_out"], json!([]));
    // The rest is about the first map.
    assert_eq!(meta["dtype"], "float32");
    assert_eq!(meta["bands"], 1);
    assert_eq!(meta["nodata"], "NaN");
    assert_eq!(meta["source"]["crs"], "EPSG:4326");
    assert_eq!(
        (&meta["source"]["width"], &meta["source"]["height"]),
        (&json!(1440), &json!(720))
    );
    assert_eq!(meta["min"], variables[0]["min"]);
    assert_close(&meta["bounds"], &[-180.0, -85.0511, 180.0, 85.0511], 0.001);

    for (v, name) in names.iter().enumerate() {
        let map = attempt.output(&format!("raster-{v}-0.tif"));
        let variable = format!("NETCDF:{}:{name}", source.display());
        // Both sides of longitude 180 and of 0, and the ice near the poles.
        for (longitude, latitude) in [
            (-179.9, 0.3),
            (179.9, 0.3),
            (-0.1, -30.2),
            (0.1, -30.2),
            (-140.0, 20.0),
            (20.0, -72.0),
            (-40.0, 78.0),
        ] {
            let (longitude_of_pixel, latitude_of_pixel) = middle_of_pixel(&map, longitude, latitude);
            // The source counts from 0 to 360 degrees, in quarters of a degree from the north.
            let column = (longitude_of_pixel.rem_euclid(360.0) / 0.25) as u64;
            let row = ((90.0 - latitude_of_pixel) / 0.25) as u64;
            let stored = number(&["-valonly", &variable, &column.to_string(), &row.to_string()]);
            let value = on_map(&map, longitude, latitude);
            if stored == -999.0 {
                assert!(value.is_nan(), "{name} at {longitude} {latitude}: {value}");
            } else {
                assert!(
                    (value - stored * 0.01).abs() < 1e-5,
                    "{name} at {longitude} {latitude}: {value}, not {}",
                    stored * 0.01
                );
            }
        }
    }
}

/// Two times and two depths on a grid of three by four places, each ten degrees apart.
const LEVELS_AND_TIMES: &str = r#"
dimensions: time = 2 ; depth = 2 ; lat = 3 ; lon = 4 ; nv = 2 ;
variables:
 double time(time) ; time:units = "hours since 2000-02-28 00:00:00" ; time:calendar = "360_day" ;
 float depth(depth) ; depth:units = "m" ; depth:positive = "down" ;
 float lat(lat) ; lat:units = "degrees_north" ;
 float lon(lon) ; lon:units = "degrees_east" ;
 short t(time, depth, lat, lon) ;
  t:long_name = "Temperature" ; t:units = "Celsius" ; t:scale_factor = 0.5f ; t:add_offset = 10.f ;
  t:_FillValue = -999s ; t:missing_value = -998s ; t:valid_range = 0s, 100s ;
 double lat_bnds(lat, nv) ;
data:
 time = 0, 24 ; depth = 0, 10 ; lat = -10, 0, 10 ; lon = 0, 10, 20, 30 ;
 t = 0,1,2,3, 4,5,6,7, 8,9,10,11,
     20,21,22,23, 24,25,26,27, 28,29,30,31,
     -999,-998,-5,101, 44,45,46,47, 48,49,50,51,
     60,61,62,63, 64,65,66,67, 68,69,70,71 ;
"#;

#[test]
fn each_time_and_depth_is_a_map_of_its_own() {
    let converter = Converter::start();
    let folder = tempfile::tempdir().unwrap();
    let attempt = convert(&converter, &netcdf(&folder, "levels", LEVELS_AND_TIMES));
    let meta = attempt.meta();
    let variables = meta["series"]["variables"].as_array().unwrap();
    let titles: Vec<_> = variables.iter().map(|v| (&v["title"], &v["level"])).collect();
    assert_eq!(
        titles,
        [
            (&json!("Temperature at 0 m"), &json!("0 m")),
            (&json!("Temperature at 10 m"), &json!("10 m"))
        ]
    );
    for variable in variables {
        assert_eq!(variable["name"], "t");
        assert_eq!(variable["times"], json!(["2000-02-28T00:00:00", "2000-02-29T00:00:00"]));
    }
    assert_eq!(meta["series"]["left_out"], json!(["lat_bnds"]));

    // The first stored number of each map lies at 10° south, and the last at 10° north.
    for (v, t, first) in [(0, 0, 0.0), (1, 0, 20.0), (0, 1, 40.0), (1, 1, 60.0)] {
        let map = attempt.output(&format!("raster-{v}-{t}.tif"));
        for (row, latitude) in [-10.0, 0.0, 10.0].into_iter().enumerate() {
            for (column, longitude) in [0.0, 10.0, 20.0, 30.0].into_iter().enumerate() {
                let stored = first + (row * 4 + column) as f64;
                let value = on_map(&map, longitude, latitude);
                // The fill value, the missing value and two numbers outside the valid range.
                if (v, t, row) == (0, 1, 0) {
                    assert!(value.is_nan(), "{value}");
                } else {
                    assert_eq!(value, stored * 0.5 + 10.0, "map {v} {t} at {longitude} {latitude}");
                }
            }
        }
    }
    // Over both steps of a variable.
    assert_eq!(variables[0]["min"], 10.0);
    assert!(variables[0]["max"].as_f64().unwrap() >= 34.0);
}

#[test]
fn decimal_numbers_of_eight_bytes_stay_so_and_fill_values_are_empty() {
    let converter = Converter::start();
    let folder = tempfile::tempdir().unwrap();
    let file = netcdf(
        &folder,
        "wide",
        r#"
dimensions: lat = 2 ; lon = 2 ;
variables:
 double lat(lat) ; lat:units = "degree_north" ;
 double lon(lon) ; lon:units = "degree_east" ;
 double p(lat, lon) ;
 float q(lat, lon) ; q:valid_min = -1.5f ; q:valid_max = 1.5f ;
data:
 lat = 10, 0 ; lon = 0, 10 ;
 p = 1.000000000001, _, 3, 4 ;
 q = -1.5, 1.5, 1.6, _ ;
"#,
    );
    let attempt = convert(&converter, &file);
    let meta = attempt.meta();
    assert_eq!(meta["dtype"], "float64");
    assert_eq!(meta["series"]["variables"][0]["times"], json!([null]));
    let p = attempt.output("raster-0-0.tif");
    assert_eq!(on_map(&p, 0.0, 10.0), 1.000_000_000_001);
    assert!(on_map(&p, 10.0, 10.0).is_nan());
    assert_eq!(on_map(&p, 10.0, 0.0), 4.0);
    let q = attempt.output("raster-1-0.tif");
    assert_eq!(gdalinfo(&q)["bands"][0]["type"], "Float32");
    assert_eq!((on_map(&q, 0.0, 10.0), on_map(&q, 10.0, 10.0)), (-1.5, 1.5));
    assert!(on_map(&q, 0.0, 0.0).is_nan() && on_map(&q, 10.0, 0.0).is_nan());
}

#[test]
fn a_projected_grid_is_placed_by_the_system_that_the_file_names() {
    let converter = Converter::start();
    let folder = tempfile::tempdir().unwrap();
    let file = netcdf(
        &folder,
        "utm",
        r#"
dimensions: y = 2 ; x = 2 ;
variables:
 double y(y) ; y:units = "m" ; y:standard_name = "projection_y_coordinate" ;
 double x(x) ; x:units = "m" ; x:standard_name = "projection_x_coordinate" ;
 int crs ; crs:grid_mapping_name = "transverse_mercator" ; crs:longitude_of_central_meridian = 15. ;
  crs:latitude_of_projection_origin = 0. ; crs:scale_factor_at_central_meridian = 0.9996 ;
  crs:false_easting = 500000. ; crs:false_northing = 0. ;
  crs:semi_major_axis = 6378137. ; crs:inverse_flattening = 298.257223563 ;
 short h(y, x) ; h:grid_mapping = "crs" ;
data:
 y = 5360000, 5350000 ; x = 530000, 540000 ;
 h = 1, 2, 3, 4 ;
"#,
    );
    let attempt = convert(&converter, &file);
    let meta = attempt.meta();
    assert_close(&meta["bounds"], &[15.337, 48.258, 15.607, 48.438], 0.002);
    assert_eq!(on_map(&attempt.output("raster-0-0.tif"), 15.405, 48.39), 1.0);
}

#[test]
fn what_cannot_be_put_on_a_map_is_refused_with_a_reason() {
    let converter = Converter::start();
    let folder = tempfile::tempdir().unwrap();
    let no_map = netcdf(
        &folder,
        "no-map",
        "dimensions: time = 3 ; variables: double time(time) ; time:units = \"days since 2000-01-01\" ; float v(time) ;",
    );
    let curved = netcdf(
        &folder,
        "curved",
        r#"
dimensions: j = 2 ; i = 2 ;
variables:
 float lat(j, i) ; lat:units = "degrees_north" ;
 float lon(j, i) ; lon:units = "degrees_east" ;
 float v(j, i) ; v:coordinates = "lon lat" ;
data: lat = 1, 2, 3, 4 ; lon = 1, 2, 3, 4 ; v = 1, 2, 3, 4 ;
"#,
    );
    let rotated = netcdf(
        &folder,
        "rotated",
        r#"
dimensions: rlat = 2 ; rlon = 2 ;
variables:
 float rlat(rlat) ; rlat:units = "degrees" ; rlat:standard_name = "grid_latitude" ;
 float rlon(rlon) ; rlon:units = "degrees" ; rlon:standard_name = "grid_longitude" ;
 int pole ; pole:grid_mapping_name = "rotated_latitude_longitude" ;
  pole:grid_north_pole_latitude = 39.25 ; pole:grid_north_pole_longitude = -162. ;
 float v(rlat, rlon) ; v:grid_mapping = "pole" ;
data: rlat = 1, 2 ; rlon = 1, 2 ; v = 1, 2, 3, 4 ;
"#,
    );
    let uneven = netcdf(
        &folder,
        "uneven",
        r#"
dimensions: lat = 3 ; lon = 2 ;
variables:
 float lat(lat) ; lat:units = "degrees_north" ;
 float lon(lon) ; lon:units = "degrees_east" ;
 float v(lat, lon) ;
data: lat = 0, 1, 10 ; lon = 1, 2 ; v = 1, 2, 3, 4, 5, 6 ;
"#,
    );
    let empty = netcdf(
        &folder,
        "empty",
        r#"
dimensions: lat = 2 ; lon = 2 ;
variables:
 float lat(lat) ; lat:units = "degrees_north" ;
 float lon(lon) ; lon:units = "degrees_east" ;
 float v(lat, lon) ;
data: lat = 0, 1 ; lon = 1, 2 ; v = _, _, _, _ ;
"#,
    );
    let many = netcdf(
        &folder,
        "many",
        r#"
dimensions: time = 1001 ; lat = 2 ; lon = 2 ;
variables:
 float lat(lat) ; lat:units = "degrees_north" ;
 float lon(lon) ; lon:units = "degrees_east" ;
 float v(time, lat, lon) ;
data: lat = 0, 1 ; lon = 1, 2 ;
"#,
    );
    let cut_short = folder.path().join("cut-short.nc");
    let whole = fs::read(data("sea-surface-temperature.nc")).unwrap();
    fs::write(&cut_short, &whole[..whole.len() / 2]).unwrap();
    let damaged = "This file is damaged or is not a NetCDF file";
    let curved_reason = "This file has a rotated or curved grid. Put it on a regular grid and upload it again";
    let cases = [
        (
            no_map,
            "This file has no map in it: no variable has values on a grid of longitude and latitude, or of x and y",
        ),
        (curved, curved_reason),
        (rotated, curved_reason),
        (
            uneven,
            "This file has a grid with uneven spacing. Put it on a regular grid and upload it again",
        ),
        (empty, "This file has nothing to show on a map"),
        (
            many,
            "This file would make 1001 maps, and at most 1000 can be made. \
             Split it, for example into one file for each year or each variable",
        ),
        // A GeoTIFF by another name, which only the NetCDF driver is asked about.
        (fixture("utm.tif"), damaged),
        (cut_short, damaged),
    ];
    for (file, reason) in cases {
        let attempt = convert(&converter, &file);
        assert_eq!(
            attempt.result(),
            json!({"ok": false, "reason": reason}),
            "{}",
            file.display()
        );
    }
}

#[test]
fn an_address_in_the_file_is_not_followed() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let address = format!("http://{}/data.nc", server.local_addr().unwrap());
    let converter = Converter::start();
    let folder = tempfile::tempdir().unwrap();
    let file = netcdf(
        &folder,
        "address",
        &format!(
            r#"
dimensions: lat = 2 ; lon = 2 ;
variables:
 float lat(lat) ; lat:units = "degrees_north" ;
 float lon(lon) ; lon:units = "degrees_east" ;
 float v(lat, lon) ; v:grid_mapping = "/vsicurl/{address}" ; v:coordinates = "{address}" ;
  v:long_name = "NETCDF:\"{address}\":v" ;
data: lat = 0, 1 ; lon = 1, 2 ; v = 1, 2, 3, 4 ;
"#
        ),
    );
    convert(&converter, &file).meta();
    assert!(server.accept().is_err(), "somebody called");
}

#[test]
fn the_space_that_is_set_aside_covers_a_thousand_maps() {
    let converter = Converter::start();
    let folder = tempfile::tempdir().unwrap();
    let values: Vec<String> = (0..4000).map(|value| value.to_string()).collect();
    let steps: Vec<String> = (0..1000).map(|step| step.to_string()).collect();
    let file = netcdf(
        &folder,
        "thousand",
        &format!(
            r#"
dimensions: time = 1000 ; lat = 2 ; lon = 2 ;
variables:
 double time(time) ; time:units = "days since 2000-01-01" ; time:calendar = "noleap" ;
 float lat(lat) ; lat:units = "degrees_north" ;
 float lon(lon) ; lon:units = "degrees_east" ;
 float v(time, lat, lon) ;
data: time = {} ; lat = 0, 1 ; lon = 1, 2 ; v = {} ;
"#,
            steps.join(", "),
            values.join(", ")
        ),
    );
    let attempt = submit(&converter, &file);
    let announced = attempt.json("size.json")["bytes"].as_u64().unwrap();
    attempt.go();
    // Two programs for each map, which takes longer than other files do.
    attempt.wait_at_most("result.json", Duration::from_secs(900));
    let meta = attempt.meta();
    let times = meta["series"]["variables"][0]["times"].as_array().unwrap();
    assert_eq!(times.len(), 1000);
    assert_eq!(times[999], "2002-09-27T00:00:00");
    let used: u64 = (0..1000)
        .map(|step| {
            fs::metadata(attempt.output(&format!("raster-0-{step}.tif")))
                .unwrap()
                .len()
        })
        .sum();
    // The worker reserves twice what is announced.
    assert!(used < announced, "{used} of {announced}");
}

#[test]
fn packed_coordinates_and_a_grid_from_east_to_west_are_placed_right() {
    let converter = Converter::start();
    let folder = tempfile::tempdir().unwrap();
    let packed = netcdf(
        &folder,
        "packed",
        r#"
dimensions: time = 2 ; depth = 2 ; lat = 2 ; lon = 2 ;
variables:
 short time(time) ; time:units = "days since 2000-01-01" ; time:add_offset = 1000. ; time:scale_factor = 10. ;
 short depth(depth) ; depth:units = "m" ; depth:scale_factor = 0.1 ;
 short lat(lat) ; lat:units = "degrees_north" ; lat:add_offset = 40. ; lat:scale_factor = 1. ;
 short lon(lon) ; lon:units = "degrees_east" ; lon:add_offset = 10. ; lon:scale_factor = 1. ;
 float v(time, depth, lat, lon) ;
data: time = 0, 1 ; depth = 0, 100 ; lat = 10, 0 ; lon = 0, 10 ;
 v = 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16 ;
"#,
    );
    let attempt = convert(&converter, &packed);
    let meta = attempt.meta();
    assert_close(&meta["bounds"], &[5.0, 35.0, 25.0, 55.0], 0.001);
    let second = &meta["series"]["variables"][1];
    assert_eq!(second["level"], "10 m");
    assert_eq!(second["times"], json!(["2002-09-27T00:00:00", "2002-10-07T00:00:00"]));
    assert_eq!(on_map(&attempt.output("raster-0-0.tif"), 10.0, 50.0), 1.0);

    let backwards = netcdf(
        &folder,
        "backwards",
        r#"
dimensions: lat = 2 ; lon = 4 ;
variables:
 float lat(lat) ; lat:units = "degrees_north" ;
 float lon(lon) ; lon:units = "degrees_east" ;
 float v(lat, lon) ; v:_FillValue = Infinityf ;
data: lat = 0, 10 ; lon = 30, 20, 10, 0 ; v = 1, 2, 3, _, 5, 6, 7, 8 ;
"#,
    );
    let attempt = convert(&converter, &backwards);
    attempt.meta();
    let map = attempt.output("raster-0-0.tif");
    assert_eq!((on_map(&map, 30.0, 0.0), on_map(&map, 10.0, 0.0)), (1.0, 3.0));
    assert!(on_map(&map, 0.0, 0.0).is_nan());
    assert_eq!(on_map(&map, 0.0, 10.0), 8.0);
}

#[test]
fn a_forecast_shows_the_time_of_its_values() {
    let converter = Converter::start();
    let folder = tempfile::tempdir().unwrap();
    let file = netcdf(
        &folder,
        "forecast",
        r#"
dimensions: reftime = 1 ; time = 2 ; lat = 2 ; lon = 2 ;
variables:
 double reftime(reftime) ; reftime:units = "days since 2000-01-01" ;
 double time(time) ; time:units = "days since 2000-01-01" ;
 float lat(lat) ; lat:units = "degrees_north" ;
 float lon(lon) ; lon:units = "degrees_east" ;
 float v(reftime, time, lat, lon) ; v:_ChunkSizes = 1, 2, 2, 2 ;
data: reftime = 0 ; time = 5, 6 ; lat = 0, 10 ; lon = 10, 20 ; v = 1, 2, 3, 4, 5, 6, 7, 8 ;
"#,
    );
    let attempt = convert(&converter, &file);
    let meta = attempt.meta();
    let variables = meta["series"]["variables"].as_array().unwrap();
    assert_eq!(variables.len(), 1);
    assert_eq!(variables[0]["level"], "reftime 2000-01-01T00:00:00");
    assert_eq!(
        variables[0]["times"],
        json!(["2000-01-06T00:00:00", "2000-01-07T00:00:00"])
    );
    // Both steps were read in one go.
    assert_eq!(on_map(&attempt.output("raster-0-1.tif"), 10.0, 0.0), 5.0);
}

#[test]
fn packed_projected_and_geostationary_grids_are_placed_where_they_are() {
    let converter = Converter::start();
    let folder = tempfile::tempdir().unwrap();
    // The same places as in the projected grid above, stored from north to south with a negative factor.
    let utm = netcdf(
        &folder,
        "packed-utm",
        r#"
dimensions: y = 2 ; x = 2 ;
variables:
 short y(y) ; y:units = "m" ; y:standard_name = "projection_y_coordinate" ;
  y:scale_factor = -10000. ; y:add_offset = 5350000. ;
 short x(x) ; x:units = "m" ; x:standard_name = "projection_x_coordinate" ;
  x:scale_factor = 10000. ; x:add_offset = 530000. ;
 int crs ; crs:grid_mapping_name = "transverse_mercator" ; crs:longitude_of_central_meridian = 15. ;
  crs:latitude_of_projection_origin = 0. ; crs:scale_factor_at_central_meridian = 0.9996 ;
  crs:false_easting = 500000. ; crs:false_northing = 0. ;
  crs:semi_major_axis = 6378137. ; crs:inverse_flattening = 298.257223563 ;
 short h(y, x) ; h:grid_mapping = "crs" ;
data:
 y = -1, 0 ; x = 0, 1 ;
 h = 1, 2, 3, 4 ;
"#,
    );
    let attempt = convert(&converter, &utm);
    let meta = attempt.meta();
    assert_close(&meta["bounds"], &[15.337, 48.258, 15.607, 48.438], 0.002);
    assert_eq!(on_map(&attempt.output("raster-0-0.tif"), 15.405, 48.39), 1.0);

    // Whole kilometres in metres, which GDAL unpacks itself.
    let thousands = netcdf(
        &folder,
        "thousands",
        &fs::read_to_string(folder.path().join("packed-utm.cdl"))
            .unwrap()
            .split_once('{')
            .unwrap()
            .1
            .trim_end()
            .trim_end_matches('}')
            .replace(
                "y:scale_factor = -10000. ; y:add_offset = 5350000.",
                "y:scale_factor = 1000. ; y:add_offset = 0.",
            )
            .replace(
                "x:scale_factor = 10000. ; x:add_offset = 530000.",
                "x:scale_factor = 1000. ; x:add_offset = 0.",
            )
            .replace("y = -1, 0 ; x = 0, 1 ;", "y = 5360, 5350 ; x = 530, 540 ;"),
    );
    let attempt = convert(&converter, &thousands);
    assert_close(&attempt.meta()["bounds"], &[15.337, 48.258, 15.607, 48.438], 0.002);

    // As weather satellites write it, in angles seen from the satellite.
    let geostationary = netcdf(
        &folder,
        "geostationary",
        r#"
dimensions: y = 2 ; x = 2 ;
variables:
 short y(y) ; y:units = "rad" ; y:standard_name = "projection_y_coordinate" ;
  y:scale_factor = -0.01f ; y:add_offset = 0.08f ;
 short x(x) ; x:units = "rad" ; x:standard_name = "projection_x_coordinate" ;
  x:scale_factor = 0.01f ; x:add_offset = -0.03f ;
 int sat ; sat:grid_mapping_name = "geostationary" ; sat:perspective_point_height = 35786023. ;
  sat:longitude_of_projection_origin = -75. ; sat:latitude_of_projection_origin = 0. ;
  sat:semi_major_axis = 6378137. ; sat:semi_minor_axis = 6356752.31414 ; sat:sweep_angle_axis = "x" ;
 short v(y, x) ; v:grid_mapping = "sat" ;
data:
 y = 0, 1 ; x = 0, 1 ;
 v = 1, 2, 3, 4 ;
"#,
    );
    let attempt = convert(&converter, &geostationary);
    let bounds: [f64; 4] = serde_json::from_value(attempt.meta()["bounds"].clone()).unwrap();
    // What GDAL says itself about this file.
    let source = format!("NETCDF:{}:v", geostationary.display());
    let output = run(Command::new("gdalwarp")
        .args(["-q", "-overwrite", "-of", "VRT", "-t_srs", "EPSG:4326"])
        .args([&source, "/vsistdout/"]));
    let expected = folder.path().join("expected.vrt");
    fs::write(&expected, output.stdout).unwrap();
    let corners = gdalinfo(expected.to_str().unwrap())["cornerCoordinates"].clone();
    let west_north: [f64; 2] = serde_json::from_value(corners["upperLeft"].clone()).unwrap();
    let east_south: [f64; 2] = serde_json::from_value(corners["lowerRight"].clone()).unwrap();
    let expected = [west_north[0], east_south[1], east_south[0], west_north[1]];
    for (side, (bound, expected)) in bounds.iter().zip(expected).enumerate() {
        assert!((bound - expected).abs() < 1.0, "side {side}: {bounds:?} and {expected}");
    }
}

#[test]
fn steps_that_the_file_compresses_together_come_out_in_their_order() {
    let converter = Converter::start();
    let folder = tempfile::tempdir().unwrap();
    // Two members, three steps in blocks of two, rows from the north and columns from the east.
    let values: Vec<String> = (0..24).map(|value| value.to_string()).collect();
    let file = netcdf(
        &folder,
        "chunked",
        &format!(
            r#"
dimensions: member = 2 ; time = 3 ; lat = 2 ; lon = 2 ;
variables:
 double time(time) ; time:units = "days since 2000-01-01" ;
 float lat(lat) ; lat:units = "degrees_north" ;
 float lon(lon) ; lon:units = "degrees_east" ;
 short v(member, time, lat, lon) ; v:scale_factor = 2. ; v:_ChunkSizes = 1, 2, 2, 2 ; v:_DeflateLevel = 1 ;
data: time = 0, 1, 2 ; lat = 10, 0 ; lon = 20, 10 ; v = {} ;
"#,
            values.join(", ")
        ),
    );
    let attempt = convert(&converter, &file);
    attempt.meta();
    for member in 0..2 {
        for step in 0..3 {
            let map = attempt.output(&format!("raster-{member}-{step}.tif"));
            let first = f64::from((member * 3 + step) * 4);
            // In the order of the file: 10° north before the equator, 20° east before 10°.
            for (at, (longitude, latitude)) in [(20.0, 10.0), (10.0, 10.0), (20.0, 0.0), (10.0, 0.0)]
                .into_iter()
                .enumerate()
            {
                assert_eq!(
                    on_map(&map, longitude, latitude),
                    (first + at as f64) * 2.0,
                    "{member} {step} {at}"
                );
            }
        }
    }
}
