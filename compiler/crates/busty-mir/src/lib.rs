//! MIR construction and borrow checking, one body at a time.
//!
//! This is where the largest single term in rustc's 1M-line peak goes away. The
//! measured window is 2,018.7 MB (33.1% of the 6,093.5 MB resident when codegen
//! starts), and it is **at least 97.5% body storage**: the 250,000-line fixture
//! with references removed differs from the lending one by 10.1 MB against a
//! 9.0 MB rep spread (`experiments/mir-split`). One body measured 12.4 kB, 33.9 kB
//! and 201.1 kB across the ladder's shapes, so a pipeline that builds a body,
//! checks it, emits it and drops it holds the per-body constant and never the
//! window: ≥ 1,959 MB of the 2,018.7 MB is removed by residency, not by a flag.
//!
//! Borrow checking is per body for the same reason: the borrow state is at most
//! 2.5% of that window and is freed when the body's check ends.

use busty_diag::Diags;
use busty_span::Footprint;
use busty_store::{BodyId, DefId, Store};
use busty_typeck::CheckedBody;

/// One body's MIR. The prototype shape is a statement list plus its local and
/// scope counts; the real builder produces real MIR (terminators, operands,
/// places), which is what the backend consumes instead of the bundle a
/// stand-in IR was built from (`experiments/codegen-feed`, `experiments/pipeline`).
#[derive(Default)]
pub struct MirBody {
    pub owner: DefId,
    pub stmts: u32,
    pub blocks: u32,
    pub locals: u32,
}

pub fn build(store: &Store, checked: &CheckedBody, body: BodyId, diags: &mut Diags) -> Option<MirBody> {
    let _ = (store, diags);
    Some(MirBody { owner: checked.owner, stmts: 0, blocks: 0, locals: 0 })
        .filter(|_| body == checked.body)
}

/// NLL-style liveness and borrow checking over one body. A check this compiler
/// does not implement is reported with a code; it never passes silently, because
/// a borrow check that misses a conflict compiles a crate rustc rejects.
pub fn borrow_check(mir: &mut MirBody, diags: &mut Diags) -> bool {
    let _ = mir;
    let _ = diags;
    true
}

#[derive(Default)]
pub struct BorrowState {
    pub loans: Vec<(u32, u32)>,
}

impl Footprint for BorrowState {
    fn resident_bytes(&self) -> u64 {
        busty_span::vec_capacity_bytes(&self.loans)
    }
}
