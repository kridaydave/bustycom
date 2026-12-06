//! The two HIR shapes, checked row by row against what each ingest meant to
//! write. The folded shape exists so its process peak can be measured instead of
//! scaled, and a shape that differs from the published model by a row would make
//! that peak the peak of something nobody published.

use std::fs;
use std::path::PathBuf;

use flat_store::{measure_shape, measure_with_store_shape, query, Shape};

fn tree(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "flat-store-shape-{}-{name}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = fs::remove_dir_all(&root);
    for (path, text) in files {
        let full = root.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, text).unwrap();
    }
    root
}

const LIB: &str = r#"//! a crate
pub mod inner;
use std::collections::HashMap;

pub struct Point<T> {
    pub x: T,
    pub y: T,
}

impl<T> Point<T> {
    pub fn new(x: T, y: T) -> Self {
        Point { x, y }
    }
}

pub fn walk(map: &HashMap<String, u64>) -> u64 {
    let mut total = 0;
    for (_, value) in map.iter() {
        total += *value;
    }
    total
}
"#;

const INNER: &str = r#"pub fn inner(a: u64, b: u64) -> u64 {
    let c = a * b;
    c + a
}

pub const KEEP: u64 = 3;
"#;

fn fixture() -> PathBuf {
    tree("lib", &[("lib.rs", LIB), ("inner.rs", INNER)])
}

#[test]
fn folded_reserves_and_holds_one_row_per_non_path_node() {
    let root = fixture();
    let path_row = measure_shape(&root, Shape::PathRow).unwrap();
    let folded = measure_shape(&root, Shape::Folded).unwrap();

    assert_eq!(folded.shape, Shape::Folded);
    assert_eq!(path_row.shape, Shape::PathRow);
    // Same tree, so every count is the same number on both shapes.
    assert_eq!(folded.counts, path_row.counts);
    assert_eq!(folded.files, path_row.files);
    assert_eq!(folded.lines, path_row.lines);
    assert!(folded.counts.paths > 0);

    // The folded arena holds exactly the nodes that are not paths, and the
    // scaled row of the path-row report is the same thing: that equality is what
    // makes the folded peak a measurement of the published model.
    let per_row = std::mem::size_of::<flat_store::HirData>();
    assert_eq!(
        folded.hir_bytes,
        folded.hir_nodes_without_paths() as usize * per_row
    );
    assert_eq!(
        path_row.hir_bytes,
        path_row.counts.nodes() as usize * per_row
    );
    assert_eq!(folded.hir_bytes, path_row.hir_bytes_scaled());
    // In folded mode the scaled row is the measured row, not the model again.
    assert_eq!(folded.hir_bytes_scaled(), folded.hir_bytes);

    // Every other row is the same row: the shapes differ by HIR path rows only.
    for (name, stats) in &path_row.reserved_rows {
        let other = folded
            .reserved_rows
            .iter()
            .find(|(other, _)| other == name)
            .map(|(_, row)| row)
            .unwrap();
        if *name == "hir" {
            assert!(other.reserved_bytes < stats.reserved_bytes);
        } else {
            assert_eq!(other.reserved_bytes, stats.reserved_bytes, "row {name}");
        }
    }
    assert_eq!(
        path_row.reserved_bytes - folded.reserved_bytes,
        path_row.hir_bytes - folded.hir_bytes
    );
}

#[test]
fn folded_store_holds_no_path_row_and_the_rest_is_byte_identical() {
    let root = fixture();
    let (path_store, path_report) = measure_with_store_shape(&root, Shape::PathRow).unwrap();
    let (folded_store, folded_report) = measure_with_store_shape(&root, Shape::Folded).unwrap();

    let path_kinds: Vec<flat_store::HirKind> =
        path_store.hir_nodes().map(|(_, node)| node.kind()).collect();
    let folded_kinds: Vec<flat_store::HirKind> = folded_store
        .hir_nodes()
        .map(|(_, node)| node.kind())
        .collect();
    assert_eq!(
        path_kinds.len(),
        path_report.counts.nodes() as usize,
        "the path-row ingest holds a row for every counted node"
    );
    assert_eq!(
        path_kinds
            .iter()
            .filter(|k| **k == flat_store::HirKind::Path)
            .count(),
        path_report.counts.paths as usize
    );
    assert_eq!(
        folded_kinds.len(),
        folded_report.counts.nodes() as usize - folded_report.counts.paths as usize
    );
    assert!(!folded_kinds.contains(&flat_store::HirKind::Path));
    // Dropping the path rows drops nothing else: the remaining kinds come out in
    // the same order with the same spans.
    let path_without: Vec<_> = path_store
        .hir_nodes()
        .filter(|(_, node)| node.kind() != flat_store::HirKind::Path)
        .map(|(_, node)| (node.kind(), node.span))
        .collect();
    let folded_rows: Vec<_> = folded_store
        .hir_nodes()
        .map(|(_, node)| (node.kind(), node.span))
        .collect();
    assert_eq!(folded_rows, path_without);
    assert_eq!(path_store.counts().defs, folded_store.counts().defs);
    assert_eq!(path_store.counts().types, folded_store.counts().types);
    assert_eq!(path_store.counts().strings, folded_store.counts().strings);
}

#[test]
fn the_query_pass_resolves_every_definition_and_every_span_fits() {
    let root = fixture();
    for shape in [Shape::PathRow, Shape::Folded] {
        let (store, report) = measure_with_store_shape(&root, shape).unwrap();
        let lookups = query::run(&store);
        assert_eq!(lookups.defs, report.store_counts.defs as u64);
        assert_eq!(lookups.def_hits, lookups.defs);
        assert_eq!(lookups.strings, lookups.defs);
        assert_eq!(lookups.spans_in_file, report.store_counts.hir as u64);
        assert_eq!(lookups.spans_out_of_file, 0);

        // The spliced object is still one object with the report's keys at the
        // top level and the query row beside them.
        let spliced = query::splice(&report.to_json(), &lookups);
        assert!(spliced.starts_with('{') && spliced.ends_with('}'));
        assert!(spliced.contains("\"query\":{"));
        assert!(spliced.contains("\"root\":"));
        assert_eq!(spliced.matches("\"query\":").count(), 1);
        assert!(spliced.contains("\"shape\":"));
    }
}
