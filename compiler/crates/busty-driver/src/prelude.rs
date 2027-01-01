//! The standard-library surface this build declares, and nothing else of it.
//!
//! A program that touches a file spells `std::fs::read_dir` exactly as rustc's
//! does, so the surface has to exist as real paths and real types rather than as
//! a list of names the compiler recognises at a call site. It is written here as
//! **Rust the front end reads**, spliced into the crate root as `pub mod std`
//! before lowering: the enum, the struct and the `impl` block are ordinary items
//! from that point on, so instantiations, layouts, method resolution and privacy
//! all come from the machinery the corpus already pins for a user's own types.
//!
//! What is not Rust is the kernel. The routines below are declared with a stub
//! body (`loop {}`) and are registered as [`busty_store::Intrinsic`]s right after
//! registration, which is what lets the backend lower their calls to `open`,
//! `read`, `write`, `lseek`, `stat`, `mkdir`, `unlink` and `opendir`/`readdir`.
//! The stub is emitted as an object like any other item and is never called: a
//! call to one of these defs is a `Callee::Intrinsic`, never a symbol.
//!
//! The surface is deliberately the part `io/fs` needs and no more. `Read`, `Write`
//! and `Seek` are declared here as traits with the methods this surface calls —
//! the rest of rustc's versions of them is absent. What else is absent is named in
//! `compiler/corpus/README.md` beside the surface that is present, with the
//! reason: `Vec` and `String` (so `fs::read` and `read_to_string` have no return
//! type here), `Path`/`PathBuf` (so a directory entry's name is a `&str`), and
//! `Iterator` (`for` walks a `ReadDir` directly). `Drop for File` is not on that
//! list any more: the type releases its descriptor through a destructor of its
//! own, and a program that opens files in a loop keeps its descriptors.

use busty_diag::Diags;
pub use crate::embedded::*;
use busty_syntax::{Frontend, ItemTree, ParsedFile};

/// Where the prelude's own diagnostics point: a file of its own, so a defect in
/// it cannot be mistaken for a defect in the program being compiled.
pub const FILE_NAME: &str = "<std>";

/// Append `text` to `into` with its comment-only lines dropped.
///
/// The spliced floor is 122 kB of text and a quarter of its lines are prose that
/// documents this compiler to itself; the copy a compile reads leaves them behind
/// (`build.rs` strips them from the embedded text, so they are not in the image
/// either). This still scans a string that has not been through that step — the
/// `&str` inputs the tests hand it — and leaves one that has untouched.
///
/// A line goes only when its first non-whitespace characters are `//` **and** it
/// starts outside a string literal: `"//"` and a raw string whose body holds a
/// comment are text the parser needs. The scan tracks raw strings (`r#"…"#` with any
/// number of hashes) and ordinary strings with escapes, so a line inside either is
/// kept whole.
pub fn push_without_comment_lines(into: &mut String, text: &str) {
    if keep_comment_lines() {
        into.push_str(text);
        return;
    }
    for_each_kept_line(text, |line| into.push_str(line));
}

/// The instrument's switch: `BUSTY_KEEP_FLOOR_COMMENTS=1` splices the text as
/// written, so one binary can measure both arms of this change on one host.
pub fn keep_comment_lines() -> bool {
    std::env::var_os("BUSTY_KEEP_FLOOR_COMMENTS").is_some()
}

/// The length [`push_without_comment_lines`] will write, without writing it: the
/// splice reserves exactly the text it is about to append, and a reservation taken
/// from the unstripped length holds a block a quarter larger than the copy.
pub fn without_comment_lines_len(text: &str) -> usize {
    if keep_comment_lines() {
        return text.len();
    }
    let mut len = 0usize;
    for_each_kept_line(text, |line| len += line.len());
    len
}

/// Every line of `text` that is not a comment line, in order.
fn for_each_kept_line(text: &str, mut keep: impl FnMut(&str)) {
    let mut raw_hashes: Option<usize> = None;
    let mut in_string = false;
    for line in text.split_inclusive('\n') {
        let bytes = line.as_bytes();
        let mut comment = false;
        let mut first_code = true;
        let mut i = 0;
        while i < bytes.len() {
            if let Some(hashes) = raw_hashes {
                if bytes[i] == b'"' && (1..=hashes).all(|k| bytes.get(i + k) == Some(&b'#')) {
                    raw_hashes = None;
                    i += 1 + hashes;
                    continue;
                }
                i += 1;
                continue;
            }
            if in_string {
                match bytes[i] {
                    b'\\' => i += 2,
                    b'"' => {
                        in_string = false;
                        i += 1;
                    }
                    _ => i += 1,
                }
                continue;
            }
            if first_code && !bytes[i].is_ascii_whitespace() {
                first_code = false;
                if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'/') {
                    comment = true;
                    break;
                }
            }
            if bytes[i] == b'r' {
                let mut hashes = 0;
                let mut k = i + 1;
                while bytes.get(k) == Some(&b'#') {
                    hashes += 1;
                    k += 1;
                }
                if bytes.get(k) == Some(&b'"') {
                    raw_hashes = Some(hashes);
                    i = k + 1;
                    continue;
                }
            }
            if bytes[i] == b'"' {
                in_string = true;
            }
            i += 1;
        }
        if !comment {
            keep(line);
        }
    }
}

/// The prelude's source. Every item is `pub`: a program reaches them through
/// `use std::…`, exactly as it reaches the real library's.
/// The standard-library surface this build declares, as fragments the splice can
/// leave out.
///
/// A fragment's first field is the module it holds when the crate may not need it
/// (`path`, `sync`, `ffi`, ...) and the empty string when every crate needs it. The
/// text is the same text one string used to hold: joined in this order it is the
/// surface this build shipped before the split, so a fragment boundary is a place
/// the splice may cut, never a change of what a crate sees.







/// The containers' associated functions, carried as values: the address a value
/// path like `map(String::into_boxed_str)` or `let mk = Vec::new` names.
///
/// `String` and `Vec` are builtins of every crate with no `impl` to hold a
/// function, so each is a function here whose body *is* the call. Spliced into
/// every crate rather than on demand: the names a demand scan would read are the
/// method's own (`new`, `as_str`), which every crate writes for its own types.

pub(crate) fn fragments() -> &'static [(&'static str, &'static LazyText)] {
    static CELL: std::sync::OnceLock<Vec<(&'static str, &'static LazyText)>> = std::sync::OnceLock::new();
    CELL.get_or_init(|| vec![
    ("", &ALWAYS_0_LAZY),
    ("cmp", &CMP_REEXPORT_LAZY),
    ("", &ALWAYS_1_LAZY),
    ("ops", &OPS_REEXPORT_LAZY),
    ("", &ALWAYS_2_LAZY),
    ("mem", &MEM_REEXPORT_LAZY),
    ("", &ALWAYS_3_LAZY),
    ("", &ASSOC_VALUES_LAZY),
    // sync
    ("sync", &FRAG_00_SYNC_LAZY),
    // cell
    ("cell", &FRAG_01_CELL_LAZY),
    // always
    ("", &FRAG_02_ALWAYS_LAZY),
    // collections
    ("collections", &FRAG_03_COLLECTIONS_LAZY),
    // always
    ("", &FRAG_04_ALWAYS_LAZY),
    // num
    //
    // `std::num` re-exports `core::num`, and that floor module is demand-only: a crate
    // that names none of these pays for neither. The `pub use` is one line because
    // `declared_names` reads a re-export from the line it is written on — a brace list
    // wrapped across two declares nothing, and the fragment is then kept only by the
    // word `num` rather than by every name it serves.
    ("num", &FRAG_05_NUM_LAZY),
    // alloc
    //
    // The `alloc` crate's own surface, as `std` re-exports it: `Layout` and
    // `alloc::alloc`'s three functions, `Cow`, `ToOwned`, `Borrow` and
    // `ToString`. Every line here names `crate::__busty_alloc_crate`, so this
    // fragment and that module have to be spliced together or neither — a
    // re-export of a module the demand rule elided is an import no program wrote
    // and resolution refuses it. A crate that names none of these pays for
    // neither: `hello` was keeping 195 lines of allocator surface and two
    // trait impls it never reached.
    ("alloc", &FRAG_06_ALLOC_LAZY),

    // rc
    ("rc", &FRAG_07_RC_LAZY),
    // io
    ("io", &FRAG_08_IO_LAZY),
    // fs
    ("fs", &FRAG_09_FS_LAZY),
    // env
    ("env", &FRAG_10_ENV_LAZY),
    // ffi
    ("ffi", &FRAG_11_FFI_LAZY),
    // path
    ("path", &FRAG_12_PATH_LAZY),
    // os
    ("os", &FRAG_13_OS_LAZY),
    // text
    //
    // Not always-spliced: `std::str` is the surface's copy of what `core::str` holds, and
    // both are spliced together or not at all, so the demand name is one flag rather than
    // the word `str` — every crate writes `&str`, which is why a word scan cannot decide it
    // and [`names_text`] reads a crate's own names instead.
    ("text", &FRAG_14_TEXT_LAZY),
    // process
        ("process", &FRAG_15_PROCESS_LAZY),
    ("time", &FRAG_16_TIME_LAZY),
    // backtrace
    ("backtrace", &FRAG_17_BACKTRACE_LAZY),
    // thread
    ("thread", &FRAG_18_THREAD_LAZY),

    // core num ops
    ("core_num_ops", &FRAG_19_CORE_NUM_OPS_LAZY),
    ("net", &FRAG_20_NET_LAZY),

    ])
    .as_slice()
}

/// The line that closes the surface's one `pub mod std`: spliced last, after the
/// demand-only modules and the `arch` re-export.
const STD_CLOSE: &str = "}\n";

/// `std::arch`'s re-export: the path a crate spells the vector modules by, and
/// rustc's `std` carries it as a re-export of `core::arch` — one declaration reached
/// by two names, not two copies of it.
///
/// Spliced exactly when the floor carries `CORE_ARCH` (see [`names_arch`] and
/// `splice`'s `with_arch`): an always-present `pub use crate::core::arch;` is an
/// import no crate asked for, and it kept 266 lines of vector types and lane
/// arithmetic in every crate's parse. It declares no item, so the demand rule cannot
/// answer for it — the driver decides both halves together, as it does for `rc`.

/// `std::ptr`'s re-export, spliced exactly when the floor carries `CORE_PTR` (see
/// [`names_ptr`] and `splice_text`'s `with_ptr`): rustc's `std` carries the module as
/// a re-export of `core::ptr`, so a crate that names it reaches the same declaration
/// by either path, and a crate that never does pays for neither.

/// `std::u8` … `std::f64`: rustc's `std` carries each primitive's module as a
/// re-export of `core`'s, so `std::u32::MAX` and `core::u32::MAX` are one constant
/// at two spellings — which is why this is a `pub use` and not a second copy of the
/// constants.
///
/// Spliced exactly when the floor carries the module it names (`CORE_PRIM_MODULES`,
/// see [`names_primitive_modules`]): a `pub use` of a module the floor elided is an
/// import no program wrote, and resolution refuses it. `usize` and `isize` are not
/// here — their `core` modules are in the always-spliced floor, so their re-exports
/// are in the always-spliced surface ([`ALWAYS_2`]).

/// Every module a crate may reach without needing: the `std` modules this build
/// declares that a program which never names them pays nothing for.
pub const DEMANDED: [&str; 22] = [
    "sync", "cell", "collections", "io", "fs", "env", "ffi", "path", "os", "process", "thread", "time", "rc", "backtrace",
    "text", "net", "mem", "cmp", "ops", "core_num_ops", "alloc", "num"
];

/// Write the surface one crate sees into `into`: every fragment every crate needs,
/// plus the ones the crate was found to reach.
///
/// Built in place rather than returned, because the source map is where the text
/// ends up: assembling an owned string and adding it copied the surface twice at
/// once and took the peak *up* by 150 kB, which is the whole point of the split
/// spent in the wrong direction.
pub fn splice_text(into: &mut String, demanded: &[&str], with_arch: bool, with_ptr: bool, with_prim_mods: bool) {
    // The whole surface's length, summed from the fragments rather than written
    // down: a hand-maintained byte count of a UTF-8 text goes stale the moment
    // someone adds a declaration (and one did, within the hour, on a merge), and a
    // reservation 82 bytes short costs a doubling that stays resident for the
    // whole compile — 70 kB of the peak for a refactor that was meant to change
    // nothing.
    // The reservation is the text that is actually written: a splice that reserved
    // the unstripped length would hold a block a quarter larger than the copy it
    // fills, and that slack is resident for the whole compile.
    let wanted = |name: &str| name.is_empty() || demanded.contains(&name);
    let total = fragments().iter().filter(|(name, _)| wanted(name)).map(|(_, body)| body.with(without_comment_lines_len)).sum::<usize>()
        + if with_arch { without_comment_lines_len(STD_ARCH()) } else { 0 }
        + if with_ptr { without_comment_lines_len(STD_PTR()) } else { 0 }
        + if with_prim_mods { without_comment_lines_len(STD_PRIM_MODULES()) } else { 0 }
        + without_comment_lines_len(STD_CLOSE);
    into.reserve(total);
    for (name, body) in fragments() {
        if wanted(name) {
            push_without_comment_lines(into, body.get());
        }
    }
    if with_arch {
        push_without_comment_lines(into, STD_ARCH());
    }
    if with_ptr {
        push_without_comment_lines(into, STD_PTR());
    }
    if with_prim_mods {
        push_without_comment_lines(into, STD_PRIM_MODULES());
    }
    push_without_comment_lines(into, STD_CLOSE);
}

/// The same text as a value, for a caller that has no map to write into.
/// The same text as a value, for a caller that has no map to write into. The
/// `arch` re-export is a driver decision (`with_arch`), so a caller of this one gets
/// the surface without it.
pub fn source(demanded: &[&str]) -> String {
    let mut text = String::new();
    splice_text(&mut text, demanded, false, false, false);
    text
}

/// Every fragment's text, whatever a crate needs: the word list a program's
/// identifiers are matched against must not depend on the demand set, because a
/// name this build declares is a name a program is allowed to write.
pub fn every_fragment() -> impl Iterator<Item = &'static LazyText> {
    fragments().iter().map(|(_, body)| *body)
}

/// What a fragment offers a crate: the types and free functions its own text
/// declares `pub`. Scanned from the text it describes, so a module cannot gain a
/// public type without the demand rule learning its name.
pub(crate) fn declared_names<'a>(body: &'a str) -> Vec<&'a str> {
    let mut out: Vec<&'a str> = Vec::new();
    let mut push = |name: &'a str, out: &mut Vec<&'a str>| {
        if !name.is_empty() && !out.contains(&name) {
            out.push(name);
        }
    };
    for line in body.lines() {
        let line: &'a str = line.trim_start();
        // A fragment whose public face is a re-export (`pub use
        // self::core::marker::PhantomData;`) offers the name the re-export
        // *binds*, not the path it names. Reading only `pub struct`-shaped lines
        // missed every one of those, so a fragment could be declared, demanded
        // and dropped by the same scan that was supposed to see what it offers.
        for name in re_exported_names(line) {
            push(name, &mut out);
        }
        // `pub const fn ` comes before `pub const `: a `const fn` declares the
        // *function's* name, and reading it under the constant head declares `fn`,
        // which every crate writes — so one fragment's `const fn` kept every
        // fragment that has one.
        let rest = ["pub struct ", "pub enum ", "pub trait ", "pub type ", "pub const fn ", "pub fn ", "pub const ", "pub mod "]
            .iter()
            .find_map(|head| line.strip_prefix(head));
        let Some(rest) = rest else { continue };
        // The qualifier between `pub` and the kind is not the name: `pub const fn
        // transmute` matched `pub const ` and declared the word `fn`, which every
        // program writes, so one such item made every crate demand the module it
        // sits in. A `pub const NAME` item still reads as NAME, because only a
        // `fn` behind the qualifier is the case being peeled.
        let rest = ["unsafe fn ", "async fn ", "fn "]
            .iter()
            .find_map(|qualifier| rest.strip_prefix(qualifier))
            .unwrap_or(rest);
        let len = rest.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(rest.len());
        if len > 0 {
            push(&rest[..len], &mut out);
        }
    }
    out
}

/// The names one `pub use` line binds, read from the line alone: a fragment's
/// text is spliced whole or not at all, so this has to be true of a head with no
/// optional half as much as of the full text, and it must not care about a
/// `//@optional` comment beside the statement.
///
/// Three shapes, which are the three the floor and serde's crate root write: a
/// bare path (`pub use crate::core::fmt;` declares `fmt`), a brace list
/// (`pub use crate::core::mem::{size_of, ManuallyDrop};` declares both, and
/// `{self, X}` declares the module the path names as well), and an alias
/// (`pub use crate::std::option::Option as UpgradeResult;` declares the alias,
/// which is the name a crate can actually write).
fn re_exported_names<'a>(line: &'a str) -> Vec<&'a str> {
    let Some(rest) = line.strip_prefix("pub use ") else { return Vec::new() };
    let rest = rest.split(';').next().unwrap_or(rest).trim_end();
    if rest.is_empty() {
        return Vec::new();
    }
    let last_segment = |path: &'a str| -> &'a str { path.trim().rsplit("::").next().unwrap_or(path).trim() };
    if let Some((_, alias)) = rest.rsplit_once(" as ") {
        let alias = alias.trim();
        return if alias.is_empty() { Vec::new() } else { vec![alias] };
    }
    let Some(open) = rest.find('{') else {
        return vec![last_segment(rest)];
    };
    let Some(close) = rest.rfind('}') else { return Vec::new() };
    let prefix = rest[..open].trim_end().trim_end_matches("::");
    let mut out: Vec<&'a str> = Vec::new();
    for item in rest[open + 1..close].split(',') {
        let item = item.trim();
        let named = match item.rsplit_once(" as ") {
            Some((_, alias)) => alias.trim(),
            None => item,
        };
        // `self` in a brace list is the module the path before the braces names.
        let name = if named == "self" { last_segment(prefix) } else { last_segment(named) };
        if !name.is_empty() && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// Names a fragment serves that it does not declare: a *method* a crate's call is
/// rewritten into, which no `pub use` can spell.
///
/// The demand rule reads items, and `from_str_radix` is an associated function of
/// the integer widths — the checker rewrites `<int>::from_str_radix(digits, radix)`
/// into the width's body, so the crate's text names a method and the fragment that
/// holds the bodies declares none. `core_num_ops` serves the wrapper operators
/// through the `pub use` it carries and the radix bodies through this row.
const SERVES: &[(&str, &[&str])] = &[("core_num_ops", &["from_str_radix"])];

/// The extra names one fragment serves, or nothing when it declares all it offers.
fn serves_of(name: &str) -> &'static [&'static str] {
    SERVES.iter().find(|(fragment, _)| *fragment == name).map(|(_, names)| *names).unwrap_or(&[])
}

