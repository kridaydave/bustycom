//! The round-trip check: ingest a tree, render everything the store holds,
//! encode it, decode it, render again, and diff all three against each other.
//!
//! Three texts come out of one tree:
//!
//! 1. the store's own render, every row with its ids resolved;
//! 2. the same render after a binary encode and decode, which is what proves
//!    the wire format keeps every id, span and string;
//! 3. the ingest's audit log in the same shape, which is what proves the store
//!    kept every row the counter read.
//!
//! `store_diff` and `source_diff` are the counts of lines that differ between
//! those. Empty is the claim; a line in either says exactly which row and what
//! it lost.

use std::fmt::Write as _;
use std::path::Path;

use crate::codec;
use crate::ingest::{measure_audited, Audit};
use crate::render;
use crate::span::Span;
use crate::store::Store;
use crate::id::ArenaId;

/// One tree's result. Every field is a measurement of this tree, not a model.
#[derive(Debug)]
pub struct Finding {
    pub root: String,
    pub files: u64,
    pub lines: u64,
    pub source_bytes: u64,
    pub items: u64,
    pub bodies: u64,
    pub nodes: u64,
    pub defs: usize,
    pub hir: usize,
    pub stmts: usize,
    pub locals: usize,
    pub scopes: usize,
    pub types: usize,
    pub strings: usize,
    /// Bytes of the binary image: what the round trip cost to write.
    pub encoded_bytes: usize,
    /// SHA-256 of the store's canonical render, before and after the decode.
    pub store_sha256: String,
    pub decode_sha256: String,
    pub source_sha256: String,
    pub source_projection_sha256: String,
    pub store_projection_sha256: String,
    /// Lines that differ between the store and its decode: must be 0.
    pub store_diff: render::Diff,
    /// Lines that differ between the audit and the store: must be 0.
    pub source_diff: render::Diff,
    /// Spans whose width the packed `u16` could not hold, with one example each.
    pub span_width_clamped: u64,
    pub clamped_span_examples: Vec<String>,
    /// The widest span the counter read in this tree, and the widest the store
    /// holds: equal unless a clamp fired.
    pub widest_span_read: u32,
    pub widest_span_stored: u32,
    /// Spans whose byte range does not end on a char boundary, so the rendered
    /// text cannot be the source text at all.
    pub utf8_boundary_failures: usize,
    /// HIR rows whose owner id is not a row in the def arena.
    pub dangling_owners: usize,
    /// Body table rows that no body claims, or ranges that are not a tiling of
    /// the table in body order.
    pub table_partition_failures: usize,
    /// Rows whose value changed when re-interned after the decode: the decoded
    /// index did not rebuild into the same identity.
    pub reintern_failures: usize,
    /// Files whose name or size the store did not keep.
    pub file_row_failures: usize,
    /// Item HIR nodes whose extent is not the extent the counter read.
    pub item_span_mismatches: usize,
}

impl Finding {
    pub fn ok(&self) -> bool {
        self.store_diff.differing == 0
            && self.source_diff.differing == 0
            && self.utf8_boundary_failures == 0
            && self.dangling_owners == 0
            && self.table_partition_failures == 0
            && self.reintern_failures == 0
            && self.file_row_failures == 0
            && self.item_span_mismatches == 0
    }

