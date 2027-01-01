//! Per-item code generation, and the backend boundary.
//!
//! The measured shape: **one module, one `LLVMContext`, one object per item, and
//! both disposed before the next item is read.** `experiments/codegen-feed` prices
//! the arms on the same bundles — feed 0.2092 MiB per 1,000 items with a reused
//! context, 0.0330 with a fresh one, batch 6.021 (28.8x and 182x), and
//! `experiments/pipeline` joins it to the front half in one process: 145.297 MiB at
//! 1,000,000 lines with a fresh context per item against 171.391 with one reused,
//! while the batch arm is 242.133. One module is 24.6 MiB over an empty context
//! (52.6 against 28.0 at 100k), which is why a whole-CGU module is not an option.
//!
//! What the real backend must do differently from the prototype is the work this
//! crate exists for: the prototype built its IR from bundle rows, and this one
//! builds it from `MirBody` — real types, real terminators, real calls. Nothing
//! about the feeding shape changes; the IR's provenance does.
//!
//! ## What this backend is, exactly
//!
//! It emits **LLVM IR text, one module per item, in a module of its own**, and
//! hands each module to the system's LLVM IR assembler (`llc`, or `clang -x ir`)
//! as a child process — the same child shape the link step already has. LLVM
//! verifies and lowers every module, so an invalid module fails the build with the
//! assembler's own diagnostic instead of emitting an object nobody checked.
//!
//! What that buys: no `llvm-sys` build dependency, so `cargo test` is green on a
//! machine with no LLVM development headers, which is the property
//! `docs/busty-compiler-architecture.md` §11 chose as a feature. What it costs:
//! the IR crosses a pipe as text, and the item's context lives in the assembler
//! rather than in a `ContextGuard` of our own. `ContextPool` still enforces the
//! one-context-at-a-time rule here, because the module text *is* this backend's
//! context: it is built, handed over, and dropped before the next item starts.
//!
//! ## The IR this backend generates
//!
//! Every `alloca` is in the function's entry block — each local's, and every slot a
//! statement needs for itself, so one copy serves every turn of an enclosing loop —
//! and every MIR block is an LLVM block; a call's arguments are the callee's own parameter types, and a
//! `println!` is a `printf` call with one specifier per argument, chosen from the
//! argument's width and signedness (the type checker built that format). One
//! symbol is exported — `main` — and every other item is a plain external symbol
//! named from the crate's artifact stem and the item's def id, because a call
//! between items crosses objects: an `internal` symbol cannot be linked across the
//! object files this backend writes one per item.

use std::path::{Path, PathBuf};
use std::process::Command;

use busty_diag::{Code, Diags};
use busty_mir::{Callee, IntMethod, Local, MirBody, Operand, Place, Projection, Rvalue, Statement, Terminator};
use busty_mono::Instance;
use busty_span::Span;
use busty_store::{AdtLayout, DefId, ElemTy, FloatTy, FnSig, IntTy, Intrinsic, Ty};
use busty_syntax::{BinOp, UnOp};

mod btree;
mod hashmap;
mod irwrite;
mod list;
mod os;
mod vecdeque;
pub mod native;
mod text;
pub use native::NativeBackend;

/// The persistent assembler helper: IPC framing and the parent side, under the
/// optional `llvm` feature.
#[cfg(feature = "llvm")]
pub mod helper;

/// A `(DefId, V)` table with the same semantics as [`busty_resolve::Table`]:
/// the first row for a def wins. Codegen asks these questions per call, per
/// field and per local, so a linear scan of the crate's whole table per
/// question is quadratic in the crate size — on `tier:100k` it was the item
/// pass's dominant cost. The driver builds each index once, beside the table
/// it replaces, and the rows it holds are the same rows.
pub struct ByDef<V> {
    rows: Vec<(DefId, V)>,
    at: std::collections::HashMap<DefId, u32>,
}

impl<V> ByDef<V> {
    pub fn new() -> Self {
        ByDef { rows: Vec::new(), at: std::collections::HashMap::new() }
    }

    pub fn push(&mut self, def: DefId, value: V) {
        self.at.entry(def).or_insert(self.rows.len() as u32);
        self.rows.push((def, value));
    }

    pub fn get(&self, def: DefId) -> Option<&V> {
        self.at.get(&def).map(|at| &self.rows[*at as usize].1)
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn shrink_to_fit(&mut self) {
        self.rows.shrink_to_fit();
        self.at.shrink_to_fit();
    }

    pub fn clear(&mut self) {
        self.rows.clear();
        self.rows.shrink_to_fit();
        self.at.clear();
        self.at.shrink_to_fit();
    }

    pub fn iter(&self) -> std::slice::Iter<'_, (DefId, V)> {
        self.rows.iter()
    }
}

impl<V> Default for ByDef<V> {
    fn default() -> Self {
        ByDef::new()
    }
}

impl<V> FromIterator<(DefId, V)> for ByDef<V> {
    fn from_iter<T: IntoIterator<Item = (DefId, V)>>(iter: T) -> Self {
        let mut table = ByDef::new();
        for (def, value) in iter {
            table.push(def, value);
        }
        table
    }
}

impl<'a, V> IntoIterator for &'a ByDef<V> {
    type Item = &'a (DefId, V);
    type IntoIter = std::slice::Iter<'a, (DefId, V)>;

    fn into_iter(self) -> Self::IntoIter {
        self.rows.iter()
    }
}

/// One item's worth of work: the body, the instantiations it needs, and the
/// crate's signatures (a call declares its callee, and a declaration is a type).
pub struct CodegenItem<'a> {
    pub def: DefId,
    pub def_name: &'a str,
    pub symbol: &'a str,
    pub mir: &'a MirBody,
    pub instances: &'a [Instance],
    pub sigs: &'a busty_resolve::Table<FnSig>,
    /// Every ADT's layout, keyed by def. A struct's LLVM type *is* this layout, so
    /// the module and the type checker cannot disagree about where a field is.
    pub layouts: &'a busty_resolve::Table<AdtLayout>,
    /// Every tuple type's elements, by [`Ty::Tuple`]'s row: a tuple has no def, so
    /// its layout and its field types are read from this table instead.
    pub tuples: &'a [Box<[Ty]>],
    /// Every closure, by [`busty_store::Ty::Closure`]'s index: the shim a value
    /// points at and the environment it carries.
    pub closures: &'a [busty_store::ClosureRow],
    /// The pointee of every captured address, by [`busty_store::Ty::Ptr`]'s index.
    pub pointees: &'a [Ty],
    /// Every `fn(..) -> ..` signature, by [`busty_store::Ty::FnPtr`]'s index. A
    /// dispatch through a vtable names its own signature this way too: the table
    /// holds addresses, and the type each one is called at is not written in it.
    pub fn_ptrs: &'a [busty_store::FnSig],
    /// Every vtable the crate's bodies build, by the row a `MakeDyn` names. Only
    /// the rows this module's body builds are emitted here; a module that drops an
    /// object loads slot 0 out of the value's own second word.
    pub vtables: &'a [busty_store::VTableRow],
    /// Every trait object's positional type arguments, by the row a `Ty::Dyn`
    /// carries: an object of a generic trait is a type of its own per
    /// instantiation.
    pub dyn_args: &'a [Box<[Ty]>],
    /// The prefix every symbol of this crate carries, which is what an address
    /// taken here is spelled with.
    pub prefix: &'a str,
    /// The standard library primitives this crate's calls reach, by def and by the
    /// name the prelude gave them: a call to one of these is emitted as the
    /// instructions it names rather than as a call.
    pub intrinsics: &'a ByDef<String>,
    /// The standard library types the crate names, so a smart pointer's word can be
    /// told from an ordinary struct's.
    pub builtin: &'a ByDef<busty_store::BuiltinAdt>,
    /// Every type's `Drop::drop` method, keyed by the ADT def: the body drop glue
    /// calls before it releases a value's fields.
    pub drops: &'a ByDef<DefId>,
    /// The defs this crate names from a dependency, and the symbol that
    /// dependency exported each under. A symbol cannot be derived here: it was
    /// chosen when the dependency was compiled, from that crate's own def ids.
    pub externs: &'a ByDef<String>,
    /// Every `extern "C"` declaration in this crate, by def. A callee here is
    /// another object's function, so the `declare` beside its call names the C
    /// calling convention — the fact the native encoder reads to emit a SysV call
    /// rather than one this compiler's own convention would pass the wrong
    /// registers for.
    pub c_abi: &'a ByDef<()>,
    /// Every `static` with storage, by the row a body's global local names: the
    /// declared type and the value the initialiser folded to. A static is one
    /// place for the program, so each body that names it emits the same
    /// `linkonce_odr` global and the linker keeps one.
    pub globals: &'a [busty_store::Global],
    /// The instantiations the crate built, by the def each one became: the type
    /// arguments a `size_of`/`align_of`/`BTreeEntry` emitter needs. A crate
    /// intrinsic is emitted at its call site, so the size of a `T` is not a number
    /// a signature can carry — `size_of::<[u8; 24]>` and `size_of::<u8>` have the
    /// same shape — and the resolver's row for the instantiation is where the type
    /// is written down. It is the resolver's own table rather than an index built
    /// beside it: a second `ByDef<Vec<Ty>>` was one allocation per ADT instance to
    /// restate arguments this table already holds.
    pub instance_args: &'a busty_resolve::Instances,
    /// Every struct, enum and trait def's crate-qualified path, as rustc's
    /// `type_name` spells one: `core::option::Option`, `alloc::rc::Rc`,
    /// `clap_builder::builder::value_parser::PossibleValue`. A path is a fact only
    /// resolution holds — a def row carries its own name and its parent module,
    /// never the chain of names above it — so the driver resolves each one and the
    /// backend reads it here. Nothing else in this crate wants a path: every
    /// other place a type is named says `core::option::Option` through a builtin
    /// kind or not at all.
    pub type_names: &'a ByDef<String>,
}

impl<'a> CodegenItem<'a> {
    fn sig(&self, def: DefId) -> Option<&FnSig> {
        self.sigs.get(def)
    }

    /// The type arguments an instantiation was built with, when the def is one.
    fn instance_types(&self, def: DefId) -> Option<&[Ty]> {
        self.instance_args.get(def).map(|row| row.args.as_ref())
    }

    /// The template an instantiation was built from, when the def is one: the
    /// generic item whose arguments `instance_types` holds. `TypeId` reads it to
    /// fold a concrete application to a number that does not depend on the
    /// instantiation's own, crate-local def id.
    fn instance_template(&self, def: DefId) -> Option<DefId> {
        self.instance_args.get(def).map(|row| row.template)
    }

    /// The intrinsic name a callee was declared with, when it is one.
    fn intrinsic(&self, def: DefId) -> Option<&str> {
        self.intrinsics.get(def).map(|name| name.as_str())
    }

    /// What standard library type a def is, if it is one.
    fn builtin_kind(&self, def: DefId) -> Option<busty_store::BuiltinKind> {
        self.builtin.get(def).map(|row| row.kind)
    }

    fn builtin_row(&self, def: DefId) -> Option<&busty_store::BuiltinAdt> {
        self.builtin.get(def)
    }

    /// The linker symbol for a def, spelled with the *item's* prefix: what an
    /// address taken here is spelled with.
    fn symbol_at(&self, def: DefId) -> String {
        symbol_of_with(self.prefix, self.externs, def)
    }

    fn layout(&self, def: DefId) -> Option<&AdtLayout> {
        self.layouts.get(def)
    }

    /// The LLVM type of one of this compiler's types. A zero-sized struct has no
    /// LLVM type — rustc's backend gives a ZST none either — so it is `void` and
    /// no instruction touches it.
    fn llvm(&self, ty: Ty) -> String {
        // The arms live in `irwrite::ty`, which appends them into a buffer: this
        // call is 250+ times an item, and a `format!` per type made it 224 M
        // instructions of the `tier:10k` item pass, 7% of it. Where the text is
        // only tested (`llvm(ty) == "void"`) or only appended, the caller uses
        // `irwrite::is_void`/`irwrite::ty` and no `String` exists at all.
        let mut out = String::with_capacity(16);
        irwrite::ty(&mut out, self, ty);
        out
    }

    /// A value of no bytes where a value has to sit: `void` is allowed only as a
    /// function result, so a struct member, a parameter or an argument of type
    /// `()` is the empty struct `{}`. A `void` reaching any of those three is a
    /// module every assembler rejects, which is why the text of a zero-sized
    /// value and the text of a `()` result are two different questions.
    fn value_llvm(&self, ty: Ty) -> String {
        let mut out = String::with_capacity(16);
        irwrite::value_ty(&mut out, self, ty);
        out
    }

    /// One operand in text — a call argument, an `insertvalue`'s inserted value:
    /// its type beside its value. A value of no bytes has no constant to name, so
    /// it is `{} zeroinitializer` rather than `{} 0`.
    fn operand_llvm(&self, ty: Ty, value: &str) -> String {
        let mut out = String::with_capacity(24);
        if irwrite::is_void(self, ty) {
            out.push_str("{} zeroinitializer");
        } else {
            irwrite::ty(&mut out, self, ty);
            out.push(' ');
            out.push_str(value);
        }
        out
    }

    /// Every function this module takes an address of: a function item used as a
    /// value, and each closure's shim. One walk, two readers — the declarations
    /// name these symbols, and `adt_defs` names the types those declarations
    /// mention, so a signature reached only by an address still gets its struct
    /// defined here. That second reader is why `fn f(_: __m128i)` passed as a
    /// `fn(..)` value used to emit `%adt` as an argument type with no definition:
    /// the walk that declares the symbol did not feed the walk that declares the
    /// types.
    fn addressed_defs(&self) -> Result<Vec<DefId>, String> {
        let mut addressed: Vec<DefId> = Vec::new();
        // A function whose address is written into a `static`'s initialiser is
        // addressed too, and by nothing else: `AtomicPtr::new(detect as Fn)` names
        // `detect` once, in data, so a walk over the instructions alone never sees
        // it and the declaration is emitted with no definition behind it — which the
        // text arm's assembler reports as `use of undefined value` and the native
        // encoder hides, because it resolves symbols at link time.
        for global in self.globals {
            addressed_of_const(&global.value, &mut addressed);
        }
        for block in &self.mir.blocks {
            for statement in &block.statements {
                let rvalue = match statement {
                    // A table created over a key of this crate's own type holds the
                    // comparator its derive wrote, which the runtime calls.
                    Statement::Assign(_, Rvalue::BTreeNew { cmp: Some(cmp), .. }) => {
                        addressed.push(*cmp);
                        continue;
                    }
                    Statement::Assign(_, rvalue) => rvalue,
                    Statement::Store { value, .. }
                    | Statement::StoreIndex { value, .. }
                    | Statement::Push { value, .. } => {
                        if let Operand::FnAddr(def) = value {
                            addressed.push(*def);
                        }
                        continue;
                    }
                    // A sort over a type of this crate calls the comparator its
                    // derive wrote, and the call is the module's own text rather
                    // than a `Callee` — so the address it names is taken here,
                    // where every other address this module names is collected.
                    Statement::VecSort { cmp: Some(cmp), .. } => {
                        addressed.push(*cmp);
                        continue;
                    }
                    Statement::VecExtend { .. } | Statement::VecSort { .. } => continue,
                    Statement::Reserve { additional, .. } => {
                        if let Operand::FnAddr(def) = additional {
                            addressed.push(*def);
                        }
                        continue;
                    }
                    Statement::Swap { i, j, .. } => {
                        if let Operand::FnAddr(def) = i {
                            addressed.push(*def);
                        }
                        if let Operand::FnAddr(def) = j {
                            addressed.push(*def);
                        }
                        continue;
                    }
                    Statement::Insert { index, value, .. } => {
                        if let Operand::FnAddr(def) = index {
                            addressed.push(*def);
                        }
                        if let Operand::FnAddr(def) = value {
                            addressed.push(*def);
                        }
                        continue;
                    }
                    Statement::Truncate { len, .. } => {
                        if let Operand::FnAddr(def) = len {
                            addressed.push(*def);
                        }
                        continue;
                    }
                    Statement::Dedup { .. } => continue,
                    Statement::VecDrain { .. } => continue,
                    Statement::ElementMove { from, to, .. } => {
                        if let Operand::FnAddr(def) = from {
                            addressed.push(*def);
                        }
                        if let Operand::FnAddr(def) = to {
                            addressed.push(*def);
                        }
                        continue;
                    }
                    Statement::ElementDrop { index, .. } => {
                        if let Operand::FnAddr(def) = index {
                            addressed.push(*def);
                        }
                        continue;
                    }
                    Statement::SetVecLen { value, .. } => {
                        if let Operand::FnAddr(def) = value {
                            addressed.push(*def);
                        }
                        continue;
                    }
                    Statement::Clear { .. }
                    | Statement::DropVec { .. }
                    | Statement::DropArray { .. }
                    | Statement::ReleaseVec { .. }
                    | Statement::MoveVec { .. }
                    | Statement::Drop(_)
                    | Statement::Inert(_)
                    | Statement::FreeBox(_) => continue,
                };
                let operands: Vec<&Operand> = match rvalue {
                    Rvalue::Use(operand)
                    | Rvalue::ClosureFnPtr(operand)
                    | Rvalue::Unary(_, operand)
                    | Rvalue::Heap(operand)
                    | Rvalue::BoxSliceFrom(operand)
                    | Rvalue::BoxUnsize { value: operand, .. }
                    | Rvalue::VecFromSlice(operand)
                    | Rvalue::BorrowedElems(operand)
                    | Rvalue::MakeDyn { value: operand, .. } => vec![operand],
                    Rvalue::CStrBox(_) | Rvalue::StrBox(_) | Rvalue::VecBox(_) | Rvalue::StrIntoBytes(_) | Rvalue::CStrRef(_) | Rvalue::CStrBytes(_) | Rvalue::AssocConst { .. } | Rvalue::AssocFn { .. } => Vec::new(),
                    Rvalue::Binary(_, left, right) => vec![left, right],
                    // An address can also be a call's argument, which is how a
                    // function item is passed to a `fn(..)` parameter.
                    Rvalue::Call { args, callee } => {
                        let mut all: Vec<&Operand> = args.iter().collect();
                        match callee {
                            Callee::Ptr(operand) | Callee::Closure(operand) => all.push(operand),
                            Callee::Println(_)
                            | Callee::Panic(_)
                            | Callee::PanicFrame
                            | Callee::PanicNote
                            | Callee::Func(_)
                            | Callee::Intrinsic(_)
                            | Callee::Vtable { .. }
                            | Callee::Bound { .. } => {}
                        }
                        all
                    }
                    Rvalue::Aggregate { fields, .. } => fields.iter().collect(),
                    Rvalue::Index { index, .. } | Rvalue::ElementRef { index, .. } | Rvalue::ElementLen { index, .. } => vec![index],
                    Rvalue::SliceRange { start, end, .. } => vec![start, end],
                    Rvalue::SliceDataPtr(operand) => vec![operand],
                    Rvalue::ArrayLiteral(elements) => elements.iter().collect(),
                    Rvalue::ArrayRepeat { value, .. } => vec![value],
                    Rvalue::VecWithCapacity { cap, .. } => vec![cap],
                    Rvalue::StringWithCapacity(cap) => vec![cap],
                    Rvalue::OptionTag { .. } | Rvalue::OptionPayload(_) => Vec::new(),
                    Rvalue::Deref(operand) => vec![operand],
                    Rvalue::Cast { value, .. } => vec![value],
                    Rvalue::ElementGet { index, .. } | Rvalue::Remove { index, .. } => vec![index],
                    Rvalue::StrCharStep { at, .. } => vec![at],
                    Rvalue::StringFrom(operand) | Rvalue::StrPush { value: operand, .. } | Rvalue::CharPush { value: operand, .. } => vec![operand],
                    Rvalue::StrInsert { at, value, .. } => vec![at, value],
                    Rvalue::StrRemove { at, .. } => vec![at],
                    Rvalue::StrTruncate { len, .. } => vec![len],
                    Rvalue::StrReplaceRange { start, end, value, .. } => vec![start, end, value],
                    Rvalue::UnwrapOr { value, default } => vec![value, default],
                    Rvalue::IntMethod { value, arg, arg2, .. } => match (arg, arg2) {
                        (Some(arg), Some(arg2)) => vec![value, arg, arg2],
                        (Some(arg), None) | (None, Some(arg)) => vec![value, arg],
                        (None, None) => vec![value],
                    },
                    Rvalue::PtrOffset { value, count } => vec![value, count],
                    Rvalue::PtrCopy { src, dst, count, .. } => vec![src, dst, count],
                    Rvalue::PtrWriteBytes { dst, value, count } => vec![dst, value, count],
                    Rvalue::ElemEq { left, right, .. } => vec![left, right],
                    Rvalue::OptionSome(value) => vec![value],
                    Rvalue::OptionUnwrapOr { option, default } => vec![option, default],
                    Rvalue::FloatMethod { value, .. } | Rvalue::FloatFromBits { value, .. } => vec![value],
                    Rvalue::StrReplace { base, from, to } => vec![base, from, to],
                    Rvalue::StrAsciiCase { base, .. } => vec![base],
                    Rvalue::StrRepeat { base, count } => vec![base, count],
                    Rvalue::StrFind { base, pat, .. } => vec![base, pat],
                    Rvalue::StrJoin { sep, .. } => vec![sep],
                    Rvalue::VecEq { .. } | Rvalue::VecOrd { .. } => Vec::new(),
                    Rvalue::StrToString(operand) | Rvalue::CowView(operand) | Rvalue::StrTrim { base: operand, .. } | Rvalue::CowIntoOwned(operand) => vec![operand],
                    Rvalue::StrTest { base, pat, .. } => vec![base, pat],
                    Rvalue::StrTestBy { base, pred, .. } => vec![base, pred],
                    Rvalue::BTreeInsert { key, value, .. } => vec![key, value],
                    Rvalue::BTreeGet { key, .. } | Rvalue::BTreeContains { key, .. } | Rvalue::BTreeRemove { key, .. } | Rvalue::BTreeEntryNew { key, .. } => vec![key],
                    Rvalue::BTreeOrInsert { entry, value } => vec![entry, value],
                    Rvalue::BTreeEntryPresent { entry } | Rvalue::BTreeEntryIntoMut { entry } | Rvalue::BTreeEntryValue { entry, .. } => vec![entry],
                    Rvalue::BTreeEntryInsert { entry, value } => vec![entry, value],
                    Rvalue::BTreeEntryRemove { entry } => vec![entry],
                    Rvalue::BTreeEntryRemoveEntry { entry } => vec![entry],
                    Rvalue::BTreeSetInsert { elem, .. }
                    | Rvalue::BTreeSetContains { elem, .. }
                    | Rvalue::BTreeSetRemove { elem, .. } => vec![elem],
                    Rvalue::CatchUnwind { callee, .. } => vec![callee],
                    Rvalue::Read(_)
                    | Rvalue::Borrow(_)
                    | Rvalue::Discriminant(_)
                    | Rvalue::Len(_)
                    | Rvalue::MakeSlice { .. }
                    | Rvalue::MakeStr(_)
                    | Rvalue::StrLit { .. }
                    | Rvalue::BytesLit { .. }
                    | Rvalue::ConstLit { .. }
                    | Rvalue::VecNew { .. }
                    | Rvalue::Capacity(_)
                    | Rvalue::Pop(_)
                    | Rvalue::PopFront(_)
                    | Rvalue::Closure { .. }
                    | Rvalue::StringNew
                    | Rvalue::StringView(_)
                    | Rvalue::BTreeNew { .. }
                    | Rvalue::BTreeWalkNew { .. }
                    | Rvalue::BTreeLen(_)
                    | Rvalue::BTreeNext { .. }
                    | Rvalue::BTreeClear(_)
                    | Rvalue::BTreeAppend { .. }
                    | Rvalue::ListStep { .. }
                    | Rvalue::ListPop { .. }
                    | Rvalue::ListClear { .. }
                    | Rvalue::OptionAsRef(_)
                    | Rvalue::OptionNone { .. } => Vec::new(),
                };
                for operand in operands {
                    if let Operand::FnAddr(def) = operand {
                        addressed.push(*def);
                    }
                }
                match rvalue {
                    Rvalue::Closure { id, .. } => match self.closures.get(*id as usize) {
                        Some(row) => addressed.push(row.shim),
                        None => return Err(format!("a closure value of row {id}, which is not declared")),
                    },
                    _ => {}
                }
            }
            // A body can *be* the address: `fn pick() -> fn(i32) -> i32 { double }`
            // returns the function item's own symbol in its `ret`, with no
            // statement in between. Nothing else in a body names a symbol outside
            // a statement — a branch and a switch carry places, not operands — so
            // the terminator is the one operand site left to read.
            if let Some(Terminator::Return(Some(item))) = &block.terminator {
                if let Operand::FnAddr(def) = item {
                    addressed.push(*def);
                }
            }
        }
        Ok(addressed)
    }

    /// Every ADT this module names, dependencies first, so a struct's definition
    /// precedes the definition that embeds it. A ZST has no definition: nothing in
    /// the module names it.
    fn adt_defs(&self) -> Vec<DefId> {
        let mut order: Vec<DefId> = Vec::new();
        // The function's own return type is named by its `define` line, and a body
        // that never returns holds no value of it: `fn f() -> Pair<T> { loop {} }`
        // is such a body, and so is every prelude stub.
        self.collect_adts(self.mir.ret, &mut order);
        for ty in &self.mir.locals {
            self.collect_adts(*ty, &mut order);
        }
        // A vtable's entries are declared in this module, and each declaration
        // names its own parameter and return types: a table for a type whose
        // method returns a `fmt::Result` names that enum here and nowhere else.
        for row in used_vtables(self) {
            let Some(table) = self.vtables.get(row as usize) else { continue };
            self.collect_adts(table.concrete, &mut order);
            for method in &table.methods {
                let Some(sig) = self.sig(*method) else { continue };
                for ty in &sig.params {
                    self.collect_adts(*ty, &mut order);
                }
                self.collect_adts(sig.ret, &mut order);
            }
        }
        // A symbol this module only takes the address of is declared with its real
        // signature, so the types in that signature are named here even though no
        // body in this module passes them.
        for def in self.addressed_defs().unwrap_or_default() {
            let Some(sig) = self.sig(def) else { continue };
            for ty in &sig.params {
                self.collect_adts(*ty, &mut order);
            }
            self.collect_adts(sig.ret, &mut order);
        }
        // A callee's declaration names its own parameter and return types, and a
        // generic instantiation is a type this module may only meet there: a
        // method called with a by-value receiver names a struct no local of this
        // body holds.
        for block in &self.mir.blocks {
            for statement in &block.statements {
                let Statement::Assign(_, Rvalue::Call { callee: Callee::Func(def), .. }) = statement else { continue };
                let Some(sig) = self.sig(*def) else { continue };
                for ty in &sig.params {
                    self.collect_adts(*ty, &mut order);
                }
                self.collect_adts(sig.ret, &mut order);
            }
        }
        order
    }

    fn collect_adts(&self, ty: Ty, order: &mut Vec<DefId>) {
        let mut seen = Vec::new();
        self.collect_adts_into(ty, order, &mut seen);
    }

    /// The walk itself. `seen` holds every def this walk has entered, not only the
    /// ones it has finished: a type that reaches itself through its own box
    /// (`struct S { next: Box<S> }`) is a legal layout, and the type graph it
    /// makes is cyclic — the marker is what ends the walk.
    fn collect_adts_into(&self, ty: Ty, order: &mut Vec<DefId>, seen: &mut Vec<DefId>) {
        // A captured address's pointee is named by the module too: it is a struct
        // the environment field points at. So is a box's: every field read
        // through it is a `getelementptr` into a type this module declares. And so
        // is a written `&T`'s: a body whose only sight of `S` is a `&&S`
        // parameter has no local of `S` at all, and the walk that reads
        // `(**p).b` names `%adtS` in its `getelementptr` all the same — a module
        // that leaves the type out gives every index a stride of zero, so every
        // field read answers the first one.
        if let Ty::Ptr(pointee) | Ty::Box(pointee) | Ty::RefTo { pointee, .. } = ty {
            if let Some(target) = self.pointees.get(pointee as usize).copied() {
                self.collect_adts_into(target, order, seen);
            }
            return;
        }
        // A reference names its pointee's type in every `getelementptr` through it,
        // so the pointee is a type this module names even though no local holds one.
        // An array's element is named the same way, by the `getelementptr` that
        // walks it.
        // A tuple names every element's type: each field read through it is a
        // `getelementptr` into a type this module declares.
        if let Ty::Tuple(row) = ty {
            if let Some(elements) = self.tuples.get(row as usize) {
                for element in elements.iter() {
                    self.collect_adts_into(*element, order, seen);
                }
            }
            return;
        }
        let ty = match ty {
            Ty::Ref { def, .. } => Ty::Adt(def),
            // `get` answers `Option<&T>` and the `getelementptr` that names the
            // element is an index over `T`: a body that only ever reads through
            // one never names `T` any other way, and a module without `%adtT`
            // is a `getelementptr` whose stride the encoder reads as zero — every
            // index addressed the first element.
            //
            // The element is a type in its own right, not only an adt: a tuple
            // element's members are written into the module inline, and the adt
            // they hold is named nowhere else either — `(*t).0.b` on a
            // `t: &(S, u8)` is such a read.
            //
            // A raw pointer is the same question with no reference in it: a field
            // read through `*p` names the pointee in its `getelementptr`, so a body
            // whose only sight of an aggregate is `p: *const S` names `%adtS` and
            // nothing else does. Left out of this walk, the module named a type it
            // did not declare — which LLVM reads as an opaque struct and rejects
            // (`base element of getelementptr must be sized`), while the native
            // encoder sized it as no bytes at all and answered every field at
            // offset zero.
            Ty::RawPtr { elem, .. }
            | Ty::Array { elem, .. }
            | Ty::Slice { elem, .. }
            | Ty::Vec { elem }
            | Ty::Option { elem }
            | Ty::BoxSlice { elem }
            | Ty::OptRef { elem, .. }
            | Ty::PrimRef { elem, .. } => {
                self.collect_adts_into(elem_ty(self, elem), order, seen);
                return;
            }
            other => other,
        };
        let Ty::Adt(def) = ty else { return };
        if order.contains(&def) || seen.contains(&def) {
            return;
        }
        seen.push(def);
        let Some(layout) = self.layout(def) else { return };
        for member in layout.members(self.layouts, self.tuples, self.pointees) {
            self.collect_adts_into(member, order, seen);
        }
        if layout.is_zst() {
            // A zero-sized type declares no `%adt` — `void` is its whole LLVM
            // spelling — but its destructor is still a function this module calls,
            // and a scope guard (`struct Guard;` with a `Drop` impl) is exactly
            // that shape. So the walk records one whose release it defines, and
            // stops here rather than in the rows above.
            if needs_glue(self, Ty::Adt(def)) {
                order.push(def);
            }
            return;
        }
        // A `LinkedList`'s element is not one of its members — the value is three
        // words (head, tail, len) — but it is a type this module names all the same:
        // the slot a pop or a drain releases through is an `alloca` of it, and the
        // element's glue is defined here beside the list's. A module that skipped it
        // assembles under the native encoder, which needs only the width, and is
        // rejected by clang as an `alloca` of a type the module never defines.
        if self.builtin_kind(def) == Some(busty_store::BuiltinKind::LinkedList) {
            if let Some(elem) = self.builtin_row(def).and_then(|row| row.args.first().copied()) {
                self.collect_adts_into(elem, order, seen);
            }
        }
        order.push(def);
    }
}

/// Whether a type is one monomorphisation was supposed to have replaced.
fn is_open(ty: Ty, pointees: &[Ty]) -> bool {
    match ty {
        Ty::Param(_)
        | Ty::ParamRef { .. }
        | Ty::App(_)
        | Ty::AppRef { .. }
        | Ty::GenVar(_)
        | Ty::GenRef { .. }
        | Ty::IntVar(_)
        | Ty::FloatVar(_)
        // An associated type is replaced by the binding an `impl` gave it, at the
        // instantiation that makes its self type concrete. One still here is a
        // projection nothing settled, and `llvm`'s fallback for an open type would
        // emit `i32` for it rather than say so.
        | Ty::Assoc(_)
        | Ty::AssocRef { .. }
        | Ty::ArrayParam { .. }
        | Ty::Const(_)
        | Ty::ConstParam(_) => true,
        // An array whose element the checker left open has no length-by-element
        // to emit: it would be an `[4 x i32]` the array's own type never named.
        Ty::Array { elem, .. } | Ty::Slice { elem, .. } | Ty::Vec { elem } | Ty::Option { elem } | Ty::BoxSlice { elem } => {
            elem.is_open()
        }
        // A `Box` or an address of an open pointee is a word pointing at a type
        // nothing replaced: the pointee is what has to be settled, not the word.
        Ty::Box(pointee) | Ty::Ptr(pointee) => pointees
            .get(pointee as usize)
            .is_some_and(|target| is_open(*target, pointees)),
        _ => false,
    }
}

/// One emitted object file's bytes.
pub struct Object {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// The seam the LLVM backend sits behind. A build without an assembler still
/// compiles the whole compiler: the driver runs the same phases and this trait
/// refuses, with a code and a reason, at the point codegen would have run.
pub trait Backend {
    /// Build, verify, optimise and emit one item, then dispose its module and
    /// context. The contract is that nothing of this item is resident after the
    /// call returns — that is what the feed's measured slope is a statement about.
    fn codegen_item(&mut self, item: CodegenItem<'_>) -> Result<Object, String>;

    /// Strings the linker needs from this backend (LLVM's runtime flavour).
    fn name(&self) -> &'static str;
}

/// The default backend when no LLVM is configured: it refuses by name.
pub struct RefuseBackend;

impl Backend for RefuseBackend {
    fn codegen_item(&mut self, _item: CodegenItem<'_>) -> Result<Object, String> {
        Err("no LLVM backend is configured in this build".to_owned())
    }

    fn name(&self) -> &'static str {
        "refuse"
    }
}

/// Codegen one item, reporting a refusal as a diagnostic.
/// The prefix a lowering error carries when the program is one this backend
/// declines to lay out — a frame no stack can hold, say — rather than one it broke
/// on. A prefixed error is reported as the build's refusal code (`BUSTY002`), which
/// a build system reads as "declined"; every other lowering error stays an internal
/// invariant (`BUSTY001`), which it reads as a bug in this compiler.
pub const CODEGEN_REFUSAL: &str = "refused: ";

pub fn codegen_item(
    backend: &mut dyn Backend,
    item: CodegenItem<'_>,
    span: Span,
    diags: &mut Diags,
) -> Option<Object> {
    let def = item.def;
    match backend.codegen_item(item) {
        Ok(object) => Some(object),
        Err(reason) => {
            match reason.strip_prefix(CODEGEN_REFUSAL) {
                Some(what) => diags.error(Code::UNSUPPORTED, span, what.to_owned()),
                // Reached only by a backend failure that does not carry the
                // `refused: ` prefix, which is a backend defect rather than a
                // construct: every refusal a program can provoke is classified
                // above. Kept so an unclassified failure cannot pass as a build.
                None => diags.error(
                    Code::NOT_BUILT,
                    span,
                    format!("code generation for def {def} is not possible in this build (backend: {}): {reason}",
                            backend.name()),
                ),
            }
            None
        }
    }
}

/// The linker symbol for one item: derived from the crate's artifact stem and the
/// item's own def, never from its Rust name. `fn puts()` redefined libc's, a
/// non-ASCII identifier is not an LLVM identifier, and a Rust name's meaning is
/// not a linker's business.
pub fn item_symbol(prefix: &str, def: DefId) -> String {
    format!("{prefix}_{def}")
}

/// Empty tables for a codegen context with no resolver behind it: the test
/// module builds the shape an item is lowered through, and nothing else does.
#[cfg(test)]
static EMPTY_SIGS: std::sync::OnceLock<busty_resolve::Table<FnSig>> = std::sync::OnceLock::new();
#[cfg(test)]
static EMPTY_LAYOUTS: std::sync::OnceLock<busty_resolve::Table<AdtLayout>> = std::sync::OnceLock::new();

#[cfg(test)]
fn empty_sigs() -> &'static busty_resolve::Table<FnSig> {
    EMPTY_SIGS.get_or_init(busty_resolve::Table::new)
}

/// No `extern "C"` declaration: a test body calls nothing across the C ABI.
#[cfg(test)]
fn empty_c_abi() -> &'static ByDef<()> {
    static ONCE: std::sync::OnceLock<ByDef<()>> = std::sync::OnceLock::new();
    ONCE.get_or_init(ByDef::new)
}

#[cfg(test)]
fn empty_strings() -> &'static ByDef<String> {
    static ONCE: std::sync::OnceLock<ByDef<String>> = std::sync::OnceLock::new();
    ONCE.get_or_init(ByDef::new)
}

#[cfg(test)]
fn empty_builtins() -> &'static ByDef<busty_store::BuiltinAdt> {
    static ONCE: std::sync::OnceLock<ByDef<busty_store::BuiltinAdt>> = std::sync::OnceLock::new();
    ONCE.get_or_init(ByDef::new)
}

#[cfg(test)]
fn empty_drops() -> &'static ByDef<DefId> {
    static ONCE: std::sync::OnceLock<ByDef<DefId>> = std::sync::OnceLock::new();
    ONCE.get_or_init(ByDef::new)
}

#[cfg(test)]
fn empty_instance_args() -> &'static busty_resolve::Instances {
    static ONCE: std::sync::OnceLock<busty_resolve::Instances> = std::sync::OnceLock::new();
    ONCE.get_or_init(busty_resolve::Instances::new)
}

#[cfg(test)]
fn empty_type_names() -> &'static ByDef<String> {
    static ONCE: std::sync::OnceLock<ByDef<String>> = std::sync::OnceLock::new();
    ONCE.get_or_init(ByDef::new)
}

#[cfg(test)]
fn empty_layouts() -> &'static busty_resolve::Table<AdtLayout> {
    EMPTY_LAYOUTS.get_or_init(busty_resolve::Table::new)
}

/// The drop-glue function of one type: `struct S { next: Box<S> }` is a legal
/// layout, so glue that inlined a box's pointee would recurse forever at compile
/// time. Each type that owns something gets a function of its own, and glue
/// crosses to another type with a call.
pub fn glue_symbol(prefix: &str, def: DefId) -> String {
    format!("{prefix}.glue_{def}")
}

/// One aggregate whose drop glue is a function of its own.
///
/// A release has to be resumable — a destructor that panics half way through a
/// vector's elements leaves a tail the unwinder has to finish — and the only place
/// a release cursor can live for the unwinder to read it is a function's own frame.
/// So every aggregate whose release can be interrupted is released by a function
/// that pushes an unwind record, and no aggregate is released inline by a frame
/// that has no record of its own for it. A struct and an enum already have a symbol
/// of their own (their def); a tuple and an array have none, so they take one from
/// their row or their place in the module's worklist.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum GlueShape {
    Adt(DefId),
    Tuple(u32),
    Array { elem: busty_store::ElemTy, len: u64 },
    /// A vector released *behind* another owner — the value inside an `Rc` or an
    /// `Arc`, or a box's pointee. A vector a binding owns is released by the frame
    /// that holds it, with the frame's own record; one behind a counted handle is
    /// released by the handle's glue, and that glue needs a function whose frame
    /// can hold the cursor.
    Vec(busty_store::ElemTy),
}

impl GlueShape {
    /// The symbol this shape's glue is defined and called under. A tuple is keyed
    /// by its row and an array by its place in the worklist: two arrays of the same
    /// element differ only by a length, which is not a symbol character.
    fn symbol(&self, prefix: &str, at: usize) -> String {
        match *self {
            GlueShape::Adt(def) => glue_symbol(prefix, def),
            GlueShape::Tuple(row) => format!("{prefix}.glue_t{row}"),
            GlueShape::Array { .. } => format!("{prefix}.glue_r{at}"),
            GlueShape::Vec(_) => format!("{prefix}.glue_v{at}"),
        }
    }
}

/// The aggregate glues this module emits, and the requests for them.
///
/// A body asks for a tuple's or an array's glue while it is being written, and a
/// glue asks for the glues of the aggregates it holds, so the requests are
/// collected as they arrive and the functions emitted after the body. A shape is
/// emitted once: `struct S { next: Box<S> }` names its own glue through a box, and
/// the second request finds the first.
#[derive(Default)]
struct Glues {
    shapes: Vec<GlueShape>,
    /// How many of `shapes` have their text in `text` already.
    emitted: usize,
    /// The definitions, in emission order, appended after the body.
    text: String,
    /// The entry counts whose record type the module declares. Two glues with four
    /// entries share `%uw.grec4`, and one type name may be defined only once.
    record_types: std::collections::BTreeSet<usize>,
}

impl Glues {
    /// The symbol for one shape, adding it to the worklist the first time it is
    /// asked for.
    fn request(&mut self, shape: GlueShape) -> usize {
        match self.shapes.iter().position(|known| *known == shape) {
            Some(at) => at,
            None => {
                self.shapes.push(shape);
                self.shapes.len() - 1
            }
        }
    }
}

/// Whether releasing a value of this type can be interrupted by a panic: a
/// `Drop::drop` this crate or another wrote, a vector element's glue, the dropper
/// of an owned trait object. A plain `free` and a `malloc` cannot unwind, so a
/// `Vec<i64>` or a `Box<i64>` field cannot either, and a glue whose fields are all
/// of that kind owns no record — the walker has nothing it could resume.
///
/// `seen` is the types already being asked about, so a layout that reaches itself
/// through a box terminates here rather than in a recursion the compiler's own
/// stack would end.
fn release_can_panic(item: &CodegenItem<'_>, ty: Ty, seen: &mut Vec<DefId>) -> bool {
    match ty {
        Ty::Dyn { row, .. } if row.owned() => true,
        // A counted payload's destructor is the table's dropper, a `Drop::drop`
        // this crate did not write: the ask is the object's own.
        Ty::DynPointee { .. } => true,
        // The element's glue runs inside the loop, so an element whose own release
        // can panic can interrupt this one. A `Vec` element is never a `Vec`
        // itself: a vector of vectors is refused.
        Ty::Vec { elem } => {
            let elem = elem_ty(item, elem);
            needs_glue(item, elem) && release_can_panic(item, elem, seen)
        }
        Ty::Box(pointee) => item
            .pointees
            .get(pointee as usize)
            .copied()
            .is_some_and(|pointee| release_can_panic(item, pointee, seen)),
        // A boxed slice's block is one `free`; only an element whose own release
        // could unwind makes the release of the block interruptible, and no
        // construction in this build makes one.
        Ty::BoxSlice { elem } => needs_glue(item, elem_ty(item, elem)) && release_can_panic(item, elem_ty(item, elem), seen),
        Ty::Array { elem, len } => len > 0 && release_can_panic(item, elem_ty(item, elem), seen),
        Ty::Option { elem } => release_can_panic(item, elem_ty(item, elem), seen),
        Ty::Tuple(row) => item
            .tuples
            .get(row as usize)
            .is_some_and(|elements| elements.iter().any(|element| release_can_panic(item, *element, seen))),
        Ty::Adt(def) => {
            // A counted handle releases the value it counts and then its block, so a
            // payload whose destructor panics interrupts the handle's release.
            if matches!(
                item.builtin_kind(def),
                Some(busty_store::BuiltinKind::Arc | busty_store::BuiltinKind::Rc | busty_store::BuiltinKind::Weak)
            ) {
                let value_ty = item.builtin_row(def).and_then(|row| row.args.first().copied()).unwrap_or(Ty::Unit);
                return needs_glue(item, value_ty) && release_can_panic(item, value_ty, seen);
            }
            // The value's own `Drop::drop` is code nobody here can read.
            if drop_method(item, def).is_some() {
                return true;
            }
            if seen.contains(&def) {
                return false;
            }
            // A union releases none of its fields: the bytes hold one value only
            // when the program says so, and the type checker required every field
            // to be `Copy` or `ManuallyDrop` for exactly that reason.
            if item.layout(def).is_some_and(|layout| layout.union) {
                return false;
            }
            seen.push(def);
            let any = item.layout(def).is_some_and(|layout| {
                layout
                    .variants
                    .iter()
                    .flat_map(|variant| variant.fields.iter().copied())
                    .any(|field| needs_glue(item, field) && release_can_panic(item, field, seen))
            });
            seen.pop();
            any
        }
        _ => false,
    }
}

/// Where one vtable's constant sits in a module, by its row. Private, like the
/// glue beside it: two modules that build the same object each emit their own copy
/// of the same table, and neither is visible to the linker's one-definition rule.
pub fn vtable_symbol(prefix: &str, row: u32) -> String {
    format!("{prefix}.vtable_{row}")
}

/// How far into a table the first method sits: slot 0 is the dropper, slot 1 the
/// concrete type's size and slot 2 the value's own destructor — the facts rustc's
/// `DynMetadata` keeps at the front of its table, beside the one a counted handle
/// needs and a box does not: a drop that does not free. A method the resolver
/// numbers from zero is therefore three higher in the table. It is written once
/// here because the table's layout, the dispatch and the drop path all read it.
pub const VTABLE_METHOD_OFFSET: u64 = 3;

/// The dropper a vtable's slot 0 names: it runs the concrete type's glue and then
/// releases the allocation the object owns.
pub fn vtable_drop_symbol(prefix: &str, row: u32) -> String {
    format!("{prefix}.vtdrop_{row}")
}

/// The word a vtable's slot 1 names: the concrete type's size, which is the one
/// fact about a trait object's payload its handle cannot name. A counted handle
/// counts from it — `Arc<dyn Trait>`'s counts sit at the concrete value's size
/// rounded up, and the handle that releases the block never sees that type.
/// rustc keeps the same fact in the same place, its `DynMetadata`'s second word.
pub fn vtable_size_symbol(prefix: &str, row: u32) -> String {
    format!("{prefix}.vsize_{row}")
}

/// The word a vtable's slot 2 names: the concrete type's destructor and nothing
/// else. Slot 0's dropper also frees the object's block, which is what a `Box<dyn
/// Trait>` wants; a counted handle's block is not the object's to free, because
/// its two counts live in it and the last weak handle frees it.
pub fn vtable_drop_value_symbol(prefix: &str, row: u32) -> String {
    format!("{prefix}.vtdropval_{row}")
}

/// The linker symbol for a def, preferring the dependency's own spelling for a
/// def that came from another crate's metadata. That symbol was chosen when the
/// dependency was compiled, from *its* def ids, so it cannot be derived here.
fn symbol_of_with(prefix: &str, externs: &ByDef<String>, def: DefId) -> String {
    match externs.get(def) {
        Some(symbol) => symbol.clone(),
        None => item_symbol(prefix, def),
    }
}

/// One `LLVMContext` per item is what the fresh-context arm measures, and the
/// type is here so the shape is visible in the tree rather than only in prose.
#[derive(Default)]
pub struct ContextPool {
    live: std::cell::Cell<u32>,
}

impl ContextPool {
    /// The invariant the budget is written on: at most one context at a time.
    /// Acquiring a second while one is live is refused — that is the batch arm's
    /// shape, and the fresh-context arm is 26.09 MiB cheaper at 1M lines.
    pub fn acquire(&self) -> Option<ContextGuard<'_>> {
        if self.live.get() != 0 {
            return None;
        }
        self.live.set(1);
        Some(ContextGuard { pool: self })
    }

    pub fn live_contexts(&self) -> u32 {
        self.live.get()
    }
}

pub struct ContextGuard<'a> {
    pool: &'a ContextPool,
}

impl Drop for ContextGuard<'_> {
    fn drop(&mut self) {
        self.pool.live.set(0);
    }
}

/// The LLVM IR text backend: one module per item, assembled to one object by a
/// child process.
pub struct LlvmBackend {
    /// Probed on the first item, so a session that never reaches codegen never
    /// looks for an assembler.
    #[cfg_attr(feature = "llvm", allow(dead_code))]
    assembler: Option<Result<Assembler, String>>,
    /// The in-process assembler (target machine created once per build), used
    /// only by the `llvm` feature.
    #[cfg(feature = "llvm")]
    inproc: Option<inprocess::Assembler>,
    /// The persistent `busty-asm` helper, when `BUSTY_ASM_HELPER` selected it: one
    /// child per build, LLVM resident in its own process so the peak stays a max.
    #[cfg(feature = "llvm")]
    helper: Option<helper::HelperAssembler>,
    pool: ContextPool,
    opt_level: u8,
    triple: String,
    /// The prefix every item symbol of this crate shares.
    prefix: String,
}

/// The IR assembler this build found, and how to call it.
#[derive(Clone, Debug)]
pub struct Assembler {
    program: PathBuf,
    flavour: Flavour,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Flavour {
    /// `llc -relocation-model=pic -filetype=obj -o out in.ll`
    Llc,
    /// `clang -x ir -c -fPIC -o out in.ll`
    Clang,
}

impl Assembler {
    /// The command name, as the caller would type it — what a diagnostic names.
    pub fn program(&self) -> String {
        self.program.display().to_string()
    }

    /// The LLVM release this assembler is, read from its own `--version`. It is
    /// what `bustc -vV` reports: this compiler links no LLVM, so the honest
    /// version to claim is the one of the tool that lowers its modules.
    pub fn llvm_version(&self) -> Option<String> {
        let output = Command::new(&self.program).arg("--version").output().ok()?;
        let text = String::from_utf8_lossy(&output.stdout);
        for line in text.lines() {
            // `?` here would leave the whole search on the first line that carries
            // no version (`LLVM (http://llvm.org/):` is one), so this is a match.
            let Some(after) = line.split("version ").nth(1) else { continue };
            let version: String = after
                .trim()
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            if version.matches('.').count() >= 1 {
                return Some(version);
            }
        }
        None
    }

    /// Probe the system for an LLVM IR assembler. `BUSTY_LLC` names one
    /// explicitly; otherwise `llc` (any versioned `llc-NN`), the toolchain's own
    /// `/usr/lib/llvm-*/bin/llc`, and `clang -x ir` are tried in that order.
    pub fn probe() -> Result<Assembler, String> {
        if let Some(path) = std::env::var_os("BUSTY_LLC") {
            let program = PathBuf::from(path);
            return match program.is_file() {
                true => Ok(Assembler { flavour: flavour_of(&program), program }),
                false => Err(format!("BUSTY_LLC names {}, which is not a file", program.display())),
            };
        }
        let mut candidates: Vec<PathBuf> = Vec::new();
        for name in ["llc", "llc-23", "llc-22", "llc-21", "llc-20", "llc-19", "llc-18", "llc-17"] {
            candidates.push(PathBuf::from(name));
        }
        for version in (14..=30).rev() {
            candidates.push(PathBuf::from(format!("/usr/lib/llvm-{version}/bin/llc")));
        }
        for candidate in candidates {
            if runs(&candidate, &["--version"]) {
                return Ok(Assembler { flavour: flavour_of(&candidate), program: candidate });
            }
        }
        for name in ["clang", "clang-23", "clang-22", "clang-21", "clang-20", "clang-19", "clang-18", "clang-17"] {
            let candidate = PathBuf::from(name);
            if runs(&candidate, &["--version"]) {
                return Ok(Assembler { flavour: flavour_of(&candidate), program: candidate });
            }
        }
        Err("no LLVM IR assembler found: `llc` and `clang` are both absent, so no module can be lowered to an object (set BUSTY_LLC to one)".to_owned())
    }
}

/// Which command line a program wants: `clang` assembles IR with `-x ir`, every
/// other name here is `llc`.
fn flavour_of(program: &Path) -> Flavour {
    let name = program.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match name.contains("clang") {
        true => Flavour::Clang,
        false => Flavour::Llc,
    }
}

/// The LLVM release `bustc -vV` reports: the system assembler's, since this
/// compiler's IR is lowered by a child and never by a linked LLVM.
pub fn assembler_llvm_version() -> String {
    match Assembler::probe() {
        Ok(assembler) => assembler.llvm_version().unwrap_or_else(|| "unknown".to_owned()),
        Err(_) => "unknown".to_owned(),
    }
}

fn runs(program: &Path, args: &[&str]) -> bool {
    match Command::new(program).args(args).output() {
        Ok(output) => output.status.success(),
        Err(_) => false,
    }
}

impl LlvmBackend {
    pub fn new(triple: impl Into<String>, opt_level: u8, prefix: impl Into<String>) -> LlvmBackend {
        LlvmBackend {
            assembler: None,
            pool: ContextPool::default(),
            opt_level,
            triple: triple.into(),
            prefix: prefix.into(),
            #[cfg(feature = "llvm")]
            inproc: None,
            #[cfg(feature = "llvm")]
            helper: None,
        }
    }

    /// The assembler this build will use, probed once and remembered — a refusal
    /// names what is missing, and the probe is not repeated per item.
    #[cfg_attr(feature = "llvm", allow(dead_code))]
    pub fn assembler(&mut self) -> Result<Assembler, String> {
        if self.assembler.is_none() {
            self.assembler = Some(Assembler::probe());
        }
        self.assembler.clone().unwrap_or_else(|| Err("the assembler probe did not run".to_owned()))
    }
}

impl Backend for LlvmBackend {
    fn codegen_item(&mut self, item: CodegenItem<'_>) -> Result<Object, String> {
        // Probe the child assembler before the context guard exists: the guard holds
        // an immutable borrow of `self.pool` for its whole scope, and a method that
        // borrows all of `*self` cannot be called while it lives.
        #[cfg(not(feature = "llvm"))]
        let assembler = self.assembler()?;
        let Some(context) = self.pool.acquire() else {
            return Err("a second LLVM context was requested while one was live".to_owned());
        };
        // The assembler reads this backend's module for a body of any size. The
        // bound this used to carry — `MAX_ARRAY_LEN` elements, refused by name
        // because clang's instruction selection died past it — was this codegen's
        // own: the copy of an array value out of a temporary was a `load` of the
        // whole aggregate, and selection expanded that into one access per element.
        // `Rvalue::Read` copies a wide aggregate as bytes now, so the text form has
        // no ceiling of its own here; a repeat is held to `MAX_REPEAT_LEN` and
        // `MAX_REPEAT_BYTES` by the checker, which is the bound that is about the
        // program rather than about the assembler.
        let module = self.module_text(&item)?;
        #[cfg(feature = "llvm")]
        let result = {
            if self.helper.is_none() && self.inproc.is_none() && helper::HelperAssembler::requested() {
                match helper::HelperAssembler::start(&self.triple, self.opt_level) {
                    Ok(started) => self.helper = Some(started),
                    Err(reason) => return Err(reason),
                }
            }
            if let Some(assembler) = self.helper.as_mut() {
                assembler.assemble(&module)
            } else {
                if self.inproc.is_none() {
                    match inprocess::Assembler::new(&self.triple, self.opt_level) {
                        Ok(assembler) => self.inproc = Some(assembler),
                        Err(reason) => return Err(reason),
                    }
                }
                self.inproc
                    .as_ref()
                    .map(|a| a.assemble(&module))
                    .unwrap_or_else(|| Err("the in-process assembler did not start".to_owned()))
            }
        };
        #[cfg(not(feature = "llvm"))]
        let result = assemble(&assembler, &module, self.opt_level, &self.triple);
        drop(context);
        result.map(|bytes| Object { name: format!("{}.o", item.symbol), bytes })
    }

    fn name(&self) -> &'static str {
        "llvm-text"
    }
}

/// The linker symbol one `static`'s storage has: the crate's prefix and the def,
/// never the Rust name — two modules may declare the same name, and a static is
/// one place for the whole program. A **promoted** temporary has no item behind
/// it, so its number names it: the checker numbers the promotions of a crate and
/// the symbol keeps that number, which is what lets two promotions of one value
/// be two places.
pub(crate) fn global_symbol(item: &CodegenItem<'_>, global: &busty_store::Global) -> String {
    match global.promoted {
        0 => format!("{}.static.{}", item.prefix, global.def),
        promoted => format!("{}.promoted.{}", item.prefix, promoted),
    }
}

/// Every function's address a constant's data holds: a `static` initialised with one,
/// and any aggregate or array of them.
fn addressed_of_const(value: &busty_store::ConstData, out: &mut Vec<DefId>) {
    use busty_store::ConstData;
    match value {
        ConstData::FnAddr(def) => out.push(*def),
        ConstData::Agg(items) => {
            for item in items {
                addressed_of_const(item, out);
            }
        }
        ConstData::Variant(_, items) => {
            for item in items {
                addressed_of_const(item, out);
            }
        }
        ConstData::Repeat(value, _) => addressed_of_const(value, out),
        ConstData::Option(Some(value)) => addressed_of_const(value, out),
        _ => {}
    }
}

/// The row of [`CodegenItem::globals`] a local stands for, when it is a `static`
/// rather than a frame slot.
fn global_local(item: &CodegenItem<'_>, local: u32) -> Option<u32> {
    item.mir.globals.iter().find(|(slot, _)| slot.0 == local).map(|(_, row)| *row)
}

/// One member of a constant aggregate, typed for its place in the struct:
/// `i32 zeroinitializer` rather than a bare zero, so the member's type is the
/// layout's and not a reader's guess.
fn zero_member(item: &CodegenItem<'_>, ty: Ty) -> String {
    let mut text = String::new();
    irwrite::value_ty(&mut text, item, ty);
    text.push_str(" zeroinitializer");
    text
}

/// Register one read-only array for a `static` initialiser and answer its label.
/// The label is a function of the bytes alone, so a static's text and a body's
/// literal with the same bytes are the same array — and the linker keeps one.
fn blob_label(
    arrays: &mut Vec<(String, Vec<u8>)>,
    written: &mut std::collections::HashSet<String>,
    literal: busty_mir::Literal,
) -> String {
    let label = literal.label();
    if written.insert(label.clone()) {
        arrays.push((label.clone(), literal.emitted().collect()));
    }
    label
}

/// One `static`'s folded value as an LLVM constant of the type it declares.
///
/// The tree is untyped; the type says where each part goes, exactly as the
/// aggregate emitter does for a value built at run time. Bytes are the one shape
/// whose spelling depends on the type: a `&str` is an address beside a length, a
/// `[u8; N]` is the bytes themselves, and a `&[u8]` / `&[u8; N]` is an address
/// into read-only data.
fn const_data_ir(
    item: &CodegenItem<'_>,
    ty: Ty,
    data: &busty_store::ConstData,
    arrays: &mut Vec<(String, Vec<u8>)>,
    promoted: &mut Vec<String>,
    written: &mut std::collections::HashSet<String>,
) -> Result<(String, String), String> {
    use busty_store::{ConstData, ElemTy};
    let mut ty_text = String::new();
    irwrite::value_ty(&mut ty_text, item, ty);
    if irwrite::is_void(item, ty) {
        return Ok((ty_text, "zeroinitializer".to_owned()));
    }
    match (ty, data) {
        (Ty::Bool, ConstData::Bool(value)) => Ok(("i1".to_owned(), u8::from(*value).to_string())),
        (Ty::Char, ConstData::Char(value)) => Ok(("i32".to_owned(), value.to_string())),
        (Ty::Int(_), ConstData::Int(value, _)) => Ok((ty_text, value.to_string())),
        // A float constant is the value's own literal, written the way this
        // backend writes every float: `double 1.00000000000000000e0`, and the
        // hex form for an `f32`.
        (ty @ Ty::Float(_), ConstData::Float(value)) => Ok((ty_text, float_literal(*value, ty))),
        (Ty::Option { elem }, ConstData::Option(inner)) => {
            let element = elem_ty(item, elem);
            // A niche'd option is the payload's own constant, and its `None` the
            // pattern no value of that type has.
            if let Some(niche) = busty_store::elem_niche(elem, item.layouts) {
                return match inner {
                    Some(value) => const_data_ir(item, element, value, arrays, promoted, written),
                    None => Ok((ty_text.clone(), niche_none_text(item, ty_text.as_str(), niche))),
                };
            }
            let payload = match inner {
                Some(value) => {
                    let (member_ty, member) = const_data_ir(item, element, value, arrays, promoted, written)?;
                    format!("{member_ty} {member}")
                }
                None => zero_member(item, element),
            };
            Ok((ty_text, format!("{{ i1 {}, {payload} }}", u8::from(inner.is_some()))))
        }
        (Ty::Adt(def), _) => {
            let Some(layout) = item.layout(def).cloned() else {
                return Err("a static of an ADT whose layout registration never computed".to_owned());
            };
            let (tag, payload) = match (layout.has_tag, data) {
                (false, ConstData::Agg(fields)) => (None, fields.as_slice()),
                (true, ConstData::Variant(tag, fields)) => (Some(*tag), fields.as_slice()),
                _ => return Err(format!("a static of def {def} whose value is not the aggregate its layout describes")),
            };
            // A constant's tag is the chosen variant's own value, as the runtime
            // aggregate writes it.
            let declared = layout.variants.get(tag.unwrap_or(0) as usize).map(|v| v.tag);
            let mut members = Vec::new();
            if let Some(tag) = declared.filter(|_| layout.has_tag) {
                members.push(format!("i32 {tag}"));
            }
            // A struct has one variant and no tag: its fields are the value. An
            // enum's tag says which variant's payload is the value and which
            // variants' slots stay zero.
            let chosen_variant = tag.unwrap_or(0);
            for (index, variant) in layout.variants.iter().enumerate() {
                let chosen = index as u32 == chosen_variant;
                // The members are written in the order the type declares them, which
                // for a `repr(Rust)` struct is rustc's alignment order and not the
                // order the fields were written in. A constant laid out in
                // declaration order against a type declared in member order is a
                // static whose bytes are read as different fields: `struct Table {
                // data: [u16; 4], count: u32 }` put `count` where `data[0]` is read.
                for field in layout.member_order(index as u32, item.layouts, item.tuples, item.pointees) {
                    let field = field as usize;
                    let field_ty = variant.fields[field];
                    match (chosen, payload.get(field)) {
                        (true, Some(value)) => {
                            let (member_ty, member) = const_data_ir(item, field_ty, value, arrays, promoted, written)?;
                            members.push(format!("{member_ty} {member}"));
                        }
                        _ => members.push(zero_member(item, field_ty)),
                    }
                }
            }
            if members.is_empty() {
                return Err("a static of an aggregate with no member".to_owned());
            }
            let field_types = layout.members(item.layouts, item.tuples, item.pointees);
            let natural = field_types
                .iter()
                .map(|ty| busty_store::align_of(*ty, item.layouts, item.tuples, item.pointees).max(1))
                .max()
                .unwrap_or(1);
            if layout.align > natural {
                let element = match layout.align {
                    2 => "i16",
                    4 => "i32",
                    8 => "i64",
                    _ => "i128",
                };
                members.push(format!("[0 x {element}] zeroinitializer"));
            }
            Ok((ty_text, format!("{{ {} }}", members.join(", "))))
        }
        (Ty::Tuple(row), ConstData::Agg(elements)) => {
            let Some(fields) = item.tuples.get(row as usize).cloned() else {
                return Err("a static of a tuple with no row".to_owned());
            };
            if fields.len() != elements.len() {
                return Err(format!("a tuple constant with {} element(s), where the type has {}", elements.len(), fields.len()));
            }
            let mut members = Vec::new();
            for (field_ty, value) in fields.iter().zip(elements) {
                let (member_ty, member) = const_data_ir(item, *field_ty, value, arrays, promoted, written)?;
                members.push(format!("{member_ty} {member}"));
            }
            Ok((ty_text, format!("{{ {} }}", members.join(", "))))
        }
        (Ty::Array { elem, len }, ConstData::Agg(elements)) => {
            if elements.len() as u64 != len {
                return Err(format!("an array constant of {} element(s), where the type has {len}", elements.len()));
            }
            let element_ty = elem_ty(item, elem);
            let mut members = Vec::new();
            for value in elements {
                let (member_ty, member) = const_data_ir(item, element_ty, value, arrays, promoted, written)?;
                members.push(format!("{member_ty} {member}"));
            }
            Ok((ty_text, format!("[{}]", members.join(", "))))
        }
        (Ty::Array { elem, len }, ConstData::Repeat(value, count)) => {
            if *count != len {
                return Err(format!("an array constant repeated {count} time(s), where the type has {len}"));
            }
            // A repeated zero is the type's own zero: one `zeroinitializer` says
            // what `len` spelled-out members say, without the bytes.
            if matches!(**value, ConstData::Int(0, _) | ConstData::Bool(false) | ConstData::Unit) {
                return Ok((ty_text, "zeroinitializer".to_owned()));
            }
            let element_ty = elem_ty(item, elem);
            let (member_ty, member) = const_data_ir(item, element_ty, value, arrays, promoted, written)?;
            let members = std::iter::repeat(format!("{member_ty} {member}")).take(len as usize).collect::<Vec<_>>();
            Ok((ty_text, format!("[{}]", members.join(", "))))
        }
        (Ty::Array { elem: ElemTy::Int(busty_store::IntTy::U8), len }, ConstData::Bytes(bytes)) => {
            if bytes.len() as u64 != len {
                return Err(format!("an array constant of {} byte(s), where the type has {len}", bytes.len()));
            }
            let members = bytes.iter().map(|byte| format!("i8 {byte}")).collect::<Vec<_>>();
            Ok((ty_text, format!("[{}]", members.join(", "))))
        }
        // An empty `String` in a constant is the same three zero words the runtime
        // constructor makes; a string with contents is a buffer this path does not
        // place in read-only data.
        (Ty::String, ConstData::Bytes(bytes)) if bytes.is_empty() => Ok(("{ ptr, i64, i64 }".to_owned(), "zeroinitializer".to_owned())),
        (Ty::Str, ConstData::Bytes(bytes)) => {
            let text = std::str::from_utf8(bytes).map_err(|_| "a `static` whose text is not UTF-8")?;
            let label = blob_label(arrays, written, busty_mir::Literal::text(text));
            Ok(("{ ptr, i64 }".to_owned(), format!("{{ ptr @{label}, i64 {} }}", bytes.len())))
        }
        (Ty::Slice { elem: ElemTy::Int(busty_store::IntTy::U8), .. }, ConstData::Bytes(bytes)) => {
            let label = blob_label(arrays, written, busty_mir::Literal::data(bytes.clone()));
            Ok(("{ ptr, i64 }".to_owned(), format!("{{ ptr @{label}, i64 {} }}", bytes.len())))
        }
        (Ty::RefTo { pointee, .. }, ConstData::Bytes(bytes)) => {
            let Some(target) = item.pointees.get(pointee as usize).copied() else {
                return Err("a static whose reference has no pointee row".to_owned());
            };
            match target {
                Ty::Array { elem: ElemTy::Int(busty_store::IntTy::U8), len } if len as usize == bytes.len() => {}
                _ => return Err("a `static` holding a reference to bytes that are not its own array".to_owned()),
            }
            let label = blob_label(arrays, written, busty_mir::Literal::data(bytes.clone()));
            Ok(("ptr".to_owned(), format!("@{label}")))
        }
        // `&[a, b]` and `&value` in a `static`: the referent is a constant of its
        // own, so it becomes a read-only global and the static carries its address.
        // A literal's bytes are placed above, by the arm that knows they are bytes;
        // every other constant is placed by the type of the pointee, exactly as a
        // `static` of that type would be. `&[&str]` is a `{ ptr, i64 }` into an
        // array of `{ ptr, i64 }` rows, each of which points at its own text.
        (Ty::Slice { elem, .. }, data) => {
            let element = elem_ty(item, elem);
            let (len, members) = array_members_ir(item, element, data, arrays, promoted, written)?;
            let element_ty = member_ty_ir(item, element);
            let label = format!("__busty_promoted.{}", promoted.len());
            promoted.push(format!("@{label} = private unnamed_addr constant [{len} x {element_ty}] [{}]\n", members.join(", ")));
            Ok(("{ ptr, i64 }".to_owned(), format!("{{ ptr @{label}, i64 {len} }}")))
        }
        (Ty::RefTo { pointee, .. }, data) => {
            let Some(target) = item.pointees.get(pointee as usize).copied() else {
                return Err("a static whose reference has no pointee row".to_owned());
            };
            let (target_ty, target_value) = const_data_ir(item, target, data, arrays, promoted, written)?;
            let label = format!("__busty_promoted.{}", promoted.len());
            promoted.push(format!("@{label} = private unnamed_addr constant {target_ty} {target_value}\n"));
            Ok(("ptr".to_owned(), format!("@{label}")))
        }
        // `&S` for a struct or an enum: `Ty::Ref` names its pointee by def.
        (Ty::Ref { def, mutable: false }, data) => {
            let (target_ty, target_value) = const_data_ir(item, Ty::Adt(def), data, arrays, promoted, written)?;
            let label = format!("__busty_promoted.{}", promoted.len());
            promoted.push(format!("@{label} = private unnamed_addr constant {target_ty} {target_value}\n"));
            Ok(("ptr".to_owned(), format!("@{label}")))
        }
        // `&7` is a `PrimRef`: the same placement one word wide.
        (Ty::PrimRef { elem, .. }, data) => {
            let target = elem_ty(item, elem);
            let (target_ty, target_value) = const_data_ir(item, target, data, arrays, promoted, written)?;
            let label = format!("__busty_promoted.{}", promoted.len());
            promoted.push(format!("@{label} = private unnamed_addr constant {target_ty} {target_value}\n"));
            Ok(("ptr".to_owned(), format!("@{label}")))
        }
        // A function's address, where the type is the pointer it is: one `ptr` to
        // the function's own symbol, which the linker resolves. An integer target
        // is refused rather than written, because a number in read-only data is an
        // address that is wrong the moment the program is linked.
        // A function's address is one word whether the slot is a `fn` pointer or a
        // raw one: `AtomicPtr::<()>` — memchr's dispatch — holds a `*mut ()` field
        // initialised with `detect as *mut ()`, and the relocation is the same.
        (Ty::FnPtr(_) | Ty::RawPtr { .. }, ConstData::FnAddr(def)) => {
            Ok(("ptr".to_owned(), format!("@{}", item.symbol_at(*def))))
        }
        // A raw pointer whose initialiser folds to an integer: `static mut T:
        // *mut u8 = 0 as *mut u8;`. `inttoptr` is the one spelling that turns a
        // constant number into a `ptr`, and a pointer whose value is a *symbol*
        // never arrives here — that is `Ty::FnPtr`/`ConstData::FnAddr`, which
        // writes the symbol itself rather than an address that would be wrong at
        // link time.
        (Ty::RawPtr { .. } | Ty::Ptr(_), ConstData::Int(value, _)) => {
            Ok(("ptr".to_owned(), format!("inttoptr (i64 {value} to ptr)")))
        }
        (Ty::Int(_), ConstData::FnAddr(_)) => Err(
            "a `static` of an integer whose initialiser is a function's address (rustc places the address; this build places an address only in a `fn` pointer)"
                .to_owned(),
        ),
        (other, _) => Err(format!("a `static` of `{}` whose initialiser this backend cannot place", other.name())),
    }
}

/// The members of an array-shaped constant, written as one IR value apiece for the
/// promoted global that holds them. A repeated value is written out element by
/// element, up to a bound: read-only data has no `memset` and a repeat of a
/// million values is a megabyte of object nothing here asks for.
fn array_members_ir(
    item: &CodegenItem<'_>,
    element: Ty,
    data: &busty_store::ConstData,
    arrays: &mut Vec<(String, Vec<u8>)>,
    promoted: &mut Vec<String>,
    written: &mut std::collections::HashSet<String>,
) -> Result<(u64, Vec<String>), String> {
    use busty_store::ConstData;
    match data {
        ConstData::Agg(elements) => {
            let mut members = Vec::with_capacity(elements.len());
            for value in elements {
                let (member_ty, member) = const_data_ir(item, element, value, arrays, promoted, written)?;
                members.push(format!("{member_ty} {member}"));
            }
            Ok((elements.len() as u64, members))
        }
        ConstData::Repeat(value, count) => {
            if *count > 1 << 20 {
                return Err(format!("a repeated constant of {count} values, which this backend places whole"));
            }
            let (member_ty, member) = const_data_ir(item, element, value, arrays, promoted, written)?;
            Ok((*count, vec![format!("{member_ty} {member}"); *count as usize]))
        }
        _ => Err("a `static` holding an array whose value is not an aggregate".to_owned()),
    }
}

/// The IR name of one element type, for the promoted array's own type.
fn member_ty_ir(item: &CodegenItem<'_>, ty: Ty) -> String {
    let mut text = String::new();
    irwrite::value_ty(&mut text, item, ty);
    text
}

/// A float constant, written with enough decimal digits that its round trip is
/// exact: 17 significant digits for `f64` and 9 for `f32` are the widths those
/// formats need to name every value they have, and LLVM's parser rounds a decimal
/// correctly. (`llc` rejects the 8-digit hex form for a `float`, and the exponent
/// form is what both types accept.)
fn float_literal(value: f64, ty: Ty) -> String {
    // An infinity or a `NaN` has no decimal spelling LLVM's parser accepts
    // (`store double inf` is rejected), so it is written as the bit pattern of the
    // value, which LLVM reads as the exact constant. A program that reaches here
    // with one asked for it: `-A overflowing_literals` on `let x = 1e400;` builds
    // under rustc, and rustc stores an infinity.
    if !value.is_finite() {
        let bits = match ty {
            Ty::Float(busty_store::FloatTy::F32) => (value as f32).to_bits() as u64,
            _ => value.to_bits(),
        };
        // LLVM's hex form for both float types is the 64-bit pattern of the double
        // the constant was written as, so an `f32` is widened before its bits are
        // taken: `0x` + the 16 hex digits.
        let widened = match ty {
            Ty::Float(busty_store::FloatTy::F32) => f64::from_bits(bits),
            _ => f64::from_bits(bits),
        };
        return format!("0x{:016X}", widened.to_bits());
    }
    match ty {
        // `float` takes the hex form and nothing else: `clang`'s IR parser reads
        // a decimal and rejects it unless the digits are the value exactly, so
        // `0.1f32` written as `1.000000015e-1` — the nine significant digits that
        // round-trip through this compiler's own formatter — is
        // `floating point constant invalid for type`. The hex form names the
        // value itself: 16 digits of the double the constant was widened to,
        // which LLVM narrows exactly.
        Ty::Float(busty_store::FloatTy::F32) => format!("0x{:016X}", f64::from(value as f32).to_bits()),
        _ => format!("{:.17e}", value),
    }
}

impl LlvmBackend {
    /// One item's module, as LLVM IR text. This is the whole of this backend's
    /// context: it exists between the call and the assembler, and nothing of it
    /// survives the object.
    pub(crate) fn module_text_for_native_into(&self, item: &CodegenItem<'_>, ir: &mut String) -> Result<(), String> {
        self.module_text_into(item, ir)?;
        Ok(())
    }
    pub(crate) fn module_text(&self, item: &CodegenItem<'_>) -> Result<String, String> {
        let mut ir = String::new();
        self.module_text_into(item, &mut ir)?;
        Ok(ir)
    }
    pub(crate) fn module_text_into(&self, item: &CodegenItem<'_>, mut ir: &mut String) -> Result<(), String> {
        // Monomorphisation replaces every parameter and every open application
        // with the instantiation it names, so a body the checker finished holds no
        // open type. One that does is this compiler's own bug, and it is refused
        // here rather than emitted as the `i32` the type-name fallback would give:
        // a wrong type is a wrong program, and a listener is worth more than it.
        for (at, ty) in item.mir.locals.iter().enumerate() {
            if is_open(*ty, item.pointees) {
                return Err(format!(
                    "a body (`{}`, def `{}`, local {at}) reached codegen with the open type `{}` ({:?}), which no instantiation replaced",
                    item.symbol,
                    item.def_name,
                    ty.name(),
                    ty
                ));
            }
        }
        ir.clear();
        ir.push_str("; item ");
        ir.push_str(item.symbol);
        ir.push_str("\nsource_filename = \"busty/");
        ir.push_str(item.symbol);
        ir.push_str("\"\ntarget triple = \"");
        ir.push_str(&self.triple);
        ir.push_str("\"\n\n");

        // Every struct and enum this module names, dependencies first. A struct's
        // LLVM type is the layout registration computed, so a field's position in
        // the type is the position the checker projected.
        let adts = item.adt_defs();
        for def in adts.iter().copied() {
            let Some(layout) = item.layout(def).cloned() else { continue };
            // A zero-sized type is no LLVM type at all — `void` is what every read
            // and write of it is spelled with — so it has no row here even when the
            // walk recorded it for its destructor.
            if layout.is_zst() {
                continue;
            }
            // A payload field of type `()` is a member with no value — `Ok(())`
            // is `{ i32, {}, %adtError }` — because a `void` member is not a
            // struct type at all.
            // A union is not a struct with the fields laid end to end: every field
            // starts at offset 0, so the type is the bytes its largest field needs
            // and the program reaches a field through a pointer of that field's
            // own type. `[N x i8]` is that type, and it is what makes the layout
            // the type declaration says out loud the layout the checker computed.
            if layout.union {
                let size = busty_store::size_of(Ty::Adt(def), item.layouts, item.tuples, item.pointees);
                ir.push_str("%adt");
                irwrite::dec(&mut ir, def as u64);
                ir.push_str(" = type [");
                irwrite::dec(&mut ir, size);
                ir.push_str(" x i8]\n");
                continue;
            }
            // A zero-sized field is a member with no value too: `void` is only
            // allowed as a function result, so a `{ void, i16 }` row is a module
            // clang rejects while the value it describes has a layout like any
            // other (`{ {}, i16 }`), which is what `value_ty` writes.
            ir.push_str("%adt");
            irwrite::dec(&mut ir, def as u64);
            ir.push_str(" = type { ");
            let members = layout.members(item.layouts, item.tuples, item.pointees);
            let natural = members
                .iter()
                .map(|ty| busty_store::align_of(*ty, item.layouts, item.tuples, item.pointees).max(1))
                .max()
                .unwrap_or(1);
            let mut first = true;
            for ty in &members {
                if !first {
                    ir.push_str(", ");
                }
                first = false;
                irwrite::value_ty(&mut ir, item, *ty);
            }
            // A layout's explicit alignment (a `#[repr(align(N))]` struct, or
            // an imported opaque placeholder) is a floor on the whole type: an
            // LLVM struct has no separate alignment, so a trailing zero-length
            // array of an aligned element carries it without adding a byte.
            if layout.align > natural {
                ir.push_str(", [0 x ");
                ir.push_str(match layout.align {
                    2 => "i16",
                    4 => "i32",
                    8 => "i64",
                    _ => "i128",
                });
                ir.push(']');
            }
            ir.push_str(" }\n");
        }
        if !adts.is_empty() {
            ir.push('\n');
        }


        // Each literal is one read-only array, labelled by its content. The name is
        // the same in every module that holds those bytes, and `linkonce_odr` lets
        // the link keep one of them, which is what makes a `static` — one place for
        // the whole program — reachable from every body that names it. Two entries
        // this module emits identically are written once.
        let mut written = std::collections::HashSet::new();
        let mut arrays: Vec<(String, Vec<u8>)> = Vec::new();
        // A constant a `static` holds the address of: a promoted value nobody can
        // name, emitted as its own private read-only global.
        let mut promoted: Vec<String> = Vec::new();
        for literal in &item.mir.literals {
            let label = literal.label();
            if written.insert(label.clone()) {
                arrays.push((label, literal.emitted().collect()));
            }
        }
        // A static's value is data. Its bytes are emitted beside the body's own
        // literals, and the global names them: the storage has one address, and an
        // initialiser that points at read-only data points at the same array the
        // program's own literals do.
        let mut storage = String::new();
        for (_, row) in &item.mir.globals {
            let Some(global) = item.globals.get(*row as usize) else {
                return Err(format!("a static names row {row}, which the store does not hold"));
            };
            let symbol = global_symbol(item, global);
            let (ty, value) = const_data_ir(item, global.ty, &global.value, &mut arrays, &mut promoted, &mut written)?;
            if irwrite::is_void(item, global.ty) {
                // A zero-sized static has no bytes to hold; one does not need any,
                // and LLVM has no global of a type with no size.
                storage.push_str(&format!("@{symbol} = linkonce_odr global i8 0\n"));
                continue;
            }
            storage.push_str(&format!("@{symbol} = linkonce_odr global {ty} {value}\n"));
        }
        // The promoted constants this body reads — a `const` of reference type has
        // no storage, so its value is placed here and the body holds the address.
        let mut consts_text: Vec<(String, String)> = Vec::with_capacity(item.mir.consts.len());
        for (ty, data) in &item.mir.consts {
            consts_text.push(const_data_ir(item, *ty, data, &mut arrays, &mut promoted, &mut written)?);
        }
        for line in &promoted {
            ir.push_str(line);
        }
        for (label, bytes) in &arrays {
            let escaped = escape_c_bytes(bytes);
            { crate::text::w(format_args!("@{} = linkonce_odr unnamed_addr constant [{} x i8] c\"{}\"\n", label, bytes.len(), escaped), ir); };
        }
        if !arrays.is_empty() {
            ir.push('\n');
        }
        if !storage.is_empty() {
            ir.push_str(&storage);
            ir.push('\n');
        }

        // What this module has to call: libc's `printf` for a `println!`, and one
        // declaration per item it calls. A declaration carries the callee's real
        // signature, because that is what the call passes.
        let mut declares = String::new();
        let mut needs_printf = false;
        // A panic writes its message to stderr and exits 101: `fputs`, so a message
        // carrying a `%` is printed rather than read as a format.
        let mut needs_panic_message = false;
        let mut needs_panic_frame = false;
        // The kernel calls this module's bodies make, by libc name.
        let mut needed_libc: Vec<&'static str> = Vec::new();
        // A `bool` printed with `{}` becomes `%s` of one of two constants, so the
        // module carries them when any argument is a bool.
        let needs_bool_words = item.mir.blocks.iter().any(|block| {
            block.statements.iter().any(|statement| {
                let Statement::Assign(_, Rvalue::Call { callee: Callee::Println(_), args }) = statement else {
                    return false;
                };
                args.iter().any(|arg| operand_ty(item, arg) == Some(Ty::Bool))
            })
        });
        let mut declared: Vec<DefId> = Vec::new();
        let mut used_intrinsics: Vec<Intrinsic> = Vec::new();
        let mut uses_str_replace = false;
        let mut uses_str_ascii_case = false;
        let mut uses_str_repeat = false;
        let mut uses_str_find = false;
        let mut uses_str_join = false;
        let mut uses_vec_eq = false;
        let mut uses_elem_eq = false;
        // `for c in s.chars()` decodes UTF-8, and the decoder is one function of
        // this module's, emitted below when a turn of a loop uses it.
        let used_str_trim = item.mir.blocks.iter().any(|block| block.statements.iter().any(|s| matches!(s, Statement::Assign(_, Rvalue::StrTrim { .. }))));
        // A `LinkedList` module: a body that walks one (`for item in &list`) or
        // calls one of the model's leaves names the runtime's declarations.
        let mut uses_list = item.mir.blocks.iter().any(|block| {
            block
                .statements
                .iter()
                .any(|s| {
                    matches!(
                        s,
                        Statement::Assign(_, Rvalue::ListStep { .. } | Rvalue::ListPop { .. } | Rvalue::ListClear { .. })
                    )
                })
        });
        let uses_btree_ops = item.mir.blocks.iter().any(|block| {
            block.statements.iter().any(|s| {
                matches!(
                    s,
                    Statement::Assign(
                        _,
                        Rvalue::BTreeNew { .. }
                            | Rvalue::BTreeInsert { .. }
                            | Rvalue::BTreeGet { .. }
                            | Rvalue::BTreeContains { .. }
                            | Rvalue::BTreeRemove { .. }
                            | Rvalue::BTreeLen(_)
                            | Rvalue::BTreeEntryNew { .. }
                            | Rvalue::BTreeWalkNew { .. }
                            | Rvalue::BTreeOrInsert { .. }
                            | Rvalue::BTreeEntryPresent { .. }
                            | Rvalue::BTreeEntryIntoMut { .. }
                            | Rvalue::BTreeEntryValue { .. }
                            | Rvalue::BTreeEntryInsert { .. }
                            | Rvalue::BTreeEntryRemove { .. }
                            | Rvalue::BTreeEntryRemoveEntry { .. }
                            | Rvalue::BTreeNext { .. }
                            | Rvalue::BTreeSetInsert { .. }
                            | Rvalue::BTreeSetContains { .. }
                            | Rvalue::BTreeSetRemove { .. }
                            | Rvalue::BTreeClear(_)
                            | Rvalue::BTreeAppend { .. }
                    )
                )
            })
        });
        let used_str_test = item.mir.blocks.iter().any(|block| block.statements.iter().any(|s| matches!(s, Statement::Assign(_, Rvalue::StrTest { .. }))));
        let uses_char_decode = item.mir.blocks.iter().any(|block| {
            block.statements.iter().any(|statement| {
                match statement {
                    Statement::Assign(_, Rvalue::StrCharStep { .. }) => true,
                    // A closure-pattern text test decodes its first scalar, and
                    // `String::remove` the scalar it takes out, with the same
                    // runtime routine the walk does.
                    Statement::Assign(_, Rvalue::StrTest { kind: 3, .. }) => true,
                    Statement::Assign(_, Rvalue::StrRemove { .. }) => true,
                    _ => false,
                }
            })
        });
        // A `String` that is made or appended to needs the allocator and the byte
        // copy; a `push(char)` also needs the UTF-8 encoder.
        let mut uses_string_heap = false;
        let mut uses_char_encode = false;
        for block in &item.mir.blocks {
            for statement in &block.statements {
                let Statement::Assign(_, rvalue) = statement else { continue };
                match rvalue {
                    Rvalue::StringFrom(_)
                    | Rvalue::StrPush { .. }
                    | Rvalue::StrReplace { .. }
                    | Rvalue::StrToString(_)
                    | Rvalue::StrTrim { .. }
                    | Rvalue::StrAsciiCase { .. }
                    | Rvalue::StrRepeat { .. }
                    | Rvalue::CowIntoOwned(_) => uses_string_heap = true,
                    Rvalue::CharPush { .. } => {
                        uses_string_heap = true;
                        uses_char_encode = true;
                    }
                    Rvalue::StrInsert { .. } => {
                        uses_string_heap = true;
                        uses_char_encode = true;
                    }
                    // A splice grows the buffer and moves bytes within it, so it
                    // asks for the same two things a `push_str` does.
                    Rvalue::StrReplaceRange { .. } => uses_string_heap = true,
                    _ => {}
                }
            }
        }
        // A `Vec` this body grows, shrinks or frees needs the allocator, and the
        // entry points are declared together: a module that calls one of them
        // names the family. The sync prelude's primitives reach the same family, so
        // an allocation there sets the same flag.
        // The tables this body builds, read once: the declaration loop below needs
        // them and so does the glue list and the allocator's declarations.
        let vtables = used_vtables(item);
        // Every local this body assigns exactly once, read once: a large array
        // literal whose elements are such temporaries (a table of `(u64, u64)`
        // pairs, say) is still a constant array, and naming it as one keeps ten
        // thousand element stores out of the module text. A local assigned twice
        // maps to `None` and is never resolved through.
        let const_assigns = const_assigns(item.mir);
        let mut needs_allocator = false;
        // `unwrap` on an `Err`/`None` is the prelude's `__busty_panic`, which ends
        // the process through the walker rather than through `exit`.
        let mut needs_panic_intrinsic = false;
        for block in &item.mir.blocks {
            for statement in &block.statements {
                let Statement::Assign(_, Rvalue::Call { callee: Callee::Func(def), .. }) = statement else { continue };
                let Some(name) = item.intrinsic(*def) else { continue };
                if matches!(
                    name,
                    "__busty_arc_new"
                        | "__busty_mutex_new"
                        | "__busty_rwlock_new"
                        | "__busty_once_lock_store"
                        | "__busty_once_lock_init"
                        | "__busty_release"
                        // `Cow::clone` allocates the owned half's buffer and copies
                        // it, so the two symbols its body calls are declared for it
                        // here: this scan reads MIR, and a kernel body's calls sit in
                        // neither a rvalue nor a statement it can see.
                        | "__busty_cow_clone"
                ) {
                    needs_allocator = true;
                }
                if name == "__busty_cow_clone" && !needed_libc.contains(&"llvm.memcpy") {
                    needed_libc.push("llvm.memcpy");
                }
                // `thread::current`'s identity is one `pthread_self`, called by the
                // marker's own body rather than from a rvalue this scan can see.
                if name == "__busty_thread_current" && !needed_libc.contains(&"pthread_self") {
                    needed_libc.push("pthread_self");
                }
                if name == "__busty_panic" {
                    needs_panic_intrinsic = true;
                }
                if list::is_list_name(name) {
                    uses_list = true;
                }
            }
        }
        // The panic helpers need `@exit` — the walker ends the process with it —
        // and the module's declaration of it is written here rather than inferred
        // from the callees: the formatter's runtime declares the same symbol when
        // it is emitted, so the two would otherwise race to be the one that named
        // it.
        needed_libc.push("exit");
        for block in &item.mir.blocks {
            for statement in &block.statements {
                // The splitting family's own runtime needs, read before the rvalue
                // split below: `insert` and `dedup` move a run of element bytes with
                // `memmove`, and `dedup` asks the runtime's one element-equality rule
                // whether two neighbours are the same value. `truncate` and `dedup`
                // reach no rvalue at all, so they are answered here or nowhere.
                match statement {
                    Statement::Insert { .. } => {
                        if !needed_libc.contains(&"llvm.memmove") {
                            needed_libc.push("llvm.memmove");
                        }
                    }
                    Statement::Dedup { .. } => {
                        if !needed_libc.contains(&"llvm.memmove") {
                            needed_libc.push("llvm.memmove");
                        }
                        uses_elem_eq = true;
                    }
                    // `contains` over an element whose value is its bytes asks the
                    // same runtime rule `dedup` does, so the declaration is the same
                    // one and it has to be asked for here.
                    Statement::Assign(_, Rvalue::ElemEq { .. }) => uses_elem_eq = true,
                    Statement::VecDrain { .. } => {
                        if !needed_libc.contains(&"llvm.memmove") {
                            needed_libc.push("llvm.memmove");
                        }
                    }
                    Statement::ElementMove { .. } => {
                        if !needed_libc.contains(&"llvm.memmove") {
                            needed_libc.push("llvm.memmove");
                        }
                    }
                    _ => {}
                }
                let rvalue = match statement {
                    Statement::Assign(_, rvalue) => rvalue,
                    Statement::Push { .. }
                    | Statement::Reserve { .. }
                    | Statement::VecExtend { .. }
                    | Statement::VecSort { .. }
                    | Statement::Clear { .. }
                    | Statement::DropVec { .. }
                    | Statement::ReleaseVec { .. }
                    | Statement::DropArray { .. }
                    // `insert` grows the buffer, so the allocator family is
                    // declared for it exactly as it is for `push`.
                    | Statement::Insert { .. } => {
                        needs_allocator = true;
                        continue;
                    }
                    Statement::MoveVec { .. }
                    | Statement::Swap { .. }
                    | Statement::Truncate { .. }
                    | Statement::Dedup { .. }
                    | Statement::ElementMove { .. }
                    | Statement::VecDrain { .. }
                    | Statement::ElementDrop { .. }
                    | Statement::SetVecLen { .. } => continue,
                    Statement::Store { .. }
                    | Statement::Drop(_)
                    | Statement::Inert(_)
                    | Statement::FreeBox(_)
                    | Statement::StoreIndex { .. } => continue,
                };
                if matches!(
                    rvalue,
                    Rvalue::VecNew { .. }
                        | Rvalue::VecWithCapacity { .. }
                        | Rvalue::StringWithCapacity(_)
                        | Rvalue::Capacity(_)
                        | Rvalue::Pop(_)
                        | Rvalue::PopFront(_)
                        | Rvalue::OptionTag { .. }
                ) {
                    needs_allocator = true;
                }
                if matches!(rvalue, Rvalue::BoxSliceFrom(_) | Rvalue::VecFromSlice(_)) && !needed_libc.contains(&"llvm.memcpy") {
                    needed_libc.push("llvm.memcpy");
                }
                if matches!(rvalue, Rvalue::PopFront(_)) && !needed_libc.contains(&"llvm.memmove") {
                    needed_libc.push("llvm.memmove");
                }
                if matches!(rvalue, Rvalue::VecFromSlice(_) | Rvalue::BorrowedElems(_)) {
                    needs_allocator = true;
                }
                if matches!(rvalue, Rvalue::Remove { .. }) && !needed_libc.contains(&"llvm.memmove") {
                    needed_libc.push("llvm.memmove");
                }
                // `insert` moves the tail right to open the hole, so it declares
                // the overlapping copy and the allocator both.
                if matches!(rvalue, Rvalue::StrInsert { .. }) {
                    needs_allocator = true;
                    if !needed_libc.contains(&"llvm.memmove") {
                        needed_libc.push("llvm.memmove");
                    }
                }
                // `remove` moves the tail back over the scalar it took out, and
                // frees nothing, so it declares the overlapping copy alone.
                if matches!(rvalue, Rvalue::StrRemove { .. }) && !needed_libc.contains(&"llvm.memmove") {
                    needed_libc.push("llvm.memmove");
                }
                // A splice grows the buffer, moves the tail over the removed bytes
                // and copies the replacement in: the allocator both, and the two
                // byte moves.
                if matches!(rvalue, Rvalue::StrReplaceRange { .. }) {
                    needs_allocator = true;
                    if !needed_libc.contains(&"llvm.memmove") {
                        needed_libc.push("llvm.memmove");
                    }
                    if !needed_libc.contains(&"llvm.memcpy") {
                        needed_libc.push("llvm.memcpy");
                    }
                }
                // A wide aggregate value is copied with `memmove` in this module
                // rather than loaded whole (`copies_as_bytes`), and both places that
                // copy one — `Read` of a place and `Use` of a copy — carry this
                // statement's destination type. An extra declaration of a symbol no
                // call names is a module LLVM accepts, so a `Use` that turns out not
                // to be the wide copy is not a second answer to get right here.
                if !needed_libc.contains(&"llvm.memmove") {
                    if let Statement::Assign(dest, rvalue) = statement {
                        let wide_dest = matches!(
                            rvalue,
                            Rvalue::Read(_) | Rvalue::Use(Operand::Copy(_)) | Rvalue::Aggregate { .. }
                        );
                        let dest_ty = item.mir.locals.get(dest.0 as usize).copied().unwrap_or(Ty::Unit);
                        if wide_dest && copies_as_bytes(item, dest_ty) {
                            needed_libc.push("llvm.memmove");
                        }
                    }
                }
                if matches!(rvalue, Rvalue::StrJoin { .. }) {
                    uses_str_join = true;
                }
                if matches!(rvalue, Rvalue::VecEq { .. } | Rvalue::VecOrd { .. }) {
                    uses_vec_eq = true;
                }
                if matches!(rvalue, Rvalue::StrReplace { .. }) {
                    // `str::replace` reaches the emitter as this rvalue, not as
                    // `Intrinsic::StrReplace`, so the declaration below has to
                    // follow the rvalue or the call goes out undeclared.
                    uses_str_replace = true;
                    if !needed_libc.contains(&"memcmp") {
                        needed_libc.push("memcmp");
                    }
                }
                // The two case-mapping leaves and `repeat` are runtime calls for
                // the same reason: the checker names them as rvalues and nothing
                // declares them as intrinsics.
                if matches!(rvalue, Rvalue::StrAsciiCase { .. }) {
                    uses_str_ascii_case = true;
                }
                if matches!(rvalue, Rvalue::StrRepeat { .. }) {
                    uses_str_repeat = true;
                    if !needed_libc.contains(&"llvm.memcpy") {
                        needed_libc.push("llvm.memcpy");
                    }
                }
                if matches!(rvalue, Rvalue::StrFind { .. }) {
                    uses_str_find = true;
                }
                match rvalue {
                    Rvalue::PtrCopy { overlapping: true, .. } if !needed_libc.contains(&"llvm.memmove") => {
                        needed_libc.push("llvm.memmove");
                    }
                    Rvalue::PtrCopy { .. } if !needed_libc.contains(&"llvm.memcpy") => {
                        needed_libc.push("llvm.memcpy");
                    }
                    Rvalue::PtrWriteBytes { .. } if !needed_libc.contains(&"llvm.memset") => {
                        needed_libc.push("llvm.memset");
                    }
                    _ => {}
                }
                if let Rvalue::ArrayLiteral(elements) = rvalue {
                    if elements.len() >= 16 && !needed_libc.contains(&"llvm.memcpy") {
                        let dest_ty = match statement {
                            Statement::Assign(dest, _) => item.mir.locals.get(dest.0 as usize).copied().unwrap_or(Ty::Unit),
                            _ => Ty::Unit,
                        };
                        if const_array_bytes(item, dest_ty, elements, &const_assigns).is_some() {
                            needed_libc.push("llvm.memcpy");
                        }
                    }
                }
                let Rvalue::Call { callee, .. } = rvalue else { continue };
                match callee {
                    Callee::Println(_) => needs_printf = true,
                    // A panic's frame and the note after its message are the
                    // runtime's, and both shapes of panic write them: the plain
                    // message here, and the sink a formatted one fills.
                    Callee::Panic(_) => needs_panic_message = true,
                    Callee::PanicFrame | Callee::PanicNote => needs_panic_frame = true,
                    Callee::Intrinsic(intrinsic) => {
                        for name in os::declarations(*intrinsic) {
                            if !needed_libc.contains(name) {
                                needed_libc.push(name);
                            }
                        }
                        // A path or name buffer is clamped with `llvm.umin` by the
                        // one helper that fills it, so every operation that uses
                        // that helper declares it — from one list, not per arm.
                        if os::uses_path_buffer(*intrinsic) && !needed_libc.contains(&"llvm.umin") {
                            needed_libc.push("llvm.umin");
                        }
                        if !used_intrinsics.contains(intrinsic) {
                            used_intrinsics.push(*intrinsic);
                        }
                    }
                    // A recursive call needs no declaration: this module is where
                    // the callee is defined.
                    // An intrinsic is emitted where it is called, so it has no
                    // symbol to declare.
                    Callee::Func(def) if item.intrinsic(*def).is_some() => {}
                    Callee::Func(def) if *def != item.def && !declared.contains(def) => {
                        let Some(sig) = item.sig(*def) else {
                            return Err(format!("a call to def {def} has no registered signature"));
                        };
                        declared.push(*def);
                        let params: Vec<String> = sig
                            .params
                            .iter()
                            .filter(|ty| moves_bytes(item, **ty))
                            .map(|ty| format!("{} noundef", item.llvm(*ty)))
                            .collect();
                        // `ccc` is LLVM's own token for the C calling convention,
                        // and it is written only where the callee is another
                        // object's C function: a declaration in an `extern "C"`
                        // block. The native encoder reads it back to choose SysV;
                        // for LLVM it is the convention it already assumed.
                        let convention = match item.c_abi.get(*def) {
                            Some(()) => "ccc ",
                            None => "",
                        };
                        declares.push_str(&format!(
                            "declare {convention}{} @{}({})\n",
                            item.llvm(sig.ret),
                            symbol_of_with(&self.prefix, item.externs, *def),
                            params.join(", ")
                        ));
                    }
                    Callee::Func(_) => {}
                    // A call through a pointer needs no declaration: the pointer is
                    // a value, and the signature is written at the call.
                    Callee::Ptr(_) | Callee::Closure(_) | Callee::Vtable { .. } => {}
                    // A bound dispatch has no symbol to declare: the instantiation
                    // that answers it names the impl's own function, and a body
                    // still holding one is this compiler's bug rather than a
                    // module to write.
                    Callee::Bound { .. } => {}
                }
            }
        }
        // A table holds the address of every method it lists, so each needs a
        // declaration carrying its real signature.
        for row in &vtables {
            let Some(table) = item.vtables.get(*row as usize) else { continue };
            for method in &table.methods {
                if *method == item.def || declared.contains(method) {
                    continue;
                }
                let Some(sig) = item.sig(*method) else {
                    return Err(format!("a vtable entry naming def {method}, which has no registered signature"));
                };
                declared.push(*method);
                let params: Vec<String> = sig.params.iter().filter(|ty| moves_bytes(item, **ty)).map(|ty| format!("{} noundef", item.llvm(*ty))).collect();
                declares.push_str(&format!(
                    "declare {} @{}({})\n",
                    item.llvm(sig.ret),
                    symbol_of_with(item.prefix, item.externs, *method),
                    params.join(", ")
                ));
            }
        }
        // Every function this module takes an address of: a function item used as a
        // value, and each closure's shim. A reference to a symbol needs its
        // declaration, and the declaration carries the real signature so LLVM can
        // check the address against the type it is used at.
        let addressed = item.addressed_defs()?;
        for def in addressed {
            if def == item.def || declared.contains(&def) {
                continue;
            }
            let Some(sig) = item.sig(def) else {
                return Err(format!("an address taken of def {def}, which has no registered signature"));
            };
            declared.push(def);
            let params: Vec<String> = sig.params.iter().filter(|ty| moves_bytes(item, **ty)).map(|ty| format!("{} noundef", item.llvm(*ty))).collect();
            declares.push_str(&format!(
                "declare {} @{}({})\n",
                item.llvm(sig.ret),
                symbol_of_with(item.prefix, item.externs, def),
                params.join(", ")
            ));
        }
        if needs_bool_words {
            ir.push_str("@.bool.true = private unnamed_addr constant [5 x i8] c\"true\\00\"\n");
            ir.push_str("@.bool.false = private unnamed_addr constant [6 x i8] c\"false\\00\"\n\n");
        }
        if needs_printf {
            declares.push_str("declare i32 @printf(ptr noundef, ...)\n");
        }
        // The intrinsics an integer method calls. A body that uses none declares
        // none, and one that uses two widths declares both.
        let mut intrinsics: Vec<String> = Vec::new();
        for block in &item.mir.blocks {
            for statement in &block.statements {
                let Statement::Assign(_, Rvalue::IntMethod { op, value, .. }) = statement else {
                    continue;
                };
                let Some(Ty::Int(int)) = operand_ty(item, value) else { continue };
                let bits = int.bits();
                let declaration = match op {
                    IntMethod::CheckedAdd
                    | IntMethod::CheckedSub
                    | IntMethod::CheckedMul
                    | IntMethod::SaturatingAdd
                    | IntMethod::SaturatingSub
                    | IntMethod::SaturatingMul
                    | IntMethod::OverflowingAdd
                    | IntMethod::OverflowingSub
                    | IntMethod::OverflowingMul
                    | IntMethod::NextPowerOfTwo
                    | IntMethod::CheckedNextPowerOfTwo
                    | IntMethod::CheckedPow
                    | IntMethod::OverflowingPow
                    | IntMethod::SaturatingPow => {
                        let step = match (op, int.signed()) {
                            (IntMethod::CheckedAdd, true)
                            | (IntMethod::SaturatingAdd, true)
                            | (IntMethod::OverflowingAdd, true) => "sadd",
                            (IntMethod::CheckedAdd, false)
                            | (IntMethod::SaturatingAdd, false)
                            | (IntMethod::OverflowingAdd, false)
                            | (IntMethod::NextPowerOfTwo, _)
                            | (IntMethod::CheckedNextPowerOfTwo, _) => "uadd",
                            (IntMethod::CheckedSub, true) | (IntMethod::SaturatingSub, true) | (IntMethod::OverflowingSub, true) => "ssub",
                            (IntMethod::CheckedSub, false) | (IntMethod::SaturatingSub, false) | (IntMethod::OverflowingSub, false) => "usub",
                            (_, true) => "smul",
                            _ => "umul",
                        };
                        format!(
                            "declare {{ i{bits}, i1 }} @llvm.{step}.with.overflow.i{bits}(i{bits}, i{bits})\n"
                        )
                    }
                    IntMethod::TrailingZeros => format!("declare i{bits} @llvm.cttz.i{bits}(i{bits}, i1)\n"),
                    IntMethod::LeadingZeros => format!("declare i{bits} @llvm.ctlz.i{bits}(i{bits}, i1)\n"),
                    IntMethod::CountOnes => format!("declare i{bits} @llvm.ctpop.i{bits}(i{bits})\n"),
                    _ => continue,
                };
                if !intrinsics.contains(&declaration) {
                    intrinsics.push(declaration);
                }
            }
        }
        for declaration in intrinsics {
            declares.push_str(&declaration);
        }
        // The float methods emitted as LLVM intrinsics — `fabs`, `floor`, `ceil`
        // and `sqrt` — at the width of the value they are called on. A module that
        // uses one declares it, the same way the integer methods above do.
        for block in &item.mir.blocks {
            for statement in &block.statements {
                let Statement::Assign(_, Rvalue::FloatMethod { op, value }) = statement else {
                    continue;
                };
                let name = match op {
                    busty_mir::FloatMethod::Abs => "fabs",
                    busty_mir::FloatMethod::Floor => "floor",
                    busty_mir::FloatMethod::Ceil => "ceil",
                    busty_mir::FloatMethod::Sqrt => "sqrt",
                    busty_mir::FloatMethod::Trunc => "trunc",
                    busty_mir::FloatMethod::Round => "round",
                    _ => continue,
                };
                let declaration = match operand_ty(item, value) {
                    Some(Ty::Float(FloatTy::F32)) => format!("declare float @llvm.{name}.f32(float)\n"),
                    _ => format!("declare double @llvm.{name}.f64(double)\n"),
                };
                if !declares.contains(&declaration) {
                    declares.push_str(&declaration);
                }
            }
        }
        // The runtime checks an index and a subslice need: which panic functions
        // this module's bodies can reach, and their definitions. They are internal
        // to the module because every item is its own module here, and a program
        // that never indexes emits none of them.
        let panics = panic_kinds(item);
        // What a panic unwinding through this frame releases, and the record the
        // walker finds it by. A local whose type has no glue has nothing to
        // release; a zero-sized one has no storage, but its destructor is still
        // what an unwind owes — a guard that only runs on the normal path is
        // missing exactly where it matters most.
        let unwind: Vec<(Local, Option<Local>, Option<Local>)> = item
            .mir
            .unwind
            .iter()
            .filter(|entry| {
                let ty = item.mir.locals[entry.local.0 as usize];
                match irwrite::is_void(item, ty) {
                    true => entry.flag.is_some() && needs_glue(item, ty),
                    false => match entry.flag {
                        Some(_) => needs_glue(item, ty),
                        None => matches!(ty, Ty::Vec { .. }),
                    },
                }
            })
            .map(|entry| (entry.local, entry.flag, entry.from))
            .collect();
        // A release the cleanup runs itself — a vector's `free`, or a box's, which
        // the cleanup calls directly rather than through a type's glue — needs the
        // allocator family declared even when the body never allocates or frees
        // anything: `fn take(b: Box<T>) { panic!("…") }` diverges before its own
        // drop, and the only `free` in that module is the unwind's.
        let unwind_frees = unwind.iter().any(|(local, flag, _)| {
            let ty = item.mir.locals[local.0 as usize];
            flag.is_none() || frees_heap_directly(ty)
        });
        // A panic runs the frame records before it ends the process, so a module
        // that can panic, or that keeps a local a panic would release, carries the
        // walker: the head of the record chain, the guard that stops a second
        // unwind, and the walk itself.
        let has_catch = item.mir.blocks.iter().any(|block| {
            block.statements.iter().any(|s| matches!(s, Statement::Assign(_, Rvalue::CatchUnwind { .. })))
        });

        // One glue function per type that owns something. A type reached only
        // through a box is one of these too: the caller loads the address and
        // calls in, so a cyclic layout costs a call rather than the compiler's
        // stack.
        let glue_defs: Vec<DefId> = {
            let mut defs: Vec<DefId> = Vec::new();
            for def in adts.iter().copied() {
                if !defs.contains(&def) && needs_glue(item, Ty::Adt(def)) {
                    defs.push(def);
                }
            }
            // A list drains its nodes by releasing each element out of the slot it
            // was popped into, so the element's own glue is this module's even when
            // the body never names the element: `LinkedList<H>` names `H` only
            // through the list's argument. The walk is a worklist because the
            // element can be a list itself.
            let mut at = 0;
            while at < defs.len() {
                let def = defs[at];
                at += 1;
                if item.builtin_kind(def) != Some(busty_store::BuiltinKind::LinkedList) {
                    continue;
                }
                let Some(elem) = item.builtin_row(def).and_then(|row| row.args.first().copied()) else { continue };
                if let Ty::Adt(inner) = elem {
                    if !defs.contains(&inner) && needs_glue(item, elem) {
                        defs.push(inner);
                    }
                }
            }
            // A vtable's dropper runs the concrete type's glue, so the type a table
            // in this module is built for needs its glue here whether or not the
            // body names it: an object built and passed away is dropped elsewhere.
            for row in &vtables {
                let Some(table) = item.vtables.get(*row as usize) else { continue };
                // The entries of a builtin's table are ordinary free functions, so
                // the dropper is all a builtin's table asks of this list — and only
                // a struct or an enum has a glue row to name here.
                let Ty::Adt(def) = table.concrete else { continue };
                if !defs.contains(&def) && needs_glue(item, table.concrete) {
                    defs.push(def);
                }
            }
            defs
        };
        // Allocation is libc's: a box is one `malloc`, and a drop is one `free`.
        // A glue function can call `free` in a module whose own body never does —
        // a borrow-only accessor over a box-owning struct still emits that type's
        // glue — so the declaration follows the glue as well as the body.
        let glue_frees = glue_defs.iter().any(|def| adt_frees(item, *def, &mut Vec::new()));
        // Whether any glue this module emits pushes an unwind record, which decides
        // whether the module carries the walker at all: a release that runs inside
        // a call is resumed by the called function's own record, and the called
        // function can only carry one when the runtime is in this module.
        let glue_unwind = {
            let mut seen = Vec::new();
            glue_defs.iter().any(|def| release_can_panic(item, Ty::Adt(*def), &mut seen))
                || item.mir.locals.iter().any(|ty| release_can_panic(item, *ty, &mut seen))
        };
        let needs_unwind = !unwind.is_empty()
            || !panics.is_empty()
            || needs_panic_message
            || needs_panic_intrinsic
            || has_catch
            || used_intrinsics.contains(&Intrinsic::Exit)
            || glue_unwind;
        // A table's dropper ends in `free`, so a module that builds one needs the
        // allocator's declarations even when its own body never allocates.
        let needs_heap = glue_frees || !vtables.is_empty() || item.mir.blocks.iter().any(|block| {
            block.statements.iter().any(|statement| match statement {
                Statement::Drop(place) => {
                    let ty = item.mir.locals.get(place.local.0 as usize).copied();
                    ty.is_some_and(|ty| needs_glue(item, ty))
                }
                Statement::Assign(_, Rvalue::Heap(_) | Rvalue::BoxSliceFrom(_) | Rvalue::VecFromSlice(_) | Rvalue::BorrowedElems(_)) | Statement::FreeBox(_) => true,
                // A release the carried body brings in frees a buffer with `free`,
                // even when this module allocates nothing of its own.
                Statement::DropVec { .. } | Statement::ReleaseVec { .. } => true,
                _ => false,
            })
        });
        // The `Vec` runtime, the formatter's sink and the box allocator all free
        // what they allocate, and two declarations of `malloc` in one module are a
        // redefinition `llc` rejects: the family is declared once, for whichever
        // of them asked first.
        if uses_string_heap {
            needs_allocator = true;
            if !needed_libc.contains(&"llvm.memcpy") {
                needed_libc.push("llvm.memcpy");
            }
        }
        if needs_heap || needs_allocator || unwind_frees || has_catch || !used_intrinsics.is_empty() {
            declares.push_str("declare ptr @malloc(i64 noundef)\n");
            declares.push_str("declare ptr @realloc(ptr noundef, i64 noundef)\n");
            declares.push_str("declare void @free(ptr noundef)\n");
            declares.push_str("declare void @abort()\n");
        } else if needs_unwind {
            // The walker's guard aborts, as rustc's unwinder does: a panic inside a
            // cleanup during a cleanup has nowhere to unwind to.
            declares.push_str("declare void @abort()\n");
        }
        // The map runtime's entry points, once, in every module whose body calls
        // one. They are defined in `hashmap_runtime.c`, which the link step
        // compiles beside the program.
        if used_intrinsics.iter().copied().any(hashmap::is_map)
            || glue_defs.iter().any(|def| hashmap::is_map_adt(item, *def))
        {
            for declaration in hashmap::DECLARATIONS {
                declares.push_str(declaration);
                declares.push('\n');
            }
        }
        if uses_btree_ops || used_intrinsics.iter().copied().any(btree::is_btree)
            || glue_defs.iter().any(|def| btree::is_btree_adt(item, *def))
        {
            for declaration in btree::DECLARATIONS {
                declares.push_str(declaration);
                declares.push('\n');
            }
        }
        if uses_list || glue_defs.iter().any(|def| list::is_list_adt(item, *def)) {
            for declaration in list::DECLARATIONS {
                declares.push_str(declaration);
                declares.push('\n');
            }
        }
        if used_intrinsics.iter().copied().any(vecdeque::is_deque)
            || glue_defs.iter().any(|def| vecdeque::is_deque_adt(item, *def))
        {
            for declaration in vecdeque::DECLARATIONS {
                declares.push_str(declaration);
                declares.push('\n');
            }
        }
        if uses_vec_eq {
            declares.push_str("declare i32 @busty_vec_eq(ptr noundef, i64 noundef, ptr noundef, i64 noundef, i64 noundef, i64 noundef)\n");
            declares.push_str("declare i32 @busty_vec_cmp(ptr noundef, i64 noundef, ptr noundef, i64 noundef, i64 noundef, i64 noundef)\n");
        }
        if uses_elem_eq {
            declares.push_str("declare i32 @busty_elem_eq(ptr noundef, ptr noundef, i64 noundef, i64 noundef)\n");
        }
        if uses_str_join {
            declares.push_str("declare ptr @busty_str_join(ptr noundef, i64 noundef, i64 noundef, ptr noundef, i64 noundef, ptr noundef, ptr noundef)\n");
        }
        if used_intrinsics.contains(&Intrinsic::StrReplace) || uses_str_replace {
            declares.push_str("declare ptr @busty_str_replace(ptr noundef, i64 noundef, ptr noundef, i64 noundef, ptr noundef, i64 noundef, ptr noundef, ptr noundef)\n");
        }
        if uses_str_ascii_case {
            declares.push_str("declare ptr @busty_str_ascii_case(ptr noundef, i64 noundef, i32 noundef, ptr noundef, ptr noundef)\n");
        }
        if uses_str_repeat {
            declares.push_str("declare ptr @busty_str_repeat(ptr noundef, i64 noundef, i64 noundef, ptr noundef, ptr noundef)\n");
        }
        if uses_str_find {
            declares.push_str("declare i64 @busty_str_find(ptr noundef, i64 noundef, ptr noundef, i64 noundef)\n");
            declares.push_str("declare i64 @busty_str_rfind(ptr noundef, i64 noundef, ptr noundef, i64 noundef)\n");
        }
        if used_str_trim {
            declares.push_str("declare ptr @busty_str_trim(ptr noundef, i64 noundef, ptr noundef, i64 noundef)\n");
        }
        if used_str_test {
            declares.push_str("declare i32 @busty_str_test(ptr noundef, i64 noundef, ptr noundef, i64 noundef, i64 noundef)\n");
        }
        if has_catch {
            // The checkpoint's `setjmp` is called inline here, in the guarded
            // function's own frame — see `std_runtime.c` for why a wrapped
            // call resumes into a popped frame. Only the longjmp is a leaf.
            declares.push_str("declare i32 @_setjmp(ptr noundef)\n");
            declares.push_str("declare void @busty_catch_longjmp(ptr noundef)\n");
        }
        // One declaration per `Drop::drop` this crate has: its body is an ordinary
        // item's, and glue calls it as a function taking `&mut self`.
        for (_, method) in item.drops {
            // A method already declared — or defined here — must not be declared
            // again: LLVM refuses a module that names one function twice.
            if *method == item.def || declared.contains(method) {
                continue;
            }
            declared.push(*method);
            declares.push_str(&format!(
                "declare void @{}(ptr noundef)\n",
                drop_symbol(item, *method)
            ));
        }
        needed_libc.sort_unstable();
        needed_libc.dedup();
        for name in needed_libc {
            // The `core::fmt` runtime declares `write`, `snprintf`, `exit` and
            // `llvm.memcpy` itself; a second declaration of any of them is a module
            // `llc` rejects, so the spelling already in the module stands. `exit` is
            // the formatter's only when it asked for it: a program whose `Err`
            // unwraps has to declare it even when it also prints.
            let from_runtime = match name {
                "exit" => used_intrinsics.contains(&Intrinsic::Exit),
                "llvm.memcpy" | "write" => !used_intrinsics.is_empty(),
                _ => false,
            };
            if from_runtime {
                continue;
            }
            declares.push_str(libc_declaration(name));
        }
        // `env::args_os` reads the argument table `main` captured into these two
        // globals. That resolves at link under the native encoder and is
        // `use of undefined value '@busty_argc'` to an LLVM parser, so a module
        // that is not `main` says where they come from.
        if used_intrinsics.contains(&Intrinsic::ArgsOs) && item.symbol != "main" {
            declares.push_str("@busty_argc = external global i32\n@busty_argv = external global ptr\n");
        }
        ir.push_str(&declares);
        if !declares.is_empty() {
            ir.push('\n');
        }
        // A body that starts a thread calls back through the closure's own shim,
        // whose signature only the instantiation at the call site knows: the
        // trampoline `pthread_create` starts is written beside the function that
        // spawns, and its name carries this instantiation's.
        let trampolines = thread_trampolines(item)?;
        if !trampolines.is_empty() {
            ir.push_str(&trampolines);
            ir.push('\n');
        }

        // The aggregate glues this module emits: seeded with every type the
        // module names and grown by the tuples and arrays the body and the glues
        // ask for. They are emitted after the body, so a shape a release reaches
        // can add itself while the module is being written; a call to a function
        // defined later in the module is an ordinary forward reference.
        let mut glues = Glues::default();
        for def in &glue_defs {
            glues.request(GlueShape::Adt(*def));
        }
        // One table per trait object this body builds. Slot 0 is the dropper for the
        // concrete type — the only code that knows how big the allocation is — and
        // slots 1..=n are the flattened trait methods, in the order the resolver
        // numbered. The table is private to this module, so two modules that build
        // the same object emit two copies and the linker never sees a conflict; the
        // functions it names are not, because a method's body belongs to its own
        // item's object.
        for row in used_vtables(item) {
            let Some(table) = item.vtables.get(row as usize) else {
                return Err(format!("a trait object naming vtable {row}, which is not declared"));
            };
            let size_at = vtable_size_symbol(item.prefix, row);
            let mut entries = vec![
                format!("ptr @{}", vtable_drop_symbol(item.prefix, row)),
                format!("ptr @{size_at}"),
                format!("ptr @{}", vtable_drop_value_symbol(item.prefix, row)),
            ];
            for method in &table.methods {
                entries.push(format!("ptr @{}", symbol_of_with(item.prefix, item.externs, *method)));
            }
            { crate::text::w(format_args!("define internal void @{}(ptr noundef %p) {{\n", vtable_drop_symbol(item.prefix, row)), ir); };
            let mut drop_temps = TempCounter { next: 0, scratch: Vec::new(), stem: "v" };
            let mut body = String::new();
            // A type whose fields own nothing has no glue function to call; the
            // allocation is still the object's to release.
            if needs_glue(item, table.concrete) {
                emit_drop(item, table.concrete, "%p".to_owned(), &mut drop_temps, &mut body, &mut glues)?;
            }
            // A payload with no bytes was never allocated: `Box::new` stores the
            // alignment word as the object's address, so slot 0 is handed that word
            // — `0x1` at alignment 1 — and not a block. Its release is nothing at
            // all, because a zero-size allocation needs no deallocation, and the
            // `free` of it is the one way this goes wrong loudly. The frame's own
            // box release skips the same case; this is the only other code that
            // knows the concrete type and so the only other place that can ask.
            if zero_sized_align(item, table.concrete).is_none() {
                body.push_str("  call void @free(ptr %p)\n");
            }
            ir.push_str("entry:\n");
            let slots = drop_temps.take_scratch();
            ir.push_str(&slots);
            ir.push_str(&body);
            ir.push_str("  ret void\n}\n\n");
            // The value's own destructor, without the block: a counted handle's
            // payload goes at the last strong count and the block at the last weak
            // one, so the two are separate code and the table names both.
            { crate::text::w(format_args!("define internal void @{}(ptr noundef %p) {{\n", vtable_drop_value_symbol(item.prefix, row)), ir); };
            let mut value_temps = TempCounter { next: 0, scratch: Vec::new(), stem: "w" };
            let mut value_body = String::new();
            if needs_glue(item, table.concrete) {
                emit_drop(item, table.concrete, "%p".to_owned(), &mut value_temps, &mut value_body, &mut glues)?;
            }
            ir.push_str("entry:\n");
            let value_slots = value_temps.take_scratch();
            ir.push_str(&value_slots);
            ir.push_str(&value_body);
            ir.push_str("  ret void\n}\n\n");
            { crate::text::w(format_args!("@{} = private constant i64 {}\n", size_at, size_of(item, table.concrete)), ir); };
            { crate::text::w(format_args!("@{} = private constant [{} x ptr] [{}]\n\n", vtable_symbol(item.prefix, row), entries.len(), entries.join(", ")), ir); };
        }
        // The runtime checks an index and a subslice need: which panic functions
        // this module's bodies can reach, and their definitions. They are internal
        // to the module because every item is its own module here, and a program
        // that never indexes emits none of them.
        let panics = panic_kinds(item);
        // A panic writes its bytes with `fputs` — which does not read a `%` in the
        // message as a specifier — or, for the checked kinds, with `fprintf`.
        // `@stderr` and `@exit` are declared once here for the runtime checks and
        // for a panic alike: a function that both bounds-checks and asserts must
        // not declare either of them twice, because a duplicate declaration is a
        // module `llc` refuses.
        if !panics.is_empty() || needs_panic_message || needs_panic_frame {
            ir.push_str("@stderr = external global ptr\n");
            ir.push_str("declare i32 @fprintf(ptr, ...)\n");
            ir.push_str("declare i32 @fputs(ptr noundef, ptr noundef)\n");
            ir.push_str("declare i32 @getpid()\n");
            ir.push_str(PANIC_FRAME_RUNTIME);
        }
        if !panics.is_empty() {
            for name in &panics {
                ir.push_str(&panic_helper(name));
            }
            ir.push('\n');
        }
        if needs_unwind {
            if !unwind.is_empty() {
                // The record: the previous frame's, this frame's cleanup, then the
                // address of each droppable local and of the flag that says it is
                // still there.
                { crate::text::w(format_args!("%uw.rec = type {{ ptr, ptr, [{} x ptr], [{} x ptr], [{} x ptr] }}\n", unwind.len(), unwind.len(), unwind.len()), ir); };
            }
            ir.push_str(UNWIND_RUNTIME);
            ir.push('\n');
            if has_catch {
                ir.push_str(CATCH_RUNTIME);
                ir.push('\n');
            }
            if !unwind.is_empty() {
                // A stem of its own: this function is written into the same module as
                // the body, and the store-width check cannot tell one function's
                // `%t7` from another's. Not `u`, which is this function's own label
                // prefix — a value and a label share one namespace in the text, and
                // clang rejects `%u0` beside `u0:`.
                let mut cleanup = TempCounter { next: 0, scratch: Vec::new(), stem: "cl" };
                let mut body = String::new();
                let entries: Vec<(RecordRelease, bool, bool)> = unwind
                    .iter()
                    .map(|(local, flag, from)| {
                        (
                            RecordRelease::Value(item.mir.locals[local.0 as usize]),
                            flag.is_some(),
                            from.is_some(),
                        )
                    })
                    .collect();
                emit_record_cleanup(item, &entries, "%record", "%uw.rec", &mut cleanup, &mut body, &mut glues)?;
                // The record's shape is this module's, so its cleanup is internal
                // and the walker reaches it through the pointer the record carries.
                ir.push_str("define internal void @__busty_unwind_cleanup(ptr %record) {\n");
                ir.push_str("entry:\n");
                ir.push_str(&cleanup.take_scratch());
                ir.push_str(&body);
                ir.push_str("}\n\n");
            }
        }

        // A 128-bit write needs the decimal routine below rather than `snprintf`:
        // the C vararg it would pass has no 128-bit integer type. Whether one is
        // used is a property of the body, so it is read here.
        let wide_int = item.mir.blocks.iter().any(|block| {
            block.statements.iter().any(|statement| {
                let Statement::Assign(_, Rvalue::Call { callee: Callee::Intrinsic(id), args }) = statement else {
                    return false;
                };
                matches!(id, Intrinsic::WriteInt | Intrinsic::WriteUint)
                    && args.get(1).and_then(|arg| operand_ty(item, arg)).is_some_and(|ty| {
                        matches!(ty, Ty::Int(int) if int.bits() == 128)
                    })
            })
        });
        if !used_intrinsics.is_empty() {
            ir.push_str(&fmt_runtime(&used_intrinsics, wide_int));
            ir.push('\n');
        }
        if uses_char_decode {
            ir.push_str(STR_CHAR_RUNTIME);
            ir.push('\n');
        }
        if uses_char_encode || used_intrinsics.contains(&Intrinsic::CharEncodeUtf8) {
            ir.push_str(STR_CHAR_ENCODE);
            ir.push('\n');
        }

        let is_main = item.symbol == "main";
        // The generated `main` captures the process's argument table into
        // module globals (`env::args_os` reads them; a library item in
        // another module references the same names and resolves at link).
        if is_main {
            ir.push_str("@busty_argc = global i32 0\n@busty_argv = global ptr null\n");
        }
        let params: Vec<String> = match is_main {
            true => vec![
                "i32 noundef %busty_argc_in".to_owned(),
                "ptr noundef %busty_argv_in".to_owned(),
            ],
            false => (0..item.mir.params)
            .filter_map(|index| {
                let ty = item.mir.locals.get(index as usize).copied().unwrap_or(Ty::Unit);
                moves_bytes(item, ty).then(|| format!("{} noundef %p{index}", item.llvm(ty)))
            })
            .collect()
        };
        // `main` returns `int` to the C runtime whatever this compiler's `()` is:
        // a `void main` would leave the exit status to whatever the caller's
        // register held.
        let ret_ty = match is_main {
            true => "i32".to_owned(),
            false => item.llvm(item.mir.ret),
        };
        { crate::text::w(format_args!("define {} @{}({}) {{\n", ret_ty, item.symbol, params.join(", ")), ir); };
        ir.push_str("entry:\n");
        for index in 0..item.mir.locals.len() {
            let ty = item.mir.locals[index];
            if irwrite::is_void(item, ty) {
                continue;
            }
            ir.push_str("  %l");
            irwrite::dec(&mut ir, index as u64);
            // A `static`'s local is not a frame slot: it is the address of the one
            // global the whole program shares, so every read and write through the
            // local reaches that place rather than a copy of it.
            if let Some(row) = global_local(item, index as u32) {
                let global = item.globals.get(row as usize).ok_or_else(|| format!("a static names row {row}, which the store does not hold"))?;
                ir.push_str(" = getelementptr i8, ptr @");
                ir.push_str(&global_symbol(item, global));
                ir.push_str(", i64 0\n");
                continue;
            }
            ir.push_str(" = alloca ");
            irwrite::ty(&mut ir, item, ty);
            // A union is declared as a byte array, whose own alignment is 1: the
            // alignment its fields need has to be written, or a `u64` field would be
            // stored through a one-aligned pointer.
            if matches!(ty, Ty::Adt(def) if item.layout(def).is_some_and(|layout| layout.union)) {
                { crate::text::w(format_args!(", align {}", align_of(item, ty)), ir); };
            }
            ir.push('\n');
        }
        for index in 0..item.mir.params {
            let ty = item.mir.locals[index as usize];
            if irwrite::is_void(item, ty) {
                continue;
            }
            ir.push_str("  store ");
            irwrite::ty(&mut ir, item, ty);
            ir.push_str(" %p");
            irwrite::dec(&mut ir, index as u64);
            ir.push_str(", ptr %l");
            irwrite::dec(&mut ir, index as u64);
            ir.push('\n');
        }
        // After the allocas and the parameter spills: the capture is the
        // entry block's own work, and llc keeps the incoming values in
        // their spill slots by the time it gets here.
        if is_main {
            ir.push_str("  store i32 %busty_argc_in, ptr @busty_argc\n");
            ir.push_str("  store ptr %busty_argv_in, ptr @busty_argv\n");
        }
        // A drop flag says whether the binding it guards still holds a value, and
        // a frame can be entered by a path that never runs the store which sets
        // it: the constructor shims (`Rc::new`, `Arc::new`) move their parameter
        // into the intrinsic and never own it again, so nothing stores the flag
        // and the epilogue read it from whatever the frame held. Half the answers
        // that gives are a second free of a buffer the block already owns, so
        // every flag starts at `false` — "this frame owns nothing yet" — and the
        // stores that make it `true` are the ones a binding's own lowering emits.
        let mut flags = std::collections::BTreeSet::new();
        for entry in &item.mir.unwind {
            if let Some(flag) = entry.flag {
                flags.insert(flag.0);
            }
        }
        for index in &flags {
            if let Some(ty) = item.mir.locals.get(*index as usize) {
                if matches!(*ty, Ty::Bool) {
                    ir.push_str("  store i1 false, ptr %l");
                    irwrite::dec(&mut ir, *index as u64);
                    ir.push_str("\n");
                }
            }
        }
        // A vector, a string or an option local starts empty: no buffer, no length,
        // no capacity, and `None`. That is what makes a free of one that a path
        // never wrote a no-op rather than a free of whatever the slot held, which
        // is the drop flag this build does not have.
        for index in item.mir.params as usize..item.mir.locals.len() {
            let ty = item.mir.locals[index];
            // A `static`'s local is not a slot this frame owns: zeroing it would
            // overwrite the one place the program's initialiser was written to.
            if global_local(item, index as u32).is_some() {
                continue;
            }
            let empty = match ty {
                Ty::Vec { .. } | Ty::String => Some("zeroinitializer".to_owned()),
                // `None` is the unused pattern where the option has one — not
                // zero, which for a `char` payload is a value.
                Ty::Option { .. } | Ty::OptRef { .. } => Some(match busty_store::option_niche(ty, item.layouts) {
                    Some(niche) => niche_none_text(item, item.llvm(ty).as_str(), niche),
                    None => "zeroinitializer".to_owned(),
                }),
                _ => None,
            };
            if let Some(empty) = empty {
                ir.push_str("  store ");
                irwrite::ty(&mut ir, item, ty);
                ir.push(' ');
                ir.push_str(&empty);
                ir.push_str(", ptr %l");
                irwrite::dec(&mut ir, index as u64);
                ir.push_str("\n");
            }
        }
        // The record a panic finds this frame by, pushed before the first block
        // runs: the previous frame's record, this frame's cleanup, then the address
        // of each droppable local and of the flag that says it is still there. The
        // header is the same two words in every module, so one walker serves every
        // frame shape.
        if !unwind.is_empty() {
            ir.push_str("  %uwrec = alloca %uw.rec\n");
            for (index, (local, flag, from)) in unwind.iter().enumerate() {
                { crate::text::w(format_args!("  %uwv{} = getelementptr inbounds %uw.rec, ptr %uwrec, i32 0, i32 2, i32 {}\n", index, index), ir); };
                // A zero-sized binding has no slot: the address its release takes
                // is rustc's dangling one, at the type's own alignment. The entry
                // names it the same way the drop statement does, so the walker can
                // call the glue with an address that names nothing and is read by
                // nobody.
                let address = match irwrite::is_void(item, item.mir.locals[local.0 as usize]) {
                    true => {
                        { crate::text::w(format_args!("  %uwz{} = inttoptr i64 {} to ptr\n", index, align_of(item, item.mir.locals[local.0 as usize]).max(1)), ir); };
                        format!("%uwz{index}")
                    }
                    false => format!("%l{}", local.0),
                };
                { crate::text::w(format_args!("  store ptr {}, ptr %uwv{}\n", address, index), ir); };
                { crate::text::w(format_args!("  %uwf{} = getelementptr inbounds %uw.rec, ptr %uwrec, i32 0, i32 3, i32 {}\n", index, index), ir); };
                match flag {
                    Some(flag) => {
                        { crate::text::w(format_args!("  store ptr %l{}, ptr %uwf{}\n", flag.0, index), ir); };
                        // A flag starts out false: a binding whose `let` the panic
                        // never reached holds nothing to release.
                        { crate::text::w(format_args!("  store i1 false, ptr %l{}\n", flag.0), ir); };
                    }
                    None => { crate::text::w(format_args!("  store ptr null, ptr %uwf{}\n", index), ir); },
                }
                // A vector a by-value `for` was walking down releases only the tail
                // it never reached: the address of the count says where that tail
                // begins, read at the panic rather than here.
                { crate::text::w(format_args!("  %uwc{} = getelementptr inbounds %uw.rec, ptr %uwrec, i32 0, i32 4, i32 {}\n", index, index), ir); };
                match from {
                    Some(from) => { crate::text::w(format_args!("  store ptr %l{}, ptr %uwc{}\n", from.0, index), ir); },
                    None => { crate::text::w(format_args!("  store ptr null, ptr %uwc{}\n", index), ir); },
                }
            }
            ir.push_str("  %uwprev = load ptr, ptr @busty_unwind_top\n");
            ir.push_str("  store ptr %uwprev, ptr %uwrec\n");
            ir.push_str("  %uwfn = getelementptr inbounds %uw.rec, ptr %uwrec, i32 0, i32 1\n");
            ir.push_str("  store ptr @__busty_unwind_cleanup, ptr %uwfn\n");
            ir.push_str("  store ptr %uwrec, ptr @busty_unwind_top\n");
        }
        // Where a statement's own slots will be spliced in: after the last local's
        // declaration and before the branch into the first block.
        let after_locals = ir.len();
        ir.push_str("  br label %b0\n");

        // `%t{n}` names the temporaries a statement produces; the count is per
        // module, so two blocks never reuse one.
        let mut temps = TempCounter::default();
        // The constant arrays this body's statements name: each becomes one
        // private byte global after the function, copied into its local with a
        // single `llvm.memcpy` where it is built.
        let mut const_globals: Vec<Vec<u8>> = Vec::new();
        let const_dead = const_dead_locals(item, &const_assigns);
        // The one `catch_unwind` checkpoint armed but not yet disarmed, if
        // any: (record variable, the fresh call label, the caught block's
        // label). Nesting is out of scope for this lowering — an inner arm
        // overwrites the outer one, whose record then leaks disarmed — so a
        // program that nests `catch_unwind` is refused in typeck instead.
        let mut catch_open: Option<(String, String, String)> = None;
        for (index, block) in item.mir.blocks.iter().enumerate() {
            ir.push('b');
            irwrite::dec(&mut ir, index as u64);
            ir.push_str(":\n");
            for (at, statement) in block.statements.iter().enumerate() {
                // The place a check on this statement reports, when it is one that
                // can end the process: the frame a reader sees names it. ` ` reads
                // as an empty place in a frame, which a check with no recorded site
                // only reaches from a body no lowering produced.
                let site = panic_place(item, index as u32, at as u32);
                let site = site.as_deref().unwrap_or("null");
                let (dest, rvalue) = match statement {
                    Statement::Assign(dest, rvalue) => (dest, rvalue),
                    Statement::Store { place, value } => {
                        let (pointer, ty) = place_address(item, place, &mut temps, &mut ir)?;
                        let (written, _) = value_of(item, value, &mut temps, &mut ir)?;
                        // A write that replaces what a place held releases the old
                        // value in MIR, which reads it out into a temporary before the
                        // store and drops that, so the release survives a `Drop::drop`
                        // that panics mid-write. Releasing the slot again here would
                        // run the old value's glue a second time.
                        if !irwrite::is_void(item, ty) {
                            ir.push_str("  store ");
                            irwrite::ty(&mut ir, item, ty);
                            ir.push(' ');
                            ir.push_str(&written);
                            ir.push_str(", ptr ");
                            ir.push_str(&pointer);
                            ir.push('\n');
                        }
                        continue;
                    }
                    // A slot a move emptied: zeroes are the value that owns
                    // nothing, so whatever glue walks this place later — the
                    // parent's at the end of the scope, or the frame's as a panic
                    // unwinds through it — finds a null buffer, a false tag or a
                    // null box and releases nothing.
                    Statement::Inert(place) => {
                        let root = item.mir.locals.get(place.local.0 as usize).copied().unwrap_or(Ty::Unit);
                        if irwrite::is_void(item, root) {
                            continue;
                        }
                        let (pointer, ty) = place_address(item, place, &mut temps, &mut ir)?;
                        ir.push_str("  store ");
                        irwrite::ty(&mut ir, item, ty);
                        ir.push_str(" zeroinitializer, ptr ");
                        ir.push_str(&pointer);
                        ir.push('\n');
                        continue;
                    }
                    // The value's glue, read from the place's address: a box frees
                    // its allocation, and owned fields are released through it.
                    Statement::Drop(place) => {
                        // A value with no storage has no address to drop *through*,
                        // but it can still own a destructor: a zero-sized type with
                        // a `Drop` impl is the scope-guard shape, and rustc runs it
                        // at the end of the scope and at an explicit `drop`. Every
                        // projection out of a zero-sized place is zero-sized too, so
                        // the type dropped here is the root's.
                        let root = item.mir.locals.get(place.local.0 as usize).copied().unwrap_or(Ty::Unit);
                        if irwrite::is_void(item, root) {
                            if needs_glue(item, root) {
                                let pointer = dangling_address(item, root, &mut temps, &mut ir);
                                emit_drop(item, root, pointer, &mut temps, &mut ir, &mut glues)?;
                            }
                            continue;
                        }
                        // The type dropped is the place's, not its root local's: a
                        // field assignment drops the field.
                        let (pointer, ty) = place_address(item, place, &mut temps, &mut ir)?;
                        if !needs_glue(item, ty) {
                            continue;
                        }
                        emit_drop(item, ty, pointer, &mut temps, &mut ir, &mut glues)?;
                        continue;
                    }
                    // The value was moved out of the box: its allocation is
                    // released, and its glue belongs to the binding it moved into.
                    Statement::FreeBox(place) => {
                        let (pointer, ty) = place_address(item, place, &mut temps, &mut ir)?;
                        // A box of a type with no size releases the same one word a
                        // box does: the first of its pair is the allocation.
                        match ty {
                            Ty::Box(row) => {
                                // A box of a type with no size holds the alignment
                                // word rather than a block, and the release of
                                // nothing at all is no release: the `free` of that
                                // address is the one way this goes wrong loudly.
                                let pointee = item.pointees.get(row as usize).copied();
                                if pointee.and_then(|pointee| zero_sized_align(item, pointee)).is_some() {
                                    continue;
                                }
                                let allocation = temps.next();
                                irwrite::load_ty(ir, &allocation, "ptr", &pointer);
                                { crate::text::w(format_args!("  call void @free(ptr %{})\n", allocation), ir); };
                            }
                            Ty::BoxUnsized(_) => {
                                let pair = temps.next();
                                crate::text::w(format_args!("  %{pair} = load {{ ptr, i64 }}, ptr {pointer}\n"), ir);
                                let allocation = temps.next();
                                crate::text::w(format_args!("  %{allocation} = extractvalue {{ ptr, i64 }} %{pair}, 0\n"), ir);
                                { crate::text::w(format_args!("  call void @free(ptr %{})\n", allocation), ir); };
                            }
                            other => {
                                return Err(format!("a box's release on a `{}`, which holds no box", other.name()));
                            }
                        }
                        continue;
                    }
                    Statement::StoreIndex { base, index, value } => {
                        let (pointer, element_ty) = checked_element(item, base, index, &mut temps, &mut ir, site)?;
                        // The element the store overwrites is released first, as
                        // an assignment to a local releases what it held. An
                        // element is released by the owner of the slot, so a
                        // `String` the slot holds gives its buffer back here.
                        if sequence_element_glue(item, element_ty) {
                            emit_drop(item, element_ty, pointer.clone(), &mut temps, &mut ir, &mut glues)?;
                        }
                        let (written, ty) = value_of(item, value, &mut temps, &mut ir)?;
                        if !irwrite::is_void(item, ty) {
                            ir.push_str("  store ");
                            irwrite::ty(&mut ir, item, ty);
                            ir.push(' ');
                            ir.push_str(&written);
                            ir.push_str(", ptr ");
                            ir.push_str(&pointer);
                            ir.push('\n');
                        }
                        continue;
                    }
                    Statement::Push { base, value } => {
                        emit_push(item, base, value, &mut temps, &mut ir, site)?;
                        continue;
                    }
                    // `v.reserve(n)`: the length plus the ask, grown by the policy
                    // `push` uses — the one place that knows the element's size.
                    Statement::Reserve { base, additional } => {
                        let (written, _) = value_of(item, additional, &mut temps, &mut ir)?;
                        // The element's size is the *vector's*, never the count's:
                        // `reserve` takes a `usize`, and taking the element from the
                        // argument sized every reservation as if the vector held
                        // `usize`s — a `Vec<P>` of a 16-byte struct reserved that way
                        // allocates half what four pushes need and corrupts the heap
                        // on the fifth.
                        let (_, place_ty) = place_address(item, base, &mut temps, &mut ir)?;
                        // A `String`'s buffer is the same three words a `Vec<u8>`'s
                        // is, so its element is one byte by definition rather than
                        // read off anything: `reserve` on a string reserves bytes.
                        let elem = match place_ty {
                            Ty::Vec { elem } => elem,
                            Ty::String => busty_store::ElemTy::Int(busty_store::IntTy::U8),
                            _ => return Err(format!("a reserve on `{}`, which holds no vector", place_ty.name())),
                        };
                        let (_, len_slot, _, _) = vec_words(item, base, &mut temps, &mut ir)?;
                        let len = temps.next();
                        irwrite::load_ty(ir, &len, "i64", &len_slot);
                        let asked = temps.next();
                        { crate::text::w(format_args!("  %{} = add i64 %{}, {}\n", asked, len, written), ir); };
                        emit_vec_ensure(item, base, &irwrite::ssa(&asked), elem, &mut temps, &mut ir, site)?;
                        continue;
                    }
                    // `v.swap(i, j)`: two bounds-checked element addresses and the
                    // element's own bytes moved through a temporary.
                    Statement::Swap { base, i, j } => {
                        let (left, element_ty) = checked_element(item, base, i, &mut temps, &mut ir, site)?;
                        let (right, _) = checked_element(item, base, j, &mut temps, &mut ir, site)?;
                        // An element of no bytes has nothing to move and both
                        // addresses are the same one (the stride is zero), so the
                        // two bounds checks above are all of this statement. Its
                        // bytes are also the one thing here a module cannot spell:
                        // a `load void` of the element read eight bytes past a
                        // null buffer, which the native encoder faulted on.
                        if irwrite::is_void(item, element_ty) {
                            continue;
                        }
                        let slot = temps.next();
                        { crate::text::w(format_args!("  %{} = alloca {}\n", slot, item.value_llvm(element_ty)), ir); };
                        let held = temps.next();
                        { crate::text::w(format_args!("  %{} = load {}, ptr {}\n", held, item.value_llvm(element_ty), left), ir); };
                        { crate::text::w(format_args!("  store {} %{}, ptr %{}\n", item.value_llvm(element_ty), held, slot), ir); };
                        let other = temps.next();
                        { crate::text::w(format_args!("  %{} = load {}, ptr {}\n", other, item.value_llvm(element_ty), right), ir); };
                        { crate::text::w(format_args!("  store {} %{}, ptr {}\n", item.value_llvm(element_ty), other, left), ir); };
                        let back = temps.next();
                        { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", back, item.value_llvm(element_ty), slot), ir); };
                        { crate::text::w(format_args!("  store {} %{}, ptr {}\n", item.value_llvm(element_ty), back, right), ir); };
                        continue;
                    }
                    Statement::VecExtend { base, other } => {
                        emit_vec_extend(item, base, other, &mut temps, &mut ir, site)?;
                        continue;
                    }
                    Statement::Insert { base, index, value, elem } => {
                        emit_vec_insert(item, base, index, value, *elem, &mut temps, &mut ir, site)?;
                        continue;
                    }
                    Statement::Truncate { base, len, elem, from } => {
                        emit_vec_truncate(item, base, len, *elem, *from, &mut temps, &mut ir, &mut glues)?;
                        continue;
                    }
                    Statement::Dedup { base, elem } => {
                        emit_vec_dedup(item, base, *elem, &mut temps, &mut ir, &mut glues)?;
                        continue;
                    }
                    Statement::ElementMove { base, from, to, elem } => {
                        emit_vec_element_move(item, base, from, to, *elem, &mut temps, &mut ir)?;
                        continue;
                    }
                    Statement::VecDrain { base, dest, elem } => {
                        emit_vec_drain(item, base, dest, *elem, &mut temps, &mut ir)?;
                        continue;
                    }
                    Statement::ElementDrop { base, index, elem } => {
                        emit_vec_element_drop(item, base, index, *elem, &mut temps, &mut ir, &mut glues)?;
                        continue;
                    }
                    Statement::SetVecLen { base, value } => {
                        let header = vec_header(item, base, &mut temps, &mut ir)?;
                        let (written, _) = value_of(item, value, &mut temps, &mut ir)?;
                        { crate::text::w(format_args!("  store i64 {}, ptr {}\n", written, header.len_slot), ir); };
                        continue;
                    }
                    Statement::VecSort { base, elem, cmp } => {
                        emit_vec_sort(item, base, *elem, *cmp, &mut temps, &mut ir)?;
                        continue;
                    }
                    // `v.clear()` releases the live elements and keeps the buffer:
                    // the capacity is what a `clear`-then-`push` reuses, and only
                    // the length says how much of the buffer is anyone's.
                    Statement::Clear { base, from } => {
                        let (pointer, ty) = place_address(item, base, &mut temps, &mut ir)?;
                        let Ty::Vec { elem } = ty else {
                            return Err(format!("a clear of a `{}`, which holds no vector", ty.name()));
                        };
                        let cursor = format!("%l{}", from.0);
                        emit_vec_element_drops(item, elem_ty(item, elem), &pointer, Some(&cursor), &mut temps, &mut ir, &mut glues)?;
                        let (_, len_slot, _) = vec_words_at(&pointer, &mut temps, &mut ir);
                        { crate::text::w(format_args!("  store i64 0, ptr {}\n", len_slot), ir); };
                        continue;
                    }
                    // The end of a vector's life from the binding's cursor on: the
                    // elements a by-value `for` already took are its binding's, and
                    // a release a destructor interrupted resumes after itself.
                    Statement::DropVec { base, from } => {
                        let cursor = format!("%l{}", from.0);
                        emit_vec_free_from(item, base, Some(&cursor), &mut temps, &mut ir, &mut glues)?;
                        continue;
                    }
                    Statement::ReleaseVec { base } => {
                        emit_free(item, base, &mut temps, &mut ir)?;
                        continue;
                    }
                    // The end of an array's life from the release's cursor on: the
                    // elements a by-value `for` already took are its binding's. The
                    // storage is the array's own, so this runs element glue and
                    // nothing goes back to the allocator.
                    Statement::DropArray { base, from } => {
                        let (pointer, ty) = place_address(item, base, &mut temps, &mut ir)?;
                        let Ty::Array { elem, len } = ty else {
                            return Err(format!("an array release of a `{}`, which is not an array", ty.name()));
                        };
                        let cursor = format!("%l{}", from.0);
                        emit_array_element_drops(item, elem_ty(item, elem), len, &pointer, Some(&cursor), &mut temps, &mut ir, &mut glues)?;
                        continue;
                    }
                    // A move: the three words, then the place they came from left
                    // empty, so only one slot can free the buffer.
                    Statement::MoveVec { from, to } => {
                        let (pointer, ty) = place_address(item, from, &mut temps, &mut ir)?;
                        if !matches!(ty, Ty::Vec { .. } | Ty::String) {
                            return Err(format!("a move out of a `{}`, which is not a vector", ty.name()));
                        }
                        let moved = temps.next();
                        { crate::text::w(format_args!("  %{} = load {}, ptr {}\n", moved, item.llvm(ty), pointer), ir); };
                        { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", item.llvm(ty), moved, to.0), ir); };
                        ir.push_str("  store ");
                        irwrite::ty(&mut ir, item, ty);
                        ir.push_str(" zeroinitializer, ptr ");
                        ir.push_str(&pointer);
                        ir.push('\n');
                        continue;
                    }
                };
                let dest_ty = item.mir.locals.get(dest.0 as usize).copied().unwrap_or(Ty::Unit);
                if const_dead.get(dest.0 as usize).copied().unwrap_or(false) {
                    continue;
                }
                match rvalue {
                    Rvalue::AssocConst { .. } => {
                        return Err("an unresolved associated constant of a type parameter reached code generation".to_owned());
                    }
                    Rvalue::AssocFn { .. } => {
                        return Err("an unresolved associated function of a type parameter reached code generation".to_owned());
                    }
                    Rvalue::Read(place) => {
                        let (pointer, ty) = place_address(item, place, &mut temps, &mut ir)?;
                        if !irwrite::is_void(item, ty) {
                            // A value wider than two words is copied as bytes,
                            // because an LLVM aggregate in a `load` names every member
                            // and X86 instruction selection expands that load into one
                            // access per member: `let a = [0u8; 524288]` moved the
                            // repeat's temp into its local as a `load [524288 x i8]`
                            // and clang died in selection on half a million accesses.
                            // `memmove` rather than `memcpy` because the two addresses
                            // can be one slot — `a = a` is a copy from a place to
                            // itself — and `memcpy` is undefined on an overlap.
                            if copies_as_bytes(item, ty) {
                                { crate::text::w(format_args!("  call void @llvm.memmove.p0.p0.i64(ptr %l{}, ptr {}, i64 {}, i1 false)\n", dest.0, pointer, size_of(item, ty)), ir); };
                            } else {
                                let temp = temps.next();
                                ir.push_str("  %");
                                ir.push_str(&temp);
                                ir.push_str(" = load ");
                                irwrite::ty(&mut ir, item, ty);
                                ir.push_str(", ptr ");
                                ir.push_str(&pointer);
                                ir.push('\n');
                                irwrite::spill(&mut ir, item, ty, &irwrite::ssa(&temp), dest.0);
                            }
                        }
                    }
                    Rvalue::Borrow(place) => {
                        let (pointer, _) = place_address(item, place, &mut temps, &mut ir)?;
                        // A reference is a pointer: the local holding it is an
                        // `alloca ptr`, so the address goes straight in.
                        if irwrite::fat_ref(item, dest_ty) {
                            // A reference to a value with no size is the pair already
                            // in the place — the walk above left `pointer` at its two
                            // words rather than loading one out — so the borrow is a
                            // load of both, and no length is invented here.
                            let pair = temps.next();
                            crate::text::w(format_args!("  %{pair} = load {{ ptr, i64 }}, ptr {pointer}\n"), ir);
                            crate::text::w(format_args!("  store {{ ptr, i64 }} %{pair}, ptr %l{}\n", dest.0), ir);
                            continue;
                        }
                        // A trait object's borrow is the pair the place already
                        // holds: `&mut *boxed` names the box's two words, so the
                        // reference is those two copied out rather than a pointer
                        // to them — a pointer to the pair would be a `&&mut dyn`.
                        if matches!(dest_ty, Ty::Dyn { .. }) {
                            let pair = temps.next();
                            crate::text::w(format_args!("  %{pair} = load {{ ptr, ptr }}, ptr {pointer}\n"), ir);
                            crate::text::w(format_args!("  store {{ ptr, ptr }} %{pair}, ptr %l{}\n", dest.0), ir);
                            continue;
                        }
                        { crate::text::w(format_args!("  store ptr {}, ptr %l{}\n", pointer, dest.0), ir); };
                    }
                    Rvalue::Aggregate { variant, fields } => {
                        // A tuple is an untagged aggregate whose LLVM type is its
                        // elements': one `insertvalue` per element, in order — unless
                        // the tuple is wider than two words (`copies_as_bytes`), where
                        // an `insertvalue` of one member that is itself an array names
                        // every element of that array and instruction selection expands
                        // it. Such a tuple is built in its own slot, one member at a
                        // time, exactly as an array literal is.
                        if let Ty::Tuple(index) = dest_ty {
                            let elements = item.tuples.get(index as usize).cloned().unwrap_or_default();
                            let tuple_ty = item.llvm(dest_ty);
                            if copies_as_bytes(item, dest_ty) {
                                for (at, field) in fields.iter().enumerate() {
                                    let Some(ty) = operand_ty(item, field) else {
                                        return Err(format!("a tuple member {at} with no type"));
                                    };
                                    if irwrite::is_void(item, ty) {
                                        continue;
                                    }
                                    let slot = temps.next();
                                    { crate::text::w(format_args!("  %{} = getelementptr {}, ptr %l{}, i64 0, i32 {}\n", slot, tuple_ty, dest.0, at), ir); };
                                    match field {
                                        Operand::Copy(from) if copies_as_bytes(item, ty) => { crate::text::w(format_args!("  call void @llvm.memmove.p0.p0.i64(ptr %{}, ptr %l{}, i64 {}, i1 false)\n", slot, from.0, size_of(item, ty)), ir); },
                                        _ => {
                                            let (value, _) = value_of(item, field, &mut temps, &mut ir)?;
                                            { crate::text::w(format_args!("  store {} {}, ptr %{}\n", item.llvm(ty), value, slot), ir); };
                                        }
                                    }
                                }
                                continue;
                            }
                            let mut current = "undef".to_owned();
                            for (at, field) in fields.iter().enumerate() {
                                let (value, ty) = value_of(item, field, &mut temps, &mut ir)?;
                                if irwrite::is_void(item, ty) {
                                    continue;
                                }
                                let slot = format!("%{}", temps.next());
                                { crate::text::w(format_args!("  {} = insertvalue {} {}, {} {}, {}\n", slot, tuple_ty, current, item.llvm(ty), value, at), ir); };
                                current = slot;
                            }
                            let _ = elements;
                            { crate::text::w(format_args!("  store {} {}, ptr %l{}\n", tuple_ty, current, dest.0), ir); };
                            continue;
                        }
                        let Ty::Adt(def) = dest_ty else {
                            return Err(format!("an aggregate was built into a `{}`", dest_ty.name()));
                        };
                        let Some(layout) = item.layout(def).cloned() else {
                            return Err(format!("no layout for def {def}"));
                        };
                        if layout.is_zst() {
                            // A zero-sized struct has no LLVM value at all.
                        } else {
                            let adt_ty = item.llvm(dest_ty);
                            let variant_index = variant.unwrap_or(0);
                            // The tag written is the variant's own value — the
                            // discriminant it was declared with, or its position.
                            let tag = layout.variants.get(variant_index as usize).map(|v| v.tag).unwrap_or(variant_index as i128);
                            let mut current = if layout.has_tag {
                                let temp = temps.next();
                                { crate::text::w(format_args!("  %{} = insertvalue {} undef, i32 {}, 0\n", temp, adt_ty, tag), ir); };
                                irwrite::ssa(&temp)
                            } else {
                                "undef".to_owned()
                            };
                            for (index, field) in fields.iter().enumerate() {
                                // A `()` payload occupies no slot: `Ok(())` is its tag
                                // and nothing else.
                                if layout.variants.get(variant_index as usize).and_then(|v| v.fields.get(index)).is_some_and(|ty| *ty == Ty::Unit) {
                                    continue;
                                }
                                let (value, ty) = value_of(item, field, &mut temps, &mut ir)?;
                                if irwrite::is_void(item, ty) {
                                    // `Ok(())` carries a payload of no bits: the
                                    // member exists in the struct and holds nothing.
                                    continue;
                                }
                                let Some(slot) = layout.llvm_index(variant_index, index as u32, item.layouts, item.tuples, item.pointees) else {
                                    return Err(format!("no slot for field {index} of variant {variant_index}"));
                                };
                                let temp = temps.next();
                                let declared = layout
                                    .variants
                                    .get(variant_index as usize)
                                    .and_then(|v| v.fields.get(index))
                                    .copied()
                                    .unwrap_or(ty);
                                let member = member_llvm(item, declared);
                                // A unit payload has no value of its own: the byte
                                // the layout reserves for it is written as zero.
                                let value = match member.as_str() == "void" { true => "0".to_owned(), false => value };
                                let member = match member.as_str() { "void" => "i8".to_owned(), other => other.to_owned() };
                                let value_ty = if member == "i8" && irwrite::is_void(item, ty) {
                                    "i8".to_owned()
                                } else {
                                    item.value_llvm(ty)
                                };
                                if member != value_ty {
                                    { crate::text::w(format_args!("  store {} {}, ptr %l{}\n", adt_ty, current, dest.0), ir); };
                                    let ptr = temps.next();
                                    { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr %l{}, i32 0, i32 {}\n", ptr, adt_ty, dest.0, slot), ir); };
                                    { crate::text::w(format_args!("  store {} {}, ptr %{}\n", value_ty, value, ptr), ir); };
                                    { crate::text::w(format_args!("  %{} = load {}, ptr %l{}\n", temp, adt_ty, dest.0), ir); };
                                } else {
                                    { crate::text::w(format_args!("  %{} = insertvalue {} {}, {} {}, {}\n", temp, adt_ty, current, member, value, slot), ir); };
                                }
                                current = irwrite::ssa(&temp);
                            }
                            { crate::text::w(format_args!("  store {} {}, ptr %l{}\n", adt_ty, current, dest.0), ir); };
                        }
                    }
                    // A closure value is `{ shim, environment }`: the shim's
                    // address, then the environment's — and none at all when the
                    // closure captured nothing, which is what makes it usable as a
                    // plain function pointer.
                    Rvalue::Closure { id, env } => {
                        let Some(row) = item.closures.get(*id as usize) else {
                            return Err(format!("a closure value of row {id}, which is not declared"));
                        };
                        // Built with `insertvalue` rather than a composite literal: a
                        // literal may hold no function-local value, and the
                        // environment's address is one.
                        let closure_ty = "{ ptr, ptr }";
                        let code = temps.next();
                        { crate::text::w(format_args!("  %{} = insertvalue {} zeroinitializer, ptr @{}, 0\n", code, closure_ty, item_symbol(item.prefix, row.shim)), ir); };
                        let mut current = irwrite::ssa(&code);
                        if let Some(env) = env {
                            // The environment's address is the local it was built in:
                            // a closure captures a copy of the place, which is why
                            // the environment outlives nothing but the closure.
                            let slot = temps.next();
                            { crate::text::w(format_args!("  %{} = insertvalue {} {}, ptr %l{}, 1\n", slot, closure_ty, current, env.0), ir); };
                            current = irwrite::ssa(&slot);
                        }
                        { crate::text::w(format_args!("  store {} {}, ptr %l{}\n", closure_ty, current, dest.0), ir); };
                    }
                    Rvalue::ClosureFnPtr(operand) => {
                        let (value, ty) = value_of(item, operand, &mut temps, &mut ir)?;
                        let word = match ty {
                            // A function item is already the address.
                            Ty::FnItem(_) => value,
                            _ => {
                                let first = temps.next();
                                crate::text::w(format_args!("  %{first} = extractvalue {{ ptr, ptr }} {value}, 0\n"), ir);
                                irwrite::ssa(&first)
                            }
                        };
                        { crate::text::w(format_args!("  store ptr {}, ptr %l{}\n", word, dest.0), ir); };
                    }
                    // `Box::new(value)`: one allocation for the value, and the
                    // address is what the box holds.
                    Rvalue::Heap(operand) => {
                        let (value, ty) = value_of(item, operand, &mut temps, &mut ir)?;
                        // A zero-sized pointee has no block to allocate: the box
                        // holds the pointee's alignment as its address, which is
                        // aligned and non-null like rustc's, and the release skips
                        // the `free` that would have no allocation behind it. The
                        // value itself occupies no bytes, so nothing is stored.
                        // The *pointee* is what decides this, not the operand's
                        // own type: a zero-sized struct reaches this arm as `()`
                        // (it has no LLVM value at all), so asking the value would
                        // see `Box<()>` — refused elsewhere — instead of `Box<Z>`.
                        let pointee = match dest_ty {
                            Ty::Box(row) => item.pointees.get(row as usize).copied(),
                            _ => None,
                        };
                        if let Some(align) = pointee.and_then(|pointee| zero_sized_align(item, pointee)) {
                            // `inttoptr` is an instruction here, not a constant
                            // expression: a store of a constant `inttoptr` is a
                            // module LLVM refuses, which is exactly the sort of
                            // thing the native encoder is lenient about.
                            let address = temps.next();
                            { crate::text::w(format_args!("  %{} = inttoptr i64 {} to ptr\n", address, align), ir); };
                            { crate::text::w(format_args!("  store ptr %{}, ptr %l{}\n", address, dest.0), ir); };
                            continue;
                        }
                        let size = match item.llvm(ty).as_str() {
                            "void" => return Err("a box of a value with no storage".to_owned()),
                            other => format!("ptrtoint (ptr getelementptr ({other}, ptr null, i32 1) to i64)"),
                        };
                        let allocation = temps.next();
                        { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 {})\n", allocation, size), ir); };
                        { crate::text::w(format_args!("  store {} {}, ptr %{}\n", item.llvm(ty), value, allocation), ir); };
                        { crate::text::w(format_args!("  store ptr %{}, ptr %l{}\n", allocation, dest.0), ir); };
                    }
                    // `Box::from(&[T])`: one block sized for the slice's elements,
                    // a copy of their bytes into it, and the pair the box holds. An
                    // empty slice is the pair a boxed slice of nothing has — a null
                    // data word and a length of zero — with no block to free, which
                    // is why the copy is guarded rather than sized zero.
                    Rvalue::BoxSliceFrom(operand) => {
                        let (value, _) = value_of(item, operand, &mut temps, &mut ir)?;
                        // `Box<str>` is the same pair over bytes: one element is
                        // one byte, so the copy is the text's own length.
                        let elem = match dest_ty {
                            Ty::BoxSlice { elem } => elem,
                            Ty::BoxStr => ElemTy::Int(IntTy::U8),
                            other => return Err(format!("a `Box` of a slice into a `{}`", other.name())),
                        };
                        let data = temps.next();
                        crate::text::w(format_args!("  %{data} = extractvalue {{ ptr, i64 }} {value}, 0\n"), ir);
                        let len = temps.next();
                        crate::text::w(format_args!("  %{len} = extractvalue {{ ptr, i64 }} {value}, 1\n"), ir);
                        let bytes = temps.next();
                        { crate::text::w(format_args!("  %{} = mul i64 %{}, {}\n", bytes, len, elem_bytes(item, elem)), ir); };
                        let filled = temps.label();
                        let absent = temps.label();
                        let done = temps.label();
                        let none = temps.next();
                        { crate::text::w(format_args!("  %{} = icmp eq i64 %{}, 0\n", none, bytes), ir); };
                        { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n{}:\n", none, absent, filled, filled), ir); };
                        let block = temps.next();
                        { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 %{})\n", block, bytes), ir); };
                        { crate::text::w(format_args!("  call void @llvm.memcpy.p0.p0.i64(ptr %{}, ptr %{}, i64 %{}, i1 false)\n", block, data, bytes), ir); };
                        let first = temps.next();
                        crate::text::w(format_args!("  %{first} = insertvalue {{ ptr, i64 }} zeroinitializer, ptr %{block}, 0\n"), ir);
                        let pair = temps.next();
                        crate::text::w(format_args!("  %{pair} = insertvalue {{ ptr, i64 }} %{first}, i64 %{len}, 1\n"), ir);
                        crate::text::w(format_args!("  store {{ ptr, i64 }} %{pair}, ptr %l{}\n", dest.0), ir);
                        { crate::text::w(format_args!("  br label %{}\n{}:\n", done, absent), ir); };
                        crate::text::w(format_args!("  store {{ ptr, i64 }} zeroinitializer, ptr %l{}\n", dest.0), ir);
                        { crate::text::w(format_args!("  br label %{}\n{}:\n", done, done), ir); };
                    }
                    // `CString::into_boxed_c_str`: the payload's own block beside
                    // its length *plus the terminator*, which this build's
                    // `CString` keeps in its vector's spare capacity. Nothing is
                    // allocated and nothing is copied — the one block the vector
                    // owns becomes the box's — so the vector's own words are emptied
                    // in the same step and its release finds nothing.
                    Rvalue::CStrBox(place) => {
                        let (pointer, ty) = place_address(item, place, &mut temps, &mut ir)?;
                        if ty != Ty::String && !matches!(ty, Ty::Vec { .. }) {
                            return Err(format!("a boxed `CStr` from a `{}`, which holds no buffer", ty.name()));
                        }
                        let data = temps.next();
                        { crate::text::w(format_args!("  %{} = load ptr, ptr {}\n", data, pointer), ir); };
                        let length_at = temps.next();
                        crate::text::w(format_args!("  %{length_at} = getelementptr inbounds {{ ptr, i64, i64 }}, ptr {pointer}, i32 0, i32 1\n"), ir);
                        let length = temps.next();
                        irwrite::load_ty(&mut ir, &length, "i64", &irwrite::ssa(&length_at));
                        crate::text::w(format_args!("  store {{ ptr, i64, i64 }} zeroinitializer, ptr {pointer}\n"), ir);
                        let total = temps.next();
                        { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", total, length), ir); };
                        let first = temps.next();
                        crate::text::w(format_args!("  %{first} = insertvalue {{ ptr, i64 }} zeroinitializer, ptr %{data}, 0\n"), ir);
                        let pair = temps.next();
                        crate::text::w(format_args!("  %{pair} = insertvalue {{ ptr, i64 }} %{first}, i64 %{total}, 1\n"), ir);
                        crate::text::w(format_args!("  store {{ ptr, i64 }} %{pair}, ptr %l{}\n", dest.0), ir);
                    }
                    // `String::into_boxed_str`: the buffer's address beside its
                    // live length, taken out of the `String`'s three words. The
                    // header is emptied in the same step — the same zero `String`'s
                    // own release leaves — so the one block the box now owns is
                    // released once, by the box, and the string frees nothing.
                    Rvalue::StrBox(place) => {
                        let (pointer, ty) = place_address(item, place, &mut temps, &mut ir)?;
                        if ty != Ty::String {
                            return Err(format!("a boxed `str` from a `{}`, which holds no buffer", ty.name()));
                        }
                        let data = temps.next();
                        { crate::text::w(format_args!("  %{} = load ptr, ptr {}\n", data, pointer), ir); };
                        let length_at = temps.next();
                        crate::text::w(format_args!("  %{length_at} = getelementptr inbounds {{ ptr, i64, i64 }}, ptr {pointer}, i32 0, i32 1\n"), ir);
                        let length = temps.next();
                        irwrite::load_ty(&mut ir, &length, "i64", &irwrite::ssa(&length_at));
                        crate::text::w(format_args!("  store {{ ptr, i64, i64 }} zeroinitializer, ptr {pointer}\n"), ir);
                        let first = temps.next();
                        crate::text::w(format_args!("  %{first} = insertvalue {{ ptr, i64 }} zeroinitializer, ptr %{data}, 0\n"), ir);
                        let pair = temps.next();
                        crate::text::w(format_args!("  %{pair} = insertvalue {{ ptr, i64 }} %{first}, i64 %{length}, 1\n"), ir);
                        crate::text::w(format_args!("  store {{ ptr, i64 }} %{pair}, ptr %l{}\n", dest.0), ir);
                    }
                    // `Vec::into_boxed_slice`: the vector's three words become the
                    // pair the boxed slice holds, and the vector is emptied so one
                    // block has one owner. A capacity beyond the length is simply
                    // dropped with the block; `free` does not need the size.
                    Rvalue::VecBox(place) => {
                        let (pointer, ty) = place_address(item, place, &mut temps, &mut ir)?;
                        if !matches!(ty, Ty::Vec { .. }) {
                            return Err(format!("a boxed slice from a `{}`, which holds no vector", ty.name()));
                        }
                        let words = temps.next();
                        crate::text::w(format_args!("  %{words} = load {{ ptr, i64, i64 }}, ptr {pointer}\n"), ir);
                        crate::text::w(format_args!("  store {{ ptr, i64, i64 }} zeroinitializer, ptr {pointer}\n"), ir);
                        let data = temps.next();
                        crate::text::w(format_args!("  %{data} = extractvalue {{ ptr, i64, i64 }} %{words}, 0\n"), ir);
                        let length = temps.next();
                        crate::text::w(format_args!("  %{length} = extractvalue {{ ptr, i64, i64 }} %{words}, 1\n"), ir);
                        let first = temps.next();
                        crate::text::w(format_args!("  %{first} = insertvalue {{ ptr, i64 }} zeroinitializer, ptr %{data}, 0\n"), ir);
                        let pair = temps.next();
                        crate::text::w(format_args!("  %{pair} = insertvalue {{ ptr, i64 }} %{first}, i64 %{length}, 1\n"), ir);
                        crate::text::w(format_args!("  store {{ ptr, i64 }} %{pair}, ptr %l{}\n", dest.0), ir);
                    }
                    // `String::into_bytes`: the string's three words are a
                    // `Vec<u8>`'s three words, so the vector's header is the
                    // string's own, read here and emptied there in one step.
                    Rvalue::StrIntoBytes(place) => {
                        let (pointer, ty) = place_address(item, place, &mut temps, &mut ir)?;
                        if ty != Ty::String {
                            return Err(format!("a `Vec<u8>` from a `{}`, which holds no buffer", ty.name()));
                        }
                        let words = temps.next();
                        crate::text::w(format_args!("  %{words} = load {{ ptr, i64, i64 }}, ptr {pointer}\n"), ir);
                        crate::text::w(format_args!("  store {{ ptr, i64, i64 }} zeroinitializer, ptr {pointer}\n"), ir);
                        crate::text::w(format_args!("  store {{ ptr, i64, i64 }} %{words}, ptr %l{}\n", dest.0), ir);
                    }
                    // `&CString` where a `&CStr` is wanted: the payload's block
                    // beside its length plus the terminator, which this build's
                    // `CString` keeps in its vector's spare capacity. Nothing is
                    // moved and nothing is emptied — the `CString` keeps owning its
                    // block, and the pair only borrows it.
                    Rvalue::CStrRef(place) => {
                        let (pointer, ty) = place_address(item, place, &mut temps, &mut ir)?;
                        if ty != Ty::String && !matches!(ty, Ty::Vec { .. }) {
                            return Err(format!("a `&CStr` from a `{}`, which holds no buffer", ty.name()));
                        }
                        let data = temps.next();
                        { crate::text::w(format_args!("  %{} = load ptr, ptr {}\n", data, pointer), ir); };
                        let length_at = temps.next();
                        crate::text::w(format_args!("  %{length_at} = getelementptr inbounds {{ ptr, i64, i64 }}, ptr {pointer}, i32 0, i32 1\n"), ir);
                        let length = temps.next();
                        irwrite::load_ty(&mut ir, &length, "i64", &irwrite::ssa(&length_at));
                        let total = temps.next();
                        { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", total, length), ir); };
                        let first = temps.next();
                        crate::text::w(format_args!("  %{first} = insertvalue {{ ptr, i64 }} zeroinitializer, ptr %{data}, 0\n"), ir);
                        let pair = temps.next();
                        crate::text::w(format_args!("  %{pair} = insertvalue {{ ptr, i64 }} %{first}, i64 %{total}, 1\n"), ir);
                        crate::text::w(format_args!("  store {{ ptr, i64 }} %{pair}, ptr %l{}\n", dest.0), ir);
                    }
                    // `CStr::to_bytes`: the pair's address beside its length less
                    // the terminator — rustc's `CStr` counts the NUL, a program's
                    // bytes do not.
                    Rvalue::CStrBytes(place) => {
                        let (pointer, _) = place_address(item, place, &mut temps, &mut ir)?;
                        let pair = temps.next();
                        crate::text::w(format_args!("  %{pair} = load {{ ptr, i64 }}, ptr {pointer}\n"), ir);
                        let data = temps.next();
                        crate::text::w(format_args!("  %{data} = extractvalue {{ ptr, i64 }} %{pair}, 0\n"), ir);
                        let total = temps.next();
                        crate::text::w(format_args!("  %{total} = extractvalue {{ ptr, i64 }} %{pair}, 1\n"), ir);
                        let length = temps.next();
                        { crate::text::w(format_args!("  %{} = sub i64 %{}, 1\n", length, total), ir); };
                        let first = temps.next();
                        crate::text::w(format_args!("  %{first} = insertvalue {{ ptr, i64 }} zeroinitializer, ptr %{data}, 0\n"), ir);
                        let view = temps.next();
                        crate::text::w(format_args!("  %{view} = insertvalue {{ ptr, i64 }} %{first}, i64 %{length}, 1\n"), ir);
                        crate::text::w(format_args!("  store {{ ptr, i64 }} %{view}, ptr %l{}\n", dest.0), ir);
                    }
                    // `slice.to_vec()`: a block sized for the slice's elements, a
                    // copy of their bytes into it, and the three words a `Vec<T>`
                    // is — the block, the count, and the same count as the
                    // capacity. An empty slice is the vector `Vec::new` makes, with
                    // no block to free, which is why the copy is guarded rather
                    // than sized zero.
                    Rvalue::BorrowedElems(operand) => {
                        let (pointer, ty) = value_of(item, operand, &mut temps, &mut ir)?;
                        let source_elem = match ty {
                            Ty::RefTo { pointee, .. } => match item.pointees.get(pointee as usize).copied() {
                                Some(Ty::Vec { elem }) | Some(Ty::Slice { elem, .. }) => elem,
                                other => return Err(format!("a borrowed `&{}` has no elements", other.unwrap_or(Ty::Unit).name())),
                            },
                            other => return Err(format!("a borrowed sequence from `{}`", other.name())),
                        };
                        let dest_elem = match dest_ty {
                            Ty::Vec { elem } => elem,
                            other => return Err(format!("borrowed elements into a `{}`", other.name())),
                        };
                        let stride = elem_bytes(item, source_elem);
                        let words = temps.next();
                        crate::text::w(format_args!("  %{words} = load {{ ptr, i64, i64 }}, ptr {pointer}\n"), ir);
                        let data = temps.next();
                        crate::text::w(format_args!("  %{data} = extractvalue {{ ptr, i64, i64 }} %{words}, 0\n"), ir);
                        let len = temps.next();
                        crate::text::w(format_args!("  %{len} = extractvalue {{ ptr, i64, i64 }} %{words}, 1\n"), ir);
                        let elem_ir = item.value_llvm(elem_ty(item, dest_elem));
                        let pre = temps.label();
                        let loopb = temps.label();
                        let empty = temps.label();
                        let done = temps.label();
                        let none = temps.next();
                        crate::text::w(format_args!("  %{none} = icmp eq i64 %{len}, 0\n"), ir);
                        crate::text::w(format_args!("  br i1 %{none}, label %{empty}, label %{pre}\n{pre}:\n"), ir);
                        let bytes = temps.next();
                        crate::text::w(format_args!("  %{bytes} = mul i64 %{len}, 8\n"), ir);
                        let buf = temps.next();
                        crate::text::w(format_args!("  %{buf} = call ptr @malloc(i64 %{bytes})\n"), ir);
                        crate::text::w(format_args!("  br label %{loopb}\n{loopb}:\n"), ir);
                        let i = temps.next();
                        let next = temps.next();
                        crate::text::w(format_args!("  %{i} = phi i64 [ 0, %{pre} ], [ %{next}, %{loopb} ]\n"), ir);
                        let off = temps.next();
                        crate::text::w(format_args!("  %{off} = mul i64 %{i}, {stride}\n"), ir);
                        let src = temps.next();
                        crate::text::w(format_args!("  %{src} = getelementptr inbounds i8, ptr %{data}, i64 %{off}\n"), ir);
                        let dst = temps.next();
                        crate::text::w(format_args!("  %{dst} = getelementptr inbounds {elem_ir}, ptr %{buf}, i64 %{i}\n"), ir);
                        crate::text::w(format_args!("  store {elem_ir} %{src}, ptr %{dst}\n"), ir);
                        crate::text::w(format_args!("  %{next} = add i64 %{i}, 1\n"), ir);
                        let more = temps.next();
                        crate::text::w(format_args!("  %{more} = icmp ult i64 %{next}, %{len}\n"), ir);
                        crate::text::w(format_args!("  br i1 %{more}, label %{loopb}, label %{done}\n{empty}:\n"), ir);
                        crate::text::w(format_args!("  br label %{done}\n{done}:\n"), ir);
                        let block = temps.next();
                        crate::text::w(format_args!("  %{block} = phi ptr [ %{buf}, %{loopb} ], [ null, %{empty} ]\n"), ir);
                        let first = temps.next();
                        crate::text::w(format_args!("  %{first} = insertvalue {{ ptr, i64, i64 }} zeroinitializer, ptr %{block}, 0\n"), ir);
                        let second = temps.next();
                        crate::text::w(format_args!("  %{second} = insertvalue {{ ptr, i64, i64 }} %{first}, i64 %{len}, 1\n"), ir);
                        let third = temps.next();
                        crate::text::w(format_args!("  %{third} = insertvalue {{ ptr, i64, i64 }} %{second}, i64 %{len}, 2\n"), ir);
                        crate::text::w(format_args!("  store {{ ptr, i64, i64 }} %{third}, ptr %l{}\n", dest.0), ir);
                    }
                    Rvalue::VecFromSlice(operand) => {
                        let (value, _) = value_of(item, operand, &mut temps, &mut ir)?;
                        let elem = match dest_ty {
                            Ty::Vec { elem } => elem,
                            other => return Err(format!("a `to_vec` into a `{}`", other.name())),
                        };
                        let data = temps.next();
                        crate::text::w(format_args!("  %{data} = extractvalue {{ ptr, i64 }} {value}, 0\n"), ir);
                        let len = temps.next();
                        crate::text::w(format_args!("  %{len} = extractvalue {{ ptr, i64 }} {value}, 1\n"), ir);
                        let bytes = temps.next();
                        { crate::text::w(format_args!("  %{} = mul i64 %{}, {}\n", bytes, len, elem_bytes(item, elem)), ir); };
                        let filled = temps.label();
                        let absent = temps.label();
                        let done = temps.label();
                        let none = temps.next();
                        { crate::text::w(format_args!("  %{} = icmp eq i64 %{}, 0\n", none, bytes), ir); };
                        { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n{}:\n", none, absent, filled, filled), ir); };
                        let block = temps.next();
                        { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 %{})\n", block, bytes), ir); };
                        { crate::text::w(format_args!("  call void @llvm.memcpy.p0.p0.i64(ptr %{}, ptr %{}, i64 %{}, i1 false)\n", block, data, bytes), ir); };
                        let first = temps.next();
                        crate::text::w(format_args!("  %{first} = insertvalue {{ ptr, i64, i64 }} zeroinitializer, ptr %{block}, 0\n"), ir);
                        let second = temps.next();
                        crate::text::w(format_args!("  %{second} = insertvalue {{ ptr, i64, i64 }} %{first}, i64 %{len}, 1\n"), ir);
                        let third = temps.next();
                        crate::text::w(format_args!("  %{third} = insertvalue {{ ptr, i64, i64 }} %{second}, i64 %{len}, 2\n"), ir);
                        crate::text::w(format_args!("  store {{ ptr, i64, i64 }} %{third}, ptr %l{}\n", dest.0), ir);
                        { crate::text::w(format_args!("  br label %{}\n{}:\n", done, absent), ir); };
                        crate::text::w(format_args!("  store {{ ptr, i64, i64 }} zeroinitializer, ptr %l{}\n", dest.0), ir);
                        { crate::text::w(format_args!("  br label %{}\n{}:\n", done, done), ir); };
                    }
                    // `value as dyn Trait`: the value's one word beside the
                    // address of its table. Nothing is allocated and nothing moves;
                    // only the second word is new.
                    Rvalue::MakeDyn { value, vtable } => {
                        let (word, ty) = value_of(item, value, &mut temps, &mut ir)?;
                        // The pair's data word is one `ptr`, and the value the
                        // coercion names is one word already — but it may *spell*
                        // that word as a one-field aggregate, which is the handle an
                        // `Arc<dyn T>`/`Rc<dyn T>` carries, and an aggregate cannot
                        // be inserted where a `ptr` is expected (`LLVM rejected the
                        // module: '%t1' defined with type '%adt = type { ptr }' but
                        // expected 'ptr'`). The word is read out of it; a value that
                        // is already a `ptr` is used as it stands, and any other
                        // spelling is refused rather than guessed.
                        let word = match ty {
                            // A one-word *aggregate* — the handle a counted pointer
                            // carries — is not a `ptr`, and an aggregate cannot be
                            // inserted where the pair wants one, so its word is read
                            // out of it.
                            Ty::Adt(_) if size_of(item, ty) == 8 => {
                                let read = temps.next();
                                { crate::text::w(format_args!("  %{} = extractvalue {} {}, 0\n", read, item.llvm(ty), word), ir); };
                                format!("%{read}")
                            }
                            // A `ptr`, and every other word this pass already inserts
                            // as it stands.
                            _ => word,
                        };
                        let pair = temps.next();
                        crate::text::w(format_args!("  %{pair} = insertvalue {{ ptr, ptr }} poison, ptr {word}, 0\n"), ir);
                        let table = vtable_symbol(item.prefix, *vtable);
                        let filled = temps.next();
                        crate::text::w(format_args!("  %{filled} = insertvalue {{ ptr, ptr }} %{pair}, ptr @{table}, 1\n"), ir);
                        crate::text::w(format_args!("  store {{ ptr, ptr }} %{filled}, ptr %l{}\n", dest.0), ir);
                    }
                    // `Box<[T; N]>` where a `Box<[T]>` was wanted: the address the
                    // box holds beside the array's own length. Nothing is allocated
                    // and nothing is copied — the word the box owns becomes the
                    // pair's data word, so one block still has one owner.
                    Rvalue::BoxUnsize { value, len } => {
                        let (word, _) = value_of(item, value, &mut temps, &mut ir)?;
                        let pair = temps.next();
                        crate::text::w(format_args!("  %{pair} = insertvalue {{ ptr, i64 }} poison, ptr {word}, 0\n"), ir);
                        let filled = temps.next();
                        crate::text::w(format_args!("  %{filled} = insertvalue {{ ptr, i64 }} %{pair}, i64 {len}, 1\n"), ir);
                        crate::text::w(format_args!("  store {{ ptr, i64 }} %{filled}, ptr %l{}\n", dest.0), ir);
                    }
                    Rvalue::Discriminant(place) => {
                        let (pointer, ty) = place_address(item, place, &mut temps, &mut ir)?;
                        let Ty::Adt(def) = ty else {
                            return Err("a discriminant was read from a value that is not an enum".to_owned());
                        };
                        let Some(layout) = item.layout(def).cloned() else {
                            return Err(format!("no layout for def {def}"));
                        };
                        if !layout.has_tag {
                            return Err(format!("def {def} has no tag to read"));
                        }
                        let slot = temps.next();
                        { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr {}, i32 0, i32 0\n", slot, item.llvm(ty), pointer), ir); };
                        let tag = temps.next();
                        irwrite::load_ty(ir, &tag, "i32", &irwrite::ssa(&slot));
                        { crate::text::w(format_args!("  store i32 %{}, ptr %l{}\n", tag, dest.0), ir); };
                    }
                    Rvalue::MakeStr(place) => {
                        let (pointer, _) = place_address(item, place, &mut temps, &mut ir)?;
                        let temp = temps.next();
                        crate::text::w(format_args!("  %{temp} = load {{ ptr, i64 }}, ptr {pointer}\n"), ir);
                        crate::text::w(format_args!("  store {{ ptr, i64 }} %{temp}, ptr %l{}\n", dest.0), ir);
                    }
                    Rvalue::Len(place) => {
                        let (_, len, _) = sequence_parts(item, place, &mut temps, &mut ir)?;
                        { crate::text::w(format_args!("  store i64 {}, ptr %l{}\n", len, dest.0), ir); };
                    }
                    // An empty `String` is three zero words, exactly as an empty
                    // vector is.
                    Rvalue::StringNew => {
                        crate::text::w(format_args!("  store {{ ptr, i64, i64 }} zeroinitializer, ptr %l{}\n", dest.0), ir);
                    }
                    Rvalue::StringFrom(source) => {
                        emit_string_from(item, &Place { local: *dest, projections: Vec::new() }, source, &mut temps, &mut ir)?;
                    }
                    // The buffer a `Vec<u8>` of this capacity would own, with no
                    // bytes in it: `with_capacity` promises the room and nothing
                    // live, which is the promise `String::with_capacity` makes.
                    Rvalue::StringWithCapacity(cap) => {
                        let (cap_value, _) = value_of(item, cap, &mut temps, &mut ir)?;
                        let (_, len_slot, cap_slot, ptr_slot) =
                            vec_words(item, &Place { local: *dest, projections: Vec::new() }, &mut temps, &mut ir)?;
                        let bytes = temps.next();
                        { crate::text::w(format_args!("  %{} = add i64 {}, 1\n", bytes, cap_value), ir); };
                        let pointer = temps.next();
                        { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 noundef %{})\n", pointer, bytes), ir); };
                        checked_allocation(&irwrite::ssa(&pointer), &mut temps, &mut ir);
                        { crate::text::w(format_args!("  store ptr %{}, ptr {}\n", pointer, ptr_slot), ir); };
                        { crate::text::w(format_args!("  store i64 0, ptr {}\n", len_slot), ir); };
                        { crate::text::w(format_args!("  store i64 {}, ptr {}\n", cap_value, cap_slot), ir); };
                    }
                    Rvalue::BTreeLen(map) => {
                        let block = Operand::Copy(map.local);
                        btree::emit(item, Intrinsic::BTreeLen, None, &[block], *dest, dest_ty, &mut temps, &mut ir, &mut glues)?;
                    }
                    Rvalue::StrToString(source) => {
                        emit_string_from(item, &Place { local: *dest, projections: Vec::new() }, source, &mut temps, &mut ir)?;
                    }
                    Rvalue::StrReplace { base, from, to } => {
                        emit_str_replace(item, *dest, base, from, to, &mut temps, &mut ir)?;
                    }
                    Rvalue::StrAsciiCase { base, upper } => {
                        emit_str_ascii_case(item, *dest, base, *upper, &mut temps, &mut ir)?;
                    }
                    Rvalue::StrRepeat { base, count } => {
                        emit_str_repeat(item, *dest, base, count, &mut temps, &mut ir, site)?;
                    }
                    Rvalue::StrFind { base, pat, reverse } => {
                        emit_str_find(item, *dest, base, pat, *reverse, dest_ty, &mut temps, &mut ir)?;
                    }
                    Rvalue::StrJoin { base, sep, stride } => {
                        emit_str_join(item, *dest, base, sep, *stride, &mut temps, &mut ir)?;
                    }
                    Rvalue::VecEq { left, right, stride, kind } => {
                        emit_vec_eq(item, *dest, left, right, *stride, *kind, &mut temps, &mut ir)?;
                    }
                    Rvalue::VecOrd { left, right, stride, kind, op } => {
                        emit_vec_ord(item, *dest, left, right, *stride, *kind, *op, &mut temps, &mut ir)?;
                    }
                    Rvalue::StrTrim { base, mode } => {
                        emit_str_trim(item, *dest, base, *mode, &mut temps, &mut ir)?;
                    }
                    Rvalue::StrTest { base, pat, kind } => {
                        emit_str_test(item, *dest, base, pat, *kind, &mut temps, &mut ir)?;
                    }
                    Rvalue::StrTestBy { base, pred, kind } => {
                        emit_str_test_by(item, *dest, base, pred, *kind, &mut temps, &mut ir)?;
                    }
                    Rvalue::CowIntoOwned(value) => {
                        emit_cow_into_owned(item, *dest, value, &mut temps, &mut ir)?;
                    }
                    Rvalue::FloatMethod { op, value } => {
                        emit_float_method(item, *dest, dest_ty, *op, value, &mut temps, &mut ir)?;
                    }
                    Rvalue::FloatFromBits { value, float } => {
                        let (bits, _) = value_of(item, value, &mut temps, &mut ir)?;
                        let (llvm_ty, cast_to) = match float {
                            busty_store::FloatTy::F32 => ("i32", "float"),
                            busty_store::FloatTy::F64 => ("i64", "double"),
                        };
                        let widened = widen64(&mut ir, &mut temps, bits, Ty::Int(match float {
                            busty_store::FloatTy::F32 => busty_store::IntTy::U32,
                            busty_store::FloatTy::F64 => busty_store::IntTy::U64,
                        }));
                        let casted = temps.next();
                        if matches!(float, busty_store::FloatTy::F32) {
                            { crate::text::w(format_args!("  %{} = trunc i64 {} to i32\n", casted, widened), ir); };
                            let value = temps.next();
                            { crate::text::w(format_args!("  %{} = bitcast i32 %{} to float\n", value, casted), ir); };
                            { crate::text::w(format_args!("  store float %{}, ptr %l{}\n", value, dest.0), ir); };
                        } else {
                            { crate::text::w(format_args!("  %{} = bitcast i64 {} to double\n", casted, widened), ir); };
                            { crate::text::w(format_args!("  store double %{}, ptr %l{}\n", casted, dest.0), ir); };
                        }
                        let _ = (llvm_ty, cast_to);
                    }
                    Rvalue::BTreeNew { cmp, .. } => {
                        let args: Vec<Operand> = cmp.iter().map(|cmp| Operand::FnAddr(*cmp)).collect();
                        btree::emit(item, Intrinsic::BTreeNew, None, &args, *dest, dest_ty, &mut temps, &mut ir, &mut glues)?;
                    }
                    Rvalue::BTreeInsert { map, key, value } => {
                        btree::emit(item, Intrinsic::BTreeInsert, Some(map), &[key.clone(), value.clone()], *dest, dest_ty, &mut temps, &mut ir, &mut glues)?;
                    }
                    Rvalue::BTreeGet { map, key, mutable } => {
                        let _ = mutable;
                        btree::emit(item, Intrinsic::BTreeGet, Some(map), &[key.clone()], *dest, dest_ty, &mut temps, &mut ir, &mut glues)?;
                    }
                    Rvalue::BTreeContains { map, key } => {
                        btree::emit(item, Intrinsic::BTreeContains, Some(map), &[key.clone()], *dest, dest_ty, &mut temps, &mut ir, &mut glues)?;
                    }
                    Rvalue::BTreeRemove { map, key } => {
                        btree::emit(item, Intrinsic::BTreeRemove, Some(map), &[key.clone()], *dest, dest_ty, &mut temps, &mut ir, &mut glues)?;
                    }
                    Rvalue::BTreeEntryNew { map, key } => {
                        emit_btree_entry(item, *dest, map, key, &mut temps, &mut ir)?;
                    }
                    Rvalue::BTreeWalkNew { map } => {
                        emit_btree_walk(item, *dest, map, &mut temps, &mut ir)?;
                    }
                    Rvalue::BTreeOrInsert { entry, value } => {
                        emit_btree_or_insert(item, *dest, entry, value, &mut temps, &mut ir, &mut glues)?;
                    }
                    Rvalue::BTreeEntryPresent { entry } => {
                        emit_btree_entry_present(item, *dest, entry, &mut temps, &mut ir)?;
                    }
                    Rvalue::BTreeEntryIntoMut { entry } => {
                        emit_btree_entry_slot(item, *dest, entry, true, &mut temps, &mut ir)?;
                    }
                    Rvalue::BTreeEntryValue { entry, mutable } => {
                        let _ = mutable;
                        emit_btree_entry_slot(item, *dest, entry, false, &mut temps, &mut ir)?;
                    }
                    Rvalue::BTreeEntryInsert { entry, value } => {
                        emit_btree_entry_insert(item, *dest, entry, value, &mut temps, &mut ir)?;
                    }
                    Rvalue::BTreeEntryRemove { entry } => {
                        emit_btree_entry_remove(item, *dest, entry, &mut temps, &mut ir)?;
                    }
                    Rvalue::BTreeEntryRemoveEntry { entry } => {
                        emit_btree_entry_remove_entry(item, *dest, entry, &mut temps, &mut ir)?;
                    }
                    Rvalue::BTreeNext { map, index } => {
                        let _ = (map, index);
                        return Err("a `BTreeMap` iteration step reached codegen outside its loop".to_owned());
                    }
                    // A turn of `for item in &list`: the node at the cursor as the
                    // loop's reference, and the cursor moved to the next node.
                    Rvalue::ListStep { cursor } => {
                        list::emit_step(item, *cursor, *dest, dest_ty, &mut temps, &mut ir)?;
                    }
                    Rvalue::ListPop { list: list_place, elem, from_front } => {
                        list::emit_pop(item, list_place, *elem, *from_front, *dest, dest_ty, &mut temps, &mut ir)?;
                    }
                    // `list.clear()`: the caller's own module empties the list, so
                    // the element's destructor is a call this body can make.
                    Rvalue::ListClear { list: list_place, elem } => {
                        let (address, _) = place_address(item, list_place, &mut temps, &mut ir)?;
                        list::emit_drain(item, &address, *elem, &mut temps, &mut ir, &mut glues)?;
                    }
                    Rvalue::BTreeSetInsert { set, elem } => {
                        btree::emit(item, Intrinsic::BTreeSetInsert, Some(set), &[elem.clone()], *dest, dest_ty, &mut temps, &mut ir, &mut glues)?;
                    }
                    Rvalue::BTreeSetContains { set, elem } => {
                        btree::emit(item, Intrinsic::BTreeSetContains, Some(set), &[elem.clone()], *dest, dest_ty, &mut temps, &mut ir, &mut glues)?;
                    }
                    Rvalue::BTreeSetRemove { set, elem } => {
                        btree::emit(item, Intrinsic::BTreeSetRemove, Some(set), &[elem.clone()], *dest, dest_ty, &mut temps, &mut ir, &mut glues)?;
                    }
                    Rvalue::BTreeClear(set) => {
                        btree::emit(item, Intrinsic::BTreeClear, Some(set), &[], *dest, dest_ty, &mut temps, &mut ir, &mut glues)?;
                    }
                    Rvalue::BTreeAppend { map, other } => {
                        btree::emit_append(item, map, other, *dest, dest_ty, &mut temps, &mut ir, &mut glues)?;
                    }
                    Rvalue::CowView(value) => {
                        emit_cow_view(item, *dest, value, &mut temps, &mut ir)?;
                    }
                    Rvalue::CatchUnwind { callee: _, value: _ } => {
                        // Arm the checkpoint here; the call and the `Ok`
                        // answer that follow in this block run under it, and
                        // the block's terminator disarms it. The caught block
                        // is the one MIR built immediately before this block
                        // (`lower_catch_unwind`'s `caught_bb`).
                        emit_catch_arm(item, &mut catch_open, index, &mut temps, &mut ir)?;
                    }
                    // A push writes through the place, and the value it stores is
                    // nothing: the local it is assigned to is a `()` sink.
                    Rvalue::StrPush { base, value } => {
                        emit_str_push(item, base, value, &mut temps, &mut ir)?;
                    }
                    Rvalue::CharPush { base, value } => {
                        emit_char_push(item, base, value, &mut temps, &mut ir)?;
                    }
                    Rvalue::StrInsert { base, at, value } => {
                        emit_str_insert(item, base, at, value, &mut temps, &mut ir, site)?;
                    }
                    Rvalue::StrRemove { base, at } => {
                        emit_str_remove(item, *dest, base, at, &mut temps, &mut ir)?;
                    }
                    Rvalue::StrTruncate { base, len } => {
                        emit_str_truncate(item, base, len, &mut temps, &mut ir, site)?;
                    }
                    Rvalue::StrReplaceRange { base, start, end, start_written, end_written, inclusive, value } => {
                        emit_str_replace_range(
                            item,
                            base,
                            start,
                            end,
                            *start_written,
                            *end_written,
                            *inclusive,
                            value,
                            &mut temps,
                            &mut ir,
                            site,
                        )?;
                    }
                    // `as_str()` / `as_bytes()`: the buffer and its length are the
                    // two words a `&str` already is, so this is a load of each.
                    Rvalue::StringView(base) => {
                        let (data, len, _) = sequence_parts(item, base, &mut temps, &mut ir)?;
                        let whole = temps.next();
                        crate::text::w(format_args!("  %{whole} = insertvalue {{ ptr, i64 }} undef, ptr {data}, 0\n"), ir);
                        let view = temps.next();
                        crate::text::w(format_args!("  %{view} = insertvalue {{ ptr, i64 }} %{whole}, i64 {len}, 1\n"), ir);
                        crate::text::w(format_args!("  store {{ ptr, i64 }} %{view}, ptr %l{}\n", dest.0), ir);
                    }
                    // One turn of a `chars` loop: the scalar value at this byte
                    // offset, and the offset just past it (written into the loop's
                    // own counter, which is what `next` names).
                    Rvalue::StrCharStep { base, at, next } => {
                        let (data, len, _) = sequence_parts(item, base, &mut temps, &mut ir)?;
                        let (offset, _) = value_of(item, at, &mut temps, &mut ir)?;
                        let decoded = temps.next();
                        ir.push_str(&format!(
                            "  %{decoded} = call {{ i32, i64 }} @busty_utf8_decode(ptr {data}, i64 {offset}, i64 {len})\n"
                        ));
                        let code = temps.next();
                        crate::text::w(format_args!("  %{code} = extractvalue {{ i32, i64 }} %{decoded}, 0\n"), ir);
                        { crate::text::w(format_args!("  store i32 %{}, ptr %l{}\n", code, dest.0), ir); };
                        let after = temps.next();
                        crate::text::w(format_args!("  %{after} = extractvalue {{ i32, i64 }} %{decoded}, 1\n"), ir);
                        { crate::text::w(format_args!("  store i64 %{}, ptr %l{}\n", after, next.0), ir); };
                    }
                    // An empty vector is three zero words; a vector with room is
                    // one allocation of `n` elements' bytes and both counts set to
                    // `n`.
                    Rvalue::VecNew { .. } => {
                        { crate::text::w(format_args!("  store {} zeroinitializer, ptr %l{}\n", item.llvm(dest_ty), dest.0), ir); };
                    }
                    Rvalue::VecWithCapacity { elem, cap } => {
                        let (cap_value, _) = value_of(item, cap, &mut temps, &mut ir)?;
                        let (_, len_slot, cap_slot, ptr_slot) =
                            vec_words(item, &Place { local: *dest, projections: Vec::new() }, &mut temps, &mut ir)?;
                        let bytes = allocation_bytes(item, &cap_value, *elem, &mut temps, &mut ir, site);
                        let pointer = temps.next();
                        { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 noundef {})\n", pointer, bytes), ir); };
                        checked_allocation(&irwrite::ssa(&pointer), &mut temps, &mut ir);
                        { crate::text::w(format_args!("  store ptr %{}, ptr {}\n", pointer, ptr_slot), ir); };
                        // `with_capacity(n)` has no live elements: only the capacity
                        // is `n`.
                        { crate::text::w(format_args!("  store i64 0, ptr {}\n", len_slot), ir); };
                        { crate::text::w(format_args!("  store i64 {}, ptr {}\n", cap_value, cap_slot), ir); };
                    }
                    Rvalue::Capacity(place) => {
                        let (_, _, cap_slot, _) = vec_words(item, place, &mut temps, &mut ir)?;
                        let cap = temps.next();
                        irwrite::load_ty(ir, &cap, "i64", &cap_slot);
                        { crate::text::w(format_args!("  store i64 %{}, ptr %l{}\n", cap, dest.0), ir); };
                    }
                    // `v.next()`: the first live element, with everything after it
                    // moved down one place — the vector keeps the rest, which is
                    // where a materialised iterator's cursor would be.
                    Rvalue::PopFront(place) => {
                        let (_, len_slot, _, ptr_slot) = vec_words(item, place, &mut temps, &mut ir)?;
                        let option_ty = item.llvm(dest_ty);
                        let Some(payload_ty) = option_payload(item, dest_ty) else {
                            return Err("a first element read into a value that is not an option".to_owned());
                        };
                        let elem_ty = item.value_llvm(payload_ty);
                        let len = temps.next();
                        irwrite::load_ty(ir, &len, "i64", &len_slot);
                        let empty = temps.next();
                        { crate::text::w(format_args!("  %{} = icmp eq i64 %{}, 0\n", empty, len), ir); };
                        let (none_bb, some_bb, join_bb) = (temps.next(), temps.next(), temps.next());
                        { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", empty, none_bb, some_bb), ir); };
                        { crate::text::w(format_args!("{}:\n", none_bb), ir); };
                        store_option_none(item, &mut ir, dest_ty, *dest);
                        { crate::text::w(format_args!("  br label %{}\n", join_bb), ir); };
                        { crate::text::w(format_args!("{}:\n", some_bb), ir); };
                        let data = temps.next();
                        irwrite::load_ty(ir, &data, "ptr", &ptr_slot);
                        let value = temps.next();
                        { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", value, elem_ty, data), ir); };
                        let rest = temps.next();
                        { crate::text::w(format_args!("  %{} = sub i64 %{}, 1\n", rest, len), ir); };
                        let size = ty_shape(item, payload_ty).0.max(1);
                        let from = temps.next();
                        { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr %{}, i64 1\n", from, elem_ty, data), ir); };
                        let bytes = temps.next();
                        { crate::text::w(format_args!("  %{} = mul i64 %{}, {}\n", bytes, rest, size), ir); };
                        // The ranges overlap whenever the vector keeps more than one
                        // element, and `memcpy` on overlapping ranges is undefined
                        // behaviour: `memmove`, which is what `Rvalue::Remove`'s shift
                        // already calls, is the one that says the tail moves down in
                        // place.
                        { crate::text::w(format_args!("  call void @llvm.memmove.p0.p0.i64(ptr %{}, ptr %{}, i64 %{}, i1 false)\n", data, from, bytes), ir); };
                        { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", rest, len_slot), ir); };
                        store_option_some(
                            item,
                            &mut ir,
                            &mut temps,
                            dest_ty,
                            &elem_ty,
                            &irwrite::ssa(&value),
                            *dest,
                        );
                        { crate::text::w(format_args!("  br label %{}\n", join_bb), ir); };
                        { crate::text::w(format_args!("{}:\n", join_bb), ir); };
                    }
                    Rvalue::Pop(place) => {
                        let (_, len_slot, _, ptr_slot) = vec_words(item, place, &mut temps, &mut ir)?;
                        let option_ty = item.llvm(dest_ty);
                        let len = temps.next();
                        irwrite::load_ty(ir, &len, "i64", &len_slot);
                        let empty = temps.next();
                        { crate::text::w(format_args!("  %{} = icmp eq i64 %{}, 0\n", empty, len), ir); };
                        let (none_bb, some_bb, join_bb) = (temps.next(), temps.next(), temps.next());
                        { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", empty, none_bb, some_bb), ir); };
                        { crate::text::w(format_args!("{}:\n", none_bb), ir); };
                        store_option_none(item, &mut ir, dest_ty, *dest);
                        { crate::text::w(format_args!("  br label %{}\n", join_bb), ir); };
                        { crate::text::w(format_args!("{}:\n", some_bb), ir); };
                        let last = temps.next();
                        { crate::text::w(format_args!("  %{} = sub i64 %{}, 1\n", last, len), ir); };
                        let data = temps.next();
                        irwrite::load_ty(ir, &data, "ptr", &ptr_slot);
                        let Some(payload_ty) = option_payload(item, dest_ty) else {
                            return Err("a pop into a value that is not an option".to_owned());
                        };
                        // An element with no bytes has nothing to load: the option's
                        // payload is zero bytes, so the tagged value is the whole
                        // answer and the length is the only thing that changes.
                        if ty_shape(item, payload_ty).0 == 0 {
                            let tagged = temps.next();
                            { crate::text::w(format_args!("  %{} = insertvalue {} undef, i1 true, 0\n", tagged, option_ty), ir); };
                            { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", option_ty, tagged, dest.0), ir); };
                            { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", last, len_slot), ir); };
                            { crate::text::w(format_args!("  br label %{}\n", join_bb), ir); };
                            { crate::text::w(format_args!("{}:\n", join_bb), ir); };
                            continue;
                        }
                        let elem_ty = item.value_llvm(payload_ty);
                        let at = temps.next();
                        { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr %{}, i64 %{}\n", at, elem_ty, data, last), ir); };
                        let value = temps.next();
                        { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", value, elem_ty, at), ir); };
                        store_option_some(
                            item,
                            &mut ir,
                            &mut temps,
                            dest_ty,
                            &elem_ty,
                            &irwrite::ssa(&value),
                            *dest,
                        );
                        { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", last, len_slot), ir); };
                        { crate::text::w(format_args!("  br label %{}\n", join_bb), ir); };
                        { crate::text::w(format_args!("{}:\n", join_bb), ir); };
                    }
                    // `o.as_ref()`: the tag where the option keeps it, and the
                    // address of the payload beside it. Both are read out of the
                    // place the option lives in — nothing is copied, so a payload
                    // that owns a buffer stays owned by the option.
                    Rvalue::OptionAsRef(place) => {
                        let (pointer, ty) = place_address(item, place, &mut temps, &mut ir)?;
                        let Ty::Option { elem } = ty else {
                            return Err(format!("an `as_ref` of a `{}`, which is not an option", ty.name()));
                        };
                        let option_ty = item.llvm(ty);
                        // The tag: the niche word's test, or the field a tagged
                        // option keeps it in.
                        let tag = match busty_store::elem_niche(elem, item.layouts) {
                            Some(niche) => {
                                let word_at = temps.next();
                                { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 {}\n", word_at, pointer, niche.at), ir); };
                                let word = temps.next();
                                irwrite::load_ty(ir, &word, niche_word_llvm(niche), &irwrite::ssa(&word_at));
                                let tag = temps.next();
                                { crate::text::w(format_args!("  %{} = icmp ne {} %{}, {}\n", tag, niche_word_llvm(niche), word, niche_pattern(niche)), ir); };
                                tag
                            }
                            None => {
                                let tag_at = temps.next();
                                { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr {}, i32 0, i32 0\n", tag_at, option_ty, pointer), ir); };
                                let tag = temps.next();
                                irwrite::load_ty(ir, &tag, "i1", &irwrite::ssa(&tag_at));
                                tag
                            }
                        };
                        // The payload's address: the option itself where the niche
                        // is its payload's first word, its second field otherwise.
                        let payload = match busty_store::elem_niche(elem, item.layouts) {
                            Some(_) => pointer,
                            None => {
                                let payload = temps.next();
                                { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr {}, i32 0, i32 1\n", payload, option_ty, pointer), ir); };
                                irwrite::ssa(&payload)
                            }
                        };
                        // `Option<&T>` is the reference, and `None` its null word.
                        let borrowed = temps.next();
                        { crate::text::w(format_args!("  %{} = select i1 %{}, ptr {}, ptr null\n", borrowed, tag, payload), ir); };
                        { crate::text::w(format_args!("  store ptr %{}, ptr %l{}\n", borrowed, dest.0), ir); };
                    }
                    // `v.remove(i)`: the element moves out into the destination and
                    // the tail moves down over the hole it left. What the buffer
                    // keeps above the new length is a stale copy of values that are
                    // now the caller's or further down: no glue runs past the
                    // length, so nothing is released twice.
                    Rvalue::Remove { base, index, elem } => {
                        let header = vec_header(item, base, &mut temps, &mut ir)?;
                        if header.elem != *elem {
                            return Err(format!("a remove from a `Vec<{:?}>` at an element of `{elem:?}`", header.elem));
                        }
                        let (at, _) = value_of(item, index, &mut temps, &mut ir)?;
                        let fits = temps.next();
                        { crate::text::w(format_args!("  %{} = icmp ult i64 {}, {}\n", fits, at, header.len), ir); };
                        let (inside, outside) = (temps.next(), temps.next());
                        { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", fits, inside, outside), ir); };
                        { crate::text::w(format_args!("{}:\n  call void @busty_panic_index(i64 {}, i64 {}, ptr {})\n  unreachable\n", outside, header.len, at, site), ir); };
                        { crate::text::w(format_args!("{}:\n", inside), ir); };
                        let element = elem_ty(item, *elem);
                        // An element of no bytes is taken out by the length alone:
                        // there is no value to load and the frame has no slot for
                        // one, so the taken value is `()` and nothing moves. The
                        // load/store pair emitted anyway read as an eight-byte load
                        // from the element's address — a null buffer for a `Vec<Z>` —
                        // which faulted on the native arm.
                        if irwrite::is_void(item, element) {
                            let shorter = temps.next();
                            { crate::text::w(format_args!("  %{} = sub i64 {}, 1\n", shorter, header.len), ir); };
                            { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", shorter, header.len_slot), ir); };
                            continue;
                        }
                        let taken_at = element_address(item, element, &header.data, &at, &mut temps, &mut ir);
                        let taken = temps.next();
                        { crate::text::w(format_args!("  %{} = load {}, ptr {}\n", taken, item.value_llvm(element), taken_at), ir); };
                        { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", item.value_llvm(element), taken, dest.0), ir); };
                        let next = temps.next();
                        { crate::text::w(format_args!("  %{} = add i64 {}, 1\n", next, at), ir); };
                        let from = element_address(item, element, &header.data, &irwrite::ssa(&next), &mut temps, &mut ir);
                        let shifting = temps.next();
                        { crate::text::w(format_args!("  %{} = sub i64 {}, {}\n", shifting, header.len, at), ir); };
                        let after = temps.next();
                        { crate::text::w(format_args!("  %{} = sub i64 %{}, 1\n", after, shifting), ir); };
                        let bytes = shift_bytes(item, element, &irwrite::ssa(&after), &mut temps, &mut ir);
                        { crate::text::w(format_args!("  call void @llvm.memmove.p0.p0.i64(ptr {}, ptr {}, i64 {}, i1 false)\n", taken_at, from, bytes), ir); };
                        let shorter = temps.next();
                        { crate::text::w(format_args!("  %{} = sub i64 {}, 1\n", shorter, header.len), ir); };
                        { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", shorter, header.len_slot), ir); };
                    }
                    Rvalue::OptionTag { value, negated } => {
                        let (value, ty) = value_at(item, value, &mut temps, &mut ir)?;
                        // A pattern's scrutinee may be a reference — `match r { Some(v) => … }`
                        // with `r: &Option<T>`, which rustc's default binding mode reads
                        // through. The reference is one word and holds no tag to extract,
                        // so the tag is loaded from the field the option's own layout
                        // puts it in.
                        let (value, pointee, through) = through_references(item, value, ty, &mut temps, &mut ir)?;
                        let tag = match busty_store::option_niche(pointee, item.layouts) {
                            // A niche'd option has no tag: `Some` is "the word is not
                            // the pattern no value of the payload type has".
                            Some(niche) => {
                                option_niche_tag(item, &mut ir, &mut temps, &value, pointee, through, niche)
                            }
                            None => {
                                let option_ty = match pointee {
                                    Ty::Option { elem } => {
                                        format!("{{ i1, {} }}", item.value_llvm(elem_ty(item, elem)))
                                    }
                                    // A raw pointer's null is a value, so its tag
                                    // sits beside the address.
                                    Ty::OptRef { .. } => "{ i1, ptr }".to_owned(),
                                    other => {
                                        return Err(format!(
                                            "a tag read from a `{}`, which is not an option",
                                            other.name()
                                        ));
                                    }
                                };
                                let tag = temps.next();
                                if through {
                                    let at = temps.next();
                                    { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr {}, i32 0, i32 0\n", at, option_ty, value), ir); };
                                    irwrite::load_ty(ir, &tag, "i1", &irwrite::ssa(&at));
                                } else {
                                    { crate::text::w(format_args!("  %{} = extractvalue {} {}, 0\n", tag, option_ty, value), ir); };
                                }
                                tag
                            }
                        };
                        if *negated {
                            let flipped = temps.next();
                            { crate::text::w(format_args!("  %{} = xor i1 %{}, true\n", flipped, tag), ir); };
                            { crate::text::w(format_args!("  store i1 %{}, ptr %l{}\n", flipped, dest.0), ir); };
                        } else {
                            { crate::text::w(format_args!("  store i1 %{}, ptr %l{}\n", tag, dest.0), ir); };
                        }
                    }
                    // An array is filled element by element straight into the
                    // local that holds it. An `insertvalue` chain would name the
                    // whole array type once per element and make the IR quadratic in
                    // the length, which a `[0; 10000]` shows as minutes of codegen.
                    Rvalue::ArrayLiteral(elements) => {
                        let Ty::Array { elem, .. } = dest_ty else {
                            return Err("an array literal into a value that is not an array".to_owned());
                        };
                        let element_ty = elem_ty(item, elem);
                        let elem_ty = item.value_llvm(element_ty);
                        let base = temps.next();
                        { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr %l{}, i64 0, i64 0\n", base, item.llvm(dest_ty), dest.0), ir); };
                        // A large literal of constants — a crate's lookup table,
                        // materialised into every body that reads the static — is
                        // one byte global and one copy, not a gep and a store per
                        // element: the per-element form makes the module text, and
                        // every structure built from it, grow with the table.
                        if let Some(bytes) = const_array_bytes(item, dest_ty, elements, &const_assigns) {
                            let name = format!(".constarr.{}", const_globals.len());
                            const_globals.push(bytes.clone());
                            { crate::text::w(format_args!("  call void @llvm.memcpy.p0.p0.i64(ptr %{}, ptr @{}, i64 {}, i1 false)\n", base, name, bytes.len()), ir); };
                            continue;
                        }
                        for (index, element) in elements.iter().enumerate() {
                            let (value, _) = value_of(item, element, &mut temps, &mut ir)?;
                            let slot = temps.next();
                            { crate::text::w(format_args!("  %{} = getelementptr {}, ptr %{}, i64 {}\n", slot, elem_ty, base, index), ir); };
                            // The *value* is spelled for its own type: a zero-sized
                            // element answers `0` from `value_of`, and `store {} 0` is
                            // a constant of the wrong type. `operand_llvm` is the one
                            // place that knows a no-bytes value is `{} zeroinitializer`.
                            let held = item.operand_llvm(element_ty, &value);
                            { crate::text::w(format_args!("  store {}, ptr %{}\n", held, slot), ir); };
                        }
                    }
                    Rvalue::ArrayRepeat { value, len } => {
                        let Ty::Array { elem, .. } = dest_ty else {
                            return Err("a repeat into a value that is not an array".to_owned());
                        };
                        let element_ty = elem_ty(item, elem);
                        let elem_ty = item.value_llvm(element_ty);
                        let (value, _) = value_of(item, value, &mut temps, &mut ir)?;
                        let base = temps.next();
                        { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr %l{}, i64 0, i64 0\n", base, item.llvm(dest_ty), dest.0), ir); };
                        // One store per element in a loop, not `len` instructions:
                        // the value is the same one every turn, and the length is the
                        // type's. The counter is a stack slot rather than a `phi`
                        // because a statement before this one may have left the block
                        // in the middle of a bounds check, so this block's own label is
                        // not the predecessor.
                        let counter = temps.slot("i64");
                        { crate::text::w(format_args!("  store i64 0, ptr %{}\n", counter), ir); };
                        let head = temps.next();
                        let slot = temps.next();
                        let more = temps.next();
                        let body = temps.next();
                        let next = temps.next();
                        let done = temps.next();
                        // The length is tested before the first store, so a
                        // `[v; 0]` writes nothing.
                        { crate::text::w(format_args!("  br label %{}\n", head), ir); };
                        { crate::text::w(format_args!("{}:\n", head), ir); };
                        irwrite::load_ty(ir, &slot, "i64", &irwrite::ssa(&counter));
                        { crate::text::w(format_args!("  %{} = icmp ult i64 %{}, {}\n", more, slot, len), ir); };
                        { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", more, body, done), ir); };
                        { crate::text::w(format_args!("{}:\n", body), ir); };
                        let address = temps.next();
                        { crate::text::w(format_args!("  %{} = getelementptr {}, ptr %{}, i64 %{}\n", address, elem_ty, base, slot), ir); };
                        // Same as the literal above: the operand, not just the type,
                        // has to be spelled for a value of no bytes.
                        let held = item.operand_llvm(element_ty, &value);
                        { crate::text::w(format_args!("  store {}, ptr %{}\n", held, address), ir); };
                        { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", next, slot), ir); };
                        { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", next, counter), ir); };
                        { crate::text::w(format_args!("  br label %{}\n", head), ir); };
                        { crate::text::w(format_args!("{}:\n", done), ir); };
                    }
                    Rvalue::MakeSlice { place, .. } => {
                        let (data, len, _) = sequence_parts(item, place, &mut temps, &mut ir)?;
                        let with_data = temps.next();
                        ir.push_str(&format!(
                            "  %{with_data} = insertvalue {{ ptr, i64 }} undef, ptr {data}, 0\n"
                        ));
                        let done = temps.next();
                        ir.push_str(&format!(
                            "  %{done} = insertvalue {{ ptr, i64 }} %{with_data}, i64 {len}, 1\n"
                        ));
                        crate::text::w(format_args!("  store {{ ptr, i64 }} %{done}, ptr %l{}\n", dest.0), ir);
                    }
                    Rvalue::StrLit { index, len } => {
                        let with_data = temps.next();
                        ir.push_str(&format!(
                            "  %{with_data} = insertvalue {{ ptr, i64 }} undef, ptr {}, 0\n",
                            literal_label(item, *index)?
                        ));
                        let done = temps.next();
                        ir.push_str(&format!(
                            "  %{done} = insertvalue {{ ptr, i64 }} %{with_data}, i64 {len}, 1\n"
                        ));
                        crate::text::w(format_args!("  store {{ ptr, i64 }} %{done}, ptr %l{}\n", dest.0), ir);
                    }
                    // A byte literal's bytes are read-only data, and the value is
                    // where they start: the pair a `&[u8]` is, or the address
                    // alone for a thin `&[u8; N]`.
                    Rvalue::BytesLit { index, len } => {
                        let label = literal_label(item, *index)?;
                        if item.llvm(dest_ty) == "ptr" {
                            { crate::text::w(format_args!("  store ptr {}, ptr %l{}\n", label, dest.0), ir); };
                        } else {
                            crate::text::w(format_args!("  store {{ ptr, i64 }} {{ ptr {label}, i64 {len} }}, ptr %l{}\n", dest.0), ir);
                        }
                    }
                    // A promoted constant: its value is read-only data this module
                    // placed before the body, and what the slot holds is where it is
                    // — the pair a `&[T]` is, or the address alone for `&T`.
                    Rvalue::ConstLit { index } => {
                        let (ty_text, value_text) = consts_text
                            .get(*index as usize)
                            .ok_or_else(|| format!("a promoted constant {index}, which this module did not place"))?;
                        { crate::text::w(format_args!("  store {} {}, ptr %l{}\n", ty_text, value_text, dest.0), ir); };
                    }
                    Rvalue::SliceDataPtr(value) => {
                        let (data, _, _) = sequence_parts_of_value(item, value, &mut temps, &mut ir)?;
                        { crate::text::w(format_args!("  store ptr {}, ptr %l{}\n", data, dest.0), ir); };
                    }
                    Rvalue::SliceRange { base, start, end, inclusive } => {
                        let (data, len, elem) = sequence_parts(item, base, &mut temps, &mut ir)?;
                        let (start_value, _) = value_of(item, start, &mut temps, &mut ir)?;
                        let (end_value, _) = value_of(item, end, &mut temps, &mut ir)?;
                        // An inclusive range reads one past the end it names, so it is
                        // inside the length when the end itself is — one less than the
                        // half-open bound. The step that turns it into a half-open end
                        // happens *after* the two checks: stepping `usize::MAX` first
                        // wraps to 0 and would pass both of them.
                        let written_end = end_value.clone();
                        let inside_op = match inclusive {
                            true => "ult",
                            false => "ule",
                        };
                        // rustc checks the two ends against the length before it
                        // checks their order, which is why `&a[5..3]` reports the
                        // start and `&a[2..1]` reports the order.
                        let started = temps.next();
                        { crate::text::w(format_args!("  %{} = icmp ule i64 {}, {}\n", started, start_value, len), ir); };
                        { crate::text::w(format_args!("  br i1 %{}, label %{}.in, label %{}.out\n", started, started, started), ir); };
                        { crate::text::w(format_args!("{}.out:\n  call void @busty_panic_slice_start(i64 {}, i64 {}, ptr {})\n  unreachable\n", started, start_value, len, site), ir); };
                        { crate::text::w(format_args!("{}.in:\n", started), ir); };
                        let inside = temps.next();
                        { crate::text::w(format_args!("  %{} = icmp {} i64 {}, {}\n", inside, inside_op, written_end, len), ir); };
                        { crate::text::w(format_args!("  br i1 %{}, label %{}.in, label %{}.out\n", inside, inside, inside), ir); };
                        { crate::text::w(format_args!("{}.out:\n  call void @busty_panic_slice_end(i64 {}, i64 {}, ptr {})\n  unreachable\n", inside, written_end, len, site), ir); };
                        { crate::text::w(format_args!("{}.in:\n", inside), ir); };
                        let end_value = match inclusive {
                            true => {
                                let stepped = temps.next();
                                { crate::text::w(format_args!("  %{} = add i64 {}, 1\n", stepped, written_end), ir); };
                                irwrite::ssa(&stepped)
                            }
                            false => written_end,
                        };
                        let ordered = temps.next();
                        { crate::text::w(format_args!("  %{} = icmp ule i64 {}, {}\n", ordered, start_value, end_value), ir); };
                        { crate::text::w(format_args!("  br i1 %{}, label %{}.in, label %{}.out\n", ordered, ordered, ordered), ir); };
                        { crate::text::w(format_args!("{}.out:\n  call void @busty_panic_slice_order(i64 {}, i64 {}, ptr {})\n  unreachable\n", ordered, start_value, end_value, site), ir); };
                        { crate::text::w(format_args!("{}.in:\n", ordered), ir); };
                        let at = temps.next();
                        { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr {}, i64 {}\n", at, item.value_llvm(elem), data, start_value), ir); };
                        let length = temps.next();
                        { crate::text::w(format_args!("  %{} = sub i64 {}, {}\n", length, end_value, start_value), ir); };
                        let with_data = temps.next();
                        ir.push_str(&format!(
                            "  %{with_data} = insertvalue {{ ptr, i64 }} undef, ptr %{at}, 0\n"
                        ));
                        let done = temps.next();
                        ir.push_str(&format!(
                            "  %{done} = insertvalue {{ ptr, i64 }} %{with_data}, i64 %{length}, 1\n"
                        ));
                        crate::text::w(format_args!("  store {{ ptr, i64 }} %{done}, ptr %l{}\n", dest.0), ir);
                    }
                    Rvalue::ElementRef { base, index } => {
                        let (element, _) = checked_element(item, base, index, &mut temps, &mut ir, site)?;
                        { crate::text::w(format_args!("  store ptr {}, ptr %l{}\n", element, dest.0), ir); };
                    }
                    // `v[i].len()` on a sequence of vectors: the element's second
                    // word, read through the address the bounds check made.
                    Rvalue::ElementLen { base, index } => {
                        let (element, elem_ty) = checked_element(item, base, index, &mut temps, &mut ir, site)?;
                        let slot = temps.next();
                        { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr {}, i32 0, i32 1\n", slot, item.value_llvm(elem_ty), element), ir); };
                        let len = temps.next();
                        irwrite::load_ty(ir, &len, "i64", &irwrite::ssa(&slot));
                        { crate::text::w(format_args!("  store i64 %{}, ptr %l{}\n", len, dest.0), ir); };
                    }
                    Rvalue::Index { base, index } => {
                        let (element, elem) = checked_element(item, base, index, &mut temps, &mut ir, site)?;
                        if !irwrite::is_void(item, elem) {
                            let loaded = temps.next();
                            { crate::text::w(format_args!("  %{} = load {}, ptr {}\n", loaded, item.value_llvm(elem), element), ir); };
                            { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", item.value_llvm(elem), loaded, dest.0), ir); };
                        }
                    }
                    Rvalue::Deref(pointer) => {
                        let (address, _) = value_of(item, pointer, &mut temps, &mut ir)?;
                        let value_ty = item.llvm(dest_ty);
                        if value_ty != "void" {
                            let loaded = temps.next();
                            { crate::text::w(format_args!("  %{} = load {}, ptr {}\n", loaded, value_ty, address), ir); };
                            { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", value_ty, loaded, dest.0), ir); };
                        }
                    }
                    Rvalue::Cast { value, to } => {
                        let (text, from) = value_of(item, value, &mut temps, &mut ir)?;
                        let converted = cast_value(&mut temps, &mut ir, item, &text, from, *to)?;
                        irwrite::spill(&mut ir, item, dest_ty, &converted, dest.0);
                    }
                    Rvalue::ElementGet { base, index, checked } => {
                        let (index_value, _) = value_of(item, index, &mut temps, &mut ir)?;
                        let (data, len, elem) = sequence_parts(item, base, &mut temps, &mut ir)?;
                        let element_ty = item.value_llvm(elem);
                        let address = temps.next();
                        match checked {
                            true => {
                                let inside = temps.next();
                                { crate::text::w(format_args!("  %{} = icmp ult i64 {}, {}\n", inside, index_value, len), ir); };
                                // An index that missed is replaced by the first
                                // element's, so the address computed is always one
                                // the buffer has and only the tag says whether it is
                                // the caller's.
                                let safe = temps.next();
                                { crate::text::w(format_args!("  %{} = select i1 %{}, i64 {}, i64 0\n", safe, inside, index_value), ir); };
                                match element_ty == "void" {
                                    true => { crate::text::w(format_args!("  %{} = getelementptr inbounds i8, ptr {}, i64 0\n", address, data), ir); },
                                    false => { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr {}, i64 %{}\n", address, element_ty, data, safe), ir); },
                                }
                                // `Option<&T>` is the reference, and an index that
                                // missed is its null word.
                                let chosen = temps.next();
                                { crate::text::w(format_args!("  %{} = select i1 %{}, ptr %{}, ptr null\n", chosen, inside, address), ir); };
                                { crate::text::w(format_args!("  store ptr %{}, ptr %l{}\n", chosen, dest.0), ir); };
                            }
                            false => {
                                // `get_unchecked`: the caller promised the index is in
                                // bounds, so there is no compare and no clamp — the
                                // address is the index's own, as in rustc.
                                match element_ty == "void" {
                                    true => { crate::text::w(format_args!("  %{} = getelementptr inbounds i8, ptr {}, i64 0\n", address, data), ir); },
                                    false => { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr {}, i64 {}\n", address, element_ty, data, index_value), ir); },
                                }
                                { crate::text::w(format_args!("  store ptr %{}, ptr %l{}\n", address, dest.0), ir); };
                            }
                        }
                    }
                    Rvalue::UnwrapOr { value, default } => {
                        let (value, ty) = value_of(item, value, &mut temps, &mut ir)?;
                        let (default, _) = value_of(item, default, &mut temps, &mut ir)?;
                        // `Option<&T>` only: an `Option<T>` is master's own
                        // `OptionUnwrapOr`, which reads the payload at the element's
                        // own type. A reference's option *is* the reference, so the
                        // payload is the value and the tag is the null word's test.
                        let (tag, payload) = match busty_store::option_niche(ty, item.layouts) {
                            Some(niche) => (
                                option_niche_tag(item, &mut ir, &mut temps, &value, ty, false, niche),
                                value.clone(),
                            ),
                            None => {
                                let Ty::OptRef { .. } = ty else {
                                    return Err(format!(
                                        "`unwrap_or` on a `{}`, which is not an `Option<&T>`",
                                        ty.name()
                                    ));
                                };
                                let tag = temps.next();
                                crate::text::w(format_args!("  %{tag} = extractvalue {{ i1, ptr }} {value}, 0\n"), ir);
                                let payload = temps.next();
                                crate::text::w(format_args!("  %{payload} = extractvalue {{ i1, ptr }} {value}, 1\n"), ir);
                                (tag, irwrite::ssa(&payload))
                            }
                        };
                        let payload_ty = item.llvm(dest_ty);
                        let chosen = temps.next();
                        { crate::text::w(format_args!("  %{} = select i1 %{}, {} {}, {} {}\n", chosen, tag, payload_ty, payload, payload_ty, default), ir); };
                        { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", payload_ty, chosen, dest.0), ir); };
                    }
                    Rvalue::IntMethod { op, value, arg, arg2 } => {
                        let (value, ty) = value_of(item, value, &mut temps, &mut ir)?;
                        let rendered = int_method(item, &mut temps, &mut ir, *op, &value, ty, dest_ty, arg.as_ref(), arg2.as_ref(), site)?;
                        irwrite::spill(&mut ir, item, dest_ty, &rendered, dest.0);
                    }
                    Rvalue::PtrOffset { value, count } => {
                        let (base, _) = value_of(item, value, &mut temps, &mut ir)?;
                        let (n, n_ty) = value_of(item, count, &mut temps, &mut ir)?;
                        let elem = match dest_ty {
                            Ty::RawPtr { elem, .. } => elem,
                            other => return Err(format!("an offset of a `{}`, which is not a raw pointer", other.name())),
                        };
                        // A count that is already 64 bits is not widened: `isize`
                        // is, and `sext i64 2 to i64` is not a cast LLVM will
                        // verify. A narrower count keeps its own signedness.
                        let widened = match n_ty {
                            Ty::Int(busty_store::IntTy::Usize) => n,
                            t if item.llvm(t) == "i64" => n,
                            t => {
                                let temp = temps.next();
                                let from = item.llvm(t);
                                let op = match t {
                                    Ty::Int(int) if int.signed() => "sext",
                                    _ => "zext",
                                };
                                { crate::text::w(format_args!("  %{} = {} {} {} to i64\n", temp, op, from, n), ir); };
                                irwrite::ssa(&temp)
                            }
                        };
                        let advanced = temps.next();
                        { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr {}, i64 {}\n", advanced, item.value_llvm(elem_ty(item, elem)), base, widened), ir); };
                        { crate::text::w(format_args!("  store ptr %{}, ptr %l{}\n", advanced, dest.0), ir); };
                    }
                    Rvalue::PtrCopy { src, dst, count, overlapping } => {
                        let (from, _) = value_of(item, src, &mut temps, &mut ir)?;
                        let (to, _) = value_of(item, dst, &mut temps, &mut ir)?;
                        let (n, _) = value_of(item, count, &mut temps, &mut ir)?;
                        let elem = match dest_ty {
                            Ty::Unit => {
                                // The count's element is the source's; the
                                // destination unit carries none of its own.
                                match operand_ty(item, src) {
                                    Some(Ty::RawPtr { elem, .. }) => elem,
                                    _ => ElemTy::Int(busty_store::IntTy::U8),
                                }
                            }
                            Ty::RawPtr { elem, .. } => elem,
                            other => return Err(format!("a copy into a `{}`, which is not a raw pointer", other.name())),
                        };
                        let size = elem_bytes(item, elem);
                        let bytes = temps.next();
                        if size == 1 {
                            { crate::text::w(format_args!("  %{} = mul i64 {}, 1\n", bytes, n), ir); };
                        } else {
                            { crate::text::w(format_args!("  %{} = mul i64 {}, {}\n", bytes, n, size), ir); };
                        }
                        // `copy` may overlap (ryu shifts its own buffer by
                        // one), so it lowers to `memmove`; `copy_nonoverlapping`
                        // promises disjoint regions and lowers to `memcpy`. The
                        // checker has already refused a count or element
                        // mismatch.
                        if *overlapping {
                            { crate::text::w(format_args!("  call void @llvm.memmove.p0.p0.i64(ptr {}, ptr {}, i64 %{}, i1 false)\n", to, from, bytes), ir); };
                        } else {
                            { crate::text::w(format_args!("  call void @llvm.memcpy.p0.p0.i64(ptr {}, ptr {}, i64 %{}, i1 false)\n", to, from, bytes), ir); };
                        }
                    }
                    Rvalue::PtrWriteBytes { dst, value, count } => {
                        let (to, _) = value_of(item, dst, &mut temps, &mut ir)?;
                        let (val, _) = value_of(item, value, &mut temps, &mut ir)?;
                        let (n, _) = value_of(item, count, &mut temps, &mut ir)?;
                        let elem = match dest_ty {
                            Ty::Unit => match operand_ty(item, dst) {
                                Some(Ty::RawPtr { elem, .. }) => elem,
                                _ => ElemTy::Int(busty_store::IntTy::U8),
                            },
                            Ty::RawPtr { elem, .. } => elem,
                            other => {
                                return Err(format!("a fill of a `{}`, which is not a raw pointer", other.name()))
                            }
                        };
                        // The count is in elements of the pointee, so the length
                        // is scaled here exactly as `PtrCopy`'s is: a
                        // `write_bytes::<u32>(p, 0, 2)` fills eight bytes. The
                        // fill byte itself is never scaled — it is a `u8` at
                        // every pointee width.
                        let size = elem_bytes(item, elem);
                        let bytes = temps.next();
                        if size == 1 {
                            { crate::text::w(format_args!("  %{} = mul i64 {}, 1\n", bytes, n), ir); };
                        } else {
                            { crate::text::w(format_args!("  %{} = mul i64 {}, {}\n", bytes, n, size), ir); };
                        }
                        { crate::text::w(format_args!("  call void @llvm.memset.p0.i64(ptr {}, i8 {}, i64 %{}, i1 false)\n", to, val, bytes), ir); };
                    }
                    // `busty_elem_eq(left, right, stride, kind)`: the one element
                    // comparison `[T] == [T]` and `Vec::dedup` ask, as a `bool`.
                    Rvalue::ElemEq { left, right, stride, kind } => {
                        let (a, _) = value_of(item, left, &mut temps, &mut ir)?;
                        let (b, _) = value_of(item, right, &mut temps, &mut ir)?;
                        let equal = temps.next();
                        { crate::text::w(format_args!("  %{} = call i32 @busty_elem_eq(ptr noundef {}, ptr noundef {}, i64 {}, i64 {})\n", equal, a, b, stride, kind), ir); };
                        let yes = temps.next();
                        { crate::text::w(format_args!("  %{} = icmp ne i32 %{}, 0\n", yes, equal), ir); };
                        { crate::text::w(format_args!("  store i1 %{}, ptr %l{}\n", yes, dest.0), ir); };
                    }
                    Rvalue::Use(operand) => {
                        // The same copy through an operand: a wide aggregate is
                        // bytes in one place and bytes in the other, never an SSA
                        // value that names every element (`copies_as_bytes`). This is
                        // the shape `let a = [0u8; 524288];` reaches codegen in — the
                        // repeat fills a temporary and the binding copies it — so the
                        // `load [524288 x i8]` that killed clang's selection came from
                        // here and not from `Read`.
                        let wide = match operand {
                            Operand::Copy(from)
                                if copies_as_bytes(item, dest_ty) && operand_ty(item, operand) == Some(dest_ty) =>
                            {
                                Some(*from)
                            }
                            _ => None,
                        };
                        match wide {
                            Some(from) => { crate::text::w(format_args!("  call void @llvm.memmove.p0.p0.i64(ptr %l{}, ptr %l{}, i64 {}, i1 false)\n", dest.0, from.0, size_of(item, dest_ty)), ir); },
                            None => {
                                let (value, _) = value_of(item, operand, &mut temps, &mut ir)?;
                                irwrite::spill(&mut ir, item, dest_ty, &value, dest.0);
                            }
                        }
                    }
                    // `Option` is `{ i1, T }` — the tag, then the payload — or, where
                    // the payload leaves a bit pattern unused, the payload itself.
                    Rvalue::OptionSome(value) => {
                        let (payload, _) = value_of(item, value, &mut temps, &mut ir)?;
                        let option = item.llvm(dest_ty);
                        match busty_store::option_niche(dest_ty, item.layouts) {
                            // `Some(v)` *is* `v`: a reference, a box, a function
                            // pointer or a char, with the tag in the value.
                            Some(_) => {
                                { crate::text::w(format_args!("  store {} {}, ptr %l{}\n", option, payload, dest.0), ir); };
                            }
                            None => {
                                let tagged = temps.next();
                                { crate::text::w(format_args!("  %{} = insertvalue {} undef, i1 1, 0\n", tagged, option), ir); };
                                let filled = temps.next();
                                let filled_operand = match dest_ty {
                                    Ty::Option { elem } => item.operand_llvm(elem_ty(item, elem), &payload),
                                    // A raw pointer's null is a value, so its tag
                                    // stays beside the address.
                                    Ty::OptRef { raw: true, .. } => format!("ptr {payload}"),
                                    other => {
                                        return Err(format!("`Some` into a `{}`", other.name()));
                                    }
                                };
                                { crate::text::w(format_args!("  %{} = insertvalue {} %{}, {}, 1\n", filled, option, tagged, filled_operand), ir); };
                                { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", option, filled, dest.0), ir); };
                            }
                        }
                    }
                    Rvalue::OptionNone { .. } => {
                        let option = item.llvm(dest_ty);
                        match busty_store::option_niche(dest_ty, item.layouts) {
                            // The pattern no value of the payload type has.
                            Some(niche) => {
                                let empty = niche_none_text(item, option.as_str(), niche);
                                { crate::text::w(format_args!("  store {} {}, ptr %l{}\n", option, empty, dest.0), ir); };
                            }
                            None => {
                                let tagged = temps.next();
                                { crate::text::w(format_args!("  %{} = insertvalue {} undef, i1 0, 0\n", tagged, option), ir); };
                                { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", option, tagged, dest.0), ir); };
                            }
                        }
                    }
                    // The payload of an `{ i1, T }`: the caller has branched on
                    // the tag, so the member is the one the option wrote.
                    Rvalue::OptionPayload(value) => {
                        let (value, ty) = value_at(item, value, &mut temps, &mut ir)?;
                        // The tag was read through the reference the scrutinee is, so
                        // the payload is too: a `&Option<T>`'s member is the field of
                        // the option it points at, not of the pointer.
                        let (value, pointee, through) = through_references(item, value, ty, &mut temps, &mut ir)?;
                        let payload_ty = item.value_llvm(dest_ty);
                        // A niche'd option *is* its payload, so nothing is taken
                        // apart: the value is the reference, the box, the char.
                        if busty_store::option_niche(pointee, item.layouts).is_some() {
                            if !irwrite::is_void(item, dest_ty) {
                                if through {
                                    let temp = temps.next();
                                    { crate::text::w(format_args!("  %{} = load {}, ptr {}\n", temp, payload_ty, value), ir); };
                                    { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", payload_ty, temp, dest.0), ir); };
                                } else {
                                    { crate::text::w(format_args!("  store {} {}, ptr %l{}\n", payload_ty, value, dest.0), ir); };
                                }
                            }
                            continue;
                        }
                        // A raw pointer's payload is the address; its tag is the
                        // field beside it, because its null is a value.
                        let (elem, is_optref) = match pointee {
                            Ty::Option { elem } => (elem, false),
                            Ty::OptRef { elem, .. } => (elem, true),
                            other => return Err(format!("a payload read from a `{}`", other.name())),
                        };
                        let payload_ty = if is_optref {
                            "ptr".to_owned()
                        } else {
                            item.value_llvm(elem_ty(item, elem))
                        };
                        let temp = temps.next();
                        if through {
                            let at = temps.next();
                            { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr {}, i32 0, i32 1\n", at, item.llvm(pointee), value), ir); };
                            { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", temp, payload_ty, at), ir); };
                        } else {
                            { crate::text::w(format_args!("  %{} = extractvalue {} {}, 1\n", temp, item.llvm(pointee), value), ir); };
                        }
                        if !irwrite::is_void(item, dest_ty) {
                            { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", payload_ty, temp, dest.0), ir); };
                        }
                    }
                    Rvalue::OptionUnwrapOr { option, default } => {
                        let (value, ty) = value_of(item, option, &mut temps, &mut ir)?;
                        let (fallback, _) = value_of(item, default, &mut temps, &mut ir)?;
                        // The payload's type is the element, not the option: the
                        // slot is `{ i1, T }`'s second field, or the whole value
                        // where the option is its payload.
                        let payload_ty = item.value_llvm(dest_ty);
                        // A payload of no bytes has nothing to select between and
                        // nothing to store: `select i1 …, {} %t, {} 0` is a constant
                        // of the wrong type, the same shape the array literal's store
                        // had one layer down. The answer is the value that occupies
                        // no bytes, which is no instruction at all.
                        if irwrite::is_void(item, dest_ty) {
                            continue;
                        }
                        let (tag, payload) = match busty_store::option_niche(ty, item.layouts) {
                            Some(niche) => {
                                let tag =
                                    option_niche_tag(item, &mut ir, &mut temps, &value, ty, false, niche);
                                (tag, value.clone())
                            }
                            None => {
                                let Ty::Option { .. } = ty else {
                                    return Err(format!("`unwrap_or` on a `{}`", ty.name()));
                                };
                                let tag = temps.next();
                                { crate::text::w(format_args!("  %{} = extractvalue {} {}, 0\n", tag, item.llvm(ty), value), ir); };
                                let payload = temps.next();
                                { crate::text::w(format_args!("  %{} = extractvalue {} {}, 1\n", payload, item.llvm(ty), value), ir); };
                                (tag, irwrite::ssa(&payload))
                            }
                        };
                        let picked = temps.next();
                        { crate::text::w(format_args!("  %{} = select i1 %{}, {} {}, {} {}\n", picked, tag, payload_ty, payload, payload_ty, fallback), ir); };
                        { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", payload_ty, picked, dest.0), ir); };
                    }
                    Rvalue::Binary(op, left, right) => {
                        let text = binary_op(&mut ir, &mut temps, item, *op, *left, *right, site)?;
                        irwrite::spill(&mut ir, item, dest_ty, &text, dest.0);
                    }
                    Rvalue::Unary(op, operand) => {
                        let (value, ty) = value_of(item, operand, &mut temps, &mut ir)?;
                        let temp = temps.next();
                        match (op, ty) {
                            (UnOp::Neg, Ty::Float(_)) => {
                                { crate::text::w(format_args!("  %{} = fneg {} {}\n", temp, item.llvm(ty), value), ir); }
                            }
                            (UnOp::Neg, _) => { crate::text::w(format_args!("  %{} = sub {} 0, {}\n", temp, item.llvm(ty), value), ir); },
                            (UnOp::Not, Ty::Bool) => {
                                { crate::text::w(format_args!("  %{} = xor i1 {}, true\n", temp, value), ir); }
                            }
                            // A dereference is a projection the checker wrote into
                            // a place, never an operator this loop emits.
                            (UnOp::Deref, _) => {
                                return Err("a dereference reached codegen as an operator rather than a place".to_owned())
                            }
                            (UnOp::Not, _) => { crate::text::w(format_args!("  %{} = xor {} {}, -1\n", temp, item.llvm(ty), value), ir); },
                        }
                        irwrite::spill_temp(&mut ir, item, dest_ty, &temp, dest.0);
                    }
                    Rvalue::Call { callee, args } => {
                        let mut rendered = Vec::with_capacity(args.len());
                        match callee {
                            // rustc's three parts, in its order: the frame naming
                            // the place, the message the body's string table holds
                            // — written byte for byte, so a `%` in it is not read
                            // as a specifier — and the backtrace note. The block's
                            // own terminator is the `unreachable` the MIR put after
                            // this statement.
                            Callee::Panic(index) => {
                                let message = temps.next();
                                let errors = temps.next();
                                let written = temps.next();
                                { crate::text::w(format_args!("  call void @busty_panic_frame(ptr {})\n", site), ir); };
                                { crate::text::w(format_args!("  %{} = getelementptr inbounds i8, ptr {}, i64 0\n", message, literal_label(item, *index)?), ir); };
                                { crate::text::w(format_args!("  %{} = load ptr, ptr @stderr\n", errors), ir); };
                                { crate::text::w(format_args!("  %{} = call i32 @fputs(ptr noundef %{}, ptr noundef %{})\n", written, message, errors), ir); };
                                ir.push_str("  call void @busty_panic_note()\n");
                                ir.push_str("  call void @busty_unwind()\n");
                            }
                            // A message this build formats into a sink is written
                            // when the sink flushes, so the frame is its own
                            // statement before that and the note its own after it.
                            Callee::PanicFrame => {
                                { crate::text::w(format_args!("  call void @busty_panic_frame(ptr {})\n", site), ir); };
                            }
                            Callee::PanicNote => ir.push_str("  call void @busty_panic_note()\n"),
                            Callee::Println(_) => {
                                let mut pointer = None;
                                for arg in args {
                                    let (value, ty) = value_of(item, arg, &mut temps, &mut ir)?;
                                    rendered.push(match ty {
                                        Ty::Bool => {
                                            let temp = temps.next();
                                            { crate::text::w(format_args!("  %{} = select i1 {}, ptr @.bool.true, ptr @.bool.false\n", temp, value), ir); };
                                            format!("ptr %{temp}")
                                        }
                                        // A `&str` is a pointer and a length, and
                                        // `%.*s` reads both: a string cut out of a
                                        // buffer has no terminator to stop at.
                                        Ty::Str => os::str_print_args(item, arg, &mut temps, &mut ir)?,
                                        other => promote(item, &mut ir, &mut temps, value, other),
                                    });
                                }
                                if let Callee::Println(index) = callee {
                                    pointer = Some(literal_label(item, *index)?);
                                }
                                let pointer = pointer.unwrap_or_default();
                                let mut all = vec![format!("ptr noundef {pointer}")];
                                all.extend(rendered);
                                let temp = temps.next();
                                { crate::text::w(format_args!("  %{} = call i32 @printf({})\n", temp, all.join(", ")), ir); };
                            }
                            // A call through a value: a function pointer is called
                            // as it is, and a closure's pair is split into the shim
                            // it reaches and the environment it is handed.
                            // The kernel surface, lowered to libc. The `core::fmt`
                            // leaves are the arm below this one: they become helpers
                            // beside the module, not calls.
                            Callee::Intrinsic(
                                intrinsic @ (Intrinsic::FsMetadata
                                | Intrinsic::FsCreateDir
                                | Intrinsic::FsRemoveDir
                                | Intrinsic::StrError
                                | Intrinsic::Errno
                                | Intrinsic::FsCreateDirAll
                                | Intrinsic::FsRemoveFile
                                | Intrinsic::FsWrite
                                | Intrinsic::FsReadDir
                                | Intrinsic::ReadDirClose
                                | Intrinsic::FileOpen
                                | Intrinsic::FileCreate
                                | Intrinsic::FileRead
                                | Intrinsic::FileWrite
                                | Intrinsic::FileSeek
                                | Intrinsic::FileClose
                                | Intrinsic::MetadataLen
                                | Intrinsic::MetadataIsFile
                                | Intrinsic::MetadataIsDir
                                | Intrinsic::DirEntryFileName
                                | Intrinsic::ReadDirNext
                                | Intrinsic::StrFromUtf8
                                | Intrinsic::OsErrorKind
                                | Intrinsic::ErrorKindOf
                                | Intrinsic::Utf8ValidUpTo
                                | Intrinsic::CharEncodeUtf8
                                | Intrinsic::EnvVar
                                | Intrinsic::EnvVarOs
                                | Intrinsic::ArgsOs
                                | Intrinsic::SplitNext
                                | Intrinsic::SplitPredNext
                                | Intrinsic::LinesNext
                                | Intrinsic::StrEq
                                | Intrinsic::StrCmp
                                | Intrinsic::StrParseInt
                                | Intrinsic::CommandNew
                                | Intrinsic::CommandArg
                                | Intrinsic::CommandArgs
                                | Intrinsic::CommandEnv
                                | Intrinsic::CommandOutput
                                | Intrinsic::ExitStatusCode
                                | Intrinsic::ExitStatusSuccess
                                | Intrinsic::PathExists
                                | Intrinsic::PathIsDir
                                | Intrinsic::PathIsFile
                                | Intrinsic::CommandStdin
                                | Intrinsic::CommandStdout
                                | Intrinsic::CommandStderr
                                | Intrinsic::CommandStatus
                                | Intrinsic::CommandEnvRemove
                                | Intrinsic::CommandDrop
                                | Intrinsic::ProcessExit
                                | Intrinsic::RawAlloc
                                | Intrinsic::RawDealloc
                                | Intrinsic::CurrentDir
                                | Intrinsic::ThreadStart
                                | Intrinsic::ThreadJoin
                                | Intrinsic::ThreadSleep
                                | Intrinsic::AvailableParallelism
                                | Intrinsic::CpuFeature
                                | Intrinsic::EscapeKind
                                | Intrinsic::RawAllocError
                                | Intrinsic::SliceFromRawParts),
                            ) => {
                                os::emit(item, *intrinsic, args, *dest, dest_ty, &mut temps, &mut ir)?;
                            }
                            // The `HashMap` table's calls: the runtime is C, and
                            // what the backend decides is each slot's width from
                            // the instantiation's key and value types.
                            Callee::Intrinsic(intrinsic) if hashmap::is_map(*intrinsic) => {
                                hashmap::emit(item, *intrinsic, args, *dest, dest_ty, &mut temps, &mut ir)?;
                            }
                            Callee::Intrinsic(intrinsic) if btree::is_btree(*intrinsic) => {
                                btree::emit(item, *intrinsic, None, args, *dest, dest_ty, &mut temps, &mut ir, &mut glues)?;
                            }
                            // The `VecDeque` ring's calls: the runtime owns the
                            // slots, and what the backend decides is the
                            // element's width from the instantiation.
                            Callee::Intrinsic(intrinsic) if vecdeque::is_deque(*intrinsic) => {
                                vecdeque::emit(item, *intrinsic, args, *dest, dest_ty, &mut temps, &mut ir)?;
                            }
                            // A dispatch through a trait object. The receiver's own
                            // two words are the first argument: the value's address
                            // is what the method takes for `&self`, and its table is
                            // where the slot is read from.
                            Callee::Vtable { slot, sig } => {
                                let Some(first) = args.first() else {
                                    return Err("a dispatch with no receiver".to_owned());
                                };
                                let sig = item
                                    .fn_ptrs
                                    .get(*sig as usize)
                                    .cloned()
                                    .ok_or_else(|| format!("a dispatch at signature {sig}, which is not declared"))?;
                                let (pair, _) = value_of(item, first, &mut temps, &mut ir)?;
                                let data = temps.next();
                                crate::text::w(format_args!("  %{data} = extractvalue {{ ptr, ptr }} {pair}, 0\n"), ir);
                                let table = temps.next();
                                crate::text::w(format_args!("  %{table} = extractvalue {{ ptr, ptr }} {pair}, 1\n"), ir);
                                // Slot 0 is the dropper, so the checker's
                                // zero-based method number is one past it — the
                                // offset that turns a method list into a table.
                                let entry = temps.next();
                                { crate::text::w(format_args!("  %{} = getelementptr ptr, ptr %{}, i64 {}\n", entry, table, u64::from(*slot) + VTABLE_METHOD_OFFSET), ir); };
                                let method = temps.next();
                                irwrite::load_ty(ir, &method, "ptr", &irwrite::ssa(&entry));
                                let mut all = vec![format!("ptr noundef %{data}")];
                                for (position, arg) in args.iter().skip(1).enumerate() {
                                    let (value, _) = value_of(item, arg, &mut temps, &mut ir)?;
                                    let param_ty = sig.params.get(position).copied().unwrap_or(Ty::Unit);
                                    all.push(format!("{} {value}", item.llvm(param_ty)));
                                }
                                let ret = item.llvm(sig.ret);
                                if ret == "void" {
                                    { crate::text::w(format_args!("  call void %{}({})\n", method, all.join(", ")), ir); };
                                } else {
                                    let temp = temps.next();
                                    { crate::text::w(format_args!("  %{} = call {} %{}({})\n", temp, ret, method, all.join(", ")), ir); };
                                    irwrite::spill_temp(&mut ir, item, dest_ty, &temp, dest.0);
                                }
                            }
                            Callee::Ptr(operand) => {
                                let (pointer, _) = value_of(item, operand, &mut temps, &mut ir)?;
                                let sig = match operand_ty(item, operand) {
                                    Some(Ty::FnPtr(id)) => item.fn_ptrs.get(id as usize).cloned(),
                                    _ => None,
                                }
                                .ok_or_else(|| "a call through a function pointer with no signature".to_owned())?;
                                for (position, arg) in args.iter().enumerate() {
                                    let param_ty = sig.params.get(position).copied().unwrap_or(Ty::Unit);
                                    // A parameter that moves no byte is not
                                    // passed: `void 0` is not a value.
                                    if !moves_bytes(item, param_ty) {
                                        continue;
                                    }
                                    let (value, _) = value_of(item, arg, &mut temps, &mut ir)?;
                                    rendered.push(format!("{} {value}", item.llvm(param_ty)));
                                }
                                let ret = item.llvm(sig.ret);
                                let temp = temps.next();
                                if ret == "void" {
                                    { crate::text::w(format_args!("  call void {}({})\n", pointer, rendered.join(", ")), ir); };
                                } else {
                                    { crate::text::w(format_args!("  %{} = call {} {}({})\n", temp, ret, pointer, rendered.join(", ")), ir); };
                                    irwrite::spill_temp(&mut ir, item, dest_ty, &temp, dest.0);
                                }
                            }
                            Callee::Closure(operand) => {
                                let Some(Ty::Closure(id)) = operand_ty(item, operand) else {
                                    return Err("a call through a closure that is not one".to_owned());
                                };
                                let Some(row) = item.closures.get(id as usize) else {
                                    return Err(format!("a call through closure {id}, which is not declared"));
                                };
                                let sig = row.sig.clone();
                                let (value, _) = value_of(item, operand, &mut temps, &mut ir)?;
                                let code = temps.next();
                                crate::text::w(format_args!("  %{code} = extractvalue {{ ptr, ptr }} {value}, 0\n"), ir);
                                let env = temps.next();
                                crate::text::w(format_args!("  %{env} = extractvalue {{ ptr, ptr }} {value}, 1\n"), ir);
                                // The shim's first parameter is the environment, and
                                // a shim has none when the closure captured nothing.
                                let mut all = Vec::new();
                                if !item.closures[id as usize].captures.is_empty() {
                                    all.push(format!("ptr noundef %{env}"));
                                }
                                for (position, arg) in args.iter().enumerate() {
                                    let (value, _) = value_of(item, arg, &mut temps, &mut ir)?;
                                    let param_ty = sig.params.get(position).copied().unwrap_or(Ty::Unit);
                                    all.push(format!("{} {value}", item.llvm(param_ty)));
                                }
                                let ret = item.llvm(sig.ret);
                                let temp = temps.next();
                                if ret == "void" {
                                    { crate::text::w(format_args!("  call void %{}({})\n", code, all.join(", ")), ir); };
                                } else {
                                    { crate::text::w(format_args!("  %{} = call {} %{}({})\n", temp, ret, code, all.join(", ")), ir); };
                                    irwrite::spill_temp(&mut ir, item, dest_ty, &temp, dest.0);
                                }
                            }
                            // A method a declared bound promised, which no
                            // instantiation has answered. A template body is lowered
                            // for its borrow check and never emitted — every object
                            // comes from a body re-checked at an argument — so a row
                            // that reaches here is this compiler's own bug and is
                            // named rather than written as a call to a symbol nobody
                            // defines.
                            Callee::Bound { trait_def, slot, .. } => {
                                return Err(format!(
                                    "a call to a trait's declared method (trait {trait_def}, slot {slot}) reached the backend unresolved: a template body was emitted"
                                ));
                            }
                            Callee::Func(def) => {
                                // A `std` primitive: the call is the instruction, so
                                // nothing is declared and nothing is called.
                                if let Some(name) = item.intrinsic(*def) {
                                    intrinsic_call(item, name, *def, args, *dest, &mut temps, &mut ir, &mut glues, &mut const_globals)?;
                                    continue;
                                }
                                let Some(sig) = item.sig(*def) else {
                                    return Err(format!("a call to def {def} has no registered signature"));
                                };
                                for (position, arg) in args.iter().enumerate() {
                                    let param_ty = sig.params.get(position).copied().unwrap_or(Ty::Unit);
                                    // A parameter that moves no byte is not
                                    // passed: `void 0` is not a value.
                                    if !moves_bytes(item, param_ty) {
                                        continue;
                                    }
                                    let (value, _) = value_of(item, arg, &mut temps, &mut ir)?;
                                    rendered.push(typed_operand(item, param_ty, &value));
                                }
                                let callee_symbol = symbol_of_with(&self.prefix, item.externs, *def);
                                let ret = item.llvm(sig.ret);
                                // A call that returns `void` has no result, and LLVM
                                // refuses a name on it: `%t0 = call void @f()` is the
                                // shape that made every call to a `()`-returning
                                // function fail to assemble.
                                if ret == "void" {
                                    ir.push_str("  call void @");
                                    ir.push_str(&callee_symbol);
                                    ir.push('(');
                                    irwrite::joined(&mut ir, &rendered);
                                    ir.push_str(")\n");
                                } else {
                                    let temp = temps.next();
                                    ir.push_str("  %");
                                    ir.push_str(&temp);
                                    ir.push_str(" = call ");
                                    ir.push_str(&ret);
                                    ir.push_str(" @");
                                    ir.push_str(&callee_symbol);
                                    ir.push('(');
                                    irwrite::joined(&mut ir, &rendered);
                                    ir.push_str(")\n");
                                    irwrite::spill_temp(&mut ir, item, dest_ty, &temp, dest.0);
                                }
                            }
                            Callee::Intrinsic(id) => {
                                match id {
                                    Intrinsic::Open => {
                                        let (value, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        let temp = temps.next();
                                        { crate::text::w(format_args!("  %{} = call i64 @busty_fmt_open(i64 {})\n", temp, value), ir); };
                                        if !irwrite::is_void(item, dest_ty) {
                                            { crate::text::w(format_args!("  store i64 %{}, ptr %l{}\n", temp, dest.0), ir); };
                                        }
                                    }
                                    Intrinsic::TakeString => {
                                        let (value, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        let temp = temps.next();
                                        ir.push_str(&format!(
                                            "  %{temp} = call {{ ptr, i64, i64 }} @busty_fmt_take_string(ptr {value})\n"
                                        ));
                                        if !irwrite::is_void(item, dest_ty) {
                                            crate::text::w(format_args!("  store {{ ptr, i64, i64 }} %{temp}, ptr %l{}\n", dest.0), ir);
                                        }
                                    }
                                    Intrinsic::Take => {
                                        let (value, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        let temp = temps.next();
                                        { crate::text::w(format_args!("  %{} = call i64 @busty_fmt_take(ptr {})\n", temp, value), ir); };
                                        if !irwrite::is_void(item, dest_ty) {
                                            { crate::text::w(format_args!("  store i64 %{}, ptr %l{}\n", temp, dest.0), ir); };
                                        }
                                    }
                                    Intrinsic::Flush => {
                                        let (value, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        { crate::text::w(format_args!("  call void @busty_fmt_flush(ptr {})\n", value), ir); };
                                    }
                                    Intrinsic::Fail => {
                                        let (value, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        { crate::text::w(format_args!("  call void @busty_fmt_fail(ptr {})\n", value), ir); };
                                    }
                                    Intrinsic::Failed => {
                                        let (value, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        let temp = temps.next();
                                        { crate::text::w(format_args!("  %{} = call i1 @busty_fmt_failed(ptr {})\n", temp, value), ir); };
                                        if !irwrite::is_void(item, dest_ty) {
                                            { crate::text::w(format_args!("  store i1 %{}, ptr %l{}\n", temp, dest.0), ir); };
                                        }
                                    }
                                    Intrinsic::Alternate => {
                                        let (value, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        let temp = temps.next();
                                        { crate::text::w(format_args!("  %{} = call i1 @busty_fmt_alternate(ptr {})\n", temp, value), ir); };
                                        if !irwrite::is_void(item, dest_ty) {
                                            { crate::text::w(format_args!("  store i1 %{}, ptr %l{}\n", temp, dest.0), ir); };
                                        }
                                    }
                                    Intrinsic::SetAlternate => {
                                        let (f, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        let (on, _) = value_of(item, &args[1], &mut temps, &mut ir)?;
                                        { crate::text::w(format_args!("  call void @busty_fmt_set_alternate(ptr {}, i1 {})\n", f, on), ir); };
                                    }
                                    Intrinsic::PrettyIndent => {
                                        let (f, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        let (delta, _) = value_of(item, &args[1], &mut temps, &mut ir)?;
                                        { crate::text::w(format_args!("  call void @busty_fmt_pretty_indent(ptr {}, i64 {})\n", f, delta), ir); };
                                    }
                                    Intrinsic::PrettyBreak => {
                                        let (f, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        { crate::text::w(format_args!("  call void @busty_fmt_pretty_break(ptr {})\n", f), ir); };
                                    }
                                    Intrinsic::Close => {
                                        let (value, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        { crate::text::w(format_args!("  call void @busty_fmt_close(ptr {})\n", value), ir); };
                                    }
                                    Intrinsic::Append | Intrinsic::WriteStr => {
                                        let (f, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        let (s, sty) = value_of(item, &args[1], &mut temps, &mut ir)?;
                                        { crate::text::w(format_args!("  call void @busty_fmt_append(ptr {}, {} {})\n", f, item.llvm(sty), s), ir); };
                                    }
                                    Intrinsic::WriteInt | Intrinsic::WriteUint => {
                                        let (f, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        let (value, ty) = value_of(item, &args[1], &mut temps, &mut ir)?;
                                        // A 128-bit value is written by this module's
                                        // own decimal routine: `printf`'s varargs have
                                        // no 128-bit integer type to pass it as.
                                        if matches!(ty, Ty::Int(int) if int.bits() == 128) {
                                            let symbol = if matches!(id, Intrinsic::WriteInt) {
                                                "busty_fmt_write_int128"
                                            } else {
                                                "busty_fmt_write_uint128"
                                            };
                                            { crate::text::w(format_args!("  call void @{}(ptr {}, i128 {})\n", symbol, f, value), ir); };
                                            continue;
                                        }
                                        let widened = widen64(&mut ir, &mut temps, value, ty);
                                        let symbol = if matches!(id, Intrinsic::WriteInt) {
                                            "busty_fmt_write_int"
                                        } else {
                                            "busty_fmt_write_uint"
                                        };
                                        { crate::text::w(format_args!("  call void @{}(ptr {}, i64 {})\n", symbol, f, widened), ir); };
                                    }
                                    Intrinsic::WriteBool => {
                                        let (f, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        let (value, _) = value_of(item, &args[1], &mut temps, &mut ir)?;
                                        { crate::text::w(format_args!("  call void @busty_fmt_write_bool(ptr {}, i1 {})\n", f, value), ir); };
                                    }
                                    Intrinsic::WritePtr => {
                                        let (f, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        let (value, _) = value_of(item, &args[1], &mut temps, &mut ir)?;
                                        { crate::text::w(format_args!("  call void @busty_fmt_write_ptr(ptr {}, ptr {})\n", f, value), ir); };
                                    }
                                    Intrinsic::WriteStrDebug => {
                                        let (f, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        let (s, sty) = value_of(item, &args[1], &mut temps, &mut ir)?;
                                        { crate::text::w(format_args!("  call void @busty_fmt_write_str_debug(ptr {}, {} {})\n", f, item.llvm(sty), s), ir); };
                                    }
                                    Intrinsic::WriteString => {
                                        let (f, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        let (s, sty) = value_of(item, &args[1], &mut temps, &mut ir)?;
                                        let adt = item.llvm(sty);
                                        let handle = temps.next();
                                        { crate::text::w(format_args!("  %{} = extractvalue {} {}, 0\n", handle, adt, s), ir); };
                                        { crate::text::w(format_args!("  call void @busty_fmt_write_string(ptr {}, i64 %{})\n", f, handle), ir); };
                                    }
                                    Intrinsic::WriteStringDebug => {
                                        let (f, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        let (s, sty) = value_of(item, &args[1], &mut temps, &mut ir)?;
                                        let adt = item.llvm(sty);
                                        let handle = temps.next();
                                        { crate::text::w(format_args!("  %{} = extractvalue {} {}, 0\n", handle, adt, s), ir); };
                                        { crate::text::w(format_args!("  call void @busty_fmt_write_string_debug(ptr {}, i64 %{})\n", f, handle), ir); };
                                    }
                                    Intrinsic::WriteFloat | Intrinsic::WriteFloatDebug => {
                                        let (f, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        let (value, ty) = value_of(item, &args[1], &mut temps, &mut ir)?;
                                        let is_f32 = matches!(ty, Ty::Float(busty_store::FloatTy::F32));
                                        let symbol = match (is_f32, matches!(id, Intrinsic::WriteFloatDebug)) {
                                            (false, false) => "busty_fmt_write_float",
                                            (false, true) => "busty_fmt_write_float_debug",
                                            (true, false) => "busty_fmt_write_float32",
                                            (true, true) => "busty_fmt_write_float32_debug",
                                        };
                                        let llvm_ty = item.llvm(ty);
                                        { crate::text::w(format_args!("  call void @{}(ptr {}, {} {})\n", symbol, f, llvm_ty, value), ir); };
                                    }
                                    Intrinsic::WriteIntSpec | Intrinsic::WriteUintSpec => {
                                        let (f, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        let (value, ty) = value_of(item, &args[1], &mut temps, &mut ir)?;
                                        let bits = match ty {
                                            Ty::Int(int) if int.bits() < 64 => int.bits() as i32,
                                            _ => 0,
                                        };
                                        let spec = spec_record(&args[2..], bits, &mut temps, &mut ir)?;
                                        let widened = widen64(&mut ir, &mut temps, value, ty);
                                        let symbol = if matches!(id, Intrinsic::WriteIntSpec) {
                                            "busty_fmt_write_i64_spec"
                                        } else {
                                            "busty_fmt_write_u64_spec"
                                        };
                                        { crate::text::w(format_args!("  call void @{}(ptr {}, i64 {}, ptr {})\n", symbol, f, widened, spec), ir); };
                                    }
                                    Intrinsic::WriteFloatSpec => {
                                        let (f, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        let (value, ty) = value_of(item, &args[1], &mut temps, &mut ir)?;
                                        let spec = spec_record(&args[2..], 0, &mut temps, &mut ir)?;
                                        // The format string does not name a float's width, so
                                        // the value's own type picks the leaf — the same rule
                                        // the unspec'd write follows.
                                        let symbol = if matches!(ty, Ty::Float(busty_store::FloatTy::F32)) {
                                            "busty_fmt_write_f32_spec"
                                        } else {
                                            "busty_fmt_write_f64_spec"
                                        };
                                        let llvm_ty = item.llvm(ty);
                                        { crate::text::w(format_args!("  call void @{}(ptr {}, {} {}, ptr {})\n", symbol, f, llvm_ty, value, spec), ir); };
                                    }
                                    Intrinsic::WriteStrSpec => {
                                        let (f, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        let (s, sty) = value_of(item, &args[1], &mut temps, &mut ir)?;
                                        let spec = spec_record(&args[2..], 0, &mut temps, &mut ir)?;
                                        { crate::text::w(format_args!("  call void @busty_fmt_write_str_spec(ptr {}, {} {}, ptr {})\n", f, item.llvm(sty), s, spec), ir); };
                                    }
                                    Intrinsic::WriteCharSpec => {
                                        let (f, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        let (value, _) = value_of(item, &args[1], &mut temps, &mut ir)?;
                                        let spec = spec_record(&args[2..], 0, &mut temps, &mut ir)?;
                                        { crate::text::w(format_args!("  call void @busty_fmt_write_char_spec(ptr {}, i32 {}, ptr {})\n", f, value, spec), ir); };
                                    }
                                    Intrinsic::WriteCharDebug => {
                                        let (f, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        let (value, _) = value_of(item, &args[1], &mut temps, &mut ir)?;
                                        { crate::text::w(format_args!("  call void @busty_fmt_write_char_debug(ptr {}, i32 {})\n", f, value), ir); };
                                    }
                                    Intrinsic::WriteBoolSpec => {
                                        let (f, _) = value_of(item, &args[0], &mut temps, &mut ir)?;
                                        let (value, _) = value_of(item, &args[1], &mut temps, &mut ir)?;
                                        let spec = spec_record(&args[2..], 0, &mut temps, &mut ir)?;
                                        { crate::text::w(format_args!("  call void @busty_fmt_write_bool_spec(ptr {}, i1 {}, ptr {})\n", f, value, spec), ir); };
                                    }
                                    Intrinsic::Exit => {
                                        ir.push_str("  call void @busty_fmt_exit()\n");
                                    }
                                    other => {
                                        return Err(format!("{other:?}, which has no `core::fmt` lowering"));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if let Some((record, _, _)) = catch_open.take() {
                // The guarded call returned normally: disarm the checkpoint,
                // pop its record off the chain this frame's own record restored
                // on a return would have left, and free it.
                let armed_slot = temps.next();
                { crate::text::w(format_args!("  %{} = getelementptr inbounds i8, ptr %{}, i64 16\n", armed_slot, record), ir); };
                { crate::text::w(format_args!("  store i32 0, ptr %{}\n", armed_slot), ir); };
                let prev_slot = temps.next();
                irwrite::load_ty(ir, &prev_slot, "ptr", &irwrite::ssa(&record));
                { crate::text::w(format_args!("  store ptr %{}, ptr @busty_unwind_top\n", prev_slot), ir); };
                { crate::text::w(format_args!("  call void @free(ptr %{})\n", record), ir); };
            }
            match block.terminator {
                Some(Terminator::Return(value)) => {
                    // The frame is leaving, so a later panic must not walk a record
                    // whose locals are about to be gone.
                    if !unwind.is_empty() {
                        ir.push_str("  store ptr %uwprev, ptr @busty_unwind_top\n");
                    }
                    match (is_main, value) {
                        (true, _) => {
                            // `main` hands the C runtime an `int`; this language's
                            // `main` returns `()` and rustc's exits 0.
                            ir.push_str("  ret i32 0\n");
                        }
                        // `return;` in a function that returns a value is a path that
                        // does not come back — `fn f() -> i64 { return 7; … }` reaches
                        // its end only through code that cannot run — and `ret void` in
                        // a value-returning function is a module `llc` rejects.
                        (false, None) if ret_ty == "void" => ir.push_str("  ret void\n"),
                        (false, None) => ir.push_str("  unreachable\n"),
                        (false, Some(operand)) => {
                            let (value, ty) = value_of(item, &operand, &mut temps, &mut ir)?;
                            // A zero-sized value returned from a function that
                            // returns one: there is nothing to hand back, and
                            // `ret void` is what the ABI carries. A returned
                            // value the function does *not* have is a path that
                            // never returns — `fn f() -> i32 { loop {} }` — and
                            // `ret void 0` is not an instruction.
                            match irwrite::is_void(item, ty) {
                                true if ret_ty == "void" => ir.push_str("  ret void\n"),
                                true => ir.push_str("  unreachable\n"),
                                false => {
                                    ir.push_str("  ret ");
                                    irwrite::ty(&mut ir, item, ty);
                                    ir.push(' ');
                                    ir.push_str(&value);
                                    ir.push('\n');
                                }
                            }
                        }
                    }
                },
                Some(Terminator::Goto(target)) => {
                    ir.push_str("  br label %b");
                    irwrite::dec(&mut ir, target as u64);
                    ir.push('\n');
                }
                Some(Terminator::Switch { cond, then_bb, else_bb }) => {
                    let (value, _) = value_of(item, &cond, &mut temps, &mut ir)?;
                    ir.push_str("  br i1 ");
                    ir.push_str(&value);
                    ir.push_str(", label %b");
                    irwrite::dec(&mut ir, then_bb as u64);
                    ir.push_str(", label %b");
                    irwrite::dec(&mut ir, else_bb as u64);
                    ir.push('\n');
                }
                Some(Terminator::Unreachable) | None => ir.push_str("  unreachable\n"),
            }
        }
        // A statement's own slots join the locals in the entry block, so a loop
        // body that runs a thousand times still has one of each.
        let scratch = temps.take_scratch();
        if !scratch.is_empty() {
            ir.insert_str(after_locals, &scratch);
        }
        ir.push_str("}\n");
        for (index, bytes) in const_globals.iter().enumerate() {
            { crate::text::w(format_args!("@.constarr.{} = private unnamed_addr constant [{} x i8] c\"{}\"\n", index, bytes.len(), escape_c_bytes(bytes)), ir); };
        }
        // The aggregate glues last, and the records their cleanups read before
        // them: a shape a release reaches adds itself to the worklist while the
        // module is being written, and a call to a function defined later in the
        // module is a forward reference the assembler resolves.
        while glues.emitted < glues.shapes.len() {
            let at = glues.emitted;
            glues.emitted += 1;
            let shape = glues.shapes[at];
            let mut text = String::new();
            emit_shape_glue(item, shape, at, &mut glues, &mut text)?;
            glues.text.push_str(&text);
        }
        for entries in glues.record_types.iter() {
            { crate::text::w(format_args!("%uw.grec{} = type {{ ptr, ptr, [{} x ptr], [{} x ptr], [{} x ptr] }}\n", entries, entries, entries, entries), ir); };
        }
        ir.push_str(&glues.text);
        // A module that names a symbol it never declares is one this build's own
        // reader lowers and an LLVM parser refuses — `use of undefined value
        // '@getcwd'` — so the two backends disagree about a program that compiles
        // here. Saying so in the module's own terms turns a lane round trip into a
        // build error, and it costs one scan of the text just written.
        let missing = undeclared_symbols(&ir);
        if !missing.is_empty() {
            // The line that names it, so the refusal says where to look as well as
            // what is missing.
            let where_named = ir
                .lines()
                .find(|line| missing.iter().any(|symbol| line.contains(symbol.as_str())))
                .map(|line| line.trim().to_owned())
                .unwrap_or_default();
            return Err(format!(
                "{CODEGEN_REFUSAL}the module for `{}` names {} it never declares: {} (at `{}`)",
                item.symbol,
                match missing.len() {
                    1 => "a symbol".to_owned(),
                    count => format!("{count} symbols"),
                },
                missing.iter().take(3).cloned().collect::<Vec<String>>().join(", "),
                where_named
            ));
        }
        Ok(())
    }
}

/// A value this body computes out of literals alone, resolved through the
/// temporaries it built the value with.
enum ConstVal {
    Int(i128),
    Bool(bool),
    Float(f64),
    Tuple(Vec<ConstVal>),
    Array(Vec<ConstVal>),
}

/// Each local of `mir` assigned exactly once, beside the `Rvalue` that
/// assigns it; a local assigned more than once maps to `None`, so a reader
/// never resolves through a temporary whose value depends on where it reads.
fn const_assigns(mir: &MirBody) -> Vec<Option<&Rvalue>> {
    // `Local` is a plain index with no `Hash`, and a body's locals are dense:
    // one slot per local, `None` until its single assignment is seen and again
    // if a second one appears.
    let mut assigns: Vec<Option<&Rvalue>> = vec![None; mir.locals.len()];
    let mut seen: Vec<bool> = vec![false; mir.locals.len()];
    for block in &mir.blocks {
        for statement in &block.statements {
            if let Statement::Assign(dest, rvalue) = statement {
                let at = dest.0 as usize;
                if at < assigns.len() {
                    if seen[at] {
                        assigns[at] = None;
                    } else {
                        seen[at] = true;
                        assigns[at] = Some(rvalue);
                    }
                }
            }
        }
    }
    assigns
}

/// The locals whose building statements are dead once their constant array
/// is copied in as bytes: the temporaries a large literal's elements were
/// built in, used nowhere else. Emitting them costs a module text — and
/// every structure the native backend builds from it — sized by the table
/// the copy exists to shrink.
///
/// A local is dead only when every use the scan finds is either an element
/// of such an array or the definition of another dead local, its single
/// assignment builds a tuple or copies a value, and its type needs no drop
/// glue a skipped statement would have to answer for. The scan enumerates
/// every statement, rvalue and terminator shape and counts a local named
/// anywhere — operand, place, closure environment, a by-name destination —
/// as a use; a shape it does not enumerate refuses the whole body, because
/// an uncounted use would leave a reader loading a slot nothing wrote.
fn const_dead_locals(item: &CodegenItem<'_>, assigns: &[Option<&Rvalue>]) -> Vec<bool> {
    let locals = item.mir.locals.len();
    let mut dead = vec![false; locals];
    // Use sites per local, by statement index; a block's terminator is
    // indexed past the last statement.
    let mut uses: Vec<Vec<u32>> = vec![Vec::new(); locals];
    let mut def_site: Vec<Option<u32>> = vec![None; locals];
    let mut array_sites: Vec<u32> = Vec::new();
    let mut elements_of: Vec<Local> = Vec::new();
    let mut site = 0u32;
    fn note_operand(operand: &Operand, site: u32, uses: &mut Vec<Vec<u32>>) {
        if let Operand::Copy(local) = operand {
            if let Some(slot) = uses.get_mut(local.0 as usize) {
                slot.push(site);
            }
        }
    }
    fn note_place(place: &Place, site: u32, uses: &mut Vec<Vec<u32>>) {
        if let Some(slot) = uses.get_mut(place.local.0 as usize) {
            slot.push(site);
        }
    }
    for block in &item.mir.blocks {
        for statement in &block.statements {
            match statement {
                Statement::Assign(dest, rvalue) => {
                    let at = dest.0 as usize;
                    if at < locals {
                        // A second assignment is not a definition the scan
                        // can name: no site, so nothing through it is dead.
                        def_site[at] = if def_site[at].is_none() && assigns.get(at).copied().flatten().is_some() {
                            Some(site)
                        } else {
                            None
                        };
                    }
                    if let Rvalue::ArrayLiteral(elements) = rvalue {
                        let dest_ty = item.mir.locals.get(at).copied().unwrap_or(Ty::Unit);
                        if const_array_bytes(item, dest_ty, elements, assigns).is_some() {
                            array_sites.push(site);
                            for element in elements {
                                if let Operand::Copy(local) = element {
                                    elements_of.push(*local);
                                }
                            }
                        }
                    }
                    if !scan_rvalue_uses(rvalue, site, &mut uses) {
                        return dead;
                    }
                }
                Statement::Store { place, value } => {
                    note_place(place, site, &mut uses);
                    note_operand(value, site, &mut uses);
                }
                Statement::Drop(place)
                | Statement::Inert(place)
                | Statement::FreeBox(place)
                | Statement::ReleaseVec { base: place } => {
                    note_place(place, site, &mut uses);
                }
                Statement::Clear { base: place, from }
                | Statement::DropVec { base: place, from }
                | Statement::DropArray { base: place, from } => {
                    note_place(place, site, &mut uses);
                    note_operand(&Operand::Copy(*from), site, &mut uses);
                }
                Statement::Reserve { base, additional } => {
                    note_place(base, site, &mut uses);
                    note_operand(additional, site, &mut uses);
                }
                Statement::Swap { base, i, j } => {
                    note_place(base, site, &mut uses);
                    note_operand(i, site, &mut uses);
                    note_operand(j, site, &mut uses);
                }
                Statement::Insert { base, index, value, .. } => {
                    note_place(base, site, &mut uses);
                    note_operand(index, site, &mut uses);
                    note_operand(value, site, &mut uses);
                }
                Statement::Truncate { base, len, from, .. } => {
                    note_place(base, site, &mut uses);
                    note_operand(len, site, &mut uses);
                    note_operand(&Operand::Copy(*from), site, &mut uses);
                }
                Statement::Dedup { base, .. } => note_place(base, site, &mut uses),
                Statement::ElementMove { base, from, to, .. } => {
                    note_place(base, site, &mut uses);
                    note_operand(from, site, &mut uses);
                    note_operand(to, site, &mut uses);
                }
                Statement::VecDrain { base, dest, .. } => {
                    note_place(base, site, &mut uses);
                    if let Some(slot) = uses.get_mut(dest.local.0 as usize) {
                        slot.push(site);
                    }
                }
                Statement::ElementDrop { base, index, .. } => {
                    note_place(base, site, &mut uses);
                    note_operand(index, site, &mut uses);
                }
                Statement::SetVecLen { base, value } => {
                    note_place(base, site, &mut uses);
                    note_operand(value, site, &mut uses);
                }
                Statement::StoreIndex { base, index, value } => {
                    note_place(base, site, &mut uses);
                    note_operand(index, site, &mut uses);
                    note_operand(value, site, &mut uses);
                }
                Statement::VecExtend { base, other } => {
                    note_place(base, site, &mut uses);
                    note_place(other, site, &mut uses);
                }
                Statement::VecSort { base, .. } => note_place(base, site, &mut uses),
                Statement::Push { base, value } => {
                    note_place(base, site, &mut uses);
                    note_operand(value, site, &mut uses);
                }
                Statement::MoveVec { from, to } => {
                    note_place(from, site, &mut uses);
                    if let Some(slot) = uses.get_mut(to.0 as usize) {
                        slot.push(site);
                    }
                }
            }
            site += 1;
        }
        match &block.terminator {
            Some(Terminator::Return(Some(operand))) => note_operand(operand, site, &mut uses),
            Some(Terminator::Switch { cond, .. }) => note_operand(cond, site, &mut uses),
            _ => {}
        }
        site += 1;
    }
    if array_sites.is_empty() {
        return dead;
    }
    // The candidate set: the arrays' element locals, then every local a
    // candidate's own definition reads.
    let mut candidate = vec![false; locals];
    let mut work: Vec<Local> = Vec::new();
    for local in &elements_of {
        let at = local.0 as usize;
        if at < locals && !candidate[at] {
            candidate[at] = true;
            work.push(*local);
        }
    }
    while let Some(local) = work.pop() {
        {
            for field in fields_or_operand(assigns.get(local.0 as usize).copied().flatten()) {
                if let Operand::Copy(child) = field {
                    let at = child.0 as usize;
                    if at < locals && !candidate[at] {
                        candidate[at] = true;
                        work.push(*child);
                    }
                }
            }
        }
    }
    // Dead when every use is an array element or another dead definition.
    loop {
        let mut changed = false;
        for at in 0..locals {
            if dead[at] || !candidate[at] {
                continue;
            }
            let Some(rvalue) = assigns.get(at).copied().flatten() else { continue };
            let buildable = matches!(rvalue, Rvalue::Aggregate { variant: None, .. } | Rvalue::Use(_));
            if !buildable {
                continue;
            }
            let ty = item.mir.locals.get(at).copied().unwrap_or(Ty::Unit);
            if needs_glue(item, ty) {
                continue;
            }
            let only_dead_uses = uses[at].iter().all(|at_site| {
                array_sites.contains(at_site)
                    || def_site.iter().enumerate().any(|(other, site)| dead[other] && *site == Some(*at_site))
            });
            if only_dead_uses && !uses[at].is_empty() {
                dead[at] = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    dead
}

fn fields_or_operand(rvalue: Option<&Rvalue>) -> Vec<&Operand> {
    match rvalue {
        Some(Rvalue::Aggregate { fields, .. }) => fields.iter().collect(),
        Some(Rvalue::Use(operand)) => vec![operand],
        _ => Vec::new(),
    }
}

/// Count every local `rvalue` names at `site` — operands, places, closure
/// environments, by-name destinations — or refuse the scan (`false`) on a
/// shape it does not enumerate.
fn scan_rvalue_uses(rvalue: &Rvalue, site: u32, uses: &mut Vec<Vec<u32>>) -> bool {
    fn note(operand: &Operand, site: u32, uses: &mut Vec<Vec<u32>>) {
        if let Operand::Copy(local) = operand {
            if let Some(slot) = uses.get_mut(local.0 as usize) {
                slot.push(site);
            }
        }
    }
    fn note_place(place: &Place, site: u32, uses: &mut Vec<Vec<u32>>) {
        if let Some(slot) = uses.get_mut(place.local.0 as usize) {
            slot.push(site);
        }
    }
    fn note_local(local: Local, site: u32, uses: &mut Vec<Vec<u32>>) {
        if let Some(slot) = uses.get_mut(local.0 as usize) {
            slot.push(site);
        }
    }
    match rvalue {
        Rvalue::Use(o) | Rvalue::Unary(_, o) | Rvalue::Deref(o) | Rvalue::ClosureFnPtr(o) | Rvalue::Heap(o)
        | Rvalue::MakeDyn { value: o, .. } | Rvalue::Cast { value: o, .. } | Rvalue::SliceDataPtr(o)
        | Rvalue::StringFrom(o) | Rvalue::OptionSome(o) | Rvalue::FloatMethod { value: o, .. }
        | Rvalue::FloatFromBits { value: o, .. } | Rvalue::StrTrim { base: o, .. } | Rvalue::CowIntoOwned(o) | Rvalue::StrToString(o)
        | Rvalue::CowView(o) => note(o, site, uses),
        Rvalue::Binary(_, a, b) | Rvalue::UnwrapOr { value: a, default: b } | Rvalue::PtrOffset { value: a, count: b }
        | Rvalue::OptionUnwrapOr { option: a, default: b } => {
            note(a, site, uses);
            note(b, site, uses);
        }
        Rvalue::IntMethod { value, arg, arg2, .. } => {
            note(value, site, uses);
            if let Some(arg) = arg {
                note(arg, site, uses);
            }
            if let Some(arg) = arg2 {
                note(arg, site, uses);
            }
        }
        Rvalue::PtrCopy { src, dst, count, .. } => {
            note(src, site, uses);
            note(dst, site, uses);
            note(count, site, uses);
        }
        Rvalue::PtrWriteBytes { dst, value, count } => {
            note(dst, site, uses);
            note(value, site, uses);
            note(count, site, uses);
        }
        Rvalue::ElemEq { left, right, .. } => {
            note(left, site, uses);
            note(right, site, uses);
        }
        Rvalue::Call { callee, args } => {
            for arg in args {
                note(arg, site, uses);
            }
            match callee {
                Callee::Ptr(o) | Callee::Closure(o) => note(o, site, uses),
                _ => {}
            }
        }
        Rvalue::Aggregate { fields, .. } => {
            for field in fields {
                note(field, site, uses);
            }
        }
        Rvalue::Closure { env, .. } => {
            if let Some(local) = env {
                note_local(*local, site, uses);
            }
        }
        Rvalue::ElementGet { base, index, .. } | Rvalue::Index { base, index } | Rvalue::ElementRef { base, index } => {
            note_place(base, site, uses);
            note(index, site, uses);
        }
        Rvalue::ArrayLiteral(elements) => {
            for element in elements {
                note(element, site, uses);
            }
        }
        Rvalue::ArrayRepeat { value, .. } => note(value, site, uses),
        Rvalue::MakeSlice { place, .. } => note_place(place, site, uses),
        Rvalue::SliceRange { base, start, end, .. } => {
            note_place(base, site, uses);
            note(start, site, uses);
            note(end, site, uses);
        }
        Rvalue::ElementLen { base, index } => {
            note_place(base, site, uses);
            note(index, site, uses);
        }
        Rvalue::Read(place) | Rvalue::Borrow(place) | Rvalue::Discriminant(place) | Rvalue::Len(place)
        | Rvalue::MakeStr(place) | Rvalue::StringView(place) | Rvalue::Capacity(place) | Rvalue::Pop(place)
        | Rvalue::PopFront(place) | Rvalue::OptionAsRef(place) => note_place(place, site, uses),
        Rvalue::StrCharStep { base, at, next } => {
            note_place(base, site, uses);
            note(at, site, uses);
            note_local(*next, site, uses);
        }
        Rvalue::StrPush { base, value } | Rvalue::CharPush { base, value } => {
            note_place(base, site, uses);
            note(value, site, uses);
        }
        Rvalue::StrInsert { base, at, value } => {
            note_place(base, site, uses);
            note(at, site, uses);
            note(value, site, uses);
        }
        Rvalue::StrRemove { base, at } => {
            note_place(base, site, uses);
            note(at, site, uses);
        }
        Rvalue::VecWithCapacity { cap, .. } => note(cap, site, uses),
        Rvalue::OptionTag { value, .. } | Rvalue::OptionPayload(value) => note_place(value, site, uses),
        Rvalue::StrReplace { base, from, to } => {
            note(base, site, uses);
            note(from, site, uses);
            note(to, site, uses);
        }
        Rvalue::StrAsciiCase { base, .. } => note(base, site, uses),
        Rvalue::StrRepeat { base, count } => {
            note(base, site, uses);
            note(count, site, uses);
        }
        Rvalue::StrFind { base, pat, .. } => {
            note(base, site, uses);
            note(pat, site, uses);
        }
        Rvalue::StrTest { base, pat, .. } => {
            note(base, site, uses);
            note(pat, site, uses);
        }
        Rvalue::StrTestBy { base, pred, .. } => {
            note(base, site, uses);
            note(pred, site, uses);
        }
        Rvalue::BTreeInsert { map, key, value } => {
            note_place(map, site, uses);
            note(key, site, uses);
            note(value, site, uses);
        }
        Rvalue::BTreeGet { map, key, .. } | Rvalue::BTreeContains { map, key } | Rvalue::BTreeRemove { map, key }
        | Rvalue::BTreeEntryNew { map, key } => {
            note_place(map, site, uses);
            note(key, site, uses);
        }
        Rvalue::BTreeLen(place) => note_place(place, site, uses),
        Rvalue::BTreeOrInsert { entry, value } => {
            note(entry, site, uses);
            note(value, site, uses);
        }
        Rvalue::BTreeEntryPresent { entry } | Rvalue::BTreeEntryIntoMut { entry } | Rvalue::BTreeEntryValue { entry, .. } => {
            note(entry, site, uses);
        }
        Rvalue::BTreeEntryInsert { entry, value } => {
            note(entry, site, uses);
            note(value, site, uses);
        }
        Rvalue::BTreeEntryRemove { entry } | Rvalue::BTreeEntryRemoveEntry { entry } => {
            note(entry, site, uses);
        }
        Rvalue::BTreeNext { map, index } => {
            note(map, site, uses);
            note_local(*index, site, uses);
        }
        Rvalue::CatchUnwind { callee, value } => {
            note(callee, site, uses);
            note_local(*value, site, uses);
        }
        Rvalue::StrLit { .. } | Rvalue::StringNew | Rvalue::OptionNone { .. } | Rvalue::VecNew { .. }
        | Rvalue::BTreeNew { .. } => {}
        // A shape this scan does not enumerate: refuse, and the caller
        // elides nothing in this body.
        _ => return false,
    }
    true
}

/// The constant `operand` names, or `None` when anything it stands for is
/// computed at run time.
fn resolve_const(
    item: &CodegenItem<'_>,
    operand: &Operand,
    assigns: &[Option<&Rvalue>],
    depth: u32,
) -> Option<ConstVal> {
    if depth > 16 {
        return None;
    }
    match operand {
        Operand::Int(value, _) => Some(ConstVal::Int(*value)),
        Operand::Bool(value) => Some(ConstVal::Bool(*value)),
        Operand::Float(value, _) => Some(ConstVal::Float(*value)),
        Operand::Copy(local) => {
            let rvalue = assigns.get(local.0 as usize).copied().flatten()?;
            match rvalue {
                Rvalue::Use(inner) => resolve_const(item, &inner, assigns, depth + 1),
                Rvalue::Aggregate { variant: None, fields } => {
                    let ty = item.mir.locals.get(local.0 as usize).copied()?;
                    if !matches!(ty, Ty::Tuple(_)) {
                        return None;
                    }
                    let mut values = Vec::with_capacity(fields.len());
                    for field in fields {
                        values.push(resolve_const(item, field, assigns, depth + 1)?);
                    }
                    Some(ConstVal::Tuple(values))
                }
                Rvalue::ArrayLiteral(elements) => {
                    let mut values = Vec::with_capacity(elements.len());
                    for element in elements {
                        values.push(resolve_const(item, element, assigns, depth + 1)?);
                    }
                    Some(ConstVal::Array(values))
                }
                _ => None,
            }
        }
        Operand::Unit | Operand::FnAddr(_) | Operand::Str(_) => None,
    }
}

/// Append `value`'s bytes in `ty`'s layout: little-endian scalars, tuple
/// fields at their aligned offsets, padding zero. `None` for a shape the
/// byte form cannot spell.
fn encode_const(item: &CodegenItem<'_>, ty: Ty, value: &ConstVal, out: &mut Vec<u8>) -> Option<()> {
    match ty {
        Ty::Int(int) => {
            let ConstVal::Int(v) = value else { return None };
            let n = ((int.bits() / 8).max(1)) as usize;
            out.extend_from_slice(&(*v as u128).to_le_bytes()[..n]);
            Some(())
        }
        Ty::Char => {
            let ConstVal::Int(v) = value else { return None };
            out.extend_from_slice(&(*v as u32).to_le_bytes());
            Some(())
        }
        Ty::Bool => {
            let ConstVal::Bool(v) = value else { return None };
            out.push(u8::from(*v));
            Some(())
        }
        Ty::Float(FloatTy::F32) => {
            let ConstVal::Float(v) = value else { return None };
            out.extend_from_slice(&(*v as f32).to_bits().to_le_bytes());
            Some(())
        }
        Ty::Float(FloatTy::F64) => {
            let ConstVal::Float(v) = value else { return None };
            out.extend_from_slice(&v.to_bits().to_le_bytes());
            Some(())
        }
        Ty::Tuple(index) => {
            let ConstVal::Tuple(fields) = value else { return None };
            let members = item.tuples.get(index as usize)?;
            if members.len() != fields.len() {
                return None;
            }
            let start = out.len();
            for (member, field) in members.iter().zip(fields) {
                let align = align_of(item, *member).max(1);
                let at = start + (out.len() - start).next_multiple_of(align as usize);
                out.resize(at, 0);
                encode_const(item, *member, field, out)?;
            }
            out.resize(start + size_of(item, ty) as usize, 0);
            Some(())
        }
        Ty::Array { elem, len } => {
            let ConstVal::Array(elements) = value else { return None };
            if elements.len() as u64 != len {
                return None;
            }
            for element in elements {
                encode_const(item, elem_ty(item, elem), element, out)?;
            }
            Some(())
        }
        _ => None,
    }
}

/// The bytes a large array literal of constants stands for, when every
/// element resolves to one. Below sixteen elements the per-element stores
/// are the smaller module.
fn const_array_bytes(
    item: &CodegenItem<'_>,
    dest_ty: Ty,
    elements: &[Operand],
    assigns: &[Option<&Rvalue>],
) -> Option<Vec<u8>> {
    if elements.len() < 16 {
        return None;
    }
    let Ty::Array { .. } = dest_ty else { return None };
    let mut values = Vec::with_capacity(elements.len());
    for element in elements {
        values.push(resolve_const(item, element, assigns, 0)?);
    }
    let mut bytes = Vec::new();
    encode_const(item, dest_ty, &ConstVal::Array(values), &mut bytes)?;
    if bytes.len() as u64 != size_of(item, dest_ty) {
        return None;
    }
    Some(bytes)
}

/// Escape raw bytes for an LLVM `c"..."` constant: printable ASCII as it
/// stands, everything else as two hex digits.
fn escape_c_bytes(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() + 1);
    for byte in bytes {
        match byte {
            b'"' => out.push_str("\\22"),
            b'\\' => out.push_str("\\5C"),
            0x20..=0x7e => out.push(*byte as char),
            other => out.push_str(&format!("\\{other:02X}")),
        }
    }
    out
}

pub(crate) struct TempCounter {
    next: u32,
    /// Slots a statement needs for itself, emitted in the entry block beside the
    /// locals. A slot declared where it is used would be re-declared on every
    /// execution of an enclosing loop and grow the frame each turn.
    scratch: Vec<String>,
    /// The stem these names take. A function body uses `t`, and a helper the
    /// emitter writes beside it — the unwind cleanup, a glue — takes a stem of
    /// its own, because a name says nothing about which body minted it: `%t7` is
    /// a field of a four-byte struct in one body and a pointer to a word in the
    /// next, and a reader comparing two dumps by name is reading two variables.
    stem: &'static str,
}

impl Default for TempCounter {
    fn default() -> Self {
        TempCounter { next: 0, scratch: Vec::new(), stem: "t" }
    }
}

impl TempCounter {
    fn next(&mut self) -> String {
        let mut name = String::with_capacity(8);
        name.push_str(self.stem);
        irwrite::dec(&mut name, self.next as u64);
        self.next += 1;
        name
    }

    /// A block label: `d{n}`, apart from the MIR blocks' own `b{n}`.
    fn label(&mut self) -> String {
        let mut name = String::with_capacity(9);
        name.push('d');
        name.push_str(self.stem);
        irwrite::dec(&mut name, self.next as u64);
        self.next += 1;
        name
    }

    /// A slot of its own type in the entry block, named like a temporary.
    fn slot(&mut self, ty: &str) -> String {
        let name = self.next();
        let mut line = String::with_capacity(ty.len() + name.len() + 13);
        line.push_str("  %");
        line.push_str(&name);
        line.push_str(" = alloca ");
        line.push_str(ty);
        line.push('\n');
        self.scratch.push(line);
        name
    }

    fn take_scratch(&mut self) -> String {
        self.scratch.drain(..).collect()
    }
}

/// The LLVM type behind a reference: a `&OnceLock<T>` field is walked in the
/// struct it points at, not in the pointer.
fn behind_ref(item: &CodegenItem<'_>, ty: Ty) -> String {
    match ty {
        Ty::Ref { def, .. } => item.llvm(Ty::Adt(def)),
        other => item.llvm(other),
    }
}

/// The LLVM type of one member of an aggregate. A unit payload — `Result<(), T>`'s
/// `()` — is a zero-sized value in Rust and one padding byte here, because an LLVM
/// struct cannot have a `void` member.
fn member_llvm(item: &CodegenItem<'_>, ty: Ty) -> String {
    if irwrite::is_void(item, ty) {
        return "i8".to_owned();
    }
    item.llvm(ty)
}

/// How much a type's storage has to be aligned: what an atomic instruction
/// requires and what a field store is written with. The layout itself lives in
/// `busty_store`, so a program's `core::mem::size_of` and this backend cannot
/// disagree about one type.
fn align_of(item: &CodegenItem<'_>, ty: Ty) -> u64 {
    busty_store::align_of(ty, item.layouts, item.tuples, item.pointees)
}

/// How many bytes a type's storage takes: [`busty_store::size_of`], for the same
/// reason.
fn size_of(item: &CodegenItem<'_>, ty: Ty) -> u64 {
    busty_store::size_of(ty, item.layouts, item.tuples, item.pointees)
}

/// Whether a value of `ty` is copied place-to-place as bytes rather than loaded
/// whole into a temporary and stored back.
///
/// The test is the value's LLVM spelling, because that is what instruction
/// selection reads: a `load` of an array, a tuple or a struct names every member,
/// and X86 selection expands it into one access per member — so an aggregate of
/// half a million elements is half a million accesses and the pass dies. Two
/// words fit a register pair and stay a `load`; past that the copy is a call.
fn copies_as_bytes(item: &CodegenItem<'_>, ty: Ty) -> bool {
    if size_of(item, ty) <= 16 {
        return false;
    }
    let mut spelled = String::new();
    irwrite::ty(&mut spelled, item, ty);
    spelled.starts_with('[') || spelled.starts_with('{')
}

/// How far into an `Arc`'s allocation the strong count sits: past the value, at
/// the next multiple of eight, so that `*arc` is one load of the value at offset
/// zero.
fn allocation_count_offset(item: &CodegenItem<'_>, value: Ty) -> u64 {
    size_of(item, value).next_multiple_of(8)
}

/// How far into an `Arc`'s allocation the strong and weak counts sit: the strong
/// count past the value at a multiple of eight, the weak count in the word after
/// it. Two words, so a `Weak` outliving the last `Rc` keeps the block — and the
/// value's own glue has already run by then.
///
/// Only a site about to *write* a block may call this: it answers the layout of a
/// value the module measures, and a handle over an object does not name that value
/// any more. Every operation on a block already built asks [`count_offsets`],
/// which reads the size out of the table the handle carries — this one answers
/// zero for an object payload, which puts both counts in the value's own first
/// word. That is what `Rc::clone` over a `dyn` payload used to do.
fn refcount_offsets(item: &CodegenItem<'_>, value: Ty) -> (u64, u64) {
    debug_assert!(
        !matches!(value, Ty::DynPointee { .. }),
        "an object payload's size is in the table its handle carries, not in its type"
    );
    let strong_at = allocation_count_offset(item, value);
    (strong_at, strong_at + 8)
}

/// Where one block's two counts sit, as `getelementptr` index operands: two
/// literals for a value the module can measure, and two registers for a trait
/// object's — the one payload whose size its handle's own type cannot name.
///
/// A block is `{ value, strong, weak }` with the counts at the value's size
/// rounded up to eight, which is the layout `__busty_arc_new` wrote at the
/// *concrete* type. `Arc<dyn Speak>` never names that type again, so the size is
/// read from the table the handle carries, where slot 1 keeps it — the word
/// rustc's own `DynMetadata` keeps the same fact in.
fn count_offsets(
    item: &CodegenItem<'_>,
    value_ty: Ty,
    pointer: &str,
    temps: &mut TempCounter,
    ir: &mut String,
) -> (String, String) {
    if matches!(value_ty, Ty::DynPointee { .. }) {
        let size = table_slot(pointer, 1, temps, ir);
        let stored = temps.next();
        irwrite::load_ty(ir, &stored, "i64", &irwrite::ssa(&size));
        let rounded = temps.next();
        { crate::text::w(format_args!("  %{} = add i64 %{}, 7\n", rounded, stored), ir); };
        let count_at = temps.next();
        { crate::text::w(format_args!("  %{} = and i64 %{}, -8\n", count_at, rounded), ir); };
        let weak_at = temps.next();
        { crate::text::w(format_args!("  %{} = add i64 %{}, 8\n", weak_at, count_at), ir); };
        return (irwrite::ssa(&count_at), irwrite::ssa(&weak_at));
    }
    let (strong_at, weak_at) = refcount_offsets(item, value_ty);
    (strong_at.to_string(), weak_at.to_string())
}

/// The word at `slot` of the table a handle carries, loaded as `ptr`: the table
/// sits beside the handle's block address, so `pointer` is the handle's own
/// address. Slot 0 is the dropper, slot 1 the size, slot 2 the value's destructor.
fn table_slot(pointer: &str, slot: u64, temps: &mut TempCounter, ir: &mut String) -> String {
    let table = table_word(pointer, temps, ir);
    let entry = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr ptr, ptr %{}, i64 {}\n", entry, table, slot), ir); };
    let value = temps.next();
    irwrite::load_ty(ir, &value, "ptr", &irwrite::ssa(&entry));
    value
}

/// The table a handle carries, as its second word holds it. A handle over an
/// object is the pair `{data, table}`; a handle over a type the module measures
/// has no second word and never asks for one.
fn table_word(pointer: &str, temps: &mut TempCounter, ir: &mut String) -> String {
    let at = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 8\n", at, pointer), ir); };
    let table = temps.next();
    irwrite::load_ty(ir, &table, "ptr", &irwrite::ssa(&at));
    table
}

/// One counted handle's value, from the block address it holds: a handle over an
/// object is two words, and the second one is the table its counts and its
/// destructor are found through. A `downgrade` or an `upgrade` that rebuilt the
/// pair with the data word alone would hand back a handle nothing can count.
fn handle_value(
    handle_ty: &str,
    block: &str,
    value_ty: Ty,
    pointer: &str,
    temps: &mut TempCounter,
    ir: &mut String,
) -> String {
    if !matches!(value_ty, Ty::DynPointee { .. }) {
        let word = temps.next();
        { crate::text::w(format_args!("  %{} = insertvalue {} undef, ptr {}, 0\n", word, handle_ty, block), ir); };
        return word;
    }
    // A handle over an object holds the pair `{ data, table }` in its one field, so
    // the second word is the table the counts and the destructor are found through
    // — `handle_ty` is that field's struct, one word wide otherwise.
    let pair = temps.next();
    crate::text::w(format_args!("  %{pair} = insertvalue {{ ptr, ptr }} undef, ptr {block}, 0\n"), ir);
    let table = table_word(pointer, temps, ir);
    let filled_pair = temps.next();
    crate::text::w(format_args!("  %{filled_pair} = insertvalue {{ ptr, ptr }} %{pair}, ptr %{table}, 1\n"), ir);
    let word = temps.next();
    ir.push_str(&format!(
        "  %{word} = insertvalue {handle_ty} undef, {{ ptr, ptr }} %{filled_pair}, 0\n"
    ));
    word
}

/// The object a counted handle's block holds, released through the table the
/// handle's second word names: slot 2 is the concrete type's destructor, and it
/// takes the block's own address — the address rustc hands an `Arc<dyn Trait>`'s
/// value. Slot 0 is the dropper that frees the block too, and the block here is
/// the counts', freed at the last weak handle and not before.
fn emit_counted_object_release(pointer: &str, block: &str, temps: &mut TempCounter, ir: &mut String) {
    let dropper = table_slot(pointer, 2, temps, ir);
    { crate::text::w(format_args!("  call void {}(ptr noundef {})\n", irwrite::ssa(&dropper), block), ir); };
}

/// The instructions that take one count off a block, run the value's glue when
/// the strong count reached zero, and free the block when the weak count did.
///
/// `pointer` is the address of the handle (the `Rc`/`Weak` struct's one word),
/// not the block: a `Weak::new` holds null and releases nothing.
fn emit_refcount_release(
    item: &CodegenItem<'_>,
    kind: busty_store::BuiltinKind,
    value_ty: Ty,
    pointer: &str,
    temps: &mut TempCounter,
    ir: &mut String,
    glues: &mut Glues,
    plan: Option<&GluePlan>,
) -> Result<(), String> {
    let block = temps.next();
    irwrite::load_ty(ir, &block, "ptr", &pointer);
    if kind == busty_store::BuiltinKind::Weak {
        // A `Weak::new` block is null and owns no count. The count's address is
        // computed past that test, because a `Weak` over an object carries the
        // table its block's size is in — and a `Weak::new` carries no table word
        // to read one from.
        let none = temps.label();
        let dec = temps.label();
        let done = temps.label();
        let nil = temps.next();
        { crate::text::w(format_args!("  %{} = icmp eq ptr %{}, null\n", nil, block), ir); };
        { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", nil, none, dec), ir); };
        { crate::text::w(format_args!("{}:\n", dec), ir); };
        let (_, weak_at) = count_offsets(item, value_ty, &pointer, temps, ir);
        let slot = temps.next();
        let previous = temps.next();
        let last = temps.next();
        let freed = temps.label();
        { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", slot, block, weak_at), ir); };
        // The weak word is atomic even for an `Rc`: one kind covers both weak
        // handles, and an `Arc`'s may be released on another thread.
        { crate::text::w(format_args!("  %{} = atomicrmw sub ptr %{}, i64 1 seq_cst\n", previous, slot), ir); };
        { crate::text::w(format_args!("  %{} = icmp eq i64 %{}, 1\n", last, previous), ir); };
        { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", last, freed, none), ir); };
        { crate::text::w(format_args!("{}:\n", freed), ir); };
        if let Some(tail) = plan.and_then(|plan| plan.tail()) {
            { crate::text::w(format_args!("  store i1 false, ptr %{}\n", tail.flag), ir); };
        }
        { crate::text::w(format_args!("  call void @free(ptr %{})\n", block), ir); };
        { crate::text::w(format_args!("  br label %{}\n", none), ir); };
        { crate::text::w(format_args!("{}:\n", none), ir); };
        { crate::text::w(format_args!("  br label %{}\n", done), ir); };
        { crate::text::w(format_args!("{}:\n", done), ir); };
        return Ok(());
    }
    let (strong_at, weak_at) = count_offsets(item, value_ty, pointer, temps, ir);
    let slot = temps.next();
    let previous = temps.next();
    let next = temps.next();
    let last = temps.next();
    let dropped = temps.label();
    let done = temps.label();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", slot, block, strong_at), ir); };
    irwrite::load_ty(ir, &previous, "i64", &irwrite::ssa(&slot));
    { crate::text::w(format_args!("  %{} = sub i64 %{}, 1\n", next, previous), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr %{}, align 8\n", next, slot), ir); };
    { crate::text::w(format_args!("  %{} = icmp eq i64 %{}, 1\n", last, previous), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", last, dropped, done), ir); };
    { crate::text::w(format_args!("{}:\n", dropped), ir); };
    // The value's own glue, at the block's address, once: the last strong
    // handle is the owner, and rustc runs it here too. A `String`'s text is the one
    // buffer with no glue of its own — `needs_glue` answers false for a `String`, so
    // the statement that owns it frees it — and an `Rc<String>` frees its text here
    // for the same reason a `let` binding does. A `Vec` is not that shape: it owns
    // its buffer *and*, one element at a time, the glue of the elements still in it,
    // so its own glue releases it and this load-and-free would drop the elements.
    if matches!(value_ty, Ty::String) {
        let data = temps.next();
        irwrite::load_ty(ir, &data, "ptr", &irwrite::ssa(&block));
        { crate::text::w(format_args!("  call void @free(ptr noundef %{})\n", data), ir); };
    } else if matches!(value_ty, Ty::DynPointee { .. }) {
        // An object's payload: the concrete type, and so its destructor, is only
        // in the table this handle carries.
        emit_counted_object_release(pointer, &irwrite::ssa(&block), temps, ir);
    } else if needs_glue(item, value_ty) {
        // A payload with no bytes still owes its destructor, at the block's own
        // address: that is the address rustc hands `Rc<Guard>` and `Arc<Guard>`.
        let entry = plan.and_then(|plan| plan.counted_value());
        emit_field_release(item, RecordRelease::Value(value_ty), &irwrite::ssa(&block), entry, temps, ir, glues)?;
    }
    // The implicit weak every strong handle owns.
    let weak_slot = temps.next();
    let weak_previous = temps.next();
    let weak_next = temps.next();
    let weak_last = temps.next();
    let freed = temps.label();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", weak_slot, block, weak_at), ir); };
    irwrite::load_ty(ir, &weak_previous, "i64", &irwrite::ssa(&weak_slot));
    { crate::text::w(format_args!("  %{} = sub i64 %{}, 1\n", weak_next, weak_previous), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr %{}, align 8\n", weak_next, weak_slot), ir); };
    { crate::text::w(format_args!("  %{} = icmp eq i64 %{}, 1\n", weak_last, weak_previous), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", weak_last, freed, done), ir); };
    { crate::text::w(format_args!("{}:\n", freed), ir); };
    if let Some(tail) = plan.and_then(|plan| plan.tail()) {
        { crate::text::w(format_args!("  store i1 false, ptr %{}\n", tail.flag), ir); };
    }
    { crate::text::w(format_args!("  call void @free(ptr %{})\n", block), ir); };
    { crate::text::w(format_args!("  br label %{}\n", done), ir); };
    { crate::text::w(format_args!("{}:\n", done), ir); };
    Ok(())
}

/// The last thing an `Arc`'s glue does: one count off its block, the value's own
/// glue when that count was the last, and the block back to the allocator.
///
/// `pointer` is the address of the handle, and the count sits past the value at a
/// multiple of eight — the layout `__busty_arc_new` writes. The decrement is an
/// `atomicrmw` because an `Arc` is `Sync`: a clone on another thread may be taking
/// the same word at the same moment.
fn emit_arc_release(
    item: &CodegenItem<'_>,
    value_ty: Ty,
    pointer: &str,
    temps: &mut TempCounter,
    ir: &mut String,
    glues: &mut Glues,
    plan: Option<&GluePlan>,
) -> Result<(), String> {
    let (count_at, weak_at) = count_offsets(item, value_ty, pointer, temps, ir);
    let block = temps.next();
    irwrite::load_ty(ir, &block, "ptr", &pointer);
    let slot = temps.next();
    let previous = temps.next();
    let last = temps.next();
    let dropped = temps.label();
    let done = temps.label();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", slot, block, count_at), ir); };
    { crate::text::w(format_args!("  %{} = atomicrmw sub ptr %{}, i64 1 seq_cst\n", previous, slot), ir); };
    { crate::text::w(format_args!("  %{} = icmp eq i64 %{}, 1\n", last, previous), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", last, dropped, done), ir); };
    { crate::text::w(format_args!("{}:\n", dropped), ir); };
    // The value's own glue runs before the block goes back: rustc drops the value
    // at the last strong handle. `String` is the one payload with no glue of its
    // own (`needs_glue` answers false for it), so an `Arc<String>` frees its text
    // here; a `Vec` payload goes through its glue, which frees the buffer *and* the
    // elements still in it.
    if matches!(value_ty, Ty::String) {
        let data = temps.next();
        irwrite::load_ty(ir, &data, "ptr", &irwrite::ssa(&block));
        { crate::text::w(format_args!("  call void @free(ptr noundef %{})\n", data), ir); };
    } else if matches!(value_ty, Ty::DynPointee { .. }) {
        // An object's payload: the concrete type, and so its destructor, is only
        // in the table this handle carries.
        emit_counted_object_release(pointer, &irwrite::ssa(&block), temps, ir);
    } else if needs_glue(item, value_ty) {
        // A payload with no bytes still owes its destructor, at the block's own
        // address: that is the address rustc hands `Rc<Guard>` and `Arc<Guard>`.
        let entry = plan.and_then(|plan| plan.counted_value());
        emit_field_release(item, RecordRelease::Value(value_ty), &irwrite::ssa(&block), entry, temps, ir, glues)?;
    }
    // The block's own entry: the weak count every strong handle owns, then the
    // block back to the allocator. Its flag is cleared before the free, so the
    // walker can never free a block this path already gave back — the payload above
    // is the one step that can panic between the two, and it is why they are two
    // entries rather than one.
    let weak_slot = temps.next();
    let weak_previous = temps.next();
    let weak_last = temps.next();
    let freed = temps.label();
    { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", weak_slot, block, weak_at), ir); };
    { crate::text::w(format_args!("  %{} = atomicrmw sub ptr %{}, i64 1 seq_cst\n", weak_previous, weak_slot), ir); };
    { crate::text::w(format_args!("  %{} = icmp eq i64 %{}, 1\n", weak_last, weak_previous), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", weak_last, freed, done), ir); };
    { crate::text::w(format_args!("{}:\n", freed), ir); };
    if let Some(tail) = plan.and_then(|plan| plan.tail()) {
        { crate::text::w(format_args!("  store i1 false, ptr %{}\n", tail.flag), ir); };
    }
    { crate::text::w(format_args!("  call void @free(ptr %{})\n", block), ir); };
    { crate::text::w(format_args!("  br label %{}\n", done), ir); };
    { crate::text::w(format_args!("{}:\n", done), ir); };
    Ok(())
}

/// Where an option keeps its answer on a type that leaves a bit pattern unused:
/// the niche is the whole tag, so `Some` is the payload and `None` is the pattern.
///
/// The word's LLVM type is a pointer for the null data word every reference, box
/// and function pointer leaves, and an integer for the `char` encodings that name
/// no scalar value.
fn niche_word_llvm(niche: busty_store::Niche) -> &'static str {
    match (niche.size, niche.value) {
        (8, 0) => "ptr",
        (4, _) => "i32",
        (8, _) => "i64",
        _ => "i128",
    }
}

/// The constant a niche's word is compared against, and written as its `None`:
/// `null` for the null data word, the unused pattern otherwise.
fn niche_pattern(niche: busty_store::Niche) -> String {
    match (niche_word_llvm(niche), niche.value) {
        ("ptr", 0) => "null".to_owned(),
        (_, value) => value.to_string(),
    }
}

/// The constant a niche'd option's `None` is written as, in the spelling of the
/// option's own LLVM type: `null` for a word of pointers, `zeroinitializer` for a
/// pair, the pattern itself for an integer.
pub(crate) fn niche_none_text(item: &CodegenItem<'_>, ty: &str, niche: busty_store::Niche) -> String {
    let _ = item;
    match niche.value {
        0 if ty == "ptr" => "null".to_owned(),
        0 if ty.starts_with('{') => "zeroinitializer".to_owned(),
        0 => "0".to_owned(),
        value => value.to_string(),
    }
}

/// Whether a niche'd option's payload is a pair of words rather than one scalar:
/// `&str`, `&[u8]`, `&dyn Trait` and `&CStr` are two, and the niche is the first.
fn niche_payload_is_pair(item: &CodegenItem<'_>, ty: Ty) -> bool {
    irwrite::ty_is_pair(item, ty)
}

/// The SSA holding the word a niche lives in, of an option `value` — or of the
/// option `value` points at, when `through`.
fn niche_word(
    item: &CodegenItem<'_>,
    ir: &mut String,
    temps: &mut TempCounter,
    value: &str,
    ty: Ty,
    through: bool,
    niche: busty_store::Niche,
) -> String {
    if through {
        let at = temps.next();
        { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 {}\n", at, value, niche.at), ir); };
        let word = temps.next();
        irwrite::load_ty(ir, &word, niche_word_llvm(niche), &irwrite::ssa(&at));
        irwrite::ssa(&word)
    } else if niche_payload_is_pair(item, ty) {
        let word = temps.next();
        { crate::text::w(format_args!("  %{} = extractvalue {} {}, 0\n", word, item.llvm(ty), value), ir); };
        irwrite::ssa(&word)
    } else {
        value.to_owned()
    }
}

/// An `i1` set when a niche'd option holds a payload: the word is not the pattern
/// no value of its type has.
fn option_niche_tag(
    item: &CodegenItem<'_>,
    ir: &mut String,
    temps: &mut TempCounter,
    value: &str,
    ty: Ty,
    through: bool,
    niche: busty_store::Niche,
) -> String {
    let word = niche_word(item, ir, temps, value, ty, through, niche);
    let tag = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ne {} {}, {}\n", tag, niche_word_llvm(niche), word, niche_pattern(niche)), ir); };
    tag
}


/// The value type an option carries, whichever spelling the option came in: the
/// element itself for an `Option<T>`, and the address `Some` holds for the
/// niche'd `Option<&T>`.
fn option_payload(item: &CodegenItem<'_>, option: Ty) -> Option<Ty> {
    match option {
        Ty::Option { elem } => Some(elem_ty(item, elem)),
        Ty::OptRef { elem, mutable, raw } => Some(Ty::optref_payload(elem, mutable, raw)),
        _ => None,
    }
}

/// `None` of an option whose type may have a niche, stored into `dest`: the
/// pattern no payload value has, or the tagged `{ i1 false, ... }` pair.
fn store_option_none(
    item: &CodegenItem<'_>,
    ir: &mut String,
    dest_ty: Ty,
    dest: Local,
) {
    let option_ty = item.llvm(dest_ty);
    let empty = match busty_store::option_niche(dest_ty, item.layouts) {
        Some(niche) => niche_none_text(item, option_ty.as_str(), niche),
        None => "zeroinitializer".to_owned(),
    };
    { crate::text::w(format_args!("  store {} {}, ptr %l{}\n", option_ty, empty, dest.0), ir); };
}

/// `Some(payload)` of an option whose type may have a niche, stored into `dest`:
/// the payload itself, or the `{ i1 true, payload }` pair.
fn store_option_some(
    item: &CodegenItem<'_>,
    ir: &mut String,
    temps: &mut TempCounter,
    dest_ty: Ty,
    elem_ty: &str,
    value: &str,
    dest: Local,
) {
    let option_ty = item.llvm(dest_ty);
    if busty_store::option_niche(dest_ty, item.layouts).is_some() {
        { crate::text::w(format_args!("  store {} {}, ptr %l{}\n", elem_ty, value, dest.0), ir); };
        return;
    }
    let tagged = temps.next();
    { crate::text::w(format_args!("  %{} = insertvalue {} undef, i1 true, 0\n", tagged, option_ty), ir); };
    let full = temps.next();
    { crate::text::w(format_args!("  %{} = insertvalue {} %{}, {} {}, 1\n", full, option_ty, tagged, elem_ty, value), ir); };
    { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", option_ty, full, dest.0), ir); };
}

/// The two shapes `Option` reaches a body in, so an answer this lowering builds and
/// one a `match` reads cannot disagree: the builtin niche'd payload, the builtin
/// tag-and-payload (`{ i1, T }`, Some's tag 1) and the shipped enum's own layout.
struct OptionParts {
    ty: String,
    member: String,
    some: String,
    none: String,
    slot: u32,
    niche: Option<busty_store::Niche>,
}

/// The value of an option of `parts`' type: `Some` when a payload is given, `None`
/// otherwise. A niche'd option is its payload and the pattern; a tagged one is the
/// pair, the tag first.
fn option_build(
    item: &CodegenItem<'_>,
    ir: &mut String,
    temps: &mut TempCounter,
    parts: &OptionParts,
    payload: Option<&str>,
) -> String {
    if let Some(niche) = parts.niche {
        return match payload {
            Some(payload) => payload.to_owned(),
            None => niche_none_text(item, parts.ty.as_str(), niche),
        };
    }
    let ty = &parts.ty;
    match payload {
        Some(payload) => {
            let tagged = temps.next();
            { crate::text::w(format_args!("  %{} = insertvalue {} zeroinitializer, {}, 0\n", tagged, ty, parts.some), ir); };
            let full = temps.next();
            { crate::text::w(format_args!("  %{} = insertvalue {} %{}, {} {}, {}\n", full, ty, tagged, parts.member, payload, parts.slot), ir); };
            irwrite::ssa(&full)
        }
        None => {
            let empty = temps.next();
            { crate::text::w(format_args!("  %{} = insertvalue {} zeroinitializer, {}, 0\n", empty, ty, parts.none), ir); };
            irwrite::ssa(&empty)
        }
    }
}

/// `option_shape` beside the niche the return type has, if it has one: the whole
/// description of how a value of that option type is built.
fn option_parts(item: &CodegenItem<'_>, what: &str) -> Result<OptionParts, String> {
    let (ty, _payload_ty, member, some, none, slot) = option_shape(item, what)?;
    Ok(OptionParts { ty, member, some, none, slot, niche: busty_store::option_niche(item.mir.ret, item.layouts) })
}

/// The two shapes `Option` reaches a body in, so an answer this lowering builds and
/// one a `match` reads cannot disagree: the builtin tag-and-payload (`{ i1, T }`,
/// Some's tag 1) and the shipped enum's own layout. Answers the option's LLVM type,
/// the payload's type, the two tag constants, and the payload's slot.
fn option_shape(
    item: &CodegenItem<'_>,
    what: &str,
) -> Result<(String, Ty, String, String, String, u32), String> {
    match item.mir.ret {
        Ty::Option { elem } => {
            let payload_ty = elem_ty(item, elem);
            let member = member_llvm(item, payload_ty);
            Ok((item.llvm(item.mir.ret), payload_ty, member, "i1 1".to_owned(), "i1 0".to_owned(), 1))
        }
        // `Option<&T>` and `Option<&mut T>` are their own builtin shape — one tag
        // and one address — so the payload is the pointer whatever it points at,
        // an open parameter included.
        Ty::OptRef { .. } => Ok((
            item.llvm(item.mir.ret),
            item.mir.ret,
            "ptr".to_owned(),
            "i1 1".to_owned(),
            "i1 0".to_owned(),
            1,
        )),
        Ty::Adt(def) => {
            let Some(layout) = item.layout(def).cloned() else {
                return Err(format!("no layout for the `Option` `{what}` returns ({def})"));
            };
            let some = layout.variants.iter().position(|variant| !variant.fields.is_empty()).unwrap_or(0);
            let none = layout.variants.iter().position(|variant| variant.fields.is_empty()).unwrap_or(1);
            let payload_ty = layout.variants[some].fields.first().copied().unwrap_or(Ty::Unit);
            let Some(slot) = layout.llvm_index(some as u32, 0, item.layouts, item.tuples, item.pointees) else {
                return Err(format!("the `Option` `{what}` returns has no payload slot"));
            };
            let member = member_llvm(item, payload_ty);
            Ok((item.llvm(item.mir.ret), payload_ty, member, format!("i32 {some}"), format!("i32 {none}"), slot))
        }
        other => Err(format!("`{what}` did not return an `Option`: {}", other.name())),
    }
}

/// The value type behind an `Arc` handle: the operand is either the value itself
/// (a `drop`) or a reference to an `Arc<T>` (a clone, a count).
fn arc_value_ty(item: &CodegenItem<'_>, ty: Ty) -> Ty {
    let pointee = match ty {
        Ty::Ref { def, .. } => Ty::Adt(def),
        other => other,
    };
    match pointee {
        Ty::Adt(def) => match item.builtin_row(def) {
            Some(row) => row.args.first().copied().unwrap_or(Ty::Unit),
            None => Ty::Unit,
        },
        _ => Ty::Unit,
    }
}

/// The instructions a standard library primitive stands for.
///
/// Every one of these is a call the prelude wrote and no program reaches the body
/// of: the name is what the backend matches, and the arguments are the values the
/// call already computed. They are here rather than in the prelude because an
/// atomic load, an allocation and a reference count are not things this language
/// can say.
/// What a reference or a pointer points at, when this build can name it: the
/// pointee a `size_of_val`, a `swap` or a `replace` writes through.
fn pointee_of(item: &CodegenItem<'_>, ty: Ty) -> Option<Ty> {
    match ty {
        Ty::Ref { def, .. } => Some(Ty::Adt(def)),
        Ty::PrimRef { elem, .. } | Ty::RawPtr { elem, .. } | Ty::OptRef { elem, .. } => Some(elem_ty(item, elem)),
        Ty::Ptr(row) => item.pointees.get(row as usize).copied(),
        Ty::Box(row) => item.pointees.get(row as usize).copied(),
        // A source-level `&mut T` where `T` is a container (`String`, `Vec<T>`,
        // `Option<T>`) or an array names its pointee by row in the same table
        // `Ptr` and `Box` use. Without this arm `mem::swap`/`replace`/`take` on a
        // `&mut String` read as "handed a reference that is not one" — the pointee
        // is a real 24-byte struct, so the load/store is the same move.
        Ty::RefTo { pointee, .. } => item.pointees.get(pointee as usize).copied(),
        _ => None,
    }
}

/// The length word of a fat pointer — a slice's element count, or a `str`'s byte
/// count — read out of the `{ ptr, i64 }` pair the reference is lowered as.
fn fat_pointer_length(value: &str, temps: &mut TempCounter, ir: &mut String) -> String {
    let len = temps.next();
    crate::text::w(format_args!("  %{len} = extractvalue {{ ptr, i64 }} {value}, 1\n"), ir);
    irwrite::ssa(&len)
}

/// The refusal for a `size_of_val`/`align_of_val` whose argument is a reference
/// this build cannot take an answer from.
///
/// A trait object is the one: rustc reads its width and its alignment out of the
/// vtable's own first two words, and this build's vtable is a dropper beside the
/// methods with neither word in it. Answering the width of the *reference* would
/// be a number rustc never gives, so the call refuses and names the object. The
/// message carries [`CODEGEN_REFUSAL`] because it describes a construct rather
/// than a broken invariant — the type checker refuses the same call where it can
/// name the trait, and this is the arm that keeps a route it did not see from
/// reading as a defect of the compiler.
fn val_of_refusal(name: &str, ty: Ty) -> String {
    let what = match ty {
        Ty::Dyn { .. } => "a trait object: rustc reads the width and the alignment out of the vtable's own first two words, and this build's vtable carries neither",
        _ => return format!("`{name}` was handed `{}`, which is not a reference: the prelude's declaration and this call disagree", ty.name()),
    };
    format!("{CODEGEN_REFUSAL}`{name}` of {what}")
}

/// Whether a parameter or an argument of `ty` carries a byte. `void` is legal
/// only as a function result, so a zero-sized parameter written into a
/// signature is a module LLVM's parser rejects outright — `declare void
/// @f(void noundef)` is the text that refused `Cell::new(())` on the in-process
/// arm while the native lowering, which reads a `Void` parameter as no register,
/// accepted the same text and ran the program. A parameter that moves nothing is
/// dropped from the signature and from the call together, so the two keep one
/// arity; the body never names it, because its slot is the one the locals loop
/// already skips.
fn moves_bytes(item: &CodegenItem<'_>, ty: Ty) -> bool {
    !irwrite::is_void(item, ty)
}

/// The LLVM type and alignment a load or a store of `ty` is written with, and
/// `None` for a value with no bytes: an `i8`-less `void` is not a type LLVM will
/// load, and a zero-sized value has nothing to move.
pub(crate) fn sized_llvm(item: &CodegenItem<'_>, ty: Ty) -> Option<(String, u64)> {
    let text = item.llvm(ty);
    match text.as_str() {
        "void" => None,
        _ => Some((text, align_of(item, ty))),
    }
}

/// The sub-word atomic family: `AtomicU8`/`I8`, `AtomicU16`/`I16` and
/// `AtomicU32`/`I32`, whose five operations are the eight-byte family's at the
/// width's own type and alignment. Returns the operation, the LLVM type and the
/// alignment that width is allowed to assume, and `None` for every other name, so
/// the match arm that reads it cannot swallow a name it does not lower.
fn sub_word_atomic(name: &str) -> Option<(&'static str, &'static str, u64)> {
    let (operation, width) = name.strip_prefix("__busty_atomic_")?.rsplit_once('_')?;
    let (llvm, align) = match width {
        "u8" | "i8" => ("i8", 1),
        "u16" | "i16" => ("i16", 2),
        "u32" | "i32" => ("i32", 4),
        _ => return None,
    };
    let operation = match operation {
        "load" => "load",
        "store" => "store",
        "add" => "add",
        "sub" => "sub",
        "compare_exchange" => "compare_exchange",
        _ => return None,
    };
    Some((operation, llvm, align))
}

/// Whether the type a `size_of`/`align_of` instantiation names has no size *by
/// its def* — the shipped `core::ffi::CStr`, or any `AdtLayout` the driver marks
/// `no_size`. The type checker refuses these as `E0277`; this is the invariant
/// guard so no route reaches an arm that would answer `0` for an unsized type.
fn size_answer_has_no_size(item: &CodegenItem<'_>, ty: Ty) -> bool {
    match ty {
        // The bare `str` — the unsized pointee an `impl` may name — has no size, and
        // `size_of::<str>()` is rustc's `E0277`. `Ty::Str` is **not** that type: it
        // is the `&str` pair, two words this build lays out at 16, so answering "no
        // size" for it refused `size_of::<&str>()` — a legal one-liner — while the
        // message named a type the program did not contain.
        Ty::StrPointee | Ty::SlicePointee { .. } => true,
        Ty::Adt(def) => item.layouts.get(def).is_some_and(|layout| layout.no_size),
        Ty::Array { elem: ElemTy::Adt(def), .. } => item.layouts.get(def).is_some_and(|layout| layout.no_size),
        Ty::Array { elem: ElemTy::Str | ElemTy::Bytes, .. } => true,
        _ => false,
    }
}

/// The refusal for a `size_of` whose answer rustc would not give, or `None` when
/// the layouts agree.
///
/// A struct's fields are laid out in rustc's order — sorted by alignment — so a
/// struct's size is rustc's. A **tuple**'s elements are not: this build lays them
/// out in declaration order and reads them back the same way, consistently, so the
/// only place the difference shows is the number itself. `(u8, u64, u16)` is 24
/// bytes here and 16 in rustc, and an array or a `Vec` of one strides 24. Answering
/// 24 would be a number rustc never gives, so the call refuses and names the type;
/// a tuple whose two orders agree (`(u8, u64)` is 16 either way) is answered.
fn size_answer_reorders_a_tuple(item: &CodegenItem<'_>, ty: Ty) -> Option<String> {
    let offending = first_padded_tuple(item, ty)?;
    let (ours, rustc) = match offending {
        Ty::Tuple(row) => busty_store::tuple_sizes(item.tuples.get(row as usize)?, item.layouts, item.tuples, item.pointees),
        _ => return None,
    };
    Some(format!(
        "`size_of` of {}, which rustc lays out in a different order: a tuple's elements are stored in declaration order here and sorted by alignment there, so this would answer {ours} bytes where rustc answers {rustc}. Wrap the elements in a struct, whose fields this build does lay out the way rustc does",
        rust_spelling(item, offending)
    ))
}

/// The first tuple inside `ty` whose repr(Rust) size this build's declaration order
/// gets wrong.
fn first_padded_tuple(item: &CodegenItem<'_>, ty: Ty) -> Option<Ty> {
    match ty {
        Ty::Tuple(row) => {
            let elements = item.tuples.get(row as usize)?;
            if busty_store::tuple_size_disagrees(elements, item.layouts, item.tuples, item.pointees) {
                return Some(ty);
            }
            elements.iter().find_map(|element| first_padded_tuple(item, *element))
        }
        Ty::Array { elem, .. } | Ty::Option { elem } => elem.inline().and_then(|element| first_padded_tuple(item, element)),
        Ty::Adt(def) => {
            let layout = item.layout(def)?;
            if layout.union {
                return None;
            }
            layout
                .variants
                .iter()
                .flat_map(|variant| variant.fields.iter())
                .find_map(|field| first_padded_tuple(item, *field))
        }
        _ => None,
    }
}

/// A tuple's source spelling, for a refusal a program's author reads: `(u8, u64,
/// u16)`, `([u8; 3], f64)`. Only the members a tuple can hold by value are spelled
/// out; anything else — a struct with no name in this table — is "a struct".
fn rust_spelling(item: &CodegenItem<'_>, ty: Ty) -> String {
    match ty {
        Ty::Bool => "bool".to_owned(),
        Ty::Char => "char".to_owned(),
        Ty::Int(int) => int.name().to_owned(),
        Ty::Float(float) => float.name().to_owned(),
        Ty::Unit => "()".to_owned(),
        Ty::Array { elem, len } => match elem.inline() {
            Some(element) => format!("[{}; {len}]", rust_spelling(item, element)),
            None => "an array".to_owned(),
        },
        Ty::Tuple(row) => match item.tuples.get(row as usize) {
            Some(elements) => {
                let members: Vec<String> = elements.iter().map(|element| rust_spelling(item, *element)).collect();
                match members.len() {
                    1 => format!("({},)", members[0]),
                    _ => format!("({})", members.join(", ")),
                }
            }
            None => "a tuple".to_owned(),
        },
        Ty::Ref { mutable: true, .. } => "a `&mut` reference".to_owned(),
        Ty::Ref { .. } => "a reference".to_owned(),
        _ => "a struct".to_owned(),
    }
}

/// The `TypeId` a type carries: FNV-1a 64 over a canonical spelling of it.
///
/// The spelling is a function of the type's *identity*, never of a def id that
/// is local to one compilation: a struct or enum is a def's own mangled symbol,
/// which this crate computed for its own items and which a dependency's metadata
/// carries verbatim for an extern one, and a concrete application of a generic is
/// its template's symbol beside its substituted arguments. Two crates that name
/// one type therefore fold one number for it.
///
/// FNV-1a is a fixed function of the bytes: nothing here reads a hash seed or an
/// address, so a rebuild that moves a def to a different id still answers the same
/// number for the same type.
fn type_id_number(item: &CodegenItem<'_>, ty: Ty) -> Result<u64, String> {
    let mut spelling = String::new();
    type_id_spelling(item, ty, &mut spelling)?;
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in spelling.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    Ok(hash)
}

/// One type's spelling inside a `TypeId`, appended to `out`. Every composite is
/// `head(…)` and every atom a token of its own, so two different types cannot
/// spell the same string: the delimiters are characters a symbol cannot hold
/// (`symbol_at` is `[A-Za-z0-9_]`).
///
/// A type that is open — a `Param`, a projection, an inference variable — has no
/// identity to fold: it cannot reach codegen (an instantiation substitutes every
/// one), so a row that does is a compiler defect reported rather than hashed.
fn type_id_spelling(item: &CodegenItem<'_>, ty: Ty, out: &mut String) -> Result<(), String> {
    match ty {
        Ty::Bool => out.push_str("bool"),
        Ty::Char => out.push_str("char"),
        Ty::Int(int) => {
            out.push_str("int(");
            out.push_str(int.name());
            out.push(')');
        }
        Ty::Float(float) => {
            out.push_str("float(");
            out.push_str(float.name());
            out.push(')');
        }
        Ty::Unit => out.push_str("unit"),
        Ty::Never => out.push_str("never"),
        Ty::Adt(def) => type_id_adt(item, def, out)?,
        Ty::Tuple(row) => {
            let members = item
                .tuples
                .get(row as usize)
                .ok_or_else(|| "`TypeId::of` of a tuple with no row: the type and the table disagree".to_owned())?;
            out.push_str("tuple(");
            for (position, member) in members.iter().enumerate() {
                if position > 0 {
                    out.push(',');
                }
                type_id_spelling(item, *member, out)?;
            }
            out.push(')');
        }
        Ty::Ref { def, mutable } => {
            out.push_str(if mutable { "refmut(" } else { "ref(" });
            type_id_adt(item, def, out)?;
            out.push(')');
        }
        Ty::PrimRef { elem, mutable } => {
            out.push_str(if mutable { "primrefmut(" } else { "primref(" });
            type_id_elem(item, elem, out)?;
            out.push(')');
        }
        Ty::RawPtr { elem, mutable } => {
            out.push_str(if mutable { "rawmut(" } else { "raw(" });
            type_id_elem(item, elem, out)?;
            out.push(')');
        }
        // The payload's spelling is part of the type: `Option<&u8>` and
        // `Option<*const u8>` are the same `{ i1, ptr }` layout and two types,
        // so one instantiation apiece gets one mangled name apiece.
        Ty::OptRef { elem, mutable, raw } => {
            out.push_str(match (raw, mutable) {
                (false, false) => "optref(",
                (false, true) => "optrefmut(",
                (true, false) => "optraw(",
                (true, true) => "optrawmut(",
            });
            type_id_elem(item, elem, out)?;
            out.push(')');
        }
        Ty::Array { elem, len } => {
            out.push_str("array(");
            type_id_elem(item, elem, out)?;
            out.push(',');
            out.push_str(&len.to_string());
            out.push(')');
        }
        Ty::Const(value) => {
            out.push_str("const(");
            out.push_str(&value.to_string());
            out.push(')');
        }
        Ty::Slice { elem, mutable, raw } => {
            out.push_str(match (raw, mutable) {
                (false, false) => "slice(",
                (false, true) => "slicemut(",
                (true, false) => "rawslice(",
                (true, true) => "rawslicemut(",
            });
            type_id_elem(item, elem, out)?;
            out.push(')');
        }
        Ty::Str => out.push_str("strref"),
        Ty::StrMut => out.push_str("strmut"),
        Ty::StrPointee => out.push_str("str"),
        Ty::SlicePointee { elem } => {
            out.push_str("slice(");
            type_id_elem(item, elem, out)?;
            out.push(')');
        }
        Ty::Vec { elem } => {
            out.push_str("vec(");
            type_id_elem(item, elem, out)?;
            out.push(')');
        }
        Ty::String => out.push_str("string"),
        Ty::Option { elem } => {
            out.push_str("option(");
            type_id_elem(item, elem, out)?;
            out.push(')');
        }
        // A closure's row is this compilation's own: a closure type is nameable in
        // no other crate, so its identity cannot cross one and nothing compares two
        // crates' closures. Two closures in one crate are two rows, which is the
        // distinction rustc gives two closure expressions.
        Ty::Closure(row) => {
            out.push_str("closure(");
            out.push_str(&row.to_string());
            out.push(')');
        }
        Ty::Ptr(row) => {
            out.push_str("ptr(");
            type_id_spelling(item, type_id_pointee(item, row)?, out)?;
            out.push(')');
        }
        Ty::Box(row) => {
            out.push_str("box(");
            type_id_spelling(item, type_id_pointee(item, row)?, out)?;
            out.push(')');
        }
        Ty::BoxSlice { elem } => {
            out.push_str("boxslice(");
            type_id_elem(item, elem, out)?;
            out.push(')');
        }
        // A function pointer is spelled from its signature, not its row: the
        // signature is what makes two pointers one type, and it crosses a crate
        // boundary in a metadata signature, so the spelling is stable where a row
        // index would not be.
        Ty::FnPtr(row) => {
            let sig = item
                .fn_ptrs
                .get(row as usize)
                .ok_or_else(|| "`TypeId::of` of a function pointer with no signature: the type and the table disagree".to_owned())?;
            out.push_str(if sig.unsafety { "fnptru(" } else { "fnptr(" });
            for (position, param) in sig.params.iter().enumerate() {
                if position > 0 {
                    out.push(',');
                }
                type_id_spelling(item, *param, out)?;
            }
            out.push_str(")->");
            type_id_spelling(item, sig.ret, out)?;
            out.push(')');
        }
        Ty::FnItem(def) => {
            out.push_str("fnitem(");
            out.push_str(&item.symbol_at(def));
            out.push(')');
        }
        Ty::Dyn { def, row } => {
            out.push_str("dyn(");
            out.push_str(&item.symbol_at(def));
            out.push(',');
            out.push_str(if row.mutable() { "mut" } else { "const" });
            out.push(',');
            out.push_str(if row.owned() { "owned" } else { "borrowed" });
            out.push(',');
            // The auto-trait bounds are part of the object's type: `Box<dyn Error +
            // Send>` and `Box<dyn Error + Send + Sync>` are two types in rustc and
            // must not share a `TypeId`.
            out.push_str(&format!("{}", row.markers().bits()));
            // The trait's positional arguments are part of the type as well:
            // `dyn IterTrait<'a, u8>` and `dyn IterTrait<'a, i32>` are two types.
            if let Some(row) = row.args().checked_sub(1) {
                if let Some(listed) = item.dyn_args.get(row as usize) {
                    for arg in listed.iter() {
                        out.push(',');
                        type_id_spelling(item, *arg, out)?;
                    }
                }
            }
            out.push(')');
        }
        Ty::RefTo { pointee, mutable } => {
            out.push_str(if mutable { "reftomut(" } else { "refto(" });
            type_id_spelling(item, type_id_pointee(item, pointee)?, out)?;
            out.push(')');
        }
        // An open type has no identity: `Param`, a projection, an inference
        // variable and an unsettled application are all substituted before a body
        // reaches the backend, so one here is a compiler defect, not a program's.
        other => {
            return Err(format!(
                "`TypeId::of` of `{}`, a type whose identity is open here: the instantiation reached the backend unsettled",
                other.name()
            ))
        }
    }
    Ok(())
}

/// The head of an `Adt`: its concrete application's template beside its arguments,
/// or the def itself. A prelude type is spelled by its `BuiltinKind` rather than by
/// its symbol, because a prelude def is this compilation's own (`Vec<T>` and
/// `ManuallyDrop<T>` are spliced per crate) while the kind is the same everywhere.
fn type_id_adt(item: &CodegenItem<'_>, def: DefId, out: &mut String) -> Result<(), String> {
    match (item.instance_template(def), item.instance_types(def)) {
        (Some(template), Some(args)) => {
            out.push_str("inst(");
            type_id_base(item, template, out);
            for arg in args {
                out.push(',');
                type_id_spelling(item, *arg, out)?;
            }
            out.push(')');
        }
        _ => type_id_base(item, def, out),
    }
    Ok(())
}

fn type_id_base(item: &CodegenItem<'_>, def: DefId, out: &mut String) {
    match item.builtin_kind(def) {
        Some(kind) => {
            out.push_str("builtin(");
            out.push_str(&format!("{kind:?}"));
            out.push(')');
        }
        None => {
            out.push_str("def(");
            out.push_str(&item.symbol_at(def));
            out.push(')');
        }
    }
}

fn type_id_pointee(item: &CodegenItem<'_>, row: u32) -> Result<Ty, String> {
    item.pointees
        .get(row as usize)
        .copied()
        .ok_or_else(|| "`TypeId::of` of a pointer with no pointee row: the type and the table disagree".to_owned())
}

fn type_id_elem(item: &CodegenItem<'_>, elem: ElemTy, out: &mut String) -> Result<(), String> {
    match elem {
        ElemTy::Bool => out.push_str("ebool"),
        ElemTy::Char => out.push_str("echar"),
        ElemTy::Int(int) => {
            out.push_str("eint(");
            out.push_str(int.name());
            out.push(')');
        }
        ElemTy::Float(float) => {
            out.push_str("efloat(");
            out.push_str(float.name());
            out.push(')');
        }
        ElemTy::Adt(def) => type_id_adt(item, def, out)?,
        // `()` spells the same word `Ty::Unit` does, so a `*mut ()`'s id is
        // `rawmut(unit)` — its own type, not a second name for the unit value.
        ElemTy::Unit => out.push_str("unit"),
        ElemTy::Str => out.push_str("strref"),
        ElemTy::String => out.push_str("string"),
        ElemTy::Bytes => out.push_str("bytesref"),
        ElemTy::Tuple(row) => type_id_spelling(item, Ty::Tuple(row), out)?,
        // A container held as an element lives in the pointee table, which names
        // its `Ty::Vec`; reading that type back is the same spelling a `Vec<T>`
        // written anywhere else has.
        ElemTy::Vec(row) => {
            let ty = type_id_pointee(item, row)?;
            type_id_spelling(item, ty, out)?;
        }
        // A raw pointer's row is the `Ty::RawPtr` itself, and `TypeId::of` spells
        // it the way every other pointer is spelled.
        ElemTy::RawPtr { pointee, .. } => {
            let ty = type_id_pointee(item, pointee)?;
            type_id_spelling(item, ty, out)?;
        }
        other => {
            return Err(format!(
                "`TypeId::of` of an element `{}` the instantiation reached the backend unsettled",
                other.name()
            ))
        }
    }
    Ok(())
}

/// rustc's `type_name` text for a type the backend has settled, appended to `out`.
///
/// The text is rustc's character for character, because the two places it is read
/// print it: a program that writes `type_name::<T>()`, and `PhantomData<T>`'s
/// derived `{:?}`. rustc's rules are: a primitive is its own name; a lifetime is
/// elided (`&[u8]`, not `&'static [u8]`); a tuple is `(u8, u16)` and a one-tuple
/// `(u8,)`; an array carries its length (`[u8; 4]`); and a *named* type carries the
/// crate and module path resolution gave it (`core::option::Option<u8>`,
/// `alloc::rc::Rc<u8>`), which is why that path is in [`CodegenItem::type_names`]
/// and not spelled here.
///
/// A shape rustc names in a way this build cannot: a closure is
/// `crate::fn_name::{{closure}}`, a function item `crate::fn_name`, a trait object
/// `dyn core::error::Error + Send + Sync`. Each of those is refused rather than
/// approximated, because a `type_name` that reads plausibly and differs from
/// rustc's is a silent wrong string — the failure this facility exists to avoid.
fn type_name_text(item: &CodegenItem<'_>, ty: Ty, out: &mut String) -> Result<(), String> {
    match ty {
        Ty::Unit => out.push_str("()"),
        Ty::Never => out.push('!'),
        Ty::Bool => out.push_str("bool"),
        Ty::Char => out.push_str("char"),
        Ty::Int(int) => out.push_str(int.name()),
        Ty::Float(float) => out.push_str(float.name()),
        Ty::String => out.push_str("alloc::string::String"),
        Ty::Str => out.push_str("&str"),
        Ty::StrMut => out.push_str("&mut str"),
        Ty::StrPointee => out.push_str("str"),
        Ty::Adt(def) => type_name_adt(item, def, out)?,
        // A reference to a named type names the pointee by its def, and a `&mut`
        // differs from a `&` in the word between the sigil and the name.
        Ty::Ref { def, mutable } => {
            out.push_str(if mutable { "&mut " } else { "&" });
            type_name_adt(item, def, out)?;
        }
        Ty::PrimRef { elem, mutable } => {
            out.push_str(if mutable { "&mut " } else { "&" });
            type_name_elem(item, elem, out)?;
        }
        Ty::RawPtr { elem, mutable } => {
            out.push_str(if mutable { "*mut " } else { "*const " });
            type_name_elem(item, elem, out)?;
        }
        // `Option<&T>` and `Option<*const T>` are `Option` with a one-word payload,
        // and rustc spells the option like any other.
        Ty::OptRef { elem, mutable, raw } => {
            out.push_str("core::option::Option<");
            out.push_str(match (raw, mutable) {
                (false, false) => "&",
                (false, true) => "&mut ",
                (true, false) => "*const ",
                (true, true) => "*mut ",
            });
            type_name_elem(item, elem, out)?;
            out.push('>');
        }
        Ty::Array { elem, len } => {
            out.push('[');
            type_name_elem(item, elem, out)?;
            out.push_str(&format!("; {len}]"));
        }
        Ty::Slice { elem, mutable, raw } => {
            out.push_str(match (raw, mutable) {
                (false, false) => "&[",
                (false, true) => "&mut [",
                (true, false) => "*const [",
                (true, true) => "*mut [",
            });
            type_name_elem(item, elem, out)?;
            out.push(']');
        }
        Ty::SlicePointee { elem } => {
            out.push('[');
            type_name_elem(item, elem, out)?;
            out.push(']');
        }
        Ty::Vec { elem } => {
            out.push_str("alloc::vec::Vec<");
            type_name_elem(item, elem, out)?;
            out.push('>');
        }
        // `Option<T>` and `Result<A, B>` are prelude types whose def is this
        // compilation's own, so their rustc names are fixed rather than resolved.
        Ty::Option { elem } => {
            out.push_str("core::option::Option<");
            type_name_elem(item, elem, out)?;
            out.push('>');
        }
        Ty::Tuple(row) => {
            let members = item
                .tuples
                .get(row as usize)
                .ok_or_else(|| "`type_name` of a tuple with no row: the type and the table disagree".to_owned())?;
            out.push('(');
            for (position, member) in members.iter().enumerate() {
                if position > 0 {
                    out.push_str(", ");
                }
                type_name_text(item, *member, out)?;
            }
            // rustc writes a one-tuple with the trailing comma that makes it a
            // tuple, and a two-tuple without one.
            if members.len() == 1 {
                out.push(',');
            }
            out.push(')');
        }
        // A pointer this build carries for a captured place or a container's
        // interior is the `&T` rustc would have written there.
        Ty::Ptr(row) | Ty::RefTo { pointee: row, .. } => {
            let mutable = matches!(ty, Ty::RefTo { mutable: true, .. });
            out.push_str(if mutable { "&mut " } else { "&" });
            let pointee = item
                .pointees
                .get(row as usize)
                .copied()
                .ok_or_else(|| "`type_name` of a pointer with no pointee row: the type and the table disagree".to_owned())?;
            type_name_text(item, pointee, out)?;
        }
        Ty::Box(row) | Ty::BoxUnsized(row) => {
            out.push_str("alloc::boxed::Box<");
            let pointee = item
                .pointees
                .get(row as usize)
                .copied()
                .ok_or_else(|| "`type_name` of a box with no pointee row: the type and the table disagree".to_owned())?;
            type_name_text(item, pointee, out)?;
            out.push('>');
        }
        Ty::BoxSlice { elem } => {
            out.push_str("alloc::boxed::Box<[");
            type_name_elem(item, elem, out)?;
            out.push_str("]>");
        }
        Ty::BoxStr => out.push_str("alloc::boxed::Box<str>"),
        // `fn(A, B) -> C` is the signature itself, and rustc drops the arrow when
        // the return type is the unit — the same rule the derive's own spelling
        // follows for a `PhantomData<fn(..)>` field.
        Ty::FnPtr(row) => {
            let sig = item
                .fn_ptrs
                .get(row as usize)
                .ok_or_else(|| "`type_name` of a function pointer with no signature: the type and the table disagree".to_owned())?;
            out.push_str(if sig.unsafety { "unsafe fn(" } else { "fn(" });
            for (position, param) in sig.params.iter().enumerate() {
                if position > 0 {
                    out.push_str(", ");
                }
                type_name_text(item, *param, out)?;
            }
            out.push(')');
            if sig.ret != Ty::Unit {
                out.push_str(" -> ");
                type_name_text(item, sig.ret, out)?;
            }
        }
        // rustc names each of these by something this build has no spelling for: a
        // closure is `crate::fn_name::{{closure}}`, a function item
        // `crate::fn_name`, a trait object `dyn core::error::Error + Send + Sync`.
        // The refusal names the *class* rather than the type, because the type has
        // no spelling here — printing one would be the defect.
        other => {
            let class = match other {
                Ty::Closure(_) => "a closure",
                Ty::FnItem(_) => "a function item",
                Ty::Dyn { .. } | Ty::DynPointee { .. } => "a trait object",
                Ty::Param(_) | Ty::ParamRef { .. } | Ty::GenVar(_) | Ty::GenRef { .. } => "a type parameter",
                Ty::App(_) | Ty::AppRef { .. } | Ty::Assoc(_) | Ty::AssocRef { .. } => "a type whose arguments are still open",
                Ty::ArrayParam { .. } | Ty::ConstParam(_) => "a const parameter",
                Ty::Opaque(_) => "an `impl Trait` return type",
                _ => "a shape this build does not name",
            };
            return Err(format!(
                "{CODEGEN_REFUSAL}`type_name` of {class}: rustc names one by a path this build does not spell, and a name that read plausibly and differed from rustc's would be a silent wrong string"
            ));
        }
    }
    Ok(())
}

/// One named type's `type_name`: its path, then the arguments an instantiation
/// supplied. A generic application's arguments are read from the clone's row, so
/// `Wrapper<u8>` and `Wrapper<u64>` are one path and two texts.
fn type_name_adt(item: &CodegenItem<'_>, def: DefId, out: &mut String) -> Result<(), String> {
    match (item.instance_template(def), item.instance_types(def)) {
        (Some(template), Some(args)) => {
            type_name_base(item, template, out)?;
            out.push('<');
            for (position, arg) in args.iter().enumerate() {
                if position > 0 {
                    out.push_str(", ");
                }
                type_name_text(item, *arg, out)?;
            }
            out.push('>');
        }
        _ => type_name_base(item, def, out)?,
    }
    Ok(())
}

/// A def's crate-qualified path, from the table the driver resolved. A def with no
/// row is refused rather than named by its own bare name: `Option` where rustc
/// writes `core::option::Option` is the silent wrong string this whole facility
/// exists to avoid.
fn type_name_base(item: &CodegenItem<'_>, def: DefId, out: &mut String) -> Result<(), String> {
    let Some(path) = item.type_names.get(def) else {
        return Err(format!(
            "`type_name` of `{}`: no crate-qualified path was resolved for it, and rustc's `type_name` writes one",
            item.symbol_at(def)
        ));
    };
    out.push_str(path);
    Ok(())
}

/// One element's `type_name`, by the type the element row names.
fn type_name_elem(item: &CodegenItem<'_>, elem: ElemTy, out: &mut String) -> Result<(), String> {
    match elem {
        // A container or pointer element is a type of its own in the pointee
        // table, and its text is the text that type has anywhere else.
        ElemTy::Vec(row) | ElemTy::Option(row) | ElemTy::Array(row) | ElemTy::RefTo(row) | ElemTy::RawPtr { pointee: row, .. } => {
            let ty = item
                .pointees
                .get(row as usize)
                .copied()
                .ok_or_else(|| "`type_name` of an element with no row: the type and the table disagree".to_owned())?;
            type_name_text(item, ty, out)
        }
        ElemTy::Adt(def) => type_name_adt(item, def, out),
        ElemTy::Unit => {
            out.push_str("()");
            Ok(())
        }
        ElemTy::Str => {
            out.push_str("&str");
            Ok(())
        }
        ElemTy::String => {
            out.push_str("alloc::string::String");
            Ok(())
        }
        ElemTy::Tuple(row) => type_name_text(item, Ty::Tuple(row), out),
        other => type_name_text(item, elem_ty(item, other), out),
    }
}

fn intrinsic_call(
    item: &CodegenItem<'_>,
    name: &str,
    def: DefId,
    args: &[Operand],
    dest: Local,
    temps: &mut TempCounter,
    ir: &mut String,
    glues: &mut Glues,
    const_globals: &mut Vec<Vec<u8>>,
) -> Result<(), String> {
    let sig = item.sig(def).cloned();
    let param = |index: usize| -> Ty { sig.as_ref().and_then(|sig| sig.params.get(index).copied()).unwrap_or(Ty::Unit) };
    let argument = |index: usize, temps: &mut TempCounter, ir: &mut String| -> Result<(String, Ty), String> {
        match args.get(index) {
            Some(operand) => value_of(item, operand, temps, ir),
            None => Err(format!("`{name}` was called with {} arguments and needs {index}", args.len())),
        }
    };
    // A label of its own for a branch an intrinsic needs. The MIR blocks are named
    // `b{n}`, so a prefixed counter cannot collide with one.
    let label = |temps: &mut TempCounter| -> String { format!("k{}", temps.next()) };
    let store_result = |ir: &mut String, ty: &str, value: &str| {
        { crate::text::w(format_args!("  store {} {}, ptr %l{}\n", ty, value, dest.0), ir); };
    };
    match name {
        // `Cow::clone(&cow)`: the borrowed variant copies its two words, the owned
        // one copies its bytes. `Clone for Cow` is declared generically — a concrete
        // `Cow<'a, str>` cannot appear in an impl header, the unsized-in-signature
        // wall — so the body is a leaf over the enum's tag. A kernel body rather
        // than a pattern for the same reason: `match self` binds a payload through
        // a reference, which this build refuses.
        "__busty_cow_clone" => {
            let (pointer, _) = argument(0, temps, ir)?;
            let ret_ty = sig.as_ref().map(|sig| sig.ret).unwrap_or(Ty::Unit);
            let Ty::Adt(ret_def) = ret_ty else {
                return Err("`Cow::clone` over a return type that is not a `Cow`".to_owned());
            };
            let Some(layout) = item.layout(ret_def).cloned() else {
                return Err("no layout for the `Cow` `clone` returns".to_owned());
            };
            let adt_ty = item.llvm(ret_ty);
            // The two *write* indices, which only this arm needs: everything it
            // reads — which variant is which, and how the tag is compared — comes
            // from `cow_halves`, so the convention lives in one place.
            let borrowed_at = layout
                .llvm_index(0, 0, item.layouts, item.tuples, item.pointees)
                .ok_or_else(|| "the `Cow` layout has no borrowed half".to_string())?;
            let owned_at = layout
                .llvm_index(1, 0, item.layouts, item.tuples, item.pointees)
                .ok_or_else(|| "the `Cow` layout has no owned half".to_string())?;
            let value = temps.next();
            { crate::text::w(format_args!("  %{} = load {}, ptr {}\n", value, adt_ty, pointer), ir); };
            let (borrowed, owned, owned_flag) = cow_halves(item, ret_ty, &format!("%{value}"), temps, ir)?;
            let (copy_lbl, owned_lbl, empty_lbl, copy_owned_lbl, done_lbl) =
                (label(temps), label(temps), label(temps), label(temps), label(temps));
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", owned_flag, owned_lbl, copy_lbl), ir); };
            { crate::text::w(format_args!("{}:\n", copy_lbl), ir); };
            let kept = temps.next();
            { crate::text::w(format_args!("  %{} = insertvalue {} undef, i32 0, 0\n", kept, adt_ty), ir); };
            let kept2 = temps.next();
            crate::text::w(format_args!("  %{kept2} = insertvalue {adt_ty} %{kept}, {{ ptr, i64 }} %{borrowed}, {borrowed_at}\n"), ir);
            { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", adt_ty, kept2, dest.0), ir); };
            { crate::text::w(format_args!("  br label %{}\n", done_lbl), ir); };
            { crate::text::w(format_args!("{}:\n", owned_lbl), ir); };
            let data = temps.next();
            crate::text::w(format_args!("  %{data} = extractvalue {{ ptr, i64, i64 }} %{owned}, 0\n"), ir);
            let len = temps.next();
            crate::text::w(format_args!("  %{len} = extractvalue {{ ptr, i64, i64 }} %{owned}, 1\n"), ir);
            let empty = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i64 %{}, 0\n", empty, len), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", empty, empty_lbl, copy_owned_lbl), ir); };
            // An empty owned half is three zero words — the value `String::new`
            // writes — so it clones without a buffer to copy.
            { crate::text::w(format_args!("{}:\n", empty_lbl), ir); };
            let blank = temps.next();
            { crate::text::w(format_args!("  %{} = insertvalue {} undef, i32 1, 0\n", blank, adt_ty), ir); };
            let blank2 = temps.next();
            crate::text::w(format_args!("  %{blank2} = insertvalue {adt_ty} %{blank}, {{ ptr, i64, i64 }} zeroinitializer, {owned_at}\n"), ir);
            { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", adt_ty, blank2, dest.0), ir); };
            { crate::text::w(format_args!("  br label %{}\n", done_lbl), ir); };
            { crate::text::w(format_args!("{}:\n", copy_owned_lbl), ir); };
            let buffer = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 noundef %{})\n", buffer, len), ir); };
            checked_allocation(&format!("%{buffer}"), temps, ir);
            { crate::text::w(format_args!("  call void @llvm.memcpy.p0.p0.i64(ptr %{}, ptr %{}, i64 %{}, i1 false)\n", buffer, data, len), ir); };
            let one = temps.next();
            crate::text::w(format_args!("  %{one} = insertvalue {{ ptr, i64, i64 }} undef, ptr %{buffer}, 0\n"), ir);
            let two = temps.next();
            crate::text::w(format_args!("  %{two} = insertvalue {{ ptr, i64, i64 }} %{one}, i64 %{len}, 1\n"), ir);
            let three = temps.next();
            crate::text::w(format_args!("  %{three} = insertvalue {{ ptr, i64, i64 }} %{two}, i64 %{len}, 2\n"), ir);
            let whole = temps.next();
            { crate::text::w(format_args!("  %{} = insertvalue {} undef, i32 1, 0\n", whole, adt_ty), ir); };
            let whole2 = temps.next();
            crate::text::w(format_args!("  %{whole2} = insertvalue {adt_ty} %{whole}, {{ ptr, i64, i64 }} %{three}, {owned_at}\n"), ir);
            { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", adt_ty, whole2, dest.0), ir); };
            { crate::text::w(format_args!("  br label %{}\n", done_lbl), ir); };
            { crate::text::w(format_args!("{}:\n", done_lbl), ir); };
        }
        // The widths below eight bytes (`AtomicU8`/`I8`, `U16`/`I16`, `U32`/`I32`):
        // the same five operations the eight-byte family lowers, at the width's own
        // LLVM type and alignment. The alignment is not decoration — an `i32` atomic
        // at `align 8` is text LLVM's verifier rejects, and rustc lays these types
        // out at 1, 2 and 4 — and the width is the type's, not a machine word's, so
        // a `load` of an `AtomicU16` moves two bytes.
        other if sub_word_atomic(other).is_some() => {
            let (operation, llvm, align) = sub_word_atomic(other).unwrap_or(("", "i8", 1));
            let (pointer, _) = argument(0, temps, ir)?;
            match operation {
                "load" => {
                    let value = temps.next();
                    { crate::text::w(format_args!("  %{} = load atomic {}, ptr {} seq_cst, align {}\n", value, llvm, pointer, align), ir); };
                    store_result(ir, llvm, &irwrite::ssa(&value));
                }
                "store" => {
                    let (value, _) = argument(1, temps, ir)?;
                    { crate::text::w(format_args!("  store atomic {} {}, ptr {} seq_cst, align {}\n", llvm, value, pointer, align), ir); };
                }
                "add" | "sub" => {
                    let (value, _) = argument(1, temps, ir)?;
                    let previous = temps.next();
                    { crate::text::w(format_args!("  %{} = atomicrmw {} ptr {}, {} {} seq_cst\n", previous, operation, pointer, llvm, value), ir); };
                    store_result(ir, llvm, &irwrite::ssa(&previous));
                }
                _ => {
                    let (current, _) = argument(1, temps, ir)?;
                    let (new, _) = argument(2, temps, ir)?;
                    let pair = temps.next();
                    let observed = temps.next();
                    { crate::text::w(format_args!("  %{} = cmpxchg ptr {}, {} {}, {} {} seq_cst seq_cst\n", pair, pointer, llvm, current, llvm, new), ir); };
                    { crate::text::w(format_args!("  %{} = extractvalue {{ {}, i1 }} %{}, 0\n", observed, llvm, pair), ir); };
                    store_result(ir, llvm, &irwrite::ssa(&observed));
                }
            }
        }
        "__busty_atomic_load_usize" | "__busty_atomic_load_u64" | "__busty_atomic_load_isize" | "__busty_atomic_load_i64" => {
            let (pointer, _) = argument(0, temps, ir)?;
            let value = temps.next();
            { crate::text::w(format_args!("  %{} = load atomic i64, ptr {} seq_cst, align 8\n", value, pointer), ir); };
            store_result(ir, "i64", &irwrite::ssa(&value));
        }
        "__busty_atomic_store_usize" | "__busty_atomic_store_u64" | "__busty_atomic_store_isize" | "__busty_atomic_store_i64" => {
            let (pointer, _) = argument(0, temps, ir)?;
            let (value, _) = argument(1, temps, ir)?;
            { crate::text::w(format_args!("  store atomic i64 {}, ptr {} seq_cst, align 8\n", value, pointer), ir); };
        }
        "__busty_atomic_sub_usize"
        | "__busty_atomic_sub_u64"
        | "__busty_atomic_sub_isize"
        | "__busty_atomic_sub_i64" => {
            let (pointer, _) = argument(0, temps, ir)?;
            let (value, _) = argument(1, temps, ir)?;
            let previous = temps.next();
            { crate::text::w(format_args!("  %{} = atomicrmw sub ptr {}, i64 {} seq_cst\n", previous, pointer, value), ir); };
            store_result(ir, "i64", &irwrite::ssa(&previous));
        }
        "__busty_atomic_add_usize" | "__busty_atomic_add_u64" | "__busty_atomic_add_isize" | "__busty_atomic_add_i64" => {
            let (pointer, _) = argument(0, temps, ir)?;
            let (value, _) = argument(1, temps, ir)?;
            let previous = temps.next();
            { crate::text::w(format_args!("  %{} = atomicrmw add ptr {}, i64 {} seq_cst\n", previous, pointer, value), ir); };
            store_result(ir, "i64", &irwrite::ssa(&previous));
        }
        "__busty_atomic_compare_exchange_usize" | "__busty_atomic_compare_exchange_u64" | "__busty_atomic_compare_exchange_isize" | "__busty_atomic_compare_exchange_i64" => {
            let (pointer, _) = argument(0, temps, ir)?;
            let (current, _) = argument(1, temps, ir)?;
            let (new, _) = argument(2, temps, ir)?;
            let pair = temps.next();
            let observed = temps.next();
            { crate::text::w(format_args!("  %{} = cmpxchg ptr {}, i64 {}, i64 {} seq_cst seq_cst\n", pair, pointer, current, new), ir); };
            crate::text::w(format_args!("  %{observed} = extractvalue {{ i64, i1 }} %{pair}, 0\n"), ir);
            store_result(ir, "i64", &irwrite::ssa(&observed));
        }
        // A `bool` lives in one byte. The atomic instruction works on that byte and
        // the value is widened and narrowed around it: an `i1` is not an operand
        // LLVM lets an atomic touch.
        "__busty_atomic_load_bool" => {
            let (pointer, _) = argument(0, temps, ir)?;
            let byte = temps.next();
            let value = temps.next();
            { crate::text::w(format_args!("  %{} = load atomic i8, ptr {} seq_cst, align 1\n", byte, pointer), ir); };
            { crate::text::w(format_args!("  %{} = trunc i8 %{} to i1\n", value, byte), ir); };
            store_result(ir, "i1", &irwrite::ssa(&value));
        }
        "__busty_atomic_store_bool" => {
            let (pointer, _) = argument(0, temps, ir)?;
            let (value, _) = argument(1, temps, ir)?;
            let byte = temps.next();
            { crate::text::w(format_args!("  %{} = zext i1 {} to i8\n", byte, value), ir); };
            { crate::text::w(format_args!("  store atomic i8 %{}, ptr {} seq_cst, align 1\n", byte, pointer), ir); };
        }
        "__busty_atomic_compare_exchange_bool" => {
            let (pointer, _) = argument(0, temps, ir)?;
            let (current, _) = argument(1, temps, ir)?;
            let (new, _) = argument(2, temps, ir)?;
            let wanted = temps.next();
            let replacement = temps.next();
            let pair = temps.next();
            let observed = temps.next();
            let value = temps.next();
            { crate::text::w(format_args!("  %{} = zext i1 {} to i8\n", wanted, current), ir); };
            { crate::text::w(format_args!("  %{} = zext i1 {} to i8\n", replacement, new), ir); };
            { crate::text::w(format_args!("  %{} = cmpxchg ptr {}, i8 %{}, i8 %{} seq_cst seq_cst\n", pair, pointer, wanted, replacement), ir); };
            crate::text::w(format_args!("  %{observed} = extractvalue {{ i8, i1 }} %{pair}, 0\n"), ir);
            { crate::text::w(format_args!("  %{} = trunc i8 %{} to i1\n", value, observed), ir); };
            store_result(ir, "i1", &irwrite::ssa(&value));
        }
        // `AtomicPtr<T>`: one pointer, so every operation is the eight-byte
        // family's at `ptr`. The `store` is an `atomicrmw xchg` rather than a
        // `store atomic` because the native backend lowers a `store atomic` as a
        // plain `mov` — atomic, and a release store, but not the `seq_cst` store
        // the ordering argument asks for — while `xchg` carries the lock prefix
        // that makes the write sequentially consistent. A pointer's address is
        // the value; nothing here reads through it.
        "__busty_atomic_load_ptr" => {
            let (pointer, _) = argument(0, temps, ir)?;
            let value = temps.next();
            { crate::text::w(format_args!("  %{} = load atomic ptr, ptr {} seq_cst, align 8\n", value, pointer), ir); };
            store_result(ir, "ptr", &irwrite::ssa(&value));
        }
        "__busty_atomic_store_ptr" => {
            let (pointer, _) = argument(0, temps, ir)?;
            let (value, _) = argument(1, temps, ir)?;
            let previous = temps.next();
            { crate::text::w(format_args!("  %{} = atomicrmw xchg ptr {}, ptr {} seq_cst\n", previous, pointer, value), ir); };
        }
        "__busty_atomic_swap_ptr" => {
            let (pointer, _) = argument(0, temps, ir)?;
            let (value, _) = argument(1, temps, ir)?;
            let previous = temps.next();
            { crate::text::w(format_args!("  %{} = atomicrmw xchg ptr {}, ptr {} seq_cst\n", previous, pointer, value), ir); };
            store_result(ir, "ptr", &irwrite::ssa(&previous));
        }
        "__busty_atomic_compare_exchange_ptr" => {
            let (pointer, _) = argument(0, temps, ir)?;
            let (current, _) = argument(1, temps, ir)?;
            let (new, _) = argument(2, temps, ir)?;
            let pair = temps.next();
            let observed = temps.next();
            { crate::text::w(format_args!("  %{} = cmpxchg ptr {}, ptr {}, ptr {} seq_cst seq_cst\n", pair, pointer, current, new), ir); };
            crate::text::w(format_args!("  %{observed} = extractvalue {{ ptr, i1 }} %{pair}, 0\n"), ir);
            store_result(ir, "ptr", &irwrite::ssa(&observed));
        }
        // An `Arc` is the same block an `Rc` is: `{ value: T, strong: i64, weak:
        // i64 }`, which is what makes it one word wherever it is held and what
        // lets a `Weak` outlive the last `Arc` without the value's memory going
        // back — the weak count is the implicit handle every strong handle owns,
        // so a `downgrade` is one word on a block already there.
        "__busty_arc_new" => {
            let value_ty = param(0);
            let (value, _) = argument(0, temps, ir)?;
            let block = temps.next();
            let arc = temps.next();
            let arc_ty = item.llvm(item.mir.ret);
            // The value first, so that `*arc` is one load: an `Arc`'s word is the
            // block's address, and the strong count sits after the value at a
            // multiple of eight.
            let (count_at, weak_at) = refcount_offsets(item, value_ty);
            let bytes = (weak_at + 8).next_multiple_of(align_of(item, value_ty).max(8));
            { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 {})\n", block, bytes), ir); };
            // A zero-sized payload has no LLVM type and no bytes to write, so the
            // block is the counts (or the word) alone: `store void 0` is a module
            // `llc` refuses — "void type only allowed for function results" — and
            // the block rustc makes for a `()`-shaped value is that same block with
            // nothing in it.
            if let Some((text, align)) = sized_llvm(item, value_ty) {
                { crate::text::w(format_args!("  store {} {}, ptr %{}, align {}\n", text, value, block, align), ir); };
            }
            let count = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", count, block, count_at), ir); };
            { crate::text::w(format_args!("  store i64 1, ptr %{}, align 8\n", count), ir); };
            let weak = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", weak, block, weak_at), ir); };
            { crate::text::w(format_args!("  store i64 1, ptr %{}, align 8\n", weak), ir); };
            { crate::text::w(format_args!("  %{} = insertvalue {} undef, ptr %{}, 0\n", arc, arc_ty, block), ir); };
            store_result(ir, &arc_ty, &irwrite::ssa(&arc));
        }
        "__busty_arc_clone" => {
            let (this, this_ty) = argument(0, temps, ir)?;
            let value_ty = arc_value_ty(item, this_ty);
            let arc_ty = item.llvm(item.mir.ret);
            let (count_at, _) = count_offsets(item, value_ty, &this, temps, ir);
            let block = temps.next();
            let count = temps.next();
            irwrite::load_ty(ir, &block, "ptr", &this);
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", count, block, count_at), ir); };
            { crate::text::w(format_args!("  atomicrmw add ptr %{}, i64 1 seq_cst\n", count), ir); };
            let arc = handle_value(&arc_ty, &irwrite::ssa(&block), value_ty, &this, temps, ir);
            store_result(ir, &arc_ty, &irwrite::ssa(&arc));
        }
        "__busty_arc_strong_count" => {
            let (this, this_ty) = argument(0, temps, ir)?;
            let block = temps.next();
            let slot = temps.next();
            let count = temps.next();
            let (count_at, _) = count_offsets(item, arc_value_ty(item, this_ty), &this, temps, ir);
            irwrite::load_ty(ir, &block, "ptr", &this);
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", slot, block, count_at), ir); };
            { crate::text::w(format_args!("  %{} = load atomic i64, ptr %{} seq_cst, align 8\n", count, slot), ir); };
            store_result(ir, "i64", &irwrite::ssa(&count));
        }
        "__busty_arc_ptr_eq" => {
            let (left, _) = argument(0, temps, ir)?;
            let (right, _) = argument(1, temps, ir)?;
            let a = temps.next();
            let b = temps.next();
            let same = temps.next();
            irwrite::load_ty(ir, &a, "ptr", &left);
            irwrite::load_ty(ir, &b, "ptr", &right);
            { crate::text::w(format_args!("  %{} = icmp eq ptr %{}, %{}\n", same, a, b), ir); };
            store_result(ir, "i1", &irwrite::ssa(&same));
        }
        // An `Rc` is the same block shape as an `Arc` with a weak count beside the
        // strong one: `{ value: T, strong: i64, weak: i64 }`. The counts are plain
        // integers because an `Rc` is not `Sync`, and the value's own glue runs
        // when the last strong handle goes (`emit_refcount_release`).
        "__busty_rc_new" => {
            let value_ty = param(0);
            let (value, _) = argument(0, temps, ir)?;
            let rc_ty = item.llvm(item.mir.ret);
            let (strong_at, weak_at) = refcount_offsets(item, value_ty);
            let bytes = (weak_at + 8).next_multiple_of(align_of(item, value_ty).max(8));
            let block = temps.next();
            let rc = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 {})\n", block, bytes), ir); };
            if let Some((text, align)) = sized_llvm(item, value_ty) {
                { crate::text::w(format_args!("  store {} {}, ptr %{}, align {}\n", text, value, block, align), ir); };
            }
            let strong = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", strong, block, strong_at), ir); };
            { crate::text::w(format_args!("  store i64 1, ptr %{}, align 8\n", strong), ir); };
            let weak = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", weak, block, weak_at), ir); };
            { crate::text::w(format_args!("  store i64 1, ptr %{}, align 8\n", weak), ir); };
            { crate::text::w(format_args!("  %{} = insertvalue {} undef, ptr %{}, 0\n", rc, rc_ty, block), ir); };
            store_result(ir, &rc_ty, &irwrite::ssa(&rc));
        }
        "__busty_rc_clone" => {
            let (this, this_ty) = argument(0, temps, ir)?;
            let value_ty = arc_value_ty(item, this_ty);
            let rc_ty = item.llvm(item.mir.ret);
            let (strong_at, _) = count_offsets(item, value_ty, &this, temps, ir);
            let block = temps.next();
            let slot = temps.next();
            let previous = temps.next();
            let next = temps.next();
            let rc = temps.next();
            irwrite::load_ty(ir, &block, "ptr", &this);
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", slot, block, strong_at), ir); };
            irwrite::load_ty(ir, &previous, "i64", &irwrite::ssa(&slot));
            { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", next, previous), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}, align 8\n", next, slot), ir); };
            let rc = handle_value(&rc_ty, &irwrite::ssa(&block), value_ty, &this, temps, ir);
            store_result(ir, &rc_ty, &irwrite::ssa(&rc));
        }
        "__busty_rc_strong_count" | "__busty_weak_strong_count" => {
            let (this, this_ty) = argument(0, temps, ir)?;
            let value_ty = arc_value_ty(item, this_ty);
            let block = temps.next();
            irwrite::load_ty(ir, &block, "ptr", &this);
            // The count's address is computed where the block is known to be a
            // block: a `Weak::new` has no table word for a `dyn` payload to read
            // its size from, so computing it before the null test would load one.
            let count_slot = |temps: &mut TempCounter, ir: &mut String| -> String {
                let (strong_at, _) = count_offsets(item, value_ty, &this, temps, ir);
                let count = temps.next();
                { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", count, block, strong_at), ir); };
                count
            };
            if name == "__busty_weak_strong_count" {
                // A `Weak::new` holds no block and no count.
                let zero = temps.label();
                let load = temps.label();
                let done = temps.label();
                let nil = temps.next();
                { crate::text::w(format_args!("  %{} = icmp eq ptr %{}, null\n", nil, block), ir); };
                { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", nil, zero, load), ir); };
                { crate::text::w(format_args!("{}:\n", zero), ir); };
                { crate::text::w(format_args!("  store i64 0, ptr %l{}\n", dest.0), ir); };
                { crate::text::w(format_args!("  br label %{}\n", done), ir); };
                { crate::text::w(format_args!("{}:\n", load), ir); };
                let count = count_slot(temps, ir);
                let value = temps.next();
                irwrite::load_ty(ir, &value, "i64", &irwrite::ssa(&count));
                { crate::text::w(format_args!("  store i64 %{}, ptr %l{}\n", value, dest.0), ir); };
                { crate::text::w(format_args!("  br label %{}\n", done), ir); };
                { crate::text::w(format_args!("{}:\n", done), ir); };
            } else {
                let count = count_slot(temps, ir);
                let value = temps.next();
                irwrite::load_ty(ir, &value, "i64", &irwrite::ssa(&count));
                store_result(ir, "i64", &irwrite::ssa(&value));
            }
        }
        // `weak_count` is rustc's: the weak handles *besides* the implicit one
        // every strong handle owns, and zero once no strong handle is left —
        // `Rc::weak_count` and `Weak::weak_count` both report that.
        "__busty_rc_weak_count" | "__busty_arc_weak_count" | "__busty_weak_weak_count" => {
            let (this, this_ty) = argument(0, temps, ir)?;
            let value_ty = arc_value_ty(item, this_ty);
            let block = temps.next();
            irwrite::load_ty(ir, &block, "ptr", &this);
            let zero = temps.next();
            let count = temps.label();
            let done = temps.label();
            let nil = temps.next();
            if name == "__busty_weak_weak_count" {
                { crate::text::w(format_args!("  %{} = icmp eq ptr %{}, null\n", nil, block), ir); };
                { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}_live\n", nil, count, count), ir); };
                { crate::text::w(format_args!("{}_live:\n", count), ir); };
            }
            let (strong_at, weak_at) = count_offsets(item, value_ty, &this, temps, ir);
            let strong_slot = temps.next();
            let strong = temps.next();
            let weak_slot = temps.next();
            let previous = temps.next();
            let next = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", strong_slot, block, strong_at), ir); };
            irwrite::load_ty(ir, &strong, "i64", &irwrite::ssa(&strong_slot));
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", weak_slot, block, weak_at), ir); };
            irwrite::load_ty(ir, &previous, "i64", &irwrite::ssa(&weak_slot));
            { crate::text::w(format_args!("  %{} = sub i64 %{}, 1\n", next, previous), ir); };
            { crate::text::w(format_args!("  %{} = icmp eq i64 %{}, 0\n", zero, strong), ir); };
            let selected = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, i64 0, i64 %{}\n", selected, zero, next), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %l{}\n", selected, dest.0), ir); };
            if name == "__busty_weak_weak_count" {
                { crate::text::w(format_args!("  br label %{}\n", done), ir); };
                { crate::text::w(format_args!("{}:\n", count), ir); };
                { crate::text::w(format_args!("  store i64 0, ptr %l{}\n", dest.0), ir); };
                { crate::text::w(format_args!("  br label %{}\n", done), ir); };
                { crate::text::w(format_args!("{}:\n", done), ir); };
            }
        }
        "__busty_rc_downgrade" | "__busty_arc_downgrade" => {
            let (this, this_ty) = argument(0, temps, ir)?;
            let value_ty = arc_value_ty(item, this_ty);
            let weak_ty = item.llvm(item.mir.ret);
            let (_, weak_at) = count_offsets(item, value_ty, &this, temps, ir);
            let block = temps.next();
            let slot = temps.next();
            let previous = temps.next();
            let next = temps.next();
            irwrite::load_ty(ir, &block, "ptr", &this);
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", slot, block, weak_at), ir); };
            if name == "__busty_arc_downgrade" {
                // An `Arc` is `Sync`: a `downgrade` on one thread may race the last
                // `drop` on another, and the count that decides the free is that word.
                { crate::text::w(format_args!("  atomicrmw add ptr %{}, i64 1 seq_cst\n", slot), ir); };
            } else {
                irwrite::load_ty(ir, &previous, "i64", &irwrite::ssa(&slot));
                { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", next, previous), ir); };
                { crate::text::w(format_args!("  store i64 %{}, ptr %{}, align 8\n", next, slot), ir); };
            }
            let weak = handle_value(&weak_ty, &irwrite::ssa(&block), value_ty, &this, temps, ir);
            store_result(ir, &weak_ty, &irwrite::ssa(&weak));
        }
        "__busty_rc_ptr_eq" => {
            let (left, _) = argument(0, temps, ir)?;
            let (right, _) = argument(1, temps, ir)?;
            let a = temps.next();
            let b = temps.next();
            let same = temps.next();
            irwrite::load_ty(ir, &a, "ptr", &left);
            irwrite::load_ty(ir, &b, "ptr", &right);
            { crate::text::w(format_args!("  %{} = icmp eq ptr %{}, %{}\n", same, a, b), ir); };
            store_result(ir, "i1", &irwrite::ssa(&same));
        }
        "__busty_weak_new" => {
            let weak_ty = item.llvm(item.mir.ret);
            let weak = temps.next();
            { crate::text::w(format_args!("  %{} = insertvalue {} undef, ptr null, 0\n", weak, weak_ty), ir); };
            store_result(ir, &weak_ty, &irwrite::ssa(&weak));
        }
        // `Weak::upgrade`: `Some` only while some strong handle is alive, and the
        // count it takes is the one the answer holds. A dead block (a null
        // `Weak::new`) and a zero strong count are both `None`, which is rustc's
        // answer — the block outlives the value, so the test is on the count and
        // not on the allocation.
        // `Weak::upgrade`: `Some` only while some strong handle is alive, and the
        // count it takes is the one the answer holds. A dead block (a null
        // `Weak::new`) and a zero strong count are both `None`, which is rustc's
        // answer — the block outlives the value, so the test is on the count.
        "__busty_weak_upgrade" => {
            let (this, this_ty) = argument(0, temps, ir)?;
            let value_ty = arc_value_ty(item, this_ty);
            let parts = option_parts(item, "Weak::upgrade")?;
            let option_ty = parts.ty.clone();
            let block = temps.next();
            irwrite::load_ty(ir, &block, "ptr", &this);
            let none = temps.label();
            let check = temps.label();
            let some_label = temps.label();
            let done = temps.label();
            let nil = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq ptr %{}, null\n", nil, block), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", nil, none, check), ir); };
            { crate::text::w(format_args!("{}:\n", check), ir); };
            // A `Weak::new` has no table word, so the count's address is computed
            // past the null test: a `dyn` payload's size is only in the table.
            let (strong_at, _) = count_offsets(item, value_ty, &this, temps, ir);
            let count = temps.next();
            let strong = temps.next();
            let zero = temps.next();
            let deader = temps.label();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", count, block, strong_at), ir); };
            // The count is taken before it is compared: an `Arc`'s block can be
            // released on another thread between a read and a write, so the
            // increment *is* the claim and a zero it observed means the claim lost.
            // A lost claim puts the count back, so the block still frees.
            { crate::text::w(format_args!("  %{} = atomicrmw add ptr %{}, i64 1 seq_cst\n", strong, count), ir); };
            { crate::text::w(format_args!("  %{} = icmp eq i64 %{}, 0\n", zero, strong), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", zero, deader, some_label), ir); };
            { crate::text::w(format_args!("{}:\n", deader), ir); };
            { crate::text::w(format_args!("  atomicrmw sub ptr %{}, i64 1 seq_cst\n", count), ir); };
            { crate::text::w(format_args!("  br label %{}\n", none), ir); };
            { crate::text::w(format_args!("{}:\n", some_label), ir); };
            let rc = handle_value(&parts.member, &irwrite::ssa(&block), value_ty, &this, temps, ir);
            let value = option_build(item, ir, temps, &parts, Some(&irwrite::ssa(&rc)));
            { crate::text::w(format_args!("  store {} {}, ptr %l{}\n", option_ty, value, dest.0), ir); };
            { crate::text::w(format_args!("  br label %{}\n", done), ir); };
            { crate::text::w(format_args!("{}:\n", none), ir); };
            let empty = option_build(item, ir, temps, &parts, None);
            { crate::text::w(format_args!("  store {} {}, ptr %l{}\n", option_ty, empty, dest.0), ir); };
            { crate::text::w(format_args!("  br label %{}\n", done), ir); };
            { crate::text::w(format_args!("{}:\n", done), ir); };
        }
        // The unique-handle test behind `Rc::get_mut` and `Arc::get_mut`: the value's
        // address, and only while this is the only strong handle *and* no `Weak`
        // besides the implicit one is alive — rustc's rule, because a live `Weak`
        // could upgrade and observe the write the borrow authorizes. One word
        // compares both counts, and nothing moves, so a lost test leaves the block
        // exactly as it was.
        "__busty_rc_get_mut" | "__busty_arc_get_mut" => {
            let (this, this_ty) = argument(0, temps, ir)?;
            let value_ty = arc_value_ty(item, this_ty);
            let (strong_at, weak_at) = count_offsets(item, value_ty, &this, temps, ir);
            let parts = option_parts(item, name)?;
            let option_ty = parts.ty.clone();
            let block = temps.next();
            let strong_slot = temps.next();
            let weak_slot = temps.next();
            let strong = temps.next();
            let weak = temps.next();
            let one_strong = temps.next();
            let one_weak = temps.next();
            let unique = temps.next();
            let some_label = temps.label();
            let none = temps.label();
            let done = temps.label();
            { crate::text::w(format_args!("  %{} = load ptr, ptr {}\n", block, this), ir); };
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", strong_slot, block, strong_at), ir); };
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", weak_slot, block, weak_at), ir); };
            { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", strong, strong_slot), ir); };
            { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", weak, weak_slot), ir); };
            { crate::text::w(format_args!("  %{} = icmp eq i64 %{}, 1\n", one_strong, strong), ir); };
            { crate::text::w(format_args!("  %{} = icmp eq i64 %{}, 1\n", one_weak, weak), ir); };
            { crate::text::w(format_args!("  %{} = and i1 %{}, %{}\n", unique, one_strong, one_weak), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", unique, some_label, none), ir); };
            { crate::text::w(format_args!("{}:\n", some_label), ir); };
            let value = option_build(item, ir, temps, &parts, Some(&irwrite::ssa(&block)));
            { crate::text::w(format_args!("  store {} {}, ptr %l{}\n", option_ty, value, dest.0), ir); };
            { crate::text::w(format_args!("  br label %{}\n", done), ir); };
            { crate::text::w(format_args!("{}:\n", none), ir); };
            let empty = option_build(item, ir, temps, &parts, None);
            { crate::text::w(format_args!("  store {} {}, ptr %l{}\n", option_ty, empty, dest.0), ir); };
            { crate::text::w(format_args!("  br label %{}\n", done), ir); };
            { crate::text::w(format_args!("{}:\n", done), ir); };
        }
        // `core::mem::drop`: the value was moved here and nothing else will release
        // it, so this is where its destructor runs. Every owner is the type's own
        // glue — a `Box`, an array, a struct or an enum with its own `Drop`, and an
        // `Arc`, whose count is a field store the glue makes.
        "__busty_release" => {
            let value_ty = param(0);
            if !needs_glue(item, value_ty) {
                return Ok(());
            }
            let (value, _) = argument(0, temps, ir)?;
            let text = item.llvm(value_ty);
            if irwrite::is_void(item, value_ty) {
                // A zero-sized value reaches `drop` with nothing to store, and its
                // destructor still runs: `mem::drop(Guard)` releases the guard at
                // the dangling address rustc hands it.
                let pointer = dangling_address(item, value_ty, temps, ir);
                emit_drop(item, value_ty, pointer, temps, ir, glues)?;
                return Ok(());
            }
            let slot = temps.next();
            { crate::text::w(format_args!("  %{} = alloca {}, align {}\n", slot, text, align_of(item, value_ty)), ir); };
            { crate::text::w(format_args!("  store {} {}, ptr %{}\n", text, value, slot), ir); };
            emit_drop(item, value_ty, irwrite::ssa(&slot), temps, ir, glues)?;
        }
        // A `Mutex`/`RwLock` is a block holding the value, beside the word that says
        // whether it is taken. The word is a field of the handle, not of the block, so
        // a guard borrows the word its lock holds rather than a copy of it — a copy
        // would be a lock each guard alone could see, and two guards of one handle
        // would both win.
        "__busty_mutex_new" | "__busty_rwlock_new" => {
            let value_ty = param(0);
            let (value, _) = argument(0, temps, ir)?;
            let block = temps.next();
            let lock_ty = item.llvm(item.mir.ret);
            let Ty::Adt(lock_def) = item.mir.ret else {
                return Err("a lock's `new` did not return the lock".to_owned());
            };
            let Some(layout) = item.layout(lock_def) else {
                return Err("a lock's `new` returned a type with no layout".to_owned());
            };
            let Some(word_ty) = layout.variants.first().and_then(|variant| variant.fields.get(1).copied()) else {
                return Err("a lock has no word field".to_owned());
            };
            let word_llvm = item.llvm(word_ty);
            let bytes = size_of(item, value_ty).max(1);
            { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 {})\n", block, bytes), ir); };
            // A zero-sized payload has no LLVM type and no bytes to write, so the
            // block is the counts (or the word) alone: `store void 0` is a module
            // `llc` refuses — "void type only allowed for function results" — and
            // the block rustc makes for a `()`-shaped value is that same block with
            // nothing in it.
            if let Some((text, align)) = sized_llvm(item, value_ty) {
                { crate::text::w(format_args!("  store {} {}, ptr %{}, align {}\n", text, value, block, align), ir); };
            }
            let held = temps.next();
            let lock = temps.next();
            { crate::text::w(format_args!("  %{} = insertvalue {} undef, ptr %{}, 0\n", held, lock_ty, block), ir); };
            { crate::text::w(format_args!("  %{} = insertvalue {} %{}, {} zeroinitializer, 1\n", lock, lock_ty, held, word_llvm), ir); };
            store_result(ir, &lock_ty, &irwrite::ssa(&lock));
        }
        // A `OnceLock` is the address of a value (null until it has one) beside a
        // flag. Both are the struct's own storage, so `set` on a `&self` receiver is
        // a write the type checker never sees: the primitive is where interior
        // mutability lives in this build.
        "__busty_once_lock_new" => {
            let adt_ty = item.llvm(item.mir.ret);
            { crate::text::w(format_args!("  store {} zeroinitializer, ptr %l{}\n", adt_ty, dest.0), ir); };
        }
        "__busty_once_lock_ready" => {
            let (this, this_ty) = argument(0, temps, ir)?;
            let adt_ty = behind_ref(item, this_ty);
            let flag = temps.next();
            let value = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr {}, ptr {}, i32 0, i32 1\n", flag, adt_ty, this), ir); };
            irwrite::load_ty(ir, &value, "i1", &irwrite::ssa(&flag));
            store_result(ir, "i1", &irwrite::ssa(&value));
        }
        "__busty_once_lock_ptr" => {
            let (this, this_ty) = argument(0, temps, ir)?;
            let adt_ty = behind_ref(item, this_ty);
            let slot = temps.next();
            let value = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr {}, ptr {}, i32 0, i32 0\n", slot, adt_ty, this), ir); };
            irwrite::load_ty(ir, &value, "ptr", &irwrite::ssa(&slot));
            store_result(ir, "ptr", &irwrite::ssa(&value));
        }
        "__busty_once_lock_store" | "__busty_once_lock_init" => {
            let value_ty = param(1);
            let (this, this_ty) = argument(0, temps, ir)?;
            let (value, _) = argument(1, temps, ir)?;
            let adt_ty = behind_ref(item, this_ty);
            let slot = temps.next();
            let held = temps.next();
            let absent = temps.next();
            let allocated = temps.next();
            let store_at = label(temps);
            let filled = label(temps);
            let bytes = size_of(item, value_ty).max(1);
            { crate::text::w(format_args!("  %{} = getelementptr {}, ptr {}, i32 0, i32 0\n", slot, adt_ty, this), ir); };
            irwrite::load_ty(ir, &held, "ptr", &irwrite::ssa(&slot));
            { crate::text::w(format_args!("  %{} = icmp eq ptr %{}, null\n", absent, held), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", absent, store_at, filled), ir); };
            { crate::text::w(format_args!("{}:\n", store_at), ir); };
            { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 {})\n", allocated, bytes), ir); };
            { crate::text::w(format_args!("  store ptr %{}, ptr %{}\n", allocated, slot), ir); };
            { crate::text::w(format_args!("  br label %{}\n", filled), ir); };
            { crate::text::w(format_args!("{}:\n", filled), ir); };
            let fresh = temps.next();
            let flag = temps.next();
            irwrite::load_ty(ir, &fresh, "ptr", &irwrite::ssa(&slot));
            { crate::text::w(format_args!("  store {} {}, ptr %{}, align {}\n", item.llvm(value_ty), value, fresh, align_of(item, value_ty)), ir); };
            { crate::text::w(format_args!("  %{} = getelementptr {}, ptr {}, i32 0, i32 1\n", flag, adt_ty, this), ir); };
            { crate::text::w(format_args!("  store i1 true, ptr %{}\n", flag), ir); };
            if name == "__busty_once_lock_init" {
                store_result(ir, "ptr", &irwrite::ssa(&fresh));
            }
        }
        // `core::mem`. Every arm below is a load or a store of the value the
        // call already named: this build has no unions, no `ManuallyDrop` and no
        // provenance, so "move the bytes" is the instruction the operation means,
        // and a type with no bytes emits nothing at all.
        "__busty_size_of" => {
            // The type argument is the whole of the answer: `size_of::<[u8; 24]>`
            // and `size_of::<u8>` have one signature and two sizes, so the
            // question is answered from the instantiation that recorded it.
            let ty = item
                .instance_types(def)
                .and_then(|args| args.first().copied())
                .ok_or_else(|| "`size_of` was called with no type argument: the instantiation and the call disagree".to_owned())?;
            if size_answer_has_no_size(item, ty) {
                return Err(format!("`size_of` of `{}`, a type with no size: this build's sized stand-in would answer 0, so the call is refused", ty.name()));
            }
            if let Some(disagreement) = size_answer_reorders_a_tuple(item, ty) {
                return Err(disagreement);
            }
            store_result(ir, "i64", &size_of(item, ty).to_string());
        }
        // `thread::current()`'s identity: glibc's `pthread_t` is one word, which
        // is the whole of what `ThreadId` compares.
        "__busty_thread_current" => {
            let thread = temps.next();
            { crate::text::w(format_args!("  %{} = call i64 @pthread_self()\n", thread), ir); };
            store_result(ir, "i64", &irwrite::ssa(&thread));
        }
        // `needs_drop::<T>()`: the emitter's own question, "does this type have a
        // release", asked of the instantiation's type argument. A constant, and
        // the *same* predicate the drop sites read, so a program that branches on
        // it branches on what this build actually does.
        "__busty_needs_drop" => {
            let ty = item
                .instance_types(def)
                .and_then(|args| args.first().copied())
                .ok_or_else(|| "`needs_drop` was called with no type argument: the instantiation and the call disagree".to_owned())?;
            store_result(ir, "i1", if needs_glue(item, ty) { "true" } else { "false" });
        }
        "__busty_align_of" => {
            // Same instantiation, the other half of a type's layout: the number a
            // buffer is aligned by, which is what `align_of::<T>()` asks for.
            let ty = item
                .instance_types(def)
                .and_then(|args| args.first().copied())
                .ok_or_else(|| "`align_of` was called with no type argument: the instantiation and the call disagree".to_owned())?;
            if size_answer_has_no_size(item, ty) {
                return Err(format!("`align_of` of `{}`, a type with no size: this build's sized stand-in would answer 0, so the call is refused", ty.name()));
            }
            store_result(ir, "i64", &align_of(item, ty).to_string());
        }
        "__busty_size_of_val" => {
            // The parameter is `&T`, and `T` is read off the argument's own type,
            // because it is the argument that says which shape the reference has: a
            // `&[T; N]` coerces to the fat `&[T]`, whose length word is the number
            // of elements, and a `&str` is the same pair measured one byte at a
            // time. Every other reference names a sized pointee, whose width is the
            // constant `size_of` of it.
            let (value, ty) = argument(0, temps, ir)?;
            if let Ty::Slice { elem, .. } = ty {
                let element = elem_ty(item, elem);
                if let Some(disagreement) = size_answer_reorders_a_tuple(item, element) {
                    return Err(disagreement);
                }
                let len = fat_pointer_length(&value, temps, ir);
                let total = temps.next();
                { crate::text::w(format_args!("  %{} = mul i64 {}, {}\n", total, len, size_of(item, element)), ir); };
                store_result(ir, "i64", &irwrite::ssa(&total));
                return Ok(());
            }
            if matches!(ty, Ty::Str | Ty::StrMut) {
                let len = fat_pointer_length(&value, temps, ir);
                store_result(ir, "i64", &len);
                return Ok(());
            }
            let Some(pointee) = pointee_of(item, ty) else {
                return Err(val_of_refusal("size_of_val", ty));
            };
            if let Some(disagreement) = size_answer_reorders_a_tuple(item, pointee) {
                return Err(disagreement);
            }
            store_result(ir, "i64", &size_of(item, pointee).to_string());
        }
        // `align_of_val` asks the same pointee the same way and reads the other
        // half of its layout. A reordering does not move an alignment — rustc and
        // this build agree on a type's alignment whatever order its fields sit
        // in — so there is no refusal to make here. A slice or a `str` is aligned
        // as its element is, whatever its length.
        "__busty_align_of_val" => {
            let (_, ty) = argument(0, temps, ir)?;
            let align = match ty {
                Ty::Slice { elem, .. } => align_of(item, elem_ty(item, elem)),
                Ty::Str | Ty::StrMut => 1,
                _ => match pointee_of(item, ty) {
                    Some(pointee) => align_of(item, pointee),
                    None => return Err(val_of_refusal("align_of_val", ty)),
                },
            };
            store_result(ir, "i64", &align.to_string());
        }
        // `core::any::TypeId::of`: the type argument is the whole of the answer,
        // and the number is a fold of the type's identity rather than a call. The
        // value is computed from the mangled symbol a def already carries and the
        // instantiation's substituted arguments, so two crates that name one type
        // compute one number for it — which is what makes an `anyhow` error's
        // `is::<E>()` compare a value the crate that made it and the crate that
        // asks agree on.
        "__busty_type_id" => {
            let ty = item
                .instance_types(def)
                .and_then(|args| args.first().copied())
                .ok_or_else(|| "`TypeId::of` was called with no type argument: the instantiation and the call disagree".to_owned())?;
            let value = type_id_number(item, ty)?;
            store_result(ir, "i64", &(value as i64).to_string());
        }
        // `core::any::type_name`: the instantiated type's own name, which is the
        // whole answer and differs per instantiation — `type_name::<u8>()` and
        // `type_name::<u64>()` share one declaration and two texts, so the string
        // is built from the row the instantiation wrote rather than from anything
        // the declaration says. The bytes go in the module's read-only data beside
        // the body's own literals: one global per distinct text, which the linker
        // merges across the modules that hold the same name.
        "__busty_type_name" => {
            let ty = item
                .instance_types(def)
                .and_then(|args| args.first().copied())
                .ok_or_else(|| "`type_name` was called with no type argument: the instantiation and the call disagree".to_owned())?;
            let mut text = String::new();
            type_name_text(item, ty, &mut text)?;
            let name = format!(".constarr.{}", const_globals.len());
            const_globals.push(text.clone().into_bytes());
            let ret = sig.as_ref().map(|sig| sig.ret).unwrap_or(Ty::Str);
            let ret_ty = item.llvm(ret);
            store_result(ir, &ret_ty, &format!("{{ ptr @{name}, i64 {} }}", text.len()));
        }
        "__busty_swap" => {
            let (a, a_ty) = argument(0, temps, ir)?;
            let (b, _) = argument(1, temps, ir)?;
            let Some(payload) = pointee_of(item, a_ty) else {
                return Err(format!(
                    "`swap` was handed `{}`, which is not a reference: the prelude's declaration and this call disagree",
                    a_ty.name()
                ));
            };
            if let Some((text, align)) = sized_llvm(item, payload) {
                let hold_a = temps.next();
                let hold_b = temps.next();
                { crate::text::w(format_args!("  %{} = load {}, ptr {}, align {}\n", hold_a, text, a, align), ir); };
                { crate::text::w(format_args!("  %{} = load {}, ptr {}, align {}\n", hold_b, text, b, align), ir); };
                { crate::text::w(format_args!("  store {} %{}, ptr {}, align {}\n", text, hold_b, a, align), ir); };
                { crate::text::w(format_args!("  store {} %{}, ptr {}, align {}\n", text, hold_a, b, align), ir); };
            }
        }
        "__busty_replace" | "__busty_take" => {
            let (dest, dest_ty) = argument(0, temps, ir)?;
            let Some(payload) = pointee_of(item, dest_ty) else {
                return Err(format!(
                    "`{name}` was handed `{}`, which is not a reference: the prelude's declaration and this call disagree",
                    dest_ty.name()
                ));
            };
            if let Some((text, align)) = sized_llvm(item, payload) {
                let old = temps.next();
                { crate::text::w(format_args!("  %{} = load {}, ptr {}, align {}\n", old, text, dest, align), ir); };
                match name {
                    // The caller's value goes in where the old one was, and the
                    // old one is the answer: a swap with a temporary that never
                    // exists.
                    "__busty_replace" => {
                        let (value, _) = argument(1, temps, ir)?;
                        { crate::text::w(format_args!("  store {} {}, ptr {}, align {}\n", text, value, dest, align), ir); };
                    }
                    // `take` leaves the destination as `uninit()` does, so the two
                    // agree about what an empty slot holds.
                    _ => {
                        { crate::text::w(format_args!("  store {} zeroinitializer, ptr {}, align {}\n", text, dest, align), ir); };
                    }
                }
                store_result(ir, &text, &irwrite::ssa(&old));
            }
        }
        // `forget` hands the value over and nothing releases it: the call emits
        // no instruction at all, which is the point. This build's drop glue runs
        // where a value leaves its scope, and the value was moved out of that
        // scope into this call.
        "__busty_forget" => {}
        // `MaybeUninit::uninit()` writes zero bytes. rustc leaves the storage as
        // it found it; nothing may read those bytes before writing them either
        // way, so the two are the same program to every program that is not
        // already relying on undefined behaviour.
        "__busty_uninit" => {
            if let Some(sig) = sig.as_ref() {
                if let Some((text, _)) = sized_llvm(item, sig.ret) {
                    { crate::text::w(format_args!("  store {} zeroinitializer, ptr %l{}\n", text, dest.0), ir); };
                }
            }
        }
        // `mem::transmute`: one value's bytes read back as a type of the same
        // width. Nothing is converted, so the lowering is the operation the equal
        // widths make well defined — a store into a slot of the answer's type and
        // a load out of it, at the stricter of the two alignments. A width
        // mismatch is refused and names both types and both sizes, because a
        // transmute that truncated would answer a wrong value where rustc's own
        // error (E0512) answers nothing.
        "__busty_transmute" => {
            let value_ty = param(0);
            let ret_ty = sig.as_ref().map(|sig| sig.ret).unwrap_or(Ty::Unit);
            if size_answer_has_no_size(item, value_ty) || size_answer_has_no_size(item, ret_ty) {
                return Err(format!(
                    "{}`transmute` of `{}` to `{}`: a type this build marks with no size has no bytes to reinterpret",
                    CODEGEN_REFUSAL,
                    value_ty.name(),
                    ret_ty.name()
                ));
            }
            let from = size_of(item, value_ty);
            let to = size_of(item, ret_ty);
            if from != to {
                return Err(format!(
                    "{}`transmute` of `{}` ({from} bytes) to `{}` ({to} bytes): the two types are different widths, and a transmute reads one value's bytes back as the other",
                    CODEGEN_REFUSAL,
                    value_ty.name(),
                    ret_ty.name()
                ));
            }
            if from == 0 {
                // A value of no bytes has nothing to move, and the answer has no
                // bytes either: the equal widths above say so, and this is the
                // same store `uninit` writes for the same reason.
                if let Some((text, _)) = sized_llvm(item, ret_ty) {
                    { crate::text::w(format_args!("  store {} zeroinitializer, ptr %l{}\n", text, dest.0), ir); };
                }
                return Ok(());
            }
            let (value, _) = argument(0, temps, ir)?;
            let (Some((from_text, from_align)), Some((to_text, to_align))) =
                (sized_llvm(item, value_ty), sized_llvm(item, ret_ty))
            else {
                return Err(format!(
                    "{}`transmute` of `{}` to `{}`: one of the two types has no load this build emits",
                    CODEGEN_REFUSAL,
                    value_ty.name(),
                    ret_ty.name()
                ));
            };
            let align = from_align.max(to_align);
            let slot = temps.next();
            let read = temps.next();
            { crate::text::w(format_args!("  %{} = alloca {}, align {}\n", slot, to_text, align), ir); };
            { crate::text::w(format_args!("  store {} {}, ptr %{}, align {}\n", from_text, value, slot, align), ir); };
            { crate::text::w(format_args!("  %{} = load {}, ptr %{}, align {}\n", read, to_text, slot, align), ir); };
            store_result(ir, &to_text, &irwrite::ssa(&read));
        }
        // `unwrap` on an `Err` is a panic rustc would print; this build unwinds
        // the frames above it and ends the process with rustc's exit status and no
        // message of its own.
        "__busty_panic" => {
            let after = label(temps);
            ir.push_str("  call void @busty_unwind()\n");
            { crate::text::w(format_args!("  br label %{}\n", after), ir); };
            { crate::text::w(format_args!("{}:\n", after), ir); };
        }
        // `Cell::get` and `Cell::set`: the only operations here that read and write a
        // value through a **shared** reference. A source body cannot write one — a
        // `&self` method reads its own fields and nothing else — so the store is the
        // backend's, and it is what makes `Cell` a cell. The field is the struct's
        // first member, which is where the layout puts the one field every `Cell`
        // has, and the width is the pointee's, not a machine word's.
        "__busty_cell_get" => {
            // The value's type is the *return*, not the receiver: `param(0)` is
            // `&Cell<T>`, and a width read from it is a pointer's.
            let value_ty = sig.as_ref().map(|sig| sig.ret).unwrap_or(Ty::Unit);
            let (this, this_ty) = argument(0, temps, ir)?;
            let adt_ty = behind_ref(item, this_ty);
            // A zero-sized value is no bytes, and rustc accepts `Cell::new(()).get()`:
            // a load of one is nothing to emit rather than something to refuse.
            let Some((text, align)) = sized_llvm(item, value_ty) else { return Ok(()) };
            let slot = temps.next();
            let value = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr {}, ptr {}, i32 0, i32 0\n", slot, adt_ty, this), ir); };
            { crate::text::w(format_args!("  %{} = load {}, ptr %{}, align {}\n", value, text, slot, align), ir); };
            store_result(ir, &text, &irwrite::ssa(&value));
        }
        "__busty_cell_set" => {
            let value_ty = param(1);
            let (this, this_ty) = argument(0, temps, ir)?;
            let (value, _) = argument(1, temps, ir)?;
            let adt_ty = behind_ref(item, this_ty);
            // Symmetric with `get`: a store of a zero-sized value moves no byte.
            let Some((text, align)) = sized_llvm(item, value_ty) else { return Ok(()) };
            let slot = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr {}, ptr {}, i32 0, i32 0\n", slot, adt_ty, this), ir); };
            { crate::text::w(format_args!("  store {} {}, ptr %{}, align {}\n", text, value, slot, align), ir); };
        }
        // `RefCell`'s guards read and write the value the cell holds, and a guard is
        // one pointer to it: the address of the second field, which is the value
        // (`{ borrow: Cell<isize>, value: UnsafeCell<T> }`, the count first, as
        // rustc lays it out). A source body cannot take a `&mut` out of a `&self`,
        // so the borrow that makes `borrow_mut` sound is the backend's.
        "__busty_refcell_ptr" => {
            let (this, this_ty) = argument(0, temps, ir)?;
            let adt_ty = behind_ref(item, this_ty);
            let place = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr {}, ptr {}, i32 0, i32 1\n", place, adt_ty, this), ir); };
            store_result(ir, "ptr", &format!("%{place}"));
        }
        // The `LinkedList` model's leaves: the node list is `std_runtime.c`, and
        // `list` owns what each entry point's argument shapes are.
        name if list::is_list_name(name) => {
            return list::emit(item, name, args, dest, temps, ir);
        }
        // A name the splice declares and this backend does not implement is a
        // **surface** this build has not built, not an internal invariant: the
        // `refused: ` prefix is what makes it `BUSTY002` rather than `BUSTY001`.
        // `Cell::take` was the first such name, when it named an intrinsic nothing
        // emitted; the next author to declare one gets the same wall for free.
        other => {
            return Err(format!(
                "{}the intrinsic `{other}` has no emission in this backend: the operation it names is not implemented in this build",
                CODEGEN_REFUSAL
            ))
        }
    }
    Ok(())
}

/// The `Drop::drop` method a value of this type runs, if the type implements it.
fn drop_method(item: &CodegenItem<'_>, def: DefId) -> Option<DefId> {
    item.drops.get(def).copied()
}

/// The symbol a `Drop::drop` body answers to: its own mangled name, or the one the
/// image of the crate that defined it gave.
///
/// A destructor is the one method whose body a dependent calls from *glue* rather
/// than from a resolved call site, so it is the one that never passes through the
/// extern-symbol lookup every other imported item does. Calling the local mangling
/// of a def another crate defines is an undefined reference at link time.
fn drop_symbol(item: &CodegenItem<'_>, method: DefId) -> String {
    match item.externs.get(method) {
        Some(symbol) => symbol.clone(),
        None => item_symbol(item.prefix, method),
    }
}

/// Whether a value of this type owns anything a drop has to release: a box, or a
/// struct or enum with a `Drop` impl or a field that has one.
/// The type a container element is, read out of the item's own pointee table: the
/// checker interned the row when it made the element, and every item carries the
/// same table by slice.
fn elem_ty(item: &CodegenItem<'_>, elem: ElemTy) -> Ty {
    match elem {
        // A container element is the row the module's pointee table holds: a
        // `Vec<T>`'s, or a nested option's `Option<T>`.
        ElemTy::Vec(id) | ElemTy::Option(id) | ElemTy::Array(id) => {
            item.pointees.get(id as usize).copied().unwrap_or(Ty::Unit)
        }
        // A reference row and a raw pointer's row are the type itself, so the slot's
        // type is read from the table rather than guessed at.
        ElemTy::RefTo(pointee) | ElemTy::RawPtr { pointee, .. } => {
            item.pointees.get(pointee as usize).copied().unwrap_or(Ty::Unit)
        }
        // A slice payload's row holds the slice type, so the slot is that type.
        ElemTy::Slice(row) => item.pointees.get(row as usize).copied().unwrap_or(Ty::Unit),
        // A box's row is its pointee, so the slot's type is the `Box` over it —
        // the one element whose type is a constructor of its row. Falling through
        // to `Ty::Unit` spelled the slot `{}` and a `Some(b)` stored nothing.
        ElemTy::Box(pointee) => Ty::Box(pointee),
        other => other.inline_ty().unwrap_or(Ty::Unit),
    }
}

/// The element a type is, on the same rule: a container is the row the item's
/// pointee table already holds, and anything else carries its type.
fn elem_for(item: &CodegenItem<'_>, ty: Ty) -> Option<ElemTy> {
    match ty {
        Ty::Vec { .. } => item.pointees.iter().position(|row| *row == ty).map(|index| ElemTy::Vec(index as u32)),
        Ty::Option { .. } => {
            item.pointees.iter().position(|row| *row == ty).map(|index| ElemTy::Option(index as u32))
        }
        // A fixed array is an element by its own row, exactly as a nested option
        // is: its width is the row's and a copy of one moves all of its bytes.
        Ty::Array { .. } => {
            item.pointees.iter().position(|row| *row == ty).map(|index| ElemTy::Array(index as u32))
        }
        // A raw pointer is an element by its own row, which the item already
        // carries: the slot is one word (two for a `no_size` pointee) and the
        // element must not decay to the thing it points at.
        Ty::RawPtr { .. } => item
            .pointees
            .iter()
            .position(|row| *row == ty)
            .map(|index| ElemTy::RawPtr { pointee: index as u32, mutable: matches!(ty, Ty::RawPtr { mutable: true, .. }) }),
        // A box is an element by its pointee's row, exactly as the `Ty::Box` it is
        // indexes it, and a slice of anything but bytes by its own row.
        Ty::Box(pointee) => Some(ElemTy::Box(pointee)),
        Ty::Slice { elem: busty_store::ElemTy::Int(busty_store::IntTy::U8), mutable: false, raw: false } => {
            Some(ElemTy::Bytes)
        }
        Ty::Slice { .. } => item.pointees.iter().position(|row| *row == ty).map(|index| ElemTy::Slice(index as u32)),
        other => ElemTy::inline_of(other),
    }
}

/// The alignment of a pointee with no bytes, or `None` when the pointee has storage.
///
/// A `Box<Z>` is the one owning pointer whose block does not exist: the value has no
/// bytes, so the box holds an aligned, non-null address and nothing is allocated or
/// freed. `alloc`'s own `Dangling` is this shape.
fn zero_sized_align(item: &CodegenItem<'_>, ty: Ty) -> Option<u64> {
    match ty {
        Ty::Adt(def) => item.layout(def).filter(|layout| layout.is_zst()).map(|layout| layout.align.max(1)),
        _ => None,
    }
}

/// The address a release of a zero-sized value is handed: rustc's dangling one,
/// the type's own alignment as an integer. A value with no bytes has no storage to
/// point at, but its destructor still takes `&mut self`, and `inttoptr` is an
/// instruction here rather than a constant expression — a store of a constant
/// `inttoptr` is a module LLVM refuses.
fn dangling_address(item: &CodegenItem<'_>, ty: Ty, temps: &mut TempCounter, ir: &mut String) -> String {
    let address = temps.next();
    { crate::text::w(format_args!("  %{} = inttoptr i64 {} to ptr\n", address, align_of(item, ty).max(1)), ir); };
    irwrite::ssa(&address)
}

fn needs_glue(item: &CodegenItem<'_>, ty: Ty) -> bool {
    match ty {
        Ty::Box(_) => true,
        // A box of a type with no size is the same one block: its pair's first
        // word is the allocation, and the release is a `free` of it.
        Ty::BoxUnsized(_) => true,
        // A boxed slice owns its block whatever its elements are: the release is a
        // `free` of the data word, and an element that itself owns storage is a
        // release this build has not written (and one nothing constructs).
        Ty::BoxSlice { .. } => true,
        // A boxed `str` is the same pair again, over bytes: the buffer is the
        // block `free` takes and the length is not an allocation.
        Ty::BoxStr => true,
        // An object that owns its value is released through the vtable's own drop
        // slot: the site does not know the concrete type, so the question "is there
        // anything to do" is answered by the table and not here.
        Ty::Dyn { row, .. } if row.owned() => true,
        // The same question for a counted handle's payload, which is the object
        // the handle's second word names a table for.
        Ty::DynPointee { .. } => true,
        // An array releases every element that owns something, and a `String`
        // element owns the buffer its first word names.
        Ty::Array { elem, len } => len > 0 && sequence_element_glue(item, elem_ty(item, elem)),
        // An `Option` releases the payload its tag says it holds, so it owns what
        // the payload owns — inside a struct, a tuple or a variant, where the
        // payload has no binding of its own to be dropped at the end of.
        Ty::Option { elem } => sequence_element_glue(item, elem_ty(item, elem)),
        // A vector always owns a buffer the allocator has to get back, whatever its
        // elements are; the live elements' own glue is asked for inside the
        // release, one element at a time.
        Ty::Vec { .. } => true,
        // A `String` owns the text buffer its first word names. A binding of one
        // is released by `Statement::DropVec`, whose own path frees it; held as a
        // field, a tuple's element or an array's element there is no binding to
        // free it at, so its glue is this free and the end of the owner's scope is
        // what runs it.
        Ty::String => true,
        // A tuple releases the elements that own something, in order.
        Ty::Tuple(index) => item
            .tuples
            .get(index as usize)
            .is_some_and(|elements| elements.iter().any(|element| needs_glue(item, *element))),
        Ty::Adt(def) => {
            if drop_method(item, def).is_some() {
                return true;
            }
            // A builtin that owns storage of its own answers for every kind at once:
            // `BuiltinKind::owns_storage` is the one place that says which those are,
            // and it is exhaustive, so a new kind cannot be added without a decision.
            //
            // This used to be a list here — a map, a deque, a list, a counted handle
            // — and a list is the defect: a deque whose ring nothing freed, a `Mutex`
            // whose cell nothing freed and a `OnceLock` in the same state were each
            // one kind this walk had not been told about. A kind's own field is a
            // pointer, so the layout walk below reads it as inert and the value leaks
            // whole; nothing a conformance gate looks at can see that, and a valgrind
            // run on one program can.
            if item
                .builtin_kind(def)
                .is_some_and(|kind| kind.owns_storage() || kind.releases_lock())
            {
                return true;
            }
            // `ManuallyDrop` is the one kind that answers for its payload's glue as
            // well as its own: the type exists so that the end of its scope releases
            // *nothing*, whatever the field owns. The layout walk below is what would
            // otherwise reach the payload, so this is where the release is declined.
            if item.builtin_kind(def) == Some(busty_store::BuiltinKind::ManuallyDrop) {
                return false;
            }
            match item.layout(def) {
                // A union's fields are `Copy` or `ManuallyDrop` by declaration, so
                // none of them has a release: whatever the union owns is the
                // `Drop::drop` the arm above already answered for.
                Some(layout) if layout.union => false,
                Some(layout) => layout
                    .variants
                    .iter()
                    .any(|variant| variant.fields.iter().any(|field| needs_glue(item, *field))),
                None => false,
            }
        }
        _ => false,
    }
}

/// Whether a *sequence element* of this type gives up something when the
/// sequence does. A `String` is the one type whose own release is its owner's
/// statement rather than a glue function, so `needs_glue` answers false for it —
/// but a live element of a vector or an array has no statement of its own, and
/// the release that walks the elements is the one that gives its buffer back.
fn sequence_element_glue(item: &CodegenItem<'_>, ty: Ty) -> bool {
    matches!(ty, Ty::String) || needs_glue(item, ty)
}

/// Whether `emit_drop` calls `free` for this type itself rather than through
/// another type's glue. A box is the only one: an array or a struct reaches its
/// elements' glue through a call, and this language refuses an array whose element
/// is a box.
fn frees_heap_directly(ty: Ty) -> bool {
    matches!(
        ty,
        Ty::Box(_) | Ty::BoxSlice { .. } | Ty::BoxUnsized(_) | Ty::BoxStr | Ty::Vec { .. } | Ty::String
    )
}

/// The vtable rows this module's body builds, in the order it builds them and
/// without repeats.
fn used_vtables(item: &CodegenItem<'_>) -> Vec<u32> {
    let mut rows = Vec::new();
    for block in &item.mir.blocks {
        for statement in &block.statements {
            match statement {
                Statement::Assign(_, Rvalue::MakeDyn { vtable, .. }) => {
                    if !rows.contains(vtable) {
                        rows.push(*vtable);
                    }
                }
                _ => {}
            }
        }
    }
    rows
}

/// Whether a type's glue can release an allocation: it holds a box, or a field
/// whose own glue can. Visited types end the walk, so a cyclic layout is a fact
/// rather than a loop.
fn adt_frees(item: &CodegenItem<'_>, def: DefId, seen: &mut Vec<DefId>) -> bool {
    if seen.contains(&def) {
        return false;
    }
    seen.push(def);
    // The kinds whose release calls `free` from the glue itself rather than from a
    // field — a counted handle's block, a `Mutex`'s or a `OnceLock`'s cell — ask the
    // register, so this module declares `free` for exactly them even when its body
    // never allocates. Asking `builtin_release` rather than listing the kinds keeps
    // this question and the release it is about from drifting apart.
    if item
        .builtin_kind(def)
        .map(builtin_release)
        .is_some_and(|release| {
            matches!(
                release,
                BuiltinRelease::Cell | BuiltinRelease::CellIfSet | BuiltinRelease::Counted { .. }
            )
        })
    {
        return true;
    }
    // A table whose values own buffers: the release runs each value's glue from
    // this module, and a value that is a `String` frees its buffer there — the one
    // free the C runtime does not make, because it knows the column's width and not
    // the value's shape.
    if item.builtin_kind(def).map(builtin_release) == Some(BuiltinRelease::BTree) {
        if let Some(value) = item.builtin_row(def).and_then(|row| row.args.get(1).copied()) {
            if sequence_element_glue(item, value) {
                return true;
            }
        }
    }
    let Some(layout) = item.layout(def) else { return false };
    for variant in &layout.variants {
        for field in &variant.fields {
            let frees = match *field {
                Ty::Box(_) | Ty::BoxSlice { .. } | Ty::BoxStr | Ty::BoxUnsized(_) => true,
                Ty::Adt(inner) => adt_frees(item, inner, seen),
                Ty::Vec { .. } => true,
                // The text buffer a `String` owns is freed from this module's glue,
                // so the module has to declare `free` even when its body allocates
                // nothing and frees nothing of its own.
                Ty::String => true,
                Ty::Array { elem, len } => len > 0 && container_frees(item, elem_ty(item, elem), seen),
                Ty::Option { elem } => container_frees(item, elem_ty(item, elem), seen),
                Ty::Tuple(row) => item
                    .tuples
                    .get(row as usize)
                    .is_some_and(|elements| elements.iter().copied().any(|element| container_frees(item, element, seen))),
                _ => false,
            };
            if frees {
                return true;
            }
        }
    }
    false
}

/// Whether a type held inside another one reaches a `free` of its own: the same
/// walk as [`adt_frees`], over the types the store names rather than a layout.
fn container_frees(item: &CodegenItem<'_>, ty: Ty, seen: &mut Vec<DefId>) -> bool {
    match ty {
        Ty::Box(_) | Ty::BoxUnsized(_) | Ty::BoxStr | Ty::Vec { .. } | Ty::String => true,
        Ty::Adt(inner) => adt_frees(item, inner, seen),
        Ty::Array { elem, len } => len > 0 && container_frees(item, elem_ty(item, elem), seen),
        Ty::Option { elem } => container_frees(item, elem_ty(item, elem), seen),
        Ty::Tuple(row) => item
            .tuples
            .get(row as usize)
            .is_some_and(|elements| elements.iter().copied().any(|element| container_frees(item, element, seen))),
        _ => false,
    }
}

/// Run a value's drop glue, given a pointer to it. A type with no glue emits
/// nothing, so a `Drop` statement is always safe to lower.
pub(crate) fn emit_drop(
    item: &CodegenItem<'_>,
    ty: Ty,
    pointer: String,
    temps: &mut TempCounter,
    ir: &mut String,
    glues: &mut Glues,
) -> Result<(), String> {
    match ty {
        Ty::Box(id) => {
            let Some(pointee) = item.pointees.get(id as usize).copied() else {
                return Err(format!("a box of pointee {id}, which is not declared"));
            };
            // A zero-sized pointee was never allocated, so its release frees
            // nothing: the address the box holds is the alignment word, not a
            // block, and freeing it is the one way this goes wrong loudly. Its
            // *destructor* still runs — a `Box<Guard>` runs `Guard::drop` at the
            // alignment word rustc hands it — which is the difference #1183 draws
            // between a value's storage and its release.
            let zero_sized = zero_sized_align(item, pointee).is_some();
            let loaded = temps.next();
            irwrite::load_ty(ir, &loaded, "ptr", &pointer);
            // A box a move emptied is all zeroes, and zero is the address no
            // allocation has: the pointee's release must not follow it, and the
            // `free` of it is nothing. This is the branch that makes a cut box
            // inert, which `Statement::Inert`'s zeroes promise.
            let gone = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq ptr %{}, null\n", gone, loaded), ir); };
            let live = temps.next();
            let done = temps.next();
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n{}:\n", gone, done, live, live), ir); };
            if needs_glue(item, pointee) {
                emit_drop(item, pointee, irwrite::ssa(&loaded), temps, ir, glues)?;
            }
            if !zero_sized {
                { crate::text::w(format_args!("  call void @free(ptr %{})\n", loaded), ir); };
            }
            { crate::text::w(format_args!("  br label %{}\n{}:\n", done, done), ir); };
        }
        // A boxed slice owns one block: the data word is what `free` takes, and
        // the length is not an allocation. An element that owns storage of its own
        // would need a release per element, which is a surface this build has not
        // written — and one nothing constructs, because `Box::from(&[T])` copies a
        // borrowed slice and refuses an element whose bytes are not its to copy.
        Ty::BoxSlice { elem } => {
            let element_ty = elem_ty(item, elem);
            let pair = temps.next();
            crate::text::w(format_args!("  %{pair} = load {{ ptr, i64 }}, ptr {pointer}\n"), ir);
            let data = temps.next();
            crate::text::w(format_args!("  %{data} = extractvalue {{ ptr, i64 }} %{pair}, 0\n"), ir);
            let len = temps.next();
            crate::text::w(format_args!("  %{len} = extractvalue {{ ptr, i64 }} %{pair}, 1\n"), ir);
            // The one word a cut leaves is the block's address, and the zeroes
            // name no block: the release of that is the null branch.
            let gone = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq ptr %{}, null\n", gone, data), ir); };
            let live = temps.next();
            let done = temps.next();
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n{}:\n", gone, done, live, live), ir); };
            if sequence_element_glue(item, element_ty) {
                let cursor = temps.slot("i64");
                { crate::text::w(format_args!("  store i64 0, ptr %{}\n", cursor), ir); };
                let cursor = irwrite::ssa(&cursor);
                let head = temps.next();
                let body = temps.next();
                let after = temps.next();
                { crate::text::w(format_args!("  br label %{}\n{}:\n", head, head), ir); };
                let at = temps.next();
                irwrite::load_ty(ir, &at, "i64", &cursor);
                let has = temps.next();
                { crate::text::w(format_args!("  %{} = icmp ult i64 %{}, %{}\n", has, at, len), ir); };
                { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n{}:\n", has, body, after, body), ir); };
                let element = match item.llvm(element_ty).as_str() {
                    "void" => data.clone(),
                    shape => {
                        let address = temps.next();
                        { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr %{}, i64 %{}\n", address, shape, data, at), ir); };
                        irwrite::ssa(&address)
                    }
                };
                let next = temps.next();
                { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", next, at), ir); };
                { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", next, cursor), ir); };
                emit_drop(item, element_ty, element, temps, ir, glues)?;
                { crate::text::w(format_args!("  br label %{}\n{}:\n", head, after), ir); };
            }
            { crate::text::w(format_args!("  call void @free(ptr %{})\n", data), ir); };
            { crate::text::w(format_args!("  br label %{}\n{}:\n", done, done), ir); };
        }
        // A boxed `str` owns the buffer its address word points at and nothing
        // else: `String::into_boxed_str` moved the string's block here, and the
        // string emptied its own words in the same step, so this is where that
        // block goes back. The length word is not an allocation, exactly as a
        // boxed slice's is not.
        Ty::BoxStr => {
            let pair = temps.next();
            crate::text::w(format_args!("  %{pair} = load {{ ptr, i64 }}, ptr {pointer}\n"), ir);
            let data = temps.next();
            crate::text::w(format_args!("  %{data} = extractvalue {{ ptr, i64 }} %{pair}, 0\n"), ir);
            let gone = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq ptr %{}, null\n", gone, data), ir); };
            let live = temps.next();
            let done = temps.next();
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n{}:\n", gone, done, live, live), ir); };
            { crate::text::w(format_args!("  call void @free(ptr %{})\n", data), ir); };
            { crate::text::w(format_args!("  br label %{}\n{}:\n", done, done), ir); };
        }
        // A box of a type with no size is the same one block, one word of the
        // pair: the length beside the address is not an allocation. The pointee
        // has no size, so there is never an element release to run.
        Ty::BoxUnsized(_) => {
            let pair = temps.next();
            crate::text::w(format_args!("  %{pair} = load {{ ptr, i64 }}, ptr {pointer}\n"), ir);
            let data = temps.next();
            crate::text::w(format_args!("  %{data} = extractvalue {{ ptr, i64 }} %{pair}, 0\n"), ir);
            let gone = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq ptr %{}, null\n", gone, data), ir); };
            let live = temps.next();
            let done = temps.next();
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n{}:\n", gone, done, live, live), ir); };
            { crate::text::w(format_args!("  call void @free(ptr %{})\n", data), ir); };
            { crate::text::w(format_args!("  br label %{}\n{}:\n", done, done), ir); };
        }
        // An array and a tuple release their fields through a function of their
        // own, like a struct: a frame that inlined the release would have no
        // record for the walker to resume it from, and a destructor that panicked
        // half way through would leave the fields behind it unreleased.
        Ty::Array { elem, len } => {
            let at = glues.request(GlueShape::Array { elem, len });
            { crate::text::w(format_args!("  call void @{}(ptr noundef {})\n", glues.shapes[at].symbol(item.prefix, at), pointer), ir); };
        }
        Ty::Tuple(row) => {
            let at = glues.request(GlueShape::Tuple(row));
            { crate::text::w(format_args!("  call void @{}(ptr noundef {})\n", glues.shapes[at].symbol(item.prefix, at), pointer), ir); };
        }
        // A trait object that owns its value: slot 0 of the table the value carries
        // is the dropper for the concrete type, and it is the only thing at this
        // site that knows how big the allocation is.
        //
        // The data word is read before the table, as a box's own word is, so zeroes
        // mean the value is gone: a slot this build emptied — the field a partial
        // move took out of it, which is what `Statement::Inert` writes — names no
        // allocation and no table, and reading the table first would call a null
        // table as a dropper. An owning box never holds a null address otherwise.
        Ty::Dyn { row, .. } if row.owned() => {
            let pair = temps.next();
            crate::text::w(format_args!("  %{pair} = load {{ ptr, ptr }}, ptr {pointer}\n"), ir);
            let data = temps.next();
            crate::text::w(format_args!("  %{data} = extractvalue {{ ptr, ptr }} %{pair}, 0\n"), ir);
            let gone = temps.next();
            let done = temps.next();
            let live = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq ptr %{}, null\n", gone, data), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n{}:\n", gone, done, live, live), ir); };
            let table = temps.next();
            crate::text::w(format_args!("  %{table} = extractvalue {{ ptr, ptr }} %{pair}, 1\n"), ir);
            let entry = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr ptr, ptr %{}, i64 0\n", entry, table), ir); };
            let dropper = temps.next();
            irwrite::load_ty(ir, &dropper, "ptr", &irwrite::ssa(&entry));
            { crate::text::w(format_args!("  call void %{}(ptr noundef %{})\n", dropper, data), ir); };
            { crate::text::w(format_args!("  br label %{}\n{}:\n", done, done), ir); };
        }
        Ty::Dyn { .. } => {}
        // A trait object's value has no address of its own: the pair it sits in
        // names the block, and the release is the counted handle's, which reads the
        // concrete type's destructor out of the table it carries. A caller that
        // hands one here is asking for a release this build cannot make, and saying
        // so is better than emitting nothing and calling the value released.
        Ty::DynPointee { .. } => {
            return Err("a value of a trait object's own type has no release of its own: \
the counted handle that holds the block releases it through the table"
                .to_owned());
        }
        // An `Option` releases its payload only where the tag says it holds one:
        // `None`'s payload slot holds nothing, and dropping it would release
        // whatever the slot happens to contain.
        Ty::Option { elem } => {
            let element = elem_ty(item, elem);
            if sequence_element_glue(item, element) {
                let some = temps.next();
                let done = temps.next();
                // A niche'd option has no tag field at all: `None` is the pattern in
                // the payload's own first word, and a `Some` payload sits where the
                // option does. Reading a tag member out of it takes the data
                // pointer's low byte as the flag and the word beside it as the
                // payload, which for `Option<Box<dyn Trait>>` is the table called as
                // the dropper — the pair read one member to the right.
                let payload = match busty_store::option_niche(ty, item.layouts) {
                    Some(niche) => {
                        let tag = option_niche_tag(item, ir, temps, &pointer, ty, true, niche);
                        { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n{}:\n", tag, some, done, some), ir); };
                        pointer.clone()
                    }
                    None => {
                        let shape = item.llvm(ty);
                        let tag_at = temps.next();
                        { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr {}, i64 0, i32 0\n", tag_at, shape, pointer), ir); };
                        let tag = temps.next();
                        irwrite::load_ty(ir, &tag, "i1", &irwrite::ssa(&tag_at));
                        { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n{}:\n", tag, some, done, some), ir); };
                        let payload = temps.next();
                        { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr {}, i64 0, i32 1\n", payload, shape, pointer), ir); };
                        irwrite::ssa(&payload)
                    }
                };
                emit_drop(item, element, payload, temps, ir, glues)?;
                { crate::text::w(format_args!("  br label %{}\n{}:\n", done, done), ir); };
            }
        }
        // A vector held by something else — a struct's field, a tuple's element —
        // releases its live elements and its buffer where it sits. A glue that
        // owns one passes its own cursor, so the release it started is the one the
        // walker resumes; a frame's inline release has none, but then the frame's
        // record carries the entry that resumes it.
        Ty::Vec { elem } => {
            let at = glues.request(GlueShape::Vec(elem));
            { crate::text::w(format_args!("  call void @{}(ptr noundef {})\n", glues.shapes[at].symbol(item.prefix, at), pointer), ir); };
        }
        // A `String` held by something else: its first word is the text buffer, and
        // the buffer goes back to the allocator where it sits. The header is then
        // zeroed — the same empty state `emit_free` leaves — so a second release of
        // this slot (a frame's unwind walk over a value whose glue already ran, a
        // `Drop` statement and a cleanup agreeing) finds nothing rather than a
        // buffer somebody else now owns.
        Ty::String => {
            let data_at = temps.next();
            crate::text::w(format_args!("  %{data_at} = getelementptr inbounds {{ ptr, i64, i64 }}, ptr {pointer}, i32 0, i32 0\n"), ir);
            let data = temps.next();
            irwrite::load_ty(ir, &data, "ptr", &irwrite::ssa(&data_at));
            { crate::text::w(format_args!("  call void @free(ptr noundef %{})\n", data), ir); };
            crate::text::w(format_args!("  store {{ ptr, i64, i64 }} zeroinitializer, ptr {pointer}\n"), ir);
        }
        // A struct or an enum: its glue is a function of its own, so a type that
        // contains a box of itself is a call and not a loop. The shape is
        // *requested* and not merely named, because the worklist is seeded with the
        // types the module names and a value can reach this line without being one
        // of them: serde_json writes `MapImpl<String, Value>` as a table's
        // argument, and `Value` is named nowhere else in that module — a call to a
        // glue the module never defines is the one defect this build refuses by
        // name (`names a symbol it never declares`).
        Ty::Adt(def) => {
            let at = glues.request(GlueShape::Adt(def));
            let tail = glues.shapes[at].symbol(item.prefix, at);
            { crate::text::w(format_args!("  call void @{}(ptr noundef {})\n", tail, pointer), ir); };
        }
        // A tuple and an array held by something else: each has a glue of its own
        // (its elements, in order) and the release is a call to it. Neither could be
        // reached from here before, because no owner handed a map one; a table's
        // value column is an owner that does.
        Ty::Tuple(row) => {
            let at = glues.request(GlueShape::Tuple(row));
            let tail = glues.shapes[at].symbol(item.prefix, at);
            { crate::text::w(format_args!("  call void @{}(ptr noundef {})\n", tail, pointer), ir); };
        }
        Ty::Array { elem, len } => {
            let at = glues.request(GlueShape::Array { elem, len });
            let tail = glues.shapes[at].symbol(item.prefix, at);
            { crate::text::w(format_args!("  call void @{}(ptr noundef {})\n", tail, pointer), ir); };
        }
        _ => {}
    }
    Ok(())
}

/// One aggregate's glue, complete: the function, and — when its release can be
/// interrupted — the cleanup its own record names. Both go into `text`, which the
/// module appends after the body it is emitted for.
fn emit_shape_glue(
    item: &CodegenItem<'_>,
    shape: GlueShape,
    at: usize,
    glues: &mut Glues,
    text: &mut String,
) -> Result<(), String> {
    let symbol = shape.symbol(item.prefix, at);
    let fields = shape_fields(item, shape)?;
    let mut temps = TempCounter { next: 0, scratch: Vec::new(), stem: "g" };
    // Only a release a panic can interrupt needs the record: a `Vec<i64>` field's
    // release is one `free`, and no panic can interrupt it. A type with a
    // `Drop::drop` of its own needs one whatever its fields are, because the
    // destructor can panic before a single field is released and rustc still drops
    // them.
    let own_drop = matches!(shape, GlueShape::Adt(def) if drop_method(item, def).is_some());
    let interruptible = own_drop || fields.iter().any(|field| release_can_panic(item, field.ty(), &mut Vec::new()));
    let record_ty = format!("%uw.grec{}", fields.len());
    let plan = if interruptible {
        glues.record_types.insert(fields.len());
        let record = temps.slot(&record_ty);
        let previous = temps.next();
        let mut entries = Vec::with_capacity(fields.len());
        for field in &fields {
            let flag = temps.slot("i1");
            // One cursor per field, not one per glue: two vector fields with one
            // shared word would leave the second field's resume reading the first's
            // final position.
            let cursor = matches!(field.ty(), Ty::Vec { .. } | Ty::Array { .. }).then(|| temps.slot("i64"));
            entries.push((*field, GlueEntry { flag, cursor }));
        }
        Some(GluePlan { record, record_ty: record_ty.clone(), previous, fields: entries })
    } else {
        None
    };
    let mut body = String::new();
    if let Some(plan) = plan.as_ref() {
        emit_record_push(item, shape, plan, at, &mut temps, &mut body)?;
    }
    match shape {
        GlueShape::Adt(def) => emit_adt_glue(item, def, "%p", &mut temps, &mut body, glues, plan.as_ref())?,
        GlueShape::Tuple(_) => {
            // Every element the release gives up is pending from here on, and each
            // clears its own flag as it is given up: that is what lets the walk
            // finish a tuple whose third element's destructor panicked.
            if let Some(plan) = plan.as_ref() {
                for (_, entry) in &plan.fields {
                    body.push_str(&format!("  store i1 true, ptr %{}\n", entry.flag));
                }
            }
            for field in &fields {
                let address = shape_field_address(item, shape, field, "%p", &mut temps, &mut body);
                let entry = plan.as_ref().and_then(|plan| plan.entry(field));
                emit_field_release(item, field.release, &address, entry, &mut temps, &mut body, glues)?;
            }
        }
        // An array and a vector released behind another owner: one loop from a
        // cursor, and for a vector the buffer after it.
        GlueShape::Array { .. } | GlueShape::Vec(_) => {
            let field = fields.first().ok_or("a loop shape with no field")?;
            let entry = plan.as_ref().and_then(|plan| plan.entry(field));
            if let Some(entry) = entry {
                body.push_str(&format!("  store i1 true, ptr %{}\n", entry.flag));
            }
            match field.ty() {
                Ty::Vec { elem } => {
                    let cursor = match entry.and_then(|entry| entry.cursor.clone()) {
                        Some(cursor) => cursor,
                        None => temps.slot("i64"),
                    };
                    body.push_str(&format!("  store i64 0, ptr %{cursor}\n"));
                    emit_vec_release(item, elem, "%p", Some(&irwrite::ssa(&cursor)), &mut temps, &mut body, glues)?;
                }
                Ty::Array { elem, len } => {
                    let cursor = match entry.and_then(|entry| entry.cursor.clone()) {
                        Some(cursor) => cursor,
                        None => temps.slot("i64"),
                    };
                    body.push_str(&format!("  store i64 0, ptr %{cursor}\n"));
                    emit_array_element_drops(item, elem_ty(item, elem), len, "%p", Some(&irwrite::ssa(&cursor)), &mut temps, &mut body, glues)?;
                }
                other => return Err(format!("a loop shape of a `{}`", other.name())),
            }
            if let Some(entry) = entry {
                body.push_str(&format!("  store i1 false, ptr %{}\n", entry.flag));
            }
        }
    }
    if let Some(plan) = plan.as_ref() {
        // The frame is leaving with its release finished: a later panic must not
        // walk a record whose slots name fields that are already given up. The
        // flags would answer that a second time, but the chain is what the walker
        // follows first.
        body.push_str(&format!("  store ptr %{}, ptr @busty_unwind_top\n", plan.previous));
    }
    let slots = temps.take_scratch();
    text.push_str(&format!("define internal void @{symbol}(ptr noundef %p) {{\nentry:\n"));
    text.push_str(&slots);
    text.push_str(&body);
    text.push_str("  ret void\n}\n\n");
    let Some(plan) = plan else { return Ok(()) };
    let cleanup = format!("{}.uwg{at}", item.prefix);
    let mut cleanup_temps = TempCounter { next: 0, scratch: Vec::new(), stem: "kc" };
    let entries: Vec<(RecordRelease, bool, bool)> = plan
        .fields
        .iter()
        .map(|(field, entry)| (field.release, true, entry.cursor.is_some()))
        .collect();
    let mut cleanup_body = String::new();
    emit_record_cleanup(item, &entries, "%record", &plan.record_ty, &mut cleanup_temps, &mut cleanup_body, glues)?;
    text.push_str(&format!("define internal void @{cleanup}(ptr %record) {{\nentry:\n"));
    text.push_str(&cleanup_temps.take_scratch());
    text.push_str(&cleanup_body);
    text.push_str("}\n\n");
    Ok(())
}

/// Push the record a glue's release is resumed by: this glue's cleanup, then one
/// address, one flag and one cursor per field it is about to give up. The flags
/// themselves are set where the release starts — before a struct's `Drop::drop`, so
/// a destructor that panics still leaves its fields to this record, and per arm of
/// an enum's switch, because until the tag is read nobody knows which payload is
/// live.
fn emit_record_push(
    item: &CodegenItem<'_>,
    shape: GlueShape,
    plan: &GluePlan,
    at: usize,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    { crate::text::w(format_args!("  %{} = load ptr, ptr @busty_unwind_top\n", plan.previous), ir); };
    { crate::text::w(format_args!("  store ptr %{}, ptr %{}\n", plan.previous, plan.record), ir); };
    let cleanup = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr %{}, i32 0, i32 1\n", cleanup, plan.record_ty, plan.record), ir); };
    { crate::text::w(format_args!("  store ptr @{}.uwg{}, ptr %{}\n", item.prefix, at, cleanup), ir); };
    for (index, (field, entry)) in plan.fields.iter().enumerate() {
        // A counted handle's block is not at the handle: the value and its tail both
        // live behind the one word the handle holds, and an entry that named the
        // handle would have the walk read a vector's header out of a `Rc`.
        let address = match (shape, field.release) {
            (GlueShape::Adt(def), RecordRelease::Value(_)) if is_counted_handle(item, def) => {
                let block = temps.next();
                { crate::text::w(format_args!("  %{} = load ptr, ptr %p\n", block), ir); };
                irwrite::ssa(&block)
            }
            _ => shape_field_address(item, shape, field, "%p", temps, ir),
        };
        let slot = temps.next();
        { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr %{}, i32 0, i32 2, i32 {}\n", slot, plan.record_ty, plan.record, index), ir); };
        { crate::text::w(format_args!("  store ptr {}, ptr %{}\n", address, slot), ir); };
        let flag_slot = temps.next();
        { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr %{}, i32 0, i32 3, i32 {}\n", flag_slot, plan.record_ty, plan.record, index), ir); };
        { crate::text::w(format_args!("  store ptr %{}, ptr %{}\n", entry.flag, flag_slot), ir); };
        // Every flag starts false where the record is pushed, not where the release
        // reaches it: the cleanup branches on a flag, and an enum whose own
        // `Drop::drop` panics before its tag is read never reaches the arm that
        // writes them. An `alloca` holds whatever the last frame left there, so
        // without this the branch is on an uninitialised word — true in every run so
        // far, and no more than the stack's history either way.
        { crate::text::w(format_args!("  store i1 false, ptr %{}\n", entry.flag), ir); };
        let cursor_slot = temps.next();
        { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr %{}, i32 0, i32 4, i32 {}\n", cursor_slot, plan.record_ty, plan.record, index), ir); };
        match entry.cursor.as_deref() {
            // Every cursor starts at the first element: a field whose release the
            // panic never reached resumes from the front, and a field whose release
            // it did resumes from the word the loop had just written.
            Some(cursor) => {
                { crate::text::w(format_args!("  store ptr %{}, ptr %{}\n", cursor, cursor_slot), ir); };
                { crate::text::w(format_args!("  store i64 0, ptr %{}\n", cursor), ir); };
            }
            None => { crate::text::w(format_args!("  store ptr null, ptr %{}\n", cursor_slot), ir); },
        }
    }
    { crate::text::w(format_args!("  store ptr %{}, ptr @busty_unwind_top\n", plan.record), ir); };
    Ok(())
}

/// What one record entry releases.
#[derive(Clone, Copy, PartialEq, Debug)]
enum RecordRelease {
    /// A value of this type at the entry's address: its glue, or — for a vector or
    /// an array — its elements from the entry's cursor and then the buffer.
    Value(Ty),
    /// The end of a counted handle's block: the implicit weak count every strong
    /// handle owns, and the block back to the allocator when that was the last of
    /// them. It is a step of its own because a payload whose destructor panics must
    /// not take the block with it — rustc frees the block of an `Arc` whose value
    /// panicked, which is what makes the leak a leak and not the price of a panic.
    ///
    /// The payload's type is carried because the two counts' places are read from
    /// it: a measured value's are literals, and a trait object's are computed from
    /// the size in its table at run time (see [`count_offsets`]).
    HandleTail { value: Ty },
}

/// One field a shape's release gives up, at the place the record names it.
#[derive(Clone, Copy)]
struct GlueField {
    /// The variant it belongs to: 0 for a struct, a tuple, an array or a vector.
    variant: usize,
    /// Its index in the shape's LLVM type, as the release's own `getelementptr`
    /// spells it — or nothing when the value *is* the shape, which is a vector's
    /// header, an array's first element and a counted handle's own address.
    slot: Option<u32>,
    release: RecordRelease,
}

impl GlueField {
    /// The type the release is of, for the questions answered at compile time.
    /// The handle's tail answers its payload's, because the payload is what can
    /// panic before the block goes.
    fn ty(&self) -> Ty {
        match self.release {
            RecordRelease::Value(ty) => ty,
            RecordRelease::HandleTail { value } => value,
        }
    }
}

/// One entry of a glue's own unwind record: the flag that says the field is still
/// this value's to release, and the cursor a vector's or an array's element loop
/// was holding when the panic came.
struct GlueEntry {
    flag: String,
    cursor: Option<String>,
}

/// The record a glue function pushes around its release, shaped exactly like a
/// frame's: the previous record, this glue's cleanup, then one address, one flag
/// and one cursor per field. It is what makes a release inside a *call* resumable:
/// the caller's record cannot name the fields of a value whose layout only the
/// glue knows, and the caller's flag for the value is already false by the time the
/// glue is entered.
struct GluePlan {
    record: String,
    record_ty: String,
    previous: String,
    fields: Vec<(GlueField, GlueEntry)>,
}

impl GluePlan {
    /// The entry of the value a counted handle counts, when that value has a
    /// release of its own.
    fn counted_value(&self) -> Option<&GlueEntry> {
        self.fields.iter().find_map(|(field, entry)| match field.release {
            RecordRelease::Value(_) => Some(entry),
            RecordRelease::HandleTail { .. } => None,
        })
    }

    /// The entry of the handle's tail: the weak count and the block.
    fn tail(&self) -> Option<&GlueEntry> {
        self.fields.iter().find_map(|(field, entry)| match field.release {
            RecordRelease::HandleTail { .. } => Some(entry),
            RecordRelease::Value(_) => None,
        })
    }

    fn entry(&self, field: &GlueField) -> Option<&GlueEntry> {
        self.fields
            .iter()
            .find(|(known, _)| {
                known.variant == field.variant && known.slot == field.slot && known.release == field.release
            })
            .map(|(_, entry)| entry)
    }
}

/// The fields a shape's release gives up, in release order: the owning fields of a
/// struct, every variant's owning fields of an enum, a tuple's owning elements, or
/// the array itself — whose elements are released by one loop rather than one entry
/// each, because a `[T; 1000]` would otherwise cost a thousand record slots.
fn shape_fields(item: &CodegenItem<'_>, shape: GlueShape) -> Result<Vec<GlueField>, String> {
    Ok(match shape {
        // A counted handle gives up two things in order: the value inside the block
        // and then the block itself. They are separate entries because the payload's
        // destructor can panic, and rustc still frees the block of an `Arc` whose
        // value panicked.
        GlueShape::Adt(def)
            if matches!(
                item.builtin_kind(def),
                Some(busty_store::BuiltinKind::Arc | busty_store::BuiltinKind::Rc | busty_store::BuiltinKind::Weak)
            ) =>
        {
            let value_ty = item.builtin_row(def).and_then(|row| row.args.first().copied()).unwrap_or(Ty::Unit);
            let mut fields = Vec::new();
            // A `String`'s text and an object's value are released by the handle's
            // own arm — one `free`, and a call through the table — so neither is a
            // field this record names. The object has no entry at all on purpose:
            // its dropper is the table's, and the block's entry below is what still
            // frees it when that dropper panics.
            if !matches!(value_ty, Ty::String | Ty::DynPointee { .. }) && needs_glue(item, value_ty) {
                fields.push(GlueField { variant: 0, slot: None, release: RecordRelease::Value(value_ty) });
            }
            fields.push(GlueField { variant: 0, slot: None, release: RecordRelease::HandleTail { value: value_ty } });
            fields
        }
        // A union's release is its own `Drop::drop` and nothing else: no field is
        // known to be live, and every one of them is `Copy` or `ManuallyDrop`.
        GlueShape::Adt(def) if item.layout(def).is_some_and(|layout| layout.union) => Vec::new(),
        GlueShape::Adt(def) => {
            let Some(layout) = item.layout(def) else {
                return Err(format!("no layout for def {def}"));
            };
            let mut fields = Vec::new();
            for (variant, row) in layout.variants.iter().enumerate() {
                for (field, field_ty) in row.fields.iter().enumerate() {
                    if !needs_glue(item, *field_ty) {
                        continue;
                    }
                    // The field's slot, not its declared index: a repr(Rust)
                    // payload's members sit in rustc's order, so field 3 of a
                    // struct may be member 0 of the aggregate. A zero-sized value
                    // has no members at all — every field of it is at its own
                    // address — so its release is handed the pointer and no slot.
                    let slot = match layout.is_zst() {
                        true => None,
                        false => Some(
                            layout
                                .llvm_index(variant as u32, field as u32, item.layouts, item.tuples, item.pointees)
                                .ok_or_else(|| format!("no slot for field {field} of variant {variant}"))?,
                        ),
                    };
                    fields.push(GlueField { variant, slot, release: RecordRelease::Value(*field_ty) });
                }
                // A struct has one variant to walk; an enum's other arms are
                // reached only by the switch the tag drives.
                if !layout.has_tag {
                    break;
                }
            }
            fields
        }
        GlueShape::Tuple(row) => item
            .tuples
            .get(row as usize)
            .map(|elements| {
                elements
                    .iter()
                    .enumerate()
                    .filter(|(_, element)| needs_glue(item, **element))
                    .map(|(at, element)| GlueField { variant: 0, slot: Some(at as u32), release: RecordRelease::Value(*element) })
                    .collect()
            })
            .unwrap_or_default(),
        GlueShape::Array { elem, len } => {
            vec![GlueField { variant: 0, slot: None, release: RecordRelease::Value(Ty::Array { elem, len }) }]
        }
        GlueShape::Vec(elem) => vec![GlueField { variant: 0, slot: None, release: RecordRelease::Value(Ty::Vec { elem }) }],
    })
}

/// Whether a def is one of the counted handles: `Rc`, `Weak` or `Arc`.
fn is_counted_handle(item: &CodegenItem<'_>, def: DefId) -> bool {
    matches!(
        item.builtin_kind(def),
        Some(busty_store::BuiltinKind::Arc | busty_store::BuiltinKind::Rc | busty_store::BuiltinKind::Weak)
    )
}

/// The address of one field of a shape whose value sits at `pointer`.
fn shape_field_address(
    item: &CodegenItem<'_>,
    shape: GlueShape,
    field: &GlueField,
    pointer: &str,
    temps: &mut TempCounter,
    ir: &mut String,
) -> String {
    let Some(slot) = field.slot else {
        return pointer.to_owned();
    };
    let at = temps.next();
    let ty = match shape {
        GlueShape::Adt(def) => Ty::Adt(def),
        GlueShape::Tuple(row) => Ty::Tuple(row),
        GlueShape::Array { elem, len } => Ty::Array { elem, len },
        GlueShape::Vec(elem) => Ty::Vec { elem },
    };
    { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr {}, i32 0, i32 {}\n", at, item.llvm(ty), pointer, slot), ir); };
    irwrite::ssa(&at)
}

/// Release one field of a shape, with the progress the plan needs: a flag that says
/// the field is still pending — cleared once the field is given up — and, for a
/// release that is a loop over elements, the cursor that says how far it got.
///
/// The flag clears *before* a release that is one call and *after* one that is a
/// loop, which is the rule a binding's flag already follows: a call that panics
/// must not be entered twice, and a loop that panics has elements still its own.
fn emit_field_release(
    item: &CodegenItem<'_>,
    release: RecordRelease,
    address: &str,
    entry: Option<&GlueEntry>,
    temps: &mut TempCounter,
    ir: &mut String,
    glues: &mut Glues,
) -> Result<(), String> {
    let ty = match release {
        RecordRelease::Value(ty) => ty,
        RecordRelease::HandleTail { .. } => {
            return Err("a handle's tail is released by the handle's own glue".to_owned());
        }
    };
    let var = match (ty, entry) {
        (Ty::Vec { elem }, Some(entry)) => {
            let cursor = entry.cursor.as_deref().ok_or("a vector entry with no cursor")?;
            { crate::text::w(format_args!("  store i64 0, ptr %{}\n", cursor), ir); };
            emit_vec_release(item, elem, address, Some(&irwrite::ssa(&cursor)), temps, ir, glues)?;
            Some(&entry.flag)
        }
        (Ty::Array { elem, len }, Some(entry)) => {
            let cursor = entry.cursor.as_deref().ok_or("an array entry with no cursor")?;
            { crate::text::w(format_args!("  store i64 0, ptr %{}\n", cursor), ir); };
            emit_array_element_drops(item, elem_ty(item, elem), len, address, Some(&irwrite::ssa(&cursor)), temps, ir, glues)?;
            Some(&entry.flag)
        }
        (_, Some(entry)) => {
            { crate::text::w(format_args!("  store i1 false, ptr %{}\n", entry.flag), ir); };
            None
        }
        (_, None) => None,
    };
    if var.is_none() {
        emit_drop(item, ty, address.to_owned(), temps, ir, glues)?;
    }
    // A loop's flag clears after it: the elements it gave back are not the
    // vector's, but a later field of this value still is.
    if let Some(flag) = var {
        { crate::text::w(format_args!("  store i1 false, ptr %{}\n", flag), ir); };
    }
    Ok(())
}

/// Where a builtin's storage goes back when the value drops.
///
/// This is the only register of its kind in the compiler, and it is one exhaustive
/// match over the kind on purpose. The two leaks it was written after — a `Mutex`
/// and a `OnceLock`, each owning a block nothing reclaimed — were both kinds that
/// existed in `busty-store`, both had a codegen arm for their constructor, and
/// neither appeared here, because "here" was a chain of `if`s that answered false
/// for everything it had not been told about. A chain of `if`s cannot be complete
/// by construction; a match can, and a new `BuiltinKind` now fails this build
/// until its author says which arm it takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum BuiltinRelease {
    /// The kind owns no storage of its own. Whatever its *fields* own is still
    /// released: the layout walk below is what runs them, which is why an `Option`
    /// of a `String` needs no arm here and a `Mutex` of an `i64` does.
    Nothing,
    /// A table `busty_map_free` takes from the value's one word.
    Map,
    /// A sorted table `busty_btree_free` takes from the value's one word.
    BTree,
    /// A chain of nodes the list's own glue walks.
    List,
    /// A ring `busty_deque_free` takes from the value's one word.
    Deque,
    /// A counted block: the count comes off, and the block goes back at zero.
    Counted { arc: bool },
    /// One block holding the value at offset 0, freed after the value's glue.
    Cell,
    /// The same block, allocated on the first write rather than at construction, so
    /// a value that was never written holds null and there is nothing to release.
    CellIfSet,
    /// A `RefCell` guard: its first field is a reference to the cell's borrow count,
    /// and giving the count back is the whole release. A `Ref` takes one off.
    SharedBorrow,
    /// A `Ref`'s exclusive counterpart: its release clears the count to zero.
    ExclusiveBorrow,
    /// A lock guard's word put back: `shared` gives one reader's count back and the
    /// exclusive arm clears the word. Nothing is freed — a guard owns no block.
    Unlock { shared: bool },
}

fn builtin_release(kind: busty_store::BuiltinKind) -> BuiltinRelease {
    use busty_store::BuiltinKind;
    match kind {
        BuiltinKind::MutexGuard | BuiltinKind::RwLockWriteGuard => BuiltinRelease::Unlock { shared: false },
        BuiltinKind::RwLockReadGuard => BuiltinRelease::Unlock { shared: true },
        BuiltinKind::Ordering
        | BuiltinKind::PoisonError
        | BuiltinKind::Result
        | BuiltinKind::Option
        | BuiltinKind::MapEntry => BuiltinRelease::Nothing,
        // `ManuallyDrop` allocates nothing of its own either — and it is the one
        // kind whose payload is *not* released through it, which is `needs_glue`'s
        // arm rather than a release arm here.
        BuiltinKind::ManuallyDrop => BuiltinRelease::Nothing,
        BuiltinKind::HashMap | BuiltinKind::HashSet => BuiltinRelease::Map,
        BuiltinKind::BTreeMap | BuiltinKind::BTreeSet => BuiltinRelease::BTree,
        BuiltinKind::LinkedList => BuiltinRelease::List,
        BuiltinKind::VecDeque => BuiltinRelease::Deque,
        BuiltinKind::Rc | BuiltinKind::Weak => BuiltinRelease::Counted { arc: false },
        BuiltinKind::Arc => BuiltinRelease::Counted { arc: true },
        BuiltinKind::Mutex | BuiltinKind::RwLock => BuiltinRelease::Cell,
        BuiltinKind::RefGuard => BuiltinRelease::SharedBorrow,
        BuiltinKind::RefMutGuard => BuiltinRelease::ExclusiveBorrow,
        // A `OnceLock` is the same cell, and null until `set` writes one: `new()`
        // allocates nothing, so the release must ask before it frees.
        BuiltinKind::OnceLock => BuiltinRelease::CellIfSet,
    }
}

/// The body of one type's own glue: the type's `Drop::drop` first, then its
/// fields, or the live variant's payload for an enum. Every nested owner is
/// released through `emit_drop`, which calls into another type's glue function.
fn emit_adt_glue(
    item: &CodegenItem<'_>,
    def: DefId,
    pointer: &str,
    temps: &mut TempCounter,
    ir: &mut String,
    glues: &mut Glues,
    plan: Option<&GluePlan>,
) -> Result<(), String> {
    let ty = Ty::Adt(def);
    let Some(layout) = item.layout(def).cloned() else {
        return Err(format!("no layout for def {def}"));
    };
    // A struct's fields are pending the moment its glue is entered, before the
    // value's own `Drop::drop`: rustc drops the fields of a value whose destructor
    // panicked, which is the difference between releasing a `Box` field and losing
    // it. An enum waits for the tag, because which payload is live is what the tag
    // says and a panic before that read leaves it unanswered. A zero-sized value has
    // fields to give up in the same way — they are zero-sized too — and its release
    // is just as interruptible.
    if let Some(plan) = plan.filter(|_| !layout.has_tag) {
        for (_, entry) in plan.fields.iter().filter(|(field, _)| field.variant == 0) {
            { crate::text::w(format_args!("  store i1 true, ptr %{}\n", entry.flag), ir); };
        }
    }
    if let Some(method) = drop_method(item, def) {
        // `Drop::drop(&mut self)`: the value's own address is the receiver.
        { crate::text::w(format_args!("  call void @{}(ptr noundef {})\n", drop_symbol(item, method), pointer), ir); };
    }
    // A map's glue frees the table: the block is the struct's one word, and the
    // runtime takes it from there.
    let builtin = item.builtin_kind(def);
    match builtin.map(builtin_release).unwrap_or(BuiltinRelease::Nothing) {
        BuiltinRelease::Nothing => {}
        BuiltinRelease::Map => {
            let block = temps.next();
            irwrite::load_ty(ir, &block, "ptr", &pointer);
            { crate::text::w(format_args!("  call void @busty_map_free(ptr noundef %{})\n", block), ir); };
        }
        BuiltinRelease::BTree => {
            let block = temps.next();
            irwrite::load_ty(ir, &block, "ptr", &pointer);
            // The table gives back the key buffers it owns before its own blocks go:
            // ownership was decided where the table was created, so the glue needs
            // no per-key loop and no knowledge of the key's shape. A *value* that
            // owns something is released here, through its own type's glue — the one
            // thing the runtime cannot walk.
            if let Some(value) = item.builtin_row(def).and_then(|row| row.args.get(1).copied()) {
                emit_btree_value_drops(item, value, &format!("%{block}"), temps, ir, glues)?;
            }
            { crate::text::w(format_args!("  call void @busty_btree_free(ptr noundef %{})\n", block), ir); };
        }
        // A `RefCell` guard gives its borrow back: the first word is a reference to
        // the cell's count, and the end of the guard's binding takes one off it
        // (`Ref`) or clears it (`RefMut`). The count is a `Cell<isize>` — an
        // eight-byte field at the cell's address — so the store is `i64` at the
        // reference the guard holds, with no type knowledge the guard lacks.
        // A lock guard gives its lock's word back and gives nothing else: the guard's
        // second field is a reference to the handle's own word, so the release is one
        // atomic at the address that field names. A reader's arm gives one count back,
        // and a writer's clears the word — the same store a `Mutex` guard's release
        // makes, because a `Mutex` is a word with the top bit alone.
        BuiltinRelease::Unlock { shared } => {
            let guard_ty = item.llvm(ty);
            let word = temps.next();
            let slot = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr {}, ptr {}, i32 0, i32 1\n", word, guard_ty, pointer), ir); };
            { crate::text::w(format_args!("  %{} = load ptr, ptr %{}\n", slot, word), ir); };
            if shared {
                let previous = temps.next();
                { crate::text::w(format_args!("  %{} = atomicrmw sub ptr %{}, i64 1 seq_cst\n", previous, slot), ir); };
            } else {
                { crate::text::w(format_args!("  store atomic i64 0, ptr %{} seq_cst, align 8\n", slot), ir); };
            }
            return Ok(());
        }
        BuiltinRelease::SharedBorrow | BuiltinRelease::ExclusiveBorrow => {
            let field = temps.next();
            let cell = temps.next();
            let count = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 0\n", field, pointer), ir); };
            { crate::text::w(format_args!("  %{} = load ptr, ptr %{}\n", cell, field), ir); };
            if builtin == Some(busty_store::BuiltinKind::RefGuard) {
                let next = temps.next();
                { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", count, cell), ir); };
                { crate::text::w(format_args!("  %{} = sub i64 %{}, 1\n", next, count), ir); };
                { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", next, cell), ir); };
            } else {
                { crate::text::w(format_args!("  store i64 0, ptr %{}\n", cell), ir); };
            }
        }
        // A list's glue frees its nodes, and only its nodes: the three words are the
        // program's own value, and `clear` empties them.
        BuiltinRelease::List => list::emit_glue(item, def, pointer, temps, ir, glues)?,
        // A deque's glue gives the ring back. The elements are bytes the ring owns,
        // and the checker admits only elements that own nothing, so the block is the
        // whole of what goes.
        BuiltinRelease::Deque => {
            let block = temps.next();
            irwrite::load_ty(ir, &block, "ptr", &pointer);
            { crate::text::w(format_args!("  call void @busty_deque_free(ptr noundef %{})\n", block), ir); };
        }
        // An `Rc` and a `Weak` are one counted handle: the block they name is the
        // allocation, and the count that comes off here is the handle's.
        BuiltinRelease::Counted { arc: false } => {
            let kind = builtin.ok_or("a counted handle with no kind")?;
            let value_ty = item.builtin_row(def).and_then(|row| row.args.first().copied()).unwrap_or(Ty::Unit);
            emit_refcount_release(item, kind, value_ty, pointer, temps, ir, glues, plan)?;
            return Ok(());
        }
        // An `Arc` is one counted handle: the block it names is the allocation, and
        // the count that comes off here is the handle's.
        BuiltinRelease::Counted { arc: true } => {
            let value_ty = item.builtin_row(def).and_then(|row| row.args.first().copied()).unwrap_or(Ty::Unit);
            emit_arc_release(item, value_ty, pointer, temps, ir, glues, plan)?;
            return Ok(());
        }
        // A `Mutex` is one pointer to a cell `Mutex::new` allocated and the value it
        // put in it. The pointer is inert to the field walk below, which is the whole
        // of the leak: the cell and everything the value owns outlive the program that
        // dropped it. The value's own glue runs at the cell's address first, then the
        // cell goes back — the order and the shape a `Box` release already takes, so a
        // panicking destructor still leaves the cell to the caller.
        BuiltinRelease::Cell => {
            let value_ty = item.builtin_row(def).and_then(|row| row.args.first().copied()).unwrap_or(Ty::Unit);
            let block = temps.next();
            irwrite::load_ty(ir, &block, "ptr", &pointer);
            // A `String` payload is a buffer and nothing else, so its release is one
            // `free` of the word the cell starts with — the same arm the counted
            // handle's release carries, and the same reason: there is no binding to
            // free it at and the cell itself holds no glue of its own.
            if matches!(value_ty, Ty::String) {
                let data = temps.next();
                irwrite::load_ty(ir, &data, "ptr", &irwrite::ssa(&block));
                { crate::text::w(format_args!("  call void @free(ptr noundef %{})\n", data), ir); };
            } else if needs_glue(item, value_ty) {
                // A zero-sized payload's destructor runs at the cell's address: the
                // cell is a real block even when the value in it has no bytes.
                emit_drop(item, value_ty, irwrite::ssa(&block), temps, ir, glues)?;
            }
            { crate::text::w(format_args!("  call void @free(ptr %{})\n", block), ir); };
            // The cell's word is emptied once the block is gone, so a second release
            // of this slot frees a null — the same empty handle a guard-less lock has
            // — rather than a block somebody else now owns. The address is taken as a
            // byte cursor: what is cleared is this one word, not the header the value
            // used to sit in.
            let cell = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 0\n", cell, pointer), ir); };
            { crate::text::w(format_args!("  store ptr null, ptr %{}\n", cell), ir); };
            return Ok(());
        }
        // A `OnceLock`'s cell is allocated by the first `set` and not by `new`, so
        // a value nobody wrote holds null and the release has to ask. Everything
        // past the read is the `Cell` arm above: the value's glue at the cell, then
        // the cell back, then the word cleared — which is also what makes the
        // release idempotent for a slot that ran twice.
        BuiltinRelease::CellIfSet => {
            let value_ty = item.builtin_row(def).and_then(|row| row.args.first().copied()).unwrap_or(Ty::Unit);
            let block = temps.next();
            irwrite::load_ty(ir, &block, "ptr", &pointer);
            let absent = temps.next();
            let held = temps.label();
            let done = temps.label();
            { crate::text::w(format_args!("  %{} = icmp eq ptr %{}, null\n", absent, block), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n{}:\n", absent, done, held, held), ir); };
            if matches!(value_ty, Ty::String) {
                let data = temps.next();
                irwrite::load_ty(ir, &data, "ptr", &irwrite::ssa(&block));
                { crate::text::w(format_args!("  call void @free(ptr noundef %{})\n", data), ir); };
            } else if needs_glue(item, value_ty) {
                // A zero-sized payload's destructor runs at the cell's address: the
                // cell is a real block even when the value in it has no bytes.
                emit_drop(item, value_ty, irwrite::ssa(&block), temps, ir, glues)?;
            }
            { crate::text::w(format_args!("  call void @free(ptr %{})\n", block), ir); };
            let cell = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 0\n", cell, pointer), ir); };
            { crate::text::w(format_args!("  store ptr null, ptr %{}\n", cell), ir); };
            { crate::text::w(format_args!("  br label %{}\n{}:\n", done, done), ir); };
            return Ok(());
        }
    }
    if layout.is_zst() {
        // A zero-sized value's fields have no bytes either, so every one of them
        // sits at the address this glue was handed — the dangling one rustc passes
        // — and a field that owns a destructor runs there, after the value's own
        // `Drop::drop` above and in declaration order. `struct Pair(Guard, Guard);`
        // runs both.
        for field_ty in layout.variants.first().map(|variant| variant.fields.clone()).unwrap_or_default().iter() {
            if !needs_glue(item, *field_ty) {
                continue;
            }
            let entry = plan.and_then(|plan| plan.entry(&GlueField { variant: 0, slot: None, release: RecordRelease::Value(*field_ty) }));
            emit_field_release(item, RecordRelease::Value(*field_ty), pointer, entry, temps, ir, glues)?;
        }
        return Ok(());
    }
    if !layout.has_tag {
        for (field, field_ty) in layout.variants.first().map(|variant| variant.fields.clone()).unwrap_or_default().iter().enumerate() {
            if !needs_glue(item, *field_ty) {
                continue;
            }
            // Declaration order is the release order rustc gives a struct's fields;
            // the address is the member's, which rustc's layout may have moved.
            let Some(slot) = layout.llvm_index(0, field as u32, item.layouts, item.tuples, item.pointees) else {
                return Err(format!("no slot for field {field} of `{}`", ty.name()));
            };
            let address = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr {}, i32 0, i32 {}\n", address, item.llvm(ty), pointer, slot), ir); };
            let entry = plan.and_then(|plan| plan.entry(&GlueField { variant: 0, slot: Some(slot), release: RecordRelease::Value(*field_ty) }));
            emit_field_release(item, RecordRelease::Value(*field_ty), &irwrite::ssa(&address), entry, temps, ir, glues)?;
        }
        return Ok(());
    }
    // An enum: only the live variant's payload is dropped, so the tag decides
    // which fields run.
    let arm_glues: Vec<bool> = layout
        .variants
        .iter()
        .map(|variant| variant.fields.iter().any(|field| needs_glue(item, *field)))
        .collect();
    if !arm_glues.iter().any(|arm| *arm) {
        return Ok(());
    }
    let tag = temps.next();
    irwrite::load_ty(ir, &tag, "i32", &pointer);
    let end = temps.label();
    let labels: Vec<String> = (0..layout.variants.len()).map(|_| temps.label()).collect();
    let arms: Vec<String> = labels
        .iter()
        .enumerate()
        .map(|(index, label)| format!("i32 {index}, label %{label}"))
        .collect();
    { crate::text::w(format_args!("  switch i32 %{}, label %{} [ {} ]\n", tag, end, arms.join(" ")), ir); };
    for (index, variant) in layout.variants.iter().enumerate() {
        ir.push_str(&format!("{label}:\n", label = labels[index]));
        // Only the live arm's fields are pending: the other arms' entries stay
        // false, so the cleanup leaves their slots alone.
        if let Some(plan) = plan {
            for (_, entry) in plan.fields.iter().filter(|(field, _)| field.variant == index) {
                { crate::text::w(format_args!("  store i1 true, ptr %{}\n", entry.flag), ir); };
            }
        }
        for (field, field_ty) in variant.fields.iter().enumerate() {
            if !needs_glue(item, *field_ty) {
                continue;
            }
            let Some(slot) = layout.llvm_index(index as u32, field as u32, item.layouts, item.tuples, item.pointees) else {
                return Err(format!("no slot for field {field} of variant {index}"));
            };
            let address = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr {}, i32 0, i32 {}\n", address, item.llvm(ty), pointer, slot), ir); };
            let entry = plan.and_then(|plan| plan.entry(&GlueField { variant: index, slot: Some(slot), release: RecordRelease::Value(*field_ty) }));
            emit_field_release(item, RecordRelease::Value(*field_ty), &irwrite::ssa(&address), entry, temps, ir, glues)?;
        }
        { crate::text::w(format_args!("  br label %{}\n", end), ir); };
    }
    { crate::text::w(format_args!("{}:\n", end), ir); };
    Ok(())
}

/// One cleanup, run by the walker: every value the record still says is held,
/// in the order the record lists them, each read through the record the walker
/// carries in. A drop flag is loaded rather than assumed, because the panic may
/// have happened before a binding was written or after one was moved out of — and
/// it is cleared before the glue runs, so a `Drop::drop` that panics releases its
/// value once.
///
/// A frame's cleanup and a glue's are the same walk over the same record shape.
/// That is the whole reason a glue pushes a record: entering the glue is one call,
/// and the caller's flag for the value is false before it, so nothing above the
/// glue can name the fields the glue is half way through.
fn emit_record_cleanup(
    item: &CodegenItem<'_>,
    entries: &[(RecordRelease, bool, bool)],
    record: &str,
    record_ty: &str,
    temps: &mut TempCounter,
    ir: &mut String,
    glues: &mut Glues,
) -> Result<(), String> {
    ir.push_str("  br label %u0\n");
    for (index, (ty, has_flag, has_cursor)) in entries.iter().enumerate() {
        let next = format!("u{}", index + 1);
        { crate::text::w(format_args!("u{}:\n", index), ir); };
        let slot = temps.next();
        { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr {}, i32 0, i32 2, i32 {}\n", slot, record_ty, record, index), ir); };
        let address = temps.next();
        irwrite::load_ty(ir, &address, "ptr", &irwrite::ssa(&slot));
        if !has_flag {
            // A temporary a `for` copied its vector into carries no flag and does
            // carry a cursor: the elements it has already taken are not its own, and
            // a release that starts at the front would give them a second drop.
            emit_record_release(
                item,
                *ty,
                &irwrite::ssa(&address),
                has_cursor.then_some(index),
                index,
                record,
                record_ty,
                temps,
                ir,
                glues,
            )?;
            { crate::text::w(format_args!("  br label %{}\n", next), ir); };
            continue;
        }
        let flag_slot = temps.next();
        { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr {}, i32 0, i32 3, i32 {}\n", flag_slot, record_ty, record, index), ir); };
        let flag_at = temps.next();
        irwrite::load_ty(ir, &flag_at, "ptr", &irwrite::ssa(&flag_slot));
        let held = temps.next();
        irwrite::load_ty(ir, &held, "i1", &irwrite::ssa(&flag_at));
        { crate::text::w(format_args!("  br i1 %{}, label %d{}, label %{}\n", held, index, next), ir); };
        { crate::text::w(format_args!("d{}:\n", index), ir); };
        { crate::text::w(format_args!("  store i1 false, ptr %{}\n", flag_at), ir); };
        emit_record_release(
            item,
            *ty,
            &irwrite::ssa(&address),
            has_cursor.then_some(index),
            index,
            record,
            record_ty,
            temps,
            ir,
            glues,
        )?;
        { crate::text::w(format_args!("  br label %{}\n", next), ir); };
    }
    { crate::text::w(format_args!("u{}:\n  ret void\n", entries.len()), ir); };
    Ok(())
}

/// The release one record entry stands for, from the cursor the record carries for
/// it when it carries one.
#[allow(clippy::too_many_arguments)]
fn emit_record_release(
    item: &CodegenItem<'_>,
    release: RecordRelease,
    address: &str,
    cursor_index: Option<usize>,
    index: usize,
    record: &str,
    record_ty: &str,
    temps: &mut TempCounter,
    ir: &mut String,
    glues: &mut Glues,
) -> Result<(), String> {
    let cursor = cursor_index.map(|_| emit_unwind_cursor(index, true, record, record_ty, temps, ir));
    match release {
        // A vector resumes at its own cursor: the flag says the buffer is still
        // this binding's, and the cursor says how much of it an interrupted release
        // already gave back.
        RecordRelease::Value(Ty::Vec { elem }) => {
            let cursor = cursor.flatten();
            emit_vec_element_drops(item, elem_ty(item, elem), address, cursor.as_deref(), temps, ir, glues)?;
            emit_unwind_free(address, temps, ir);
        }
        // An array's elements are one loop with a cursor of their own, for the same
        // reason: a shape with a thousand of them must not carry a thousand record
        // slots.
        RecordRelease::Value(Ty::Array { elem, len }) => {
            let cursor = cursor.flatten();
            emit_array_element_drops(item, elem_ty(item, elem), len, address, cursor.as_deref(), temps, ir, glues)?;
        }
        // The handle's tail, read from the handle's own address: the weak count, and
        // the block when it was the last. A block freed twice is memory corruption,
        // so the entry's flag — cleared before this runs — is what makes the normal
        // path and this one exclusive.
        RecordRelease::HandleTail { value } => {
            let (_, weak_at) = count_offsets(item, value, &address, temps, ir);
            let block = temps.next();
            irwrite::load_ty(ir, &block, "ptr", &address);
            let slot = temps.next();
            let previous = temps.next();
            let last = temps.next();
            let freed = temps.label();
            let done = temps.label();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr %{}, i64 {}\n", slot, block, weak_at), ir); };
            // An `Arc`'s weak count is atomic — a `Weak` on another thread may be
            // releasing the same word — and an `Rc`'s is not, but one `atomicrmw`
            // is correct for both and the block is one shape.
            { crate::text::w(format_args!("  %{} = atomicrmw sub ptr %{}, i64 1 seq_cst\n", previous, slot), ir); };
            { crate::text::w(format_args!("  %{} = icmp eq i64 %{}, 1\n", last, previous), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", last, freed, done), ir); };
            { crate::text::w(format_args!("{}:\n", freed), ir); };
            { crate::text::w(format_args!("  call void @free(ptr %{})\n", block), ir); };
            { crate::text::w(format_args!("  br label %{}\n", done), ir); };
            { crate::text::w(format_args!("{}:\n", done), ir); };
        }
        RecordRelease::Value(ty) => emit_drop(item, ty, address.to_owned(), temps, ir, glues)?,
    }
    Ok(())
}

/// The record slot that holds one entry's release cursor, as the address of the
/// word the release advances — or nothing when the entry carries no cursor and the
/// release starts at the first element.
fn emit_unwind_cursor(
    index: usize,
    has_cursor: bool,
    record: &str,
    record_ty: &str,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Option<String> {
    if !has_cursor {
        return None;
    }
    let cursor_slot = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr {}, i32 0, i32 4, i32 {}\n", cursor_slot, record_ty, record, index), ir); };
    let cursor_at = temps.next();
    irwrite::load_ty(ir, &cursor_at, "ptr", &irwrite::ssa(&cursor_slot));
    Some(irwrite::ssa(&cursor_at))
}

/// The buffer of a vector whose elements unwinding has just released: back to the
/// allocator, and the words with it so a later release finds nothing.
fn emit_unwind_free(address: &str, temps: &mut TempCounter, ir: &mut String) {
    let data_slot = temps.next();
    ir.push_str(&format!(
        "  %{data_slot} = getelementptr inbounds {{ ptr, i64, i64 }}, ptr {address}, i32 0, i32 0\n"
    ));
    let data = temps.next();
    irwrite::load_ty(ir, &data, "ptr", &irwrite::ssa(&data_slot));
    { crate::text::w(format_args!("  call void @free(ptr noundef %{})\n", data), ir); };
    { crate::text::w(format_args!("  store ptr null, ptr %{}\n", data_slot), ir); };
    let len_slot = temps.next();
    ir.push_str(&format!(
        "  %{len_slot} = getelementptr inbounds {{ ptr, i64, i64 }}, ptr {address}, i32 0, i32 1\n"
    ));
    { crate::text::w(format_args!("  store i64 0, ptr %{}\n", len_slot), ir); };
    let cap_slot = temps.next();
    ir.push_str(&format!(
        "  %{cap_slot} = getelementptr inbounds {{ ptr, i64, i64 }}, ptr {address}, i32 0, i32 2\n"
    ));
    { crate::text::w(format_args!("  store i64 0, ptr %{}\n", cap_slot), ir); };
}

/// One bounds-checked element address: `base[index]` after the check that the
/// index is inside the base's length, with the failure path panicking in rustc's
/// words and exiting 101.
fn checked_element(
    item: &CodegenItem<'_>,
    base: &Place,
    index: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
    at: &str,
) -> Result<(String, Ty), String> {
    let (index_value, _) = value_of(item, index, temps, ir)?;
    let (data, len, elem) = sequence_parts(item, base, temps, ir)?;
    let ok = temps.next();
    ir.push_str("  %");
    ir.push_str(&ok);
    ir.push_str(" = icmp ult i64 ");
    ir.push_str(&index_value);
    ir.push_str(", ");
    ir.push_str(&len);
    ir.push_str("\n  br i1 %");
    ir.push_str(&ok);
    ir.push_str(", label %");
    ir.push_str(&ok);
    ir.push_str(".in, label %");
    ir.push_str(&ok);
    ir.push_str(".out\n");
    // The failure path panics in rustc's words; both blocks are named for the
    // check so a module reads top to bottom.
    ir.push_str(&ok);
    ir.push_str(".out:\n  call void @busty_panic_index(i64 ");
    ir.push_str(&len);
    ir.push_str(", i64 ");
    ir.push_str(&index_value);
    ir.push_str(", ptr ");
    ir.push_str(at);
    ir.push_str(")\n  unreachable\n");
    ir.push_str(&ok);
    ir.push_str(".in:\n");
    let element = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr {}, i64 {}\n", element, item.value_llvm(elem), data, index_value), ir); };
    Ok((irwrite::ssa(&element), elem))
}

/// A place holding an array or a slice, as the pointer to its first element and
/// its length as an SSA `i64`. An array's length is the constant its type fixed;
/// a slice's is the second word of its fat pointer.
fn sequence_parts(
    item: &CodegenItem<'_>,
    place: &Place,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(String, String, Ty), String> {
    let (pointer, ty) = place_address(item, place, temps, ir)?;
    match ty {
        Ty::Array { elem, len } => {
            let data = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr {}, i64 0, i64 0\n", data, item.llvm(ty), pointer), ir); };
            Ok((irwrite::ssa(&data), len.to_string(), elem_ty(item, elem)))
        }
        // A `str` is the same two words a slice is: a pointer to the bytes and
        // their count.
        Ty::Slice { elem: _, .. } | Ty::Str | Ty::StrMut => {
            let elem = match ty {
                Ty::Slice { elem, .. } => elem_ty(item, elem),
                _ => Ty::Int(busty_store::IntTy::U8),
            };
            let slot = temps.next();
            irwrite::gep(ir, &slot, item, ty, &pointer);
            ir.push_str(", i32 0, i32 0\n");
            let data = temps.next();
            irwrite::load_ty(ir, &data, "ptr", &irwrite::ssa(&slot));
            let length_slot = temps.next();
            ir.push_str(&format!(
                "  %{length_slot} = getelementptr inbounds {{ ptr, i64 }}, ptr {pointer}, i32 0, i32 1\n"
            ));
            let length = temps.next();
            irwrite::load_ty(ir, &length, "i64", &irwrite::ssa(&length_slot));
            Ok((irwrite::ssa(&data), irwrite::ssa(&length), elem))
        }
        // A boxed slice is the same two words again, with the block's address in
        // the first: `boxed.len()`, `boxed[i]` and a subslice of it read them
        // exactly as a slice's fat pointer is read. `Box<str>` is that pair whose
        // bytes are text, so `boxed.as_bytes()` reads through the same arm.
        Ty::BoxSlice { .. } | Ty::BoxStr => {
            let slot = temps.next();
            irwrite::gep(ir, &slot, item, ty, &pointer);
            ir.push_str(", i32 0, i32 0\n");
            let data = temps.next();
            irwrite::load_ty(ir, &data, "ptr", &irwrite::ssa(&slot));
            let length_slot = temps.next();
            ir.push_str(&format!(
                "  %{length_slot} = getelementptr inbounds {{ ptr, i64 }}, ptr {pointer}, i32 0, i32 1\n"
            ));
            let length = temps.next();
            irwrite::load_ty(ir, &length, "i64", &irwrite::ssa(&length_slot));
            let elem = match ty {
                Ty::BoxSlice { elem } => elem_ty(item, elem),
                _ => Ty::Int(busty_store::IntTy::U8),
            };
            Ok((irwrite::ssa(&data), irwrite::ssa(&length), elem))
        }
        // A vector's buffer and its live length are the same pair a slice's fat
        // pointer is, so an index, a subslice and a `for` over one are the array's
        // shapes over a third source of the two words.
        Ty::Vec { elem } => {
            let (_, len_slot, _, ptr_slot) = vec_words(item, place, temps, ir)?;
            let data = temps.next();
            irwrite::load_ty(ir, &data, "ptr", &ptr_slot);
            let length = temps.next();
            irwrite::load_ty(ir, &length, "i64", &len_slot);
            Ok((irwrite::ssa(&data), irwrite::ssa(&length), elem_ty(item, elem)))
        }
        // A place that is itself an address — `&v[i]`, `for x in &v`, a method
        // receiver taken of an element — names its bytes one step away: the
        // pointee's own shape is what a length or an index reads.
        Ty::PrimRef { elem, .. } | Ty::RawPtr { elem, .. } => {
            let mut pointee = Place { local: place.local, projections: place.projections.clone() };
            pointee.projections.push(Projection::Deref);
            let _ = elem;
            sequence_parts(item, &pointee, temps, ir)
        }
        // A `String` is a buffer and a length exactly as a `u8` vector is.
        Ty::String => {
            let (_, len_slot, _, ptr_slot) = vec_words(item, place, temps, ir)?;
            let data = temps.next();
            irwrite::load_ty(ir, &data, "ptr", &ptr_slot);
            let length = temps.next();
            irwrite::load_ty(ir, &length, "i64", &len_slot);
            Ok((irwrite::ssa(&data), irwrite::ssa(&length), Ty::Int(busty_store::IntTy::U8)))
        }
        // `&[T; N]`: a pointer to the array, so the value at that address is the
        // array and its length is the type's. This is the receiver
        // `include_bytes!("…").len()` has — a byte string literal is a reference
        // to its bytes — and rustc reads the length through the deref.
        Ty::RefTo { pointee, .. } => match item.pointees.get(pointee as usize).copied() {
            Some(Ty::Array { elem, len }) => {
                let data = temps.next();
                irwrite::load_ty(ir, &data, "ptr", &pointer);
                Ok((irwrite::ssa(&data), len.to_string(), elem_ty(item, elem)))
            }
            // `&Vec<T>`, `&[T]` and `&String` name their two words one step away,
            // exactly as `&[T; N]` names its data one step away: the reference
            // holds the address of the value that holds them, so the walk steps
            // through the deref and reads the pointee's own shape. A call's answer
            // is the place this reaches — `pass_through(&v).len()` over a binding
            // already went through the vector's own row, because a named `let`
            // materialises it.
            Some(Ty::Vec { .. } | Ty::Slice { .. } | Ty::BoxSlice { .. } | Ty::String) => {
                let mut pointee_place = Place { local: place.local, projections: place.projections.clone() };
                pointee_place.projections.push(Projection::Deref);
                sequence_parts(item, &pointee_place, temps, ir)
            }
            _ => Err(format!("a `{}` indexed or sliced: only an array, a slice and a vector are one", ty.name())),
        },
        other => Err(format!("a `{}` indexed or sliced: only an array, a slice and a vector are one", other.name())),
    }
}

/// A `Vec` place as its three words' addresses: the buffer, the length and the
/// capacity. The order is the type's, so a place with projections walks to the
/// vector first and then to the word, which is what lets a vector in a struct
/// field work the same as one in a local.
fn vec_words(
    item: &CodegenItem<'_>,
    place: &Place,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(String, String, String, String), String> {
    let (pointer, ty) = place_address(item, place, temps, ir)?;
    if !matches!(ty, Ty::Vec { .. } | Ty::String) {
        return Err(format!("the words of a `{}`, which is not a vector", ty.name()));
    }
    let (data, len, cap) = vec_words_at(&pointer, temps, ir);
    Ok((data.clone(), len, cap, data))
}

/// The three words of a vector whose header sits at `pointer`: the buffer, the
/// length and the capacity, each as an address. Codegen reaches a vector by its
/// place almost every time, and by a pointer alone when the header is a struct's
/// field and there is no place to name.
fn vec_words_at(pointer: &str, temps: &mut TempCounter, ir: &mut String) -> (String, String, String) {
    let mut slots = Vec::with_capacity(3);
    for word in 0..3 {
        let slot = temps.next();
        ir.push_str(&format!(
            "  %{slot} = getelementptr inbounds {{ ptr, i64, i64 }}, ptr {pointer}, i32 0, i32 {word}\n"
        ));
        slots.push(irwrite::ssa(&slot));
    }
    let cap = slots.pop().expect("three words");
    let len = slots.pop().expect("three words");
    let data = slots.pop().expect("three words");
    (data, len, cap)
}

/// Release a vector whose header sits at `pointer`: the glue of every element from
/// the release's cursor on, then the buffer back to the allocator.
///
/// `cursor` is the address of an i64 holding the first element still the vector's.
/// It is what keeps a release from giving an element back twice: the elements
/// before it are a by-value `for`'s bindings, which released them where they were
/// dropped, and a destructor that panicked left it past itself. `None` starts a
/// release of its own at the first element.
/// The entries' values, released through their own glue before the table's blocks
/// go back.
///
/// A `BTreeMap`'s value column holds whatever the value is, and a value that owns
/// a buffer — a `String`, a `Vec`, an enum of them, which is serde_json's `Value` —
/// is released by its own glue and not by the runtime: the runtime knows a value's
/// width, never its shape. So the release is one loop over the entries the table
/// holds, each value dropped where it lies, and then the runtime takes the key
/// buffers and the two columns.
///
/// The cursor is a frame slot advanced **before** a value's glue runs, the same
/// rule the vector's loop keeps: a destructor that panics counts as having
/// released its value, so a release resumed at the panic does not drop it twice.
pub(crate) fn emit_btree_value_drops(
    item: &CodegenItem<'_>,
    value: Ty,
    block: &str,
    temps: &mut TempCounter,
    ir: &mut String,
    glues: &mut Glues,
) -> Result<(), String> {
    if !sequence_element_glue(item, value) {
        return Ok(());
    }
    let len = temps.next();
    crate::text::w(format_args!("  %{len} = call i64 @busty_btree_len(ptr noundef {block})\n"), ir);
    let slot = temps.slot("i64");
    crate::text::w(format_args!("  store i64 0, ptr %{slot}\n"), ir);
    let cursor = irwrite::ssa(&slot);
    let head = temps.next();
    let body = temps.next();
    let done = temps.next();
    crate::text::w(format_args!("  br label %{head}\n{head}:\n"), ir);
    let at = temps.next();
    irwrite::load_ty(ir, &at, "i64", &cursor);
    let has = temps.next();
    crate::text::w(format_args!("  %{has} = icmp ult i64 %{at}, %{len}\n"), ir);
    crate::text::w(format_args!("  br i1 %{has}, label %{body}, label %{done}\n{body}:\n"), ir);
    let address = temps.next();
    crate::text::w(format_args!("  %{address} = call ptr @busty_btree_val_at(ptr noundef {block}, i64 %{at})\n"), ir);
    let next = temps.next();
    crate::text::w(format_args!("  %{next} = add i64 %{at}, 1\n"), ir);
    crate::text::w(format_args!("  store i64 %{next}, ptr %{slot}\n"), ir);
    emit_drop(item, value, irwrite::ssa(&address), temps, ir, glues)?;
    crate::text::w(format_args!("  br label %{head}\n"), ir);
    crate::text::w(format_args!("{done}:\n"), ir);
    Ok(())
}

fn emit_vec_release(
    item: &CodegenItem<'_>,
    elem: ElemTy,
    pointer: &str,
    cursor: Option<&str>,
    temps: &mut TempCounter,
    ir: &mut String,
    glues: &mut Glues,
) -> Result<(), String> {
    emit_vec_element_drops(item, elem_ty(item, elem), pointer, cursor, temps, ir, glues)?;
    let (data_slot, len_slot, cap_slot) = vec_words_at(pointer, temps, ir);
    let data = temps.next();
    irwrite::load_ty(ir, &data, "ptr", &data_slot);
    { crate::text::w(format_args!("  call void @free(ptr noundef %{})\n", data), ir); };
    // The words go with the buffer: a second release of this slot — the frame's
    // unwind walk over a vector whose loop already released it, a drop flag that
    // says empty — finds nothing to free rather than memory that is somebody else's.
    // One word at a time, each into its own field: a whole-header store is 24 bytes
    // through a name the store-width check reads as one field of it.
    { crate::text::w(format_args!("  store ptr null, ptr {}\n", data_slot), ir); };
    { crate::text::w(format_args!("  store i64 0, ptr {}\n", len_slot), ir); };
    { crate::text::w(format_args!("  store i64 0, ptr {}\n", cap_slot), ir); };
    Ok(())
}

/// The live elements' glue, from the release's cursor on, read at the vector's
/// words. One IR loop: the element type is a struct or an enum with glue of its
/// own, or a box, and the loop is the only place that knows how many there are.
///
/// The cursor is advanced **before** an element's glue runs, which is the whole
/// reason it is a word in the frame and not a loop variable: a destructor that
/// panics counts as having released its element, so the walk that resumes this
/// release at the panic — the frame's unwind cleanup, which reads the same word —
/// starts at the element after it. Advancing afterwards would give that element a
/// second drop, and its payload a second `free`.
fn emit_vec_element_drops(
    item: &CodegenItem<'_>,
    elem_ty: Ty,
    pointer: &str,
    cursor: Option<&str>,
    temps: &mut TempCounter,
    ir: &mut String,
    glues: &mut Glues,
) -> Result<(), String> {
    if !sequence_element_glue(item, elem_ty) {
        return Ok(());
    }
    let (data_slot, len_slot, _) = vec_words_at(pointer, temps, ir);
    let len = temps.next();
    irwrite::load_ty(ir, &len, "i64", &len_slot);
    let data = temps.next();
    irwrite::load_ty(ir, &data, "ptr", &data_slot);
    let cursor = match cursor {
        Some(cursor) => cursor.to_owned(),
        None => {
            let slot = temps.slot("i64");
            { crate::text::w(format_args!("  store i64 0, ptr %{}\n", slot), ir); };
            irwrite::ssa(&slot)
        }
    };
    let head = temps.next();
    let body = temps.next();
    let done = temps.next();
    { crate::text::w(format_args!("  br label %{}\n{}:\n", head, head), ir); };
    let at = temps.next();
    irwrite::load_ty(ir, &at, "i64", &cursor);
    let has = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ult i64 %{}, %{}\n", has, at, len), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n{}:\n", has, body, done, body), ir); };
    // A zero-sized element has no address of its own: every one of them sits at the
    // buffer, and its glue never reads a field.
    let element = match item.llvm(elem_ty).as_str() {
        "void" => irwrite::ssa(&data),
        shape => {
            let address = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr %{}, i64 %{}\n", address, shape, data, at), ir); };
            irwrite::ssa(&address)
        }
    };
    let next = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", next, at), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", next, cursor), ir); };
    emit_drop(item, elem_ty, element, temps, ir, glues)?;
    { crate::text::w(format_args!("  br label %{}\n", head), ir); };
    { crate::text::w(format_args!("{}:\n", done), ir); };
    Ok(())
}

/// An array's elements' glue, from the release's cursor on: one loop over a
/// constant bound. It is the vector's loop with the length fixed — an array cannot
/// own a buffer, so there is nothing to free and the cursor exists only so an
/// interrupted release can resume at the element after the one whose destructor
/// panicked.
#[allow(clippy::too_many_arguments)]
fn emit_array_element_drops(
    item: &CodegenItem<'_>,
    elem_ty: Ty,
    len: u64,
    pointer: &str,
    cursor: Option<&str>,
    temps: &mut TempCounter,
    ir: &mut String,
    glues: &mut Glues,
) -> Result<(), String> {
    if !sequence_element_glue(item, elem_ty) || len == 0 {
        return Ok(());
    }
    // A frame that reaches here with no cursor of its own starts at the first
    // element: its slot is this cleanup's, zeroed where it is declared.
    let cursor = match cursor {
        Some(cursor) => cursor.to_owned(),
        None => {
            let slot = temps.slot("i64");
            { crate::text::w(format_args!("  store i64 0, ptr %{}\n", slot), ir); };
            irwrite::ssa(&slot)
        }
    };
    let head = temps.next();
    let body = temps.next();
    let done = temps.next();
    { crate::text::w(format_args!("  br label %{}\n{}:\n", head, head), ir); };
    let at = temps.next();
    irwrite::load_ty(ir, &at, "i64", &cursor);
    let has = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ult i64 %{}, {}\n", has, at, len), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n{}:\n", has, body, done, body), ir); };
    let element = match item.llvm(elem_ty).as_str() {
        "void" => pointer.to_owned(),
        shape => {
            let address = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr inbounds [{} x {}], ptr {}, i64 0, i64 %{}\n", address, len, shape, pointer, at), ir); };
            irwrite::ssa(&address)
        }
    };
    let next = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", next, at), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", next, cursor), ir); };
    emit_drop(item, elem_ty, element, temps, ir, glues)?;
    { crate::text::w(format_args!("  br label %{}\n", head), ir); };
    { crate::text::w(format_args!("{}:\n", done), ir); };
    Ok(())
}

/// `v.push(x)`: the value goes at the length, and when the length has caught the
/// capacity the buffer is reallocated to twice the capacity — or to the smallest
/// non-zero capacity for the element's size, whichever is larger, which is the
/// growth `std` states: 8 elements when an element is one byte, 4 when it is at
/// most 1,024 bytes, and 1 above that.
/// Grow `v`'s buffer until it holds `needed` elements.
///
/// One policy for every caller that grows a vector — `push` for one more than the
/// length, `reserve` for the length plus the ask. Doubling is the ask unless the
/// ask is larger, and a fresh vector starts at the smallest non-zero capacity, so
/// `push` and `reserve` cannot disagree about what growth means or which element
/// size the bytes are counted in.
fn emit_vec_ensure(
    item: &CodegenItem<'_>,
    base: &Place,
    needed: &str,
    elem: ElemTy,
    temps: &mut TempCounter,
    ir: &mut String,
    at: &str,
) -> Result<(), String> {
    // An element with no bytes has no buffer to grow: every element address is the
    // buffer's own (the stride is zero) and the length is the count, so `push`
    // never asks for capacity and `malloc(0)` is never called — the allocation this
    // build has corrupted the heap with twice, once through a `reserve` sized from
    // the count's width.
    if elem_bytes(item, elem) == 0 {
        return Ok(());
    }
    let (_, _, cap_slot, ptr_slot) = vec_words(item, base, temps, ir)?;
    let cap = temps.next();
    irwrite::load_ty(ir, &cap, "i64", &cap_slot);
    let enough = temps.next();
    { crate::text::w(format_args!("  %{} = icmp uge i64 %{}, {}\n", enough, cap, needed), ir); };
    let grow = temps.next();
    let done = temps.next();
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", enough, done, grow), ir); };
    { crate::text::w(format_args!("{}:\n", grow), ir); };
    let doubled = temps.next();
    { crate::text::w(format_args!("  %{} = shl i64 %{}, 1\n", doubled, cap), ir); };
    let smallest = temps.next();
    let min = min_non_zero_cap(elem_bytes(item, elem));
    { crate::text::w(format_args!("  %{} = icmp ult i64 %{}, {}\n", smallest, doubled, min), ir); };
    let floored = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i64 {}, i64 %{}\n", floored, smallest, min, doubled), ir); };
    let short = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ult i64 %{}, {}\n", short, floored, needed), ir); };
    let want = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i64 {}, i64 %{}\n", want, short, needed, floored), ir); };
    let bytes = allocation_bytes(item, &irwrite::ssa(&want), elem, temps, ir, at);
    let old = temps.next();
    irwrite::load_ty(ir, &old, "ptr", &ptr_slot);
    let buffer = temps.next();
    { crate::text::w(format_args!("  %{} = call ptr @realloc(ptr noundef %{}, i64 noundef {})\n", buffer, old, bytes), ir); };
    checked_allocation(&irwrite::ssa(&buffer), temps, ir);
    { crate::text::w(format_args!("  store ptr %{}, ptr {}\n", buffer, ptr_slot), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", want, cap_slot), ir); };
    { crate::text::w(format_args!("  br label %{}\n", done), ir); };
    { crate::text::w(format_args!("{}:\n", done), ir); };
    Ok(())
}

fn emit_push(
    item: &CodegenItem<'_>,
    base: &Place,
    value: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
    place: &str,
) -> Result<(), String> {
    let (written, ty) = value_of(item, value, temps, ir)?;
    // The element is the *vector's*, never the value's: a container element is
    // pushed as its three words, and a zero-sized one has no value at all to store
    // (it reaches here as `()`, whose LLVM text is `void` — a store no assembler
    // takes). Asking the place is also what keeps the stride and the allocation on
    // one answer, the way `reserve` must.
    let (_, place_ty) = place_address(item, base, temps, ir)?;
    let Ty::Vec { elem: vec_elem } = place_ty else {
        return Err(format!("a push onto `{}`, which holds no vector", place_ty.name()));
    };
    if elem_bytes(item, vec_elem) == 0 {
        // No storage is written and no capacity is asked for: the length is the
        // count, which is the whole of what a vector of nothing holds.
        let (_, len_slot, _, _) = vec_words(item, base, temps, ir)?;
        let len = temps.next();
        irwrite::load_ty(ir, &len, "i64", &len_slot);
        let next = temps.next();
        { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", next, len), ir); };
        { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", next, len_slot), ir); };
        return Ok(());
    }
    let elem = ty;
    let (_, len_slot, _, _) = vec_words(item, base, temps, ir)?;
    let len = temps.next();
    irwrite::load_ty(ir, &len, "i64", &len_slot);
    let needed = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", needed, len), ir); };
    emit_vec_ensure(item, base, &irwrite::ssa(&needed), vec_elem, temps, ir, place)?;
    let (_, _, _, ptr_slot) = vec_words(item, base, temps, ir)?;
    let data = temps.next();
    irwrite::load_ty(ir, &data, "ptr", &ptr_slot);
    let at = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr %{}, i64 %{}\n", at, item.llvm(elem), data, len), ir); };
    { crate::text::w(format_args!("  store {} {}, ptr %{}\n", item.llvm(elem), written, at), ir); };
    let next = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", next, len), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", next, len_slot), ir); };
    Ok(())
}


/// A vector's header, read: where it is, its buffer, its length, the words'
/// addresses, and the element the *vector's own place* names.
///
/// Every statement in the splitting family takes its element from here and not
/// from an operand: `reserve` sized from a `usize` count once allocated half of
/// what a 16-byte element needed, and every shift counts bytes in this number.
struct VecHeader {
    /// The place the header itself sits at, which is where a release walks from.
    header: String,
    data: String,
    len: String,
    len_slot: String,
    data_slot: String,
    elem: ElemTy,
}

fn vec_header(
    item: &CodegenItem<'_>,
    base: &Place,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<VecHeader, String> {
    let (header, ty) = place_address(item, base, temps, ir)?;
    let Ty::Vec { elem } = ty else {
        return Err(format!("a vector statement on `{}`, which holds no vector", ty.name()));
    };
    let (data_slot, len_slot, _) = vec_words_at(&header, temps, ir);
    let data = temps.next();
    irwrite::load_ty(ir, &data, "ptr", &data_slot);
    let len = temps.next();
    irwrite::load_ty(ir, &len, "i64", &len_slot);
    Ok(VecHeader { header, data: irwrite::ssa(&data), len: irwrite::ssa(&len), len_slot, data_slot, elem })
}

/// The address of the element at `index` in a buffer, at the element's own stride.
fn element_address(
    item: &CodegenItem<'_>,
    elem_ty: Ty,
    data: &str,
    index: &str,
    temps: &mut TempCounter,
    ir: &mut String,
) -> String {
    let at = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr {}, i64 {}\n", at, item.value_llvm(elem_ty), data, index), ir); };
    irwrite::ssa(&at)
}

/// `count` elements' bytes, with no capacity check: a shift inside a buffer that
/// already holds them cannot overflow.
fn shift_bytes(
    item: &CodegenItem<'_>,
    elem_ty: Ty,
    count: &str,
    temps: &mut TempCounter,
    ir: &mut String,
) -> String {
    let size = ty_shape(item, elem_ty).0;
    let bytes = temps.next();
    { crate::text::w(format_args!("  %{} = mul i64 {}, {}\n", bytes, count, size), ir); };
    irwrite::ssa(&bytes)
}

/// `v.truncate(n)`: the elements from `n` on are released, and the length becomes
/// the smaller of `n` and the length — a `n` at or past the end leaves every
/// element alone.
///
/// The release starts at the binding's own cursor, the word `clear` and a vector's
/// end of life also resume from: a destructor that panics leaves the cursor past
/// itself, so the frame's walk finishes the release instead of giving the elements
/// it already freed a second drop.
fn emit_vec_truncate(
    item: &CodegenItem<'_>,
    base: &Place,
    len: &Operand,
    elem: ElemTy,
    from: Local,
    temps: &mut TempCounter,
    ir: &mut String,
    glues: &mut Glues,
) -> Result<(), String> {
    let (just, _) = value_of(item, len, temps, ir)?;
    let header = vec_header(item, base, temps, ir)?;
    if header.elem != elem {
        return Err(format!("a truncate of a `Vec<{:?}>` at an element of `{elem:?}`", header.elem));
    }
    let fits = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ult i64 {}, {}\n", fits, just, header.len), ir); };
    let keep = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i64 {}, i64 {}\n", keep, fits, just, header.len), ir); };
    let cursor = format!("%l{}", from.0);
    { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", keep, cursor), ir); };
    let element = elem_ty(item, elem);
    if sequence_element_glue(item, element) {
        emit_vec_element_drops(item, element, &header.header, Some(&cursor), temps, ir, glues)?;
    }
    { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", keep, header.len_slot), ir); };
    Ok(())
}

/// `v.insert(i, x)`: bounds-checked against the length (`i <= len`, which is what
/// makes a length-long index an append), the buffer grown through `push`'s policy,
/// every element from `i` on moved up one slot, and `x` written where `i` was.
fn emit_vec_insert(
    item: &CodegenItem<'_>,
    base: &Place,
    index: &Operand,
    value: &Operand,
    elem: ElemTy,
    temps: &mut TempCounter,
    ir: &mut String,
    place: &str,
) -> Result<(), String> {
    let (at, _) = value_of(item, index, temps, ir)?;
    let header = vec_header(item, base, temps, ir)?;
    if header.elem != elem {
        return Err(format!("an insert into a `Vec<{:?}>` of an element of `{elem:?}`", header.elem));
    }
    let (written, value_ty) = value_of(item, value, temps, ir)?;
    let element = elem_ty(item, elem);
    // A zero-byte element has no value to store, and the value being inserted has
    // no type of its own to compare: `value_of` answers `()` for one. Both sides
    // are empty, which is the agreement this check is for.
    if !(irwrite::is_void(item, value_ty) && irwrite::is_void(item, element)) && value_ty != element {
        return Err(format!("an insert of a `{}` into a `Vec<{:?}>`", value_ty.name(), elem));
    }
    let fits = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ule i64 {}, {}\n", fits, at, header.len), ir); };
    let (inside, outside) = (temps.next(), temps.next());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", fits, inside, outside), ir); };
    { crate::text::w(format_args!("{}:\n  call void @busty_panic_index(i64 {}, i64 {}, ptr {})\n  unreachable\n", outside, header.len, at, place), ir); };
    { crate::text::w(format_args!("{}:\n", inside), ir); };
    let needed = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 {}, 1\n", needed, header.len), ir); };
    // An element of no bytes inserts by the length alone: there is no capacity to
    // ask for, no run of bytes to shift and nothing to store — every element
    // address is the buffer's own, and the buffer is null. The general path
    // emitted `store void`, which no assembler takes.
    if irwrite::is_void(item, element) {
        { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", needed, header.len_slot), ir); };
        return Ok(());
    }
    emit_vec_ensure(item, base, &irwrite::ssa(&needed), elem, temps, ir, place)?;
    // The growth may have moved the buffer, so its address is read after it.
    let data = temps.next();
    { crate::text::w(format_args!("  %{} = load ptr, ptr {}\n", data, header.data_slot), ir); };
    let from = element_address(item, element, &irwrite::ssa(&data), &at, temps, ir);
    let next = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 {}, 1\n", next, at), ir); };
    let to = element_address(item, element, &irwrite::ssa(&data), &irwrite::ssa(&next), temps, ir);
    let shifting = temps.next();
    { crate::text::w(format_args!("  %{} = sub i64 {}, {}\n", shifting, header.len, at), ir); };
    let bytes = shift_bytes(item, element, &irwrite::ssa(&shifting), temps, ir);
    { crate::text::w(format_args!("  call void @llvm.memmove.p0.p0.i64(ptr {}, ptr {}, i64 {}, i1 false)\n", to, from, bytes), ir); };
    { crate::text::w(format_args!("  store {} {}, ptr {}\n", item.value_llvm(element), written, from), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", needed, header.len_slot), ir); };
    Ok(())
}

/// `v.dedup()`: a run of equal neighbours keeps its first element, the rest are
/// released where they stand, and the survivors close up behind the run.
///
/// The comparison is the runtime's own element equality — the one `v == w` reaches
/// through `busty_vec_eq` — so "are these two elements the same value" has one rule
/// rather than two that can drift.
///
/// The length is written to the compacted count as the walk goes, not only at the
/// end: a destructor that panics leaves a vector whose length covers the survivors
/// alone, so the frame's release cannot free a duplicate this loop already freed.
/// The unprocessed tail leaks in that case, which is what rustc's own `dedup`
/// gives up too.
fn emit_vec_dedup(
    item: &CodegenItem<'_>,
    base: &Place,
    elem: ElemTy,
    temps: &mut TempCounter,
    ir: &mut String,
    glues: &mut Glues,
) -> Result<(), String> {
    let header = vec_header(item, base, temps, ir)?;
    if header.elem != elem {
        return Err(format!("a dedup of a `Vec<{:?}>` at an element of `{elem:?}`", header.elem));
    }
    let element = elem_ty(item, elem);
    let kind = match element {
        Ty::Int(_) | Ty::Bool | Ty::Char => 0u64,
        Ty::Str | Ty::String => 1,
        Ty::Float(FloatTy::F64) => 2,
        Ty::Float(FloatTy::F32) => 3,
        other => return Err(format!("a dedup of a `{}`, whose equality this build has no kind for", other.name())),
    };
    let stride = ty_shape(item, element).0;
    let kept = temps.slot("i64");
    // The first element of a non-empty vector is kept before the loop looks at a
    // second one: `w = 0` when there is nothing to keep, `w = 1` otherwise.
    let empty = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i64 {}, 0\n", empty, header.len), ir); };
    let start = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i64 0, i64 1\n", start, empty), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", start, kept), ir); };
    let cursor = temps.slot("i64");
    { crate::text::w(format_args!("  store i64 1, ptr %{}\n", cursor), ir); };
    let (head, body, done) = (temps.label(), temps.label(), temps.label());
    { crate::text::w(format_args!("  br label %{}\n{}:\n", head, head), ir); };
    let at = temps.next();
    irwrite::load_ty(ir, &at, "i64", &irwrite::ssa(&cursor));
    let has = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ult i64 %{}, {}\n", has, at, header.len), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n{}:\n", has, body, done, body), ir); };
    let last = temps.next();
    irwrite::load_ty(ir, &last, "i64", &irwrite::ssa(&kept));
    { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", last, header.len_slot), ir); };
    let previous = temps.next();
    { crate::text::w(format_args!("  %{} = sub i64 %{}, 1\n", previous, last), ir); };
    let left = element_address(item, element, &header.data, &irwrite::ssa(&previous), temps, ir);
    let right = element_address(item, element, &header.data, &irwrite::ssa(&at), temps, ir);
    let equal = temps.next();
    { crate::text::w(format_args!("  %{} = call i32 @busty_elem_eq(ptr noundef {}, ptr noundef {}, i64 {}, i64 {})\n", equal, left, right, stride, kind), ir); };
    let same = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ne i32 %{}, 0\n", same, equal), ir); };
    let (repeated, keep, join) = (temps.label(), temps.label(), temps.label());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", same, repeated, keep), ir); };
    { crate::text::w(format_args!("{}:\n", repeated), ir); };
    emit_drop(item, element, right.clone(), temps, ir, glues)?;
    { crate::text::w(format_args!("  br label %{}\n", join), ir); };
    { crate::text::w(format_args!("{}:\n", keep), ir); };
    let to = element_address(item, element, &header.data, &irwrite::ssa(&last), temps, ir);
    { crate::text::w(format_args!("  call void @llvm.memmove.p0.p0.i64(ptr {}, ptr {}, i64 {}, i1 false)\n", to, right, stride), ir); };
    let survivors = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", survivors, last), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", survivors, kept), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", survivors, header.len_slot), ir); };
    { crate::text::w(format_args!("  br label %{}\n", join), ir); };
    { crate::text::w(format_args!("{}:\n", join), ir); };
    let next = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", next, at), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", next, cursor), ir); };
    { crate::text::w(format_args!("  br label %{}\n", head), ir); };
    { crate::text::w(format_args!("{}:\n", done), ir); };
    let survivors = temps.next();
    irwrite::load_ty(ir, &survivors, "i64", &irwrite::ssa(&kept));
    { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", survivors, header.len_slot), ir); };
    Ok(())
}

/// One element moved into another's slot, byte for byte. The slot it lands in
/// owns nothing — `retain`'s walk only ever moves an element down into a slot it
/// has already emptied — so no release runs on either side.
fn emit_vec_element_move(
    item: &CodegenItem<'_>,
    base: &Place,
    from: &Operand,
    to: &Operand,
    elem: ElemTy,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let header = vec_header(item, base, temps, ir)?;
    if header.elem != elem {
        return Err(format!("an element move in a `Vec<{:?}>` of an element of `{elem:?}`", header.elem));
    }
    let element = elem_ty(item, elem);
    let (source, _) = value_of(item, from, temps, ir)?;
    let (target, _) = value_of(item, to, temps, ir)?;
    let from_at = element_address(item, element, &header.data, &source, temps, ir);
    let to_at = element_address(item, element, &header.data, &target, temps, ir);
    let stride = ty_shape(item, element).0;
    { crate::text::w(format_args!("  call void @llvm.memmove.p0.p0.i64(ptr {}, ptr {}, i64 {}, i1 false)\n", to_at, from_at, stride), ir); };
    Ok(())
}

/// `v.drain(..)`: the whole live run moves into `dest`, in order, and `v`'s length
/// becomes zero with its buffer still its own — rustc's documented "the capacity of
/// the vector is unchanged", which a `drain`-then-`push` reuses.
///
/// `dest`'s capacity was taken from the length before this statement ran, so the
/// buffer has room for the run and no growth happens here. The run is contiguous in
/// both buffers, so the transfer is one copy of its bytes; what makes it a move is
/// the source's length going to zero, since that is the only word that says an
/// element is anyone's — a release of the source afterwards walks nothing and frees
/// the block alone. An element with no bytes moves by its count alone.
fn emit_vec_drain(
    item: &CodegenItem<'_>,
    base: &Place,
    dest: &Place,
    elem: ElemTy,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let header = vec_header(item, base, temps, ir)?;
    if header.elem != elem {
        return Err(format!("a drain in a `Vec<{:?}>` of an element of `{elem:?}`", header.elem));
    }
    let element = elem_ty(item, elem);
    let (pointer, ty) = place_address(item, dest, temps, ir)?;
    if !matches!(ty, Ty::Vec { .. }) {
        return Err(format!("a drain into `{}`, which holds no vector", ty.name()));
    }
    let (data_slot, len_slot, _) = vec_words_at(&pointer, temps, ir);
    let stride = ty_shape(item, element).0;
    if stride != 0 {
        let data = temps.next();
        irwrite::load_ty(ir, &data, "ptr", &data_slot);
        let bytes = temps.next();
        { crate::text::w(format_args!("  %{} = mul i64 {}, {}\n", bytes, header.len, stride), ir); };
        { crate::text::w(format_args!("  call void @llvm.memmove.p0.p0.i64(ptr {}, ptr {}, i64 %{}, i1 false)\n", irwrite::ssa(&data), header.data, bytes), ir); };
    }
    { crate::text::w(format_args!("  store i64 {}, ptr {}\n", header.len, len_slot), ir); };
    { crate::text::w(format_args!("  store i64 0, ptr {}\n", header.len_slot), ir); };
    Ok(())
}

/// One element's glue, run where it stands. Its bytes stay in the buffer, which is
/// what `retain` and `dedup` leave behind: only the length says how much of it is
/// anyone's.
fn emit_vec_element_drop(
    item: &CodegenItem<'_>,
    base: &Place,
    index: &Operand,
    elem: ElemTy,
    temps: &mut TempCounter,
    ir: &mut String,
    glues: &mut Glues,
) -> Result<(), String> {
    let header = vec_header(item, base, temps, ir)?;
    if header.elem != elem {
        return Err(format!("an element release in a `Vec<{:?}>` of an element of `{elem:?}`", header.elem));
    }
    let element = elem_ty(item, elem);
    if !sequence_element_glue(item, element) {
        return Ok(());
    }
    let (at, _) = value_of(item, index, temps, ir)?;
    let address = element_address(item, element, &header.data, &at, temps, ir);
    emit_drop(item, element, address, temps, ir, glues)
}

/// `v.extend(o)`: each element of `o` is stored at `v`'s length, growing as
/// `push` grows. One IR loop over `o`'s words; the element type is `v`'s.
fn emit_vec_extend(
    item: &CodegenItem<'_>,
    base: &Place,
    other: &Place,
    temps: &mut TempCounter,
    ir: &mut String,
    at: &str,
) -> Result<(), String> {
    let elem_ty = {
        let (_, ty) = place_address(item, base, temps, ir)?;
        match ty { Ty::Vec { elem } => elem_ty(item, elem), other => return Err(format!("`extend` on a `{}`", other.name())) }
    };
    let elem = elem_for(item, elem_ty).ok_or("an `extend` element with no layout")?;
    // An element with no bytes is extended by its count: no slot is written and no
    // address is walked, so the length is the transfer. The loop below would read a
    // `void` element out of a null buffer, which is the shape that faulted before
    // this arm existed.
    if elem_bytes(item, elem) == 0 {
        let (_, len_slot, _, _) = vec_words(item, base, temps, ir)?;
        let other = {
            let pointer = place_address(item, other, temps, ir)?.0;
            let slot = temps.next();
            crate::text::w(format_args!("  %{slot} = getelementptr inbounds {{ ptr, i64, i64 }}, ptr {pointer}, i32 0, i32 1\n"), ir);
            slot
        };
        let len = temps.next();
        irwrite::load_ty(ir, &len, "i64", &len_slot);
        let olen = temps.next();
        irwrite::load_ty(ir, &olen, "i64", &irwrite::ssa(&other));
        let sum = temps.next();
        { crate::text::w(format_args!("  %{} = add i64 %{}, %{}\n", sum, len, olen), ir); };
        { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", sum, len_slot), ir); };
        return Ok(());
    }
    let (_, _, _, base_ptr) = vec_words(item, base, temps, ir)?;
    let olen_slot = {
        let pointer = place_address(item, other, temps, ir)?.0;
        let slot = temps.next();
        crate::text::w(format_args!("  %{slot} = getelementptr inbounds {{ ptr, i64, i64 }}, ptr {pointer}, i32 0, i32 1\n"), ir);
        slot
    };
    let olen = temps.next();
    irwrite::load_ty(ir, &olen, "i64", &irwrite::ssa(&olen_slot));
    let idx_slot = temps.slot("i64");
    { crate::text::w(format_args!("  store i64 0, ptr %{}\n", idx_slot), ir); };
    let head = temps.next();
    let body = temps.next();
    let done = temps.next();
    { crate::text::w(format_args!("  br label %{}\n", head), ir); };
    { crate::text::w(format_args!("{}:\n", head), ir); };
    let idx = temps.next();
    irwrite::load_ty(ir, &idx, "i64", &irwrite::ssa(&idx_slot));
    let has = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ult i64 %{}, %{}\n", has, idx, olen), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", has, body, done), ir); };
    { crate::text::w(format_args!("{}:\n", body), ir); };
    // load other[idx]
    let o_base = {
        let pointer = place_address(item, other, temps, ir)?.0;
        let slot = temps.next();
        crate::text::w(format_args!("  %{slot} = getelementptr inbounds {{ ptr, i64, i64 }}, ptr {pointer}, i32 0, i32 0\n"), ir);
        let data = temps.next();
        irwrite::load_ty(ir, &data, "ptr", &irwrite::ssa(&slot));
        data
    };
    let o_at = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr %{}, i64 %{}\n", o_at, item.value_llvm(elem_ty), o_base, idx), ir); };
    let val = temps.next();
    { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", val, item.value_llvm(elem_ty), o_at), ir); };
    // push val onto base (inline emit_push's shape over `val`)
    let (_, len_slot, cap_slot, ptr_slot) = vec_words(item, base, temps, ir)?;
    let len = temps.next();
    irwrite::load_ty(ir, &len, "i64", &len_slot);
    let cap = temps.next();
    irwrite::load_ty(ir, &cap, "i64", &cap_slot);
    let full = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i64 %{}, %{}\n", full, len, cap), ir); };
    let grow = temps.next();
    let room = temps.next();
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", full, grow, room), ir); };
    { crate::text::w(format_args!("{}:\n", grow), ir); };
    let doubled = temps.next();
    { crate::text::w(format_args!("  %{} = shl i64 %{}, 1\n", doubled, cap), ir); };
    let smallest = temps.next();
    let min = min_non_zero_cap(elem_bytes(item, elem));
    { crate::text::w(format_args!("  %{} = icmp ult i64 %{}, {}\n", smallest, doubled, min), ir); };
    let want = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i64 {}, i64 %{}\n", want, smallest, min, doubled), ir); };
    let bytes = allocation_bytes(item, &irwrite::ssa(&want), elem, temps, ir, at);
    let old = temps.next();
    irwrite::load_ty(ir, &old, "ptr", &ptr_slot);
    let buffer = temps.next();
    { crate::text::w(format_args!("  %{} = call ptr @realloc(ptr noundef %{}, i64 noundef {})\n", buffer, old, bytes), ir); };
    checked_allocation(&irwrite::ssa(&buffer), temps, ir);
    { crate::text::w(format_args!("  store ptr %{}, ptr {}\n", buffer, ptr_slot), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", want, cap_slot), ir); };
    { crate::text::w(format_args!("  br label %{}\n", room), ir); };
    { crate::text::w(format_args!("{}:\n", room), ir); };
    let data = temps.next();
    irwrite::load_ty(ir, &data, "ptr", &ptr_slot);
    let at = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr %{}, i64 %{}\n", at, item.llvm(elem_ty), data, len), ir); };
    { crate::text::w(format_args!("  store {} %{}, ptr %{}\n", item.llvm(elem_ty), val, at), ir); };
    let nlen = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", nlen, len), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", nlen, len_slot), ir); };
    let nidx = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", nidx, idx), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", nidx, idx_slot), ir); };
    { crate::text::w(format_args!("  br label %{}\n", head), ir); };
    { crate::text::w(format_args!("{}:\n", done), ir); };
    // Each element the loop copied into `v` is now `v`'s, so the sequence they
    // came from gives up its words: its release runs over an empty vector rather
    // than freeing the buffers the copy's new owner still holds. The buffer is let
    // go for every element, not only one with glue: an `i32` owns nothing inside it,
    // but the block the elements sat in is still the allocator's until somebody
    // frees it, and leaving that to the source's own release is what leaked the
    // eight bytes of `v.extend(vec![10, 12])`.
    {
        let pointer = place_address(item, other, temps, ir)?.0;
        let (data_slot, len_slot, cap_slot) = vec_words_at(&pointer, temps, ir);
        let data = temps.next();
        irwrite::load_ty(ir, &data, "ptr", &data_slot);
        { crate::text::w(format_args!("  call void @free(ptr noundef %{})\n", data), ir); };
        { crate::text::w(format_args!("  store ptr null, ptr {}\n", data_slot), ir); };
        { crate::text::w(format_args!("  store i64 0, ptr {}\n", len_slot), ir); };
        { crate::text::w(format_args!("  store i64 0, ptr {}\n", cap_slot), ir); };
    }
    let _ = base_ptr;
    Ok(())
}

/// `v.sort()`: bubble sort over the live elements. The comparison reads the
/// element type the checker admitted (numbers, `bool`, `char`); floats use
/// `fcmp olt` so `NaN`s sink to the end like rustc's `partial_cmp` order is
/// not claimed — NaN handling follows `total_cmp` would differ, so NaN
/// elements (rare in a sort test) compare false both ways and stay put.
fn emit_vec_sort(
    item: &CodegenItem<'_>,
    base: &Place,
    elem: ElemTy,
    cmp: Option<busty_store::DefId>,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let elem_ty = elem_ty(item, elem);
    let (_, len_slot, _, ptr_slot) = vec_words(item, base, temps, ir)?;
    let len0 = temps.next();
    irwrite::load_ty(ir, &len0, "i64", &len_slot);
    // i = 0; while i < len { j = 0; while j+1 < len-i { compare a[j], a[j+1]; swap if >; j++ } i++ }
    let i_slot = temps.slot("i64");
    let j_slot = temps.slot("i64");
    { crate::text::w(format_args!("  store i64 0, ptr %{}\n", i_slot), ir); };
    let outer = temps.next();
    let outer_body = temps.next();
    let done = temps.next();
    { crate::text::w(format_args!("  br label %{}\n", outer), ir); };
    { crate::text::w(format_args!("{}:\n", outer), ir); };
    let i_val = temps.next();
    irwrite::load_ty(ir, &i_val, "i64", &irwrite::ssa(&i_slot));
    let has_i = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ult i64 %{}, %{}\n", has_i, i_val, len0), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", has_i, outer_body, done), ir); };
    { crate::text::w(format_args!("{}:\n", outer_body), ir); };
    { crate::text::w(format_args!("  store i64 0, ptr %{}\n", j_slot), ir); };
    let inner = temps.next();
    let inner_body = temps.next();
    let inner_done = temps.next();
    { crate::text::w(format_args!("  br label %{}\n", inner), ir); };
    { crate::text::w(format_args!("{}:\n", inner), ir); };
    let j_val = temps.next();
    irwrite::load_ty(ir, &j_val, "i64", &irwrite::ssa(&j_slot));
    let j1 = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", j1, j_val), ir); };
    let bound = temps.next();
    { crate::text::w(format_args!("  %{} = sub i64 %{}, %{}\n", bound, len0, i_val), ir); };
    let has_j = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ult i64 %{}, %{}\n", has_j, j1, bound), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", has_j, inner_body, inner_done), ir); };
    { crate::text::w(format_args!("{}:\n", inner_body), ir); };
    let data = temps.next();
    irwrite::load_ty(ir, &data, "ptr", &ptr_slot);
    let a_at = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr %{}, i64 %{}\n", a_at, item.llvm(elem_ty), data, j_val), ir); };
    let b_at = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds {}, ptr %{}, i64 %{}\n", b_at, item.llvm(elem_ty), data, j1), ir); };
    let a_val = temps.next();
    { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", a_val, item.llvm(elem_ty), a_at), ir); };
    let b_val = temps.next();
    { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", b_val, item.llvm(elem_ty), b_at), ir); };
    let gt = temps.next();
    if let Some(callee) = cmp {
        // A type of this crate orders through the comparator its derive wrote:
        // `-1`, `0` or `1` from the type's own `<` and `==`, which is the walk
        // `Ord::cmp` makes. The two element slots are handed over by address —
        // the values loaded above are what a scalar comparison reads.
        let symbol = item.symbol_at(callee);
        let ordering = item
            .sigs
            .get(callee)
            .map(|sig| sig.ret)
            .filter(|ret| matches!(ret, Ty::Adt(_)))
            .and_then(|ret| item.layout(match ret { Ty::Adt(def) => def, _ => unreachable!() }).map(|_| ret));
        let order = temps.next();
        if let Some(Ty::Adt(order_def)) = ordering {
            let llvm_ret = item.llvm(Ty::Adt(order_def));
            { crate::text::w(format_args!("  %{} = call {} @{}(ptr %{}, ptr %{})\n", order, llvm_ret, symbol, a_at, b_at), ir); };
            let tag = temps.next();
            { crate::text::w(format_args!("  %{} = extractvalue {} %{}, 0\n", tag, llvm_ret, order), ir); };
            { crate::text::w(format_args!("  %{} = icmp sgt i32 %{}, 0\n", gt, tag), ir); };
        } else {
            { crate::text::w(format_args!("  %{} = call i64 @{}(ptr %{}, ptr %{})\n", order, symbol, a_at, b_at), ir); };
            { crate::text::w(format_args!("  %{} = icmp sgt i64 %{}, 0\n", gt, order), ir); };
        }
    } else {
        match elem {
            ElemTy::Float(_) => {
                { crate::text::w(format_args!("  %{} = fcmp ogt {} %{}, %{}\n", gt, item.llvm(elem_ty), a_val, b_val), ir); };
            }
            ElemTy::Bool => {
                { crate::text::w(format_args!("  %{} = icmp ugt i1 %{}, %{}\n", gt, a_val, b_val), ir); };
            }
            ElemTy::Int(int) if int.signed() => {
                { crate::text::w(format_args!("  %{} = icmp sgt {} %{}, %{}\n", gt, item.llvm(elem_ty), a_val, b_val), ir); };
            }
            ElemTy::Char => {
                { crate::text::w(format_args!("  %{} = icmp ugt i32 %{}, %{}\n", gt, a_val, b_val), ir); };
            }
            _ => {
                { crate::text::w(format_args!("  %{} = icmp ugt {} %{}, %{}\n", gt, item.llvm(elem_ty), a_val, b_val), ir); };
            }
        }
    }
    let swap_lbl = temps.next();
    let noswap_lbl = temps.next();
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", gt, swap_lbl, noswap_lbl), ir); };
    { crate::text::w(format_args!("{}:\n", swap_lbl), ir); };
    { crate::text::w(format_args!("  store {} %{}, ptr %{}\n", item.llvm(elem_ty), b_val, a_at), ir); };
    { crate::text::w(format_args!("  store {} %{}, ptr %{}\n", item.llvm(elem_ty), a_val, b_at), ir); };
    { crate::text::w(format_args!("  br label %{}\n", noswap_lbl), ir); };
    { crate::text::w(format_args!("{}:\n", noswap_lbl), ir); };
    let nj = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", nj, j_val), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", nj, j_slot), ir); };
    { crate::text::w(format_args!("  br label %{}\n", inner), ir); };
    { crate::text::w(format_args!("{}:\n", inner_done), ir); };
    let ni = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, 1\n", ni, i_val), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", ni, i_slot), ir); };
    { crate::text::w(format_args!("  br label %{}\n", outer), ir); };
    { crate::text::w(format_args!("{}:\n", done), ir); };
    Ok(())
}

/// Whether a type is this build's text: `&str`, or `&mut str` — the same two
/// words with the mutability word set. Every reader of a text operand asks this
/// one question, so a `&mut str` handed where source passes a `&str` (or where a
/// `str` method's receiver is one, as `c.encode_utf8`'s answer is) reads as the
/// text it views; only a write distinguishes the two.
pub(crate) fn is_text(ty: Ty) -> bool {
    matches!(ty, Ty::Str | Ty::StrMut)
}

/// `s.replace(from, to)`: the C runtime builds the answer's buffer and
/// answers its length and capacity; the three words land in `dest`'s slot.
fn emit_str_replace(
    item: &CodegenItem<'_>,
    dest: Local,
    base: &Operand,
    from: &Operand,
    to: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (text_data, text_len, text_ty) = sequence_parts_of_value(item, base, temps, ir)?;
    if !is_text(text_ty) {
        return Err(format!("`replace` on a `{}`", text_ty.name()));
    }
    let (from_data, from_len, from_ty) = sequence_parts_of_value(item, from, temps, ir)?;
    if !is_text(from_ty) {
        return Err(format!("`replace` pattern `{}`", from_ty.name()));
    }
    let (to_data, to_len, to_ty) = sequence_parts_of_value(item, to, temps, ir)?;
    if !is_text(to_ty) {
        return Err(format!("`replace` replacement `{}`", to_ty.name()));
    }
    let len_slot = temps.slot("i64");
    let cap_slot = temps.slot("i64");
    let buffer = temps.next();
    { crate::text::w(format_args!("  %{} = call ptr @busty_str_replace(ptr noundef {}, i64 {}, ptr noundef {}, i64 {}, ptr noundef {}, i64 {}, ptr noundef %{}, ptr noundef %{})\n", buffer, text_data, text_len, from_data, from_len, to_data, to_len, len_slot, cap_slot), ir); };
    store_runtime_string(dest, &buffer, &len_slot, &cap_slot, temps, ir);
    Ok(())
}

/// The three words a runtime leaf answered — buffer, length, capacity — stored as
/// the `String` its caller reads. Every leaf emits the shape through here so a
/// `String` made by the runtime has one layout and one release path.
fn store_runtime_string(
    dest: Local,
    buffer: &str,
    len_slot: &str,
    cap_slot: &str,
    temps: &mut TempCounter,
    ir: &mut String,
) {
    let len = temps.next();
    irwrite::load_ty(ir, &len, "i64", &irwrite::ssa(&len_slot));
    let cap = temps.next();
    irwrite::load_ty(ir, &cap, "i64", &irwrite::ssa(&cap_slot));
    let whole = temps.next();
    crate::text::w(format_args!("  %{whole} = insertvalue {{ ptr, i64, i64 }} undef, ptr %{buffer}, 0\n"), ir);
    let with_len = temps.next();
    crate::text::w(format_args!("  %{with_len} = insertvalue {{ ptr, i64, i64 }} %{whole}, i64 %{len}, 1\n"), ir);
    let with_cap = temps.next();
    crate::text::w(format_args!("  %{with_cap} = insertvalue {{ ptr, i64, i64 }} %{with_len}, i64 %{cap}, 2\n"), ir);
    crate::text::w(format_args!("  store {{ ptr, i64, i64 }} %{with_cap}, ptr %l{}\n", dest.0), ir);
}

/// `s.to_ascii_lowercase()` / `s.to_ascii_uppercase()`: one fresh buffer of the
/// same length, with the ASCII letters folded and every other byte copied. The
/// fold is the runtime's, so a byte at or above 0x80 is neither decoded nor
/// rewritten and the answer is rustc's for any UTF-8 text.
fn emit_str_ascii_case(
    item: &CodegenItem<'_>,
    dest: Local,
    base: &Operand,
    upper: bool,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (text_data, text_len, text_ty) = sequence_parts_of_value(item, base, temps, ir)?;
    if !is_text(text_ty) {
        return Err(format!("a case mapping of a `{}`", text_ty.name()));
    }
    let len_slot = temps.slot("i64");
    let cap_slot = temps.slot("i64");
    let buffer = temps.next();
    let fold = if upper { "1" } else { "0" };
    { crate::text::w(format_args!("  %{} = call ptr @busty_str_ascii_case(ptr noundef {}, i64 {}, i32 {}, ptr noundef %{}, ptr noundef %{})\n", buffer, text_data, text_len, fold, len_slot, cap_slot), ir); };
    store_runtime_string(dest, &buffer, &len_slot, &cap_slot, temps, ir);
    Ok(())
}

/// `s.find(p)`: the byte index of the first occurrence of the pattern, or `None`.
/// The runtime answers `-1` for a miss, and the payload is zeroed on that arm so a
/// `None` this builds has the same words as one `None` already has: nothing here
/// reads a payload the tag says is absent, and `Option`'s own equality is not the
/// place to find out that they differed.
fn emit_str_find(
    item: &CodegenItem<'_>,
    dest: Local,
    base: &Operand,
    pat: &Operand,
    reverse: bool,
    dest_ty: Ty,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (text_data, text_len, text_ty) = sequence_parts_of_value(item, base, temps, ir)?;
    if !is_text(text_ty) {
        return Err(format!("`find` on a `{}`", text_ty.name()));
    }
    let (pat_data, pat_len, pat_ty) = sequence_parts_of_value(item, pat, temps, ir)?;
    if !is_text(pat_ty) {
        return Err(format!("`find` pattern `{}`", pat_ty.name()));
    }
    let leaf = if reverse { "busty_str_rfind" } else { "busty_str_find" };
    let index = temps.next();
    { crate::text::w(format_args!("  %{} = call i64 @{}(ptr noundef {}, i64 {}, ptr noundef {}, i64 {})\n", index, leaf, text_data, text_len, pat_data, pat_len), ir); };
    let found = temps.next();
    { crate::text::w(format_args!("  %{} = icmp sge i64 %{}, 0\n", found, index), ir); };
    let payload = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i64 %{}, i64 0\n", payload, found, index), ir); };
    let option = item.llvm(dest_ty);
    let tagged = temps.next();
    { crate::text::w(format_args!("  %{} = insertvalue {} undef, i1 %{}, 0\n", tagged, option, found), ir); };
    let filled = temps.next();
    { crate::text::w(format_args!("  %{} = insertvalue {} %{}, i64 %{}, 1\n", filled, option, tagged, payload), ir); };
    { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", option, filled, dest.0), ir); };
    Ok(())
}

/// `s.repeat(n)`: `n` copies of the text in one fresh buffer. rustc refuses a byte
/// count past `isize::MAX` with its `capacity overflow` panic before allocating,
/// and so does this: the multiply is checked here rather than in the runtime, where
/// it would wrap and hand back a buffer shorter than the length it announced.
fn emit_str_repeat(
    item: &CodegenItem<'_>,
    dest: Local,
    base: &Operand,
    count: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
    at: &str,
) -> Result<(), String> {
    let (text_data, text_len, text_ty) = sequence_parts_of_value(item, base, temps, ir)?;
    if !is_text(text_ty) {
        return Err(format!("`repeat` on a `{}`", text_ty.name()));
    }
    let (count, count_ty) = value_of(item, count, temps, ir)?;
    if !matches!(count_ty, Ty::Int(busty_store::IntTy::Usize)) {
        return Err(format!("`repeat` count `{}`", count_ty.name()));
    }
    // `count > usize::MAX / len`, and an empty text has no byte count to exceed
    // (`"".repeat(usize::MAX)` is the empty string, as in rustc). The divisor is
    // one when the text is empty so the division itself never divides by zero,
    // and the answer is masked by the empty test rather than by the division.
    let nonempty = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ne i64 {}, 0\n", nonempty, text_len), ir); };
    let divisor = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i64 {}, i64 1\n", divisor, nonempty, text_len), ir); };
    let limit = temps.next();
    { crate::text::w(format_args!("  %{} = udiv i64 {}, %{}\n", limit, i64::MAX, divisor), ir); };
    let beyond = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ugt i64 {}, %{}\n", beyond, count, limit), ir); };
    let over = temps.next();
    { crate::text::w(format_args!("  %{} = and i1 %{}, %{}\n", over, beyond, nonempty), ir); };
    let (refuse, inside) = (temps.next(), temps.next());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", over, refuse, inside), ir); };
    { crate::text::w(format_args!("{}:\n  call void @busty_panic_capacity(ptr {})\n  unreachable\n", refuse, at), ir); };
    { crate::text::w(format_args!("{}:\n", inside), ir); };
    let len_slot = temps.slot("i64");
    let cap_slot = temps.slot("i64");
    let buffer = temps.next();
    { crate::text::w(format_args!("  %{} = call ptr @busty_str_repeat(ptr noundef {}, i64 {}, i64 {}, ptr noundef %{}, ptr noundef %{})\n", buffer, text_data, text_len, count, len_slot, cap_slot), ir); };
    store_runtime_string(dest, &buffer, &len_slot, &cap_slot, temps, ir);
    Ok(())
}

/// `a == b` over two sequences of one element type: the runtime compares the
/// lengths and then the elements by their kind, which is what rustc's derived
/// `PartialEq for Vec<T>` does.
fn emit_vec_eq(
    item: &CodegenItem<'_>,
    dest: Local,
    left: &Place,
    right: &Place,
    stride: u64,
    kind: u8,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (a, a_len, _) = sequence_parts(item, left, temps, ir)?;
    let (b, b_len, _) = sequence_parts(item, right, temps, ir)?;
    let equal = temps.next();
    { crate::text::w(format_args!("  %{} = call i32 @busty_vec_eq(ptr noundef {}, i64 {}, ptr noundef {}, i64 {}, i64 {}, i64 {})\n", equal, a, a_len, b, b_len, stride, kind), ir); };
    let answer = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ne i32 %{}, 0\n", answer, equal), ir); };
    { crate::text::w(format_args!("  store i1 %{}, ptr %l{}\n", answer, dest.0), ir); };
    Ok(())
}

/// `a < b` over two sequences: the same walk `emit_vec_eq` makes, answered as a
/// sign against zero. `2` is the runtime's "no order for this pair" — a `NaN` in
/// either element — and every one of the four operators is false there, which is
/// what a `Vec<f64>` is: `PartialOrd` and not `Ord`.
fn emit_vec_ord(
    item: &CodegenItem<'_>,
    dest: Local,
    left: &Place,
    right: &Place,
    stride: u64,
    kind: u8,
    op: BinOp,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (a, a_len, _) = sequence_parts(item, left, temps, ir)?;
    let (b, b_len, _) = sequence_parts(item, right, temps, ir)?;
    let sign = temps.next();
    { crate::text::w(format_args!("  %{} = call i32 @busty_vec_cmp(ptr noundef {}, i64 {}, ptr noundef {}, i64 {}, i64 {}, i64 {})\n", sign, a, a_len, b, b_len, stride, kind), ir); };
    let predicate = match op {
        BinOp::Lt => "slt",
        BinOp::Le => "sle",
        BinOp::Gt => "sgt",
        BinOp::Ge => "sge",
        other => return Err(format!("`{other:?}` over two sequences")),
    };
    let ordered = temps.next();
    { crate::text::w(format_args!("  %{} = icmp {} i32 %{}, 0\n", ordered, predicate, sign), ir); };
    let answerable = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ne i32 %{}, 2\n", answerable, sign), ir); };
    let answer = temps.next();
    { crate::text::w(format_args!("  %{} = and i1 %{}, %{}\n", answer, ordered, answerable), ir); };
    { crate::text::w(format_args!("  store i1 %{}, ptr %l{}\n", answer, dest.0), ir); };
    Ok(())
}

/// `v.join(sep)` over text elements: the runtime reads each element's own bytes
/// — the stride and the count come from the sequence — and answers a fresh
/// `String`'s buffer, length and capacity. Nothing in the sequence is copied or
/// released here, and the answer owns only its own buffer.
fn emit_str_join(
    item: &CodegenItem<'_>,
    dest: Local,
    base: &Place,
    sep: &Operand,
    stride: u64,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (items, count, _) = sequence_parts(item, base, temps, ir)?;
    let (sep_data, sep_len, sep_ty) = sequence_parts_of_value(item, sep, temps, ir)?;
    if !is_text(sep_ty) {
        return Err(format!("`join` separator `{}`", sep_ty.name()));
    }
    let len_slot = temps.slot("i64");
    let cap_slot = temps.slot("i64");
    let buffer = temps.next();
    { crate::text::w(format_args!("  %{} = call ptr @busty_str_join(ptr noundef {}, i64 {}, i64 {}, ptr noundef {}, i64 {}, ptr noundef %{}, ptr noundef %{})\n", buffer, items, count, stride, sep_data, sep_len, len_slot, cap_slot), ir); };
    let len = temps.next();
    irwrite::load_ty(ir, &len, "i64", &irwrite::ssa(&len_slot));
    let cap = temps.next();
    irwrite::load_ty(ir, &cap, "i64", &irwrite::ssa(&cap_slot));
    let whole = temps.next();
    crate::text::w(format_args!("  %{whole} = insertvalue {{ ptr, i64, i64 }} undef, ptr %{buffer}, 0\n"), ir);
    let with_len = temps.next();
    crate::text::w(format_args!("  %{with_len} = insertvalue {{ ptr, i64, i64 }} %{whole}, i64 %{len}, 1\n"), ir);
    let with_cap = temps.next();
    crate::text::w(format_args!("  %{with_cap} = insertvalue {{ ptr, i64, i64 }} %{with_len}, i64 %{cap}, 2\n"), ir);
    crate::text::w(format_args!("  store {{ ptr, i64, i64 }} %{with_cap}, ptr %l{}\n", dest.0), ir);
    Ok(())
}

/// `s.trim()`: the runtime answers the trimmed text's data and length (a
/// view into the original bytes — nothing is copied).
fn emit_str_trim(
    item: &CodegenItem<'_>,
    dest: Local,
    base: &Operand,
    mode: u8,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (text_data, text_len, text_ty) = sequence_parts_of_value(item, base, temps, ir)?;
    if !is_text(text_ty) {
        return Err(format!("`trim` on a `{}`", text_ty.name()));
    }
    let len_slot = temps.slot("i64");
    let buf = temps.next();
    { crate::text::w(format_args!("  %{} = call ptr @busty_str_trim(ptr noundef {}, i64 {}, ptr noundef %{}, i64 {})\n", buf, text_data, text_len, len_slot, mode), ir); };
    let len = temps.next();
    irwrite::load_ty(ir, &len, "i64", &irwrite::ssa(&len_slot));
    let whole = temps.next();
    crate::text::w(format_args!("  %{whole} = insertvalue {{ ptr, i64 }} undef, ptr %{buf}, 0\n"), ir);
    let with_len = temps.next();
    crate::text::w(format_args!("  %{with_len} = insertvalue {{ ptr, i64 }} %{whole}, i64 %{len}, 1\n"), ir);
    crate::text::w(format_args!("  store {{ ptr, i64 }} %{with_len}, ptr %l{}\n", dest.0), ir);
    Ok(())
}

/// `s.starts_with(p)` / `ends_with` / `contains`: the runtime answers 0/1.
fn emit_str_test(
    item: &CodegenItem<'_>,
    dest: Local,
    base: &Operand,
    pat: &Operand,
    kind: u8,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (text_data, text_len, text_ty) = sequence_parts_of_value(item, base, temps, ir)?;
    // The mode a closure pattern asks for: whether the first scalar satisfies
    // the predicate, which is `str::starts_with`'s answer for a `FnMut(char) ->
    // bool` pattern. The pattern word is that function's own address rather
    // than text, so it is read before the two-word sequence the text modes
    // compare against.
    if kind == 3 {
        let is_text = |ty: Ty| matches!(ty, Ty::Str | Ty::StrMut | Ty::String);
        if !is_text(text_ty) {
            return Err(format!("a text test on a `{}`", text_ty.name()));
        }
        let (pred, _) = value_of(item, pat, temps, ir)?;
        let empty = temps.label();
        let head = temps.label();
        let join = temps.label();
        let none = temps.next();
        { crate::text::w(format_args!("  %{} = icmp eq i64 {}, 0\n", none, text_len), ir); };
        { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", none, empty, head), ir); };
        { crate::text::w(format_args!("{}:\n", empty), ir); };
        { crate::text::w(format_args!("  store i1 false, ptr %l{}\n", dest.0), ir); };
        { crate::text::w(format_args!("  br label %{}\n", join), ir); };
        { crate::text::w(format_args!("{}:\n", head), ir); };
        let decoded = temps.next();
        crate::text::w(format_args!("  %{decoded} = call {{ i32, i64 }} @busty_utf8_decode(ptr noundef {text_data}, i64 0, i64 {text_len})\n"), ir);
        let scalar = temps.next();
        crate::text::w(format_args!("  %{scalar} = extractvalue {{ i32, i64 }} %{decoded}, 0\n"), ir);
        let hit = temps.next();
        { crate::text::w(format_args!("  %{} = call i1 {}(i32 %{})\n", hit, pred, scalar), ir); };
        { crate::text::w(format_args!("  store i1 %{}, ptr %l{}\n", hit, dest.0), ir); };
        { crate::text::w(format_args!("  br label %{}\n", join), ir); };
        { crate::text::w(format_args!("{}:\n", join), ir); };
        return Ok(());
    }
    // A byte slice is the same two words a `&str` is, and the kernel reads
    // bytes either way: `&[u8]`'s `starts_with` is the string test. Text in both
    // spellings is the same question (`is_text`), so a `&mut str` tests too.
    let is_bytes =
        |ty: Ty| is_text(ty) || matches!(ty, Ty::Slice { elem: ElemTy::Int(IntTy::U8), .. });
    if !is_bytes(text_ty) {
        return Err(format!("a text test on a `{}`", text_ty.name()));
    }
    let (pat_data, pat_len, pat_ty) = sequence_parts_of_value(item, pat, temps, ir)?;
    if !is_bytes(pat_ty) {
        return Err(format!("a text-test pattern `{}`", pat_ty.name()));
    }
    let hit = temps.next();
    { crate::text::w(format_args!("  %{} = call i32 @busty_str_test(ptr noundef {}, i64 {}, ptr noundef {}, i64 {}, i64 {})\n", hit, text_data, text_len, pat_data, pat_len, kind), ir); };
    let flag = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ne i32 %{}, 0\n", flag, hit), ir); };
    { crate::text::w(format_args!("  store i1 %{}, ptr %l{}\n", flag, dest.0), ir); };
    Ok(())
}

/// `s.starts_with(|c| …)` / `ends_with` / `contains` where the `P: Pattern`
/// position is a *predicate*: rustc asks the closure about the boundary `char`,
/// so the first char's, the last char's, or every char's scalar is decoded and
/// the function pointer called with it. An empty text has no boundary `char`,
/// so all three answer false there, which is rustc's answer.
fn emit_str_test_by(
    item: &CodegenItem<'_>,
    dest: Local,
    base: &Operand,
    pred: &Operand,
    kind: u8,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (text, len, _) = sequence_parts_of_value(item, base, temps, ir)?;
    // The predicate is a function pointer or, when it captured something, the
    // `{ shim, environment }` pair a closure is: the shim's first parameter is
    // the environment, and a shim has none when the closure captured nothing.
    let pred_ty = operand_ty(item, pred).ok_or("a text pattern predicate with no type")?;
    let (code, env) = match pred_ty {
        Ty::Closure(id) => {
            let (value, _) = value_of(item, pred, temps, ir)?;
            let code = temps.next();
            crate::text::w(format_args!("  %{code} = extractvalue {{ ptr, ptr }} {value}, 0\n"), ir);
            let env = temps.next();
            crate::text::w(format_args!("  %{env} = extractvalue {{ ptr, ptr }} {value}, 1\n"), ir);
            let captured = item.closures.get(id as usize).is_some_and(|row| !row.captures.is_empty());
            (irwrite::ssa(&code), captured.then(|| irwrite::ssa(&env)))
        }
        _ => {
            let (value, _) = value_of(item, pred, temps, ir)?;
            (value, None)
        }
    };
    let call_args = |scalar: &str| match &env {
        Some(env) => format!("ptr noundef {env}, i32 {scalar}"),
        None => format!("i32 {scalar}"),
    };
    // The scalar and its width go through slots: the decode's four branches
    // reach one call site, and a phi per branch is the alternative.
    let scalar_slot = temps.slot("i32");
    let len_slot = temps.slot("i32");
    let (miss, call, join) = (temps.label(), temps.label(), temps.label());
    // Decode the char at `here`, ask the predicate about it, and answer the two
    // SSA names the caller needs: the test's result and the char's byte count.
    macro_rules! ask {
        ($here:expr) => {{
            os::emit_utf8_decode(temps, ir, &text, $here, &scalar_slot, &len_slot, &call);
            { crate::text::w(format_args!("{}:\n", call), ir); };
            let scalar = temps.next();
            { crate::text::w(format_args!("  %{} = load i32, ptr %{}\n", scalar, scalar_slot), ir); };
            let clen = temps.next();
            { crate::text::w(format_args!("  %{} = load i32, ptr %{}\n", clen, len_slot), ir); };
            let hit = temps.next();
            let args = call_args(&format!("%{scalar}"));
            { crate::text::w(format_args!("  %{} = call i1 {}({})\n", hit, code, args), ir); };
            (irwrite::ssa(&hit), irwrite::ssa(&clen))
        }};
    }
    let empty = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i64 {}, 0\n", empty, len), ir); };
    match kind {
        // `starts_with`: the char at offset zero.
        0 => {
            let first = temps.label();
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", empty, miss, first), ir); };
            { crate::text::w(format_args!("{}:\n", first), ir); };
            let (hit, _) = ask!("0");
            { crate::text::w(format_args!("  store i1 {}, ptr %l{}\n", hit, dest.0), ir); };
            { crate::text::w(format_args!("  br label %{}\n", join), ir); };
        }
        // `ends_with`: the char that starts the last scalar, found by walking
        // back over continuation bytes — the only bytes a scalar may follow.
        1 => {
            let (scan, head, check, back, ready) =
                (temps.label(), temps.label(), temps.label(), temps.label(), temps.label());
            let cursor = temps.slot("i64");
            let last = temps.next();
            { crate::text::w(format_args!("  %{} = sub i64 {}, 1\n", last, len), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", last, cursor), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", empty, miss, scan), ir); };
            { crate::text::w(format_args!("{}:\n", scan), ir); };
            { crate::text::w(format_args!("  br label %{}\n", head), ir); };
            { crate::text::w(format_args!("{}:\n", head), ir); };
            let here = temps.next();
            { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", here, cursor), ir); };
            let at_zero = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i64 %{}, 0\n", at_zero, here), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", at_zero, ready, check), ir); };
            { crate::text::w(format_args!("{}:\n", check), ir); };
            let at = temps.next();
            { crate::text::w(format_args!("  %{} = getelementptr i8, ptr {}, i64 %{}\n", at, text, here), ir); };
            let byte = temps.next();
            { crate::text::w(format_args!("  %{} = load i8, ptr %{}\n", byte, at), ir); };
            let wide = temps.next();
            { crate::text::w(format_args!("  %{} = zext i8 %{} to i32\n", wide, byte), ir); };
            let low = temps.next();
            { crate::text::w(format_args!("  %{} = and i32 %{}, 192\n", low, wide), ir); };
            let continuation = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i32 %{}, 128\n", continuation, low), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", continuation, back, ready), ir); };
            { crate::text::w(format_args!("{}:\n", back), ir); };
            let before = temps.next();
            { crate::text::w(format_args!("  %{} = sub i64 %{}, 1\n", before, here), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", before, cursor), ir); };
            { crate::text::w(format_args!("  br label %{}\n", head), ir); };
            { crate::text::w(format_args!("{}:\n", ready), ir); };
            let start = temps.next();
            { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", start, cursor), ir); };
            let (hit, _) = ask!(&irwrite::ssa(&start));
            { crate::text::w(format_args!("  store i1 {}, ptr %l{}\n", hit, dest.0), ir); };
            { crate::text::w(format_args!("  br label %{}\n", join), ir); };
        }
        // `contains`: every char in turn, from the front.
        2 => {
            let (head, walk) = (temps.label(), temps.label());
            let cursor = temps.slot("i64");
            { crate::text::w(format_args!("  store i64 0, ptr %{}\n", cursor), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", empty, miss, head), ir); };
            { crate::text::w(format_args!("{}:\n", head), ir); };
            let here = temps.next();
            { crate::text::w(format_args!("  %{} = load i64, ptr %{}\n", here, cursor), ir); };
            let past = temps.next();
            { crate::text::w(format_args!("  %{} = icmp uge i64 %{}, {}\n", past, here, len), ir); };
            { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", past, miss, walk), ir); };
            { crate::text::w(format_args!("{}:\n", walk), ir); };
            let (hit, clen) = ask!(&irwrite::ssa(&here));
            let (found, step) = (temps.label(), temps.label());
            { crate::text::w(format_args!("  br i1 {}, label %{}, label %{}\n", hit, found, step), ir); };
            // A miss walks on by the char's own width, so the next offset is
            // always a char boundary.
            { crate::text::w(format_args!("{}:\n", step), ir); };
            let wide = temps.next();
            { crate::text::w(format_args!("  %{} = zext i32 {} to i64\n", wide, clen), ir); };
            let forward = temps.next();
            { crate::text::w(format_args!("  %{} = add i64 %{}, %{}\n", forward, here, wide), ir); };
            { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", forward, cursor), ir); };
            { crate::text::w(format_args!("  br label %{}\n", head), ir); };
            { crate::text::w(format_args!("{}:\n", found), ir); };
            { crate::text::w(format_args!("  store i1 true, ptr %l{}\n", dest.0), ir); };
            { crate::text::w(format_args!("  br label %{}\n", join), ir); };
        }
        _ => return Err(format!("a text test of kind {kind} whose pattern is a predicate")),
    }
    { crate::text::w(format_args!("{}:\n", miss), ir); };
    { crate::text::w(format_args!("  store i1 false, ptr %l{}\n", dest.0), ir); };
    { crate::text::w(format_args!("  br label %{}\n", join), ir); };
    { crate::text::w(format_args!("{}:\n", join), ir); };
    Ok(())
}

/// `c.into_owned()`: the owned half's three words, or a copy of the borrowed
/// text. The borrowed half is a `&str` pair; the copy is `emit_string_from`
/// over a stack pair the branch fills first (it reads its source by value).
fn emit_cow_into_owned(
    item: &CodegenItem<'_>,
    dest: Local,
    value: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (v, ty) = value_of(item, value, temps, ir)?;
    let (borrowed, owned, owned_flag) = cow_halves(item, ty, &v, temps, ir)?;
    let copy_lbl = temps.next();
    let owned_lbl = temps.next();
    let done_lbl = temps.next();
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", owned_flag, owned_lbl, copy_lbl), ir); };
    { crate::text::w(format_args!("{}:\n", owned_lbl), ir); };
    crate::text::w(format_args!("  store {{ ptr, i64, i64 }} %{owned}, ptr %l{}\n", dest.0), ir);
    { crate::text::w(format_args!("  br label %{}\n", done_lbl), ir); };
    { crate::text::w(format_args!("{}:\n", copy_lbl), ir); };
    // Zero the dest first (emit_string_from also does), then copy the bytes:
    // a `&str` pair temp is not a frame local, so copy inline like
    // emit_string_from's body over the extracted pair's words.
    let data = temps.next();
    crate::text::w(format_args!("  %{data} = extractvalue {{ ptr, i64 }} %{borrowed}, 0\n"), ir);
    let len = temps.next();
    crate::text::w(format_args!("  %{len} = extractvalue {{ ptr, i64 }} %{borrowed}, 1\n"), ir);
    crate::text::w(format_args!("  store {{ ptr, i64, i64 }} zeroinitializer, ptr %l{}\n", dest.0), ir);
    let empty = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i64 %{}, 0\n", empty, len), ir); };
    let do_copy = temps.next();
    let fin = temps.next();
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", empty, fin, do_copy), ir); };
    { crate::text::w(format_args!("{}:\n", do_copy), ir); };
    let buffer = temps.next();
    { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 noundef %{})\n", buffer, len), ir); };
    checked_allocation(&irwrite::ssa(&buffer), temps, ir);
    { crate::text::w(format_args!("  call void @llvm.memcpy.p0.p0.i64(ptr %{}, ptr %{}, i64 %{}, i1 false)\n", buffer, data, len), ir); };
    let p0 = temps.next();
    crate::text::w(format_args!("  %{p0} = getelementptr inbounds {{ ptr, i64, i64 }}, ptr %l{}, i32 0, i32 0\n", dest.0), ir);
    { crate::text::w(format_args!("  store ptr %{}, ptr %{}\n", buffer, p0), ir); };
    let p1 = temps.next();
    crate::text::w(format_args!("  %{p1} = getelementptr inbounds {{ ptr, i64, i64 }}, ptr %l{}, i32 0, i32 1\n", dest.0), ir);
    { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", len, p1), ir); };
    let p2 = temps.next();
    crate::text::w(format_args!("  %{p2} = getelementptr inbounds {{ ptr, i64, i64 }}, ptr %l{}, i32 0, i32 2\n", dest.0), ir);
    { crate::text::w(format_args!("  store i64 %{}, ptr %{}\n", len, p2), ir); };
    { crate::text::w(format_args!("  br label %{}\n", fin), ir); };
    { crate::text::w(format_args!("{}:\n", fin), ir); };
    { crate::text::w(format_args!("  br label %{}\n", done_lbl), ir); };
    { crate::text::w(format_args!("{}:\n", done_lbl), ir); };
    Ok(())
}

/// A float's own method: `to_bits` reinterprets, `abs` drops the sign,
/// `is_nan` is the unordered comparison the value makes with itself, and
/// `classify` answers the kind the value falls into as a `core::num::FpCategory`
/// tag — a question the exponent and mantissa answer, which is why this is three
/// integer tests rather than a floating-point comparison.
fn emit_float_method(
    item: &CodegenItem<'_>,
    dest: Local,
    dest_ty: Ty,
    op: busty_mir::FloatMethod,
    value: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (v, ty) = value_of(item, value, temps, ir)?;
    let is_f32 = matches!(ty, Ty::Float(busty_store::FloatTy::F32));
    match op {
        busty_mir::FloatMethod::ToBits => {
            if is_f32 {
                let bits = temps.next();
                { crate::text::w(format_args!("  %{} = bitcast float {} to i32\n", bits, v), ir); };
                // At the destination's own type. The widening a format argument
                // needs is the one emitted where the value is loaded (`load i32`,
                // then `zext … to i64`), and an i64 written into this `alloca i32`
                // is four bytes past the slot: LLVM accepts it, the native
                // backend's eight-byte slot floor hides it in the slot's own
                // padding, and a frame whose neighbour is live corrupts it.
                { crate::text::w(format_args!("  store i32 %{}, ptr %l{}\n", bits, dest.0), ir); };
            } else {
                let bits = temps.next();
                { crate::text::w(format_args!("  %{} = bitcast double {} to i64\n", bits, v), ir); };
                { crate::text::w(format_args!("  store i64 %{}, ptr %l{}\n", bits, dest.0), ir); };
            }
        }
        busty_mir::FloatMethod::Abs => {
            let mag = temps.next();
            if is_f32 {
                { crate::text::w(format_args!("  %{} = call float @llvm.fabs.f32(float {})\n", mag, v), ir); };
                { crate::text::w(format_args!("  store float %{}, ptr %l{}\n", mag, dest.0), ir); };
            } else {
                { crate::text::w(format_args!("  %{} = call double @llvm.fabs.f64(double {})\n", mag, v), ir); };
                { crate::text::w(format_args!("  store double %{}, ptr %l{}\n", mag, dest.0), ir); };
            }
        }
        busty_mir::FloatMethod::Floor
        | busty_mir::FloatMethod::Ceil
        | busty_mir::FloatMethod::Sqrt
        | busty_mir::FloatMethod::Trunc
        | busty_mir::FloatMethod::Round => {
            // The rounding and the root are LLVM's own intrinsics, at the width
            // of the value: each is the IEEE-754 answer exactly, so a `NaN` and an
            // infinity pass through untouched and `sqrt` of a negative is a `NaN`.
            let name = match op {
                busty_mir::FloatMethod::Floor => "floor",
                busty_mir::FloatMethod::Ceil => "ceil",
                busty_mir::FloatMethod::Trunc => "trunc",
                // `round` is half away from zero, which is what rustc's `round`
                // is and what `llvm.round` computes; `.5` ties go outward, not to
                // even, so this is not the intrinsic round-to-integer ones use.
                busty_mir::FloatMethod::Round => "round",
                _ => "sqrt",
            };
            let float_ty = if is_f32 { "float" } else { "double" };
            let intrinsic = format!("llvm.{name}.{}", if is_f32 { "f32" } else { "f64" });
            let rounded = temps.next();
            { crate::text::w(format_args!("  %{} = call {} @{}({} {})\n", rounded, float_ty, intrinsic, float_ty, v), ir); };
            { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", float_ty, rounded, dest.0), ir); };
        }
        busty_mir::FloatMethod::IsNan => {
            // `x != x` is the answer, and `fcmp uno` is that comparison: unordered
            // is true of exactly the pairs where one side is a `NaN`, and both
            // sides here are the value itself.
            let unordered = temps.next();
            let float_ty = if is_f32 { "float" } else { "double" };
            { crate::text::w(format_args!("  %{} = fcmp uno {} {}, {}\n", unordered, float_ty, v, v), ir); };
            { crate::text::w(format_args!("  store i1 %{}, ptr %l{}\n", unordered, dest.0), ir); };
        }
        busty_mir::FloatMethod::IsFinite => {
            // `is_finite` is the exponent's every-bit-set, complemented: a full
            // exponent is `Inf` or `NaN` and nothing else. Read in the integer
            // domain rather than as `fabs(x) < inf`, because an ordered comparison
            // against an infinity needs a float constant and is false for a `NaN`
            // on both sides, and because the shift-and-mask is the read
            // `classify` one arm below already makes.
            let (bits_ty, float_ty, exp_shift, exp_mask) = if is_f32 {
                ("i32", "float", 23u32, 255u64)
            } else {
                ("i64", "double", 52u32, 2047u64)
            };
            let bits = temps.next();
            { crate::text::w(format_args!("  %{} = bitcast {} {} to {}\n", bits, float_ty, v, bits_ty), ir); };
            let shifted = temps.next();
            { crate::text::w(format_args!("  %{} = lshr {} %{}, {}\n", shifted, bits_ty, bits, exp_shift), ir); };
            let exp = temps.next();
            { crate::text::w(format_args!("  %{} = and {} %{}, {}\n", exp, bits_ty, shifted, exp_mask), ir); };
            let finite = temps.next();
            { crate::text::w(format_args!("  %{} = icmp ne {} %{}, {}\n", finite, bits_ty, exp, exp_mask), ir); };
            { crate::text::w(format_args!("  store i1 %{}, ptr %l{}\n", finite, dest.0), ir); };
        }
        busty_mir::FloatMethod::IsInfinite => {
            // A full exponent and an empty mantissa: the same integer read
            // `is_finite` and `classify` make, without a float comparison that
            // would need an infinity constant.
            let (bits_ty, float_ty, exp_shift, exp_mask, mant_mask) = if is_f32 {
                ("i32", "float", 23u32, 255u64, 8_388_607u64)
            } else {
                ("i64", "double", 52u32, 2047u64, 4_503_599_627_370_495u64)
            };
            let bits = temps.next();
            { crate::text::w(format_args!("  %{} = bitcast {} {} to {}\n", bits, float_ty, v, bits_ty), ir); };
            let shifted = temps.next();
            { crate::text::w(format_args!("  %{} = lshr {} %{}, {}\n", shifted, bits_ty, bits, exp_shift), ir); };
            let exp = temps.next();
            { crate::text::w(format_args!("  %{} = and {} %{}, {}\n", exp, bits_ty, shifted, exp_mask), ir); };
            let exp_max = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq {} %{}, {}\n", exp_max, bits_ty, exp, exp_mask), ir); };
            let mant = temps.next();
            { crate::text::w(format_args!("  %{} = and {} %{}, {}\n", mant, bits_ty, bits, mant_mask), ir); };
            let mant_zero = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq {} %{}, 0\n", mant_zero, bits_ty, mant), ir); };
            let infinite = temps.next();
            { crate::text::w(format_args!("  %{} = and i1 %{}, %{}\n", infinite, exp_max, mant_zero), ir); };
            { crate::text::w(format_args!("  store i1 %{}, ptr %l{}\n", infinite, dest.0), ir); };
        }
        busty_mir::FloatMethod::IsSignNegative | busty_mir::FloatMethod::IsSignPositive => {
            // The sign bit and nothing else: `-0.0` is negative and `-NaN` is too,
            // which no comparison answers — `-0.0 < 0.0` is false — so the read is
            // the same integer one `is_finite` makes, at the bit above the exponent.
            let (bits_ty, float_ty, sign_shift) = if is_f32 { ("i32", "float", 31u32) } else { ("i64", "double", 63u32) };
            let bits = temps.next();
            { crate::text::w(format_args!("  %{} = bitcast {} {} to {}\n", bits, float_ty, v, bits_ty), ir); };
            let sign = temps.next();
            { crate::text::w(format_args!("  %{} = lshr {} %{}, {}\n", sign, bits_ty, bits, sign_shift), ir); };
            let set = temps.next();
            let pred = match op {
                busty_mir::FloatMethod::IsSignNegative => "ne",
                _ => "eq",
            };
            { crate::text::w(format_args!("  %{} = icmp {} {} %{}, 0\n", set, pred, bits_ty, sign), ir); };
            { crate::text::w(format_args!("  store i1 %{}, ptr %l{}\n", set, dest.0), ir); };
        }
        busty_mir::FloatMethod::Classify => {
            // `FpCategory::{Nan, Infinite, Zero, Subnormal, Normal}` are tags
            // 0..=4 in the declaration order the prelude gives them. The sign bit
            // sits above the exponent, so it is masked off after the shift.
            let (bits_ty, float_ty, exp_shift, exp_mask, mant_mask) = if is_f32 {
                ("i32", "float", 23u32, 255u64, 8_388_607u64)
            } else {
                ("i64", "double", 52u32, 2047u64, 4_503_599_627_370_495u64)
            };
            let bits = temps.next();
            { crate::text::w(format_args!("  %{} = bitcast {} {} to {}\n", bits, float_ty, v, bits_ty), ir); };
            let shifted = temps.next();
            { crate::text::w(format_args!("  %{} = lshr {} %{}, {}\n", shifted, bits_ty, bits, exp_shift), ir); };
            let exp = temps.next();
            { crate::text::w(format_args!("  %{} = and {} %{}, {}\n", exp, bits_ty, shifted, exp_mask), ir); };
            let mant = temps.next();
            { crate::text::w(format_args!("  %{} = and {} %{}, {}\n", mant, bits_ty, bits, mant_mask), ir); };
            let exp_zero = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq {} %{}, 0\n", exp_zero, bits_ty, exp), ir); };
            let exp_max = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq {} %{}, {}\n", exp_max, bits_ty, exp, exp_mask), ir); };
            let mant_zero = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq {} %{}, 0\n", mant_zero, bits_ty, mant), ir); };
            // A zero exponent with a zero mantissa is `Zero`, and with a non-zero
            // one `Subnormal`; a full exponent is `Infinite` or `Nan` by the same
            // question; every other exponent is `Normal`.
            let sub_or_zero = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, i32 2, i32 3\n", sub_or_zero, mant_zero), ir); };
            let inf_or_nan = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, i32 1, i32 0\n", inf_or_nan, mant_zero), ir); };
            let finite = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, i32 %{}, i32 4\n", finite, exp_zero, sub_or_zero), ir); };
            let tag = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, i32 %{}, i32 %{}\n", tag, exp_max, inf_or_nan, finite), ir); };
            let adt_ty = item.llvm(dest_ty);
            let tagged = temps.next();
            { crate::text::w(format_args!("  %{} = insertvalue {} undef, i32 %{}, 0\n", tagged, adt_ty, tag), ir); };
            { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", adt_ty, tagged, dest.0), ir); };
        }
    }
    Ok(())
}

/// `m.entry(k)`: the block and the key, laid out as the prelude's
/// `BTreeEntry` lays them — the pointer, then the key at its own alignment.
fn emit_btree_entry(
    item: &CodegenItem<'_>,
    dest: Local,
    map: &Place,
    key: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let dest_ty = item.mir.locals.get(dest.0 as usize).copied().unwrap_or(Ty::Unit);
    let Ty::Adt(def) = dest_ty else {
        return Err(format!("an entry built into a `{}`", dest_ty.name()));
    };
    let from_builtin = item.builtin_row(def).map(|row| row.args.clone()).unwrap_or_default();
    let params = if from_builtin.is_empty() {
        item.instance_types(def).map(|args| args.to_vec()).unwrap_or_default()
    } else {
        from_builtin
    };
    let (_key_ty, _value_ty) = match (params.first().copied(), params.get(1).copied()) {
        (Some(k), Some(v)) => (k, v),
        _ => return Err("a `btree_map::Entry` instantiation with no key or value".to_owned()),
    };
    let (block, _) = btree::block_of_place(item, map, temps, ir)?;
    let (key_value, key_actual) = value_of(item, key, temps, ir)?;
    let adt_ty = item.llvm(dest_ty);
    let layout = item.layout(def).cloned().unwrap_or_default();
    // `entry(k)`'s answer carries the block and the key either way; what an enum
    // adds is a tag saying which of the two variants is live. The tag is the
    // table's own answer — `busty_btree_contains` — so no branch is emitted and
    // nothing is guessed at the call site. The two payload slots are the same
    // shape (`{ block, key }`), and both are written, so a later read of either
    // one is a value rather than whatever was on the stack.
    let payload = |slot_ty: Ty, value: &str, ir: &mut String, temps: &mut TempCounter| -> (String, String) {
        let slot_llvm = item.llvm(slot_ty);
        let with_block = temps.next();
        { crate::text::w(format_args!("  %{} = insertvalue {} undef, ptr %{}, 0\n", with_block, slot_llvm, block), ir); };
        let with_key = temps.next();
        { crate::text::w(format_args!("  %{} = insertvalue {} %{}, {} {}, 1\n", with_key, slot_llvm, with_block, item.llvm(key_actual), value), ir); };
        (with_key, slot_llvm)
    };
    if !layout.has_tag {
        let (with_key, _) = payload(dest_ty, &key_value, ir, temps);
        { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", adt_ty, with_key, dest.0), ir); };
        return Ok(());
    }
    let Some(slots) = layout.variants.iter().map(|variant| variant.fields.first().copied()).collect::<Option<Vec<Ty>>>() else {
        return Err("a `btree_map::Entry` whose variants carry no payload".to_owned());
    };
    if slots.len() != 2 {
        return Err(format!("a `btree_map::Entry` with {} variants", slots.len()));
    }
    let key_address = temps.slot(&item.llvm(key_actual));
    { crate::text::w(format_args!("  store {} {}, ptr %{}, align {}\n", item.llvm(key_actual), key_value, key_address, align_of(item, key_actual)), ir); };
    let present = temps.next();
    { crate::text::w(format_args!("  %{} = call i32 @busty_btree_contains(ptr noundef %{}, ptr noundef %{})\n", present, block, key_address), ir); };
    let (vacant, vacant_llvm) = payload(slots[0], &key_value, ir, temps);
    let (occupied, occupied_llvm) = payload(slots[1], &key_value, ir, temps);
    let tagged = temps.next();
    { crate::text::w(format_args!("  %{} = insertvalue {} undef, i32 %{}, 0\n", tagged, adt_ty, present), ir); };
    let with_vacant = temps.next();
    { crate::text::w(format_args!("  %{} = insertvalue {} %{}, {} %{}, 1\n", with_vacant, adt_ty, tagged, vacant_llvm, vacant), ir); };
    let with_occupied = temps.next();
    { crate::text::w(format_args!("  %{} = insertvalue {} %{}, {} %{}, 2\n", with_occupied, adt_ty, with_vacant, occupied_llvm, occupied), ir); };
    { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", adt_ty, with_occupied, dest.0), ir); };
    Ok(())
}

/// `map.keys()` and its six siblings: the walk's three words, built in its own
/// aggregate type — the table's block, the front cursor at zero, and the back
/// cursor at the table's length. It is one value rather than three field stores
/// because the block is the runtime's `ptr` and the map is an aggregate: writing
/// one into a slot typed for the other is a module an assembler rejects, which is
/// exactly what the second backend said about the first cut of this.
fn emit_btree_walk(
    item: &CodegenItem<'_>,
    dest: Local,
    map: &Place,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let dest_ty = item.mir.locals.get(dest.0 as usize).copied().unwrap_or(Ty::Unit);
    let llvm_ty = item.llvm(dest_ty);
    let (block, _) = btree::block_of_place(item, map, temps, ir)?;
    let len = temps.next();
    { crate::text::w(format_args!("  %{} = call i64 @busty_btree_len(ptr noundef %{})\n", len, block), ir); };
    let with_block = temps.next();
    { crate::text::w(format_args!("  %{} = insertvalue {} undef, ptr %{}, 0\n", with_block, llvm_ty, block), ir); };
    let at = temps.next();
    { crate::text::w(format_args!("  %{} = insertvalue {} %{}, i64 0, 1\n", at, llvm_ty, with_block), ir); };
    let end = temps.next();
    { crate::text::w(format_args!("  %{} = insertvalue {} %{}, i64 %{}, 2\n", end, llvm_ty, at, len), ir); };
    { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", llvm_ty, end, dest.0), ir); };
    Ok(())
}

/// The table pointer and the key an entry-shaped value carries: a `BTreeEntry`,
/// `VacantEntry` or `OccupiedEntry` struct is `{ block, key }`; an `Entry` enum is
/// the tag followed by the same pair in either variant's slot, and both slots are
/// written by `emit_btree_entry`, so slot 0 is a value whichever variant is live.
fn entry_block_and_key(
    item: &CodegenItem<'_>,
    value: &str,
    entry_ty: Ty,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(String, String), String> {
    let Ty::Adt(def) = entry_ty else {
        return Err(format!("an entry shaped `{}`", entry_ty.name()));
    };
    let mut base = value.to_owned();
    let mut base_llvm = item.llvm(entry_ty);
    if item.layout(def).is_some_and(|layout| layout.has_tag) {
        let Some(payload_ty) = item.layout(def).and_then(|layout| layout.variants.first()).and_then(|variant| variant.fields.first().copied()) else {
            return Err("a `btree_map::Entry` whose variants carry no payload".to_owned());
        };
        let payload_llvm = item.llvm(payload_ty);
        let extracted = temps.next();
        { crate::text::w(format_args!("  %{} = extractvalue {} {}, 1\n", extracted, base_llvm, base), ir); };
        base = irwrite::ssa(&extracted);
        base_llvm = payload_llvm;
    }
    let block = temps.next();
    { crate::text::w(format_args!("  %{} = extractvalue {} {}, 0\n", block, base_llvm, base), ir); };
    let key = temps.next();
    { crate::text::w(format_args!("  %{} = extractvalue {} {}, 1\n", key, base_llvm, base), ir); };
    Ok((irwrite::ssa(&block), irwrite::ssa(&key)))
}

/// `e.or_insert(v)`: the stored value's address, inserted in sorted position
/// when the key was absent.
fn emit_btree_or_insert(
    item: &CodegenItem<'_>,
    dest: Local,
    entry: &Operand,
    value: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
    glues: &mut Glues,
) -> Result<(), String> {
    let (entry_value, entry_ty) = value_of(item, entry, temps, ir)?;
    let Ty::Adt(def) = entry_ty else {
        return Err(format!("an `or_insert` over a `{}`", entry_ty.name()));
    };
    let from_builtin = item.builtin_row(def).map(|row| row.args.clone()).unwrap_or_default();
    let params = if from_builtin.is_empty() {
        item.instance_types(def).map(|args| args.to_vec()).unwrap_or_default()
    } else {
        from_builtin
    };
    let (key_ty, value_ty) = match (params.first().copied(), params.get(1).copied()) {
        (Some(k), Some(v)) => (k, v),
        _ => return Err("a `BTreeEntry` instantiation with no key or value".to_owned()),
    };
    // An `Entry` enum is the tag beside the same block-and-key pair, and both
    // payload slots are written by `emit_btree_entry`, so one extraction serves
    // `or_insert` on the enum and on the payload struct alike.
    let (block, key_value) = entry_block_and_key(item, &entry_value, entry_ty, temps, ir)?;
    let key_address = temps.slot(&item.llvm(key_ty));
    { crate::text::w(format_args!("  store {} {}, ptr %{}, align {}\n", item.llvm(key_ty), key_value, key_address, align_of(item, key_ty)), ir); };
    let (value_result, _) = value_of(item, value, temps, ir)?;
    let value_address = temps.slot(&item.llvm(value_ty));
    { crate::text::w(format_args!("  store {} {}, ptr %{}, align {}\n", item.llvm(value_ty), value_result, value_address, align_of(item, value_ty)), ir); };
    // `or_insert` writes only when the key is absent: `busty_btree_insert` would
    // replace the stored value, and an existing entry must keep the value it had.
    let inserted = temps.next();
    { crate::text::w(format_args!("  %{} = call i32 @busty_btree_insert_absent(ptr noundef {}, ptr noundef %{}, ptr noundef %{})\n", inserted, block, key_address, value_address), ir); };
    let at = temps.next();
    { crate::text::w(format_args!("  %{} = call ptr @busty_btree_get(ptr noundef {}, ptr noundef %{})\n", at, block, key_address), ir); };
    { crate::text::w(format_args!("  store ptr %{}, ptr %l{}\n", at, dest.0), ir); };
    // An entry that was already there keeps the value it had, so neither argument
    // this call carried in was stored: the key's buffer and, if the value owns
    // anything, the value's are the line's to release. The key is released here
    // and not in `busty_btree_insert_absent` because the probe above re-reads it —
    // which is why that entry point leaves one buffer behind for every
    // `or_insert` that found its key.
    let stored = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ne i32 %{}, 0\n", stored, inserted), ir); };
    let (release, done) = (temps.next(), temps.next());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n{}:\n", stored, done, release, release), ir); };
    if sequence_element_glue(item, value_ty) {
        emit_drop(item, value_ty, format!("%{value_address}"), temps, ir, glues)?;
    }
    { crate::text::w(format_args!("  call void @busty_btree_release_unstored_key(ptr noundef {}, ptr noundef %{})\n", block, key_address), ir); };
    { crate::text::w(format_args!("  br label %{}\n{}:\n", done, done), ir); };
    Ok(())
}

/// The key and value types an entry instantiation carries: `Entry<K, V>`,
/// `VacantEntry<K, V>`, `OccupiedEntry<K, V>` or the `BTreeEntry<K, V>`
/// payload all spell the pair the same way.
fn btree_entry_types(item: &CodegenItem<'_>, entry_ty: Ty) -> Result<(Ty, Ty), String> {
    let Ty::Adt(def) = entry_ty else {
        return Err(format!("an entry shaped `{}`", entry_ty.name()));
    };
    let from_builtin = item.builtin_row(def).map(|row| row.args.clone()).unwrap_or_default();
    let params = if from_builtin.is_empty() {
        item.instance_types(def).map(|args| args.to_vec()).unwrap_or_default()
    } else {
        from_builtin
    };
    match (params.first().copied(), params.get(1).copied()) {
        (Some(k), Some(v)) => Ok((k, v)),
        _ => Err("a `btree_map::Entry` instantiation with no key or value".to_owned()),
    }
}

/// Whether the entry's key is already in its table.
fn emit_btree_entry_present(
    item: &CodegenItem<'_>,
    dest: Local,
    entry: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (entry_value, entry_ty) = value_of(item, entry, temps, ir)?;
    let (key_ty, _) = btree_entry_types(item, entry_ty)?;
    let (block, key_value) = entry_block_and_key(item, &entry_value, entry_ty, temps, ir)?;
    let key_address = temps.slot(&item.llvm(key_ty));
    { crate::text::w(format_args!("  store {} {}, ptr %{}, align {}\n", item.llvm(key_ty), key_value, key_address, align_of(item, key_ty)), ir); };
    let status = temps.next();
    { crate::text::w(format_args!("  %{} = call i32 @busty_btree_contains(ptr noundef {}, ptr noundef %{})\n", status, block, key_address), ir); };
    let flag = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ne i32 %{}, 0\n", flag, status), ir); };
    { crate::text::w(format_args!("  store i1 %{}, ptr %l{}\n", flag, dest.0), ir); };
    Ok(())
}

/// `o.get()` / `o.get_mut()` / `o.into_mut()`: the stored value's address.
/// `release_key` is `into_mut`'s: it consumes the entry, so the probe key an
/// occupied entry still owns goes back. A key the table no longer holds — a
/// `remove` between the `entry` and this read, which rustc refuses at checkout
/// because its entry borrows the table — is a loud abort in the runtime rather
/// than a null dereference.
fn emit_btree_entry_slot(
    item: &CodegenItem<'_>,
    dest: Local,
    entry: &Operand,
    release_key: bool,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (entry_value, entry_ty) = value_of(item, entry, temps, ir)?;
    let (key_ty, _) = btree_entry_types(item, entry_ty)?;
    let (block, key_value) = entry_block_and_key(item, &entry_value, entry_ty, temps, ir)?;
    let key_address = temps.slot(&item.llvm(key_ty));
    { crate::text::w(format_args!("  store {} {}, ptr %{}, align {}\n", item.llvm(key_ty), key_value, key_address, align_of(item, key_ty)), ir); };
    let at = temps.next();
    { crate::text::w(format_args!("  %{} = call ptr @busty_btree_get(ptr noundef {}, ptr noundef %{})\n", at, block, key_address), ir); };
    if release_key {
        { crate::text::w(format_args!("  call void @busty_btree_release_unstored_key(ptr noundef {}, ptr noundef %{})\n", block, key_address), ir); };
    }
    let gone = temps.next();
    let ok = temps.next();
    let missing = temps.next();
    { crate::text::w(format_args!("  %{gone} = icmp eq ptr %{at}, null\n  br i1 %{gone}, label %{missing}, label %{ok}\n{missing}:\n  call void @busty_btree_entry_missing()\n  unreachable\n{ok}:\n"), ir); };
    { crate::text::w(format_args!("  store ptr %{}, ptr %l{}\n", at, dest.0), ir); };
    Ok(())
}

/// `o.insert(v)`: `v` takes the occupied slot's place and the value it replaced
/// is answered. The entry is borrowed, so its probe key stays alive; the old
/// value is copied out to the destination and the slot now owns the new value.
fn emit_btree_entry_insert(
    item: &CodegenItem<'_>,
    dest: Local,
    entry: &Operand,
    value: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (entry_value, entry_ty) = value_of(item, entry, temps, ir)?;
    let (key_ty, value_ty) = btree_entry_types(item, entry_ty)?;
    let (block, key_value) = entry_block_and_key(item, &entry_value, entry_ty, temps, ir)?;
    let key_address = temps.slot(&item.llvm(key_ty));
    { crate::text::w(format_args!("  store {} {}, ptr %{}, align {}\n", item.llvm(key_ty), key_value, key_address, align_of(item, key_ty)), ir); };
    let (new_value, _) = value_of(item, value, temps, ir)?;
    let new_address = temps.slot(&item.llvm(value_ty));
    { crate::text::w(format_args!("  store {} {}, ptr %{}, align {}\n", item.llvm(value_ty), new_value, new_address, align_of(item, value_ty)), ir); };
    let old_address = temps.slot(&item.llvm(value_ty));
    { crate::text::w(format_args!("  call void @busty_btree_entry_insert(ptr noundef {}, ptr noundef %{}, ptr noundef %{}, ptr noundef %{})\n", block, key_address, new_address, old_address), ir); };
    let old_value = temps.next();
    { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", old_value, item.llvm(value_ty), old_address), ir); };
    { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", item.llvm(value_ty), old_value, dest.0), ir); };
    Ok(())
}

/// `o.remove()`: the value is taken out of the occupied slot and answered, and
/// the entry is consumed. The table releases the key it kept with its slot; the
/// probe key the entry still owns goes back once, through the same release
/// `into_mut` uses. An occupied entry whose map lost the key ends at the loud
/// abort rather than taking whatever sits at a stale index.
fn emit_btree_entry_remove(
    item: &CodegenItem<'_>,
    dest: Local,
    entry: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (entry_value, entry_ty) = value_of(item, entry, temps, ir)?;
    let (key_ty, value_ty) = btree_entry_types(item, entry_ty)?;
    let (block, key_value) = entry_block_and_key(item, &entry_value, entry_ty, temps, ir)?;
    let key_address = temps.slot(&item.llvm(key_ty));
    { crate::text::w(format_args!("  store {} {}, ptr %{}, align {}\n", item.llvm(key_ty), key_value, key_address, align_of(item, key_ty)), ir); };
    let old_address = temps.slot(&item.llvm(value_ty));
    { crate::text::w(format_args!("  call void @busty_btree_entry_remove(ptr noundef {}, ptr noundef %{}, ptr noundef %{})\n", block, key_address, old_address), ir); };
    { crate::text::w(format_args!("  call void @busty_btree_release_unstored_key(ptr noundef {}, ptr noundef %{})\n", block, key_address), ir); };
    let old_value = temps.next();
    { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", old_value, item.llvm(value_ty), old_address), ir); };
    { crate::text::w(format_args!("  store {} %{}, ptr %l{}\n", item.llvm(value_ty), old_value, dest.0), ir); };
    Ok(())
}

/// `o.remove_entry()`: the key the table kept and the value from its slot,
/// taken out together and answered as a pair, with the entry consumed. The
/// table's key moves into the caller's pair (it is not released), the value
/// leaves the slot owning its buffer, and the probe key the entry still owns
/// goes back once — the same release `into_mut` and `remove` use.
fn emit_btree_entry_remove_entry(
    item: &CodegenItem<'_>,
    dest: Local,
    entry: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (entry_value, entry_ty) = value_of(item, entry, temps, ir)?;
    let (key_ty, value_ty) = btree_entry_types(item, entry_ty)?;
    let (block, key_value) = entry_block_and_key(item, &entry_value, entry_ty, temps, ir)?;
    let key_address = temps.slot(&item.llvm(key_ty));
    { crate::text::w(format_args!("  store {} {}, ptr %{}, align {}\n", item.llvm(key_ty), key_value, key_address, align_of(item, key_ty)), ir); };
    let key_out = temps.slot(&item.llvm(key_ty));
    let value_out = temps.slot(&item.llvm(value_ty));
    { crate::text::w(format_args!("  call void @busty_btree_entry_remove_entry(ptr noundef {}, ptr noundef %{}, ptr noundef %{}, ptr noundef %{})\n", block, key_address, key_out, value_out), ir); };
    { crate::text::w(format_args!("  call void @busty_btree_release_unstored_key(ptr noundef {}, ptr noundef %{})\n", block, key_address), ir); };
    let key_taken = temps.next();
    { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", key_taken, item.llvm(key_ty), key_out), ir); };
    let value_taken = temps.next();
    { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", value_taken, item.llvm(value_ty), value_out), ir); };
    let dest_ty = item.mir.locals.get(dest.0 as usize).copied().unwrap_or(Ty::Unit);
    let Ty::Tuple(_) = dest_ty else {
        return Err(format!("a `remove_entry` pair built into a `{}`", dest_ty.name()));
    };
    let pair_ty = item.llvm(dest_ty);
    let key_slot = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr {}, ptr %l{}, i64 0, i32 0\n", key_slot, pair_ty, dest.0), ir); };
    { crate::text::w(format_args!("  store {} %{}, ptr %{}\n", item.llvm(key_ty), key_taken, key_slot), ir); };
    let value_slot = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr {}, ptr %l{}, i64 0, i32 1\n", value_slot, pair_ty, dest.0), ir); };
    { crate::text::w(format_args!("  store {} %{}, ptr %{}\n", item.llvm(value_ty), value_taken, value_slot), ir); };
    Ok(())
}

/// The two payload slots of the `Cow` enum — variant 0's `&B` and variant 1's
/// `String` — and the tag's `i1`, which is the enum's `i32` tag compared against
/// the `Borrowed` discriminant. rustc's `Cow` is an enum, so the halves are the
/// variants' fields rather than two members of one struct.
fn cow_halves(item: &CodegenItem<'_>, ty: Ty, v: &str, temps: &mut TempCounter, ir: &mut String) -> Result<(String, String, String), String> {
    let Ty::Adt(def) = ty else {
        return Err(format!("a `Cow` over a `{}`", ty.name()));
    };
    let Some(layout) = item.layout(def).cloned() else {
        return Err(format!("no layout for def {def}"));
    };
    let adt_ty = item.llvm(ty);
    let borrowed_slot = layout.llvm_index(0, 0, item.layouts, item.tuples, item.pointees).ok_or_else(|| "the `Cow` layout has no borrowed half".to_string())?;
    let owned_slot = layout.llvm_index(1, 0, item.layouts, item.tuples, item.pointees).ok_or_else(|| "the `Cow` layout has no owned half".to_string())?;
    let tag = temps.next();
    { crate::text::w(format_args!("  %{} = extractvalue {} {}, 0\n", tag, adt_ty, v), ir); };
    let owned_flag = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ne i32 %{}, 0\n", owned_flag, tag), ir); };
    let borrowed = temps.next();
    { crate::text::w(format_args!("  %{} = extractvalue {} {}, {}\n", borrowed, adt_ty, v, borrowed_slot), ir); };
    let owned = temps.next();
    { crate::text::w(format_args!("  %{} = extractvalue {} {}, {}\n", owned, adt_ty, v, owned_slot), ir); };
    Ok((borrowed, owned, owned_flag))
}

/// A `Cow` view (`as_ref`): the borrowed text or the owned text's view. The
/// layout is the enum's — an `i32` tag, the borrowed variant's `&B`, the owned
/// variant's `String` — and the variant decides.
fn emit_cow_view(
    item: &CodegenItem<'_>,
    dest: Local,
    value: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (v, ty) = value_of(item, value, temps, ir)?;
    let (borrowed, owned, owned_flag) = cow_halves(item, ty, &v, temps, ir)?;
    let owned_data = temps.next();
    crate::text::w(format_args!("  %{owned_data} = extractvalue {{ ptr, i64, i64 }} %{owned}, 0\n"), ir);
    let owned_len = temps.next();
    crate::text::w(format_args!("  %{owned_len} = extractvalue {{ ptr, i64, i64 }} %{owned}, 1\n"), ir);
    let view = temps.next();
    crate::text::w(format_args!("  %{view} = insertvalue {{ ptr, i64 }} undef, ptr %{owned_data}, 0\n"), ir);
    let view2 = temps.next();
    crate::text::w(format_args!("  %{view2} = insertvalue {{ ptr, i64 }} %{view}, i64 %{owned_len}, 1\n"), ir);
    let chosen = temps.next();
    crate::text::w(format_args!("  %{chosen} = select i1 %{owned_flag}, {{ ptr, i64 }} %{view2}, {{ ptr, i64 }} %{borrowed}\n"), ir);
    crate::text::w(format_args!("  store {{ ptr, i64 }} %{chosen}, ptr %l{}\n", dest.0), ir);
    Ok(())
}

/// Arm a `catch_unwind` checkpoint at the `Rvalue::CatchUnwind` marker.
///
/// The marker is the first statement of the block the lowering built for the
/// guarded call (`lower_catch_unwind`'s `call_bb`); the caught block it built
/// immediately before that block answers `Err(())`. This arms a record on the
/// unwind chain — previous head, the catch cleanup below, the armed flag,
/// then the `jmp_buf` — pushes it, and calls `busty_catch_set` over it. The
/// statements that follow in this block (the call and the `Ok` answer) are
/// emitted in a fresh label, so the setjmp's two ways back land apart: 0
/// falls into the call, non-zero branches to the caught block. The block's
/// terminator disarms and frees the record (see the block loop); on the
/// caught path the walker has already run this record's cleanup, which
/// longjmps here, and the trampoline in `CATCH_RUNTIME` has reset the chain
/// to the record's predecessor before the longjmp, so the caught block runs
/// with a clean chain and this frame's own record still on it for a later
/// panic.
///
/// The record is malloc'd per execution of the marker — 224 bytes: 24 of
/// header past `armed` plus the 200-byte glibc `jmp_buf` — because a loop
/// re-arming it would otherwise overwrite a checkpoint an outer call still
/// needs. `checked_allocation` gives a null malloc the abort panic path
/// needs before the fresh label is opened.
fn emit_catch_arm(
    _item: &CodegenItem<'_>,
    catch_open: &mut Option<(String, String, String)>,
    index: usize,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    // MIR builds caught_bb then call_bb back to back, so the caught block is
    // the one before the arm's block.
    let caught = format!("b{}", index - 1);
    let record = temps.next();
    { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 noundef 224)\n", record), ir); };
    checked_allocation(&irwrite::ssa(&record), temps, ir);
    let prev = temps.next();
    { crate::text::w(format_args!("  %{} = load ptr, ptr @busty_unwind_top\n", prev), ir); };
    { crate::text::w(format_args!("  store ptr %{}, ptr %{}\n", prev, record), ir); };
    let cleanup_slot = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds i8, ptr %{}, i64 8\n", cleanup_slot, record), ir); };
    { crate::text::w(format_args!("  store ptr @__busty_catch_cleanup, ptr %{}\n", cleanup_slot), ir); };
    // `armed` is written here, in the guarded function's frame, before the
    // inline `_setjmp` below saves that frame — a longjmp back therefore
    // finds the flag set. Disarming clears it (block terminator).
    let armed_slot = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds i8, ptr %{}, i64 16\n", armed_slot, record), ir); };
    { crate::text::w(format_args!("  store i32 1, ptr %{}\n", armed_slot), ir); };
    { crate::text::w(format_args!("  store ptr %{}, ptr @busty_unwind_top\n", record), ir); };
    let env_slot = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds i8, ptr %{}, i64 24\n", env_slot, record), ir); };
    let set = temps.next();
    { crate::text::w(format_args!("  %{} = call i32 @_setjmp(ptr noundef %{})\n", set, env_slot), ir); };
    let caught_flag = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ne i32 %{}, 0\n", caught_flag, set), ir); };
    let call_label = temps.label();
    { crate::text::w(format_args!("  br i1 %{}, label %b{}, label %{}\n", caught_flag, index - 1, call_label), ir); };
    { crate::text::w(format_args!("{}:\n", call_label), ir); };
    *catch_open = Some((record, call_label, caught));
    Ok(())
}

/// `String::from(s)`: a buffer holding the length of `s`'s bytes, and a length and
/// capacity set to it. A `&str` of no bytes allocates nothing, which is what
/// `std`'s `String` does — the three words stay zero.
fn emit_string_from(
    item: &CodegenItem<'_>,
    base: &Place,
    source: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (data, len, cap, ptr_slot) = vec_words(item, base, temps, ir)?;
    let (bytes, bytes_len, ty) = sequence_parts_of_value(item, source, temps, ir)?;
    if !is_text(ty) {
        return Err(format!("`String::from({})`, which is not a `&str`", ty.name()));
    }
    // The three words are the destination's before the branch: a `&str` of no
    // bytes takes the other arm and never writes them, and a slot left holding
    // whatever the frame found there is a free of a pointer nobody allocated.
    crate::text::w(format_args!("  store {{ ptr, i64, i64 }} zeroinitializer, ptr %l{}\n", base.local.0), ir);
    let empty = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i64 {}, 0\n", empty, bytes_len), ir); };
    let (copy_bb, done_bb) = (temps.next(), temps.next());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", empty, done_bb, copy_bb), ir); };
    { crate::text::w(format_args!("{}:\n", copy_bb), ir); };
    let buffer = temps.next();
    { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 noundef {})\n", buffer, bytes_len), ir); };
    checked_allocation(&irwrite::ssa(&buffer), temps, ir);
    { crate::text::w(format_args!("  call void @llvm.memcpy.p0.p0.i64(ptr %{}, ptr {}, i64 {}, i1 false)\n", buffer, bytes, bytes_len), ir); };
    { crate::text::w(format_args!("  store ptr %{}, ptr {}\n", buffer, ptr_slot), ir); };
    { crate::text::w(format_args!("  store i64 {}, ptr {}\n", bytes_len, len), ir); };
    { crate::text::w(format_args!("  store i64 {}, ptr {}\n", bytes_len, cap), ir); };
    { crate::text::w(format_args!("  br label %{}\n", done_bb), ir); };
    { crate::text::w(format_args!("{}:\n", done_bb), ir); };
    let _ = data;
    Ok(())
}

/// `s.push_str(t)`: the bytes go at the length, and when the length plus theirs
/// passes the capacity the buffer is reallocated. Growth is `std`'s shape — twice
/// the capacity, and at least eight bytes.
fn emit_str_push(
    item: &CodegenItem<'_>,
    base: &Place,
    value: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (_, len_slot, cap_slot, ptr_slot) = vec_words(item, base, temps, ir)?;
    let (bytes, bytes_len, ty) = sequence_parts_of_value(item, value, temps, ir)?;
    if !is_text(ty) {
        return Err(format!("pushing a `{}` into a `String`", ty.name()));
    }
    let len = temps.next();
    irwrite::load_ty(ir, &len, "i64", &len_slot);
    let want = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, {}\n", want, len, bytes_len), ir); };
    let cap = temps.next();
    irwrite::load_ty(ir, &cap, "i64", &cap_slot);
    // `s.push_str(s.as_str())` hands the string its own bytes. rustc refuses that
    // program — a live borrow of `s` beside a `&mut` one, `E0502` — and this build
    // has no borrow checker, so the copy has to survive it: everything but a
    // literal (which cannot point into the buffer) is copied into a scratch block
    // first, and the scratch goes back to the allocator once it has been appended.
    let literal = matches!(value, Operand::Str(_));
    let from = if literal {
        bytes.clone()
    } else {
        let scratch = temps.next();
        { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 noundef {})\n", scratch, bytes_len), ir); };
        checked_allocation(&irwrite::ssa(&scratch), temps, ir);
        { crate::text::w(format_args!("  call void @llvm.memcpy.p0.p0.i64(ptr %{}, ptr {}, i64 {}, i1 false)\n", scratch, bytes, bytes_len), ir); };
        irwrite::ssa(&scratch)
    };
    let full = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ugt i64 %{}, %{}\n", full, want, cap), ir); };
    let (grow_bb, room_bb) = (temps.next(), temps.next());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", full, grow_bb, room_bb), ir); };
    { crate::text::w(format_args!("{}:\n", grow_bb), ir); };
    let doubled = temps.next();
    { crate::text::w(format_args!("  %{} = shl i64 %{}, 1\n", doubled, cap), ir); };
    let enough = temps.next();
    { crate::text::w(format_args!("  %{} = icmp uge i64 %{}, %{}\n", enough, doubled, want), ir); };
    let smallest = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i64 %{}, i64 %{}\n", smallest, enough, doubled, want), ir); };
    let floor = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ult i64 %{}, 8\n", floor, smallest), ir); };
    let newcap = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i64 8, i64 %{}\n", newcap, floor, smallest), ir); };
    let old = temps.next();
    irwrite::load_ty(ir, &old, "ptr", &ptr_slot);
    let buffer = temps.next();
    { crate::text::w(format_args!("  %{} = call ptr @realloc(ptr noundef %{}, i64 noundef %{})\n", buffer, old, newcap), ir); };
    checked_allocation(&irwrite::ssa(&buffer), temps, ir);
    { crate::text::w(format_args!("  store ptr %{}, ptr {}\n", buffer, ptr_slot), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", newcap, cap_slot), ir); };
    { crate::text::w(format_args!("  br label %{}\n", room_bb), ir); };
    { crate::text::w(format_args!("{}:\n", room_bb), ir); };
    let data = temps.next();
    irwrite::load_ty(ir, &data, "ptr", &ptr_slot);
    let at = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds i8, ptr %{}, i64 %{}\n", at, data, len), ir); };
    { crate::text::w(format_args!("  call void @llvm.memcpy.p0.p0.i64(ptr %{}, ptr {}, i64 {}, i1 false)\n", at, from, bytes_len), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", want, len_slot), ir); };
    if !literal {
        { crate::text::w(format_args!("  call void @free(ptr {})\n", from), ir); };
    }
    Ok(())
}

/// `s.push(c)`: the scalar value's UTF-8 encoding at the length. Room for four
/// bytes is made first — the most any scalar takes — and the length grows by what
/// the character actually used.
fn emit_char_push(
    item: &CodegenItem<'_>,
    base: &Place,
    value: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (_, len_slot, cap_slot, ptr_slot) = vec_words(item, base, temps, ir)?;
    let (code, ty) = value_of(item, value, temps, ir)?;
    if ty != Ty::Char {
        return Err(format!("pushing a `{}` into a `String` with `push`", ty.name()));
    }
    let len = temps.next();
    irwrite::load_ty(ir, &len, "i64", &len_slot);
    let want = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, 4\n", want, len), ir); };
    let cap = temps.next();
    irwrite::load_ty(ir, &cap, "i64", &cap_slot);
    let full = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ugt i64 %{}, %{}\n", full, want, cap), ir); };
    let (grow_bb, room_bb) = (temps.next(), temps.next());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", full, grow_bb, room_bb), ir); };
    { crate::text::w(format_args!("{}:\n", grow_bb), ir); };
    let doubled = temps.next();
    { crate::text::w(format_args!("  %{} = shl i64 %{}, 1\n", doubled, cap), ir); };
    let enough = temps.next();
    { crate::text::w(format_args!("  %{} = icmp uge i64 %{}, %{}\n", enough, doubled, want), ir); };
    let smallest = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i64 %{}, i64 %{}\n", smallest, enough, doubled, want), ir); };
    let floor = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ult i64 %{}, 8\n", floor, smallest), ir); };
    let newcap = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i64 8, i64 %{}\n", newcap, floor, smallest), ir); };
    let old = temps.next();
    irwrite::load_ty(ir, &old, "ptr", &ptr_slot);
    let buffer = temps.next();
    { crate::text::w(format_args!("  %{} = call ptr @realloc(ptr noundef %{}, i64 noundef %{})\n", buffer, old, newcap), ir); };
    checked_allocation(&irwrite::ssa(&buffer), temps, ir);
    { crate::text::w(format_args!("  store ptr %{}, ptr {}\n", buffer, ptr_slot), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", newcap, cap_slot), ir); };
    { crate::text::w(format_args!("  br label %{}\n", room_bb), ir); };
    { crate::text::w(format_args!("{}:\n", room_bb), ir); };
    let data = temps.next();
    irwrite::load_ty(ir, &data, "ptr", &ptr_slot);
    let at = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds i8, ptr %{}, i64 %{}\n", at, data, len), ir); };
    let width = temps.next();
    { crate::text::w(format_args!("  %{} = call i64 @busty_utf8_encode(i32 {}, ptr %{})\n", width, code, at), ir); };
    let after = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, %{}\n", after, len, width), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", after, len_slot), ir); };
    Ok(())
}

/// `s.remove(at)`: the scalar that starts at `at` taken out, the bytes after it
/// moved back over it, and the length shortened by that scalar's width. rustc's
/// `String::remove` panics on an offset past the end — its own message says the
/// char cannot be removed from the end of a string — and on one inside a scalar,
/// which is the char-boundary check `insert` already makes.
fn emit_str_remove(
    item: &CodegenItem<'_>,
    dest: Local,
    base: &Place,
    at: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (_, len_slot, _cap_slot, ptr_slot) = vec_words(item, base, temps, ir)?;
    let (index, index_ty) = value_of(item, at, temps, ir)?;
    if index_ty != Ty::Int(IntTy::Usize) {
        return Err(format!("a remove offset of `{}`", index_ty.name()));
    }
    let len = temps.next();
    irwrite::load_ty(ir, &len, "i64", &len_slot);
    let past = temps.next();
    { crate::text::w(format_args!("  %{} = icmp uge i64 {}, %{}\n", past, index, len), ir); };
    let (far, near) = (temps.next(), temps.next());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", past, far, near), ir); };
    { crate::text::w(format_args!("{}:\n  call void @busty_panic_remove_end()\n  unreachable\n", far), ir); };
    { crate::text::w(format_args!("{}:\n", near), ir); };
    let empty = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i64 {}, 0\n", empty, index), ir); };
    let (inside_bb, fits) = (temps.next(), temps.next());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", empty, fits, inside_bb), ir); };
    { crate::text::w(format_args!("{}:\n", inside_bb), ir); };
    let first = temps.next();
    irwrite::load_ty(ir, &first, "ptr", &ptr_slot);
    let here = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds i8, ptr %{}, i64 {}\n", here, first, index), ir); };
    let byte = temps.next();
    { crate::text::w(format_args!("  %{} = load i8, ptr %{}\n", byte, here), ir); };
    let top = temps.next();
    { crate::text::w(format_args!("  %{} = and i8 %{}, -64\n", top, byte), ir); };
    let continuation = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i8 %{}, -128\n", continuation, top), ir); };
    let (refuse, checked) = (temps.next(), temps.next());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", continuation, refuse, checked), ir); };
    { crate::text::w(format_args!("{}:\n  call void @busty_panic_insert()\n  unreachable\n", refuse), ir); };
    { crate::text::w(format_args!("{}:\n  br label %{}\n", checked, fits), ir); };
    { crate::text::w(format_args!("{}:\n", fits), ir); };
    let data = temps.next();
    irwrite::load_ty(ir, &data, "ptr", &ptr_slot);
    // The scalar's own width is the distance to the offset the decode answers, so
    // a last-scalar removal moves nothing and needs no second boundary test.
    let decoded = temps.next();
    crate::text::w(format_args!("  %{decoded} = call {{ i32, i64 }} @busty_utf8_decode(ptr noundef %{data}, i64 {index}, i64 %{len})\n"), ir);
    let code = temps.next();
    crate::text::w(format_args!("  %{code} = extractvalue {{ i32, i64 }} %{decoded}, 0\n"), ir);
    let next_at = temps.next();
    crate::text::w(format_args!("  %{next_at} = extractvalue {{ i32, i64 }} %{decoded}, 1\n"), ir);
    let width = temps.next();
    { crate::text::w(format_args!("  %{} = sub i64 %{}, {}\n", width, next_at, index), ir); };
    let source = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds i8, ptr %{}, i64 %{}\n", source, data, next_at), ir); };
    let target = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds i8, ptr %{}, i64 {}\n", target, data, index), ir); };
    let tail = temps.next();
    { crate::text::w(format_args!("  %{} = sub i64 %{}, %{}\n", tail, len, next_at), ir); };
    { crate::text::w(format_args!("  call void @llvm.memmove.p0.p0.i64(ptr %{}, ptr %{}, i64 %{}, i1 false)\n", target, source, tail), ir); };
    let after = temps.next();
    { crate::text::w(format_args!("  %{} = sub i64 %{}, %{}\n", after, len, width), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", after, len_slot), ir); };
    { crate::text::w(format_args!("  store i32 %{}, ptr %l{}\n", code, dest.0), ir); };
    Ok(())
}

/// `s.insert(at, c)`: the bytes from `at` moved right by the scalar's width and
/// the scalar encoded into the hole. rustc's `String::insert` is
/// `assert!(self.is_char_boundary(idx))` and then that move, and an
/// `is_char_boundary` is true at the start, at the end, and on a byte that does
/// not continue a character — so the two checks here are its one panic twice.
fn emit_str_insert(
    item: &CodegenItem<'_>,
    base: &Place,
    at: &Operand,
    value: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
    place: &str,
) -> Result<(), String> {
    let (_, len_slot, cap_slot, ptr_slot) = vec_words(item, base, temps, ir)?;
    let (code, ty) = value_of(item, value, temps, ir)?;
    if ty != Ty::Char {
        return Err(format!("inserting a `{}` into a `String`", ty.name()));
    }
    let (index, index_ty) = value_of(item, at, temps, ir)?;
    if index_ty != Ty::Int(IntTy::Usize) {
        return Err(format!("an insert offset of `{}`", index_ty.name()));
    }
    let len = temps.next();
    irwrite::load_ty(ir, &len, "i64", &len_slot);
    let past = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ugt i64 {}, %{}\n", past, index, len), ir); };
    let (far, near) = (temps.next(), temps.next());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", past, far, near), ir); };
    { crate::text::w(format_args!("{}:\n  call void @busty_panic_insert(ptr {})\n  unreachable\n", far, place), ir); };
    { crate::text::w(format_args!("{}:\n", near), ir); };
    let empty = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i64 {}, 0\n", empty, index), ir); };
    let whole = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i64 {}, %{}\n", whole, index, len), ir); };
    let edge = temps.next();
    { crate::text::w(format_args!("  %{} = or i1 %{}, %{}\n", edge, empty, whole), ir); };
    let (inside_bb, refuse, fits) = (temps.next(), temps.next(), temps.next());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", edge, fits, inside_bb), ir); };
    { crate::text::w(format_args!("{}:\n", inside_bb), ir); };
    let first = temps.next();
    irwrite::load_ty(ir, &first, "ptr", &ptr_slot);
    let here = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds i8, ptr %{}, i64 {}\n", here, first, index), ir); };
    let byte = temps.next();
    { crate::text::w(format_args!("  %{} = load i8, ptr %{}\n", byte, here), ir); };
    // A continuation byte is `10xxxxxx`; any byte that is not one starts a
    // character, which is what `str::is_char_boundary` asks.
    let top = temps.next();
    { crate::text::w(format_args!("  %{} = and i8 %{}, -64\n", top, byte), ir); };
    let continuation = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i8 %{}, -128\n", continuation, top), ir); };
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", continuation, refuse, fits), ir); };
    { crate::text::w(format_args!("{}:\n  call void @busty_panic_insert(ptr {})\n  unreachable\n", refuse, place), ir); };
    { crate::text::w(format_args!("{}:\n", fits), ir); };
    // The scalar's width, ahead of the encoding: one byte below 0x80, two below
    // 0x800, three below 0x10000, four above. The hole has to be this wide before
    // the tail moves, and the encoding writes it afterwards.
    let two = temps.next();
    { crate::text::w(format_args!("  %{} = icmp uge i32 {}, 128\n", two, code), ir); };
    let three = temps.next();
    { crate::text::w(format_args!("  %{} = icmp uge i32 {}, 2048\n", three, code), ir); };
    let four = temps.next();
    { crate::text::w(format_args!("  %{} = icmp uge i32 {}, 65536\n", four, code), ir); };
    let w2 = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i64 2, i64 1\n", w2, two), ir); };
    let w3 = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i64 3, i64 %{}\n", w3, three, w2), ir); };
    let width = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i64 4, i64 %{}\n", width, four, w3), ir); };
    let want = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, %{}\n", want, len, width), ir); };
    let cap = temps.next();
    irwrite::load_ty(ir, &cap, "i64", &cap_slot);
    let full = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ugt i64 %{}, %{}\n", full, want, cap), ir); };
    let (grow_bb, room_bb) = (temps.next(), temps.next());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", full, grow_bb, room_bb), ir); };
    { crate::text::w(format_args!("{}:\n", grow_bb), ir); };
    let doubled = temps.next();
    { crate::text::w(format_args!("  %{} = shl i64 %{}, 1\n", doubled, cap), ir); };
    let enough = temps.next();
    { crate::text::w(format_args!("  %{} = icmp uge i64 %{}, %{}\n", enough, doubled, want), ir); };
    let smallest = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i64 %{}, i64 %{}\n", smallest, enough, doubled, want), ir); };
    let floor = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ult i64 %{}, 8\n", floor, smallest), ir); };
    let newcap = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i64 8, i64 %{}\n", newcap, floor, smallest), ir); };
    let old = temps.next();
    irwrite::load_ty(ir, &old, "ptr", &ptr_slot);
    let buffer = temps.next();
    { crate::text::w(format_args!("  %{} = call ptr @realloc(ptr noundef %{}, i64 noundef %{})\n", buffer, old, newcap), ir); };
    checked_allocation(&irwrite::ssa(&buffer), temps, ir);
    { crate::text::w(format_args!("  store ptr %{}, ptr {}\n", buffer, ptr_slot), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", newcap, cap_slot), ir); };
    { crate::text::w(format_args!("  br label %{}\n", room_bb), ir); };
    { crate::text::w(format_args!("{}:\n", room_bb), ir); };
    let data = temps.next();
    irwrite::load_ty(ir, &data, "ptr", &ptr_slot);
    let source = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds i8, ptr %{}, i64 {}\n", source, data, index), ir); };
    let after = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 {}, %{}\n", after, index, width), ir); };
    let target = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds i8, ptr %{}, i64 %{}\n", target, data, after), ir); };
    let tail = temps.next();
    { crate::text::w(format_args!("  %{} = sub i64 %{}, {}\n", tail, len, index), ir); };
    { crate::text::w(format_args!("  call void @llvm.memmove.p0.p0.i64(ptr %{}, ptr %{}, i64 %{}, i1 false)\n", target, source, tail), ir); };
    let hole = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds i8, ptr %{}, i64 {}\n", hole, data, index), ir); };
    let written = temps.next();
    { crate::text::w(format_args!("  %{} = call i64 @busty_utf8_encode(i32 {}, ptr %{})\n", written, code, hole), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", want, len_slot), ir); };
    Ok(())
}

/// `s.truncate(new_len)`: rustc's own body is
///
/// ```text
/// if new_len <= self.len() {
///     assert!(self.is_char_boundary(new_len));
///     self.vec.truncate(new_len);
/// }
/// ```
///
/// so a length past the end is a no-op rather than a panic, and an offset that
/// is not a character boundary ends the process with that assertion's text. The
/// predicate is true at the start and at the end of the text and otherwise on a
/// byte that does not continue a character, which is the test `insert` makes.
fn emit_str_truncate(
    item: &CodegenItem<'_>,
    base: &Place,
    len: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
    place: &str,
) -> Result<(), String> {
    let (_, len_slot, _cap_slot, ptr_slot) = vec_words(item, base, temps, ir)?;
    let (new_len, ty) = value_of(item, len, temps, ir)?;
    if ty != Ty::Int(IntTy::Usize) {
        return Err(format!("a truncate length of `{}`", ty.name()));
    }
    let len = temps.next();
    irwrite::load_ty(ir, &len, "i64", &len_slot);
    let past = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ugt i64 {}, %{}\n", past, new_len, len), ir); };
    let (done, within) = (temps.next(), temps.next());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", past, done, within), ir); };
    { crate::text::w(format_args!("{}:\n", within), ir); };
    let empty = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i64 {}, 0\n", empty, new_len), ir); };
    let whole = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i64 {}, %{}\n", whole, new_len, len), ir); };
    let edge = temps.next();
    { crate::text::w(format_args!("  %{} = or i1 %{}, %{}\n", edge, empty, whole), ir); };
    let (inside, fits) = (temps.next(), temps.next());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", edge, fits, inside), ir); };
    { crate::text::w(format_args!("{}:\n", inside), ir); };
    let data = temps.next();
    irwrite::load_ty(ir, &data, "ptr", &ptr_slot);
    let here = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds i8, ptr %{}, i64 {}\n", here, data, new_len), ir); };
    let byte = temps.next();
    { crate::text::w(format_args!("  %{} = load i8, ptr %{}\n", byte, here), ir); };
    // A continuation byte is `10xxxxxx`; any byte that is not one starts a
    // character, which is what `str::is_char_boundary` asks.
    let top = temps.next();
    { crate::text::w(format_args!("  %{} = and i8 %{}, -64\n", top, byte), ir); };
    let continuation = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i8 %{}, -128\n", continuation, top), ir); };
    let (refuse, checked) = (temps.next(), temps.next());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", continuation, refuse, checked), ir); };
    { crate::text::w(format_args!("{}:\n  call void @busty_panic_truncate(ptr {})\n  unreachable\n", refuse, place), ir); };
    { crate::text::w(format_args!("{}:\n  br label %{}\n", checked, fits), ir); };
    { crate::text::w(format_args!("{}:\n", fits), ir); };
    { crate::text::w(format_args!("  store i64 {}, ptr {}\n", new_len, len_slot), ir); };
    { crate::text::w(format_args!("  br label %{}\n", done), ir); };
    { crate::text::w(format_args!("{}:\n", done), ir); };
    Ok(())
}

/// `s.replace_range(range, t)`: rustc's body takes the range against the length
/// first (`slice::range`, whose message names the end it met and whose order is
/// the shape of the range the source wrote), asserts a character boundary at each
/// end, and then splices the replacement in where the range was. The checks are
/// here in that order, because a program that gets to the wrong one reports a
/// message rustc would not have printed.
fn emit_str_replace_range(
    item: &CodegenItem<'_>,
    base: &Place,
    start: &Operand,
    end: &Operand,
    start_written: bool,
    end_written: bool,
    inclusive: bool,
    value: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
    place: &str,
) -> Result<(), String> {
    let (_, len_slot, cap_slot, ptr_slot) = vec_words(item, base, temps, ir)?;
    let (bytes, bytes_len, ty) = sequence_parts_of_value(item, value, temps, ir)?;
    if !is_text(ty) {
        return Err(format!("replacing a range of a `String` with a `{}`", ty.name()));
    }
    let (start, start_ty) = value_of(item, start, temps, ir)?;
    if start_ty != Ty::Int(IntTy::Usize) {
        return Err(format!("a replace_range start of `{}`", start_ty.name()));
    }
    let (end, end_ty) = value_of(item, end, temps, ir)?;
    if end_ty != Ty::Int(IntTy::Usize) {
        return Err(format!("a replace_range end of `{}`", end_ty.name()));
    }
    // The replacement is copied out before the buffer moves: `s.replace_range(a..b,
    // t)` where `t` points into `s` is a borrow rustc refuses, and this build has no
    // borrow checker, so the copy is what keeps that program's bytes right. A
    // literal cannot point into the buffer and is read where it sits.
    let literal = matches!(value, Operand::Str(_));
    let from = if literal {
        bytes.clone()
    } else {
        let scratch = temps.next();
        { crate::text::w(format_args!("  %{} = call ptr @malloc(i64 noundef {})\n", scratch, bytes_len), ir); };
        checked_allocation(&irwrite::ssa(&scratch), temps, ir);
        { crate::text::w(format_args!("  call void @llvm.memcpy.p0.p0.i64(ptr %{}, ptr {}, i64 {}, i1 false)\n", scratch, bytes, bytes_len), ir); };
        irwrite::ssa(&scratch)
    };
    let len = temps.next();
    irwrite::load_ty(ir, &len, "i64", &len_slot);
    // `slice::range`: `a..b` and `a..=b` ask the order first, then the end; `a..`
    // asks the start; `..b` and `..=b` ask the end alone; `..` asks nothing.
    if start_written && end_written {
        let ordered = temps.next();
        { crate::text::w(format_args!("  %{} = icmp ugt i64 {}, {}\n", ordered, start, end), ir); };
        let (bad, ok) = (temps.next(), temps.next());
        { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", ordered, bad, ok), ir); };
        { crate::text::w(format_args!("{}:\n  call void @busty_panic_slice_order(i64 {}, i64 {}, ptr {})\n  unreachable\n", bad, start, end, place), ir); };
        { crate::text::w(format_args!("{}:\n", ok), ir); };
    }
    if start_written && !end_written {
        let past = temps.next();
        { crate::text::w(format_args!("  %{} = icmp ugt i64 {}, %{}\n", past, start, len), ir); };
        let (bad, ok) = (temps.next(), temps.next());
        { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", past, bad, ok), ir); };
        { crate::text::w(format_args!("{}:\n  call void @busty_panic_slice_start(i64 {}, i64 %{}, ptr {})\n  unreachable\n", bad, start, len, place), ir); };
        { crate::text::w(format_args!("{}:\n", ok), ir); };
    }
    if end_written {
        // `a..=b` is `end >= len` because the hole reaches one past `b`; the
        // exclusive forms ask `end > len`. Both name the `b` the source wrote.
        let over = temps.next();
        let comparison = if inclusive { "uge" } else { "ugt" };
        { crate::text::w(format_args!("  %{} = icmp {} i64 {}, %{}\n", over, comparison, end, len), ir); };
        let (bad, ok) = (temps.next(), temps.next());
        { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", over, bad, ok), ir); };
        { crate::text::w(format_args!("{}:\n  call void @busty_panic_slice_end(i64 {}, i64 %{}, ptr {})\n  unreachable\n", bad, end, len, place), ir); };
        { crate::text::w(format_args!("{}:\n", ok), ir); };
    }
    let end_exclusive = if inclusive {
        let past = temps.next();
        { crate::text::w(format_args!("  %{} = add i64 {}, 1\n", past, end), ir); };
        irwrite::ssa(&past)
    } else {
        end.clone()
    };
    // `assert!(self.is_char_boundary(start))` and the same for the end: the two
    // messages rustc prints differ only in which end they name.
    for (at, refusal) in [(start.clone(), "replace_start"), (end_exclusive.clone(), "replace_end")] {
        let empty = temps.next();
        { crate::text::w(format_args!("  %{} = icmp eq i64 {}, 0\n", empty, at), ir); };
        let whole = temps.next();
        { crate::text::w(format_args!("  %{} = icmp eq i64 {}, %{}\n", whole, at, len), ir); };
        let edge = temps.next();
        { crate::text::w(format_args!("  %{} = or i1 %{}, %{}\n", edge, empty, whole), ir); };
        let (inside, fits) = (temps.next(), temps.next());
        { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", edge, fits, inside), ir); };
        { crate::text::w(format_args!("{}:\n", inside), ir); };
        let data = temps.next();
        irwrite::load_ty(ir, &data, "ptr", &ptr_slot);
        let here = temps.next();
        { crate::text::w(format_args!("  %{} = getelementptr inbounds i8, ptr %{}, i64 {}\n", here, data, at), ir); };
        let byte = temps.next();
        { crate::text::w(format_args!("  %{} = load i8, ptr %{}\n", byte, here), ir); };
        let top = temps.next();
        { crate::text::w(format_args!("  %{} = and i8 %{}, -64\n", top, byte), ir); };
        let continuation = temps.next();
        { crate::text::w(format_args!("  %{} = icmp eq i8 %{}, -128\n", continuation, top), ir); };
        let (refuse, checked) = (temps.next(), temps.next());
        { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", continuation, refuse, checked), ir); };
        { crate::text::w(format_args!("{}:\n  call void @busty_panic_{}(ptr {})\n  unreachable\n", refuse, refusal, place), ir); };
        { crate::text::w(format_args!("{}:\n  br label %{}\n", checked, fits), ir); };
        { crate::text::w(format_args!("{}:\n", fits), ir); };
    }
    // The splice: the bytes after the range move back over it and the
    // replacement's are written where the range was. Both ends are inside the
    // length by now, so neither length is a subtraction below zero.
    let removed = temps.next();
    { crate::text::w(format_args!("  %{} = sub i64 {}, {}\n", removed, end_exclusive, start), ir); };
    let kept = temps.next();
    { crate::text::w(format_args!("  %{} = sub i64 %{}, %{}\n", kept, len, removed), ir); };
    let want = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 %{}, {}\n", want, kept, bytes_len), ir); };
    let cap = temps.next();
    irwrite::load_ty(ir, &cap, "i64", &cap_slot);
    let full = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ugt i64 %{}, %{}\n", full, want, cap), ir); };
    let (grow_bb, room_bb) = (temps.next(), temps.next());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", full, grow_bb, room_bb), ir); };
    { crate::text::w(format_args!("{}:\n", grow_bb), ir); };
    let doubled = temps.next();
    { crate::text::w(format_args!("  %{} = shl i64 %{}, 1\n", doubled, cap), ir); };
    let enough = temps.next();
    { crate::text::w(format_args!("  %{} = icmp uge i64 %{}, %{}\n", enough, doubled, want), ir); };
    let smallest = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i64 %{}, i64 %{}\n", smallest, enough, doubled, want), ir); };
    let floor = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ult i64 %{}, 8\n", floor, smallest), ir); };
    let newcap = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 %{}, i64 8, i64 %{}\n", newcap, floor, smallest), ir); };
    let old = temps.next();
    irwrite::load_ty(ir, &old, "ptr", &ptr_slot);
    let buffer = temps.next();
    { crate::text::w(format_args!("  %{} = call ptr @realloc(ptr noundef %{}, i64 noundef %{})\n", buffer, old, newcap), ir); };
    checked_allocation(&irwrite::ssa(&buffer), temps, ir);
    { crate::text::w(format_args!("  store ptr %{}, ptr {}\n", buffer, ptr_slot), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", newcap, cap_slot), ir); };
    { crate::text::w(format_args!("  br label %{}\n", room_bb), ir); };
    { crate::text::w(format_args!("{}:\n", room_bb), ir); };
    // A string that holds nothing — `String::new()`'s buffer is the null pointer —
    // has no byte to move and no address to move it from, so the two copies are
    // reached only when the result holds something.
    let nothing = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i64 %{}, 0\n", nothing, want), ir); };
    let (moved, kept_len) = (temps.next(), temps.next());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", nothing, kept_len, moved), ir); };
    { crate::text::w(format_args!("{}:\n", moved), ir); };
    let data = temps.next();
    irwrite::load_ty(ir, &data, "ptr", &ptr_slot);
    let tail_at = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds i8, ptr %{}, i64 {}\n", tail_at, data, end_exclusive), ir); };
    let target_at = temps.next();
    { crate::text::w(format_args!("  %{} = add i64 {}, {}\n", target_at, start, bytes_len), ir); };
    let target = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds i8, ptr %{}, i64 %{}\n", target, data, target_at), ir); };
    let tail = temps.next();
    { crate::text::w(format_args!("  %{} = sub i64 %{}, {}\n", tail, len, end_exclusive), ir); };
    { crate::text::w(format_args!("  call void @llvm.memmove.p0.p0.i64(ptr %{}, ptr %{}, i64 %{}, i1 false)\n", target, tail_at, tail), ir); };
    let hole = temps.next();
    { crate::text::w(format_args!("  %{} = getelementptr inbounds i8, ptr %{}, i64 {}\n", hole, data, start), ir); };
    { crate::text::w(format_args!("  call void @llvm.memcpy.p0.p0.i64(ptr %{}, ptr {}, i64 {}, i1 false)\n", hole, from, bytes_len), ir); };
    { crate::text::w(format_args!("  br label %{}\n", kept_len), ir); };
    { crate::text::w(format_args!("{}:\n", kept_len), ir); };
    { crate::text::w(format_args!("  store i64 %{}, ptr {}\n", want, len_slot), ir); };
    if !literal {
        { crate::text::w(format_args!("  call void @free(ptr {})\n", from), ir); };
    }
    Ok(())
}

fn sequence_parts_of_value(
    item: &CodegenItem<'_>,
    operand: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(String, String, Ty), String> {
    match operand {
        Operand::Str(index) => {
            let literal = item.mir.literals.get(*index as usize).ok_or("a string literal with no bytes")?;
            Ok((literal_label(item, *index)?, literal.bytes.len().to_string(), Ty::Str))
        }
        // The words are the place's, and so is the type the caller checks: the
        // element type a slice's parts also report is not what a `&str` is.
        Operand::Copy(local) => {
            let ty = item.mir.locals.get(local.0 as usize).copied().unwrap_or(Ty::Unit);
            let (data, len, _) = sequence_parts(item, &Place { local: *local, projections: Vec::new() }, temps, ir)?;
            Ok((data, len, ty))
        }
        other => {
            let (value, ty) = value_of(item, other, temps, ir)?;
            // A value that is not a place is a pair this instruction already
            // computed: read its two elements out of the SSA value.
            let data = temps.next();
            crate::text::w(format_args!("  %{data} = extractvalue {{ ptr, i64 }} {value}, 0\n"), ir);
            let len = temps.next();
            crate::text::w(format_args!("  %{len} = extractvalue {{ ptr, i64 }} {value}, 1\n"), ir);
            Ok((irwrite::ssa(&data), irwrite::ssa(&len), ty))
        }
    }
}

/// The buffer back to the allocator and the vector's words back to empty. The
/// live elements' glue belongs here, before the free, and there is none to run:
/// no type this compiler accepts has a destructor yet, so the step that will
/// carry `Box`'s glue is this function's first one when it exists.
fn emit_free(
    item: &CodegenItem<'_>,
    base: &Place,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    let (pointer, ty) = place_address(item, base, temps, ir)?;
    if !matches!(ty, Ty::Vec { .. } | Ty::String) {
        return Err(format!("a free of a `{}`, which is not a vector", ty.name()));
    }
    let (_, _, _, ptr_slot) = vec_words(item, base, temps, ir)?;
    let data = temps.next();
    irwrite::load_ty(ir, &data, "ptr", &ptr_slot);
    { crate::text::w(format_args!("  call void @free(ptr noundef %{})\n", data), ir); };
    { crate::text::w(format_args!("  store {} zeroinitializer, ptr {}\n", item.llvm(ty), pointer), ir); };
    Ok(())
}

/// The end of a vector's life, from the release's cursor on. A `String` has no
/// elements and is only a buffer, which the runtime frees.
fn emit_vec_free_from(
    item: &CodegenItem<'_>,
    base: &Place,
    cursor: Option<&str>,
    temps: &mut TempCounter,
    ir: &mut String,
    glues: &mut Glues,
) -> Result<(), String> {
    let (pointer, ty) = place_address(item, base, temps, ir)?;
    match ty {
        Ty::Vec { elem } => emit_vec_release(item, elem, &pointer, cursor, temps, ir, glues),
        Ty::String => emit_free(item, base, temps, ir),
        other => Err(format!("a free of a `{}`, which holds no vector", other.name())),
    }
}

/// The byte count one allocation of `count` elements takes, with the check that it
/// can be represented at all. rustc bounds a vector's capacity by `isize::MAX` bytes
/// and panics `capacity overflow` past it; without the check the multiply wraps and
/// a short allocation is handed a capacity it does not have.
fn allocation_bytes(
    item: &CodegenItem<'_>,
    count: &str,
    elem: ElemTy,
    temps: &mut TempCounter,
    ir: &mut String,
    at: &str,
) -> String {
    let size = elem_bytes(item, elem).max(1);
    let limit = (i64::MAX as u64) / size;
    let over = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ugt i64 {}, {}\n", over, count, limit), ir); };
    let (out, inside) = (temps.next(), temps.next());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", over, out, inside), ir); };
    { crate::text::w(format_args!("{}:\n  call void @busty_panic_capacity(ptr {})\n  unreachable\n", out, at), ir); };
    { crate::text::w(format_args!("{}:\n", inside), ir); };
    let bytes = temps.next();
    { crate::text::w(format_args!("  %{} = mul i64 {}, {}\n", bytes, count, size), ir); };
    irwrite::ssa(&bytes)
}

/// What a refused allocation does: rustc's `handle_alloc_error` aborts, so a
/// null buffer is never read as if it were a vector's.
fn checked_allocation(pointer: &str, temps: &mut TempCounter, ir: &mut String) {
    let null = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq ptr {}, null\n", null, pointer), ir); };
    let (failed, have) = (temps.next(), temps.next());
    { crate::text::w(format_args!("  br i1 %{}, label %{}, label %{}\n", null, failed, have), ir); };
    { crate::text::w(format_args!("{}:\n  call void @abort()\n  unreachable\n", failed), ir); };
    { crate::text::w(format_args!("{}:\n", have), ir); };
}

/// The smallest capacity a vector with this element size is allowed to allocate,
/// verbatim from `std`'s `RawVec`: eight elements of one byte, four of anything up
/// to a kilobyte, and one above that.
fn min_non_zero_cap(elem_bytes: u64) -> u64 {
    match elem_bytes {
        1 => 8,
        size if size <= 1024 => 4,
        _ => 1,
    }
}

/// One element's size in bytes, as this backend lays it out.
fn elem_bytes(item: &CodegenItem<'_>, elem: ElemTy) -> u64 {
    ty_shape(item, elem_ty(item, elem)).0
}

/// The size and alignment of a type as this backend lays it out: the non-packed
/// struct layout LLVM gives every `%adtN` here, since the allocator's byte count is
/// this number and a byte short is a heap overflow.
///
/// The table itself lives in `busty_store`, because `core::mem::size_of` is a
/// program asking the same question and two tables had already drifted apart: this
/// one said an enum's tag was counted once and `size_of` counted it twice, so a
/// program that printed `size_of::<E>()` read a number the backend never used.
fn ty_shape(item: &CodegenItem<'_>, ty: Ty) -> (u64, u64) {
    (busty_store::size_of(ty, item.layouts, item.tuples, item.pointees), busty_store::align_of(ty, item.layouts, item.tuples, item.pointees))
}

/// The address of a place, and the type living there: a local's own address, then
/// a `load ptr` for every `&` walked and a `getelementptr` for every field.
/// The shape a type has for this backend: a sequence an iterator adaptor named
/// (`Ty::ChainSeq`) *is* the vector a chain materialises — the same three words,
/// the same element, the same release — and the checker keeps the name only to
/// tell a collection demand from an adapter one. Every question below is about the
/// value, so it is asked of the vector.
pub(crate) fn shape(ty: Ty) -> Ty {
    match ty {
        Ty::ChainSeq { elem } => Ty::Vec { elem },
        other => other,
    }
}

fn place_address(
    item: &CodegenItem<'_>,
    place: &Place,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(String, Ty), String> {
    let Some(mut ty) = item.mir.locals.get(place.local.0 as usize).copied() else {
        return Err(format!("a place names local {}, which is not declared", place.local.0));
    };
    // A place of a type with no storage — a zero-sized struct, `()` — has no
    // slot to address, and rustc's answer for `&zst` is a dangling pointer at
    // the type's own alignment: nothing can be loaded or stored through it, so
    // no address is ever read. A method call on a unit struct is the shape that
    // needs one (`impl Cites for Marker { fn get(&self) .. }`): the callee's
    // `&self` is this word.
    if irwrite::is_void(item, ty) {
        let align = ty_shape(item, ty).1.max(1);
        let temp = temps.next();
        ir.push_str("  %");
        ir.push_str(&temp);
        ir.push_str(" = inttoptr i64 ");
        irwrite::dec(ir, align);
        ir.push_str(" to ptr\n");
        return Ok((irwrite::ssa(&temp), ty));
    }
    let mut pointer = irwrite::local_name(place.local.0);
    for projection in &place.projections {
        match projection {
            Projection::Deref => {
                // A boxed slice: the pair *is* the pointee — the data word and the
                // length sit where the box sits, exactly as a `&[T]`'s two words sit
                // in a slice — so the deref is a retype and moves no byte. Every
                // reader below reads it as the slice the box owns.
                if let Ty::BoxSlice { elem } = ty {
                    ty = Ty::Slice { elem, mutable: false, raw: false };
                    continue;
                }
                // A boxed string is the same retype over text: its two words are
                // the `str` view's, so the deref moves no byte and every reader
                // below reads the block as the text it owns.
                if ty == Ty::BoxStr {
                    ty = Ty::Str;
                    continue;
                }
                // The star on a text view is the same retype: this build's `&str`
                // is the two words themselves, so the dereference keeps them.
                if ty == Ty::Str {
                    continue;
                }
                // A trait object is that retype too: the object's address and its
                // table sit where the box or the reference sits, so `*boxed` names
                // the object itself and moves no byte. Re-borrowing one
                // (`&mut *boxed`) is the pair copied out, which is what
                // `Rvalue::Borrow` below reads.
                if let Ty::Dyn { def, row, .. } = ty {
                    ty = Ty::DynPointee { def, row };
                    continue;
                }
                // A box of a type with no size is the same retype a boxed slice is:
                // the allocation's address and the pointee's length sit where the
                // box sits, so `*b` names the block and moves no byte.
                if let Ty::BoxUnsized(id) = ty {
                    let Some(pointee) = item.pointees.get(id as usize).copied() else {
                        return Err(format!("a box of pointee {id}, which is not declared"));
                    };
                    ty = pointee;
                    continue;
                }
                // A reference to a value with no size is that pair too: `&CStr` is
                // its data word beside its length, so the star keeps both. Loading
                // the address alone here is exactly how a dereference would hand out
                // a one-word reference — and read the wrong length with it.
                if irwrite::fat_ref(item, ty) {
                    ty = match ty {
                        Ty::Ref { def, .. } => Ty::Adt(def),
                        Ty::RawPtr { elem, .. } => elem_ty(item, elem),
                        other => return Err(format!("a dereference of a `{}`", other.name())),
                    };
                    continue;
                }
                // A box: the local holds the allocation's address, and the value
                // lives there.
                if let Ty::Box(id) = ty {
                    let Some(pointee) = item.pointees.get(id as usize).copied() else {
                        return Err(format!("a box of pointee {id}, which is not declared"));
                    };
                    let temp = temps.next();
                    irwrite::load_ptr(ir, &temp, &pointer);
                    pointer = irwrite::ssa(&temp);
                    ty = pointee;
                    continue;
                }
                // A captured place is reached through an address the type checker
                // interned; a `&T` is reached through its own row.
                if let Ty::Ptr(pointee) | Ty::RefTo { pointee, .. } = ty {
                    let Some(target) = item.pointees.get(pointee as usize).copied() else {
                        return Err(format!("a dereference of pointee {pointee}, which is not declared"));
                    };
                    // A smart pointer whose pointee is an object is the retype the
                    // `Ty::Dyn` arm above is: `Arc<dyn Trait>`'s two words are the
                    // object's address and its table, so `*arc` names the object
                    // itself. Loading one word here reads the table as an address.
                    if matches!(target, Ty::DynPointee { .. } | Ty::StrPointee) {
                        ty = target;
                        continue;
                    }
                    let temp = temps.next();
                    irwrite::load_ptr(ir, &temp, &pointer);
                    pointer = irwrite::ssa(&temp);
                    ty = target;
                    continue;
                }
                let pointee = match ty {
                    Ty::Ref { def, .. } => Ty::Adt(def),
                    Ty::PrimRef { elem, .. } | Ty::RawPtr { elem, .. } => elem_ty(item, elem),
                    // A captured address is the environment's own type.
                    Ty::Ptr(id) => item.pointees.get(id as usize).copied().unwrap_or(Ty::Unit),
                    other => return Err(format!("a dereference of a `{}`", other.name())),
                };
                let temp = temps.next();
                irwrite::load_ptr(ir, &temp, &pointer);
                pointer = irwrite::ssa(&temp);
                ty = pointee;
            }
            Projection::Field(index) => {
                // A field of a tuple reached through one reference: the place
                // walk's `Deref` was the checker's, and this backend's place
                // for `TABLE.get_unchecked(i).0` arrives as a `PrimRef` local
                // with no `Deref` projection — one word to the tuple, walked
                // here exactly as the `Deref` arm walks a `PrimRef`.
                if let Ty::PrimRef { elem, .. } = ty {
                    let temp = temps.next();
                    irwrite::load_ptr(ir, &temp, &pointer);
                    pointer = irwrite::ssa(&temp);
                    ty = elem_ty(item, elem);
                }
                // A tuple's field is its position in the tuple's own LLVM struct.
                if let Ty::Tuple(row) = ty {
                    let elements = item.tuples.get(row as usize).cloned().unwrap_or_default();
                    let temp = temps.next();
                    ir.push_str("  %");
                    ir.push_str(&temp);
                    ir.push_str(" = getelementptr inbounds ");
                    irwrite::ty(ir, item, ty);
                    ir.push_str(", ptr ");
                    ir.push_str(&pointer);
                    ir.push_str(", i32 0, i32 ");
                    irwrite::dec(ir, *index as u64);
                    ir.push('\n');
                    pointer = irwrite::ssa(&temp);
                    ty = elements.get(*index as usize).copied().unwrap_or(Ty::Unit);
                    continue;
                }
                // An `Option` is a tag beside its payload — `{ i1, T }` for a
                // value, `{ i1, ptr }` for a borrowed one — so member one is the
                // payload and member zero the tag. A pattern binding a payload by
                // reference takes this field's address, which is the one place a
                // borrowed option's payload can be borrowed from.
                if let Ty::Option { elem } = ty {
                    // A niche'd option is its payload, so member one is the option's
                    // own address and there is no member zero to address at all.
                    if busty_store::elem_niche(elem, item.layouts).is_some() {
                        ty = match *index {
                            0 => Ty::Bool,
                            _ => elem_ty(item, elem),
                        };
                        continue;
                    }
                    let temp = temps.next();
                    ir.push_str("  %");
                    ir.push_str(&temp);
                    ir.push_str(" = getelementptr inbounds ");
                    irwrite::ty(ir, item, ty);
                    ir.push_str(", ptr ");
                    ir.push_str(&pointer);
                    ir.push_str(", i32 0, i32 ");
                    irwrite::dec(ir, *index as u64);
                    ir.push('\n');
                    pointer = irwrite::ssa(&temp);
                    ty = match *index {
                        0 => Ty::Bool,
                        _ => elem_ty(item, elem),
                    };
                    continue;
                }
                // A borrowed `Option<&T>` is the same tag-beside-payload shape with
                // a reference for a payload. The reference spelling is the null
                // niche, so the option *is* the pointer word and member one is the
                // place's own address; a raw pointer's null is a value, so its tag
                // stays in member zero beside the address.
                if let Ty::OptRef { elem, mutable, raw } = ty {
                    let payload = Ty::optref_payload(elem, mutable, raw);
                    if busty_store::option_niche(ty, item.layouts).is_some() {
                        ty = match *index {
                            0 => Ty::Bool,
                            _ => payload,
                        };
                        continue;
                    }
                    let temp = temps.next();
                    ir.push_str("  %");
                    ir.push_str(&temp);
                    ir.push_str(" = getelementptr inbounds ");
                    irwrite::ty(ir, item, ty);
                    ir.push_str(", ptr ");
                    ir.push_str(&pointer);
                    ir.push_str(", i32 0, i32 ");
                    irwrite::dec(ir, *index as u64);
                    ir.push('\n');
                    pointer = irwrite::ssa(&temp);
                    ty = match *index {
                        0 => Ty::Bool,
                        _ => payload,
                    };
                    continue;
                }
                let Ty::Adt(def) = ty else {
                    return Err(format!("a field of a `{}`", ty.name()));
                };
                let Some(layout) = item.layout(def).cloned() else {
                    return Err(format!("no layout for def {def}"));
                };
                // Every union field starts at offset 0, so the field's address is
                // the aggregate's own: with opaque pointers the type of the load or
                // store through it is all that says which field this is.
                if layout.union {
                    ty = shape(
                        layout
                            .variants
                            .first()
                            .and_then(|variant| variant.fields.get(*index as usize))
                            .copied()
                            .ok_or_else(|| format!("union def {def} has no field {index}"))?,
                    );
                    continue;
                }
                // The place names the field by its **declared** index, which is
                // the order a payload is written in, not the order codegen stores
                // it in: a repr(Rust) struct's members follow rustc's alignment
                // order. An enum's payload keeps its declared position plus the
                // tag, because its members are declaration-ordered here and a
                // projection cannot say which variant it is inside.
                let member = match layout.has_tag {
                    true => *index,
                    false => layout
                        .llvm_index(0, *index, item.layouts, item.tuples, item.pointees)
                        .ok_or_else(|| format!("def {def} has no field {index}"))?,
                };
                let temp = temps.next();
                ir.push_str("  %");
                ir.push_str(&temp);
                ir.push_str(" = getelementptr inbounds ");
                irwrite::ty(ir, item, ty);
                ir.push_str(", ptr ");
                ir.push_str(&pointer);
                ir.push_str(", i32 0, i32 ");
                irwrite::dec(ir, member as u64);
                ir.push('\n');
                pointer = irwrite::ssa(&temp);
                // The tag is an `i32`; every other slot has its payload's type.
                ty = shape(layout.field_ty(member, item.layouts, item.tuples, item.pointees).unwrap_or(Ty::Int(busty_store::IntTy::I32)));
            }
        }
    }
    Ok((pointer, ty))
}

/// One call argument: its type text beside its value, without the `format!`
/// that built the pair.
fn typed_operand(item: &CodegenItem<'_>, ty: Ty, value: &str) -> String {
    let mut out = String::with_capacity(24);
    irwrite::ty(&mut out, item, ty);
    out.push(' ');
    out.push_str(value);
    out
}

/// An operand's type without emitting anything: a local's own type, or the
/// type a constant carries.
pub(crate) fn operand_ty(item: &CodegenItem<'_>, operand: &Operand) -> Option<Ty> {
    match operand {
        Operand::Copy(Local(index)) => item.mir.locals.get(*index as usize).copied(),
        Operand::Int(_, ty) | Operand::Float(_, ty) => Some(*ty),
        Operand::Bool(_) => Some(Ty::Bool),
        Operand::FnAddr(def) => Some(Ty::FnItem(*def)),
        Operand::Str(_) => Some(Ty::Str),
        Operand::Unit => Some(Ty::Unit),
    }
}

/// The label a body's literal `index` is emitted under: `@` and a digest of its
/// bytes, which is what makes two bodies naming the same literal name the same
/// global.
pub(crate) fn literal_label(item: &CodegenItem<'_>, index: u32) -> Result<String, String> {
    let literal = item.mir.literals.get(index as usize).ok_or_else(|| format!("a literal {index}, which is not in the table"))?;
    Ok(format!("@{}", literal.label()))
}

/// The pointer a value behind one or more reference layers points at, the type
/// behind the last of them, and whether any layer was read through at all.
///
/// A pattern's scrutinee may be a reference — `match r { Some(v) => … }` with
/// `r: &Option<T>`, which rustc's default binding mode reads through — and every
/// layer is read: a `&&Option<T>` holds a pointer to a pointer, so the option's
/// tag and payload are where the second one points, one `load` further on. The
/// walk itself is [`busty_store::pattern_layers`], which the checker and MIR ask
/// the same question of; this follows it and pays one load per layer, because a
/// value carried inline (a tuple, a struct) names its own storage while every
/// reference under it holds a pointer to the next.
fn through_references(
    item: &CodegenItem<'_>,
    value: String,
    ty: Ty,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(String, Ty, bool), String> {
    let layers = busty_store::pattern_layers(ty, item.pointees);
    let Some(last) = layers.last() else { return Ok((value, ty, false)) };
    let mut pointer = value;
    for (index, layer) in layers.iter().enumerate() {
        // Another reference layer under this one: the word this pointer holds is
        // the next pointer, so the value behind it is one load further on. A value
        // carried inline points at its own storage, so the layer costs no load.
        if index + 1 < layers.len() && layer.ty.is_reference() {
            let loaded = temps.next();
            { crate::text::w(format_args!("  %{} = load ptr, ptr {}\n", loaded, pointer), ir); };
            pointer = irwrite::ssa(&loaded);
        }
    }
    Ok((pointer, last.ty, true))
}

/// One operand as an SSA value: a constant, or a load of the local it names./// One operand as an SSA value: a constant, or a load of the local it names.
pub(crate) fn value_of(
    item: &CodegenItem<'_>,
    operand: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(String, Ty), String> {
    match operand {
        Operand::Int(value, ty) => Ok((value.to_string(), *ty)),
        Operand::Float(value, ty) => Ok((float_literal(*value, *ty), *ty)),
        Operand::Bool(value) => Ok((format!("{}", u8::from(*value)), Ty::Bool)),
        Operand::Unit => Ok(("0".to_owned(), Ty::Unit)),
        // A string literal is two constants — its bytes and their length — and
        // LLVM takes the pair as an operand as it stands.
        Operand::Str(index) => {
            let text = item.mir.literals.get(*index as usize).ok_or_else(|| format!("a string literal {index}, which is not in the table"))?;
            Ok((format!("{{ ptr {}, i64 {} }}", literal_label(item, *index)?, text.bytes.len()), Ty::Str))
        }
        // A function item is its own address: taking it needs no load and no
        // copy, which is why `let f = helper;` has nothing to move.
        Operand::FnAddr(def) => Ok((format!("@{}", item.symbol_at(*def)), Ty::FnItem(*def))),
        Operand::Copy(Local(index)) => {
            let ty = item.mir.locals.get(*index as usize).copied().unwrap_or(Ty::Unit);
            // `()`, `!` and a zero-sized struct have no LLVM type: a load of one
            // is not an instruction.
            if irwrite::is_void(item, ty) {
                return Ok(("0".to_owned(), Ty::Unit));
            }
            let temp = temps.next();
            ir.push_str("  %");
            ir.push_str(&temp);
            ir.push_str(" = load ");
            irwrite::ty(ir, item, ty);
            ir.push_str(", ptr %l");
            irwrite::dec(ir, *index as u64);
            ir.push('\n');
            Ok((irwrite::ssa(&temp), ty))
        }
    }
}

/// One place as an SSA value: what a reader that took a whole local wants, read
/// out of wherever the place actually lives.
///
/// A whole local is the place with no projections, so the address is the local's
/// own and the load is the one `value_of` made — the same instructions for every
/// consumer that named a local. A place with projections is the difference this
/// exists for: a pattern matches the place its scrutinee names, so the tag of an
/// `Option` inside a field is read at the field, not from a copy of the struct.
fn value_at(
    item: &CodegenItem<'_>,
    place: &Place,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(String, Ty), String> {
    let own = item.mir.locals.get(place.local.0 as usize).copied().unwrap_or(Ty::Unit);
    // `()`, `!` and a zero-sized struct have no LLVM type: there is nothing to
    // read, and a load of one is not an instruction.
    if irwrite::is_void(item, own) {
        return Ok(("0".to_owned(), Ty::Unit));
    }
    let (address, ty) = place_address(item, place, temps, ir)?;
    if irwrite::is_void(item, ty) {
        return Ok(("0".to_owned(), Ty::Unit));
    }
    let temp = temps.next();
    ir.push_str("  %");
    ir.push_str(&temp);
    ir.push_str(" = load ");
    irwrite::ty(ir, item, ty);
    ir.push_str(", ptr ");
    ir.push_str(&address);
    ir.push('\n');
    Ok((irwrite::ssa(&temp), ty))
}

fn cast_value(
    temps: &mut TempCounter,
    ir: &mut String,
    item: &CodegenItem<'_>,
    text: &str,
    from: Ty,
    to: Ty,
) -> Result<String, String> {
    // An inference variable is the fallback the checker's final pass wrote; it
    // never survives to here, and naming its width keeps this total anyway.
    let settle = |ty: Ty| match ty {
        Ty::IntVar(_) => Ty::Int(busty_store::IntTy::I32),
        Ty::FloatVar(_) => Ty::Float(FloatTy::F64),
        other => other,
    };
    let (from, to) = (settle(from), settle(to));
    if from == to {
        return Ok(text.to_owned());
    }
    let from_llvm = item.llvm(from);
    let to_llvm = item.llvm(to);
    let temp = temps.next();
    match (from, to) {
        (Ty::Int(a), Ty::Int(b)) => {
            let op = match a.bits().cmp(&b.bits()) {
                std::cmp::Ordering::Greater => "trunc",
                std::cmp::Ordering::Less if a.signed() => "sext",
                std::cmp::Ordering::Less => "zext",
                std::cmp::Ordering::Equal => return Ok(text.to_owned()),
            };
            irwrite::cast(ir, &temp, op, &from_llvm, text, &to_llvm);
        }
        (Ty::Bool, Ty::Int(_)) => irwrite::cast(ir, &temp, "zext", "i1", text, &to_llvm),
        (Ty::Char, Ty::Int(int)) => {
            // A `char` is a `u32`: truncated into a narrower integer, zero-extended
            // into a wider one, and unchanged at its own width.
            let op = match 32u32.cmp(&int.bits()) {
                std::cmp::Ordering::Greater => "trunc",
                std::cmp::Ordering::Less => "zext",
                std::cmp::Ordering::Equal => return Ok(text.to_owned()),
            };
            irwrite::cast(ir, &temp, op, &from_llvm, text, &to_llvm);
        }
        (Ty::Int(int), Ty::Char) => {
            let op = match int.bits().cmp(&32u32) {
                std::cmp::Ordering::Greater => "trunc",
                std::cmp::Ordering::Less => "zext",
                std::cmp::Ordering::Equal => return Ok(text.to_owned()),
            };
            irwrite::cast(ir, &temp, op, &from_llvm, text, &to_llvm);
        }
        (Ty::Int(int), Ty::Float(_)) => {
            let op = match int.signed() {
                true => "sitofp",
                false => "uitofp",
            };
            irwrite::cast(ir, &temp, op, &from_llvm, text, &to_llvm);
        }
        (Ty::Float(_), Ty::Int(int)) => {
            // rustc's `as` from a float **saturates**: a value past the target's
            // range becomes the target's MAX or MIN and a NaN becomes zero. The
            // machine conversion alone does not — `cvttsd2si` leaves
            // `0x8000000000000000` for every out-of-range value and every NaN, so
            // `1e300 as i64` read `i64::MIN` where rustc answers `i64::MAX`, and
            // `300.9 as u8` read 44 where rustc answers 255. The guards are written
            // here, in the one IR both emitters read, so the two encoders cannot
            // answer differently; the conversion in the middle only ever sees a
            // value in range, where it truncates toward zero as rustc does.
            let bits = int.bits();
            let half = (2f64).powi((bits - 1) as i32);
            let (upper, lower) = match int.signed() {
                true => (half, -half),
                // An unsigned target saturates below at zero, and everything
                // negative — including `-0.5`, whose truncation is zero anyway —
                // takes that path.
                false => (half * 2.0, 0.0),
            };
            let hi = match int.signed() {
                true if bits >= 64 => i64::MAX as i128,
                true => (1i128 << (bits - 1)) - 1,
                false if bits >= 64 => u64::MAX as i128,
                false => (1i128 << bits) - 1,
            };
            let lo = match int.signed() {
                true if bits >= 64 => i64::MIN as i128,
                true => -(1i128 << (bits - 1)),
                false => 0,
            };
            let above = temps.next();
            { crate::text::w(format_args!("  %{} = fcmp oge {} {}, {}\n", above, from_llvm, text, float_literal(upper, from)), ir); };
            let below = temps.next();
            { crate::text::w(format_args!("  %{} = fcmp olt {} {}, {}\n", below, from_llvm, text, float_literal(lower, from)), ir); };
            let nan = temps.next();
            { crate::text::w(format_args!("  %{} = fcmp uno {} {}, {}\n", nan, from_llvm, text, text), ir); };
            let op = match int.signed() {
                true => "fptosi",
                false => "fptoui",
            };
            let raw = temps.next();
            irwrite::cast(ir, &raw, op, &from_llvm, text, &to_llvm);
            let high = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, {} {}, {} %{}\n", high, above, to_llvm, hi, to_llvm, raw), ir); };
            let low = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, {} {}, {} %{}\n", low, below, to_llvm, lo, to_llvm, high), ir); };
            { crate::text::w(format_args!("  %{} = select i1 %{}, {} 0, {} %{}\n", temp, nan, to_llvm, to_llvm, low), ir); };
        }
        (Ty::Float(a), Ty::Float(b)) => {
            let narrow = |ty: FloatTy| match ty {
                FloatTy::F32 => 32u32,
                FloatTy::F64 => 64,
            };
            let op = match narrow(a) > narrow(b) {
                true => "fptrunc",
                false => "fpext",
            };
            irwrite::cast(ir, &temp, op, &from_llvm, text, &to_llvm);
        }
        (Ty::Int(_), Ty::RawPtr { .. }) => {
            irwrite::cast(ir, &temp, "inttoptr", &from_llvm, text, "ptr")
        }
        // A function item's operand is already the address it names (`@symbol`)
        // and a function pointer's value is one, so the cast is the same two
        // instructions a data pointer's is: nothing at all to a raw pointer, and
        // `ptrtoint` to an integer.
        (Ty::FnItem(_) | Ty::FnPtr(_), Ty::RawPtr { .. }) => return Ok(text.to_owned()),
        // A function item cast to a function pointer of its own shape is the
        // address it already is — the operand is `@symbol`, a pointer's value is one
        // opaque word, and the checker compared the two signatures before admitting
        // it — so the cast moves nothing.
        (Ty::FnItem(_), Ty::FnPtr(_)) => return Ok(text.to_owned()),
        (Ty::FnItem(_) | Ty::FnPtr(_), Ty::Int(_)) => {
            irwrite::cast(ir, &temp, "ptrtoint", "ptr", text, &to_llvm)
        }
        (Ty::RawPtr { .. } | Ty::PrimRef { .. }, Ty::Int(_)) => {
            irwrite::cast(ir, &temp, "ptrtoint", "ptr", text, &to_llvm)
        }
        (Ty::RawPtr { .. } | Ty::PrimRef { .. }, Ty::Bool) => {
            ir.push_str("  %");
            ir.push_str(&temp);
            ir.push_str(" = icmp ne ptr ");
            ir.push_str(text);
            ir.push_str(", null\n");
        }
        // A trait object's pair renamed: `&dyn T` and `*const dyn T` are the same
        // two words — the value's address beside its table — so the cast moves
        // nothing, and a cast that *did* move something would be one of the two
        // words read as the other.
        (Ty::Dyn { row: left, .. }, Ty::Dyn { row: right, .. }) if !left.owned() && !right.owned() => {
            return Ok(text.to_owned())
        }
        (
            Ty::Dyn { row: left, .. },
            Ty::RawPtr { elem: busty_store::ElemTy::Dyn { owned: false, .. }, .. },
        ) if !left.owned() => return Ok(text.to_owned()),
        (
            Ty::RawPtr { elem: busty_store::ElemTy::Dyn { owned: false, .. }, .. },
            Ty::Dyn { row: right, .. },
        ) if !right.owned() => return Ok(text.to_owned()),
        (
            Ty::RawPtr { elem: busty_store::ElemTy::Dyn { owned: false, .. }, .. },
            Ty::RawPtr { elem: busty_store::ElemTy::Dyn { owned: false, .. }, .. },
        ) => return Ok(text.to_owned()),
        // A raw pointer to an object cast to an integer is rustc's E0606, and the
        // checker refuses it; what is left here is the fat pointer's *data* word,
        // which is what `p as *const u8` is and what `is_null` asks about.
        (Ty::RawPtr { elem: busty_store::ElemTy::Dyn { owned: false, .. }, .. }, Ty::RawPtr { .. } | Ty::PrimRef { .. }) => {
            let data = temps.next();
            crate::text::w(format_args!("  %{data} = extractvalue {{ ptr, ptr }} {text}, 0\n"), ir);
            return Ok(irwrite::ssa(&data));
        }
        (Ty::RawPtr { elem: busty_store::ElemTy::Dyn { owned: false, .. }, .. }, Ty::Bool) => {
            let data = temps.next();
            crate::text::w(format_args!("  %{data} = extractvalue {{ ptr, ptr }} {text}, 0\n"), ir);
            let temp = temps.next();
            { crate::text::w(format_args!("  %{} = icmp ne ptr %{}, null\n", temp, data), ir); };
            return Ok(irwrite::ssa(&temp));
        }
        // Every pointer is one opaque word here, so these casts move nothing.
        (Ty::RawPtr { .. } | Ty::PrimRef { .. }, Ty::RawPtr { .. } | Ty::PrimRef { .. }) => {
            return Ok(text.to_owned())
        }
        // A reference to a struct and a raw pointer to it are the same word:
        // `bytes.as_mut_ptr()` borrows the place and renames the reference.
        (
            Ty::Ref { .. } | Ty::AppRef { .. } | Ty::RefTo { .. } | Ty::Ptr(_) | Ty::RawPtr { .. },
            Ty::Ref { .. } | Ty::AppRef { .. } | Ty::RefTo { .. } | Ty::Ptr(_) | Ty::RawPtr { .. } | Ty::PrimRef { .. },
        ) => return Ok(text.to_owned()),
        // A fat pointer cast to a fat pointer (`&[MaybeUninit<u8>] as *const
        // [u8]`): the same `{ptr, i64}` pair either way, so nothing moves.
        (Ty::Slice { .. }, Ty::Slice { .. }) | (Ty::Str, Ty::Str) => return Ok(text.to_owned()),
        (from, to) => {
            return Err(format!(
                "the cast `{}` as `{}`, which the checker admits and this backend has no lowering for",
                from.name(),
                to.name()
            ))
        }
    }
    Ok(irwrite::ssa(&temp))
}

/// One two-operand instruction of the integer-method lowering, as its SSA name.
fn ir_bin(ir: &mut String, temps: &mut TempCounter, inst: &str, ty: &str, left: &str, right: &str) -> String {
    let name = temps.next();
    { crate::text::w(format_args!("  %{} = {} {} {}, {}\n", name, inst, ty, left, right), ir); };
    irwrite::ssa(&name)
}

/// rustc's `<`/`>` over a receiver: `slt`/`sgt` when it is signed, `ult`/`ugt`
/// when it is not.
fn ir_test(ir: &mut String, temps: &mut TempCounter, signed: bool, rel: &str, ty: &str, left: &str, right: &str) -> String {
    // `eq`/`ne` are the same predicate on a signed and an unsigned value; only
    // the ordered four take the `s`/`u` prefix.
    let pred = match rel {
        "eq" | "ne" => rel.to_owned(),
        _ => format!("{}{rel}", if signed { "s" } else { "u" }),
    };
    let name = temps.next();
    { crate::text::w(format_args!("  %{} = icmp {} {} {}, {}\n", name, pred, ty, left, right), ir); };
    irwrite::ssa(&name)
}

/// `cond ? on_true : on_false` at the receiver's own width.
fn ir_pick(ir: &mut String, temps: &mut TempCounter, ty: &str, cond: &str, on_true: &str, on_false: &str) -> String {
    let name = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 {}, {} {}, {} {}\n", name, cond, ty, on_true, ty, on_false), ir); };
    irwrite::ssa(&name)
}

/// The value with its bytes reversed, as `from_be_bytes(to_le_bytes())` without
/// the array: the backend has no `bswap`, and this is a shift and a mask a byte.
fn swap_bytes_of(llvm_ty: &str, bits: u32, value: &str, temps: &mut TempCounter, ir: &mut String) -> String {
    let count = bits / 8;
    if count <= 1 {
        return value.to_owned();
    }
    let mut bytes: Vec<String> = Vec::with_capacity(count as usize);
    for index in 0..count {
        let shifted = match index {
            0 => value.to_owned(),
            _ => ir_bin(ir, temps, "lshr", llvm_ty, value, &(index * 8).to_string()),
        };
        bytes.push(ir_bin(ir, temps, "and", llvm_ty, &shifted, "255"));
    }
    let mut swapped: Option<String> = None;
    for (index, byte) in bytes.iter().enumerate() {
        let place = (count - 1 - index as u32) * 8;
        let placed = match place {
            0 => byte.clone(),
            _ => ir_bin(ir, temps, "shl", llvm_ty, byte, &place.to_string()),
        };
        swapped = Some(match swapped {
            None => placed,
            Some(previous) => ir_bin(ir, temps, "or", llvm_ty, &previous, &placed),
        });
    }
    swapped.expect("a byte swizzle of at least one byte")
}

/// Whether the value is the smallest of its width, as a register test: the only
/// negative `v` whose own negation it is. Equality against the negative immediate
/// would compare a sign-extended constant with a masked register, which is not the
/// same question at the narrower widths.
fn ir_is_minimum(ir: &mut String, temps: &mut TempCounter, llvm_ty: &str, value: &str) -> String {
    // The smallest value is the one negation leaves where it was and does not
    // start from zero: both tests are of computed values against a zero constant,
    // because a sign-extended register and a masked one do not compare equal at the
    // narrower widths.
    let negated = ir_bin(ir, temps, "sub", llvm_ty, "0", value);
    let drift = ir_bin(ir, temps, "sub", llvm_ty, &negated, value);
    let unchanged = ir_test(ir, temps, false, "eq", llvm_ty, &drift, "0");
    let nonzero = ir_test(ir, temps, false, "ne", llvm_ty, &negated, "0");
    let name = temps.next();
    { crate::text::w(format_args!("  %{} = and i1 {}, {}\n", name, unchanged, nonzero), ir); };
    irwrite::ssa(&name)
}

/// The `false` an unsigned division's overflow flag always is, as an SSA name.
fn ir_false(ir: &mut String, temps: &mut TempCounter) -> String {
    let name = temps.next();
    { crate::text::w(format_args!("  %{} = icmp eq i1 false, true\n", name), ir); };
    irwrite::ssa(&name)
}

/// The `{ T, i1 }` an `overflowing_*` method answers: the value and the flag it
/// overflowed by, laid out as rustc's `(T, bool)`.
fn pair_of(temps: &mut TempCounter, ir: &mut String, ty: &str, value: &str, flag: &str) -> String {
    let undef = temps.next();
    { crate::text::w(format_args!("  %{} = insertvalue {{ {}, i1 }} undef, {} {}, 0\n", undef, ty, ty, value), ir); };
    let full = temps.next();
    { crate::text::w(format_args!("  %{} = insertvalue {{ {}, i1 }} %{}, i1 {}, 1\n", full, ty, undef, flag), ir); };
    irwrite::ssa(&full)
}

/// Whether the method divides — `Some(true)` for a remainder — so a zero divisor
/// is a panic the module has to carry.
fn divides(op: IntMethod) -> Option<bool> {
    match op {
        IntMethod::WrappingDiv
        | IntMethod::DivEuclid
        | IntMethod::WrappingDivEuclid
        | IntMethod::CheckedDivEuclid
        | IntMethod::OverflowingDiv
        | IntMethod::SaturatingDiv => Some(false),
        IntMethod::WrappingRem
        | IntMethod::WrappingRemEuclid
        | IntMethod::RemEuclid
        | IntMethod::CheckedRem
        | IntMethod::CheckedRemEuclid
        | IntMethod::OverflowingRem => Some(true),
        _ => None,
    }
}

/// Whether the method panics on `MIN / -1`, which is the mode-independent
/// overflow rustc checks whatever the build asks for.
fn division_panics(op: IntMethod) -> bool {
    matches!(op, IntMethod::DivEuclid | IntMethod::RemEuclid)
}

/// Which run-time checks one integer method can reach, added to `panics` so the
/// module defines exactly the helpers its bodies call.
fn int_method_panics(panics: &mut Vec<&'static str>, item: &CodegenItem<'_>, op: IntMethod, value: &Operand) {
    let signed = matches!(operand_ty(item, value), Some(Ty::Int(int)) if int.signed());
    if matches!(op, IntMethod::Clamp) {
        let wide = matches!(operand_ty(item, value), Some(Ty::Int(int)) if int.bits() > 64);
        panics.push(match (signed, wide) {
            (true, false) => "clamp",
            (false, false) => "clamp_unsigned",
            _ => "clamp_wide",
        });
    }
    let Some(remainder) = divides(op) else { return };
    panics.push(if remainder { "rem" } else { "div" });
    // A euclidean quotient reads the remainder too, so its module carries both
    // panics; a euclidean remainder is the truncating remainder alone.
    if !remainder && reads_remainder(op) {
        panics.push("rem");
    }
    if signed && division_panics(op) {
        panics.push(if remainder { "rem_overflow" } else { "div_overflow" });
        if !remainder && reads_remainder(op) {
            panics.push("rem_overflow");
        }
    }
}

/// Whether the method reads both halves of a truncating division — the euclidean
/// quotient and the remainder whose sign decides whether it moves — so the module
/// carries both panics even where the method itself asks for one.
fn reads_remainder(op: IntMethod) -> bool {
    matches!(
        op,
        IntMethod::DivEuclid
            | IntMethod::RemEuclid
            | IntMethod::WrappingDivEuclid
            | IntMethod::WrappingRemEuclid
            | IntMethod::CheckedDivEuclid
            | IntMethod::CheckedRemEuclid
    )
}

/// A run-time check that ends the process when it fails: a branch to a block that
/// reports `kind` — one of the messages `panic_helper` defines — and `unreachable`.
/// The continuation is the block after it, so the instructions that follow run on
/// the path the check allowed.
fn ir_guard(ir: &mut String, temps: &mut TempCounter, cond: &str, kind: &str, args: &str, at: &str) {
    let id = temps.next();
    let args = match args.is_empty() {
        true => format!("ptr {at}"),
        false => format!("{args}, ptr {at}"),
    };
    { crate::text::w(format_args!("  br i1 {}, label %{}.bad, label %{}.ok\n", cond, id, id), ir); };
    { crate::text::w(format_args!("{}.bad:\n  call void @busty_panic_{}({})\n  unreachable\n", id, kind, args), ir); };
    { crate::text::w(format_args!("{}.ok:\n", id), ir); };
}

/// One integer at the width a panic message prints it in, which is `i64`: a value
/// narrower than that is extended by its own signedness, and a wider one is cut
/// down to it.
fn as_i64(ir: &mut String, temps: &mut TempCounter, bits: u32, signed: bool, value: &str) -> String {
    let name = temps.next();
    match bits.cmp(&64) {
        std::cmp::Ordering::Equal => value.to_owned(),
        std::cmp::Ordering::Less => {
            { crate::text::w(format_args!("  %{} = {} i{} {} to i64\n", name, if signed { "sext" } else { "zext" }, bits, value), ir); };
            irwrite::ssa(&name)
        }
        std::cmp::Ordering::Greater => {
            { crate::text::w(format_args!("  %{} = trunc i{} {} to i64\n", name, bits, value), ir); };
            irwrite::ssa(&name)
        }
    }
}

/// `self.pow(exp)` by repeated squaring, as a loop of blocks: the accumulator, the
/// squared base and the remaining exponent are the loop's phis. With `flag` the
/// accumulator's multiply is the checked intrinsic and its overflow is ORed into a
/// fourth phi; the base's own squaring can overflow without the result doing so
/// (`2u8.pow(6)` squares 2 to 4, 16 and then 256), which is why only the
/// accumulator's step counts.
fn emit_pow(
    temps: &mut TempCounter,
    ir: &mut String,
    llvm_ty: &str,
    bits: u32,
    signed: bool,
    value: &str,
    exp: &str,
    flag: bool,
) -> (String, Option<String>) {
    // rustc's own shape: `while exp > 1 { if exp & 1 { acc *= base } exp >>= 1;
    // base *= base }` and then one last `acc *= base` when the exponent ended at
    // one. Every one of those multiplies is the checked intrinsic when the flag is
    // asked for, the base's own squaring included — `127i8.saturating_pow(2)`
    // overflows there even though the answer it saturates to is the base.
    let id = temps.next();
    let (enter, head, latch, tail) = (
        format!("p{id}enter"),
        format!("p{id}head"),
        format!("p{id}latch"),
        format!("p{id}tail"),
    );
    let count = widen_count(temps, ir, llvm_ty, bits, exp);
    let one = temps.next();
    { crate::text::w(format_args!("  %{} = add {} 0, 1\n", one, llvm_ty), ir); };
    { crate::text::w(format_args!("  br label %{}\n{}:\n  br label %{}\n{}:\n", enter, enter, head, head), ir); };
    let (acc, base, e, overflow) = (temps.next(), temps.next(), temps.next(), temps.next());
    let (acc_next, base_next, e_next, overflow_next) = (temps.next(), temps.next(), temps.next(), temps.next());
    { crate::text::w(format_args!("  %{} = phi {} [ %{}, %{} ], [ %{}, %{} ]\n", acc, llvm_ty, one, enter, acc_next, latch), ir); };
    { crate::text::w(format_args!("  %{} = phi {} [ {}, %{} ], [ %{}, %{} ]\n", base, llvm_ty, value, enter, base_next, latch), ir); };
    { crate::text::w(format_args!("  %{} = phi {} [ {}, %{} ], [ %{}, %{} ]\n", e, llvm_ty, count, enter, e_next, latch), ir); };
    if flag {
        { crate::text::w(format_args!("  %{} = phi i1 [ false, %{} ], [ %{}, %{} ]\n", overflow, enter, overflow_next, latch), ir); };
    }
    let more = ir_test(ir, temps, false, "gt", llvm_ty, &irwrite::ssa(&e), "1");
    { crate::text::w(format_args!("  br i1 {}, label %{}, label %{}\n{}:\n", more, latch, tail, latch), ir); };
    let odd = temps.next();
    { crate::text::w(format_args!("  %{} = and {} %{}, 1\n", odd, llvm_ty, e), ir); };
    let bit = temps.next();
    { crate::text::w(format_args!("  %{} = icmp ne {} %{}, 0\n", bit, llvm_ty, odd), ir); };
    let (acc_prod, acc_over) = emit_pow_mul(temps, ir, llvm_ty, bits, signed, &irwrite::ssa(&acc), &irwrite::ssa(&base), flag);
    { crate::text::w(format_args!("  %{} = select i1 %{}, {} {}, {} %{}\n", acc_next, bit, llvm_ty, acc_prod, llvm_ty, acc), ir); };
    let (base_prod, base_over) = emit_pow_mul(temps, ir, llvm_ty, bits, signed, &irwrite::ssa(&base), &irwrite::ssa(&base), flag);
    { crate::text::w(format_args!("  %{} = add {} {}, 0\n", base_next, llvm_ty, base_prod), ir); };
    { crate::text::w(format_args!("  %{} = lshr {} %{}, 1\n", e_next, llvm_ty, e), ir); };
    if let (Some(acc_over), Some(base_over)) = (&acc_over, &base_over) {
        let counted = temps.next();
        { crate::text::w(format_args!("  %{} = select i1 %{}, i1 {}, i1 false\n", counted, bit, acc_over), ir); };
        let both = temps.next();
        { crate::text::w(format_args!("  %{} = or i1 {}, %{}\n", both, base_over, counted), ir); };
        { crate::text::w(format_args!("  %{} = or i1 %{}, %{}\n", overflow_next, overflow, both), ir); };
    }
    { crate::text::w(format_args!("  br label %{}\n{}:\n", head, tail), ir); };
    // The last multiply, which rustc runs when the exponent has come down to one.
    let last = ir_test(ir, temps, false, "eq", llvm_ty, &irwrite::ssa(&e), "1");
    let (final_prod, final_over) = emit_pow_mul(temps, ir, llvm_ty, bits, signed, &irwrite::ssa(&acc), &irwrite::ssa(&base), flag);
    let result = temps.next();
    { crate::text::w(format_args!("  %{} = select i1 {}, {} {}, {} %{}\n", result, last, llvm_ty, final_prod, llvm_ty, acc), ir); };
    let overflow = match (&final_over, flag) {
        (Some(final_over), true) => {
            let counted = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 {}, i1 {}, i1 false\n", counted, last, final_over), ir); };
            let both = temps.next();
            { crate::text::w(format_args!("  %{} = or i1 %{}, %{}\n", both, overflow, counted), ir); };
            Some(irwrite::ssa(&both))
        }
        _ => None,
    };
    (irwrite::ssa(&result), overflow)
}

/// One multiply of `emit_pow`'s loop: the checked intrinsic when the caller wants
/// the overflow flag, a plain `mul` otherwise.
fn emit_pow_mul(
    temps: &mut TempCounter,
    ir: &mut String,
    llvm_ty: &str,
    bits: u32,
    signed: bool,
    left: &str,
    right: &str,
    flag: bool,
) -> (String, Option<String>) {
    if !flag {
        return (ir_bin(ir, temps, "mul", llvm_ty, left, right), None);
    }
    let step = if signed { "smul" } else { "umul" };
    let pair = temps.next();
    { crate::text::w(format_args!("  %{} = call {{ {}, i1 }} @llvm.{}.with.overflow.i{}({} {}, {} {})\n", pair, llvm_ty, step, bits, llvm_ty, left, llvm_ty, right), ir); };
    let product = temps.next();
    { crate::text::w(format_args!("  %{} = extractvalue {{ {}, i1 }} %{}, 0\n", product, llvm_ty, pair), ir); };
    let over = temps.next();
    { crate::text::w(format_args!("  %{} = extractvalue {{ {}, i1 }} %{}, 1\n", over, llvm_ty, pair), ir); };
    (irwrite::ssa(&product), Some(irwrite::ssa(&over)))
}

/// One division or remainder with the two checks rustc makes before it: a zero
/// divisor always panics, and `MIN / -1` — which no machine can compute — panics
/// or wraps to `MIN`/`0` as the mode asks. The wrapped divisor is replaced by 1 so
/// nothing here can fault, and the answer is picked afterwards.
fn emit_div(
    temps: &mut TempCounter,
    ir: &mut String,
    llvm_ty: &str,
    int: busty_store::IntTy,
    value: &str,
    divisor: &str,
    remainder: bool,
    panic_overflow: bool,
    panic_zero: bool,
    at: &str,
) -> (String, String) {
    let signed = int.signed();
    let zero = ir_test(ir, temps, false, "eq", llvm_ty, divisor, "0");
    if panic_zero {
        ir_guard(ir, temps, &zero, if remainder { "rem" } else { "div" }, "i64 0, i64 0", at);
    }
    let over = match signed {
        true => {
            // `divisor + 1 == 0` is the register form of `divisor == -1`: an
            // immediate -1 sign-extends where the divisor was masked to its width.
            let plus_one = ir_bin(ir, temps, "add", llvm_ty, divisor, "1");
            let neg_one = ir_test(ir, temps, false, "eq", llvm_ty, &plus_one, "0");
            let lowest = ir_is_minimum(ir, temps, llvm_ty, value);
            let both = temps.next();
            { crate::text::w(format_args!("  %{} = and i1 {}, {}\n", both, neg_one, lowest), ir); };
            Some(irwrite::ssa(&both))
        }
        false => None,
    };
    // The divisor is replaced by 1 wherever the true one cannot be asked of the
    // machine — a zero, or `MIN / -1`, which traps — and the answer is picked
    // afterwards.
    let mut safe = divisor.to_owned();
    if let Some(over) = &over {
        if panic_overflow {
            ir_guard(ir, temps, over, if remainder { "rem_overflow" } else { "div_overflow" }, "i64 0, i64 0", at);
        } else {
            safe = ir_pick(ir, temps, llvm_ty, over, "1", &safe);
        }
    }
    if !panic_zero {
        safe = ir_pick(ir, temps, llvm_ty, &zero, "1", &safe);
    }
    let step = match (remainder, signed) {
        (false, true) => "sdiv",
        (false, false) => "udiv",
        (true, true) => "srem",
        (true, false) => "urem",
    };
    let result = ir_bin(ir, temps, step, llvm_ty, value, &safe);
    let mut wrapped = result;
    if let Some(over) = &over {
        if !panic_overflow {
            let extreme = if remainder { "0".to_owned() } else { int.min().to_string() };
            wrapped = ir_pick(ir, temps, llvm_ty, over, &extreme, &wrapped);
        }
    }
    if !panic_zero {
        wrapped = ir_pick(ir, temps, llvm_ty, &zero, "0", &wrapped);
    }
    // The flag `checked_*` and `overflowing_*` report: the trap this build would
    // not take, plus the zero divisor `checked_*` answers as an empty option.
    let flag = match (&over, panic_zero) {
        (Some(over), true) => over.clone(),
        (Some(over), false) => {
            let name = temps.next();
            { crate::text::w(format_args!("  %{} = or i1 {}, {}\n", name, zero, over), ir); };
            irwrite::ssa(&name)
        }
        (None, false) => zero,
        (None, true) => ir_false(ir, temps),
    };
    (wrapped, flag)
}

/// `self.div_euclid(rhs)`/`rem_euclid`: the truncating answer, moved one step
/// toward negative infinity when the remainder came out negative. `q` is the
/// quotient and `r` the remainder the mode already settled, so a wrapping or a
/// checked quotient adjusts the same way the panicking one does.
fn euclid_adjust(
    temps: &mut TempCounter,
    ir: &mut String,
    llvm_ty: &str,
    signed: bool,
    divisor: &str,
    quotient: Option<&str>,
    remainder: &str,
) -> String {
    if !signed {
        return match quotient {
            Some(q) => q.to_owned(),
            None => remainder.to_owned(),
        };
    }
    let negative = ir_test(ir, temps, true, "lt", llvm_ty, remainder, "0");
    let positive_divisor = ir_test(ir, temps, true, "gt", llvm_ty, divisor, "0");
    match quotient {
        // The quotient steps down by one for a positive divisor and up by one for
        // a negative one, which is `q + 1` or `q - 1`.
        Some(q) => {
            let less = ir_bin(ir, temps, "sub", llvm_ty, q, "1");
            let more = ir_bin(ir, temps, "add", llvm_ty, q, "1");
            let step = ir_pick(ir, temps, llvm_ty, &positive_divisor, &less, &more);
            ir_pick(ir, temps, llvm_ty, &negative, &step, q)
        }
        // The remainder moves by the divisor's own sign: `r - rhs` under a negative
        // divisor, `r + rhs` under a positive one.
        None => {
            let less = ir_bin(ir, temps, "sub", llvm_ty, remainder, divisor);
            let more = ir_bin(ir, temps, "add", llvm_ty, remainder, divisor);
            let step = ir_pick(ir, temps, llvm_ty, &positive_divisor, &more, &less);
            ir_pick(ir, temps, llvm_ty, &negative, &step, remainder)
        }
    }
}

/// One integer method. `wrapping_*` is the arithmetic at the type's own width —
/// the width is the definition, so no `nsw`/`nuw` is set — `checked_*` reports
/// the overflow LLVM's own intrinsics see, and the zero counts are `cttz`/`ctlz`.
/// A shift or rotation count is a `u32` in the source and has to be the receiver's
/// own width in LLVM, which wants both sides of a shift at one width.
fn widen_count(temps: &mut TempCounter, ir: &mut String, llvm_ty: &str, bits: u32, arg: &str) -> String {
    match bits.cmp(&32) {
        std::cmp::Ordering::Equal => arg.to_owned(),
        std::cmp::Ordering::Less => {
            let narrowed = temps.next();
            { crate::text::w(format_args!("  %{} = trunc i32 {} to {}\n", narrowed, arg, llvm_ty), ir); };
            irwrite::ssa(&narrowed)
        }
        std::cmp::Ordering::Greater => {
            let widened = temps.next();
            { crate::text::w(format_args!("  %{} = zext i32 {} to {}\n", widened, arg, llvm_ty), ir); };
            irwrite::ssa(&widened)
        }
    }
}

fn int_method(
    item: &CodegenItem<'_>,
    temps: &mut TempCounter,
    ir: &mut String,
    op: IntMethod,
    value: &str,
    ty: Ty,
    dest: Ty,
    arg: Option<&Operand>,
    arg2: Option<&Operand>,
    at: &str,
) -> Result<String, String> {
    // The receiver names the width, except for the byte-order conversions spelled
    // as associated functions (`u32::from_le_bytes`), where the answer's own type
    // is the only place the width appears.
    let int = match ty {
        Ty::Int(int) => int,
        _ => match dest {
            Ty::Int(int) => int,
            other => return Err(format!("an integer method on `{}`", other.name())),
        },
    };
    // Every instruction here is at the answer's own width: for the byte-order
    // conversions spelled as associated functions the receiver is the byte array,
    // and naming that array's type would store the answer at the wrong width.
    let llvm_ty = item.llvm(Ty::Int(int));
    let bits = int.bits();
    let typed_arg = match arg {
        Some(arg) => Some(value_of(item, arg, temps, ir)?.0),
        None => None,
    };
    let typed_arg2 = match arg2 {
        Some(arg) => Some(value_of(item, arg, temps, ir)?.0),
        None => None,
    };
    let temp = temps.next();
    match op {
        IntMethod::WrappingAdd | IntMethod::WrappingSub | IntMethod::WrappingMul => {
            let step = match op {
                IntMethod::WrappingAdd => "add",
                IntMethod::WrappingSub => "sub",
                _ => "mul",
            };
            let arg = typed_arg.ok_or_else(|| "a binary integer method with no argument".to_owned())?;
            { crate::text::w(format_args!("  %{} = {} {} {}, {}\n", temp, step, llvm_ty, value, arg), ir); };
            Ok(irwrite::ssa(&temp))
        }
        IntMethod::WrappingShl | IntMethod::WrappingShr => {
            let arg = typed_arg.ok_or_else(|| "a shift with no count".to_owned())?;
            // rustc defines a wrapping shift as one by the count masked to the
            // type's width, which is also what keeps LLVM out of its own
            // undefined behaviour for a count at or above the width.
            let count = widen_count(temps, ir, &llvm_ty, bits, &arg);
            let masked = temps.next();
            { crate::text::w(format_args!("  %{} = and {} {}, {}\n", masked, llvm_ty, count, bits - 1), ir); };
            let step = match (op, int.signed()) {
                (IntMethod::WrappingShl, _) => "shl",
                (_, true) => "ashr",
                (_, false) => "lshr",
            };
            { crate::text::w(format_args!("  %{} = {} {} {}, %{}\n", temp, step, llvm_ty, value, masked), ir); };
            Ok(irwrite::ssa(&temp))
        }
        IntMethod::CheckedShl | IntMethod::CheckedShr | IntMethod::OverflowingShl | IntMethod::OverflowingShr => {
            let arg = typed_arg.ok_or_else(|| "a shift with no count".to_owned())?;
            // rustc's checked and overflowing shifts report a count at or beyond
            // the width, and the value they produce is the one that count wraps
            // to — the same mask the wrapping shift uses.
            let count = widen_count(temps, ir, &llvm_ty, bits, &arg);
            let overflow = temps.next();
            { crate::text::w(format_args!("  %{} = icmp uge {} {}, {}\n", overflow, llvm_ty, count, bits), ir); };
            let masked = temps.next();
            { crate::text::w(format_args!("  %{} = and {} {}, {}\n", masked, llvm_ty, count, bits - 1), ir); };
            let step = match (op, int.signed()) {
                (IntMethod::CheckedShl, _) | (IntMethod::OverflowingShl, _) => "shl",
                (_, true) => "ashr",
                (_, false) => "lshr",
            };
            let shifted = temps.next();
            { crate::text::w(format_args!("  %{} = {} {} {}, %{}\n", shifted, step, llvm_ty, value, masked), ir); };
            match op {
                IntMethod::CheckedShl | IntMethod::CheckedShr => {
                    let ok = temps.next();
                    { crate::text::w(format_args!("  %{} = xor i1 %{}, true\n", ok, overflow), ir); };
                    wrap_option(temps, ir, &llvm_ty, &ok, &shifted)
                }
                _ => Ok(pair_of(temps, ir, &llvm_ty, &irwrite::ssa(&shifted), &irwrite::ssa(&overflow))),
            }
        }
        IntMethod::RotateLeft | IntMethod::RotateRight => {
            let arg = typed_arg.ok_or_else(|| "a rotation with no count".to_owned())?;
            let count = widen_count(temps, ir, &llvm_ty, bits, &arg);
            // rustc masks a rotation's count to the width, and a rotation by zero
            // must be the value rather than a shift by the whole width, which LLVM
            // makes undefined. Masking the complement as well gives both: with
            // `n = 0` the second shift is by `bits & (bits - 1)` = 0, so the two
            // halves are the value twice.
            let left = temps.next();
            let right = temps.next();
            let masked = temps.next();
            let complement = temps.next();
            let wrapped = temps.next();
            { crate::text::w(format_args!("  %{} = and {} {}, {}\n", masked, llvm_ty, count, bits - 1), ir); };
            { crate::text::w(format_args!("  %{} = sub {} {}, %{}\n", complement, llvm_ty, bits, masked), ir); };
            { crate::text::w(format_args!("  %{} = and {} %{}, {}\n", wrapped, llvm_ty, complement, bits - 1), ir); };
            let (out_count, in_count) = match op {
                IntMethod::RotateLeft => (irwrite::ssa(&masked), irwrite::ssa(&wrapped)),
                _ => (irwrite::ssa(&wrapped), irwrite::ssa(&masked)),
            };
            { crate::text::w(format_args!("  %{} = shl {} {}, {}\n", left, llvm_ty, value, out_count), ir); };
            { crate::text::w(format_args!("  %{} = lshr {} {}, {}\n", right, llvm_ty, value, in_count), ir); };
            { crate::text::w(format_args!("  %{} = or {} %{}, %{}\n", temp, llvm_ty, left, right), ir); };
            Ok(irwrite::ssa(&temp))
        }
        IntMethod::Abs | IntMethod::UnsignedAbs => {
            // `x < 0 ? -x : x` at the receiver's own width. For `unsigned_abs`
            // the result bits are the unsigned counterpart's — same width, so
            // the same IR; the destination type carries the unsigned reading.
            // `MIN.abs()` wraps to `MIN`, which is this build's wrapping
            // arithmetic (rustc panics on it in debug builds).
            let negated = temps.next();
            { crate::text::w(format_args!("  %{} = sub {} 0, {}\n", negated, llvm_ty, value), ir); };
            let negative = temps.next();
            { crate::text::w(format_args!("  %{} = icmp slt {} {}, 0\n", negative, llvm_ty, value), ir); };
            let picked = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, {} %{}, {} {}\n", picked, negative, llvm_ty, negated, llvm_ty, value), ir); };
            Ok(irwrite::ssa(&picked))
        }
        IntMethod::WrappingNeg => {
            { crate::text::w(format_args!("  %{} = sub {} 0, {}\n", temp, llvm_ty, value), ir); };
            Ok(irwrite::ssa(&temp))
        }
        IntMethod::CheckedAdd | IntMethod::CheckedSub | IntMethod::CheckedMul => {
            let arg = typed_arg.ok_or_else(|| "a checked binary method with no argument".to_owned())?;
            let step = match (op, int.signed()) {
                (IntMethod::CheckedAdd, true) => "sadd",
                (IntMethod::CheckedAdd, false) => "uadd",
                (IntMethod::CheckedSub, true) => "ssub",
                (IntMethod::CheckedSub, false) => "usub",
                (IntMethod::CheckedMul, true) => "smul",
                _ => "umul",
            };
            let pair = temps.next();
            { crate::text::w(format_args!("  %{} = call {{ {}, i1 }} @llvm.{}.with.overflow.i{}({} {}, {} {})\n", pair, llvm_ty, step, bits, llvm_ty, value, llvm_ty, arg), ir); };
            let result = temps.next();
            { crate::text::w(format_args!("  %{} = extractvalue {{ {}, i1 }} %{}, 0\n", result, llvm_ty, pair), ir); };
            let overflowed = temps.next();
            { crate::text::w(format_args!("  %{} = extractvalue {{ {}, i1 }} %{}, 1\n", overflowed, llvm_ty, pair), ir); };
            let ok = temps.next();
            { crate::text::w(format_args!("  %{} = xor i1 %{}, true\n", ok, overflowed), ir); };
            wrap_option(temps, ir, &llvm_ty, &ok, &result)
        }
        IntMethod::SaturatingAdd | IntMethod::SaturatingSub | IntMethod::SaturatingMul => {
            let arg = typed_arg.ok_or_else(|| "a saturating binary method with no argument".to_owned())?;
            let step = match (op, int.signed()) {
                (IntMethod::SaturatingAdd, true) => "sadd",
                (IntMethod::SaturatingAdd, false) => "uadd",
                (IntMethod::SaturatingSub, true) => "ssub",
                (IntMethod::SaturatingSub, false) => "usub",
                (IntMethod::SaturatingMul, true) => "smul",
                _ => "umul",
            };
            let pair = temps.next();
            { crate::text::w(format_args!("  %{} = call {{ {}, i1 }} @llvm.{}.with.overflow.i{}({} {}, {} {})\n", pair, llvm_ty, step, bits, llvm_ty, value, llvm_ty, arg), ir); };
            let result = temps.next();
            { crate::text::w(format_args!("  %{} = extractvalue {{ {}, i1 }} %{}, 0\n", result, llvm_ty, pair), ir); };
            let overflowed = temps.next();
            { crate::text::w(format_args!("  %{} = extractvalue {{ {}, i1 }} %{}, 1\n", overflowed, llvm_ty, pair), ir); };
            // The clamp: the extreme the unclamped result overshot toward.
            // Unsigned addition and multiplication overshoot only upward,
            // subtraction only downward; signed, the direction is the
            // operands' sign pattern (multiplication takes both).
            let (hi, lo) = if int.signed() {
                // The two extrema of the width. Half of `i128`'s own range is
                // its minimum, which has no positive counterpart, so the two
                // bounds are read off `i128`'s directly instead of by negation.
                if bits < 128 {
                    let half = 1i128 << (bits - 1);
                    ((half - 1).to_string(), (-half).to_string())
                } else {
                    (i128::MAX.to_string(), i128::MIN.to_string())
                }
            } else {
                ("-1".to_owned(), "0".to_owned())
            };
            let clamped = if int.signed() {
                let positive = temps.next();
                match op {
                    IntMethod::SaturatingAdd => {
                        { crate::text::w(format_args!("  %{} = icmp sgt {} {}, 0\n", positive, llvm_ty, value), ir); };
                    }
                    IntMethod::SaturatingSub => {
                        { crate::text::w(format_args!("  %{} = icmp sge {} {}, 0\n", positive, llvm_ty, value), ir); };
                    }
                    _ => {
                        let neg_value = temps.next();
                        { crate::text::w(format_args!("  %{} = icmp slt {} {}, 0\n", neg_value, llvm_ty, value), ir); };
                        let neg_arg = temps.next();
                        { crate::text::w(format_args!("  %{} = icmp slt {} {}, 0\n", neg_arg, llvm_ty, arg), ir); };
                        { crate::text::w(format_args!("  %{} = xor i1 %{}, %{}\n", positive, neg_value, neg_arg), ir); };
                        let picked = temps.next();
                        { crate::text::w(format_args!("  %{} = select i1 %{}, {} {}, {} {}\n", picked, positive, llvm_ty, lo, llvm_ty, hi), ir); };
                        let temp = temps.next();
                        { crate::text::w(format_args!("  %{} = select i1 %{}, {} %{}, {} %{}\n", temp, overflowed, llvm_ty, picked, llvm_ty, result), ir); };
                        return Ok(irwrite::ssa(&temp));
                    }
                }
                let picked = temps.next();
                { crate::text::w(format_args!("  %{} = select i1 %{}, {} {}, {} {}\n", picked, positive, llvm_ty, hi, llvm_ty, lo), ir); };
                irwrite::ssa(&picked)
            } else {
                let extreme = if op == IntMethod::SaturatingSub { &lo } else { &hi };
                let picked = temps.next();
                { crate::text::w(format_args!("  %{} = add {} 0, {}\n", picked, llvm_ty, extreme), ir); };
                irwrite::ssa(&picked)
            };
            let temp = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, {} {}, {} %{}\n", temp, overflowed, llvm_ty, clamped, llvm_ty, result), ir); };
            Ok(irwrite::ssa(&temp))
        }
        IntMethod::CheckedDiv => {
            let arg = typed_arg.ok_or_else(|| "a checked division with no divisor".to_owned())?;
            // Two divisions have no quotient: by zero, and — signed — `MIN / -1`.
            // Neither can be asked of the hardware without a trap, so both are
            // tested first and the divisor is replaced by 1: the quotient of an
            // empty option is never read, and nothing here can fault.
            let zero = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq {} {}, 0\n", zero, llvm_ty, arg), ir); };
            let empty = match int.signed() {
                true => {
                    let neg_one = temps.next();
                    { crate::text::w(format_args!("  %{} = icmp eq {} {}, -1\n", neg_one, llvm_ty, arg), ir); };
                    let lowest = temps.next();
                    { crate::text::w(format_args!("  %{} = icmp eq {} {}, {}\n", lowest, llvm_ty, value, int.min()), ir); };
                    let both = temps.next();
                    { crate::text::w(format_args!("  %{} = and i1 %{}, %{}\n", both, neg_one, lowest), ir); };
                    let failed = temps.next();
                    { crate::text::w(format_args!("  %{} = or i1 %{}, %{}\n", failed, zero, both), ir); };
                    failed
                }
                false => zero,
            };
            let divisor = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, {} 1, {} {}\n", divisor, empty, llvm_ty, llvm_ty, arg), ir); };
            let quotient = temps.next();
            let step = match int.signed() {
                true => "sdiv",
                false => "udiv",
            };
            { crate::text::w(format_args!("  %{} = {} {} {}, %{}\n", quotient, step, llvm_ty, value, divisor), ir); };
            let ok = temps.next();
            { crate::text::w(format_args!("  %{} = xor i1 %{}, true\n", ok, empty), ir); };
            wrap_option(temps, ir, &llvm_ty, &ok, &quotient)
        }
        IntMethod::Ilog10 => {
            // Floor log10 by unrolled threshold division, largest power first:
            // `if x >= 10^k { count += k; x /= 10^k }`. There is no LLVM
            // intrinsic for it and no loop can be opened mid-expression without
            // naming the enclosing block, so the unroll is the whole lowering.
            // A zero (or, signed, negative) receiver has no log10 — rustc
            // panics there; this build answers 0 rather than digits of the
            // two's-complement pattern, which is wrong only for a program
            // rustc would not let finish.
            let unsigned = match int.signed() {
                true => format!("icmp sge {llvm_ty} {value}, 0"),
                false => format!("icmp ne {llvm_ty} {value}, 0"),
            };
            let valid = temps.next();
            { crate::text::w(format_args!("  %{} = {}\n", valid, unsigned), ir); };
            let mut rest = value.to_owned();
            let zero = temps.next();
            { crate::text::w(format_args!("  %{} = add {} 0, 0\n", zero, llvm_ty), ir); };
            let mut count = irwrite::ssa(&zero);
            // Thresholds largest first, so a division shrinks `rest` below every
            // threshold still to come only after its own digit is counted.
            let mut thresholds: Vec<(u32, u128)> = Vec::new();
            let mut power: u128 = 10;
            let mut step = 1u32;
            while power < (1u128 << bits.min(127)) {
                thresholds.push((step, power));
                step += 1;
                match power.checked_mul(10) {
                    Some(next) => power = next,
                    None => break,
                }
            }
            for (step, power) in thresholds.into_iter().rev() {
                let big = temps.next();
                { crate::text::w(format_args!("  %{} = icmp uge {} {}, {}\n", big, llvm_ty, rest, power), ir); };
                let quotient = temps.next();
                { crate::text::w(format_args!("  %{} = udiv {} {}, {}\n", quotient, llvm_ty, rest, power), ir); };
                let next_rest = temps.next();
                { crate::text::w(format_args!("  %{} = select i1 %{}, {} %{}, {} {}\n", next_rest, big, llvm_ty, quotient, llvm_ty, rest), ir); };
                rest = irwrite::ssa(&next_rest);
                let added = temps.next();
                { crate::text::w(format_args!("  %{} = add {} {}, {}\n", added, llvm_ty, count, step), ir); };
                let next_count = temps.next();
                { crate::text::w(format_args!("  %{} = select i1 %{}, {} %{}, {} {}\n", next_count, big, llvm_ty, added, llvm_ty, count), ir); };
                count = irwrite::ssa(&next_count);
            }
            let guarded = temps.next();
            { crate::text::w(format_args!("  %{} = select i1 %{}, {} {}, {} 0\n", guarded, valid, llvm_ty, count, llvm_ty), ir); };
            // `ilog10` is a `u32` whatever the receiver's width is.
            if bits == 32 {
                return Ok(irwrite::ssa(&guarded));
            }
            let widened = temps.next();
            let op = match bits > 32 {
                true => "trunc",
                false => "zext",
            };
            { crate::text::w(format_args!("  %{} = {} {} %{} to i32\n", widened, op, llvm_ty, guarded), ir); };
            Ok(irwrite::ssa(&widened))
        }
        IntMethod::TrailingZeros | IntMethod::LeadingZeros | IntMethod::CountOnes => {
            // `count_ones` is a population count with no zero-undefined flag; the
            // two zero counts take `i1 false` so a zero input is defined. All three
            // answer a `u32` whatever the receiver's width is.
            let name = match op {
                IntMethod::TrailingZeros => "cttz",
                IntMethod::LeadingZeros => "ctlz",
                _ => "ctpop",
            };
            let counted = temps.next();
            let extra = match op {
                IntMethod::CountOnes => "",
                _ => ", i1 false",
            };
            { crate::text::w(format_args!("  %{} = call {} @llvm.{}.i{}({} {}{})\n", counted, llvm_ty, name, bits, llvm_ty, value, extra), ir); };
            // `trailing_zeros` is a `u32` whatever the receiver's width is.
            if bits == 32 {
                return Ok(irwrite::ssa(&counted));
            }
            let widened = temps.next();
            let op = match bits > 32 {
                true => "trunc",
                false => "zext",
            };
            { crate::text::w(format_args!("  %{} = {} {} %{} to i32\n", widened, op, llvm_ty, counted), ir); };
            Ok(irwrite::ssa(&widened))
        }
        // ---- rustc's comparisons and the euclidean shapes ----
        IntMethod::Max | IntMethod::Min => {
            let other = typed_arg.ok_or_else(|| "a comparison with no second value".to_owned())?;
            let less = ir_test(ir, temps, int.signed(), "lt", &llvm_ty, value, &other);
            Ok(match op {
                IntMethod::Max => ir_pick(ir, temps, &llvm_ty, &less, &other, value),
                _ => ir_pick(ir, temps, &llvm_ty, &less, value, &other),
            })
        }
        IntMethod::Clamp => {
            let low = typed_arg.ok_or_else(|| "a clamp with no bounds".to_owned())?;
            let high = typed_arg2.ok_or_else(|| "a clamp with one bound".to_owned())?;
            // rustc asserts the bounds before it reads them, and prints both when
            // they are inverted.
            let inverted = ir_test(ir, temps, int.signed(), "gt", &llvm_ty, &low, &high);
            // `printf` has no 128-bit integer to pass through its varargs, so a
            // bound wider than 64 bits is printed by the panic's own decimal
            // routine rather than cut down to `i64` — which would print a bound
            // that is not the one written.
            if bits > 64 {
                let signed = if int.signed() { 1 } else { 0 };
                ir_guard(ir, temps, &inverted, "clamp_wide", &format!("i1 {signed}, i128 {low}, i128 {high}"), at);
            } else {
                let shown_low = as_i64(ir, temps, bits, int.signed(), &low);
                let shown_high = as_i64(ir, temps, bits, int.signed(), &high);
                let kind = if int.signed() { "clamp" } else { "clamp_unsigned" };
                ir_guard(ir, temps, &inverted, kind, &format!("i64 {shown_low}, i64 {shown_high}"), at);
            }
            let below = ir_test(ir, temps, int.signed(), "lt", &llvm_ty, value, &low);
            let floor = ir_pick(ir, temps, &llvm_ty, &below, &low, value);
            let above = ir_test(ir, temps, int.signed(), "gt", &llvm_ty, value, &high);
            Ok(ir_pick(ir, temps, &llvm_ty, &above, &high, &floor))
        }
        IntMethod::Midpoint => {
            // rustc's `midpoint` is `(self + rhs) / 2` — truncated toward zero, not
            // floored — which cannot overflow. `(a & b) + ((a ^ b) >> 1)` is the
            // floor of the same quotient, so it is the whole answer where the two
            // agree and one step low where they do not:
            //
            //   * operands of opposite sign: `a + b` cannot overflow, so the
            //     truncating division is the answer directly;
            //   * operands of one sign: the floor formula is used, and a negative
            //     sum that is odd (`(a ^ b) & 1`, the low bits differing) is one
            //     step below the truncation, so one is added back.
            //
            // The shift is logical: in the branch that uses it `a ^ b` is
            // non-negative, and a narrow signed `>>` is not this lowering's to
            // trust (the native backend shifts a register that was not sign
            // extended, at every width below 64).
            let other = typed_arg.ok_or_else(|| "a midpoint with no second value".to_owned())?;
            let either = ir_bin(ir, temps, "xor", &llvm_ty, value, &other);
            let both = ir_bin(ir, temps, "and", &llvm_ty, value, &other);
            let half = ir_bin(ir, temps, "lshr", &llvm_ty, &either, "1");
            let floored = ir_bin(ir, temps, "add", &llvm_ty, &both, &half);
            if !int.signed() {
                return Ok(floored);
            }
            let opposite = ir_test(ir, temps, true, "lt", &llvm_ty, &either, "0");
            let sum = ir_bin(ir, temps, "add", &llvm_ty, value, &other);
            let truncated = ir_bin(ir, temps, "sdiv", &llvm_ty, &sum, "2");
            let low = ir_bin(ir, temps, "and", &llvm_ty, &either, "1");
            let odd = ir_test(ir, temps, false, "eq", &llvm_ty, &low, "1");
            let negative = ir_test(ir, temps, true, "lt", &llvm_ty, value, "0");
            let bump = temps.next();
            { crate::text::w(format_args!("  %{} = and i1 {}, {}\n", bump, odd, negative), ir); };
            let stepped = ir_bin(ir, temps, "add", &llvm_ty, &floored, "1");
            let same_sign = ir_pick(ir, temps, &llvm_ty, &irwrite::ssa(&bump), &stepped, &floored);
            Ok(ir_pick(ir, temps, &llvm_ty, &opposite, &truncated, &same_sign))
        }
        IntMethod::Signum => {
            // `(self > 0) - (self < 0)`. rustc has it on the signed widths only.
            let above = ir_test(ir, temps, true, "gt", &llvm_ty, value, "0");
            let one = ir_pick(ir, temps, &llvm_ty, &above, "1", "0");
            let below = ir_test(ir, temps, true, "lt", &llvm_ty, value, "0");
            Ok(ir_pick(ir, temps, &llvm_ty, &below, "-1", &one))
        }
        // ---- the power family ----
        IntMethod::Pow
        | IntMethod::WrappingPow
        | IntMethod::CheckedPow
        | IntMethod::OverflowingPow
        | IntMethod::SaturatingPow => {
            let exp = typed_arg.ok_or_else(|| "a power with no exponent".to_owned())?;
            let flag = matches!(op, IntMethod::CheckedPow | IntMethod::OverflowingPow | IntMethod::SaturatingPow);
            let (result, overflow) = emit_pow(temps, ir, &llvm_ty, bits, int.signed(), value, &exp, flag);
            let overflow = overflow.unwrap_or_else(|| ir_false(ir, temps));
            match op {
                IntMethod::CheckedPow => {
                    let ok = temps.next();
                    { crate::text::w(format_args!("  %{} = xor i1 {}, true\n", ok, overflow), ir); };
                    wrap_option(temps, ir, &llvm_ty, &ok, result.trim_start_matches('%'))
                }
                IntMethod::OverflowingPow => Ok(pair_of(temps, ir, &llvm_ty, &result, &overflow)),
                IntMethod::SaturatingPow => {
                    // The extreme a power saturates to is `MIN` for a negative base
                    // at an odd exponent and `MAX` otherwise.
                    let saturated = match int.signed() {
                        true => {
                            let odd_shift = ir_bin(ir, temps, "and", "i32", &exp, "1");
                            let odd = temps.next();
                            { crate::text::w(format_args!("  %{} = icmp ne i32 {}, 0\n", odd, odd_shift), ir); };
                            let negative = ir_test(ir, temps, true, "lt", &llvm_ty, value, "0");
                            let both = temps.next();
                            { crate::text::w(format_args!("  %{} = and i1 {}, %{}\n", both, negative, odd), ir); };
                            ir_pick(ir, temps, &llvm_ty, &irwrite::ssa(&both), &int.min().to_string(), &int.max().to_string())
                        }
                        false => int.max().to_string(),
                    };
                    Ok(ir_pick(ir, temps, &llvm_ty, &overflow, &saturated, &result))
                }
                _ => Ok(result),
            }
        }
        // ---- division and remainder, in the euclidean and the wrapping shapes ----
        IntMethod::DivEuclid
        | IntMethod::RemEuclid
        | IntMethod::WrappingDiv
        | IntMethod::WrappingRem
        | IntMethod::WrappingDivEuclid
        | IntMethod::WrappingRemEuclid
        | IntMethod::CheckedRem
        | IntMethod::CheckedDivEuclid
        | IntMethod::CheckedRemEuclid
        | IntMethod::OverflowingDiv
        | IntMethod::OverflowingRem
        | IntMethod::SaturatingDiv => {
            let divisor = typed_arg.ok_or_else(|| "a division with no divisor".to_owned())?;
            let euclid = matches!(
                op,
                IntMethod::DivEuclid
                    | IntMethod::RemEuclid
                    | IntMethod::WrappingDivEuclid
                    | IntMethod::WrappingRemEuclid
                    | IntMethod::CheckedDivEuclid
                    | IntMethod::CheckedRemEuclid
            );
            let remainder = matches!(
                op,
                IntMethod::RemEuclid
                    | IntMethod::WrappingRem
                    | IntMethod::WrappingRemEuclid
                    | IntMethod::CheckedRem
                    | IntMethod::CheckedRemEuclid
                    | IntMethod::OverflowingRem
            );
            // Only the euclidean shapes panic on `MIN / -1`; `saturating_div`
            // wraps and then picks the extreme, as rustc's does.
            let panic_overflow = matches!(op, IntMethod::DivEuclid | IntMethod::RemEuclid);
            // rustc's `checked_*` answers an empty option for a zero divisor; every
            // other division in the family panics on one.
            let checked = matches!(op, IntMethod::CheckedRem | IntMethod::CheckedDivEuclid | IntMethod::CheckedRemEuclid);
            let (result, overflow) = match euclid {
                // The euclidean quotient needs both halves of the truncating
                // answer, quotient first — rustc's `div_euclid` divides before it
                // takes the remainder, and the overflow it reports is the
                // division's. The euclidean remainder needs only itself.
                true => match remainder {
                    true => {
                        let (rem, flag) = emit_div(temps, ir, &llvm_ty, int, value, &divisor, true, panic_overflow, !checked, at);
                        let adjusted = euclid_adjust(temps, ir, &llvm_ty, int.signed(), &divisor, None, &rem);
                        (adjusted, flag)
                    }
                    false => {
                        let (quotient, flag) = emit_div(temps, ir, &llvm_ty, int, value, &divisor, false, panic_overflow, !checked, at);
                        let (rem, _) = emit_div(temps, ir, &llvm_ty, int, value, &divisor, true, panic_overflow, !checked, at);
                        let adjusted = euclid_adjust(temps, ir, &llvm_ty, int.signed(), &divisor, Some(&quotient), &rem);
                        (adjusted, flag)
                    }
                },
                false => emit_div(temps, ir, &llvm_ty, int, value, &divisor, remainder, panic_overflow, !checked, at),
            };
            match op {
                IntMethod::CheckedRem | IntMethod::CheckedDivEuclid | IntMethod::CheckedRemEuclid => {
                    let ok = temps.next();
                    { crate::text::w(format_args!("  %{} = xor i1 {}, true\n", ok, overflow), ir); };
                    wrap_option(temps, ir, &llvm_ty, &ok, result.trim_start_matches('%'))
                }
                IntMethod::OverflowingDiv | IntMethod::OverflowingRem => {
                    Ok(pair_of(temps, ir, &llvm_ty, &result, &overflow))
                }
                IntMethod::SaturatingDiv => Ok(ir_pick(ir, temps, &llvm_ty, &overflow, &int.max().to_string(), &result)),
                _ => Ok(result),
            }
        }
        // ---- the bit-level shapes ----
        IntMethod::NextPowerOfTwo | IntMethod::CheckedNextPowerOfTwo => {
            // rustc's `one_less_than_next_power_of_two`: the value minus one, smeared
            // down over the bits below its highest set one, then that plus one.
            let below_one = ir_test(ir, temps, false, "le", &llvm_ty, value, "1");
            let mut smeared = ir_bin(ir, temps, "sub", &llvm_ty, value, "1");
            let mut shift = 1;
            while shift < bits {
                let shifted = ir_bin(ir, temps, "lshr", &llvm_ty, &smeared, &shift.to_string());
                smeared = ir_bin(ir, temps, "or", &llvm_ty, &smeared, &shifted);
                shift *= 2;
            }
            let masked = ir_pick(ir, temps, &llvm_ty, &below_one, "0", &smeared);
            let step = if int.signed() { "sadd" } else { "uadd" };
            let pair = temps.next();
            { crate::text::w(format_args!("  %{} = call {{ {}, i1 }} @llvm.{}.with.overflow.i{}({} {}, {} 1)\n", pair, llvm_ty, step, bits, llvm_ty, masked, llvm_ty), ir); };
            let rounded = temps.next();
            { crate::text::w(format_args!("  %{} = extractvalue {{ {}, i1 }} %{}, 0\n", rounded, llvm_ty, pair), ir); };
            let overflow = temps.next();
            { crate::text::w(format_args!("  %{} = extractvalue {{ {}, i1 }} %{}, 1\n", overflow, llvm_ty, pair), ir); };
            match op {
                // The overflow is rustc's `attempt to add with overflow`, which this
                // build's arithmetic does not check; `checked_*` reports it instead.
                IntMethod::CheckedNextPowerOfTwo => {
                    let ok = temps.next();
                    { crate::text::w(format_args!("  %{} = xor i1 %{}, true\n", ok, overflow), ir); };
                    wrap_option(temps, ir, &llvm_ty, &ok, &rounded)
                }
                _ => Ok(irwrite::ssa(&rounded)),
            }
        }
        IntMethod::SwapBytes => Ok(swap_bytes_of(&llvm_ty, bits, value, temps, ir)),
        // rustc's byte-order conversions of a value, as `swap_bytes` already is one
        // of them: the answer is the value read as if the target had the named byte
        // order. The one target this build emits for is little-endian, so the
        // little-endian reading is the value and the big-endian one is its bytes
        // reversed. A one-byte width is the identity on both sides, which
        // `swap_bytes_of` answers by returning the value untouched.
        IntMethod::ToLe | IntMethod::FromLe => Ok(value.to_owned()),
        IntMethod::ToBe | IntMethod::FromBe => Ok(swap_bytes_of(&llvm_ty, bits, value, temps, ir)),
        IntMethod::ToLeBytes | IntMethod::ToBeBytes => {
            // The bytes of the value in memory, which is what the conversion is:
            // the register is stored at its own width and the answer is the byte
            // array over it. A big-endian answer is the same store of the swapped
            // value, so the machine's own byte order never enters into it.
            let count = bits / 8;
            let array_ty = format!("[{count} x i8]");
            let stored = match op {
                IntMethod::ToLeBytes => value.to_owned(),
                _ => swap_bytes_of(&llvm_ty, bits, value, temps, ir),
            };
            let slot = temps.next();
            { crate::text::w(format_args!("  %{} = alloca {}\n", slot, llvm_ty), ir); };
            { crate::text::w(format_args!("  store {} {}, ptr %{}\n", llvm_ty, stored, slot), ir); };
            let bytes = temps.next();
            { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", bytes, array_ty, slot), ir); };
            Ok(irwrite::ssa(&bytes))
        }
        IntMethod::FromLeBytes | IntMethod::FromBeBytes => {
            // The reverse reading: the byte array is stored where the integer is
            // loaded from, and a big-endian one is swapped back afterwards.
            let count = bits / 8;
            let array_ty = format!("[{count} x i8]");
            let bytes = typed_arg.clone().unwrap_or_else(|| value.to_owned());
            let slot = temps.next();
            { crate::text::w(format_args!("  %{} = alloca {}\n", slot, array_ty), ir); };
            { crate::text::w(format_args!("  store {} {}, ptr %{}\n", array_ty, bytes, slot), ir); };
            let read = temps.next();
            // The slot is a byte array, so the integer is read at alignment 1
            // rather than at the alignment the integer type would claim.
            { crate::text::w(format_args!("  %{} = load {}, ptr %{}, align 1\n", read, llvm_ty, slot), ir); };
            match op {
                IntMethod::FromLeBytes => Ok(irwrite::ssa(&read)),
                _ => Ok(swap_bytes_of(&llvm_ty, bits, &irwrite::ssa(&read), temps, ir)),
            }
        }
        // ---- the sign-aware magnitudes and negations ----
        IntMethod::WrappingAbs | IntMethod::CheckedAbs | IntMethod::OverflowingAbs | IntMethod::SaturatingAbs => {
            let magnitude = {
                let negated = ir_bin(ir, temps, "sub", &llvm_ty, "0", value);
                let negative = ir_test(ir, temps, true, "lt", &llvm_ty, value, "0");
                ir_pick(ir, temps, &llvm_ty, &negative, &negated, value)
            };
            let lowest = ir_is_minimum(ir, temps, &llvm_ty, value);
            match op {
                IntMethod::WrappingAbs => Ok(magnitude),
                IntMethod::CheckedAbs => {
                    let ok = temps.next();
                    { crate::text::w(format_args!("  %{} = xor i1 {}, true\n", ok, lowest), ir); };
                    wrap_option(temps, ir, &llvm_ty, &ok, magnitude.trim_start_matches('%'))
                }
                IntMethod::OverflowingAbs => Ok(pair_of(temps, ir, &llvm_ty, &magnitude, &lowest)),
                _ => Ok(ir_pick(ir, temps, &llvm_ty, &lowest, &int.max().to_string(), &magnitude)),
            }
        }
        IntMethod::CheckedNeg | IntMethod::OverflowingNeg => {
            let negated = ir_bin(ir, temps, "sub", &llvm_ty, "0", value);
            let lowest = match int.signed() {
                true => ir_is_minimum(ir, temps, &llvm_ty, value),
                // `-x` is not representable for any non-zero unsigned value, so the
                // overflow is `self != 0` — rustc's `5u32.checked_neg()` is `None`.
                false => ir_test(ir, temps, false, "ne", &llvm_ty, value, "0"),
            };
            match op {
                IntMethod::CheckedNeg => {
                    let ok = temps.next();
                    { crate::text::w(format_args!("  %{} = xor i1 {}, true\n", ok, lowest), ir); };
                    wrap_option(temps, ir, &llvm_ty, &ok, negated.trim_start_matches('%'))
                }
                _ => Ok(pair_of(temps, ir, &llvm_ty, &negated, &lowest)),
            }
        }
        IntMethod::OverflowingAdd | IntMethod::OverflowingSub | IntMethod::OverflowingMul => {
            let other = typed_arg.ok_or_else(|| "an overflowing binary method with no argument".to_owned())?;
            let step = match (op, int.signed()) {
                (IntMethod::OverflowingAdd, true) => "sadd",
                (IntMethod::OverflowingAdd, false) => "uadd",
                (IntMethod::OverflowingSub, true) => "ssub",
                (IntMethod::OverflowingSub, false) => "usub",
                (IntMethod::OverflowingMul, true) => "smul",
                _ => "umul",
            };
            let pair = temps.next();
            { crate::text::w(format_args!("  %{} = call {{ {}, i1 }} @llvm.{}.with.overflow.i{}({} {}, {} {})\n", pair, llvm_ty, step, bits, llvm_ty, value, llvm_ty, other), ir); };
            let result = temps.next();
            { crate::text::w(format_args!("  %{} = extractvalue {{ {}, i1 }} %{}, 0\n", result, llvm_ty, pair), ir); };
            let overflow = temps.next();
            { crate::text::w(format_args!("  %{} = extractvalue {{ {}, i1 }} %{}, 1\n", overflow, llvm_ty, pair), ir); };
            Ok(pair_of(temps, ir, &llvm_ty, &irwrite::ssa(&result), &irwrite::ssa(&overflow)))
        }
    }
}

/// The `{ i1, T }` an `Option<T>` is, built from a tag and a payload.
fn wrap_option(
    temps: &mut TempCounter,
    ir: &mut String,
    payload_ty: &str,
    tag: &str,
    payload: &str,
) -> Result<String, String> {
    let tagged = temps.next();
    { crate::text::w(format_args!("  %{} = insertvalue {{ i1, {} }} undef, i1 %{}, 0\n", tagged, payload_ty, tag), ir); };
    let full = temps.next();
    { crate::text::w(format_args!("  %{} = insertvalue {{ i1, {} }} %{}, {} %{}, 1\n", full, payload_ty, tagged, payload_ty, payload), ir); };
    Ok(irwrite::ssa(&full))
}

/// The declaration one libc function is called through. The signatures are the
/// platform's own on x86_64 Linux, which is the only target this backend emits
/// for; a call passes exactly these.
/// The C entry points one body's `thread::spawn` calls start their threads on.
///
/// The body of a spawned closure is its shim: a function whose first parameter is
/// the environment and whose answer is the closure's own return type, and two
/// things only the instantiation that spawns knows. So a trampoline is written per
/// *closure*, once per spawning function, and its name carries the closure's row
/// as well as the function's — two spawns in one body are two trampolines, and a
/// body that spawns nothing emits none. One block carries the answer's slot, the
/// shim's address and the environment's, in that order; the trampoline loads them,
/// calls the shim and stores what it answered where `JoinHandle::join` reads it.
///
/// `pthread_create`'s start routine answers a `void *`, so it answers null.
fn thread_trampolines(item: &CodegenItem<'_>) -> Result<String, String> {
    let mut started: Vec<Ty> = Vec::new();
    for block in &item.mir.blocks {
        for statement in &block.statements {
            let Statement::Assign(_, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::ThreadStart), args }) =
                statement
            else {
                continue;
            };
            if let Some(argument) = args.first() {
                let ty = operand_ty(item, argument).unwrap_or(Ty::Unit);
                if !started.contains(&ty) {
                    started.push(ty);
                }
            }
        }
    }
    let mut out = String::new();
    for ty in started {
        let Ty::Closure(id) = ty else {
            return Err(format!(
                "`thread::spawn` of a `{}`, which is not a closure this build can start",
                ty.name()
            ));
        };
        let Some(row) = item.closures.get(id as usize) else {
            return Err(format!("a spawned closure of row {id}, which is not declared"));
        };
        let ret = item.llvm(row.sig.ret);
        let mut body = String::new();
        body.push_str("  %slot = load ptr, ptr %job\n");
        body.push_str("  %shim_at = getelementptr i8, ptr %job, i64 8\n");
        body.push_str("  %shim = load ptr, ptr %shim_at\n");
        let arguments = match row.captures.is_empty() {
            true => String::new(),
            false => {
                body.push_str("  %env_at = getelementptr i8, ptr %job, i64 16\n");
                body.push_str("  %env = load ptr, ptr %env_at\n");
                "ptr noundef %env".to_owned()
            }
        };
        if ret == "void" {
            body.push_str(&format!("  call void %shim({arguments})\n"));
        } else {
            body.push_str(&format!("  %answered = call {ret} %shim({arguments})\n"));
            body.push_str(&format!("  store {ret} %answered, ptr %slot\n"));
        }
        body.push_str("  ret ptr null\n");
        out.push_str(&format!("define ptr @{}(ptr %job) {{\nentry:\n{body}}}\n", thread_symbol(item, id)));
    }
    Ok(out)
}

/// The name one spawned closure's trampoline is written under: this function's
/// symbol and the closure's row, which together are one instantiation.
pub(crate) fn thread_symbol(item: &CodegenItem<'_>, closure: u32) -> String {
    format!("{}$thread{closure}", item.symbol)
}

/// Every symbol a module text names and never names as defined or declared.
///
/// The two backends read one text and disagree about a call to a symbol nobody
/// declared: this build's own reader lowers it and an LLVM parser refuses the
/// module. That divergence is a `BUSTY001` in the `in-process` lane and nowhere
/// else, so the census is taken here, where a local gate can see it — the same
/// shape as the panic-helper scan, one line per symbol the module mentions.
///
/// A definition (`define`, `declare`, `@x = global …`, `@x = external …`) names a
/// symbol; every other mention uses one. Quoted bytes are skipped, since a
/// string constant may hold an `@` that is not a symbol.
fn undeclared_symbols(module: &str) -> Vec<String> {
    let mut named: Vec<&str> = Vec::new();
    let mut used: Vec<&str> = Vec::new();
    for line in module.lines() {
        let mut at = line.trim_start();
        // A definition or declaration starts its line with the keyword or with
        // the symbol itself; everything else is an instruction that uses names.
        let defining = at.starts_with("define ") || at.starts_with("declare ") || {
            at = line;
            at.starts_with('@') && at.contains(" = ")
        };
        for symbol in at_symbols(line) {
            let into = match defining {
                true => &mut named,
                false => &mut used,
            };
            if !into.contains(&symbol) {
                into.push(symbol);
            }
        }
    }
    used.into_iter().filter(|symbol| !named.contains(symbol)).map(str::to_owned).collect()
}

/// The `@name` tokens on one line, outside a quoted string.
fn at_symbols(line: &str) -> Vec<&str> {
    let bytes = line.as_bytes();
    let mut out: Vec<&str> = Vec::new();
    let mut quoted = false;
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'"' => quoted = !quoted,
            b'@' if !quoted => {
                let mut end = at + 1;
                while end < bytes.len()
                    && (bytes[end].is_ascii_alphanumeric() || matches!(bytes[end], b'_' | b'$' | b'.' | b'-'))
                {
                    end += 1;
                }
                if end > at + 1 {
                    out.push(&line[at..end]);
                }
                at = end;
                continue;
            }
            _ => {}
        }
        at += 1;
    }
    out
}

fn libc_declaration(name: &str) -> &'static str {
    match name {
        "llvm.umin" => "declare i64 @llvm.umin.i64(i64, i64)\n",
        "llvm.memcpy" => "declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1)\n",
        "llvm.memmove" => "declare void @llvm.memmove.p0.p0.i64(ptr, ptr, i64, i1)\n",
        "llvm.memset" => "declare void @llvm.memset.p0.i64(ptr, i8, i64, i1)\n",
        "open" => "declare i32 @open(ptr noundef, i32 noundef, i32 noundef)\n",
        "close" => "declare i32 @close(i32 noundef)\n",
        "read" => "declare i64 @read(i32 noundef, ptr noundef, i64 noundef)\n",
        "write" => "declare i64 @write(i32 noundef, ptr noundef, i64 noundef)\n",
        "lseek" => "declare i64 @lseek(i32 noundef, i64 noundef, i32 noundef)\n",
        "stat" => "declare i32 @stat(ptr noundef, ptr noundef)\n",
        "mkdir" => "declare i32 @mkdir(ptr noundef, i32 noundef)\n",
        "unlink" => "declare i32 @unlink(ptr noundef)\n",
        "rmdir" => "declare i32 @rmdir(ptr noundef)\n",
        "opendir" => "declare ptr @opendir(ptr noundef)\n",
        "readdir" => "declare ptr @readdir(ptr noundef)\n",
        "closedir" => "declare i32 @closedir(ptr noundef)\n",
        "strlen" => "declare i64 @strlen(ptr noundef)\n",
        // The one libc call this build makes whose symbol has no declaration of
        // its own elsewhere: a call to an undeclared symbol is a module this build's
        // own reader accepts and one LLVM refuses, which is `BUSTY001` on the
        // in-process backend.
        "getcwd" => "declare ptr @getcwd(ptr noundef, i64 noundef)\n",
        "strerror" => "declare ptr @strerror(i32 noundef)\n",
        "exit" => "declare void @exit(i32)\n",
        "getenv" => "declare ptr @getenv(ptr noundef)\n",
        "memcmp" => "declare i32 @memcmp(ptr noundef, ptr noundef, i64 noundef)\n",
        "pipe" => "declare i32 @pipe(ptr noundef)\n",
        "fork" => "declare i32 @fork()\n",
        "dup2" => "declare i32 @dup2(i32 noundef, i32 noundef)\n",
        "poll" => "declare i32 @poll(ptr noundef, i64 noundef, i32 noundef)\n",
        "waitpid" => "declare i32 @waitpid(i32 noundef, ptr noundef, i32 noundef)\n",
        "execvp" => "declare i32 @execvp(ptr noundef, ptr noundef)\n",
        "setenv" => "declare i32 @setenv(ptr noundef, ptr noundef, i32 noundef)\n",
        "unsetenv" => "declare i32 @unsetenv(ptr noundef)\n",
        "_exit" => "declare void @_exit(i32 noundef)\n",
        "__errno_location" => "declare ptr @__errno_location()\n",
        // `pthread_t` is a pointer-sized handle on the Linux targets this build
        // runs on, and every one of these is a C function taking and returning it
        // at that width.
        "pthread_create" => "declare i32 @pthread_create(ptr noundef, ptr noundef, ptr noundef, ptr noundef)\n",
        "pthread_join" => "declare i32 @pthread_join(i64 noundef, ptr noundef)\n",
        "nanosleep" => "declare i32 @nanosleep(ptr noundef, ptr noundef)\n",
        "pthread_self" => "declare i64 @pthread_self()\n",
        "sysconf" => "declare i64 @sysconf(i32 noundef)\n",
        // The runtime's `cpuid` leaf, which `is_x86_feature_detected!` calls: the
        // argument is the feature's id, the answer `1` or `0`.
        "busty_cpu_feature" => "declare i32 @busty_cpu_feature(i32 noundef)\n",
        // `str::escape_debug`'s table lookup, one `unsigned int` either way.
        "busty_escape_kind" => "declare i32 @busty_escape_kind(i32 noundef)\n",
        _ => "",
    }
}

/// Widen an integer to i64, the width the formatting leaves take: a narrow
/// argument is sign- or zero-extended before the call, never passed at its own
/// width.
fn widen64(ir: &mut String, temps: &mut TempCounter, value: String, ty: Ty) -> String {
    if let Ty::Int(int) = ty {
        if int.bits() < 64 {
            let temp = temps.next();
            let op = if int.signed() { "sext" } else { "zext" };
            { crate::text::w(format_args!("  %{} = {} i{} {} to i64\n", temp, op, int.bits(), value), ir); };
            return irwrite::ssa(&temp);
        }
    }
    value
}

/// The runtime's `busty_spec` record for one placeholder, laid in the frame.
///
/// The twelve `i32`s arrive from MIR as immediates in the order
/// `FmtSpec::record` documents, and the C runtime reads the same twelve in the
/// same order (`std_runtime.c`'s `busty_spec`). `bits` — the value's own width —
/// is the last word and is known here rather than there, because it is a property
/// of the operand's type: a radix other than ten prints a signed integer's two's
/// complement at its type's width, so the leaf has to be told where the sign bit
/// is. `0` and `64` are the same request, an `i64`.
///
/// The record is laid per call rather than interned in a constant: a placeholder
/// is evaluated once per execution of the statement, the twelve stores are
/// immediates, and a constant would need the module to know every spec it has not
/// emitted yet.
fn spec_record(
    args: &[Operand],
    bits: i32,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<String, String> {
    if args.len() != 12 {
        return Err(format!(
            "a format spec arrived with {} words where its record holds 12",
            args.len()
        ));
    }
    let mut words = [0i32; 12];
    for (slot, arg) in words.iter_mut().zip(args) {
        match arg {
            Operand::Int(value, _) => *slot = *value as i32,
            other => {
                return Err(format!(
                    "a format spec word arrived as {other:?} rather than an integer: the record is a compile-time constant"
                ))
            }
        }
    }
    words[11] = bits;
    let record = temps.next();
    { crate::text::w(format_args!("  %{} = alloca [12 x i32]\n", record), ir); };
    for (index, word) in words.iter().enumerate() {
        let cell = temps.next();
        { crate::text::w(format_args!("  %{} = getelementptr inbounds [12 x i32], ptr %{}, i64 0, i64 {}\n", cell, record, index), ir); };
        { crate::text::w(format_args!("  store i32 {}, ptr %{}\n", word, cell), ir); };
    }
    Ok(irwrite::ssa(&record))
}

/// Widen an integer to the width `printf` reads from its varargs list: the C
/// calling convention passes `int` and `long`, so a narrow argument is extended
/// before the call and never passed at its own width.
fn promote(item: &CodegenItem<'_>, ir: &mut String, temps: &mut TempCounter, value: String, ty: Ty) -> String {
    match ty {
        Ty::Int(int) => {
            let bits = int.bits();
            // `printf`'s varargs hold an `int` or a `long`: a 128-bit value has no
            // place in them, and one that reached here would be a module `llc`
            // rejects. The formatting floor is what prints a 128-bit integer.
            if bits > 64 {
                return format!("i{bits} {value}");
            }
            if bits >= 32 {
                return format!("i{bits} {value}");
            }
            let temp = temps.next();
            let (from, op) = match (bits, int.signed()) {
                (_, true) => (format!("i{bits}"), "sext"),
                (_, false) => (format!("i{bits}"), "zext"),
            };
            { crate::text::w(format_args!("  %{} = {} {} {} to i32\n", temp, op, from, value), ir); };
            format!("i32 %{temp}")
        }
        Ty::Bool => {
            let temp = temps.next();
            { crate::text::w(format_args!("  %{} = zext i1 {} to i32\n", temp, value), ir); };
            format!("i32 %{temp}")
        }
        _ => format!("{} {value}", item.llvm(ty)),
    }
}

/// One binary operation, as its own instruction (never a compound).
fn binary_op(
    ir: &mut String,
    temps: &mut TempCounter,
    item: &CodegenItem<'_>,
    op: BinOp,
    left: Operand,
    right: Operand,
    site: &str,
) -> Result<String, String> {
    let (lhs, lhs_ty) = value_of(item, &left, temps, ir)?;
    let (rhs, rhs_ty) = value_of(item, &right, temps, ir)?;
    if lhs_ty == Ty::Unit || rhs_ty == Ty::Unit {
        return Err(format!("the operator `{}` was applied to a unit value", op.symbol()));
    }
    let float = lhs_ty.is_floating();
    let signed = match lhs_ty {
        Ty::Int(int) => int.signed(),
        _ => false,
    };
    let lhs_bits = match lhs_ty {
        Ty::Int(int) => int.bits(),
        _ => 0,
    };
    let ty = item.llvm(lhs_ty);
    // An integer division or remainder checks its divisor before the machine
    // sees it. `sdiv`/`srem` by zero is undefined behaviour, so a bare one is a
    // trap — `ud2` when the divisor is provably zero, `SIGFPE` when it is only
    // zero at run time — where rustc prints a panic and exits 101. The wrapped
    // `MIN / -1`, which the machine cannot compute either, is the divisor
    // replaced by 1 and the answer picked afterwards: this build's arithmetic
    // wraps on overflow, so that shape answers `MIN` and `0` rather than
    // faulting.
    if !float && matches!(op, BinOp::Div | BinOp::Rem) {
        let Ty::Int(int) = lhs_ty else {
            return Err(format!("an integer division of `{}`", lhs_ty.name()));
        };
        let (answer, _) = emit_div(temps, ir, &ty, int, &lhs, &rhs, op == BinOp::Rem, false, true, site);
        return Ok(answer);
    }
    let instruction = match op {
        BinOp::Add if float => "fadd",
        BinOp::Sub if float => "fsub",
        BinOp::Mul if float => "fmul",
        BinOp::Div if float => "fdiv",
        BinOp::Rem if float => "frem",
        BinOp::Add => "add",
        BinOp::Sub => "sub",
        BinOp::Mul => "mul",
        BinOp::Div if signed => "sdiv",
        BinOp::Div => "udiv",
        BinOp::Rem if signed => "srem",
        BinOp::Rem => "urem",
        BinOp::And | BinOp::Or => {
            return Err("`&&`/`||` must be lowered to control flow, never to a binary op".to_owned());
        }
        // The bit operators, over integers only. A shift's count arrives at a
        // width of its own — rustc lets `u8 << u32` be written — so it is converted
        // to the value's width first, which is what the instruction requires.
        BinOp::BitAnd => "and",
        BinOp::BitOr => "or",
        BinOp::BitXor => "xor",
        BinOp::Shl | BinOp::Shr => {
            // The count is converted to the value's width when the widths differ —
            // `u8 << u32` is ordinary Rust — and is left alone when they agree,
            // since a signedness-only difference needs no conversion and a
            // same-width one (`sext i8 to i8`) is not an instruction.
            let count = match rhs_ty {
                Ty::Int(int) if int.bits() != lhs_bits => {
                    let temp = temps.next();
                    let (op, from) = match int.bits() > lhs_bits {
                        true => ("trunc", format!("i{}", int.bits())),
                        false => {
                            let op = match int.signed() {
                                true => "sext",
                                false => "zext",
                            };
                            (op, format!("i{}", int.bits()))
                        }
                    };
                    ir.push_str("  %");
                    ir.push_str(&temp);
                    ir.push_str(" = ");
                    ir.push_str(op);
                    ir.push(' ');
                    ir.push_str(&from);
                    ir.push(' ');
                    ir.push_str(&rhs);
                    ir.push_str(" to ");
                    ir.push_str(&ty);
                    ir.push('\n');
                    irwrite::ssa(&temp)
                }
                Ty::Int(_) => rhs,
                other => return Err(format!("a shift by a `{}`", other.name())),
            };
            // rustc leaves a shift at or past the width as undefined behaviour and
            // LLVM makes it poison; this build says its arithmetic wraps, so the
            // count wraps too and `1u8 << 8` is `1`. A constant one is refused at
            // the checkout, exactly where rustc's `arithmetic_overflow` fires.
            let masked = temps.next();
            ir.push_str("  %");
            ir.push_str(&masked);
            ir.push_str(" = and ");
            ir.push_str(&ty);
            ir.push(' ');
            ir.push_str(&count);
            ir.push_str(", ");
            irwrite::dec(ir, (lhs_bits - 1) as u64);
            ir.push('\n');
            let count = irwrite::ssa(&masked);
            let step = match (op, signed) {
                (BinOp::Shr, true) => "ashr",
                (BinOp::Shr, false) => "lshr",
                _ => "shl",
            };
            let temp = temps.next();
            ir.push_str("  %");
            ir.push_str(&temp);
            ir.push_str(" = ");
            ir.push_str(step);
            ir.push(' ');
            ir.push_str(&ty);
            ir.push(' ');
            ir.push_str(&lhs);
            ir.push_str(", ");
            ir.push_str(&count);
            ir.push('\n');
            return Ok(irwrite::ssa(&temp));
        }
        comparison => {
            let predicate = match (comparison, float, signed) {
                // A float comparison has two families (`u`nordered and `o`rdered).
                // Rust's `==` is `oeq` and its `!=` is `une`: `NaN == NaN` is false
                // and `NaN != NaN` is true, so `!=` is not the negation of an
                // ordered comparison.
                (BinOp::Eq, true, _) => "oeq",
                (BinOp::Ne, true, _) => "une",
                (BinOp::Eq, false, _) => "eq",
                (BinOp::Ne, false, _) => "ne",
                (BinOp::Lt, true, _) => "olt",
                (BinOp::Le, true, _) => "ole",
                (BinOp::Gt, true, _) => "ogt",
                (BinOp::Ge, true, _) => "oge",
                (BinOp::Lt, false, true) => "slt",
                (BinOp::Le, false, true) => "sle",
                (BinOp::Gt, false, true) => "sgt",
                (BinOp::Ge, false, true) => "sge",
                (BinOp::Lt, false, false) => "ult",
                (BinOp::Le, false, false) => "ule",
                (BinOp::Gt, false, false) => "ugt",
                (BinOp::Ge, false, false) => "uge",
                _ => return Err(format!("no comparison for `{}`", comparison.symbol())),
            };
            let temp = temps.next();
            let compare = match float {
                // `oeq`/`une` are the comparisons Rust's operators mean: an `NaN`
                // makes `==` false and every ordering false, and `!=` true.
                true => "fcmp",
                false => "icmp",
            };
            ir.push_str("  %");
            ir.push_str(&temp);
            ir.push_str(" = ");
            ir.push_str(compare);
            ir.push(' ');
            ir.push_str(predicate);
            ir.push(' ');
            ir.push_str(&ty);
            ir.push(' ');
            ir.push_str(&lhs);
            ir.push_str(", ");
            ir.push_str(&rhs);
            ir.push('\n');
            return Ok(irwrite::ssa(&temp));
        }
    };
    let temp = temps.next();
    ir.push_str("  %");
    ir.push_str(&temp);
    ir.push_str(" = ");
    ir.push_str(instruction);
    ir.push(' ');
    ir.push_str(&ty);
    ir.push(' ');
    ir.push_str(&lhs);
    ir.push_str(", ");
    ir.push_str(&rhs);
    ir.push('\n');
    Ok(irwrite::ssa(&temp))
}

/// Assemble one module **inside this process** by linking LLVM.
///
/// This is the `llvm` feature's whole point: the default build shells the IR out
/// to a child `llc`/`clang` once per module, and that child is a ~53 MB floor
/// (measured: `llc` on an *empty* module peaks at 52.9 MB — LLVM's own
/// initialisation, not the module) that no process-count change can remove,
/// because exactly one assembler is resident at a time either way. The floor is
/// per-process, so it is only removable by not forking one. This path parses the
/// same text into the module object the child would have parsed, lowers it with
/// the same target machine, and returns the same object bytes.
///
/// It is behind a feature because linking LLVM needs its development headers: the
/// architecture's §11 choice was that `cargo test` stay green on a machine with
/// none, and that promise is kept by keeping this path optional.
#[cfg(feature = "llvm")]
pub mod inprocess {
    use std::ffi::{CStr, CString};
    use std::os::raw::c_char;
    use std::sync::Once;

    use llvm_sys::prelude::{LLVMMemoryBufferRef, LLVMModuleRef};
    use llvm_sys::target_machine::{LLVMTargetMachineRef, LLVMTargetRef};
    use llvm_sys::{analysis, core, ir_reader, target, target_machine};

    static INIT: Once = Once::new();

    /// The target/asm parsers and printers are process-global tables; initialise
    /// them once, not per module.
    fn init() {
        // SAFETY: LLVM's `LLVM_InitializeAll*` entry points fill process-global
        // registries (`llvm-c/Target.h`: "The main program should call this function
        // if it wants access to all available targets that LLVM is configured to
        // support"), so each must run exactly once, never concurrently with the
        // others, and before any call that consults a target. `Once::call_once`
        // gives exactly one execution and a happens-before edge to every later
        // caller; `Assembler::new` calls this as its first statement and is the only
        // way to obtain anything that dereferences LLVM, so no target is reached
        // before the tables exist.
        INIT.call_once(|| unsafe {
            target::LLVM_InitializeAllTargetInfos();
            target::LLVM_InitializeAllTargets();
            target::LLVM_InitializeAllTargetMCs();
            target::LLVM_InitializeAllAsmParsers();
            target::LLVM_InitializeAllAsmPrinters();
        });
    }

    /// Take one LLVM-owned error message, copy it into a `String` and free it.
    ///
    /// # Safety
    ///
    /// The caller must ensure that `msg` is either null or a pointer LLVM returned
    /// through a `char **ErrorMessage` out-parameter — a NUL-terminated string
    /// allocated by LLVM's allocator and owned by the caller only until it is
    /// disposed. The string is read and freed here, so the caller must not dispose
    /// it again and must not keep the pointer.
    unsafe fn take_message(msg: *mut c_char) -> Option<String> {
        if msg.is_null() {
            return None;
        }
        // SAFETY: the `is_null` check above, and the `# Safety` contract: `msg` is
        // NUL-terminated and live. `to_string_lossy().into_owned()` copies the bytes
        // into a `String` before the dispose on the next line, so nothing borrows
        // the freed range.
        let text = unsafe { CStr::from_ptr(msg) }.to_string_lossy().into_owned();
        // SAFETY: `msg` came from LLVM's allocator (`# Safety` contract) and this is
        // its single dispose; the copied `String` no longer refers to it.
        unsafe { core::LLVMDisposeMessage(msg) };
        Some(text)
    }

    fn codegen_level(level: u8) -> target_machine::LLVMCodeGenOptLevel {
        use target_machine::LLVMCodeGenOptLevel::*;
        match level {
            0 => LLVMCodeGenLevelNone,
            1 => LLVMCodeGenLevelLess,
            2 => LLVMCodeGenLevelDefault,
            _ => LLVMCodeGenLevelAggressive,
        }
    }

    /// One target machine for the whole build. The per-module cost of building a
    /// fresh machine is what makes an in-process assembler *raise* a many-module
    /// crate's peak — LLVM's allocator holds the churn — so the machine is created
    /// once, with the crate's opt level and triple, and reused for every module.
    pub struct Assembler {
        machine: LLVMTargetMachineRef,
        triple: CString,
    }

    impl Assembler {
        pub fn new(triple: &str, opt_level: u8) -> Result<Assembler, String> {
            init();
            let triple_c = CString::new(triple).map_err(|e| e.to_string())?;
            // `llc` with no `-mcpu` runs the target's default CPU, which is the empty
            // string, not `generic` — the two pick different multi-byte NOP encodings,
            // so matching `llc` here is what keeps the object bytes identical.
            let cpu_c = CString::new("").map_err(|e| e.to_string())?;
            let features_c = CString::new("").map_err(|e| e.to_string())?;
            // SAFETY: `triple_c`, `cpu_c` and `features_c` are live `CString`s, so
            // each is NUL-terminated and outlives both calls below; `target_ref` and
            // `err` are `null_mut()` locals, valid for the one write each out-parameter
            // makes. `LLVMGetTargetFromTriple` returns 0 on success and stores a
            // registered target, otherwise an owned message in `err` which
            // `take_message` disposes; `LLVMCreateTargetMachine` on a registered
            // target yields an owned machine or null. The machine is owned by the
            // returned `Assembler` — neither `Copy` nor `Clone`, with a private field
            // — and its `Drop` (below) is the only disposer, so it is released
            // exactly once.
            unsafe {
                let mut target_ref: LLVMTargetRef = std::ptr::null_mut();
                let mut err: *mut c_char = std::ptr::null_mut();
                if target_machine::LLVMGetTargetFromTriple(triple_c.as_ptr(), &mut target_ref, &mut err) != 0 {
                    let message = take_message(err).unwrap_or_default();
                    return Err(format!("no LLVM target for triple `{triple}`: {message}"));
                }
                let machine = target_machine::LLVMCreateTargetMachine(
                    target_ref,
                    triple_c.as_ptr(),
                    cpu_c.as_ptr(),
                    features_c.as_ptr(),
                    codegen_level(opt_level),
                    target_machine::LLVMRelocMode::LLVMRelocPIC,
                    target_machine::LLVMCodeModel::LLVMCodeModelDefault,
                );
                if machine.is_null() {
                    return Err(format!("could not create an LLVM target machine for `{triple}`"));
                }
                Ok(Assembler { machine, triple: triple_c })
            }
        }

        /// The object bytes for one module, or the first thing LLVM refused. A
        /// fresh `LLVMContext` per module is the cheaper feed shape (one live
        /// context at a time, disposed before the next, as `ContextPool` enforces);
        /// only the target machine and the process-global tables are shared.
        pub fn assemble(&self, module_text: &str) -> Result<Vec<u8>, String> {
            let name_c = CString::new("busty").map_err(|e| e.to_string())?;
            // SAFETY: the context, module, buffers and error messages below are all
            // LLVM-owned handles created in this block. Facts this block rests on,
            // each of which a later edit must keep:
            //
            // - `module_text` is a `&str`, so its bytes are readable for its length
            //   and `name_c` is NUL-terminated; `...MemoryRangeCopy` copies them, so
            //   nothing here retains a Rust pointer.
            // - The buffer must be disposed **here**: `LLVMParseIRInContext2` does not
            //   consume it ("The memory buffer is not consumed by this function. It is
            //   the responsibility of the caller to free it with
            //   `LLVMDisposeMemoryBuffer`" — llvm-c/IRReader.h). The deprecated
            //   `LLVMParseIRInContext` one declaration above it *does* consume the
            //   buffer, so switching to it would make the dispose a double free.
            // - `LLVMSetModuleDataLayout` does **not** take ownership ("Set the data
            //   layout for a module. @see Module::setDataLayout()" — llvm-c/Core.h), so
            //   the `LLVMDisposeTargetData` immediately after it is required, not a
            //   double free; the easy misreading is the other way round.
            // - Every path below disposes the context exactly once and the module at
            //   most once, in that order; no `?` sits between `LLVMContextCreate` and
            //   the first dispose (`name_c` is made before the context exists).
            // - A `char **ErrorMessage` is an owned message until `take_message`
            //   frees it; `out_buf` is written only when the emit returns 0.
            unsafe {
                let ctx = core::LLVMContextCreate();
                let buf = core::LLVMCreateMemoryBufferWithMemoryRangeCopy(
                    module_text.as_ptr() as *const c_char,
                    module_text.len(),
                    name_c.as_ptr(),
                );
                let mut module: LLVMModuleRef = std::ptr::null_mut();
                let mut parse_err: *mut c_char = std::ptr::null_mut();
                let parsed = ir_reader::LLVMParseIRInContext2(ctx, buf, &mut module, &mut parse_err);
                core::LLVMDisposeMemoryBuffer(buf);
                if parsed != 0 {
                    let message = take_message(parse_err).unwrap_or_default();
                    core::LLVMContextDispose(ctx);
                    return Err(format!("LLVM rejected the module: {message}"));
                }

                let data_layout = target_machine::LLVMCreateTargetDataLayout(self.machine);
                target::LLVMSetModuleDataLayout(module, data_layout);
                target::LLVMDisposeTargetData(data_layout);
                core::LLVMSetTarget(module, self.triple.as_ptr());

                let mut verify_err: *mut c_char = std::ptr::null_mut();
                let invalid = analysis::LLVMVerifyModule(
                    module,
                    analysis::LLVMVerifierFailureAction::LLVMReturnStatusAction,
                    &mut verify_err,
                );
                if invalid != 0 {
                    let message = take_message(verify_err).unwrap_or_default();
                    core::LLVMDisposeModule(module);
                    core::LLVMContextDispose(ctx);
                    return Err(format!("the module did not verify: {message}"));
                }

                let mut out_buf: LLVMMemoryBufferRef = std::ptr::null_mut();
                let mut emit_err: *mut c_char = std::ptr::null_mut();
                let failed = target_machine::LLVMTargetMachineEmitToMemoryBuffer(
                    self.machine,
                    module,
                    target_machine::LLVMCodeGenFileType::LLVMObjectFile,
                    &mut emit_err,
                    &mut out_buf,
                );
                core::LLVMDisposeModule(module);
                let bytes = if failed != 0 {
                    Err(format!("LLVM could not emit an object: {}", take_message(emit_err).unwrap_or_default()))
                } else {
                    let start = core::LLVMGetBufferStart(out_buf) as *const u8;
                    let size = core::LLVMGetBufferSize(out_buf);
                    // `slice::from_raw_parts` requires a non-null data pointer even
                    // when the length is zero. The header documents only that a
                    // successful emit *stores the result* in `out_buf`; that the
                    // buffer's data pointer is non-null is LLVM's `MemoryBuffer`
                    // invariant — a lemma this tree cannot cite and does not check.
                    // The one case it leaves open is therefore a refusal, not a slice
                    // over a null pointer.
                    let object = match start.is_null() {
                        true => Err(format!(
                            "LLVM reported a successful emit with a null object buffer for `{}`: the data pointer of the buffer is unspecified, so no object bytes can be read from it",
                            self.triple.to_string_lossy()
                        )),
                        // SAFETY: `out_buf` is live until the dispose below, which runs
                        // after this copy, and `start`/`size` are its own bytes as the
                        // emit left them; `to_vec()` copies them out, so the returned
                        // `Vec` borrows nothing from the buffer.
                        false => Ok(std::slice::from_raw_parts(start, size).to_vec()),
                    };
                    core::LLVMDisposeMemoryBuffer(out_buf);
                    object
                };
                core::LLVMContextDispose(ctx);
                bytes
            }
        }
    }

    impl Drop for Assembler {
        fn drop(&mut self) {
            // SAFETY: `machine` came from `LLVMCreateTargetMachine` in `new`, which is
            // the only constructor, and `Assembler` is neither `Copy` nor `Clone`, so
            // this is the machine's single dispose; nothing can reach it afterwards
            // because `assemble` only borrows it.
            unsafe { target_machine::LLVMDisposeTargetMachine(self.machine) };
        }
    }
}
/// Assemble one module to one object with the child, in a file of its own.
fn assemble(assembler: &Assembler, module: &str, opt_level: u8, triple: &str) -> Result<Vec<u8>, String> {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir();
    let input = dir.join(format!("bustc-{}-{seq}.ll", std::process::id()));
    let output = dir.join(format!("bustc-{}-{seq}.o", std::process::id()));
    std::fs::write(&input, module).map_err(|e| format!("could not write {}: {e}", input.display()))?;

    let mut command = Command::new(&assembler.program);
    match assembler.flavour {
        Flavour::Llc => {
            command
                .arg("-relocation-model=pic")
                .arg("-filetype=obj")
                .arg(format!("-O{opt_level}"))
                .arg("-o")
                .arg(&output)
                .arg(&input);
        }
        Flavour::Clang => {
            command
                .arg("-x")
                .arg("ir")
                .arg("-c")
                .arg("-fPIC")
                .arg(format!("--target={triple}"))
                .arg(format!("-O{opt_level}"))
                .arg("-o")
                .arg(&output)
                .arg(&input);
        }
    }
    let result = command.output();
    let bytes = std::fs::read(&output).ok();
    let _ = std::fs::remove_file(&input);
    let _ = std::fs::remove_file(&output);

    match result {
        Ok(output_status) if output_status.status.success() => {
            bytes.ok_or_else(|| format!("{} wrote no object", assembler.program()))
        }
        Ok(output_status) => Err(format!(
            "{} rejected the module for `{module_name}`: {}",
            assembler.program(),
            first_lines(&String::from_utf8_lossy(&output_status.stderr), 6),
            module_name = module_source(module)
        )),
        Err(e) => Err(format!("could not run {}: {e}", assembler.program())),
    }
}

fn module_source(module: &str) -> String {
    module
        .lines()
        .find_map(|line| line.strip_prefix("source_filename = \"busty/"))
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or("an item")
        .to_owned()
}

fn first_lines(text: &str, count: usize) -> String {
    text.lines().take(count).collect::<Vec<_>>().join(" | ")
}


/// The runtime a formatting expression is lowered against: one heap sink per
/// `Formatter` handle, and the leaf conversions the prelude's `write_str`,
/// `write_int` and friends call. Emitted once per module that uses any of them,
/// because every item is its own module and there is no shared runtime library.
fn fmt_runtime(used: &[Intrinsic], wide_int: bool) -> String {
    let has = |id: Intrinsic| used.contains(&id);
    let mut out = String::new();
    // The last two fields are the alternate form's: whether this argument asked
    // for `{:#?}`, and how many containers the printer is inside. Every pretty
    // byte after a newline is indentation times four, so the depth has to live
    // where a `Debug` body and the printer that called it both read it.
    out.push_str("%fmt.sink = type { i64, ptr, i64, i64, i64, i64, i64 }\n");
    // `malloc` and `realloc` are declared with the rest of the allocator family by
    // the module that needs them; declaring them again here was a redefinition.
    out.push_str("declare i64 @write(i32, ptr, i64)\n");
    out.push_str("declare i32 @snprintf(ptr, i64, ptr, ...)\n");
    if has(Intrinsic::Exit) {
        out.push_str("declare void @exit(i32)\n");
    }
    out.push_str("declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1)\n");
    if has(Intrinsic::WriteInt) {
        out.push_str("@.fmt.ld = private unnamed_addr constant [4 x i8] c\"%ld\\00\"\n");
    }
    if has(Intrinsic::WriteUint) {
        out.push_str("@.fmt.lu = private unnamed_addr constant [4 x i8] c\"%lu\\00\"\n");
    }
    if has(Intrinsic::WriteBool) {
        out.push_str("@.fmt.true = private unnamed_addr constant [5 x i8] c\"true\\00\"\n");
        out.push_str("@.fmt.false = private unnamed_addr constant [6 x i8] c\"false\\00\"\n");
    }
    // The spec leaves: one C function per value kind, each answering a heap block
    // holding the value laid out at the placeholder's flags, which its helper
    // appends and frees. `busty_fmt_str_spec` is *declared* once here for the three
    // callers that reach it (`{:?}` of a string, a `String`'s debug form, and a
    // spec'd `&str`), and its debug helper is *defined* once, in the debug block
    // below — two `define`s of one symbol in a module is a redefinition the LLVM
    // assembler rejects as an internal error, which the native parser had been
    // quietly accepting.
    if has(Intrinsic::WriteStrDebug) || has(Intrinsic::WriteStringDebug) || has(Intrinsic::WriteStrSpec) {
        out.push_str("declare ptr @busty_fmt_str_spec(ptr, i64, ptr, ptr)\n");
    }
    if has(Intrinsic::WriteIntSpec) {
        out.push_str("declare ptr @busty_fmt_i64_spec(i64, ptr, ptr)\n");
        out.push_str(FMT_WRITE_I64_SPEC);
    }
    if has(Intrinsic::WriteUintSpec) {
        out.push_str("declare ptr @busty_fmt_u64_spec(i64, ptr, ptr)\n");
        out.push_str(FMT_WRITE_U64_SPEC);
    }
    if has(Intrinsic::WriteFloatSpec) {
        out.push_str("declare ptr @busty_fmt_f64_spec(ptr, ptr, ptr)\n");
        out.push_str("declare ptr @busty_fmt_f32_spec(ptr, ptr, ptr)\n");
        out.push_str(FMT_WRITE_F64_SPEC);
        out.push_str(FMT_WRITE_F32_SPEC);
    }
    if has(Intrinsic::WriteStrSpec) {
        out.push_str(FMT_WRITE_STR_SPEC);
    }
    if has(Intrinsic::WriteBoolSpec) {
        out.push_str("declare ptr @busty_fmt_bool_spec(i32, ptr, ptr)\n");
        out.push_str(FMT_WRITE_BOOL_SPEC);
    }
    if has(Intrinsic::WriteCharSpec) {
        out.push_str("declare ptr @busty_fmt_char_spec(i32, ptr, ptr)\n");
        out.push_str(FMT_WRITE_CHAR_SPEC);
    }
    if has(Intrinsic::WriteCharDebug) {
        out.push_str("declare ptr @busty_fmt_char_debug(i32, ptr)\n");
        out.push_str(FMT_WRITE_CHAR_DEBUG);
    }
    if has(Intrinsic::WriteStrDebug) || has(Intrinsic::WriteStringDebug) || has(Intrinsic::WriteStrSpec) {
        // One `busty_spec` record for `{:?}` of a string: no width, no precision,
        // a space fill, radix ten and `debug` set, the rest zero. Twelve
        // `int32_t` and nothing between them, so the leaf reads it as it stands —
        // the escaping itself is the runtime's, against the table it verified
        // against rustc over every scalar value, and not a rule restated here.
        let mut spec = String::new();
        for word in [-1i32, -1, ' ' as i32, 0, 0, 0, 0, 10, 0, 0, 1, 0] {
            for byte in word.to_le_bytes() {
                spec.push_str(&format!("\\{:02X}", byte));
            }
        }
        out.push_str(&format!(
            "@.fmt.spec.str_debug = private unnamed_addr constant [48 x i8] c\"{spec}\", align 4\n"
        ));
    }
    out.push_str(FMT_APPEND_RAW);
    if has(Intrinsic::Open) {
        out.push_str(FMT_OPEN);
    }
    if has(Intrinsic::Take) {
        out.push_str(FMT_TAKE);
    }
    if has(Intrinsic::TakeString) {
        out.push_str(FMT_TAKE_STRING);
    }
    if has(Intrinsic::Flush) || has(Intrinsic::Close) {
        out.push_str(FMT_FLUSH);
    }
    if has(Intrinsic::Close) {
        out.push_str(FMT_CLOSE);
    }
    if has(Intrinsic::Fail) {
        out.push_str(FMT_FAIL);
    }
    if has(Intrinsic::Failed) {
        out.push_str(FMT_FAILED);
    }
    if has(Intrinsic::Alternate) {
        out.push_str(FMT_ALTERNATE);
    }
    if has(Intrinsic::SetAlternate) {
        out.push_str(FMT_SET_ALTERNATE);
    }
    if has(Intrinsic::PrettyIndent) {
        out.push_str(FMT_PRETTY_INDENT);
    }
    if has(Intrinsic::PrettyBreak) {
        out.push_str("@.fmt.nl = private unnamed_addr constant [2 x i8] c\"\\0A\\00\"\n");
        out.push_str("@.fmt.pad = private unnamed_addr constant [5 x i8] c\"    \\00\"\n");
        out.push_str(FMT_PRETTY_BREAK);
    }
    if has(Intrinsic::Append) || has(Intrinsic::WriteStr) {
        out.push_str(FMT_APPEND);
    }
    if has(Intrinsic::WriteInt) {
        out.push_str(FMT_WRITE_INT);
    }
    if has(Intrinsic::WriteUint) {
        out.push_str(FMT_WRITE_UINT);
    }
    if has(Intrinsic::WritePtr) {
        out.push_str("@.fmt.ox = private unnamed_addr constant [3 x i8] c\"0x\\00\"\n");
        out.push_str(FMT_WRITE_PTR);
    }
    if wide_int {
        // The routine the two share, then the signed one that calls it.
        out.push_str("@.fmt.minus = private unnamed_addr constant [2 x i8] c\"-\\00\"\n");
        out.push_str(FMT_WRITE_UINT128);
        out.push_str(FMT_WRITE_INT128);
    }
    if has(Intrinsic::WriteFloat) || has(Intrinsic::WriteFloatDebug) {
        out.push_str("declare i64 @busty_fmt_f64(ptr)
");
        out.push_str("declare i64 @busty_fmt_f64_debug(ptr)
");
        out.push_str("declare i64 @busty_fmt_f32(ptr)
");
        out.push_str("declare i64 @busty_fmt_f32_debug(ptr)
");
        out.push_str(FMT_WRITE_FLOAT);
        out.push_str(FMT_WRITE_FLOAT_DEBUG);
        out.push_str(FMT_WRITE_FLOAT32);
        out.push_str(FMT_WRITE_FLOAT32_DEBUG);
    }
    if has(Intrinsic::WriteBool) {
        out.push_str(FMT_WRITE_BOOL);
    }
    if has(Intrinsic::WriteStrDebug) || has(Intrinsic::WriteStringDebug) {
        out.push_str(FMT_WRITE_STR_DEBUG);
    }
    if has(Intrinsic::WriteString) {
        out.push_str(FMT_WRITE_STRING);
    }
    if has(Intrinsic::WriteStringDebug) {
        out.push_str(FMT_WRITE_STRING_DEBUG);
    }
    if has(Intrinsic::Exit) {
        out.push_str(FMT_EXIT);
    }
    out
}

/// The UTF-8 decoder a `for c in s.chars()` loop calls once per turn: the scalar
/// value that starts at byte `at` and the offset just past it.
///
/// A `&str` in this build is always well-formed — a literal is, and the only other
/// way to get one is `String::as_str` on bytes this compiler wrote from valid
/// scalars — so the decoder has no error path and never reads past `len`. The
/// length is a parameter rather than an assumption because a caller that broke
/// that promise should read as a load of its own bytes, not of its neighbour's
/// stack: `char_at` is the only user, and it passes the string's own length.
/// The UTF-8 encoder `String::push` uses: the bytes of one scalar value written at
/// `out`, and how many there were. A scalar above `0x10FFFF` or in the surrogate
/// range cannot reach here — `char` is only ever made by a literal or by a decode —
/// so the four arms are every case the type has.
const STR_CHAR_ENCODE: &str = r#"define internal i64 @busty_utf8_encode(i32 %code, ptr %out) {
entry:
  %narrow = icmp ult i32 %code, 128
  br i1 %narrow, label %one, label %wide
one:
  %b1 = trunc i32 %code to i8
  store i8 %b1, ptr %out
  ret i64 1
wide:
  %is_two = icmp ult i32 %code, 2048
  br i1 %is_two, label %two, label %wide2
two:
  %h2 = lshr i32 %code, 6
  %h2o = or i32 %h2, 192
  %h2b = trunc i32 %h2o to i8
  store i8 %h2b, ptr %out
  %at2 = getelementptr inbounds i8, ptr %out, i64 1
  %l2 = and i32 %code, 63
  %l2o = or i32 %l2, 128
  %l2b = trunc i32 %l2o to i8
  store i8 %l2b, ptr %at2
  ret i64 2
wide2:
  %is_three = icmp ult i32 %code, 65536
  br i1 %is_three, label %three, label %four
three:
  %h3 = lshr i32 %code, 12
  %h3o = or i32 %h3, 224
  %h3b = trunc i32 %h3o to i8
  store i8 %h3b, ptr %out
  %at3a = getelementptr inbounds i8, ptr %out, i64 1
  %m3 = lshr i32 %code, 6
  %m3a = and i32 %m3, 63
  %m3o = or i32 %m3a, 128
  %m3b = trunc i32 %m3o to i8
  store i8 %m3b, ptr %at3a
  %at3b = getelementptr inbounds i8, ptr %out, i64 2
  %l3 = and i32 %code, 63
  %l3o = or i32 %l3, 128
  %l3b = trunc i32 %l3o to i8
  store i8 %l3b, ptr %at3b
  ret i64 3
four:
  %h4 = lshr i32 %code, 18
  %h4o = or i32 %h4, 240
  %h4b = trunc i32 %h4o to i8
  store i8 %h4b, ptr %out
  %at4a = getelementptr inbounds i8, ptr %out, i64 1
  %m4 = lshr i32 %code, 12
  %m4a = and i32 %m4, 63
  %m4o = or i32 %m4a, 128
  %m4b = trunc i32 %m4o to i8
  store i8 %m4b, ptr %at4a
  %at4b = getelementptr inbounds i8, ptr %out, i64 2
  %m4b2 = lshr i32 %code, 6
  %m4c = and i32 %m4b2, 63
  %m4o2 = or i32 %m4c, 128
  %m4d = trunc i32 %m4o2 to i8
  store i8 %m4d, ptr %at4b
  %at4c = getelementptr inbounds i8, ptr %out, i64 3
  %l4 = and i32 %code, 63
  %l4o = or i32 %l4, 128
  %l4b = trunc i32 %l4o to i8
  store i8 %l4b, ptr %at4c
  ret i64 4
}
"#;

const STR_CHAR_RUNTIME: &str = r#"define internal { i32, i64 } @busty_utf8_decode(ptr %data, i64 %at, i64 %len) {
entry:
  %first_at = getelementptr inbounds i8, ptr %data, i64 %at
  %first_z = load i8, ptr %first_at
  %first = zext i8 %first_z to i32
  %ascii = icmp ult i32 %first, 128
  br i1 %ascii, label %one, label %multi
one:
  %next1 = add i64 %at, 1
  %r1a = insertvalue { i32, i64 } undef, i32 %first, 0
  %r1 = insertvalue { i32, i64 } %r1a, i64 %next1, 1
  ret { i32, i64 } %r1
multi:
  %is_two = icmp ult i32 %first, 224
  br i1 %is_two, label %two, label %wide
two:
  %i1 = add i64 %at, 1
  %p1 = getelementptr inbounds i8, ptr %data, i64 %i1
  %s1_z = load i8, ptr %p1
  %s1 = zext i8 %s1_z to i32
  %h1 = and i32 %first, 31
  %h1s = shl i32 %h1, 6
  %t1 = and i32 %s1, 63
  %c2 = or i32 %h1s, %t1
  %next2 = add i64 %at, 2
  %r2a = insertvalue { i32, i64 } undef, i32 %c2, 0
  %r2 = insertvalue { i32, i64 } %r2a, i64 %next2, 1
  ret { i32, i64 } %r2
wide:
  %is_three = icmp ult i32 %first, 240
  br i1 %is_three, label %three, label %four
three:
  %i3a = add i64 %at, 1
  %p3a = getelementptr inbounds i8, ptr %data, i64 %i3a
  %s3a_z = load i8, ptr %p3a
  %s3a = zext i8 %s3a_z to i32
  %i3b = add i64 %at, 2
  %p3b = getelementptr inbounds i8, ptr %data, i64 %i3b
  %s3b_z = load i8, ptr %p3b
  %s3b = zext i8 %s3b_z to i32
  %h3 = and i32 %first, 15
  %h3s = shl i32 %h3, 12
  %m3 = and i32 %s3a, 63
  %m3s = shl i32 %m3, 6
  %l3 = and i32 %s3b, 63
  %c3a = or i32 %h3s, %m3s
  %c3 = or i32 %c3a, %l3
  %next3 = add i64 %at, 3
  %r3a = insertvalue { i32, i64 } undef, i32 %c3, 0
  %r3 = insertvalue { i32, i64 } %r3a, i64 %next3, 1
  ret { i32, i64 } %r3
four:
  %i4a = add i64 %at, 1
  %p4a = getelementptr inbounds i8, ptr %data, i64 %i4a
  %s4a_z = load i8, ptr %p4a
  %s4a = zext i8 %s4a_z to i32
  %i4b = add i64 %at, 2
  %p4b = getelementptr inbounds i8, ptr %data, i64 %i4b
  %s4b_z = load i8, ptr %p4b
  %s4b = zext i8 %s4b_z to i32
  %i4c = add i64 %at, 3
  %p4c = getelementptr inbounds i8, ptr %data, i64 %i4c
  %s4c_z = load i8, ptr %p4c
  %s4c = zext i8 %s4c_z to i32
  %h4 = and i32 %first, 7
  %h4s = shl i32 %h4, 18
  %m4a = and i32 %s4a, 63
  %m4as = shl i32 %m4a, 12
  %m4b = and i32 %s4b, 63
  %m4bs = shl i32 %m4b, 6
  %l4 = and i32 %s4c, 63
  %c4a = or i32 %h4s, %m4as
  %c4b = or i32 %c4a, %m4bs
  %c4 = or i32 %c4b, %l4
  %next4 = add i64 %at, 4
  %r4a = insertvalue { i32, i64 } undef, i32 %c4, 0
  %r4 = insertvalue { i32, i64 } %r4a, i64 %next4, 1
  ret { i32, i64 } %r4
}
"#;

/// The one place bytes enter a sink. It is also the one place a failed formatter
/// stops them: rustc's `Arguments` hands each piece to the sink and branches on
/// the answer, so a `Display` body that answered `Err` leaves the text before it
/// and nothing after. Here the pieces are already formatted, so the sink keeps
/// the word and this leaf reads it.
const FMT_APPEND_RAW: &str = r#"define internal void @busty_fmt_append_raw(ptr %f, ptr %data, i64 %len) {
entry:
  %h = load i64, ptr %f
  %sink = inttoptr i64 %h to ptr
  %fp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 4
  %failed = load i64, ptr %fp
  %stalled = icmp ne i64 %failed, 0
  br i1 %stalled, label %stop, label %live
stop:
  ret void
live:
  %lenp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 2
  %old = load i64, ptr %lenp
  %new = add i64 %old, %len
  %capp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 3
  %cap = load i64, ptr %capp
  %need = icmp ugt i64 %new, %cap
  br i1 %need, label %grow, label %append
grow:
  %double = mul i64 %new, 2
  %under = icmp ult i64 %double, 16
  %newcap = select i1 %under, i64 16, i64 %double
  %bufp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 1
  %oldbuf = load ptr, ptr %bufp
  %grown = call ptr @realloc(ptr %oldbuf, i64 %newcap)
  store ptr %grown, ptr %bufp
  store i64 %newcap, ptr %capp
  br label %append
append:
  %bufp2 = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 1
  %buf = load ptr, ptr %bufp2
  %dest = getelementptr inbounds i8, ptr %buf, i64 %old
  call void @llvm.memcpy.p0.p0.i64(ptr %dest, ptr %data, i64 %len, i1 false)
  store i64 %new, ptr %lenp
  ret void
}
"#;

/// Whether this argument asked for the alternate form: `rustc`'s
/// `Formatter::alternate()`, answered from the sink the `#` was recorded in.
const FMT_ALTERNATE: &str = r#"define internal i1 @busty_fmt_alternate(ptr %f) {
entry:
  %h = load i64, ptr %f
  %sink = inttoptr i64 %h to ptr
  %altp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 5
  %alt = load i64, ptr %altp
  %on = icmp ne i64 %alt, 0
  ret i1 %on
}
"#;

/// Record the flag for the argument about to be written. Every format argument
/// sets it, so a `{:#?}` followed by a `{:?}` does not pretty-print the second.
const FMT_SET_ALTERNATE: &str = r#"define internal void @busty_fmt_set_alternate(ptr %f, i1 %on) {
entry:
  %h = load i64, ptr %f
  %sink = inttoptr i64 %h to ptr
  %word = zext i1 %on to i64
  %altp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 5
  store i64 %word, ptr %altp
  ret void
}
"#;

/// One level in or out of the pretty indentation. `rustc` keeps the same depth in
/// its builders as a `PadAdapter` per nesting level; here it is a counter on the
/// sink, because the printer and the value's own `Debug` body write through the
/// same one.
const FMT_PRETTY_INDENT: &str = r#"define internal void @busty_fmt_pretty_indent(ptr %f, i64 %delta) {
entry:
  %h = load i64, ptr %f
  %sink = inttoptr i64 %h to ptr
  %p = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 6
  %old = load i64, ptr %p
  %new = add i64 %old, %delta
  store i64 %new, ptr %p
  ret void
}
"#;

/// The line break the alternate form writes: a newline and then one four-space
/// run per level of depth. Four spaces apiece rather than a buffer address is
/// what makes the depth arbitrary; the loop runs `depth` times.
const FMT_PRETTY_BREAK: &str = r#"define internal void @busty_fmt_pretty_break(ptr %f) {
entry:
  %at = alloca i64
  %h = load i64, ptr %f
  %sink = inttoptr i64 %h to ptr
  call void @busty_fmt_append_raw(ptr %f, ptr @.fmt.nl, i64 1)
  %indentp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 6
  %depth = load i64, ptr %indentp
  store i64 0, ptr %at
  br label %head
head:
  %i = load i64, ptr %at
  %more = icmp slt i64 %i, %depth
  br i1 %more, label %pad, label %done
pad:
  call void @busty_fmt_append_raw(ptr %f, ptr @.fmt.pad, i64 4)
  %next = add i64 %i, 1
  store i64 %next, ptr %at
  br label %head
done:
  ret void
}
"#;

const FMT_OPEN: &str = r#"define internal i64 @busty_fmt_open(i64 %kind) {
entry:
  %sink = call ptr @malloc(i64 56)
  %kindp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 0
  store i64 %kind, ptr %kindp
  %bufp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 1
  store ptr null, ptr %bufp
  %lenp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 2
  store i64 0, ptr %lenp
  %capp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 3
  store i64 0, ptr %capp
  %failedp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 4
  store i64 0, ptr %failedp
  %altp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 5
  store i64 0, ptr %altp
  %indentp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 6
  store i64 0, ptr %indentp
  %h = ptrtoint ptr %sink to i64
  ret i64 %h
}
"#;

/// An argument's own `fmt` body answered `Err`: the sink takes no further bytes
/// and `format_args!`'s value carries the word to `Write::write_fmt`, which is
/// the `Err` rustc's adapter answers from the piece that failed.
const FMT_FAIL: &str = r#"define internal void @busty_fmt_fail(ptr %f) {
entry:
  %h = load i64, ptr %f
  %sink = inttoptr i64 %h to ptr
  %failedp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 4
  store i64 1, ptr %failedp
  ret void
}
"#;

/// Whether a `Display`/`Debug` body answered `Err` at this sink: the flag
/// `core::fmt::Arguments` carries.
const FMT_FAILED: &str = r#"define internal i1 @busty_fmt_failed(ptr %f) {
entry:
  %h = load i64, ptr %f
  %sink = inttoptr i64 %h to ptr
  %failedp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 4
  %v = load i64, ptr %failedp
  %failed = icmp ne i64 %v, 0
  ret i1 %failed
}
"#;

/// `format!`'s result: the sink's buffer, length and capacity as this build's
/// `String`, and the sink's own block back to the allocator. The buffer outlives
/// the sink — it is what the `String` owns from here.
const FMT_TAKE_STRING: &str = r#"define internal { ptr, i64, i64 } @busty_fmt_take_string(ptr %f) {
entry:
  %h = load i64, ptr %f
  %sink = inttoptr i64 %h to ptr
  %bufp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 1
  %buf = load ptr, ptr %bufp
  %lenp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 2
  %len = load i64, ptr %lenp
  %capp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 3
  %cap = load i64, ptr %capp
  call void @free(ptr %sink)
  %r1 = insertvalue { ptr, i64, i64 } undef, ptr %buf, 0
  %r2 = insertvalue { ptr, i64, i64 } %r1, i64 %len, 1
  %r3 = insertvalue { ptr, i64, i64 } %r2, i64 %cap, 2
  ret { ptr, i64, i64 } %r3
}
"#;

const FMT_TAKE: &str = r#"define internal i64 @busty_fmt_take(ptr %f) {
entry:
  %h = load i64, ptr %f
  ret i64 %h
}
"#;

const FMT_FLUSH: &str = r#"define internal void @busty_fmt_flush(ptr %f) {
entry:
  %h = load i64, ptr %f
  %sink = inttoptr i64 %h to ptr
  %kindp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 0
  %kind = load i64, ptr %kindp
  %lenp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 2
  %len = load i64, ptr %lenp
  %bufp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 1
  %buf = load ptr, ptr %bufp
  %isout = icmp eq i64 %kind, 1
  br i1 %isout, label %out, label %checkerr
out:
  %w1 = call i64 @write(i32 1, ptr %buf, i64 %len)
  br label %reset
checkerr:
  %iserr = icmp eq i64 %kind, 2
  br i1 %iserr, label %err, label %reset
err:
  %w2 = call i64 @write(i32 2, ptr %buf, i64 %len)
  br label %reset
reset:
  store i64 0, ptr %lenp
  ret void
}
"#;

/// The end of a one-shot sink: the bytes go out, then the sink's buffer and the
/// sink itself go back to the allocator. `free(null)` is a no-op, so a sink whose
/// buffer never grew is freed once.
const FMT_CLOSE: &str = r#"define internal void @busty_fmt_close(ptr %f) {
entry:
  call void @busty_fmt_flush(ptr %f)
  %h = load i64, ptr %f
  %sink = inttoptr i64 %h to ptr
  %bufp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 1
  %buf = load ptr, ptr %bufp
  call void @free(ptr %buf)
  call void @free(ptr %sink)
  ret void
}
"#;

const FMT_APPEND: &str = r#"define internal void @busty_fmt_append(ptr %f, { ptr, i64 } %s) {
entry:
  %data = extractvalue { ptr, i64 } %s, 0
  %len = extractvalue { ptr, i64 } %s, 1
  call void @busty_fmt_append_raw(ptr %f, ptr %data, i64 %len)
  ret void
}
"#;

const FMT_WRITE_INT: &str = r#"define internal void @busty_fmt_write_int(ptr %f, i64 %v) {
entry:
  %buf = alloca [32 x i8]
  %bufp = getelementptr inbounds [32 x i8], ptr %buf, i64 0, i64 0
  %n = call i32 (ptr, i64, ptr, ...) @snprintf(ptr %bufp, i64 32, ptr @.fmt.ld, i64 %v)
  %n64 = sext i32 %n to i64
  call void @busty_fmt_append_raw(ptr %f, ptr %bufp, i64 %n64)
  ret void
}
"#;

const FMT_WRITE_UINT: &str = r#"define internal void @busty_fmt_write_uint(ptr %f, i64 %v) {
entry:
  %buf = alloca [32 x i8]
  %bufp = getelementptr inbounds [32 x i8], ptr %buf, i64 0, i64 0
  %n = call i32 (ptr, i64, ptr, ...) @snprintf(ptr %bufp, i64 32, ptr @.fmt.lu, i64 %v)
  %n64 = sext i32 %n to i64
  call void @busty_fmt_append_raw(ptr %f, ptr %bufp, i64 %n64)
  ret void
}
"#;

/// One 128-bit integer in decimal: the digits are peeled off the end with a
/// 128-bit remainder and written backwards into a stack buffer, because `printf`
/// has no 128-bit integer to pass through its varargs. The 128-bit divide is
/// LLVM's `udiv.i128`, which the backend turns into libgcc's `__udivti3`.
/// A raw pointer as `{:?}` writes it: `0x` then the address in lowercase
/// hex with no leading zeros (a null pointer is `0x0`). The nibbles are
/// peeled off the end and written backwards, like the 128-bit decimal
/// routine below, always emitting at least one digit.
const FMT_WRITE_PTR: &str = r#"define internal void @busty_fmt_write_ptr(ptr %f, ptr %v) {
entry:
  call void @busty_fmt_append_raw(ptr %f, ptr @.fmt.ox, i64 2)
  %addr = ptrtoint ptr %v to i64
  %buf = alloca [18 x i8]
  %end = getelementptr inbounds [18 x i8], ptr %buf, i64 0, i64 18
  %p = alloca ptr
  store ptr %end, ptr %p
  br label %head
head:
  %v1 = phi i64 [ %addr, %entry ], [ %q, %head ]
  %pv = load ptr, ptr %p
  %nib = and i64 %v1, 15
  %isdig = icmp ult i64 %nib, 10
  %digit = select i1 %isdig, i64 %nib, i64 %nib
  %addv = select i1 %isdig, i64 48, i64 87
  %add = add i64 %digit, %addv
  %digitc = trunc i64 %add to i8
  %next = getelementptr inbounds i8, ptr %pv, i64 -1
  store i8 %digitc, ptr %next
  store ptr %next, ptr %p
  %q = lshr i64 %v1, 4
  %zero = icmp eq i64 %q, 0
  br i1 %zero, label %emit, label %head
emit:
  %start = load ptr, ptr %p
  %starti = ptrtoint ptr %start to i64
  %endi = ptrtoint ptr %end to i64
  %len = sub i64 %endi, %starti
  call void @busty_fmt_append_raw(ptr %f, ptr %start, i64 %len)
  ret void
}
"#;

const FMT_WRITE_UINT128: &str = r#"define internal void @busty_fmt_write_uint128(ptr %f, i128 %v) {
entry:
  %buf = alloca [40 x i8]
  %end = getelementptr inbounds [40 x i8], ptr %buf, i64 0, i64 40
  %p = alloca ptr
  store ptr %end, ptr %p
  br label %head
head:
  %v1 = phi i128 [ %v, %entry ], [ %q, %head ]
  %pv = load ptr, ptr %p
  %ten = urem i128 %v1, 10
  %digit = trunc i128 %ten to i8
  %digitc = add i8 %digit, 48
  %next = getelementptr inbounds i8, ptr %pv, i64 -1
  store i8 %digitc, ptr %next
  store ptr %next, ptr %p
  %q = udiv i128 %v1, 10
  %zero = icmp eq i128 %q, 0
  br i1 %zero, label %emit, label %head
emit:
  %start = load ptr, ptr %p
  %starti = ptrtoint ptr %start to i64
  %endi = ptrtoint ptr %end to i64
  %len = sub i64 %endi, %starti
  call void @busty_fmt_append_raw(ptr %f, ptr %start, i64 %len)
  ret void
}
"#;

/// The signed 128-bit write: a minus sign, then the magnitude. The magnitude of
/// `i128::MIN` is its own two's-complement pattern, so `0 - v` is exact there too.
const FMT_WRITE_INT128: &str = r#"define internal void @busty_fmt_write_int128(ptr %f, i128 %v) {
entry:
  %neg = icmp slt i128 %v, 0
  br i1 %neg, label %minus, label %plain
minus:
  call void @busty_fmt_append_raw(ptr %f, ptr @.fmt.minus, i64 1)
  %mag = sub i128 0, %v
  call void @busty_fmt_write_uint128(ptr %f, i128 %mag)
  ret void
plain:
  call void @busty_fmt_write_uint128(ptr %f, i128 %v)
  ret void
}
"#;


const FMT_WRITE_FLOAT: &str = r#"define internal void @busty_fmt_write_float(ptr %f, double %v) {
entry:
  %buf = alloca [400 x i8]
  %bufp = getelementptr inbounds [400 x i8], ptr %buf, i64 0, i64 0
  %slot = alloca double
  store double %v, ptr %slot
  %n = call i64 @busty_fmt_f64(ptr %slot, ptr %bufp)
  call void @busty_fmt_append_raw(ptr %f, ptr %bufp, i64 %n)
  ret void
}
"#;

const FMT_WRITE_FLOAT_DEBUG: &str = r#"define internal void @busty_fmt_write_float_debug(ptr %f, double %v) {
entry:
  %buf = alloca [400 x i8]
  %bufp = getelementptr inbounds [400 x i8], ptr %buf, i64 0, i64 0
  %slot = alloca double
  store double %v, ptr %slot
  %n = call i64 @busty_fmt_f64_debug(ptr %slot, ptr %bufp)
  call void @busty_fmt_append_raw(ptr %f, ptr %bufp, i64 %n)
  ret void
}
"#;

const FMT_WRITE_FLOAT32: &str = r#"define internal void @busty_fmt_write_float32(ptr %f, float %v) {
entry:
  %buf = alloca [400 x i8]
  %bufp = getelementptr inbounds [400 x i8], ptr %buf, i64 0, i64 0
  %slot = alloca float
  store float %v, ptr %slot
  %n = call i64 @busty_fmt_f32(ptr %slot, ptr %bufp)
  call void @busty_fmt_append_raw(ptr %f, ptr %bufp, i64 %n)
  ret void
}
"#;

const FMT_WRITE_FLOAT32_DEBUG: &str = r#"define internal void @busty_fmt_write_float32_debug(ptr %f, float %v) {
entry:
  %buf = alloca [400 x i8]
  %bufp = getelementptr inbounds [400 x i8], ptr %buf, i64 0, i64 0
  %slot = alloca float
  store float %v, ptr %slot
  %n = call i64 @busty_fmt_f32_debug(ptr %slot, ptr %bufp)
  call void @busty_fmt_append_raw(ptr %f, ptr %bufp, i64 %n)
  ret void
}
"#;

const FMT_WRITE_BOOL: &str = r#"define internal void @busty_fmt_write_bool(ptr %f, i1 %v) {
entry:
  br i1 %v, label %yes, label %no
yes:
  call void @busty_fmt_append_raw(ptr %f, ptr @.fmt.true, i64 4)
  br label %done
no:
  call void @busty_fmt_append_raw(ptr %f, ptr @.fmt.false, i64 5)
  br label %done
done:
  ret void
}
"#;

const FMT_WRITE_STR_DEBUG: &str = r#"define internal void @busty_fmt_write_str_debug(ptr %f, { ptr, i64 } %s) {
entry:
  %data = extractvalue { ptr, i64 } %s, 0
  %len = extractvalue { ptr, i64 } %s, 1
  %outlen = alloca i64
  %text = call ptr @busty_fmt_str_spec(ptr %data, i64 %len, ptr %outlen, ptr @.fmt.spec.str_debug)
  %n = load i64, ptr %outlen
  call void @busty_fmt_append_raw(ptr %f, ptr %text, i64 %n)
  call void @free(ptr %text)
  ret void
}
"#;

/// The spec leaves' helpers: each calls one C function that answers a heap block
/// holding the value at the placeholder's flags, appends it to the sink, and frees
/// it. The record's address arrives from the call site, which laid it from the
/// format string's own words — nothing about width, fill, radix or precision is
/// decided here.
const FMT_WRITE_I64_SPEC: &str = r#"define internal void @busty_fmt_write_i64_spec(ptr %f, i64 %v, ptr %spec) {
entry:
  %outlen = alloca i64
  %text = call ptr @busty_fmt_i64_spec(i64 %v, ptr %outlen, ptr %spec)
  %n = load i64, ptr %outlen
  call void @busty_fmt_append_raw(ptr %f, ptr %text, i64 %n)
  call void @free(ptr %text)
  ret void
}
"#;

const FMT_WRITE_U64_SPEC: &str = r#"define internal void @busty_fmt_write_u64_spec(ptr %f, i64 %v, ptr %spec) {
entry:
  %outlen = alloca i64
  %text = call ptr @busty_fmt_u64_spec(i64 %v, ptr %outlen, ptr %spec)
  %n = load i64, ptr %outlen
  call void @busty_fmt_append_raw(ptr %f, ptr %text, i64 %n)
  call void @free(ptr %text)
  ret void
}
"#;

const FMT_WRITE_F64_SPEC: &str = r#"define internal void @busty_fmt_write_f64_spec(ptr %f, double %v, ptr %spec) {
entry:
  %slot = alloca double
  store double %v, ptr %slot
  %outlen = alloca i64
  %text = call ptr @busty_fmt_f64_spec(ptr %slot, ptr %outlen, ptr %spec)
  %n = load i64, ptr %outlen
  call void @busty_fmt_append_raw(ptr %f, ptr %text, i64 %n)
  call void @free(ptr %text)
  ret void
}
"#;

const FMT_WRITE_F32_SPEC: &str = r#"define internal void @busty_fmt_write_f32_spec(ptr %f, float %v, ptr %spec) {
entry:
  %slot = alloca float
  store float %v, ptr %slot
  %outlen = alloca i64
  %text = call ptr @busty_fmt_f32_spec(ptr %slot, ptr %outlen, ptr %spec)
  %n = load i64, ptr %outlen
  call void @busty_fmt_append_raw(ptr %f, ptr %text, i64 %n)
  call void @free(ptr %text)
  ret void
}
"#;

const FMT_WRITE_STR_SPEC: &str = r#"define internal void @busty_fmt_write_str_spec(ptr %f, { ptr, i64 } %s, ptr %spec) {
entry:
  %data = extractvalue { ptr, i64 } %s, 0
  %len = extractvalue { ptr, i64 } %s, 1
  %outlen = alloca i64
  %text = call ptr @busty_fmt_str_spec(ptr %data, i64 %len, ptr %outlen, ptr %spec)
  %n = load i64, ptr %outlen
  call void @busty_fmt_append_raw(ptr %f, ptr %text, i64 %n)
  call void @free(ptr %text)
  ret void
}
"#;

const FMT_WRITE_CHAR_SPEC: &str = r#"define internal void @busty_fmt_write_char_spec(ptr %f, i32 %c, ptr %spec) {
entry:
  %outlen = alloca i64
  %text = call ptr @busty_fmt_char_spec(i32 %c, ptr %outlen, ptr %spec)
  %n = load i64, ptr %outlen
  call void @busty_fmt_append_raw(ptr %f, ptr %text, i64 %n)
  call void @free(ptr %text)
  ret void
}
"#;

const FMT_WRITE_CHAR_DEBUG: &str = r#"define internal void @busty_fmt_write_char_debug(ptr %f, i32 %c) {
entry:
  %outlen = alloca i64
  %text = call ptr @busty_fmt_char_debug(i32 %c, ptr %outlen)
  %n = load i64, ptr %outlen
  call void @busty_fmt_append_raw(ptr %f, ptr %text, i64 %n)
  call void @free(ptr %text)
  ret void
}
"#;

const FMT_WRITE_BOOL_SPEC: &str = r#"define internal void @busty_fmt_write_bool_spec(ptr %f, i1 %v, ptr %spec) {
entry:
  %iv = zext i1 %v to i32
  %outlen = alloca i64
  %text = call ptr @busty_fmt_bool_spec(i32 %iv, ptr %outlen, ptr %spec)
  %n = load i64, ptr %outlen
  call void @busty_fmt_append_raw(ptr %f, ptr %text, i64 %n)
  call void @free(ptr %text)
  ret void
}
"#;

const FMT_WRITE_STRING: &str = r#"define internal void @busty_fmt_write_string(ptr %f, i64 %handle) {
entry:
  %sink = inttoptr i64 %handle to ptr
  %lenp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 2
  %len = load i64, ptr %lenp
  %bufp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 1
  %buf = load ptr, ptr %bufp
  call void @busty_fmt_append_raw(ptr %f, ptr %buf, i64 %len)
  ret void
}
"#;

/// A `String` written the way `{:?}` writes it: the sink's own bytes, quoted and
/// escaped, which is the `str` debug form over the buffer the handle names.
const FMT_WRITE_STRING_DEBUG: &str = r#"define internal void @busty_fmt_write_string_debug(ptr %f, i64 %handle) {
entry:
  %sink = inttoptr i64 %handle to ptr
  %lenp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 2
  %len = load i64, ptr %lenp
  %bufp = getelementptr inbounds %fmt.sink, ptr %sink, i64 0, i32 1
  %buf = load ptr, ptr %bufp
  %pair = insertvalue { ptr, i64 } undef, ptr %buf, 0
  %full = insertvalue { ptr, i64 } %pair, i64 %len, 1
  call void @busty_fmt_write_str_debug(ptr %f, { ptr, i64 } %full)
  ret void
}
"#;

const FMT_EXIT: &str = r#"define internal void @busty_fmt_exit() {
entry:
  call void @busty_unwind()
  unreachable
}
"#;

/// The walk a panic makes before the process ends: every frame that registered a
/// record has its cleanup run, innermost first, and then the process exits with
/// rustc's panic status. The chain head and the guard are `linkonce_odr` because
/// every module carries them and a program must have exactly one of each —
/// `busty_unwind` has to see the head a *different* module's frame pushed.
///
/// The header of a record is the same two words in every module: the previous
/// record, then the cleanup to run for this frame. A walker typed against one
/// frame shape could not run another's cleanup, so the header is read at fixed
/// offsets — `i64 8` is the size of one pointer word on the only targets this
/// backend emits for, the host's — and the rest of the record is the frame's own
/// business.
///
/// A panic inside a cleanup — a `Drop::drop` that panics while unwinding — is
/// rustc's abort, which kills the process where it stands, and the guard makes it
/// the same signal here: the second walk aborts instead of releasing frames the
/// first one has already released. There is no `catch_unwind` to hand an unwind to,
/// so no path resumes after a panic.
// The guard is cleared where a catch lands (the catch cleanup below), not
// here: clearing it before the walk would let a destructor that panics
// during the walk re-enter the walker and re-run cleanups the first walk
// already released, instead of aborting as rustc does. A catch therefore
// owns the clear: its trampoline resets the chain and the guard before the
// longjmp, so a later panic outside any catch unwinds normally.
pub(crate) const UNWIND_RUNTIME: &str = r#"@busty_unwind_top = linkonce_odr global ptr null
@busty_unwinding = linkonce_odr global i8 0

define linkonce_odr void @busty_unwind() {
entry:
  %already = load i8, ptr @busty_unwinding
  %restarted = icmp ne i8 %already, 0
  store i8 1, ptr @busty_unwinding
  %top = load ptr, ptr @busty_unwind_top
  br i1 %restarted, label %again, label %first
first:
  br label %walk
walk:
  %record = phi ptr [ %top, %first ], [ %previous, %cleanup ]
  %last = icmp eq ptr %record, null
  br i1 %last, label %done, label %cleanup
cleanup:
  %previous = load ptr, ptr %record
  %tail = getelementptr inbounds i8, ptr %record, i64 8
  %run = load ptr, ptr %tail
  call void %run(ptr %record)
  br label %walk
done:
  call void @exit(i32 101)
  unreachable
again:
  call void @abort()
  unreachable
}
"#;

/// The place a body's run-time check reports: the label of the read-only array
/// holding `<file>:<line>:<col>`, which is the site `(block, statement)` names.
/// A statement no check guards, or a body built without them, has none.
pub(crate) fn panic_place(item: &CodegenItem<'_>, block: u32, stmt: u32) -> Option<String> {
    if item.mir.panics.is_empty() {
        return None;
    }
    let site = item.mir.panics.iter().find(|site| site.block == block && site.stmt == stmt)?;
    literal_label(item, site.place?).ok()
}

/// The frame a panic writes before its message, and the line it writes after it.
///
/// rustc 1.99's shape is `thread 'main' (<tid>) panicked at <file>:<line>:<col>:`
/// on a line of its own, then the message, then the backtrace note. The id is
/// the thread's, and the main thread's is the process id: one `getpid`. The place
/// is the caller's — a constant this module holds, because where a check sits in
/// the source is lowering's answer and nothing at run time knows it.
pub(crate) const PANIC_FRAME_RUNTIME: &str = r#"@.busty.panic.frame = private unnamed_addr constant [37 x i8] c"\0Athread 'main' (%d) panicked at %s:\0A\00"
@.busty.panic.note = private unnamed_addr constant [80 x i8] c"\0Anote: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\0A\00"

define linkonce_odr void @busty_panic_frame(ptr %at) {
entry:
  %err = load ptr, ptr @stderr
  %pid = call i32 @getpid()
  %fmt = getelementptr inbounds [37 x i8], ptr @.busty.panic.frame, i64 0, i64 0
  %placed = call i32 (ptr, ...) @fprintf(ptr %err, ptr %fmt, i32 %pid, ptr %at)
  ret void
}

define linkonce_odr void @busty_panic_note() {
entry:
  %err = load ptr, ptr @stderr
  %note = getelementptr inbounds [80 x i8], ptr @.busty.panic.note, i64 0, i64 0
  %written = call i32 @fputs(ptr noundef %note, ptr noundef %err)
  ret void
}
"#;

/// The cleanup a `catch_unwind` checkpoint's record carries. The walker runs
/// it like any frame cleanup when a panic unwinds through the record: it
/// resets the chain to the record's predecessor (every frame between the
/// panic and the catch has already run its own cleanup, and the catch's own
/// frame keeps its record for later), then longjmps back to the guarded
/// call, whose setjmp result branches into the caught block. A disarmed
/// record — a record still on the chain after its call returned, which the
/// normal path pops before this could run — longjmps nowhere: it returns and
/// the walk ends at the process exit below, as an ordinary unwind would.
const CATCH_RUNTIME: &str = r#"define linkonce_odr void @__busty_catch_cleanup(ptr %record) {
entry:
  %armedp = getelementptr inbounds i8, ptr %record, i64 16
  %armed = load i32, ptr %armedp
  %is_armed = icmp ne i32 %armed, 0
  br i1 %is_armed, label %jump, label %spared
jump:
  %prev = load ptr, ptr %record
  store ptr %prev, ptr @busty_unwind_top
  store i8 0, ptr @busty_unwinding
  call void @busty_catch_longjmp(ptr noundef %record)
  unreachable
spared:
  ret void
}
"#;

/// The panic a failed run-time check reports, in rustc's words, written to stderr
/// and ending the process with rustc's panic status (101). The location rustc
/// prints before the message (`at src/main.rs:2:13`) is not here: MIR carries no
/// spans in this build, and `compiler/corpus/README.md` names that difference
/// rather than inventing a line number.
/// Which run-time checks this body's statements can fail, in the one spelling the
/// panic helpers and the text writer share: `index` for a bounds check, `capacity`
/// for a growth, `start`/`end`/`order` for a subslice, `div`/`rem` and their
/// overflow forms for an integer method.
pub(crate) fn panic_kinds(item: &CodegenItem<'_>) -> Vec<&'static str> {
    let mut panics: Vec<&'static str> = Vec::new();
    for block in &item.mir.blocks {
        for statement in &block.statements {
            match statement {
                Statement::Assign(_, Rvalue::Index { .. })
                | Statement::Assign(_, Rvalue::ElementRef { .. })
                | Statement::Assign(_, Rvalue::ElementLen { .. })
                | Statement::Assign(_, Rvalue::Remove { .. })
                | Statement::StoreIndex { .. }
                | Statement::Swap { .. } => panics.push("index"),
                // `insert` is both: the bound is an index check and the growth
                // is a capacity one. It is its own arm because a pattern that
                // shares an arm stops at the first arm it matches, and the index
                // arm is above the capacity one.
                Statement::Insert { .. } => {
                    panics.push("index");
                    panics.push("capacity");
                }
                // `s.insert(at, c)` checks the offset twice: no further than the
                // length, and on a character boundary. Both are rustc's one
                // `assert!(self.is_char_boundary(idx))`.
                Statement::Assign(_, Rvalue::StrInsert { .. }) => {
                    panics.push("insert");
                    panics.push("capacity");
                }
                // `s.remove(at)`: an offset past the end and one inside a scalar
                // are rustc's two run-time refusals, and the char-boundary
                // message is the one `insert` already prints.
                Statement::Assign(_, Rvalue::StrRemove { .. }) => {
                    panics.push("insert");
                    panics.push("remove_end");
                }
                // `s.truncate(n)` asks one question at run time — whether `n` is a
                // character boundary — with rustc's own assertion text.
                Statement::Assign(_, Rvalue::StrTruncate { .. }) => panics.push("truncate_len"),
                // `s.replace_range(..)`: `slice::range` names the end it met out of
                // range or out of order, and the two assertions after it name the
                // end that is not a character boundary.
                Statement::Assign(_, Rvalue::StrReplaceRange { .. }) => {
                    panics.push("start");
                    panics.push("end");
                    panics.push("order");
                    panics.push("replace_start");
                    panics.push("replace_end");
                }
                Statement::Assign(_, Rvalue::SliceRange { .. }) => {
                    panics.push("start");
                    panics.push("end");
                    panics.push("order");
                }
                Statement::Assign(_, Rvalue::VecWithCapacity { .. })
                | Statement::Assign(_, Rvalue::StrRepeat { .. })
                | Statement::Assign(_, Rvalue::StringWithCapacity(_))
                | Statement::Push { .. }
                | Statement::Reserve { .. }
                // `extend` grows the buffer one element at a time, and the byte count
                // it asks for is checked for `isize::MAX` exactly as a `push`'s is: a
                // body whose only vector statement is an `extend` reaches
                // `busty_panic_capacity` too, and a module that left the helper out did
                // not link.
                | Statement::VecExtend { .. } => {
                    panics.push("capacity");
                }
                Statement::Assign(_, Rvalue::IntMethod { op, value, .. }) => {
                    int_method_panics(&mut panics, item, *op, value);
                }
                // A plain `/` or `%` on an integer checks its divisor, so the
                // module that divides carries the same panic an integer method's
                // division does. `MIN / -1` wraps here rather than panicking, so
                // only the zero-divisor helper is named.
                Statement::Assign(_, Rvalue::Binary(op @ (BinOp::Div | BinOp::Rem), left, _))
                    if matches!(operand_ty(item, left), Some(Ty::Int(_))) =>
                {
                    panics.push(if *op == BinOp::Rem { "rem" } else { "div" });
                }
                // `c.encode_utf8(dst)` asks the buffer's length against the
                // scalar's own width: a buffer shorter than the encoding is
                // rustc's panic, not a write past the end.
                Statement::Assign(
                    _,
                    Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::CharEncodeUtf8), .. },
                ) => panics.push("encode"),
                _ => {}
            }
        }
    }
    panics.sort_unstable();
    panics.dedup();
    panics
}

pub(crate) fn panic_helper(kind: &str) -> String {
    // A capacity this build cannot represent is rustc's `capacity overflow` panic
    // and its exit status, with no count to print. `encode_utf8` on a buffer too
    // short is the same shape: a fixed message and no value worth printing.
    if kind == "capacity"
        || kind == "encode"
        || kind == "insert"
        || kind == "remove_end"
        || kind == "truncate_len"
        || kind == "replace_start"
        || kind == "replace_end"
    {
        let message = match kind {
            "capacity" => "capacity overflow",
            "insert" => "assertion failed: self.is_char_boundary(idx)",
            "remove_end" => "cannot remove a char from the end of a string",
            // `String::truncate`'s one assertion, in rustc's own words: the
            // argument is called `new_len` there, not `idx`.
            "truncate_len" => "assertion failed: self.is_char_boundary(new_len)",
            "replace_start" => "start of range should be a character boundary",
            "replace_end" => "end of range should be a character boundary",
            _ => "encode_utf8: buffer too small",
        };
        let symbol = match kind {
            "capacity" => "busty_panic_capacity",
            "insert" => "busty_panic_insert",
            "remove_end" => "busty_panic_remove_end",
            "truncate_len" => "busty_panic_truncate",
            "replace_start" => "busty_panic_replace_start",
            "replace_end" => "busty_panic_replace_end",
            _ => "busty_panic_encode",
        };
        let escaped = escape_c_string(message);
        let bytes = message.len() + 1;
        return format!(
            "@.busty.{symbol} = private unnamed_addr constant [{bytes} x i8] c\"{escaped}\"\n\
             define internal void @{symbol}(ptr %at) {{\n  \
             call void @busty_panic_frame(ptr %at)\n  \
             %err = load ptr, ptr @stderr\n  \
             %fmt = getelementptr inbounds [{bytes} x i8], ptr @.busty.{symbol}, i64 0, i64 0\n  \
             %printed = call i32 (ptr, ...) @fprintf(ptr %err, ptr %fmt)\n  \
             call void @busty_panic_note()\n  \
             call void @busty_unwind()\n  \
             unreachable\n\
             }}\n"
        );
    }
    // A `clamp` bound wider than 64 bits cannot go through `printf`'s varargs, so
    // the message is written in pieces and the bounds are printed by the decimal
    // routine below. `signed` is an argument rather than a second function: a module
    // can hold a signed and an unsigned wide clamp at once, and one definition is
    // what keeps that a single helper.
    if kind == "clamp_wide" {
        let piece = |name: &str, text: &str| {
            format!(
                "@{name} = private unnamed_addr constant [{} x i8] c\"{}\"\n",
                text.len() + 1,
                escape_c_string(text)
            )
        };
        let mut out = String::new();
        out.push_str(&piece(".busty.clamp_wide.head", "min > max. min = "));
        out.push_str(&piece(".busty.clamp_wide.mid", ", max = "));
        out.push_str(&piece(".busty.clamp_wide.minus", "-"));
        out.push_str(
            r#"define internal void @busty_panic_put_bytes(ptr %text) {
entry:
  %err = load ptr, ptr @stderr
  %written = call i32 @fputs(ptr noundef %text, ptr noundef %err)
  ret void
}

define internal void @busty_panic_put_uint128(i128 %v) {
entry:
  %buf = alloca [41 x i8]
  %end = getelementptr inbounds [41 x i8], ptr %buf, i64 0, i64 40
  store i8 0, ptr %end
  %p = alloca ptr
  store ptr %end, ptr %p
  br label %head
head:
  %v1 = phi i128 [ %v, %entry ], [ %q, %head ]
  %pv = load ptr, ptr %p
  %ten = urem i128 %v1, 10
  %digit = trunc i128 %ten to i8
  %digitc = add i8 %digit, 48
  %next = getelementptr inbounds i8, ptr %pv, i64 -1
  store i8 %digitc, ptr %next
  store ptr %next, ptr %p
  %q = udiv i128 %v1, 10
  %zero = icmp eq i128 %q, 0
  br i1 %zero, label %emit, label %head
emit:
  %start = load ptr, ptr %p
  call void @busty_panic_put_bytes(ptr %start)
  ret void
}

define internal void @busty_panic_put_int128(i128 %v) {
entry:
  %neg = icmp slt i128 %v, 0
  br i1 %neg, label %minus, label %plain
minus:
  call void @busty_panic_put_bytes(ptr @.busty.clamp_wide.minus)
  %mag = sub i128 0, %v
  call void @busty_panic_put_uint128(i128 %mag)
  ret void
plain:
  call void @busty_panic_put_uint128(i128 %v)
  ret void
}

define internal void @busty_panic_clamp_wide(i1 %signed, i128 %min, i128 %max, ptr %at) {
entry:
  call void @busty_panic_frame(ptr %at)
  call void @busty_panic_put_bytes(ptr @.busty.clamp_wide.head)
  br i1 %signed, label %smin, label %umin
smin:
  call void @busty_panic_put_int128(i128 %min)
  br label %mid
umin:
  call void @busty_panic_put_uint128(i128 %min)
  br label %mid
mid:
  call void @busty_panic_put_bytes(ptr @.busty.clamp_wide.mid)
  br i1 %signed, label %smax, label %umax
smax:
  call void @busty_panic_put_int128(i128 %max)
  br label %tail
umax:
  call void @busty_panic_put_uint128(i128 %max)
  br label %tail
tail:
  call void @busty_panic_note()
  call void @busty_unwind()
  unreachable
}
"#,
        );
        return out;
    }
    let (symbol, message) = match kind {
        "index" => ("busty_panic_index", "index out of bounds: the len is %lu but the index is %lu"),
        "div" => ("busty_panic_div", "attempt to divide by zero"),
        "rem" => ("busty_panic_rem", "attempt to calculate the remainder with a divisor of zero"),
        "div_overflow" => ("busty_panic_div_overflow", "attempt to divide with overflow"),
        "rem_overflow" => ("busty_panic_rem_overflow", "attempt to calculate the remainder with overflow"),
        "clamp" => ("busty_panic_clamp", "min > max. min = %ld, max = %ld"),
        "clamp_unsigned" => ("busty_panic_clamp_unsigned", "min > max. min = %lu, max = %lu"),
        "start" => ("busty_panic_slice_start", "range start index %lu out of range for slice of length %lu"),
        "end" => ("busty_panic_slice_end", "range end index %lu out of range for slice of length %lu"),
        _ => ("busty_panic_slice_order", "slice index starts at %lu but ends at %lu"),
    };
    let escaped = escape_c_string(message);
    let bytes = message.len() + 1;
    format!(
        "@.busty.{symbol} = private unnamed_addr constant [{bytes} x i8] c\"{escaped}\"\n\
         define internal void @{symbol}(i64 %first, i64 %second, ptr %at) {{\n  \
         call void @busty_panic_frame(ptr %at)\n  \
         %err = load ptr, ptr @stderr\n  \
         %fmt = getelementptr inbounds [{bytes} x i8], ptr @.busty.{symbol}, i64 0, i64 0\n  \
         %printed = call i32 (ptr, ...) @fprintf(ptr %err, ptr %fmt, i64 %first, i64 %second)\n  \
         call void @busty_panic_note()\n  \
         call void @busty_unwind()\n  \
         unreachable\n\
         }}\n"
    )
}

/// One string as an LLVM `c"..."` body: bytes only, so a literal with a quote, a
/// backslash or a non-ASCII character is escaped instead of ending the constant.
/// The terminator is part of the body, because a message printed with `%s` reads
/// to it.
fn escape_c_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 1);
    for byte in text.as_bytes() {
        match byte {
            b'"' => out.push_str("\\22"),
            b'\\' => out.push_str("\\\\"),
            0x20..=0x7e => out.push(*byte as char),
            other => out.push_str(&format!("\\{other:02X}")),
        }
    }
    out.push_str("\\00");
    out
}

#[cfg(test)]
#[cfg(test)]
mod close_tests {
    use super::*;

    /// A print's sink is one call's, so the module has to release it: without a
    /// `busty_fmt_close` every `println!` left a 32-byte block (and its buffer)
    /// to the allocator, which no output can show and no corpus case can see.
    #[test]
    fn a_print_module_emits_the_close_that_releases_its_sink() {
        let text = fmt_runtime(&[Intrinsic::Open, Intrinsic::Close], false);
        assert!(text.contains("define internal void @busty_fmt_close(ptr %f)"), "{text}");
        assert!(
            text.contains("define internal void @busty_fmt_flush(ptr %f)"),
            "close calls the flush, so the flush must be emitted with it: {text}"
        );
        let close = &text[text.find("@busty_fmt_close").expect("a close")..];
        let flush_at = close.find("call void @busty_fmt_flush").expect("close flushes");
        let free_at = close.find("call void @free").expect("close frees");
        assert!(flush_at < free_at, "a sink is written out before it is released");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use busty_mir::{BasicBlock, Local};
    use busty_store::{FnSig, IntTy};

    /// The undeclared-symbol census: a call to a symbol the module never named is
    /// what the two backends disagree about, so it is found here rather than in
    /// the LLVM lane. The red arm is the `@getcwd` case that took a lane round to
    /// find: the same module with the declaration put back is clean.
    #[test]
    fn a_module_that_calls_a_symbol_it_never_declares_is_found() {
        let red = "declare ptr @malloc(i64 noundef)\ndefine ptr @f() {\nentry:\n  %a = call ptr @getcwd(ptr null, i64 4096)\n  ret ptr %a\n}\n";
        assert_eq!(undeclared_symbols(red), vec!["@getcwd".to_owned()]);
        let green = "declare ptr @malloc(i64 noundef)\ndeclare ptr @getcwd(ptr noundef, i64 noundef)\ndefine ptr @f() {\nentry:\n  %a = call ptr @getcwd(ptr null, i64 4096)\n  ret ptr %a\n}\n";
        assert!(undeclared_symbols(green).is_empty(), "{:?}", undeclared_symbols(green));
        // A `@` inside a string constant is bytes, not a symbol, and a global's
        // own definition counts as naming it.
        let quoted = "@.s = private unnamed_addr constant [3 x i8] c\"a@b\"\n@argc = global i32 0\ndefine i32 @g() {\nentry:\n  %n = load i32, ptr @argc\n  ret i32 %n\n}\n";
        assert!(undeclared_symbols(quoted).is_empty(), "{:?}", undeclared_symbols(quoted));
    }

    /// A vector of `i64` filled by one `push` and freed at the end of the body:
    /// the three statements a `Vec`'s whole life lowers to.
    fn vec_mir() -> MirBody {
        let elem = ElemTy::Int(IntTy::I64);
        let mut mir = MirBody {
            owner: 0,
            ret: Ty::Unit,
            locals: vec![Ty::Vec { elem }, Ty::Int(IntTy::Usize)],
            params: 0,
            blocks: Vec::new(),
            literals: Vec::new(),
            consts: Vec::new(),
            globals: Vec::new(),
            unwind: Vec::new(),
            panics: Vec::new(),
        };
        let mut block = BasicBlock::default();
        block.statements.push(Statement::Assign(Local(0), Rvalue::VecNew { elem }));
        block.statements.push(Statement::Push {
            base: Place { local: Local(0), projections: Vec::new() },
            value: Operand::Int(7, Ty::Int(IntTy::I64)),
        });
        // The release's cursor: the first element still the vector's, which a
        // release this test does not interrupt leaves at 0.
        block.statements.push(Statement::Assign(Local(1), Rvalue::Use(Operand::Int(0, Ty::Int(IntTy::Usize)))));
        block.statements.push(Statement::DropVec {
            base: Place { local: Local(0), projections: Vec::new() },
            from: Local(1),
        });
        block.terminator = Some(Terminator::Return(None));
        mir.blocks.push(block);
        mir
    }

    fn item_of<'a>(mir: &'a MirBody, sigs: &'a busty_resolve::Table<FnSig>) -> CodegenItem<'a> {
        CodegenItem {
            def: 0,
            def_name: "test",
            symbol: "main",
            mir,
            instances: &[],
            sigs,
            layouts: empty_layouts(),
            closures: &[],
            pointees: &[],
            fn_ptrs: &[],
            vtables: &[], dyn_args: &[],
            tuples: &[],
            prefix: "busty_",
            intrinsics: empty_strings(),
            builtin: empty_builtins(),
            drops: empty_drops(),
            externs: empty_strings(), c_abi: empty_c_abi(),
            globals: &[],
            instance_args: empty_instance_args(),
            type_names: empty_type_names(),
        }
    }

    /// The growth a `Vec` gets is `std`'s: the smallest non-zero capacity for the
    /// element's size, then double. For an eight-byte element that is four, which
    /// is the number this module has to carry, and the free at the end is the
    /// buffer's only way back to the allocator.
    #[test]
    fn a_vector_declares_the_allocator_grows_by_doubling_and_frees() {
        let backend = backend();
        let mir = vec_mir();
        let text = backend.module_text(&item_of(&mir, empty_sigs())).expect("a module");
        assert!(text.contains("declare ptr @malloc(i64 noundef)"), "{text}");
        assert!(text.contains("declare ptr @realloc(ptr noundef, i64 noundef)"), "{text}");
        assert!(text.contains("declare void @free(ptr noundef)"), "{text}");
        assert!(text.contains("call ptr @realloc(ptr noundef"), "{text}");
        assert!(text.contains("call void @free(ptr noundef"), "{text}");
        // Four elements for an eight-byte element: the `MIN_NON_ZERO_CAP` `std`
        // picks, written as the `select` the growth goes through.
        assert!(text.contains(", i64 4, i64 %"), "the smallest non-zero capacity is four here: {text}");
        assert!(text.contains("shl i64 %"), "the growth doubles the capacity: {text}");
        // The element's eight bytes are the allocation's unit: `4 * 8`.
        assert!(text.contains("mul i64 %"), "{text}");
    }

    /// An integer division carries the check rustc's does, in the module text: the
    /// divisor is compared against zero and the failing path calls the panicking
    /// helper, so the `sdiv`/`srem` below it never sees a zero. A bare instruction
    /// is what a zero divisor traps on — `ud2` when the zero is provable and
    /// `SIGFPE` when it is not — where rustc prints a frame and exits 101.
    #[test]
    fn an_integer_division_guards_its_divisor() {
        let backend = backend();
        let i64_ty = Ty::Int(IntTy::I64);
        for (op, helper, step) in [
            (BinOp::Div, "busty_panic_div", "sdiv"),
            (BinOp::Rem, "busty_panic_rem", "srem"),
        ] {
            let mut mir = MirBody {
                owner: 0,
                ret: i64_ty,
                locals: vec![i64_ty, i64_ty, i64_ty],
                params: 2,
                blocks: Vec::new(),
                literals: Vec::new(),
                consts: Vec::new(),
                globals: Vec::new(),
                unwind: Vec::new(),
                panics: Vec::new(),
            };
            let mut block = BasicBlock::default();
            block
                .statements
                .push(Statement::Assign(Local(2), Rvalue::Binary(op, Operand::Copy(Local(0)), Operand::Copy(Local(1)))));
            block.terminator = Some(Terminator::Return(Some(Operand::Copy(Local(2)))));
            mir.blocks.push(block);
            let text = backend.module_text(&item_of(&mir, empty_sigs())).expect("a module");
            assert!(
                text.contains(&format!("call void @{helper}(i64 0, i64 0, ptr ")),
                "{op:?} calls the panicking helper, with the place the frame names: {text}"
            );
            assert!(
                text.contains(&format!("define internal void @{helper}(")),
                "{op:?} defines the helper it calls: {text}"
            );
            assert!(text.contains("icmp eq i64 %"), "{op:?} compares the divisor against zero: {text}");
            assert!(text.contains(&format!(" {step} i64 %")), "{op:?} still divides: {text}");
        }
    }

    /// `slice::from_raw_parts` is the pointer's own value beside the length, so the
    /// address the slice carries is the one the program passed. The local holding
    /// the pointer is a slot like any other: reading *it* — the slot's address —
    /// rather than the pointer it holds would build a slice over the stack word
    /// that held the pointer, print that word's bytes and raise nothing. This is
    /// the one shape in the lowering that can be wrong without a diagnostic, so it
    /// is pinned: the data word is a `load`, and no `getelementptr` over the
    /// pointer's slot reaches the pair.
    #[test]
    fn from_raw_parts_loads_the_pointer_rather_than_its_slot() {
        let backend = backend();
        let byte = ElemTy::Int(IntTy::U8);
        let mut mir = MirBody {
            owner: 0,
            ret: Ty::Unit,
            locals: vec![Ty::Slice { elem: byte, mutable: false, raw: false }, Ty::RawPtr { elem: byte, mutable: false }, Ty::Int(IntTy::Usize)],
            params: 1,
            blocks: Vec::new(),
            literals: Vec::new(),
            consts: Vec::new(),
            globals: Vec::new(),
            unwind: Vec::new(),
            panics: Vec::new(),
        };
        let mut block = BasicBlock::default();
        block.statements.push(Statement::Assign(
            Local(0),
            Rvalue::Call {
                callee: Callee::Intrinsic(Intrinsic::SliceFromRawParts),
                args: vec![Operand::Copy(Local(1)), Operand::Copy(Local(2))],
            },
        ));
        block.terminator = Some(Terminator::Return(None));
        mir.blocks.push(block);
        let text = backend.module_text(&item_of(&mir, empty_sigs())).expect("a module");
        let load = text
            .lines()
            .find(|line| line.contains("load ptr, ptr %l1"))
            .expect("the pointer is read out of its slot");
        let loaded = load.split(" = ").next().expect("a named load").trim();
        assert_eq!(text.matches("insertvalue { ptr, i64 }").count(), 2, "one pair, built word by word: {text}");
        assert!(
            text.contains(&format!("insertvalue {{ ptr, i64 }} undef, ptr {loaded}, 0")),
            "the pair's data word is the pointer the load read, not another value: {text}"
        );
        assert!(text.contains("= insertvalue { ptr, i64 } %"), "the length fills the second word: {text}");
        assert!(text.contains("store { ptr, i64 } %"), "the pair is the destination: {text}");
        assert!(
            !text.contains("ptr %l1, i64 0") && !text.contains("ptr %l1, i32 0"),
            "the pointer's slot is never addressed: that address is a different object: {text}"
        );
    }

    /// A vector parameter arrives holding its buffer, so the prologue's empty
    /// initialiser must not reach it — the first version of this zeroed every
    /// vector local, parameters included, and a callee read an empty vector.
    #[test]
    fn a_vector_parameter_keeps_the_buffer_it_was_passed() {
        let backend = backend();
        let elem = ElemTy::Int(IntTy::I64);
        let mut mir = vec_mir();
        mir.locals = vec![Ty::Vec { elem }, Ty::Vec { elem }];
        mir.params = 1;
        mir.blocks[0].statements.clear();
        mir.blocks[0].terminator = Some(Terminator::Return(None));
        let text = backend.module_text(&item_of(&mir, empty_sigs())).expect("a module");
        assert!(text.contains("store { ptr, i64, i64 } %p0, ptr %l0"), "{text}");
        assert!(!text.contains("store { ptr, i64, i64 } zeroinitializer, ptr %l0"), "{text}");
        assert!(text.contains("store { ptr, i64, i64 } zeroinitializer, ptr %l1"), "the local after it still starts empty: {text}");
    }

    /// A large literal of constants is one byte global and one copy, not a
    /// store per element — and the temporaries its tuple elements were built
    /// in go dead with it, so their building statements are not emitted
    /// either. The module text stays the size of the table's bytes, not of
    /// the table's element count.
    #[test]
    fn a_large_constant_array_is_one_global_and_one_copy() {
        let backend = backend();
        let byte = ElemTy::Int(IntTy::U8);
        let pair = ElemTy::Tuple(0);
        let mut locals = vec![
            Ty::Array { elem: byte, len: 20 },
            Ty::Array { elem: pair, len: 20 },
        ];
        for _ in 0..20 {
            locals.push(Ty::Tuple(0));
        }
        let mut mir = MirBody {
            owner: 0,
            ret: Ty::Unit,
            locals,
            params: 0,
            blocks: Vec::new(),
            literals: Vec::new(),
            consts: Vec::new(),
            globals: Vec::new(),
            unwind: Vec::new(),
            panics: Vec::new(),
        };
        let mut block = BasicBlock::default();
        block.statements.push(Statement::Assign(
            Local(0),
            Rvalue::ArrayLiteral((0..20).map(|i| Operand::Int(i, Ty::Int(IntTy::U8))).collect()),
        ));
        for i in 0..20 {
            block.statements.push(Statement::Assign(
                Local(2 + i as u32),
                Rvalue::Aggregate {
                    variant: None,
                    fields: vec![
                        Operand::Int(1000 + i, Ty::Int(IntTy::U64)),
                        Operand::Int(2000 + i, Ty::Int(IntTy::U64)),
                    ],
                },
            ));
        }
        block.statements.push(Statement::Assign(
            Local(1),
            Rvalue::ArrayLiteral((0..20).map(|i| Operand::Copy(Local(2 + i as u32))).collect()),
        ));
        block.terminator = Some(Terminator::Return(None));
        mir.blocks.push(block);
        let tuples: Vec<Box<[Ty]>> = vec![Box::new([Ty::Int(IntTy::U64), Ty::Int(IntTy::U64)])];
        let mut item = item_of(&mir, empty_sigs());
        item.tuples = &tuples;
        let text = backend.module_text(&item).expect("a module");
        assert!(text.contains("@.constarr.0 = private unnamed_addr constant [20 x i8] c\""), "{text}");
        assert!(text.contains("@.constarr.1 = private unnamed_addr constant [320 x i8] c\""), "{text}");
        assert!(text.contains("call void @llvm.memcpy.p0.p0.i64(ptr %"), "{text}");
        assert!(!text.contains("store i8"), "no per-element stores remain: {text}");
        assert!(!text.contains("insertvalue"), "the tuple temporaries' building statements are dead: {text}");
        let object = crate::native::build_object(&text).expect("the module lowers");
        assert!(!object.is_empty());
    }

    #[test]
    fn a_second_context_is_refused_while_one_is_live() {
        let pool = ContextPool::default();
        {
            let _guard = pool.acquire().expect("first context");
            assert!(pool.acquire().is_none(), "two live contexts is the batch shape, not the feed's");
        }
        assert!(pool.acquire().is_some(), "the context is taken again after disposal");
    }

    fn backend() -> LlvmBackend {
        LlvmBackend {
            assembler: Some(Err("test".to_owned())),
            #[cfg(feature = "llvm")]
            inproc: None,
            #[cfg(feature = "llvm")]
            helper: None,
            pool: ContextPool::default(),
            opt_level: 0,
            triple: "x86_64-unknown-linux-gnu".to_owned(),
            prefix: "hello".to_owned(),
        }
    }

    /// A body that prints one literal: one block, one `printf`, one return.
    fn hello_mir() -> MirBody {
        let mut mir = MirBody {
            owner: 0,
            ret: Ty::Unit,
            locals: vec![Ty::Unit],
            params: 0,
            blocks: Vec::new(),
            literals: vec![busty_mir::Literal::text("hello\n")],
            consts: Vec::new(),
            globals: Vec::new(),
            unwind: Vec::new(),
            panics: Vec::new(),
        };
        let mut block = BasicBlock::default();
        block.statements.push(Statement::Assign(
            Local(0),
            Rvalue::Call { callee: Callee::Println(0), args: Vec::new() },
        ));
        block.terminator = Some(Terminator::Return(None));
        mir.blocks.push(block);
        mir
    }

    #[test]
    fn one_item_is_one_module_with_its_literal_and_its_call() {
        let backend = backend();
        let mir = hello_mir();
        let item = CodegenItem { def: 0, def_name: "test", symbol: "main", mir: &mir, instances: &[], sigs: empty_sigs(), layouts: empty_layouts(), closures: &[], pointees: &[], fn_ptrs: &[], vtables: &[], dyn_args: &[], globals: &[], tuples: &[], prefix: "busty_", intrinsics: empty_strings(), builtin: empty_builtins(), drops: empty_drops(), externs: empty_strings(), c_abi: empty_c_abi(), instance_args: empty_instance_args(), type_names: empty_type_names() };
        let text = backend.module_text(&item).expect("a module");
        // The label is a function of the bytes — `hello\n` and its terminator —
        // so it is the same name in every module that holds them.
        let label = busty_mir::Literal::text("hello\n").label();
        assert!(
            text.contains(&format!("@{label} = linkonce_odr unnamed_addr constant [7 x i8] c\"hello\\0A\\00\"")),
            "{text}"
        );
        assert!(text.contains("declare i32 @printf(ptr noundef, ...)"), "{text}");
        assert!(text.contains("define i32 @main(i32 noundef %busty_argc_in, ptr noundef %busty_argv_in)"), "{text}");
        assert!(text.contains("ret i32 0"), "{text}");
        assert!(!text.contains("@llvm.module.flags"), "nothing of the last item survives into the next module");
    }

    #[test]
    fn an_item_that_takes_parameters_declares_them_and_stores_them() {
        let backend = backend();
        let mut mir = hello_mir();
        mir.locals = vec![Ty::Int(IntTy::I32), Ty::Int(IntTy::I64)];
        mir.params = 2;
        mir.ret = Ty::Int(IntTy::I64);
        mir.literals.clear();
        mir.blocks[0].statements.clear();
        mir.blocks[0].terminator = Some(Terminator::Return(Some(Operand::Copy(Local(1)))));
        let item = CodegenItem { def: 3, def_name: "test", symbol: "busty_3", mir: &mir, instances: &[], sigs: empty_sigs(), layouts: empty_layouts(), closures: &[], pointees: &[], fn_ptrs: &[], vtables: &[], dyn_args: &[], globals: &[], tuples: &[], prefix: "busty_", intrinsics: empty_strings(), builtin: empty_builtins(), drops: empty_drops(), externs: empty_strings(), c_abi: empty_c_abi(), instance_args: empty_instance_args(), type_names: empty_type_names() };
        let text = backend.module_text(&item).expect("a module");
        assert!(text.contains("define i64 @busty_3(i32 noundef %p0, i64 noundef %p1)"), "{text}");
        assert!(text.contains("%l0 = alloca i32"), "{text}");
        assert!(text.contains("store i64 %p1, ptr %l1"), "{text}");
        assert!(text.contains("ret i64"), "{text}");
    }

    #[test]
    fn a_call_to_another_item_is_declared_with_its_own_signature() {
        let backend = backend();
        let mut mir = hello_mir();
        mir.locals = vec![Ty::Int(IntTy::I32), Ty::Int(IntTy::I32)];
        mir.literals.clear();
        mir.blocks[0].statements.clear();
        mir.blocks[0].statements.push(Statement::Assign(
            Local(1),
            Rvalue::Call { callee: Callee::Func(7), args: vec![Operand::Int(2, Ty::Int(IntTy::I32))] },
        ));
        mir.blocks[0].terminator = Some(Terminator::Return(None));
        let sigs: busty_resolve::Table<FnSig> = [(7u32, FnSig { unsafety: false, params: vec![Ty::Int(IntTy::I32)], ret: Ty::Int(IntTy::I32) })].into_iter().collect();
        let item = CodegenItem { def: 0, def_name: "test", symbol: "main", mir: &mir, instances: &[], sigs: &sigs, layouts: empty_layouts(), closures: &[], pointees: &[], fn_ptrs: &[], vtables: &[], dyn_args: &[], globals: &[], tuples: &[], prefix: "busty_", intrinsics: empty_strings(), builtin: empty_builtins(), drops: empty_drops(), externs: empty_strings(), c_abi: empty_c_abi(), instance_args: empty_instance_args(), type_names: empty_type_names() };
        let text = backend.module_text(&item).expect("a module");
        assert!(text.contains("declare i32 @hello_7(i32 noundef)"), "{text}");
        assert!(text.contains("call i32 @hello_7(i32 2)"), "{text}");
    }

    /// An ADT is declared in the module as the layout registration computed: a
    /// struct's members are its fields, and an enum's is its tag and every
    /// variant's payload in declaration order.
    #[test]
    fn an_adt_is_declared_as_its_layout() {
        use busty_store::{AdtLayout, VariantLayout};
        let backend = backend();
        let layouts: busty_resolve::Table<AdtLayout> = [(
            0u32,
            AdtLayout {
                has_tag: true,
                union: false,
                variants: vec![
                    VariantLayout { first: 1, fields: Vec::new(), tag: 0 },
                    VariantLayout { first: 1, fields: vec![Ty::Int(IntTy::I32), Ty::Bool], tag: 1 },
                ],
                // A payload's members follow rustc's order here, so an enum whose
                // second variant is `(i32, bool)` is declared `{ i32, i32, i1 }` —
                // the 4-byte alignment first, then the byte.
                reorder: true,
                align: 0,
                no_size: false,
            },
        )].into_iter().collect();
        let mut mir = hello_mir();
        mir.locals = vec![Ty::Adt(0)];
        mir.literals.clear();
        mir.blocks[0].statements.clear();
        mir.blocks[0].terminator = Some(Terminator::Return(None));
        let item = CodegenItem { def: 0, def_name: "test", symbol: "main", mir: &mir, instances: &[], sigs: empty_sigs(), layouts: &layouts, closures: &[], pointees: &[], fn_ptrs: &[], vtables: &[], dyn_args: &[], globals: &[], tuples: &[], prefix: "busty_", intrinsics: empty_strings(), builtin: empty_builtins(), drops: empty_drops(), externs: empty_strings(), c_abi: empty_c_abi(), instance_args: empty_instance_args(), type_names: empty_type_names() };
        let text = backend.module_text(&item).expect("a module");
        assert!(text.contains("%adt0 = type { i32, i32, i1 }"), "{text}");
        assert!(text.contains("%l0 = alloca %adt0"), "{text}");
    }

    #[test]
    fn an_adt_layout_alignment_is_carried_into_its_llvm_type() {
        use busty_store::{AdtLayout, ElemTy, IntTy, VariantLayout};
        let backend = backend();
        let layouts: busty_resolve::Table<AdtLayout> = [(
            0u32,
            AdtLayout {
                has_tag: false,
                union: false,
                variants: vec![VariantLayout {
                    first: 0,
                    fields: vec![Ty::Array { elem: ElemTy::Int(IntTy::U8), len: 24 }],
                    tag: 0,
                }],
                reorder: false,
                align: 8,
                no_size: false,
            },
        )].into_iter().collect();
        let mut mir = hello_mir();
        mir.locals = vec![Ty::Adt(0)];
        mir.literals.clear();
        mir.blocks[0].statements.clear();
        mir.blocks[0].terminator = Some(Terminator::Return(None));
        let item = CodegenItem { def: 0, def_name: "test", symbol: "main", mir: &mir, instances: &[], sigs: empty_sigs(), layouts: &layouts, closures: &[], pointees: &[], fn_ptrs: &[], vtables: &[], dyn_args: &[], globals: &[], tuples: &[], prefix: "busty_", intrinsics: empty_strings(), builtin: empty_builtins(), drops: empty_drops(), externs: empty_strings(), c_abi: empty_c_abi(), instance_args: empty_instance_args(), type_names: empty_type_names() };
        let text = backend.module_text(&item).expect("a module");
        assert!(text.contains("%adt0 = type { [24 x i8], [0 x i64] }"), "{text}");
        assert!(text.contains("%l0 = alloca %adt0"), "{text}");
    }

    /// A trait object's two words, and the table they point at. The slot a
    /// dispatch reads is the checker's zero-based method number plus the table's
    /// prologue — the fact this test exists for: reading a prologue slot for the
    /// first method calls the concrete type's `free`, its size word or its
    /// destructor instead of the method. The prologue is the dropper (slot 0, which
    /// frees the block a `Box<dyn Trait>` owns), the concrete type's size (slot 1,
    /// which a counted handle counts from) and the value's destructor without the
    /// free (slot 2, which a counted handle runs at its last strong count).
    #[test]
    fn a_dispatch_reads_a_slot_past_the_dropper_and_a_build_names_its_table() {
        let backend = backend();
        let mut mir = hello_mir();
        mir.locals = vec![Ty::Dyn { def: 5, row: busty_store::ObjectRow::of(0, false, true, Default::default()) }, Ty::Int(IntTy::I64)];
        mir.literals.clear();
        mir.blocks[0].statements.clear();
        mir.blocks[0].statements.push(Statement::Assign(
            Local(0),
            Rvalue::MakeDyn { value: Operand::Int(7, Ty::Int(IntTy::I64)), vtable: 0 },
        ));
        mir.blocks[0].statements.push(Statement::Assign(
            Local(1),
            Rvalue::Call {
                callee: Callee::Vtable { slot: 0, sig: 0 },
                args: vec![Operand::Copy(Local(0))],
            },
        ));
        let sigs: busty_resolve::Table<FnSig> = [(42, FnSig { unsafety: false, params: Vec::new(), ret: Ty::Int(IntTy::I64) }), (43, FnSig { unsafety: false, params: Vec::new(), ret: Ty::Int(IntTy::I64) })].into_iter().collect();
        let fn_ptrs = vec![FnSig { unsafety: false, params: Vec::new(), ret: Ty::Int(IntTy::I64) }];
        let vtables = vec![busty_store::VTableRow { trait_def: 5, concrete: Ty::Adt(9), methods: vec![42, 43] }];
        use busty_store::VariantLayout;
        let layouts: busty_resolve::Table<AdtLayout> = [(9, AdtLayout { has_tag: false, union: false, variants: vec![VariantLayout { first: 0, fields: vec![Ty::Int(IntTy::I64)], tag: 0 }], reorder: true, align: 0, no_size: false })].into_iter().collect();
        let drops: ByDef<DefId> = [(9, 44)].into_iter().collect();
        let item = CodegenItem {
            def: 0,
            def_name: "test",
            symbol: "main",
            mir: &mir,
            instances: &[],
            sigs: &sigs,
            layouts: &layouts,
            closures: &[],
            pointees: &[],
            fn_ptrs: &fn_ptrs,
            vtables: &vtables,
            dyn_args: &[],
            tuples: &[],
            prefix: "busty_",
            intrinsics: empty_strings(),
            builtin: empty_builtins(),
            drops: &drops,
            externs: empty_strings(), c_abi: empty_c_abi(),
            globals: &[],
            instance_args: empty_instance_args(),
            type_names: empty_type_names(),
        };
        let text = backend.module_text(&item).expect("a module");
        assert!(text.contains("%l0 = alloca { ptr, ptr }"), "a trait object is two words: {text}");
        assert!(
            text.contains("%t1 = insertvalue { ptr, ptr } %t0, ptr @busty_.vtable_0, 1"),
            "the object is built from the value and the address of a table: {text}"
        );
        assert!(
            text.contains("@busty_.vsize_0 = private constant i64 8"),
            "the table carries the concrete type's size, which a counted handle counts from: {text}"
        );
        assert!(
            text.contains(
                "@busty_.vtable_0 = private constant [5 x ptr] [ptr @busty_.vtdrop_0, ptr @busty_.vsize_0, \
ptr @busty_.vtdropval_0, ptr @busty__42, ptr @busty__43]"
            ),
            "the table holds the prologue and then the methods, in the resolver's order: {text}"
        );
        assert!(
            text.contains("getelementptr ptr, ptr %t4, i64 3"),
            "the first method is slot 3, past the prologue: {text}"
        );
        assert!(
            !text.contains("getelementptr ptr, ptr %t4, i64 0"),
            "no dispatch reads slot 0, which is the dropper: {text}"
        );
    }

    #[test]
    fn an_assembler_is_called_the_way_it_wants_to_be_called() {
        assert_eq!(flavour_of(Path::new("/usr/bin/llc")), Flavour::Llc);
        assert_eq!(flavour_of(Path::new("/usr/lib/llvm-18/bin/llc")), Flavour::Llc);
        assert_eq!(flavour_of(Path::new("/usr/bin/clang")), Flavour::Clang);
        assert_eq!(flavour_of(Path::new("/usr/bin/clang-18")), Flavour::Clang);
    }

    #[test]
    fn a_literal_that_would_end_the_constant_is_escaped() {
        assert_eq!(escape_c_string("a\"b\\c"), "a\\22b\\\\c\\00");
        assert_eq!(escape_c_string("caf\u{e9}"), "caf\\C3\\A9\\00");
        assert_eq!(escape_c_string(""), "\\00");
    }

    #[test]
    fn a_float_is_written_as_its_bit_pattern() {
        assert_eq!(float_literal(1.5, Ty::Float(busty_store::FloatTy::F64)), "1.50000000000000000e0");
        assert_eq!(float_literal(1.5, Ty::Float(busty_store::FloatTy::F32)), "0x3FF8000000000000");
    }
}

#[cfg(test)]
mod builtin_release_tests {
    use super::*;
    use busty_store::BuiltinKind;

    /// Kinds whose `owns_storage` and release register disagree today, each with the
    /// unit that closes the gap.
    ///
    /// The list can only shrink: an entry whose two answers have agreed — because the
    /// release landed — fails the test until it is removed, which is the floor's
    /// `refused_exempt` rule applied to a register.
    const KNOWN_UNRELEASED: &[(BuiltinKind, &str)] = &[];

    /// Every kind that owns storage names the arm that gives it back, and every kind
    /// that does not answers `Nothing`. The two answers are written in two crates —
    /// `busty-store`'s `owns_storage` and this file's register — so a kind added to
    /// one and forgotten in the other is a test failure that names it, and a kind
    /// added to neither is a build failure in both.
    #[test]
    fn every_builtin_kind_says_where_its_storage_goes() {
        for &kind in BuiltinKind::ALL {
            let owns = kind.owns_storage() || kind.releases_lock();
            let release = builtin_release(kind);
            let released = release != BuiltinRelease::Nothing;
            let exemption = KNOWN_UNRELEASED.iter().find(|(known, _)| *known == kind);
            match (owns == released, exemption) {
                (false, None) => panic!(
                    "{kind:?} owns storage ({owns}) and its release is {release:?}: a kind that allocates a \
                     block must name the arm that gives it back, and a kind that does not must answer \
                     `Nothing` with a comment saying why"
                ),
                (true, Some((_, why))) => panic!(
                    "{kind:?} is exempted but `owns_storage` and the register now agree ({owns}, {release:?}); \
                     remove the entry: {why}"
                ),
                _ => {}
            }
        }
    }
}
