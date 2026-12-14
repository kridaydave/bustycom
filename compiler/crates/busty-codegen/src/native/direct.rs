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

use super::lower::{Block, Declare, Define, Instr, Module, Operand, Ty as IrTy};
use crate::{elem_ty, irwrite, moves_bytes, symbol_of_with, CodegenItem};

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
    let builder = Builder { item, module: Module { named: Default::default(), globals: Vec::new(), declares: Vec::new(), defines: Vec::new() }, temps: Temps { next: 0 } };
    builder.build()
}

struct Builder<'a, 'b> {
    item: &'a CodegenItem<'b>,
    module: Module,
    temps: Temps,
}

impl Builder<'_, '_> {
    fn build(mut self) -> Option<Module> {
        if !self.supported() {
            return None;
        }
        self.named_types();
        let define = self.define().ok()?;
        self.module.defines.push(define);
        Some(self.module)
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
        if !item.mir.literals.is_empty() {
            return Err("a string literal");
        }
        if !item.mir.unwind.is_empty() {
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
            if matches!(ty, Ty::Vec { .. } | Ty::String | Ty::Option { .. }) {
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
                    _ => return Err("a statement outside the family"),
                }
            }
            // Every terminator this IR has is one the builder carries; a new one
            // that is not leaves the item on the text path through `terminator`.
            let _ = &block.terminator;
        }
        Ok(())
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
            let members: Vec<IrTy> = layout.members().iter().map(|ty| self.value_ty(*ty)).collect();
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
        let mut blocks: Vec<Block> = Vec::with_capacity(item.mir.blocks.len() + 1);

        // The entry block: one `alloca` per local that has bytes, one spill per
        // parameter, then the branch into the first MIR block.
        let mut entry: Vec<Instr> = Vec::with_capacity(item.mir.locals.len() + item.mir.params as usize + 1);
        for index in 0..item.mir.locals.len() {
            let ty = item.mir.locals[index];
            if irwrite::is_void(item, ty) {
                continue;
            }
            let mut dest = String::from("l");
            irwrite::dec(&mut dest, index as u64);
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
        entry.push(Instr::Br { cond: None, t: "b0".to_string(), f: None });
        blocks.push(Block { label: "entry".to_string(), instrs: entry });

        for (index, block) in item.mir.blocks.iter().enumerate() {
            let mut instrs: Vec<Instr> = Vec::new();
            for statement in &block.statements {
                self.statement(statement, &mut instrs)?;
            }
            self.terminator(block.terminator, &mut instrs)?;
            let mut label = String::from("b");
            irwrite::dec(&mut label, index as u64);
            blocks.push(Block { label, instrs });
        }
        Ok(Define { linkage: String::new(), ret, name: item.symbol.to_string(), params, blocks })
    }

