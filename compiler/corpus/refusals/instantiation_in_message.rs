// An instantiation is named by its template and its arguments where the type is
// written down: a diagnostic reads `W<u8>`, not `{struct}`. The literal settles
// its argument from the field.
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
