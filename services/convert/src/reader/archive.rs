//! Picks the one file of a zip archive that can become a map, when it holds no shapefile, and
//! unpacks it with the files that belong to it.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use zip::ZipArchive;

use super::{Refusal, plain_name, refuse};
use crate::formats::Format;

const TOO_MANY: &str = "This archive holds more than one file that can become a map. Zip one file, with the files that belong to it, and upload that";
const TOO_LARGE: &str = "This archive unpacks to far more than its size suggests";
const DAMAGED: &str = "This file is damaged or is not a zip archive";

/// An archive may unpack to this much, however small it is.
const ALWAYS_UNPACKED: u64 = 2 << 30;
/// Rasters of few values compress very well, but not better than this.
const MOST_EXPANSION: u64 = 200;

/// The files that may lie beside a GeoTIFF, by what follows its name without or with its ending.
/// Overviews are left out, because the map gets its own.
const WORLD_FILES: [&str; 4] = ["tfw", "tifw", "tiffw", "wld"];
/// The GeoTIFF driver does not read the two tables, but they belong to the file.
const BESIDE_TIFF: [&str; 3] = ["aux.xml", "vat.dbf", "vat.cpg"];

#[derive(Serialize, Deserialize)]
pub struct Member {
    pub format: Format,
    /// What the files claim to unpack to.
    pub bytes: u64,
}

struct Picked {
    format: Format,
    /// The place of each file in the archive, its claimed size, and the name it gets.
    files: Vec<(usize, u64, String)>,
}

/// Nothing if the archive holds a shapefile, or no file that can become a map.
pub(super) fn find(source: &str) -> Result<Option<Member>, Refusal> {
    let picked = pick(&mut open(source)?, source)?;
    Ok(picked.map(|picked| Member {
        format: picked.format,
        bytes: picked
            .files
            .iter()
            .fold(0, |sum, (_, size, _)| sum.saturating_add(*size)),
    }))
}

/// Writes the files into a new folder, under names that the archive has no say in.
pub(super) fn unpack(source: &str, folder: &str) -> Result<(), Refusal> {
    let mut archive = open(source)?;
    let Some(picked) = pick(&mut archive, source)? else {
        return Err(refuse(DAMAGED));
    };
    fs::create_dir(folder)?;
    for (number, size, name) in picked.files {
        let entry = archive.by_index(number).map_err(|_| refuse(DAMAGED))?;
        let mut file = File::create(Path::new(folder).join(name))?;
        copy_exactly(entry, &mut file, size)?;
    }
    Ok(())
}

fn open(source: &str) -> Result<ZipArchive<File>, Refusal> {
    ZipArchive::new(File::open(source)?).map_err(|_| refuse(DAMAGED))
}

/// Refuses an entry that is damaged or is not as large as the archive says, which was what
/// the worker set space aside for.
fn copy_exactly(mut entry: impl Read, file: &mut File, size: u64) -> Result<(), Refusal> {
    let mut buffer = [0; 64 * 1024];
    let mut written = 0_u64;
    loop {
        let read = entry.read(&mut buffer).map_err(|_| refuse(DAMAGED))?;
        if read == 0 {
            break;
        }
        written += read as u64;
        if written > size {
            return Err(refuse(DAMAGED));
        }
        file.write_all(&buffer[..read])?;
    }
    if written != size {
        return Err(refuse(DAMAGED));
    }
    Ok(())
}

fn pick(archive: &mut ZipArchive<File>, source: &str) -> Result<Option<Picked>, Refusal> {
    let mut entries = Vec::new();
    for number in 0..archive.len() {
        let entry = archive.by_index_raw(number).map_err(|_| refuse(DAMAGED))?;
        let stored = entry.name().map_err(|_| refuse(DAMAGED))?;
        if let Some(name) = plain_name(&stored) {
            entries.push((number, name, entry.size()));
        }
    }

    let mut maps = Vec::new();
    for (number, name, size) in &entries {
        let Some((stem, ending)) = name.rsplit_once('.') else {
            continue;
        };
        let format = match ending.to_ascii_lowercase().as_str() {
            "shp" => return Ok(None),
            "tif" | "tiff" => Format::Geotiff,
            "nc" => Format::Netcdf,
            "gpkg" => Format::Gpkg,
            "geojson" => Format::Geojson,
            _ => continue,
        };
        maps.push((format, *number, name, stem, *size));
    }
    let (format, number, name, stem, size) = match maps[..] {
        [] => return Ok(None),
        [map] => map,
        _ => return Err(refuse(TOO_MANY)),
    };

    let mut files = vec![(number, size, format.source().to_owned())];
    if format == Format::Geotiff {
        // GDAL takes no notice of the case of these names, and neither does this.
        let name = name.to_lowercase();
        let stem = stem.to_lowercase();
        let beside = |other: &str| {
            let other = other.to_lowercase();
            let world = WORLD_FILES.iter().find(|ending| other == format!("{stem}.{ending}"));
            let named = BESIDE_TIFF.iter().find(|ending| other == format!("{name}.{ending}"));
            world
                // GDAL looks for no `.tiffw` beside `source.tif`.
                .map(|ending| format!("source.{}", if *ending == "tiffw" { "tfw" } else { ending }))
                .or_else(|| named.map(|ending| format!("source.tif.{ending}")))
        };
        for (number, other, size) in &entries {
            if let Some(target) = beside(other)
                && !files.iter().any(|(_, _, taken)| *taken == target)
            {
                files.push((*number, *size, target));
            }
        }
    }

    let claimed = files.iter().fold(0_u64, |sum, (_, size, _)| sum.saturating_add(*size));
    let length = fs::metadata(source)?.len();
    if claimed > ALWAYS_UNPACKED.max(length.saturating_mul(MOST_EXPANSION)) {
        return Err(refuse(TOO_LARGE));
    }
    Ok(Some(Picked { format, files }))
}
