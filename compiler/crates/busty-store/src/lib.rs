//! The flat store: the arenas the whole design is priced in.
//!
//! Every row here is one the budget table names, and the byte basis is the one
//! `experiments/flat-store` measured: capacity, not live length, because a
//! resident page counts toward a process peak whether its contents are live or
//! not. At 1,000,000 lines the measured reservation is 84.09 MB — HIR 52.18 MB
//! at 16 B per node, bodies 9.13 MB at 87.3 B per body, def index 14.00 MB,
//! strings 5.31 MB, types 3.41 MB, files 0.07 MB — and the authoritative rows
//! live in `harness/tests/fixtures/claims/real-source.json`.

use busty_span::{BytePos, FileId, Footprint, Span};

/// One list defines the kinds and [`BuiltinKind::ALL`] together.
///
/// `ALL` exists so a test can ask every kind its business instead of walking a
/// second hand-kept list: the two leaks this was written after — a `Mutex` and a
/// `OnceLock`, each owning a block no release reclaimed — were both invisible for
/// exactly as long as nothing enumerated the kinds. A variant added here is in
/// `ALL` by construction, and the exhaustive matches built on `BuiltinKind`
/// (`owns_storage` here, the release register in `busty-codegen`) then refuse to
/// compile until its author says what its storage does.
macro_rules! builtin_kinds {
    ($($(#[$meta:meta])* $variant:ident,)*) => {
        /// What a standard library type is, for the phases that have to treat one
        /// as more than a struct: a dereference to look through, an allocation to
        /// release.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum BuiltinKind {
            $($(#[$meta])* $variant,)*
        }

        impl BuiltinKind {
            /// Every kind, in declaration order.
            pub const ALL: &'static [BuiltinKind] = &[$(BuiltinKind::$variant),*];
        }
    };
}

builtin_kinds! {
    Ordering,
    Arc,
    /// `std::rc::Rc`: one allocation, a strong count and a weak count, and the
    /// value past both of them is at the block's own address.
    Rc,
    /// `std::rc::Weak`: a handle counted in the weak count, with no value of its
    /// own, and a null block for `Weak::new`.
    Weak,
    /// `std::sync::Mutex`: one block holding the value, at the address the
    /// handle names.
    Mutex,
    /// The guard a `Mutex` hands out: one pointer to the value inside the lock's
    /// block and one to the lock's own word, and no storage of its own to give back.
    MutexGuard,
    /// `std::sync::RwLock`: one block holding the value, beside a word that says
    /// whether a reader or a writer holds it — the top bit a writer's, the bits
    /// below it a count of readers.
    RwLock,
    /// The guard `RwLock::read` hands out: the same two words, and its release is
    /// one reader's count given back.
    RwLockReadGuard,
    /// The guard `RwLock::write` hands out, whose release clears the whole word.
    RwLockWriteGuard,
    /// The shared borrow of a `RefCell` (`Ref`): the count it raised and the place
    /// it reads. Nothing of its own to free; its release takes one off the cell's
    /// count, and the backend emits that rather than a `Drop` body — a value's glue
    /// names a drop symbol it cannot reach from a call site.
    RefGuard,
    /// The mutable borrow of a `RefCell` (`RefMut`): its release clears the count.
    RefMutGuard,
    /// `std::sync::OnceLock`: one block holding the value, null until `set`.
    OnceLock,
    PoisonError,
    Result,
    Option,
    /// `std::collections::HashMap`: a table a runtime owns, reached through the
    /// compiler's own methods rather than through a declared surface.
    HashMap,
    /// `std::collections::HashMap`'s `Entry`: one probe's answer, held by a
    /// program between `entry` and `or_insert`.
    MapEntry,
    /// `std::collections::BTreeMap`: a sorted table a runtime owns, reached
    /// through the compiler's own methods as `HashMap` is.
    BTreeMap,
    /// `std::collections::BTreeSet`: the same sorted table with no value
    /// column, so its iteration order is its key order by construction.
    BTreeSet,
    /// `std::collections::HashSet`: `HashMap`'s table at value width 0 — the
    /// same open-addressing runtime and the same FNV-1a hash, so a set's order
    /// is its table's layout and not a contract. The kind exists because a set
    /// owns its table and, for a `String` element, each element's buffer.
    HashSet,
    /// `std::collections::LinkedList`: the list is a value of three words — the
    /// head node, the tail node and the length — and every node past it is a
    /// separate allocation the std runtime makes. The value owns those nodes,
    /// which is why the kind exists: the end of a binding's scope is where they go.
    LinkedList,
    /// `std::collections::VecDeque`: a ring a runtime owns, reached through the
    /// compiler's own methods as `BTreeMap` is. Order — front to back — is the
    /// whole contract, so the ring's wrap is the runtime's business and this
    /// build's business is that every method reads it in logical order.
    VecDeque,
    /// `core::mem::ManuallyDrop`: a `T` whose end of scope releases nothing. The
    /// kind exists for the one question a field's own type cannot answer — a
    /// `ManuallyDrop<String>` holds a `String` field yet frees no buffer, so the
    /// layout walk has to be stopped by the *wrapper* and not by its layout.
    ManuallyDrop,
}

impl BuiltinKind {
    /// Whether this kind's own constructor allocates storage the drop glue has to
    /// give back, over and above whatever its *fields* own.
    ///
    /// The distinction is the whole of the defect this answers: a `Result` or an
    /// `Option` can own a `String` payload, but that payload is a field the layout
    /// walk already releases, so the kind adds no allocation of its own. A `Mutex`
    /// declared one pointer field and owned a block, and nothing said so.
    ///
    /// Exhaustive on purpose: a new kind does not compile until its author answers,
    /// and the answer is checked against `busty-codegen`'s release register by a
    /// test that names any kind the two disagree about.
    pub const fn owns_storage(self) -> bool {
        match self {
            BuiltinKind::Arc
            | BuiltinKind::Rc
            | BuiltinKind::Weak
            | BuiltinKind::Mutex
            | BuiltinKind::RwLock
            | BuiltinKind::OnceLock
            | BuiltinKind::HashMap
            | BuiltinKind::BTreeMap
            | BuiltinKind::BTreeSet
            | BuiltinKind::HashSet
            | BuiltinKind::LinkedList
            | BuiltinKind::VecDeque => true,
            BuiltinKind::Ordering
            | BuiltinKind::MutexGuard
            | BuiltinKind::RwLockReadGuard
            | BuiltinKind::RwLockWriteGuard
            | BuiltinKind::PoisonError
            | BuiltinKind::Result
            | BuiltinKind::Option
            | BuiltinKind::MapEntry
            | BuiltinKind::ManuallyDrop => false,
            // A guard's fields are a reference and a pointer — nothing a layout walk
            // sees — but the end of its binding has work to do: it gives the cell's
            // borrow count back. `owns_storage` is also this build's "a layout walk
            // would call it inert" question, which is exactly the guard's shape.
            BuiltinKind::RefGuard | BuiltinKind::RefMutGuard => true,
        }
    }

    /// Whether the end of this kind's binding has a promise to keep that is not an
    /// allocation: a lock guard gives its lock's word back. `owns_storage` answers
    /// for the block a kind allocated; this answers for the exclusion a guard took,
    /// and the two are separate promises that land in one release register — which
    /// is why the register's own test asks both, and a kind that says yes here and
    /// answers `Nothing` there is a build failure in `busty-codegen`.
    pub const fn releases_lock(self) -> bool {
        matches!(
            self,
            BuiltinKind::MutexGuard | BuiltinKind::RwLockReadGuard | BuiltinKind::RwLockWriteGuard
        )
    }
}

/// One standard library type, template or instantiation. An instance carries the
/// arguments it was built with, because `Arc<Point>` is a different value from
/// `Arc<i64>` and codegen has to know which one it is looking at.
#[derive(Clone, Debug)]
pub struct BuiltinAdt {
    pub def: DefId,
    pub kind: BuiltinKind,
    pub args: Vec<Ty>,
}

pub type DefId = u32;
pub type HirId = u32;
pub type BodyId = u32;
pub type TyId = u32;
pub type StrId = u32;
pub type ImplId = u32;

/// One HIR node, 16 B.
///
/// `{kind u8, span {file u16, lo u32, width u16}, def u32}` is 13 bytes and 16 by
/// alignment; the pack that took the row from 20 B to 16 B is worth −22.71 MB at
/// 1M lines (the Busting Bro drive's `reports/m7-c1.md`, merged as `3085ce4`). The assertion below is the
/// budget row, in the type system.
#[derive(Clone, Copy, Debug)]
pub struct HirNode {
    pub kind: u8,
    pub span: Span,
    pub def: DefId,
}

const _: () = assert!(std::mem::size_of::<HirNode>() == 16, "the HIR row is budgeted at 16 B/node");

#[derive(Clone, Debug, Default)]
pub struct DefRow {
    pub span_lo: BytePos,
    pub file: FileId,
    pub name: StrId,
    pub kind: u8,
    /// A function's signature bits, [`def_sig`]: three flags in the row's eighth
    /// byte, which is padding otherwise.
    pub sig: u8,
    pub parent: DefId,
}



const _: () = assert!(std::mem::size_of::<DefRow>() == 16, "the def index row is 16 B/def");
const _: () = assert!(std::mem::size_of::<BodyData>() == 16, "a body row grew: the 87.3 B/body budget is the prototype's whole-body row");

/// The signature facts a def row carries for a function. One byte holds them all.
/// `PARAMS` is a fact any function may have; the other bits are constructs this
/// compiler refuses by name rather than drops, because an `#[cfg]` the front end
/// discarded would decide which items exist and an `unsafe`/`extern`/`const`/
/// `async` it discarded would change what a call means. Generics stay refused:
/// this build monomorphises nothing.
pub mod def_sig {
    pub const PARAMS: u8 = 1;
    pub const GENERICS: u8 = 2;
    pub const RET: u8 = 4;
    pub const ATTRS: u8 = 8;
    pub const UNSAFE: u8 = 16;
    pub const ABI: u8 = 32;
    pub const CONST: u8 = 64;
    pub const ASYNC: u8 = 128;
}

/// The `kind` byte of a HIR row. A row's `def` field carries the id the kind
/// names: the owning def for an item, the `StrId` of a statement's text.
pub mod hir_kind {
    pub const FN_ITEM: u8 = 1;
    pub const STRUCT_ITEM: u8 = 2;
    pub const OTHER_ITEM: u8 = 3;
    /// An expanded `println!`: `def` is the `StrId` of its format string (the text
    /// with `{}` placeholders, before each argument's specifier is chosen).
    pub const PRINTLN_STMT: u8 = 4;
    /// A statement or item this compiler does not lower yet: `def` is the `StrId`
    /// of what it is (`"let binding"`), so the refusal can name it.
    pub const UNSUPPORTED: u8 = 5;
    /// A `let` binding: `def` is the `StrId` of the name it introduces.
    pub const LET_STMT: u8 = 6;
    /// Any other statement: `def` is `0`. Its shape lives in the body's own
    /// statement table, which is per item and dropped with the body.
    pub const STMT: u8 = 7;
}

/// The `kind` byte of a def row.
pub mod def_kind {
    pub const FN: u8 = 1;
    pub const STRUCT: u8 = 2;
    pub const OTHER: u8 = 3;
    pub const ENUM: u8 = 4;
    /// An `impl` block. Its *method* defs are `FN` rows, like a free function.
    pub const IMPL: u8 = 5;
    /// A method or an associated function: a `FN` in every respect, but it is
    /// reached through its self type rather than by an unqualified name.
    pub const METHOD: u8 = 6;
    /// A `mod` item: one row for the module itself, whose items are rows of their
    /// own with this module as the tree they hang in.
    pub const MOD: u8 = 7;
    /// A `trait` declaration: a type-namespace name, so a `use` can import it.
    pub const TRAIT: u8 = 8;
    /// A module-level `const` or `static`: a value with a declared type whose
    /// initialiser is expanded where it is read.
    pub const CONST: u8 = 9;
    /// A `type` alias: a name in the type namespace that stands for another
    /// type, possibly generic (`type Pair<T> = (T, T);`). A use site substitutes
    /// its arguments into the right-hand side.
    pub const ALIAS: u8 = 10;
    /// A `union` item: a type with named fields that all start at offset 0. Its
    /// fields are registered like a struct's, so the kind is what tells the
    /// layout and the access rules which of the two shapes they are reading.
    pub const UNION: u8 = 11;
}

/// A standard-library routine this build declares but does not compile: its
/// body is a stub, and a call to it is lowered to the kernel call it names.
///
/// The surface lives in the synthesised `std` prelude (see
/// `compiler/crates/busty-driver/src/prelude.rs`), so a program spells
/// `std::fs::read_dir` exactly as rustc's does; the id here is what tells the
/// backend which of the operations below a def is. The numbering is part of the
/// stored state a body's MIR carries, so a variant is appended, never reordered.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Intrinsic {
    /// `fs::metadata(path) -> Result<Metadata, Error>` — one `stat`.
    FsMetadata,
    /// `fs::create_dir_all(path) -> Result<(), Error>`.
    FsCreateDirAll,
    /// `fs::remove_file(path) -> Result<(), Error>` — one `unlink`.
    FsRemoveFile,
    /// `fs::write(path, contents) -> Result<(), Error>` — an open, the writes, a close.
    FsWrite,
    /// `fs::read_dir(path) -> Result<ReadDir, Error>` — one `opendir`.
    FsReadDir,
    /// `File::open(path) -> Result<File, Error>` — `O_RDONLY`.
    FileOpen,
    /// `File::create(path) -> Result<File, Error>` — `O_WRONLY|O_CREAT|O_TRUNC`.
    FileCreate,
    /// `File::read(&mut self, buf) -> Result<usize, Error>`.
    FileRead,
    /// `File::write(&mut self, buf) -> Result<usize, Error>`.
    FileWrite,
    /// `File::seek(&mut self, from) -> Result<u64, Error>` — one `lseek`.
    FileSeek,
    /// `Metadata::len(&self) -> u64`.
    MetadataLen,
    /// `Metadata::is_file(&self) -> bool`.
    MetadataIsFile,
    /// `Metadata::is_dir(&self) -> bool`.
    MetadataIsDir,
    /// `DirEntry::file_name(&self) -> &str`.
    DirEntryFileName,
    /// The `for` loop's own step: one `readdir`, wrapped as `Option<Result<DirEntry, Error>>`.
    ReadDirNext,
    /// `str::from_utf8(bytes) -> Result<&str, Utf8Error>`: `0` for text, and
    /// otherwise the error's own word, `((valid_up_to + 1) << 3) | error_len`.
    StrFromUtf8,
    /// The kind of the last failed kernel call, from `errno`: the code an
    /// `io::Error` carries.
    OsErrorKind,
    /// `io::Error::kind(&self) -> ErrorKind`: the kind code as the enum's tag.
    ErrorKindOf,
    /// `io::Utf8Error::valid_up_to(&self) -> usize`: the offset unpacked from
    /// the check's word.
    Utf8ValidUpTo,

    // The `core::fmt` floor's leaves, appended after the kernel surface so no
    // existing id moves. `core::fmt` is source except for these: they are what
    // touches memory or a file descriptor.
    /// `Formatter::raw_open(kind) -> i64`: allocate a sink of kind 1 (stdout),
    /// 2 (stderr) or 0 (an in-memory buffer).
    Open,
    /// `Formatter::raw_take(self) -> i64`: the sink's buffer, as a `String`'s handle.
    Take,
    /// `Formatter::append(&mut self, s: &[u8])`: append the bytes to the sink.
    Append,
    /// `Formatter::flush(&mut self)`: write a stdout/stderr sink's bytes out.
    Flush,
    /// `Formatter::write_str`: the same append, with rustc's name.
    WriteStr,
    /// `Formatter::write_int(&mut self, v: i64)`: the decimal digits of a signed
    /// integer.
    WriteInt,
    /// `Formatter::write_uint(&mut self, v: u64)`: the decimal digits of an
    /// unsigned integer.
    WriteUint,
    /// `Formatter::write_bool(&mut self, v: bool)`: `true` or `false`.
    WriteBool,
    /// `Formatter::write_str_debug(&mut self, s: &[u8])`: a quoted, escaped `str`.
    WriteStrDebug,
    /// `Formatter`-internal: append a `String`'s bytes to the formatter. Not a
    /// prelude method; the `{}` dispatch selects it for a `String` argument.
    WriteString,
    /// `Formatter`-internal: append a `String` as `{:?}` writes it — quoted, with
    /// the same escapes as a `&str`. `{}` and `{:?}` reach the same value through
    /// two different leaves, and dropping the flag here printed a `String` raw
    /// where rustc quotes it.
    WriteStringDebug,
    /// `panic!`'s exit: the bytes are already flushed, and this ends the process
    /// with rustc's panic status (101).
    Exit,
    /// `env::var(name) -> &str`: one `getenv`, read as text. Appended so no
    /// existing id moves.
    EnvVar,
    /// `Formatter`-internal: take the sink's buffer out as this build's `String`.
    /// `format!` answers one, so the sink's three words become a `String` and the
    /// sink's own block goes back to the allocator. Appended for the same reason
    /// as `EnvVar`: an id that moves is an id whose meaning moved.
    TakeString,
    // The `HashMap` runtime's own entry points, appended for the same reason. The
    // table is C (`busty-driver/src/hashmap_runtime.c`) and these are its calls:
    // what a map slot's width is comes from the instantiation's key and value
    // types, which the backend reads off the operands.
    /// `HashMap::new()`: one block, sized for the map's key and value.
    MapNew,
    /// `m.insert(k, v)`: the option over the value it replaced.
    MapInsert,
    /// `m.get(k)`: the `Option<&V>` of the value the key holds.
    MapGet,
    /// `m.get_mut(k)`: the same, mutable.
    MapGetMut,
    /// `m.contains_key(k)`.
    MapContains,
    /// `m.remove(k)`: the option over the value it took out.
    MapRemove,
    /// `m.len()`.
    MapLen,
    /// `m.entry(k)`: the `Entry<K, V>` value — the block and the key — that
    /// `or_insert` writes through.
    MapEntry,
    /// `e.or_insert(v)`: the address of the value the entry holds, inserted first
    /// when the key was absent.
    MapOrInsert,
    /// The next full slot at or after an index, or `usize::MAX`.
    MapNext,
    /// The key's address in a slot.
    MapKeyAt,
    /// The value's address in a slot.
    MapValAt,
    /// `env::var_os(name) -> Option<&str>`: `getenv` with "not set" told apart
    /// from "set to nothing". rustc's answer holds an `OsString`; this build has
    /// no `OsString`, so the bytes are borrowed as text — the same divergence
    /// `env::var` already carries.
    EnvVarOs,
    /// `Split::next(&mut self) -> Option<&str>`: the segment up to the next
    /// separator, advancing the iterator past it.
    SplitNext,
    /// `a == b` on two `&str`s, byte for byte: what an `Option<&str>`'s `==`
    /// compares its payloads with.
    StrEq,
    /// `s.parse::<u32>()` and the rest of the integer widths: the decimal
    /// digits, or a `ParseIntError` when a byte is not one or the value does
    /// not fit the width.
    StrParseInt,
    /// `Command::new(program) -> Command`: the child's argument list, allocated.
    CommandNew,
    /// `Command::arg(&mut self, arg) -> &mut Command`: one more word.
    CommandArg,
    /// `Command::args(&mut self, args) -> &mut Command`: a slice of words.
    CommandArgs,
    /// `Command::env(&mut self, key, value) -> &mut Command`: one more pair.
    CommandEnv,
    /// `Command::output(&mut self) -> Result<Output, Error>`: two pipes, a
    /// `fork`, an `execvp` in the child, and both streams read to the end
    /// before the child is reaped.
    CommandOutput,
    /// `ExitStatus::code(&self) -> Option<i32>`: the code a child exited with,
    /// or nothing at all when a signal ended it.
    ExitStatusCode,
    /// `ExitStatus::success(&self) -> bool`: whether `code` is `Some(0)`.
    ExitStatusSuccess,
    /// `Path::exists(&self) -> bool`: whether `stat` finds anything there.
    PathExists,
    /// `Path::is_dir(&self) -> bool`: `stat`'s `S_IFDIR` bit.
    PathIsDir,
    /// `Path::is_file(&self) -> bool`: `stat`'s `S_IFREG` bit.
    PathIsFile,
    /// `Command::stdin(Stdio) -> &mut Command`: one stream's redirection, recorded
    /// in the child's description as the mode `Stdio` names. The three are one
    /// intrinsic each because the stream is the *method*, and a callee here is an
    /// intrinsic id with no name attached.
    CommandStdin,
    CommandStdout,
    CommandStderr,
    /// `Command::status(&mut self) -> Result<ExitStatus, Error>`: `fork`, redirect
    /// each stream as the description says, `execvp`, and `waitpid` — without
    /// reading a stream, which is what tells it apart from `output`.
    CommandStatus,
    /// `Command::env_remove(&mut self, key) -> &mut Command`: a variable the child
    /// must not inherit.
    CommandEnvRemove,
    /// `process::exit(code)`: flush this process's own streams and end it with
    /// the caller's status, which is not a panic's.
    ProcessExit,
    /// `Formatter`-internal: flush a one-shot sink and release it — its bytes go
    /// out, then its buffer and the sink itself go back to the allocator. The
    /// print macros open a sink per call, so without this every `println!` leaks
    /// one 32-byte block (and whatever its buffer grew to). It sits last so that
    /// no existing variant's discriminant moves.
    Close,
    /// `alloc::alloc::alloc`'s leaf: one `malloc` of the requested byte count. A
    /// container that manages its own representation is written against this and
    /// `RawDealloc`, and the corpus pins that the two balance.
    RawAlloc,
    /// `alloc::alloc::dealloc`'s leaf: one `free` of the pointer.
    RawDealloc,
    /// `alloc::alloc::handle_alloc_error`'s leaf: end the process with the status
    /// a failed allocation leaves.
    RawAllocError,
    /// `fs::create_dir(path) -> Result<(), Error>` — one `mkdir`.
    FsCreateDir,
    /// `fs::remove_dir(path) -> Result<(), Error>` — one `rmdir`.
    FsRemoveDir,
    /// The message a C library gives an `errno`, as the text `io::Error`'s
    /// `Display` prints.
    StrError,
    /// The `errno` the last kernel call left, as the number `io::Error` carries
    /// beside its kind.
    Errno,
    /// The order two `&str`s stand in, as `-1`, `0` or `1`: the sign `memcmp`
    /// gives over the shorter of the two, and then the shorter one first. It is
    /// `memcmp`'s byte order, which is what rustc's `str` orders by, and the
    /// answer `<`, `<=`, `>` and `>=` are compared against zero.
    StrCmp,
    /// `Formatter::write_float(&mut self, v: f64)`: a float's shortest
    /// round-trip decimal, laid out as `Display` lays it. Appended after
    /// `StrCmp` so no existing id moves.
    WriteFloat,
    /// `Formatter::write_float_debug(&mut self, v: f64)`: the same digits with
    /// `Debug`'s exponent rule and trailing `.0`.
    WriteFloatDebug,
    /// `s.replace(from, to)`: the text with every occurrence replaced, built
    /// by the C runtime (`std_runtime.c`) as a fresh `String`'s three words.
    StrReplace,
    /// `AtomicUsize::fetch_sub`'s leaf: the previous value of an `atomicrmw
    /// sub` on the word.
    AtomicSubUsize,
    /// `AtomicU64::fetch_sub`'s leaf.
    AtomicSubU64,
    /// `AtomicIsize::fetch_sub`'s leaf.
    AtomicSubIsize,
    /// `AtomicI64::fetch_sub`'s leaf.
    AtomicSubI64,
    /// `BTreeMap::new`'s block, from the C runtime.
    BTreeNew,
    /// `BTreeMap::insert(k, v)`: 1 and the replaced value written out when
    /// the key was present.
    BTreeInsert,
    /// `BTreeMap::get(k)`: the value's address, or null.
    BTreeGet,
    /// `BTreeMap::contains_key(k)`.
    BTreeContains,
    /// `BTreeMap::remove(k)`: 1 and the taken value written out when present.
    BTreeRemove,
    /// `BTreeMap::len()`.
    BTreeLen,
    /// The key's address at the `i`th entry in key order, or null past the end.
    BTreeKeyAt,
    /// The value's address at the `i`th entry in key order, or null past the end.
    BTreeValAt,
    /// The checkpoint `std::panic::catch_unwind` arms: a `setjmp` over the
    /// record codegen laid out, answered 0 on the way in and non-zero when
    /// the unwind longjmps back.
    CatchSet,
    /// `Cow::Owned(String)`'s aggregate. Retired: `Cow` is an enum, so its
    /// `Owned` variant is built by the aggregate statement every enum variant
    /// uses, and nothing emits this code. The position stays because `code()` is
    /// the variant's own index — removing it would move every id after it.
    CowOwned,
    /// `str::from_utf8_unchecked(bytes) -> &str`: the same pair of words as
    /// `bytes`, with no validation — the caller has already vouched for the
    /// text. Appended last so no existing id moves.
    StrFromUtf8Unchecked,
    /// `Formatter`-internal: a raw pointer as `{:?}` writes it — `0x` and the
    /// address in lowercase hex, no leading zeros. Appended so no existing
    /// id moves.
    WritePtr,
    /// `SplitBy::next(&mut self) -> Option<&str>`: the segment up to the next
    /// char the predicate accepts, advancing the iterator past it. Appended at
    /// the end so no existing variant's discriminant moves.
    SplitPredNext,
    /// `env::args_os()`: the process's arguments as a materialised
    /// `Vec<OsString>` (this build's iterator shape, as a chain's source is).
    /// Appended so no existing variant's discriminant moves.
    ArgsOs,
    // The spec'd format leaves, `busty_fmt_*_spec` in
    // `busty-driver/src/std_runtime.c`, appended for the same reason as `EnvVar`:
    // an id that moves is an id whose meaning moved. One per leaf, because each
    // wraps a different C function, and each takes the placeholder's 48-byte
    // `busty_spec` record beside the value. What lays that record, and what calls
    // these, is the sequence that follows the parser that reads a spec.
    /// `busty_fmt_i64_spec`: an `i64` at a placeholder's flags.
    WriteIntSpec,
    /// `busty_fmt_u64_spec`: a `u64` at a placeholder's flags.
    WriteUintSpec,
    /// `busty_fmt_f32_spec`: an `f32` at a placeholder's flags, by pointer.
    WriteF32Spec,
    /// `busty_fmt_f64_spec`: an `f64` at a placeholder's flags, by pointer.
    WriteF64Spec,
    /// `busty_fmt_str_spec`: a `&str` at a placeholder's flags: a width pads it,
    /// a precision truncates it, and `{:?}` quotes and escapes it.
    WriteStrSpec,
    /// `busty_fmt_bool_spec`: a `bool` at a placeholder's flags.
    WriteBoolSpec,
    /// `Cell::get(&self) -> T` — a load through a shared reference.
    CellGet,
    /// `Cell::set(&self, value)` — a store through a shared reference, which is the
    /// one thing a source body cannot write and this backend can.
    CellSet,
    /// `busty_fmt_f32_spec` or `busty_fmt_f64_spec`, chosen by the value's own
    /// type: an `f32`/`f64` at a placeholder's flags, by pointer. One intrinsic
    /// because the format string does not name a float's width and the lowering
    /// that reads it does not either — the backend holds the operand's type, and
    /// it picks the leaf. Appended last so no existing id moves.
    WriteFloatSpec,
    /// `busty_fmt_char_spec`: a `char` at a placeholder's flags, as its UTF-8
    /// bytes through the string leaf — which is where rustc's own `Display for
    /// char` lands, so a width pads around the scalar and a precision truncates
    /// it. Appended last for the same reason as the two above.
    WriteCharSpec,
    /// `BTreeSet::insert(v)`: 1 when the value was already in the table, which
    /// the backend reads as rustc's `false`. Appended last so no existing id
    /// moves.
    BTreeSetInsert,
    /// `BTreeSet::contains(&v)`: the table's own probe, with no value column.
    BTreeSetContains,
    /// `BTreeSet::remove(&v)`: 1 when the value was there.
    BTreeSetRemove,
    /// `BTreeSet::clear()`: the table keeps its buffer and forgets its length.
    BTreeClear,
    /// `VecDeque::new`/`with_capacity`: the ring's block, from the C runtime.
    /// The element's width and the initial capacity are the compiler's
    /// arguments, since the runtime cannot read a type.
    DequeNew,
    /// `VecDeque::push_back(v)`: the element appended at the logical back.
    DequePushBack,
    /// `VecDeque::push_front(v)`: the element prepended at the logical front.
    DequePushFront,
    /// `VecDeque::pop_back()`: 1 and the element written out when there was one.
    DequePopBack,
    /// `VecDeque::pop_front()`: 1 and the element written out when there was one.
    DequePopFront,
    /// `VecDeque::clear()`: the length back to zero, the slots kept.
    DequeClear,
    /// `VecDeque::reserve(n)`: room for `n` more than the length.
    DequeReserve,
    /// `VecDeque::len()`.
    DequeLen,
    /// The element's address at the `i`th position in front-to-back order, or
    /// null past the end.
    DequeAt,
    /// `busty_fmt_char_debug`: a `char`'s quoted, escaped `Debug`, through the
    /// formatter — the shape a payload writes (`Some('a')`, `['a', '\n']`), where
    /// there is no placeholder to carry a spec record. Appended last so no
    /// existing id moves.
    WriteCharDebug,
    /// The index a bound's key would be inserted at — the first entry that is
    /// not less than the key, or, with the flag set, the first that is greater
    /// than it. `BTreeSet::range`'s two ends are this call twice on one table.
    /// Appended after `WriteCharDebug` so no existing id moves.
    BTreeBound,
    /// A bound key of a range that has finished walking: the walk moved the key
    /// in, so the call that ends it owes the key back. A no-op on a table that
    /// owns nothing. Appended last so no existing id moves.
    BTreeReleaseBound,
    /// `HashSet::new()`: `HashMap`'s runtime at value width 0, created with the
    /// element's width and hash kind and with its key ownership. Appended last
    /// so no existing id moves.
    SetNew,
    /// `s.insert(v)`: 1 when the value was new, which is the table's "was it
    /// already here" inverted. A duplicate's key is released by the runtime.
    SetInsert,
    /// `s.contains(&v)`.
    SetContains,
    /// `s.remove(&v)`: 1 when the value was there.
    SetRemove,
    /// `s.len()`.
    SetLen,
    /// `s.clear()`: the keys given back, the table's buffers kept.
    SetClear,
    /// `env::current_dir() -> Result<PathBuf, Error>`: one `getcwd` into a
    /// stack buffer, whose bytes become a `PathBuf` of its own. Appended last so
    /// no existing id moves.
    CurrentDir,
    /// `thread::spawn(f)`: the closure's environment copied onto the heap, a
    /// `pthread_create` on it, and the `JoinHandle` the two blocks make. Appended
    /// so no existing id moves.
    ThreadStart,
    /// `JoinHandle::join()`: `pthread_join`, the value the thread stored, and both
    /// blocks given back. Appended last for the same reason.
    ThreadJoin,
    /// `thread::sleep(d)`: one `nanosleep` over the `Duration`'s two fields.
    ThreadSleep,
    /// `thread::available_parallelism()`: one `sysconf(_SC_NPROCESSORS_ONLN)`.
    AvailableParallelism,
    /// `c.encode_utf8(dst) -> &mut str`: the scalar's UTF-8 bytes written at the
    /// front of the caller's buffer, and the pair of words over exactly those
    /// bytes. Lowered from the checker's own arm rather than decoded from a
    /// registered code (as `CellGet`'s and `CellSet`'s are), so `from_code`
    /// answers `None` here and an id that moves breaks nothing. Appended last so
    /// no existing id moves.
    CharEncodeUtf8,
    /// `File`'s descriptor given back: one `close`, run from the value's glue.
    /// Everything a `File` owns is the descriptor its constructor opened, so the
    /// release is a kernel call rather than a block to free — and until this
    /// existed nothing gave the descriptor back at all, so a program that opened
    /// files in a loop failed `open` with `EMFILE`. Appended last so no existing
    /// id moves.
    FileClose,
    /// `Command`'s description given back: the block `Command::new` allocated, the
    /// program's copy, and every argument and environment word appended to it. One
    /// `free` per word and two for the description's own fields, run from the
    /// value's destructor. Until this existed nothing gave any of it back, so a
    /// `Command` leaked its whole argument list — a block and a copy per word, per
    /// `Command` the program ever built. Appended after `FileClose` so neither
    /// landing moves the other's id. Appended last so no existing id moves.
    CommandDrop,
    /// `__busty_dir_close(handle)`: one `closedir` of the `DIR *` an
    /// `fs::read_dir` opened — the block `opendir` allocated goes back and the
    /// descriptor with it. `ReadDir`'s destructor is the only caller. Appended
    /// after `CommandDrop` so neither landing moves the other's id.
    ReadDirClose,
    /// `is_x86_feature_detected!("…")`'s leaf: `busty_cpu_feature(feature)` in
    /// `std_runtime.c`, one `cpuid` (and, where the answer depends on the
    /// operating system having enabled the state, one `xgetbv`) of the machine
    /// this binary *runs* on. `feature` is the id `busty_syntax` assigns the
    /// literal, and the answer is `1` or `0`, which the caller reads as a `bool`.
    /// Appended last so no existing id moves.
    CpuFeature,
    /// `core::str::__busty_escape_kind(code)`: rustc's escape decision for one
    /// scalar under `str::escape_debug`, which is `Debug for str`'s set with the
    /// single quote escaped and the grapheme-extended runs escaped only in the
    /// first position. `0` is printed as its own bytes, `1` is escaped wherever
    /// it sits and `2` only as a text's first scalar. Appended after `CpuFeature`
    /// so no existing id moves.
    EscapeKind,
    /// `core::slice::from_raw_parts(data, len) -> &[T]`: the value the two words
    /// already are — the address the pointer holds, beside the length — with no
    /// allocation, no copy and nothing to check. It is a primitive rather than a
    /// body because MIR cannot write one: a slice is built from a place here, and
    /// this is the one function whose answer has no place behind it. Appended
    /// after `EscapeKind` so no existing id moves.
    SliceFromRawParts,
    /// The key at the `i`th entry taken *out* of a table for a by-value walk: the
    /// bytes are copied to the caller's slot and a table that owns its key buffers
    /// forgets the one it just gave away. Appended after `SliceFromRawParts` so no
    /// existing id moves — `code()` is the variant's own index.
    BTreeKeyTake,
    /// The value at the `i`th entry, copied out for a by-value walk. A value here
    /// owns nothing (`ELEMENT_ROWS`), so the table keeps its bytes and the copy is
    /// the whole of what the binding takes. Appended after `BTreeKeyTake`.
    BTreeValTake,
    /// The ring's element at the `i`th logical position, loaded out for a by-value
    /// walk: the position is the runtime's own front-to-back index, and an element
    /// in the ring owns nothing, so the ring's own free overtakes no buffer.
    /// Appended after `BTreeValTake`.
    DequeTake,
    /// `Formatter`-internal: note that an argument's own `Display`/`Debug` body
    /// answered `Err`, so the sink takes no further bytes and `format_args!`'s
    /// value reports the failure. rustc's formatter carries the same fact as the
    /// `Err` each write hands back; here the writes are leaves that answer
    /// nothing, so the sink is where the word lives.
    Fail,
    /// `Formatter`-internal: whether a `Display`/`Debug` body has answered `Err`
    /// at this formatter — the flag `Arguments` carries and `Write::write_fmt`
    /// answers with `Result::Err`.
    Failed,
    /// `Lines::next(&mut self) -> Option<&str>`: the line up to the next `'\n'`,
    /// with a trailing `'\r'` dropped and no segment answered past a final
    /// separator. Appended after `Failed` so no existing id moves.
    LinesNext,
    /// `Formatter`-internal: whether the argument being written asked for the
    /// alternate form (`{:#?}`), which is `rustc`'s `Formatter::alternate()`. A
    /// format argument sets it before its own parts are written and the next one
    /// sets it again, so the flag a `Debug` body reads is its own placeholder's.
    /// Appended after `Failed`.
    Alternate,
    /// `Formatter`-internal: the same flag, written — `Arguments` owns no spec of
    /// its own, so the `#` a placeholder carried travels to the sink.
    SetAlternate,
    /// `Formatter`-internal: one level of pretty indentation, `+1` entering a
    /// container the alternate form breaks into lines and `-1` leaving it.
    PrettyIndent,
    /// `Formatter`-internal: the line break the alternate form writes — a newline
    /// and then the sink's indentation, which is where every `{:#?}` byte after a
    /// newline comes from.
    PrettyBreak,
}

impl Intrinsic {
    /// `BTreeMap`'s runtime entry points, which the link reads to decide
    /// whether a program needs the std runtime object.
    pub fn is_btree(self) -> bool {
        matches!(
            self,
            Intrinsic::BTreeNew
                | Intrinsic::BTreeInsert
                | Intrinsic::BTreeGet
                | Intrinsic::BTreeContains
                | Intrinsic::BTreeRemove
                | Intrinsic::BTreeLen
                | Intrinsic::BTreeKeyAt
                | Intrinsic::BTreeValAt
                | Intrinsic::BTreeKeyTake
                | Intrinsic::BTreeValTake
                | Intrinsic::BTreeSetInsert
                | Intrinsic::BTreeSetContains
                | Intrinsic::BTreeSetRemove
                | Intrinsic::BTreeClear
                | Intrinsic::BTreeBound
                | Intrinsic::BTreeReleaseBound
        )
    }

    /// `VecDeque`'s runtime entry points, which is what decides whether a module
    /// declares the ring's functions.
    pub fn is_deque(self) -> bool {
        matches!(
            self,
            Intrinsic::DequeNew
                | Intrinsic::DequePushBack
                | Intrinsic::DequePushFront
                | Intrinsic::DequePopBack
                | Intrinsic::DequePopFront
                | Intrinsic::DequeClear
                | Intrinsic::DequeReserve
                | Intrinsic::DequeLen
                | Intrinsic::DequeAt
                | Intrinsic::DequeTake
        )
    }

    /// Whether this intrinsic is served by the C std runtime (`std_runtime.c`)
    /// rather than by code the module emits itself.
    pub fn is_std_runtime(self) -> bool {
        matches!(self, Intrinsic::StrReplace | Intrinsic::CatchSet) || self.is_btree() || self.is_deque()
    }

    /// The id a def row and a MIR callee carry.
    /// The id a def row and a MIR callee carry.
    pub fn code(self) -> u8 {
        self as u8
    }

    /// Whether this is one of the `HashMap` runtime's entry points — a map's or a
    /// set's, since a set is the same table at value width 0 — which is what the
    /// link step reads to decide whether a program needs that runtime.
    pub fn is_map(self) -> bool {
        matches!(
            self,
            Intrinsic::MapNew
                | Intrinsic::MapInsert
                | Intrinsic::MapGet
                | Intrinsic::MapGetMut
                | Intrinsic::MapContains
                | Intrinsic::MapRemove
                | Intrinsic::MapLen
                | Intrinsic::MapEntry
                | Intrinsic::MapOrInsert
                | Intrinsic::MapNext
                | Intrinsic::MapKeyAt
                | Intrinsic::MapValAt
                // A set is this table at value width 0, so a program that names
                // one needs the same runtime object a map does.
                | Intrinsic::SetNew
                | Intrinsic::SetInsert
                | Intrinsic::SetContains
                | Intrinsic::SetRemove
                | Intrinsic::SetLen
                | Intrinsic::SetClear
        )
    }

    pub fn from_code(code: u8) -> Option<Intrinsic> {
        Some(match code {
            0 => Intrinsic::FsMetadata,
            1 => Intrinsic::FsCreateDirAll,
            2 => Intrinsic::FsRemoveFile,
            3 => Intrinsic::FsWrite,
            4 => Intrinsic::FsReadDir,
            5 => Intrinsic::FileOpen,
            6 => Intrinsic::FileCreate,
            7 => Intrinsic::FileRead,
            8 => Intrinsic::FileWrite,
            9 => Intrinsic::FileSeek,
            10 => Intrinsic::MetadataLen,
            11 => Intrinsic::MetadataIsFile,
            12 => Intrinsic::MetadataIsDir,
            13 => Intrinsic::DirEntryFileName,
            14 => Intrinsic::ReadDirNext,
            15 => Intrinsic::StrFromUtf8,
            16 => Intrinsic::OsErrorKind,
            17 => Intrinsic::ErrorKindOf,
            18 => Intrinsic::Utf8ValidUpTo,
            19 => Intrinsic::Open,
            20 => Intrinsic::Take,
            21 => Intrinsic::Append,
            22 => Intrinsic::Flush,
            23 => Intrinsic::WriteStr,
            24 => Intrinsic::WriteInt,
            25 => Intrinsic::WriteUint,
            26 => Intrinsic::WriteBool,
            27 => Intrinsic::WriteStrDebug,
            28 => Intrinsic::WriteString,
            29 => Intrinsic::WriteStringDebug,
            30 => Intrinsic::Exit,
            31 => Intrinsic::EnvVar,
            32 => Intrinsic::TakeString,
            33 => Intrinsic::MapNew,
            34 => Intrinsic::MapInsert,
            35 => Intrinsic::MapGet,
            36 => Intrinsic::MapGetMut,
            37 => Intrinsic::MapContains,
            38 => Intrinsic::MapRemove,
            39 => Intrinsic::MapLen,
            40 => Intrinsic::MapEntry,
            41 => Intrinsic::MapOrInsert,
            42 => Intrinsic::MapNext,
            43 => Intrinsic::MapKeyAt,
            44 => Intrinsic::MapValAt,
            45 => Intrinsic::EnvVarOs,
            46 => Intrinsic::SplitNext,
            47 => Intrinsic::StrEq,
            48 => Intrinsic::StrParseInt,
            49 => Intrinsic::CommandNew,
            50 => Intrinsic::CommandArg,
            51 => Intrinsic::CommandArgs,
            52 => Intrinsic::CommandEnv,
            53 => Intrinsic::CommandOutput,
            54 => Intrinsic::ExitStatusCode,
            55 => Intrinsic::ExitStatusSuccess,
            56 => Intrinsic::PathExists,
            57 => Intrinsic::PathIsDir,
            58 => Intrinsic::PathIsFile,
            59 => Intrinsic::CommandStdin,
            60 => Intrinsic::CommandStdout,
            61 => Intrinsic::CommandStderr,
            62 => Intrinsic::CommandStatus,
            63 => Intrinsic::CommandEnvRemove,
            64 => Intrinsic::ProcessExit,
            65 => Intrinsic::Close,
            66 => Intrinsic::RawAlloc,
            67 => Intrinsic::RawDealloc,
            68 => Intrinsic::RawAllocError,
            69 => Intrinsic::FsCreateDir,
            70 => Intrinsic::FsRemoveDir,
            71 => Intrinsic::StrError,
            72 => Intrinsic::Errno,
            73 => Intrinsic::StrCmp,
            74 => Intrinsic::WriteFloat,
            75 => Intrinsic::WriteFloatDebug,
            76 => Intrinsic::StrReplace,
            77 => Intrinsic::AtomicSubUsize,
            78 => Intrinsic::AtomicSubU64,
            79 => Intrinsic::AtomicSubIsize,
            80 => Intrinsic::AtomicSubI64,
            81 => Intrinsic::BTreeNew,
            82 => Intrinsic::BTreeInsert,
            83 => Intrinsic::BTreeGet,
            84 => Intrinsic::BTreeContains,
            85 => Intrinsic::BTreeRemove,
            86 => Intrinsic::BTreeLen,
            87 => Intrinsic::BTreeKeyAt,
            88 => Intrinsic::BTreeValAt,
            89 => Intrinsic::CatchSet,
            90 => Intrinsic::CowOwned,
            91 => Intrinsic::StrFromUtf8Unchecked,
            92 => Intrinsic::WritePtr,
            93 => Intrinsic::SplitPredNext,
            94 => Intrinsic::ArgsOs,
            95 => Intrinsic::WriteIntSpec,
            96 => Intrinsic::WriteUintSpec,
            97 => Intrinsic::WriteF32Spec,
            98 => Intrinsic::WriteF64Spec,
            99 => Intrinsic::WriteStrSpec,
            100 => Intrinsic::WriteBoolSpec,
            // `env::current_dir`, then the thread surface appended after it: 127
            // is `CurrentDir`, 128 `ThreadStart`, 129 `ThreadJoin`, 130
            // `ThreadSleep` and 131 `AvailableParallelism`.
            127 => Intrinsic::CurrentDir,
            128 => Intrinsic::ThreadStart,
            129 => Intrinsic::ThreadJoin,
            130 => Intrinsic::ThreadSleep,
            131 => Intrinsic::AvailableParallelism,
            142 => Intrinsic::Fail,
            143 => Intrinsic::Failed,
            133 => Intrinsic::FileClose,
            134 => Intrinsic::CommandDrop,
            135 => Intrinsic::ReadDirClose,
            136 => Intrinsic::CpuFeature,
            137 => Intrinsic::EscapeKind,
            138 => Intrinsic::SliceFromRawParts,
            139 => Intrinsic::BTreeKeyTake,
            140 => Intrinsic::BTreeValTake,
            141 => Intrinsic::DequeTake,
            142 => Intrinsic::Fail,
            143 => Intrinsic::Failed,
            144 => Intrinsic::LinesNext,
            // The alternate form's four, appended after `LinesNext`: every id
            // before them keeps the position it had, and these are the four nobody
            // has claimed.
            145 => Intrinsic::Alternate,
            146 => Intrinsic::SetAlternate,
            147 => Intrinsic::PrettyIndent,
            148 => Intrinsic::PrettyBreak,
            // `101` and `102` are `CellGet` and `CellSet`'s enum positions, and no
            // code maps them: `from_code` answers `None` there, as it did before
            // the spec leaves were appended, because a `Cell` call is lowered from
            // the method the checker found rather than decoded from a registered
            // code. An arm here for a newly appended variant would hand those two
            // positions to it, which is how a `Cell::get` became a float write.
            _ => return None,
        })
    }

    /// The intrinsic a `core::fmt` method's name selects, or `None` for source.
    pub fn of(method: &str) -> Option<Intrinsic> {
        Some(match method {
            "open" => Intrinsic::Open,
            "take" => Intrinsic::Take,
            "append" => Intrinsic::Append,
            "flush" => Intrinsic::Flush,
            "take_string" => Intrinsic::TakeString,
            "write_int" => Intrinsic::WriteInt,
            "write_uint" => Intrinsic::WriteUint,
            "write_bool" => Intrinsic::WriteBool,
            "write_str_debug" => Intrinsic::WriteStrDebug,
            "write_float" => Intrinsic::WriteFloat,
            "write_float_debug" => Intrinsic::WriteFloatDebug,
            "alternate" => Intrinsic::Alternate,
            "set_alternate" => Intrinsic::SetAlternate,
            "pretty_indent" => Intrinsic::PrettyIndent,
            "pretty_break" => Intrinsic::PrettyBreak,
            _ => return None,
        })
    }
}

/// The standard-library types a later phase has to know by identity rather than
/// by name: `?` must recognise a `Result`, a `for` loop a `ReadDir`, and codegen
/// the `DirEntry` a directory read fills in.
///
/// Filled by the driver once the synthesised prelude is registered, which is why
/// it is a table of resolved def ids and not a set of lookups by string.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Prelude {
    pub result: DefId,
    pub option: DefId,
    pub file: DefId,
    pub metadata: DefId,
    pub dir_entry: DefId,
    pub read_dir: DefId,
    pub error: DefId,
    pub error_kind: DefId,
    pub seek_from: DefId,
    pub utf8_error: DefId,
    /// `std::str::Split`: what `split(char)` answers, and the type `next` is
    /// found on.
    pub split: DefId,
    /// `std::str::SplitBy`: what `split(predicate)` answers, carrying the
    /// predicate as a function pointer beside the walked text.
    pub split_by: DefId,
    /// `std::str::Lines`: what `lines()` answers — the text and a byte cursor,
    /// its `next` walking `'\n'`-terminated segments.
    pub lines: DefId,
    /// `std::str::ParseIntError`: the `Err` arm of an integer `parse`.
    pub parse_error: DefId,
    /// `core::str::FromStr`: the trait a non-integer `parse` reaches its answer
    /// through. `None` for a surface that did not splice `std::str`.
    pub from_str: Option<DefId>,
    /// `std::process::{Command, Output, ExitStatus}`.
    pub command: DefId,
    pub output: DefId,
    pub exit_status: DefId,
    /// `std::process::Stdio`: where a child's stream goes.
    pub stdio: DefId,
    /// `std::thread::spawn`: the one call whose argument's captures are checked
    /// for `Send`, since a thread is where a shared `Rc` would race.
    pub thread_spawn: DefId,
    /// `std::ffi::{OsString, OsStr}` and `std::path::{Path, PathBuf}`: the four
    /// text-carrying types a build script's arguments are written in.
    pub os_string: DefId,
    pub os_str: DefId,
    pub path: DefId,
    pub path_buf: DefId,
    /// `std::ffi::CString`: its `as_bytes`/`to_bytes` answer a `&[u8]`, which
    /// no signature in the prelude can spell, so the checker reads them off the
    /// value's own buffer the way it reads `OsStr::as_encoded_bytes`.
    pub cstring: DefId,
    /// `core::mem::MaybeUninit`: its `as_ptr`/`as_mut_ptr` are read by the
    /// checker as the address of its one field, because a `*const T` over a
    /// type parameter is a shape no signature in the prelude can spell.
    pub maybe_uninit: DefId,
    /// The variant indices of `Ok` and `Err` in `Result` and of `Some` in
    /// `Option`: the tags a `?`, a `for` loop and a fallible call branch on.
    pub ok: u32,
    pub err: u32,
    pub some: u32,
    /// `core::cell::Ref` and `RefMut`: the two guard types. A `*guard` is a place
    /// use through a `Deref` this build does not lower, so the checker refuses it
    /// by name instead of reporting a type with no target at all.
    /// `core::num::FpCategory`: the enum `f32`/`f64::classify` answers. The
    /// checker needs the type because the method's answer is this one enum, and
    /// the backend needs the variant order the declaration gave it.
    pub fp_category: DefId,
    /// The twelve `core::num` radix parsers, one per width, indexed by
    /// [`IntTy::radix_slot`]: the body `u8::from_str_radix(…)` is rewritten into.
    /// A width's zero is a body the prelude did not register, which the checker
    /// refuses by name rather than calling address `0`.
    pub from_str_radix: [DefId; 12],
    /// The two decimal float parsers, indexed by [`FloatTy::parse_slot`]: the
    /// body `"1.5".parse::<f64>()` is rewritten into. Both are one exact
    /// conversion over a big integer, told which width to round into; a slot of
    /// zero is a body the prelude did not register, refused by name.
    pub parse_float: [DefId; 2],
    /// `std::num::ParseFloatError`: the `Err` arm of a float `parse`.
    pub parse_float_error: DefId,
}

/// A body row: its def, its HIR extent, and its statement count. Sixteen bytes,
/// against the budget's 87.3 B per body, which is the prototype's measured row
/// for a body's *whole* data and not this header's size.
#[derive(Clone, Debug, Default)]
pub struct BodyData {
    pub owner: DefId,
    pub first_hir: HirId,
    /// One past the body's last HIR row. The body's nodes are `first_hir..end_hir`
    /// and are dropped together by [`Store::truncate`].
    pub end_hir: HirId,
    pub stmts: u32,
}



/// The longest array this build will lay out: 65536 elements crash `llc` in X86
/// instruction selection and 65535 do not, in both element widths tried. The
/// boundary above it is not clean — 65537 assembles — so this is the last length
/// below the first failure found, not the largest length that works. rustc accepts
/// longer ones, which is why `compiler/corpus/README.md` names the bound. A length
/// is written in a literal list, an annotation, a field or a signature — every
/// place a length is *written* is this bound. A repeat's count is not written as
/// elements and is held to [`MAX_REPEAT_LEN`] instead.
pub const MAX_ARRAY_LEN: u64 = 65535;

/// The most elements a repeat expression may be, past the [`MAX_ARRAY_LEN`] a
/// written length is held to. `[v; N]` is one value and one length: the *native*
/// backend fills the array with a loop over the length, so it is handed one store and
/// never a node per element, and the array's type is a length it multiplies rather
/// than a list it enumerates. The `llvm` text backend writes the same loop into its
/// module and copies a repeat-built array as bytes, so neither encoder lays out a node
/// per element and this bound is the count's alone.
///
/// The `llvm` backend used to keep [`MAX_ARRAY_LEN`] here, refusing an over-long array
/// by name because `clang`'s X86 instruction selection died past 65535 elements. That
/// ceiling was the text form's, not `clang`'s: the copy of an array value out of the
/// temporary a repeat fills was a `load` of the whole aggregate, and selection expands
/// an aggregate load into one access per member — 524288 of them for `[0u8; 524288]`,
/// which killed the pass. Copied as bytes (`copies_as_bytes` in `busty-codegen`), the
/// same module assembles, and `conformance/corpus/arrays/large_byte_repeat.rs`,
/// `large_i64_repeat.rs` and `repeat_bytes_at_bound.rs` — 524288, 100000 and 1048576
/// elements — print the bytes `rustc` prints on both encoders.
///
/// The count alone is not the ceiling that matters — see [`MAX_REPEAT_BYTES`] — it is
/// the cheap bound a count is refused at before any element type is read.
pub const MAX_REPEAT_LEN: u64 = 1_048_576;

/// The most bytes of element a repeat expression may frame: `count * size_of(elem)`.
///
/// A repeat is materialized, and the native backend reserves the array's bytes for the
/// local and again for each temp the value passes through — measured from the emitted
/// prologue at **4.00x** the array's bytes (a 1 MiB array frames 4,195,696 bytes;
/// 131072 bytes frames 525,488–535,520 depending on use). This ceiling keeps one
/// array's frame at 4 MiB, inside a default 8 MiB stack; the largest accepted shape
/// (`[0u8; 1048576]`) runs, and the first refused one (`[0u16; 524289]`) is refused by
/// name rather than framed. `rustc` accepts shapes past this and dies at run time on a
/// small stack — a named refusal is the honest answer while the frame factor is 4x.
///
/// This bounds one array; the frame bounds all of them. `native::lower`'s
/// `MAX_FRAME_BYTES` refuses a function whose whole frame is past what a default stack
/// holds, which is what catches two repeats that are each inside this budget.
pub const MAX_REPEAT_BYTES: u64 = 1_048_576;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TyKind {
    Bool,
    Char,
    Int,
    Uint,
    Float,
    Str,
    Never,
    Tuple,
    Adt,
    Ref,
    FnPtr,
    Param,
    Error,
}

/// An integer's width and signedness. Rust spells these as twelve primitive types
/// and this compiler implements all twelve: the width is what the arithmetic's
/// overflow behaviour and the codegen's register class both turn on.
///
/// A 128-bit literal is carried in an `i128` as its **bit pattern**, which is the
/// only width every phase already holds: `u128::MAX` is `-1` there, and the type
/// decides whether it is read signed or unsigned. [`IntTy::min`] and
/// [`IntTy::max`] answer at that same width, so the pair for `u128` is `(0, -1)`
/// and every range check that compares a literal against them has to know it is
/// looking at bits rather than a mathematical value — [`IntTy::holds_literal`] is
/// that rule.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum IntTy {
    I8,
    I16,
    I32,
    I64,
    I128,
    Isize,
    U8,
    U16,
    U32,
    U64,
    U128,
    Usize,
}

