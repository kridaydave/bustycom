//! `codegen-feed` — drive real LLVM one bundle item at a time.
//!
//! Two arms over the same bundle:
//!
//! - `feed` reads one item's block, builds a module for that item, verifies it,
//!   runs the pass pipeline, emits an object, and disposes the module before the
//!   next item is read.
//! - `batch` builds every item's functions into one module, then verifies,
//!   optimises and emits once. It is the control: rustc's one-CGU shape and the
//!   direct analogue of the 16-way split's duplicated IR.
//! - `floor` measures LLVM's own floor: `--trivial 0` is an empty context and a
//!   target machine, `--trivial 1` adds one module through optimize + emit,
//!   which is the constant the feed pays once.
//! - `stats` reports what a bundle contains, so a rung's item/body/statement
//!   counts are operands on the line rather than an assumption.
//!
//! Memory is read from `/proc/self/status`: `VmHWM` is the process high-water at
//! each stage boundary, and a 1 ms sampler keeps the maximum `VmRSS` inside each
//! stage, so a stage's own peak is visible even though `VmHWM` only grows. Every
//! number is a property of this prototype at the rung it names.
//!
//! One JSON object on stdout. Exit 0 when the arm finished and every module
//! verified, 2 on bad input or a failed check, 3 when `--budget-s` ran out.

use std::ffi::{CStr, CString};
use std::fs::File;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use bundle::format::{Header, ItemBlock, ItemEntry, ENTRY_BYTES, HEADER_BYTES};
use llvm_sys::analysis::LLVMVerifyModule;
use llvm_sys::core::*;
use llvm_sys::error::{LLVMDisposeErrorMessage, LLVMGetErrorMessage};
use llvm_sys::prelude::*;
use llvm_sys::target::*;
use llvm_sys::target_machine::*;
use llvm_sys::transforms::pass_builder::*;

const MIB: f64 = (1u64 << 20) as f64;

const USAGE: &str = "usage: codegen-feed <feed|batch|floor|stats> [flags]
  feed   --bundle <file> --object <file> [--opt O2] [--context reuse|fresh]
         [--object-hashes <file>] [--max-items N] [--budget-s N] [--compact]
  batch  --bundle <file> --object <file> [--opt O2] [--max-items N]
         [--budget-s N] [--compact]
  floor  --trivial <0|1> --object <file> [--opt O2] [--compact]
  stats  --bundle <file> [--compact]";

// Stage order is the index into the sampler's array.
const ST_INIT: usize = 0;
const ST_READ: usize = 1;
const ST_DECODE: usize = 2;
const ST_BUILD: usize = 3;
const ST_VERIFY: usize = 4;
const ST_OPT: usize = 5;
const ST_EMIT: usize = 6;
const ST_DROP: usize = 7;
const STAGES: [&str; 8] = [
    "init", "read", "decode", "build", "verify", "opt", "emit", "drop",
];

static STAGE: AtomicUsize = AtomicUsize::new(ST_INIT);
static SAMPLES: AtomicU64 = AtomicU64::new(0);
static STOP: AtomicBool = AtomicBool::new(false);
static STAGE_MAX_KB: [AtomicU64; 8] = [
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
];

fn set_stage(index: usize) {
    STAGE.store(index, Ordering::Relaxed);
}

/// Parse one `kB` field out of `/proc/self/status`.
fn status_kb(field: &str) -> u64 {
    let text = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix(field) {
            return rest
                .trim_start_matches(':')
                .split_whitespace()
                .next()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
        }
    }
    0
}

unsafe fn llvm_version() -> String {
    let (mut major, mut minor, mut patch) = (0u32, 0u32, 0u32);
    LLVMGetVersion(&mut major, &mut minor, &mut patch);
    format!("{major}.{minor}.{patch}")
}

fn vm_rss_kb() -> u64 {
    status_kb("VmRSS")
}

fn vm_hwm_kb() -> u64 {
    status_kb("VmHWM")
}

fn start_sampler() -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("vmrss".into())
        .spawn(|| {
            while !STOP.load(Ordering::Relaxed) {
                let rss = vm_rss_kb();
                let at = STAGE.load(Ordering::Relaxed);
                STAGE_MAX_KB[at].fetch_max(rss, Ordering::Relaxed);
                SAMPLES.fetch_add(1, Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(1));
            }
        })
        .expect("sampler thread")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Opt {
    O0,
    O2,
}

