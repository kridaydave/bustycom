//! `core::clone`, `core::marker` and `core::default`: the traits a `derive`
//! implements, whose names are also the marker set a bound is accepted for.

use super::{Area, TraitRow};

pub(super) const AREA: Area = Area {
    qualifiers: &[
        "core::clone",
        "std::clone",
        "core::marker",
        "std::marker",
        "core::default",
        "std::default",
    ],
    traits: &[
        TraitRow::prelude("Clone").requires(&["clone"]).provides(&["clone_from"]),
        TraitRow::in_prelude("Copy"),
        TraitRow::prelude("Default").requires(&["default"]),
    ],
    locate: None,
    signature: None,
};
