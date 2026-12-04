use crate::id::{DefId, StringId, TyId};
use crate::span::Span;

/// One MIR body: a header into the flat statement, local and scope tables.
///
/// Bodies are arrays, not trees; the body row holds ranges so per-CGU
/// truncation can drop a body and its tables together.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BodyData {
    pub owner: DefId,
    pub stmt_start: u32,
    pub stmt_len: u32,
    pub local_start: u32,
    pub local_len: u32,
    pub scope_start: u32,
    pub scope_len: u32,
}

impl BodyData {
    pub const fn new(owner: DefId) -> Self {
        Self {
            owner,
            stmt_start: 0,
            stmt_len: 0,
            local_start: 0,
            local_len: 0,
            scope_start: 0,
            scope_len: 0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum StmtKind {
    Assign,
    Call,
    StorageLive,
    StorageDead,
    SetDiscriminant,
    Nop,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LocalDecl {
    pub ty: TyId,
    pub name: StringId,
    pub mutable: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SourceScope {
    pub parent: u32,
    pub is_terminator: bool,
}