impl Opt {
    fn pipeline(self) -> CString {
        match self {
            Opt::O0 => CString::new("default<O0>").unwrap(),
            Opt::O2 => CString::new("default<O2>").unwrap(),
        }
    }
    fn name(self) -> &'static str {
        match self {
            Opt::O0 => "O0",
            Opt::O2 => "O2",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ContextMode {
    Reuse,
    Fresh,
}

impl ContextMode {
    fn name(self) -> &'static str {
        match self {
            ContextMode::Reuse => "reuse",
            ContextMode::Fresh => "fresh",
        }
    }
}

struct Flags {
    bundle: Option<PathBuf>,
    object: Option<PathBuf>,
    /// One `item<TAB>sha256<TAB>bytes` line per emitted object, so a composed
    /// pipeline can be shown to have emitted the same bytes item for item.
    object_hashes: Option<PathBuf>,
    opt: Opt,
    context: ContextMode,
    max_items: Option<u64>,
    budget_s: Option<f64>,
    trivial: u64,
    compact: bool,
}

impl Default for Flags {
    fn default() -> Self {
        Self {
            bundle: None,
            object: None,
            object_hashes: None,
            opt: Opt::O2,
            context: ContextMode::Reuse,
            max_items: None,
            budget_s: None,
            trivial: 1,
            compact: false,
        }
    }
}

fn parse(args: &[String], allow: &[&str]) -> Result<Flags, String> {
    let mut flags = Flags::default();
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let mut value = |name: &str| {
            iter.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        let key = flag.as_str();
        if !allow.contains(&key) {
            return Err(format!("unknown flag {key:?}\n{USAGE}"));
        }
        match key {
            "--bundle" => flags.bundle = Some(PathBuf::from(value(key)?)),
            "--object" => flags.object = Some(PathBuf::from(value(key)?)),
            "--object-hashes" => flags.object_hashes = Some(PathBuf::from(value(key)?)),
            "--opt" => {
                flags.opt = match value(key)?.as_str() {
                    "O0" | "0" => Opt::O0,
                    "O2" | "2" => Opt::O2,
                    other => return Err(format!("--opt takes O0 or O2, got {other:?}")),
                }
            }
            "--context" => {
                flags.context = match value(key)?.as_str() {
                    "reuse" => ContextMode::Reuse,
                    "fresh" => ContextMode::Fresh,
                    other => return Err(format!("--context takes reuse or fresh, got {other:?}")),
                }
            }
            "--max-items" => {
                flags.max_items = Some(value(key)?.parse().map_err(|_| {
                    format!(
                        "--max-items takes a count, got {:?}",
                        value(key).unwrap_or_default()
                    )
                })?)
            }
            "--budget-s" => {
                flags.budget_s = Some(value(key)?.parse().map_err(|_| {
                    format!(
                        "--budget-s takes seconds, got {:?}",
                        value(key).unwrap_or_default()
                    )
                })?)
            }
            "--trivial" => {
                flags.trivial = value(key)?
                    .parse()
                    .map_err(|_| "--trivial takes 0 or 1".to_string())?
            }
            "--compact" => flags.compact = true,
            _ => unreachable!(),
        }
    }
    Ok(flags)
}

/// Read one emitted object into a reusable buffer and give back its sha256.
fn read_object(path: &Path, buffer: &mut Vec<u8>) -> io::Result<(String, usize)> {
    use std::io::Read;
    let mut file = File::open(path)?;
    let len = file.metadata()?.len() as usize;
    if buffer.len() != len {
        buffer.clear();
        buffer.resize(len, 0);
    }
    file.read_exact(&mut buffer[..len])?;
    Ok((flat_store::sha256_hex(&buffer[..len]), len))
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = argv.first().cloned() else {
        return fail(USAGE);
    };
    let rest = &argv[1..];
    match command.as_str() {
        "feed" => run_arm(rest, false),
        "batch" => run_arm(rest, true),
        "floor" => floor(rest),
        "stats" => stats(rest),
        "--help" | "-h" | "help" => {
            print!("{}\n", json_escape_string(USAGE));
            ExitCode::SUCCESS
        }
        other => fail(&format!("unknown command {other:?}\n{USAGE}")),
    }
}

fn fail(why: &str) -> ExitCode {
    println!("{{\"error\":{}}}", json_escape_string(why));
    ExitCode::from(2)
}

// ---------------------------------------------------------------- bundle reader

struct Reader {
    file: File,
    len: u64,
    header: Header,
    buffer: Vec<u8>,
}

impl Reader {
    fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        let mut head = [0u8; HEADER_BYTES];
        file.read_exact_at(&mut head, 0)?;
        let header = Header::decode(&head)?;
        if header.entry_bytes as usize != ENTRY_BYTES {
            return Err(bundle::format::corrupt("index entry width changed"));
        }
        Ok(Self {
            file,
            len,
            header,
            buffer: Vec::new(),
        })
    }

