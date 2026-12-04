//! The flat per-item IR: fixed-width rows, item-local 32-bit ids, `(file, lo,
//! width)` spans.
//!
//! One [`ItemIr`] is one unit the backend is fed. Its ids index its own rows and
//! mean nothing in another item, which is the property the bundle rests on: an
//! item is decodable without any other item, so a worker can materialise one and
//! never touch the rest.

use std::collections::HashMap;

use crate::parse::ParsedItem;

/// A byte span inside one file: `(file, lo, width)`.
///
/// There is deliberately no absolute position and no separate `hi`, so an
/// identical subtree keeps its span when it moves between files.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
pub struct Span {
    pub file: u32,
    pub lo: u32,
    pub width: u32,
}

impl Span {
    pub const fn new(file: u32, lo: u32, width: u32) -> Self {
        Self { file, lo, width }
    }

    pub const fn end(self) -> u32 {
        self.lo + self.width
    }

    pub const fn is_empty(self) -> bool {
        self.width == 0
    }
}

// Item-local 32-bit ids. Named, but plain integers: an id is a row index, and a
// comparison is a `u32`, which is the whole point of the layout.
pub type TyId = u32;
pub type ArgsId = u32;
pub type PredId = u32;
pub type DefId = u32;
pub type SigId = u32;
pub type HirId = u32;
pub type BodyId = u32;
pub type StmtId = u32;
pub type LocalId = u32;
pub type ScopeId = u32;
pub type StringId = u32;

pub const TY_PRIM: u8 = 0;
pub const TY_REF: u8 = 1;
pub const TY_ADT: u8 = 2;
pub const TY_FN: u8 = 3;

pub const DEF_FN: u8 = 0;
pub const DEF_STRUCT: u8 = 1;

pub const HIR_STMT: u8 = 0;
pub const HIR_EXPR: u8 = 1;
pub const HIR_CALL: u8 = 2;

pub const STMT_ASSIGN: u8 = 0;
pub const STMT_CALL: u8 = 1;

/// One interned type. `a`/`b`/`c` are the structural key's ids, so the same key
/// gives the same row.
#[derive(Clone, Copy, Default, Debug)]
pub struct TyRow {
    pub kind: u8,
    pub a: TyId,
    pub b: TyId,
    pub c: u32,
    pub hash: u64,
}

