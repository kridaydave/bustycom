use crate::id::DefId;
use crate::span::Span;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum HirKind {
    Item,
    Expr,
    Stmt,
    Pat,
    Ty,
    Path,
}

/// One HIR node. It carries its own width inside the span, never an absolute
/// byte offset, so an identical subtree can move between files unchanged.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HirData {
    pub kind: HirKind,
    pub span: Span,
    pub def: DefId,
}