    fn entry(&self, index: u64) -> io::Result<ItemEntry> {
        let mut bytes = [0u8; ENTRY_BYTES];
        self.file
            .read_exact_at(&mut bytes, HEADER_BYTES as u64 + index * ENTRY_BYTES as u64)?;
        let entry = ItemEntry::decode(&bytes)?;
        if entry.off + entry.len as u64 > self.len {
            return Err(bundle::format::corrupt(
                "index points past the end of the bundle",
            ));
        }
        Ok(entry)
    }

    /// Read one block's bytes into the reusable buffer, returning its length.
    fn read_block(&mut self, entry: &ItemEntry) -> io::Result<u64> {
        if self.buffer.len() != entry.len as usize {
            self.buffer.clear();
            self.buffer.resize(entry.len as usize, 0);
        }
        self.file.read_exact_at(&mut self.buffer, entry.off)?;
        Ok(entry.len as u64)
    }

    fn decode(&self) -> io::Result<ItemBlock> {
        ItemBlock::decode(&self.buffer)
    }
}

// ---------------------------------------------------------------------- LLVM

struct Llvm {
    tm: LLVMTargetMachineRef,
    triple: CString,
    data_layout: CString,
    pipeline: CString,
}

impl Llvm {
    unsafe fn new(opt: Opt) -> Result<Self, String> {
        if LLVM_InitializeNativeTarget() != 0 {
            return Err("LLVM_InitializeNativeTarget failed".into());
        }
        if LLVM_InitializeNativeAsmPrinter() != 0 {
            return Err("LLVM_InitializeNativeAsmPrinter failed".into());
        }
        let triple = LLVMGetDefaultTargetTriple();
        if triple.is_null() {
            return Err("LLVMGetDefaultTargetTriple returned null".into());
        }
        let triple = CStr::from_ptr(triple).to_owned();
        let mut target = std::ptr::null_mut();
        let mut err = std::ptr::null_mut();
        if LLVMGetTargetFromTriple(triple.as_ptr(), &mut target, &mut err) != 0 {
            let msg = if err.is_null() {
                "LLVMGetTargetFromTriple failed".to_string()
            } else {
                let s = CStr::from_ptr(err).to_string_lossy().into_owned();
                LLVMDisposeMessage(err);
                s
            };
            return Err(msg);
        }
        let cpu = LLVMGetHostCPUName();
        let features = LLVMGetHostCPUFeatures();
        let level = match opt {
            Opt::O0 => LLVMCodeGenOptLevel::LLVMCodeGenLevelNone,
            Opt::O2 => LLVMCodeGenOptLevel::LLVMCodeGenLevelDefault,
        };
        let tm = LLVMCreateTargetMachine(
            target,
            triple.as_ptr(),
            cpu,
            features,
            level,
            LLVMRelocMode::LLVMRelocPIC,
            LLVMCodeModel::LLVMCodeModelDefault,
        );
        LLVMDisposeMessage(cpu);
        LLVMDisposeMessage(features);
        if tm.is_null() {
            return Err("LLVMCreateTargetMachine returned null".into());
        }
        let td = LLVMCreateTargetDataLayout(tm);
        let dl = LLVMCopyStringRepOfTargetData(td);
        let data_layout = CStr::from_ptr(dl).to_owned();
        LLVMDisposeMessage(dl);
        LLVMDisposeTargetData(td);
        Ok(Self {
            tm,
            triple,
            data_layout,
            pipeline: opt.pipeline(),
        })
    }

    unsafe fn new_module(&self, ctx: LLVMContextRef, name: &CStr) -> LLVMModuleRef {
        let module = LLVMModuleCreateWithNameInContext(name.as_ptr(), ctx);
        LLVMSetTarget(module, self.triple.as_ptr());
        LLVMSetDataLayout(module, self.data_layout.as_ptr());
        module
    }

    unsafe fn run_passes(
        &self,
        module: LLVMModuleRef,
        opts: LLVMPassBuilderOptionsRef,
    ) -> Result<(), String> {
        let err = LLVMRunPasses(module, self.pipeline.as_ptr(), self.tm, opts);
        if err.is_null() {
            Ok(())
        } else {
            let msg = LLVMGetErrorMessage(err);
            let text = CStr::from_ptr(msg).to_string_lossy().into_owned();
            LLVMDisposeErrorMessage(msg);
            Err(text)
        }
    }

    unsafe fn emit(&self, module: LLVMModuleRef, path: &CStr) -> Result<u64, String> {
        let mut err = std::ptr::null_mut();
        let rc = LLVMTargetMachineEmitToFile(
            self.tm,
            module,
            path.as_ptr() as *const _,
            LLVMCodeGenFileType::LLVMObjectFile,
            &mut err,
        );
        if rc != 0 {
            let msg = if err.is_null() {
                "LLVMTargetMachineEmitToFile failed".to_string()
            } else {
                let s = CStr::from_ptr(err).to_string_lossy().into_owned();
                LLVMDisposeMessage(err);
                s
            };
            return Err(msg);
        }
        let p = std::path::Path::new(std::ffi::OsStr::from_bytes(path.to_bytes()));
        Ok(std::fs::metadata(p).map(|m| m.len()).unwrap_or(0))
    }

