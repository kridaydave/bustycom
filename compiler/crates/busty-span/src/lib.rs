//! Spans, source files, and the byte-accounting vocabulary.
//!
//! The shapes here are the ones the memory budget is written in: a source file
//! is addressed by a `u16` id (the store refuses a crate of more than 65,535
//! files by name, for the reason `experiments/flat-store` records), a span is
//! packed into eight bytes, and every crate-wide structure reports its resident
//! bytes through [`Footprint`] so the driver can price a phase against the
//! budget row it is allowed (see `docs/busty-compiler-architecture.md`).

use std::fmt;

/// A byte offset into one source file.
pub type BytePos = u32;

/// A source file's index. `u16`: the store refuses the 65,536th file.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct FileId(pub u16);

impl FileId {
    pub const DUMMY: FileId = FileId(u16::MAX);
}

/// A region of one source file: file id, start, and width in bytes.
///
/// `width: u16` is a bound, not a wish — the flat store clamps a wider span and
/// counts the clamp (`span_width_clamped`), and no tree in the measured ladder
/// has one.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Span {
    pub file: FileId,
    pub lo: BytePos,
    pub width: u16,
}

impl Span {
    pub const DUMMY: Span = Span { file: FileId::DUMMY, lo: 0, width: 0 };

    pub fn new(file: FileId, lo: BytePos, width: u16) -> Span {
        Span { file, lo, width }
    }

    pub fn hi(self) -> BytePos {
        self.lo.saturating_add(self.width as BytePos)
    }

    pub fn to(self, other: Span) -> Span {
        debug_assert_eq!(self.file, other.file, "a span cannot cross files");
        Span { file: self.file, lo: self.lo, width: other.hi().saturating_sub(self.lo) as u16 }
    }

    pub fn is_dummy(self) -> bool {
        self.file == FileId::DUMMY
    }
}

/// One file's text, kept for diagnostics and for re-reading a span's source.
pub struct SourceFile {
    pub name: String,
    pub src: String,
    /// Set by [`SourceMap::drop_text`]. An empty `src` a scan reads then means the
    /// file's text is gone, which is not the same answer as a file that was empty.
    pub dropped: bool,
}

impl SourceFile {
    pub fn text(&self, span: Span) -> Option<&str> {
        let text = self.src.get(span.lo as usize..span.hi() as usize)?;
        Some(text)
    }
}

/// The crate's files, in id order.
#[derive(Default)]
pub struct SourceMap {
    files: Vec<SourceFile>,
}

impl SourceMap {
    pub fn new() -> SourceMap {
        SourceMap { files: Vec::new() }
    }

    /// Add a file. Returns `None` at the 65,536th: the bound is the store's
    /// `u16` file id, and it fails by name rather than silently wrapping.
    pub fn add(&mut self, name: impl Into<String>, src: impl Into<String>) -> Option<FileId> {
        if self.files.len() >= u16::MAX as usize {
            return None;
        }
        self.files.push(SourceFile { name: name.into(), src: src.into(), dropped: false });
        Some(FileId((self.files.len() - 1) as u16))
    }

    pub fn get(&self, file: FileId) -> Option<&SourceFile> {
        self.files.get(file.0 as usize)
    }

    /// How many files the crate holds, which is the id the next one is handed: a
    /// phase that reads a file of its own mints the id against this and the caller
    /// registers the text under it afterwards.
    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Every file's text, in id order: what a pass that asks the crate's own
    /// words a question reads instead of its item tree.
    pub fn iter(&self) -> impl Iterator<Item = &SourceFile> {
        self.files.iter()
    }

    pub fn get_mut(&mut self, file: FileId) -> Option<&mut SourceFile> {
        self.files.get_mut(file.0 as usize)
    }

    /// Free one file's text, keeping its name. The driver calls this for every
    /// crate file once the parsed tree is dropped: nothing below the item pass
    /// re-reads a body slice from the crate's own sources (deferred bodies are
    /// re-read inside that pass), and holding the whole crate's text — about
    /// 2.7 MB at `tier:100k` — plus its allocator slack through codegen and the
    /// archive is pure peak. Diagnostics after this point lose the line/column
    /// of a span into a dropped file (the name remains), which is the same
    /// trade a stop-after phase makes; the item pass's own refusal paths use
    /// dummy spans, and a body that cannot be re-read is refused by name
    /// before this point matters.
    pub fn drop_text(&mut self, file: FileId) {
        if let Some(f) = self.files.get_mut(file.0 as usize) {
            f.src.clear();
            f.src.shrink_to_fit();
            f.dropped = true;
        }
    }

    /// Whether a file's text is still held. See [`SourceMap::drop_text`].
    pub fn has_text(&self, file: FileId) -> bool {
        self.files.get(file.0 as usize).is_some_and(|f| !f.src.is_empty())
    }

    /// Whether [`SourceMap::drop_text`] freed this file's text. A scan that asks
    /// what the file wrote cannot answer from an empty string: the file may have
    /// been empty, or its text may be gone.
    pub fn text_dropped(&self, file: FileId) -> bool {
        self.files.get(file.0 as usize).is_none_or(|f| f.dropped)
    }

    pub fn spans(&self) -> SpanMap<'_> {
        SpanMap { map: self }
    }
}

impl Footprint for SourceMap {
    fn resident_bytes(&self) -> u64 {
        self.files.iter().map(|f| (f.name.len() + f.src.len()) as u64).sum()
    }
}

/// Render a span as `name:line:col`-bearing text, the anchor of every message.
pub struct SpanMap<'a> {
    map: &'a SourceMap,
}

impl fmt::Display for SpanMap<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} file(s), {} byte(s)", self.map.files.len(), self.map.resident_bytes())
    }
}

/// Resident bytes of a phase's crate-wide state, in the basis the budget uses:
/// the capacity the allocator handed out, not the live length. A resident page
/// counts toward a process peak whether its contents are live or not, which is
/// why the store's own rows are read on the capacity basis
/// (the Busting Bro drive's `reports/m7-c1.md`).

pub trait Footprint {
    /// Capacity bytes this structure holds, the unit `docs/busty-compiler-architecture.md` prices.
    fn resident_bytes(&self) -> u64;
}

/// Bytes of capacity behind a `Vec`, which is what a reservation costs.
pub fn vec_capacity_bytes<T>(v: &Vec<T>) -> u64 {
    (v.capacity() * std::mem::size_of::<T>()) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn span_is_eight_bytes() {
        assert_eq!(std::mem::size_of::<Span>(), 8);
        assert_eq!(std::mem::size_of::<FileId>(), 2);
    }

    #[test]
    fn spans_never_cross_files() {
        let mut map = SourceMap::new();
        let file = map.add("a.rs", "fn main() {}\n").unwrap();
        let a = Span::new(file, 0, 4);
        let b = Span::new(file, 10, 4);
        assert_eq!(a.to(b).width, 14);
        assert_eq!(map.get(file).unwrap().text(a), Some("fn m"));
    }

    #[test]
    fn the_file_bound_fails_by_name() {
        let mut map = SourceMap::new();
        for i in 0..u16::MAX as usize {
            assert!(map.add(format!("f{i}.rs"), "").is_some());
        }
        assert!(map.add("overflow.rs", "").is_none());
    }
}
