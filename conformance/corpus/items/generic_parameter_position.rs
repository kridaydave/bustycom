// kind = "pass"
// stdout = "7\n1\n"
// exit = 0
//
// A generic parameter in **argument** position: the callee's `Option<Wrap<T>>`
// parameter is met by the caller's argument, and the call's `T` is settled from it.
// The return position is the easy half — `shape.ret` is substituted again once the
// arguments settle — and the parameter position is the half that a shape built from
// the declared, rigid `T` cannot pass: `Option<Wrap<T>>` against `Option<Wrap<i32>>`
// asks a parameter to become `i32`, which nothing may do, and the argument is
// refused instead of the call being instantiated. An `Option` payload held open for
// the duplicate-instance question has to leave an *inference variable* in the
// parameter, never the declared parameter.
//
// One parameter and two: the second form is here because a shape can be right for a
// single parameter and wrong as soon as the payload names one of two.
// ---
struct Wrap<T> {
    v: T,
}

struct Pair<A, B> {
    a: A,
    b: B,
}

fn dflt<T>() -> T {
    loop {}
}

fn take<T>(o: Option<Wrap<T>>) -> T {
    match o {
        Some(w) => w.v,
        None => dflt(),
    }
}

fn take_pair<A, B>(o: Option<Pair<A, B>>) -> A {
    match o {
        Some(p) => p.a,
        None => dflt(),
    }
}

fn main() {
    println!("{}", take(Some(Wrap { v: 7i32 })));
    println!("{}", take_pair(Some(Pair { a: 1i32, b: true })));
}
