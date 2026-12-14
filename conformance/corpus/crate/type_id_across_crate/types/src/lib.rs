use core::any::TypeId;

pub struct E;
pub struct F;

pub fn identity_of_e() -> bool {
    TypeId::of::<E>() == TypeId::of::<E>()
}

pub fn is_e_folded_twice() -> bool {
    identity_of_e() && (TypeId::of::<E>() == TypeId::of::<E>())
}

pub fn e_id_differs_from_f() -> bool {
    TypeId::of::<E>() == TypeId::of::<E>() && TypeId::of::<E>() != TypeId::of::<F>()
}

pub fn e_equals_f() -> bool {
    TypeId::of::<E>() == TypeId::of::<F>()
}
