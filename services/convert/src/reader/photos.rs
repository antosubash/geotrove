//! Unpacks photos and writes copies of them from the pixels alone, so that nothing else which the file
//! holds, such as the place, the camera's number or a small preview, can get into a copy.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::Path;

use exif::{Exif, In, Rational, Tag, Value};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, Rgb, RgbImage};
use moxcms::{ColorProfile, DataColorSpace, Layout, TransformOptions};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zip::ZipArchive;
use zip::read::ZipFileEntry;
use zune_core::bytestream::ZCursor;
use zune_core::colorspace::ColorSpace;
use zune_core::options::DecoderOptions;
use zune_jpeg::JpegDecoder;

use super::{Refusal, refuse};

/// Where the photos are unpacked to, in `work/`. Each gets a folder with a number as its name.
pub const FOLDER: &str = "photos";
pub const ORIGINAL: &str = "original.jpg";

/// The name, the longest side in pixels and the JPEG quality of each copy, from large to small.
pub const COPIES: [(&str, Option<u32>, u8); 3] =
    [("full", None, 90), ("medium", Some(1280), 85), ("small", Some(320), 80)];

const MOST_BYTES: u64 = 100 * 1000 * 1000;
/// Phones take up to 108 million, though most store 12. With this many, reading stays below the
/// memory that a reader may use.
const MOST_PIXELS: usize = 120_000_000;
const LONGEST_NAME: usize = 200;
const COVER: Rgb<u8> = Rgb([0, 0, 0]);

/// Left, top, right and bottom, from 0 to 1 from the top left corner.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Area(pub f64, pub f64, pub f64, pub f64);

impl Area {
    pub fn is_inside(self) -> bool {
        let Self(left, top, right, bottom) = self;
        0.0 <= left && left < right && right <= 1.0 && 0.0 <= top && top < bottom && bottom <= 1.0
    }
}

#[derive(Serialize, Deserialize)]
pub struct Contents {
    pub photos: usize,
    /// What the photos claim to unpack to.
    pub bytes: u64,
    pub archive_bytes: u64,
}

#[derive(Serialize, Deserialize)]
pub struct Unpacked {
    pub photos: Vec<Entry>,
    pub duplicates: usize,
    pub skipped: usize,
}

#[derive(Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    /// The photo, or why it could not be unpacked.
    pub stored: Result<Stored, String>,
}

#[derive(Serialize, Deserialize)]
pub struct Stored {
    /// The name of its folder.
    pub number: usize,
    pub checksum: String,
}

#[derive(Serialize, Deserialize)]
pub struct Copied {
    /// In pixels, after turning it upright.
    pub width: u32,
    pub height: u32,
    /// What the clock of the camera showed, such as `2024-05-31T14:03:00`. It names no time zone.
    pub taken_at: Option<String>,
    /// Longitude and latitude.
    pub position: Option<[f64; 2]>,
    /// Where the camera looked, in degrees clockwise from north. Some cameras mean magnetic north.
    pub direction: Option<f64>,
}

fn damaged() -> Refusal {
    refuse("This file is damaged or is not a zip archive")
}

/// The name of a photo without its folders, or `None` for anything else. It is only ever shown, and
/// never decides where a file goes.
fn photo_name(entry: &ZipFileEntry) -> Option<String> {
    let path = entry
        .name()
        .unwrap_or_else(|_| String::from_utf8_lossy(entry.name_raw()));
    let name = path.rsplit(['/', '\\']).next()?;
    let (_, ending) = name.rsplit_once('.')?;
    let is_photo = ["jpg", "jpeg"].contains(&ending.to_ascii_lowercase().as_str());
    // macOS adds files of its own next to each photo.
    if !is_photo || name.starts_with("._") {
        return None;
    }
    Some(name.chars().filter(|c| !c.is_control()).take(LONGEST_NAME).collect())
}