/// The demand-only modules a **dependency's** image writes a type of.
///
/// The demand rule reads this crate's own text, and an image is not that text: a
/// carried signature spells the floor's types the way a program writes them, so
/// `proc-macro2`'s `Ident::cmp` answers `core::cmp::Ordering` in a dependent that
/// has never written `cmp` or `Ord` at all. The dependent's surface was spliced
/// without the `cmp` fragment, the reader had no type to bind the signature to,
/// and `Ident::cmp` was withheld from a crate that never calls it. An image is part
/// of this compile — its records are bound and its bodies linked — so a module its
/// carried types name is kept the way a spliced fragment's own text keeps one.
///
/// Only a *type* keeps a module; an item path (`core::mem::swap`) names a module
/// this crate reaches through a call, which the reader refuses by name rather than
/// splices.
pub fn carried_modules(externs: &busty_resolve::Externs) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    let mut note = |path: &str| {
        // Only a `core`/`std` path decides this. A dependency's own module
        // (`dep::fs::Entry`) is a name this build binds through the image, not a
        // fragment, and the two `std` modules whose fragments are not one answer
        // — `alloc` is decided by [`ALLOC_CRATE_WORDS`] and `text` by its own
        // criterion — are left to them.
        let mut segments = path.split("::");
        if !matches!(segments.next(), Some("core" | "std")) {
            return;
        }
        for segment in segments {
            if segment == "iter" {
                if !out.contains(&"iter") {
                    out.push("iter");
                }
                continue;
            }
            if segment == "slice" {
                if !out.contains(&"slice") {
                    out.push("slice");
                }
                continue;
            }
            if segment == "hint" {
                if !out.contains(&"hint") {
                    out.push("hint");
                }
                continue;
            }
            let Some(module) = DEMANDED.iter().find(|module| **module == segment) else { continue };
            if matches!(*module, "text" | "alloc") || out.contains(module) {
                continue;
            }
            out.push(*module);
        }
    };
    for (_, krate) in externs.crates.iter().chain(externs.dependencies.iter()) {
        for path in busty_resolve::carried_paths(krate) {
            note(&path);
        }
    }
    for file in externs.body_files.values() {
        let Ok(bytes) = std::fs::read(file) else { continue };
        let Ok(bodies) = busty_meta::read_bodies(&bytes) else { continue };
        for path in busty_resolve::carried_body_paths(&bodies) {
            note(&path);
        }
    }
    out
}

/// Whether a dependency's image carries a type of the `proc_macro` crate.
///
/// Every `proc-macro2` image does — `Span::unwrap` answers `proc_macro::Span` —
/// and a dependent that writes none of those names still binds a signature that
/// crosses them. The surface is spliced for it as the crate's own text would have
/// spliced it; a reader with no `Span` to answer refused the item, which is a
/// statement about this build for a program rustc compiles.
pub fn carried_proc_macro(externs: &busty_resolve::Externs) -> bool {
    externs
        .crates
        .iter()
        .chain(externs.dependencies.iter())
        .any(|(_, krate)| busty_resolve::carried_paths(krate).iter().any(|path| path.starts_with("proc_macro::")))
}

/// The demandable modules this crate's own text names.
///
/// A module is kept when the crate writes one of the names it declares — `Path`
/// or `PathBuf` keeps `path`, `Command` or `exit` keeps `process`. The match is
/// deliberately eager: a program with a local called `exit` keeps a module it did
/// not need, which costs memory and never costs a resolution. It must be eager in
/// that direction, because the opposite mistake — skipping a module a program
/// names — turns a program that would have compiled into one that cannot resolve.
pub fn demanded_by(words: &std::collections::HashSet<&str>, floor: &str) -> Vec<&'static str> {
    let mut kept: Vec<&'static str> = fragments()
        .iter()
        // Two fragments are not decided by the names their text declares:
        //
        // - `text` holds the module `str`, and every crate writes `&str`, so a word
        //   scan would keep it always. Its criterion is a crate's own names
        //   ([`names_text`]), and `splice` carries that answer in.
        // - `alloc` declares modules whose *names* (`alloc`, `borrow`, `string`) are
        //   words a program writes for other reasons — `std::string::String` makes
        //   every such crate "demand" it by declaration — so it is decided by its own
        //   list below, the same list the floor's assembly reads. The two answers have
        //   to be one answer: a prelude that re-exports `crate::__busty_alloc_crate`
        //   for a crate whose floor elided it is an import no program wrote.
        .filter(|(name, body)| {
            !name.is_empty()
                && *name != "text"
                && *name != "alloc"
                && (body.with(|text| declared_names(text).iter().any(|declared| words.contains(declared)))
                    || serves_of(name).iter().any(|served| words.contains(served)))
        })
        .map(|(name, _)| *name)
        .collect();
    // `alloc` is not decided by the names its text *declares* alone: a call
    // `s.to_owned()` names no declaration at all, and the impl that answers it is
    // in this fragment. Its own list carries both halves — see
    // [`ALLOC_CRATE_WORDS`] — and this is the same test the floor's assembly makes.
    if !kept.contains(&"alloc") && ALLOC_CRATE_WORDS.iter().any(|name| words.contains(name)) {
        kept.push("alloc");
    }
    match alloc_crate_forced() {
        Some(true) if !kept.contains(&"alloc") => kept.push("alloc"),
        Some(false) => kept.retain(|name| *name != "alloc"),
        _ => {}
    }
    // A fragment that will be spliced keeps the modules its own text names. The
    // floor re-exports `crate::std::sync::atomic::{..}` and names
    // `crate::std::io::Utf8Error`, so a program that keeps the floor keeps both —
    // and that is the point: the rule is what a kept text names, not a list of
    // exemptions somebody maintained once. One pass suffices because the fragments
    // are one layer deep, but it runs to a fixed point so a future nesting cannot
    // silently stop short.
    for module in DEMANDED {
        if !kept.contains(&module) && names_module(floor, module) {
            kept.push(module);
        }
    }
    // The three small `core` modules have no text of their own in the fragments —
    // it lives in `pipeline`'s floor — so the names that keep them are read from
    // that text, and a kept fragment that names one (`ffi`'s `OsString::cmp`
    // answers `core::cmp::Ordering`) keeps it the same way.
    for (module, body) in small_module_items() {
        if kept.contains(&module) {
            continue;
        }
        let written = declared_names(body).iter().any(|declared| words.contains(declared));
        let named = fragments()
            .iter()
            .filter(|(name, _)| name.is_empty() || kept.contains(name))
            .any(|(_, body)| body.with(|text| names_module(text, module)));
        if written || named {
            kept.push(module);
        }
    }
    // `#[derive(Ord)]`/`#[derive(PartialOrd)]` synthesises a `cmp` whose return
    // type the checker reads as `Ordering` in the crate's scope, and the crate
    // never spells that name: `compiler/corpus`'s `p54_str_order` refused with
    // `E0425: cannot find type Ordering` until this row existed.
    //
    // `partial_cmp` is the third spelling with the same need and the one that is
    // not caught by the module's own name: the crate writes a method whose answer
    // is an `Option<Ordering>`, so `core::cmp` has to be spliced for a program that
    // names no `Ord`, no `PartialOrd` and no `cmp` at all. Without this row every
    // `partial_cmp` — on a float, on a slice, on a `&str` — reached the checker with
    // no `core::cmp` in the prelude and read as a method the type does not have.
    if !kept.contains(&"cmp")
        && (words.contains("Ord")
            || words.contains("PartialOrd")
            || words.contains("partial_cmp")
            || words.contains("TypeId")
            || words.contains("type_id"))
    {
        kept.push("cmp");
    }
    loop {
        let mut grew = false;
        for (name, body) in fragments() {
            if !(name.is_empty() || kept.contains(name)) {
                continue;
            }
            body.with(|text| {
                for (other, _) in fragments() {
                    if other.is_empty() || kept.contains(other) || !names_module(text, other) {
                        continue;
                    }
                    kept.push(other);
                    grew = true;
                }
            });
        }
        if !grew {
            return kept;
        }
    }
}

/// The demand-only modules this crate's splice left out, each with the fragment
/// that declares it.
///
/// A module here has text in this build and none in the crate, which is the state
/// the resolver has to answer differently from a name no fragment declares at all:
/// see [`busty_resolve::Resolution::mark_unspliced`]. The module's own name is
/// scanned from the fragment's text rather than written down, the way
/// [`declared_names`] reads the types a fragment offers — a fragment that declares
/// its module under another name is not a second list to keep in step.
pub fn omitted(demanded: &[&str]) -> Vec<(String, &'static str)> {
    let mut out: Vec<(String, &'static str)> = Vec::new();
    for (name, body) in fragments() {
        if name.is_empty() || demanded.contains(name) {
            continue;
        }
        body.with(|text| {
            for module in declared_modules(text) {
                out.push((module.to_owned(), name));
            }
        });
    }
    out
}

/// The modules a fragment's text declares, one per `pub mod` at the fragment's own
/// depth — or, for a fragment that is a path re-export rather than a declaration,
/// the last segment of the path it re-exports.
///
/// *Every* module, not the first one: the `alloc` fragment declares `std::alloc`,
/// `std::borrow` and `std::string` together with the alloc crate's own module, and a
/// marker that named only `alloc` left the other two looking like modules this build
/// never declared — `use std::borrow::Cow;` came back as `E0432` instead of the
/// shipped-module refusal that says the surface is missing. Depth is what tells a
/// fragment's own modules from the ones nested inside them (`std::alloc`'s inner
/// `borrow` is part of `alloc`, not a sibling).
///
/// The `pub use crate::core::X` arm is for the re-export fragments (`core::ptr`,
/// `mem`, `cmp`, `ops`): a re-exported module whose fragment is elided leaves a node
/// the resolver has to answer as "the surface does not carry it", and without the row
/// the resolver instead reported a missing item for every crate.
fn declared_modules<'a>(body: &'a str) -> Vec<&'a str> {
    let name_of = |rest: &'a str| {
        let len = rest.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(rest.len());
        (len > 0).then(|| &rest[..len])
    };
    // Two shapes a crate cannot path to: a path re-export (`core::ptr` is
    // `pub use crate::core::ptr`) and a private module that carries an impl set
    // (`mod core_num_ops`). A fragment that opens with one of those is that module
    // and nothing else, whichever order the rest of its text is in.
    let mut declared: Vec<(usize, &'a str)> = Vec::new();
    for line in body.lines() {
        let trimmed = line.trim_start_matches(' ');
        if let Some(rest) = trimmed.strip_prefix("pub mod ") {
            if let Some(name) = name_of(rest) {
                declared.push((line.len() - trimmed.len(), name));
                continue;
            }
        }
        if declared.is_empty() {
            // `mod ` before `pub use`: an impl-set fragment opens `mod X {` and then
            // re-exports inside it, and it is `X` the resolver knows.
            if let Some(rest) = trimmed.strip_prefix("mod ").or_else(|| trimmed.strip_prefix("pub use crate::core::")) {
                if let Some(name) = name_of(rest) {
                    return vec![name];
                }
            }
        }
    }
    // The fragment's own modules are the shallowest ones it writes: a fragment
    // spliced inside `std` writes them at four spaces and `time` — a root module —
    // at none, while `sync`'s `atomic` and `collections`' two maps are a level
    // deeper and belong to their parents.
    match declared.iter().map(|(indent, _)| *indent).min() {
        Some(shallowest) => {
            declared.into_iter().filter(|(indent, _)| *indent == shallowest).map(|(_, name)| name).collect()
        }
        None => Vec::new(),
    }
}

/// Whether this text names `module` by a qualified path: `crate::std::io::Error`,
/// `std::sync::Once`, `path::Path`.
///
/// The path is read out of the text's code, not its prose. A comment that explains
/// a divergence by spelling the path it is about — ``// `std::process::exit` is
/// this build's `__busty_exit` `` — names nothing a compile has to resolve, and
/// counting it as a reference kept `process` (and, through the import that
/// `process` itself writes, `ffi`) spliced into every crate whose floor mentioned
/// them in a sentence: 551 lines of surface that a `fn main()` paid for on every
/// compile because a doc comment talked about them.
fn names_module(body: &str, module: &str) -> bool {
    body.lines().any(|line| line_names_module(line, module))
}

/// Whether one line's code names `module`, skipping comments and the inside of a
/// literal: neither is something a compile resolves.
fn line_names_module(line: &str, module: &str) -> bool {
    walk_code(line, |word, between, after| word == module && between && after)
}

/// Which of the `alloc` crate's re-exported modules this crate names something from.
///
/// `alloc::sync`, `alloc::collections` and `alloc::ffi` are each a `pub use` of the
/// `std` module's own items and nothing else, so each re-export and the `std`
/// fragment it names have to be spliced together or neither: a `pub use` of a module
/// the demand rule elided is an import no program wrote, and resolution refuses it.
/// The names scanned are the ones those re-exports list, which are also the names the
/// `std` fragments are kept by — a crate that writes `use alloc::sync::Arc;` names
/// `Arc`, and `Arc` is what keeps `std::sync`.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct AllocModules {
    pub sync: bool,
    pub collections: bool,
    pub ffi: bool,
}

pub fn alloc_modules<'a>(texts: impl Iterator<Item = &'a str>) -> AllocModules {
    let mut words: std::collections::HashSet<&'a str> = std::collections::HashSet::new();
    for text in texts {
        collect_words(text, &mut words);
    }
    let any = |names: &[&str]| names.iter().any(|name| words.contains(name));
    AllocModules {
        sync: any(&["Arc"]),
        // The four tables, and the two names that reach them as modules: a crate
        // that writes `use alloc::collections::btree_map;` and no table name is
        // still asking for the module, and serde_json's `map.rs:29` imports both
        // the module and the table. A miss here refuses the import with "`alloc`
        // ships as a module and its items are not built yet", which names the
        // wrong module and hides that the mirror was simply not spliced.
        collections: any(&["BTreeMap", "BTreeSet", "LinkedList", "VecDeque", "BinaryHeap", "collections", "btree_map", "btree_set"]),
        ffi: any(&["CString"]),
    }
}

/// Whether the crate reaches the `alloc` crate's surface: `Layout` and
/// `alloc::alloc`'s functions, `Cow`, `ToOwned`, `Borrow`, `ToString`, and the
/// methods that surface's own impls answer.
///
/// The names are read from the crate's words the way [`names_rc`] reads `Rc`, and
/// they include the *method* names (`to_owned`, `to_string`, `borrow`) as well as
/// the declared ones: a program that writes `s.to_owned()` never says `ToOwned`,
/// and a rule that only matched declared names would elide the impl that answers
/// the call — a refusal invented by a memory optimisation. The match is eager in
/// that direction on purpose: keeping the fragment for a crate that happens to hold
/// a local called `borrow` costs text, and dropping it for one that calls
/// `to_owned` costs correctness.
pub fn names_alloc_crate<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    let mut words: std::collections::HashSet<&'a str> = std::collections::HashSet::new();
    for text in texts {
        collect_words(text, &mut words);
    }
    ALLOC_CRATE_WORDS.iter().any(|name| words.contains(name))
}

/// The instrument's switch for the `alloc` crate's surface: `BUSTY_ALLOC_CRATE=on`
/// or `=off` forces the fragment in or out, and every reader of the demand answer
/// asks here so one binary can measure both arms of one fragment.
///
/// It is read in exactly two places — the floor's assembly and [`demanded_by`] —
/// because the floor's `alloc::borrow`, `alloc::alloc` and the prelude's
/// `std::alloc`/`std::borrow`/`std::string` re-exports are one decision: forcing
/// the floor on and leaving the re-export out dangles an import, which is a text
/// no program wrote.
pub fn alloc_crate_forced() -> Option<bool> {
    match std::env::var("BUSTY_ALLOC_CRATE").ok().as_deref() {
        Some("on") => Some(true),
        Some("off") => Some(false),
        _ => None,
    }
}

/// The identifiers that keep the `alloc` crate's surface: the names its text
/// declares and the methods its impls answer. `to_string_lossy` is the second of
/// those that build a `Cow` a crate never spells by name — `OsString`/`Path` answer
/// it, and the value it hands back is this surface's `Cow`. One list, read by both the floor's
/// assembly ([`names_alloc_crate`], over the crate's texts) and the fragment's
/// demand ([`demanded_by`], over the same words), so the two can never disagree
/// about whether a crate reaches it.
pub const ALLOC_CRATE_WORDS: &[&str] = &[
    "Layout",
    "Cow",
    "ToOwned",
    "ToString",
    "Borrow",
    "to_owned",
    "to_string",
    "to_string_lossy",
    "from_utf8_lossy",
    "borrow",
    "from_size_align_unchecked",
    "handle_alloc_error",
    "alloc",
    "format",
];

