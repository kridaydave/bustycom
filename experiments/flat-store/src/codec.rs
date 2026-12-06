//! A byte image of a whole [`Store`], and the decode that rebuilds it.
//!
//! The wire format exists so the round-trip test has a real encoder and a real
//! decoder to lose something in, rather than a getter that prints the arena it
//! just read. Rows are written in id order and ids *are* the row indices, so a
//! decode into fresh arenas reproduces every id exactly; the index tables are
//! then rebuilt from the rows they index.
//!
//! One table cannot be rebuilt from its rows: a [`Signature`] does not carry
//! its owner, so the signature index is written down as its own section. That is
//! the only place the store's rows are not self-describing, and the codec says
//! so here rather than inventing an owner.
//!
//! Every field is fixed width little-endian, so the image is deterministic: the
//! same store always encodes to the same bytes.

use crate::defs::{DefData, DefKind, DefPathHash, ImplData, Signature, Visibility};
use crate::id::{ArenaId, ArgsId, DefId, PredId, SigId, StringId, TyId};
use crate::mir::{BodyData, StmtKind};
use crate::span::{SourceFile, Span};
use crate::store::Store;
use crate::types::{ArgSlice, PredData, PredKind, PrimTy, TyData, TyKind};

/// Version 1 of the format: `FLATS001`.
const MAGIC: &[u8; 8] = b"FLATS001";

/// A store as bytes.
pub fn encode(store: &Store) -> Vec<u8> {
    let counts = store.counts();
    let mut out = Vec::with_capacity(store.bytes().len_bytes() + 4096);
    out.extend_from_slice(MAGIC);

    // strings
    put_u32(&mut out, counts.strings as u32);
    for (_, value) in store.strings_iter() {
        put_u32(&mut out, value.len() as u32);
        out.extend_from_slice(value.as_bytes());
    }

    // files
    put_u32(&mut out, counts.files as u32);
    for (_, file) in store.files_iter() {
        put_u32(&mut out, file.name.raw());
        put_u32(&mut out, file.size);
    }

    // types
    put_u32(&mut out, counts.types as u32);
    for (_, row) in store.types_iter() {
        put_ty_kind(&mut out, &row.kind);
        put_u64(&mut out, row.hash);
    }

    // argument slices and their flat element run
    put_u32(&mut out, counts.args as u32);
    for (_, slice) in store.args_iter() {
        put_u32(&mut out, slice.start);
        put_u32(&mut out, slice.len);
    }
    put_u32(&mut out, counts.arg_elems as u32);
    for (_, elem) in store.arg_elems_iter() {
        put_u32(&mut out, elem.raw());
    }

    // predicates
    put_u32(&mut out, counts.preds as u32);
    for (_, row) in store.preds_iter() {
        put_pred_kind(&mut out, &row.kind);
        put_u64(&mut out, row.hash);
    }

    // the predicate ids the index holds, since duplicate rows share a key
    let pred_index = store.pred_index_ids();
    put_u32(&mut out, pred_index.len() as u32);
    for id in &pred_index {
        put_u32(&mut out, id.raw());
    }

    // definitions
    put_u32(&mut out, counts.defs as u32);
    for (_, row) in store.defs_iter() {
        put_u128(&mut out, row.path_hash.0);
        put_u32(&mut out, row.name.raw());
        put_u32(&mut out, row.module);
        put_u8(&mut out, def_kind_byte(row.kind));
        put_u8(&mut out, vis_byte(row.vis));
    }

    // signatures, plus the owner index a signature row does not hold
    put_u32(&mut out, counts.sigs as u32);
    for (_, row) in store.sigs_iter() {
        put_u32(&mut out, row.inputs.raw());
        put_u32(&mut out, row.output.raw());
        put_u32(&mut out, row.generics.raw());
        put_u32(&mut out, row.flags);
    }
    let owners = store.sig_owners();
    put_u32(&mut out, owners.len() as u32);
    for (def, sig) in owners {
        put_u32(&mut out, def.raw());
        put_u32(&mut out, sig.raw());
    }

    // impl headers
    put_u32(&mut out, counts.impls as u32);
    for (_, row) in store.impls_iter() {
        put_u32(&mut out, row.trait_def.raw());
        put_u32(&mut out, row.self_ty.raw());
        put_u32(&mut out, row.args.raw());
        put_u32(&mut out, row.def.raw());
        put_u32(&mut out, row.module);
        put_u8(&mut out, u8::from(row.polarity));
        put_u64(&mut out, row.hash);
    }

    // HIR nodes
    put_u32(&mut out, counts.hir as u32);
    for (_, row) in store.hir_nodes() {
        put_u8(&mut out, hir_kind_byte(row.kind()));
        put_span(&mut out, row.span);
        put_u32(&mut out, row.def().raw());
    }

    // bodies and their flat tables
    put_u32(&mut out, counts.bodies as u32);
    for (_, body) in store.body_headers() {
        put_u32(&mut out, body.owner.raw());
        put_span(&mut out, body.span);
        put_u32(&mut out, body.stmt_start);
        put_u32(&mut out, body.stmt_len);
        put_u32(&mut out, body.local_start);
        put_u32(&mut out, body.local_len);
        put_u32(&mut out, body.scope_start);
        put_u32(&mut out, body.scope_len);
    }
    put_u32(&mut out, counts.stmts as u32);
    for (_, stmt) in store.stmts_iter() {
        put_u8(&mut out, stmt_kind_byte(stmt.kind));
        put_span(&mut out, stmt.span);
    }
    put_u32(&mut out, counts.locals as u32);
    for (_, local) in store.locals_iter() {
        put_u32(&mut out, local.ty.raw());
        put_u32(&mut out, local.name.raw());
        put_u8(&mut out, u8::from(local.mutable));
    }
    put_u32(&mut out, counts.scopes as u32);
    for (_, scope) in store.scopes_iter() {
        put_u32(&mut out, scope.parent);
        put_u8(&mut out, u8::from(scope.is_terminator));
    }

    out
}

