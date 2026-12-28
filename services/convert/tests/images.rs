//! Archives of photos. None of the sample photos holds a place, so the tests write it into copies.

mod support;

use std::fs;
use std::io::{Cursor, Write};
use std::path::PathBuf;

use exif::experimental::Writer;
use exif::{Field, In, Rational, Tag, Value as Entry};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, Rgb, RgbImage};
use moxcms::ColorProfile;
use serde_json::{Value, json};
use support::{Attempt, Converter, data};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const EXIF: &[u8] = b"Exif\0\0";
const COPIES: [&str; 3] = ["small", "medium", "full"];

fn sample(name: &str) -> Vec<u8> {
    fs::read(data("images").join(name)).unwrap()
}

/// Adds a segment right after the start of a JPEG file.
fn with_segment(photo: &[u8], marker: u8, content: &[u8]) -> Vec<u8> {
    let length = u16::try_from(content.len() + 2).unwrap().to_be_bytes();
    [&photo[..2], &[0xFF, marker], &length, content, &photo[2..]].concat()
}

fn with_exif(photo: &[u8], entries: &[(Tag, Entry)]) -> Vec<u8> {
    let fields: Vec<_> = entries
        .iter()
        .map(|(tag, value)| Field {
            tag: *tag,
            ifd_num: In::PRIMARY,
            value: value.clone(),
        })
        .collect();
    let mut writer = Writer::new();
    fields.iter().for_each(|field| writer.push_field(field));
    let mut exif = Cursor::new(Vec::new());
    writer.write(&mut exif, false).unwrap();
    with_segment(photo, 0xE1, &[EXIF, &exif.into_inner()].concat())
}

fn text(text: &str) -> Entry {
    Entry::Ascii(vec![text.into()])
}

fn fractions(parts: &[(u32, u32)]) -> Entry {
    Entry::Rational(parts.iter().map(|&(num, denom)| Rational { num, denom }).collect())
}

/// Degrees, minutes and hundredths of a second, as cameras write a place.
fn place(longitude: ([u32; 3], &str), latitude: ([u32; 3], &str)) -> Vec<(Tag, Entry)> {
    let parts = |[degrees, minutes, hundredths]: [u32; 3]| fractions(&[(degrees, 1), (minutes, 1), (hundredths, 100)]);
    vec![
        (Tag::GPSLongitude, parts(longitude.0)),
        (Tag::GPSLongitudeRef, text(longitude.1)),
        (Tag::GPSLatitude, parts(latitude.0)),
        (Tag::GPSLatitudeRef, text(latitude.1)),
    ]
}

fn encoded(photo: &DynamicImage) -> Vec<u8> {
    let mut file = Vec::new();
    JpegEncoder::new_with_quality(&mut file, 95)
        .encode_image(photo)
        .unwrap();
    file
}

struct Folder(TempDir);

impl Folder {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn archive(&self, name: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let path = self.0.path().join(name);
        let mut archive = ZipWriter::new(fs::File::create(&path).unwrap());
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, content) in files {
            archive.start_file(*name, options).unwrap();
            archive.write_all(content).unwrap();
        }
        archive.finish().unwrap();
        path
    }
}

fn import(files: &[(&str, &[u8])]) -> (Converter, Attempt, Value) {
    let converter = Converter::start();
    let attempt = converter.submit_photos(&Folder::new().archive("photos.zip", files));
    attempt.go();
    let meta = attempt.meta();
    (converter, attempt, meta)
}

fn find<'a>(meta: &'a Value, name: &str) -> &'a Value {
    let photos = meta["photos"].as_array().unwrap();
    photos.iter().find(|photo| photo["name"] == name).unwrap()
}

fn copy_of(attempt: &Attempt, photo: &Value, copy: &str) -> Vec<u8> {
    let folder = photo["folder"].as_str().unwrap();
    fs::read(attempt.output(&format!("{folder}/{copy}.jpg"))).unwrap()
}

fn pixels(file: &[u8]) -> DynamicImage {
    image::load_from_memory(file).unwrap()
}