/// Whether the crate reaches `Rc` or `Weak` by any spelling. One scan answers for
/// both halves of the `std::rc` surface: the `"rc"` fragment and the floor's
/// `alloc::rc` re-export that names it, which must be spliced together or not at
/// all — see `core_prelude`.
///
/// The caller hands in the crate's own files, by text: the scan is of what the
/// program wrote, not of every file the source map holds. A file's *name* is not a
/// crate, and the stdin root is named `<stdin>`, so a scan that skipped names
/// starting with `<` read nothing at all for a crate piped in on standard input.
/// The three small `core` modules the floor used to splice into every parse:
/// `core::{mem, cmp, ops}`. Together they are 12.7 kB, and a `fn main()` names
/// none of them.
///
/// A module is kept when the crate writes one of the names its text declares
/// (`size_of`, `Ordering`, `Range`) — the rule [`demanded_by`] applies to the `std`
/// fragments — plus two things no crate text can say: `#[derive(Ord)]` writes a
/// `cmp` that answers `Ordering`, and a test build wraps the crate in this
/// compiler's harness. The `std` facade's re-exports of these modules are fragments
/// keyed by the same names, so the module and the re-export are one decision.
#[derive(Clone, Copy, Debug, Default)]
pub struct SmallModules {
    pub mem: bool,
    pub cmp: bool,
    pub ops: bool,
}

/// The names that keep each module, read from `pipeline`'s copy of it.
fn small_module_items() -> [(&'static str, &'static str); 3] {
    [
        ("mem", crate::pipeline::CORE_MEM()),
        ("cmp", crate::pipeline::CORE_CMP()),
        ("ops", crate::pipeline::CORE_OPS()),
    ]
}

/// Whether any of these texts writes a range (`..`): a `for` loop over a range
/// *value* reaches `impl IntoIterator for Range<T>`, which lives in `core::ops`,
/// and `0..4` spells no identifier for a word scan to see. Read from the text
/// rather than the word set, and eager — a `..` in a comment keeps a module the
/// crate may not need, which costs peak and never a resolution.
pub fn names_range_syntax<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    texts.into_iter().any(|text| text.contains(".."))
}

/// Whether the crate names `Box`: the one shape a bound on a boxed type can be
/// about. The box is a builtin type of this compiler rather than a floor
/// declaration, so its impl rows are spliced by this scan rather than by a
/// module a crate imports — and `hello`, which names no box, pays for none of
/// them.
pub fn names_boxed<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    let mut words: std::collections::HashSet<&'a str> = std::collections::HashSet::new();
    for text in texts {
        collect_words(text, &mut words);
    }
    words.contains("Box")
}

/// Whether the crate names one of `core::fmt`'s radix traits. Nothing reaches
/// those rows from a format string — `{:x}` of an integer is a leaf that prints
/// the digits itself — so the crate's own words are the whole of the demand, and
/// a program that only formats integers keeps none of the twelve widths' rows.
pub fn names_radix<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    const WORDS: &[&str] = &["Octal", "LowerHex", "UpperHex", "Binary"];
    let mut words: std::collections::HashSet<&'a str> = std::collections::HashSet::new();
    for text in texts {
        collect_words(text, &mut words);
    }
    WORDS.iter().any(|name| words.contains(name))
}

pub fn names_rc<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    let mut words: std::collections::HashSet<&'a str> = std::collections::HashSet::new();
    for text in texts {
        collect_words(text, &mut words);
    }
    words.contains("Rc") || words.contains("Weak")
}

/// The names a region of the floor declares for a *caller* to write: the trait an
/// `impl` row is for and the methods it defines.
///
/// `declared_names` reads `pub` items, which is what a fragment of types and
/// traits offers; a block of `impl Clone for i8 { fn clone(..) }` declares no
/// `pub` name and is still reached by name — `x.clone()`, `u8::default()`,
/// `#[derive(Clone)]`. Read out of the text rather than listed, so a row added to
/// the block is a key the same day it is added.
pub fn declared_row_names(body: &'static str) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for line in body.lines() {
        let line = line.trim_start();
        if let Some(rest) = line.strip_prefix("impl ") {
            // `impl Trait for Type` names the trait; `impl Type { .. }` names the
            // type. Either way the first word is what a caller writes — and the
            // header ends at ` for ` or the body's `{`, so a path *inside* the body
            // (`String::new()`, `hash::Hasher`) cannot answer for it.
            let header = rest.split(" for ").next().unwrap_or(rest);
            let header = header.split('{').next().unwrap_or(header);
            let rest = header.trim().trim_start_matches("crate::");
            let rest = rest.rsplit("::").next().unwrap_or(rest);
            let len = rest.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(rest.len());
            if len > 0 && !out.contains(&&rest[..len]) {
                out.push(&rest[..len]);
            }
        }
        let before = line.split("fn ").nth(1);
        if let Some(rest) = before {
            let len = rest.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(rest.len());
            if len > 0 && !out.contains(&&rest[..len]) {
                out.push(&rest[..len]);
            }
        }
    }
    out
}

/// Whether a floor text that was built reaches a name the scalar rows define.
///
/// The text arrives already stripped of comment lines, so what is scanned is exactly
/// what a crate parses: a doc comment that mentions `u8::default()` ships nowhere and
/// imposes nothing.
pub fn floor_text_reaches_scalar_rows(text: &str) -> bool {
    floor_body_reaches_scalar_rows(text)
}

/// Whether a spliced `std` fragment reaches a name the scalar rows define.
///
/// The floor is not the only text a body lives in: `Cell::take` is in the `cell`
/// fragment, and a crate that names `Cell` splices that fragment's bodies whether
/// or not it ever writes `default`. Closing the demand set over the floor alone
/// leaves exactly this hole, so the closure reads both sets.
pub fn fragment_bodies_reach_scalar_rows(demanded: &[&'static str]) -> bool {
    fragments()
        .iter()
        .filter(|(name, _)| name.is_empty() || demanded.contains(name))
        .any(|(_, body)| body.with(floor_body_reaches_scalar_rows))
}

/// Whether the crate writes any of `keys`, by the same word scan the other `core`
/// flags use: a name is demanded by the crate that spells it.
pub fn names_words<'a>(texts: impl Iterator<Item = &'a str>, keys: &'static [&'static str]) -> bool {
    let mut words: std::collections::HashSet<&'a str> = std::collections::HashSet::new();
    for text in texts {
        collect_words(text, &mut words);
    }
    keys.iter().any(|key| words.contains(key))
}

/// Whether one spliced floor body reaches a name the scalar `Clone`/`Default`/`Hash`
/// rows define.
///
/// The floor's own bodies are written in this build's Rust and call these rows:
/// `Cell::take` is `self.replace(T::default())`. A crate that never writes
/// `default` still type-checks that body when it calls `take`, so the demand for the
/// rows has to flow from the *spliced text*, not only from the crate's words.
pub fn floor_body_reaches_scalar_rows(body: &str) -> bool {
    let keys = declared_row_names(crate::pipeline::CORE_SCALAR_ROWS());
    if keys.is_empty() {
        return false;
    }
    // A *call* on a primitive or a type parameter is what reaches a scalar row:
    // `T::default()`, `u8::default()`, `self.start.clone()` where the field is `T`.
    // A declaration (`fn clone(&self)`, `pub mod hash`) and a trait-method call on a
    // named receiver (`self.as_str().hash(state)`) do not, and treating them as
    // demands is what made this closure cost every crate the rows back.
    let mut hit = false;
    for_each_kept_line(body, |line| {
        if hit {
            return;
        }
        let trimmed = line.trim_start();
        if trimmed.starts_with("mod ") || trimmed.starts_with("pub mod ") || trimmed.starts_with("impl ") {
            return;
        }
        // A `fn` line names its own method; the *body* after the parameter list is
        // what can call a row, and a one-line body has to be read too.
        let mut scan = line;
        if let Some(rest) = trimmed.strip_prefix("pub fn ").or_else(|| trimmed.strip_prefix("fn ")) {
            scan = match rest.find(')') {
                Some(close) => &rest[close..],
                None => "",
            };
        }
        hit = keys.iter().any(|key| calls_a_scalar(scan, key));
    });
    hit
}

/// Whether `line` calls `key` on a primitive type or a type parameter.
fn calls_a_scalar(line: &str, key: &str) -> bool {
    const PRIMITIVES: [&str; 17] = [
        "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize", "bool",
        "char", "f32", "f64", "String",
    ];
    let mut from = 0;
    while let Some(at) = line[from..].find(key) {
        let i = from + at;
        from = i + key.len();
        let after = line[i + key.len()..].trim_start();
        if !after.starts_with('(') && !after.starts_with("::") {
            continue;
        }
        let before = line[..i].trim_end();
        // `T::default()`, `u8::default()`: a path whose last segment is the key.
        if let Some(receiver) = before.strip_suffix("::") {
            let name = receiver
                .rsplit(|c: char| !(c.is_alphanumeric() || c == '_'))
                .next()
                .unwrap_or("");
            let type_like = name.len() == 1 && name.chars().next().is_some_and(|c| c.is_ascii_uppercase());
            if type_like || PRIMITIVES.contains(&name) {
                return true;
            }
            continue;
        }
        // `self.start.clone()`: a method call whose receiver is a field, so the
        // question is the field's type — only a primitive field name can be read
        // from the text, and a `T` field is caught by the `T::` form above when the
        // body is written that way.
        if before.ends_with('.') {
            let receiver = before.trim_end_matches('.').trim_end();
            let field = receiver.rsplit('.').next().unwrap_or("");
            if PRIMITIVES.contains(&field) {
                return true;
            }
        }
    }
    false
}

/// Whether the crate writes a name the scalar rows answer.
///
/// The rows are 70 lines of `impl Clone`/`Default`/`Hash` over the primitives, and
/// a crate that writes none of the names they define — `hello` is one — has no
/// call they could answer. Eager in the safe direction: a crate with a local
/// called `hash` keeps them, which costs memory and never costs a resolution.
pub fn names_scalar_rows<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    let keys = declared_row_names(crate::pipeline::CORE_SCALAR_ROWS());
    let mut words: std::collections::HashSet<&'a str> = std::collections::HashSet::new();
    for text in texts {
        collect_words(text, &mut words);
    }
    // A spliced *fragment* can carry a body that calls a row this scan cannot see,
    // because the call is in text the crate never wrote: `Cell::take` is
    // `self.replace(T::default())`. That is a closure over what is spliced, not a
    // word this list can hold — it lives in `fragment_bodies_reach_scalar_rows`, and
    // naming `Cell` here was the special case it replaced.
    // `to_owned` is `ToOwned`'s blanket impl, whose own bound asks `Clone` of the
    // instantiation: a crate that writes the call and no `Clone` reaches the rows
    // through that bound, so the word keeps them even though the rows declare no
    // `to_owned`. `clone_into` is the same impl's second member.
    keys.iter().any(|key| words.contains(key)) || words.contains("to_owned") || words.contains("clone_into")
}

/// Whether the crate reaches the atomics, by any spelling: an `Atomic*` type, the
/// module words, or the mention alone.
///
/// `core::sync::atomic` is the floor's own re-export of `std::sync::atomic`, and an
/// always-spliced floor may not name a module the demand rule can elide — the same
/// rule `alloc::rc` follows (see [`core_prelude`]). So the re-export and the `sync`
/// fragment are one decision taken by this scan: a crate that names no atomic pays
/// for neither, and a `fn main()` stops carrying 963 lines of atomics, `Mutex`,
/// `RwLock` and their kernel stubs into every compile.
pub fn names_atomic<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    let mut words: std::collections::HashSet<&'a str> = std::collections::HashSet::new();
    for text in texts {
        collect_words(text, &mut words);
    }
    atomic_names().iter().any(|name| words.contains(name.as_str())) || words.contains("atomic") || words.contains("sync")
}

/// The names the atomics answer to: every `Atomic*` type the `sync` fragment
/// declares, read out of the text it describes so a width added there is demanded
/// without a second list to keep in step. `Ordering` is not one of them:
/// `std::cmp::Ordering` is a different type with the same name, and a crate that
/// writes that one alone needs no atomic.
fn atomic_names() -> Vec<String> {
    fragments()
        .iter()
        .filter(|(module, _)| *module == "sync")
        .flat_map(|(_, body)| body.with(|text| declared_names(text).into_iter().map(str::to_owned).collect::<Vec<_>>()))
        .filter(|name| name.starts_with("Atomic"))
        .collect()
}

/// Whether the crate reaches `core::arch` / `std::arch`, by any spelling.
///
/// The vector types and the `_mm_` intrinsics are the only names the module offers,
/// and a crate reaches them through the `arch` path — `use core::arch::x86_64::__m128i;`,
/// `__m128` in a signature, `_mm_add_epi16` in a body. The words are read rather than
/// a list kept: a name this build adds under `arch` is prefixed `__m` or `_mm_`, and
/// the module word covers the import that names none of them.
pub fn names_arch<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    let mut words: std::collections::HashSet<&'a str> = std::collections::HashSet::new();
    for text in texts {
        collect_words(text, &mut words);
    }
    words.iter().any(|word| {
        *word == "arch"
            || (*word).starts_with("__m") && word.len() > 3
            || (*word).starts_with("_mm_")
            // `is_x86_feature_detected!`'s leaf is declared under
            // `core::arch::x86_64` and nowhere else, so a crate whose only reach
            // into the module is the macro keeps it — the item it expands to is a
            // name the crate never writes, and leaving the module out would refuse
            // the expansion at a name the program did not spell.
            || *word == "is_x86_feature_detected"
    })
}

/// Whether the crate reaches `core::ptr`: the non-null wrapper and the module's free
/// functions, `std::ptr`'s re-export of it, and the `addr_of!`/`addr_of_mut!` folds.
///
/// The words are the module and the one type it declares. Everything else in the
/// module answers to a name a crate reaches only through those: `ptr::read(…)` and
/// `use core::ptr;` write `ptr`, and `NonNull::from(…)` writes `NonNull`. A raw
/// pointer's own methods — `add`, `offset`, `is_null`, `addr`, `cast_const`,
/// `read`, `write` — are the checker's arms and need no floor text, so a crate that
/// writes one and never names `ptr` or `NonNull` keeps nothing, which is the point.
/// The macro's path writes `ptr` too (`ptr::addr_of!`), so a crate whose only use is
/// the fold keeps the module as well — over-keeping by a compile's parse and never
/// under-keeping a name resolution.
pub fn names_ptr<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    let mut words: std::collections::HashSet<&'a str> = std::collections::HashSet::new();
    for text in texts {
        collect_words(text, &mut words);
    }
    words.contains("ptr") || words.contains("NonNull")
}

/// Whether the crate reaches the case-mapping table: `char::to_uppercase`,
/// `char::to_lowercase`, or the `CaseMap` value they answer.
///
/// Nothing else in `core::char` reads it, and `to_uppercase`/`to_lowercase` are the
/// words a crate has to write to reach it — a `.to_uppercase()` call, a `CaseMap` in
/// a signature, or a `char::to_lowercase` path. The 103-scalar table is 273 lines
/// that every crate parsed before this.
pub fn names_casemap<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    let mut words: std::collections::HashSet<&'a str> = std::collections::HashSet::new();
    for text in texts {
        collect_words(text, &mut words);
    }
    words.contains("to_uppercase") || words.contains("to_lowercase") || words.contains("CaseMap")
}

/// The names the concrete hashers answer to: the types `core::hash` declares, and
/// the `DefaultHasher` alias the `collections` surface re-exports.
const HASHER_WORDS: [&str; 5] = ["Fnv", "SipHasher13", "RandomState", "DefaultHasher", "BuildHasher"];

/// Whether the crate reaches the hashers `core::hash` carries — `SipHasher13`,
/// `Fnv`, their `BuildHasher`s, `RandomState` and the `DefaultHasher` alias.
///
/// The `Hasher` and `Hash` traits stay in the floor whatever this answers: a
/// derived `Hash` writes `Hash` in its `impl` header, and a crate's own `Hasher`
/// impl names the trait. What is spliced away is the sink, which a crate that never
/// hashes pays for on every compile.
///
/// The `collections` surface is a second way to reach it: `HashMap<K, V, S =
/// crate::core::hash::RandomState>` and `HashSet` declare that default, and
/// `collections::hash_map` re-exports `DefaultHasher` and `RandomState` outright, so
/// a crate whose words keep that fragment cannot be spliced without the hashers
/// even when it names none of them. A fragment is kept by a name it declares
/// ([`demanded_by`]), so the words that fragment declares decide this half too,
/// rather than a list of table names somebody maintains.
pub fn names_hasher<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    let mut words: std::collections::HashSet<&'a str> = std::collections::HashSet::new();
    for text in texts {
        collect_words(text, &mut words);
    }
    HASHER_WORDS.iter().any(|name| words.contains(name))
        || fragments()
            .iter()
            .filter(|(module, _)| *module == "collections")
            .any(|(_, body)| body.with(|text| declared_names(text).iter().any(|name| words.contains(name))))
}

/// Whether the crate reaches `core::fmt`'s `Debug` builders and `Formatter::pad`.
///
/// The builders are reached from a body, not from a name a program spells: a
/// `#[derive(Debug)]` expands to `f.debug_struct("S").field("a", &self.a).finish()`
/// — text this compiler writes into a body the crate never wrote — so a demand keyed
/// on `debug_struct` alone would leave every deriving crate without the sink its
/// generated body calls, and only a corpus case that derives would say so. The key
/// is therefore the trait such a body implements (`Debug`), the attribute that makes
/// the compiler write one (`derive`), and the names a hand-written body writes: the
/// methods (`pad`, `debug_struct`, `debug_tuple`, `debug_list`) and the builder
/// types those methods answer (`DebugStruct`, `DebugTuple`, `DebugList`), which a
/// body names when it holds one in a `let`.
///
/// The match is eager in the direction [`demanded_by`] is eager: a crate that names
/// `Debug` keeps the whole block whether or not its bodies use a builder, which
/// costs bytes and never a resolution.
///
/// The words are read out of the crate's **code** rather than its prose, #683's
/// rule: a comment that explains a divergence by naming `Debug`, and a corpus
/// case's doc header, are not references — reading them as one kept the builder
/// text in every compile that mentioned the trait in a sentence.
pub fn names_debug<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    const WORDS: &[&str] =
        &["Debug", "derive", "pad", "debug_struct", "debug_tuple", "debug_list", "DebugStruct", "DebugTuple", "DebugList"];
    texts.into_iter().any(|text| WORDS.iter().any(|word| code_names(text, word)))
}

