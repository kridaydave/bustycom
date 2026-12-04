use crate::id::{ArgsId, DefId, TyId};

/// The primitive types, one byte each in the flat encoding.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum PrimTy {
    Bool,
    Char,
    Str,
    I8,
    I16,
    I32,
    I64,
    I128,
    Isize,
    U8,
    U16,
    U32,
    U64,
    U128,
    Usize,
    F32,
    F64,
}

/// The structural key of a type, and the payload of its arena slot.
///
/// Every nested reference is another `TyId`, so two equal types are the same
/// slot: within a store, `a == b` is the whole equality check.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TyKind {
    Prim(PrimTy),
    Ref { pointee: TyId, mutable: bool },
    Adt { def: DefId, args: ArgsId },
    FnDef { def: DefId, args: ArgsId },
    Tuple(ArgsId),
    Slice(TyId),
    Param { index: u32, def: DefId },
    Projection { def: DefId, args: ArgsId },
}

/// One type arena slot: the key plus the structural hash computed at intern time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TyData {
    pub kind: TyKind,
    pub hash: u64,
}

/// Id + length of an interned argument slice, stored in the args arena; the
/// `TyId`s themselves live in one flat element arena.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ArgSlice {
    pub start: u32,
    pub len: u32,
}

impl ArgSlice {
    pub const fn new(start: u32, len: u32) -> Self {
        Self { start, len }
    }
}

/// The structural key of a predicate.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PredKind {
    Trait {
        trait_def: DefId,
        self_ty: TyId,
        args: ArgsId,
    },
    Outlives {
        a: TyId,
        b: TyId,
    },
    WellFormed(TyId),
}

/// One predicate arena slot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PredData {
    pub kind: PredKind,
    pub hash: u64,
}
