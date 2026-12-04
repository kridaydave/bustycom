//! The slice dump: header, fixed-width item index, file table, item blocks.
//!
//! Every offset is absolute from the start of the file, so a reader can seek
//! straight into one item without reading any other. That is the property the
//! streaming arm spends, and the index's width is what it pays: 40 bytes an item,
//! no cross-item edges.

use std::io;

use crate::ir::{ArgSlice, BodyRow, DefRow, HirRow, ItemIr, LocalRow, PredRow, ScopeRow, SigRow, Span, StmtRow, StringRow, TyId, TyRow};

pub const MAGIC: [u8; 8] = *b"FLATBNDL";
pub const VERSION: u32 = 1;
pub const HEADER_BYTES: usize = 32;
pub const ENTRY_BYTES: usize = 40;

#[derive(Clone, Copy, Debug, Default)]
pub struct Header {
    pub version: u32,
    pub items: u32,
    pub files: u32,
    pub entry_bytes: u32,
}

impl Header {
    pub fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&self.version.to_le_bytes());
        out.extend_from_slice(&self.items.to_le_bytes());
        out.extend_from_slice(&self.files.to_le_bytes());
        out.extend_from_slice(&self.entry_bytes.to_le_bytes());
        out.extend_from_slice(&[0u8; 8]);
    }

    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        if bytes.len() < HEADER_BYTES {
            return Err(corrupt("bundle shorter than its header"));
        }
        if bytes[..8] != MAGIC {
            return Err(corrupt("not a flat bundle"));
        }
        let version = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
        if version != VERSION {
            return Err(corrupt("bundle version mismatch"));
        }
        Ok(Self {
            version,
            items: u32::from_le_bytes(bytes[12..16].try_into().unwrap()),
            files: u32::from_le_bytes(bytes[16..20].try_into().unwrap()),
            entry_bytes: u32::from_le_bytes(bytes[20..24].try_into().unwrap()),
        })
    }
}

/// One item's row in the index: where its block is, how big, and how many
/// statements it carries.
#[derive(Clone, Copy, Debug, Default)]
pub struct ItemEntry {
    pub off: u64,
    pub len: u32,
    pub stmts: u32,
    pub hash: u64,
    pub span: Span,
    pub kind: u16,
}

impl ItemEntry {
    pub fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.off.to_le_bytes());
        out.extend_from_slice(&self.len.to_le_bytes());
        out.extend_from_slice(&self.stmts.to_le_bytes());
        out.extend_from_slice(&self.hash.to_le_bytes());
        out.extend_from_slice(&self.span.file.to_le_bytes());
        out.extend_from_slice(&self.span.lo.to_le_bytes());
        out.extend_from_slice(&self.span.width.to_le_bytes());
        out.extend_from_slice(&self.kind.to_le_bytes());
        out.extend_from_slice(&[0u8; 2]);
    }

    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        if bytes.len() < ENTRY_BYTES {
            return Err(corrupt("index entry truncated"));
        }
        Ok(Self {
            off: u64::from_le_bytes(bytes[..8].try_into().unwrap()),
            len: u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
            stmts: u32::from_le_bytes(bytes[12..16].try_into().unwrap()),
            hash: u64::from_le_bytes(bytes[16..24].try_into().unwrap()),
            span: Span::new(
                u32::from_le_bytes(bytes[24..28].try_into().unwrap()),
                u32::from_le_bytes(bytes[28..32].try_into().unwrap()),
                u32::from_le_bytes(bytes[32..36].try_into().unwrap()),
            ),
            kind: u16::from_le_bytes(bytes[36..38].try_into().unwrap()),
        })
    }
}

pub fn corrupt(why: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

/// Little-endian cursor used by both halves, so one width table describes the
/// dump and nothing has to guess at padding.
#[derive(Default)]
pub struct Writer(pub Vec<u8>);

impl Writer {
    pub fn new() -> Self {
        Self(Vec::new())
    }

    pub fn u8(&mut self, value: u8) {
        self.0.push(value);
    }

    pub fn u32(&mut self, value: u32) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }

    pub fn u64(&mut self, value: u64) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }

    pub fn span(&mut self, span: Span) {
        self.u32(span.file);
        self.u32(span.lo);
        self.u32(span.width);
    }

    pub fn bytes(&mut self, value: &[u8]) {
        self.0.extend_from_slice(value);
    }

    pub fn into_inner(self) -> Vec<u8> {
        self.0
    }
}

