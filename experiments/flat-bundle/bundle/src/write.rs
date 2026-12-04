//! Writing the slice dump: one pass over the source, one block per item, one
//! fixed-width index filled in at the end.

use std::fs::File;
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

use crate::format::{
    encode_block, Header, ItemEntry, ENTRY_BYTES, HEADER_BYTES, VERSION,
};
use crate::ir::{lower_item, ItemIr};
use crate::parse::parse_source;

/// What one bundle costs, in bytes and in rows.
#[derive(Clone, Debug, Default)]
pub struct BundleSummary {
    pub items: usize,
    pub stmts: usize,
    pub source_bytes: usize,
    pub source_lines: usize,
    pub bundle_bytes: u64,
    pub index_bytes: usize,
    pub block_bytes: u64,
    pub file_bytes: usize,
    pub in_memory_bytes: usize,
}

/// Lower `source` and write it to `bundle_path`.
///
/// The item blocks are appended in source order and the index is patched in
/// afterwards, so the writer holds one item's IR at a time: its peak is one
/// item, not the crate.
pub fn write_bundle(source: &str, bundle_path: &Path) -> io::Result<BundleSummary> {
    let parsed = parse_source(source).map_err(|why| io::Error::new(io::ErrorKind::InvalidData, why))?;
    let items = parsed.len();
    let index_bytes = items * ENTRY_BYTES;
    // count, then per file: name length, name bytes, size.
    let files_bytes = 4 + 4 + "fixture.rs".len() + 4;
    let mut summary = BundleSummary {
        items,
        source_bytes: source.len(),
        source_lines: source.lines().count(),
        index_bytes,
        file_bytes: files_bytes,
        ..BundleSummary::default()
    };

    let file = File::create(bundle_path)?;
    let mut out = BufWriter::with_capacity(1 << 20, file);
    let header = Header {
        version: VERSION,
        items: items as u32,
        files: 1,
        entry_bytes: ENTRY_BYTES as u32,
    };
    let mut head = Vec::with_capacity(HEADER_BYTES + index_bytes + files_bytes);
    header.encode(&mut head);
    head.resize(HEADER_BYTES + index_bytes, 0);
    head.extend_from_slice(&1u32.to_le_bytes());
    head.extend_from_slice(&("fixture.rs".len() as u32).to_le_bytes());
    head.extend_from_slice(b"fixture.rs");
    head.extend_from_slice(&(source.len() as u32).to_le_bytes());
    out.write_all(&head)?;

    let mut entries = Vec::with_capacity(items);
    let mut at = (HEADER_BYTES + index_bytes + files_bytes) as u64;
    for item in &parsed {
        let ir = lower_item(item, 0);
        summary.stmts += ir.stmts;
        summary.in_memory_bytes += ir.bytes();
        let block = encode_block(&ir);
        out.write_all(&block)?;
        entries.push(ItemEntry {
            off: at,
            len: block.len() as u32,
            stmts: ir.stmts as u32,
            hash: item_hash(&ir),
            span: item.span,
            kind: 1,
        });
        at += block.len() as u64;
        summary.block_bytes += block.len() as u64;
    }

    let mut index = Vec::with_capacity(index_bytes);
    for entry in &entries {
        entry.encode(&mut index);
    }
    out.flush()?;
    let mut file = out.into_inner()?;
    file.seek(SeekFrom::Start(HEADER_BYTES as u64))?;
    file.write_all(&index)?;
    file.flush()?;
    drop(file);

    summary.bundle_bytes = std::fs::metadata(bundle_path)?.len();
    Ok(summary)
}

/// A stable hash of one item's rows: equal across a lowering and a re-lowering,
/// so the two arms can be proved to have done the same work.
fn item_hash(ir: &ItemIr) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut fold = |value: u64| {
        hash ^= value;
        hash = hash.wrapping_mul(0x100_0000_01b3);
    };
    fold(ir.types.len() as u64);
    for row in &ir.types {
        fold(row.hash);
    }
    fold(ir.stmt_rows.len() as u64);
    for row in &ir.stmt_rows {
        fold(row.hash);
    }
    fold(ir.hir.len() as u64);
    for row in &ir.hir {
        fold(row.span.lo as u64);
        fold(row.span.width as u64);
        fold(row.kind as u64);
    }
    fold(ir.locals.len() as u64);
    fold(ir.string_rows.len() as u64);
    fold(ir.string_bytes.len() as u64);
    hash
}
