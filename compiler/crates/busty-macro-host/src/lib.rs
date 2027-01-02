//! The proc-macro host: a proc-macro crate is a dylib, and this is the side of the
//! `proc_macro` bridge that answers it.
//!
//! rustc does not invent the proc-macro ABI and neither does this crate. A
//! `--crate-type proc-macro` compilation links the sysroot's `proc_macro` crate,
//! which speaks a versioned client/server protocol: the dylib exports one
//! `#[used] static __rustc_proc_macro_decls_<hash>__: &[ProcMacro]` holding its
//! macros' names, kinds and `Client<I, O>` function pointers, and the compiler
//! supplies the *server* side — token streams, symbols and spans — through the
//! `proc_macro::bridge` module. This crate is that server. It loads the dylib and
//! registers its declarations exactly as rustc's own loader does, and it answers
//! one expansion through the real client, so the contract is the one rustc
//! implements rather than a mock of it.
//!
//! What that buys and what it costs, said plainly:
//!
//! - The bridge is `#[unstable]` (`proc_macro_internals`), so this crate is
//!   compiled with `RUSTC_BOOTSTRAP=busty_macro_host` from `compiler/.cargo/config.toml`
//!   — scoped to this crate, and every other crate in the workspace stays on the
//!   stable channel. The bridge's ABI is version-locked to the sysroot that built
//!   the dylib and this host; a toolchain bump is the one event that can break it,
//!   which is why `rustc_release()` is published in every measurement.
//! - Spans are opaque ids. The host has no source map, so a token that a macro
//!   returns carries no position; the compiler that consumes the tokens attaches
//!   them to the invocation it expanded. `span_byte_range`, `span_file`,
//!   `span_line` and friends need that source text and are **refused by name**,
//!   never approximated.
//! - Only the derive entry point is wired. `ProcMacro::Attr` and `ProcMacro::Bang`
//!   are recognised and refused by kind, because the compiler has no surface for
//!   them yet.
//! - The `proc_macro` API surface is implemented only where the derive path needs
//!   it. Every other method records a refusal naming itself, answers with a value
//!   its own signature permits, and lets the expansion finish; [`expand_derive`]
//!   discards that expansion and returns the marker as
//!   [`ErrorCode::ApiNotImplemented`] — a coded refusal carrying the macro's name,
//!   not a crash and not a silent default. Refusal is carried by the marker rather
//!   than by a panic so that this host needs no unwind tables: `panic = "abort"`
//!   cannot carry a message across the bridge's callbacks.

#![feature(proc_macro_internals)]
#![allow(internal_features)]

// `proc_macro` is a sysroot crate, and edition 2024 does not put it in the extern
// prelude: the host links it deliberately, because the bridge it hosts is that
// crate's own protocol.
extern crate proc_macro;

mod bridge;
pub mod json;
pub mod process;

use std::path::{Path, PathBuf};

/// The prefix rustc gives the symbol a proc-macro dylib exports its declarations
/// under; the suffix is a stable crate id this host does not try to derive.
pub const DECLS_SYMBOL_PREFIX: &str = "__rustc_proc_macro_decls_";

/// The marker that opens a `bustc`-built proc-macro dylib's declaration table, and
/// the line that closes it.
///
/// `bustc` has no `proc_macro` bridge: its dylibs declare their macros in a text
/// table this host reads out of the artifact's bytes, because a `bustc`-built
/// crate exports no `__rustc_proc_macro_decls_*` symbol and could not — the bridge
/// is rustc's own client ABI. `docs/proc-macro-hosting.md` is the contract; the
/// marker and these two constants are one definition in
/// `busty_driver::prelude::{PROC_MACRO_DECLS_MARKER, PROC_MACRO_DECLS_END}`, and a
/// test holds them equal.
pub const BUSTC_DECLS_MARKER: &str = "__busty_proc_macro_decls_v1__";
pub const BUSTC_DECLS_END: &str = ".end";

/// The three symbols a `bustc`-built proc-macro dylib exports for an expansion, and
/// the words an answer can carry instead of a length.
///
/// A `bustc` dylib speaks no `proc_macro` bridge (`DECLS_SYMBOL_PREFIX` is rustc's
/// client ABI and this compiler does not implement it), so it carries the
/// declaration table above for *what* it declares and these three functions for
/// *how* one is expanded:
///
/// - `BUSTC_PUT_SYMBOL`, `fn(usize, usize) -> usize`: store one byte of the pending
///   request at an index — the derive's name first, then the item's tokens;
/// - `BUSTC_EXPAND_SYMBOL`, `fn(usize, usize) -> usize`: expand the derive named by
///   the request's first `usize` bytes over the `usize` bytes after it, answering
///   the length of the output token text or one of the sentinels below;
/// - `BUSTC_ANSWER_SYMBOL`, `fn(usize) -> usize`: the byte at an index of that
///   output, `0` past its end.
///
/// Every position is a `usize` because the compiler that generates these functions
/// refuses `extern "C"` functions: the ABI is `bustc`'s own, scalar-only by
/// construction. Bytes cross one call at a time in both directions rather than as a
/// pointer, which keeps every buffer on one allocator's side of the boundary. The
/// spellings are one definition in `busty_driver::prelude`, and a test in that
/// crate holds them equal to these.
pub const BUSTC_PUT_SYMBOL: &str = "busty_proc_macro_put_v1";
pub const BUSTC_EXPAND_SYMBOL: &str = "busty_proc_macro_expand_v1";
pub const BUSTC_ANSWER_SYMBOL: &str = "busty_proc_macro_answer_v1";
pub const BUSTC_NO_SUCH_MACRO: usize = usize::MAX;
pub const BUSTC_BAD_INPUT: usize = usize::MAX - 1;
pub const BUSTC_TOO_LARGE: usize = usize::MAX - 2;

