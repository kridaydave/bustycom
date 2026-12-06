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
use crate::hir::{HirData, HirKind};
use crate::id::DefId;
use crate::id::FileId;
use crate::mir::{BodyData, LocalDecl, SourceScope, Stmt, StmtKind};
use crate::span::Span;
use crate::store::{ArenaPlan, Store};
use crate::types::{PredKind, PrimTy, TyKind};

/// What a streaming caller sees while the ingest is running, so it can write the
/// rows out and drop them instead of holding the crate.
///
/// Events arrive in file order and, within a file, in the order the store
/// appends the rows they describe. `item` fires when the definition row is
/// pushed; the nodes and the body that belong to it follow. A body is reported
/// with the arena slices the store now holds for it, so an observer writes the
/// store's own rows and not a model of them.
pub trait Rows {
    fn file_start(&mut self, file: FileId, name: &str, size: u32);
    fn item(&mut self, item: &Item, def: DefId);
    fn body(
        &mut self,
        owner: DefId,
        body: &BodyData,
        stmts: &[Stmt],
        locals: &[LocalDecl],
        scopes: &[SourceScope],
    );
    fn node(&mut self, kind: HirKind, span: Span, def: DefId);
    /// The file is finished and the store holds every row it pushed, so an
    /// observer that only recorded ids resolves them here — names, path hashes
    /// and type rows — and hands the file's blocks to its writer.
    fn file_end(&mut self, store: &Store);
}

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

/// What the ingest pushed, row by row, with the widths it read before the
/// packed span's `u16` clamps them.
///
/// This is the round-trip test's source side. A row the ingest meant to write
/// that the store does not hold is a loss; a width here that is not the width in
/// the store is a clamp. Nothing else in the crate keeps that distinction, so
/// the audit travels with the measurement and costs nothing when it is not asked
/// for.
#[derive(Clone, Debug, Default)]
pub struct Audit {
    /// `(relative path, byte length)` for every file the walk read, in file-id
    /// order.
    pub files: Vec<(String, u32)>,
    pub defs: Vec<AuditDef>,
    pub bodies: Vec<AuditBody>,
    pub nodes: Vec<AuditNode>,
    /// Item HIR nodes whose extent is not the extent the counter read for that
    /// item: the store would then locate a definition at its terminator token
    /// and nowhere else.
    pub item_span_mismatches: usize,
    pub item_span_mismatch_examples: Vec<String>,
    /// The last `Item` node's extent, held between the node and the item events.
    pub last_item_node: Option<(u32, u32)>,
}

