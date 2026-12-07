//! Type checking: one item at a time, over an index that is crate-wide.
//!
//! The measured case for this shape is `docs/typeck-per-item.md`: the window rustc
//! spends on `type_check_crate` is 659.4 MB at 1M lines and 42.0% of it is
//! `coherence_checking`, but the part a per-item check cannot drop is only the
//! impl/coherence index — **3.3 MB** at its smallest (R1–R3: an impl key table at
//! 84 B per impl, a per-trait impl list at 12 B, impl spans at 8 B, over 31,986
//! counted impls), **7.2–9.1 MB** in rustc's own shapes, 6.6–18.2 at the ±2x
//! ceiling. Those per-impl bytes are judgement (layout arithmetic); the impl count
//! is measured; the 3.41 MB type surface it is keyed in is the store's own
//! `types` row.
//!
//! So the fused order is: register, check coherence once, then check → MIR → drop
//! one item at a time. What the check may hold per item is one body's state,
//! 18.03 kB typical and 201.1 kB at the largest measured body.
//!
//! ## What this checker accepts
//!
//! Function parameters and return types, typed and inferred locals, integer and
//! float arithmetic, comparison, logical operators, ordinary calls (recursive and
//! across items), `if`/`else`, `while`, `loop`, `break`/`continue`, early `return`,
//! assignment to `mut` locals, and `println!` of integers. Local inference is the
//! integer/float literal variable rustc has: an unsuffixed literal unifies with
//! the type expected of it and falls back to `i32`/`f64` exactly as rustc's
//! fallback does.
//!
//! Everything else is a **coded refusal** naming what it met: `BUSTY002` for a
//! construct this compiler does not implement, and rustc's own code where the
//! error is rustc's (`E0308` mismatch, `E0061` wrong arity, `E0425` unknown name,
//! `E0384` assignment to an immutable binding, `E0268` `break` outside a loop,
//! `E0317` an `if` missing its `else`, `E0277` a binary operator that does not
//! apply to its operands). A false acceptance corrupts a program, so a gap in the
//! checker is never expressed as a pass.

use busty_diag::{Code, Diags};
use busty_resolve::Resolution;
use busty_span::{Footprint, Span};
use busty_store::{def_sig, DefId, FnSig, IntTy, Store, Ty};
use busty_syntax::{BinOp, BodyTree, ExprKind, ExprTree, StmtForm, StmtTree, TySrc, UnOp};

pub use busty_store::BodyId;

pub type LocalId = u32;

/// What a body's check produced, and what MIR construction consumes. It is
/// dropped as soon as the body's MIR exists.
pub struct CheckedBody {
    pub owner: DefId,
    pub body: BodyId,
    /// The body's own type: the tail expression's, or `()`.
    pub ty: Ty,
    pub sig: FnSig,
    /// Every local, parameters first, then each binding in source order.
    pub locals: Vec<LocalDecl>,
    pub params: Vec<LocalId>,
    pub block: TBlock,
}

#[derive(Clone, Debug)]
pub struct LocalDecl {
    pub name: String,
    pub ty: Ty,
    pub mutable: bool,
    pub param: bool,
    pub span: Span,
    /// The id of the block this binding was declared in. A name is visible in
    /// that block and in the blocks nested inside it, never in a sibling: two
    /// branches of one `if` are two scopes at the same nesting depth, and a
    /// depth counter made them one scope.
    pub scope: usize,
}

/// A checked block: its statements, its tail value, and the type it has.
#[derive(Clone, Debug)]
pub struct TBlock {
    pub stmts: Vec<TStmt>,
    pub tail: Option<Box<TExpr>>,
    pub ty: Ty,
}

#[derive(Clone, Debug)]
pub enum TStmt {
    Let { local: LocalId, init: TExpr },
    Expr(TExpr),
}

#[derive(Clone, Debug)]
pub struct TExpr {
    pub ty: Ty,
    pub span: Span,
    pub kind: TExprKind,
}

#[derive(Clone, Debug)]
pub enum TExprKind {
    /// An integer literal, kept at full width so a range check against its
    /// resolved type is exact; codegen narrows it to the type's own width.
    Int(i128),
    Float(f64),
    Bool(bool),
    Local(LocalId),
    Binary(BinOp, Box<TExpr>, Box<TExpr>),
    Unary(UnOp, Box<TExpr>),
    Call { callee: DefId, args: Vec<TExpr> },
    Assign { local: LocalId, value: Box<TExpr> },
    If { cond: Box<TExpr>, then: TBlock, otherwise: Option<Box<TExpr>> },
    While { cond: Box<TExpr>, body: TBlock },
    Loop { body: TBlock },
    Block(TBlock),
    Return(Option<Box<TExpr>>),
    Break,
    Continue,
    /// `println!`: during checking `format` is the source's format string with
    /// `{}` placeholders; [`finalize_body`] replaces it with the `printf` format
    /// this compiler calls with, which is where each argument's specifier is
    /// known.
    Print { format: String, args: Vec<TExpr> },
}

/// The crate-wide index coherence is checked against. R1–R3 in
/// `docs/typeck-per-item.md`: an impl key per non-blanket impl, one impl list per
/// trait, and the spans E0119 names.
#[derive(Default)]
pub struct CoherenceIndex {
    keys: Vec<(u64, DefId)>,
    by_trait: Vec<(DefId, Vec<DefId>)>,
    spans: Vec<(DefId, Span)>,
}

impl CoherenceIndex {
    /// Register one impl: its key, its trait's list, and the span E0119 names.
    pub fn insert(&mut self, key: u64, impl_def: DefId, trait_def: DefId, span: Span) {
        self.keys.push((key, impl_def));
        match self.by_trait.iter_mut().find(|(t, _)| *t == trait_def) {
            Some((_, list)) => list.push(impl_def),
            None => self.by_trait.push((trait_def, vec![impl_def])),
        }
        self.spans.push((impl_def, span));
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }
}

impl Footprint for CoherenceIndex {
    fn resident_bytes(&self) -> u64 {
        busty_span::vec_capacity_bytes(&self.keys)
            + busty_span::vec_capacity_bytes(&self.by_trait)
            + self.by_trait.iter().map(|(_, v)| busty_span::vec_capacity_bytes(v)).sum::<u64>()
            + busty_span::vec_capacity_bytes(&self.spans)
    }
}

/// One pass, over every impl in the crate. This is the phase that cannot be
/// per-item, and the reason the pipeline has three passes rather than two.
pub fn build_coherence(store: &Store, res: &Resolution, _diags: &mut Diags) -> CoherenceIndex {
    let _ = res;
    let mut index = CoherenceIndex::default();
    for (i, impl_row) in store.impls.iter().enumerate() {
        let span = Span::new(impl_row.file, impl_row.span_lo, 0);
        index.insert(i as u64, i as DefId, impl_row.trait_ty, span);
    }
    index
}

fn refusal(diags: &mut Diags, span: Span, what: &str) {
    diags.error(Code::UNSUPPORTED, span, format!("{what} is not implemented in this build"));
}

/// One inference variable: an unsuffixed integer or float literal whose type is
/// still open, or a `let` binding that inherited such a variable.
#[derive(Clone, Copy, Debug)]
struct VarCell {
    bound: Option<Ty>,
}

struct LoopInfo {
    broken: bool,
}

