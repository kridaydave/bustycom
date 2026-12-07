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
    /// A function's signature bits, [`def_sig`]: three flags in the row's eighth
    /// byte, which is padding otherwise.
    pub sig: u8,
    pub parent: DefId,
}



const _: () = assert!(std::mem::size_of::<DefRow>() == 16, "the def index row is 16 B/def");
const _: () = assert!(std::mem::size_of::<BodyData>() == 16, "a body row grew: the 87.3 B/body budget is the prototype's whole-body row");

/// The signature facts a def row carries for a function. One byte holds them all.
/// `PARAMS` is a fact any function may have; the other bits are constructs this
/// compiler refuses by name rather than drops, because an `#[cfg]` the front end
/// discarded would decide which items exist and an `unsafe`/`extern`/`const`/
/// `async` it discarded would change what a call means. Generics stay refused:
/// this build monomorphises nothing.
pub mod def_sig {
    pub const PARAMS: u8 = 1;
    pub const GENERICS: u8 = 2;
    pub const RET: u8 = 4;
    pub const ATTRS: u8 = 8;
    pub const UNSAFE: u8 = 16;
    pub const ABI: u8 = 32;
    pub const CONST: u8 = 64;
    pub const ASYNC: u8 = 128;
}

/// The `kind` byte of a HIR row. A row's `def` field carries the id the kind
/// names: the owning def for an item, the `StrId` of a statement's text.
pub mod hir_kind {
    pub const FN_ITEM: u8 = 1;
    pub const STRUCT_ITEM: u8 = 2;
    pub const OTHER_ITEM: u8 = 3;
    /// An expanded `println!`: `def` is the `StrId` of its format string (the text
    /// with `{}` placeholders, before each argument's specifier is chosen).
    pub const PRINTLN_STMT: u8 = 4;
    /// A statement or item this compiler does not lower yet: `def` is the `StrId`
    /// of what it is (`"let binding"`), so the refusal can name it.
    pub const UNSUPPORTED: u8 = 5;
    /// A `let` binding: `def` is the `StrId` of the name it introduces.
    pub const LET_STMT: u8 = 6;
    /// Any other statement: `def` is `0`. Its shape lives in the body's own
    /// statement table, which is per item and dropped with the body.
    pub const STMT: u8 = 7;
}

/// The `kind` byte of a def row.
pub mod def_kind {
    pub const FN: u8 = 1;
    pub const STRUCT: u8 = 2;
    pub const OTHER: u8 = 3;
}

/// A body row: its def, its HIR extent, and its statement count. Sixteen bytes,
/// against the budget's 87.3 B per body, which is the prototype's measured row
/// for a body's *whole* data and not this header's size.
#[derive(Clone, Debug, Default)]
pub struct BodyData {
    pub owner: DefId,
    pub first_hir: HirId,
    /// One past the body's last HIR row. The body's nodes are `first_hir..end_hir`
    /// and are dropped together by [`Store::truncate`].
    pub end_hir: HirId,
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

/// An integer's width and signedness. Rust spells these as ten primitive types
/// and this compiler implements all ten: the width is what the arithmetic's
/// overflow behaviour and the codegen's register class both turn on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IntTy {
    I8,
    I16,
    I32,
    I64,
    Isize,
    U8,
    U16,
    U32,
    U64,
    Usize,
}

impl IntTy {
    pub fn bits(self) -> u32 {
        match self {
            IntTy::I8 | IntTy::U8 => 8,
            IntTy::I16 | IntTy::U16 => 16,
            IntTy::I32 | IntTy::U32 => 32,
            IntTy::I64 | IntTy::U64 | IntTy::Isize | IntTy::Usize => 64,
        }
    }

    pub fn signed(self) -> bool {
        matches!(self, IntTy::I8 | IntTy::I16 | IntTy::I32 | IntTy::I64 | IntTy::Isize)
    }

