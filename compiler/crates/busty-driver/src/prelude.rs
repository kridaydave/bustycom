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

    pub mod result {
        pub enum Result<T, E> {
            Ok(T),
            Err(E),
        }
    }

    pub mod option {
        pub enum Option<T> {
            Some(T),
            None,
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

    pub mod str {
        use crate::std::io::Utf8Error;
        use crate::std::result::Result;

        pub fn from_utf8(bytes: &[u8]) -> Result<&str, Utf8Error> {
            loop {}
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
    let (Some(fs), Some(io), Some(str_mod), Some(result_mod), Some(option_mod)) = (
        module(std_mod, "fs"),
        module(std_mod, "io"),
        module(std_mod, "str"),
        module(std_mod, "result"),
        module(std_mod, "option"),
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
        ok: ok_variant as u32,
        err: err_variant as u32,
        some: some_variant as u32,
    });
    store.intrinsics = intrinsics;
    true
}