#[derive(Clone, Debug)]
pub struct AuditDef {
    /// Dense item index inside the file.
    pub item: usize,
    pub module: String,
    pub name: String,
    pub path_hash: u128,
    pub kind: DefKind,
    /// The row `intern_def` returned: two items with one id were folded into
    /// one definition, which is a loss the diff shows.
    pub def: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct AuditBody {
    pub item: usize,
    /// The definition `def_for(item)` resolved to.
    pub owner: u32,
    pub lo: u32,
    /// The width the counter read, before the packed row clamps it.
    pub width: u32,
    pub stmts: u32,
    pub locals: u32,
    pub scopes: u32,
    /// The counter's own expression column for the body, which no arena holds.
    pub exprs: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct AuditNode {
    pub kind: HirKind,
    pub file: u16,
    pub lo: u32,
    pub width: u32,
    pub def: u32,
}

/// One measured tree.
pub struct Report {
    pub root: String,
    /// Which HIR shape this ingest pushed, so a row never has to be guessed at.
    pub shape: Shape,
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
    pub def_index_bytes: usize,
    /// The seven budget rows as (held bytes, reserved bytes) pairs, so a reader
    /// can see which row is still a reservation instead of dividing the total.
    pub reserved_rows: Vec<(&'static str, crate::bytes::RowBytes)>,
    /// The file table and the UTF-8 string buffer plus its interner.
    pub files_bytes: usize,
    pub strings_bytes: usize,
    /// `fn` keyword occurrences in the raw bytes, strings and comments included:
    /// the same number `grep -c 'fn '` gives, so a reader can reconcile rows.
    pub raw_fn_keywords: u64,
    /// `let` keyword occurrences in the raw bytes, likewise.
    pub raw_lets: u64,
    /// `fn` and `let` keywords inside `//` and `/* */`, which are trivia the
    /// counter never sees but the raw count includes.
    pub comment_fns: u64,
    pub comment_lets: u64,
    /// `fn` and `let` keywords inside a string or char literal, likewise.
    pub literal_fns: u64,
    pub literal_lets: u64,
    /// `fn` in type position, `fn(u8) -> u8`: a function-pointer type is not an
    /// item, and the raw count cannot tell them apart.
    pub fn_ptrs: u64,
    /// Spans whose width exceeded the packed row's `u16` and were clamped. Zero
    /// on every tree measured so far; printed because a clamp that nobody counts
    /// is a silent one.
    pub span_width_clamped: u64,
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

    pub fn def_index_bytes_per_line(&self) -> f64 {
        ratio(self.def_index_bytes as u64, self.lines)
    }

    pub fn files_bytes_per_line(&self) -> f64 {
        ratio(self.files_bytes as u64, self.lines)
    }

    pub fn strings_bytes_per_line(&self) -> f64 {
        ratio(self.strings_bytes as u64, self.lines)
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
    pub fn hir_nodes_without_paths(&self) -> u64 {
        self.counts.nodes().saturating_sub(self.counts.paths)
    }

    /// The HIR arena with one row per path removed, scaled from the same
    /// entries, so the rows that remain cost what they cost.
    pub fn hir_bytes_scaled(&self) -> usize {
        // In folded mode the arena already holds `nodes - paths` rows, so its
        // measured capacity is the scaled row and scaling it again would
        // discount the same paths twice.
        if self.shape == Shape::Folded {
            return self.hir_bytes;
        }
        let nodes = self.counts.nodes();
        if nodes == 0 {
            return 0;
        }
        (self.hir_bytes as u64 * self.hir_nodes_without_paths() / nodes) as usize
    }

    pub fn hir_bytes_per_line_scaled(&self) -> f64 {
        ratio(self.hir_bytes_scaled() as u64, self.lines)
    }

    pub fn hir_bytes_per_node_scaled(&self) -> f64 {
        ratio(
            self.hir_bytes_scaled() as u64,
            self.hir_nodes_without_paths(),
        )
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

    /// Every raw `fn` keyword is a counted item, a skipped macro or attribute,
    /// a comment, or a function-pointer type: exactly, or one of the rows is
    /// wrong and the check fails.
    pub fn fn_keywords_attributed(&self) -> u64 {
        self.counts.fns
            + self.counts.hidden_fns
            + self.comment_fns
            + self.literal_fns
            + self.fn_ptrs
    }

    /// Raw keywords that no row claims: the region the counter does not model.
    /// A `let` in a `const` initializer or a `static` is the common case, since
    /// the body machine only enters `fn` bodies. Zero here is the equality.
    pub fn unattributed_fns(&self) -> u64 {
        self.raw_fn_keywords
            .saturating_sub(self.fn_keywords_attributed())
    }

    pub fn unattributed_lets(&self) -> u64 {
        self.raw_lets.saturating_sub(self.let_keywords_attributed())
    }

    pub fn fn_keywords_reconcile(&self) -> bool {
        self.unattributed_fns() == 0
    }

    /// The same accounting for `let`: `locals` counts bodies only, `hidden_lets`
    /// the skipped regions, `comment_lets` the trivia.
    pub fn let_keywords_attributed(&self) -> u64 {
        self.counts.locals + self.counts.hidden_lets + self.comment_lets + self.literal_lets
    }

    pub fn let_keywords_reconcile(&self) -> bool {
        self.unattributed_lets() == 0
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
        field_str(&mut out, "shape", self.shape.name());
        field_num(&mut out, "files", self.files);
        field_num(&mut out, "span_width_clamped", self.span_width_clamped);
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
                ":{{\"entries\":{},\"capacity\":{},\"held_bytes\":{},\"estimate_bytes\":{}}}",
                stats.entries, stats.capacity, stats.held_bytes, stats.estimate_bytes
            ));
        }
        out.push('}');

        out.push_str(",\"reserved_by_row\":{");
        for (index, (name, row)) in self.reserved_rows.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            quote(&mut out, name);
            out.push_str(&format!(
                ":{{\"len_bytes\":{},\"reserved_bytes\":{}}}",
                row.len_bytes, row.reserved_bytes
            ));
        }
        out.push('}');

        field_num(&mut out, "reserved_bytes", self.reserved_bytes as u64);
        field_num(&mut out, "payload_bytes", self.payload_bytes as u64);
        field_num(&mut out, "hir_bytes", self.hir_bytes as u64);
        field_num(&mut out, "hir_bytes_scaled", self.hir_bytes_scaled() as u64);
        field_num(&mut out, "body_arena_bytes", self.body_arena_bytes as u64);
        field_num(&mut out, "hir_arena_bytes", self.hir_bytes as u64);
        field_num(&mut out, "type_arena_bytes", self.type_arena_bytes as u64);
        field_num(&mut out, "arg_bytes", self.arg_bytes as u64);
        field_num(&mut out, "preds_bytes", self.preds_bytes as u64);
        field_num(&mut out, "def_index_bytes", self.def_index_bytes as u64);
        field_num(&mut out, "files_bytes", self.files_bytes as u64);
        field_num(&mut out, "strings_bytes", self.strings_bytes as u64);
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
            "def_index_bytes_per_line",
            self.def_index_bytes_per_line(),
        );
        field_f64(
            &mut out,
            "files_bytes_per_line",
            self.files_bytes_per_line(),
        );
        field_f64(
            &mut out,
            "strings_bytes_per_line",
            self.strings_bytes_per_line(),
        );
        field_f64(
            &mut out,
            "body_arena_bytes_per_body",
            self.body_arena_bytes_per_body(),
        );
        field_f64(&mut out, "hir_bytes_per_node", self.hir_bytes_per_node());
        field_num(
            &mut out,
            "hir_nodes_without_paths",
            self.hir_nodes_without_paths(),
        );
        field_num(
            &mut out,
            "hir_arena_bytes_scaled",
            self.hir_bytes_scaled() as u64,
        );
        field_f64(
            &mut out,
            "hir_bytes_per_line_scaled",
            self.hir_bytes_per_line_scaled(),
        );
        field_f64(
            &mut out,
            "hir_bytes_per_node_scaled",
            self.hir_bytes_per_node_scaled(),
        );
        field_num(&mut out, "macro_tokens", self.counts.macro_tokens);
        field_num(&mut out, "attr_tokens", self.counts.attr_tokens);
        field_num(&mut out, "hidden_fns", self.counts.hidden_fns);
        field_num(&mut out, "hidden_lets", self.counts.hidden_lets);
        field_num(&mut out, "comment_fns", self.comment_fns);
        field_num(&mut out, "comment_lets", self.comment_lets);
        field_num(&mut out, "literal_fns", self.literal_fns);
        field_num(&mut out, "literal_lets", self.literal_lets);
        field_num(&mut out, "fn_ptrs", self.fn_ptrs);
        field_num(&mut out, "raw_fn_keywords", self.raw_fn_keywords);
        field_num(&mut out, "raw_lets", self.raw_lets);
        field_num(
            &mut out,
            "fn_keywords_reconcile",
            u64::from(self.fn_keywords_reconcile()),
        );
        field_num(
            &mut out,
            "fn_keywords_attributed",
            self.fn_keywords_attributed(),
        );
        field_num(&mut out, "unattributed_fns", self.unattributed_fns());
        field_num(&mut out, "unattributed_lets", self.unattributed_lets());
        field_num(
            &mut out,
            "let_keywords_reconcile",
            u64::from(self.let_keywords_reconcile()),
        );
        field_num(
            &mut out,
            "let_keywords_attributed",
            self.let_keywords_attributed(),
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
struct Ingest<'s, R: Rows + ?Sized> {
    store: &'s mut Store,
    audit: Option<&'s mut Audit>,
    rows: Option<&'s mut R>,
    shape: Shape,
    file: FileId,
    file_bytes: u32,
    /// DefIds in item-id order for the current file.
    defs: Vec<DefId>,
    /// The definition that owns nodes emitted now.
    current: DefId,
    unknown: crate::id::TyId,
    empty_args: crate::id::ArgsId,
    pod_unit: crate::id::TyId,
    /// Spans whose width the packed row could not hold, clamped to its `u16`.
    width_clamped: u64,
}

impl<'s, R: Rows + ?Sized> Ingest<'s, R> {
    fn def_for(&self, item: usize) -> DefId {
        self.defs
            .get(item)
            .copied()
            .unwrap_or_else(|| self.defs.last().copied().unwrap_or(self.current))
    }
}

impl<R: Rows + ?Sized> Sink for Ingest<'_, R> {
    fn item(&mut self, item: &Item) {
        if let Some(audit) = self.audit.as_deref_mut() {
            // The counter emits an `Item` HIR node immediately before the item
            // itself; the two must describe the same extent or the store's only
            // record of where a definition sits is the terminator token.
            match audit.last_item_node {
                Some((lo, width)) if (lo, width) != (item.lo, item.width) => {
                    audit.item_span_mismatches += 1;
                    if audit.item_span_mismatch_examples.len() < 3 {
                        audit.item_span_mismatch_examples.push(format!(
                            "{}: node=({}, {}) item=({}, {})",
                            item.name, lo, width, item.lo, item.width
                        ));
                    }
                }
                _ => {}
            }
        }
        let name = self.store.intern_string(&item.name);
        // The file is part of a definition's identity: two files that both
        // resolve to module "" (a crate's lib.rs and main.rs do) would otherwise
        // give their first `use` of the same name one path hash between them,
        // and `intern_def` would fold two definitions into one row.
        let mut hash = Fnv::new();
        hash.u32(self.file.raw());
        hash.bytes(item.module.as_bytes());
        hash.byte(b'/');
        hash.bytes(item.name.as_bytes());
        hash.u32(item.id as u32);
        let path_hash = DefPathHash(u128::from(hash.finish()));
        let def = self.store.intern_def(DefData {
            path_hash,
            name,
            module: 0,
            kind: def_kind(item.kind),
            vis: Visibility::Public,
        });
        if let Some(audit) = self.audit.as_deref_mut() {
            audit.defs.push(AuditDef {
                item: item.id,
                module: item.module.clone(),
                name: item.name.clone(),
                path_hash: path_hash.0,
                kind: def_kind(item.kind),
                def: def.raw(),
            });
        }
        self.defs.push(def);
        self.current = def;
        if let Some(rows) = self.rows.as_deref_mut() {
            rows.item(item, def);
        }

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
        let span = self.span(body.lo, body.width);
        let owner = self.def_for(body.item);
        if let Some(audit) = self.audit.as_deref_mut() {
            audit.bodies.push(AuditBody {
                item: body.item,
                owner: owner.raw(),
                lo: body.lo,
                width: body.width,
                stmts: body.stmts,
                locals: body.locals,
                scopes: body.scopes,
                exprs: body.exprs,
            });
        }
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
        let header = BodyData {
            owner,
            span,
            stmt_start,
            stmt_len: body.stmts,
            local_start,
            local_len: body.locals,
            scope_start,
            scope_len: body.scopes,
        };
        let id = self.store.push_body(header);
        if let Some(rows) = self.rows.as_deref_mut() {
            let stmts = self.store.body_stmts(id);
            let locals = self.store.body_locals(id);
            let scopes = self.store.body_scopes(id);
            rows.body(owner, &header, stmts, locals, scopes);
        }
    }

    fn node(&mut self, kind: NodeKind, lo: u32, width: u32) {
        // Folded: a path keeps no row, so nothing is read for it and the audit
        // that records "what this ingest meant to write" records nothing here
        // either. The counter still counts it in `counts.paths`, which is exactly
        // what the two shapes differ by.
        if self.shape == Shape::Folded && kind == NodeKind::Path {
            return;
        }
        let span = self.span(lo, width);
        let owner = self.current;
        if let Some(audit) = self.audit.as_deref_mut() {
            if kind == NodeKind::Item {
                audit.last_item_node = Some((lo, width));
            }
            audit.nodes.push(AuditNode {
                kind: hir_kind(kind),
                file: span.file,
                lo,
                width,
                def: owner.raw(),
            });
        }
        self.store.push_hir(hir_kind(kind), span, owner);
        if let Some(rows) = self.rows.as_deref_mut() {
            rows.node(hir_kind(kind), span, owner);
        }
    }
}

impl<'s, R: Rows + ?Sized> Ingest<'s, R> {
    /// One span in the current file, bounded by the file, and counted when the
    /// packed row cannot hold its width.
    fn span(&mut self, lo: u32, width: u32) -> Span {
        let width = width.min(self.file_bytes.saturating_sub(lo));
        if width > u16::MAX as u32 {
            self.width_clamped += 1;
        }
        Span::new(self.file, lo, width)
    }
}

pub fn def_kind(kind: ItemKind) -> DefKind {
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

/// The two HIR shapes the store publishes. `PathRow` is what the ingest has
/// always pushed: one arena row per counted node, path roots included.
/// `Folded` is the shape whose row the README carries as a model, pushed for
/// real: a path root folds into the expression that holds it and keeps no row,
/// so the arena reserves and holds `nodes - paths` entries. Measuring the
/// second shape by scaling the first is what made its number a model; this is
/// what makes it an ingest a process can be measured over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    PathRow,
    Folded,
}

impl Shape {
    pub fn name(self) -> &'static str {
        match self {
            Shape::PathRow => "path-row",
            Shape::Folded => "folded",
        }
    }

