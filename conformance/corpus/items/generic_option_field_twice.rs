// kind = "pass"
// stdout = "1 2\n4\n"
// exit = 0
//
// The same instantiation-by-inference twice in one body, at two different payload
// widths, and once more through a binding whose type is never written. Each
// literal settles its own argument, so the two calls in one expression must not
// share an answer: the open instance one call is built at is not the width the
// other one settled.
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
    println!("{} {}",
        take_outer(Outer { inner: Some(Wrap { v: 1i64 }) }),
        take_outer(Outer { inner: Some(Wrap { v: 2u64 }) }));
    let o = Outer { inner: Some(Wrap { v: 4i64 }) };
    println!("{}", take_outer(o));
}
