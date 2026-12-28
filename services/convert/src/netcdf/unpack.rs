//! Turns the numbers that a NetCDF file stores into the values that they stand for.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::PathBuf;

use super::header::Variable;
use crate::job::{Failure, Tools};
use crate::raster;

/// How a value is stored, and which stored numbers mean that there is none.
pub struct Packing {
    pub scale: f64,
    pub offset: f64,
    pub empty: Vec<f64>,
    /// The smallest and largest stored number that counts.
    pub valid: [f64; 2],
    /// Stored as decimal numbers, of which the file writes its limits with fewer digits.
    pub decimal: bool,
    /// Whether the map holds numbers of eight bytes.
    pub wide: bool,
}

impl Packing {
    fn value(&self, stored: f64) -> f64 {
        let is_the_same =
            |other: f64| stored == other || (self.decimal && (stored - other).abs() <= other.abs() * 1e-7);
        let [least, most] = self.valid;
        let outside = (stored < least && !is_the_same(least)) || (stored > most && !is_the_same(most));
        if stored.is_nan() || outside || self.empty.iter().any(|&empty| is_the_same(empty)) {
            return f64::NAN;
        }
        stored * self.scale + self.offset
    }
}

/// Removes what a program in the sandbox may have left under this name, such as a link that leads
/// out of the job, and makes a new file.
fn create(tools: &Tools, name: &str) -> io::Result<File> {
    let path: PathBuf = tools.work().join(name);
    match fs::remove_file(&path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    OpenOptions::new().write(true).create_new(true).open(path)
}

/// Says what the numbers in `name` are, so that GDAL reads them.
fn write_header(tools: &Tools, name: &str, variable: &Variable) -> io::Result<()> {
    let [width, height] = variable.area.size;
    let data_type = if variable.packing.wide { 5 } else { 4 };
    let header = format!(
        "ENVI\nsamples = {width}\nlines = {height}\nbands = 1\nheader offset = 0\nfile type = ENVI Standard\n\
         data type = {data_type}\ninterleave = bsq\nbyte order = 0\n"
    );
    create(tools, &format!("{name}.hdr"))?.write_all(header.as_bytes())
}

/// A file of the right size, for what needs the place of the values and not the values.
pub fn blank(tools: &Tools, name: &str, variable: &Variable) -> io::Result<()> {
    write_header(tools, name, variable)?;
    create(tools, name)?.set_len(variable.area.pixels().saturating_mul(variable.pixel_bytes()))
}

/// Some of the values of all steps of a variable, and the smallest and largest of them all.
pub struct Sample {
    every: u64,
    seen: u64,
    values: Vec<f64>,
    range: Option<(f64, f64)>,
}

impl Sample {
    /// `of` values come, of which at most `most` are kept.
    pub fn new(of: u64, most: u64, width: u64) -> Self {
        let mut every = of.div_ceil(most).max(1);
        // Or the sample would be taken from a few columns only.
        while every > 1 && common_divisor(every, width) > 1 {
            every += 1;
        }
        Self {
            every,
            seen: 0,
            values: Vec::new(),
            range: None,
        }
    }

    fn take(&mut self, value: f64) {
        self.seen += 1;
        if !value.is_finite() {
            return;
        }
        let (low, high) = self.range.unwrap_or((value, value));
        self.range = Some((low.min(value), high.max(value)));
        if self.seen.is_multiple_of(self.every) {
            self.values.push(value);
        }
    }

    /// The 2nd and 98th percentiles, or all that there is if the sample has missed the few values.
    /// Nothing if there is no value at all.
    pub fn range(mut self) -> Option<(f64, f64)> {
        raster::percentiles(&mut self.values).or(self.range)
    }
}

fn common_divisor(a: u64, b: u64) -> u64 {
    if b == 0 { a } else { common_divisor(b, a % b) }
}

/// Reads one time step from the source and writes its values to `values`.
pub fn step(
    tools: &Tools,
    variable: &Variable,
    step: usize,
    stored: &str,
    values: &str,
    sample: &mut Sample,
) -> Result<(), Failure> {
    let band = variable.band(step).to_string();
    let source = variable.source();
    let args = [
        "-if", "netCDF", "-of", "ENVI", "-ot", "Float64", "-b", &band, &source, stored,
    ];
    if tools.run("gdal_translate", &args)?.code != 0 {
        return Err(crate::formats::Format::Netcdf.damaged());
    }

    let path = tools.work().join(stored);
    let about = fs::symlink_metadata(&path)?;
    if !about.is_file() || about.len() != variable.area.pixels().saturating_mul(8) {
        return Err(io::Error::other("the step has the wrong size").into());
    }
    write_header(tools, values, variable)?;
    let mut input = BufReader::new(File::open(path)?);
    let mut output = BufWriter::new(create(tools, values)?);
    let mut number = [0; 8];
    for _ in 0..variable.area.pixels() {
        input.read_exact(&mut number)?;
        let value = variable.packing.value(f64::from_ne_bytes(number));
        // As the map holds it.
        let value = if variable.packing.wide {
            output.write_all(&value.to_le_bytes())?;
            value
        } else {
            let narrow = value as f32;
            output.write_all(&narrow.to_le_bytes())?;
            f64::from(narrow)
        };
        sample.take(value);
    }
    output.flush()?;
    Ok(())
}