impl IntTy {
    pub fn bits(self) -> u32 {
        match self {
            IntTy::I8 | IntTy::U8 => 8,
            IntTy::I16 | IntTy::U16 => 16,
            IntTy::I32 | IntTy::U32 => 32,
            IntTy::I64 | IntTy::U64 | IntTy::Isize | IntTy::Usize => 64,
            IntTy::I128 | IntTy::U128 => 128,
        }
    }

    pub fn signed(self) -> bool {
        matches!(self, IntTy::I8 | IntTy::I16 | IntTy::I32 | IntTy::I64 | IntTy::I128 | IntTy::Isize)
    }

    /// This width's index in [`Prelude::from_str_radix`]. The order is the
    /// declaration's, unsigned first, so the driver's registration and the
    /// checker's lookup cannot drift apart.
    pub fn radix_slot(self) -> usize {
        match self {
            IntTy::U8 => 0,
            IntTy::U16 => 1,
            IntTy::U32 => 2,
            IntTy::U64 => 3,
            IntTy::U128 => 4,
            IntTy::Usize => 5,
            IntTy::I8 => 6,
            IntTy::I16 => 7,
            IntTy::I32 => 8,
            IntTy::I64 => 9,
            IntTy::I128 => 10,
            IntTy::Isize => 11,
        }
    }

