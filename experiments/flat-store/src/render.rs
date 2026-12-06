//! Canonical text renderings of the store and of the ingest's audit log.
//!
//! The round-trip test needs two texts that can be compared line by line: one
//! printed from the store's arenas (before and after a decode), and one printed
//! from the rows the ingest meant to write. Every node, body, statement, local,
//! span, definition and type is on its own line, with every id resolved to its
//! text, so a file diff is the whole proof — there is nothing a reader has to
//! trust the code about.
//!
//! The render is deterministic: the same store always prints the same bytes.

use std::fmt::Write as _;

use crate::defs::DefKind;
use crate::hir::HirKind;
use crate::ingest::Audit;
use crate::mir::StmtKind;
use crate::span::Span;
use crate::store::Store;
use crate::types::{PredKind, PrimTy, TyKind};

/// The text of every file, indexed by `FileId`. `None` where the caller could
/// not read the file back.
pub type Texts<'a> = &'a [Option<&'a str>];

/// Everything the store holds, in id order.
pub fn store_canonical(store: &Store, texts: Texts) -> String {
    let mut out = String::with_capacity(1 << 18);
    let counts = store.counts();
    let _ = writeln!(out, "store files={} defs={} types={} hir={} bodies={} stmts={} locals={} scopes={} strings={}",
        counts.files, counts.defs, counts.types, counts.hir, counts.bodies,
        counts.stmts, counts.locals, counts.scopes, counts.strings);

    for (id, file) in store.files_iter() {
        let _ = writeln!(
            out,
            "file {} {:?} {}",
            id.raw(),
            store.string(file.name),
            file.size
        );
    }

    for (id, text) in store.strings_iter() {
        let _ = writeln!(out, "string {} {:?}", id.raw(), text);
    }

    for (id, def) in store.defs_iter() {
        let _ = writeln!(
            out,
            "def {} name={:?} kind={} module={} vis={:?} path={:032x}",
            id.raw(),
            store.string(def.name),
            def_kind_str(def.kind),
            def.module,
            def.vis,
            def.path_hash.0
        );
    }

    for (id, ty) in store.types_iter() {
        let _ = writeln!(
            out,
            "type {} {} hash={:016x}",
            id.raw(),
            ty_kind_text(store, &ty.kind),
            ty.hash
        );
    }

    for (id, slice) in store.args_iter() {
        let elems: Vec<String> = store
            .args(id)
            .iter()
            .map(|ty| ty.raw().to_string())
            .collect();
        let _ = writeln!(
            out,
            "args {} start={} len={} elems=[{}]",
            id.raw(),
            slice.start,
            slice.len,
            elems.join(",")
        );
    }

    for (id, pred) in store.preds_iter() {
        let _ = writeln!(
            out,
            "pred {} {} hash={:016x}",
            id.raw(),
            pred_kind_text(store, &pred.kind),
            pred.hash
        );
    }

    for (id, sig) in store.sigs_iter() {
        let _ = writeln!(
            out,
            "sig {} inputs={} output={} generics={} flags={}",
            id.raw(),
            sig.inputs.raw(),
            sig.output.raw(),
            sig.generics.raw(),
            sig.flags
        );
    }

    for &(def, sig) in store.sig_owners().iter() {
        let _ = writeln!(out, "sig_owner def={} sig={}", def.raw(), sig.raw());
    }

    for (id, imp) in store.impls_iter() {
        let _ = writeln!(
            out,
            "impl {} trait_def={} self_ty={} args={} def={} module={} polar={} hash={:016x}",
            id.raw(),
            imp.trait_def.raw(),
            imp.self_ty.raw(),
            imp.args.raw(),
            imp.def.raw(),
            imp.module,
            imp.polarity,
            imp.hash
        );
    }

    for (id, node) in store.hir_nodes() {
        let (text, ok) = span_text(texts, node.span);
        let _ = writeln!(
            out,
            "hir {} kind={} file={} lo={} width={} def={} text={}{}",
            id.raw(),
            hir_kind_str(node.kind()),
            node.span.file,
            node.span.lo,
            node.span.width,
            node.def().raw(),
            text,
            if ok { "" } else { " text_error=not_a_char_boundary" }
        );
    }

    for (id, body) in store.body_headers() {
        let _ = writeln!(
            out,
            "body {} owner={} lo={} width={} stmts={}..{} locals={}..{} scopes={}..{}",
            id.raw(),
            body.owner.raw(),
            body.span.lo,
            body.span.width,
            body.stmt_start,
            body.stmt_start + body.stmt_len,
            body.local_start,
            body.local_start + body.local_len,
            body.scope_start,
            body.scope_start + body.scope_len
        );
    }

    for (id, stmt) in store.stmts_iter() {
        let (text, ok) = span_text(texts, stmt.span);
        let _ = writeln!(
            out,
            "stmt {} kind={} file={} lo={} width={} text={}{}",
            id.raw(),
            stmt_kind_str(stmt.kind),
            stmt.span.file,
            stmt.span.lo,
            stmt.span.width,
            text,
            if ok { "" } else { " text_error=not_a_char_boundary" }
        );
    }

    for (id, local) in store.locals_iter() {
        let _ = writeln!(
            out,
            "local {} ty={} name={:?} mutable={}",
            id.raw(),
            local.ty.raw(),
            store.string(local.name),
            local.mutable
        );
    }

    for (id, scope) in store.scopes_iter() {
        let _ = writeln!(
            out,
            "scope {} parent={} terminator={}",
            id.raw(),
            scope.parent,
            scope.is_terminator
        );
    }

    out
}

/// The sections the ingest's rows and the store's rows both describe: files,
/// definitions, HIR nodes and bodies.
///
/// Types, argument slices, predicates, signatures and the body tables have no
/// row on the audit side — they are the store's own derivation — so they are
/// compared store-against-store instead, and `roundtrip` does exactly that.
pub fn store_projection(store: &Store, texts: Texts) -> String {
    let mut out = String::with_capacity(1 << 18);
    let counts = store.counts();
    let _ = writeln!(out, "files {}", counts.files);
    for (id, file) in store.files_iter() {
        let _ = writeln!(
            out,
            "file {} {:?} {}",
            id.raw(),
            store.string(file.name),
            file.size
        );
    }
    let _ = writeln!(out, "defs {}", counts.defs);
    for (id, def) in store.defs_iter() {
        let _ = writeln!(
            out,
            "def {} name={:?} kind={} path={:032x}",
            id.raw(),
            store.string(def.name),
            def_kind_str(def.kind),
            def.path_hash.0
        );
    }
    let _ = writeln!(out, "hir {}", counts.hir);
    for (id, node) in store.hir_nodes() {
        let (text, ok) = span_text(texts, node.span);
        let _ = writeln!(
            out,
            "hir {} kind={} file={} lo={} width={} def={} text={}{}",
            id.raw(),
            hir_kind_str(node.kind()),
            node.span.file,
            node.span.lo,
            node.span.width,
            node.def().raw(),
            text,
            if ok { "" } else { " text_error=not_a_char_boundary" }
        );
    }
    let _ = writeln!(out, "bodies {}", counts.bodies);
    for (id, body) in store.body_headers() {
        let _ = writeln!(
            out,
            "body {} owner={} lo={} width={} stmts={} locals={} scopes={}",
            id.raw(),
            body.owner.raw(),
            body.span.lo,
            body.span.width,
            body.stmt_len,
            body.local_len,
            body.scope_len
        );
    }
    out
}

/// The audit log rendered in `store_projection`'s shape.
///
/// The audit holds the width the counter read, before the packed span's `u16`
/// clamps it, so a clamped row prints a different width here than in the store
/// and the diff names the clamp instead of hiding it.
pub fn audit_projection(store: &Store, audit: &Audit, texts: Texts) -> String {
    let mut out = String::with_capacity(1 << 18);
    let _ = writeln!(out, "files {}", audit.files.len());
    for (index, (name, size)) in audit.files.iter().enumerate() {
        let _ = writeln!(out, "file {index} {name:?} {size}");
    }
    let _ = writeln!(out, "defs {}", audit.defs.len());
    for (index, def) in audit.defs.iter().enumerate() {
        let _ = writeln!(
            out,
            "def {index} name={:?} kind={} path={:032x}",
            def.name,
            def_kind_str(def.kind),
            def.path_hash
        );
    }
    let _ = writeln!(out, "hir {}", audit.nodes.len());
    for (index, node) in audit.nodes.iter().enumerate() {
        let (text, ok) = text_at(texts, node.file, node.lo, node.width);
        let _ = writeln!(
            out,
            "hir {} kind={} file={} lo={} width={} def={} text={}{}",
            index,
            hir_kind_str(node.kind),
            node.file,
            node.lo,
            node.width,
            node.def,
            text,
            if ok { "" } else { " text_error=not_a_char_boundary" }
        );
    }
    let _ = writeln!(out, "bodies {}", audit.bodies.len());
    for (index, body) in audit.bodies.iter().enumerate() {
        let _ = writeln!(
            out,
            "body {} owner={} lo={} width={} stmts={} locals={} scopes={}",
            index, body.owner, body.lo, body.width, body.stmts, body.locals, body.scopes
        );
    }
    let _ = store;
    out
}

/// Where two renders first disagree, with the section header that precedes it.
///
/// Both sides are produced in the same order, so this walks them in step: a
/// missing or extra line shows as a pair, and the section header says which
/// arena lost it.
pub fn diff(expected: &str, actual: &str, limit: usize) -> Diff {
    let left: Vec<&str> = expected.lines().collect();
    let right: Vec<&str> = actual.lines().collect();
    let mut out = Diff {
        lines: Vec::new(),
        differing: 0,
        missing: 0,
        extra: 0,
        section: String::new(),
        expected_lines: left.len(),
        actual_lines: right.len(),
    };
    for index in 0..left.len().max(right.len()) {
        let want = left.get(index).copied();
        let got = right.get(index).copied();
        if want == got {
            if let Some(line) = want {
                // A section header is `<name> <count>`; every row line has more
                // fields than that, so this tracks which arena a diff is in.
                let mut words = line.split(' ');
                let named = words.next();
                let counted = words.next().and_then(|n| n.parse::<usize>().ok());
                if let (Some(name), Some(_)) = (named, counted) {
                    if words.next().is_none() {
                        out.section = name.to_string();
                    }
                }
            }
            continue;
        }
        out.differing += 1;
        if want.is_none() {
            out.extra += 1;
        } else if got.is_none() {
            out.missing += 1;
        }
        if out.lines.len() < limit {
            out.lines.push(format!(
                "[{}] line {}: source={} store={}",
                out.section,
                index,
                want.unwrap_or("<missing>"),
                got.unwrap_or("<missing>")
            ));
        }
    }
    out
}

/// The count of lines that differ, and the first few of them.
#[derive(Clone, Debug, Default)]
pub struct Diff {
    pub lines: Vec<String>,
    pub differing: usize,
    pub missing: usize,
    pub extra: usize,
    pub section: String,
    pub expected_lines: usize,
    pub actual_lines: usize,
}

fn span_text(texts: Texts, span: Span) -> (String, bool) {
    text_at(texts, span.file, span.lo, u32::from(span.width))
}

fn text_at(texts: Texts, file: u16, lo: u32, width: u32) -> (String, bool) {
    let Some(Some(text)) = texts.get(file as usize) else {
        return ("\"<no file>\"".to_string(), true);
    };
    let lo = (lo as usize).min(text.len());
    let hi = lo.saturating_add(width as usize).min(text.len());
    match text.get(lo..hi) {
        Some(slice) => (format!("{slice:?}"), true),
        None => ("\"<not a char boundary>\"".to_string(), false),
    }
}

fn def_kind_str(kind: DefKind) -> &'static str {
    match kind {
        DefKind::Fn => "fn",
        DefKind::Struct => "struct",
        DefKind::Enum => "enum",
        DefKind::Union => "union",
        DefKind::Trait => "trait",
        DefKind::Impl => "impl",
        DefKind::Mod => "mod",
        DefKind::Const => "const",
        DefKind::Static => "static",
        DefKind::TypeAlias => "type",
        DefKind::AssocType => "assoc_type",
        DefKind::Variant => "variant",
    }
}

