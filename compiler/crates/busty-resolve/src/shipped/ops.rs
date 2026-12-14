//! `core::ops`: the range surface an index is written with.

use super::{Area, TraitRow};

pub(super) const AREA: Area = Area {
    qualifiers: &[],
    traits: &[TraitRow::members("RangeBounds").provides(&["contains", "is_empty"])],
    locate: None,
    signature: None,
};