    /// The rows this shape reserves for `nodes` counted nodes.
    pub fn hir_rows(self, nodes: u64, paths: u64) -> u64 {
        match self {
            Shape::PathRow => nodes,
            Shape::Folded => nodes.saturating_sub(paths),
        }
    }
}

/// Ingest every `.rs` file under `root` and report, keeping the store so a test
/// can inspect what was pushed.
pub fn measure_with_store(root: &Path) -> Result<(Store, Report), String> {
    measure_with_store_shape(root, Shape::PathRow)
}

/// The same ingest at a named HIR shape.
pub fn measure_with_store_shape(root: &Path, shape: Shape) -> Result<(Store, Report), String> {
    measure_audited_shape(root, shape).map(|(store, report, _)| (store, report))
}

/// The same ingest, also recording every row it pushed.
pub fn measure_audited(root: &Path) -> Result<(Store, Report, Audit), String> {
    measure_audited_shape(root, Shape::PathRow)
}

/// The same ingest, recording every row it pushed, at a named HIR shape.
pub fn measure_audited_shape(root: &Path, shape: Shape) -> Result<(Store, Report, Audit), String> {
    let (store, report, audit) = ingest_shape::<dyn Rows>(root, shape, true, None)?;
    Ok((store, report, audit.unwrap_or_default()))
}

