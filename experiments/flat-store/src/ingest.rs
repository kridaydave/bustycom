//! Ingests real Rust source into the flat store and reports what it holds.
//!
//! The ingest walks a source tree, lexes and structurally counts every `.rs`
//! file with [`crate::count`], and fills the store: one def per item, one
//! signature per function, one impl header per `impl`, one `HirData` node per
//! counted syntax node with its real span, declared types into the type arena,
//! and one `BodyData` per function body with its real statement, local and
//! scope tables.
//!
//! Two things are measured facts here and two are model:
//!
//! - **Measured**: the unit counts (items, functions, bodies, statements,
//!   locals, scopes, nodes), the byte spans of every node, and every arena byte
//!   the store reports — `entries * size_of` plus real vector capacity.
//! - **Model**: the *identity* of what fills a slot. A signature's type
//!   elements are one shared placeholder repeated to the counted parameter
//!   count; a body's statement kinds are all `Nop`; a declared type's generic
//!   arguments are interned `Param` rows. The byte cost of the row is real, the
//!   semantic content is not. Nothing here instantiates a type, so the type
//!   arena holds *declared* types only, and the report says so.
//!
//! Peak RSS of the ingest process itself is reported as `peak_rss_kb`; it is a
//! real `VmHWM` for this process, not the compiler's, and is labelled that way
//! wherever it is quoted.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::bytes::ArenaStats;
use crate::count::{self, Body, Counts, Item, ItemKind, NodeKind, Sink};
use crate::defs::{DefData, DefKind, DefPathHash, Signature, Visibility};
use crate::hash::Fnv;
use crate::hir::HirKind;
use crate::id::DefId;
use crate::id::FileId;
use crate::mir::{BodyData, StmtKind};
use crate::span::Span;
use crate::store::Store;
use crate::types::{PredKind, PrimTy, TyKind};

/// What the ingest could not see, quoted in every report so a number is never
/// read as more than it is.
pub const UNSEEN: [&str; 6] = [
    "macro bodies and macro invocations: balanced and skipped, one expression site per invocation",
    "cfg: both written arms are counted, cfg-off code included",
    "generics: parameters counted per item, nothing instantiated",
    "type inference: no expression is typed, so no monomorphised type set",
    "trait selection and coherence: impl headers counted, no selection performed",
    "codegen: no MIR lowering, no CGU split",
];

/// One measured tree.
pub struct Report {
    pub root: String,
    pub files: u64,
    pub lines: u64,
    pub source_bytes: u64,
    pub counts: Counts,
    pub store_counts: crate::store::Counts,
    pub arenas: Vec<(&'static str, ArenaStats)>,
    pub interners: crate::bytes::InternerBytes,
    /// Reserved capacity over every arena plus the interner tables, which is
    /// what the model reserves rather than what it holds (`payload_bytes`).
    pub reserved_bytes: usize,
    pub payload_bytes: usize,
    pub bodies: u64,
    pub body_arena_bytes: usize,
    pub hir_bytes: usize,
    pub type_arena_bytes: usize,
    /// arg_slices + arg_elems and the arg interner: part of the type row.
    pub arg_bytes: usize,
    pub preds_bytes: usize,
    /// defs + sigs + impls arenas and their interner tables: the name and
    /// signature index a crate-wide lookup needs.
    pub index_bytes: usize,
    /// `fn` keyword occurrences in the raw bytes, strings and comments included:
    /// the same number `grep -c 'fn '` gives, so a reader can reconcile rows.
    pub raw_fn_keywords: u64,
    /// `let` keyword occurrences in the raw bytes, likewise.
    pub raw_lets: u64,
    pub peak_rss_kb: Option<u64>,
    pub wall_ms: u64,
}

impl Report {
    /// Bytes per line of source, per arena group, and per body.
    pub fn body_bytes_per_line(&self) -> f64 {
        ratio(self.body_arena_bytes as u64, self.lines)
    }

    pub fn hir_bytes_per_line(&self) -> f64 {
        ratio(self.hir_bytes as u64, self.lines)
    }

    pub fn type_bytes_per_line(&self) -> f64 {
        ratio(self.type_arena_bytes as u64, self.lines)
    }

    pub fn reserved_bytes_per_line(&self) -> f64 {
        ratio(self.reserved_bytes as u64, self.lines)
    }