/// Rebuild a store from [`encode`]'s bytes.
pub fn decode(bytes: &[u8]) -> Result<Store, String> {
    let mut read = Read { bytes, at: 0 };
    if read.take(8)? != MAGIC {
        return Err("not a flat-store image: bad magic".to_string());
    }
    let mut store = Store::new();

    let strings = read.u32()? as usize;
    let mut texts: Vec<String> = Vec::with_capacity(strings);
    for _ in 0..strings {
        let len = read.u32()? as usize;
        let raw = read.take(len)?;
        texts.push(String::from_utf8(raw.to_vec()).map_err(|err| err.to_string())?);
    }

    let files = read.u32()? as usize;
    for _ in 0..files {
        let name = StringId::from_raw(read.u32()?);
        let size = read.u32()?;
        store.push_row_file(SourceFile { name, size });
    }

    let types = read.u32()? as usize;
    for _ in 0..types {
        let kind = read_ty_kind(&mut read)?;
        let hash = read.u64()?;
        store.push_row_ty(TyData { kind, hash });
    }

    let args = read.u32()? as usize;
    for _ in 0..args {
        let start = read.u32()?;
        let len = read.u32()?;
        store.push_row_args(ArgSlice { start, len });
    }
    let arg_elems = read.u32()? as usize;
    for _ in 0..arg_elems {
        store.push_row_arg_elem(TyId::from_raw(read.u32()?));
    }

    let preds = read.u32()? as usize;
    for _ in 0..preds {
        let kind = read_pred_kind(&mut read)?;
        let hash = read.u64()?;
        store.push_row_pred(PredData { kind, hash });
    }

    let pred_index_len = read.u32()? as usize;
    let mut pred_index = Vec::with_capacity(pred_index_len);
    for _ in 0..pred_index_len {
        pred_index.push(PredId::from_raw(read.u32()?));
    }

    let defs = read.u32()? as usize;
    for _ in 0..defs {
        let path_hash = DefPathHash(read.u128()?);
        let name = StringId::from_raw(read.u32()?);
        let module = read.u32()?;
        let kind = read.def_kind()?;
        let vis = read.vis()?;
        store.push_row_def(DefData {
            path_hash,
            name,
            module,
            kind,
            vis,
        });
    }

    let sigs = read.u32()? as usize;
    for _ in 0..sigs {
        let inputs = ArgsId::from_raw(read.u32()?);
        let output = TyId::from_raw(read.u32()?);
        let generics = ArgsId::from_raw(read.u32()?);
        let flags = read.u32()?;
        store.push_row_sig(Signature {
            inputs,
            output,
            generics,
            flags,
        });
    }
    let owner_pairs = read.u32()? as usize;
    let mut owners: Vec<(DefId, SigId)> = Vec::with_capacity(owner_pairs);
    for _ in 0..owner_pairs {
        let def = DefId::from_raw(read.u32()?);
        let sig = SigId::from_raw(read.u32()?);
        owners.push((def, sig));
    }

    let impls = read.u32()? as usize;
    for _ in 0..impls {
        let trait_def = DefId::from_raw(read.u32()?);
        let self_ty = TyId::from_raw(read.u32()?);
        let args = ArgsId::from_raw(read.u32()?);
        let def = DefId::from_raw(read.u32()?);
        let module = read.u32()?;
        let polarity = read.u8()? != 0;
        let hash = read.u64()?;
        store.push_row_impl(ImplData {
            trait_def,
            self_ty,
            args,
            def,
            module,
            polarity,
            hash,
        });
    }

    let hir = read.u32()? as usize;
    for _ in 0..hir {
        let kind = read.hir_kind()?;
        let span = read.span()?;
        let def = DefId::from_raw(read.u32()?);
        store.push_hir(kind, span, def);
    }

    let bodies = read.u32()? as usize;
    for _ in 0..bodies {
        let body = BodyData {
            owner: DefId::from_raw(read.u32()?),
            span: read.span()?,
            stmt_start: read.u32()?,
            stmt_len: read.u32()?,
            local_start: read.u32()?,
            local_len: read.u32()?,
            scope_start: read.u32()?,
            scope_len: read.u32()?,
        };
        store.push_body(body);
    }
    let stmts = read.u32()? as usize;
    for _ in 0..stmts {
        let kind = read.stmt_kind()?;
        let span = read.span()?;
        store.push_stmt(kind, span);
    }
    let locals = read.u32()? as usize;
    for _ in 0..locals {
        let ty = TyId::from_raw(read.u32()?);
        let name = StringId::from_raw(read.u32()?);
        let mutable = read.u8()? != 0;
        store.push_local(ty, name, mutable);
    }
    let scopes = read.u32()? as usize;
    for _ in 0..scopes {
        let parent = read.u32()?;
        let is_terminator = read.u8()? != 0;
        store.push_scope(parent, is_terminator);
    }

    if read.at != bytes.len() {
        return Err(format!(
            "{} trailing bytes after the last arena",
            bytes.len() - read.at
        ));
    }

    // The string ids are row indices, so the interner has to hold them in the
    // order the image wrote them; interning in that order reproduces each id.
    for text in &texts {
        let id = store.intern_string(text);
        debug_assert_eq!(id.index(), store.counts().strings - 1);
    }
    let _ = files;
    store.rebuild_indexes(&pred_index, &owners);
    Ok(store)
}

