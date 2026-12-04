use crate::id::{FileId, StringId};

/// A byte span inside one file: `(file, lo, width)`.
///
/// There is deliberately no absolute position and no separate `hi`: `lo` and
/// `width` are file-local, so an identical subtree keeps the same span when it
/// is moved, deduplicated or shared between files, which is the property the
/// green-node layout in the programme rests on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Span {
    pub file: FileId,
    pub lo: u32,
    pub width: u32,
}

impl Span {
    pub const fn new(file: FileId, lo: u32, width: u32) -> Self {
        Self { file, lo, width }
    }

    pub const fn end(self) -> u32 {
        self.lo + self.width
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
        Some(Self {
            file: self.file,
            lo,
            width: end - lo,
        })
    }
}

/// One row of the file table that spans index into.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SourceFile {
    pub name: StringId,
    pub size: u32,
}
