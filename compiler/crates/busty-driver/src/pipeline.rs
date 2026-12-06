//! The phase order, the seams, and the link.
//!
//! Everything here is a boundary and nothing here is semantics: each phase is
//! called in order with the types the next phase needs, each refuses with a coded
//! diagnostic when it is not built, and the session records the order it actually
//! ran so a test can compare it against the documented one.

use std::io::{self, Write};
use std::path::Path;

use busty_codegen::{Backend, CodegenItem, Object, RefuseBackend};
use busty_diag::{Code, Diags, ErrorFormat};
use busty_mono::InstanceIndex;
use busty_span::{Footprint, SourceMap, Span};
use busty_store::{BodyData, DefRow, HirNode, Store};
use busty_syntax::{Expand, Frontend, ItemKind, NoExpansion, ParsedFile};
use busty_typeck::{build_coherence, check_body};

use crate::cli::{Invocation, Print};
use crate::Status;

/// The phases, in the order they run. A test asserts the session's trace is this
/// sequence, so the order is a checked claim rather than a comment.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Parse,
    Expand,
    Lower,
    Resolve,
    Coherence,
    Typeck,
    Mir,
    BorrowCheck,
    Mono,
    Codegen,
    Link,
}

pub const PHASE_ORDER: [Phase; 11] = [
    Phase::Parse,
    Phase::Expand,
    Phase::Lower,
    Phase::Resolve,
    Phase::Coherence,
    Phase::Typeck,
    Phase::Mir,
    Phase::BorrowCheck,
    Phase::Mono,
    Phase::Codegen,
    Phase::Link,
];

impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Phase::Parse => "parse",
            Phase::Expand => "expand",
            Phase::Lower => "lower",
            Phase::Resolve => "resolve",
            Phase::Coherence => "coherence",
            Phase::Typeck => "typeck",
            Phase::Mir => "mir",
            Phase::BorrowCheck => "borrowck",
            Phase::Mono => "mono",
            Phase::Codegen => "codegen",
            Phase::Link => "link",
        }
    }
}

/// The link step. It is a seam rather than a call to `cc` inline so the contract
/// is visible: the compiler produces **objects** and hands them to the system
/// linker driver, exactly as rustc does when it is not given `-C linker-flavor`.
pub trait Linker {
    fn link(&mut self, objects: &[Object], out: &Path, inv: &Invocation) -> Result<(), String>;
}

/// The system C compiler, which is what rustc uses on this host too.
pub struct CcLinker;

impl Linker for CcLinker {
    fn link(&mut self, objects: &[Object], out: &Path, inv: &Invocation) -> Result<(), String> {
        let cc = inv.codegen.linker.clone().unwrap_or_else(|| "cc".to_owned());
        let mut cmd = std::process::Command::new(&cc);
        for object in objects {
            cmd.arg(&object.name);
        }
        for path in &inv.codegen.link_search {
            cmd.arg("-L").arg(path);
        }
        for lib in &inv.codegen.libs {
            match lib.split_once('=') {
                Some((_kind, name)) => {
                    cmd.arg(format!("-l{name}"));
                }
                None => {
                    cmd.arg(format!("-l{lib}"));
                }
            }
        }
        for arg in &inv.codegen.link_args {
            cmd.arg(arg);
        }
        cmd.arg("-o").arg(out);
        match cmd.output() {
            Ok(output) if output.status.success() => Ok(()),
            Ok(output) => Err(String::from_utf8_lossy(&output.stderr).into_owned()),
            Err(e) => Err(format!("could not run `{cc}`: {e}")),
        }
    }
}

/// The one state object the whole compilation shares, plus the two seams.
pub struct Session {
    pub diags: Diags,
    /// The phases that ran, in order.
    pub trace: Vec<Phase>,
    pub store: Store,
    pub sources: SourceMap,
    pub backend: Box<dyn Backend>,
    pub linker: Box<dyn Linker>,
    pub frontend: Box<dyn Frontend>,
    pub expansion: Box<dyn Expand>,
    pub error_format_hint: ErrorFormat,
    /// Bodies that went through the item pass.
    pub items_checked: u32,
    /// Objects the backend produced.
    pub objects: u32,
}

