//! The counter, checked against constructs whose count is known by hand.
//!
//! A counter nobody has validated against known input is a number with a name.
//! `tests/fixture.rs` carries exactly one of each construct, so every number
//! below is checkable by reading that file: if the visitor moves, this fails.

use compat_census::parse;

fn counted() -> compat_census::C {
    parse(include_str!("data/fixture.rs")).expect("the fixture must parse")
}

#[test]
fn item_kinds() {
    let c = counted();
    assert_eq!(c.item_struct, 1, "one struct");
    assert_eq!(c.item_union, 1, "one union");
    assert_eq!(c.item_trait, 1, "one trait");
    assert_eq!(c.item_fn, 9, "run, boxed, higher, native, twice, async_machine, closed, chain, let_else");
    assert_eq!(c.item_foreign_mod, 1, "one extern block");
    assert_eq!(c.foreign_fns, 1, "ext");
    assert_eq!(c.trait_item_fn, 3, "visit, collect, ping");
    assert_eq!(c.trait_item_type, 2, "Output, Cache");
    assert_eq!(c.gat, 1, "Cache<'b> is a generic associated type");
    assert_eq!(c.trait_item_const, 1, "NAME");
}

#[test]
fn generics_and_bounds() {
    let c = counted();
    assert_eq!(c.generic_params, 7, "Wrapper<'a, T, const N> + Visitor<'a> + Cache<'b> + higher<'a> + run<T>");
    assert_eq!(c.gp_lifetime, 4, "'a x3 + 'b");
    assert_eq!(c.gp_type, 2);
    assert_eq!(c.gp_const, 1);
    assert_eq!(c.hrtb, 1, "for<'b> in higher's where clause");
    assert_eq!(c.bounds_relaxed, 1, "T: ?Sized");
    assert_eq!(c.dyn_types, 1, "a dyn Fn bound");
    assert_eq!(c.impl_trait, 1, "impl FnOnce(T) -> T");
    assert_eq!(c.impl_trait_ret, 0);
    assert_eq!(c.raw_ptr_types, 1, "*const u8");
}

#[test]
fn functions_and_effects() {
    let c = counted();
    assert_eq!(c.const_fns, 1, "twice");
    assert_eq!(c.unsafe_fns, 1, "native");
    assert_eq!(c.unsafe_blocks, 0);
    assert_eq!(c.abi_fns, 1, "extern \"C\" fn native");
    assert_eq!(c.async_fns, 1, "async fn ping");
    assert_eq!(c.async_trait_fns, 1, "ping is in a trait");
    assert_eq!(c.async_blocks, 1, "async block");
    assert_eq!(c.awaits, 0);
    assert_eq!(c.closures, 1, "move |y: u8| y + x");
    assert_eq!(c.closures_move, 1);
    assert_eq!(c.let_else, 1);
    assert_eq!(c.let_chains, 1, "if let Some(v) = x && ...");
}

#[test]
fn attributes() {
    let c = counted();
    assert_eq!(c.attrs_derive_entries, 3, "Clone, Debug, Debug");
    assert_eq!(c.derives.get("Debug").copied(), Some(2));
    assert_eq!(c.derives.get("Clone").copied(), Some(1));
    assert_eq!(c.no_std_files, 1);
    assert_eq!(c.nightly_feature_attrs, 1);
    assert_eq!(c.nightly_features.get("never_type").copied(), Some(1));
}

#[test]
fn a_parse_failure_is_an_error_not_a_zero() {
    assert!(parse("fn broken( {").is_err());
}