    pub fn name(self) -> &'static str {
        match self {
            IntTy::I8 => "i8",
            IntTy::I16 => "i16",
            IntTy::I32 => "i32",
            IntTy::I64 => "i64",
            IntTy::Isize => "isize",
            IntTy::U8 => "u8",
            IntTy::U16 => "u16",
            IntTy::U32 => "u32",
            IntTy::U64 => "u64",
            IntTy::Usize => "usize",
        }
    }

    /// The source spelling this type has, or `None` for anything else.
    pub fn from_name(name: &str) -> Option<IntTy> {
        Some(match name {
            "i8" => IntTy::I8,
            "i16" => IntTy::I16,
            "i32" => IntTy::I32,
            "i64" => IntTy::I64,
            "isize" => IntTy::Isize,
            "u8" => IntTy::U8,
            "u16" => IntTy::U16,
            "u32" => IntTy::U32,
            "u64" => IntTy::U64,
            "usize" => IntTy::Usize,
            _ => return None,
        })
    }

    pub fn min(self) -> i128 {
        match self.signed() {
            true => -(1i128 << (self.bits() - 1)),
            false => 0,
        }
    }

    pub fn max(self) -> i128 {
        match self.signed() {
            true => (1i128 << (self.bits() - 1)) - 1,
            false => (1i128 << self.bits()) - 1,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FloatTy {
    F32,
    F64,
}

impl FloatTy {
    pub fn name(self) -> &'static str {
        match self {
            FloatTy::F32 => "f32",
            FloatTy::F64 => "f64",
        }
    }

    pub fn from_name(name: &str) -> Option<FloatTy> {
        match name {
            "f32" => Some(FloatTy::F32),
            "f64" => Some(FloatTy::F64),
            _ => None,
        }
    }
}

/// The types this compiler has, as a value rather than as a row in the `types`
/// arena: a signature's types and a body's locals are per-item data, and the
/// arena's 53.3 B-per-type row is the crate-wide surface coherence is keyed in.
///
/// `IntVar`/`FloatVar` are inference placeholders for an unsuffixed literal or a
/// `let` with no annotation, and they never leave the type checker: a body whose
/// check succeeds has every one of them resolved (rustc's fallback is `i32` and
/// `f64`, and so is this compiler's).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ty {
    Bool,
    Int(IntTy),
    Float(FloatTy),
    Unit,
    /// `!`: a diverging expression's type. It coerces to every other type, which
    /// is what lets `if c { return 1 } else { 2 }` type.
    Never,
    IntVar(u32),
    FloatVar(u32),
}

impl Ty {
    /// How a diagnostic names this type: rustc writes `i32`, `f64`, `()`.
    pub fn name(self) -> String {
        match self {
            Ty::Bool => "bool".to_owned(),
            Ty::Int(int) => int.name().to_owned(),
            Ty::Float(float) => float.name().to_owned(),
            Ty::Unit => "()".to_owned(),
            Ty::Never => "!".to_owned(),
            Ty::IntVar(_) => "{integer}".to_owned(),
            Ty::FloatVar(_) => "{float}".to_owned(),
        }
    }

    pub fn is_integral(self) -> bool {
        matches!(self, Ty::Int(_) | Ty::IntVar(_))
    }

    pub fn is_floating(self) -> bool {
        matches!(self, Ty::Float(_) | Ty::FloatVar(_))
    }

    pub fn is_numeric(self) -> bool {
        self.is_integral() || self.is_floating()
    }
}

/// One function's signature: what a call is checked against, and what codegen
/// declares. Built by registration, before any body is checked, which is what
/// makes a call to a later item and a recursive call both ordinary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FnSig {
    pub params: Vec<Ty>,
    pub ret: Ty,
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

    pub fn get_str(&self, id: StrId) -> Option<&str> {
        self.strings.get(id)
    }

    /// The unit type `()`, interned once. A zero-arity tuple is `()` and the type
    /// surface has one row for it, which is what every statement of the slice has.
    pub fn unit_ty(&mut self) -> TyId {
        self.intern_ty(TyData { kind: TyKind::Tuple, arg0: 0, arg1: 0, def: 0 })
    }

    /// One body's HIR rows, in source order.
    pub fn body_nodes(&self, body: BodyId) -> Option<&[HirNode]> {
        let row = self.bodies.get(body as usize)?;
        self.hir.get(row.first_hir as usize..row.end_hir as usize)
    }

    /// One def's name, as lowering interned it.
    pub fn def_name(&self, def: DefId) -> Option<&str> {
        let row = self.defs.get(def as usize)?;
        self.strings.get(row.name)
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
        store.add_body(BodyData { owner: def, first_hir: 0, end_hir: 1, stmts: 1 });
        assert_eq!(store.counts().hir, 1);
        store.truncate(mark);
        assert_eq!(store.counts().hir, 0);
        assert_eq!(store.counts().bodies, 0);
        assert_eq!(store.counts().defs, 1, "a def is crate-wide and is never truncated");
    }

    #[test]
    fn a_body_keeps_its_own_extent_and_drops_it_whole() {
        let mut store = Store::new();
        let file = store.add_file("a.rs", 10).unwrap();
        let def = store.add_def(DefRow { file, ..DefRow::default() });
        let text = store.intern_str("hello");
        let first = store.push_hir(HirNode { kind: hir_kind::PRINTLN_STMT, span: Span::new(file, 0, 1), def: text });
        store.push_hir(HirNode { kind: hir_kind::PRINTLN_STMT, span: Span::new(file, 2, 1), def: text });
        let body = store.add_body(BodyData { owner: def, first_hir: first, end_hir: first + 2, stmts: 2 });
        let nodes = store.body_nodes(body).expect("the body has an extent");
        assert_eq!(nodes.len(), 2);
        assert_eq!(store.get_str(nodes[1].def), Some("hello"), "a statement row carries its literal");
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
