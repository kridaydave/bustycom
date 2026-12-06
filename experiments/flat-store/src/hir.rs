use crate::id::DefId;
use crate::span::Span;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum HirKind {
    Item,
    Expr,
    Stmt,
    Pat,
    Ty,
    Path,
}

impl HirKind {
    /// The three-bit code a node carries, and the inverse of [`Self::from_bits`].
    pub const fn bits(self) -> u32 {
        self as u32
    }

    /// The kind a packed node names, or `None` when the three bits are not a
    /// kind — which a store built through [`HirData::new`] cannot produce.
    pub const fn from_bits(bits: u32) -> Option<Self> {
        Some(match bits {
            0 => Self::Item,
            1 => Self::Expr,
            2 => Self::Stmt,
            3 => Self::Pat,
            4 => Self::Ty,
            5 => Self::Path,
            _ => return None,
        })
    }
}

/// One HIR node. It carries its own width inside the span, never an absolute
/// byte offset, so an identical subtree can move between files unchanged.
///
/// The row is **12 bytes, not 16**: the kind rides in the low three bits of the
/// definition word instead of a byte of its own, which used to open a word of
/// alignment padding (`kind: u8`, three pad, an eight-byte span, a `u32` def).
/// At 1M lines that padding is 3 x 3,261,385 = 9.79 MB of the HIR row, and the
/// row is the store's largest.
///
/// The two escape rows are the price, and both are counted rather than silent:
///
/// - a crate with more than 2^29 - 1 = 536,870,911 definitions cannot be
///   addressed, because the definition keeps 29 of the word's 32 bits; the
///   ingest refuses such a tree with a named error, the way it refuses a
///   65,536th file, and the 1M tier holds 181,069;
/// - [`HirKind`] must stay inside three bits, which it does at six variants.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HirData {
    pub span: Span,
    def_kind: u32,
}

impl HirData {
    /// Bits the definition keeps in the packed word; the rest carry the kind.
    pub const DEF_BITS: u32 = 32 - 3;
    /// One past the largest definition id a node can name.
    pub const MAX_DEFS: u32 = 1 << Self::DEF_BITS;

    pub const fn new(kind: HirKind, span: Span, def: DefId) -> Self {
        Self {
            span,
            def_kind: (def.raw() << 3) | kind.bits(),
        }
    }

    pub const fn kind(&self) -> HirKind {
        match HirKind::from_bits(self.def_kind & 0b111) {
            Some(kind) => kind,
            None => panic!("packed HIR kind is not a variant, so the row is not an HirData"),
        }
    }

    pub const fn def(&self) -> DefId {
        DefId::from_raw(self.def_kind >> 3)
    }
}