/// The prefix of the metadata symbol rustc embeds, whose middle word is the crate
/// name. The declarations symbol only carries a hash, so this is where the name
/// a diagnostic quotes comes from.
pub const METADATA_SYMBOL_PREFIX: &str = "rust_metadata_";

/// What a proc-macro declaration can be. The derive path is the one the compiler
/// calls; the other two are recognised so a refusal can say which it met.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MacroKind {
    Derive,
    Attribute,
    FunctionLike,
}

impl MacroKind {
    /// With its article, for a sentence: "an attribute macro", "a derive macro".
    pub fn described(self) -> &'static str {
        match self {
            MacroKind::Derive => "a derive",
            MacroKind::Attribute => "an attribute",
            MacroKind::FunctionLike => "a function-like",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            MacroKind::Derive => "derive",
            MacroKind::Attribute => "attribute",
            MacroKind::FunctionLike => "function-like",
        }
    }

    pub fn parse(text: &str) -> Option<MacroKind> {
        match text {
            "derive" => Some(MacroKind::Derive),
            "attribute" | "attr" => Some(MacroKind::Attribute),
            "function-like" | "bang" => Some(MacroKind::FunctionLike),
            _ => None,
        }
    }
}

/// One macro a dylib declares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MacroInfo {
    pub name: String,
    pub kind: MacroKind,
    /// The helper attributes a derive registers (`#[proc_macro_derive(X, attributes(a))]`).
    pub helper_attributes: Vec<String>,
}

/// Why an expansion did not happen. Every variant is a coded refusal a caller can
/// print; none of them is a panic escaping the host.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ErrorCode {
    /// The dylib could not be opened or a required symbol was missing.
    Load,
    /// The file could not be read at all.
    Io,
    /// The item tokens handed to the host do not lex. That is the compiler's
    /// mistake, not the macro's: it is reported as a refusal rather than a panic.
    BadInput,
    /// The dylib loads but declares no `__rustc_proc_macro_decls_*` symbol.
    NotAProcMacroCrate,
    /// The crate declares macros, but not one by that name.
    NoSuchMacro,
    /// Two loaded crates declare a derive by that name and the path is unqualified.
    Ambiguous,
    /// The name exists with a different kind (`Attr` where `Derive` was asked for).
    WrongKind,
    /// The macro panicked. The message is its payload.
    Panicked,
    /// A macro called a `proc_macro` API this host does not implement.
    ApiNotImplemented,
    /// The dylib was built by *this* compiler (`bustc`), so it declares its macros
    /// in `bustc`'s own table — which this loader reads — and not through the
    /// `proc_macro` bridge. Naming it apart from [`ErrorCode::ApiNotImplemented`]
    /// keeps "the macro asked for something" and "this artifact's protocol is the
    /// other one" from reading as the same failure.
    BustcAbi,
    /// The macro emitted an error diagnostic.
    MacroDiagnostic,
    /// The host speaks a different release of the bridge protocol than this
    /// compiler, so it is never handed a dylib to load.
    ProtocolMismatch,
    /// A process-mode host exited without answering.
    HostExited,
    /// The macro printed so much to the host's stdout that the client could not
    /// find its answer among the lines. Distinct from [`ErrorCode::HostExited`]:
    /// the host is alive, and the macro flooded the pipe the answers share.
    Flooded,
    /// The expansion is longer than the answer buffer a `bustc`-built dylib carries
    /// back, so the host has bytes it cannot read. A limit of this build's
    /// transport, not a failure of the macro: the answer itself was produced.
    AnswerTooLarge,
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::Load => "host/load",
            ErrorCode::Io => "host/io",
            ErrorCode::BadInput => "host/bad-input",
            ErrorCode::NotAProcMacroCrate => "host/not-a-proc-macro-crate",
            ErrorCode::NoSuchMacro => "host/no-such-macro",
            ErrorCode::Ambiguous => "host/ambiguous-macro",
            ErrorCode::WrongKind => "host/wrong-kind",
            ErrorCode::Panicked => "host/macro-panicked",
            ErrorCode::ApiNotImplemented => "host/api-not-implemented",
            ErrorCode::BustcAbi => "host/bustc-abi",
            ErrorCode::MacroDiagnostic => "host/macro-diagnostic",
            ErrorCode::ProtocolMismatch => "host/protocol-mismatch",
            ErrorCode::HostExited => "host/host-exited",
            ErrorCode::Flooded => "host/flooded",
            ErrorCode::AnswerTooLarge => "host/answer-too-large",
        }
    }

    pub fn parse(text: &str) -> Option<ErrorCode> {
        Some(match text {
            "host/load" => ErrorCode::Load,
            "host/io" => ErrorCode::Io,
            "host/bad-input" => ErrorCode::BadInput,
            "host/not-a-proc-macro-crate" => ErrorCode::NotAProcMacroCrate,
            "host/no-such-macro" => ErrorCode::NoSuchMacro,
            "host/ambiguous-macro" => ErrorCode::Ambiguous,
            "host/wrong-kind" => ErrorCode::WrongKind,
            "host/macro-panicked" => ErrorCode::Panicked,
            "host/api-not-implemented" => ErrorCode::ApiNotImplemented,
            "host/bustc-abi" => ErrorCode::BustcAbi,
            "host/macro-diagnostic" => ErrorCode::MacroDiagnostic,
            "host/protocol-mismatch" => ErrorCode::ProtocolMismatch,
            "host/host-exited" => ErrorCode::HostExited,
            "host/flooded" => ErrorCode::Flooded,
            "host/answer-too-large" => ErrorCode::AnswerTooLarge,
            _ => return None,
        })
    }
}

