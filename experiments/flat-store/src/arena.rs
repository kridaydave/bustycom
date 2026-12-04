use std::marker::PhantomData;
use std::mem::size_of;

use crate::bytes::ArenaStats;
use crate::id::ArenaId;

/// A vector-backed typed arena whose entries are addressed by a 32-bit id.
#[derive(Debug)]
pub struct Arena<T, I: ArenaId> {
    data: Vec<T>,
    ever_allocated_bytes: usize,
    marker: PhantomData<I>,
}

impl<T, I: ArenaId> Arena<T, I> {
    pub fn new() -> Self {
        Self {
            data: Vec::new(),
            ever_allocated_bytes: 0,
            marker: PhantomData,
        }
    }

    pub fn with_capacity(capacity: usize) -> Self {
        let data = Vec::with_capacity(capacity);
        let ever_allocated_bytes = data.capacity() * size_of::<T>();
        Self {
            data,
            ever_allocated_bytes,
            marker: PhantomData,
        }
    }

    /// Reserve exactly `entries` slots, for a caller that knows its row count.
    ///
    /// `capacity()` is the next step of the vector's growth curve, so a report
    /// that quotes it is quoting an allocation policy: 25.65% slack at 10k
    /// lines and 40.73% at 500k, because those live counts sit below and above a
    /// power of two. A caller that counts first reserves the count, and then the
    /// capacity it reports is the bytes its rows hold.
    pub fn reserve_exact(&mut self, entries: usize) {
        if entries <= self.data.len() {
            return;
        }
        let before = self.data.capacity();
        self.data.reserve_exact(entries - self.data.len());
        let after = self.data.capacity();
        if after > before {
            self.ever_allocated_bytes += (after - before) * size_of::<T>();
        }
    }

    pub fn push(&mut self, value: T) -> I {
        let before = self.data.capacity();
        self.data.push(value);
        let after = self.data.capacity();
        if after > before {
            self.ever_allocated_bytes += (after - before) * size_of::<T>();
        }
        I::from_index(self.data.len() - 1)
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn capacity(&self) -> usize {
        self.data.capacity()
    }

    pub fn get(&self, id: I) -> Option<&T> {
        self.data.get(id.index())
    }

    pub fn get_mut(&mut self, id: I) -> Option<&mut T> {
        self.data.get_mut(id.index())
    }

    /// The entry at `id`, panicking if it is not live.
    pub fn expect(&self, id: I) -> &T {
        self.data.get(id.index()).expect("id into a live arena")
    }

    pub fn last_id(&self) -> Option<I> {
        (!self.data.is_empty()).then(|| I::from_index(self.data.len() - 1))
    }

    pub fn iter(&self) -> impl Iterator<Item = (I, &T)> {
        self.data
            .iter()
            .enumerate()
            .map(|(index, value)| (I::from_index(index), value))
    }

    /// A contiguous slice of entries, for body side tables that hold ranges.
    pub fn range(&self, start: u32, len: u32) -> &[T] {
        let start = start as usize;
        let end = start + len as usize;
        &self.data[start..end]
    }

    /// Cut the arena back to `len` entries and hand the capacity back.
    ///
    /// `Vec::truncate` alone drops the entries but keeps the allocation, which is
    /// the whole memory the phase was holding once the entries are dense ids.
    /// The shrink is what makes truncation a memory win rather than a logical one.
    pub fn truncate_shrink(&mut self, len: usize) {
        if len >= self.data.len() {
            return;
        }
        self.data.truncate(len);
        self.data.shrink_to_fit();
    }

    pub fn stats(&self) -> ArenaStats {
        let entry_bytes = size_of::<T>();
        ArenaStats {
            entries: self.data.len(),
            len_bytes: self.data.len() * entry_bytes,
            capacity_bytes: self.data.capacity() * entry_bytes,
            ever_allocated_bytes: self.ever_allocated_bytes,
        }
    }
}

impl<T, I: ArenaId> Default for Arena<T, I> {
    fn default() -> Self {
        Self::new()
    }
}
