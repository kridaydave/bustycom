//! `core::iter`: the trait a `for` loop calls and the adapters an impl may
//! override.

use busty_store::{DefId, ElemTy, IntTy, Store, Ty};
use busty_syntax::ReceiverKind;

use super::{item, Area, Builtins, TraitRow};
use crate::Resolution;

/// The adapter types this build names without declaring one.
///
/// rustc's adapters are structs wrapping the walk they came from, with an
/// `impl Iterator` written against the `Iterator` trait's `Item`. This build has
/// no such trait to write those impls against, and its chains are not values
/// holding cursors: a chain is the sequence it names, materialised where it is
/// bound (`busty-typeck`'s `iter.rs`). So a path naming an adapter denotes that
/// materialised sequence — `Vec<Item>` — rather than a struct. The item is
/// computed from the adapter's own arguments by the rule the chain lowering
/// uses, and [`adapter_ty`] is where the two agree.
///
/// `Fuse` and `Rev` are absent because the prelude declares them: they are real
/// structs with a field, and a crate that names one gets the declaration.
const ADAPTER_TYPES: &[&str] = &[
    "Chain",
    "Cloned",
    "Copied",
    "Enumerate",
    "Filter",
    "FilterMap",
    "FlatMap",
    "Flatten",
    "Inspect",
    "Map",
    "MapWhile",
    "Peekable",
    "Skip",
    "SkipWhile",
    "StepBy",
    "Take",
    "TakeWhile",
    "Zip",
];

/// Whether `last` is an adapter type of `core::iter` this build names without a
/// declaration: `use std::iter::Map;` binds nothing, and a path naming one
/// resolves to the sequence it materialises.
pub fn adapter_name(last: &str) -> Option<&'static str> {
    ADAPTER_TYPES.iter().copied().find(|row| *row == last)
}

/// The type an adapter path denotes: the sequence its lowering materialises.
///
/// `None` when the item cannot be computed from the written arguments — a bare
/// type parameter as the sequence, say — which is a refusal by name at the
/// caller rather than a guess at a layout.
pub fn adapter_ty(store: &mut Store, res: &Resolution, name: &str, args: &[Ty]) -> Option<Ty> {
    let item = match (name, args) {
        // The function's answer is the item: `Map<I, fn(A) -> B>` is `[B]`.
        ("Map", [_, f]) | ("FilterMap", [_, f]) => {
            let Ty::FnPtr(row) = f else { return None };
            store.fn_ptrs.get(*row as usize)?.ret
        }
        ("Cloned", [seq]) | ("Copied", [seq]) => {
            let item = sequence_item(store, res, *seq)?;
            pointee_of(store, item)?
        }
        // rustc's `FlatMap<I, U, F>` names the sequence the function answers.
        ("FlatMap", [_, seq, _]) => sequence_item(store, res, *seq)?,
        ("Flatten", [seq]) => {
            let item = sequence_item(store, res, *seq)?;
            sequence_item(store, res, item)?
        }
        ("Enumerate", [seq]) => {
            let count = Ty::Int(IntTy::Usize);
            let item = sequence_item(store, res, *seq)?;
            Ty::Tuple(store.intern_tuple(&[count, item]))
        }
        ("Zip", [left, right]) => {
            let left = sequence_item(store, res, *left)?;
            let right = sequence_item(store, res, *right)?;
            Ty::Tuple(store.intern_tuple(&[left, right]))
        }
        // The adapters that pass the item through: the predicate, the counter or
        // the window changes when a turn happens, not what a turn hands over.
        ("Filter" | "Skip" | "SkipWhile" | "Take" | "TakeWhile" | "Inspect" | "MapWhile" | "Peekable" | "StepBy" | "Chain", [seq, ..]) => {
            sequence_item(store, res, *seq)?
        }
        _ => return None,
    };
    ElemTy::of(store, item).map(|elem| Ty::Vec { elem })
}

/// The item a value of this sequence type hands over, which is what an adapter
/// over it transforms.
///
/// A vector taken by value walks its elements; a slice or a borrow of a vector
/// walks their addresses, exactly as `for` does; and the two sequences this
/// build declares as types answer what their `next` does — `slice::Iter<T>` hands
/// `&T` and `vec::IntoIter<T>` hands `T`.
fn sequence_item(store: &mut Store, res: &Resolution, ty: Ty) -> Option<Ty> {
    match ty {
        Ty::Vec { elem } => Some(elem.ty(store)),
        Ty::Slice { elem, mutable } => Some(reference_to(store, elem, mutable)),
        Ty::Adt(def) => match res.instance(def) {
            Some(row) => sequence_item_of(store, res, row.template, row.args.first().copied()?),
            // A declaration with no arguments of its own is its own instantiation.
            None => sequence_item_of(store, res, def, Ty::Unit),
        },
        // An application the checker has not materialised yet: the field of a
        // template is written before its arguments are settled.
        Ty::App(id) => {
            let (def, args) = res.apps.get(id as usize)?;
            sequence_item_of(store, res, *def, args.first().copied()?)
        }
        // A borrow of a sequence walks the same items a borrow of a vector does:
        // `&Vec<T>` hands `&T`, and flattening one walks `T`'s own items.
        other if other.is_reference() => {
            let pointee = pointee_of(store, other)?;
            let inner = sequence_item(store, res, pointee)?;
            ElemTy::of(store, inner).map(|elem| reference_to(store, elem, false))
        }
        _ => None,
    }
}

/// The item of one of the two sequences this build declares as types, by the def
/// it was declared at and the element argument the spelling gave it.
///
/// The names are read from the def's own path rather than from [`Builtins`], which
/// a crate is still being registered against when a declared field is lowered: the
/// slots are filled after registration, and an adapter written in a signature is
/// lowered before that.
fn sequence_item_of(store: &mut Store, res: &Resolution, template: DefId, arg: Ty) -> Option<Ty> {
    match res.item_path_of(store, template)?.as_str() {
        // `slice::Iter<T>` hands the element where it sits.
        "core::slice::Iter" | "std::slice::Iter" => {
            let elem = ElemTy::of(store, arg)?;
            Some(reference_to(store, elem, false))
        }
        // `vec::IntoIter<T>` owns its elements and hands them by value.
        "alloc::vec::IntoIter" | "std::vec::IntoIter" | "__busty_alloc_crate::vec::IntoIter" => Some(arg),
        _ => None,
    }
}

/// `T` from `&T`.
fn pointee_of(store: &Store, ty: Ty) -> Option<Ty> {
    match ty {
        Ty::Ref { def, .. } => Some(Ty::Adt(def)),
        Ty::PrimRef { elem, .. } => Some(elem.ty(store)),
        Ty::RefTo { pointee, .. } => store.pointees.get(pointee as usize).copied(),
        _ => None,
    }
}

/// `&T` from `T`, by the rule `busty-typeck`'s `reference_to` states: a struct is
/// `Ty::Ref`, a scalar is `Ty::PrimRef` and everything else is named by its row.
fn reference_to(store: &mut Store, elem: ElemTy, mutable: bool) -> Ty {
    match elem {
        ElemTy::Adt(def) => Ty::Ref { def, mutable },
        ElemTy::Int(_) | ElemTy::Float(_) | ElemTy::Bool | ElemTy::Char | ElemTy::IntVar(_) | ElemTy::FloatVar(_) | ElemTy::GenVar(_) => {
            Ty::PrimRef { elem, mutable }
        }
        other => {
            let pointee = other.ty(store);
            Ty::RefTo { pointee: store.intern_pointee(pointee), mutable }
        }
    }
}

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