/// How far apart two photos of any size are, from 0 to 255.
fn difference(one: &DynamicImage, other: &DynamicImage) -> f64 {
    let tiny = |photo: &DynamicImage| photo.resize_exact(32, 32, FilterType::Triangle).to_rgb8();
    let (one, other) = (tiny(one), tiny(other));
    let values = one.as_raw().iter().zip(other.as_raw());
    values.map(|(a, b)| f64::from(a.abs_diff(*b))).sum::<f64>() / one.as_raw().len() as f64
}

#[test]
fn a_photo_keeps_its_place_time_and_direction_outside_the_copies() {
    let mut south_west = place(([70, 30, 3600], "W"), ([33, 15, 1800], "S"));
    south_west.push((Tag::DateTimeOriginal, text("2024:05:31 14:03:09")));
    south_west.push((Tag::GPSImgDirection, fractions(&[(27550, 100)])));
    let (_converter, attempt, meta) = import(&[
        (
            "trip/day 1/colosseum.jpg",
            &with_exif(&sample("colosseum.jpg"), &south_west),
        ),
        (
            "wall.JPEG",
            &with_exif(
                &sample("brick-wall.jpg"),
                &place(([16, 22, 0], "E"), ([48, 12, 0], "N")),
            ),
        ),
    ]);

    let photo = find(&meta, "colosseum.jpg");
    support::assert_close(&photo["position"], &[-70.51, -33.255], 1e-9);
    assert_eq!(photo["taken_at"], "2024-05-31T14:03:09");
    assert_eq!(photo["direction"], 275.5);
    assert_eq!((&photo["width"], &photo["height"]), (&json!(1024), &json!(768)));
    support::assert_close(&find(&meta, "wall.JPEG")["position"], &[16.0 + 22.0 / 60.0, 48.2], 1e-9);
    assert_eq!((&meta["duplicates"], &meta["skipped"]), (&json!(0), &json!(0)));

    let sizes = COPIES.map(|copy| {
        let copy = pixels(&copy_of(&attempt, photo, copy));
        assert!(difference(&copy, &pixels(&sample("colosseum.jpg"))) < 3.0);
        (copy.width(), copy.height())
    });
    assert_eq!(sizes, [(320, 240), (1024, 768), (1024, 768)]);
}

#[test]
fn a_photo_without_a_usable_place_says_so() {
    let photo = sample("statue-face.jpg");
    let mut no_signal = place(([16, 22, 0], "E"), ([48, 12, 0], "N"));
    no_signal.push((Tag::GPSStatus, text("V")));
    let mut no_side = place(([16, 22, 0], "E"), ([48, 12, 0], "N"));
    no_side.retain(|(tag, _)| *tag != Tag::GPSLongitudeRef);
    let empty = |mut entries: Vec<(Tag, Entry)>| {
        entries[0].1 = fractions(&[(0, 0), (0, 0), (0, 0)]);
        entries
    };
    let files = [
        ("none.jpg", photo.clone()),
        (
            "zero.jpg",
            with_exif(&photo, &place(([0, 0, 0], "E"), ([0, 0, 0], "N"))),
        ),
        ("no-signal.jpg", with_exif(&photo, &no_signal)),
        ("no-side.jpg", with_exif(&photo, &no_side)),
        (
            "empty.jpg",
            with_exif(&photo, &empty(place(([16, 0, 0], "E"), ([48, 0, 0], "N")))),
        ),
        (
            "off-the-earth.jpg",
            with_exif(&photo, &place(([16, 0, 0], "E"), ([91, 0, 0], "N"))),
        ),
        // On the equator is a place.
        (
            "equator.jpg",
            with_exif(&photo, &place(([16, 0, 0], "E"), ([0, 0, 0], "N"))),
        ),
        (
            "short-month.jpg",
            with_exif(&photo, &[(Tag::DateTimeOriginal, text("2023:02:29 14:03:09"))]),
        ),
        (
            "bad-time.jpg",
            with_exif(&photo, &[(Tag::DateTimeOriginal, text("2024:13:31 14:03:09"))]),
        ),
    ];
    let files: Vec<_> = files.iter().map(|(name, file)| (*name, &file[..])).collect();
    let (_converter, _, meta) = import(&files);
    for (name, _) in files {
        let photo = find(&meta, name);
        assert_eq!(photo["position"].is_null(), name != "equator.jpg", "{name}");
        assert!(photo["reason"].is_null() && photo["taken_at"].is_null(), "{name}");
    }
}

