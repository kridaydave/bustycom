//! The module tree the shipped `core` and `std` roots stand up.
//!
//! The floor is two tables — the modules each root ships, and the items rustc
//! answers at a second path — and the registration that builds the nodes for
//! them. An area's *items* are not here: a module node answers `use core::mem;`
//! and this build fills it one item at a time from the spliced prelude.

use busty_span::Span;
use busty_store::Store;
use busty_syntax::Vis;

use crate::{Child, Module, ModuleId, Name, Namespace, Resolution, CRATE_ROOT};

/// The modules of `core` this build ships as a floor.
///
/// This build resolves its own crate and reads no dependency's metadata, so a
/// `use core::…` cannot be answered from a real crate. What it *can* answer is
/// what the compiler itself implements, and the surface is named here one module
/// at a time: a module in this list is a path a crate may import, and its items
/// exist once the phase that implements them registers them (the driver's
/// `core::fmt` floor is the first). `handoffs/std-inventory/std-inventory.md`
/// counts what the target tree actually reaches for.
///
/// A crate that declares its own `core` module shadows this table, the way a
/// crate's own `Vec` shadows the builtin.
const CORE_FLOOR: &[&str] = &[
    "any", "alloc", "array", "ascii", "borrow", "boxed", "cell", "char", "clone", "cmp", "convert", "default", "ffi",
    "fmt",
    "hash", "hint", "iter", "marker", "mem", "num", "ops", "option", "panic", "ptr", "result", "slice", "str",
    "string", "sync", "task", "time", "vec", "f32", "f64", "net",
];

/// The modules of `std` this build ships. `std` re-exports every `core` module
/// and adds the host surface, so the list is `core`'s plus the rest — but each
/// name is still a module of its own here, because this build has no re-export of
/// a whole module to give it.
const STD_FLOOR: &[&str] = &[
    "any", "alloc", "array", "ascii", "backtrace", "borrow", "boxed", "cell", "char", "clone", "cmp", "collections",
    "convert", "default", "env", "error", "ffi", "fmt", "fs", "hash", "hint", "io", "iter", "marker", "mem", "net", "num", "ops",
    "os",
    "option", "panic", "path", "prelude", "process", "ptr", "result", "slice", "str", "string", "sync", "task",
    "thread", "time", "vec", "f32", "f64",
];

/// Register the shipped `core` and `std` modules.
///
/// They hang off the crate root as *parents* without being entries in its
/// children: a path whose first segment names no module in this crate falls back
/// to them, so `mod core` in the crate being compiled still means the crate's own
/// module, and `use core::fmt;` in that crate still means the shipped floor when
/// there is no such module. Nothing here claims an item: a floor module with no
/// items answers `use core::mem;` and refuses `core::mem::size_of` by name.
pub(crate) fn register_floor(store: &mut Store, res: &mut Resolution) {
    for (root_name, children) in [("core", CORE_FLOOR), ("std", STD_FLOOR)] {
        // A crate's own module of that name (the driver splices one beside the crate
        // root) is the one a path here means: the floor then only adds the modules
        // it does not have, so a real `core::fmt` is never shadowed by an empty one.
        let existing = res
            .module(CRATE_ROOT)
            .children
            .iter()
            .find(|child| res.modules.modules[child.module as usize].name == root_name)
            .map(|child| child.module);
        let root = match existing {
            // The driver splices `core` and `std` beside the crate root, so the
            // root that is already there *is* the shipped one — a crate cannot
            // declare one of its own, because that name is taken (rustc's
            // `E0428`). It is a floor root for the same reason a created one is:
            // a name inside it that this build has not built is a surface it
            // still owes the crate, not a name the crate mistyped.
            Some(root) => root,
            None => push_floor_module(res, CRATE_ROOT, root_name),
        };
        for name in children {
            // `core::ops` is a module the spliced floor source declares and this
            // build fills one item at a time: the ten arithmetic traits are *rows*
            // materialised on demand rather than items, and the range surface is
            // declared beside them. So a name inside it that is not built is a
            // surface this build still owes the crate — `impl core::ops::Index for
            // S` is refused by name, not reported as a trait rustc does not have.
            // The other declared modules (`core::mem`, `core::fmt`) ship their
            // items, and a name missing there stays the ordinary unresolved import.
            if let Some(child) = res.child(store, root, name).map(|child| child.module) {
                if *name == "ops" {
                    res.floor.push(child);
                }
                continue;
            }
            if res.imports_name(root, name) {
                continue;
            }
            let child = push_floor_module(res, root, name);
            res.modules.modules[root as usize].children.push(Child {
                name: store.intern_str(name),
                module: child,
                vis: Vis::Public,
                imported: false,
            });
        }
        // Every module below a shipped root is the floor, not only the ones this
        // table creates: the prelude source beside it declares `core::cmp`,
        // `core::num` and the rest, and a name missing from any of them is a
        // surface this build owes rather than a name the crate mistyped. Marking
        // only the created modules made `core::cmp::Reverse` answer `E0432
        // unresolved import` while `core::option::Option` — in a module this table
        // *did* create — answered with the named refusal, for the same kind of gap.
        mark_floor(res, root);
        res.floor_roots.push((root_name.to_owned(), root));
    }
}