    /// The unsigned type of the same width: `i32`'s is `u32`, `isize`'s is
    /// `usize`. An unsigned type's counterpart is itself.
    pub fn unsigned(self) -> IntTy {
        match self {
            IntTy::I8 => IntTy::U8,
            IntTy::I16 => IntTy::U16,
            IntTy::I32 => IntTy::U32,
            IntTy::I64 => IntTy::U64,
            IntTy::I128 => IntTy::U128,
            IntTy::Isize => IntTy::Usize,
            other => other,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            IntTy::I8 => "i8",
            IntTy::I16 => "i16",
            IntTy::I32 => "i32",
            IntTy::I64 => "i64",
            IntTy::I128 => "i128",
            IntTy::Isize => "isize",
            IntTy::U8 => "u8",
            IntTy::U16 => "u16",
            IntTy::U32 => "u32",
            IntTy::U64 => "u64",
            IntTy::U128 => "u128",
            IntTy::Usize => "usize",
        }
    }

    /// The source spelling this type has, or `None` for anything else.
    pub fn from_name(name: &str) -> Option<IntTy> {
        Some(match name {
            "i8" => IntTy::I8,
            "i16" => IntTy::I16,
            "i32" => IntTy::I32,
            "i64" => IntTy::I64,
            "i128" => IntTy::I128,
            "isize" => IntTy::Isize,
            "u8" => IntTy::U8,
            "u16" => IntTy::U16,
            "u32" => IntTy::U32,
            "u64" => IntTy::U64,
            "u128" => IntTy::U128,
            "usize" => IntTy::Usize,
            _ => return None,
        })
    }

    /// The smallest value this type holds, as the `i128` a literal is carried in.
    pub fn min(self) -> i128 {
        match self {
            IntTy::I128 => i128::MIN,
            IntTy::U128 => 0,
            _ => match self.signed() {
                true => -(1i128 << (self.bits() - 1)),
                false => 0,
            },
        }
    }

    /// The largest value this type holds, at the same width. `u128`'s answer is
    /// its bit pattern, `-1`, because no `i128` holds `u128::MAX` as a number.
    pub fn max(self) -> i128 {
        match self {
            IntTy::I128 => i128::MAX,
            IntTy::U128 => -1,
            _ => match self.signed() {
                true => (1i128 << (self.bits() - 1)) - 1,
                false => (1i128 << self.bits()) - 1,
            },
        }
    }

    /// Whether a literal's carried `i128` fits this type.
    ///
    /// Every type narrower than 128 bits compares as a number, exactly as before.
    /// A 128-bit one compares bits, because that is how its literal was read: an
    /// `i128` literal is any pattern at all (rustc's own overflow lint has nothing
    /// to catch above its width, since a `u128` literal is read as a `u128`), and a
    /// value that reached `i128` from a `u128` spelling carries the unsigned
    /// pattern. So both 128-bit types hold every literal, which is what the parser
    /// already guarantees by refusing anything that does not fit 128 bits.
    pub fn holds_literal(self, value: i128) -> bool {
        match self.bits() {
            128 => true,
            _ => value >= self.min() && value <= self.max(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FloatTy {
    F32,
    F64,
}

impl FloatTy {
    pub fn name(self) -> &'static str {
        match self {
            FloatTy::F32 => "f32",
            FloatTy::F64 => "f64",
        }
    }

    pub fn from_name(name: &str) -> Option<FloatTy> {
        match name {
            "f32" => Some(FloatTy::F32),
            "f64" => Some(FloatTy::F64),
            _ => None,
        }
    }

    pub fn bits(self) -> u32 {
        match self {
            FloatTy::F32 => 32,
            FloatTy::F64 => 64,
        }
    }

    /// The unsigned integer holding this float's bit pattern: `f32`'s is
    /// `u32`, `f64`'s is `u64`. `to_bits` answers it and `from_bits` takes it.
    pub fn int_ty(self) -> IntTy {
        match self {
            FloatTy::F32 => IntTy::U32,
            FloatTy::F64 => IntTy::U64,
        }
    }

    /// This width's index in [`Prelude::parse_float`], whose order is this
    /// enum's: the narrower significand first.
    pub fn parse_slot(self) -> usize {
        match self {
            FloatTy::F32 => 0,
            FloatTy::F64 => 1,
        }
    }
}

/// What one of a primitive's own associated constants answers, with the type
/// rustc gives it.
///
/// `u8::MAX`, `usize::BITS`, `f32::EPSILON` and the rest are inherent constants
/// that no item declares, so every reader that meets one asks here rather than
/// carrying its own copy of the table: the checker building an expression, the
/// length folder, and the folder that folds a constant's initialiser. The
/// question is asked of the *type*, never of the spelling, so `Mask::BITS` with
/// `type Mask = u16;` answers what `u16::BITS` answers — and a reader that
/// meets the primitive under a `use`d name answers it too.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PrimConst {
    /// A value of an integer type. `usize::BITS` is 64 at `u32`, which is the
    /// type rustc gives the width, and `i128::MIN` is carried as `i128::MIN`
    /// itself — one bit past what a positive `i128` holds — exactly as
    /// [`IntTy::min`] answers it.
    Int { value: i128, ty: Ty },
    /// A value of a float type, widened to `f64`. Every one of `f32`'s four
    /// value constants is exact there, so narrowing back to `f32` recovers its
    /// bits.
    Float { value: f64, ty: FloatTy },
    /// A float with no finite value — `NAN`, `INFINITY`, `NEG_INFINITY` — as the
    /// bit pattern of its own type: `from_bits` of that is the value, where a
    /// written `inf`/`NaN` literal is the shape the finaliser lints.
    FloatBits { bits: u64, ty: FloatTy },
}

impl PrimConst {
    /// The type of the value: the integer's own width for `MIN` and `MAX`, and
    /// the count's type for the constants rustc makes integers on a float.
    pub fn ty(self) -> Ty {
        match self {
            PrimConst::Int { ty, .. } => ty,
            PrimConst::Float { ty, .. } | PrimConst::FloatBits { ty, .. } => Ty::Float(ty),
        }
    }

    /// The value when it is an integer, which is the only kind a length, an
    /// array bound or a const-argument arithmetic can read.
    pub fn int_value(self) -> Option<i128> {
        match self {
            PrimConst::Int { value, .. } => Some(value),
            _ => None,
        }
    }
}

/// The primitive's own associated constant `name` on the primitive type `ty`:
/// `u16::BITS`, `f32::EPSILON`. `None` when `ty` is not a primitive, or names
/// no constant of that name.
///
/// The table is rustc's own: three constants on each of the twelve integers and
/// fourteen on each of the two floats — the four values (`MAX`, `MIN`,
/// `MIN_POSITIVE`, `EPSILON`), the seven counts (`RADIX`, `MANTISSA_DIGITS`,
/// `DIGITS`, `MAX_EXP`, `MIN_EXP`, `MAX_10_EXP`, `MIN_10_EXP`) and the three
/// non-finite values.
pub fn primitive_const(ty: Ty, name: &str) -> Option<PrimConst> {
    match ty {
        Ty::Int(int) => {
            let (value, ty) = match name {
                "MIN" => (int.min(), Ty::Int(int)),
                "MAX" => (int.max(), Ty::Int(int)),
                // The width is a `u32` on every integer, `usize`'s included.
                "BITS" => (i128::from(int.bits()), Ty::Int(IntTy::U32)),
                _ => return None,
            };
            Some(PrimConst::Int { value, ty })
        }
        Ty::Float(float) => {
            let wide = float == FloatTy::F64;
            let count = |value: i32| PrimConst::Int { value: i128::from(value), ty: Ty::Int(IntTy::I32) };
            let bits = |value: u32| PrimConst::Int { value: i128::from(value), ty: Ty::Int(IntTy::U32) };
            let value = match name {
                "RADIX" => return Some(bits(if wide { f64::RADIX } else { f32::RADIX })),
                "MANTISSA_DIGITS" => {
                    return Some(bits(if wide { f64::MANTISSA_DIGITS } else { f32::MANTISSA_DIGITS }))
                }
                "DIGITS" => return Some(bits(if wide { f64::DIGITS } else { f32::DIGITS })),
                "MAX_EXP" => return Some(count(if wide { f64::MAX_EXP } else { f32::MAX_EXP })),
                "MIN_EXP" => return Some(count(if wide { f64::MIN_EXP } else { f32::MIN_EXP })),
                "MAX_10_EXP" => return Some(count(if wide { f64::MAX_10_EXP } else { f32::MAX_10_EXP })),
                "MIN_10_EXP" => return Some(count(if wide { f64::MIN_10_EXP } else { f32::MIN_10_EXP })),
                "MAX" => {
                    if wide {
                        f64::MAX
                    } else {
                        f64::from(f32::MAX)
                    }
                }
                "MIN" => {
                    if wide {
                        f64::MIN
                    } else {
                        f64::from(f32::MIN)
                    }
                }
                "MIN_POSITIVE" => {
                    if wide {
                        f64::MIN_POSITIVE
                    } else {
                        f64::from(f32::MIN_POSITIVE)
                    }
                }
                "EPSILON" => {
                    if wide {
                        f64::EPSILON
                    } else {
                        f64::from(f32::EPSILON)
                    }
                }
                "NAN" | "INFINITY" | "NEG_INFINITY" => {
                    let bits = match (float, name) {
                        (FloatTy::F32, "NAN") => u64::from(f32::NAN.to_bits()),
                        (FloatTy::F32, "INFINITY") => u64::from(f32::INFINITY.to_bits()),
                        (FloatTy::F32, _) => u64::from(f32::NEG_INFINITY.to_bits()),
                        (FloatTy::F64, "NAN") => f64::NAN.to_bits(),
                        (FloatTy::F64, "INFINITY") => f64::INFINITY.to_bits(),
                        (FloatTy::F64, _) => f64::NEG_INFINITY.to_bits(),
                    };
                    return Some(PrimConst::FloatBits { bits, ty: float });
                }
                _ => return None,
            };
            Some(PrimConst::Float { value, ty: float })
        }
        _ => None,
    }
}

/// The element of an array or a slice: a type small enough to sit inside a
/// [`Ty`] without indirection, which is what keeps `Ty` `Copy` for the whole
/// pipeline.
///
/// It is the reason `[[T; N]; M]` is a refusal rather than a type: an element
/// cannot hold an array. A nested array is a shape this build does not lay out,
/// and it says so by name in `compiler/corpus/README.md` rather than guessing.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ElemTy {
    Bool,
    /// `char`: a Unicode scalar value, four bytes wide and stored as a `u32`.
    Char,
    Int(IntTy),
    Float(FloatTy),
    /// A struct or an enum of this crate. A zero-sized element cannot be held by
    /// an array here: its layout has no byte to point at.
    Adt(DefId),
    /// `&T` / `&mut T` where `T` is a struct or an enum: the address of a value
    /// the sequence holds rather than the value itself. One word, because this
    /// build's `&T` is a thin pointer to a sized pointee — `OsStr` included, which
    /// is a struct here and not rustc's unsized type — so the width is
    /// [`Ty::Ref`]'s and not a second rule.
    ///
    /// It exists because a sequence whose element owns a buffer has no copy:
    /// `v.iter()` over a `Vec<OsString>` can only hand a closure `&OsString`, and
    /// `Vec<&OsStr>` is that same item collected. rustc spells both as its fat
    /// `&T`; the shape is its own element here because an element is laid out in
    /// a slot, and a slot cannot hold what it points at.
    Ref { def: DefId, mutable: bool },
    /// `&T` where `T` is *not* a struct or an enum: a number, a `bool`, a `char`,
    /// a `String`, or a container. One word, exactly as [`ElemTy::Ref`] is, with
    /// the pointee in the [`Store::pointees`] row this names.
    ///
    /// It exists because a chain over a borrowed sequence hands `&T` — rustc's
    /// item — for every element, not only the ones that own a buffer:
    /// `needle.iter().enumerate()` is `(usize, &u8)`, and the loop's binding and
    /// the pair it builds both hold that address. A slot can hold one word, so a
    /// reference to an element that is not an `Adt` needs a row of its own; the
    /// pointee is in the table rather than inline for the reason
    /// [`ElemTy::Vec`]'s row is, an element being `Copy`.
    RefTo(u32),
    /// `&str`: the pointer and length a string is. It is an element so that
    /// `Option<&str>` — what `Split::next` answers, and `env::var_os` — has a
    /// payload type to hold, and so that `["-c", "exit 3"]` is an array a
    /// `Command::args` can be handed.
    Str,
    /// `String`: an element that owns a buffer of its own. It is three words —
    /// the buffer, its length and its capacity — exactly as `Vec<u8>` is, and
    /// the vector that holds it releases every element's buffer where it gives
    /// the element up, which is what makes a list of strings a list of
    /// allocations rather than a list of leaked headers.
    String,
    /// `&[u8]`: the pointer and length a byte slice is, the same two words a
    /// `&str` is. It exists so that a byte-walking API can answer the bytes it
    /// walked — `[u8]::strip_prefix` answers `Option<&[u8]>` in rustc, and with
    /// no element for it the answer had to be held as `Option<&str>`, which no
    /// caller can then read as bytes. Only the immutable view: a `&mut [u8]`
    /// payload is a shape no crate in the reference tree asks for.
    Bytes,
    /// `&[T]` for an element that is not `u8`: the pointer and length a slice
    /// reference is, with the slice itself in the [`Store::pointees`] row this
    /// names. It exists so that `Option<&[T]>` — `clap_builder`'s
    /// `get_value_names` answers one — has a payload type; a payload has to name
    /// the element it indexes, and an element is `Copy`, so the slice lives in the
    /// table. [`ElemTy::Bytes`] is this same row for the one element a program
    /// reads as bytes, kept apart because a byte slice is compared by the text
    /// rules and `&[T]`'s are the element's own.
    Slice(u32),
    /// A tuple, by its row in [`Store::tuples`]: `Vec<(u128, u64)>` and
    /// `[(u128, u64); 2]` are elements this build lays out, because the row holds
    /// the element types their own layout is walked from.
    Tuple(u32),
    /// A container as an element: `Vec<T>`, by the row in [`Store::pointees`] that
    /// holds its `Ty::Vec { elem }`. A vector is three words — buffer, length,
    /// capacity — the same layout `String` has, and the sequence that holds one
    /// releases the inner block where it gives the element up, which is what makes
    /// a list of lists a list of allocations rather than a list of leaked headers.
    /// It is an id rather than a payload because an element is `Copy` and a
    /// container's element is not: the payload lives in the store's table.
    Vec(u32),
    /// A nested option as an element: `Option<Option<T>>`, by the row in
    /// [`Store::pointees`] that holds its `Ty::Option { elem }`. A tag beside a
    /// payload is not an element shape an [`ElemTy`] can carry inline once the
    /// payload is itself one of these, so it is held the way a vector is — an id,
    /// because an element has to stay `Copy`. The layout is the inner option's
    /// own: `{ i1, { i1, T } }`.
    Option(u32),
    /// `[T; N]` as an element: the row in [`Store::pointees`] that holds its
    /// `Ty::Array`. A fixed array is `len * size_of(T)` bytes laid in the slot
    /// itself, so it is a container whose width the row decides rather than a
    /// pointer — and it is the row, not a payload, for the reason [`ElemTy::Vec`]
    /// is: an element is `Copy` and an array's element type need not be.
    Array(u32),
    /// An element the checker has not settled yet: `[0; 4]`'s element is whatever
    /// the first write into it makes it, exactly as rustc infers it. Only the type
    /// checker ever holds one; finalization resolves every one of them before a
    /// body reaches MIR.
    IntVar(u32),
    FloatVar(u32),
    GenVar(u32),
    /// An associated type as an element: `Option<Self::Item>` in a trait
    /// signature (`Iterator::next`), by its projection row. It exists only in
    /// templates; instantiation substitutes the binding (or the `OptRef` it
    /// becomes when the binding is a reference), so nothing downstream sees one.
    Assoc(u32),
    /// A generic parameter as an element: `Option<T>` in a template, which the
    /// prelude's own `impl<T> Option<T>` writes. Like [`ElemTy::Assoc`] it
    /// exists only in templates; instantiation substitutes the argument, so a
    /// settled `Ty::Option` never carries one.
    Param(u32),
    /// A trait object as a payload: `Option<&dyn StdError>`, `Option<Box<dyn
    /// Trait + Send + Sync>>`. The two words `Ty::Dyn` is — the address of the
    /// table beside the data — and `owned` says whether this payload releases the
    /// allocation behind it, exactly as [`Ty::Dyn::owned`] does. It is not an
    /// `OptRef`: that element is one word with a tag beside it, and an object is
    /// two even when it is borrowed.
    Dyn { def: DefId, mutable: bool, owned: bool, markers: AutoTraits },
    /// A raw pointer as an element: `Vec<*const u8>`, `[*mut T; 2]`, by the row in
    /// [`Store::pointees`] that holds its [`Ty::RawPtr`]. One word for a sized
    /// pointee and two for a `no_size` one, so the width is the `Ty::RawPtr`'s own
    /// and the element carries the row rather than a copy of the pointee.
    ///
    /// It is an id rather than a payload for the reason [`ElemTy::Vec`] is: an
    /// element is `Copy` and a raw pointer's pointee is itself an element, so the
    /// type cannot sit inside one. The slot the sequence lays out is the row
    /// verbatim — `ptr`, or `{ ptr, usize }` over a pointee with no size — and the
    /// address it holds is not the sequence's, so nothing here is released.
    RawPtr { pointee: u32, mutable: bool },
    /// `()`: an element of no bytes. It is here for the one shape a function's
    /// address needs — a raw pointer to it, memchr's `type Fn = *mut ();` — so
    /// `*const ()` is one word whose pointee has no byte to read. The width a slot
    /// of this gives is zero, the same answer a struct with no field has, so a
    /// sequence of it is the sequence a zero-sized struct's is: `Vec<()>` is 24
    /// bytes and pushes, indexes and walks like any other, and `[(); N]` is no
    /// bytes at all.
    Unit,
    /// `Box<T>` as a payload: `Option<Box<T>>`, which is the `last` field of
    /// syn's `Punctuated<T, P>` and the shape every parser's trailing-element
    /// storage has. The row is the *pointee* in [`Store::pointees`], exactly as
    /// [`Ty::Box`]'s own index and [`ElemTy::RawPtr`] are: an element is `Copy`
    /// and a pointee need not be, and the width is the box's whatever it holds.
    ///
    /// Only a one-word box is this element. `Box<[T]>`, `Box<str>` and a box of a
    /// type with no size are variants of their own ([`Ty::BoxSlice`],
    /// [`Ty::BoxStr`], [`Ty::BoxUnsized`]) before an `Option` is built, so none of
    /// them can arrive here — which is what makes the one-word slot safe.
    Box(u32),
    /// A function pointer as an element: `[fn(i32) -> i32; 2]`, `Vec<fn(..)>`,
    /// `Option<fn(..)>`, by the row in [`Store::fn_ptrs`] that holds its
    /// [`FnSig`]. One word, exactly as [`Ty::FnPtr`] is, and `Copy` with no
    /// release — so a sequence of them is a sequence of addresses and the
    /// signature travels beside the element rather than inside the slot. A
    /// *function item* is never one: it is zero-sized and coerces to a pointer
    /// where a pointer is expected.
    FnPtr(u32),
}

impl ElemTy {
    /// The element a type is, when it can be one at all.
    ///
    /// The store is here for one case: a container as an element is held by its
    /// row in [`Store::pointees`], because an element is `Copy` and the type it
    /// carries is not.
    pub fn of(store: &mut Store, ty: Ty) -> Option<ElemTy> {
        match ty {
            Ty::Vec { elem } => Some(ElemTy::Vec(store.intern_pointee(Ty::Vec { elem }))),
            // A nested option's payload is an element as well, and the row that
            // names it is what the layout walk reads: `{ i1, { i1, T } }`.
            Ty::Option { elem } => Some(ElemTy::Option(store.intern_pointee(Ty::Option { elem }))),
            Ty::OptRef { .. } => Some(ElemTy::Option(store.intern_pointee(ty))),
            // A fixed array is an element: `[[i32; 2]; 2]`, `Vec<[i64; 3]>`,
            // `Option<[u8; 4]>`. Its width is the row's own, and rustc lays one in
            // a slot like a field of its type.
            Ty::Array { .. } => Some(ElemTy::Array(store.intern_pointee(ty))),
            // A reference to anything but a struct or an enum is the row that
            // names its pointee: `&u8` is one word, and the element has to stay
            // `Copy`, so the pointee cannot travel inline.
            other if other.is_reference() && !matches!(other, Ty::Ref { .. }) => {
                Some(ElemTy::RefTo(store.intern_pointee(other)))
            }
            // A reference whose pointee is a parameter — `fn(&AnyValue) -> &T`,
            // which is the item of clap_builder's `ValuesRef` — is one word like
            // every other reference, and it has to be an element: the adaptor's
            // item type is asked of the *declaration*, before any instantiation
            // supplies `T`, and a chain whose element cannot be named is a type
            // this build cannot spell. It is outside `is_reference`'s four shapes
            // because nothing dereferences it before substitution; the row the
            // element names is the reference itself, and the substitution replaces
            // it exactly as it replaces the field's own type.
            Ty::ParamRef { .. } | Ty::GenRef { .. } => Some(ElemTy::RefTo(store.intern_pointee(ty))),
            // A raw pointer's element is its own row in the pointee table: an
            // element carries no second element, and the pointee is a `Ty` the
            // table already names.
            Ty::RawPtr { elem, mutable } => {
                Some(ElemTy::RawPtr { pointee: store.intern_pointee(Ty::RawPtr { elem, mutable }), mutable })
            }
            // `Option<Box<T>>`: the box's own pointee row is the element, as
            // `ElemTy::Box` documents; the other box shapes are their own rows.
            Ty::Box(pointee) => Some(ElemTy::Box(pointee)),
            other => ElemTy::inline_of(other),
        }
    }

