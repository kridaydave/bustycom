//! A generic item's body, crossing a crate boundary in the side file.
//!
//! A dependency emits no object for a generic item — a body with an unbound type
//! parameter has no layout to emit — so a dependent that instantiates one has to
//! compile the body itself, from the declaration's own statements. That is what
//! this module is for: the declaring crate encodes the part of a body this format
//! spells ([`busty_meta::CarriedBody`]), a dependent decodes it, substitutes its
//! arguments into the local types, and emits the object under its own symbol.
//!
//! Two rules hold everywhere below.
//!
//! * **Nothing is dropped silently.** A body with a statement this format cannot
//!   spell is withheld by name and by reason; a body that lost a statement would
//!   compile a shorter function than the library wrote, and a program built from it
//!   would print something rustc does not.
//! * **The dependent re-checks nothing it cannot see.** The declaring crate ran its
//!   own checker and borrow checker over the template before carrying it, so the
//!   instantiation skips both phases — there is no tree here to check, and the
//!   substitution is over a fixed set of positions.

use busty_meta::CarriedBody;
use busty_mir::{Callee, Local, Operand, Rvalue, Statement, Terminator};
use busty_syntax::BinOp;
use busty_store::{DefId, Store, Ty};



use busty_resolve::ImportedBody;

/// The most bytes one carried body may take in a side file, encoded.
///
/// A body is text, and the bound is what keeps the worst case stated rather than
/// open-ended: a dependency with a very large generic body is *withheld* above it,
/// which a dependent reads as a refusal by name and reason. 64 KiB is far above any
/// body this format can spell today (a straight-line move and a return) and far
/// below the point where reading one would matter to a peak.
pub const BODY_BYTE_CAP: usize = 64 * 1024;

/// The most bodies one crate's side file may carry. Same rule as the byte cap, one
/// level up: a crate over the bound is read to the bound and every further item is
/// withheld by name, so a dependent meets a refusal instead of a truncated file.
pub const BODY_COUNT_CAP: usize = 4096;

/// Whether one encoded body fits the per-item cap, and the sentence that says it
/// does not.
///
/// The bound is on the bytes the body takes in the file — the same number the reader
/// pays — rather than on a statement count, because a body with four thousand locals
/// is as expensive to carry as one with four thousand statements.
pub fn fits_cap(body: &CarriedBody) -> Result<usize, String> {
    let encoded = busty_meta::write_bodies(&busty_meta::BodyFile { bodies: vec![body.clone()], withheld: Vec::new() }).len();
    match encoded <= BODY_BYTE_CAP {
        true => Ok(encoded),
        false => Err(format!("its encoded body is {encoded} bytes, above this build's {BODY_BYTE_CAP} byte cap for one item")),
    }
}

/// One local's index in the carried body's own numbering.
fn local_at(body: &CarriedBody, at: u32) -> Option<u32> {
    (at < body.locals.len() as u32).then_some(at)
}

/// The type as the image spells it, from the store's own type table.
fn spell(ty: Ty, name: &impl Fn(DefId) -> Option<String>, store: &Store) -> Option<busty_meta::MetaTy> {
    crate::pipeline::ty_to_meta_public(ty, name, store)
}

/// The same, for a local whose pointee the image cannot name: a reference to a
/// private type is a **pointer**, and a pointer's representation is its own, so the
/// body can carry it by the layout of what it points at.
///
/// `TokenStream::extend` is the shape: its second local is `&mut <private struct>`
/// inside `fallback`, and `ty_to_meta` answers `None` for a private ADT, so the whole
/// body was withheld before a single op was encoded. Spelling it as `*mut
/// opaque:<size>/<align>` keeps the rule that nothing unnameable reaches a
/// dependent — it never learns the type, only that eight bytes point at a value of
/// that layout — and it is *not* a whole local of opaque type, so the frame does not
/// own the pointee and `may_own` is untouched.
fn spell_reference(ty: Ty, store: &Store, res: &busty_resolve::Resolution) -> Option<busty_meta::MetaTy> {
    let (mutable, pointee) = match ty {
        Ty::Ref { def, mutable } => (mutable, Ty::Adt(def)),
        Ty::RawPtr { elem: busty_store::ElemTy::Adt(def), mutable } => (mutable, Ty::Adt(def)),
        _ => return None,
    };
    Some(busty_meta::MetaTy::Ptr {
        mutable,
        pointee: Box::new(busty_meta::MetaTy::Opaque {
            size: busty_store::size_of(pointee, &res.layouts, &store.tuples, &store.pointees),
            align: busty_store::align_of(pointee, &res.layouts, &store.tuples, &store.pointees),
        }),
    })
}

/// The context one body's statements are encoded against: the locals it keeps, the
/// borrow temporaries it folds into a bound call, and the two lookups its names need.
struct Encoding<'a, N: Fn(DefId) -> Option<String>> {
    /// A borrow temporary, and the local whose place it borrows. The image has no
    /// spelling for `&T`, and the borrow exists only to be the receiver a declared
    /// bound's method takes, so it is folded into the call that consumes it.
    folded: &'a std::collections::HashMap<u32, (u32, bool)>,
    /// Old local index to the index it keeps, `None` for one that is folded away.
    remap: &'a [Option<u32>],
    name: &'a N,
    store: &'a Store,
    res: &'a busty_resolve::Resolution,
}

impl<N: Fn(DefId) -> Option<String>> Encoding<'_, N> {
    /// The index a statement's operand names after the folded locals are removed.
    fn at(&self, local: u32) -> Result<u32, String> {
        self.remap
            .get(local as usize)
            .copied()
            .flatten()
            .ok_or_else(|| "a statement that reads a local the body does not carry".to_owned())
    }
}

/// One place as the format spells it: the local it starts at, whether it steps
/// through one dereference, and the field it ends in. A longer place — two fields,
/// two dereferences, an index — is withheld by name rather than carried short.
fn place_shape(place: &busty_mir::Place) -> Result<(u32, bool, Option<u32>), String> {
    let mut deref = false;
    let mut field = None;
    for projection in &place.projections {
        match projection {
            busty_mir::Projection::Deref if !deref && field.is_none() => deref = true,
            busty_mir::Projection::Field(index) if field.is_none() => field = Some(*index),
            busty_mir::Projection::Deref => return Err("a place with more than one dereference".to_owned()),
            busty_mir::Projection::Field(_) => return Err("a place with more than one field".to_owned()),
        }
    }
    Ok((place.local.0, deref, field))
}

/// The place a carried `borrow`/`read` names, in the shape the record spells.
fn carried_place(local: u32, deref: bool, field: Option<u32>) -> busty_mir::Place {
    let mut projections = Vec::new();
    if deref {
        projections.push(busty_mir::Projection::Deref);
    }
    if let Some(index) = field {
        projections.push(busty_mir::Projection::Field(index));
    }
    busty_mir::Place { local: Local(local), projections }
}

