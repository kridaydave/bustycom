// kind = "pass"
// stdout = "2\n4\n5\n7\n"
// exit = 0
// ---
// A `match` over a tuple is exhaustive only when every *combination* of its
// columns is an arm's: `(A, A)` together with `(B, B)` is not, and all four are.
// proc-macro2's `Span::resolved_at` compares two spans this way, one of them
// behind a reference.
enum E {
    A(u32),
    B(u32),
}

fn widen(a: &E, b: E) -> u32 {
    match (a, b) {
        (E::A(x), E::A(_y)) => *x,
        (E::B(x), E::B(_y)) => *x,
        (E::A(_), E::B(y)) => y,
        (E::B(_), E::A(y)) => y,
    }
}

fn both(x: (E, E)) -> u32 {
    match x {
        (E::A(a), E::A(_b)) => a,
        (E::B(a), E::B(_b)) => a,
        (E::A(_a), E::B(b)) => b,
        (E::B(_a), E::A(b)) => b,
    }
}

fn main() {
    println!("{}", widen(&E::A(1), E::B(2)));
    println!("{}", widen(&E::B(3), E::A(4)));
    println!("{}", both((E::A(5), E::A(6))));
    println!("{}", both((E::B(7), E::B(8))));
}