/// The same ingest, handing every file's rows to `rows` as they are lowered.
///
/// The store is still built whole — that is what a store is — but no audit is
/// kept, so the only things the process holds beyond the store are one file's
/// text and whatever `rows` chooses to keep between events.
pub fn stream_with_store_shape(
    root: &Path,
    shape: Shape,
    rows: &mut dyn Rows,
) -> Result<(Store, Report), String> {
    let (store, report, _) = ingest_shape(root, shape, false, Some(rows))?;
    Ok((store, report))
}

fn ingest_shape<R: Rows + ?Sized>(
    root: &Path,
    shape: Shape,
    keep_audit: bool,
    mut rows: Option<&mut R>,
) -> Result<(Store, Report, Option<Audit>), String> {
    let start = Instant::now();
    let mut files = Vec::new();
    collect_rs(root, &mut files)?;
    files.sort();
    if files.len() > u16::MAX as usize {
        // The packed span addresses a file by a u16. Truncating an id would fold
        // two files into one silently, so this is a named refusal and not a
        // clamp: nothing measured is anywhere near it, and a tree that is needs
        // the escape row (a wider file id) rather than a wrong span.
        return Err(format!(
            "{} files under {}: a span addresses at most {} files, so this tree is outside \
             the packed span's escape row",
            files.len(),
            root.display(),
            u16::MAX
        ));
    }

    // Size every arena the fill pushes one row per counted structure into. The
    // count is the same `count::count` over the same files with a sink that
    // pushes nothing, so those arenas' capacity is their row count: a doubling
    // vector reserved the next step of its growth curve instead, which read as
    // 25.65% slack at 10k lines and 40.73% at 500k on the HIR row.
    let mut sizing = Counts::default();
    for path in &files {
        let text = fs::read_to_string(path).map_err(|err| format!("{}: {err}", path.display()))?;
        let rel = rel_name(root, path);
        sizing.add(count::count(&text, &module_for(&rel), &mut count::Discard));
    }
    if sizing.items as u64 >= HirData::MAX_DEFS as u64 {
        // A HIR node packs its definition into the word's upper 29 bits. A
        // truncated id would point one node at another item's rows, so this is a
        // named refusal like the file-id one rather than a clamp.
        return Err(format!(
            "{} definitions under {}: a HIR node addresses at most {} definitions, so this \
             tree is outside the packed node's escape row",
            sizing.items,
            root.display(),
            HirData::MAX_DEFS - 1
        ));
    }

    let mut store = Store::new();
    store.reserve(ArenaPlan {
        defs: sizing.items as usize,
        sigs: sizing.fns as usize,
        impls: sizing.impls as usize,
        preds: sizing.preds as usize,
        hir: shape.hir_rows(sizing.nodes(), sizing.paths) as usize,
        bodies: sizing.bodies as usize,
        stmts: sizing.stmts as usize,
        locals: sizing.locals as usize,
        scopes: sizing.blocks as usize,
        files: files.len(),
    });
    let mut audit = Audit::default();
    let mut counts = Counts::default();
    let mut source_bytes = 0u64;
    let unknown = store.prim_ty(PrimTy::U8);
    let empty_args = store.intern_args(&[]);
    // The model's return type: the empty tuple, which is unit.
    let unit = store.tuple_ty(&[]);
    let mut lines = 0u64;
    let mut raw_fn_keywords = 0u64;
    let mut raw_lets = 0u64;
    let mut comment_fns = 0u64;
    let mut comment_lets = 0u64;
    let mut literal_fns = 0u64;
    let mut literal_lets = 0u64;
    let mut fn_ptrs = 0u64;
    let mut span_width_clamped = 0u64;

    for path in &files {
        let text = fs::read_to_string(path).map_err(|err| format!("{}: {err}", path.display()))?;
        let rel = rel_name(root, path);
        let bytes = text.len();
        source_bytes += bytes as u64;
        lines += text
            .as_bytes()
            .iter()
            .filter(|byte| **byte == b'\n')
            .count() as u64;
        raw_fn_keywords += raw_keyword(text.as_bytes(), b"fn");
        raw_lets += raw_keyword(text.as_bytes(), b"let");
        let attribution = attribute(&text);
        comment_fns += attribution.comment_fns;
        comment_lets += attribution.comment_lets;
        literal_fns += attribution.literal_fns;
        literal_lets += attribution.literal_lets;
        fn_ptrs += attribution.fn_ptrs;
        let file = store.add_file(&rel, u32::try_from(bytes).unwrap_or(u32::MAX));
        if keep_audit {
            audit.files.push((rel.clone(), bytes as u32));
        }
        let module = module_for(&rel);
        if let Some(rows) = rows.as_deref_mut() {
            rows.file_start(file, &rel, bytes as u32);
        }

        let mut sink = Ingest {
            store: &mut store,
            audit: if keep_audit {
                Some(&mut audit)
            } else {
                None
            },
            rows: rows.as_deref_mut(),
            shape,
            file,
            file_bytes: u32::try_from(bytes).unwrap_or(u32::MAX),
            defs: Vec::new(),
            current: DefId::from_raw(0),
            unknown,
            empty_args,
            pod_unit: unit,
            width_clamped: 0,
        };
        let file_counts = count::count(&text, &module, &mut sink);
        counts.add(file_counts);
        span_width_clamped += sink.width_clamped;
        drop(sink);
        if let Some(rows) = rows.as_deref_mut() {
            rows.file_end(&store);
        }
    }

    let store_counts = store.counts();
    let bytes = store.bytes();
    let arenas: Vec<(&'static str, ArenaStats)> = bytes.arenas().to_vec();
    let body_arena_bytes = bytes.bodies.capacity_bytes
        + bytes.stmts.capacity_bytes
        + bytes.locals.capacity_bytes
        + bytes.scopes.capacity_bytes;
    // The rows below partition `reserved_bytes`: each arena group and the
    // interner table that indexes it is in exactly one row, so the sum of the
    // rows is the reservation and no arena can be left out of the verdict.
    let type_arena_bytes = bytes.types.capacity_bytes
        + bytes.arg_slices.capacity_bytes
        + bytes.arg_elems.capacity_bytes
        + bytes.interners.types.estimate_bytes
        + bytes.interners.args.estimate_bytes;
    let preds_bytes = bytes.preds.capacity_bytes + bytes.interners.preds.estimate_bytes;
    let def_index_bytes = bytes.defs.capacity_bytes
        + bytes.sigs.capacity_bytes
        + bytes.impls.capacity_bytes
        + bytes.interners.defs.estimate_bytes
        + bytes.interners.sigs.estimate_bytes;
    let files_bytes = bytes.files.capacity_bytes;
    let strings_bytes = bytes.strings.capacity_bytes + bytes.interners.strings.estimate_bytes;
    let report = Report {
        root: root.to_string_lossy().to_string(),
        shape,
        files: files.len() as u64,
        lines,
        source_bytes,
        counts,
        store_counts,
        arenas,
        interners: bytes.interners,
        reserved_rows: bytes.rows().to_vec(),
        reserved_bytes: bytes.reserved_bytes(),
        payload_bytes: bytes.len_bytes(),
        bodies: store_counts.bodies as u64,
        body_arena_bytes,
        hir_bytes: bytes.hir.capacity_bytes,
        arg_bytes: bytes.arg_slices.capacity_bytes
            + bytes.arg_elems.capacity_bytes
            + bytes.interners.args.estimate_bytes,
        type_arena_bytes,
        preds_bytes,
        def_index_bytes,
        files_bytes,
        strings_bytes,
        raw_fn_keywords,
        raw_lets,
        comment_fns,
        comment_lets,
        literal_fns,
        literal_lets,
        fn_ptrs,
        span_width_clamped,
        peak_rss_kb: peak_rss_kb(),
        wall_ms: start.elapsed().as_millis() as u64,
    };
    Ok((
        store,
        report,
        if keep_audit { Some(audit) } else { None },
    ))
}

/// Ingest every `.rs` file under `root` and report.
pub fn measure(root: &Path) -> Result<Report, String> {
    measure_with_store(root).map(|(_, report)| report)
}

/// Ingest every `.rs` file under `root` at a named HIR shape and report.
pub fn measure_shape(root: &Path, shape: Shape) -> Result<Report, String> {
    measure_with_store_shape(root, shape).map(|(_, report)| report)
}

/// A file's path under the tree, in the form its spans and file table use.
fn rel_name(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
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
/// Is `keyword` a whole word at `index`?
fn word_at(bytes: &[u8], index: usize, keyword: &[u8]) -> bool {
    let end = index + keyword.len();
    if end > bytes.len() || &bytes[index..end] != keyword {
        return false;
    }
    let before_ok =
        index == 0 || !(bytes[index - 1].is_ascii_alphanumeric() || bytes[index - 1] == b'_');
    let after_ok =
        end == bytes.len() || !(bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_');
    before_ok && after_ok
}

/// Where the raw `fn` and `let` keyword occurrences of one file sit.
///
/// The four rows partition the raw count: a keyword is in a comment, in a
/// string or char literal, in a type-level `fn(..)` in code, or in none of the
/// three — and that last bucket is what the counter's own rows have to cover.
/// The classification walks the bytes once, so a keyword in a comment is never
/// also a function pointer, and a keyword inside a skipped macro or attribute is
/// counted by the counter as hidden rather than here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Attribution {
    pub comment_fns: u64,
    pub comment_lets: u64,
    pub literal_fns: u64,
    pub literal_lets: u64,
    /// `fn` in type position in code: `fn(u8) -> u8` is not an item.
    pub fn_ptrs: u64,
}

/// How many `keyword` words sit in `bytes[lo..hi]`.
fn words_in(bytes: &[u8], lo: usize, hi: usize, keyword: &[u8]) -> u64 {
    (lo..hi.min(bytes.len()))
        .filter(|&at| word_at(bytes, at, keyword))
        .count() as u64
}

fn is_ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Classify every raw `fn` and `let` occurrence of `text` into one bucket.
pub fn attribute(text: &str) -> Attribution {
    let bytes = text.as_bytes();
    let mut out = Attribution::default();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index..].starts_with(b"//") {
            let end = bytes[index..]
                .iter()
                .position(|byte| *byte == b'\n')
                .map_or(bytes.len(), |offset| index + offset);
            out.comment_fns += words_in(bytes, index, end, b"fn");
            out.comment_lets += words_in(bytes, index, end, b"let");
            index = end;
            continue;
        }
        if bytes[index..].starts_with(b"/*") {
            let start = index;
            index = balanced_comment_end(bytes, index);
            out.comment_fns += words_in(bytes, start, index, b"fn");
            out.comment_lets += words_in(bytes, start, index, b"let");
            continue;
        }
        // A literal before an identifier, whatever its prefix: `"`, `b"`, `r"`,
        // `r#"`, `br"`, `br#"`. `r"C:\"` is one literal, not an `r` and then a
        // string whose closing quote the backslash escapes.
        if let Some(open) = string_open(bytes, index) {
            let start = index;
            index = string_end(bytes, open);
            out.literal_fns += words_in(bytes, start, index, b"fn");
            out.literal_lets += words_in(bytes, start, index, b"let");
            continue;
        }
        if bytes[index] == b'\'' {
            // A char literal holds the word; a lifetime is code.
            if let Some(end) = char_literal_end(bytes, index) {
                out.literal_fns += words_in(bytes, index, end, b"fn");
                out.literal_lets += words_in(bytes, index, end, b"let");
                index = end;
                continue;
            }
        }
        // A macro invocation or definition: `ident!` then a balanced group whose
        // keywords the counter counts as hidden, never as anything here.
        if is_ident(bytes[index]) {
            let start = index;
            while index < bytes.len() && is_ident(bytes[index]) {
                index += 1;
            }
            let word = &bytes[start..index];
            let mut bang = index;
            while bytes
                .get(bang)
                .is_some_and(|byte| byte.is_ascii_whitespace())
            {
                bang += 1;
            }
            if bytes.get(bang) == Some(&b'!') && bytes.get(bang + 1) != Some(&b'=') {
                let mut open = bang + 1;
                while bytes
                    .get(open)
                    .is_some_and(|byte| byte.is_ascii_whitespace())
                {
                    open += 1;
                }
                // `macro_rules! name { ... }` names the macro before its group.
                if bytes.get(open).is_some_and(|byte| is_ident(*byte)) {
                    while bytes.get(open).is_some_and(|byte| is_ident(*byte)) {
                        open += 1;
                    }
                    while bytes
                        .get(open)
                        .is_some_and(|byte| byte.is_ascii_whitespace())
                    {
                        open += 1;
                    }
                }
                if matches!(bytes.get(open), Some(b'(' | b'[' | b'{')) {
                    let end = balanced_end(bytes, open);
                    // A skipped group's code keywords are the counter's hidden
                    // rows, but its comments and literals are trivia the lexer
                    // never tokenizes, so they are attributed here or nowhere.
                    let inner = trivia_in(bytes, open, end);
                    out.comment_fns += inner.comment_fns;
                    out.comment_lets += inner.comment_lets;
                    out.literal_fns += inner.literal_fns;
                    out.literal_lets += inner.literal_lets;
                    index = end;
                    continue;
                }
            }
            // A bare `fn` in code: a pointer type when a group follows it, which
            // is what makes it not an item. The identifier was consumed whole, so
            // the `fn` in `myfn(` never reaches this arm as a word of its own.
            if word == b"fn" {
                let mut after = index;
                while bytes
                    .get(after)
                    .is_some_and(|byte| byte.is_ascii_whitespace())
                {
                    after += 1;
                }
                if bytes.get(after) == Some(&b'(') {
                    out.fn_ptrs += 1;
                }
            }
            continue;
        }
        // An attribute: `#[...]` or `#![...]`, likewise hidden.
        if bytes[index] == b'#' {
            let mut open = index + 1;
            if bytes.get(open) == Some(&b'!') {
                open += 1;
            }
            if bytes.get(open) == Some(&b'[') {
                index = balanced_end(bytes, open);
                continue;
            }
        }
        index += 1;
    }
    out
}