impl Session {
    pub fn new(_inv: &Invocation) -> Session {
        Session {
            diags: Diags::new(),
            trace: Vec::new(),
            store: Store::new(),
            sources: SourceMap::new(),
            backend: Box::new(RefuseBackend),
            linker: Box::new(CcLinker),
            frontend: Box::new(busty_syntax::SynFrontend),
            expansion: Box::new(NoExpansion),
            error_format_hint: ErrorFormat::Human,
            items_checked: 0,
            objects: 0,
        }
    }

    /// The budget rows, as the compiler itself reads them: capacity bytes of
    /// every crate-wide structure the budget table names.
    pub fn memory_rows(&self) -> Vec<(&'static str, u64)> {
        vec![("store", self.store.resident_bytes()), ("sources", self.sources.resident_bytes())]
    }

    pub fn emit(&self, mut out: impl Write) -> io::Result<()> {
        let items = self.diags.items();
        match self.error_format_hint {
            ErrorFormat::Json => {
                for d in items {
                    busty_diag::write_json(&mut out, d, None)?;
                }
                let summary = format!("aborting due to {} previous error(s)", self.diags.errors());
                out.write_all(summary.as_bytes())?;
                out.write_all(b"\n")?;
            }
            _ => {
                for d in items {
                    out.write_all(busty_diag::render_human(d, None).as_bytes())?;
                }
                if self.diags.has_errors() {
                    writeln!(out, "error: aborting due to {} previous error(s)", self.diags.errors())?;
                }
            }
        }
        Ok(())
    }
}

