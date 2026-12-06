//! Per-item code generation, and the backend boundary.
//!
//! The measured shape: **one module, one `LLVMContext`, one object per item, and
//! both disposed before the next item is read.** `experiments/codegen-feed` prices
//! the arms on the same bundles — feed 0.2092 MiB per 1,000 items with a reused
//! context, 0.0330 with a fresh one, batch 6.021 (28.8x and 182x), and
//! `experiments/pipeline` joins it to the front half in one process: 145.297 MiB at
//! 1,000,000 lines with a fresh context per item against 171.391 with one reused,
//! while the batch arm is 242.133. One module is 24.6 MiB over an empty context
//! (52.6 against 28.0 at 100k), which is why a whole-CGU module is not an option.
//!
//! What the real backend must do differently from the prototype is the work this
//! crate exists for: the prototype built its IR from bundle rows, and this one
//! builds it from `MirBody` — real types, real terminators, real calls. Nothing
//! about the feeding shape changes; the IR's provenance does.
//!
//! ## What this backend is, exactly
//!
//! It emits **LLVM IR text, one module per item, in a module of its own**, and
//! hands each module to the system's LLVM IR assembler (`llc`, or `clang -x ir`)
//! as a child process — the same child shape the link step already has. LLVM
//! verifies and lowers every module, so an invalid module fails the build with the
//! assembler's own diagnostic instead of emitting an object nobody checked.
//!
//! What that buys: no `llvm-sys` build dependency, so `cargo test` is green on a
//! machine with no LLVM development headers, which is the property
//! `docs/busty-compiler-architecture.md` §11 chose as a feature. What it costs:
//! the IR crosses a pipe as text, and the item's context lives in the assembler
//! rather than in a `ContextGuard` of our own. `ContextPool` still enforces the
//! one-context-at-a-time rule here, because the module text *is* this backend's
//! context: it is built, handed over, and dropped before the next item starts.

use std::path::{Path, PathBuf};
use std::process::Command;

use busty_diag::{Code, Diags};
use busty_mir::{Callee, MirBody, Operand, Statement, Terminator};
use busty_mono::Instance;
use busty_span::Span;
use busty_store::DefId;

/// One item's worth of work: the body, and the instantiations it needs.
pub struct CodegenItem<'a> {
    pub def: DefId,
    pub symbol: &'a str,
    pub mir: &'a MirBody,
    pub instances: &'a [Instance],
}

/// One emitted object file's bytes.
pub struct Object {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// The seam the LLVM backend sits behind. A build without an assembler still
/// compiles the whole compiler: the driver runs the same phases and this trait
/// refuses, with a code and a reason, at the point codegen would have run.
pub trait Backend {
    /// Build, verify, optimise and emit one item, then dispose its module and
    /// context. The contract is that nothing of this item is resident after the
    /// call returns — that is what the feed's measured slope is a statement about.
    fn codegen_item(&mut self, item: CodegenItem<'_>) -> Result<Object, String>;

    /// Strings the linker needs from this backend (LLVM's runtime flavour).
    fn name(&self) -> &'static str;
}

/// The default backend when no LLVM is configured: it refuses by name.
pub struct RefuseBackend;

impl Backend for RefuseBackend {
    fn codegen_item(&mut self, _item: CodegenItem<'_>) -> Result<Object, String> {
        Err("no LLVM backend is configured in this build".to_owned())
    }

    fn name(&self) -> &'static str {
        "refuse"
    }
}

/// Codegen one item, reporting a refusal as a diagnostic.
pub fn codegen_item(
    backend: &mut dyn Backend,
    item: CodegenItem<'_>,
    span: Span,
    diags: &mut Diags,
) -> Option<Object> {
    let def = item.def;
    match backend.codegen_item(item) {
        Ok(object) => Some(object),
        Err(reason) => {
            diags.error(
                Code::NOT_BUILT,
                span,
                format!("code generation for def {def} is not possible in this build (backend: {}): {reason}",
                        backend.name()),
            );
            None
        }
    }
}

/// One `LLVMContext` per item is what the fresh-context arm measures, and the
/// type is here so the shape is visible in the tree rather than only in prose.
#[derive(Default)]
pub struct ContextPool {
    live: std::cell::Cell<u32>,
}

impl ContextPool {
    /// The invariant the budget is written on: at most one context at a time.
    /// Acquiring a second while one is live is refused — that is the batch arm's
    /// shape, and the fresh-context arm is 26.09 MiB cheaper at 1M lines.
    pub fn acquire(&self) -> Option<ContextGuard<'_>> {
        if self.live.get() != 0 {
            return None;
        }
        self.live.set(1);
        Some(ContextGuard { pool: self })
    }

