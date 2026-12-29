//! The shipped `core`/`std` names this build resolves, one file per module area.
//!
//! Nothing this build resolves from `core` or `std` is a real crate: the floor
//! stands up a module node for every name a shipped module carries, the driver
//! splices the source that declares what it implements, and the tables here are
//! what answers the questions the splice cannot — which traits are builtins, what
//! an impl of one must write, which members rustc provides and with what shape,
//! which names a bound may materialise, and where each builtin type's def is.
//!
//! A name added to any of those used to be an arm in one of several `matches!`
//! and `match` tables in `lib.rs`, which is a file every wave appends to. Each
//! area now owns its table in its own file, and [`AREAS`] is the one registry
//! that every reader walks. Adding a shipped name is editing one area file.
//!
//! # The registry
//!
//! An [`Area`] names the shipped modules it answers for, the builtin trait rows
//! declared in them, the function that locates the module's builtin names
//! ([`Builtins`] slots), and the function that gives one of its traits' provided
//! methods its shape. Every question in this file is answered by walking
//! [`AREAS`]:
//!
//! | question | answered by |
//! |---|---|
//! | `builtin_trait` | [`TraitRow::builtin`] |
//! | `builtin_trait_module` | [`Area::qualifiers`] |
//! | `builtin_trait_required` | [`TraitRow::required`] |
//! | `builtin_trait_alternatives` | [`TraitRow::alternatives`] |
//! | `trait_provided_members` | [`TraitRow::provided`] |
//! | `prelude_trait_name` | [`TraitRow::prelude`] |
//! | `materialisable_builtin_bound` | [`TraitRow::materialises`] |
//! | `trait_member_signature` | [`Area::signature`] |
//! | `locate_builtins` | [`Area::locate`] |
//!
//! The floor's own tables — the modules `core` and `std` ship, and the items
//! rustc answers at a second path — are in [`floor`], and the refusals a name the
//! floor does not build carries are in [`arch`].
//!
//! A row's four booleans are not derivable from one another: `Copy` is a
//! builtin in the prelude that no bound materialises, `Hash` materialises and is
//! not in the prelude, and `DoubleEndedIterator` is known only by its member
//! lists. Each is its own column because each used to be its own table.

use busty_span::Span;
use busty_store::{BuiltinKind, DefId, Store, Ty};
use busty_syntax::ReceiverKind;

use crate::{ModuleId, Namespace, Resolution, CRATE_ROOT};

mod arch;
mod borrow;
mod cell;
mod clone;
mod cmp;
mod collections;
mod convert;
mod error;
mod floor;
mod fmt;
mod hash;
mod io;
pub(crate) mod iter;
mod mem;
mod ops;
mod option;
mod rc;
mod result;
mod str;
mod string;
mod sync;

pub use arch::{arch_intrinsic_message, arch_missing};
pub(crate) use arch::{arch_intrinsic, not_built_reason};
pub(crate) use floor::{mark_floor, mirror_floor_items, push_floor_module, register_floor};

