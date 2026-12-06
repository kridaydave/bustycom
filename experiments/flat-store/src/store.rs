use crate::arena::Arena;
use crate::bytes::{ArenaStats, InternerBytes, StoreBytes};
use crate::defs::{DefData, DefPathHash, ImplData, Signature};
use crate::hash::Fnv;
use crate::hir::{HirData, HirKind};
use crate::id::{
    ArenaId, ArgElemId, ArgsId, BodyId, DefId, FileId, HirId, ImplId, LocalId, MarkId, PredId,
    ScopeId, SigId, StmtId, StringId, TyId,
};
use crate::interner::{Interner, SliceInterner, StringInterner};
use crate::mir::{BodyData, LocalDecl, SourceScope, Stmt, StmtKind};
use crate::span::{SourceFile, Span};
use crate::types::{ArgSlice, PredData, PredKind, PrimTy, TyData, TyKind};

#[derive(Clone, Copy, Debug, Default)]
struct Snapshot {
    types: usize,
    args: usize,
    arg_elems: usize,
    preds: usize,
    impls: usize,
    defs: usize,
    sigs: usize,
    hir: usize,
    bodies: usize,
    stmts: usize,
    locals: usize,
    scopes: usize,
    files: usize,
    strings: usize,
    string_bytes: usize,
}

/// The rows an ingest can count before it fills the store.
///
/// One field per arena that takes one row per counted structure: defs per item,
/// signatures per function, impl headers, predicates, HIR nodes, bodies and their
/// statement, local and scope tables, and the file table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ArenaPlan {
    pub defs: usize,
    pub sigs: usize,
    pub impls: usize,
    pub preds: usize,
    pub hir: usize,
    pub bodies: usize,
    pub stmts: usize,
    pub locals: usize,
    pub scopes: usize,
    pub files: usize,
}

/// Live entry counts, for tests and for a measurement that wants progress
/// rather than bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub types: usize,
    pub args: usize,
    pub arg_elems: usize,
    pub preds: usize,
    pub impls: usize,
    pub defs: usize,
    pub sigs: usize,
    pub hir: usize,
    pub bodies: usize,
    pub stmts: usize,
    pub locals: usize,
    pub scopes: usize,
    pub files: usize,
    pub strings: usize,
    pub marks: usize,
}

/// The flat store: every middle-end entity is an arena entry addressed by a
/// 32-bit id, and every table of equal-shaped entities has one interner.
///
/// The store is the unit of memory measurement. `bytes()` answers "how many
/// bytes does the type arena hold" without an allocator profiler, and
/// `mark()` / `truncate()` make a phase's memory give back when the phase ends.
#[derive(Debug)]
pub struct Store {
    types: Arena<TyData, TyId>,
    type_intern: Interner<TyKind, TyId>,
    args: Arena<ArgSlice, ArgsId>,
    arg_elems: Arena<TyId, ArgElemId>,
    arg_intern: SliceInterner,
    preds: Arena<PredData, PredId>,
    pred_intern: Interner<PredKind, PredId>,
    impls: Arena<ImplData, ImplId>,
    defs: Arena<DefData, DefId>,
    def_intern: Interner<DefPathHash, DefId>,
    sigs: Arena<Signature, SigId>,
    sig_intern: Interner<DefId, SigId>,
    hir: Arena<HirData, HirId>,
    bodies: Arena<BodyData, BodyId>,
    stmts: Arena<Stmt, StmtId>,
    locals: Arena<LocalDecl, LocalId>,
    scopes: Arena<SourceScope, ScopeId>,
    files: Arena<SourceFile, FileId>,
    strings: StringInterner,
    marks: Vec<Snapshot>,
}

impl Store {
    pub fn new() -> Self {
        Self {
            types: Arena::new(),
            type_intern: Interner::new(),
            args: Arena::new(),
            arg_elems: Arena::new(),
            arg_intern: SliceInterner::new(),
            preds: Arena::new(),
            pred_intern: Interner::new(),
            impls: Arena::new(),
            defs: Arena::new(),
            def_intern: Interner::new(),
            sigs: Arena::new(),
            sig_intern: Interner::new(),
            hir: Arena::new(),
            bodies: Arena::new(),
            stmts: Arena::new(),
            locals: Arena::new(),
            scopes: Arena::new(),
            files: Arena::new(),
            strings: StringInterner::new(),
            marks: Vec::new(),
        }
    }

