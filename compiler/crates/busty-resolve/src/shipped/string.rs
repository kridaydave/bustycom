//! `std::string`: the one trait that turns a type into an owned `String`.

use super::{Area, TraitRow};

pub(super) const AREA: Area = Area {
    qualifiers: &[],
    traits: &[TraitRow::prelude_only("ToString").provides(&["to_string"])],
    locate: None,
    signature: Some(signature),
};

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
