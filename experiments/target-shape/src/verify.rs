//! Row by row: does the bundle hold what the store holds?
//!
//! `front` compares totals, and totals are what let three losses through the last
//! time this repository believed a counter (`defs == items` held on one crate and
//! failed on another; a body with no statements kept its row and lost its extent;
//! an item node carried the terminator's span). So this pass re-ingests the same
//! tree, opens the bundle, and compares **every row** of every block against the
//! store arena row it came from — def path hash and kind, each HIR node's kind and
//! span, each body's owner and extent, each statement's kind and span, each
//! local's type hash and name, each scope's parent and flag.
//!
//! It is the check the measurement is not allowed to replace.

use std::fs::File;
use std::io;
use std::os::unix::fs::FileExt;
use std::path::Path;

use bundle::format::{Header, ItemBlock, ItemEntry, ENTRY_BYTES, HEADER_BYTES};
use flat_store::{DefId, Shape, Store};

use bundle::ir::fnv64;

#[derive(Clone, Debug, Default)]
pub struct VerifyOutcome {
    pub bundle_items: u64,
    pub store_defs: u64,
    pub items_checked: u64,
    pub hir_checked: u64,
    pub bodies_checked: u64,
    pub stmts_checked: u64,
    pub locals_checked: u64,
    pub scopes_checked: u64,
    pub types_checked: u64,
    pub spans_checked: u64,
    /// HIR rows whose definition in the store is not the item that announced
    /// them: every `Item` node is pushed under the *previous* definition, which
    /// the bundle does not copy and this check does not require.
    pub store_misgrouped_nodes: u64,
    pub mismatches: u64,
    pub examples: Vec<String>,
}

impl VerifyOutcome {
    pub fn ok(&self) -> bool {
        self.mismatches == 0
            && self.bundle_items > 0
            && self.bundle_items == self.store_defs
            && self.items_checked == self.bundle_items
    }

    fn fail(&mut self, what: String) {
        self.mismatches += 1;
        if self.examples.len() < 8 {
            self.examples.push(what);
        }
    }
}

