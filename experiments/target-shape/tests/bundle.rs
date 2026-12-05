//! The bundle writer and reader agree on the bytes they exchange.
//!
//! Three properties the measurement rests on, checked on a bundle small enough
//! to hold in a test: an index entry's offset lands on the block it names, the
//! block's hash survives a decode (so an entry can be checked against the bytes
//! it points at), and the writer's staging of the index — entries are written
//! before the block base is known — shifts every offset onto one base, so a
//! reader that trusts the index reads the right bytes.

use std::path::PathBuf;

use bundle::format::{Header, ItemBlock, ItemEntry, ENTRY_BYTES, HEADER_BYTES};
use bundle::ir::{BodyRow, ItemIr, Span as IrSpan};
use target_shape::bundle_write::{read_entry, BundleWriter, Mode};
use target_shape::rows::{block_hash, item_hash};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("target-shape-test-{}-{name}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn item(index: u32) -> ItemIr {
    let mut ir = ItemIr::new(0, IrSpan::new(0, index * 64, 64));
    let name = ir.intern_string(&format!("probe_{index}"));
    let def = ir.push_def(u64::from(index) * 7 + 1, 0, name);
    for step in 0..3u32 {
        let span = IrSpan::new(0, index * 64 + step * 8, 8);
        ir.push_hir(1, def, span);
        ir.push_stmt(0, u32::MAX, span, u64::from(step) + 1);
    }
    ir.push_body(BodyRow {
        stmt_start: 0,
        stmt_len: 3,
        local_start: 0,
        local_len: 0,
        scope_start: 0,
        scope_len: 0,
    });
    ir
}

#[test]
fn an_index_entry_lands_on_its_block_and_the_hash_survives_a_decode() {
    let dir = scratch("roundtrip");
    let path = dir.join("two.bundle");
    let mut writer = BundleWriter::create(&path, Mode::Stream).expect("create");
    writer.push_file("src/lib.rs", 4096);
    let mut hashes = Vec::new();
    let mut lengths = Vec::new();
    for index in 0..2u32 {
        let ir = item(index);
        let block = bundle::format::encode_block(&ir);
        let hash = item_hash(&ir);
        hashes.push(hash);
        lengths.push(block.len() as u64);
        writer
            .push_block(&block, ir.stmt_rows.len() as u32, hash,
                        IrSpan::new(0, index * 64, 64), 0)
            .expect("push");
    }
    let summary = writer.finish().expect("finish");
    assert_eq!(summary.items, 2);
    assert_eq!(
        summary.bundle_bytes,
        (HEADER_BYTES as u64) + summary.index_bytes + summary.file_table_bytes + summary.block_bytes
    );

    let bytes = std::fs::read(&path).expect("read");
    let header = Header::decode(&bytes[..HEADER_BYTES]).expect("header");
    assert_eq!(header.items, 2);
    let file = std::fs::File::open(&path).expect("open");
    let base = HEADER_BYTES as u64
        + header.items as u64 * ENTRY_BYTES as u64
        + summary.file_table_bytes;
    let mut at = base;
    for index in 0..2u64 {
        let entry: ItemEntry = read_entry(&file, index).expect("entry");
        assert_eq!(entry.off, at, "entry {index} does not name the block it was written for");
        assert_eq!(entry.hash, hashes[index as usize]);
        let block = ItemBlock::decode(&bytes[entry.off as usize..(entry.off as usize + entry.len as usize)])
            .expect("decode");
        assert_eq!(block_hash(&block), entry.hash, "the block's hash moved on decode");
        assert_eq!(block.hir.len(), 3);
        at += lengths[index as usize];
    }
}

#[test]
fn the_two_modes_write_the_same_bytes() {
    let dir = scratch("modes");
    let mut outputs = Vec::new();
    for mode in [Mode::Stream, Mode::Batch] {
        let path = dir.join(format!("{}.bundle", mode.name()));
        let mut writer = BundleWriter::create(&path, mode).expect("create");
        writer.push_file("a.rs", 10);
        writer.push_file("b.rs", 20);
        for index in 0..3u32 {
            let ir = item(index);
            let block = bundle::format::encode_block(&ir);
            writer
                .push_block(&block, ir.stmt_rows.len() as u32, item_hash(&ir),
                            IrSpan::new(0, index * 64, 64), 0)
                .expect("push");
        }
        let summary = writer.finish().expect("finish");
        if mode == Mode::Batch {
            assert!(summary.held_blocks > 0, "the batch arm holds what the stream arm does not");
        } else {
            assert_eq!(summary.held_blocks, 0, "the stream arm holds no block");
        }
        outputs.push(std::fs::read(&path).expect("read"));
    }
    assert_eq!(outputs[0], outputs[1], "the arms disagree on the bytes");
}