pub(crate) fn push_floor_module(res: &mut Resolution, parent: ModuleId, name: &str) -> ModuleId {
    let id = res.modules.modules.len() as ModuleId;
    res.modules.modules.push(Module {
        def: None,
        parent: Some(parent),
        name: name.to_owned(),
        values: Vec::new(),
        types: Vec::new(),
        children: Vec::new(),
        imports: Vec::new(),
        globs: Vec::new(),
    });
    id
}

/// Mark a shipped module and everything below it as the floor, so a name this
/// build does not declare inside it is reported as a surface it owes rather than
/// as a name the crate mistyped.
pub(crate) fn mark_floor(res: &mut Resolution, module: ModuleId) {
    if !res.floor.contains(&module) {
        res.floor.push(module);
    }
    let children: Vec<ModuleId> = res.module(module).children.iter().map(|child| child.module).collect();
    for child in children {
        mark_floor(res, child);
    }
}

/// The floor items rustc declares at one path and this build declares at the
/// other. `Duration` is `core::time`'s in rustc and `std::time`'s here, and a
/// crate writes either spelling of one item; both have to answer, and with the
/// same def — a second declaration would be a second type under a second path.
///
/// Each row is (the path this build declares the names at, another path rustc
/// answers them at, the names both paths answer). The names are listed rather
/// than copied from the module whole: a name that lands in `std::str` tomorrow
/// is not thereby a name rustc answers at `core::str`.
const FLOOR_MIRRORS: &[(&str, &str, &[&str])] = &[
    ("std::cell", "core::cell", &["BorrowError", "BorrowMutError", "Cell", "Ref", "RefCell", "RefMut", "UnsafeCell"]),
    ("std::time", "core::time", &["Duration"]),
    // rustc declares the address types in `core::net` and re-exports them here, so
    // `use core::net::IpAddr` and `use std::net::IpAddr` name one type. serde_core
    // spells the first under `no_std` and the second under `std`.
    (
        "std::net",
        "core::net",
        &["AddrParseError", "IpAddr", "Ipv4Addr", "Ipv6Addr", "SocketAddr", "SocketAddrV4", "SocketAddrV6"],
    ),
    ("std::panic", "core::panic", &["Location"]),
    ("std::str", "core::str", &["Split", "Lines", "from_utf8"]),
    // `slice::from_raw_parts`, `slice::Iter` and `slice::IterMut` are
    // `core::slice`'s in rustc and re-exported at `std::slice`, and a crate spells
    // whichever it imports — `anyhow` writes `use core::slice;` and `ryu` writes
    // `std::slice` under `std`. `Iter`/`IterMut` are spliced only when the crate
    // writes the word, so the row is skipped for a crate whose `core::slice`
    // never opened. `IterMut` is the name clap_builder spells at
    // `std::slice::IterMut`: it writes the type as a field of its own
    // `flat_map::IterMut`, and `std` shipped the module with the type missing.
    ("core::slice", "std::slice", &["from_raw_parts", "Iter", "IterMut"]),
    // `ParseIntError` is `core::num`'s in rustc and the text surface's here, and a
    // crate names it by either path: `csv`'s `deserialize_int` answers a
    // `Result<$inttype, ParseIntError>` built by `<$inttype>::from_str_radix`. The
    // row is skipped when the text surface is not spliced, which is the same
    // condition under which the type does not exist.
    ("std::str", "core::num", &["ParseIntError"]),
    // rustc re-exports `ParseIntError` at `std::num` as well — the spelling `csv`
    // writes, `use std::num::ParseIntError` beside its `num` sibling — and the
    // float error's two rows below were already both there.
    ("std::str", "std::num", &["ParseIntError"]),
    // A float `parse`'s error is `core::num::ParseFloatError` in rustc and the
    // text surface's here, so both of rustc's spellings name it: a crate that
    // prints the reason writes `use std::num::ParseFloatError`, and one that
    // matches on `core::num::…` writes the other.
    ("std::str", "core::num", &["ParseFloatError"]),
    ("std::str", "std::num", &["ParseFloatError"]),
    // `Utf8Error` is *declared* in `std::io` here and re-exported at `std::str`,
    // and the re-export is one of the imports this pass runs before — so the row
    // names the module that holds the item rather than the one that will.
    ("std::io", "core::str", &["Utf8Error"]),
    ("core::str", "alloc::str", &["CharIndices", "Chars", "FromStr"]),
    ("std::str", "alloc::str", &["Split", "Lines", "from_utf8", "from_utf8_unchecked"]),
    ("std::io", "alloc::str", &["Utf8Error"]),
    ("std::ffi", "alloc::ffi", &["NulError"]),
    // `Display`, `Formatter` and `Result` are the three `alloc::fmt` names the
    // floor's own text re-exports from `core::fmt`; these five are the rest of what
    // rustc's `alloc::fmt` carries.
    ("core::fmt", "alloc::fmt", &["Alignment", "Arguments", "Debug", "Error", "Write"]),
];

