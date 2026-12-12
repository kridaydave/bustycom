// kind = "pass"
// stdout = "one 7\ntwo 9\n"
// exit = 0
//
// A call inside a generic body whose callee answers through an `Option` payload
// holding another instantiation: `make::<T>` is `Option<Wrap<T>>` and
// `forward::<i64>` (or `nested`, one payload deeper) reaches it at its own
// parameter. The payload was never substituted before this case — `subst_shape`
// had no `Ty::Option` arm, so a callee's `Option<Wrap<T>>` kept `T` when a call
// settled it, and the call was refused downstream as an open type. `Wrap<i64>`
// built from a settled argument and `Wrap<i64>` built from the parameter it
// replaced were also two different defs of one template; both are one instance
// now.
// ---
struct Wrap<T> {
    v: T,
}

fn make<T>(x: T) -> Option<Wrap<T>> {
    Some(Wrap { v: x })
}

fn forward<T>(x: T) -> Option<Wrap<T>> {
    make(x)
}

fn nested<T>(x: T) -> Option<Wrap<Wrap<T>>> {
    match make(x) {
        Some(w) => Some(Wrap { v: w }),
        None => None,
    }
}

fn main() {
    match forward(7i32) {
        Some(w) => println!("one {}", w.v),
        None => println!("one none"),
    }
    match nested(9i64) {
        Some(w) => println!("two {}", w.v.v),
        None => println!("two none"),
    }
}
