use std::mem::size_of;

use flat_store::{
    ArenaPlan, ArenaStats, ArgSlice, BodyData, DefData, DefKind, DefPathHash, HirData, HirKind, ImplData,
    LocalDecl, PredData, PredKind, PrimTy, Signature, SourceFile, SourceScope, Span, Stmt,
    StmtKind, Store, StringId, TyData, TyId, TyKind, Visibility,
};

fn define(store: &mut Store, path: u128, name: &str) -> flat_store::DefId {
    let name = store.intern_string(name);
    store.intern_def(DefData {
        path_hash: DefPathHash(path),
        name,
        module: 0,
        kind: DefKind::Struct,
        vis: Visibility::Public,
    })
}

fn populated_store() -> (Store, StringId) {
    let mut store = Store::new();
    let file = store.add_file("lib.rs", 4096);
    let span = Span::new(file, 0, 3);
    let name = store.intern_string("Thing");
    let def = define(&mut store, 11, "Thing");
    let u32_ty = store.prim_ty(PrimTy::U32);
    let args = store.intern_args(&[u32_ty]);
    let slice = store.slice_ty(u32_ty);
    let _pred = store.intern_pred(PredKind::WellFormed(slice));
    let _impl_id = store.push_impl(def, u32_ty, args, def, 0, true);
    let empty_args = store.intern_args(&[]);
    let _sig = store.intern_sig(
        def,
        Signature {
            inputs: args,
            output: u32_ty,
            generics: empty_args,
            flags: 0,
        },
    );
    let _hir = store.push_hir(HirKind::Item, span, def);
    let stmt = store.push_stmt(StmtKind::Nop, span);
    let _local = store.push_local(u32_ty, name, true);
    let _scope = store.push_scope(0, false);
    let _body = store.push_body(BodyData {
        owner: def,
        span: Span::new(flat_store::FileId::from_raw(0), 0, 0),
        stmt_start: stmt.raw(),
        stmt_len: 1,
        local_start: 0,
        local_len: 1,
        scope_start: 0,
        scope_len: 1,
    });
    (store, name)
}

#[test]
fn byte_counters_match_the_size_of_sum() {
    let (store, _name) = populated_store();
    let bytes = store.bytes();
    let checks: [(&str, ArenaStats, usize); 14] = [
        ("types", bytes.types, size_of::<TyData>()),
        ("arg_slices", bytes.arg_slices, size_of::<ArgSlice>()),
        ("arg_elems", bytes.arg_elems, size_of::<TyId>()),
        ("preds", bytes.preds, size_of::<PredData>()),
        ("impls", bytes.impls, size_of::<ImplData>()),
        ("defs", bytes.defs, size_of::<DefData>()),
        ("sigs", bytes.sigs, size_of::<Signature>()),
        ("hir", bytes.hir, size_of::<HirData>()),
        ("bodies", bytes.bodies, size_of::<BodyData>()),
        ("stmts", bytes.stmts, size_of::<Stmt>()),
        ("locals", bytes.locals, size_of::<LocalDecl>()),
        ("scopes", bytes.scopes, size_of::<SourceScope>()),
        ("files", bytes.files, size_of::<SourceFile>()),
        ("strings", bytes.strings, size_of::<u8>()),
    ];

    for (name, stats, entry_bytes) in checks {
        assert_eq!(
            stats.len_bytes,
            stats.entries * entry_bytes,
            "{name}: payload does not match entries * size_of"
        );
        assert!(stats.capacity_bytes >= stats.len_bytes, "{name}");
        assert!(stats.ever_allocated_bytes >= stats.capacity_bytes, "{name}");
    }

    let total = bytes.arena_total();
    assert_eq!(
        total.len_bytes,
        checks
            .iter()
            .map(|(_, stats, _)| stats.len_bytes)
            .sum::<usize>()
    );
    assert_eq!(
        total.entries,
        checks
            .iter()
            .map(|(_, stats, _)| stats.entries)
            .sum::<usize>()
    );

    let counts = store.counts();
    assert_eq!(bytes.interners.types.entries, counts.types);
    assert_eq!(bytes.interners.args.entries, counts.args);
    assert_eq!(bytes.interners.preds.entries, counts.preds);
    assert_eq!(bytes.interners.defs.entries, counts.defs);
    assert_eq!(bytes.interners.sigs.entries, counts.sigs);
    assert_eq!(bytes.interners.strings.entries, counts.strings);
}

