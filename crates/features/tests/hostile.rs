//! Files that the converter does not write, unless it has been taken over, or a shape is very large.

use std::fs;

use flatbuffers::{FlatBufferBuilder, WIPOffset};
use flatgeobuf::packed_r_tree::{NodeItem, PackedRTree};
use flatgeobuf::{
    Column, ColumnArgs, ColumnType, Feature, FeatureArgs, Geometry, GeometryArgs, GeometryType, Header, HeaderArgs,
};
use geotrove_features::{Features, OnDisk, index_rows, position_of};

/// A feature with this number of the row, and the shape that `shape` builds.
fn feature(row: i64, shape: impl FnOnce(&mut FlatBufferBuilder) -> WIPOffset<Geometry<'static>>) -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    let geometry = shape(&mut builder);
    let mut values = 0_u16.to_le_bytes().to_vec();
    values.extend(row.to_le_bytes());
    let properties = builder.create_vector(&values);
    let feature = Feature::create(
        &mut builder,
        &FeatureArgs {
            geometry: Some(geometry),
            properties: Some(properties),
            columns: None,
        },
    );
    builder.finish_size_prefixed(feature, None);
    builder.finished_data().to_vec()
}

/// A line along the diagonal of the square from 0 to 10, with so many corners.
fn line(builder: &mut FlatBufferBuilder, corners: usize) -> WIPOffset<Geometry<'static>> {
    let xy: Vec<f64> = (0..corners * 2)
        .map(|number| (number / 2) as f64 * 10.0 / corners as f64)
        .collect();
    let xy = builder.create_vector(&xy);
    let shape = Geometry::create(
        builder,
        &GeometryArgs {
            xy: Some(xy),
            type_: GeometryType::LineString,
            ..Default::default()
        },
    );
    WIPOffset::new(shape.value())
}

/// A whole file, of which every entry of the index has the box from 0 to 10.
fn file(columns: usize, features: &[Vec<u8>]) -> (tempfile::TempDir, OnDisk) {
    boxed_file(16, columns, features, |_| [0.0, 0.0, 10.0, 10.0])
}

/// A whole file whose index has the box that `of` gives each feature.
fn boxed_file(
    node: u16,
    columns: usize,
    features: &[Vec<u8>],
    of: impl Fn(usize) -> [f64; 4],
) -> (tempfile::TempDir, OnDisk) {
    let mut builder = FlatBufferBuilder::new();
    let columns: Vec<_> = (0..columns)
        .map(|number| {
            let name = builder.create_string(&format!("c{number}"));
            let args = ColumnArgs {
                name: Some(name),
                type_: ColumnType::Long,
                ..Default::default()
            };
            Column::create(&mut builder, &args)
        })
        .collect();
    let columns = builder.create_vector(&columns);
    let header = Header::create(
        &mut builder,
        &HeaderArgs {
            geometry_type: GeometryType::Unknown,
            columns: Some(columns),
            features_count: features.len() as u64,
            index_node_size: node,
            ..Default::default()
        },
    );
    builder.finish_size_prefixed(header, None);

    let mut bytes = b"fgb\x03fgb\x00".to_vec();
    bytes.extend(builder.finished_data());
    let mut place = 0;
    let nodes: Vec<NodeItem> = features
        .iter()
        .enumerate()
        .map(|(number, feature)| {
            let [west, south, east, north] = of(number);
            let mut node = NodeItem::bounds(west, south, east, north);
            node.offset = place;
            place += feature.len() as u64;
            node
        })
        .collect();
    let extent = NodeItem::bounds(0.0, 0.0, 10.0, 10.0);
    let index = PackedRTree::build(nodes, &extent, node).unwrap();
    index.stream_write(&mut bytes).unwrap();
    for feature in features {
        bytes.extend(feature);
    }
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("made.fgb");
    fs::write(&path, bytes).unwrap();
    (folder, OnDisk::open(path).unwrap())
}

#[test]
fn a_shape_that_is_too_large_to_give_is_counted_and_still_listed() {
    let large = feature(1, |builder| line(builder, 4_300_000));
    let small = feature(2, |builder| line(builder, 2));
    let (folder, source) = file(1, &[large, small]);
    let mut features = Features::open(source).unwrap();
    let page = features.all(0, 10).unwrap();
    assert_eq!((page.features.len(), page.too_large, page.next), (1, 1, None));
    assert_eq!(page.features[0].row, 2);
    // A page that would hold nothing goes on to the next shape, or a program would take it for the end.
    assert!(features.all(0, 1).unwrap().features.is_empty());
    let page = features.next_page(None, 0, 1).unwrap();
    assert_eq!((page.features[0].row, page.too_large, page.next), (2, 1, None));
    assert!(features.at(0).unwrap().is_none());

    let path = folder.path().join("rows");
    let list = fs::File::options().read(true).write(true).create_new(true).open(&path);
    index_rows(&mut features, 3, &list.unwrap()).unwrap();
    let list = OnDisk::open(path).unwrap();
    assert_eq!(position_of(&list, 1).unwrap(), Some(0));
    assert_eq!(position_of(&list, 2).unwrap(), Some(1));
    assert_eq!(position_of(&list, 3).unwrap(), None);
}

