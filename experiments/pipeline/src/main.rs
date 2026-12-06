//! `pipeline` — the streaming front half and the per-item LLVM feed in one
//! process, measured stage by stage.
//!
//! ```text
//! pipeline join   --root <tier> --bundle-out <file> [--mode stream|batch]
//!                 [--llvm feed|batch] [--context reuse|fresh] [--shape folded|path-row]
//!                 [--opt O2] [--object <file>] [--object-hashes <file>]
//!                 [--store-out <file>] [--max-items N] [--budget-s N] [--compact]
//! pipeline verify --root <tier> --bundle <file> [--shape folded|path-row] [--compact]
//! pipeline digest --root <tier> [--shape folded|path-row] [--audited] [--compact]
//! ```
//!
//! `join` is one process: the tier's files are read one at a time, lowered by
//! `flat_store::stream_with_store_shape` through `target_shape::rows::BundleRows`
//! into the store and the bundle, and then the bundle is walked one item at a
//! time, one module built, verified, optimised, emitted and disposed per item.
//! The store stays resident across the feed, which is the composition this
//! experiment exists to measure. Each stage stamps a `time: {...}` row on stderr
//! with its own `VmRSS` at both ends, so the driver's 10 ms tree sampler can
//! attribute a window to it; the binary reports its own `VmHWM`, which resets at
//! `exec` and is the basis every peak row is read from.
//!
//! One JSON object on stdout. Exit 0 when the arm finished and every module
//! verified, 2 on bad input or a failed check, 3 when `--budget-s` ran out.

mod llvm_feed;
mod reader;

use std::ffi::{CStr, CString};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use bundle::format::ItemEntry;
use flat_store::Shape;
use llvm_feed::{add_item, llvm_version, ContextMode, Counts, Llvm, Opt};
use llvm_sys::transforms::pass_builder::*;
use reader::Reader;
use target_shape::bundle_write::{BundleSummary, Mode};
use target_shape::rows::{block_hash, BundleRows, Totals};

const USAGE: &str = "usage: pipeline <join|verify|digest> [flags]
  join   --root <tier> --bundle-out <file> [--mode stream|batch] [--llvm feed|batch]
         [--context reuse|fresh] [--shape folded|path-row] [--opt O2]
         [--object <file>] [--object-hashes <file>] [--store-out <file>]
         [--max-items N] [--budget-s N] [--compact]
  verify --root <tier> --bundle <file> [--shape folded|path-row] [--compact]
  digest --root <tier> [--shape folded|path-row] [--audited] [--compact]";

const ST_INIT: usize = 0;
const ST_INGEST: usize = 1;
const ST_READ: usize = 2;
const ST_DECODE: usize = 3;
const ST_BUILD: usize = 4;
const ST_VERIFY: usize = 5;
const ST_OPT: usize = 6;
const ST_EMIT: usize = 7;
const ST_DROP: usize = 8;
const STAGES: [&str; 9] = [
    "init", "ingest", "read", "decode", "build", "verify", "opt", "emit", "drop",
];

