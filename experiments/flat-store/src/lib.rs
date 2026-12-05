//! A flat store for the memory-thin compiler: typed arenas addressed by 32-bit
//! ids, one structural interner per table, width-carrying spans, mark-based
//! phase truncation, and per-arena byte counters.
//!
//! This is the U5 prototype of the programme plan,
//! `plans/rustc-memory-speed-plan.md`, and of the ~194 MB global-index budget
//! that plan prices in `reports/s3-10x-programme.md` — both in the Busting Bro
//! drive (`~/.capy/drive/captain-busting-bro/`), neither of them here. Its byte
//! counters are the number that budget is checked against: `Store::bytes()`
//! answers "how many bytes does the type arena hold" from plain arithmetic,
//! with no allocator profiler. See `experiments/flat-store/README.md` for the
//! measured bytes per entry.
//!
//! Invariants this crate tests:
//!
//! - Interning is idempotent: the same structural key returns the same id and
//!   appends nothing.
//! - Inside one store, identity is the id; across stores, identity is the
//!   structural hash fixed at intern time (`Store::ty_eq_cross`).
//! - `Store::truncate(mark)` frees exactly the entries a phase added and hands
//!   the capacity back, not just the vector length.
//! - Byte counters equal `entries * size_of::<T>()` per arena.

mod arena;
mod bytes;
pub mod codec;
pub mod count;
mod defs;
mod fidelity;
mod hash;
mod hir;
mod id;
mod ingest;
mod interner;
pub mod lexer;
mod mir;
pub mod query;
pub mod render;
mod span;
mod store;
mod types;

pub use arena::Arena;
pub use bytes::{ArenaStats, InternerBytes, InternerStats, RowBytes, StoreBytes};
pub use count::{Body, Counts as StructureCounts, Discard, Item, ItemKind, NodeKind, Sink};
pub use defs::{DefData, DefKind, DefPathHash, ImplData, Signature, Visibility};
pub use hir::{HirData, HirKind};
pub use fidelity::{check, check_keeping_renders, Finding, Renders};
pub use fidelity::quote as fidelity_json_quote;
pub use fidelity::sha256_hex;
pub use id::{
    ArenaId, ArgElemId, ArgsId, BodyId, DefId, FileId, HirId, ImplId, LocalId, MarkId, PredId,
    ScopeId, SigId, StmtId, StringId, TyId,
};
pub use ingest::{
    measure, measure_audited, measure_audited_shape, measure_shape, measure_with_store,
    measure_with_store_shape, stream_with_store_shape, def_kind, Audit, AuditBody, AuditDef, AuditNode,
    Report, Rows, Shape, UNSEEN,
};
pub use interner::{Interner, SliceInterner, StringInterner};
pub use lexer::{Kind as TokenKind, Lexer, Token};
pub use mir::{BodyData, LocalDecl, SourceScope, Stmt, StmtKind};
pub use span::{SourceFile, Span};
pub use store::{ArenaPlan, Counts, Store};
pub use types::{ArgSlice, PredData, PredKind, PrimTy, TyData, TyKind};
