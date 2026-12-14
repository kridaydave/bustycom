//! `core::cmp`: the four comparison traits and the shapes of the members rustc
//! provides from them.

use busty_span::Span;
use busty_store::{ElemTy, Store, Ty};
use busty_syntax::ReceiverKind;

use super::{Area, TraitRow};
use crate::{Namespace, Resolution, CRATE_ROOT};

pub(super) const AREA: Area = Area {
    qualifiers: &["core::cmp", "std::cmp"],
    traits: &[
        TraitRow::prelude("PartialEq").requires(&["eq"]).provides(&["ne"]),
        TraitRow::prelude("Eq"),
        TraitRow::prelude("PartialOrd")
            .requires(&["lt", "le", "gt", "ge"])
            .provides(&["partial_cmp", "lt", "le", "gt", "ge"])
            .alternative(&[&["partial_cmp"], &["lt", "le", "gt", "ge"]]),
        TraitRow::prelude("Ord").requires(&["cmp"]).provides(&["cmp", "max", "min", "clamp"]),
    ],
    locate: None,
    signature: Some(signature),
};

/// A comparison's provided members answer in the trait's own scope: parameter 0
/// is `Self`.
fn signature(store: &mut Store, res: &mut Resolution, trait_name: &str, method: &str) -> Option<(Option<ReceiverKind>, Vec<Ty>, Ty)> {
    let self_ref = |mutable: bool| Ty::ParamRef { index: 0, mutable };
    let self_ty = Ty::Param(0);
    match (trait_name, method) {
        ("PartialEq", "ne") => Some((Some(ReceiverKind::Ref), vec![self_ref(false)], Ty::Bool)),
        ("Ord", "max" | "min") => Some((Some(ReceiverKind::Value), vec![self_ty], self_ty)),
        ("Ord", "clamp") => Some((Some(ReceiverKind::Value), vec![self_ty, self_ty], self_ty)),
        ("PartialOrd", "partial_cmp") => {
            let ordering = ["core".to_owned(), "cmp".to_owned(), "Ordering".to_owned()];
            let def = res.item_path(store, CRATE_ROOT, &ordering, false, Namespace::Type, Span::DUMMY).ok()?;
            Some((Some(ReceiverKind::Ref), vec![self_ref(false)], Ty::Option { elem: ElemTy::Adt(def) }))
        }
        _ => None,
    }
}
