// kind = "pass"
// stdout = "5 5\n"
// exit = 0
//
// Binding a payload that copies consumes nothing, so the same value binds twice:
// rustc accepts a `let` of the same variant twice over because `i32` is `Copy`, and this
// build refused the second with `E0382` until round five — the initialiser was
// read as a value and its move flag never put back. A payload that does move
// stays moved, which is what `corpus/expr/wildcard_moves_value.rs` covers for the
// wildcard spelling.
// ---
enum E {
    A(i32),
}

fn main() {
    let e = E::A(5);
    let E::A(x) = e;
    let E::A(y) = e;
    println!("{x} {y}");
}