/// A few hundred kilobytes must not be read into gigabytes.
#[test]
fn parts_that_share_their_coordinates_are_refused() {
    let shared = feature(1, |builder| {
        let part = line(builder, 5000);
        let parts = builder.create_vector(&vec![part; 4000]);
        let shape = Geometry::create(
            builder,
            &GeometryArgs {
                type_: GeometryType::GeometryCollection,
                parts: Some(parts),
                ..Default::default()
            },
        );
        WIPOffset::new(shape.value())
    });
    let (_folder, source) = file(1, &[shared]);
    let error = Features::open(source).unwrap().all(0, 10).unwrap_err();
    assert!(error.to_string().contains("repeats"), "{error}");
}

/// A class of a raster turned into one polygon has this many, each with a table of its own.
#[test]
fn a_shape_of_more_than_a_million_parts_is_read() {
    const PARTS: usize = 1_050_000;
    let many = feature(1, |builder| {
        let parts: Vec<_> = (0..PARTS).map(|_| line(builder, 2)).collect();
        let parts = builder.create_vector(&parts);
        let shape = Geometry::create(
            builder,
            &GeometryArgs {
                type_: GeometryType::GeometryCollection,
                parts: Some(parts),
                ..Default::default()
            },
        );
        WIPOffset::new(shape.value())
    });
    let (_folder, source) = file(1, &[many]);
    let page = Features::open(source).unwrap().all(0, 10).unwrap();
    assert_eq!((page.features.len(), page.too_large), (1, 0));
}

#[test]
fn a_file_with_more_columns_than_the_converter_writes_is_refused() {
    let (_folder, source) = file(2101, &[feature(1, |builder| line(builder, 2))]);
    assert!(Features::open(source).is_err());
}

/// Lines that pass near a box are read to see that they miss it. That ends the page too.
#[test]
fn a_box_that_many_large_shapes_miss_ends_the_page_early() {
    let features: Vec<_> = (1..=5)
        .map(|row| feature(row, |builder| line(builder, 1_100_000)))
        .collect();
    let (_folder, source) = file(1, &features);
    let page = Features::open(source)
        .unwrap()
        .in_box([8.0, 1.0, 9.0, 2.0], 0, 10)
        .unwrap();
    assert!(page.features.is_empty());
    assert_eq!(page.next, Some(4));
}

/// The index has several levels, and a page starts in the middle of them.
#[test]
fn a_box_is_searched_page_by_page_through_every_level_of_the_index() {
    const COUNT: usize = 5000;
    let point = |row: usize| [(row % 100) as f64, (row / 100) as f64];
    let features: Vec<_> = (0..COUNT)
        .map(|number| {
            feature(number as i64 + 1, |builder| {
                let xy = builder.create_vector(&point(number));
                let shape = Geometry::create(
                    builder,
                    &GeometryArgs {
                        xy: Some(xy),
                        type_: GeometryType::Point,
                        ..Default::default()
                    },
                );
                WIPOffset::new(shape.value())
            })
        })
        .collect();
    // Small nodes make a tall tree, and 16 is what the converter writes.
    for node in [2, 3, 16] {
        let (_folder, source) = boxed_file(node, 1, &features, |number| {
            let [x, y] = point(number);
            [x, y, x, y]
        });
        let area = [20.0, 3.0, 70.0, 40.0];
        let expected: Vec<u64> = (0..COUNT)
            .filter(|&number| {
                let [x, y] = point(number);
                (area[0]..=area[2]).contains(&x) && (area[1]..=area[3]).contains(&y)
            })
            .map(|number| number as u64 + 1)
            .collect();
        let mut features = Features::open(source).unwrap();
        let (mut found, mut next) = (Vec::new(), Some(0));
        while let Some(position) = next {
            let page = features.next_page(Some(area), position, 137).unwrap();
            found.extend(page.features.iter().map(|feature| feature.row));
            next = page.next;
        }
        assert_eq!(found, expected, "nodes of {node}");
    }
}