/// What a parameter is called, so a body can name it. Registration carries types
/// and lowering carries the body; the names come from the source between them.
#[derive(Clone, Debug)]
pub struct ParamName {
    pub name: String,
    pub mutable: bool,
    pub span: Span,
}

struct Checker<'a> {
    store: &'a Store,
    res: &'a Resolution,
    diags: &'a mut Diags,
    owner_name: String,
    ret: Ty,
    vars: Vec<VarCell>,
    locals: Vec<LocalDecl>,
    /// The block nesting depth: 0 is the body itself, every nested block one more.
    /// The ids of the scopes open right now, outermost first. A binding is
    /// visible when its scope is one of these.
    scopes: Vec<usize>,
    /// The next unused scope id. Ids are unique for the whole function, which is
    /// what a sibling block needs: equal depth is not one scope.
    next_scope: usize,
    loops: Vec<LoopInfo>,
}

/// Check one body against the complete registration. Returns `None` when the body
/// is not checkable, with a coded diagnostic: a deferral is an error, never an
/// acceptance.
pub fn check_body(
    store: &Store,
    res: &Resolution,
    ast: &BodyTree,
    params: &[ParamName],
    body: BodyId,
    diags: &mut Diags,
    lints: busty_diag::Lints,
) -> Option<CheckedBody> {
    let row = store.bodies.get(body as usize)?.clone();
    let def = store.defs.get(row.owner as usize)?.clone();
    let item_span = Span::new(def.file, def.span_lo, 0);
    let owner_name = store.def_name(row.owner).unwrap_or("this function").to_owned();

    // Every one of these is carried from the source and refused rather than
    // dropped: an attribute decides which items exist and a qualifier decides what
    // calling the function means, so discarding either compiles a program rustc
    // rejects.
    for (bit, what) in [
        (def_sig::ATTRS, "a function attribute (`#[…]`)"),
        (def_sig::UNSAFE, "an `unsafe fn`"),
        (def_sig::ABI, "an `extern` function"),
        (def_sig::CONST, "a `const fn`"),
        (def_sig::ASYNC, "an `async fn`"),
    ] {
        if def.sig & bit != 0 {
            refusal(diags, item_span, what);
            return None;
        }
    }
    if def.sig & def_sig::GENERICS != 0 {
        // One bit, two spellings: a generic parameter list and a `where` clause
        // constrain an item the same way.
        refusal(diags, item_span, "a generic parameter or a `where` clause");
        return None;
    }
    let Some(sig) = res.sig(row.owner).cloned() else {
        diags.error(
            Code::NOT_BUILT,
            item_span,
            format!("`{owner_name}` has no registered signature: registration and lowering disagree"),
        );
        return None;
    };

    // `main`'s shape is rustc's, with rustc's codes: parameters are E0580 and a
    // return type that is not `()` is E0277.
    if res.main == Some(row.owner) {
        if !sig.params.is_empty() {
            diags.error(
                Code::MAIN_WRONG_TYPE,
                item_span,
                "`main` function has wrong type: `main` is not allowed to have parameters",
            );
            return None;
        }
        if sig.ret != Ty::Unit {
            diags.error(
                Code::INVALID_MAIN_RETURN,
                item_span,
                format!("`main` has invalid return type `{}`: `main` can only return `()` in this build", sig.ret.name()),
            );
            return None;
        }
    }

    let mut checker = Checker {
        store,
        res,
        diags,
        owner_name,
        ret: sig.ret,
        vars: Vec::new(),
        locals: Vec::new(),
        // The function body's own scope, open for the whole function: parameters
        // are declared in it.
        scopes: vec![0],
        next_scope: 1,
        loops: Vec::new(),
    };
    let params = checker.declare_params(&sig, params);
    let block = match checker.check_block(ast, Some(sig.ret), item_span) {
        Ok(block) => block,
        Err(()) => return None,
    };
    if checker.diags.has_errors() {
        return None;
    }
    let vars = checker.vars.clone();
    let mut checked = CheckedBody {
        owner: row.owner,
        body,
        ty: block.ty,
        sig,
        locals: std::mem::take(&mut checker.locals),
        params,
        block,
    };
    // Everything downstream of here reads concrete types: the inference variables
    // are resolved (with rustc's `i32`/`f64` fallback), every literal is checked
    // against the type it landed in, and each `println!`'s `printf` format is built.
    if !finalize_body(&mut checked, &vars, diags, lints) {
        return None;
    }
    Some(checked)
}

impl<'a> Checker<'a> {
    fn fresh_var(&mut self, float: bool) -> Ty {
        self.vars.push(VarCell { bound: None });
        match float {
            true => Ty::FloatVar((self.vars.len() - 1) as u32),
            false => Ty::IntVar((self.vars.len() - 1) as u32),
        }
    }

    /// The type a variable stands for right now, following the chain its
    /// unification wrote.
    fn representative(&self, ty: Ty) -> Ty {
        match ty {
            Ty::IntVar(i) | Ty::FloatVar(i) => match self.vars[i as usize].bound {
                Some(bound) => self.representative(bound),
                None => ty,
            },
            other => other,
        }
    }

    /// Unify two types, returning the type they agree on. `None` is a mismatch,
    /// and the caller reports it where it knows what it expected.
    fn unify(&mut self, a: Ty, b: Ty) -> Option<Ty> {
        let a = self.representative(a);
        let b = self.representative(b);
        match (a, b) {
            // A diverging expression takes any type: that is what lets
            // `if c { return 1 } else { 2 }` type.
            (Ty::Never, other) | (other, Ty::Never) => Some(other),
            (Ty::IntVar(i), Ty::IntVar(j)) => match i == j {
                true => Some(a),
                false => {
                    self.vars[i as usize].bound = Some(Ty::IntVar(j));
                    Some(Ty::IntVar(j))
                }
            },
            (Ty::IntVar(i), Ty::Int(t)) => {
                self.vars[i as usize].bound = Some(Ty::Int(t));
                Some(Ty::Int(t))
            }
            (Ty::Int(t), Ty::IntVar(i)) => {
                self.vars[i as usize].bound = Some(Ty::Int(t));
                Some(Ty::Int(t))
            }
            (Ty::FloatVar(i), Ty::FloatVar(j)) => match i == j {
                true => Some(a),
                false => {
                    self.vars[i as usize].bound = Some(Ty::FloatVar(j));
                    Some(Ty::FloatVar(j))
                }
            },
            (Ty::FloatVar(i), Ty::Float(t)) => {
                self.vars[i as usize].bound = Some(Ty::Float(t));
                Some(Ty::Float(t))
            }
            (Ty::Float(t), Ty::FloatVar(i)) => {
                self.vars[i as usize].bound = Some(Ty::Float(t));
                Some(Ty::Float(t))
            }
            (Ty::Int(x), Ty::Int(y)) if x == y => Some(a),
            (Ty::Float(x), Ty::Float(y)) if x == y => Some(a),
            (Ty::Bool, Ty::Bool) => Some(Ty::Bool),
            (Ty::Unit, Ty::Unit) => Some(Ty::Unit),
            _ => None,
        }
    }