/// A refusal, with the crate and macro it is about so a diagnostic can name both
/// even when the caller only knows one of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MacroError {
    pub code: ErrorCode,
    pub message: String,
    pub krate: Option<String>,
    pub macro_name: Option<String>,
}

impl MacroError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> MacroError {
        MacroError { code, message: message.into(), krate: None, macro_name: None }
    }

    pub fn in_crate(mut self, krate: impl Into<String>) -> MacroError {
        self.krate = Some(krate.into());
        self
    }

    pub fn for_macro(mut self, name: impl Into<String>) -> MacroError {
        self.macro_name = Some(name.into());
        self
    }

    /// One line a diagnostic can carry verbatim: the code, the macro and crate
    /// when they are known, and the reason.
    pub fn sentence(&self) -> String {
        let mut out = format!("{}: ", self.code.as_str());
        match (&self.macro_name, &self.krate) {
            (Some(name), Some(krate)) => out.push_str(&format!("the proc macro `{name}` from crate `{krate}` ")),
            (Some(name), None) => out.push_str(&format!("the proc macro `{name}` ")),
            (None, Some(krate)) => out.push_str(&format!("crate `{krate}` ")),
            (None, None) => {}
        }
        out.push_str(&self.message);
        out
    }
}

impl std::fmt::Display for MacroError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.sentence())
    }
}

/// One loaded proc-macro crate: the dylib, its declarations, and its name.
pub struct ProcMacroCrate {
    name: String,
    path: PathBuf,
    /// The library is owned here and never unloaded while `decls` is reachable:
    /// the declaration slice points into the dylib's static data. Fields drop in
    /// declaration order, so nothing declared after `lib` may borrow from it —
    /// `declared` is owned text and `expander` is plain function pointers, which is
    /// why they are the two that are.
    decls: &'static [proc_macro::bridge::client::ProcMacro],
    /// Held for its lifetime: dropping it unloads the code `decls` points into.
    #[allow(dead_code)]
    lib: libloading::Library,
    /// A `bustc`-built dylib's declarations, when the crate was built by this
    /// compiler: it declares its macros in a text table rather than through the
    /// `proc_macro` bridge, so there is no declaration slice to walk. Exactly one
    /// of `decls` and `declared` is non-empty — [`ProcMacroCrate::load`] refuses a
    /// file that is neither.
    declared: Vec<MacroInfo>,
    /// The expander a `bustc`-built dylib exports, when it has one (copied out of
    /// `lib`, so dropping this field releases nothing):
    /// [`BUSTC_EXPAND_SYMBOL`] and [`BUSTC_ANSWER_SYMBOL`], read out of the same
    /// library `lib` holds and copied here as plain function pointers.
    expander: Option<BustcExpander>,
}

/// The three entry points of a `bustc`-built dylib, as raw function pointers.
///
/// Their signatures are that compiler's own: every position is a `usize`, because
/// `bustc` refuses `extern "C"` functions and a scalar-only signature is the one
/// both sides agree on without a header. They are declared `extern "Rust"` here
/// because that is what the callee is; the symbols were emitted by the same
/// compiler that generated the functions, and the loader checks their presence,
/// not their ABI.
#[derive(Clone, Copy)]
struct BustcExpander {
    /// `fn(index, byte) -> stored`: one byte of the pending request.
    put: unsafe extern "Rust" fn(usize, usize) -> usize,
    /// `fn(name_len, input_len) -> answer_len_or_sentinel`.
    expand: unsafe extern "Rust" fn(usize, usize) -> usize,
    /// `fn(index) -> byte_at_index_or_zero`.
    answer: unsafe extern "Rust" fn(usize) -> usize,
}