/// The standard library items this build compiles natively, located by the path
/// the prelude declares them at. Filled once resolution is complete; every slot is
/// `None` for a crate built without the prelude, which is what a unit test that
/// builds one item at a time sees.
///
/// Each slot is resolved by the area that owns the name — `fmt`, `formatter`,
/// `string`, `result` (that is `core::fmt::Result`), `error`, `display`, `debug`
/// and `methods` by `core::fmt`; `ordering`, `arc`, `mutex`, `mutex_guard`,
/// `once_lock`, `std_result`, `option` and `poison_error` by the `std::sync`
/// surface the prelude declares. A name in both — `result` above all — keeps the
/// two apart in the one struct.
#[derive(Clone, Debug, Default)]
pub struct Builtins {
    /// `core::fmt` itself: the module a `format` call is driven through.
    pub fmt: Option<ModuleId>,
    pub formatter: Option<DefId>,
    pub string: Option<DefId>,
    /// `core::fmt::Arguments`: the value `format_args!` answers and the first
    /// parameter of `fmt::write`.
    pub arguments: Option<DefId>,
    /// `core::fmt::Result`.
    pub result: Option<DefId>,
    pub error: Option<DefId>,
    pub display: Option<DefId>,
    pub debug: Option<DefId>,
    /// `core::fmt`'s four radix traits: the ones a `{:x}`, `{:X}`, `{:o}` or
    /// `{:b}` names, spliced only for a crate that mentions one of them (see
    /// `pipeline`'s `CORE_RADIX_IMPLS`). `None` for a crate that did not, which
    /// is the same answer a placeholder over a type with its own rows gets: the
    /// trait it would need is not a name this crate has.
    pub octal: Option<DefId>,
    pub lower_hex: Option<DefId>,
    pub upper_hex: Option<DefId>,
    pub binary: Option<DefId>,
    /// The prelude methods the compiler lowers, by def.
    pub methods: std::collections::HashMap<DefId, busty_store::Intrinsic>,
    /// `std::sync::atomic::Ordering`.
    pub ordering: Option<DefId>,
    /// `std::sync::Arc`, `Mutex`, `MutexGuard`, `RwLock` and its two guards,
    /// `OnceLock`.
    pub arc: Option<DefId>,
    /// `std::rc::Rc` and `std::rc::Weak`.
    pub rc: Option<DefId>,
    pub rc_weak: Option<DefId>,
    /// `std::sync::Weak`, the non-owning handle to an `Arc`'s block. The same
    /// kind as `rc_weak` — one counted block, two spellings — so the two differ
    /// only in the type their `upgrade` answers.
    pub arc_weak: Option<DefId>,
    pub mutex: Option<DefId>,
    pub mutex_guard: Option<DefId>,
    pub rwlock: Option<DefId>,
    pub rwlock_read_guard: Option<DefId>,
    pub rwlock_write_guard: Option<DefId>,
    /// `core::cell::RefCell`'s two guards: their release is the borrow count the
    /// backend emits in the guard's glue, because a floor `Drop` body has no call
    /// site for the item pass to reach it from.
    pub ref_guard: Option<DefId>,
    pub ref_mut_guard: Option<DefId>,
    pub once_lock: Option<DefId>,
    /// `std::collections::HashMap` and its `Entry`.
    pub hashmap: Option<DefId>,
    pub map_entry: Option<DefId>,
    /// `std::collections::BTreeMap`, and `BTreeSet` — the same table
    /// without a value column.
    pub btreemap: Option<DefId>,
    pub btreeset: Option<DefId>,
    /// `std::collections::HashSet`: `HashMap`'s table without a value column.
    pub hashset: Option<DefId>,
    /// `std::collections::LinkedList`.
    pub linkedlist: Option<DefId>,
    /// `std::collections::VecDeque`.
    pub vecdeque: Option<DefId>,
    /// `core::mem::ManuallyDrop`: the wrapper whose end of scope releases nothing.
    pub manually_drop: Option<DefId>,
    /// The free functions rustc's prelude puts in every module's scope, by the
    /// name a program writes and the def the floor declares it at — `drop`,
    /// `size_of`, `size_of_val`, `align_of`, `align_of_val`. `core::mem` owns
    /// all five, and [`mem::PRELUDE_FREE_FNS`] is the list.
    pub prelude_values: Vec<(&'static str, DefId)>,
    /// `std::alloc::borrow::Cow`.
    pub cow: Option<DefId>,
    /// `std::alloc::borrow::from_utf8_lossy`: the body `String::from_utf8_lossy`
    /// lowers to, spliced with the `Cow` it answers.
    pub from_utf8_lossy: Option<DefId>,
    /// `std::result::Result`, `std::option::Option`, `std::sync::PoisonError`.
    pub std_result: Option<DefId>,
    pub option: Option<DefId>,
    pub poison_error: Option<DefId>,
    /// `core::str::{CharIndices, Chars, Bytes}`: the text iterators a `&str`'s own
    /// `char_indices()`/`chars()`/`bytes()` answers, constructed by the checker
    /// through their `from_text` constructors (an inherent `impl str` is not a
    /// shape registration accepts).
    pub char_indices: Option<DefId>,
    pub chars: Option<DefId>,
    pub bytes: Option<DefId>,
    /// `core::str::EscapeDebug`: what `s.escape_debug()` answers, built by the
    /// checker through `EscapeDebug::from_text` for the same reason as `chars`.
    pub str_escape_debug: Option<DefId>,
    /// `core::char::EscapeDebug`: what `c.escape_debug()` answers, built by the
    /// checker through `EscapeDebug::from_char`, the same shape as the text's.
    pub char_escape_debug: Option<DefId>,
    /// `core::fmt::CaseMap`: the floor's full case expansion, constructed by
    /// the checker for `char::to_lowercase` / `char::to_uppercase` so the
    /// multi-scalar mappings (`ß` to `SS`, `İ` to `i` and U+0307) are carried
    /// rather than dropped.
    pub char_case: Option<DefId>,
    /// `core::fmt::lowercase_text`: the floor's full lowercase mapping for a
    /// text, called by the checker for `str::to_lowercase`.
    pub str_lowercase: Option<DefId>,
    /// `core::fmt::{is_lowercase_char, is_uppercase_char, is_alphanumeric_char}`:
    /// the floor's case predicates, called by the checker for
    /// `char::is_lowercase` / `is_uppercase` / `is_alphanumeric`.
    pub char_is_lower: Option<DefId>,
    pub char_is_upper: Option<DefId>,
    pub char_is_alphanumeric: Option<DefId>,
    /// `alloc::vec::IntoIter`: the owned walk of a vector, declared in the prelude
    /// source's `alloc::vec` and built by the checker where a sequence's own
    /// `.into_iter()` sits in a position that names it (`typeck`'s
    /// `vec_into_iter_value`). Like `slice_iter` below it is not a `BuiltinKind`
    /// template: nothing in `templates()` lowers it by name, so the checker
    /// instantiates it at the caller's element itself.
    pub vec_into_iter: Option<DefId>,
    /// `core::array::IntoIter<T, N>`: the owned walk of an array, built by the
    /// checker for an array taken by value and named by the `IntoIter` projection.
    pub array_into_iter: Option<DefId>,
    /// `core::option::IntoIter<T>`: the by-value walk of an `Option`, declared in
    /// the prelude source's `std::option` and re-exported at `core::option`,
    /// which the checker builds where an `Option`'s `.into_iter()` sits in a
    /// position that names it (`typeck`'s `option_into_iter_value`).
    pub option_into_iter: Option<DefId>,
    /// `alloc::string::{from_utf8, from_utf8_unchecked}` and the failure
    /// `from_utf8` reports: the two byte-buffer constructors a `String` answers
    /// with. `String` is a builtin with no `impl` to look a method up in, so the
    /// checker spells these calls the way it spells `char_indices`.
    pub string_from_utf8: Option<DefId>,
    pub string_from_utf8_unchecked: Option<DefId>,
    pub from_utf8_error: Option<DefId>,
    /// `core::str::{is_char_boundary, char_len_utf8}`: the floor's byte-boundary
    /// functions, called by the checker for `text.is_char_boundary(i)` and
    /// `c.len_utf8()` — no inherent `impl str` can declare them here, the same
    /// reason `chars()` goes through `Chars::from_text`.
    pub str_is_char_boundary: Option<DefId>,
    pub char_len_utf8: Option<DefId>,
    /// `core::slice::Iter`: the borrowed walk of a slice, declared in the prelude
    /// source's `core::slice` and built by the checker where a sequence's own
    /// `.iter()` sits in a position that names it (`typeck`'s `slice_iter_value`).
    /// It is not a `BuiltinKind` template: nothing here lowers it by name, so the
    /// checker instantiates it at the caller's element itself.
    pub slice_iter: Option<DefId>,
    pub slice_iter_mut: Option<DefId>,
    /// `core::char_pred::{len_utf8, len_utf16, to_digit}`: `char`'s width and
    /// digit answers, called by the checker where a program writes one. The
    /// predicates rustc gives `char` are range tests and need no row.
    pub char_width_utf8: Option<DefId>,
    pub char_width_utf16: Option<DefId>,
    pub char_digit: Option<DefId>,
    /// The `char` class predicates in their associated-function form, by the
    /// name rustc gives them (`is_whitespace`, `is_ascii_digit`, …). Each is a
    /// function in the demand-spliced `core::char_pred` module, so
    /// `char::is_whitespace` is a value a program can hand to `str::contains`
    /// as well as call. Empty for a crate that names none of them.
    pub char_preds: Vec<(&'static str, DefId)>,
    /// The associated functions of the modelled containers and the four prelude
    /// text types that a program can carry as a value, keyed by the type's name
    /// and the method's: `("String", "into_boxed_str", def)`. Each is a function in
    /// the spliced floor whose body is the call, so the value is a function item
    /// with a real signature and a real address — the shape `map(String::into_boxed_str)`
    /// and `let mk = Vec::new` both need, and the one no `impl` can declare here
    /// because `String` and `Vec` are shapes with no def. Empty for a crate whose
    /// floor did not splice the functions.
    pub assoc_value_fns: Vec<(&'static str, &'static str, DefId)>,
}

impl Builtins {
    /// The template defs, paired with what each one is.
    pub fn templates(&self) -> [(Option<DefId>, BuiltinKind); 24] {
        [
            (self.ordering, BuiltinKind::Ordering),
            (self.arc, BuiltinKind::Arc),
            (self.rc, BuiltinKind::Rc),
            (self.rc_weak, BuiltinKind::Weak),
            (self.arc_weak, BuiltinKind::Weak),
            (self.mutex, BuiltinKind::Mutex),
            (self.mutex_guard, BuiltinKind::MutexGuard),
            (self.rwlock, BuiltinKind::RwLock),
            (self.rwlock_read_guard, BuiltinKind::RwLockReadGuard),
            (self.rwlock_write_guard, BuiltinKind::RwLockWriteGuard),
            (self.ref_guard, BuiltinKind::RefGuard),
            (self.ref_mut_guard, BuiltinKind::RefMutGuard),
            (self.once_lock, BuiltinKind::OnceLock),
            (self.std_result, BuiltinKind::Result),
            (self.option, BuiltinKind::Option),
            (self.poison_error, BuiltinKind::PoisonError),
            (self.hashmap, BuiltinKind::HashMap),
            (self.map_entry, BuiltinKind::MapEntry),
            (self.btreemap, BuiltinKind::BTreeMap),
            (self.btreeset, BuiltinKind::BTreeSet),
            (self.hashset, BuiltinKind::HashSet),
            (self.linkedlist, BuiltinKind::LinkedList),
            (self.vecdeque, BuiltinKind::VecDeque),
            (self.manually_drop, BuiltinKind::ManuallyDrop),
        ]
    }
}

/// One builtin trait: the names an `impl` of it must write, the members rustc
/// provides, the alternative member sets one of which completes an impl, and
/// which of the builtin questions answer `true` for it.
pub(crate) struct TraitRow {
    pub(crate) name: &'static str,
    /// An `impl` of the bare name is an impl of a trait this build carries.
    pub(crate) builtin: bool,
    /// A bound or a `use` may materialise the trait's row on the spot.
    pub(crate) materialises: bool,
    /// Rustc's prelude names the trait, so a method call needs no `use`.
    pub(crate) prelude: bool,
    pub(crate) required: &'static [&'static str],
    pub(crate) provided: &'static [&'static str],
    pub(crate) alternatives: &'static [&'static [&'static str]],
}

impl TraitRow {
    /// A trait known only by its member lists: not a builtin, never materialised
    /// from a bound, and not in the prelude.
    pub(crate) const fn members(name: &'static str) -> TraitRow {
        TraitRow {
            name,
            builtin: false,
            materialises: false,
            prelude: false,
            required: &[],
            provided: &[],
            alternatives: &[],
        }
    }

