//! The build-all shape: every item's rows appended into one global arena set.
//!
//! This is what rustc's middle end looks like from the codegen side — the whole
//! HIR/MIR image resident, ids global, strings interned once — and it is the `X`
//! every worker pool is measured against.

use std::collections::HashMap;

use bundle::ir::{
    ArgSlice, BodyRow, DefRow, HirRow, ItemIr, LocalRow, PredRow, ScopeRow, SigRow, StmtRow,
    StringRow, TyId, TyRow, TY_PRIM,
};

use crate::backend::Irs;

/// The row bases one append shifts its ids by.
#[derive(Clone, Copy, Default)]
struct Bases {
    types: u32,
    arg_slices: u32,
    arg_elems: u32,
    defs: u32,
    stmts: u32,
    locals: u32,
    scopes: u32,
}

#[derive(Default)]
pub struct Store {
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
    string_intern: HashMap<String, u32>,
}

impl Store {
    pub fn new() -> Self {
        Self::default()
    }

    /// Append one item's rows, shifting its item-local ids into the global space.
    ///
    /// Strings are the exception: they are interned once for the whole store, so
    /// a name repeated in two items keeps one row — which is what rustc's symbol
    /// interner does and what keeps the build-all arm's string arena from being
    /// a per-item duplicate.
    pub fn append(&mut self, ir: &ItemIr) {
        let base = Bases {
            types: self.types.len() as u32,
            arg_slices: self.arg_slices.len() as u32,
            arg_elems: self.arg_elems.len() as u32,
            defs: self.defs.len() as u32,
            stmts: self.stmt_rows.len() as u32,
            locals: self.locals.len() as u32,
            scopes: self.scopes.len() as u32,
        };

        let mut str_map = Vec::with_capacity(ir.string_rows.len());
        for row in &ir.string_rows {
            let start = row.off as usize;
            let text =
                std::str::from_utf8(&ir.string_bytes[start..start + row.len as usize]).unwrap_or("");
            let id = match self.string_intern.get(text) {
                Some(&id) => id,
                None => {
                    let off = self.string_bytes.len() as u32;
                    self.string_bytes.extend_from_slice(text.as_bytes());
                    let id = self.string_rows.len() as u32;
                    self.string_rows.push(StringRow {
                        off,
                        len: text.len() as u32,
                    });
                    self.string_intern.insert(text.to_string(), id);
                    id
                }
            };
            str_map.push(id);
        }
        let map_str = |id: u32| -> u32 { str_map.get(id as usize).copied().unwrap_or(0) };

        for row in &ir.types {
            let shift = |id: u32| id.wrapping_add(base.types);
            self.types.push(if row.kind == TY_PRIM {
                *row
            } else {
                TyRow {
                    kind: row.kind,
                    a: shift(row.a),
                    b: if row.b == 0 { 0 } else { shift(row.b) },
                    c: row.c,
                    hash: row.hash,
                }
            });
        }
        for &elem in &ir.arg_elems {
            self.arg_elems.push(elem.wrapping_add(base.types));
        }
        for row in &ir.arg_slices {
            self.arg_slices.push(ArgSlice {
                start: row.start.wrapping_add(base.arg_elems),
                len: row.len,
            });
        }
        for row in &ir.preds {
            self.preds.push(PredRow {
                kind: row.kind,
                a: row.a.wrapping_add(base.types),
                b: if row.b == 0 { 0 } else { row.b.wrapping_add(base.types) },
                c: row.c,
            });
        }
        for row in &ir.defs {
            self.defs.push(DefRow {
                path_hash: row.path_hash,
                kind: row.kind,
                name: map_str(row.name),
                span_file: row.span_file,
            });
        }
        for row in &ir.sigs {
            self.sigs.push(SigRow {
                def: row.def.wrapping_add(base.defs),
                ret: row.ret.wrapping_add(base.types),
                args: row.args.wrapping_add(base.arg_slices),
            });
        }
        for row in &ir.hir {
            self.hir.push(HirRow {
                kind: row.kind,
                def: row.def.wrapping_add(base.defs),
                span: row.span,
            });
        }
        for row in &ir.bodies {
            self.bodies.push(BodyRow {
                stmt_start: row.stmt_start.wrapping_add(base.stmts),
                stmt_len: row.stmt_len,
                local_start: row.local_start.wrapping_add(base.locals),
                local_len: row.local_len,
                scope_start: row.scope_start.wrapping_add(base.scopes),
                scope_len: row.scope_len,
            });
        }
        for row in &ir.stmt_rows {
            self.stmt_rows.push(StmtRow {
                kind: row.kind,
                lhs: row.lhs.wrapping_add(base.locals),
                span: row.span,
                hash: row.hash,
            });
        }
        for row in &ir.locals {
            self.locals.push(LocalRow {
                ty: row.ty.wrapping_add(base.types),
                name: map_str(row.name),
                mutable: row.mutable,
            });
        }
        for row in &ir.scopes {
            let parent = if row.parent == u32::MAX {
                u32::MAX
            } else {
                row.parent.wrapping_add(base.scopes)
            };
            self.scopes.push(ScopeRow {
                parent,
                flags: row.flags,
            });
        }
    }

    /// Resident bytes of the arenas plus the string buffer.
    pub fn arena_bytes(&self) -> usize {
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

    /// The string interner's own table, as an estimate: key slot plus value slot
    /// per live entry, without hashbrown's control bytes or allocator headers.
    pub fn interner_bytes(&self) -> usize {
        self.string_intern.capacity() * (std::mem::size_of::<String>() + std::mem::size_of::<u32>())
    }

    pub fn resident_bytes(&self) -> usize {
        self.arena_bytes() + self.interner_bytes()
    }
}

impl Irs for Store {
    fn types(&self) -> &[TyRow] {
        &self.types
    }

    fn stmt_rows(&self) -> &[StmtRow] {
        &self.stmt_rows
    }

    fn locals(&self) -> &[LocalRow] {
        &self.locals
    }

    fn bodies(&self) -> &[BodyRow] {
        &self.bodies
    }
}

/// A borrowed, decoded item block, seen through the same accessors a global
/// store offers. The newtype exists because `ItemBlock` belongs to the format
/// crate and the accessor trait belongs to this one.
pub struct ItemView<'a>(pub &'a bundle::format::ItemBlock);

impl Irs for ItemView<'_> {
    fn types(&self) -> &[TyRow] {
        &self.0.types
    }

    fn stmt_rows(&self) -> &[StmtRow] {
        &self.0.stmt_rows
    }

    fn locals(&self) -> &[LocalRow] {
        &self.0.locals
    }

    fn bodies(&self) -> &[BodyRow] {
        &self.0.bodies
    }
}