/// Whether the crate's code names `Display`, which is what reaches the scalar
/// `Display` impls.
///
/// Nothing else does: `{}` of a number is a leaf that writes its own digits, so the
/// rows exist for a body that *forwards* — `impl Display for ItsType` whose `fmt`
/// hands the formatter one of its fields — and a crate with no such impl never
/// names the trait. The scan reads the crate's **code**, not its prose, by the same
/// rule [`names_debug`] does.
pub fn names_display<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    texts.into_iter().any(|text| code_names(text, "Display"))
}

/// Whether one text's *code* names `word` as a whole identifier, skipping comments
/// and the inside of a literal — neither is something a compile resolves. A `'` that
/// opens a lifetime is not a character literal, so the code after it is still read; a
/// block comment runs to its closing `*/` and a `//` comment to the end of its line.
fn code_names(text: &str, word: &str) -> bool {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'/' && bytes.get(index + 1) == Some(&b'/') {
            match text[index..].find('\n') {
                Some(at) => {
                    index += at;
                    continue;
                }
                None => return false,
            }
        }
        if byte == b'/' && bytes.get(index + 1) == Some(&b'*') {
            match text[index + 2..].find("*/") {
                Some(at) => {
                    index += 2 + at + 2;
                    continue;
                }
                None => return false,
            }
        }
        let lifetime = byte == b'\''
            && bytes.get(index + 1).is_some_and(|next| next.is_ascii_alphanumeric() || *next == b'_')
            && bytes.get(index + 2) != Some(&b'\'');
        if byte == b'"' || (byte == b'\'' && !lifetime) {
            let quote = byte;
            index += 1;
            while index < bytes.len() {
                if bytes[index] == b'\\' {
                    index += 2;
                    continue;
                }
                if bytes[index] == quote || (quote == b'"' && bytes[index] == b'\n') {
                    break;
                }
                index += 1;
            }
            index += 1;
            continue;
        }
        if byte.is_ascii_alphanumeric() || byte == b'_' {
            let start = index;
            while index < bytes.len() && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_') {
                index += 1;
            }
            if &text[start..index] == word {
                return true;
            }
            continue;
        }
        index += 1;
    }
    false
}

/// Whether the crate names `core::iter::ExactSizeIterator`.
///
/// The trait is one declaration in the floor's `core::iter`, and a crate that
/// never writes its name parses nothing of it: always-spliced, the pair cost
/// `hello` +38 kB of page peak over 40 paired reps (8/40 negative), which is a
/// large share of the row's margin. The wall it closes is real — `anyhow`
/// implements it — so the trait is spliced for a crate that names it rather than
/// dropped.
pub fn names_exact_size<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    texts.into_iter().any(|text| code_names(text, "ExactSizeIterator"))
}

/// Whether the crate writes one of the adaptors it may name as a *type*: `Map`,
/// `Cloned`, `Copied`, `Flatten` or `Peekable`.
///
/// A crate reaches one by importing it (`use std::iter::{Cloned, Copied, Flatten,
/// Map};`) or by spelling the path, and both write the whole word — which is the
/// test, so a crate that names none of them parses none of the declarations. A
/// crate's own `Map` splices text it does not read, which costs a parse and never
/// a meaning.
pub fn names_iter_adaptors<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    texts.into_iter().any(|text| {
        code_names(text, "Map")
            || code_names(text, "Cloned")
            || code_names(text, "Copied")
            || code_names(text, "Flatten")
            || code_names(text, "Peekable")
            || code_names(text, "Empty")
            || code_names(text, "empty")
            || code_names(text, "Filter")
    })
}

/// Whether the crate reaches one of the twelve `core` modules that hold a
/// primitive's own `MIN` and `MAX` — `core::u32`, `std::u8`, and so on.
///
/// The test is the path, not the type's name: every crate writes `u32` in a type
/// and resolves nothing in the module when it does, so a word scan would splice
/// twenty-four constants into nearly every compile. A crate reaches the *module*
/// by writing `core::u32` or `std::u32` — memchr 2.8.3 writes `core::u32::MAX` —
/// and it is the two-segment prefix that keeps the block, exactly as `Iter` and
/// `from_raw_parts` keep their modules.
///
/// The scan is on the text rather than on words, so a comment that mentions the
/// path keeps a block the crate does not use: eager in the direction that costs
/// memory rather than resolution. A crate that writes the module only through a
/// glob import (`use core::{u8, u16};`) is not seen, and gets the refusal it got
/// before the block existed — `usize` and `isize` are the two exceptions, whose
/// modules the floor always carries.
pub fn names_primitive_modules<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    const TYPES: &[&str] =
        &["u8", "u16", "u32", "u64", "u128", "i8", "i16", "i32", "i64", "i128", "f32", "f64"];
    texts.into_iter().any(|text| {
        TYPES.iter().any(|ty| {
            text.contains(&format!("core::{ty}")) || text.contains(&format!("std::{ty}"))
        })
    })
}

/// Whether the crate names `core::slice::Iter`, the borrowed walk of a slice.
///
/// A crate has to spell the type to reach it — `proc-macro2` writes it as the
/// answer of `RcVec::iter`, syn as `Punctuated`'s — and the whole word is the
/// test, so `IntoIter` and `ExactSizeIterator` do not keep a module that declares
/// neither. A crate that never writes it parses nothing of the module.
pub fn names_slice_iter<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    texts.into_iter().any(|text| {
        code_names(text, "Iter") || code_names(text, "IterMut") || text.contains("&[")
    })
}

/// Whether the crate writes `Any`, the trait `core::any` is named for.
///
/// A program reaches it by importing the name — `use std::any::Any;` — because a
/// trait's methods are candidates only where the trait is in scope, so the import
/// is written by every crate that can call one. `type_id` is in the test too: a
/// crate that spells the method and reaches the trait through a bound it took from
/// somewhere else still asks the module for its row.
pub fn names_any<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    texts.into_iter().any(|text| code_names(text, "Any") || code_names(text, "type_id"))
}

/// Whether the crate writes `from_raw_parts`, the one item in `core::slice` this
/// build lowers rather than declares in source.
///
/// The name is not one rustc gives any other item, so the whole-word test is the
/// crate's own mention of it: a program that builds a slice from a buffer writes
/// the path or the bare name, and a crate that writes neither resolves nothing in
/// the module. It sits in the same module `Iter` opens, so a crate that asks for
/// both parses one module and not two.
pub fn names_slice_parts<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    texts.into_iter().any(|text| code_names(text, "from_raw_parts"))
}

/// Whether the crate names one of `char`'s width or digit answers.
///
/// The three names are what a caller writes — `c.len_utf8()`, `ch.len_utf16()`,
/// `d.to_digit(16)` — and a crate that writes none of them resolves nothing in
/// the module, so the floor does not carry them.
pub fn names_char_predicates<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    const WORDS: &[&str] = &[
        "len_utf8",
        "len_utf16",
        "to_digit",
        // The class predicates, because a crate that names one — by call or as a
        // value — is the demand for the fragment that declares it.
        "is_whitespace",
        "is_control",
        "is_alphanumeric",
        "is_lowercase",
        "is_uppercase",
        "is_ascii_digit",
        "is_ascii_alphabetic",
        "is_ascii_alphanumeric",
        "is_ascii_lowercase",
        "is_ascii_uppercase",
        "is_ascii_whitespace",
        "is_ascii_control",
        "is_ascii_punctuation",
        "is_ascii_hexdigit",
        "is_ascii_graphic",
    ];
    texts.into_iter().any(|text| WORDS.iter().any(|word| code_names(text, word)))
}

/// Whether the crate names `alloc::vec::IntoIter`, the owned walk of a vector.
///
/// The name is rustc's type, declared in the demand-only `alloc::vec` module, so a
/// crate that never writes it keeps the empty module `use alloc::vec::Vec;` still
/// needs and nothing else.
pub fn names_vec_into_iter<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    texts.into_iter().any(|text| code_names(text, "IntoIter"))
}


/// Whether the crate names `core::hint`'s surface.
///
/// Two functions whose bodies are promises rather than work, and a crate that writes
/// neither resolves nothing in the module.
pub fn names_hint<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    const WORDS: &[&str] = &["black_box", "unreachable_unchecked", "hint"];
    texts.into_iter().any(|text| WORDS.iter().any(|word| code_names(text, word)))
}

/// Whether the crate names `core::marker`'s surface: the two auto traits a crate binds
/// with `impl Send for`, and `PhantomData`.
///
/// Eager in the safe direction for the words a crate writes without meaning the traits
/// (`Send`/`Sync` in a doc comment are skipped, one in a signature is a bound this
/// module has to answer).
pub fn names_marker<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    const WORDS: &[&str] = &["PhantomData", "Send", "Sync", "marker", "thread", "spawn"];
    let mut words: std::collections::HashSet<&'a str> = std::collections::HashSet::new();
    for text in texts {
        collect_words(text, &mut words);
    }
    WORDS.iter().any(|name| words.contains(name))
}

/// Whether the crate formats a value with `{:?}`, or names a macro that formats its
/// arguments that way.
///
/// The scalar `Debug` impls have no name a crate must spell: `println!("{:?}", x)` reaches
/// the impl for `x`'s type through the placeholder alone, and `assert_eq!` formats both
/// sides through `Debug` in an expansion this compiler writes. So the scan reads the
/// placeholders inside string literals as well as the names.
pub fn names_debug_format<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    const WORDS: &[&str] = &["assert_eq", "assert_ne", "dbg"];
    texts.into_iter().any(|text| WORDS.iter().any(|word| code_names(text, word)) || formats_debug(text))
}

/// Whether a text's string literals carry a `?` placeholder: `{:?}`, `{:#?}`, `{0:?}`,
/// `{x:?}`, `{:>8?}`. `{{` is an escaped brace and opens no placeholder.
fn formats_debug(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'"' {
            index += 1;
            continue;
        }
        let start = index + 1;
        index += 1;
        while index < bytes.len() {
            match bytes[index] {
                b'\\' => index += 2,
                b'"' => break,
                _ => index += 1,
            }
        }
        if placeholder_asks_debug(&text[start..index.min(text.len())]) {
            return true;
        }
        index += 1;
    }
    false
}

/// Whether one literal's placeholders ask for `Debug`: the spec between a `:` and its
/// closing `}` carries a `?`.
fn placeholder_asks_debug(literal: &str) -> bool {
    let bytes = literal.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'{' {
            index += 1;
            continue;
        }
        if bytes.get(index + 1) == Some(&b'{') {
            index += 2;
            continue;
        }
        let Some(close) = literal[index..].find('}') else { return false };
        let placeholder = &literal[index + 1..index + close];
        if let Some((_, spec)) = placeholder.split_once(':') {
            if spec.contains('?') {
                return true;
            }
        }
        index += close + 1;
    }
    false
}


/// Whether the crate names an item `core::num` declares.
///
/// The module is the two wrappers, the twelve `NonZero` members, the float kinds and
/// the conversion error: 204 lines spliced into every crate, and a crate that names
/// none of them has nothing in it to resolve. `hello` is such a crate.
///
/// A word scan rather than a declaration walk, because the answer feeds the floor's
/// own splice (`Floor::num`) and the surface's `std::num` is decided by the same
/// names — see [`NUM_NAMES`] for the two entries that are not the module's own
/// declarations.
pub fn names_num<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    let mut words: std::collections::HashSet<&'a str> = std::collections::HashSet::new();
    for text in texts {
        collect_words(text, &mut words);
    }
    NUM_NAMES.iter().any(|name| words.contains(name))
}

/// The names a crate spells to reach `core::num`. Every item the module declares
/// `pub`, and `the_num_names_cover_every_item_the_module_declares` in the pipeline
/// fails on one it gains without the scan learning it.
///
/// `ParseFloatError` is the third: `std::str` declares it (rustc has it in
/// `core::num`) and the floor binds it into `std::num` as well, which is the path
/// a crate that prints a failed float `parse` writes.
///
/// Two entries are not declarations of the module. `classify` is a float's own
/// method and answers a `FpCategory`, so `1.5f32.classify()` reaches the module
/// without writing the enum's name. `from_str_radix` is an integer's associated
/// function: it is a row the checker answers today, and the radix parsers are
/// declared in `core::num` by the impl-set split (#763), so a crate that writes the
/// call keeps the module whether or not that landing is in.
pub const NUM_NAMES: &[&str] = &[
    "FpCategory",
    "NonZeroI128",
    "NonZeroI16",
    "NonZeroI32",
    "NonZeroI64",
    "NonZeroI8",
    "NonZeroIsize",
    "NonZeroU128",
    "NonZeroU16",
    "NonZeroU32",
    "NonZeroU64",
    "NonZeroU8",
    "NonZeroUsize",
    "Saturating",
    "TryFromIntError",
    "Wrapping",
    "classify",
    "from_str_radix",
    "ParseFloatError",
];

/// Whether the crate reaches the `proc_macro` crate. `extern crate proc_macro;` is
/// the only item that binds it — rustc keeps `proc_macro` out of the extern prelude
/// of a crate that is not itself a proc-macro build, so a bare `proc_macro::…` path
/// is `E0433` there and must be here — and a crate cannot write that item without
/// naming the crate. The word in a file is therefore the whole test, as it is for
/// `Rc` in [`names_rc`].
/// The names the text surface answers to: the floor's `core::str` module and the
/// surface's `std::str` copy of it, which are spliced together or not at all.
///
/// A word scan cannot use the module's own name — every crate writes `&str` — so the
/// criterion is a name a crate would have to *spell* to reach one of these items: the
/// trait, the error, the scalar iterators, their constructors' entries, and the method
/// words the checker rewrites into them (`chars`, `char_indices`, `bytes`, `parse`,
/// `split`). `TEXT_DEPENDENTS` adds the fragments that name `std::str` themselves, so a
/// crate that keeps `path` keeps the text surface it borrows from.
pub fn names_text<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    let mut words: std::collections::HashSet<&'a str> = std::collections::HashSet::new();
    for text in texts {
        collect_words(text, &mut words);
    }
    TEXT_NAMES.iter().any(|name| words.contains(name))
}

/// The names a crate spells to reach the text surface. A name added to `core::str` or to
/// the `std::str` fragment without being added here is a refusal — the crate reaches an
/// item the splice left out — and `the_text_names_cover_every_item_the_module_declares`
/// in the pipeline fails on it.
pub const TEXT_NAMES: &[&str] = &[
    // `String::from_utf8` and its unchecked sibling are floor functions in
    // `core::string_bytes`, and they name `std::str::Utf8Error`: a crate that calls
    // one reaches the text surface. `from_utf8`/`from_utf8_unchecked` are already
    // listed below with the rest of the bytes the module declares; only the type
    // is new here.
    "FromUtf8Error",
    "FromStr",
    "ParseError",
    "ParseIntError",
    "ParseFloatError",
    "Utf8Error",
    "Chars",
    "CharIndices",
    "EscapeDebug",
    "PeekableChars",
    "PeekableCharIndices",
    "Bytes",
    "Split",
    "SplitBy",
    "Lines",
    "CharsCount",
    "from_str",
    "from_utf8",
    "from_utf8_unchecked",
    "from_utf8_lossy",
    "chars",
    "char_indices",
    "bytes",
    "escape_debug",
    "parse",
    "split",
    "is_char_boundary",
    "char_len_utf8",
    "len_utf8",
];

/// The fragments whose own text names `std::str`, and which therefore cannot be spliced
/// without it. `path` reads `crate::std::str::from_utf8` to answer a component's text
/// without copying it; a test holds this list to the fragments' text.
pub const TEXT_DEPENDENTS: &[&str] = &["path", "core_num_ops"];

pub fn names_proc_macro<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    let mut words: std::collections::HashSet<&'a str> = std::collections::HashSet::new();
    for text in texts {
        collect_words(text, &mut words);
    }
    words.contains("proc_macro")
}

/// The marker line that opens a `--crate-type proc-macro` crate's declaration
/// table, and the line that closes it. Both are fixed text because a loader reads
/// the artifact, not this compiler: `busty-macro-host` scans the dylib's bytes for
/// the marker and reads entries until the end line. Changing either without
/// changing that loader is a dylib nothing can read, which is why they live here
/// beside the surface they belong to rather than in two places.
pub const PROC_MACRO_DECLS_MARKER: &str = "__busty_proc_macro_decls_v1__";
pub const PROC_MACRO_DECLS_END: &str = ".end";

/// The three symbols a `bustc`-built proc-macro dylib exports for a loader, and the
/// words an expansion answers with.
///
/// The declaration table above says *what* the crate declares; these are *how* one
/// is expanded. A `bustc` dylib speaks no `proc_macro` bridge — that is rustc's own
/// client ABI — so the compiler generates an expander into every proc-macro crate it
/// builds and the host calls that by name:
///
/// - [`PROC_MACRO_PUT_SYMBOL`], `fn(usize, usize) -> usize`: store one byte of the
///   pending request, a byte at a time, in a buffer inside the dylib. The request is
///   the derive's name followed by the item's tokens.
/// - [`PROC_MACRO_EXPAND_SYMBOL`], `fn(usize, usize) -> usize`: expand the derive
///   named by the request's first `usize` bytes over the `usize` bytes after it,
///   answering the length of the output token text or one of the sentinels below.
/// - [`PROC_MACRO_ANSWER_SYMBOL`], `fn(usize) -> usize`: the byte at an index of
///   that output, `0` past its end.
///
/// Every argument is a `usize` because this build refuses `extern "C"` functions:
/// the ABI is this compiler's own, scalar-only by construction and documented here
/// rather than inherited from a header. Bytes cross one `usize` at a time in both
/// directions rather than as a pointer, because a pointer handed to the loader would
/// be memory two allocators disagree about, and this build hands none out.
/// `busty-macro-host` holds the same spellings, and a test holds the two equal.
pub const PROC_MACRO_PUT_SYMBOL: &str = "busty_proc_macro_put_v1";
pub const PROC_MACRO_EXPAND_SYMBOL: &str = "busty_proc_macro_expand_v1";
pub const PROC_MACRO_ANSWER_SYMBOL: &str = "busty_proc_macro_answer_v1";
/// The answer's length when the crate declares no derive by the name it was asked
/// for. The host has already filtered on the declaration table, so this is the
/// dylib and the table disagreeing.
pub const PROC_MACRO_NO_SUCH_MACRO: usize = usize::MAX;
/// The answer's length when the item's tokens do not lex, so the derive was never
/// called. The compiler produced those tokens, so this is a compiler bug answered
/// as a refusal rather than a panic.
pub const PROC_MACRO_BAD_INPUT: usize = usize::MAX - 1;
/// The answer's length when the expansion is longer than the answer buffer.
pub const PROC_MACRO_TOO_LARGE: usize = usize::MAX - 2;
/// The request and answer buffers' capacity, and the largest expansion this build
/// carries back. One less than 65,536 because an array with more elements than that
/// has no layout in this backend.
pub const PROC_MACRO_ANSWER_CAPACITY: usize = 65535;

