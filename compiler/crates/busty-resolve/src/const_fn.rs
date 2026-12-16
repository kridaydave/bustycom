//! What a constant initialiser may *call*.
//!
//! A `const fn` is a function this build compiles like any other — the body is
//! checked and codegen'd, so a call outside a constant is a real call. What `const`
//! promises is that the same body can also be *evaluated* where a value is needed
//! before anything runs, and this is that evaluator: a small interpreter over the
//! body registration already holds.
//!
//! It is deliberately narrow, and it says so rather than guessing. Numbers and
//! `bool`s, the arithmetic and comparison operators the length folder already folds,
//! `if`/`else`, `match` on literals, `let` bindings, and calls to other `const fn`s
//! of this crate. Everything else — an allocation, a call to a function that is not
//! `const fn`, a trait method, a closure, a reference — is a `Refused` with the shape
//! it met, never a default and never a partially evaluated value: an evaluator that
//! answers a wrong number is worse than one that refuses.

use std::collections::HashMap;

use busty_syntax::{BodyTree, ExprKind, ExprTree, LetStmt, PatTree, StmtForm, UnOp};

use crate::{LenMiss, LenVal, Resolution};

/// How deep one `const fn` body may call another. A function that recurses without
/// a base case is refused by name at the bound rather than taking the process with it.
const MAX_DEPTH: usize = 64;

/// The parameters one call bound, innermost last.
type Env = Vec<(String, LenVal)>;

/// One `const fn` of this crate, as evaluation needs it: its parameters in order and
/// its body. It is what registration copies out of the parsed file, because the
/// folders run after the syntax tree is gone.
#[derive(Clone, Debug)]
pub struct ConstFn {
    pub params: Vec<String>,
    pub body: BodyTree,
}

/// Every `const fn` of the crate by name, plus the names two items share — an
/// ambiguous name is not evaluated at all, because the wrong body would answer the
/// wrong number.
#[derive(Clone, Debug, Default)]
pub struct ConstFns {
    fns: HashMap<String, ConstFn>,
    ambiguous: std::collections::HashSet<String>,
    /// The same bodies by where they were written. A name two functions share is
    /// not evaluated, but a call that resolved to a *def* is not ambiguous: the
    /// body belongs to that def, and registration joins the two by the item's
    /// span.
    by_span: HashMap<(u16, u32), ConstFn>,
}

impl ConstFns {
    pub fn insert(&mut self, name: String, function: ConstFn) {
        if self.ambiguous.contains(&name) {
            return;
        }
        if self.fns.insert(name.clone(), function).is_some() {
            self.fns.remove(&name);
            self.ambiguous.insert(name);
        }
    }

    pub fn get(&self, name: &str) -> Option<&ConstFn> {
        self.fns.get(name)
    }

    /// A `const fn`'s body by the span it was declared at.
    pub fn at(&self, file: u16, lo: u32) -> Option<&ConstFn> {
        self.by_span.get(&(file, lo))
    }

    /// Record one body under its name and under where it was written.
    pub fn insert_at(&mut self, name: String, file: u16, lo: u32, function: ConstFn) {
        self.by_span.insert((file, lo), function.clone());
        self.insert(name, function);
    }

    pub fn is_empty(&self) -> bool {
        self.fns.is_empty()
    }
}

/// Evaluate `name(args)` where a constant is needed.
pub(crate) fn call(res: &Resolution, name: &str, args: Vec<LenVal>, depth: usize) -> Result<LenVal, LenMiss> {
    let Some(function) = res.const_fns.get(name) else {
        return Err(LenMiss::Refused(format!(
            "the call `{name}`, which is not a `const fn` of this crate that this build evaluates"
        )));
    };
    if function.params.len() != args.len() {
        return Err(LenMiss::Refused(format!(
            "the call `{name}` with {} argument(s), where the function takes {}",
            args.len(),
            function.params.len()
        )));
    }
    if depth >= MAX_DEPTH {
        return Err(LenMiss::Refused(format!(
            "a `const fn` that calls itself more than {MAX_DEPTH} levels deep"
        )));
    }
    let env: Env = function.params.iter().cloned().zip(args).collect();
    body(res, &function.body, &env, depth + 1)
}

fn body(res: &Resolution, body: &BodyTree, env: &Env, depth: usize) -> Result<LenVal, LenMiss> {
    let mut scope: Env = env.clone();
    for stmt in &body.stmts {
        match &stmt.form {
            StmtForm::Let(payload) => {
                let LetStmt { name, init, .. } = &**payload;
                let Some(init) = init else {
                    return Err(LenMiss::Refused("a `let` with no initializer in a `const fn`".to_owned()));
                };
                let value = expr(res, init, &mut scope, depth)?;
                scope.push((name.clone(), value));
            }
            StmtForm::Expr(e) => {
                expr(res, e, &mut scope, depth)?;
            }
            other => {
                return Err(LenMiss::Refused(format!(
                    "a `const fn` body holding {other:?}, which this build does not evaluate"
                )));
            }
        }
    }
    match &body.tail {
        Some(tail) => expr(res, tail, &mut scope, depth),
        None => Err(LenMiss::Refused(
            "a `const fn` that returns no value, which a constant cannot use".to_owned(),
        )),
    }
}