    /// How a still-open variable prints in a diagnostic: rustc writes the
    /// fallback, and so does this.
    fn shown(&self, ty: Ty) -> String {
        match self.representative(ty) {
            Ty::IntVar(_) => IntTy::I32.name().to_owned(),
            Ty::FloatVar(_) => "f64".to_owned(),
            other => other.name(),
        }
    }

    fn mismatch<T>(&mut self, span: Span, expected: Ty, found: Ty) -> Result<T, ()> {
        let message = format!("mismatched types: expected `{}`, found `{}`", self.shown(expected), self.shown(found));
        self.diags.error(Code::TYPE_MISMATCH, span, message);
        Err(())
    }

    fn expect(&mut self, span: Span, ty: Ty, expected: Option<Ty>) -> Result<Ty, ()> {
        match expected {
            None => Ok(self.representative(ty)),
            Some(expected) => match self.unify(ty, expected) {
                Some(ty) => Ok(self.representative(ty)),
                None => self.mismatch(span, expected, ty),
            },
        }
    }

    fn declare_params(&mut self, sig: &FnSig, names: &[ParamName]) -> Vec<LocalId> {
        let mut declared = Vec::with_capacity(sig.params.len());
        for (index, ty) in sig.params.iter().copied().enumerate() {
            let name = names.get(index).map(|p| p.name.clone()).unwrap_or_else(|| format!("arg{index}"));
            let span = names.get(index).map(|p| p.span).unwrap_or(Span::DUMMY);
            // A parameter is assignable only when its pattern says `mut`, exactly
            // as rustc has it: `fn f(x: i32) { x = 2; }` is E0384.
            let mutable = names.get(index).map(|p| p.mutable).unwrap_or(false);
            // One name, one parameter: rustc's E0415. Two parameters named `x`
            // made the second shadow the first, so `f(1, 2)` read 2 and compiled.
            if self.locals.iter().any(|local| local.param && local.name == name) {
                self.diags.error(
                    Code::DUPLICATE_PARAMETER,
                    span,
                    format!("identifier `{name}` is bound more than once in this parameter list"),
                );
                continue;
            }
            self.locals.push(LocalDecl { name, ty, mutable, param: true, span, scope: 0 });
            declared.push((self.locals.len() - 1) as LocalId);
        }
        declared
    }

    /// The binding a bare name resolves to: the most recent declaration of it in
    /// this block or any block enclosing it.
    fn lookup_local(&self, name: &str) -> Option<LocalId> {
        self.locals
            .iter()
            .enumerate()
            .rev()
            .find(|(_, local)| local.name == name && self.scopes.contains(&local.scope))
            .map(|(index, _)| index as LocalId)
    }

    fn local_of(&mut self, name: &str, span: Span) -> Result<LocalId, ()> {
        match self.lookup_local(name) {
            Some(local) => Ok(local),
            None if self.res.lookup(self.store, name).is_some() => {
                refusal(
                    self.diags,
                    span,
                    &format!("using the function `{name}` as a value (a function pointer)"),
                );
                Err(())
            }
            None => {
                self.diags.error(Code::NAME_NOT_FOUND, span, format!("cannot find value `{name}` in this scope"));
                Err(())
            }
        }
    }

    fn check_block(&mut self, block: &BodyTree, expected: Option<Ty>, span: Span) -> Result<TBlock, ()> {
        let scope = self.next_scope;
        self.next_scope += 1;
        self.scopes.push(scope);
        let mut diverged = false;
        let mut stmts = Vec::with_capacity(block.stmts.len());
        for stmt in &block.stmts {
            let stmt = match self.check_stmt(stmt) {
                Ok(stmt) => stmt,
                Err(()) => {
                    self.scopes.pop();
                    return Err(());
                }
            };
            if matches!(self.representative(stmt.ty()), Ty::Never) {
                diverged = true;
            }
            stmts.push(stmt);
        }
        let tail = match &block.tail {
            None => None,
            Some(tail) => match self.check_expr(tail, expected) {
                Ok(tail) => Some(Box::new(tail)),
                Err(()) => {
                    self.scopes.pop();
                    return Err(());
                }
            },
        };
        self.scopes.pop();
        if tail.as_ref().is_some_and(|tail| matches!(self.representative(tail.ty), Ty::Never)) {
            diverged = true;
        }
        // A block whose statements diverge has the type `!`, which is rustc's rule
        // and what makes `fn f() -> i32 { return 1; }` type.
        let ty = match (diverged, &tail) {
            (true, _) => Ty::Never,
            (false, Some(tail)) => tail.ty,
            (false, None) => Ty::Unit,
        };
        let ty = self.expect(span, ty, expected)?;
        Ok(TBlock { stmts, tail, ty })
    }

    fn check_stmt(&mut self, stmt: &StmtTree) -> Result<TStmt, ()> {
        match &stmt.form {
            StmtForm::Let { name, mutable, ty, init, .. } => {
                let declared = match ty {
                    None => None,
                    Some(ty) => match self.ty_of(ty, stmt.span) {
                        Some(ty) => Some(ty),
                        None => return Err(()),
                    },
                };
                let Some(init) = init else {
                    refusal(self.diags, stmt.span, "a `let` without an initializer");
                    return Err(());
                };
                let init = self.check_expr(init, declared)?;
                let ty = match declared {
                    Some(_) => init.ty,
                    None => match self.representative(init.ty) {
                        // A binding of a diverging initializer has no type to infer
                        // from; rustc requires an annotation there and so does this.
                        Ty::Never => {
                            refusal(
                                self.diags,
                                stmt.span,
                                "a `let` whose initializer diverges (`!`) without a type annotation",
                            );
                            return Err(());
                        }
                        other => other,
                    },
                };
                self.locals.push(LocalDecl {
                    name: name.clone(),
                    ty,
                    mutable: *mutable,
                    param: false,
                    span: stmt.span,
                    scope: *self.scopes.last().unwrap_or(&0),
                });
                Ok(TStmt::Let { local: (self.locals.len() - 1) as LocalId, init })
            }
            StmtForm::Expr(expr) => Ok(TStmt::Expr(self.check_expr(expr, None)?)),
            StmtForm::Unsupported(what) => {
                refusal(self.diags, stmt.span, what);
                Err(())
            }
        }
    }

    fn ty_of(&mut self, ty: &TySrc, span: Span) -> Option<Ty> {
        match ty {
            TySrc::Unit => Some(Ty::Unit),
            TySrc::Int(int) => Some(Ty::Int(*int)),
            TySrc::Float(float) => Some(Ty::Float(*float)),
            TySrc::Bool => Some(Ty::Bool),
            TySrc::Unsupported(text) => {
                refusal(self.diags, span, &format!("a binding declared with {text}"));
                None
            }
        }
    }

    /// rustc's phrasing for an arithmetic operand error, which differs per
    /// operator: `add X to Y`, `subtract X from Y`, `multiply X by Y`,
    /// `divide X by Y`, `calculate the remainder of X divided by Y`.
    fn arithmetic_message(&self, op: BinOp, left: Ty, right: Ty) -> String {
        let left = self.shown(left);
        let right = self.shown(right);
        match op {
            BinOp::Add => format!("cannot add `{right}` to `{left}`"),
            BinOp::Sub => format!("cannot subtract `{right}` from `{left}`"),
            BinOp::Mul => format!("cannot multiply `{left}` by `{right}`"),
            BinOp::Div => format!("cannot divide `{left}` by `{right}`"),
            BinOp::Rem => format!("cannot calculate the remainder of `{left}` divided by `{right}`"),
            _ => format!("binary operation `{}` cannot be applied to type `{left}`", op.symbol()),
        }
    }