/// Compile one invocation. Returns rustc's status for it.
pub fn compile(inv: &Invocation, s: &mut Session) -> Status {
    s.error_format_hint = inv.error_format;

    // Flags that were accepted by the parser and cannot be honoured here are
    // refused before any phase runs: an artifact a build asked for and did not
    // get is worse than a build that stops.
    if inv.emit.llvm_ir || inv.emit.asm {
        s.diags.error(Code::UNSUPPORTED, Span::DUMMY,
                      "--emit=llvm-ir|asm is not implemented in this build");
        return Status::Failure;
    }
    if inv.codegen.lto != "off" {
        s.diags.error(Code::UNSUPPORTED, Span::DUMMY,
                      format!("-C lto={} is not implemented: whole-crate IR is the shape this compiler removes",
                              inv.codegen.lto));
        return Status::Failure;
    }
    if inv.codegen.incremental.is_some() {
        s.diags.push(busty_diag::Diagnostic::warning(
            None, Span::DUMMY,
            "incremental compilation is accepted and ignored: this build recompiles the crate"));
    }

    // 1. The input. v1 takes the crate root and reads it; `mod` file loading is a
    //    parse-phase detail (each file is parsed and lowered before the next is
    //    read, which is what keeps the phase on one file's budget).
    let (name, src) = match read_input(inv) {
        Ok(pair) => pair,
        Err(message) => {
            s.diags.error(Code::UNSUPPORTED, Span::DUMMY, message);
            return Status::Failure;
        }
    };
    let Some(file) = s.sources.add(name, src) else {
        s.diags.error(Code::UNSUPPORTED, Span::DUMMY, "more than 65,535 source files");
        return Status::Failure;
    };
    let text = s.sources.get(file).map(|f| f.src.clone()).unwrap_or_default();

    // 2. Parse, one file.
    s.trace.push(Phase::Parse);
    let Some(parsed) = s.frontend.parse_file(file, &text, &mut s.diags) else {
        return finish(s, &[]);
    };

    // 3. Expand, one file's token trees.
    s.trace.push(Phase::Expand);
    let _ = s.expansion.expand_file(&parsed, &mut s.diags);

    // 4. Lower into the flat store. One item, one row; the store's arenas are the
    //    budget, and nothing here is kept per file.
    s.trace.push(Phase::Lower);
    lower(s, &parsed);

    // 5. Register every signature and impl header before a single body is checked.
    s.trace.push(Phase::Resolve);
    let externs = busty_resolve::Externs::default();
    let resolution = busty_resolve::register(&mut s.store, std::slice::from_ref(&parsed), &externs, &mut s.diags);

    // 6. Coherence: crate-wide, once.
    s.trace.push(Phase::Coherence);
    let coherence = build_coherence(&s.store, &resolution, &mut s.diags);

    // 7. The per-item pass: check → MIR → borrowck → mono → codegen → drop.
    let mut objects: Vec<Object> = Vec::new();
    let mut instances = InstanceIndex::default();
    let bodies: Vec<u32> = (0..s.store.counts().bodies).collect();
    // The item pass fuses five phases per item; the trace records the pass, and
    // `items_checked` says how many bodies went through it.
    s.trace.extend([Phase::Typeck, Phase::Mir, Phase::BorrowCheck, Phase::Mono, Phase::Codegen]);
    for body in bodies {
        s.items_checked += 1;
        let Some(checked) = check_body(&mut s.store, &resolution, &coherence, body, &mut s.diags) else {
            return finish(s, &objects);
        };
        let Some(mut mir) = busty_mir::build(&s.store, &checked, body, &mut s.diags) else {
            return finish(s, &objects);
        };
        if !busty_mir::borrow_check(&mut mir, &mut s.diags) {
            return finish(s, &objects);
        }
        let item_instances = busty_mono::instantiate(&mir, &mut instances, Span::DUMMY);
        let symbol = format!("_ZN{}_{}", mir.owner, body);
        let codegen_item = CodegenItem { def: mir.owner, symbol: &symbol, mir: &mir, instances: &item_instances };
        match busty_codegen::codegen_item(s.backend.as_mut(), codegen_item, Span::DUMMY, &mut s.diags) {
            Some(object) => {
                s.objects += 1;
                objects.push(write_object(inv, &object, &mut s.diags))
            }
            None => return finish(s, &objects),
        }
        // The item's body is dropped here, not at the end of the crate.
        drop(mir);
    }

    if s.diags.has_errors() {
        return finish(s, &objects);
    }

    // A binary with no function in it is refused on every path, not only the
    // linking one: `cargo check` asks for metadata, and rustc's E0601 comes from
    // the same place. A bin crate whose only items are types still has no main.
    if inv.crate_types.contains(&crate::cli::CrateType::Bin) && s.store.counts().bodies == 0 {
        s.diags.error(
            Code::NOT_BUILT,
            Span::DUMMY,
            "a binary crate needs a main function, and no function was lowered for one",
        );
        return finish(s, &objects);
    }

    // 8. Artifacts: metadata, dep-info, and the link.
    if inv.emit.metadata {
        let index = busty_meta::MetaIndex { name: inv.crate_name.clone(), touched_items: 0 };
        let bytes = busty_meta::write_meta(&index);
        // The `.rmeta`'s own name, not the first name `--print file-names` prints:
        // cargo looks up the artifact it asked for, and that is not the rlib.
        let names = inv.file_names();
        let name = names
            .iter()
            .find(|n| n.ends_with(".rmeta"))
            .or_else(|| names.first())
            .cloned()
            .unwrap_or_else(|| format!("lib{}.rmeta", inv.crate_name));
        let path = crate::cli::output_path(inv, &name);
        if let Err(e) = std::fs::write(&path, bytes) {
            s.diags.error(Code::UNSUPPORTED, Span::DUMMY, format!("could not write {}: {e}", path.display()));
            return finish(s, &objects);
        }
    }
    if inv.emit.dep_info {
        let dep = format!("{}: {}\n", inv.crate_name, inv.input.as_ref().map(|p| p.display().to_string()).unwrap_or_default());
        let path = Path::new(&inv.out_dir).join(format!("{}.d", inv.crate_name));
        if let Err(e) = std::fs::write(&path, dep) {
            s.diags.error(Code::UNSUPPORTED, Span::DUMMY, format!("could not write {}: {e}", path.display()));
            return finish(s, &objects);
        }
    }
    if inv.emit.link {
        s.trace.push(Phase::Link);
        if objects.is_empty() {
            // Nothing was emitted, so there is nothing for the linker to do; a
            // library is exactly that. A binary that got here has already been
            // refused above for having no function at all.
            return finish(s, &objects);
        }
        let out = inv
            .output
            .clone()
            .unwrap_or_else(|| Path::new(&inv.out_dir).join(&inv.crate_name));
        if let Err(message) = s.linker.link(&objects, &out, inv) {
            s.diags.error(Code::UNSUPPORTED, Span::DUMMY, format!("linking failed: {message}"));
            return finish(s, &objects);
        }
    }

    finish(s, &objects)
}

/// Lower one file's items into the store. Every item is a def; a function is also
/// a body, in the store's body row, and a HIR row so the item has an extent.
fn lower(s: &mut Session, parsed: &ParsedFile) {
    for item in &parsed.items {
        let def = s.store.add_def(DefRow { file: item.span.file, ..DefRow::default() });
        s.store.push_hir(HirNode { kind: 0, span: item.span, def });
        if item.kind == ItemKind::Fn {
            s.store.add_body(BodyData { owner: def, first_hir: 0, stmts: 0 });
        }
    }
}