    unsafe fn dispose(self) {
        LLVMDisposeTargetMachine(self.tm);
    }
}

#[derive(Default)]
struct Counts {
    items: u64,
    bodies: u64,
    stmts: u64,
    functions: u64,
    /// A sum of per-function IR hashes: order-independent, so two arms that
    /// built the same functions agree even with different module boundaries.
    function_hash: u64,
    /// A fold over the item rows both arms consumed.
    row_fold: u64,
}

fn fold(hash: u64, word: u64) -> u64 {
    let mut h = hash ^ word;
    h = h.wrapping_mul(0x100_0000_01b3);
    h.rotate_left(5) ^ 0x9e37_79b9_7f4a_7c15
}

unsafe fn hash_function(f: LLVMValueRef) -> u64 {
    let text = LLVMPrintValueToString(f);
    if text.is_null() {
        return 0;
    }
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for &b in CStr::from_ptr(text).to_bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    LLVMDisposeMessage(text);
    hash
}

/// One item's bodies become functions in `module`. Names are a function of the
/// item and body index only, so the feed's per-item modules and the batch's one
/// module build byte-identical function IR.
unsafe fn add_item(
    ctx: LLVMContextRef,
    module: LLVMModuleRef,
    builder: LLVMBuilderRef,
    item: u64,
    block: &ItemBlock,
    counts: &mut Counts,
) {
    let i64t = LLVMInt64TypeInContext(ctx);
    let mut params = [i64t, i64t];
    let fnty = LLVMFunctionType(i64t, params.as_mut_ptr(), 2, 0);

    if block.bodies.is_empty() {
        let name = CString::new(format!("i{item}")).unwrap();
        let f = add_function(
            builder,
            module,
            i64t,
            fnty,
            &name,
            item,
            0,
            &block.stmt_rows,
        );
        counts.functions += 1;
        counts.function_hash = counts.function_hash.wrapping_add(hash_function(f));
    } else {
        for (j, body) in block.bodies.iter().enumerate() {
            let lo = body.stmt_start as usize;
            let hi = lo + body.stmt_len as usize;
            let stmts = block.stmt_rows.get(lo..hi).unwrap_or(&[]);
            let name = CString::new(format!("i{item}_b{j}")).unwrap();
            let f = add_function(builder, module, i64t, fnty, &name, item, j as u64, stmts);
            counts.functions += 1;
            counts.function_hash = counts.function_hash.wrapping_add(hash_function(f));
        }
    }
}

unsafe fn add_function(
    builder: LLVMBuilderRef,
    module: LLVMModuleRef,
    i64t: LLVMTypeRef,
    fnty: LLVMTypeRef,
    name: &CStr,
    item: u64,
    body: u64,
    stmts: &[bundle::ir::StmtRow],
) -> LLVMValueRef {
    let f = LLVMAddFunction(module, name.as_ptr(), fnty);
    let bb =
        LLVMAppendBasicBlockInContext(LLVMGetTypeContext(i64t), f, b"entry\0".as_ptr() as *const _);
    LLVMPositionBuilderAtEnd(builder, bb);
    let a0 = LLVMGetParam(f, 0);
    let a1 = LLVMGetParam(f, 1);
    let mut acc = LLVMBuildAdd(builder, a0, a1, b"seed\0".as_ptr() as *const _);
    let anchor = LLVMConstInt(i64t, (item ^ (body << 32)) as u64, 0);
    for row in stmts {
        let c1 = LLVMConstInt(
            i64t,
            row.hash ^ (row.kind as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15),
            0,
        );
        let c2 = LLVMConstInt(
            i64t,
            (row.span.lo as u64) ^ ((row.span.width as u64) << 20),
            0,
        );
        let m = LLVMBuildMul(builder, acc, c1, b"m\0".as_ptr() as *const _);
        let x = LLVMBuildXor(builder, m, c2, b"x\0".as_ptr() as *const _);
        acc = LLVMBuildAdd(builder, x, anchor, b"s\0".as_ptr() as *const _);
    }
    LLVMBuildRet(builder, acc);
    f
}

// ---------------------------------------------------------------------- arms

struct Report {
    counts: Counts,
    objects: u64,
    object_bytes: u64,
    stage_max_kb: [u64; 8],
    stage_hwm_kb: [u64; 8],
    peak_kb: u64,
    samples: u64,
    elapsed_s: f64,
}

