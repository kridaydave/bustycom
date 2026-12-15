// kind = "pass"
// stdout = "after\n"
// exit = 0
//
// An annotated unit-struct head with no initialiser: `U` is a pattern that covers the
// whole of `U`, and there is no value to bind, so rustc accepts it and binds nothing.
// It must stay accepted — the refusals for an annotated head are for a refutable
// pattern and for a name the annotation's type cannot be.
// ---
struct U;

fn main() {
    let U: U;
    println!("after");
}
