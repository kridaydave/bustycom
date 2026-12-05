//! The observer that turns the store's own lowering into per-item bundle blocks.
//!
//! It is a [`flat_store::Rows`], so the rows it writes are the rows the ingest
//! pushed and not a second front end's idea of them. The per-file state it keeps
//! is one file's items and nothing else: when `file_end` fires the file's blocks
//! are encoded, handed to the writer, and the buffers are cleared for the next
//! file. That buffer is what the streaming removal removes — `Mode::Batch` keeps
//! every block instead, and both modes write the same bytes.
//!
//! What a block carries, and what it does not: one definition row, that item's
//! HIR nodes, its body's statement, local and scope rows, the strings those rows
//! name, and the types those locals carry, all with item-local ids. The global
//! index — signatures, predicates, impl headers and the cross-item type interner
//! — stays in the store, which is why a block decodes with no other block read.

use std::collections::HashMap;
use std::io;

use bundle::ir::{
    fnv64, BodyRow, HirRow, ItemIr, LocalRow, ScopeRow, Span as IrSpan, StmtRow, StringRow, TyRow,
};
use flat_store::Rows;
use flat_store::{
    def_kind, BodyData, DefId, FileId, HirKind, LocalDecl, SourceScope, Span, Store, Stmt, TyId,
    TyKind,
};

use crate::bundle_write::{BundleSummary, BundleWriter, Mode};

/// Everything the observer wrote, so a run can be compared to the store it came
/// from without decoding the bundle first.
#[derive(Clone, Debug, Default)]
pub struct Totals {
    pub items: u64,
    pub defs: u64,
    pub hir: u64,
    pub bodies: u64,
    pub stmts: u64,
    pub locals: u64,
    pub scopes: u64,
    pub type_rows: u64,
    pub arg_slices: u64,
    pub arg_elems: u64,
    pub string_rows: u64,
    pub string_bytes: u64,
}

/// One body the file reported, held until the file closes.
struct PendingBody {
    owner: u32,
    stmts: Vec<Stmt>,
    locals: Vec<LocalDecl>,
    scopes: Vec<SourceScope>,
}

/// One item the file reported, held until the file closes.
struct PendingItem {
    def: u32,
    name: String,
    kind: u8,
    lo: u32,
    width: u32,
    nodes: Vec<(HirKind, Span)>,
}

pub struct BundleRows {
    writer: BundleWriter,
    file: u32,
    file_bytes: u32,
    items: Vec<PendingItem>,
    bodies: Vec<PendingBody>,
    index_of: HashMap<u32, usize>,
    current: usize,
    /// The `Item` node the counter emits immediately before the `item` event
    /// that announces it. The store pushes that node under the *previous*
    /// definition, so the bundle holds it here until the event it introduces
    /// arrives: the block it lands in is the item's own.
    pending_item_node: Option<(HirKind, Span)>,
    pub totals: Totals,
    /// Nodes that arrived when no item was open: a lowering order this observer
    /// does not model, reported rather than silently dropped.
    pub orphan_nodes: u64,
    /// Bodies whose owner is not an item in this file.
    pub orphan_bodies: u64,
    /// Type rows whose identity is a definition outside the item, which this
    /// format does not carry. Zero at every rung measured here; reported.
    pub foreign_def_types: u64,
    /// Path hashes the store folded across two items in one file.
    pub folded_defs: u64,
}

impl BundleRows {
    pub fn create(out_path: &std::path::Path, mode: Mode) -> io::Result<Self> {
        Ok(Self {
            writer: BundleWriter::create(out_path, mode)?,
            file: 0,
            file_bytes: 0,
            items: Vec::new(),
            bodies: Vec::new(),
            index_of: HashMap::new(),
            current: 0,
            pending_item_node: None,
            totals: Totals::default(),
            orphan_nodes: 0,
            orphan_bodies: 0,
            foreign_def_types: 0,
            folded_defs: 0,
        })
    }

    pub fn finish(self) -> io::Result<BundleSummary> {
        self.writer.finish()
    }

    fn clamp(&self, lo: u32, width: u32) -> u32 {
        width.min(self.file_bytes.saturating_sub(lo))
    }
}

impl Rows for BundleRows {
    fn file_start(&mut self, file: FileId, name: &str, size: u32) {
        self.file = file.raw();
        self.file_bytes = size;
        self.items.clear();
        self.bodies.clear();
        self.index_of.clear();
        self.current = 0;
        self.pending_item_node = None;
        self.writer.push_file(name, size);
    }

    fn item(&mut self, item: &flat_store::Item, def: DefId) {
        let raw = def.raw();
        if self.index_of.contains_key(&raw) {
            self.folded_defs += 1;
        }
        self.current = self.items.len();
        self.index_of.insert(raw, self.current);
        self.items.push(PendingItem {
            def: raw,
            name: item.name.clone(),
            kind: def_kind(item.kind) as u8,
            lo: item.lo,
            width: self.clamp(item.lo, item.width),
            nodes: Vec::new(),
        });
        if let Some(node) = self.pending_item_node.take() {
            self.items[self.current].nodes.push(node);
        }
    }

