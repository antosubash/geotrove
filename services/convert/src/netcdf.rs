//! Makes one map for each variable and time step of a NetCDF file.

mod axes;
mod header;
mod time;
mod unpack;

use std::collections::HashMap;
use std::fs;

use serde::Serialize;

use crate::grid::Grid;
use crate::job::{Failure, Tools};
use crate::raster::{self, EmptyPixels, Info, PICKED};
use header::{Header, Variable};
use unpack::Sample;

/// More maps than anyone can look through, and each takes a while to make.
const MOST_MAPS: usize = 1000;
/// Enough for good percentiles over all steps of a variable.
const SAMPLE_VALUES: u64 = 4_000_000;
/// In bytes.
const MOST_READ_AT_ONCE: u64 = 1 << 29;
/// The values of some steps, as the file stores them.
const STORED: &str = "stored";
/// The same values as they are meant, in an ENVI file that GDAL reads.
const VALUES: &str = "values";

pub struct Plan {
    /// The uncompressed size of all maps, without overviews, and of what is made on the way.
    pub bytes: u64,
    variables: Vec<Variable>,
    /// One for each variable.
    grids: Vec<Grid>,
    left_out: Vec<String>,
}

impl Plan {
    /// The names of the maps, in the order of the variables and their time steps.
    pub fn outputs(&self) -> Vec<String> {
        let maps = self.variables.iter().enumerate();
        maps.flat_map(|(v, variable)| (0..variable.times.len()).map(move |t| map_name(v, t)))
            .collect()
    }
}

fn map_name(variable: usize, step: usize) -> String {
    format!("raster-{variable}-{step}.tif")
}

pub fn plan(tools: &Tools) -> Result<Plan, Failure> {
    let Header { variables, left_out } = header::read(tools, MOST_MAPS)?;
    let mut grids = Vec::new();
    let mut bytes: u64 = 0;
    let mut on_the_way = 0;
    // Variables mostly share a grid, which takes a few programs to find.
    let mut found: HashMap<String, usize> = HashMap::new();
    for variable in &variables {
        let grid = match found.get(&variable.area.key()) {
            Some(&index) => {
                let grid: &Grid = &grids[index];
                grid.clone()
            }
            None => {
                unpack::blank(tools, VALUES, variable)?;
                let picked = pick(tools, variable)?;
                Grid::of(tools, &picked)?
            }
        };
        found.entry(variable.area.key()).or_insert(grids.len());
        let each = grid.pixels().saturating_mul(variable.pixel_bytes());
        bytes = bytes.saturating_add(each.saturating_mul(variable.times.len() as u64));
        // The steps read at once, as copied and as stored, each in up to eight bytes for each
        // value, and one step as it is meant.
        let held = 2 * steps_at_once(variable) as u64 + 1;
        on_the_way = on_the_way.max(variable.area.pixels().saturating_mul(8 * held));
        grids.push(grid);
    }
    Ok(Plan {
        bytes: bytes.saturating_add(on_the_way),
        variables,
        grids,
        left_out,
    })
}

/// As many steps as the file compresses together, if they are not too large for the disk.
fn steps_at_once(variable: &Variable) -> usize {
    let fit = MOST_READ_AT_ONCE / variable.area.pixels().saturating_mul(8).max(1);
    variable
        .chunk_steps
        .min(fit)
        .clamp(1, variable.times.len().max(1) as u64) as usize
}

/// Makes `picked.vrt`, which says where on the Earth the values lie.
fn pick(tools: &Tools, variable: &Variable) -> Result<Info, Failure> {
    let [west, north, east, south] = variable.area.corners().map(|corner| corner.to_string());
    let args = [
        "-if",
        "ENVI",
        "-of",
        "VRT",
        "-a_nodata",
        "nan",
        "-a_srs",
        &variable.area.system,
        "-a_ullr",
        &west,
        &north,
        &east,
        &south,
        VALUES,
        PICKED,
    ];
    if tools.gdal(raster::PICKED_DRIVERS, "gdal_translate", &args)?.code != 0 {
        return Err(Failure::refused("This file has no coordinate system that can be used"));
    }
    raster::info(tools, raster::PICKED_DRIVERS, &[PICKED])
}

#[derive(Serialize)]
pub struct Meta {
    /// What a raster has, about the first map.
    #[serde(flatten)]
    raster: raster::Meta,
    series: Series,
}

#[derive(Serialize)]
struct Series {
    variables: Vec<Mapped>,
    left_out: Vec<String>,
}

#[derive(Serialize)]
struct Mapped {
    name: String,
    title: String,
    unit: Option<String>,
    level: Option<String>,
    /// Percentiles over all steps, so that colours do not jump.
    min: f64,
    max: f64,
    /// Nothing for a variable that has no time.
    times: Vec<Option<String>>,
}

pub fn convert(tools: &Tools, plan: Plan) -> Result<Meta, Failure> {
    let mut first = None;
    let mut mapped = Vec::new();
    let mut has_values = false;
    for (v, (variable, grid)) in plan.variables.iter().zip(&plan.grids).enumerate() {
        let steps = variable.times.len();
        let pixels = variable.area.pixels();
        let mut sample = Sample::new(
            pixels.saturating_mul(steps as u64),
            SAMPLE_VALUES,
            variable.area.size[0],
        );
        let at_once = steps_at_once(variable);
        for t in 0..steps {
            if t % at_once == 0 {
                unpack::read(tools, variable, t..steps.min(t + at_once), STORED)?;
            }
            unpack::step(tools, variable, t % at_once, STORED, VALUES, &mut sample)?;
            if t == 0 {
                let picked = pick(tools, variable)?;
                raster::warp(tools, grid, EmptyPixels::NotANumber)?;
                first.get_or_insert((picked, v));
            }
            raster::write_map(tools, grid, &map_name(v, t))?;
        }
        let range = sample.range();
        has_values |= range.is_some();
        let (min, max) = range.unwrap_or_default();
        mapped.push(Mapped {
            name: variable.name.clone(),
            title: variable.title.clone(),
            unit: variable.unit.clone(),
            level: variable.level.clone(),
            min,
            max,
            times: variable.times.clone(),
        });
    }
    for file in [STORED, VALUES] {
        fs::remove_file(tools.work().join(file))?;
    }
    if !has_values {
        return Err(Failure::refused(raster::NOTHING_TO_SHOW));
    }
    let ((picked, v), main) = (first.ok_or_else(header::no_map)?, &mapped[0]);
    let raster = raster::meta(tools, &map_name(v, 0), &plan.grids[v], &picked, (main.min, main.max))?;
    Ok(Meta {
        raster,
        series: Series {
            variables: mapped,
            left_out: plan.left_out,
        },
    })
}
