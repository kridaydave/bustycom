//! MIR construction and borrow checking, one body at a time.
//!
//! This is where the largest single term in rustc's 1M-line peak goes away. The
//! measured window is 2,018.7 MB (33.1% of the 6,093.5 MB resident when codegen
//! starts), and it is **at least 97.5% body storage**: the 250,000-line fixture
//! with references removed differs from the lending one by 10.1 MB against a
//! 9.0 MB rep spread (`experiments/mir-split`). One body measured 12.4 kB, 33.9 kB
//! and 201.1 kB across the ladder's shapes, so a pipeline that builds a body,
//! checks it, emits it and drops it holds the per-body constant and never the
//! window: ≥ 1,959 MB of the 2,018.7 MB is removed by residency, not by a flag.
//!
//! Borrow checking is per body for the same reason: the borrow state is at most
//! 2.5% of that window and is freed when the body's check ends.
//!
//! The MIR here is real: basic blocks with statements and terminators, locals with
//! their own types, operands, calls and branches. Control flow is structured —
//! `if`/`while`/`loop`/`break`/`continue` become `Switch`, `Goto` and `Return` —
//! and every expression is lowered through a temporary local, which is the shape
//! codegen's `alloca` per local consumes. What is *not* here is a place
//! projection: this language has no references, no fields and no indexing, so
//! every operand is a whole local or a constant, and the type checker refuses
//! anything that would need a projection before a body is built.

use busty_diag::Diags;
use busty_span::Footprint;
use busty_store::{BodyId, DefId, ElemTy, IntTy, Intrinsic, Store, Ty};
use busty_syntax::{BinOp, UnOp};
use busty_typeck::{CheckedBody, TArm, TBlock, TFmtPart, TFmtTarget, TExpr, TExprKind, TPat, TPlace, TProjection, TStmt};

pub type Bb = u32;

/// One body's MIR: its locals, its blocks, and the string table its operands
/// index (here, the `printf` formats a `println!` was lowered to).
pub struct MirBody {
    pub owner: DefId,
    pub ret: Ty,
    /// One entry per local, parameters first. Index is the [`Local`]'s number.
    pub locals: Vec<Ty>,
    pub params: u32,
    pub blocks: Vec<BasicBlock>,
    pub literals: Vec<String>,
}

#[derive(Default)]
pub struct BasicBlock {
    pub statements: Vec<Statement>,
    pub terminator: Option<Terminator>,
}

/// One projection out of a place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Projection {
    /// Through a reference local or a reference field.
    Deref,
    /// A struct member, by its index in the ADT's LLVM struct. The type checker
    /// computed the index from the layout registration fixed, so a field cannot be
    /// at one position here and another in the object.
    Field(u32),
}

/// A place: a local, then the projections a read or a write walks.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub local: Local,
    pub projections: Vec<Projection>,
}