// --- primitives -------------------------------------------------------------

fn put_u8(out: &mut Vec<u8>, value: u8) {
    out.push(value);
}

fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_u128(out: &mut Vec<u8>, value: u128) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_span(out: &mut Vec<u8>, span: Span) {
    put_u32(out, span.lo);
    out.extend_from_slice(&span.file.to_le_bytes());
    out.extend_from_slice(&span.width.to_le_bytes());
}

fn put_ty_kind(out: &mut Vec<u8>, kind: &TyKind) {
    match kind {
        TyKind::Prim(prim) => {
            put_u8(out, 0);
            put_u8(out, prim_byte(*prim));
        }
        TyKind::Ref { pointee, mutable } => {
            put_u8(out, 1);
            put_u32(out, pointee.raw());
            put_u8(out, u8::from(*mutable));
        }
        TyKind::Adt { def, args } => {
            put_u8(out, 2);
            put_u32(out, def.raw());
            put_u32(out, args.raw());
        }
        TyKind::FnDef { def, args } => {
            put_u8(out, 3);
            put_u32(out, def.raw());
            put_u32(out, args.raw());
        }
        TyKind::Tuple(args) => {
            put_u8(out, 4);
            put_u32(out, args.raw());
        }
        TyKind::Slice(inner) => {
            put_u8(out, 5);
            put_u32(out, inner.raw());
        }
        TyKind::Param { index, def } => {
            put_u8(out, 6);
            put_u32(out, *index);
            put_u32(out, def.raw());
        }
        TyKind::Projection { def, args } => {
            put_u8(out, 7);
            put_u32(out, def.raw());
            put_u32(out, args.raw());
        }
    }
}