    fn statement(&mut self, statement: &Statement, out: &mut Vec<Instr>) -> Result<(), String> {
        let (dest, rvalue) = match statement {
            Statement::Assign(dest, rvalue) => (dest, rvalue),
            Statement::Inert(place) => {
                let dest_ty = self.item.mir.locals.get(place.local.0 as usize).copied().unwrap_or(Ty::Unit);
                if irwrite::is_void(self.item, dest_ty) {
                    return Ok(());
                }
                let (pointer, _) = self.place(place, out)?;
                out.push(Instr::Store { ty: self.ty(dest_ty), val: Operand::ZeroInit, dst: pointer, atomic: false });
                return Ok(());
            }
            _ => return Err("a statement outside the family".into()),
        };
        let dest_ty = self.item.mir.locals.get(dest.0 as usize).copied().unwrap_or(Ty::Unit);
        let mut slot = String::from("l");
        irwrite::dec(&mut slot, dest.0 as u64);
        match rvalue {
            Rvalue::Use(operand) => {
                let (value, _) = self.value(operand, out)?;
                if !irwrite::is_void(self.item, dest_ty) {
                    out.push(Instr::Store { ty: self.ty(dest_ty), val: value, dst: Operand::Var(slot), atomic: false });
                }
            }
            Rvalue::Read(place) => {
                let (pointer, ty) = self.place(place, out)?;
                if !irwrite::is_void(self.item, ty) {
                    let temp = self.temps.new();
                    out.push(Instr::Load { dest: temp.clone(), ty: self.ty(ty), src: pointer, atomic: false });
                    out.push(Instr::Store { ty: self.ty(ty), val: Operand::Var(temp), dst: Operand::Var(slot), atomic: false });
                }
            }
            Rvalue::Borrow(place) => {
                let (pointer, _) = self.place(place, out)?;
                out.push(Instr::Store { ty: IrTy::Ptr, val: pointer, dst: Operand::Var(slot), atomic: false });
            }
            Rvalue::Binary(op, left, right) => {
                let value = self.binary(*op, *left, *right, out)?;
                if !irwrite::is_void(self.item, dest_ty) {
                    out.push(Instr::Store { ty: self.ty(dest_ty), val: value, dst: Operand::Var(slot), atomic: false });
                }
            }
            Rvalue::Unary(op, operand) => {
                let (value, ty) = self.value(operand, out)?;
                if irwrite::is_void(self.item, ty) {
                    return Err("a unary operator on a value with no bytes".into());
                }
                let temp = self.temps.new();
                let ir_ty = self.ty(ty);
                match op {
                    busty_syntax::UnOp::Neg => out.push(Instr::BinOp { dest: temp.clone(), op: "sub".into(), ty: ir_ty, a: Operand::Int(0), b: value }),
                    busty_syntax::UnOp::Not => {
                        let (op, other) = match ty {
                            Ty::Bool => ("xor", Operand::Bool(true)),
                            _ => ("xor", Operand::Int(-1)),
                        };
                        out.push(Instr::BinOp { dest: temp.clone(), op: op.into(), ty: ir_ty, a: value, b: other })
                    }
                    busty_syntax::UnOp::Deref => return Err("a dereference lowered as an operator".into()),
                }
                if !irwrite::is_void(self.item, dest_ty) {
                    out.push(Instr::Store { ty: self.ty(dest_ty), val: Operand::Var(temp), dst: Operand::Var(slot), atomic: false });
                }
            }
            Rvalue::Deref(pointer) => {
                let (address, _) = self.value(pointer, out)?;
                if !irwrite::is_void(self.item, dest_ty) {
                    let temp = self.temps.new();
                    out.push(Instr::Load { dest: temp.clone(), ty: self.ty(dest_ty), src: address, atomic: false });
                    out.push(Instr::Store { ty: self.ty(dest_ty), val: Operand::Var(temp), dst: Operand::Var(slot), atomic: false });
                }
            }
            Rvalue::IntMethod { op, value, arg, .. } => {
                let produced = self.int_method(*op, *value, arg.as_ref(), dest_ty, out)?;
                if !irwrite::is_void(self.item, dest_ty) {
                    out.push(Instr::Store { ty: self.ty(dest_ty), val: produced, dst: Operand::Var(slot), atomic: false });
                }
            }
            Rvalue::Cast { value, to } => {
                let (text, from) = self.value(value, out)?;
                let converted = self.cast(text, from, *to, out)?;
                if !irwrite::is_void(self.item, dest_ty) {
                    out.push(Instr::Store { ty: self.ty(dest_ty), val: converted, dst: Operand::Var(slot), atomic: false });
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
                    let (value, _) = self.value(arg, out)?;
                    rendered.push((self.ty(param_ty), value));
                }
                let symbol = symbol_of_with(self.item.prefix, self.item.externs, *def);
                let ret = self.ty(sig.ret);
                let void = irwrite::is_void(self.item, sig.ret);
                let temp = (!void).then(|| self.temps.new());
                out.push(Instr::Call { dest: temp.clone(), ret, callee: super::lower::Callee::Sym(symbol.clone()), args: rendered, variadic: false });
                if !irwrite::is_void(self.item, dest_ty) {
                    let value = match temp {
                        Some(temp) => Operand::Var(temp),
                        None => return Err("a call with a result that has no bytes".into()),
                    };
                    out.push(Instr::Store { ty: self.ty(dest_ty), val: value, dst: Operand::Var(slot), atomic: false });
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
                    let (value, ty) = self.value(field, out)?;
                    if irwrite::is_void(self.item, ty) {
                        continue;
                    }
                    let Some(slot_index) = layout.llvm_index(0, index as u32) else { return Err("no slot for an aggregate field".into()) };
                    let temp = self.temps.new();
                    out.push(Instr::Insert {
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
                    out.push(Instr::Store { ty: adt_ty, val: current, dst: Operand::Var(slot), atomic: false });
                }
            }
            _ => return Err("an rvalue outside the family".into()),
        }
        Ok(())
    }

    fn terminator(&mut self, terminator: Option<Terminator>, out: &mut Vec<Instr>) -> Result<(), String> {
        match terminator {
            Some(Terminator::Return(value)) => {
                let (ty, val) = match value {
                    None => (IrTy::Void, None),
                    Some(operand) => {
                        let (val, ty) = self.value(&operand, out)?;
                        match irwrite::is_void(self.item, ty) {
                            true => (IrTy::Void, None),
                            false => (self.ty(ty), Some(val)),
                        }
                    }
                };
                let ret_void = matches!(self.ty(self.item.mir.ret), IrTy::Void);
                if !ret_void && val.is_none() {
                    out.push(Instr::Unreachable);
                } else {
                    out.push(Instr::Ret { ty: ty, val });
                }
            }
            Some(Terminator::Goto(target)) => {
                let mut label = String::from("b");
                irwrite::dec(&mut label, target as u64);
                out.push(Instr::Br { cond: None, t: label, f: None });
            }
            Some(Terminator::Switch { cond, then_bb, else_bb }) => {
                let (value, _) = self.value(&cond, out)?;
                let mut t = String::from("b");
                irwrite::dec(&mut t, then_bb as u64);
                let mut f = String::from("b");
                irwrite::dec(&mut f, else_bb as u64);
                out.push(Instr::Br { cond: Some(value), t, f: Some(f) });
            }
            Some(Terminator::Unreachable) | None => out.push(Instr::Unreachable),
        }
        Ok(())
    }

    /// One operand as an SSA value: a constant, or the load of the local it
    /// names.
    fn value(&mut self, operand: &MirOperand, out: &mut Vec<Instr>) -> Result<(Operand, Ty), String> {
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
                out.push(Instr::Load { dest: temp.clone(), ty: self.ty(ty), src: Operand::Var(src), atomic: false });
                Ok((Operand::Var(temp), ty))
            }
            _ => Err("an operand outside the family".into()),
        }
    }

