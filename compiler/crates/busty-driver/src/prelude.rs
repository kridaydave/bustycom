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
use busty_syntax::{Frontend, ItemTree, ParsedFile};

/// Where the prelude's own diagnostics point: a file of its own, so a defect in
/// it cannot be mistaken for a defect in the program being compiled.
pub const FILE_NAME: &str = "<std>";

/// Append `text` to `into` with its comment-only lines dropped.
///
/// The spliced floor is 122 kB of text and a quarter of its lines are prose that
/// documents this compiler to itself; a crate parses every one of them on every
/// compile, and the page peak a compile pays is about 0.45 kB per spliced line.
/// Comments stay in the source, where they are read by people; the copy a compile
/// reads leaves them behind.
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
const ALWAYS_0: &str = r#"pub mod std {
// The `core::fmt` floor is its own synthesised source; a program reaches it
// through `std::fmt` exactly as it reaches rustc's.
pub use crate::core::fmt;
"#;

const CMP_REEXPORT: &str = r#"pub use crate::core::cmp;
"#;

const ALWAYS_1: &str = r#"// `std::ops` is rustc's re-export of `core::ops`, and the range surface and
// `Bound` live there: without it `std::ops::Range` resolved to a floor module
// with nothing in it while `core::ops::Range` worked, which is a wall no
// crate can see the shape of (`serde_core` asks for `Bound` through it).
"#;

const OPS_REEXPORT: &str = r#"pub use crate::core::ops;
"#;

const ALWAYS_2: &str = r#"// `std::any` is rustc's re-export of `core::any`, so `std::any::TypeId` and
// `core::any::TypeId` are one type at two spellings. The module is declared in
// `core`'s own source; re-exporting it keeps the two paths one def.
pub use crate::core::any;
pub use crate::core::hash;
pub use crate::core::marker;
pub use crate::core::iter;
// `std::usize` / `std::isize` are rustc's re-exports of `core`'s two modules, and
// those two modules are in the always-spliced floor (`CORE_PRELUDE_AFTER_PTR`), so
// their re-exports are always here. The other twelve primitives' modules are
// `CORE_PRIM_MODULES`'s, spliced on demand, and so are their re-exports
// (`"prim_modules"` at the end of this surface).
pub use crate::core::usize;
pub use crate::core::isize;
// `std::ptr`'s re-export goes in the `"ptr"` fragment's decision with the
// floor's `CORE_PTR`, for the reason `std::arch`'s does: an always-present
// `pub use crate::core::ptr;` is an import no crate asked for, and it keeps the
// non-null wrapper and the module's free functions in every crate's parse.
// `std::arch` is the path a crate spells the vector modules by, and rustc's
// `std` carries it as a re-export of `core::arch` — one declaration reached by
// two names, not two copies of it. It is not spliced here: it goes in the
// `"arch"` fragment at the end of this surface, because an always-present
// `pub use crate::core::arch;` keeps 266 lines of vector types in every crate's
// parse, and this re-export and the floor's `CORE_ARCH` are one decision.
// `std::convert` is rustc's re-export of `core::convert`, and a crate spells
// `Infallible` through either. The module is declared rather than the item
// re-exported bare, because a floor module with no items refuses a name the
// crate spelled correctly (`std::convert::Infallible` was `BUSTY002` while
// `core::convert::Infallible` worked, the same split `core::sync::atomic`
// had). `AsRef`/`AsMut` still reach this module through resolve's builtin
// trait table, which is consulted before an item lookup.
pub mod convert {
pub use crate::core::convert::Infallible;
}
/// `std::panic::Location`: where a caller stood. rustc fills the fields from
/// the call site; this build carries the same three parts and never fills them,
/// because a panic here records no caller — the divergence `#[track_caller]`
/// already carries ("this build's panics carry no caller location").
pub mod panic {
// rustc declares the two unwind markers in `core::panic` and re-exports
// them here, so one declaration answers both spellings.
pub use crate::core::panic::{RefUnwindSafe, UnwindSafe};
// `catch_unwind`'s leaves, in the `__busty_` kernel: the checkpoint is
// a `setjmp` the backend emits over a record it lays out; the hook is
// rustc's `panic_any` shape with no payload a caller can read, because
// this build's panics carry text and not a payload. Neither is called
// as source: the checker rewrites a `catch_unwind` call into the
// checkpoint form, and these register the leaves it lowers to.
pub struct CatchCheckpoint {
pub env: __ptr<u8>,
pub active: i64,
}
pub fn __busty_catch_set(cp: &mut CatchCheckpoint) -> i64 {
loop {}
}
pub fn __busty_catch_disarm(cp: &mut CatchCheckpoint) {
loop {}
}
pub struct Location<'a> {
file: &'a str,
line: u32,
column: u32,
}
// No `caller()` and no accessors: every one of them returns a reference,
// and a function returning a reference is refused by name in this build. The
// prelude is spliced into every crate, so declaring one here would refuse
// every program rather than the one that asked. A crate can name the type
// and pass one around; calling `Location::caller()` is refused where it is
// written, which is a wall named at the call rather than a prelude that
// stops everything.
}
// The error trait, reachable where rustc puts it.
pub mod error {
pub use crate::core::error::Error;
}
pub mod mem {
/// `drop` releases the value the way a scope's end would: this build emits
/// that glue where the call is, so the moved argument is not released twice.
pub fn drop<T>(value: T) {
__busty_release(value)
}
fn __busty_release<T>(value: T) {
loop {}
}
// rustc declares the rest of this module in `core::mem` and re-exports it
// here, so a crate reaches `std::mem::size_of` and `core::mem::size_of` for
// the same function. `drop` stays declared above rather than re-exported
// because its body is this module's own.
"#;

const MEM_REEXPORT: &str = r#"pub use crate::core::mem::{align_of, align_of_val, forget, needs_drop, replace, size_of, size_of_val, swap, take, transmute, ManuallyDrop, MaybeUninit};
"#;

const ALWAYS_3: &str = r#"}
/// `std::hint`: rustc re-exports `core::hint`, which is where this build
/// declares `unreachable_unchecked`.
pub use crate::core::hint;
"#;

/// The containers' associated functions, carried as values: the address a value
/// path like `map(String::into_boxed_str)` or `let mk = Vec::new` names.
///
/// `String` and `Vec` are builtins of every crate with no `impl` to hold a
/// function, so each is a function here whose body *is* the call. Spliced into
/// every crate rather than on demand: the names a demand scan would read are the
/// method's own (`new`, `as_str`), which every crate writes for its own types.
pub(crate) const ASSOC_VALUES: &str = r#"pub mod assoc_values {
pub fn __assoc_string_new() -> String {
String::new()
}
pub fn __assoc_string_as_str(s: &String) -> &str {
s.as_str()
}
pub fn __assoc_string_into_boxed_str(s: String) -> Box<str> {
s.into_boxed_str()
}
pub fn __assoc_vec_new<T>() -> Vec<T> {
Vec::new()
}
pub fn __assoc_vec_as_slice<T>(v: &Vec<T>) -> &[T] {
v.as_slice()
}
}
"#;

