// kind = "error"
// code = "E0107"
//
// A turbofish whose arity is wrong still refuses as rustc refuses, and it does so
// even when one of the written arguments is the inferred `_`: the hole is a
// placeholder for *one* type, not a wildcard for the argument list, so `f::<_, u8>`
// on a function declaring one parameter is rustc's arity error and not something
// the placeholder swallows.
//
// This is the negative half of `expr/inferred_type_argument_in_a_turbofish.rs`.
// A front end that read `_` as `Unsupported` answered the program with a refusal
// naming a "binding declared with the type `_`", and a front end that let the hole
// settle the list would answer nothing at all — both wrong, in opposite directions,
// which is why the count is pinned here rather than left to a positive case.
// ---
fn f<T>(x: T) -> T {
    x
}

fn main() {
    let y = f::<_, u8>(1u8);
    println!("{}", y);
}
