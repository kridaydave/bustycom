use flat_store::{
    ArgsId, DefData, DefId, DefKind, DefPathHash, PredKind, PrimTy, Signature, Span, Store, TyData,
    TyId, TyKind, Visibility,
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

fn vec_of(store: &mut Store, def: DefId, elem: TyId) -> TyId {
    store.adt_ty(def, &[elem])
}

fn build(prelude: bool) -> (Store, TyId) {
    let mut store = Store::new();
    if prelude {
        let bool_ty = store.prim_ty(PrimTy::Bool);
        let _ = store.slice_ty(bool_ty);
    }
    let vec_def = define(&mut store, 0xfeed, "Vec");
    let u32_ty = store.prim_ty(PrimTy::U32);
    let ty = vec_of(&mut store, vec_def, u32_ty);
    (store, ty)
}

#[test]
fn interning_is_idempotent() {
    let mut store = Store::new();

    let u32_ty = store.prim_ty(PrimTy::U32);
    assert_eq!(u32_ty, store.prim_ty(PrimTy::U32));
    assert_eq!(store.counts().types, 1);

    let vec_def = define(&mut store, 1, "Vec");
    let vec = vec_of(&mut store, vec_def, u32_ty);
    assert_eq!(vec, vec_of(&mut store, vec_def, u32_ty));
    assert_eq!(store.counts().types, 2);
    assert_eq!(store.counts().args, 1);
    assert_eq!(store.counts().arg_elems, 1);

    let empty = store.intern_args(&[]);
    assert_eq!(empty, store.intern_args(&[]));
    assert_eq!(store.counts().args, 2);
    assert_eq!(store.counts().arg_elems, 1);

    let args = store.intern_args(&[u32_ty]);
    let pred = store.intern_pred(PredKind::Trait {
        trait_def: vec_def,
        self_ty: vec,
        args,
    });
    assert_eq!(
        pred,
        store.intern_pred(PredKind::Trait {
            trait_def: vec_def,
            self_ty: vec,
            args,
        })
    );
    assert_eq!(store.counts().preds, 1);

    let name_a = store.intern_string("clone");
    let name_b = store.intern_string("clone");
    assert_eq!(name_a, name_b);
    assert_eq!(store.string(name_a), "clone");
    assert_eq!(store.counts().strings, 2);
}

#[test]
fn pointer_equality_holds_inside_one_store() {
    let mut store = Store::new();
    let u8_ty = store.prim_ty(PrimTy::U8);

    let built_bottom_up = store.slice_ty(u8_ty);
    let u8_again = store.prim_ty(PrimTy::U8);
    let built_from_lookup = store.slice_ty(u8_again);

    assert_eq!(built_bottom_up, built_from_lookup);
    assert_eq!(
        store.ty_hash(built_bottom_up),
        store.ty_hash(built_from_lookup)
    );
    assert_eq!(store.ty(built_bottom_up), store.ty(built_from_lookup));
    assert_eq!(store.counts().types, 2);
}

#[test]
fn structural_equality_holds_across_stores() {
    let (first, first_ty) = build(false);
    let (second, second_ty) = build(true);

    assert_ne!(first_ty.raw(), second_ty.raw(), "ids are store-local");
    assert_eq!(first.ty_hash(first_ty), second.ty_hash(second_ty));
    assert!(first.ty_eq_cross(first_ty, &second, second_ty));
    assert!(second.ty_eq_cross(second_ty, &first, first_ty));

    let (mut third, _) = build(false);
    let elem = third.prim_ty(PrimTy::U8);
    let third_slice = third.slice_ty(elem);
    assert!(!first.ty_eq_cross(first_ty, &third, third_slice));
}

#[test]
fn structural_hash_distinguishes_children() {
    let mut store = Store::new();
    let i32_ty = store.prim_ty(PrimTy::I32);
    let i64_ty = store.prim_ty(PrimTy::I64);

    let left = store.slice_ty(i32_ty);
    let right = store.slice_ty(i64_ty);
    assert_ne!(store.ty_hash(left), store.ty_hash(right));

    let box_def = define(&mut store, 4, "Box");
    let boxed = store.adt_ty(box_def, &[i32_ty]);
    let wrapped = store.tuple_ty(&[left, boxed]);
    assert!(matches!(store.ty_kind(wrapped), TyKind::Tuple(_)));
}

#[test]
fn rollback_then_reintern_reuses_the_slot() {
    let mut store = Store::new();
    let vec_def = define(&mut store, 5, "Vec");
    let u32_ty = store.prim_ty(PrimTy::U32);
    let hash_before = store.ty_hash(u32_ty);

    let mark = store.mark();
    let vec = vec_of(&mut store, vec_def, u32_ty);
    let vec_hash = store.ty_hash(vec);
    assert_eq!(store.counts().types, 2);

    store.truncate(mark);
    assert_eq!(store.counts().types, 1);

    let vec_again = vec_of(&mut store, vec_def, u32_ty);
    assert_eq!(vec_again, vec);
    assert_eq!(store.ty_hash(vec_again), vec_hash);
    assert_eq!(store.ty_hash(u32_ty), hash_before);
    assert_eq!(store.counts().types, 2);
    assert_eq!(store.counts().args, 1);
}

#[test]
fn definitions_and_signatures_are_idempotent() {
    let mut store = Store::new();
    let name = store.intern_string("f");
    let data = DefData {
        path_hash: DefPathHash(7),
        name,
        module: 0,
        kind: DefKind::Fn,
        vis: Visibility::Public,
    };
    let first = store.intern_def(data);
    let second = store.intern_def(data);
    assert_eq!(first, second);
    assert_eq!(store.counts().defs, 1);
    assert_eq!(store.def(first).name, name);

    let u32_ty = store.prim_ty(PrimTy::U32);
    let inputs: ArgsId = store.intern_args(&[u32_ty]);
    let generics = store.intern_args(&[]);
    let sig = Signature {
        inputs,
        output: u32_ty,
        generics,
        flags: 0,
    };
    let sig_first = store.intern_sig(first, sig);
    let wider = store.intern_args(&[u32_ty, u32_ty]);
    let sig_second = store.intern_sig(
        first,
        Signature {
            inputs: wider,
            output: u32_ty,
            generics,
            flags: 1,
        },
    );
    assert_eq!(sig_first, sig_second, "one signature per def, first wins");
    assert_eq!(store.sig(sig_first).inputs, inputs);
    assert_eq!(store.counts().sigs, 1);
}

#[test]
fn ty_data_carries_the_hash_it_was_interned_with() {
    let mut store = Store::new();
    let ty = store.prim_ty(PrimTy::F64);
    let data: &TyData = store.ty(ty);
    assert_eq!(data.hash, store.ty_hash(ty));
    assert_eq!(data.kind, TyKind::Prim(PrimTy::F64));
}

#[test]
fn coherence_index_covers_every_header_deterministically() {
    let mut store = Store::new();
    let trait_def = define(&mut store, 10, "Trait");
    let a = define(&mut store, 11, "A");
    let b = define(&mut store, 12, "B");
    let empty = store.intern_args(&[]);
    let a_ty = store.adt_ty(a, &[]);
    let b_ty = store.adt_ty(b, &[]);

    let first = store.push_impl(trait_def, b_ty, empty, b, 0, false);
    let second = store.push_impl(trait_def, a_ty, empty, a, 0, true);

    let once = store.coherence_index();
    let twice = store.coherence_index();
    assert_eq!(once, twice);
    assert_eq!(once.len(), 2);
    assert!(!store.impl_header(first).polarity);
    assert!(store.impl_header(second).polarity);
}

#[test]
fn mir_bodies_are_flat_arrays() {
    use flat_store::{BodyData, StmtKind};

    let mut store = Store::new();
    let def = define(&mut store, 13, "f");
    let u32_ty = store.prim_ty(PrimTy::U32);
    let name = store.intern_string("x");
    let file = store.add_file("f.rs", 32);
    let span = flat_store::Span::new(file, 0, 1);

    let first = store.push_stmt(StmtKind::Assign, span);
    let _second = store.push_stmt(StmtKind::Nop, span);
    let local = store.push_local(u32_ty, name, true);
    let scope = store.push_scope(0, false);
    let body = store.push_body(BodyData {
        owner: def,
        span: Span::new(flat_store::FileId::from_raw(0), 0, 0),
        stmt_start: first.raw(),
        stmt_len: 2,
        local_start: local.raw(),
        local_len: 1,
        scope_start: scope.raw(),
        scope_len: 1,
    });

    assert_eq!(store.body_stmts(body).len(), 2);
    assert_eq!(store.body_stmts(body)[1].kind, StmtKind::Nop);
    assert_eq!(store.body_locals(body)[0].ty, u32_ty);
    assert_eq!(store.body_scopes(body)[0].parent, 0);
}

#[test]
fn cross_store_equality_survives_deep_nesting() {
    fn build(depth: u32) -> (Store, TyId) {
        let mut store = Store::new();
        let mut ty = store.prim_ty(PrimTy::U8);
        for _ in 0..depth {
            ty = store.slice_ty(ty);
        }
        (store, ty)
    }

    let (first, first_ty) = build(200);
    let (second, second_ty) = build(200);
    assert_eq!(first.ty_hash(first_ty), second.ty_hash(second_ty));
    assert!(first.ty_eq_cross(first_ty, &second, second_ty));
    assert!(
        first.ty_eq_cross(first_ty, &first, first_ty),
        "a type must equal itself at any nesting depth"
    );

    let (shallow, shallow_ty) = build(199);
    assert!(
        !first.ty_eq_cross(first_ty, &shallow, shallow_ty),
        "depth is part of the structure"
    );
}