#[test]
fn reserved_bytes_include_capacity_and_interner_tables() {
    let (store, _name) = populated_store();
    let bytes = store.bytes();
    assert_eq!(
        bytes.reserved_bytes(),
        bytes.arena_total().capacity_bytes + bytes.interners.total().estimate_bytes
    );
    assert!(bytes.reserved_bytes() > 0);
    assert!(bytes.types.capacity_bytes > 0);
    // Reserved is capacity, so it is never below what the store actually holds.
    assert!(bytes.reserved_bytes() >= bytes.len_bytes());
}

#[test]
fn entry_sizes_are_the_prototypes_byte_costs() {
    let table: [(&str, usize); 14] = [
        ("TyData", size_of::<TyData>()),
        ("ArgSlice", size_of::<ArgSlice>()),
        ("TyId", size_of::<TyId>()),
        ("PredData", size_of::<PredData>()),
        ("ImplData", size_of::<ImplData>()),
        ("DefData", size_of::<DefData>()),
        ("Signature", size_of::<Signature>()),
        ("HirData", size_of::<HirData>()),
        ("Span", size_of::<Span>()),
        ("BodyData", size_of::<BodyData>()),
        ("Stmt", size_of::<Stmt>()),
        ("LocalDecl", size_of::<LocalDecl>()),
        ("SourceScope", size_of::<SourceScope>()),
        ("SourceFile", size_of::<SourceFile>()),
    ];
    for (name, bytes) in table {
        println!("{name:12} {bytes:3} B");
    }

    assert_eq!(size_of::<TyId>(), 4, "ids are 32-bit");
    assert_eq!(size_of::<Span>(), 8, "span is (lo: u32, file: u16, width: u16)");
    assert!(
        size_of::<TyData>() <= 32,
        "type slot within the budget model"
    );
    // C1's pack, pinned exactly rather than bounded: kind + span + def is 13
    // bytes of fields and 16 once the row is aligned, so the 3 bytes of tail
    // padding were part of what every ladder point was priced on. C2 moved the
    // kind into the definition word's low three bits, which removes the padding
    // and the kind byte together: 12 bytes, and the tier's HIR row falls by
    // 4 B per node with the store digest unchanged. A change that moves this
    // number moves the tier's HIR row, and that is a decision.
    assert_eq!(
        size_of::<HirData>(),
        12,
        "HIR row: span 8 + packed kind/def 4, 12 aligned (16 before C2)"
    );
    assert_eq!(
        HirData::MAX_DEFS,
        1 << 29,
        "the packed definition keeps 29 of the word's 32 bits"
    );
}

#[test]
fn an_exact_reservation_holds_the_row_count_and_no_more() {
    // `capacity_bytes` on an unreserved arena is a doubling vector's next growth
    // step, which is why the HIR row read 25.65% slack at 10k lines and 40.73%
    // at 500k; reserving the count the caller already knows is what makes the
    // row held bytes instead of a reservation.
    let rows = 1_000;
    let mut store = Store::new();
    let file = store.add_file("scale.rs", 1 << 20);
    let span = Span::new(file, 0, 1);
    let def = define(&mut store, 7, "scale");
    store.reserve(ArenaPlan {
        hir: rows,
        ..ArenaPlan::default()
    });
    let reserved = store.bytes().hir.capacity_bytes;
    for _ in 0..rows {
        let _ = store.push_hir(HirKind::Expr, span, def);
    }
    let bytes = store.bytes();
    assert_eq!(
        bytes.hir.capacity_bytes, reserved,
        "a push inside the reservation reallocated: {} B before, {} B after",
        reserved, bytes.hir.capacity_bytes
    );
    assert_eq!(
        bytes.hir.capacity_bytes,
        rows * size_of::<HirData>(),
        "an exact reservation of {rows} rows is not {rows} rows of capacity"
    );
    assert_eq!(bytes.hir.len_bytes, bytes.hir.capacity_bytes);
}