/// The borrow temporaries that exist only to be a bound call's receiver, by the
/// local whose place they borrow and whether the borrow is mutable.
///
/// A temporary is folded only when it is a whole-local borrow that **nothing reads
/// but that one call**: a borrow a second statement reads is a value of its own, and
/// writing the call without it would drop a statement the library wrote.
fn folded_borrows(
    mir: &busty_mir::MirBody,
    res: &busty_resolve::Resolution,
) -> Result<std::collections::HashMap<u32, (u32, bool)>, String> {
    use std::collections::HashMap;
    let mut borrowed: HashMap<u32, (u32, bool)> = HashMap::new();
    for block in &mir.blocks {
        for statement in &block.statements {
            if let Statement::Assign(to, Rvalue::Borrow(place)) = statement {
                if place.projections.is_empty() {
                    if let Some(mutable) = borrowed_mutability(mir.locals.get(to.0 as usize).copied().unwrap_or(Ty::Unit)) {
                        borrowed.insert(to.0, (place.local.0, mutable));
                    }
                }
            }
        }
    }
    if borrowed.is_empty() {
        return Ok(HashMap::new());
    }
    // How many statements and terminators read each local, so a borrow a second
    // statement reads is left alone.
    let mut reads: HashMap<u32, u32> = HashMap::new();
    let mut count = |operand: &Operand| {
        if let Operand::Copy(local) = operand {
            *reads.entry(local.0).or_insert(0) += 1;
        }
    };
    for block in &mir.blocks {
        for statement in &block.statements {
            if let Statement::Assign(_, rvalue) = statement {
                for operand in busty_mir::operands_of(rvalue) {
                    count(operand);
                }
            }
            if let Statement::Store { value, .. } = statement {
                count(value);
            }
        }
        if let Some(Terminator::Return(Some(operand)) | Terminator::Switch { cond: operand, .. }) = &block.terminator {
            count(operand);
        }
    }
    let mut folded = HashMap::new();
    for block in &mir.blocks {
        for statement in &block.statements {
            let Statement::Assign(_, Rvalue::Call { callee, args }) = statement else { continue };
            // The borrows a call consumes are the ones a bound call or a method
            // call reads as its receiver: a free function's `&T` argument is a
            // value of its own, and folding it would drop a local the body keeps.
            let consumes_receiver = match callee {
                Callee::Bound { .. } => true,
                Callee::Func(def) => res.method_by_def(res.template_of(*def)).is_some(),
                _ => false,
            };
            if !consumes_receiver {
                continue;
            }
            let Some(Operand::Copy(receiver)) = args.first() else { continue };
            let Some(&(local, mutable)) = borrowed.get(&receiver.0) else { continue };
            if reads.get(&receiver.0).copied().unwrap_or(0) != 1 {
                return Err("a bound call whose receiver borrow is read by a second statement".to_owned());
            }
            folded.insert(receiver.0, (local, mutable));
        }
    }
    Ok(folded)
}