/// The `proc_macro` surface a crate is spliced with.
///
/// A proc-macro build **is** the macro: its functions run inside an expansion, so
/// the surface has to hold and walk real token trees. Every other crate reaches
/// the same names and nothing else — rustc answers them with a panic outside a
/// procedural macro, and so does this build — which is what keeps the API a
/// program sees identical to the one rustc gives it.
pub fn proc_macro_surface(build: bool) -> &'static str {
    if build {
        return PROC_MACRO_CRATE_BUILD();
    }
    static NON_BUILD: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NON_BUILD.get_or_init(|| {
        let mut text = PROC_MACRO_CRATE_BUILD().to_owned();
        text = text.replace(
            "pub fn is_available() -> bool { true }",
            "pub fn is_available() -> bool { false }\nfn outside_a_procedural_macro<T>() -> T { panic!(\"procedural macro API is used outside of a procedural macro\") }",
        );
        text = text.replace(
            "pub fn new(string: &str, span: Span) -> Ident { Ident { text: String::from(string), span: span } }\npub fn new_raw(string: &str, span: Span) -> Ident { Ident { text: String::from(string), span: span } }",
            "pub fn new(string: &str, span: Span) -> Ident {\nif !is_available() { let _: u8 = crate::__busty_proc_macro_crate::outside_a_procedural_macro(); }\nIdent { text: String::from(string), span: span }\n}\npub fn new_raw(string: &str, span: Span) -> Ident {\nif !is_available() { let _: u8 = crate::__busty_proc_macro_crate::outside_a_procedural_macro(); }\nIdent { text: String::from(string), span: span }\n}",
        );
        text = text.replace(
            "            pub fn from_str_checked(src: &str) -> core::result::Result<TokenStream, LexError> {\n                let buf = src.as_bytes();\n                let mut pos: usize = 0;\n                let trees = lex_until(src, buf, &mut pos, false, 0)?;\n                Ok(TokenStream { trees: trees })\n            }\n            pub fn from_str_unchecked(src: &str) -> TokenStream {\n                match TokenStream::from_str_checked(src) {\n                    Ok(ts) => ts,\n                    Err(_) => TokenStream::new(),\n                }\n            }",
            "            pub fn from_str_checked(src: &str) -> core::result::Result<TokenStream, LexError> {\n                if !is_available() { let _: core::result::Result<TokenStream, LexError> = outside_a_procedural_macro(); }\n                let buf = src.as_bytes();\n                let mut pos: usize = 0;\n                let trees = lex_until(src, buf, &mut pos, false, 0)?;\n                Ok(TokenStream { trees: trees })\n            }\n            pub fn from_str_unchecked(src: &str) -> TokenStream {\n                let buf = src.as_bytes();\n                let mut pos: usize = 0;\n                match lex_until(src, buf, &mut pos, false, 0) {\n                    Ok(trees) => TokenStream { trees: trees },\n                    Err(_) => TokenStream::new(),\n                }\n            }",
        );
        text = text.replace(
            "            impl core::iter::ExactSizeIterator for IntoIter { fn len(&self) -> usize { self.items.len() - self.pos } }\n",
            "",
        );
        text
    })
}

/// The `proc_macro` crate's surface inside a `--crate-type proc-macro` build.
///
/// A `TokenStream` here is a real token tree: `from_str` lexes Rust token text into
/// `TokenTree`s, iteration walks them, and `Display` renders them back as text that
/// lexes to the same trees. That is the whole of what a derive needs — it reads the
/// item it was invoked on off `input` and answers with a stream the compiler parses
/// as items — and it is what makes this a client rather than a shell: the stream a
/// derive builds here is the stream the build's loader expands.
///
/// Spans are opaque ids. This build has no source map behind a token, and a
/// fabricated location is worse than none, so every span is a token that compares
/// equal to itself and carries no `file:line`.
///

/// The `proc_macro` crate's surface, as rustc declares it to a crate that is not
/// itself a proc-macro build.
///
/// `busty-macro-host` is the *server* side of rustc's proc-macro bridge and stays
/// rustc-built: it links rustc's own `proc_macro` through
/// `#[feature(proc_macro_internals)]`, and the dylibs it expands are built by rustc
/// too (`docs/proc-macro-hosting.md`). This is the other side of that seam — the
/// crate a dependency such as `proc-macro2` writes `extern crate proc_macro;` for,
/// so it can compile at all. Nothing here speaks the bridge, and nothing here can:
/// a `TokenStream` value never crosses into a running expansion, because this build
/// exchanges expansions with its host as **source text** (`ProcMacros::expand` takes
/// and returns a `&str`/`String`), and because `bustc` has no proc-macro dylib to
/// hand the host (`--crate-type proc-macro` emits a `.so` with no
/// `__rustc_proc_macro_decls_*` symbol, so the host refuses it by name).
///
/// What that leaves is a surface whose behaviour outside a procedural macro is
/// **rustc's own**: nearly every member panics. Measured against `rustc 1.99.0` from
/// a plain binary, `TokenStream::new()`, `is_empty()`, `Display`, `Debug` and a walk
/// of the empty stream all answer, and everything else — `Ident::new`,
/// `Literal::from_str`, `Punct::new`, `Group::new`, `Span::call_site`, a parse —
/// aborts with `procedural macro API is used outside of a procedural macro` (exit
/// 101). The one runtime *fact* is `is_available()`, which is `false`, and it is the
/// gate `proc-macro2` itself reads before it touches any of the rest
/// (`detection::inside_proc_macro`), so its wrapper is compiled here and never
/// executed — the fallback that runs instead is `proc-macro2`'s own.
///
/// So this surface is honest in the one way that matters: it answers with rustc's
/// answers, including the panics. It is not a working client and does not pretend to
/// be one, and the names it does not declare are refused as surface this build owes
/// rather than answered with a fabricated value. What is absent, and why:
///
/// - `FromIterator`, which `proc-macro2`'s wrapper uses on
///   `proc_macro::TokenStream`: nothing a dependent's carried body reaches
///   collects through it yet.
/// - `Group::span_open`/`span_close` are declared but `Span` has no source map
///   behind it in this build, and the location methods (`start`, `end`, `file`,
///   `local_file`, `byte_range`, `source_text`) are absent for the same reason.
/// - `Diagnostic`, `SourceFile`, `ExpnGlobals` and `bridge` itself are unstable
///   internals of rustc's crate; a crate that is not a proc-macro build cannot name
///   them without an unstable feature, and this build implements none.
///
/// Spliced only when the crate names `proc_macro` — see [`names_proc_macro`] — and
/// bound by `extern crate proc_macro;`, exactly as `__busty_alloc_crate` is bound by
/// `extern crate alloc;`: a crate that never writes the item cannot reach it, which
/// is rustc's rule for a sysroot crate outside the extern prelude.

/// Every identifier one file's **code** writes, borrowed from it.
///
/// A comment and the inside of a literal are not code, and a compile resolves
/// nothing in either: a doc comment that says "``// `std::process::exit` is this
/// build's `__busty_exit` ``" names no path, and `let s = "process io fs";` names no
/// module. Counting them was two bugs in one — 1,190 of the corpus's 1,441 cases
/// carried a demand set their program did not have, because a case's `//` header is
/// prose about the item the case depends on, and every real crate's doc comments
/// pull in the surface they mention. The scan is still deliberately eager about
/// *identifiers* (`names_module`'s note): a program with a local called `exit` keeps
/// a module it did not need, which costs memory and never costs a resolution.
pub fn collect_words<'a>(text: &'a str, out: &mut std::collections::HashSet<&'a str>) {
    for line in text.lines() {
        walk_code(line, |word, _, _| {
            out.insert(word);
            false
        });
    }
}

/// Split the prelude's own names into types/items and callable members, used by
/// the demand scan so a crate that only uses its own method names is not made
/// to parse the floor.
pub fn declared_name_sets(
    text: &str,
    types: &mut std::collections::HashSet<String>,
    members: &mut std::collections::HashSet<String>,
) {
    for line in text.lines() {
        let mut previous: Option<String> = None;
        walk_code(line, |word, _before, _after| {
            let keyword = matches!(
                word,
                "fn" | "struct" | "enum" | "trait" | "type" | "const" | "static" | "mod" | "let" | "pub"
                    | "mut" | "unsafe" | "extern" | "where" | "impl" | "for" | "in" | "if" | "match"
                    | "while" | "loop" | "return" | "break" | "continue" | "use" | "as" | "self"
                    | "Self" | "super" | "crate" | "dyn" | "ref" | "move" | "async" | "await" | "box"
            );
            if !keyword {
                match previous.as_deref() {
                    Some("fn") => {
                        members.insert(word.to_owned());
                    }
                    Some("struct" | "enum" | "trait" | "type" | "const" | "static" | "mod") => {
                        types.insert(word.to_owned());
                    }
                    _ if word.chars().next().is_some_and(|c| c.is_ascii_uppercase()) => {
                        types.insert(word.to_owned());
                    }
                    _ => {}
                }
            }
            previous = Some(word.to_owned());
            false
        });
    }
}

/// Walk one line's code, handing each identifier and whether it is written between
/// `::` on either side to `visit`; `visit` answers whether to stop.
///
/// One scanner for both questions the demand rule asks of a line — "which
/// identifiers does it write" and "does it name `::module::`" — so a construct that
/// stops being code (a comment, a literal, and in a bigger walk a block comment)
/// stops being either, and cannot be one and not the other.
fn walk_code<'a>(line: &'a str, mut visit: impl FnMut(&'a str, bool, bool) -> bool) -> bool {
    let bytes = line.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'"' || (byte == b'\'' && !starts_a_lifetime(bytes, index)) {
            index = skip_literal(bytes, index);
            continue;
        }
        if byte == b'/' && bytes.get(index + 1) == Some(&b'/') {
            return false;
        }
        if byte.is_ascii_alphanumeric() || byte == b'_' {
            let start = index;
            while index < bytes.len() && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_') {
                index += 1;
            }
            let before = line[..start].ends_with("::");
            let after = line[index..].starts_with("::");
            if visit(&line[start..index], before, after) {
                return true;
            }
            continue;
        }
        index += 1;
    }
    false
}

/// The names the prelude source *declares*: item and trait-method names after
/// `fn`/`struct`/`enum`/`trait`/`type`/`const`/`static`/`mod`, plus capitalised
/// type and variant identifiers. A demand scan that asks whether a crate can
/// reach a prelude item reads this rather than every word in comments and
/// bodies.
pub fn declared_words(text: &str, out: &mut std::collections::HashSet<String>) {
    for line in text.lines() {
        let mut previous: Option<String> = None;
        walk_code(line, |word, _before, _after| {
            let keyword = matches!(
                word,
                "fn" | "struct" | "enum" | "trait" | "type" | "const" | "static" | "mod" | "let" | "pub"
                    | "mut" | "unsafe" | "extern" | "where" | "impl" | "for" | "in" | "if" | "match"
                    | "while" | "loop" | "return" | "break" | "continue" | "use" | "as" | "self"
                    | "Self" | "super" | "crate" | "dyn" | "ref" | "move" | "async" | "await" | "box"
            );
            let declares = matches!(
                previous.as_deref(),
                Some("fn" | "struct" | "enum" | "trait" | "type" | "const" | "static" | "mod")
            );
            let capitalised = word.chars().next().is_some_and(|c| c.is_ascii_uppercase());
            if !keyword && (declares || capitalised) {
                out.insert(word.to_owned());
            }
            previous = Some(word.to_owned());
            false
        });
    }
}

/// Whether the quote at `at` opens a lifetime (`&'a str`) rather than a char
/// literal, which the two bytes after it decide: a `'` followed by an identifier
/// that is not closed by a second `'` is a lifetime.
fn starts_a_lifetime(bytes: &[u8], at: usize) -> bool {
    let named = bytes.get(at + 1).is_some_and(|next| next.is_ascii_alphanumeric() || *next == b'_');
    named && bytes.get(at + 2) != Some(&b'\'')
}

/// The index just past the literal that opens at `at`, escapes included.
fn skip_literal(bytes: &[u8], at: usize) -> usize {
    let quote = bytes[at];
    let mut index = at + 1;
    while index < bytes.len() {
        if bytes[index] == b'\\' {
            index += 2;
            continue;
        }
        if bytes[index] == quote {
            return index + 1;
        }
        index += 1;
    }
    index
}

/// Every word the crate's own files write, or `None` when one of their texts can
/// no longer be read.
///
/// The demand rule's input, taken by file id: the ids `crate_files` holds are the
/// files the crate is, whatever they are named and wherever they came from.
pub fn crate_words<'a>(
    sources: &'a busty_span::SourceMap,
    crate_files: &[busty_span::FileId],
) -> Option<std::collections::HashSet<&'a str>> {
    let mut words: std::collections::HashSet<&'a str> = std::collections::HashSet::new();
    for file in crate_files {
        let held = sources.get(*file)?;
        if sources.text_dropped(*file) {
            return None;
        }
        collect_words(&held.src, &mut words);
    }
    Some(words)
}


/// The surface modules this crate's own text names, before anything is spliced.
///
/// Computed ahead of the floor because one decision spans both: the floor's `core::str`
/// and the surface's `std::str` are spliced together or not at all, so the caller needs
/// the surface's answer to build the floor. A file whose text is no longer held keeps
/// every fragment — a superset never refuses a program the crate's own words would have
/// kept, and nothing drops a crate file's text before this point.
///
/// `image_words` is the other half of "a name this compile writes": the modules a
/// dependency's image spells in a signature or a field (`backtrace`, from
/// `&std::backtrace::Backtrace`). A crate that only *calls* that method never writes
/// the word, and a fragment the scan did not keep leaves the floor's `std::backtrace`
/// with no items in it, so the reader refuses the record it cannot resolve.
pub fn demand(
    sources: &busty_span::SourceMap,
    crate_files: &[busty_span::FileId],
    floor: &str,
    image_words: &[&str],
) -> Vec<&'static str> {
    demand_with(sources, crate_files, floor, &[])
}

/// [`demand`] with words the crate's own text does not carry — the surface modules
/// the images it reads name ([`image_demand`]). They are words of the same scan
/// rather than an addition to its answer, because a fragment spliced for one of
/// them keeps the modules its own text names exactly as a fragment the crate's text
/// demanded does: `std::ffi`'s `OsString::cmp` answers `core::cmp::Ordering`, and
/// that module is spliced by the same rule.
pub fn demand_with(
    sources: &busty_span::SourceMap,
    crate_files: &[busty_span::FileId],
    floor: &str,
    extra: &[&str],
) -> Vec<&'static str> {
    match crate_words(sources, crate_files) {
        None => DEMANDED.to_vec(),
        // The floor is spliced whether or not a module is demanded, so the modules its
        // own text names are demanded by it: `crate::std::sync::atomic::{..}` is a
        // re-export the floor cannot do without, and a closure that ignored the floor
        // dropped `sync` and failed every case's resolution.
        Some(mut words) => {
            for word in extra {
                words.insert(word);
            }
            demanded_by(&words, floor)
        }
    }
}

/// The surface fragments the **images** this crate reads spell a path into.
///
/// The demand rule reads the crate's own words, and a dependent can carry a record
/// from a dependency without writing any of them: `quote`'s `impl ToTokens for
/// CString` is a `trait-method` row whose self type is `std::ffi::CString`, and a
/// dependent whose text is `fn main() {}` spliced the `ffi` fragment away — so the
/// row resolved to nothing and was withheld with a warning for a type the dependent
/// could have named (`CString` in its own text is exactly what puts the fragment
/// back). The module a record's path names is the word [`demanded_by`] already
/// keeps a fragment for, so the images supply it here: a dependent of a crate whose
/// records name `std::ffi::CString` keeps `std::ffi` and carries the row.
///
/// Only a path rooted in a shipped crate is read: a record's own `dep::X` is
/// another image's, whose fragments its own compile already had.
pub fn image_demand(externs: &busty_resolve::Externs) -> Vec<&'static str> {
    fn collect<'a>(image: &'a busty_meta::MetaIndex, modules: &mut Vec<&'a str>) {
        let mut note = |path: &'a str| {
            let mut segments = path.split("::");
            let Some(root) = segments.next() else { return };
            if !matches!(root, "core" | "std" | "alloc") {
                return;
            }
            let Some(module) = segments.next().filter(|module| !module.is_empty()) else { return };
            if !modules.contains(&module) {
                modules.push(module);
            }
        };
        image_paths(image, &mut note);
    }
    let mut modules: Vec<&str> = Vec::new();
    for (_, image) in externs.crates.iter().chain(externs.dependencies.iter()) {
        collect(image, &mut modules);
    }
    let mut out: Vec<&'static str> = Vec::new();
    for module in modules {
        for (name, _) in fragments() {
            if !name.is_empty() && *name == module && !out.contains(name) {
                out.push(name);
            }
        }
    }
    out
}