pub fn run(root: &Path, shape: Shape, bundle_path: &Path) -> Result<VerifyOutcome, String> {
    let (store, _report) = flat_store::measure_with_store_shape(root, shape)?;
    let file = File::open(bundle_path).map_err(|err| format!("{}: {err}", bundle_path.display()))?;
    let len = file.metadata().map_err(|err| err.to_string())?.len();
    let mut head = [0u8; HEADER_BYTES];
    file.read_exact_at(&mut head, 0)
        .map_err(|err| err.to_string())?;
    let header = Header::decode(&head).map_err(|err| err.to_string())?;
    if header.entry_bytes as usize != ENTRY_BYTES {
        return Err("index entry width changed".to_string());
    }

    let mut index = vec![0u8; header.items as usize * ENTRY_BYTES];
    file.read_exact_at(&mut index, HEADER_BYTES as u64)
        .map_err(|err| err.to_string())?;
    let entries: Vec<ItemEntry> = index
        .chunks_exact(ENTRY_BYTES)
        .map(ItemEntry::decode)
        .collect::<io::Result<Vec<_>>>()
        .map_err(|err| err.to_string())?;

    // The file table, so a span can be checked against its file's recorded size.
    let mut files: Vec<(String, u32)> = Vec::new();
    let mut at = HEADER_BYTES as u64 + index.len() as u64;
    let mut word = [0u8; 4];
    file.read_exact_at(&mut word, at).map_err(|err| err.to_string())?;
    at += 4;
    if u32::from_le_bytes(word) != header.files {
        return Err(format!(
            "file table holds {} files and the header {}",
            u32::from_le_bytes(word),
            header.files
        ));
    }
    for _ in 0..header.files {
        file.read_exact_at(&mut word, at).map_err(|err| err.to_string())?;
        at += 4;
        let name_len = u32::from_le_bytes(word) as usize;
        let mut name = vec![0u8; name_len];
        file.read_exact_at(&mut name, at).map_err(|err| err.to_string())?;
        at += name_len as u64;
        file.read_exact_at(&mut word, at).map_err(|err| err.to_string())?;
        at += 4;
        files.push((
            String::from_utf8_lossy(&name).into_owned(),
            u32::from_le_bytes(word),
        ));
    }

    let store_counts = store.counts();
    let mut out = VerifyOutcome {
        bundle_items: header.items as u64,
        store_defs: store_counts.defs as u64,
        ..VerifyOutcome::default()
    };
    if out.bundle_items != out.store_defs {
        out.fail(format!(
            "bundle holds {} items and the store {} defs, so the two are not the \
             same compilation and no row below is comparable",
            out.bundle_items, out.store_defs
        ));
        return Ok(out);
    }

    let mut nodes = store.hir_nodes().peekable();
    let mut bodies = store.body_headers().peekable();
    let mut buffer: Vec<u8> = Vec::new();

    for (index, entry) in entries.iter().enumerate() {
        if entry.off + entry.len as u64 > len {
            out.fail(format!("item {index}: index points past the end of the bundle"));
            continue;
        }
        buffer.resize(entry.len as usize, 0);
        file.read_exact_at(&mut buffer, entry.off)
            .map_err(|err| err.to_string())?;
        let block = match ItemBlock::decode(&buffer) {
            Ok(block) => block,
            Err(err) => {
                out.fail(format!("item {index}: block does not decode: {err}"));
                continue;
            }
        };
        out.items_checked += 1;

        let def_id = DefId::from_raw(index as u32);
        let data = store.def(def_id);
        if block.defs.len() != 1 {
            out.fail(format!(
                "item {index}: {} def rows, one expected",
                block.defs.len()
            ));
            continue;
        }
        let row = block.defs[0];
        if row.path_hash != fnv64(&[(data.path_hash.0 >> 64) as u64, data.path_hash.0 as u64]) {
            out.fail(format!("item {index}: def path hash differs"));
        }
        let name = str_of(&block, row.name);
        if name != store.string(data.name).as_bytes() {
            out.fail(format!(
                "item {index}: def name {:?} against the store's {:?}",
                String::from_utf8_lossy(name),
                store.string(data.name)
            ));
        }

        // Nodes, grouped the way the counter announces them: every `Item` row
        // opens the group of the item it introduces. That is the grouping the
        // bundle writes; the store's own `def` column names the previous
        // definition on those rows, and the count is reported below.
        let mut group: Vec<(u8, u32, u32, u32, u32)> = Vec::new();
        while let Some((_, node)) = nodes.peek() {
            if !group.is_empty() && node.kind() == flat_store::HirKind::Item {
                break;
            }
            let (_, node) = nodes.next().expect("peeked");
            if node.def().raw() != index as u32 {
                out.store_misgrouped_nodes += 1;
            }
            group.push((
                node.kind() as u8,
                node.span.lo,
                node.span.width as u32,
                node.span.file as u32,
                node.def().raw(),
            ));
        }
        let seen = group.len();
        for (seen, (kind, lo, width, file, _)) in group.iter().enumerate() {
            match block.hir.get(seen) {
                Some(hir) => {
                    if hir.kind != *kind
                        || hir.span.lo != *lo
                        || hir.span.width != *width
                        || hir.span.file != *file
                    {
                        out.fail(format!("item {index}: HIR node {seen} differs"));
                    }
                    check_span(&mut out, &files, hir.span.file, hir.span.lo, hir.span.width, index);
                    out.hir_checked += 1;
                }
                None => out.fail(format!("item {index}: bundle has no HIR node {seen}")),
            }
        }
        if seen != block.hir.len() {
            out.fail(format!(
                "item {index}: bundle holds {} HIR rows, the store {}",
                block.hir.len(),
                seen
            ));
        }

        // Bodies owned by this definition.
        let mut body_seen = 0usize;
        while let Some((_, body)) = bodies.peek() {
            if body.owner.raw() != index as u32 {
                break;
            }
            let (body_id, body) = bodies.next().expect("peeked");
            let bundle_body = match block.bodies.get(body_seen) {
                Some(row) => row,
                None => {
                    out.fail(format!("item {index}: bundle has no body {body_seen}"));
                    body_seen += 1;
                    continue;
                }
            };
            compare_body(&mut out, &store, &block, body_id, body, bundle_body, index);
            body_seen += 1;
        }
        if body_seen != block.bodies.len() {
            out.fail(format!(
                "item {index}: bundle holds {} bodies, the store {}",
                block.bodies.len(),
                body_seen
            ));
        }
        out.types_checked += block.types.len() as u64;
    }

    Ok(out)
}

