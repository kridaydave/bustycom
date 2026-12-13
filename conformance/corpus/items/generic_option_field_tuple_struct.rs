// kind = "pass"
// stdout = "9\n"
// exit = 0
//
// The same inference as `generic_option_field_width`, one shape over: the inner
// type is a tuple struct, so the value built from the field is `w.0` and the
// instantiation is settled by a positional constructor rather than by a named
// field. A fix that only re-read the *named* field's type would leave this one
// building an `i64` into a four-byte slot.
// ---
struct Wrap<T>(T);

struct Outer<U> {
    inner: Option<Wrap<U>>,
}

fn dflt<T>() -> T {
    loop {}
}

fn take_outer<U>(o: Outer<U>) -> U {
    match o.inner {
        Some(w) => w.0,
        None => dflt(),
    }
}

fn main() {
    println!("{}", take_outer(Outer { inner: Some(Wrap(9i64)) }));
}