    pub fn arg_bytes_per_line(&self) -> f64 {
        ratio(self.arg_bytes as u64, self.lines)
    }

    pub fn preds_bytes_per_line(&self) -> f64 {
        ratio(self.preds_bytes as u64, self.lines)
    }

    pub fn index_bytes_per_line(&self) -> f64 {
        ratio(self.index_bytes as u64, self.lines)
    }

    pub fn body_arena_bytes_per_body(&self) -> f64 {
        ratio(self.body_arena_bytes as u64, self.bodies)
    }

    pub fn hir_bytes_per_node(&self) -> f64 {
        ratio(self.hir_bytes as u64, self.counts.nodes())
    }

    /// HIR nodes when a path folds into the expression that holds it, which is
    /// what rustc's HIR does and this prototype does not: every path root here
    /// is its own arena row, so the pushed figure is an upper bound.
    pub fn hir_nodes_folded(&self) -> u64 {
        self.counts.nodes().saturating_sub(self.counts.paths)
    }

    /// The HIR arena with one row per path removed, scaled from the same
    /// entries, so the rows that remain cost what they cost.
    pub fn hir_bytes_folded(&self) -> usize {
        let nodes = self.counts.nodes();
        if nodes == 0 {
            return 0;
        }
        (self.hir_bytes as u64 * self.hir_nodes_folded() / nodes) as usize
    }

    pub fn hir_bytes_per_line_folded(&self) -> f64 {
        ratio(self.hir_bytes_folded() as u64, self.lines)
    }

    pub fn hir_bytes_per_node_folded(&self) -> f64 {
        ratio(self.hir_bytes_folded() as u64, self.hir_nodes_folded())
    }

    /// The fraction of tokens this layer could not see, because they sit inside
    /// a macro body or an attribute.
    /// Hidden tokens over recorded tokens: `Counts::tokens` already includes
    /// every skipped token, so the hidden rows are a subset of the denominator
    /// and never added to it again. Delegated, so the JSON and the counter
    /// cannot disagree.
    pub fn unseen_token_share(&self) -> f64 {
        self.counts.unseen_token_share()
    }

    /// `fns + hidden_fns` against the raw keyword count: equal or a few over
    /// when a keyword sits in a string or a comment.
    pub fn fn_keywords_reconcile(&self) -> bool {
        self.counts.fns + self.counts.hidden_fns <= self.raw_fn_keywords
    }

    /// The same check for `let`: `locals` counts bodies only, `hidden_lets` the
    /// skipped regions.
    pub fn let_keywords_reconcile(&self) -> bool {
        self.counts.locals + self.counts.hidden_lets <= self.raw_lets
    }

    pub fn bodies_per_mloc(&self) -> f64 {
        ratio(self.bodies.saturating_mul(1_000_000), self.lines)
    }

    pub fn stmts_per_body(&self) -> f64 {
        ratio(self.counts.stmts, self.bodies)
    }

    pub fn locals_per_body(&self) -> f64 {
        ratio(self.counts.locals, self.bodies)
    }

    pub fn scopes_per_body(&self) -> f64 {
        ratio(self.counts.blocks, self.bodies)
    }

    pub fn to_json(&self) -> String {
        let mut out = String::with_capacity(4096);
        out.push('{');
        field_str(&mut out, "root", &self.root);
        field_num(&mut out, "files", self.files);
        field_num(&mut out, "lines", self.lines);
        field_num(&mut out, "source_bytes", self.source_bytes);

        out.push(',');
        out.push_str("\"counts\":{");
        let counts = &self.counts;
        let rows: [(&str, u64); 20] = [
            ("tokens", counts.tokens),
            ("items", counts.items),
            ("fns", counts.fns),
            ("fn_decls", counts.fn_decls),
            ("blocks", counts.blocks),
            ("bodies", counts.bodies),
            ("stmts", counts.stmts),
            ("locals", counts.locals),
            ("exprs", counts.exprs),
            ("pats", counts.pats),
            ("tys", counts.tys),
            ("paths", counts.paths),
            ("adts", counts.adts),
            ("preds", counts.preds),
            ("traits", counts.traits),
            ("impls", counts.impls),
            ("mods", counts.mods),
            ("uses", counts.uses),
            ("macros", counts.macros),
            ("attrs", counts.attrs),
        ];
        for (index, (name, value)) in rows.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            quote(&mut out, name);
            out.push(':');
            out.push_str(&value.to_string());
        }
        out.push_str(",\"nodes\":");
        out.push_str(&counts.nodes().to_string());
        out.push('}');