    /// The element a *place's address* is taken at: what `ptr::addr_of!` reads.
    ///
    /// A place is a value in a slot, so its address is one word whatever the value
    /// is — an owning object included. `Box<dyn Trait>` is two words and a pointer
    /// to it is one, which is why this cannot be [`ElemTy::of`]: that answers the
    /// bytes a *sequence* lays down, and an owning object has no element there
    /// because a copy of one would be two owners. Nothing is copied through an
    /// address, so the place rules accept it — `Ty::Dyn`'s `owned` word is what
    /// says the value is sized, and [`size_of`] gives a raw pointer over it one
    /// word for the same reason.
    pub fn of_place(store: &mut Store, ty: Ty) -> Option<ElemTy> {
        match ty {
            Ty::Dyn { def, row } if row.owned() && row.args() == 0 => {
                Some(ElemTy::Dyn { def, mutable: row.mutable(), owned: true, markers: row.markers() })
            }
            other => ElemTy::of(store, other),
        }
    }

    /// The element a type is when its type is carried inline — every element but a
    /// container, whose row is the store's. A caller that answers a question about
    /// *shapes* (`is this a reference's pointee?`) needs only this; a caller that
    /// will lay a container element out needs [`ElemTy::of`].
    pub fn inline_of(ty: Ty) -> Option<ElemTy> {
        match ty {
            // `()` is an element of no bytes. It has to be one: `AtomicPtr::<()>`
            // instantiates a `*mut T` field at `()` — memchr's `type Fn = *mut
            // ();` — and the substitution that supplies the argument reads this
            // row. rustc lays out `Vec<()>`, `[(); N]` and `Option<()>` too, so a
            // builtin element is the shape this build already carries for a
            // struct with no field.
            Ty::Unit => Some(ElemTy::Unit),
            Ty::Bool => Some(ElemTy::Bool),
            Ty::Char => Some(ElemTy::Char),
            Ty::Int(int) => Some(ElemTy::Int(int)),
            Ty::Float(float) => Some(ElemTy::Float(float)),
            Ty::Adt(def) => Some(ElemTy::Adt(def)),
            // A borrow of a struct or an enum is an element of its own: the slot
            // holds the address, and the value it names is the sequence's.
            Ty::Ref { def, mutable } => Some(ElemTy::Ref { def, mutable }),
            Ty::Tuple(index) => Some(ElemTy::Tuple(index)),
            Ty::Str => Some(ElemTy::Str),
            Ty::String => Some(ElemTy::String),
            // A function pointer is one word with no owner: `[fn(i32) -> i32; 2]`
            // is two addresses and `v[0](3)` is a call through the one read out.
            Ty::FnPtr(id) => Some(ElemTy::FnPtr(id)),
            // `&mut str` has no element row: `Vec<&mut str>` is not a shape the
            // corpus reaches, and an element list is a value list. Neither has a
            // bare `[T]`, for the same reason: it is a type with no values.
            Ty::StrMut | Ty::StrPointee | Ty::SlicePointee { .. } => None,
            // A `&[u8]` is an element; `*const [u8]` is not one, because a
            // sequence of raw fat pointers is a shape this element table does not
            // carry (`ElemTy::RawPtr` is the one-word pointer).
            Ty::Slice { elem: ElemTy::Int(IntTy::U8), mutable: false, raw: false } => Some(ElemTy::Bytes),
            Ty::IntVar(index) => Some(ElemTy::IntVar(index)),
            Ty::FloatVar(index) => Some(ElemTy::FloatVar(index)),
            Ty::Assoc(index) => Some(ElemTy::Assoc(index)),
            Ty::Param(index) => Some(ElemTy::Param(index)),
            // An open generic argument, as an element: the call site's `Vec<T>`
            // before anything has settled `T`. The checker binds it the way it
            // binds [`Ty::GenVar`], and finalisation replaces it with the argument
            // it settled on.
            Ty::GenVar(index) => Some(ElemTy::GenVar(index)),
            // A *borrowed* object is an element: `Vec<&dyn Trait>`,
            // `[&dyn Trait; 2]`, `vec::IntoIter<&dyn Trait>`. The slot holds the
            // two words `Ty::Dyn` already is — the value's address beside its
            // table's — so the element row is the same row an `Option`'s payload
            // uses, and `elem_size` reads 16 through it. A sequence of them
            // releases nothing per element: the object it points at is the
            // borrower's.
            Ty::Dyn { def, row } if !row.owned() && row.args() == 0 => {
                Some(ElemTy::Dyn { def, mutable: row.mutable(), owned: false, markers: row.markers() })
            }
            // The object *type* — `dyn Trait` with no value behind it, as
            // `Ref<'a, dyn StdError>` carries one — is the element a pointer to it
            // names, and that pointer is the same two-word pair: nothing holds one
            // inline, and a container whose element is this row is refused where it
            // is written (`Vec<dyn Trait>` is `E0277` at the argument).
            Ty::DynPointee { def, row } if row.args() == 0 => {
                Some(ElemTy::Dyn { def, mutable: false, owned: false, markers: row.markers() })
            }
            // An *owning* object (`Box<dyn Trait>`) is still not an element: giving
            // one up releases the allocation behind it through the vtable, and a
            // container's element walk has no release to run. `Vec<Box<dyn E>>`
            // is refused by name rather than copied into two owners.
            _ => None,
        }
    }

    /// The element's own type when it carries one, for a caller with no store: a
    /// container element is the store's row and answers `None`.
    pub fn inline_ty(self) -> Option<Ty> {
        self.inline()
    }

    /// The type an element is, for every element whose type is carried inline.
    /// `None` is a container, whose type is the store's row — the one element an
    /// element cannot hold as itself.
    /// The type this element row stands for, when one type does: a scalar, a
    /// struct or an enum. `None` for a container, which an element row carries
    /// without indirection. Public because the exhaustiveness walk asks it about a
    /// payload it has no `Store` to intern through.
    pub fn inline(self) -> Option<Ty> {
        Some(match self {
            ElemTy::Vec(_)
            | ElemTy::Option(_)
            | ElemTy::Array(_)
            | ElemTy::RefTo(_)
            | ElemTy::RawPtr { .. }
            | ElemTy::Slice(_)
            | ElemTy::Box(_) => return None,
            ElemTy::Unit => Ty::Unit,
            ElemTy::Bool => Ty::Bool,
            ElemTy::Char => Ty::Char,
            ElemTy::Int(int) => Ty::Int(int),
            ElemTy::Float(float) => Ty::Float(float),
            ElemTy::Adt(def) => Ty::Adt(def),
            ElemTy::Ref { def, mutable } => Ty::Ref { def, mutable },
            ElemTy::Tuple(index) => Ty::Tuple(index),
            ElemTy::Str => Ty::Str,
            ElemTy::String => Ty::String,
            ElemTy::Bytes => Ty::Slice { elem: ElemTy::Int(IntTy::U8), mutable: false, raw: false },
            ElemTy::IntVar(index) => Ty::IntVar(index),
            ElemTy::FloatVar(index) => Ty::FloatVar(index),
            ElemTy::GenVar(index) => Ty::GenVar(index),
            ElemTy::Assoc(index) => Ty::Assoc(index),
            ElemTy::Param(index) => Ty::Param(index),
            ElemTy::Dyn { def, mutable, owned, markers } => Ty::Dyn { def, row: ObjectRow::of(0, mutable, owned, markers) },
            ElemTy::FnPtr(index) => Ty::FnPtr(index),
        })
    }

    pub fn ty(self, store: &Store) -> Ty {
        self.ty_in(&store.pointees)
    }

    /// [`ty`](Self::ty) against the pointee table alone, for a phase that holds the
    /// table and not the store: the backend keeps `&[Ty]` beside its module rather
    /// than the store the table was built from.
    pub fn ty_in(self, pointees: &[Ty]) -> Ty {
        match self.inline() {
            Some(ty) => ty,
            None => match self {
                ElemTy::Vec(id) | ElemTy::Option(id) | ElemTy::Array(id) => {
                    pointees.get(id as usize).copied().unwrap_or(Ty::Unit)
                }
                // A reference row and a raw pointer's row are the type itself,
                // mutable flag and all, so the type this element stands for is the
                // row verbatim.
                ElemTy::RefTo(pointee) | ElemTy::RawPtr { pointee, .. } => {
                    pointees.get(pointee as usize).copied().unwrap_or(Ty::Unit)
                }
                // A slice payload's row holds the `Ty::Slice` it reads back out
                // as.
                ElemTy::Slice(row) => pointees.get(row as usize).copied().unwrap_or(Ty::Unit),
                // A box's row is its pointee, so the type is a `Box` over the row
                // rather than the row itself — the one element whose type is a
                // constructor of its row.
                ElemTy::Box(pointee) => Ty::Box(pointee),
                _ => unreachable!("only a container element is out of line"),
            },
        }
    }

    /// The element behind this one, when this one is a reference to it: `&T`'s
    /// `T`. `None` for an element that is a value already, and for a reference
    /// whose pointee is not an element this build lays out.
    pub fn pointee(self, store: &Store) -> Option<ElemTy> {
        self.pointee_in(&store.pointees)
    }