    /// The address of a place, and the type it holds, as the projections the
    /// text path walks: `Deref` loads the address, `Field` is one
    /// `getelementptr` into the struct.
    fn place(&mut self, place: &Place, out: &mut Vec<Instr>) -> Result<(Operand, Ty), String> {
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
                    out.push(Instr::Load { dest: temp.clone(), ty: IrTy::Ptr, src: pointer, atomic: false });
                    pointer = Operand::Var(temp);
                    ty = target;
                }
                Projection::Field(index) => {
                    if let Ty::PrimRef { elem, .. } = ty {
                        let temp = self.temps.new();
                        out.push(Instr::Load { dest: temp.clone(), ty: IrTy::Ptr, src: pointer, atomic: false });
                        pointer = Operand::Var(temp);
                        ty = elem_ty(self.item, elem);
                    }
                    match ty {
                        Ty::Tuple(row) => {
                            let elements = self.item.tuples.get(row as usize).cloned().unwrap_or_default();
                            let temp = self.temps.new();
                            out.push(Instr::Gep {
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
                            let field_ty = layout.field_ty(*index).unwrap_or(Ty::Int(busty_store::IntTy::I32));
                            let temp = self.temps.new();
                            out.push(Instr::Gep {
                                dest: temp.clone(),
                                ty: self.ty(ty),
                                base: pointer,
                                indices: vec![(IrTy::I32, Operand::Int(0)), (IrTy::I32, Operand::Int(*index as i128))],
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

    fn binary(&mut self, op: busty_syntax::BinOp, left: MirOperand, right: MirOperand, out: &mut Vec<Instr>) -> Result<Operand, String> {
        use busty_syntax::BinOp;
        let (lhs, lhs_ty) = self.value(&left, out)?;
        let (rhs, rhs_ty) = self.value(&right, out)?;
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
                        out.push(Instr::Cast { dest: temp.clone(), op: op.into(), from, val: rhs, to: ir_ty.clone() });
                        Operand::Var(temp)
                    }
                    Ty::Int(_) => rhs,
                    other => return Err(format!("a shift by a `{}`", other.name())),
                };
                let masked = self.temps.new();
                out.push(Instr::BinOp { dest: masked.clone(), op: "and".into(), ty: ir_ty.clone(), a: count, b: Operand::Int(i128::from(lhs_bits - 1)) });
                let count = Operand::Var(masked);
                let step = match (op, signed) {
                    (BinOp::Shr, true) => "ashr",
                    (BinOp::Shr, false) => "lshr",
                    _ => "shl",
                };
                let temp = self.temps.new();
                out.push(Instr::BinOp { dest: temp.clone(), op: step.into(), ty: ir_ty, a: lhs, b: count });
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
                out.push(instr);
                return Ok(Operand::Var(temp));
            }
        };
        let temp = self.temps.new();
        out.push(Instr::BinOp { dest: temp.clone(), op: instruction.into(), ty: ir_ty, a: lhs, b: rhs });
        Ok(Operand::Var(temp))
    }

    /// An integer's own method: the arithmetic the text path writes for one of
    /// the shapes a body of counters uses. The arms an answer needs a pair or an
    /// option for are outside the family, and the caller's item keeps the text
    /// path.
    fn int_method(&mut self, op: busty_mir::IntMethod, value: MirOperand, arg: Option<&MirOperand>, dest_ty: Ty, out: &mut Vec<Instr>) -> Result<Operand, String> {
        use busty_mir::IntMethod;
        let (value, ty) = self.value(&value, out)?;
        let int = match ty {
            Ty::Int(int) => int,
            _ => return Err("an integer method on a non-integer".into()),
        };
        let ir_ty = self.ty(Ty::Int(int));
        let bits = int.bits();
        let arg = match arg {
            Some(arg) => Some(self.value(arg, out)?.0),
            None => None,
        };
        let widen = |builder: &mut Self, out: &mut Vec<Instr>, count: Operand| -> Operand {
            match bits.cmp(&32) {
                std::cmp::Ordering::Equal => count,
                std::cmp::Ordering::Less => {
                    let narrowed = builder.temps.new();
                    out.push(Instr::Cast { dest: narrowed.clone(), op: "trunc".into(), from: IrTy::I32, val: count, to: ir_ty.clone() });
                    Operand::Var(narrowed)
                }
                std::cmp::Ordering::Greater => {
                    let widened = builder.temps.new();
                    out.push(Instr::Cast { dest: widened.clone(), op: "zext".into(), from: IrTy::I32, val: count, to: ir_ty.clone() });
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
                out.push(Instr::BinOp { dest: temp.clone(), op: step.into(), ty: ir_ty, a: value, b: arg });
            }
            IntMethod::WrappingNeg => {
                out.push(Instr::BinOp { dest: temp.clone(), op: "sub".into(), ty: ir_ty, a: Operand::Int(0), b: value });
            }
            IntMethod::WrappingShl | IntMethod::WrappingShr => {
                let count = arg.ok_or_else(|| "a shift with no count".to_string())?;
                let count = widen(self, out, count);
                let masked = self.temps.new();
                out.push(Instr::BinOp { dest: masked.clone(), op: "and".into(), ty: ir_ty.clone(), a: count, b: Operand::Int(i128::from(bits - 1)) });
                let step = match (op, int.signed()) {
                    (IntMethod::WrappingShl, _) => "shl",
                    (_, true) => "ashr",
                    (_, false) => "lshr",
                };
                out.push(Instr::BinOp { dest: temp.clone(), op: step.into(), ty: ir_ty, a: value, b: Operand::Var(masked) });
            }
            IntMethod::RotateLeft | IntMethod::RotateRight => {
                let count = arg.ok_or_else(|| "a rotation with no count".to_string())?;
                let count = widen(self, out, count);
                let masked = self.temps.new();
                out.push(Instr::BinOp { dest: masked.clone(), op: "and".into(), ty: ir_ty.clone(), a: count, b: Operand::Int(i128::from(bits - 1)) });
                let complement = self.temps.new();
                out.push(Instr::BinOp { dest: complement.clone(), op: "sub".into(), ty: ir_ty.clone(), a: Operand::Int(i128::from(bits)), b: Operand::Var(masked.clone()) });
                let wrapped = self.temps.new();
                out.push(Instr::BinOp { dest: wrapped.clone(), op: "and".into(), ty: ir_ty.clone(), a: Operand::Var(complement), b: Operand::Int(i128::from(bits - 1)) });
                let (out_count, in_count) = match op {
                    IntMethod::RotateLeft => (Operand::Var(masked), Operand::Var(wrapped)),
                    _ => (Operand::Var(wrapped), Operand::Var(masked)),
                };
                let left = self.temps.new();
                out.push(Instr::BinOp { dest: left.clone(), op: "shl".into(), ty: ir_ty.clone(), a: value.clone(), b: out_count });
                let right = self.temps.new();
                out.push(Instr::BinOp { dest: right.clone(), op: "lshr".into(), ty: ir_ty.clone(), a: value, b: in_count });
                out.push(Instr::BinOp { dest: temp.clone(), op: "or".into(), ty: ir_ty, a: Operand::Var(left), b: Operand::Var(right) });
            }
            IntMethod::Abs | IntMethod::UnsignedAbs => {
                let negated = self.temps.new();
                out.push(Instr::BinOp { dest: negated.clone(), op: "sub".into(), ty: ir_ty.clone(), a: Operand::Int(0), b: value.clone() });
                let negative = self.temps.new();
                out.push(Instr::ICmp { dest: negative.clone(), pred: "slt".into(), ty: ir_ty.clone(), a: value.clone(), b: Operand::Int(0) });
                out.push(Instr::Select { dest: temp.clone(), cond: Operand::Var(negative), ty: ir_ty, a: Operand::Var(negated), b: value });
            }
            _ => {
                let _ = dest_ty;
                return Err("an integer method outside the family".into());
            }
        }
        Ok(Operand::Var(temp))
    }

    fn cast(&mut self, value: Operand, from: Ty, to: Ty, out: &mut Vec<Instr>) -> Result<Operand, String> {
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
            _ => return Err("a cast outside the family".into()),
        };
        let temp = self.temps.new();
        out.push(Instr::Cast { dest: temp.clone(), op: op.into(), from: from_ty, val: value, to: to_ty });
        Ok(Operand::Var(temp))
    }

    fn declare(&mut self, def: DefId, symbol: &str) {
        if def == self.item.def || self.module.declares.iter().any(|d| d.name == symbol) {
            return;
        }
        let Some(sig) = self.item.sig(def) else { return };
        let params: Vec<IrTy> = sig.params.iter().filter(|ty| moves_bytes(self.item, **ty)).map(|ty| self.ty(*ty)).collect();
        let ret = self.ty(sig.ret);
        self.module.declares.push(Declare { ret, name: symbol.to_string(), params, variadic: false });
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
            Ty::Unit | Ty::Never | Ty::StrPointee | Ty::DynPointee { .. } => IrTy::Void,
            Ty::Ref { .. } | Ty::FnPtr(_) | Ty::FnItem(_) | Ty::Ptr(_) | Ty::Box(_) | Ty::RefTo { .. } | Ty::RawPtr { .. } | Ty::PrimRef { .. } => IrTy::Ptr,
            Ty::Array { elem, len } => IrTy::Array(len, Box::new(self.ty(elem_ty(self.item, elem)))),
            Ty::Slice { .. } | Ty::Str | Ty::StrMut | Ty::BoxSlice { .. } => IrTy::Struct(vec![IrTy::Ptr, IrTy::I64]),
            Ty::Vec { .. } | Ty::String => IrTy::Struct(vec![IrTy::Ptr, IrTy::I64, IrTy::I64]),
            Ty::Option { elem } => IrTy::Struct(vec![IrTy::I1, self.value_ty(elem_ty(self.item, elem))]),
            Ty::OptRef { .. } => IrTy::Struct(vec![IrTy::I1, IrTy::Ptr]),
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
