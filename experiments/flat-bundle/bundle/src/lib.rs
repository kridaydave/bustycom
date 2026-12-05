//! The flat per-item bundle: source in, one slice dump out.
//!
//! This is the writer half of M5 (`reports/m5-flat-bundle.md`, in the Busting Bro
//! drive). It takes
//! generated Rust source, recognises the item shape with a line-oriented
//! recogniser, lowers each item to a flat index-based IR (typed arenas, 32-bit
//! ids local to the item, `(file, lo, width)` spans), and writes the result as
//! one slice dump: a fixed header, one fixed-width index entry per item, a file
//! table, then one contiguous block per item.
//!
//! Three properties are deliberate, because they are the shape the memory-thin
//! compiler is gated on:
//!
//! - **No cross-item id space.** Ids are item-local; two items share nothing but
//!   a path hash. That is what keeps the index `O(items)` at 40 bytes an entry
//!   instead of a global reference graph, and it is the whole question this
//!   prototype is built to price.
//! - **Fixed-width rows.** Every entity is a fixed-size record, so a block is
//!   decodable with a cursor and its in-memory size is arithmetic, not an
//!   allocator measurement.
//! - **Spans are `(file, lo, width)`.** No absolute position, so identical
//!   subtrees keep their span when they move between items.
//!
//! Nothing here parses Rust in general: [`parse`] accepts exactly the grammar
//! [`source`] emits and fails loudly on anything else.

pub mod format;
pub mod ir;
pub mod parse;
pub mod source;
pub mod write;

pub use format::{Header, ItemEntry, HEADER_BYTES, ENTRY_BYTES};
pub use ir::{
    lower_item, ArgSlice, BodyRow, DefRow, HirRow, ItemIr, LocalRow, PredRow, ScopeRow, SigRow,
    Span, StmtRow, StringRow, TyRow,
};
pub use source::{generate, SourceShape};
pub use write::{write_bundle, BundleSummary};
