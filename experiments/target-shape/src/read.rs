//! The read pass: walk the bundle one item at a time.
//!
//! This is the stand-in for the codegen feed. It holds a header, one 40-byte
//! index entry at a time (or all of them at once, under `--index hold`, which is
//! what `worker::read::Bundle` does), one reusable block buffer, one decoded
//! block, and one backend's working set. Nothing it allocates grows with the
//! crate under `--index pread`: the block buffer is reused, the decoded block is
//! dropped before the next entry is read, and the file table — the only
//! `O(files)` row set — is not read at all.

use std::fs::File;
use std::io;
use std::os::unix::fs::FileExt;
use std::path::Path;

use bundle::format::{Header, ItemBlock, ItemEntry, ENTRY_BYTES, HEADER_BYTES};
use worker::backend::{Backend, Irs};
use worker::store::ItemView;

use crate::bundle_write::read_entry;
use crate::rows::block_hash;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IndexMode {
    /// One `pread` of one entry per item: the index never exists as a whole.
    Pread,
    /// Every entry resident, as the worker pool holds it: 40 B per item.
    Hold,
}

impl IndexMode {
    pub fn name(self) -> &'static str {
        match self {
            IndexMode::Pread => "pread",
            IndexMode::Hold => "hold",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ReadOutcome {
    pub items: u64,
    pub stmts: u64,
    pub ops: u64,
    pub artifact_hash: u64,
    pub read_digest: u64,
    pub block_bytes: u64,
    pub max_block: u64,
    pub index_held_bytes: u64,
    pub index_mode: &'static str,
    /// Entries whose stored hash is not the hash of the block they point at.
    pub mismatched: u64,
    pub decode_failed: u64,
}

/// Walk every block in index order and feed each one to the backend stand-in.
pub fn run(path: &Path, index: IndexMode) -> io::Result<ReadOutcome> {
    let file = File::open(path)?;
    let len = file.metadata()?.len();
    let mut head = [0u8; HEADER_BYTES];
    file.read_exact_at(&mut head, 0)?;
    let header = Header::decode(&head)?;
    if header.entry_bytes as usize != ENTRY_BYTES {
        return Err(bundle::format::corrupt("index entry width changed"));
    }

    let mut outcome = ReadOutcome {
        items: header.items as u64,
        index_mode: index.name(),
        ..ReadOutcome::default()
    };
    let held: Vec<ItemEntry> = if index == IndexMode::Hold {
        let mut bytes = vec![0u8; header.items as usize * ENTRY_BYTES];
        file.read_exact_at(&mut bytes, HEADER_BYTES as u64)?;
        outcome.index_held_bytes = bytes.len() as u64;
        let mut entries = Vec::with_capacity(header.items as usize);
        for chunk in bytes.chunks_exact(ENTRY_BYTES) {
            entries.push(ItemEntry::decode(chunk)?);
        }
        entries
    } else {
        Vec::new()
    };

    let mut buffer: Vec<u8> = Vec::new();
    let mut backend = Backend::new();
    let mut digest = 0xcbf2_9ce4_8422_2325u64;
    let mut hash = 0u64;

    for index in 0..header.items as u64 {
        let entry = match index {
            _ if !held.is_empty() => held[index as usize],
            _ => read_entry(&file, index)?,
        };
        if entry.off + entry.len as u64 > len {
            return Err(bundle::format::corrupt("index points past the end of the bundle"));
        }
        digest = fold(digest, index);
        digest = fold(digest, entry.hash);

        if buffer.len() != entry.len as usize {
            buffer.clear();
            buffer.resize(entry.len as usize, 0);
        }
        file.read_exact_at(&mut buffer, entry.off)?;
        outcome.block_bytes += entry.len as u64;
        outcome.max_block = outcome.max_block.max(entry.len as u64);

        let block = match ItemBlock::decode(&buffer) {
            Ok(block) => block,
            Err(_) => {
                outcome.decode_failed += 1;
                continue;
            }
        };
        if block_hash(&block) != entry.hash {
            outcome.mismatched += 1;
        }
        let view = ItemView(&block);
        for body in view.bodies() {
            let result = backend.run(&view, body, &mut hash);
            outcome.ops += result.ops as u64;
            outcome.stmts += result.ops as u64;
        }
    }
    outcome.artifact_hash = hash;
    outcome.read_digest = digest;
    Ok(outcome)
}

fn fold(hash: u64, word: u64) -> u64 {
    let mut hash = hash ^ word;
    hash = hash.wrapping_mul(0x100_0000_01b3);
    hash.rotate_left(5) ^ 0x9e37_79b9_7f4a_7c15
}
