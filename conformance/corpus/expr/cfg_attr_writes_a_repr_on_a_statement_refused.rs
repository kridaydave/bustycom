// kind = "error"
// code = "BUSTY002"
// rustc_code = "none"
// notes = "rustc refuses with `the `repr(C)` attribute cannot be used on statements` and no code; this build refuses with BUSTY002 and names what the predicate produced (`repr(C)`, not `cfg_attr`)"
//
// `cfg_attr` is resolved first, and what it wrote is what the statement answers for. A
// `repr` is not a lint level — it changes a layout wherever it is legal — so a statement
// that carried one is refused by the attribute's own name rather than compiled as if the
// attribute were absent.
//
// An `error` case rather than a `refuse` case because rustc rejects this program too: a
// refusal case is for a surface rustc accepts and this build declines. The sentence that
// names the produced attribute, and not the meta-attribute, is pinned by the driver test
// `a_cfg_attr_on_a_statement_names_the_attribute_it_produced`.
// ---
fn main() {
    #[cfg_attr(all(), repr(C))]
    let y = 1;
    println!("{}", y);
}
