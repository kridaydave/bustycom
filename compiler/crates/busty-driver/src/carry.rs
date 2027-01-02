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
fn spell(ty: Ty, name: &dyn Fn(DefId) -> Option<String>, store: &Store, res: &busty_resolve::Resolution) -> Option<busty_meta::MetaTy> {
    crate::pipeline::ty_to_meta_with_res(ty, res, name, store)
}

/// The last answer, for a local whose pointee has **no name at all** to give it: a
/// reference to such a type is a **pointer**, and a pointer's representation is its
/// own, so the body can carry it by the layout of what it points at.
///
/// This was the only spelling a private pointee had, and it is kept as the fallback
/// rather than the first answer for the reason a name beats a layout: a dependent
/// that reads `*mut opaque:<size>/<align>` learns eight bytes and nothing else, so
/// there is no type to key a method table by and nothing to call on the value. A
/// type behind a private *module* has a name the image can publish and no source can
/// write (`{imp}::TokenStream`), and that is what [`Encoding::spell`] answers before
/// this. What is left here is a def with no module chain at all.
///
/// It also keeps the rule that nothing unnameable reaches a dependent, and it is
/// *not* a whole local of opaque type, so the frame does not own the pointee and
/// `may_own` is untouched.
fn spell_reference(ty: Ty, store: &Store, res: &busty_resolve::Resolution) -> Option<busty_meta::MetaTy> {
    let (mutable, pointee) = match ty {
        Ty::Ref { def, mutable } => (mutable, Ty::Adt(def)),
        Ty::RawPtr { elem: busty_store::ElemTy::Adt(def), mutable } => (mutable, Ty::Adt(def)),
        Ty::RefTo { pointee, mutable } => (mutable, store.pointee_of(pointee)?),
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

/// The trait arguments of the impl block a method row belongs to, as the image
/// spells types. A type can implement one trait twice with different arguments
/// (`Extend<TokenTree>` and `Extend<TokenStream>` for `TokenStream`), and the
/// carried call has to name which one the declaring crate's checker chose.
fn trait_args_of<N: Fn(DefId) -> Option<String>>(
    encoding: &Encoding<'_, N>,
    row: &busty_resolve::Method,
) -> Result<Vec<busty_meta::MetaTy>, String> {
    let Some(header) = encoding.res.impls.iter().find(|header| header.def == row.impl_def) else {
        return Ok(Vec::new());
    };
    let mut spelled = Vec::new();
    for ty in header.trait_args() {
        let Some(arg) = encoding.spell(*ty) else {
            return Err(format!("a trait's type argument `{}` that the image cannot spell", ty.name()));
        };
        spelled.push(arg);
    }
    Ok(spelled)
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
    /// The same question for a *type*, which may also answer with a path whose
    /// private segments are `{name}`: a struct behind a private module still has
    /// to be dispatched on, and braces make the identity publishable and
    /// unnameable at once.
    type_name: &'a dyn Fn(DefId) -> Option<String>,
    store: &'a Store,
    res: &'a busty_resolve::Resolution,
    /// The declaring crate's closure row, by the flat entry the side file gives it.
    closures: &'a std::collections::HashMap<u32, u32>,
    /// The body's own local types, so a call through a closure local names the
    /// closure its callee is.
    local_tys: &'a [Ty],
    /// The environment struct of the closure whose shim body this is.
    own_env: Option<DefId>,
    /// The private free functions the body calls, collected so the image publishes
    /// them under the path the body names.
    named_fns: &'a std::cell::RefCell<Vec<DefId>>,
    /// The crate-private associated functions the body calls: an image carries
    /// only public methods, so these defs are published as method rows too.
    named_methods: &'a std::cell::RefCell<Vec<DefId>>,
}

impl<N: Fn(DefId) -> Option<String>> Encoding<'_, N> {
    /// One type as the body spells it. Three answers, in this order and never in
    /// place of one another: the path this crate publishes (`Outer`, `dep::Tag`);
    /// a path whose private segments are `{name}`, which is how a type behind a
    /// private module crosses; and, only when there is no name to give it at all,
    /// the *layout* of a pointee as `*mut opaque:<size>/<align>`.
    ///
    /// The two named arms come first because identity is what a body needs — a
    /// method table is keyed by it, and `opaque` folds two distinct types of one
    /// layout into one key — and because a reference to a *named* pointee resolves
    /// to a type, where the layout spelling resolves to a placeholder whose fields
    /// nothing can see. Every body that carried before the braced arm existed
    /// spelled its types by the first, so its bytes are unchanged.
    fn spell(&self, ty: Ty) -> Option<busty_meta::MetaTy> {
        // A function item local (`tokens.into_iter().map(into_compiler_token)`)
        // crosses as its pointer signature: a dependent calls it through a
        // function pointer, never by its crate-local item identity.
        if let Ty::FnItem(def) = ty {
            let sig = self.res.sig(def)?;
            let params = sig.params.iter().map(|ty| self.spell(*ty)).collect::<Option<Vec<_>>>()?;
            let ret = self.spell(sig.ret)?;
            return Some(busty_meta::MetaTy::FnPtr { params, ret: Box::new(ret), unsafety: sig.unsafety });
        }
        // A closure value is the body's own: its spelling is the body of the
        // closure, and a dependent resolving it against the body's own table finds
        // the row an instantiation mints for the shim.
        if let Ty::Closure(id) = ty {
            return self.closures.get(&id).map(|at| busty_meta::MetaTy::Closure(*at));
        }
        // A closure's environment is this body's own: the creating side names it
        // by its entry, and a shim body names its own by `ownenv`.
        if let Ty::Adt(def) = ty {
            let env_of = self.closures.iter().find_map(|(id, at)| {
                self.store.closures.get(*id as usize).filter(|row| row.env == def).map(|_| *at)
            });
            if let Some(at) = env_of {
                return Some(busty_meta::MetaTy::ClosureEnv(at));
            }
        }
        if let Ty::Ptr(pointee) = ty {
            if let Some(target) = self.store.pointee_of(pointee) {
                if let Ty::Adt(def) = target {
                    if Some(def) == self.own_env {
                        return Some(busty_meta::MetaTy::CaptureRef(Box::new(busty_meta::MetaTy::OwnEnv)));
                    }
                }
                return self.spell(target).map(|inner| busty_meta::MetaTy::CaptureRef(Box::new(inner)));
            }
        }
        // An associated type of a parameter's bound: the self type and the trait's
        // published path travel with it, so a dependent rebuilds the projection
        // and an instantiation normalises it to the concrete type.
        if let Ty::Assoc(id) = ty {
            return self.spell_assoc(id);
        }
        // An option payload spells itself: a projection, a tuple of projections
        // or a parameter all cross as the element the container carries.
        if let Ty::Box(row) = ty {
            let inner = *self.store.pointees.get(row as usize)?;
            return Some(busty_meta::MetaTy::App { path: "Box".to_owned(), args: vec![self.spell(inner)?] });
        }
        if let Ty::Option { elem } = ty {
            return Some(busty_meta::MetaTy::Option { elem: Box::new(self.spell(elem.ty(self.store))?) });
        }
        if let Ty::OptRef { elem, mutable, raw } = ty {
            let payload = Ty::optref_payload(elem, mutable, raw);
            return Some(busty_meta::MetaTy::Option { elem: Box::new(self.spell(payload)?) });
        }
        if let Ty::Tuple(row) = ty {
            let elems = self.store.tuple_of(row)?;
            let parts = elems.iter().map(|elem| self.spell(*elem)).collect::<Option<Vec<_>>>()?;
            return Some(busty_meta::MetaTy::Tuple { elems: parts });
        }
        if let Ty::Vec { elem } = ty {
            return Some(busty_meta::MetaTy::Vec { elem: Box::new(self.spell(elem.ty(self.store))?) });
        }
        if matches!(ty, Ty::Never) {
            return Some(busty_meta::MetaTy::Unit);
        }
        // `&mut I::Buffer` — a reference to an open associated type — crosses as
        // the pointer the image spells, with the projection as its pointee.
        if let Ty::AssocRef { assoc, mutable } = ty {
            return Some(busty_meta::MetaTy::Ptr { mutable, pointee: Box::new(self.spell_assoc(assoc)?) });
        }
        // A pointer or reference to an open associated type — `*mut I::Buffer`,
        // `&mut I::Buffer` — crosses as the pointer the image spells, with the
        // projection as its pointee.
        if let Ty::RawPtr { elem, mutable } = ty {
            let pointee = elem.ty(self.store);
            return Some(busty_meta::MetaTy::Ptr { mutable, pointee: Box::new(self.spell(pointee)?) });
        }
        if let Ty::PrimRef { elem, mutable } = ty {
            if matches!(elem, busty_store::ElemTy::Assoc(_)) {
                let pointee = elem.ty(self.store);
                return Some(busty_meta::MetaTy::Ptr { mutable, pointee: Box::new(self.spell(pointee)?) });
            }
        }
        if let Ty::RefTo { pointee, mutable } = ty {
            if let Some(inner) = self.store.pointee_of(pointee) {
                if matches!(inner, Ty::Assoc(_)) {
                    return Some(busty_meta::MetaTy::Ptr { mutable, pointee: Box::new(self.spell(inner)?) });
                }
            }
        }
        if let Ty::Dyn { def, row } = ty {
            let markers = row.markers();
            if markers.send() || markers.sync() || markers.unpin() {
                return None;
            }
            let path = self
                .res
                .published_traits
                .get(&def)
                .cloned()
                .or_else(|| self.res.public_trait_path(self.store, def))?;
            let flags = format!("{}{}", if row.owned() { "o" } else { "" }, if row.wrapped() { "w" } else { "" });
            let mut spelled = format!("dyn:{path}|{flags}");
            for arg in self.store.dyn_args_of(row.args()) {
                spelled.push('|');
                spelled.push_str(&self.spell(*arg)?.encode());
            }
            return Some(busty_meta::MetaTy::Ref { path: spelled, mutable: row.mutable() });
        }
        // A shipped generic application: the template's path plus the arguments
        // it was instantiated at. `Once<TokenTree>` is the shape quote's
        // `TokenStreamExt::append` body holds, and the path alone would name the
        // template whose layout is nothing like the instantiation's.
        if let Ty::App(id) = ty {
            let (def, args) = self.res.apps.get(id as usize).map(|(def, args)| (*def, args.clone()))?;
            let path = (self.type_name)(def).or_else(|| (self.name)(def))?;
            let args = args.iter().map(|arg| self.spell(*arg)).collect::<Option<Vec<_>>>()?;
            return (!args.is_empty()).then_some(busty_meta::MetaTy::App { path, args });
        }
        if let Ty::Adt(def) = ty {
            if let Some((template, ok, err)) = self.res.result_instance(def) {
                if self.store.prelude.is_some_and(|prelude| prelude.result == template) {
                    return Some(busty_meta::MetaTy::Result {
                        ok: Box::new(self.spell(ok)?),
                        err: Box::new(self.spell(err)?),
                    });
                }
            }
            if let Some(row) = self.res.instance(def) {
                let is_result = self.store.prelude.is_some_and(|prelude| prelude.result == row.template);
                if !is_result {
                    if let Some(path) = (self.type_name)(row.template).or_else(|| (self.name)(row.template)) {
                        if let Some(args) = row.args.iter().map(|arg| self.spell(*arg)).collect::<Option<Vec<_>>>() {
                            if !args.is_empty() {
                                return Some(busty_meta::MetaTy::App { path, args });
                            }
                        }
                    }
                }
            }
        }
        if let Ty::Ref { def, mutable } = ty {
            if let Some(row) = self.res.instance(def) {
                if let Some(path) = (self.type_name)(row.template).or_else(|| (self.name)(row.template)) {
                    if let Some(args) = row.args.iter().map(|arg| self.spell(*arg)).collect::<Option<Vec<_>>>() {
                        if !args.is_empty() {
                            let inner = busty_meta::MetaTy::App { path, args };
                            return Some(busty_meta::MetaTy::Ref { path: inner.encode(), mutable });
                        }
                    }
                }
            }
        }
        if let Ty::AppRef { app, mutable } = ty {
            let (def, args) = self.res.apps.get(app as usize).map(|(def, args)| (*def, args.clone()))?;
            if let Some(path) = (self.type_name)(def).or_else(|| (self.name)(def)) {
                if let Some(args) = args.iter().map(|arg| self.spell(*arg)).collect::<Option<Vec<_>>>() {
                    if !args.is_empty() {
                        let inner = busty_meta::MetaTy::App { path, args };
                        return Some(busty_meta::MetaTy::Ref { path: inner.encode(), mutable });
                    }
                }
            }
        }
        if let Ty::RefTo { pointee, mutable } = ty {
            if let Some(inner) = self.store.pointee_of(pointee) {
                if let Some(spelled) = self.spell(inner) {
                    if !matches!(spelled, busty_meta::MetaTy::Adt(_)) {
                        return Some(busty_meta::MetaTy::Ref { path: spelled.encode(), mutable });
                    }
                }
            }
        }
        // A **generic application** the image has no spelling for is not its
        // template's path: `Once<u64>` and `Map<Once<u64>, {closure}>` are stored as
        // the template plus an instance row, and a record writing `Once` alone would
        // tell a dependent to lay out the template, whose size is nothing like the
        // instantiation's. `Vec`, `Option`, `Result`, a slice and an array are their
        // own spellings and are not an `Adt`/`Ref` here; a parameter is a position.
        if self.bare_generic(ty) {
            return spell_reference(ty, self.store, self.res);
        }
        spell(ty, self.type_name, self.store, self.res)
            .or_else(|| spell(ty, self.name, self.store, self.res))
            .or_else(|| spell_reference(ty, self.store, self.res))
    }

    /// Whether this type is a **bare application of a template that declares
    /// parameters** — the one shape whose path is the wrong answer.
    fn bare_generic(&self, ty: Ty) -> bool {
        let def = match ty {
            Ty::Adt(def) => def,
            Ty::Ref { def, .. } => def,
            _ => return false,
        };
        !self.res.params(def).is_empty()
    }

    fn spell_assoc(&self, id: u32) -> Option<busty_meta::MetaTy> {
        let row = self.res.projection_row(id)?;
        let trait_path = self
            .res
            .published_traits
            .get(&row.trait_def)
            .cloned()
            .or_else(|| self.res.public_trait_path(self.store, row.trait_def))?;
        let name = self.store.get_str(row.name)?.to_owned();
        let base = self.spell(row.self_ty)?;
        Some(busty_meta::MetaTy::Assoc { self_ty: Box::new(base), trait_path, name })
    }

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
                Callee::Bound { trait_def, slot, .. } => {
                    res.trait_method(*trait_def, *slot).is_some_and(|method| method.receiver.is_some())
                }
                Callee::Func(def) => res
                    .method_by_def(res.template_of(*def))
                    .is_some_and(|row| row.receiver.is_some()),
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
    consts: &[(Ty, busty_store::ConstData)],
) -> Result<Option<busty_meta::BodyOp>, String> {
    let (to, rvalue) = match statement {
        Statement::Assign(to, rvalue) => (to, rvalue),
        // A local this frame ends owning, and the two statements a buffer's release
        // is made of. They are the body's own statements, carried as written: the
        // ordering of a drop against a call on the same path is the library's, and a
        // reader that re-derived it would move a release across a statement that
        // reads the value.
        Statement::Inert(place) => {
            return Ok(Some(match place_shape(place) {
                Ok((from, deref, field)) => busty_meta::BodyOp::Inert { from: ctx.at(from)?, deref, field },
                Err(_) => busty_meta::BodyOp::InertPath {
                    from: ctx.at(place.local.0)?,
                    place: place
                        .projections
                        .iter()
                        .map(|projection| match projection {
                            busty_mir::Projection::Deref => "d".to_owned(),
                            busty_mir::Projection::Field(index) => format!("f{index}"),
                        })
                        .collect::<Vec<_>>()
                        .join("."),
                },
            }));
        }
        Statement::FreeBox(place) => {
            let (from, deref, field) = place_shape(place)?;
            return Ok(Some(busty_meta::BodyOp::FreeBox { from: ctx.at(from)?, deref, field }));
        }
        Statement::Store { place, value } => {
            let value = carried_operand(value, ctx)?;
            return Ok(Some(match place_shape(place) {
                Ok((into, deref, field)) => busty_meta::BodyOp::Store { into: ctx.at(into)?, deref, field, value },
                Err(_) => {
                    let mut parts = Vec::new();
                    for projection in &place.projections {
                        match projection {
                            busty_mir::Projection::Deref => parts.push("d".to_owned()),
                            busty_mir::Projection::Field(index) => parts.push(format!("f{index}")),
                        }
                    }
                    busty_meta::BodyOp::StorePath { into: ctx.at(place.local.0)?, place: parts.join("."), value }
                }
            }));
        }
        Statement::Drop(place) => {
            let (from, deref, field) = place_shape(place)?;
            return Ok(Some(busty_meta::BodyOp::Drop { from: ctx.at(from)?, deref, field, cursor: None }));
        }
        Statement::DropVec { base, from } => {
            let (start, deref, field) = place_shape(base)?;
            let cursor = Some(ctx.at(from.0)?);
            return Ok(Some(busty_meta::BodyOp::Drop { from: ctx.at(start)?, deref, field, cursor }));
        }
        Statement::MoveVec { from, to } => {
            if !from.projections.is_empty() {
                return Err("a move of a buffer out of a field".to_owned());
            }
            return Ok(Some(busty_meta::BodyOp::Move { to: ctx.at(to.0)?, from: ctx.at(from.local.0)? }));
        }
        Statement::Push { base, value } => {
            let value = carried_operand(value, ctx)?;
            if base.projections.is_empty() {
                return Ok(Some(busty_meta::BodyOp::Push { base: ctx.at(base.local.0)?, value }));
            }
            let (base_local, deref, field) = place_shape(base)?;
            return Ok(Some(busty_meta::BodyOp::PushPath { base: ctx.at(base_local)?, deref, field, value }));
        }
        Statement::Insert { base, index, value, .. } => {
            let (base_local, deref, field) = place_shape(base)?;
            let index = match index {
                Operand::Copy(local) => local.0,
                Operand::Int(0, _) => u32::MAX,
                _ => return Err("an insert index that is neither a local nor zero".to_owned()),
            };
            let value = whole_local(value).ok_or_else(|| "an inserted value that is not a local".to_owned())?;
            return Ok(Some(busty_meta::BodyOp::VecInsert {
                base: ctx.at(base_local)?,
                deref,
                field,
                index,
                value: ctx.at(value)?,
            }));
        }
        other => return Err(format!("a statement of shape {} (only a whole-local assignment is carried)", statement_kind(other))),
    };
    match rvalue {
        // A call to an ordinary function — not a bound's row, and not a template:
        // a template needs an instantiation this format does not mint, and the
        // *instance* a generic call names is a symbol only the dependent's own
        // compilation could produce. Both are refused by name so the reason is the
        // callee and not the call.
        Rvalue::VecNew { elem } => {
            let Some(spelled) = ctx.spell(elem.ty(ctx.store)) else {
                return Err(format!("a vector of `{}`, a type this image cannot spell", elem.ty(ctx.store).name()));
            };
            Ok(Some(busty_meta::BodyOp::VecNew { to: ctx.at(to.0)?, elem: spelled }))
        }
        Rvalue::VecWithCapacity { elem, cap } => {
            let Some(spelled) = ctx.spell(elem.ty(ctx.store)) else {
                return Err(format!("a vector of `{}`, a type this image cannot spell", elem.ty(ctx.store).name()));
            };
            Ok(Some(busty_meta::BodyOp::VecWithCapacity {
                to: ctx.at(to.0)?,
                elem: spelled,
                cap: carried_operand(cap, ctx)?,
            }))
        }
        Rvalue::Remove { base, index, .. } => {
            let (base_local, deref, field) = place_shape(base)?;
            let index = match index {
                Operand::Copy(local) => local.0,
                Operand::Int(0, _) => u32::MAX,
                _ => return Err("a remove index that is neither a local nor zero".to_owned()),
            };
            Ok(Some(busty_meta::BodyOp::VecRemove {
                to: ctx.at(to.0)?,
                base: ctx.at(base_local)?,
                deref,
                field,
                index,
            }))
        }
        Rvalue::Call { callee: Callee::Vtable { slot, sig }, args } => {
            let Some(signature) = ctx.store.fn_ptrs.get(*sig as usize) else {
                return Err("a vtable call whose signature this body does not carry".to_owned());
            };
            let mut params = Vec::with_capacity(signature.params.len());
            for param in &signature.params {
                let Some(spelled) = ctx.spell(*param) else {
                    return Err(format!("a vtable call parameter of `{}`, a type this image cannot spell", param.name()));
                };
                params.push(spelled);
            }
            let Some(ret) = ctx.spell(signature.ret) else {
                return Err(format!("a vtable call return of `{}`, a type this image cannot spell", signature.ret.name()));
            };
            let mut carried = Vec::with_capacity(args.len());
            for arg in args {
                carried.push(carried_operand(arg, ctx)?);
            }
            let mut type_args = params;
            type_args.push(ret);
            let receiver = match args.first() {
                Some(Operand::Copy(local)) => ctx.local_tys.get(local.0 as usize).copied(),
                _ => None,
            };
            let method_name = match receiver {
                Some(Ty::Dyn { def, .. }) => ctx
                    .res
                    .vtable_methods(def)
                    .get(*slot as usize)
                    .and_then(|(declaring, index)| ctx.res.trait_method(*declaring, *index))
                    .map(|method| method.name.clone()),
                _ => None,
            };
            let path = match method_name {
                Some(name) => format!("vtable:{slot}:{}:{name}", if signature.unsafety { "1" } else { "0" }),
                None => format!("vtable:{slot}:{}", if signature.unsafety { "1" } else { "0" }),
            };
            Ok(Some(busty_meta::BodyOp::Call { to: ctx.at(to.0)?, path, type_args, args: carried }))
        }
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
                if row.receiver.is_none() && row.trait_def.is_some() {
                    let Some(trait_def) = row.trait_def else { unreachable!() };
                    let Some(trait_path) = ctx
                        .res
                        .published_traits
                        .get(&trait_def)
                        .cloned()
                        .or_else(|| ctx.res.public_trait_path(ctx.store, trait_def))
                    else {
                        return Err("a call through a trait this image has no path for".to_owned());
                    };
                    let Some(self_ty) = ctx.spell(row.self_ty) else {
                        return Err(format!("a call to a method of `{}`, a type this image cannot spell", row.self_ty.name()));
                    };
                    let mut type_args = Vec::with_capacity(typed.len());
                    for ty in typed {
                        let Some(spelled) = ctx.spell(*ty) else {
                            return Err(format!("a method's type argument `{}` that the image cannot spell", ty.name()));
                        };
                        type_args.push(spelled);
                    }
                    let mut carried = Vec::with_capacity(args.len());
                    for arg in args {
                        carried.push(carried_operand(arg, ctx)?);
                    }
                    return Ok(Some(busty_meta::BodyOp::TraitAssocCall {
                        to: ctx.at(to.0)?,
                        trait_path,
                        method: row.name.clone(),
                        self_ty,
                        type_args,
                        args: carried,
                    }));
                }
                // The method row for a generic type is the template's own self type
                // (`Punctuated<param:0, param:1>`), which a body with fewer type
                // parameters cannot substitute. The receiver local names the
                // concrete Self the call actually dispatched on — peel the
                // receiver's borrow for `&self`/`&mut self`.
                let concrete_self = (|| {
                    let Operand::Copy(receiver) = args.first()? else { return None };
                    let receiver_ty = *ctx.local_tys.get(receiver.0 as usize)?;
                    Some(match row.receiver {
                        Some(busty_syntax::ReceiverKind::Ref | busty_syntax::ReceiverKind::MutRef) => match receiver_ty {
                            Ty::Ref { def, .. } => Ty::Adt(def),
                            Ty::AppRef { app, .. } => Ty::App(app),
                            Ty::PrimRef { elem, .. } => elem.ty(ctx.store),
                            Ty::RefTo { pointee, .. } => ctx.store.pointee_of(pointee)?,
                            Ty::ParamRef { index, .. } => Ty::Param(index),
                            other => other,
                        },
                        Some(busty_syntax::ReceiverKind::Value) => receiver_ty,
                        None => return None,
                    })
                })();
                let carried_self = concrete_self.filter(|_| !ctx.res.is_closed(row.self_ty)).unwrap_or(row.self_ty);
                let Some(self_ty) = ctx.spell(carried_self) else {
                    return Err(format!("a call to a method of `{}`, a type this image cannot spell", carried_self.name()));
                };
                let mut type_args = Vec::with_capacity(typed.len());
                for ty in typed {
                    let Some(spelled) = ctx.spell(*ty) else {
                        return Err(format!("a method's type argument `{}` that the image cannot spell", ty.name()));
                    };
                    type_args.push(spelled);
                }
                // An **associated function** (`TokenStream::new()`) has no receiver
                // to read: the call is named on its type, its arguments are the
                // whole operand list, and the dependent resolves the row the same
                // way it resolves a method's.
                if row.receiver.is_none() && row.trait_def.is_none() {
                    ctx.named_methods.borrow_mut().push(row.def);
                    let mut carried = Vec::with_capacity(args.len());
                    for arg in args {
                        carried.push(carried_operand(arg, ctx)?);
                    }
                    return Ok(Some(busty_meta::BodyOp::AssocCall {
                        to: ctx.at(to.0)?,
                        self_ty,
                        method: row.name.clone(),
                        type_args,
                        args: carried,
                    }));
                }
                let Some(Operand::Copy(receiver)) = args.first() else {
                    return Err("a method call whose receiver is not a value read out of a local".to_owned());
                };
                let (self_local, autoref) = match ctx.folded.get(&receiver.0) {
                    Some((local, mutable)) => (*local, Some(*mutable)),
                    None => (receiver.0, None),
                };
                // A call the type reaches through a **trait** rather than by declaring
                // the method: `self.inner.extend(tokens)` over `Extend::extend`. It is
                // the record a declared bound already uses — the instantiation is
                // where the type to dispatch at is known, so the reader resolves the
                // one impl `<self_ty> as <trait>` has — and the method's own type
                // arguments ride on `boundtys`, because `bound`'s fields are already
                // the receiver borrow and the arguments.
                if let Some(trait_def) = row.trait_def {
                    let Some(trait_path) = ctx
                        .res
                        .published_traits
                        .get(&trait_def)
                        .cloned()
                        .or_else(|| ctx.res.public_trait_path(ctx.store, trait_def))
                    else {
                        return Err("a bound call through a trait this image has no path for".to_owned());
                    };
                    let (to, self_local) = (ctx.at(to.0)?, ctx.at(self_local)?);
                    let trait_args = trait_args_of(ctx, row)?;
                    // `bound`'s argument slot is a list of **locals** and `boundtys`'s
                    // is a list of **operands**: a bound call with type arguments is
                    // also the shape that carries a constant argument —
                    // `self.inner.tag::<T>(5)` — which never had a local to name.
                    return Ok(Some(match type_args.is_empty() {
                        true => {
                            let mut carried = Vec::with_capacity(args.len().saturating_sub(1));
                            for arg in &args[1..] {
                                let from = whole_local(arg).ok_or_else(|| {
                                    "a call argument that is not a value read out of a local".to_owned()
                                })?;
                                carried.push(ctx.at(from)?);
                            }
                            busty_meta::BodyOp::BoundCall {
                                to,
                                self_local,
                                trait_path,
                                method: row.name.clone(),
                                self_ty,
                                autoref,
                                args: carried,
                                trait_args: trait_args.clone(),
                            }
                        }
                        false => {
                            let mut carried = Vec::with_capacity(args.len().saturating_sub(1));
                            for arg in &args[1..] {
                                carried.push(carried_operand(arg, ctx)?);
                            }
                            busty_meta::BodyOp::BoundCallTys {
                                to,
                                self_local,
                                trait_path,
                                method: row.name.clone(),
                                self_ty,
                                type_args,
                                autoref,
                                args: carried,
                                trait_args,
                            }
                        }
                    }));
                }
                ctx.named_methods.borrow_mut().push(row.def);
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
            let path = match ctx.res.body_path(ctx.store, template) {
                Some(path) => {
                    if path.contains('{') {
                        ctx.named_fns.borrow_mut().push(template);
                    }
                    path
                }
                None => match (ctx.name)(template) {
                    Some(path) => path,
                    None => {
                        return Err(format!(
                            "a call to `{}`, whose path this image does not publish",
                            ctx.store.def_name(template).unwrap_or("?")
                        ));
                    }
                },
            };
            let mut type_args = Vec::with_capacity(typed.len());
            for ty in typed {
                let Some(spelled) = ctx.spell(*ty) else {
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
            let Some(spelled) = ctx.spell(*ty) else {
                return Err(format!("a constant of type `{}` that the image cannot spell", ty.name()));
            };
            Ok(Some(busty_meta::BodyOp::Const { to: ctx.at(to.0)?, value: *value, ty: spelled }))
        }
        Rvalue::MakeStr(place) => {
            let (from, deref, field) = place_shape(place)?;
            Ok(Some(busty_meta::BodyOp::MakeStr { to: ctx.at(to.0)?, from: ctx.at(from)?, deref, field }))
        }
        Rvalue::StringView(place) => {
            let (from, deref, field) = place_shape(place)?;
            Ok(Some(busty_meta::BodyOp::StringView { to: ctx.at(to.0)?, from: ctx.at(from)?, deref, field }))
        }
        Rvalue::StrLit { index, .. } => {
            let Some(literal) = literals.get(*index as usize) else {
                return Err("a string literal the body does not carry".to_owned());
            };
            let text = String::from_utf8(literal.bytes.clone())
                .map_err(|_| "a string literal whose bytes are not text".to_owned())?;
            Ok(Some(busty_meta::BodyOp::StrLit { to: ctx.at(to.0)?, text }))
        }
        Rvalue::ConstLit { index } => {
            let Some((ty, data)) = consts.get(*index as usize) else {
                return Err("a promoted constant the body does not carry".to_owned());
            };
            let Some(ty) = ctx.spell(*ty) else {
                return Err(format!("a constant of `{}`, a type this image cannot spell", ty.name()));
            };
            Ok(Some(busty_meta::BodyOp::ConstLit { to: ctx.at(to.0)?, ty, data: carried_data(data)? }))
        }
        Rvalue::BytesLit { index, .. } => {
            let Some(literal) = literals.get(*index as usize) else {
                return Err("a byte literal the body does not carry".to_owned());
            };
            Ok(Some(busty_meta::BodyOp::BytesLit {
                to: ctx.at(to.0)?,
                hex: literal.bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
            }))
        }
        Rvalue::MakeDyn { value, .. } => {
            let ty = ctx.local_tys.get(to.0 as usize).copied().and_then(|ty| ctx.spell(ty));
            let Some(ty) = ty else { return Err("a trait-object coercion whose type this image cannot spell".to_owned()) };
            let from = whole_local(value).ok_or_else(|| "a trait-object coercion whose value is not a local".to_owned())?;
            Ok(Some(busty_meta::BodyOp::Cast {
                to: ctx.at(to.0)?,
                value: busty_meta::MetaOperand::Local(ctx.at(from)?),
                ty,
            }))
        }
        Rvalue::Call { callee: busty_mir::Callee::Intrinsic(intrinsic), args } => {
            let mut carried = Vec::with_capacity(args.len());
            for arg in args {
                carried.push(carried_operand(arg, ctx)?);
            }
            Ok(Some(busty_meta::BodyOp::IntrinsicCall {
                to: ctx.at(to.0)?,
                code: intrinsic.code(),
                args: carried,
            }))
        }
        Rvalue::Cast { value, to: ty } => {
            let Some(spelled) = ctx.spell(*ty) else {
                return Err(format!("a cast to a type this image cannot spell (`{}`)", ty.name()));
            };
            let value = carried_operand(value, ctx)?;
            Ok(Some(busty_meta::BodyOp::Cast { to: ctx.at(to.0)?, value, ty: spelled }))
        }
        Rvalue::AssocConst { trait_def, name, self_ty, ty } => {
            let Some(trait_path) = ctx
                .res
                .published_traits
                .get(trait_def)
                .cloned()
                .or_else(|| ctx.res.public_trait_path(ctx.store, *trait_def))
            else {
                return Err("an associated constant through a trait this image has no path for".to_owned());
            };
            let Some(spelled_self) = ctx.spell(*self_ty) else {
                return Err(format!("an associated constant of a type this image cannot spell (`{}`)", self_ty.name()));
            };
            let Some(spelled_ty) = ctx.spell(*ty) else {
                return Err(format!("an associated constant whose type `{}` this image cannot spell", ty.name()));
            };
            Ok(Some(busty_meta::BodyOp::AssocConst {
                to: ctx.at(to.0)?,
                trait_path,
                name: name.clone(),
                self_ty: spelled_self,
                ty: spelled_ty,
            }))
        }
        Rvalue::AssocFn { trait_def, name, self_ty, ty } => {
            let Some(trait_path) = ctx.res.published_traits.get(trait_def).cloned().or_else(|| ctx.res.public_trait_path(ctx.store, *trait_def)) else {
                return Err("an associated function through a trait this image has no path for".to_owned());
            };
            let Some(self_ty) = ctx.spell(*self_ty) else {
                return Err(format!("an associated function of a type this image cannot spell (`{}`)", self_ty.name()));
            };
            let Some(ty) = ctx.spell(*ty) else {
                return Err(format!("an associated function whose type `{}` this image cannot spell", ty.name()));
            };
            Ok(Some(busty_meta::BodyOp::AssocFn { to: ctx.at(to.0)?, trait_path, name: name.clone(), self_ty, ty }))
        }
        // `dest = ()`: the arm an `if` without an `else` falls through with, which
        // is what a bare `return` inside an arm leaves behind. The value owns
        // nothing, so it crosses as itself rather than as a dropped statement.
        Rvalue::Use(Operand::Unit) => Ok(Some(busty_meta::BodyOp::Unit { to: ctx.at(to.0)? })),
        // `flag = true` / `flag = false`: the local that says whether a binding
        // still holds its value. It is the same record an integer constant takes,
        // spelled with the type that tells a reader to write `true`/`false`.
        Rvalue::Use(Operand::Bool(value)) => Ok(Some(busty_meta::BodyOp::Const {
            to: ctx.at(to.0)?,
            value: i128::from(*value),
            ty: busty_meta::MetaTy::Bool,
        })),
        Rvalue::Use(Operand::FnAddr(def)) => {
            ctx.named_fns.borrow_mut().push(*def);
            let Some(path) = ctx.res.body_path(ctx.store, *def) else {
                return Err("a function address whose path the image cannot spell".to_owned());
            };
            Ok(Some(busty_meta::BodyOp::FnAddr { to: ctx.at(to.0)?, path }))
        }
        Rvalue::Use(operand) => {
            let from = whole_local(operand).ok_or_else(|| "an operand that is not a value read out of a local".to_owned())?;
            // An owning local's `Use(Copy)` is a move: the value changes hands, so
            // the source is given away rather than left as a second owner.
            let owning = ctx.local_tys.get(from as usize).is_some_and(|ty| !ctx.res.is_copy(ctx.store, *ty));
            Ok(Some(match owning {
                true => busty_meta::BodyOp::Move { to: ctx.at(to.0)?, from: ctx.at(from)? },
                false => busty_meta::BodyOp::Copy { to: ctx.at(to.0)?, from: ctx.at(from)? },
            }))
        }
        // The receiver borrow a bound call is handed: folded into that call, which
        // carries the local whose place it borrows instead of a reference this
        // format cannot spell.
        Rvalue::Borrow(place) if place.projections.is_empty() && ctx.folded.contains_key(&to.0) => Ok(None),
        // A borrow the body cannot fold into a call, because the place it names is
        // a **field** rather than the receiver itself: `local = &mut (*self).field`
        // is the body of `proc_macro2`'s `TokenStream::extend`. `MetaTy::Ref` cannot
        // spell a reference to a field, so the place crosses as the record.
        Rvalue::Deref(operand) => match operand {
            Operand::Copy(local) => Ok(Some(busty_meta::BodyOp::Deref { to: ctx.at(to.0)?, from: ctx.at(local.0)? })),
            _ => Err("a dereference of a value that is not a local".to_owned()),
        },
        Rvalue::Borrow(place) => match place_shape(place) {
            Ok((from, deref, field)) => {
                Ok(Some(busty_meta::BodyOp::Borrow { to: ctx.at(to.0)?, from: ctx.at(from)?, deref, field }))
            }
            Err(_) => {
                let mut parts = Vec::new();
                for projection in &place.projections {
                    match projection {
                        busty_mir::Projection::Deref => parts.push("d".to_owned()),
                        busty_mir::Projection::Field(index) => parts.push(format!("f{index}")),
                    }
                }
                Ok(Some(busty_meta::BodyOp::BorrowPath { to: ctx.at(to.0)?, from: ctx.at(place.local.0)?, place: parts.join(".") }))
            }
        },
        // `dest = (*from).field`: a value read out of a place, which is what a body
        // that returns a field the library keeps is made of.
        Rvalue::Read(place) => match place_shape(place) {
            Ok((from, deref, field)) => {
                Ok(Some(busty_meta::BodyOp::Read { to: ctx.at(to.0)?, from: ctx.at(from)?, deref, field }))
            }
            Err(_) => {
                let mut parts = Vec::new();
                for projection in &place.projections {
                    match projection {
                        busty_mir::Projection::Deref => parts.push("d".to_owned()),
                        busty_mir::Projection::Field(index) => parts.push(format!("f{index}")),
                    }
                }
                Ok(Some(busty_meta::BodyOp::ReadPath { to: ctx.at(to.0)?, from: ctx.at(place.local.0)?, place: parts.join(".") }))
            }
        },
        // `dest = discriminant((*from).field)`: the tag a `match` on an enum reads,
        // and its switch is on the local this writes. The place crosses in the
        // spelling `borrow` and `read` use.
        Rvalue::Discriminant(place) => {
            let (from, deref, field) = place_shape(place)?;
            Ok(Some(busty_meta::BodyOp::Disc { to: ctx.at(to.0)?, from: ctx.at(from)?, deref, field }))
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
                .or_else(|| ctx.res.public_trait_path(ctx.store, *trait_def))
            else {
                return Err("a bound call through a trait this image has no path for".to_owned());
            };
            let Some(spelled) = ctx.spell(*self_ty) else {
                return Err(format!(
                    "a bound call dispatched at a type this image cannot spell (`{}`)",
                    self_ty.name()
                ));
            };
            if method.receiver.is_none() {
                let mut carried_args = Vec::with_capacity(args.len());
                for arg in args {
                    carried_args.push(carried_operand(arg, ctx)?);
                }
                return Ok(Some(busty_meta::BodyOp::TraitAssocCall {
                    to: ctx.at(to.0)?,
                    trait_path,
                    method: method.name.clone(),
                    self_ty: spelled,
                    type_args: Vec::new(),
                    args: carried_args,
                }));
            }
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
                trait_args: Vec::new(),
            }))
        }
        // A call through a closure value the body holds in a local: the callee is
        // the row its local's type names, and every argument is a local the body
        // keeps.
        Rvalue::Call { callee: Callee::Closure(operand), args } => {
            let Operand::Copy(local) = operand else {
                return Err("a closure call whose callee is not a value read out of a local".to_owned());
            };
            match ctx.local_tys.get(local.0 as usize).copied() {
                Some(Ty::Closure(id)) if ctx.closures.contains_key(&id) => {}
                Some(Ty::Param(_)) => {}
                Some(Ty::Closure(_)) => return Err("a closure call the body does not declare".to_owned()),
                _ => return Err("a closure call whose callee local has no closure type".to_owned()),
            }
            let mut carried = Vec::with_capacity(args.len());
            for arg in args {
                carried.push(carried_operand(arg, ctx)?);
            }
            Ok(Some(busty_meta::BodyOp::ClosureCall { to: ctx.at(to.0)?, callee: ctx.at(local.0)?, args: carried }))
        }
        Rvalue::Call { callee: Callee::Ptr(operand), args } => {
            let callee = carried_operand(operand, ctx)?;
            let mut carried = Vec::with_capacity(args.len());
            for arg in args {
                carried.push(carried_operand(arg, ctx)?);
            }
            Ok(Some(busty_meta::BodyOp::FnPtrCall { to: ctx.at(to.0)?, callee, args: carried }))
        }
        // A closure value: the body's entry in its own `closures`. A capturing
        // closure is refused by name — its environment is a struct this format does
        // not carry yet — rather than carried with no environment at all.
        Rvalue::Closure { id, env } => {
            let Some(&at) = ctx.closures.get(id) else {
                return Err("a closure value the body does not declare".to_owned());
            };
            Ok(Some(match env {
                Some(local) => busty_meta::BodyOp::ClosureEnv { to: ctx.at(to.0)?, id: at, env: ctx.at(local.0)? },
                None => busty_meta::BodyOp::Closure { to: ctx.at(to.0)?, id: at },
            }))
        }
        Rvalue::StrToString(operand) => Ok(Some(busty_meta::BodyOp::StrToString {
            to: ctx.at(to.0)?,
            value: carried_operand(operand, ctx)?,
        })),
        Rvalue::SliceRange { base, start, end, inclusive } => {
            let mut parts = Vec::new();
            for projection in &base.projections {
                match projection {
                    busty_mir::Projection::Deref => parts.push("d".to_owned()),
                    busty_mir::Projection::Field(index) => parts.push(format!("f{index}")),
                }
            }
            Ok(Some(busty_meta::BodyOp::SliceRange {
                to: ctx.at(to.0)?,
                base: ctx.at(base.local.0)?,
                place: parts.join("."),
                start: carried_operand(start, ctx)?,
                end: carried_operand(end, ctx)?,
                inclusive: *inclusive,
            }))
        }
        Rvalue::MakeSlice { place, elem, len } => {
            let mut parts = Vec::new();
            for projection in &place.projections {
                match projection {
                    busty_mir::Projection::Deref => parts.push("d".to_owned()),
                    busty_mir::Projection::Field(at) => parts.push(format!("f{at}")),
                }
            }
            let Some(elem) = ctx.spell(elem.ty(ctx.store)) else {
                return Err(format!("a slice element `{}`, a type this image cannot spell", elem.ty(ctx.store).name()));
            };
            Ok(Some(busty_meta::BodyOp::MakeSlice { to: ctx.at(to.0)?, base: ctx.at(place.local.0)?, place: parts.join("."), elem, len: *len }))
        }
        Rvalue::ArrayLiteral(items) => {
            let mut operands = Vec::with_capacity(items.len());
            for item in items {
                operands.push(carried_operand(item, ctx)?);
            }
            Ok(Some(busty_meta::BodyOp::ArrayLit { to: ctx.at(to.0)?, items: operands }))
        }
        Rvalue::ElementRef { base, index } => {
            let mut parts = Vec::new();
            for projection in &base.projections {
                match projection {
                    busty_mir::Projection::Deref => parts.push("d".to_owned()),
                    busty_mir::Projection::Field(at) => parts.push(format!("f{at}")),
                }
            }
            Ok(Some(busty_meta::BodyOp::ElementRef {
                to: ctx.at(to.0)?,
                base: ctx.at(base.local.0)?,
                place: parts.join("."),
                index: carried_operand(index, ctx)?,
            }))
        }
        Rvalue::IntMethod { op, value, arg, arg2 } => Ok(Some(busty_meta::BodyOp::IntMethod {
            to: ctx.at(to.0)?,
            op: op.name().to_owned(),
            value: carried_operand(value, ctx)?,
            arg: match arg {
                Some(arg) => Some(carried_operand(arg, ctx)?),
                None => None,
            },
            arg2: match arg2 {
                Some(arg2) => Some(carried_operand(arg2, ctx)?),
                None => None,
            },
        })),
        Rvalue::Unary(op, value) => Ok(Some(busty_meta::BodyOp::Unary {
            to: ctx.at(to.0)?,
            op: op.symbol().to_owned(),
            value: carried_operand(value, ctx)?,
        })),
        Rvalue::OptionSome(operand) => Ok(Some(busty_meta::BodyOp::OptionSome {
            to: ctx.at(to.0)?,
            value: carried_operand(operand, ctx)?,
        })),
        Rvalue::Heap(operand) => Ok(Some(busty_meta::BodyOp::Heap {
            to: ctx.at(to.0)?,
            value: carried_operand(operand, ctx)?,
        })),
        Rvalue::OptionNone { elem } => {
            let Some(spelled) = ctx.spell(elem.ty(ctx.store)) else {
                return Err("an option whose element type the image cannot spell".to_owned());
            };
            Ok(Some(busty_meta::BodyOp::OptionNone { to: ctx.at(to.0)?, elem: spelled }))
        }
        Rvalue::OptionTag { value, negated } => {
            let (from, deref, field) = place_shape(value)?;
            Ok(Some(busty_meta::BodyOp::OptionTag { to: ctx.at(to.0)?, from: ctx.at(from)?, deref, field, negated: *negated }))
        }
        Rvalue::OptionPayload(place) => {
            let (from, deref, field) = place_shape(place)?;
            Ok(Some(busty_meta::BodyOp::OptionPayload { to: ctx.at(to.0)?, from: ctx.at(from)?, deref, field }))
        }
        Rvalue::OptionAsRef(place) => {
            let (from, deref, field) = place_shape(place)?;
            Ok(Some(busty_meta::BodyOp::OptionAsRef { to: ctx.at(to.0)?, from: ctx.at(from)?, deref, field }))
        }
        Rvalue::Len(place) => {
            let (from, deref, field) = place_shape(place)?;
            Ok(Some(busty_meta::BodyOp::Len { to: ctx.at(to.0)?, from: ctx.at(from)?, deref, field }))
        }
        Rvalue::BTreeWalkNew { map } => {
            let (from, deref, field) = place_shape(map)?;
            Ok(Some(busty_meta::BodyOp::BTreeWalkNew { to: ctx.at(to.0)?, from: ctx.at(from)?, deref, field }))
        }
        Rvalue::Index { base, index } => {
            let (base_local, deref, field) = place_shape(base)?;
            Ok(Some(busty_meta::BodyOp::Index {
                to: ctx.at(to.0)?,
                base: ctx.at(base_local)?,
                deref,
                field,
                index: carried_operand(index, ctx)?,
            }))
        }
        Rvalue::Aggregate { variant, fields } => {
            let Some(ty) = ctx.local_tys.get(to.0 as usize).copied() else {
                return Err("an aggregate whose destination local has no type".to_owned());
            };
            let Some(ty) = ctx.spell(ty) else {
                return Err(format!("an aggregate of `{}`, a type this image cannot spell", ty.name()));
            };
            let mut carried = Vec::with_capacity(fields.len());
            for field in fields {
                carried.push(carried_operand(field, ctx)?);
            }
            Ok(Some(busty_meta::BodyOp::Aggregate { to: ctx.at(to.0)?, ty, variant: *variant, fields: carried }))
        }
        // An operator over two operands — the condition of nearly every `if` a body
        // writes. A division is left out: it carries a run-time *check*, and the
        // place a check reports is not what this format carries (it carries the
        // place of an explicit `panic!`). A frame printing nothing is a divergence
        // this format would rather refuse than print.
        Rvalue::Binary(op, left, right) => {
            if matches!(op, BinOp::Div | BinOp::Rem)
                && !matches!(right, Operand::Int(value, _) if *value != 0)
            {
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
        Rvalue::IntMethod { op, value, arg, arg2 } => {
            let spelling = match op {
                busty_typeck::IntMethod::CheckedAdd => "checked_add",
                other => return Err(format!("an integer method `{other:?}` across a crate boundary")),
            };
            let value = carried_operand(value, ctx)?;
            let mut option = |item: &Option<Operand>| -> Result<Option<busty_meta::MetaOperand>, String> {
                match item {
                    Some(operand) => carried_operand(operand, ctx).map(Some),
                    None => Ok(None),
                }
            };
            let arg = option(arg)?;
            let arg2 = option(arg2)?;
            Ok(Some(busty_meta::BodyOp::IntMethod { to: ctx.at(to.0)?, op: spelling.to_owned(), value, arg, arg2 }))
        }
        // `panic!(<message>)`: the message is the body's own literal and the place
        // is what the declaring crate's driver resolved for this statement. A
        // dependent cannot invent either, so both cross.
        Rvalue::Call { callee: Callee::PanicFrame, args } if args.is_empty() => {
            Ok(Some(busty_meta::BodyOp::PanicFrame { to: ctx.at(to.0)? }))
        }
        Rvalue::Call { callee: Callee::PanicNote, args } if args.is_empty() => {
            Ok(Some(busty_meta::BodyOp::PanicNote { to: ctx.at(to.0)? }))
        }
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
        Rvalue::ArrayRepeat { value, len } => {
            if *len > 64 {
                return Err("an array repeat with more than 64 elements is not carried across a crate boundary".to_owned());
            }
            let item = carried_operand(value, ctx)?;
            Ok(Some(busty_meta::BodyOp::ArrayLit { to: ctx.at(to.0)?, items: vec![item; *len as usize] }))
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
        Operand::Unit => Ok(busty_meta::MetaOperand::Unit),
        Operand::Int(value, ty) => {
            let Some(spelled) = ctx.spell(*ty) else {
                return Err(format!("an operand of type `{}` that the image cannot spell", ty.name()));
            };
            Ok(busty_meta::MetaOperand::Int { value: *value, ty: spelled })
        }
        Operand::Bool(value) => Ok(busty_meta::MetaOperand::Int { value: i128::from(*value), ty: busty_meta::MetaTy::Bool }),
        Operand::FnAddr(def) => {
            ctx.named_fns.borrow_mut().push(*def);
            let Some(path) = ctx.res.body_path(ctx.store, *def) else {
                return Err("a function address whose path the image cannot spell".to_owned());
            };
            Ok(busty_meta::MetaOperand::FnAddr(path))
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

fn carried_data(data: &busty_store::ConstData) -> Result<busty_meta::MetaData, String> {
    use busty_meta::MetaData;
    Ok(match data {
        busty_store::ConstData::Int(value, ty) => MetaData::Int(ty.name().to_owned(), *value),
        busty_store::ConstData::Bool(value) => MetaData::Bool(*value),
        busty_store::ConstData::Char(value) => MetaData::Char(*value),
        busty_store::ConstData::Unit => MetaData::Unit,
        busty_store::ConstData::Float(value) => MetaData::Float(*value),
        busty_store::ConstData::Bytes(bytes) => MetaData::Bytes(bytes.clone()),
        busty_store::ConstData::Agg(items) => MetaData::Agg(items.iter().map(carried_data).collect::<Result<Vec<_>, _>>()?),
        busty_store::ConstData::Variant(index, items) => {
            MetaData::Variant(*index, items.iter().map(carried_data).collect::<Result<Vec<_>, _>>()?)
        }
        busty_store::ConstData::Repeat(value, len) => MetaData::Repeat(Box::new(carried_data(value)?), *len),
        busty_store::ConstData::Option(Some(value)) => MetaData::Option(Some(Box::new(carried_data(value)?))),
        busty_store::ConstData::Option(None) => MetaData::Option(None),
        busty_store::ConstData::FnAddr(_) => {
            return Err("a static holding a function address".to_owned());
        }
    })
}

/// One body as the side file spells it, or the reason it cannot.
///
/// The whole body has to fit the vocabulary to be carried, and the check is made
/// here rather than at the reader so the *declaring* crate decides: a dependent
/// never meets a body it cannot run, only an item that was withheld.
pub fn encode_body<'a>(
    mir: &busty_mir::MirBody,
    path: &str,
    name: &impl Fn(DefId) -> Option<String>,
    type_name: &dyn Fn(DefId) -> Option<String>,
    store: &Store,
    res: &busty_resolve::Resolution,
    closure_mir: &dyn Fn(u32) -> Option<&'a busty_mir::MirBody>,
    assoc_locals: &[bool],
    named_fns: &std::cell::RefCell<Vec<DefId>>,
    named_methods: &std::cell::RefCell<Vec<DefId>>,
) -> Result<CarriedBody, String> {
    let mut next_closure = 0u32;
    encode_body_at(mir, path, name, type_name, store, res, closure_mir, &mut next_closure, false, assoc_locals, None, named_fns, named_methods)
}

/// One body or one closure's own body, with the flat closure numbering it hands
/// the following bodies: this body's closures take the next entries in use order,
/// and each closure's own closures follow it.
fn encode_body_at<'a>(
    mir: &busty_mir::MirBody,
    path: &str,
    name: &impl Fn(DefId) -> Option<String>,
    type_name: &dyn Fn(DefId) -> Option<String>,
    store: &Store,
    res: &busty_resolve::Resolution,
    closure_mir: &dyn Fn(u32) -> Option<&'a busty_mir::MirBody>,
    next_closure: &mut u32,
    nested: bool,
    assoc_locals: &[bool],
    own_env: Option<DefId>,
    named_fns: &std::cell::RefCell<Vec<DefId>>,
    named_methods: &std::cell::RefCell<Vec<DefId>>,
) -> Result<CarriedBody, String> {
    if path.contains("push_value") || path.contains("push_punct") {
    }
    if mir.params == 0 && !nested && res.params(mir.owner).is_empty() {
        return Err("a body with no parameters, which is a concrete function this build emits as an object".to_owned());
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
    // Every closure this body builds, in the order its values are created and
    // across the type table, holds the next flat entries. Its own body is carried
    // as a body in its own right, with the numbering continuing inside it.
    let mut used: Vec<u32> = Vec::new();
    for ty in &mir.locals {
        if let Ty::Closure(id) = *ty {
            if !used.contains(&id) {
                used.push(id);
            }
        }
    }
    for block in &mir.blocks {
        for statement in &block.statements {
            if let Statement::Assign(_, Rvalue::Closure { id, .. }) = statement {
                if !used.contains(id) {
                    used.push(*id);
                }
            }
        }
    }
    let base = *next_closure;
    let mut closure_index: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    for (at, id) in used.iter().enumerate() {
        closure_index.insert(*id, base + at as u32);
    }
    *next_closure += used.len() as u32;
    let ctx = Encoding { folded: &folded, remap: &remap, name, type_name, store, res, closures: &closure_index, local_tys: &mir.locals, own_env, named_fns, named_methods };
    let mut closures = Vec::with_capacity(used.len());
    for (at, id) in used.iter().enumerate() {
        let Some(row) = store.closures.get(*id as usize).cloned() else {
            return Err("a closure value with no body in this crate".to_owned());
        };
        let kind = match row.kind {
            busty_store::CallKind::Fn => "Fn",
            busty_store::CallKind::FnMut => "FnMut",
            busty_store::CallKind::FnOnce => "FnOnce",
        };
        let mut captures = Vec::with_capacity(row.captures.len());
        for capture in &row.captures {
            let Some(ty) = ctx.spell(capture.ty) else {
                return Err(format!("a closure capture of `{}`, a type this image cannot spell", capture.ty.name()));
            };
            captures.push(busty_meta::CarriedCapture { ty, by_ref: capture.by_ref, mutable: capture.mutable });
        }
        let Some(mir) = closure_mir(*id) else {
            return Err("a closure whose shim body this crate does not hold".to_owned());
        };
        let body = encode_body_at(mir, &format!("{path}#closure{at}"), name, type_name, store, res, closure_mir, next_closure, true, &[], Some(row.env), named_fns, named_methods)?;
        closures.push(busty_meta::CarriedClosure { kind: kind.to_owned(), captures, body });
    }
    let mut globals = Vec::with_capacity(mir.globals.len());
    for (local, row) in &mir.globals {
        let Some(mapped) = remap.get(local.0 as usize).copied().flatten() else {
            return Err("a static local the body does not keep".to_owned());
        };
        let Some(global) = store.globals.get(*row as usize) else {
            return Err("a static whose storage row this store does not hold".to_owned());
        };
        globals.push(busty_meta::CarriedGlobal { local: mapped, data: carried_data(&global.value)? });
    }
    let mut locals = Vec::with_capacity(kept as usize);
    for (at, ty) in mir.locals.iter().enumerate() {
        if remap[at].is_none() {
            continue;
        }
        let assoc_allowed = !matches!(ty, Ty::Assoc(_)) || nested || assoc_locals.get(at).copied().unwrap_or(false);
        let Some(spelled) = ctx.spell(*ty).filter(|_| assoc_allowed) else {
            let extra = match ty {
                Ty::Assoc(id) => format!(" row={:?} base_spell={:?}", ctx.res.projection_row(*id), ctx.res.projection_row(*id).map(|r| ctx.spell(r.self_ty))),
                _ => String::new(),
            };
            return Err(format!(
                "a local whose type the image cannot spell (`{}`: a tuple, a `Box`, an associated type, a reference to a parameter or a type only the library can name) {:?}{}",
                ty.name(), ty, extra
            ));
        };
        locals.push(spelled);
    }
    let Some(ret) = ctx.spell(mir.ret) else {
        return Err("a return type the image cannot spell".to_owned());
    };
    if mir.blocks.is_empty() {
        return Err("a body with no blocks".to_owned());
    }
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
            if let Some(op) = encode_statement(statement, &ctx, site, &mir.literals, &mir.consts)? {
                if let busty_meta::BodyOp::Panic { .. } = op {
                    if let Statement::Assign(_, Rvalue::Call { callee: Callee::Panic(index), .. }) = statement {
                        carried_literals.insert(*index);
                    }
                }
                if let busty_meta::BodyOp::StrLit { .. } = op {
                    if let Statement::Assign(_, Rvalue::StrLit { index, .. }) = statement {
                        carried_literals.insert(*index);
                    }
                }
                if let busty_meta::BodyOp::BytesLit { .. } = op {
                    if let Statement::Assign(_, Rvalue::BytesLit { index, .. }) = statement {
                        carried_literals.insert(*index);
                    }
                }
                ops.push(op);
            }
        }
        let term = match &block.terminator {
            Some(Terminator::Return(None)) => busty_meta::BodyTerm::Return(None),
            Some(Terminator::Return(Some(operand))) => match operand {
                Operand::Unit => busty_meta::BodyTerm::Return(None),
                Operand::Copy(from) => busty_meta::BodyTerm::Return(Some(busty_meta::BodyOp::Copy { to: 0, from: ctx.at(from.0)? })),
                // `return 7`: the value is a constant, and it keeps its type for the
                // reason a call's argument does — the reader must not default it.
                Operand::Int(value, ty) => {
                    let Some(spelled) = ctx.spell(*ty) else {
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
    // What a panic unwinding through this frame releases, in the declaring crate's
    // own order. Each row is a local of this body, remapped like every other
    // index, and the flag and cursor are locals of it too — the same ones the
    // carried statements write, so a dependent's frame skips a value the body
    // already gave away exactly where this crate's own frame does.
    let mut releases = Vec::with_capacity(mir.unwind.len());
    for entry in &mir.unwind {
        releases.push(busty_meta::CarriedRelease {
            local: ctx.at(entry.local.0)?,
            flag: match entry.flag {
                Some(flag) => Some(ctx.at(flag.0)?),
                None => None,
            },
            from: match entry.from {
                Some(from) => Some(ctx.at(from.0)?),
                None => None,
            },
        });
    }
    Ok(CarriedBody { path: path.to_owned(), params: mir.params, ret, locals, blocks, releases, closures, globals })
}

/// The table a carried body's trait-object coercion names once the instantiation
/// has settled the concrete pointee: the same flattening the checker's own
/// unsizing builds, with each trait method resolved to the impl the type answers.
fn transparent_vtable_inner(store: &mut Store, res: &mut busty_resolve::Resolution, mut ty: Ty) -> Ty {
    loop {
        let Some((def, args)) = res.decompose(ty) else { return ty };
        let transparent = res.adt(def).is_some_and(|adt| adt.transparent);
        if args.len() == 1
            && (matches!(res.builtin_kind(def), Some((busty_store::BuiltinKind::ManuallyDrop, _))) || res.adt_name(def) == Some("ManuallyDrop"))
        {
            ty = args[0];
            continue;
        }
        let (field_ty, transparent) = match res.adt(def).and_then(|adt| {
            adt.sole_variant()
                .and_then(|variant| (variant.fields.len() == 1).then(|| (variant.fields[0].ty, adt.transparent)))
        }) {
            Some(found) => found,
            None => return ty,
        };
        let next = res.subst_shape(store, field_ty, &args);
        if next == ty {
            return ty;
        }
        // A private transparent wrapper's field type is withheld as an opaque
        // placeholder in the dependency image (`NoDrop<T>`'s field is opaque),
        // so the wrapper's one type argument is the inner type it names.
        let opaque_next = res
            .decompose(next)
            .is_some_and(|(inner, _)| store.def_name(inner).is_some_and(|name| name.starts_with("__busty_opaque_")));
        if transparent && args.len() == 1 && opaque_next {
            ty = args[0];
            continue;
        }
        let wraps_manually_drop = match res.decompose(next) {
            Some((inner_def, inner_args)) if inner_args.len() == 1 => {
                matches!(res.builtin_kind(inner_def), Some((busty_store::BuiltinKind::ManuallyDrop, _))) || res.adt_name(inner_def) == Some("ManuallyDrop")
            }
            _ => false,
        };
        if !transparent && !wraps_manually_drop {
            return ty;
        }
        ty = next;
    }
}

fn build_vtable_for(
    store: &mut Store,
    res: &mut busty_resolve::Resolution,
    trait_def: DefId,
    dyn_args: u32,
    concrete: Ty,
) -> Result<u32, String> {
    if matches!(concrete, Ty::Param(_) | Ty::ParamRef { .. } | Ty::GenVar(_) | Ty::GenRef { .. }) {
        return Err("a trait object over an open type has no table".to_owned());
    }
    // A transparent wrapper around the implementing type (`syn`'s `NoDrop<T>`
    // around its private iterator) is not the vtable's concrete type; the type it
    // wraps is what carries the trait methods.
    let mut concrete = concrete;
    while let Some((template, args)) = res.decompose(concrete) {
        if args.len() == 1 && matches!(res.adt_name(template), Some("NoDrop" | "ManuallyDrop")) {
            concrete = args[0];
        } else {
            break;
        }
    }
    let mut methods = Vec::new();
    for (declaring, index) in res.vtable_methods(trait_def) {
        let Some(method) = res.trait_method(declaring, index).cloned() else { continue };
        let want = res.dyn_trait_args_for(store, trait_def, dyn_args, declaring).unwrap_or_default();
        let Some((method_def, inst)) = res.impl_method_args_at(store, concrete, declaring, Some(&want), &method.name) else {
            return Err("a trait object's method has no impl at this instantiation".to_owned());
        };
        let args: Vec<Ty> = inst.iter().copied().collect();
        let method_def = res
            .instantiate(store, method_def, &args)
            .ok_or_else(|| "a table method cannot be instantiated".to_owned())?;
        methods.push(method_def);
    }
    Ok(store.intern_vtable(busty_store::VTableRow { trait_def, concrete, methods }))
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
) -> Result<(busty_mir::MirBody, Vec<(DefId, busty_mir::MirBody)>), String> {
    if imported.closures.is_empty() {
        let mir = instantiate_body(store, res, imported, args, owner, &[])?;
        return Ok((mir, Vec::new()));
    }
    // One shim def, one row and one body per closure: every closure a body builds
    // is a function of its own, and the symbol its value carries is the one this
    // crate emits under the instance that built it.
    let mut shims: Vec<DefId> = Vec::with_capacity(imported.closures.len());
    let mut map: Vec<u32> = Vec::with_capacity(imported.closures.len());
    for (at, closure) in imported.closures.iter().enumerate() {
        let name = format!("{{closure#{at}@dep}}");
        let interned = store.intern_str(&name);
        let shim = store.add_def(busty_store::DefRow {
            file: busty_span::FileId::DUMMY,
            span_lo: 0,
            name: interned,
            kind: busty_store::def_kind::FN,
            sig: 0,
            parent: owner,
        });
        shims.push(shim);
        let env = match closure.env {
            None => 0,
            Some(env_inst) => {
                let Some(Ty::Adt(def)) = res.subst_ty(store, Ty::Adt(env_inst), args) else {
                    return Err("a closure environment does not settle at this instantiation".to_owned());
                };
                def
            }
        };
        let captures = match env == 0 {
            true => Vec::new(),
            false => vec![busty_store::Capture { ty: Ty::Unit, by_ref: false, mutable: false }],
        };
        let row = store.add_closure(busty_store::ClosureRow {
            shim,
            env,
            sig: busty_store::FnSig { params: Vec::new(), ret: Ty::Unit, unsafety: false },
            kind: closure.kind,
            captures,
            name,
        });
        map.push(row);
    }
    for (at, closure) in imported.closures.iter().enumerate() {
        let mut params = Vec::new();
        for ty in closure.body.locals.iter().take(closure.body.params as usize) {
            let Some(ty) = subst_with_closures(res, store, *ty, args, &map) else {
                return Err(format!("a closure parameter's type `{}` does not settle at this instantiation", ty.name()));
            };
            params.push(ty);
        }
        let Some(ret) = subst_with_closures(res, store, closure.body.ret, args, &map) else {
            return Err("a closure's return type does not settle at this instantiation".to_owned());
        };
        // A captured closure's shim takes the environment pointer first; the
        // `ClosureRow::sig` a call through the closure value reads is the user's
        // parameters alone, while the shim def keeps the environment slot.
        let call_params = if closure.env.is_none() { params.clone() } else { params[1..].to_vec() };
        store.closures[map[at] as usize].sig = busty_store::FnSig { params: call_params, ret, unsafety: false };
        res.sigs.push(shims[at], busty_store::FnSig { params, ret, unsafety: false });
    }
    let main = instantiate_body(store, res, imported, args, owner, &map)?;
    let mut emitted = Vec::with_capacity(shims.len());
    for (at, closure) in imported.closures.iter().enumerate() {
        let mir = instantiate_body(store, res, &closure.body, args, shims[at], &map)?;
        emitted.push((shims[at], mir));
    }
    Ok((main, emitted))
}

/// The element of the `core::slice::Iter<T>` a `&Vec<T>` value converts to, when
/// that is the pair of types the body has to bridge. `None` for every other pair.
fn slice_iter_bridge(
    res: &busty_resolve::Resolution,
    store: &Store,
    actual: Ty,
    want: Ty,
) -> Option<busty_store::ElemTy> {
    let def = res.builtins.slice_iter?;
    let (template, args) = res.decompose(want)?;
    if template != def || args.len() != 1 {
        return None;
    }
    let Ty::RefTo { pointee, mutable: false } = actual else { return None };
    let Ty::Vec { elem } = store.pointee_of(pointee)? else { return None };
    Some(elem)
}

/// Build the slice cursor over the buffer `at` borrows, into `dest` (or a fresh
/// local of `want`'s type when none is named), and answer the local it wrote.
fn emit_slice_iter_bridge(
    locals: &mut Vec<Ty>,
    statements: &mut Vec<Statement>,
    at: u32,
    elem: busty_store::ElemTy,
    want: Ty,
    dest: Option<u32>,
) -> u32 {
    let place = |local| busty_mir::Place { local: Local(local), projections: Vec::new() };
    let header = locals.len() as u32;
    locals.push(Ty::Vec { elem });
    statements.push(Statement::Assign(Local(header), Rvalue::Deref(Operand::Copy(Local(at)))));
    let view = locals.len() as u32;
    locals.push(Ty::Slice { elem, mutable: false, raw: false });
    statements.push(Statement::Assign(
        Local(view),
        Rvalue::MakeSlice { place: place(header), elem, len: 0 },
    ));
    let at_local = locals.len() as u32;
    locals.push(Ty::Int(busty_store::IntTy::Usize));
    statements.push(Statement::Assign(
        Local(at_local),
        Rvalue::Use(Operand::Int(0, Ty::Int(busty_store::IntTy::Usize))),
    ));
    let end_local = locals.len() as u32;
    locals.push(Ty::Int(busty_store::IntTy::Usize));
    statements.push(Statement::Assign(Local(end_local), Rvalue::Len(place(header))));
    let dest = dest.unwrap_or_else(|| {
        let fresh = locals.len() as u32;
        locals.push(want);
        fresh
    });
    statements.push(Statement::Assign(
        Local(dest),
        Rvalue::Aggregate {
            variant: None,
            fields: vec![Operand::Copy(Local(view)), Operand::Copy(Local(at_local)), Operand::Copy(Local(end_local))],
        },
    ));
    dest
}

/// A type substituted at this instantiation, with a closure entry moved from the
/// side file's flat numbering to the row this instantiation minted for it.
fn subst_with_closures(
    res: &mut busty_resolve::Resolution,
    store: &mut Store,
    ty: Ty,
    args: &[Ty],
    closure_map: &[u32],
) -> Option<Ty> {
    let ty = res.subst_ty(store, ty, args)?;
    let ty = settle_closed_app(res, store, ty);
    if let Ty::Assoc(id) = ty {
        if let Some(row) = res.projection_row(id) {
            if store.get_str(row.name) == Some("IntoIter") && matches!(row.self_ty, Ty::Vec { .. }) {
                return Some(row.self_ty);
            }
        }
    }
    Some(match ty {
        Ty::Closure(at) => match closure_map.get(at as usize) {
            Some(row) => Ty::Closure(*row),
            None => ty,
        },
        _ => ty,
    })
}

/// An application whose arguments are all concrete names the instantiation its
/// template builds; codegen has no open `App`/`AppRef` to emit, so settle it to
/// the `Adt`/`Ref` clone. An argument still open leaves the application as it is.
fn settle_closed_app(res: &mut busty_resolve::Resolution, store: &mut Store, ty: Ty) -> Ty {
    match ty {
        Ty::App(_) => {
            let Some((def, args)) = res.decompose(ty) else { return ty };
            if !args.iter().all(|arg| res.is_closed(*arg)) {
                return ty;
            }
            res.instantiate(store, def, &args).map(Ty::Adt).unwrap_or(ty)
        }
        Ty::AppRef { app, mutable } => {
            let Some((def, args)) = res.decompose(Ty::App(app)) else { return ty };
            if !args.iter().all(|arg| res.is_closed(*arg)) {
                return ty;
            }
            match res.instantiate(store, def, &args) {
                Some(clone) => Ty::Ref { def: clone, mutable },
                None => ty,
            }
        }
        Ty::Tuple(index) => {
            let Some(elements) = store.tuple_of(index).map(<[Ty]>::to_vec) else { return ty };
            let mut settled = Vec::with_capacity(elements.len());
            let mut changed = false;
            for element in elements {
                let new = settle_closed_app(res, store, element);
                changed |= new != element;
                settled.push(new);
            }
            match changed {
                true => Ty::Tuple(store.intern_tuple(&settled)),
                false => ty,
            }
        }
        other => other,
    }
}

fn instantiate_body(
    store: &mut Store,
    res: &mut busty_resolve::Resolution,
    imported: &ImportedBody,
    args: &[Ty],
    owner: DefId,
    closure_map: &[u32],
) -> Result<busty_mir::MirBody, String> {
    let mut locals = Vec::with_capacity(imported.locals.len());
    for ty in &imported.locals {
        let Some(ty) = subst_with_closures(res, store, *ty, args, closure_map) else {
            return Err(format!("a local's type `{}` does not settle at this instantiation", ty.name()));
        };
        locals.push(ty);
    }
    let Some(ret) = subst_with_closures(res, store, imported.ret, args, closure_map) else {
        return Err(format!("its return type `{}` does not settle at this instantiation", imported.ret.name()));
    };
    // Every owning local has to end somewhere, and there are exactly three places.
    // A value may **leave** this frame — the one local every return hands back, or a
    // local this frame gives to something else on every path out, which then holds
    // nothing and needs no release. Or it may be **released in the body**: the
    // carried statements free it where the library frees it, and the release rows
    // free it on the unwind path too. The third case is what a body holding a
    // `String` needs and what this format could not say at all — a local this frame
    // ends owning was refused by name, because a carried body that leaked the
    // library's buffer would be a wrong answer where rustc runs.
    //
    // The three are asked in that order and never in place of one another: a local
    // that is released is not thereby "handed on" (a body may release one on one
    // path and hand it on another — the release's flag, carried as a local, is what
    // tells the two apart at run time), and a local the record says nothing about is
    // still refused.
    //
    // The second case is asked as the one question it is — could this frame still be
    // holding the value when it returns — rather than as "did every path give it
    // away", because the two differ for a **lowering temporary**: `if flag {
    // sink(owned) }` builds one on the path that took the call and never on the
    // other, so it was given away on the only path it was live on and was never the
    // frame's to release. The answer is exact, and a local it does not clear is
    // refused.
    let leaving = returned_local(imported);
    let released: std::collections::HashSet<u32> = imported.releases.iter().map(|release| release.local).collect();
    let held = possibly_held_at_exit(imported, store, res, &locals);
    for (at, ty) in locals.iter().enumerate() {
        let ends_here = Some(at as u32) == leaving
            || released.contains(&(at as u32))
            || !held.get(at).copied().unwrap_or(true);
        if ends_here {
            continue;
        }
        let template = res.instantiation_of(owner).unwrap_or(owner);
        let self_is_open = res.provided_bodies.contains_key(&template)
            || res
                .method_by_def(template)
                .is_some_and(|row| matches!(row.self_ty, Ty::Param(_) | Ty::ParamRef { .. }));
        if may_own(store, res, *ty)
            && !(self_is_open
                && matches!(imported.locals[at], Ty::Param(0) | Ty::ParamRef { index: 0, .. }))
        {
            return Err(format!("a value of type `{}` is left behind that this build cannot release across a crate boundary", ty.name()));
        }
    }
    let args_types = args;
    let mut literals: Vec<busty_mir::Literal> = Vec::new();
    let mut consts: Vec<(Ty, busty_store::ConstData)> = Vec::new();
    let mut panics: Vec<busty_mir::PanicSite> = Vec::new();
    let mut blocks: Vec<busty_mir::BasicBlock> = Vec::with_capacity(imported.blocks.len());
    for (block_at, carried) in imported.blocks.iter().enumerate() {
    let mut block = busty_mir::BasicBlock::default();
    for op in &carried.ops {
        match op {
            busty_resolve::ImportedOp::AssocConst { to, trait_def, name, self_ty, ty } => {
                let Some(self_ty) = subst_with_closures(res, store, *self_ty, args_types, closure_map) else {
                    return Err(format!("an associated constant's type `{}` does not settle at this instantiation", self_ty.name()));
                };
                let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                    return Err(format!("an associated constant's value type `{}` does not settle at this instantiation", ty.name()));
                };
                let found = res.const_in_trait(store, self_ty, *trait_def, name);
                let constant = match found.as_slice() {
                    [one] => *one,
                    _ => return Err(format!("an associated constant `{name}` has no single impl for `{}` at this instantiation", self_ty.name())),
                };
                let operand = match &constant.init {
                    busty_resolve::ConstInit::Scalar(busty_resolve::ConstVal::Int(value)) => Operand::Int(*value, ty),
                    busty_resolve::ConstInit::Scalar(busty_resolve::ConstVal::Bool(value)) => Operand::Bool(*value),
                    busty_resolve::ConstInit::Scalar(busty_resolve::ConstVal::Float(value)) => Operand::Float(*value, ty),
                    _ => return Err(format!("an associated constant `{name}` whose value this build does not carry")),
                };
                block.statements.push(Statement::Assign(Local(*to), Rvalue::Use(operand)));
            }
            busty_resolve::ImportedOp::AssocFn { to, trait_def, name, self_ty, ty } => {
                let Some(self_ty) = subst_with_closures(res, store, *self_ty, args_types, closure_map) else {
                    return Err(format!("an associated function's type `{}` does not settle at this instantiation", self_ty.name()));
                };
                let Some(_ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                    return Err(format!("an associated function's type `{}` does not settle at this instantiation", ty.name()));
                };
                let Some((callee, inst)) = res.impl_method_in_exact(store, self_ty, *trait_def, name) else {
                    return Err(format!("an associated function `{name}` has no impl for `{}` at this instantiation", self_ty.name()));
                };
                let callee = if inst.is_empty() { callee } else { res.instantiate(store, callee, &inst).unwrap_or(callee) };
                block.statements.push(Statement::Assign(Local(*to), Rvalue::Use(Operand::FnAddr(callee))));
            }
            busty_resolve::ImportedOp::FnAddr { to, def } => {
                block.statements.push(Statement::Assign(Local(*to), Rvalue::Use(Operand::FnAddr(*def))));
            }
            busty_resolve::ImportedOp::FnPtrCall { to, callee, args } => {
                let mut operands = Vec::with_capacity(args.len());
                let callee = match callee {
                    busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                    busty_resolve::ImportedOperand::Int { value, ty } => {
                        let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                            return Err(format!("a function pointer's type `{}` does not settle", ty.name()));
                        };
                        Operand::Int(*value, ty)
                    }
                    busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                    busty_resolve::ImportedOperand::Unit => Operand::Unit,
                };
                for arg in args {
                    operands.push(match arg {
                        busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                        busty_resolve::ImportedOperand::Int { value, ty } => {
                            let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                                return Err(format!("a function pointer argument's type `{}` does not settle", ty.name()));
                            };
                            Operand::Int(*value, ty)
                        }
                        busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                        busty_resolve::ImportedOperand::Unit => Operand::Unit,
                    });
                }
                block.statements.push(Statement::Assign(Local(*to), Rvalue::Call { callee: busty_mir::Callee::Ptr(callee), args: operands }));
            }
            busty_resolve::ImportedOp::MakeStr { to, from, deref, field } => {
                block.statements.push(Statement::Assign(Local(*to), Rvalue::MakeStr(carried_place(*from, *deref, *field))));
            }
            busty_resolve::ImportedOp::StrLit { to, text } => {
                let index = literals.len() as u32;
                let len = text.len() as u64;
                literals.push(busty_mir::Literal::text(text));
                block.statements.push(Statement::Assign(Local(*to), Rvalue::StrLit { index, len }));
            }
            busty_resolve::ImportedOp::ConstLit { to, ty, data } => {
                let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                    return Err(format!("a constant's type `{}` does not settle at this instantiation", ty.name()));
                };
                let index = consts.len() as u32;
                consts.push((ty, data.clone()));
                block.statements.push(Statement::Assign(Local(*to), Rvalue::ConstLit { index }));
            }
            busty_resolve::ImportedOp::BytesLit { to, hex } => {
                let mut bytes = Vec::with_capacity(hex.len() / 2);
                let mut chars = hex.as_bytes().chunks_exact(2);
                for pair in &mut chars {
                    let text = std::str::from_utf8(pair).map_err(|_| "a byte literal with non-text hex".to_owned())?;
                    let byte = u8::from_str_radix(text, 16).map_err(|_| "a byte literal with bad hex".to_owned())?;
                    bytes.push(byte);
                }
                let index = literals.len() as u32;
                let len = bytes.len() as u64;
                literals.push(busty_mir::Literal::data(bytes));
                block.statements.push(Statement::Assign(Local(*to), Rvalue::BytesLit { index, len }));
            }
            busty_resolve::ImportedOp::StringView { to, from, deref, field } => {
                block.statements.push(Statement::Assign(Local(*to), Rvalue::StringView(carried_place(*from, *deref, *field))));
            }
            busty_resolve::ImportedOp::IntrinsicCall { to, intrinsic, args } => {
                let mut carried = Vec::with_capacity(args.len());
                for arg in args {
                    carried.push(match arg {
                        busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                        busty_resolve::ImportedOperand::Int { value, ty } => Operand::Int(*value, *ty),
                        busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                        busty_resolve::ImportedOperand::Unit => Operand::Unit,
                    });
                }
                block.statements.push(Statement::Assign(
                    Local(*to),
                    Rvalue::Call { callee: busty_mir::Callee::Intrinsic(*intrinsic), args: carried },
                ));
            }
            busty_resolve::ImportedOp::Cast { to, value, ty } => {
                if let Ty::Dyn { def: trait_def, row } = *ty {
                    let busty_resolve::ImportedOperand::Local(from) = value else {
                        return Err("a trait-object coercion whose value is not a local".to_owned());
                    };
                    let source = locals
                        .get(*from as usize)
                        .copied()
                        .ok_or_else(|| "a trait-object coercion whose value is not a local".to_owned())?;
                    let concrete = match source {
                        Ty::Box(id) => store
                            .pointee_of(id)
                            .ok_or_else(|| "a trait-object coercion over an unknown boxed pointee".to_owned())?,
                        Ty::Ref { def, .. } => Ty::Adt(def),
                        Ty::AppRef { app, .. } => Ty::App(app),
                        Ty::RefTo { pointee, .. } => store
                            .pointee_of(pointee)
                            .ok_or_else(|| "a trait-object coercion over an unknown pointee".to_owned())?,
                        Ty::PrimRef { elem, .. } => elem.ty(store),
                        Ty::RawPtr { elem, .. } => elem.ty(store),
                        Ty::Box(pointee) => store
                            .pointee_of(pointee)
                            .ok_or_else(|| "a trait-object coercion over an unknown pointee".to_owned())?,
                        other => other,
                    };
                    let mut concrete = concrete;
                    if row.wrapped() {
                        let want: Vec<Ty> = store.dyn_args_of(row.args()).to_vec();
                        let keeps_own_table = res.is_closed(concrete)
                            && res
                                .decompose(concrete)
                                .and_then(|(def, _)| res.adt(def))
                                .is_some_and(|adt| adt.transparent)
                            && res.implements_args(store, concrete, trait_def, &want, &[], &[]);
                        if !keeps_own_table {
                            concrete = transparent_vtable_inner(store, res, concrete);
                        }
                    }
                    let vtable = build_vtable_for(store, res, trait_def, row.args(), concrete)?;
                    block.statements.push(Statement::Assign(
                        Local(*to),
                        Rvalue::MakeDyn { value: Operand::Copy(Local(*from)), vtable },
                    ));
                } else {
                    let operand = match value {
                        busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                        busty_resolve::ImportedOperand::Int { value, ty } => Operand::Int(*value, *ty),
                        busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                        busty_resolve::ImportedOperand::Unit => Operand::Unit,
                    };
                    block.statements.push(Statement::Assign(Local(*to), Rvalue::Cast { value: operand, to: *ty }));
                }
            }
            busty_resolve::ImportedOp::Copy { to, from } => {
                let actual = locals.get(*from as usize).copied().unwrap_or(Ty::Unit);
                let want = locals.get(*to as usize).copied().unwrap_or(Ty::Unit);
                if let Some(elem) = slice_iter_bridge(res, store, actual, want) {
                    emit_slice_iter_bridge(&mut locals, &mut block.statements, *from, elem, want, Some(*to));
                } else if array_into_iter_conversion(res, &locals, *to, *from) {
                    block.statements.push(Statement::Assign(
                        Local(*to),
                        Rvalue::Aggregate {
                            variant: None,
                            fields: vec![Operand::Copy(Local(*from)), Operand::Int(0, Ty::Int(busty_store::IntTy::Usize))],
                        },
                    ));
                } else if btree_ref_into_iter_walk(res, store, actual, want) {
                    block.statements.push(Statement::Assign(
                        Local(*to),
                        Rvalue::BTreeWalkNew {
                            map: busty_mir::Place {
                                local: Local(*from),
                                projections: vec![busty_mir::Projection::Deref],
                            },
                        },
                    ));
                } else {
                    block.statements.push(Statement::Assign(Local(*to), Rvalue::Use(Operand::Copy(Local(*from)))));
                }
            }
            // A buffer's move is the statement that leaves one owner: a copy would
            // leave two slots freeing one allocation.
            busty_resolve::ImportedOp::Move { to, from } => {
                // A buffer changes hands as its three words — the one owner is the
                // destination. Any other owning value is copied and its source cut
                // inert, which is the move `let b = a;` lowers to.
                let buffered = matches!(locals.get(*to as usize), Some(Ty::Vec { .. } | Ty::String));
                let actual = locals.get(*from as usize).copied().unwrap_or(Ty::Unit);
                let want = locals.get(*to as usize).copied().unwrap_or(Ty::Unit);
                if let Some(elem) = slice_iter_bridge(res, store, actual, want) {
                    emit_slice_iter_bridge(&mut locals, &mut block.statements, *from, elem, want, Some(*to));
                    block.statements.push(Statement::Inert(busty_mir::Place { local: Local(*from), projections: Vec::new() }));
                } else if btree_ref_into_iter_walk(res, store, actual, want) {
                    block.statements.push(Statement::Assign(
                        Local(*to),
                        Rvalue::BTreeWalkNew {
                            map: busty_mir::Place {
                                local: Local(*from),
                                projections: vec![busty_mir::Projection::Deref],
                            },
                        },
                    ));
                    block.statements.push(Statement::Inert(busty_mir::Place { local: Local(*from), projections: Vec::new() }));
                } else if array_into_iter_conversion(res, &locals, *to, *from) {
                    block.statements.push(Statement::Assign(
                        Local(*to),
                        Rvalue::Aggregate {
                            variant: None,
                            fields: vec![Operand::Copy(Local(*from)), Operand::Int(0, Ty::Int(busty_store::IntTy::Usize))],
                        },
                    ));
                    block.statements.push(Statement::Inert(busty_mir::Place { local: Local(*from), projections: Vec::new() }));
                } else if buffered {
                    block.statements.push(Statement::MoveVec {
                        from: busty_mir::Place { local: Local(*from), projections: Vec::new() },
                        to: Local(*to),
                    });
                } else {
                    block.statements.push(Statement::Assign(Local(*to), Rvalue::Use(Operand::Copy(Local(*from)))));
                    block.statements.push(Statement::Inert(busty_mir::Place { local: Local(*from), projections: Vec::new() }));
                }
            }
            // The address of a field, and a value read out of one: the place the
            // record spells, rebuilt at the instantiation's own local indices.
            busty_resolve::ImportedOp::Borrow { to, from, deref, field } => {
                block.statements.push(Statement::Assign(Local(*to), Rvalue::Borrow(carried_place(*from, *deref, *field))));
            }
            busty_resolve::ImportedOp::Read { to, from, deref, field } => {
                block.statements.push(Statement::Assign(Local(*to), Rvalue::Read(carried_place(*from, *deref, *field))));
            }
            busty_resolve::ImportedOp::Deref { to, from } => {
                block.statements.push(Statement::Assign(Local(*to), Rvalue::Deref(Operand::Copy(Local(*from)))));
            }
            busty_resolve::ImportedOp::Disc { to, from, deref, field } => {
                block.statements.push(Statement::Assign(Local(*to), Rvalue::Discriminant(carried_place(*from, *deref, *field))));
            }
            // A local this frame ends owning: the release the library wrote, at the
            // point the library wrote it. The cursor a buffer's release resumes at is
            // a carried local, so a release interrupted by a panicking destructor
            // continues where it stopped in this frame too.
            busty_resolve::ImportedOp::Drop { from, deref, field, cursor } => {
                let place = carried_place(*from, *deref, *field);
                let concrete = locals.get(*from as usize).copied().unwrap_or(Ty::Unit);
                let drop = match cursor {
                    Some(cursor) => Statement::DropVec { base: place, from: Local(*cursor) },
                    None if matches!(concrete, Ty::Vec { .. } | Ty::String) => {
                        let at = locals.len() as u32;
                        locals.push(Ty::Int(busty_store::IntTy::Usize));
                        block.statements.push(Statement::Assign(
                            Local(at),
                            Rvalue::Use(Operand::Int(0, Ty::Int(busty_store::IntTy::Usize))),
                        ));
                        Statement::DropVec { base: place, from: Local(at) }
                    }
                    None => Statement::Drop(place),
                };
                block.statements.push(drop);
            }
            // A method a declared bound promised: the instantiation is where the
            // type to dispatch at is known, so the callee is the impl's own function
            // — the declaring crate emitted it, and its symbol crosses in the image.
            busty_resolve::ImportedOp::BoundCall { to, self_local, trait_def, method, self_ty, type_args, trait_args, autoref, args: written } => {
                let mut self_local = *self_local;
                let Some(self_ty) = subst_with_closures(res, store, *self_ty, args_types, closure_map) else {
                    return Err(format!("a call's dispatch type `{}` does not settle at this instantiation", self_ty.name()));
                };
                if method == "as_ref"
                    && res.trait_of(*trait_def).is_some_and(|decl| decl.name == "AsRef")
                    && matches!(self_ty, Ty::Str | Ty::StrPointee | Ty::String)
                    && locals.get(*to as usize).copied().is_some_and(|ty| ty == Ty::Str)
                {
                    let recv_ty = locals.get(self_local as usize).copied();
                    if let Some(recv_ty) = recv_ty {
                        if matches!(self_ty, Ty::Str | Ty::StrPointee) {
                            block.statements.push(Statement::Assign(Local(*to), Rvalue::Use(Operand::Copy(Local(self_local)))));
                            continue;
                        }
                        let mut projections = Vec::new();
                        let mut ty = recv_ty;
                        while let Some(inner) = match ty {
                            Ty::Ref { def, .. } => Some(Ty::Adt(def)),
                            Ty::RefTo { pointee, .. } => store.pointee_of(pointee),
                            Ty::PrimRef { elem, .. } => Some(elem.ty(store)),
                            _ => None,
                        } {
                            projections.push(busty_mir::Projection::Deref);
                            ty = inner;
                            if matches!(ty, Ty::String) {
                                break;
                            }
                        }
                        if matches!(ty, Ty::String) {
                            let place = busty_mir::Place { local: Local(self_local), projections };
                            block.statements.push(Statement::Assign(Local(*to), Rvalue::StringView(place)));
                            continue;
                        }
                    }
                }
                // `<I as IntoIterator>::IntoIter` at a concrete builtin sequence is
                // that sequence in this compiler's model (`Vec`'s walk is the vector
                // itself). The projection's impl row is absent for those builtins,
                // so un-project it here before `next` dispatches.
                let self_ty = match self_ty {
                    Ty::Assoc(id) if res.projection_row(id).is_some_and(|row| {
                        res.trait_name(store, row.trait_def) == "IntoIterator"
                            && store.get_str(row.name) == Some("IntoIter")
                            && matches!(row.self_ty, Ty::Vec { .. } | Ty::Slice { .. } | Ty::Array { .. })
                    }) => res.projection_row(id).map(|row| row.self_ty).unwrap_or(self_ty),
                    other => other,
                };
                let inferred;
                let raw_type_args: &[Ty] = if type_args.is_empty() {
                    let result = locals.get(*to as usize).copied();
                    let declared = res.trait_of(*trait_def).and_then(|decl| {
                        decl.methods.iter().chain(decl.declared_methods.iter()).find(|row| row.name == *method).map(|row| row.params.len())
                    });
                    let mut call_args: Vec<busty_resolve::ImportedOperand> = Vec::new();
                    if declared.is_some_and(|params| params > written.len()) {
                        call_args.push(busty_resolve::ImportedOperand::Local(self_local));
                    }
                    call_args.extend_from_slice(written);
                    inferred = infer_method_type_args(res, store, *trait_def, method, &locals, &call_args, result).unwrap_or_default();
                    &inferred
                } else {
                    type_args.as_slice()
                };
                // A written argument list from a carried body names the whole
                // method parameter list (impl parameters first), while the
                // call's instantiation below appends only the method's own
                // parameters after the impl's `inst`: take that tail.
                let own_count = res.trait_of(*trait_def).and_then(|decl| {
                    decl.methods.iter().chain(decl.declared_methods.iter()).find(|row| row.name == *method).map(|row| row.own_params.len())
                }).unwrap_or(0);
                let type_args: &[Ty] = if own_count > 0 && raw_type_args.len() > own_count {
                    &raw_type_args[raw_type_args.len() - own_count..]
                } else {
                    raw_type_args
                };
                if method == "next" && matches!(self_ty, Ty::Vec { .. }) && type_args.is_empty() {
                    let mut place = busty_mir::Place { local: Local(self_local), projections: Vec::new() };
                    if let Some(Ty::RefTo { pointee, .. }) = locals.get(self_local as usize).copied() {
                        if store.pointee_of(pointee).is_some_and(|ty| matches!(ty, Ty::Vec { .. })) {
                            place.projections.push(busty_mir::Projection::Deref);
                        }
                    }
                    block.statements.push(Statement::Assign(Local(*to), Rvalue::PopFront(place)));
                    continue;
                }
                if res.trait_of(*trait_def).is_some_and(|decl| decl.name == "Clone")
                    && matches!(self_ty, Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char)
                {
                    let receiver_ty = locals.get(self_local as usize).copied();
                    let value = match (autoref, receiver_ty) {
                        (
                            None,
                            Some(
                                Ty::Ref { .. }
                                | Ty::AppRef { .. }
                                | Ty::PrimRef { .. }
                                | Ty::ParamRef { .. }
                                | Ty::RefTo { .. },
                            ),
                        ) => Rvalue::Deref(Operand::Copy(Local(self_local))),
                        _ => Rvalue::Use(Operand::Copy(Local(self_local))),
                    };
                    block.statements.push(Statement::Assign(Local(*to), value));
                    continue;
                }
                let operator = res.trait_of(*trait_def).and_then(|decl| match decl.name.as_str() {
                    "Add" => Some(BinOp::Add),
                    "Sub" => Some(BinOp::Sub),
                    "Mul" => Some(BinOp::Mul),
                    "Div" => Some(BinOp::Div),
                    "Rem" => Some(BinOp::Rem),
                    "BitAnd" => Some(BinOp::BitAnd),
                    "BitOr" => Some(BinOp::BitOr),
                    "BitXor" => Some(BinOp::BitXor),
                    "Shl" => Some(BinOp::Shl),
                    "Shr" => Some(BinOp::Shr),
                    _ => None,
                });
                if let (Some(op), None, true) = (operator, *autoref, matches!(self_ty, Ty::Int(_) | Ty::Float(_) | Ty::Bool)) {
                    if written.len() == 1 {
                        let rhs = match &written[0] {
                            busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                            busty_resolve::ImportedOperand::Int { value, ty } => Operand::Int(*value, *ty),
                            busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                            busty_resolve::ImportedOperand::Unit => Operand::Unit,
                        };
                        block.statements.push(Statement::Assign(
                            Local(*to),
                            Rvalue::Binary(op, Operand::Copy(Local(self_local)), rhs),
                        ));
                        continue;
                    }
                }
                // The impl block the declaring crate chose, named by the trait's
                // own type arguments: `TokenStream` implements both
                // `Extend<TokenTree>` and `Extend<TokenStream>`, and the method's
                // name selects the first unless the arguments say which.
                let mut wanted: Vec<Ty> = Vec::with_capacity(trait_args.len());
                for ty in trait_args {
                    let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                        return Err(format!(
                            "a trait type argument `{}` does not settle at this instantiation",
                            ty.name()
                        ));
                    };
                    wanted.push(ty);
                }
                // An operator comparison is `PartialEq<Rhs>::eq` / `PartialOrd<Rhs>`:
                // the impl is chosen by the operand's own type, not by the receiver
                // alone. `Ident` has both `PartialEq` and the blanket
                // `PartialEq<T> where T: AsRef<str>`, and taking the first by name
                // called `eq(&Ident, &Ident)` with a `&str`.
                let comparison_arg = res.trait_of(*trait_def).and_then(|decl| {
                    if !matches!(decl.name.as_str(), "PartialEq" | "PartialOrd") {
                        return None;
                    }
                    let operand = written.first()?;
                    let ty = match operand {
                        busty_resolve::ImportedOperand::Local(at) => locals.get(*at as usize).copied()?,
                        _ => return None,
                    };
                    let mut ty = ty;
                    while let Some(inner) = match ty {
                        Ty::RefTo { pointee, .. } => store.pointee_of(pointee),
                        Ty::PrimRef { elem, .. } => Some(elem.ty(store)),
                        Ty::Ref { def, .. } => Some(Ty::Adt(def)),
                        Ty::AppRef { app, .. } => Some(Ty::App(app)),
                        Ty::ParamRef { index, .. } => Some(Ty::Param(index)),
                        Ty::Str | Ty::StrMut => Some(Ty::Str),
                        _ => None,
                    } {
                        if inner == ty || matches!(inner, Ty::Str | Ty::StrMut) {
                            ty = inner;
                            break;
                        }
                        ty = inner;
                    }
                    Some(ty)
                });
                if wanted.is_empty() {
                    if let Some(arg) = comparison_arg {
                        wanted.push(arg);
                    }
                }
                let chosen = match wanted.is_empty() {
                    true => res.impl_method_in_exact(store, self_ty, *trait_def, method),
                    false => res
                        .impl_method_in_at(store, self_ty, *trait_def, Some(&wanted), method)
                        .or_else(|| res.impl_method_in_exact(store, self_ty, *trait_def, method)),
                };
                let (callee, inst) = match chosen {
                    Some(found) => found,
                    None => {
                        // `U: Into<T>` is rustc's blanket over `From`: the impl to
                        // run is the `From` one whose target is the type this call
                        // writes.
                        let from_def = res
                            .trait_of(*trait_def)
                            .filter(|decl| decl.builtin && decl.name == "Into")
                            .and_then(|_| res.builtin_trait_def("From"));
                        let found = from_def.and_then(|from_def| {
                            let target = locals.get(*to as usize).copied()?;
                            res.impl_method_in_at(store, target, from_def, Some(&[self_ty]), "from")
                        });
                        match found {
                            Some(found) => found,
                            None => return Err(absent_call_reason(res, store, self_ty, *trait_def, method)),
                        }
                    }
                };
                // A method the impl declares parameters on is instantiated at the
                // implicit arguments its caller supplied, so the callee the MIR
                // names is the clone the compiler lowers for that one type.
                // A provided method runs the declaration's body with `Self` and
                // the trait arguments bound, then its own method arguments. The
                // row's `provided` list carries the first group; `type_args` the
                // second.
                if let Some(def) = res.builtins.array_into_iter {
                    let is_array_iter = res.decompose(self_ty).is_some_and(|(template, _)| template == def);
                    let holds_array = matches!(locals.get(self_local as usize), Some(Ty::Array { .. } | Ty::ArrayParam { .. }));
                    if is_array_iter && holds_array {
                        let original = self_local;
                        let converted = locals.len() as u32;
                        locals.push(self_ty);
                        block.statements.push(Statement::Assign(
                            Local(converted),
                            Rvalue::Aggregate {
                                variant: None,
                                fields: vec![Operand::Copy(Local(original)), Operand::Int(0, Ty::Int(busty_store::IntTy::Usize))],
                            },
                        ));
                        self_local = converted;
                    }
                }
                let provided = res.method_by_def(callee).and_then(|row| row.provided.clone());
                // A provided trait method's body def is shared by every impl that
                // omits it, so `method_by_def` answers the first impl's row. Take
                // the row for *this* receiver when one exists — its `provided`
                // list is the implementing type this call is for.
                let receiver_row = res
                    .methods
                    .iter()
                    .find(|row| row.def == callee && row.trait_def == Some(*trait_def) && row.self_ty == self_ty)
                    .or_else(|| {
                        res.methods.iter().find(|row| {
                            row.def == callee
                                && row.trait_def == Some(*trait_def)
                                && res.same_head(row.self_ty, self_ty)
                        })
                    });
                let provided = receiver_row.and_then(|row| row.provided.clone()).or_else(|| res.method_by_def(callee).and_then(|row| row.provided.clone()));
                let callee = if let Some(provided) = provided {
                    let mut concrete = Vec::with_capacity(provided.len() + type_args.len());
                    for arg in provided.iter() {
                        concrete.push(res.subst_shape(store, *arg, &inst));
                    }
                    for ty in type_args {
                        let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                            return Err(format!(
                                "a bound call's type argument `{}` does not settle at this instantiation",
                                ty.name()
                            ));
                        };
                        concrete.push(ty);
                    }
                    res.instantiate(store, callee, &concrete).ok_or_else(|| {
                        format!("a call to `{method}` cannot be instantiated at this instantiation")
                    })?
                } else {
                    // One instantiation carries the impl's arguments and the method's
                    // own: `SerializeMap::serialize_key` over
                    // `impl SerializeMap for Compound` is `[W, F, T]`, the
                    // `impl_method_in_exact` answers the first two and the body
                    // carries the third.
                    let mut concrete = Vec::with_capacity(inst.len() + type_args.len());
                    for ty in inst {
                        let Some(ty) = subst_with_closures(res, store, ty, args_types, closure_map) else {
                            return Err(format!("a call's impl type argument `{}` does not settle at this instantiation", ty.name()));
                        };
                        concrete.push(ty);
                    }
                    for ty in type_args {
                        let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                            return Err(format!(
                                "a bound call's type argument `{}` does not settle at this instantiation",
                                ty.name()
                            ));
                        };
                        concrete.push(ty);
                    }
                    match concrete.is_empty() {
                        true => callee,
                        false => res.instantiate(store, callee, &concrete).ok_or_else(|| {
                            format!("a call to `{method}` cannot be instantiated at this instantiation")
                        })?,
                    }
                };
                let Some(receiver_ty) = locals.get(self_local as usize).copied() else {
                    return Err("a call whose receiver is not a local this body declares".to_owned());
                };
                let mut operands = Vec::with_capacity(written.len() + 1);
                match autoref {
                    None => operands.push(Operand::Copy(Local(self_local))),
                    Some(mutable) => {
                        let Some(borrow_ty) = reference_to(store, receiver_ty, *mutable) else {
                            return Err(format!("a receiver of type `{}` cannot be borrowed here", receiver_ty.name()));
                        };
                        let at = locals.len() as u32;
                        locals.push(borrow_ty);
                        let place = busty_mir::Place { local: Local(self_local), projections: Vec::new() };
                        block.statements.push(Statement::Assign(Local(at), Rvalue::Borrow(place)));
                        operands.push(Operand::Copy(Local(at)));
                    }
                }
                for arg in written {
                    operands.push(match arg {
                        busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                        busty_resolve::ImportedOperand::Int { value, ty } => {
                            let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                                return Err(format!("an argument's type `{}` does not settle at this instantiation", ty.name()));
                            };
                            Operand::Int(*value, ty)
                        }
                        busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                        busty_resolve::ImportedOperand::Unit => Operand::Unit,
                    });
                }
                block.statements.push(Statement::Assign(Local(*to), Rvalue::Call { callee: busty_mir::Callee::Func(callee), args: operands }));
            }
            busty_resolve::ImportedOp::Call { to, def, type_args, args } => {
                // A monomorphic callee is the def itself; a template is minted at
                // the types this instantiation substitutes into its arguments, and
                // the clone joins the work list the same way a local generic call's
                // does, so its body is lowered here.
                let mut concrete = Vec::with_capacity(type_args.len());
                for ty in type_args {
                    let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                        return Err(format!("a call's type argument `{}` does not settle at this instantiation", ty.name()));
                    };
                    concrete.push(ty);
                }
                if concrete.is_empty() && !res.params(*def).is_empty() {
                    if let Some(inferred) = infer_call_type_args(res, store, *def, &locals, args, locals.get(*to as usize).copied()) {
                        concrete = inferred;
                    }
                }
                let callee = match concrete.is_empty() {
                    true => *def,
                    false => res.instantiate(store, *def, &concrete).ok_or_else(|| {
                        format!(
                            "a call to `{}` cannot be instantiated at this instantiation",
                            store.def_name(*def).unwrap_or("?")
                        )
                    })?,
                };
                let expected: Vec<Ty> = res.sig(callee).map(|sig| sig.params.clone()).unwrap_or_default();
                let mut operands = Vec::with_capacity(args.len());
                for (position, arg) in args.iter().enumerate() {
                    let mut operand = match arg {
                        busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                        busty_resolve::ImportedOperand::Int { value, ty } => {
                            let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                                return Err(format!("an argument's type `{}` does not settle at this instantiation", ty.name()));
                            };
                            Operand::Int(*value, ty)
                        }
                        busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                        busty_resolve::ImportedOperand::Unit => Operand::Unit,
                    };
                    if let (busty_resolve::ImportedOperand::Local(at), Some(want)) = (arg, expected.get(position).copied()) {
                        let actual = locals.get(*at as usize).copied().unwrap_or(Ty::Unit);
                        if let Some(elem) = slice_iter_bridge(res, store, actual, want) {
                            let converted = emit_slice_iter_bridge(&mut locals, &mut block.statements, *at, elem, want, None);
                            operand = Operand::Copy(Local(converted));
                        }
                    }
                    operands.push(operand);
                }
                block.statements.push(Statement::Assign(
                    Local(*to),
                    Rvalue::Call { callee: busty_mir::Callee::Func(callee), args: operands },
                ));
            }
            busty_resolve::ImportedOp::TraitAssocCall { to, trait_def, method, self_ty, type_args, args: written } => {
                let Some(self_ty) = subst_with_closures(res, store, *self_ty, args_types, closure_map) else {
                    return Err(format!("a call's dispatch type `{}` does not settle at this instantiation", self_ty.name()));
                };
                let (callee, inst) = match res.impl_method_in_exact(store, self_ty, *trait_def, method) {
                    Some(found) => found,
                    None => return Err(absent_call_reason(res, store, self_ty, *trait_def, method)),
                };
                let args: &[Ty] = if type_args.is_empty() { &inst } else { &type_args };
                let callee = match args.is_empty() {
                    true => callee,
                    false => {
                        let mut concrete = Vec::with_capacity(args.len());
                        for ty in args {
                            let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                                return Err(format!("a call's type argument `{}` does not settle at this instantiation", ty.name()));
                            };
                            concrete.push(ty);
                        }
                        res.instantiate(store, callee, &concrete).ok_or_else(|| {
                            format!("a call to `{method}` cannot be instantiated at this instantiation")
                        })?
                    }
                };
                let mut operands = Vec::with_capacity(written.len());
                for arg in written {
                    operands.push(match arg {
                        busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                        busty_resolve::ImportedOperand::Int { value, ty } => {
                            let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                                return Err(format!("an argument's type `{}` does not settle at this instantiation", ty.name()));
                            };
                            Operand::Int(*value, ty)
                        }
                        busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                        busty_resolve::ImportedOperand::Unit => Operand::Unit,
                    });
                }
                block.statements.push(Statement::Assign(Local(*to), Rvalue::Call { callee: busty_mir::Callee::Func(callee), args: operands }));
            }
            busty_resolve::ImportedOp::VecNew { to, elem } => {
                let Some(ty) = subst_with_closures(res, store, *elem, args_types, closure_map) else {
                    return Err(format!("a vector's element `{}` does not settle at this instantiation", elem.name()));
                };
                let Some(elem_ty) = busty_store::ElemTy::of(store, ty) else {
                    return Err(format!("a vector of `{}` has no element shape", ty.name()));
                };
                block.statements.push(Statement::Assign(Local(*to), Rvalue::VecNew { elem: elem_ty }));
            }
            busty_resolve::ImportedOp::VecWithCapacity { to, elem, cap } => {
                let Some(ty) = subst_with_closures(res, store, *elem, args_types, closure_map) else {
                    return Err(format!("a vector's element `{}` does not settle at this instantiation", elem.name()));
                };
                let Some(elem_ty) = busty_store::ElemTy::of(store, ty) else {
                    return Err(format!("a vector of `{}` has no element shape", ty.name()));
                };
                let cap = match cap {
                    busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                    busty_resolve::ImportedOperand::Int { value, ty } => {
                        let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                            return Err(format!("an argument's type `{}` does not settle at this instantiation", ty.name()));
                        };
                        Operand::Int(*value, ty)
                    }
                    busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                    busty_resolve::ImportedOperand::Unit => Operand::Unit,
                };
                block.statements.push(Statement::Assign(Local(*to), Rvalue::VecWithCapacity { elem: elem_ty, cap }));
            }
            busty_resolve::ImportedOp::SliceRange { to, base, place, start, end, inclusive } => {
                let mut projections = Vec::new();
                if !place.is_empty() && place != "-" {
                    for part in place.split('.') {
                        if part == "d" {
                            projections.push(busty_mir::Projection::Deref);
                        } else if let Some(index) = part.strip_prefix('f').and_then(|text| text.parse::<u32>().ok()) {
                            projections.push(busty_mir::Projection::Field(index));
                        } else {
                            return Err(format!("a carried place names an unknown projection `{part}`"));
                        }
                    }
                }
                let mut convert = |operand: &busty_resolve::ImportedOperand| -> Result<Operand, String> {
                    Ok(match operand {
                        busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                        busty_resolve::ImportedOperand::Int { value, ty } => {
                            let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                                return Err(format!("a slice range bound's type `{}` does not settle at this instantiation", ty.name()));
                            };
                            Operand::Int(*value, ty)
                        }
                        busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                        busty_resolve::ImportedOperand::Unit => Operand::Unit,
                    })
                };
                let start = convert(start)?;
                let end = convert(end)?;
                block.statements.push(Statement::Assign(
                    Local(*to),
                    Rvalue::SliceRange { base: busty_mir::Place { local: Local(*base), projections }, start, end, inclusive: *inclusive },
                ));
            }
            busty_resolve::ImportedOp::ElementRef { to, base, place, index } => {
                let mut projections = Vec::new();
                if !place.is_empty() && place != "-" {
                    for part in place.split('.') {
                        if part == "d" {
                            projections.push(busty_mir::Projection::Deref);
                        } else if let Some(at) = part.strip_prefix('f').and_then(|text| text.parse::<u32>().ok()) {
                            projections.push(busty_mir::Projection::Field(at));
                        } else {
                            return Err(format!("a carried place names an unknown projection `{part}`"));
                        }
                    }
                }
                let index = match index {
                    busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                    busty_resolve::ImportedOperand::Int { value, ty } => {
                        let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                            return Err(format!("an element index's type `{}` does not settle at this instantiation", ty.name()));
                        };
                        Operand::Int(*value, ty)
                    }
                    busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                    busty_resolve::ImportedOperand::Unit => Operand::Unit,
                };
                block.statements.push(Statement::Assign(
                    Local(*to),
                    Rvalue::ElementRef { base: busty_mir::Place { local: Local(*base), projections }, index },
                ));
            }
            busty_resolve::ImportedOp::MakeSlice { to, base, place, elem, len } => {
                let Some(elem) = subst_with_closures(res, store, *elem, args_types, closure_map) else {
                    return Err(format!("a slice element `{}` does not settle at this instantiation", elem.name()));
                };
                let Some(elem_ty) = busty_store::ElemTy::of(store, elem) else {
                    return Err(format!("a slice of `{}` has no element shape", elem.name()));
                };
                let mut projections = Vec::new();
                if !place.is_empty() && place != "-" {
                    for part in place.split('.') {
                        if part == "d" {
                            projections.push(busty_mir::Projection::Deref);
                        } else if let Some(at) = part.strip_prefix('f').and_then(|text| text.parse::<u32>().ok()) {
                            projections.push(busty_mir::Projection::Field(at));
                        } else {
                            return Err(format!("a carried place names an unknown projection `{part}`"));
                        }
                    }
                }
                block.statements.push(Statement::Assign(
                    Local(*to),
                    Rvalue::MakeSlice { place: busty_mir::Place { local: Local(*base), projections }, elem: elem_ty, len: *len },
                ));
            }
            busty_resolve::ImportedOp::ArrayLit { to, items } => {
                let mut operands = Vec::with_capacity(items.len());
                for item in items {
                    operands.push(match item {
                        busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                        busty_resolve::ImportedOperand::Int { value, ty } => {
                            let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                                return Err(format!("an array element's type `{}` does not settle at this instantiation", ty.name()));
                            };
                            Operand::Int(*value, ty)
                        }
                        busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                        busty_resolve::ImportedOperand::Unit => Operand::Unit,
                    });
                }
                block.statements.push(Statement::Assign(Local(*to), Rvalue::ArrayLiteral(operands)));
            }
            busty_resolve::ImportedOp::IntMethod { to, op, value, arg, arg2 } => {
                let Some(method) = busty_mir::IntMethod::of(op) else {
                    return Err(format!("an integer method `{op}` this format does not know"));
                };
                let mut convert = |operand: &busty_resolve::ImportedOperand| -> Result<Operand, String> {
                    Ok(match operand {
                        busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                        busty_resolve::ImportedOperand::Int { value, ty } => {
                            let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                                return Err(format!("an integer method operand's type `{}` does not settle at this instantiation", ty.name()));
                            };
                            Operand::Int(*value, ty)
                        }
                        busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                        busty_resolve::ImportedOperand::Unit => Operand::Unit,
                    })
                };
                let value = convert(value)?;
                let arg = match arg {
                    Some(arg) => Some(convert(arg)?),
                    None => None,
                };
                let arg2 = match arg2 {
                    Some(arg2) => Some(convert(arg2)?),
                    None => None,
                };
                block.statements.push(Statement::Assign(Local(*to), Rvalue::IntMethod { op: method, value, arg, arg2 }));
            }
            busty_resolve::ImportedOp::Unary { to, op, value } => {
                let op = match op.as_str() {
                    "-" => busty_syntax::UnOp::Neg,
                    "!" => busty_syntax::UnOp::Not,
                    "*" => busty_syntax::UnOp::Deref,
                    _ => return Err(format!("a unary operator `{op}` this format does not know")),
                };
                let value = match value {
                    busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                    busty_resolve::ImportedOperand::Int { value, ty } => {
                        let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                            return Err(format!("a unary operand's type `{}` does not settle at this instantiation", ty.name()));
                        };
                        Operand::Int(*value, ty)
                    }
                    busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                    busty_resolve::ImportedOperand::Unit => Operand::Unit,
                };
                block.statements.push(Statement::Assign(Local(*to), Rvalue::Unary(op, value)));
            }
            busty_resolve::ImportedOp::Push { base, value } => {
                let value = match value {
                    busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                    busty_resolve::ImportedOperand::Int { value, ty } => {
                        let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                            return Err(format!("an argument's type `{}` does not settle at this instantiation", ty.name()));
                        };
                        Operand::Int(*value, ty)
                    }
                    busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                    busty_resolve::ImportedOperand::Unit => Operand::Unit,
                };
                block.statements.push(Statement::Push { base: busty_mir::Place { local: Local(*base), projections: Vec::new() }, value });
            }
            busty_resolve::ImportedOp::Insert { base, deref, field, index, value } => {
                let Some(elem) = locals.get(*value as usize).copied().and_then(|ty| busty_store::ElemTy::of(store, ty)) else {
                    return Err("an inserted vector element has no element shape".to_owned());
                };
                let index = match *index {
                    u32::MAX => Operand::Int(0, Ty::Int(busty_store::IntTy::Usize)),
                    local => Operand::Copy(Local(local)),
                };
                block.statements.push(Statement::Insert {
                    base: carried_place(*base, *deref, *field),
                    index,
                    value: Operand::Copy(Local(*value)),
                    elem,
                });
            }
            busty_resolve::ImportedOp::Remove { to, base, deref, field, index } => {
                let Some(elem) = locals.get(*to as usize).copied().and_then(|ty| busty_store::ElemTy::of(store, ty)) else {
                    return Err("a removed vector element has no element shape".to_owned());
                };
                let index = match *index {
                    u32::MAX => Operand::Int(0, Ty::Int(busty_store::IntTy::Usize)),
                    local => Operand::Copy(Local(local)),
                };
                block.statements.push(Statement::Assign(
                    Local(*to),
                    Rvalue::Remove { base: carried_place(*base, *deref, *field), index, elem },
                ));
            }
            busty_resolve::ImportedOp::VtableCall { to, slot, unsafety, params, ret, args } => {
                let mut concrete = Vec::with_capacity(params.len());
                for ty in params {
                    let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                        return Err(format!("a vtable call parameter `{}` does not settle at this instantiation", ty.name()));
                    };
                    concrete.push(ty);
                }
                let Some(ret) = subst_with_closures(res, store, *ret, args_types, closure_map) else {
                    return Err(format!("a vtable call return `{}` does not settle at this instantiation", ret.name()));
                };
                let sig = store.intern_fn_ptr(busty_store::FnSig { params: concrete, ret, unsafety: *unsafety });
                let mut operands = Vec::with_capacity(args.len());
                for arg in args {
                    match arg {
                        busty_resolve::ImportedOperand::Local(at) => operands.push(Operand::Copy(Local(*at))),
                        busty_resolve::ImportedOperand::Int { value, ty } => {
                            let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                                return Err(format!("a vtable call argument `{}` does not settle at this instantiation", ty.name()));
                            };
                            operands.push(Operand::Int(*value, ty));
                        }
                        busty_resolve::ImportedOperand::FnAddr(def) => operands.push(Operand::FnAddr(*def)),
                        busty_resolve::ImportedOperand::Unit => operands.push(Operand::Unit),
                    }
                }
                block.statements.push(Statement::Assign(
                    Local(*to),
                    Rvalue::Call { callee: Callee::Vtable { slot: *slot, sig }, args: operands },
                ));
            }
            busty_resolve::ImportedOp::MethodCall { to, self_local, self_ty, method, type_args, autoref, args } => {
                let Some(dispatch) = subst_with_closures(res, store, *self_ty, args_types, closure_map) else {
                    return Err(format!("a method's type `{}` does not settle at this instantiation", self_ty.name()));
                };
                // The row is the *type's own* method: a name a trait provides for the
                // type would be the other kind of callee, and a record that named it
                // as this one is refused rather than called.
                let Some(head) = receiver_head(store, dispatch) else {
                    return Err(format!("a method of `{}`, a type this build cannot key a method table by", dispatch.name()));
                };
                // A settled instantiation's methods live on its template: `RcVec<TokenTree>`
                // is the instance def and `RcVec` is the row the method table is keyed by.
                let head = res.template_of(head);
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
                            let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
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
                            let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                                return Err(format!("an argument's type `{}` does not settle at this instantiation", ty.name()));
                            };
                            Operand::Int(*value, ty)
                        }
                        busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                        busty_resolve::ImportedOperand::Unit => Operand::Unit,
                    });
                }
                block.statements.push(Statement::Assign(
                    Local(*to),
                    Rvalue::Call { callee: busty_mir::Callee::Func(callee), args: operands },
                ));
            }
            busty_resolve::ImportedOp::Const { to, value, ty } => {
                let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                    return Err(format!("a constant's type `{}` does not settle at this instantiation", ty.name()));
                };
                // A `bool` is a drop flag, and its value is the flag: an operand of
                // the other spelling would put an integer where the branch on it
                // reads a truth, so the type decides which operand is written.
                let operand = match ty {
                    Ty::Bool => Operand::Bool(*value != 0),
                    _ => Operand::Int(*value, ty),
                };
                block.statements.push(Statement::Assign(Local(*to), Rvalue::Use(operand)));
            }
            busty_resolve::ImportedOp::Unit { to } => {
                block.statements.push(Statement::Assign(Local(*to), Rvalue::Use(Operand::Unit)));
            }
            busty_resolve::ImportedOp::Closure { to, id } => {
                let id = closure_map.get(*id as usize).copied().unwrap_or(*id);
                block.statements.push(Statement::Assign(
                    Local(*to),
                    Rvalue::Closure { id, env: None },
                ));
            }
            busty_resolve::ImportedOp::ClosureEnv { to, id, env } => {
                let id = closure_map.get(*id as usize).copied().unwrap_or(*id);
                block.statements.push(Statement::Assign(
                    Local(*to),
                    Rvalue::Closure { id, env: Some(Local(*env)) },
                ));
            }
            busty_resolve::ImportedOp::Len { to, from, deref, field } => {
                block.statements.push(Statement::Assign(
                    Local(*to),
                    Rvalue::Len(carried_place(*from, *deref, *field)),
                ));
            }
            busty_resolve::ImportedOp::BTreeWalkNew { to, from, deref, field } => {
                block.statements.push(Statement::Assign(
                    Local(*to),
                    Rvalue::BTreeWalkNew { map: carried_place(*from, *deref, *field) },
                ));
            }
            busty_resolve::ImportedOp::Index { to, base, deref, field, index } => {
                let index = match index {
                    busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                    busty_resolve::ImportedOperand::Int { value, ty } => {
                        let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                            return Err(format!("an index's type `{}` does not settle at this instantiation", ty.name()));
                        };
                        Operand::Int(*value, ty)
                    }
                    busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                    busty_resolve::ImportedOperand::Unit => Operand::Unit,
                };
                block.statements.push(Statement::Assign(
                    Local(*to),
                    Rvalue::Index { base: carried_place(*base, *deref, *field), index },
                ));
            }
            busty_resolve::ImportedOp::Store { into, deref, field, value } => {
                let value = match value {
                    busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                    busty_resolve::ImportedOperand::Int { value, ty } => {
                        let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                            return Err(format!("a stored value's type `{}` does not settle at this instantiation", ty.name()));
                        };
                        Operand::Int(*value, ty)
                    }
                    busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                    busty_resolve::ImportedOperand::Unit => Operand::Unit,
                };
                block.statements.push(Statement::Store { place: carried_place(*into, *deref, *field), value });
            }
            busty_resolve::ImportedOp::StorePath { into, place, value } => {
                let value = match value {
                    busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                    busty_resolve::ImportedOperand::Int { value, ty } => {
                        let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                            return Err(format!("a stored value's type `{}` does not settle at this instantiation", ty.name()));
                        };
                        Operand::Int(*value, ty)
                    }
                    busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                    busty_resolve::ImportedOperand::Unit => Operand::Unit,
                };
                let mut projections = Vec::new();
                if !place.is_empty() && place != "-" {
                    for part in place.split('.') {
                        if part == "d" {
                            projections.push(busty_mir::Projection::Deref);
                        } else if let Some(index) = part.strip_prefix('f').and_then(|text| text.parse::<u32>().ok()) {
                            projections.push(busty_mir::Projection::Field(index));
                        } else {
                            return Err(format!("a carried place names an unknown projection `{part}`"));
                        }
                    }
                }
                block.statements.push(Statement::Store { place: busty_mir::Place { local: Local(*into), projections }, value });
            }
            busty_resolve::ImportedOp::Aggregate { to, ty, variant, fields } => {
                let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                    return Err(format!("an aggregate's type `{}` does not settle at this instantiation", ty.name()));
                };
                let mut operands = Vec::with_capacity(fields.len());
                for field in fields {
                    operands.push(match field {
                        busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                        busty_resolve::ImportedOperand::Int { value, ty } => {
                            let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                                return Err(format!("an aggregate field's type `{}` does not settle at this instantiation", ty.name()));
                            };
                            Operand::Int(*value, ty)
                        }
                        busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                        busty_resolve::ImportedOperand::Unit => Operand::Unit,
                    });
                }
                block.statements.push(Statement::Assign(
                    Local(*to),
                    Rvalue::Aggregate { variant: *variant, fields: operands },
                ));
            }
            busty_resolve::ImportedOp::PushPath { base, deref, field, value } => {
                let value = match value {
                    busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                    busty_resolve::ImportedOperand::Int { value, ty } => {
                        let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                            return Err(format!("a pushed value's type `{}` does not settle at this instantiation", ty.name()));
                        };
                        Operand::Int(*value, ty)
                    }
                    busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                    busty_resolve::ImportedOperand::Unit => Operand::Unit,
                };
                block.statements.push(Statement::Push { base: carried_place(*base, *deref, *field), value });
            }
            busty_resolve::ImportedOp::ReadPath { to, from, place } => {
                let mut projections = Vec::new();
                if !place.is_empty() && place != "-" {
                    for part in place.split('.') {
                        if part == "d" {
                            projections.push(busty_mir::Projection::Deref);
                        } else if let Some(index) = part.strip_prefix('f').and_then(|text| text.parse::<u32>().ok()) {
                            projections.push(busty_mir::Projection::Field(index));
                        } else {
                            return Err(format!("a carried place names an unknown projection `{part}`"));
                        }
                    }
                }
                block.statements.push(Statement::Assign(
                    Local(*to),
                    Rvalue::Read(busty_mir::Place { local: Local(*from), projections }),
                ));
            }
            busty_resolve::ImportedOp::BorrowPath { to, from, place } => {
                let mut projections = Vec::new();
                if !place.is_empty() && place != "-" {
                    for part in place.split('.') {
                        if part == "d" {
                            projections.push(busty_mir::Projection::Deref);
                        } else if let Some(index) = part.strip_prefix('f').and_then(|text| text.parse::<u32>().ok()) {
                            projections.push(busty_mir::Projection::Field(index));
                        } else {
                            return Err(format!("a carried place names an unknown projection `{part}`"));
                        }
                    }
                }
                let dest = locals.get(*to as usize).copied();
                // Borrowing an unsized pointee through a double dereference must
                // pass through the fat pointer (`*x`), not build a thin borrow.
                if matches!(dest, Some(Ty::Str | Ty::StrMut | Ty::StrPointee | Ty::Slice { .. } | Ty::Dyn { .. }))
                    && projections.len() >= 2
                    && matches!(projections.last(), Some(busty_mir::Projection::Deref))
                {
                    projections.pop();
                    block.statements.push(Statement::Assign(
                        Local(*to),
                        Rvalue::Read(busty_mir::Place { local: Local(*from), projections }),
                    ));
                } else {
                    block.statements.push(Statement::Assign(
                        Local(*to),
                        Rvalue::Borrow(busty_mir::Place { local: Local(*from), projections }),
                    ));
                }
            }
            busty_resolve::ImportedOp::ClosureCall { to, callee, args } => {
                let mut operands = Vec::with_capacity(args.len());
                for arg in args {
                    operands.push(match arg {
                        busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                        busty_resolve::ImportedOperand::Int { value, ty } => {
                            let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                                return Err(format!("a closure call argument's type `{}` does not settle at this instantiation", ty.name()));
                            };
                            Operand::Int(*value, ty)
                        }
                        busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                        busty_resolve::ImportedOperand::Unit => Operand::Unit,
                    });
                }
                let callee_ty = imported
                    .locals
                    .get(*callee as usize)
                    .copied()
                    .and_then(|ty| subst_with_closures(res, store, ty, args_types, closure_map));
                let operand = Operand::Copy(Local(*callee));
                let callee = match callee_ty {
                    Some(Ty::FnPtr(_)) => busty_mir::Callee::Ptr(operand),
                    Some(Ty::FnItem(def)) => busty_mir::Callee::Func(def),
                    _ => busty_mir::Callee::Closure(operand),
                };
                block.statements.push(Statement::Assign(
                    Local(*to),
                    Rvalue::Call { callee, args: operands },
                ));
            }
            busty_resolve::ImportedOp::StrToString { to, value } => {
                let value = match value {
                    busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                    busty_resolve::ImportedOperand::Int { value, ty } => {
                        let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                            return Err(format!("a string conversion's source type `{}` does not settle at this instantiation", ty.name()));
                        };
                        Operand::Int(*value, ty)
                    }
                    busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                    busty_resolve::ImportedOperand::Unit => Operand::Unit,
                };
                block.statements.push(Statement::Assign(Local(*to), Rvalue::StrToString(value)));
            }
            busty_resolve::ImportedOp::OptionSome { to, value } => {
                let value = match value {
                    busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                    busty_resolve::ImportedOperand::Int { value, ty } => {
                        let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                            return Err(format!("an option's value type `{}` does not settle at this instantiation", ty.name()));
                        };
                        Operand::Int(*value, ty)
                    }
                    busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                    busty_resolve::ImportedOperand::Unit => Operand::Unit,
                };
                block.statements.push(Statement::Assign(Local(*to), Rvalue::OptionSome(value)));
            }
            busty_resolve::ImportedOp::Heap { to, value } => {
                let value = match value {
                    busty_resolve::ImportedOperand::Local(at) => Operand::Copy(Local(*at)),
                    busty_resolve::ImportedOperand::Int { value, ty } => {
                        let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                            return Err(format!("a boxed value type `{}` does not settle at this instantiation", ty.name()));
                        };
                        Operand::Int(*value, ty)
                    }
                    busty_resolve::ImportedOperand::FnAddr(def) => Operand::FnAddr(*def),
                    busty_resolve::ImportedOperand::Unit => Operand::Unit,
                };
                block.statements.push(Statement::Assign(Local(*to), Rvalue::Heap(value)));
            }
            busty_resolve::ImportedOp::OptionNone { to, elem } => {
                let Some(elem) = subst_with_closures(res, store, *elem, args_types, closure_map) else {
                    return Err(format!("an option's element type `{}` does not settle at this instantiation", elem.name()));
                };
                let Some(elem) = busty_store::ElemTy::of(store, elem) else {
                    return Err(format!("an option's element type `{}` is not an element type", elem.name()));
                };
                block.statements.push(Statement::Assign(Local(*to), Rvalue::OptionNone { elem }));
            }
            busty_resolve::ImportedOp::OptionTag { to, from, deref, field, negated } => {
                block.statements.push(Statement::Assign(
                    Local(*to),
                    Rvalue::OptionTag { value: carried_place(*from, *deref, *field), negated: *negated },
                ));
            }
            busty_resolve::ImportedOp::OptionPayload { to, from, deref, field } => {
                block.statements.push(Statement::Assign(
                    Local(*to),
                    Rvalue::OptionPayload(carried_place(*from, *deref, *field)),
                ));
            }
            busty_resolve::ImportedOp::OptionAsRef { to, from, deref, field } => {
                block.statements.push(Statement::Assign(
                    Local(*to),
                    Rvalue::OptionAsRef(carried_place(*from, *deref, *field)),
                ));
            }
            busty_resolve::ImportedOp::Inert { from, deref, field } => {
                block.statements.push(Statement::Inert(carried_place(*from, *deref, *field)));
            }
            busty_resolve::ImportedOp::IntMethod { to, op, value, arg, arg2 } => {
                let op = match op.as_str() {
                    "checked_add" => busty_mir::IntMethod::CheckedAdd,
                    other => return Err(format!("an integer method this build does not spell (`{other}`)")),
                };
                let mut operand = |operand: &busty_resolve::ImportedOperand| -> Result<Operand, String> {
                    match operand {
                        busty_resolve::ImportedOperand::Local(at) => Ok(Operand::Copy(Local(*at))),
                        busty_resolve::ImportedOperand::Int { value, ty } => {
                            let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                                return Err(format!("an operand's type `{}` does not settle at this instantiation", ty.name()));
                            };
                            Ok(Operand::Int(*value, ty))
                        }
                        busty_resolve::ImportedOperand::FnAddr(def) => Ok(Operand::FnAddr(*def)),
                        busty_resolve::ImportedOperand::Unit => Ok(Operand::Unit),
                    }
                };
                let value = operand(value)?;
                let arg = match arg {
                    Some(item) => Some(operand(item)?),
                    None => None,
                };
                let arg2 = match arg2 {
                    Some(item) => Some(operand(item)?),
                    None => None,
                };
                block.statements.push(Statement::Assign(Local(*to), Rvalue::IntMethod { op, value, arg, arg2 }));
            }
            busty_resolve::ImportedOp::PanicFrame { to } => {
                block.statements.push(Statement::Assign(Local(*to), Rvalue::Call { callee: Callee::PanicFrame, args: Vec::new() }));
            }
            busty_resolve::ImportedOp::PanicNote { to } => {
                block.statements.push(Statement::Assign(Local(*to), Rvalue::Call { callee: Callee::PanicNote, args: Vec::new() }));
            }
            busty_resolve::ImportedOp::InertPath { from, place } => {
                let mut projections = Vec::new();
                if !place.is_empty() && place != "-" {
                    for part in place.split('.') {
                        match part {
                            "d" => projections.push(busty_mir::Projection::Deref),
                            _ => match part.strip_prefix('f').and_then(|text| text.parse::<u32>().ok()) {
                                Some(index) => projections.push(busty_mir::Projection::Field(index)),
                                None => return Err(format!("a carried place names an unknown projection `{part}`")),
                            },
                        }
                    }
                }
                block.statements.push(Statement::Inert(busty_mir::Place { local: Local(*from), projections }));
            }
            busty_resolve::ImportedOp::FreeBox { from, deref, field } => {
                block.statements.push(Statement::FreeBox(carried_place(*from, *deref, *field)));
            }
            busty_resolve::ImportedOp::Binary { to, op, left, right } => {
                let Some(symbol) = bin_op(op) else {
                    return Err(format!("an operator this build does not spell (`{op}`)"));
                };
                let mut operand = |operand: &busty_resolve::ImportedOperand| -> Result<Operand, String> {
                    match operand {
                        busty_resolve::ImportedOperand::Local(at) => Ok(Operand::Copy(Local(*at))),
                        busty_resolve::ImportedOperand::Int { value, ty } => {
                            let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
                                return Err(format!("an operand's type `{}` does not settle at this instantiation", ty.name()));
                            };
                            Ok(Operand::Int(*value, ty))
                        }
                        busty_resolve::ImportedOperand::FnAddr(def) => Ok(Operand::FnAddr(*def)),
                        busty_resolve::ImportedOperand::Unit => Ok(Operand::Unit),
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
        busty_resolve::ImportedTerm::Return(Some(busty_resolve::ImportedOperand::Unit)) => Terminator::Return(Some(Operand::Unit)),
        busty_resolve::ImportedTerm::Return(Some(busty_resolve::ImportedOperand::FnAddr(def))) => Terminator::Return(Some(Operand::FnAddr(*def))),
        busty_resolve::ImportedTerm::Return(Some(busty_resolve::ImportedOperand::Int { value, ty })) => {
            let Some(ty) = subst_with_closures(res, store, *ty, args_types, closure_map) else {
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
    // The frame's unwind walk, in the declaring crate's order: a panic raised after
    // the body took ownership of a value frees it here, and one raised after the
    // body gave it away reads the flag the carried statements cleared and skips it.
    let unwind = imported
        .releases
        .iter()
        .map(|release| busty_mir::UnwindEntry {
            local: Local(release.local),
            flag: release.flag.map(Local),
            from: release.from.map(Local),
        })
        .collect();
    let mut globals = Vec::with_capacity(imported.globals.len());
    for (local, data) in &imported.globals {
        let Some(ty) = locals.get(*local as usize).copied() else {
            return Err(format!("a static local {local} the carried body does not hold"));
        };
        let id = store.globals.len() as u32;
        let row = store.add_global(busty_store::Global {
            def: 0x8000_0000 | id,
            ty,
            value: std::rc::Rc::new(data.clone()),
            promoted: 0,
        });
        globals.push((Local(*local), row));
    }
    Ok(busty_mir::MirBody {
        owner,
        ret,
        locals,
        globals,
        params: imported.params,
        blocks,
        literals,
        consts,
        unwind,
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

/// The locals this frame could still be holding when it leaves: a **may**-analysis,
/// the exact form of the question the release rule asks.
///
/// The release rule needs this, and the reason it is liveness rather than "did every
/// path give it away" is a **lowering temporary**: `if flag { sink(owned) }` lowers to
/// a move into a temporary `t` and a call that hands `t` on, and `t` owns on the path
/// that took the call and was never built on the path that did not. No path leaves
/// the frame holding it, and asked the other way the answer is no — so a body with
/// one call under an `if` was refused over a local the library never wrote.
///
/// `In[b]` is the union of the predecessors' exits (parameters hold their value at
/// entry, an unreachable block holds nothing), a statement that writes a local puts
/// it in, and one that gives it away takes it out — a move, a by-value argument, a
/// by-value receiver, or a release of the whole local. A local not held at any
/// return is a local this frame owes no release, whatever the paths did inside it.
fn possibly_held_at_exit(imported: &ImportedBody, store: &Store, res: &busty_resolve::Resolution, locals: &[Ty]) -> Vec<bool> {
    let count = imported.locals.len();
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
    let mut entry = vec![false; count];
    for param in 0..(imported.params as usize).min(count) {
        entry[param] = true;
    }
    let edge_out = |at: usize, target: usize, output: &[Vec<bool>]| -> Vec<bool> {
        let mut out = output[at].clone();
        let block = &imported.blocks[at];
        if let busty_resolve::ImportedTerm::Switch { cond, then_bb, else_bb } = &block.term {
            for op in block.ops.iter().rev() {
                if let busty_resolve::ImportedOp::OptionTag { to, from, negated, .. } = op {
                    if to == cond {
                        let none = if *negated { *then_bb } else { *else_bb };
                        if none as usize == target {
                            if let Some(slot) = out.get_mut(*from as usize) {
                                *slot = false;
                            }
                        }
                        break;
                    }
                }
                if let busty_resolve::ImportedOp::Binary { to, op, left, right } = op {
                    if to != cond || (op != "==" && op != "!=") {
                        continue;
                    }
                    let pair = match (left, right) {
                        (busty_resolve::ImportedOperand::Local(local), busty_resolve::ImportedOperand::Int { value, .. }) => Some((*local, *value)),
                        (busty_resolve::ImportedOperand::Int { value, .. }, busty_resolve::ImportedOperand::Local(local)) => Some((*local, *value)),
                        _ => None,
                    };
                    let Some((disc_local, variant)) = pair else { continue };
                    let Some(from) = block.ops.iter().rev().find_map(|op| match op {
                        busty_resolve::ImportedOp::Disc { to, from, deref: false, field: None } if *to == disc_local => Some(*from),
                        _ => None,
                    }) else {
                        continue;
                    };
                    let takes_equal = (*op == "==" && target == *then_bb as usize)
                        || (*op == "!=" && target == *else_bb as usize);
                    if !takes_equal || variant < 0 {
                        continue;
                    }
                    let actual = locals.get(from as usize).copied().unwrap_or(Ty::Unit);
                    let Some((def, args)) = res.decompose(actual) else { continue };
                    let owns = res
                        .adt(def)
                        .and_then(|adt| adt.variants.get(variant as usize))
                        .is_some_and(|v| {
                            v.fields.iter().any(|field| {
                                let field_ty = match field.ty {
                                    Ty::Param(index) => args.get(index as usize).copied().unwrap_or(field.ty),
                                    other => other,
                                };
                                may_own(store, res, field_ty)
                            })
                        });
                    if !owns {
                        if let Some(slot) = out.get_mut(from as usize) {
                            *slot = false;
                        }
                    }
                }
            }
            // A `Result` match on its discriminant: on the branch selecting a
            // variant with no owning payload, the temporary holds nothing to drop.
            if *then_bb as usize == target {
                let discriminant = block.ops.iter().find_map(|op| match op {
                    busty_resolve::ImportedOp::Binary { to, op, left, right }
                        if to == cond
                            && op == "=="
                            && matches!(right, busty_resolve::ImportedOperand::Int { value: 0, .. }) =>
                    {
                        match left {
                            busty_resolve::ImportedOperand::Local(disc) => Some(*disc),
                            _ => None,
                        }
                    }
                    _ => None,
                });
                if let Some(disc) = discriminant {
                    if let Some(busty_resolve::ImportedOp::Disc { from, .. }) = block
                        .ops
                        .iter()
                        .find(|op| matches!(op, busty_resolve::ImportedOp::Disc { to, .. } if *to == disc))
                    {
                        let empty_variant = match imported.locals.get(*from as usize).copied() {
                            Some(Ty::Adt(def)) => res.adt(def).is_some_and(|adt| {
                                adt.variants
                                    .first()
                                    .is_some_and(|variant| variant.fields.iter().all(|field| !may_own(store, res, field.ty)))
                            }),
                            _ => false,
                        };
                        if empty_variant {
                            if let Some(slot) = out.get_mut(*from as usize) {
                                *slot = false;
                            }
                        }
                    }
                }
            }
        }
        out
    };
    let mut input: Vec<Vec<bool>> = vec![vec![false; count]; imported.blocks.len()];
    input[0] = entry;
    let mut output: Vec<Vec<bool>> = vec![vec![false; count]; imported.blocks.len()];
    output[0] = held_after(imported, store, res, 0, &input[0]);
    loop {
        let mut changed = false;
        for at in 1..imported.blocks.len() {
            let mut held = vec![false; count];
            for pred in &preds[at] {
                let out = edge_out(*pred, at, &output);
                for (slot, there) in held.iter_mut().zip(&out) {
                    *slot = *slot || *there;
                }
            }
            if input[at] != held {
                input[at] = held;
                changed = true;
            }
        }
        for at in 0..imported.blocks.len() {
            let out = held_after(imported, store, res, at, &input[at]);
            if output[at] != out {
                output[at] = out;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let mut held = vec![false; count];
    for (at, block) in imported.blocks.iter().enumerate() {
        if !matches!(block.term, busty_resolve::ImportedTerm::Return(_)) {
            continue;
        }
        let returned = match &block.term {
            busty_resolve::ImportedTerm::Return(Some(busty_resolve::ImportedOperand::Local(local))) => Some(*local),
            _ => None,
        };
        for (index, (slot, there)) in held.iter_mut().zip(&output[at]).enumerate() {
            if Some(index as u32) == returned {
                continue;
            }
            *slot = *slot || *there;
        }
    }
    held
}

/// One block's exit from its entry, walked in the order the statements run.
fn held_after(imported: &ImportedBody, store: &Store, res: &busty_resolve::Resolution, at: usize, entering: &[bool]) -> Vec<bool> {
    fn give(held: &mut [bool], local: u32) {
        if let Some(slot) = held.get_mut(local as usize) {
            *slot = false;
        }
    }
    fn took(held: &mut [bool], to: u32) {
        if let Some(slot) = held.get_mut(to as usize) {
            *slot = true;
        }
    }
    let mut held = entering.to_vec();
    // A receiver temporary copied out of a dereference (`*self` as a method's
    // `self_local`) is a borrow of the place, not a value this frame owns; its
    // id is carried through the one `move` that puts it in the call.
    let mut deref_copies = vec![false; held.len()];
    for op in &imported.blocks[at].ops {
        match op {
            busty_resolve::ImportedOp::Cast { to, value, .. } => {
                took(&mut held, *to);
                if let busty_resolve::ImportedOperand::Local(local) = value {
                    give(&mut held, *local);
                }
            }
            busty_resolve::ImportedOp::IntMethod { to, .. } => took(&mut held, *to),
            busty_resolve::ImportedOp::Copy { to, .. }
            | busty_resolve::ImportedOp::FnAddr { to, .. }
            | busty_resolve::ImportedOp::Borrow { to, .. }
            | busty_resolve::ImportedOp::Disc { to, .. }
            | busty_resolve::ImportedOp::Const { to, .. }
            | busty_resolve::ImportedOp::AssocConst { to, .. }
            | busty_resolve::ImportedOp::IntrinsicCall { to, .. }
            | busty_resolve::ImportedOp::MakeStr { to, .. }
            | busty_resolve::ImportedOp::StrLit { to, .. }
            | busty_resolve::ImportedOp::BytesLit { to, .. }
            | busty_resolve::ImportedOp::ConstLit { to, .. }
            | busty_resolve::ImportedOp::ArrayLit { to, .. }
            | busty_resolve::ImportedOp::MakeSlice { to, .. }
            | busty_resolve::ImportedOp::StringView { to, .. }
            | busty_resolve::ImportedOp::Unit { to }
            | busty_resolve::ImportedOp::Binary { to, .. }
            | busty_resolve::ImportedOp::IntMethod { to, .. }
            | busty_resolve::ImportedOp::Closure { to, .. }
            | busty_resolve::ImportedOp::OptionNone { to, .. }
            | busty_resolve::ImportedOp::OptionTag { to, .. }
            | busty_resolve::ImportedOp::OptionAsRef { to, .. }
            | busty_resolve::ImportedOp::Panic { to, .. }
            | busty_resolve::ImportedOp::PanicFrame { to }
            | busty_resolve::ImportedOp::PanicNote { to } => took(&mut held, *to),
            // Reading the payload out of an `Option` moves its one owning value
            // into the destination, leaving nothing for the option local to hold.
            busty_resolve::ImportedOp::OptionPayload { to, from, .. } => {
                took(&mut held, *to);
                give(&mut held, *from);
            }
            busty_resolve::ImportedOp::Deref { to, .. } => {
                took(&mut held, *to);
                if let Some(slot) = deref_copies.get_mut(*to as usize) {
                    *slot = true;
                }
            }
            // `Some(v)` stores the operand in the option: the local it was read
            // from no longer holds it. Without this the value is counted as left
            // behind at the return and the instantiation is refused as a leak
            // (proc-macro2's `Literal::subspan` returns `Some(Span::_new(…))`).
            busty_resolve::ImportedOp::StrToString { to, .. } => {
                took(&mut held, *to);
            }
            busty_resolve::ImportedOp::OptionSome { to, value } => {
                took(&mut held, *to);
                if let busty_resolve::ImportedOperand::Local(local) = value {
                    give(&mut held, *local);
                }
            }
            busty_resolve::ImportedOp::Heap { to, value } => {
                took(&mut held, *to);
                if let busty_resolve::ImportedOperand::Local(local) = value {
                    give(&mut held, *local);
                }
            }
            // A read that moves a field out of an enum with at most one payload
            // per variant leaves the local's variant with nothing owning: the
            // `tri!` match on `Result<(), E>` reads `Ok`'s unit or `Err`'s error
            // and returns, so the temporary is not left behind by any path.
            busty_resolve::ImportedOp::Read { to, from, deref, field } => {
                took(&mut held, *to);
                if !deref && field.is_some() {
                    let payload_only = match imported.locals.get(*from as usize).copied() {
                        Some(Ty::Adt(def)) => res
                            .adt(def)
                            .is_some_and(|adt| adt.variants.len() > 1 && adt.variants.iter().all(|variant| variant.fields.len() <= 1)),
                        _ => false,
                    };
                    if payload_only {
                        give(&mut held, *from);
                    }
                }
            }
            busty_resolve::ImportedOp::Inert { from, deref, field } => {
                if !deref && field.is_none() {
                    give(&mut held, *from);
                }
            }
            busty_resolve::ImportedOp::InertPath { from, place } => {
                if place.is_empty() || place == "-" {
                    give(&mut held, *from);
                }
            }
            busty_resolve::ImportedOp::FreeBox { from, deref, field } => {
                if !deref && field.is_none() {
                    give(&mut held, *from);
                }
            }
            busty_resolve::ImportedOp::ClosureCall { to, callee, args } => {
                took(&mut held, *to);
                give(&mut held, *callee);
                for arg in args {
                    if let busty_resolve::ImportedOperand::Local(local) = arg {
                        give(&mut held, *local);
                    }
                }
            }
            busty_resolve::ImportedOp::AssocFn { to, .. } => took(&mut held, *to),
            busty_resolve::ImportedOp::FnPtrCall { to, callee, args } => {
                took(&mut held, *to);
                if let busty_resolve::ImportedOperand::Local(local) = callee {
                    give(&mut held, *local);
                }
                for arg in args {
                    if let busty_resolve::ImportedOperand::Local(local) = arg {
                        give(&mut held, *local);
                    }
                }
            }
            busty_resolve::ImportedOp::Move { to, from } => {
                took(&mut held, *to);
                give(&mut held, *from);
                if deref_copies.get(*from as usize).copied().unwrap_or(false) {
                    if let Some(slot) = deref_copies.get_mut(*to as usize) {
                        *slot = true;
                    }
                }
            }
            busty_resolve::ImportedOp::Call { to, args, .. } => {
                took(&mut held, *to);
                for arg in args {
                    if let busty_resolve::ImportedOperand::Local(local) = arg {
                        give(&mut held, *local);
                    }
                }
            }
            busty_resolve::ImportedOp::VtableCall { to, args, .. } => {
                took(&mut held, *to);
                for arg in args {
                    if let busty_resolve::ImportedOperand::Local(local) = arg {
                        give(&mut held, *local);
                    }
                }
            }
            busty_resolve::ImportedOp::MethodCall { to, self_local, autoref, args, .. } => {
                took(&mut held, *to);
                if autoref.is_none() || deref_copies.get(*self_local as usize).copied().unwrap_or(false) {
                    give(&mut held, *self_local);
                }
                for arg in args {
                    if let busty_resolve::ImportedOperand::Local(local) = arg {
                        give(&mut held, *local);
                    }
                }
            }
            busty_resolve::ImportedOp::TraitAssocCall { to, args, .. } => {
                took(&mut held, *to);
                for arg in args {
                    if let busty_resolve::ImportedOperand::Local(local) = arg {
                        give(&mut held, *local);
                    }
                }
            }
            busty_resolve::ImportedOp::VecNew { to, .. } => took(&mut held, *to),
            busty_resolve::ImportedOp::SliceRange { to, .. } | busty_resolve::ImportedOp::ElementRef { to, .. } | busty_resolve::ImportedOp::Unary { to, .. } => took(&mut held, *to),
            busty_resolve::ImportedOp::VecWithCapacity { to, cap, .. } => {
                took(&mut held, *to);
                if let busty_resolve::ImportedOperand::Local(local) = cap {
                    give(&mut held, *local);
                }
            }
            busty_resolve::ImportedOp::Push { value, .. } => {
                if let busty_resolve::ImportedOperand::Local(local) = value {
                    give(&mut held, *local);
                }
            }
            busty_resolve::ImportedOp::Insert { value, .. } => give(&mut held, *value),
            busty_resolve::ImportedOp::Remove { to, .. } => took(&mut held, *to),
            // A bound call's arguments are bare locals, and its receiver is the local
            // itself when the declaration takes it by value.
            busty_resolve::ImportedOp::BoundCall { to, self_local, autoref, args, .. } => {
                took(&mut held, *to);
                if autoref.is_none() || deref_copies.get(*self_local as usize).copied().unwrap_or(false) {
                    give(&mut held, *self_local);
                }
                for arg in args {
                    if let busty_resolve::ImportedOperand::Local(local) = arg {
                        give(&mut held, *local);
                    }
                }
            }
            // A non-`Copy` cast moves its operand: boxing a concrete iterator
            // and unsizing it to the trait object the returned struct holds left
            // the box counted as still owned at the return.
            busty_resolve::ImportedOp::Cast { to, value, .. } => {
                took(&mut held, *to);
                if let busty_resolve::ImportedOperand::Local(local) = value {
                    give(&mut held, *local);
                }
            }
            busty_resolve::ImportedOp::Len { to, .. } | busty_resolve::ImportedOp::BTreeWalkNew { to, .. } => took(&mut held, *to),
            busty_resolve::ImportedOp::Index { to, .. } => took(&mut held, *to),
            busty_resolve::ImportedOp::Store { value, .. } | busty_resolve::ImportedOp::StorePath { value, .. } => {
                if let busty_resolve::ImportedOperand::Local(local) = value {
                    give(&mut held, *local);
                }
            }
            busty_resolve::ImportedOp::ClosureEnv { to, env, .. } => {
                took(&mut held, *to);
                give(&mut held, *env);
            }
            busty_resolve::ImportedOp::Aggregate { to, fields, .. } => {
                took(&mut held, *to);
                for field in fields {
                    if let busty_resolve::ImportedOperand::Local(local) = field {
                        give(&mut held, *local);
                    }
                }
            }
            busty_resolve::ImportedOp::BorrowPath { to, .. } | busty_resolve::ImportedOp::ReadPath { to, .. } => took(&mut held, *to),
            busty_resolve::ImportedOp::PushPath { value, .. } => {
                if let busty_resolve::ImportedOperand::Local(local) = value {
                    give(&mut held, *local);
                }
            }
            // A release of the whole local is the last thing that local was holding.
            busty_resolve::ImportedOp::Drop { from, deref, field, .. } => {
                if !deref && field.is_none() {
                    give(&mut held, *from);
                }
            }
        }
    }
    held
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

/// Infer a trait method's own generic arguments from the carried call's argument
/// local types when the record had no explicit `boundtys` list.
fn infer_method_type_args(
    res: &busty_resolve::Resolution,
    store: &mut Store,
    trait_def: DefId,
    method_name: &str,
    locals: &[Ty],
    written: &[busty_resolve::ImportedOperand],
    result: Option<Ty>,
) -> Option<Vec<Ty>> {
    let decl = res.trait_of(trait_def)?;
    let method = decl
        .methods
        .iter()
        .chain(decl.declared_methods.iter())
        .find(|method| method.name == method_name)?;
    if method.own_params.is_empty() {
        return Some(Vec::new());
    }
    let own_offset = res.params(trait_def).len() as u32;
    let mut inferred: Vec<Option<Ty>> = vec![None; method.own_params.len()];
    for (param, arg) in method.params.iter().zip(written.iter()) {
        let actual = match arg {
            busty_resolve::ImportedOperand::Local(local) => *locals.get(*local as usize)?,
            busty_resolve::ImportedOperand::Int { ty, .. } => *ty,
            busty_resolve::ImportedOperand::FnAddr(def) => Ty::FnItem(*def),
            busty_resolve::ImportedOperand::Unit => Ty::Unit,
        };
        match *param {
            Ty::Param(index) if index >= own_offset => {
                let slot = inferred.get_mut((index - own_offset) as usize)?;
                *slot = Some(actual);
            }
            Ty::ParamRef { index, mutable } if index >= own_offset => {
                let pointee = match actual {
                    Ty::Ref { def, mutable: m } if m == mutable => Ty::Adt(def),
                    Ty::AppRef { app, mutable: m } if m == mutable => Ty::App(app),
                    Ty::PrimRef { elem, mutable: m } if m == mutable => elem.ty(store),
                    Ty::ParamRef { index, mutable: m } if m == mutable => Ty::Param(index),
                    Ty::RefTo { pointee, mutable: m } if m == mutable => *store.pointees.get(pointee as usize)?,
                    Ty::RawPtr { elem, mutable: m } if m == mutable => elem.ty(store),
                    _ => return None,
                };
                let slot = inferred.get_mut((index - own_offset) as usize)?;
                *slot = Some(pointee);
            }
            _ => {}
        }
    }
    if inferred.iter().any(|slot| slot.is_none()) {
        if let Some(result) = result {
            infer_method_shape(res, method.ret, result, own_offset, &mut inferred);
        }
    }
    if method_name == "collect_map" && inferred.iter().any(|slot| slot.is_none()) {
        for arg in written {
            let actual = match arg {
                busty_resolve::ImportedOperand::Local(local) => *locals.get(*local as usize)?,
                busty_resolve::ImportedOperand::Int { ty, .. } => *ty,
                busty_resolve::ImportedOperand::FnAddr(def) => Ty::FnItem(*def),
                busty_resolve::ImportedOperand::Unit => Ty::Unit,
            };
            let Ty::Ref { def, mutable: false } = actual else { continue };
            let Some((template, args)) = res.decompose(Ty::Adt(def)) else { continue };
            if !matches!(
                res.builtin_kind(template),
                Some((busty_store::BuiltinKind::BTreeMap, _))
            ) {
                continue;
            }
            let (Some(key), Some(value)) = (args.first().copied(), args.get(1).copied()) else { continue };
            let pair = (busty_resolve::referenced(store, key, false), busty_resolve::referenced(store, value, false));
            let (Some(key_ref), Some(value_ref)) = pair else { continue };
            let missing: Vec<usize> =
                inferred.iter().enumerate().filter_map(|(at, slot)| slot.is_none().then_some(at)).collect();
            if missing.len() >= 2 {
                inferred[missing[0]] = Some(key_ref);
                inferred[missing[1]] = Some(value_ref);
            }
        }
    }
    inferred.into_iter().collect()
}

fn infer_call_type_args(
    res: &busty_resolve::Resolution,
    store: &Store,
    def: DefId,
    locals: &[Ty],
    args: &[busty_resolve::ImportedOperand],
    result: Option<Ty>,
) -> Option<Vec<Ty>> {
    let sig = res.sig(def)?;
    let count = res.params(def).len();
    if count == 0 {
        return Some(Vec::new());
    }
    let mut inferred: Vec<Option<Ty>> = vec![None; count];
    for (formal, arg) in sig.params.iter().zip(args.iter()) {
        let actual = match arg {
            busty_resolve::ImportedOperand::Local(local) => *locals.get(*local as usize)?,
            busty_resolve::ImportedOperand::Int { ty, .. } => *ty,
            busty_resolve::ImportedOperand::FnAddr(def) => Ty::FnItem(*def),
            busty_resolve::ImportedOperand::Unit => Ty::Unit,
        };
        match *formal {
            Ty::Param(index) => {
                let slot = inferred.get_mut(index as usize)?;
                if slot.is_none() {
                    *slot = Some(actual);
                }
            }
            Ty::ParamRef { index, mutable } => {
                let pointee = match actual {
                    Ty::Ref { def, mutable: m } if m == mutable => Ty::Adt(def),
                    Ty::AppRef { app, mutable: m } if m == mutable => Ty::App(app),
                    Ty::PrimRef { elem, mutable: m } if m == mutable => elem.ty(store),
                    Ty::ParamRef { index, mutable: m } if m == mutable => Ty::Param(index),
                    Ty::RefTo { pointee, mutable: m } if m == mutable => *store.pointees.get(pointee as usize)?,
                    Ty::RawPtr { elem, mutable: m } if m == mutable => elem.ty(store),
                    _ => return None,
                };
                let slot = inferred.get_mut(index as usize)?;
                if slot.is_none() {
                    *slot = Some(pointee);
                }
            }
            _ => infer_method_shape(res, *formal, actual, 0, &mut inferred),
        }
    }
    if inferred.iter().any(|slot| slot.is_none()) {
        if let Some(result) = result {
            infer_method_shape(res, sig.ret, result, 0, &mut inferred);
        }
    }
    inferred.into_iter().collect()
}

/// Fill method type parameters that appear only in the answer (`try_for_each`'s
/// `E` in `Result<(), E>`) from the local the call's result is assigned to.
fn infer_method_shape(res: &busty_resolve::Resolution, shape: Ty, actual: Ty, own_offset: u32, inferred: &mut [Option<Ty>]) {
    if let Ty::Param(index) = shape {
        if index >= own_offset {
            if let Some(slot) = inferred.get_mut((index - own_offset) as usize) {
                if slot.is_none() {
                    *slot = Some(actual);
                }
            }
        }
        return;
    }
    if let (Some((shape_def, shape_args)), Some((actual_def, actual_args))) = (res.decompose(shape), res.decompose(actual)) {
        if shape_def == actual_def && shape_args.len() == actual_args.len() {
            for (shape_arg, actual_arg) in shape_args.into_iter().zip(actual_args) {
                infer_method_shape(res, shape_arg, actual_arg, own_offset, inferred);
            }
        }
    }
}

/// The type `&T` (or `&mut T`) is for the receiver `ty` names, in the spelling this
/// build borrows a place with: a declared type is a `Ty::Ref` by its def, a scalar,
/// a `bool` or a `char` is a `Ty::PrimRef`, and anything else is the thin reference
/// the `RefTo` row holds. `None` for a shape whose reference this build cannot form.
fn reference_to(store: &mut Store, ty: Ty, mutable: bool) -> Option<Ty> {
    match ty {
        Ty::StrPointee => Some(if mutable { Ty::StrMut } else { Ty::Str }),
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

/// Whether this carried assignment builds the shipped `core::array::IntoIter`
/// from the array it walked: the template's `into_iter()` was the identity the
/// projection lowering gives a parameter, and at this instantiation the receiver
/// is a concrete array whose iterator is the two-field value.
fn array_into_iter_conversion(res: &busty_resolve::Resolution, locals: &[Ty], to: u32, from: u32) -> bool {
    let Some(def) = res.builtins.array_into_iter else { return false };
    let target = locals.get(to as usize).copied();
    let source = locals.get(from as usize).copied();
    target.is_some_and(|ty| res.decompose(ty).is_some_and(|(template, _)| template == def))
        && matches!(source, Some(Ty::Array { .. } | Ty::ArrayParam { .. }))
}

/// Whether a carried `into_iter` on a shared reference to one of the shipped
/// sorted maps asks for its borrowed walk: the body moves the reference into a
/// local of `btree_map::Iter` type, and the walk has to be built from the table
/// place rather than copied from the reference's bit pattern.
fn btree_ref_into_iter_walk(res: &busty_resolve::Resolution, store: &Store, actual: Ty, want: Ty) -> bool {
    let Ty::Ref { def, mutable: false } = actual else { return false };
    let Some((table, _)) = res.decompose(Ty::Adt(def)) else { return false };
    if !matches!(res.builtin_kind(table), Some((busty_store::BuiltinKind::BTreeMap, _))) {
        return false;
    }
    let Ty::Adt(want_def) = want else { return false };
    let Some((template, _)) = res.decompose(Ty::Adt(want_def)) else { return false };
    store.def_name(template) == Some("Iter")
        && res.module_name(res.module_of(template)) == "std::collections::btree_map"
}

/// Whether a type may hold storage of its own, so that a frame which does not
/// release it leaks. Conservative on purpose: a struct is treated as owning
/// (a `Drop` impl, or a field that owns, is not visible in a layout alone), so a
/// body that leaves one behind is refused rather than carried.
fn may_own(store: &Store, res: &busty_resolve::Resolution, ty: Ty) -> bool {
    fn walk(store: &Store, res: &busty_resolve::Resolution, ty: Ty, seen: &mut std::collections::HashSet<DefId>) -> bool {
        match ty {
            Ty::Vec { .. } | Ty::String | Ty::Box { .. } => true,
            Ty::Option { elem } => match elem {
                busty_store::ElemTy::Vec(_)
                | busty_store::ElemTy::String
                | busty_store::ElemTy::Box(_) => true,
                other => walk(store, res, other.ty(store), seen),
            },
            Ty::Adt(def) => {
                if res.builtin_is_released(def) || res.drop_method(ty).is_some() {
                    return true;
                }
                if !seen.insert(def) {
                    return false;
                }
                match res.adt(def) {
                    Some(adt) => adt
                        .variants
                        .iter()
                        .flat_map(|variant| variant.fields.iter())
                        .any(|field| walk(store, res, field.ty, seen)),
                    None => false,
                }
            }
            _ => false,
        }
    }
    walk(store, res, ty, &mut std::collections::HashSet::new())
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
            releases: Vec::new(),
            closures: Vec::new(),
            globals: Vec::new(),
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