    fn body(
        &mut self,
        owner: DefId,
        body: &BodyData,
        stmts: &[Stmt],
        locals: &[LocalDecl],
        scopes: &[SourceScope],
    ) {
        if !self.index_of.contains_key(&owner.raw()) {
            self.orphan_bodies += 1;
            return;
        }
        let _ = body;
        self.bodies.push(PendingBody {
            owner: owner.raw(),
            stmts: stmts.to_vec(),
            locals: locals.to_vec(),
            scopes: scopes.to_vec(),
        });
    }

    fn node(&mut self, kind: HirKind, span: Span, _def: DefId) {
        if kind == HirKind::Item {
            // Held until the `item` event it introduces names the owner. The
            // store's own row for this node carries the previous definition,
            // which is a grouping this bundle does not copy.
            if self.pending_item_node.replace((kind, span)).is_some() {
                self.orphan_nodes += 1;
            }
            return;
        }
        if self.items.is_empty() {
            self.orphan_nodes += 1;
            return;
        }
        self.items[self.current].nodes.push((kind, span));
    }

    fn file_end(&mut self, store: &Store) {
        if self.pending_item_node.take().is_some() {
            self.orphan_nodes += 1;
        }
        let mut blocks: Vec<(Vec<u8>, u32, u64, IrSpan, u16)> = Vec::with_capacity(self.items.len());
        for index in 0..self.items.len() {
            blocks.push(self.encode_item(store, index));
        }
        for (block, stmts, hash, span, kind) in blocks {
            if let Err(err) = self.writer.push_block(&block, stmts, hash, span, kind) {
                eprintln!("bundle write failed: {err}");
                std::process::exit(2);
            }
        }
    }
}

impl BundleRows {
    /// Encode one item of the current file, resolving ids against the store.
    fn encode_item(&mut self, store: &Store, index: usize) -> (Vec<u8>, u32, u64, IrSpan, u16) {
        let (def, name, kind, lo, width, nodes) = {
            let item = &self.items[index];
            (
                item.def,
                item.name.clone(),
                item.kind,
                item.lo,
                item.width,
                item.nodes.clone(),
            )
        };
        let data = store.def(DefId::from_raw(def));
        let path_hash = fnv64(&[
            (data.path_hash.0 >> 64) as u64,
            data.path_hash.0 as u64,
        ]);

        let mut ir = ItemIr::new(self.file, IrSpan::new(self.file, lo, width));
        let name_id = ir.intern_string(&name);
        let local_def = ir.push_def(path_hash, kind, name_id);

        for (hir_kind, span) in &nodes {
            ir.push_hir(*hir_kind as u8, local_def, IrSpan::new(span.file as u32, span.lo, span.width as u32));
        }

        let mut types = TypeTable::default();
        for body in self.bodies.iter().filter(|body| body.owner == def) {
            let stmt_start = ir.stmt_rows.len() as u32;
            for stmt in &body.stmts {
                let span = IrSpan::new(
                    stmt.span.file as u32,
                    stmt.span.lo,
                    stmt.span.width as u32,
                );
                ir.push_stmt(stmt.kind as u8, u32::MAX, span, fnv64(&[
                    stmt.kind as u64,
                    span.lo as u64,
                    span.width as u64,
                ]));
            }
            let local_start = ir.locals.len() as u32;
            for decl in &body.locals {
                let ty = types.local(&mut ir, store, decl.ty, &mut self.foreign_def_types);
                let name = ir.intern_string(store.string(decl.name));
                ir.push_local(ty, name, decl.mutable);
            }
            let scope_start = ir.scopes.len() as u32;
            for scope in &body.scopes {
                ir.push_scope(scope.parent, u32::from(scope.is_terminator));
            }
            ir.push_body(BodyRow {
                stmt_start,
                stmt_len: body.stmts.len() as u32,
                local_start,
                local_len: body.locals.len() as u32,
                scope_start,
                scope_len: body.scopes.len() as u32,
            });
        }

        let block = bundle::format::encode_block(&ir);
        let hash = item_hash(&ir);
        let stmts = ir.stmt_rows.len() as u32;
        self.totals.items += 1;
        self.totals.defs += ir.defs.len() as u64;
        self.totals.hir += ir.hir.len() as u64;
        self.totals.bodies += ir.bodies.len() as u64;
        self.totals.stmts += ir.stmt_rows.len() as u64;
        self.totals.locals += ir.locals.len() as u64;
        self.totals.scopes += ir.scopes.len() as u64;
        self.totals.type_rows += ir.types.len() as u64;
        self.totals.arg_slices += ir.arg_slices.len() as u64;
        self.totals.arg_elems += ir.arg_elems.len() as u64;
        self.totals.string_rows += ir.string_rows.len() as u64;
        self.totals.string_bytes += ir.string_bytes.len() as u64;
        (
            block,
            stmts,
            hash,
            IrSpan::new(self.file, lo, width),
            u16::from(kind),
        )
    }
}

