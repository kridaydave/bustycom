//! A module built from an item's MIR, with no IR text in between.
//!
//! `codegen_item` writes every item's module as LLVM-dialect text and then
//! reads that text back into a `Module` before lowering it. The write is 9.5%
//! and the read 14.1% of the item pass on `tier:10k` (BUST-325, re-priced at
//! master `134cb9ef`), and neither is needed: `build_object_from_module` takes
//! the structure directly.
//!
//! This builder covers one *family* of items — a body of scalars, structs and
//! references, whose statements are assignments, inert slots and aggregates,
//! and whose calls are to items with a registered signature. Anything else
//! answers `None` and the item takes the text path exactly as before, so the
//! family can grow one construct at a time and every item is either wholly
//! direct or wholly textual.
//!
//! The acceptance gate is the object's bytes, not the text's: a direct item
//! must assemble to the same `.o` the text path produced. Nothing here needs
//! the text to match, only the structure that lowers to it.

use busty_mir::{Callee, Operand as MirOperand, Place, Projection, Rvalue, Statement, Terminator};
use busty_store::{DefId, Ty};

use super::lower::{Block, Declare, Define, Global, Init, Instr, Module, Operand, Ty as IrTy};
use crate::{elem_ty, irwrite, moves_bytes, symbol_of_with, CodegenItem};

/// How many elements a repeated value may be written out as when a `static`
/// holds the address of it. A repeat is materialised in read-only data, so this
/// is a size bound on the object rather than on an evaluation.
const MAX_PROMOTED_REPEAT: u64 = 1 << 20;

/// The module text a body's run-time checks are emitted as — the panic helpers and
/// the unwind walker — parsed once and cloned into every module that carries them.
///
/// The text is the writer's own bytes, so there is one spelling of each helper in
/// the tree, and the parse is the only cost: `tier:10k` carries the same walker in
/// 1,872 modules, and parsing it once per process is what makes splicing it free.
mod prelude {
    use crate::native::lower::{Module, parse_module};

    /// The modules this process has parsed already: the text a family item can
    /// ask for is one of a handful, and the walker's twenty instructions are the
    /// same twenty every time.
    fn cache() -> &'static std::sync::Mutex<Vec<(String, Module)>> {
        static CACHE: std::sync::OnceLock<std::sync::Mutex<Vec<(String, Module)>>> = std::sync::OnceLock::new();
        CACHE.get_or_init(|| std::sync::Mutex::new(Vec::new()))
    }

    pub(super) fn for_item(item: &crate::CodegenItem<'_>) -> Option<Module> {
        let kinds = crate::panic_kinds(item);
        if kinds.is_empty() {
            return None;
        }
        // The same four declarations and the frame's own runtime the writer puts
        // ahead of a checked body's helpers, in the same order: a helper that
        // reports a place calls `busty_panic_frame`, and one that prints a number
        // reaches `fprintf`, so a module carrying any of them carries both.
        let mut text = String::from(
            "declare void @abort()\ndeclare void @exit(i32)\n@stderr = external global ptr\n\
             declare i32 @fprintf(ptr, ...)\ndeclare i32 @fputs(ptr noundef, ptr noundef)\n\
             declare i32 @getpid()\n",
        );
        text.push_str(crate::PANIC_FRAME_RUNTIME);
        for kind in &kinds {
            text.push_str(&crate::panic_helper(kind));
        }
        text.push('\n');
        text.push_str(crate::UNWIND_RUNTIME);
        text.push('\n');
        let mut cache = cache().lock().unwrap_or_else(|poison| poison.into_inner());
        if let Some((_, module)) = cache.iter().find(|(known, _)| *known == text) {
            return Some(module.clone());
        }
        let module = parse_module(&text).ok()?;
        cache.push((text, module.clone()));
        Some(module)
    }
}

/// The Builder's temporary names, per module.
struct Temps {
    next: u32,
}

impl Temps {
    fn new(&mut self) -> String {
        let mut name = String::with_capacity(8);
        name.push('t');
        irwrite::dec(&mut name, self.next as u64);
        self.next += 1;
        name
    }
}

/// The module for `item`, or `None` when it names a construct this builder does
/// not carry — the caller then writes and parses the text as it always did.
pub(crate) fn module_for_item(item: &CodegenItem<'_>) -> Option<Module> {
    let builder = Builder { item, module: Module { named: Default::default(), globals: Vec::new(), declares: Vec::new(), defines: Vec::new() }, temps: Temps { next: 0 }, blocks: Vec::new(), label: String::new(), cur: Vec::new(), scratch: Vec::new(), site: (0, 0) };
    builder.build()
}

struct Builder<'a, 'b> {
    item: &'a CodegenItem<'b>,
    module: Module,
    temps: Temps,
    /// The blocks of the define being built, in order. A statement can split the
    /// block it is in — a bounds check ends it with a branch and opens a panic
    /// block and a resumed one — so the block list is held here rather than
    /// passed down as one instruction vector.
    blocks: Vec<Block>,
    /// The label of the block `cur` belongs to.
    label: String,
    /// The instructions of the block being filled.
    cur: Vec<Instr>,
    /// Slot names a statement needed allocated: spliced into the entry block
    /// after the locals, before the branch into `b0`.
    scratch: Vec<(String, IrTy)>,
    /// The `(block, statement)` the instructions being built belong to: the key a
    /// run-time check's place is recorded under, and the same pair
    /// `crate::panic_place` resolves the text path's label from.
    site: (u32, u32),
}

impl Builder<'_, '_> {
    fn build(mut self) -> Option<Module> {
        if !self.supported() {
            return None;
        }
        self.named_types();
        let define = self.define().ok()?;
        self.statics()?;
        self.literals();
        let mut module = self.module;
        // The runtime checks the body can reach, spliced in ahead of it in the
        // order the text writer emits them: the panic helper's own constants and
        // definition, and the walker its `unwind` call needs.
        if let Some(prelude) = prelude::for_item(self.item) {
            module.globals.splice(0..0, prelude.globals.iter().cloned());
            let mut declares = prelude.declares.clone();
            declares.append(&mut module.declares);
            module.declares = declares;
            module.defines.splice(0..0, prelude.defines.iter().cloned());
        }
        module.defines.push(define);
        Some(module)
    }

    /// Whether every construct this item names is one the builder carries.
    ///
    /// The test is deliberately on the item's *shape* rather than on its text:
    /// a body that reaches any arm below the family is refused here, before a
    /// single instruction is built, so a partly-covered item can never be
    /// assembled from half a module.
    fn supported(&self) -> bool {
        self.family().is_ok()
    }