    fn check_binary(
        &mut self,
        op: BinOp,
        left: &ExprTree,
        right: &ExprTree,
        span: Span,
    ) -> Result<(Ty, TExpr, TExpr), ()> {
        let left = self.check_expr(left, None)?;
        let right = self.check_expr(right, None)?;
        let left_ty = self.representative(left.ty);
        let right_ty = self.representative(right.ty);
        // The operator decides what the two sides must agree on. An open literal
        // variable takes the other side's type, which is how `let x: i64 = 1; x + 1`
        // types without an annotation on the literal.
        let unified = match (op, left_ty, right_ty) {
            (BinOp::And | BinOp::Or, Ty::Bool, Ty::Bool) => Ty::Bool,
            (BinOp::And | BinOp::Or, Ty::Bool, _) | (BinOp::And | BinOp::Or, _, _) => {
                // rustc types both sides of `&&`/`||` as `bool`, and a non-bool
                // operand is E0308, not an operator that does not apply.
                let offender = match left_ty {
                    Ty::Bool => right_ty,
                    other => other,
                };
                let message = format!(
                    "mismatched types: expected `bool`, found `{}`",
                    self.shown(offender)
                );
                self.diags.error(Code::TYPE_MISMATCH, span, message);
                return Err(());
            }
            _ => match self.unify(left.ty, right.ty) {
                // `bool` is `PartialOrd` and `PartialEq`, so `true < false` and
                // `a == b` on two bools are legal.
                Some(ty) if ty.is_numeric() || (op.is_comparison() && ty == Ty::Bool) => ty,
                // The two sides agree on a type the operator has no meaning for
                // (`true + 1`): rustc's E0369 for arithmetic, E0277 for a
                // comparison.
                Some(ty) => {
                    let message = match op.is_arithmetic() {
                        true => self.arithmetic_message(op, left.ty, right.ty),
                        false => format!(
                            "binary operation `{}` cannot be applied to type `{}`",
                            op.symbol(),
                            self.shown(ty)
                        ),
                    };
                    let code = match op.is_arithmetic() {
                        true => Code::ARITHMETIC_ON_TYPE,
                        false => Code::BAD_OPERATOR_OPERAND,
                    };
                    self.diags.error(code, span, message);
                    return Err(());
                }
                // The two sides do not agree on one type, and rustc's code says
                // which side failed: an operator with no meaning for the left
                // operand is E0369, for the right operand E0277, and two concrete
                // numeric types that do not agree are E0308 against the second.
                None => {
                    // A comparison of two types that do not agree is rustc's
                    // E0277, worded `can't compare `i32` with `f64``.
                    if !op.is_arithmetic() {
                        let message = format!(
                            "can't compare `{}` with `{}`",
                            self.shown(left_ty),
                            self.shown(right_ty)
                        );
                        self.diags.error(Code::BAD_OPERATOR_OPERAND, span, message);
                        return Err(());
                    }
                    // Arithmetic names which side failed: the left operand's
                    // trait is E0369, the right operand's E0277, an unsized
                    // operand beside a concrete numeric type is E0277 (rustc
                    // reports the trait, not a mismatch), and two concrete
                    // numeric types that do not agree are E0308 against the
                    // second operand.
                    let numeric = |ty: Ty| ty.is_numeric() || matches!(ty, Ty::IntVar(_) | Ty::FloatVar(_));
                    let unsized_number = |ty: Ty| matches!(ty, Ty::IntVar(_) | Ty::FloatVar(_));
                    let both_concrete = !unsized_number(left_ty) && !unsized_number(right_ty);
                    if !numeric(left_ty) || !numeric(right_ty) || !both_concrete {
                        let message = self.arithmetic_message(op, left.ty, right.ty);
                        let code = match (numeric(left_ty), numeric(right_ty)) {
                            (false, _) => Code::ARITHMETIC_ON_TYPE,
                            _ => Code::BAD_OPERATOR_OPERAND,
                        };
                        self.diags.error(code, span, message);
                        return Err(());
                    }
                    let message = format!(
                        "mismatched types: expected `{}`, found `{}`",
                        self.shown(right_ty),
                        self.shown(left_ty)
                    );
                    self.diags.error(Code::TYPE_MISMATCH, span, message);
                    return Err(());
                }            },
        };
        let ty = match op.is_comparison() || matches!(op, BinOp::And | BinOp::Or) {
            true => Ty::Bool,
            false => unified,
        };
        Ok((ty, left, right))
    }

    fn check_call(
        &mut self,
        callee: &str,
        callee_span: Span,
        args: &[ExprTree],
        span: Span,
    ) -> Result<TExpr, ()> {
        // A binding shadows an item of the same name, so `let big = 42; big()` is
        // a call of an `i32`: rustc's E0618. Resolving the item anyway called the
        // function the binding hides.
        if let Some(local) = self.lookup_local(callee) {
            let ty = self.representative(self.locals[local as usize].ty);
            self.diags.error(
                Code::NOT_CALLABLE,
                callee_span,
                format!("expected function, found `{}`", self.shown(ty)),
            );
            return Err(());
        }
        let Some(def) = self.res.lookup(self.store, callee) else {
            self.diags.error(Code::NAME_NOT_FOUND, callee_span, format!("cannot find function `{callee}` in this scope"));
            return Err(());
        };
        let Some(sig) = self.res.sig(def).cloned() else {
            refusal(self.diags, callee_span, &format!("calling `{callee}`, which is not a function"));
            return Err(());
        };
        if args.len() != sig.params.len() {
            self.diags.error(
                Code::WRONG_ARG_COUNT,
                span,
                format!(
                    "this function takes {} argument{} but {} {} supplied",
                    sig.params.len(),
                    if sig.params.len() == 1 { "" } else { "s" },
                    args.len(),
                    if args.len() == 1 { "was" } else { "were" }
                ),
            );
            return Err(());
        }
        let mut checked = Vec::with_capacity(args.len());
        for (arg, param) in args.iter().zip(sig.params.iter().copied()) {
            checked.push(self.check_expr(arg, Some(param))?);
        }
        Ok(TExpr { ty: sig.ret, span, kind: TExprKind::Call { callee: def, args: checked } })
    }