/// The comment and literal keywords inside `bytes[lo..hi]`, and nothing else.
///
/// A skipped macro or attribute group is balanced whole, so its code keywords
/// belong to the counter's hidden rows; the trivia inside it belongs to no row,
/// which is why the scanner has to walk back through the group for it.
fn trivia_in(bytes: &[u8], lo: usize, hi: usize) -> Attribution {
    let mut out = Attribution::default();
    let mut index = lo;
    while index < hi.min(bytes.len()) {
        if bytes[index..].starts_with(b"//") {
            let end = bytes[index..]
                .iter()
                .position(|byte| *byte == b'\n')
                .map_or(hi, |offset| (index + offset).min(hi));
            out.comment_fns += words_in(bytes, index, end, b"fn");
            out.comment_lets += words_in(bytes, index, end, b"let");
            index = end;
            continue;
        }
        if bytes[index..].starts_with(b"/*") {
            let start = index;
            index = balanced_comment_end(bytes, index).min(hi);
            out.comment_fns += words_in(bytes, start, index, b"fn");
            out.comment_lets += words_in(bytes, start, index, b"let");
            continue;
        }
        if let Some(quote) = string_open(bytes, index) {
            let start = index;
            index = string_end(bytes, quote).min(hi);
            out.literal_fns += words_in(bytes, start, index, b"fn");
            out.literal_lets += words_in(bytes, start, index, b"let");
            continue;
        }
        if bytes[index] == b'\'' {
            if let Some(end) = char_literal_end(bytes, index) {
                out.literal_fns += words_in(bytes, index, end, b"fn");
                out.literal_lets += words_in(bytes, index, end, b"let");
                index = end.min(hi);
                continue;
            }
        }
        index += 1;
    }
    out
}