fn expr(res: &Resolution, e: &ExprTree, env: &mut Env, depth: usize) -> Result<LenVal, LenMiss> {
    match &e.kind {
        ExprKind::Int { value, .. } => Ok(LenVal::Int(value.get())),
        ExprKind::Bool(value) => Ok(LenVal::Bool(*value)),
        // A parameter or a `let` binding of this evaluation.
        ExprKind::Path(payload) if payload.segments.len() == 1 => env
            .iter()
            .rev()
            .find(|(name, _)| name == &payload.segments[0])
            .map(|(_, value)| *value)
            .ok_or_else(|| {
                LenMiss::Refused(format!(
                    "the name `{}`, which this evaluation has no value for",
                    payload.segments[0]
                ))
            }),
        ExprKind::Unary(op, inner) => {
            let value = expr(res, inner, env, depth)?;
            match (op, value) {
                (UnOp::Neg, LenVal::Int(v)) => v
                    .checked_neg()
                    .map(LenVal::Int)
                    .ok_or_else(|| LenMiss::Refused("its value overflows an `i128`".to_owned())),
                (UnOp::Not, LenVal::Int(v)) => Ok(LenVal::Int(!v)),
                (UnOp::Not, LenVal::Bool(v)) => Ok(LenVal::Bool(!v)),
                (op, _) => Err(LenMiss::Refused(format!("the operator `{op:?}` over this value"))),
            }
        }
        ExprKind::Binary(op, left, right) => {
            let left = expr(res, left, env, depth)?;
            let right = expr(res, right, env, depth)?;
            crate::len_binary(*op, left, right)
        }
        ExprKind::Cast(payload) => {
            let value = expr(res, &payload.value, env, depth)?;
            crate::len_cast(value, &payload.ty)
        }
        ExprKind::If(payload) => match expr(res, &payload.cond, env, depth)? {
            LenVal::Bool(true) => body(res, &payload.then, env, depth),
            LenVal::Bool(false) => match &payload.otherwise {
                Some(other) => expr(res, other, env, depth),
                None => Err(LenMiss::Refused("an `if` with no `else` in a constant".to_owned())),
            },
            LenVal::Int(_) | LenVal::Unit => Err(LenMiss::Refused("an `if` whose condition is not a `bool`".to_owned())),
        },
        ExprKind::Block(block) => body(res, block, env, depth),
        ExprKind::Match(payload) => {
            let value = expr(res, &payload.scrutinee, env, depth)?;
            for arm in &payload.arms {
                if arm.guard.is_some() {
                    return Err(LenMiss::Refused("a `match` arm with a guard in a constant".to_owned()));
                }
                let mut arm_env = env.clone();
                if !pat_matches(&arm.pattern, value, &mut arm_env)? {
                    continue;
                }
                return expr(res, &arm.body, &mut arm_env, depth);
            }
            Err(LenMiss::Refused("a `match` no arm of which this evaluation selects".to_owned()))
        }
        // A call to another `const fn` of this crate: evaluate it, the arguments first.
        ExprKind::Call(payload) if payload.callee.len() == 1 => {
            let mut values = Vec::with_capacity(payload.args.len());
            for arg in &payload.args {
                values.push(expr(res, arg, env, depth)?);
            }
            call(res, &payload.callee[0], values, depth)
        }
        other => Err(LenMiss::Refused(format!(
            "`{other:?}` in a `const fn` this build evaluates"
        ))),
    }
}

/// Whether a pattern selects this value, binding what it names.
fn pat_matches(pattern: &PatTree, value: LenVal, env: &mut Env) -> Result<bool, LenMiss> {
    match pattern {
        PatTree::Wild => Ok(true),
        PatTree::Binding { name, .. } => {
            env.push((name.clone(), value));
            Ok(true)
        }
        // `x @ P`: `P` decides whether the value matches and the name then holds
        // the whole value — the same value `P` matched, not a part of it. The
        // alternative's bindings are kept out unless it matched, as the `Or` arm
        // below does it.
        PatTree::At { name, pattern, .. } => {
            let mut attempt = env.clone();
            if !pat_matches(pattern, value, &mut attempt)? {
                return Ok(false);
            }
            attempt.push((name.clone(), value));
            *env = attempt;
            Ok(true)
        }
        PatTree::Literal(e) => match (&e.kind, value) {
            (ExprKind::Int { value: want, .. }, LenVal::Int(have)) => Ok(want.get() == have),
            (ExprKind::Bool(want), LenVal::Bool(have)) => Ok(*want == have),
            _ => Err(LenMiss::Refused("a pattern this evaluation cannot compare".to_owned())),
        },
        // An or-pattern selects the value when one of its alternatives does, and
        // only the alternative that matched binds anything: a trial run per
        // alternative keeps the bindings of the ones that did not match out.
        PatTree::Or { alternatives, .. } => {
            for alternative in alternatives {
                let mut attempt = env.clone();
                if pat_matches(alternative, value, &mut attempt)? {
                    *env = attempt;
                    return Ok(true);
                }
            }
            Ok(false)
        }
        other => Err(LenMiss::Refused(format!(
            "the pattern `{other:?}` in a `const fn` this build evaluates"
        ))),
    }
}