    pub fn counts(&self) -> Counts {
        Counts {
            types: self.types.len(),
            args: self.args.len(),
            arg_elems: self.arg_elems.len(),
            preds: self.preds.len(),
            impls: self.impls.len(),
            defs: self.defs.len(),
            sigs: self.sigs.len(),
            hir: self.hir.len(),
            bodies: self.bodies.len(),
            stmts: self.stmts.len(),
            locals: self.locals.len(),
            scopes: self.scopes.len(),
            files: self.files.len(),
            strings: self.strings.len(),
            marks: self.marks.len(),
        }
    }

    // ---- types and arguments ------------------------------------------------

    /// Intern a type by its structural key. Re-interning the same key returns
    /// the same id and appends nothing.
    pub fn intern_ty(&mut self, kind: TyKind) -> TyId {
        if let Some(id) = self.type_intern.get(&kind) {
            return id;
        }
        let hash = self.ty_kind_hash(&kind);
        let id = self.types.push(TyData { kind, hash });
        self.type_intern.insert(kind, id);
        id
    }

    pub fn prim_ty(&mut self, prim: PrimTy) -> TyId {
        self.intern_ty(TyKind::Prim(prim))
    }

    pub fn ref_ty(&mut self, pointee: TyId, mutable: bool) -> TyId {
        self.intern_ty(TyKind::Ref { pointee, mutable })
    }

    pub fn slice_ty(&mut self, elem: TyId) -> TyId {
        self.intern_ty(TyKind::Slice(elem))
    }

    pub fn tuple_ty(&mut self, elems: &[TyId]) -> TyId {
        let args = self.intern_args(elems);
        self.intern_ty(TyKind::Tuple(args))
    }

    pub fn adt_ty(&mut self, def: DefId, args: &[TyId]) -> TyId {
        let args = self.intern_args(args);
        self.intern_ty(TyKind::Adt { def, args })
    }

    pub fn fn_def_ty(&mut self, def: DefId, args: &[TyId]) -> TyId {
        let args = self.intern_args(args);
        self.intern_ty(TyKind::FnDef { def, args })
    }

    /// Intern an argument slice as one `(start, len)` row plus a deduplicated
    /// flat element run.
    pub fn intern_args(&mut self, elems: &[TyId]) -> ArgsId {
        let hash = {
            let mut hash = Fnv::new();
            hash.u32(elems.len() as u32);
            for &elem in elems {
                hash.u64(self.ty_hash(elem));
            }
            hash.finish()
        };
        let mut current = self.arg_intern.head(hash);
        while let Some(id) = current {
            if self.args(id) == elems {
                return id;
            }
            current = self.arg_intern.next(id);
        }
        let start =
            u32::try_from(self.arg_elems.len()).expect("argument arena exhausted its id space");
        for &elem in elems {
            self.arg_elems.push(elem);
        }
        let id = self.args.push(ArgSlice::new(start, elems.len() as u32));
        self.arg_intern.insert(hash, id);
        id
    }

    pub fn args(&self, id: ArgsId) -> &[TyId] {
        let slice = self.args.expect(id);
        self.arg_elems.range(slice.start, slice.len)
    }

    pub fn ty(&self, id: TyId) -> &TyData {
        self.types.expect(id)
    }

    pub fn ty_kind(&self, id: TyId) -> TyKind {
        self.types.expect(id).kind
    }

    /// The structural hash fixed at intern time; equal across stores.
    pub fn ty_hash(&self, id: TyId) -> u64 {
        self.types.expect(id).hash
    }

    fn args_hash(&self, id: ArgsId) -> u64 {
        let elems = self.args(id);
        let mut hash = Fnv::new();
        hash.u32(elems.len() as u32);
        for &elem in elems {
            hash.u64(self.ty_hash(elem));
        }
        hash.finish()
    }