    fn check_expr(&mut self, expr: &ExprTree, expected: Option<Ty>) -> Result<TExpr, ()> {
        let span = expr.span;
        if let ExprKind::Call { callee, callee_span, args } = &expr.kind {
            let call = self.check_call(callee, *callee_span, args, span)?;
            let ty = self.expect(span, call.ty, expected)?;
            return Ok(TExpr { ty, ..call });
        }
        let (ty, kind) = match &expr.kind {
            ExprKind::Call { .. } => unreachable!("handled above"),
            ExprKind::Int { value, suffix } => {
                let ty = match suffix {
                    Some(suffix) => Ty::Int(*suffix),
                    None => self.fresh_var(false),
                };
                (ty, TExprKind::Int(*value))
            }
            ExprKind::Float { value, suffix } => {
                let ty = match suffix {
                    Some(suffix) => Ty::Float(*suffix),
                    None => self.fresh_var(true),
                };
                (ty, TExprKind::Float(*value))
            }
            ExprKind::Bool(value) => (Ty::Bool, TExprKind::Bool(*value)),
            ExprKind::Path(name) => {
                let local = self.local_of(name, span)?;
                (self.locals[local as usize].ty, TExprKind::Local(local))
            }
            ExprKind::Unary(op, inner) => {
                let inner = self.check_expr(inner, None)?;
                let inner_ty = self.representative(inner.ty);
                let ty = match (op, inner_ty) {
                    // Negation is signed arithmetic: `-x` on a `u8` is E0600, and
                    // accepting it printed a wrapped value where rustc refuses.
                    (UnOp::Neg, Ty::Int(int)) if !int.signed() => {
                        self.diags.error(
                            Code::BAD_UNARY_OPERAND,
                            span,
                            format!("cannot apply unary operator `-` to type `{}`", int.name()),
                        );
                        return Err(());
                    }
                    (UnOp::Neg, ty) if ty.is_numeric() => ty,
                    (UnOp::Not, Ty::Bool) => Ty::Bool,
                    (UnOp::Not, ty) if ty.is_integral() => ty,
                    (op, ty) => {
                        self.diags.error(
                            Code::BAD_UNARY_OPERAND,
                            span,
                            format!("cannot apply unary operator `{}` to type `{}`", op.symbol(), self.shown(ty)),
                        );
                        return Err(());
                    }
                };
                (ty, TExprKind::Unary(*op, Box::new(inner)))
            }
            ExprKind::Binary(op, left, right) => {
                let (ty, left, right) = self.check_binary(*op, left, right, span)?;
                (ty, TExprKind::Binary(*op, Box::new(left), Box::new(right)))
            }
            ExprKind::Assign { target, target_span, value } => {
                let local = self.local_of(target, *target_span)?;
                if !self.locals[local as usize].mutable {
                    // rustc's two wordings for one code: a parameter is an
                    // argument, and every other binding has already been
                    // initialised by its `let`.
                    let what = match self.locals[local as usize].param {
                        true => format!("cannot assign to immutable argument `{target}`"),
                        false => format!("cannot assign twice to immutable variable `{target}`"),
                    };
                    self.diags.error(Code::ASSIGN_TO_IMMUTABLE, *target_span, what);
                    return Err(());
                }
                let local_ty = self.locals[local as usize].ty;
                let value = self.check_expr(value, Some(local_ty))?;
                (Ty::Unit, TExprKind::Assign { local, value: Box::new(value) })
            }
            ExprKind::If { cond, then, otherwise } => {
                let cond = self.check_expr(cond, Some(Ty::Bool))?;
                let then_block = self.check_block(then, expected, span)?;
                let else_expr = match otherwise {
                    None => {
                        // rustc's E0317: an `if` with no `else` is only allowed
                        // where the `then` arm has the type `()`.
                        let then_ty = self.representative(then_block.ty);
                        if then_ty != Ty::Unit && then_ty != Ty::Never {
                            self.diags.error(
                                Code::IF_MISSING_ELSE,
                                span,
                                format!(
                                    "`if` may be missing an `else` clause: the `if` has type `{}`",
                                    self.shown(then_ty)
                                ),
                            );
                            return Err(());
                        }
                        None
                    }
                    Some(branch) => Some(self.check_expr(branch, expected.or(Some(then_block.ty)))?),
                };
                let ty = match &else_expr {
                    None => Ty::Unit,
                    Some(branch) => match self.unify(then_block.ty, branch.ty) {
                        Some(ty) => ty,
                        None => {
                            self.diags.error(
                                Code::TYPE_MISMATCH,
                                span,
                                format!(
                                    "`if` and `else` have incompatible types: expected `{}`, found `{}`",
                                    self.shown(then_block.ty),
                                    self.shown(branch.ty)
                                ),
                            );
                            return Err(());
                        }
                    },
                };
                (ty, TExprKind::If { cond: Box::new(cond), then: then_block, otherwise: else_expr.map(Box::new) })
            }
            ExprKind::While { cond, body } => {
                let cond = self.check_expr(cond, Some(Ty::Bool))?;
                self.loops.push(LoopInfo { broken: false });
                let body = self.check_block(body, Some(Ty::Unit), span)?;
                self.loops.pop();
                (Ty::Unit, TExprKind::While { cond: Box::new(cond), body })
            }
            ExprKind::Loop { body } => {
                self.loops.push(LoopInfo { broken: false });
                let body = self.check_block(body, Some(Ty::Unit), span)?;
                let broken = self.loops.pop().map(|info| info.broken).unwrap_or(false);
                // `loop` with a `break` has the type `()`; without one it diverges.
                let ty = match broken {
                    true => Ty::Unit,
                    false => Ty::Never,
                };
                (ty, TExprKind::Loop { body })
            }
            ExprKind::Block(body) => {
                let block = self.check_block(body, expected, span)?;
                (block.ty, TExprKind::Block(block))
            }
            ExprKind::Return(value) => {
                let ret = self.representative(self.ret);
                let value = match value {
                    None if ret == Ty::Unit => None,
                    None => {
                        self.diags.error(
                            Code::RETURN_STATEMENT_WITHOUT_VALUE,
                            span,
                            format!("`return;` in a function whose return type is `{}`", self.shown(ret)),
                        );
                        return Err(());
                    }
                    Some(_) if ret == Ty::Unit => {
                        self.diags.error(
                            Code::TYPE_MISMATCH,
                            span,
                            format!("`return` with a value in the function `{}`, whose return type is `()`", self.owner_name),
                        );
                        return Err(());
                    }
                    Some(value) => Some(Box::new(self.check_expr(value, Some(ret))?)),
                };
                (Ty::Never, TExprKind::Return(value))
            }
            ExprKind::Break => {
                match self.loops.last_mut() {
                    Some(info) => info.broken = true,
                    None => {
                        self.diags.error(Code::BREAK_OUTSIDE_LOOP, span, "`break` outside of a loop");
                        return Err(());
                    }
                }
                (Ty::Never, TExprKind::Break)
            }
            ExprKind::Continue => {
                if self.loops.is_empty() {
                    self.diags.error(Code::BREAK_OUTSIDE_LOOP, span, "`continue` outside of a loop");
                    return Err(());
                }
                (Ty::Never, TExprKind::Continue)
            }
            ExprKind::Print { format, args } => {
                let mut checked = Vec::with_capacity(args.len());
                for arg in args {
                    let arg = self.check_expr(arg, None)?;
                    let ty = self.representative(arg.ty);
                    match ty {
                        Ty::Int(_) | Ty::Bool => {}
                        Ty::IntVar(_) => {
                            // An unsuffixed literal in a print position is an
                            // integer: `println!("{}", 1)` prints an `i32`.
                            let int = self.fresh_var(false);
                            self.unify(arg.ty, int);
                        }
                        other => {
                            refusal(
                                self.diags,
                                arg.span,
                                &format!("`println!` of a `{}` (only integers and `bool`s are formatted here)", other.name()),
                            );
                            return Err(());
                        }
                    }
                    checked.push(arg);
                }
                (Ty::Unit, TExprKind::Print { format: format.clone(), args: checked })
            }
            ExprKind::Macro { path, .. } => {
                // Expansion owns macros: one that reached the checker is this
                // compiler's own bug, not a construct.
                self.diags.not_built(span, &format!("the macro `{}!`", path.join("::")));
                return Err(());
            }
            ExprKind::Unsupported(what) => {
                refusal(self.diags, span, what);
                return Err(());
            }
        };
        let ty = self.expect(span, ty, expected)?;
        Ok(TExpr { ty, span, kind })
    }
}

