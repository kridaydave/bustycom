//! The dump round-trips: a lowered item, encoded and decoded, is the same item,
//! and the reader gets it back from the file without reading any other one.

use std::path::PathBuf;

use bundle::source::{generate, SourceShape};
use bundle::write::write_bundle;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("flat-bundle-test-{}-{name}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

#[test]
fn a_lowered_item_encodes_and_decodes_to_itself() {
    let shape = SourceShape::new(3, 40, 7);
    let text = generate(&shape);
    let parsed = bundle::parse::parse_source(&text).expect("the generator's own grammar parses");
    assert_eq!(parsed.len(), 3);

    for item in &parsed {
        let ir = bundle::ir::lower_item(item, 0);
        // Forty helper calls plus the marker binding, which is a real `let` in the
        // source and a real local and statement in the IR.
        assert_eq!(ir.stmt_rows.len(), 41);
        assert_eq!(ir.bodies.len(), 1);
        assert_eq!(ir.bodies[0].stmt_len as usize, 41);
        // Types are interned, so forty statements of one type cost one row: the
        // type table is not what a body's bytes go to.
        assert_eq!(ir.types.len(), 1);

        let block = bundle::format::encode_block(&ir);
        let back = bundle::format::ItemBlock::decode(&block).expect("a block decodes");
        assert_eq!(back.stmt_rows.len(), ir.stmt_rows.len());
        for (left, right) in back.stmt_rows.iter().zip(&ir.stmt_rows) {
            assert_eq!(left.hash, right.hash);
            assert_eq!(left.span, right.span);
        }
        assert_eq!(back.string_rows.len(), ir.string_rows.len());
        assert_eq!(back.string_bytes, ir.string_bytes);
        assert_eq!(back.locals.len(), ir.locals.len());
    }
}

#[test]
fn the_dump_holds_the_index_and_every_block_it_points_at() {
    let dir = scratch("dump");
    let shape = SourceShape::new(5, 30, 11);
    let text = generate(&shape);
    let path = dir.join("small.bundle");
    let summary = write_bundle(&text, &path).expect("the bundle writes");

    assert_eq!(summary.items, 5);
    assert_eq!(summary.index_bytes, 5 * bundle::format::ENTRY_BYTES);
    assert_eq!(summary.bundle_bytes,
               (bundle::format::HEADER_BYTES + summary.index_bytes + summary.file_bytes) as u64
                   + summary.block_bytes);

    let bundle = worker::read::Bundle::open(&path).expect("the bundle opens");
    assert_eq!(bundle.items(), 5);
    assert_eq!(bundle.files.len(), 1);
    assert_eq!(bundle.files[0].1 as usize, text.len());
    let mut seen = 0usize;
    for index in 0..bundle.items() {
        let block = bundle.block(index).expect("each block reads");
        let decoded = bundle::format::ItemBlock::decode(&block).expect("each block decodes");
        assert_eq!(decoded.stmt_rows.len(), 31);
        seen += decoded.stmt_rows.len();
    }
    assert_eq!(seen, 5 * 31);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_line_outside_the_grammar_is_an_error_with_its_line_number() {
    let text = "pub struct Mark0 { pub tag: u64 }\n\
                pub fn probe_0(v: u64) -> u64 {\n    \
                let l0 = add(v, 1);\n    \
                let l1 = nonsense(l0);\n}\n";
    let why = bundle::parse::parse_source(text).expect_err("a call to an unknown helper fails");
    assert!(why.contains("line 4"), "{why}");
    assert!(why.contains("unknown helper"), "{why}");
}

#[test]
fn a_truncated_block_is_an_error_not_a_zero() {
    let ir = bundle::ir::lower_item(
        &bundle::parse::parse_source(&generate(&SourceShape::new(1, 8, 3))).unwrap()[0],
        0,
    );
    let block = bundle::format::encode_block(&ir);
    let cut = &block[..block.len() / 2];
    assert!(bundle::format::ItemBlock::decode(cut).is_err());
}
