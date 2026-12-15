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

use busty_store::{AdtKind, ConstData, DefId, FieldName, IntTy, Store, Ty};
use busty_syntax::{BodyTree, ExprKind, ExprTree, StmtForm, UnOp};

use crate::{LenMiss, LenVal, ModuleId, Namespace, Resolution};

/// How deep one `const fn` body may call another while folding a `static`.
const MAX_DEPTH: usize = 64;

/// The parameters and bindings one evaluation has values for, innermost last.
type Env = Vec<(String, ConstData)>;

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
}

/// Fold a `static`'s initialiser, declared in `module`.
pub(crate) fn fold(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    ty: Ty,
    value: &ExprTree,
    seen: &mut Vec<busty_store::DefId>,
) -> Result<ConstData, LenMiss> {
    let mut env: Env = Vec::new();
    let ctx = Ctx { module, self_def: None, hint: int_of(ty) };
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
    for stmt in &body.stmts {
        match &stmt.form {
            StmtForm::Let(payload) => {
                let Some(init) = &payload.init else {
                    env.truncate(base);
                    return Err(LenMiss::Refused("a `let` with no initializer in a `const fn`".to_owned()));
                };
                let value = expr(store, res, ctx, init, env, seen, depth)?;
                env.push((payload.name.clone(), value));
            }
            StmtForm::Expr(e) => {
                expr(store, res, ctx, e, env, seen, depth)?;
            }
            other => {
                env.truncate(base);
                return Err(LenMiss::Refused(format!(
                    "a `const fn` body holding {other:?}, which this build does not evaluate"
                )));
            }
        }
    }
    let value = match &body.tail {
        Some(tail) => expr(store, res, ctx, tail, env, seen, depth),
        None => Err(LenMiss::Refused("a `const fn` that returns no value, which a `static` cannot hold".to_owned())),
    };
    env.truncate(base);
    value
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
        ExprKind::Bool(value) => Ok(ConstData::Bool(*value)),
        ExprKind::Char(value) => Ok(ConstData::Char(*value)),
        ExprKind::Unit => Ok(ConstData::Unit),
        // A literal's bytes are a value; where they land in the object is the
        // type's answer, so the fold carries them and the emitter places them.
        ExprKind::Str(text) => Ok(ConstData::Bytes(text.as_bytes().to_vec())),
        ExprKind::ByteStr(bytes) => Ok(ConstData::Bytes(bytes.clone())),
        // `*b"…"`: the array itself, byte by byte.
        ExprKind::Unary(UnOp::Deref, inner) => match expr(store, res, ctx, inner, env, seen, depth)? {
            ConstData::Bytes(bytes) => Ok(ConstData::Agg(bytes.into_iter().map(|byte| ConstData::Int(i128::from(byte), IntTy::U8)).collect())),
            _ => Err(LenMiss::Refused("a dereference of a value that is not a literal's bytes".to_owned())),
        },
        // A reference to anything but a literal's bytes has nowhere to point: this
        // build places byte literals in read-only data and nothing else. A
        // reference to a named constant or static is rustc's own E0013 and says so.
        ExprKind::Ref { inner, .. } => {
            let names_a_place = match &inner.kind {
                ExprKind::Path(payload) => payload
                    .segments
                    .last()
                    .and_then(|name| res.lookup_value(store, ctx.module, name))
                    .and_then(|def| res.value_item(def))
                    .is_some(),
                _ => false,
            };
            Err(LenMiss::Refused(match names_a_place {
                true => "a reference to a constant or static this build cannot place in read-only data".to_owned(),
                false => "a reference to a temporary (only a byte literal's bytes can be placed in read-only data)".to_owned(),
            }))
        }
        // A parameter or a `let` binding of this evaluation, and — when the name
        // is not one — a module-level constant or a unit variant such as `None`.
        ExprKind::Path(payload) if payload.segments.len() == 1 => {
            match env.iter().rev().find(|(name, _)| name == &payload.segments[0]) {
                Some((_, value)) => Ok(value.clone()),
                None => path_value(store, res, ctx, &payload.segments, seen),
            }
        }
        ExprKind::Path(payload) => path_value(store, res, ctx, &payload.segments, seen),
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
            folded.or_else(|_| scalar(store, res, ctx, e))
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
            folded.or_else(|_| scalar(store, res, ctx, e))
        }
        ExprKind::Cast(cast) => {
            let folded = (|| {
                let value = expr(store, res, ctx, &cast.value, env, seen, depth)?;
                let value = len_of(&value).ok_or_else(|| LenMiss::Refused("an operand that is not a number".to_owned()))?;
                let target = cast_int(&cast.ty).unwrap_or(ctx.hint);
                crate::len_cast(value, &cast.ty).and_then(|value| typed(value, target))
            })();
            folded.or_else(|_| scalar(store, res, ctx, e))
        }
        ExprKind::If(payload) => match expr(store, res, ctx, &payload.cond, env, seen, depth)? {
            ConstData::Bool(true) => body(store, res, ctx, &payload.then, env, seen, depth),
            ConstData::Bool(false) => match &payload.otherwise {
                Some(other) => expr(store, res, ctx, other, env, seen, depth),
                None => Err(LenMiss::Refused("an `if` with no `else` in a `static`".to_owned())),
            },
            _ => Err(LenMiss::Refused("an `if` whose condition is not a `bool`".to_owned())),
        },
        ExprKind::Block(block) => body(store, res, ctx, block, env, seen, depth),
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
        ExprKind::Call(call) => call_value(store, res, ctx, call, env, seen, depth),
        other => Err(LenMiss::Refused(format!(
            "`{other:?}` in a `static` this build evaluates"
        ))),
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
    let def = match res.item_path(store, ctx.module, &call.callee, false, Namespace::Value, call.callee_span) {
        Ok(def) => def,
        Err(_) => match associated_fn(store, res, ctx, &call.callee, call.callee_span) {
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
    let mut inner: Env = function.params.iter().cloned().zip(args).collect();
    // Inside the callee `Self` names its own impl's type; a free function has none.
    // The callee's own signature decides its arithmetic: a `u32` static holding
    // `clamp(-8) as u32` must fold `x < 0` and `x / 2` at the `i64` the function
    // declares, not at the type of the item it is being folded into.
    let inner_ctx = Ctx {
        module: module_of(res, def),
        self_def: self_def_of(res, def),
        hint: res.sig(def).map(|sig| int_of(sig.ret)).unwrap_or(ctx.hint),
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
    let ty_def = res.item_path(store, ctx.module, qualifier, false, Namespace::Type, span).ok()?;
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
) -> Result<ConstData, LenMiss> {
    let span = busty_span::Span::DUMMY;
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
                crate::ConstInit::Inlined(expr) => fold(store, res, module, primitive_ty(&segments[0]), &expr, seen)
                    .map_err(|miss| match miss {
                        LenMiss::Waiting => LenMiss::Waiting,
                        LenMiss::Refused(reason) => LenMiss::Refused(format!("`{}` is initialised with {reason}", segments.join("::"))),
                    }),
            };
        }
    }
    let Ok(def) = res.item_path(store, ctx.module, segments, false, Namespace::Value, span) else {
        return Err(LenMiss::Refused(format!(
            "the name `{}`, which this evaluation cannot resolve",
            segments.join("::")
        )));
    };
    let Some(item) = res.value_item(def).cloned() else {
        return Err(LenMiss::Refused(format!("`{}` is not a constant", segments.join("::"))));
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
    let folded = fold(store, res, item.module, item.ty, &item.value, seen);
    seen.pop();
    folded.map_err(|miss| match miss {
        LenMiss::Waiting => LenMiss::Waiting,
        LenMiss::Refused(reason) => LenMiss::Refused(format!("`{}` is initialised with {reason}", segments.join("::"))),
    })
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
