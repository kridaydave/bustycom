use std::mem::size_of;

use flat_store::{
    BodyData, DefData, DefId, DefKind, DefPathHash, HirKind, PredKind, PrimTy, Span, StmtKind,
    Store, TyData, TyKind, Visibility,
};

fn define(store: &mut Store, path: u128, name: &str) -> DefId {
    let name = store.intern_string(name);
    store.intern_def(DefData {
        path_hash: DefPathHash(path),
        name,
        module: 0,
        kind: DefKind::Struct,
        vis: Visibility::Public,
    })
}

#[test]
fn truncate_drops_everything_a_phase_added() {
    let mut store = Store::new();
    let vec_def = define(&mut store, 1, "Vec");
    let u32_ty = store.prim_ty(PrimTy::U32);
    let local_name = store.intern_string("x");
    let file = store.add_file("phase.rs", 128);
    let span = Span::new(file, 4, 8);
    let before = store.counts();

    let mark = store.mark();
    let args = store.intern_args(&[u32_ty, u32_ty]);
    let vec = store.adt_ty(vec_def, &[u32_ty]);
    let _pred = store.intern_pred(PredKind::Outlives { a: u32_ty, b: vec });
    let _impl_id = store.push_impl(vec_def, vec, args, vec_def, 0, true);
    let _hir = store.push_hir(HirKind::Item, span, vec_def);
    let stmt = store.push_stmt(StmtKind::Nop, span);
    let _local = store.push_local(u32_ty, local_name, true);
    let _scope = store.push_scope(0, false);
    let _body = store.push_body(BodyData {
        owner: vec_def,
        span: Span::new(flat_store::FileId::from_raw(0), 0, 0),
        stmt_start: stmt.raw(),
        stmt_len: 1,
        local_start: 0,
        local_len: 1,
        scope_start: 0,
        scope_len: 1,
    });
    assert!(store.counts().types > before.types);

    store.truncate(mark);
    let after = store.counts();
    assert_eq!(after.types, before.types);
    assert_eq!(after.args, before.args);
    assert_eq!(after.arg_elems, before.arg_elems);
    assert_eq!(after.preds, before.preds);
    assert_eq!(after.impls, before.impls);
    assert_eq!(after.hir, before.hir);
    assert_eq!(after.bodies, before.bodies);
    assert_eq!(after.stmts, before.stmts);
    assert_eq!(after.locals, before.locals);
    assert_eq!(after.scopes, before.scopes);
    assert_eq!(after.marks, 0);
}

#[test]
fn nested_marks_roll_back_one_level_at_a_time() {
    let mut store = Store::new();
    let u32_ty = store.prim_ty(PrimTy::U32);

    let outer = store.mark();
    let slice = store.slice_ty(u32_ty);
    assert_eq!(store.counts().types, 2);

    let inner = store.mark();
    let pair_def = define(&mut store, 9, "Pair");
    let _pair = store.tuple_ty(&[u32_ty, slice]);
    assert_eq!(store.counts().types, 3);
    assert_eq!(store.counts().defs, 1);
    assert_eq!(store.counts().args, 1);

    store.truncate(inner);
    assert_eq!(store.counts().types, 2);
    assert_eq!(store.counts().defs, 0);
    assert_eq!(store.counts().args, 0);
    assert_eq!(store.counts().strings, 0, "the def's name rolled back");

    assert_eq!(store.slice_ty(u32_ty), slice, "outer entries still intern");
    let pair_again = define(&mut store, 9, "Pair");
    assert_eq!(pair_again, pair_def, "the slot is reused after rollback");

    store.truncate(outer);
    assert_eq!(store.counts().types, 1);
    assert_eq!(store.counts().marks, 0);
    assert_eq!(store.prim_ty(PrimTy::U32), u32_ty);
}