#[test]
fn the_reservation_rows_partition_the_reservation() {
    let (store, _name) = populated_store();
    let bytes = store.bytes();
    let rows = bytes.rows();
    let held: usize = rows.iter().map(|(_, row)| row.len_bytes).sum();
    let reserved: usize = rows.iter().map(|(_, row)| row.reserved_bytes).sum();
    // Held is the arena payload plus the slots the interner entries occupy;
    // reserved is the arena capacity plus the slots the tables reserve.
    assert_eq!(held, bytes.len_bytes() + bytes.interners.total().held_bytes);
    assert_eq!(reserved, bytes.reserved_bytes());
    for (name, row) in rows {
        assert!(
            row.reserved_bytes >= row.len_bytes,
            "{name}: reserved {} B under the {} B it holds",
            row.reserved_bytes,
            row.len_bytes
        );
    }
}

#[test]
fn per_entry_resident_cost_at_a_populated_store() {
    let mut store = Store::new();
    let file = store.add_file("scale.rs", 1 << 20);
    let span = Span::new(file, 0, 1);
    let def = define(&mut store, 99, "T");
    let elem = store.prim_ty(PrimTy::U8);
    let name = store.intern_string("x");
    let empty = store.intern_args(&[]);

    const N: u32 = 16_000;
    let mut params = Vec::with_capacity(N as usize);
    for index in 0..N {
        params.push(store.intern_ty(TyKind::Param { index, def }));
    }
    for &param in &params {
        let stmt_start = store.counts().stmts as u32;
        for _ in 0..8 {
            store.push_stmt(StmtKind::Nop, span);
        }
        let local_start = store.counts().locals as u32;
        for _ in 0..4 {
            store.push_local(param, name, false);
        }
        let scope_start = store.counts().scopes as u32;
        for _ in 0..2 {
            store.push_scope(0, false);
        }
        store.push_body(BodyData {
            owner: def,
            span: Span::new(flat_store::FileId::from_raw(0), 0, 0),
            stmt_start,
            stmt_len: 8,
            local_start,
            local_len: 4,
            scope_start,
            scope_len: 2,
        });
        let _ = store.intern_args(&[param, elem]);
        let _ = store.intern_pred(PredKind::WellFormed(param));
        let _ = store.push_hir(HirKind::Expr, span, def);
    }
    for &param in params.iter().take(1_000) {
        let _ = store.push_impl(def, param, empty, def, 0, true);
    }

    let bytes = store.bytes();
    let body_arenas = bytes.bodies.capacity_bytes
        + bytes.stmts.capacity_bytes
        + bytes.locals.capacity_bytes
        + bytes.scopes.capacity_bytes;
    println!(
        "body arenas: {body_arenas} B over {} bodies = {:.1} B/body",
        bytes.bodies.entries,
        body_arenas as f64 / bytes.bodies.entries as f64
    );
    println!(
        "hir:  {} B over {} nodes = {:.1} B/node",
        bytes.hir.capacity_bytes,
        bytes.hir.entries,
        bytes.hir.capacity_bytes as f64 / bytes.hir.entries as f64
    );
    let type_total = bytes.types.capacity_bytes + bytes.interners.types.estimate_bytes;
    println!(
        "types (secondary): {:.1} B/type incl. interner table",
        type_total as f64 / store.counts().types as f64
    );

    assert_eq!(bytes.bodies.entries, N as usize);
    assert_eq!(bytes.stmts.entries, N as usize * 8);
    assert_eq!(bytes.types.entries, store.counts().types);
    assert!(bytes.types.capacity_bytes < 2 * bytes.types.len_bytes.max(1));
    assert!(bytes.hir.capacity_bytes < 2 * bytes.hir.len_bytes);
    assert!(body_arenas > bytes.hir.capacity_bytes);
}

