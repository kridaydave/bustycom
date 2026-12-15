//! `core::iter`: the trait a `for` loop calls and the adapters an impl may
//! override.

use busty_store::{ElemTy, IntTy, Store, Ty};
use busty_syntax::ReceiverKind;

use super::{item, Area, Builtins, TraitRow};
use crate::Resolution;

pub(super) const AREA: Area = Area {
    qualifiers: &[],
    traits: &[
        TraitRow::prelude_only("Iterator").provides(&[
            "advance_by", "all", "any", "array_chunks", "by_ref", "chain", "cloned", "cmp", "cmp_by",
            "collect", "collect_into", "copied", "count", "cycle", "enumerate", "eq", "eq_by", "filter",
            "filter_map", "find", "find_map", "flat_map", "flatten", "fold", "for_each", "fuse", "ge", "gt",
            "inspect", "intersperse", "intersperse_with", "is_partitioned", "is_sorted", "is_sorted_by",
            "is_sorted_by_key", "last", "le", "lt", "map", "map_while", "map_windows", "max", "max_by",
            "max_by_key", "min", "min_by", "min_by_key", "ne", "next_chunk", "nth", "partial_cmp",
            "partial_cmp_by", "partition", "partition_in_place", "peekable", "position", "product", "reduce",
            "rev", "rposition", "scan", "size_hint", "skip", "skip_while", "step_by", "sum", "take",
            "take_while", "try_collect", "try_find", "try_fold", "try_for_each", "try_reduce", "unzip",
            "zip",
        ]),
        TraitRow::prelude_only("IntoIterator").requires(&["into_iter"]),
        TraitRow::prelude_only("FromIterator").requires(&["from_iter"]),
        TraitRow::prelude_only("Extend"),
        TraitRow::members("DoubleEndedIterator")
            .provides(&["advance_back_by", "next_chunk_back", "nth_back", "rfind", "rfold", "try_rfold"]),
        TraitRow::members("ExactSizeIterator"),
    ],
    locate: Some(locate),
    signature: Some(signature),
};

/// The two sequence walks a program can name: `core::slice::Iter` and
/// `alloc::vec::IntoIter`. Both are declared in the prelude source (`pipeline`'s
/// `CORE_SLICE_ITER` and `ALLOC_VEC_INTO_ITER`) and spliced only for a crate that
/// names one, so an absent def is a crate that never wrote the name rather than a
/// missing declaration.
fn locate(store: &Store, res: &Resolution, out: &mut Builtins) {
    out.slice_iter = item(store, res, &["core", "slice", "Iter"]);
    out.vec_into_iter = item(store, res, &["alloc", "vec", "IntoIter"])
        .or_else(|| item(store, res, &["__busty_alloc_crate", "vec", "IntoIter"]));
}

fn signature(store: &mut Store, _res: &mut Resolution, trait_name: &str, method: &str) -> Option<(Option<ReceiverKind>, Vec<Ty>, Ty)> {
    match (trait_name, method) {
        ("Iterator", "count") => Some((Some(ReceiverKind::Value), Vec::new(), Ty::Int(IntTy::Usize))),
        ("Iterator", "size_hint") => {
            let count = Ty::Int(IntTy::Usize);
            let upper = Ty::Option { elem: ElemTy::Int(IntTy::Usize) };
            let bounds = store.intern_tuple(&[count, upper]);
            Some((Some(ReceiverKind::Ref), Vec::new(), Ty::Tuple(bounds)))
        }
        _ => None,
    }
}
