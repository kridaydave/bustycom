//! `core::iter`: the trait a `for` loop calls and the adapters an impl may
//! override.

use busty_store::{DefId, ElemTy, IntTy, Store, Ty};
use busty_syntax::{ReceiverKind, TySrc};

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
        // `builtin` because this trait reaches a crate through another crate's
        // image, where the declaration is not spliced: anyhow's `Chain::len` is a
        // `trait-method … core::iter::ExactSizeIterator … len` row, and a
        // dependent reading it has no `CORE_EXACT_SIZE_ITER` text to find the
        // trait in. A crate that *writes* the name still gets the spliced
        // declaration — `lookup_trait` answers a declaration of the same name
        // first — so this flag only says the reader may synthesise the row.
        TraitRow::builtin("ExactSizeIterator"),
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
    out.slice_iter_mut = item(store, res, &["core", "slice", "IterMut"]);
    out.array_into_iter = item(store, res, &["core", "array", "IntoIter"]);
    out.vec_into_iter = item(store, res, &["alloc", "vec", "IntoIter"])
        .or_else(|| item(store, res, &["__busty_alloc_crate", "vec", "IntoIter"]));
}

/// The adaptors a crate may name as a *type*: rustc's `Map<I, F>`, `Cloned<I>`,
/// `Copied<I>`, `Flatten<I>` and `Peekable<I>`, which a crate holds in struct
/// fields and steps with `next()`/`next_back()`/`peek()`.
///
/// This build's iterator is the sequence a chain materialised — a chain bound to a
/// name is a `Vec` of its items, and `next` takes from the front of it — so each
/// of these names resolves to `Vec<item>`, the value a chain already is. The
/// declarations in the prelude exist so the name resolves in an import; the type
/// behind it is [`adaptor_ty`], which computes the item from the arguments rustc's
/// adaptor carries.
///
/// `Peekable` is the one of the five whose *own* machinery is absent rather than
/// merely unnamed: rustc's holds the item it has already pulled in
/// `Option<I::Item>` and answers `peek` with a borrow of that cache, which is a
/// reference to an associated type — a type this build cannot spell (#BUST-912).
/// A materialised sequence needs no cache, because nothing has been taken out of
/// it yet: `peek` reads the front and `next` takes it, so the name is the same
/// sequence the chain already is and the two methods are the sequence's own
/// `first` and `next`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Adaptor {
    Map,
    Cloned,
    Copied,
    Flatten,
    Peekable,
    Filter,
}

/// Which adaptor type `def` is, when it is one of them. A def this build does not
/// declare — a crate's own `Map` — is not one, and keeps its own meaning.
pub fn adaptor(store: &Store, res: &Resolution, def: DefId) -> Option<Adaptor> {
    for (name, kind) in [
        ("Map", Adaptor::Map),
        ("Cloned", Adaptor::Cloned),
        ("Copied", Adaptor::Copied),
        ("Flatten", Adaptor::Flatten),
        ("Peekable", Adaptor::Peekable),
        ("Filter", Adaptor::Filter),
    ] {
        if item(store, res, &["core", "iter", name]) == Some(def) {
            return Some(kind);
        }
    }
    None
}

