use std::collections::HashMap;
use std::hash::Hash;
use std::mem::size_of;

use crate::bytes::{ArenaStats, InternerStats};
use crate::hash::Fnv;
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

    pub fn entries(&self) -> impl Iterator<Item = (&K, &I)> {
        self.map.iter()
    }

    /// Drop every entry, for a decode that re-inserts the rows it just read.
    pub fn clear(&mut self) {
        self.map.clear();
    }

    /// Drop entries whose id is at or above the mark and return the table's
    /// capacity to the allocator.
    pub fn truncate(&mut self, len: usize) {
        self.map.retain(|_, id| id.index() < len);
        self.map.shrink_to_fit();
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

    /// Drop every bucket and chain row, for a decode that re-inserts the rows.
    pub fn clear(&mut self) {
        self.map.clear();
        self.chain.clear();
        self.hashes.clear();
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
        self.chain.shrink_to_fit();
        self.hashes.shrink_to_fit();
        self.map.shrink_to_fit();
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
            held_bytes: map.held_bytes
                + self.hashes.len() * size_of::<u64>()
                + self.chain.len() * size_of::<u32>(),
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

/// One UTF-8 buffer plus a hash index: every distinct string stored once.
///
/// The table keys on the content hash and resolves collisions by comparing the
/// bytes in the buffer, so a string is stored once rather than once in the
/// buffer and again in a boxed key. The offsets, chain and hash log are part of
/// the table's resident bytes and are counted in `table_stats`.
#[derive(Debug)]
pub struct StringInterner {
    buf: Vec<u8>,
    offsets: Vec<(u32, u32)>,
    map: HashMap<u64, StringId>,
    chain: Vec<u32>,
    hashes: Vec<u64>,
    ever_allocated_bytes: usize,
}

impl StringInterner {
    pub fn new() -> Self {
        Self {
            buf: Vec::new(),
            offsets: Vec::new(),
            map: HashMap::new(),
            chain: Vec::new(),
            hashes: Vec::new(),
            ever_allocated_bytes: 0,
        }
    }

    fn hash(value: &str) -> u64 {
        let mut hash = Fnv::new();
        hash.bytes(value.as_bytes());
        hash.finish()
    }

    fn next(&self, id: StringId) -> Option<StringId> {
        let next = self.chain[id.index()];
        (next != NO_NEXT).then(|| StringId::from_raw(next))
    }

    pub fn intern(&mut self, value: &str) -> StringId {
        let hash = Self::hash(value);
        let mut current = self.map.get(&hash).copied();
        while let Some(id) = current {
            if self.get(id) == value {
                return id;
            }
            current = self.next(id);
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
        let next = self.map.get(&hash).copied().map_or(NO_NEXT, StringId::raw);
        self.chain.push(next);
        self.hashes.push(hash);
        self.map.insert(hash, id);
        id
    }

    /// The id this exact text already has, without interning it.
    pub fn lookup(&self, value: &str) -> Option<StringId> {
        let hash = Self::hash(value);
        let mut current = self.map.get(&hash).copied();
        while let Some(id) = current {
            if self.get(id) == value {
                return Some(id);
            }
            current = self.next(id);
        }
        None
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

    pub fn iter(&self) -> impl Iterator<Item = (StringId, &str)> {
        (0..self.offsets.len()).map(|index| {
            let id = StringId::from_index(index);
            (id, self.get(id))
        })
    }

    pub fn is_empty(&self) -> bool {
        self.offsets.is_empty()
    }

    /// Remove every string added at or after `count`, cut the byte buffer back
    /// to `buf_len`, and shrink both back to fit.
    pub fn truncate(&mut self, count: usize, buf_len: usize) {
        if count < self.offsets.len() {
            self.offsets.truncate(count);
            self.chain.truncate(count);
            self.hashes.truncate(count);
            self.map.clear();
            for (index, &hash) in self.hashes.iter().enumerate() {
                self.map.insert(hash, StringId::from_index(index));
            }
            self.offsets.shrink_to_fit();
            self.chain.shrink_to_fit();
            self.hashes.shrink_to_fit();
            self.map.shrink_to_fit();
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
        let map = InternerStats::estimate(
            self.map.len(),
            self.map.capacity(),
            size_of::<u64>(),
            size_of::<StringId>(),
        );
        InternerStats {
            entries: self.offsets.len(),
            capacity: map.capacity,
            held_bytes: map.held_bytes
                + self.chain.len() * size_of::<u32>()
                + self.hashes.len() * size_of::<u64>()
                + self.offsets.len() * size_of::<(u32, u32)>(),
            estimate_bytes: map.estimate_bytes
                + self.chain.capacity() * size_of::<u32>()
                + self.hashes.capacity() * size_of::<u64>()
                + self.offsets.capacity() * size_of::<(u32, u32)>(),
        }
    }
}

impl Default for StringInterner {
    fn default() -> Self {
        Self::new()
    }
}
