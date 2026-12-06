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

use busty_diag::{Code, Diags};
use busty_resolve::Resolution;
use busty_span::{Footprint, Span};
use busty_store::{BodyId, DefId, Store};

/// What a body's check produced, and what MIR construction consumes. It is
/// dropped as soon as the body's MIR exists.
pub struct CheckedBody {
    pub owner: DefId,
    pub body: BodyId,
    pub ty: busty_store::TyId,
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
    let _ = (res, coherence);
    let row = store.bodies.get(body as usize)?;
    let owner = row.owner;
    diags.error(
        Code::NOT_BUILT,
        Span::DUMMY,
        format!("type inference for body {body} of def {owner} is not implemented in this build"),
    );
    None
}