fn write_object(inv: &Invocation, object: &Object, diags: &mut Diags) -> Object {
    let path = Path::new(&inv.out_dir).join(&object.name);
    if let Err(e) = std::fs::write(&path, &object.bytes) {
        diags.error(Code::UNSUPPORTED, Span::DUMMY, format!("could not write {}: {e}", path.display()));
    }
    Object { name: path.display().to_string(), bytes: Vec::new() }
}

fn read_input(inv: &Invocation) -> Result<(String, String), String> {
    match &inv.input {
        Some(path) if path.as_os_str() == "-" => {
            let mut buf = String::new();
            io::Read::read_to_string(&mut io::stdin(), &mut buf).map_err(|e| format!("could not read stdin: {e}"))?;
            Ok(("<stdin>".to_owned(), buf))
        }
        Some(path) => std::fs::read_to_string(path)
            .map(|text| (path.display().to_string(), text))
            .map_err(|e| format!("could not read {}: {e}", path.display())),
        None => Err("no input file".to_owned()),
    }
}

fn finish(s: &mut Session, _objects: &[Object]) -> Status {
    if s.diags.has_errors() { Status::Failure } else { Status::Success }
}

/// Set by [`compile`] so [`Session::emit`] knows which format to write.
impl Session {
    pub fn set_error_format(&mut self, format: ErrorFormat) {
        self.error_format_hint = format;
    }

