//! Writing the per-item bundle without holding the crate.
//!
//! Layout is `experiments/flat-bundle`'s: `[header 32 B][index 40 B/item][file
//! table][one block per item]`, every offset absolute, item-local ids. Two
//! things differ from that writer, and both are the point of this directory:
//!
//! - **The writer holds no index.** Each item's 40-byte entry is appended to a
//!   staging file as the item closes, and the blocks go to a second staging
//!   file; `finish` writes the header, copies the index, writes the file table
//!   and then streams the blocks across. So the writer's own cost is one buffer
//!   plus the file table, not `40 B x items`.
//! - **`Mode::Batch` holds every block.** The two arms write byte-identical
//!   files; the difference between them is exactly what the streaming removal
//!   removes — a crate's worth of item IR resident at once.

use std::fs::{remove_file, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use bundle::format::{Header, ItemEntry, ENTRY_BYTES, HEADER_BYTES, VERSION};
use bundle::ir::Span as IrSpan;

/// The two ways to write the same bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// One item's block on disk before the next item is lowered.
    Stream,
    /// Every item's block in memory until the whole crate is lowered.
    Batch,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Stream => "stream",
            Mode::Batch => "batch",
        }
    }
}

/// What one written bundle holds, so a row never has to be guessed at.
#[derive(Clone, Debug, Default)]
pub struct BundleSummary {
    pub items: u64,
    pub files: u64,
    pub index_bytes: u64,
    pub file_table_bytes: u64,
    pub block_bytes: u64,
    pub bundle_bytes: u64,
    pub max_block: u64,
    /// Bytes the batch arm keeps in memory and the stream arm does not.
    pub held_blocks: u64,
    #[allow(dead_code)]
    pub mode: &'static str,
}

pub struct BundleWriter {
    mode: Mode,
    out_path: PathBuf,
    stage_path: PathBuf,
    index_path: PathBuf,
    stage: BufWriter<File>,
    index: BufWriter<File>,
    blocks: Vec<Vec<u8>>,
    at: u64,
    items: u64,
    max_block: u64,
    held: u64,
    files: Vec<(String, u32)>,
}

impl BundleWriter {
    pub fn create(out_path: &Path, mode: Mode) -> io::Result<Self> {
        let stage_path = out_path.with_extension("blocks.stage");
        let index_path = out_path.with_extension("index.stage");
        Ok(Self {
            mode,
            out_path: out_path.to_path_buf(),
            stage: BufWriter::with_capacity(1 << 20, File::create(&stage_path)?),
            index: BufWriter::with_capacity(1 << 16, File::create(&index_path)?),
            stage_path,
            index_path,
            blocks: Vec::new(),
            at: 0,
            items: 0,
            max_block: 0,
            held: 0,
            files: Vec::new(),
        })
    }

    /// One file table row per source file, in the store's file-id order, so a
    /// block's `span.file` indexes this table directly.
    pub fn push_file(&mut self, name: &str, size: u32) {
        self.files.push((name.to_string(), size));
    }

    /// Append one item's encoded block and its index entry.
    pub fn push_block(&mut self, block: &[u8], stmts: u32, hash: u64, span: IrSpan, kind: u16) -> io::Result<()> {
        let entry = ItemEntry {
            off: self.at,
            len: block.len() as u32,
            stmts,
            hash,
            span,
            kind,
        };
        let mut row = Vec::with_capacity(ENTRY_BYTES);
        entry.encode(&mut row);
        self.index.write_all(&row)?;
        match self.mode {
            Mode::Stream => self.stage.write_all(block)?,
            Mode::Batch => {
                self.blocks.push(block.to_vec());
                self.held += block.len() as u64;
            }
        }
        self.at += block.len() as u64;
        self.items += 1;
        self.max_block = self.max_block.max(block.len() as u64);
        Ok(())
    }

    /// Write the final bundle and drop the staging files.
    pub fn finish(mut self) -> io::Result<BundleSummary> {
        self.index.flush()?;
        self.stage.flush()?;
        let index_bytes = self.items * ENTRY_BYTES as u64;
        let file_table_bytes = 4 + self
            .files
            .iter()
            .map(|(name, _)| 4 + name.len() as u64 + 4)
            .sum::<u64>();

        let mut out = BufWriter::with_capacity(1 << 20, File::create(&self.out_path)?);
        let header = Header {
            version: VERSION,
            items: self.items as u32,
            files: self.files.len() as u32,
            entry_bytes: ENTRY_BYTES as u32,
        };
        let mut head = Vec::with_capacity(HEADER_BYTES);
        header.encode(&mut head);
        out.write_all(&head)?;

        // The index, straight from its staging file and shifted onto the block
        // base: 40 bytes at a time, never resident.
        let base = HEADER_BYTES as u64 + index_bytes + file_table_bytes;
        let mut source = File::open(&self.index_path)?;
        let mut row = [0u8; ENTRY_BYTES];
        loop {
            match source.read_exact(&mut row) {
                Ok(()) => {}
                Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => break,
                Err(err) => return Err(err),
            }
            let mut entry = ItemEntry::decode(&row)?;
            entry.off += base;
            let mut shifted = Vec::with_capacity(ENTRY_BYTES);
            entry.encode(&mut shifted);
            out.write_all(&shifted)?;
        }

        out.write_all(&(self.files.len() as u32).to_le_bytes())?;
        for (name, size) in &self.files {
            out.write_all(&(name.len() as u32).to_le_bytes())?;
            out.write_all(name.as_bytes())?;
            out.write_all(&size.to_le_bytes())?;
        }

        match self.mode {
            Mode::Stream => {
                let mut blocks = File::open(&self.stage_path)?;
                io::copy(&mut blocks, &mut out)?;
            }
            Mode::Batch => {
                for block in &self.blocks {
                    out.write_all(block)?;
                }
            }
        }
        out.flush()?;
        drop(out);

        let bundle_bytes = std::fs::metadata(&self.out_path)?.len();
        let _ = remove_file(&self.stage_path);
        let _ = remove_file(&self.index_path);

        Ok(BundleSummary {
            items: self.items,
            files: self.files.len() as u64,
            index_bytes,
            file_table_bytes,
            block_bytes: self.at,
            bundle_bytes,
            max_block: self.max_block,
            held_blocks: self.held,
            mode: self.mode.name(),
        })
    }
}

/// The 40-byte index entry for item `index`, read straight out of the file.
///
/// This is the read pass's whole index cost: one `pread` of one entry, where
/// `worker::read::Bundle` holds all of them.
pub fn read_entry(file: &File, index: u64) -> io::Result<ItemEntry> {
    use std::os::unix::fs::FileExt;
    let mut row = [0u8; ENTRY_BYTES];
    file.read_exact_at(&mut row, HEADER_BYTES as u64 + index * ENTRY_BYTES as u64)?;
    ItemEntry::decode(&row)
}