/// Reads the table of contents, without unpacking anything.
pub(super) fn list(source: &str) -> Result<Contents, Refusal> {
    let file = File::open(source)?;
    let archive_bytes = file.metadata()?.len();
    let archive = ZipArchive::new(file).map_err(|_| damaged())?;
    let mut contents = Contents {
        photos: 0,
        bytes: 0,
        archive_bytes,
    };
    // The reader keeps only the last of them.
    if archive.has_duplicate_names() {
        return Err(refuse(
            "This archive holds two files with the same name in the same folder",
        ));
    }
    for number in 0..archive.len() {
        // From the table of contents alone, so that one damaged photo does not hide the others.
        let entry = archive.by_index_data(number).map_err(|_| damaged())?;
        if photo_name(&entry).is_some() {
            contents.photos += 1;
            contents.bytes = contents.bytes.saturating_add(entry.size().min(MOST_BYTES));
        }
    }
    Ok(contents)
}

pub(super) fn unpack(source: &str, folder: &str) -> Result<Unpacked, Refusal> {
    let mut archive = ZipArchive::new(File::open(source)?).map_err(|_| damaged())?;
    fs::create_dir(folder)?;
    let mut unpacked = Unpacked {
        photos: Vec::new(),
        duplicates: 0,
        skipped: 0,
    };
    let mut seen = HashSet::new();
    for number in 0..archive.len() {
        let entry = archive.by_index_data(number).map_err(|_| damaged())?;
        let Some(name) = photo_name(&entry) else {
            unpacked.skipped += usize::from(!entry.is_dir());
            continue;
        };
        let (is_locked, size) = (entry.encrypted(), entry.size());
        let stored = if is_locked {
            Err("This photo is protected with a password".to_owned())
        } else if size > MOST_BYTES {
            Err("This photo is larger than 100 MB".to_owned())
        } else {
            store(&mut archive, number, size, &photo_folder(folder, number))?
        };
        if let Ok(stored) = &stored
            && !seen.insert(stored.checksum.clone())
        {
            fs::remove_dir_all(photo_folder(folder, number))?;
            unpacked.duplicates += 1;
            continue;
        }
        unpacked.photos.push(Entry { name, stored });
    }
    Ok(unpacked)
}

fn photo_folder(folder: &str, number: usize) -> String {
    format!("{folder}/{number}")
}

/// Unpacks one photo. The inner error is about the photo, the outer one about the disk.
fn store(archive: &mut ZipArchive<File>, number: usize, size: u64, folder: &str) -> io::Result<Result<Stored, String>> {
    let broken = || Ok(Err("This photo is damaged in the archive".to_owned()));
    let Ok(entry) = archive.by_index(number) else {
        return broken();
    };
    // One byte more than it claims shows that the claim was wrong.
    let mut entry = entry.take(size + 1);
    fs::create_dir(folder)?;
    let mut file = File::create(format!("{folder}/{ORIGINAL}"))?;
    let mut checksum = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    let mut written = 0;
    loop {
        let read = match entry.read(&mut buffer) {
            Ok(0) if written == size => break,
            Ok(read) if read > 0 && written + read as u64 <= size => read,
            _ => {
                fs::remove_dir_all(folder)?;
                return broken();
            }
        };
        file.write_all(&buffer[..read])?;
        checksum.update(&buffer[..read]);
        written += read as u64;
    }
    let checksum = checksum.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(Ok(Stored { number, checksum }))
}

/// Writes the copies of the photo in `folder` next to it.
pub(super) fn clean(folder: &str) -> Result<Copied, Refusal> {
    let folder = Path::new(folder);
    let (pixels, exif) = decode(&fs::read(folder.join(ORIGINAL))?)?;

    let mut photo = DynamicImage::ImageRgb8(pixels);
    let orientation = exif.as_ref().and_then(|exif| number(exif, Tag::Orientation));
    if let Some(orientation) = orientation
        .and_then(|value| u8::try_from(value).ok())
        .and_then(Orientation::from_exif)
    {
        photo.apply_orientation(orientation);
    }
    let (width, height) = (photo.width(), photo.height());
    write_copies(photo, folder)?;

    Ok(Copied {
        width,
        height,
        taken_at: exif.as_ref().and_then(taken_at),
        position: exif.as_ref().and_then(position),
        direction: exif.as_ref().and_then(direction),
    })
}