    /// [`pointee`](Self::pointee) against the pointee table alone, for a phase
    /// that holds the table and not a `Store` to intern through.
    pub fn pointee_in(self, pointees: &[Ty]) -> Option<ElemTy> {
        match self {
            ElemTy::Ref { def, .. } => Some(ElemTy::Adt(def)),
            ElemTy::RefTo(id) => match *pointees.get(id as usize)? {
                // A pointer to a scalar names the scalar itself.
                Ty::PrimRef { elem, .. } => Some(elem),
                // A reference to anything else names its own pointee's row.
                Ty::RefTo { pointee, .. } => {
                    let pointee = *pointees.get(pointee as usize)?;
                    match pointee {
                        // A container is its row in this same table, which is what
                        // the checker interned when it made the element.
                        Ty::Vec { .. } => {
                            pointees.iter().position(|row| *row == pointee).map(|index| ElemTy::Vec(index as u32))
                        }
                        other => ElemTy::inline_of(other),
                    }
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether this element is a reference: `&T` to a struct or to anything else,
    /// the `&[u8]` a slice view is, and the `&str` a string view is. A borrowed
    /// sequence hands one of these, and a chain over it does not take the address
    /// of an address.
    pub fn is_reference(self) -> bool {
        matches!(self, ElemTy::Ref { .. } | ElemTy::RefTo(_) | ElemTy::Str | ElemTy::Bytes | ElemTy::Slice(_))
    }

    /// Whether this element's value is carried out of line: a `String`'s or a
    /// vector's three words, or a nested option's tag and payload. A reference to
    /// one of these is the pointee-carrying `RefTo` row, never a `PrimRef` to the
    /// first word — the word would be a buffer's address rather than the value —
    /// and a whole-value read of one hands its parts to a new owner, which is what
    /// makes it move-only.
    pub fn owns_a_block(self) -> bool {
        // An owned trait object's payload is an allocation the object releases
        // through its table, so an `Option` holding one is move-only for the same
        // reason a `Box` is. A nested option is out of line for its own reason: its
        // width is the payload's, and a reference to it is the row that names it.
        match self {
            ElemTy::String | ElemTy::Vec(_) | ElemTy::Option(_) | ElemTy::Box(_) => true,
            ElemTy::Dyn { owned, .. } => owned,
            _ => false,
        }
    }

    /// Whether the checker still has to settle this element.
    pub fn is_open(self) -> bool {
        matches!(self, ElemTy::IntVar(_) | ElemTy::FloatVar(_) | ElemTy::Param(_) | ElemTy::GenVar(_))
    }

    /// How a diagnostic names the element. A struct's name is the caller's, as
    /// everywhere the store is out of reach.
    pub fn name(self) -> String {
        match self {
            ElemTy::Adt(_) => "{struct}".to_owned(),
            ElemTy::Tuple(_) => "{tuple}".to_owned(),
            // A container element's row is the store's, and a diagnostic may be
            // built where no store is in reach: `{vec}` is the same kind of
            // placeholder `{struct}` and `{tuple}` already are.
            ElemTy::Vec(_) => "{vec}".to_owned(),
            ElemTy::Option(_) => "{option}".to_owned(),
            ElemTy::Array(_) => "{array}".to_owned(),
            // The reference row and a raw pointer's row are the store's too, and
            // the mood is part of a raw pointer's identity while its pointee is not
            // readable without the table.
            ElemTy::RefTo(_) => "{ref}".to_owned(),
            ElemTy::Slice(_) => "{slice}".to_owned(),
            ElemTy::Box(_) => "Box<{struct}>".to_owned(),
            ElemTy::RawPtr { mutable: true, .. } => "*mut {pointee}".to_owned(),
            ElemTy::RawPtr { mutable: false, .. } => "*const {pointee}".to_owned(),
            other => other.ty_ignoring_store().name(),
        }
    }

    /// The type of an element that carries its type inline, for a caller with no
    /// store — diagnostics, and the widths a scalar is laid out at.
    fn ty_ignoring_store(self) -> Ty {
        self.inline_ty().unwrap_or(Ty::Unit)
    }

    /// Every struct and enum this element names, for a module's declarations.
    /// A borrow names the type it points at: a module holding a `Vec<&T>` names
    /// `%adtT` for the stride its slot's `getelementptr` is indexed at.
    pub fn adt(self) -> Option<DefId> {
        match self {
            ElemTy::Adt(def) | ElemTy::Ref { def, .. } => Some(def),
            _ => None,
        }
    }
}

impl Ty {
    /// Whether this type is a reference: the four shapes [`reference_layers`]
    /// reads through, in one place so a caller asking "is this one?" cannot answer
    /// it with a list that has drifted from the walk's.
    pub fn is_reference(self) -> bool {
        matches!(self, Ty::Ref { .. } | Ty::AppRef { .. } | Ty::RefTo { .. } | Ty::PrimRef { .. })
    }
}

/// One reference layer between a value and the value behind it: what the layer
/// points at, and whether it is a `&mut` (a layer that may be written through).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ReferenceLayer {
    pub ty: Ty,
    pub mutable: bool,
}

/// Every reference layer between `ty` and the value behind it, outermost first;
/// empty when `ty` is not a reference.
///
/// This is the one answer to "what is behind this reference, if anything", and it
/// is here rather than in each phase because three phases ask it — the checker
/// decides what a pattern binds, MIR how many dereferences the scrutinee's place
/// carries, and the backend how many pointer loads its tag and payload reads
/// need — and four copies of the walk (one of them missing a shape) is what
/// produced a wrong-code bug: `match &n { 0 }` printing `other` where rustc
/// printed `zero`. `pointees` is the store's row table, which is where the
/// pointee of a `&Option<T>` or a `&Vec<T>` lives; every other layer names its
/// own pointee.
pub fn reference_layers(ty: Ty, pointees: &[Ty]) -> Vec<ReferenceLayer> {
    let mut layers = Vec::new();
    let mut ty = ty;
    while let Some(layer) = reference_layer(ty, pointees) {
        layers.push(layer);
        ty = layer.ty;
    }
    layers
}

/// What one reference layer of `ty` points at, and whether it is a `&mut`; `None`
/// when `ty` is not a reference. The step [`reference_layers`] repeats.
pub fn reference_layer(ty: Ty, pointees: &[Ty]) -> Option<ReferenceLayer> {
    let (ty, mutable) = match ty {
        Ty::Ref { def, mutable } => (Ty::Adt(def), mutable),
        Ty::AppRef { app, mutable } => (Ty::App(app), mutable),
        Ty::RefTo { pointee, mutable } => (pointees.get(pointee as usize).copied()?, mutable),
        // A value carried inline — a tuple, a struct, an `Option`, a scalar — is a
        // `PrimRef`, and what is behind it is the pointee its element names.
        Ty::PrimRef { elem, mutable } => (elem.ty_in(pointees), mutable),
        _ => return None,
    };
    Some(ReferenceLayer { ty, mutable })
}

/// The layers a *pattern* over `ty` is read through: [`reference_layers`], with the
/// checker's rule about which `PrimRef` layers a pattern may match through.
///
/// A value carried inline — `&5`, `&true`, `&(1, 2)`, `&E` — is a `PrimRef`, and a
/// pattern reads the value the address names: a structural shape's tests walk the
/// place the dereference names (`Discriminant`, `OptionTag`) or need no test at
/// all, and a scalar's verdict is a literal or a range, which MIR reads through the
/// same dereference into a temporary. What is not read is a view (`&str`,
/// `&[u8]`) or a header behind a second pointer (`&String`, `&Vec<T>`): what their
/// pointer names is a buffer, and two or three words read out of it are not the
/// value. That rule is the difference between this walk and
/// [`reference_layers`], which answers the shape without asking what a pattern may
/// do with it.
pub fn pattern_layers(ty: Ty, pointees: &[Ty]) -> Vec<ReferenceLayer> {
    let mut layers = Vec::new();
    let mut ty = ty;
    loop {
        let Some(layer) = reference_layer(ty, pointees) else { break };
        if matches!(ty, Ty::PrimRef { .. }) && !pattern_pointee_shape(layer.ty) {
            break;
        }
        layers.push(layer);
        ty = layer.ty;
    }
    layers
}

/// Whether a pattern may be matched through a `PrimRef` that names this type: a
/// struct or enum, a tuple, an `Option`, or a scalar.
fn pattern_pointee_shape(ty: Ty) -> bool {
    // A reference behind a reference is a value a pattern reads through to what it
    // names: `&&u8` is two layers of the same question, never a view.
    matches!(ty, Ty::Adt(_) | Ty::Tuple(_) | Ty::Option { .. } | Ty::Bool | Ty::Char | Ty::Int(_) | Ty::Float(_))
        || ty.is_reference()
}

fn is_scalar(ty: Ty) -> bool {
    matches!(ty, Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char)
}

/// The auto-trait bounds written beside a trait object's own trait: `dyn
/// StdError + Send + Sync`. They are a promise about the value that no vtable/// The auto-trait bounds written beside a trait object's own trait: `dyn
/// StdError + Send + Sync`. They are a promise about the value that no vtable
/// entry answers — every type this build names holds all three, so the object
/// keeps one shape — and they are part of the type's identity all the same:
/// rustc's `Box<dyn Error + Send>` and `Box<dyn Error + Send + Sync>` are two
/// types, and an `impl` written for one is not an `impl` for the other.
///
/// One byte, because it rides inside [`Ty`]: a three-field struct here made
/// `Ty::Array`'s payload wide enough to take `Ty` from 16 bytes to 24 on every
/// local and every signature, which is a memory cost this compiler cannot pay for
/// a set of flags.
/// The packed description of a trait object: the row of its positional type
/// arguments beside its mutability, ownership and auto-trait markers, in one
/// word. `Ty` is the compiler's hottest value — a second word here took `Ty`
/// from 16 bytes to 24 and `ElemTy` from 8 to 12, and the release image with
/// them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ObjectRow(std::num::NonZeroU32);

impl Default for ObjectRow {
    fn default() -> ObjectRow {
        ObjectRow(std::num::NonZeroU32::MIN)
    }
}

impl ObjectRow {
    /// The row of [`Store::dyn_args`], in the low bits.
    const ARGS: u32 = 0x03FF_FFFF;
    const MUTABLE: u32 = 1 << 26;
    const OWNED: u32 = 1 << 27;
    const MARKERS: u32 = 28;
    const WRAPPED: u32 = 1 << 31;

    /// One object's arguments and flags. The word is stored plus one so that the
    /// zero value stays free: the enum's tag rides in the niche it leaves, which
    /// is what keeps [`Ty`] at 16 bytes.
    #[inline]
    pub fn of(args: u32, mutable: bool, owned: bool, markers: AutoTraits) -> ObjectRow {
        Self::of_kind(args, mutable, owned, markers, false)
    }

    /// An owned object written through a transparent wrapper (`Box<NoDrop<dyn T>>`):
    /// the same layout as a plain `Box<dyn T>` but the coercion peels the wrapper.
    pub fn of_wrapped(args: u32, mutable: bool, owned: bool, markers: AutoTraits) -> ObjectRow {
        Self::of_kind(args, mutable, owned, markers, true)
    }

    fn of_kind(args: u32, mutable: bool, owned: bool, markers: AutoTraits, wrapped: bool) -> ObjectRow {
        let mut bits = args & Self::ARGS;
        if mutable {
            bits |= Self::MUTABLE;
        }
        if owned {
            bits |= Self::OWNED;
        }
        if wrapped {
            bits |= Self::WRAPPED;
        }
        bits |= (markers.bits() as u32) << Self::MARKERS;
        ObjectRow(std::num::NonZeroU32::new(bits + 1).unwrap_or(std::num::NonZeroU32::MIN))
    }

    /// The same object row's flags at another argument or ownership shape,
    /// keeping whether it was flattened from a transparent wrapper.
    #[inline]
    pub fn of_like(self, args: u32, mutable: bool, owned: bool, markers: AutoTraits) -> ObjectRow {
        Self::of_kind(args, mutable, owned, markers, self.wrapped())
    }

    #[inline]
    pub fn wrapped(self) -> bool {
        self.bits() & Self::WRAPPED != 0
    }

    #[inline]
    fn bits(self) -> u32 {
        self.0.get() - 1
    }

    /// The row of the object's positional arguments in [`Store::dyn_args`].
    #[inline]
    pub fn args(self) -> u32 {
        self.bits() & Self::ARGS
    }

    #[inline]
    pub fn mutable(self) -> bool {
        self.bits() & Self::MUTABLE != 0
    }

    #[inline]
    pub fn owned(self) -> bool {
        self.bits() & Self::OWNED != 0
    }

    #[inline]
    pub fn markers(self) -> AutoTraits {
        AutoTraits::from_bits(((self.bits() >> Self::MARKERS) & 7) as u8)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct AutoTraits(u8);

impl AutoTraits {
    const SEND: u8 = 1;
    const SYNC: u8 = 2;
    const UNPIN: u8 = 4;

    pub fn send(self) -> bool {
        self.0 & Self::SEND != 0
    }

    pub fn sync(self) -> bool {
        self.0 & Self::SYNC != 0
    }

    pub fn unpin(self) -> bool {
        self.0 & Self::UNPIN != 0
    }

    /// This set and `other`, for a bound list written over more than one marker.
    pub fn union(self, other: AutoTraits) -> AutoTraits {
        AutoTraits(self.0 | other.0)
    }

    /// The flags as one byte: the identity a `TypeId`'s spelling is built from.
    pub fn bits(self) -> u8 {
        self.0
    }

    /// The set those three bits name, for a reader that packed them.
    pub fn from_bits(bits: u8) -> AutoTraits {
        AutoTraits(bits & (Self::SEND | Self::SYNC | Self::UNPIN))
    }

    /// The marker a written bound names, if it is one. A qualified name is the
    /// `core::marker`/`std::marker` path; any other qualifier is a module of the
    /// reader's and names no auto trait.
    pub fn named(name: &str) -> Option<AutoTraits> {
        let (qualifier, bare) = match name.rsplit_once("::") {
            Some((qualifier, bare)) => (Some(qualifier), bare),
            None => (None, name),
        };
        if qualifier.is_some_and(|head| head != "std::marker" && head != "core::marker") {
            return None;
        }
        Some(match bare {
            "Send" => AutoTraits(Self::SEND),
            "Sync" => AutoTraits(Self::SYNC),
            "Unpin" => AutoTraits(Self::UNPIN),
            _ => return None,
        })
    }

    /// The ` + Send + Sync` a diagnostic writes after the object trait, in the
    /// order rustc's own type name lists the markers.
    pub fn suffix(self) -> String {
        let mut text = String::new();
        for (written, name) in [(self.send(), "Send"), (self.sync(), "Sync"), (self.unpin(), "Unpin")] {
            if written {
                text.push_str(" + ");
                text.push_str(name);
            }
        }
        text
    }
}

/// The types this compiler has, as a value rather than as a row in the `types`
/// arena: a signature's types and a body's locals are per-item data, and the
/// arena's 53.3 B-per-type row is the crate-wide surface coherence is keyed in.
///
/// `IntVar`/`FloatVar` are inference placeholders for an unsuffixed literal or a
/// `let` with no annotation, and they never leave the type checker: a body whose
/// check succeeds has every one of them resolved (rustc's fallback is `i32` and
/// `f64`, and so is this compiler's).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Ty {
    Bool,
    /// `char`: one Unicode scalar value. Its layout is a `u32` and it is never
    /// negative; equality and ordering are the operations it has here, and
    /// arithmetic and a cast to an integer are refused by name.
    Char,
    Int(IntTy),
    Float(FloatTy),
    Unit,
    /// `!`: a diverging expression's type. It coerces to every other type, which
    /// is what lets `if c { return 1 } else { 2 }` type.
    Never,
    IntVar(u32),
    FloatVar(u32),
    /// A struct or an enum this crate declares, by its def row. The definition —
    /// its fields, its variants, its layout — is [`AdtDef`], which registration
    /// builds and every later phase reads.
    Adt(DefId),
    /// `(A, B, …)`: a tuple, by its row in [`Store::tuples`]. It is a value like
    /// a struct — the elements laid out in order with rustc's padding — but no
    /// item declares it, so it has no def: the row holds the element types, which
    /// is everything the layout, the field projection and the backend need.
    ///
    /// It cannot hold a `*mut`/`Vec`-shaped element list itself because [`Ty`] is
    /// `Copy`; the table is interned, so `(u128, u64)` written twice in one crate
    /// is one type and two bodies agree about it without comparing element lists.
    Tuple(u32),
    /// `&T` / `&mut T`, by the pointee's def: a struct or an enum this crate
    /// declares, which is what `&self` and `&place` in this layer can be.
    Ref { def: DefId, mutable: bool },
    /// `&T` / `&mut T` where `T` is a number or a `bool`: a pointer the pointee's
    /// own layout sizes. It is the type `&0` has, so it is what `unwrap_or`'s
    /// default argument and a slice's `get` hand back to a dereference.
    PrimRef { elem: ElemTy, mutable: bool },
    /// `*const T` / `*mut T`: a raw pointer. A read or a write through one goes
    /// over the layout the element already has; there is no provenance, no
    /// aliasing model and no borrow checking, because an `unsafe` block is a
    /// scope this checker does not police rather than a second kind of lowering.
    RawPtr { elem: ElemTy, mutable: bool },
    /// `Option<&T>` — what a slice's `get` returns — or `Option<*const T>`: an
    /// `i1` tag beside one word. `raw` says which of the two spellings the
    /// payload is. The layout is the same either way, and so is every operation
    /// that reads the tag; what differs is the type the payload reads back out
    /// as, which `unwrap`, `?` and a `Some(p)` pattern all hand to the body
    /// afterwards. `*const u8` and `&u8` are two types to a body that then calls
    /// a method on one, so the spelling has to survive the fold.
    OptRef { elem: ElemTy, mutable: bool, raw: bool },
    /// `[T; N]`, by value: `N` elements laid out back to back.
    Array { elem: ElemTy, len: u64 },
    /// `[T; N]` where `N` is the const parameter at `param` of the enclosing item.
    /// It exists only in a *template* — a declared field or signature — and
    /// [`busty_resolve::Resolution::instantiate`] replaces it with a [`Ty::Array`]
    /// once the application supplies the value, so nothing downstream sees one.
    /// It is open in the same sense [`Ty::Param`] is: a pass that has to know the
    /// size cannot answer for it and must refuse rather than guess.
    ArrayParam { elem: ElemTy, param: u32 },
    /// A constant written where a type argument goes: the `3` in `Cell<Mark, 3>`.
    /// It only ever sits in an instantiation's argument list, where it is the value
    /// a const parameter of the template stands for.
    Const(u64),
    /// `Cell<T, N>` where `N` is a const parameter of the enclosing item: the value
    /// a template hands to an argument slot that instantiation fills.
    ConstParam(u32),
    /// `&[T]` / `&mut [T]`: a pointer to the first element and a length, which is
    /// what `&arr` coerces to and what an index is bounds-checked against.
    ///
    /// `raw` is the same word [`Ty::OptRef`] carries, for the same reason: a fat
    /// **raw** pointer — `*const [T]` / `*mut [T]` — is the same two words as a
    /// reference to a slice, and rustc's `as` rule turns on which of the two a
    /// value is. A raw one renames its pointee at will (`*const [u8] as *const
    /// [u16]` keeps the length word and changes only what a read would mean); a
    /// reference may not (`&[u8] as &[i16]` is `E0605`), and may not hand out
    /// write access it does not have (`&[u8] as *mut [u8]` is `E0606`). With the
    /// two spellings collapsed into one shape no cast rule could tell them apart,
    /// and this build accepted casts rustc refuses — a program that compiles here
    /// and means something else, which no corpus row and no refusal can see.
    ///
    /// It is a flag and not a variant of its own because everything else about
    /// the two is one shape: width, layout, `len`, indexing, a dereference, and
    /// the element a later read yields. [`Ty::OptRef`] sets the precedent.
    Slice { elem: ElemTy, mutable: bool, raw: bool },
    /// `&str`: a pointer to UTF-8 bytes and a length, the same two words a slice
    /// is. `str` never appears bare — an unsized value has nothing to be a place
    /// of — so this type is always the reference. Its mutable twin is
    /// [`Ty::StrMut`] and the unsized type they both name is [`Ty::StrPointee`].
    Str,
    /// `&mut str`: the same two words [`Ty::Str`] is, with the right to write the
    /// bytes they name. rustc reaches it by `DerefMut` from a `&mut String`, which
    /// is how a program changes a string's bytes in place, so this build spells it
    /// as its own type rather than refusing it.
    StrMut,
    /// `str`: the unsized string type itself. It is never a value — no layout, no
    /// place, no field — and appears only as the pointee [`Ty::Str`] and
    /// [`Ty::StrMut`] name and as a generic argument (`need::<str>`, `T = str`),
    /// which is where a `&T` parameter takes it from.
    StrPointee,
    /// `[T]`: the unsized slice type itself, with the `&` left off. Like
    /// [`Ty::StrPointee`] it is never a value — no layout, no place, no field —
    /// and it exists so that a slice and a reference to one are two types.
    /// [`Ty::Slice`] *is* `&[T]`, a value of two words, and the reference to that
    /// value is one thin word; spelling both as [`Ty::Slice`] made `&&[T]` and
    /// `&[T]` one type, so `size_of::<&&[u8]>()` answered 16 where rustc answers
    /// 8 and a field of the outer type was laid out at twice its width.
    ///
    /// It appears where rustc lets an unsized type be named by itself: an `impl`
    /// header (`impl Num for [u8]`), a `type Target = [u8]` alias, and a
    /// `?Sized` parameter's argument list.
    SlicePointee { elem: ElemTy },
    /// `Vec<T>`: a heap buffer, the number of live elements in it, and how many it
    /// has room for — three words in that order. The buffer is the allocator's,
    /// so a `Vec` is not `Copy`: giving one to something else moves it, and the
    /// value that gave it up is dead from there (rustc's `Box` rule and `Vec`'s
    /// are the same rule).
    Vec { elem: ElemTy },
    /// `String`: a heap buffer of UTF-8 bytes, its live length and its capacity —
    /// the three words a `Vec<u8>` is, in the same order, over the same allocator.
    /// It is not a `Vec<u8>`: `push` takes a `char` and `push_str` a `&str`, the
    /// view it hands out is `&str` rather than `&[u8]`, and `+` appends in place.
    /// Like a vector it owns its buffer, so a whole-value read moves it.
    String,
    /// `Option<T>`, which is what `Vec::pop` returns. A tag and a payload; `None`
    /// is the tag alone and writes nothing into the payload. It is built by `pop`
    /// and read by `is_some`/`is_none`, and it is not a user type here yet: a
    /// program cannot spell `Option<T>` or match on it.
    Option { elem: ElemTy },
    /// A generic parameter, by its position in the enclosing item's parameter
    /// list. It exists only in a *template* — a declared signature or a body
    /// before an instantiation — and monomorphisation replaces it with a
    /// concrete type before MIR is built, so nothing downstream of the type
    /// checker ever sees one.
    Param(u32),
    /// An applied type whose argument types are not settled yet: `Pair<?0>` for
    /// a literal whose fields the checker is still inferring. It indexes the
    /// resolver's application table and is readable only while a body is being
    /// checked; the check's last step materialises every one of them into a
    /// concrete instantiation, so no `App` reaches MIR or codegen.
    App(u32),
    /// `&T` where `T` is an [`Ty::App`], for the same reason and with the same
    /// lifetime: a borrow of a place whose instantiation is still open.
    AppRef { app: u32, mutable: bool },
    /// `&T` / `&mut T` where `T` is a generic parameter: a reference whose pointee
    /// is only known at an instantiation. It exists in a template and is replaced
    /// by the reference its argument names, so nothing downstream sees one.
    ParamRef { index: u32, mutable: bool },
    /// `&T` where `T` is an open generic argument: a reference whose pointee the
    /// checker settles when it meets one. Checker-only, like [`Ty::GenVar`].
    GenRef { var: u32, mutable: bool },
    /// A generic argument the checker has not settled yet: what `T` stands for at
    /// a call site whose arguments and expected type have not both been seen. It
    /// unifies with any type, and a body finalised with one still open is rustc's
    /// E0282 rather than a fallback.
    GenVar(u32),
    /// A closure value, by its row in [`Store::closures`]. Every closure
    /// expression has its own row, so two closures with the same signature are
    /// two types — which is what makes `F: Fn(i64) -> i64` one instantiation per
    /// closure rather than a `dyn` dispatch. It is two pointers at runtime: the
    /// shim's address and the environment's.
    Closure(u32),
    /// A reference to a type this build has no name for: the captured places a
    /// closure's environment holds, and nothing a source can spell. It indexes
    /// [`Store::pointees`]; a `Deref` through it is the type it points at.
    Ptr(u32),
    /// `Box<T>`: one heap address owning a `T`. The index is the pointee's row in
    /// [`Store::pointees`], the same table [`Ty::Ptr`] uses, because both are one
    /// address and the question a reader asks of either is what it points at.
    Box(u32),
    /// `Box<T>` where `T` has no size: rustc's box of an unsized type — the
    /// allocation's address beside the pointee's length, the same two words a
    /// reference to such a type is (`&CStr`). The index is the pointee's row in
    /// [`Store::pointees`], the table [`Ty::Box`] uses.
    ///
    /// A variant of its own rather than a width read off `AdtLayout::no_size` at a
    /// [`Ty::Box`], for the reason [`Ty::BoxSlice`] is: an owning fat pointer is
    /// its own shape, and every match that must handle one is an exhaustive-match
    /// error until it does, so no path keeps the one-word assumption by silence.
    BoxUnsized(u32),
    /// `Box<[T]>`: rustc's boxed slice, the allocation's address beside its
    /// length. It carries its element rather than a pointee row for the reason
    /// [`Ty::Box`] carries one: [`size_of`] is a pure function over a type and the
    /// pointee table, so a two-word box whose width came from a table `size_of`
    /// does not receive would be sized by a rule no reader can follow.
    ///
    /// It is a distinct variant rather than a flag on [`Ty::Box`] for the reason
    /// [`Ty::Dyn`] is distinct from a reference: an owning fat pointer is its own
    /// shape, and every match that must handle one is an exhaustive-match error
    /// until it does.
    BoxSlice { elem: ElemTy },
    /// `Box<str>`: rustc's boxed string — the block's address beside its length in
    /// bytes, the same pair [`Ty::BoxSlice`] carries, and a variant of its own for
    /// the same reason: an owning fat pointer is its own shape. The two differ in
    /// what a dereference means, and that is all they differ in: `Box<[u8]>` reads
    /// as a slice of bytes, `Box<str>` as the `str` view, so `len`, `==` and
    /// `Display` are the text's rules rather than a slice's.
    BoxStr,
    /// `fn(A, B) -> C`. A function pointer is one machine word, and the signature
    /// is what a call through one is checked against.
    FnPtr(u32),
    /// A named function used as a value. rustc gives each one its own zero-sized
    /// type and coerces it to a pointer; here it is the function's address, so no
    /// coercion has to move anything.
    FnItem(DefId),
    /// An associated type as a type: `Self::Buffer` in a trait the crate declares,
    /// or `T::Item` under a bound. It indexes the resolver's projection table — the
    /// self type and the name — because the type it stands for is an `impl`'s
    /// binding and substituting the self type is what finds it. A projection
    /// survives only inside a template; instantiation normalises it, so nothing
    /// downstream of the type checker reads one.
    Assoc(u32),
    /// `&Self::Buffer` / `&mut T::Item`: a reference to a projection, for the same
    /// reason [`Ty::ParamRef`] and [`Ty::AppRef`] exist. Instantiation normalises
    /// it into the reference its binding names, and a binding that is not a
    /// reference's pointee makes the instantiation impossible rather than wrong.
    AssocRef { assoc: u32, mutable: bool },
    /// `&dyn Trait`, `&mut dyn Trait` (`owned: false`) or `Box<dyn Trait>`
    /// (`owned: true`): a trait object. It is two words — the address of the
    /// value and the address of its vtable — the same shape [`Ty::Slice`] and
    /// [`Ty::Closure`] have, and the same shape for all three spellings, which
    /// is what rustc's fat pointer is. `mutable` is whether the object may be
    /// written through, and `owned` is whether dropping the value releases the
    /// allocation behind it.
    ///
    /// `markers` are the auto-trait bounds written beside the object trait
    /// (`dyn Trait + Send + Sync`). They name no method, so the table is the same
    /// either way; they are part of the *type* all the same, because `Box<dyn
    /// Error + Send>` and `Box<dyn Error + Send + Sync>` are two types in rustc
    /// and an impl written for one is not an impl for the other.
    ///
    /// The vtable is this backend's own (see [`VTableRow`]); it is not rustc's
    /// and nothing outside this compiler reads one.
    Dyn { def: DefId, row: ObjectRow },
    /// `dyn Trait` itself — the object *type*, not a pointer to one. It is what a
    /// `Deref::Target` alias names (`type Target = dyn StdError + Send + Sync;`),
    /// what `&dyn`, `&mut dyn` and `Box<dyn>` point at, and the head of the three
    /// [`Ty::Dyn`] spellings — as [`Ty::StrPointee`] is the head of [`Ty::Str`] —
    /// so an `impl` block may be *for* one (`impl Display for dyn Expected`), the
    /// only position rustc lets the bare object be named besides `Self`.
    ///
    /// It has no size: the value's width is the vtable's, so no layout, no place,
    /// no field and no drop ever holds one. Every use that needs a size meets the
    /// unsized refusal instead of a number. It exists so a *reference* to the
    /// object type can be built from the type itself, which is the only way
    /// `&Self::Target` is spellable when `Target` is an alias for an object.
    DynPointee { def: DefId, row: ObjectRow },
    /// `&T` / `&mut T` where `T` is a type that is named but is not an `Adt`: a
    /// container (`&Vec<T>`, `&String`, `&Option<T>`), an instantiation with open
    /// arguments (`&Wrapper<?0>`) or an array. The index is the pointee's row in
    /// [`Store::pointees`], the same table [`Ty::Ptr`] and [`Ty::Box`] use, so a
    /// dereference is the type the row names and the layout is one word. It is
    /// what a source-level reference to a builtin container becomes, and it
    /// unifies with itself by pointee row, which is why a signature may carry one.
    RefTo { pointee: u32, mutable: bool },
    /// An opaque `impl Trait` return type, by its row in the resolver's
    /// opaque table: the concrete type the declaring body's tail answers,
    /// settled when that body is checked. It exists in signatures between
    /// registration and that settle; a checked body whose types still name
    /// one (a caller checked before its callee settled, which the item pass
    /// retries rather than compiles) never reaches MIR.
    Opaque(u32),
    /// A sequence an iterator *adaptor* named — `Map<I, F>`, `Cloned<I>`,
    /// `Flatten<I>` written as a type. Its value is the sequence a chain
    /// materialises, so it is a `Ty::Vec` in everything but name: the layout, the
    /// element and every operation on it are the vector's ([`Ty::Vec`]). It is a
    /// distinct type because one rule has to tell the two apart — a *collection*
    /// demanded of a chain is rustc's `E0308`, and a position that named an adaptor
    /// is the same iterator the chain answers.
    ChainSeq { elem: ElemTy },
}

impl Ty {
    /// How a diagnostic names this type: rustc writes `i32`, `f64`, `()`. An ADT
    /// is named by the caller, which is the only place the store is reachable;
    /// this spelling is what a type with no name of its own prints as. A trait
    /// object is one of those: its name is the trait's, which lives in a
    /// [`Store`] row this method cannot see, so a diagnostic that prints a `dyn`
    /// goes through the caller's store-aware spelling
    /// ([`crate::Store::def_name`] via `Resolution::ty_name` / the checker's
    /// `ty_text`) rather than through this arm.
    pub fn name(self) -> String {
        match self {
            Ty::Bool => "bool".to_owned(),
            Ty::Char => "char".to_owned(),
            Ty::Int(int) => int.name().to_owned(),
            Ty::Float(float) => float.name().to_owned(),
            Ty::Unit => "()".to_owned(),
            Ty::Never => "!".to_owned(),
            Ty::IntVar(_) => "{integer}".to_owned(),
            Ty::FloatVar(_) => "{float}".to_owned(),
            // A sequence an adaptor named is the vector it materialised, and that is
            // how a diagnostic spells it — the adaptor's own name is a chain's
            // label, not a type a program can write in a message this build emits.
            Ty::ChainSeq { elem } => format!("Vec<{}>", elem.name()),
            Ty::Adt(_) => "{struct}".to_owned(),
            Ty::Tuple(_) => "{tuple}".to_owned(),
            Ty::Ref { mutable: false, .. } => "&{struct}".to_owned(),
            Ty::Ref { mutable: true, .. } => "&mut {struct}".to_owned(),
            Ty::PrimRef { elem, mutable: false } => format!("&{}", elem.name()),
            Ty::PrimRef { elem, mutable: true } => format!("&mut {}", elem.name()),
            // A raw pointer to a trait object names the *object* type as its
            // pointee: the element's own spelling is the reference's, and
            // `*const &dyn T` is a pointer to a reference, which is a type no
            // program writes.
            // The object *type* as the pointee is `*const dyn Trait`; the owning
            // object is a sized value and the pointer is to it, so it keeps its
            // own name — `*const Box<dyn Trait>`.
            Ty::RawPtr { elem: ElemTy::Dyn { owned: false, .. }, mutable: false } => "*const dyn {trait}".to_owned(),
            Ty::RawPtr { elem: ElemTy::Dyn { owned: false, .. }, mutable: true } => "*mut dyn {trait}".to_owned(),
            Ty::RawPtr { elem, mutable: false } => format!("*const {}", elem.name()),
            Ty::RawPtr { elem, mutable: true } => format!("*mut {}", elem.name()),
            Ty::OptRef { elem, mutable: false, raw: false } => format!("Option<&{}>", elem.name()),
            Ty::OptRef { elem, mutable: true, raw: false } => format!("Option<&mut {}>", elem.name()),
            Ty::OptRef { elem, mutable: false, raw: true } => format!("Option<*const {}>", elem.name()),
            Ty::OptRef { elem, mutable: true, raw: true } => format!("Option<*mut {}>", elem.name()),
            Ty::Array { elem, len } => format!("[{}; {len}]", elem.name()),
            Ty::ArrayParam { elem, .. } => format!("[{}; {{const parameter}}]", elem.name()),
            Ty::Const(value) => format!("const {value}"),
            Ty::ConstParam(_) => "{const parameter}".to_owned(),
            Ty::Slice { elem, mutable: false, raw: false } => format!("&[{}]", elem.name()),
            Ty::Slice { elem, mutable: true, raw: false } => format!("&mut [{}]", elem.name()),
            Ty::Slice { elem, mutable: false, raw: true } => format!("*const [{}]", elem.name()),
            Ty::Slice { elem, mutable: true, raw: true } => format!("*mut [{}]", elem.name()),
            Ty::Str => "&str".to_owned(),
            Ty::StrMut => "&mut str".to_owned(),
            Ty::StrPointee => "str".to_owned(),
            Ty::SlicePointee { elem } => format!("[{}]", elem.name()),
            Ty::Vec { elem } => format!("Vec<{}>", elem.name()),
            Ty::String => "String".to_owned(),
            Ty::Option { elem } => format!("Option<{}>", elem.name()),
            Ty::Param(_) => "{type parameter}".to_owned(),
            Ty::App(_) => "{struct}".to_owned(),
            Ty::GenVar(_) => "{generic}".to_owned(),
            Ty::ParamRef { mutable: false, .. } => "&{type parameter}".to_owned(),
            Ty::GenRef { mutable: false, .. } => "&{generic}".to_owned(),
            Ty::GenRef { mutable: true, .. } => "&mut {generic}".to_owned(),
            Ty::ParamRef { mutable: true, .. } => "&mut {type parameter}".to_owned(),
            Ty::AppRef { mutable: false, .. } => "&{struct}".to_owned(),
            Ty::AppRef { mutable: true, .. } => "&mut {struct}".to_owned(),
            Ty::Closure(_) => "{closure}".to_owned(),
            Ty::Ptr(_) => "&{temporary}".to_owned(),
            Ty::Box(_) | Ty::BoxUnsized(_) => "Box<{struct}>".to_owned(),
            Ty::BoxSlice { elem } => format!("Box<[{}]>", elem.name()),
            Ty::BoxStr => "Box<str>".to_owned(),
            Ty::FnPtr(_) => "{function pointer}".to_owned(),
            Ty::FnItem(_) => "{function}".to_owned(),
            Ty::Assoc(_) => "{associated type}".to_owned(),
            Ty::AssocRef { mutable: false, .. } => "&{associated type}".to_owned(),
            Ty::AssocRef { mutable: true, .. } => "&mut {associated type}".to_owned(),
            // The pointee's name lives in a `Store` row this method cannot see, so a
            // store-aware spelling prints it: `Resolution::ty_name`, the checker's
            // `ty_text`.
            Ty::RefTo { mutable: false, .. } => "&{struct}".to_owned(),
            Ty::RefTo { mutable: true, .. } => "&mut {struct}".to_owned(),
            Ty::Dyn { row, .. } => match (row.owned(), row.mutable()) {
                (true, _) => "Box<dyn {trait}>".to_owned(),
                (false, true) => "&mut dyn {trait}".to_owned(),
                (false, false) => "&dyn {trait}".to_owned(),
            },
            // The object type itself has no *name* this method can spell — the
            // trait's name is a `Store` row, as for `Ty::Dyn` — but `dyn` is part
            // of the type's spelling and the placeholder is only the trait. A
            // `{trait}` arm above this one answered first, so a bare `dyn Trait`
            // in a mismatch read `expected `{trait}``, a type no program writes,
            // where rustc writes `expected `dyn T``.
            Ty::DynPointee { .. } => "dyn {trait}".to_owned(),
            Ty::Opaque(_) => "impl Trait".to_owned(),
        }
    }

    /// The value one payload of an option-shaped type is: the element itself for
    /// [`Ty::Option`], and here the address the tag sits beside — a `&T`/`&mut T`
    /// where the source wrote a reference, a `*const T`/`*mut T` where it wrote a
    /// raw pointer. Every reader of a [`Ty::OptRef`] payload asks this one
    /// question, so the two spellings answer it in one place instead of each
    /// deciding for itself that a reference is all an address can be.
    pub fn optref_payload(elem: ElemTy, mutable: bool, raw: bool) -> Ty {
        match (raw, elem) {
            (false, ElemTy::Adt(def)) => Ty::Ref { def, mutable },
            (false, elem) => Ty::PrimRef { elem, mutable },
            (true, elem) => Ty::RawPtr { elem, mutable },
        }
    }

    pub fn is_integral(self) -> bool {
        matches!(self, Ty::Int(_) | Ty::IntVar(_))
    }

    pub fn is_floating(self) -> bool {
        matches!(self, Ty::Float(_) | Ty::FloatVar(_))
    }

    pub fn is_numeric(self) -> bool {
        self.is_integral() || self.is_floating()
    }

    /// Is this the text type — the `str` a parameter without a size stands for?
    /// This build spells that type two ways and both are the same type: [`Ty::Str`]
    /// is `&str`, the two words a value has, and [`Ty::StrPointee`] is `str` itself,
    /// which is what a `?Sized` parameter's argument list carries. A question about
    /// the type rather than about a value — a `Cow`'s payload, an `impl AsRef<_>` —
    /// has to admit both, or the spelling a `?Sized` slot happens to hold answers
    /// the same question the other way. `&mut str` is deliberately not here: it is
    /// a view with a permission the payload never has.
    pub fn is_text(self) -> bool {
        matches!(self, Ty::Str | Ty::StrPointee)
    }

    /// Whether this type is an *exclusive* borrow: `&mut T` in every spelling this
    /// build has one — `&mut S`, `&mut u8`, `&mut [T]`, `&mut str`, `&mut dyn
    /// Trait`, and the open references a template holds.
    ///
    /// The answer is the pointer's own mutability word, never its pointee's: a
    /// `&mut String` and a `&mut u8` are the same kind of thing, so this asks one
    /// question rather than naming the types that have one. The two spellings that
    /// carry the word elsewhere are read as well — [`Ty::StrMut`] is `&mut str`,
    /// whose mutability is its variant, and [`Ty::Dyn`] carries `owned` beside it,
    /// where only the borrowed spelling is a reference at all.
    ///
    /// What it is asked by: `Copy`, which no exclusive borrow has (a copy of one is
    /// two live `&mut` naming one place), and the checker's "does this read move",
    /// where an exclusive borrow is read as a copy because this build reborrows
    /// nothing and a moved `&mut` would end a borrow rustc keeps alive.
    pub fn is_exclusive_borrow(self) -> bool {
        match self {
            Ty::Ref { mutable, .. }
            | Ty::PrimRef { mutable, .. }
            | Ty::AppRef { mutable, .. }
            | Ty::RefTo { mutable, .. }
            | Ty::ParamRef { mutable, .. }
            | Ty::GenRef { mutable, .. }
            | Ty::AssocRef { mutable, .. }
            // Only the reference spelling: `*mut [T]` is a raw pointer, and a raw
            // pointer is not a borrow at all — the two other spellings of one
            // (`Ty::RawPtr`, and `Ty::Slice` at `*const`) answer false here for
            // the same reason. The flag is what lets this arm say so.
            | Ty::Slice { mutable, raw: false, .. } => mutable,
            Ty::StrMut => true,
            Ty::Dyn { row, .. } => !row.owned() && row.mutable(),
            _ => false,
        }
    }
}

/// How many bytes a value of `ty` occupies, laid out as LLVM lays out an unpacked
/// struct: each member aligned, the whole rounded up to its own alignment.
///
/// **One function, because two answers would be two compilers.** The backend
/// allocates by this number and `core::mem::size_of` is a *program asking the same
/// question*: a crate that allocates `size_of::<T>()` bytes and a backend that
/// allocates `size_of(T)` have to agree, or the program writes past its own
/// buffer. It replaced three tables that had drifted apart — an allocation-size
/// table in the backend, a `size_of` in the same file that double-counted an
/// enum's tag, and a `core::mem` that answered for itself.
///
/// The builtin types are sized by their representation rather than by an `Adt`
/// row, because no registration row describes them: a `Vec` is its three words, a
/// `String` the same three, and the builtin `Option<T>` is a one-byte tag beside a
/// payload. An enum *declared in source* is an `i32` tag beside every variant's
/// payload, which `AdtLayout::members` already carries — once.
/// The width an element's value occupies, for a caller with no store: a container
/// element is the three words a `Vec` is, and every other element carries its type.
pub fn elem_size(elem: ElemTy, layouts: &[(DefId, AdtLayout)], tuples: &[Box<[Ty]>], pointees: &[Ty]) -> u64 {
    match elem.inline() {
        Some(ty) => size_of(ty, layouts, tuples, pointees),
        // A nested option is a tag beside a payload, so its width is the option's
        // own — read from the row that names it, which is the one table an element
        // cannot carry inline.
        None => match elem {
            ElemTy::Option(id) => match pointees.get(id as usize) {
                Some(inner) => size_of(*inner, layouts, tuples, pointees),
                None => 0,
            },
            // A fixed array's width is its own type's — `len` elements of the
            // element's size — which the row it was interned as names.
            ElemTy::Array(id) => match pointees.get(id as usize) {
                Some(inner) => size_of(*inner, layouts, tuples, pointees),
                None => 0,
            },
            // A raw pointer's width is its own `Ty::RawPtr` — one word, or two
            // for a pointee with no size — so the row is read rather than guessed.
            ElemTy::RawPtr { pointee, .. } => match pointees.get(pointee as usize) {
                Some(ty) => size_of(*ty, layouts, tuples, pointees),
                None => 8,
            },
            // A reference element is its row's own type — one word, or the pair a
            // `&CStr` is — and never a container: answering 24 here made
            // `Option<&T>` over a sequence element 32 bytes while both backends
            // spelled it `{ i1, ptr }`, so a copy of one read and wrote 16 bytes
            // past its own slot.
            ElemTy::RefTo(pointee) => match pointees.get(pointee as usize) {
                Some(ty) => size_of(*ty, layouts, tuples, pointees),
                None => 8,
            },
            // A slice reference is its row's own two words, on the same rule the
            // reference row above follows.
            ElemTy::Slice(row) => match pointees.get(row as usize) {
                Some(ty) => size_of(*ty, layouts, tuples, pointees),
                None => 8,
            },
            // A box's width is the box's own, not its pointee's: one address, the
            // same word a reference is. The `_ => 24` below is a container's
            // width, and a box that fell through to it would be a payload three
            // times its own size.
            ElemTy::Box(_) => 8,
            // A vector is three words whatever it holds.
            _ => 24,
        },
    }
}

/// The alignment an element's value has, on the same rule as [`elem_size`].
pub fn elem_align(elem: ElemTy, layouts: &[(DefId, AdtLayout)], tuples: &[Box<[Ty]>], pointees: &[Ty]) -> u64 {
    match elem.inline() {
        Some(ty) => align_of(ty, layouts, tuples, pointees),
        None => match elem {
            ElemTy::Option(id) => match pointees.get(id as usize) {
                Some(inner) => align_of(*inner, layouts, tuples, pointees),
                None => 1,
            },
            ElemTy::Array(id) => match pointees.get(id as usize) {
                Some(inner) => align_of(*inner, layouts, tuples, pointees),
                None => 1,
            },
            ElemTy::RawPtr { pointee, .. } => match pointees.get(pointee as usize) {
                Some(ty) => align_of(*ty, layouts, tuples, pointees),
                None => 8,
            },
            // A reference element is aligned as its row is, on `elem_size`'s rule.
            ElemTy::RefTo(pointee) => match pointees.get(pointee as usize) {
                Some(ty) => align_of(*ty, layouts, tuples, pointees),
                None => 8,
            },
            ElemTy::Slice(row) => match pointees.get(row as usize) {
                Some(ty) => align_of(*ty, layouts, tuples, pointees),
                None => 8,
            },
            ElemTy::Box(_) => 8,
            _ => 8,
        },
    }
}

/// Whether `ty` is a type with no size of its own — the one class of pointee a
/// box or a reference to it is rustc's two-word pointer.
///
/// Read from [`AdtLayout::no_size`], which the driver sets for the shipped
/// `core::ffi::CStr` and for nothing else, because rustc's body is an unsized
/// slice of `c_char` and this build's is an empty struct. Everything that asks
/// the question — the width table, both encoders, the place walk — asks it here,
/// so a reference's spelling and its width cannot disagree about one type.
pub fn no_size(ty: Ty, layouts: &[(DefId, AdtLayout)]) -> bool {
    match ty {
        Ty::Adt(def) => layouts.iter().find(|(id, _)| *id == def).is_some_and(|(_, layout)| layout.no_size),
        _ => false,
    }
}

/// A bit pattern a type's values never have, which is where `None` goes.
///
/// `at` is the byte offset of the word inside the value, `size` its width, and
/// `value` the pattern. A reference, a `Box`, a function pointer and the data
/// word of a fat pointer all leave zero — nothing points at address zero — and
/// `char` leaves every encoding at or above `0x11_0000`, of which this picks the
/// first.
///
/// The niche is the whole of the null-pointer optimisation: `Option<T>` with one
/// is `T`, `Some(v)` is `v`, `None` is that pattern, and every phase that builds,
/// tests or takes apart an option asks this one function rather than deciding for
/// itself that an option has a tag beside its payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Niche {
    pub at: u64,
    pub size: u64,
    pub value: u64,
}

impl Niche {
    /// The null data word: a thin reference, a `Box`, a function pointer, and the
    /// first word of any fat pointer or slice.
    const NULL_WORD: Niche = Niche { at: 0, size: 8, value: 0 };
}

/// The niche an element's value leaves, the question [`size_of`] asks of an
/// `Option`'s payload and codegen asks of the same value.
pub fn elem_niche(elem: ElemTy, layouts: &[(DefId, AdtLayout)]) -> Option<Niche> {
    match elem {
        // `&str`, `&[u8]` and `&dyn Trait` are a data word beside a length or a
        // table; the data word is the one that may not be null.
        ElemTy::Str | ElemTy::Bytes | ElemTy::Dyn { .. } => Some(Niche::NULL_WORD),
        ElemTy::FnPtr(_) => Some(Niche::NULL_WORD),
        // A reference *element* is an address as well — a `Vec<&T>`'s slot holds
        // one — so the option of one is that address and its `None` is the null
        // word, exactly as the `&str` and `&dyn Trait` rows above already answer.
        ElemTy::Ref { .. } | ElemTy::RefTo(_) => Some(Niche::NULL_WORD),
        // A slice payload is a data word beside its length and a box is one word
        // that owns what it addresses: both leave the null word unused, so
        // rustc's `Option<&[T]>` and `Option<Box<T>>` widths are the payload's own
        // — `None` is the word no `Box` holds.
        ElemTy::Slice(_) | ElemTy::Box(_) => Some(Niche::NULL_WORD),
        // A *borrow* of a type with no size is the data word beside a length that
        // `&str` already is, and that data word is the one which may not be null —
        // the rule the reference elements above answer with, reached here through
        // the pointee because `Option<&T>` names it that way.
        ElemTy::Adt(def) if no_size(Ty::Adt(def), layouts) => Some(Niche::NULL_WORD),
        ElemTy::Char => Some(Niche { at: 0, size: 4, value: 0x11_0000 }),
        _ => None,
    }
}

/// The niche an *option* leaves: the pattern its `None` is written as, or `None`
/// when the option is the tagged `{ i1, T }` pair.
pub fn option_niche(ty: Ty, layouts: &[(DefId, AdtLayout)]) -> Option<Niche> {
    match ty {
        Ty::Option { elem } => elem_niche(elem, layouts),
        // The sequence an adaptor named is a vector: three words, no niche.
        Ty::ChainSeq { .. } => None,
        Ty::OptRef { raw: false, .. } => Some(Niche::NULL_WORD),
        _ => None,
    }
}

#[derive(Default)]
struct LayoutMemo {
    depth: usize,
    sizes: std::collections::HashMap<Ty, u64>,
    aligns: std::collections::HashMap<Ty, u64>,
}

thread_local! {
    static LAYOUT_MEMO: std::cell::RefCell<LayoutMemo> = std::cell::RefCell::new(LayoutMemo::default());
}

struct LayoutMemoGuard;

impl Drop for LayoutMemoGuard {
    fn drop(&mut self) {
        LAYOUT_MEMO.with(|memo| {
            memo.borrow_mut().depth -= 1;
        });
    }
}

fn layout_memo_scope() -> LayoutMemoGuard {
    LAYOUT_MEMO.with(|memo| {
        let mut memo = memo.borrow_mut();
        if memo.depth == 0 {
            memo.sizes.clear();
            memo.aligns.clear();
        }
        memo.depth += 1;
    });
    LayoutMemoGuard
}

pub fn size_of(ty: Ty, layouts: &[(DefId, AdtLayout)], tuples: &[Box<[Ty]>], pointees: &[Ty]) -> u64 {
    let _memo = layout_memo_scope();
    if let Some(value) = LAYOUT_MEMO.with(|memo| memo.borrow().sizes.get(&ty).copied()) {
        return value;
    }
    let value = match ty {
        Ty::Unit | Ty::Never => 0,
        Ty::Bool => 1,
        Ty::Char => 4,
        Ty::Int(int) => (int.bits() / 8).max(1) as u64,
        Ty::Float(FloatTy::F32) => 4,
        Ty::Float(FloatTy::F64) => 8,
        // A reference to a type with no size is wide: rustc's `&CStr` is a data
        // pointer beside a length, 16 bytes, and `&T` of a sized type stays one
        // word. The width is the same rule both encoders spell the pair with.
        Ty::Ref { def, .. } => match no_size(Ty::Adt(def), layouts) {
            true => 16,
            false => 8,
        },
        // The same rule for a raw pointer: rustc's `*const CStr` is wide, and so is
        // `*const dyn Trait` — an object as the pointee has no size either, so the
        // pointer is the fat pair its own type is.
        Ty::RawPtr { elem, .. } => match elem.inline() {
            // `*const dyn Trait` points at a value with no size and is the pair.
            // `*const Box<dyn Trait>` points at a *sized* two-word value, so it is
            // the one word every address of a place is; the element's `owned` word
            // is what tells the two apart (`ptr::addr_of!` of a `Box<dyn Trait>`
            // field is what needs it).
            Some(Ty::Dyn { row, .. }) => {
                if row.owned() {
                    8
                } else {
                    16
                }
            }
            Some(pointee) if no_size(pointee, layouts) => 16,
            _ => 8,
        },
        // A smart pointer's own row: the pointee table says whether the thing it
        // holds has a size, and one that does not is the pair of words a reference
        // to it is.
        Ty::Ptr(pointee) => match pointees.get(pointee as usize).copied() {
            Some(Ty::DynPointee { .. } | Ty::StrPointee) => 16,
            _ => 8,
        },
        Ty::PrimRef { .. }
        | Ty::RefTo { .. }
        | Ty::Box(_)
        | Ty::FnPtr(_)
        | Ty::FnItem(_)
        | Ty::Closure(_) => 8,
        // `Box<T>` where `T` has no size is the pair rustc's is: an address beside
        // the pointee's length, 16 bytes at alignment 8 — the same two words
        // `&CStr` already measures, which is what lets a dereference of one be the
        // reference of the other.
        Ty::BoxUnsized(_) => 16,
        // `Option<&T>` *is* the reference its payload is: `None` is that payload's
        // unused word, so nothing is added beside it and the width is the payload's
        // own — one word for a sized pointee, the data word beside a length for one
        // with no size. A raw pointer is the one exception (`*const T::null()` is a
        // value), and it keeps its tag.
        Ty::OptRef { raw: true, .. } => 16,
        Ty::OptRef { elem, mutable, .. } => {
            size_of(Ty::optref_payload(elem, mutable, false), layouts, tuples, pointees)
        }
        // A trait object is the pair `{data, vtable}`, the two words a slice is
        // with a table where the length sits. A boxed slice is the same pair with
        // the allocation's address where the vtable sits: rustc's `Box<[T]>` is
        // 16 bytes whatever its element, which is the width this variant exists to
        // carry without a pointee-table lookup.
        Ty::Slice { .. } | Ty::Str | Ty::StrMut | Ty::Dyn { .. } | Ty::BoxSlice { .. } | Ty::BoxStr => 16,
        // `str` has no size at all — that is what an unsized type means, and it is
        // what the `Sized` rule at a call refuses. Nothing sizes one: it reaches
        // no layout and no codegen, only the substitution that turns `&T` at
        // `T = str` back into a reference. A trait object's type is the same
        // shape of nothing: the value's width is the vtable's, and an impl's self
        // type reaches no layout — only the receiver registration that turns its
        // `&self` into the two-word object.
        Ty::StrPointee | Ty::DynPointee { .. } | Ty::SlicePointee { .. } => 0,
        Ty::Vec { .. } | Ty::ChainSeq { .. } | Ty::String => 24,
        Ty::Array { elem, len } => elem_size(elem, layouts, tuples, pointees).saturating_mul(len),
        // The builtin `Option<T>` is `T` when `T` leaves a bit pattern unused — a
        // reference, a `Box`, a function pointer, a `char` — because `None` can be
        // that pattern; otherwise it is `{ i1, T }`, a one-byte tag at the
        // payload's alignment, which is 2 bytes for an `Option<u8>`.
        Ty::Option { elem } => match elem_niche(elem, layouts) {
            Some(_) => elem_size(elem, layouts, tuples, pointees),
            None => {
                let align = elem_align(elem, layouts, tuples, pointees).max(1);
                let at = 1u64.next_multiple_of(align);
                (at + elem_size(elem, layouts, tuples, pointees)).next_multiple_of(align)
            }
        },
        Ty::Adt(def) => match layouts.iter().find(|(id, _)| *id == def).map(|(_, layout)| layout) {
            // `members()` carries an enum's tag as its first member, so the layout
            // is walked exactly as it is declared and the tag is counted once.
            // A union is the size of its largest field, rounded up to the widest
            // alignment any of them asks for: `union U { a: [u16; 3], b: u64 }` is
            // 8 bytes at alignment 8, and the three-byte array's tail padding is
            // what the rounding adds.
            Some(layout) if layout.union => {
                let mut size = 0u64;
                let mut align = layout.align.max(1);
                for member in layout.members(layouts, tuples, pointees) {
                    align = align.max(align_of(member, layouts, tuples, pointees).max(1));
                    size = size.max(size_of(member, layouts, tuples, pointees));
                }
                size.next_multiple_of(align)
            }
            Some(layout) => {
                let mut offset = 0u64;
                // `#[repr(align(N))]` is a floor on the whole aggregate's
                // alignment, so it pads the tail as a member of that alignment
                // would: `struct A { v: u8 }` under `align(16)` is 16 bytes here
                // exactly as it is in rustc.
                let mut align = layout.align.max(1);
                for member in layout.members(layouts, tuples, pointees) {
                    let member_align = align_of(member, layouts, tuples, pointees).max(1);
                    align = align.max(member_align);
                    offset = offset.next_multiple_of(member_align) + size_of(member, layouts, tuples, pointees);
                }
                offset.next_multiple_of(align)
            }
            None => 0,
        },
        // A tuple is laid out exactly as the anonymous struct rustc lowers it to:
        // each element at its own alignment, the whole rounded up to the widest.
        // `(u128, u64)` is 24 bytes at alignment 16, which is the layout that lets
        // a `u128` field and a `[u8; 16]` in a tuple agree with rustc.
        Ty::Tuple(index) => match tuples.get(index as usize) {
            Some(elements) => {
                let mut offset = 0u64;
                let mut align = 1u64;
                for member in elements.iter() {
                    let member_align = align_of(*member, layouts, tuples, pointees).max(1);
                    align = align.max(member_align);
                    offset = offset.next_multiple_of(member_align) + size_of(*member, layouts, tuples, pointees);
                }
                offset.next_multiple_of(align)
            }
            None => 0,
        },
        // A projection is replaced by its binding before codegen: it is here for the
        // same reason the other open types are, so a body that reaches this with one
        // reads a word rather than failing to compile this table.
        Ty::IntVar(_)
        | Ty::FloatVar(_)
        | Ty::Param(_)
        | Ty::App(_)
        | Ty::GenVar(_)
        | Ty::ArrayParam { .. }
        | Ty::Const(_)
        | Ty::ConstParam(_) => 8,
        Ty::ParamRef { .. } | Ty::GenRef { .. } | Ty::AppRef { .. } => 8,
        Ty::Assoc(_) | Ty::AssocRef { .. } => 8,
        // An opaque type is settled to its concrete tail type before any
        // layout is taken of it; an unsettled one reads a word here exactly
        // as the other open types do, and no checked body may carry one on.
        Ty::Opaque(_) => 8,
    };
    LAYOUT_MEMO.with(|memo| {
        memo.borrow_mut().sizes.insert(ty, value);
    });
    value
}

/// How much a value of `ty` has to be aligned: an aggregate is as aligned as its
/// most aligned member, and a reference, a pointer and a function is a word.
pub fn align_of(ty: Ty, layouts: &[(DefId, AdtLayout)], tuples: &[Box<[Ty]>], pointees: &[Ty]) -> u64 {
    let _memo = layout_memo_scope();
    if let Some(value) = LAYOUT_MEMO.with(|memo| memo.borrow().aligns.get(&ty).copied()) {
        return value;
    }
    let value = match ty {
        Ty::Unit | Ty::Never => 1,
        Ty::Bool => 1,
        Ty::Char => 4,
        Ty::Int(int) => (int.bits() / 8).max(1) as u64,
        Ty::Float(FloatTy::F32) => 4,
        Ty::Float(FloatTy::F64) => 8,
        Ty::Array { elem, .. } => elem_align(elem, layouts, tuples, pointees).max(1),
        Ty::Option { elem } => elem_align(elem, layouts, tuples, pointees).max(1),
        // A slice has no size of its own, but it has an alignment: its element's,
        // exactly as `[T; N]` and `str` (`align 1`) do.
        Ty::SlicePointee { elem } => elem_align(elem, layouts, tuples, pointees).max(1),
        Ty::Adt(def) => match layouts.iter().find(|(id, _)| *id == def).map(|(_, layout)| layout) {
            Some(layout) if layout.union => layout
                .members(layouts, tuples, pointees)
                .iter()
                .map(|member| align_of(*member, layouts, tuples, pointees).max(1))
                .max()
                .unwrap_or(1)
                .max(layout.align),
            Some(layout) => layout
                .members(layouts, tuples, pointees)
                .iter()
                .map(|member| align_of(*member, layouts, tuples, pointees).max(1))
                .max()
                .unwrap_or(1)
                .max(layout.align),
            None => 1,
        },
        // An aggregate is as aligned as its most aligned member, and a tuple is one.
        Ty::Tuple(index) => match tuples.get(index as usize) {
            Some(elements) => {
                elements.iter().map(|member| align_of(*member, layouts, tuples, pointees).max(1)).max().unwrap_or(1)
            }
            None => 1,
        },
        _ => 8,
    };
    LAYOUT_MEMO.with(|memo| {
        memo.borrow_mut().aligns.insert(ty, value);
    });
    value
}

/// The size a payload occupies when its fields are stored in `order`, each at its
/// own alignment with the whole rounded up to the widest.
fn ordered_size(fields: &[Ty], order: &[u32], layouts: &[(DefId, AdtLayout)], tuples: &[Box<[Ty]>], pointees: &[Ty]) -> u64 {
    let mut offset = 0u64;
    let mut align = 1u64;
    for field in order {
        let ty = fields[*field as usize];
        let field_align = align_of(ty, layouts, tuples, pointees).max(1);
        align = align.max(field_align);
        offset = offset.next_multiple_of(field_align) + size_of(ty, layouts, tuples, pointees);
    }
    offset.next_multiple_of(align)
}

/// The size a tuple has in this build's declaration order and the size rustc's
/// alignment order gives it.
///
/// A tuple is a `repr(Rust)` struct whose fields are numbered, so rustc reorders
/// its elements by alignment exactly as it reorders a struct's fields: `(u8, u64,
/// u16)` is 16 bytes there and 24 here, and `[T; N]`, `Vec<T>` and any field of
/// `T` put every later element 8 bytes out. This build lays a tuple out in
/// declaration order and reads it back the same way, so the only observable that
/// disagrees is `size_of` — which is why the call refuses on a tuple whose two
/// orders differ, and answers on one whose two orders agree (`(u8, u64)` is 16
/// either way).
pub fn tuple_sizes(elements: &[Ty], layouts: &[(DefId, AdtLayout)], tuples: &[Box<[Ty]>], pointees: &[Ty]) -> (u64, u64) {
    let declared: Vec<u32> = (0..elements.len() as u32).collect();
    let mut reordered = declared.clone();
    reordered.sort_by_key(|element| core::cmp::Reverse(align_of(elements[*element as usize], layouts, tuples, pointees)));
    let ours = ordered_size(elements, &declared, layouts, tuples, pointees);
    let rustc = ordered_size(elements, &reordered, layouts, tuples, pointees);
    (ours, rustc)
}

/// Whether a tuple's declaration-order size is a size rustc never gives it.
pub fn tuple_size_disagrees(elements: &[Ty], layouts: &[(DefId, AdtLayout)], tuples: &[Box<[Ty]>], pointees: &[Ty]) -> bool {
    let (ours, rustc) = tuple_sizes(elements, layouts, tuples, pointees);
    ours != rustc
}

/// Whether a type holds, anywhere by value, a tuple whose repr(Rust) size this
/// build's declaration-ordered layout gets wrong. `Option<T>` and an array hold
/// their element in place, and a struct this build reorders is still sized from
/// its fields' sizes, so the walk goes through all of them; a reference, a pointer
/// and a `Vec` hold an address and stop it.
pub fn size_disagrees_with_rustc(ty: Ty, layouts: &[(DefId, AdtLayout)], tuples: &[Box<[Ty]>], pointees: &[Ty]) -> bool {
    match ty {
        Ty::Tuple(index) => match tuples.get(index as usize) {
            Some(elements) => {
                tuple_size_disagrees(elements, layouts, tuples, pointees)
                    || elements.iter().any(|element| size_disagrees_with_rustc(*element, layouts, tuples, pointees))
            }
            None => false,
        },
        Ty::Array { elem, .. } => size_disagrees_with_rustc(elem_ty_inline(elem, pointees), layouts, tuples, pointees),
        Ty::Option { elem } => size_disagrees_with_rustc(elem_ty_inline(elem, pointees), layouts, tuples, pointees),
        Ty::Adt(def) => match layouts.iter().find(|(id, _)| *id == def).map(|(_, layout)| layout) {
            Some(layout) if layout.union => false,
            Some(layout) => layout
                .variants
                .iter()
                .flat_map(|variant| variant.fields.iter())
                .any(|field| size_disagrees_with_rustc(*field, layouts, tuples, pointees)),
            None => false,
        },
        _ => false,
    }
}

/// The type an element is when it is a type at all: `Option<T>`'s and an array's
/// element is an [`ElemTy`], which carries the container-only members this build
/// sizes separately.
fn elem_ty_inline(elem: ElemTy, pointees: &[Ty]) -> Ty {
    match elem.inline() {
        Some(ty) => ty,
        None => match elem {
            ElemTy::Option(id) => pointees.get(id as usize).copied().unwrap_or(Ty::Unit),
            // A box's row is its pointee, so the type is a `Box` over the row —
            // one address, and the walk above stops at it like any other.
            ElemTy::Box(pointee) => Ty::Box(pointee),
            _ => Ty::Unit,
        },
    }
}

/// One function's signature: what a call is checked against, and what codegen
/// declares. Built by registration, before any body is checked, which is what
/// makes a call to a later item and a recursive call both ordinary.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FnSig {
    pub params: Vec<Ty>,
    pub ret: Ty,
    /// Whether the pointer was written `unsafe fn(..)`. It is part of the type:
    /// a call through one needs a block, a safe function pointer coerces into it,
    /// and it does not coerce back. A function *item*'s registered signature is
    /// never unsafe — its own def row carries that bit — so only a pointer's
    /// signature reports `true` here.
    pub unsafety: bool,
}

/// Which of the three call traits a closure implements. It is inferred from what
/// the body does to the captures: reading them is `Fn`, writing one is `FnMut`,
/// moving one out is `FnOnce`. rustc's lattice is the same, and a bound is
/// satisfied when the closure's own kind is at least as strong.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CallKind {
    Fn,
    FnMut,
    FnOnce,
}

impl CallKind {
    pub fn name(self) -> &'static str {
        match self {
            CallKind::Fn => "Fn",
            CallKind::FnMut => "FnMut",
            CallKind::FnOnce => "FnOnce",
        }
    }