impl ProcMacroCrate {
    /// Open a proc-macro dylib and register the macros it declares.
    ///
    /// # Safety
    ///
    /// The caller must own the first precondition; the second is checked on the
    /// compiler's path before this is reached, and is still the caller's to keep
    /// when it is called directly:
    ///
    /// - **The code in `path` may run in this process.** A dylib runs arbitrary
    ///   code at load and again on every expansion, exactly as linking it would.
    ///   `path` must come from the same trust boundary as the build's other
    ///   inputs (`--extern`, a build script's output), never from data a crate
    ///   under compilation controls.
    /// - **The dylib was built by the same rustc generation as this host.** The
    ///   declaration slice is read through the `proc_macro` crate's ABI, which is
    ///   version-locked: a dylib built by a different release can abort the host
    ///   on expansion, or expand and misbehave with no diagnostic at all. The
    ///   dylib's own protocol names a crate, not a compiler, so there is no release
    ///   to read out of the file. What establishes the generation instead is
    ///   [`process::ONE_RELEASE`] on the pipe: the host and the compiler that
    ///   spawned it compare [`process::identity`] — this crate's version, the
    ///   protocol's version and the release each side was built by — before a
    ///   request is served, and a host from another generation is refused rather
    ///   than handed a dylib. The compiler builds the dylib with its own pinned
    ///   toolchain, so a host that is this compiler's release is a host this
    ///   dylib's bridge was linked against. A caller who loads a dylib directly,
    ///   as the tests and the measurement do, owns the generation itself.
    ///
    /// What is checked here: the declarations symbol exists with rustc's
    /// documented shape (`*const &'static [ProcMacro]`), it is not null, and the
    /// library outlives the slice — this type owns the `Library` and never unloads
    /// it while `decls` is reachable.
    pub unsafe fn load(path: &Path) -> Result<ProcMacroCrate, MacroError> {
        // The string table is scanned in bounded windows rather than read into
        // memory: a whole-file buffer would be charged to the load stage of the
        // hosting measurement as if it were the dylib's pages. The window is
        // dropped before `dlopen`, so the peak the measurement reads is the one
        // this process keeps.
        let read_error = |e: std::io::Error| {
            MacroError::new(ErrorCode::Io, format!("could not read {}: {e}", path.display()))
        };
        let name = crate_name_in_file(path).map_err(read_error)?;
        // A `bustc`-built crate declares its macros in the table this compiler
        // writes into the artifact, and exports no bridge symbol at all: the bridge
        // is rustc's client ABI, and this compiler does not speak it. The table is
        // read first and by itself, because a file that carries it is a proc-macro
        // crate however it was built.
        if let Some(declared) = bustc_declarations(path).map_err(read_error)? {
            // SAFETY: the caller accepted that the dylib's code runs in this process.
            let lib = unsafe { libloading::Library::new(path) }.map_err(|e| {
                MacroError::new(ErrorCode::Load, format!("could not load {}: {e}", path.display()))
                    .in_crate(name.clone())
            })?;
            let expander = unsafe { bustc_expander(&lib, path, &name) }?;
            return Ok(ProcMacroCrate {
                name,
                path: path.to_owned(),
                decls: &[],
                lib,
                declared,
                expander: Some(expander),
            });
        }
        let symbol = find_prefixed_in_file(path, DECLS_SYMBOL_PREFIX).map_err(read_error)?.ok_or_else(|| {
            MacroError::new(
                ErrorCode::NotAProcMacroCrate,
                format!(
                    "{} carries no `{DECLS_SYMBOL_PREFIX}…` symbol, so it is not a `--crate-type proc-macro` artifact",
                    path.display()
                ),
            )
            .in_crate(name.clone())
        })?;
        // SAFETY: the caller accepted that the dylib's code runs in this process.
        let lib = unsafe { libloading::Library::new(path) }.map_err(|e| {
            MacroError::new(ErrorCode::Load, format!("could not load {}: {e}", path.display())).in_crate(name.clone())
        })?;
        // SAFETY: `symbol` was found in this dylib's own bytes and carries rustc's
        // declaration prefix, so the slot is a `&'static [ProcMacro]` written by
        // the `proc-macro` crate for exactly this purpose; the null check below
        // covers the one way that can be wrong on a well-formed crate. That the
        // slot's `ProcMacro` layout matches this process's `proc_macro` is the
        // caller's precondition (same rustc generation), not something checked here.
        // The `'static` awarded to the slice is real only while the dylib stays
        // loaded, which the field order in `ProcMacroCrate` and its `Drop` establish
        // (see the struct's field comments), and the slice is read-only: expansion
        // goes through the `client` fn pointers it holds, never by rewriting it.
        let decls: &'static [proc_macro::bridge::client::ProcMacro] = unsafe {
            let slot = lib.get::<*const &'static [proc_macro::bridge::client::ProcMacro]>(symbol.as_bytes()).map_err(|e| {
                MacroError::new(ErrorCode::Load, format!("`{symbol}` in {} is not a declaration slot: {e}", path.display()))
                    .in_crate(name.clone())
            })?;
            let slot: *const &'static [proc_macro::bridge::client::ProcMacro] = *slot;
            if slot.is_null() {
                return Err(MacroError::new(
                    ErrorCode::NotAProcMacroCrate,
                    format!("`{symbol}` in {} is a null declaration slot", path.display()),
                )
                .in_crate(name));
            }
            *slot
        };
        Ok(ProcMacroCrate { name, path: path.to_owned(), decls, lib, declared: Vec::new(), expander: None })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Every macro the crate declares, in declaration order.
    pub fn macros(&self) -> Vec<MacroInfo> {
        if !self.declared.is_empty() {
            return self.declared.clone();
        }
        self.decls
            .iter()
            .map(|decl| MacroInfo {
                name: decl.name().to_owned(),
                kind: kind_of(decl),
                helper_attributes: match decl {
                    proc_macro::bridge::client::ProcMacro::CustomDerive { attributes, .. } => {
                        attributes.iter().map(|a| (*a).to_owned()).collect()
                    }
                    _ => Vec::new(),
                },
            })
            .collect()
    }

    /// Expand one derive over one item's tokens.
    ///
    /// The input is the item as source token text (rustc passes the item without
    /// its `#[derive]` attribute); the output is the token text the macro returned.
    /// It is not parsed here: the compiler that owns the syntax parses it, and a
    /// stream that does not parse is that compiler's coded refusal to make.
    pub fn expand_derive(&self, name: &str, input: &str) -> Result<String, MacroError> {
        // A `bustc`-built crate declares its macros in this compiler's own table
        // and expands them through the entry point this compiler generates into it
        // (`BUSTC_EXPAND_SYMBOL`), not through the `proc_macro` bridge: the bridge
        // is rustc's client ABI, and this compiler does not speak it. So the two
        // routes share nothing below this line but the signature.
        if !self.declared.is_empty() {
            if !self.declared.iter().any(|decl| decl.name == name) {
                return Err(MacroError::new(ErrorCode::NoSuchMacro, format!("declares no macro named `{name}`"))
                    .in_crate(self.name.clone())
                    .for_macro(name));
            }
            let Some(expander) = self.expander else {
                return Err(MacroError::new(
                    ErrorCode::BustcAbi,
                    format!(
                        "declares `{name}`, but carries no `{BUSTC_EXPAND_SYMBOL}` entry point: it was built by a `bustc` that wrote the declaration table and not the expander, and only a rebuild with this compiler gives one"
                    ),
                )
                .in_crate(self.name.clone())
                .for_macro(name));
            };
            return bustc_expand(expander, &self.name, name, input);
        }
        let input = input.parse::<proc_macro2::TokenStream>().map_err(|e| {
            MacroError::new(ErrorCode::BadInput, format!("the item tokens do not lex: {e}"))
                .in_crate(self.name.clone())
                .for_macro(name)
        })?;
        let Some(decl) = self.decls.iter().find(|decl| decl.name() == name) else {
            return Err(MacroError::new(
                ErrorCode::NoSuchMacro,
                format!("declares no macro named `{name}`"),
            )
            .in_crate(self.name.clone())
            .for_macro(name));
        };
        match decl {
            proc_macro::bridge::client::ProcMacro::CustomDerive { client, .. } => {
                match bridge::expand_derive(*client, input) {
                    Ok(tokens) => Ok(tokens),
                    Err(error) => Err(MacroError {
                        code: error.code,
                        message: error.message,
                        krate: Some(self.name.clone()),
                        macro_name: Some(name.to_owned()),
                    }),
                }
            }
            other => Err(MacroError::new(
                ErrorCode::WrongKind,
                format!("declares `{name}` as {} macro, not a derive", kind_of(other).described()),
            )
            .in_crate(self.name.clone())
            .for_macro(name)),
        }
    }
}

