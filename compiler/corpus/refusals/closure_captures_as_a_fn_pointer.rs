// A closure that captured a local where a `fn(..)` pointer is declared: a pointer
// has nowhere to keep the environment, and rustc refuses the pair with `E0308`
// ("closures can only be coerced to `fn` types if they do not capture any
// variables").
//
// The guard for the coercion beside it — a function item and a closure that
// captured nothing are the addresses such a position takes. If this row ever goes
// green, the coercion over-accepted and a pointer to a closure's shim is being
// called with no environment behind it.
fn main() {
    let n = 1;
    let f: fn(i64) -> i64 = |x| x + n;
    println!("{}", f(2));
}