/// One statement as the side file spells it, or `None` for one the encoder folded
/// into the statement that consumes it.
fn encode_statement<N: Fn(DefId) -> Option<String>>(
    statement: &Statement,
    ctx: &Encoding<'_, N>,
    site: Option<&busty_mir::PanicSite>,
    literals: &[busty_mir::Literal],
) -> Result<Option<busty_meta::BodyOp>, String> {
    let (to, rvalue) = match statement {
        Statement::Assign(to, rvalue) => (to, rvalue),
        other => return Err(format!("a statement of shape {} (only a whole-local assignment is carried)", statement_kind(other))),
    };
    match rvalue {
        // A call to an ordinary function — not a bound's row, and not a template:
        // a template needs an instantiation this format does not mint, and the
        // *instance* a generic call names is a symbol only the dependent's own
        // compilation could produce. Both are refused by name so the reason is the
        // callee and not the call.
        Rvalue::Call { callee: Callee::Func(def), args } => {
            // A call whose callee declares type parameters of its own is checked
            // here at an *instantiation* of the callee, and the type arguments that
            // instantiation was made at are what the file carries. They are
            // observed and not guessed: the declaring crate's checker settled them
            // before the body was carried, so an argument that settles nothing was
            // already a refusal there.
            let (template, typed) = match ctx.res.instance(*def) {
                Some(row) => (row.template, row.args.as_ref()),
                None => (*def, &[][..]),
            };
            // The callee's *kind* is what the record says, and it is the kind the
            // declaring crate's checker chose: a row of a trait's declaration (no
            // `DefId`), a method of a type, or a free function. The dependent
            // resolves the same kind and never re-runs the precedence rule that put
            // an inherent method ahead of a trait's.
            if let Some(row) = ctx.res.method_by_def(template) {
                let Some(self_ty) = spell(row.self_ty, ctx.name, ctx.store) else {
                    return Err(format!("a call to a method of `{}`, a type this image cannot spell", row.self_ty.name()));
                };
                let Some(Operand::Copy(receiver)) = args.first() else {
                    return Err("a method call whose receiver is not a value read out of a local".to_owned());
                };
                let (self_local, autoref) = match ctx.folded.get(&receiver.0) {
                    Some((local, mutable)) => (*local, Some(*mutable)),
                    None => (receiver.0, None),
                };
                let mut type_args = Vec::with_capacity(typed.len());
                for ty in typed {
                    let Some(spelled) = spell(*ty, ctx.name, ctx.store) else {
                        return Err(format!("a method's type argument `{}` that the image cannot spell", ty.name()));
                    };
                    type_args.push(spelled);
                }
                // A trait method the declaring crate reached by an ordinary path is
                // refused rather than written as a type's own: the two resolve
                // through different tables, and guessing one from the other is a
                // wrong call rather than a refusal.
                if row.trait_def.is_some() {
                    return Err(format!("a call to `{}`, which a trait provides for this type rather than the type declaring it", row.name));
                }
                let mut carried = Vec::with_capacity(args.len().saturating_sub(1));
                for arg in &args[1..] {
                    carried.push(carried_operand(arg, ctx)?);
                }
                return Ok(Some(busty_meta::BodyOp::MethodCall {
                    to: ctx.at(to.0)?,
                    self_local: ctx.at(self_local)?,
                    self_ty,
                    method: row.name.clone(),
                    type_args,
                    autoref,
                    args: carried,
                }));
            }
            // A template is carried *at* the arguments the call was checked at; one
            // reached with no instantiation row is a call this format cannot place.
            if typed.is_empty() && !ctx.res.params(template).is_empty() {
                return Err("a call to a function that declares type parameters of its own".to_owned());
            }
            let Some(path) = (ctx.name)(template) else {
                return Err(format!(
                    "a call to `{}`, whose path this image does not publish",
                    ctx.store.def_name(template).unwrap_or("?")
                ));
            };
            let mut type_args = Vec::with_capacity(typed.len());
            for ty in typed {
                let Some(spelled) = spell(*ty, ctx.name, ctx.store) else {
                    return Err(format!("a call's type argument `{}` that the image cannot spell", ty.name()));
                };
                type_args.push(spelled);
            }
            let mut carried = Vec::with_capacity(args.len());
            for arg in args {
                carried.push(carried_operand(arg, ctx)?);
            }
            Ok(Some(busty_meta::BodyOp::Call { to: ctx.at(to.0)?, path, type_args, args: carried }))
        }
        // `dest = <constant>`: a literal the body binds, spelled with its type so a
        // reader cannot default it.
        Rvalue::Use(Operand::Int(value, ty)) => {
            let Some(spelled) = spell(*ty, ctx.name, ctx.store) else {
                return Err(format!("a constant of type `{}` that the image cannot spell", ty.name()));
            };
            Ok(Some(busty_meta::BodyOp::Const { to: ctx.at(to.0)?, value: *value, ty: spelled }))
        }
        // `dest = ()`: the arm an `if` without an `else` falls through with, which
        // is what a bare `return` inside an arm leaves behind. The value owns
        // nothing, so it crosses as itself rather than as a dropped statement.
        Rvalue::Use(Operand::Unit) => Ok(Some(busty_meta::BodyOp::Unit { to: ctx.at(to.0)? })),
        Rvalue::Use(operand) => {
            let from = whole_local(operand).ok_or_else(|| "an operand that is not a value read out of a local".to_owned())?;
            Ok(Some(busty_meta::BodyOp::Copy { to: ctx.at(to.0)?, from: ctx.at(from)? }))
        }
        // The receiver borrow a bound call is handed: folded into that call, which
        // carries the local whose place it borrows instead of a reference this
        // format cannot spell.
        Rvalue::Borrow(place) if place.projections.is_empty() && ctx.folded.contains_key(&to.0) => Ok(None),
        // A borrow the body cannot fold into a call, because the place it names is
        // a **field** rather than the receiver itself: `local = &mut (*self).field`
        // is the body of `proc_macro2`'s `TokenStream::extend`. `MetaTy::Ref` cannot
        // spell a reference to a field, so the place crosses as the record.
        Rvalue::Borrow(place) => {
            let (from, deref, field) = place_shape(place)?;
            Ok(Some(busty_meta::BodyOp::Borrow { to: ctx.at(to.0)?, from: ctx.at(from)?, deref, field }))
        }
        // `dest = (*from).field`: a value read out of a place, which is what a body
        // that returns a field the library keeps is made of.
        Rvalue::Read(place) => {
            let (from, deref, field) = place_shape(place)?;
            Ok(Some(busty_meta::BodyOp::Read { to: ctx.at(to.0)?, from: ctx.at(from)?, deref, field }))
        }
        Rvalue::Call { callee: Callee::Bound { trait_def, slot, self_ty }, args } => {
            let Some(method) = ctx.res.trait_method(*trait_def, *slot) else {
                return Err("a bound call naming a method its trait does not declare".to_owned());
            };
            // The same spelling the impl rows are filed under: a public path, or one
            // whose private segments are `{name}` and therefore unnameable in source.
            // The same spelling the impl rows are filed under: the trait's public
            // path — a `pub use` alias included — or, for a trait no public name
            // reaches, a braced path no source can spell.
            let Some(trait_path) = ctx
                .res
                .published_traits
                .get(trait_def)
                .cloned()
                .or_else(|| ctx.res.publishable_path(ctx.store, *trait_def))
            else {
                return Err("a bound call through a trait this image has no path for".to_owned());
            };
            let Some(spelled) = spell(*self_ty, ctx.name, ctx.store) else {
                return Err(format!(
                    "a bound call dispatched at a type this image cannot spell (`{}`)",
                    self_ty.name()
                ));
            };
            let Some(Operand::Copy(receiver)) = args.first() else {
                return Err("a bound call whose receiver is not a value read out of a local".to_owned());
            };
            let (self_local, autoref) = match ctx.folded.get(&receiver.0) {
                Some((local, mutable)) => (*local, Some(*mutable)),
                None => (receiver.0, None),
            };
            let mut carried = Vec::with_capacity(args.len().saturating_sub(1));
            for arg in &args[1..] {
                let from = whole_local(arg).ok_or_else(|| "a call argument that is not a value read out of a local".to_owned())?;
                carried.push(ctx.at(from)?);
            }
            Ok(Some(busty_meta::BodyOp::BoundCall {
                to: ctx.at(to.0)?,
                self_local: ctx.at(self_local)?,
                trait_path,
                method: method.name.clone(),
                self_ty: spelled,
                autoref,
                args: carried,
            }))
        }
        // An operator over two operands — the condition of nearly every `if` a body
        // writes. A division is left out: it carries a run-time *check*, and the
        // place a check reports is not what this format carries (it carries the
        // place of an explicit `panic!`). A frame printing nothing is a divergence
        // this format would rather refuse than print.
        Rvalue::Binary(op, left, right) => {
            if matches!(op, BinOp::Div | BinOp::Rem) {
                return Err("a division or remainder, whose zero divisor this build cannot report across a crate boundary"
                    .to_owned());
            }
            Ok(Some(busty_meta::BodyOp::Binary {
                to: ctx.at(to.0)?,
                op: op.symbol().to_owned(),
                left: carried_operand(left, ctx)?,
                right: carried_operand(right, ctx)?,
            }))
        }
        // `panic!(<message>)`: the message is the body's own literal and the place
        // is what the declaring crate's driver resolved for this statement. A
        // dependent cannot invent either, so both cross.
        Rvalue::Call { callee: Callee::Panic(index), args } if args.is_empty() => {
            let Some(literal) = literals.get(*index as usize) else {
                return Err("a panic whose message the body does not carry".to_owned());
            };
            let message = String::from_utf8(literal.bytes.clone())
                .map_err(|_| "a panic whose message is not text".to_owned())?;
            let Some(site) = site else {
                return Err("a body with a run-time panic site and no recorded place for it".to_owned());
            };
            let Some(place) = site.place.and_then(|place| literals.get(place as usize)) else {
                return Err("a body with a run-time panic site and no recorded place for it".to_owned());
            };
            let at = String::from_utf8(place.bytes.clone()).map_err(|_| "a panic place that is not text".to_owned())?;
            Ok(Some(busty_meta::BodyOp::Panic { to: ctx.at(to.0)?, at, message }))
        }
        other => Err(format!("an rvalue of shape {} (only a use of a value is carried)", rvalue_kind(other))),
    }
}

/// An operand as the side file spells it: a local the body keeps, or an integer
/// constant with the type the image spells for it.
fn carried_operand<N: Fn(DefId) -> Option<String>>(
    operand: &Operand,
    ctx: &Encoding<'_, N>,
) -> Result<busty_meta::MetaOperand, String> {
    match operand {
        Operand::Copy(local) => Ok(busty_meta::MetaOperand::Local(ctx.at(local.0)?)),
        Operand::Int(value, ty) => {
            let Some(spelled) = spell(*ty, ctx.name, ctx.store) else {
                return Err(format!("an operand of type `{}` that the image cannot spell", ty.name()));
            };
            Ok(busty_meta::MetaOperand::Int { value: *value, ty: spelled })
        }
        other => Err(format!(
            "an operand of shape {} (only a local or an integer constant is carried)",
            operand_kind(other)
        )),
    }
}

