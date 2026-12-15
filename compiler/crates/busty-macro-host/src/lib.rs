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
    /// The machine failed, not the program and not the macro: the host process
    /// could not be started, or the dylib could not be read off the disk it was
    /// named on. Distinct from [`ErrorCode::Load`], which is about what the
    /// artifact *is*; the driver reports this one as `BUSTY007` and the run exits
    /// 2, because nothing was learned about the crate.
    HostFailure,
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
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::Load => "host/load",
            ErrorCode::HostFailure => "host/failure",
            ErrorCode::Io => "host/io",
            ErrorCode::BadInput => "host/bad-input",
            ErrorCode::NotAProcMacroCrate => "host/not-a-proc-macro-crate",
            ErrorCode::NoSuchMacro => "host/no-such-macro",
            ErrorCode::Ambiguous => "host/ambiguous-macro",
            ErrorCode::WrongKind => "host/wrong-kind",
            ErrorCode::Panicked => "host/macro-panicked",
            ErrorCode::ApiNotImplemented => "host/api-not-implemented",
            ErrorCode::MacroDiagnostic => "host/macro-diagnostic",
            ErrorCode::ProtocolMismatch => "host/protocol-mismatch",
            ErrorCode::HostExited => "host/host-exited",
            ErrorCode::Flooded => "host/flooded",
        }
    }

    pub fn parse(text: &str) -> Option<ErrorCode> {
        Some(match text {
            "host/load" => ErrorCode::Load,
            "host/failure" => ErrorCode::HostFailure,
            "host/io" => ErrorCode::Io,
            "host/bad-input" => ErrorCode::BadInput,
            "host/not-a-proc-macro-crate" => ErrorCode::NotAProcMacroCrate,
            "host/no-such-macro" => ErrorCode::NoSuchMacro,
            "host/ambiguous-macro" => ErrorCode::Ambiguous,
            "host/wrong-kind" => ErrorCode::WrongKind,
            "host/macro-panicked" => ErrorCode::Panicked,
            "host/api-not-implemented" => ErrorCode::ApiNotImplemented,
            "host/macro-diagnostic" => ErrorCode::MacroDiagnostic,
            "host/protocol-mismatch" => ErrorCode::ProtocolMismatch,
            "host/host-exited" => ErrorCode::HostExited,
            "host/flooded" => ErrorCode::Flooded,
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
    /// declaration order, so `lib` is last for the same reason.
    decls: &'static [proc_macro::bridge::client::ProcMacro],
    /// Held for its lifetime: dropping it unloads the code `decls` points into.
    #[allow(dead_code)]
    lib: libloading::Library,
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
            MacroError::new(ErrorCode::HostFailure, format!("could not read {}: {e}", path.display()))
        };
        let name = crate_name_in_file(path).map_err(read_error)?;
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
            MacroError::new(ErrorCode::HostFailure, format!("could not load {}: {e}", path.display())).in_crate(name.clone())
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
        Ok(ProcMacroCrate { name, path: path.to_owned(), decls, lib })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Every macro the crate declares, in declaration order.
    pub fn macros(&self) -> Vec<MacroInfo> {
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

impl std::fmt::Debug for ProcMacroCrate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProcMacroCrate")
            .field("name", &self.name)
            .field("path", &self.path)
            .field("declarations", &self.decls.len())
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