/// The index just past the group that opens at `open`.
///
/// Delimiters inside a string, char or comment are not this group's, so `m!("(")`
/// closes at its own `)` instead of running to end of file on the quoted one.
fn balanced_end(bytes: &[u8], open: usize) -> usize {
    let mut depth = 0usize;
    let mut index = open;
    while index < bytes.len() {
        if bytes[index..].starts_with(b"//") {
            index = bytes[index..]
                .iter()
                .position(|byte| *byte == b'\n')
                .map_or(bytes.len(), |offset| index + offset);
            continue;
        }
        if bytes[index..].starts_with(b"/*") {
            index = balanced_comment_end(bytes, index);
            continue;
        }
        if let Some(quote) = string_open(bytes, index) {
            index = string_end(bytes, quote);
            continue;
        }
        if bytes[index] == b'\'' {
            if let Some(end) = char_literal_end(bytes, index) {
                index = end;
                continue;
            }
        }
        match bytes[index] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return index + 1;
                }
            }
            _ => {}
        }
        index += 1;
    }
    bytes.len()
}

/// Occurrences of `keyword` on a word boundary in the raw bytes: the number a
/// plain `grep -c` gives, so the counter's rows can be reconciled against it.
fn raw_keyword(bytes: &[u8], keyword: &[u8]) -> u64 {
    (0..bytes.len())
        .filter(|&at| word_at(bytes, at, keyword))
        .count() as u64
}