fn operand_kind(operand: &Operand) -> &'static str {
    match operand {
        Operand::Copy(_) => "local",
        Operand::Int(..) => "integer",
        Operand::Float(..) => "float",
        Operand::Bool(_) => "bool",
        Operand::Unit => "unit",
        Operand::FnAddr(_) => "function-address",
        Operand::Str(_) => "string",
    }
}

/// The operator a file's symbol names, or `None` for one this build does not know:
/// a newer library's operator refuses here rather than becoming a neighbour.
fn bin_op(symbol: &str) -> Option<BinOp> {
    Some(match symbol {
        "+" => BinOp::Add,
        "-" => BinOp::Sub,
        "*" => BinOp::Mul,
        "/" => BinOp::Div,
        "%" => BinOp::Rem,
        "==" => BinOp::Eq,
        "!=" => BinOp::Ne,
        "<" => BinOp::Lt,
        "<=" => BinOp::Le,
        ">" => BinOp::Gt,
        ">=" => BinOp::Ge,
        "&&" => BinOp::And,
        "||" => BinOp::Or,
        "&" => BinOp::BitAnd,
        "|" => BinOp::BitOr,
        "^" => BinOp::BitXor,
        "<<" => BinOp::Shl,
        ">>" => BinOp::Shr,
        _ => return None,
    })
}

/// The local an operand names, when it names one: this MIR has one operand that
/// reads a local, and whether that read *moved* it is the checker's record rather
/// than the operand's — so the carried shape is one operation and the ownership
/// question is settled at the instantiation, where the argument types are known.
fn whole_local(operand: &Operand) -> Option<u32> {
    match operand {
        Operand::Copy(local) => Some(local.0),
        _ => None,
    }
}

fn statement_kind(statement: &Statement) -> &'static str {
    match statement {
        Statement::Assign(..) => "assign",
        Statement::Store { .. } => "store",
        Statement::Drop(_) => "drop",
        Statement::FreeBox(_) => "free-box",
        Statement::Inert(_) => "inert",
        Statement::StoreIndex { .. } => "store-index",
        Statement::VecExtend { .. } => "vec-extend",
        Statement::VecSort { .. } => "vec-sort",
        Statement::Push { .. } => "push",
        Statement::Clear { .. } => "clear",
        Statement::Reserve { .. } => "reserve",
        Statement::Swap { .. } => "swap",
        Statement::Insert { .. } => "insert",
        Statement::Truncate { .. } => "truncate",
        Statement::Dedup { .. } => "dedup",
        Statement::ElementMove { .. } => "element-move",
        Statement::ElementDrop { .. } => "element-drop",
        Statement::VecDrain { .. } => "vec-drain",
        Statement::SetVecLen { .. } => "set-len",
        Statement::DropVec { .. } => "drop-vec",
        Statement::DropArray { .. } => "drop-array",
        Statement::ReleaseVec { .. } => "release-vec",
        Statement::MoveVec { .. } => "move-vec",
    }
}

fn rvalue_kind(rvalue: &Rvalue) -> &'static str {
    match rvalue {
        Rvalue::Use(_) => "use",
        Rvalue::Read(_) => "read",
        Rvalue::Borrow(_) => "borrow",
        Rvalue::Binary(..) => "binary",
        Rvalue::Unary(..) => "unary",
        Rvalue::Deref(_) => "deref",
        Rvalue::Cast { .. } => "cast",
        Rvalue::ElementGet { .. } => "element-get",
        Rvalue::UnwrapOr { .. } => "unwrap-or",
        Rvalue::IntMethod { .. } => "int-method",
        Rvalue::PtrOffset { .. } => "pointer-offset",
        Rvalue::PtrCopy { .. } => "pointer-copy",
        Rvalue::PtrWriteBytes { .. } => "pointer-write-bytes",
        Rvalue::Call { .. } => "call",
        Rvalue::Aggregate { .. } => "aggregate",
        Rvalue::Closure { .. } => "closure",
        Rvalue::ClosureFnPtr(_) => "closure-fn-ptr",
        Rvalue::Discriminant(_) => "discriminant",
        _ => "an rvalue this build names elsewhere",
    }
}

