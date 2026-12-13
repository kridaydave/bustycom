// kind = "pass"
// stdout = "3\n21 22\n21\n"
// exit = 0
//
// A parameter whose declared type is a tuple, instantiated by the argument: `T` is
// the tuple's first element, so the call's shape has to be the tuple with its
// elements substituted. It was not — `subst_shape` had no `Ty::Tuple` arm, so the
// argument met the callee's own parameter and was refused as a mismatch between
// two types the program never wrote (`expected {type parameter}, found i64`) for a
// program rustc accepts. The second half is the same shape with the instance from
// `generic_option_field_width` inside it, which only reads right once both the
// substitution and the instance are the ones the argument settled. The third is a
// tuple holding an open application directly (`(Wrap<U>, u8)`), where the
// substituted element is what the literal's own field is checked against.
// ---
fn first<T>(p: (T, i64)) -> T {
    p.0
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

fn take_pair<U>(p: (Outer<U>, i64)) -> U {
    take_outer(p.0)
}

fn pair<U>(x: (Wrap<U>, u8)) -> U {
    x.0.v
}

fn main() {
    println!("{}", first((3i64, 1)));
    println!("{} {}",
        take_pair((Outer { inner: Some(Wrap { v: 21i64 }) }, 1)),
        take_pair((Outer { inner: Some(Wrap { v: 22u64 }) }, 2)));
    println!("{}", pair((Wrap { v: 21u64 }, 3u8)));
}