/// Bind [`FLOOR_MIRRORS`]' names at the second path, so one item answers to both
/// spellings rustc gives it.
///
/// A binding, not a declaration: the name resolves to the def the first path
/// holds, which is what makes `core::time::Duration` and `std::time::Duration`
/// one type. The module is created when the floor table stands none up
/// (`alloc::str`), so the path answers even before its item does; and a row is
/// skipped when the module holding the item is one this crate's splice left out —
/// there is no `Cell` for `core::cell` to name in a surface without `std::cell`.
pub(crate) fn mirror_floor_items(store: &mut Store, res: &mut Resolution) {
    let segments =
        |path: &str| -> Vec<String> { path.split("::").map(str::to_owned).collect::<Vec<String>>() };
    for (declared, spelled, names) in FLOOR_MIRRORS {
        let Ok(source) = res.module_path(store, CRATE_ROOT, &segments(declared), false, Span::DUMMY) else {
            continue;
        };
        if res.is_unspliced(source) {
            continue;
        }
        let Some(target) = floor_module_or_create(store, res, &segments(spelled)) else { continue };
        if res.is_unspliced(target) {
            continue;
        }
        for name in *names {
            for ns in [Namespace::Type, Namespace::Value] {
                let Some((def, vis)) = res.binding(store, source, name, ns).map(|entry| (entry.def, entry.vis.clone())) else {
                    continue;
                };
                if res.binding(store, target, name, ns).is_some() {
                    break;
                }
                let bound = Name { name: store.intern_str(name), def, vis, imported: true, owner: None };
                if ns == Namespace::Type {
                    res.modules.modules[target as usize].types.push(bound);
                } else {
                    res.modules.modules[target as usize].values.push(bound);
                }
                break;
            }
        }
    }
}

/// The module a floor path names, created below its shipped root when the floor
/// table has no node for it (`alloc::str`). `None` when the root itself is not
/// bound — an `alloc::` path in a crate with no `extern crate alloc;` is not a
/// module this crate has, and standing one up would answer a path the crate
/// cannot write.
pub(crate) fn floor_module_or_create(store: &mut Store, res: &mut Resolution, segments: &[String]) -> Option<ModuleId> {
    let (root_name, rest) = segments.split_first()?;
    let mut module = res.floor_roots.iter().find(|(name, _)| name == root_name).map(|(_, id)| *id)?;
    for name in rest {
        module = match res.child(store, module, name) {
            Some(child) => child.module,
            None => {
                let child = push_floor_module(res, module, name);
                res.modules.modules[module as usize].children.push(Child {
                    name: store.intern_str(name),
                    module: child,
                    vis: Vis::Public,
                    imported: false,
                });
                mark_floor(res, child);
                child
            }
        };
    }
    Some(module)
}
