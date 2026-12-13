// kind = "pass"
// stdout = "3 4\n"
// exit = 0
//
// A payload that is itself a struct: the argument settles on `Inner`, and the
// instance the enclosing field names has to be that one, not the open clone two
// `u32` fields wide in a different order. A wrong instance here reads the wrong
// field rather than the wrong width, which is why this case prints both fields.
// ---
struct Inner {
    a: u32,
    b: u32,
}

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
    let inner = take_outer(Outer { inner: Some(Wrap { v: Inner { a: 3, b: 4 } }) });
    println!("{} {}", inner.a, inner.b);
}