pub(crate) const FRAGMENTS: &[(&str, &str)] = &[
    ("", ALWAYS_0),
    ("cmp", CMP_REEXPORT),
    ("", ALWAYS_1),
    ("ops", OPS_REEXPORT),
    ("", ALWAYS_2),
    ("mem", MEM_REEXPORT),
    ("", ALWAYS_3),
    ("", ASSOC_VALUES),
    // sync
    ("sync", r#"pub mod sync {
/// The shipped `Option`, under a name that is not the word `Option`, for
/// the reason `std::rc`'s `UpgradeResult` is: `Weak::upgrade`'s signature
/// has to name the same type the `Some`/`None` arms build, and the bare
/// name in a type position resolves to the builtin reading.
pub use crate::std::option::Option as UpgradeResult;
pub mod atomic {
pub use crate::std::result::Result;
pub enum Ordering {
Relaxed,
Acquire,
Release,
AcqRel,
SeqCst,
}
pub struct AtomicBool {
v: bool,
}
impl AtomicBool {
pub const fn new(value: bool) -> AtomicBool {
AtomicBool { v: value }
}
pub fn load(&self, order: Ordering) -> bool {
__busty_atomic_load_bool(self, order)
}
pub fn store(&self, value: bool, order: Ordering) {
__busty_atomic_store_bool(self, value, order)
}
pub fn compare_exchange(
&self,
current: bool,
new: bool,
success: Ordering,
failure: Ordering,
) -> Result<bool, bool> {
let observed = __busty_atomic_compare_exchange_bool(self, current, new, success);
if observed == current {
Result::Ok(observed)
} else {
Result::Err(observed)
}
}
}
pub struct AtomicUsize {
v: usize,
}
impl AtomicUsize {
pub const fn new(value: usize) -> AtomicUsize {
AtomicUsize { v: value }
}
pub fn load(&self, order: Ordering) -> usize {
__busty_atomic_load_usize(self, order)
}
pub fn store(&self, value: usize, order: Ordering) {
__busty_atomic_store_usize(self, value, order)
}
pub fn fetch_add(&self, value: usize, order: Ordering) -> usize {
__busty_atomic_add_usize(self, value, order)
}
pub fn fetch_sub(&self, value: usize, order: Ordering) -> usize {
__busty_atomic_sub_usize(self, value, order)
}
pub fn compare_exchange(
&self,
current: usize,
new: usize,
success: Ordering,
failure: Ordering,
) -> Result<usize, usize> {
let observed = __busty_atomic_compare_exchange_usize(self, current, new, success);
if observed == current {
Result::Ok(observed)
} else {
Result::Err(observed)
}
}
}
pub struct AtomicU64 {
v: u64,
}
impl AtomicU64 {
pub const fn new(value: u64) -> AtomicU64 {
AtomicU64 { v: value }
}
pub fn load(&self, order: Ordering) -> u64 {
__busty_atomic_load_u64(self, order)
}
pub fn store(&self, value: u64, order: Ordering) {
__busty_atomic_store_u64(self, value, order)
}
pub fn fetch_add(&self, value: u64, order: Ordering) -> u64 {
__busty_atomic_add_u64(self, value, order)
}
pub fn fetch_sub(&self, value: u64, order: Ordering) -> u64 {
__busty_atomic_sub_u64(self, value, order)
}
pub fn compare_exchange(
&self,
current: u64,
new: u64,
success: Ordering,
failure: Ordering,
) -> Result<u64, u64> {
let observed = __busty_atomic_compare_exchange_u64(self, current, new, success);
if observed == current {
Result::Ok(observed)
} else {
Result::Err(observed)
}
}
}
/// `AtomicU8`: one `u8`, which is what rustc's is — width 1 bytes,
/// alignment 1. `new`, `load`, `store`, `fetch_add`, `fetch_sub` and
/// `compare_exchange` are built; `swap` is not declared, which is the same
/// gap every other width here has and reads as `no method named swap`.
pub struct AtomicU8 {
v: u8,
}
impl AtomicU8 {
pub const fn new(value: u8) -> AtomicU8 {
AtomicU8 { v: value }
}
pub fn load(&self, order: Ordering) -> u8 {
__busty_atomic_load_u8(self, order)
}
pub fn store(&self, value: u8, order: Ordering) {
__busty_atomic_store_u8(self, value, order)
}
pub fn fetch_add(&self, value: u8, order: Ordering) -> u8 {
__busty_atomic_add_u8(self, value, order)
}
pub fn fetch_sub(&self, value: u8, order: Ordering) -> u8 {
__busty_atomic_sub_u8(self, value, order)
}
pub fn compare_exchange(
&self,
current: u8,
new: u8,
success: Ordering,
failure: Ordering,
) -> Result<u8, u8> {
let observed = __busty_atomic_compare_exchange_u8(self, current, new, success);
if observed == current {
Result::Ok(observed)
} else {
Result::Err(observed)
}
}
}
/// `AtomicI8`: one `i8`, which is what rustc's is — width 1 bytes,
/// alignment 1. `new`, `load`, `store`, `fetch_add`, `fetch_sub` and
/// `compare_exchange` are built; `swap` is not declared, which is the same
/// gap every other width here has and reads as `no method named swap`.
pub struct AtomicI8 {
v: i8,
}
impl AtomicI8 {
pub const fn new(value: i8) -> AtomicI8 {
AtomicI8 { v: value }
}
pub fn load(&self, order: Ordering) -> i8 {
__busty_atomic_load_i8(self, order)
}
pub fn store(&self, value: i8, order: Ordering) {
__busty_atomic_store_i8(self, value, order)
}
pub fn fetch_add(&self, value: i8, order: Ordering) -> i8 {
__busty_atomic_add_i8(self, value, order)
}
pub fn fetch_sub(&self, value: i8, order: Ordering) -> i8 {
__busty_atomic_sub_i8(self, value, order)
}
pub fn compare_exchange(
&self,
current: i8,
new: i8,
success: Ordering,
failure: Ordering,
) -> Result<i8, i8> {
let observed = __busty_atomic_compare_exchange_i8(self, current, new, success);
if observed == current {
Result::Ok(observed)
} else {
Result::Err(observed)
}
}
}
/// `AtomicU16`: one `u16`, which is what rustc's is — width 2 bytes,
/// alignment 2. `new`, `load`, `store`, `fetch_add`, `fetch_sub` and
/// `compare_exchange` are built; `swap` is not declared, which is the same
/// gap every other width here has and reads as `no method named swap`.
pub struct AtomicU16 {
v: u16,
}
impl AtomicU16 {
pub const fn new(value: u16) -> AtomicU16 {
AtomicU16 { v: value }
}
pub fn load(&self, order: Ordering) -> u16 {
__busty_atomic_load_u16(self, order)
}
pub fn store(&self, value: u16, order: Ordering) {
__busty_atomic_store_u16(self, value, order)
}
pub fn fetch_add(&self, value: u16, order: Ordering) -> u16 {
__busty_atomic_add_u16(self, value, order)
}
pub fn fetch_sub(&self, value: u16, order: Ordering) -> u16 {
__busty_atomic_sub_u16(self, value, order)
}
pub fn compare_exchange(
&self,
current: u16,
new: u16,
success: Ordering,
failure: Ordering,
) -> Result<u16, u16> {
let observed = __busty_atomic_compare_exchange_u16(self, current, new, success);
if observed == current {
Result::Ok(observed)
} else {
Result::Err(observed)
}
}
}
/// `AtomicI16`: one `i16`, which is what rustc's is — width 2 bytes,
/// alignment 2. `new`, `load`, `store`, `fetch_add`, `fetch_sub` and
/// `compare_exchange` are built; `swap` is not declared, which is the same
/// gap every other width here has and reads as `no method named swap`.
pub struct AtomicI16 {
v: i16,
}
impl AtomicI16 {
pub const fn new(value: i16) -> AtomicI16 {
AtomicI16 { v: value }
}
pub fn load(&self, order: Ordering) -> i16 {
__busty_atomic_load_i16(self, order)
}
pub fn store(&self, value: i16, order: Ordering) {
__busty_atomic_store_i16(self, value, order)
}
pub fn fetch_add(&self, value: i16, order: Ordering) -> i16 {
__busty_atomic_add_i16(self, value, order)
}
pub fn fetch_sub(&self, value: i16, order: Ordering) -> i16 {
__busty_atomic_sub_i16(self, value, order)
}
pub fn compare_exchange(
&self,
current: i16,
new: i16,
success: Ordering,
failure: Ordering,
) -> Result<i16, i16> {
let observed = __busty_atomic_compare_exchange_i16(self, current, new, success);
if observed == current {
Result::Ok(observed)
} else {
Result::Err(observed)
}
}
}
/// `AtomicU32`: one `u32`, which is what rustc's is — width 4 bytes,
/// alignment 4. `new`, `load`, `store`, `fetch_add`, `fetch_sub` and
/// `compare_exchange` are built; `swap` is not declared, which is the same
/// gap every other width here has and reads as `no method named swap`.
pub struct AtomicU32 {
v: u32,
}
impl AtomicU32 {
pub const fn new(value: u32) -> AtomicU32 {
AtomicU32 { v: value }
}
pub fn load(&self, order: Ordering) -> u32 {
__busty_atomic_load_u32(self, order)
}
pub fn store(&self, value: u32, order: Ordering) {
__busty_atomic_store_u32(self, value, order)
}
pub fn fetch_add(&self, value: u32, order: Ordering) -> u32 {
__busty_atomic_add_u32(self, value, order)
}
pub fn fetch_sub(&self, value: u32, order: Ordering) -> u32 {
__busty_atomic_sub_u32(self, value, order)
}
pub fn compare_exchange(
&self,
current: u32,
new: u32,
success: Ordering,
failure: Ordering,
) -> Result<u32, u32> {
let observed = __busty_atomic_compare_exchange_u32(self, current, new, success);
if observed == current {
Result::Ok(observed)
} else {
Result::Err(observed)
}
}
}
/// `AtomicI32`: one `i32`, which is what rustc's is — width 4 bytes,
/// alignment 4. `new`, `load`, `store`, `fetch_add`, `fetch_sub` and
/// `compare_exchange` are built; `swap` is not declared, which is the same
/// gap every other width here has and reads as `no method named swap`.
pub struct AtomicI32 {
v: i32,
}
impl AtomicI32 {
pub const fn new(value: i32) -> AtomicI32 {
AtomicI32 { v: value }
}
pub fn load(&self, order: Ordering) -> i32 {
__busty_atomic_load_i32(self, order)
}
pub fn store(&self, value: i32, order: Ordering) {
__busty_atomic_store_i32(self, value, order)
}
pub fn fetch_add(&self, value: i32, order: Ordering) -> i32 {
__busty_atomic_add_i32(self, value, order)
}
pub fn fetch_sub(&self, value: i32, order: Ordering) -> i32 {
__busty_atomic_sub_i32(self, value, order)
}
pub fn compare_exchange(
&self,
current: i32,
new: i32,
success: Ordering,
failure: Ordering,
) -> Result<i32, i32> {
let observed = __busty_atomic_compare_exchange_i32(self, current, new, success);
if observed == current {
Result::Ok(observed)
} else {
Result::Err(observed)
}
}
}
fn __busty_atomic_load_bool(a: &AtomicBool, order: Ordering) -> bool {
loop {}
}
fn __busty_atomic_store_bool(a: &AtomicBool, value: bool, order: Ordering) {
loop {}
}
fn __busty_atomic_compare_exchange_bool(
a: &AtomicBool,
current: bool,
new: bool,
order: Ordering,
) -> bool {
loop {}
}
fn __busty_atomic_load_usize(a: &AtomicUsize, order: Ordering) -> usize {
loop {}
}
fn __busty_atomic_store_usize(a: &AtomicUsize, value: usize, order: Ordering) {
loop {}
}
fn __busty_atomic_add_usize(a: &AtomicUsize, value: usize, order: Ordering) -> usize {
loop {}
}
fn __busty_atomic_sub_usize(a: &AtomicUsize, value: usize, order: Ordering) -> usize {
loop {}
}
fn __busty_atomic_compare_exchange_usize(
a: &AtomicUsize,
current: usize,
new: usize,
order: Ordering,
) -> usize {
loop {}
}
fn __busty_atomic_load_u64(a: &AtomicU64, order: Ordering) -> u64 {
loop {}
}
fn __busty_atomic_store_u64(a: &AtomicU64, value: u64, order: Ordering) {
loop {}
}
fn __busty_atomic_add_u64(a: &AtomicU64, value: u64, order: Ordering) -> u64 {
loop {}
}
fn __busty_atomic_sub_u64(a: &AtomicU64, value: u64, order: Ordering) -> u64 {
loop {}
}
fn __busty_atomic_compare_exchange_u64(
a: &AtomicU64,
current: u64,
new: u64,
order: Ordering,
) -> u64 {
loop {}
}
pub struct AtomicIsize {
v: isize,
}
impl AtomicIsize {
pub const fn new(value: isize) -> AtomicIsize {
AtomicIsize { v: value }
}
pub fn load(&self, order: Ordering) -> isize {
__busty_atomic_load_isize(self, order)
}
pub fn store(&self, value: isize, order: Ordering) {
__busty_atomic_store_isize(self, value, order)
}
pub fn fetch_add(&self, value: isize, order: Ordering) -> isize {
__busty_atomic_add_isize(self, value, order)
}
pub fn fetch_sub(&self, value: isize, order: Ordering) -> isize {
__busty_atomic_sub_isize(self, value, order)
}
pub fn compare_exchange(
&self,
current: isize,
new: isize,
success: Ordering,
failure: Ordering,
) -> Result<isize, isize> {
let observed = __busty_atomic_compare_exchange_isize(self, current, new, success);
if observed == current {
Result::Ok(observed)
} else {
Result::Err(observed)
}
}
}
pub struct AtomicI64 {
v: i64,
}
impl AtomicI64 {
pub const fn new(value: i64) -> AtomicI64 {
AtomicI64 { v: value }
}
pub fn load(&self, order: Ordering) -> i64 {
__busty_atomic_load_i64(self, order)
}
pub fn store(&self, value: i64, order: Ordering) {
__busty_atomic_store_i64(self, value, order)
}
pub fn fetch_add(&self, value: i64, order: Ordering) -> i64 {
__busty_atomic_add_i64(self, value, order)
}
pub fn fetch_sub(&self, value: i64, order: Ordering) -> i64 {
__busty_atomic_sub_i64(self, value, order)
}
pub fn compare_exchange(
&self,
current: i64,
new: i64,
success: Ordering,
failure: Ordering,
) -> Result<i64, i64> {
let observed = __busty_atomic_compare_exchange_i64(self, current, new, success);
if observed == current {
Result::Ok(observed)
} else {
Result::Err(observed)
}
}
}
fn __busty_atomic_load_isize(a: &AtomicIsize, order: Ordering) -> isize {
loop {}
}
fn __busty_atomic_store_isize(a: &AtomicIsize, value: isize, order: Ordering) {
loop {}
}
fn __busty_atomic_add_isize(a: &AtomicIsize, value: isize, order: Ordering) -> isize {
loop {}
}
fn __busty_atomic_sub_isize(a: &AtomicIsize, value: isize, order: Ordering) -> isize {
loop {}
}
fn __busty_atomic_compare_exchange_isize(
a: &AtomicIsize,
current: isize,
new: isize,
order: Ordering,
) -> isize {
loop {}
}
fn __busty_atomic_load_i64(a: &AtomicI64, order: Ordering) -> i64 {
loop {}
}
fn __busty_atomic_store_i64(a: &AtomicI64, value: i64, order: Ordering) {
loop {}
}
fn __busty_atomic_add_i64(a: &AtomicI64, value: i64, order: Ordering) -> i64 {
loop {}
}
fn __busty_atomic_sub_i64(a: &AtomicI64, value: i64, order: Ordering) -> i64 {
loop {}
}
fn __busty_atomic_compare_exchange_i64(
a: &AtomicI64,
current: i64,
new: i64,
order: Ordering,
) -> i64 {
loop {}
}
fn __busty_atomic_load_u8(a: &AtomicU8, order: Ordering) -> u8 {
loop {}
}
fn __busty_atomic_store_u8(a: &AtomicU8, value: u8, order: Ordering) {
loop {}
}
fn __busty_atomic_add_u8(a: &AtomicU8, value: u8, order: Ordering) -> u8 {
loop {}
}
fn __busty_atomic_sub_u8(a: &AtomicU8, value: u8, order: Ordering) -> u8 {
loop {}
}
fn __busty_atomic_compare_exchange_u8(
a: &AtomicU8,
current: u8,
new: u8,
order: Ordering,
) -> u8 {
loop {}
}
fn __busty_atomic_load_i8(a: &AtomicI8, order: Ordering) -> i8 {
loop {}
}
fn __busty_atomic_store_i8(a: &AtomicI8, value: i8, order: Ordering) {
loop {}
}
fn __busty_atomic_add_i8(a: &AtomicI8, value: i8, order: Ordering) -> i8 {
loop {}
}
fn __busty_atomic_sub_i8(a: &AtomicI8, value: i8, order: Ordering) -> i8 {
loop {}
}
fn __busty_atomic_compare_exchange_i8(
a: &AtomicI8,
current: i8,
new: i8,
order: Ordering,
) -> i8 {
loop {}
}
fn __busty_atomic_load_u16(a: &AtomicU16, order: Ordering) -> u16 {
loop {}
}
fn __busty_atomic_store_u16(a: &AtomicU16, value: u16, order: Ordering) {
loop {}
}
fn __busty_atomic_add_u16(a: &AtomicU16, value: u16, order: Ordering) -> u16 {
loop {}
}
fn __busty_atomic_sub_u16(a: &AtomicU16, value: u16, order: Ordering) -> u16 {
loop {}
}
fn __busty_atomic_compare_exchange_u16(
a: &AtomicU16,
current: u16,
new: u16,
order: Ordering,
) -> u16 {
loop {}
}
fn __busty_atomic_load_i16(a: &AtomicI16, order: Ordering) -> i16 {
loop {}
}
fn __busty_atomic_store_i16(a: &AtomicI16, value: i16, order: Ordering) {
loop {}
}
fn __busty_atomic_add_i16(a: &AtomicI16, value: i16, order: Ordering) -> i16 {
loop {}
}
fn __busty_atomic_sub_i16(a: &AtomicI16, value: i16, order: Ordering) -> i16 {
loop {}
}
fn __busty_atomic_compare_exchange_i16(
a: &AtomicI16,
current: i16,
new: i16,
order: Ordering,
) -> i16 {
loop {}
}
fn __busty_atomic_load_u32(a: &AtomicU32, order: Ordering) -> u32 {
loop {}
}
fn __busty_atomic_store_u32(a: &AtomicU32, value: u32, order: Ordering) {
loop {}
}
fn __busty_atomic_add_u32(a: &AtomicU32, value: u32, order: Ordering) -> u32 {
loop {}
}
fn __busty_atomic_sub_u32(a: &AtomicU32, value: u32, order: Ordering) -> u32 {
loop {}
}
fn __busty_atomic_compare_exchange_u32(
a: &AtomicU32,
current: u32,
new: u32,
order: Ordering,
) -> u32 {
loop {}
}
fn __busty_atomic_load_i32(a: &AtomicI32, order: Ordering) -> i32 {
loop {}
}
fn __busty_atomic_store_i32(a: &AtomicI32, value: i32, order: Ordering) {
loop {}
}
fn __busty_atomic_add_i32(a: &AtomicI32, value: i32, order: Ordering) -> i32 {
loop {}
}
fn __busty_atomic_sub_i32(a: &AtomicI32, value: i32, order: Ordering) -> i32 {
loop {}
}
fn __busty_atomic_compare_exchange_i32(
a: &AtomicI32,
current: i32,
new: i32,
order: Ordering,
) -> i32 {
loop {}
}
/// `AtomicPtr<T>`: one raw pointer, which is what rustc's is — width 8,
/// alignment 8 on this target, so `size_of::<AtomicPtr<u8>>()` is 8 here and
/// in rustc. `new`, `load`, `store`, `swap`, `compare_exchange` and
/// `compare_exchange_weak` are built; `get_mut` and `into_inner` are not,
/// which is the gap every other row in this module has and reads as `no
/// method named get_mut`. The operations are the eight-byte family's on a
/// pointer: `load atomic ptr`, a locked exchange for `store` and `swap`, and
/// `cmpxchg` over `ptr`, so the value the pointer names is never read as a
/// number here and a program cannot observe a half-written pointer.
pub struct AtomicPtr<T> {
v: *mut T,
}
impl<T> AtomicPtr<T> {
pub const fn new(value: *mut T) -> AtomicPtr<T> {
AtomicPtr { v: value }
}
pub fn load(&self, order: Ordering) -> *mut T {
__busty_atomic_load_ptr(self, order)
}
pub fn store(&self, value: *mut T, order: Ordering) {
__busty_atomic_store_ptr(self, value, order)
}
pub fn swap(&self, value: *mut T, order: Ordering) -> *mut T {
__busty_atomic_swap_ptr(self, value, order)
}
pub fn compare_exchange(
&self,
current: *mut T,
new: *mut T,
success: Ordering,
failure: Ordering,
) -> Result<*mut T, *mut T> {
let observed = __busty_atomic_compare_exchange_ptr(self, current, new, success);
if observed as usize == current as usize {
Result::Ok(observed)
} else {
Result::Err(observed)
}
}
pub fn compare_exchange_weak(
&self,
current: *mut T,
new: *mut T,
success: Ordering,
failure: Ordering,
) -> Result<*mut T, *mut T> {
let observed = __busty_atomic_compare_exchange_ptr(self, current, new, success);
if observed as usize == current as usize {
Result::Ok(observed)
} else {
Result::Err(observed)
}
}
}
fn __busty_atomic_load_ptr<T>(a: &AtomicPtr<T>, order: Ordering) -> *mut T {
loop {}
}
fn __busty_atomic_store_ptr<T>(a: &AtomicPtr<T>, value: *mut T, order: Ordering) {
loop {}
}
fn __busty_atomic_swap_ptr<T>(a: &AtomicPtr<T>, value: *mut T, order: Ordering) -> *mut T {
loop {}
}
fn __busty_atomic_compare_exchange_ptr<T>(
a: &AtomicPtr<T>,
current: *mut T,
new: *mut T,
order: Ordering,
) -> *mut T {
loop {}
}
}
pub use crate::std::option::Option;
pub use crate::std::result::Result;
pub struct PoisonError {
code: i32,
}
pub struct Arc<T: ?Sized> {
p: __ptr<T>,
}
// The word is the block's address and the value is that block's first
// field, so the target of the dereference is the pointer's own pointee.
// The handle is `?Sized` because the pointee may be a trait object:
// `Arc<dyn Speak>` holds its block's address beside the table the coercion
// chose, and the deref reads the value through that pair.
impl<T: ?Sized> core::ops::Deref for Arc<T> {
type Target = T;
fn deref(&self) -> &T {
&*self.p
}
}
/// `Arc<T>`'s own `Clone`, rustc's impl: the handle a method call answers with.
/// The associated `Arc::clone(&a)` form answers the same value; the receiver of
/// `a.clone()` has to find this row, because the deref walk would otherwise hand
/// the lookup `T` and clone the *value* the handle shares (`String` for an
/// `Arc<String>`), which prints the same and counts wrong.
impl<T> Clone for Arc<T> {
fn clone(&self) -> Arc<T> {
__busty_arc_clone(self)
}
}
impl<T> Arc<T> {
pub fn new(value: T) -> Self {
__busty_arc_new(value)
}
pub fn clone(this: &Arc<T>) -> Self {
__busty_arc_clone(this)
}
pub fn strong_count(this: &Arc<T>) -> usize {
__busty_arc_strong_count(this)
}
pub fn ptr_eq(a: &Arc<T>, b: &Arc<T>) -> bool {
__busty_arc_ptr_eq(a, b)
}
pub fn weak_count(this: &Arc<T>) -> usize {
__busty_arc_weak_count(this)
}
/// `Arc`'s side of the same test: one strong handle and no `Weak`
/// besides the implicit one.
pub fn get_mut(this: &mut Arc<T>) -> UpgradeResult<&mut T> {
__busty_arc_get_mut(this)
}
pub fn downgrade(this: &Arc<T>) -> Weak<T> {
__busty_arc_downgrade(this)
}
}
/// `std::sync::Weak`: the non-owning handle to an `Arc`'s block, the same
/// block `Rc`'s `Weak` counts — one strong count and one weak count, and
/// the block goes back when the weak count does, after the value's glue
/// ran at the last strong. The counts here are the atomic ones because an
/// `Arc` is `Sync`.
pub struct Weak<T> {
p: __ptr<T>,
}
impl<T> Weak<T> {
/// A handle to no block: it owns no count and never upgrades.
pub fn new() -> Self {
__busty_weak_new()
}
pub fn upgrade(&self) -> UpgradeResult<Arc<T>> {
__busty_weak_upgrade(self)
}
pub fn strong_count(&self) -> usize {
__busty_weak_strong_count(self)
}
pub fn weak_count(&self) -> usize {
__busty_weak_weak_count(self)
}
}
/// A lock's word says whether it is taken. A `Mutex`'s is `0` free and `1` held;
/// a `RwLock`'s is rustc's one word for both sides, the top bit a writer's and the
/// bits below it a count of readers. The word is the handle's own second field and
/// the value is in the block its first field points at, so a guard borrows the word
/// its lock holds rather than a copy — a copy would be a lock each guard alone could
/// see, and two guards of one handle would both win it.
pub enum TryLockError {
Poisoned(PoisonError),
WouldBlock,
}
pub struct Mutex<T> {
p: __ptr<T>,
w: atomic::AtomicUsize,
}
impl<T> Mutex<T> {
pub fn new(value: T) -> Self {
__busty_mutex_new(value)
}
// A spin, because this build has nothing to park a thread on and no second thread
// to park: the acquire is a compare-and-exchange taken until it wins. The loser in a
// single-threaded program is a second guard of the same lock, which is where rustc
// blocks too.
pub fn lock(&self) -> Result<MutexGuard<T>, PoisonError> {
while self.w.compare_exchange(0, 1, atomic::Ordering::Acquire, atomic::Ordering::Relaxed).is_err() {
}
Result::Ok(MutexGuard { p: self.p, w: &self.w })
}
pub fn try_lock(&self) -> Result<MutexGuard<T>, TryLockError> {
if self.w.compare_exchange(0, 1, atomic::Ordering::Acquire, atomic::Ordering::Relaxed).is_err() {
Result::Err(TryLockError::WouldBlock)
} else {
Result::Ok(MutexGuard { p: self.p, w: &self.w })
}
}
}
/// A guard's end of scope puts the word back, and the backend reaches it as one arm
/// per kind in `busty-codegen` — where the word the guard holds is an address it
/// loads and stores directly — rather than as a `Drop` impl written here.
pub struct MutexGuard<T> {
p: __ptr<T>,
w: &atomic::AtomicUsize,
}
pub struct RwLock<T> {
p: __ptr<T>,
w: atomic::AtomicUsize,
}
/// `usize::MAX`: a word at or above it is a writer's, and no reader may take one.
const RW_WRITER: usize = 9223372036854775808;
impl<T> RwLock<T> {
pub fn new(value: T) -> Self {
__busty_rwlock_new(value)
}
pub fn read(&self) -> Result<RwLockReadGuard<T>, PoisonError> {
loop {
let held = self.w.load(atomic::Ordering::Acquire);
if held < RW_WRITER {
if self.w.compare_exchange(held, held + 1, atomic::Ordering::Acquire, atomic::Ordering::Relaxed).is_ok() {
break;
}
}
}
Result::Ok(RwLockReadGuard { p: self.p, w: &self.w })
}
pub fn try_read(&self) -> Result<RwLockReadGuard<T>, TryLockError> {
let held = self.w.load(atomic::Ordering::Acquire);
if held < RW_WRITER {
if self.w.compare_exchange(held, held + 1, atomic::Ordering::Acquire, atomic::Ordering::Relaxed).is_ok() {
return Result::Ok(RwLockReadGuard { p: self.p, w: &self.w });
}
}
Result::Err(TryLockError::WouldBlock)
}
pub fn write(&self) -> Result<RwLockWriteGuard<T>, PoisonError> {
while self.w.compare_exchange(0, RW_WRITER, atomic::Ordering::Acquire, atomic::Ordering::Relaxed).is_err() {
}
Result::Ok(RwLockWriteGuard { p: self.p, w: &self.w })
}
pub fn try_write(&self) -> Result<RwLockWriteGuard<T>, TryLockError> {
if self.w.compare_exchange(0, RW_WRITER, atomic::Ordering::Acquire, atomic::Ordering::Relaxed).is_err() {
Result::Err(TryLockError::WouldBlock)
} else {
Result::Ok(RwLockWriteGuard { p: self.p, w: &self.w })
}
}
}
/// A reader gives one count back and a writer clears the word; both at the end of
/// the guard's binding, through the release register.
pub struct RwLockReadGuard<T> {
p: __ptr<T>,
w: &atomic::AtomicUsize,
}
pub struct RwLockWriteGuard<T> {
p: __ptr<T>,
w: &atomic::AtomicUsize,
}
pub struct OnceLock<T> {
p: __ptr<T>,
ready: bool,
}
impl<T> OnceLock<T> {
pub fn new() -> Self {
__busty_once_lock_new()
}
pub fn get(&self) -> Option<__ptr<T>> {
if __busty_once_lock_ready(self) {
Option::Some(__busty_once_lock_ptr(self))
} else {
Option::None
}
}
pub fn set(&self, value: T) -> Result<(), T> {
if __busty_once_lock_ready(self) {
Result::Err(value)
} else {
__busty_once_lock_store(self, value);
Result::Ok(unit_value())
}
}
// One call returns the address, and it is the same address whether the
// value was there already or the closure just wrote it: a body whose two
// arms return two separate allocations would be two pointer types in one
// template.
pub fn get_or_init(&self, f: fn() -> T) -> __ptr<T> {
if !__busty_once_lock_ready(self) {
__busty_once_lock_store(self, f());
}
__busty_once_lock_ptr(self)
}
}
/// `std::sync::Once`: one run of a closure, and a word that remembers it ran.
///
/// rustc's `Once` is a four-byte state word — `0` incomplete, `1` running,
/// `2` complete — and this one is the same word, because the word is the
/// whole type. The load is acquire and each store release, so the writes a
/// closure made are visible to the caller that then reads `is_completed`.
///
/// Two runs it cannot reproduce, and neither is a program this build can
/// hold: rustc *blocks* a second thread that arrives at a `Once` in the
/// running state, where a store this build made is simply seen; and a call
/// made from inside the closure (`o.call_once` in `o.call_once(…)`) blocks
/// forever under rustc, where here the running word makes the inner call
/// skip. A `Once` in the poisoned state — the third word rustc reaches
/// when a closure unwinds — is likewise a state nothing here writes: a
/// panic in this build ends the process rather than unwinding a closure.
pub struct Once {
state: atomic::AtomicU32,
}
/// The state a closure is handed: rustc's `OnceState`, which is what
/// `call_once_force` is called with. rustc's is a platform handle and this
/// one is the state word it was read from, which is what `is_poisoned`
/// answers from — the word nothing here writes (see [`Once`]), so a program
/// cannot tell a forced call from an ordinary one.
pub struct OnceState {
state: u32,
}
impl OnceState {
pub fn is_poisoned(&self) -> bool {
self.state == 3
}
}
impl Once {
pub const fn new() -> Once {
Once { state: atomic::AtomicU32::new(0) }
}
/// Whether the closure has run — `state == COMPLETE`, the test rustc's
/// own `is_completed` makes. `false` inside the closure itself, because
/// the word there is the running one, and that is the answer rustc gives
/// at the same point.
pub fn is_completed(&self) -> bool {
self.state.load(atomic::Ordering::Acquire) == 2
}
pub fn call_once(&self, f: fn()) {
if self.state.load(atomic::Ordering::Acquire) == 0 {
self.state.store(1, atomic::Ordering::Release);
f();
self.state.store(2, atomic::Ordering::Release);
}
}
/// rustc's forced form: the closure runs even for a poisoned `Once`. Since
/// nothing here poisons one, this is `call_once` that also hands the
/// closure the state it started from — the reason `OnceState` exists.
pub fn call_once_force(&self, f: fn(&OnceState)) {
if self.state.load(atomic::Ordering::Acquire) != 2 {
let state = OnceState { state: self.state.load(atomic::Ordering::Acquire) };
f(&state);
self.state.store(2, atomic::Ordering::Release);
}
}
}
fn __busty_arc_new<T>(value: T) -> Arc<T> {
loop {}
}
fn __busty_arc_clone<T>(this: &Arc<T>) -> Arc<T> {
loop {}
}
fn __busty_arc_strong_count<T>(this: &Arc<T>) -> usize {
loop {}
}
fn __busty_arc_ptr_eq<T>(a: &Arc<T>, b: &Arc<T>) -> bool {
loop {}
}
fn __busty_arc_weak_count<T>(this: &Arc<T>) -> usize {
loop {}
}
fn __busty_arc_downgrade<T>(this: &Arc<T>) -> Weak<T> {
loop {}
}
fn __busty_arc_get_mut<T>(this: &mut Arc<T>) -> UpgradeResult<&mut T> {
loop {}
}
// The weak handle's four calls are the ones `std::rc`'s `Weak` stands on:
// one block shape, so one backend arm answers both modules' stub of the
// same name.
fn __busty_weak_new<T>() -> Weak<T> {
loop {}
}
fn __busty_weak_upgrade<T>(this: &Weak<T>) -> UpgradeResult<Arc<T>> {
loop {}
}
fn __busty_weak_strong_count<T>(this: &Weak<T>) -> usize {
loop {}
}
fn __busty_weak_weak_count<T>(this: &Weak<T>) -> usize {
loop {}
}
fn __busty_mutex_new<T>(value: T) -> Mutex<T> {
loop {}
}
fn __busty_rwlock_new<T>(value: T) -> RwLock<T> {
loop {}
}
// `()` is a value this build cannot write as an expression, and
// `Result<(), T>::Ok` needs one. A call is the one expression whose value
// can be it.
fn unit_value() {}
fn __busty_once_lock_new<T>() -> OnceLock<T> {
loop {}
}
fn __busty_once_lock_ready<T>(this: &OnceLock<T>) -> bool {
loop {}
}
fn __busty_once_lock_ptr<T>(this: &OnceLock<T>) -> __ptr<T> {
loop {}
}
fn __busty_once_lock_store<T>(this: &OnceLock<T>, value: T) {
loop {}
}
fn __busty_once_lock_init<T>(this: &OnceLock<T>, value: T) -> __ptr<T> {
loop {}
}
fn __busty_panic<T>() -> T {
loop {}
}
}
/// `core::cell`: a place whose contents may change under a shared borrow.
///
/// `UnsafeCell<T>` is rustc's layout exactly — the value and nothing else — and
/// `get` is the one operation in this module a source body cannot write: a
/// `*mut T` out of a `&self`. The pointer is the value's own address, so a write
/// through it changes the cell rather than a copy of what it held.
///
/// `Cell<T>` is `{ value: UnsafeCell<T> }` in rustc and one field here: `get`
/// reads it and `set` writes it, both through a shared reference, and the width
/// stored is the value's rather than a word's. `replace` is the two composed,
/// which is all rustc's is, and `take` is `replace(T::default())` — rustc's body
/// — now that this build has a `Default` to call.
///
/// `RefCell<T>` carries the borrow counter rustc's does — `{ borrow: Cell<isize>,
/// value: UnsafeCell<T> }`, the count first — and the count is enforced at run
/// time rather than argued away: `borrow` increments it (two shared borrows are
/// legal), `borrow_mut` stores −1 and panics when anything is borrowed, a
/// `borrow` over an outstanding mutable borrow panics, and every guard gives its
/// borrow back in `Drop`. `try_borrow` and `try_borrow_mut` run the same checks
/// and answer `Err` where the others panic, and `replace` takes the mutable
/// borrow for the duration of its swap.
///
/// A guard is `{ borrow: &Cell<isize>, value: &UnsafeCell<T> }`: the counter it
/// must give back and the place it borrows. `Deref`/`DerefMut` read that place
/// through the cell's own pointer, so `*guard`, `guard.field` and `guard.method()`
/// are the value's, as rustc's are.
///
/// `BorrowError`/`BorrowMutError` are one byte where rustc's are zero-sized: a
/// zero-sized payload in a `Result` is a shape this build refuses, and nothing in
/// a program can observe the difference (both are matched as `Err(_)`).
"#),
    // cell
    ("cell", r#"pub mod cell {
pub struct UnsafeCell<T> {
value: T,
}
impl<T> UnsafeCell<T> {
pub const fn new(value: T) -> Self {
UnsafeCell { value }
}
pub fn get(&self) -> *mut T {
let shared: *const T = &self.value;
shared as *mut T
}
pub fn into_inner(self) -> T {
self.value
}
}
pub struct Cell<T> {
value: T,
}
impl<T: Copy> Cell<T> {
pub const fn new(value: T) -> Self {
Cell { value }
}
pub fn get(&self) -> T {
__busty_cell_get(self)
}
pub fn set(&self, value: T) {
__busty_cell_set(self, value)
}
pub fn replace(&self, value: T) -> T {
let old = __busty_cell_get(self);
__busty_cell_set(self, value);
old
}
/// rustc's `take` is `replace(T::default())`, and this build now has a
/// `Default` to call. The `Copy` bound is this impl's rather than
/// rustc's: a `Cell` of a type that is not `Copy` cannot be built here
/// at all, so a program that could take a non-`Copy` default was never
/// compilable through this `Cell`.
pub fn take(&self) -> T {
self.replace(T::default())
}
}
fn __busty_cell_get<T>(this: &Cell<T>) -> T {
loop {}
}
fn __busty_cell_set<T>(this: &Cell<T>, value: T) {
loop {}
}
pub struct RefCell<T> {
borrow: Cell<isize>,
value: UnsafeCell<T>,
}
impl<T> RefCell<T> {
pub const fn new(value: T) -> Self {
RefCell { borrow: Cell::new(0), value: UnsafeCell::new(value) }
}
pub fn borrow(&self) -> Ref<T> {
let count = self.borrow.get();
if count < 0 {
__busty_panic()
}
self.borrow.set(count + 1);
Ref { borrow: &self.borrow, p: __busty_refcell_ptr(self) }
}
pub fn try_borrow(&self) -> Result<Ref<T>, BorrowError> {
let count = self.borrow.get();
if count < 0 {
return Err(BorrowError { _why: 0 });
}
self.borrow.set(count + 1);
Ok(Ref { borrow: &self.borrow, p: __busty_refcell_ptr(self) })
}
pub fn borrow_mut(&self) -> RefMut<T> {
let count = self.borrow.get();
if count != 0 {
__busty_panic()
}
self.borrow.set(-1);
RefMut { borrow: &self.borrow, p: __busty_refcell_ptr(self) }
}
pub fn try_borrow_mut(&self) -> Result<RefMut<T>, BorrowMutError> {
let count = self.borrow.get();
if count != 0 {
return Err(BorrowMutError { _why: 0 });
}
self.borrow.set(-1);
Ok(RefMut { borrow: &self.borrow, p: __busty_refcell_ptr(self) })
}
pub fn replace(&self, value: T) -> T {
let count = self.borrow.get();
if count != 0 {
__busty_panic()
}
self.borrow.set(-1);
let place = self.value.get();
let old = crate::core::mem::replace(&mut *place, value);
self.borrow.set(0);
old
}
pub fn into_inner(self) -> T {
let cell = self.value;
cell.into_inner()
}
}
/// The shared borrow of a `RefCell`, as long as its binding lives: the
/// count it raised and the place it reads. Giving the count back is the
/// backend's, not a `Drop` body's: a floor body is emitted when a call
/// reaches it, and a value's glue names a drop symbol — `Ref`'s release is
/// `BuiltinRelease::SharedBorrow` in `busty-codegen`, one decrement of the
/// cell's `Cell<isize>`, which is why this type carries the reference.
pub struct Ref<'a, T> {
borrow: &'a Cell<isize>,
p: __ptr<T>,
}
impl<'a, T> Ref<'a, T> {
/// A second shared borrow of the same cell, which is `Clone`'s promise:
/// the count rises with the guard, so it falls twice when both end.
pub fn clone(&self) -> Ref<'a, T> {
let count = self.borrow.get();
self.borrow.set(count + 1);
Ref { borrow: self.borrow, p: self.p }
}
}
impl<'a, T> core::ops::Deref for Ref<'a, T> {
type Target = T;
fn deref(&self) -> &T {
&*self.p
}
}
/// The mutable borrow of a `RefCell`: the count it holds and the place it
/// writes. Its release clears the count (`BuiltinRelease::ExclusiveBorrow`).
pub struct RefMut<'a, T> {
borrow: &'a Cell<isize>,
p: __ptr<T>,
}
impl<'a, T> core::ops::Deref for RefMut<'a, T> {
type Target = T;
fn deref(&self) -> &T {
&*self.p
}
}
impl<'a, T> core::ops::DerefMut for RefMut<'a, T> {
fn deref_mut(&mut self) -> &mut T {
&mut *self.p
}
}
pub struct BorrowError {
_why: u8,
}
pub struct BorrowMutError {
_why: u8,
}
fn __busty_refcell_ptr<T>(this: &RefCell<T>) -> __ptr<T> {
loop {}
}
fn __busty_panic() {
loop {}
}
}
"#),
    // always
    ("", r#"pub mod result {
pub enum Result<T, E> {
Ok(T),
Err(E),
}
// The three a caller reads a `Result` with, and the same `unwrap` rule an
// `Option`'s has: an `Err` unwinds the frames above it and ends the process
// with no message of its own.
impl<T, E> Result<T, E> {
pub fn is_ok(&self) -> bool {
match self {
Result::Ok(_) => true,
Result::Err(_) => false,
}
}
pub fn is_err(&self) -> bool {
match self {
Result::Ok(_) => false,
Result::Err(_) => true,
}
}
pub fn unwrap(self) -> T {
match self {
Result::Ok(value) => value,
Result::Err(_) => __busty_panic(),
}
}
// `unwrap_err` is `unwrap`'s mirror: the `Err` payload, and a panic on the
// `Ok` side. rustc's own body is that pair of arms, so writing it here is the
// same rule read the other way rather than a second mechanism.
pub fn unwrap_err(self) -> E {
match self {
Result::Err(error) => error,
Result::Ok(_) => __busty_panic(),
}
}
}
// `expect` is `unwrap` with rustc's message in front of it: the text the program
// wrote, a colon, and the error's `Debug`. That makes it the one method here with
// a bound, and one rustc writes too, so it sits in an `impl` of its own — an
// `Err` without a `Debug` still answers `is_ok` and `unwrap`.
impl<T, E: crate::core::fmt::Debug> Result<T, E> {
pub fn expect(self, msg: &str) -> T {
match self {
Result::Ok(value) => value,
Result::Err(error) => panic!("{}: {:?}", msg, error),
}
}
}
fn __busty_panic<T>() -> T {
loop {}
}
}
pub mod option {
// One `Option` in this build: the tag-and-payload type `Some` and `None`
// build, which a type position reads through this declared item's name
// whether the name was written bare or bound by a `use`. So the item is
// a name, not a second enum — no `impl` here, because every method
// (`is_some`, `is_none`, `unwrap`, `map`, …) is the checker's on that
// one shape, for the borrowed spellings as well as the owned ones.
pub enum Option<T> {
Some(T),
None,
}
// `std::option::IntoIter<T>`: rustc's by-value walk over an `Option`, holding
// the option it was made from. `syn` writes it as the field of every punctuated
// walk (`Pairs::last: option::IntoIter<&T>`) and steps it with `next`, counts it
// with `len`, and clones it, so the type is one a program binds and calls rather
// than only mentions. Its `into_iter()` answers this type where the position
// names it (`typeck`'s `option_into_iter_value`); an open position keeps the
// materialised vector it always had.
pub struct IntoIter<T> {
inner: Option<T>,
}
impl<T> IntoIter<T> {
// How many elements are left: the option holds at most one.
pub fn len(&self) -> usize {
if self.inner.is_some() {
1
} else {
0
}
}
}
impl<T> core::iter::Iterator for IntoIter<T> {
type Item = T;
fn next(&mut self) -> Option<T> {
self.inner.take()
}
}
impl<T: Clone> Clone for IntoIter<T> {
fn clone(&self) -> IntoIter<T> {
IntoIter {
inner: self.inner.clone(),
}
}
}
}
// `main` returning `Result<(), E>`: rustc ends such a program through
// `impl<E: Debug> Termination for Result<(), E>`, which prints `Error: {e:?}`
// on stderr and exits 1. The checker wraps the body of the crate's `main` in a
// call to `report` below, so the report is checked Rust rather than a shape the
// backend writes — and everything it needs (`{:?}`, the exit status) is the
// surface a program's own code already uses.
pub mod termination {
use crate::core::fmt::Debug;
use crate::std::result::Result;
// The same intrinsic `std::process::exit` is: a crate whose `main` returns
// a `Result` may never name `process`, and its module is spliced only when
// the crate's own text demands it.
fn __busty_exit(code: i32) {
loop {}
}
pub fn report<E: Debug>(result: Result<(), E>) {
match result {
Result::Ok(_) => (),
Result::Err(error) => {
eprintln!("Error: {:?}", error);
__busty_exit(1)
}
}
}
}
"#),
    // collections
    ("collections", r#"pub mod collections {
// rustc keeps its default hasher here, so a program that wants one names
// this path; the type is `SipHash13`, SipHash-1-3 keyed with nothing,
// which is rustc's own `DefaultHasher` and prints the same value.
pub mod hash_map {
pub use crate::core::hash::SipHasher13 as DefaultHasher;
pub use crate::core::hash::RandomState;
}
// The table is a runtime's (`hashmap_runtime.c`, beside this file): the
// type owns one block, and every method a program calls is the compiler's
// — `HashMap::new`, `insert`, `get`, `entry` — so no body here is reached.
// The fields exist so the type has a layout the backend can emit and the
// glue has an address to hand the runtime when the binding dies.
pub struct HashMap<K, V, S = crate::core::hash::RandomState> {
p: __ptr<u8>,
}
// `entry(k)`'s answer: the block, and the key it was asked about —
// `or_insert` re-probes with that key rather than trusting a slot index,
// because a growth between the two calls would have moved it. The key sits
// at offset 8 (LP64: a pointer, then the key at its own alignment), which
// is where `busty-codegen`'s `hashmap` reads it.
pub struct Entry<K, V> {
map: __ptr<u8>,
key: K,
}
// `BTreeMap`: the sorted table is the std runtime's
// (`std_runtime.c`), and every method a program calls is the
// compiler's — `new`, `insert`, `get`, `contains_key`, `remove`,
// `len`, `entry` — so no body here is reached. The block rides as
// one pointer, exactly as `HashMap`'s does.
pub struct BTreeMap<K, V> {
p: __ptr<u8>,
}
/// `BTreeMap::default()`: rustc's empty map, which is `BTreeMap::new()` — no keys
/// to sort and no block to read. `serde_json`'s `MapImpl::default()` (`map.rs:53`)
/// is the call this answers; the value is empty, not merely valid.
impl<K, V> Default for BTreeMap<K, V> { fn default() -> BTreeMap<K, V> { BTreeMap::new() } }
// `entry(k)`'s answer, as `Entry`'s is: the block, then the key.
pub struct BTreeEntry<K, V> {
map: __ptr<u8>,
key: K,
}
// `BTreeSet`: the same sorted table with no value column, which is
// what makes a set's iteration order its key order. The block is the
// map runtime's (`std_runtime.c`), created at value width 0, and every
// method a program calls is the compiler's — `new`, `insert`,
// `contains`, `len`, `is_empty`, `remove`, `clear`, `iter` — so no body
// here is reached. A set rides as one pointer, exactly as a map does.
pub struct BTreeSet<T> {
p: __ptr<u8>,
}
// `HashSet`: `HashMap`'s table at value width 0 — the same
// open-addressing runtime (`hashmap_runtime.c`) with the same FNV-1a
// hash, so a set's iteration order is its table's layout and nothing a
// program may depend on. Every method a program calls is the compiler's
// — `new`, `insert`, `contains`, `len`, `remove`, `clear` — so no body
// here is reached. A set rides as one pointer, as a map does, and the
// element is the key: the table owns a `String` element's buffer and
// gives it back when the element is replaced, removed, cleared or freed.
pub struct HashSet<T, S = crate::core::hash::RandomState> {
p: __ptr<u8>,
}
/// `btree_map::Entry`, rustc's two variants over the block-and-key payload
/// `BTreeEntry` carries, so the shapes are one model with a tag rather
/// than two models. `Vacant` is the first variant and therefore tag 0,
/// `Occupied` tag 1 — the value `busty-codegen` writes comes from
/// `busty_btree_contains`, so the discriminant is a fact about the table
/// rather than a guess at the call site, and both payload slots are
/// written by the same instruction sequence.
///
/// The payload structs are declared before the enum that names them: a
/// prelude item whose field names a type declared *below* it registers no
/// layout, and every instantiation is then refused as "declared without a
        /// layout this build can build". That is the order this needs, not a
/// property of the module it sits in.
pub mod btree_map {
pub use crate::std::collections::BTreeEntry;
/// The seven walks of the sorted table, as values a program can name, hold in a
/// field and step — rustc's `btree_map::{Iter, IterMut, IntoIter, Keys, Values,
/// ValuesMut, IntoValues}`. `serde_json` names every one of them as the field type
/// of an iterator struct it writes itself, which is the wall these exist for.
///
/// Each is the table's block and the two ends of the range the walk covers: `at`
/// is the next entry from the front and `end` one past the last from the back, so
/// `next` and `next_back` take from opposite ends of one range and meet in the
/// middle, exactly the pair rustc's iterators carry. The block is one word the map
/// owns — the walk borrows it, so no destructor here gives it back, and an owning
/// walk (`IntoIter`, `IntoValues`) is the one whose table the caller moved in.
///
/// `next` is the checker's, not a body here: the entry at an index is the runtime's
/// (`busty_btree_key_at`/`busty_btree_val_at`), which no prelude body can call.
pub struct Iter<'a, K, V> {
map: __ptr<u8>,
at: usize,
end: usize,
}
pub struct IterMut<'a, K, V> {
map: __ptr<u8>,
at: usize,
end: usize,
}
pub struct IntoIter<K, V> {
map: __ptr<u8>,
at: usize,
end: usize,
}
pub struct Keys<'a, K, V> {
map: __ptr<u8>,
at: usize,
end: usize,
}
pub struct Values<'a, K, V> {
map: __ptr<u8>,
at: usize,
end: usize,
}
pub struct ValuesMut<'a, K, V> {
map: __ptr<u8>,
at: usize,
end: usize,
}
pub struct IntoValues<K, V> {
map: __ptr<u8>,
at: usize,
end: usize,
}
pub struct VacantEntry<'a, K, V> {
map: __ptr<u8>,
key: K,
}
pub struct OccupiedEntry<'a, K, V> {
map: __ptr<u8>,
key: K,
}
pub enum Entry<'a, K, V> {
Vacant(VacantEntry<'a, K, V>),
Occupied(OccupiedEntry<'a, K, V>),
}
}
/// `btree_set::Iter`: rustc's borrowed walk of the sorted set, which `quote`
/// names as an associated type's value (`type Iter = btree_set::Iter<'q, T>`).
///
/// The struct is the map's walk with one column: the table's block and the two
/// ends of the range, so `next` reads the key at the cursor and nothing else —
/// exactly what `btree_map::Keys` does. rustc's `BTreeSet::iter` answers this
/// type and not a borrow of the set, which is why the name has to exist: a
/// program that writes the type in a signature is asking for a value that
/// carries a cursor, and `s.iter()` answers this one whenever the position names
/// it.
pub mod btree_set {
pub use crate::std::collections::BTreeSet;
pub struct Iter<'a, T> {
map: __ptr<u8>,
at: usize,
end: usize,
}
}
/// `std::collections::LinkedList`: order is the type's definition, so the
/// model is the structure rustc's is — a doubly linked list whose nodes are
/// separate allocations, with the head, the tail and the length on the value
/// itself (three words, which is rustc's size for it too).
///
/// A node is `{ value, next, prev }` with the value first, so a node's
/// address is its value's and an iterator's one reference is that address.
/// `std_runtime.c` makes and frees the nodes; `busty-codegen`'s `list`
/// module is what passes it the width and the alignment a node needs.
///
/// What a program can do with one here: `new`, `push_front`, `push_back`,
/// `len`, `is_empty`, `clear`, `for item in &list`, and the two pops —
/// which the checker answers rather than a body here, because their
/// answer is an `Option<T>` and an `Option` of a type parameter is not a
/// type this build can name in a declaration.
///
/// An element's destructor runs: a node owns its value, so `clear` and the
/// end of a binding both drain the list through a pop per node and release
/// the value out of it — a `String`, a `Box`, a struct holding either, and a
/// struct with its own `impl Drop` are one path, because whether a value
/// needs releasing is the emitter's question and not a list of types here.
///
/// `insert`, `append` and `split_off` refuse by name — each names its own
/// method — rather than answering with a value this build cannot match rustc
/// on. The rest of rustc's surface is absent and
/// named here so the absence is a decision rather than an oversight:
/// `front`, `back`, `front_mut`, `back_mut` (`this build cannot spell a
/// return type that borrows a type parameter` — the wall `Rc::get_mut`
/// meets), `remove` (`Option<T>` again), `retain`/`drain`/`iter_mut` and
/// `iter` (a walk this build only writes as `for item in &list`).
pub struct LinkedList<T> {
head: usize,
tail: usize,
len: usize,
}
impl<T> LinkedList<T> {
/// An empty list: three zero words and no allocation, so `new` is a
/// value rather than a call into the runtime.
pub fn new() -> Self {
LinkedList { head: 0, tail: 0, len: 0 }
}
pub fn push_back(&mut self, value: T) {
__busty_list_push_back(self, value)
}
pub fn push_front(&mut self, value: T) {
__busty_list_push_front(self, value)
}
pub fn len(&self) -> usize {
__busty_list_len(self)
}
pub fn is_empty(&self) -> bool {
__busty_list_len(self) == 0
}
/// Every node goes back to the allocator and the list is empty again.
/// A second `clear` finds nothing to free, which is what makes reuse
/// after one ordinary.
pub fn clear(&mut self) {
__busty_list_clear(self)
}
pub fn insert(&mut self, index: usize, value: T) {
__busty_list_insert_not_built()
}
pub fn append(&mut self, other: &mut LinkedList<T>) {
__busty_list_append_not_built()
}
pub fn split_off(&mut self, at: usize) -> LinkedList<T> {
__busty_list_split_off_not_built()
}
}
fn __busty_list_push_back<T>(this: &mut LinkedList<T>, value: T) {
loop {}
}
fn __busty_list_push_front<T>(this: &mut LinkedList<T>, value: T) {
loop {}
}
fn __busty_list_len<T>(this: &LinkedList<T>) -> usize {
loop {}
}
fn __busty_list_clear<T>(this: &mut LinkedList<T>) {
loop {}
}
fn __busty_list_insert_not_built<T>() -> T {
loop {}
}
fn __busty_list_append_not_built<T>() -> T {
loop {}
}
fn __busty_list_split_off_not_built<T>() -> T {
loop {}
}
// `VecDeque`: a ring a runtime owns (`std_runtime.c`), reached through
// the compiler's own methods — `new`, `with_capacity`, `push_back`,
// `push_front`, `pop_back`, `pop_front`, `clear`, `reserve`, `len`,
// `is_empty` — so no body here is reached. The block rides as one
// pointer, exactly as the two maps' do. The element is the
// instantiation's argument and its width is what the runtime is told;
// order, front to back, is the contract every one of those methods
// keeps, wrap or no wrap.
pub struct VecDeque<T> {
p: __ptr<u8>,
}
// `BinaryHeap`: rustc's max-heap, and the one table in this module whose
// *order* a program can see — `pop` answers the greatest element, whatever
// the insertion order was. No runtime owns it: the buffer is a `Vec<T>` this
// declaration lays out, and every method below is a real body, so a heap of
// any element type is monomorphised like any other generic type.
//
// It is a **sift**, the shape std's is: `push` puts the element at the end
// and walks it up while it is greater than its parent, `pop` moves the last
// element into the root and walks it down. `Vec::swap(i, j)` takes the two
// indices in one call, so no borrow of the buffer is alive across a write.
// The complexity is the contract — `push` and `pop` are `O(log n)` and
// `peek` is the root — and a scan for the greatest element would be `O(n)`
// in both while printing exactly the same bytes, which is a shape no
// conformance case can see and a `while let Some(&t) = h.peek()` loop turns
// quadratic.
//
// The impl blocks split the way rustc's do: `len`, `is_empty`, `clear`,
// `reserve`, `new`, `with_capacity` and `peek` are `impl<T>`, so a
// `BinaryHeap<String>` has a length even though `String` is not `Ord` here
// yet, and only `push`/`pop` ask for the ordering they use.
pub struct BinaryHeap<T> {
data: Vec<T>,
}
impl<T> BinaryHeap<T> {
pub fn new() -> BinaryHeap<T> {
BinaryHeap { data: Vec::new() }
}
pub fn with_capacity(capacity: usize) -> BinaryHeap<T> {
BinaryHeap { data: Vec::with_capacity(capacity) }
}
pub fn len(&self) -> usize {
self.data.len()
}
pub fn is_empty(&self) -> bool {
self.data.is_empty()
}
pub fn clear(&mut self) {
self.data.clear()
}
pub fn reserve(&mut self, additional: usize) {
self.data.reserve(additional)
}
pub fn peek(&self) -> Option<&T> {
if self.data.len() == 0 {
None
} else {
Some(&self.data[0])
}
}
}
impl<T: Ord> BinaryHeap<T> {
pub fn push(&mut self, value: T) {
self.data.push(value);
let mut i = self.data.len() - 1;
while i > 0 {
let parent = (i - 1) / 2;
if self.data[i] > self.data[parent] {
self.data.swap(i, parent);
i = parent;
} else {
i = 0;
}
}
}
pub fn pop(&mut self) -> Option<T> {
let n = self.data.len();
if n == 0 {
return None;
}
self.data.swap(0, n - 1);
let out = self.data.pop();
let last = self.data.len();
let mut i = 0;
loop {
let left = 2 * i + 1;
if left >= last {
break;
}
let mut big = left;
let right = left + 1;
if right < last && self.data[right] > self.data[left] {
big = right;
}
if self.data[big] > self.data[i] {
self.data.swap(i, big);
i = big;
} else {
break;
}
}
out
}
}
}
"#),
    // always
    ("", r#"/// `std::num`: rustc re-exports `core::num` here, and a crate reaches the
"#),
    // num
    //
    // `std::num` re-exports `core::num`, and that floor module is demand-only: a crate
    // that names none of these pays for neither. The `pub use` is one line because
    // `declared_names` reads a re-export from the line it is written on — a brace list
    // wrapped across two declares nothing, and the fragment is then kept only by the
    // word `num` rather than by every name it serves.
    ("num", r#"/// wrappers through whichever of the two paths it writes. The items stay
pub mod num {
pub use crate::core::num::{FpCategory, NonZeroI128, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroI8, NonZeroIsize, NonZeroU128, NonZeroU16, NonZeroU32, NonZeroU64, NonZeroU8, NonZeroUsize, Saturating, TryFromIntError, Wrapping};
}
"#),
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
    ("alloc", r#"pub mod alloc {
/// `std::alloc::Layout`: rustc declares it in `core::alloc` and re-exports
/// it here and in `alloc::alloc`; this build declares it once, beside the
/// allocator that allocates with it, so the three paths are one type.
pub use crate::__busty_alloc_crate::alloc::Layout;
pub mod borrow {
use crate::std::result::Result;
/// `alloc::borrow::Cow`: rustc's enum, two variants wide —
/// `Borrowed(&'a B)` and `Owned(<B as ToOwned>::Owned)`. `B` is `str`
/// in every use this build lays out, and the owned half is the
/// `String` a `str` owns, so an owned `Cow` holds one buffer. The tag
/// is the enum's own, which is what makes `Cow::Borrowed(s)` and
/// `Cow::Owned(s)` patterns a crate can write.
pub enum Cow<'a, B: ?Sized> {
Borrowed(&'a B),
Owned(String),
}
/// `Clone`: the borrowed variant copies its reference, the owned one its
/// bytes. A kernel body, because the pattern that would write it —
/// `match self { Cow::Borrowed(b) => b, ... }` — binds a payload through
/// a reference, which this build refuses at the binding.
impl<'a, B: ?Sized> Clone for Cow<'a, B> {
fn clone(&self) -> Cow<'a, B> {
__busty_cow_clone(self)
}
}
fn __busty_cow_clone<'a, B: ?Sized>(each: &Cow<'a, B>) -> Cow<'a, B> {
loop {}
}
/// `Display`: the text of whichever half is live, which is the view
/// `as_ref` answers — a `Cow` is written as the string it borrows or
/// owns, never as the enum. rustc declares this once over
/// `B: Display + ToOwned + ?Sized`; the only `B` this build lays out is
/// `str`, so the one instantiation is the whole of it and a `Cow` of
/// anything else is a bound that fails rather than an answer invented.
impl<'a> crate::core::fmt::Display for Cow<'a, str> {
pub fn fmt(&self, f: &mut crate::core::fmt::Formatter) -> crate::core::fmt::Result {
f.write_str(self.as_ref());
crate::core::fmt::Result::Ok(())
}
}
/// `Debug`: the text of whichever half is live, quoted and escaped the way a
/// `&str` prints. rustc declares this once over `B: Debug + ToOwned + ?Sized`;
/// this build lays out one `B`, so the row is `str`'s alone — the same
/// narrowing, for the same reason, that `Display` above carries. clap_builder's
/// `ErrorInner` holds a `Option<Cow<'static, str>>` in a `#[derive(Debug)]`
/// struct, and without the row the derive's bound on the payload failed on a
/// type rustc proves.
impl<'a> crate::core::fmt::Debug for Cow<'a, str> {
pub fn fmt(&self, f: &mut crate::core::fmt::Formatter) -> crate::core::fmt::Result {
f.write_str_debug(self.as_ref().as_bytes());
crate::core::fmt::Result::Ok(())
}
}
/// `Deref`: the text of whichever half is live, the same view `as_ref`
/// answers. `Target` is the unsized `str` — rustc's `Deref::Target` is
/// `?Sized` — so `&**self` over a `Cow` is the `&str` rustc answers, and
/// `Cow<str>`'s own methods are reached through this one level by the
/// method lookup that walks a user `Deref`. rustc declares it over
/// `B: ?Sized + ToOwned`; `str` and `[u8]` are the two `B` this build
/// lays out, and each names its own row below because the owned half
/// reads a `String` in one and a `Vec<u8>` in the other.
impl<'a> crate::core::ops::Deref for Cow<'a, str> {
type Target = str;
fn deref(&self) -> &str {
match self {
Cow::Borrowed(text) => *text,
Cow::Owned(text) => text.as_str(),
}
}
}
/// `Deref` for the byte `Cow`: the bytes of whichever half is live, which
/// is the same two words the text row answers — a borrowed payload is the
/// pair the variant holds, and an owned one is the `Vec<u8>`'s buffer. The
/// row is rustc's `Deref for Cow<'_, [u8]>` and without it every method of
/// `[u8]` is an `E0599` on the enum, which is not true about `Cow`.
impl<'a> crate::core::ops::Deref for Cow<'a, [u8]> {
type Target = [u8];
fn deref(&self) -> &[u8] {
match self {
Cow::Borrowed(bytes) => bytes,
Cow::Owned(bytes) => bytes.as_slice(),
}
}
}
/// `String::from_utf8_lossy`: the text of a byte string, with each byte
/// sequence that is not UTF-8 replaced by `U+FFFD`. rustc answers
/// `Cow::Borrowed` when the whole input is text and owns a copy only when
/// it is not, and this body is that shape: the borrowed half is the
/// validator's own view, so a valid input costs no copy.
///
/// The substitution is `Utf8Error`'s two numbers, which is the whole rule:
/// `error_len = Some(n)` means the sequence that cannot be text claims `n`
/// bytes and becomes one replacement, and `error_len = None` means the input
/// ended inside a sequence that was well-formed so far, so the rest of it
/// becomes one replacement. Answering the borrowed half for every input
/// would be right on text and silently wrong on the only input this
/// function exists for.
pub fn from_utf8_lossy<'a>(bytes: &'a [u8]) -> Cow<'a, str> {
match crate::std::str::from_utf8(bytes) {
Ok(text) => Cow::Borrowed(text),
Err(_) => {
let mut out = String::with_capacity(bytes.len());
let mut at = 0;
while at < bytes.len() {
match crate::std::str::from_utf8(&bytes[at..]) {
Ok(text) => {
out.push_str(text);
at = bytes.len();
}
Err(error) => {
let valid = error.valid_up_to();
match crate::std::str::from_utf8(&bytes[at..at + valid]) {
Ok(text) => out.push_str(text),
Err(_) => {}
}
at = at + valid;
let claimed = match error.error_len() {
Some(n) => n,
None => bytes.len() - at,
};
out.push('\u{fffd}');
at = at + claimed;
}
}
}
Cow::Owned(out)
}
}
}
}
}
pub mod borrow {
pub use crate::std::alloc::borrow::Cow;
/// `std::borrow::ToOwned`: rustc's trait lives in `alloc::borrow` and is
/// re-exported here, which is where a crate that writes
/// `use std::borrow::ToOwned;` — serde_core does, at `de/impls.rs:1982` —
/// reaches it. The trait is declared once, in `alloc::borrow`, so
/// `std::borrow::ToOwned` and `alloc::borrow::ToOwned` are one trait.
pub use crate::__busty_alloc_crate::borrow::ToOwned;
/// `std::borrow::Borrow`, the same one-trait-two-paths arrangement
/// `ToOwned` above has: declared in `alloc::borrow`, reached here.
pub use crate::__busty_alloc_crate::borrow::Borrow;
}
/// `std::string`: the one item rustc re-exports from `alloc::string` into this
/// module. `String` itself is a builtin of this build, reached by its own path.
pub mod string {
pub use crate::__busty_alloc_crate::string::ToString;
}
"#),

    // rc
    ("rc", r#"/// `std::rc`: one allocation, a strong count, a weak count, and the value.
///
/// The block is `{ value: T, strong: i64, weak: i64 }`, with the two counts
/// past the value at a multiple of eight so the value's address is the
/// block's. `Rc::new` writes one strong count and one weak count — the
/// implicit weak every strong handle owns, which is what keeps a `Weak`'s
/// block alive after the last `Rc` is gone — `downgrade` adds a weak count,
/// `upgrade` takes a strong one only while some strong handle is alive, and
/// dropping the last strong handle runs the value's own glue and then gives
/// up the implicit weak. The weak count reaching zero returns the block to
/// the allocator, which is the only thing `Weak`'s own drop can do.
///
/// The counters are plain integers, not atomics: an `Rc` is not `Sync`, so
/// there is no second thread whose ordering they would have to answer.
///
/// `Rc::get_mut`/`make_mut`/`try_unwrap` are **not here**, and that is a
/// front-end wall rather than a gap: each returns a reference to the type
/// parameter's value (`&mut T`, `T` out of a shared handle), and a function
/// returning a reference to a *type parameter* is refused by this build. A
/// program that needs one meets a name that is not declared rather than a
/// count that lies.
pub mod rc {
/// The shipped `Option`, imported under a name that is not the word
/// `Option`: a type position wants the enum's own identity here, and the
/// builtin reading of the bare name would make the signature and the
/// constructor two different types.
pub use crate::std::option::Option as UpgradeResult;
pub struct Rc<T: ?Sized> {
p: __ptr<T>,
}
// The word is the block's address and the value is that block's first
// field, so the target of the dereference is the pointer's own pointee —
// the same arrangement `Arc` has, and `?Sized` for the same reason: the
// pointee may be a trait object.
impl<T: ?Sized> core::ops::Deref for Rc<T> {
type Target = T;
fn deref(&self) -> &T {
&*self.p
}
}
/// `Rc<T>`'s own `Clone`, rustc's impl — the row `r.clone()` needs. Without it
/// the call fell through the deref walk to `T`'s own `Clone` and answered the
/// pointee (`String` for an `Rc<String>`): the same text, one strong count
/// instead of two, and no error anywhere.
impl<T> Clone for Rc<T> {
fn clone(&self) -> Rc<T> {
__busty_rc_clone(self)
}
}
impl<T> Rc<T> {
pub fn new(value: T) -> Self {
__busty_rc_new(value)
}
pub fn clone(this: &Rc<T>) -> Self {
__busty_rc_clone(this)
}
pub fn strong_count(this: &Rc<T>) -> usize {
__busty_rc_strong_count(this)
}
pub fn weak_count(this: &Rc<T>) -> usize {
__busty_rc_weak_count(this)
}
pub fn downgrade(this: &Rc<T>) -> Weak<T> {
__busty_rc_downgrade(this)
}
pub fn ptr_eq(a: &Rc<T>, b: &Rc<T>) -> bool {
__busty_rc_ptr_eq(a, b)
}
/// The value itself while this is the only handle to it. A live
/// `Weak` counts as a reader and refuses the borrow, which is rustc's
/// rule and not a choice: it could upgrade and see the write.
pub fn get_mut(this: &mut Rc<T>) -> UpgradeResult<&mut T> {
__busty_rc_get_mut(this)
}
}
impl<T: Clone> Rc<T> {
/// The value itself, cloned first when this handle is not the only one.
pub fn make_mut(this: &mut Rc<T>) -> &mut T {
let shared: &Rc<T> = &*this;
if __busty_rc_strong_count(shared) != 1 || __busty_rc_weak_count(shared) != 0 {
let value: T = (**this).clone();
*this = Rc::new(value);
}
match Rc::get_mut(this) {
Some(value) => value,
None => { loop {} }
}
}
}
pub struct Weak<T> {
p: __ptr<T>,
}
impl<T> Weak<T> {
pub fn new() -> Self {
__busty_weak_new()
}
/// `Some` only while some strong handle is alive. The count and the
/// handle it authorizes are one backend instruction pair, and a
/// single thread cannot split them.
pub fn upgrade(&self) -> UpgradeResult<Rc<T>> {
__busty_weak_upgrade(self)
}
pub fn strong_count(&self) -> usize {
__busty_weak_strong_count(self)
}
pub fn weak_count(&self) -> usize {
__busty_weak_weak_count(self)
}
}
fn __busty_rc_new<T>(value: T) -> Rc<T> {
loop {}
}
fn __busty_rc_clone<T>(this: &Rc<T>) -> Rc<T> {
loop {}
}
fn __busty_rc_strong_count<T>(this: &Rc<T>) -> usize {
loop {}
}
fn __busty_rc_weak_count<T>(this: &Rc<T>) -> usize {
loop {}
}
fn __busty_rc_downgrade<T>(this: &Rc<T>) -> Weak<T> {
loop {}
}
fn __busty_rc_ptr_eq<T>(a: &Rc<T>, b: &Rc<T>) -> bool {
loop {}
}
fn __busty_rc_get_mut<T>(this: &mut Rc<T>) -> UpgradeResult<&mut T> {
loop {}
}
fn __busty_weak_new<T>() -> Weak<T> {
loop {}
}
fn __busty_weak_upgrade<T>(this: &Weak<T>) -> UpgradeResult<Rc<T>> {
loop {}
}
fn __busty_weak_strong_count<T>(this: &Weak<T>) -> usize {
loop {}
}
fn __busty_weak_weak_count<T>(this: &Weak<T>) -> usize {
loop {}
}
}
"#),
    // io
    ("io", r#"pub mod io {
/// `std::io::Result<T>`: the `Result` this module's functions return, with
/// the io `Error` fixed as its error type. rustc models it as a public type
/// alias exactly here, so a signature writes `std::io::Result<()>` and names
/// this module's `Error` without importing the prelude enum.
pub type Result<T> = crate::std::result::Result<T, Error>;
pub enum ErrorKind {
NotFound,
PermissionDenied,
AlreadyExists,
IsADirectory,
NotADirectory,
InvalidInput,
Other,
/// `ENOTEMPTY`: `rmdir` on a directory that still holds entries.
DirectoryNotEmpty,
/// `WriteZero`: `Write::write_all` answered by a writer that takes no
/// bytes, which is rustc's own error for one that cannot progress.
WriteZero,
/// `InvalidData`: bytes that are not the text they claim to be —
/// `fs::read_to_string` on a file that is not UTF-8.
InvalidData,
/// `Interrupted`: `EINTR`, a call the signal handler cut short.
Interrupted,
/// `TimedOut`: a pipe or descriptor that answered nothing in time.
TimedOut,
/// `BrokenPipe`: `EPIPE`, a write to a reader that has gone.
BrokenPipe,
/// `WouldBlock`: a non-blocking call with nothing ready.
WouldBlock,
/// `UnexpectedEof`: the input ended inside what it said it would carry —
/// serde_json's `io::Error::new(ErrorKind::UnexpectedEof, …)`. Appended at
/// the end rather than slotted into rustc's order, because the enum's variant
/// index is the code an `Error` carries and every code below one would move.
UnexpectedEof,
}
impl PartialEq for ErrorKind {
pub fn eq(&self, other: &ErrorKind) -> bool {
self.code() == other.code()
}
}
impl Eq for ErrorKind {}
impl ErrorKind {
/// The variant's own tag, which is what equality and the `error` code
/// in an [`Error`] both carry.
fn code(&self) -> u8 {
match self {
ErrorKind::NotFound => 0,
ErrorKind::PermissionDenied => 1,
ErrorKind::AlreadyExists => 2,
ErrorKind::IsADirectory => 3,
ErrorKind::NotADirectory => 4,
ErrorKind::InvalidInput => 5,
ErrorKind::Other => 6,
ErrorKind::DirectoryNotEmpty => 7,
ErrorKind::WriteZero => 8,
ErrorKind::InvalidData => 9,
ErrorKind::Interrupted => 10,
ErrorKind::TimedOut => 11,
ErrorKind::BrokenPipe => 12,
ErrorKind::WouldBlock => 13,
ErrorKind::UnexpectedEof => 14,
}
}
}
pub struct Error {
/// The kind's own code, which is `ErrorKind`'s tag.
code: u8,
/// The `errno` the failing call left, or `0` for an error this build
/// makes itself (a failed `parse`, which has no OS call behind it).
raw: i32,
/// The text a payload carried — `io::Error::new(kind, e)`'s `e`, rendered —
/// and empty for an error the kernel made or the kind alone names. rustc
/// keeps the payload in a `Box<dyn Error + Send + Sync>` and renders it where
/// the error is printed; this build keeps its rendering, which is the whole of
/// what `Display` asks of it.
message: String,
}
/// `Error::new`'s payload, standing in for rustc's `Into<Box<dyn Error + Send +
/// Sync>>`: this build has no object box to put a payload in, so it keeps the
/// payload's rendering instead — the whole use `Display` makes of one.
///
/// The set is rustc's, as far as it can be checked: `&str` and `String` are the
/// two `From` impls std ships for the box, and the blanket over `Error` is every
/// other error type. A payload outside it — `io::Error::new(kind, 7)` — is
/// `E0277` here as in rustc, which is why the bound is this trait and not
/// `Display`: a `Display` bound accepted a number that rustc refuses.
pub trait ErrorPayload {
fn message(&self) -> String;
}
impl ErrorPayload for &str {
fn message(&self) -> String {
String::from(*self)
}
}
impl ErrorPayload for String {
fn message(&self) -> String {
self.clone()
}
}
impl<E: crate::core::error::Error> ErrorPayload for E {
fn message(&self) -> String {
format!("{}", self)
}
}
impl Error {
/// The error a writer that accepts no bytes answers: rustc's
/// `ErrorKind::WriteZero`, with no `errno` behind it.
pub fn write_zero() -> Error {
Error { code: ErrorKind::WriteZero.code(), raw: 0, message: String::new() }
}
/// rustc's `Error::new`: an error of this kind carrying a payload, which
/// `Display` prints instead of the kind's own sentence.
pub fn new<E: ErrorPayload>(kind: ErrorKind, error: E) -> Error {
Error { code: kind.code(), raw: 0, message: error.message() }
}
/// rustc's `Error::other`: `new(ErrorKind::Other, error)`.
pub fn other<E: ErrorPayload>(error: E) -> Error {
Error { code: ErrorKind::Other.code(), raw: 0, message: error.message() }
}
pub fn kind(&self) -> ErrorKind {
loop {}
}
/// rustc's `raw_os_error`: the `errno` for an error a kernel call
/// produced, and `None` for one this build synthesised.
pub fn raw_os_error(&self) -> Option<i32> {
match self.raw == 0 {
true => None,
false => Some(self.raw),
}
}
}
/// rustc derives `Debug` for `ErrorKind`, and a program that prints a kind —
/// `assert_eq!(err.kind(), ErrorKind::InvalidData)`'s message, a
/// `Debug`-formatted error — needs the variant's own name.
impl Debug for ErrorKind {
pub fn fmt(&self, f: &mut crate::core::fmt::Formatter) -> crate::core::fmt::Result {
match self {
ErrorKind::NotFound => f.write_str("NotFound"),
ErrorKind::PermissionDenied => f.write_str("PermissionDenied"),
ErrorKind::AlreadyExists => f.write_str("AlreadyExists"),
ErrorKind::IsADirectory => f.write_str("IsADirectory"),
ErrorKind::NotADirectory => f.write_str("NotADirectory"),
ErrorKind::InvalidInput => f.write_str("InvalidInput"),
ErrorKind::Other => f.write_str("Other"),
ErrorKind::DirectoryNotEmpty => f.write_str("DirectoryNotEmpty"),
ErrorKind::WriteZero => f.write_str("WriteZero"),
ErrorKind::InvalidData => f.write_str("InvalidData"),
ErrorKind::Interrupted => f.write_str("Interrupted"),
ErrorKind::TimedOut => f.write_str("TimedOut"),
ErrorKind::BrokenPipe => f.write_str("BrokenPipe"),
ErrorKind::WouldBlock => f.write_str("WouldBlock"),
ErrorKind::UnexpectedEof => f.write_str("UnexpectedEof"),
}
}
}
/// rustc derives `Debug` for `io::Error`, and its two shapes are what a program
/// that prints one reads: `Custom { kind: InvalidData, error: "boom" }` for an
/// error a payload made, and `Os { code: 2, kind: NotFound, message: "…" }` for
/// one the kernel made.
impl Debug for Error {
pub fn fmt(&self, f: &mut crate::core::fmt::Formatter) -> crate::core::fmt::Result {
if self.raw != 0 {
f.write_str("Os { code: ");
f.write_int(self.raw as i64);
f.write_str(", kind: ");
crate::core::fmt::Debug::fmt(&self.kind(), f);
f.write_str(", message: ");
crate::core::fmt::Debug::fmt(&__busty_strerror(self.raw), f);
f.write_str(" }");
} else if self.message.is_empty() {
f.write_str("Kind(");
crate::core::fmt::Debug::fmt(&self.kind(), f);
f.write_str(")");
} else {
f.write_str("Custom { kind: ");
crate::core::fmt::Debug::fmt(&self.kind(), f);
f.write_str(", error: ");
crate::core::fmt::Debug::fmt(&self.message.as_str(), f);
f.write_str(" }");
}
crate::core::fmt::Result::Ok(())
}
}
/// `impl std::error::Error for io::Error`: the trait serde_json forwards
/// `source` through. rustc keeps the payload in a box and answers the payload's
/// own `source`; this build keeps the payload's *rendering*, so there is no
/// object left to ask and the answer is `None`.
impl crate::core::error::Error for Error {
fn source(&self) -> Option<&dyn crate::core::error::Error> {
None
}
}
/// rustc's rendering: the C library's text for the `errno`, then the
/// number — `No such file or directory (os error 2)`. An error this build
/// synthesised has no `errno` (a failed `parse`), and prints the kind's
/// name where rustc prints that operation's own message.
impl Display for Error {
pub fn fmt(&self, f: &mut crate::core::fmt::Formatter) -> crate::core::fmt::Result {
match self.raw == 0 {
// A payload is what rustc prints, and the kind's own name is only the
// answer when there is none: `io::Error::new(ErrorKind::InvalidData,
// "boom")` prints `boom`, and `io::Error::from(ErrorKind::InvalidData)`
// prints `invalid data`.
true => {
if self.message.is_empty() {
f.write_str(kind_name(self.kind()));
} else {
f.write_str(self.message.as_str());
}
}
false => {
f.write_str(__busty_strerror(self.raw));
f.write_str(" (os error ");
f.write_int(self.raw as i64);
f.write_str(")");
}
}
crate::core::fmt::Result::Ok(())
}
}
fn kind_name(kind: ErrorKind) -> &'static str {
match kind {
ErrorKind::NotFound => "entity not found",
ErrorKind::PermissionDenied => "permission denied",
ErrorKind::AlreadyExists => "entity already exists",
ErrorKind::IsADirectory => "is a directory",
ErrorKind::NotADirectory => "not a directory",
ErrorKind::InvalidInput => "invalid input parameter",
ErrorKind::Other => "uncategorized error",
ErrorKind::DirectoryNotEmpty => "directory not empty",
ErrorKind::WriteZero => "failed to write whole buffer",
ErrorKind::InvalidData => "invalid data",
ErrorKind::Interrupted => "interrupted function call",
ErrorKind::TimedOut => "timed out",
ErrorKind::BrokenPipe => "broken pipe",
ErrorKind::WouldBlock => "operation would block",
ErrorKind::UnexpectedEof => "unexpected end of file",
}
}
fn __busty_strerror(raw: i32) -> &'static str {
loop {}
}
pub enum SeekFrom {
Start(u64),
End(i64),
Current(i64),
}
/// Where a byte string stopped being text, and how much of it the
/// offending sequence claimed: rustc's `valid_up_to` is the offset of the
/// first byte that starts nothing, and `error_len` is `None` when the
/// input ended inside a sequence that was well-formed so far and
/// `Some(n)` when the sequence's `n`th byte is the first that cannot
/// belong to it.
///
/// The two numbers travel as the one word the validator answers —
/// `((valid_up_to + 1) << 3) | error_len`, `busty-codegen`'s
/// `utf8_prefix` — so the error the checker builds and both accessors read
/// the same slot: `valid_up_to` unpacks it in the backend, `error_len`
/// here, and a zero `error_len` is the `None`.
pub struct Utf8Error {
packed: usize,
}
impl Utf8Error {
pub fn valid_up_to(&self) -> usize {
loop {}
}
/// The value `from_utf8` answers with: the offset the text stopped at.
/// `alloc::string::FromUtf8Error` carries that offset rather than the value — its
/// type exists for every crate while this one is demand-gated — so the error is
/// rebuilt from it where this type is spliced.
pub fn from_offset(valid_up_to: usize) -> Utf8Error {
Utf8Error { packed: valid_up_to }
}
pub fn error_len(&self) -> Option<usize> {
let claimed = self.packed & 7;
if claimed == 0 {
None
} else {
Some(claimed)
}
}
}
/// rustc's two sentences, byte for byte, because a program that prints a failed
/// conversion compares them: a sequence that cannot be text names the bytes it
/// claimed and where it began, and an input that ended inside one names the
/// index it ended at. `Some(n)` is the first sentence, `None` the second — the
/// same two numbers `from_utf8_lossy` substitutes by.
impl Display for Utf8Error {
pub fn fmt(&self, f: &mut crate::core::fmt::Formatter) -> crate::core::fmt::Result {
match self.error_len() {
Some(claimed) => {
write!(f, "invalid utf-8 sequence of {} bytes from index {}", claimed, self.valid_up_to());
}
None => {
write!(f, "incomplete utf-8 byte sequence from index {}", self.valid_up_to());
}
}
crate::core::fmt::Result::Ok(())
}
}
/// rustc derives `Debug` for this struct over its two fields — `Utf8Error {
/// valid_up_to: 0, error_len: Some(1) }` — and the `error_len` half prints
/// through `Option`'s own `Debug`, which is what makes it write `None` rather
/// than the number zero.
impl Debug for Utf8Error {
pub fn fmt(&self, f: &mut crate::core::fmt::Formatter) -> crate::core::fmt::Result {
f.write_str("Utf8Error { valid_up_to: ");
write!(f, "{}", self.valid_up_to());
f.write_str(", error_len: ");
write!(f, "{:?}", self.error_len());
f.write_str(" }");
crate::core::fmt::Result::Ok(())
}
}
/// rustc's `Utf8Error` is `Copy`, `Clone`, `PartialEq` and `Eq` by derive, and a
/// crate that carries one inside its own error enum carries those bounds with it —
/// `csv` derives `Clone, Debug, Eq, PartialEq` over `DeserializeErrorKind`, whose
/// `InvalidUtf8` arm holds this type. The pair compared is the one rustc's derive
/// compares, `(valid_up_to, error_len)`, not the packed word: `from_offset` writes
/// the offset alone, so two words that differ need not be two errors that differ.
impl Clone for Utf8Error {
pub fn clone(&self) -> Utf8Error {
*self
}
}
impl Copy for Utf8Error {}
impl PartialEq for Utf8Error {
pub fn eq(&self, other: &Utf8Error) -> bool {
if self.valid_up_to() != other.valid_up_to() {
return false;
}
match self.error_len() {
Some(mine) => match other.error_len() {
Some(theirs) => mine == theirs,
None => false,
},
None => match other.error_len() {
Some(_) => false,
None => true,
},
}
}
}
impl Eq for Utf8Error {}
/// `Utf8Error` is an error type in rustc, and the two methods a `dyn Error` is
/// asked for are the trait's provided ones: `source` is `None` (the error names
/// where the text stopped; there is no cause behind it) and `description` is the
/// deprecation sentence rustc answers for every impl that does not write one.
impl crate::core::error::Error for Utf8Error {}
pub trait Read {
fn read(&mut self, buf: &mut [u8]) -> Result<usize>;
}
/// `std::io::Bytes`: the adaptor `Read::bytes` hands back, one byte a turn,
/// with `Ok(0)` from `read` being the end of the stream.
///
/// rustc's `Read::bytes` is a *provided* method — a trait method with a body
/// rustc writes — and this build writes no trait method body, so
/// `reader.bytes()` is the checker calling the constructor below. The field is
/// private because nothing but that constructor may build one, and both the
/// constructor and the walk are real source this build compiles.
pub struct Bytes<R> {
inner: R,
}
/// What `Read::bytes` forwards to: rustc's `Bytes { inner: reader }`, as the
/// one function that may name the private field.
pub fn bytes_of<R: Read>(reader: R) -> Bytes<R> {
Bytes { inner: reader }
}
impl<R: Read> crate::core::iter::Iterator for Bytes<R> {
type Item = Result<u8>;
fn next(&mut self) -> Option<Result<u8>> {
let mut buf = [0u8; 1];
match self.inner.read(&mut buf) {
Ok(0) => None,
Ok(_) => Some(Ok(buf[0])),
Err(error) => Some(Err(error)),
}
}
}
pub trait Write {
fn write(&mut self, buf: &[u8]) -> Result<usize>;
/// rustc's trait declares `flush` and every impl must answer it; the
/// build's `write_all`, which rustc provides from `write`, is the
/// method this trait carries beyond them.
fn flush(&mut self) -> Result<()>;
}
/// `Write::write_all`, which rustc provides from `write`: the buffer is
/// taken a run at a time until it is empty, and a writer that accepts
/// nothing is `WriteZero`. This build has no provided methods, so the
/// checker lowers `write_all` on a `dyn Write` receiver to this call.
pub fn write_all(w: &mut dyn Write, buf: &[u8]) -> Result<()> {
let mut rest: &[u8] = buf;
let mut out = Ok(());
loop {
if rest.len() == 0 {
break;
}
match w.write(rest) {
Ok(n) => {
if n == 0 {
out = Err(Error::write_zero());
break;
}
rest = &rest[n..];
}
Err(error) => {
out = Err(error);
break;
}
}
}
out
}
/// The same walk for a concrete writer: `write_all` on a type with its own
/// `impl Write`, where the call is the impl's own `write` and no table is
/// built.
pub fn write_all_of<W: Write>(w: &mut W, buf: &[u8]) -> Result<()> {
let mut rest: &[u8] = buf;
let mut out = Ok(());
loop {
if rest.len() == 0 {
break;
}
match w.write(rest) {
Ok(n) => {
if n == 0 {
out = Err(Error::write_zero());
break;
}
rest = &rest[n..];
}
Err(error) => {
out = Err(error);
break;
}
}
}
out
}
pub trait Seek {
fn seek(&mut self, pos: SeekFrom) -> Result<u64>;
}
/// `impl From<ErrorKind> for Error`: rustc's own conversion, and the one way
/// this build's `fs` names an error it makes itself. The `errno` field is
/// zero, which is what makes `raw_os_error` answer `None` — no kernel call
/// produced it.
impl From<ErrorKind> for Error {
pub fn from(kind: ErrorKind) -> Error {
Error { code: kind.code(), raw: 0, message: String::new() }
}
}
/// `std::io::BufRead`: a reader that hands out the bytes it has buffered, and the
/// one thing a caller may then say about them, how many it has used.
///
/// rustc's trait is `BufRead: Read` and provides `read_until`, `read_line`,
/// `lines` and `split` on top of the two below; this build writes no provided
/// method body, so the supertrait and the two required methods are the surface,
/// and a call to a provided one is refused by name rather than answered.
pub trait BufRead: Read {
fn fill_buf(&mut self) -> Result<&[u8]>;
fn consume(&mut self, amt: usize);
}
/// `std::io::BufReader<R>`: rustc's buffered reader over a `Read`, with the same
/// fields — the reader, the buffer, and the two cursors that say which part of
/// the buffer a `fill_buf` hands out.
///
/// rustc allocates the buffer at the capacity it was built with on the first
/// read; this one allocates that length up front, because the first read is the
/// only one that needs it and a buffer that grows would have to be resized while
/// the caller holds the slice it handed out.
pub struct BufReader<R> {
inner: R,
buf: Vec<u8>,
pos: usize,
cap: usize,
}
impl<R: Read> BufReader<R> {
/// rustc's `DEFAULT_BUF_SIZE`, which `new` asks for.
pub fn new(inner: R) -> BufReader<R> {
BufReader::with_capacity(8192, inner)
}
pub fn with_capacity(capacity: usize, inner: R) -> BufReader<R> {
let mut buf: Vec<u8> = Vec::new();
let mut i = 0;
while i < capacity {
buf.push(0u8);
i += 1;
}
BufReader { inner, buf, pos: 0, cap: 0 }
}
pub fn get_ref(&self) -> &R {
&self.inner
}
pub fn get_mut(&mut self) -> &mut R {
&mut self.inner
}
pub fn into_inner(self) -> R {
self.inner
}
pub fn capacity(&self) -> usize {
self.buf.len()
}
/// The bytes the buffer holds and has not handed out: rustc's `buffer`.
pub fn buffer(&self) -> &[u8] {
&self.buf[self.pos..self.cap]
}
/// Refill an empty buffer, and answer how many bytes are buffered after it. A
/// read of zero is the end of the stream and leaves the buffer empty, so the
/// next caller sees the same zero.
fn fill(&mut self) -> Result<usize> {
if self.pos < self.cap {
return Ok(self.cap - self.pos);
}
let n = match self.inner.read(&mut self.buf[..]) {
Ok(n) => n,
Err(error) => return Err(error),
};
self.pos = 0;
self.cap = n;
Ok(n)
}
}
impl<R: Read> Read for BufReader<R> {
fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
// A caller's buffer at least as large as ours reads straight through, which is
// rustc's own shortcut: buffering a full-size read only copies it once more.
if self.pos == self.cap && buf.len() >= self.buf.len() {
return self.inner.read(buf);
}
let filled = match self.fill() {
Ok(n) => n,
Err(error) => return Err(error),
};
let mut n = filled;
if n > buf.len() {
n = buf.len();
}
let mut i = 0;
while i < n {
buf[i] = self.buf[self.pos + i];
i += 1;
}
self.pos += n;
Ok(n)
}
}
impl<R: Read> BufRead for BufReader<R> {
fn fill_buf(&mut self) -> Result<&[u8]> {
match self.fill() {
Ok(_) => Ok(&self.buf[self.pos..self.cap]),
Err(error) => Err(error),
}
}
fn consume(&mut self, amt: usize) {
let mut n = amt;
if n > self.cap - self.pos {
n = self.cap - self.pos;
}
self.pos += n;
}
}
impl<R: Read + Seek> Seek for BufReader<R> {
fn seek(&mut self, pos: SeekFrom) -> Result<u64> {
// The bytes already buffered are the ones a relative seek must give back, which
// is why rustc discards the buffer and corrects a `Current` by its length.
let buffered = self.cap - self.pos;
self.pos = 0;
self.cap = 0;
let asked = match pos {
SeekFrom::Current(n) => SeekFrom::Current(n - (buffered as i64)),
other => other,
};
self.inner.seek(asked)
}
}
}
"#),
    // fs
    ("fs", r#"pub mod fs {
use crate::std::io::Error;
use crate::std::io::Read;
use crate::std::io::Seek;
use crate::std::io::SeekFrom;
use crate::std::io::Write;
use crate::std::result::Result;
pub struct File {
fd: i64,
}
/// The whole of a file as text: rustc's `fs::read_to_string`, whose path
/// parameter here is the `&str` every other path-taking function in this
/// module takes rather than rustc's `P: AsRef<Path>`.
///
/// The bytes are collected first and validated once, so a character split
/// across two reads is a character and not an error — the difference between
/// this and validating each buffer as it arrives.
pub fn read_to_string(path: &str) -> Result<String, Error> {
let mut file = match File::open(path) {
Result::Ok(file) => file,
Result::Err(error) => return Result::Err(error),
};
let mut bytes: Vec<u8> = Vec::new();
let mut buffer = [0u8; 4096];
loop {
let count = match Read::read(&mut file, &mut buffer) {
Result::Ok(count) => count,
Result::Err(error) => return Result::Err(error),
};
if count == 0 {
break;
}
let mut at = 0;
while at < count {
bytes.push(buffer[at]);
at += 1;
}
}
match String::from_utf8(bytes) {
Result::Ok(text) => Result::Ok(text),
Result::Err(_) => Result::Err(Error::from(crate::std::io::ErrorKind::InvalidData)),
}
}
/// One `close`, on the descriptor a `File` owns. Declared and never
/// compiled: a call to it is the backend's `close(2)`, and the value's
/// destructor below is its only caller.
fn __busty_close(fd: i64) {
loop {}
}
/// A `File` gives its descriptor back when the value is dropped — at the
/// end of the binding's scope, or at an explicit `drop`, never before the
/// last `read`, `write` or `seek` that borrowed it. The one thing the type
/// owns is that number, so the destructor is the whole of its release:
/// nothing is buffered here (`write` is one `write(2)`) and there is no
/// other resource to hand back.
impl Drop for File {
fn drop(&mut self) {
__busty_close(self.fd)
}
}
impl File {
pub fn open(path: &str) -> Result<File, Error> {
loop {}
}
pub fn create(path: &str) -> Result<File, Error> {
loop {}
}
}
// `read`, `write` and `seek` are the `io` traits' own, exactly as rustc's
// are: a program that calls one imports the trait it comes from.
impl Read for File {
pub fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
loop {}
}
}
impl Write for File {
pub fn write(&mut self, buf: &[u8]) -> Result<usize, Error> {
loop {}
}
/// A `File` here holds no userspace buffer: `write` is one `write(2)`
/// straight to the descriptor, so there is nothing left to push and
/// this answers what rustc's unbuffered file answers.
pub fn flush(&mut self) -> Result<(), Error> {
Result::Ok(())
}
}
impl Seek for File {
pub fn seek(&mut self, pos: SeekFrom) -> Result<u64, Error> {
loop {}
}
}
pub struct Metadata {
len: u64,
mode: u32,
}
impl Metadata {
pub fn len(&self) -> u64 {
loop {}
}
pub fn is_file(&self) -> bool {
loop {}
}
pub fn is_dir(&self) -> bool {
loop {}
}
}
pub struct DirEntry {
name: [u8; 256],
}
impl DirEntry {
pub fn file_name(&self) -> &str {
loop {}
}
}
pub struct ReadDir {
handle: i64,
}
/// A walk is one `opendir`, so it is one descriptor, and the descriptor is
/// the value's: it goes back when the walk ends, however it ends — an
/// exhausted directory, a `break`, a body that returns early, or a
/// `ReadDir` nobody ever walked. `closedir` gives back the block `opendir`
/// allocated as well as the descriptor; a `close(2)` on the same number
/// would leak the block and is not what this runs.
impl Drop for ReadDir {
fn drop(&mut self) {
__busty_dir_close(self.handle)
}
}
pub fn metadata(path: &str) -> Result<Metadata, Error> {
loop {}
}
pub fn create_dir(path: &str) -> Result<(), Error> {
loop {}
}
pub fn create_dir_all(path: &str) -> Result<(), Error> {
loop {}
}
/// `std::fs::remove_dir`: one `rmdir`, which fails on a directory that
/// still holds entries — rustc's own contract, and why `remove_dir_all`
/// below empties it first.
pub fn remove_dir(path: &str) -> Result<(), Error> {
loop {}
}
/// `std::fs::remove_dir_all`: every child removed first, then the
/// directory itself. A missing path is `NotFound` and not a success, which
/// is rustc's answer; rustc keeps removing after a failure and reports the
/// first error, and this one stops at that error instead, which can only
/// leave more behind, never less.
pub fn remove_dir_all(path: &str) -> Result<(), Error> {
let mut directories: Vec<String> = Vec::new();
let mut files: Vec<String> = Vec::new();
let mut pending: Vec<String> = Vec::new();
pending.push(String::from(path));
while let Some(directory) = pending.pop() {
let entries = match read_dir(directory.as_str()) {
Result::Ok(entries) => entries,
Result::Err(err) => return Result::Err(err),
};
for entry in entries {
let entry = match entry {
Result::Ok(entry) => entry,
Result::Err(err) => return Result::Err(err),
};
let child = crate::std::path::Path::new(directory.as_str()).join(entry.file_name());
let text = match child.to_str() {
Option::Some(text) => String::from(text),
Option::None => String::from(directory.as_str()),
};
match child.is_dir() {
true => pending.push(text),
false => files.push(text),
}
}
directories.push(directory);
}
for file in files {
match remove_file(file.as_str()) {
Result::Ok(_) => {}
Result::Err(err) => return Result::Err(err),
}
}
while let Some(directory) = directories.pop() {
match remove_dir(directory.as_str()) {
Result::Ok(_) => {}
Result::Err(err) => return Result::Err(err),
}
}
Result::Ok(())
}
pub fn remove_file(path: &str) -> Result<(), Error> {
loop {}
}
pub fn write(path: &str, contents: &[u8]) -> Result<(), Error> {
loop {}
}
pub fn read_dir(path: &str) -> Result<ReadDir, Error> {
loop {}
}
/// The kernel call behind `ReadDir`'s destructor: one `closedir`, which
/// gives back both the descriptor and the block `opendir` allocated. Not
/// rustc's surface — no program names it, and a `Drop::drop` body is the
/// only caller.
pub fn __busty_dir_close(handle: i64) {
loop {}
}
}
"#),
    // env
    ("env", r#"pub mod env {
use crate::core::fmt;
use crate::core::fmt::Debug;
use crate::core::fmt::Display;
use crate::std::ffi::OsString;
use crate::std::io::Error;
use crate::std::path::PathBuf;
use crate::std::result::Result;
/// Why `env::var` has no value: rustc's `std::env::VarError`, both variants
/// under rustc's names, with `Display`, `Debug`, `Clone` and `PartialEq`.
///
/// **The one divergence, and where it comes from.** A payload cannot be
/// bound through a reference in this build ("a payload bound through a
        /// reference" is refused by name), and every impl of a trait on an enum
/// takes `&self` — so `NotUnicode`'s `OsString` is not readable from inside
/// `Display`, `Debug`, `Clone` or `PartialEq`. Those four therefore see the
/// variant and not its text: `{:?}` renders `NotUnicode(..)`, a clone keeps
/// the variant with an empty string, and two `NotUnicode` values compare
/// equal. None of it is reachable from `env::var`, which cannot answer
/// `NotUnicode` at all because every `OsString` here holds UTF-8 — it takes
/// a program that writes `VarError::NotUnicode(..)` by hand to see it.
pub enum VarError {
/// The variable is not set.
NotPresent,
/// The value is not valid unicode.
NotUnicode(OsString),
}
impl VarError {
/// Whether this is the missing-variable variant, which is all of a
/// `&VarError` this build can read.
fn missing(&self) -> bool {
match self {
VarError::NotPresent => true,
VarError::NotUnicode(_) => false,
}
}
}
impl PartialEq for VarError {
pub fn eq(&self, other: &VarError) -> bool {
self.missing() == other.missing()
}
}
impl Eq for VarError {}
impl Clone for VarError {
pub fn clone(&self) -> VarError {
match self.missing() {
true => VarError::NotPresent,
false => VarError::NotUnicode(OsString::new()),
}
}
}
impl Debug for VarError {
pub fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
match self.missing() {
true => {
f.write_str("NotPresent");
}
false => {
f.write_str("NotUnicode(..)");
}
}
fmt::Result::Ok(())
}
}
impl Display for VarError {
pub fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
match self.missing() {
true => {
f.write_str("environment variable not found");
}
false => {
f.write_str("environment variable was not valid unicode: ..");
}
}
fmt::Result::Ok(())
}
}
/// The value of an environment variable, or why there is none — rustc's
/// signature and rustc's two answers. That is what a build script reads
/// `OUT_DIR`, `CARGO_CFG_*` and `CARGO_ENCODED_RUSTFLAGS` through, and
/// "unset" is a case it acts on rather than one it can miss.
pub fn var(name: &str) -> Result<String, VarError> {
match var_os(name) {
Some(text) => match text.to_str() {
Some(view) => Result::Ok(String::from(view)),
None => Result::Err(VarError::NotUnicode(text)),
},
None => Result::Err(VarError::NotPresent),
}
}
/// The value of an environment variable, or `None` when it is not set —
/// rustc's own signature, and the one a build script reads a path out of.
/// The `OsString` it answers copies nothing: it points at the process's
/// environment, which lives for the life of the process.
pub fn var_os(name: &str) -> Option<OsString> {
loop {}
}
/// The process's arguments, as rustc's `ArgsOs` hands them over one
/// by one. Here there is no iterator protocol to hand over: the
/// arguments are materialised where they are asked for, the same
/// shape a chain's source already is.
///
/// Each word is copied out of the C runtime's table into a block the
/// `OsString` owns. rustc's `OsString` borrows that table and answers an
/// `OsStr` view; this build's owns its text, and its release is a `free`
/// — so a word that pointed into `argv` would be an invalid free as soon
/// as the vector holding it was dropped.
pub fn args_os() -> Vec<OsString> {
loop {}
}
/// The process's arguments, one `String` each — rustc's `args` answers an
/// `Args` iterator and this build has no iterator to hand out, so it
/// materialises the list the way [`args_os`] does and copies each word into
/// a string the caller owns.
pub fn args() -> Vec<String> {
let mut out: Vec<String> = Vec::new();
for arg in args_os() {
match arg.to_str() {
Some(text) => out.push(String::from(text)),
None => out.push(String::new()),
}
}
out
}
/// The process's working directory — rustc's signature and rustc's answer:
/// one `getcwd`, and the path it names owned by the value. The error is
/// `getcwd`'s own `errno` (a directory that was removed underneath the
/// process is `ENOENT`), with rustc's kind for it.
pub fn current_dir() -> Result<PathBuf, Error> {
loop {}
}
}
"#),
    // ffi
    ("ffi", r#"pub mod ffi {
use crate::core::fmt;
use crate::core::fmt::Debug;
use crate::core::fmt::Display;
use crate::core::hash::Hash;
// The one `CStr` in the crate: `std::ffi::CStr` is `core::ffi::CStr`
// re-exported, as rustc's is, so a signature written against either path
// names the same type.
pub use crate::core::ffi::CStr;
/// An owned OS string — `std::ffi::OsString`.
///
/// **Where this diverges from rustc, and why.** rustc's `OsString` is a
/// platform buffer that need not hold UTF-8, and `OsStr` is its *unsized*
/// borrowed form, so a `&OsStr` is a fat pointer into someone else's
/// bytes. This build has one string representation — a `String` of UTF-8
/// bytes — and no unsized type beyond `str`, so `OsStr` here is a second
/// sized struct and both own their text: `to_str` always answers `Some`,
/// and a path's `file_name` copies the segment out rather than borrowing
/// it. A build script reads the same bytes rustc hands it; a program that
/// puts a non-UTF-8 byte in an `OsString` cannot be written here at all,
/// and `compiler/corpus/README.md` says so beside the surface.
pub struct OsString {
s: String,
}
/// The borrowed form of an [`OsString`] — `std::ffi::OsStr`.
///
/// **It is unsized, as rustc's is.** Its bytes belong to whoever made them, so
/// the type has no body: a `&OsStr` is an address beside a length over UTF-8
/// bytes, the same two words a `&str` is, and `OsStr::new` **borrows** the text
/// it is handed rather than copying it. That is what lets
/// `Some(val) == arg.terminator.as_ref().map(|s| OsStr::new(s.as_str()))` be one
/// comparison of two `Option<&OsStr>` here, as it is in rustc.
///
/// Every operation on it reads the pair through `__busty_text`, which the
/// checker answers with the `&str` view of the same bytes, so the surface is the
/// text surface and the comparison, the order and the hash are the bytes' own.
pub struct OsStr {
_opaque: (),
}
impl OsString {
pub fn new() -> OsString {
OsString { s: String::new() }
}
/// rustc's takes `impl AsRef<OsStr>` and appends the bytes; this
/// build appends the text a `&str` carries, which is the one spelling
/// every caller in this tree writes.
pub fn push(&mut self, value: &str) {
self.s.push_str(value);
}
pub fn is_empty(&self) -> bool {
self.s.is_empty()
}
pub fn len(&self) -> usize {
self.s.len()
}
/// rustc's answers `None` when the bytes are not UTF-8; every
/// `OsString` here is UTF-8, so this is the view.
pub fn to_str(&self) -> Option<&str> {
Some(self.s.as_str())
}
/// `into_string`: the buffer handed to the caller as the `String` it already
/// is, rather than copied. rustc's fails — answering the `OsString` back —
/// on a buffer that is not UTF-8, and this build's `OsString` *is* a `String`
/// (its own doc comment says so), so every call takes the `Ok` arm. The `Err`
/// type stays rustc's so a caller's `match` has both arms and so a
/// `map_err(|_| ..)` over the result keeps the shape it has there.
pub fn into_string(self) -> crate::std::result::Result<String, OsString> {
crate::std::result::Result::Ok(self.s)
}
}
/// The pair of words a `&OsStr` is, over text the caller owns: the one shape this
/// build reads a call to for `OsStr::new` and for `__busty_text`. The checker
/// answers every call with the same two words retyped, so the declaration's body is
/// never lowered — the `__busty_` name is what says a call to it that did reach the
/// backend is this compiler's own defect and not a program's.
fn __busty_os_str_view(value: &str) -> &OsStr {
loop {}
}
impl OsStr {
/// rustc's constructor: it **borrows** the text it is handed, so the answer is
/// that text's own address and length under this type. The checker reads the
/// call (`busty_typeck`'s `OsStr::new` arm), because no body here can name the
/// two words an unsized value's reference is.
pub fn new(value: &str) -> &OsStr {
__busty_os_str_view(value)
}
/// The bytes this `OsStr` names, as the `&str` they are: the one primitive
/// every method below is written with. The checker answers it with the pair's
/// own two words, retyped — there is no field to read an unsized body out of.
fn __busty_text(&self) -> &str {
loop {}
}
pub fn is_empty(&self) -> bool {
self.__busty_text().is_empty()
}
pub fn len(&self) -> usize {
self.__busty_text().len()
}
pub fn to_str(&self) -> Option<&str> {
Some(self.__busty_text())
}
pub fn to_owned(&self) -> OsString {
OsString::from(self.__busty_text())
}
pub fn as_encoded_bytes(&self) -> &[u8] {
self.__busty_text().as_bytes()
}
}
/// `a == b` byte for byte, which is what `PartialEq` on any of these four
/// text types is: this build has no `&str` comparison of its own, so the
/// kernel loop that `Option<&str>` already uses is the one they share.
pub fn eq(a: &str, b: &str) -> bool {
__busty_str_eq(a, b)
}
fn __busty_str_eq(a: &str, b: &str) -> bool {
loop {}
}
impl PartialEq for OsString {
pub fn eq(&self, other: &OsString) -> bool {
eq(self.s.as_str(), other.s.as_str())
}
}
impl Eq for OsString {}
impl Clone for OsString {
pub fn clone(&self) -> OsString {
OsString { s: String::from(self.s.as_str()) }
}
}
impl Clone for Box<OsStr> {
pub fn clone(&self) -> Box<OsStr> {
let text: &OsStr = self;
OsString::from(text).into_boxed_os_str()
}
}
impl PartialEq for OsStr {
pub fn eq(&self, other: &OsStr) -> bool {
eq(self.__busty_text(), other.__busty_text())
}
}
// rustc's `impl PartialEq<OsStr> for str` and `impl PartialEq<str> for OsStr`:
// the two cross-type comparisons between a `str` and an OS string, each side's
// bytes read as the other's text. A crate that writes them by hand — clap's
// `impl PartialEq<std::ffi::OsStr> for Str { PartialEq::eq(self.as_str(), other) }`
// and `impl PartialEq<OsStr> for str { PartialEq::eq(self, other.as_os_str()) }` —
// reaches these, where the only impl for a `str` subject was its own type and the
// call read `expected &Str, found &OsStr`.
impl PartialEq<std::ffi::OsStr> for str {
pub fn eq(&self, other: &std::ffi::OsStr) -> bool {
eq(self, other.__busty_text())
}
}
impl PartialEq<str> for std::ffi::OsStr {
pub fn eq(&self, other: &str) -> bool {
eq(self.__busty_text(), other)
}
}
impl Eq for OsStr {}
impl Debug for OsString {
pub fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str_debug(self.s.as_bytes());
fmt::Result::Ok(())
}
}
impl Debug for OsStr {
pub fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str_debug(self.__busty_text().as_bytes());
fmt::Result::Ok(())
}
}
impl Display for OsString {
pub fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str(self.s.as_str());
fmt::Result::Ok(())
}
}
impl From<&str> for OsString {
pub fn from(value: &str) -> OsString {
OsString { s: String::from(value) }
}
}
// rustc reaches this through `From<String>`; clap's derive writes the
// bound `T: Into<OsString>` over the values a user passes
// (`Command::new`, `#[arg(env = …)]`), and a `String` is one of them.
// rustc's `impl<T: AsRef<OsStr>> From<&T> for OsString` is deliberately
// not declared: this build coerces a `&OsStr` to `&str` at an argument
// position, so the two impls would answer one call and
// `OsString::from(both)` is `E0034` — the borrowed spelling is reached
// through `to_owned` instead.
/// rustc's `impl From<&OsStr> for OsString`: the owned copy of a borrow, which
/// is what `to_owned` answers and what an `Into<OsString>` bound reaches.
impl From<&OsStr> for OsString {
pub fn from(value: &OsStr) -> OsString {
OsString { s: String::from(value.__busty_text()) }
}
}
impl From<String> for OsString {
pub fn from(value: String) -> OsString {
// The text is copied rather than the buffer moved: moving a
// value out of a parameter into a field is the shape this
// build's destructor does not yet prove, and `CString::into_bytes`
// names the same limit.
OsString { s: String::from(value.as_str()) }
}
}
// `PartialOrd`/`Ord`/`Hash` for both spellings, in rustc's byte order:
// clap_lex's `ParsedArg` derives all three over a `&OsStr` field, and a
// derive that compares or hashes the field needs the impls to exist.
// The order is the text's own — this build's `OsStr` is UTF-8, so byte
// order and `str` order agree — and the hash is `str`'s, through the
// `&str` view, which is what `Hash for OsStr` mixes in rustc too.
impl PartialOrd for OsString {
pub fn lt(&self, other: &OsString) -> bool {
self.s.as_str() < other.s.as_str()
}
pub fn le(&self, other: &OsString) -> bool {
self.s.as_str() <= other.s.as_str()
}
pub fn gt(&self, other: &OsString) -> bool {
self.s.as_str() > other.s.as_str()
}
pub fn ge(&self, other: &OsString) -> bool {
self.s.as_str() >= other.s.as_str()
}
}
impl Ord for OsString {
pub fn cmp(&self, other: &OsString) -> crate::core::cmp::Ordering {
if self.s.as_str() < other.s.as_str() {
crate::core::cmp::Ordering::Less
} else if other.s.as_str() < self.s.as_str() {
crate::core::cmp::Ordering::Greater
} else {
crate::core::cmp::Ordering::Equal
}
}
}
impl PartialOrd for OsStr {
pub fn lt(&self, other: &OsStr) -> bool {
self.__busty_text() < other.__busty_text()
}
pub fn le(&self, other: &OsStr) -> bool {
self.__busty_text() <= other.__busty_text()
}
pub fn gt(&self, other: &OsStr) -> bool {
self.__busty_text() > other.__busty_text()
}
pub fn ge(&self, other: &OsStr) -> bool {
self.__busty_text() >= other.__busty_text()
}
}
impl Ord for OsStr {
pub fn cmp(&self, other: &OsStr) -> crate::core::cmp::Ordering {
if self.__busty_text() < other.__busty_text() {
crate::core::cmp::Ordering::Less
} else if other.__busty_text() < self.__busty_text() {
crate::core::cmp::Ordering::Greater
} else {
crate::core::cmp::Ordering::Equal
}
}
}
impl crate::core::hash::Hash for OsString {
pub fn hash<H: crate::core::hash::Hasher>(&self, state: &mut H) {
self.s.as_str().hash(state);
}
}
impl crate::core::hash::Hash for OsStr {
pub fn hash<H: crate::core::hash::Hasher>(&self, state: &mut H) {
self.__busty_text().hash(state);
}
}
/// An owned C string — `std::ffi::CString`.
///
/// **The representation, and where it diverges.** rustc's is a heap
/// buffer whose last owned byte is a NUL; this one is a `Vec<u8>` whose
/// live bytes are the payload and whose spare capacity holds that NUL,
/// written once at construction and never moved, which is what `as_ptr`
/// hands a C ABI caller. The payload is what `as_bytes`/`to_bytes` view,
/// so no program reads the NUL, and the destructor is the vector's own:
/// a `CString` that goes out of scope returns its buffer, which is what
/// a loop constructing them proves rather than asserts.
///
/// Two surfaces are the checker's rather than this text's: `as_bytes`
/// and `to_bytes` answer `&[u8]` and are read by `busty_typeck`'s
/// `check_method_call` off the field place, as it already does
/// `OsStr::as_encoded_bytes` — the return type is a signature this front
/// end accepts now, but the body is not: no signature here views a
/// `Vec<u8>` field as a slice. The
/// methods below that need a type this build cannot hand out — a `&CStr`,
/// a `CString` rebuilt from a raw pointer — are declared and refused by
/// name at the call site. `into_boxed_c_str` cannot be declared at all:
/// its answer is a `Box<CStr>`, and a `Box` of a type with no size is
/// refused where the declaration is written. `as_ptr` answers `*const i8`,
/// this target's `c_char`: the alias itself is a `pub type` and this
/// build refuses aliases, so a program that spells `c_char` is refused
/// before it reaches this type.
pub struct CString {
bytes: Vec<u8>,
}
/// The bytes `CString::new` refused: the position of the first interior
/// NUL and a copy of the bytes it was found in, as rustc's `NulError`
/// carries them, because its `Debug` prints both.
pub struct NulError {
position: usize,
bytes: Vec<u8>,
}
impl NulError {
/// Where the first interior NUL was: the position `Display` prints.
pub fn nul_position(&self) -> usize {
self.position
}
}
fn __busty_cstring_not_built<T>() -> T {
loop {}
}
fn cstring_copy(value: &[u8]) -> Vec<u8> {
let mut out: Vec<u8> = Vec::with_capacity(value.len());
let mut i = 0;
while i < value.len() {
out.push(value[i]);
i += 1;
}
out
}
/// The payload as the value it is: the bytes, then the NUL in the spare
/// slot `pop` leaves behind. Every constructor goes through here, so the
/// terminator cannot be missing from a value a clone or a `new` built.
fn cstring_payload(value: &[u8]) -> CString {
let mut bytes: Vec<u8> = Vec::with_capacity(value.len() + 1);
let mut i = 0;
while i < value.len() {
bytes.push(value[i]);
i += 1;
}
bytes.push(0);
let _ = bytes.pop();
CString { bytes }
}
impl CString {
/// The bytes a C string holds, refusing a NUL inside them. rustc's
/// takes `Into<Vec<u8>>` and keeps the vector; this takes the bytes
/// and copies them, and the checker reads a `String`, `&str`, `&[u8]`
/// or `Vec<u8>` argument into it at the call site.
pub fn new(value: &[u8]) -> Result<CString, NulError> {
let mut index = 0;
while index < value.len() {
if value[index] == 0 {
return Err(NulError { position: index, bytes: cstring_copy(value) });
}
index += 1;
}
Ok(cstring_payload(value))
}
/// The address the payload starts at, with the NUL one past its end.
/// A caller may keep it as long as the value lives, as in rustc.
pub fn as_ptr(&self) -> *const i8 {
(&self.bytes[..]).as_ptr() as *const i8
}
/// The payload as an owned vector — a copy, where rustc's hands the
/// buffer over: moving the field out of `self` is a shape this build
/// miscompiles (a double free at the end of the body).
pub fn into_bytes(self) -> Vec<u8> {
cstring_copy(&self.bytes[..])
}
/// The buffer handed to the caller, which must give it back — except
/// that `from_raw` is the wall this build names instead, so the
/// pointer a program takes here is one it has to free itself.
pub fn into_raw(self) -> *mut i8 {
let pointer = (&self.bytes[..]).as_ptr() as *mut i8;
crate::core::mem::forget(self);
pointer
}
pub fn as_c_str(&self) -> &CStr {
__busty_cstring_not_built()
}
pub unsafe fn from_raw(raw: *mut i8) -> CString {
__busty_cstring_not_built()
}
pub unsafe fn from_vec_unchecked(value: Vec<u8>) -> CString {
__busty_cstring_not_built()
}
}
impl Clone for CString {
fn clone(&self) -> CString {
cstring_payload(&self.bytes[..])
}
}
impl PartialEq for CString {
fn eq(&self, other: &CString) -> bool {
let left = &self.bytes[..];
let right = &other.bytes[..];
if left.len() != right.len() {
return false;
}
let mut i = 0;
while i < left.len() {
if left[i] != right[i] {
return false;
}
i += 1;
}
true
}
}
impl Eq for CString {}
impl crate::core::fmt::Display for NulError {
fn fmt(&self, f: &mut fmt::Formatter) -> crate::core::fmt::Result {
write!(f, "nul byte found in provided data at position: {}", self.position);
crate::core::fmt::Result::Ok(())
}
}
/// rustc's `NulError` prints as `NulError(1, [104, 0, 105])`: the
/// position, then the bytes as a list. Both halves are written out
/// because this build's `{:?}` has no `Vec` or tuple leaf to borrow.
impl crate::core::fmt::Debug for NulError {
fn fmt(&self, f: &mut fmt::Formatter) -> crate::core::fmt::Result {
f.write_str("NulError(");
write!(f, "{}", self.position);
f.write_str(", [");
let mut i = 0;
while i < self.bytes.len() {
if i > 0 {
f.write_str(", ");
}
write!(f, "{}", self.bytes[i]);
i += 1;
}
f.write_str("])");
crate::core::fmt::Result::Ok(())
}
}
/// `OsString::as_os_str` as a value.
pub fn __assoc_osstring_as_os_str(s: &OsString) -> &OsStr {
s.as_os_str()
}
/// `OsString::into_boxed_os_str` as a value.
pub fn __assoc_osstring_into_boxed_os_str(s: OsString) -> Box<OsStr> {
s.into_boxed_os_str()
}
}
"#),
    // path
    ("path", r#"pub mod path {
use crate::core::fmt;
use crate::core::fmt::Debug;
use crate::core::fmt::Display;
use crate::std::ffi::OsString;
/// A path, as `std::path::Path` is: a sequence of components over an OS
/// string.
///
/// **It is unsized, as rustc's is.** A path's bytes belong to whoever made
/// them — a literal, an `OsString`, a `PathBuf` — so the type has no body: a
/// `&Path` is an address beside a length over UTF-8 bytes, the same two words a
/// `&str` is, and `Path::new` **borrows** rather than copying. That is the rule
/// `OsStr` already follows, and it is what lets `Path::new("literal")`,
/// `Path::new(&some_os_string)` and clap_builder's
/// `impl AsRef<Path> for OsStr { fn as_ref(&self) -> &Path { Path::new(self) } }`
/// be the shapes rustc reads.
///
/// Every operation on it reads those two words through `__busty_text`, which the
/// checker answers with the `&str` view of the same bytes, so every answer below
/// is rustc's for a UTF-8 path — the corpus compares the two compilers' output on
/// a table of edge cases. What still differs is ownership, and only where a
/// borrow cannot be spelled: `parent` answers rustc's `Option<&Path>` and
/// `file_name`/`extension`/`file_stem` its `Option<&OsStr>` (spelled
/// `Option<&str>` here, the divergence `DirEntry::file_name` already carries),
/// while `display` answers a `PathBuf` holding the same bytes where rustc answers
/// its `Display` adapter — an unsized type cannot be a value, so the one
/// printable this build can spell owns a copy of them.
pub struct Path {
_opaque: (),
}
/// An owned [`Path`]: the same text, held by the value.
pub struct PathBuf {
s: String,
}
/// The pair of words a `&Path` is, over text the caller owns: the one shape this
/// build reads a call to for `Path::new`. The checker answers every call with the
/// same two words retyped, so the declaration's body is never lowered — the
/// `__busty_` name is what says a call to it that did reach the backend is this
/// compiler's own defect and not a program's.
fn __busty_path_view(value: &str) -> &Path {
loop {}
}
impl Path {
/// The text this path names: the two words the borrow *is*, read as the `&str`
/// view over the same bytes. It is the one primitive every method below is
/// written with — the pair has no field to read an unsized body out of — and the
/// checker answers it, as it answers `OsStr`'s.
fn __busty_text(&self) -> &str {
loop {}
}
/// rustc's `Path::new<S: AsRef<OsStr> + ?Sized>(s: &S) -> &Path`: it **borrows**
/// the bytes it is handed, and this build's `Path` is the borrowed form rustc's
/// is, so the answer is that text under the type the signature promises. The
/// checker reads the call (`busty_typeck`'s `Path::new` arm), because no body
/// here can name the two words an unsized value's reference is.
pub fn new(value: &str) -> &Path {
__busty_path_view(value)
}
pub fn join(&self, other: &str) -> PathBuf {
PathBuf { s: joined(self.__busty_text(), other) }
}
/// rustc's `Option<&Path>`, borrowed from this path: the text before the last
/// component, and nothing for a root or for a path with no parent at all.
pub fn parent(&self) -> Option<&Path> {
let text = self.__busty_text();
match parent_end(text) {
Some(end) => Some(Path::new(text_between(text, 0, end))),
None => None,
}
}
/// rustc's `Option<&OsStr>`, borrowed from this path: the text of the
/// last component, or nothing for `..`, `.` and `/`, whose last
/// component is not a file name.
pub fn file_name(&self) -> Option<&str> {
let text = self.__busty_text();
match last_component(text) {
Some(part) => match part.kind == 0 {
true => Some(text_between(text, part.start, part.end)),
false => None,
},
None => None,
}
}
/// rustc's `Option<&OsStr>`, borrowed: the text after the last `.` of
/// the file name, nothing when there is no `.` or the only one is the
/// name's first byte (`.hidden`), and nothing when the name is empty
/// after the dot (`a.`) — which answers `Some("")`, as rustc does.
pub fn extension(&self) -> Option<&str> {
let text = self.__busty_text();
match last_component(text) {
Some(part) => match part.kind == 0 {
true => match dot_in(text, part.start, part.end) {
Some(dot) => Some(text_between(text, dot + 1, part.end)),
None => None,
},
false => None,
},
None => None,
}
}
/// rustc's `Option<&OsStr>`, borrowed: the file name without its
/// extension, and the whole name when `extension` answers nothing —
/// `.hidden` is its own stem.
pub fn file_stem(&self) -> Option<&str> {
let text = self.__busty_text();
match last_component(text) {
Some(part) => match part.kind == 0 {
true => match dot_in(text, part.start, part.end) {
Some(dot) => Some(text_between(text, part.start, dot)),
None => Some(text_between(text, part.start, part.end)),
},
false => None,
},
None => None,
}
}
/// What `{}` prints. rustc answers a `Display` adapter that borrows the
/// path; here it is a `PathBuf` holding the same bytes, whose `Display` impl
/// below writes them unchanged — an unsized path cannot be a value, so the
/// adapter has nowhere to borrow into.
pub fn display(&self) -> PathBuf {
PathBuf { s: String::from(self.__busty_text()) }
}
/// rustc's rule, which this build copies byte for byte: the file
/// name's extension is replaced, a path with no file name (`/`, `..`,
/// `.`, the empty path) is answered unchanged, the separators after
/// the last component are dropped, and an empty `extension` takes the
/// dot with it (`foo.rs` → `foo`).
pub fn with_extension(&self, extension: &str) -> PathBuf {
PathBuf { s: with_extension(self.__busty_text(), extension) }
}
pub fn to_str(&self) -> Option<&str> {
Some(self.__busty_text())
}
pub fn exists(&self) -> bool {
__busty_path_exists(self.__busty_text())
}
pub fn is_dir(&self) -> bool {
__busty_path_is_dir(self.__busty_text())
}
pub fn is_file(&self) -> bool {
__busty_path_is_file(self.__busty_text())
}
}
impl PathBuf {
pub fn new() -> PathBuf {
PathBuf { s: String::new() }
}
/// rustc's takes `impl AsRef<Path>` and appends it the way `join`
/// does, in place: `b` absolute replaces the path, a separator goes
/// between them when there is none, and nothing is trimmed.
pub fn push(&mut self, other: &str) {
self.s = joined(self.s.as_str(), other);
}
pub fn join(&self, other: &str) -> PathBuf {
PathBuf { s: joined(self.s.as_str(), other) }
}
pub fn parent(&self) -> Option<PathBuf> {
match parent_end(self.s.as_str()) {
Some(end) => Some(PathBuf { s: segment(self.s.as_str(), 0, end) }),
None => None,
}
}
/// See [`Path::file_name`]: the same view, borrowed from this buffer.
pub fn file_name(&self) -> Option<&str> {
let text = self.s.as_str();
match last_component(text) {
Some(part) => match part.kind == 0 {
true => Some(text_between(text, part.start, part.end)),
false => None,
},
None => None,
}
}
/// See [`Path::extension`]: the same view, borrowed from this buffer.
pub fn extension(&self) -> Option<&str> {
let text = self.s.as_str();
match last_component(text) {
Some(part) => match part.kind == 0 {
true => match dot_in(text, part.start, part.end) {
Some(dot) => Some(text_between(text, dot + 1, part.end)),
None => None,
},
false => None,
},
None => None,
}
}
/// See [`Path::file_stem`]: the same view, borrowed from this buffer.
pub fn file_stem(&self) -> Option<&str> {
let text = self.s.as_str();
match last_component(text) {
Some(part) => match part.kind == 0 {
true => match dot_in(text, part.start, part.end) {
Some(dot) => Some(text_between(text, part.start, dot)),
None => Some(text_between(text, part.start, part.end)),
},
false => None,
},
None => None,
}
}
pub fn display(&self) -> PathBuf {
PathBuf { s: String::from(self.s.as_str()) }
}
/// See [`Path::with_extension`]: the same rule over the same text.
pub fn with_extension(&self, extension: &str) -> PathBuf {
PathBuf { s: with_extension(self.s.as_str(), extension) }
}
pub fn to_str(&self) -> Option<&str> {
Some(self.s.as_str())
}
pub fn exists(&self) -> bool {
__busty_path_exists(self.s.as_str())
}
pub fn is_dir(&self) -> bool {
__busty_path_is_dir(self.s.as_str())
}
pub fn is_file(&self) -> bool {
__busty_path_is_file(self.s.as_str())
}
}
impl PartialEq for Path {
pub fn eq(&self, other: &Path) -> bool {
crate::std::ffi::eq(self.__busty_text(), other.__busty_text())
}
}
impl Eq for Path {}
impl PartialEq for PathBuf {
pub fn eq(&self, other: &PathBuf) -> bool {
crate::std::ffi::eq(self.s.as_str(), other.s.as_str())
}
}
impl Eq for PathBuf {}
impl Debug for Path {
pub fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str_debug(self.__busty_text().as_bytes());
fmt::Result::Ok(())
}
}
impl Debug for PathBuf {
pub fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str_debug(self.s.as_bytes());
fmt::Result::Ok(())
}
}
impl Display for Path {
pub fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str(self.__busty_text());
fmt::Result::Ok(())
}
}
impl Display for PathBuf {
pub fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str(self.s.as_str());
fmt::Result::Ok(())
}
}
impl From<&str> for PathBuf {
pub fn from(value: &str) -> PathBuf {
PathBuf { s: String::from(value) }
}
}
/// rustc's `impl From<String> for PathBuf` and `impl From<OsString> for
/// PathBuf`: the owned text becomes the path without a detour through a
/// borrow. `serde_core`'s build script writes
/// `PathBuf::from(env::var_os("OUT_DIR").unwrap())` and `csv` reads it, so the
/// `OsString` row is what a dependent's build script needs to compile at all.
impl From<String> for PathBuf {
pub fn from(value: String) -> PathBuf {
PathBuf { s: String::from(value.as_str()) }
}
}
impl From<OsString> for PathBuf {
pub fn from(value: OsString) -> PathBuf {
    // The text is copied rather than the buffer moved: a value moved out of a
    // parameter into a field is the shape this build's destructor does not yet
    // prove, which is the limit `From<String> for OsString` names.
    match value.to_str() {
        Some(text) => PathBuf { s: String::from(text) },
        None => PathBuf { s: String::new() },
    }
}
}
/// `Clone` for an owned path: rustc's is a copy of the buffer, and a builder
/// that hands a path back to its caller clones it — clap_builder's
/// `PathBufValueParser` clones the `PathBuf` its `Value` associated type names,
/// which was `E0277` while no row here answered `PathBuf: Clone`.
impl Clone for PathBuf {
pub fn clone(&self) -> PathBuf {
PathBuf { s: String::from(self.s.as_str()) }
}
}
impl Clone for Box<Path> {
pub fn clone(&self) -> Box<Path> {
let path: &Path = self;
PathBuf::from(path.__busty_text()).into_boxed_path()
}
}
/// The path `a` with `b` appended, as `PathBuf::push` appends it: `b`
/// absolute replaces `a`, a separator goes between them when `a` does not
/// already end in one, and nothing is trimmed.
fn joined(a: &str, b: &str) -> String {
let bytes = b.as_bytes();
if bytes.len() > 0 && bytes[0] == 47 {
return String::from(b);
}
let mut out = String::new();
out.push_str(a);
if needs_separator(a) {
out.push('/');
}
out.push_str(b);
out
}
fn needs_separator(text: &str) -> bool {
let bytes = text.as_bytes();
bytes.len() > 0 && bytes[bytes.len() - 1] != 47
}
/// The bytes `text[start..end]` as a string. Every path this build carries
/// is UTF-8, so the error arm is unreachable — it is written rather than
/// unwrapped because `from_utf8` is the only way to build a `&str` from a
/// slice here.
fn segment(text: &str, start: usize, end: usize) -> String {
let bytes = text.as_bytes();
match crate::std::str::from_utf8(&bytes[start..end]) {
Ok(view) => String::from(view),
Err(_) => String::new(),
}
}
/// The text `text[start..end]` itself, borrowed from `text`: the view
/// `Path::file_name` and its two siblings answer. `from_utf8` hands back
/// the slice's own pointer and length, so this points into `text`'s buffer
/// and copies nothing — which is what makes the answer outlive the call.
fn text_between(text: &str, start: usize, end: usize) -> &str {
let bytes = text.as_bytes();
match crate::std::str::from_utf8(&bytes[start..end]) {
Ok(view) => view,
Err(_) => "",
}
}
/// One component of a path: which kind it is, and where its text is. A
/// struct rather than a tuple because this build has no tuples.
struct Component {
/// `0` normal, `1` `..`, `2` the root.
kind: u8,
start: usize,
end: usize,
}
/// The last component in `Components`' sense: separators are skipped, a
/// `.` component is not a component at all, and the root of a rooted path
/// is one.
///
/// `None` when the path is empty or holds only `.` components, which is
/// where `Path::new(".").file_name()` answering nothing comes from.
fn last_component(text: &str) -> Option<Component> {
let bytes = text.as_bytes();
let mut index = 0;
let mut last: Option<Component> = None;
if bytes.len() > 0 && bytes[0] == 47 {
last = Some(Component { kind: 2, start: 0, end: 1 });
while index < bytes.len() && bytes[index] == 47 {
index = index + 1;
}
}
while index < bytes.len() {
let start = index;
while index < bytes.len() && bytes[index] != 47 {
index = index + 1;
}
let end = index;
while index < bytes.len() && bytes[index] == 47 {
index = index + 1;
}
if end - start == 1 && bytes[start] == 46 {
continue;
}
let kind = match end - start == 2 && bytes[start] == 46 && bytes[start + 1] == 46 {
true => 1,
false => 0,
};
last = Some(Component { kind, start, end });
}
last
}
/// Where the parent's text ends, or `None` when there is no parent: the
/// text before the last component, trimmed back over its own separators,
/// and `/` when that leaves nothing on a rooted path. The root is the one
/// component whose parent does not exist, and an empty path has none
/// either.
fn parent_end(text: &str) -> Option<usize> {
let bytes = text.as_bytes();
if bytes.len() == 0 {
return None;
}
let rooted = bytes[0] == 47;
match last_component(text) {
None => match rooted {
true => None,
false => Some(0),
},
Some(part) => match part.kind == 2 {
true => None,
false => {
let mut end = part.start;
while end > 0 && bytes[end - 1] == 47 {
end = end - 1;
}
if end == 0 && rooted {
return Some(1);
}
Some(end)
}
},
}
}
/// `text` with the last component's extension replaced, which is
/// `Path::with_extension`. A path whose last component is not a file name
/// (`/`, `..`, `.`, the empty path) has no extension to replace and is
/// answered as written; otherwise everything up to the component, its
/// stem, and `.` + `extension` when that is not empty — the separators
/// after the component are dropped, so `foo/` becomes `foo.rs`.
fn with_extension(text: &str, extension: &str) -> String {
let part = match last_component(text) {
Some(part) => part,
None => return String::from(text),
};
if part.kind != 0 {
return String::from(text);
}
let stem_end = match dot_in(text, part.start, part.end) {
Some(dot) => dot,
None => part.end,
};
let mut out = String::new();
let prefix = segment(text, 0, part.start);
out.push_str(prefix.as_str());
let stem = segment(text, part.start, stem_end);
out.push_str(stem.as_str());
if extension.as_bytes().len() > 0 {
out.push('.');
out.push_str(extension);
}
out
}
/// The last `.` inside `text[start..end]`, or `None` when there is none or
/// the only one is the component's first byte — which is what makes
/// `.hidden` have no extension.
fn dot_in(text: &str, start: usize, end: usize) -> Option<usize> {
let bytes = text.as_bytes();
let mut at = end;
while at > start {
at = at - 1;
if bytes[at] == 46 {
if at == start {
return None;
}
return Some(at);
}
}
None
}
// The three questions a path asks the file system, as `stat` answers them:
// `exists` is "anything is there", and the other two read its `S_IFDIR`
// and `S_IFREG` bits. A failing `stat` is `false` in all three, which is
// rustc's answer for a path that is not there.
fn __busty_path_exists(path: &str) -> bool {
loop {}
}
fn __busty_path_is_dir(path: &str) -> bool {
loop {}
}
fn __busty_path_is_file(path: &str) -> bool {
loop {}
}
/// `PathBuf::into_boxed_path` as a value.
pub fn __assoc_pathbuf_into_boxed_path(p: PathBuf) -> Box<Path> {
p.into_boxed_path()
}
}
"#),
    // os
    ("os", r#"/// `std::os`: the platform's own surface.
///
/// What is here is `unix`'s `OsStrExt`, and it is the one method a slice
/// return has a source for: `fn as_bytes(&self) -> &[u8]` views the receiver,
/// which is the shape registration accepts and the body's tail proves — the
/// `OsStr` this build carries is a `String`, and `as_encoded_bytes` is
/// already the byte view of it (`clap_lex` writes its own `OsStrExt` over the
/// same view). `OsStringExt`, `std::os::windows` and the raw-handle surfaces
/// are absent: each needs a type this build does not have.
pub mod os {
pub mod unix {
pub mod ffi {
use crate::std::ffi::OsStr;
/// `std::os::unix::ffi::OsStrExt`: an `OsStr` read as the bytes it
/// is. rustc's parameter is `&self` and its answer a `&[u8]`; both
/// are the shapes this build now registers, so the declaration is
/// source rather than a plate of the checker's by-name rules.
pub trait OsStrExt {
fn as_bytes(&self) -> &[u8];
}
impl OsStrExt for OsStr {
fn as_bytes(&self) -> &[u8] {
self.as_encoded_bytes()
}
}
}
/// rustc re-exports the trait one module up, and a crate writes
/// either path.
pub use crate::std::os::unix::ffi::OsStrExt;
}
}
"#),
    // text
    //
    // Not always-spliced: `std::str` is the surface's copy of what `core::str` holds, and
    // both are spliced together or not at all, so the demand name is one flag rather than
    // the word `str` — every crate writes `&str`, which is why a word scan cannot decide it
    // and [`names_text`] reads a crate's own names instead.
    ("text", r#"pub mod str {
// The trait `str::FromStr` is the floor's; `String` implements it, and a
// crate that imports the trait by name is how it reaches `parse`.
pub use crate::core::str::{Bytes, CharIndices, Chars, EscapeDebug, FromStr, ParseError, PeekableCharIndices, PeekableChars};
pub use crate::std::io::Utf8Error;
use crate::std::result::Result;
pub fn from_utf8(bytes: &[u8]) -> Result<&str, Utf8Error> {
loop {}
}
/// The unchecked sibling: the caller has already vouched that the
/// bytes are text, so this build reads the same pair of words it
/// would have validated and hands them back as `[&str]`.
pub unsafe fn from_utf8_unchecked(bytes: &[u8]) -> &str {
loop {}
}
/// The segments of a string between occurrences of one `char`, in order,
/// with the empty string where two separators are adjacent and one more
/// after a final separator. rustc's `Split` is an `Iterator`; this build
/// has no iterator protocol, so the two methods a caller uses are its own.
pub struct Split {
text: &'static str,
at: usize,
sep: u32,
}
impl Split {
/// The next segment, or `None` once the string is walked. `at` is left
/// one past the end when the last segment has been answered.
pub fn next(&mut self) -> Option<&'static str> {
loop {}
}
}
/// The lines of a string: `'\n'`-terminated segments, a trailing `'\r'`
/// dropped from each, and nothing after a final separator. rustc's
/// `Lines` is an `Iterator`; this build has no iterator protocol, so
/// the method a caller uses is its own.
pub struct Lines {
text: &'static str,
at: usize,
}
impl Lines {
/// The next line, or `None` once the text is walked. A cursor past the
/// end, or one sitting just after a final separator, answers `None`
/// rather than the empty segment `Split` would.
pub fn next(&mut self) -> Option<&'static str> {
loop {}
}
}
/// The segments of a string between chars a predicate accepts, in
/// order, with the empty string where two separators are adjacent.
/// The predicate is a plain function pointer — a closure that
/// captured its environment cannot be one, and the checker refuses
/// that spelling rather than dropping the environment.
pub struct SplitBy {
text: &'static str,
at: usize,
pred: fn(char) -> bool,
}
impl SplitBy {
pub fn next(&mut self) -> Option<&'static str> {
loop {}
}
}
/// What an integer `parse` answers when the digits are not one, or not one
/// of that width. rustc names the reason in a private field; this build
/// carries a kind byte: 0 empty, 1 a byte that is not a digit of the radix,
/// 2 past the positive limit, 3 past the negative one — rustc's own four
/// reachable `IntErrorKind`s, in the order its messages read.
pub struct ParseIntError {
kind: u8,
}
impl ParseIntError {
/// The error a radix parse answers: the same kind byte an integer
/// `parse` writes, because the field is this module's and the twelve
/// `core::num` radix parsers are not. rustc builds these inside
/// `core::num::from_str_radix`, whose signature this build cannot
/// spell — a `Result<T, ParseIntError>` over a type parameter — so the
/// constructor is here and those bodies call it.
pub fn radix_error() -> ParseIntError {
ParseIntError { kind: 1 }
}
/// The same constructor with the kind the parse found, so a `Display` of the
/// error says the sentence rustc says: a magnitude past the width is "number
/// too large" (or "too small" through a `-`), never "invalid digit".
pub fn kind_error(kind: u8) -> ParseIntError {
ParseIntError { kind }
}
}
/// The sentence rustc's `Display` writes for each kind. The bytes are its
/// own, because a program that prints a failed parse compares them.
impl crate::core::fmt::Display for ParseIntError {
fn fmt(&self, f: &mut crate::core::fmt::Formatter) -> crate::core::fmt::Result {
f.write_str(match self.kind {
0 => "cannot parse integer from empty string",
2 => "number too large to fit in target type",
3 => "number too small to fit in target type",
_ => "invalid digit found in string",
});
crate::core::fmt::Result::Ok(())
}
}
/// rustc prints the private `IntErrorKind` by name — `ParseIntError { kind:
/// InvalidDigit }` — and so does this.
impl crate::core::fmt::Debug for ParseIntError {
fn fmt(&self, f: &mut crate::core::fmt::Formatter) -> crate::core::fmt::Result {
f.write_str(match self.kind {
0 => "ParseIntError { kind: Empty }",
2 => "ParseIntError { kind: PosOverflow }",
3 => "ParseIntError { kind: NegOverflow }",
_ => "ParseIntError { kind: InvalidDigit }",
});
crate::core::fmt::Result::Ok(())
}
}
/// `ParseIntError` is an error type in rustc, and a conversion into
/// `Box<dyn Error>` needs it to be one here too: `?` on a failed `parse` in a
/// body returning `Box<dyn Error>` is exactly this impl.
impl crate::core::error::Error for ParseIntError {}
/// rustc derives `Clone`, `PartialEq` and `Eq` here (`Copy` is the one it does
/// not), and a crate that carries the error inside its own derives carries
/// them: `csv`'s `DeserializeErrorKind` derives `Clone, Debug, Eq, PartialEq`
/// over a `ParseInt` arm.
impl Clone for ParseIntError {
fn clone(&self) -> ParseIntError {
ParseIntError { kind: self.kind }
}
}
impl PartialEq for ParseIntError {
fn eq(&self, other: &ParseIntError) -> bool {
self.kind == other.kind
}
}
impl Eq for ParseIntError {}
/// What a float `parse` answers when the text is not a float literal. rustc
/// names the reason inside a private field; this build carries a kind byte: 0
/// for an empty text, 1 for every other text its grammar refuses.
pub struct ParseFloatError {
kind: u8,
}
impl ParseFloatError {
/// The error a float `parse` answers, built by the parse itself so the
/// sentence a program prints is rustc's for the reason it actually failed.
pub fn kind_error(kind: u8) -> ParseFloatError {
ParseFloatError { kind }
}
}
/// The sentence rustc's `Display` writes for each kind.
impl crate::core::fmt::Display for ParseFloatError {
fn fmt(&self, f: &mut crate::core::fmt::Formatter) -> crate::core::fmt::Result {
f.write_str(match self.kind {
0 => "cannot parse float from empty string",
_ => "invalid float literal",
});
crate::core::fmt::Result::Ok(())
}
}
/// rustc prints its private reason by name — `ParseFloatError { kind: Invalid }`
/// — and so does this.
impl crate::core::fmt::Debug for ParseFloatError {
fn fmt(&self, f: &mut crate::core::fmt::Formatter) -> crate::core::fmt::Result {
f.write_str(match self.kind {
0 => "ParseFloatError { kind: Empty }",
_ => "ParseFloatError { kind: Invalid }",
});
crate::core::fmt::Result::Ok(())
}
}
impl crate::core::error::Error for ParseFloatError {}
/// The same three derives rustc gives the float error, for the same reason as
/// the integer one's: `csv` carries it by value in an enum that derives all
/// three.
impl Clone for ParseFloatError {
fn clone(&self) -> ParseFloatError {
ParseFloatError { kind: self.kind }
}
}
impl PartialEq for ParseFloatError {
fn eq(&self, other: &ParseFloatError) -> bool {
self.kind == other.kind
}
}
impl Eq for ParseFloatError {}
/// `std::str::ParseBoolError`: what a bool `parse` answers when the text is
/// neither `true` nor `false`. rustc's is a unit struct, and its `Debug` is the
/// type's own name while its `Display` is the sentence — which is the pair an
/// enum that carries one by value (`csv`'s `DeserializeErrorKind::ParseBool`)
/// derives over and prints.
pub struct ParseBoolError;
impl Clone for ParseBoolError {
fn clone(&self) -> ParseBoolError {
ParseBoolError
}
}
impl PartialEq for ParseBoolError {
fn eq(&self, other: &ParseBoolError) -> bool {
let _ = other;
true
}
}
impl Eq for ParseBoolError {}
impl crate::core::fmt::Debug for ParseBoolError {
fn fmt(&self, f: &mut crate::core::fmt::Formatter) -> crate::core::fmt::Result {
f.write_str("ParseBoolError")
}
}
impl crate::core::fmt::Display for ParseBoolError {
fn fmt(&self, f: &mut crate::core::fmt::Formatter) -> crate::core::fmt::Result {
f.write_str("provided string was not `true` or `false`")
}
}
impl crate::core::error::Error for ParseBoolError {}
/// `impl FromStr for bool`: rustc's, which reads exactly `true` and `false` and
/// nothing else — `True` is the error, not a spelling of `true` — and is what
/// makes `"false".parse::<bool>()` answer `Result<bool, ParseBoolError>` instead
/// of the width parse `parse` falls back to for a target this build has no impl
/// for.
impl FromStr for bool {
type Err = ParseBoolError;
fn from_str(s: &str) -> Result<bool, ParseBoolError> {
match s {
"true" => Result::Ok(true),
"false" => Result::Ok(false),
_ => Result::Err(ParseBoolError),
}
}
}
/// The decimal-to-binary conversion behind `str::parse` into a float.
///
/// rustc's `parse` is correctly rounded: the decimal text is read as the exact
/// rational it spells and answered with the nearest float, ties to even. A
/// mantissa divided by a power of ten in a `f64` is wrong in the last bit and
/// wrong by more for a long text, so nothing here touches a float until the
/// answer's bits are settled: the value is carried as two exact integers and
/// rounded once, at the end, by comparing the remainder doubled against the
/// divisor. A big integer of `u32` limbs is what makes the comparison exact,
/// and the whole path is the same for `f32` — the width it rounds into is the
/// caller's.
mod float_parse {
use crate::std::str::ParseFloatError;
/// Drop the high zero limbs, so `big_bits` and the comparisons read a length
/// that is the number's.
fn big_trim(a: &mut Vec<u32>) {
while a.len() > 0 && a[a.len() - 1] == 0 {
a.pop();
}
}
/// `a *= m` for a small `m`, in place: one limb at a time with a carry.
fn big_mul_small(a: &mut Vec<u32>, m: u32) {
let mut carry: u64 = 0;
let mut i: usize = 0;
while i < a.len() {
let cur = (a[i] as u64) * (m as u64) + carry;
a[i] = (cur & 0xffffffffu64) as u32;
carry = cur >> 32;
i += 1;
}
while carry != 0 {
a.push((carry & 0xffffffffu64) as u32);
carry = carry >> 32;
}
}
/// `a += v` for a small `v`.
fn big_add_small(a: &mut Vec<u32>, v: u32) {
let mut carry: u64 = v as u64;
let mut i: usize = 0;
while carry != 0 {
if i == a.len() {
a.push(0u32);
}
let cur = (a[i] as u64) + carry;
a[i] = (cur & 0xffffffffu64) as u32;
carry = cur >> 32;
i += 1;
}
}
/// How many bits `a` holds.
fn big_bits(a: &Vec<u32>) -> i64 {
let mut i = a.len();
while i > 0 && a[i - 1] == 0 {
i -= 1;
}
if i == 0 {
return 0;
}
let mut bits = (i as i64 - 1) * 32;
let mut top = a[i - 1];
while top != 0 {
bits += 1;
top = top >> 1;
}
bits
}
/// Which of two numbers is greater: -1, 0 or 1.
fn big_cmp(a: &Vec<u32>, b: &Vec<u32>) -> i32 {
let ab = big_bits(a);
let bb = big_bits(b);
if ab != bb {
if ab < bb {
return -1;
}
return 1;
}
if ab == 0 {
return 0;
}
let mut i = ((ab + 31) / 32) as usize;
while i > 0 {
i -= 1;
let x = if i < a.len() { a[i] } else { 0 };
let y = if i < b.len() { b[i] } else { 0 };
if x != y {
if x < y {
return -1;
}
return 1;
}
}
0
}
/// `a` shifted left by `bits`, a copy: the shift is whole limbs plus a
/// remainder, and the carry of each limb lands in the next.
fn big_shl(a: &Vec<u32>, bits: i64) -> Vec<u32> {
let mut out: Vec<u32> = Vec::new();
if big_bits(a) == 0 {
return out;
}
let limbs = (bits / 32) as usize;
let rem = (bits % 32) as u32;
let mut z: usize = 0;
while z < limbs {
out.push(0u32);
z += 1;
}
let mut carry: u32 = 0;
let mut i: usize = 0;
while i < a.len() {
let cur = a[i];
if rem == 0 {
out.push(cur);
} else {
out.push((cur << rem) | carry);
carry = cur >> (32 - rem);
}
i += 1;
}
if rem != 0 && carry != 0 {
out.push(carry);
}
big_trim(&mut out);
out
}
/// `a -= b` on numbers with `a >= b`, in place, limb by limb with a borrow.
fn big_sub(a: &mut Vec<u32>, b: &Vec<u32>) {
let mut borrow: u64 = 0;
let mut i: usize = 0;
while i < a.len() {
let y = if i < b.len() { b[i] as u64 } else { 0u64 };
let x = a[i] as u64;
let sub = y + borrow;
if x >= sub {
a[i] = (x - sub) as u32;
borrow = 0;
} else {
a[i] = (x + 0x100000000u64 - sub) as u32;
borrow = 1;
}
i += 1;
}
big_trim(a);
}
fn float_digit(b: u8) -> bool {
b >= 48 && b <= 57
}
fn float_lower(b: u8) -> u8 {
if b >= 65 && b <= 90 {
b + 32
} else {
b
}
}
/// Whether the text at `at` is `infinity`, in any case.
fn is_infinity(bytes: &[u8], at: usize) -> bool {
if at + 8 > bytes.len() {
return false;
}
float_lower(bytes[at]) == 105 && float_lower(bytes[at + 1]) == 110 && float_lower(bytes[at + 2]) == 102
&& float_lower(bytes[at + 3]) == 105 && float_lower(bytes[at + 4]) == 110 && float_lower(bytes[at + 5]) == 105
&& float_lower(bytes[at + 6]) == 116 && float_lower(bytes[at + 7]) == 121
}
/// Whether the text at `at` starts with `inf`.
fn is_inf(bytes: &[u8], at: usize) -> bool {
if at + 3 > bytes.len() {
return false;
}
float_lower(bytes[at]) == 105 && float_lower(bytes[at + 1]) == 110 && float_lower(bytes[at + 2]) == 102
}
/// Whether the text at `at` starts with `nan`.
fn is_nan(bytes: &[u8], at: usize) -> bool {
if at + 3 > bytes.len() {
return false;
}
float_lower(bytes[at]) == 110 && float_lower(bytes[at + 1]) == 97 && float_lower(bytes[at + 2]) == 110
}
/// The bits of the float the bytes spell, sign included, or the failure kind: 0
/// for an empty text, 1 for text that is not a float literal.
///
/// `sig_bits` is the significand's width with the implicit bit (53 for `f64`,
/// 24 for `f32`), `exp_max` the largest unbiased exponent a normal has,
/// `lsb_min` the exponent of the smallest subnormal's low bit, `inf_bits`
/// infinity and `sign_bit` the sign, whose position is the width's own.
fn parse_float_bits(bytes: &[u8], sig_bits: u32, exp_max: i64, lsb_min: i64, inf_bits: u64, sign_bit: u64) -> Result<u64, u8> {
let len = bytes.len();
if len == 0 {
return Err(0);
}
let mut i: usize = 0;
let mut negative = false;
if bytes[0] == 45 {
negative = true;
i = 1;
} else if bytes[0] == 43 {
i = 1;
}
let sign_bits = if negative { sign_bit } else { 0u64 };
// rustc reads the rest of the text as one word: `inf`, `infinity` or `nan` in
// any case, and no other spelling is an infinity or a nan.
let nan_bits = inf_bits | (1u64 << (sig_bits - 2));
if is_inf(bytes, i) {
if len - i == 3 {
return Ok(sign_bits | inf_bits);
}
if len - i == 8 && is_infinity(bytes, i) {
return Ok(sign_bits | inf_bits);
}
return Err(1);
}
if is_nan(bytes, i) {
if len - i == 3 {
return Ok(sign_bits | nan_bits);
}
return Err(1);
}
// The mantissa's digits with the point dropped and leading zeros skipped: they
// change no value, and the fraction's count is what the decimal exponent holds.
let mut mant: Vec<u32> = Vec::new();
let mut digits: i64 = 0;
let mut started = false;
let mut frac: i64 = 0;
let mut saw = false;
while i < len && float_digit(bytes[i]) {
let d = (bytes[i] - 48) as u32;
if d != 0 || started {
started = true;
big_mul_small(&mut mant, 10u32);
big_add_small(&mut mant, d);
digits += 1;
}
saw = true;
i += 1;
}
if i < len && bytes[i] == 46 {
i += 1;
while i < len && float_digit(bytes[i]) {
let d = (bytes[i] - 48) as u32;
if d != 0 || started {
started = true;
big_mul_small(&mut mant, 10u32);
big_add_small(&mut mant, d);
digits += 1;
}
frac += 1;
saw = true;
i += 1;
}
}
if !saw {
return Err(1);
}
let mut exp: i64 = 0;
if i < len && (bytes[i] == 101 || bytes[i] == 69) {
i += 1;
let mut below = false;
if i < len && bytes[i] == 45 {
below = true;
i += 1;
} else if i < len && bytes[i] == 43 {
i += 1;
}
if i == len || !float_digit(bytes[i]) {
return Err(1);
}
while i < len && float_digit(bytes[i]) {
// A thousand digits of exponent is inf or zero whichever way the
// mantissa falls, and the clamp keeps the arithmetic inside `i64`.
if exp < 1000000000 {
exp = exp * 10 + (bytes[i] - 48) as i64;
}
i += 1;
}
if below {
exp = -exp;
}
}
if i != len {
return Err(1);
}
if digits == 0 {
return Ok(sign_bits);
}
let e10 = exp - frac;
let dec = digits + e10;
// `10^400` is past every float either width has and `10^-400` is below every
// one of them, so these two answers need no arithmetic at all.
if dec > 400 {
return Ok(sign_bits | inf_bits);
}
if dec < -400 {
return Ok(sign_bits);
}
// The value is `a / b`, both exact.
let mut a = mant;
let mut b: Vec<u32> = Vec::new();
b.push(1u32);
if e10 > 0 {
let mut e = e10;
while e >= 9 {
big_mul_small(&mut a, 1000000000u32);
e -= 9;
}
let mut m = 1u32;
while e > 0 {
m = m * 10;
e -= 1;
}
big_mul_small(&mut a, m);
} else if e10 < 0 {
let mut k = -e10;
while k >= 9 {
big_mul_small(&mut b, 1000000000u32);
k -= 9;
}
let mut m = 1u32;
while k > 0 {
m = m * 10;
k -= 1;
}
big_mul_small(&mut b, m);
}
// The binary exponent: `a/b` lies in `(2^(d-1), 2^(d+1))` for `d` the
// difference of the bit counts, and one comparison settles which side of `2^d`
// it is on.
let dd = big_bits(&a) - big_bits(&b);
let mut at_least = false;
if dd >= 0 {
let scaled = big_shl(&b, dd);
at_least = big_cmp(&a, &scaled) >= 0;
} else {
let scaled = big_shl(&a, -dd);
at_least = big_cmp(&scaled, &b) >= 0;
}
let mut bin_exp = dd - 1;
if at_least {
bin_exp = dd;
}
// The significand's lowest kept bit is `2^k`, and below the smallest
// subnormal's there is nowhere to put one.
let mut k = bin_exp - (sig_bits as i64 - 1);
if k < lsb_min {
k = lsb_min;
}
let mut p: Vec<u32> = a;
let mut q: Vec<u32> = b;
if k <= 0 {
p = big_shl(&p, -k);
} else {
q = big_shl(&q, k);
}
// `p / q` as an integer by long division: the quotient owns at most
// `sig_bits` bits, so it fits one word and every step is a shift, a compare
// and a subtract.
let qb = big_bits(&p) - big_bits(&q);
if qb > 62 {
return Ok(sign_bits | inf_bits);
}
let mut quot: u64 = 0;
let mut bit = qb;
while bit >= 0 {
let scaled = big_shl(&q, bit);
if big_cmp(&p, &scaled) >= 0 {
big_sub(&mut p, &scaled);
quot |= 1u64 << (bit as u32);
}
bit -= 1;
}
// Nearest, ties to even: the remainder doubled against the divisor is the
// exact test, and an exact half rounds to the even significand.
let twice = big_shl(&p, 1);
let order = big_cmp(&twice, &q);
let mut up = false;
if order > 0 {
up = true;
} else if order == 0 && (quot & 1u64) == 1 {
up = true;
}
if up {
quot += 1;
if quot == (1u64 << sig_bits) {
quot = 1u64 << (sig_bits - 1);
bin_exp += 1;
}
}
if quot == 0 {
return Ok(sign_bits);
}
if bin_exp > exp_max {
return Ok(sign_bits | inf_bits);
}
let min_normal = 1 - exp_max;
if bin_exp >= min_normal {
let field = (bin_exp + exp_max) as u64;
let frac_mask = (1u64 << (sig_bits - 1)) - 1;
return Ok(sign_bits | (field << (sig_bits - 1)) | (quot & frac_mask));
}
// A subnormal's bits are its significand, and the smallest normal's are the
// same word, so the two run on without a special case.
Ok(sign_bits | quot)
}
/// `"1.5".parse::<f64>()`: the nearest `f64` to the decimal text.
pub fn parse_f64(text: &str) -> Result<f64, ParseFloatError> {
match parse_float_bits(text.as_bytes(), 53u32, 1023i64, -1074i64, 0x7ff0000000000000u64, 0x8000000000000000u64) {
Ok(bits) => Ok(f64::from_bits(bits)),
Err(kind) => Err(ParseFloatError::kind_error(kind)),
}
}
/// `"1.5".parse::<f32>()`: the nearest `f32` to the decimal text, which rounds
/// into a narrower significand and a shorter exponent range of its own.
pub fn parse_f32(text: &str) -> Result<f32, ParseFloatError> {
match parse_float_bits(text.as_bytes(), 24u32, 127i64, -149i64, 0x7f800000u64, 0x80000000u64) {
Ok(bits) => Ok(f32::from_bits(bits as u32)),
Err(kind) => Err(ParseFloatError::kind_error(kind)),
}
}
}
}
"#),
    // process
        ("process", r#"pub mod process {
use crate::std::ffi::OsString;
use crate::std::io::Error;
use crate::std::result::Result;
/// A child process, described before it is run: the program, its
/// arguments and the environment variables it is given on top of the
/// inherited one.
///
/// **What a failing spawn does here.** `output` cannot report a failure
/// back from the child, because this build has no unwinding and no way to
/// hand a value from the forked child to its parent: a program that cannot be
/// executed — a path that is not there, a file that is not executable —
/// ends the *child* with status 127 and empty streams, and `output`
/// answers `Ok` with that status. rustc answers `Err` with the `ENOENT`
/// and the caller never sees a child at all, so there is no status there to
/// read. A build script that checks `output().is_ok()` therefore passes
/// here where rustc fails, and one that only reads the exit code sees 127
/// against rustc's panic on the `Err`.
///
/// An argument containing a NUL byte is another the two compilers answer
/// differently: rustc refuses the call with `InvalidInput` and no child
/// exists, and here the word is cut at its NUL and the child runs — the
/// description is a C string, so the byte ends it. A build script that
/// passes a path or a fragment it did not build itself should not.
pub struct Command {
spec: __ptr<Command>,
}
impl Command {
pub fn new(program: &str) -> Command {
loop {}
}
/// One argument. rustc's takes `&mut self` and answers `&mut Command`;
/// this one does too, so `Command::new(p).arg(a).output()` and a
/// statement-by-statement build both work.
pub fn arg(&mut self, arg: &str) -> &mut Command {
loop {}
}
/// Every argument in `args`, in order.
///
/// rustc's takes `I: IntoIterator<Item = S>` for any `S: AsRef<OsStr>`,
/// which admits a borrowed slice of `&str` and an owned vector alike.
/// This build lays a `&str` and an `OsString` out at different widths
/// and has no `AsRef` dispatch to read an item with, so it declares the
/// owned form: a `Vec<OsString>` or an array of them, consumed by value.
/// A borrowed slice of `&str` is refused by name rather than answered
/// with the wrong stride.
pub fn args<I>(&mut self, args: I) -> &mut Command
where
I: IntoIterator<Item = OsString>,
{
loop {}
}
/// One environment variable, replacing any inherited value of that
/// name. The child inherits everything else, which is what lets it
/// find its own libraries and `PATH`.
pub fn env(&mut self, key: &str, value: &str) -> &mut Command {
loop {}
}
/// One variable the child must not inherit. Everything else is still
/// inherited — `env_remove`'s own contract, and the one a build script
/// clearing `RUSTC_BOOTSTRAP` for a probe relies on.
pub fn env_remove(&mut self, key: &str) -> &mut Command {
loop {}
}
/// Where the child's standard input comes from. rustc's takes
/// `impl Into<Stdio>`; this build takes the [`Stdio`] value the three
/// constructors answer.
pub fn stdin(&mut self, cfg: Stdio) -> &mut Command {
loop {}
}
/// Where the child's standard output goes.
pub fn stdout(&mut self, cfg: Stdio) -> &mut Command {
loop {}
}
/// Where the child's standard error goes.
pub fn stderr(&mut self, cfg: Stdio) -> &mut Command {
loop {}
}
/// Run the child, wait for it, and answer how it ended — without
/// reading a stream, so a `piped()` stream a program set and `.status()`
/// never drains is the same hazard here as rustc's: a child that fills
/// the pipe waits.
pub fn status(&mut self) -> Result<ExitStatus, Error> {
loop {}
}
/// Run the child with stdout and stderr on pipes, read both to their
/// end, reap it, and answer what it wrote and how it ended. Its stdin
/// is `/dev/null`, as `std`'s `output` does, so a child that reads
/// gets nothing rather than this process's own input.
pub fn output(&mut self) -> Result<Output, Error> {
loop {}
}
}
/// One release of the description a `Command` owns: the block
/// `Command::new` allocated, the program's copy and every argument and
/// environment word appended to it. Declared and never compiled — a call
/// to it is the backend's own set of `free`s, and the destructor below is
/// its only caller.
fn __busty_command_free(spec: __ptr<Command>) {
loop {}
}
/// A `Command` gives its description back when the value is dropped. The
/// description is one block per `Command` and one copy per word in it, so a
/// program that builds a `Command` and runs it — or builds one and never
/// runs it — keeps nothing after the binding ends. Before this existed
/// nothing freed any of it: fifty `Command`s leaked 80.8 kB, and a loop of
/// fifty thousand leaked eighty megabytes.
impl Drop for Command {
fn drop(&mut self) {
__busty_command_free(self.spec)
}
}
/// What a child wrote, and how it ended.
pub struct Output {
pub status: ExitStatus,
pub stdout: Vec<u8>,
pub stderr: Vec<u8>,
}
/// Where a child's stream goes: `inherit()` leaves it on this process's own
/// file descriptor, `null()` opens `/dev/null`, and `piped()` gives the
/// child a pipe (see [`Command::status`] for what reading it is worth here).
///
/// rustc's `Stdio` also carries a `File` or an existing `ChildStdout`; those
/// three shapes are the whole of it in this build.
pub enum Stdio {
Inherit,
Piped,
Null,
}
impl Stdio {
pub fn inherit() -> Stdio {
Stdio::Inherit
}
pub fn piped() -> Stdio {
Stdio::Piped
}
pub fn null() -> Stdio {
Stdio::Null
}
}
/// `process::exit`: end this process with `code`, after flushing the bytes
/// this build's own sinks are holding. Not a panic's exit — the status is
/// the caller's.
pub fn exit(code: i32) -> ! {
__busty_process_exit(code)
}
fn __busty_process_exit(code: i32) {
loop {}
}
/// How a child ended: the wait status the kernel reported, read through
/// [`code`] as the number a shell would see.
pub struct ExitStatus {
raw: i32,
}
impl ExitStatus {
/// The code the child exited with, or `None` when a signal ended it —
/// the same answer rustc's gives.
pub fn code(&self) -> Option<i32> {
loop {}
}
/// Whether it exited with 0.
pub fn success(&self) -> bool {
loop {}
}
}
}
"#),
    ("time", r#"/// `core::time::Duration`: rustc's is `{ secs: u64, nanos: u32 }`, which is 16
/// bytes because the `u32` is padded out to the `u64`'s alignment — and that
/// layout is the reason this type is declared at all rather than left to the
/// floor's refusal, because a surface built on a widened field compiles and
/// prints a plausible number.
///
/// The surface is what a crate actually reaches for: the constructors, the two
/// reads a serialiser writes out, the sub-second splits, `is_zero`, the two
/// constants rustc has (`ZERO` and `MAX`, and no `MIN` — 1.99 has none), and
/// the ordering rustc defines — `(secs, nanos)` lexicographic,
/// written out here rather than derived so the comparison is in one place.
///
/// `Duration`'s arithmetic and its float/milli/micro/nano readings are
/// **refused by name**: `checked_add` saturates at `MAX` and `saturating_mul`
/// truncates, and an answer to either that is not rustc's is a program built
/// from a number this compiler invented. The refusal names the method the
/// program wrote.
pub mod time {
pub struct Duration {
secs: u64,
nanos: u32,
}
impl Duration {
pub const ZERO: Duration = Duration { secs: 0, nanos: 0 };
pub const MAX: Duration = Duration { secs: u64::MAX, nanos: 999_999_999 };
pub fn new(secs: u64, nanos: u32) -> Duration {
Duration { secs, nanos }
}
pub fn from_secs(secs: u64) -> Duration {
Duration { secs, nanos: 0 }
}
pub fn from_millis(millis: u64) -> Duration {
Duration { secs: millis / 1000, nanos: ((millis % 1000) * 1_000_000) as u32 }
}
pub fn from_micros(micros: u64) -> Duration {
Duration { secs: micros / 1_000_000, nanos: ((micros % 1_000_000) * 1000) as u32 }
}
pub fn from_nanos(nanos: u64) -> Duration {
Duration { secs: nanos / 1_000_000_000, nanos: (nanos % 1_000_000_000) as u32 }
}
pub fn as_secs(&self) -> u64 {
self.secs
}
pub fn subsec_nanos(&self) -> u32 {
self.nanos
}
pub fn subsec_millis(&self) -> u32 {
self.nanos / 1_000_000
}
pub fn subsec_micros(&self) -> u32 {
self.nanos / 1000
}
pub fn is_zero(&self) -> bool {
self.secs == 0 && self.nanos == 0
}
pub fn checked_add(&self, other: Duration) -> Option<Duration> {
__busty_duration_not_built()
}
pub fn checked_sub(&self, other: Duration) -> Option<Duration> {
__busty_duration_not_built()
}
pub fn saturating_add(&self, other: Duration) -> Duration {
__busty_duration_not_built()
}
pub fn saturating_sub(&self, other: Duration) -> Duration {
__busty_duration_not_built()
}
pub fn saturating_mul(&self, n: u32) -> Duration {
__busty_duration_not_built()
}
pub fn as_millis(&self) -> u128 {
__busty_duration_not_built()
}
pub fn as_micros(&self) -> u128 {
__busty_duration_not_built()
}
pub fn as_nanos(&self) -> u128 {
__busty_duration_not_built()
}
pub fn as_secs_f64(&self) -> f64 {
__busty_duration_not_built()
}
pub fn as_secs_f32(&self) -> f32 {
__busty_duration_not_built()
}
}
impl PartialEq for Duration {
pub fn eq(&self, other: &Duration) -> bool {
self.secs == other.secs && self.nanos == other.nanos
}
pub fn ne(&self, other: &Duration) -> bool {
!(self.secs == other.secs && self.nanos == other.nanos)
}
}
impl Eq for Duration {}
// `(secs, nanos)` lexicographic, which is rustc's order: a `u32` of nanos
// never reaches a whole second here, so the seconds decide first.
impl PartialOrd for Duration {
pub fn lt(&self, other: &Duration) -> bool {
self.secs < other.secs || (self.secs == other.secs && self.nanos < other.nanos)
}
pub fn le(&self, other: &Duration) -> bool {
self.secs < other.secs || (self.secs == other.secs && self.nanos <= other.nanos)
}
pub fn gt(&self, other: &Duration) -> bool {
self.secs > other.secs || (self.secs == other.secs && self.nanos > other.nanos)
}
pub fn ge(&self, other: &Duration) -> bool {
self.secs > other.secs || (self.secs == other.secs && self.nanos >= other.nanos)
}
}
impl Ord for Duration {
pub fn cmp(&self, other: &Duration) -> crate::core::cmp::Ordering {
if self.secs < other.secs || (self.secs == other.secs && self.nanos < other.nanos) {
crate::core::cmp::Ordering::Less
} else if self.secs > other.secs || (self.secs == other.secs && self.nanos > other.nanos) {
crate::core::cmp::Ordering::Greater
} else {
crate::core::cmp::Ordering::Equal
}
}
}
fn __busty_duration_not_built<T>() -> T {
loop {}
}
/// `core::time::SystemTime`: a reading of the machine's clock. rustc's is its
/// inner `Timespec` — 16 bytes, a `Duration` here — and the surface a crate
/// reaches is the epoch constant, the distance between two readings, and an
/// addition that answers `None` rather than wrapping.
///
/// **No call here reads the clock.** `now`, `elapsed` and `checked_sub` are
/// declared and refused by name: a clock this build cannot read is not a number
/// to invent, and a program that met a made-up reading would be a program built
/// from an answer rustc never gives.
pub struct SystemTime {
dur: Duration,
}
pub const UNIX_EPOCH: SystemTime = SystemTime { dur: Duration::ZERO };
/// What `duration_since` answers when its argument is later than the receiver.
/// rustc's carries the negative offset; this carries the distance, which is the
/// only part a program can read back through `duration`.
pub struct SystemTimeError {
dur: Duration,
}
impl SystemTimeError {
pub fn duration(&self) -> Duration {
self.dur
}
}
impl SystemTime {
/// rustc's `SystemTime::UNIX_EPOCH`, the same value the module-level
/// `UNIX_EPOCH` re-exports: a crate writes whichever of the two spellings.
pub const UNIX_EPOCH: SystemTime = SystemTime { dur: Duration::ZERO };
pub fn duration_since(&self, earlier: SystemTime) -> Result<Duration, SystemTimeError> {
if self.dur.secs < earlier.dur.secs
|| (self.dur.secs == earlier.dur.secs && self.dur.nanos < earlier.dur.nanos)
{
return Err(SystemTimeError { dur: time_between_below(earlier.dur, self.dur) });
}
Ok(time_between_below(self.dur, earlier.dur))
}
pub fn checked_add(&self, dur: Duration) -> Option<SystemTime> {
// The overflow question asked before any add can wrap: `u64::MAX` minus
// a `u64` cannot underflow, and the carry is the only other way past it.
if dur.secs > u64::MAX - self.dur.secs {
return None;
}
let secs = self.dur.secs + dur.secs;
let nanos = self.dur.nanos + dur.nanos;
if nanos < 1_000_000_000 {
return Some(SystemTime { dur: Duration { secs, nanos } });
}
if secs == u64::MAX {
return None;
}
Some(SystemTime { dur: Duration { secs: secs + 1, nanos: nanos - 1_000_000_000 } })
}
pub fn now() -> SystemTime {
__busty_duration_not_built()
}
pub fn elapsed(&self) -> Result<Duration, SystemTimeError> {
__busty_duration_not_built()
}
pub fn checked_sub(&self, dur: Duration) -> Option<SystemTime> {
__busty_duration_not_built()
}
}
impl PartialEq for SystemTime {
pub fn eq(&self, other: &SystemTime) -> bool {
self.dur == other.dur
}
pub fn ne(&self, other: &SystemTime) -> bool {
self.dur != other.dur
}
}
impl Eq for SystemTime {}
impl PartialOrd for SystemTime {
pub fn lt(&self, other: &SystemTime) -> bool {
self.dur < other.dur
}
pub fn le(&self, other: &SystemTime) -> bool {
self.dur <= other.dur
}
pub fn gt(&self, other: &SystemTime) -> bool {
self.dur > other.dur
}
pub fn ge(&self, other: &SystemTime) -> bool {
self.dur >= other.dur
}
}
/// The distance from `earlier` to `later`, which the callers only ask for when
/// `later` is the later of the two: the borrow is the one a `Duration`
/// subtraction needs beyond a `u32` of nanos.
fn time_between_below(later: Duration, earlier: Duration) -> Duration {
if later.nanos >= earlier.nanos {
Duration { secs: later.secs - earlier.secs, nanos: later.nanos - earlier.nanos }
} else {
Duration { secs: later.secs - earlier.secs - 1, nanos: later.nanos + 1_000_000_000 - earlier.nanos }
}
}
}
"#),
    // backtrace
    ("backtrace", r#"/// `std::backtrace`: the handle rustc hands out for a call stack, declared here
/// and never captured.
///
/// The handle is honest about it rather than empty. `status()` answers
/// `Disabled` for every one this build hands out, which is rustc's own answer
/// when neither `RUST_BACKTRACE` nor `RUST_LIB_BACKTRACE` is set, and `Display`
/// and `Debug` print rustc's placeholders for that state. A formatter that
/// prints a backtrace only when the status is `Captured` — anyhow's `Debug` for
/// its error is — therefore prints nothing, which is byte-identical to a build
/// with no backtrace at all.
///
/// Two divergences are stated rather than papered over. A program that sets
/// `RUST_BACKTRACE=1` gets frames from rustc and `Disabled` here; and
/// `force_capture` asks for frames this build cannot walk, so it answers the
/// same `Disabled` handle instead of a `Captured` status it did not earn.
pub mod backtrace {
use crate::core::fmt::{Debug, Display};
pub enum BacktraceStatus {
Unsupported,
Disabled,
Captured,
}
// A status is a tag and nothing else, which is what rustc's is too.
impl Copy for BacktraceStatus {}
impl Clone for BacktraceStatus {
fn clone(&self) -> BacktraceStatus {
*self
}
}
impl Debug for BacktraceStatus {
fn fmt(&self, f: &mut crate::core::fmt::Formatter) -> crate::core::fmt::Result {
match *self {
BacktraceStatus::Unsupported => f.write_str("Unsupported"),
BacktraceStatus::Disabled => f.write_str("Disabled"),
BacktraceStatus::Captured => f.write_str("Captured"),
}
}
}
/// A handle with nothing behind it: the frames rustc would walk are the
/// operating system's stack and this build's own, and a walk of them is a
/// table lookup through a symbol map nothing here carries.
pub struct Backtrace;
impl Backtrace {
pub fn capture() -> Backtrace {
Backtrace
}
pub fn force_capture() -> Backtrace {
Backtrace
}
pub fn disabled() -> Backtrace {
Backtrace
}
pub fn status(&self) -> BacktraceStatus {
BacktraceStatus::Disabled
}
}
impl Debug for Backtrace {
fn fmt(&self, f: &mut crate::core::fmt::Formatter) -> crate::core::fmt::Result {
f.write_str("<disabled>")
}
}
impl Display for Backtrace {
fn fmt(&self, f: &mut crate::core::fmt::Formatter) -> crate::core::fmt::Result {
f.write_str("disabled backtrace")
}
}
}
"#),
    // thread
    ("thread", r#"/// `std::thread`: one OS thread, started on a closure's own environment.
///
/// `spawn` copies the closure — its shim's address, and the captures it was
/// built over — onto the heap, because the frame it was built in is gone by
/// the time `pthread_create`'s thread runs. The thread calls the shim with
/// that copy and stores the value it answered where [`JoinHandle::join`]
/// reads it, so a thread's result crosses back the way rustc's does.
///
/// **What this build does not have, stated rather than implied.**
/// - **No `Send`/`Sync` bound.** rustc refuses `spawn` a closure that captures a
///   value which is not `Send`, and this checker has no such bound to apply:
///   nothing here stops a program from sharing an `Rc` between two threads,
///   which is a data race rustc rejects at compile time. A program that only
///   shares plain data — integers, `String`s it cloned, a `Command` — behaves
///   as rustc's does.
/// - **`Fn`, not `FnOnce`.** The thread body is called through a shared
///   reference to the copied environment, so a closure that moves a capture out
///   is refused by the ordinary `E0277` (`F: Fn() -> T` is not satisfied) where
///   rustc accepts it.
/// - **A panic in a thread ends the process.** This build does not unwind, so
///   there is nothing for `join` to catch: the panic path calls `exit`, and
///   `join`'s error arm is unreachable. rustc resumes the panic in the joining
///   thread.
/// - **`join`'s error type is [`JoinError`], not `Box<dyn Any + Send>`**, which
///   carries no payload for the same reason: there is no `Any` here to hold one.
pub mod thread {
use crate::core::fmt;
use crate::core::fmt::Debug;
use crate::core::fmt::Display;
use crate::core::time::Duration;
use crate::std::io::Error;
use crate::std::num::NonZeroUsize;
use crate::std::result::Result;
/// Why a thread did not answer a value: rustc's is `Box<dyn Any + Send>`
/// carrying the panic, and this build cannot receive one — a panicking
/// thread ends the process — so it is an empty type, and `is_panic` is
/// unreachable in both.
pub struct JoinError;
impl JoinError {
pub fn is_panic(&self) -> bool {
false
}
}
impl Debug for JoinError {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str("JoinError")
}
}
impl Display for JoinError {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str("a thread failed to join")
}
}
/// One running thread: the kernel's handle, the block its environment lives
/// in, and the block its answer is written to.
pub struct JoinHandle<T> {
tid: usize,
job: __ptr<u8>,
slot: __ptr<T>,
}
impl<T> JoinHandle<T> {
/// Wait for the thread and answer what it answered. `self` is consumed,
/// as rustc's is: the two blocks are given back here, and the value is
/// moved out of the slot before it is.
pub fn join(self) -> Result<T, JoinError> {
Result::Ok(__busty_thread_join(&self))
}
}
fn __busty_thread_join<T>(handle: &JoinHandle<T>) -> T {
loop {}
}
/// Run `f` on a thread of its own and answer the handle that waits for it.
/// The bounds are this build's, not rustc's: see the module.
pub fn spawn<F, T>(f: F) -> JoinHandle<T>
where
F: Fn() -> T,
{
__busty_thread_start(f)
}
fn __busty_thread_start<F, T>(f: F) -> JoinHandle<T>
where
F: Fn() -> T,
{
loop {}
}
/// Sleep for `dur`: one `nanosleep`, and a wake that came early is retried
/// by the kernel's own remainder, as `std`'s does.
pub fn sleep(dur: Duration) {
loop {}
}
/// How many threads can run at once — rustc's `io::Result<NonZeroUsize>`,
/// answered from `sysconf(_SC_NPROCESSORS_ONLN)`, which is the count of
/// processors `std` asks for on Linux.
pub fn available_parallelism() -> Result<NonZeroUsize, Error> {
loop {}
}
/// One thread's identity — rustc's opaque `ThreadId`. This build's threads are
/// the kernel's (`spawn` is a `pthread_create`), so the identity is the
/// `pthread_t` the thread runs on, which is what equality compares. rustc's
/// derives are `Clone`, `Copy`, `PartialEq`, `Eq`, `Hash` and the two ordering
/// ones; the four here are the ones its `thread.rs`-shaped code reaches
/// (`syn`'s `ThreadBound` compares two and copies one).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ThreadId {
id: usize,
}
/// The thread a call is running on, of which `id` is the only part this build
/// answers. rustc's `Thread` also carries a name and unparks the thread; both
/// are refused by name rather than answered with something rustc never gives.
#[derive(Clone, Copy)]
pub struct Thread {
id: ThreadId,
}
impl Thread {
pub fn id(&self) -> ThreadId {
self.id
}
}
/// The calling thread: `pthread_self`, which is the identity a comparison of
/// two ids is about.
pub fn current() -> Thread {
Thread { id: ThreadId { id: __busty_thread_current() } }
}
fn __busty_thread_current() -> usize {
loop {}
}
}
"#),

    // core num ops
    ("core_num_ops", r#"/// `core::num`'s wrapper arithmetic: `Wrapping` and `Saturating` per width.
///
/// Its own fragment because of what an impl set costs rather than what it
/// says: `Wrapping` and `Saturating` take `Add`, `Sub`, `Mul`, `Div`, `Rem` and
/// a signed `Neg`, and each of those is a width's own — 84 `impl` blocks and
/// ~90 method rows. Spliced into the always-on floor they were paid for by
/// every program, `fn main() {}` included, which is a cost no program that
/// never writes `Wrapping` should carry. The `pub use` below is what the
/// demand rule reads for the wrappers and `SERVES` is what it reads for
/// `from_str_radix`, whose bodies live here too: a crate that names `Wrapping`,
/// `Saturating` or `from_str_radix` keeps this fragment, and no other does.
///
/// The operators are the integer's own method of that meaning — `wrapping_add`
/// for `Wrapping`, `saturating_add` for `Saturating` — so neither wrapper can
/// answer with the other's arithmetic: `Saturating(250u8) + Saturating(10u8)`
/// is 255 and `Wrapping(250u8) + Wrapping(10u8)` is 4. They are written per
/// width rather than once over `T: Add` because those methods are on the
/// widths and a bound cannot name them.
mod core_num_ops {
pub use crate::core::num::{Saturating, Wrapping};
use crate::std::str::ParseIntError;
/// `Wrapping<T>`'s unsigned operators: the integer's `wrapping_*` method of
/// the same name. There is no `Deref` — rustc 1.99 has none either, and
/// `*w` on a `Wrapping` is E0614 there, so adding one would accept a
/// program the reference refuses.
macro_rules! wrapping_unsigned {
($int:ty) => {
impl core::ops::Add for Wrapping<$int> { type Output = Wrapping<$int>; fn add(self, other: Wrapping<$int>) -> Wrapping<$int> { Wrapping(self.0.wrapping_add(other.0)) } }
impl core::ops::Sub for Wrapping<$int> { type Output = Wrapping<$int>; fn sub(self, other: Wrapping<$int>) -> Wrapping<$int> { Wrapping(self.0.wrapping_sub(other.0)) } }
impl core::ops::Mul for Wrapping<$int> { type Output = Wrapping<$int>; fn mul(self, other: Wrapping<$int>) -> Wrapping<$int> { Wrapping(self.0.wrapping_mul(other.0)) } }
impl core::ops::Div for Wrapping<$int> { type Output = Wrapping<$int>; fn div(self, other: Wrapping<$int>) -> Wrapping<$int> { Wrapping(self.0.wrapping_div(other.0)) } }
impl core::ops::Rem for Wrapping<$int> { type Output = Wrapping<$int>; fn rem(self, other: Wrapping<$int>) -> Wrapping<$int> { Wrapping(self.0.wrapping_rem(other.0)) } }
};
}
/// The signed half: the same five operators, whose `wrapping_div` and
/// `wrapping_rem` answer `MIN / -1` and `MIN % -1` with `MIN` and `0`
/// instead of trapping, plus `Neg`.
macro_rules! wrapping_signed {
($int:ty) => {
impl core::ops::Add for Wrapping<$int> { type Output = Wrapping<$int>; fn add(self, other: Wrapping<$int>) -> Wrapping<$int> { Wrapping(self.0.wrapping_add(other.0)) } }
impl core::ops::Sub for Wrapping<$int> { type Output = Wrapping<$int>; fn sub(self, other: Wrapping<$int>) -> Wrapping<$int> { Wrapping(self.0.wrapping_sub(other.0)) } }
impl core::ops::Mul for Wrapping<$int> { type Output = Wrapping<$int>; fn mul(self, other: Wrapping<$int>) -> Wrapping<$int> { Wrapping(self.0.wrapping_mul(other.0)) } }
impl core::ops::Div for Wrapping<$int> { type Output = Wrapping<$int>; fn div(self, other: Wrapping<$int>) -> Wrapping<$int> { Wrapping(self.0.wrapping_div(other.0)) } }
impl core::ops::Rem for Wrapping<$int> { type Output = Wrapping<$int>; fn rem(self, other: Wrapping<$int>) -> Wrapping<$int> { Wrapping(self.0.wrapping_rem(other.0)) } }
impl core::ops::Neg for Wrapping<$int> { type Output = Wrapping<$int>; fn neg(self) -> Wrapping<$int> { Wrapping(self.0.wrapping_neg()) } }
};
}
/// `Saturating<T>`'s unsigned operators: the integer's `saturating_*`
/// method of the same name, which answers `MAX` where a wrapping add would
/// answer `4`.
macro_rules! saturating_unsigned {
($int:ty) => {
impl core::ops::Add for Saturating<$int> { type Output = Saturating<$int>; fn add(self, other: Saturating<$int>) -> Saturating<$int> { Saturating(self.0.saturating_add(other.0)) } }
impl core::ops::Sub for Saturating<$int> { type Output = Saturating<$int>; fn sub(self, other: Saturating<$int>) -> Saturating<$int> { Saturating(self.0.saturating_sub(other.0)) } }
impl core::ops::Mul for Saturating<$int> { type Output = Saturating<$int>; fn mul(self, other: Saturating<$int>) -> Saturating<$int> { Saturating(self.0.saturating_mul(other.0)) } }
impl core::ops::Div for Saturating<$int> { type Output = Saturating<$int>; fn div(self, other: Saturating<$int>) -> Saturating<$int> { Saturating(self.0.saturating_div(other.0)) } }
impl core::ops::Rem for Saturating<$int> { type Output = Saturating<$int>; fn rem(self, other: Saturating<$int>) -> Saturating<$int> { Saturating(self.0 % other.0) } }
};
}
/// The signed half, plus `Neg`. Negation is `saturating_mul(-1)`: this
/// build's integer surface has no `saturating_neg`, and the two agree on
/// every value of a two's-complement width, the one that matters being
/// `MIN` — negated `MIN` is `MAX`, not `MIN`.
macro_rules! saturating_signed {
($int:ty) => {
impl core::ops::Add for Saturating<$int> { type Output = Saturating<$int>; fn add(self, other: Saturating<$int>) -> Saturating<$int> { Saturating(self.0.saturating_add(other.0)) } }
impl core::ops::Sub for Saturating<$int> { type Output = Saturating<$int>; fn sub(self, other: Saturating<$int>) -> Saturating<$int> { Saturating(self.0.saturating_sub(other.0)) } }
impl core::ops::Mul for Saturating<$int> { type Output = Saturating<$int>; fn mul(self, other: Saturating<$int>) -> Saturating<$int> { Saturating(self.0.saturating_mul(other.0)) } }
impl core::ops::Div for Saturating<$int> { type Output = Saturating<$int>; fn div(self, other: Saturating<$int>) -> Saturating<$int> { Saturating(self.0.saturating_div(other.0)) } }
impl core::ops::Rem for Saturating<$int> { type Output = Saturating<$int>; fn rem(self, other: Saturating<$int>) -> Saturating<$int> { Saturating(self.0 % other.0) } }
impl core::ops::Neg for Saturating<$int> { type Output = Saturating<$int>; fn neg(self) -> Saturating<$int> { Saturating(self.0.saturating_mul(-1)) } }
};
}
wrapping_unsigned!(u8);
wrapping_unsigned!(u16);
wrapping_unsigned!(u32);
wrapping_unsigned!(u64);
wrapping_unsigned!(u128);
wrapping_unsigned!(usize);
wrapping_signed!(i8);
wrapping_signed!(i16);
wrapping_signed!(i32);
wrapping_signed!(i64);
wrapping_signed!(i128);
wrapping_signed!(isize);
saturating_unsigned!(u8);
saturating_unsigned!(u16);
saturating_unsigned!(u32);
saturating_unsigned!(u64);
saturating_unsigned!(u128);
saturating_unsigned!(usize);
saturating_signed!(i8);
saturating_signed!(i16);
saturating_signed!(i32);
saturating_signed!(i64);
saturating_signed!(i128);
saturating_signed!(isize);
/// The magnitude a radix parse reads from `bytes[from..]`, or the error kind
/// that stopped it: 0 for an empty digit string, 1 for a byte that is not a
/// digit of `radix`, 2 for a value past `limit`.
///
/// One digit loop for all twelve widths: a digit is `0-9`, `a-z` or `A-Z`
/// below the radix, the accumulator is a `u128` because the widest value a
/// parse can read is one, and the width's own limits are the caller's
/// `limit`. rustc panics on a radix outside `2..=36`; this answers the
/// error, which is what a caller that wrote one meant. The kind is returned
/// rather than folded into one "did not parse" so the error a program prints
/// says rustc's sentence for the reason it actually failed.
fn radix_magnitude(bytes: &[u8], from: usize, radix: u32, limit: u128) -> Result<u128, u8> {
if radix < 2 || radix > 36 {
return Err(1);
}
let mut acc: u128 = 0;
let mut i: usize = from;
while i < bytes.len() {
let b = bytes[i];
let d: u32 = if b >= 48 && b <= 57 {
(b - 48) as u32
} else if b >= 65 && b <= 90 {
(b - 65) as u32 + 10
} else if b >= 97 && b <= 122 {
(b - 97) as u32 + 10
} else {
return Err(1);
};
if d >= radix {
return Err(1);
}
let Some(scaled) = acc.checked_mul(radix as u128) else {
return Err(2);
};
let Some(summed) = scaled.checked_add(d as u128) else {
return Err(2);
};
if summed > limit {
return Err(2);
}
acc = summed;
i += 1;
}
if i == from {
// No digit was read. An empty text is rustc's empty-string kind; a lone
// `-` or `+` is its invalid digit, which is why the sign's offset matters
// rather than only the count.
return Err(if from == 0 { 0 } else { 1 });
}
Ok(acc)
}
/// The twelve `from_str_radix` bodies: one per width, because the limit a
/// magnitude is judged against is the width's own, and a negative value's
/// magnitude limit is one larger than a positive one's. `$signed` is
/// whether the width carries a sign — a `-` read by an unsigned width is
/// the error rustc answers.
macro_rules! radix_parsers {
($($name:ident($int:ty, $signed:expr, $max_pos:expr, $max_neg:expr)),* $(,)?) => {
$(
pub fn $name(text: &str, radix: u32) -> Result<$int, ParseIntError> {
let bytes = text.as_bytes();
let mut from: usize = 0;
let mut negative = false;
if bytes.len() > 0 {
if bytes[0] == 45 {
negative = true;
from = 1;
} else if bytes[0] == 43 {
from = 1;
}
}
if negative && !$signed {
return Err(ParseIntError::radix_error());
}
let limit: u128 = if negative { $max_neg } else { $max_pos };
let mag = match radix_magnitude(bytes, from, radix, limit) {
Ok(mag) => mag,
Err(kind) => {
// A magnitude past the limit reads "too small" through a `-`, as
// rustc's negative kinds do; every other kind is the parse's own.
let kind = if kind == 2 && negative { 3 } else { kind };
return Err(ParseIntError::kind_error(kind));
}
};
if negative {
Ok((mag as $int).wrapping_neg())
} else {
Ok(mag as $int)
}
}
)*
};
}
radix_parsers! {
radix_u8(u8, false, 255u128, 255u128),
radix_u16(u16, false, 65535u128, 65535u128),
radix_u32(u32, false, 4294967295u128, 4294967295u128),
radix_u64(u64, false, 18446744073709551615u128, 18446744073709551615u128),
radix_u128(u128, false, 340282366920938463463374607431768211455u128, 340282366920938463463374607431768211455u128),
radix_usize(usize, false, 18446744073709551615u128, 18446744073709551615u128),
radix_i8(i8, true, 127u128, 128u128),
radix_i16(i16, true, 32767u128, 32768u128),
radix_i32(i32, true, 2147483647u128, 2147483648u128),
radix_i64(i64, true, 9223372036854775807u128, 9223372036854775808u128),
radix_i128(i128, true, 170141183460469231731687303715884105727u128, 170141183460469231731687303715884105728u128),
radix_isize(isize, true, 9223372036854775807u128, 9223372036854775808u128),
}
}
"#),
    ("net", r#"/// `std::net`: the address types, their parsers and their printing.
///
/// rustc's `Ipv4Addr` is four octets and its `Ipv6Addr` eight big-endian
/// groups; so are these, because `serde_core` reads `octets()` and writes
/// `segments()` and a layout invented here would print a plausible address
/// that is not the one a crate wrote. `AddrParseError` carries the same six
/// families rustc's does, and its `Debug` prints them, because a test that
/// unwraps a failed parse prints the error.
///
/// Every answer below is rustc's, and the corpus compares the two compilers
/// on a table of edge cases (`conformance/corpus/net/`): a leading zero in an
/// IPv4 field is refused, `::` may elide one run of zero groups and no more,
/// an embedded IPv4 tail fills the last two groups, a scope id is decimal and
/// only inside brackets, and printing compresses the longest run of zero
/// groups (two or more) while an IPv4-mapped address prints in dotted form.
pub mod net {
use crate::core::fmt;
use crate::core::fmt::Debug;
use crate::core::fmt::Display;
use crate::core::str::FromStr;
/// The digits and separators the text parsers read, named once.
const COLON: u8 = 58;
const DOT: u8 = 46;
const PERCENT: u8 = 37;
const OPEN_BRACKET: u8 = 91;
const CLOSE_BRACKET: u8 = 93;
const DIGIT_ZERO: u8 = 48;
const DIGIT_NINE: u8 = 57;
/// Which family of address a parse refused: rustc's `AddrParseError` carries
/// the same fact, and its `Debug` prints it.
pub struct AddrParseError {
kind: u8,
}
const KIND_IPV4: u8 = 0;
const KIND_IPV6: u8 = 1;
const KIND_IP: u8 = 2;
const KIND_SOCKET: u8 = 3;
const KIND_SOCKET_V4: u8 = 4;
const KIND_SOCKET_V6: u8 = 5;
/// The sentence a failed parse prints. Written into the formatter rather
/// than returned: a function whose answer is a borrowed text is refused by
/// name in this build, and `AddrParseError` is printed far more often than
/// it is stored.
fn write_kind_text(f: &mut fmt::Formatter, kind: u8) {
if kind == KIND_IPV4 {
f.write_str("invalid IPv4 address syntax");
} else if kind == KIND_IPV6 {
f.write_str("invalid IPv6 address syntax");
} else if kind == KIND_IP {
f.write_str("invalid IP address syntax");
} else if kind == KIND_SOCKET {
f.write_str("invalid socket address syntax");
} else if kind == KIND_SOCKET_V4 {
f.write_str("invalid IPv4 socket address syntax");
} else {
f.write_str("invalid IPv6 socket address syntax");
}
}
/// rustc's `Debug` for the error names the family, so this does too.
fn write_kind_debug(f: &mut fmt::Formatter, kind: u8) {
if kind == KIND_IPV4 {
f.write_str("AddrParseError(Ipv4)");
} else if kind == KIND_IPV6 {
f.write_str("AddrParseError(Ipv6)");
} else if kind == KIND_IP {
f.write_str("AddrParseError(Ip)");
} else if kind == KIND_SOCKET {
f.write_str("AddrParseError(Socket)");
} else if kind == KIND_SOCKET_V4 {
f.write_str("AddrParseError(SocketV4)");
} else {
f.write_str("AddrParseError(SocketV6)");
}
}
impl Display for AddrParseError {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
write_kind_text(f, self.kind);
fmt::Result::Ok(())
}
}
impl Debug for AddrParseError {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
write_kind_debug(f, self.kind);
fmt::Result::Ok(())
}
}
/// An IPv4 address: rustc's four octets, network order.
pub struct Ipv4Addr {
octets: [u8; 4],
}
/// An IPv6 address: rustc's eight groups, network order.
pub struct Ipv6Addr {
segments: [u16; 8],
}
/// Either family, as rustc's enum.
pub enum IpAddr {
V4(Ipv4Addr),
V6(Ipv6Addr),
}
/// An IPv4 address and a port.
pub struct SocketAddrV4 {
ip: Ipv4Addr,
port: u16,
}
/// An IPv6 address, a port, a flow label and a scope: rustc's four fields.
pub struct SocketAddrV6 {
ip: Ipv6Addr,
port: u16,
flowinfo: u32,
scope_id: u32,
}
/// Either socket family, as rustc's enum.
pub enum SocketAddr {
V4(SocketAddrV4),
V6(SocketAddrV6),
}
impl Copy for Ipv4Addr {}
impl Copy for Ipv6Addr {}
impl Copy for IpAddr {}
impl Copy for SocketAddrV4 {}
impl Copy for SocketAddrV6 {}
impl Copy for SocketAddr {}
impl Clone for Ipv4Addr {
fn clone(&self) -> Ipv4Addr {
Ipv4Addr { octets: self.octets() }
}
}
impl Clone for Ipv6Addr {
fn clone(&self) -> Ipv6Addr {
Ipv6Addr { segments: self.segments() }
}
}
impl Clone for IpAddr {
fn clone(&self) -> IpAddr {
match *self {
IpAddr::V4(ref a) => IpAddr::V4(a.clone()),
IpAddr::V6(ref a) => IpAddr::V6(a.clone()),
}
}
}
impl Clone for SocketAddrV4 {
fn clone(&self) -> SocketAddrV4 {
SocketAddrV4 { ip: self.ip.clone(), port: self.port }
}
}
impl Clone for SocketAddrV6 {
fn clone(&self) -> SocketAddrV6 {
SocketAddrV6 { ip: self.ip.clone(), port: self.port, flowinfo: self.flowinfo, scope_id: self.scope_id }
}
}
impl Clone for SocketAddr {
fn clone(&self) -> SocketAddr {
match *self {
SocketAddr::V4(ref a) => SocketAddr::V4(a.clone()),
SocketAddr::V6(ref a) => SocketAddr::V6(a.clone()),
}
}
}
impl Ipv4Addr {
pub const UNSPECIFIED: Ipv4Addr = Ipv4Addr { octets: [0, 0, 0, 0] };
pub const LOCALHOST: Ipv4Addr = Ipv4Addr { octets: [127, 0, 0, 1] };
pub const BROADCAST: Ipv4Addr = Ipv4Addr { octets: [255, 255, 255, 255] };
pub fn new(a: u8, b: u8, c: u8, d: u8) -> Ipv4Addr {
Ipv4Addr { octets: [a, b, c, d] }
}
pub fn octets(&self) -> [u8; 4] {
[self.octets[0], self.octets[1], self.octets[2], self.octets[3]]
}
pub fn is_unspecified(&self) -> bool {
self.octets[0] == 0 && self.octets[1] == 0 && self.octets[2] == 0 && self.octets[3] == 0
}
pub fn is_loopback(&self) -> bool {
self.octets[0] == 127
}
pub fn is_broadcast(&self) -> bool {
self.octets[0] == 255 && self.octets[1] == 255 && self.octets[2] == 255 && self.octets[3] == 255
}
}
impl Ipv6Addr {
pub const UNSPECIFIED: Ipv6Addr = Ipv6Addr { segments: [0, 0, 0, 0, 0, 0, 0, 0] };
pub const LOCALHOST: Ipv6Addr = Ipv6Addr { segments: [0, 0, 0, 0, 0, 0, 0, 1] };
pub fn new(a: u16, b: u16, c: u16, d: u16, e: u16, f: u16, g: u16, h: u16) -> Ipv6Addr {
Ipv6Addr { segments: [a, b, c, d, e, f, g, h] }
}
pub fn segments(&self) -> [u16; 8] {
[
self.segments[0], self.segments[1], self.segments[2], self.segments[3],
self.segments[4], self.segments[5], self.segments[6], self.segments[7],
]
}
pub fn octets(&self) -> [u8; 16] {
let mut out: [u8; 16] = [0; 16];
let mut i = 0;
while i < 8 {
out[i * 2] = (self.segments[i] / 256) as u8;
out[i * 2 + 1] = (self.segments[i] % 256) as u8;
i = i + 1;
}
out
}
pub fn is_unspecified(&self) -> bool {
let mut i = 0;
while i < 8 {
if self.segments[i] != 0 {
return false;
}
i = i + 1;
}
true
}
pub fn is_loopback(&self) -> bool {
let mut i = 0;
while i < 7 {
if self.segments[i] != 0 {
return false;
}
i = i + 1;
}
self.segments[7] == 1
}
/// rustc's `to_ipv4_mapped`: an IPv4-mapped address as its IPv4 form.
pub fn to_ipv4_mapped(&self) -> Option<Ipv4Addr> {
let mut i = 0;
while i < 5 {
if self.segments[i] != 0 {
return None;
}
i = i + 1;
}
if self.segments[5] != 0xffff {
return None;
}
Some(Ipv4Addr {
octets: [
(self.segments[6] / 256) as u8,
(self.segments[6] % 256) as u8,
(self.segments[7] / 256) as u8,
(self.segments[7] % 256) as u8,
],
})
}
}
impl SocketAddrV4 {
pub fn new(ip: Ipv4Addr, port: u16) -> SocketAddrV4 {
SocketAddrV4 { ip: ip, port: port }
}
pub fn ip(&self) -> Ipv4Addr {
self.ip
}
pub fn port(&self) -> u16 {
self.port
}
}
impl SocketAddrV6 {
pub fn new(ip: Ipv6Addr, port: u16, flowinfo: u32, scope_id: u32) -> SocketAddrV6 {
SocketAddrV6 { ip: ip, port: port, flowinfo: flowinfo, scope_id: scope_id }
}
pub fn ip(&self) -> Ipv6Addr {
self.ip
}
pub fn port(&self) -> u16 {
self.port
}
pub fn flowinfo(&self) -> u32 {
self.flowinfo
}
pub fn scope_id(&self) -> u32 {
self.scope_id
}
}
impl IpAddr {
pub fn is_ipv4(&self) -> bool {
match *self {
IpAddr::V4(_) => true,
IpAddr::V6(_) => false,
}
}
pub fn is_ipv6(&self) -> bool {
match *self {
IpAddr::V4(_) => false,
IpAddr::V6(_) => true,
}
}
}
impl SocketAddr {
pub fn is_ipv4(&self) -> bool {
match *self {
SocketAddr::V4(_) => true,
SocketAddr::V6(_) => false,
}
}
pub fn is_ipv6(&self) -> bool {
match *self {
SocketAddr::V4(_) => false,
SocketAddr::V6(_) => true,
}
}
}
impl PartialEq for Ipv4Addr {
fn eq(&self, other: &Ipv4Addr) -> bool {
self.octets[0] == other.octets[0]
&& self.octets[1] == other.octets[1]
&& self.octets[2] == other.octets[2]
&& self.octets[3] == other.octets[3]
}
}
impl Eq for Ipv4Addr {}
impl PartialEq for Ipv6Addr {
fn eq(&self, other: &Ipv6Addr) -> bool {
let mut i = 0;
while i < 8 {
if self.segments[i] != other.segments[i] {
return false;
}
i = i + 1;
}
true
}
}
impl Eq for Ipv6Addr {}
impl PartialEq for SocketAddrV4 {
fn eq(&self, other: &SocketAddrV4) -> bool {
self.ip == other.ip && self.port == other.port
}
}
impl Eq for SocketAddrV4 {}
impl PartialEq for SocketAddrV6 {
fn eq(&self, other: &SocketAddrV6) -> bool {
self.ip == other.ip && self.port == other.port && self.flowinfo == other.flowinfo
&& self.scope_id == other.scope_id
}
}
impl Eq for SocketAddrV6 {}
impl PartialEq for IpAddr {
fn eq(&self, other: &IpAddr) -> bool {
match *self {
IpAddr::V4(ref a) => match *other {
IpAddr::V4(ref b) => a == b,
IpAddr::V6(_) => false,
},
IpAddr::V6(ref a) => match *other {
IpAddr::V4(_) => false,
IpAddr::V6(ref b) => a == b,
},
}
}
}
impl Eq for IpAddr {}
impl PartialEq for SocketAddr {
fn eq(&self, other: &SocketAddr) -> bool {
match *self {
SocketAddr::V4(ref a) => match *other {
SocketAddr::V4(ref b) => a == b,
SocketAddr::V6(_) => false,
},
SocketAddr::V6(ref a) => match *other {
SocketAddr::V4(_) => false,
SocketAddr::V6(ref b) => a == b,
},
}
}
}
impl Eq for SocketAddr {}
fn write_dec(f: &mut fmt::Formatter, value: u8) -> fmt::Result {
if value >= 100 {
f.write_uint((value / 100) as u64);
f.write_uint(((value / 10) % 10) as u64);
f.write_uint((value % 10) as u64);
fmt::Result::Ok(())
} else if value >= 10 {
f.write_uint((value / 10) as u64);
f.write_uint((value % 10) as u64);
fmt::Result::Ok(())
} else {
f.write_uint(value as u64);
fmt::Result::Ok(())
}
}
fn write_v4_octets(f: &mut fmt::Formatter, octets: [u8; 4]) -> fmt::Result {
write_dec(f, octets[0]);
f.write_str(".");
write_dec(f, octets[1]);
f.write_str(".");
write_dec(f, octets[2]);
f.write_str(".");
write_dec(f, octets[3]);
fmt::Result::Ok(())
}
fn write_hex_char(f: &mut fmt::Formatter, d: u16) {
if d == 0 {
f.write_str("0");
} else if d == 1 {
f.write_str("1");
} else if d == 2 {
f.write_str("2");
} else if d == 3 {
f.write_str("3");
} else if d == 4 {
f.write_str("4");
} else if d == 5 {
f.write_str("5");
} else if d == 6 {
f.write_str("6");
} else if d == 7 {
f.write_str("7");
} else if d == 8 {
f.write_str("8");
} else if d == 9 {
f.write_str("9");
} else if d == 10 {
f.write_str("a");
} else if d == 11 {
f.write_str("b");
} else if d == 12 {
f.write_str("c");
} else if d == 13 {
f.write_str("d");
} else if d == 14 {
f.write_str("e");
} else {
f.write_str("f");
}
}
fn hex_nibble(value: u16, at: u32) -> u16 {
let mut v: u32 = value as u32;
let mut i = at;
while i > 0 {
v = v / 16;
i = i - 1;
}
(v % 16) as u16
}
fn write_hex_group(f: &mut fmt::Formatter, value: u16) -> fmt::Result {
let mut at = 3;
while at > 0 && hex_nibble(value, at) == 0 {
at = at - 1;
}
while at > 0 {
write_hex_char(f, hex_nibble(value, at));
at = at - 1;
}
write_hex_char(f, hex_nibble(value, 0));
fmt::Result::Ok(())
}
fn write_v6_segments(f: &mut fmt::Formatter, segments: [u16; 8]) -> fmt::Result {
let mut best_start = 8;
let mut best_len = 0;
let mut i = 0;
while i < 8 {
if segments[i] == 0 {
let start = i;
let mut j = i;
while j < 8 && segments[j] == 0 {
j = j + 1;
}
if j - start > best_len {
best_len = j - start;
best_start = start;
}
i = j;
} else {
i = i + 1;
}
}
if best_len < 2 {
best_start = 8;
}
let mut i = 0;
let mut wrote = false;
while i < 8 {
if i == best_start {
f.write_str("::");
i = best_start + best_len;
wrote = false;
} else {
if wrote {
f.write_str(":");
}
write_hex_group(f, segments[i]);
wrote = true;
i = i + 1;
}
}
fmt::Result::Ok(())
}
impl Display for Ipv4Addr {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
write_v4_octets(f, self.octets)
}
}
impl Debug for Ipv4Addr {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
write_v4_octets(f, self.octets)
}
}
impl Display for Ipv6Addr {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
match self.to_ipv4_mapped() {
Some(v4) => {
f.write_str("::ffff:");
write_v4_octets(f, v4.octets)
}
None => write_v6_segments(f, self.segments),
}
}
}
impl Debug for Ipv6Addr {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
match self.to_ipv4_mapped() {
Some(v4) => {
f.write_str("::ffff:");
write_v4_octets(f, v4.octets)
}
None => write_v6_segments(f, self.segments),
}
}
}
impl Display for IpAddr {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
match *self {
IpAddr::V4(ref a) => write_v4_octets(f, a.octets),
IpAddr::V6(ref a) => write_v6_segments(f, a.segments),
}
}
}
impl Debug for IpAddr {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
match *self {
IpAddr::V4(ref a) => write_v4_octets(f, a.octets),
IpAddr::V6(ref a) => write_v6_segments(f, a.segments),
}
}
}
impl Display for SocketAddrV4 {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
write_v4_octets(f, self.ip.octets);
f.write_str(":");
f.write_uint(self.port as u64);
fmt::Result::Ok(())
}
}
impl Debug for SocketAddrV4 {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
write_v4_octets(f, self.ip.octets);
f.write_str(":");
f.write_uint(self.port as u64);
fmt::Result::Ok(())
}
}
impl Display for SocketAddrV6 {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str("[");
match self.ip.to_ipv4_mapped() {
Some(v4) => {
f.write_str("::ffff:");
write_v4_octets(f, v4.octets);
}
None => { write_v6_segments(f, self.ip.segments); }
}
if self.scope_id != 0 {
f.write_str("%");
f.write_uint(self.scope_id as u64);
}
f.write_str("]:");
f.write_uint(self.port as u64);
fmt::Result::Ok(())
}
}
impl Debug for SocketAddrV6 {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str("[");
match self.ip.to_ipv4_mapped() {
Some(v4) => {
f.write_str("::ffff:");
write_v4_octets(f, v4.octets);
}
None => { write_v6_segments(f, self.ip.segments); }
}
if self.scope_id != 0 {
f.write_str("%");
f.write_uint(self.scope_id as u64);
}
f.write_str("]:");
f.write_uint(self.port as u64);
fmt::Result::Ok(())
}
}
impl Display for SocketAddr {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
match *self {
SocketAddr::V4(ref a) => {
write_v4_octets(f, a.ip.octets);
f.write_str(":");
f.write_uint(a.port as u64);
fmt::Result::Ok(())
}
SocketAddr::V6(ref a) => {
f.write_str("[");
match a.ip.to_ipv4_mapped() {
Some(v4) => {
f.write_str("::ffff:");
write_v4_octets(f, v4.octets);
}
None => { write_v6_segments(f, a.ip.segments); }
}
if a.scope_id != 0 {
f.write_str("%");
f.write_uint(a.scope_id as u64);
}
f.write_str("]:");
f.write_uint(a.port as u64);
fmt::Result::Ok(())
}
}
}
}
impl Debug for SocketAddr {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
match *self {
SocketAddr::V4(ref a) => {
write_v4_octets(f, a.ip.octets);
f.write_str(":");
f.write_uint(a.port as u64);
fmt::Result::Ok(())
}
SocketAddr::V6(ref a) => {
f.write_str("[");
match a.ip.to_ipv4_mapped() {
Some(v4) => {
f.write_str("::ffff:");
write_v4_octets(f, v4.octets);
}
None => { write_v6_segments(f, a.ip.segments); }
}
if a.scope_id != 0 {
f.write_str("%");
f.write_uint(a.scope_id as u64);
}
f.write_str("]:");
f.write_uint(a.port as u64);
fmt::Result::Ok(())
}
}
}
}
fn hex_value(c: u8) -> u32 {
if c >= DIGIT_ZERO && c <= DIGIT_NINE {
(c - DIGIT_ZERO) as u32
} else if c >= 97 && c <= 102 {
((c - 97) as u32) + 10
} else if c >= 65 && c <= 70 {
((c - 65) as u32) + 10
} else {
99
}
}
fn parse_v4_at(b: &[u8], start: usize, end: usize) -> Option<Ipv4Addr> {
let mut out: [u8; 4] = [0; 4];
let mut field = 0;
let mut value: u32 = 0;
let mut digits = 0;
let mut i = start;
while i < end {
let c = b[i];
if c == DOT {
if digits == 0 {
return None;
}
out[field] = value as u8;
field = field + 1;
if field > 3 {
return None;
}
value = 0;
digits = 0;
} else if c >= DIGIT_ZERO && c <= DIGIT_NINE {
if digits == 3 {
return None;
}
if digits == 1 && value == 0 {
return None;
}
value = value * 10 + ((c - DIGIT_ZERO) as u32);
if value > 255 {
return None;
}
digits = digits + 1;
} else {
return None;
}
i = i + 1;
}
if digits == 0 || field != 3 {
return None;
}
out[3] = value as u8;
Some(Ipv4Addr { octets: out })
}
fn parse_port(b: &[u8], start: usize, end: usize) -> Option<u16> {
if start >= end {
return None;
}
let mut value: u32 = 0;
let mut i = start;
while i < end {
let c = b[i];
if c < DIGIT_ZERO || c > DIGIT_NINE {
return None;
}
value = value * 10 + ((c - DIGIT_ZERO) as u32);
if value > 65535 {
return None;
}
i = i + 1;
}
Some(value as u16)
}
fn parse_v6_at(b: &[u8], start: usize, end: usize) -> Option<Ipv6Addr> {
if start >= end {
return None;
}
let mut front: [u16; 8] = [0; 8];
let mut back: [u16; 8] = [0; 8];
let mut front_n = 0;
let mut back_n = 0;
let mut in_back = false;
let mut saw_double = false;
let mut need_piece = false;
let mut i = start;
while i < end {
if b[i] == COLON {
if i + 1 < end && b[i + 1] == COLON {
if saw_double {
return None;
}
saw_double = true;
in_back = true;
i = i + 2;
need_piece = false;
} else {
return None;
}
} else {
let piece_start = i;
let mut dots = 0;
let mut value: u32 = 0;
let mut digits = 0;
while i < end && b[i] != COLON {
let c = b[i];
if c == DOT {
dots = dots + 1;
} else {
let d = hex_value(c);
if d > 15 {
return None;
}
value = value * 16 + d;
digits = digits + 1;
}
i = i + 1;
}
if dots > 0 {
if i < end {
return None;
}
let addr = match parse_v4_at(b, piece_start, i) {
Some(v4) => v4,
None => return None,
};
let o = addr.octets;
let hi = ((o[0] as u16) * 256) + (o[1] as u16);
let lo = ((o[2] as u16) * 256) + (o[3] as u16);
if in_back {
if back_n + 2 > 8 {
return None;
}
back[back_n] = hi;
back[back_n + 1] = lo;
back_n = back_n + 2;
} else {
if front_n + 2 > 8 {
return None;
}
front[front_n] = hi;
front[front_n + 1] = lo;
front_n = front_n + 2;
}
} else {
if digits == 0 || digits > 4 {
return None;
}
let group = value as u16;
if in_back {
if back_n + 1 > 8 {
return None;
}
back[back_n] = group;
back_n = back_n + 1;
} else {
if front_n + 1 > 8 {
return None;
}
front[front_n] = group;
front_n = front_n + 1;
}
}
need_piece = false;
if i < end {
if i + 1 < end && b[i + 1] == COLON {
if saw_double {
return None;
}
saw_double = true;
in_back = true;
i = i + 2;
need_piece = false;
} else {
i = i + 1;
need_piece = true;
}
}
}
}
if need_piece {
return None;
}
let total = front_n + back_n;
if saw_double {
if total > 7 {
return None;
}
} else if total != 8 {
return None;
}
let mut segments: [u16; 8] = [0; 8];
let mut k = 0;
while k < front_n {
segments[k] = front[k];
k = k + 1;
}
let back_at = 8 - back_n;
let mut k = 0;
while k < back_n {
segments[back_at + k] = back[k];
k = k + 1;
}
Some(Ipv6Addr { segments: segments })
}
fn close_bracket(b: &[u8], start: usize, end: usize) -> Option<usize> {
if start >= end || b[start] != OPEN_BRACKET {
return None;
}
let mut i = start + 1;
while i < end {
if b[i] == CLOSE_BRACKET {
return Some(i);
}
i = i + 1;
}
None
}
fn parse_v6_bracketed(b: &[u8], start: usize, end: usize) -> Option<SocketAddrV6> {
let close = match close_bracket(b, start, end) {
Some(at) => at,
None => return None,
};
if close + 1 >= end || b[close + 1] != COLON {
return None;
}
let port = match parse_port(b, close + 2, end) {
Some(p) => p,
None => return None,
};
let mut percent = close;
let mut i = start + 1;
while i < close {
if b[i] == PERCENT {
percent = i;
break;
}
i = i + 1;
}
let addr = match parse_v6_at(b, start + 1, percent) {
Some(a) => a,
None => return None,
};
let mut scope: u32 = 0;
if percent < close {
let digits = match parse_scope(b, percent + 1, close) {
Some(s) => s,
None => return None,
};
scope = digits;
}
Some(SocketAddrV6 { ip: addr, port: port, flowinfo: 0, scope_id: scope })
}
fn parse_scope(b: &[u8], start: usize, end: usize) -> Option<u32> {
if start >= end {
return None;
}
let mut value: u32 = 0;
let mut i = start;
while i < end {
let c = b[i];
if c < DIGIT_ZERO || c > DIGIT_NINE {
return None;
}
if value > 429496728 {
return None;
}
value = value * 10 + ((c - DIGIT_ZERO) as u32);
i = i + 1;
}
Some(value)
}
fn parse_socket_v4_at(b: &[u8], start: usize, end: usize) -> Option<SocketAddrV4> {
let mut at = end;
let mut found = false;
let mut i = start;
while i < end {
if b[i] == COLON {
at = i;
found = true;
}
i = i + 1;
}
if !found || at + 1 >= end {
return None;
}
let ip = match parse_v4_at(b, start, at) {
Some(a) => a,
None => return None,
};
let port = match parse_port(b, at + 1, end) {
Some(p) => p,
None => return None,
};
Some(SocketAddrV4 { ip: ip, port: port })
}
impl FromStr for Ipv4Addr {
type Err = AddrParseError;
fn from_str(s: &str) -> Result<Ipv4Addr, AddrParseError> {
match parse_v4_at(s.as_bytes(), 0, s.len()) {
Some(addr) => Ok(addr),
None => Err(AddrParseError { kind: KIND_IPV4 }),
}
}
}
impl FromStr for Ipv6Addr {
type Err = AddrParseError;
fn from_str(s: &str) -> Result<Ipv6Addr, AddrParseError> {
match parse_v6_at(s.as_bytes(), 0, s.len()) {
Some(addr) => Ok(addr),
None => Err(AddrParseError { kind: KIND_IPV6 }),
}
}
}
impl FromStr for IpAddr {
type Err = AddrParseError;
fn from_str(s: &str) -> Result<IpAddr, AddrParseError> {
let b = s.as_bytes();
match parse_v4_at(b, 0, b.len()) {
Some(addr) => Ok(IpAddr::V4(addr)),
None => match parse_v6_at(b, 0, b.len()) {
Some(addr) => Ok(IpAddr::V6(addr)),
None => Err(AddrParseError { kind: KIND_IP }),
},
}
}
}
impl FromStr for SocketAddrV4 {
type Err = AddrParseError;
fn from_str(s: &str) -> Result<SocketAddrV4, AddrParseError> {
match parse_socket_v4_at(s.as_bytes(), 0, s.len()) {
Some(addr) => Ok(addr),
None => Err(AddrParseError { kind: KIND_SOCKET_V4 }),
}
}
}
impl FromStr for SocketAddrV6 {
type Err = AddrParseError;
fn from_str(s: &str) -> Result<SocketAddrV6, AddrParseError> {
match parse_v6_bracketed(s.as_bytes(), 0, s.len()) {
Some(addr) => Ok(addr),
None => Err(AddrParseError { kind: KIND_SOCKET_V6 }),
}
}
}
impl FromStr for SocketAddr {
type Err = AddrParseError;
fn from_str(s: &str) -> Result<SocketAddr, AddrParseError> {
let b = s.as_bytes();
if b.len() > 0 && b[0] == OPEN_BRACKET {
match parse_v6_bracketed(b, 0, b.len()) {
Some(addr) => Ok(SocketAddr::V6(addr)),
None => Err(AddrParseError { kind: KIND_SOCKET }),
}
} else {
match parse_socket_v4_at(b, 0, b.len()) {
Some(addr) => Ok(SocketAddr::V4(addr)),
None => Err(AddrParseError { kind: KIND_SOCKET }),
}
}
}
}
impl From<[u8; 4]> for Ipv4Addr {
fn from(octets: [u8; 4]) -> Ipv4Addr {
Ipv4Addr { octets: octets }
}
}
impl From<[u8; 16]> for Ipv6Addr {
fn from(octets: [u8; 16]) -> Ipv6Addr {
let mut segments: [u16; 8] = [0; 8];
let mut i = 0;
while i < 8 {
segments[i] = ((octets[i * 2] as u16) * 256) + (octets[i * 2 + 1] as u16);
i = i + 1;
}
Ipv6Addr { segments: segments }
}
}
impl From<Ipv4Addr> for IpAddr {
fn from(addr: Ipv4Addr) -> IpAddr {
IpAddr::V4(addr)
}
}
impl From<Ipv6Addr> for IpAddr {
fn from(addr: Ipv6Addr) -> IpAddr {
IpAddr::V6(addr)
}
}
}
"#),

];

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
const STD_ARCH: &str = r#"pub use crate::core::arch;
"#;

