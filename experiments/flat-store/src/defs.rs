use crate::id::{ArgsId, DefId, StringId, TyId};

/// A stable hash of a definition's path, the identity a def keeps across stores.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct DefPathHash(pub u128);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum DefKind {
    Fn,
    Struct,
    Enum,
    Union,
    Trait,
    Impl,
    Mod,
    Const,
    Static,
    TypeAlias,
    AssocType,
    Variant,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum Visibility {
    Public,
    Crate,
    Private,
}

/// The definition index row. `module` is a plain module index in this prototype;
/// the real tree would make it another typed id.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DefData {
    pub path_hash: DefPathHash,
    pub name: StringId,
    pub module: u32,
    pub kind: DefKind,
    pub vis: Visibility,
}

/// One function signature: inputs and output are interned type ids.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Signature {
    pub inputs: ArgsId,
    pub output: TyId,
    pub generics: ArgsId,
    pub flags: u32,
}

/// One impl/coherence header. The coherence index orders these by
/// `(trait path, self type)`, which is the lookup trait selection performs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ImplData {
    pub trait_def: DefId,
    pub self_ty: TyId,
    pub args: ArgsId,
    pub def: DefId,
    pub module: u32,
    pub polarity: bool,
    pub hash: u64,
}
