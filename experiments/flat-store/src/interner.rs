use std::collections::HashMap;
use std::hash::Hash;
use std::mem::size_of;

use crate::bytes::{ArenaStats, InternerStats};
use crate::id::{ArenaId, ArgsId, StringId};

/// Maps a structural key to the id of the canonical entry for that key.
///
/// The table holds the key once. Truncation keeps only the ids below the mark,
/// which needs no insertion log: the id in each slot says whether the entry is
/// still live. The cost is one table scan per phase boundary, which is the
/// trade that keeps the index small.
#[derive(Debug)]
pub struct Interner<K, I> {
    map: HashMap<K, I>,
}

impl<K: Eq + Hash, I: ArenaId> Interner<K, I> {
    pub fn new() -> Self {
        Self {
            map: HashMap::new(),
        }
    }

    pub fn get(&self, key: &K) -> Option<I> {
        self.map.get(key).copied()
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn insert(&mut self, key: K, id: I) {
        debug_assert!(!self.map.contains_key(&key));
        self.map.insert(key, id);
    }

    pub fn truncate(&mut self, len: usize) {
        self.map.retain(|_, id| id.index() < len);
    }

    pub fn stats(&self) -> InternerStats {
        InternerStats::estimate(
            self.map.len(),
            self.map.capacity(),
            size_of::<K>(),
            size_of::<I>(),
        )
    }
}

impl<K: Eq + Hash, I: ArenaId> Default for Interner<K, I> {
    fn default() -> Self {
        Self::new()
    }
}

const NO_NEXT: u32 = u32::MAX;

/// Interns argument slices without storing the slice twice: the table is a
/// hash index into the flat element arena, with a collision chain, and the
/// caller compares candidates against the elements it already holds.
///
/// A boxed-slice key would cost one allocation and a copy per distinct slice;
/// this keeps the side table at a hash per slice plus a chain word, which is
/// the cost the index budget has to carry.
#[derive(Debug)]
pub struct SliceInterner {
    map: HashMap<u64, ArgsId>,
    chain: Vec<u32>,
    hashes: Vec<u64>,
}

impl SliceInterner {
    pub fn new() -> Self {
        Self {
            map: HashMap::new(),
            chain: Vec::new(),
            hashes: Vec::new(),
        }
    }

    pub fn head(&self, hash: u64) -> Option<ArgsId> {
        self.map.get(&hash).copied()
    }

    pub fn next(&self, id: ArgsId) -> Option<ArgsId> {
        let next = self.chain[id.index()];
        (next != NO_NEXT).then(|| ArgsId::from_raw(next))
    }

    pub fn len(&self) -> usize {
        self.chain.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chain.is_empty()
    }

    pub fn insert(&mut self, hash: u64, id: ArgsId) {
        debug_assert_eq!(id.index(), self.chain.len());
        let next = self.map.get(&hash).copied().map_or(NO_NEXT, ArgsId::raw);
        self.chain.push(next);
        self.hashes.push(hash);
        self.map.insert(hash, id);
    }

    /// Cut the index back to `len` slices and drop the tail's hash buckets.
    pub fn truncate(&mut self, len: usize) {
        if len >= self.chain.len() {
            return;
        }
        self.chain.truncate(len);
        self.hashes.truncate(len);
        self.map.clear();
        for (index, &hash) in self.hashes.iter().enumerate() {
            self.map.insert(hash, ArgsId::from_index(index));
        }
    }

    pub fn stats(&self) -> InternerStats {
        let map = InternerStats::estimate(
            self.map.len(),
            self.map.capacity(),
            size_of::<u64>(),
            size_of::<ArgsId>(),
        );
        InternerStats {
            entries: self.chain.len(),
            capacity: map.capacity,
            estimate_bytes: map.estimate_bytes
                + self.hashes.capacity() * size_of::<u64>()
                + self.chain.capacity() * size_of::<u32>(),
        }
    }
}

impl Default for SliceInterner {
    fn default() -> Self {
        Self::new()
    }
}

/// One UTF-8 buffer plus an id table: every distinct string stored once.
#[derive(Debug)]
pub struct StringInterner {
    buf: Vec<u8>,
    offsets: Vec<(u32, u32)>,
    map: HashMap<Box<str>, StringId>,
    ever_allocated_bytes: usize,
}

impl StringInterner {
    pub fn new() -> Self {
        Self {
            buf: Vec::new(),
            offsets: Vec::new(),
            map: HashMap::new(),
            ever_allocated_bytes: 0,
        }
    }

    pub fn intern(&mut self, value: &str) -> StringId {
        if let Some(&id) = self.map.get(value) {
            return id;
        }
        let start = u32::try_from(self.buf.len()).expect("string arena exhausted its id space");
        let before = self.buf.capacity();
        self.buf.extend_from_slice(value.as_bytes());
        let after = self.buf.capacity();
        if after > before {
            self.ever_allocated_bytes += after - before;
        }
        let id = StringId::from_index(self.offsets.len());
        self.offsets.push((start, value.len() as u32));
        self.map.insert(Box::from(value), id);
        id
    }

    pub fn get(&self, id: StringId) -> &str {
        let (start, len) = self.offsets[id.index()];
        let start = start as usize;
        let end = start + len as usize;
        std::str::from_utf8(&self.buf[start..end]).expect("string arena holds valid UTF-8")
    }

    pub fn len(&self) -> usize {
        self.offsets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.offsets.is_empty()
    }

    /// Remove every string added at or after `count`, and cut the byte buffer
    /// back to `buf_len`, returning the buffer's capacity to the allocator.
    pub fn truncate(&mut self, count: usize, buf_len: usize) {
        if count < self.offsets.len() {
            for &(start, len) in &self.offsets[count..] {
                let start = start as usize;
                let value = std::str::from_utf8(&self.buf[start..start + len as usize])
                    .expect("string arena holds valid UTF-8")
                    .to_owned();
                self.map.remove(value.as_str());
            }
            self.offsets.truncate(count);
        }
        if buf_len < self.buf.len() {
            self.buf.truncate(buf_len);
            self.buf.shrink_to_fit();
        }
    }

    pub fn stats(&self) -> ArenaStats {
        ArenaStats {
            entries: self.buf.len(),
            len_bytes: self.buf.len(),
            capacity_bytes: self.buf.capacity(),
            ever_allocated_bytes: self.ever_allocated_bytes,
        }
    }

    pub fn table_stats(&self) -> InternerStats {
        InternerStats::estimate(
            self.map.len(),
            self.map.capacity(),
            size_of::<Box<str>>(),
            size_of::<StringId>(),
        )
    }
}

impl Default for StringInterner {
    fn default() -> Self {
        Self::new()
    }
}