    const fn builtin(name: &'static str) -> TraitRow {
        TraitRow { builtin: true, ..TraitRow::members(name) }
    }

    const fn prelude(name: &'static str) -> TraitRow {
        TraitRow { builtin: true, materialises: true, prelude: true, ..TraitRow::members(name) }
    }

    const fn materialised(name: &'static str) -> TraitRow {
        TraitRow { builtin: true, materialises: true, ..TraitRow::members(name) }
    }

    /// A builtin trait rustc's prelude names whose bound never materialises the
    /// row: `Copy` and `TryFrom` are carried, and a bound on one is not.
    const fn in_prelude(name: &'static str) -> TraitRow {
        TraitRow { builtin: true, prelude: true, ..TraitRow::members(name) }
    }

    /// A trait rustc's prelude names that this build carries no builtin for: a
    /// call reaches it, an `impl` of the bare name does not.
    const fn prelude_only(name: &'static str) -> TraitRow {
        TraitRow { prelude: true, ..TraitRow::members(name) }
    }

    const fn requires(mut self, required: &'static [&'static str]) -> TraitRow {
        self.required = required;
        self
    }

    const fn provides(mut self, provided: &'static [&'static str]) -> TraitRow {
        self.provided = provided;
        self
    }

    const fn alternative(mut self, sets: &'static [&'static [&'static str]]) -> TraitRow {
        self.alternatives = sets;
        self
    }
}

