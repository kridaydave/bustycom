//! What a `static`'s initialiser *is*, evaluated where it is declared.
//!
//! A `static` is one place for the whole program: its initialiser is data in the
//! object, not a value a body builds when it reads the name. This is the
//! evaluator that turns the initialiser into that data — literals, aggregates
//! built from them, and calls to `const fn`s of this crate (a constructor such as
//! `AtomicUsize::new(0)` is one), folded once, at the item.
//!
//! It is deliberately narrow and it says so: an allocation, a non-`const`
//! function, a trait method, a closure or a reference is a refusal naming the
//! shape it met. A wrong value is worse than a refusal, and a program this build
//! accepts must be one rustc evaluates the same way.

use busty_store::{AdtKind, ConstData, DefId, ElemTy, FieldName, IntTy, Store, Ty};
use busty_syntax::{BodyTree, ExprKind, ExprTree, PatTree, PathExpr, StmtForm, UnOp};

use crate::{LenMiss, LenVal, ModuleId, Namespace, Resolution};

/// How deep one `const fn` body may call another while folding a `static`.
const MAX_DEPTH: usize = 64;

/// One name this evaluation holds: its value, and — when the value came from a
/// struct literal — that struct's fields in declaration order, which is the order
/// the aggregate's members are in. The list is what turns `x.field` into an index
/// without asking the type checker about a value this evaluation built itself.
#[derive(Clone)]
struct Binding {
    value: ConstData,
    fields: Option<Vec<String>>,
}

/// The parameters and bindings one evaluation has values for, innermost last.
type Env = Vec<(String, Binding)>;

/// What the initialiser is written in: its module, and — inside a `const fn` of an
/// `impl` — the type `Self` names, so `Self::splat64(..)` resolves the way
/// `Data::splat64(..)` does.
#[derive(Clone, Copy)]
struct Ctx {
    module: ModuleId,
    self_def: Option<DefId>,
    /// The integer type an unsuffixed literal takes here: the declared type of the
    /// item, of the field or of the parameter it is being coerced into.
    hint: IntTy,
    /// The item whose body holds the initialiser, and the block it is written in,
    /// when one did: rustc gives a block's items the block's scope, so a `static` a
    /// body declares names the types and functions that body's `use` brought into
    /// it. `memchr` is the shape this exists for — `static FN: AtomicPtr<()> =
    /// AtomicPtr::new(detect as Fn)` inside a macro arm, where `AtomicPtr` is the
    /// arm's import and `detect` is the arm's own `fn`.
    owner: Option<DefId>,
    block: Option<(busty_span::FileId, u32)>,
}

/// The def a path in an initialiser names: the block's own declarations first, as
/// the type resolver asks, and the module's after. A name a block's `use` bound and a
/// name a block's `fn` or `static` declares are both of that block.
fn name_in(store: &Store, res: &Resolution, ctx: Ctx, segments: &[String], ns: Namespace, span: busty_span::Span) -> Option<DefId> {
    if let ([only], Some(owner)) = (segments, ctx.owner) {
        let blocks: Vec<(busty_span::FileId, u32)> = ctx.block.into_iter().collect();
        if let Some(def) = res.nested_name(store, ctx.module, only, ns, owner, &blocks) {
            return Some(def);
        }
    }
    res.item_path(store, ctx.module, segments, false, ns, span).ok()
}

/// Fold a `static`'s initialiser, declared in `module`.
pub(crate) fn fold(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    ty: Ty,
    value: &ExprTree,
    seen: &mut Vec<busty_store::DefId>,
    owner: Option<DefId>,
    block: Option<(busty_span::FileId, u32)>,
) -> Result<ConstData, LenMiss> {
    let mut env: Env = Vec::new();
    let ctx = Ctx { module, self_def: None, hint: int_of(ty), owner, block };
    expr(store, res, ctx, value, &mut env, seen, 0)
}

fn body(
    store: &mut Store,
    res: &mut Resolution,
    ctx: Ctx,
    body: &BodyTree,
    env: &mut Env,
    seen: &mut Vec<busty_store::DefId>,
    depth: usize,
) -> Result<ConstData, LenMiss> {
    let base = env.len();
    let value = statements(store, res, ctx, body, env, seen, depth).and_then(|()| match &body.tail {
        Some(tail) => expr(store, res, ctx, tail, env, seen, depth),
        None => Err(LenMiss::Refused("a `const fn` that returns no value, which a `static` cannot hold".to_owned())),
    });
    env.truncate(base);
    value
}

/// A nested block whose value nothing needs: the statements run, the tail — when
/// there is one — is folded and dropped, and its bindings go out of scope.
fn block_value(
    store: &mut Store,
    res: &mut Resolution,
    ctx: Ctx,
    body: &BodyTree,
    env: &mut Env,
    seen: &mut Vec<busty_store::DefId>,
    depth: usize,
) -> Result<ConstData, LenMiss> {
    let base = env.len();
    let out = statements(store, res, ctx, body, env, seen, depth).and_then(|()| match &body.tail {
        Some(tail) => expr(store, res, ctx, tail, env, seen, depth),
        None => Ok(ConstData::Unit),
    });
    env.truncate(base);
    out
}

fn block(
    store: &mut Store,
    res: &mut Resolution,
    ctx: Ctx,
    body: &BodyTree,
    env: &mut Env,
    seen: &mut Vec<busty_store::DefId>,
    depth: usize,
) -> Result<(), LenMiss> {
    block_value(store, res, ctx, body, env, seen, depth).map(drop)
}

/// How many turns a `while` this evaluation runs is allowed. A table is a few
/// thousand turns; a loop whose condition never stops is refused at the bound
/// rather than taking the process with it.
const MAX_LOOP_TURNS: usize = 1 << 20;

/// The statements of a body, in order. A `let` binds a name this evaluation holds;
/// an assignment writes one; a `while` runs its body while the condition folds
/// true. The bindings a body introduces go out of scope with it, which is what
/// makes the truncation in [`body`] the scope.
fn statements(
    store: &mut Store,
    res: &mut Resolution,
    ctx: Ctx,
    body: &BodyTree,
    env: &mut Env,
    seen: &mut Vec<busty_store::DefId>,
    depth: usize,
) -> Result<(), LenMiss> {
    for stmt in &body.stmts {
        match &stmt.form {
            StmtForm::Let(payload) => {
                let Some(init) = &payload.init else {
                    return Err(LenMiss::Refused("a `let` with no initializer in a `const fn`".to_owned()));
                };
                let value = expr(store, res, ctx, init, env, seen, depth)?;
                let fields = struct_fields(store, res, ctx, init);
                env.push((payload.name.clone(), Binding { value, fields }));
            }
            // A `const` declared inside the body (`const STRIDE: u32 =
            // POW10_MINOR.len() as u32;` in `zmij`'s `compute`). Its value is the
            // initialiser's, folded where the body is, and the name is a binding of
            // this evaluation from here on.
            StmtForm::Item(item) => {
                if let busty_syntax::ItemData::Const(constant) = &item.data {
                    let Some(init) = &constant.value else {
                        return Err(LenMiss::Refused(format!(
                            "a `const {}` with no initialiser, which a `static` cannot hold",
                            constant.name
                        )));
                    };
                    let value = expr(store, res, ctx, init, env, seen, depth)?;
                    let fields = struct_fields(store, res, ctx, init);
                    env.push((constant.name.clone(), Binding { value, fields }));
                }
            }
            StmtForm::Expr(e) => match &e.kind {
                // `x = v` and `x += v`: a write to a binding this evaluation holds.
                // A compound assignment's `value` is the desugared `x op v` — the
                // operator is carried for the checker, which may need the trait —
                // so the folded value *is* the write, and applying the operator a
                // second time multiplies the old value into it (`n += 5; n *= 3`
                // answered 147 where the program means 18).
                ExprKind::Assign(assign) => {
                    let value = expr(store, res, ctx, &assign.value, env, seen, depth)?;
                    write_place(store, res, ctx, env, &assign.place, value)?;
                }
                // `a[i] = v`: one element of an aggregate this evaluation built.
                ExprKind::IndexAssign { base, index, value } => {
                    let element = expr(store, res, ctx, value, env, seen, depth)?;
                    write_index(store, res, ctx, env, base, index, element, seen, depth)?;
                }
                // `while cond { … }`: the condition is folded at every turn and the
                // body run while it holds. A condition this evaluation cannot fold
                // is a refusal naming the loop, not a guess at how many turns it
                // would have taken.
                ExprKind::While(payload) => {
                    let mut turns = 0usize;
                    loop {
                        match expr(store, res, ctx, &payload.cond, env, seen, depth)? {
                            ConstData::Bool(true) => {}
                            ConstData::Bool(false) => break,
                            _ => return Err(LenMiss::Refused("a `while` whose condition is not a `bool`".to_owned())),
                        }
                        turns += 1;
                        if turns > MAX_LOOP_TURNS {
                            return Err(LenMiss::Refused(format!(
                                "a `while` that ran {MAX_LOOP_TURNS} turns without its condition turning false"
                            )));
                        }
                        block(store, res, ctx, &payload.body, env, seen, depth)?;
                    }
                }
                _ => {
                    expr(store, res, ctx, e, env, seen, depth)?;
                }
            },
            other => {
                return Err(LenMiss::Refused(format!(
                    "a `const fn` body holding {other:?}, which this build does not evaluate"
                )));
            }
        }
    }
    Ok(())
}

