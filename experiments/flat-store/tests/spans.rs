use flat_store::{DefData, DefKind, DefPathHash, HirKind, PrimTy, Span, Store, Visibility};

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

#[test]
fn spans_are_file_local_and_carry_width() {
    let mut store = Store::new();
    let a = store.add_file("a.rs", 100);
    let b = store.add_file("b.rs", 50);

    let in_a = Span::new(a, 10, 5);
    let in_b = Span::new(b, 10, 5);

    assert_eq!(in_a.end(), 15);
    assert_eq!(in_a.width, 5);
    assert_eq!(in_a.lo, 10);
    assert_ne!(in_a, in_b, "same lo and width, different file");
    assert_eq!(store.file_name(in_a.file_id()), "a.rs");
    assert_eq!(store.file(in_b.file_id()).size, 50);
}

#[test]
fn spans_join_only_inside_one_file() {
    let mut store = Store::new();
    let a = store.add_file("a.rs", 100);
    let b = store.add_file("b.rs", 50);

    let first = Span::new(a, 10, 5);
    let second = Span::new(a, 12, 4);
    assert_eq!(first.join(second), Some(Span::new(a, 10, 6)));

    let other_file = Span::new(b, 10, 5);
    assert_eq!(first.join(other_file), None);
    assert!(Span::new(a, 4, 0).is_empty());
}

#[test]
fn hir_nodes_store_width_not_absolute_position() {
    let mut store = Store::new();
    let def = define(&mut store, 21, "Thing");
    let file = store.add_file("node.rs", 256);
    let span = Span::new(file, 32, 7);

    let node = store.push_hir(HirKind::Expr, span, def);
    let stored = store.hir(node).span;

    assert_eq!(stored.file_id(), file);
    assert_eq!(stored.lo, 32);
    assert_eq!(stored.width, 7);
    assert_eq!(stored.end(), 39);

    let moved = Span::new(store.add_file("moved.rs", 256), stored.lo, stored.width as u32);
    assert_eq!(moved.width, stored.width, "moving files keeps the width");
    let _ = store.prim_ty(PrimTy::Bool);
}