/// The shape an area gives a provided method of one of its traits, in the
/// trait's own scope: its receiver, its parameters (the receiver's excluded) and
/// its return. `None` for a method whose signature this build cannot name.
pub(crate) type Provided =
    fn(&mut Store, &mut Resolution, &str, &str) -> Option<(Option<ReceiverKind>, Vec<Ty>, Ty)>;

/// One area of the shipped surface: a set of modules, the builtin traits
/// declared in them, and the two kinds of name resolution they carry.
pub(crate) struct Area {
    /// The paths a prelude trait is reachable through (`core::fmt`, `std::fmt`).
    /// Empty for an area whose names no bound may name by qualifier.
    pub(crate) qualifiers: &'static [&'static str],
    pub(crate) traits: &'static [TraitRow],
    /// Locate this area's builtin names in the registered tree.
    pub(crate) locate: Option<fn(&Store, &Resolution, &mut Builtins)>,
    pub(crate) signature: Option<Provided>,
}

impl Area {
    /// An area of builtin names only.
    pub(crate) const fn names(
        qualifiers: &'static [&'static str],
        locate: fn(&Store, &Resolution, &mut Builtins),
    ) -> Area {
        Area { qualifiers, traits: &[], locate: Some(locate), signature: None }
    }
}

/// Every area of the shipped surface, in the order the questions read them.
///
/// `core::fmt` is first because it is the one area whose lookup fills a slot a
/// later read depends on: the prelude methods the compiler lowers are found
/// through `Formatter`, and a formatter that is not found yet leaves the map
/// empty rather than partially filled.
const AREAS: &[Area] = &[
    fmt::AREA,
    str::AREA,
    string::AREA,
    borrow::AREA,
    cell::AREA,
    convert::AREA,
    clone::AREA,
    cmp::AREA,
    hash::AREA,
    iter::AREA,
    io::AREA,
    error::AREA,
    ops::AREA,
    mem::AREA,
    option::AREA,
    result::AREA,
    sync::AREA,
    rc::AREA,
    collections::AREA,
];

