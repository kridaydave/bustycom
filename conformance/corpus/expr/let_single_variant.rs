// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// An enum with one variant has one value shape, so `E::A(x)` covers every value
// of `E` and a `let` may bind it with no `else` — which is what rustc says, and
// what this build said `E0005` against until round four. The payload inside is a
// binding, so the pattern covers whatever that binding names.
// ---
enum E {
    A(i64),
}

fn main() {
    let e = E::A(5);
    let E::A(x) = e;
    println!("{x}");
}