/// `std::ptr`'s re-export, spliced exactly when the floor carries `CORE_PTR` (see
/// [`names_ptr`] and `splice_text`'s `with_ptr`): rustc's `std` carries the module as
/// a re-export of `core::ptr`, so a crate that names it reaches the same declaration
/// by either path, and a crate that never does pays for neither.
const STD_PTR: &str = r#"pub use crate::core::ptr;
"#;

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
pub(crate) const STD_PRIM_MODULES: &str = r#"pub use crate::core::u8;
pub use crate::core::u16;
pub use crate::core::u32;
pub use crate::core::u64;
pub use crate::core::u128;
pub use crate::core::i8;
pub use crate::core::i16;
pub use crate::core::i32;
pub use crate::core::i64;
pub use crate::core::i128;
pub use crate::core::f32;
pub use crate::core::f64;
"#;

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
    let total = FRAGMENTS.iter().filter(|(name, _)| wanted(name)).map(|(_, body)| without_comment_lines_len(body)).sum::<usize>()
        + if with_arch { without_comment_lines_len(STD_ARCH) } else { 0 }
        + if with_ptr { without_comment_lines_len(STD_PTR) } else { 0 }
        + if with_prim_mods { without_comment_lines_len(STD_PRIM_MODULES) } else { 0 }
        + without_comment_lines_len(STD_CLOSE);
    into.reserve(total);
    for (name, body) in FRAGMENTS {
        if wanted(name) {
            push_without_comment_lines(into, body);
        }
    }
    if with_arch {
        push_without_comment_lines(into, STD_ARCH);
    }
    if with_ptr {
        push_without_comment_lines(into, STD_PTR);
    }
    if with_prim_mods {
        push_without_comment_lines(into, STD_PRIM_MODULES);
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
pub fn every_fragment() -> impl Iterator<Item = &'static str> {
    FRAGMENTS.iter().map(|(_, body)| *body)
}

