//! The counter's rules, pinned on snippets small enough to count by hand.
//!
//! Every assertion here is the definition of a number the report quotes, so a
//! change to the rules shows up as a failing expected value rather than as a
//! quiet shift in the slope.

use flat_store::count::{self, Body, Counts, Item, ItemKind, NodeKind, Sink};

#[derive(Default)]
struct Recorder {
    items: Vec<(ItemKind, String, String, u32, u32, bool)>,
    bodies: Vec<(u32, u32, u32, u32)>,
    nodes: Vec<(NodeKind, u32, u32)>,
}

impl Sink for Recorder {
    fn item(&mut self, item: &Item) {
        self.items.push((
            item.kind,
            item.name.clone(),
            item.module.clone(),
            item.generics,
            item.params,
            item.has_body,
        ));
    }

    fn body(&mut self, body: &Body) {
        self.bodies
            .push((body.stmts, body.locals, body.scopes, body.exprs));
    }

    fn node(&mut self, kind: NodeKind, lo: u32, width: u32) {
        self.nodes.push((kind, lo, width));
    }
}

fn run(text: &str) -> (Counts, Recorder) {
    let mut recorder = Recorder::default();
    let counts = count::count(text, "src/lib", &mut recorder);
    (counts, recorder)
}

#[test]
fn a_function_is_one_item_one_body_and_its_units() {
    let (counts, recorder) = run("fn f() { let x = 1; x + 2 }");
    assert_eq!(counts.items, 1);
    assert_eq!(counts.fns, 1);
    assert_eq!(counts.fn_decls, 0);
    assert_eq!(counts.blocks, 1);
    assert_eq!(counts.locals, 1);
    // `let x = 1;` is the only terminator; the tail `x + 2` is the block's
    // trailing expression, exactly as rustc's HIR has it.
    assert_eq!(counts.stmts, 1);
    // `1`, `x`, `2`, `x + 2`: four expression sites.
    assert_eq!(counts.exprs, 4);
    assert_eq!(counts.pats, 1);
    assert_eq!(counts.paths, 2);
    assert_eq!(recorder.bodies.len(), 1);
    let (stmts, locals, scopes, exprs) = recorder.bodies[0];
    assert_eq!((stmts, locals, scopes, exprs), (1, 1, 1, 4));
}

#[test]
fn a_declaration_is_not_a_body() {
    let (counts, recorder) = run("trait T { fn f(&self) -> u64; fn g(&self) { } }");
    assert_eq!(counts.items, 3, "trait + two fns");
    assert_eq!(counts.fns, 2);
    assert_eq!(counts.fn_decls, 1);
    assert_eq!(recorder.bodies.len(), 1);
    assert!(!recorder.items[1].5, "first fn has no body");
    assert!(recorder.items[2].5, "second fn has one");
    assert_eq!(recorder.items[1].4, 1, "&self is one parameter");
}

#[test]
fn modifiers_and_visibility_do_not_split_an_item() {
    let (counts, _) = run(
        "#[inline(always)]\npub(crate) const fn a() {}\nunsafe fn b() {}\n\
         pub async fn c() {}\nextern \"C\" fn d() {}\npub(crate) struct S;\n",
    );
    assert_eq!(counts.items, 5);
    assert_eq!(counts.fns, 4);
    assert_eq!(counts.adts, 1);
    assert_eq!(counts.attrs, 1);
}

#[test]
fn item_bodies_and_struct_literals_are_not_blocks() {
    let (counts, _) =
        run("struct S { a: u64 }\nenum E { A, B }\nfn f() -> u64 { let s = S { a: 1 }; S::g(&s) }");
    // Only the function body is a block; the struct and enum bodies are items,
    // and `S { a: 1 }` is a literal.
    assert_eq!(counts.blocks, 1);
    assert_eq!(counts.items, 3);
    assert_eq!(counts.locals, 1);
}

#[test]
fn use_groups_are_not_blocks() {
    let (counts, _) = run("use std::collections::{BTreeMap, HashMap};\nfn f() {}\n");
    assert_eq!(counts.blocks, 1);
    assert_eq!(counts.uses, 1);
    assert_eq!(counts.items, 2);
}

#[test]
fn macro_bodies_are_skipped_and_invocations_are_one_expression() {
    let (counts, recorder) = run("macro_rules! m { () => { fn hidden() { let q = 1; } } }\n\
         fn f() { m!{ anything ( at ) all }; }");
    assert_eq!(
        counts.items, 2,
        "the macro definition and `f`; nothing inside"
    );
    assert_eq!(counts.fns, 1, "the hidden fn is invisible");
    assert_eq!(counts.locals, 0, "and so is its local");
    let _ = recorder;
}