    fn ty_kind_hash(&self, kind: &TyKind) -> u64 {
        let mut hash = Fnv::new();
        match kind {
            TyKind::Prim(prim) => {
                hash.byte(b'p');
                hash.byte(*prim as u8);
            }
            TyKind::Ref { pointee, mutable } => {
                hash.byte(b'r');
                hash.u64(self.ty_hash(*pointee));
                hash.byte(*mutable as u8);
            }
            TyKind::Adt { def, args } => {
                hash.byte(b'a');
                hash.u64(self.def_hash(*def));
                hash.u64(self.args_hash(*args));
            }
            TyKind::FnDef { def, args } => {
                hash.byte(b'f');
                hash.u64(self.def_hash(*def));
                hash.u64(self.args_hash(*args));
            }
            TyKind::Tuple(args) => {
                hash.byte(b't');
                hash.u64(self.args_hash(*args));
            }
            TyKind::Slice(inner) => {
                hash.byte(b's');
                hash.u64(self.ty_hash(*inner));
            }
            TyKind::Param { index, def } => {
                hash.byte(b'P');
                hash.u32(*index);
                hash.u64(self.def_hash(*def));
            }
            TyKind::Projection { def, args } => {
                hash.byte(b'j');
                hash.u64(self.def_hash(*def));
                hash.u64(self.args_hash(*args));
            }
        }
        hash.finish()
    }

    // ---- predicates ---------------------------------------------------------

    pub fn intern_pred(&mut self, kind: PredKind) -> PredId {
        if let Some(id) = self.pred_intern.get(&kind) {
            return id;
        }
        let hash = self.pred_kind_hash(&kind);
        let id = self.preds.push(PredData { kind, hash });
        self.pred_intern.insert(kind, id);
        id
    }

    pub fn pred(&self, id: PredId) -> &PredData {
        self.preds.expect(id)
    }

    /// Push a predicate row without deduplicating it.
    ///
    /// The budget row is per predicate, not per distinct predicate, so the model
    /// needs the rows the source declared; `intern_pred` stays the structural
    /// equality path.
    pub fn push_pred(&mut self, kind: PredKind) -> PredId {
        let hash = self.pred_kind_hash(&kind);
        self.preds.push(PredData { kind, hash })
    }

    fn pred_kind_hash(&self, kind: &PredKind) -> u64 {
        let mut hash = Fnv::new();
        match kind {
            PredKind::Trait {
                trait_def,
                self_ty,
                args,
            } => {
                hash.byte(b'T');
                hash.u64(self.def_hash(*trait_def));
                hash.u64(self.ty_hash(*self_ty));
                hash.u64(self.args_hash(*args));
            }
            PredKind::Outlives { a, b } => {
                hash.byte(b'O');
                hash.u64(self.ty_hash(*a));
                hash.u64(self.ty_hash(*b));
            }
            PredKind::WellFormed(ty) => {
                hash.byte(b'W');
                hash.u64(self.ty_hash(*ty));
            }
        }
        hash.finish()
    }

    // ---- defs, signatures and impl headers ----------------------------------

    /// Intern a definition by its path hash. The same definition interned twice
    /// returns the same row.
    pub fn intern_def(&mut self, data: DefData) -> DefId {
        if let Some(id) = self.def_intern.get(&data.path_hash) {
            return id;
        }
        let id = self.defs.push(data);
        self.def_intern.insert(data.path_hash, id);
        id
    }

    pub fn def(&self, id: DefId) -> &DefData {
        self.defs.expect(id)
    }

    fn def_hash(&self, id: DefId) -> u64 {
        let mut hash = Fnv::new();
        hash.u128(self.defs.expect(id).path_hash.0);
        hash.finish()
    }

    /// Intern a signature by its owner. A second signature for the same def is
    /// ignored and the first id is returned.
    pub fn intern_sig(&mut self, def: DefId, sig: Signature) -> SigId {
        if let Some(id) = self.sig_intern.get(&def) {
            return id;
        }
        let id = self.sigs.push(sig);
        self.sig_intern.insert(def, id);
        id
    }

    pub fn sig(&self, id: SigId) -> &Signature {
        self.sigs.expect(id)
    }

