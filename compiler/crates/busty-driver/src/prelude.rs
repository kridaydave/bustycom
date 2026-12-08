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
//! type here), `Path`/`PathBuf` (so a directory entry's name is a `&str`),
//! `Iterator` (`for` walks a `ReadDir` directly), and `Drop for File`.

use busty_diag::Diags;
use busty_syntax::{Frontend, ItemTree, ParsedFile};

/// Where the prelude's own diagnostics point: a file of its own, so a defect in
/// it cannot be mistaken for a defect in the program being compiled.
pub const FILE_NAME: &str = "<std>";

/// The prelude's source. Every item is `pub`: a program reaches them through
/// `use std::…`, exactly as it reaches the real library's.
pub const SOURCE: &str = r#"
pub mod std {
    // The `core::fmt` floor is its own synthesised source; a program reaches it
    // through `std::fmt` exactly as it reaches rustc's.
    pub use crate::core::fmt;
    pub use crate::core::cmp;
    pub use crate::core::hash;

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
    }

    pub mod sync {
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
                pub fn new(value: bool) -> AtomicBool {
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
                pub fn new(value: usize) -> AtomicUsize {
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
                pub fn new(value: u64) -> AtomicU64 {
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

            fn __busty_atomic_compare_exchange_u64(
                a: &AtomicU64,
                current: u64,
                new: u64,
                order: Ordering,
            ) -> u64 {
                loop {}
            }
        }

        pub use crate::std::option::Option;
        pub use crate::std::result::Result;

        pub struct PoisonError {
            code: i32,
        }

        pub struct Arc<T> {
            p: __ptr<T>,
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
        }

        pub struct Mutex<T> {
            p: __ptr<T>,
        }

        impl<T> Mutex<T> {
            pub fn new(value: T) -> Self {
                __busty_mutex_new(value)
            }

            pub fn lock(&self) -> Result<MutexGuard<T>, PoisonError> {
                __busty_mutex_lock(self)
            }
        }

        pub struct MutexGuard<T> {
            p: __ptr<T>,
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

        fn __busty_mutex_new<T>(value: T) -> Mutex<T> {
            loop {}
        }

        fn __busty_mutex_lock<T>(this: &Mutex<T>) -> Result<MutexGuard<T>, PoisonError> {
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


    pub mod result {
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

        }

        fn __busty_panic<T>() -> T {
            loop {}
        }
    }

    pub mod option {
        pub enum Option<T> {
            Some(T),
            None,
        }

        // The three a `std` caller reads an `Option` with. `unwrap` on a `None`
        // unwinds and ends the process with rustc's exit status, without a message.
        impl<T> Option<T> {
            pub fn is_some(&self) -> bool {
                match self {
                    Option::Some(_) => true,
                    Option::None => false,
                }
            }

            pub fn is_none(&self) -> bool {
                match self {
                    Option::Some(_) => false,
                    Option::None => true,
                }
            }

            pub fn unwrap(self) -> T {
                match self {
                    Option::Some(value) => value,
                    Option::None => __busty_panic(),
                }
            }
        }

        fn __busty_panic<T>() -> T {
            loop {}
        }
    }

    pub mod collections {
        // The table is a runtime's (`hashmap_runtime.c`, beside this file): the
        // type owns one block, and every method a program calls is the compiler's
        // — `HashMap::new`, `insert`, `get`, `entry` — so no body here is reached.
        // The fields exist so the type has a layout the backend can emit and the
        // glue has an address to hand the runtime when the binding dies.
        pub struct HashMap<K, V> {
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
    }

    pub mod io {
        use crate::std::result::Result;

        pub enum ErrorKind {
            NotFound,
            PermissionDenied,
            AlreadyExists,
            IsADirectory,
            NotADirectory,
            InvalidInput,
            Other,
        }

        pub struct Error {
            code: u8,
        }

        impl Error {
            pub fn kind(&self) -> ErrorKind {
                loop {}
            }
        }

        pub enum SeekFrom {
            Start(u64),
            End(i64),
            Current(i64),
        }

        pub struct Utf8Error {
            valid_up_to: usize,
        }

        impl Utf8Error {
            pub fn valid_up_to(&self) -> usize {
                loop {}
            }
        }

        pub trait Read {
            fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error>;
        }

        pub trait Write {
            fn write(&mut self, buf: &[u8]) -> Result<usize, Error>;
        }

        pub trait Seek {
            fn seek(&mut self, pos: SeekFrom) -> Result<u64, Error>;
        }
    }

    pub mod fs {
        use crate::std::io::Error;
        use crate::std::io::Read;
        use crate::std::io::Seek;
        use crate::std::io::SeekFrom;
        use crate::std::io::Write;
        use crate::std::result::Result;

        pub struct File {
            fd: i64,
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

        pub fn metadata(path: &str) -> Result<Metadata, Error> {
            loop {}
        }

        pub fn create_dir_all(path: &str) -> Result<(), Error> {
            loop {}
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
    }

    pub mod env {
        /// The value of an environment variable, or the empty string when it is
        /// not set. rustc's returns `Result<String, VarError>`; this surface has
        /// neither `String` nor a runtime variant payload, so it borrows the
        /// process's own bytes. That is what a build script reads `OUT_DIR` and
        /// `CARGO_CFG_*` through.
        pub fn var(name: &str) -> &'static str {
            loop {}
        }

        /// The value of an environment variable, or `None` when it is not set.
        /// rustc's answer is an `Option<OsString>`; this build has neither
        /// `String` nor `OsString`, so the bytes are borrowed as text — the same
        /// divergence [`var`] already carries, with "not set" told apart from
        /// "set to nothing".
        pub fn var_os(name: &str) -> Option<&'static str> {
            loop {}
        }
    }

    pub mod str {
        use crate::std::io::Utf8Error;
        use crate::std::result::Result;

        pub fn from_utf8(bytes: &[u8]) -> Result<&str, Utf8Error> {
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

        /// What an integer `parse` answers when the digits are not one, or not one
        /// of that width. rustc names the reason in a private field; this build
        /// carries a kind byte and the corpus reads only `is_err`.
        pub struct ParseIntError {
            kind: u8,
        }
    }

    pub mod process {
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
            pub fn args(&mut self, args: &[&str]) -> &mut Command {
                loop {}
            }

            /// One environment variable, replacing any inherited value of that
            /// name. The child inherits everything else, which is what lets it
            /// find its own libraries and `PATH`.
            pub fn env(&mut self, key: &str, value: &str) -> &mut Command {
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

        /// What a child wrote, and how it ended.
        pub struct Output {
            pub status: ExitStatus,
            pub stdout: Vec<u8>,
            pub stderr: Vec<u8>,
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
}
"#;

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
) -> Option<busty_span::FileId> {
    let Some(file) = sources.add(FILE_NAME, SOURCE) else {
        diags.error(busty_diag::Code::UNSUPPORTED, busty_span::Span::DUMMY, "more than 65,535 source files");
        return None;
    };
    let ParsedFile { items: mut declared, .. } = match frontend.parse_file(file, SOURCE, diags) {
        Some(parsed) => parsed,
        None => return None,
    };
    declared.append(items);
    *items = declared;
    Some(file)
}

/// Record what each prelude routine is, now that registration has given every one
/// of them a def.
///
/// A name that does not resolve is this compiler's own defect, not the program's,
/// so it is reported with the internal code and the build stops: a prelude that
/// half-resolved would compile a call to a stub.
pub fn classify(store: &mut busty_store::Store, res: &busty_resolve::Resolution, diags: &mut Diags) -> bool {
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
    let (Some(fs), Some(io), Some(str_mod), Some(result_mod), Some(option_mod), Some(env_mod)) = (
        module(std_mod, "fs"),
        module(std_mod, "io"),
        module(std_mod, "str"),
        module(std_mod, "result"),
        module(std_mod, "option"),
        module(std_mod, "env"),
    ) else {
        diags.not_built(span, "a prelude module did not register");
        return false;
    };

    // Every name, in one pass with nothing borrowed mutably: a miss is reported
    // once and the build stops rather than compiling a call to a stub.
    let mut missing = Vec::new();
    let mut item = |module: busty_resolve::ModuleId, name: &str, ty: bool| {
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
    let fs_create_dir_all = item(fs, "create_dir_all", false);
    let fs_remove_file = item(fs, "remove_file", false);
    let fs_write = item(fs, "write", false);
    let fs_read_dir = item(fs, "read_dir", false);
    let str_from_utf8 = item(str_mod, "from_utf8", false);
    let env_var = item(env_mod, "var", false);
    let env_var_os = item(env_mod, "var_os", false);
    let Some(process_mod) = module(std_mod, "process") else {
        diags.not_built(span, "the prelude module `std::process` did not register");
        return false;
    };
    let split = item(str_mod, "Split", true);
    let parse_error = item(str_mod, "ParseIntError", true);
    let command = item(process_mod, "Command", true);
    let output = item(process_mod, "Output", true);
    let exit_status = item(process_mod, "ExitStatus", true);
    drop(item);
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
        (command, "new", Intrinsic::CommandNew),
        (command, "arg", Intrinsic::CommandArg),
        (command, "args", Intrinsic::CommandArgs),
        (command, "env", Intrinsic::CommandEnv),
        (command, "output", Intrinsic::CommandOutput),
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
        (fs_metadata, Intrinsic::FsMetadata.code()),
        (fs_create_dir_all, Intrinsic::FsCreateDirAll.code()),
        (fs_remove_file, Intrinsic::FsRemoveFile.code()),
        (fs_write, Intrinsic::FsWrite.code()),
        (fs_read_dir, Intrinsic::FsReadDir.code()),
        (str_from_utf8, Intrinsic::StrFromUtf8.code()),
        (env_var, Intrinsic::EnvVar.code()),
        (env_var_os, Intrinsic::EnvVarOs.code()),
    ];
    for (self_def, name, intrinsic) in routines {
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
        parse_error,
        command,
        output,
        exit_status,
        ok: ok_variant as u32,
        err: err_variant as u32,
        some: some_variant as u32,
    });
    store.intrinsics = intrinsics;
    true
}
