// kind = "pass"
// stdout = "5 5\nsame char\nhi hi\n"
// exit = 0
//
// Binding a payload that copies consumes nothing, so the same value binds twice:
// rustc accepts a `let` of the same variant twice over because `i32` is `Copy`, and this
// build refused the second with `E0382` until round five — the initialiser was
// read as a value and its move flag never put back. A payload that does move
// stays moved, which is what `corpus/expr/wildcard_moves_value.rs` covers for the
// wildcard spelling. `char` and `&str` are the two payloads whose `Copy` the
// narrower predicate this path first used did not list, so both are here; a
// `String` payload still moves, and a second use of it is `E0382` in both
// compilers.
// ---
enum E {
    A(i32),
}

enum C {
    A(char),
}

enum S {
    A(&'static str),
}

fn main() {
    let e = E::A(5);
    let E::A(x) = e;
    let E::A(y) = e;
    println!("{x} {y}");
    let c = C::A('z');
    let C::A(p) = c;
    let C::A(q) = c;
    if p == q {
        println!("same char");
    }
    let s = S::A("hi");
    let S::A(m) = s;
    let S::A(n) = s;
    println!("{m} {n}");
}