/// A shared run of argument ids: `(start, len)` into the item's element arena.
#[derive(Clone, Copy, Default, Debug)]
pub struct ArgSlice {
    pub start: u32,
    pub len: u32,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct PredRow {
    pub kind: u8,
    pub a: TyId,
    pub b: TyId,
    pub c: u32,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct DefRow {
    pub path_hash: u64,
    pub kind: u8,
    pub name: StringId,
    pub span_file: u32,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct SigRow {
    pub def: DefId,
    pub ret: TyId,
    pub args: ArgsId,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct HirRow {
    pub kind: u8,
    pub def: DefId,
    pub span: Span,
}

/// The body header: three `(start, len)` ranges into the item's flat tables.
#[derive(Clone, Copy, Default, Debug)]
pub struct BodyRow {
    pub stmt_start: u32,
    pub stmt_len: u32,
    pub local_start: u32,
    pub local_len: u32,
    pub scope_start: u32,
    pub scope_len: u32,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct StmtRow {
    pub kind: u8,
    pub lhs: LocalId,
    pub span: Span,
    pub hash: u64,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct LocalRow {
    pub ty: TyId,
    pub name: StringId,
    pub mutable: u8,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct ScopeRow {
    pub parent: u32,
    pub flags: u32,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct StringRow {
    pub off: u32,
    pub len: u32,
}

/// One item's flat IR: a typed arena per entity kind, plus the strings those
/// rows index into.
///
/// The interners are lowering-time state only: they are what makes a repeated
/// key return the same row, and they never reach the bundle.
pub struct ItemIr {
    pub file: u32,
    pub span: Span,
    pub stmts: usize,
    pub types: Vec<TyRow>,
    pub arg_slices: Vec<ArgSlice>,
    pub arg_elems: Vec<TyId>,
    pub preds: Vec<PredRow>,
    pub defs: Vec<DefRow>,
    pub sigs: Vec<SigRow>,
    pub hir: Vec<HirRow>,
    pub bodies: Vec<BodyRow>,
    pub stmt_rows: Vec<StmtRow>,
    pub locals: Vec<LocalRow>,
    pub scopes: Vec<ScopeRow>,
    pub string_rows: Vec<StringRow>,
    pub string_bytes: Vec<u8>,
    type_intern: HashMap<(u8, TyId, TyId, u32), TyId>,
    arg_intern: HashMap<Vec<TyId>, ArgsId>,
    def_intern: HashMap<u64, DefId>,
    string_intern: HashMap<String, StringId>,
}

impl ItemIr {
    pub fn new(file: u32, span: Span) -> Self {
        Self {
            file,
            span,
            stmts: 0,
            types: Vec::new(),
            arg_slices: Vec::new(),
            arg_elems: Vec::new(),
            preds: Vec::new(),
            defs: Vec::new(),
            sigs: Vec::new(),
            hir: Vec::new(),
            bodies: Vec::new(),
            stmt_rows: Vec::new(),
            locals: Vec::new(),
            scopes: Vec::new(),
            string_rows: Vec::new(),
            string_bytes: Vec::new(),
            type_intern: HashMap::new(),
            arg_intern: HashMap::new(),
            def_intern: HashMap::new(),
            string_intern: HashMap::new(),
        }
    }

    pub fn intern_string(&mut self, value: &str) -> StringId {
        if let Some(&id) = self.string_intern.get(value) {
            return id;
        }
        let off = self.string_bytes.len() as u32;
        self.string_bytes.extend_from_slice(value.as_bytes());
        let id = self.string_rows.len() as StringId;
        self.string_rows.push(StringRow {
            off,
            len: value.len() as u32,
        });
        self.string_intern.insert(value.to_string(), id);
        id
    }

    pub fn intern_type(&mut self, kind: u8, a: TyId, b: TyId, c: u32) -> TyId {
        if let Some(&id) = self.type_intern.get(&(kind, a, b, c)) {
            return id;
        }
        let hash = fnv64(&[kind as u64, a as u64, b as u64, c as u64]);
        let id = self.types.len() as TyId;
        self.types.push(TyRow {
            kind,
            a,
            b,
            c,
            hash,
        });
        self.type_intern.insert((kind, a, b, c), id);
        id
    }

    pub fn intern_args(&mut self, elems: &[TyId]) -> ArgsId {
        if let Some(&id) = self.arg_intern.get(elems) {
            return id;
        }
        let start = self.arg_elems.len() as u32;
        self.arg_elems.extend_from_slice(elems);
        let id = self.arg_slices.len() as ArgsId;
        self.arg_slices.push(ArgSlice {
            start,
            len: elems.len() as u32,
        });
        self.arg_intern.insert(elems.to_vec(), id);
        id
    }

    pub fn push_def(&mut self, path_hash: u64, kind: u8, name: StringId) -> DefId {
        if let Some(&id) = self.def_intern.get(&path_hash) {
            return id;
        }
        let id = self.defs.len() as DefId;
        self.defs.push(DefRow {
            path_hash,
            kind,
            name,
            span_file: self.file,
        });
        self.def_intern.insert(path_hash, id);
        id
    }

    pub fn push_sig(&mut self, def: DefId, ret: TyId, args: ArgsId) -> SigId {
        let id = self.sigs.len() as SigId;
        self.sigs.push(SigRow { def, ret, args });
        id
    }

    pub fn push_hir(&mut self, kind: u8, def: DefId, span: Span) -> HirId {
        let id = self.hir.len() as HirId;
        self.hir.push(HirRow { kind, def, span });
        id
    }

    pub fn push_local(&mut self, ty: TyId, name: StringId, mutable: bool) -> LocalId {
        let id = self.locals.len() as LocalId;
        self.locals.push(LocalRow {
            ty,
            name,
            mutable: mutable as u8,
        });
        id
    }

    pub fn push_stmt(&mut self, kind: u8, lhs: LocalId, span: Span, hash: u64) -> StmtId {
        let id = self.stmt_rows.len() as StmtId;
        self.stmt_rows.push(StmtRow {
            kind,
            lhs,
            span,
            hash,
        });
        id
    }

    pub fn push_body(&mut self, body: BodyRow) -> BodyId {
        let id = self.bodies.len() as BodyId;
        self.bodies.push(body);
        id
    }

    pub fn push_scope(&mut self, parent: u32, flags: u32) -> ScopeId {
        let id = self.scopes.len() as ScopeId;
        self.scopes.push(ScopeRow { parent, flags });
        id
    }

    /// In-memory bytes: arena capacities plus the string buffer. This is the
    /// number the frontend measurement is checked against, with no allocator
    /// profiler.
    pub fn bytes(&self) -> usize {
        self.types.capacity() * std::mem::size_of::<TyRow>()
            + self.arg_slices.capacity() * std::mem::size_of::<ArgSlice>()
            + self.arg_elems.capacity() * std::mem::size_of::<TyId>()
            + self.preds.capacity() * std::mem::size_of::<PredRow>()
            + self.defs.capacity() * std::mem::size_of::<DefRow>()
            + self.sigs.capacity() * std::mem::size_of::<SigRow>()
            + self.hir.capacity() * std::mem::size_of::<HirRow>()
            + self.bodies.capacity() * std::mem::size_of::<BodyRow>()
            + self.stmt_rows.capacity() * std::mem::size_of::<StmtRow>()
            + self.locals.capacity() * std::mem::size_of::<LocalRow>()
            + self.scopes.capacity() * std::mem::size_of::<ScopeRow>()
            + self.string_rows.capacity() * std::mem::size_of::<StringRow>()
            + self.string_bytes.capacity()
    }

    pub fn counts(&self) -> [(&'static str, usize); 12] {
        [
            ("types", self.types.len()),
            ("arg_slices", self.arg_slices.len()),
            ("arg_elems", self.arg_elems.len()),
            ("preds", self.preds.len()),
            ("defs", self.defs.len()),
            ("sigs", self.sigs.len()),
            ("hir", self.hir.len()),
            ("bodies", self.bodies.len()),
            ("stmts", self.stmt_rows.len()),
            ("locals", self.locals.len()),
            ("scopes", self.scopes.len()),
            ("strings", self.string_rows.len()),
        ]
    }
}

/// Row widths, in memory and in the dump. The report quotes both, so a byte
/// count is never a guess about padding.
pub fn row_bytes() -> [(&'static str, usize, usize); 12] {
    [
        ("types", std::mem::size_of::<TyRow>(), 1 + 4 + 4 + 4 + 8),
        ("arg_slices", std::mem::size_of::<ArgSlice>(), 8),
        ("arg_elems", std::mem::size_of::<TyId>(), 4),
        ("preds", std::mem::size_of::<PredRow>(), 1 + 4 + 4 + 4),
        ("defs", std::mem::size_of::<DefRow>(), 8 + 1 + 4 + 4),
        ("sigs", std::mem::size_of::<SigRow>(), 4 + 4 + 4),
        ("hir", std::mem::size_of::<HirRow>(), 1 + 4 + 12),
        ("bodies", std::mem::size_of::<BodyRow>(), 24),
        ("stmts", std::mem::size_of::<StmtRow>(), 1 + 4 + 12 + 8),
        ("locals", std::mem::size_of::<LocalRow>(), 4 + 4 + 1),
        ("scopes", std::mem::size_of::<ScopeRow>(), 8),
        ("strings", std::mem::size_of::<StringRow>(), 8),
    ]
}

/// Lower one parsed item into the flat IR.
///
/// A statement costs one local, one statement row and two HIR nodes; the type
/// table stays tiny because types are interned by structural key, which is the
/// BUST-11 result reproduced in miniature.
pub fn lower_item(item: &ParsedItem, file: u32) -> ItemIr {
    let mut ir = ItemIr::new(file, item.span);
    let u64_ty = ir.intern_type(TY_PRIM, 0, 0, 0);
    let name = ir.intern_string(&format!("probe_{}", item.no));
    let path_hash = fnv64(&[item.no as u64, 0x6465_665f]);
    let def = ir.push_def(path_hash, DEF_FN, name);
    let args = ir.intern_args(&[u64_ty, u64_ty]);
    ir.push_sig(def, u64_ty, args);
    ir.push_scope(u32::MAX, 0);
    ir.push_scope(0, 1);

    for stmt in &item.stmts {
        let lhs = ir.intern_string(&stmt.lhs);
        let local = ir.push_local(u64_ty, lhs, false);
        let hash = fnv64(&[
            stmt.callee as u64,
            stmt.imm as u64,
            stmt.lhs.len() as u64,
            stmt.span.lo as u64,
        ]);
        ir.push_stmt(STMT_ASSIGN, local, stmt.span, hash);
        ir.push_hir(HIR_STMT, def, stmt.span);
        ir.push_hir(HIR_EXPR, def, stmt.span);
        if stmt.callee == CALLEE_CALL {
            ir.push_hir(HIR_CALL, def, stmt.span);
        }
    }

    let stmts = ir.stmt_rows.len() as u32;
    let locals = ir.locals.len() as u32;
    let scopes = ir.scopes.len() as u32;
    ir.push_body(BodyRow {
        stmt_start: 0,
        stmt_len: stmts,
        local_start: 0,
        local_len: locals,
        scope_start: 0,
        scope_len: scopes,
    });
    ir.stmts = stmts as usize;
    ir
}

/// The callee the parser recognised on a statement; kept here so lowering and
/// parsing agree on one numbering.
pub const CALLEE_CALL: u8 = 0;
pub const CALLEE_ADD: u8 = 1;
pub const CALLEE_MUL: u8 = 2;
pub const CALLEE_XOR: u8 = 3;
pub const CALLEE_SHIFT: u8 = 4;

pub fn fnv64(words: &[u64]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for &word in words {
        for byte in word.to_le_bytes() {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x100_0000_01b3);
        }
    }
    hash
}