/// How many elements a repeated array is allowed to become when a write turns it
/// into an aggregate. A table is a few thousand entries at most; a program that
/// writes one element of a million-element repeat is refused rather than
/// materialised.
const MAX_REPEAT_ELEMENTS: u64 = 1 << 16;

/// Write `value` into the place's binding, the innermost binding of that name.
fn write_place(
    store: &mut Store,
    res: &mut Resolution,
    ctx: Ctx,
    env: &mut Env,
    place: &busty_syntax::PlaceTree,
    value: ConstData,
) -> Result<(), LenMiss> {
    let _ = (store, res);
    if place.derefs != 0 {
        return Err(LenMiss::Refused(format!("a write through `*{}`", place.base)));
    }
    let Some((_, slot)) = env.iter_mut().rev().find(|(name, _)| name == &place.base) else {
        return Err(LenMiss::Refused(format!("a write to `{}`, which is not a binding of this evaluation", place.base)));
    };
    // `result.lo = v`: one field of a struct this evaluation built, at the position
    // its literal declared.
    if !place.fields.is_empty() {
        let [busty_store::FieldName::Named(name)] = place.fields.as_slice() else {
            return Err(LenMiss::Refused(format!("a write to a field of `{}`", place.base)));
        };
        let at = slot
            .fields
            .as_ref()
            .and_then(|fields| fields.iter().position(|declared| declared == name));
        let Some(at) = at else {
            return Err(LenMiss::Refused(format!("a write to `{}.{name}`, which this evaluation cannot place", place.base)));
        };
        match &mut slot.value {
            ConstData::Agg(members) | ConstData::Variant(_, members) => match members.get_mut(at) {
                Some(cell) => {
                    *cell = value;
                    return Ok(());
                }
                None => return Err(LenMiss::Refused(format!("a write to `{}.{name}`, past the end of the aggregate", place.base))),
            },
            _ => return Err(LenMiss::Refused(format!("a write to `{}.{name}` of a value that is not a struct", place.base))),
        }
    }
    let _ = ctx;
    slot.value = value;
    slot.fields = None;
    Ok(())
}

/// `a[i] = v`: the element replaced in the aggregate the binding holds. A repeat
/// becomes the array it stands for, because one element of it has been written.
#[allow(clippy::too_many_arguments)]
fn write_index(
    store: &mut Store,
    res: &mut Resolution,
    ctx: Ctx,
    env: &mut Env,
    base: &ExprTree,
    index: &ExprTree,
    element: ConstData,
    seen: &mut Vec<busty_store::DefId>,
    depth: usize,
) -> Result<(), LenMiss> {
    let ExprKind::Path(payload) = &base.kind else {
        return Err(LenMiss::Refused("a write to an element of a value that is not a binding".to_owned()));
    };
    if payload.segments.len() != 1 {
        return Err(LenMiss::Refused(format!(
            "a write to an element of `{}`, which is not a binding of this evaluation",
            payload.segments.join("::")
        )));
    }
    let name = &payload.segments[0];
    let at = match expr(store, res, ctx, index, env, seen, depth)? {
        ConstData::Int(at, _) => usize::try_from(at).map_err(|_| LenMiss::Refused("a negative index".to_owned()))?,
        _ => return Err(LenMiss::Refused("a write to an index that is not a number".to_owned())),
    };
    let Some((_, slot)) = env.iter_mut().rev().find(|(bound, _)| bound == name) else {
        return Err(LenMiss::Refused(format!("a write to `{name}`, which is not a binding of this evaluation")));
    };
    match &mut slot.value {
        ConstData::Agg(members) => match members.get_mut(at) {
            Some(cell) => {
                *cell = element;
                Ok(())
            }
            None => Err(LenMiss::Refused(format!("a write at index {at}, past the end of the array"))),
        },
        ConstData::Repeat(value, len) => {
            if *len > MAX_REPEAT_ELEMENTS {
                return Err(LenMiss::Refused(format!(
                    "a write into one element of a repeat of {len} values, which this evaluation would have to build whole (its bound is {MAX_REPEAT_ELEMENTS})"
                )));
            }
            if at as u64 >= *len {
                return Err(LenMiss::Refused(format!("a write at index {at}, past the end of the array")));
            }
            let mut members = vec![(**value).clone(); *len as usize];
            members[at] = element;
            slot.value = ConstData::Agg(members);
            Ok(())
        }
        _ => Err(LenMiss::Refused(format!("a write to an element of `{name}`, which is not an array this evaluation built"))),
    }
}

