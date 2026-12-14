use core::any::TypeId;

pub struct E;
pub struct F;

pub enum Kind {
    One,
    Two,
}

pub mod inner {
    pub struct Deep;
}

pub struct Tagged {
    pub id: TypeId,
    pub value: u8,
}

pub fn e_id() -> TypeId {
    TypeId::of::<E>()
}

pub fn f_id() -> TypeId {
    TypeId::of::<F>()
}

pub fn is_e(id: TypeId) -> bool {
    id == TypeId::of::<E>()
}

pub fn kind_id() -> TypeId {
    TypeId::of::<Kind>()
}

pub fn deep_id() -> TypeId {
    TypeId::of::<inner::Deep>()
}

pub fn u8_id() -> TypeId {
    TypeId::of::<u8>()
}

pub fn tagged(id: TypeId) -> Tagged {
    Tagged { id, value: 7 }
}