/// One body as the side file spells it, or the reason it cannot.
///
/// The whole body has to fit the vocabulary to be carried, and the check is made
/// here rather than at the reader so the *declaring* crate decides: a dependent
/// never meets a body it cannot run, only an item that was withheld.
pub fn encode_body(
    mir: &busty_mir::MirBody,
    path: &str,
    name: &impl Fn(DefId) -> Option<String>,
    store: &Store,
    res: &busty_resolve::Resolution,
) -> Result<CarriedBody, String> {
    if mir.params == 0 {
        return Err("a body with no parameters, which is a concrete function this build emits as an object".to_owned());
    }
    if !mir.globals.is_empty() {
        return Err("a body that names a `static`".to_owned());
    }
    if mir.unwind.iter().any(|entry| entry.flag.is_some() || entry.from.is_some()) {
        return Err("a body with a drop flag or a release cursor".to_owned());
    }
    if !mir.consts.is_empty() {
        return Err("a body with a literal or a promoted constant".to_owned());
    }
    let folded = folded_borrows(mir, res)?;
    let mut remap: Vec<Option<u32>> = Vec::with_capacity(mir.locals.len());
    let mut kept = 0u32;
    for at in 0..mir.locals.len() as u32 {
        match folded.contains_key(&at) {
            true => remap.push(None),
            false => {
                remap.push(Some(kept));
                kept += 1;
            }
        }
    }
    let mut locals = Vec::with_capacity(kept as usize);
    for (at, ty) in mir.locals.iter().enumerate() {
        if remap[at].is_none() {
            continue;
        }
        let Some(spelled) = spell(*ty, name, store).or_else(|| spell_reference(*ty, store, res)) else {
            return Err(format!(
                "a local whose type the image cannot spell (`{}`: a tuple, a `Box`, an associated type, a reference to a parameter or a type only the library can name)",
                ty.name()
            ));
        };
        locals.push(spelled);
    }
    let Some(ret) = spell(mir.ret, name, store) else {
        return Err("a return type the image cannot spell".to_owned());
    };
    if mir.blocks.is_empty() {
        return Err("a body with no blocks".to_owned());
    }
    let ctx = Encoding { folded: &folded, remap: &remap, name, store, res };
    // Every literal the body names has to be one a panic needs — a message or a
    // place — because a literal table entry nothing points at is a value the
    // dependent would have to reconstruct.
    let mut carried_literals: std::collections::HashSet<u32> = std::collections::HashSet::new();
    for site in &mir.panics {
        if let Some(place) = site.place {
            carried_literals.insert(place);
        }
    }
    let mut blocks = Vec::with_capacity(mir.blocks.len());
    for (block_at, block) in mir.blocks.iter().enumerate() {
        let mut ops = Vec::new();
        for (at, statement) in block.statements.iter().enumerate() {
            let site = mir.panics.iter().find(|site| site.block == block_at as u32 && site.stmt == at as u32);
            if let Some(op) = encode_statement(statement, &ctx, site, &mir.literals)? {
                if let busty_meta::BodyOp::Panic { .. } = op {
                    if let Statement::Assign(_, Rvalue::Call { callee: Callee::Panic(index), .. }) = statement {
                        carried_literals.insert(*index);
                    }
                }
                ops.push(op);
            }
        }
        let term = match &block.terminator {
            Some(Terminator::Return(None)) => busty_meta::BodyTerm::Return(None),
            Some(Terminator::Return(Some(operand))) => match operand {
                Operand::Copy(from) => busty_meta::BodyTerm::Return(Some(busty_meta::BodyOp::Copy { to: 0, from: ctx.at(from.0)? })),
                // `return 7`: the value is a constant, and it keeps its type for the
                // reason a call's argument does — the reader must not default it.
                Operand::Int(value, ty) => {
                    let Some(spelled) = spell(*ty, ctx.name, ctx.store) else {
                        return Err(format!("a return of a constant of type `{}` that the image cannot spell", ty.name()));
                    };
                    busty_meta::BodyTerm::Return(Some(busty_meta::BodyOp::Const { to: 0, value: *value, ty: spelled }))
                }
                other => return Err(format!("a return of {} (only a local or an integer constant is carried)", operand_kind(other))),
            },
            Some(Terminator::Goto(bb)) => busty_meta::BodyTerm::Goto(*bb),
            Some(Terminator::Switch { cond, then_bb, else_bb }) => {
                let Some(cond) = whole_local(cond) else {
                    return Err("a branch on something that is not a value read out of a local".to_owned());
                };
                busty_meta::BodyTerm::Switch { cond: ctx.at(cond)?, then_bb: *then_bb, else_bb: *else_bb }
            }
            // A block no path reaches. It is carried as itself: a reader that
            // turned it into a return would print a value the library never
            // computes there.
            Some(Terminator::Unreachable) => busty_meta::BodyTerm::Unreachable,
            None => return Err("a block with no terminator".to_owned()),
        };
        blocks.push(busty_meta::CarriedBlock { ops, term });
    }
    if carried_literals.len() != mir.literals.len() {
        return Err("a body with a literal or a promoted constant".to_owned());
    }
    Ok(CarriedBody { path: path.to_owned(), params: mir.params, ret, locals, blocks })
}

