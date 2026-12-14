//! `core::convert`: the four converting traits and the two reference ones.

use super::{Area, TraitRow};

pub(super) const AREA: Area = Area {
    qualifiers: &["core::convert", "std::convert"],
    traits: &[
        TraitRow::prelude("From").requires(&["from"]),
        TraitRow::prelude("Into").requires(&["into"]),
        TraitRow::in_prelude("TryFrom").requires(&["try_from"]),
        TraitRow::in_prelude("TryInto").requires(&["try_into"]),
        TraitRow::prelude("AsRef"),
        TraitRow::prelude("AsMut"),
    ],
    locate: None,
    signature: None,
};