    pub fn push_impl(
        &mut self,
        trait_def: DefId,
        self_ty: TyId,
        args: ArgsId,
        def: DefId,
        module: u32,
        polarity: bool,
    ) -> ImplId {
        let mut hash = Fnv::new();
        hash.byte(b'I');
        hash.u64(self.def_hash(trait_def));
        hash.u64(self.ty_hash(self_ty));
        hash.byte(polarity as u8);
        self.impls.push(ImplData {
            trait_def,
            self_ty,
            args,
            def,
            module,
            polarity,
            hash: hash.finish(),
        })
    }

    pub fn impl_header(&self, id: ImplId) -> &ImplData {
        self.impls.expect(id)
    }

    /// The impl headers ordered by `(trait, self type)`, the order trait
    /// selection walks. Sorted on demand rather than maintained in the arena.
    pub fn coherence_index(&self) -> Vec<ImplId> {
        let mut ids: Vec<ImplId> = self.impls.iter().map(|(id, _)| id).collect();
        ids.sort_by_key(|&id| {
            let data = self.impls.expect(id);
            (
                self.def_hash(data.trait_def),
                self.ty_hash(data.self_ty),
                data.polarity,
                id.raw(),
            )
        });
        ids
    }

    // ---- HIR ----------------------------------------------------------------

    /// Reserve the arenas an ingest can count before it fills them.
    ///
    /// Every arena below takes one row per counted structure, so the count the
    /// ingest takes in its sizing pass is an upper bound on the rows it will
    /// push, and reserving it makes `capacity_bytes` the held bytes rather than
    /// a doubling vector's next step. Type, argument-slice, argument-element and
    /// string rows are interned: their row count is only known after interning,
    /// which is the fill, so those keep the vector's own growth.
    ///
    /// The count can exceed the rows pushed by a little where interning folds
    /// two counted items into one row, so a reserved arena may reserve a row or
    /// two that stays empty. That is the whole remaining slack.
    pub fn reserve(&mut self, plan: ArenaPlan) {
        self.defs.reserve_exact(plan.defs);
        self.sigs.reserve_exact(plan.sigs);
        self.impls.reserve_exact(plan.impls);
        self.preds.reserve_exact(plan.preds);
        self.hir.reserve_exact(plan.hir);
        self.bodies.reserve_exact(plan.bodies);
        self.stmts.reserve_exact(plan.stmts);
        self.locals.reserve_exact(plan.locals);
        self.scopes.reserve_exact(plan.scopes);
        self.files.reserve_exact(plan.files);
    }

    pub fn push_hir(&mut self, kind: HirKind, span: Span, def: DefId) -> HirId {
        // The node packs its definition into 29 bits, so a def id at or above
        // that aliases onto a smaller one. The ingest refuses such a tree with a
        // named error first; this is the backstop for every other caller.
        assert!(
            def.raw() < HirData::MAX_DEFS,
            "a HIR node addresses at most {} definitions, and this one is {}",
            HirData::MAX_DEFS - 1,
            def.raw()
        );
        self.hir.push(HirData::new(kind, span, def))
    }

    pub fn hir(&self, id: HirId) -> &HirData {
        self.hir.expect(id)
    }

    /// Every HIR node, for a check that each one's span is inside its file.
    pub fn hir_nodes(&self) -> impl Iterator<Item = (HirId, &HirData)> {
        self.hir.iter()
    }

    /// The recorded byte length of a file, so a span can be checked against it.
    pub fn file_len(&self, id: FileId) -> u32 {
        self.files.expect(id).size
    }

    /// A file's recorded name.
    pub fn file_path(&self, id: FileId) -> &str {
        self.file_name(id)
    }

    /// Every body's header, for a test that sums what the body tables hold.
    pub fn body_headers(&self) -> impl Iterator<Item = (BodyId, &BodyData)> {
        self.bodies.iter()
    }

    // ---- MIR ----------------------------------------------------------------

    pub fn push_body(&mut self, body: BodyData) -> BodyId {
        self.bodies.push(body)
    }