/// The MIR a dependent emits for one instantiation of an imported template.
///
/// `args` are the instance's type arguments, substituted into every local and the
/// return type; the statements are copied as they were carried. The owner is the
/// dependent's own clone def, so the symbol the emitter writes is this crate's.
pub fn instantiate(
    store: &mut Store,
    res: &mut busty_resolve::Resolution,
    imported: &ImportedBody,
    args: &[Ty],
    owner: DefId,
) -> Result<busty_mir::MirBody, String> {
    let mut locals = Vec::with_capacity(imported.locals.len());
    for ty in &imported.locals {
        let Some(ty) = res.subst_ty(store, *ty, args) else {
            return Err(format!("a local's type `{}` does not settle at this instantiation", ty.name()));
        };
        locals.push(ty);
    }
    let Some(ret) = res.subst_ty(store, imported.ret, args) else {
        return Err(format!("its return type `{}` does not settle at this instantiation", imported.ret.name()));
    };
    // Every local that owns storage and is *not* the value leaving this frame has
    // to be released by it, and this format carries no release. Refused by name at
    // the instantiation — where the argument types are known and the question has
    // an answer — rather than carried as a body that would leak the library's
    // buffer.
    // A return operand is a local; a body whose return names anything else was
    // refused when it was registered.
    // One local may be exempt, and only when every return leaves the value it
    // holds: a body that returns one local on one path and another on the next
    // leaves the second behind on the first, and this format carries no release
    // for it.
    let leaving = returned_local(imported);
    // The second exemption is the other half of the same fact: a local this frame
    // hands to something else on **every** path out holds nothing at the end, so
    // there is nothing for a release to free. `quote`'s `extend` is the shape —
    // its parameter is moved by `into_iter()` and the walk owns it from there —
    // and a local moved on one path only is *not* in this set, because the frame
    // that returns the other way would still be holding it.
    let handed_on = handed_on_everywhere(imported);
    for (at, ty) in locals.iter().enumerate() {
        if Some(at as u32) == leaving || handed_on.get(at).copied().unwrap_or(false) {
            continue;
        }
        if may_own(*ty) {
            return Err(format!("a value of type `{}` is left behind that this build cannot release across a crate boundary", ty.name()));
        }
    }
    let args_types = args;
    let mut literals: Vec<busty_mir::Literal> = Vec::new();
    let mut panics: Vec<busty_mir::PanicSite> = Vec::new();
    let mut blocks: Vec<busty_mir::BasicBlock> = Vec::with_capacity(imported.blocks.len());
    for (block_at, carried) in imported.blocks.iter().enumerate() {
    let mut block = busty_mir::BasicBlock::default();
    for op in &carried.ops {
        match op {
            busty_resolve::ImportedOp::Copy { to, from } | busty_resolve::ImportedOp::Move { to, from } => {
                block.statements.push(Statement::Assign(Local(*to), Rvalue::Use(Operand::Copy(Local(*from)))));
            }
            // The address of a field, and a value read out of one: the place the
            // record spells, rebuilt at the instantiation's own local indices.
            busty_resolve::ImportedOp::Borrow { to, from, deref, field } => {
                block.statements.push(Statement::Assign(Local(*to), Rvalue::Borrow(carried_place(*from, *deref, *field))));
            }
            busty_resolve::ImportedOp::Read { to, from, deref, field } => {
                block.statements.push(Statement::Assign(Local(*to), Rvalue::Read(carried_place(*from, *deref, *field))));
            }
            // A method a declared bound promised: the instantiation is where the
            // type to dispatch at is known, so the callee is the impl's own function
            // — the declaring crate emitted it, and its symbol crosses in the image.
            busty_resolve::ImportedOp::BoundCall { to, self_local, trait_def, method, self_ty, autoref, args: written } => {
                let Some(self_ty) = res.subst_ty(store, *self_ty, args_types) else {
                    return Err(format!("a call's dispatch type `{}` does not settle at this instantiation", self_ty.name()));
                };
                let (callee, inst) = match res.impl_method_in(store, self_ty, *trait_def, method) {
                    Some(found) => found,
                    None => return Err(absent_call_reason(res, store, self_ty, *trait_def, method)),
                };
                // An impl that declares parameters of its own, or one whose method
                // the declaration *provides*, needs an instantiation of a body this
                // format did not carry: refused by name rather than compiled from
                // half of one.
                if !inst.is_empty() {
                    return Err(format!("`{method}` is an impl method that declares parameters of its own, which this format does not carry"));
                }
                if res.method_by_def(callee).is_some_and(|row| row.provided.is_some()) {
                    return Err(format!(
                        "`{method}` is a body the trait declaration provides and the impl does not write, and this format carries no declaration body"
                    ));
                }
                let Some(receiver_ty) = locals.get(*self_local as usize).copied() else {
                    return Err("a call whose receiver is not a local this body declares".to_owned());
                };
                let mut operands = Vec::with_capacity(written.len() + 1);
                match autoref {
                    None => operands.push(Operand::Copy(Local(*self_local))),
                    Some(mutable) => {
                        let Some(borrow_ty) = reference_to(store, receiver_ty, *mutable) else {
                            return Err(format!("a receiver of type `{}` cannot be borrowed here", receiver_ty.name()));
                        };
                        let at = locals.len() as u32;
                        locals.push(borrow_ty);
                        let place = busty_mir::Place { local: Local(*self_local), projections: Vec::new() };
                        block.statements.push(Statement::Assign(Local(at), Rvalue::Borrow(place)));
                        operands.push(Operand::Copy(Local(at)));
                    }
                }
                for arg in written {
                    operands.push(Operand::Copy(Local(*arg)));
                }
                block.statements.push(Statement::Assign(Local(*to), Rvalue::Call { callee: busty_mir::Callee::Func(callee), args: operands }));
            }
            busty_resolve::ImportedOp::Call { to, def, type_args, args } => {
                let mut operands = Vec::with_capacity(args.len());
                for arg in args {
                    operands.push(match arg {
                        busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                        busty_resolve::ImportedOperand::Int { value, ty } => {
                            let Some(ty) = res.subst_ty(store, *ty, args_types) else {
                                return Err(format!("an argument's type `{}` does not settle at this instantiation", ty.name()));
                            };
                            Operand::Int(*value, ty)
                        }
                    });
                }
                // A monomorphic callee is the def itself; a template is minted at
                // the types this instantiation substitutes into its arguments, and
                // the clone joins the work list the same way a local generic call's
                // does, so its body is lowered here.
                let callee = match type_args.is_empty() {
                    true => *def,
                    false => {
                        let mut concrete = Vec::with_capacity(type_args.len());
                        for ty in type_args {
                            let Some(ty) = res.subst_ty(store, *ty, args_types) else {
                                return Err(format!("a call's type argument `{}` does not settle at this instantiation", ty.name()));
                            };
                            concrete.push(ty);
                        }
                        res.instantiate(store, *def, &concrete).ok_or_else(|| {
                            format!(
                                "a call to `{}` cannot be instantiated at this instantiation",
                                store.def_name(*def).unwrap_or("?")
                            )
                        })?
                    }
                };
                block.statements.push(Statement::Assign(
                    Local(*to),
                    Rvalue::Call { callee: busty_mir::Callee::Func(callee), args: operands },
                ));
            }
            busty_resolve::ImportedOp::MethodCall { to, self_local, self_ty, method, type_args, autoref, args } => {
                let Some(dispatch) = res.subst_ty(store, *self_ty, args_types) else {
                    return Err(format!("a method's type `{}` does not settle at this instantiation", self_ty.name()));
                };
                // The row is the *type's own* method: a name a trait provides for the
                // type would be the other kind of callee, and a record that named it
                // as this one is refused rather than called.
                let Some(head) = receiver_head(store, dispatch) else {
                    return Err(format!("a method of `{}`, a type this build cannot key a method table by", dispatch.name()));
                };
                let Some((declared, provided)) = res.method(head, method).map(|row| (row.def, row.trait_def.is_some())) else {
                    return Err(format!("a method `{method}` of `{}` in the crate that declared it", dispatch.name()));
                };
                if provided {
                    return Err(format!(
                        "`{method}` is a method a trait provides for `{}` rather than the type's own",
                        dispatch.name()
                    ));
                }
                let callee = match type_args.is_empty() {
                    true => declared,
                    false => {
                        let mut concrete = Vec::with_capacity(type_args.len());
                        for ty in type_args {
                            let Some(ty) = res.subst_ty(store, *ty, args_types) else {
                                return Err(format!("a method's type argument `{}` does not settle at this instantiation", ty.name()));
                            };
                            concrete.push(ty);
                        }
                        res.instantiate(store, declared, &concrete).ok_or_else(|| {
                            format!("a call to `{method}` cannot be instantiated at this instantiation")
                        })?
                    }
                };
                let Some(receiver_ty) = locals.get(*self_local as usize).copied() else {
                    return Err("a method call whose receiver is not a local this body declares".to_owned());
                };
                let mut operands = Vec::with_capacity(args.len() + 1);
                match autoref {
                    None => operands.push(Operand::Copy(Local(*self_local))),
                    Some(mutable) => {
                        let Some(borrow_ty) = reference_to(store, receiver_ty, *mutable) else {
                            return Err(format!("a receiver of type `{}` cannot be borrowed here", receiver_ty.name()));
                        };
                        let at = locals.len() as u32;
                        locals.push(borrow_ty);
                        let place = busty_mir::Place { local: Local(*self_local), projections: Vec::new() };
                        block.statements.push(Statement::Assign(Local(at), Rvalue::Borrow(place)));
                        operands.push(Operand::Copy(Local(at)));
                    }
                }
                for arg in args {
                    operands.push(match arg {
                        busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                        busty_resolve::ImportedOperand::Int { value, ty } => {
                            let Some(ty) = res.subst_ty(store, *ty, args_types) else {
                                return Err(format!("an argument's type `{}` does not settle at this instantiation", ty.name()));
                            };
                            Operand::Int(*value, ty)
                        }
                    });
                }
                block.statements.push(Statement::Assign(
                    Local(*to),
                    Rvalue::Call { callee: busty_mir::Callee::Func(callee), args: operands },
                ));
            }
            busty_resolve::ImportedOp::Const { to, value, ty } => {
                let Some(ty) = res.subst_ty(store, *ty, args_types) else {
                    return Err(format!("a constant's type `{}` does not settle at this instantiation", ty.name()));
                };
                block.statements.push(Statement::Assign(Local(*to), Rvalue::Use(Operand::Int(*value, ty))));
            }
            busty_resolve::ImportedOp::Unit { to } => {
                block.statements.push(Statement::Assign(Local(*to), Rvalue::Use(Operand::Unit)));
            }
            busty_resolve::ImportedOp::Binary { to, op, left, right } => {
                let Some(symbol) = bin_op(op) else {
                    return Err(format!("an operator this build does not spell (`{op}`)"));
                };
                let mut operand = |operand: &busty_resolve::ImportedOperand| -> Result<Operand, String> {
                    match operand {
                        busty_resolve::ImportedOperand::Local(at) => Ok(Operand::Copy(Local(*at))),
                        busty_resolve::ImportedOperand::Int { value, ty } => {
                            let Some(ty) = res.subst_ty(store, *ty, args_types) else {
                                return Err(format!("an operand's type `{}` does not settle at this instantiation", ty.name()));
                            };
                            Ok(Operand::Int(*value, ty))
                        }
                    }
                };
                let (left, right) = (operand(left)?, operand(right)?);
                block.statements.push(Statement::Assign(Local(*to), Rvalue::Binary(symbol, left, right)));
            }
            // A call that does not return normally: its message and the place the
            // library resolved for it are this frame's literals, and the site is
            // the statement that is about to be pushed — so the block and the
            // statement index are this reader's, not the library's.
            busty_resolve::ImportedOp::Panic { to, at, message } => {
                let message_index = literals.len() as u32;
                literals.push(busty_mir::Literal::text(message));
                let place = literals.len() as u32;
                literals.push(busty_mir::Literal::text(at));
                let stmt = block.statements.len() as u32;
                block.statements.push(Statement::Assign(
                    Local(*to),
                    Rvalue::Call { callee: busty_mir::Callee::Panic(message_index), args: Vec::new() },
                ));
                panics.push(busty_mir::PanicSite { block: block_at as u32, stmt, at: busty_span::Span::DUMMY, place: Some(place) });
            }
        }
    }
    block.terminator = Some(match &carried.term {
        busty_resolve::ImportedTerm::Return(None) => Terminator::Return(None),
        busty_resolve::ImportedTerm::Return(Some(busty_resolve::ImportedOperand::Local(from))) => {
            Terminator::Return(Some(Operand::Copy(Local(*from))))
        }
        busty_resolve::ImportedTerm::Return(Some(busty_resolve::ImportedOperand::Int { value, ty })) => {
            let Some(ty) = res.subst_ty(store, *ty, args_types) else {
                return Err(format!("a returned constant's type `{}` does not settle at this instantiation", ty.name()));
            };
            Terminator::Return(Some(Operand::Int(*value, ty)))
        }
        busty_resolve::ImportedTerm::Goto(bb) => Terminator::Goto(*bb),
        busty_resolve::ImportedTerm::Switch { cond, then_bb, else_bb } => {
            Terminator::Switch { cond: Operand::Copy(Local(*cond)), then_bb: *then_bb, else_bb: *else_bb }
        }
        busty_resolve::ImportedTerm::Unreachable => Terminator::Unreachable,
    });
    blocks.push(block);
    }
    Ok(busty_mir::MirBody {
        owner,
        ret,
        locals,
        globals: Vec::new(),
        params: imported.params,
        blocks,
        literals,
        consts: Vec::new(),
        unwind: Vec::new(),
        panics,
    })
}