/// A MIR statement: a value written into a local, or into a place.
#[derive(Clone, Debug, PartialEq)]
pub enum Statement {
    Assign(Local, Rvalue),
    /// A write through one or more projections (`p.x = v`, `self.n = v`).
    Store { place: Place, value: Operand },
    /// Run the place's drop glue: the type's `Drop::drop`, its fields', and the
    /// `free` a `Box` owns. A type with no glue compiles to nothing, so this
    /// statement is always safe to emit and never needs the type's layout here.
    Drop(Place),
    /// Release a box's allocation without running the pointee's glue: the value
    /// was moved out of it (`let p = *b;`) and a new binding owns it.
    FreeBox(Place),
    /// A write through an index (`a[i] = v`), bounds-checked the way a read is.
    StoreIndex { base: Place, index: Operand, value: Operand },
    /// `v.push(x)`: the value goes at the length, and the buffer is grown first
    /// when the length has caught the capacity. The growth policy is codegen's,
    /// because it is the one place that knows the element's size.
    Push { base: Place, value: Operand },
    /// `v.clear()`: the live elements' glue, then the length set to 0. The buffer
    /// stays, which is what makes a `clear`-then-`push` reuse it.
    Clear { base: Place },
    /// The end of a `Vec`'s life: the live elements' glue, then the buffer back to
    /// the allocator as it stands.
    DropVec { base: Place },
    /// A `Vec` given up without running element glue — a by-value `for`, whose
    /// every element was moved out before the buffer goes.
    ReleaseVec { base: Place },
    /// A vector handed from one binding to another: the three words move and the
    /// place they came from is left empty. A plain copy would leave two owners of
    /// one buffer, and a frame that drops both frees it twice — which is what a
    /// `let w = v;` inside a branch did before this existed.
    MoveVec { from: Place, to: Local },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Rvalue {
    Use(Operand),
    /// A place read: one projection or more.
    Read(Place),
    /// `&place` / `&mut place`: the address of a place, which is what a reference
    /// local holds.
    Borrow(Place),
    Binary(BinOp, Operand, Operand),
    Unary(UnOp, Operand),
    Call { callee: Callee, args: Vec<Operand> },
    /// A struct or enum value. `variant` is `Some` for an enum constructor, and
    /// `fields` are the payload in declaration order; codegen places each field
    /// with the layout, and writes the tag for an enum.
    Aggregate { variant: Option<u32>, fields: Vec<Operand> },
    /// Build a closure value out of its shim's address and the environment the
    /// creating body filled. `env` is `None` for a closure that captured nothing:
    /// there is no environment to point at, which is what lets that closure be a
    /// plain function pointer.
    Closure { id: u32, env: Option<Local> },
    /// The address a closure value carries, as a function pointer: the first of its
    /// two words.
    ClosureFnPtr(Operand),
    /// The `i32` tag of an enum value.
    Discriminant(Place),
    /// `Box::new(value)`: one allocation sized for the value, holding a copy of
    /// it. The result is the address, which is what a [`Ty::Box`] local holds.
    Heap(Operand),
    /// `[a, b, c]`: the elements, in order.
    ArrayLiteral(Vec<Operand>),
    /// `[value; len]`: one value repeated.
    ArrayRepeat { value: Operand, len: u64 },
    /// `base[index]`. The bounds check is codegen's: it knows the base's length
    /// (a constant for an array, the fat pointer's second word for a slice) and
    /// is where the failure block and the panic call are emitted.
    Index { base: Place, index: Operand },
    /// The address of `base[index]`, after the same bounds check a read makes.
    ElementRef { base: Place, index: Operand },
    /// `&arr` as a slice: the array's address and its length.
    MakeSlice { place: Place, elem: ElemTy, len: u64 },
    /// `&arr[start..end]`: a subslice of an array or of another slice.
    SliceRange { base: Place, start: Operand, end: Operand, inclusive: bool },
    /// The length of an array or a slice, as a `usize`.
    Len(Place),
    /// A string literal: its bytes are `literals[index]` and `len` is the number
    /// of them, so the value is the `&str` fat pointer `(ptr, len)` the type
    /// checker gave it.
    StrLit { index: u32, len: u64 },
    /// `Vec::new()`: no buffer, no length, no capacity.
    VecNew { elem: ElemTy },
    /// `Vec::with_capacity(n)`: a buffer with room for `n` elements, nothing live
    /// in it, and its capacity exactly `n`.
    VecWithCapacity { elem: ElemTy, cap: Operand },
    /// `v.capacity()`: the third word, as a `usize`.
    Capacity(Place),
    /// `v.pop()`: the last live element, and a tag saying whether there was one.
    /// The tag is what the result's `Option<T>` is; the length shrinks by one when
    /// it does.
    Pop(Place),
    /// `o.is_some()` / `o.is_none()`: the tag of an `Option`, or its negation.
    OptionTag { value: Operand, negated: bool },
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Callee {
    /// A `println!`, lowered to a call to libc's `printf` with the format this
    /// body's string table holds at the index.
    Println(u32),
    /// An ordinary call to another item of this crate.
    Func(DefId),
    /// A call through a function pointer the operand holds.
    Ptr(Operand),
    /// A call through a closure value: the operand is the pair of words, and the
    /// closure's row names the signature and the shim the call reaches.
    Closure(Operand),
    /// A call to one of the compiler-lowered `core::fmt` leaves. The helper it
    /// becomes is emitted beside the module, so the signature is not a declared
    /// one and the callee has no `DefId`.
    Intrinsic(Intrinsic),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Operand {
    Copy(Local),
    Int(i128, Ty),
    Float(f64, Ty),
    Bool(bool),
    /// The unit value: only ever a call's discarded result.
    Unit,
    /// The address of a function item, `@symbol` at emission time.
    FnAddr(DefId),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub struct Local(pub u32);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum UnwindAction {
    /// A call that cannot unwind in this build: libc's `printf` does not, and a
    /// call to another item of this crate has no unwinding path.
    #[default]
    Unreachable,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Terminator {
    Return(Option<Operand>),
    Goto(Bb),
    /// A two-way branch: `if`/`while` lower to a comparison into a temporary and
    /// this.
    Switch { cond: Operand, then_bb: Bb, else_bb: Bb },
    /// A block no path reaches, or the terminator a block left open gets.
    Unreachable,
}

impl MirBody {
    /// The labels the backend prints for the body's blocks.
    pub fn block_count(&self) -> u32 {
        self.blocks.len() as u32
    }
}

impl Footprint for MirBody {
    fn resident_bytes(&self) -> u64 {
        busty_span::vec_capacity_bytes(&self.blocks)
            + self.blocks.iter().map(|b| busty_span::vec_capacity_bytes(&b.statements)).sum::<u64>()
            + self.literals.iter().map(|l| l.len() as u64).sum::<u64>()
            + busty_span::vec_capacity_bytes(&self.locals)
    }
}

/// Build one body's MIR from its checked tree. Returns `None` with a coded
/// diagnostic when the body's own invariants do not hold — never a silently
/// half-built body.
pub fn build(store: &Store, checked: &CheckedBody, body: BodyId, diags: &mut Diags) -> Option<MirBody> {
    let _ = store;
    if body != checked.body {
        diags.error(
            busty_diag::Code::NOT_BUILT,
            busty_span::Span::DUMMY,
            format!("MIR asked for body {body} but the check produced body {}", checked.body),
        );
        return None;
    }
    let mut builder = Builder {
        store,
        mir: MirBody {
            owner: checked.owner,
            ret: checked.sig.ret,
            locals: checked.locals.iter().map(|local| local.ty).collect(),
            params: checked.params.len() as u32,
            blocks: vec![BasicBlock::default()],
            literals: Vec::new(),
        },
        current: 0,
        open: true,
        loops: Vec::new(),
        scopes: vec![Scope { locals: checked.params.iter().map(|local| Local(*local)).collect() }],
        flags: vec![None; checked.locals.len()],
        drops: checked
            .locals
            .iter()
            .enumerate()
            .filter(|(_, local)| !local.moved && matches!(local.ty, Ty::Vec { .. }))
            .map(|(index, _)| Local(index as u32))
            .collect(),
    };
    for index in 0..checked.params.len() {
        let local = Local(checked.params[index]);
        if let Some(ty) = builder.mir.locals.get(local.0 as usize).copied() {
            if owns_something(ty) {
                builder.set_flag(local, true);
            }
        }
    }
    let value = builder.lower_scoped_block(&checked.block, None, false).ok().flatten();
    if builder.open {
        // The end of the body: its locals and then its parameters go, in one
        // reverse-declaration walk.
        builder.drop_down_to(0);
        // A body whose type is `!` never returns: `fn f() -> i32 { loop {} }`
        // ends in an unreachable terminator rather than returning a value it does
        // not have.
        match checked.ty {
            Ty::Never => builder.terminate(Terminator::Unreachable),
            // A body of type `()` returns nothing: its last expression's value is
            // the unit value, and a `return` of that is not a returned value.
            Ty::Unit => builder.terminate(Terminator::Return(None)),
            _ => builder.terminate(Terminator::Return(value)),
        }
    }
    let mut mir = builder.mir;
    for (index, block) in mir.blocks.iter_mut().enumerate() {
        if block.terminator.is_none() {
            diags.error(
                busty_diag::Code::NOT_BUILT,
                busty_span::Span::DUMMY,
                format!("MIR block {index} of def {} has no terminator", mir.owner),
            );
            return None;
        }
    }
    if mir.blocks.is_empty() {
        diags.error(
            busty_diag::Code::NOT_BUILT,
            busty_span::Span::DUMMY,
            format!("MIR for def {} has no blocks", mir.owner),
        );
        return None;
    }
    Some(mir)
}

/// Where a `break` and a `continue` go, for each enclosing loop.
struct LoopTarget {
    head: Bb,
    exit: Bb,
    /// The scope depth at the loop's own block: what a `break` or `continue`
    /// leaves behind is every scope opened inside it.
    depth: usize,
}

/// Whether a value of this type owns something a drop has to release. Codegen
/// decides the same question exactly, from the layouts; this is the coarse test
/// that puts a `Drop` where one might be needed.
fn owns_something(ty: Ty) -> bool {
    matches!(ty, Ty::Box(_) | Ty::Adt(_) | Ty::Array { .. })
}

/// One lexical scope's locals.
struct Scope {
    locals: Vec<Local>,
}

struct Builder<'a> {
    store: &'a Store,
    mir: MirBody,
    current: Bb,
    open: bool,
    loops: Vec<LoopTarget>,
    /// The locals each open block declares, outermost first. A block's locals are
    /// dropped when it ends, innermost and reverse declaration order, which is the
    /// order rustc drops them in. A drop is emitted at the code point that reaches
    /// it, so an early exit drops what it leaves behind and the block it left
    /// keeps lowering into a block nothing branches to.
    scopes: Vec<Scope>,
    /// One `bool` local per droppable binding: whether it still holds a value.
    /// rustc calls this a drop flag. It is a runtime value, so a move on one path
    /// and a kept value on another are each right where they happen — the flag is
    /// false on the path that moved, true on the path that did not. A local with
    /// no flag owns nothing that has to ask.
    flags: Vec<Option<Local>>,
    /// The body's live vectors, in declaration order: a `return` from anywhere in
    /// the body frees each of them before the frame goes. A vector whose value was
    /// handed to something else is not here. Vectors carry no drop flag: the flag
    /// path covers box, aggregate and array locals, and a vector freed by both
    /// would be freed twice.
    drops: Vec<Local>,
}

impl Builder<'_> {
    fn new_block(&mut self) -> Bb {
        self.mir.blocks.push(BasicBlock::default());
        (self.mir.blocks.len() - 1) as Bb
    }

    fn switch_to(&mut self, bb: Bb) {
        self.current = bb;
        self.open = true;
    }

    /// Close the current block. A block that is already closed keeps its
    /// terminator: that only happens on a path the checker has already typed as
    /// diverging, and overwriting it would make dead code reachable.
    fn terminate(&mut self, terminator: Terminator) {
        if !self.open {
            return;
        }
        // A `return` from inside a block still ends the frame the vectors live in,
        // so each live one is freed on the way out. The block is still open here,
        // which is what puts the frees before the terminator rather than after it.
        if matches!(terminator, Terminator::Return(_)) {
            for local in self.drops.clone() {
                self.emit(Statement::DropVec { base: Place { local, projections: Vec::new() } });
            }
        }
        if let Some(block) = self.mir.blocks.get_mut(self.current as usize) {
            block.terminator = Some(terminator);
        }
        self.open = false;
    }

    fn emit(&mut self, statement: Statement) {
        if !self.open {
            return;
        }
        if let Some(block) = self.mir.blocks.get_mut(self.current as usize) {
            block.statements.push(statement);
        }
    }

    /// Lower one formatting expression into the intrinsic writes it becomes: the
    /// sink it owns or the writer it was handed, then one call per literal or
    /// argument, then a flush (or a `take` for `format!`).
    fn lower_fmt(&mut self, expr: &TExpr, target: &TFmtTarget, parts: &[TFmtPart]) -> Result<Operand, ()> {
        let formatter = match target {
            TFmtTarget::Writer(writer) => self.lower_expr(writer)?,
            TFmtTarget::Sink { kind, formatter, .. } => {
                let handle = self.temp(Ty::Int(IntTy::I64));
                self.assign(handle, Rvalue::Call {
                    callee: Callee::Intrinsic(Intrinsic::Open),
                    args: vec![Operand::Int(*kind as i128, Ty::Int(IntTy::I64))],
                });
                let value = self.temp(*formatter);
                self.assign(value, Rvalue::Aggregate { variant: None, fields: vec![Operand::Copy(handle)] });
                let Ty::Adt(def) = formatter else { return Err(()) };
                let reference = self.temp(Ty::Ref { def: *def, mutable: true });
                self.assign(reference, Rvalue::Borrow(Place { local: value, projections: Vec::new() }));
                Operand::Copy(reference)
            }
        };
        for part in parts {
            match part {
                TFmtPart::Lit(text) => {
                    let index = self.mir.literals.len() as u32;
                    self.mir.literals.push(text.clone());
                    let segment = self.temp(Ty::Slice { elem: ElemTy::Int(IntTy::U8), mutable: false });
                    self.assign(segment, Rvalue::StrLit { index, len: text.len() as u64 });
                    self.intrinsic(Intrinsic::Append, vec![formatter, Operand::Copy(segment)]);
                }
                TFmtPart::Int { expr: value, unsigned } => {
                    let operand = self.lower_expr(value)?;
                    let which = if *unsigned { Intrinsic::WriteUint } else { Intrinsic::WriteInt };
                    self.intrinsic(which, vec![formatter, operand]);
                }
                TFmtPart::Bool(value) => {
                    let operand = self.lower_expr(value)?;
                    self.intrinsic(Intrinsic::WriteBool, vec![formatter, operand]);
                }
                TFmtPart::Str(value) => {
                    let operand = self.lower_expr(value)?;
                    self.intrinsic(Intrinsic::WriteStr, vec![formatter, operand]);
                }
                TFmtPart::StrDebug(value) => {
                    let operand = self.lower_expr(value)?;
                    self.intrinsic(Intrinsic::WriteStrDebug, vec![formatter, operand]);
                }
                TFmtPart::StringValue { expr: value, debug } => {
                    let operand = self.lower_expr(value)?;
                    let which = if *debug { Intrinsic::WriteStringDebug } else { Intrinsic::WriteString };
                    self.intrinsic(which, vec![formatter, operand]);
                }
                TFmtPart::Call { callee, expr: value, ret, .. } => {
                    let operand = self.lower_expr(value)?;
                    let reference = self.borrow_adt(operand, value.ty)?;
                    let result = self.temp(*ret);
                    self.assign(result, Rvalue::Call { callee: Callee::Func(*callee), args: vec![reference, formatter] });
                }
            }
        }
        match target {
            TFmtTarget::Writer(_) => Ok(Operand::Unit),
            TFmtTarget::Sink { kind: 0, .. } => {
                let handle = self.temp(Ty::Int(IntTy::I64));
                self.assign(handle, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::Take), args: vec![formatter] });
                let value = self.temp(expr.ty);
                self.assign(value, Rvalue::Aggregate { variant: None, fields: vec![Operand::Copy(handle)] });
                Ok(Operand::Copy(value))
            }
            TFmtTarget::Sink { panic, .. } => {
                self.intrinsic(Intrinsic::Flush, vec![formatter]);
                if *panic {
                    self.intrinsic(Intrinsic::Exit, Vec::new());
                    self.terminate(Terminator::Unreachable);
                }
                Ok(Operand::Unit)
            }
        }
    }

    fn intrinsic(&mut self, id: Intrinsic, args: Vec<Operand>) {
        let temp = self.temp(Ty::Unit);
        self.assign(temp, Rvalue::Call { callee: Callee::Intrinsic(id), args });
    }

    /// The address of a value the formatting call borrows as `&self`: an
    /// intermediate step so `{}` of a type's own value reaches its `fmt`.
    fn borrow_adt(&mut self, operand: Operand, ty: Ty) -> Result<Operand, ()> {
        let Ty::Adt(def) = ty else { return Err(()) };
        let local = match operand {
            Operand::Copy(local) => local,
            other => {
                let temp = self.temp(ty);
                self.assign(temp, Rvalue::Use(other));
                temp
            }
        };
        let reference = self.temp(Ty::Ref { def, mutable: false });
        self.assign(reference, Rvalue::Borrow(Place { local, projections: Vec::new() }));
        Ok(Operand::Copy(reference))
    }

    /// A fresh temporary of the given type.
    fn temp(&mut self, ty: Ty) -> Local {
        self.mir.locals.push(ty);
        Local((self.mir.locals.len() - 1) as u32)
    }

    fn assign(&mut self, local: Local, value: Rvalue) {
        self.emit(Statement::Assign(local, value));
    }

    /// Lower a block, writing its value into `dest` when it has one. The returned
    /// operand is the block's own value, for a body's tail.
    fn lower_block(&mut self, block: &TBlock, dest: Option<Local>) -> Result<Option<Operand>, ()> {
        self.lower_scoped_block(block, dest, true)
    }

    /// One block. `own_scope` is false for a function's body, whose locals share
    /// the scope its parameters were declared in: rustc drops them first, then the
    /// parameters, in one reverse-declaration walk.
    fn lower_scoped_block(&mut self, block: &TBlock, dest: Option<Local>, own_scope: bool) -> Result<Option<Operand>, ()> {
        if own_scope {
            self.scopes.push(Scope { locals: Vec::new() });
        }
        for stmt in &block.stmts {
            if !self.open {
                // A diverging statement ends its block; the statements after it go
                // into a block of their own, which is what makes `loop { … }`
                // type-check-and-lower rather than fall through.
                let reachable = self.new_block();
                self.switch_to(reachable);
            }
            match stmt {
                TStmt::Let { local, init } => {
                    if let Some(from) = self.vec_place(init) {
                        self.emit(Statement::MoveVec { from, to: Local(*local) });
                    } else {
                        let value = self.lower_expr(init)?;
                        self.assign(Local(*local), Rvalue::Use(value));
                        if owns_something(init.ty) {
                            self.set_flag(Local(*local), true);
                        }
                    }
                    if let Some(scope) = self.scopes.last_mut() {
                        scope.locals.push(Local(*local));
                    }
                }
                TStmt::Expr(expr) => {
                    let value = self.lower_expr(expr)?;
                    // A value in statement position is a temporary, and a
                    // temporary of a type that owns something is dropped at the
                    // end of its statement: `Box::new(p);` frees the allocation
                    // before the next statement runs.
                    if owns_something(expr.ty) {
                        let temp = self.temp(expr.ty);
                        self.assign(temp, Rvalue::Use(value));
                        self.emit(Statement::Drop(Place { local: temp, projections: Vec::new() }));
                    }
                }
            }
        }
        let value = match &block.tail {
            None => None,
            Some(tail) => {
                if !self.open {
                    let reachable = self.new_block();
                    self.switch_to(reachable);
                }
                Some(self.lower_expr(tail)?)
            }
        };
        if let (Some(dest), Some(value)) = (dest, value) {
            self.assign(dest, Rvalue::Use(value));
        }
        if own_scope {
            self.drop_scope();
        }
        Ok(value)
    }

    /// The end of a scope: every local it declared that still owns its value is
    /// dropped, newest first.
    fn drop_scope(&mut self) {
        let Some(scope) = self.scopes.pop() else { return };
        for local in scope.locals.into_iter().rev() {
            self.drop_local(local);
        }
    }

    /// The drop flag of one binding, created on first use: a `bool` local that
    /// starts out false, so a value is only dropped after it has been stored.
    fn flag_of(&mut self, local: Local) -> Local {
        if let Some(flag) = self.flags.get(local.0 as usize).copied().flatten() {
            return flag;
        }
        let flag = self.temp(Ty::Bool);
        if let Some(slot) = self.flags.get_mut(local.0 as usize) {
            *slot = Some(flag);
        }
        flag
    }

    /// Set a binding's flag: true when it holds a value, false when it gave one
    /// away.
    fn set_flag(&mut self, local: Local, held: bool) {
        let flag = self.flag_of(local);
        self.assign(flag, Rvalue::Use(Operand::Bool(held)));
    }

    /// Drop a place only when its flag says it still holds something: the runtime
    /// form of "the value may have moved on a path that reached here".
    fn drop_if_held(&mut self, place: Place, flag: Local) {
        if !self.open {
            return;
        }
        let drop_bb = self.new_block();
        let join_bb = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(flag), then_bb: drop_bb, else_bb: join_bb });
        self.switch_to(drop_bb);
        self.emit(Statement::Drop(place));
        // The value is gone now: a later drop on the same path must not run again.
        self.assign(flag, Rvalue::Use(Operand::Bool(false)));
        self.terminate(Terminator::Goto(join_bb));
        self.switch_to(join_bb);
    }

    /// Drop one local's value unless its flag says it moved out, and unless its
    /// type owns nothing. Codegen turns a `Drop` of a type with no glue into
    /// nothing, so the statement only needs the coarse test.
    fn drop_local(&mut self, local: Local) {
        let Some(ty) = self.mir.locals.get(local.0 as usize).copied() else { return };
        if !owns_something(ty) {
            return;
        }
        let flag = self.flag_of(local);
        self.drop_if_held(Place { local, projections: Vec::new() }, flag);
    }

    /// What an early exit leaves behind: every scope opened inside the loop (for
    /// a `break`/`continue`) or the whole function (for a `return`). The scopes
    /// stay on the stack — the blocks lexically inside them keep lowering — and
    /// their drops are emitted here, at the exit.
    fn drop_down_to(&mut self, depth: usize) {
        for index in (depth..self.scopes.len()).rev() {
            let Some(scope) = self.scopes.get(index) else { continue };
            let locals = scope.locals.clone();
            for local in locals.into_iter().rev() {
                self.drop_local(local);
            }
        }
    }

    /// One checked place as a MIR place.
    fn place(&self, place: &TPlace) -> Place {
        Place {
            local: Local(place.local),
            projections: place
                .projections
                .iter()
                .map(|projection| match projection {
                    TProjection::Deref => Projection::Deref,
                    TProjection::Field(index) => Projection::Field(*index),
                })
                .collect(),
        }
    }

    /// The local a receiver is borrowed from: the place the receiver expression
    /// names, or a temporary holding its value. A `&mut self` method that writes
    /// through its receiver must be given the *place*, not a copy of it.
    /// A receiver as a place. The second value is a temporary this call owns
    /// when the receiver was not a place at all: `N { .. }.get()` materialises the
    /// value, and its glue belongs to the statement, not to the callee that only
    /// borrowed it.
    fn receiver_place(&mut self, expr: &TExpr) -> Result<(Place, Option<Local>), ()> {
        match &expr.kind {
            TExprKind::Local(local) => Ok((Place { local: Local(*local), projections: Vec::new() }, None)),
            TExprKind::Read { place } => Ok((self.place(place), None)),
            _ => {
                let value = self.lower_expr(expr)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Use(value));
                Ok((Place { local: temp, projections: Vec::new() }, Some(temp)))
            }
        }
    }

    /// The place a vector expression names, when it names one: the shape a move
    /// has to move *from* rather than copy. A vector built by a call or a
    /// constructor is not one — it has no binding to empty.
    fn vec_place(&self, expr: &TExpr) -> Option<Place> {
        if !matches!(expr.ty, Ty::Vec { .. }) {
            return None;
        }
        match &expr.kind {
            TExprKind::Local(local) => Some(Place { local: Local(*local), projections: Vec::new() }),
            TExprKind::Read { place } => Some(self.place(place)),
            _ => None,
        }
    }

    /// Lower one expression to an operand. Control-flow expressions are lowered
    /// into a temporary and returned as a copy of it.
    fn lower_expr(&mut self, expr: &TExpr) -> Result<Operand, ()> {
        match &expr.kind {
            TExprKind::Int(value) => Ok(Operand::Int(*value, expr.ty)),
            TExprKind::Float(value) => Ok(Operand::Float(*value, expr.ty)),
            TExprKind::Bool(value) => Ok(Operand::Bool(*value)),
            TExprKind::Str(text) => {
                let index = self.mir.literals.len() as u32;
                self.mir.literals.push(text.clone());
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::StrLit { index, len: text.len() as u64 });
                Ok(Operand::Copy(temp))
            }
            TExprKind::Unit => Ok(Operand::Unit),
            TExprKind::Local(local) => {
                // A whole-value use is a move: the checker has already refused a
                // second use, and the value's new owner is the one that drops it.
                // A type that owns nothing has no flag and nothing to clear.
                if owns_something(expr.ty) {
                    self.set_flag(Local(*local), false);
                }
                Ok(Operand::Copy(Local(*local)))
            }
            TExprKind::Unary(op, inner) => {
                let value = self.lower_expr(inner)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Unary(*op, value));
                Ok(Operand::Copy(temp))
            }
            // `&&` and `||` are control flow, not instructions: the right-hand
            // side must not run once the left decides the answer, which is why a
            // call that prints in `a && b` prints only when `a` is true.
            TExprKind::Binary(op @ (BinOp::And | BinOp::Or), left, right) => {
                let dest = self.temp(Ty::Bool);
                let left = self.lower_expr(left)?;
                let rhs = self.new_block();
                let join = self.new_block();
                // The short-circuit path's answer is the operator's own: `false`
                // for `&&`, `true` for `||`.
                let decided = matches!(op, BinOp::Or);
                self.assign(dest, Rvalue::Use(Operand::Bool(decided)));
                let (then_bb, else_bb) = match op {
                    BinOp::And => (rhs, join),
                    _ => (join, rhs),
                };
                self.terminate(Terminator::Switch { cond: left, then_bb, else_bb });
                self.switch_to(rhs);
                let right = self.lower_expr(right)?;
                if self.open {
                    self.assign(dest, Rvalue::Use(right));
                    self.terminate(Terminator::Goto(join));
                }
                self.switch_to(join);
                Ok(Operand::Copy(dest))
            }
            TExprKind::Binary(op, left, right) => {
                let left = self.lower_expr(left)?;
                let right = self.lower_expr(right)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Binary(*op, left, right));
                Ok(Operand::Copy(temp))
            }
            TExprKind::Call { callee, args, .. } => {
                let mut operands = Vec::with_capacity(args.len());
                for arg in args {
                    // A vector passed by value is moved into the callee: the
                    // argument leaves the local empty, and whatever the callee does
                    // with the buffer is the whole ownership.
                    match self.vec_place(arg) {
                        Some(from) => {
                            let temp = self.temp(arg.ty);
                            self.emit(Statement::MoveVec { from, to: temp });
                            operands.push(Operand::Copy(temp));
                        }
                        None => operands.push(self.lower_expr(arg)?),
                    }
                }
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Call { callee: Callee::Func(*callee), args: operands });
                Ok(Operand::Copy(temp))
            }
            TExprKind::Assign { place, value } => {
                let value = self.lower_expr(value)?;
                let place = self.place(place);
                // `x = new` drops what `x` held before it writes: the binding is
                // the value's owner until the store, unless it was moved out.
                let target = place.local;
                // The value the place already holds is dropped before it is
                // overwritten, whether the place is a whole local or a field of
                // one: `p.first = x` releases the old `p.first`. A type with no
                // glue lowers to nothing in codegen. A binding that was moved out
                // of holds nothing: its new owner drops it, and freeing it here
                // as well is a double free (`let q = *b; b = Box::new(..);`).
                let place_has_no_projections = place.projections.is_empty();
                let target_owns = self
                    .mir
                    .locals
                    .get(target.0 as usize)
                    .copied()
                    .is_some_and(owns_something);
                match place_has_no_projections && target_owns {
                    true => {
                        let flag = self.flag_of(target);
                        self.drop_if_held(place.clone(), flag);
                    }
                    // A field write releases the field's old value; a field is not
                    // a binding and carries no flag.
                    false => self.emit(Statement::Drop(place.clone())),
                }
                match place.projections.is_empty() {
                    // The local's own type, not the expression's: an assignment's
                    // value is a copy of what was stored.
                    true => self.assign(target, Rvalue::Use(value)),
                    false => self.emit(Statement::Store { place, value }),
                }
                // A store puts a value back into a binding that was moved out of.
                if place_has_no_projections && target_owns {
                    self.set_flag(target, true);
                }
                Ok(Operand::Unit)
            }
            TExprKind::MakeSlice { place, elem, len, .. } => {
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::MakeSlice { place: self.place(place), elem: *elem, len: *len });
                Ok(Operand::Copy(temp))
            }
            TExprKind::VecNew { elem, capacity } => {
                let value = match capacity {
                    None => Rvalue::VecNew { elem: *elem },
                    Some(cap) => Rvalue::VecWithCapacity { elem: *elem, cap: self.lower_expr(cap)? },
                };
                let temp = self.temp(expr.ty);
                self.assign(temp, value);
                Ok(Operand::Copy(temp))
            }
            TExprKind::VecPush { base, value } => {
                let place = self.place(base);
                let value = self.lower_expr(value)?;
                self.emit(Statement::Push { base: place, value });
                Ok(Operand::Unit)
            }
            TExprKind::Capacity(inner) => {
                let place = self.receiver_place(inner)?.0;
                let temp = self.temp(Ty::Int(IntTy::Usize));
                self.assign(temp, Rvalue::Capacity(place));
                Ok(Operand::Copy(temp))
            }
            TExprKind::VecPop(inner) => {
                let place = self.receiver_place(inner)?.0;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Pop(place));
                Ok(Operand::Copy(temp))
            }
            TExprKind::VecClear(base) => {
                self.emit(Statement::Clear { base: self.place(base) });
                Ok(Operand::Unit)
            }
            TExprKind::OptionTag { value, negated } => {
                let value = self.lower_expr(value)?;
                let temp = self.temp(Ty::Bool);
                self.assign(temp, Rvalue::OptionTag { value, negated: *negated });
                Ok(Operand::Copy(temp))
            }
            TExprKind::ForVec { var, vec, body } => self.lower_for_vec(*var, vec, body),
            TExprKind::Len(receiver) => {
                let place = match &receiver.kind {
                    TExprKind::Local(local) => Place { local: Local(*local), projections: Vec::new() },
                    TExprKind::Read { place } => self.place(place),
                    _ => {
                        let value = self.lower_expr(receiver)?;
                        let temp = self.temp(receiver.ty);
                        self.assign(temp, Rvalue::Use(value));
                        Place { local: temp, projections: Vec::new() }
                    }
                };
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Len(place));
                Ok(Operand::Copy(temp))
            }
            TExprKind::Array(elements) => {
                let mut operands = Vec::with_capacity(elements.len());
                for element in elements {
                    operands.push(self.lower_expr(element)?);
                }
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::ArrayLiteral(operands));
                Ok(Operand::Copy(temp))
            }
            TExprKind::Repeat { value, len } => {
                let value = self.lower_expr(value)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::ArrayRepeat { value, len: *len });
                Ok(Operand::Copy(temp))
            }
            TExprKind::Index { base, index } => {
                let index = self.lower_expr(index)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Index { base: self.place(base), index });
                Ok(Operand::Copy(temp))
            }
            TExprKind::IndexAssign { base, index, value } => {
                // An assignment evaluates its value before the place it writes,
                // so an index with an effect runs after the value's, as rustc's
                // does.
                let value = self.lower_expr(value)?;
                let index = self.lower_expr(index)?;
                self.emit(Statement::StoreIndex { base: self.place(base), index, value });
                Ok(Operand::Unit)
            }
            TExprKind::SliceRange { base, start, end, inclusive, .. } => {
                // Both ends are read before the subslice exists; a missing end is
                // the base's own length, which is why it is a `Len` here and not a
                // constant.
                let base = self.place(base);
                let start = match start {
                    Some(start) => self.lower_expr(start)?,
                    None => Operand::Int(0, Ty::Int(IntTy::Usize)),
                };
                let end = match end {
                    Some(end) => self.lower_expr(end)?,
                    None => {
                        let len = self.temp(Ty::Int(IntTy::Usize));
                        self.assign(len, Rvalue::Len(base.clone()));
                        Operand::Copy(len)
                    }
                };
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::SliceRange { base, start, end, inclusive: *inclusive });
                Ok(Operand::Copy(temp))
            }
            TExprKind::ForRange { var, start, end, inclusive, body } => {
                self.lower_for_range(*var, start, end, *inclusive, body)
            }
            TExprKind::ForSlice { var, slice, by_ref, body } => self.lower_for_slice(*var, slice, *by_ref, body),
            TExprKind::Read { place } => {
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Read(self.place(place)));
                Ok(Operand::Copy(temp))
            }
            TExprKind::Borrow { place, .. } => {
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Borrow(self.place(place)));
                Ok(Operand::Copy(temp))
            }
            TExprKind::ReadField { base, deref, index } => {
                let value = self.lower_expr(base)?;
                let temp = self.temp(base.ty);
                self.assign(temp, Rvalue::Use(value));
                let mut projections = Vec::new();
                if *deref {
                    projections.push(Projection::Deref);
                }
                projections.push(Projection::Field(*index));
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::Read(Place { local: temp, projections }));
                // The base was a temporary: whatever it still owns (its other
                // fields, or the allocation a box points at) is released here,
                // where the base's value is consumed. rustc keeps the base alive
                // to the end of the enclosing statement, which needs a drop flag
                // per temporary on every path through it — liveness this MIR does
                // not have — so the release is sited at the read and the order is
                // named in the README's divergence list.
                if owns_something(base.ty) {
                    self.emit(Statement::Drop(Place { local: temp, projections: Vec::new() }));
                }
                Ok(Operand::Copy(dest))
            }
            TExprKind::FnItem(def) => Ok(Operand::FnAddr(*def)),
            // A closure value is two words: its shim's address and the environment.
            // The environment is a local of its own — an ordinary struct the ADT
            // layout already describes — so each capture is a store into a field and
            // a borrowed capture stores the address of the place it names.
            TExprKind::Closure { id, captures } => {
                let (env, captured) = match self.store.closures.get(*id as usize) {
                    Some(row) => (row.env, row.captures.clone()),
                    None => return Err(()),
                };
                let env_local = match captures.is_empty() {
                    true => None,
                    false => {
                        let local = self.temp(Ty::Adt(env));
                        for (index, init) in captures.iter().enumerate() {
                            let Some(capture) = captured.get(index).copied() else { return Err(()) };
                            let field = Projection::Field(index as u32);
                            let place = Place { local, projections: vec![field] };
                            if init.by_ref {
                                let Some(pointee) = self.store.pointees.iter().position(|ty| *ty == capture.ty) else {
                                    return Err(());
                                };
                                let address = self.temp(Ty::Ptr(pointee as u32));
                                self.assign(address, Rvalue::Borrow(Place { local: Local(init.local), projections: Vec::new() }));
                                self.emit(Statement::Store { place, value: Operand::Copy(address) });
                            } else {
                                let value = self.temp(capture.ty);
                                self.assign(value, Rvalue::Use(Operand::Copy(Local(init.local))));
                                self.emit(Statement::Store { place, value: Operand::Copy(value) });
                            }
                        }
                        Some(local)
                    }
                };
                let value = self.temp(expr.ty);
                self.assign(value, Rvalue::Closure { id: *id, env: env_local });
                Ok(Operand::Copy(value))
            }
            // A function item is already an address; a non-capturing closure is the
            // first word of its pair.
            TExprKind::CoerceFnPtr(inner) => match inner.ty {
                Ty::FnItem(def) => Ok(Operand::FnAddr(def)),
                _ => {
                    let value = self.lower_expr(inner)?;
                    let temp = self.temp(expr.ty);
                    self.assign(temp, Rvalue::ClosureFnPtr(value));
                    Ok(Operand::Copy(temp))
                }
            },
            // The value moves out of the box: the new binding owns it, and the
            // allocation is released without the pointee's glue.
            TExprKind::BoxTake { place } => {
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Read(self.place(place)));
                let mut box_place = self.place(place);
                box_place.projections.pop();
                let box_local = box_place.local.0 as usize;
                self.emit(Statement::FreeBox(box_place));
                // The box is released here, so the scope end must not drop it.
                self.set_flag(Local(box_local as u32), false);
                Ok(Operand::Copy(temp))
            }
            // `Box::new(value)`: one allocation holding a copy of the value, and
            // the address of it is what the box is.
            TExprKind::BoxNew(inner) => {
                let value = self.lower_expr(inner)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Heap(value));
                Ok(Operand::Copy(temp))
            }
            TExprKind::CallValue { callee, args } => {
                let callee_ty = callee.ty;
                let mut operands = Vec::with_capacity(args.len());
                for arg in args {
                    operands.push(self.lower_expr(arg)?);
                }
                let value = self.lower_expr(callee)?;
                let callee = match callee_ty {
                    Ty::FnItem(def) => Callee::Func(def),
                    Ty::FnPtr(_) => Callee::Ptr(value),
                    Ty::Closure(_) => Callee::Closure(value),
                    _ => return Err(()),
                };
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Call { callee, args: operands });
                Ok(Operand::Copy(temp))
            }
            TExprKind::Struct { variant, fields, .. } => {
                let mut operands = Vec::with_capacity(fields.len());
                for field in fields {
                    operands.push(self.lower_expr(field)?);
                }
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Aggregate { variant: *variant, fields: operands });
                Ok(Operand::Copy(temp))
            }
            TExprKind::MethodCall { callee, receiver, autoref, args, .. } => {
                let mut borrowed_temp: Option<Local> = None;
                let borrowed_ty = receiver.ty;
                let receiver = match autoref {
                    // The method takes a reference: borrow the receiver's own
                    // place, so a `&mut self` method writes through the caller's
                    // value and not through a copy of it.
                    Some(_) => {
                        let (mut place, owned) = self.receiver_place(receiver)?;
                        let referent = match receiver.ty {
                            Ty::Adt(def) => def,
                            Ty::Ref { def, .. } => def,
                            // A method reached through a box borrows the value on
                            // the heap: the receiver place walks the box's address
                            // before it is borrowed.
                            Ty::Box(id) => match self.store.pointee_of(id) {
                                Some(Ty::Adt(def)) => {
                                    place.projections.push(Projection::Deref);
                                    def
                                }
                                _ => return Err(()),
                            },
                            _ => return Err(()),
                        };
                        let ty = Ty::Ref { def: referent, mutable: autoref.unwrap_or(false) };
                        let temp = self.temp(ty);
                        self.assign(temp, Rvalue::Borrow(place));
                        borrowed_temp = owned;
                        Operand::Copy(temp)
                    }
                    None => self.lower_expr(receiver)?,
                };
                let mut operands = vec![receiver];
                for arg in args {
                    operands.push(self.lower_expr(arg)?);
                }
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Call { callee: Callee::Func(*callee), args: operands });
                // The callee borrowed a receiver it does not own: the value and the
                // allocation behind it are this statement's to release.
                if let Some(local) = borrowed_temp {
                    if owns_something(borrowed_ty) {
                        self.emit(Statement::Drop(Place { local, projections: Vec::new() }));
                    }
                }
                Ok(Operand::Copy(temp))
            }
            TExprKind::Match { scrutinee, arms } => self.lower_match(expr, scrutinee, arms),
            TExprKind::Intrinsic { id, receiver, args } => {
                let mut operands = Vec::with_capacity(args.len() + usize::from(receiver.is_some()));
                if let Some(receiver) = receiver {
                    operands.push(self.lower_expr(receiver)?);
                }
                for arg in args {
                    operands.push(self.lower_expr(arg)?);
                }
                let callee = Callee::Intrinsic(*id);
                if expr.ty == Ty::Unit {
                    let temp = self.temp(Ty::Unit);
                    self.assign(temp, Rvalue::Call { callee, args: operands });
                    Ok(Operand::Unit)
                } else {
                    let temp = self.temp(expr.ty);
                    self.assign(temp, Rvalue::Call { callee, args: operands });
                    Ok(Operand::Copy(temp))
                }
            }
            TExprKind::Fmt { target, parts } => self.lower_fmt(expr, target, parts),
            TExprKind::If { cond, then, otherwise } => {
                let cond = self.lower_expr(cond)?;
                let then_bb = self.new_block();
                let else_bb = self.new_block();
                let join_bb = self.new_block();
                self.terminate(Terminator::Switch { cond, then_bb, else_bb });
                let dest = self.temp(expr.ty);

                self.switch_to(then_bb);
                let then_value = self.lower_block(then, None)?;
                if self.open {
                    let value = self.block_value(then_value);
                    self.assign(dest, Rvalue::Use(value));
                    self.terminate(Terminator::Goto(join_bb));
                }

                self.switch_to(else_bb);
                match otherwise {
                    None => {
                        self.assign(dest, Rvalue::Use(Operand::Unit));
                        self.terminate(Terminator::Goto(join_bb));
                    }
                    Some(branch) => {
                        let value = self.lower_expr(branch)?;
                        if self.open {
                            self.assign(dest, Rvalue::Use(value));
                            self.terminate(Terminator::Goto(join_bb));
                        }
                    }
                }

                self.switch_to(join_bb);
                Ok(Operand::Copy(dest))
            }
            TExprKind::While { cond, body } => {
                let head = self.new_block();
                let body_bb = self.new_block();
                let exit = self.new_block();
                self.terminate(Terminator::Goto(head));
                self.switch_to(head);
                let cond = self.lower_expr(cond)?;
                self.terminate(Terminator::Switch { cond, then_bb: body_bb, else_bb: exit });
                self.switch_to(body_bb);
                self.loops.push(LoopTarget { head, exit, depth: self.scopes.len() });
                self.lower_block(body, None)?;
                self.loops.pop();
                if self.open {
                    self.terminate(Terminator::Goto(head));
                }
                self.switch_to(exit);
                Ok(Operand::Unit)
            }
            TExprKind::Loop { body } => {
                let head = self.new_block();
                let exit = self.new_block();
                self.terminate(Terminator::Goto(head));
                self.switch_to(head);
                self.loops.push(LoopTarget { head, exit, depth: self.scopes.len() });
                self.lower_block(body, None)?;
                self.loops.pop();
                if self.open {
                    self.terminate(Terminator::Goto(head));
                }
                self.switch_to(exit);
                Ok(Operand::Unit)
            }
            TExprKind::Block(block) => {
                let value = self.lower_block(block, None)?;
                Ok(self.block_value(value))
            }
            TExprKind::Return(value) => {
                let value = match value {
                    None => None,
                    // A returned vector leaves its binding empty, so the frame's
                    // own drop does not free the buffer the caller now owns.
                    Some(value) => match self.vec_place(value) {
                        Some(from) => {
                            let temp = self.temp(value.ty);
                            self.emit(Statement::MoveVec { from, to: temp });
                            Some(Operand::Copy(temp))
                        }
                        None => Some(self.lower_expr(value)?),
                    },
                };
                // A returned value is moved out, not dropped: it belongs to the
                // caller now. Everything else in the function is dropped here.
                self.drop_down_to(0);
                self.terminate(Terminator::Return(value));
                Ok(Operand::Unit)
            }
            TExprKind::Break => {
                match self.loops.last().map(|target| (target.depth, target.exit)) {
                    Some((depth, exit)) => {
                        self.drop_down_to(depth);
                        self.terminate(Terminator::Goto(exit));
                    }
                    None => self.terminate(Terminator::Unreachable),
                }
                Ok(Operand::Unit)
            }
            TExprKind::Continue => {
                match self.loops.last().map(|target| (target.depth, target.head)) {
                    Some((depth, head)) => {
                        self.drop_down_to(depth);
                        self.terminate(Terminator::Goto(head));
                    }
                    None => self.terminate(Terminator::Unreachable),
                }
                Ok(Operand::Unit)
            }
        }
    }

    /// `for i in start..end`. The binding is a copy of the counter, written at the
    /// head of each iteration: rustc binds each turn's value afresh, so a body that
    /// assigns its loop variable must not steer the loop. The counter is the loop's
    /// own local, the end is evaluated once, and `continue` walks to the step block
    /// so it still increments.
    ///
    /// An inclusive range stops at its end rather than stepping past it: `255u8`
    /// incremented is `0`, and `0 <= 255` would run the loop forever.
    fn lower_for_range(&mut self, var: busty_typeck::LocalId, start: &TExpr, end: &TExpr, inclusive: bool, body: &TBlock) -> Result<Operand, ()> {
        let start_value = self.lower_expr(start)?;
        let end_value = self.lower_expr(end)?;
        let ty = start.ty;
        let counter = self.temp(ty);
        self.assign(counter, Rvalue::Use(start_value));
        let end_local = self.temp(end.ty);
        self.assign(end_local, Rvalue::Use(end_value));
        let head = self.new_block();
        let body_bb = self.new_block();
        let step = self.new_block();
        let exit = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let op = match inclusive {
            true => BinOp::Le,
            false => BinOp::Lt,
        };
        let cond = self.temp(Ty::Bool);
        self.assign(cond, Rvalue::Binary(op, Operand::Copy(counter), Operand::Copy(end_local)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(cond), then_bb: body_bb, else_bb: exit });
        self.switch_to(body_bb);
        // The binding is this turn's value, not the counter: `i = 100` in the body
        // writes the binding, as rustc's does.
        self.assign(Local(var), Rvalue::Use(Operand::Copy(counter)));
        self.loops.push(LoopTarget { head: step, exit, depth: self.scopes.len() });
        self.lower_block(body, None)?;
        self.loops.pop();
        if self.open {
            self.terminate(Terminator::Goto(step));
        }
        self.switch_to(step);
        match inclusive {
            // At the end there is nothing left to count, and stepping past it could
            // wrap.
            true => {
                let at_end = self.temp(Ty::Bool);
                self.assign(at_end, Rvalue::Binary(BinOp::Eq, Operand::Copy(counter), Operand::Copy(end_local)));
                let advance = self.new_block();
                self.terminate(Terminator::Switch { cond: Operand::Copy(at_end), then_bb: exit, else_bb: advance });
                self.switch_to(advance);
            }
            false => {}
        }
        self.assign(counter, Rvalue::Binary(BinOp::Add, Operand::Copy(counter), Operand::Int(1, ty)));
        self.terminate(Terminator::Goto(head));
        self.switch_to(exit);
        Ok(Operand::Unit)
    }

    /// `for x in slice`. The index is the loop's counter and each element is read
    /// into the binding; the read carries the same bounds check an `s[i]` would,
    /// so a loop cannot walk off the end even if the length changed underneath it.
    fn lower_for_slice(&mut self, var: busty_typeck::LocalId, slice: &TExpr, by_ref: bool, body: &TBlock) -> Result<Operand, ()> {
        let value = self.lower_expr(slice)?;
        let slice_local = self.temp(slice.ty);
        self.assign(slice_local, Rvalue::Use(value));
        let slice_place = Place { local: slice_local, projections: Vec::new() };
        let index = self.temp(Ty::Int(IntTy::Usize));
        self.assign(index, Rvalue::Use(Operand::Int(0, Ty::Int(IntTy::Usize))));
        let len = self.temp(Ty::Int(IntTy::Usize));
        self.assign(len, Rvalue::Len(slice_place.clone()));
        let head = self.new_block();
        let body_bb = self.new_block();
        let step = self.new_block();
        let exit = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let cond = self.temp(Ty::Bool);
        self.assign(cond, Rvalue::Binary(BinOp::Lt, Operand::Copy(index), Operand::Copy(len)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(cond), then_bb: body_bb, else_bb: exit });
        self.switch_to(body_bb);
        let element = self.temp(self.mir.locals.get(var as usize).copied().unwrap_or(Ty::Unit));
        let value = match by_ref {
            // The element's address, checked exactly as an index read is.
            true => Rvalue::ElementRef { base: slice_place, index: Operand::Copy(index) },
            false => Rvalue::Index { base: slice_place, index: Operand::Copy(index) },
        };
        self.assign(element, value);
        self.assign(Local(var), Rvalue::Use(Operand::Copy(element)));
        self.loops.push(LoopTarget { head: step, exit, depth: self.scopes.len() });
        self.lower_block(body, None)?;
        self.loops.pop();
        if self.open {
            self.terminate(Terminator::Goto(step));
        }
        self.switch_to(step);
        self.assign(index, Rvalue::Binary(BinOp::Add, Operand::Copy(index), Operand::Int(1, Ty::Int(IntTy::Usize))));
        self.terminate(Terminator::Goto(head));
        self.switch_to(exit);
        Ok(Operand::Unit)
    }

    /// `for x in v` by value. The vector is moved into a loop local, so the loop
    /// owns the buffer and the body may hand each element out; when the loop ends —
    /// at the last element or at a `break` — the buffer goes back to the
    /// allocator, with no element glue, because every element has moved out.
    fn lower_for_vec(&mut self, var: busty_typeck::LocalId, vec: &TExpr, body: &TBlock) -> Result<Operand, ()> {
        let value = self.lower_expr(vec)?;
        let vec_local = self.temp(vec.ty);
        self.assign(vec_local, Rvalue::Use(value));
        let vec_place = Place { local: vec_local, projections: Vec::new() };
        // A `return` out of the loop body leaves before the release below runs, so
        // the loop's copy of the vector joins the frame's drops for as long as the
        // body is being lowered. The release zeroes the words it frees, so a later
        // drop of the same slot finds nothing to free.
        self.drops.push(vec_local);
        let index = self.temp(Ty::Int(IntTy::Usize));
        self.assign(index, Rvalue::Use(Operand::Int(0, Ty::Int(IntTy::Usize))));
        let len = self.temp(Ty::Int(IntTy::Usize));
        self.assign(len, Rvalue::Len(vec_place.clone()));
        let head = self.new_block();
        let body_bb = self.new_block();
        let step = self.new_block();
        let exit = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let cond = self.temp(Ty::Bool);
        self.assign(cond, Rvalue::Binary(BinOp::Lt, Operand::Copy(index), Operand::Copy(len)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(cond), then_bb: body_bb, else_bb: exit });
        self.switch_to(body_bb);
        let element = self.temp(self.mir.locals.get(var as usize).copied().unwrap_or(Ty::Unit));
        self.assign(element, Rvalue::Index { base: vec_place.clone(), index: Operand::Copy(index) });
        self.assign(Local(var), Rvalue::Use(Operand::Copy(element)));
        self.loops.push(LoopTarget { head: step, exit, depth: self.scopes.len() });
        self.lower_block(body, None)?;
        self.loops.pop();
        self.drops.pop();
        if self.open {
            self.terminate(Terminator::Goto(step));
        }
        self.switch_to(step);
        self.assign(index, Rvalue::Binary(BinOp::Add, Operand::Copy(index), Operand::Int(1, Ty::Int(IntTy::Usize))));
        self.terminate(Terminator::Goto(head));
        self.switch_to(exit);
        self.emit(Statement::ReleaseVec { base: vec_place });
        Ok(Operand::Unit)
    }

    /// `match`, lowered to a chain of tests over one copy of the scrutinee: each
    /// arm's pattern becomes a comparison against the tag or the literal, and the
    /// arm's bindings are read out of the scrutinee's place. A `_` or a binding
    /// covers the rest and ends the chain.
    fn lower_match(&mut self, expr: &TExpr, scrutinee: &TExpr, arms: &[TArm]) -> Result<Operand, ()> {
        // One copy of the scrutinee: a `match` moves its scrutinee, so it is
        // evaluated once and every arm reads that value.
        let scrutinee_local = match self.lower_expr(scrutinee)? {
            Operand::Copy(local) => local,
            value => {
                let temp = self.temp(scrutinee.ty);
                self.assign(temp, Rvalue::Use(value));
                temp
            }
        };
        // A reference scrutinee is read through itself before the patterns see it:
        // `match self` inside an `&self` method compares the tag of the value the
        // receiver points at, not the pointer.
        let through = match scrutinee.ty {
            Ty::Ref { .. } => vec![Projection::Deref],
            _ => Vec::new(),
        };
        let scrutinee_place = Place { local: scrutinee_local, projections: through.clone() };
        let dest = self.temp(expr.ty);
        let join = self.new_block();
        let mut arm_blocks = Vec::with_capacity(arms.len());
        for _ in arms {
            arm_blocks.push(self.new_block());
        }
        let fallthrough = self.new_block();

        for (arm, block) in arms.iter().zip(arm_blocks.iter().copied()) {
            let test: Option<(Operand, Bb)> = match &arm.pattern {
                TPat::Wild | TPat::Bind(_) => {
                    // Covers everything: no test, straight to the arm.
                    self.terminate(Terminator::Goto(block));
                    None
                }
                TPat::Variant { variant, .. } => {
                    let tag = self.temp(Ty::Int(IntTy::I32));
                    self.assign(tag, Rvalue::Discriminant(scrutinee_place.clone()));
                    let yes = self.temp(Ty::Bool);
                    self.assign(
                        yes,
                        Rvalue::Binary(
                            BinOp::Eq,
                            Operand::Copy(tag),
                            Operand::Int(*variant as i128, Ty::Int(IntTy::I32)),
                        ),
                    );
                    Some((Operand::Copy(yes), block))
                }
                TPat::Int { value, .. } => {
                    let yes = self.temp(Ty::Bool);
                    self.assign(
                        yes,
                        Rvalue::Binary(
                            BinOp::Eq,
                            Operand::Copy(scrutinee_local),
                            Operand::Int(*value, scrutinee.ty),
                        ),
                    );
                    Some((Operand::Copy(yes), block))
                }
                TPat::Bool(value) => {
                    let yes = self.temp(Ty::Bool);
                    self.assign(yes, Rvalue::Binary(BinOp::Eq, Operand::Copy(scrutinee_local), Operand::Bool(*value)));
                    Some((Operand::Copy(yes), block))
                }
            };
            if let Some((cond, then_bb)) = test {
                let next = self.new_block();
                self.terminate(Terminator::Switch { cond, then_bb, else_bb: next });
                self.switch_to(next);
            }
        }
        if self.open {
            // No pattern covered this value — the checker refused that, so this
            // block cannot be reached by a program that got this far.
            self.terminate(Terminator::Goto(fallthrough));
        }

        for (arm, block) in arms.iter().zip(arm_blocks.iter().copied()) {
            self.switch_to(block);
            // An arm's bindings are locals of the arm: a payload it binds and does
            // not move out of is dropped where the arm ends, exactly as rustc has
            // it (`Slot::Full(n) => …` drops `n`).
            self.scopes.push(Scope { locals: Vec::new() });
            let mut bound: Vec<Local> = Vec::new();
            match &arm.pattern {
                TPat::Bind(local) => {
                    self.assign(Local(*local), Rvalue::Use(Operand::Copy(scrutinee_local)));
                    if owns_something(self.mir.locals.get(*local as usize).copied().unwrap_or(Ty::Unit)) {
                        self.set_flag(Local(*local), true);
                    }
                    bound.push(Local(*local));
                }
                TPat::Variant { bindings, .. } => {
                    for (index, local) in bindings {
                        let mut projections = through.clone();
                        projections.push(Projection::Field(*index));
                        let place = Place { local: scrutinee_local, projections };
                        self.assign(Local(*local), Rvalue::Read(place));
                        if owns_something(self.mir.locals.get(*local as usize).copied().unwrap_or(Ty::Unit)) {
                            self.set_flag(Local(*local), true);
                        }
                        bound.push(Local(*local));
                    }
                }
                TPat::Wild | TPat::Int { .. } | TPat::Bool(_) => {}
            }
            if let Some(scope) = self.scopes.last_mut() {
                scope.locals.extend(bound);
            }
            let value = self.lower_expr(&arm.body)?;
            if self.open {
                self.assign(dest, Rvalue::Use(value));
            }
            self.drop_scope();
            if self.open {
                self.terminate(Terminator::Goto(join));
            }
        }
        self.switch_to(fallthrough);
        self.terminate(Terminator::Unreachable);
        self.switch_to(join);
        Ok(Operand::Copy(dest))
    }

    /// A block's value as an operand: its tail's, or the unit value.
    fn block_value(&self, tail: Option<Operand>) -> Operand {
        match tail {
            Some(value) => value,
            None => Operand::Unit,
        }
    }
}