#[test]
fn a_photo_stored_on_its_side_is_upright_in_every_copy() {
    let upright = pixels(&sample("colosseum.jpg"));
    // 6 asks for a quarter turn to the right.
    let sideways = with_exif(
        &encoded(&upright.rotate270()),
        &[(Tag::Orientation, Entry::Short(vec![6]))],
    );
    let (_converter, attempt, meta) = import(&[("sideways.jpg", &sideways)]);
    for copy in COPIES {
        let copy = pixels(&copy_of(&attempt, &meta["photos"][0], copy));
        assert!(copy.width() > copy.height());
        assert!(difference(&copy, &upright) < 3.0);
    }
}

/// Names the segments up to the pixels, and gives what follows the end of the image.
fn anatomy(file: &[u8]) -> (Vec<u8>, &[u8]) {
    let (mut markers, mut position) = (Vec::new(), 2);
    loop {
        assert_eq!(file[position], 0xFF);
        let marker = file[position + 1];
        markers.push(marker);
        position += 2 + usize::from(u16::from_be_bytes([file[position + 2], file[position + 3]]));
        if marker == 0xDA {
            break;
        }
    }
    let end = file[position..]
        .windows(2)
        .position(|pair| pair == [0xFF, 0xD9])
        .unwrap();
    (markers, &file[position + end + 2..])
}

#[test]
fn copies_hold_nothing_but_the_pixels() {
    let secret = b"SECRET-OWNER";
    let photo = sample("garden-gnomes.jpg");
    let mut entries = place(([16, 22, 0], "E"), ([48, 12, 0], "N"));
    entries.push((Tag::Artist, text("SECRET-OWNER")));
    entries.push((Tag::BodySerialNumber, text("SECRET-OWNER")));
    let mut file = with_exif(&photo, &entries);
    let small_preview = [b"JFXX\0\x10", secret.as_slice()].concat();
    let xmp = [b"http://ns.adobe.com/xap/1.0/\0", secret.as_slice()].concat();
    let captions = [b"Photoshop 3.0\0", secret.as_slice()].concat();
    for (marker, content) in [
        (0xE0, &small_preview),
        (0xE1, &xmp),
        (0xED, &captions),
        (0xFE, &secret.to_vec()),
    ] {
        file = with_segment(&file, marker, content);
    }
    // Phones append a second picture or a short film.
    file.extend_from_slice(&photo);
    file.extend_from_slice(secret);

    let (_converter, attempt, meta) = import(&[("gnomes.jpg", &file)]);
    for copy in COPIES {
        let copy = copy_of(&attempt, &meta["photos"][0], copy);
        let (markers, rest) = anatomy(&copy);
        // JFIF, tables, the size and the pixels.
        assert!(
            markers
                .iter()
                .all(|marker| [0xE0, 0xDB, 0xC0, 0xC4, 0xDA].contains(marker)),
            "{markers:x?}"
        );
        assert_eq!(markers.iter().filter(|&&marker| marker == 0xE0).count(), 1);
        assert!(rest.is_empty());
        assert!(!copy.windows(secret.len()).any(|bytes| bytes == secret));
    }
    let folder = meta["photos"][0]["folder"].as_str().unwrap();
    assert!(fs::read(attempt.output(&format!("{folder}/original.jpg"))).unwrap() == file);
}

#[test]
fn colours_are_turned_into_those_of_screens() {
    let flat = encoded(&RgbImage::from_pixel(64, 64, Rgb([200, 120, 60])).into());
    let profile = [
        b"ICC_PROFILE\0\x01\x01",
        &ColorProfile::new_adobe_rgb().encode().unwrap()[..],
    ]
    .concat();
    let grey = encoded(&DynamicImage::ImageLuma8(pixels(&flat).to_luma8()));
    let (_converter, attempt, meta) = import(&[
        ("usual.jpg", &flat),
        ("profile.jpg", &with_segment(&flat, 0xE2, &profile)),
        (
            "broken-profile.jpg",
            &with_segment(&flat, 0xE2, b"ICC_PROFILE\0\x01\x01nonsense"),
        ),
        ("grey.jpg", &grey),
    ]);
    // Adobe RGB worked out by hand from the definitions of both systems.
    let expected = [
        ("usual.jpg", [200, 120, 60]),
        ("profile.jpg", [224, 121, 53]),
        ("broken-profile.jpg", [200, 120, 60]),
        ("grey.jpg", [133, 133, 133]),
    ];
    for (name, expected) in expected {
        let copy = pixels(&copy_of(&attempt, find(&meta, name), "full")).to_rgb8();
        let found = copy.get_pixel(32, 32).0;
        assert!(
            found.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 3),
            "{name}: {found:?}"
        );
    }
}

