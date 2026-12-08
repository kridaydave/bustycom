// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// A reference scrutinee is read through, in a `let` as in a `match` arm: `&e` is a
// reference to the enum, the pattern matches the enum behind it, and the payload
// binding copies. This build answered `E0599` here until round five, because the
// `let` path handed the reference itself to the pattern.
// ---
enum E {
    A(i64),
}

fn main() {
    let e = E::A(5);
    let E::A(x) = &e;
    println!("{x}");
}
