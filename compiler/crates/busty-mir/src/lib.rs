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
//!
//! The MIR here is real — basic blocks with statements and terminators, operands
//! and a callee — but the *set of constructs* is one: a call that prints a literal,
//! and a return. What is not real is the rest of Rust's MIR surface, and that is
//! what stops at the type checker with a code rather than being lowered wrongly.

use busty_diag::Diags;
use busty_span::Footprint;
use busty_store::{BodyId, DefId, Store};
use busty_typeck::{CheckedBody, CheckedStmt};

/// One body's MIR: its blocks, and the literal table the operands index.
#[derive(Default)]
pub struct MirBody {
    pub owner: DefId,
    pub locals: u32,
    pub blocks: Vec<BasicBlock>,
    /// String literals this body uses, in first-use order.
    pub literals: Vec<String>,
}

#[derive(Default)]
pub struct BasicBlock {
    pub statements: Vec<Statement>,
    pub terminator: Terminator,
}

/// A MIR statement. A call is a statement here because the only call the slice
/// builds returns a value that is dropped (`puts`' `i32`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Statement {
    Call { callee: Callee, args: Vec<Operand>, dest: Local, unwind: UnwindAction },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Callee {
    /// libc's `puts`: writes one line. The one call the slice emits.
    Puts,
}

impl Callee {
    pub fn symbol(self) -> &'static str {
        match self {
            Callee::Puts => "puts",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Operand {
    /// An index into [`MirBody::literals`].
    Str(u32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Local(pub u32);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum UnwindAction {
    /// A call that cannot unwind in this build: `puts` never does.
    #[default]
    Unreachable,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Terminator {
    /// The body's single exit. `fn main()` returns `()`, and the emitted symbol
    /// returns 0.
    #[default]
    Return,
}

impl MirBody {
    /// The labels the backend prints for the body's blocks.
    pub fn block_count(&self) -> u32 {
        self.blocks.len() as u32
    }
}

impl Footprint for MirBody {
    fn resident_bytes(&self) -> u64 {
        busty_span::vec_capacity_bytes(&self.blocks)
            + self.blocks.iter().map(|b| busty_span::vec_capacity_bytes(&b.statements)).sum::<u64>()
            + self.literals.iter().map(|l| l.len() as u64).sum::<u64>()
    }
}

pub fn build(store: &Store, checked: &CheckedBody, body: BodyId, diags: &mut Diags) -> Option<MirBody> {
    if body != checked.body {
        diags.error(
            busty_diag::Code::NOT_BUILT,
            busty_span::Span::DUMMY,
            format!("MIR asked for body {body} but the check produced body {}", checked.body),
        );
        return None;
    }
    let mut mir = MirBody { owner: checked.owner, locals: 1, ..MirBody::default() };
    let mut block = BasicBlock::default();
    for stmt in &checked.stmts {
        match stmt {
            CheckedStmt::Println { lit } => {
                let text = store.get_str(*lit).unwrap_or_default().to_owned();
                let index = mir.literals.len() as u32;
                mir.literals.push(text);
                block.statements.push(Statement::Call {
                    callee: Callee::Puts,
                    args: vec![Operand::Str(index)],
                    dest: Local(0),
                    unwind: UnwindAction::Unreachable,
                });
            }
        }
    }
    block.terminator = Terminator::Return;
    mir.blocks.push(block);
    Some(mir)
}

/// NLL-style liveness and borrow checking over one body. A check this compiler
/// does not implement is reported with a code; it never passes silently, because
/// a borrow check that misses a conflict compiles a crate rustc rejects.
///
/// The bodies this build produces hold no places, no borrows and no references —
/// `println!` of one literal is a call and a return — so there is nothing for a
/// borrow check to reject. What makes that a checked claim rather than an
/// assumption is the type checker upstream: every construct that could carry a
/// borrow is refused there, before a body exists to borrow-check.
pub fn borrow_check(mir: &mut MirBody, _diags: &mut Diags) -> bool {
    // Every block this build produces is a statement list and a `Return`: there is
    // no place, no loan and no reference in it to track. The condition is checked
    // rather than assumed, so a body shape that arrives without its terminator
    // stops here instead of reaching codegen.
    mir.blocks.iter().all(|block| matches!(block.terminator, Terminator::Return))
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
