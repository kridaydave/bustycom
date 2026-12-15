// kind = "pass"
// stdout = "1 2\n"
// exit = 0
//
// `cfg_attr` is a meta-attribute: it writes another attribute or nothing, and
// `any()` is false on every target, so nothing is written and the statements are
// compiled as they stand. `repr(C)` on a `let` is not something rustc permits, so
// a build that swallowed the `cfg_attr` and read on would compile this program
// only by ignoring the attribute — the same answer here, and the wrong one for the
// case beside this one, where the predicate holds.
// ---
fn main() {
    #[cfg_attr(any(), repr(C))]
    let y = 1;
    #[cfg_attr(any(), allow(unused), inline)]
    let z = 2;
    println!("{} {}", y, z);
}