/// What a fragment offers a crate: the types and free functions its own text
/// declares `pub`. Scanned from the text it describes, so a module cannot gain a
/// public type without the demand rule learning its name.
pub(crate) fn declared_names(body: &'static str) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    let mut push = |name: &'static str, out: &mut Vec<&'static str>| {
        if !name.is_empty() && !out.contains(&name) {
            out.push(name);
        }
    };
    for line in body.lines() {
        let line = line.trim_start();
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
fn re_exported_names(line: &'static str) -> Vec<&'static str> {
    let Some(rest) = line.strip_prefix("pub use ") else { return Vec::new() };
    let rest = rest.split(';').next().unwrap_or(rest).trim_end();
    if rest.is_empty() {
        return Vec::new();
    }
    let last_segment = |path: &'static str| -> &'static str { path.trim().rsplit("::").next().unwrap_or(path).trim() };
    if let Some((_, alias)) = rest.rsplit_once(" as ") {
        let alias = alias.trim();
        return if alias.is_empty() { Vec::new() } else { vec![alias] };
    }
    let Some(open) = rest.find('{') else {
        return vec![last_segment(rest)];
    };
    let Some(close) = rest.rfind('}') else { return Vec::new() };
    let prefix = rest[..open].trim_end().trim_end_matches("::");
    let mut out: Vec<&'static str> = Vec::new();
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
            let Some(module) = DEMANDED.iter().find(|module| **module == segment) else { continue };
            if matches!(*module, "text" | "alloc") || out.contains(module) {
                continue;
            }
            out.push(*module);
        }
    };
    for (_, krate) in externs.crates.iter().chain(externs.reexported.iter()) {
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
        .chain(externs.reexported.iter())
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
    let mut kept: Vec<&'static str> = FRAGMENTS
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
                && (declared_names(body).iter().any(|declared| words.contains(declared))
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
    for (module, body) in SMALL_MODULE_ITEMS {
        if kept.contains(module) {
            continue;
        }
        let written = declared_names(body).iter().any(|declared| words.contains(declared));
        let named = FRAGMENTS
            .iter()
            .filter(|(name, _)| name.is_empty() || kept.contains(name))
            .any(|(_, body)| names_module(body, module));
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
        && (words.contains("Ord") || words.contains("PartialOrd") || words.contains("partial_cmp"))
    {
        kept.push("cmp");
    }
    loop {
        let mut grew = false;
        for (name, body) in FRAGMENTS {
            if !(name.is_empty() || kept.contains(name)) {
                continue;
            }
            for (other, _) in FRAGMENTS {
                if other.is_empty() || kept.contains(other) || !names_module(body, other) {
                    continue;
                }
                kept.push(other);
                grew = true;
            }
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
pub fn omitted(demanded: &[&str]) -> Vec<(&'static str, &'static str)> {
    let mut out: Vec<(&'static str, &'static str)> = Vec::new();
    for (name, body) in FRAGMENTS {
        if name.is_empty() || demanded.contains(name) {
            continue;
        }
        for module in declared_modules(body) {
            out.push((module, name));
        }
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
fn declared_modules(body: &'static str) -> Vec<&'static str> {
    let name_of = |rest: &'static str| {
        let len = rest.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(rest.len());
        (len > 0).then(|| &rest[..len])
    };
    // Two shapes a crate cannot path to: a path re-export (`core::ptr` is
    // `pub use crate::core::ptr`) and a private module that carries an impl set
    // (`mod core_num_ops`). A fragment that opens with one of those is that module
    // and nothing else, whichever order the rest of its text is in.
    let mut declared: Vec<(usize, &'static str)> = Vec::new();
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
const SMALL_MODULE_ITEMS: &[(&str, &str)] = &[
    ("mem", crate::pipeline::CORE_MEM),
    ("cmp", crate::pipeline::CORE_CMP),
    ("ops", crate::pipeline::CORE_OPS),
];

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
    FRAGMENTS
        .iter()
        .filter(|(name, _)| name.is_empty() || demanded.contains(name))
        .any(|(_, body)| floor_body_reaches_scalar_rows(body))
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
    let keys = declared_row_names(crate::pipeline::CORE_SCALAR_ROWS);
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
    let keys = declared_row_names(crate::pipeline::CORE_SCALAR_ROWS);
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
    atomic_names().iter().any(|name| words.contains(name)) || words.contains("atomic") || words.contains("sync")
}

/// The names the atomics answer to: every `Atomic*` type the `sync` fragment
/// declares, read out of the text it describes so a width added there is demanded
/// without a second list to keep in step. `Ordering` is not one of them:
/// `std::cmp::Ordering` is a different type with the same name, and a crate that
/// writes that one alone needs no atomic.
fn atomic_names() -> Vec<&'static str> {
    FRAGMENTS
        .iter()
        .filter(|(module, _)| *module == "sync")
        .flat_map(|(_, body)| declared_names(body))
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
        || FRAGMENTS
            .iter()
            .filter(|(module, _)| *module == "collections")
            .flat_map(|(_, body)| declared_names(body))
            .any(|name| words.contains(name))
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
    texts
        .into_iter()
        .any(|text| code_names(text, "Iter") || code_names(text, "IterMut"))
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
    match build {
        true => PROC_MACRO_CRATE_BUILD,
        false => PROC_MACRO_CRATE,
    }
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
pub const PROC_MACRO_CRATE_BUILD: &str = r##"// The `proc_macro` crate surface a procedural-macro build gets.
//
// The module is written under the name `pm`. In the real splice it is named
// `__busty_proc_macro_crate` (`crate::prelude::PROC_MACRO_CRATE_BUILD`, bound by
// `extern crate proc_macro;`). Nothing in the body names the module, so the rename is
// textual.
//
// This is a working surface, not a plate of panics: `TokenStream::from_str_checked`
// really lexes Rust token text into trees, display renders them back, and the
// `Literal` constructors answer rustc's spellings. Spans are opaque ids and every span
// the lexer produces is the call site, because this build has no source map.
//
// Dialect facts this body is held to (each cost a probe): no `u8 as char`, no `String`
// slicing, no borrow of a temporary, `Vec::new()` needs its type written, a `Vec` of
// non-`Copy` elements cannot be cloned (clone element by element), `derive(Clone)` on a
// type that recurses through a `Vec` produces a wrong impl (write `Clone` by hand), and
// `Formatter::write_str` refuses `&String` (render to a `String`, hand it to `write!`).
pub mod __busty_proc_macro_crate {
use core::fmt;
/// `proc_macro::is_available`: inside a procedural-macro build the API is usable.
pub fn is_available() -> bool { true }
const CALL_SITE_ID: u32 = 0;
const MIXED_SITE_ID: u32 = 1;
/// `proc_macro::Delimiter`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Delimiter {
Parenthesis,
Brace,
Bracket,
None,
}
/// `proc_macro::Spacing`: whether a punctuation character is glued to the one
/// after it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spacing {
Alone,
Joint,
}
fn is_joint(spacing: Spacing) -> bool {
match spacing {
Spacing::Joint => true,
Spacing::Alone => false,
}
}
/// `proc_macro::Span`, as an opaque id.
#[derive(Clone, Copy)]
pub struct Span {
id: u32,
}
impl Span {
pub fn call_site() -> Span { Span { id: CALL_SITE_ID } }
pub fn mixed_site() -> Span { Span { id: MIXED_SITE_ID } }
pub fn resolved_at(&self, other: Span) -> Span {
let _ = other;
Span { id: self.id }
}
pub fn located_at(&self, other: Span) -> Span {
let _ = other;
Span { id: self.id }
}
pub fn join(&self, other: Span) -> Option<Span> {
let _ = other;
Some(Span { id: self.id })
}
}
/// `proc_macro::TokenTree`.
pub enum TokenTree {
Group(Group),
Ident(Ident),
Punct(Punct),
Literal(Literal),
}
impl Clone for TokenTree {
fn clone(&self) -> TokenTree {
match self {
TokenTree::Group(g) => TokenTree::Group(g.clone()),
TokenTree::Ident(i) => TokenTree::Ident(i.clone()),
TokenTree::Punct(p) => TokenTree::Punct(p.clone()),
TokenTree::Literal(l) => TokenTree::Literal(l.clone()),
}
}
}
impl TokenTree {
pub fn span(&self) -> Span {
match self {
TokenTree::Group(g) => g.span(),
TokenTree::Ident(i) => i.span(),
TokenTree::Punct(p) => p.span(),
TokenTree::Literal(l) => l.span(),
}
}
}
/// `proc_macro::Group`: a delimited sub-stream.
pub struct Group {
delimiter: Delimiter,
stream: TokenStream,
span: Span,
span_open: Span,
span_close: Span,
}
impl Clone for Group {
fn clone(&self) -> Group {
Group {
delimiter: self.delimiter,
stream: self.stream.clone(),
span: self.span,
span_open: self.span_open,
span_close: self.span_close,
}
}
}
impl Group {
pub fn new(delimiter: Delimiter, stream: TokenStream) -> Group {
let span = Span::call_site();
Group {
delimiter: delimiter,
stream: stream,
span: span,
span_open: span,
span_close: span,
}
}
pub fn delimiter(&self) -> Delimiter { self.delimiter }
pub fn stream(&self) -> TokenStream { self.stream.clone() }
pub fn span(&self) -> Span { self.span }
pub fn span_open(&self) -> Span { self.span_open }
pub fn span_close(&self) -> Span { self.span_close }
pub fn set_span(&mut self, span: Span) { self.span = span; }
}
/// `proc_macro::Ident`, holding the text as written: a raw identifier keeps its
/// `r#` in the text, which is what it prints.
#[derive(Clone)]
pub struct Ident {
text: String,
span: Span,
}
impl Ident {
pub fn new(string: &str, span: Span) -> Ident { Ident { text: String::from(string), span: span } }
pub fn new_raw(string: &str, span: Span) -> Ident { Ident { text: String::from(string), span: span } }
pub fn span(&self) -> Span { self.span }
pub fn set_span(&mut self, span: Span) { self.span = span; }
}
/// `proc_macro::Punct`: one punctuation character and its spacing.
#[derive(Clone, Copy)]
pub struct Punct {
ch: char,
spacing: Spacing,
span: Span,
}
impl Punct {
pub fn new(ch: char, spacing: Spacing) -> Punct { Punct { ch: ch, spacing: spacing, span: Span::call_site() } }
pub fn as_char(&self) -> char { self.ch }
pub fn spacing(&self) -> Spacing { self.spacing }
pub fn span(&self) -> Span { self.span }
pub fn set_span(&mut self, span: Span) { self.span = span; }
}
/// `proc_macro::Literal`, holding a literal's exact source spelling.
#[derive(Clone)]
pub struct Literal {
text: String,
span: Span,
}
impl Literal {
fn spelled(text: String) -> Literal { Literal { text: text, span: Span::call_site() } }
pub fn from_str_checked(repr: &str) -> core::result::Result<Literal, LexError> {
match literal_text_is_valid(repr) {
true => Ok(Literal::spelled(String::from(repr))),
false => Err(bad_token()),
}
}
pub unsafe fn from_str_unchecked(repr: &str) -> Literal { Literal::spelled(String::from(repr)) }
pub fn string(string: &str) -> Literal {
let mut out = String::from("\"");
push_escaped(&mut out, string, Quote::Str);
out.push('"');
                Literal::spelled(out)
            }
            pub fn character(ch: char) -> Literal {
                let mut out = String::from("'");
                push_char_escaped(&mut out, ch, Quote::Char);
                out.push('\'');
                Literal::spelled(out)
            }
            pub fn byte_character(byte: u8) -> Literal {
                let mut out = String::from("b'");
                push_byte(&mut out, byte, Quote::Char);
                out.push('\'');
                Literal::spelled(out)
            }
            pub fn byte_string(buf: &[u8]) -> Literal {
                let mut out = String::from("b\"");
for b in buf {
push_byte(&mut out, *b, Quote::Str);
}
out.push('"');
                Literal::spelled(out)
            }
            pub fn u8_suffixed(n: u8) -> Literal { Literal::spelled(format!("{}u8", n)) }
            pub fn u16_suffixed(n: u16) -> Literal { Literal::spelled(format!("{}u16", n)) }
            pub fn u32_suffixed(n: u32) -> Literal { Literal::spelled(format!("{}u32", n)) }
            pub fn u64_suffixed(n: u64) -> Literal { Literal::spelled(format!("{}u64", n)) }
            pub fn u128_suffixed(n: u128) -> Literal { Literal::spelled(format!("{}u128", n)) }
            pub fn usize_suffixed(n: usize) -> Literal { Literal::spelled(format!("{}usize", n)) }
            pub fn i8_suffixed(n: i8) -> Literal { Literal::spelled(format!("{}i8", n)) }
            pub fn i16_suffixed(n: i16) -> Literal { Literal::spelled(format!("{}i16", n)) }
            pub fn i32_suffixed(n: i32) -> Literal { Literal::spelled(format!("{}i32", n)) }
            pub fn i64_suffixed(n: i64) -> Literal { Literal::spelled(format!("{}i64", n)) }
            pub fn i128_suffixed(n: i128) -> Literal { Literal::spelled(format!("{}i128", n)) }
            pub fn isize_suffixed(n: isize) -> Literal { Literal::spelled(format!("{}isize", n)) }
            pub fn u8_unsuffixed(n: u8) -> Literal { Literal::spelled(format!("{}", n)) }
            pub fn u16_unsuffixed(n: u16) -> Literal { Literal::spelled(format!("{}", n)) }
            pub fn u32_unsuffixed(n: u32) -> Literal { Literal::spelled(format!("{}", n)) }
            pub fn u64_unsuffixed(n: u64) -> Literal { Literal::spelled(format!("{}", n)) }
            pub fn u128_unsuffixed(n: u128) -> Literal { Literal::spelled(format!("{}", n)) }
            pub fn usize_unsuffixed(n: usize) -> Literal { Literal::spelled(format!("{}", n)) }
            pub fn i8_unsuffixed(n: i8) -> Literal { Literal::spelled(format!("{}", n)) }
            pub fn i16_unsuffixed(n: i16) -> Literal { Literal::spelled(format!("{}", n)) }
            pub fn i32_unsuffixed(n: i32) -> Literal { Literal::spelled(format!("{}", n)) }
            pub fn i64_unsuffixed(n: i64) -> Literal { Literal::spelled(format!("{}", n)) }
            pub fn i128_unsuffixed(n: i128) -> Literal { Literal::spelled(format!("{}", n)) }
            pub fn isize_unsuffixed(n: isize) -> Literal { Literal::spelled(format!("{}", n)) }
            pub fn f32_suffixed(f: f32) -> Literal { Literal::spelled(format!("{}f32", float_text32(f))) }
            pub fn f64_suffixed(f: f64) -> Literal { Literal::spelled(format!("{}f64", float_text64(f))) }
            pub fn f32_unsuffixed(f: f32) -> Literal { Literal::spelled(float_text32(f)) }
            pub fn f64_unsuffixed(f: f64) -> Literal { Literal::spelled(float_text64(f)) }
            pub fn span(&self) -> Span { self.span }
            pub fn set_span(&mut self, span: Span) { self.span = span; }
        }

        /// `proc_macro::LexError`: the text is not a token sequence (or a literal).
        pub struct LexError {
            _private: (),
        }

        impl fmt::Display for LexError { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("bad token") } }

        impl fmt::Debug for LexError { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("LexError") } }

        fn bad_token() -> LexError { LexError { _private: () } }

        /// `proc_macro::TokenStream`: a sequence of token trees.
        pub struct TokenStream {
            trees: Vec<TokenTree>,
        }

        impl Clone for TokenStream {
            fn clone(&self) -> TokenStream {
                let mut trees: Vec<TokenTree> = Vec::new();
                for tree in &self.trees { trees.push(tree.clone()); }
                TokenStream { trees: trees }
            }
        }

        impl TokenStream {
            pub fn new() -> TokenStream { TokenStream { trees: Vec::new() } }
            pub fn is_empty(&self) -> bool { self.trees.is_empty() }
            pub fn from_str_checked(src: &str) -> core::result::Result<TokenStream, LexError> {
                let buf = src.as_bytes();
                let mut pos: usize = 0;
                let trees = lex_until(src, buf, &mut pos, false, 0)?;
                Ok(TokenStream { trees: trees })
            }
            pub fn from_str_unchecked(src: &str) -> TokenStream {
                match TokenStream::from_str_checked(src) {
                    Ok(ts) => ts,
                    Err(_) => TokenStream::new(),
                }
            }
            pub fn into_iter(self) -> self::token_stream::IntoIter { self::token_stream::IntoIter { items: self.trees, pos: 0 } }
        }

        /// rustc's two `Extend` impls for `TokenStream`: a stream absorbs any
        /// `IntoIterator` of token trees or of streams, which is the append `quote`
        /// leans on.
        impl core::iter::Extend<TokenTree> for TokenStream {
            fn extend<I: IntoIterator<Item = TokenTree>>(&mut self, trees: I) {
                self.trees.extend(trees);
            }
        }

        impl core::iter::Extend<TokenStream> for TokenStream {
            fn extend<I: IntoIterator<Item = TokenStream>>(&mut self, streams: I) {
                for stream in streams {
                    let TokenStream { trees } = stream;
                    self.trees.extend(trees);
                }
            }
        }

        impl Default for TokenStream { fn default() -> TokenStream { TokenStream::new() } }

        /// `impl From<TokenTree> for TokenStream`: rustc has it, and a derive that
        /// answers with one group or identifier writes `TokenStream::from(tree)`.
        /// `FromIterator` is rustc's too, but nothing carried here collects through
        /// it yet, so no impl is declared.
        impl From<TokenTree> for TokenStream {
            fn from(tree: TokenTree) -> TokenStream {
                let mut trees: Vec<TokenTree> = Vec::new();
                trees.push(tree);
                TokenStream { trees: trees }
            }
        }

        impl fmt::Display for TokenStream {
            fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
                let s = render_stream(&self.trees);
                write!(f, "{}", s)
            }
        }

        impl fmt::Debug for TokenStream {
            fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
                let s = debug_stream(&self.trees);
                write!(f, "{}", s)
            }
        }

        impl core::str::FromStr for TokenStream {
            type Err = LexError;
            fn from_str(src: &str) -> core::result::Result<TokenStream, LexError> { TokenStream::from_str_checked(src) }
        }

        impl core::str::FromStr for Literal {
            type Err = LexError;
            fn from_str(src: &str) -> core::result::Result<Literal, LexError> { Literal::from_str_checked(src) }
        }

        impl core::iter::IntoIterator for TokenStream {
            type Item = TokenTree;
            type IntoIter = self::token_stream::IntoIter;
            fn into_iter(self) -> self::token_stream::IntoIter { self::token_stream::IntoIter { items: self.trees, pos: 0 } }
        }

        pub mod token_stream {
            /// The consuming iterator over a `TokenStream`'s trees.
            pub struct IntoIter {
                pub(crate) items: Vec<super::TokenTree>,
                pub(crate) pos: usize,
            }
            impl IntoIter {
                pub fn size_hint(&self) -> (usize, Option<usize>) {
                    let remaining = self.items.len() - self.pos;
                    (remaining, Some(remaining))
                }
                pub fn len(&self) -> usize { self.items.len() - self.pos }
            }
            impl core::iter::Iterator for IntoIter {
                type Item = super::TokenTree;
                fn next(&mut self) -> Option<super::TokenTree> {
                    if self.pos < self.items.len() {
                        let item = self.items[self.pos].clone();
                        self.pos += 1;
                        Some(item)
                    } else { None }
                }
            }
            impl core::iter::ExactSizeIterator for IntoIter { fn len(&self) -> usize { self.items.len() - self.pos } }
        }

        /// The driver's declaration-table reader calls this: the byte at `index`, or `0`
        /// past the end (`pipeline::append_proc_macro_registration`).
        pub fn table_byte(table: &[u8], index: usize) -> usize {
            if index < table.len() {
                table[index] as usize
            } else { 0 }
        }

        // Rendering: trees back to text that lexes to the same trees.

        fn render_stream(trees: &Vec<TokenTree>) -> String {
            let mut out = String::new();
            let mut first = true;
            let mut prev_joint = false;
            for tree in trees {
                if !first && !prev_joint { out.push(' '); }
                push_tree(&mut out, tree);
                prev_joint = match tree {
                    TokenTree::Punct(p) => is_joint(p.spacing()),
                    _ => false,
                };
                first = false;
            }
            out
        }

        fn push_tree(out: &mut String, tree: &TokenTree) {
            match tree {
                TokenTree::Group(g) => push_group(out, g),
                TokenTree::Ident(i) => out.push_str(&i.text),
                TokenTree::Punct(p) => out.push(p.ch),
                TokenTree::Literal(l) => out.push_str(&l.text),
            }
        }

        fn push_group(out: &mut String, g: &Group) {
            let inner = render_stream(&g.stream.trees);
            match g.delimiter {
                Delimiter::Parenthesis => { out.push('('); out.push_str(&inner); out.push(')'); }
                Delimiter::Brace => { out.push('{'); out.push_str(&inner); out.push('}'); }
                Delimiter::Bracket => { out.push('['); out.push_str(&inner); out.push(']'); }
                Delimiter::None => out.push_str(&inner),
            }
        }

        fn debug_stream(trees: &Vec<TokenTree>) -> String {
            let mut out = String::from("TokenStream [");
            let mut first = true;
            for tree in trees {
                if !first { out.push_str(", "); }
                push_tree_debug(&mut out, tree);
                first = false;
            }
            out.push(']');
            out
        }

        fn push_group_debug(out: &mut String, g: &Group) {
            out.push_str("Group { delimiter: ");
            match g.delimiter {
                Delimiter::Parenthesis => out.push_str("Parenthesis"),
                Delimiter::Brace => out.push_str("Brace"),
                Delimiter::Bracket => out.push_str("Bracket"),
                Delimiter::None => out.push_str("None"),
            }
            out.push_str(", stream: ");
            let inner = debug_stream(&g.stream.trees);
            out.push_str(&inner);
            out.push_str(" }");
        }

        fn push_tree_debug(out: &mut String, tree: &TokenTree) {
            match tree {
                TokenTree::Group(g) => push_group_debug(out, g),
                TokenTree::Ident(i) => {
                    out.push_str("Ident { sym: ");
                    out.push_str(&i.text);
                    out.push_str(" }");
                }
                TokenTree::Punct(p) => {
                    out.push_str("Punct { ch: ");
                    out.push(p.ch);
                    out.push_str(", spacing: ");
                    match p.spacing {
                        Spacing::Alone => out.push_str("Alone"),
                        Spacing::Joint => out.push_str("Joint"),
                    }
                    out.push_str(" }");
                }
                TokenTree::Literal(l) => {
                    out.push_str("Literal { ");
                    out.push_str(&l.text);
                    out.push_str(" }");
                }
            }
        }

        impl fmt::Display for TokenTree {
            fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
                let mut s = String::new();
                push_tree(&mut s, self);
                write!(f, "{}", s)
            }
        }

        impl fmt::Debug for TokenTree {
            fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
                let mut s = String::new();
                push_tree_debug(&mut s, self);
                write!(f, "{}", s)
            }
        }

        impl fmt::Display for Group {
            fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
                let mut s = String::new();
                push_group(&mut s, self);
                write!(f, "{}", s)
            }
        }

        impl fmt::Debug for Group {
            fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
                let mut s = String::new();
                push_group_debug(&mut s, self);
                write!(f, "{}", s)
            }
        }

        impl fmt::Display for Ident { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { write!(f, "{}", self.text) } }

        impl fmt::Debug for Ident {
            fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
                let mut s = String::from("Ident { sym: ");
                s.push_str(&self.text);
                s.push_str(" }");
                write!(f, "{}", s)
            }
        }

        impl fmt::Display for Punct { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { write!(f, "{}", self.ch) } }

        impl fmt::Debug for Punct {
            fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
                let mut s = String::from("Punct { ch: ");
                s.push(self.ch);
                s.push_str(", spacing: ");
                match self.spacing {
                    Spacing::Alone => s.push_str("Alone"),
                    Spacing::Joint => s.push_str("Joint"),
                }
                s.push_str(" }");
                write!(f, "{}", s)
            }
        }

        impl fmt::Display for Literal { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { write!(f, "{}", self.text) } }

        impl fmt::Debug for Literal {
            fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
                let mut s = String::from("Literal { ");
                s.push_str(&self.text);
                s.push_str(" }");
                write!(f, "{}", s)
            }
        }

        // Literal spellings.

        fn float_text32(f: f32) -> String {
            let mut s = format!("{}", f);
            finish_float(&mut s);
            s
        }

        fn float_text64(f: f64) -> String {
            let mut s = format!("{}", f);
            finish_float(&mut s);
            s
        }

        /// rustc writes `1.5`, `2.0` and `1e300`; `{}` writes `2` for `2.0`, so a text
        /// with neither a point nor an exponent gets one appended.
        fn finish_float(s: &mut String) {
            let mut point = false;
            for b in s.as_bytes() { if *b == b'.' || *b == b'e' || *b == b'E' { point = true; } }
            if !point { s.push_str(".0"); }
        }

        #[derive(Clone, Copy)]
        enum Quote {
            Str,
            Char,
        }

        /// Bytes `0x20` to `0x7e`, one character each. Index `0x23` is a placeholder: a
        /// `#` in that slot would put a quote immediately before a hash, which ends the
        /// raw string the prelude stores this module in, so `#` is answered before the
        /// lookup.
        const PRINTABLE: &str = " !\"~$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~";