fn expr(
    store: &mut Store,
    res: &mut Resolution,
    ctx: Ctx,
    e: &ExprTree,
    env: &mut Env,
    seen: &mut Vec<busty_store::DefId>,
    depth: usize,
) -> Result<ConstData, LenMiss> {
    match &e.kind {
        ExprKind::Int { value, suffix } => Ok(ConstData::Int(value.get(), suffix.unwrap_or(ctx.hint))),
        // A float literal is the value it wrote: `serde_json`'s `static POW10`
        // is 309 of them, and a table of powers of ten is data, not code. The
        // *type* is what says how wide the value is laid out, so the fold keeps
        // the number and each emitter takes the bits of its own width.
        ExprKind::Float { value, .. } => Ok(ConstData::Float(*value)),
        ExprKind::Bool(value) => Ok(ConstData::Bool(*value)),
        ExprKind::Char(value) => Ok(ConstData::Char(*value)),
        ExprKind::Unit => Ok(ConstData::Unit),
        // A literal's bytes are a value; where they land in the object is the
        // type's answer, so the fold carries them and the emitter places them.
        ExprKind::Str(text) => Ok(ConstData::Bytes(text.as_bytes().to_vec())),
        ExprKind::ByteStr(bytes) => Ok(ConstData::Bytes(bytes.clone())),
        // `*ARR.as_ptr().add(k)`: one element of an array constant, read through
        // the address it carries. It is `ARR[k]` and nothing else — the address is
        // the array's own and the offset is a constant — so the fold reads the
        // element rather than modelling an address. `zmij`'s table generator reads
        // its two seed arrays exactly this way.
        ExprKind::Unary(UnOp::Deref, inner) => {
            if let Some((array, index)) = pointer_index(inner) {
                let base = expr(store, res, ctx, array, env, seen, depth)?;
                let at = expr(store, res, ctx, index, env, seen, depth)?;
                let (ConstData::Agg(members) | ConstData::Variant(_, members), ConstData::Int(at, _)) = (&base, &at) else {
                    return Err(LenMiss::Refused("an index through a pointer into a value that is not an array this evaluation built".to_owned()));
                };
                let at = usize::try_from(*at).map_err(|_| LenMiss::Refused("a negative index".to_owned()))?;
                return members
                    .get(at)
                    .cloned()
                    .ok_or_else(|| LenMiss::Refused(format!("an index of {at}, past the end of the array")));
            }
            match expr(store, res, ctx, inner, env, seen, depth)? {
                ConstData::Bytes(bytes) => Ok(ConstData::Agg(bytes.into_iter().map(|byte| ConstData::Int(i128::from(byte), IntTy::U8)).collect())),
                _ => Err(LenMiss::Refused("a dereference of a value that is not a literal's bytes".to_owned())),
            }
        }
        // `&value` in a `static`: the value is folded here and the *type* is what
        // says the address — a `&[&str]` is a pointer and a length, a `&[i64]` the
        // same, a `&i64` one word — so the fold carries the value and the emitter
        // places it in read-only data (as it already does for a literal's bytes).
        // rustc promotes such a reference out of the temporary it was written in;
        // here the promoted value *is* the initialiser, so nothing is built at run
        // time and nothing can dangle.
        //
        // A reference to a *name* stays refused: `&SOME_CONST` asks for the address
        // of a constant this evaluation only has the value of, and `&SOME_STATIC`
        // asks for another global's address, which is a relocation this build does
        // not emit. A `&mut` promises a place to write, and read-only data is not
        // one.
        ExprKind::Ref { inner, mutable: false } => {
            let names_a_static = match &inner.kind {
                ExprKind::Path(payload) => payload
                    .segments
                    .last()
                    .and_then(|name| res.lookup_value(store, ctx.module, name))
                    .and_then(|def| res.value_item(def))
                    .is_some_and(|item| item.is_static),
                _ => false,
            };
            // `&SOME_STATIC` asks for another global's address, which is a
            // relocation this build does not emit; rustc's own `&CONST` is not that
            // question — a constant has no storage, so each use is a promoted copy
            // of its value, which is what folding it here places.
            if names_a_static {
                return Err(LenMiss::Refused("a reference to a static this build cannot place in read-only data".to_owned()));
            }
            expr(store, res, ctx, inner, env, seen, depth)
        }
        ExprKind::Ref { mutable: true, .. } => Err(LenMiss::Refused("a mutable reference".to_owned())),
        // A parameter or a `let` binding of this evaluation, and — when the name
        // is not one — a module-level constant or a unit variant such as `None`.
        ExprKind::Path(payload) if payload.segments.len() == 1 => {
            match env.iter().rev().find(|(name, _)| name == &payload.segments[0]) {
                Some((_, binding)) => Ok(binding.value.clone()),
                None => path_value(store, res, ctx, &payload.segments, seen, depth),
            }
        }
        ExprKind::Path(payload) => path_value(store, res, ctx, &payload.segments, seen, depth),
        // Arithmetic, comparisons and casts over scalars are what the length
        // folder already folds; an aggregate built by hand is below.
        // Arithmetic over values this evaluation already knows: the operands are
        // folded first, so `Self::splat64(v) >> 32` is an operator over a folded
        // call rather than the scalar folder meeting a call it cannot read.
        ExprKind::Binary(op, left, right) => {
            let folded = (|| {
                let left = expr(store, res, ctx, left, env, seen, depth)?;
                let right = expr(store, res, ctx, right, env, seen, depth)?;
                binary(ctx, *op, &left, &right)
            })();
            // A failure of the fold is reported, not the failure of the scalar
            // fallback: the fallback reads the whole expression as a constant, so a
            // local in it answers "`x` is not a constant in scope" — a sentence
            // about a different question than the one that failed.
            match folded {
                Ok(value) => Ok(value),
                Err(primary) => scalar(store, res, ctx, e).map_err(|_| primary),
            }
        }
        ExprKind::Unary(op @ (UnOp::Neg | UnOp::Not), inner) => {
            let folded = (|| {
                let value = expr(store, res, ctx, inner, env, seen, depth)?;
                let value = len_of(&value).ok_or_else(|| LenMiss::Refused("an operand that is not a number".to_owned()))?;
                let negated = match (op, value) {
                    (UnOp::Neg, LenVal::Int(v)) => {
                        v.checked_neg().map(LenVal::Int).ok_or_else(|| LenMiss::Refused("its value overflows an `i128`".to_owned()))?
                    }
                    (UnOp::Not, LenVal::Int(v)) => LenVal::Int(!v),
                    (UnOp::Not, LenVal::Bool(v)) => LenVal::Bool(!v),
                    _ => return Err(LenMiss::Refused("the operator over this value".to_owned())),
                };
                typed(negated, ctx.hint)
            })();
            // A failure of the fold is reported, not the failure of the scalar
            // fallback: the fallback reads the whole expression as a constant, so a
            // local in it answers "`x` is not a constant in scope" — a sentence
            // about a different question than the one that failed.
            match folded {
                Ok(value) => Ok(value),
                Err(primary) => scalar(store, res, ctx, e).map_err(|_| primary),
            }
        }
        ExprKind::Cast(cast) => {
            let folded = (|| {
                let value = expr(store, res, ctx, &cast.value, env, seen, depth)?;
                // A function's address cast to a pointer or an integer is the
                // symbol it already is, and `FnAddr` is what the emitter places a
                // relocation for: a number here would be an address that is wrong at
                // link time. `memchr` writes `detect as *mut ()` in a `static`'s
                // initialiser, which is this arm; the module-level spelling of the
                // same thing has been a value since a function's address became one.
                // The checker already judged this cast — `castable` plus the
                // signature comparison — and the emitter is what places an address.
                // A `fn` pointer or a raw pointer slot gets a `ptr` relocation to the
                // function's own symbol; an integer slot is refused there by name. The
                // target type is not read here because a cast through an alias
                // (`memchr`'s `type Fn = *mut ()`) is a `TySrc::Named` and this
                // folder has no scope to expand it in.
                if matches!(value, ConstData::FnAddr(_)) {
                    return Ok(value);
                }
                let value = len_of(&value).ok_or_else(|| LenMiss::Refused("an operand that is not a number".to_owned()))?;
                let target = cast_int(&cast.ty).unwrap_or(ctx.hint);
                crate::len_cast(value, &cast.ty).and_then(|value| typed(value, target))
            })();
            // A failure of the fold is reported, not the failure of the scalar
            // fallback: the fallback reads the whole expression as a constant, so a
            // local in it answers "`x` is not a constant in scope" — a sentence
            // about a different question than the one that failed.
            match folded {
                Ok(value) => Ok(value),
                Err(primary) => scalar(store, res, ctx, e).map_err(|_| primary),
            }
        }
        // A branch is a block, and a block with no tail is `()`: `if x == 0 { y +=
        // 1; }` in a `const fn` body is the statement form, and folding it as a
        // value-taking body was "a `const fn` that returns no value" for a body
        // that returns nothing on purpose. The no-`else` form keeps rustc's rule:
        // a branch with a *value* and no `else` is `E0317`, not a value.
        ExprKind::If(payload) => match expr(store, res, ctx, &payload.cond, env, seen, depth)? {
            ConstData::Bool(true) => block_value(store, res, ctx, &payload.then, env, seen, depth),
            ConstData::Bool(false) => match &payload.otherwise {
                Some(other) => expr(store, res, ctx, other, env, seen, depth),
                None if payload.then.tail.is_none() => Ok(ConstData::Unit),
                None => Err(LenMiss::Refused("an `if` with no `else` whose branch has a value".to_owned())),
            },
            _ => Err(LenMiss::Refused("an `if` whose condition is not a `bool`".to_owned())),
        },
        // `unsafe { … }` is a scope and nothing else: the checker polices what runs
        // in it, and the fold reads the block inside.
        ExprKind::Unsafe(inner) => expr(store, res, ctx, inner, env, seen, depth),
        // A block in expression position is its tail, or `()` when it has none: the
        // `else { … }` of a statement-shaped `if` is exactly that.
        ExprKind::Block(block) => block_value(store, res, ctx, block, env, seen, depth),
        ExprKind::Tuple(elements) => {
            let mut members = Vec::with_capacity(elements.len());
            for element in elements {
                members.push(expr(store, res, ctx, element, env, seen, depth)?);
            }
            Ok(ConstData::Agg(members))
        }
        ExprKind::Array { elements } => {
            let mut members = Vec::with_capacity(elements.len());
            for element in elements {
                members.push(expr(store, res, ctx, element, env, seen, depth)?);
            }
            Ok(ConstData::Agg(members))
        }
        ExprKind::Repeat { value, len, len_span } => {
            // The length is read with `Self` bound to the type the body is written
            // in: a table's own `[0u8; if Self::ENABLE { … } else { 0 }]` names the
            // impl's associated constant, and no module holds that name.
            let len = match crate::array_len_value_of(store, res, ctx.module, len, ctx.self_def.map(Ty::Adt)) {
                crate::LenFold::Value(len) => len,
                crate::LenFold::Waiting => return Err(LenMiss::Waiting),
                crate::LenFold::Refused(reason) => {
                    return Err(LenMiss::Refused(format!("a repeated length that is {reason}")))
                }
            };
            let _ = len_span;
            let value = expr(store, res, ctx, value, env, seen, depth)?;
            Ok(ConstData::Repeat(Box::new(value), len))
        }
        ExprKind::StructLit(literal) => {
            let Some((def, variant)) = adt_of_path(store, res, ctx, &literal.path, literal.path_span) else {
                return Err(LenMiss::Refused(format!(
                    "the literal `{} {{ … }}`, whose type this evaluation cannot name",
                    literal.path.join("::")
                )));
            };
            let Some(adt) = res.adt(def).cloned() else {
                return Err(LenMiss::Refused(format!("the type `{}`", literal.path.join("::"))));
            };
            let fields = adt.variants.get(variant as usize).map(|row| row.fields.clone()).unwrap_or_default();
            let mut members = vec![None; fields.len()];
            for (name, written, _span) in &literal.fields {
                let Some(index) = adt.field_index(variant, name) else {
                    return Err(LenMiss::Refused(format!(
                        "a field `{}` that `{}` does not declare",
                        match name {
                            FieldName::Named(name) => name.clone(),
                            FieldName::Index(index) => index.to_string(),
                        },
                        literal.path.join("::")
                    )));
                };
                let field_ty = fields[index as usize].ty;
                let field_ctx = Ctx { hint: int_of(field_ty), ..ctx };
                let value = expr(store, res, field_ctx, written, env, seen, depth)?;
                members[index as usize] = Some(value);
            }
            let mut payload = Vec::with_capacity(fields.len());
            for member in members {
                let Some(value) = member else {
                    return Err(LenMiss::Refused(format!(
                        "a `{} {{ … }}` literal with a field left out (only every field written is evaluated)",
                        literal.path.join("::")
                    )));
                };
                payload.push(value);
            }
            Ok(match adt.kind {
                AdtKind::Struct => ConstData::Agg(payload),
                AdtKind::Enum => ConstData::Variant(variant, payload),
                // A union's fields live at one offset and only some are written;
                // the value tree has no way to say which, so it is refused here
                // rather than emitted as its first field.
                AdtKind::Union => {
                    return Err(LenMiss::Refused(format!("a `{}` union literal", literal.path.join("::"))))
                }
            })
        }
        // `h.lo`: a named field of a struct this evaluation built. The aggregate is
        // in declaration order, and the position is the one the value's own field
        // list names — recorded when the struct literal that built it was folded,
        // so no type has to be consulted for a value this evaluation made.
        ExprKind::Field(payload) => {
            let base = expr(store, res, ctx, &payload.base, env, seen, depth)?;
            let at = field_at(store, res, ctx, env, &payload.base, &payload.field).ok_or_else(|| {
                LenMiss::Refused(format!("the field `{}`, which this evaluation cannot place", payload.field.describe()))
            })?;
            match base {
                ConstData::Agg(members) | ConstData::Variant(_, members) => members
                    .get(at)
                    .cloned()
                    .ok_or_else(|| LenMiss::Refused(format!("the field `{}`, past the end of the aggregate", payload.field.describe()))),
                _ => Err(LenMiss::Refused(format!("the field `{}` of a value that is not a struct", payload.field.describe()))),
            }
        }
        // `[K, 2][1]`: an index into an array this evaluation already built.
        ExprKind::Index { base, index } => {
            let base = expr(store, res, ctx, base, env, seen, depth)?;
            let at = expr(store, res, ctx, index, env, seen, depth)?;
            let (ConstData::Agg(members) | ConstData::Variant(_, members), ConstData::Int(at, _)) = (&base, &at) else {
                return Err(LenMiss::Refused("an index into a value that is not an array this evaluation built".to_owned()));
            };
            let at = usize::try_from(*at).map_err(|_| LenMiss::Refused("a negative index".to_owned()))?;
            members
                .get(at)
                .cloned()
                .ok_or_else(|| LenMiss::Refused(format!("an index of {at}, past the end of the array")))
        }
        // A method over a value this evaluation already built: an array's `len`,
        // and the integer methods a table computes with. Anything else names the
        // method rather than folding it as something it is not.
        ExprKind::MethodCall(payload) => method_value(store, res, ctx, payload, env, seen, depth),
        ExprKind::Call(call) => call_value(store, res, ctx, call, env, seen, depth),
        // `match` over a value this evaluation already folded. A table built by a
        // `const fn` tests its cursor against ranges and variants —
        // `serde_json`'s `HEX0`/`HEX1` are `match decode_hex_val_slow(ch as u8) {
        // Some(val) => …, None => -1 }`, evaluated once at the `static` — and the
        // arms are folded here exactly as an `if` chain would be, one arm at a
        // time until one is known to match.
        ExprKind::Match(payload) => {
            let scrutiny = expr(store, res, ctx, &payload.scrutinee, env, seen, depth)?;
            // A scrutinee this evaluation has no comparand for is refused, never
            // folded: `match "hi" { "hi" => 1, _ => 0 }` compares two byte strings
            // happily and yields a value rustc will not compute — a `str` cannot be
            // matched in a constant at all (E0658), and a float has no pattern. A
            // confident answer for a shape the language refuses is the one outcome
            // worse than a refusal.
            if matches!(scrutiny, ConstData::Bytes(_) | ConstData::Float(_)) {
                return Err(LenMiss::Refused(
                    "a `match` on a string or a float in a `static`, which rustc refuses to match in a constant".to_owned(),
                ));
            }
            for arm in &payload.arms {
                let mut bound: Vec<(String, Binding)> = Vec::new();
                if !matches_pattern(store, res, ctx, &arm.pattern, &scrutiny, &mut bound)? {
                    continue;
                }
                let base = env.len();
                env.extend(bound);
                let held = match &arm.guard {
                    None => Ok(true),
                    Some(guard) => match expr(store, res, ctx, guard, env, seen, depth) {
                        Ok(ConstData::Bool(value)) => Ok(value),
                        Ok(_) => Err(LenMiss::Refused("a `match` guard that is not a `bool`".to_owned())),
                        Err(miss) => Err(miss),
                    },
                };
                let value = match held {
                    Ok(false) => {
                        env.truncate(base);
                        continue;
                    }
                    Ok(true) => expr(store, res, ctx, &arm.body, env, seen, depth),
                    Err(miss) => Err(miss),
                };
                env.truncate(base);
                return value;
            }
            Err(LenMiss::Refused("a `match` whose arms this evaluation cannot tell apart from the value".to_owned()))
        }
        other => Err(LenMiss::Refused(format!(
            "`{other:?}` in a `static` this build evaluates"
        ))),
    }
}