/// Read a `bustc`-built dylib's two expansion entry points out of its dynamic
/// symbols.
///
/// A file that carries the declaration table but not the expander was built by an
/// earlier `bustc`: it lists its derives and cannot expand one, and the refusal
/// says which symbol is missing rather than reporting a declaration this crate
/// does have.
///
/// # Safety
///
/// `lib` must be the library `path` was opened from, and it must outlive the
/// returned pointers: they point into the dylib's text, which is unmapped when the
/// library drops. The caller of [`ProcMacroCrate::load`] owns the stronger
/// precondition that the code may run in this process at all.
unsafe fn bustc_expander(lib: &libloading::Library, path: &Path, name: &str) -> Result<BustcExpander, MacroError> {
    let missing = |symbol: &str, error: libloading::Error| {
        MacroError::new(
            ErrorCode::BustcAbi,
            format!(
                "{} carries the `{BUSTC_DECLS_MARKER}` table but exports no `{symbol}` ({error}): it was built by a `bustc` that wrote the declaration table and not the expander, and only a rebuild with this compiler gives one",
                path.display()
            ),
        )
        .in_crate(name.to_owned())
    };
    // SAFETY: the caller vouched that `lib` is this process's copy of `path` and
    // that its code may run here; a `dlsym` of a function symbol is the same
    // operation the bridge path does with its declaration slot.
    let put = unsafe { lib.get::<unsafe extern "Rust" fn(usize, usize) -> usize>(BUSTC_PUT_SYMBOL.as_bytes()) }
        .map_err(|error| missing(BUSTC_PUT_SYMBOL, error))?;
    // SAFETY: the same, for the expander.
    let expand = unsafe { lib.get::<unsafe extern "Rust" fn(usize, usize) -> usize>(BUSTC_EXPAND_SYMBOL.as_bytes()) }
        .map_err(|error| missing(BUSTC_EXPAND_SYMBOL, error))?;
    // SAFETY: the same, for the answer reader.
    let answer = unsafe { lib.get::<unsafe extern "Rust" fn(usize) -> usize>(BUSTC_ANSWER_SYMBOL.as_bytes()) }
        .map_err(|error| missing(BUSTC_ANSWER_SYMBOL, error))?;
    Ok(BustcExpander { put: *put, expand: *expand, answer: *answer })
}

/// One expansion through a `bustc`-built dylib's own entry points.
///
/// The answer crosses as a length and then a byte at a time out of the dylib's
/// static buffer, because this compiler hands no allocated pointer across the
/// boundary: a pointer the loader freed would be memory two allocators disagree
/// about, and a scalar is the one shape both sides can promise.
///
/// **A panic in the expansion aborts the calling process.** The dylib carries this
/// compiler's own panic machinery, which aborts rather than unwinds, so nothing
/// here can catch it: in process mode the compiler reads `host/host-exited` and a
/// caller that loads a dylib in-process dies with it. That is the same
/// property the bridge path has and the reason the transport is a process
/// (`docs/proc-macro-hosting.md`).
fn bustc_expand(expander: BustcExpander, krate: &str, name: &str, input: &str) -> Result<String, MacroError> {
    let refusal = |code: ErrorCode, message: &str| {
        MacroError::new(code, message.to_owned()).in_crate(krate.to_owned()).for_macro(name)
    };
    // The request is the name and then the tokens, written a byte at a time: the
    // dylib owns the buffer and this side never hands it a pointer.
    let request = || name.bytes().chain(input.bytes());
    for (index, byte) in request().enumerate() {
        // SAFETY: index and byte are plain values; the callee stores the byte or
        // refuses an index past its buffer, and there is no pointer on the wire.
        if unsafe { (expander.put)(index, byte as usize) } == 0 {
            return Err(refusal(
                ErrorCode::AnswerTooLarge,
                "the item and its derive's name together are longer than the request buffer this compiler carries (65535 bytes)",
            ));
        }
    }
    // SAFETY: the request above is what the callee reads; the arguments are lengths
    // into its own buffer, so no memory crosses the boundary.
    let answer = unsafe { (expander.expand)(name.len(), input.len()) };
    match answer {
        BUSTC_NO_SUCH_MACRO => Err(refusal(ErrorCode::NoSuchMacro, &format!("declares no macro named `{name}`"))),
        BUSTC_BAD_INPUT => Err(refusal(
            ErrorCode::BadInput,
            "the item's tokens do not lex, so the derive was never called",
        )),
        BUSTC_TOO_LARGE => Err(refusal(
            ErrorCode::AnswerTooLarge,
            "the expansion is longer than the answer buffer this compiler carries back (65535 bytes)",
        )),
        len => {
            let mut out = Vec::with_capacity(len);
            for index in 0..len {
                // SAFETY: `index` is below the length the expander just reported,
                // and the answer reader belongs to the same dylib as the expander.
                out.push(unsafe { (expander.answer)(index) } as u8);
            }
            match String::from_utf8(out) {
                Ok(text) => Ok(text),
                Err(_) => Err(refusal(ErrorCode::BadInput, "the expansion is not UTF-8 text")),
            }
        }
    }
}