static STAGE: AtomicUsize = AtomicUsize::new(ST_INIT);
static SAMPLES: AtomicU64 = AtomicU64::new(0);
static STOP: AtomicBool = AtomicBool::new(false);
static STAGE_MAX_KB: [AtomicU64; 9] = [
    AtomicU64::new(0),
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

/// One stage boundary as the driver's 10 ms sampler reads it: `probes.py` turns
/// this line's arrival time into the window's end and `time` into its length.
fn stamp(pass: &str, seconds: f64, rss_start_kb: u64, rss_end_kb: u64) {
    eprintln!(
        "time: {{\"pass\":\"{pass}\",\"time\":{seconds:.6},\"rss_start\":{rss_start_kb},\"rss_end\":{rss_end_kb}}}"
    );
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = argv.first().cloned() else {
        return fail(USAGE);
    };
    match command.as_str() {
        "join" => join(&argv[1..]),
        "verify" => verify_pass(&argv[1..]),
        "digest" => digest(&argv[1..]),
        "--help" | "-h" | "help" => {
            println!("{}", json_string_object("usage", USAGE));
            ExitCode::SUCCESS
        }
        other => fail(&format!("unknown command {other:?}\n{USAGE}")),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LlvmMode {
    Feed,
    Batch,
}

#[derive(Default)]
struct Flags {
    root: Option<PathBuf>,
    bundle: Option<PathBuf>,
    object: Option<PathBuf>,
    object_hashes: Option<PathBuf>,
    store_out: Option<PathBuf>,
    mode: Option<Mode>,
    llvm: Option<LlvmMode>,
    context: Option<ContextMode>,
    opt: Option<Opt>,
    shape: Option<Shape>,
    max_items: Option<u64>,
    budget_s: Option<f64>,
    audited: bool,
    compact: bool,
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
            "--root" => flags.root = Some(PathBuf::from(value(key)?)),
            "--bundle" | "--bundle-out" => flags.bundle = Some(PathBuf::from(value(key)?)),
            "--object" => flags.object = Some(PathBuf::from(value(key)?)),
            "--object-hashes" => flags.object_hashes = Some(PathBuf::from(value(key)?)),
            "--store-out" => flags.store_out = Some(PathBuf::from(value(key)?)),
            "--mode" => {
                flags.mode = Some(match value(key)?.as_str() {
                    "stream" => Mode::Stream,
                    "batch" => Mode::Batch,
                    other => return Err(format!("--mode takes stream or batch, got {other:?}")),
                })
            }
            "--llvm" => {
                flags.llvm = Some(match value(key)?.as_str() {
                    "feed" => LlvmMode::Feed,
                    "batch" => LlvmMode::Batch,
                    other => return Err(format!("--llvm takes feed or batch, got {other:?}")),
                })
            }
            "--context" => {
                flags.context = Some(match value(key)?.as_str() {
                    "reuse" => ContextMode::Reuse,
                    "fresh" => ContextMode::Fresh,
                    other => return Err(format!("--context takes reuse or fresh, got {other:?}")),
                })
            }
            "--opt" => {
                flags.opt = Some(match value(key)?.as_str() {
                    "O0" | "0" => Opt::O0,
                    "O2" | "2" => Opt::O2,
                    other => return Err(format!("--opt takes O0 or O2, got {other:?}")),
                })
            }
            "--shape" => {
                flags.shape = Some(match value(key)?.as_str() {
                    "folded" => Shape::Folded,
                    "path-row" => Shape::PathRow,
                    other => return Err(format!("--shape takes folded or path-row, got {other:?}")),
                })
            }
            "--max-items" => {
                flags.max_items = Some(
                    value(key)?
                        .parse()
                        .map_err(|_| "--max-items takes a count".to_string())?,
                )
            }
            "--budget-s" => {
                flags.budget_s = Some(
                    value(key)?
                        .parse()
                        .map_err(|_| "--budget-s takes seconds".to_string())?,
                )
            }
            "--audited" => flags.audited = true,
            "--compact" => flags.compact = true,
            _ => unreachable!(),
        }
    }
    Ok(flags)
}

fn join(args: &[String]) -> ExitCode {
    let flags = match parse(
        args,
        &[
            "--root",
            "--bundle-out",
            "--object",
            "--object-hashes",
            "--store-out",
            "--mode",
            "--llvm",
            "--context",
            "--opt",
            "--shape",
            "--max-items",
            "--budget-s",
            "--compact",
        ],
    ) {
        Ok(flags) => flags,
        Err(why) => return fail(&why),
    };
    let (Some(root), Some(bundle_out)) = (flags.root, flags.bundle) else {
        return fail("join needs --root and --bundle-out");
    };
    let front_mode = flags.mode.unwrap_or(Mode::Stream);
    let llvm_mode = flags.llvm.unwrap_or(LlvmMode::Feed);
    let context = flags.context.unwrap_or(ContextMode::Reuse);
    let opt = flags.opt.unwrap_or(Opt::O2);
    let shape = flags.shape.unwrap_or(Shape::Folded);
    let arm = match (front_mode, llvm_mode, context) {
        (Mode::Stream, LlvmMode::Feed, ContextMode::Reuse) => "join",
        (Mode::Stream, LlvmMode::Feed, ContextMode::Fresh) => "join-fresh",
        (Mode::Batch, LlvmMode::Feed, ContextMode::Reuse) => "join-batch",
        (Mode::Stream, LlvmMode::Batch, _) => "join-module-batch",
        _ => {
            return fail("no arm for that combination: the measured arms are \
                         stream+feed+reuse, stream+feed+fresh, batch+feed+reuse, stream+module-batch")
        }
    };
    let object_path = flags
        .object
        .unwrap_or_else(|| bundle_out.with_extension("o"));

    let started = Instant::now();
    set_stage(ST_INIT);
    let sampler = start_sampler();

    // ---- stage 1: the streaming front half, one file at a time --------------
    let ingest_started = Instant::now();
    let ingest_rss_start = vm_rss_kb();
    set_stage(ST_INGEST);
    let mut observer = match BundleRows::create(&bundle_out, front_mode) {
        Ok(observer) => observer,
        Err(err) => {
            STOP.store(true, Ordering::Relaxed);
            let _ = sampler.join();
            return fail(&format!("cannot create {bundle_out:?}: {err}"));
        }
    };
    let measured = flat_store::stream_with_store_shape(&root, shape, &mut observer);
    let totals = std::mem::take(&mut observer.totals);
    let summary = match observer.finish() {
        Ok(summary) => summary,
        Err(err) => {
            STOP.store(true, Ordering::Relaxed);
            let _ = sampler.join();
            return fail(&format!("cannot finish the bundle: {err}"));
        }
    };
    let (store, report) = match measured {
        Ok(pair) => pair,
        Err(err) => {
            STOP.store(true, Ordering::Relaxed);
            let _ = sampler.join();
            return fail(&err);
        }
    };
    let ingest_secs = ingest_started.elapsed().as_secs_f64();
    let ingest_rss_end = vm_rss_kb();
    let ingest_hwm = vm_hwm_kb();
    stamp("ingest", ingest_secs, ingest_rss_start, ingest_rss_end);

    // ---- stage 2: the per-item feed, holding the store ---------------------
    let feed_started = Instant::now();
    let feed_rss_start = ingest_rss_end;
    set_stage(ST_READ);
    let outcome = unsafe {
        feed(
            &bundle_out,
            &object_path,
            flags.object_hashes.as_deref(),
            llvm_mode,
            context,
            opt,
            flags.max_items,
            flags.budget_s,
        )
    };
    let fed = match outcome {
        Ok(fed) => fed,
        Err(FeedError::Budget(hit)) => {
            STOP.store(true, Ordering::Relaxed);
            let _ = sampler.join();
            println!(
                "{{\"error\":\"budget exhausted\",\"arm\":\"{arm}\",\"items\":{}}}",
                hit.counts.items
            );
            return ExitCode::from(3);
        }
        Err(FeedError::Failed(why)) => {
            STOP.store(true, Ordering::Relaxed);
            let _ = sampler.join();
            return fail(&why);
        }
    };
    let feed_secs = feed_started.elapsed().as_secs_f64();
    let feed_rss_end = vm_rss_kb();
    stamp("feed", feed_secs, feed_rss_start, feed_rss_end);

    // The store image is written only when asked for: encoding it is a second
    // copy of the store, and the measured peak must be the pipeline's, not the
    // pipeline's plus a serialized image.
    let store_digest = match &flags.store_out {
        Some(path) => {
            let image = flat_store::codec::encode(&store);
            let digest = flat_store::sha256_hex(&image);
            if let Err(err) = std::fs::write(path, &image) {
                STOP.store(true, Ordering::Relaxed);
                let _ = sampler.join();
                return fail(&format!("cannot write {}: {err}", path.display()));
            }
            Some(digest)
        }
        None => None,
    };
    // Keep the store alive until every number is read from it: its resident
    // size is the composed pipeline's growing term, and a store dropped early
    // would measure the feed alone.
    let counts = store.counts();
    // Every arena behind the store's reserved total, so the row a lever shrinks
    // is read rather than reconstructed: the seven budget rows partition the
    // reserved bytes, and the fourteen arenas partition the rows.
    let store_bytes = store.bytes();
    drop(store);

    let peak_kb = vm_hwm_kb();
    let elapsed = started.elapsed().as_secs_f64();
    STOP.store(true, Ordering::Relaxed);
    let samples = SAMPLES.load(Ordering::Relaxed);
    let _ = sampler.join();
    let mut stage_max_kb = [0u64; 9];
    for (i, slot) in STAGE_MAX_KB.iter().enumerate() {
        stage_max_kb[i] = slot.load(Ordering::Relaxed);
    }

    let mut out = Object::new();
    out.str("command", "join");
    out.str("arm", arm);
    out.str("mode", front_mode.name());
    out.str("llvm_mode", match llvm_mode {
        LlvmMode::Feed => "feed",
        LlvmMode::Batch => "batch",
    });
    out.str("context", context.name());
    out.str("opt", opt.name());
    out.str("llvm", &llvm_version());
    out.str("shape", report.shape.name());
    out.num("lines", report.lines);
    out.num("files", report.files);
    out.num("source_bytes", report.source_bytes);
    out.num("items", summary.items);
    out.num("bundle_files", summary.files);
    out.num("bundle_bytes", summary.bundle_bytes);
    out.num("index_bytes", summary.index_bytes);
    out.num("block_bytes", summary.block_bytes);
    out.num("max_block_bytes", summary.max_block);
    out.num("held_block_bytes", summary.held_blocks);
    out.num("store_reserved_bytes", report.reserved_bytes);
    out.num("store_payload_bytes", report.payload_bytes);
    out.num("store_defs", counts.defs);
    out.num("store_hir", counts.hir);
    out.num("store_bodies", counts.bodies);
    out.num("store_stmts", counts.stmts);
    out.num("store_locals", counts.locals);
    out.num("store_scopes", counts.scopes);
    out.num("store_strings", counts.strings);
    out.num("store_hir_node_bytes", std::mem::size_of::<flat_store::HirData>());
    {
        let mut rows = String::from("{");
        for (i, (name, row)) in store_bytes.rows().iter().enumerate() {
            if i > 0 {
                rows.push(',');
            }
            rows.push_str(&format!(
                "\"{name}\":{{\"len\":{},\"reserved\":{}}}",
                row.len_bytes, row.reserved_bytes
            ));
        }
        rows.push('}');
        out.raw("store_rows", &rows);
        let mut arenas = String::from("{");
        for (i, (name, arena)) in store_bytes.arenas().iter().enumerate() {
            if i > 0 {
                arenas.push(',');
            }
            arenas.push_str(&format!(
                "\"{name}\":{{\"entries\":{},\"len\":{},\"capacity\":{}}}",
                arena.entries, arena.len_bytes, arena.capacity_bytes
            ));
        }
        arenas.push('}');
        out.raw("store_arenas", &arenas);
        let mut tables = String::from("{");
        for (i, (name, table)) in store_bytes.interners.parts().iter().enumerate() {
            if i > 0 {
                tables.push(',');
            }
            tables.push_str(&format!(
                "\"{name}\":{{\"entries\":{},\"capacity\":{},\"held\":{},\"reserved\":{}}}",
                table.entries, table.capacity, table.held_bytes, table.estimate_bytes
            ));
        }
        tables.push('}');
        out.raw("store_interners", &tables);
    }
    out.num("bundle_hir", totals.hir);
    out.num("bundle_bodies", totals.bodies);
    out.num("bundle_stmts", totals.stmts);
    out.num("bundle_locals", totals.locals);
    out.num("bundle_scopes", totals.scopes);
    out.num("fed_items", fed.counts.items);
    out.num("fed_bodies", fed.counts.bodies);
    out.num("fed_stmts", fed.counts.stmts);
    out.num("functions", fed.counts.functions);
    out.num("objects_emitted", fed.objects);
    out.num("object_bytes", fed.object_bytes);
    out.hex("function_hash", fed.counts.function_hash);
    out.hex("row_fold", fed.counts.row_fold);
    out.hex("object_fold", fed.object_fold);
    out.raw("stage_peak_mib", &mib_object(&stage_max_kb));
    out.raw("ingest", &stage_json("VmHWM at the end of the ingest stage", ingest_hwm, ingest_secs));
    out.raw("feed", &stage_json("VmHWM at process exit", peak_kb, feed_secs));
    out.raw("max_over_stages_mib", &format_mib(peak_kb));
    out.num("peak_kb", peak_kb);
    out.raw("peak_mib", &format_mib(peak_kb));
    out.num("samples", samples);
    out.raw("elapsed_s", &format!("{elapsed:.3}"));
    if let Some(digest) = store_digest {
        out.str("store_sha256", &digest);
    }
    let clean = summary.items > 0
        && fed.counts.items == u64::from(summary.items)
        && fed.counts.stmts > 0
        && fed.counts.function_hash != 0
        && fed.object_bytes > 0;
    out.flag("ok", clean);
    println!("{}", out.finish(flags.compact));
    if clean {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(2)
    }
}

struct Fed {
    counts: Counts,
    objects: u64,
    object_bytes: u64,
    object_fold: u64,
}

enum FeedError {
    Budget(Fed),
    Failed(String),
}

/// Walk the bundle one item at a time. Codegen-feed's feed loop, with the store
/// of this process held alive above it.
#[allow(clippy::too_many_arguments)]
unsafe fn feed(
    bundle: &Path,
    object: &Path,
    object_hashes: Option<&Path>,
    llvm_mode: LlvmMode,
    context: ContextMode,
    opt: Opt,
    max_items: Option<u64>,
    budget_s: Option<f64>,
) -> Result<Fed, FeedError> {
    let mut reader = match Reader::open(bundle) {
        Ok(r) => r,
        Err(e) => return Err(FeedError::Failed(format!("open bundle: {e}"))),
    };
    let object_c = match CString::new(object.as_os_str().to_string_lossy().as_bytes()) {
        Ok(c) => c,
        Err(_) => return Err(FeedError::Failed("object path has a NUL".into())),
    };
    let total = reader.header.items as u64;
    let items = max_items.map(|m| m.min(total)).unwrap_or(total);
    let deadline = budget_s.map(|s| Instant::now() + Duration::from_secs_f64(s));

    let llvm = match Llvm::new(opt) {
        Ok(l) => l,
        Err(e) => return Err(FeedError::Failed(e)),
    };
    let opts = LLVMCreatePassBuilderOptions();

    let mut counts = Counts::default();
    let mut objects = 0u64;
    let mut object_bytes = 0u64;
    let mut object_fold = 0xcbf2_9ce4_8422_2325u64;
    let mut hash_lines = String::new();
    let mut hashed: Vec<u8> = Vec::new();

    let mut ctx = llvm_sys::core::LLVMContextCreate();
    let mut module: llvm_sys::prelude::LLVMModuleRef = std::ptr::null_mut();
    let mut builder: llvm_sys::prelude::LLVMBuilderRef = std::ptr::null_mut();
    if llvm_mode == LlvmMode::Batch {
        let name = CString::new("batch").unwrap();
        module = llvm.new_module(ctx, &name);
        builder = llvm_sys::core::LLVMCreateBuilderInContext(ctx);
    }

    let mut budget_hit = false;
    for item in 0..items {
        if let Some(deadline) = deadline {
            if Instant::now() > deadline {
                budget_hit = true;
                break;
            }
        }
        if llvm_mode == LlvmMode::Feed {
            if context == ContextMode::Fresh {
                ctx = llvm_sys::core::LLVMContextCreate();
            }
            let name = CString::new(format!("item{item}")).unwrap();
            module = llvm.new_module(ctx, &name);
            builder = llvm_sys::core::LLVMCreateBuilderInContext(ctx);
        }

        set_stage(ST_READ);
        let entry = match reader.entry(item) {
            Ok(e) => e,
            Err(e) => return Err(FeedError::Failed(format!("item {item} index: {e}"))),
        };
        if let Err(e) = reader.read_block(&entry) {
            return Err(FeedError::Failed(format!("item {item} block: {e}")));
        }

        set_stage(ST_DECODE);
        let block = match reader.decode() {
            Ok(b) => b,
            Err(e) => return Err(FeedError::Failed(format!("item {item} decode: {e}"))),
        };
        counts.items += 1;
        counts.bodies += block.bodies.len() as u64;
        counts.stmts += block.stmt_rows.len() as u64;
        counts.row_fold = llvm_feed::fold(counts.row_fold, item);
        counts.row_fold = llvm_feed::fold(counts.row_fold, entry.hash);
        counts.row_fold = llvm_feed::fold(counts.row_fold, block.stmt_rows.len() as u64);

        set_stage(ST_BUILD);
        add_item(ctx, module, builder, item, &block, &mut counts);

        set_stage(ST_VERIFY);
        let mut verr = std::ptr::null_mut();
        let rc = llvm_sys::analysis::LLVMVerifyModule(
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
            return Err(FeedError::Failed(format!("item {item} verify: {text}")));
        }

        if llvm_mode == LlvmMode::Batch {
            drop(block);
            continue;
        }

        set_stage(ST_OPT);
        if let Err(e) = llvm.run_passes(module, opts) {
            return Err(FeedError::Failed(format!("item {item} opt: {e}")));
        }

        set_stage(ST_EMIT);
        match llvm.emit(module, &object_c) {
            Ok(bytes) => {
                objects += 1;
                object_bytes += bytes;
            }
            Err(e) => return Err(FeedError::Failed(format!("item {item} emit: {e}"))),
        }
        // Hash the object just emitted, through one reusable buffer: the
        // per-item digest is what proves the join emitted codegen-feed's bytes.
        let bytes = match read_into(object, &mut hashed) {
            Ok(bytes) => bytes,
            Err(e) => return Err(FeedError::Failed(format!("item {item} object: {e}"))),
        };
        let digest = flat_store::sha256_hex(&hashed[..bytes]);
        object_fold = llvm_feed::fold(object_fold, item);
        for &b in digest.as_bytes() {
            object_fold = llvm_feed::fold(object_fold, b as u64);
        }
        if object_hashes.is_some() {
            hash_lines.push_str(&format!("{item}\t{digest}\t{bytes}\n"));
        }

        set_stage(ST_DROP);
        drop(block);
        llvm_sys::core::LLVMDisposeBuilder(builder);
        builder = std::ptr::null_mut();
        if context == ContextMode::Fresh {
            llvm_sys::core::LLVMContextDispose(std::mem::replace(&mut ctx, std::ptr::null_mut()));
            module = std::ptr::null_mut();
        } else {
            llvm_sys::core::LLVMDisposeModule(module);
            module = std::ptr::null_mut();
        }
    }

    if !budget_hit && llvm_mode == LlvmMode::Batch {
        set_stage(ST_VERIFY);
        set_stage(ST_OPT);
        if let Err(e) = llvm.run_passes(module, opts) {
            return Err(FeedError::Failed(format!("batch opt: {e}")));
        }
        set_stage(ST_EMIT);
        match llvm.emit(module, &object_c) {
            Ok(bytes) => {
                objects = 1;
                object_bytes = bytes;
            }
            Err(e) => return Err(FeedError::Failed(format!("batch emit: {e}"))),
        }
        if let Ok(bytes) = read_into(object, &mut hashed) {
            let digest = flat_store::sha256_hex(&hashed[..bytes]);
            object_fold = llvm_feed::fold(object_fold, 0);
            for &b in digest.as_bytes() {
                object_fold = llvm_feed::fold(object_fold, b as u64);
            }
            if object_hashes.is_some() {
                hash_lines.push_str(&format!("0\t{digest}\t{bytes}\n"));
            }
        }
        set_stage(ST_DROP);
        llvm_sys::core::LLVMDisposeBuilder(builder);
        llvm_sys::core::LLVMDisposeModule(module);
        llvm_sys::core::LLVMContextDispose(ctx);
    } else if !budget_hit && context == ContextMode::Reuse {
        llvm_sys::core::LLVMContextDispose(ctx);
    }
    if budget_hit {
        if !builder.is_null() {
            llvm_sys::core::LLVMDisposeBuilder(builder);
        }
        if !module.is_null() {
            llvm_sys::core::LLVMDisposeModule(module);
        }
        if !ctx.is_null() {
            llvm_sys::core::LLVMContextDispose(ctx);
        }
    }
    LLVMDisposePassBuilderOptions(opts);
    llvm.dispose();

    if let Some(path) = object_hashes {
        if let Err(e) = std::fs::write(path, hash_lines.as_bytes()) {
            return Err(FeedError::Failed(format!("cannot write {}: {e}", path.display())));
        }
    }

    let fed = Fed {
        counts,
        objects,
        object_bytes,
        object_fold,
    };
    if budget_hit {
        return Err(FeedError::Budget(fed));
    }
    Ok(fed)
}

/// Read one file into a reusable buffer, returning its length.
fn read_into(path: &Path, buffer: &mut Vec<u8>) -> std::io::Result<usize> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let len = file.metadata()?.len() as usize;
    if buffer.len() != len {
        buffer.clear();
        buffer.resize(len, 0);
    }
    file.read_exact(&mut buffer[..len])?;
    Ok(len)
}