fn put_pred_kind(out: &mut Vec<u8>, kind: &PredKind) {
    match kind {
        PredKind::Trait {
            trait_def,
            self_ty,
            args,
        } => {
            put_u8(out, 0);
            put_u32(out, trait_def.raw());
            put_u32(out, self_ty.raw());
            put_u32(out, args.raw());
        }
        PredKind::Outlives { a, b } => {
            put_u8(out, 1);
            put_u32(out, a.raw());
            put_u32(out, b.raw());
        }
        PredKind::WellFormed(ty) => {
            put_u8(out, 2);
            put_u32(out, ty.raw());
        }
    }
}

fn prim_byte(prim: PrimTy) -> u8 {
    match prim {
        PrimTy::Bool => 0,
        PrimTy::Char => 1,
        PrimTy::Str => 2,
        PrimTy::I8 => 3,
        PrimTy::I16 => 4,
        PrimTy::I32 => 5,
        PrimTy::I64 => 6,
        PrimTy::I128 => 7,
        PrimTy::Isize => 8,
        PrimTy::U8 => 9,
        PrimTy::U16 => 10,
        PrimTy::U32 => 11,
        PrimTy::U64 => 12,
        PrimTy::U128 => 13,
        PrimTy::Usize => 14,
        PrimTy::F32 => 15,
        PrimTy::F64 => 16,
    }
}

fn prim_from_byte(byte: u8) -> Result<PrimTy, String> {
    Ok(match byte {
        0 => PrimTy::Bool,
        1 => PrimTy::Char,
        2 => PrimTy::Str,
        3 => PrimTy::I8,
        4 => PrimTy::I16,
        5 => PrimTy::I32,
        6 => PrimTy::I64,
        7 => PrimTy::I128,
        8 => PrimTy::Isize,
        9 => PrimTy::U8,
        10 => PrimTy::U16,
        11 => PrimTy::U32,
        12 => PrimTy::U64,
        13 => PrimTy::U128,
        14 => PrimTy::Usize,
        15 => PrimTy::F32,
        16 => PrimTy::F64,
        other => return Err(format!("unknown primitive type code {other}")),
    })
}

fn def_kind_byte(kind: DefKind) -> u8 {
    match kind {
        DefKind::Fn => 0,
        DefKind::Struct => 1,
        DefKind::Enum => 2,
        DefKind::Union => 3,
        DefKind::Trait => 4,
        DefKind::Impl => 5,
        DefKind::Mod => 6,
        DefKind::Const => 7,
        DefKind::Static => 8,
        DefKind::TypeAlias => 9,
        DefKind::AssocType => 10,
        DefKind::Variant => 11,
    }
}

fn vis_byte(vis: Visibility) -> u8 {
    match vis {
        Visibility::Public => 0,
        Visibility::Crate => 1,
        Visibility::Private => 2,
    }
}

fn hir_kind_byte(kind: crate::hir::HirKind) -> u8 {
    use crate::hir::HirKind;
    match kind {
        HirKind::Item => 0,
        HirKind::Expr => 1,
        HirKind::Stmt => 2,
        HirKind::Pat => 3,
        HirKind::Ty => 4,
        HirKind::Path => 5,
    }
}

fn stmt_kind_byte(kind: StmtKind) -> u8 {
    match kind {
        StmtKind::Assign => 0,
        StmtKind::Call => 1,
        StmtKind::StorageLive => 2,
        StmtKind::StorageDead => 3,
        StmtKind::SetDiscriminant => 4,
        StmtKind::Nop => 5,
    }
}