    pub fn push_stmt(&mut self, kind: StmtKind, span: Span) -> StmtId {
        self.stmts.push(Stmt { kind, span })
    }

    pub fn push_local(&mut self, ty: TyId, name: StringId, mutable: bool) -> LocalId {
        self.locals.push(LocalDecl { ty, name, mutable })
    }

    pub fn push_scope(&mut self, parent: u32, is_terminator: bool) -> ScopeId {
        self.scopes.push(SourceScope {
            parent,
            is_terminator,
        })
    }

    pub fn body(&self, id: BodyId) -> &BodyData {
        self.bodies.expect(id)
    }

    pub fn body_stmts(&self, id: BodyId) -> &[Stmt] {
        let body = self.bodies.expect(id);
        self.stmts.range(body.stmt_start, body.stmt_len)
    }

    pub fn body_locals(&self, id: BodyId) -> &[LocalDecl] {
        let body = self.bodies.expect(id);
        self.locals.range(body.local_start, body.local_len)
    }

    pub fn body_scopes(&self, id: BodyId) -> &[SourceScope] {
        let body = self.bodies.expect(id);
        self.scopes.range(body.scope_start, body.scope_len)
    }

    // ---- strings and files --------------------------------------------------

    pub fn intern_string(&mut self, value: &str) -> StringId {
        self.strings.intern(value)
    }

    pub fn string(&self, id: StringId) -> &str {
        self.strings.get(id)
    }

    pub fn add_file(&mut self, name: &str, size: u32) -> FileId {
        // The packed span addresses a file by a u16, so the table cannot outgrow
        // one: a 65,536th file would be aliased onto file 0 by `Span::new`. The
        // ingest refuses such a tree with a named error first; this is the
        // backstop for every other caller.
        assert!(
            self.files.len() <= u16::MAX as usize,
            "the packed span addresses at most 65535 files, and this table is full"
        );
        let name = self.strings.intern(name);
        self.files.push(SourceFile { name, size })
    }

    pub fn file(&self, id: FileId) -> &SourceFile {
        self.files.expect(id)
    }

    pub fn file_name(&self, id: FileId) -> &str {
        self.strings.get(self.files.expect(id).name)
    }

    pub fn span(&self, file: FileId, lo: u32, width: u32) -> Span {
        Span::new(file, lo, width)
    }

    // ---- lookups ------------------------------------------------------------
    //
    // The index tables are private, so a test that wants to ask "does this store
    // already hold this structural key, and where" gets it here without the
    // mutating intern path, which would append a row when the answer is no.

    pub fn lookup_ty(&self, kind: &TyKind) -> Option<TyId> {
        self.type_intern.get(kind)
    }

    pub fn lookup_pred(&self, kind: &PredKind) -> Option<PredId> {
        self.pred_intern.get(kind)
    }

    pub fn lookup_def(&self, path_hash: DefPathHash) -> Option<DefId> {
        self.def_intern.get(&path_hash)
    }

    /// Every definition row, so a query can resolve them by name without the
    /// caller having kept the ids the ingest pushed.
    pub fn def_nodes(&self) -> impl Iterator<Item = (DefId, &DefData)> {
        self.defs.iter()
    }

    pub fn lookup_string(&self, value: &str) -> Option<StringId> {
        self.strings.lookup(value)
    }

    pub fn lookup_args(&self, elems: &[TyId]) -> Option<ArgsId> {
        let hash = {
            let mut hash = Fnv::new();
            hash.u32(elems.len() as u32);
            for &elem in elems {
                hash.u64(self.ty_hash(elem));
            }
            hash.finish()
        };
        let mut current = self.arg_intern.head(hash);
        while let Some(id) = current {
            if self.args(id) == elems {
                return Some(id);
            }
            current = self.arg_intern.next(id);
        }
        None
    }

    // ---- row-level access for the codec and the round-trip render -----------

    /// Every row of every arena, in id order. The codec writes them in this
    /// order and the render prints them in it, so a decoded store reproduces
    /// both the ids and the text the encoded one had.
    pub(crate) fn types_iter(&self) -> impl Iterator<Item = (TyId, &TyData)> {
        self.types.iter()
    }