        out.push_str(",\"store\":{");
        let sc = &self.store_counts;
        let store_rows: [(&str, usize); 14] = [
            ("types", sc.types),
            ("args", sc.args),
            ("arg_elems", sc.arg_elems),
            ("preds", sc.preds),
            ("impls", sc.impls),
            ("defs", sc.defs),
            ("sigs", sc.sigs),
            ("hir", sc.hir),
            ("bodies", sc.bodies),
            ("stmts", sc.stmts),
            ("locals", sc.locals),
            ("scopes", sc.scopes),
            ("files", sc.files),
            ("strings", sc.strings),
        ];
        for (index, (name, value)) in store_rows.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            quote(&mut out, name);
            out.push(':');
            out.push_str(&value.to_string());
        }
        out.push('}');

        out.push_str(",\"arenas\":{");
        for (index, (name, stats)) in self.arenas.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            quote(&mut out, name);
            out.push_str(&format!(
                ":{{\"entries\":{},\"len_bytes\":{},\"capacity_bytes\":{},\"ever_allocated_bytes\":{}}}",
                stats.entries, stats.len_bytes, stats.capacity_bytes, stats.ever_allocated_bytes
            ));
        }
        out.push('}');

        out.push_str(",\"interners\":{");
        for (index, (name, stats)) in self.interners.parts().iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            quote(&mut out, name);
            out.push_str(&format!(
                ":{{\"entries\":{},\"capacity\":{},\"estimate_bytes\":{}}}",
                stats.entries, stats.capacity, stats.estimate_bytes
            ));
        }
        out.push('}');

        field_num(&mut out, "reserved_bytes", self.reserved_bytes as u64);
        field_num(&mut out, "payload_bytes", self.payload_bytes as u64);
        field_num(&mut out, "body_arena_bytes", self.body_arena_bytes as u64);
        field_num(&mut out, "hir_arena_bytes", self.hir_bytes as u64);
        field_num(&mut out, "type_arena_bytes", self.type_arena_bytes as u64);
        field_num(&mut out, "arg_bytes", self.arg_bytes as u64);
        field_num(&mut out, "preds_bytes", self.preds_bytes as u64);
        field_num(&mut out, "index_bytes", self.index_bytes as u64);
        field_num(&mut out, "bodies", self.bodies);
        field_f64(&mut out, "body_bytes_per_line", self.body_bytes_per_line());
        field_f64(&mut out, "hir_bytes_per_line", self.hir_bytes_per_line());
        field_f64(&mut out, "type_bytes_per_line", self.type_bytes_per_line());
        field_f64(
            &mut out,
            "reserved_bytes_per_line",
            self.reserved_bytes_per_line(),
        );
        field_f64(&mut out, "arg_bytes_per_line", self.arg_bytes_per_line());
        field_f64(
            &mut out,
            "preds_bytes_per_line",
            self.preds_bytes_per_line(),
        );
        field_f64(
            &mut out,
            "index_bytes_per_line",
            self.index_bytes_per_line(),
        );
        field_f64(
            &mut out,
            "body_arena_bytes_per_body",
            self.body_arena_bytes_per_body(),
        );
        field_f64(&mut out, "hir_bytes_per_node", self.hir_bytes_per_node());
        field_num(&mut out, "hir_nodes_folded", self.hir_nodes_folded());
        field_num(
            &mut out,
            "hir_arena_bytes_folded",
            self.hir_bytes_folded() as u64,
        );
        field_f64(
            &mut out,
            "hir_bytes_per_line_folded",
            self.hir_bytes_per_line_folded(),
        );
        field_f64(
            &mut out,
            "hir_bytes_per_node_folded",
            self.hir_bytes_per_node_folded(),
        );
        field_num(&mut out, "macro_tokens", self.counts.macro_tokens);
        field_num(&mut out, "attr_tokens", self.counts.attr_tokens);
        field_num(&mut out, "hidden_fns", self.counts.hidden_fns);
        field_num(&mut out, "hidden_lets", self.counts.hidden_lets);
        field_num(&mut out, "raw_fn_keywords", self.raw_fn_keywords);
        field_num(&mut out, "raw_lets", self.raw_lets);
        field_num(
            &mut out,
            "fn_keywords_reconcile",
            u64::from(self.fn_keywords_reconcile()),
        );
        field_num(
            &mut out,
            "let_keywords_reconcile",
            u64::from(self.let_keywords_reconcile()),
        );
        field_f64(&mut out, "unseen_token_share", self.unseen_token_share());
        field_f64(&mut out, "bodies_per_mloc", self.bodies_per_mloc());
        field_f64(&mut out, "stmts_per_body", self.stmts_per_body());
        field_f64(&mut out, "locals_per_body", self.locals_per_body());
        field_f64(&mut out, "scopes_per_body", self.scopes_per_body());
        match self.peak_rss_kb {
            Some(kb) => field_num(&mut out, "peak_rss_kb", kb),
            None => {
                out.push_str(",\"peak_rss_kb\":null");
            }
        }
        field_num(&mut out, "wall_ms", self.wall_ms);
        out.push_str(",\"unseen\":[");
        for (index, line) in UNSEEN.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            quote(&mut out, line);
        }
        out.push_str("]}");
        out
    }
}