fn verify_pass(args: &[String]) -> ExitCode {
    let flags = match parse(
        args,
        &["--root", "--bundle", "--shape", "--compact"],
    ) {
        Ok(flags) => flags,
        Err(why) => return fail(&why),
    };
    let (Some(root), Some(bundle)) = (flags.root, flags.bundle) else {
        return fail("verify needs --root and --bundle");
    };
    let shape = flags.shape.unwrap_or(Shape::Folded);
    let outcome = match target_shape::verify::run(&root, shape, &bundle) {
        Ok(outcome) => outcome,
        Err(err) => return fail(&err),
    };
    // The bundle's own fields, read the way the feed reads them: an entry's
    // `stmts` against the block it points at, its hash against the block's, and
    // every body's extent inside the rows it indexes. target-shape's read pass
    // checks the hash; the other two are what the join depends on.
    let mut field = FieldChecks::default();
    if let Err(err) = check_bundle_fields(&bundle, &mut field) {
        return fail(&format!("{}: {err}", bundle.display()));
    }
    let mut out = Object::new();
    out.num("bundle_items", outcome.bundle_items);
    out.num("store_defs", outcome.store_defs);
    out.num("items_checked", outcome.items_checked);
    out.num("hir_checked", outcome.hir_checked);
    out.num("bodies_checked", outcome.bodies_checked);
    out.num("stmts_checked", outcome.stmts_checked);
    out.num("locals_checked", outcome.locals_checked);
    out.num("scopes_checked", outcome.scopes_checked);
    out.num("spans_checked", outcome.spans_checked);
    out.num("store_misgrouped_nodes", outcome.store_misgrouped_nodes);
    out.num("mismatches", outcome.mismatches);
    out.raw(
        "fields",
        &format!(
            "{{\"entries\":{},\"stmts_field_mismatches\":{},\"hash_mismatches\":{},\
             \"body_extent_mismatches\":{},\"items_without_one_def\":{}}}",
            field.entries,
            field.stmts_field_mismatches,
            field.hash_mismatches,
            field.body_extent_mismatches,
            field.items_without_one_def
        ),
    );
    let ok = outcome.ok()
        && outcome.items_checked > 0
        && field.entries as u64 == outcome.bundle_items
        && field.stmts_field_mismatches == 0
        && field.hash_mismatches == 0
        && field.body_extent_mismatches == 0
        && field.items_without_one_def == 0;
    out.flag("ok", ok);
    if !outcome.examples.is_empty() {
        out.list("examples", &outcome.examples);
    }
    println!("{}", out.finish(flags.compact));
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(2)
    }
}