impl std::fmt::Debug for ProcMacroCrate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProcMacroCrate")
            .field("name", &self.name)
            .field("path", &self.path)
            .field("declarations", &self.decls.len().max(self.declared.len()))
            .finish()
    }
}

fn kind_of(decl: &proc_macro::bridge::client::ProcMacro) -> MacroKind {
    match decl {
        proc_macro::bridge::client::ProcMacro::CustomDerive { .. } => MacroKind::Derive,
        proc_macro::bridge::client::ProcMacro::Attr { .. } => MacroKind::Attribute,
        proc_macro::bridge::client::ProcMacro::Bang { .. } => MacroKind::FunctionLike,
    }
}

/// The window a dylib's string table is scanned in. The scan must not hold the
/// file: a resident cost that scales with the artifact would be measured as the
/// cost of loading it, which is the row `docs/proc-macro-hosting.md` decides on.
const SCAN_WINDOW_BYTES: usize = 64 * 1024;

/// The longest string the scan will read forward for a NUL terminator. A symbol
/// name is far shorter; a longer run of bytes is not one.
const MAX_SYMBOL_BYTES: usize = 16 * 1024;

/// The first NUL-terminated string in `path` that starts with `prefix`.
///
/// rustc names the declarations symbol with a stable crate id this host cannot
/// compute, so the name is read out of the dylib's own dynamic string table
/// rather than guessed. `libloading` resolves by name, so the file has to be
/// scanned once — and it is scanned through a fixed window, so what the scan
/// costs the process does not grow with the dylib.
pub fn find_prefixed_in_file(path: &Path, prefix: &str) -> std::io::Result<Option<String>> {
    scan_for_prefix(path, prefix, SCAN_WINDOW_BYTES)
}

fn scan_for_prefix(path: &Path, prefix: &str, window_bytes: usize) -> std::io::Result<Option<String>> {
    let mut file = std::fs::File::open(path)?;
    let needle = prefix.as_bytes();
    // A candidate near a window's end may not have its terminator inside that
    // window; carrying `MAX_SYMBOL_BYTES` (plus the needle) into the next one
    // means it is seen again with its terminator, and a run longer than that is
    // not a symbol either way.
    let overlap = needle.len().saturating_sub(1) + MAX_SYMBOL_BYTES;
    let mut window = vec![0u8; window_bytes + overlap];
    let mut kept = 0usize;
    loop {
        let read = read_into(&mut file, &mut window[kept..])?;
        let filled = kept + read;
        if filled < needle.len() {
            return Ok(None);
        }
        let mut at = 0usize;
        while at + needle.len() <= filled {
            let Some(found) = window[at..filled].windows(needle.len()).position(|w| w == needle) else {
                break;
            };
            let start = at + found;
            if let Some(name) = terminated_string(&window[start..filled], prefix.len()) {
                return Ok(Some(name));
            }
            at = start + 1;
        }
        // A short read is the end of the file: nothing more can start after it.
        if read < window.len() - kept {
            return Ok(None);
        }
        kept = overlap;
        window.copy_within(filled - overlap..filled, 0);
    }
}

/// Read until `buffer` is full or the file ends; returns the bytes read.
fn read_into(file: &mut std::fs::File, buffer: &mut [u8]) -> std::io::Result<usize> {
    use std::io::Read;
    let mut filled = 0;
    while filled < buffer.len() {
        match file.read(&mut buffer[filled..])? {
            0 => break,
            n => filled += n,
        }
    }
    Ok(filled)
}

/// The NUL-terminated, printable-ASCII string at the front of `tail`, longer than
/// the prefix it starts with.
fn terminated_string(tail: &[u8], prefix_len: usize) -> Option<String> {
    let end = tail.iter().position(|b| *b == 0)?;
    if end <= prefix_len || end > MAX_SYMBOL_BYTES {
        return None;
    }
    let name = std::str::from_utf8(&tail[..end]).ok()?;
    if !name.bytes().all(|b| b.is_ascii_graphic()) {
        return None;
    }
    Some(name.to_owned())
}