    pub(crate) fn args_iter(&self) -> impl Iterator<Item = (ArgsId, &ArgSlice)> {
        self.args.iter()
    }

    pub(crate) fn arg_elems_iter(&self) -> impl Iterator<Item = (ArgElemId, &TyId)> {
        self.arg_elems.iter()
    }

    pub(crate) fn preds_iter(&self) -> impl Iterator<Item = (PredId, &PredData)> {
        self.preds.iter()
    }

    pub(crate) fn impls_iter(&self) -> impl Iterator<Item = (ImplId, &ImplData)> {
        self.impls.iter()
    }

    pub(crate) fn defs_iter(&self) -> impl Iterator<Item = (DefId, &DefData)> {
        self.defs.iter()
    }

    pub(crate) fn sigs_iter(&self) -> impl Iterator<Item = (SigId, &Signature)> {
        self.sigs.iter()
    }

    pub(crate) fn stmts_iter(&self) -> impl Iterator<Item = (StmtId, &Stmt)> {
        self.stmts.iter()
    }

    pub(crate) fn locals_iter(&self) -> impl Iterator<Item = (LocalId, &LocalDecl)> {
        self.locals.iter()
    }

    pub(crate) fn scopes_iter(&self) -> impl Iterator<Item = (ScopeId, &SourceScope)> {
        self.scopes.iter()
    }

    pub(crate) fn files_iter(&self) -> impl Iterator<Item = (FileId, &SourceFile)> {
        self.files.iter()
    }

    pub(crate) fn strings_iter(&self) -> impl Iterator<Item = (StringId, &str)> {
        self.strings.iter()
    }

    /// `(owner, signature)` pairs the sig interner holds. A `Signature` row does
    /// not carry its owner, so this table is the row's only link to a definition
    /// and the codec has to write it down; see `codec.rs`.
    /// The predicate rows the index holds.
    ///
    /// `push_pred` writes a row without indexing it, so the arena can hold
    /// duplicate keys and the index can hold none of them; the set of indexed
    /// ids is therefore not derivable from the rows and travels in the image.
    pub(crate) fn pred_index_ids(&self) -> Vec<PredId> {
        let mut ids: Vec<PredId> = self.pred_intern.entries().map(|(_, &id)| id).collect();
        ids.sort();
        ids
    }

    pub(crate) fn sig_owners(&self) -> Vec<(DefId, SigId)> {
        let mut pairs: Vec<(DefId, SigId)> = self
            .sig_intern
            .entries()
            .map(|(&def, &sig)| (def, sig))
            .collect();
        pairs.sort();
        pairs
    }

    /// Push one arena row as recorded, without interning.
    ///
    /// The codec's decode path uses these: interning would deduplicate a
    /// repeated key and shift every id after it, which is exactly the loss the
    /// round-trip test exists to catch. Ordinary callers never take this path.
    pub(crate) fn push_row_ty(&mut self, data: TyData) -> TyId {
        self.types.push(data)
    }

    pub(crate) fn push_row_args(&mut self, slice: ArgSlice) -> ArgsId {
        self.args.push(slice)
    }

    pub(crate) fn push_row_arg_elem(&mut self, elem: TyId) -> ArgElemId {
        self.arg_elems.push(elem)
    }

    pub(crate) fn push_row_pred(&mut self, data: PredData) -> PredId {
        self.preds.push(data)
    }

    pub(crate) fn push_row_impl(&mut self, data: ImplData) -> ImplId {
        self.impls.push(data)
    }

    pub(crate) fn push_row_def(&mut self, data: DefData) -> DefId {
        self.defs.push(data)
    }

    pub(crate) fn push_row_sig(&mut self, sig: Signature) -> SigId {
        self.sigs.push(sig)
    }

    pub(crate) fn push_row_file(&mut self, file: SourceFile) -> FileId {
        self.files.push(file)
    }