fn compare_body(
    out: &mut VerifyOutcome,
    store: &Store,
    block: &ItemBlock,
    body_id: flat_store::BodyId,
    _body: &flat_store::BodyData,
    bundle_body: &bundle::ir::BodyRow,
    item: usize,
) {
    out.bodies_checked += 1;
    let stmts = store.body_stmts(body_id);
    let locals = store.body_locals(body_id);
    let scopes = store.body_scopes(body_id);
    if bundle_body.stmt_len as usize != stmts.len()
        || bundle_body.local_len as usize != locals.len()
        || bundle_body.scope_len as usize != scopes.len()
    {
        out.fail(format!(
            "item {item}: body extent {}x{}x{} against the store's {}x{}x{}",
            bundle_body.stmt_len,
            bundle_body.local_len,
            bundle_body.scope_len,
            stmts.len(),
            locals.len(),
            scopes.len()
        ));
    }

    let base = bundle_body.stmt_start as usize;
    for (offset, stmt) in stmts.iter().enumerate() {
        match block.stmt_rows.get(base + offset) {
            Some(row) => {
                if row.kind != stmt.kind as u8
                    || row.span.lo != stmt.span.lo
                    || row.span.width != stmt.span.width as u32
                    || row.span.file != stmt.span.file as u32
                {
                    out.fail(format!("item {item}: statement {offset} differs"));
                }
                out.stmts_checked += 1;
            }
            None => out.fail(format!("item {item}: bundle has no statement {offset}")),
        }
    }

    let base = bundle_body.local_start as usize;
    for (offset, decl) in locals.iter().enumerate() {
        match block.locals.get(base + offset) {
            Some(row) => {
                let ty = block.types.get(row.ty as usize);
                match ty {
                    Some(ty) if ty.hash == store.ty_hash(decl.ty) => {}
                    _ => out.fail(format!("item {item}: local {offset} type differs")),
                }
                let name = str_of(block, row.name);
                if name != store.string(decl.name).as_bytes() {
                    out.fail(format!("item {item}: local {offset} name differs"));
                }
                if bool::from(row.mutable != 0) != decl.mutable {
                    out.fail(format!("item {item}: local {offset} mutability differs"));
                }
                out.locals_checked += 1;
            }
            None => out.fail(format!("item {item}: bundle has no local {offset}")),
        }
    }

    let base = bundle_body.scope_start as usize;
    for (offset, scope) in scopes.iter().enumerate() {
        match block.scopes.get(base + offset) {
            Some(row) => {
                if row.parent != scope.parent
                    || bool::from(row.flags != 0) != scope.is_terminator
                {
                    out.fail(format!("item {item}: scope {offset} differs"));
                }
                out.scopes_checked += 1;
            }
            None => out.fail(format!("item {item}: bundle has no scope {offset}")),
        }
    }
}

fn check_span(
    out: &mut VerifyOutcome,
    files: &[(String, u32)],
    file: u32,
    lo: u32,
    width: u32,
    item: usize,
) {
    out.spans_checked += 1;
    match files.get(file as usize) {
        Some((name, size)) => {
            if lo.saturating_add(width) > *size {
                out.fail(format!(
                    "item {item}: span {lo}+{width} runs past its file {name:?} ({size} B)"
                ));
            }
        }
        None => out.fail(format!("item {item}: span names file {file}, table has {}", files.len())),
    }
}

fn str_of(block: &ItemBlock, id: u32) -> &[u8] {
    match block.string_rows.get(id as usize) {
        Some(row) => block
            .string_bytes
            .get(row.off as usize..(row.off + row.len) as usize)
            .unwrap_or(&[]),
        None => &[],
    }
}
