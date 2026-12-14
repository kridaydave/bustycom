//! `std::string`: the trait that turns a type into an owned `String`, and the two
//! constructors that build one from a byte buffer.

use busty_store::Store;

use super::{item, value, Area, Builtins, TraitRow};
use crate::Resolution;

pub(super) const AREA: Area = Area {
    qualifiers: &[],
    traits: &[TraitRow::prelude_only("ToString").provides(&["to_string"])],
    locate: Some(locate),
    signature: Some(signature),
};

fn locate(store: &Store, res: &Resolution, out: &mut Builtins) {
    out.string_from_utf8 = value(store, res, &["__busty_alloc_crate", "string", "from_utf8"]);
    out.string_from_utf8_unchecked =
        value(store, res, &["__busty_alloc_crate", "string", "from_utf8_unchecked"]);
    out.from_utf8_error = item(store, res, &["__busty_alloc_crate", "string", "FromUtf8Error"]);
}

fn signature(
    _store: &mut busty_store::Store,
    _res: &mut crate::Resolution,
    trait_name: &str,
    method: &str,
) -> Option<(Option<busty_syntax::ReceiverKind>, Vec<busty_store::Ty>, busty_store::Ty)> {
    match (trait_name, method) {
        ("ToString", "to_string") => Some((
            Some(busty_syntax::ReceiverKind::Ref),
            Vec::new(),
            busty_store::Ty::String,
        )),
        _ => None,
    }
}