/// Every path one image spells, handed to `note`: the paths its records name a
/// module by, and the type paths inside their signatures, fields and self types.
fn image_paths<'a>(image: &'a busty_meta::MetaIndex, note: &mut impl FnMut(&'a str)) {
    for function in &image.fns {
        note(&function.path);
        for param in &function.params {
            meta_ty_paths(param, note);
        }
        meta_ty_paths(&function.ret, note);
    }
    for method in &image.methods {
        note(&method.ty);
        for param in &method.params {
            meta_ty_paths(param, note);
        }
        meta_ty_paths(&method.ret, note);
    }
    for method in &image.trait_methods {
        note(&method.self_ty);
        note(&method.trait_path);
        for param in &method.params {
            meta_ty_paths(param, note);
        }
        meta_ty_paths(&method.ret, note);
    }
    for constant in &image.assoc_consts {
        note(&constant.ty);
        if let Some(path) = &constant.trait_path {
            note(path);
        }
        meta_ty_paths(&constant.value_ty, note);
    }
    for constant in &image.consts {
        note(&constant.path);
        meta_ty_paths(&constant.ty, note);
    }
    for structure in &image.structs {
        note(&structure.path);
        for variant in &structure.variants {
            for field in &variant.fields {
                meta_ty_paths(&field.ty, note);
            }
        }
    }
    for declaration in &image.traits {
        note(&declaration.path);
    }
    for reexport in &image.reexports {
        note(&reexport.target);
    }
    for item in &image.opaque {
        note(&item.path);
    }
}

/// The paths one record type may need resolved through the floor: a type by value,
/// the target of a reference, and the same inside a container.
fn meta_ty_paths<'a>(ty: &'a busty_meta::MetaTy, note: &mut impl FnMut(&'a str)) {
    use busty_meta::MetaTy;
    match ty {
        MetaTy::Adt(path) => note(path),
        MetaTy::Ref { path, .. } if !path.starts_with("param:") => note(path),
        MetaTy::Ref { .. } => {}
        MetaTy::Slice { elem, .. } | MetaTy::Array { elem, .. } | MetaTy::Vec { elem } | MetaTy::Option { elem } => {
            meta_ty_paths(elem, note)
        }
        MetaTy::Ptr { pointee, .. } => meta_ty_paths(pointee, note),
        MetaTy::Result { ok, err } => {
            meta_ty_paths(ok, note);
            meta_ty_paths(err, note);
        }
        MetaTy::Tuple { elems } => {
            for elem in elems {
                meta_ty_paths(elem, note);
            }
        }
        MetaTy::App { path, args } => {
            note(path);
            for arg in args {
                meta_ty_paths(arg, note);
            }
        }
        MetaTy::CowStr => note("std::alloc::borrow::Cow"),
        _ => {}
    }
}

