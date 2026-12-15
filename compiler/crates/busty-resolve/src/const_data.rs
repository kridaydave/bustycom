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

use busty_store::{AdtKind, ConstData, DefId, FieldName, Store};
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
}

/// Fold a `static`'s initialiser, declared in `module`.
pub(crate) fn fold(
    store: &mut Store,
    res: &mut Resolution,
    module: ModuleId,
    value: &ExprTree,
    seen: &mut Vec<busty_store::DefId>,
) -> Result<ConstData, LenMiss> {
    let mut env: Env = Vec::new();
    let ctx = Ctx { module, self_def: None };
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
        ExprKind::Int { value, .. } => Ok(ConstData::Int(value.get())),
        ExprKind::Bool(value) => Ok(ConstData::Bool(*value)),
        ExprKind::Char(value) => Ok(ConstData::Char(*value)),
        ExprKind::Unit => Ok(ConstData::Unit),
        // A literal's bytes are a value; where they land in the object is the
        // type's answer, so the fold carries them and the emitter places them.
        ExprKind::Str(text) => Ok(ConstData::Bytes(text.as_bytes().to_vec())),
        ExprKind::ByteStr(bytes) => Ok(ConstData::Bytes(bytes.clone())),
        // `*b"…"`: the array itself, byte by byte.
        ExprKind::Unary(UnOp::Deref, inner) => match expr(store, res, ctx, inner, env, seen, depth)? {
            ConstData::Bytes(bytes) => Ok(ConstData::Agg(bytes.into_iter().map(|byte| ConstData::Int(i128::from(byte))).collect())),
            _ => Err(LenMiss::Refused("a dereference of a value that is not a literal's bytes".to_owned())),
        },
        // A reference to anything but a literal's bytes has nowhere to point: this
        // build places byte literals in read-only data and nothing else.
        ExprKind::Ref { .. } => Err(LenMiss::Refused(
            "a reference to a temporary (only a byte literal's bytes can be placed in read-only data)".to_owned(),
        )),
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
                let (Some(left), Some(right)) = (len_of(&left), len_of(&right)) else {
                    return Err(LenMiss::Refused("an operand that is not a number".to_owned()));
                };
                crate::len_binary(*op, left, right).map(data_of)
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
                Ok(data_of(negated))
            })();
            folded.or_else(|_| scalar(store, res, ctx, e))
        }
        ExprKind::Cast(cast) => {
            let folded = (|| {
                let value = expr(store, res, ctx, &cast.value, env, seen, depth)?;
                let value = len_of(&value).ok_or_else(|| LenMiss::Refused("an operand that is not a number".to_owned()))?;
                crate::len_cast(value, &cast.ty).map(data_of)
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
            let len = match crate::array_len_value(store, res, ctx.module, len) {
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
                let value = expr(store, res, ctx, written, env, seen, depth)?;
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
        ExprKind::Call(call) => call_value(store, res, ctx, call, env, seen, depth),
        other => Err(LenMiss::Refused(format!(
            "`{other:?}` in a `static` this build evaluates"
        ))),
    }
}

/// An associated constant of a primitive type, by `Type::NAME`: `u64::MAX` is a
/// `ConstDef` whose self type is `u64`.
fn primitive_const(res: &Resolution, segments: &[String]) -> Option<(crate::ConstInit, ModuleId)> {
    let ty = busty_store::IntTy::from_name(&segments[0])
        .map(busty_store::Ty::Int)
        .or_else(|| busty_store::FloatTy::from_name(&segments[0]).map(busty_store::Ty::Float))?;
    let found = res.consts.iter().find(|row| row.self_ty == ty && row.name == segments[1])?;
    Some((found.init.clone(), found.module))
}

/// One folded value as the arithmetic folder's own scalar, when it is one.
fn len_of(value: &ConstData) -> Option<crate::LenVal> {
    match value {
        ConstData::Int(v) => Some(LenVal::Int(*v)),
        ConstData::Bool(v) => Some(LenVal::Bool(*v)),
        ConstData::Unit => Some(LenVal::Unit),
        _ => None,
    }
}

fn data_of(value: crate::LenVal) -> ConstData {
    match value {
        LenVal::Int(v) => ConstData::Int(v),
        LenVal::Bool(v) => ConstData::Bool(v),
        LenVal::Unit => ConstData::Unit,
    }
}

/// A scalar expression through the folder lengths already use: a `static`'s
/// arithmetic is the same arithmetic an array length is.
fn scalar(store: &mut Store, res: &mut Resolution, ctx: Ctx, e: &ExprTree) -> Result<ConstData, LenMiss> {
    match crate::const_scalar_value(store, res, ctx.module, e) {
        crate::ScalarFold::Int(value) => Ok(ConstData::Int(value)),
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
    let mut inner: Env = function.params.iter().cloned().zip(args).collect();
    // Inside the callee `Self` names its own impl's type; a free function has none.
    let inner_ctx = Ctx { module: module_of(res, def), self_def: self_def_of(res, def) };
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
    // `u64::MAX`, `i32::MIN`, `usize::BITS`: an associated constant of a primitive
    // is a value a `static` may be initialised with, and it has no module path.
    if segments.len() == 2 {
        if let Some((init, module)) = primitive_const(res, segments) {
            return match init {
                crate::ConstInit::Scalar(crate::ConstVal::Int(value)) => Ok(ConstData::Int(value)),
                crate::ConstInit::Scalar(crate::ConstVal::Bool(value)) => Ok(ConstData::Bool(value)),
                crate::ConstInit::Scalar(crate::ConstVal::Float(_)) => {
                    Err(LenMiss::Refused(format!("the float constant `{}`", segments.join("::"))))
                }
                crate::ConstInit::Inlined(expr) => fold(store, res, module, &expr, seen)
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
    let folded = fold(store, res, item.module, &item.value, seen);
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