#[derive(Default)]
struct FieldChecks {
    entries: u64,
    stmts_field_mismatches: u64,
    hash_mismatches: u64,
    body_extent_mismatches: u64,
    items_without_one_def: u64,
}

fn check_bundle_fields(path: &Path, out: &mut FieldChecks) -> std::io::Result<()> {
    let mut reader = Reader::open(path)?;
    let items = u64::from(reader.header.items);
    for index in 0..items {
        let entry = reader.entry(index)?;
        reader.read_block(&entry)?;
        let block = reader.decode()?;
        out.entries += 1;
        if u64::from(entry.stmts) != block.stmt_rows.len() as u64 {
            out.stmts_field_mismatches += 1;
        }
        if block_hash(&block) != entry.hash {
            out.hash_mismatches += 1;
        }
        if block.defs.len() != 1 {
            out.items_without_one_def += 1;
        }
        let (stmts, locals, scopes) = (
            block.stmt_rows.len() as u32,
            block.locals.len() as u32,
            block.scopes.len() as u32,
        );
        for body in &block.bodies {
            let ok = body
                .stmt_start
                .checked_add(body.stmt_len)
                .map(|end| end <= stmts)
                .unwrap_or(false)
                && body
                    .local_start
                    .checked_add(body.local_len)
                    .map(|end| end <= locals)
                    .unwrap_or(false)
                && body
                    .scope_start
                    .checked_add(body.scope_len)
                    .map(|end| end <= scopes)
                    .unwrap_or(false);
            if !ok {
                out.body_extent_mismatches += 1;
            }
        }
    }
    Ok(())
}