/// Reconcile the text surface with the rest of the demand set.
///
/// `std::str`'s fragment and the floor's `core::str` module are one decision, and the
/// two fragments around them are implied by what their own text names: `path` reads
/// `crate::std::str::from_utf8`, so it goes nowhere without the surface's copy, and
/// that copy re-exports `crate::std::io::Utf8Error`, so it goes nowhere without `io`.
/// The caller passes the one answer it also used to decide the floor, so a crate never
/// gets the surface's copy of a module whose floor module was left out.
pub fn close_text(mut demanded: Vec<&'static str>, with_text: bool) -> Vec<&'static str> {
    let implied = with_text || demanded.iter().any(|module| TEXT_DEPENDENTS.contains(module));
    if implied && !demanded.contains(&"text") {
        demanded.push("text");
    }
    if demanded.contains(&"text") && !demanded.contains(&"io") {
        demanded.push("io");
    }
    demanded
}

/// Parse the prelude and put it in front of the crate root's items.
///
/// In front, because registration walks items in order and a module's items are
/// visible to everything after it; a prelude that a `mod` of the program happened
/// to shadow would be a crate whose meaning depended on where it was written.
pub fn splice(
    sources: &mut busty_span::SourceMap,
    frontend: &dyn Frontend,
    diags: &mut Diags,
    items: &mut Vec<ItemTree>,
    demanded: Vec<&'static str>,
    with_arch: bool,
    with_ptr: bool,
    with_prim_mods: bool,
) -> Option<(busty_span::FileId, Vec<&'static str>)> {
    // The demand set arrives from the caller: it is computed before the floor is built,
    // because the floor's `core::str` and the surface's `std::str` are one decision and the
    // floor is the text parsed first.
    let Some(file) = sources.add(FILE_NAME, "") else {
        diags.error(busty_diag::Code::UNSUPPORTED, busty_span::Span::DUMMY, "more than 65,535 source files");
        return None;
    };
    let report = std::env::var_os("BUSTY_PRELUDE_REPORT").is_some();
    let t_splice = std::time::Instant::now();
    let Some(held) = sources.get_mut(file) else { return None };
    splice_text(&mut held.src, &demanded, with_arch, with_ptr, with_prim_mods);
    let Some(text) = sources.get(file).map(|held| held.src.as_str()) else { return None };
    let ParsedFile { items: mut declared, .. } = match frontend.parse_file(file, text, diags) {
        Some(parsed) => parsed,
        None => return None,
    };
    if report {
        // Assembled and parsed, not one of them: the clock starts before `splice_text`,
        // and a number that measured only the assembly read 11 µs for 256 lines.
        eprintln!(
            "busty-prelude: surface {} bytes {} lines assemble+parse {:?}",
            text.len(),
            text.lines().count(),
            t_splice.elapsed()
        );
    }
    declared.append(items);
    *items = declared;
    // The demand set travels back with the file: the driver records the modules it
    // left out against the resolver, and `classify` asks the resolver rather than
    // this list, so the splice's promise is read from one place.
    Some((file, demanded))
}

/// Record what each prelude routine is, now that registration has given every one
/// of them a def.
///
/// A name that does not resolve is this compiler's own defect, not the program's,
/// so it is reported with the internal code and the build stops: a prelude that
/// half-resolved would compile a call to a stub.
pub fn classify(
    store: &mut busty_store::Store,
    res: &mut busty_resolve::Resolution,
    diags: &mut Diags,
) -> bool {
    use busty_store::Intrinsic;
    let span = busty_span::Span::DUMMY;
    let mut ok = true;

    let module = |parent: busty_resolve::ModuleId, name: &str| {
        res.module_path(store, parent, &[name.to_owned()], false, span).ok()
    };
    let (Some(std_mod),) = (module(0, "std"),) else {
        diags.not_built(span, "the prelude's `std` module did not register");
        return false;
    };
    // A module the crate never reached is not spliced into the surface, and its
    // absence is the surface's answer rather than a defect — unless the crate did
    // reach it, in which case a missing module is this compiler's fault. The
    // invariant is unchanged in strength; what changed is where the splice's
    // promise is read from, so this check no longer keeps its own copy of it.
    let spliced = |name: &str| -> Result<Option<busty_resolve::ModuleId>, ()> {
        // The node is read without resolving a path to it: a module the splice
        // left out refuses a path, which is the answer this check is asking about
        // rather than an error to report.
        match res.child_module(store, std_mod, name) {
            Some(found) if !res.is_unspliced(found) => Ok(Some(found)),
            Some(_) => Ok(None),
            None => Err(()),
        }
    };
    let (Ok(fs), Ok(io), Ok(str_mod), Ok(result_mod), Ok(option_mod), Ok(env_mod), Ok(iter_mod)) = (
        spliced("fs"),
        spliced("io"),
        spliced("str"),
        spliced("result"),
        spliced("option"),
        spliced("env"),
        spliced("iter"),
    ) else {
        diags.not_built(span, "a prelude module the crate reaches did not register");
        return false;
    };

    // Every name, in one pass with nothing borrowed mutably: a miss is reported
    // once and the build stops rather than compiling a call to a stub.
    let mut missing = Vec::new();
    let mut item = |module: Option<busty_resolve::ModuleId>, name: &str, ty: bool| {
        // Not spliced: the item does not exist, and nothing is missing. A program
        // that named it would have demanded its module, so it cannot reach this.
        let Some(module) = module else { return 0 };
        let found = match ty {
            true => res.lookup_type(store, module, name),
            false => res.lookup_value(store, module, name),
        };
        if found.is_none() {
            missing.push(name.to_owned());
        }
        found.unwrap_or(0)
    };
    let result = item(result_mod, "Result", true);
    let option = item(option_mod, "Option", true);
    let file = item(fs, "File", true);
    let metadata = item(fs, "Metadata", true);
    let dir_entry = item(fs, "DirEntry", true);
    let read_dir = item(fs, "ReadDir", true);
    let error = item(io, "Error", true);
    let error_kind = item(io, "ErrorKind", true);
    let seek_from = item(io, "SeekFrom", true);
    let utf8_error = item(io, "Utf8Error", true);
    let fs_metadata = item(fs, "metadata", false);
    let fs_create_dir = item(fs, "create_dir", false);
    let fs_remove_dir = item(fs, "remove_dir", false);
    let str_error = item(io, "__busty_strerror", false);
    let fs_create_dir_all = item(fs, "create_dir_all", false);
    let fs_remove_file = item(fs, "remove_file", false);
    // `fs::write`'s `contents` is rustc's `C: AsRef<[u8]>`; this build spells it
    // `&[u8]` and records the position here, which is what lets a text argument
    // reach it without widening every other `&[u8]` parameter (TBE-380).
    let fs_write = item(fs, "write", false);
    let fs_read_dir = item(fs, "read_dir", false);
    let dir_close = item(fs, "__busty_dir_close", false);
    // `File`'s destructor hands its descriptor back through this one call. It is a
    // declared item rather than a method of the type because the destructor takes
    // the descriptor by value, and an item named `__busty_` is how the prelude says
    // "this surface is the backend's".
    let fs_close = item(fs, "__busty_close", false);
    let str_from_utf8 = item(str_mod, "from_utf8", false);
    let str_from_utf8_unchecked = item(str_mod, "from_utf8_unchecked", false);
    // `core::slice::from_raw_parts`: the one item of `core::slice` this build lowers
    // rather than runs, because the value is the pointer and the length as the pair
    // a slice already is. The module node exists whether or not the fragment was
    // spliced — the floor table stands one up for every crate — so the item's
    // presence is what is asked, and a miss is a crate that never wrote the name
    // rather than a surface this build owes.
    let core_slice = module(0, "core").and_then(|core| module(core, "slice")).filter(|found| res.lookup_value(store, *found, "from_raw_parts").is_some());
    let slice_from_raw_parts = item(core_slice, "from_raw_parts", false);
    let env_var_os = item(env_mod, "var_os", false);
    let env_args_os = item(env_mod, "args_os", false);
    let env_current_dir = item(env_mod, "current_dir", false);
    // The thread surface's three leaves and the free functions over them. A crate
    // that never names `thread` splices none of it, and every lookup is absent
    // rather than missing.
    let thread_mod = spliced("thread").ok().flatten();
    let thread_spawn = thread_mod.map(|module| item(Some(module), "spawn", false)).unwrap_or(0);
    let (thread_join, thread_start, thread_sleep, parallelism) = match thread_mod {
        Some(module) => (
            item(Some(module), "__busty_thread_join", false),
            item(Some(module), "__busty_thread_start", false),
            item(Some(module), "sleep", false),
            item(Some(module), "available_parallelism", false),
        ),
        None => (0, 0, 0, 0),
    };
    let (Ok(process_mod), Ok(ffi_mod), Ok(path_mod)) = (spliced("process"), spliced("ffi"), spliced("path")) else {
        diags.not_built(span, "a prelude module the crate reaches did not register");
        return false;
    };
    let split = item(str_mod, "Split", true);
    let split_by = item(str_mod, "SplitBy", true);
    let lines = item(str_mod, "Lines", true);
    let parse_error = item(str_mod, "ParseIntError", true);
    // A float `parse` answers this error on the text it cannot read, and the
    // two bodies that do the conversion, in `FloatTy::parse_slot`'s order. The
    // bodies live in a private `float_parse` module inside `std::str` — private
    // so no program can call them by a name rustc does not have — and a surface
    // that spliced no text has no such module, so both slots stay zero and the
    // checker refuses a float `parse` by name.
    let parse_float_error = item(str_mod, "ParseFloatError", true);
    let parse_float = {
        let mut slots = [0u32; 2];
        if let Some(bodies) = str_mod.and_then(|text| module(text, "float_parse")) {
            slots[0] = item(Some(bodies), "parse_f32", false);
            slots[1] = item(Some(bodies), "parse_f64", false);
        }
        slots
    };
    // `FromStr` is what a `parse` into a type this build has no width for reaches:
    // a missing row is `None`, because a surface without `std::str` spliced has no
    // trait for a call to reach and no program to refuse.
    let from_str = match item(str_mod, "FromStr", true) {
        0 => None,
        def => Some(def),
    };
    let command = item(process_mod, "Command", true);
    // `Command`'s destructor hands its description back through this one call. A
    // declared item rather than a method of the type for the reason `File`'s
    // `__busty_close` is one: the destructor passes the field, not a receiver.
    let command_free = item(process_mod, "__busty_command_free", false);
    let output = item(process_mod, "Output", true);
    let exit_status = item(process_mod, "ExitStatus", true);
    let stdio = item(process_mod, "Stdio", true);
    let os_string = item(ffi_mod, "OsString", true);
    let os_str = item(ffi_mod, "OsStr", true);
    let cstring = item(ffi_mod, "CString", true);
    // `core::ffi::CStr` and `OsStr` are the two types here whose body has no
    // size. rustc spells the first as a slice of `c_char` behind a reference and
    // the second as the platform's bytes, and neither is a field this build can
    // declare, so the driver says it instead: a reference to one is then the wide
    // pointer rustc's is — an address beside a length.
    let cstr = item(ffi_mod, "CStr", true);
    let path = item(path_mod, "Path", true);
    let path_buf = item(path_mod, "PathBuf", true);
    // The associated functions of the modelled containers and the four text types
    // that a value path can name — `map(String::into_boxed_str)`, `let mk =
    // Vec::new`. `String` and `Vec` are shapes with no def and the four text types'
    // methods are answered by the checker, so neither can have an `impl` whose
    // function is the value's address: each is a floor function whose body is the
    // call, named here by the pair it stands for. A fragment this crate never
    // spliced answers 0, and the value path is refused by the sentence that says
    // what is missing rather than by a name that quietly resolves to nothing.
    // The module `assoc_values` lives in, whichever parent the surface gave it:
    // the always-spliced fragment is appended inside `std`, and a re-exported
    // `core` path is tried after it.
    let assoc_home = |name: &str| {
        [&["std", "assoc_values"][..], &["core", "assoc_values"], &["assoc_values"]].iter().find_map(|parent| {
            let path: Vec<String> = parent.iter().map(|segment| (*segment).to_owned()).collect();
            let module = res.module_path(store, busty_resolve::CRATE_ROOT, &path, false, span).ok()?;
            res.lookup_value(store, module, name).map(|_| module)
        })
    };
    let assoc_paths: [(&'static str, &'static str); 12] = [
        ("String", "new"),
        ("String", "as_str"),
        ("String", "as_ref"),
        ("String", "into_boxed_str"),
        ("Vec", "new"),
        ("Vec", "as_slice"),
        ("OsString", "as_os_str"),
        ("OsString", "into_boxed_os_str"),
        ("PathBuf", "into_boxed_path"),
        ("Option", "unwrap"),
        ("Box", "as_ref"),
        ("Box", "as_mut"),
    ];
    let mut assoc_value_fns: Vec<(&'static str, &'static str, u32)> = Vec::new();
    for (kind, name) in assoc_paths {
        let spelled = format!("__assoc_{}_{}", kind.to_ascii_lowercase(), name);
        let owner = match kind {
            "OsString" => ffi_mod,
            "PathBuf" => path_mod,
            _ => assoc_home(&spelled),
        };
        let def = item(owner, &spelled, false);
        if def != 0 {
            assoc_value_fns.push((kind, name, def));
        }
    }
    // `core::mem` is spliced only when the crate reaches it (see
    // [`SmallModules`]), so its node can exist and hold nothing: a name looked up
    // in it then answers like a module the splice never stood up.
    let mem_mod = module(0, "core").and_then(|core| module(core, "mem")).filter(|found| !res.is_unspliced(*found));
    let maybe_uninit = item(mem_mod, "MaybeUninit", true);
    // `core::mem::ManuallyDrop` is a declared type the backend gives one rule to —
    // no release through it, whatever the payload owns — and the one method it does
    // not build is named in the table below.
    let manually_drop = item(mem_mod, "ManuallyDrop", true);
    // `core::num::FpCategory`: declared under `core::num` and re-exported at
    // `std::num`, so the two spellings are one enum. `classify` answers it, which
    // is why the checker needs the def and not just the name.
    let fp_category = module(0, "core")
        .and_then(|core| module(core, "num"))
        .map(|num_mod| item(Some(num_mod), "FpCategory", true))
        .unwrap_or(0);
    // `core::num`'s twelve radix parsers, in `IntTy::radix_slot`'s order. The
    // checker rewrites `<int>::from_str_radix(digits, radix)` into a call of the
    // one the receiver's width names, so each is looked up by name once here
    // rather than by path at every call site.
    let from_str_radix = {
        let names = [
            "radix_u8", "radix_u16", "radix_u32", "radix_u64", "radix_u128", "radix_usize",
            "radix_i8", "radix_i16", "radix_i32", "radix_i64", "radix_i128", "radix_isize",
        ];
        let mut slots = [0u32; 12];
        // The bodies live in the `core_num_ops` fragment, so they are looked up
        // where that fragment declares its module — a crate that never names
        // `Wrapping`, `Saturating` or `from_str_radix` has no such module and every
        // slot stays zero, which the checker refuses by name.
        if let Some(ops_mod) = module(0, "std").and_then(|std| module(std, "core_num_ops")) {
            for (slot, name) in names.iter().enumerate() {
                slots[slot] = item(Some(ops_mod), name, false);
            }
        }
        slots
    };
    // `is_x86_feature_detected!`'s leaf lives with the vector types under
    // `core::arch::x86_64`, which the floor carries only when the crate reaches it
    // (`names_arch` keeps it for the macro too). A crate that never reaches it has
    // no such module, and the slot stays zero, which is what makes a call refuse
    // rather than compile against a stub.
    let cpu_feature = module(0, "core")
        .and_then(|core| module(core, "arch"))
        .filter(|found| !res.is_unspliced(*found))
        .and_then(|arch| module(arch, "x86_64"))
        .filter(|found| !res.is_unspliced(*found))
        .map(|amd64| item(Some(amd64), "__busty_cpu_feature", false))
        .unwrap_or(0);
    // `core::cell`'s two operations are the backend's: a load and a store through a
    // shared reference. The other two names in that module are declared and left
    // unbound on purpose, so calling one refuses by name.
    // `core::cell` and `std::cell` are one module: the spliced one hangs off `std`,
    // and a crate's `use core::cell::Cell` reaches it through the floor's core
    // root, which is why the names are looked up where the splice put them.
    let cell_mod = spliced("cell").ok().flatten();
    let (cell_get, cell_set) = match cell_mod.map(|cell| (item(Some(cell), "__busty_cell_get", false), item(Some(cell), "__busty_cell_set", false))) {
        Some((get, set)) if get != 0 && set != 0 => (get, set),
        _ => (0, 0),
    };
    // `RefCell` needs no not-built row: every method of the type is built, the
    // counter is a `Cell<isize>` field the splice reads and writes, and the guards
    // are ordinary structs with a `Deref` the checker walks. The guards are recorded
    // as builtin rows where the prelude's other builtins are (`busty-resolve`), so
    // the backend can release their count in the guard's glue.
    let mut not_built: Vec<(busty_store::DefId, &'static str, &'static str, &'static str)> = Vec::new();
    if manually_drop != 0 {
        if let Some(def) = res.method(manually_drop, "into_inner").map(|method| method.def) {
            not_built.push((def, "ManuallyDrop", "into_inner", "handing the payload out by value, a move out of a generic struct this build does not lower"));
        }
    }
    // `RwLock` needs no not-built row either, for the reason `RefCell` needs none
    // above: its two sides are one word and the loop that takes them is written in
    // the prelude, and the guards are ordinary structs whose release is the word
    // given back in the guard's glue. What a program that contends meets is the spin
    // rustc's blocking call stands in for, not a refusal.
    // `Duration`'s arithmetic. Their bodies name an intrinsic with no emission, but
    // what a program meets is this table: the call is refused with the method's own
    // name, because a `checked_add` that answered with an invented saturation point
    // is worse than one that refuses.
    let duration = spliced("time").ok().flatten().map(|time| item(Some(time), "Duration", true)).unwrap_or(0);
    if duration != 0 {
        for (name, why) in [
            ("checked_add", "duration arithmetic, whose overflow this build does not model"),
            ("checked_sub", "duration arithmetic, whose underflow this build does not model"),
            ("saturating_add", "duration arithmetic, whose saturation point this build does not model"),
            ("saturating_sub", "duration arithmetic, whose floor this build does not model"),
            ("saturating_mul", "duration arithmetic, whose saturation point this build does not model"),
            ("as_millis", "a duration in whole milliseconds, which is a `u128` this build does not read out"),
            ("as_micros", "a duration in whole microseconds, which is a `u128` this build does not read out"),
            ("as_nanos", "a duration in whole nanoseconds, which is a `u128` this build does not read out"),
            ("as_secs_f64", "a duration as a float, whose rounding this build does not model"),
            ("as_secs_f32", "a duration as a float, whose rounding this build does not model"),
        ] {
            if let Some(def) = res.method(duration, name).map(|method| method.def) {
                not_built.push((def, "Duration", name, why));
            }
        }
    }
    // `CString`'s surface that needs a type this build cannot hand out. The
    // bodies name `__busty_cstring_not_built`, but what a program meets is this
    // table: the call is refused with the method's own name, because a `&CStr`
    // invented here would be a value rustc's is not.
    if cstring != 0 {
        for (name, why) in [
            ("as_c_str", "a `&CStr` view, which needs a value of a type this build declares as having no size"),
            ("from_raw", "a `CString` rebuilt from a raw pointer, which needs `Vec::from_raw_parts` and a length the pointer no longer carries"),
            ("from_vec_unchecked", "a `CString` built from an unchecked buffer, whose length the caller's promise is about"),
        ] {
            if let Some(def) = res.method(cstring, name).map(|method| method.def) {
                not_built.push((def, "CString", name, why));
            }
        }
    }
    // `SystemTime`'s clock reads. The surface a crate reaches is the shape and the
    // distance between two readings; anything that would have to ask the machine
    // what time it is refuses by name, because a made-up reading is a program built
    // from an answer rustc never gives.
    let system_time = spliced("time").ok().flatten().map(|time| item(Some(time), "SystemTime", true)).unwrap_or(0);
    if system_time != 0 {
        for (name, why) in [
            ("now", "a reading of the machine's clock, which this build does not take"),
            ("elapsed", "a reading of the machine's clock, which this build does not take"),
            ("checked_sub", "a subtraction that can reach before the epoch, which this build does not model"),
        ] {
            if let Some(def) = res.method(system_time, name).map(|method| method.def) {
                not_built.push((def, "SystemTime", name, why));
            }
        }
    }
    let str_eq = item(ffi_mod, "__busty_str_eq", false);
    let path_exists = item(path_mod, "__busty_path_exists", false);
    let path_is_dir = item(path_mod, "__busty_path_is_dir", false);
    let path_is_file = item(path_mod, "__busty_path_is_file", false);
    let process_exit = item(process_mod, "__busty_process_exit", false);
    // The exit `main`'s `Err` reports through, beside the rest of the always
    // surface: a crate that returns a `Result` from `main` need never name
    // `process`, which is only spliced when the crate's text asks for it.
    let termination = spliced("termination").ok().flatten();
    let termination_exit = item(termination, "__busty_exit", false);
    // The `alloc` crate's raw leaves: a module the driver splices, not part of
    // `std`, so it is looked up from the crate root. Absent when the build used a
    // hand-written prelude (a unit test), and the three are then simply not
    // registered.
    let alloc_raw = module(0, "__busty_alloc_crate")
        .and_then(|alloc| module(alloc, "alloc"))
        .map(|alloc_alloc| {
            [
                item(Some(alloc_alloc), "__busty_raw_alloc", false),
                item(Some(alloc_alloc), "__busty_raw_dealloc", false),
                item(Some(alloc_alloc), "__busty_raw_alloc_error", false),
            ]
        });
    drop(item);
    // The `core` crate's own `from_utf8_unchecked`, looked up after `item` is
    // dropped so the miss can be reported in one place below. Same pattern as
    // the `alloc` leaves above: absent in a hand-written prelude (a unit test).
    // `core::str` is spliced only into a crate that reaches it, so a missing module is the
    // demand rule's answer. A module that *is* there without the item is this compiler's own
    // fault, which is what this reports.
    let core_str_module = module(0, "core").and_then(|core| module(core, "str"));
    let core_from_utf8_unchecked =
        core_str_module.and_then(|core_str| res.lookup_value(store, core_str, "from_utf8_unchecked"));
    if core_str_module.is_some() && core_from_utf8_unchecked.is_none() {
        missing.push("from_utf8_unchecked in `core::str`".to_owned());
    }
    // `EscapeDebug`'s one escape question, beside `from_utf8_unchecked` and for the
    // same reason: a crate that never reaches `core::str` has no module to look in,
    // and a module that is there without this function is this compiler's fault.
    let str_escape_kind = core_str_module.and_then(|core_str| res.lookup_value(store, core_str, "__busty_escape_kind"));
    if core_str_module.is_some() && str_escape_kind.is_none() {
        missing.push("__busty_escape_kind in `core::str`".to_owned());
    }
    if !missing.is_empty() {
        for name in missing {
            diags.not_built(span, &format!("the prelude item `{name}`, which did not register"));
        }
        return false;
    }

    let variants = |def: busty_store::DefId, name: &str| {
        res.adt(def).and_then(|adt| adt.variants.iter().position(|variant| variant.name == name))
    };
    let (Some(ok_variant), Some(err_variant), Some(some_variant)) =
        (variants(result, "Ok"), variants(result, "Err"), variants(option, "Some"))
    else {
        diags.not_built(span, "a prelude enum has no `Ok`/`Err`/`Some` variant");
        return false;
    };
    let method = |self_def: busty_store::DefId, name: &str| res.method(self_def, name).map(|method| method.def);
    let routines = [
        (split, "next", Intrinsic::SplitNext),
        (split_by, "next", Intrinsic::SplitPredNext),
        (lines, "next", Intrinsic::LinesNext),
        (command, "new", Intrinsic::CommandNew),
        (command, "arg", Intrinsic::CommandArg),
        (command, "args", Intrinsic::CommandArgs),
        (command, "env", Intrinsic::CommandEnv),
        (command, "output", Intrinsic::CommandOutput),
        (command, "stdin", Intrinsic::CommandStdin),
        (command, "stdout", Intrinsic::CommandStdout),
        (command, "stderr", Intrinsic::CommandStderr),
        (command, "status", Intrinsic::CommandStatus),
        (command, "env_remove", Intrinsic::CommandEnvRemove),
        (exit_status, "code", Intrinsic::ExitStatusCode),
        (exit_status, "success", Intrinsic::ExitStatusSuccess),
        (file, "open", Intrinsic::FileOpen),
        (file, "create", Intrinsic::FileCreate),
        (file, "read", Intrinsic::FileRead),
        (file, "write", Intrinsic::FileWrite),
        (file, "seek", Intrinsic::FileSeek),
        (metadata, "len", Intrinsic::MetadataLen),
        (metadata, "is_file", Intrinsic::MetadataIsFile),
        (metadata, "is_dir", Intrinsic::MetadataIsDir),
        (dir_entry, "file_name", Intrinsic::DirEntryFileName),
        (error, "kind", Intrinsic::ErrorKindOf),
        (utf8_error, "valid_up_to", Intrinsic::Utf8ValidUpTo),
    ];
    let mut intrinsics: Vec<(busty_store::DefId, u8)> = vec![
        (cell_get, Intrinsic::CellGet.code()),
        (cell_set, Intrinsic::CellSet.code()),
        (fs_metadata, Intrinsic::FsMetadata.code()),
        (fs_create_dir, Intrinsic::FsCreateDir.code()),
        (fs_remove_dir, Intrinsic::FsRemoveDir.code()),
        (str_error, Intrinsic::StrError.code()),
        (fs_create_dir_all, Intrinsic::FsCreateDirAll.code()),
        (fs_remove_file, Intrinsic::FsRemoveFile.code()),
        (fs_write, Intrinsic::FsWrite.code()),
        (fs_read_dir, Intrinsic::FsReadDir.code()),
        (dir_close, Intrinsic::ReadDirClose.code()),
        (fs_close, Intrinsic::FileClose.code()),
        (str_from_utf8, Intrinsic::StrFromUtf8.code()),
        (str_from_utf8_unchecked, Intrinsic::StrFromUtf8Unchecked.code()),
        (core_from_utf8_unchecked.unwrap_or(0), Intrinsic::StrFromUtf8Unchecked.code()),
        (env_var_os, Intrinsic::EnvVarOs.code()),
        (cpu_feature, Intrinsic::CpuFeature.code()),
        (env_args_os, Intrinsic::ArgsOs.code()),
        (env_current_dir, Intrinsic::CurrentDir.code()),
        (thread_join, Intrinsic::ThreadJoin.code()),
        (thread_start, Intrinsic::ThreadStart.code()),
        (thread_sleep, Intrinsic::ThreadSleep.code()),
        (parallelism, Intrinsic::AvailableParallelism.code()),
        (str_eq, Intrinsic::StrEq.code()),
        (process_exit, Intrinsic::ProcessExit.code()),
        (command_free, Intrinsic::CommandDrop.code()),
        (termination_exit, Intrinsic::ProcessExit.code()),
        (path_exists, Intrinsic::PathExists.code()),
        (str_escape_kind.unwrap_or(0), Intrinsic::EscapeKind.code()),
        (path_is_dir, Intrinsic::PathIsDir.code()),
        (path_is_file, Intrinsic::PathIsFile.code()),
        (slice_from_raw_parts, Intrinsic::SliceFromRawParts.code()),
    ]
    .into_iter()
    // A pair whose item was not spliced names no def, and a def of zero is not a
    // row: registration is for items that exist.
    .filter(|(def, _)| *def != 0)
    .collect();
    if let Some([raw_alloc, raw_dealloc, raw_alloc_error]) = alloc_raw {
        intrinsics.push((raw_alloc, Intrinsic::RawAlloc.code()));
        intrinsics.push((raw_dealloc, Intrinsic::RawDealloc.code()));
        intrinsics.push((raw_alloc_error, Intrinsic::RawAllocError.code()));
    }
    for (self_def, name, intrinsic) in routines {
        // A method of an item the crate does not reach has no def to register, and
        // absent is not missing: nothing can call it, so nothing is owed a row.
        if self_def == 0 {
            continue;
        }
        let Some(def) = method(self_def, name) else {
            diags.not_built(span, &format!("the prelude method `{name}`, which did not register"));
            ok = false;
            continue;
        };
        intrinsics.push((def, intrinsic.code()));
    }
    if !ok {
        return false;
    }

    res.builtins.assoc_value_fns.extend(assoc_value_fns);
    store.prelude = Some(busty_store::Prelude {
        result,
        option,
        file,
        metadata,
        dir_entry,
        read_dir,
        error,
        error_kind,
        seek_from,
        utf8_error,
        split,
        split_by,
        lines,
        parse_error,
        parse_float_error,
        parse_float,
        from_str,
        command,
        output,
        exit_status,
        stdio,
        thread_spawn,
        os_string,
        os_str,
        path,
        path_buf,
        cstring,
        maybe_uninit,
        ok: ok_variant as u32,
        err: err_variant as u32,
        some: some_variant as u32,
        fp_category,
        from_str_radix,
    });
    store.intrinsics = intrinsics;
    store.not_built = not_built;
    // `CString::new`'s parameter is rustc's `Into<Vec<u8>>`: the same argument
    // rule `fs::write`'s `AsRef<[u8]>` gets, and the checker reads a `Vec<u8>`
    // there too, which `fs_write` never sees.
    let bytes_view = match res.method(cstring, "new").map(|method| method.def) {
        Some(cstring_new) if cstring_new != 0 => vec![(fs_write, 1), (cstring_new, 0)],
        _ => vec![(fs_write, 1)],
    };
    store.bytes_view = bytes_view;
    // `core::ffi::CStr` is the one type in this build whose body has no size.
    // rustc spells it as a slice of `c_char` behind a reference, which is a body
    // this build has no declaration for, so the driver says it:
    // a reference to it is then the wide pointer rustc's is, and its own size
    // queries are refused rather than answered.
    if let Some(layout) = res.layouts.get_mut(cstr) {
        layout.no_size = true;
    }
    // `OsStr` is the borrowed unsized form of `OsString`, as rustc's is: its
    // bytes belong to whoever made them, and a `&OsStr` is that place's address
    // beside its length. Every method on it is a view of those two words
    // (`__busty_text` below), so the body needs no size and nothing here can be
    // built by value.
    if let Some(layout) = res.layouts.get_mut(os_str) {
        layout.no_size = true;
    }
    // `Path` is the borrowed unsized form of `PathBuf`, on the same rule: a path's
    // text belongs to whoever made it, a `&Path` is that address beside its length,
    // and every method on it reads the pair through `__busty_text`. It is what lets
    // `Path::new` borrow — clap_builder's `impl AsRef<Path> for OsStr` hands it a
    // `&OsStr` and returns the answer as a `&Path` — so the body needs no size and
    // nothing here can be built by value.
    if let Some(layout) = res.layouts.get_mut(path) {
        layout.no_size = true;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reservation that is not the text's own length grows the buffer once more,
    /// and the over-allocation stays resident for the whole compile: 82 bytes short
    /// cost 75 kB of the peak, and a hand-written byte count went stale on a merge
    /// within the hour. The sum is what ships, and this is the test that keeps it
    /// the sum.
    #[test]
    fn the_splice_reserves_exactly_the_text_it_writes() {
        for demanded in [&DEMANDED[..], &DEMANDED[..0], &DEMANDED[..3]] {
            let mut text = String::new();
            splice_text(&mut text, demanded, false, false, false);
            assert_eq!(text.capacity(), text.len(), "the splice reserved {} bytes for {} of text", text.capacity(), text.len());
        }
    }

    /// A dependent's own words decide the splice, and an image supplies the ones a
    /// record spells: `std::ffi::CString` as a self type keeps `ffi` for a crate
    /// whose text is `fn main() {}`. Without it the record was withheld and warned
    /// about for a type the dependent could have named.
    #[test]
    fn an_images_paths_demand_the_surface_they_name() {
        let image = |path: &str| {
            let mut index = busty_meta::MetaIndex::default();
            index.trait_methods.push(busty_meta::MetaTraitMethod {
                impl_ix: None,
                trait_path: "dep::ItsTrait".to_owned(),
                self_ty: path.to_owned(),
                name: "to_something".to_owned(),
                symbol: "sym".to_owned(),
                type_params: Vec::new(),
                receiver: busty_meta::MetaReceiver::Ref,
                params: Vec::new(),
                ret: busty_meta::MetaTy::Primitive("usize".to_owned()),
                unsafety: false,
                sized_self: false,
            });
            busty_resolve::Externs { crates: vec![("dep".to_owned(), index)], dependencies: Vec::new(), body_files: Default::default(), proc_macro_crates: Vec::new() }
        };
        let nothing = busty_resolve::Externs { crates: Vec::new(), dependencies: Vec::new(), body_files: Default::default(), proc_macro_crates: Vec::new() };
        assert_eq!(image_demand(&nothing), Vec::<&str>::new());
        assert_eq!(image_demand(&image("std::ffi::CString")), ["ffi"]);
        // A path the crate's own records carry, or one inside a module that is always
        // spliced, is not a fragment: only a shipped root names one.
        assert!(image_demand(&image("dep::ItsType")).is_empty());
        assert!(image_demand(&image("core::fmt::Formatter")).is_empty());
    }

    /// `std::rc` is demand-only, and its two halves are one decision: the module
    /// itself, and the floor's `alloc::rc` re-export that names it. A crate that
    /// never writes `Rc` or `Weak` gets neither, and a crate that writes one gets
    /// both — the second direction is the one that broke twice before this test.
    #[test]
    fn the_rc_surface_is_spliced_only_for_a_crate_that_names_it() {
        let without = source(&[]);
        assert!(!without.contains("fn __busty_weak_upgrade"), "`rc` was spliced for a crate that names nothing");
        let with = source(&["rc"]);
        assert!(with.contains("pub struct Rc<T: ?Sized>"), "`rc` is in the demand list but its text did not splice");
        assert!(with.contains("pub struct Weak<T>"), "`rc` spliced without `Weak`");
        assert!(with.len() > without.len());
    }

    /// A fragment of `impl` blocks has no `pub struct` to declare, so the demand
    /// rule learns what it serves from its `pub use` line: `core_num_ops` carries
    /// `Wrapping` and `Saturating` and nothing else, and a crate that names neither
    /// must not pay its 84 rows.
    #[test]
    fn a_fragment_of_impls_is_demanded_by_the_names_its_pub_use_serves() {
        let mut words = std::collections::HashSet::new();
        collect_words("fn main() { println!(\"hi\"); }", &mut words);
        let quiet = demanded_by(&words, "");
        assert!(!quiet.contains(&"core_num_ops"), "the impl fragment was kept for a crate that names nothing");

        let mut words = std::collections::HashSet::new();
        collect_words("use std::num::Wrapping;\nfn main() { let _ = Wrapping(1u8); }", &mut words);
        assert!(demanded_by(&words, "").contains(&"core_num_ops"), "`Wrapping` did not demand its impls");

        // The other half of the pair, through the path a crate writes it by.
        let mut words = std::collections::HashSet::new();
        collect_words("use core::num::Saturating;\n", &mut words);
        assert!(demanded_by(&words, "").contains(&"core_num_ops"), "`Saturating` did not demand its impls");

        // And the fragment really is the one that carries them.
        let with = source(&["core_num_ops"]);
        assert!(with.contains("impl core::ops::Add for Wrapping<$int>"), "the operators are not in the fragment");
        assert!(with.contains("wrapping_unsigned!(u8);"), "the unsigned widths are not instantiated");
        assert!(with.contains("saturating_signed!(isize);"), "the signed widths are not instantiated");
        assert!(with.contains("pub use crate::core::num::{Saturating, Wrapping};"), "the fragment does not declare what it serves");
        let without = source(&[]);
        assert!(!without.contains("impl core::ops::Add for Wrapping<$int>"), "the operators spliced for a crate that names nothing");
    }

    /// `std::num` re-exports `core::num`, and the re-export is one `pub use` line:
    /// a width the line drops resolves at `core::num` and refuses at `std::num`,
    /// and a crate that writes the second spelling cannot see the difference until
    /// it is told the item is not built. `serde_core` writes
    /// `impl Serialize for num::$T` over all twelve (`src/ser/impls.rs`), so one
    /// missing name is eight refusals. `NonZeroU8` was the width the line left out.
    /// Both sides are read from the text that ships — the widths the transcription
    /// generates and the names the re-export line binds — so a widened family is
    /// covered the same day rather than by a second transcription in a test.
    #[test]
    fn the_std_num_reexport_binds_every_nonzero_width() {
        let (_, num) = fragments().iter().find(|(name, _)| *name == "num").expect("the `std::num` fragment");
        let text = num.with(|text| text.to_owned());
        let bound: Vec<&str> = text
            .lines()
            .map(str::trim_start)
            .filter(|line| line.starts_with("pub use crate::core::num::{"))
            .flat_map(re_exported_names)
            .collect();
        assert!(bound.contains(&"Wrapping"), "the re-export line was not read at all: {bound:?}");

        let widths: Vec<&str> = crate::pipeline::CORE_NUM()
            .lines()
            .map(str::trim_start)
            .skip_while(|line| !line.starts_with("nonzero_integers! {"))
            .skip(1)
            .take_while(|line| !line.starts_with('}'))
            .filter_map(|line| line.strip_suffix(','))
            .filter_map(|line| line.split('(').next())
            .collect();
        assert_eq!(widths.len(), 12, "the family is twelve widths, read {}", widths.len());
        for width in widths {
            assert!(bound.contains(&width), "`core::num::{width}` is built and `std::num` does not re-export it");
        }
    }

    /// The two halves of the `std::rc` decision — the `"rc"` fragment and the
    /// floor's `alloc::rc` re-export — are answered by one scan of what the crate
    /// wrote. Asked by text and not by file name: the stdin root is `<stdin>`, so a
    /// scan that filtered names read nothing at all for a crate piped in, and `Rc`
    /// was invisible to it.
    #[test]
    fn names_scalar_rows_reads_the_names_its_rows_answer() {
        // The keys come out of the text, so a row added to the block is a key the
        // same day: `Clone`, `Default` and `Hash` are the three trait positions.
        let keys = declared_row_names(crate::pipeline::CORE_SCALAR_ROWS());
        for key in ["Clone", "Default", "Hash", "clone", "default", "hash"] {
            assert!(keys.contains(&key), "the scalar rows define `{key}` and it is not a key");
        }
        // A crate that writes one of them keeps the rows; one that writes none is
        // `hello`, which is why the block is spliced conditionally at all.
        assert!(names_scalar_rows(std::iter::once("#[derive(Clone)]\nstruct S;\n")));
        assert!(names_scalar_rows(std::iter::once("fn f() -> u8 { u8::default() }\n")));
        assert!(names_scalar_rows(std::iter::once("use std::hash::Hasher;\nfn g(s: &mut u8) {}\n")));
        assert!(!names_scalar_rows(std::iter::once("fn main() { println!(\"hello\"); }\n")));
        // Eager the safe way: a local that happens to be called `hash` keeps them.
        assert!(names_scalar_rows(std::iter::once("fn main() { let hash = 1; println!(\"{}\", hash); }\n")));
        // A crate that reaches `core::cell` does *not* keep them by this scan: the
        // name the rows answer is in the fragment's own `Cell::take` body, which the
        // crate never writes. That demand is the closure's — see
        // `fragment_bodies_reach_scalar_rows` and its test — so naming `Cell` here
        // would be the special case the closure replaced.
        assert!(!names_scalar_rows(std::iter::once("use std::cell::Cell;\nfn main() { let c = Cell::new(1u8); }\n")));
        assert!(!names_scalar_rows(std::iter::once("fn f(c: &core::cell::Cell<u8>) { c.take(); }\n")));
        assert!(!names_scalar_rows(Vec::new().into_iter()));
    }

    #[test]
    fn names_rc_reads_the_crate_text_whatever_the_file_is_called() {
        assert!(names_rc(std::iter::once("use std::rc::Rc;\nfn main() {}\n")));
        assert!(names_rc(std::iter::once("fn f(_: &Weak<u64>) {}\n")));
        // proc-macro2's spelling at `src/marker.rs:1`, which is why the `alloc`
        // re-export exists at all.
        assert!(names_rc(std::iter::once("use alloc::rc::Rc;\nfn main() {}\n")));
        assert!(!names_rc(std::iter::once("fn main() { println!(\"hi\"); }\n")));
        // A crate is every file it pulled in, not only its root.
        assert!(names_rc(["fn main() {}", "fn g() -> Weak<u8> { todo!() }"].into_iter()));
        assert!(!names_rc(Vec::new().into_iter()));
    }

    /// The demand key for `core::fmt`'s `Debug` builders and `pad` is the trait and
    /// the attribute, never the method names: a derive's body is written by the
    /// compiler, so a crate that writes `#[derive(Debug)]` names none of
    /// `debug_struct`, `field` or `finish`, and a key that asked for those lost the
    /// sink its own generated body calls. A proc-macro derive is why the attribute
    /// alone is a key: the body it expands to comes from another crate and is in no
    /// text this scan reads.
    #[test]
    fn the_debug_builders_are_demanded_by_the_trait_and_the_attribute_not_the_method_names() {
        use crate::prelude::names_debug;
        assert!(names_debug(std::iter::once("#[derive(Debug)]\nstruct S { a: u8 }\n")));
        assert!(names_debug(std::iter::once("use core::fmt::Debug;\n")));
        assert!(names_debug(std::iter::once("impl core::fmt::Debug for S { }\n")));
        // A proc-macro derive: the body it expands to is not in this text.
        assert!(names_debug(std::iter::once("#[derive(hello_derive::Greeting)]\nstruct S;\n")));
        // A hand-written body names the methods, and `Display`'s leaf is `pad`.
        assert!(names_debug(std::iter::once(
            "fn fmt(&self, f: &mut Formatter) -> Result {\n    f.debug_struct(\"S\").finish()\n}\n"
        )));
        assert!(names_debug(std::iter::once(
            "impl Display for Word {\n    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {\n        f.pad(\"abc\")\n    }\n}\n"
        )));
        // A body that holds a builder in a `let` names the type, and nothing else.
        assert!(names_debug(std::iter::once("let mut b: DebugList = f.debug_list();\n")));
        // A `fn main()` reaches none of them, and neither does prose: a comment that
        // names the trait and a literal that spells a derive are not references
        // (#683's rule).
        assert!(!names_debug(std::iter::once("fn main() { println!(\"hello, rustc\"); }\n")));
        assert!(!names_debug(std::iter::once("// the `Debug` builders and `pad`\nfn main() {}\n")));
        assert!(!names_debug(std::iter::once("fn main() { let s = \"derive(Debug)\"; }\n")));
        assert!(!names_debug(std::iter::once("fn main() { let padding = 1; let derived = 2; }\n")));
        // A `'` that opens a lifetime is not a character literal, so the code after
        // it is still read: over-keeping costs bytes, under-keeping refuses a program.
        assert!(names_debug(std::iter::once("fn f<'a>(x: &'a str) -> core::fmt::Debug { }\n")));
    }

    /// A fragment offers what a `pub use` binds, not the path it names. Read only
    /// through `pub struct`-shaped lines, a fragment whose public face is
    /// re-exports declared nothing, so the demand scan that keeps or drops it could
    /// not see the one name a crate writes.
    #[test]
    fn a_re_export_declares_the_name_it_binds() {
        // The shapes the floor writes: a bare path, a brace list (with `self`), an
        // alias, and a path with no braces at all.
        let text: &'static str = "pub use crate::core::marker::PhantomData;\n\
             pub use crate::core::mem::{align_of, ManuallyDrop, MaybeUninit};\n\
             pub use crate::std::option::Option as UpgradeResult;\n\
             pub use crate::core::marker::{self, Copy};\n";
        let names = declared_names(text);
        for expected in ["PhantomData", "align_of", "ManuallyDrop", "MaybeUninit", "UpgradeResult", "marker", "Copy"] {
            assert!(names.contains(&expected), "`{expected}` is bound by the text but not declared: {names:?}");
        }
        // A comment is not a declaration, and a `//@optional` marker beside a
        // statement changes nothing about what that statement binds.
        let commented: &'static str = "// pub use crate::core::path::Path;\n\
             pub use crate::core::fmt::Debug; //@optional\n";
        let names = declared_names(commented);
        assert!(names.contains(&"Debug"), "a `//@optional` marker hid the statement beside it: {names:?}");
        assert!(!names.contains(&"Path"), "a commented-out re-export was read as a declaration");
    }

    /// The demand scan is what the test above protects, in the direction that
    /// matters: a crate that writes a re-exported name keeps the fragment, and a
    /// crate that writes something else does not.
    #[test]
    fn a_crate_naming_a_re_export_keeps_its_fragment() {
        let fragment: &'static str = "pub use crate::core::marker::PhantomData;\n";
        let mut words: std::collections::HashSet<&str> = std::collections::HashSet::new();
        words.insert("PhantomData");
        assert!(declared_names(fragment).iter().any(|declared| words.contains(declared)));
        let mut other: std::collections::HashSet<&str> = std::collections::HashSet::new();
        other.insert("println");
        assert!(!declared_names(fragment).iter().any(|declared| other.contains(declared)));
    }

    /// A path written in prose is not a reference. The floor explains its
    /// divergences by naming the path they are about — ``// `std::process::exit` is
    /// this build's `__busty_exit` `` — and a scan that read those sentences as
    /// references kept `process` (and the `ffi` import `process` itself writes)
    /// spliced into every crate: 551 lines of surface that a three-line `fn main()`
    /// parsed and laid out on every compile because a comment talked about them.
    #[test]
    fn a_comment_or_a_literal_names_no_module_and_keeps_no_fragment() {
        // The two-line repro (BUST-352): one program, and the same program with a
        // comment that names five modules. The comment is prose about the code, and a
        // case's `//` header is the same prose — which is how a header kept the
        // fragment its program needed and a corpus case read green by hand and red
        // through the rig. A literal is prose for the same reason: nothing in either
        // is something a compile resolves.
        let mut words = std::collections::HashSet::new();
        collect_words(
            "// process io fs, and `std::path::Path` in a sentence\nfn main() { println!(\"x\"); }\n",
            &mut words,
        );
        assert!(demanded_by(&words, "").is_empty(), "{words:?}");

        let mut words = std::collections::HashSet::new();
        collect_words("fn main() { let s = \"process io fs\"; println!(\"{}\", s); }\n", &mut words);
        assert!(!words.contains("process"), "{words:?}");
        assert!(demanded_by(&words, "").is_empty(), "{words:?}");

        // The same word written as code is the reference the rule is about, and the
        // scan stays eager about it: a local named `process` keeps `process`.
        let mut words = std::collections::HashSet::new();
        collect_words("fn main() { let process = 1; println!(\"{}\", process); }\n", &mut words);
        assert!(demanded_by(&words, "").contains(&"process"), "{words:?}");
    }

    #[test]
    fn a_path_in_a_comment_keeps_no_module() {
        assert!(!names_module("// `std::process::exit` is a sentence\n", "process"));
        assert!(!names_module("/// `crate::std::ffi::OsString`, in a doc comment\n", "ffi"));
        // The same path in code is the reference the rule is about.
        assert!(names_module("pub use crate::std::process::Command;\n", "process"));
        // A path inside a literal is prose too, and so is the rest of the line after
        // a `//` that the literal opened: neither keeps a module.
        assert!(!names_module("let p = \"crate::std::path::Path\";\n", "path"));
        // A `'` that opens a lifetime is not a character literal, so the code after
        // it is still read: over-keeping costs bytes, under-keeping refuses a program.
        assert!(names_module("pub fn f<'a>(x: &'a str) -> crate::std::os::unix::X;\n", "os"));
    }

    /// The demand scan's input is the crate's own files, taken by id. A root read
    /// from stdin is named `<stdin>`, so a rule that filtered the map's names — or
    /// that read a path — saw no text for such a crate and kept only the modules
    /// the floor names. The two files here are the whole question: one named in
    /// angle brackets, one a path, and both are the crate.
    #[test]
    fn crate_words_reads_every_file_the_crate_is_named_by_id() {
        let mut sources = busty_span::SourceMap::new();
        let stdin = sources.add("<stdin>", "use std::path::Path;\nfn main() { let _ = Path::new(\"x\"); }\n").expect("one file");
        let module = sources.add("shapes.rs", "pub struct Weak<T>(T);\n").expect("two files");
        let words = crate_words(&sources, &[stdin, module]).expect("both texts are held");
        assert!(words.contains("Path"), "the stdin root's words are missing: {words:?}");
        assert!(words.contains("Weak"), "the mod file's words are missing: {words:?}");
        let demanded = demanded_by(&words, "");
        assert!(demanded.contains(&"path"), "`std::path` was not demanded by a crate that wrote `Path`");
        // A crate file whose text the map no longer holds cannot be scanned, and the
        // caller splices the superset rather than a subset that would refuse.
        sources.drop_text(stdin);
        assert!(crate_words(&sources, &[stdin, module]).is_none());
    }

    /// A name in the demand list that no fragment answers would silently splice
    /// nothing; a fragment that is neither always-on nor demandable would splice
    /// always while looking optional.
    /// The floor's comment strip keeps every line that is code, including a line
    /// that *looks* like a comment because it sits inside a string.
    #[test]
    fn a_comment_strip_keeps_strings_and_drops_prose() {
        let text = concat!(
            "// a comment\n",
            "    /// doc prose\n",
            "let url = \"http://example.invalid/a//b\"; // trailing\n",
            "let raw = r#\"line one\n",
            "// not a comment: it is inside the raw string\n",
            "line three\"#;\n",
            "let escaped = \"a quote: \\\" then // still text\";\n",
            "// last comment\n",
        );
        let mut out = String::new();
        push_without_comment_lines(&mut out, text);
        assert!(!out.contains("doc prose"), "a doc-comment line survived: {out:?}");
        assert!(!out.contains("a comment\n"), "a comment line survived: {out:?}");
        assert!(out.contains("\"http://example.invalid/a//b\""), "a string was cut: {out:?}");
        assert!(out.contains("// not a comment: it is inside the raw string"), "a raw string line was cut: {out:?}");
        assert!(out.contains("then // still text"), "an escaped quote broke the scan: {out:?}");
        assert!(!out.contains("last comment"), "a trailing comment survived: {out:?}");
        assert_eq!(without_comment_lines_len(text), out.len(), "the length and the append disagree");
    }

    #[test]
    fn every_demand_name_is_a_fragment_and_every_fragment_says_whether_it_is_demanded() {
        for name in DEMANDED {
            assert!(fragments().iter().any(|(fragment, _)| *fragment == name), "`{name}` names no fragment");
        }
        for (name, _) in fragments() {
            assert!(
                name.is_empty() || DEMANDED.contains(name),
                "fragment `{name}` is neither always-on nor in the demand list"
            );
        }
        // The omitted list names a module by reading the fragment's own text, so a
        // fragment that declares its module under another name would be recorded
        // against a name the tree does not have — and the resolver would never see
        // the module it left out.
        for name in DEMANDED {
            let body = fragments().iter().find(|(fragment, _)| *fragment == name).expect("checked above").1;
            // `text` is the one fragment whose demand name is not its module's: `str` is
            // a word every crate writes, so the flag is `text` while `omitted` records the
            // module the text declares, which is the resolver's question.
            let want = if name == "text" { "str" } else { name };
            let first: Option<String> = body.with(|text| declared_modules(text).first().map(|module| (*module).to_owned()));
            assert_eq!(first.as_deref(), Some(want), "the `{name}` fragment's first module");
        }
    }
}


