// kind = "error"
// code = "E0308"
//
// Two unrelated traits are not one object under two names: `&dyn A` where a
// `&dyn B` is wanted is rustc's `E0308`, and this build compiled it and printed
// `111` — the second word is a table for `A`, read at `B`'s slot numbers. Nothing
// about the coercion is a table question here; there is no table to rebuild, so
// the answer is the mismatch rustc writes.
// ---
trait A {
    fn a(&self) -> i64;
}

trait B {
    fn b(&self) -> i64;
}

struct S;

impl A for S {
    fn a(&self) -> i64 {
        1
    }
}

impl B for S {
    fn b(&self) -> i64 {
        11
    }
}

fn main() {
    let s = S;
    let x: &dyn A = &s;
    let y: &dyn B = x;
    println!("{}{}{}", y.b(), x.a(), y.b());
}
