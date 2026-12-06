//! The flat store: the arenas the whole design is priced in.
//!
//! Every row here is one the budget table names, and the byte basis is the one
//! `experiments/flat-store` measured: capacity, not live length, because a
//! resident page counts toward a process peak whether its contents are live or
//! not. At 1,000,000 lines the measured reservation is 84.09 MB — HIR 52.18 MB
//! at 16 B per node, bodies 9.13 MB at 87.3 B per body, def index 14.00 MB,
//! strings 5.31 MB, types 3.41 MB, files 0.07 MB — and the authoritative rows
//! live in `harness/tests/fixtures/claims/real-source.json`.

use busty_span::{BytePos, FileId, Footprint, Span};

pub type DefId = u32;
pub type HirId = u32;
pub type BodyId = u32;
pub type TyId = u32;
pub type StrId = u32;
pub type ImplId = u32;

/// One HIR node, 16 B.
///
/// `{kind u8, span {file u16, lo u32, width u16}, def u32}` is 13 bytes and 16 by
/// alignment; the pack that took the row from 20 B to 16 B is worth −22.71 MB at
/// 1M lines (the Busting Bro drive's `reports/m7-c1.md`, merged as `3085ce4`). The assertion below is the
/// budget row, in the type system.
#[derive(Clone, Copy, Debug)]
pub struct HirNode {
    pub kind: u8,
    pub span: Span,
    pub def: DefId,
}

const _: () = assert!(std::mem::size_of::<HirNode>() == 16, "the HIR row is budgeted at 16 B/node");

#[derive(Clone, Debug, Default)]
pub struct DefRow {
    pub span_lo: BytePos,
    pub file: FileId,
    pub name: StrId,
    pub kind: u8,
    pub parent: DefId,
}

#[derive(Clone, Debug, Default)]
pub struct BodyData {
    pub owner: DefId,
    pub first_hir: HirId,
    pub stmts: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TyKind {
    Bool,
    Char,
    Int,
    Uint,
    Float,
    Str,
    Never,
    Tuple,
    Adt,
    Ref,
    FnPtr,
    Param,
    Error,
}

#[derive(Clone, Copy, Debug)]
pub struct TyData {
    pub kind: TyKind,
    pub arg0: TyId,
    pub arg1: TyId,
    pub def: DefId,
}

#[derive(Clone, Debug, Default)]
pub struct ImplRow {
    pub self_ty: TyId,
    pub trait_ty: TyId,
    pub span_lo: BytePos,
    pub file: FileId,
}

/// A truncation point: what `store.truncate(mark)` returns to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Mark(u64);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Counts {
    pub files: u32,
    pub defs: u32,
    pub hir: u32,
    pub bodies: u32,
    pub types: u32,
    pub strings: u32,
    pub impls: u32,
}

#[derive(Default)]
pub struct Store {
    pub files: Vec<(String, u32)>,
    pub defs: Vec<DefRow>,
    pub hir: Vec<HirNode>,
    pub bodies: Vec<BodyData>,
    pub types: Vec<TyData>,
    pub impls: Vec<ImplRow>,
    strings: StringInterner,
}

impl Store {
    pub fn new() -> Store {
        Store::default()
    }

    pub fn mark(&self) -> Mark {
        Mark((self.defs.len() as u64) | ((self.hir.len() as u64) << 20) | ((self.bodies.len() as u64) << 42))
    }

    /// Drop everything after `mark`. This is how a per-item pipeline frees an
    /// item's body once its object exists; the crate-wide rows (defs, types,
    /// impls) are never truncated, because the coherence index is keyed in them.
    pub fn truncate(&mut self, mark: Mark) {
        let defs = (mark.0 & 0xF_FFFF) as usize;
        let hir = ((mark.0 >> 20) & 0x3F_FFFF) as usize;
        let bodies = ((mark.0 >> 42) & 0x3F_FFFF) as usize;
        self.hir.truncate(hir);
        self.bodies.truncate(bodies);
        self.defs.truncate(defs);
    }

    pub fn add_file(&mut self, name: impl Into<String>, len: u32) -> Option<FileId> {
        if self.files.len() >= u16::MAX as usize {
            return None;
        }
        self.files.push((name.into(), len));
        Some(FileId((self.files.len() - 1) as u16))
    }

    pub fn add_def(&mut self, row: DefRow) -> DefId {
        self.defs.push(row);
        (self.defs.len() - 1) as DefId
    }

