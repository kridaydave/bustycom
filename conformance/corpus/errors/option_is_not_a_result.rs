// kind = "error"
// code = "E0308"
//
// TLDR: one `Option` is still not a `Result`. `use std::option::Option` makes
// the imported name the option `Some(..)` builds; it must not make it the
// enum that happens to have two variants and one type argument.
//
// The pair of lookalikes a unification can quietly merge: a `Result<i32, i32>`
// has the shape of an `Option` with a payload and a hole, and both carry one
// type argument's worth of information at a use site. rustc refuses the
// assignment and so does this build, on the imported spelling.
// ---
use std::option::Option;

fn main() {
    let o: Option<i32> = Some(1);
    let _r: Result<i32, i32> = o;
    let _ = o;
}