/// The row one trait name declares, if any area declares it.
fn row(name: &str) -> Option<&'static TraitRow> {
    AREAS.iter().flat_map(|area| area.traits.iter()).find(|row| row.name == name)
}

/// Every builtin trait, in registry order: the `core`/`std` markers an `impl` of
/// one is accepted for without a declaration.
pub fn builtin_trait(name: &str) -> bool {
    row(name).is_some_and(|row| row.builtin)
}

/// The modules a prelude trait is reachable through: naming one anywhere else
/// (`std::nonexistent::From`) is a path that does not exist.
pub fn builtin_trait_module(qualifier: &str) -> bool {
    qualifier == "core" || qualifier == "std" || AREAS.iter().any(|area| area.qualifiers.contains(&qualifier))
}

/// Whether a bound written `name` may materialise its trait row on the spot:
/// the prelude traits this build synthesises (`Clone`, `Into`, `AsRef`, …),
/// bare or through the module rustc declares them at. A bound is resolved
/// before any `impl` has materialised the row, so without this the same trait
/// a user declares dispatches through a generic receiver while the prelude's
/// own is "cannot find trait" — the split that gated generic derives and
/// `T: Into<U>`/`T: AsRef<U>` in real crates.
pub(crate) fn materialisable_builtin_bound(name: &str) -> bool {
    let (qualifier, bare) = match name.rsplit_once("::") {
        Some((qualifier, bare)) => (Some(qualifier), bare),
        None => (None, name),
    };
    row(bare).is_some_and(|row| row.materialises) && qualifier.is_none_or(builtin_trait_module)
}