fn run_arm(args: &[String], is_batch: bool) -> ExitCode {
    let allowed = if is_batch {
        &[
            "--bundle",
            "--object",
            "--object-hashes",
            "--opt",
            "--max-items",
            "--budget-s",
            "--compact",
        ][..]
    } else {
        &[
            "--bundle",
            "--object",
            "--object-hashes",
            "--opt",
            "--context",
            "--max-items",
            "--budget-s",
            "--compact",
        ][..]
    };
    let flags = match parse(args, allowed) {
        Ok(f) => f,
        Err(why) => return fail(&why),
    };
    let (Some(bundle), Some(object)) = (flags.bundle.as_deref(), flags.object.as_deref()) else {
        return fail(USAGE);
    };

    let mut reader = match Reader::open(bundle) {
        Ok(r) => r,
        Err(e) => return fail(&format!("open bundle: {e}")),
    };
    let object_c = match CString::new(object.as_os_str().to_string_lossy().as_bytes()) {
        Ok(c) => c,
        Err(_) => return fail("object path has a NUL"),
    };
    let total = reader.header.items as u64;
    let items = flags.max_items.map(|m| m.min(total)).unwrap_or(total);
    let deadline = flags
        .budget_s
        .map(|s| Instant::now() + Duration::from_secs_f64(s));

    let started = Instant::now();
    set_stage(ST_INIT);
    let sampler = start_sampler();

    let llvm = match unsafe { Llvm::new(flags.opt) } {
        Ok(l) => l,
        Err(e) => {
            STOP.store(true, Ordering::Relaxed);
            let _ = sampler.join();
            return fail(&e);
        }
    };
    let opts = unsafe { LLVMCreatePassBuilderOptions() };

    let mut counts = Counts::default();
    let mut objects = 0u64;
    let mut object_bytes = 0u64;
    let mut stage_hwm = [0u64; 8];
    let mut hash_lines = String::new();
    let mut hashed: Vec<u8> = Vec::new();

    unsafe {
        // Built once per process; only `feed --context fresh` replaces the
        // context inside the loop.
        let mut ctx = LLVMContextCreate();
        let mut module: LLVMModuleRef = std::ptr::null_mut();
        let mut builder: LLVMBuilderRef = std::ptr::null_mut();
        if is_batch {
            let name = CString::new("batch").unwrap();
            module = llvm.new_module(ctx, &name);
            builder = LLVMCreateBuilderInContext(ctx);
        }

        let mut budget_hit = false;
        for item in 0..items {
            if let Some(deadline) = deadline {
                if Instant::now() > deadline {
                    budget_hit = true;
                    break;
                }
            }
            if !is_batch {
                if flags.context == ContextMode::Fresh {
                    ctx = LLVMContextCreate();
                }
                let name = CString::new(format!("item{item}")).unwrap();
                module = llvm.new_module(ctx, &name);
                builder = LLVMCreateBuilderInContext(ctx);
            }

            set_stage(ST_READ);
            let entry = match reader.entry(item) {
                Ok(e) => e,
                Err(e) => {
                    STOP.store(true, Ordering::Relaxed);
                    let _ = sampler.join();
                    return fail(&format!("item {item} index: {e}"));
                }
            };
            let block_len = match reader.read_block(&entry) {
                Ok(n) => n,
                Err(e) => {
                    STOP.store(true, Ordering::Relaxed);
                    let _ = sampler.join();
                    return fail(&format!("item {item} block: {e}"));
                }
            };
            let _ = block_len;
            stage_hwm[ST_READ] = stage_hwm[ST_READ].max(vm_hwm_kb());

            set_stage(ST_DECODE);
            let block = match reader.decode() {
                Ok(b) => b,
                Err(e) => {
                    STOP.store(true, Ordering::Relaxed);
                    let _ = sampler.join();
                    return fail(&format!("item {item} decode: {e}"));
                }
            };
            counts.items += 1;
            counts.bodies += block.bodies.len() as u64;
            counts.stmts += block.stmt_rows.len() as u64;
            counts.row_fold = fold(counts.row_fold, item);
            counts.row_fold = fold(counts.row_fold, entry.hash);
            counts.row_fold = fold(counts.row_fold, block.stmt_rows.len() as u64);
            stage_hwm[ST_DECODE] = stage_hwm[ST_DECODE].max(vm_hwm_kb());

            set_stage(ST_BUILD);
            add_item(ctx, module, builder, item, &block, &mut counts);
            stage_hwm[ST_BUILD] = stage_hwm[ST_BUILD].max(vm_hwm_kb());

            set_stage(ST_VERIFY);
            let mut verr = std::ptr::null_mut();
            let rc = LLVMVerifyModule(
                module,
                llvm_sys::analysis::LLVMVerifierFailureAction::LLVMReturnStatusAction,
                &mut verr,
            );
            if rc != 0 {
                let text = if verr.is_null() {
                    "verify failed".to_string()
                } else {
                    CStr::from_ptr(verr).to_string_lossy().into_owned()
                };
                STOP.store(true, Ordering::Relaxed);
                let _ = sampler.join();
                return fail(&format!("item {item} verify: {text}"));
            }
            stage_hwm[ST_VERIFY] = stage_hwm[ST_VERIFY].max(vm_hwm_kb());

            if is_batch {
                drop(block);
                continue;
            }

            set_stage(ST_OPT);
            if let Err(e) = llvm.run_passes(module, opts) {
                STOP.store(true, Ordering::Relaxed);
                let _ = sampler.join();
                return fail(&format!("item {item} opt: {e}"));
            }
            stage_hwm[ST_OPT] = stage_hwm[ST_OPT].max(vm_hwm_kb());

            set_stage(ST_EMIT);
            match llvm.emit(module, &object_c) {
                Ok(bytes) => {
                    objects += 1;
                    object_bytes += bytes;
                    if flags.object_hashes.is_some() {
                        match read_object(object, &mut hashed) {
                            Ok((digest, len)) => {
                                hash_lines.push_str(&format!("{item}\t{digest}\t{len}\n"));
                            }
                            Err(e) => {
                                STOP.store(true, Ordering::Relaxed);
                                let _ = sampler.join();
                                return fail(&format!("item {item} object: {e}"));
                            }
                        }
                    }
                }
                Err(e) => {
                    STOP.store(true, Ordering::Relaxed);
                    let _ = sampler.join();
                    return fail(&format!("item {item} emit: {e}"));
                }
            }
            stage_hwm[ST_EMIT] = stage_hwm[ST_EMIT].max(vm_hwm_kb());

            set_stage(ST_DROP);
            drop(block);
            LLVMDisposeBuilder(builder);
            builder = std::ptr::null_mut();
            if flags.context == ContextMode::Fresh {
                // The module belonged to the disposed context.
                LLVMContextDispose(std::mem::replace(&mut ctx, std::ptr::null_mut()));
                module = std::ptr::null_mut();
            } else {
                LLVMDisposeModule(module);
                module = std::ptr::null_mut();
            }
            stage_hwm[ST_DROP] = stage_hwm[ST_DROP].max(vm_hwm_kb());
        }

        if !budget_hit && is_batch {
            set_stage(ST_VERIFY);
            stage_hwm[ST_VERIFY] = stage_hwm[ST_VERIFY].max(vm_hwm_kb());
            set_stage(ST_OPT);
            if let Err(e) = llvm.run_passes(module, opts) {
                STOP.store(true, Ordering::Relaxed);
                let _ = sampler.join();
                return fail(&format!("batch opt: {e}"));
            }
            stage_hwm[ST_OPT] = stage_hwm[ST_OPT].max(vm_hwm_kb());
            set_stage(ST_EMIT);
            match llvm.emit(module, &object_c) {
                Ok(bytes) => {
                    objects = 1;
                    object_bytes = bytes;
                    if flags.object_hashes.is_some() {
                        if let Ok((digest, len)) = read_object(object, &mut hashed) {
                            hash_lines.push_str(&format!("0\t{digest}\t{len}\n"));
                        }
                    }
                }
                Err(e) => {
                    STOP.store(true, Ordering::Relaxed);
                    let _ = sampler.join();
                    return fail(&format!("batch emit: {e}"));
                }
            }
            stage_hwm[ST_EMIT] = stage_hwm[ST_EMIT].max(vm_hwm_kb());
            set_stage(ST_DROP);
            LLVMDisposeBuilder(builder);
            LLVMDisposeModule(module);
            LLVMContextDispose(ctx);
            stage_hwm[ST_DROP] = stage_hwm[ST_DROP].max(vm_hwm_kb());
        } else if !budget_hit && flags.context == ContextMode::Reuse {
            LLVMContextDispose(ctx);
        }
        if budget_hit {
            if !builder.is_null() {
                LLVMDisposeBuilder(builder);
            }
            if !module.is_null() {
                LLVMDisposeModule(module);
            }
            if !ctx.is_null() {
                LLVMContextDispose(ctx);
            }
        }

        LLVMDisposePassBuilderOptions(opts);
        if let Some(path) = flags.object_hashes.as_deref() {
            if let Err(e) = std::fs::write(path, hash_lines.as_bytes()) {
                STOP.store(true, Ordering::Relaxed);
                let _ = sampler.join();
                return fail(&format!("cannot write {}: {e}", path.display()));
            }
        }
        let peak_kb = vm_hwm_kb();
        // Give the process a moment to report a final high-water, then stop.
        let elapsed = started.elapsed().as_secs_f64();
        STOP.store(true, Ordering::Relaxed);
        let samples = SAMPLES.load(Ordering::Relaxed);
        let _ = sampler.join();
        llvm.dispose();

        let mut stage_max_kb = [0u64; 8];
        for (i, slot) in STAGE_MAX_KB.iter().enumerate() {
            stage_max_kb[i] = slot.load(Ordering::Relaxed);
        }
        if budget_hit {
            println!(
                "{{\"error\":\"budget exhausted\",\"items\":{},\"peak_mib\":{}}}",
                counts.items,
                format_mib(peak_kb)
            );
            return ExitCode::from(3);
        }
        let report = Report {
            counts,
            objects,
            object_bytes,
            stage_max_kb,
            stage_hwm_kb: stage_hwm,
            peak_kb,
            samples,
            elapsed_s: elapsed,
        };
        print_report(
            if is_batch { "batch" } else { "feed" },
            &report,
            flags.opt,
            flags.context,
            flags.compact,
            items,
        );
        ExitCode::SUCCESS
    }
}