struct Read<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Read<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], String> {
        let end = self
            .at
            .checked_add(len)
            .filter(|end| *end <= self.bytes.len())
            .ok_or_else(|| format!("image truncated at byte {}", self.at))?;
        let slice = &self.bytes[self.at..end];
        self.at = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, String> {
        let raw = self.take(4)?;
        Ok(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
    }

    fn u64(&mut self) -> Result<u64, String> {
        let raw = self.take(8)?;
        let mut word = [0u8; 8];
        word.copy_from_slice(raw);
        Ok(u64::from_le_bytes(word))
    }

    fn u128(&mut self) -> Result<u128, String> {
        let raw = self.take(16)?;
        let mut word = [0u8; 16];
        word.copy_from_slice(raw);
        Ok(u128::from_le_bytes(word))
    }

    fn u16(&mut self) -> Result<u16, String> {
        let raw = self.take(2)?;
        Ok(u16::from_le_bytes([raw[0], raw[1]]))
    }

    fn span(&mut self) -> Result<Span, String> {
        let lo = self.u32()?;
        let file = self.u16()?;
        let width = self.u16()?;
        Ok(Span { lo, file, width })
    }

    fn def_kind(&mut self) -> Result<DefKind, String> {
        Ok(match self.u8()? {
            0 => DefKind::Fn,
            1 => DefKind::Struct,
            2 => DefKind::Enum,
            3 => DefKind::Union,
            4 => DefKind::Trait,
            5 => DefKind::Impl,
            6 => DefKind::Mod,
            7 => DefKind::Const,
            8 => DefKind::Static,
            9 => DefKind::TypeAlias,
            10 => DefKind::AssocType,
            11 => DefKind::Variant,
            other => return Err(format!("unknown def kind code {other}")),
        })
    }

    fn vis(&mut self) -> Result<Visibility, String> {
        Ok(match self.u8()? {
            0 => Visibility::Public,
            1 => Visibility::Crate,
            2 => Visibility::Private,
            other => return Err(format!("unknown visibility code {other}")),
        })
    }

    fn hir_kind(&mut self) -> Result<crate::hir::HirKind, String> {
        use crate::hir::HirKind;
        Ok(match self.u8()? {
            0 => HirKind::Item,
            1 => HirKind::Expr,
            2 => HirKind::Stmt,
            3 => HirKind::Pat,
            4 => HirKind::Ty,
            5 => HirKind::Path,
            other => return Err(format!("unknown HIR kind code {other}")),
        })
    }

    fn stmt_kind(&mut self) -> Result<StmtKind, String> {
        Ok(match self.u8()? {
            0 => StmtKind::Assign,
            1 => StmtKind::Call,
            2 => StmtKind::StorageLive,
            3 => StmtKind::StorageDead,
            4 => StmtKind::SetDiscriminant,
            5 => StmtKind::Nop,
            other => return Err(format!("unknown statement kind code {other}")),
        })
    }
}

fn read_ty_kind(read: &mut Read) -> Result<TyKind, String> {
    let tag = read.u8()?;
    Ok(match tag {
        0 => TyKind::Prim(prim_from_byte(read.u8()?)?),
        1 => TyKind::Ref {
            pointee: TyId::from_raw(read.u32()?),
            mutable: read.u8()? != 0,
        },
        2 => TyKind::Adt {
            def: DefId::from_raw(read.u32()?),
            args: ArgsId::from_raw(read.u32()?),
        },
        3 => TyKind::FnDef {
            def: DefId::from_raw(read.u32()?),
            args: ArgsId::from_raw(read.u32()?),
        },
        4 => TyKind::Tuple(ArgsId::from_raw(read.u32()?)),
        5 => TyKind::Slice(TyId::from_raw(read.u32()?)),
        6 => TyKind::Param {
            index: read.u32()?,
            def: DefId::from_raw(read.u32()?),
        },
        7 => TyKind::Projection {
            def: DefId::from_raw(read.u32()?),
            args: ArgsId::from_raw(read.u32()?),
        },
        other => return Err(format!("unknown type tag {other}")),
    })
}

fn read_pred_kind(read: &mut Read) -> Result<PredKind, String> {
    let tag = read.u8()?;
    Ok(match tag {
        0 => PredKind::Trait {
            trait_def: DefId::from_raw(read.u32()?),
            self_ty: TyId::from_raw(read.u32()?),
            args: ArgsId::from_raw(read.u32()?),
        },
        1 => PredKind::Outlives {
            a: TyId::from_raw(read.u32()?),
            b: TyId::from_raw(read.u32()?),
        },
        2 => PredKind::WellFormed(TyId::from_raw(read.u32()?)),
        other => return Err(format!("unknown predicate tag {other}")),
    })
}
