//! `core::hash`: the trait a key implements and the hasher it is written into.

use busty_store::{IntTy, Store, Ty};
use busty_syntax::ReceiverKind;

use super::{Area, TraitRow};
use crate::Resolution;

pub(super) const AREA: Area = Area {
    qualifiers: &["core::hash", "std::hash"],
    traits: &[
        TraitRow::materialised("Hash").requires(&["hash"]).provides(&["hash_slice"]),
        TraitRow::members("Hasher").provides(&[
            "write_i128",
            "write_i16",
            "write_i32",
            "write_i64",
            "write_i8",
            "write_isize",
            "write_length_prefix",
            "write_str",
            "write_u128",
            "write_u16",
            "write_u32",
            "write_u64",
            "write_u8",
            "write_usize",
        ]),
        TraitRow::members("BuildHasher").provides(&["hash_one"]),
    ],
    locate: None,
    signature: Some(signature),
};

fn signature(_store: &mut Store, _res: &mut Resolution, trait_name: &str, method: &str) -> Option<(Option<ReceiverKind>, Vec<Ty>, Ty)> {
    match (trait_name, method) {
        ("Hasher", "write_u128") => Some((Some(ReceiverKind::MutRef), vec![Ty::Int(IntTy::U128)], Ty::Unit)),
        ("Hasher", "write_i128") => Some((Some(ReceiverKind::MutRef), vec![Ty::Int(IntTy::I128)], Ty::Unit)),
        _ => None,
    }
}
