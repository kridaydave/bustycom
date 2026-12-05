//! The bundle reader: codegen-feed's `Reader`, unchanged.
//!
//! One 40-byte index entry at a time and one reusable block buffer, so the read
//! side of the join holds nothing that scales with the crate.

use std::fs::File;
use std::io;
use std::os::unix::fs::FileExt;
use std::path::Path;

use bundle::format::{Header, ItemBlock, ItemEntry, ENTRY_BYTES, HEADER_BYTES};

pub struct Reader {
    file: File,
    len: u64,
    pub header: Header,
    buffer: Vec<u8>,
}

impl Reader {
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        let mut head = [0u8; HEADER_BYTES];
        file.read_exact_at(&mut head, 0)?;
        let header = Header::decode(&head)?;
        if header.entry_bytes as usize != ENTRY_BYTES {
            return Err(bundle::format::corrupt("index entry width changed"));
        }
        Ok(Self {
            file,
            len,
            header,
            buffer: Vec::new(),
        })
    }

    pub fn entry(&self, index: u64) -> io::Result<ItemEntry> {
        let mut bytes = [0u8; ENTRY_BYTES];
        self.file
            .read_exact_at(&mut bytes, HEADER_BYTES as u64 + index * ENTRY_BYTES as u64)?;
        let entry = ItemEntry::decode(&bytes)?;
        if entry.off + entry.len as u64 > self.len {
            return Err(bundle::format::corrupt(
                "index points past the end of the bundle",
            ));
        }
        Ok(entry)
    }

    /// Read one block's bytes into the reusable buffer, returning its length.
    pub fn read_block(&mut self, entry: &ItemEntry) -> io::Result<u64> {
        if self.buffer.len() != entry.len as usize {
            self.buffer.clear();
            self.buffer.resize(entry.len as usize, 0);
        }
        self.file.read_exact_at(&mut self.buffer, entry.off)?;
        Ok(entry.len as u64)
    }

    pub fn decode(&self) -> io::Result<ItemBlock> {
        ItemBlock::decode(&self.buffer)
    }
}
