// kind = "error"
// code = "E0277"
//
// A trait object has no size, so it cannot be a parameter, a field or a local of
// its own — rustc's `E0277` — and only a reference, a `Box` or a type alias's
// right-hand side may name one. The sibling case `dyn_target_alias.rs` is the
// legal spelling; this one is the illegal one, and it exists because allowing the
// alias at all makes the type nameable, which is exactly when a build starts
// accepting a value of it.
//
// The parameter is what rustc refuses, so the case fails on a build that lays an
// object out at eight bytes and compiles the program.
// ---
trait Measure {
    fn value(&self) -> i64;
}

fn take(x: dyn Measure) -> i64 {
    x.value()
}

fn main() {
    println!("{}", 1);
}