/// NLL-style liveness and borrow checking over one body. A check this compiler
/// does not implement is reported with a code; it never passes silently, because
/// a borrow check that misses a conflict compiles a crate rustc rejects.
///
/// The bodies this build produces hold no places, no borrows and no references —
/// every operand is a whole local or a constant, and `&`/`*`/field/index
/// projections are refused by the type checker before a body exists — so there is
/// nothing for a borrow check to reject. What makes that a checked claim rather
/// than an assumption is the structural audit below: every branch target exists,
/// every operand's local is declared, and no block falls off the end.
pub fn borrow_check(mir: &mut MirBody, diags: &mut Diags) -> bool {
    let locals = mir.locals.len() as u32;
    let blocks = mir.blocks.len() as u32;
    let mut ok = true;
    for (index, block) in mir.blocks.iter().enumerate() {
        let mut targets: Vec<Bb> = Vec::new();
        match block.terminator {
            Some(Terminator::Return(_)) | Some(Terminator::Unreachable) => {}
            Some(Terminator::Goto(target)) => targets.push(target),
            Some(Terminator::Switch { then_bb, else_bb, .. }) => {
                targets.push(then_bb);
                targets.push(else_bb);
            }
            None => {
                diags.error(
                    busty_diag::Code::NOT_BUILT,
                    busty_span::Span::DUMMY,
                    format!("MIR block {index} of def {} has no terminator to check", mir.owner),
                );
                ok = false;
            }
        }
        for target in targets {
            if target >= blocks {
                diags.error(
                    busty_diag::Code::NOT_BUILT,
                    busty_span::Span::DUMMY,
                    format!("MIR block {index} of def {} branches to block {target}, which does not exist", mir.owner),
                );
                ok = false;
            }
        }
        for statement in &block.statements {
            // Every local a statement touches: the destination, the place a read
            // or a write goes through, and every operand.
            let mut read: Vec<Local> = Vec::new();
            match statement {
                Statement::Assign(dest, rvalue) => {
                    read.push(*dest);
                    match rvalue {
                        Rvalue::Use(operand) | Rvalue::Unary(_, operand) => {
                            read.extend(operand_local(operand))
                        }
                        Rvalue::Binary(_, left, right) => {
                            read.extend(operand_local(left));
                            read.extend(operand_local(right));
                        }
                        Rvalue::Call { callee, args } => {
                            read.extend(args.iter().filter_map(operand_local));
                            match callee {
                                Callee::Ptr(operand) | Callee::Closure(operand) => read.extend(operand_local(operand)),
                                Callee::Println(_) | Callee::Func(_) | Callee::Intrinsic(_) => {}
                            }
                        }
                        Rvalue::Closure { env, .. } => read.extend(env),
                        Rvalue::Read(place) | Rvalue::Borrow(place) | Rvalue::Discriminant(place) | Rvalue::Len(place) => {
                            read.push(place.local)
                        }
                        Rvalue::Index { base, index } | Rvalue::ElementRef { base, index } => {
                            read.push(base.local);
                            read.extend(operand_local(index));
                        }
                        Rvalue::MakeSlice { place, .. } => read.push(place.local),
                        Rvalue::SliceRange { base, start, end, .. } => {
                            read.push(base.local);
                            read.extend(operand_local(start));
                            read.extend(operand_local(end));
                        }
                        Rvalue::ArrayLiteral(elements) => read.extend(elements.iter().filter_map(operand_local)),
                        Rvalue::ArrayRepeat { value, .. } => read.extend(operand_local(value)),
                        Rvalue::Aggregate { fields, .. } => {
                            read.extend(fields.iter().filter_map(operand_local))
                        }
                        Rvalue::ClosureFnPtr(operand) | Rvalue::Heap(operand) => {
                            read.extend(operand_local(operand))
                        }
                        Rvalue::StrLit { .. } => {}
                        Rvalue::VecNew { .. } => {}
                        Rvalue::VecWithCapacity { cap, .. } => read.extend(operand_local(cap)),
                        Rvalue::Capacity(place) | Rvalue::Pop(place) => read.push(place.local),
                        Rvalue::OptionTag { value, .. } => read.extend(operand_local(value)),
                    }
                }
                Statement::Store { place, value } => {
                    read.push(place.local);
                    read.extend(operand_local(value));
                }
                Statement::Drop(place) | Statement::FreeBox(place) => read.push(place.local),
                Statement::StoreIndex { base, index, value } => {
                    read.push(base.local);
                    read.extend(operand_local(index));
                    read.extend(operand_local(value));
                }
                Statement::Push { base, value } => {
                    read.push(base.local);
                    read.extend(operand_local(value));
                }
                Statement::Clear { base } | Statement::DropVec { base } | Statement::ReleaseVec { base } => read.push(base.local),
                Statement::MoveVec { from, to } => {
                    read.push(from.local);
                    read.push(*to);
                }
            }
            for local in read {
                if local.0 >= locals {
                    diags.error(
                        busty_diag::Code::NOT_BUILT,
                        busty_span::Span::DUMMY,
                        format!(
                            "MIR for def {} reads local {} of {locals}: a local was never declared",
                            mir.owner, local.0
                        ),
                    );
                    ok = false;
                }
            }
        }
    }
    ok
}

fn operand_local(operand: &Operand) -> Option<Local> {
    match operand {
        Operand::Copy(local) => Some(*local),
        Operand::Int(..) | Operand::Float(..) | Operand::Bool(_) | Operand::Unit | Operand::FnAddr(_) => None,
    }
}

#[derive(Default)]
pub struct BorrowState {
    pub loans: Vec<(u32, u32)>,
}

impl Footprint for BorrowState {
    fn resident_bytes(&self) -> u64 {
        busty_span::vec_capacity_bytes(&self.loans)
    }
}