/// Whether one arm's pattern matches a value this evaluation holds, binding the
/// names it introduces into `bound`.
///
/// A shape no arm here reads is a **refusal**, not a non-match: a pattern this
/// evaluation cannot decide would silently fall through to the next arm and take a
/// value the program never reaches. The shapes a table's `const fn` writes —
/// wildcards, bindings, literals, ranges, `Option`'s and a declared enum's
/// variants, and `A | B` — are the ones below.
fn matches_pattern(
    store: &mut Store,
    res: &mut Resolution,
    ctx: Ctx,
    pattern: &PatTree,
    value: &ConstData,
    bound: &mut Vec<(String, Binding)>,
) -> Result<bool, LenMiss> {
    match pattern {
        PatTree::Wild => Ok(true),
        // `x` binds, `None` does not: rustc resolves a pattern's name as a variant
        // or a constant first and binds only what names nothing. `serde_json`'s
        // table writes the unit variant, which this layer parses as a binding.
        PatTree::Binding { name, .. } => {
            if name == "None" && res.variant_binding(ctx.module, "None").is_none() {
                return Ok(matches!(value, ConstData::Option(None)));
            }
            if let Some((def, tag)) = res.variant_binding(ctx.module, name) {
                if res.adt(def).and_then(|adt| adt.variants.get(tag as usize)).is_some_and(|row| row.fields.is_empty()) {
                    return Ok(data_eq(value, &ConstData::Variant(tag, Vec::new())) == Some(true));
                }
            }
            bound.push((name.clone(), Binding { value: value.clone(), fields: None }));
            Ok(true)
        }
        PatTree::At { name, pattern, .. } => {
            bound.push((name.clone(), Binding { value: value.clone(), fields: None }));
            matches_pattern(store, res, ctx, pattern, value, bound)
        }
        PatTree::Literal(literal) => {
            let held = expr(store, res, ctx, literal, &mut Vec::new(), &mut Vec::new(), 0)?;
            Ok(data_eq(value, &held) == Some(true))
        }
        PatTree::Range { lo, hi, inclusive, .. } => {
            let ConstData::Int(held, _) = value else {
                return Err(LenMiss::Refused("a range pattern over a value that is not an integer".to_owned()));
            };
            let mut at = |end: &Option<Box<PatTree>>| -> Result<Option<i128>, LenMiss> {
                let Some(end) = end else { return Ok(None) };
                let folded = expr(store, res, ctx, &end_literal(res, end)?, &mut Vec::new(), &mut Vec::new(), 0)?;
                match folded {
                    ConstData::Int(value, _) => Ok(Some(value)),
                    _ => Err(LenMiss::Refused("a range pattern whose end is not an integer".to_owned())),
                }
            };
            let low = at(lo)?;
            let high = at(hi)?;
            let above = low.is_none_or(|low| *held >= low);
            let below = high.is_none_or(|high| match inclusive {
                true => *held <= high,
                false => *held < high,
            });
            Ok(above && below)
        }
        PatTree::Or { alternatives, .. } => {
            for alternative in alternatives {
                let mut attempt = bound.clone();
                if matches_pattern(store, res, ctx, alternative, value, &mut attempt)? {
                    *bound = attempt;
                    return Ok(true);
                }
            }
            Ok(false)
        }
        // `Some(p)` over the builtin `Option`, and a declared enum's variant: the
        // arm's own sub-patterns are matched against the payload, in order.
        PatTree::Variant { path, path_span, args, .. } => {
            let payload: Vec<ConstData> = match value {
                ConstData::Option(Some(inner)) if path.last().map(String::as_str) == Some("Some") => vec![(**inner).clone()],
                ConstData::Option(None) if path.last().map(String::as_str) == Some("None") => Vec::new(),
                ConstData::Variant(tag, members) => match variant_of_call(store, res, ctx, path, *path_span) {
                    Some((_, named)) if named == *tag => members.clone(),
                    _ => return Ok(false),
                },
                ConstData::Agg(members) => {
                    // A tuple struct's pattern is a `Variant` with a struct path.
                    match variant_of_call(store, res, ctx, path, *path_span) {
                        Some((def, 0)) if res.adt(def).is_some_and(|adt| adt.kind == AdtKind::Struct) => members.clone(),
                        _ => return Ok(false),
                    }
                }
                _ => return Ok(false),
            };
            if payload.len() != args.len() {
                return Ok(false);
            }
            for (pattern, value) in args.iter().zip(payload.iter()) {
                if !matches_pattern(store, res, ctx, pattern, value, bound)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        PatTree::Tuple { elems, .. } => {
            let ConstData::Agg(members) = value else { return Ok(false) };
            if members.len() != elems.len() {
                return Ok(false);
            }
            for (pattern, value) in elems.iter().zip(members.iter()) {
                if !matches_pattern(store, res, ctx, pattern, value, bound)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        other => Err(LenMiss::Refused(format!("the pattern `{other:?}` in a `const fn` this evaluation folds"))),
    }
}

/// A range pattern's written end as the literal expression it is: the fold
/// evaluates a `const fn`'s patterns the way it evaluates its expressions, and the
/// syntax keeps an end as a pattern so a nested range can be reported.
fn end_literal(res: &Resolution, end: &PatTree) -> Result<ExprTree, LenMiss> {
    match end {
        PatTree::Literal(literal) => Ok(literal.clone()),
        PatTree::Binding { .. } | PatTree::Wild => Err(LenMiss::Refused(
            "a range pattern with a named or open end, which this evaluation cannot read".to_owned(),
        )),
        other => Err(LenMiss::Refused(format!("the range end `{other:?}` in a `const fn` this evaluation folds"))),
    }
}

/// Whether two values this evaluation built are the same value. Structural, in the
/// bit patterns the fold already carries: an `Int` is compared at its own width's
/// bit pattern, which is what makes `-1` an `i16` and `0xFFFF` one value.
fn data_eq(left: &ConstData, right: &ConstData) -> Option<bool> {
    match (left, right) {
        (ConstData::Int(a, ta), ConstData::Int(b, tb)) => {
            if ta.bits() == tb.bits() {
                Some(a == b)
            } else {
                Some(wrap_int(*a, *ta) == wrap_int(*b, *tb))
            }
        }
        (ConstData::Bool(a), ConstData::Bool(b)) => Some(a == b),
        (ConstData::Char(a), ConstData::Char(b)) => Some(a == b),
        (ConstData::Float(a), ConstData::Float(b)) => Some(a.to_bits() == b.to_bits()),
        (ConstData::Unit, ConstData::Unit) => Some(true),
        (ConstData::Bytes(a), ConstData::Bytes(b)) => Some(a == b),
        (ConstData::Option(a), ConstData::Option(b)) => match (a, b) {
            (None, None) => Some(true),
            (Some(a), Some(b)) => data_eq(a, b),
            _ => Some(false),
        },
        (ConstData::Variant(at, a), ConstData::Variant(bt, b)) => {
            if at != bt || a.len() != b.len() {
                return Some(false);
            }
            a.iter().zip(b.iter()).try_fold(true, |same, (a, b)| Some(same && data_eq(a, b)?))
        }
        (ConstData::Agg(a), ConstData::Agg(b)) => {
            if a.len() != b.len() {
                return Some(false);
            }
            a.iter().zip(b.iter()).try_fold(true, |same, (a, b)| Some(same && data_eq(a, b)?))
        }
        (ConstData::Repeat(a, al), ConstData::Repeat(b, bl)) => {
            if al != bl {
                return Some(false);
            }
            data_eq(a, b)
        }
        (ConstData::FnAddr(a), ConstData::FnAddr(b)) => Some(a == b),
        _ => Some(false),
    }
}

/// The field names a struct literal declares, in declaration order — the order its
/// aggregate's members are in. `None` for any other initialiser: a value this
/// evaluation did not see built has no field list, and a field of it is refused by
/// name rather than guessed.
fn struct_fields(store: &mut Store, res: &mut Resolution, ctx: Ctx, init: &ExprTree) -> Option<Vec<String>> {
    // `unsafe { … }` and `{ … }` are scopes around the expression that has the
    // shape, so they are peeled before it is read.
    let init = peel(init);
    // `if c { T { … } } else { T { … } }` has one type across both branches, so
    // either branch names it.
    if let ExprKind::If(payload) = &init.kind {
        return payload
            .then
            .tail
            .as_deref()
            .and_then(|then| struct_fields(store, res, ctx, then))
            .or_else(|| payload.otherwise.as_deref().and_then(|other| struct_fields(store, res, ctx, other)));
    }
    // A call names its own return type: `let result = Self::compute(i);` is a
    // struct the callee declares, and its fields are that type's.
    if let ExprKind::Call(call) = &init.kind {
        let def = res
            .item_path(store, ctx.module, &call.callee, false, Namespace::Value, call.callee_span)
            .ok()
            .or_else(|| associated_fn(store, res, ctx, &call.callee, call.callee_span));
        if let Some(def) = def {
            if let Some(Ty::Adt(element)) = res.sig(def).map(|sig| sig.ret) {
                return fields_of(res, element);
            }
        }
    }
    // A literal names its own type.
    if let ExprKind::StructLit(literal) = &init.kind {
        let def = res.item_path(store, ctx.module, &literal.path, false, Namespace::Type, literal.path_span).ok()?;
        return fields_of(res, def);
    }
    // `*ARR.as_ptr().add(k)` is one element of `ARR`, and `ARR`'s declared type is
    // the element's: `zmij` reads its table of 128-bit significands this way, then
    // asks for `.hi` and `.lo` of what it read.
    if let ExprKind::Unary(UnOp::Deref, inner) = &init.kind {
        if let Some((array, _)) = pointer_index(inner) {
            if let ExprKind::Path(payload) = &array.kind {
                let def = res.item_path(store, ctx.module, &payload.segments, false, Namespace::Value, busty_span::Span::DUMMY).ok()?;
                let item = res.value_item(def)?;
                if let Ty::Array { elem: ElemTy::Adt(element), .. } = item.ty {
                    return fields_of(res, element);
                }
            }
        }
    }
    None
}

/// The expression inside single-statement scopes: `unsafe { x }` and `{ x }` are
/// the expression that carries the shape.
fn peel(mut init: &ExprTree) -> &ExprTree {
    loop {
        let next = match &init.kind {
            ExprKind::Unsafe(inner) => inner.as_ref(),
            ExprKind::Block(block) if block.stmts.is_empty() => match &block.tail {
                Some(tail) => tail.as_ref(),
                None => return init,
            },
            _ => return init,
        };
        init = next;
    }
}

/// A struct's field names in declaration order.
fn fields_of(res: &Resolution, def: DefId) -> Option<Vec<String>> {
    let adt = res.adt(def)?;
    Some(adt.variants.first()?.fields.iter().filter_map(|field| field.name.clone()).collect())
}

/// The position of `field` in the aggregate the base expression built: the field
/// list a struct literal recorded for the binding, or the literal's own.
///
/// A base that is no binding of this evaluation asks its declared shape instead:
/// `unsafe { *POW10_MAJOR.as_ptr().add(k) }.hi` reads one element of a table of
/// structs, and the array's element type names the fields in the order the
/// aggregate was built with. That shape is the pointer read itself, so the value
/// in hand is the element and only its field list is missing.
fn field_at(
    store: &mut Store,
    res: &mut Resolution,
    ctx: Ctx,
    env: &Env,
    base: &ExprTree,
    field: &busty_store::FieldName,
) -> Option<usize> {
    let name = match field {
        busty_store::FieldName::Named(name) => name,
        // A tuple field is reached by its position, and a tuple struct's fields are
        // built in declaration order: `V::from(1).0` is the aggregate's first member.
        // A position is not a name, so nothing has to be looked up for it.
        busty_store::FieldName::Index(index) => return Some(*index as usize),
    };
    if let ExprKind::Path(payload) = &base.kind {
        if payload.segments.len() == 1 {
            if let Some((_, binding)) = env.iter().rev().find(|(bound, _)| bound == &payload.segments[0]) {
                return binding.fields.as_ref()?.iter().position(|declared| declared == name);
            }
        }
    }
    struct_fields(store, res, ctx, base)?.iter().position(|declared| declared == name)
}

/// `*ARR.as_ptr().add(k)`: the array and the index, when the expression is exactly
/// that chain — an array constant's own address plus a constant offset.
fn pointer_index<'a>(inner: &'a ExprTree) -> Option<(&'a ExprTree, &'a ExprTree)> {
    let ExprKind::MethodCall(add) = &inner.kind else { return None };
    if add.name != "add" || add.args.len() != 1 {
        return None;
    }
    let ExprKind::MethodCall(as_ptr) = &add.receiver.kind else { return None };
    if as_ptr.name != "as_ptr" || !as_ptr.args.is_empty() {
        return None;
    }
    Some((&as_ptr.receiver, &add.args[0]))
}

/// A method call over a value this evaluation holds.
///
/// The set is what a table computes with: `len` on an array this evaluation built,
/// and the wrapping integer methods. Everything else is refused by name — a method
/// this build does not fold is a wall with a sentence, never a value guessed from
/// the receiver.
fn method_value(
    store: &mut Store,
    res: &mut Resolution,
    ctx: Ctx,
    call: &busty_syntax::MethodCallExpr,
    env: &mut Env,
    seen: &mut Vec<busty_store::DefId>,
    depth: usize,
) -> Result<ConstData, LenMiss> {
    let receiver = expr(store, res, ctx, &call.receiver, env, seen, depth)?;
    let mut args = Vec::with_capacity(call.args.len());
    for arg in &call.args {
        args.push(expr(store, res, ctx, arg, env, seen, depth)?);
    }
    match (call.name.as_str(), &receiver, args.as_slice()) {
        // `data.len()`: the length of the array this evaluation built.
        ("len", ConstData::Agg(members), []) => return Ok(ConstData::Int(members.len() as i128, IntTy::Usize)),
        ("len", ConstData::Repeat(_, len), []) => return Ok(ConstData::Int(*len as i128, IntTy::Usize)),
        ("len", ConstData::Bytes(bytes), []) => return Ok(ConstData::Int(bytes.len() as i128, IntTy::Usize)),
        ("is_empty", ConstData::Agg(members), []) => return Ok(ConstData::Bool(members.is_empty())),
        ("is_empty", ConstData::Repeat(_, len), []) => return Ok(ConstData::Bool(*len == 0)),
        // `x.wrapping_add(y)` and its siblings: the operation at the receiver's own
        // width, wrapped, which is the value rustc folds.
        ("wrapping_add" | "wrapping_sub" | "wrapping_mul" | "wrapping_div" | "wrapping_rem", ConstData::Int(value, ty), [ConstData::Int(other, _)]) => {
            let (a, b) = (*value, *other);
            let answer = match call.name.as_str() {
                "wrapping_add" => a.wrapping_add(b),
                "wrapping_sub" => a.wrapping_sub(b),
                "wrapping_mul" => a.wrapping_mul(b),
                "wrapping_div" => match a.wrapping_div(b) {
                    _ if b == 0 => return Err(LenMiss::Refused("a division by zero".to_owned())),
                    value => value,
                },
                _ => match a.checked_rem(b) {
                    Some(value) => value,
                    None => return Err(LenMiss::Refused("a remainder by zero".to_owned())),
                },
            };
            return Ok(ConstData::Int(wrap_int(answer, *ty), *ty));
        }
        // `x.unsigned_abs()`: the magnitude as the unsigned width of the same bits.
        ("unsigned_abs", ConstData::Int(value, ty), []) => {
            let unsigned = IntTy::from_name(match ty.bits() {
                8 => "u8",
                16 => "u16",
                32 => "u32",
                64 => "u64",
                _ => "u128",
            })
            .unwrap_or(IntTy::U128);
            return Ok(ConstData::Int(wrap_int(value.unsigned_abs() as i128, unsigned), unsigned));
        }
        _ => {}
    }
    Err(LenMiss::Refused(format!(
        "the method `{}`, which this evaluation does not fold over that receiver",
        call.name
    )))
}

/// An integer's value at its own width: the low `bits` of it, sign-extended when
/// the type is signed. `250u8.wrapping_add(10)` is 4, and `-1i8` is not `255`.
fn wrap_int(value: i128, ty: IntTy) -> i128 {
    let bits = ty.bits();
    if bits >= 128 {
        return value;
    }
    let mask = (1i128 << bits) - 1;
    let low = value & mask;
    if ty.signed() && (low >> (bits - 1)) & 1 == 1 {
        low - (1i128 << bits)
    } else {
        low
    }
}

/// An associated constant of a primitive type, by `Type::NAME`: `u64::MAX` is a
/// `ConstDef` whose self type is `u64`.
fn primitive_ty(name: &str) -> Ty {
    busty_store::IntTy::from_name(name).map(Ty::Int).unwrap_or(Ty::Unit)
}

fn primitive_const(res: &Resolution, segments: &[String]) -> Option<(crate::ConstInit, ModuleId)> {
    let ty = busty_store::IntTy::from_name(&segments[0])
        .map(busty_store::Ty::Int)
        .or_else(|| busty_store::FloatTy::from_name(&segments[0]).map(busty_store::Ty::Float))?;
    let found = res.consts.iter().find(|row| row.self_ty == ty && row.name == segments[1])?;
    Some((found.init.clone(), found.module))
}

/// Whether an operand's own type says the operation over it is unsigned — from a
/// primitive's bound (`u128::MAX`), a cast (`x as u64`) or a named constant.
/// Whether `ty` is an unsigned integer — the widths whose `>>`, `/`, `%` and
/// ordering are the unsigned operation.
fn cast_int(ty: &busty_syntax::TySrc) -> Option<IntTy> {
    match ty {
        busty_syntax::TySrc::Int(int) => Some(*int),
        busty_syntax::TySrc::Named(name) => IntTy::from_name(name),
        _ => None,
    }
}

fn int_of(ty: Ty) -> IntTy {
    match ty {
        Ty::Int(int) => int,
        _ => IntTy::I32,
    }
}

/// Whether either operand is an unsigned integer: rustc never applies an operator
/// to two integers of different signedness, so the answer is the wider one and the
/// operation is unsigned exactly when an operand is.
fn unsigned_operands(left: &ConstData, right: &ConstData) -> bool {
    matches!(left, ConstData::Int(_, int) if !int.signed()) || matches!(right, ConstData::Int(_, int) if !int.signed())
}

/// One operator over two folded operands, in the carrier's own signedness. The
/// bit-preserving operators (add, sub, mul, and, or, xor, shl) are the same either
/// way; the four that are not are `>>`, `/`, `%` and the ordering comparisons.
fn binary(ctx: Ctx, op: busty_syntax::BinOp, left: &ConstData, right: &ConstData) -> Result<ConstData, LenMiss> {
    use busty_syntax::BinOp;
    let (Some(a), Some(b)) = (len_of(left), len_of(right)) else {
        return Err(LenMiss::Refused("an operand that is not a number".to_owned()));
    };
    let unsigned = unsigned_operands(left, right);
    // The operands' types are unified as rustc unifies them: the wider wins, and at
    // equal width the signed one does — which is what an unsuffixed literal keeps
    // when it meets a typed operand (`x / 5` with `x: i64` is an `i64` division,
    // not a `u32` one borrowed from the function's return type).
    let ty = match (left, right) {
        (ConstData::Int(_, l), ConstData::Int(_, r)) => match l.bits().cmp(&r.bits()) {
            std::cmp::Ordering::Less => *r,
            std::cmp::Ordering::Greater => *l,
            std::cmp::Ordering::Equal => if !l.signed() && r.signed() { *r } else { *l },
        },
        (ConstData::Int(_, l), _) => *l,
        (_, ConstData::Int(_, r)) => *r,
        _ => ctx.hint,
    };
    // The **unified** type decides the operation: `i64 / u32` is an `i64` division
    // (the literal's own type is the hint, not the other operand's), so asking
    // whether *either* operand is unsigned would divide `-8 / 5` unsigned.
    if ty.signed() {
        return crate::len_binary(op, a, b).and_then(|value| typed(value, ty));
    }
    let (LenVal::Int(a), LenVal::Int(b)) = (a, b) else {
        return crate::len_binary(op, a, b).and_then(|value| typed(value, ty));
    };
    let (ua, ub) = (a as u128, b as u128);
    let answer = match op {
        // The bit-preserving operators at the unsigned width: `u128 * u128` is
        // `2**64 * 2**64` for a 128-bit multiply, which overflows the signed
        // carrier and is exactly what `umul128` asks for.
        BinOp::Add => ua.wrapping_add(ub) as i128,
        BinOp::Sub => ua.wrapping_sub(ub) as i128,
        BinOp::Mul => ua.wrapping_mul(ub) as i128,
        BinOp::Div => ua.checked_div(ub).map(|v| v as i128).ok_or_else(|| LenMiss::Refused("a division by zero".to_owned()))?,
        BinOp::Rem => ua.checked_rem(ub).map(|v| v as i128).ok_or_else(|| LenMiss::Refused("a remainder by zero".to_owned()))?,
        BinOp::Shr => match u32::try_from(ub) {
            Ok(shift) if shift < 128 => (ua >> shift) as i128,
            _ => return Err(LenMiss::Refused(format!("a shift by `{ub}` bits"))),
        },
        BinOp::Lt => return Ok(ConstData::Bool(ua < ub)),
        BinOp::Le => return Ok(ConstData::Bool(ua <= ub)),
        BinOp::Gt => return Ok(ConstData::Bool(ua > ub)),
        BinOp::Ge => return Ok(ConstData::Bool(ua >= ub)),
        other => return crate::len_binary(other, LenVal::Int(a), LenVal::Int(b)).and_then(|value| typed(value, ty)),
    };
    Ok(ConstData::Int(answer, ty))
}

/// One folded value as the arithmetic folder's own scalar, when it is one.
fn len_of(value: &ConstData) -> Option<crate::LenVal> {
    match value {
        ConstData::Int(v, _) => Some(LenVal::Int(*v)),
        ConstData::Bool(v) => Some(LenVal::Bool(*v)),
        ConstData::Unit => Some(LenVal::Unit),
        _ => None,
    }
}

/// One scalar from the arithmetic folder, given the type it lands in.
fn typed(value: crate::LenVal, ty: IntTy) -> Result<ConstData, LenMiss> {
    Ok(match value {
        LenVal::Int(v) => ConstData::Int(v, ty),
        LenVal::Bool(v) => ConstData::Bool(v),
        LenVal::Unit => ConstData::Unit,
    })
}

/// A scalar expression through the folder lengths already use: a `static`'s
/// arithmetic is the same arithmetic an array length is.
fn scalar(store: &mut Store, res: &mut Resolution, ctx: Ctx, e: &ExprTree) -> Result<ConstData, LenMiss> {
    match crate::const_scalar_value(store, res, ctx.module, e) {
        crate::ScalarFold::Int(value) => Ok(ConstData::Int(value, ctx.hint)),
        crate::ScalarFold::Bool(value) => Ok(ConstData::Bool(value)),
        crate::ScalarFold::Unit => Ok(ConstData::Unit),
        crate::ScalarFold::Waiting => Err(LenMiss::Waiting),
        crate::ScalarFold::Refused(reason) => Err(LenMiss::Refused(reason)),
    }
}

/// A builtin type's own constructor, folded without a def.
///
/// `String` and the containers are types of the language here rather than declared
/// structs, so `associated_fn` has no def to find for `String::new` and the type
/// checker reads it at the call instead. An empty `String` is the three words an
/// allocation would own with nothing in them — the value the runtime constructor
/// makes — and the folder carries it as no bytes, which is how the emitter spells
/// an owned string that holds none. Every other constructor of a builtin allocates
/// or has a shape this folder does not build, so it stays a refusal by its name.
fn builtin_ctor(callee: &[String], args: &[ConstData]) -> Option<ConstData> {
    match (callee, args) {
        ([ty, name], []) if ty == "String" && name == "new" => Some(ConstData::Bytes(Vec::new())),
        _ => None,
    }
}

/// `name(..)` in a `static`'s initialiser: an enum variant's constructor, or a
/// `const fn` of this crate evaluated with its arguments.
#[allow(clippy::too_many_arguments)]
fn call_value(
    store: &mut Store,
    res: &mut Resolution,
    ctx: Ctx,
    call: &busty_syntax::CallExpr,
    env: &mut Env,
    seen: &mut Vec<busty_store::DefId>,
    depth: usize,
) -> Result<ConstData, LenMiss> {
    let mut args = Vec::with_capacity(call.args.len());
    for arg in &call.args {
        args.push(expr(store, res, ctx, arg, env, seen, depth)?);
    }
    // `Some(x)` with no enum declaring it is the builtin `Option`.
    if call.callee.len() == 1
        && call.callee[0] == "Some"
        && res.variant_binding(ctx.module, "Some").is_none()
        && args.len() == 1
    {
        return Ok(ConstData::Option(Some(Box::new(args.pop().expect("one argument")))));
    }
    if let Some(value) = builtin_ctor(&call.callee, &args) {
        return Ok(value);
    }
    // A constructor: `Some(x)`, `Ok(x)`, a user enum's tuple variant brought into
    // scope, or a tuple struct's.
    if let Some((def, variant)) = variant_of_call(store, res, ctx, &call.callee, call.callee_span) {
        // A tuple struct's constructor builds a struct, which is one variant with
        // no tag; an enum's constructor builds a variant.
        let kind = res.adt(def).map(|adt| adt.kind);
        let expects = res.adt(def).and_then(|adt| adt.variants.get(variant as usize)).map(|row| row.fields.len());
        return match (kind, expects) {
            (Some(AdtKind::Struct), Some(fields)) if args.len() == fields => Ok(ConstData::Agg(args)),
            (Some(AdtKind::Enum), Some(fields)) if args.len() == fields => Ok(ConstData::Variant(variant, args)),
            (Some(AdtKind::Union), _) => Err(LenMiss::Refused(format!(
                "the union constructor `{}`",
                call.callee.join("::")
            ))),
            _ => Err(LenMiss::Refused(format!(
                "the constructor `{}` with {} argument(s)",
                call.callee.join("::"),
                args.len()
            ))),
        };
    }
    // The callee is a function item, or an associated function named through its
    // type (`AtomicUsize::new`, `Path::new`): the value namespace holds the first
    // and the type's own method table holds the second.
    let def = match name_in(store, res, ctx, &call.callee, Namespace::Value, call.callee_span) {
        Some(def) => def,
        None => match associated_fn(store, res, ctx, &call.callee, call.callee_span) {
            Some(def) => def,
            None => {
                return Err(LenMiss::Refused(format!(
                    "the call `{}`, which this evaluation cannot resolve",
                    call.callee.join("::")
                )))
            }
        },
    };
    let Some(function) = res.const_fn_bodies.get(&def).cloned() else {
        // "a call" is rustc's own phrasing for E0015, and the callee is what tells
        // a reader which one; the reason follows it.
        return Err(LenMiss::Refused(format!(
            "a call: `{}` is not a `const fn` this build evaluates",
            call.callee.join("::")
        )));
    };
    if function.params.len() != args.len() {
        return Err(LenMiss::Refused(format!(
            "the call `{}` with {} argument(s), where the function takes {}",
            call.callee.join("::"),
            args.len(),
            function.params.len()
        )));
    }
    if depth >= MAX_DEPTH {
        return Err(LenMiss::Refused(format!(
            "a `const fn` that calls itself more than {MAX_DEPTH} levels deep"
        )));
    }
    if seen.contains(&def) {
        return Err(LenMiss::Refused(format!(
            "the call `{}`, which depends on itself",
            call.callee.join("::")
        )));
    }
    seen.push(def);
    // A parameter takes its argument at the parameter's own type, as rustc coerces
    // it: `x: i64` bound to `-8` is signed even in a `u32` static.
    let param_tys: Vec<Ty> = res.sig(def).map(|sig| sig.params.clone()).unwrap_or_default();
    let args: Vec<ConstData> = args
        .into_iter()
        .enumerate()
        .map(|(index, value)| match (param_tys.get(index), value) {
            (Some(Ty::Int(int)), ConstData::Int(bits, _)) => ConstData::Int(bits, *int),
            (_, value) => value,
        })
        .collect();
    let mut inner: Env = function
        .params
        .iter()
        .cloned()
        .zip(args)
        .map(|(name, value)| (name, Binding { value, fields: None }))
        .collect();
    // Inside the callee `Self` names its own impl's type; a free function has none.
    // The callee's own signature decides its arithmetic: a `u32` static holding
    // `clamp(-8) as u32` must fold `x < 0` and `x / 2` at the `i64` the function
    // declares, not at the type of the item it is being folded into.
    let inner_ctx = Ctx {
        module: module_of(res, def),
        self_def: self_def_of(res, def),
        hint: res.sig(def).map(|sig| int_of(sig.ret)).unwrap_or(ctx.hint),
        // A callee's body is its own scope: the caller's block declares nothing for
        // the names written inside another item.
        owner: None,
        block: None,
    };
    let folded = body(store, res, inner_ctx, &function.body, &mut inner, seen, depth + 1);
    seen.pop();
    folded
}

/// The def of an associated function named through its type: `AtomicUsize::new`
/// is a method row of `AtomicUsize` with no receiver.
fn associated_fn(
    store: &mut Store,
    res: &mut Resolution,
    ctx: Ctx,
    callee: &[String],
    span: busty_span::Span,
) -> Option<DefId> {
    let (name, qualifier) = callee.split_last()?;
    if qualifier.is_empty() {
        return None;
    }
    // `Self::splat64(..)` inside an `impl`'s `const fn` is that type's function:
    // the context carries the self type, because `Self` has no module path.
    if qualifier == ["Self"] {
        if let Some(self_def) = ctx.self_def {
            return res.method(self_def, name).map(|method| method.def);
        }
        return None;
    }
    // The type a name is qualified by is looked up exactly as a bare name is: the
    // block's own declarations and imports first. `memchr` writes
    // `AtomicPtr::new(detect as Fn)` where `AtomicPtr` is the arm's import.
    let ty_def = name_in(store, res, ctx, qualifier, Namespace::Type, span)?;
    let method = res.method(ty_def, name)?;
    if method.receiver.is_some() {
        return None;
    }
    Some(method.def)
}

/// The enum a constructor call names and the variant's index.
fn variant_of_call(
    store: &mut Store,
    res: &mut Resolution,
    ctx: Ctx,
    callee: &[String],
    span: busty_span::Span,
) -> Option<(busty_store::DefId, u32)> {
    if let [name] = callee {
        // The prelude's own enums are the two the compiler builds, and their
        // variant names are the ones typeck reads by name too. A `static` is
        // folded while registration still runs, and the prelude is classified
        // *after* that — so the four names are also answered by the type path,
        // which is the same enum reached the way a crate reaches it.
        if let Some(prelude) = store.prelude.clone() {
            let known = match name.as_str() {
                "Some" | "None" => Some(prelude.option),
                "Ok" | "Err" => Some(prelude.result),
                _ => None,
            };
            if let Some(def) = known {
                if let Some(tag) = variant_index(res, def, name) {
                    return Some((def, tag));
                }
            }
        }
        if let Some((def, tag)) = res.variant_binding(ctx.module, name) {
            return Some((def, tag));
        }
        let by_path = match name.as_str() {
            "Some" | "None" => Some("Option"),
            "Ok" | "Err" => Some("Result"),
            _ => None,
        };
        if let Some(enum_name) = by_path {
            if let Ok(def) = res.item_path(store, ctx.module, &[enum_name.to_owned()], false, Namespace::Type, span) {
                if let Some(tag) = variant_index(res, def, name) {
                    return Some((def, tag));
                }
            }
        }
    }
    if let Some((adt, variant)) = adt_of_path(store, res, ctx, callee, span) {
        return Some((adt, variant));
    }
    None
}

fn variant_index(res: &Resolution, def: busty_store::DefId, name: &str) -> Option<u32> {
    let adt = res.adt(def)?;
    adt.variants.iter().position(|variant| variant.name == name).map(|index| index as u32)
}

/// The ADT a struct-literal or constructor path names, and the variant.
fn adt_of_path(
    store: &mut Store,
    res: &mut Resolution,
    ctx: Ctx,
    segments: &[String],
    span: busty_span::Span,
) -> Option<(busty_store::DefId, u32)> {
    // `Self(..)` and `Self { .. }` inside an `impl`: the type the body is written
    // in, which no module holds. The context carries that type the way it carries
    // it for `Self::splat64(..)`, and a free function has none.
    if segments.len() == 1 && segments[0] == "Self" {
        let def = ctx.self_def?;
        return res.adt(def).map(|_| (def, 0));
    }
    // A type declared inside a body — syn's `Cursor::empty` writes its
    // `struct UnsafeSyncEntry(Entry);` beside the `static` that names it — is
    // no module's item, and the block-scoped table is where it is filed.
    if let ([only], Some(owner)) = (segments, ctx.owner) {
        let blocks: Vec<(busty_span::FileId, u32)> = ctx.block.into_iter().collect();
        if let Some(def) = res.nested_name(store, ctx.module, only, Namespace::Type, owner, &blocks) {
            if res.adt(def).is_some() {
                return Some((def, 0));
            }
        }
    }
    if let Ok(def) = res.item_path(store, ctx.module, segments, false, Namespace::Type, span) {
        if res.adt(def).is_some() {
            return Some((def, 0));
        }
    }
    let (name, qualifier) = segments.split_last()?;
    let def = res.item_path(store, ctx.module, qualifier, false, Namespace::Type, span).ok()?;
    let adt = res.adt(def)?;
    if adt.kind != AdtKind::Enum {
        return None;
    }
    variant_index(res, def, name).map(|tag| (def, tag))
}

/// A path that is a value: a module-level constant this build folded, or a unit
/// variant such as `Option::None`.
fn path_value(
    store: &mut Store,
    res: &mut Resolution,
    ctx: Ctx,
    segments: &[String],
    seen: &mut Vec<busty_store::DefId>,
    depth: usize,
) -> Result<ConstData, LenMiss> {
    let span = busty_span::Span::DUMMY;
    // `Self::NAME` and `Type::NAME` inside an impl's body: an associated constant
    // of the type the body is written in, which no module holds. The type the Ctx
    // carries answers it, and an initialiser kept as an expression is folded with
    // `Self` bound to that same type — the reading the length folder gives a
    // `Self::N` in an array length. `zmij` states its table sizes and its shifts
    // this way (`Self::EXTRA_SHIFT`, `Self::MIN_DEC_EXP`).
    if segments.len() == 2 {
        if let Some(owner) = assoc_const_owner(res, store, ctx, &segments[0]) {
            if let Some(constant) = res.const_by_name(owner, &segments[1]).cloned() {
                return associated_const(store, res, ctx, constant, seen, depth);
            }
        }
    }
    // `None` with no enum declaring it is the builtin `Option`, which this build
    // carries as a type of its own rather than as a declared ADT.
    if segments.len() == 1 && segments[0] == "None" && res.variant_binding(ctx.module, "None").is_none() {
        return Ok(ConstData::Option(None));
    }
    if let Some((def, tag)) = variant_of_call(store, res, ctx, segments, span) {
        // A unit struct read as a value is a struct, not a tagged variant.
        return Ok(match res.adt(def).map(|adt| adt.kind) {
            Some(AdtKind::Struct) => ConstData::Agg(Vec::new()),
            Some(AdtKind::Union) => return Err(LenMiss::Refused(format!("the union `{}`", segments.join("::")))),
            _ => ConstData::Variant(tag, Vec::new()),
        });
    }
    // `u64::MAX`, `i32::MIN`, `usize::BITS`: a primitive's own bound has no
    // declaration to fold — the type answers it, exactly as the length folder
    // reads one.
    if segments.len() == 2 {
        if let Some(int) = busty_store::IntTy::from_name(&segments[0]) {
            let bits = i128::from(int.bits());
            let bound = match segments[1].as_str() {
                "MAX" => Some(int.max()),
                "MIN" => Some(int.min()),
                "BITS" => Some(bits),
                _ => None,
            };
            if let Some(value) = bound {
                return Ok(ConstData::Int(value, int));
            }
        }
    }
    if segments.len() == 2 {
        if let Some((init, module)) = primitive_const(res, segments) {
            return match init {
                crate::ConstInit::Scalar(crate::ConstVal::Int(value)) => Ok(ConstData::Int(value, int_of(primitive_ty(&segments[0])))),
                crate::ConstInit::Scalar(crate::ConstVal::Bool(value)) => Ok(ConstData::Bool(value)),
                crate::ConstInit::Scalar(crate::ConstVal::Float(_)) => {
                    Err(LenMiss::Refused(format!("the float constant `{}`", segments.join("::"))))
                }
                crate::ConstInit::Inlined(expr) => fold(store, res, module, primitive_ty(&segments[0]), &expr, seen, ctx.owner, ctx.block)
                    .map_err(|miss| match miss {
                        LenMiss::Waiting => LenMiss::Waiting,
                        LenMiss::Refused(reason) => LenMiss::Refused(format!("`{}` is initialised with {reason}", segments.join("::"))),
                    }),
            };
        }
    }
    let Some(def) = name_in(store, res, ctx, segments, Namespace::Value, span) else {
        return Err(LenMiss::Refused(format!(
            "the name `{}`, which this evaluation cannot resolve",
            segments.join("::")
        )));
    };
    let Some(item) = res.value_item(def).cloned() else {
        // A function's address is a value: `static S: fn() -> u8 = f;` places the
        // address the linker resolves, so the fold answers the symbol rather than
        // a number. A generic function has no one address until an instantiation
        // names it, which is a refusal by name rather than a symbol that would
        // resolve to nothing.
        return match res.sig(def) {
            Some(_) if store.defs.get(def as usize).is_some_and(|row| row.sig & busty_store::def_sig::GENERICS != 0) => {
                Err(LenMiss::Refused(format!(
                    "the generic function `{}`, whose address no instantiation names",
                    segments.join("::")
                )))
            }
            Some(_) => Ok(ConstData::FnAddr(def)),
            None => Err(LenMiss::Refused(format!("`{}` is not a constant", segments.join("::")))),
        };
    };
    if item.is_static {
        return Err(LenMiss::Refused(format!(
            "`{}` is a `static`, and a `static` is a place rather than a constant",
            segments.join("::")
        )));
    }
    if seen.contains(&def) {
        return Err(LenMiss::Refused(format!("`{}` depends on itself", segments.join("::"))));
    }
    seen.push(def);
    let folded = fold(store, res, item.module, item.ty, &item.value, seen, ctx.owner, ctx.block);
    seen.pop();
    folded.map_err(|miss| match miss {
        LenMiss::Waiting => LenMiss::Waiting,
        LenMiss::Refused(reason) => LenMiss::Refused(format!("`{}` is initialised with {reason}", segments.join("::"))),
    })
}

/// The type an associated constant is read from: `Self` is the body's own type, a
/// name is the type it denotes in this module.
fn assoc_const_owner(res: &Resolution, store: &Store, ctx: Ctx, head: &str) -> Option<Ty> {
    if head == "Self" {
        return ctx.self_def.map(Ty::Adt);
    }
    res.lookup_type(store, ctx.module, head).map(Ty::Adt)
}

/// One associated constant as a value. A scalar is its value; an initialiser kept
/// as an expression (`const MIN_DEC_EXP: i32 = f64::MIN_10_EXP - 1;`) is folded in
/// the module it was written in, with `Self` bound to the type that owns it.
fn associated_const(
    store: &mut Store,
    res: &mut Resolution,
    ctx: Ctx,
    constant: crate::ConstDef,
    seen: &mut Vec<busty_store::DefId>,
    depth: usize,
) -> Result<ConstData, LenMiss> {
    match constant.init {
        crate::ConstInit::Scalar(crate::ConstVal::Int(value)) => Ok(ConstData::Int(value, int_of(constant.ty))),
        crate::ConstInit::Scalar(crate::ConstVal::Bool(value)) => Ok(ConstData::Bool(value)),
        crate::ConstInit::Scalar(crate::ConstVal::Float(_)) => Err(LenMiss::Refused(format!(
            "the float constant `{}`",
            constant.name
        ))),
        crate::ConstInit::Inlined(init) => {
            let inner = Ctx {
                module: constant.module,
                self_def: match constant.self_ty {
                    Ty::Adt(def) => Some(def),
                    _ => ctx.self_def,
                },
                hint: int_of(constant.ty),
                ..ctx
            };
            let mut env: Env = Vec::new();
            expr(store, res, inner, &init, &mut env, seen, depth + 1).map_err(|miss| match miss {
                LenMiss::Waiting => LenMiss::Waiting,
                LenMiss::Refused(reason) => LenMiss::Refused(format!("`{}` is initialised with {reason}", constant.name)),
            })
        }
    }
}

fn module_of(res: &Resolution, def: DefId) -> ModuleId {
    res.module_of(def)
}

/// The type `Self` names inside `def`'s body: its impl's self type when the
/// function is a method or an associated function of one.
fn self_def_of(res: &Resolution, def: DefId) -> Option<DefId> {
    match res.self_ty_of_method(def)? {
        busty_store::Ty::Adt(head) => Some(head),
        _ => None,
    }
}

/// A folded aggregate's `u8` tables, kept as their bytes.
///
/// The folder builds an array from its members and does not know the declared
/// type, so the bytes are taken here, where the type says which arrays are tables
/// of `u8`. A generated table is the case this exists for: ten thousand `u8`s are
/// ten thousand bytes of data, not ten thousand value nodes.
pub(crate) fn tables_as_bytes(store: &Store, res: &Resolution, ty: Ty, data: ConstData) -> ConstData {
    match (ty, data) {
        (Ty::Array { elem, len }, ConstData::Agg(members)) if members.len() as u64 == len => {
            let elem_ty = elem.ty(store);
            if matches!(elem_ty, Ty::Int(IntTy::U8)) {
                let bytes: Option<Vec<u8>> = members
                    .iter()
                    .map(|member| match member {
                        ConstData::Int(value, _) => u8::try_from(*value).ok(),
                        _ => None,
                    })
                    .collect();
                return match bytes {
                    Some(bytes) => ConstData::Bytes(bytes),
                    None => ConstData::Agg(members),
                };
            }
            ConstData::Agg(members.into_iter().map(|member| tables_as_bytes(store, res, elem_ty, member)).collect())
        }
        (Ty::Adt(def), data) => {
            let Some(adt) = res.adt(def) else { return data };
            let is_enum = adt.kind == AdtKind::Enum;
            let (variant, members) = match data {
                ConstData::Variant(tag, members) => (tag as usize, members),
                ConstData::Agg(members) => (0, members),
                other => return other,
            };
            let Some(row) = adt.variants.get(variant) else { return ConstData::Agg(members) };
            let converted: Vec<ConstData> = members
                .into_iter()
                .enumerate()
                .map(|(index, member)| match row.fields.get(index) {
                    Some(field) => tables_as_bytes(store, res, field.ty, member),
                    None => member,
                })
                .collect();
            match is_enum {
                true => ConstData::Variant(variant as u32, converted),
                false => ConstData::Agg(converted),
            }
        }
        (_, data) => data,
    }
}