fn push_printable(out: &mut String, b: u8) {
if b == b'#' {
out.push('#');
} else if b >= 0x20 && b <= 0x7e {
let index = (b as usize) - 0x20;
out.push_str(&PRINTABLE[index..index + 1]);
} else {
out.push_str("\\x");
let hex = format!("{:02x}", b);
out.push_str(&hex);
}
}
/// A byte string's or a byte character's content. A byte at or above `0x80` is
/// written `\xNN`, which is how rustc writes it.
fn push_byte(out: &mut String, b: u8, quote: Quote) {
if b == b'\\' {
out.push_str("\\\\");
} else if b == b'"' {
                match quote {
                    Quote::Str => out.push_str("\\\""),
Quote::Char => out.push('"'),
                }
            } else if b == b'\'' {
                match quote {
                    Quote::Str => out.push('\''),
                    Quote::Char => out.push_str("\\'"),
                }
            } else if b == b'\n' {
                out.push_str("\\n");
            } else if b == b'\r' {
                out.push_str("\\r");
            } else if b == b'\t' {
                out.push_str("\\t");
            } else if b == 0 {
                out.push_str("\\0");
            } else { push_printable(out, b); }
        }

        /// A string's or a byte string's content, byte by byte. A run of bytes at or
        /// above `0x80` is one or more UTF-8 characters and is copied through whole: a
        /// run begins and ends at a character boundary because every ASCII byte is a
        /// character of its own.
        fn push_escaped(out: &mut String, src: &str, quote: Quote) {
            let buf = src.as_bytes();
            let mut i: usize = 0;
            while i < buf.len() {
                let b = buf[i];
                if b < 0x80 {
                    push_byte(out, b, quote);
                    i += 1;
                } else {
                    let start = i;
                    while i < buf.len() && buf[i] >= 0x80 { i += 1; }
                    out.push_str(&src[start..i]);
                }
            }
        }

        fn push_char_escaped(out: &mut String, ch: char, quote: Quote) {
            if ch == '\\' {
                out.push_str("\\\\");
            } else if ch == '"' {
match quote {
Quote::Str => out.push_str("\\\""),
Quote::Char => out.push('"'),
                }
            } else if ch == '\'' {
                match quote {
                    Quote::Str => out.push('\''),
                    Quote::Char => out.push_str("\\'"),
                }
            } else if ch == '\n' {
                out.push_str("\\n");
            } else if ch == '\r' {
                out.push_str("\\r");
            } else if ch == '\t' {
                out.push_str("\\t");
            } else if ch == '\u{0}' {
                out.push_str("\\0");
            } else if ch < ' ' || ch == '\u{7f}' {
                let code = ch as u32;
                let hex = format!("{:x}", code);
                out.push_str("\\u{");
                out.push_str(&hex);
                out.push('}');
            } else { out.push(ch); }
        }

        // Literal validation for `from_str_checked`.

        fn literal_text_is_valid(text: &str) -> bool {
            let buf = text.as_bytes();
            if buf.is_empty() { return false; }
            let first = buf[0];
            if is_digit(first) { return number_end(buf, 0) == buf.len(); }
            match single_literal_end(buf, 0) {
                Some(end) => end == buf.len(),
                None => false,
            }
        }

        /// The end of one literal starting at `start` (a quote or a `b`/`c`/`r` prefix),
        /// or `None` when the text there is not a literal.
        fn single_literal_end(buf: &[u8], start: usize) -> Option<usize> {
            match buf[start] {
                b'"' => match scan_quoted(buf, start) {
Ok(end) => Some(end),
Err(_) => None,
},
b'\'' => scan_char(buf, start),
b'r' => match raw_literal_end(buf, start) {
Ok(found) => found,
Err(_) => None,
},
b'b' => prefixed_end(buf, start, true),
b'c' => prefixed_end(buf, start, false),
_ => None,
}
}
fn prefixed_end(buf: &[u8], start: usize, byte_char: bool) -> Option<usize> {
if start + 1 >= buf.len() { return None; }
match buf[start + 1] {
b'"' => match scan_quoted(buf, start + 1) {
                    Ok(end) => Some(end),
                    Err(_) => None,
                },
                b'\'' => match byte_char {
                    true => scan_char(buf, start + 1),
                    false => None,
                },
                b'r' => match raw_literal_end(buf, start + 1) {
                    Ok(found) => found,
                    Err(_) => None,
                },
                _ => None,
            }
        }

        // The lexer.

        fn is_digit(b: u8) -> bool { b >= b'0' && b <= b'9' }

        fn is_hex_letter(b: u8) -> bool { (b >= b'a' && b <= b'f') || (b >= b'A' && b <= b'F') }

        fn ident_start(b: u8) -> bool { b == b'_' || (b >= b'a' && b <= b'z') || (b >= b'A' && b <= b'Z') }

        fn ident_continue(b: u8) -> bool { ident_start(b) || is_digit(b) }

        /// The one table every `Punct` character comes from: this build cannot cast a
        /// byte to a `char`. `_` is an identifier, and a quote is punctuation here.
        fn punct_char(b: u8) -> Option<char> {
            match b {
                b'+' => Some('+'),
                b'-' => Some('-'),
                b'*' => Some('*'),
                b'/' => Some('/'),
                b'%' => Some('%'),
                b'^' => Some('^'),
                b'!' => Some('!'),
                b'&' => Some('&'),
                b'|' => Some('|'),
                b'=' => Some('='),
                b'<' => Some('<'),
                b'>' => Some('>'),
                b'@' => Some('@'),
                b'.' => Some('.'),
                b',' => Some(','),
                b';' => Some(';'),
                b':' => Some(':'),
                b'$' => Some('$'),
                b'?' => Some('?'),
                b'~' => Some('~'),
                b'#' => Some('#'),
                b'\'' => Some('\''),
                _ => None,
            }
        }

        /// Whitespace, `//…` and nested `/* … */`, skipped.
        fn skip_trivia(buf: &[u8], pos: &mut usize) -> core::result::Result<(), LexError> {
            loop {
                if *pos >= buf.len() { return Ok(()); }
                let b = buf[*pos];
                if b == b' ' || b == b'\t' || b == b'\n' || b == b'\r' || b == 0x0b || b == 0x0c {
                    *pos += 1;
                } else if b == b'/' && *pos + 1 < buf.len() && buf[*pos + 1] == b'/' {
                    while *pos < buf.len() && buf[*pos] != b'\n' { *pos += 1; }
                } else if b == b'/' && *pos + 1 < buf.len() && buf[*pos + 1] == b'*' {
                    *pos += 2;
                    let mut depth: usize = 1;
                    while *pos < buf.len() {
                        if buf[*pos] == b'/' && *pos + 1 < buf.len() && buf[*pos + 1] == b'*' {
                            depth += 1;
                            *pos += 2;
                        } else if buf[*pos] == b'*' && *pos + 1 < buf.len() && buf[*pos + 1] == b'/' {
                            depth -= 1;
                            *pos += 2;
                            if depth == 0 { break; }
                        } else { *pos += 1; }
                    }
                    if depth != 0 { return Err(bad_token()); }
                } else { return Ok(()); }
            }
        }

        fn lex_until(
            src: &str,
            buf: &[u8],
            pos: &mut usize,
            in_group: bool,
            depth: usize,
        ) -> core::result::Result<Vec<TokenTree>, LexError> {
            if depth > 64 { return Err(bad_token()); }
            let mut trees: Vec<TokenTree> = Vec::new();
            loop {
                skip_trivia(buf, pos)?;
                if *pos >= buf.len() {
                    if in_group { return Err(bad_token()); }
                    return Ok(trees);
                }
                let b = buf[*pos];
                if b == b')' || b == b']' || b == b'}' {
                    if in_group { return Ok(trees); }
                    return Err(bad_token());
                }
                lex_next(src, buf, pos, depth, &mut trees)?;
            }
        }

        fn lex_next(
            src: &str,
            buf: &[u8],
            pos: &mut usize,
            depth: usize,
            trees: &mut Vec<TokenTree>,
        ) -> core::result::Result<(), LexError> {
            let b = buf[*pos];
            if b == b'(' || b == b'[' || b == b'{' {
                let delimiter = if b == b'(' {
                    Delimiter::Parenthesis
                } else if b == b'[' {
                    Delimiter::Bracket
                } else {
                    Delimiter::Brace
                };
                *pos += 1;
                let inner = lex_until(src, buf, pos, true, depth + 1)?;
                if *pos >= buf.len() { return Err(bad_token()); }
                let c = buf[*pos];
                let matched = if b == b'(' {
                    c == b')'
                } else if b == b'[' {
                    c == b']'
                } else {
                    c == b'}'
                };
                if !matched { return Err(bad_token()); }
                *pos += 1;
                let span = Span::call_site();
                let group = Group {
                    delimiter: delimiter,
                    stream: TokenStream { trees: inner },
                    span: span,
                    span_open: span,
                    span_close: span,
                };
                trees.push(TokenTree::Group(group));
                return Ok(());
            }
            if b == b'"' {
let end = scan_quoted(buf, *pos)?;
trees.push(TokenTree::Literal(Literal::spelled(String::from(&src[*pos..end]))));
*pos = end;
return Ok(());
}
if b == b'\'' {
match scan_char(buf, *pos) {
Some(end) => {
trees.push(TokenTree::Literal(Literal::spelled(String::from(&src[*pos..end]))));
*pos = end;
return Ok(());
}
None => {
let mut i = *pos + 1;
while i < buf.len() && ident_continue(buf[i]) { i += 1; }
if i == *pos + 1 { return Err(bad_token()); }
let name = String::from(&src[*pos + 1..i]);
*pos = i;
let tick = Punct { ch: '\'', spacing: Spacing::Joint, span: Span::call_site() };
trees.push(TokenTree::Punct(tick));
trees.push(TokenTree::Ident(Ident { text: name, span: Span::call_site() }));
return Ok(());
}
}
}
if is_digit(b) {
let start = *pos;
number_scan_end(buf, pos);
trees.push(TokenTree::Literal(Literal::spelled(String::from(&src[start..*pos]))));
return Ok(());
}
if ident_start(b) {
match prefixed_literal_end(buf, *pos) {
Ok(Some(end)) => {
trees.push(TokenTree::Literal(Literal::spelled(String::from(&src[*pos..end]))));
*pos = end;
return Ok(());
}
Ok(None) => {}
Err(e) => return Err(e),
}
let mut i = *pos;
if b == b'r' && i + 2 < buf.len() && buf[i + 1] == b'#' && ident_start(buf[i + 2]) {
i += 2;
while i < buf.len() && ident_continue(buf[i]) { i += 1; }
} else { while i < buf.len() && ident_continue(buf[i]) { i += 1; } }
let text = String::from(&src[*pos..i]);
*pos = i;
trees.push(TokenTree::Ident(Ident { text: text, span: Span::call_site() }));
return Ok(());
}
match punct_char(b) {
Some(ch) => {
let mut joint = false;
if *pos + 1 < buf.len() {
let next = buf[*pos + 1];
let starts_comment = next == b'/'
&& *pos + 2 < buf.len()
&& (buf[*pos + 2] == b'/' || buf[*pos + 2] == b'*');
match punct_char(next) {
Some(_) => { if !starts_comment { joint = true; } }
None => {}
}
}
*pos += 1;
let punct = Punct {
ch: ch,
spacing: if joint { Spacing::Joint } else { Spacing::Alone },
span: Span::call_site(),
};
trees.push(TokenTree::Punct(punct));
Ok(())
}
None => Err(bad_token()),
}
}
/// A `b`/`c`/`r` prefixed literal — a byte or C string, a byte character, or a raw
/// string with any number of hashes — ending at `end`; `None` when the text is an
/// identifier.
fn prefixed_literal_end(buf: &[u8], start: usize) -> core::result::Result<Option<usize>, LexError> {
match buf[start] {
b'r' => raw_literal_end(buf, start),
b'b' => Ok(prefixed_end(buf, start, true)),
b'c' => Ok(prefixed_end(buf, start, false)),
_ => Ok(None),
}
}
/// A raw string whose `r` is at `rpos`: `Ok(Some(end))`, or `Ok(None)` when the
/// bytes after it are not a raw string (a raw identifier, a plain identifier).
fn raw_literal_end(buf: &[u8], rpos: usize) -> core::result::Result<Option<usize>, LexError> {
let mut i = rpos + 1;
let mut hashes: usize = 0;
while i < buf.len() && buf[i] == b'#' {
hashes += 1;
i += 1;
}
if i >= buf.len() || buf[i] != b'"' { return Ok(None); }
            i += 1;
            while i < buf.len() {
                if buf[i] == b'"' {
let mut k = i + 1;
let mut seen: usize = 0;
while seen < hashes && k < buf.len() && buf[k] == b'#' {
seen += 1;
k += 1;
}
if seen == hashes { return Ok(Some(k)); }
}
i += 1;
}
Err(bad_token())
}
/// The end of a `"…"` string starting at `start`, escapes respected.
fn scan_quoted(buf: &[u8], start: usize) -> core::result::Result<usize, LexError> {
let mut i = start + 1;
while i < buf.len() {
let b = buf[i];
if b == b'\\' {
i += 2;
} else if b == b'"' {
                    return Ok(i + 1);
                } else { i += 1; }
            }
            Err(bad_token())
        }

        /// The end of a `'…'` char literal starting at `start`, or `None` when the
        /// apostrophe begins a lifetime instead.
        fn scan_char(buf: &[u8], start: usize) -> Option<usize> {
            let mut i = start + 1;
            if i >= buf.len() { return None; }
            if buf[i] == b'\\' {
                i += 1;
                if i >= buf.len() { return None; }
                if buf[i] == b'u' {
                    i += 1;
                    if i < buf.len() && buf[i] == b'{' {
                        while i < buf.len() && buf[i] != b'}' { i += 1; }
                        if i < buf.len() { i += 1; }
                    }
                } else if buf[i] == b'x' {
                    i += 1;
                    let mut seen: usize = 0;
                    while seen < 2 && i < buf.len() && (is_hex_letter(buf[i]) || is_digit(buf[i])) {
                        seen += 1;
                        i += 1;
                    }
                } else { i += 1; }
            } else {
                i += 1;
                while i < buf.len() && (buf[i] & 0xC0) == 0x80 { i += 1; }
            }
            if i < buf.len() && buf[i] == b'\'' {
                Some(i + 1)
            } else { None }
        }

        fn number_end(buf: &[u8], start: usize) -> usize {
            let mut pos = start;
            number_scan_end(buf, &mut pos);
            pos
        }

        /// A numeric token to its end: a radix prefix and its digits, a fraction, an
        /// exponent and any identifier-shaped suffix are one token.
        fn number_scan_end(buf: &[u8], pos: &mut usize) {
            let mut i = *pos;
            if buf[i] == b'0' && i + 1 < buf.len() {
                let n1 = buf[i + 1];
                if n1 == b'x' || n1 == b'X' || n1 == b'o' || n1 == b'b' {
                    i += 2;
                    while i < buf.len() && (is_digit(buf[i]) || is_hex_letter(buf[i]) || buf[i] == b'_') { i += 1; }
                    while i < buf.len() && ident_continue(buf[i]) { i += 1; }
                    *pos = i;
                    return;
                }
            }
            while i < buf.len() && (is_digit(buf[i]) || buf[i] == b'_') { i += 1; }
            if i < buf.len() && buf[i] == b'.' && !(i + 1 < buf.len() && buf[i + 1] == b'.') {
                i += 1;
                while i < buf.len() && (is_digit(buf[i]) || buf[i] == b'_') { i += 1; }
            }
            if i < buf.len() && (buf[i] == b'e' || buf[i] == b'E') {
                let mut j = i + 1;
                if j < buf.len() && (buf[j] == b'+' || buf[j] == b'-') { j += 1; }
                if j < buf.len() && is_digit(buf[j]) {
                    i = j;
                    while i < buf.len() && (is_digit(buf[i]) || buf[i] == b'_') { i += 1; }
                }
            }
            while i < buf.len() && ident_continue(buf[i]) { i += 1; }
            *pos = i;
        }
    }