/// Writes the photo in all sizes. Each smaller copy is made from the larger one, so whatever is not in `photo` is in
/// none of them.
fn write_copies(mut photo: DynamicImage, folder: &Path) -> io::Result<()> {
    let side = photo.width().max(photo.height());
    for (name, longest, quality) in COPIES {
        if let Some(longest) = longest.filter(|&longest| longest < side) {
            photo = photo.resize(longest, longest, FilterType::CatmullRom);
        }
        let mut file = BufWriter::new(File::create(folder.join(format!("{name}.jpg")))?);
        JpegEncoder::new_with_quality(&mut file, quality)
            .encode_image(&photo)
            .map_err(io::Error::other)?;
        file.flush()?;
    }
    Ok(())
}

/// Writes copies of a photo to `folder` in which each area is one solid block. A blur can sometimes be undone.
///
/// `areas` is JSON. The photo is a clean copy already, so it says nothing about how to turn it.
pub(super) fn cover(photo: &str, areas: &str, folder: &str) -> Result<(), Refusal> {
    let areas: Vec<Area> = serde_json::from_str(areas).map_err(io::Error::from)?;
    fs::create_dir(folder)?;
    let (mut pixels, _) = decode(&fs::read(photo)?)?;
    let (width, height) = pixels.dimensions();
    // A pixel that an area only touches is covered too, and an area never vanishes between two pixels.
    let touched = |from: f64, to: f64, size: u32| {
        let first = (from * f64::from(size)) as u32;
        first..((to * f64::from(size)).ceil() as u32).max(first + 1).min(size)
    };
    for Area(left, top, right, bottom) in areas {
        for y in touched(top, bottom, height) {
            for x in touched(left, right, width) {
                pixels.put_pixel(x, y, COVER);
            }
        }
    }
    Ok(write_copies(pixels.into(), Path::new(folder))?)
}

/// The pixels in the colours that screens expect, and what the camera wrote about the photo.
pub(super) fn decode(file: &[u8]) -> Result<(RgbImage, Option<Exif>), Refusal> {
    let unreadable = |_| refuse("This photo is damaged or is not a JPEG file");
    let side = usize::from(u16::MAX);
    let options = DecoderOptions::default()
        // Otherwise the missing part of a photo that breaks off would be plain grey.
        .set_strict_mode(true)
        .set_max_width(side)
        .set_max_height(side)
        .jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(file), options);
    decoder.decode_headers().map_err(unreadable)?;
    let (width, height) = decoder.dimensions().ok_or_else(|| refuse("This photo is empty"))?;
    if width.saturating_mul(height) > MOST_PIXELS {
        return Err(refuse("This photo has more than 120 million pixels"));
    }
    if matches!(decoder.input_colorspace(), Some(ColorSpace::CMYK | ColorSpace::YCCK)) {
        return Err(refuse("This photo is stored in the colours of a printer (CMYK)"));
    }
    let mut pixels = vec![0; width * height * 3];
    decoder.decode_into(&mut pixels).map_err(unreadable)?;

    let exif = decoder.exif().and_then(|exif| {
        let mut reader = exif::Reader::new();
        // One broken entry says nothing about the others.
        reader.continue_on_error(true);
        let read = reader.read_raw(exif.clone());
        read.or_else(|error| error.distill_partial_result(|_| {})).ok()
    });
    let pixels = to_screen_colours(pixels, width, profile(&decoder.icc_profile(), exif.as_ref()));
    let pixels = RgbImage::from_raw(width as u32, height as u32, pixels);
    Ok((pixels.ok_or_else(|| io::Error::other("the size does not fit"))?, exif))
}

/// The colours the photo is stored in, if they are not the usual ones.
fn profile(icc: &Option<Vec<u8>>, exif: Option<&Exif>) -> Option<ColorProfile> {
    if let Some(icc) = icc {
        let profile = ColorProfile::new_from_slice(icc).ok()?;
        return (profile.color_space == DataColorSpace::Rgb).then_some(profile);
    }
    // Cameras do not store the profile of Adobe RGB, but give its short name.
    let name = exif?.get_field(Tag::InteroperabilityIndex, In::PRIMARY)?;
    matches!(&name.value, Value::Ascii(text) if text.first().is_some_and(|text| text.starts_with(b"R03")))
        .then(ColorProfile::new_adobe_rgb)
}

