// kind = "error"
// code = "E0411"
//
// The type-position half of "there is no `Self` outside an impl": a return type
// written `Self` is rustc's `E0411` ("can't use `Self` outside of an impl or
// trait"), where the same name in a *pattern* is `E0433`
// (`errors/self_variant_pattern_outside_impl`). The two codes are the reason the
// new `Self` head in `busty-typeck` answers `None` outside an impl instead of
// borrowing the scrutinee's type, and each position has a case so the codes cannot
// quietly become one.
// ---
fn f() -> Self {
    1
}

fn main() {
    println!("{}", f());
}