/// A cursor that never panics on a short bundle: it records the first overflow
/// and returns zeros afterwards, and [`Reader::finish`] turns that into one
/// error at the end of the block.
pub struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    ok: bool,
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            at: 0,
            ok: true,
        }
    }

    fn take(&mut self, width: usize) -> &'a [u8] {
        let end = self.at + width;
        if end > self.bytes.len() {
            self.ok = false;
            self.at = self.bytes.len();
            return &[0u8; 16][..width.min(16)];
        }
        let slice = &self.bytes[self.at..end];
        self.at = end;
        slice
    }

    pub fn u8(&mut self) -> u8 {
        self.take(1)[0]
    }

    pub fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.take(4).try_into().unwrap_or([0; 4]))
    }

    pub fn u64(&mut self) -> u64 {
        u64::from_le_bytes(self.take(8).try_into().unwrap_or([0; 8]))
    }

    pub fn span(&mut self) -> Span {
        Span::new(self.u32(), self.u32(), self.u32())
    }

    pub fn bytes(&mut self, width: usize) -> &'a [u8] {
        let end = self.at + width;
        if end > self.bytes.len() {
            self.ok = false;
            self.at = self.bytes.len();
            return &[];
        }
        let slice = &self.bytes[self.at..end];
        self.at = end;
        slice
    }

    /// The unused tail, and whether every read stayed inside the block.
    pub fn finish(self) -> io::Result<usize> {
        if !self.ok {
            return Err(corrupt("item block truncated"));
        }
        Ok(self.bytes.len() - self.at)
    }
}

/// Encode one item's arenas as a self-contained block.
pub fn encode_block(ir: &ItemIr) -> Vec<u8> {
    let mut w = Writer::new();
    w.u32(ir.types.len() as u32);
    for row in &ir.types {
        w.u8(row.kind);
        w.u32(row.a);
        w.u32(row.b);
        w.u32(row.c);
        w.u64(row.hash);
    }
    w.u32(ir.arg_elems.len() as u32);
    for &elem in &ir.arg_elems {
        w.u32(elem);
    }
    w.u32(ir.arg_slices.len() as u32);
    for row in &ir.arg_slices {
        w.u32(row.start);
        w.u32(row.len);
    }
    w.u32(ir.preds.len() as u32);
    for row in &ir.preds {
        w.u8(row.kind);
        w.u32(row.a);
        w.u32(row.b);
        w.u32(row.c);
    }
    w.u32(ir.defs.len() as u32);
    for row in &ir.defs {
        w.u64(row.path_hash);
        w.u8(row.kind);
        w.u32(row.name);
        w.u32(row.span_file);
    }
    w.u32(ir.sigs.len() as u32);
    for row in &ir.sigs {
        w.u32(row.def);
        w.u32(row.ret);
        w.u32(row.args);
    }
    w.u32(ir.hir.len() as u32);
    for row in &ir.hir {
        w.u8(row.kind);
        w.u32(row.def);
        w.span(row.span);
    }
    w.u32(ir.bodies.len() as u32);
    for row in &ir.bodies {
        for value in [
            row.stmt_start,
            row.stmt_len,
            row.local_start,
            row.local_len,
            row.scope_start,
            row.scope_len,
        ] {
            w.u32(value);
        }
    }
    w.u32(ir.stmt_rows.len() as u32);
    for row in &ir.stmt_rows {
        w.u8(row.kind);
        w.u32(row.lhs);
        w.span(row.span);
        w.u64(row.hash);
    }
    w.u32(ir.locals.len() as u32);
    for row in &ir.locals {
        w.u32(row.ty);
        w.u32(row.name);
        w.u8(row.mutable);
    }
    w.u32(ir.scopes.len() as u32);
    for row in &ir.scopes {
        w.u32(row.parent);
        w.u32(row.flags);
    }
    w.u32(ir.string_rows.len() as u32);
    for row in &ir.string_rows {
        w.u32(row.off);
        w.u32(row.len);
    }
    w.u32(ir.string_bytes.len() as u32);
    w.bytes(&ir.string_bytes);
    w.into_inner()
}