#[test]
fn the_same_photo_twice_is_kept_once_and_other_files_are_left_out() {
    let photo = sample("speed-sign.jpg");
    let inner = Folder::new();
    let inner = fs::read(inner.archive("inner.zip", &[("hidden.jpg", &sample("brick-wall.jpg"))])).unwrap();
    let (_converter, _, meta) = import(&[
        ("a.jpg", &photo),
        ("copy/b.jpg", &photo),
        ("notes.txt", b"hello"),
        ("more.zip", &inner),
        ("__MACOSX/._a.jpg", b"not a photo"),
    ]);
    assert_eq!(meta["photos"].as_array().unwrap().len(), 1);
    assert_eq!((&meta["duplicates"], &meta["skipped"]), (&json!(1), &json!(3)));
    let sum = support::run(std::process::Command::new("sha256sum").arg(data("images/speed-sign.jpg")));
    let checksum = meta["photos"][0]["checksum"].as_str().unwrap();
    assert!(String::from_utf8(sum.stdout).unwrap().starts_with(checksum));
}

#[test]
fn names_in_the_archive_never_decide_where_a_file_goes() {
    let photos = ["colosseum.jpg", "brick-wall.jpg", "speed-sign.jpg"].map(sample);
    let (_converter, attempt, meta) = import(&[
        ("../../escaped.jpg", &photos[0]),
        ("/tmp/absolute.jpg", &photos[1]),
        ("..\\..\\windows.jpg", &photos[2]),
    ]);
    for name in ["escaped.jpg", "absolute.jpg", "windows.jpg"] {
        let photo = find(&meta, name);
        assert!(photo["reason"].is_null());
        assert_eq!(copy_of(&attempt, photo, "small")[..2], [0xFF, 0xD8]);
    }
    let folders = fs::read_dir(attempt.output("photos")).unwrap();
    let mut folders: Vec<_> = folders.map(|entry| entry.unwrap().file_name()).collect();
    folders.sort();
    assert_eq!(folders, ["0", "1", "2"]);
    assert_eq!(fs::read_dir(attempt.output("")).unwrap().count(), 2); // and `tmp`
}

#[test]
fn a_photo_that_cannot_be_read_does_not_stop_the_others() {
    let photo = sample("numbered-doors.jpg");
    let mut huge = photo.clone();
    let size = huge.windows(2).position(|pair| pair == [0xFF, 0xC0]).unwrap() + 5;
    huge[size..size + 4].copy_from_slice(&[0x4E, 0x20, 0x4E, 0x20]); // 20,000 x 20,000
    let mut damaged_inside = photo.clone();
    let middle = photo.len() / 2;
    damaged_inside.truncate(middle);
    let not_jpeg = "This photo is damaged or is not a JPEG file";
    let cases: [(&str, &[u8], Option<&str>); 6] = [
        ("whole.jpg", &photo, None),
        ("cut-off.jpg", &damaged_inside, Some(not_jpeg)),
        ("empty.jpg", b"", Some(not_jpeg)),
        ("text.jpg", b"Hello, I am not a photo.", Some(not_jpeg)),
        ("header.jpg", &photo[..300], Some(not_jpeg)),
        ("huge.jpg", &huge, Some("This photo has more than 120 million pixels")),
    ];
    let files = cases.map(|(name, file, _)| (name, file));
    let (_converter, _, meta) = import(&files);
    for (name, _, reason) in cases {
        assert_eq!(find(&meta, name)["reason"].as_str(), reason, "{name}");
    }
}