fn digest(args: &[String]) -> ExitCode {
    let flags = match parse(args, &["--root", "--shape", "--audited", "--compact"]) {
        Ok(flags) => flags,
        Err(why) => return fail(&why),
    };
    let Some(root) = flags.root else {
        return fail("digest needs --root");
    };
    let shape = flags.shape.unwrap_or(Shape::Folded);
    let measured = if flags.audited {
        flat_store::measure_with_store_shape(&root, shape)
    } else {
        struct Null;
        impl flat_store::Rows for Null {
            fn file_start(&mut self, _: flat_store::FileId, _: &str, _: u32) {}
            fn item(&mut self, _: &flat_store::Item, _: flat_store::DefId) {}
            fn body(
                &mut self,
                _: flat_store::DefId,
                _: &flat_store::BodyData,
                _: &[flat_store::Stmt],
                _: &[flat_store::LocalDecl],
                _: &[flat_store::SourceScope],
            ) {
            }
            fn node(&mut self, _: flat_store::HirKind, _: flat_store::Span, _: flat_store::DefId) {}
            fn file_end(&mut self, _: &flat_store::Store) {}
        }
        let mut null = Null;
        flat_store::stream_with_store_shape(&root, shape, &mut null)
    };
    let (store, report) = match measured {
        Ok(pair) => pair,
        Err(err) => return fail(&err),
    };
    let image = flat_store::codec::encode(&store);
    let digest = flat_store::sha256_hex(&image);
    let mut out = Object::new();
    out.str("path", if flags.audited { "audited" } else { "stream" });
    out.str("shape", report.shape.name());
    out.num("lines", report.lines);
    out.num("files", report.files);
    out.num("store_bytes", image.len());
    out.num("reserved_bytes", report.reserved_bytes);
    out.str("store_sha256", &digest);
    println!("{}", out.finish(flags.compact));
    ExitCode::SUCCESS
}