fn to_screen_colours(pixels: Vec<u8>, width: usize, profile: Option<ColorProfile>) -> Vec<u8> {
    let transform = profile.and_then(|profile| {
        let srgb = ColorProfile::new_srgb();
        let options = TransformOptions::default();
        // Fails for a profile that makes no sense. The numbers themselves are then the best guess.
        profile
            .create_transform_8bit(Layout::Rgb, &srgb, Layout::Rgb, options)
            .ok()
    });
    let Some(transform) = transform else {
        return pixels;
    };
    let mut pixels = pixels;
    let mut row = vec![0; width * 3];
    for line in pixels.chunks_exact_mut(width * 3) {
        if transform.transform(line, &mut row).is_ok() {
            line.copy_from_slice(&row);
        }
    }
    pixels
}

fn number(exif: &Exif, tag: Tag) -> Option<u32> {
    exif.get_field(tag, In::PRIMARY)?.value.get_uint(0)
}

fn rationals(exif: &Exif, tag: Tag) -> Option<&[Rational]> {
    match &exif.get_field(tag, In::PRIMARY)?.value {
        Value::Rational(values) => Some(values),
        _ => None,
    }
}

fn letter(exif: &Exif, tag: Tag) -> Option<u8> {
    match &exif.get_field(tag, In::PRIMARY)?.value {
        Value::Ascii(texts) => Some(texts.first()?.first()?.to_ascii_uppercase()),
        _ => None,
    }
}

fn taken_at(exif: &Exif) -> Option<String> {
    let Value::Ascii(texts) = &exif.get_field(Tag::DateTimeOriginal, In::PRIMARY)?.value else {
        return None;
    };
    let time = exif::DateTime::from_ascii(texts.first()?).ok()?;
    let days = match time.month {
        4 | 6 | 9 | 11 => 30,
        2 if time.year % 4 == 0 && (time.year % 100 != 0 || time.year % 400 == 0) => 29,
        2 => 28,
        _ => 31,
    };
    let is_possible = time.year > 0
        && (1..=12).contains(&time.month)
        && (1..=days).contains(&time.day)
        && time.hour < 24
        && time.minute < 60
        && time.second < 60;
    is_possible.then(|| {
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            time.year, time.month, time.day, time.hour, time.minute, time.second
        )
    })
}

/// Cameras without a signal write nothing, zeros or empty values, none of which is a place.
fn position(exif: &Exif) -> Option<[f64; 2]> {
    // V says that the camera had no signal when it wrote the place.
    if letter(exif, Tag::GPSStatus) == Some(b'V') {
        return None;
    }
    let longitude = degrees(exif, Tag::GPSLongitude, Tag::GPSLongitudeRef, b"EW")?;
    let latitude = degrees(exif, Tag::GPSLatitude, Tag::GPSLatitudeRef, b"NS")?;
    let is_place = longitude.abs() <= 180.0 && latitude.abs() <= 90.0 && (longitude, latitude) != (0.0, 0.0);
    is_place.then_some([longitude, latitude])
}

fn degrees(exif: &Exif, tag: Tag, side: Tag, [positive, negative]: &[u8; 2]) -> Option<f64> {
    let parts = rationals(exif, tag)?;
    let mut degrees = 0.0;
    for (part, unit) in parts.get(..3)?.iter().zip([1.0, 60.0, 3600.0]) {
        // Some cameras leave out the seconds as 0/0.
        if part.num != 0 || part.denom != 0 {
            degrees += part.to_f64() / unit;
        }
    }
    if !degrees.is_finite() || parts[0].denom == 0 {
        return None;
    }
    match letter(exif, side)? {
        side if side == *positive => Some(degrees),
        side if side == *negative => Some(-degrees),
        _ => None,
    }
}

fn direction(exif: &Exif) -> Option<f64> {
    let direction = rationals(exif, Tag::GPSImgDirection)?.first()?.to_f64();
    // Some write 360 for north.
    (0.0..=360.0).contains(&direction).then_some(direction % 360.0)
}