#[test]
#[ignore = "scale measurement: 1M types, 1M HIR nodes, 200k bodies; run with --ignored"]
fn scale_arenas_at_one_million_lines() {
    let mut store = Store::new();
    let file = store.add_file("scale.rs", 1 << 24);
    let span = Span::new(file, 0, 8);
    let def = define(&mut store, 77, "T");
    let elem = store.prim_ty(PrimTy::U8);
    let name = store.intern_string("x");
    let empty = store.intern_args(&[]);

    const TYPES: u32 = 1_000_000;
    for index in 0..TYPES {
        store.intern_ty(TyKind::Param { index, def });
    }

    const HIR_NODES: u32 = 1_000_000;
    for _ in 0..HIR_NODES {
        store.push_hir(HirKind::Expr, span, def);
    }

    const BODIES: u32 = 200_000;
    for _ in 0..BODIES {
        let stmt_start = store.counts().stmts as u32;
        for _ in 0..8 {
            store.push_stmt(StmtKind::Nop, span);
        }
        let local_start = store.counts().locals as u32;
        for _ in 0..4 {
            store.push_local(elem, name, false);
        }
        let scope_start = store.counts().scopes as u32;
        for _ in 0..2 {
            store.push_scope(0, false);
        }
        store.push_body(BodyData {
            owner: def,
            span: Span::new(flat_store::FileId::from_raw(0), 0, 0),
            stmt_start,
            stmt_len: 8,
            local_start,
            local_len: 4,
            scope_start,
            scope_len: 2,
        });
        let _ = empty;
    }

    let bytes = store.bytes();
    let body_arenas = bytes.bodies.capacity_bytes
        + bytes.stmts.capacity_bytes
        + bytes.locals.capacity_bytes
        + bytes.scopes.capacity_bytes;
    println!(
        "HEADLINE body arenas: {:.1} MB over {} bodies, {} stmts, {} locals, {} scopes = {:.0} B/body",
        body_arenas as f64 / (1 << 20) as f64,
        bytes.bodies.entries,
        bytes.stmts.entries,
        bytes.locals.entries,
        bytes.scopes.entries,
        body_arenas as f64 / bytes.bodies.entries as f64
    );
    println!(
        "HEADLINE hir arena:  {:.1} MB over {} nodes = {:.1} B/node",
        bytes.hir.capacity_bytes as f64 / (1 << 20) as f64,
        bytes.hir.entries,
        bytes.hir.capacity_bytes as f64 / bytes.hir.entries as f64
    );
    let type_total = bytes.types.capacity_bytes + bytes.interners.types.estimate_bytes;
    println!(
        "secondary types: {:.1} MB over {} types = {:.1} B/type incl. interner table (slot {} B)",
        type_total as f64 / (1 << 20) as f64,
        bytes.types.entries,
        type_total as f64 / bytes.types.entries as f64,
        bytes.types.len_bytes / bytes.types.entries
    );

    assert!(bytes.types.entries >= TYPES as usize);
    assert_eq!(bytes.types.entries, store.counts().types);
    assert_eq!(bytes.hir.entries, HIR_NODES as usize);
    assert_eq!(bytes.bodies.entries, BODIES as usize);
    assert_eq!(bytes.stmts.entries, BODIES as usize * 8);
    assert!(body_arenas > bytes.hir.capacity_bytes);
}

#[test]
fn the_packed_node_round_trips_its_kind_and_definition() {
    // The node is a span plus one word: 3 bits of kind and 29 bits of
    // definition. Every kind and the largest definition the word addresses have
    // to come back out, because the store's digest is written from them.
    let file = flat_store::FileId::from_raw(7);
    let span = Span::new(file, 40, 12);
    for kind in [
        HirKind::Item,
        HirKind::Expr,
        HirKind::Stmt,
        HirKind::Pat,
        HirKind::Ty,
        HirKind::Path,
    ] {
        for def in [0, 1, 181_069, HirData::MAX_DEFS - 1] {
            let node = HirData::new(kind, span, flat_store::DefId::from_raw(def));
            assert_eq!(node.kind(), kind, "kind round trip at def {def}");
            assert_eq!(node.def().raw(), def, "def round trip at {def}");
            assert_eq!(node.span, span, "span is carried unchanged");
        }
    }
    assert_eq!(size_of::<HirData>(), 12, "the row is two words and a span");
}