unsafe fn print_report(
    command: &str,
    report: &Report,
    opt: Opt,
    context: ContextMode,
    _compact: bool,
    items_requested: u64,
) {
    let c = &report.counts;
    let mut out = String::from("{");
    field(&mut out, "command", &json_escape_string(command));
    field(&mut out, "llvm", &json_escape_string(&llvm_version()));
    field(&mut out, "opt", &json_escape_string(opt.name()));
    field(&mut out, "context", &json_escape_string(context.name()));
    number(&mut out, "items_requested", items_requested);
    number(&mut out, "items", c.items);
    number(&mut out, "bodies", c.bodies);
    number(&mut out, "stmts", c.stmts);
    number(&mut out, "functions", c.functions);
    number(&mut out, "objects_emitted", report.objects);
    number(&mut out, "object_bytes", report.object_bytes);
    hex(&mut out, "function_hash", c.function_hash);
    hex(&mut out, "row_fold", c.row_fold);
    number(&mut out, "peak_kb", report.peak_kb);
    out.push_str(&format!("\"peak_mib\":{},", format_mib(report.peak_kb)));
    object(&mut out, "stage_peak_mib", &report.stage_max_kb);
    object(&mut out, "stage_hwm_mib", &report.stage_hwm_kb);
    number(&mut out, "samples", report.samples);
    out.push_str(&format!("\"elapsed_s\":{:.3}", report.elapsed_s));
    out.push('}');
    println!("{out}");
}