/// The index just past the `/* */` block that opens at `index`.
fn balanced_comment_end(bytes: &[u8], index: usize) -> usize {
    let mut cursor = index + 2;
    let mut depth = 1usize;
    while cursor < bytes.len() && depth > 0 {
        if bytes[cursor..].starts_with(b"/*") {
            depth += 1;
            cursor += 2;
        } else if bytes[cursor..].starts_with(b"*/") {
            depth -= 1;
            cursor += 2;
        } else {
            cursor += 1;
        }
    }
    cursor
}

/// The index of the quote that opens the literal starting at `index`, if any.
fn string_open(bytes: &[u8], index: usize) -> Option<usize> {
    let mut cursor = index;
    if bytes.get(cursor) == Some(&b'b') {
        cursor += 1;
    }
    if bytes.get(cursor) == Some(&b'r') {
        cursor += 1;
        while bytes.get(cursor) == Some(&b'#') {
            cursor += 1;
        }
    }
    (bytes.get(cursor) == Some(&b'"')).then_some(cursor)
}

/// The index just past the string literal whose opening quote is at `quote`.
fn string_end(bytes: &[u8], quote: usize) -> usize {
    // The hash count is the number of `#` between the `r`/`pound` prefix and the
    // quote; it also ends the literal, so `r#"..."#` is closed by `"#`.
    let mut hashes = 0usize;
    let mut back = quote;
    while back > 0 && bytes[back - 1] == b'#' {
        hashes += 1;
        back -= 1;
    }
    let raw = back > 0 && bytes[back - 1] == b'r';
    let mut cursor = quote + 1;
    while cursor < bytes.len() {
        if raw {
            if bytes[cursor] == b'"'
                && bytes[cursor + 1..]
                    .iter()
                    .take(hashes)
                    .filter(|byte| **byte == b'#')
                    .count()
                    == hashes
            {
                return cursor + 1 + hashes;
            }
            cursor += 1;
        } else {
            match bytes[cursor] {
                b'\\' => cursor += 2,
                b'"' => return cursor + 1,
                _ => cursor += 1,
            }
        }
    }
    bytes.len()
}

/// The index just past a char literal at `index`, or None for a lifetime.
fn char_literal_end(bytes: &[u8], index: usize) -> Option<usize> {
    let mut cursor = index + 1;
    if bytes.get(cursor) == Some(&b'\\') {
        cursor += 2;
    } else {
        cursor += 1;
    }
    (bytes.get(cursor) == Some(&b'\'')).then_some(cursor + 1)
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