impl TStmt {
    fn ty(&self) -> Ty {
        match self {
            TStmt::Let { .. } => Ty::Unit,
            TStmt::Expr(expr) => expr.ty,
        }
    }
}

/// Resolve every inference variable, range-check every literal, and build each
/// `println!`'s `printf` format. Returns `false` with a diagnostic when a literal
/// does not fit the type it landed in.
fn finalize_body(body: &mut CheckedBody, vars: &[VarCell], diags: &mut Diags, lints: busty_diag::Lints) -> bool {
    // What each binding is known to hold, for the two errors rustc reports at
    // compile time: `let a: i8 = 100; let b: i8 = 100; a + b` is rustc's
    // `arithmetic_overflow`, and `let d = 0; 10 / d` is its `unconditional_panic`.
    // Only an immutable binding is tracked, because only it cannot be reassigned.
    let values = vec![None; body.locals.len()];
    let bools = vec![None; body.locals.len()];
    let mutable: Vec<bool> = body.locals.iter().map(|local| local.mutable).collect();
    let mut ctx = Finalize { vars, diags, ok: true, values, bools, mutable, reachable: true, lints };
    for local in &mut body.locals {
        local.ty = ctx.resolve(local.ty);
    }
    ctx.block(&mut body.block);
    ctx.ok
}

struct Finalize<'a> {
    vars: &'a [VarCell],
    diags: &'a mut Diags,
    ok: bool,
    /// The value of each binding the folder knows, by `LocalId`.
    values: Vec<Option<i128>>,
    /// The truth of each binding the folder knows, by `LocalId`: a guard held in
    /// a binding prunes its branch the same way a written `true` does.
    bools: Vec<Option<bool>>,
    /// Which bindings may be reassigned: a `mut` binding's value is not a
    /// constant, however it was initialised.
    mutable: Vec<bool>,
    /// How loudly each lint this folder stands in for is reported.
    lints: busty_diag::Lints,
    /// How many `break` statements have been walked inside the loop body being
    /// analysed: a `while` with a constant-true guard and no `break` never
    /// completes, and neither does a `loop` with no `break`.
    /// Whether the code being walked can run. rustc's `arithmetic_overflow` and
    /// `unconditional_panic` are lints on reachable MIR, so a division behind a
    /// guard that folds away is not an error; a block whose guard folds to a
    /// constant that excludes it, and everything after a diverging statement, is
    /// walked with this false.
    reachable: bool,
}

