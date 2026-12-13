// kind = "pass"
// stdout = "5 250 7 9 18 34\n"
// exit = 0
//
// A struct literal for a generic struct whose field is `Option<Wrap<U>>`, built
// through inference: nothing annotates `U`, so the literal's instantiation is
// settled by the value written into the innermost field. The enclosing field type
// is substituted while that argument is still open (`Wrap<?0>`), so the position
// names one instance of `Wrap` and the value built into it named another — an
// `i64` written into a four-byte field, and a program whose answer is a different
// number rather than a refusal.
//
// Every payload width is here because only one of them came out right: `i32` is
// the width a settled argument and an open one share (the fallback width), so a
// case set without `i8` or `u64` would pass on the defect.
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
    println!("{} {} {} {} {} {}",
        take_outer(Outer { inner: Some(Wrap { v: 5i8 }) }),
        take_outer(Outer { inner: Some(Wrap { v: 250u8 }) }),
        take_outer(Outer { inner: Some(Wrap { v: 7i32 }) }),
        take_outer(Outer { inner: Some(Wrap { v: 9i64 }) }),
        take_outer(Outer { inner: Some(Wrap { v: 18u64 }) }),
        take_outer(Outer { inner: Some(Wrap { v: 34u128 }) }));
}