fn hir_kind_str(kind: HirKind) -> &'static str {
    match kind {
        HirKind::Item => "item",
        HirKind::Expr => "expr",
        HirKind::Stmt => "stmt",
        HirKind::Pat => "pat",
        HirKind::Ty => "ty",
        HirKind::Path => "path",
    }
}

fn stmt_kind_str(kind: StmtKind) -> &'static str {
    match kind {
        StmtKind::Assign => "assign",
        StmtKind::Call => "call",
        StmtKind::StorageLive => "storage_live",
        StmtKind::StorageDead => "storage_dead",
        StmtKind::SetDiscriminant => "set_discriminant",
        StmtKind::Nop => "nop",
    }
}

fn prim_str(prim: PrimTy) -> &'static str {
    match prim {
        PrimTy::Bool => "bool",
        PrimTy::Char => "char",
        PrimTy::Str => "str",
        PrimTy::I8 => "i8",
        PrimTy::I16 => "i16",
        PrimTy::I32 => "i32",
        PrimTy::I64 => "i64",
        PrimTy::I128 => "i128",
        PrimTy::Isize => "isize",
        PrimTy::U8 => "u8",
        PrimTy::U16 => "u16",
        PrimTy::U32 => "u32",
        PrimTy::U64 => "u64",
        PrimTy::U128 => "u128",
        PrimTy::Usize => "usize",
        PrimTy::F32 => "f32",
        PrimTy::F64 => "f64",
    }
}