    pub fn push_hir(&mut self, node: HirNode) -> HirId {
        self.hir.push(node);
        (self.hir.len() - 1) as HirId
    }

    pub fn add_body(&mut self, body: BodyData) -> BodyId {
        self.bodies.push(body);
        (self.bodies.len() - 1) as BodyId
    }

    pub fn intern_str(&mut self, s: &str) -> StrId {
        self.strings.intern(s)
    }

    pub fn intern_ty(&mut self, ty: TyData) -> TyId {
        if let Some(i) = self.types.iter().position(|t| same_ty(t, &ty)) {
            return i as TyId;
        }
        self.types.push(ty);
        (self.types.len() - 1) as TyId
    }

    pub fn counts(&self) -> Counts {
        Counts {
            files: self.files.len() as u32,
            defs: self.defs.len() as u32,
            hir: self.hir.len() as u32,
            bodies: self.bodies.len() as u32,
            types: self.types.len() as u32,
            strings: self.strings.live() as u32,
            impls: self.impls.len() as u32,
        }
    }
}

fn same_ty(a: &TyData, b: &TyData) -> bool {
    a.kind == b.kind && a.arg0 == b.arg0 && a.arg1 == b.arg1 && a.def == b.def
}

/// Strings are interned once and referenced by `u32`; the row is budgeted at
/// 5.31 MB for 76,559 distinct strings at 1M lines (measured).
#[derive(Default)]
pub struct StringInterner {
    bytes: Vec<u8>,
    table: Vec<(u32, u32)>,
}

impl StringInterner {
    pub fn intern(&mut self, s: &str) -> StrId {
        if let Some(i) = self.table.iter().position(|(off, len)| {
            let (off, len) = (*off as usize, *len as usize);
            self.bytes.get(off..off + len) == Some(s.as_bytes())
        }) {
            return i as StrId;
        }
        let off = self.bytes.len() as u32;
        self.bytes.extend_from_slice(s.as_bytes());
        self.table.push((off, s.len() as u32));
        (self.table.len() - 1) as StrId
    }

    pub fn get(&self, id: StrId) -> Option<&str> {
        let (off, len) = *self.table.get(id as usize)?;
        std::str::from_utf8(self.bytes.get(off as usize..(off + len) as usize)?).ok()
    }

    pub fn live(&self) -> usize {
        self.table.len()
    }
}

impl Footprint for Store {
    fn resident_bytes(&self) -> u64 {
        busty_span::vec_capacity_bytes(&self.files)
            + self.files.iter().map(|(n, _)| n.len() as u64).sum::<u64>()
            + busty_span::vec_capacity_bytes(&self.defs)
            + busty_span::vec_capacity_bytes(&self.hir)
            + busty_span::vec_capacity_bytes(&self.bodies)
            + busty_span::vec_capacity_bytes(&self.types)
            + busty_span::vec_capacity_bytes(&self.impls)
            + self.strings.bytes.capacity() as u64
            + busty_span::vec_capacity_bytes(&self.strings.table)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hir_row_is_sixteen_bytes() {
        assert_eq!(std::mem::size_of::<HirNode>(), 16);
    }

    #[test]
    fn truncation_drops_a_body_and_its_nodes_not_the_def() {
        let mut store = Store::new();
        let file = store.add_file("a.rs", 10).unwrap();
        let def = store.add_def(DefRow { file, ..DefRow::default() });
        let mark = store.mark();
        store.push_hir(HirNode { kind: 1, span: Span::new(file, 0, 1), def });
        store.add_body(BodyData { owner: def, first_hir: 0, stmts: 1 });
        assert_eq!(store.counts().hir, 1);
        store.truncate(mark);
        assert_eq!(store.counts().hir, 0);
        assert_eq!(store.counts().bodies, 0);
        assert_eq!(store.counts().defs, 1, "a def is crate-wide and is never truncated");
    }

    #[test]
    fn strings_intern_once() {
        let mut store = Store::new();
        let a = store.intern_str("core");
        let b = store.intern_str("core");
        assert_eq!(a, b);
        assert_eq!(store.strings.get(a), Some("core"));
        assert_eq!(store.counts().strings, 1);
    }

    #[test]
    fn the_file_bound_is_refused_by_name() {
        let mut store = Store::new();
        for i in 0..u16::MAX as usize {
            assert!(store.add_file(format!("f{i}"), 0).is_some());
        }
        assert!(store.add_file("too-many", 0).is_none());
    }
}