/// `Map<I, F>`/`Cloned<I>`/`Copied<I>`/`Flatten<I>`/`Peekable<I>` as the type this
/// build has for it: the sequence the chain produces, `Vec<item>`, with the item
/// read from the written arguments.
///
/// `Map`'s item is the function's answer, `Cloned`'s and `Copied`'s the value
/// behind the item it was handed, `Flatten`'s is the element of the sequence that
/// item is, and `Peekable`'s is the item of the walk it wraps — a lookahead hands
/// the same items as the walk under it. The argument naming the source is only read
/// for the type it *is*: the adaptors below it in the chain were already read this
/// way, so an inner `Flatten<I>` is the `Vec` this function answered for it.
pub fn adaptor_ty(store: &mut Store, res: &mut Resolution, kind: Adaptor, args: &[Ty]) -> Option<Ty> {
    let source = *args.first()?;
    let elem = match kind {
        Adaptor::Map => {
            let ret = match *args.get(1)? {
                Ty::FnPtr(id) => store.fn_ptrs.get(id as usize)?.ret,
                Ty::FnItem(def) => res.sig(def)?.ret,
                _ => return None,
            };
            ElemTy::of(store, ret)?
        }
        Adaptor::Cloned | Adaptor::Copied => walk_item(store, res, source)?.pointee(store)?,
        Adaptor::Peekable | Adaptor::Filter => walk_item(store, res, source)?,
        Adaptor::Flatten => {
            let inner = walk_item(store, res, source)?;
            let borrowed = inner.is_reference();
            let inner_ty = match inner {
                ElemTy::Ref { def, .. } => Ty::Adt(def),
                other => match other.pointee(store) {
                    Some(behind) => behind.ty(store),
                    None => other.ty(store),
                },
            };
            match inner_ty {
                // An owned inner sequence hands its elements as values; a
                // borrowed one — `&Vec<T>` from `slice::Iter<Vec<T>>` — hands `&T`.
                Ty::Vec { elem } => if borrowed { reference_elem(store, elem, false)? } else { elem },
                // A borrowed one hands them as addresses, exactly as
                // `slice::Iter<T>` hands `&T`, so the flattened item is `&T`.
                Ty::PrimRef { elem, mutable } | Ty::Slice { elem, mutable, raw: false } => {
                    reference_elem(store, elem, mutable)?
                }
                Ty::RefTo { pointee, mutable } => {
                    let behind = store.pointee_of(pointee)?;
                    match behind {
                        Ty::Vec { elem } => reference_elem(store, elem, mutable)?,
                        Ty::Slice { elem, mutable, raw: false } => reference_elem(store, elem, mutable)?,
                        _ => return None,
                    }
                }
                _ => return None,
            }
        }
    };
    Some(Ty::ChainSeq { elem })
}

/// The item the sequence a converter was handed yields: `Vec<T>` and a materialised
/// adaptor value hand `T`, `slice::Iter<T>` hands `&T`, `vec::IntoIter<T>` hands
/// `T`, and a type a crate wrote a `Iterator` impl for hands whatever that impl
/// binds `Item` to.
fn walk_item(store: &mut Store, res: &mut Resolution, ty: Ty) -> Option<ElemTy> {
    if let Ty::Vec { elem } = ty {
        return Some(elem);
    }
    let (template, args) = res.decompose(ty)?;
    if let Some(argument) = args.first() {
        if builtin(store, res, "slice", "Iter") == Some(template) {
            let element = ElemTy::of(store, *argument)?;
            return reference_elem(store, element, false);
        }
        if into_iter(store, res) == Some(template) {
            return ElemTy::of(store, *argument);
        }
    }
    // Another adaptor named as the source: `Peekable<Cloned<I>>` hands what
    // `Cloned<I>` does, and the item of an inner adaptor is the answer
    // [`adaptor_ty`] already gives for it.
    if let Some(kind) = adaptor(store, res, template) {
        let inner = adaptor_ty(store, res, kind, &args)?;
        return ElemTy::of(store, inner);
    }
    let iterator = builtin(store, res, "iter", "Iterator")?;
    let item = res.assoc_unique(store, ty, iterator, "Item")?;
    ElemTy::of(store, item)
}

/// A shipped item by path, under the two roots a program spells `core` by.
fn builtin(store: &Store, res: &Resolution, module: &str, name: &str) -> Option<DefId> {
    item(store, res, &["core", module, name])
}

