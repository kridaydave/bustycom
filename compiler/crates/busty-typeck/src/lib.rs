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
//! What this check covers today is exactly one shape, and it says so rather than
//! passing anything else: a function with no parameters, no generics and no
//! return type whose every statement is `println!` of one string literal. Every
//! other statement, signature or item it meets is a **coded refusal**
//! (`BUSTY002`, or `E0580` for a `main` with a return type) — a false acceptance
//! corrupts a program, so a gap in the checker is never expressed as a pass.

use busty_diag::{Code, Diags};
use busty_resolve::Resolution;
use busty_span::{Footprint, Span};
use busty_store::{def_sig, hir_kind, BodyId, DefId, Store, StrId};

/// What a body's check produced, and what MIR construction consumes. It is
/// dropped as soon as the body's MIR exists.
pub struct CheckedBody {
    pub owner: DefId,
    pub body: BodyId,
    pub ty: busty_store::TyId,
    /// The body's statements, typed and resolved. This is the whole of what
    /// survives a body's check.
    pub stmts: Vec<CheckedStmt>,
}

/// One checked statement. The slice's only form is a print of one literal.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CheckedStmt {
    Println { lit: StrId },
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
        index.insert(impl_row.self_ty as u64, i as DefId, impl_row.trait_ty, span);
    }
    index
}

fn refusal(diags: &mut Diags, span: Span, what: &str) {
    diags.error(
        Code::UNSUPPORTED,
        span,
        format!("{what} is not implemented in this build; this compiler type-checks a function with no parameters, no generics and no return type whose statements are `println!` of one string literal"),
    );
}

/// Check one body against the complete registration and the coherence index.
/// Returns `None` when the body is not checkable yet, with a coded diagnostic:
/// a deferral is an error, never an acceptance.
pub fn check_body(
    store: &mut Store,
    res: &Resolution,
    coherence: &CoherenceIndex,
    body: BodyId,
    diags: &mut Diags,
) -> Option<CheckedBody> {
    let _ = coherence;
    let row = store.bodies.get(body as usize)?.clone();
    let def = store.defs.get(row.owner as usize)?.clone();
    let is_main = res.main == Some(row.owner);
    let item_span = Span::new(def.file, def.span_lo, 0);

    // Every one of these is carried from the source and refused here rather than
    // dropped: an attribute decides which items exist and a qualifier decides what
    // calling the function means, so discarding either compiles a program rustc
    // rejects.
    for (bit, what) in [
        (def_sig::ATTRS, "a function attribute (`#[…]`)"),
        (def_sig::UNSAFE, "an `unsafe fn`"),
        (def_sig::ABI, "an `extern` function"),
        (def_sig::CONST, "a `const fn`"),
        (def_sig::ASYNC, "an `async fn`"),
        (def_sig::PARAMS, "a function parameter"),
    ] {
        if def.sig & bit != 0 {
            refusal(diags, item_span, what);
            return None;
        }
    }
    if def.sig & def_sig::GENERICS != 0 {
        // One bit, two spellings: a generic parameter list and a `where` clause
        // constrain an item the same way, and the sig byte has no ninth bit.
        refusal(diags, item_span, "a generic parameter or a `where` clause");
        return None;
    }
    if def.sig & def_sig::RET != 0 {
        if is_main {
            diags.error(Code::MAIN_WRONG_TYPE, item_span, "`main` function has a return type; this build requires `fn main()`");
        } else {
            refusal(diags, item_span, "a return type");
        }
        return None;
    }

    let nodes = store.body_nodes(body)?.to_vec();
    let mut stmts = Vec::with_capacity(nodes.len());
    for node in &nodes {
        match node.kind {
            hir_kind::PRINTLN_STMT => stmts.push(CheckedStmt::Println { lit: node.def }),
            hir_kind::UNSUPPORTED => {
                let what = store.get_str(node.def).unwrap_or("a statement").to_owned();
                refusal(diags, node.span, &what);
                return None;
            }
            other => {
                let what = format!("HIR node kind {other}");
                refusal(diags, node.span, &what);
                return None;
            }
        }
    }

    let ty = store.unit_ty();
    Some(CheckedBody { owner: row.owner, body, ty, stmts })
}