/// The one local every return leaves this frame with, when there is one: no local
/// is exempt from the owning-value check for a body whose returns disagree, or for
/// one that returns `()`.
fn returned_local(imported: &ImportedBody) -> Option<u32> {
    let mut seen: Option<u32> = None;
    for block in &imported.blocks {
        let busty_resolve::ImportedTerm::Return(Some(busty_resolve::ImportedOperand::Local(from))) = &block.term else { continue };
        match seen {
            None => seen = Some(*from),
            Some(previous) if previous == *from => {}
            Some(_) => return None,
        }
    }
    seen
}

/// The locals every path out of the body hands to something else.
///
/// A must-analysis over the carried blocks: the entry block has moved nothing,
/// `IN[b]` is the intersection of its predecessors' `OUT`, and `OUT[b]` adds the
/// locals `b` moves out. A block no path reaches keeps the universal set, so an
/// unreachable block cannot make a local look handed on. What the question needs is
/// each **returning** block's `OUT` intersected — a local moved out before the
/// frame returns on every path. A body with no return block at all hands nothing
/// over, because whatever it was given is still live when it diverges.
///
/// What counts as handing a local over is the shape the record keeps: a `Move`
/// operation, and a local passed to a call by value — an ordinary call's argument,
/// or a receiver with no borrow on it. A local behind a borrow is the caller's
/// still.
fn handed_on_everywhere(imported: &ImportedBody) -> Vec<bool> {
    let count = imported.locals.len();
    let mut moved_in: Vec<Vec<bool>> = Vec::with_capacity(imported.blocks.len());
    for block in &imported.blocks {
        let mut moved = vec![false; count];
        let mut hand = |local: u32, moved: &mut Vec<bool>| {
            if let Some(slot) = moved.get_mut(local as usize) {
                *slot = true;
            }
        };
        for op in &block.ops {
            match op {
                busty_resolve::ImportedOp::Move { from, .. } => hand(*from, &mut moved),
                busty_resolve::ImportedOp::Call { args, .. } => {
                    for arg in args {
                        if let busty_resolve::ImportedOperand::Local(local) = arg {
                            hand(*local, &mut moved);
                        }
                    }
                }
                busty_resolve::ImportedOp::MethodCall { self_local, autoref, args, .. } => {
                    if autoref.is_none() {
                        hand(*self_local, &mut moved);
                    }
                    for arg in args {
                        if let busty_resolve::ImportedOperand::Local(local) = arg {
                            hand(*local, &mut moved);
                        }
                    }
                }
                busty_resolve::ImportedOp::BoundCall { self_local, autoref, args, .. } => {
                    if autoref.is_none() {
                        hand(*self_local, &mut moved);
                    }
                    for arg in args {
                        hand(*arg, &mut moved);
                    }
                }
                _ => {}
            }
        }
        moved_in.push(moved);
    }
    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); imported.blocks.len()];
    for (at, block) in imported.blocks.iter().enumerate() {
        let targets: Vec<usize> = match &block.term {
            busty_resolve::ImportedTerm::Goto(target) => vec![*target as usize],
            busty_resolve::ImportedTerm::Switch { then_bb, else_bb, .. } => vec![*then_bb as usize, *else_bb as usize],
            busty_resolve::ImportedTerm::Return(_) | busty_resolve::ImportedTerm::Unreachable => Vec::new(),
        };
        for target in targets {
            if let Some(list) = preds.get_mut(target) {
                list.push(at);
            }
        }
    }
    let known = |set: &Option<Vec<bool>>| set.clone().unwrap_or_else(|| vec![true; count]);
    let mut input: Vec<Option<Vec<bool>>> = vec![None; imported.blocks.len()];
    let mut output: Vec<Vec<bool>> = vec![vec![false; count]; imported.blocks.len()];
    input[0] = Some(vec![false; count]);
    loop {
        let mut changed = false;
        for at in 0..imported.blocks.len() {
            if at > 0 {
                let mut moved = match preds[at].first() {
                    Some(first) => known(&input[*first]),
                    None => vec![true; count],
                };
                for pred in preds[at].iter().skip(1) {
                    let pred_out = output[*pred].clone();
                    for (slot, other) in moved.iter_mut().zip(pred_out) {
                        *slot = *slot && other;
                    }
                }
                if input[at].as_ref() != Some(&moved) {
                    input[at] = Some(moved);
                    changed = true;
                }
            }
            let mut out = input[at].clone().unwrap_or_else(|| vec![true; count]);
            for (slot, here) in out.iter_mut().zip(&moved_in[at]) {
                *slot = *slot || *here;
            }
            if output[at] != out {
                output[at] = out;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let mut handed = vec![true; count];
    let mut returns = false;
    for (at, block) in imported.blocks.iter().enumerate() {
        if !matches!(block.term, busty_resolve::ImportedTerm::Return(_)) {
            continue;
        }
        returns = true;
        for (slot, out) in handed.iter_mut().zip(&output[at]) {
            *slot = *slot && *out;
        }
    }
    match returns {
        true => handed,
        false => vec![false; count],
    }
}

/// The type a method table is keyed by: the declared type under any reference the
/// receiver is written through, since `&mut Buffer` and `Buffer` share one table.
fn receiver_head(store: &mut Store, ty: Ty) -> Option<DefId> {
    match ty {
        Ty::Adt(def) | Ty::Ref { def, .. } => Some(def),
        // A reference to a scalar, an application or a parameter has no method
        // table of its own: the element is what one would be keyed by, and only a
        // declared type has one.
        Ty::PrimRef { .. } | Ty::AppRef { .. } | Ty::ParamRef { .. } | Ty::RefTo { .. } => {
            match busty_store::ElemTy::of(store, ty) {
                Some(busty_store::ElemTy::Adt(def)) => Some(def),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Whether a borrow into a local of this type is mutable, when the type is a
/// reference at all. A borrow's mood lives in the type of the temporary it writes —
/// `Rvalue::Borrow` names a place and nothing else.
fn borrowed_mutability(ty: Ty) -> Option<bool> {
    match ty {
        Ty::Ref { mutable, .. }
        | Ty::PrimRef { mutable, .. }
        | Ty::AppRef { mutable, .. }
        | Ty::ParamRef { mutable, .. }
        | Ty::RefTo { mutable, .. } => Some(mutable),
        _ => None,
    }
}

/// Why a call a declared bound promised runs nothing here — in the words of the
/// **absent thing**, because the reader is looking at the crate that declared the
/// impl and has to be told which file to open.
///
/// The two shapes are different defects and they used to share one sentence that
/// blamed an impl that was right there: the impl exists and the trait writes a body
/// the impl does not override (a **default** body, which this format carries for no
/// trait), or there is no impl at all.
fn absent_call_reason(
    res: &busty_resolve::Resolution,
    store: &Store,
    self_ty: Ty,
    trait_def: DefId,
    method: &str,
) -> String {
    let trait_name = res.trait_name(store, trait_def);
    // A header whose self type *is* the dispatch type: an imported impl is registered
    // as one of these from the image's `trait-impl` row, so an impl the declaring crate
    // wrote is visible here even when it writes no method.
    let implemented = res.impls_of(trait_def).any(|header| header.self_ty == self_ty);
    match implemented {
        true => format!(
            "`{method}` is a method the trait `{trait_name}` writes a body for, and the impl for `{}` does not write its own: a default body is not carried across a crate boundary, so this call has no body to run",
            self_ty.name()
        ),
        false => format!(
            "there is no impl of the trait `{trait_name}` for `{}` in the crate that declared it, so the call to `{method}` has no body to run",
            self_ty.name()
        ),
    }
}

/// The type `&T` (or `&mut T`) is for the receiver `ty` names, in the spelling this
/// build borrows a place with: a declared type is a `Ty::Ref` by its def, a scalar,
/// a `bool` or a `char` is a `Ty::PrimRef`, and anything else is the thin reference
/// the `RefTo` row holds. `None` for a shape whose reference this build cannot form.
fn reference_to(store: &mut Store, ty: Ty, mutable: bool) -> Option<Ty> {
    match ty {
        Ty::Adt(def) | Ty::Ref { def, .. } => Some(Ty::Ref { def, mutable }),
        // A parameter's reference is the one the store already spells a written
        // `&T` with, and a parameter has no `pointee` row to read.
        Ty::Param(index) => Some(Ty::ParamRef { index, mutable }),
        other => match busty_store::ElemTy::of(store, other) {
            Some(elem) if !elem.is_open() => Some(Ty::PrimRef { elem, mutable }),
            _ => store.pointee_index(other).map(|pointee| Ty::RefTo { pointee, mutable }),
        },
    }
}

/// Whether a type may hold storage of its own, so that a frame which does not
/// release it leaks. Conservative on purpose: a struct is treated as owning
/// (a `Drop` impl, or a field that owns, is not visible in a layout alone), so a
/// body that leaves one behind is refused rather than carried.
fn may_own(ty: Ty) -> bool {
    match ty {
        Ty::Vec { .. } | Ty::String | Ty::Box { .. } | Ty::Adt(_) => true,
        Ty::Option { elem } => matches!(elem, busty_store::ElemTy::Vec(_) | busty_store::ElemTy::String | busty_store::ElemTy::Box(_)),
        Ty::Ref { .. } | Ty::Slice { .. } | Ty::Array { .. } | Ty::Param(_) => false,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body_with(locals: usize) -> CarriedBody {
        CarriedBody {
            path: "wide".to_owned(),
            params: 1,
            ret: busty_meta::MetaTy::Unit,
            locals: (0..locals).map(|_| busty_meta::MetaTy::Param(0)).collect(),
            blocks: vec![busty_meta::CarriedBlock {
                ops: (0..locals.saturating_sub(1))
                    .map(|at| busty_meta::BodyOp::Copy { to: at as u32 + 1, from: at as u32 })
                    .collect(),
                term: busty_meta::BodyTerm::Return(None),
            }],
        }
    }

    /// A body under the cap is carried, and the number it takes is its own: the cap
    /// has to be about the bytes a reader pays, so the check reports them.
    #[test]
    fn a_body_under_the_cap_is_carried_and_reports_its_bytes() {
        let encoded = fits_cap(&body_with(4)).expect("under the cap");
        assert!(encoded > 0 && encoded < BODY_BYTE_CAP, "the encoded size is its own: {encoded}");
    }

    /// Above it, the refusal **names the number** — the sentence a dependent's
    /// withheld row carries, so the item can be reported rather than silently absent.
    #[test]
    fn a_body_above_the_cap_is_refused_by_its_size() {
        let wide = body_with(BODY_BYTE_CAP / 8);
        let why = fits_cap(&wide).expect_err("a body past the cap is not carried");
        assert!(why.contains("byte cap for one item"), "the reason names the cap: {why}");
        assert!(why.contains(&BODY_BYTE_CAP.to_string()), "and the cap's value: {why}");
    }
}