fn format_mib(kb: u64) -> String {
    format!("{:.3}", kb as f64 * 1024.0 / MIB)
}

fn field(out: &mut String, key: &str, value: &str) {
    out.push_str(&format!("\"{key}\":{value},"));
}

fn number(out: &mut String, key: &str, value: u64) {
    out.push_str(&format!("\"{key}\":{value},"));
}

fn hex(out: &mut String, key: &str, value: u64) {
    out.push_str(&format!("\"{key}\":\"0x{value:016x}\","));
}

fn json_escape_string(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn object(out: &mut String, key: &str, values: &[u64; 8]) {
    out.push_str(&format!("\"{key}\":{{"));
    for (i, name) in STAGES.iter().enumerate() {
        out.push_str(&format!("\"{name}\":{},", format_mib(values[i])));
    }
    out.pop();
    out.push_str("},");
}

fn floor(args: &[String]) -> ExitCode {
    let flags = match parse(args, &["--object", "--opt", "--trivial", "--compact"]) {
        Ok(f) => f,
        Err(why) => return fail(&why),
    };
    let Some(object) = flags.object.as_deref() else {
        return fail(USAGE);
    };
    let object_c = match CString::new(object.as_os_str().to_string_lossy().as_bytes()) {
        Ok(c) => c,
        Err(_) => return fail("object path has a NUL"),
    };
    set_stage(ST_INIT);
    let sampler = start_sampler();
    let llvm = match unsafe { Llvm::new(flags.opt) } {
        Ok(l) => l,
        Err(e) => {
            STOP.store(true, Ordering::Relaxed);
            let _ = sampler.join();
            return fail(&e);
        }
    };
    let started = Instant::now();
    unsafe {
        let opts = LLVMCreatePassBuilderOptions();
        let ctx = LLVMContextCreate();
        if flags.trivial > 0 {
            let name = CString::new("floor").unwrap();
            let module = llvm.new_module(ctx, &name);
            let builder = LLVMCreateBuilderInContext(ctx);
            let mut counts = Counts::default();
            add_item(ctx, module, builder, 0, &ItemBlock::new(), &mut counts);
            set_stage(ST_VERIFY);
            let mut verr = std::ptr::null_mut();
            LLVMVerifyModule(
                module,
                llvm_sys::analysis::LLVMVerifierFailureAction::LLVMReturnStatusAction,
                &mut verr,
            );
            set_stage(ST_OPT);
            if let Err(e) = llvm.run_passes(module, opts) {
                STOP.store(true, Ordering::Relaxed);
                let _ = sampler.join();
                return fail(&format!("floor opt: {e}"));
            }
            set_stage(ST_EMIT);
            if let Err(e) = llvm.emit(module, &object_c) {
                STOP.store(true, Ordering::Relaxed);
                let _ = sampler.join();
                return fail(&format!("floor emit: {e}"));
            }
            set_stage(ST_DROP);
            LLVMDisposeBuilder(builder);
            LLVMDisposeModule(module);
        }
        LLVMContextDispose(ctx);
        LLVMDisposePassBuilderOptions(opts);
        let peak_kb = vm_hwm_kb();
        let elapsed = started.elapsed().as_secs_f64();
        STOP.store(true, Ordering::Relaxed);
        let samples = SAMPLES.load(Ordering::Relaxed);
        let _ = sampler.join();
        llvm.dispose();
        let mut stage_max_kb = [0u64; 8];
        for (i, slot) in STAGE_MAX_KB.iter().enumerate() {
            stage_max_kb[i] = slot.load(Ordering::Relaxed);
        }
        let report = Report {
            counts: Counts::default(),
            objects: if flags.trivial > 0 { 1 } else { 0 },
            object_bytes: 0,
            stage_max_kb,
            stage_hwm_kb: [0u64; 8],
            peak_kb,
            samples,
            elapsed_s: elapsed,
        };
        print_floor(&report, flags.opt, flags.trivial, flags.compact);
    }
    ExitCode::SUCCESS
}

unsafe fn print_floor(report: &Report, opt: Opt, trivial: u64, _compact: bool) {
    let mut out = String::from("{");
    field(&mut out, "command", &json_escape_string("floor"));
    field(&mut out, "llvm", &json_escape_string(&llvm_version()));
    field(&mut out, "opt", &json_escape_string(opt.name()));
    number(&mut out, "trivial", trivial);
    number(&mut out, "peak_kb", report.peak_kb);
    out.push_str(&format!("\"peak_mib\":{},", format_mib(report.peak_kb)));
    object(&mut out, "stage_peak_mib", &report.stage_max_kb);
    number(&mut out, "samples", report.samples);
    out.push_str(&format!("\"elapsed_s\":{:.3}", report.elapsed_s));
    out.push('}');
    println!("{out}");
}

fn stats(args: &[String]) -> ExitCode {
    let flags = match parse(args, &["--bundle", "--compact"]) {
        Ok(f) => f,
        Err(why) => return fail(&why),
    };
    let Some(bundle) = flags.bundle.as_deref() else {
        return fail(USAGE);
    };
    let mut reader = match Reader::open(bundle) {
        Ok(r) => r,
        Err(e) => return fail(&format!("open bundle: {e}")),
    };
    let items = reader.header.items as u64;
    let files = reader.header.files as u64;
    let mut bodies = 0u64;
    let mut stmts = 0u64;
    let mut block_bytes = 0u64;
    let mut max_block = 0u64;
    let mut fold_hash = 0u64;
    for item in 0..items {
        let entry = match reader.entry(item) {
            Ok(e) => e,
            Err(e) => return fail(&format!("item {item}: {e}")),
        };
        if let Err(e) = reader.read_block(&entry) {
            return fail(&format!("item {item} block: {e}"));
        }
        let block = match reader.decode() {
            Ok(b) => b,
            Err(e) => return fail(&format!("item {item} decode: {e}")),
        };
        bodies += block.bodies.len() as u64;
        stmts += block.stmt_rows.len() as u64;
        block_bytes += entry.len as u64;
        max_block = max_block.max(entry.len as u64);
        fold_hash = fold(fold_hash, item);
        fold_hash = fold(fold_hash, entry.hash);
    }
    let mut out = String::from("{");
    field(&mut out, "command", &json_escape_string("stats"));
    number(&mut out, "items", items);
    number(&mut out, "files", files);
    number(&mut out, "bodies", bodies);
    number(&mut out, "stmts", stmts);
    number(&mut out, "block_bytes", block_bytes);
    number(&mut out, "max_block_bytes", max_block);
    hex(&mut out, "fold", fold_hash);
    out.push_str(&format!(
        "\"bundle_bytes\":{}",
        std::fs::metadata(bundle).map(|m| m.len()).unwrap_or(0)
    ));
    out.push('}');
    println!("{out}");
    ExitCode::SUCCESS
}
