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
use busty_mir::{Local, Operand, Rvalue, Statement, Terminator};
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

/// One block, whose statements this format spells, or the reason it does not.
///
/// The shapes this version carries are the ones a body that only moves its
/// arguments around is made of: a whole local assigned from another whole local,
/// and a return of one. Every other statement and rvalue — a call, a field, a
/// borrow, a drop, an arithmetic step, a second block — is named as unspelled.
fn encode_block(body: &CarriedBody, statements: &[Statement]) -> Result<Vec<busty_meta::BodyOp>, String> {
    let mut ops = Vec::with_capacity(statements.len());
    for statement in statements {
        let (to, rvalue) = match statement {
            Statement::Assign(to, rvalue) => (to, rvalue),
            other => return Err(format!("a statement of shape {} (only a whole-local assignment is carried)", statement_kind(other))),
        };
        let operand = match rvalue {
            Rvalue::Use(operand) => operand,
            other => return Err(format!("an rvalue of shape {} (only a use of a value is carried)", rvalue_kind(other))),
        };
        let from = whole_local(operand).ok_or_else(|| "an operand that is not a value read out of a local".to_owned())?;
        if local_at(body, from).is_none() {
            return Err("a statement that reads a local the body does not declare".to_owned());
        }
        ops.push(busty_meta::BodyOp::Copy { to: to.0, from });
    }
    Ok(ops)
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
    if !mir.panics.is_empty() {
        return Err("a body with a run-time panic site".to_owned());
    }
    if !mir.literals.is_empty() || !mir.consts.is_empty() {
        return Err("a body with a literal or a promoted constant".to_owned());
    }
    let mut locals = Vec::with_capacity(mir.locals.len());
    for ty in mir.locals.iter() {
        let Some(spelled) = spell(*ty, name, store) else {
            return Err("a local whose type the image cannot spell (a tuple, a `Box`, an associated type or a type only the library can name)".to_owned());
        };
        locals.push(spelled);
    }
    let Some(ret) = spell(mir.ret, name, store) else {
        return Err("a return type the image cannot spell".to_owned());
    };
    let mut body = CarriedBody { path: path.to_owned(), params: mir.params, ret, locals, ops: Vec::new(), ret_value: None };
    if mir.blocks.len() != 1 {
        return Err(format!("a body of {} blocks (only one block is carried)", mir.blocks.len()));
    }
    let block = &mir.blocks[0];
    body.ops = encode_block(&body, &block.statements)?;
    match &block.terminator {
        Some(Terminator::Return(None)) => body.ret_value = None,
        Some(Terminator::Return(Some(operand))) => {
            let Some(from) = whole_local(operand) else {
                return Err("a return of something that is not a local".to_owned());
            };
            body.ret_value = Some(busty_meta::BodyOp::Copy { to: 0, from });
        }
        Some(Terminator::Goto(_)) => return Err("a body that ends in a jump".to_owned()),
        Some(Terminator::Switch { .. }) => return Err("a body that ends in a branch".to_owned()),
        Some(Terminator::Unreachable) => return Err("a body that never returns".to_owned()),
        None => return Err("a block with no terminator".to_owned()),
    }
    Ok(body)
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
) -> Option<busty_mir::MirBody> {
    let mut locals = Vec::with_capacity(imported.locals.len());
    for ty in &imported.locals {
        locals.push(res.subst_ty(store, *ty, args)?);
    }
    let ret = res.subst_ty(store, imported.ret, args)?;
    // Every local that owns storage and is *not* the value leaving this frame has
    // to be released by it, and this format carries no release. Refused by name at
    // the instantiation — where the argument types are known and the question has
    // an answer — rather than carried as a body that would leak the library's
    // buffer.
    let leaving = imported.ret_value.map(|op| match op {
        busty_meta::BodyOp::Copy { from, .. } | busty_meta::BodyOp::Move { from, .. } => from,
    });
    for (at, ty) in locals.iter().enumerate() {
        if Some(at as u32) == leaving {
            continue;
        }
        if may_own(*ty) {
            return None;
        }
    }
    let mut block = busty_mir::BasicBlock::default();
    for op in &imported.ops {
        let (to, from) = match op {
            busty_meta::BodyOp::Copy { to, from } | busty_meta::BodyOp::Move { to, from } => (*to, *from),
        };
        block.statements.push(Statement::Assign(Local(to), Rvalue::Use(Operand::Copy(Local(from)))));
    }
    let terminator = match imported.ret_value {
        None => Terminator::Return(None),
        Some(op) => {
            let from = match op {
                busty_meta::BodyOp::Copy { from, .. } | busty_meta::BodyOp::Move { from, .. } => from,
            };
            Terminator::Return(Some(Operand::Copy(Local(from))))
        }
    };
    block.terminator = Some(terminator);
    Some(busty_mir::MirBody {
        owner,
        ret,
        locals,
        globals: Vec::new(),
        params: imported.params,
        blocks: vec![block],
        literals: Vec::new(),
        consts: Vec::new(),
        unwind: Vec::new(),
        panics: Vec::new(),
    })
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
            ops: (0..locals.saturating_sub(1)).map(|at| busty_meta::BodyOp::Copy { to: at as u32 + 1, from: at as u32 }).collect(),
            ret_value: None,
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