/// The def a *shipped* iterator type path names, when the path is one of the
/// spellings rustc answers and this build's floor declares: `std::vec::IntoIter`
/// and `alloc::vec::IntoIter` are one declared owned walk, and
/// `std::iter::{Map, Cloned, Copied, Flatten}` are the four adaptor declarations.
///
/// `std::vec` is not a module this floor carries — a builtin type is reached by
/// its path through [`crate::builtin_type_spelling`] and not by a walk — so the
/// owned walk has to be answered here rather than by the ordinary module walk.
/// A crate's own module of either name is not a root this compiler ships, so it
/// does not answer here and its own `IntoIter` stays its own.
pub fn shipped_iterator_path(store: &Store, res: &Resolution, segments: &[String]) -> Option<DefId> {
    let [root, module, name] = segments else { return None };
    if matches!(root.as_str(), "alloc" | "std" | "__busty_alloc_crate") && module == "vec" && name == "IntoIter" {
        return into_iter(store, res);
    }
    if matches!(root.as_str(), "core" | "std")
        && module == "iter"
        && matches!(name.as_str(), "Map" | "Cloned" | "Copied" | "Flatten" | "Peekable")
    {
        return item(store, res, &["core", "iter", name]);
    }
    None
}

fn into_iter(store: &Store, res: &Resolution) -> Option<DefId> {
    item(store, res, &["alloc", "vec", "IntoIter"])
        .or_else(|| item(store, res, &["__busty_alloc_crate", "vec", "IntoIter"]))
}

/// The `Item` a written `dyn Iterator<…>` fixes, when the object is this build's
/// prelude `Iterator` — and `None` for every other object.
///
/// An iterator object stands for the sequence it hands, exactly as an adaptor
/// type does ([`adaptor_ty`]), so `Box<dyn Iterator<Item = T>>` is the `Vec<T>` a
/// chain over `T` already is and the binding's right-hand side is the whole of
/// what the lowering needs. `None` is the three ways an object is not that: a
/// trait that is not `Iterator` (a crate's own, or any other object), a binding of
/// another name than `Item`, and a bare `dyn Iterator` that fixes no item at all —
/// rustc accepts the last as a type, and a sequence with no element is not one
/// this build can name.
pub(crate) fn iterator_object_item<'a>(
    store: &Store,
    res: &Resolution,
    module: crate::ModuleId,
    path: &[String],
    bindings: &'a [(String, TySrc)],
) -> Option<&'a TySrc> {
    let item_ty = bindings.iter().find(|(name, _)| name == "Item").map(|(_, ty)| ty)?;
    if path.last().map(String::as_str) != Some("Iterator") {
        return None;
    }
    let floor = item(store, res, &["core", "iter", "Iterator"])?;
    match res.item_path(store, module, path, false, crate::Namespace::Type, busty_span::Span::DUMMY) {
        Ok(resolved) if resolved == floor => Some(item_ty),
        // A qualified spelling that names another `Iterator` — a crate's own trait
        // imported under the name — is that trait's object and not this one.
        Ok(_) => None,
        // A name no scope declares is rustc's prelude entry, which every module has
        // without a `use`: clap writes `dyn Iterator<Item = …>` exactly so.
        Err(_) => (path.len() == 1).then_some(item_ty),
    }
}

/// The element a `&T` is, for a `T` that is one: what a `Cloned` hands behind its
/// reference and what a `Flatten` over a borrowed sequence hands.
fn reference_elem(store: &mut Store, elem: ElemTy, mutable: bool) -> Option<ElemTy> {
    let reference = reference_to(store, elem, mutable);
    ElemTy::of(store, reference)
}

/// `&T` for an element: the same rule `busty-typeck`'s chain writes (a struct is
/// `Ty::Ref`, a scalar `Ty::PrimRef`, everything else its row in `Ty::RefTo`), kept
/// beside the reader above because a declaration's field type and a body's
/// annotation must answer it the same way.
fn reference_to(store: &mut Store, elem: ElemTy, mutable: bool) -> Ty {
    match elem {
        ElemTy::Adt(def) => Ty::Ref { def, mutable },
        ElemTy::Int(_) | ElemTy::Float(_) | ElemTy::Bool | ElemTy::Char | ElemTy::IntVar(_) | ElemTy::FloatVar(_) | ElemTy::GenVar(_) => {
            Ty::PrimRef { elem, mutable }
        }
        other => Ty::RefTo { pointee: store.intern_pointee(other.ty(store)), mutable },
    }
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