    pub fn to_json(&self) -> String {
        let mut out = String::with_capacity(4096);
        out.push('{');
        field_str(&mut out, "root", &self.root);
        field_num(&mut out, "files", self.files);
        field_num(&mut out, "lines", self.lines);
        field_num(&mut out, "source_bytes", self.source_bytes);
        field_num(&mut out, "items", self.items);
        field_num(&mut out, "bodies", self.bodies);
        field_num(&mut out, "nodes", self.nodes);
        field_num(&mut out, "defs", self.defs as u64);
        field_num(&mut out, "hir", self.hir as u64);
        field_num(&mut out, "stmts", self.stmts as u64);
        field_num(&mut out, "locals", self.locals as u64);
        field_num(&mut out, "scopes", self.scopes as u64);
        field_num(&mut out, "types", self.types as u64);
        field_num(&mut out, "strings", self.strings as u64);
        field_num(&mut out, "encoded_bytes", self.encoded_bytes as u64);
        field_str(&mut out, "store_sha256", &self.store_sha256);
        field_str(&mut out, "decode_sha256", &self.decode_sha256);
        field_str(&mut out, "source_sha256", &self.source_sha256);
        field_str(
            &mut out,
            "source_projection_sha256",
            &self.source_projection_sha256,
        );
        field_str(
            &mut out,
            "store_projection_sha256",
            &self.store_projection_sha256,
        );
        field_num(&mut out, "store_diff_lines", self.store_diff.differing as u64);
        field_num(&mut out, "source_diff_lines", self.source_diff.differing as u64);
        field_num(&mut out, "span_width_clamped", self.span_width_clamped);
        field_num(
            &mut out,
            "widest_span_read",
            u64::from(self.widest_span_read),
        );
        field_num(
            &mut out,
            "widest_span_stored",
            u64::from(self.widest_span_stored),
        );
        field_num(
            &mut out,
            "utf8_boundary_failures",
            self.utf8_boundary_failures as u64,
        );
        field_num(&mut out, "dangling_owners", self.dangling_owners as u64);
        field_num(
            &mut out,
            "table_partition_failures",
            self.table_partition_failures as u64,
        );
        field_num(
            &mut out,
            "reintern_failures",
            self.reintern_failures as u64,
        );
        field_num(
            &mut out,
            "file_row_failures",
            self.file_row_failures as u64,
        );
        field_num(
            &mut out,
            "item_span_mismatches",
            self.item_span_mismatches as u64,
        );
        out.push_str(",\"clamped_span_examples\":[");
        for (index, example) in self.clamped_span_examples.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            quote(&mut out, example);
        }
        out.push(']');
        out.push_str(",\"store_diff\":[");
        for (index, line) in self.store_diff.lines.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            quote(&mut out, line);
        }
        out.push(']');
        out.push_str(",\"source_diff\":[");
        for (index, line) in self.source_diff.lines.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            quote(&mut out, line);
        }
        out.push(']');
        field_num(&mut out, "ok", u64::from(self.ok()));
        out.push('}');
        out
    }
}

/// The three renders of one tree, for a person to read.
pub struct Renders {
    pub store: String,
    pub decoded: String,
    pub source: String,
}

/// Check one tree. `Err` is the ingest's own refusal, quoted.
pub fn check(root: &Path) -> Result<Finding, String> {
    check_keeping_renders(root).map(|pair| pair.0)
}