/// The traits rustc's prelude names, whose methods are therefore callable with no
/// `use`. It is the 2021 prelude's traits plus `ToString`, which `std::string`
/// provides: `Hash`, `Hasher`, `Display`, `Debug` and `Write` are *not* here, and a
/// crate reaches their methods only by importing them.
pub(crate) fn prelude_trait_name(name: &str) -> bool {
    row(name).is_some_and(|row| row.prelude)
}

/// The sets of names an impl of a builtin trait may satisfy: it is complete when
/// it writes every name in *one* of these. Only `PartialOrd` has more than one
/// set, and for rustc's reason: the library requires `partial_cmp` and *provides*
/// `lt`/`le`/`gt`/`ge` from it, while this build's own `#[derive(PartialOrd)]` and
/// the impls already in the corpus write the four comparisons and nothing else.
/// Accepting only rustc's set would refuse every existing impl, and accepting only
/// the four refuses `semver`'s hand-written `fn partial_cmp(..) -> Option<Ordering>`
/// with four E0046s.
pub fn builtin_trait_alternatives(name: &str) -> Option<&'static [&'static [&'static str]]> {
    row(name).map(|row| row.alternatives).filter(|sets| !sets.is_empty())
}

/// The methods a builtin trait requires of an impl. An `impl` missing one is
/// rustc's E0046, which is what keeps `impl From<u8> for S {}` from compiling.
pub fn builtin_trait_required(name: &str) -> &'static [&'static str] {
    row(name).map_or(&[], |row| row.required)
}

