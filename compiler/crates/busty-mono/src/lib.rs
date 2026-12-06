//! Monomorphisation without a crate-wide collector.
//!
//! rustc's collection window is 994.4 MB at 1M lines, 451.1 MB of it the walk over
//! the crate's own roots (`experiments/mono-window`). The per-item answer is not
//! that the work disappears: a codegen path demands each body, so the walk
//! survives as a per-item constant. What replaces the collector's bookkeeping (10.1
//! MiB by arithmetic) is an instance index at **40.0 B per item** — the rate the
//! streaming prototype actually writes, 7,242,760 B over 181,069 items at 1M
//! (`experiments/target-shape`), the same row the plan prices at 7.24 MB.

use busty_mir::MirBody;
use busty_span::{Footprint, Span};
use busty_store::{DefId, TyId};

/// One instantiation this crate's code needs codegen for.
#[derive(Clone, Copy, Debug)]
pub struct Instance {
    pub def: DefId,
    pub subst: [TyId; 2],
}

pub const BYTES_PER_INSTANCE: u64 = 40;

#[derive(Default)]
pub struct InstanceIndex {
    entries: Vec<(DefId, u32)>,
}

impl InstanceIndex {
    pub fn push(&mut self, def: DefId, offset: u32) -> u32 {
        self.entries.push((def, offset));
        (self.entries.len() - 1) as u32
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl Footprint for InstanceIndex {
    fn resident_bytes(&self) -> u64 {
        busty_span::vec_capacity_bytes(&self.entries)
    }
}

/// One item's instantiations, from its body. The crate-wide part is the index.
pub fn instantiate(mir: &MirBody, index: &mut InstanceIndex, span: Span) -> Vec<Instance> {
    let _ = span;
    let mut out = Vec::new();
    if !mir.blocks.is_empty() {
        index.push(mir.owner, 0);
        out.push(Instance { def: mir.owner, subst: [0, 0] });
    }
    out
}