fn ty_kind_text(store: &Store, kind: &TyKind) -> String {
    match kind {
        TyKind::Prim(prim) => prim_str(*prim).to_string(),
        TyKind::Ref { pointee, mutable } => {
            format!("&{}{}", if *mutable { "mut " } else { "" }, pointee.raw())
        }
        TyKind::Adt { def, args } => {
            format!("adt<{}>({})", def.raw(), args_list(store, *args))
        }
        TyKind::FnDef { def, args } => {
            format!("fndef<{}>({})", def.raw(), args_list(store, *args))
        }
        TyKind::Tuple(args) => format!("tuple({})", args_list(store, *args)),
        TyKind::Slice(inner) => format!("slice({})", inner.raw()),
        TyKind::Param { index, def } => format!("param#{index}@{}", def.raw()),
        TyKind::Projection { def, args } => {
            format!("proj<{}>({})", def.raw(), args_list(store, *args))
        }
    }
}

fn args_list(store: &Store, args: crate::id::ArgsId) -> String {
    store
        .args(args)
        .iter()
        .map(|ty| ty.raw().to_string())
        .collect::<Vec<_>>()
        .join(",")
}

fn pred_kind_text(store: &Store, kind: &PredKind) -> String {
    match kind {
        PredKind::Trait {
            trait_def,
            self_ty,
            args,
        } => format!(
            "trait<{}>({}; {})",
            trait_def.raw(),
            self_ty.raw(),
            args_list(store, *args)
        ),
        PredKind::Outlives { a, b } => format!("outlives({};{})", a.raw(), b.raw()),
        PredKind::WellFormed(ty) => format!("wf({})", ty.raw()),
    }
}