/// One item's arenas after decoding: the same rows, owned.
pub struct ItemBlock {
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
}

impl ItemBlock {
    pub fn new() -> Self {
        Self {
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
        }
    }

    /// Decode a block into freshly allocated arenas, taking only the space the
    /// block actually needs.
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(bytes);
        let mut block = Self::new();

        let types = r.u32() as usize;
        block.types.reserve_exact(types);
        for _ in 0..types {
            block.types.push(TyRow {
                kind: r.u8(),
                a: r.u32(),
                b: r.u32(),
                c: r.u32(),
                hash: r.u64(),
            });
        }
        let args = r.u32() as usize;
        block.arg_elems.reserve_exact(args);
        for _ in 0..args {
            block.arg_elems.push(r.u32());
        }
        let slices = r.u32() as usize;
        block.arg_slices.reserve_exact(slices);
        for _ in 0..slices {
            block.arg_slices.push(ArgSlice {
                start: r.u32(),
                len: r.u32(),
            });
        }
        let preds = r.u32() as usize;
        block.preds.reserve_exact(preds);
        for _ in 0..preds {
            block.preds.push(PredRow {
                kind: r.u8(),
                a: r.u32(),
                b: r.u32(),
                c: r.u32(),
            });
        }
        let defs = r.u32() as usize;
        block.defs.reserve_exact(defs);
        for _ in 0..defs {
            block.defs.push(DefRow {
                path_hash: r.u64(),
                kind: r.u8(),
                name: r.u32(),
                span_file: r.u32(),
            });
        }
        let sigs = r.u32() as usize;
        block.sigs.reserve_exact(sigs);
        for _ in 0..sigs {
            block.sigs.push(SigRow {
                def: r.u32(),
                ret: r.u32(),
                args: r.u32(),
            });
        }
        let hir = r.u32() as usize;
        block.hir.reserve_exact(hir);
        for _ in 0..hir {
            block.hir.push(HirRow {
                kind: r.u8(),
                def: r.u32(),
                span: r.span(),
            });
        }
        let bodies = r.u32() as usize;
        block.bodies.reserve_exact(bodies);
        for _ in 0..bodies {
            block.bodies.push(BodyRow {
                stmt_start: r.u32(),
                stmt_len: r.u32(),
                local_start: r.u32(),
                local_len: r.u32(),
                scope_start: r.u32(),
                scope_len: r.u32(),
            });
        }
        let stmts = r.u32() as usize;
        block.stmt_rows.reserve_exact(stmts);
        for _ in 0..stmts {
            block.stmt_rows.push(StmtRow {
                kind: r.u8(),
                lhs: r.u32(),
                span: r.span(),
                hash: r.u64(),
            });
        }
        let locals = r.u32() as usize;
        block.locals.reserve_exact(locals);
        for _ in 0..locals {
            block.locals.push(LocalRow {
                ty: r.u32(),
                name: r.u32(),
                mutable: r.u8(),
            });
        }
        let scopes = r.u32() as usize;
        block.scopes.reserve_exact(scopes);
        for _ in 0..scopes {
            block.scopes.push(ScopeRow {
                parent: r.u32(),
                flags: r.u32(),
            });
        }
        let strings = r.u32() as usize;
        block.string_rows.reserve_exact(strings);
        for _ in 0..strings {
            block.string_rows.push(StringRow {
                off: r.u32(),
                len: r.u32(),
            });
        }
        let bytes = r.u32() as usize;
        let payload = r.bytes(bytes);
        if payload.len() != bytes {
            return Err(corrupt("item block truncated"));
        }
        block.string_bytes.extend_from_slice(payload);
        let tail = r.finish()?;
        if tail != 0 {
            return Err(corrupt("item block has trailing bytes"));
        }
        Ok(block)
    }
}

impl Default for ItemBlock {
    fn default() -> Self {
        Self::new()
    }
}