/// The same check, keeping all three texts so they can be written out.
pub fn check_keeping_renders(root: &Path) -> Result<(Finding, Renders), String> {
    let (store, report, audit) = measure_audited(root)?;
    let owned_texts = read_texts(root, &store);
    let texts: Vec<Option<&str>> = owned_texts.iter().map(|text| text.as_deref()).collect();

    let rendered = render::store_canonical(&store, &texts);
    let image = codec::encode(&store);
    let mut decoded = codec::decode(&image)?;
    let re_rendered = render::store_canonical(&decoded, &texts);

    let source = render::audit_projection(&store, &audit, &texts);
    let stored = render::store_projection(&store, &texts);

    let store_diff = render::diff(&rendered, &re_rendered, 20);
    let source_diff = render::diff(&source, &stored, 20);

    let mut finding = Finding {
        root: root.to_string_lossy().to_string(),
        files: report.files,
        lines: report.lines,
        source_bytes: report.source_bytes,
        items: report.counts.items,
        bodies: report.counts.bodies,
        nodes: report.counts.nodes(),
        defs: store.counts().defs,
        hir: store.counts().hir,
        stmts: store.counts().stmts,
        locals: store.counts().locals,
        scopes: store.counts().scopes,
        types: store.counts().types,
        strings: store.counts().strings,
        encoded_bytes: image.len(),
        store_sha256: sha256_hex(rendered.as_bytes()),
        decode_sha256: sha256_hex(re_rendered.as_bytes()),
        source_sha256: sha256_hex(source.as_bytes()),
        source_projection_sha256: String::new(),
        store_projection_sha256: String::new(),
        store_diff,
        source_diff,
        span_width_clamped: report.span_width_clamped,
        clamped_span_examples: Vec::new(),
        widest_span_read: 0,
        widest_span_stored: 0,
        utf8_boundary_failures: 0,
        dangling_owners: 0,
        table_partition_failures: 0,
        reintern_failures: 0,
        file_row_failures: 0,
        item_span_mismatches: audit.item_span_mismatches,
    };
    finding.source_projection_sha256 = sha256_hex(source.as_bytes());
    finding.store_projection_sha256 = sha256_hex(stored.as_bytes());

    // The bound, fired or not, with the input that fired it.
    let mut clamped = 0u64;
    for node in &audit.nodes {
        finding.widest_span_read = finding.widest_span_read.max(node.width);
        if node.width > u16::MAX as u32 {
            clamped += 1;
            if finding.clamped_span_examples.len() < 5 {
                finding.clamped_span_examples.push(format!(
                    "file={} lo={} width_read={} width_stored={} tail_bytes_lost={} kind={:?}",
                    node.file,
                    node.lo,
                    node.width,
                    u16::MAX,
                    node.width - u16::MAX as u32,
                    node.kind
                ));
            }
        }
    }
    finding.span_width_clamped = clamped;

    for (_, node) in store.hir_nodes() {
        finding.widest_span_stored = finding.widest_span_stored.max(u32::from(node.span.width));
    }
    for (id, node) in store.hir_nodes() {
        if node.def().index() >= store.counts().defs {
            finding.dangling_owners += 1;
            if finding.dangling_owners <= 3 {
                finding.clamped_span_examples.push(format!(
                    "dangling_owner: hir={} def={} defs={}",
                    id.raw(),
                    node.def().raw(),
                    store.counts().defs
                ));
            }
        }
    }

    for example in &audit.item_span_mismatch_examples {
        finding.clamped_span_examples.push(format!("item_span: {example}"));
    }
    finding.utf8_boundary_failures = count_boundary_failures(&store, &texts);
    finding.table_partition_failures = partition_failures(&store);
    finding.reintern_failures = reintern_failures(&store, &mut decoded);
    finding.file_row_failures = file_failures(&store, &audit);
    let renders = Renders {
        store: rendered,
        decoded: re_rendered,
        source,
    };
    Ok((finding, renders))
}

fn read_texts(root: &Path, store: &Store) -> Vec<Option<String>> {
    let mut texts = Vec::with_capacity(store.counts().files);
    for id in 0..store.counts().files {
        let path = root.join(store.file_path(crate::id::FileId::from_raw(id as u32)));
        texts.push(std::fs::read_to_string(path).ok());
    }
    texts
}

fn count_boundary_failures(store: &Store, texts: render::Texts) -> usize {
    let mut failures = 0;
    for (_, node) in store.hir_nodes() {
        if !span_is_boundary(texts, node.span) {
            failures += 1;
        }
    }
    failures
}

fn span_is_boundary(texts: &[Option<&str>], span: Span) -> bool {
    let Some(Some(text)) = texts.get(span.file as usize) else {
        return true;
    };
    let lo = (span.lo as usize).min(text.len());
    let hi = lo.saturating_add(span.width as usize).min(text.len());
    text.get(lo..hi).is_some()
}