#[test]
fn a_photo_that_does_not_unpack_as_announced_is_damaged() {
    let folder = Folder::new();
    let good = sample("brick-wall.jpg");
    let path = folder.archive(
        "photos.zip",
        &[("larger.jpg", &sample("speed-sign.jpg")), ("good.jpg", &good)],
    );
    let mut archive = fs::read(&path).unwrap();
    // The table of contents claims a size of 100 bytes.
    let entry = archive.windows(4).position(|bytes| bytes == b"PK\x01\x02").unwrap();
    archive[entry + 24..entry + 28].copy_from_slice(&100_u32.to_le_bytes());
    fs::write(&path, archive).unwrap();

    let converter = Converter::start();
    let attempt = converter.submit_photos(&path);
    attempt.go();
    let meta = attempt.meta();
    assert_eq!(
        find(&meta, "larger.jpg")["reason"],
        "This photo is damaged in the archive"
    );
    assert!(find(&meta, "larger.jpg")["folder"].is_null());
    assert!(find(&meta, "good.jpg")["reason"].is_null());
}

#[test]
fn a_damaged_entry_does_not_hide_the_others() {
    let folder = Folder::new();
    let photos = ["speed-sign.jpg", "brick-wall.jpg"].map(sample);
    let files: [(&str, &[u8]); 4] = [
        ("first.jpg", &photos[0]),
        ("notes.txt", b"hello"),
        ("damaged.jpg", b"x"),
        ("last.jpg", &photos[1]),
    ];
    let path = folder.archive("photos.zip", &files);
    let mut archive = fs::read(&path).unwrap();
    let starts: Vec<_> = (0..archive.len() - 4)
        .filter(|&at| archive[at..].starts_with(b"PK\x03\x04"))
        .collect();
    for start in &starts[1..3] {
        archive[*start..start + 4].fill(0);
    }
    fs::write(&path, archive).unwrap();

    let converter = Converter::start();
    let attempt = converter.submit_photos(&path);
    attempt.go();
    let meta = attempt.meta();
    assert_eq!(meta["photos"].as_array().unwrap().len(), 3);
    assert_eq!(
        find(&meta, "damaged.jpg")["reason"],
        "This photo is damaged in the archive"
    );
    for name in ["first.jpg", "last.jpg"] {
        assert!(find(&meta, name)["reason"].is_null());
    }
}

#[test]
fn an_archive_that_cannot_be_used_is_refused_with_a_reason() {
    let folder = Folder::new();
    let names: Vec<_> = (0..2001).map(|number| format!("{number}.jpg")).collect();
    let many: Vec<(&str, &[u8])> = names.iter().map(|name| (name.as_str(), &b"x"[..])).collect();
    let zeros = vec![0; 30_000_000];
    let broken = folder.0.path().join("broken.zip");
    fs::write(&broken, "This is no archive").unwrap();
    let cases = [
        (
            folder.archive("many.zip", &many),
            "This archive holds more than 2000 photos",
        ),
        (
            folder.archive("bomb.zip", &[("a.jpg", &zeros), ("b.jpg", &zeros)]),
            "This archive grows too large when it is unpacked",
        ),
        (
            folder.archive("none.zip", &[("a.txt", b"hello")]),
            "This archive holds no JPEG photos. Zip the photos themselves, as .jpg files, and upload that zip",
        ),
        (broken, "This file is damaged or is not a zip archive"),
    ];
    // Writers do not make such an archive, so this renames one of two photos.
    let twice = folder.archive("twice.zip", &[("a.jpg", b"x"), ("b.jpg", b"y")]);
    let mut bytes = fs::read(&twice).unwrap();
    for at in 0..bytes.len() - 5 {
        if bytes[at..].starts_with(b"b.jpg") {
            bytes[at] = b'a';
        }
    }
    fs::write(&twice, bytes).unwrap();
    let converter = Converter::start();
    for (archive, reason) in cases.into_iter().chain([(
        twice,
        "This archive holds two files with the same name in the same folder",
    )]) {
        let attempt = converter.submit_photos(&archive);
        attempt.go();
        assert_eq!(attempt.result(), json!({"ok": false, "reason": reason}));
    }
}