    /// Rebuild every index from the arenas, after a decode has pushed rows.
    ///
    /// The type, def, string and argument tables are derivable from the rows
    /// (each row carries its key, or the key is the row plus its elements); the
    /// predicate and signature tables are passed in, because a row can share a
    /// key with another row and a `Signature` does not record its owner.
    pub(crate) fn rebuild_indexes(&mut self, pred_index: &[PredId], sig_owners: &[(DefId, SigId)]) {
        self.type_intern.clear();
        self.pred_intern.clear();
        self.def_intern.clear();
        self.sig_intern.clear();
        self.arg_intern.clear();

        let types: Vec<(TyId, TyData)> = self.types.iter().map(|(id, row)| (id, *row)).collect();
        for (id, row) in types {
            self.type_intern.insert(row.kind, id);
        }
        let preds: Vec<(PredId, PredKind)> = self
            .preds
            .iter()
            .map(|(id, row)| (id, row.kind))
            .collect();
        for (id, kind) in preds {
            if pred_index.contains(&id) {
                self.pred_intern.insert(kind, id);
            }
        }
        let defs: Vec<(DefId, DefData)> = self.defs.iter().map(|(id, row)| (id, *row)).collect();
        for (id, row) in defs {
            self.def_intern.insert(row.path_hash, id);
        }
        let args: Vec<(ArgsId, u64)> = self
            .args
            .iter()
            .map(|(id, _)| (id, self.args_hash(id)))
            .collect();
        for (id, hash) in args {
            self.arg_intern.insert(hash, id);
        }
        for &(def, sig) in sig_owners {
            self.sig_intern.insert(def, sig);
        }
    }