    pub fn live_contexts(&self) -> u32 {
        self.live.get()
    }
}

pub struct ContextGuard<'a> {
    pool: &'a ContextPool,
}

impl Drop for ContextGuard<'_> {
    fn drop(&mut self) {
        self.pool.live.set(0);
    }
}

/// The LLVM IR text backend: one module per item, assembled to one object by a
/// child process.
pub struct LlvmBackend {
    /// Probed on the first item, so a session that never reaches codegen never
    /// looks for an assembler.
    assembler: Option<Result<Assembler, String>>,
    pool: ContextPool,
    opt_level: u8,
    triple: String,
}

/// The IR assembler this build found, and how to call it.
#[derive(Clone, Debug)]
pub struct Assembler {
    program: PathBuf,
    flavour: Flavour,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Flavour {
    /// `llc -relocation-model=pic -filetype=obj -o out in.ll`
    Llc,
    /// `clang -x ir -c -fPIC -o out in.ll`
    Clang,
}

impl Assembler {
    /// The command name, as the caller would type it — what a diagnostic names.
    pub fn program(&self) -> String {
        self.program.display().to_string()
    }

    /// The LLVM release this assembler is, read from its own `--version`. It is
    /// what `bustyc -vV` reports: this compiler links no LLVM, so the honest
    /// version to claim is the one of the tool that lowers its modules.
    pub fn llvm_version(&self) -> Option<String> {
        let output = Command::new(&self.program).arg("--version").output().ok()?;
        let text = String::from_utf8_lossy(&output.stdout);
        for line in text.lines() {
            // `?` here would leave the whole search on the first line that carries
            // no version (`LLVM (http://llvm.org/):` is one), so this is a match.
            let Some(after) = line.split("version ").nth(1) else { continue };
            let version: String = after
                .trim()
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            if version.matches('.').count() >= 1 {
                return Some(version);
            }
        }
        None
    }

    /// Probe the system for an LLVM IR assembler. `BUSTY_LLC` names one
    /// explicitly; otherwise `llc` (any versioned `llc-NN`), the toolchain's own
    /// `/usr/lib/llvm-*/bin/llc`, and `clang -x ir` are tried in that order.
    pub fn probe() -> Result<Assembler, String> {
        if let Some(path) = std::env::var_os("BUSTY_LLC") {
            let program = PathBuf::from(path);
            return match program.is_file() {
                true => Ok(Assembler { flavour: flavour_of(&program), program }),
                false => Err(format!("BUSTY_LLC names {}, which is not a file", program.display())),
            };
        }
        let mut candidates: Vec<PathBuf> = Vec::new();
        for name in ["llc", "llc-23", "llc-22", "llc-21", "llc-20", "llc-19", "llc-18", "llc-17"] {
            candidates.push(PathBuf::from(name));
        }
        for version in (14..=30).rev() {
            candidates.push(PathBuf::from(format!("/usr/lib/llvm-{version}/bin/llc")));
        }
        for candidate in candidates {
            if runs(&candidate, &["--version"]) {
                return Ok(Assembler { flavour: flavour_of(&candidate), program: candidate });
            }
        }
        for name in ["clang", "clang-23", "clang-22", "clang-21", "clang-20", "clang-19", "clang-18", "clang-17"] {
            let candidate = PathBuf::from(name);
            if runs(&candidate, &["--version"]) {
                return Ok(Assembler { flavour: flavour_of(&candidate), program: candidate });
            }
        }
        Err("no LLVM IR assembler found: `llc` and `clang` are both absent, so no module can be lowered to an object (set BUSTY_LLC to one)".to_owned())
    }
}

/// Which command line a program wants: `clang` assembles IR with `-x ir`, every
/// other name here is `llc`.
fn flavour_of(program: &Path) -> Flavour {
    let name = program.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match name.contains("clang") {
        true => Flavour::Clang,
        false => Flavour::Llc,
    }
}

/// The LLVM release `bustyc -vV` reports: the system assembler's, since this
/// compiler's IR is lowered by a child and never by a linked LLVM.
pub fn assembler_llvm_version() -> String {
    match Assembler::probe() {
        Ok(assembler) => assembler.llvm_version().unwrap_or_else(|| "unknown".to_owned()),
        Err(_) => "unknown".to_owned(),
    }
}

fn runs(program: &Path, args: &[&str]) -> bool {
    match Command::new(program).args(args).output() {
        Ok(output) => output.status.success(),
        Err(_) => false,
    }
}

impl LlvmBackend {
    pub fn new(triple: impl Into<String>, opt_level: u8) -> LlvmBackend {
        LlvmBackend { assembler: None, pool: ContextPool::default(), opt_level, triple: triple.into() }
    }

