// An instantiation is named by its template and its arguments where the type is
// written down: a diagnostic reads `W<{generic}>`, not `{struct}`. The argument is
// an unsettled variable at the literal, which is how this build spells one.
struct W<T> {
    v: T,
}

fn take(n: u16) -> u16 {
    n
}

fn main() {
    let n = take(W { v: 1u8 });
    println!("{}", n);
}
