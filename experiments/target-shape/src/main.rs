//! `target-shape` — the streaming front half, measured stage by stage.
//!
//! ```text
//! target-shape front  --root <tier> --bundle-out <file> [--mode stream|batch]
//!                     [--shape folded|path-row] [--store-out <file>]
//! target-shape read   --bundle <file> [--index pread|hold]
//! target-shape verify --root <tier> --bundle <file> [--shape folded|path-row]
//! target-shape digest --root <tier> [--shape folded|path-row] [--audited]
//! ```
//!
//! One JSON object on stdout, `--compact` on one line. Exit 0 when the command
//! finished, 2 on bad input or a failed check (with `{"error": ...}`).
//!
//! `front` is the measured stage: read one file, tokenise and lower it with the
//! store's own ingest, append its items to the flat store and its blocks to the
//! bundle, drop the file, next. `--mode batch` writes the same bytes while
//! holding every block, which is the whole-crate arm the streaming arm is
//! compared to. `read` is the separate feed pass. `verify` and `digest` are the
//! equivalence gates and are not measured.

use std::path::PathBuf;
use std::process::ExitCode;

use flat_store::Shape;
use target_shape::bundle_write::{BundleSummary, Mode};
use target_shape::read::{self, IndexMode};
use target_shape::rows::{BundleRows, Totals};
use target_shape::verify;

const USAGE: &str = "usage: target-shape <front|read|verify|digest> [flags]
  front  --root <tier> --bundle-out <file> [--mode stream|batch] [--shape folded|path-row]
         [--store-out <file>]
  read   --bundle <file> [--index pread|hold]
  verify --root <tier> --bundle <file> [--shape folded|path-row]
  digest --root <tier> [--shape folded|path-row] [--audited]";

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = argv.first().cloned() else {
        return fail(USAGE);
    };
    match command.as_str() {
        "front" => front(&argv[1..]),
        "read" => read_pass(&argv[1..]),
        "verify" => verify_pass(&argv[1..]),
        "digest" => digest(&argv[1..]),
        "--help" | "-h" | "help" => {
            println!("{}", json_string_object("usage", USAGE));
            ExitCode::SUCCESS
        }
        other => fail(&format!("unknown command {other:?}\n{USAGE}")),
    }
}

#[derive(Default)]
struct Flags {
    root: Option<PathBuf>,
    bundle: Option<PathBuf>,
    store_out: Option<PathBuf>,
    mode: Option<Mode>,
    shape: Option<Shape>,
    index: Option<IndexMode>,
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
            "--store-out" => flags.store_out = Some(PathBuf::from(value(key)?)),
            "--mode" => {
                flags.mode = Some(match value(key)?.as_str() {
                    "stream" => Mode::Stream,
                    "batch" => Mode::Batch,
                    other => return Err(format!("--mode takes stream or batch, got {other:?}")),
                })
            }
            "--shape" => {
                flags.shape = Some(match value(key)?.as_str() {
                    "folded" => Shape::Folded,
                    "path-row" => Shape::PathRow,
                    other => return Err(format!("--shape takes folded or path-row, got {other:?}")),
                })
            }
            "--index" => {
                flags.index = Some(match value(key)?.as_str() {
                    "pread" => IndexMode::Pread,
                    "hold" => IndexMode::Hold,
                    other => return Err(format!("--index takes pread or hold, got {other:?}")),
                })
            }
            "--audited" => flags.audited = true,
            "--compact" => flags.compact = true,
            _ => unreachable!(),
        }
    }
    Ok(flags)
}

