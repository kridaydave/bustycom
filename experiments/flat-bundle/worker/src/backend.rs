//! What a backend reads, and what it costs to read it.
//!
//! [`Backend::run`] is the stand-in for codegen: it walks one body's statements,
//! resolves each statement's local and its type through the id arenas, interns a
//! machine-op key in a dedupe table, pushes an op, a register slot and an
//! artifact record. Its working set is the number a worker pool is really paying
//! for — the machine graph is a multiple of the IR it was lowered from, and
//! [`Backend::working_set_bytes`] reports that multiple rather than asserting it.
//!
//! One `Backend` is reused across items on purpose: a real worker keeps its
//! arenas between modules, so its capacity is held for the whole run and a peak
//! of `W` workers is `W` working sets, which is the question M5 asks.

use std::collections::HashMap;
use std::mem::size_of;

use bundle::ir::{BodyRow, LocalRow, Span, StmtRow, TyRow};

/// The rows a backend can see, over either a materialised item or a global store.
pub trait Irs {
    fn types(&self) -> &[TyRow];
    fn stmt_rows(&self) -> &[StmtRow];
    fn locals(&self) -> &[LocalRow];
    fn bodies(&self) -> &[BodyRow];
}

/// One lowered machine operation: the statement it came from, its deduped source
/// key, and its span. 32 bytes in memory, 16 in the artifact.
#[derive(Clone, Copy, Default, Debug)]
pub struct MachineOp {
    pub op: u8,
    pub src: u32,
    pub span: Span,
    pub key: u64,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Outcome {
    pub hash: u64,
    pub ops: usize,
    pub artifact_bytes: usize,
}

#[derive(Default)]
pub struct Backend {
    pub ops: Vec<MachineOp>,
    pub regs: Vec<u32>,
    pub dedupe: HashMap<u64, u32>,
    pub artifact: Vec<u8>,
}

impl Backend {
    pub fn new() -> Self {
        Self::default()
    }

    /// Lower one body and fold its result into `hash`.
    ///
    /// The arenas are cleared, not freed: capacity survives, which is the
    /// per-worker high-water a pool has to budget.
    pub fn run<S: Irs + ?Sized>(&mut self, ir: &S, body: &BodyRow, hash: &mut u64) -> Outcome {
        let stmts = &ir.stmt_rows()
            [body.stmt_start as usize..(body.stmt_start + body.stmt_len) as usize];
        let locals = &ir.locals()
            [body.local_start as usize..(body.local_start + body.local_len) as usize];
        let types = ir.types();

        self.ops.clear();
        self.regs.clear();
        self.dedupe.clear();
        self.artifact.clear();
        self.ops.reserve(stmts.len());
        self.regs.reserve(locals.len() * 2);
        self.artifact.reserve(stmts.len() * 16);

        for stmt in stmts {
            let local = locals.get(stmt.lhs as usize).copied().unwrap_or_default();
            let ty = types.get(local.ty as usize).copied().unwrap_or_default();
            // The key is structural — the statement's own hash and its type's —
            // never a row index, so a remapped global store and a fresh item block
            // give the same key for the same work.
            let key = stmt.hash ^ ty.hash ^ ((ty.kind as u64) << 56);
            let src = match self.dedupe.get(&key) {
                Some(&id) => id,
                None => {
                    let id = self.ops.len() as u32;
                    self.dedupe.insert(key, id);
                    id
                }
            };
            self.ops.push(MachineOp {
                op: stmt.kind,
                src,
                span: stmt.span,
                key,
            });
            self.regs.push(key as u32);
            self.regs.push(stmt.span.width);
            self.artifact.extend_from_slice(&key.to_le_bytes());
            self.artifact.extend_from_slice(&stmt.span.lo.to_le_bytes());
            // A commutative sum, so the same work gives the same hash however
            // it is split across workers.
            *hash = hash.wrapping_add(fold(0, key));
        }

        Outcome {
            hash: *hash,
            ops: self.ops.len(),
            artifact_bytes: self.artifact.len(),
        }
    }

    /// The machine graph, register slots, dedupe table and artifact — the bytes a
    /// worker holds while it is inside one body.
    pub fn working_set_bytes(&self) -> usize {
        self.ops.capacity() * size_of::<MachineOp>()
            + self.regs.capacity() * size_of::<u32>()
            + self.artifact.capacity()
            + self.dedupe.capacity() * (size_of::<u64>() + size_of::<u32>() + 1)
    }
}

/// FNV-1a over one word, so a hash is a plain function of the ops and two arms
/// can be shown to have produced the same artifact.
pub fn fold(hash: u64, word: u64) -> u64 {
    let mut hash = hash ^ word;
    hash = hash.wrapping_mul(0x100_0000_01b3);
    hash.rotate_left(5) ^ 0x9e37_79b9_7f4a_7c15
}

/// Lower one body with a fresh backend, for a caller that needs one body only.
pub fn optimise_body<S: Irs + ?Sized>(ir: &S, body: &BodyRow) -> Outcome {
    let mut backend = Backend::new();
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let outcome = backend.run(ir, body, &mut hash);
    outcome
}
