// kind = "pass"
// stdout = "ok\n"
// exit = 0
//
// A type that reaches itself through its own box. A value of it cannot be built
// without a null, so nothing here constructs one — what the case pins is the
// compiler: the layout is legal, its glue is a function of its own rather than an
// inline body, and naming the type costs no recursion.
// ---
struct S {
    v: i64,
    next: Box<S>,
}

fn take(s: S) -> i64 {
    s.v
}

fn main() {
    println!("ok");
}