    /// The assembler this build will use, probed once and remembered — a refusal
    /// names what is missing, and the probe is not repeated per item.
    pub fn assembler(&mut self) -> Result<Assembler, String> {
        if self.assembler.is_none() {
            self.assembler = Some(Assembler::probe());
        }
        self.assembler.clone().unwrap_or_else(|| Err("the assembler probe did not run".to_owned()))
    }
}

impl Backend for LlvmBackend {
    fn codegen_item(&mut self, item: CodegenItem<'_>) -> Result<Object, String> {
        let assembler = self.assembler()?;
        let Some(context) = self.pool.acquire() else {
            return Err("a second LLVM context was requested while one was live".to_owned());
        };
        let module = self.module_text(&item)?;
        let result = assemble(&assembler, &module, self.opt_level, &self.triple);
        drop(context);
        result.map(|bytes| Object { name: format!("{}.o", item.symbol), bytes })
    }

    fn name(&self) -> &'static str {
        "llvm-text"
    }
}

impl LlvmBackend {
    /// One item's module, as LLVM IR text. This is the whole of this backend's
    /// context: it exists between the call and the assembler, and nothing of it
    /// survives the object.
    fn module_text(&self, item: &CodegenItem<'_>) -> Result<String, String> {
        let mut ir = String::new();
        ir.push_str(&format!("; item {}\n", item.symbol));
        ir.push_str(&format!("source_filename = \"busty/{}\"\n", item.symbol));
        ir.push_str(&format!("target triple = \"{}\"\n\n", self.triple));

        for (i, text) in item.mir.literals.iter().enumerate() {
            let escaped = escape_c_string(text);
            ir.push_str(&format!(
                "@.str.{i} = private unnamed_addr constant [{} x i8] c\"{escaped}\"\n",
                text.len() + 1
            ));
        }
        if !item.mir.literals.is_empty() {
            ir.push('\n');
        }

        let mut declared: Vec<&'static str> = Vec::new();
        for block in &item.mir.blocks {
            for statement in &block.statements {
                let Statement::Call { callee, .. } = statement;
                if !declared.contains(&callee.symbol()) {
                    declared.push(callee.symbol());
                }
            }
        }
        for symbol in &declared {
            match *symbol {
                "puts" => ir.push_str("declare i32 @puts(ptr noundef)\n"),
                other => return Err(format!("no LLVM declaration for `{other}`")),
            }
        }
        if !declared.is_empty() {
            ir.push('\n');
        }

        let is_main = item.symbol == "main";
        match is_main {
            true => ir.push_str("define i32 @main() {\n"),
            false => ir.push_str(&format!("define internal void @{}() {{\n", item.symbol)),
        }
        ir.push_str("start:\n");
        for block in &item.mir.blocks {
            for (i, statement) in block.statements.iter().enumerate() {
                match statement {
                    Statement::Call { callee, args, .. } => {
                        let mut rendered = Vec::with_capacity(args.len());
                        for arg in args {
                            match arg {
                                Operand::Str(index) => rendered.push(format!("ptr @.str.{index}")),
                            }
                        }
                        let callee = match callee {
                            Callee::Puts => Callee::Puts.symbol(),
                        };
                        ir.push_str(&format!(
                            "  %call.{i} = call i32 @{callee}({})\n",
                            rendered.join(", ")
                        ));
                    }
                }
            }
            match block.terminator {
                Terminator::Return if is_main => ir.push_str("  ret i32 0\n"),
                Terminator::Return => ir.push_str("  ret void\n"),
            }
        }
        ir.push_str("}\n");
        Ok(ir)
    }
}