/// Every name rustc accepts inside an `impl` of `name` that this build's own
/// declaration of the trait does not list.
///
/// A trait's provided methods carry a body in rustc, and an `impl` may override
/// one: it is a member of the trait even though this build declares only what an
/// impl must write (it refuses a default body, so its spliced `Iterator` names
/// `next` and nothing else). Without these names an override of `size_hint`, or
/// `PartialEq`'s `ne`, reads as a method the trait does not have — which is
/// rustc's `E0407` for a name that trait does not name at all.
///
/// The sets are rustc 1.99.0's member list for each trait, less the required
/// members the declarations already carry, and each name was probed against
/// rustc: an `impl` writing it is not `E0407` there. `Write` is both `core::fmt`
/// and `std::io`'s trait, whose names are unioned here — a name either one
/// declares is allowed rather than refusing a member rustc has.
///
/// Keyed by the trait's name, as the other builtin tables are, so a crate's own
/// trait that happens to carry one of these names allows a little more than
/// rustc would. The alternative — keying on the crate that declared the trait —
/// would refuse a member rustc has, which is the failure worth avoiding.
pub fn trait_provided_members(name: &str) -> &'static [&'static str] {
    row(name).map_or(&[], |row| row.provided)
}

/// The signature an impl of `decl` must give `method`: its receiver shape, its
/// parameters (the receiver's own excluded, as [`crate::TraitMethod`] carries
/// them) and its return, in the trait's scope.
///
/// A required member's shape is the declaration's own, so nothing is guessed. A
/// provided member's is rustc's, written out in the area that declares the trait,
/// for the ones whose types this build has — the rest answer `None`: an adapter
/// whose return is `Map<Self, F>`, `hash_one`'s generic argument, `clone_into`'s
/// `Self::Owned`, and the comparator shapes that take a closure are members whose
/// signature this build cannot name, and comparing an override against a guess
/// would refuse code rustc accepts.
pub(crate) fn trait_member_signature(
    store: &mut Store,
    res: &mut Resolution,
    decl: &crate::TraitDef,
    method: &str,
) -> Option<(Option<ReceiverKind>, Vec<Ty>, Ty)> {
    if let Some(declared) = decl.methods.iter().find(|declared| declared.name == method) {
        return Some((declared.receiver, declared.params.clone(), declared.ret));
    }
    let area = AREAS.iter().find(|area| area.traits.iter().any(|row| row.name == decl.name.as_str()))?;
    area.signature?(store, res, &decl.name, method)
}

/// The def a shipped path names, when the registered tree declares it.
///
/// The prelude is compiler-owned source (`busty_driver::prelude`), so a lookup
/// that fails means a crate was built without it — a unit test — and the area's
/// slot is simply absent, which reads as a plain struct rather than a refusal.
pub(crate) fn item(store: &Store, res: &Resolution, path: &[&str]) -> Option<DefId> {
    name(store, res, path, Namespace::Type)
}

/// The same, in the value namespace: a shipped function or constant.
pub(crate) fn value(store: &Store, res: &Resolution, path: &[&str]) -> Option<DefId> {
    name(store, res, path, Namespace::Value)
}

fn name(store: &Store, res: &Resolution, path: &[&str], ns: Namespace) -> Option<DefId> {
    let segments: Vec<String> = path.iter().map(|segment| (*segment).to_owned()).collect();
    res.item_path(store, CRATE_ROOT, &segments, false, ns, Span::DUMMY).ok()
}

/// Fill every [`Builtins`] slot from the area that owns the name.
///
/// One walk of [`AREAS`]: the checker asks for these defs by path once, after the
/// tree is registered, and an area whose module the crate never spliced simply
/// finds nothing.
pub(crate) fn locate_builtins(store: &Store, res: &mut Resolution) {
    let mut builtins = std::mem::take(&mut res.builtins);
    for area in AREAS {
        if let Some(locate) = area.locate {
            locate(store, res, &mut builtins);
        }
    }
    res.builtins = builtins;
}

#[cfg(test)]
mod tests {
    //! The registry's answers, pinned by name. Each set was a `matches!` arm
    //! before it was a row, and a row's flags are the four questions those arms
    //! answered: dropping one is a trait that stops resolving with nothing in the
    //! tables to see it, which is how `Copy` left `builtin_trait` once.

    use super::*;