    /// Whether a closure of this kind satisfies a bound naming `bound`.
    pub fn satisfies(self, bound: CallKind) -> bool {
        match bound {
            CallKind::Fn => self == CallKind::Fn,
            CallKind::FnMut => matches!(self, CallKind::Fn | CallKind::FnMut),
            CallKind::FnOnce => true,
        }
    }
}

/// One value a closure captured: its type, and whether the environment holds the
/// value itself or the address of the place it came from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Capture {
    pub ty: Ty,
    pub by_ref: bool,
    /// Whether a `&mut` capture was needed, which is what makes the closure
    /// `FnMut` rather than `Fn`.
    pub mutable: bool,
}

/// One closure expression: the function its body was lowered into, the signature
/// a call to it is checked against, and the environment its captures form.
///
/// The environment is a real ADT — its fields are the captures — so a capture is
/// an ordinary place projection and codegen lays it out like any struct. The
/// closure *value* is the pair `{ shim, environment }`, which is why a closure is
/// not an [`crate::AdtDef`]: no source can name it.
#[derive(Clone, Debug)]
pub struct ClosureRow {
    /// The function the closure's body lives in: the first parameter is the
    /// environment, and only when there is one.
    pub shim: DefId,
    /// The environment's def, zero while the body is still being checked.
    pub env: DefId,
    pub sig: FnSig,
    pub kind: CallKind,
    pub captures: Vec<Capture>,
    /// The source name for diagnostics (`closure@1:9`), never a symbol.
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TyData {
    pub kind: TyKind,
    pub arg0: TyId,
    pub arg1: TyId,
    pub def: DefId,
}

#[derive(Clone, Debug, Default)]
pub struct ImplRow {
    pub self_ty: TyId,
    pub trait_ty: TyId,
    pub span_lo: BytePos,
    pub file: FileId,
    /// The def of the `impl` block itself, which is the row a method's parent
    /// points at. Zero when the impl was registered without a block def.
    pub def: DefId,
}

/// One vtable this crate emits: the dispatch table for `dyn Trait` over one
/// concrete type.
///
/// The layout is this backend's own and nothing outside it reads a table, so it
/// is written down here rather than inferred from a comment in the backend:
///
/// | slot | holds |
/// | --- | --- |
/// | 0 | the concrete type's drop glue, then the release of its allocation — one
/// |   | function per (concrete type, trait) pair, and it always ends in `free` |
/// | 1..=n | the flattened trait methods, in [`VTableRow::methods`]' order |
///
/// Slot 0 is what makes a `Box<dyn Trait>` droppable where the concrete type is
/// not known: the value carries its table, so the drop site loads slot 0 and
/// calls it rather than naming the type. The allocation is always released by
/// that call — the dropper does not ask whether the object owns its value,
/// because only an owning object's drop site calls it at all: an `&dyn` receiver
/// is a borrow, so nothing drops it and slot 0 goes uncalled.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct VTableRow {
    /// The trait the object's type named (`dyn Trait`'s `Trait`), which is what
    /// a reader asking "which trait is this a table of" wants.
    pub trait_def: DefId,
    /// The concrete type the table is for — the pointee behind the borrow that
    /// was unsized into the object. It is the type whose glue slot 0 runs.
    ///
    /// It is a [`Ty`] rather than a [`DefId`] because the borrows that reach an
    /// object are not all of a struct this crate declares: `&mut String` is
    /// `Ty::String` behind a [`Ty::RefTo`], a primitive is `Ty::Int` behind a
    /// [`Ty::PrimRef`], and the impl the entries name is looked up by head like
    /// any other (`impl fmt::Write for String` is a row this build carries).
    pub concrete: Ty,
    /// One entry per flattened method, in vtable order: the trait's own methods
    /// in declaration order, then each supertrait's depth first, in the order
    /// its bound was written. Each entry is the impl's method instantiated at
    /// `concrete`, so a generic impl's entry is the clone a direct call reaches.
    pub methods: Vec<DefId>,
}