/// Assemble one module to one object with the child, in a file of its own.
fn assemble(assembler: &Assembler, module: &str, opt_level: u8, triple: &str) -> Result<Vec<u8>, String> {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir();
    let input = dir.join(format!("bustyc-{}-{seq}.ll", std::process::id()));
    let output = dir.join(format!("bustyc-{}-{seq}.o", std::process::id()));
    std::fs::write(&input, module).map_err(|e| format!("could not write {}: {e}", input.display()))?;

    let mut command = Command::new(&assembler.program);
    match assembler.flavour {
        Flavour::Llc => {
            command
                .arg("-relocation-model=pic")
                .arg("-filetype=obj")
                .arg(format!("-O{opt_level}"))
                .arg("-o")
                .arg(&output)
                .arg(&input);
        }
        Flavour::Clang => {
            command
                .arg("-x")
                .arg("ir")
                .arg("-c")
                .arg("-fPIC")
                .arg(format!("--target={triple}"))
                .arg(format!("-O{opt_level}"))
                .arg("-o")
                .arg(&output)
                .arg(&input);
        }
    }
    let result = command.output();
    let bytes = std::fs::read(&output).ok();
    let _ = std::fs::remove_file(&input);
    let _ = std::fs::remove_file(&output);

    match result {
        Ok(output_status) if output_status.status.success() => {
            bytes.ok_or_else(|| format!("{} wrote no object", assembler.program()))
        }
        Ok(output_status) => Err(format!(
            "{} rejected the module for `{module_name}`: {}",
            assembler.program(),
            first_lines(&String::from_utf8_lossy(&output_status.stderr), 6),
            module_name = module_source(module)
        )),
        Err(e) => Err(format!("could not run {}: {e}", assembler.program())),
    }
}

fn module_source(module: &str) -> String {
    module
        .lines()
        .find_map(|line| line.strip_prefix("source_filename = \"busty/"))
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or("an item")
        .to_owned()
}

fn first_lines(text: &str, count: usize) -> String {
    text.lines().take(count).collect::<Vec<_>>().join(" | ")
}

/// One string as an LLVM `c"..."` body: bytes only, so a literal with a quote, a
/// backslash or a non-ASCII character is escaped instead of ending the constant.
fn escape_c_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 1);
    for byte in text.as_bytes() {
        match byte {
            b'"' => out.push_str("\\22"),
            b'\\' => out.push_str("\\\\"),
            0x20..=0x7e => out.push(*byte as char),
            other => out.push_str(&format!("\\{other:02X}")),
        }
    }
    out.push_str("\\00");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use busty_mir::{BasicBlock, Local, UnwindAction};

    #[test]
    fn a_second_context_is_refused_while_one_is_live() {
        let pool = ContextPool::default();
        {
            let _guard = pool.acquire().expect("first context");
            assert!(pool.acquire().is_none(), "two live contexts is the batch shape, not the feed's");
        }
        assert!(pool.acquire().is_some(), "the context is taken again after disposal");
    }

    fn hello_mir() -> MirBody {
        let mut mir = MirBody { owner: 0, locals: 1, literals: vec!["hello".to_owned()], ..MirBody::default() };
        let mut block = BasicBlock::default();
        block.statements.push(Statement::Call {
            callee: Callee::Puts,
            args: vec![Operand::Str(0)],
            dest: Local(0),
            unwind: UnwindAction::Unreachable,
        });
        mir.blocks.push(block);
        mir
    }

    #[test]
    fn one_item_is_one_module_with_its_literal_and_its_call() {
        let backend = LlvmBackend { assembler: Some(Err("test".to_owned())), pool: ContextPool::default(),
                                    opt_level: 0, triple: "x86_64-unknown-linux-gnu".to_owned() };
        let mir = hello_mir();
        let item = CodegenItem { def: 0, symbol: "main", mir: &mir, instances: &[] };
        let text = backend.module_text(&item).expect("a module");
        assert!(text.contains("@.str.0 = private unnamed_addr constant [6 x i8] c\"hello\\00\""), "{text}");
        assert!(text.contains("declare i32 @puts(ptr noundef)"));
        assert!(text.contains("define i32 @main()"));
        assert!(text.contains("ret i32 0"));
        assert!(!text.contains("@llvm.module.flags"), "nothing of the last item survives into the next module");
    }

    #[test]
    fn an_assembler_is_called_the_way_it_wants_to_be_called() {
        assert_eq!(flavour_of(Path::new("/usr/bin/llc")), Flavour::Llc);
        assert_eq!(flavour_of(Path::new("/usr/lib/llvm-18/bin/llc")), Flavour::Llc);
        assert_eq!(flavour_of(Path::new("/usr/bin/clang")), Flavour::Clang);
        assert_eq!(flavour_of(Path::new("/usr/bin/clang-18")), Flavour::Clang);
    }

    #[test]
    fn a_literal_that_would_end_the_constant_is_escaped() {
        assert_eq!(escape_c_string("a\"b\\c"), "a\\22b\\\\c\\00");
        assert_eq!(escape_c_string("caf\u{e9}"), "caf\\C3\\A9\\00");
        assert_eq!(escape_c_string(""), "\\00");
    }
}