    fn family(&self) -> Result<(), &'static str> {
        let item = self.item;
        if item.symbol == "main" {
            return Err("a `main` item");
        }
        // A literal is data this builder emits like any other constant, and the
        // place a run-time check reports is one: `resolve_panic_sites` records
        // `<file>:<line>:<col>` per site as a literal. Refusing every body with one
        // kept every checked body off this path; what stays refused is a statement
        // that *uses* a literal in a shape below, and that refusal names itself.
        // The record a panic finds this frame by. An entry the writer filters out
        // — a local that owns nothing, or a zero-sized one — contributes no slot
        // and no cleanup, so a body whose every entry is filtered carries no
        // record at all and is this builder's. One that keeps an entry needs the
        // record, the cleanup function and the walker, and stays on the text path.
        if item.mir.unwind.iter().any(|entry| {
            let ty = item.mir.locals[entry.local.0 as usize];
            item.llvm(ty) != "void"
                && match entry.flag {
                    Some(_) => crate::needs_glue(item, ty),
                    None => matches!(ty, Ty::Vec { .. }),
                }
        }) {
            return Err("an unwind record");
        }
        // A value that owns something is released through a glue function the
        // writer defines beside the item, and no statement here is a release: an
        // item that holds one is out of the family until those defines are built.
        for ty in item.mir.locals.iter().copied().chain(std::iter::once(item.mir.ret)) {
            if crate::needs_glue(item, ty) {
                return Err("a value that needs glue");
            }
        }
        for def in item.adt_defs() {
            // A type the module glues is released by a body the writer defines
            // beside the item — `glue_N`, after the item's own define — and that
            // second define is not something this builder emits. `needs_glue` is
            // the writer's own question, so the seed set is exactly the shapes
            // whose bodies would be missing.
            if crate::needs_glue(item, Ty::Adt(def)) {
                return Err("a type the module glues");
            }
        }
        // A builtin container (`Vec`, `String`, a list, a map) brings its own
        // runtime — defined or declared beside the item, and the glue those
        // routines register — so a body that names one is out of the family even
        // when every statement in it is one this builder carries.
        for ty in item.mir.locals.iter().copied().chain(std::iter::once(item.mir.ret)) {
            if self.mentions_builtin(ty, 0) {
                return Err("a builtin container");
            }
        }
        // An empty container is zeroed in the prologue by the text path; a body
        // that holds one is out of this family until that prologue is ported.
        for ty in &item.mir.locals {
            if matches!(ty, Ty::Vec { .. } | Ty::ChainSeq { .. } | Ty::String | Ty::Option { .. }) {
                return Err("an owned local");
            }
            if matches!(ty, Ty::Slice { .. } | Ty::BoxSlice { .. } | Ty::Str | Ty::StrMut | Ty::Box(_) | Ty::Dyn { .. } | Ty::Closure(_) | Ty::Float(_)) {
                return Err("a local outside the family");
            }
        }
        for block in &item.mir.blocks {
            for statement in &block.statements {
                match statement {
                    Statement::Assign(_, rvalue) => {
                        let carried = matches!(
                            rvalue,
                            Rvalue::Use(_)
                                | Rvalue::Read(_)
                                | Rvalue::Borrow(_)
                                | Rvalue::Binary(..)
                                | Rvalue::Unary(..)
                                | Rvalue::Cast { .. }
                                | Rvalue::Deref(_)
                                | Rvalue::IntMethod { .. }
                                | Rvalue::Call { callee: Callee::Func(_), .. }
                                | Rvalue::Aggregate { variant: None, .. }
                                | Rvalue::ArrayRepeat { .. }
                                | Rvalue::Index { .. }
                        );
                        if !carried {
                            return Err("an rvalue outside the family");
                        }
                        if let Rvalue::Call { callee: Callee::Func(def), .. } = rvalue {
                            // A builtin's call reaches a runtime the writer
                            // defines beside the item (the list, map and format
                            // machinery, and the glue those register), which is
                            // outside this family.
                            if self.item.intrinsic(*def).is_some() || self.item.builtin_kind(*def).is_some() {
                                return Err("a builtin or intrinsic call");
                            }
                            if self.item.sig(*def).is_none() {
                                return Err("a call with no signature");
                            }
                            // A def the image renames is a runtime routine of a
                            // different crate (the list, map and format glue), and
                            // those bring defines of their own beside the item.
                            if self.item.externs.get(*def).is_some() {
                                return Err("a call into a runtime");
                            }
                        }
                        if let Rvalue::Aggregate { fields, .. } = rvalue {
                            let _ = fields;
                        }
                    }
                    Statement::Inert(_) => {}
                    // A write through an index is the check a read makes and then
                    // the store; the element's own glue is a define beside the
                    // item, which is the family boundary the rvalues share.
                    Statement::StoreIndex { base, .. } => {
                        let ty = self.item.mir.locals.get(base.local.0 as usize).copied().unwrap_or(Ty::Unit);
                        let element = match ty {
                            Ty::Array { elem, .. } => elem_ty(self.item, elem),
                            _ => return Err("a write through an index of a non-array"),
                        };
                        if crate::sequence_element_glue(self.item, element) {
                            return Err("an element that needs glue");
                        }
                    }
                    // The release of a value that owns nothing is no instruction at
                    // all, which is the only kind this builder carries.
                    Statement::Drop(place) => {
                        let ty = self.item.mir.locals.get(place.local.0 as usize).copied().unwrap_or(Ty::Unit);
                        if crate::needs_glue(self.item, ty) {
                            return Err("a dropped value that needs glue");
                        }
                    }
                    _ => return Err("a statement outside the family"),
                }
            }
            // Every terminator this IR has is one the builder carries; a new one
            // that is not leaves the item on the text path through `terminator`.
            let _ = &block.terminator;
        }
        Ok(())
    }

    /// The storage this body's `static`s name: one `linkonce_odr` global each, and
    /// the read-only arrays their values point into. The value is the same tree the
    /// text writer places, so both backends emit the same bytes.
    fn statics(&mut self) -> Option<()> {
        let item = self.item;
        let rows: Vec<u32> = item.mir.globals.iter().map(|(_, row)| *row).collect();
        for row in rows {
            let global = item.globals.get(row as usize)?;
            let symbol = crate::global_symbol(item, global);
            if self.module.globals.iter().any(|row| row.name == symbol) {
                continue;
            }
            let (ty, init) = self.const_data(global.ty, &global.value)?;
            self.module.globals.push(Global { name: symbol, linkage: "linkonce_odr".to_owned(), kind: "global".to_owned(), ty, init });
        }
        Some(())
    }

    /// The bytes of every literal this body holds — a `"…"` it reads, and the place
    /// each run-time check reports — as the read-only arrays the text writer emits:
    /// `@{str.<digest>} = linkonce_odr unnamed_addr constant [N x i8] c"…"`. Two
    /// entries with equal bytes share one label, so the link keeps one array.
    fn literals(&mut self) {
        for literal in &self.item.mir.literals {
            let label = literal.label();
            if self.module.globals.iter().any(|row| row.name == label) {
                continue;
            }
            let emitted: Vec<u8> = literal.emitted().collect();
            self.module.globals.push(Global {
                name: label,
                linkage: "linkonce_odr".to_owned(),
                kind: "constant".to_owned(),
                ty: IrTy::Array(emitted.len() as u64, Box::new(IrTy::I8)),
                init: Init::Str(emitted),
            });
        }
    }

    /// The place the check in the statement being built reports: the label of the
    /// array holding `<file>:<line>:<col>`, which is what the text path passes to
    /// the same helper. A statement no check guards has none, and `null` is the
    /// empty place the writer passes there too.
    fn site_place(&self) -> Operand {
        // `panic_place` answers the label as the writer spells it in text, `@str.…`;
        // this module names a global without the sigil, as the parser stores one.
        match crate::panic_place(self.item, self.site.0, self.site.1) {
            Some(label) => Operand::Global(label.trim_start_matches('@').to_owned()),
            None => Operand::Null,
        }
    }

    /// One folded `static` value as the native module's own constant tree.
    fn const_data(&mut self, ty: Ty, data: &busty_store::ConstData) -> Option<(IrTy, Init)> {
        use busty_store::{ConstData, ElemTy, IntTy};
        let ir_ty = self.ty(ty);
        if irwrite::is_void(self.item, ty) {
            return Some((IrTy::I8, Init::Zero));
        }
        let blob = |this: &mut Self, bytes: Vec<u8>, nul: bool| -> String {
            let literal = match nul {
                true => busty_mir::Literal::text(std::str::from_utf8(&bytes).unwrap_or_default()),
                false => busty_mir::Literal::data(bytes),
            };
            let label = literal.label();
            let emitted: Vec<u8> = literal.emitted().collect();
            if !this.module.globals.iter().any(|row| row.name == label) {
                this.module.globals.push(Global {
                    name: label.clone(),
                    linkage: "linkonce_odr".to_owned(),
                    kind: "constant".to_owned(),
                    ty: IrTy::Array(emitted.len() as u64, Box::new(IrTy::I8)),
                    init: Init::Str(emitted),
                });
            }
            label
        };
        match (ty, data) {
            (Ty::Bool, ConstData::Bool(value)) => Some((IrTy::I1, Init::Int(u128::from(*value), IrTy::I1))),
            (Ty::Char, ConstData::Char(value)) => Some((IrTy::I32, Init::Int(u128::from(*value), IrTy::I32))),
            (Ty::Int(_), ConstData::Int(value, _)) => Some((ir_ty.clone(), Init::Int(*value as u128, ir_ty))),
            // A float constant's bytes are the value's bit pattern at the width
            // its type lays out — four for an `f32`, eight for an `f64` — and
            // the initialiser writes those bytes little-endian into the object,
            // which is exactly how rustc places a float table.
            (Ty::Float(kind), ConstData::Float(value)) => {
                let bits = match kind {
                    busty_store::FloatTy::F32 => u128::from((*value as f32).to_bits()),
                    busty_store::FloatTy::F64 => u128::from(value.to_bits()),
                };
                Some((ir_ty.clone(), Init::Int(bits, ir_ty)))
            }
            (Ty::Option { elem }, ConstData::Option(inner)) => {
                let element = elem_ty(self.item, elem);
                // A niche'd option is the payload's own constant, and its `None` the
                // pattern no value of that type has.
                if let Some(niche) = busty_store::elem_niche(elem, self.item.layouts) {
                    let ty = self.ty(element);
                    return match inner {
                        Some(value) => Some((ty, self.const_data(element, value)?.1)),
                        None => {
                            let init = match niche.value {
                                0 => Init::Zero,
                                value => Init::Int(u128::from(value), ty.clone()),
                            };
                            Some((ty, init))
                        }
                    };
                }
                let payload = match inner {
                    Some(value) => self.const_data(element, value)?.1,
                    None => Init::Zero,
                };
                Some((
                    IrTy::Struct(vec![IrTy::I1, self.ty(element)]),
                    Init::Agg(vec![(IrTy::I1, Init::Int(u128::from(inner.is_some()), IrTy::I1)), (self.ty(element), payload)]),
                ))
            }
            (Ty::Adt(def), _) => {
                let layout = self.item.layout(def)?.clone();
                let (tag, payload) = match (layout.has_tag, data) {
                    (false, ConstData::Agg(fields)) => (None, fields.as_slice()),
                    (true, ConstData::Variant(tag, fields)) => (Some(*tag), fields.as_slice()),
                    _ => return None,
                };
                let mut members: Vec<(IrTy, Init)> = Vec::new();
                if let Some(tag) = tag {
                    members.push((IrTy::I32, Init::Int(u128::from(tag), IrTy::I32)));
                }
                let chosen_variant = tag.unwrap_or(0);
                for (index, variant) in layout.variants.iter().enumerate() {
                    let chosen = index as u32 == chosen_variant;
                    // Members in the order the type declares them: a repr(Rust)
                    // struct's are rustc's alignment order, not the order the fields
                    // were written in, and a constant laid out in written order
                    // against that declaration reads as different fields.
                    for field in layout.member_order(index as u32, self.item.layouts, self.item.tuples, self.item.pointees) {
                        let field = field as usize;
                        let field_ty = variant.fields[field];
                        match (chosen, payload.get(field)) {
                            (true, Some(value)) => members.push(self.const_data(field_ty, value)?),
                            _ => members.push((self.ty(field_ty), Init::Zero)),
                        }
                    }
                }
                Some((ir_ty, Init::Agg(members)))
            }
            (Ty::Tuple(row), ConstData::Agg(elements)) => {
                let fields = self.item.tuples.get(row as usize)?.clone();
                if fields.len() != elements.len() {
                    return None;
                }
                let mut members = Vec::new();
                for (field_ty, value) in fields.iter().zip(elements) {
                    members.push(self.const_data(*field_ty, value)?);
                }
                Some((ir_ty, Init::Agg(members)))
            }
            (Ty::Array { elem, len }, ConstData::Agg(elements)) => {
                if elements.len() as u64 != len {
                    return None;
                }
                let element_ty = elem_ty(self.item, elem);
                let member_ty = self.ty(element_ty);
                let mut inits = Vec::new();
                for value in elements {
                    inits.push(self.const_data(element_ty, value)?.1);
                }
                Some((ir_ty, Init::Arr(member_ty, inits)))
            }
            (Ty::Array { elem, len }, ConstData::Repeat(value, count)) => {
                if *count != len {
                    return None;
                }
                let element_ty = elem_ty(self.item, elem);
                let member_ty = self.ty(element_ty);
                let one = self.const_data(element_ty, value)?.1;
                Some((ir_ty, Init::Arr(member_ty, vec![one; len as usize])))
            }
            (Ty::Array { elem: ElemTy::Int(IntTy::U8), len }, ConstData::Bytes(bytes)) => {
                if bytes.len() as u64 != len {
                    return None;
                }
                Some((ir_ty, Init::Bytes(bytes.clone())))
            }
            // An empty `String` in a constant is the three words an allocation
            // would own with nothing in them — buffer, length, capacity — and no
            // buffer at all, which is what `String::new()` makes at run time. A
            // string holding bytes would need a buffer this evaluation does not
            // place, so it is refused rather than written behind a null pointer.
            (Ty::String, ConstData::Bytes(bytes)) if bytes.is_empty() => {
                Some((IrTy::Struct(vec![IrTy::Ptr, IrTy::I64, IrTy::I64]), Init::Zero))
            }
            (Ty::Str, ConstData::Bytes(bytes)) => {
                let label = blob(self, bytes.clone(), true);
                Some((
                    IrTy::Struct(vec![IrTy::Ptr, IrTy::I64]),
                    Init::Agg(vec![(IrTy::Ptr, Init::Ptr(label)), (IrTy::I64, Init::Int(bytes.len() as u128, IrTy::I64))]),
                ))
            }
            (Ty::Slice { elem: ElemTy::Int(IntTy::U8), .. }, ConstData::Bytes(bytes)) => {
                let label = blob(self, bytes.clone(), false);
                Some((
                    IrTy::Struct(vec![IrTy::Ptr, IrTy::I64]),
                    Init::Agg(vec![(IrTy::Ptr, Init::Ptr(label)), (IrTy::I64, Init::Int(bytes.len() as u128, IrTy::I64))]),
                ))
            }
            (Ty::RefTo { pointee, .. }, ConstData::Bytes(bytes)) => {
                let target = *self.item.pointees.get(pointee as usize)?;
                match target {
                    Ty::Array { elem: ElemTy::Int(IntTy::U8), len } if len as usize == bytes.len() => {}
                    _ => return None,
                }
                let label = blob(self, bytes.clone(), false);
                Some((IrTy::Ptr, Init::Ptr(label)))
            }
            // A function's address is one relocated word pointing at the
            // function's own symbol — the same `Abs64` a `&str` static's pointer
            // is, with the callee where the bytes would be. An integer target is
            // left to the text path, which refuses it by name.
            // A raw pointer slot takes the same relocated word: `AtomicPtr::<()>`
            // holds a `*mut ()` initialised with a function's address, and the
            // relocation is the function's own symbol either way.
            (Ty::FnPtr(_) | Ty::RawPtr { .. }, ConstData::FnAddr(def)) => {
                let symbol = symbol_of_with(self.item.prefix, self.item.externs, *def);
                Some((IrTy::Ptr, Init::Ptr(symbol)))
            }
            // A raw pointer whose value is a number: one word holding the bit
            // pattern, with no relocation. `inttoptr` is the spelling the text
            // writer gives the same value, and a pointer that names a *symbol*
            // keeps its own `Init::Ptr` arm above.
            (Ty::RawPtr { .. } | Ty::Ptr(_), ConstData::Int(value, _)) => {
                Some((IrTy::Ptr, Init::Int(*value as u128, IrTy::I64)))
            }
            // `&[a, b]` and `&value` in a `static`: the referent is a constant of
            // its own, so it becomes a read-only global and the static carries its
            // address. `Bytes` was answered above — a literal's bytes are placed by
            // the arm that knows they are bytes — and every other constant is placed
            // by the type of the *pointee*, exactly as a `static` of that type would
            // be: `&[&str]` is a `{ptr, i64}` into an array of `{ptr, i64}` rows,
            // each of which points at its own text.
            (Ty::Slice { elem, .. }, data) => {
                let element = elem_ty(self.item, elem);
                let (len, members) = self.array_members(element, data)?;
                let label = promoted(self, IrTy::Array(len, Box::new(self.ty(element))), Init::Arr(self.ty(element), members));
                Some((
                    IrTy::Struct(vec![IrTy::Ptr, IrTy::I64]),
                    Init::Agg(vec![(IrTy::Ptr, Init::Ptr(label)), (IrTy::I64, Init::Int(len as u128, IrTy::I64))]),
                ))
            }
            (Ty::RefTo { pointee, .. }, data) => {
                let target = *self.item.pointees.get(pointee as usize)?;
                let (ty, init) = self.const_data(target, data)?;
                let label = promoted(self, ty, init);
                Some((IrTy::Ptr, Init::Ptr(label)))
            }
            // `&S` for a struct or an enum: `Ty::Ref` names its pointee by def.
            (Ty::Ref { def, mutable: false }, data) => {
                let (ty, init) = self.const_data(Ty::Adt(def), data)?;
                let label = promoted(self, ty, init);
                Some((IrTy::Ptr, Init::Ptr(label)))
            }
            // `&7` is a `PrimRef`: the same placement one word wide.
            (Ty::PrimRef { elem, .. }, data) => {
                let target = elem_ty(self.item, elem);
                let (ty, init) = self.const_data(target, data)?;
                let label = promoted(self, ty, init);
                Some((IrTy::Ptr, Init::Ptr(label)))
            }
            _ => None,
        }
    }

    /// The members of an array-shaped constant, as the initialisers a read-only
    /// array of `element` holds. A repeated value is written out element by element
    /// — read-only data has no `llvm.memset` — up to a bound, because a repeat of
    /// a million values is a megabyte of object and nothing in this build asks for
    /// one.
    fn array_members(&mut self, element: Ty, data: &busty_store::ConstData) -> Option<(u64, Vec<Init>)> {
        use busty_store::ConstData;
        match data {
            ConstData::Agg(elements) => {
                let inits = elements
                    .iter()
                    .map(|value| self.const_data(element, value).map(|(_, init)| init))
                    .collect::<Option<Vec<Init>>>()?;
                Some((elements.len() as u64, inits))
            }
            ConstData::Repeat(value, count) => {
                if *count > MAX_PROMOTED_REPEAT {
                    return None;
                }
                let one = self.const_data(element, value)?.1;
                Some((*count, vec![one; *count as usize]))
            }
            _ => None,
        }
    }

    /// Whether `ty` is, or holds, a builtin container's type.
    fn mentions_builtin(&self, ty: Ty, depth: u32) -> bool {
        if depth > 8 {
            return true;
        }
        match ty {
            Ty::Adt(def) => {
                if self.item.builtin_kind(def).is_some() {
                    return true;
                }
                match self.item.layout(def) {
                    Some(layout) => layout.variants.iter().any(|variant| variant.fields.iter().any(|field| self.mentions_builtin(*field, depth + 1))),
                    None => false,
                }
            }
            Ty::Vec { elem, .. } | Ty::Slice { elem, .. } | Ty::BoxSlice { elem } | Ty::Array { elem, .. } | Ty::Option { elem } | Ty::PrimRef { elem, .. } | Ty::RawPtr { elem, .. } => self.mentions_builtin(elem_ty(self.item, elem), depth + 1),
            Ty::Tuple(index) => self.item.tuples.get(index as usize).is_some_and(|elements| elements.iter().any(|element| self.mentions_builtin(*element, depth + 1))),
            Ty::Box(id) => self.item.pointees.get(id as usize).is_some_and(|pointee| self.mentions_builtin(*pointee, depth + 1)),
            _ => false,
        }
    }

    /// Every struct and enum this module names, dependencies first: the same
    /// walk and the same order `module_text_into` writes `%adtN = type` rows in,
    /// because a `Ty::Named` with no row here lowers as a size-0 type.
    fn named_types(&mut self) {
        let item = self.item;
        let adts = item.adt_defs();
        for def in adts.iter().copied() {
            let Some(layout) = item.layout(def) else { continue };
            let members: Vec<IrTy> = layout.members(self.item.layouts, self.item.tuples, self.item.pointees).iter().map(|ty| self.value_ty(*ty)).collect();
            let mut name = String::from("adt");
            irwrite::dec(&mut name, def as u64);
            self.module.named.insert(name, IrTy::Struct(members));
        }
    }

    fn define(&mut self) -> Result<Define, String> {
        let item = self.item;
        let params: Vec<(IrTy, String)> = (0..item.mir.params)
            .filter(|index| moves_bytes(item, item.mir.locals[*index as usize]))
            .map(|index| {
                let mut name = String::from("p");
                irwrite::dec(&mut name, index as u64);
                (self.ty(item.mir.locals[index as usize]), name)
            })
            .collect();
        let ret = self.ty(item.mir.ret);

        // The entry block: one `alloca` per local that has bytes, one spill per
        // parameter, then — after the statements have been built, because a
        // statement's own slots are spliced in here — the branch into `b0`.
        let mut entry: Vec<Instr> = Vec::with_capacity(item.mir.locals.len() + item.mir.params as usize + 1);
        for index in 0..item.mir.locals.len() {
            let ty = item.mir.locals[index];
            if irwrite::is_void(item, ty) {
                continue;
            }
            let mut dest = String::from("l");
            irwrite::dec(&mut dest, index as u64);
            // A `static`'s local is not a frame slot: it is the address of the
            // one global the whole program shares.
            if let Some(row) = item.mir.globals.iter().find(|(slot, _)| slot.0 == index as u32).map(|(_, row)| *row) {
                let symbol = crate::global_symbol(item, &item.globals[row as usize]);
                entry.push(Instr::Gep { dest, ty: IrTy::I8, base: Operand::Global(symbol), indices: vec![(IrTy::I64, Operand::Int(0))] });
                continue;
            }
            entry.push(Instr::Alloca { dest, ty: self.ty(ty) });
        }
        for index in 0..item.mir.params {
            let ty = item.mir.locals[index as usize];
            if irwrite::is_void(item, ty) {
                continue;
            }
            let mut slot = String::from("l");
            irwrite::dec(&mut slot, index as u64);
            let mut name = String::from("p");
            irwrite::dec(&mut name, index as u64);
            entry.push(Instr::Store { ty: self.ty(ty), val: Operand::Var(name), dst: Operand::Var(slot), atomic: false });
        }
        for index in self.flags() {
            entry.push(Instr::Store { ty: IrTy::I1, val: Operand::Bool(false), dst: Operand::Var(format!("l{index}")), atomic: false });
        }

        for (index, block) in item.mir.blocks.iter().enumerate() {
            let mut label = String::from("b");
            irwrite::dec(&mut label, index as u64);
            self.label = label;
            self.cur.clear();
            for (position, statement) in block.statements.iter().enumerate() {
                self.site = (index as u32, position as u32);
                self.statement(statement)?;
            }
            self.terminator(block.terminator)?;
            let label = std::mem::take(&mut self.label);
            let instrs = std::mem::take(&mut self.cur);
            self.blocks.push(Block { label, instrs });
        }
        for (dest, ty) in std::mem::take(&mut self.scratch) {
            entry.push(Instr::Alloca { dest, ty });
        }
        entry.push(Instr::Br { cond: None, t: "b0".to_string(), f: None });
        let mut blocks = vec![Block { label: "entry".to_string(), instrs: entry }];
        blocks.append(&mut self.blocks);
        Ok(Define { linkage: String::new(), ret, name: item.symbol.to_string(), params, blocks })
    }

    /// The locals a panic's cleanup reads as "still this frame's": the flag of
    /// every unwind entry the writer keeps, which starts false — a binding whose
    /// `let` the panic never reached holds nothing to release.
    fn flags(&self) -> std::collections::BTreeSet<u32> {
        self.item.mir.unwind.iter().filter_map(|entry| entry.flag).map(|flag| flag.0).filter(|index| {
            self.item.mir.locals.get(*index as usize).is_some_and(|ty| matches!(*ty, Ty::Bool))
        }).collect()
    }

    /// One instruction of the block being filled.
    fn emit(&mut self, instr: Instr) {
        self.cur.push(instr);
    }

    /// A stack slot a statement needs for the whole call: allocated in the entry
    /// block, named from the same counter the temporaries use.
    fn slot(&mut self, ty: IrTy) -> String {
        let name = self.temps.new();
        self.scratch.push((name.clone(), ty));
        name
    }

    /// End the block being filled and continue in `label`: the shape a bounds
    /// check writes when its failure path and its resumed path are blocks of
    /// their own inside one MIR block.
    fn split(&mut self, label: String) {
        let closed = std::mem::replace(&mut self.label, label);
        let instrs = std::mem::take(&mut self.cur);
        self.blocks.push(Block { label: closed, instrs });
    }

    fn statement(&mut self, statement: &Statement) -> Result<(), String> {
        let (dest, rvalue) = match statement {
            Statement::Assign(dest, rvalue) => (dest, rvalue),
            Statement::Inert(place) => {
                let dest_ty = self.item.mir.locals.get(place.local.0 as usize).copied().unwrap_or(Ty::Unit);
                if irwrite::is_void(self.item, dest_ty) {
                    return Ok(());
                }
                let (pointer, _) = self.place(place)?;
                self.emit(Instr::Store { ty: self.ty(dest_ty), val: Operand::ZeroInit, dst: pointer, atomic: false });
                return Ok(());
            }
            // A value that owns nothing has no glue to run. The address of the
            // place is still formed, because a projected place's `getelementptr`
            // is what the text path writes before it asks the same question.
            Statement::Drop(place) => {
                let root = self.item.mir.locals.get(place.local.0 as usize).copied().unwrap_or(Ty::Unit);
                if irwrite::is_void(self.item, root) {
                    return Ok(());
                }
                let (_, ty) = self.place(place)?;
                if crate::needs_glue(self.item, ty) {
                    return Err("a dropped value that needs glue".into());
                }
                return Ok(());
            }
            // The element the store overwrites is released first by the text
            // path; this family holds only elements that own nothing, so the
            // check and the store are the whole statement.
            Statement::StoreIndex { base, index, value } => {
                let (pointer, element) = self.checked_element(base, index)?;
                if crate::sequence_element_glue(self.item, element) {
                    return Err("an element that needs glue".into());
                }
                let (written, ty) = self.value(value)?;
                if !irwrite::is_void(self.item, ty) {
                    self.emit(Instr::Store { ty: self.ty(ty), val: written, dst: pointer, atomic: false });
                }
                return Ok(());
            }
            _ => return Err("a statement outside the family".into()),
        };
        let dest_ty = self.item.mir.locals.get(dest.0 as usize).copied().unwrap_or(Ty::Unit);
        let mut slot = String::from("l");
        irwrite::dec(&mut slot, dest.0 as u64);
        match rvalue {
            Rvalue::Use(operand) => {
                let (value, _) = self.value(operand)?;
                if !irwrite::is_void(self.item, dest_ty) {
                    self.emit(Instr::Store { ty: self.ty(dest_ty), val: value, dst: Operand::Var(slot), atomic: false });
                }
            }
            Rvalue::Read(place) => {
                let (pointer, ty) = self.place(place)?;
                if !irwrite::is_void(self.item, ty) {
                    let temp = self.temps.new();
                    self.emit(Instr::Load { dest: temp.clone(), ty: self.ty(ty), src: pointer, atomic: false });
                    self.emit(Instr::Store { ty: self.ty(ty), val: Operand::Var(temp), dst: Operand::Var(slot), atomic: false });
                }
            }
            Rvalue::Borrow(place) => {
                let (pointer, _) = self.place(place)?;
                self.emit(Instr::Store { ty: IrTy::Ptr, val: pointer, dst: Operand::Var(slot), atomic: false });
            }
            Rvalue::Binary(op, left, right) => {
                let value = self.binary(*op, *left, *right)?;
                if !irwrite::is_void(self.item, dest_ty) {
                    self.emit(Instr::Store { ty: self.ty(dest_ty), val: value, dst: Operand::Var(slot), atomic: false });
                }
            }
            Rvalue::Unary(op, operand) => {
                let (value, ty) = self.value(operand)?;
                if irwrite::is_void(self.item, ty) {
                    return Err("a unary operator on a value with no bytes".into());
                }
                let temp = self.temps.new();
                let ir_ty = self.ty(ty);
                match op {
                    busty_syntax::UnOp::Neg => self.emit(Instr::BinOp { dest: temp.clone(), op: "sub".into(), ty: ir_ty, a: Operand::Int(0), b: value }),
                    busty_syntax::UnOp::Not => {
                        let (op, other) = match ty {
                            Ty::Bool => ("xor", Operand::Bool(true)),
                            _ => ("xor", Operand::Int(-1)),
                        };
                        self.emit(Instr::BinOp { dest: temp.clone(), op: op.into(), ty: ir_ty, a: value, b: other })
                    }
                    busty_syntax::UnOp::Deref => return Err("a dereference lowered as an operator".into()),
                }
                if !irwrite::is_void(self.item, dest_ty) {
                    self.emit(Instr::Store { ty: self.ty(dest_ty), val: Operand::Var(temp), dst: Operand::Var(slot), atomic: false });
                }
            }
            Rvalue::Deref(pointer) => {
                let (address, _) = self.value(pointer)?;
                if !irwrite::is_void(self.item, dest_ty) {
                    let temp = self.temps.new();
                    self.emit(Instr::Load { dest: temp.clone(), ty: self.ty(dest_ty), src: address, atomic: false });
                    self.emit(Instr::Store { ty: self.ty(dest_ty), val: Operand::Var(temp), dst: Operand::Var(slot), atomic: false });
                }
            }
            Rvalue::IntMethod { op, value, arg, .. } => {
                let produced = self.int_method(*op, *value, arg.as_ref(), dest_ty)?;
                if !irwrite::is_void(self.item, dest_ty) {
                    self.emit(Instr::Store { ty: self.ty(dest_ty), val: produced, dst: Operand::Var(slot), atomic: false });
                }
            }
            Rvalue::Cast { value, to } => {
                let (text, from) = self.value(value)?;
                let converted = self.cast(text, from, *to)?;
                if !irwrite::is_void(self.item, dest_ty) {
                    self.emit(Instr::Store { ty: self.ty(dest_ty), val: converted, dst: Operand::Var(slot), atomic: false });
                }
            }
            Rvalue::Call { callee: Callee::Func(def), args } => {
                let Some(sig) = self.item.sig(*def) else { return Err("a call with no signature".into()) };
                let mut rendered: Vec<(IrTy, Operand)> = Vec::with_capacity(args.len());
                for (position, arg) in args.iter().enumerate() {
                    let param_ty = sig.params.get(position).copied().unwrap_or(Ty::Unit);
                    if !moves_bytes(self.item, param_ty) {
                        continue;
                    }
                    let (value, _) = self.value(arg)?;
                    rendered.push((self.ty(param_ty), value));
                }
                let symbol = symbol_of_with(self.item.prefix, self.item.externs, *def);
                let ret = self.ty(sig.ret);
                let void = irwrite::is_void(self.item, sig.ret);
                let temp = (!void).then(|| self.temps.new());
                self.emit(Instr::Call { dest: temp.clone(), ret, callee: super::lower::Callee::Sym(symbol.clone()), args: rendered, variadic: false });
                if !irwrite::is_void(self.item, dest_ty) {
                    let value = match temp {
                        Some(temp) => Operand::Var(temp),
                        None => return Err("a call with a result that has no bytes".into()),
                    };
                    self.emit(Instr::Store { ty: self.ty(dest_ty), val: value, dst: Operand::Var(slot), atomic: false });
                }
                self.declare(*def, &symbol);
            }
            Rvalue::Aggregate { variant: None, fields } => {
                let Ty::Adt(def) = dest_ty else { return Err("an aggregate into a non-struct".into()) };
                let Some(layout) = self.item.layout(def) else { return Err("no layout for an aggregate".into()) };
                if layout.has_tag || layout.is_zst() {
                    return Err("a tagged or zero-sized aggregate".into());
                }
                let adt_ty = self.ty(dest_ty);
                let mut current: Option<Operand> = None;
                for (index, field) in fields.iter().enumerate() {
                    if layout.variants.first().and_then(|v| v.fields.get(index)).is_some_and(|ty| *ty == Ty::Unit) {
                        continue;
                    }
                    let (value, ty) = self.value(field)?;
                    if irwrite::is_void(self.item, ty) {
                        continue;
                    }
                    let Some(slot_index) = layout.llvm_index(0, index as u32, self.item.layouts, self.item.tuples, self.item.pointees) else { return Err("no slot for an aggregate field".into()) };
                    let temp = self.temps.new();
                    self.emit(Instr::Insert {
                        dest: temp.clone(),
                        ty: adt_ty.clone(),
                        val: current.unwrap_or(Operand::Undef),
                        ins: value,
                        ins_ty: self.value_ty(ty),
                        idx: slot_index as u32,
                    });
                    current = Some(Operand::Var(temp));
                }
                if let Some(current) = current {
                    self.emit(Instr::Store { ty: adt_ty, val: current, dst: Operand::Var(slot), atomic: false });
                }
            }
            // `[v; n]`: one store per element in a loop, because the value is the
            // same one every turn and the length is the type's. The counter is a
            // stack slot rather than a `phi`: a statement before this one may have
            // left the block in the middle of a bounds check, so this block's own
            // label is not its predecessor.
            Rvalue::ArrayRepeat { value, len } => {
                let Ty::Array { elem, .. } = dest_ty else { return Err("a repeat into a value that is not an array".into()) };
                let elem_ir = self.ty(elem_ty(self.item, elem));
                let (value, _) = self.value(value)?;
                let base = self.temps.new();
                self.emit(Instr::Gep {
                    dest: base.clone(),
                    ty: self.ty(dest_ty),
                    base: Operand::Var(slot.clone()),
                    indices: vec![(IrTy::I64, Operand::Int(0)), (IrTy::I64, Operand::Int(0))],
                });
                let counter = self.slot(IrTy::I64);
                self.emit(Instr::Store { ty: IrTy::I64, val: Operand::Int(0), dst: Operand::Var(counter.clone()), atomic: false });
                let head = self.temps.new();
                let at = self.temps.new();
                let more = self.temps.new();
                let body = self.temps.new();
                let next = self.temps.new();
                let done = self.temps.new();
                self.emit(Instr::Br { cond: None, t: head.clone(), f: None });
                self.split(head.clone());
                self.emit(Instr::Load { dest: at.clone(), ty: IrTy::I64, src: Operand::Var(counter.clone()), atomic: false });
                self.emit(Instr::ICmp { dest: more.clone(), pred: "ult".into(), ty: IrTy::I64, a: Operand::Var(at.clone()), b: Operand::Int(*len as i128) });
                self.emit(Instr::Br { cond: Some(Operand::Var(more)), t: body.clone(), f: Some(done.clone()) });
                self.split(body);
                let address = self.temps.new();
                self.emit(Instr::Gep {
                    dest: address.clone(),
                    ty: elem_ir.clone(),
                    base: Operand::Var(base),
                    indices: vec![(IrTy::I64, Operand::Var(at.clone()))],
                });
                self.emit(Instr::Store { ty: elem_ir, val: value, dst: Operand::Var(address), atomic: false });
                self.emit(Instr::BinOp { dest: next.clone(), op: "add".into(), ty: IrTy::I64, a: Operand::Var(at), b: Operand::Int(1) });
                self.emit(Instr::Store { ty: IrTy::I64, val: Operand::Var(next), dst: Operand::Var(counter), atomic: false });
                self.emit(Instr::Br { cond: None, t: head, f: None });
                self.split(done);
            }
            // `base[index]`: the bounds check, then the load.
            Rvalue::Index { base, index } => {
                let (element, elem) = self.checked_element(base, index)?;
                if !irwrite::is_void(self.item, elem) {
                    let loaded = self.temps.new();
                    let ty = self.ty(elem);
                    self.emit(Instr::Load { dest: loaded.clone(), ty: ty.clone(), src: element, atomic: false });
                    self.emit(Instr::Store { ty: ty, val: Operand::Var(loaded), dst: Operand::Var(slot), atomic: false });
                }
            }
            _ => return Err("an rvalue outside the family".into()),
        }
        Ok(())
    }

    /// One bounds-checked element address: `base[index]` after the check that the
    /// index is inside the length. The failure path is a block of its own inside
    /// the MIR block that reads or writes: the check branches to it, it panics and
    /// does not come back, and the resumed path is the block that follows.
    fn checked_element(&mut self, base: &Place, index: &MirOperand) -> Result<(Operand, Ty), String> {
        let (index_value, _) = self.value(index)?;
        let (data, len, elem) = self.sequence_parts(base)?;
        let ok = self.temps.new();
        self.emit(Instr::ICmp {
            dest: ok.clone(),
            pred: "ult".into(),
            ty: IrTy::I64,
            a: index_value.clone(),
            b: len.clone(),
        });
        self.emit(Instr::Br {
            cond: Some(Operand::Var(ok.clone())),
            t: format!("{ok}.in"),
            f: Some(format!("{ok}.out")),
        });
        self.split(format!("{ok}.out"));
        let place = self.site_place();
        self.emit(Instr::Call {
            dest: None,
            ret: IrTy::Void,
            callee: super::lower::Callee::Sym("busty_panic_index".to_string()),
            args: vec![(IrTy::I64, len), (IrTy::I64, index_value.clone()), (IrTy::Ptr, place)],
            variadic: false,
        });
        self.emit(Instr::Unreachable);
        self.split(format!("{ok}.in"));
        let element = self.temps.new();
        self.emit(Instr::Gep {
            dest: element.clone(),
            ty: self.ty(elem),
            base: data,
            indices: vec![(IrTy::I64, index_value)],
        });
        Ok((Operand::Var(element), elem))
    }

    /// A place holding an array, as the pointer to its first element and its
    /// length: the length is the constant its type fixed.
    fn sequence_parts(&mut self, place: &Place) -> Result<(Operand, Operand, Ty), String> {
        let (pointer, ty) = self.place(place)?;
        match ty {
            Ty::Array { elem, len } => {
                let data = self.temps.new();
                self.emit(Instr::Gep {
                    dest: data.clone(),
                    ty: self.ty(ty),
                    base: pointer,
                    indices: vec![(IrTy::I64, Operand::Int(0)), (IrTy::I64, Operand::Int(0))],
                });
                Ok((Operand::Var(data), Operand::Int(len as i128), elem_ty(self.item, elem)))
            }
            other => Err(format!("an index into a `{}`", other.name())),
        }
    }

    fn terminator(&mut self, terminator: Option<Terminator>) -> Result<(), String> {
        match terminator {
            Some(Terminator::Return(value)) => {
                let (ty, val) = match value {
                    None => (IrTy::Void, None),
                    Some(operand) => {
                        let (val, ty) = self.value(&operand)?;
                        match irwrite::is_void(self.item, ty) {
                            true => (IrTy::Void, None),
                            false => (self.ty(ty), Some(val)),
                        }
                    }
                };
                let ret_void = matches!(self.ty(self.item.mir.ret), IrTy::Void);
                if !ret_void && val.is_none() {
                    self.emit(Instr::Unreachable);
                } else {
                    self.emit(Instr::Ret { ty: ty, val });
                }
            }
            Some(Terminator::Goto(target)) => {
                let mut label = String::from("b");
                irwrite::dec(&mut label, target as u64);
                self.emit(Instr::Br { cond: None, t: label, f: None });
            }
            Some(Terminator::Switch { cond, then_bb, else_bb }) => {
                let (value, _) = self.value(&cond)?;
                let mut t = String::from("b");
                irwrite::dec(&mut t, then_bb as u64);
                let mut f = String::from("b");
                irwrite::dec(&mut f, else_bb as u64);
                self.emit(Instr::Br { cond: Some(value), t, f: Some(f) });
            }
            Some(Terminator::Unreachable) | None => self.emit(Instr::Unreachable),
        }
        Ok(())
    }

    /// One operand as an SSA value: a constant, or the load of the local it
    /// names.
    fn value(&mut self, operand: &MirOperand) -> Result<(Operand, Ty), String> {
        match operand {
            MirOperand::Int(value, ty) => Ok((Operand::Int(*value), *ty)),
            MirOperand::Bool(value) => Ok((Operand::Int(i128::from(*value)), Ty::Bool)),
            MirOperand::Unit => Ok((Operand::Int(0), Ty::Unit)),
            MirOperand::Copy(busty_mir::Local(index)) => {
                let ty = self.item.mir.locals.get(*index as usize).copied().unwrap_or(Ty::Unit);
                if irwrite::is_void(self.item, ty) {
                    return Ok((Operand::Int(0), Ty::Unit));
                }
                let temp = self.temps.new();
                let mut src = String::from("l");
                irwrite::dec(&mut src, *index as u64);
                self.emit(Instr::Load { dest: temp.clone(), ty: self.ty(ty), src: Operand::Var(src), atomic: false });
                Ok((Operand::Var(temp), ty))
            }
            _ => Err("an operand outside the family".into()),
        }
    }

    /// The address of a place, and the type it holds, as the projections the
    /// text path walks: `Deref` loads the address, `Field` is one
    /// `getelementptr` into the struct.
    fn place(&mut self, place: &Place) -> Result<(Operand, Ty), String> {
        let mut ty = self.item.mir.locals.get(place.local.0 as usize).copied().ok_or_else(|| "a place naming an undeclared local".to_string())?;
        if irwrite::is_void(self.item, ty) {
            return Err("a place of a type with no storage".into());
        }
        let mut pointer = String::from("l");
        irwrite::dec(&mut pointer, place.local.0 as u64);
        let mut pointer = Operand::Var(pointer);
        for projection in &place.projections {
            match projection {
                Projection::Deref => {
                    let target = match ty {
                        Ty::Ptr(id) => self.item.pointees.get(id as usize).copied(),
                        Ty::RefTo { pointee, .. } => self.item.pointees.get(pointee as usize).copied(),
                        Ty::Ref { def, .. } => Some(Ty::Adt(def)),
                        Ty::PrimRef { elem, .. } | Ty::RawPtr { elem, .. } => Some(elem_ty(self.item, elem)),
                        _ => None,
                    };
                    let Some(target) = target else { return Err("a dereference of this local".into()) };
                    let temp = self.temps.new();
                    self.emit(Instr::Load { dest: temp.clone(), ty: IrTy::Ptr, src: pointer, atomic: false });
                    pointer = Operand::Var(temp);
                    ty = target;
                }
                Projection::Field(index) => {
                    if let Ty::PrimRef { elem, .. } = ty {
                        let temp = self.temps.new();
                        self.emit(Instr::Load { dest: temp.clone(), ty: IrTy::Ptr, src: pointer, atomic: false });
                        pointer = Operand::Var(temp);
                        ty = elem_ty(self.item, elem);
                    }
                    match ty {
                        Ty::Tuple(row) => {
                            let elements = self.item.tuples.get(row as usize).cloned().unwrap_or_default();
                            let temp = self.temps.new();
                            self.emit(Instr::Gep {
                                dest: temp.clone(),
                                ty: self.ty(ty),
                                base: pointer,
                                indices: vec![(IrTy::I32, Operand::Int(0)), (IrTy::I32, Operand::Int(*index as i128))],
                            });
                            pointer = Operand::Var(temp);
                            ty = elements.get(*index as usize).copied().unwrap_or(Ty::Unit);
                            continue;
                        }
                        Ty::Adt(def) => {
                            let Some(layout) = self.item.layout(def) else { return Err("no layout for a field's struct".into()) };
                            // A place names the field by its declared index; an
                            // enum's members keep declaration order beside the tag,
                            // and a struct's follow rustc's alignment order.
                            let member = match layout.has_tag {
                                true => *index,
                                false => layout
                                    .llvm_index(0, *index, self.item.layouts, self.item.tuples, self.item.pointees)
                                    .ok_or_else(|| format!("def {def} has no field {index}"))?,
                            };
                            let field_ty = crate::shape(layout.field_ty(member, self.item.layouts, self.item.tuples, self.item.pointees).unwrap_or(Ty::Int(busty_store::IntTy::I32)));
                            let temp = self.temps.new();
                            self.emit(Instr::Gep {
                                dest: temp.clone(),
                                ty: self.ty(ty),
                                base: pointer,
                                indices: vec![(IrTy::I32, Operand::Int(0)), (IrTy::I32, Operand::Int(member as i128))],
                            });
                            pointer = Operand::Var(temp);
                            ty = field_ty;
                        }
                        _ => return Err("a field of a non-struct".into()),
                    }
                }
            }
        }
        Ok((pointer, ty))
    }

    fn binary(&mut self, op: busty_syntax::BinOp, left: MirOperand, right: MirOperand) -> Result<Operand, String> {
        use busty_syntax::BinOp;
        let (lhs, lhs_ty) = self.value(&left)?;
        let (rhs, rhs_ty) = self.value(&right)?;
        if lhs_ty == Ty::Unit || rhs_ty == Ty::Unit {
            return Err("an operator on a unit value".into());
        }
        let (float, signed) = match lhs_ty {
            Ty::Float(_) => (true, false),
            Ty::Int(int) => (false, int.signed()),
            _ => (false, false),
        };
        let lhs_bits = match lhs_ty {
            Ty::Int(int) => int.bits(),
            _ => 0,
        };
        let ir_ty = self.ty(lhs_ty);
        // An integer division or remainder checks its divisor before the machine
        // sees it, the way the text writer's `emit_div` does: `sdiv`/`srem` by
        // zero is undefined behaviour, so an unguarded one traps where rustc
        // panics. `MIN / -1` — which the machine cannot compute either — is the
        // divisor replaced by 1 and the wrapped answer picked afterwards, since
        // this build's arithmetic wraps on overflow.
        if !float && matches!(op, BinOp::Div | BinOp::Rem) {
            let Ty::Int(int) = lhs_ty else {
                return Err(format!("an integer division of a `{}`", lhs_ty.name()));
            };
            return self.divide(int, &lhs, &rhs, op == BinOp::Rem);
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
            BinOp::And | BinOp::Or => return Err("a logical operator on values".into()),
            BinOp::BitAnd => "and",
            BinOp::BitOr => "or",
            BinOp::BitXor => "xor",
            BinOp::Shl | BinOp::Shr => {
                let count = match rhs_ty {
                    Ty::Int(int) if int.bits() != lhs_bits => {
                        let temp = self.temps.new();
                        let (op, from) = match int.bits() > lhs_bits {
                            true => ("trunc", self.ty(rhs_ty)),
                            false => (match int.signed() { true => "sext", false => "zext" }, self.ty(rhs_ty)),
                        };
                        self.emit(Instr::Cast { dest: temp.clone(), op: op.into(), from, val: rhs, to: ir_ty.clone() });
                        Operand::Var(temp)
                    }
                    Ty::Int(_) => rhs,
                    other => return Err(format!("a shift by a `{}`", other.name())),
                };
                let masked = self.temps.new();
                self.emit(Instr::BinOp { dest: masked.clone(), op: "and".into(), ty: ir_ty.clone(), a: count, b: Operand::Int(i128::from(lhs_bits - 1)) });
                let count = Operand::Var(masked);
                let step = match (op, signed) {
                    (BinOp::Shr, true) => "ashr",
                    (BinOp::Shr, false) => "lshr",
                    _ => "shl",
                };
                let temp = self.temps.new();
                self.emit(Instr::BinOp { dest: temp.clone(), op: step.into(), ty: ir_ty, a: lhs, b: count });
                return Ok(Operand::Var(temp));
            }
            comparison => {
                let predicate = match (comparison, float, signed) {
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
                    _ => return Err("no comparison for this operator".into()),
                };
                let temp = self.temps.new();
                let instr = match float {
                    true => Instr::FCmp { dest: temp.clone(), pred: predicate.into(), ty: ir_ty, a: lhs, b: rhs },
                    false => Instr::ICmp { dest: temp.clone(), pred: predicate.into(), ty: ir_ty, a: lhs, b: rhs },
                };
                self.emit(instr);
                return Ok(Operand::Var(temp));
            }
        };
        let temp = self.temps.new();
        self.emit(Instr::BinOp { dest: temp.clone(), op: instruction.into(), ty: ir_ty, a: lhs, b: rhs });
        Ok(Operand::Var(temp))
    }

    /// One integer division or remainder with the two guards rustc makes before
    /// it. A zero divisor panics through the helper the text writer defines —
    /// `busty_panic_div` or `busty_panic_rem`, spliced in by
    /// [`crate::panic_kinds`] naming the statement — and `MIN / -1` is the
    /// divisor replaced by 1 so the machine instruction cannot trap, with the
    /// wrapped `MIN` (or `0` for a remainder) picked afterwards.
    fn divide(&mut self, int: busty_store::IntTy, lhs: &Operand, rhs: &Operand, remainder: bool) -> Result<Operand, String> {
        let ir_ty = self.ty(Ty::Int(int));
        let zero = self.temps.new();
        self.emit(Instr::ICmp { dest: zero.clone(), pred: "eq".into(), ty: ir_ty.clone(), a: rhs.clone(), b: Operand::Int(0) });
        self.emit(Instr::Br {
            cond: Some(Operand::Var(zero.clone())),
            t: format!("{zero}.bad"),
            f: Some(format!("{zero}.ok")),
        });
        self.split(format!("{zero}.bad"));
        let place = self.site_place();
        self.emit(Instr::Call {
            dest: None,
            ret: IrTy::Void,
            callee: super::lower::Callee::Sym(format!("busty_panic_{}", if remainder { "rem" } else { "div" })),
            // The helper's last argument is the place the failure reports, which is
            // the label the text path resolves from the same site.
            args: vec![(IrTy::I64, Operand::Int(0)), (IrTy::I64, Operand::Int(0)), (IrTy::Ptr, place)],
            variadic: false,
        });
        self.emit(Instr::Unreachable);
        self.split(format!("{zero}.ok"));
        let mut divisor = rhs.clone();
        let mut over = None;
        if int.signed() {
            // `divisor + 1 == 0` is the register form of `divisor == -1`, and the
            // smallest value is the one a negation leaves where it was without
            // starting from zero: both tests are of computed values against zero,
            // because a sign-extended register and a masked one do not compare
            // equal at the narrower widths.
            let plus_one = self.temps.new();
            self.emit(Instr::BinOp { dest: plus_one.clone(), op: "add".into(), ty: ir_ty.clone(), a: rhs.clone(), b: Operand::Int(1) });
            let neg_one = self.temps.new();
            self.emit(Instr::ICmp { dest: neg_one.clone(), pred: "eq".into(), ty: ir_ty.clone(), a: Operand::Var(plus_one), b: Operand::Int(0) });
            let negated = self.temps.new();
            self.emit(Instr::BinOp { dest: negated.clone(), op: "sub".into(), ty: ir_ty.clone(), a: Operand::Int(0), b: lhs.clone() });
            let drift = self.temps.new();
            self.emit(Instr::BinOp { dest: drift.clone(), op: "sub".into(), ty: ir_ty.clone(), a: Operand::Var(negated.clone()), b: lhs.clone() });
            let unchanged = self.temps.new();
            self.emit(Instr::ICmp { dest: unchanged.clone(), pred: "eq".into(), ty: ir_ty.clone(), a: Operand::Var(drift), b: Operand::Int(0) });
            let nonzero = self.temps.new();
            self.emit(Instr::ICmp { dest: nonzero.clone(), pred: "ne".into(), ty: ir_ty.clone(), a: Operand::Var(negated), b: Operand::Int(0) });
            let lowest = self.temps.new();
            self.emit(Instr::BinOp { dest: lowest.clone(), op: "and".into(), ty: IrTy::I1, a: Operand::Var(unchanged), b: Operand::Var(nonzero) });
            let both = self.temps.new();
            self.emit(Instr::BinOp { dest: both.clone(), op: "and".into(), ty: IrTy::I1, a: Operand::Var(neg_one), b: Operand::Var(lowest) });
            let safe = self.temps.new();
            self.emit(Instr::Select { dest: safe.clone(), cond: Operand::Var(both.clone()), ty: ir_ty.clone(), a: Operand::Int(1), b: rhs.clone() });
            divisor = Operand::Var(safe);
            over = Some(both);
        }
        let answer = self.temps.new();
        let step = match (remainder, int.signed()) {
            (false, true) => "sdiv",
            (false, false) => "udiv",
            (true, true) => "srem",
            (true, false) => "urem",
        };
        self.emit(Instr::BinOp { dest: answer.clone(), op: step.into(), ty: ir_ty.clone(), a: lhs.clone(), b: divisor });
        let Some(both) = over else { return Ok(Operand::Var(answer)) };
        let wrapped = self.temps.new();
        let extreme = match remainder {
            true => Operand::Int(0),
            false => Operand::Int(int.min()),
        };
        self.emit(Instr::Select { dest: wrapped.clone(), cond: Operand::Var(both), ty: ir_ty, a: extreme, b: Operand::Var(answer) });
        Ok(Operand::Var(wrapped))
    }

    /// An integer's own method: the arithmetic the text path writes for one of
    /// the shapes a body of counters uses. The arms an answer needs a pair or an
    /// option for are outside the family, and the caller's item keeps the text
    /// path.
    fn int_method(&mut self, op: busty_mir::IntMethod, value: MirOperand, arg: Option<&MirOperand>, dest_ty: Ty) -> Result<Operand, String> {
        use busty_mir::IntMethod;
        let (value, ty) = self.value(&value)?;
        let int = match ty {
            Ty::Int(int) => int,
            _ => return Err("an integer method on a non-integer".into()),
        };
        let ir_ty = self.ty(Ty::Int(int));
        let bits = int.bits();
        let arg = match arg {
            Some(arg) => Some(self.value(arg)?.0),
            None => None,
        };
        let widen = |builder: &mut Self, count: Operand| -> Operand {
            match bits.cmp(&32) {
                std::cmp::Ordering::Equal => count,
                std::cmp::Ordering::Less => {
                    let narrowed = builder.temps.new();
                    builder.emit(Instr::Cast { dest: narrowed.clone(), op: "trunc".into(), from: IrTy::I32, val: count, to: ir_ty.clone() });
                    Operand::Var(narrowed)
                }
                std::cmp::Ordering::Greater => {
                    let widened = builder.temps.new();
                    builder.emit(Instr::Cast { dest: widened.clone(), op: "zext".into(), from: IrTy::I32, val: count, to: ir_ty.clone() });
                    Operand::Var(widened)
                }
            }
        };
        let temp = self.temps.new();
        match op {
            IntMethod::WrappingAdd | IntMethod::WrappingSub | IntMethod::WrappingMul => {
                let step = match op {
                    IntMethod::WrappingAdd => "add",
                    IntMethod::WrappingSub => "sub",
                    _ => "mul",
                };
                let arg = arg.ok_or_else(|| "a binary integer method with no argument".to_string())?;
                self.emit(Instr::BinOp { dest: temp.clone(), op: step.into(), ty: ir_ty, a: value, b: arg });
            }
            IntMethod::WrappingNeg => {
                self.emit(Instr::BinOp { dest: temp.clone(), op: "sub".into(), ty: ir_ty, a: Operand::Int(0), b: value });
            }
            IntMethod::WrappingShl | IntMethod::WrappingShr => {
                let count = arg.ok_or_else(|| "a shift with no count".to_string())?;
                let count = widen(self, count);
                let masked = self.temps.new();
                self.emit(Instr::BinOp { dest: masked.clone(), op: "and".into(), ty: ir_ty.clone(), a: count, b: Operand::Int(i128::from(bits - 1)) });
                let step = match (op, int.signed()) {
                    (IntMethod::WrappingShl, _) => "shl",
                    (_, true) => "ashr",
                    (_, false) => "lshr",
                };
                self.emit(Instr::BinOp { dest: temp.clone(), op: step.into(), ty: ir_ty, a: value, b: Operand::Var(masked) });
            }
            IntMethod::RotateLeft | IntMethod::RotateRight => {
                let count = arg.ok_or_else(|| "a rotation with no count".to_string())?;
                let count = widen(self, count);
                let masked = self.temps.new();
                self.emit(Instr::BinOp { dest: masked.clone(), op: "and".into(), ty: ir_ty.clone(), a: count, b: Operand::Int(i128::from(bits - 1)) });
                let complement = self.temps.new();
                self.emit(Instr::BinOp { dest: complement.clone(), op: "sub".into(), ty: ir_ty.clone(), a: Operand::Int(i128::from(bits)), b: Operand::Var(masked.clone()) });
                let wrapped = self.temps.new();
                self.emit(Instr::BinOp { dest: wrapped.clone(), op: "and".into(), ty: ir_ty.clone(), a: Operand::Var(complement), b: Operand::Int(i128::from(bits - 1)) });
                let (out_count, in_count) = match op {
                    IntMethod::RotateLeft => (Operand::Var(masked), Operand::Var(wrapped)),
                    _ => (Operand::Var(wrapped), Operand::Var(masked)),
                };
                let left = self.temps.new();
                self.emit(Instr::BinOp { dest: left.clone(), op: "shl".into(), ty: ir_ty.clone(), a: value.clone(), b: out_count });
                let right = self.temps.new();
                self.emit(Instr::BinOp { dest: right.clone(), op: "lshr".into(), ty: ir_ty.clone(), a: value, b: in_count });
                self.emit(Instr::BinOp { dest: temp.clone(), op: "or".into(), ty: ir_ty, a: Operand::Var(left), b: Operand::Var(right) });
            }
            IntMethod::Abs | IntMethod::UnsignedAbs => {
                let negated = self.temps.new();
                self.emit(Instr::BinOp { dest: negated.clone(), op: "sub".into(), ty: ir_ty.clone(), a: Operand::Int(0), b: value.clone() });
                let negative = self.temps.new();
                self.emit(Instr::ICmp { dest: negative.clone(), pred: "slt".into(), ty: ir_ty.clone(), a: value.clone(), b: Operand::Int(0) });
                self.emit(Instr::Select { dest: temp.clone(), cond: Operand::Var(negative), ty: ir_ty, a: Operand::Var(negated), b: value });
            }
            _ => {
                let _ = dest_ty;
                return Err("an integer method outside the family".into());
            }
        }
        Ok(Operand::Var(temp))
    }

    fn cast(&mut self, value: Operand, from: Ty, to: Ty) -> Result<Operand, String> {
        let settle = |ty: Ty| match ty {
            Ty::IntVar(_) => Ty::Int(busty_store::IntTy::I32),
            Ty::FloatVar(_) => Ty::Float(busty_store::FloatTy::F64),
            other => other,
        };
        let (from, to) = (settle(from), settle(to));
        if from == to {
            return Ok(value);
        }
        let (from_ty, to_ty) = (self.ty(from), self.ty(to));
        let op: &str = match (from, to) {
            (Ty::Int(a), Ty::Int(b)) => match a.bits().cmp(&b.bits()) {
                std::cmp::Ordering::Greater => "trunc",
                std::cmp::Ordering::Less if a.signed() => "sext",
                std::cmp::Ordering::Less => "zext",
                std::cmp::Ordering::Equal => return Ok(value),
            },
            (Ty::Bool, Ty::Int(_)) => "zext",
            (Ty::Char, Ty::Int(int)) => match 32u32.cmp(&int.bits()) {
                std::cmp::Ordering::Greater => "trunc",
                std::cmp::Ordering::Less => "zext",
                std::cmp::Ordering::Equal => return Ok(value),
            },
            // `u8 as char` is the byte zero-extended into the `i32` a `char` is:
            // the checker admits no other integer, so every byte is a scalar and
            // there is nothing to test at run time.
            (Ty::Int(busty_store::IntTy::U8), Ty::Char) => "zext",
            _ => return Err("a cast outside the family".into()),
        };
        let temp = self.temps.new();
        self.emit(Instr::Cast { dest: temp.clone(), op: op.into(), from: from_ty, val: value, to: to_ty });
        Ok(Operand::Var(temp))
    }

    fn declare(&mut self, def: DefId, symbol: &str) {
        if def == self.item.def || self.module.declares.iter().any(|d| d.name == symbol) {
            return;
        }
        let Some(sig) = self.item.sig(def) else { return };
        let params: Vec<IrTy> = sig.params.iter().filter(|ty| moves_bytes(self.item, **ty)).map(|ty| self.ty(*ty)).collect();
        let ret = self.ty(sig.ret);
        let c_abi = self.item.c_abi.get(def).is_some();
        self.module.declares.push(Declare { ret, name: symbol.to_string(), params, variadic: false, c_abi });
    }

    /// The lowerer's type for one of this compiler's types, built rather than
    /// parsed from the text `module_text_into` would have written.
    fn ty(&self, ty: Ty) -> IrTy {
        match ty {
            Ty::Bool => IrTy::I1,
            Ty::Char => IrTy::I32,
            Ty::Int(int) => match int.bits() {
                8 => IrTy::I8,
                16 => IrTy::I16,
                32 => IrTy::I32,
                64 => IrTy::I64,
                _ => IrTy::I128,
            },
            Ty::Float(busty_store::FloatTy::F32) => IrTy::Float,
            Ty::Float(busty_store::FloatTy::F64) => IrTy::Double,
            // `str` and `dyn Trait` are unsized: they are never values, so neither
            // has an LLVM type — a body carrying one is a refusal the checker owes.
            Ty::Unit | Ty::Never | Ty::StrPointee | Ty::DynPointee { .. } | Ty::SlicePointee { .. } => IrTy::Void,
            // A reference to a value with no size is the pair `irwrite::ty` spells:
            // the data word beside the pointee's length.
            Ty::Ref { .. } | Ty::RawPtr { .. } if irwrite::fat_ref(self.item, ty) => IrTy::Struct(vec![IrTy::Ptr, IrTy::I64]),
            Ty::Ref { .. } | Ty::AppRef { .. } | Ty::FnPtr(_) | Ty::FnItem(_) | Ty::Ptr(_) | Ty::Box(_) | Ty::RefTo { .. } | Ty::RawPtr { .. } | Ty::PrimRef { .. } => IrTy::Ptr,
            Ty::Array { elem, len } => IrTy::Array(len, Box::new(self.ty(elem_ty(self.item, elem)))),
            Ty::Slice { .. } | Ty::Str | Ty::StrMut | Ty::BoxSlice { .. } | Ty::BoxStr | Ty::BoxUnsized(_) => {
                IrTy::Struct(vec![IrTy::Ptr, IrTy::I64])
            }
            // A sequence an adaptor named is the vector it materialised: three
            // words, the same pair `irwrite::ty` spells for a `Vec`.
            Ty::Vec { .. } | Ty::ChainSeq { .. } | Ty::String => IrTy::Struct(vec![IrTy::Ptr, IrTy::I64, IrTy::I64]),
            // An option whose payload leaves a bit pattern unused is that payload:
            // `None` is the pattern, so no tag sits beside it.
            Ty::Option { elem } => match busty_store::elem_niche(elem, self.item.layouts) {
                Some(_) => self.value_ty(elem_ty(self.item, elem)),
                None => IrTy::Struct(vec![IrTy::I1, self.value_ty(elem_ty(self.item, elem))]),
            },
            Ty::OptRef { elem, mutable, raw } => match raw {
                true => IrTy::Struct(vec![IrTy::I1, IrTy::Ptr]),
                false => self.value_ty(Ty::optref_payload(elem, mutable, false)),
            },
            Ty::Closure(_) | Ty::Dyn { .. } => IrTy::Struct(vec![IrTy::Ptr, IrTy::Ptr]),
            Ty::Adt(def) => match self.item.layout(def) {
                Some(layout) if layout.is_zst() => IrTy::Void,
                _ => {
                    let mut name = String::from("adt");
                    irwrite::dec(&mut name, def as u64);
                    IrTy::Named(name)
                }
            },
            Ty::Tuple(index) => match self.item.tuples.get(index as usize) {
                Some(elements) => IrTy::Struct(elements.iter().map(|element| self.value_ty(*element)).collect()),
                None => IrTy::Void,
            },
            Ty::IntVar(_) | Ty::FloatVar(_) => IrTy::I32,
            Ty::Param(_) | Ty::GenVar(_) | Ty::App(_) | Ty::AppRef { .. } | Ty::ParamRef { .. } | Ty::GenRef { .. } | Ty::Assoc(_) | Ty::AssocRef { .. } | Ty::ArrayParam { .. } | Ty::Const(_) | Ty::ConstParam(_) | Ty::Opaque(_) => IrTy::I32,
        }
    }

    /// The type a value sits in: a type of no bytes is the empty struct `{}`.
    ///
    /// Same question as `irwrite::value_ty`, but the member list of an `%adt`
    /// row and an `insertvalue`'s member type are structures here rather than
    /// text, so the answer is built in one place for both.
    fn value_ty(&self, ty: Ty) -> IrTy {
        if irwrite::is_void(self.item, ty) {
            IrTy::EmptyStruct
        } else {
            self.ty(ty)
        }
    }
}

/// Place a constant of its own in read-only data and answer the label a `static`
/// points at. A promoted value is nobody's declared global — the module has no
/// symbol for it and no name a program can write — so the label is local to the
/// object, and the same bytes a body's literal has stay separate data.
fn promoted(this: &mut Builder<'_, '_>, ty: IrTy, init: Init) -> String {
    let label = format!("__busty_promoted.{}", this.module.globals.len());
    this.module.globals.push(Global { name: label.clone(), linkage: "private".to_owned(), kind: "constant".to_owned(), ty, init });
    label
}