impl Finalize<'_> {
    fn representative(&self, ty: Ty) -> Ty {
        match ty {
            Ty::IntVar(i) | Ty::FloatVar(i) => match self.vars[i as usize].bound {
                Some(bound) => self.representative(bound),
                None => ty,
            },
            other => other,
        }
    }

    /// The concrete type a variable stands for: rustc's fallback is `i32` for an
    /// unconstrained integer and `f64` for an unconstrained float.
    fn resolve(&self, ty: Ty) -> Ty {
        match self.representative(ty) {
            Ty::IntVar(_) => Ty::Int(IntTy::I32),
            Ty::FloatVar(_) => Ty::Float(busty_store::FloatTy::F64),
            other => other,
        }
    }

    /// Report one folded constant problem at the level the lint is set to. A
    /// `Warn` level means the program still builds (as it does under rustc), and
    /// the operation then wraps or traps at run time, which is what this build
    /// does with a value it cannot fold.
    fn lint(&mut self, level: busty_diag::LintLevel, code: Code, span: Span, message: String) {
        match level {
            busty_diag::LintLevel::Deny | busty_diag::LintLevel::Forbid => {
                self.diags.error(code, span, message);
                self.ok = false;
            }
            busty_diag::LintLevel::Warn => {
                self.diags.push(busty_diag::Diagnostic::warning(Some(code), span, message))
            }
            busty_diag::LintLevel::Allow => {}
        }
    }

    /// Whether a block cannot complete: one of its statements cannot complete, or
    /// its tail cannot. The *block's own* type does not say this — an arm's `!` is
    /// unified with the type it fills, which is why `{ return; }` reads as `()` —
    /// so the shape is read structurally, statement by statement, and a statement
    /// is only asked about while the ones before it can still complete.
    fn block_diverges(&self, block: &TBlock) -> bool {
        for stmt in &block.stmts {
            let diverges = match stmt {
                TStmt::Expr(expr) => self.diverges(expr),
                TStmt::Let { init, .. } => self.diverges(init),
            };
            if diverges {
                return true;
            }
        }
        block.tail.as_ref().is_some_and(|tail| self.diverges(tail))
    }

    /// Whether an expression can still complete, read from the shape rather than
    /// from the type: `if` unifies its arms, so `if a { return; } else { return; }`
    /// is `!` while its statement reads `()`. What this decides is whether the
    /// constant folder reaches a statement at all, so the reading follows the
    /// *reachability* rustc's own folding lints follow: a guard that folds leaves
    /// only the branch it takes, `while true` with no reachable `break` never
    /// finishes, and a `loop` finishes only through a `break` of its own that can
    /// run. rustc's own `unreachable_code` lint reads the syntax instead and prints
    /// nothing for `while true { }`; this build has no such diagnostic, so what it
    /// matches is the folding, and `corpus/src/bin/p19_unreachable.rs` against a
    /// real rustc build is where the rule is pinned.
    fn diverges(&self, expr: &TExpr) -> bool {
        match &expr.kind {
            TExprKind::Return(_) | TExprKind::Break | TExprKind::Continue => true,
            TExprKind::Block(block) => self.block_diverges(block),
            TExprKind::If { cond, then, otherwise } => {
                let then_diverges = self.block_diverges(then);
                let else_diverges =
                    otherwise.as_ref().is_some_and(|branch| self.diverges(branch));
                match (self.const_bool(cond), otherwise.is_some()) {
                    (Some(true), _) => then_diverges,
                    (Some(false), true) => else_diverges,
                    (Some(false), false) => false,
                    (None, true) => then_diverges && else_diverges,
                    (None, false) => false,
                }
            }
            TExprKind::While { cond, body } => {
                self.const_bool(cond) == Some(true) && !self.block_breaks(body)
            }
            TExprKind::Loop { body } => !self.block_breaks(body),
            _ => matches!(self.representative(expr.ty), Ty::Never),
        }
    }

    /// Whether a block holds a `break` for the loop around it that can actually
    /// run. A `break` inside a nested loop belongs to that loop, one behind a guard
    /// that folds away never runs, and one after a statement that cannot complete
    /// is unreachable — counting any of them would keep code alive that rustc's
    /// folding never reaches.
    fn block_breaks(&self, block: &TBlock) -> bool {
        for stmt in &block.stmts {
            let (breaks, diverges) = match stmt {
                TStmt::Expr(expr) => (self.expr_breaks(expr), self.diverges(expr)),
                TStmt::Let { init, .. } => (self.expr_breaks(init), self.diverges(init)),
            };
            if breaks {
                return true;
            }
            if diverges {
                return false;
            }
        }
        block.tail.as_ref().is_some_and(|tail| self.expr_breaks(tail))
    }

    /// Whether an expression holds a `break` for the loop around it. A `break`
    /// inside a nested `while` or `loop` targets that loop, not this one.
    fn expr_breaks(&self, expr: &TExpr) -> bool {
        match &expr.kind {
            TExprKind::Break => true,
            TExprKind::While { .. } | TExprKind::Loop { .. } => false,
            TExprKind::Block(block) => self.block_breaks(block),
            TExprKind::If { cond, then, otherwise } => {
                let then_breaks = self.block_breaks(then);
                let else_breaks = otherwise
                    .as_ref()
                    .is_some_and(|branch| self.expr_breaks(branch));
                match (self.const_bool(cond), otherwise.is_some()) {
                    (Some(true), _) => then_breaks,
                    (Some(false), true) => else_breaks,
                    (Some(false), false) => false,
                    (None, true) => then_breaks || else_breaks,
                    (None, false) => then_breaks,
                }
            }
            _ => false,
        }
    }

    /// The truth of a condition the folder can decide, which is what makes a
    /// guard's branch unreachable.
    fn const_bool(&self, expr: &TExpr) -> Option<bool> {
        match &expr.kind {
            TExprKind::Bool(value) => Some(*value),
            TExprKind::Local(id) => self.bools.get(*id as usize).copied().flatten(),
            TExprKind::Block(block) if block.stmts.is_empty() => {
                self.const_bool(block.tail.as_ref()?)
            }
            TExprKind::Unary(UnOp::Not, inner) => self.const_bool(inner).map(|value| !value),
            TExprKind::Binary(op, left, right) => match op {
                BinOp::And => match (self.const_bool(left), self.const_bool(right)) {
                    (Some(false), _) | (_, Some(false)) => Some(false),
                    (Some(true), Some(true)) => Some(true),
                    _ => None,
                },
                BinOp::Or => match (self.const_bool(left), self.const_bool(right)) {
                    (Some(true), _) | (_, Some(true)) => Some(true),
                    (Some(false), Some(false)) => Some(false),
                    _ => None,
                },
                BinOp::Eq => Some(self.const_value(left)? == self.const_value(right)?),
                BinOp::Ne => Some(self.const_value(left)? != self.const_value(right)?),
                BinOp::Lt => Some(self.const_value(left)? < self.const_value(right)?),
                BinOp::Le => Some(self.const_value(left)? <= self.const_value(right)?),
                BinOp::Gt => Some(self.const_value(left)? > self.const_value(right)?),
                BinOp::Ge => Some(self.const_value(left)? >= self.const_value(right)?),
                _ => None,
            },
            _ => None,
        }
    }

    /// The value of an integer constant expression, as far as this compiler
    /// folds one: a literal, a negated literal, an immutable binding whose
    /// initialiser folded, and arithmetic over those.
    fn const_value(&self, expr: &TExpr) -> Option<i128> {
        match &expr.kind {
            TExprKind::Int(value) => Some(*value),
            TExprKind::Unary(UnOp::Neg, inner) => self.const_value(inner).and_then(i128::checked_neg),
            TExprKind::Local(id) => self.values.get(*id as usize).copied().flatten(),
            // `{ a }` is `a`: a block that binds nothing is its tail.
            TExprKind::Block(block) if block.stmts.is_empty() => {
                self.const_value(block.tail.as_ref()?)
            }
            TExprKind::Binary(op, left, right) => {
                let lhs = self.const_value(left)?;
                let rhs = self.const_value(right)?;
                match op {
                    BinOp::Add => lhs.checked_add(rhs),
                    BinOp::Sub => lhs.checked_sub(rhs),
                    BinOp::Mul => lhs.checked_mul(rhs),
                    BinOp::Div if rhs != 0 => lhs.checked_div(rhs),
                    BinOp::Rem if rhs != 0 => lhs.checked_rem(rhs),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn block(&mut self, block: &mut TBlock) {
        let outer = self.reachable;
        for stmt in &mut block.stmts {
            match stmt {
                TStmt::Let { local, init } => {
                    self.expr(init, false);
                    let known = match self.mutable[*local as usize] {
                        true => None,
                        false => self.const_value(init),
                    };
                    self.values[*local as usize] = known;
                    let truth = match self.mutable[*local as usize] {
                        true => None,
                        false => self.const_bool(init),
                    };
                    self.bools[*local as usize] = truth;
                    if self.diverges(init) {
                        // A statement that diverges (`return`, `break`, a call to
                        // a diverging tail) ends the run of code that can execute.
                        self.reachable = false;
                    }
                }
                TStmt::Expr(expr) => {
                    self.expr(expr, false);
                    if self.diverges(expr) {
                        self.reachable = false;
                    }
                }
            }
        }
        if let Some(tail) = &mut block.tail {
            self.expr(tail, false);
        }
        block.ty = self.resolve(block.ty);
        self.reachable = outer;
    }

    fn expr(&mut self, expr: &mut TExpr, negated_literal: bool) {
        expr.ty = self.resolve(expr.ty);
        match &mut expr.kind {
            TExprKind::Int(value) => {
                if negated_literal {
                    // `-128i8` is a negation of the literal 128: the range that
                    // matters is the negative one, and it is checked at the
                    // negation.
                    return;
                }
                let Ty::Int(int) = expr.ty else {
                    self.ok = false;
                    return;
                };
                if *value < int.min() || *value > int.max() {
                    let message = format!("literal out of range for `{}`: {value}", int.name());
                    self.lint(self.lints.overflowing_literals, Code::LITERAL_OUT_OF_RANGE, expr.span, message);
                }
            }
            TExprKind::Float(value) => {
                // `1e400` is an infinity, which no `f32`/`f64` holds: rustc's
                // `overflowing_literals` refuses it, and without this the module
                // reached `llc`, which refused the constant instead.
                if !value.is_finite() {
                    let Ty::Float(float) = expr.ty else {
                        self.ok = false;
                        return;
                    };
                    let message = format!("literal out of range for `{}`: {value}", float.name());
                    self.lint(self.lints.overflowing_literals, Code::LITERAL_OUT_OF_RANGE, expr.span, message);
                }
            }
            TExprKind::Break => {}
            TExprKind::Continue => {}
            TExprKind::Bool(_) | TExprKind::Local(_) => {}
            TExprKind::Unary(UnOp::Neg, inner) => {
                if let TExprKind::Int(value) = &inner.kind {
                    let negated = -(*value);
                    if let Ty::Int(int) = expr.ty {
                        if !int.signed() {
                            // `-1` in a `u8` is rustc's E0600, the same refusal a
                            // negated `u8` variable gets: the fold to a negative
                            // literal hid the operator behind a range error.
                            self.diags.error(
                                Code::BAD_UNARY_OPERAND,
                                expr.span,
                                format!("cannot apply unary operator `-` to type `{}`", int.name()),
                            );
                            self.ok = false;
                            return;
                        }
                        if negated < int.min() || negated > int.max() {
                            let message = format!("literal out of range for `{}`: {negated}", int.name());
                            self.lint(self.lints.overflowing_literals, Code::LITERAL_OUT_OF_RANGE, expr.span, message);
                        }
                    }
                    inner.ty = expr.ty;
                    return;
                }
                // The same check for a negation whose operand is not written as a
                // literal: `let a: i8 = -128; -a` is rustc's `arithmetic_overflow`,
                // and this build folded it and printed `-128`.
                if self.reachable {
                    if let (Some(value), Ty::Int(int)) = (self.const_value(inner), expr.ty) {
                        let negated = value.checked_neg();
                        let out_of_range = match negated {
                            None => true,
                            Some(value) => value < int.min() || value > int.max(),
                        };
                        if out_of_range {
                            let message = format!("this arithmetic operation will overflow `{}`", int.name());
                            self.lint(self.lints.arithmetic_overflow, Code::LITERAL_OUT_OF_RANGE, expr.span, message);
                        }
                    }
                }
                self.expr(inner, false);
            }
            TExprKind::Unary(_, inner) => self.expr(inner, false),
            TExprKind::Binary(op, left, right) => {
                self.expr(left, false);
                self.expr(right, false);
                // Constant folding of the literal subset, for the two errors rustc
                // reports at compile time and this build would otherwise wrap or
                // trap at run time: `127i8 + 1` and `1 / 0`. Both are refusals
                // here, so neither is a program that silently means something else.
                if self.reachable && matches!(expr.ty, Ty::Int(_)) {
                    if let (Some(lhs), Some(rhs)) = (self.const_value(left), self.const_value(right)) {
                        match op {
                            BinOp::Add | BinOp::Sub | BinOp::Mul => {
                                let folded = match op {
                                    BinOp::Add => lhs.checked_add(rhs),
                                    BinOp::Sub => lhs.checked_sub(rhs),
                                    _ => lhs.checked_mul(rhs),
                                };
                                let Ty::Int(int) = expr.ty else { unreachable!() };
                                let out_of_range = match folded {
                                    None => true,
                                    Some(value) => value < int.min() || value > int.max(),
                                };
                                if out_of_range {
                                    let message = format!("this arithmetic operation will overflow `{}`", int.name());
                                    self.lint(self.lints.arithmetic_overflow, Code::LITERAL_OUT_OF_RANGE, expr.span, message);
                                }
                            }
                            BinOp::Div | BinOp::Rem => {
                                let Ty::Int(int) = expr.ty else { unreachable!() };
                                if rhs == 0 {
                                    self.lint(
                                        self.lints.unconditional_panic,
                                        Code::LITERAL_OUT_OF_RANGE,
                                        expr.span,
                                        "this operation will panic at runtime: a constant is divided by zero".to_owned(),
                                    );
                                } else if lhs == int.min() && rhs == -1 {
                                    // The one quotient and remainder that do not
                                    // fit: rustc's `unconditional_panic`, and
                                    // here the CPU's SIGFPE at run time.
                                    let message = format!(
                                        "this operation will panic at runtime: `{}::MIN {} -1` overflows",
                                        int.name(),
                                        op.symbol()
                                    );
                                    self.lint(self.lints.unconditional_panic, Code::LITERAL_OUT_OF_RANGE, expr.span, message);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            TExprKind::Call { args, .. } => {
                for arg in args {
                    self.expr(arg, false);
                }
            }
            TExprKind::Assign { value, .. } => self.expr(value, false),
            TExprKind::If { cond, then, otherwise } => {
                self.expr(cond, false);
                let outer = self.reachable;
                let guard = self.const_bool(cond);
                // A branch the guard excludes cannot run, so an overflow inside it
                // is not a program that would panic: rustc's lints follow
                // reachability. Reachability is restored before each branch, or a
                // guard that excluded the `then` arm would silence the `else` too.
                self.reachable = outer && guard != Some(false);
                self.block(then);
                let then_diverges = self.block_diverges(then);
                let has_else = otherwise.is_some();
                let mut else_diverges = false;
                if let Some(branch) = otherwise {
                    self.reachable = outer && guard != Some(true);
                    self.expr(branch, false);
                    else_diverges = self.diverges(branch);
                }
                // What can run after the `if` is decided by the branch that runs,
                // never by the guard alone: a constant-true guard whose `then` arm
                // finishes leaves the code after it reachable (`if true { … } else
                // { unreachable }`), and a constant-false one leaves it to the
                // `else`. A guard that is not a constant leaves both branches, so
                // the code after runs unless both of them diverge.
                self.reachable = match (guard, has_else) {
                    (Some(true), _) => outer && !then_diverges,
                    (Some(false), true) => outer && !else_diverges,
                    (Some(false), false) => outer,
                    (None, true) => outer && !(then_diverges && else_diverges),
                    (None, false) => outer,
                };
            }
            TExprKind::While { cond, body } => {
                self.expr(cond, false);
                let outer = self.reachable;
                let guard = self.const_bool(cond);
                if guard == Some(false) {
                    self.reachable = false;
                }
                self.block(body);
                let leaves = self.block_breaks(body);
                self.reachable = outer;
                if guard == Some(true) && !leaves {
                    // `while true { }` with no `break` never completes, so what
                    // follows it cannot run and rustc's lints do not fire there.
                    self.reachable = false;
                }
            }
            TExprKind::Loop { body } => {
                let outer = self.reachable;
                self.block(body);
                if !self.block_breaks(body) {
                    self.reachable = false;
                } else {
                    self.reachable = outer;
                }
            }
            TExprKind::Block(block) => self.block(block),
            TExprKind::Return(value) => {
                if let Some(value) = value {
                    self.expr(value, false);
                }
            }
            TExprKind::Print { format, args } => {
                for arg in args.iter_mut() {
                    self.expr(arg, false);
                }
                match printf_format(format, args) {
                    Some(printf) => *format = printf,
                    None => {
                        // Unreachable: the checker refused every non-integer
                        // argument. Kept because a format that silently lost a
                        // specifier would print the wrong number of values.
                        self.diags.error(
                            Code::NOT_BUILT,
                            expr.span,
                            "a `println!` argument had no integer type after finalization",
                        );
                        self.ok = false;
                    }
                }
            }
        }
    }
}


/// The `printf` format for one `println!`: every `%` in the source's text is
/// doubled (a literal percent is not a specifier), each `{}` becomes the
/// specifier of its argument's own width, and `println!`'s newline is appended.
fn printf_format(format: &str, args: &[TExpr]) -> Option<String> {
    let mut out = String::with_capacity(format.len() + args.len() * 3);
    let mut args = args.iter();
    let chars: Vec<char> = format.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        match chars[index] {
            '%' => {
                out.push_str("%%");
                index += 1;
            }
            '{' => {
                // `{}` is two characters and one specifier; the closing brace is
                // consumed here so it is not printed as text.
                match args.next()?.ty {
                    Ty::Int(int) => out.push_str(match (int.signed(), int.bits()) {
                        (true, 64) => "%ld",
                        (true, _) => "%d",
                        (false, 64) => "%lu",
                        (false, _) => "%u",
                    }),
                    // A `bool` prints as `true`/`false`: codegen passes one of two
                    // string constants to this `%s`, so the text is Rust's.
                    Ty::Bool => out.push_str("%s"),
                    _ => return None,
                }
                index += 2;
            }
            other => {
                out.push(other);
                index += 1;
            }
        }
    }
    out.push('\n');
    Some(out)
}