"##;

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
pub const PROC_MACRO_CRATE: &str = r#"pub mod __busty_proc_macro_crate {
use core::fmt;
/// Every member below that rustc answers from the bridge aborts here the
/// same way, with rustc's own message: a program can only reach one from a
/// crate that is not a procedural macro, and that is the case rustc panics
/// in too. Nothing is fabricated, because a fabricated `TokenStream` would
/// be a wrong value in a program that compiled, and a panic is what rustc
/// does with the same program.
fn outside_a_procedural_macro<T>() -> T {
panic!("procedural macro API is used outside of a procedural macro")
}
/// `proc_macro::is_available`: whether the procedural macro API can be used
/// *here*. A `bustc` compilation unit is never a running expansion, so this
/// is `false`, and it is the value `proc-macro2` gates its whole wrapper on.
pub fn is_available() -> bool {
false
}
/// `proc_macro::Delimiter`.
#[derive(Clone, Copy)]
pub enum Delimiter {
Parenthesis,
Brace,
Bracket,
None,
}
/// `proc_macro::Spacing`: whether a punctuation character is glued to the
/// character after it, which is the whole of what a joint punct means.
#[derive(Clone, Copy)]
pub enum Spacing {
Alone,
Joint,
}
/// `proc_macro::TokenStream`: an empty stream, and the only stream a program
/// can hold — every producer of a non-empty one crosses the bridge.
pub struct TokenStream {
_private: u8,
}
impl TokenStream {
pub fn new() -> TokenStream {
TokenStream { _private: 0 }
}
pub fn is_empty(&self) -> bool {
true
}
/// rustc's `TokenStream::from_str_checked`: parse, reporting a lex error
/// rather than panicking on bad input. Outside a procedural macro rustc
/// does not get that far, and neither does this.
pub fn from_str_checked(src: &str) -> core::result::Result<TokenStream, LexError> {
let _ = src;
outside_a_procedural_macro()
}
pub fn from_str_unchecked(src: &str) -> TokenStream {
let _ = src;
outside_a_procedural_macro()
}
}
/// rustc's `Extend<TokenTree> for TokenStream` and `Extend<TokenStream> for
/// TokenStream`, the appends `quote` leans on; appending to a stream outside a
/// procedural macro is the same panic every producer of one is.
impl core::iter::Extend<TokenTree> for TokenStream {
fn extend<I: IntoIterator<Item = TokenTree>>(&mut self, trees: I) {
let _ = trees;
outside_a_procedural_macro()
}
}
impl core::iter::Extend<TokenStream> for TokenStream {
fn extend<I: IntoIterator<Item = TokenStream>>(&mut self, streams: I) {
let _ = streams;
outside_a_procedural_macro()
}
}
impl Clone for TokenStream {
fn clone(&self) -> TokenStream {
TokenStream { _private: self._private }
}
}
/// `impl From<TokenTree> for TokenStream`: rustc has it, and `proc-macro2`'s
/// `wrapper` builds a stream out of one tree through it. Without the impl the
/// call was ambiguous over the crate's own two `From<..> for TokenStream` impls,
/// which is a different answer from rustc's.
impl From<TokenTree> for TokenStream {
fn from(tree: TokenTree) -> TokenStream {
let _ = tree;
outside_a_procedural_macro()
}
}
impl Default for TokenStream {
fn default() -> TokenStream {
TokenStream::new()
}
}
/// An empty stream prints as nothing, which is rustc's answer for it.
impl fmt::Display for TokenStream {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str("")
}
}
/// rustc's `Debug` for a stream is its name and its trees in brackets, and an
/// empty stream has none: `TokenStream []`.
impl fmt::Debug for TokenStream {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str("TokenStream []")
}
}
/// `impl FromStr for TokenStream`: rustc has it on stable, so a bound that
/// asks for it — `proc-macro2`'s `trait FromStr2: FromStr<Err = LexError>`
/// — is provable here. Calling it goes through `from_str_checked`, which
/// outside a procedural macro is the same panic rustc's own bridge gives:
/// compiling and panicking, never a fabricated stream.
impl core::str::FromStr for TokenStream {
type Err = LexError;
fn from_str(src: &str) -> core::result::Result<TokenStream, LexError> {
TokenStream::from_str_checked(src)
}
}
#[derive(Clone)]
pub enum TokenTree {
Group(Group),
Ident(Ident),
Punct(Punct),
Literal(Literal),
}
impl TokenTree {
pub fn span(&self) -> Span {
match self {
TokenTree::Group(_) => outside_a_procedural_macro(),
TokenTree::Ident(_) => outside_a_procedural_macro(),
TokenTree::Punct(_) => outside_a_procedural_macro(),
TokenTree::Literal(_) => outside_a_procedural_macro(),
}
}
}
pub struct Group {
_private: u8,
}
impl Group {
pub fn new(delimiter: Delimiter, stream: TokenStream) -> Group {
let _ = delimiter;
let _ = stream;
outside_a_procedural_macro()
}
pub fn delimiter(&self) -> Delimiter {
outside_a_procedural_macro()
}
pub fn stream(&self) -> TokenStream {
outside_a_procedural_macro()
}
pub fn span(&self) -> Span {
outside_a_procedural_macro()
}
pub fn span_open(&self) -> Span {
outside_a_procedural_macro()
}
pub fn span_close(&self) -> Span {
outside_a_procedural_macro()
}
pub fn set_span(&mut self, span: Span) {
let _ = span;
outside_a_procedural_macro::<u8>();
}
}
pub struct Ident {
_private: u8,
}
impl Ident {
pub fn new(string: &str, span: Span) -> Ident {
let _ = string;
let _ = span;
outside_a_procedural_macro()
}
pub fn new_raw(string: &str, span: Span) -> Ident {
let _ = string;
let _ = span;
outside_a_procedural_macro()
}
pub fn span(&self) -> Span {
outside_a_procedural_macro()
}
pub fn set_span(&mut self, span: Span) {
let _ = span;
outside_a_procedural_macro::<u8>();
}
}
pub struct Punct {
_private: u8,
}
impl Punct {
pub fn new(ch: char, spacing: Spacing) -> Punct {
let _ = ch;
let _ = spacing;
outside_a_procedural_macro()
}
pub fn as_char(&self) -> char {
outside_a_procedural_macro()
}
pub fn spacing(&self) -> Spacing {
outside_a_procedural_macro()
}
pub fn span(&self) -> Span {
outside_a_procedural_macro()
}
pub fn set_span(&mut self, span: Span) {
let _ = span;
outside_a_procedural_macro::<u8>();
}
}
pub struct Literal {
_private: u8,
}
impl Literal {
pub fn from_str_checked(repr: &str) -> core::result::Result<Literal, LexError> {
let _ = repr;
outside_a_procedural_macro()
}
pub unsafe fn from_str_unchecked(repr: &str) -> Literal {
let _ = repr;
outside_a_procedural_macro()
}
pub fn string(string: &str) -> Literal {
let _ = string;
outside_a_procedural_macro()
}
pub fn character(ch: char) -> Literal {
let _ = ch;
outside_a_procedural_macro()
}
pub fn byte_character(byte: u8) -> Literal {
let _ = byte;
outside_a_procedural_macro()
}
pub fn byte_string(bytes: &[u8]) -> Literal {
let _ = bytes;
outside_a_procedural_macro()
}
pub fn c_string(string: &core::ffi::CStr) -> Literal {
let _ = string;
outside_a_procedural_macro()
}
pub fn f32_unsuffixed(f: f32) -> Literal {
let _ = f;
outside_a_procedural_macro()
}
pub fn f64_unsuffixed(f: f64) -> Literal {
let _ = f;
outside_a_procedural_macro()
}
pub fn u8_suffixed(n: u8) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn u16_suffixed(n: u16) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn u32_suffixed(n: u32) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn u64_suffixed(n: u64) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn u128_suffixed(n: u128) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn usize_suffixed(n: usize) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn i8_suffixed(n: i8) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn i16_suffixed(n: i16) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn i32_suffixed(n: i32) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn i64_suffixed(n: i64) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn i128_suffixed(n: i128) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn isize_suffixed(n: isize) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn f32_suffixed(f: f32) -> Literal { let _ = f; outside_a_procedural_macro() }
pub fn f64_suffixed(f: f64) -> Literal { let _ = f; outside_a_procedural_macro() }
pub fn u8_unsuffixed(n: u8) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn u16_unsuffixed(n: u16) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn u32_unsuffixed(n: u32) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn u64_unsuffixed(n: u64) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn u128_unsuffixed(n: u128) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn usize_unsuffixed(n: usize) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn i8_unsuffixed(n: i8) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn i16_unsuffixed(n: i16) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn i32_unsuffixed(n: i32) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn i64_unsuffixed(n: i64) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn i128_unsuffixed(n: i128) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn isize_unsuffixed(n: isize) -> Literal { let _ = n; outside_a_procedural_macro() }
pub fn span(&self) -> Span {
outside_a_procedural_macro()
}
pub fn set_span(&mut self, span: Span) {
let _ = span;
outside_a_procedural_macro::<u8>();
}
}
/// `impl FromStr for Literal`, for the same reason as the stream's: rustc
/// has it and `proc-macro2`'s `FromStr2` bound requires it. Reaching the
/// parse outside a procedural macro is the panic every bridge member gives.
impl core::str::FromStr for Literal {
type Err = LexError;
fn from_str(repr: &str) -> core::result::Result<Literal, LexError> {
Literal::from_str_checked(repr)
}
}
/// `proc_macro::Span`: an opaque token, and `Copy` so the spans of a stream
/// can travel with the tokens they belong to.
#[derive(Clone, Copy)]
pub struct Span {
_private: u8,
}
impl Span {
pub fn call_site() -> Span {
outside_a_procedural_macro()
}
pub fn mixed_site() -> Span {
outside_a_procedural_macro()
}
pub fn resolved_at(&self, other: Span) -> Span {
let _ = other;
outside_a_procedural_macro()
}
pub fn located_at(&self, other: Span) -> Span {
let _ = other;
outside_a_procedural_macro()
}
pub fn join(&self, other: Span) -> core::option::Option<Span> {
let _ = other;
outside_a_procedural_macro()
}
/// rustc's `Span::source_text`, stable since 1.66, which `proc-macro2` reads
/// behind `#[cfg(not(no_source_text))]` on every toolchain new enough to have
/// it. Outside a procedural macro there is no source to look at, and rustc's
/// bridge does not get there either.
pub fn source_text(&self) -> core::option::Option<String> {
outside_a_procedural_macro()
}
}
/// rustc's four token types are all `Clone`, and a program copies them out of
/// the trees it matches on. A placeholder clones to itself.
impl Clone for Group {
fn clone(&self) -> Group {
Group { _private: self._private }
}
}
impl Clone for Ident {
fn clone(&self) -> Ident {
Ident { _private: self._private }
}
}
impl Clone for Punct {
fn clone(&self) -> Punct {
Punct { _private: self._private }
}
}
impl Clone for Literal {
fn clone(&self) -> Literal {
Literal { _private: self._private }
}
}
/// rustc's `Debug` for the four token types writes their contents, and these
/// values have none: the surface's `LexError` names itself for the same reason,
/// and a program that formats one of these outside a procedural macro is
/// formatting a placeholder.
impl fmt::Debug for Group {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str("Group")
}
}
impl fmt::Debug for Ident {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str("Ident")
}
}
impl fmt::Debug for Punct {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str("Punct")
}
}
impl fmt::Debug for Literal {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str("Literal")
}
}
/// rustc's `Display` for the four token types: the tokens themselves. This
/// surface's tokens are placeholders with no text — the only stream a program
/// outside a procedural macro can hold is the empty one — so each prints
/// nothing, which is what an empty stream prints.
impl fmt::Display for Group {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str("")
}
}
impl fmt::Display for Ident {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str("")
}
}
impl fmt::Display for Punct {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str("")
}
}
impl fmt::Display for Literal {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str("")
}
}
/// rustc's `Debug for Span` prints the byte range it covers, and this build's
/// spans carry none: every value this surface hands out is the placeholder, so
/// the range is the empty one. `proc-macro2`'s `Span` Debug formats the
/// compiler arm through this bound, and the arm's value can only come from the
/// bridge, which this surface does not have.
impl fmt::Debug for Span {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str("bytes(0..0)")
}
}
pub struct LexError {
_private: u8,
}
impl fmt::Display for LexError {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str("bad token")
}
}
impl fmt::Debug for LexError {
fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
f.write_str("LexError")
}
}
/// `proc_macro::token_stream`: the iterator a stream walks by. Empty, like
/// the only stream a program can hold.
pub mod token_stream {
pub struct IntoIter {
_private: u8,
}
impl core::iter::Iterator for IntoIter {
type Item = super::TokenTree;
fn next(&mut self) -> core::option::Option<super::TokenTree> {
core::option::Option::None
}
}
impl IntoIter {
pub fn size_hint(&self) -> (usize, core::option::Option<usize>) {
(0, Some(0))
}
/// The only iterator this build makes: the walk of an empty stream.
/// `pub(crate)` so the `IntoIterator` below can build it without the
/// representation becoming part of the surface — rustc's own
/// `IntoIter` cannot be constructed by a program either.
pub(crate) fn empty() -> IntoIter {
IntoIter { _private: 0 }
}
}
/// rustc's core has `impl<I: Iterator> IntoIterator for I`, so an iterator is
/// its own `IntoIterator` and this walk answers by that row: a program that
/// writes `stream.into_iter()` reaches it through the blanket impl, exactly as
/// it does under rustc, where a second `impl IntoIterator for IntoIter` beside
/// the blanket one is `E0119`.
/// rustc's iterator is `Clone`, and `proc-macro2`'s `TokenTreeIter` derives
/// `Clone` over whichever stream it wraps. The empty walk clones to itself.
impl Clone for IntoIter {
fn clone(&self) -> IntoIter {
IntoIter { _private: self._private }
}
}
}
impl core::iter::IntoIterator for TokenStream {
type Item = TokenTree;
type IntoIter = token_stream::IntoIter;
fn into_iter(self) -> token_stream::IntoIter {
token_stream::IntoIter::empty()
}
}
}
"#;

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
    for (_, image) in externs.crates.iter().chain(externs.reexported.iter()) {
        collect(image, &mut modules);
    }
    let mut out: Vec<&'static str> = Vec::new();
    for module in modules {
        for (name, _) in FRAGMENTS {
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
        MetaTy::Ref { path, .. } => note(path),
        MetaTy::Slice { elem, .. } | MetaTy::Array { elem, .. } | MetaTy::Vec { elem } | MetaTy::Option { elem } => {
            meta_ty_paths(elem, note)
        }
        MetaTy::Ptr { pointee, .. } => meta_ty_paths(pointee, note),
        MetaTy::Result { ok, err } => {
            meta_ty_paths(ok, note);
            meta_ty_paths(err, note);
        }
        MetaTy::App { path, args } => {
            note(path);
            for arg in args {
                meta_ty_paths(arg, note);
            }
        }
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
    let assoc_paths: [(&'static str, &'static str); 8] = [
        ("String", "new"),
        ("String", "as_str"),
        ("String", "into_boxed_str"),
        ("Vec", "new"),
        ("Vec", "as_slice"),
        ("OsString", "as_os_str"),
        ("OsString", "into_boxed_os_str"),
        ("PathBuf", "into_boxed_path"),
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
            busty_resolve::Externs { crates: vec![("dep".to_owned(), index)], reexported: Vec::new(), body_files: Default::default() }
        };
        let nothing = busty_resolve::Externs { crates: Vec::new(), reexported: Vec::new(), body_files: Default::default() };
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
        let (_, num) = FRAGMENTS.iter().find(|(name, _)| *name == "num").expect("the `std::num` fragment");
        let bound: Vec<&str> = num
            .lines()
            .map(str::trim_start)
            .filter(|line| line.starts_with("pub use crate::core::num::{"))
            .flat_map(re_exported_names)
            .collect();
        assert!(bound.contains(&"Wrapping"), "the re-export line was not read at all: {bound:?}");

        let widths: Vec<&str> = crate::pipeline::CORE_NUM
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
        let keys = declared_row_names(crate::pipeline::CORE_SCALAR_ROWS);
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
            assert!(FRAGMENTS.iter().any(|(fragment, _)| *fragment == name), "`{name}` names no fragment");
        }
        for (name, _) in FRAGMENTS {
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
            let body = FRAGMENTS.iter().find(|(fragment, _)| *fragment == name).expect("checked above").1;
            // `text` is the one fragment whose demand name is not its module's: `str` is
            // a word every crate writes, so the flag is `text` while `omitted` records the
            // module the text declares, which is the resolver's question.
            let want = if name == "text" { "str" } else { name };
            assert_eq!(declared_modules(body).first().copied(), Some(want), "the `{name}` fragment's first module");
        }
    }
}