/// Whether a declaration introduces a struct or an enum. Both are one
/// [`AdtDef`] with one or more variants: a struct is the degenerate case, one
/// variant whose fields are the struct's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AdtKind {
    Struct,
    Enum,
    /// A `union`: every field starts at offset 0, the type is as large as its
    /// largest field, and reading a field is the caller's promise that that
    /// field is the one live in the bytes.
    Union,
}

/// One `static`'s compile-time initialiser, as a value tree.
///
/// A `static`'s initialiser is evaluated where it is declared, not where it is
/// read: the value it starts with is data in the object, and every body that
/// names the static reads that one place. The tree is untyped — the declared
/// [`Ty`](crate::Ty) and the type's layout say where each part goes — so an
/// aggregate is its fields in declaration order, exactly as codegen lays them
/// out.
#[derive(Clone, Debug, PartialEq)]
pub enum ConstData {
    /// An integer as its **bit pattern**, with the type it was written or coerced
    /// at: `i128` cannot say whether `-1` is `u32::MAX`, and a folded value that
    /// cannot say makes `>>`, `/`, `%` and `<` guess.
    Int(i128, IntTy),
    Bool(bool),
    Char(u32),
    Unit,
    /// A struct's fields in declaration order, a tuple's elements, an array's.
    Agg(Vec<ConstData>),
    /// An enum value: the variant's index, then that variant's payload in
    /// declaration order.
    Variant(u32, Vec<ConstData>),
    /// `[value; len]`: one value repeated.
    Repeat(Box<ConstData>, u64),
    /// `Option<T>`: the payload when the tag is set. `Option` is a builtin here
    /// rather than a declared enum, so its value is its own node: an `i1` and the
    /// payload's bytes.
    Option(Option<Box<ConstData>>),
    /// A float literal, as its value. How it is spelled is the *type's* answer —
    /// an `f32` is four bytes of `(value as f32)` and an `f64` eight of
    /// `value` — so the value stays the number the literal wrote and each
    /// emitter takes the bits its own type lays out. A table of them is what
    /// `serde_json`'s `static POW10: [f64; 309]` is, and no integer can stand in
    /// for one: the bit pattern of `1e100` as a `u128` is not a number any
    /// reader of the object would recover.
    Float(f64),
    /// The bytes of a string or byte-string literal. How they are spelled is the
    /// *type's* answer — a `&str` is the array's address beside its length, a
    /// `[u8; N]` is the bytes themselves, a `&[u8]` / `&[u8; N]` is an address —
    /// so the value stays the bytes and the emitter places them.
    Bytes(Vec<u8>),
    /// A function's address: `static S: fn() -> u8 = f;`. The value is a symbol
    /// the linker relocates, not a byte pattern this evaluation can write — a
    /// number here would be an address that is wrong at link time — so it stays a
    /// `DefId` until the emitter places a `ptr` relocation to the function's own
    /// symbol.
    FnAddr(DefId),
}

/// One `static` with real storage: its declared type and the value it is
/// initialised with.
#[derive(Clone, Debug)]
pub struct Global {
    /// The item behind the storage. For a promoted temporary this is `0` and
    /// names nothing: there is no source item, only a `&` on a constant value.
    pub def: DefId,
    pub ty: Ty,
    /// The value the storage starts with. A `static`'s row shares the fold the
    /// resolver already holds: one table written once is one copy in memory, and
    /// every body that reads the name reads it through this handle.
    pub value: std::rc::Rc<ConstData>,
    /// A **promoted** temporary: a constant value a `&` borrow put in read-only
    /// data rather than a frame, which is what makes that reference `'static`.
    /// It is the row's own index plus one, so two promotions of the same value
    /// are two places, and `0` is a `static` the source declared.
    pub promoted: u32,
}

#[derive(Clone, Debug)]
pub struct FieldDef {
    /// The field's name: `None` for a tuple field, which is reached by index.
    pub name: Option<String>,
    pub ty: Ty,
    pub span: Span,
    /// How far outside its own module the field may be read. A private field read
    /// from another module is rustc's E0616.
    pub vis: FieldVis,
}

/// A field's visibility, as far as a privacy check reads it.
///
/// The frontend's own `Vis` cannot be carried here — the store sits below the
/// syntax crate — and the path in `pub(in …)` is refused where it is declared, so
/// four variants are the whole surface a field can have.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum FieldVis {
    #[default]
    Private,
    Public,
    Crate,
    Super,
}

#[derive(Clone, Debug)]
pub struct VariantDef {
    pub name: String,
    pub fields: Vec<FieldDef>,
    /// Whether the variant was written with parentheses — `A()` is a callable
    /// constructor of zero fields, `A` is a value — which is what decides whether
    /// `A()` in an expression is a call or an error.
    pub tuple: bool,
    /// Whether the variant was written with braces. A struct variant has no name in
    /// the value namespace at all, and only `V { … }` patterns it.
    pub named: bool,
    /// The tag value this variant is written as: the declared discriminant
    /// (`A = 7`), or the previous variant's value plus one. It is what an enum
    /// value holds in its tag, what `E::A as u8` answers and what a `match`
    /// compares — so it is the one place the two could disagree.
    pub value: i128,
}

/// One struct or enum declaration, after registration resolved its field types.
#[derive(Clone, Debug)]
pub struct AdtDef {
    pub name: String,
    pub kind: AdtKind,
    pub variants: Vec<VariantDef>,
    /// Whether `#[repr(transparent)]` asks for the layout of the one field with a
    /// size, rather than a layout built from the fields themselves.
    pub transparent: bool,
    /// Whether `#[repr(C)]` asks for the fields in declaration order. It is the one
    /// layout attribute this build already produced, and rustc's default
    /// representation — which reorders by alignment — must not touch it.
    pub c_order: bool,
    /// Whether the declaration wrote `#[non_exhaustive]`: a type a *dependent* may
    /// neither build with a struct literal (`E0639`) nor match without a wildcard
    /// arm (`E0004`). The attribute says nothing inside the crate that wrote it,
    /// which is why it is a fact about the declaration and not about the layout.
    pub non_exhaustive: bool,
    /// The alignment `#[repr(align(N))]` asks for, or 0 for the natural one.
    ///
    /// rustc reads `align(N)` as a floor on the type's alignment: the value is
    /// placed on an N-byte boundary whatever its fields would have asked for.
    /// Nothing here places a value, so the promise shows up in the two places a
    /// program can read a layout: `align_of` and `size_of`, and through them the
    /// containers the type is a member of.
    pub align: u64,
}

impl AdtDef {
    /// The one variant of a struct.
    pub fn sole_variant(&self) -> Option<&VariantDef> {
        match self.kind {
            AdtKind::Struct | AdtKind::Union => self.variants.first(),
            AdtKind::Enum => None,
        }
    }

    pub fn field(&self, variant: u32, index: u32) -> Option<&FieldDef> {
        self.variants.get(variant as usize)?.fields.get(index as usize)
    }

    /// The logical field index a name or tuple position names, within one variant.
    pub fn field_index(&self, variant: u32, name: &FieldName) -> Option<u32> {
        let variant = self.variants.get(variant as usize)?;
        match name {
            FieldName::Named(name) => variant
                .fields
                .iter()
                .position(|field| field.name.as_deref() == Some(name.as_str()))
                .map(|i| i as u32),
            FieldName::Index(index) => match (variant.fields.get(*index as usize), variant.fields.first()) {
                // A tuple field is only addressable on a tuple-shaped variant; on
                // a named one `.0` is rustc's "no field `0` on type".
                (Some(field), _) if field.name.is_none() => Some(*index),
                _ => None,
            },
        }
    }
}

/// How a field is named in source: `.x` or `.0`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum FieldName {
    Named(String),
    Index(u32),
}

impl FieldName {
    pub fn describe(&self) -> String {
        match self {
            FieldName::Named(name) => name.clone(),
            FieldName::Index(index) => index.to_string(),
        }
    }
}

/// One variant's payload, laid out in the ADT's LLVM struct: `first` is the LLVM
/// field index of its field 0, and `fields` are the payload types in **declaration
/// order** — a projection names a field by its declared index, and the order its
/// bytes occupy the struct's slots is [`AdtLayout::member_order`].
#[derive(Clone, Debug, Default)]
pub struct VariantLayout {
    pub first: u32,
    pub fields: Vec<Ty>,
    /// The tag value this variant's value carries, which is its declared
    /// discriminant rather than its position.
    pub tag: i128,
}

/// An ADT's layout, computed once at registration and read by type checking (to
/// turn a field into a place), by MIR (to project) and by codegen (to declare the
/// LLVM struct). It is the one place the two shapes agree, so it is the one place
/// a disagreement could hide.
///
/// A struct is its fields and nothing else. An enum is an `i32` tag followed by
/// every variant's payload, one variant's worth live at a time: waste in space, and
/// the simplest thing that is correct without a union type or a bitcast.
/// The inherent method a derived order writes for a table or a sort to call:
/// `fn name(&self, other: &S) -> i64`, answering -1, 0 or 1. The derive in
/// `busty-driver` writes it and the checker reads it by this name, so the two
/// hold one spelling. It does not start with `__busty_`: that prefix makes a def
/// an intrinsic, which the backend emits itself or refuses at emission.
pub const KEY_CMP: &str = "busty_key_cmp";

/// The inherent methods a derived `Hash` and a derived `Eq` leave behind, so the
/// hash table can tell a key whose bytes *are* its value **and** whose equality and
/// hash are the ones the byte comparison stands for, from a key that merely happens
/// to have a padding-free layout.
///
/// This is the difference between a table and a wrong table: byte equality is the
/// *derived* `PartialEq` over the fields and nothing else, so a key with no `Eq`, or
/// with one written by hand that compares fewer fields, must not be admitted by it.
/// rustc refuses such a key with `E0599` at the first `insert` (`doesn't satisfy
/// `Point: Eq` or `Point: Hash``); this build refuses the map by name, which the
/// compiler corpus's `hashmap_struct_key` row pins.
pub const KEY_EQ: &str = "busty_key_eq_marker";
pub const KEY_HASH: &str = "busty_key_hash_marker";

#[derive(Clone, Debug, Default)]
pub struct AdtLayout {
    pub has_tag: bool,
    /// Whether this is a union: its fields all start at offset 0 and its LLVM
    /// type is the byte array [`Self::members`] does not describe.
    pub union: bool,
    pub variants: Vec<VariantLayout>,
    /// Whether rustc's default representation reorders the payload: true for every
    /// shape whose declaration wrote no layout, false for `#[repr(C)]`, for a
    /// `#[repr(transparent)]` struct (which is its one sized field and has nothing
    /// to reorder) and for a union (whose fields all start at offset 0).
    ///
    /// The order itself is derived, never stored: [`Self::member_order`] sorts by
    /// alignment from the field types as they are now, so an instantiation
    /// substituted after this row was written is laid out from its settled fields
    /// rather than from a cached order the substitution invalidated.
    pub reorder: bool,
    /// A floor on the type's alignment from `#[repr(align(N))]`, or 0 for none.
    /// The members decide the rest, so an aggregate is as aligned as the widest of
    /// the two.
    pub align: u64,
    /// Whether the type's body has no size: rustc's `core::ffi::CStr` is the one,
    /// and a reference to it is a wide pointer.
    ///
    /// The front end cannot declare a struct whose body is unsized, so the
    /// prelude's `CStr` is marked here by the driver once the prelude is
    /// classified. What it changes is the width of a pointer to it: rustc's `&CStr`
    /// is data and length, 16 bytes, where `&T` of a sized type is 8.
    pub no_size: bool,
}

impl AdtLayout {
    pub fn is_zst(&self) -> bool {
        !self.has_tag && self.variants.iter().all(|variant| variant.fields.iter().all(|ty| *ty == Ty::Unit))
    }

    /// The order one variant's fields occupy the type's slots, as indices into
    /// [`VariantLayout::fields`] (which stays in declaration order).
    ///
    /// rustc's default representation sorts a payload's fields by descending
    /// alignment so that padding is minimal, and this is that rule; ties keep
    /// declaration order, which changes no offset. Verified against rustc 1.99 over
    /// 7,380 shapes of primitive widths 1 to 16: this rule reproduces its
    /// `size_of` and `align_of` on all of them, while declaration order misses
    /// 2,378. `#[repr(C)]`, `#[repr(transparent)]` and a union are already
    /// declaration-ordered and answer the identity.
    pub fn member_order(
        &self,
        variant: u32,
        layouts: &[(DefId, AdtLayout)],
        tuples: &[Box<[Ty]>],
        pointees: &[Ty],
    ) -> Vec<u32> {
        let _memo = layout_memo_scope();
        let Some(payload) = self.variants.get(variant as usize) else { return Vec::new() };
        let mut order: Vec<u32> = (0..payload.fields.len() as u32).collect();
        // One field has no order to decide, which is most of the structs a program
        // and this compiler's own prelude carry.
        if self.reorder && payload.fields.len() > 1 {
            order.sort_by_key(|field| {
                core::cmp::Reverse(align_of(payload.fields[*field as usize], layouts, tuples, pointees))
            });
        }
        order
    }

    /// The slot `field` (a declared index) occupies in the type's LLVM struct,
    /// counted inside its variant.
    fn slot_in_variant(
        &self,
        variant: u32,
        field: u32,
        layouts: &[(DefId, AdtLayout)],
        tuples: &[Box<[Ty]>],
        pointees: &[Ty],
    ) -> Option<u32> {
        self.member_order(variant, layouts, tuples, pointees).iter().position(|declared| *declared == field).map(|at| at as u32)
    }

    /// Whether a field occupies an LLVM slot. `()` occupies one, of type `{}`: a
    /// generic template lays a parameter out as a slot, and dropping the slot in
    /// the instantiation that binds it to `()` would move every payload after it
    /// one member back — `Result<(), E>`'s error would be read one past the end of
    /// the struct, because the index comes from the template and the type from the
    /// instantiation. A zero-sized member costs no bytes and keeps the two in step.
    fn has_slot(_ty: Ty) -> bool {
        true
    }

    /// The LLVM struct index of a payload field. The tag is index 0 when there is
    /// one, so a struct's field `i` sits at `first + i` while its declaration and
    /// its repr(Rust) order are the same, and at the position
    /// [`Self::member_order`] gives it otherwise: `struct S { a: u8, b: u64, c:
    /// u16 }` declares `b` second and stores it first. A `()` field has no slot and
    /// answers `None`, the same as a field past the end.
    pub fn llvm_index(
        &self,
        variant: u32,
        field: u32,
        layouts: &[(DefId, AdtLayout)],
        tuples: &[Box<[Ty]>],
        pointees: &[Ty],
    ) -> Option<u32> {
        let payload = self.variants.get(variant as usize)?;
        let ty = *payload.fields.get(field as usize)?;
        // Every union field lives at offset 0, so the index that identifies one is
        // its position in the declaration rather than a slot in a struct: the
        // backend reads it as "which field this place names", and looks the type
        // up by it.
        if self.union {
            return Some(field);
        }
        if !Self::has_slot(ty) {
            return None;
        }
        Some(payload.first + self.slot_in_variant(variant, field, layouts, tuples, pointees)?)
    }

    /// The type at one LLVM struct index: `None` is the tag itself, or an index no
    /// field occupies.
    pub fn field_ty(
        &self,
        llvm_index: u32,
        layouts: &[(DefId, AdtLayout)],
        tuples: &[Box<[Ty]>],
        pointees: &[Ty],
    ) -> Option<Ty> {
        let mut index = llvm_index;
        if self.has_tag {
            if index == 0 {
                return None;
            }
            index -= 1;
        }
        for (variant, payload) in self.variants.iter().enumerate() {
            let order = self.member_order(variant as u32, layouts, tuples, pointees);
            if (index as usize) < order.len() {
                return Some(payload.fields[order[index as usize] as usize]);
            }
            index -= order.len() as u32;
        }
        None
    }

    /// The type a **declared** field index names: the field's position in the
    /// declaration, which is what a place's `Field` projection carries out of
    /// `field_index`. Distinct from [`Self::field_ty`], which reads an index into
    /// the struct's members — the two answer the same field only when repr(Rust)
    /// left the declaration in order, and `struct S { a: u8, b: u64 }` is where
    /// they part.
    pub fn declared_field_ty(&self, field: u32) -> Option<Ty> {
        let payload = self.variants.first()?;
        let ty = *payload.fields.get(field as usize)?;
        Self::has_slot(ty).then_some(ty)
    }

    /// Every LLVM struct member's type, the tag included, in the order the members
    /// occupy the struct: a declaration-ordered payload for `#[repr(C)]` and a
    /// union, and rustc's repr(Rust) order for the rest.
    pub fn members(&self, layouts: &[(DefId, AdtLayout)], tuples: &[Box<[Ty]>], pointees: &[Ty]) -> Vec<Ty> {
        let mut members = Vec::new();
        if self.has_tag {
            members.push(Ty::Int(IntTy::I32));
        }
        for (variant, payload) in self.variants.iter().enumerate() {
            for field in self.member_order(variant as u32, layouts, tuples, pointees) {
                let ty = payload.fields[field as usize];
                if Self::has_slot(ty) {
                    members.push(ty);
                }
            }
        }
        members
    }
}


/// A truncation point: what `store.truncate(mark)` returns to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Mark(u64);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Counts {
    pub files: u32,
    pub defs: u32,
    pub hir: u32,
    pub bodies: u32,
    pub types: u32,
    pub strings: u32,
    pub impls: u32,
}

#[derive(Default)]
pub struct Store {
    pub files: Vec<(String, u32)>,
    pub defs: Vec<DefRow>,
    pub hir: Vec<HirNode>,
    pub bodies: Vec<BodyData>,
    pub types: Vec<TyData>,
    pub impls: Vec<ImplRow>,
    /// Every closure expression, by [`Ty::Closure`]'s index.
    pub closures: Vec<ClosureRow>,
    /// The pointee of every [`Ty::Ptr`]: the captured places an environment holds
    /// and the environments themselves.
    pub pointees: Vec<Ty>,
    /// Every `fn(..) -> ..` signature, by [`Ty::FnPtr`]'s index.
    pub fn_ptrs: Vec<FnSig>,
    /// Every tuple type's element list, by [`Ty::Tuple`]'s index. Interned, so the
    /// two bodies that write `(u128, u64)` hold one type; like `pointees` it is
    /// never truncated, because a body's row would otherwise name a tuple another
    /// body had dropped.
    pub tuples: Vec<Box<[Ty]>>,
    /// Every vtable this crate's bodies build, by the row a `MakeDyn` names.
    pub vtables: Vec<VTableRow>,
    /// Every trait object's positional type arguments, by the row a
    /// [`Ty::Dyn`]'s `args` names. Row 0 is always the empty list, so an
    /// argument-less object needs no row of its own.
    pub dyn_args: Vec<Box<[Ty]>>,
    /// The prelude routines a call lowers to a kernel call, by the def the path
    /// named. Filled by the driver right after registration and read by MIR
    /// (which callee variant a call becomes) and codegen (which call it is).
    pub intrinsics: Vec<(DefId, u8)>,
    /// The parameters whose rustc signature is `C: AsRef<[u8]>`, as
    /// `(def, index)`. This build's prelude spells each of them `&[u8]`, so the
    /// view a text argument needs is the *declared contract of that position*
    /// rather than of every `&[u8]` parameter: `fs::write`'s `contents` takes a
    /// `&str` or a `String`, and a user `h(_: &[u8])` called with one is rustc's
    /// E0308. Recorded by the prelude's own registrar, beside the intrinsic that
    /// reads the bytes (TBE-380).
    pub bytes_view: Vec<(DefId, u32)>,
    /// The prelude's own types, once registration has resolved them.
    pub prelude: Option<Prelude>,
    /// Every module-level `static` that has storage: its declared type and the
    /// value its initialiser folded to. A `static` is one place for the whole
    /// program, so its initialiser is evaluated at compile time and the value is
    /// emitted as the global's initialiser — one address, no per-body copy. Like
    /// `vtables` this is never truncated, because a body emitted later names the
    /// same row.
    pub globals: Vec<Global>,
    /// The methods the prelude declares and this build does not build, as
    /// `(def, owner, method, why)`: a call to one refuses **at the call site**,
    /// naming the method the program wrote — `Duration::checked_add`, not the
    /// intrinsic the declaration's body calls — with the type it was written on.
    /// Filled by the prelude's own registrar.
    pub not_built: Vec<(DefId, &'static str, &'static str, &'static str)>,
    strings: StringInterner,
    // Hash indexes over the interned tables above. The Vec is the canonical
    // storage (ids are Vec indices); these maps only turn the old linear
    // `position` scan per intern into a probe — that scan made checking a
    // crate quadratic in its distinct types. A map whose length disagrees
    // with its Vec was dropped by `drop_intern_indexes` and is rebuilt on
    // next use, so dropping them stays safe at any point.
    ty_index: std::collections::HashMap<TyData, u32>,
    pointee_index: std::collections::HashMap<Ty, u32>,
    fn_ptr_index: std::collections::HashMap<FnSig, u32>,
    tuple_index: std::collections::HashMap<Box<[Ty]>, u32>,
    vtable_index: std::collections::HashMap<VTableRow, u32>,
}

impl Store {
    pub fn new() -> Store {
        Store::default()
    }

    pub fn mark(&self) -> Mark {
        Mark((self.defs.len() as u64) | ((self.hir.len() as u64) << 20) | ((self.bodies.len() as u64) << 42))
    }

    /// Drop everything after `mark`. This is how a per-item pipeline frees an
    /// item's body once its object exists; the crate-wide rows (defs, types,
    /// impls) are never truncated, because the coherence index is keyed in them.
    pub fn truncate(&mut self, mark: Mark) {
        let defs = (mark.0 & 0xF_FFFF) as usize;
        let hir = ((mark.0 >> 20) & 0x3F_FFFF) as usize;
        let bodies = ((mark.0 >> 42) & 0x3F_FFFF) as usize;
        self.hir.truncate(hir);
        self.bodies.truncate(bodies);
        self.defs.truncate(defs);
        // `closures`, `pointees`, `fn_ptrs` and the resolver's rows are *not*
        // truncated: a closure's mark would otherwise leave them naming defs that
        // are gone.
    }

    pub fn add_file(&mut self, name: impl Into<String>, len: u32) -> Option<FileId> {
        if self.files.len() >= u16::MAX as usize {
            return None;
        }
        self.files.push((name.into(), len));
        Some(FileId((self.files.len() - 1) as u16))
    }

    pub fn add_def(&mut self, row: DefRow) -> DefId {
        self.defs.push(row);
        (self.defs.len() - 1) as DefId
    }

    /// The row of [`Store::globals`] a `static`'s def was given storage in.
    pub fn global_of(&self, def: DefId) -> Option<u32> {
        self.globals.iter().position(|global| global.def == def).map(|index| index as u32)
    }

    /// Give a `static` storage, or answer the row it already has. A static is
    /// evaluated once, where it is declared; a second reader names the same row.
    /// A promoted temporary has no item to be counted by, so every promotion is
    /// its own row.
    pub fn add_global(&mut self, global: Global) -> u32 {
        match global.promoted {
            0 => match self.global_of(global.def) {
                Some(index) => index,
                None => {
                    self.globals.push(global);
                    (self.globals.len() - 1) as u32
                }
            },
            _ => {
                self.globals.push(global);
                (self.globals.len() - 1) as u32
            }
        }
    }

    /// The number the next promoted temporary takes, so its row is the only one
    /// with that number.
    pub fn next_promoted(&self) -> u32 {
        self.globals.len() as u32 + 1
    }

    pub fn push_hir(&mut self, node: HirNode) -> HirId {
        self.hir.push(node);
        (self.hir.len() - 1) as HirId
    }

    pub fn add_body(&mut self, body: BodyData) -> BodyId {
        self.bodies.push(body);
        (self.bodies.len() - 1) as BodyId
    }

    pub fn intern_str(&mut self, s: &str) -> StrId {
        self.strings.intern(s)
    }

    pub fn get_str(&self, id: StrId) -> Option<&str> {
        self.strings.get(id)
    }

    /// The unit type `()`, interned once. A zero-arity tuple is `()` and the type
    /// surface has one row for it, which is what every statement of the slice has.
    pub fn unit_ty(&mut self) -> TyId {
        self.intern_ty(TyData { kind: TyKind::Tuple, arg0: 0, arg1: 0, def: 0 })
    }

    /// One body's HIR rows, in source order.
    pub fn body_nodes(&self, body: BodyId) -> Option<&[HirNode]> {
        let row = self.bodies.get(body as usize)?;
        self.hir.get(row.first_hir as usize..row.end_hir as usize)
    }

    /// The [`Intrinsic`] a def names, or `None` for an item with a body of its own.
    pub fn intrinsic(&self, def: DefId) -> Option<Intrinsic> {
        let (_, code) = self.intrinsics.iter().find(|(id, _)| *id == def).copied()?;
        Intrinsic::from_code(code)
    }

    /// The code an intrinsic def was registered under. An instantiation of an
    /// intrinsic is the same primitive under a new def, so the checker registers the
    /// instance here and every later phase — MIR lowers the call to
    /// [`busty_mir::Callee::Intrinsic`] — finds it by the same lookup.
    pub fn intrinsic_code(&self, def: DefId) -> Option<u8> {
        self.intrinsics.iter().find(|(id, _)| *id == def).map(|(_, code)| *code)
    }

    /// One def's name, as lowering interned it.
    pub fn def_name(&self, def: DefId) -> Option<&str> {
        let row = self.defs.get(def as usize)?;
        self.strings.get(row.name)
    }

    pub fn intern_ty(&mut self, ty: TyData) -> TyId {
        if self.ty_index.len() != self.types.len() {
            self.ty_index = self.types.iter().enumerate().map(|(i, row)| (*row, i as u32)).collect();
        }
        if let Some(&i) = self.ty_index.get(&ty) {
            return i;
        }
        let id = self.types.len() as TyId;
        self.types.push(ty);
        self.ty_index.insert(ty, id);
        id
    }