/// The crate's name, read from the metadata symbol rustc embeds
/// (`rust_metadata_<crate>_<hex>`), or from the file name when that symbol is
/// absent (a `strip`ped dylib). The name is only used in diagnostics.
/// The macros a `bustc`-built dylib declares, read from the table this compiler
/// writes into it; `None` when the file carries no table.
///
/// The table's shape is one marker line, then one line per macro
/// (`name|kind|helper,helper`), then the end marker — `PROC_MACRO_DECLS_MARKER`,
/// `PROC_MACRO_DECLS_END` and the writer are `busty_driver`'s, and a test holds the
/// two spellings equal. It is read out of the file's bytes rather than through a
/// symbol because the table is a string literal in a `pub fn` the crate does not
/// call: no symbol name carries it, and no calling convention is involved in
/// finding it.
///
/// A table that opens and never closes is not a table this host can trust — a
/// literal truncated by nothing this side can see — so it is `None` and the caller
/// reports the file as not a proc-macro crate rather than listing half of it.
pub fn bustc_declarations(path: &Path) -> std::io::Result<Option<Vec<MacroInfo>>> {
    let mut file = std::fs::File::open(path)?;
    let marker = BUSTC_DECLS_MARKER.as_bytes();
    let end_marker = BUSTC_DECLS_END.as_bytes();
    // The table is a few hundred bytes in an artifact this host is about to map,
    // so the artifact is scanned through a fixed window rather than read whole: a
    // proc-macro dylib built by this compiler can be over a gigabyte, and holding
    // it resident just to find the table charges the load stage for the artifact
    // the loader has not asked for yet.
    const WINDOW_BYTES: usize = 64 * 1024;
    // A table that has not ended after this many bytes is not a table this host
    // can trust, and reading on would be an unbounded allocation again.
    const MAX_TABLE_BYTES: usize = 1024 * 1024;
    let overlap = marker.len().saturating_sub(1);
    let mut window = vec![0u8; WINDOW_BYTES + overlap];
    let mut kept = 0usize;
    let mut table = Vec::new();
    let mut in_table = false;
    let mut taken = 0usize;
    loop {
        let read = read_into(&mut file, &mut window[kept..])?;
        let filled = kept + read;
        let mut at = 0usize;
        while at < filled {
            if !in_table {
                let Some(found) = find_bytes(&window[at..filled], marker) else { break };
                at += found + marker.len();
                in_table = true;
            } else {
                let Some(found) = find_bytes(&window[at..filled], end_marker) else {
                    at = filled;
                    break;
                };
                table.extend_from_slice(&window[at..at + found]);
                let text = String::from_utf8_lossy(&table);
                return Ok(parse_table(&text));
            }
        }
        if in_table {
            table.extend_from_slice(&window[at..filled]);
            taken += filled - at;
            if taken > MAX_TABLE_BYTES {
                return Ok(None);
            }
        }
        // A short read is the end of the file: nothing more can start after it.
        if read < window.len() - kept {
            return Ok(None);
        }
        let carry = overlap.min(filled);
        kept = carry;
        window.copy_within(filled - carry..filled, 0);
    }
}

/// The macros one declaration table's body names, in order; `None` when the
/// body names none (a table with no macro is not a table this host lists).
fn parse_table(text: &str) -> Option<Vec<MacroInfo>> {
    let mut macros: Vec<MacroInfo> = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let mut fields = line.split('|');
        let (Some(name), Some(kind)) = (fields.next(), fields.next()) else { continue };
        let Some(kind) = MacroKind::parse(kind) else { continue };
        let helper_attributes = fields
            .next()
            .unwrap_or("")
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_owned)
            .collect();
        macros.push(MacroInfo { name: name.to_owned(), kind, helper_attributes });
    }
    match macros.is_empty() {
        true => None,
        false => Some(macros),
    }
}

/// The first offset of `needle` in `haystack`.
fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|window| window == needle)
}

pub fn crate_name_in_file(path: &Path) -> std::io::Result<String> {
    if let Some(symbol) = find_prefixed_in_file(path, METADATA_SYMBOL_PREFIX)? {
        let rest = &symbol[METADATA_SYMBOL_PREFIX.len()..];
        return Ok(name_before_hash(rest).unwrap_or(rest).to_owned());
    }
    Ok(file_stem_name(path))
}

/// `<crate>_<hex>` with the hash read from the right.
///
/// rustc's metadata hash is a fixed-width crate id with leading zeros dropped, so
/// its written length is anywhere from one to sixteen hex digits. Splitting at the
/// last `_` and requiring exactly sixteen puts a short hash back inside the crate
/// name; a trailing run of at most sixteen hex digits is the hash.
fn name_before_hash(rest: &str) -> Option<&str> {
    let (name, hash) = rest.rsplit_once('_')?;
    if (1..=16).contains(&hash.len()) && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Some(name);
    }
    None
}

/// A dylib's name when it carries no metadata symbol: the file stem without its
/// `lib` prefix and its `-<hex>` hash.
fn file_stem_name(path: &Path) -> String {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let stem = stem.strip_prefix("lib").unwrap_or(&stem);
    match stem.rsplit_once('-') {
        Some((name, hash)) if !hash.is_empty() && hash.bytes().all(|b| b.is_ascii_hexdigit()) => name.to_owned(),
        _ => stem.to_owned(),
    }
}