fn ratio(numerator: u64, denominator: u64) -> f64 {
    if denominator == 0 {
        return 0.0;
    }
    numerator as f64 / denominator as f64
}

fn quote(out: &mut String, value: &str) {
    out.push('"');
    // Characters, not bytes: a path outside ASCII is the same text it was when
    // it is written back, not one mojibake char per UTF-8 byte.
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if ch < '\u{20}' => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
}

fn field_str(out: &mut String, name: &str, value: &str) {
    if out.len() > 1 {
        out.push(',');
    }
    quote(out, name);
    out.push(':');
    quote(out, value);
}

fn field_num(out: &mut String, name: &str, value: u64) {
    if out.len() > 1 {
        out.push(',');
    }
    quote(out, name);
    out.push(':');
    out.push_str(&value.to_string());
}

fn field_f64(out: &mut String, name: &str, value: f64) {
    if out.len() > 1 {
        out.push(',');
    }
    quote(out, name);
    out.push(':');
    if value.is_finite() {
        out.push_str(&format!("{value:.4}"));
    } else {
        out.push_str("null");
    }
}

/// A sink that fills a store from the counter's stream.
struct Ingest<'s> {
    store: &'s mut Store,
    file: FileId,
    file_bytes: u32,
    /// DefIds in item-id order for the current file.
    defs: Vec<DefId>,
    /// The definition that owns nodes emitted now.
    current: DefId,
    unknown: crate::id::TyId,
    empty_args: crate::id::ArgsId,
    pod_unit: crate::id::TyId,
}

impl<'s> Ingest<'s> {
    fn def_for(&self, item: usize) -> DefId {
        self.defs
            .get(item)
            .copied()
            .unwrap_or_else(|| self.defs.last().copied().unwrap_or(self.current))
    }
}

impl<'s> Sink for Ingest<'s> {
    fn item(&mut self, item: &Item) {
        let name = self.store.intern_string(&item.name);
        let mut hash = Fnv::new();
        hash.bytes(item.module.as_bytes());
        hash.byte(b'/');
        hash.bytes(item.name.as_bytes());
        hash.u32(item.id as u32);
        let def = self.store.intern_def(DefData {
            path_hash: DefPathHash(u128::from(hash.finish())),
            name,
            module: 0,
            kind: def_kind(item.kind),
            vis: Visibility::Public,
        });
        self.defs.push(def);
        self.current = def;

        if item.preds > 0 {
            let self_ty = self.store.adt_ty(def, &[]);
            for _ in 0..item.preds {
                self.store.push_pred(PredKind::Trait {
                    trait_def: def,
                    self_ty,
                    args: self.empty_args,
                });
            }
        }

        match item.kind {
            ItemKind::Struct | ItemKind::Enum | ItemKind::Union => {
                let mut args = Vec::with_capacity(item.generics as usize);
                for index in 0..item.generics {
                    args.push(self.store.intern_ty(TyKind::Param { index, def }));
                }
                let args = self.store.intern_args(&args);
                self.store.intern_ty(TyKind::Adt { def, args });
            }
            ItemKind::Fn => {
                let inputs: Vec<_> = (0..item.params).map(|_| self.unknown).collect();
                let inputs = self.store.intern_args(&inputs);
                let mut generics = Vec::with_capacity(item.generics as usize);
                for index in 0..item.generics {
                    generics.push(self.store.intern_ty(TyKind::Param { index, def }));
                }
                let generics = self.store.intern_args(&generics);
                self.store.intern_sig(
                    def,
                    Signature {
                        inputs,
                        output: self.pod_unit,
                        generics,
                        flags: u32::from(item.has_body),
                    },
                );
            }
            ItemKind::Impl => {
                let self_ty = self.store.adt_ty(def, &[]);
                self.store
                    .push_impl(def, self_ty, self.empty_args, def, 0, true);
            }
            _ => {}
        }
    }