    /// The index of a pointee for [`Ty::Ptr`], interned so two addresses of the
    /// same type are the same type.
    /// The row `ty` already has in the pointee table, if it has one: a reader that
    /// holds the store immutably (MIR lowering) answers a container element this
    /// way, and the checker is what interned it.
    pub fn pointee_row(&self, ty: Ty) -> Option<u32> {
        match &self.pointee_index.get(&ty) {
            Some(id) => Some(**id),
            None => self.pointees.iter().position(|row| *row == ty).map(|i| i as u32),
        }
    }

    pub fn intern_pointee(&mut self, ty: Ty) -> u32 {
        if self.pointee_index.len() != self.pointees.len() {
            self.pointee_index = self.pointees.iter().enumerate().map(|(i, row)| (*row, i as u32)).collect();
        }
        if let Some(&i) = self.pointee_index.get(&ty) {
            return i;
        }
        let id = self.pointees.len() as u32;
        self.pointees.push(ty);
        self.pointee_index.insert(ty, id);
        id
    }

    /// `Box<pointee>`, with the pointee interned in the same table an address
    /// uses: a box and a captured address are both one pointer, and what a reader
    /// asks of either is what it points at.
    pub fn intern_box(&mut self, pointee: Ty) -> Ty {
        Ty::Box(self.intern_pointee(pointee))
    }

    /// `Box<T>` where `T` has no size: the same pointee row [`Store::intern_box`]
    /// writes, carried by the fat pointer's own variant.
    pub fn intern_box_unsized(&mut self, pointee: Ty) -> Ty {
        Ty::BoxUnsized(self.intern_pointee(pointee))
    }

    /// `Box<[elem]>` is its element and nothing else, so there is nothing to
    /// intern: two boxed slices of one element are one type.
    pub fn intern_box_slice(&self, elem: ElemTy) -> Ty {
        Ty::BoxSlice { elem }
    }

    /// What a [`Ty::Box`] or a [`Ty::Ptr`] points at.
    pub fn pointee_of(&self, index: u32) -> Option<Ty> {
        self.pointees.get(index as usize).copied()
    }

    /// Every reference layer between `ty` and the value behind it, outermost
    /// first; empty when `ty` is not a reference. See [`reference_layers`].
    pub fn reference_layers(&self, ty: Ty) -> Vec<ReferenceLayer> {
        reference_layers(ty, &self.pointees)
    }

    /// The layers a *pattern* over `ty` is read through — [`reference_layers`],
    /// stopping before a scalar. See [`pattern_layers`].
    pub fn pattern_layers(&self, ty: Ty) -> Vec<ReferenceLayer> {
        pattern_layers(ty, &self.pointees)
    }

    /// The row a pointee type already has, for a reader that names a
    /// [`Ty::RefTo`] without being able to intern one: a phase after the checker
    /// (MIR lowering) builds the reference a written `&String` already has rather
    /// than a second row for the same pointee.
    pub fn pointee_index(&self, ty: Ty) -> Option<u32> {
        self.pointees.iter().position(|row| *row == ty).map(|index| index as u32)
    }

    /// The index of a tuple type for [`Ty::Tuple`]: the element types in order,
    /// interned so one list is one type.
    pub fn intern_tuple(&mut self, elements: &[Ty]) -> u32 {
        if self.tuple_index.len() != self.tuples.len() {
            self.tuple_index = self.tuples.iter().enumerate().map(|(i, row)| (row.clone(), i as u32)).collect();
        }
        if let Some(&i) = self.tuple_index.get(elements) {
            return i;
        }
        let id = self.tuples.len() as u32;
        let row: Box<[Ty]> = elements.to_vec().into_boxed_slice();
        self.tuples.push(row.clone());
        self.tuple_index.insert(row, id);
        id
    }

    /// A tuple type's elements, by [`Ty::Tuple`]'s index.
    pub fn tuple_of(&self, index: u32) -> Option<&[Ty]> {
        self.tuples.get(index as usize).map(|row| &row[..])
    }

    /// The index of a `fn(..) -> ..` signature for [`Ty::FnPtr`].
    pub fn intern_fn_ptr(&mut self, sig: FnSig) -> u32 {
        if self.fn_ptr_index.len() != self.fn_ptrs.len() {
            self.fn_ptr_index = self.fn_ptrs.iter().enumerate().map(|(i, row)| (row.clone(), i as u32)).collect();
        }
        if let Some(&i) = self.fn_ptr_index.get(&sig) {
            return i;
        }
        let id = self.fn_ptrs.len() as u32;
        self.fn_ptrs.push(sig.clone());
        self.fn_ptr_index.insert(sig, id);
        id
    }

    /// The row of [`Store::dyn_args`] a trait object's positional arguments
    /// name. The empty list is row 0, which every argument-less object names.
    pub fn intern_dyn_args(&mut self, args: &[Ty]) -> u32 {
        if args.is_empty() {
            return 0;
        }
        if let Some(i) = self.dyn_args.iter().position(|row| &row[..] == args) {
            return (i + 1) as u32;
        }
        self.dyn_args.push(args.to_vec().into_boxed_slice());
        self.dyn_args.len() as u32
    }

    /// A trait object's positional arguments, by [`Ty::Dyn::args`]'s row.
    pub fn dyn_args_of(&self, index: u32) -> &[Ty] {
        let Some(i) = index.checked_sub(1) else { return &[] };
        self.dyn_args.get(i as usize).map(|row| &row[..]).unwrap_or(&[])
    }

    /// The index of a vtable row: the pair is interned, so one (concrete type,
    /// trait) pair is one table however many sites build it — two bodies that
    /// build the same object share the constant rather than emitting it twice.
    pub fn intern_vtable(&mut self, row: VTableRow) -> u32 {
        if self.vtable_index.len() != self.vtables.len() {
            self.vtable_index = self.vtables.iter().enumerate().map(|(i, row)| (row.clone(), i as u32)).collect();
        }
        if let Some(&i) = self.vtable_index.get(&row) {
            return i;
        }
        let id = self.vtables.len() as u32;
        self.vtables.push(row.clone());
        self.vtable_index.insert(row, id);
        id
    }

    /// Free the hash indexes over the interned tables. Only resolve and
    /// typeck intern, and both are done by the time the driver calls this;
    /// a late intern rebuilds its map from the Vec (see `intern_ty`), so
    /// dropping is never a correctness hazard, only a space trade.
    pub fn drop_intern_indexes(&mut self) {
        self.ty_index.clear();
        self.ty_index.shrink_to_fit();
        self.pointee_index.clear();
        self.pointee_index.shrink_to_fit();
        self.fn_ptr_index.clear();
        self.fn_ptr_index.shrink_to_fit();
        self.tuple_index.clear();
        self.tuple_index.shrink_to_fit();
        self.vtable_index.clear();
        self.vtable_index.shrink_to_fit();
    }

    pub fn add_closure(&mut self, row: ClosureRow) -> u32 {
        self.closures.push(row);
        (self.closures.len() - 1) as u32
    }

    /// Return every arena's growth slack to the allocator. Lowering doubles
    /// these `Vec`s, so their capacities can sit near 2x live length through
    /// the whole compile; the driver calls this after lowering and again
    /// before the archive, where the pass has finished appending.
    pub fn shrink_to_fit(&mut self) {
        self.files.shrink_to_fit();
        self.defs.shrink_to_fit();
        self.hir.shrink_to_fit();
        self.bodies.shrink_to_fit();
        self.types.shrink_to_fit();
        self.impls.shrink_to_fit();
        self.closures.shrink_to_fit();
        for row in &mut self.closures {
            row.captures.shrink_to_fit();
            row.sig.params.shrink_to_fit();
            row.name.shrink_to_fit();
        }
        self.pointees.shrink_to_fit();
        self.fn_ptrs.shrink_to_fit();
        for sig in &mut self.fn_ptrs {
            sig.params.shrink_to_fit();
        }
        self.tuples.shrink_to_fit();
        self.vtables.shrink_to_fit();
        self.intrinsics.shrink_to_fit();
        self.strings.bytes.shrink_to_fit();
        self.strings.table.shrink_to_fit();
        self.strings.hashes.shrink_to_fit();
        self.ty_index.shrink_to_fit();
        self.pointee_index.shrink_to_fit();
        self.fn_ptr_index.shrink_to_fit();
        self.tuple_index.shrink_to_fit();
        self.vtable_index.shrink_to_fit();
        self.strings.by_hash.shrink_to_fit();
        for ids in self.strings.by_hash.values_mut() {
            ids.shrink_to_fit();
        }
    }

    pub fn counts(&self) -> Counts {
        Counts {
            files: self.files.len() as u32,
            defs: self.defs.len() as u32,
            hir: self.hir.len() as u32,
            bodies: self.bodies.len() as u32,
            types: self.types.len() as u32,
            strings: self.strings.live() as u32,
            impls: self.impls.len() as u32,
        }
    }
}

/// Strings are interned once and referenced by `u32`; the row is budgeted at
/// 5.31 MB for 76,559 distinct strings at 1M lines (measured).
#[derive(Default)]
pub struct StringInterner {
    bytes: Vec<u8>,
    table: Vec<(u32, u32)>,
    /// Hash of each string's bytes (FNV-1a), parallel to `table`, so a repeat
    /// intern is a hash probe instead of a scan of every distinct string this
    /// crate has named — that scan made interning quadratic in the crate size.
    hashes: Vec<u64>,
    /// `hash -> [StrId]`, for the probe's candidates. Kept in step with
    /// `table` by `intern`; a bucket holds ids whose hashes collide.
    by_hash: std::collections::HashMap<u64, Vec<u32>>,
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

impl StringInterner {
    pub fn intern(&mut self, s: &str) -> StrId {
        let hash = fnv1a(s.as_bytes());
        if let Some(ids) = self.by_hash.get(&hash) {
            for &i in ids {
                let (off, len) = self.table[i as usize];
                if self.bytes.get(off as usize..(off + len) as usize) == Some(s.as_bytes()) {
                    return i;
                }
            }
        }
        let off = self.bytes.len() as u32;
        self.bytes.extend_from_slice(s.as_bytes());
        let id = self.table.len() as StrId;
        self.table.push((off, s.len() as u32));
        self.hashes.push(hash);
        self.by_hash.entry(hash).or_default().push(id);
        id
    }

    pub fn get(&self, id: StrId) -> Option<&str> {
        let (off, len) = *self.table.get(id as usize)?;
        std::str::from_utf8(self.bytes.get(off as usize..(off + len) as usize)?).ok()
    }

    pub fn live(&self) -> usize {
        self.table.len()
    }
}

impl Footprint for Store {
    fn resident_bytes(&self) -> u64 {
        busty_span::vec_capacity_bytes(&self.files)
            + self.files.iter().map(|(n, _)| n.len() as u64).sum::<u64>()
            + busty_span::vec_capacity_bytes(&self.defs)
            + busty_span::vec_capacity_bytes(&self.hir)
            + busty_span::vec_capacity_bytes(&self.bodies)
            + busty_span::vec_capacity_bytes(&self.types)
            + busty_span::vec_capacity_bytes(&self.impls)
            + busty_span::vec_capacity_bytes(&self.closures)
            + self
                .closures
                .iter()
                .map(|row| {
                    row.name.capacity() as u64
                        + busty_span::vec_capacity_bytes(&row.captures)
                        + busty_span::vec_capacity_bytes(&row.sig.params)
                })
                .sum::<u64>()
            + busty_span::vec_capacity_bytes(&self.pointees)
            + busty_span::vec_capacity_bytes(&self.vtables)
            + self.vtables.iter().map(|row| busty_span::vec_capacity_bytes(&row.methods)).sum::<u64>()
            + busty_span::vec_capacity_bytes(&self.fn_ptrs)
            + self.fn_ptrs.iter().map(|sig| busty_span::vec_capacity_bytes(&sig.params)).sum::<u64>()
            + self.strings.bytes.capacity() as u64
            + busty_span::vec_capacity_bytes(&self.strings.table)
            + busty_span::vec_capacity_bytes(&self.strings.hashes)
            + self.ty_index.capacity() as u64 * 32
            + self.pointee_index.capacity() as u64 * 24
            + self.fn_ptr_index.capacity() as u64 * 32
            + self.tuple_index.capacity() as u64 * 32
            + self.vtable_index.capacity() as u64 * 48
            + self.strings.by_hash.capacity() as u64 * 32
            + self.strings.by_hash.values().map(busty_span::vec_capacity_bytes).sum::<u64>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The one walk the checker, MIR and the backend read a pattern's scrutinee
    /// through. Every shape it must answer, and the two rules a caller leans on: a
    /// layer says whether it is `&mut`, and a scalar behind a reference is not read
    /// through at all.
    #[test]
    fn the_reference_walk_answers_every_shape_once() {
        fn share(store: &mut Store, ty: Ty) -> Ty {
            Ty::RefTo { pointee: store.intern_pointee(ty), mutable: false }
        }
        let mut store = Store::new();
        let file = store.add_file("a.rs", 10).unwrap();
        let def = store.add_def(DefRow { file, ..DefRow::default() });
        let tuple = store.intern_tuple(&[Ty::Int(IntTy::I64), Ty::Int(IntTy::I64)]);
        let char_ref = share(&mut store, Ty::Char);
        let inner = share(&mut store, Ty::Bool);
        let twin = share(&mut store, inner);

        // Not a reference: no layers, and a pattern matches the value itself.
        assert!(store.reference_layers(Ty::Int(IntTy::I64)).is_empty());
        assert!(store.pattern_layers(Ty::Int(IntTy::I64)).is_empty());

        // A struct reference: one layer, and the mutability is the layer's own.
        assert_eq!(
            store.reference_layers(Ty::Ref { def, mutable: true }),
            vec![ReferenceLayer { ty: Ty::Adt(def), mutable: true }]
        );

        // A reference to a value carried inline is a `PrimRef`, whose pointee is the
        // element's own type — the shape a `&(i64, i64)` is.
        assert_eq!(
            store.reference_layers(Ty::PrimRef { elem: ElemTy::Tuple(tuple), mutable: false }),
            vec![ReferenceLayer { ty: Ty::Tuple(tuple), mutable: false }]
        );

        // A reference inside a reference: both layers, outermost first.
        assert_eq!(
            store.reference_layers(twin),
            vec![
                ReferenceLayer { ty: inner, mutable: false },
                ReferenceLayer { ty: Ty::Bool, mutable: false },
            ]
        );

        // A scalar behind a reference *is* read through for a pattern: its verdict
        // is a literal or a range, and MIR reads that test through the same
        // dereference into a temporary, so the comparison lands on the value and
        // not on the address.
        assert_eq!(store.reference_layers(char_ref).len(), 1);
        assert_eq!(store.pattern_layers(char_ref).len(), 1);
        assert_eq!(store.pattern_layers(twin).len(), 2);

        // What a pattern does *not* read through is a header behind a second
        // pointer: what its address names is a buffer, and two or three words out
        // of it are not the value. This is the one rule that separates the pattern
        // walk from the shape walk, and the reason both exist.
        let header = Ty::PrimRef { elem: ElemTy::String, mutable: false };
        assert_eq!(store.reference_layers(header).len(), 1);
        assert!(store.pattern_layers(header).is_empty());
    }

    /// A trait object's spelling, whole. The reference and the box keep the `dyn`
    /// keyword, and so does the object type itself: `let d: dyn T = s;` is
    /// rustc's `E0308` with `expected `dyn T`, found `S``, and a store-free
    /// `{trait}` there names no type any program can write — a `{trait}` arm sat
    /// above the one written for this shape and answered it.
    #[test]
    fn a_trait_object_is_named_with_its_dyn_keyword() {
        let markers = AutoTraits::default();
        let def: DefId = 0;
        assert_eq!(Ty::DynPointee { def, row: ObjectRow::default() }.name(), "dyn {trait}");
        assert_eq!(Ty::Dyn { def, row: ObjectRow::of(0, false, false, AutoTraits::default()) }.name(), "&dyn {trait}");
        assert_eq!(Ty::Dyn { def, row: ObjectRow::of(0, true, false, AutoTraits::default()) }.name(), "&mut dyn {trait}");
        assert_eq!(Ty::Dyn { def, row: ObjectRow::of(0, false, true, AutoTraits::default()) }.name(), "Box<dyn {trait}>");
        // A raw pointer to one names the object as its pointee, never the
        // reference the element's own spelling would give: `*const &dyn T` is a
        // pointer to a reference and a type no program writes.
        let object = ElemTy::Dyn { def, mutable: false, owned: false, markers: AutoTraits::default() };
        assert_eq!(Ty::RawPtr { elem: object, mutable: false }.name(), "*const dyn {trait}");
        assert_eq!(Ty::RawPtr { elem: object, mutable: true }.name(), "*mut dyn {trait}");
    }

    #[test]
    fn the_hir_row_is_sixteen_bytes() {
        assert_eq!(std::mem::size_of::<HirNode>(), 16);
    }

    #[test]
    fn truncation_drops_a_body_and_its_nodes_not_the_def() {
        let mut store = Store::new();
        let file = store.add_file("a.rs", 10).unwrap();
        let def = store.add_def(DefRow { file, ..DefRow::default() });
        let mark = store.mark();
        store.push_hir(HirNode { kind: 1, span: Span::new(file, 0, 1), def });
        store.add_body(BodyData { owner: def, first_hir: 0, end_hir: 1, stmts: 1 });
        assert_eq!(store.counts().hir, 1);
        store.truncate(mark);
        assert_eq!(store.counts().hir, 0);
        assert_eq!(store.counts().bodies, 0);
        assert_eq!(store.counts().defs, 1, "a def is crate-wide and is never truncated");
    }

    #[test]
    fn a_body_keeps_its_own_extent_and_drops_it_whole() {
        let mut store = Store::new();
        let file = store.add_file("a.rs", 10).unwrap();
        let def = store.add_def(DefRow { file, ..DefRow::default() });
        let text = store.intern_str("hello");
        let first = store.push_hir(HirNode { kind: hir_kind::PRINTLN_STMT, span: Span::new(file, 0, 1), def: text });
        store.push_hir(HirNode { kind: hir_kind::PRINTLN_STMT, span: Span::new(file, 2, 1), def: text });
        let body = store.add_body(BodyData { owner: def, first_hir: first, end_hir: first + 2, stmts: 2 });
        let nodes = store.body_nodes(body).expect("the body has an extent");
        assert_eq!(nodes.len(), 2);
        assert_eq!(store.get_str(nodes[1].def), Some("hello"), "a statement row carries its literal");
    }

    #[test]
    fn strings_intern_once() {
        let mut store = Store::new();
        let a = store.intern_str("core");
        let b = store.intern_str("core");
        assert_eq!(a, b);
        assert_eq!(store.strings.get(a), Some("core"));
        assert_eq!(store.counts().strings, 1);
    }

    #[test]
    fn every_intrinsic_code_round_trips() {
        let mut code = 0u8;
        loop {
            let Some(intrinsic) = Intrinsic::from_code(code) else { break };
            assert_eq!(intrinsic.code(), code, "{intrinsic:?} reports a code from_code does not read back");
            code += 1;
        }
        assert_eq!(code, 101, "the intrinsic table has {code} codes; a new one takes the next number at the end");
    }

    #[test]
    fn tuple_layout() {
        // The layout a `u128`-holding tuple has to agree on. rustc's own answers
        // for these are the numbers asserted: `(u128, u64)` is 16 + 8 rounded up
        // to alignment 16, `(u8, u128)` pads one byte to sixteen, and a single
        // `u128` is its own size. A struct storing one of these as a field and a
        // `[u8; 16]` beside it agree only if this is rustc's layout.
        let mut store = Store::new();
        let wide = Ty::Int(IntTy::U128);
        let narrow = Ty::Int(IntTy::U64);
        let byte = Ty::Int(IntTy::U8);
        let pair = Ty::Tuple(store.intern_tuple(&[wide, narrow]));
        let mixed = Ty::Tuple(store.intern_tuple(&[byte, wide]));
        let single = Ty::Tuple(store.intern_tuple(&[wide]));
        let empty = Ty::Tuple(store.intern_tuple(&[]));
        assert_eq!(size_of(wide, &[], &store.tuples, &store.pointees), 16);
        assert_eq!(align_of(wide, &[], &store.tuples, &store.pointees), 16);
        assert_eq!((size_of(pair, &[], &store.tuples, &store.pointees), align_of(pair, &[], &store.tuples, &store.pointees)), (32, 16));
        assert_eq!((size_of(mixed, &[], &store.tuples, &store.pointees), align_of(mixed, &[], &store.tuples, &store.pointees)), (32, 16));
        assert_eq!((size_of(single, &[], &store.tuples, &store.pointees), align_of(single, &[], &store.tuples, &store.pointees)), (16, 16));
        assert_eq!((size_of(empty, &[], &store.tuples, &store.pointees), align_of(empty, &[], &store.tuples, &store.pointees)), (0, 1));
        // One element list is one type: the same pair written twice is one row.
        assert_eq!(store.intern_tuple(&[wide, narrow]), store.intern_tuple(&[wide, narrow]));
        assert_eq!(store.tuples.len(), 4);
    }

    #[test]
    fn layout_walks_a_shared_type_dag_once() {
        let mut layouts: Vec<(DefId, AdtLayout)> = Vec::new();
        for level in 0..40u32 {
            let fields = if level == 0 {
                vec![Ty::Int(IntTy::U64)]
            } else {
                vec![Ty::Adt(level - 1), Ty::Adt(level - 1)]
            };
            layouts.push((
                level,
                AdtLayout {
                    has_tag: false,
                    union: false,
                    variants: vec![VariantLayout { first: 0, fields, tag: 0 }],
                    reorder: false,
                    align: 0,
                    no_size: false,
                },
            ));
        }
        assert_eq!(align_of(Ty::Adt(39), &layouts, &[], &[]), 8);
        assert_eq!(size_of(Ty::Adt(39), &layouts, &[], &[]), 8u64 << 39);
    }

    #[test]
    fn the_file_bound_is_refused_by_name() {
        let mut store = Store::new();
        for i in 0..u16::MAX as usize {
            assert!(store.add_file(format!("f{i}"), 0).is_some());
        }
        assert!(store.add_file("too-many", 0).is_none());
    }

    /// A variant inserted anywhere but the end moves every id after it, and nothing
    /// fails to compile: the compiler then reaches a *different* intrinsic than the
    /// id names. The round-trip above catches an insertion that skips an id; these
    /// two pins catch the kind that moves one, `ArgsOs`'s id and the id the next
    /// appended variant takes standing where they stand today, and the newest two
    /// keep the top of the enum under the same guard.
    #[test]
    fn an_inserted_intrinsic_does_not_move_the_ids_after_it() {
        assert_eq!(Intrinsic::ArgsOs.code(), 94);
        assert_eq!(Intrinsic::WriteBoolSpec.code(), 100);
        // The top of the enum too, so an append that lands anywhere else is caught:
        // `Cell`'s two were inserted at the front once, renumbering every intrinsic
        // above them, and this is the line that would have caught it.
        assert_eq!(Intrinsic::CellGet.code(), 101);
        assert_eq!(Intrinsic::CellSet.code(), 102);
        assert_eq!(Intrinsic::CurrentDir.code(), 127);
        assert_eq!(Intrinsic::CharEncodeUtf8.code(), 132);
        assert_eq!(Intrinsic::FileClose.code(), 133);
        assert_eq!(Intrinsic::CommandDrop.code(), 134);
        assert_eq!(Intrinsic::ReadDirClose.code(), 135);
        assert_eq!(Intrinsic::ThreadStart.code(), 128);
        assert_eq!(Intrinsic::AvailableParallelism.code(), 131);
        // `from_code` is where a moved id goes wrong *quietly*: a call decodes to the
        // wrong variant and the backend lowers the wrong instruction, which is what
        // happened when a new pair of variants was inserted above `SetClear` and the
        // `code == <variant> as u8` arms landed on `CellGet` and `CellSet`'s positions
        // — a `Cell::get` became a `read(2)`. So the positions that must *not* decode
        // are pinned as well as the ones that must, and the last variant below the
        // append point is pinned by id.
        assert_eq!(Intrinsic::SetClear.code(), 126);
        assert_eq!(Intrinsic::from_code(101), None, "101 is `CellGet`'s position; an arm here steals an id that is lowered from its method");
        assert_eq!(Intrinsic::from_code(102), None, "102 is `CellSet`'s position, for the same reason");
        assert_eq!(Intrinsic::from_code(142), Some(Intrinsic::Fail));
        assert_eq!(Intrinsic::from_code(143), Some(Intrinsic::Failed));
        for code in 0u8..=255 {
            if let Some(decoded) = Intrinsic::from_code(code) {
                assert_eq!(decoded.code(), code, "`from_code({code})` answers a variant whose own id is {}", decoded.code());
            }
        }
    }

    /// A resident-bytes row that omits a table is an instrument that reports the
    /// table's cost as zero, and a budget quoted from it is a budget with a hole.
    /// `vtables` was that row: 800 tables read +192 B against the direct arm,
    /// only the dyn *types*, while 52.5 kB of tables sat in the store unread.
    #[test]
    fn the_vtable_rows_and_their_method_lists_are_in_the_footprint() {
        let mut store = Store::new();
        let file = store.add_file("a.rs", 10).unwrap();
        let method = store.add_def(DefRow { file, ..DefRow::default() });
        let tables = 64u32;
        let methods = 8usize;
        // One trait per table, because the pair is interned: a table is distinct
        // when either side of it is, and reusing one trait for every row would
        // measure one table sixty-four times.
        let traits: Vec<DefId> =
            (0..tables).map(|_| store.add_def(DefRow { file, ..DefRow::default() })).collect();
        let row = std::mem::size_of::<VTableRow>() as u64;
        let before = store.resident_bytes();

        for (i, trait_def) in traits.iter().copied().enumerate() {
            let id = store.intern_vtable(VTableRow {
                trait_def,
                concrete: Ty::Int(IntTy::I32),
                methods: vec![method; methods],
            });
            assert_eq!(id, i as u32, "each row is a distinct (trait, type) pair");
        }
        let after = store.resident_bytes();

        // The rows themselves, and each row's own method list: the nested vectors
        // are a second allocation per table, and counting only the headers would
        // make a wide vtable look like a narrow one.
        let rows = tables as u64 * row;
        let lists = tables as u64 * methods as u64 * std::mem::size_of::<DefId>() as u64;
        assert!(
            after - before >= rows + lists,
            "vtables grew by {} B for {tables} tables of {methods} methods; the rows alone are {rows} B and their lists {lists} B",
            after - before
        );
    }
}