/// The `rustc` release this host was compiled by, for the measurement artifacts:
/// the bridge's ABI is locked to it, so a reading without it is a reading of an
/// unknown protocol.
pub fn rustc_release() -> &'static str {
    option_env!("BUSTY_RUSTC_RELEASE").unwrap_or("unknown")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str, bytes: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("busty-macro-host-scan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        let path = dir.join(name);
        std::fs::write(&path, bytes).expect("a scratch file");
        path
    }

    #[test]
    fn a_bustc_table_lists_its_derives_with_their_helper_attributes() {
        // The table a `bustc`-built dylib carries: the marker, one line per macro,
        // and the end line. The bytes around it are the artifact's other contents,
        // because the loader reads the whole file and finds the table inside it.
        let mut bytes = b"\x7fELF some rodata \0\0".to_vec();
        bytes.extend_from_slice(BUSTC_DECLS_MARKER.as_bytes());
        bytes.extend_from_slice(b"\nGreeting|derive|\nCounter|derive|count,unit\n");
        bytes.extend_from_slice(BUSTC_DECLS_END.as_bytes());
        bytes.extend_from_slice(b"\ntrailing bytes\0");
        let path = scratch("table.so", &bytes);
        let macros = bustc_declarations(&path).expect("the file reads").expect("the table is found");
        assert_eq!(
            macros,
            vec![
                MacroInfo { name: "Greeting".to_owned(), kind: MacroKind::Derive, helper_attributes: Vec::new() },
                MacroInfo {
                    name: "Counter".to_owned(),
                    kind: MacroKind::Derive,
                    helper_attributes: vec!["count".to_owned(), "unit".to_owned()],
                },
            ]
        );
    }

    #[test]
    fn a_table_with_no_end_line_is_not_read() {
        // Half a table is not a table: a literal the loader can only see the front
        // of is a declaration list it would be guessing the rest of.
        let mut bytes = BUSTC_DECLS_MARKER.as_bytes().to_vec();
        bytes.extend_from_slice(b"\nGreeting|derive|\n");
        let path = scratch("truncated.so", &bytes);
        assert!(bustc_declarations(&path).expect("the file reads").is_none());
    }

    #[test]
    fn a_file_with_no_table_is_not_a_proc_macro_crate() {
        let path = scratch("plain.so", b"\x7fELF nothing here\0");
        assert!(bustc_declarations(&path).expect("the file reads").is_none());
    }

    #[test]
    fn the_scan_finds_a_symbol_that_straddles_a_window_boundary() {
        // The first read fills the window plus the overlap it keeps for exactly
        // this case, and the needle starts four bytes before that end: its first
        // bytes are in the first read, its terminator is in the second, and the
        // file outlives both. A scan that dropped the carried overlap would resume
        // at the boundary and never see the start of the needle.
        let window_bytes = 64;
        let overlap = DECLS_SYMBOL_PREFIX.len() - 1 + MAX_SYMBOL_BYTES;
        let first_fill = window_bytes + overlap;
        let mut bytes = vec![b'.'; first_fill - 4];
        bytes.extend_from_slice(b"__rustc_proc_macro_decls_0123456789abcdef__\0");
        bytes.resize(first_fill + window_bytes, b'.');
        assert!(bytes.len() > first_fill, "the file must be longer than one read");
        let path = scratch("boundary.bin", &bytes);
        let found = scan_for_prefix(&path, DECLS_SYMBOL_PREFIX, window_bytes).expect("the scan reads");
        assert_eq!(found.as_deref(), Some("__rustc_proc_macro_decls_0123456789abcdef__"));
    }

    #[test]
    fn the_scan_reads_the_string_it_finds_from_the_file_not_from_the_buffer() {
        // A string longer than the window still has to be read whole, and the
        // scan must not accept a run with no terminator.
        let long = format!("__rustc_proc_macro_decls_{}__", "a".repeat(200));
        let mut bytes = b"prefix\0".to_vec();
        bytes.extend_from_slice(long.as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(b"__rustc_proc_macro_decls_unterminated");
        let path = scratch("long.bin", &bytes);
        let found = scan_for_prefix(&path, DECLS_SYMBOL_PREFIX, 32).expect("the scan reads");
        assert_eq!(found.as_deref(), Some(long.as_str()), "the unterminated run at the end is not a symbol");
    }

    #[test]
    fn a_file_without_the_symbol_is_none() {
        let path = scratch("plain.bin", b"no declarations symbol here\0");
        assert_eq!(scan_for_prefix(&path, DECLS_SYMBOL_PREFIX, 64).expect("the scan reads"), None);
    }

    #[test]
    fn a_short_metadata_hash_stays_out_of_the_crate_name() {
        // rustc drops the leading zeros of the metadata hash, so a crate id can be
        // written with fewer than sixteen hex digits. Split from the right by a
        // fixed width and the hash becomes part of the name.
        assert_eq!(name_before_hash("hello_derive_0a1b2c3d4e5f67"), Some("hello_derive"));
        assert_eq!(name_before_hash("hello_derive_0123456789abcdef"), Some("hello_derive"));
        assert_eq!(name_before_hash("crate_7"), Some("crate"));
        assert_eq!(name_before_hash("my_crate_beef_0123456789abcdef"), Some("my_crate_beef"));
        assert_eq!(name_before_hash("hello_derive"), None, "no hash is not a name split");
        assert_eq!(name_before_hash("crate_nothex"), None);
        assert_eq!(name_before_hash("crate_0123456789abcdef0"), None, "a seventeen-digit run is not the hash");
    }

    #[test]
    fn a_stripped_dylibs_name_comes_from_its_file() {
        assert_eq!(file_stem_name(Path::new("/tmp/libhello_derive-0123456789abcdef.so")), "hello_derive");
        assert_eq!(file_stem_name(Path::new("/tmp/libhello_derive.so")), "hello_derive");
    }
}