    fn body(&mut self, body: &Body) {
        let span = Span::new(
            self.file,
            body.lo,
            body.width.min(self.file_bytes.saturating_sub(body.lo)),
        );
        let owner = self.def_for(body.item);
        let stmt_start = self.store.counts().stmts as u32;
        for _ in 0..body.stmts {
            self.store.push_stmt(StmtKind::Nop, span);
        }
        let local_start = self.store.counts().locals as u32;
        let name = self.store.intern_string("_");
        for _ in 0..body.locals {
            self.store.push_local(self.unknown, name, false);
        }
        let scope_start = self.store.counts().scopes as u32;
        for _ in 0..body.scopes {
            self.store.push_scope(0, false);
        }
        self.store.push_body(BodyData {
            owner,
            stmt_start,
            stmt_len: body.stmts,
            local_start,
            local_len: body.locals,
            scope_start,
            scope_len: body.scopes,
        });
    }

    fn node(&mut self, kind: NodeKind, lo: u32, width: u32) {
        let span = Span::new(self.file, lo, width.min(self.file_bytes.saturating_sub(lo)));
        let owner = self.current;
        self.store.push_hir(hir_kind(kind), span, owner);
    }
}

fn def_kind(kind: ItemKind) -> DefKind {
    match kind {
        ItemKind::Fn => DefKind::Fn,
        ItemKind::Struct => DefKind::Struct,
        ItemKind::Enum => DefKind::Enum,
        ItemKind::Union => DefKind::Union,
        ItemKind::Trait => DefKind::Trait,
        ItemKind::Impl => DefKind::Impl,
        ItemKind::Mod => DefKind::Mod,
        ItemKind::Const => DefKind::Const,
        ItemKind::Static => DefKind::Static,
        ItemKind::TypeAlias => DefKind::TypeAlias,
        ItemKind::Use | ItemKind::ExternCrate | ItemKind::ExternBlock | ItemKind::Macro => {
            DefKind::Mod
        }
    }
}

fn hir_kind(kind: NodeKind) -> HirKind {
    match kind {
        NodeKind::Item => HirKind::Item,
        NodeKind::Stmt => HirKind::Stmt,
        NodeKind::Expr => HirKind::Expr,
        NodeKind::Pat => HirKind::Pat,
        NodeKind::Ty => HirKind::Ty,
        NodeKind::Path => HirKind::Path,
    }
}