    // ---- marks and truncation ----------------------------------------------

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            types: self.types.len(),
            args: self.args.len(),
            arg_elems: self.arg_elems.len(),
            preds: self.preds.len(),
            impls: self.impls.len(),
            defs: self.defs.len(),
            sigs: self.sigs.len(),
            hir: self.hir.len(),
            bodies: self.bodies.len(),
            stmts: self.stmts.len(),
            locals: self.locals.len(),
            scopes: self.scopes.len(),
            files: self.files.len(),
            strings: self.strings.len(),
            string_bytes: self.string_bytes_len(),
        }
    }

    fn string_bytes_len(&self) -> usize {
        self.strings.stats().len_bytes
    }

    /// Record the current state as a truncation point. Marks nest: `truncate`
    /// to an outer mark drops every inner mark with the entries it covered.
    pub fn mark(&mut self) -> MarkId {
        self.marks.push(self.snapshot());
        MarkId::from_index(self.marks.len() - 1)
    }

    /// Drop everything added since `mark` and hand the capacity back.
    ///
    /// Interned keys are removed first so a re-intern after the rollback is a
    /// fresh insertion, then every arena is cut to the snapshot and shrunk.
    pub fn truncate(&mut self, mark: MarkId) {
        let snapshot = *self
            .marks
            .get(mark.index())
            .expect("truncation mark is not open");

        self.type_intern.truncate(snapshot.types);
        self.arg_intern.truncate(snapshot.args);
        self.pred_intern.truncate(snapshot.preds);
        self.def_intern.truncate(snapshot.defs);
        self.sig_intern.truncate(snapshot.sigs);
        self.strings
            .truncate(snapshot.strings, snapshot.string_bytes);

        self.types.truncate_shrink(snapshot.types);
        self.args.truncate_shrink(snapshot.args);
        self.arg_elems.truncate_shrink(snapshot.arg_elems);
        self.preds.truncate_shrink(snapshot.preds);
        self.impls.truncate_shrink(snapshot.impls);
        self.defs.truncate_shrink(snapshot.defs);
        self.sigs.truncate_shrink(snapshot.sigs);
        self.hir.truncate_shrink(snapshot.hir);
        self.bodies.truncate_shrink(snapshot.bodies);
        self.stmts.truncate_shrink(snapshot.stmts);
        self.locals.truncate_shrink(snapshot.locals);
        self.scopes.truncate_shrink(snapshot.scopes);
        self.files.truncate_shrink(snapshot.files);

        self.marks.truncate(mark.index());
    }

    // ---- byte counters ------------------------------------------------------

    /// Resident, payload and cumulative bytes for every arena and interner.
    pub fn bytes(&self) -> StoreBytes {
        StoreBytes {
            types: self.types.stats(),
            arg_slices: self.args.stats(),
            arg_elems: self.arg_elems.stats(),
            preds: self.preds.stats(),
            impls: self.impls.stats(),
            defs: self.defs.stats(),
            sigs: self.sigs.stats(),
            hir: self.hir.stats(),
            bodies: self.bodies.stats(),
            stmts: self.stmts.stats(),
            locals: self.locals.stats(),
            scopes: self.scopes.stats(),
            files: self.files.stats(),
            strings: self.strings.stats(),
            interners: InternerBytes {
                types: self.type_intern.stats(),
                args: self.arg_intern.stats(),
                preds: self.pred_intern.stats(),
                defs: self.def_intern.stats(),
                sigs: self.sig_intern.stats(),
                strings: self.strings.table_stats(),
            },
        }
    }

    pub fn reserved_bytes(&self) -> usize {
        self.bytes().reserved_bytes()
    }

    pub fn arena_bytes(&self) -> ArenaStats {
        self.bytes().arena_total()
    }

    // ---- cross-store structural equality ------------------------------------

    /// Deep structural equality between a type in this store and one in another.
    ///
    /// Ids are store-local; the comparison walks both stores and matches
    /// definitions by path hash, so it answers the question a second
    /// generation actually asks.
    pub fn ty_eq_cross(&self, a: TyId, other: &Store, b: TyId) -> bool {
        let mut pending = vec![(a, b)];
        let mut seen = std::collections::HashSet::new();
        while let Some((left_id, right_id)) = pending.pop() {
            if !seen.insert((left_id.raw(), right_id.raw())) {
                continue;
            }
            let (Some(left), Some(right)) = (self.types.get(left_id), other.types.get(right_id))
            else {
                return false;
            };
            if left.hash != right.hash {
                return false;
            }
            match (&left.kind, &right.kind) {
                (TyKind::Prim(x), TyKind::Prim(y)) => {
                    if x != y {
                        return false;
                    }
                }
                (
                    TyKind::Ref {
                        pointee: pa,
                        mutable: ma,
                    },
                    TyKind::Ref {
                        pointee: pb,
                        mutable: mb,
                    },
                ) => {
                    if ma != mb {
                        return false;
                    }
                    pending.push((*pa, *pb));
                }
                (TyKind::Adt { def: da, args: aa }, TyKind::Adt { def: db, args: ab })
                | (TyKind::FnDef { def: da, args: aa }, TyKind::FnDef { def: db, args: ab })
                | (
                    TyKind::Projection { def: da, args: aa },
                    TyKind::Projection { def: db, args: ab },
                ) => {
                    if !self.def_eq_cross(*da, other, *db) {
                        return false;
                    }
                    if !self.push_args_cross(*aa, other, *ab, &mut pending) {
                        return false;
                    }
                }
                (TyKind::Tuple(aa), TyKind::Tuple(ab)) => {
                    if !self.push_args_cross(*aa, other, *ab, &mut pending) {
                        return false;
                    }
                }
                (TyKind::Slice(ia), TyKind::Slice(ib)) => pending.push((*ia, *ib)),
                (TyKind::Param { index: ia, def: da }, TyKind::Param { index: ib, def: db }) => {
                    if ia != ib || !self.def_eq_cross(*da, other, *db) {
                        return false;
                    }
                }
                _ => return false,
            }
        }
        true
    }

    fn push_args_cross(
        &self,
        a: ArgsId,
        other: &Store,
        b: ArgsId,
        pending: &mut Vec<(TyId, TyId)>,
    ) -> bool {
        let left = self.args(a);
        let right = other.args(b);
        if left.len() != right.len() {
            return false;
        }
        for (&x, &y) in left.iter().zip(right) {
            pending.push((x, y));
        }
        true
    }

    fn def_eq_cross(&self, a: DefId, other: &Store, b: DefId) -> bool {
        match (self.defs.get(a), other.defs.get(b)) {
            (Some(x), Some(y)) => x.path_hash == y.path_hash,
            _ => false,
        }
    }
}

impl Default for Store {
    fn default() -> Self {
        Self::new()
    }
}