/// Per-item type interning: a store `TyId` maps to this item's row, and a type
/// whose identity is a definition outside the item is counted rather than
/// written as a cross-item edge this format has no room for.
#[derive(Default)]
struct TypeTable {
    map: HashMap<u32, u32>,
}

const TY_PRIM: u8 = 0;
const TY_REF: u8 = 1;
const TY_SLICE: u8 = 2;
const TY_TUPLE: u8 = 3;
const TY_ADT: u8 = 4;
const TY_FN_DEF: u8 = 5;
const TY_PARAM: u8 = 6;
const TY_PROJECTION: u8 = 7;

impl TypeTable {
    fn local(
        &mut self,
        ir: &mut ItemIr,
        store: &Store,
        id: TyId,
        foreign: &mut u64,
    ) -> u32 {
        if let Some(&local) = self.map.get(&id.raw()) {
            return local;
        }
        let data = store.ty(id);
        let (kind, a, b, c) = match data.kind {
            TyKind::Prim(prim) => (TY_PRIM, 0, 0, prim as u32),
            TyKind::Ref { pointee, mutable } => {
                let inner = self.local(ir, store, pointee, foreign);
                (TY_REF, inner, u32::from(mutable), 0)
            }
            TyKind::Slice(elem) => {
                let inner = self.local(ir, store, elem, foreign);
                (TY_SLICE, inner, 0, 0)
            }
            TyKind::Tuple(args) => {
                let start = ir.arg_elems.len() as u32;
                let elems: Vec<TyId> = store.args(args).to_vec();
                for elem in elems {
                    let local = self.local(ir, store, elem, foreign);
                    ir.arg_elems.push(local);
                }
                let slice = ir.arg_slices.len() as u32;
                ir.arg_slices.push(bundle::ir::ArgSlice {
                    start,
                    len: store.args(args).len() as u32,
                });
                (TY_TUPLE, slice, 0, 0)
            }
            TyKind::Adt { .. } | TyKind::FnDef { .. } | TyKind::Param { .. } | TyKind::Projection { .. } => {
                *foreign += 1;
                let code = match data.kind {
                    TyKind::Adt { .. } => TY_ADT,
                    TyKind::FnDef { .. } => TY_FN_DEF,
                    TyKind::Param { .. } => TY_PARAM,
                    _ => TY_PROJECTION,
                };
                (code, 0, 0, 0)
            }
        };
        let local = ir.types.len() as u32;
        ir.types.push(TyRow {
            kind,
            a,
            b,
            c,
            hash: data.hash,
        });
        self.map.insert(id.raw(), local);
        local
    }
}

/// The fold `experiments/flat-bundle` puts in every index entry: a stable hash
/// of one item's rows, so a block and its entry can be shown to agree.
pub fn item_hash(ir: &ItemIr) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut fold = |value: u64| {
        hash ^= value;
        hash = hash.wrapping_mul(0x100_0000_01b3);
    };
    fold(ir.types.len() as u64);
    for row in &ir.types {
        fold(row.hash);
    }
    fold(ir.stmt_rows.len() as u64);
    for row in &ir.stmt_rows {
        fold(row.hash);
    }
    fold(ir.hir.len() as u64);
    for row in &ir.hir {
        fold(row.span.lo as u64);
        fold(row.span.width as u64);
        fold(row.kind as u64);
    }
    fold(ir.locals.len() as u64);
    fold(ir.string_rows.len() as u64);
    fold(ir.string_bytes.len() as u64);
    hash
}

/// The same fold over a decoded block, so the reader can check an index entry
/// against the bytes it points at.
pub fn block_hash(block: &bundle::format::ItemBlock) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut fold = |value: u64| {
        hash ^= value;
        hash = hash.wrapping_mul(0x100_0000_01b3);
    };
    fold(block.types.len() as u64);
    for row in &block.types {
        fold(row.hash);
    }
    fold(block.stmt_rows.len() as u64);
    for row in &block.stmt_rows {
        fold(row.hash);
    }
    fold(block.hir.len() as u64);
    for row in &block.hir {
        fold(row.span.lo as u64);
        fold(row.span.width as u64);
        fold(row.kind as u64);
    }
    fold(block.locals.len() as u64);
    fold(block.string_rows.len() as u64);
    fold(block.string_bytes.len() as u64);
    hash
}

#[allow(dead_code)]
fn unused(_: LocalRow, _: ScopeRow, _: StmtRow, _: HirRow, _: StringRow) {}