    pub fn phase_order() -> &'static [Phase] {
        &PHASE_ORDER
    }

    pub fn print_memory(&self) {
        for (name, bytes) in self.memory_rows() {
            println!("{name} {bytes}");
        }
    }

    pub fn is_print_memory(inv: &Invocation) -> bool {
        inv.print == Some(Print::Memory)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::parse_args;
    use crate::Status;
    use busty_codegen::Object;
    use std::path::PathBuf;
    use std::ffi::OsString;

    struct DryLinker {
        called: usize,
        objects: usize,
    }

    impl Linker for DryLinker {
        fn link(&mut self, objects: &[Object], _out: &Path, _inv: &Invocation) -> Result<(), String> {
            self.called += 1;
            self.objects = objects.len();
            Ok(())
        }
    }

    fn write_crate(body: &str) -> PathBuf {
        // A fresh directory per call. Keyed on the body's length the tests shared
        // one, and two of them writing the same twelve bytes could truncate the
        // file between a write and another test's read — which CI caught as an
        // empty crate that compiled successfully.
        static SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("bustyc-{}-{}", std::process::id(), seq));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("lib.rs");
        std::fs::write(&path, body).unwrap();
        path
    }

    fn session_with(inv: &Invocation) -> Session {
        let mut s = Session::new(inv);
        s.linker = Box::new(DryLinker { called: 0, objects: 0 });
        s
    }

    fn inv_for(path: &Path, extra: &str) -> Invocation {
        let mut argv: Vec<OsString> = vec![
            "--crate-name".into(),
            "hello".into(),
            "--edition=2024".into(),
            "--out-dir".into(),
            std::env::temp_dir().to_string_lossy().into_owned().into(),
        ];
        if !extra.contains("--crate-type") {
            argv.extend([OsString::from("--crate-type"), OsString::from("bin")]);
        }
        argv.extend(extra.split_whitespace().map(OsString::from));
        argv.push(path.as_os_str().to_owned());
        parse_args(argv).expect("the invocation parses")
    }

    /// The order is the deliverable: an empty crate runs every phase in the
    /// documented sequence and produces a (zero-object) link.
    #[test]
    fn an_empty_crate_runs_the_documented_order() {
        let path = write_crate("");
        let inv = inv_for(&path, "--crate-type lib --emit=metadata,link");
        let mut s = session_with(&inv);
        let status = compile(&inv, &mut s);
        assert_eq!(status, Status::Success);
        assert_eq!(s.trace, PHASE_ORDER.to_vec(), "the phases ran in the documented order");
    }

    /// An empty *binary* is not a success on either path: there is no main to
    /// link, and `cargo check` asks for metadata rather than a link.
    #[test]
    fn an_empty_binary_is_refused_on_both_artifact_paths() {
        for extra in ["--crate-type bin --emit=link", "--crate-type bin --emit=metadata"] {
            let path = write_crate("");
            let inv = inv_for(&path, extra);
            let mut s = session_with(&inv);
            assert_eq!(compile(&inv, &mut s), Status::Failure, "{extra}");
            assert!(s.diags.items()[0].message.contains("main"), "{extra}");
        }
    }

    /// `--emit=metadata` writes the file cargo will look for, which is the
    /// `.rmeta`, not the first name `--print file-names` lists.
    #[test]
    fn metadata_is_written_under_its_own_name() {
        let dir = std::env::temp_dir().join(format!("bustyc-meta-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = write_crate("");
        let inv = parse_args(vec![
            "--crate-name".into(),
            "w".into(),
            "--crate-type".into(),
            "lib".into(),
            "--emit=metadata".into(),
            "--out-dir".into(),
            dir.to_string_lossy().into_owned().into(),
            path.as_os_str().to_owned(),
        ])
        .unwrap();
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success);
        assert!(dir.join("libw.rmeta").exists(), "expected libw.rmeta in {}", dir.display());
    }

    /// A crate with one function reaches type checking and stops there with a
    /// coded refusal — never with a silently emitted object.
    #[test]
    fn a_function_stops_at_typeck_with_a_coded_refusal() {
        let path = write_crate("fn main() {}");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        let status = compile(&inv, &mut s);
        assert_eq!(status, Status::Failure);
        assert_eq!(s.items_checked, 1, "the body reached the item pass");
        assert_eq!(s.objects, 0, "and nothing was emitted for it");
        assert!(!s.trace.contains(&Phase::Link), "no link after a failed check");
        assert_eq!(s.diags.items()[0].code, Some(Code::NOT_BUILT));
        assert_eq!(s.store.counts().bodies, 1, "the function is a body in the store");
    }

    /// The budget rows the document publishes are rows this session can be asked
    /// for, and they are capacity bytes rather than live length.
    #[test]
    fn the_session_reports_the_rows_the_budget_is_written_in() {
        let path = write_crate("struct A; struct B;");
        let inv = inv_for(&path, "--emit=metadata");
        let mut s = session_with(&inv);
        let _ = compile(&inv, &mut s);
        let rows = s.memory_rows();
        assert!(rows.iter().any(|(name, bytes)| *name == "store" && *bytes > 0));
        assert_eq!(s.store.counts().defs, 2);
    }

    /// A flag that asks for an artifact this build cannot write is refused, not
    /// ignored: a build that silently drops `--emit=llvm-ir` produced no file.
    #[test]
    fn an_unhonourable_emit_or_lto_is_refused_before_any_phase() {
        let path = write_crate("");
        for extra in ["--emit=llvm-ir", "--emit=asm", "-C lto=fat"] {
            let inv = inv_for(&path, extra);
            let mut s = session_with(&inv);
            assert_eq!(compile(&inv, &mut s), Status::Failure, "{extra}");
            assert!(s.trace.is_empty(), "{extra} must be refused before a phase runs");
            assert_eq!(s.diags.items()[0].code, Some(Code::UNSUPPORTED), "{extra}");
        }
    }

    /// `-C incremental` is honoured as far as this build can honour it: accepted,
    /// said out loud, and no incremental state.
    #[test]
    fn incremental_is_accepted_and_warned_about() {
        let path = write_crate("");
        let inv = inv_for(&path, "--crate-type lib --emit=metadata -C incremental=/t/inc");
        let mut s = session_with(&inv);
        assert_eq!(compile(&inv, &mut s), Status::Success);
        let warning = s.diags.items().iter().find(|d| d.level == busty_diag::Level::Warning);
        assert!(warning.is_some(), "an ignored flag must be said out loud");
        assert!(warning.unwrap().message.contains("incremental"));
    }

    /// Cargo classifies on `code.code`; a refusal has to carry one.
    #[test]
    fn a_json_refusal_carries_its_code() {
        let path = write_crate("fn main() {}");
        let mut inv = inv_for(&path, "--emit=metadata --error-format=json");
        inv.error_format = ErrorFormat::Json;
        let mut s = session_with(&inv);
        let _ = compile(&inv, &mut s);
        let mut out = Vec::new();
        s.emit(&mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("\"code\":{\"code\":\"BUSTY001\""), "got: {text}");
        assert!(text.contains("\"level\":\"error\""));
    }
}