fn front(args: &[String]) -> ExitCode {
    let flags = match parse(
        args,
        &["--root", "--bundle-out", "--store-out", "--mode", "--shape", "--compact"],
    ) {
        Ok(flags) => flags,
        Err(why) => return fail(&why),
    };
    let Some(root) = flags.root else {
        return fail("front needs --root");
    };
    let Some(bundle_out) = flags.bundle else {
        return fail("front needs --bundle-out");
    };
    let shape = flags.shape.unwrap_or(Shape::Folded);
    let mode = flags.mode.unwrap_or(Mode::Stream);
    let started = std::time::Instant::now();

    let mut observer = match BundleRows::create(&bundle_out, mode) {
        Ok(observer) => observer,
        Err(err) => return fail(&format!("cannot create {bundle_out:?}: {err}")),
    };
    let measured = flat_store::stream_with_store_shape(&root, shape, &mut observer);
    let totals = std::mem::take(&mut observer.totals);
    let orphan_nodes = observer.orphan_nodes;
    let orphan_bodies = observer.orphan_bodies;
    let foreign_def_types = observer.foreign_def_types;
    let folded_defs = observer.folded_defs;
    let summary = match observer.finish() {
        Ok(summary) => summary,
        Err(err) => return fail(&format!("cannot finish the bundle: {err}")),
    };
    let (store, report) = match measured {
        Ok(pair) => pair,
        Err(err) => return fail(&err),
    };

    // The store image is written only when asked for: encoding it is a second
    // copy of the store, and the measured peak must be the front half's, not the
    // front half's plus a serialized image.
    let store_digest = match &flags.store_out {
        Some(path) => {
            let image = flat_store::codec::encode(&store);
            let digest = flat_store::sha256_hex(&image);
            if let Err(err) = std::fs::write(path, &image) {
                return fail(&format!("cannot write {}: {err}", path.display()));
            }
            Some(digest)
        }
        None => None,
    };

    let counts = store.counts();
    let mut out = Object::new();
    out.str("mode", mode.name());
    out.str("shape", report.shape.name());
    out.num("lines", report.lines);
    out.num("files", report.files);
    out.num("source_bytes", report.source_bytes);
    out.num("items", summary.items);
    out.num("bundle_files", summary.files);
    out.num("bundle_bytes", summary.bundle_bytes);
    out.num("index_bytes", summary.index_bytes);
    out.num("file_table_bytes", summary.file_table_bytes);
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
    out.num("bundle_hir", totals.hir);
    out.num("bundle_bodies", totals.bodies);
    out.num("bundle_stmts", totals.stmts);
    out.num("bundle_locals", totals.locals);
    out.num("bundle_scopes", totals.scopes);
    out.num("bundle_string_rows", totals.string_rows);
    out.num("bundle_string_bytes", totals.string_bytes);
    out.num("bundle_type_rows", totals.type_rows);
    out.num("orphan_nodes", orphan_nodes);
    out.num("orphan_bodies", orphan_bodies);
    out.num("foreign_def_types", foreign_def_types);
    out.num("folded_defs", folded_defs);
    out.num("wall_ms", started.elapsed().as_millis() as u64);
    if let Some(kb) = vmhwm_kb() {
        out.num("vmhwm_kb", kb);
    }
    if let Some(digest) = store_digest {
        out.str("store_sha256", &digest);
    }
    // The row-for-row shapes must already agree here, or the run is not a
    // compilation of the store it claims to be.
    let rows_agree = totals.hir == counts.hir as u64
        && totals.bodies == counts.bodies as u64
        && totals.stmts == counts.stmts as u64
        && totals.locals == counts.locals as u64
        && totals.scopes == counts.scopes as u64;
    out.flag("rows_agree_with_store", rows_agree);
    let clean = rows_agree && orphan_nodes == 0 && orphan_bodies == 0 && folded_defs == 0;
    println!("{}", out.finish(flags.compact));
    if clean {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(2)
    }
}

fn read_pass(args: &[String]) -> ExitCode {
    let flags = match parse(args, &["--bundle", "--index", "--compact"]) {
        Ok(flags) => flags,
        Err(why) => return fail(&why),
    };
    let Some(path) = flags.bundle else {
        return fail("read needs --bundle");
    };
    let index = flags.index.unwrap_or(IndexMode::Pread);
    let started = std::time::Instant::now();
    let outcome = match read::run(&path, index) {
        Ok(outcome) => outcome,
        Err(err) => return fail(&format!("{}: {err}", path.display())),
    };
    let mut out = Object::new();
    out.str("index_mode", outcome.index_mode);
    out.num("items", outcome.items);
    out.num("stmts", outcome.stmts);
    out.num("ops", outcome.ops);
    out.num("block_bytes", outcome.block_bytes);
    out.num("max_block_bytes", outcome.max_block);
    out.num("index_held_bytes", outcome.index_held_bytes);
    out.num("mismatched_entries", outcome.mismatched);
    out.num("decode_failed", outcome.decode_failed);
    out.str("read_digest", &format!("{:016x}", outcome.read_digest));
    out.str("artifact_hash", &format!("{:016x}", outcome.artifact_hash));
    out.num("wall_ms", started.elapsed().as_millis() as u64);
    if let Some(kb) = vmhwm_kb() {
        out.num("vmhwm_kb", kb);
    }
    let clean = outcome.items > 0 && outcome.mismatched == 0 && outcome.decode_failed == 0;
    out.flag("ok", clean);
    println!("{}", out.finish(flags.compact));
    if clean {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(2)
    }
}

fn verify_pass(args: &[String]) -> ExitCode {
    let flags = match parse(args, &["--root", "--bundle", "--shape", "--compact"]) {
        Ok(flags) => flags,
        Err(why) => return fail(&why),
    };
    let (Some(root), Some(bundle)) = (flags.root, flags.bundle) else {
        return fail("verify needs --root and --bundle");
    };
    let shape = flags.shape.unwrap_or(Shape::Folded);
    let started = std::time::Instant::now();
    let outcome = match verify::run(&root, shape, &bundle) {
        Ok(outcome) => outcome,
        Err(err) => return fail(&err),
    };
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
    out.num("wall_ms", started.elapsed().as_millis() as u64);
    let ok = outcome.ok();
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

/// This process's own high-water resident set, from `/proc/self/status`.
///
/// `ru_maxrss` is exact for a process but survives `exec`, so a stage forked from
/// a driver that is holding a tier's source text cannot read below that driver's
/// resident set. `VmHWM` resets at `exec`, so it is the stage's own peak with no
/// floor to subtract.
fn vmhwm_kb() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            return rest.split_whitespace().next()?.parse().ok();
        }
    }
    None
}

fn fail(why: &str) -> ExitCode {
    println!("{}", json_string_object("error", why));
    ExitCode::from(2)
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

/// A JSON object built by hand: one object per command, no dependencies.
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

    fn list(&mut self, key: &str, values: &[String]) {
        let body: Vec<String> = values.iter().map(|value| quote(value)).collect();
        self.parts
            .push(format!("\"{key}\":[{}]", body.join(",")));
    }

    fn finish(self, compact: bool) -> String {
        if compact {
            format!("{{{}}}", self.parts.join(","))
        } else {
            format!("{{{}}}", self.parts.join(","))
        }
    }
}

#[allow(dead_code)]
fn unused(_: BundleSummary, _: Totals) {}