// --------------------------------------------------------------------- output

fn format_mib(kb: u64) -> String {
    format!("{:.3}", kb as f64 / 1024.0)
}

fn mib_object(values: &[u64; 9]) -> String {
    let mut out = String::from("{");
    for (i, name) in STAGES.iter().enumerate() {
        out.push_str(&format!("\"{name}\":{},", format_mib(values[i])));
    }
    out.pop();
    out.push('}');
    out
}

fn stage_json(instrument: &str, hwm_kb: u64, seconds: f64) -> String {
    format!(
        "{{\"peak_mib\":{},\"peak_kb\":{},\"seconds\":{:.3},\"instrument\":{}}}",
        format_mib(hwm_kb),
        hwm_kb,
        seconds,
        quote(instrument)
    )
}

fn json_string_object(key: &str, value: &str) -> String {
    format!("{{\"{}\":{}}}", key, quote(value))
}

fn quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            ch if ch < '\u{20}' => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn fail(why: &str) -> ExitCode {
    println!("{}", json_string_object("error", why));
    ExitCode::from(2)
}

struct Object {
    parts: Vec<String>,
}

impl Object {
    fn new() -> Self {
        Self { parts: Vec::new() }
    }

    fn num(&mut self, key: &str, value: impl ToString) {
        self.parts.push(format!("\"{key}\":{}", value.to_string()));
    }

    fn str(&mut self, key: &str, value: &str) {
        self.parts.push(format!("\"{key}\":{}", quote(value)));
    }

    fn flag(&mut self, key: &str, value: bool) {
        self.parts.push(format!("\"{key}\":{value}"));
    }

    fn hex(&mut self, key: &str, value: u64) {
        self.parts.push(format!("\"{key}\":\"0x{value:016x}\""));
    }

    fn raw(&mut self, key: &str, value: &str) {
        self.parts.push(format!("\"{key}\":{value}"));
    }

    fn list(&mut self, key: &str, values: &[String]) {
        let body: Vec<String> = values.iter().map(|v| quote(v)).collect();
        self.parts.push(format!("\"{key}\":[{}]", body.join(",")));
    }

    fn finish(self, _compact: bool) -> String {
        format!("{{{}}}", self.parts.join(","))
    }
}

#[allow(dead_code)]
fn unused(_: BundleSummary, _: Totals, _: ItemEntry) {}
