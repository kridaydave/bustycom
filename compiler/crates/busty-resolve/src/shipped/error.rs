//! `core::error`: the trait an error implements.

use super::{Area, TraitRow};

pub(super) const AREA: Area = Area {
    qualifiers: &[],
    traits: &[TraitRow::members("Error").provides(&["cause", "description", "provide", "source"])],
    locate: None,
    signature: None,
};
