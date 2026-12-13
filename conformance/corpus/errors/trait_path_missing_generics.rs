// kind = "error"
// code = "E0107"
// ---
//
// A trait path written without the argument its declaration requires. `core::ops::RangeBounds`
// takes a `T`, and the bound names the trait rather than the instantiation, so
// rustc answers "missing generics for trait `RangeBounds`" — E0107 — instead of
// reading the bare path as the trait itself. This build read it as the trait and
// compiled the program, which is the leniency the arity rule closes: the sentence
// is about the arity, not about defaults, so `T: core::ops::Add` stays legal
// (`trait_default_args_fill` pins that half).
fn f<T: core::ops::RangeBounds>(_x: T) {}
fn main() {}