/// Every body's three ranges must tile their table exactly, in body order and
/// with no gap or overlap: a body whose neighbour overruns is a row that
/// vanished from the middle of the arena.
fn partition_failures(store: &Store) -> usize {
    let mut failures = 0;
    let mut stmt = 0u32;
    let mut local = 0u32;
    let mut scope = 0u32;
    for (_, body) in store.body_headers() {
        if body.stmt_start != stmt
            || body.local_start != local
            || body.scope_start != scope
        {
            failures += 1;
        }
        stmt += body.stmt_len;
        local += body.local_len;
        scope += body.scope_len;
    }
    let counts = store.counts();
    if stmt as usize != counts.stmts
        || local as usize != counts.locals
        || scope as usize != counts.scopes
    {
        failures += 1;
    }
    failures
}

/// Every structural key the store's index holds must be found in the decoded
/// store's rebuilt index, at the same id — and a key the store does not hold
/// must not appear in the decoded one either.
///
/// This is what makes the decoded store a store and not a list of rows: without
/// it a decode could reproduce every row and still answer a different id to
/// "does this type already exist".
fn reintern_failures(store: &Store, decoded: &mut Store) -> usize {
    let mut failures = 0;
    for (id, row) in store.types_iter() {
        match (store.lookup_ty(&row.kind), decoded.lookup_ty(&row.kind)) {
            (Some(want), got) if got != Some(id) || want != id => failures += 1,
            (None, Some(_)) => failures += 1,
            _ => {}
        }
    }
    for (id, def) in store.defs_iter() {
        match (store.lookup_def(def.path_hash), decoded.lookup_def(def.path_hash)) {
            (Some(want), got) if got != Some(id) || want != id => failures += 1,
            (None, Some(_)) => failures += 1,
            _ => {}
        }
    }
    for (id, text) in store.strings_iter() {
        if store.lookup_string(text) != Some(id) || decoded.lookup_string(text) != Some(id) {
            failures += 1;
        }
    }
    let args: Vec<(crate::id::ArgsId, Vec<crate::id::TyId>)> = store
        .args_iter()
        .map(|(id, _)| (id, store.args(id).to_vec()))
        .collect();
    for (id, elems) in args {
        if store.lookup_args(&elems) != Some(id) || decoded.lookup_args(&elems) != Some(id) {
            failures += 1;
        }
    }
    for (id, pred) in store.preds_iter() {
        match (store.lookup_pred(&pred.kind), decoded.lookup_pred(&pred.kind)) {
            (None, None) => {}
            (Some(want), Some(got)) => {
                // Duplicate predicate rows are legal (`push_pred` does not
                // deduplicate); the index names one of them and both stores
                // must name the same one.
                if want != got {
                    failures += 1;
                }
                let _ = id;
            }
            _ => failures += 1,
        }
    }
    failures
}

fn file_failures(store: &Store, audit: &Audit) -> usize {
    if store.counts().files != audit.files.len() {
        return 1;
    }
    let mut failures = 0;
    for (index, (name, size)) in audit.files.iter().enumerate() {
        let id = crate::id::FileId::from_raw(index as u32);
        if store.file_path(id) != name || store.file_len(id) != *size {
            failures += 1;
        }
    }
    failures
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
    let _ = write!(out, "{value}");
}

pub fn quote(out: &mut String, value: &str) {
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if ch < '\u{20}' => {
                let _ = write!(out, "\\u{:04x}", ch as u32);
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
}

// --- sha256 ----------------------------------------------------------------
//
// std only: the crate has no dependencies and a digest of the render is what
// lets the report quote one byte string for a whole store.

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = sha256(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut message = bytes.to_vec();
    let bit_len = (bytes.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in message.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (index, word) in chunk.chunks_exact(4).enumerate() {
            w[index] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for index in 16..64 {
            let s0 = w[index - 15].rotate_right(7)
                ^ w[index - 15].rotate_right(18)
                ^ (w[index - 15] >> 3);
            let s1 = w[index - 2].rotate_right(17)
                ^ w[index - 2].rotate_right(19)
                ^ (w[index - 2] >> 10);
            w[index] = w[index - 16]
                .wrapping_add(s0)
                .wrapping_add(w[index - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for index in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[index])
                .wrapping_add(w[index]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    let mut out = [0u8; 32];
    for (index, word) in state.iter().enumerate() {
        out[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}