    #[test]
    fn the_name_sets_are_what_the_tables_spelled() {
        for name in [
            "From", "Into", "TryFrom", "TryInto", "Default", "Clone", "Copy", "PartialEq", "Eq",
            "PartialOrd", "Ord", "Hash", "Display", "Debug", "AsRef", "AsMut", "ExactSizeIterator",
        ] {
            assert!(builtin_trait(name), "{name} is a builtin trait");
        }
        for name in ["Iterator", "IntoIterator", "FromIterator", "Extend", "ToString", "ToOwned", "FromStr"] {
            assert!(!builtin_trait(name), "{name} is not a builtin trait");
        }

        for name in [
            "From", "Into", "TryFrom", "TryInto", "Default", "Clone", "PartialEq", "Eq",
            "PartialOrd", "Ord", "Hash", "Display", "Debug", "AsRef", "AsMut",
        ] {
            assert!(materialisable_builtin_bound(name), "a bound on {name} materialises its row");
        }
        for name in ["Copy", "Iterator", "ToString"] {
            assert!(!materialisable_builtin_bound(name), "a bound on {name} does not");
        }
        assert!(materialisable_builtin_bound("core::cmp::Ord"));
        assert!(materialisable_builtin_bound("std::clone::Clone"));
        assert!(!materialisable_builtin_bound("std::nonexistent::Ord"));

        for name in [
            "Clone", "Copy", "PartialEq", "Eq", "PartialOrd", "Ord", "From", "Into", "TryFrom",
            "TryInto", "Default", "ToString", "ToOwned", "FromIterator", "Iterator",
            "IntoIterator", "Extend", "AsRef", "AsMut",
        ] {
            assert!(prelude_trait_name(name), "{name} is in the prelude");
        }
        for name in ["Hash", "Display", "Debug", "Write", "Hasher", "Error"] {
            assert!(!prelude_trait_name(name), "{name} is not in the prelude");
        }

        for qualifier in [
            "core", "std", "core::fmt", "std::fmt", "core::convert", "std::convert", "core::clone",
            "std::clone", "core::cmp", "std::cmp", "core::hash", "std::hash", "core::marker",
            "std::marker", "core::default", "std::default",
        ] {
            assert!(builtin_trait_module(qualifier), "{qualifier} qualifies a prelude trait");
        }
        for qualifier in ["core::str", "std::str", "core::iter", "std::io", "core::ops", "core::error"] {
            assert!(!builtin_trait_module(qualifier), "{qualifier} does not");
        }
    }

    #[test]
    fn the_member_lists_are_the_ones_the_tables_carried() {
        assert_eq!(builtin_trait_required("From"), &["from"]);
        assert_eq!(builtin_trait_required("PartialOrd"), &["lt", "le", "gt", "ge"]);
        assert_eq!(builtin_trait_required("Eq"), &[] as &[&str]);
        assert_eq!(builtin_trait_required("FromStr"), &["from_str"]);
        assert_eq!(builtin_trait_required("NotATrait"), &[] as &[&str]);
        assert_eq!(
            builtin_trait_alternatives("PartialOrd"),
            Some(&[&["partial_cmp"][..], &["lt", "le", "gt", "ge"][..]][..])
        );
        assert_eq!(builtin_trait_alternatives("Ord"), None);
        assert!(trait_provided_members("Iterator").contains(&"size_hint"));
        assert!(trait_provided_members("Write").contains(&"write_fmt"));
        assert_eq!(trait_provided_members("NotATrait"), &[] as &[&str]);
    }

    #[test]
    fn every_area_owns_its_trait_names() {
        let mut seen: Vec<&str> = Vec::new();
        for area in AREAS {
            for row in area.traits {
                assert!(!seen.contains(&row.name), "{} is declared twice", row.name);
                seen.push(row.name);
            }
            if area.signature.is_some() {
                assert!(!area.traits.is_empty(), "a signature needs a trait to answer for");
            }
        }
    }
}
