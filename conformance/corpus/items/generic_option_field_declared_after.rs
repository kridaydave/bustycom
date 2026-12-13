// kind = "pass"
// stdout = "9\n"
// exit = 0
//
// The reading function is declared before the types it names, so the signature is
// resolved on a second pass and the instance a field carries is built from the
// declaration rather than from a use. The instantiation is still settled by the
// literal, and the answer is the same one `generic_option_field_width` demands in
// source order — this case is here because a fix that assumed declaration order
// would pass that case and not this one.
// ---
fn take_outer<U>(o: Outer<U>) -> U {
    match o.inner {
        Some(w) => w.v,
        None => dflt(),
    }
}

fn dflt<T>() -> T {
    loop {}
}

struct Wrap<T> {
    v: T,
}

struct Outer<U> {
    inner: Option<Wrap<U>>,
}

fn main() {
    println!("{}", take_outer(Outer { inner: Some(Wrap { v: 9i64 }) }));
}
