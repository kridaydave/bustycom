//! Reading the slice dump without reading anything twice.
//!
//! The index is read once, at open, and the whole struct is immutable afterwards,
//! so every worker thread can share one [`Bundle`] and `pread` its own blocks out
//! of one file handle. A worker therefore holds the index at no cost of its own,
//! one block buffer, and one materialised item — which is exactly the claim the
//! streaming arm is testing.

use std::fs::File;
use std::io;
use std::os::unix::fs::FileExt;
use std::path::Path;

use bundle::format::{corrupt, Header, ItemEntry, ENTRY_BYTES, HEADER_BYTES};

pub struct Bundle {
    file: File,
    pub header: Header,
    pub entries: Vec<ItemEntry>,
    /// `(name, size)` for each file the spans index into.
    pub files: Vec<(String, u32)>,
    pub index_bytes: usize,
    pub file_bytes: usize,
}

impl Bundle {
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        let mut head = [0u8; HEADER_BYTES];
        file.read_exact_at(&mut head, 0)?;
        let header = Header::decode(&head)?;
        if header.entry_bytes as usize != ENTRY_BYTES {
            return Err(corrupt("index entry width changed"));
        }
        let index_bytes = header.items as usize * ENTRY_BYTES;
        let mut index = vec![0u8; index_bytes];
        file.read_exact_at(&mut index, HEADER_BYTES as u64)?;
        let mut entries = Vec::with_capacity(header.items as usize);
        for chunk in index.chunks_exact(ENTRY_BYTES) {
            entries.push(ItemEntry::decode(chunk)?);
        }
        for entry in &entries {
            if entry.off + entry.len as u64 > len {
                return Err(corrupt("index points past the end of the bundle"));
            }
        }

        let mut at = HEADER_BYTES + index_bytes;
        let mut counter = [0u8; 4];
        file.read_exact_at(&mut counter, at as u64)?;
        at += 4;
        let mut files = Vec::new();
        for _ in 0..header.files {
            file.read_exact_at(&mut counter, at as u64)?;
            at += 4;
            let name_len = u32::from_le_bytes(counter) as usize;
            let mut name = vec![0u8; name_len];
            file.read_exact_at(&mut name, at as u64)?;
            at += name_len;
            file.read_exact_at(&mut counter, at as u64)?;
            at += 4;
            files.push((
                String::from_utf8_lossy(&name).into_owned(),
                u32::from_le_bytes(counter),
            ));
        }

        Ok(Self {
            file,
            header,
            entries,
            files,
            index_bytes,
            file_bytes: at - HEADER_BYTES - index_bytes,
        })
    }

    pub fn items(&self) -> usize {
        self.entries.len()
    }

    /// The largest block, which is the one buffer a worker holds at a time: the
    /// streaming arm's read side is this many bytes, not the dump's.
    pub fn blocks_bytes(&self) -> usize {
        self.entries
            .iter()
            .map(|entry| entry.len as usize)
            .max()
            .unwrap_or(0)
    }

    /// Fill `buf` with item `index`'s block, straight into the caller's buffer.
    ///
    /// The buffer is reused across items and only ever grows to the largest
    /// block, so a worker's read side is one allocation and one `pread` an item.
    pub fn read_block(&self, index: usize, buf: &mut Vec<u8>) -> io::Result<()> {
        let entry = self
            .entries
            .get(index)
            .ok_or_else(|| corrupt("item index out of range"))?;
        let len = entry.len as usize;
        if buf.len() != len {
            buf.clear();
            buf.resize(len, 0);
        }
        self.file.read_exact_at(buf, entry.off)
    }

    /// The block bytes of one item, for a caller that does not keep a buffer.
    pub fn block(&self, index: usize) -> io::Result<Vec<u8>> {
        let mut buf = Vec::new();
        self.read_block(index, &mut buf)?;
        Ok(buf)
    }
}
