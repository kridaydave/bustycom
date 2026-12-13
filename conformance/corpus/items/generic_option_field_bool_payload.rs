// kind = "pass"
// stdout = "true\n1\n"
// exit = 0
//
// A payload that is one byte wide, beside one that is eight in the same body: the
// open instance a field is substituted with and the value built into it disagree
// about the payload's *width*, and a `bool` is the widest gap of all — it read as
// the `i32` fallback and printed `false` for a `true`. Two calls in one body also
// pin that each literal settles its own argument.
// ---
struct Wrap<T> {
    v: T,
}

struct Outer<U> {
    inner: Option<Wrap<U>>,
}

fn dflt<T>() -> T {
    loop {}
}

fn take_outer<U>(o: Outer<U>) -> U {
    match o.inner {
        Some(w) => w.v,
        None => dflt(),
    }
}

fn main() {
    println!("{}", take_outer(Outer { inner: Some(Wrap { v: true }) }));
    println!("{}", take_outer(Outer { inner: Some(Wrap { v: 1i64 }) }));
}
