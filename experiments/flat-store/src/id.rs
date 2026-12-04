use std::fmt;

/// A 32-bit handle into one arena of a [`Store`](crate::Store).
///
/// Ids are local to the store that minted them: inside one store, two ids are
/// equal exactly when they address the same entry, so identity is a `u32`
/// comparison. They carry no meaning in another store; comparing stores is the
/// interner's structural hash, not the id.
pub trait ArenaId: Copy + Eq + Ord + std::hash::Hash + fmt::Debug {
    fn from_index(index: usize) -> Self;
    fn index(self) -> usize;
    fn raw(self) -> u32 {
        self.index() as u32
    }
}

macro_rules! arena_ids {
    ($($(#[$meta:meta])* $name:ident),* $(,)?) => {$(
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(u32);

        impl $name {
            /// Rebuild an id from its raw bits, for decoding a serialised store.
            pub const fn from_raw(raw: u32) -> Self {
                Self(raw)
            }

            /// The raw 32-bit value, for encoding a store.
            pub const fn raw(self) -> u32 {
                self.0
            }
        }

        impl ArenaId for $name {
            fn from_index(index: usize) -> Self {
                let raw = u32::try_from(index).expect("arena exhausted its 32-bit id space");
                Self(raw)
            }

            fn index(self) -> usize {
                self.0 as usize
            }

            fn raw(self) -> u32 {
                self.0
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, concat!(stringify!($name), "({})"), self.0)
            }
        }
    )*};
}

arena_ids! {
    TyId,
    ArgsId,
    ArgElemId,
    PredId,
    ImplId,
    DefId,
    SigId,
    HirId,
    BodyId,
    StmtId,
    LocalId,
    ScopeId,
    FileId,
    StringId,
    MarkId,
}