/// Ingest every `.rs` file under `root` and report, keeping the store so a test
/// can inspect what was pushed.
pub fn measure_with_store(root: &Path) -> Result<(Store, Report), String> {
    let start = Instant::now();
    let mut files = Vec::new();
    collect_rs(root, &mut files)?;
    files.sort();

    let mut store = Store::new();
    let mut counts = Counts::default();
    let mut source_bytes = 0u64;
    let unknown = store.prim_ty(PrimTy::U8);
    let empty_args = store.intern_args(&[]);
    // The model's return type: the empty tuple, which is unit.
    let unit = store.tuple_ty(&[]);
    let mut lines = 0u64;
    let mut raw_fn_keywords = 0u64;
    let mut raw_lets = 0u64;

    for path in &files {
        let text = fs::read_to_string(path).map_err(|err| format!("{}: {err}", path.display()))?;
        let rel = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let bytes = text.len();
        source_bytes += bytes as u64;
        lines += text
            .as_bytes()
            .iter()
            .filter(|byte| **byte == b'\n')
            .count() as u64;
        raw_fn_keywords += raw_keyword(text.as_bytes(), b"fn");
        raw_lets += raw_keyword(text.as_bytes(), b"let");
        let file = store.add_file(&rel, u32::try_from(bytes).unwrap_or(u32::MAX));
        let module = module_for(&rel);

        let mut sink = Ingest {
            store: &mut store,
            file,
            file_bytes: u32::try_from(bytes).unwrap_or(u32::MAX),
            defs: Vec::new(),
            current: DefId::from_raw(0),
            unknown,
            empty_args,
            pod_unit: unit,
        };
        let file_counts = count::count(&text, &module, &mut sink);
        counts.add(file_counts);
    }

    let store_counts = store.counts();
    let bytes = store.bytes();
    let arenas: Vec<(&'static str, ArenaStats)> = bytes.arenas().to_vec();
    let body_arena_bytes = bytes.bodies.capacity_bytes
        + bytes.stmts.capacity_bytes
        + bytes.locals.capacity_bytes
        + bytes.scopes.capacity_bytes;
    let report = Report {
        root: root.to_string_lossy().to_string(),
        files: files.len() as u64,
        lines,
        source_bytes,
        counts,
        store_counts,
        arenas,
        interners: bytes.interners,
        reserved_bytes: bytes.reserved_bytes(),
        payload_bytes: bytes.len_bytes(),
        bodies: store_counts.bodies as u64,
        body_arena_bytes,
        hir_bytes: bytes.hir.capacity_bytes,
        type_arena_bytes: bytes.types.capacity_bytes
            + bytes.interners.types.estimate_bytes
            + bytes.arg_slices.capacity_bytes
            + bytes.arg_elems.capacity_bytes
            + bytes.interners.args.estimate_bytes,
        arg_bytes: bytes.arg_slices.capacity_bytes
            + bytes.arg_elems.capacity_bytes
            + bytes.interners.args.estimate_bytes,
        preds_bytes: bytes.preds.capacity_bytes + bytes.interners.preds.estimate_bytes,
        index_bytes: bytes.defs.capacity_bytes
            + bytes.sigs.capacity_bytes
            + bytes.impls.capacity_bytes
            + bytes.interners.defs.estimate_bytes
            + bytes.interners.sigs.estimate_bytes,
        raw_fn_keywords,
        raw_lets,
        peak_rss_kb: peak_rss_kb(),
        wall_ms: start.elapsed().as_millis() as u64,
    };
    Ok((store, report))
}

/// Ingest every `.rs` file under `root` and report.
pub fn measure(root: &Path) -> Result<Report, String> {
    measure_with_store(root).map(|(_, report)| report)
}

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|err| format!("{}: {err}", dir.display()))?;
    let mut children: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|err| format!("{}: {err}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            // Generated build output is not source.
            if path.file_name().is_some_and(|name| name == "target") {
                continue;
            }
            children.push(path);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
    children.sort();
    for child in children {
        collect_rs(&child, out)?;
    }
    Ok(())
}

fn module_for(rel: &str) -> String {
    let trimmed = rel.strip_suffix(".rs").unwrap_or(rel);
    let mut parts: Vec<&str> = trimmed.split('/').collect();
    if parts.first() == Some(&"src") {
        parts.remove(0);
    }
    match parts.as_slice() {
        [] => String::new(),
        ["lib"] | ["main"] | ["mod"] => String::new(),
        [rest @ .., "mod"] => rest.join("/"),
        _ => parts.join("/"),
    }
}

/// Occurrences of `keyword` on a word boundary in the raw bytes: the number a
/// plain `grep -c` gives, so the counter's rows can be reconciled against it.
fn raw_keyword(bytes: &[u8], keyword: &[u8]) -> u64 {
    let mut count = 0u64;
    let mut index = 0usize;
    while index + keyword.len() <= bytes.len() {
        if &bytes[index..index + keyword.len()] == keyword {
            let before_ok = index == 0
                || !(bytes[index - 1].is_ascii_alphanumeric() || bytes[index - 1] == b'_');
            let after = bytes.get(index + keyword.len()).copied();
            let after_ok = after.is_none_or(|byte| !(byte.is_ascii_alphanumeric() || byte == b'_'));
            if before_ok && after_ok {
                count += 1;
                index += keyword.len();
                continue;
            }
        }
        index += 1;
    }
    count
}

fn peak_rss_kb() -> Option<u64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            let kb = rest.trim().trim_end_matches("kB").trim();
            return kb.parse().ok();
        }
    }
    None
}