#[test]
fn truncating_an_outer_mark_drops_the_inner_ones() {
    let mut store = Store::new();
    let u32_ty = store.prim_ty(PrimTy::U32);

    let outer = store.mark();
    let _slice = store.slice_ty(u32_ty);
    let _inner = store.mark();
    let _ref_ty = store.ref_ty(u32_ty, true);
    assert_eq!(store.counts().marks, 2);

    store.truncate(outer);
    assert_eq!(store.counts().types, 1);
    assert_eq!(store.counts().marks, 0);
}

#[test]
fn truncation_frees_capacity_not_just_length() {
    let mut store = Store::new();
    let param_def = define(&mut store, 3, "T");
    for index in 0..1_000 {
        store.intern_ty(TyKind::Param {
            index,
            def: param_def,
        });
    }

    let mark = store.mark();
    for index in 1_000..50_000 {
        store.intern_ty(TyKind::Param {
            index,
            def: param_def,
        });
    }
    let peak = store.bytes();
    assert!(peak.types.capacity_bytes >= 50_000 * size_of::<TyData>());

    store.truncate(mark);
    let after = store.bytes();
    assert_eq!(after.types.entries, 1_000);
    assert!(
        after.types.capacity_bytes < peak.types.capacity_bytes,
        "capacity did not come down: peak {}, after {}",
        peak.types.capacity_bytes,
        after.types.capacity_bytes
    );
    assert!(
        after.types.capacity_bytes <= after.types.len_bytes + size_of::<TyData>(),
        "shrink left more than one spare entry"
    );
    assert!(
        after.interners.types.capacity < peak.interners.types.capacity,
        "the interner table kept its peak allocation"
    );
    assert!(
        after.interners.types.estimate_bytes < peak.interners.types.estimate_bytes,
        "interner bytes did not come down"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn truncation_returns_memory_to_the_process() {
    use std::io::Read;

    fn rss_bytes() -> Option<usize> {
        let mut statm = String::new();
        std::fs::File::open("/proc/self/statm")
            .ok()?
            .read_to_string(&mut statm)
            .ok()?;
        let pages: usize = statm.split_whitespace().nth(1)?.parse().ok()?;
        Some(pages * 4096)
    }

    let Some(baseline) = rss_bytes() else {
        return;
    };

    let mut store = Store::new();
    let file = store.add_file("bodies.rs", 1024);
    let span = Span::new(file, 0, 1);
    let mark = store.mark();
    for _ in 0..4_000_000 {
        store.push_stmt(StmtKind::Nop, span);
    }
    let held = store.bytes().stmts.capacity_bytes;
    assert!(held >= 32 << 20, "expected a large statement table");
    let peak = rss_bytes().unwrap();
    assert!(peak > baseline);

    store.truncate(mark);
    let after = rss_bytes().unwrap();
    assert!(
        after + held / 4 < peak,
        "truncation did not return memory: baseline {baseline}, peak {peak}, after {after}, held {held}"
    );
}

#[test]
fn truncation_shrinks_the_string_and_argument_tables() {
    let mut store = Store::new();
    let elem = store.prim_ty(PrimTy::U8);
    let mark = store.mark();

    for index in 0..4_000u32 {
        let name = format!("name_{index}_{}", "x".repeat(index as usize % 16));
        let _ = store.intern_string(&name);
        let _ = store.intern_args(&[elem]);
    }
    let big = "y".repeat(1 << 20);
    let big_id = store.intern_string(&big);
    assert_eq!(store.string(big_id).len(), 1 << 20);
    let peak = store.bytes();

    store.truncate(mark);
    let after = store.bytes();
    assert_eq!(store.counts().args, 0);
    assert_eq!(store.counts().strings, 0);
    assert!(
        after.strings.capacity_bytes < peak.strings.capacity_bytes,
        "the string buffer kept its peak allocation"
    );
    assert!(
        after.interners.strings.capacity < peak.interners.strings.capacity,
        "the string hash table kept its peak allocation"
    );
    assert!(
        after.interners.args.capacity < peak.interners.args.capacity,
        "the argument hash table kept its peak allocation"
    );
    assert_eq!(big.len(), 1 << 20, "the test string is the large one");
}