#[test]
fn a_pattern_group_in_a_condition_is_not_the_block() {
    // `TypePath { qself: None, .. }` inside an `if let` pattern is a brace
    // group in the condition; only the brace after the `=` opens the block.
    let (counts, _) = run(
        "fn f(x: T) -> u8 { if let Type::Path(TypePath { qself: None, ref path }) = x { let y = 1; y } else { 0 } }",
    );
    assert_eq!(counts.blocks, 3, "fn body, condition block, else block");
    assert_eq!(counts.locals, 2, "the `if let` binding and `let y`");
    assert_eq!(
        counts.stmts, 1,
        "the one statement in the condition's block"
    );

    // The same shape in `while let`, and a pattern group inside `match`.
    let (counts, _) = run("fn g() { while let Some(y) = z { let b = 2; } }");
    assert_eq!(counts.blocks, 2, "fn body and loop body, once each");
    assert_eq!(counts.locals, 2, "the `while let` binding and `let b`");

    // A pattern group in a match arm is not a block either: the arm carrying
    // `TypePath { .. }` counts exactly like one with a tuple pattern.
    let (tuple, _) = run("fn h(v: V) { match v { Some(x) => { let c = 3; } _ => {} } }");
    let (group, _) = run(
        "fn h(v: V) { match v { path @ Type::Path(TypePath { qself: None }) => { let c = 3; } _ => {} } }",
    );
    assert_eq!(
        group.blocks, tuple.blocks,
        "the pattern group adds no block"
    );
    assert_eq!(group.stmts, tuple.stmts);
    assert_eq!(group.locals, 1);
}

#[test]
fn attributes_are_counted_once_and_not_walked() {
    let (counts, _) = run("#[cfg(feature = \"x\")]\n#[derive(Clone, Copy)]\nfn f() {}\n");
    assert_eq!(counts.attrs, 2);
    assert_eq!(counts.items, 1);
    assert_eq!(counts.tys, 0, "attribute contents are not type nodes");
}

#[test]
fn generic_parameters_are_counted_per_item() {
    let (counts, recorder) =
        run("fn f<T, U>(a: T, b: U) -> T { a }\nstruct S<X, Y, Z> { x: X }\nimpl<A, B> S<A, B> {}");
    assert_eq!(counts.items, 3);
    assert_eq!(recorder.items[0].3, 2, "fn f<T, U>");
    assert_eq!(recorder.items[0].4, 2, "two parameters");
    assert_eq!(recorder.items[1].3, 3, "struct S<X, Y, Z>");
    assert_eq!(recorder.items[2].3, 2, "impl<A, B>");
}

#[test]
fn type_positions_after_a_colon_or_arrow_are_type_nodes() {
    let (counts, _) = run("fn f(a: u64, b: &str) -> Option<u8> { a }");
    assert!(
        counts.tys >= 4,
        "u64, str, Option, u8 are type nodes, got {}",
        counts.tys
    );
}

#[test]
fn module_bodies_push_a_path_and_items_carry_it() {
    let (counts, recorder) = run("mod outer { mod inner { fn f() {} } }");
    assert_eq!(counts.mods, 2);
    let item = &recorder.items[2];
    assert_eq!(item.1, "f");
    assert_eq!(item.2, "src/lib/outer/inner");
}

#[test]
fn match_arms_are_patterns_and_statements() {
    let (counts, _) = run("fn f(x: u8) -> u8 { match x { 0 => 1, _ => 2 } }");
    assert_eq!(counts.pats, 3, "one parameter, two arms");
    assert_eq!(counts.stmts, 2, "one per arm");
}

#[test]
fn nested_items_inside_a_body_are_items_not_statements() {
    let (counts, _) = run("fn f() { fn inner() {} struct Local; let x = 1; }");
    assert_eq!(counts.items, 3);
    assert_eq!(counts.fns, 2);
    assert_eq!(counts.stmts, 1, "only `let x = 1;` is a statement");
}

#[test]
fn counts_are_deterministic_on_a_real_slice_of_rust() {
    let text = include_str!("../../../bench/mid/src/lib.rs");
    let (first, _) = run(text);
    let (second, _) = run(text);
    assert_eq!(first, second);
    assert!(first.items > 0);
    // The accumulator identity a report relies on.
    assert_eq!(
        first.nodes(),
        first.items + first.stmts + first.exprs + first.pats + first.tys + first.paths
    );
}

#[test]
fn unseen_share_is_over_recorded_tokens_only() {
    // 60 of 100 recorded tokens hidden: `tokens` already contains the hidden
    // rows, so the share is 60%, not 60 / (100 + 60) = 37.5%.
    let counts = Counts {
        tokens: 100,
        macro_tokens: 40,
        attr_tokens: 20,
        ..Counts::default()
    };
    assert_eq!(counts.unseen_tokens(), 60);
    assert_eq!(counts.unseen_token_share(), 60.0);
    let empty = Counts::default();
    assert_eq!(empty.unseen_token_share(), 0.0);
    let all_hidden = Counts {
        tokens: 7,
        macro_tokens: 7,
        ..Counts::default()
    };
    assert_eq!(all_hidden.unseen_token_share(), 100.0);
}
