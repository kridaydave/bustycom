use crate::id::{FileId, StringId};

/// A byte span inside one file: `(file, lo, width)`, packed for the arena row.
///
/// There is deliberately no absolute position and no separate `hi`: `lo` and
/// `width` are file-local, so an identical subtree keeps the same span when it
/// is moved, deduplicated or shared between files, which is the property the
/// green-node layout in the programme rests on.
///
/// `lo` comes first so the two `u16` fields fill the word `lo` opens: eight
/// bytes, four-aligned, from what used to be twelve. `Span` is a `u16` file id
/// and a `u16` width, and both have an escape row rather than a redesign:
///
/// - a crate with more than 65,535 files cannot be addressed, so the ingest
///   refuses such a tree with a named error instead of truncating a file id;
/// - a single node or body wider than 65,535 bytes is clamped, and the ingest
///   counts those rows as `span_width_clamped`, so the clamp is a measurement
///   and not a silence.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Span {
    pub lo: u32,
    pub file: u16,
    pub width: u16,
}

impl Span {
    pub const fn new(file: FileId, lo: u32, width: u32) -> Self {
        Self {
            lo,
            file: file.raw() as u16,
            width: if width > u16::MAX as u32 {
                u16::MAX
            } else {
                width as u16
            },
        }
    }

    /// The file this span names, as the id the store's file table is keyed by.
    pub const fn file_id(self) -> FileId {
        FileId::from_raw(self.file as u32)
    }

    pub const fn end(self) -> u32 {
        self.lo + self.width as u32
    }

    pub const fn is_empty(self) -> bool {
        self.width == 0
    }

    /// The smallest span covering both, when they are in the same file.
    pub fn join(self, other: Self) -> Option<Self> {
        if self.file != other.file {
            return None;
        }
        let lo = self.lo.min(other.lo);
        let end = self.end().max(other.end());
        Some(Self::new(self.file_id(), lo, end - lo))
    }
}

/// One row of the file table that spans index into.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SourceFile {
    pub name: StringId,
    pub size: u32,
}
